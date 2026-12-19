//! **El aviso flotante** (la ayuda que aparece al dejar el puntero quieto sobre algo) y **la
//! barra de progreso**.

use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Cuánto tiene que quedarse quieto el puntero para que aparezca el aviso.
pub const REPOSO_AVISO_NS: u64 = 600_000_000;
const COLS: usize = 48;
const RENGLONES: usize = 6;
const ALTO: i32 = 22;

/// Sigue el puntero para saber cuándo mostrar un aviso.
#[derive(Copy, Clone, Debug, Default)]
pub struct Reposo {
    punto: Point2D,
    desde: Option<u64>,
}

impl Reposo {
    pub const fn nuevo() -> Self {
        Self { punto: Point2D::new(i32::MIN, i32::MIN), desde: None }
    }

    /// El puntero está en `p` en el momento `ahora`.
    pub fn puntero(&mut self, p: Point2D, ahora: u64) {
        if p != self.punto {
            self.punto = p;
            self.desde = Some(ahora);
        }
    }

    /// ¿Lleva quieto sobre `r` lo suficiente?
    pub fn quieto_sobre(&self, r: Rect, ahora: u64) -> bool {
        r.contains(self.punto) && self.desde.is_some_and(|d| ahora.saturating_sub(d) >= REPOSO_AVISO_NS)
    }

    pub const fn punto(&self) -> Point2D {
        self.punto
    }
}

/// Dibuja un aviso con `texto` junto al punto `p` (abajo; si no entra, arriba), sin salirse de
/// `limite`. Corta en renglones de hasta 48 caracteres; si el texto no entra en 6 renglones, el
/// último termina en «…» (se ve que falta algo).
pub fn dibujar_aviso(s: &Surface, p: &Paleta, punto: Point2D, texto: &str, limite: Rect, fuente: &Fuente) {
    let mut r = [(0usize, 0usize); RENGLONES];
    let mut n = 0;
    let mut base = 0;
    let mut resto = texto;
    let mut ancho = 0;
    while !resto.is_empty() && n < RENGLONES {
        let mut corte = resto.len();
        let mut blanco = None;
        for (k, (i, c)) in resto.char_indices().enumerate() {
            if k == COLS {
                corte = blanco.unwrap_or(i);
                break;
            }
            if c == ' ' {
                blanco = Some(i);
            }
        }
        ancho = ancho.max(ancho_texto_con(&resto[..corte], fuente) as i32);
        r[n] = (base, base + corte);
        n += 1;
        let salto = usize::from(resto[corte..].starts_with(' '));
        base += corte + salto;
        resto = &resto[corte + salto..];
    }
    if n == 0 {
        return;
    }
    // Si quedó texto afuera, el último renglón lleva «…»: la caja lo incluye.
    if !resto.is_empty() {
        let (a, b) = r[n - 1];
        ancho = ancho.max((ancho_texto_con(&texto[a..b], fuente) + ancho_texto_con("…", fuente)) as i32);
    }
    let w = ancho + 16;
    let h = n as i32 * ALTO + 8;
    let x = punto.x.min(limite.x + limite.w as i32 - w).max(limite.x);
    let y = if punto.y + 20 + h <= limite.y + limite.h as i32 { punto.y + 20 } else { (punto.y - 8 - h).max(limite.y) };
    let caja = Rect::new(x, y, w as u32, h as u32);
    let s = s.con_recorte(limite);
    s.fill_rounded_rect(caja, 5, mezclar(p.texto, p.fondo, 26));
    s.stroke_rounded_rect(caja, 5, 1, p.borde());
    let dy = (ALTO - fuente.alto as i32) / 2;
    for (k, &(a, b)) in r[..n].iter().enumerate() {
        dibujar_texto_con(&s, x + 8, y + 4 + k as i32 * ALTO + dy, &texto[a..b], fuente, p.texto);
    }
    if !resto.is_empty() {
        let (a, b) = r[n - 1];
        let xf = x + 8 + ancho_texto_con(&texto[a..b], fuente) as i32;
        dibujar_texto_con(&s, xf, y + 4 + (n as i32 - 1) * ALTO + dy, "…", fuente, p.texto);
    }
}

/// Una barra de progreso: `hecho` de `total` (con `total` 0, vacía).
pub fn dibujar_progreso(s: &Surface, p: &Paleta, area: Rect, hecho: u64, total: u64) {
    s.fill_rounded_rect(area, area.h / 2, mezclar(p.texto, p.vista, 30));
    if total == 0 {
        return;
    }
    let w = (area.w as u64 * hecho.min(total) / total) as u32;
    if w > 0 {
        s.fill_rounded_rect(Rect::new(area.x, area.y, w.max(area.h), area.h), area.h / 2, p.acento);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn reposo() {
        let mut r = Reposo::nuevo();
        let caja = Rect::new(0, 0, 100, 30);
        r.puntero(Point2D::new(10, 10), 1000);
        assert!(!r.quieto_sobre(caja, 1000 + REPOSO_AVISO_NS - 1));
        assert!(r.quieto_sobre(caja, 1000 + REPOSO_AVISO_NS));
        // Moverse vuelve a empezar; el mismo punto no.
        r.puntero(Point2D::new(11, 10), 1000 + REPOSO_AVISO_NS);
        assert!(!r.quieto_sobre(caja, 1000 + REPOSO_AVISO_NS + 1));
        r.puntero(Point2D::new(11, 10), 5 * REPOSO_AVISO_NS);
        assert!(r.quieto_sobre(caja, 3 * REPOSO_AVISO_NS));
        assert!(!r.quieto_sobre(Rect::new(50, 50, 10, 10), 9 * REPOSO_AVISO_NS));
    }

    #[test]
    fn aviso_y_progreso_dentro() {
        let (w, h) = (300u32, 200u32);
        let mut px = std::vec![0x123456u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let p = Paleta::oscura();
        let limite = Rect::new(10, 10, 200, 150);
        dibujar_aviso(&s, &p, Point2D::new(190, 150), &"palabra ".repeat(30), limite, &Fuente::NORMAL);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                assert!(limite.contains(Point2D::new(x, y)) || px[(y as u32 * w + x as u32) as usize] == 0x123456);
            }
        }
        let barra = Rect::new(20, 180, 200, 8);
        dibujar_progreso(&s, &p, barra, 1, 2);
        assert_eq!(px[(184 * w + 60) as usize], s.pack(p.acento));
        assert_ne!(px[(184 * w + 200) as usize], s.pack(p.acento));
    }
}
