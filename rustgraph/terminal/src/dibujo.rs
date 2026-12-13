//! **El dibujo:** la grilla con la letra monoespaciada y los colores del tema. Los 16 colores de
//! terminal salen de la paleta (como los del código); el cubo de 216 y los grises, de su
//! fórmula de siempre.

use super::{estilo, Celda, Color, Terminal};
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, x_columna, Fuente};

/// Alto de cada fila en píxeles.
pub const ALTO_FILA: i32 = 19;
const MARGEN: i32 = 4;
/// Cuántos caracteres se juntan en un solo trazo de texto.
const MAX_TRAMO: usize = 64;

/// Cuántas columnas y filas entran en `area` (para abrir la pty del mismo tamaño).
pub fn medida_para(area: Rect, fuente: &Fuente) -> (u16, u16) {
    let celda = x_columna(fuente, 1).max(1);
    let cols = ((area.w as i32 - 2 * MARGEN) / celda).clamp(1, u16::MAX as i32) as u16;
    let filas = ((area.h as i32 - 2 * MARGEN) / ALTO_FILA).clamp(1, u16::MAX as i32) as u16;
    (cols, filas)
}

/// El color `i` de los 256 de terminal, con el tema `p`.
pub fn color_ansi(i: u8, p: &Paleta) -> Rgb {
    let oscura = p.oscura;
    match i {
        0..=15 => {
            // Negro, rojo, verde, amarillo, azul, magenta, cian, blanco (y sus brillantes).
            let base: [Rgb; 8] = if oscura {
                [
                    Rgb::new(40, 40, 44),
                    Rgb::new(224, 96, 100),
                    Rgb::new(120, 196, 120),
                    Rgb::new(224, 190, 100),
                    p.acento,
                    Rgb::new(196, 130, 220),
                    Rgb::new(96, 196, 204),
                    Rgb::new(204, 204, 210),
                ]
            } else {
                [
                    Rgb::new(30, 30, 34),
                    Rgb::new(190, 40, 50),
                    Rgb::new(30, 130, 50),
                    Rgb::new(160, 110, 0),
                    p.acento,
                    Rgb::new(140, 60, 170),
                    Rgb::new(20, 130, 140),
                    Rgb::new(200, 200, 206),
                ]
            };
            let c = base[(i % 8) as usize];
            if i < 8 {
                c
            } else if oscura {
                mezclar(Rgb::new(255, 255, 255), c, 60)
            } else {
                mezclar(Rgb::new(0, 0, 0), c, 50)
            }
        }
        16..=231 => {
            let k = i - 16;
            let nivel = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Rgb::new(nivel(k / 36), nivel((k / 6) % 6), nivel(k % 6))
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            Rgb::new(g, g, g)
        }
    }
}

/// Los colores con que se ve una celda (frente, fondo), con el estilo aplicado.
fn colores(c: &Celda, p: &Paleta) -> (Rgb, Rgb) {
    let de = |col: Color, defecto: Rgb| match col {
        Color::Defecto => defecto,
        Color::Indice(i) => color_ansi(i, p),
        Color::Rgb(r, g, b) => Rgb::new(r, g, b),
    };
    let mut f = de(c.frente, p.texto);
    let mut b = de(c.fondo, p.vista);
    if c.estilo & estilo::TENUE != 0 {
        f = mezclar(f, b, 150);
    }
    if c.estilo & estilo::INVERSO != 0 {
        core::mem::swap(&mut f, &mut b);
    }
    (f, b)
}

impl Terminal<'_> {
    /// La fila que se ve en el renglón `y` (con el historial si se está mirando atrás).
    fn fila_visible(&self, y: u16) -> &[Celda] {
        let v = self.vista;
        if v > y as u32 {
            // Las primeras `v` filas son historial.
            self.fila_historial(v - y as u32).unwrap_or(&[])
        } else {
            self.fila(y - v as u16)
        }
    }

    /// La celda (columna, renglón) que está en el punto `p` de `area`, si hay una.
    pub fn celda_en(&self, area: Rect, fuente: &Fuente, p: motor::Point2D) -> Option<(u16, u16)> {
        let celda = x_columna(fuente, 1).max(1);
        let (dx, dy) = (p.x - area.x - MARGEN, p.y - area.y - MARGEN);
        if !area.contains(p) || dx < 0 || dy < 0 {
            return None;
        }
        let (c, f) = (dx / celda, dy / ALTO_FILA);
        (c < self.ancho as i32 && f < self.alto as i32).then_some((c as u16, f as u16))
    }

    /// El texto del renglón `y` tal como se ve (con el historial, si se está mirando atrás):
    /// un byte por columna, y `?` por cada carácter que no es ASCII (así las columnas quedan).
    pub fn texto_visible(&self, y: u16, salida: &mut [u8]) -> usize {
        let fila = self.fila_visible(y);
        let fin = fila.iter().rposition(|c| c.c != ' ').map_or(0, |i| i + 1).min(salida.len());
        for (o, c) in salida.iter_mut().zip(&fila[..fin]) {
            *o = if c.c.is_ascii() { c.c as u8 } else { b'?' };
        }
        fin
    }

    /// Subraya las columnas `desde..hasta` del renglón `y` (un enlace bajo el ratón).
    pub fn subrayar(&self, s: &Surface, area: Rect, fuente: &Fuente, y: u16, desde: u16, hasta: u16, color: Rgb) {
        let s = &s.con_recorte(area);
        let xa = area.x + MARGEN + x_columna(fuente, desde as u32);
        let xb = area.x + MARGEN + x_columna(fuente, hasta as u32);
        let yp = area.y + MARGEN + y as i32 * ALTO_FILA;
        s.fill_rect(Rect::new(xa, yp + ALTO_FILA - 3, (xb - xa).max(0) as u32, 1), color);
    }

    /// Dibuja la terminal en `area`.
    pub fn dibujar(&self, s: &Surface, p: &Paleta, area: Rect, fuente: &Fuente) {
        let s = &s.con_recorte(area);
        if s.bounds().is_empty() {
            return;
        }
        s.fill_rect(area, p.vista);
        let celda = x_columna(fuente, 1).max(1);
        let x0 = area.x + MARGEN;
        let dy = (ALTO_FILA - fuente.alto as i32) / 2;
        for y in 0..self.alto {
            let fila = self.fila_visible(y);
            let yp = area.y + MARGEN + y as i32 * ALTO_FILA;
            // Fondos y textos, por tramos de iguales colores y estilo.
            let mut x = 0usize;
            while x < fila.len() {
                let (f, b) = colores(&fila[x], p);
                let est = fila[x].estilo;
                let mut texto = [0u8; MAX_TRAMO * 4];
                let mut n = 0;
                let x_ini = x;
                while x < fila.len() && x - x_ini < MAX_TRAMO && colores(&fila[x], p) == (f, b) && fila[x].estilo == est {
                    let mut u = [0u8; 4];
                    let t = fila[x].c.encode_utf8(&mut u);
                    texto[n..n + t.len()].copy_from_slice(t.as_bytes());
                    n += t.len();
                    x += 1;
                }
                let xa = x0 + x_columna(fuente, x_ini as u32);
                let xb = x0 + x_columna(fuente, x as u32);
                if b != p.vista {
                    s.fill_rect(Rect::new(xa, yp, (xb - xa) as u32, ALTO_FILA as u32), b);
                }
                let t = core::str::from_utf8(&texto[..n]).unwrap_or("");
                if !t.trim_end().is_empty() {
                    // La negrita solo engrosa el trazo: el avance no cambia (las columnas quedan).
                    let fu = if est & estilo::NEGRITA != 0 { Fuente { semi: fuente.semi * 3 / 2, ..*fuente } } else { *fuente };
                    dibujar_texto_con(s, xa, yp + dy, t, &fu, f);
                }
                if est & estilo::SUBRAYADO != 0 {
                    s.fill_rect(Rect::new(xa, yp + ALTO_FILA - 3, (xb - xa) as u32, 1), f);
                }
            }
        }
        // El cursor (solo en la pantalla, no mirando el historial).
        if self.cursor_visible && self.vista == 0 {
            let xc = x0 + x_columna(fuente, self.cx as u32);
            let yc = area.y + MARGEN + self.cy as i32 * ALTO_FILA;
            let r = Rect::new(xc, yc, celda as u32, ALTO_FILA as u32);
            if self.foco {
                s.fill_rect(r, mezclar(p.texto, p.vista, 200));
                let c = self.fila(self.cy)[self.cx as usize];
                let mut u = [0u8; 4];
                dibujar_texto_con(s, xc, yc + dy, c.c.encode_utf8(&mut u), fuente, p.vista);
            } else {
                s.stroke_rect(r, 1, mezclar(p.texto, p.vista, 160));
            }
        }
        // Mirando el historial: una marca arriba a la derecha.
        if self.vista > 0 {
            let mut b = [0u8; 24];
            let n = rustgraph_texto::u32_a_dec(self.vista, &mut b);
            let t = core::str::from_utf8(&b[..n]).unwrap_or("");
            let w = x_columna(fuente, n as u32 + 2);
            let r = Rect::new(area.x + area.w as i32 - w - MARGEN, area.y + 2, w as u32, ALTO_FILA as u32);
            s.fill_rect(r, p.acento);
            dibujar_texto_con(s, r.x + celda, r.y + dy, t, fuente, p.sobre_acento);
        }
        s.stroke_rect(area, 1, if self.foco { mezclar(p.acento, p.vista, 200) } else { p.borde() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::memoria;
    use motor::Point2D;
    extern crate std;

    #[test]
    fn colores_del_tema_y_el_cubo() {
        let p = Paleta::oscura();
        assert_eq!(color_ansi(4, &p), p.acento);
        assert_eq!(color_ansi(16, &p), Rgb::new(0, 0, 0));
        assert_eq!(color_ansi(231, &p), Rgb::new(255, 255, 255));
        assert_eq!(color_ansi(196, &p), Rgb::new(255, 0, 0));
        assert_eq!(color_ansi(232, &p), Rgb::new(8, 8, 8));
        assert_eq!(color_ansi(255, &p), Rgb::new(238, 238, 238));
        // Inverso intercambia; tenue se acerca al fondo.
        let c = Celda { c: 'x', frente: Color::Indice(1), fondo: Color::Defecto, estilo: estilo::INVERSO };
        assert_eq!(colores(&c, &p), (p.vista, color_ansi(1, &p)));
    }

    #[test]
    fn dibuja_dentro_con_fondos_y_cursor() {
        let mut m = memoria(20, 4, 10);
        let mut t = Terminal::nueva(&mut m, 20, 4).unwrap();
        t.foco = true;
        t.recibir(b"\x1b[41m rojo \x1b[0m ok");
        let f = Fuente::MONO;
        let (w, h) = (400u32, 200u32);
        let mut px = std::vec![0x00123456u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba y mide w × h.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(10, 10, 300, 100);
        let p = Paleta::oscura();
        t.dibujar(&s, &p, area, &f);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                assert!(area.contains(Point2D::new(x, y)) || px[(y as u32 * w + x as u32) as usize] == 0x00123456);
            }
        }
        // El fondo rojo detrás de « rojo ».
        let x = area.x + MARGEN + 1;
        let y = area.y + MARGEN + 1;
        assert_eq!(px[(y as u32 * w + x as u32) as usize], s.pack(color_ansi(1, &p)));
        // El cursor (después de « ok»), lleno porque tiene el foco.
        let xc = area.x + MARGEN + x_columna(&f, 9) + 1;
        assert_eq!(px[(y as u32 * w + xc as u32) as usize], s.pack(mezclar(p.texto, p.vista, 200)));
        assert_eq!(medida_para(area, &f), (((300 - 8) / x_columna(&f, 1)) as u16, ((100 - 8) / ALTO_FILA) as u16));
    }

    #[test]
    fn la_celda_bajo_el_raton_y_el_texto_que_se_ve() {
        let mut m = memoria(20, 3, 10);
        let mut t = Terminal::nueva(&mut m, 20, 3).unwrap();
        t.recibir("uno\r\ndós x\r\ntres\r\ncuatro".as_bytes());
        let f = Fuente::MONO;
        let area = Rect::new(10, 10, 300, 100);
        let c = x_columna(&f, 1);
        let en = |col: i32, fila: i32| Point2D::new(area.x + MARGEN + col * c + 1, area.y + MARGEN + fila * ALTO_FILA + 1);
        assert_eq!(t.celda_en(area, &f, en(2, 1)), Some((2, 1)));
        assert_eq!(t.celda_en(area, &f, Point2D::new(5, 5)), None);
        assert_eq!(t.celda_en(area, &f, en(25, 1)), None, "más allá de las columnas");
        let mut b = [0u8; 40];
        let n = t.texto_visible(0, &mut b);
        assert_eq!(&b[..n], b"d?s x", "una columna por byte");
        // Mirando atrás, se ve el historial.
        t.desplazar(1);
        let n = t.texto_visible(0, &mut b);
        assert_eq!(&b[..n], b"uno");
        let n = t.texto_visible(0, &mut b[..2]);
        assert_eq!(&b[..n], b"un", "lo que no entra se corta");
    }
}
