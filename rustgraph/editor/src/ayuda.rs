//! **La ayuda al pasar el mouse:** si el puntero se queda quieto sobre una palabra, aparece un
//! cartel con su explicación. La explicación la da la app ([`poner_ayuda`](Editor::poner_ayuda),
//! cuando [`pide_ayuda`](Editor::pide_ayuda) le dice qué palabra) o, si no, el lenguaje (sus
//! `ayudas`: en G-code, qué hace cada G y cada M).

use super::{de_palabra, Editor, ALTO_LINEA, COLS_TAB, MARGEN};
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;
use rustgraph_texto::{dibujar_texto_con, x_columna};

/// El largo máximo de la ayuda que da la app (bytes).
pub const MAX_AYUDA: usize = 256;
/// Cuánto tiene que quedarse quieto el puntero.
pub const REPOSO_NS: u64 = 600_000_000;
/// Columnas por renglón del cartel.
const COLS_CARTEL: usize = 48;
/// Renglones como máximo.
const RENGLONES_CARTEL: usize = 6;

pub(crate) struct Ayuda {
    /// Desde cuándo está quieto el puntero (se sabe al dibujar).
    pub(crate) quieto_desde: Option<u64>,
    pub(crate) ahora: u64,
    texto: [u8; MAX_AYUDA],
    n: usize,
    /// La palabra para la que la app dio `texto`.
    para: (usize, usize),
}

impl Ayuda {
    pub(crate) const fn nueva() -> Self {
        Self { quieto_desde: None, ahora: 0, texto: [0; MAX_AYUDA], n: 0, para: (0, 0) }
    }
}

impl Editor<'_> {
    /// La posición del carácter que está bajo el punto `p` (no el borde más cercano).
    fn caracter_en(&self, p: Point2D) -> Option<usize> {
        let x_texto = self.area.x + self.ancho_numeros() + MARGEN;
        let ancho = self.area.w as i32 - self.ancho_numeros() - MARGEN - self.ancho_derecho();
        if p.x < x_texto || p.x >= x_texto + ancho || p.y < self.area.y + MARGEN || !self.area.contains(p) {
            return None;
        }
        let fila = ((p.y - self.area.y - MARGEN) / ALTO_LINEA) as u32;
        if fila >= self.filas_entre(self.primera, self.total_lineas) {
            return None;
        }
        let linea = self.mover_filas(self.primera, fila as i64);
        let celda = x_columna(&self.fuente, 1).max(1);
        let col = ((p.x - x_texto + self.desp_x) / celda) as u32;
        let ini = self.offset_de_linea(linea);
        let fin = self.fin_linea(ini);
        let (mut c, mut i) = (0u32, ini);
        while i < fin {
            let ancho = if self.buf[i] == b'\t' { (c / COLS_TAB + 1) * COLS_TAB - c } else { 1 };
            if c + ancho > col {
                return Some(i);
            }
            c += ancho;
            i = self.siguiente(i);
        }
        None
    }

    /// La palabra bajo el puntero: [de, hasta).
    pub fn palabra_bajo_puntero(&self) -> Option<(usize, usize)> {
        let i = self.caracter_en(self.raton)?;
        if !de_palabra(self.buf[i]) {
            return None;
        }
        let de = self.inicio_palabra(i);
        let mut hasta = i;
        while hasta < self.n && de_palabra(self.buf[hasta]) {
            hasta += 1;
        }
        Some((de, hasta))
    }

    /// ¿Lleva el puntero quieto lo suficiente (y no hay otra cosa en curso)?
    fn en_reposo(&self) -> bool {
        !self.arrastrando && !self.completar.abierto && self.ayuda.quieto_desde.is_some_and(|t| self.ayuda.ahora.saturating_sub(t) >= REPOSO_NS)
    }

    /// La palabra para la que se espera ayuda (el puntero quieto sobre ella). La app responde
    /// con [`poner_ayuda`](Self::poner_ayuda).
    pub fn pide_ayuda(&self) -> Option<&[u8]> {
        if !self.en_reposo() {
            return None;
        }
        self.palabra_bajo_puntero().map(|(a, b)| &self.buf[a..b])
    }

    /// La explicación de la palabra bajo el puntero (la que pidió [`pide_ayuda`]). Si pasa de
    /// [`MAX_AYUDA`] bytes, se corta y devuelve `false`.
    pub fn poner_ayuda(&mut self, texto: &[u8]) -> bool {
        let Some(para) = self.palabra_bajo_puntero() else { return false };
        let mut n = texto.len().min(MAX_AYUDA);
        // Sin cortar un carácter UTF-8 por la mitad.
        while n > 0 && n < texto.len() && texto[n] & 0xC0 == 0x80 {
            n -= 1;
        }
        self.ayuda.texto[..n].copy_from_slice(&texto[..n]);
        self.ayuda.n = n;
        self.ayuda.para = para;
        n == texto.len()
    }

    /// El texto del cartel, si corresponde mostrarlo.
    pub fn ayuda_visible(&self) -> Option<&[u8]> {
        if !self.en_reposo() {
            return None;
        }
        let (a, b) = self.palabra_bajo_puntero()?;
        if self.ayuda.n > 0 && self.ayuda.para == (a, b) {
            return Some(&self.ayuda.texto[..self.ayuda.n]);
        }
        self.lenguaje.ayuda(&self.buf[a..b]).map(str::as_bytes)
    }

    /// El puntero se movió.
    pub(crate) fn puntero_movido(&mut self, p: Point2D) {
        if p != self.raton {
            self.ayuda.quieto_desde = None;
        }
    }

    /// Dibuja el cartel (al final del dibujo, encima de todo).
    pub(crate) fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        let Some(texto) = self.ayuda_visible() else { return };
        let Ok(texto) = core::str::from_utf8(texto) else { return };
        // Renglones de hasta COLS_CARTEL caracteres, cortando en los blancos.
        let mut renglones: [(usize, usize); RENGLONES_CARTEL] = [(0, 0); RENGLONES_CARTEL];
        let mut nr = 0;
        let mut resto = texto;
        let mut base = 0;
        let mut mas_ancho = 0;
        while !resto.is_empty() && nr < RENGLONES_CARTEL {
            let mut corte = resto.len();
            let mut cuenta = 0;
            let mut ultimo_blanco = None;
            for (i, c) in resto.char_indices() {
                if cuenta == COLS_CARTEL {
                    corte = ultimo_blanco.unwrap_or(i);
                    break;
                }
                if c == ' ' {
                    ultimo_blanco = Some(i);
                }
                cuenta += 1;
            }
            let renglon = &resto[..corte];
            mas_ancho = mas_ancho.max(renglon.chars().count());
            renglones[nr] = (base, base + corte);
            nr += 1;
            let salto = if resto[corte..].starts_with(' ') { 1 } else { 0 };
            base += corte + salto;
            resto = &resto[corte + salto..];
        }
        let w = x_columna(&self.fuente, mas_ancho as u32) + 2 * MARGEN;
        let h = nr as i32 * ALTO_LINEA + MARGEN;
        // Debajo del puntero; si no entra, arriba.
        let mut x = self.raton.x.min(self.area.x + self.area.w as i32 - w - 2).max(self.area.x);
        let mut y = self.raton.y + ALTO_LINEA;
        if y + h > self.area.y + self.area.h as i32 {
            y = self.raton.y - ALTO_LINEA - h;
        }
        x = x.max(self.area.x);
        y = y.max(self.area.y);
        let caja = Rect::new(x, y, w as u32, h as u32);
        s.fill_rect(caja, mezclar(p.texto, p.vista, 20));
        s.stroke_rect(caja, 1, p.borde());
        let dy = (ALTO_LINEA - self.fuente.alto as i32) / 2;
        for (k, &(a, b)) in renglones[..nr].iter().enumerate() {
            dibujar_texto_con(s, x + MARGEN, y + MARGEN / 2 + k as i32 * ALTO_LINEA + dy, &texto[a..b], &self.fuente, p.texto);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::editor;
    use bus::Evento;
    use std::vec;
    extern crate std;

    /// El centro de la celda (línea, columna), desde 0.
    fn punto(e: &Editor, linea: i32, col: u32) -> Point2D {
        let x = e.area.x + e.ancho_numeros() + MARGEN + x_columna(&e.fuente, col) + 2;
        Point2D::new(x, e.area.y + MARGEN + linea * ALTO_LINEA + ALTO_LINEA / 2)
    }

    #[test]
    fn ayuda_del_lenguaje_al_quedarse_quieto() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10\nM30");
        let area = e.area;
        let p = punto(&e, 0, 1);
        e.procesar(&Evento::MouseMove(p), area);
        assert_eq!(e.palabra_bajo_puntero(), Some((0, 2)));
        // Hasta que pasa el tiempo, nada.
        e.ayuda.quieto_desde = Some(1_000);
        e.ayuda.ahora = 1_000 + REPOSO_NS - 1;
        assert_eq!(e.ayuda_visible(), None);
        e.ayuda.ahora = 1_000 + REPOSO_NS;
        assert_eq!(e.ayuda_visible(), Some("Movimiento lineal al avance F".as_bytes()));
        assert_eq!(e.pide_ayuda(), Some(&b"G1"[..]));
        // Moverse lo borra; en «M30», la suya.
        let q = punto(&e, 1, 2);
        e.procesar(&Evento::MouseMove(q), area);
        assert_eq!(e.ayuda.quieto_desde, None);
        e.ayuda.quieto_desde = Some(0);
        e.ayuda.ahora = REPOSO_NS;
        assert_eq!(e.ayuda_visible(), Some("Fin del programa y vuelta al principio".as_bytes()));
        // Fuera del texto (después del final de la línea), nada.
        let r = punto(&e, 1, 10);
        e.procesar(&Evento::MouseMove(r), area);
        assert_eq!(e.palabra_bajo_puntero(), None);
    }

    #[test]
    fn la_app_da_su_ayuda() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "AVANCE_MAXIMO = 3000");
        let area = e.area;
        e.procesar(&Evento::MouseMove(punto(&e, 0, 4)), area);
        e.ayuda.quieto_desde = Some(0);
        e.ayuda.ahora = REPOSO_NS;
        assert_eq!(e.pide_ayuda(), Some(&b"AVANCE_MAXIMO"[..]));
        assert_eq!(e.ayuda_visible(), None);
        assert!(e.poner_ayuda("El avance más alto de la máquina (mm/min)".as_bytes()));
        assert_eq!(e.ayuda_visible(), Some("El avance más alto de la máquina (mm/min)".as_bytes()));
        // Demasiado larga: se corta (sin romper un carácter) y lo dice.
        let larga = "ñ".repeat(200);
        assert!(!e.poner_ayuda(larga.as_bytes()));
        assert!(core::str::from_utf8(e.ayuda_visible().unwrap()).is_ok());
        // Se dibuja dentro del área.
        let (w, h) = (500u32, 300u32);
        let mut px = vec![0x00123456u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        e.ayuda.quieto_desde = Some(0);
        e.dibujar(&s, &Paleta::oscura(), area, REPOSO_NS);
        assert!(e.ayuda_visible().is_some());
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                assert!(area.contains(Point2D::new(x, y)) || px[(y as u32 * w + x as u32) as usize] == 0x00123456);
            }
        }
    }
}
