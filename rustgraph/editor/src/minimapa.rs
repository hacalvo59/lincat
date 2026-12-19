//! El minimapa: una columna a la derecha con el texto en chico (cada línea, [`ALTO_FILA`]
//! píxeles; cada letra, un píxel) y la zona que se ve marcada. Un clic o un arrastre lleva la
//! vista a esa línea.
//!
//! Dibuja solo las líneas que entran en la columna: el costo no depende del tamaño del archivo.

use super::{es_continuacion, Editor, Estado, BARRA, COLS_TAB};
use motor::Rect;
use rustgraph_aspecto::{mezclar, EsquemaCodigo, Paleta};
use rustgraph_render::Surface;

/// Ancho de la columna (píxeles).
pub(crate) const ANCHO: i32 = 72;
/// Alto de cada línea en el minimapa (píxeles).
pub(crate) const ALTO_FILA: i32 = 2;
/// Margen a los costados del texto chico.
const MARGEN_MINI: i32 = 2;

impl Editor<'_> {
    /// Dónde va el minimapa (si está encendido y ya se conoce el área).
    pub(crate) fn rect_minimapa(&self) -> Option<Rect> {
        if !self.minimapa || self.area.w as i32 <= ANCHO + BARRA {
            return None;
        }
        let x = self.area.x + self.area.w as i32 - BARRA - ANCHO;
        Some(Rect::new(x, self.area.y, ANCHO as u32, self.area.h))
    }

    fn filas_mini(&self) -> u32 {
        (self.area.h as i32 / ALTO_FILA).max(1) as u32
    }

    /// La primera línea que muestra el minimapa: si no entran todas, avanza en proporción a la
    /// vista, así la zona visible siempre queda dentro.
    pub(crate) fn primera_mini(&self) -> u32 {
        let filas = self.filas_mini();
        if self.total_lineas <= filas {
            return 0;
        }
        let rango = self.total_lineas.saturating_sub(self.lineas_visibles()).max(1);
        ((self.total_lineas - filas) as u64 * self.primera.min(rango) as u64 / rango as u64) as u32
    }

    /// Clic o arrastre en la altura `y`: centra la vista en esa línea.
    pub(crate) fn minimapa_a(&mut self, y: i32) {
        let fila = ((y - self.area.y).max(0) / ALTO_FILA) as u32;
        let linea = (self.primera_mini() + fila).min(self.total_lineas - 1);
        let destino = linea.saturating_sub(self.lineas_visibles() / 2);
        self.desplazar(destino as i32 - self.primera as i32);
    }

    /// Dibuja el minimapa en `r`, con los colores del lenguaje; `estado`: el del lector al
    /// comienzo de su primera línea.
    pub(crate) fn dibujar_minimapa(&self, s: &Surface, p: &Paleta, esquema: &EsquemaCodigo, r: Rect, estado: Estado) {
        s.fill_rect(r, mezclar(p.texto, p.vista, 6));
        let filas = self.filas_mini();
        let pm = self.primera_mini();
        // La zona que se ve.
        let vis = self.lineas_visibles();
        if self.primera + vis > pm && self.primera < pm + filas {
            let desde = self.primera.max(pm) - pm;
            let hasta = (self.primera + vis).min(pm + filas) - pm;
            let zona = Rect::new(r.x, r.y + desde as i32 * ALTO_FILA, r.w, (hasta - desde) * ALTO_FILA as u32);
            s.fill_rect(zona, mezclar(p.texto, p.vista, 22));
        }
        let max_cols = (ANCHO - 2 * MARGEN_MINI) as u32;
        let mut off = self.offset_de_linea(pm);
        let mut estado = estado;
        for f in 0..filas {
            let linea = pm + f;
            if linea >= self.total_lineas || off > self.n {
                break;
            }
            let fin = self.fin_linea(off);
            let y = r.y + f as i32 * ALTO_FILA;
            let t = &self.buf[off..fin];
            let mut col = 0u32;
            // Cada tramo, un trazo de un píxel por letra (sin los blancos).
            estado = self.lenguaje.leer_linea(t, estado, |a, b, clase| {
                let color = mezclar(clase.color(esquema), p.vista, 190);
                let mut i = a;
                while i < b && col < max_cols {
                    match t[i] {
                        b'\t' => col = (col / COLS_TAB + 1) * COLS_TAB,
                        b' ' => col += 1,
                        _ => {
                            let c0 = col;
                            let mut j = i;
                            while j < b && t[j] != b' ' && t[j] != b'\t' && col < max_cols {
                                if !es_continuacion(t[j]) {
                                    col += 1;
                                }
                                j += 1;
                            }
                            s.fill_rect(Rect::new(r.x + MARGEN_MINI + c0 as i32, y, col - c0, 1), color);
                            i = j;
                            continue;
                        }
                    }
                    i += 1;
                }
            });
            off = fin + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::editor;
    use bus::Evento;
    use motor::Point2D;
    use std::vec;
    use std::vec::Vec;
    extern crate std;

    fn texto_de(lineas: u32) -> std::string::String {
        let mut t = std::string::String::new();
        for i in 0..lineas {
            if i > 0 {
                t.push('\n');
            }
            t.push_str("G1 X10 Y20");
        }
        t
    }

    #[test]
    fn ocupa_su_lugar_y_achica_el_texto() {
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let mut e = editor(&mut b, "G1");
        assert!(e.rect_minimapa().is_none());
        let sin = e.area.w as i32 - e.ancho_numeros() - e.ancho_derecho();
        e.minimapa = true;
        let r = e.rect_minimapa().unwrap();
        assert_eq!(r.x + r.w as i32, e.area.x + e.area.w as i32 - BARRA);
        assert_eq!(e.area.w as i32 - e.ancho_numeros() - e.ancho_derecho(), sin - ANCHO);
    }

    #[test]
    fn la_zona_visible_queda_dentro() {
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let texto = texto_de(1000);
        let mut e = editor(&mut b, &texto);
        e.minimapa = true;
        let filas = e.filas_mini();
        let vis = e.lineas_visibles();
        assert!(1000 > filas);
        for primera in [0u32, 1, 100, 500, 990 - vis, 1000 - vis] {
            e.desplazar(primera as i32 - e.primera as i32);
            let pm = e.primera_mini();
            assert!(pm <= e.primera, "primera {primera}: minimapa desde {pm}");
            assert!(e.primera + vis <= pm + filas, "primera {primera}: no se ve el final");
        }
        // Arriba de todo, el minimapa empieza en la primera; abajo de todo, termina en la última.
        e.desplazar(-2000);
        assert_eq!(e.primera_mini(), 0);
        e.desplazar((1000 - vis) as i32);
        assert_eq!(e.primera_mini() + filas, 1000);
    }

    #[test]
    fn clic_centra_la_vista() {
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let texto = texto_de(1000);
        let mut e = editor(&mut b, &texto);
        e.minimapa = true;
        let r = e.rect_minimapa().unwrap();
        let area = e.area;
        // La fila 40 del minimapa (con la vista arriba) es la línea 40.
        let p = Point2D::new(r.x + 10, r.y + 40 * ALTO_FILA + 1);
        assert!(e.procesar(&Evento::MouseClick(p), area));
        let vis = e.lineas_visibles();
        assert_eq!(e.primera, 40 - vis / 2);
        // El cursor no se movió y el clic no seleccionó texto.
        assert_eq!(e.seleccion(), (0, 0));
        // Arrastrar sigue moviendo la vista; soltar termina.
        let q = Point2D::new(r.x + 10, r.y + 60 * ALTO_FILA);
        assert!(e.procesar(&Evento::MouseMove(q), area));
        assert!(e.primera > 40 - vis / 2);
        e.procesar(&Evento::MouseSuelto(q), area);
        assert!(!e.procesar(&Evento::MouseMove(p), area));
    }

    #[test]
    fn dibuja_dentro_de_su_columna() {
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let texto = texto_de(300);
        let mut e = editor(&mut b, &texto);
        e.minimapa = true;
        let (w, h) = (400u32, e.area.h);
        let mut px: Vec<u32> = vec![0; (w * h) as usize];
        // SAFETY: `px` vive hasta el final de la prueba y mide w × h.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let p = Paleta::oscura();
        let area = e.area;
        e.dibujar(&s, &p, area, 0);
        let r = e.rect_minimapa().unwrap();
        // Hay trazos de texto en la columna (algo distinto del fondo y de la zona visible).
        let fondo = s.pack(mezclar(p.texto, p.vista, 6));
        let zona = s.pack(mezclar(p.texto, p.vista, 22));
        let y = r.y + 10 * ALTO_FILA;
        let trazos = (r.x..r.x + r.w as i32).filter(|&x| {
            let c = px[(y as u32 * w + x as u32) as usize];
            c != fondo && c != zona
        });
        assert!(trazos.count() >= 8);
    }
}
