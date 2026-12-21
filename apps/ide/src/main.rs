//! IDE de RustGraph: abre la pantalla (DRM/KMS) y la entrada (evdev), pide la memoria grande
//! con `mmap`, y hace de puente entre la terminal del IDE y el intérprete de órdenes.
//!
//!     ide [carpeta]
//!
//! Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.

#![no_std]
#![no_main]

use core::mem::MaybeUninit;
use display::{Display, Salida};
use ide::{App, Memoria, BYTES_ARCHIVO, BYTES_EDITOR, BYTES_NOMBRES, CELDAS_TERMINAL, MAX_ARCHIVOS, MAX_NODOS};
use kernel::proceso::{self, Pty};
use kernel::{self as k, Ruta};
use rustgraph_teclado::Distribucion;
use rt::{argumentos, entorno, entorno_crudo, entry, eprintln};

entry!(run);

/// Espera cuando no hay nada que dibujar.
const REPOSO_NS: u64 = 1_000_000;

/// Memoria anónima de `n` elementos `T` (el kernel la entrega en cero). `None` si no hay.
fn reservar<T>(n: usize) -> Option<&'static mut [T]> {
    let bytes = n.checked_mul(core::mem::size_of::<T>())?.max(1);
    let p = k::mmap_anon(bytes).ok()?;
    // SAFETY: memoria nueva, alineada a página, válida todo el programa. Los tipos que se piden
    // en cero (u8, nodos, celdas, entradas del índice, filas de la búsqueda, casillas del caché de letras) aceptan ese valor; las ranuras (`MaybeUninit`) se inicializan
    // en `App::nueva`.
    Some(unsafe { core::slice::from_raw_parts_mut(p as *mut T, n) })
}

/// La carpeta personal del usuario. Con `sudo`, HOME es la de root: se usa la de quien lo lanzó
/// (`/home/$SUDO_USER`), para que los recientes y la papelera sean los suyos.
fn inicio() -> Option<Ruta> {
    if let Some(u) = entorno(b"SUDO_USER").filter(|u| !u.is_empty() && *u != b"root") {
        let mut r = Ruta::de(b"/home").ok()?;
        r.unir(u).ok()?;
        if k::estado(r.con_cero()).is_ok() {
            return Some(r);
        }
    }
    Ruta::de(entorno(b"HOME")?).ok()
}

/// Los archivos de la configuración del IDE (en ~/.config/rustgraph-ide/).
const CONFIGURACION: [&[u8]; 2] = [b"recientes", b"ia-modelo"];

/// El archivo `nombre` de la configuración: ~/.config/rustgraph-ide/`nombre`.
fn ruta_configuracion(nombre: &[u8]) -> Option<Ruta> {
    let mut r = inicio()?;
    r.unir(b".config").ok()?;
    let _ = k::crear_carpeta(r.con_cero(), 0o755);
    r.unir(b"rustgraph-ide").ok()?;
    let _ = k::crear_carpeta(r.con_cero(), 0o755);
    r.unir(nombre).ok()?;
    Some(r)
}

/// Escribe `datos` en el archivo `r` (entero, de nuevo).
fn guardar_en(r: &Ruta, datos: &[u8]) {
    if let Ok(fd) = k::crear(r.con_cero(), 0o644) {
        let _ = k::escribir_todo(fd, datos);
        let _ = k::close(fd);
    }
}

/// La conexión con la IA local (Ollama): se manda el pedido entero y se lee la respuesta a
/// medida que llega, sin esperar.
struct ConexionIa {
    fd: i32,
    ep: i32,
}

/// Lo que se leyó de la IA.
enum LeidoIa {
    Nada,
    Datos(usize),
    /// Se cerró: bien (`true`) o por un error.
    Fin(bool),
}

impl ConexionIa {
    fn abrir(pedido: &[u8]) -> Option<ConexionIa> {
        let fd = k::tcp_conectar(ide::ia::IP, ide::ia::PUERTO, 2000).ok()?;
        let c = ConexionIa { fd, ep: k::epoll_crear().unwrap_or(-1) };
        if c.ep < 0 || k::epoll_agregar(c.ep, fd, 0).is_err() || k::escribir_todo(fd, pedido).is_err() {
            c.cerrar();
            return None;
        }
        Some(c)
    }

    fn leer(&self, buf: &mut [u8]) -> LeidoIa {
        let mut evs = [k::EpollEvento::nuevo(); 1];
        match k::epoll_esperar(self.ep, &mut evs, 0) {
            Ok(0) | Err(k::Errno(k::EINTR)) => LeidoIa::Nada,
            Ok(_) => match k::read(self.fd, buf) {
                Ok(0) => LeidoIa::Fin(true),
                Ok(n) => LeidoIa::Datos(n),
                Err(k::Errno(k::EAGAIN | k::EINTR)) => LeidoIa::Nada,
                Err(_) => LeidoIa::Fin(false),
            },
            Err(_) => LeidoIa::Fin(false),
        }
    }

    fn cerrar(self) {
        if self.ep >= 0 {
            let _ = k::close(self.ep);
        }
        let _ = k::close(self.fd);
    }
}

/// La distribución del teclado que tiene configurada el sistema.
fn teclado_del_sistema() -> Option<Distribucion> {
    let mut buf = [0u8; 2048];
    let n = k::leer_archivo(b"/etc/default/keyboard\0", &mut buf).ok()?;
    Distribucion::de_xkb(&buf[..n])
}

/// Quien lanzó el IDE con `sudo`, ya vuelto a ser él: su entorno para los programas que se
/// lanzan (HOME, USER, LOGNAME y XDG_RUNTIME_DIR suyos; lo demás, como vino).
struct Usuario {
    /// Las variables nuevas, una tras otra, terminadas en 0.
    textos: [u8; 4096],
    /// Dónde empieza XDG_RUNTIME_DIR en `textos` (su valor) y cuánto mide.
    xdg: Option<(usize, usize)>,
    /// La lista de punteros (terminada en nulo): las nuevas y las que vinieron.
    lista: [*const u8; 512],
}

impl Usuario {
    fn entorno(&self) -> *const *const u8 {
        self.lista.as_ptr()
    }

    fn xdg(&self) -> Option<&[u8]> {
        self.xdg.map(|(i, n)| &self.textos[i..i + n])
    }
}

/// Con `sudo`: devuelve a quien lo lanzó lo que el IDE hizo suyo como root (su configuración),
/// y pasa a ser él (con sus grupos). Sin `sudo` (o siendo root de verdad): `None`, nada cambia.
fn volver_al_usuario() -> Option<&'static Usuario> {
    if proceso::uid() != 0 {
        return None;
    }
    let numero = |v: &[u8]| ide::usuario::numero(entorno(v)?);
    let (Some(uid), Some(gid), Some(nombre)) = (numero(b"SUDO_UID"), numero(b"SUDO_GID"), entorno(b"SUDO_USER")) else {
        eprintln!("ide: corre como root (sin sudo): git, la terminal y los archivos nuevos serán de root");
        return None;
    };
    if uid == 0 {
        return None;
    }
    // Lo que el IDE creó como root en su carpeta (las veces anteriores): vuelve a ser del usuario.
    if let Some(mut r) = inicio() {
        for parte in [&b".config"[..], b"rustgraph-ide"] {
            if r.unir(parte).is_err() {
                break;
            }
        }
        let _ = k::cambiar_dueno(r.con_cero(), uid, gid);
        for nombre in CONFIGURACION {
            let mut a = r.clone();
            if a.unir(nombre).is_ok() {
                let _ = k::cambiar_dueno(a.con_cero(), uid, gid);
            }
        }
    }
    // Sus grupos.
    let mut grupos = [0u32; ide::usuario::MAX_GRUPOS];
    let mut texto = [0u8; 32 * 1024];
    let n = k::leer_archivo(b"/etc/group\0", &mut texto).unwrap_or(0);
    let ng = ide::usuario::grupos_de(&texto[..n], nombre, gid, &mut grupos);
    if let Err(e) = proceso::ser_usuario(uid, gid, &grupos[..ng]) {
        eprintln!("ide: no se pudo volver al usuario {uid}: {e:?}");
        proceso::salir(6);
    }

    // Su entorno.
    static mut USUARIO: Usuario = Usuario { textos: [0; 4096], xdg: None, lista: [core::ptr::null(); 512] };
    // SAFETY: se arma una sola vez, acá, antes de prestarlo; vive todo el programa.
    let u = unsafe { &mut *core::ptr::addr_of_mut!(USUARIO) };
    let mut n = 0;
    let mut nuevas = [0usize; 4];
    let mut k_nuevas = 0;
    let mut poner = |u: &mut Usuario, partes: &[&[u8]]| -> usize {
        let ini = n;
        for p in partes {
            let l = p.len().min(u.textos.len() - 1 - n);
            u.textos[n..n + l].copy_from_slice(&p[..l]);
            n += l;
        }
        u.textos[n] = 0;
        n += 1;
        ini
    };
    let casa = inicio();
    if let Some(c) = casa.as_ref() {
        nuevas[k_nuevas] = poner(u, &[b"HOME=", c.como_bytes()]);
        k_nuevas += 1;
    }
    nuevas[k_nuevas] = poner(u, &[b"USER=", nombre]);
    k_nuevas += 1;
    nuevas[k_nuevas] = poner(u, &[b"LOGNAME=", nombre]);
    k_nuevas += 1;
    // El lugar de la sesión del usuario (sudo lo saca): el del portapapeles compartido.
    let mut run = [0u8; 32];
    let mut w = 0;
    for &c in b"/run/user/" {
        run[w] = c;
        w += 1;
    }
    let mut d = [0u8; 10];
    let mut v = uid;
    let mut nd = 0;
    loop {
        d[nd] = b'0' + (v % 10) as u8;
        nd += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for i in (0..nd).rev() {
        run[w] = d[i];
        w += 1;
    }
    run[w] = 0;
    if k::estado(&run[..=w]).is_ok() {
        let ini = poner(u, &[b"XDG_RUNTIME_DIR=", &run[..w]]);
        u.xdg = Some((ini + b"XDG_RUNTIME_DIR=".len(), w));
        nuevas[k_nuevas] = ini;
        k_nuevas += 1;
    }
    let mut m = 0;
    for &i in &nuevas[..k_nuevas] {
        u.lista[m] = u.textos[i..].as_ptr();
        m += 1;
    }
    // Las que vinieron, menos las que se cambiaron.
    let reemplazadas: &[&[u8]] = &[b"HOME=", b"USER=", b"LOGNAME=", b"XDG_RUNTIME_DIR=", b"MAIL="];
    let crudo = entorno_crudo();
    if !crudo.is_null() {
        let mut i = 0;
        // SAFETY: la lista del kernel termina en un puntero nulo; cada cadena, en 0.
        unsafe {
            while !(*crudo.add(i)).is_null() && m < u.lista.len() - 1 {
                let p = *crudo.add(i);
                let mut l = 0;
                while *p.add(l) != 0 {
                    l += 1;
                }
                let v = core::slice::from_raw_parts(p, l);
                if !reemplazadas.iter().any(|r| v.starts_with(r)) {
                    u.lista[m] = p;
                    m += 1;
                }
                i += 1;
            }
        }
    }
    u.lista[m] = core::ptr::null();
    eprintln!("ide: la pantalla y el teclado abiertos; sigue como el usuario {} ({uid})", core::str::from_utf8(nombre).unwrap_or("?"));
    Some(u)
}

/// Diagnóstico sin pantalla: vuelve al usuario (si vino con sudo) y muestra quién es, su casa y
/// lo que dice git de `carpeta`, con el mismo entorno que reciben la terminal y git.
fn probar_usuario(carpeta: &[u8]) -> i32 {
    let usuario = volver_al_usuario();
    let entorno = usuario.map_or(entorno_crudo(), |u| u.entorno());
    let mut c = [0u8; 4097];
    let n = carpeta.len().min(4096);
    c[..n].copy_from_slice(&carpeta[..n]);
    let orden: &[u8] = b"echo \"usuario: $(id)\"; echo \"casa: $HOME  sesion: $XDG_RUNTIME_DIR\"; cd -- \"$1\" && git status --short --branch | head -5\0";
    let argv = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), orden.as_ptr(), b"ide\0".as_ptr(), c.as_ptr(), core::ptr::null()];
    // SAFETY: cadenas terminadas en 0, lista terminada en nulo; el entorno vive todo el programa.
    let Ok(h) = (unsafe { proceso::Hijo::lanzar(b"/bin/sh\0", &argv, entorno, true) }) else {
        eprintln!("ide: no se pudo lanzar /bin/sh");
        return 1;
    };
    let mut buf = [0u8; 4096];
    loop {
        match h.leer(&mut buf) {
            Ok(Some(0)) => k::sleep_ns(1_000_000),
            Ok(Some(n)) => {
                let _ = k::escribir_todo(1, &buf[..n]);
            }
            Ok(None) | Err(_) => break,
        }
    }
    match h.terminar() {
        Ok(proceso::Fin::Codigo(0)) => 0,
        _ => 1,
    }
}

/// Corre la orden de git ([`ide::git::ORDEN_ESTADO`]) en `carpeta`, sin terminal y sin errores.
fn lanzar_git(carpeta: &[u8], entorno: *const *const u8) -> Option<proceso::Hijo> {
    lanzar_en(ide::git::ORDEN_ESTADO, carpeta, entorno, false)
}

/// Corre `orden` (terminada en 0) con `/bin/sh -c`, con la carpeta como `$1`.
fn lanzar_en(orden: &[u8], carpeta: &[u8], entorno: *const *const u8, con_errores: bool) -> Option<proceso::Hijo> {
    lanzar_tarea(orden, carpeta, b"\0", b"", entorno, con_errores)
}

/// Como [`lanzar_en`], con `texto` (terminado en 0) como `$2` y la clave, si hay, en la variable
/// `IDE_CLAVE`: va en el entorno del hijo (que solo puede leer el mismo usuario), nunca en los
/// argumentos (que cualquiera ve); la copia de acá se borra al lanzar.
fn lanzar_tarea(orden: &[u8], carpeta: &[u8], texto: &[u8], clave: &[u8], entorno: *const *const u8, con_errores: bool) -> Option<proceso::Hijo> {
    let mut c = [0u8; 4097];
    let n = carpeta.len().min(4096);
    c[..n].copy_from_slice(&carpeta[..n]);
    let argv = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), orden.as_ptr(), b"ide-git\0".as_ptr(), c.as_ptr(), texto.as_ptr(), core::ptr::null()];
    // El entorno con la clave: la variable primero, después las de siempre.
    let mut var = [0u8; 300];
    let mut lista = [core::ptr::null::<u8>(); 512];
    let mut m = 0;
    let con_clave = !clave.is_empty() && clave.len() < var.len() - 11;
    if con_clave {
        var[..10].copy_from_slice(b"IDE_CLAVE=");
        var[10..10 + clave.len()].copy_from_slice(clave);
        lista[0] = var.as_ptr();
        m = 1;
    }
    let mut i = 0;
    // SAFETY: la lista de entorno termina en un puntero nulo.
    unsafe {
        while !entorno.is_null() && !(*entorno.add(i)).is_null() && m < lista.len() - 1 {
            lista[m] = *entorno.add(i);
            m += 1;
            i += 1;
        }
    }
    // SAFETY: cadenas terminadas en 0, listas terminadas en nulo, vivas hasta lanzar.
    let h = unsafe { proceso::Hijo::lanzar(b"/bin/sh\0", &argv, if con_clave { lista.as_ptr() } else { entorno }, con_errores) }.ok();
    for b in var.iter_mut() {
        // SAFETY: escritura volátil a un byte propio (que el compilador no la saque).
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    h
}

/// La terminal del IDE: el intérprete de órdenes en su pty.
struct Interprete {
    pty: Pty,
    pid: i32,
    ep: i32,
}

impl Interprete {
    /// Lanza el intérprete del usuario ($SHELL, o /bin/sh) en `carpeta`.
    fn lanzar(carpeta: &[u8], columnas: u16, filas: u16, entorno: *const *const u8) -> Option<Interprete> {
        let pty = Pty::abrir(filas, columnas).ok()?;
        // sh -c 'cd -- "$1" && exec "${SHELL:-/bin/sh}" -i' ide <carpeta>: la carpeta viaja como
        // argumento, sin armar órdenes con su texto.
        let mut c = [0u8; 4097];
        let n = carpeta.len().min(4096);
        c[..n].copy_from_slice(&carpeta[..n]);
        let argv = [
            b"/bin/sh\0".as_ptr(),
            b"-c\0".as_ptr(),
            b"cd -- \"$1\" && exec \"${SHELL:-/bin/sh}\" -i\0".as_ptr(),
            b"ide\0".as_ptr(),
            c.as_ptr(),
            core::ptr::null(),
        ];
        // SAFETY: cadenas terminadas en 0, listas terminadas en nulo, vivas hasta lanzar; el
        // entorno vive todo el programa.
        let pid = unsafe { pty.lanzar(b"/bin/sh\0", &argv, entorno) }.ok()?;
        let ep = k::epoll_crear().ok()?;
        k::epoll_agregar(ep, pty.maestro, 0).ok()?;
        Some(Interprete { pty, pid, ep })
    }

    /// Lo que salió del intérprete, sin esperar. `None` si terminó.
    fn leer(&self, buf: &mut [u8]) -> Option<usize> {
        let mut evs = [k::EpollEvento::nuevo(); 1];
        match k::epoll_esperar(self.ep, &mut evs, 0) {
            Ok(0) => Some(0),
            Ok(_) => match k::read(self.pty.maestro, buf) {
                Ok(0) | Err(_) => None, // EIO: el programa terminó
                Ok(n) => Some(n),
            },
            Err(_) => Some(0),
        }
    }

    fn terminar(self) {
        let _ = proceso::senal(self.pid, proceso::SIGHUP);
        let _ = proceso::esperar(self.pid, true);
        let _ = k::close(self.ep);
        self.pty.cerrar();
    }
}

fn run() -> i32 {
    // Los argumentos: [--salida hdmi|dp|interna] [--teclado es|latam|us] [carpeta].
    let mut carpeta: Option<&[u8]> = None;
    let mut salida = Salida::Hdmi;
    let mut teclado: Option<Distribucion> = None;
    let mut args = argumentos().skip(1);
    while let Some(a) = args.next() {
        match a {
            b"--ayuda" | b"-h" => {
                eprintln!("IDE de RustGraph. Uso: ide [--salida hdmi|dp|interna] [--teclado es|latam|us] [carpeta del proyecto]");
                eprintln!("Prefiere el HDMI si está conectado; si no, la primera pantalla conectada.");
                eprintln!("El teclado es el del sistema (/etc/default/keyboard) salvo que se diga otro.");
                eprintln!("ide --probar-usuario [carpeta]: sin pantalla, muestra quién queda siendo después de sudo y qué dice git.");
                eprintln!("Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.");
                return 0;
            }
            b"--salida" => salida = args.next().map_or(Salida::Hdmi, Salida::de_texto),
            b"--probar-usuario" => return probar_usuario(args.next().unwrap_or(b".")),
            b"--teclado" => match args.next().and_then(Distribucion::de_nombre) {
                Some(t) => teclado = Some(t),
                None => {
                    eprintln!("ide: --teclado lleva es, latam o us");
                    return 2;
                }
            },
            otro => carpeta = Some(otro),
        }
    }

    // ── Pantalla: la salida preferida (el HDMI, si está conectado), en la primera placa que ande ──
    let Ok(mut d) = Display::abrir_primera(salida) else {
        eprintln!("ide: no se pudo abrir la pantalla. Ejecutalo desde una consola de texto (Ctrl+Alt+F3).");
        return 1;
    };
    let (w, h) = (d.width(), d.height());
    eprintln!("ide: salida {} · {}×{}", d.nombre_salida(), w, h);

    // El caché de las letras (la memoria la da main). Sin él se dibuja igual, más despacio.
    if !reservar::<rustgraph_texto::Casilla>(rustgraph_texto::CASILLAS).is_some_and(rustgraph_texto::dar_cache) {
        eprintln!("ide: sin caché de letras (no hubo memoria)");
    }

    // ── Memoria grande ──
    let memoria = (|| {
        Some(Memoria {
            editores: reservar::<MaybeUninit<ide::EditorRanura>>(MAX_ARCHIVOS)?,
            textos: reservar::<u8>(MAX_ARCHIVOS * BYTES_EDITOR)?,
            lectura: reservar::<u8>(BYTES_ARCHIVO)?,
            nodos: reservar(MAX_NODOS)?,
            nombres: reservar::<u8>(BYTES_NOMBRES)?,
            celdas: reservar(CELDAS_TERMINAL)?,
            archivos: &mut reservar::<MaybeUninit<ide::DialogoArchivo>>(1)?[0],
            archivos_nombres: reservar::<u8>(rustgraph_interfaz::archivos::BANCO_NOMBRES)?,
            archivos_entradas: reservar::<rustgraph_interfaz::archivos::Entrada>(rustgraph_interfaz::archivos::MAX_ENTRADAS)?,
            git: reservar::<u8>(ide::git::BYTES_GIT)?,
            indice_entradas: reservar::<ide::indice::Entrada>(ide::indice::MAX_ENTRADAS)?,
            indice_banco: reservar::<u8>(ide::indice::BYTES_INDICE)?,
            busqueda_filas: reservar::<ide::busqueda::Fila>(ide::busqueda::MAX_FILAS)?,
            busqueda_banco: reservar::<u8>(ide::busqueda::BYTES_BUSQUEDA)?,
            ia: reservar::<u8>(ide::ia::BYTES_IA)?,
            campos: reservar::<rustgraph_logica::TensorWidget>(ide::CAMPOS)?,
        })
    })();
    let Some(memoria) = memoria else {
        eprintln!("ide: no hay memoria suficiente");
        return 3;
    };
    let casa = inicio();
    let mut app = App::nueva(w, h, memoria, casa.as_ref().map(|r| r.como_bytes()));

    // El teclado: el pedido, o el del sistema (sin él, el de EE. UU.).
    let teclado = teclado.or_else(teclado_del_sistema).unwrap_or_default();
    app.fijar_teclado(teclado);
    eprintln!("ide: teclado {:?}", teclado);

    // ── Entrada ──
    let mut ins = input::abrir_todos(w, h, app.cursor());
    if ins.iter().all(|i| i.is_none()) {
        eprintln!("ide: no se pudo abrir ningún /dev/input/event*.");
        eprintln!("     Agregá tu usuario al grupo 'input' (sudo usermod -aG input $USER) o ejecutalo con sudo.");
        return 4;
    }

    // ── Con sudo: lo de root ya está abierto; de acá en adelante, el usuario ──
    let usuario = volver_al_usuario();
    let entorno_hijos = usuario.as_ref().map_or(entorno_crudo(), |u| u.entorno());

    // El portapapeles compartido con las otras apps de RustGraph.
    static mut PORTAPAPELES: Option<rustgraph_portapapeles::Portapapeles> = None;
    let xdg = usuario.as_ref().and_then(|u| u.xdg()).or_else(|| entorno(b"XDG_RUNTIME_DIR"));
    if let Some(dir) = xdg {
        if let Ok(p) = rustgraph_portapapeles::Portapapeles::en(dir) {
            // SAFETY: se escribe una sola vez, antes de prestarlo; vive todo el programa.
            let p: &'static rustgraph_portapapeles::Portapapeles = unsafe {
                PORTAPAPELES = Some(p);
                (*core::ptr::addr_of!(PORTAPAPELES)).as_ref().unwrap_unchecked()
            };
            app.usar_portapapeles(p);
        }
    }

    // Los proyectos recientes.
    let recientes = ruta_configuracion(CONFIGURACION[0]);
    let mut buf = [0u8; 8192];
    if let Some(r) = recientes.as_ref() {
        if let Ok(n) = k::leer_archivo(r.con_cero(), &mut buf) {
            app.cargar_recientes(&buf[..n]);
        }
    }
    // El modelo de la IA que se eligió la última vez.
    let modelo_ia = ruta_configuracion(CONFIGURACION[1]);
    if let Some(r) = modelo_ia.as_ref() {
        if let Ok(n) = k::leer_archivo(r.con_cero(), &mut buf) {
            app.cargar_modelo_ia(&buf[..n]);
        }
    }
    if let Some(c) = carpeta {
        app.abrir_proyecto(c);
    }


    let mut interprete: Option<Interprete> = None;
    let mut salida = [0u8; 16 * 1024];
    let mut orden_git: Option<proceso::Hijo> = None;
    let mut tarea: Option<(ide::git::Tarea, proceso::Hijo)> = None;
    let mut conexion_ia: Option<ConexionIa> = None;
    loop {
        for inp in ins.iter_mut().flatten() {
            inp.fijar_posicion(app.cursor());
            while let Some(ev) = inp.leer_evento() {
                app.evento(&ev);
            }
        }
        if app.quiere_salir() {
            break;
        }
        // La terminal: un intérprete nuevo al abrir un proyecto.
        if app.tomar_pedido_shell() {
            if let Some(i) = interprete.take() {
                i.terminar();
            }
            if let Some(c) = app.proyecto() {
                let mut ruta = [0u8; 4096];
                let n = c.len().min(4096);
                ruta[..n].copy_from_slice(&c[..n]);
                let (col, fil) = app.tomar_tamano_terminal().unwrap_or((80, 24));
                interprete = Interprete::lanzar(&ruta[..n], col, fil, entorno_hijos);
                if interprete.is_none() {
                    app.recibir_terminal(b"\x1b[31mNo se pudo lanzar el interprete de ordenes.\x1b[0m\r\n");
                }
            }
        }
        if let Some(i) = interprete.as_ref() {
            if let Some((col, fil)) = app.tomar_tamano_terminal() {
                let _ = i.pty.tamano(fil, col);
            }
            match i.leer(&mut salida) {
                Some(n) => app.recibir_terminal(&salida[..n]),
                None => {
                    app.recibir_terminal(b"\r\n\x1b[33m[el interprete termino; se abre otro]\x1b[0m\r\n");
                    if let Some(i) = interprete.take() {
                        i.terminar();
                    }
                    // Uno nuevo en la misma carpeta (como al abrir el proyecto).
                    if let Some(c) = app.proyecto() {
                        let mut ruta = [0u8; 4096];
                        let n = c.len().min(4096);
                        ruta[..n].copy_from_slice(&c[..n]);
                        interprete = Interprete::lanzar(&ruta[..n], 80, 24, entorno_hijos);
                    }
                }
            }
        }
        if let Some(i) = interprete.as_ref() {
            let envio = app.terminal_para_enviar();
            if !envio.is_empty() {
                let n = k::write(i.pty.maestro, envio).unwrap_or(0);
                app.terminal_enviado(n);
            }
        }
        // Git: la orden del estado, cuando la app la pide; lo que sale, sin esperar.
        if orden_git.is_none() && app.pedido_git(k::monotonic_ns()) {
            let mut ruta = [0u8; 4096];
            let n = app.proyecto().map_or(0, |c| {
                let n = c.len().min(4096);
                ruta[..n].copy_from_slice(&c[..n]);
                n
            });
            orden_git = lanzar_git(&ruta[..n], entorno_hijos);
            if orden_git.is_none() {
                app.git_terminado(false);
            }
        }
        if let Some(h) = orden_git.as_ref() {
            loop {
                match h.leer(&mut salida) {
                    Ok(Some(0)) => break,
                    Ok(Some(n)) => app.recibir_git(&salida[..n]),
                    Ok(None) | Err(_) => {
                        let fin = orden_git.take().map(|h| h.terminar());
                        app.git_terminado(matches!(fin, Some(Ok(proceso::Fin::Codigo(0)))));
                        break;
                    }
                }
            }
        }
        // Una orden de git pedida desde el menú.
        if tarea.is_none() {
            if let Some(t) = app.tomar_tarea() {
                let mut ruta = [0u8; 4096];
                let n = app.proyecto().map_or(0, |c| {
                    let n = c.len().min(4096);
                    ruta[..n].copy_from_slice(&c[..n]);
                    n
                });
                let mut texto = [0u8; 260];
                let tt = app.texto_tarea();
                let nt = tt.len().min(texto.len());
                texto[..nt].copy_from_slice(&tt[..nt]);
                texto[texto.len() - 1] = 0;
                let mut clave = [0u8; 256];
                let nc = app.clave_tarea(&mut clave);
                let lanzado = lanzar_tarea(t.orden(), &ruta[..n], &texto, &clave[..nc], entorno_hijos, true);
                for b in clave.iter_mut() {
                    // SAFETY: escritura volátil a un byte propio (que el compilador no la saque).
                    unsafe { core::ptr::write_volatile(b, 0) };
                }
                app.olvidar_clave();
                match lanzado {
                    Some(h) => tarea = Some((t, h)),
                    None => app.tarea_terminada(t, false),
                }
            }
        }
        if let Some((_, h)) = tarea.as_ref() {
            loop {
                match h.leer(&mut salida) {
                    Ok(Some(0)) => break,
                    Ok(Some(n)) => app.recibir_tarea(&salida[..n]),
                    Ok(None) | Err(_) => {
                        if let Some((t, h)) = tarea.take() {
                            let fin = h.terminar();
                            app.tarea_terminada(t, matches!(fin, Ok(proceso::Fin::Codigo(0))));
                        }
                        break;
                    }
                }
            }
        }
        // Los recientes, cuando cambian.
        if let (Some(r), Some(n)) = (recientes.as_ref(), app.tomar_recientes(&mut buf)) {
            guardar_en(r, &buf[..n]);
        }
        // La IA local: el pedido, cuando lo hay; lo que responde, sin esperar.
        if conexion_ia.is_none() {
            if let Some(p) = app.tomar_pedido_ia() {
                conexion_ia = ConexionIa::abrir(p);
                if conexion_ia.is_none() {
                    app.ia_terminada(false);
                }
            }
        }
        if let Some(c) = conexion_ia.as_ref() {
            loop {
                if app.cortar_ia() {
                    if let Some(c) = conexion_ia.take() {
                        c.cerrar();
                    }
                    app.ia_terminada(false);
                    break;
                }
                match c.leer(&mut salida) {
                    LeidoIa::Nada => break,
                    LeidoIa::Datos(n) => app.recibir_ia(&salida[..n]),
                    LeidoIa::Fin(ok) => {
                        if let Some(c) = conexion_ia.take() {
                            c.cerrar();
                        }
                        app.ia_terminada(ok);
                        break;
                    }
                }
            }
        }
        if let (Some(r), Some(m)) = (modelo_ia.as_ref(), app.tomar_modelo_ia()) {
            guardar_en(r, m);
        }
        // Lo que cambió afuera (en la terminal, con otro programa).
        app.revisar_cambios();
        let s = d.back();
        if app.frame(&s, k::monotonic_ns()) {
            if let Err(e) = d.present() {
                eprintln!("ide: present falló: {e}");
                return 5;
            }
        } else {
            k::sleep_ns(REPOSO_NS);
        }
    }
    if let Some(i) = interprete.take() {
        i.terminar();
    }
    if let Some(h) = orden_git.take() {
        h.cortar();
    }
    if let Some((_, h)) = tarea.take() {
        let _ = h.terminar();
    }
    if let Some(c) = conexion_ia.take() {
        c.cerrar();
    }
    // Por las dudas: lo que haya quedado tecleado en la consola de atrás, se tira (que no se
    // ejecute como órdenes al volver).
    const TCFLSH: usize = 0x540B;
    const TCIFLUSH: usize = 0;
    let _ = k::ioctl(0, TCFLSH, TCIFLUSH);
    0
}
