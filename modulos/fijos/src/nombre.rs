//! Textos de tamaño fijo (sin alloc): `Texto<N>` guarda hasta N bytes (N ≤ 255) y `Nombre`
//! es el de 32, para herramientas, grupos y zonas.

use core::fmt;

/// Capacidad en bytes (UTF-8).
pub const CAP_NOMBRE: usize = 32;

/// Texto UTF-8 de hasta `N` bytes (N ≤ 255). Lo que no entra se corta en un límite de
/// carácter (nunca queda un UTF-8 roto).
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct Texto<const N: usize> {
    bytes: [u8; N],
    largo: u8,
}

/// El nombre de 32 bytes. (El largo va escrito y no como `CAP_NOMBRE`: con la constante,
/// rustc 1.93 se cae compilando algunas pruebas, «broken MIR»; abajo se comprueba que son iguales.)
pub type Nombre = Texto<32>;
const _: () = assert!(CAP_NOMBRE == 32);

impl<const N: usize> Texto<N> {
    pub const VACIO: Texto<N> = {
        assert!(N <= 255, "el largo va en un byte");
        Texto { bytes: [0; N], largo: 0 }
    };

    pub const fn nuevo(texto: &str) -> Texto<N> {
        let fuente = texto.as_bytes();
        let mut largo = if fuente.len() < N { fuente.len() } else { N };
        // Retroceder hasta un límite de carácter (los bytes 10xxxxxx continúan uno).
        while largo < fuente.len() && largo > 0 && (fuente[largo] & 0xC0) == 0x80 {
            largo -= 1;
        }
        let mut bytes = [0u8; N];
        let mut i = 0;
        while i < largo {
            bytes[i] = fuente[i];
            i += 1;
        }
        let _ = Self::VACIO; // comprueba N ≤ 255 al compilar
        Texto { bytes, largo: largo as u8 }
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

impl<const N: usize> Default for Texto<N> {
    fn default() -> Self {
        Self::VACIO
    }
}

impl<const N: usize> fmt::Debug for Texto<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.como_str())
    }
}

impl<const N: usize> fmt::Display for Texto<N> {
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
        // Otro largo: el mismo corte.
        assert_eq!(Texto::<4>::nuevo("añoz").como_str(), "año");
        assert_eq!(Texto::<64>::nuevo("M0 (dar vuelta la pieza)").como_str(), "M0 (dar vuelta la pieza)");
    }
}
