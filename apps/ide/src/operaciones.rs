//! **Las operaciones del explorador** sobre el disco: crear un archivo o una carpeta, renombrar,
//! copiar (archivos y carpetas enteras) y mandar a la papelera.
//!
//! Nada pisa ni borra: crear y renombrar fallan si el nombre ya existe; pegar busca un nombre
//! libre («_copia», «_copia2»…); eliminar **manda a la papelera del usuario** (la de los
//! escritorios de Linux: `~/.local/share/Trash`), de donde se puede recuperar.
//! Sin libc ni memoria dinámica: syscalls y búferes fijos.

use kernel::{self as k, Errno, Res, Ruta, TipoEntrada};

/// Hasta cuántas carpetas de hondo se copia.
pub const HONDO_MAXIMO: u32 = 32;
/// Por carpeta, al copiar: hasta cuántas entradas y cuántos bytes de nombres.
const ENTRADAS_POR_CARPETA: usize = 512;
const NOMBRES_POR_CARPETA: usize = 16 * 1024;

const EEXIST: Errno = Errno(k::EEXIST);
/// «Demasiadas»: la carpeta tiene más entradas de las que se copian de una vez, o es muy honda.
pub const DEMASIADO: Errno = Errno(7);
/// «Adentro de sí misma»: pegar una carpeta dentro de ella.
pub const ADENTRO: Errno = Errno(22);

/// ¿Existe la ruta?
pub fn existe(r: &Ruta) -> bool {
    k::estado(r.con_cero()).is_ok()
}

/// Un archivo vacío nuevo. Falla si ya existe.
pub fn crear_archivo(r: &Ruta) -> Res<()> {
    let fd = k::open_modo(r.con_cero(), k::O_WRONLY | k::O_CREAT | k::O_EXCL | k::O_CLOEXEC, 0o644)?;
    k::close(fd)
}

/// Una carpeta nueva. Falla si ya existe.
pub fn crear_carpeta(r: &Ruta) -> Res<()> {
    k::crear_carpeta(r.con_cero(), 0o755)
}

/// Renombra `de` a `a` (en la misma carpeta o en otra del mismo disco). Falla si `a` existe.
pub fn renombrar(de: &Ruta, a: &Ruta) -> Res<()> {
    if existe(a) {
        return Err(EEXIST);
    }
    k::renombrar(de.con_cero(), a.con_cero())
}

/// Un nombre libre en `carpeta` para `nombre`: el mismo si no existe; si no, con «_copia»,
/// «_copia2»… antes de la extensión (`main.rs` → `main_copia.rs`).
pub fn nombre_libre(carpeta: &Ruta, nombre: &[u8]) -> Option<Ruta> {
    let punto = nombre.iter().rposition(|&c| c == b'.').filter(|&i| i > 0);
    let (base, ext) = match punto {
        Some(i) => (&nombre[..i], &nombre[i..]),
        None => (nombre, &b""[..]),
    };
    for n in 0..100u32 {
        let mut r = carpeta.clone();
        r.unir(base).ok()?;
        if n > 0 {
            r.agregar(b"_copia").ok()?;
            if n > 1 {
                let mut num = [0u8; 4];
                let t = escribir_numero(n, &mut num);
                r.agregar(t).ok()?;
            }
        }
        r.agregar(ext).ok()?;
        if !existe(&r) {
            return Some(r);
        }
    }
    None
}

/// ¿Es `adentro` la misma ruta que `carpeta` o algo dentro de ella?
pub fn esta_dentro(adentro: &[u8], carpeta: &[u8]) -> bool {
    adentro == carpeta || (adentro.len() > carpeta.len() && adentro.starts_with(carpeta) && adentro[carpeta.len()] == b'/')
}

/// Copia `de` (un archivo o una carpeta entera) a `a`, que no tiene que existir. `buf` es el
/// búfer de lectura. Conserva los permisos.
pub fn copiar(de: &Ruta, a: &Ruta, buf: &mut [u8]) -> Res<()> {
    if esta_dentro(a.como_bytes(), de.como_bytes()) {
        return Err(ADENTRO);
    }
    copiar_en(de, a, buf, 0)
}

fn copiar_en(de: &Ruta, a: &Ruta, buf: &mut [u8], hondo: u32) -> Res<()> {
    let e = k::estado(de.con_cero())?;
    if e.tipo != TipoEntrada::Carpeta {
        return copiar_archivo(de, a, e.permisos, buf);
    }
    if hondo >= HONDO_MAXIMO {
        return Err(DEMASIADO);
    }
    k::crear_carpeta(a.con_cero(), e.permisos | 0o700)?;
    // Primero la lista (los nombres), después cada uno.
    let mut nombres = [0u8; NOMBRES_POR_CARPETA];
    let mut entradas = [(0u16, 0u16); ENTRADAS_POR_CARPETA];
    let (mut n, mut usados, mut de_mas) = (0usize, 0usize, false);
    k::listar_carpeta(de.con_cero(), |nombre, _| {
        if n == ENTRADAS_POR_CARPETA || usados + nombre.len() > NOMBRES_POR_CARPETA {
            de_mas = true;
            return;
        }
        nombres[usados..usados + nombre.len()].copy_from_slice(nombre);
        entradas[n] = (usados as u16, nombre.len() as u16);
        usados += nombre.len();
        n += 1;
    })?;
    if de_mas {
        return Err(DEMASIADO);
    }
    for &(i, l) in &entradas[..n] {
        let nombre = &nombres[i as usize..i as usize + l as usize];
        let (mut d, mut h) = (de.clone(), a.clone());
        d.unir(nombre)?;
        h.unir(nombre)?;
        copiar_en(&d, &h, buf, hondo + 1)?;
    }
    Ok(())
}

fn copiar_archivo(de: &Ruta, a: &Ruta, permisos: u32, buf: &mut [u8]) -> Res<()> {
    let origen = k::open(de.con_cero(), k::O_RDONLY | k::O_CLOEXEC)?;
    let r = (|| {
        let destino = k::open_modo(a.con_cero(), k::O_WRONLY | k::O_CREAT | k::O_EXCL | k::O_CLOEXEC, permisos)?;
        let r = (|| loop {
            let n = k::leer_hasta(origen, buf)?;
            if n == 0 {
                return Ok(());
            }
            k::escribir_todo(destino, &buf[..n])?;
            if n < buf.len() {
                return Ok(());
            }
        })();
        k::close(destino)?;
        r
    })();
    let _ = k::close(origen);
    r
}

// ── La papelera ──────────────────────────────────────────────────────

/// Manda `r` a la papelera del usuario (`$XDG_DATA_HOME/Trash` o `inicio/.local/share/Trash`):
/// se mueve a `files/` y se anota de dónde vino y cuándo en `info/<nombre>.trashinfo`, como
/// en los escritorios de Linux. Si la papelera está en otro disco no se puede mover: da error
/// y no se toca nada.
pub fn a_la_papelera(r: &Ruta, papelera: &Ruta, ahora_unix: i64) -> Res<()> {
    let (mut archivos, mut info) = (papelera.clone(), papelera.clone());
    archivos.unir(b"files")?;
    info.unir(b"info")?;
    crear_carpetas(&archivos)?;
    crear_carpetas(&info)?;
    // Un nombre libre en la papelera: «nombre», «nombre.2»…
    let nombre = nombre_de(r.como_bytes());
    let mut n = 1u32;
    let (destino, ficha) = loop {
        let (mut destino, mut ficha) = (archivos.clone(), info.clone());
        destino.unir(nombre)?;
        ficha.unir(nombre)?;
        if n > 1 {
            let mut num = [0u8; 4];
            let t = escribir_numero(n, &mut num);
            destino.agregar(b".")?;
            destino.agregar(t)?;
            ficha.agregar(b".")?;
            ficha.agregar(t)?;
        }
        ficha.agregar(b".trashinfo")?;
        if !existe(&destino) && !existe(&ficha) {
            break (destino, ficha);
        }
        n += 1;
        if n > 999 {
            return Err(EEXIST);
        }
    };
    // Primero la ficha (como pide la norma de la papelera), después mover.
    let fd = k::open_modo(ficha.con_cero(), k::O_WRONLY | k::O_CREAT | k::O_EXCL | k::O_CLOEXEC, 0o600)?;
    let mut texto = [0u8; 3 * 4096 + 128];
    let m = ficha_trashinfo(r.como_bytes(), ahora_unix, &mut texto);
    let escrito = k::escribir_todo(fd, &texto[..m]);
    k::close(fd)?;
    if let Err(e) = escrito.and_then(|_| k::renombrar(r.con_cero(), destino.con_cero())) {
        let _ = k::borrar(ficha.con_cero());
        return Err(e);
    }
    Ok(())
}

/// Crea la carpeta y las de arriba que falten.
fn crear_carpetas(r: &Ruta) -> Res<()> {
    let b = r.como_bytes();
    for (i, &c) in b.iter().enumerate().skip(1) {
        if c == b'/' {
            let parte = Ruta::de(&b[..i])?;
            let _ = k::crear_carpeta(parte.con_cero(), 0o700);
        }
    }
    match k::crear_carpeta(r.con_cero(), 0o700) {
        Err(e) if e != EEXIST => Err(e),
        _ => Ok(()),
    }
}

/// El texto de `.trashinfo`: la ruta (con los caracteres raros como %XX) y la fecha.
pub fn ficha_trashinfo(ruta: &[u8], ahora_unix: i64, salida: &mut [u8]) -> usize {
    let mut n = 0;
    let mut poner = |b: &[u8]| {
        let l = b.len().min(salida.len() - n);
        salida[n..n + l].copy_from_slice(&b[..l]);
        n += l;
    };
    poner(b"[Trash Info]\nPath=");
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &c in ruta {
        if c.is_ascii_alphanumeric() || b"-_.~/".contains(&c) {
            poner(&[c]);
        } else {
            poner(&[b'%', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]]);
        }
    }
    poner(b"\nDeletionDate=");
    let (a, me, d, h, mi, s) = fecha(ahora_unix);
    let mut f = [0u8; 19];
    let dos = |v: i64, b: &mut [u8]| {
        b[0] = b'0' + (v / 10 % 10) as u8;
        b[1] = b'0' + (v % 10) as u8;
    };
    dos(a / 100, &mut f[0..2]);
    dos(a % 100, &mut f[2..4]);
    f[4] = b'-';
    dos(me, &mut f[5..7]);
    f[7] = b'-';
    dos(d, &mut f[8..10]);
    f[10] = b'T';
    dos(h, &mut f[11..13]);
    f[13] = b':';
    dos(mi, &mut f[14..16]);
    f[16] = b':';
    dos(s, &mut f[17..19]);
    poner(&f);
    poner(b"\n");
    n
}

/// Segundos desde 1970 → (año, mes, día, hora, minuto, segundo), en UTC.
pub fn fecha(t: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (dias, resto) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Días desde 1970 → fecha civil (el algoritmo de los días contados desde el año 0).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, resto / 3600, resto / 60 % 60, resto % 60)
}

/// El nombre (lo de después de la última `/`).
pub fn nombre_de(ruta: &[u8]) -> &[u8] {
    let r = ruta.strip_suffix(b"/").unwrap_or(ruta);
    match r.iter().rposition(|&c| c == b'/') {
        Some(i) => &r[i + 1..],
        None => r,
    }
}

fn escribir_numero(mut n: u32, buf: &mut [u8; 4]) -> &[u8] {
    let mut i = 4;
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 || i == 0 {
            return &buf[i..];
        }
    }
}
