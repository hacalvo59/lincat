//! Nombre de tamaño fijo (registro de 32 bytes, sin alloc), para herramientas,
//! grupos y zonas.

use core::fmt;

/// Capacidad en bytes (UTF-8).
pub const CAP_NOMBRE: usize = 32;

/// Texto UTF-8 de hasta `CAP_NOMBRE` bytes. Lo que no entra se corta en un
/// límite de carácter (nunca queda un UTF-8 roto).
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct Nombre {
    bytes: [u8; CAP_NOMBRE],
    largo: u8,
}

impl Nombre {
    pub const VACIO: Nombre = Nombre { bytes: [0; CAP_NOMBRE], largo: 0 };

    pub const fn nuevo(texto: &str) -> Nombre {
        let fuente = texto.as_bytes();
        let mut largo = if fuente.len() < CAP_NOMBRE { fuente.len() } else { CAP_NOMBRE };
        // Retroceder hasta un límite de carácter (los bytes 10xxxxxx continúan uno).
        while largo < fuente.len() && largo > 0 && (fuente[largo] & 0xC0) == 0x80 {
            largo -= 1;
        }
        let mut bytes = [0u8; CAP_NOMBRE];
        let mut i = 0;
        while i < largo {
            bytes[i] = fuente[i];
            i += 1;
        }
        Nombre { bytes, largo: largo as u8 }
    }

    pub fn como_str(&self) -> &str {
        // Invariante: los bytes vienen de un &str cortado en límite de carácter.
        core::str::from_utf8(&self.bytes[..self.largo as usize]).unwrap_or("")
    }

    /// ¿Vacío o solo espacios?
    pub fn esta_en_blanco(&self) -> bool {
        self.como_str().trim().is_empty()
    }
}

impl Default for Nombre {
    fn default() -> Self {
        Nombre::VACIO
    }
}

impl fmt::Debug for Nombre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.como_str())
    }
}

impl fmt::Display for Nombre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.como_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corta_en_limite_de_caracter() {
        assert_eq!(Nombre::nuevo("Fresa plana 8").como_str(), "Fresa plana 8");
        // 31 'a' + 'ñ' (2 bytes) = 33 bytes: la ñ no entra entera y se descarta.
        let largo = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaañ";
        assert_eq!(Nombre::nuevo(largo).como_str(), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert!(Nombre::nuevo("   ").esta_en_blanco());
        assert!(!Nombre::nuevo(" T1 ").esta_en_blanco());
    }
}
