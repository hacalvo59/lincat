//! **Vigilar archivos y carpetas (inotify):** el kernel avisa cuando algo cambia (se escribió,
//! se creó, se borró o se movió un archivo), sin mirar el disco una y otra vez. Syscalls
//! directos, sin libc ni memoria dinámica.
//!
//! - [`Vigilante::nuevo`] abre la cola de avisos (sin bloquear: leer cuando no hay nada da 0).
//! - [`Vigilante::vigilar`] suma una ruta con lo que interesa de ella (`que`, las `IN_*`).
//! - [`Vigilante::leer`] entrega cada aviso como un [`Cambio`] (qué ruta vigilada, qué pasó y,
//!   en una carpeta, el nombre del archivo).
//! - [`Vigilante::fd`] sirve para esperarlo con `epoll`, junto con el resto de la app.

use crate::{check, close, read, syscall6, Errno, Res, EAGAIN, O_CLOEXEC, O_NONBLOCK};

#[cfg(target_arch = "x86_64")]
mod nr {
    pub const INOTIFY_INIT1: usize = 294;
    pub const INOTIFY_ADD_WATCH: usize = 254;
    pub const INOTIFY_RM_WATCH: usize = 255;
}

#[cfg(target_arch = "aarch64")]
mod nr {
    pub const INOTIFY_INIT1: usize = 26;
    pub const INOTIFY_ADD_WATCH: usize = 27;
    pub const INOTIFY_RM_WATCH: usize = 28;
}

// Qué avisa (include/uapi/linux/inotify.h).
/// Se leyó el archivo.
pub const IN_ACCESS: u32 = 0x0000_0001;
/// Se escribió.
pub const IN_MODIFY: u32 = 0x0000_0002;
/// Cambiaron sus permisos, fechas o dueños.
pub const IN_ATTRIB: u32 = 0x0000_0004;
/// Se cerró después de escribir (el archivo quedó completo).
pub const IN_CLOSE_WRITE: u32 = 0x0000_0008;
/// En una carpeta: un archivo salió de ella (movido a otro lado).
pub const IN_MOVED_FROM: u32 = 0x0000_0040;
/// En una carpeta: un archivo llegó a ella.
pub const IN_MOVED_TO: u32 = 0x0000_0080;
/// En una carpeta: se creó un archivo o una carpeta.
pub const IN_CREATE: u32 = 0x0000_0100;
/// En una carpeta: se borró un archivo o una carpeta.
pub const IN_DELETE: u32 = 0x0000_0200;
/// Se borró lo vigilado.
pub const IN_DELETE_SELF: u32 = 0x0000_0400;
/// Se movió lo vigilado.
pub const IN_MOVE_SELF: u32 = 0x0000_0800;
/// Lo que importa para un editor: el contenido cambió o lo vigilado desapareció.
pub const IN_EDITOR: u32 = IN_CLOSE_WRITE | IN_MODIFY | IN_MOVED_TO | IN_CREATE | IN_DELETE | IN_MOVED_FROM | IN_DELETE_SELF | IN_MOVE_SELF;
// Lo que puede traer un aviso además de lo pedido.
/// El nombre es una carpeta.
pub const IN_ISDIR: u32 = 0x4000_0000;
/// La cola se llenó y se perdieron avisos: hay que volver a mirar todo.
pub const IN_Q_OVERFLOW: u32 = 0x0000_4000;
/// La ruta dejó de vigilarse (se borró o se pidió dejarla).
pub const IN_IGNORED: u32 = 0x0000_8000;

/// Un aviso: en qué ruta vigilada (`ruta`, lo que devolvió [`Vigilante::vigilar`]), qué pasó
/// (`que`, las `IN_*`) y, si la ruta es una carpeta, el nombre del archivo (vacío si no).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cambio<'a> {
    pub ruta: i32,
    pub que: u32,
    pub nombre: &'a [u8],
}

impl Cambio<'_> {
    /// ¿Pasó alguna de las `IN_*` de `que`?
    pub const fn es(&self, que: u32) -> bool {
        self.que & que != 0
    }
}

/// Tamaño de la cabecera de cada aviso (`struct inotify_event`: wd, mask, cookie, len).
const CABECERA: usize = 16;

/// La cola de avisos de cambios. Se cierra al soltarla.
#[derive(Debug)]
pub struct Vigilante {
    fd: i32,
}

impl Vigilante {
    /// Abre la cola (sin bloquear y sin pasar a los programas que se lancen).
    pub fn nuevo() -> Res<Vigilante> {
        let fd = check(unsafe { syscall6(nr::INOTIFY_INIT1, (O_NONBLOCK | O_CLOEXEC) as usize, 0, 0, 0, 0, 0) })?;
        Ok(Vigilante { fd: fd as i32 })
    }

    /// Para esperar los avisos con `epoll` (se puede leer cuando hay alguno).
    pub const fn fd(&self) -> i32 {
        self.fd
    }

    /// Vigila `ruta` (terminada en cero, como [`crate::Ruta::con_cero`]) por lo de `que`.
    /// Devuelve el número con que vendrán sus avisos (vigilar dos veces la misma ruta da el
    /// mismo número y reemplaza `que`).
    pub fn vigilar(&self, ruta: &[u8], que: u32) -> Res<i32> {
        if ruta.last() != Some(&0) {
            return Err(Errno(crate::ENAMETOOLONG));
        }
        check(unsafe { syscall6(nr::INOTIFY_ADD_WATCH, self.fd as usize, ruta.as_ptr() as usize, que as usize, 0, 0, 0) }).map(|r| r as i32)
    }

    /// Deja de vigilar (llega un último aviso con [`IN_IGNORED`]).
    pub fn dejar(&self, ruta: i32) -> Res<()> {
        check(unsafe { syscall6(nr::INOTIFY_RM_WATCH, self.fd as usize, ruta as usize, 0, 0, 0, 0) }).map(|_| ())
    }

    /// Lee los avisos que haya en `buf` (con 4 KB entran decenas) y los entrega de a uno a `f`.
    /// Devuelve cuántos hubo; 0 si no había ninguno (no espera). Un aviso que no entra en
    /// `buf` da error (`EINVAL` del kernel): `buf` tiene que tener al menos 16 + 256 bytes.
    pub fn leer(&self, buf: &mut [u8], mut f: impl FnMut(Cambio)) -> Res<usize> {
        let n = match read(self.fd, buf) {
            Ok(n) => n,
            Err(Errno(EAGAIN)) => return Ok(0),
            Err(e) => return Err(e),
        };
        let mut i = 0;
        let mut cuantos = 0;
        while i + CABECERA <= n {
            let palabra = |k: usize| u32::from_ne_bytes([buf[i + k], buf[i + k + 1], buf[i + k + 2], buf[i + k + 3]]);
            let (ruta, que, largo) = (palabra(0) as i32, palabra(4), palabra(12) as usize);
            let fin = (i + CABECERA + largo).min(n);
            // El nombre viene relleno con ceros hasta el largo.
            let nombre = &buf[i + CABECERA..fin];
            let util = nombre.iter().position(|&c| c == 0).unwrap_or(nombre.len());
            f(Cambio { ruta, que, nombre: &nombre[..util] });
            cuantos += 1;
            i = fin;
        }
        Ok(cuantos)
    }
}

impl Drop for Vigilante {
    fn drop(&mut self) {
        let _ = close(self.fd);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::{crear, crear_carpeta, escribir_todo, renombrar, borrar, Ruta};

    #[test]
    fn avisa_lo_que_pasa_en_una_carpeta_y_en_un_archivo() {
        let base = std::env::temp_dir();
        let mut c = Ruta::de(base.to_str().unwrap().as_bytes()).unwrap();
        c.unir(std::format!("rg-vigilar-{}", std::process::id()).as_bytes()).unwrap();
        let _ = std::fs::remove_dir_all(std::str::from_utf8(c.como_bytes()).unwrap());
        crear_carpeta(c.con_cero(), 0o755).unwrap();

        let v = Vigilante::nuevo().unwrap();
        let carpeta = v.vigilar(c.con_cero(), IN_EDITOR).unwrap();
        let mut buf = [0u8; 4096];
        assert_eq!(v.leer(&mut buf, |_| ()).unwrap(), 0, "sin cambios no hay avisos y no espera");

        // Crear y escribir un archivo: la carpeta avisa que se creó y que se cerró escrito.
        let mut a = c.clone();
        a.unir(b"pieza.nc").unwrap();
        let fd = crear(a.con_cero(), 0o644).unwrap();
        escribir_todo(fd, b"G0 X0\n").unwrap();
        close(fd).unwrap();
        let mut vistos = [0u32; 8];
        let mut n = 0;
        v.leer(&mut buf, |cm| {
            assert_eq!(cm.ruta, carpeta);
            assert_eq!(cm.nombre, b"pieza.nc");
            vistos[n] = cm.que;
            n += 1;
        })
        .unwrap();
        assert!(vistos[..n].iter().any(|&q| q & IN_CREATE != 0), "se creó");
        assert!(vistos[..n].iter().any(|&q| q & IN_CLOSE_WRITE != 0), "se terminó de escribir");

        // Vigilar el archivo mismo: renombrarlo lo avisa él y la carpeta (salió y llegó).
        let archivo = v.vigilar(a.con_cero(), IN_EDITOR).unwrap();
        let mut b = c.clone();
        b.unir(b"pieza2.nc").unwrap();
        renombrar(a.con_cero(), b.con_cero()).unwrap();
        let (mut se_movio, mut salio, mut llego) = (false, false, false);
        v.leer(&mut buf, |cm| {
            se_movio |= cm.ruta == archivo && cm.es(IN_MOVE_SELF);
            salio |= cm.ruta == carpeta && cm.es(IN_MOVED_FROM) && cm.nombre == b"pieza.nc";
            llego |= cm.ruta == carpeta && cm.es(IN_MOVED_TO) && cm.nombre == b"pieza2.nc";
        })
        .unwrap();
        assert!(se_movio && salio && llego, "{se_movio} {salio} {llego}");

        // Borrarlo: el archivo avisa que se borró y la carpeta también.
        borrar(b.con_cero()).unwrap();
        let (mut borrado, mut en_carpeta) = (false, false);
        v.leer(&mut buf, |cm| {
            borrado |= cm.ruta == archivo && cm.es(IN_DELETE_SELF);
            en_carpeta |= cm.ruta == carpeta && cm.es(IN_DELETE) && cm.nombre == b"pieza2.nc";
        })
        .unwrap();
        assert!(borrado && en_carpeta);

        // Dejar de vigilar la carpeta: llega el último aviso.
        v.dejar(carpeta).unwrap();
        let mut ignorada = false;
        v.leer(&mut buf, |cm| ignorada |= cm.ruta == carpeta && cm.es(IN_IGNORED)).unwrap();
        assert!(ignorada);
        assert!(v.vigilar(b"/no/existe\0", IN_EDITOR).is_err());
        let _ = std::fs::remove_dir_all(std::str::from_utf8(c.como_bytes()).unwrap());
    }
}
