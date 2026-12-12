//! Lectura de G-code línea a línea, sin alloc.
//!
//! Cada línea de texto se convierte en un registro fijo (`LineaGcode`, hasta
//! `MAX_PALABRAS` palabras). Un programa de millones de líneas se procesa en
//! *streaming* con `Lineas`, sin cargarlo entero en memoria estructurada.
//!
//! Reglas: comentarios entre paréntesis y desde `;` hasta el final; líneas
//! vacías y `%` se ignoran; `N123` es el número de bloque; las letras se pasan
//! a mayúscula; los valores se leen en decimal exacto (Q64.32).

use core::fmt;
use motor::q64::Q64;

/// Palabras por línea (letra + valor).
pub const MAX_PALABRAS: usize = 24;

/// Una palabra: letra y valor ("X12.5" → ('X', 12.5)).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Palabra {
    pub letra: u8,
    pub valor: Q64,
}

/// Una línea de G-code ya leída. Registro de tamaño fijo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LineaGcode {
    /// Número de línea en el texto (1 = primera).
    pub numero_linea: u32,
    /// Número de bloque `N`, si tiene.
    pub numero_bloque: Option<u32>,
    palabras: [Palabra; MAX_PALABRAS],
    n: u8,
}

impl LineaGcode {
    pub const fn vacia(numero_linea: u32) -> Self {
        Self {
            numero_linea,
            numero_bloque: None,
            palabras: [Palabra { letra: 0, valor: Q64::CERO }; MAX_PALABRAS],
            n: 0,
        }
    }

    pub fn palabras(&self) -> &[Palabra] {
        &self.palabras[..self.n as usize]
    }

    /// Último valor de la letra en la línea.
    pub fn valor(&self, letra: u8) -> Option<Q64> {
        let letra = letra.to_ascii_uppercase();
        self.palabras().iter().rev().find(|p| p.letra == letra).map(|p| p.valor)
    }

    /// Todos los valores de una letra, en orden (p. ej. varios G en un bloque).
    pub fn codigos(&self, letra: u8) -> impl Iterator<Item = Q64> + '_ {
        let letra = letra.to_ascii_uppercase();
        self.palabras().iter().filter(move |p| p.letra == letra).map(|p| p.valor)
    }

    /// ¿Trae alguna cota de eje?
    pub fn tiene_coordenadas(&self) -> bool {
        self.palabras().iter().any(|p| matches!(p.letra, b'X' | b'Y' | b'Z' | b'A' | b'B' | b'C' | b'U' | b'V' | b'W'))
    }

    pub fn esta_vacia(&self) -> bool {
        self.n == 0 && self.numero_bloque.is_none()
    }

    fn agregar(&mut self, p: Palabra) -> Result<(), TipoErrorGcode> {
        if self.n as usize >= MAX_PALABRAS {
            return Err(TipoErrorGcode::DemasiadasPalabras);
        }
        self.palabras[self.n as usize] = p;
        self.n += 1;
        Ok(())
    }
}

/// Qué salió mal al leer una línea.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoErrorGcode {
    CaracterInesperado(char),
    FaltaNumero(char),
    NumeroInvalido(char),
    NumeroBloqueInvalido,
    DemasiadasPalabras,
}

/// Error de lectura con su número de línea.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorGcode {
    pub linea: u32,
    pub tipo: TipoErrorGcode,
}

impl fmt::Display for ErrorGcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "línea {}: ", self.linea)?;
        match self.tipo {
            TipoErrorGcode::CaracterInesperado(c) => write!(f, "carácter inesperado '{c}'"),
            TipoErrorGcode::FaltaNumero(c) => write!(f, "falta número después de '{c}'"),
            TipoErrorGcode::NumeroInvalido(c) => write!(f, "número inválido después de '{c}'"),
            TipoErrorGcode::NumeroBloqueInvalido => write!(f, "número de bloque inválido"),
            TipoErrorGcode::DemasiadasPalabras => write!(f, "más de {MAX_PALABRAS} palabras en la línea"),
        }
    }
}

/// Lee una línea de texto (sin el salto de línea).
pub fn parsear_linea(texto: &[u8], numero_linea: u32) -> Result<LineaGcode, ErrorGcode> {
    let error = |tipo| ErrorGcode { linea: numero_linea, tipo };
    let mut linea = LineaGcode::vacia(numero_linea);
    let mut i = 0;
    let mut en_comentario = false;

    // `%` al principio (marca de inicio/fin de programa): línea ignorada.
    let primero = texto.iter().position(|c| !c.is_ascii_whitespace());
    if let Some(p) = primero {
        if texto[p] == b'%' {
            return Ok(linea);
        }
    }

    while i < texto.len() {
        let c = texto[i];
        if en_comentario {
            if c == b')' {
                en_comentario = false;
            }
            i += 1;
            continue;
        }
        match c {
            b'(' => {
                en_comentario = true;
                i += 1;
                continue;
            }
            b';' => break,
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            c if c.is_ascii_alphabetic() => {}
            _ => {
                // Carácter completo (puede ser UTF-8 de varios bytes) para el mensaje.
                let ch = core::str::from_utf8(&texto[i..]).ok().and_then(|s| s.chars().next()).unwrap_or('?');
                return Err(error(TipoErrorGcode::CaracterInesperado(ch)));
            }
        }
        let letra = c.to_ascii_uppercase();
        i += 1;
        while i < texto.len() && texto[i].is_ascii_whitespace() {
            i += 1;
        }
        let inicio = i;
        if i < texto.len() && (texto[i] == b'+' || texto[i] == b'-') {
            i += 1;
        }
        let mut digitos = false;
        while i < texto.len() && texto[i].is_ascii_digit() {
            i += 1;
            digitos = true;
        }
        if i < texto.len() && texto[i] == b'.' {
            i += 1;
            while i < texto.len() && texto[i].is_ascii_digit() {
                i += 1;
                digitos = true;
            }
        }
        if !digitos {
            return Err(error(TipoErrorGcode::FaltaNumero(letra as char)));
        }
        let valor = Q64::leer(&texto[inicio..i]).ok_or(error(TipoErrorGcode::NumeroInvalido(letra as char)))?;
        if letra == b'N' {
            let entero = valor.piso();
            if valor.es_negativo() || Q64::de_entero(entero) != valor || entero > u32::MAX as i64 {
                return Err(error(TipoErrorGcode::NumeroBloqueInvalido));
            }
            linea.numero_bloque = Some(entero as u32);
        } else {
            linea.agregar(Palabra { letra, valor }).map_err(error)?;
        }
    }
    Ok(linea)
}

/// Recorre un texto G-code línea por línea (acepta `\n` y `\r\n`), devolviendo
/// solo las líneas con contenido. Sin alloc: sirve para archivos enormes.
pub struct Lineas<'a> {
    texto: &'a [u8],
    pos: usize,
    numero: u32,
}

impl<'a> Lineas<'a> {
    pub const fn nuevo(texto: &'a [u8]) -> Self {
        Self { texto, pos: 0, numero: 0 }
    }

    /// Retoma un recorrido guardado con `posicion()` y `numero()` (para
    /// procesar un programa de a partes, entre frames, sin guardar referencias
    /// al texto).
    pub const fn desde(texto: &'a [u8], pos: usize, numero: u32) -> Self {
        Self { texto, pos, numero }
    }

    /// Byte donde empieza la próxima línea a leer.
    pub const fn posicion(&self) -> usize {
        self.pos
    }

    /// Número de la última línea leída.
    pub const fn numero(&self) -> u32 {
        self.numero
    }
}

impl Iterator for Lineas<'_> {
    type Item = Result<LineaGcode, ErrorGcode>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.pos < self.texto.len() {
            let resto = &self.texto[self.pos..];
            let fin = resto.iter().position(|&c| c == b'\n').unwrap_or(resto.len());
            let mut cruda = &resto[..fin];
            if cruda.last() == Some(&b'\r') {
                cruda = &cruda[..cruda.len() - 1];
            }
            self.pos += fin + 1;
            self.numero += 1;
            match parsear_linea(cruda, self.numero) {
                Ok(l) if l.esta_vacia() => continue,
                otro => return Some(otro),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(t: &str) -> Q64 {
        Q64::leer(t.as_bytes()).unwrap()
    }

    #[test]
    fn lee_palabras_y_comentarios() {
        let l = parsear_linea(b"N10 g1 X-1.5 y +2 (comentario) Z.25 ; resto", 3).unwrap();
        assert_eq!(l.numero_bloque, Some(10));
        assert_eq!(l.numero_linea, 3);
        assert_eq!(l.valor(b'G'), Some(Q64::UNO));
        assert_eq!(l.valor(b'x'), Some(q("-1.5")));
        assert_eq!(l.valor(b'Y'), Some(Q64::de_entero(2)));
        assert_eq!(l.valor(b'Z'), Some(q("0.25")));
        assert!(l.tiene_coordenadas());
        assert_eq!(l.palabras().len(), 4);
    }

    #[test]
    fn varios_codigos_en_un_bloque() {
        let l = parsear_linea(b"G90 G17 G0 X1", 1).unwrap();
        let g: [Q64; 3] = [Q64::de_entero(90), Q64::de_entero(17), Q64::CERO];
        assert!(l.codigos(b'G').eq(g.into_iter()));
        assert_eq!(parsear_linea(b"G90.1", 1).unwrap().valor(b'G'), Some(q("90.1")));
    }

    #[test]
    fn errores_con_linea() {
        let e = parsear_linea(b"G1 X", 7).unwrap_err();
        assert_eq!(e, ErrorGcode { linea: 7, tipo: TipoErrorGcode::FaltaNumero('X') });
        assert_eq!(parsear_linea(b"G1 #5", 1).unwrap_err().tipo, TipoErrorGcode::CaracterInesperado('#'));
        assert_eq!(parsear_linea(b"G1 X\xc3\xb1", 1).unwrap_err().tipo, TipoErrorGcode::FaltaNumero('X'));
        assert_eq!(parsear_linea(b"N1.5 G0", 1).unwrap_err().tipo, TipoErrorGcode::NumeroBloqueInvalido);
        assert_eq!(parsear_linea(b"N-1 G0", 1).unwrap_err().tipo, TipoErrorGcode::NumeroBloqueInvalido);
        extern crate std;
        assert_eq!(std::format!("{e}"), "línea 7: falta número después de 'X'");
    }

    #[test]
    fn retomar_un_recorrido() {
        let texto = b"G0 X1\nG1 X2\nG1 X3\n";
        let mut l = Lineas::nuevo(texto);
        l.next();
        let (pos, num) = (l.posicion(), l.numero());
        let mut otra = Lineas::desde(texto, pos, num);
        assert_eq!(otra.next().unwrap().unwrap().numero_linea, 2);
        assert_eq!(otra.next().unwrap().unwrap().valor(b'X'), Some(Q64::de_entero(3)));
        assert!(otra.next().is_none());
    }

    #[test]
    fn recorre_texto_saltando_vacias() {
        let texto = b"%\r\n(cabecera)\r\nG21\r\n\r\n  ; nada\nG0 X1\nG1 X2 F100";
        let lineas: [u32; 3] = [3, 6, 7];
        let leidas = Lineas::nuevo(texto).map(|l| l.unwrap().numero_linea);
        assert!(leidas.eq(lineas.into_iter()));
    }
}
