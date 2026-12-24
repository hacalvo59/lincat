//! La llave para entrar al X11 del usuario: el archivo de llaves (`XAUTHORITY`, o
//! `~/.Xauthority`) guarda una por pantalla. Cada una:
//!
//! ```text
//!  familia (2 B)  │ dirección │ número de pantalla │ nombre de la llave │ la llave
//!                 └── cada uno: largo (2 B, de mayor a menor) + sus bytes ──┘
//! ```
//!
//! Se usa la «MIT-MAGIC-COOKIE-1» de la pantalla pedida (o la que sirve para cualquiera).

/// El nombre de la única llave que se entiende.
pub const NOMBRE: &[u8] = b"MIT-MAGIC-COOKIE-1";
/// Lo que mide la llave.
pub const LARGO: usize = 16;

/// La llave de la pantalla `numero` en el contenido del archivo de llaves, si hay.
pub fn buscar(archivo: &[u8], numero: &[u8]) -> Option<[u8; LARGO]> {
    let mut i = 0;
    let mut cualquiera = None;
    while i + 2 <= archivo.len() {
        i += 2; // la familia
        let (_direccion, j) = pedazo(archivo, i)?;
        let (pantalla, j) = pedazo(archivo, j)?;
        let (nombre, j) = pedazo(archivo, j)?;
        let (dato, j) = pedazo(archivo, j)?;
        i = j;
        if nombre != NOMBRE || dato.len() != LARGO {
            continue;
        }
        let mut llave = [0; LARGO];
        llave.copy_from_slice(dato);
        if pantalla == numero {
            return Some(llave);
        }
        if pantalla.is_empty() && cualquiera.is_none() {
            cualquiera = Some(llave);
        }
    }
    cualquiera
}

/// Un pedazo con su largo delante (2 bytes, de mayor a menor) y dónde sigue.
fn pedazo(b: &[u8], i: usize) -> Option<(&[u8], usize)> {
    let n = u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize;
    let datos = b.get(i + 2..i + 2 + n)?;
    Some((datos, i + 2 + n))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn entrada(pantalla: &[u8], nombre: &[u8], dato: &[u8]) -> Vec<u8> {
        let mut v = std::vec![1, 0];
        for p in [&b"maquina"[..], pantalla, nombre, dato] {
            v.extend_from_slice(&(p.len() as u16).to_be_bytes());
            v.extend_from_slice(p);
        }
        v
    }

    #[test]
    fn busca_la_de_su_pantalla() {
        let mut archivo = entrada(b"1", NOMBRE, &[1; 16]);
        archivo.extend(entrada(b"0", NOMBRE, &[9; 16]));
        assert_eq!(buscar(&archivo, b"0"), Some([9; 16]));
        assert_eq!(buscar(&archivo, b"1"), Some([1; 16]));
        assert_eq!(buscar(&archivo, b"2"), None);
    }

    #[test]
    fn la_que_sirve_para_cualquiera_y_las_que_no_se_entienden() {
        let mut archivo = entrada(b"0", b"XDM-AUTHORIZATION-1", &[3; 16]);
        archivo.extend(entrada(b"", NOMBRE, &[5; 16]));
        assert_eq!(buscar(&archivo, b"0"), Some([5; 16]));
    }

    #[test]
    fn un_archivo_cortado_no_rompe_nada() {
        let archivo = entrada(b"0", NOMBRE, &[9; 16]);
        assert_eq!(buscar(&archivo[..archivo.len() - 3], b"0"), None);
        assert_eq!(buscar(&[], b"0"), None);
    }
}
