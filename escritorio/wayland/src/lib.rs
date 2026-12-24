//! La ventana de RustGraph en un escritorio Wayland, sin libc ni bibliotecas.
//!
//! En la terminal real RustGraph es dueño de la placa de video (DRM) y lee el ratón y el teclado
//! directo (evdev). En un escritorio el dueño es el servidor de ventanas: la app pinta en su
//! memoria, se la pasa, y el ratón y el teclado le llegan por mensajes. Este módulo es ese
//! borde, y nada más: lo de arriba (los tensores, el bus, el dibujo) no cambia.
//!
//! ```text
//!   app ─▶ puerta ─▶ lienzo() ── píxeles en memoria compartida (memfd) ──▶ servidor
//!                    presentar() ─ attach, damage, commit ───────────────▶
//!   app ◀─ puerta ◀─ leer_evento() ◀─ ratón y teclado (wl_pointer, wl_keyboard) ◀─
//! ```
//!
//! El protocolo son mensajes binarios por un socket local (ver [`mensajes`]). Los objetos que
//! se usan: el registro, el compositor, la memoria compartida, el gestor de ventanas (xdg), la
//! superficie y su ventana, el asiento, el puntero y el teclado. La ventana tiene un tamaño
//! fijo (que se pueda estirar viene después) y dos búferes que se turnan.

#![no_std]

pub mod mensajes;

use bus::Evento;
use mensajes::Pedido;
use motor::Point2D;
use rustgraph_render::Surface;

/// Lo que puede fallar al abrir o al hablar con el servidor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Falla {
    /// No se pudo conectar al socket (el número del sistema).
    Conectar(i32),
    /// El servidor no ofrece algo que hace falta (su nombre).
    FaltaGlobal(&'static str),
    /// No hubo memoria compartida para los píxeles.
    SinMemoria,
    /// Se cortó la conexión o falló al enviar o recibir.
    Conexion(i32),
    /// El servidor dijo que hubo un error (el objeto y el código).
    Protocolo(u32, u32),
    /// Un pedido no entró en su lugar (un título demasiado largo).
    PedidoLargo,
    /// El tamaño pedido no sirve (cero o demasiado grande).
    Tamano,
}

impl core::fmt::Display for Falla {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Falla::Conectar(e) => write!(f, "no se pudo conectar al escritorio (error {e})"),
            Falla::FaltaGlobal(n) => write!(f, "el escritorio no ofrece {n}"),
            Falla::SinMemoria => write!(f, "no hubo memoria compartida para la ventana"),
            Falla::Conexion(e) => write!(f, "se cortó la conexión con el escritorio (error {e})"),
            Falla::Protocolo(o, c) => write!(f, "el escritorio dio un error (objeto {o}, código {c})"),
            Falla::PedidoLargo => write!(f, "un pedido no entró (¿el título es muy largo?)"),
            Falla::Tamano => write!(f, "el tamaño de la ventana no sirve"),
        }
    }
}

/// Lo más grande que se acepta, de lado.
pub const MAX_LADO: u32 = 8192;

/// Cuántos eventos se guardan hasta que la app los lea.
pub const MAX_EVENTOS: usize = 128;

/// Lo que se guarda de lo recibido que todavía no se leyó entero.
const ENTRADA: usize = 16 * 1024;

/// El formato de los píxeles: XRGB8888 (0x00RRGGBB, el mismo de RustGraph).
const XRGB8888: u32 = 1;
/// Con transparencia (para la sombra y las esquinas redondeadas): ARGB8888, 0xAARRGGBB con el
/// color ya multiplicado por su opacidad.
const ARGB8888: u32 = 0;
/// El modo del marco en que lo dibuja el escritorio (`zxdg_toplevel_decoration_v1`).
const MARCO_DEL_ESCRITORIO: u32 = 2;

/// Los códigos de los botones del ratón (los de evdev).
const BTN_IZQUIERDO: u32 = 0x110;
const BTN_DERECHO: u32 = 0x111;
const BTN_MEDIO: u32 = 0x112;

/// Los números de cada objeto: el display es siempre el 1; los demás los da la app.
#[derive(Copy, Clone, Default)]
struct Ids {
    registro: u32,
    /// El que dibuja los marcos, si el escritorio lo ofrece (y el marco de esta ventana).
    gestor_marcos: u32,
    marco: u32,
    compositor: u32,
    shm: u32,
    wm_base: u32,
    asiento: u32,
    superficie: u32,
    xdg_superficie: u32,
    ventana: u32,
    puntero: u32,
    teclado: u32,
    pool: u32,
    buferes: [u32; 2],
    sincro: u32,
    cuadro: u32,
}

/// Dónde queda el puntero cuando sale de la ventana: lejos de todo, para que nada quede
/// resaltado.
pub const FUERA: Point2D = Point2D::new(-10_000, -10_000);

/// Una ventana abierta en el escritorio.
pub struct Ventana {
    fd: i32,
    ids: Ids,
    siguiente_id: u32,
    entrada: [u8; ENTRADA],
    hay: usize,
    fds: [i32; kernel::MAX_FD_RECIBIDOS],
    cuantos_fd: usize,
    ancho: u32,
    alto: u32,
    pixeles: *mut u8,
    largo: usize,
    ocupado: [bool; 2],
    toca: usize,
    esperando_cuadro: bool,
    configurada: bool,
    sincro_hecha: bool,
    cerrar: bool,
    falla: Option<Falla>,
    eventos: [Evento; MAX_EVENTOS],
    primero: usize,
    cuantos: usize,
    perdidos: u32,
    puntero: Point2D,
    /// La serie del último botón apretado: el escritorio la pide para arrastrar la ventana.
    serie_boton: u32,
    /// Tiene el teclado: es la ventana de adelante.
    activa: bool,
    /// El margen alrededor de la ventana para su sombra (cero: sin sombra ni transparencia).
    sombra: u32,
    /// El escritorio dibuja el marco de la ventana (si no, lo dibuja la app).
    marco_escritorio: bool,
}

/// Lo que mide una ventana, según quién dibuje su marco.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Medidas {
    /// El ancho y el alto de lo de la app.
    pub contenido: (u32, u32),
    /// Si el marco lo dibuja la app: el alto de su barra de título y el margen de su sombra.
    pub barra: u32,
    pub sombra: u32,
}

impl Medidas {
    /// El tamaño de la ventana (lo que el escritorio acomoda) y el margen de la sombra: con el
    /// marco del escritorio, solo lo de la app y sin margen.
    pub const fn ventana(&self, marco_escritorio: bool) -> ((u32, u32), u32) {
        let (w, h) = self.contenido;
        if marco_escritorio { ((w, h), 0) } else { ((w, h + self.barra), self.sombra) }
    }
}

impl Ventana {
    /// Abre una ventana con el título `titulo` en el escritorio cuyo socket está en `ruta`
    /// (`$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY`). Espera a que el escritorio la acepte (su primera
    /// configuración).
    ///
    /// Primero le pregunta al escritorio si dibuja el marco ([`Ventana::marco_escritorio`]). Si
    /// lo dibuja, la ventana mide lo de la app. Si no, la app dibuja el suyo: la ventana suma la
    /// barra, y la memoria lleva el margen de la sombra alrededor, transparente, para dibujarla y
    /// redondear las esquinas; el escritorio sabe que la ventana es solo lo de adentro (para
    /// acomodarla y para los clics), y los puntos del ratón llegan ya sin el margen.
    pub fn abrir(ruta: &[u8], titulo: &[u8], medidas: Medidas) -> Result<Ventana, Falla> {
        let ((ancho, alto), sombra) = medidas.ventana(false);
        if medidas.contenido.0 == 0 || medidas.contenido.1 == 0 || ancho + 2 * sombra > MAX_LADO || alto + 2 * sombra > MAX_LADO {
            return Err(Falla::Tamano);
        }
        let mut v = Ventana::conectar(ruta)?;
        // 2. La superficie y su ventana, con su título y su tamaño fijo.
        v.ids.superficie = v.nuevo_id();
        v.enviar(Pedido::nuevo(v.ids.compositor, 0).uint(v.ids.superficie), None)?;
        v.ids.xdg_superficie = v.nuevo_id();
        v.enviar(Pedido::nuevo(v.ids.wm_base, 2).uint(v.ids.xdg_superficie).uint(v.ids.superficie), None)?;
        v.ids.ventana = v.nuevo_id();
        v.enviar(Pedido::nuevo(v.ids.xdg_superficie, 1).uint(v.ids.ventana), None)?;
        v.enviar(Pedido::nuevo(v.ids.ventana, 2).texto(titulo), None)?;
        v.enviar(Pedido::nuevo(v.ids.ventana, 3).texto(b"lincat.rustgraph"), None)?;
        // Se le pide al escritorio que dibuje el marco, si sabe: contesta en la configuración.
        if v.ids.gestor_marcos != 0 {
            v.ids.marco = v.nuevo_id();
            v.enviar(Pedido::nuevo(v.ids.gestor_marcos, 1).uint(v.ids.marco).uint(v.ids.ventana), None)?;
            v.enviar(Pedido::nuevo(v.ids.marco, 1).uint(MARCO_DEL_ESCRITORIO), None)?;
        }
        v.enviar(Pedido::nuevo(v.ids.superficie, 6), None)?;
        // 3. Se espera la primera configuración (con la respuesta sobre el marco).
        while !v.configurada {
            v.ida_y_vuelta()?;
        }
        // 4. Ya se sabe quién dibuja el marco: el tamaño fijo, la forma y la memoria. Vale desde
        //    el primer cuadro.
        let ((va, vh), sombra) = medidas.ventana(v.marco_escritorio);
        v.sombra = sombra;
        v.ancho = va + 2 * sombra;
        v.alto = vh + 2 * sombra;
        let (va, vh) = (va as i32, vh as i32);
        v.enviar(Pedido::nuevo(v.ids.ventana, 7).int(va).int(vh), None)?;
        v.enviar(Pedido::nuevo(v.ids.ventana, 8).int(va).int(vh), None)?;
        if sombra > 0 {
            // La ventana es lo de adentro del margen: para acomodarla y para recibir los clics
            // (un clic en la sombra va a lo que esté detrás).
            let m = sombra as i32;
            v.enviar(Pedido::nuevo(v.ids.xdg_superficie, 3).int(m).int(m).int(va).int(vh), None)?;
            let region = v.nuevo_id();
            v.enviar(Pedido::nuevo(v.ids.compositor, 1).uint(region), None)?;
            v.enviar(Pedido::nuevo(region, 1).int(m).int(m).int(va).int(vh), None)?;
            v.enviar(Pedido::nuevo(v.ids.superficie, 5).uint(region), None)?;
            v.enviar(Pedido::nuevo(region, 0), None)?;
        }
        // La memoria de los píxeles: dos búferes seguidos en un archivo en memoria.
        v.preparar_buferes()?;
        Ok(v)
    }

    /// ¿El escritorio de `ruta` sabe dibujar el marco de las ventanas? Se pregunta sin abrir
    /// ninguna (se conecta, mira lo que ofrece y se va).
    pub fn ofrece_marcos(ruta: &[u8]) -> Result<bool, Falla> {
        Ok(Ventana::conectar(ruta)?.ids.gestor_marcos != 0)
    }

    /// Se conecta al escritorio y se ata a lo que hace falta de lo que ofrece.
    fn conectar(ruta: &[u8]) -> Result<Ventana, Falla> {
        let fd = kernel::unix_conectar(ruta).map_err(|e| Falla::Conectar(e.0))?;
        let mut v = Ventana {
            fd,
            ids: Ids::default(),
            siguiente_id: 2,
            entrada: [0; ENTRADA],
            hay: 0,
            fds: [-1; kernel::MAX_FD_RECIBIDOS],
            cuantos_fd: 0,
            ancho: 0,
            alto: 0,
            pixeles: core::ptr::null_mut(),
            largo: 0,
            ocupado: [false; 2],
            toca: 0,
            esperando_cuadro: false,
            configurada: false,
            sincro_hecha: false,
            cerrar: false,
            falla: None,
            eventos: [Evento::Nulo; MAX_EVENTOS],
            primero: 0,
            cuantos: 0,
            perdidos: 0,
            puntero: Point2D::new(0, 0),
            serie_boton: 0,
            activa: false,
            sombra: 0,
            marco_escritorio: false,
        };
        // 1. El registro: qué ofrece el escritorio. Se ata a lo que hace falta al irlo viendo.
        v.ids.registro = v.nuevo_id();
        v.enviar(Pedido::nuevo(1, 1).uint(v.ids.registro), None)?;
        v.ida_y_vuelta()?;
        for (id, nombre) in [(v.ids.compositor, "wl_compositor"), (v.ids.shm, "wl_shm"), (v.ids.wm_base, "xdg_wm_base")] {
            if id == 0 {
                return Err(Falla::FaltaGlobal(nombre));
            }
        }
        Ok(v)
    }

    /// El ancho y el alto de la ventana (sin el margen de la sombra).
    pub const fn tamano(&self) -> (u32, u32) {
        (self.ancho - 2 * self.sombra, self.alto - 2 * self.sombra)
    }

    /// ¿El marco lo dibuja el escritorio? Si no, lo dibuja la app.
    pub const fn marco_escritorio(&self) -> bool {
        self.marco_escritorio
    }

    /// El margen de la sombra: el lienzo es así de más grande por cada lado.
    pub const fn sombra(&self) -> u32 {
        self.sombra
    }

    /// El ancho y el alto de cada búfer: la ventana más el margen de la sombra.
    pub const fn tamano_bufer(&self) -> (u32, u32) {
        (self.ancho, self.alto)
    }

    /// Hace `pintar` en los píxeles de los dos búferes: para lo que no cambia nunca, como la
    /// sombra, que se pinta una sola vez en cada uno.
    pub fn en_cada_bufer(&mut self, mut pintar: impl FnMut(&mut [u32])) {
        for k in 0..2 {
            if let Some(px) = self.bufer(k) {
                pintar(px);
            }
        }
    }

    /// Los píxeles del último lienzo dado por `lienzo` (para retocarlos antes de presentar).
    pub fn pixeles(&mut self) -> Option<&mut [u32]> {
        self.bufer(self.toca)
    }

    /// Que el escritorio abra su menú de la ventana (minimizar, mover…) en el punto `p` de la
    /// ventana. Se llama al apretar el botón derecho sobre la barra.
    pub fn menu(&mut self, p: Point2D) -> Result<(), Falla> {
        let (v, a, serie) = (self.ids.ventana, self.ids.asiento, self.serie_boton);
        if a == 0 {
            return Ok(());
        }
        let m = self.sombra as i32;
        self.enviar(Pedido::nuevo(v, 4).uint(a).uint(serie).int(p.x + m).int(p.y + m), None)
    }

    /// ¿El escritorio pidió cerrarla (la cruz, Alt+F4)?
    pub const fn pidio_cerrar(&self) -> bool {
        self.cerrar
    }

    /// ¿Es la ventana de adelante (la que recibe el teclado)?
    pub const fn activa(&self) -> bool {
        self.activa
    }

    /// El escritorio mueve la ventana con el ratón hasta que se suelte el botón. Se llama al
    /// apretar sobre la barra de título.
    pub fn arrastrar(&mut self) -> Result<(), Falla> {
        let (v, a, serie) = (self.ids.ventana, self.ids.asiento, self.serie_boton);
        if a == 0 {
            return Ok(());
        }
        self.enviar(Pedido::nuevo(v, 5).uint(a).uint(serie), None)
    }

    /// La ventana se esconde en el escritorio (sigue abierta).
    pub fn minimizar(&mut self) -> Result<(), Falla> {
        let v = self.ids.ventana;
        self.enviar(Pedido::nuevo(v, 13), None)
    }

    /// Cuántos eventos se perdieron porque la app no los leyó a tiempo (cero, si todo bien).
    pub const fn perdidos(&self) -> u32 {
        self.perdidos
    }

    /// Atiende lo que mandó el escritorio, sin esperar: los eventos quedan para `leer_evento`.
    pub fn atender(&mut self) -> Result<(), Falla> {
        self.recibir()?;
        match self.falla {
            Some(f) => Err(f),
            None => Ok(()),
        }
    }

    /// El siguiente evento del ratón o del teclado.
    pub fn leer_evento(&mut self) -> Option<Evento> {
        if self.cuantos == 0 {
            return None;
        }
        let e = self.eventos[self.primero];
        self.primero = (self.primero + 1) % MAX_EVENTOS;
        self.cuantos -= 1;
        Some(e)
    }

    /// Un lienzo libre para dibujar, si hay: el escritorio puede tener los dos en uso, o todavía
    /// no pidió el cuadro siguiente.
    pub fn lienzo(&mut self) -> Option<Surface> {
        if self.esperando_cuadro || self.pixeles.is_null() {
            return None;
        }
        let k = (0..2).map(|i| (self.toca + i) % 2).find(|&k| !self.ocupado[k])?;
        self.toca = k;
        let px = self.ancho as usize * self.alto as usize;
        // SAFETY: la memoria mide dos búferes de ancho × alto píxeles y vive con la ventana.
        Some(unsafe { Surface::new((self.pixeles as *mut u32).add(k * px), self.ancho, self.alto, self.ancho, 16, 8, 0) })
    }

    /// Muestra lo dibujado en el último lienzo: lo entrega entero y pide aviso del cuadro
    /// siguiente.
    pub fn presentar(&mut self) -> Result<(), Falla> {
        let k = self.toca;
        self.ocupado[k] = true;
        self.toca = (k + 1) % 2;
        self.ids.cuadro = self.nuevo_id();
        self.esperando_cuadro = true;
        let (s, b) = (self.ids.superficie, self.ids.buferes[k]);
        self.enviar(Pedido::nuevo(s, 3).uint(self.ids.cuadro), None)?;
        self.enviar(Pedido::nuevo(s, 1).uint(b).int(0).int(0), None)?;
        self.enviar(Pedido::nuevo(s, 2).int(0).int(0).int(self.ancho as i32).int(self.alto as i32), None)?;
        self.enviar(Pedido::nuevo(s, 6), None)
    }

    // ── Por dentro ──────────────────────────────────────────────────────

    /// Los píxeles del búfer `k`.
    fn bufer(&mut self, k: usize) -> Option<&mut [u32]> {
        if self.pixeles.is_null() {
            return None;
        }
        let px = self.ancho as usize * self.alto as usize;
        // SAFETY: la memoria mide dos búferes de ancho × alto píxeles, alineada a página, y vive
        // con la ventana; el préstamo de `self` impide pedir otro a la vez.
        Some(unsafe { core::slice::from_raw_parts_mut((self.pixeles as *mut u32).add(k * px), px) })
    }

    /// Un punto de la superficie, en la ventana (sin el margen de la sombra).
    const fn sin_margen(&self, x: i32, y: i32) -> Point2D {
        Point2D::new(x - self.sombra as i32, y - self.sombra as i32)
    }

    fn nuevo_id(&mut self) -> u32 {
        let id = self.siguiente_id;
        self.siguiente_id += 1;
        id
    }

    fn enviar(&mut self, mut p: Pedido, fd: Option<i32>) -> Result<(), Falla> {
        if p.roto {
            return Err(Falla::PedidoLargo);
        }
        let b = p.bytes();
        let mut hecho = 0;
        let mut con_fd = fd;
        while hecho < b.len() {
            match kernel::enviar_con_fd(self.fd, &b[hecho..], con_fd) {
                Ok(n) => {
                    hecho += n;
                    con_fd = None;
                }
                Err(kernel::Errno(kernel::EAGAIN)) => kernel::sleep_ns(100_000),
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
        Ok(())
    }

    /// Pide una sincronía y atiende hasta que vuelve: todo lo pedido antes ya pasó.
    fn ida_y_vuelta(&mut self) -> Result<(), Falla> {
        self.ids.sincro = self.nuevo_id();
        self.sincro_hecha = false;
        self.enviar(Pedido::nuevo(1, 0).uint(self.ids.sincro), None)?;
        let limite = kernel::monotonic_ns() + 5_000_000_000;
        while !self.sincro_hecha {
            self.recibir()?;
            if let Some(f) = self.falla {
                return Err(f);
            }
            if kernel::monotonic_ns() > limite {
                return Err(Falla::Conexion(kernel::ETIMEDOUT));
            }
            if !self.sincro_hecha {
                kernel::sleep_ns(200_000);
            }
        }
        Ok(())
    }

    fn preparar_buferes(&mut self) -> Result<(), Falla> {
        let uno = self.ancho as usize * self.alto as usize * 4;
        let largo = uno * 2;
        let memfd = kernel::memfd_crear(b"rustgraph-ventana").map_err(|_| Falla::SinMemoria)?;
        if kernel::ftruncate(memfd, largo as u64).is_err() {
            let _ = kernel::close(memfd);
            return Err(Falla::SinMemoria);
        }
        let Ok(p) = kernel::mmap_fd(memfd, largo, 0) else {
            let _ = kernel::close(memfd);
            return Err(Falla::SinMemoria);
        };
        self.pixeles = p;
        self.largo = largo;
        self.ids.pool = self.nuevo_id();
        let pedido = Pedido::nuevo(self.ids.shm, 0).uint(self.ids.pool).int(largo as i32);
        let r = self.enviar(pedido, Some(memfd));
        // El escritorio ya tiene su copia del fd.
        let _ = kernel::close(memfd);
        r?;
        for k in 0..2 {
            let id = self.nuevo_id();
            self.ids.buferes[k] = id;
            let p = Pedido::nuevo(self.ids.pool, 0)
                .uint(id)
                .int((k * uno) as i32)
                .int(self.ancho as i32)
                .int(self.alto as i32)
                .int(self.ancho as i32 * 4)
                .uint(if self.sombra > 0 { ARGB8888 } else { XRGB8888 });
            self.enviar(p, None)?;
        }
        Ok(())
    }

    /// Lee lo que haya y atiende cada evento entero.
    fn recibir(&mut self) -> Result<(), Falla> {
        loop {
            let mut fds = [-1; kernel::MAX_FD_RECIBIDOS];
            let libre = &mut self.entrada[self.hay..];
            if libre.is_empty() {
                return Err(Falla::Conexion(0));
            }
            match kernel::recibir_con_fds(self.fd, libre, &mut fds) {
                Ok((0, _)) => return Err(Falla::Conexion(0)),
                Ok((n, k)) => {
                    self.hay += n;
                    for &f in &fds[..k] {
                        if self.cuantos_fd < self.fds.len() {
                            self.fds[self.cuantos_fd] = f;
                            self.cuantos_fd += 1;
                        } else {
                            let _ = kernel::close(f);
                        }
                    }
                }
                Err(kernel::Errno(kernel::EAGAIN)) => break,
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
        // Cada evento entero, en orden; lo que queda a medias se corre al principio.
        let mut i = 0;
        while let Some((objeto, op, largo)) = mensajes::cabecera(&self.entrada[i..self.hay]) {
            let mut copia = [0u8; 1024];
            let n = largo.min(copia.len());
            copia[..n].copy_from_slice(&self.entrada[i..i + n]);
            if let Some((e, _)) = mensajes::Evento::leer(&copia[..n]) {
                self.atender_evento(objeto, op, e)?;
            }
            i += largo;
        }
        self.entrada.copy_within(i..self.hay, 0);
        self.hay -= i;
        Ok(())
    }

    /// Saca el primer fd recibido.
    fn tomar_fd(&mut self) -> Option<i32> {
        if self.cuantos_fd == 0 {
            return None;
        }
        let f = self.fds[0];
        self.fds.copy_within(1..self.cuantos_fd, 0);
        self.cuantos_fd -= 1;
        Some(f)
    }

    fn poner(&mut self, e: Evento) {
        if self.cuantos == MAX_EVENTOS {
            self.perdidos = self.perdidos.saturating_add(1);
            return;
        }
        self.eventos[(self.primero + self.cuantos) % MAX_EVENTOS] = e;
        self.cuantos += 1;
    }

    fn atender_evento(&mut self, objeto: u32, op: u16, mut e: mensajes::Evento<'_>) -> Result<(), Falla> {
        let ids = self.ids;
        match (objeto, op) {
            // wl_display.error
            (1, 0) => {
                let o = e.uint();
                let c = e.uint();
                self.falla = Some(Falla::Protocolo(o, c));
            }
            // wl_registry.global: se ata a lo que hace falta.
            (o, 0) if o == ids.registro => {
                let nombre = e.uint();
                let interfaz = e.texto();
                let version = e.uint();
                let (ya, max) = match interfaz {
                    b"wl_compositor" => (ids.compositor, 4),
                    b"wl_shm" => (ids.shm, 1),
                    b"xdg_wm_base" => (ids.wm_base, 1),
                    b"wl_seat" => (ids.asiento, 4),
                    b"zxdg_decoration_manager_v1" => (ids.gestor_marcos, 1),
                    _ => return Ok(()),
                };
                if ya != 0 {
                    return Ok(());
                }
                let id = self.nuevo_id();
                match interfaz {
                    b"wl_compositor" => self.ids.compositor = id,
                    b"wl_shm" => self.ids.shm = id,
                    b"xdg_wm_base" => self.ids.wm_base = id,
                    b"wl_seat" => self.ids.asiento = id,
                    _ => self.ids.gestor_marcos = id,
                }
                let p = Pedido::nuevo(ids.registro, 0).uint(nombre).texto(interfaz).uint(version.min(max)).uint(id);
                self.enviar(p, None)?;
            }
            // wl_callback.done: la sincronía o el aviso del cuadro.
            (o, 0) if o == ids.sincro && o != 0 => self.sincro_hecha = true,
            (o, 0) if o == ids.cuadro && o != 0 => self.esperando_cuadro = false,
            // xdg_wm_base.ping → pong.
            (o, 0) if o == ids.wm_base => {
                let serie = e.uint();
                self.enviar(Pedido::nuevo(ids.wm_base, 3).uint(serie), None)?;
            }
            // xdg_surface.configure → ack.
            (o, 0) if o == ids.xdg_superficie => {
                let serie = e.uint();
                self.enviar(Pedido::nuevo(ids.xdg_superficie, 4).uint(serie), None)?;
                self.configurada = true;
            }
            // zxdg_toplevel_decoration_v1.configure: quién dibuja el marco.
            (o, 0) if o == ids.marco && o != 0 => self.marco_escritorio = e.uint() == MARCO_DEL_ESCRITORIO,
            // xdg_toplevel.close
            (o, 1) if o == ids.ventana => self.cerrar = true,
            // wl_buffer.release
            (o, 0) if o == ids.buferes[0] => self.ocupado[0] = false,
            (o, 0) if o == ids.buferes[1] => self.ocupado[1] = false,
            // wl_seat.capabilities: el puntero (1) y el teclado (2).
            (o, 0) if o == ids.asiento => {
                let que = e.uint();
                if que & 1 != 0 && ids.puntero == 0 {
                    self.ids.puntero = self.nuevo_id();
                    self.enviar(Pedido::nuevo(ids.asiento, 0).uint(self.ids.puntero), None)?;
                }
                if que & 2 != 0 && ids.teclado == 0 {
                    self.ids.teclado = self.nuevo_id();
                    self.enviar(Pedido::nuevo(ids.asiento, 1).uint(self.ids.teclado), None)?;
                }
            }
            // wl_pointer: enter, motion, button, axis.
            (o, 0) if o == ids.puntero && o != 0 => {
                let serie = e.uint();
                let _superficie = e.uint();
                self.puntero = self.sin_margen(e.fijo(), e.fijo());
                // RustGraph dibuja su propio puntero: el del escritorio se esconde.
                self.enviar(Pedido::nuevo(ids.puntero, 0).uint(serie).uint(0).int(0).int(0), None)?;
                self.poner(Evento::MouseMove(self.puntero));
            }
            // wl_pointer.leave: el puntero salió de la ventana.
            (o, 1) if o == ids.puntero && o != 0 => {
                self.puntero = FUERA;
                self.poner(Evento::MouseMove(FUERA));
            }
            (o, 2) if o == ids.puntero && o != 0 => {
                let _tiempo = e.uint();
                self.puntero = self.sin_margen(e.fijo(), e.fijo());
                self.poner(Evento::MouseMove(self.puntero));
            }
            (o, 3) if o == ids.puntero && o != 0 => {
                let serie = e.uint();
                let _tiempo = e.uint();
                let boton = e.uint();
                let apretado = e.uint() == 1;
                if apretado {
                    self.serie_boton = serie;
                }
                let p = self.puntero;
                let ev = match (boton, apretado) {
                    (BTN_IZQUIERDO, true) => Evento::MouseClick(p),
                    (BTN_IZQUIERDO, false) => Evento::MouseSuelto(p),
                    (BTN_DERECHO, true) => Evento::MouseAuxClick(p),
                    (BTN_MEDIO, true) => Evento::MouseMedio(p),
                    (BTN_MEDIO, false) => Evento::MouseMedioSuelto(p),
                    _ => return Ok(()),
                };
                self.poner(ev);
            }
            (o, 4) if o == ids.puntero && o != 0 => {
                let _tiempo = e.uint();
                let eje = e.uint();
                let valor = e.int();
                // Solo la rueda vertical: para abajo es positivo; en RustGraph, -1.
                if eje == 0 && valor != 0 {
                    self.poner(Evento::Rueda(if valor > 0 { -1 } else { 1 }));
                }
            }
            // wl_keyboard: keymap (su fd se cierra: el teclado es el propio de RustGraph) y key.
            (o, 0) if o == ids.teclado && o != 0 => {
                if let Some(f) = self.tomar_fd() {
                    let _ = kernel::close(f);
                }
            }
            // wl_keyboard.enter y leave: la ventana pasa adelante o atrás.
            (o, 1) if o == ids.teclado && o != 0 => self.activa = true,
            (o, 2) if o == ids.teclado && o != 0 => self.activa = false,
            (o, 3) if o == ids.teclado && o != 0 => {
                let _serie = e.uint();
                let _tiempo = e.uint();
                let tecla = e.uint();
                let estado = e.uint();
                self.poner(if estado == 1 { Evento::TeclaPresionada(tecla) } else { Evento::TeclaLiberada(tecla) });
            }
            _ => {}
        }
        Ok(())
    }
}

impl Drop for Ventana {
    fn drop(&mut self) {
        if !self.pixeles.is_null() {
            // SAFETY: la memoria se mapeó con este largo y nadie más la usa.
            let _ = unsafe { kernel::munmap(self.pixeles, self.largo) };
        }
        let _ = kernel::close(self.fd);
    }
}

#[cfg(test)]
mod tests {
    use super::Medidas;

    #[test]
    fn las_medidas_segun_quien_dibuja_el_marco() {
        let m = Medidas { contenido: (1280, 800), barra: 47, sombra: 28 };
        assert_eq!(m.ventana(true), ((1280, 800), 0), "el escritorio dibuja el marco: solo la app");
        assert_eq!(m.ventana(false), ((1280, 847), 28), "lo dibuja la app: la barra y la sombra");
    }
}
