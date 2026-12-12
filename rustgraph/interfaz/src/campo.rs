//! Campo de texto de una línea con UTF-8 (nombres de archivo, búsqueda).

use rustgraph_teclado::{codigo, Teclado};
use rustgraph_aspecto::{mezclar, Paleta};
use motor::Rect;
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const CAP_CAMPO: usize = 255;
pub const ALTO_CAMPO: u32 = 34;

/// Campo UTF-8 de hasta `CAP_CAMPO` bytes. Cursor siempre en límite de carácter.
#[derive(Clone)]
pub struct CampoLinea {
    b: [u8; CAP_CAMPO],
    n: usize,
    cur: usize,
    pub foco: bool,
    /// Tecla muerta esperando su letra (el teclado llega prestado, la espera es del campo).
    muerta: Option<char>,
}

impl Default for CampoLinea {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl CampoLinea {
    pub const fn nuevo() -> Self {
        Self { b: [0; CAP_CAMPO], n: 0, cur: 0, foco: false, muerta: None }
    }

    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }

    /// Reemplaza el texto (se corta en un límite de carácter si no entra).
    pub fn fijar(&mut self, t: &str) {
        let mut n = t.len().min(CAP_CAMPO);
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        self.b[..n].copy_from_slice(&t.as_bytes()[..n]);
        self.n = n;
        self.cur = n;
    }

    pub fn insertar(&mut self, c: char) -> bool {
        let mut tmp = [0u8; 4];
        let s = c.encode_utf8(&mut tmp).as_bytes();
        if self.n + s.len() > CAP_CAMPO {
            return false;
        }
        self.b.copy_within(self.cur..self.n, self.cur + s.len());
        self.b[self.cur..self.cur + s.len()].copy_from_slice(s);
        self.n += s.len();
        self.cur += s.len();
        true
    }

    fn anterior(&self, mut p: usize) -> usize {
        while p > 0 {
            p -= 1;
            if self.b[p] & 0xC0 != 0x80 {
                break;
            }
        }
        p
    }

    fn siguiente(&self, mut p: usize) -> usize {
        while p < self.n {
            p += 1;
            if p == self.n || self.b[p] & 0xC0 != 0x80 {
                break;
            }
        }
        p
    }

    /// Procesa una tecla presionada (los modificadores ya en `t`). `true` si cambió.
    pub fn tecla(&mut self, k: u32, t: &Teclado) -> bool {
        match k {
            codigo::RETROCESO if self.cur > 0 => {
                let a = self.anterior(self.cur);
                self.b.copy_within(self.cur..self.n, a);
                self.n -= self.cur - a;
                self.cur = a;
                true
            }
            codigo::SUPRIMIR if self.cur < self.n => {
                let b = self.siguiente(self.cur);
                self.b.copy_within(b..self.n, self.cur);
                self.n -= b - self.cur;
                true
            }
            codigo::IZQUIERDA => {
                self.cur = self.anterior(self.cur);
                true
            }
            codigo::DERECHA => {
                self.cur = self.siguiente(self.cur);
                true
            }
            codigo::INICIO => {
                self.cur = 0;
                true
            }
            codigo::FIN => {
                self.cur = self.n;
                true
            }
            _ => {
                // '/' no va en un nombre de archivo; el resto sí (UTF-8 incluido, con las teclas
                // muertas: ´ + a = á).
                let mut cambio = false;
                for c in rustgraph_teclado::componer(&mut self.muerta, t, k) {
                    if c != '/' {
                        cambio |= self.insertar(c);
                    }
                }
                cambio
            }
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, r: Rect, marcador: &str) {
        s.fill_rounded_rect(r, 6, mezclar(p.texto, p.vista, 8));
        if self.foco {
            s.stroke_rounded_rect(r, 6, 2, mezclar(p.acento, p.vista, 200));
        } else {
            s.stroke_rounded_rect(r, 6, 1, p.borde());
        }
        let s = s.con_recorte(r.inset(3));
        let ty = r.y + (r.h as i32 - Fuente::NORMAL.alto as i32) / 2;
        let antes = core::str::from_utf8(&self.b[..self.cur]).unwrap_or("");
        let xc = ancho_texto_con(antes, &Fuente::NORMAL) as i32;
        // Desplazar si el cursor no entra.
        let desp = (xc - (r.w as i32 - 24)).max(0);
        let x0 = r.x + 10 - desp;
        if self.n == 0 && !marcador.is_empty() {
            dibujar_texto_con(&s, x0, ty, marcador, &Fuente::NORMAL, p.texto_tenue);
        }
        dibujar_texto_con(&s, x0, ty, self.texto(), &Fuente::NORMAL, p.texto);
        if self.foco {
            s.fill_rect(Rect::new(x0 + xc, r.y + 7, 2, r.h - 14), p.texto);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_teclado::Distribucion;

    #[test]
    fn utf8_y_teclas() {
        let t = Teclado::nuevo(Distribucion::Latinoamerica);
        let mut c = CampoLinea::nuevo();
        for k in [25, 23, 46, 39, 18] {
            c.tecla(k, &t); // p i c ñ e
        }
        assert_eq!(c.texto(), "picñe");
        c.tecla(codigo::IZQUIERDA, &t);
        c.tecla(codigo::RETROCESO, &t);
        assert_eq!(c.texto(), "pice");
        c.tecla(codigo::INICIO, &t);
        c.tecla(codigo::SUPRIMIR, &t);
        assert_eq!(c.texto(), "ice");
        assert!(!c.tecla(53, &Teclado::nuevo(Distribucion::Us)), "'/' no se acepta");
        c.fijar("añoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñoñ");
        assert!(c.texto().len() <= CAP_CAMPO);
    }

    #[test]
    fn el_campo_escribe_con_teclas_muertas() {
        let t = Teclado::nuevo(Distribucion::Latinoamerica);
        let mut c = CampoLinea::nuevo();
        // c a m i ´ o n  →  camión (el teclado es prestado: la espera la lleva el campo)
        for k in [46, 30, 50, 23, 26, 24, 49] {
            c.tecla(k, &t);
        }
        assert_eq!(c.texto(), "camión");
    }
}
