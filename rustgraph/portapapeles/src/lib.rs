//! rustgraph-portapapeles: **el portapapeles compartido** entre los widgets de una app y entre
//! las apps de RustGraph (copiar en el IDE y pegar en el CAM).
//!
//! No hay servidor gráfico que lo guarde: el lugar común es un archivo en la carpeta de tiempo
//! de ejecución del usuario (`$XDG_RUNTIME_DIR`, que vive en memoria y es solo suya). Lo da
//! `main` (una librería no lee el entorno) y todos los widgets escriben y leen el mismo archivo.
//!
//! - Copiar escribe un archivo aparte y lo renombra encima: quien pega nunca lee uno a medias,
//!   y dos apps que copian a la vez no se mezclan (cada una con su archivo aparte).
//! - Pegar lee en el búfer de quien pega; si no entra, lo dice (`EFBIG`), nunca corta callado.
//! - Para enterarse de que otra app copió algo: vigilar [`Portapapeles::ruta`] con
//!   `kernel::vigilar`.
//! - Sin libc ni memoria dinámica: solo syscalls.
#![no_std]

use kernel::{self as k, Res, Ruta};
pub use kernel::Errno;

/// El nombre del archivo, dentro de la carpeta que da `main`.
pub const NOMBRE: &[u8] = b"rustgraph-portapapeles";

/// El portapapeles compartido: dónde está.
pub struct Portapapeles {
    ruta: Ruta,
}

impl Portapapeles {
    /// El de la carpeta `carpeta` (la de `$XDG_RUNTIME_DIR`).
    pub fn en(carpeta: &[u8]) -> Res<Portapapeles> {
        let mut ruta = Ruta::de(carpeta)?;
        ruta.unir(NOMBRE)?;
        Ok(Portapapeles { ruta })
    }

    /// La ruta del archivo (con el cero final), para vigilarla.
    pub fn ruta(&self) -> &[u8] {
        self.ruta.con_cero()
    }

    /// Copia `datos` (reemplaza lo que había, también lo que copió otra app).
    pub fn copiar(&self, datos: &[u8]) -> Res<()> {
        // El archivo aparte: «.rustgraph-portapapeles.<pid>», en la misma carpeta.
        let mut aparte = Ruta::de(self.ruta.como_bytes())?;
        let mut num = [0u8; 12];
        let pid = escribir_numero(k::proceso::pid() as u32, &mut num);
        aparte.agregar(b".")?;
        aparte.agregar(pid)?;
        let fd = k::crear(aparte.con_cero(), 0o600)?;
        let escrito = k::escribir_todo(fd, datos);
        let cerrado = k::close(fd);
        if let Err(e) = escrito.and(cerrado) {
            let _ = k::borrar(aparte.con_cero());
            return Err(e);
        }
        k::renombrar(aparte.con_cero(), self.ruta.con_cero())
    }

    /// Pega en `buf`: cuántos bytes. 0 si no se copió nada todavía. `Err(EFBIG)` si lo copiado
    /// no entra en `buf`.
    pub fn pegar(&self, buf: &mut [u8]) -> Res<usize> {
        match k::leer_archivo(self.ruta.con_cero(), buf) {
            Err(Errno(k::ENOENT)) => Ok(0),
            r => r,
        }
    }

    /// Vacía el portapapeles (borra el archivo).
    pub fn vaciar(&self) -> Res<()> {
        match k::borrar(self.ruta.con_cero()) {
            Err(Errno(k::ENOENT)) => Ok(()),
            r => r,
        }
    }
}

/// `n` en decimal (sin memoria dinámica).
fn escribir_numero(mut n: u32, buf: &mut [u8; 12]) -> &[u8] {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            return &buf[i..];
        }
    }
}

/// Errno de «no entra» (lo que devuelve [`Portapapeles::pegar`] cuando el búfer es chico).
pub const NO_ENTRA: Errno = Errno(27);

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use kernel::vigilar::{Vigilante, IN_MOVED_TO};

    fn carpeta(nombre: &str) -> std::string::String {
        let c = std::format!("{}/rg-porta-{}-{}", std::env::temp_dir().display(), nombre, std::process::id());
        let _ = std::fs::remove_dir_all(&c);
        std::fs::create_dir_all(&c).unwrap();
        c
    }

    #[test]
    fn dos_apps_comparten_lo_copiado() {
        let c = carpeta("compartir");
        // Dos «apps» con su propio Portapapeles sobre la misma carpeta.
        let (ide, cam) = (Portapapeles::en(c.as_bytes()).unwrap(), Portapapeles::en(c.as_bytes()).unwrap());
        let mut buf = [0u8; 64];
        assert_eq!(cam.pegar(&mut buf), Ok(0), "vacío al empezar");
        ide.copiar("G1 X10 Y20 ; ranura de 3 × 10".as_bytes()).unwrap();
        let n = cam.pegar(&mut buf).unwrap();
        assert_eq!(&buf[..n], "G1 X10 Y20 ; ranura de 3 × 10".as_bytes());
        // Copiar de nuevo reemplaza; no quedan archivos aparte.
        cam.copiar(b"otra cosa").unwrap();
        let n = ide.pegar(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"otra cosa");
        assert_eq!(std::fs::read_dir(&c).unwrap().count(), 1, "solo el portapapeles");
        // Lo que no entra se dice.
        ide.copiar(&[b'x'; 100]).unwrap();
        assert_eq!(cam.pegar(&mut buf), Err(NO_ENTRA));
        // El archivo es solo del usuario.
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(std::format!("{c}/rustgraph-portapapeles")).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o600);
        ide.vaciar().unwrap();
        assert_eq!(cam.pegar(&mut buf), Ok(0));
        let _ = std::fs::remove_dir_all(&c);
    }

    #[test]
    fn otra_app_se_entera_de_que_se_copio() {
        let c = carpeta("vigilar");
        let p = Portapapeles::en(c.as_bytes()).unwrap();
        let v = Vigilante::nuevo().unwrap();
        // Se vigila la carpeta: copiar es renombrar encima (llega como IN_MOVED_TO).
        let mut cc = std::vec::Vec::from(c.as_bytes());
        cc.push(0);
        v.vigilar(&cc, IN_MOVED_TO).unwrap();
        p.copiar(b"hola").unwrap();
        let mut buf = [0u8; 1024];
        let mut aviso = false;
        v.leer(&mut buf, |cm| aviso |= cm.nombre == NOMBRE).unwrap();
        assert!(aviso);
        let _ = std::fs::remove_dir_all(&c);
    }
}
