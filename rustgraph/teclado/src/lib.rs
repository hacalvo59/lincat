//! rustgraph-teclado: estado de modificadores y distribuciones (US, Latinoamérica,
//! España) con salida UTF-8. Recibe códigos crudos de evdev
//! (`Evento::TeclaPresionada` / `TeclaLiberada`).
//!
//! La distribución la elige el escritorio (configuración común del ecosistema);
//! acá solo están las tablas.
#![no_std]

/// Códigos evdev usados por los componentes.
pub mod codigo {
    pub const ESC: u32 = 1;
    pub const RETROCESO: u32 = 14;
    pub const TAB: u32 = 15;
    pub const ENTER: u32 = 28;
    pub const CTRL_IZQ: u32 = 29;
    pub const MAYUS_IZQ: u32 = 42;
    pub const MAYUS_DER: u32 = 54;
    pub const ALT_IZQ: u32 = 56;
    pub const ESPACIO: u32 = 57;
    pub const KP_ENTER: u32 = 96;
    pub const CTRL_DER: u32 = 97;
    pub const ALTGR: u32 = 100;
    pub const INICIO: u32 = 102;
    pub const ARRIBA: u32 = 103;
    pub const RE_PAG: u32 = 104;
    pub const IZQUIERDA: u32 = 105;
    pub const DERECHA: u32 = 106;
    pub const FIN: u32 = 107;
    pub const ABAJO: u32 = 108;
    pub const AV_PAG: u32 = 109;
    pub const SUPRIMIR: u32 = 111;
    /// Tecla extra "< >" de los teclados ISO (latinoamericano, español).
    pub const ISO_102: u32 = 86;
    pub const F1: u32 = 59;
    pub const F2: u32 = 60;
}

/// Distribución de teclado.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Distribucion {
    #[default]
    Us,
    Latinoamerica,
    Espana,
}

/// Estado de modificadores (se actualiza con cada evento de tecla).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Teclado {
    pub distribucion: Distribucion,
    pub mayus: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub altgr: bool,
}

impl Teclado {
    pub const fn nuevo(distribucion: Distribucion) -> Self {
        Self { distribucion, mayus: false, ctrl: false, alt: false, altgr: false }
    }

    /// Registra presión/liberación. Devuelve `true` si era un modificador.
    pub fn registrar(&mut self, k: u32, presionada: bool) -> bool {
        use codigo::*;
        match k {
            MAYUS_IZQ | MAYUS_DER => self.mayus = presionada,
            CTRL_IZQ | CTRL_DER => self.ctrl = presionada,
            ALT_IZQ => self.alt = presionada,
            ALTGR => self.altgr = presionada,
            _ => return false,
        }
        true
    }

    /// Carácter que produce la tecla con los modificadores actuales (`None` si
    /// no escribe: flechas, Enter, Ctrl+letra, etc.).
    pub fn caracter(&self, k: u32) -> Option<char> {
        if self.ctrl || self.alt {
            return None;
        }
        caracter_de(self.distribucion, k, self.mayus, self.altgr)
    }

    /// Letra base de la tecla (sin modificadores), para atajos Ctrl+letra.
    pub fn letra(&self, k: u32) -> Option<char> {
        caracter_de(Distribucion::Us, k, false, false).filter(|c| c.is_ascii_lowercase())
    }
}

/// Tabla de caracteres por distribución.
pub fn caracter_de(d: Distribucion, k: u32, mayus: bool, altgr: bool) -> Option<char> {
    const FILA_Q: [char; 10] = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'];
    const FILA_A: [char; 9] = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l'];
    const FILA_Z: [char; 7] = ['z', 'x', 'c', 'v', 'b', 'n', 'm'];
    let letra = |c: char| if mayus { c.to_ascii_uppercase() } else { c };

    // AltGr: lo más usado al programar.
    if altgr {
        return match (d, k) {
            (Distribucion::Latinoamerica, 16) | (Distribucion::Espana, 3) => Some('@'),
            (Distribucion::Espana, 2) | (Distribucion::Latinoamerica, 41) => Some('|'),
            (Distribucion::Espana, 4) | (Distribucion::Latinoamerica, 12) => Some('\\'),
            (Distribucion::Espana, 26) | (Distribucion::Latinoamerica, 40) => Some('['),
            (Distribucion::Espana, 27) | (Distribucion::Latinoamerica, 43) => Some(']'),
            (Distribucion::Espana, 40) => Some('{'),
            (Distribucion::Espana, 43) => Some('}'),
            (Distribucion::Latinoamerica, 4) => Some('#'),
            (Distribucion::Espana, 18) | (Distribucion::Latinoamerica, 18) => Some('€'),
            (Distribucion::Latinoamerica, 27) => Some('~'),
            _ => None,
        };
    }

    match k {
        16..=25 => return Some(letra(FILA_Q[(k - 16) as usize])),
        30..=38 => return Some(letra(FILA_A[(k - 30) as usize])),
        44..=50 => return Some(letra(FILA_Z[(k - 44) as usize])),
        codigo::ESPACIO => return Some(' '),
        _ => {}
    }

    // Dígitos y signos: (sin mayús, con mayús) por distribución.
    let par = |sin: char, con: char| Some(if mayus { con } else { sin });
    match d {
        Distribucion::Us => match k {
            2..=11 => par("1234567890".as_bytes()[(k - 2) as usize] as char, "!@#$%^&*()".as_bytes()[(k - 2) as usize] as char),
            12 => par('-', '_'),
            13 => par('=', '+'),
            26 => par('[', '{'),
            27 => par(']', '}'),
            39 => par(';', ':'),
            40 => par('\'', '"'),
            41 => par('`', '~'),
            43 => par('\\', '|'),
            51 => par(',', '<'),
            52 => par('.', '>'),
            53 => par('/', '?'),
            _ => None,
        },
        Distribucion::Latinoamerica => match k {
            2..=11 => {
                let con = ['!', '"', '#', '$', '%', '&', '/', '(', ')', '='][(k - 2) as usize];
                par("1234567890".as_bytes()[(k - 2) as usize] as char, con)
            }
            12 => par('\'', '?'),
            13 => par('¿', '¡'),
            26 => par('´', '¨'),
            27 => par('+', '*'),
            39 => par('ñ', 'Ñ'),
            40 => par('{', '['),
            41 => par('|', '°'),
            43 => par('}', ']'),
            51 => par(',', ';'),
            52 => par('.', ':'),
            53 => par('-', '_'),
            codigo::ISO_102 => par('<', '>'),
            _ => None,
        },
        Distribucion::Espana => match k {
            2..=11 => {
                let con = ['!', '"', '·', '$', '%', '&', '/', '(', ')', '='][(k - 2) as usize];
                par("1234567890".as_bytes()[(k - 2) as usize] as char, con)
            }
            12 => par('\'', '?'),
            13 => par('¡', '¿'),
            26 => par('`', '^'),
            27 => par('+', '*'),
            39 => par('ñ', 'Ñ'),
            40 => par('´', '¨'),
            41 => par('º', 'ª'),
            43 => par('ç', 'Ç'),
            51 => par(',', ';'),
            52 => par('.', ':'),
            53 => par('-', '_'),
            codigo::ISO_102 => par('<', '>'),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parentesis_segun_distribucion() {
        // Comentario de G-code: "(" es Mayús+9 en US y Mayús+8 en latinoamericano.
        assert_eq!(caracter_de(Distribucion::Us, 10, true, false), Some('('));
        assert_eq!(caracter_de(Distribucion::Latinoamerica, 9, true, false), Some('('));
        assert_eq!(caracter_de(Distribucion::Espana, 9, true, false), Some('('));
        assert_eq!(caracter_de(Distribucion::Latinoamerica, 39, false, false), Some('ñ'));
        assert_eq!(caracter_de(Distribucion::Latinoamerica, 16, false, true), Some('@'));
        assert_eq!(caracter_de(Distribucion::Us, 30, true, false), Some('A'));
    }

    #[test]
    fn modificadores() {
        let mut t = Teclado::nuevo(Distribucion::Latinoamerica);
        assert!(t.registrar(codigo::MAYUS_IZQ, true));
        assert_eq!(t.caracter(34), Some('G'));
        t.registrar(codigo::MAYUS_IZQ, false);
        t.registrar(codigo::CTRL_IZQ, true);
        assert_eq!(t.caracter(46), None, "Ctrl+C no escribe");
        assert_eq!(t.letra(46), Some('c'));
        assert!(!t.registrar(30, true));
    }
}
