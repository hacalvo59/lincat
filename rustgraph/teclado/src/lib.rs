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
    pub const F5: u32 = 63;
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

impl Distribucion {
    /// La distribución por su nombre corto de XKB: `es`, `latam`, `us`. `None` si no se conoce.
    pub fn de_nombre(nombre: &[u8]) -> Option<Self> {
        match nombre {
            b"es" => Some(Self::Espana),
            b"latam" => Some(Self::Latinoamerica),
            b"us" => Some(Self::Us),
            _ => None,
        }
    }

    /// La distribución del sistema, leída del texto de `/etc/default/keyboard`
    /// (`XKBLAYOUT="es"`; si hay varias, `"es,us"`, vale la primera). `None` si no se conoce.
    pub fn de_xkb(texto: &[u8]) -> Option<Self> {
        for linea in texto.split(|&c| c == b'\n') {
            let linea = linea.trim_ascii();
            if let Some(v) = linea.strip_prefix(b"XKBLAYOUT=") {
                let v = v.trim_ascii();
                let v = v.strip_prefix(b"\"").and_then(|v| v.strip_suffix(b"\"")).unwrap_or(v);
                let primera = v.split(|&c| c == b',').next().unwrap_or(b"");
                return Self::de_nombre(primera.trim_ascii());
            }
        }
        None
    }
}

/// Estado de modificadores (se actualiza con cada evento de tecla).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Teclado {
    pub distribucion: Distribucion,
    pub mayus: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub altgr: bool,
    /// Tecla muerta esperando la letra siguiente (`´`, `¨`, `` ` ``, `^`), para [`Teclado::escribir`].
    pub muerta: Option<char>,
}

impl Teclado {
    pub const fn nuevo(distribucion: Distribucion) -> Self {
        Self { distribucion, mayus: false, ctrl: false, alt: false, altgr: false, muerta: None }
    }

    /// Lo que escribe la tecla `k`, con las teclas muertas: `´` no escribe nada y espera;
    /// `´` + `a` = `á`; `´` + algo que no combina escribe los dos (`´b`); `´` + espacio escribe
    /// `´`. Para escribir texto; los atajos siguen con [`caracter`](Self::caracter).
    pub fn escribir(&mut self, k: u32) -> Escritura {
        let mut m = self.muerta;
        let e = componer(&mut m, self, k);
        self.muerta = m;
        e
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

/// Lo que escribe una tecla: ninguno, uno o dos caracteres (la tecla muerta que no combinó y
/// la letra). Se recorre con `for c in escritura`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Escritura {
    c: [char; 2],
    n: u8,
}

impl Escritura {
    pub const NADA: Escritura = Escritura { c: ['\0'; 2], n: 0 };
    const fn uno(a: char) -> Self {
        Escritura { c: [a, '\0'], n: 1 }
    }
    const fn dos(a: char, b: char) -> Self {
        Escritura { c: [a, b], n: 2 }
    }
    pub const fn es_nada(&self) -> bool {
        self.n == 0
    }
    /// Los caracteres escritos.
    pub fn como_slice(&self) -> &[char] {
        &self.c[..self.n as usize]
    }
    /// Los caracteres en UTF-8 (a lo sumo 8 bytes: dos de 4).
    pub fn utf8<'a>(&self, b: &'a mut [u8; 8]) -> &'a [u8] {
        let mut n = 0;
        for &c in self.como_slice() {
            n += c.encode_utf8(&mut b[n..]).len();
        }
        &b[..n]
    }
    /// Uno solo (el caso común); `None` si no escribe nada o escribe dos.
    pub fn solo(&self) -> Option<char> {
        if self.n == 1 { Some(self.c[0]) } else { None }
    }
}

impl IntoIterator for Escritura {
    type Item = char;
    type IntoIter = core::iter::Take<core::array::IntoIter<char, 2>>;
    fn into_iter(self) -> Self::IntoIter {
        self.c.into_iter().take(self.n as usize)
    }
}

/// [`Teclado::escribir`] con la tecla muerta pendiente guardada afuera (`pendiente`), para
/// quien recibe el teclado prestado (un campo de texto) y lleva su propia espera.
pub fn componer(pendiente: &mut Option<char>, t: &Teclado, k: u32) -> Escritura {
    if t.ctrl || t.alt {
        *pendiente = None;
        return Escritura::NADA;
    }
    let muerta_k = if t.altgr { None } else { tecla_muerta(t.distribucion, k, t.mayus) };
    match pendiente.take() {
        None => match muerta_k {
            Some(m) => {
                *pendiente = Some(m);
                Escritura::NADA
            }
            None => caracter_de(t.distribucion, k, t.mayus, t.altgr).map_or(Escritura::NADA, Escritura::uno),
        },
        Some(m) => {
            if let Some(otra) = muerta_k {
                // Dos muertas: la misma dos veces escribe el signo; otra distinta escribe la
                // primera y queda esperando la segunda.
                if otra == m {
                    return Escritura::uno(m);
                }
                *pendiente = Some(otra);
                return Escritura::uno(m);
            }
            match caracter_de(t.distribucion, k, t.mayus, t.altgr) {
                Some(' ') => Escritura::uno(m),
                Some(b) => match combinar(m, b) {
                    Some(c) => Escritura::uno(c),
                    None => Escritura::dos(m, b),
                },
                // Una tecla que no escribe (flechas, Enter…): la espera se olvida.
                None => Escritura::NADA,
            }
        }
    }
}

/// ¿Es `k` una tecla muerta en la distribución? (con Mayús, su segundo signo).
fn tecla_muerta(d: Distribucion, k: u32, mayus: bool) -> Option<char> {
    match (d, k) {
        (Distribucion::Latinoamerica, 26) => Some(if mayus { '¨' } else { '´' }),
        (Distribucion::Espana, 26) => Some(if mayus { '^' } else { '`' }),
        (Distribucion::Espana, 40) => Some(if mayus { '¨' } else { '´' }),
        _ => None,
    }
}

/// La tecla muerta `m` sobre la letra `b` (`None`: no combinan).
fn combinar(m: char, b: char) -> Option<char> {
    const BASE: [char; 10] = ['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U'];
    let fila: [char; 10] = match m {
        '´' => ['á', 'é', 'í', 'ó', 'ú', 'Á', 'É', 'Í', 'Ó', 'Ú'],
        '¨' => ['ä', 'ë', 'ï', 'ö', 'ü', 'Ä', 'Ë', 'Ï', 'Ö', 'Ü'],
        '`' => ['à', 'è', 'ì', 'ò', 'ù', 'À', 'È', 'Ì', 'Ò', 'Ù'],
        '^' => ['â', 'ê', 'î', 'ô', 'û', 'Â', 'Ê', 'Î', 'Ô', 'Û'],
        _ => return None,
    };
    BASE.iter().position(|&x| x == b).map(|i| fila[i])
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
    #[test]
    fn distribucion_del_sistema() {
        assert_eq!(super::Distribucion::de_xkb(b"XKBMODEL=\"pc105\"\nXKBLAYOUT=\"es\"\nXKBVARIANT=\"\"\n"), Some(super::Distribucion::Espana));
        assert_eq!(super::Distribucion::de_xkb(b"XKBLAYOUT=\"latam,us\"\n"), Some(super::Distribucion::Latinoamerica));
        assert_eq!(super::Distribucion::de_xkb(b"XKBLAYOUT=us"), Some(super::Distribucion::Us));
        assert_eq!(super::Distribucion::de_xkb(b"XKBLAYOUT=\"fr\""), None);
        assert_eq!(super::Distribucion::de_xkb(b""), None);
    }

    extern crate std;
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

    #[test]
    fn las_teclas_muertas_combinan_y_no_pierden_letras() {
        let escribir = |t: &mut Teclado, teclas: &[(u32, bool)]| {
            let mut out = [0u8; 64];
            let mut n = 0;
            for &(k, mayus) in teclas {
                t.mayus = mayus;
                for c in t.escribir(k) {
                    n += c.encode_utf8(&mut out[n..]).len();
                }
            }
            t.mayus = false;
            std::string::String::from_utf8(out[..n].to_vec()).unwrap()
        };
        let mut la = Teclado::nuevo(Distribucion::Latinoamerica);
        // ´ a  ´ E(mayús)  ¨ u  ´ b  ´ espacio  ´ ´
        let s = escribir(&mut la, &[(26, false), (30, false), (26, false), (18, true), (26, true), (22, false), (26, false), (48, false), (26, false), (57, false), (26, false), (26, false)]);
        assert_eq!(s, "áÉü´b´´");
        // España: ` a, ^ o (mayús en la muerta), ´ i, ¨ u
        let mut es = Teclado::nuevo(Distribucion::Espana);
        assert_eq!(escribir(&mut es, &[(26, false), (30, false), (26, true), (24, false), (40, false), (23, false), (40, true), (22, false)]), "àôíü");
        // Dos muertas distintas: la primera se escribe y la segunda espera.
        assert_eq!(escribir(&mut es, &[(26, false), (40, false), (30, false)]), "`á");
        // Ctrl o Alt olvidan la espera; una tecla que no escribe, también.
        la.escribir(26);
        la.ctrl = true;
        assert!(la.escribir(30).es_nada());
        la.ctrl = false;
        assert_eq!(escribir(&mut la, &[(30, false)]), "a");
        la.escribir(26);
        assert!(la.escribir(codigo::ENTER).es_nada());
        assert_eq!(escribir(&mut la, &[(30, false)]), "a");
        // En inglés no hay teclas muertas: `caracter` y `escribir` dan lo mismo.
        let mut us = Teclado::nuevo(Distribucion::Us);
        for k in 2..58 {
            assert_eq!(us.escribir(k).solo(), us.caracter(k), "tecla {k}");
        }
    }
}
