//! **Procesos y terminales (pty):** lanzar un programa conectado a una terminal, como hace una
//! terminal gráfica con el intérprete de órdenes. Syscalls directos, sin libc.
//!
//! - [`Pty::abrir`] abre el par maestro/esclavo (`/dev/ptmx`); la app lee y escribe por el
//!   maestro.
//! - [`Pty::lanzar`] bifurca el proceso y, en el hijo, hace del esclavo su terminal y ejecuta el
//!   programa. En el hijo, entre bifurcar y ejecutar, solo hay syscalls (nada de memoria ni de
//!   cerrojos).

use crate::{check, close, ioctl, open, syscall6, Errno, Res, O_CLOEXEC, O_RDWR};

#[cfg(target_arch = "x86_64")]
mod nr {
    pub const CLONE: usize = 56;
    pub const EXECVE: usize = 59;
    pub const WAIT4: usize = 61;
    pub const KILL: usize = 62;
    pub const SETSID: usize = 112;
    pub const DUP3: usize = 292;
    pub const EXIT_GROUP: usize = 231;
    pub const GETPID: usize = 39;
}

#[cfg(target_arch = "aarch64")]
mod nr {
    pub const CLONE: usize = 220;
    pub const EXECVE: usize = 221;
    pub const WAIT4: usize = 260;
    pub const KILL: usize = 129;
    pub const SETSID: usize = 157;
    pub const DUP3: usize = 24;
    pub const EXIT_GROUP: usize = 94;
    pub const GETPID: usize = 172;
}

/// La señal que avisa al padre cuando el hijo termina.
const SIGCHLD: usize = 17;
pub const SIGTERM: i32 = 15;
pub const SIGKILL: i32 = 9;
pub const SIGHUP: i32 = 1;
const WNOHANG: usize = 1;
const O_NOCTTY: u32 = 0o400;

const TIOCSWINSZ: usize = 0x5414;
const TIOCSCTTY: usize = 0x540E;
const TIOCSPTLCK: usize = 0x4004_5431;
const TIOCGPTPEER: usize = 0x5441;

/// Bifurca el proceso: devuelve 0 en el hijo y el número del hijo en el padre.
///
/// # Safety
/// En el hijo solo queda el hilo que llamó: no debe usar cerrojos ni memoria que otro hilo
/// pudiera tener a medias; lo seguro es llamar solo syscalls hasta `ejecutar`.
pub unsafe fn bifurcar() -> Res<i32> {
    check(syscall6(nr::CLONE, SIGCHLD, 0, 0, 0, 0, 0)).map(|p| p as i32)
}

/// Ejecuta `programa` con sus argumentos y su entorno (listas terminadas en un puntero nulo).
/// Solo vuelve si falla.
///
/// # Safety
/// `programa` y cada cadena terminan en 0; `argv` y `envp` terminan en un puntero nulo.
pub unsafe fn ejecutar(programa: *const u8, argv: *const *const u8, envp: *const *const u8) -> Errno {
    match check(syscall6(nr::EXECVE, programa as usize, argv as usize, envp as usize, 0, 0, 0)) {
        Err(e) => e,
        Ok(_) => Errno(0),
    }
}

/// El número de este proceso.
pub fn pid() -> i32 {
    // SAFETY: getpid no toca memoria y no falla.
    unsafe { syscall6(nr::GETPID, 0, 0, 0, 0, 0, 0) as i32 }
}

/// Termina el proceso (en el hijo, si `ejecutar` falló).
pub fn salir(codigo: i32) -> ! {
    // SAFETY: exit_group no vuelve.
    unsafe { syscall6(nr::EXIT_GROUP, codigo as usize, 0, 0, 0, 0, 0) };
    loop {}
}

/// Una sesión nueva (el proceso deja la terminal de su padre).
pub fn nueva_sesion() -> Res<i32> {
    check(unsafe { syscall6(nr::SETSID, 0, 0, 0, 0, 0, 0) }).map(|v| v as i32)
}

/// Hace que `nuevo` sea una copia de `viejo`.
pub fn duplicar(viejo: i32, nuevo: i32) -> Res<()> {
    check(unsafe { syscall6(nr::DUP3, viejo as usize, nuevo as usize, 0, 0, 0, 0) }).map(|_| ())
}

/// Cómo terminó un hijo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Fin {
    /// Terminó con este código.
    Codigo(i32),
    /// Lo terminó esta señal.
    Senal(i32),
}

/// Espera a que termine el hijo `pid`. Con `sin_bloquear`, devuelve `None` si sigue vivo.
pub fn esperar(pid: i32, sin_bloquear: bool) -> Res<Option<Fin>> {
    let mut estado: i32 = 0;
    let opciones = if sin_bloquear { WNOHANG } else { 0 };
    let r = check(unsafe { syscall6(nr::WAIT4, pid as usize, &mut estado as *mut i32 as usize, opciones, 0, 0, 0) })?;
    if r == 0 {
        return Ok(None);
    }
    let senal = estado & 0x7f;
    Ok(Some(if senal == 0 { Fin::Codigo((estado >> 8) & 0xff) } else { Fin::Senal(senal) }))
}

/// Manda la señal `sig` al proceso `pid`.
pub fn senal(pid: i32, sig: i32) -> Res<()> {
    check(unsafe { syscall6(nr::KILL, pid as usize, sig as usize, 0, 0, 0, 0) }).map(|_| ())
}

/// El maestro de una terminal (pty).
#[derive(Debug)]
pub struct Pty {
    pub maestro: i32,
}

impl Pty {
    /// Abre una terminal de `filas` × `columnas`.
    pub fn abrir(filas: u16, columnas: u16) -> Res<Pty> {
        let maestro = open(b"/dev/ptmx\0", O_RDWR | O_NOCTTY | O_CLOEXEC)?;
        let cero: i32 = 0;
        let r = ioctl(maestro, TIOCSPTLCK, &cero as *const i32 as usize).and_then(|_| {
            let p = Pty { maestro };
            p.tamano(filas, columnas)?;
            Ok(p)
        });
        if r.is_err() {
            let _ = close(maestro);
        }
        r
    }

    /// Avisa el tamaño nuevo (el programa recibe la señal de cambio de tamaño).
    pub fn tamano(&self, filas: u16, columnas: u16) -> Res<()> {
        let ws: [u16; 4] = [filas, columnas, 0, 0];
        ioctl(self.maestro, TIOCSWINSZ, ws.as_ptr() as usize).map(|_| ())
    }

    /// Lanza `programa` con la terminal como entrada y salida. Devuelve el número del hijo.
    ///
    /// # Safety
    /// `programa` y cada cadena de `argv` y `envp` terminan en 0; `argv` y `envp` terminan en
    /// un puntero nulo. Ver [`bifurcar`].
    pub unsafe fn lanzar(&self, programa: &[u8], argv: &[*const u8], envp: *const *const u8) -> Res<i32> {
        debug_assert!(programa.last() == Some(&0));
        debug_assert!(argv.last().is_some_and(|p| p.is_null()));
        let esclavo = ioctl(self.maestro, TIOCGPTPEER, (O_RDWR | O_NOCTTY) as usize)? as i32;
        let pid = match bifurcar() {
            Ok(p) => p,
            Err(e) => {
                let _ = close(esclavo);
                return Err(e);
            }
        };
        if pid == 0 {
            // El hijo: la terminal pasa a ser la suya y su entrada y salida.
            let _ = nueva_sesion();
            let _ = ioctl(esclavo, TIOCSCTTY, 0);
            for fd in 0..3 {
                let _ = duplicar(esclavo, fd);
            }
            if esclavo > 2 {
                let _ = close(esclavo);
            }
            ejecutar(programa.as_ptr(), argv.as_ptr(), envp);
            salir(127);
        }
        let _ = close(esclavo);
        Ok(pid)
    }

    pub fn cerrar(self) {
        let _ = close(self.maestro);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read, write, EINTR};
    extern crate std;

    /// Lee del maestro hasta que el hijo cierra (EIO) o hasta `fin`.
    fn leer_todo(p: &Pty, salida: &mut [u8], fin: &[u8]) -> usize {
        let mut n = 0;
        loop {
            match read(p.maestro, &mut salida[n..]) {
                Ok(0) => break,
                Ok(k) => {
                    n += k;
                    if salida[..n].windows(fin.len()).any(|w| w == fin) || n == salida.len() {
                        break;
                    }
                }
                Err(Errno(EINTR)) => continue,
                Err(_) => break,
            }
        }
        n
    }

    #[test]
    fn un_programa_en_la_terminal() {
        let p = Pty::abrir(24, 80).unwrap();
        let argv = [b"/bin/sh\0".as_ptr(), b"-c\0".as_ptr(), b"stty size; printf 'hola\\n'; exit 3\0".as_ptr(), core::ptr::null()];
        let envp = [b"PATH=/usr/bin:/bin\0".as_ptr(), core::ptr::null()];
        // SAFETY: cadenas terminadas en 0 y listas terminadas en nulo.
        let pid = unsafe { p.lanzar(b"/bin/sh\0", &argv, envp.as_ptr()) }.unwrap();
        let mut b = [0u8; 256];
        let n = leer_todo(&p, &mut b, b"hola");
        let texto = core::str::from_utf8(&b[..n]).unwrap();
        // El programa ve el tamaño de la terminal; la terminal convierte \n en \r\n.
        assert!(texto.contains("24 80"), "{texto:?}");
        assert!(texto.contains("hola"), "{texto:?}");
        assert_eq!(esperar(pid, false).unwrap(), Some(Fin::Codigo(3)));
        p.cerrar();
    }

    #[test]
    fn escribir_al_programa_y_terminarlo() {
        let p = Pty::abrir(10, 40).unwrap();
        let argv = [b"/bin/cat\0".as_ptr(), core::ptr::null()];
        let envp = [core::ptr::null()];
        // SAFETY: como arriba.
        let pid = unsafe { p.lanzar(b"/bin/cat\0", &argv, envp.as_ptr()) }.unwrap();
        write(p.maestro, b"eco\n").unwrap();
        let mut b = [0u8; 256];
        let n = leer_todo(&p, &mut b, b"eco\r\neco\r\n");
        assert!(core::str::from_utf8(&b[..n]).unwrap().contains("eco\r\neco\r\n"));
        assert_eq!(esperar(pid, true).unwrap(), None);
        senal(pid, SIGTERM).unwrap();
        assert_eq!(esperar(pid, false).unwrap(), Some(Fin::Senal(SIGTERM)));
        p.cerrar();
    }

    #[test]
    fn programa_que_no_existe() {
        let p = Pty::abrir(10, 40).unwrap();
        let argv = [b"/no/existe\0".as_ptr(), core::ptr::null()];
        let envp = [core::ptr::null()];
        // SAFETY: como arriba.
        let pid = unsafe { p.lanzar(b"/no/existe\0", &argv, envp.as_ptr()) }.unwrap();
        assert_eq!(esperar(pid, false).unwrap(), Some(Fin::Codigo(127)));
        p.cerrar();
    }
}
