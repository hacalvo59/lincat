//! **Imprimir:** el texto a un PDF (A4, letra Courier de 9 puntos, números de línea y un
//! encabezado con el título y el número de página). El PDF se escribe en la memoria que da la
//! app; se imprime o se guarda como cualquier PDF.
//!
//! - Las líneas largas siguen en el renglón de abajo (sin número).
//! - Los caracteres de Latín-1 (á, ñ, ü…) salen bien; los demás, como `?`.
//! - Hasta [`MAX_PAGINAS`] páginas; más, lo dice ([`ErrorPdf::DemasiadasPaginas`]).

use super::{Editor, COLS_TAB};

/// Cuántas páginas puede tener el PDF.
pub const MAX_PAGINAS: usize = 1000;
/// Renglones por página.
pub const RENGLONES_PAGINA: usize = 66;
/// Caracteres por renglón (sin el número de línea).
pub const COLS_RENGLON: usize = 88;

/// Por qué no se pudo armar el PDF.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorPdf {
    /// No entra en la memoria dada.
    NoEntra,
    DemasiadasPaginas { paginas: usize },
}

/// Escribe en un trozo de memoria, avisando si se acaba.
struct Pluma<'s> {
    s: &'s mut [u8],
    n: usize,
    lleno: bool,
}

impl Pluma<'_> {
    fn bytes(&mut self, b: &[u8]) {
        match self.s.get_mut(self.n..self.n + b.len()) {
            Some(d) => {
                d.copy_from_slice(b);
                self.n += b.len();
            }
            None => self.lleno = true,
        }
    }
    fn txt(&mut self, t: &str) {
        self.bytes(t.as_bytes());
    }
    fn num(&mut self, v: usize) {
        let mut d = [0u8; 20];
        let mut i = d.len();
        let mut v = v;
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.bytes(&d[i..]);
    }
    /// Un número con ceros a la izquierda hasta `ancho` cifras (para dejar lugar y volver).
    fn num_fijo(&mut self, v: usize, ancho: usize) {
        let mut d = [b'0'; 20];
        let mut v = v;
        for k in (0..ancho).rev() {
            d[k] = b'0' + (v % 10) as u8;
            v /= 10;
        }
        self.bytes(&d[..ancho]);
    }
}

/// Un carácter UTF-8 en WinAnsi (Latín-1); `?` si no tiene.
fn a_latin1(t: &[u8], i: usize) -> (u8, usize) {
    match t[i] {
        b if b < 0x80 => (b, 1),
        0xC2 if i + 1 < t.len() => (t[i + 1], 2),
        0xC3 if i + 1 < t.len() => (t[i + 1].wrapping_add(0x40), 2),
        b => {
            let largo = match b {
                0xF0..=0xFF => 4,
                0xE0..=0xEF => 3,
                _ => 2,
            };
            (b'?', largo.min(t.len() - i))
        }
    }
}

impl Editor<'_> {
    /// Recorre los renglones del texto: avisa (número de línea o 0 si sigue la anterior, bytes).
    fn renglones(&self, mut f: impl FnMut(u32, &[u8])) {
        let t = &self.buf[..self.n];
        let mut linea = 1u32;
        let mut ini = 0;
        loop {
            let fin = t[ini..].iter().position(|&b| b == b'\n').map_or(t.len(), |k| ini + k);
            // Cortar en renglones de COLS_RENGLON caracteres (los tabuladores ocupan columnas).
            let (mut a, mut col, mut i, mut primero) = (ini, 0usize, ini, true);
            while i < fin {
                let ancho = if t[i] == b'\t' { (col / COLS_TAB as usize + 1) * COLS_TAB as usize - col } else { 1 };
                if col + ancho > COLS_RENGLON {
                    f(if primero { linea } else { 0 }, &t[a..i]);
                    primero = false;
                    a = i;
                    col = 0;
                    continue;
                }
                col += ancho;
                i += a_latin1(t, i).1.max(1);
            }
            f(if primero { linea } else { 0 }, &t[a..fin]);
            if fin >= t.len() {
                break;
            }
            ini = fin + 1;
            linea += 1;
        }
    }

    /// Cuántas páginas ocupa el texto al imprimirlo.
    pub fn paginas(&self) -> usize {
        let mut r = 0usize;
        self.renglones(|_, _| r += 1);
        r.div_ceil(RENGLONES_PAGINA).max(1)
    }

    /// Escribe el PDF en `salida`. Devuelve cuántos bytes ocupa.
    pub fn a_pdf(&self, titulo: &str, salida: &mut [u8]) -> Result<usize, ErrorPdf> {
        let paginas = self.paginas();
        if paginas > MAX_PAGINAS {
            return Err(ErrorPdf::DemasiadasPaginas { paginas });
        }
        // Objetos: 1 catálogo, 2 páginas, 3 letra; por página, la página y su contenido.
        let objetos = 3 + 2 * paginas;
        let mut lugar = [0usize; 3 + 2 * MAX_PAGINAS + 1];
        let mut p = Pluma { s: salida, n: 0, lleno: false };
        p.txt("%PDF-1.4\n%\u{e2}\u{e3}\u{cf}\u{d3}\n");
        lugar[1] = p.n;
        p.txt("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        lugar[2] = p.n;
        p.txt("2 0 obj\n<< /Type /Pages /Count ");
        p.num(paginas);
        p.txt(" /Kids [");
        for k in 0..paginas {
            p.num(4 + 2 * k);
            p.txt(" 0 R ");
        }
        p.txt("] >>\nendobj\n");
        lugar[3] = p.n;
        p.txt("3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n");

        // Las páginas, una por una, recorriendo los renglones.
        let mut pagina = 0usize;
        let mut en_pagina = RENGLONES_PAGINA; // fuerza a abrir la primera
        let mut inicio_flujo = 0usize;
        let mut lugar_largo = 0usize;
        self.renglones(|linea, t| {
            if en_pagina == RENGLONES_PAGINA {
                if pagina > 0 {
                    cerrar_pagina(&mut p, inicio_flujo, lugar_largo);
                }
                (inicio_flujo, lugar_largo) = abrir_pagina(&mut p, pagina, paginas, titulo, &mut lugar);
                pagina += 1;
                en_pagina = 0;
            }
            p.txt("(");
            if linea > 0 {
                // El número, a la derecha en 5 columnas, y dos blancos.
                let mut d = [b' '; 5];
                let mut v = linea as usize;
                let mut k = 5;
                while v > 0 && k > 0 {
                    k -= 1;
                    d[k] = b'0' + (v % 10) as u8;
                    v /= 10;
                }
                p.bytes(&d);
                p.txt("  ");
            } else {
                p.txt("       ");
            }
            escribir_texto(&mut p, t);
            p.txt(") '\n");
            en_pagina += 1;
        });
        cerrar_pagina(&mut p, inicio_flujo, lugar_largo);

        // La tabla de dónde está cada objeto.
        let xref = p.n;
        p.txt("xref\n0 ");
        p.num(objetos + 1);
        p.txt("\n0000000000 65535 f \n");
        for &l in &lugar[1..=objetos] {
            p.num_fijo(l, 10);
            p.txt(" 00000 n \n");
        }
        p.txt("trailer\n<< /Size ");
        p.num(objetos + 1);
        p.txt(" /Root 1 0 R >>\nstartxref\n");
        p.num(xref);
        p.txt("\n%%EOF\n");
        if p.lleno {
            return Err(ErrorPdf::NoEntra);
        }
        Ok(p.n)
    }
}

/// Abre la página `pagina` (objetos página y contenido) y escribe su encabezado. Devuelve dónde
/// empieza su flujo y dónde va su largo.
fn abrir_pagina(p: &mut Pluma, pagina: usize, paginas: usize, titulo: &str, lugar: &mut [usize]) -> (usize, usize) {
    let obj = 4 + 2 * pagina;
    lugar[obj] = p.n;
    p.num(obj);
    p.txt(" 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents ");
    p.num(obj + 1);
    p.txt(" 0 R >>\nendobj\n");
    lugar[obj + 1] = p.n;
    p.num(obj + 1);
    p.txt(" 0 obj\n<< /Length ");
    let ll = p.n;
    p.num_fijo(0, 10);
    p.txt(" >>\nstream\n");
    let ini = p.n;
    // Encabezado: el título y «página n de m».
    p.txt("BT\n/F1 9 Tf\n40 810 Td\n(");
    escribir_texto(p, titulo.as_bytes());
    p.txt(") Tj\n440 0 Td\n(p\\341gina ");
    p.num(pagina + 1);
    p.txt(" de ");
    p.num(paginas);
    p.txt(") Tj\n-440 -24 Td\n11 TL\n");
    (ini, ll)
}

/// Cierra el flujo de la página y vuelve a escribir su largo (10 cifras reservadas).
fn cerrar_pagina(p: &mut Pluma, inicio_flujo: usize, lugar_largo: usize) {
    p.txt("ET\n");
    let largo = p.n - inicio_flujo;
    p.txt("endstream\nendobj\n");
    if !p.lleno {
        let fin = p.n;
        p.n = lugar_largo;
        p.num_fijo(largo, 10);
        p.n = fin;
    }
}

/// Un texto dentro de `( )` de PDF: Latín-1, con `\`, `(` y `)` escapados, los tabuladores
/// como blancos y los bytes de fuera de ASCII en octal.
fn escribir_texto(p: &mut Pluma, t: &[u8]) {
    let mut i = 0;
    let mut col = 0usize;
    while i < t.len() {
        let (b, largo) = a_latin1(t, i);
        i += largo;
        match b {
            b'\t' => {
                let hasta = (col / COLS_TAB as usize + 1) * COLS_TAB as usize;
                while col < hasta {
                    p.txt(" ");
                    col += 1;
                }
                continue;
            }
            b'\\' | b'(' | b')' => p.bytes(&[b'\\', b]),
            0x20..=0x7E => p.bytes(&[b]),
            _ => p.bytes(&[b'\\', b'0' + (b >> 6), b'0' + ((b >> 3) & 7), b'0' + (b & 7)]),
        }
        col += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::editor;
    use std::vec;
    extern crate std;

    fn buscar(h: &[u8], a: &[u8]) -> Option<usize> {
        h.windows(a.len()).position(|w| w == a)
    }

    /// Lee el número decimal que empieza en `i`.
    fn numero(t: &[u8], i: usize) -> usize {
        t[i..].iter().take_while(|b| b.is_ascii_digit()).fold(0, |v, &b| v * 10 + (b - b'0') as usize)
    }

    #[test]
    fn un_pdf_bien_armado() {
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let mut texto = std::string::String::from("(año) \\ niño\tfin\n");
        for i in 0..100 {
            texto.push_str(&std::format!("G1 X{i}\n"));
        }
        texto.push_str(&"x".repeat(COLS_RENGLON + 5));
        let e = editor(&mut b, &texto);
        // 102 líneas + 1 renglón de más por la línea larga = 103 renglones: 2 páginas.
        assert_eq!(e.paginas(), 2);
        let mut salida = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let n = e.a_pdf("programa.nc", &mut salida).unwrap();
        let pdf = &salida[..n];
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        assert!(buscar(pdf, b"/Count 2").is_some());
        // Los escapes y los acentos (á = \341 en Latín-1, ñ = \361).
        assert!(buscar(pdf, b"(    1  \\(a\\361o\\) \\\\ ni\\361o    fin) '").is_some());
        assert!(buscar(pdf, b"(p\\341gina 2 de 2)").is_some());
        // La tabla: cada objeto está donde dice.
        let sx = buscar(pdf, b"startxref\n").unwrap() + 10;
        let xref = numero(pdf, sx);
        assert!(pdf[xref..].starts_with(b"xref\n0 8\n"));
        let filas = xref + b"xref\n0 8\n".len() + 20;
        for obj in 1..8 {
            let lugar = numero(pdf, filas + (obj - 1) * 20);
            let cabeza = std::format!("{obj} 0 obj");
            assert!(pdf[lugar..].starts_with(cabeza.as_bytes()), "objeto {obj}");
        }
        // Y cada flujo mide lo que dice su /Length.
        let mut desde = 0;
        while let Some(k) = buscar(&pdf[desde..], b"/Length ") {
            let i = desde + k + 8;
            let largo = numero(pdf, i);
            let ini = i + buscar(&pdf[i..], b"stream\n").unwrap() + 7;
            assert!(pdf[ini + largo..].starts_with(b"endstream"));
            desde = ini;
        }
    }

    #[test]
    fn sin_lugar_lo_dice() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let e = editor(&mut b, "G1 X1\nG1 X2");
        let mut chica = [0u8; 200];
        assert_eq!(e.a_pdf("x", &mut chica), Err(ErrorPdf::NoEntra));
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let e = editor(&mut b2, "");
        let mut salida = vec![0u8; crate::bytes_memoria(4096)];
        assert!(e.a_pdf("vacío", &mut salida).is_ok());
        assert_eq!(e.paginas(), 1);
    }
}
