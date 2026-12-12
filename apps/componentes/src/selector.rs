//! Selector de una opción entre varias (◀ opción ▶): clic en las flechas o
//! flechas del teclado con el foco.

use crate::teclado::codigo;
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use motor::Rect;
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub struct Selector {
    pub opciones: &'static [&'static str],
    pub indice: usize,
    pub foco: bool,
    /// Cantidad de opciones cuando los textos los da quien dibuja (`opciones` vacío).
    pub cantidad: usize,
}

impl Selector {
    pub const fn nuevo(opciones: &'static [&'static str], indice: usize) -> Self {
        Self { opciones, indice, foco: false, cantidad: 0 }
    }

    /// Selector cuyas opciones (p. ej. capas o herramientas) cambian: el texto
    /// se pasa al dibujar con `dibujar_con`.
    pub const fn dinamico(cantidad: usize, indice: usize) -> Self {
        Self { opciones: &[], indice, foco: false, cantidad }
    }

    fn total(&self) -> usize {
        if self.opciones.is_empty() { self.cantidad } else { self.opciones.len() }
    }

    pub fn texto(&self) -> &'static str {
        self.opciones.get(self.indice).copied().unwrap_or("")
    }

    fn mover(&mut self, d: isize) {
        let n = self.total() as isize;
        if n > 0 {
            self.indice = (self.indice as isize + d).rem_euclid(n) as usize;
        }
    }

    /// Devuelve `true` si cambió la opción.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        match *ev {
            Evento::MouseClick(p) if area.contains(p) => {
                self.foco = true;
                let antes = self.indice;
                self.mover(if p.x < area.centro().x { -1 } else { 1 });
                antes != self.indice
            }
            Evento::TeclaPresionada(k) if self.foco => match k {
                codigo::IZQUIERDA => {
                    self.mover(-1);
                    true
                }
                codigo::DERECHA | codigo::ESPACIO => {
                    self.mover(1);
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, r: Rect) {
        self.dibujar_con(s, p, r, self.texto());
    }

    /// Dibuja con el texto que da quien llama (selectores dinámicos).
    pub fn dibujar_con(&self, s: &Surface, p: &Paleta, r: Rect, t: &str) {
        s.fill_rounded_rect(r, 6, mezclar(p.texto, p.vista, 8));
        if self.foco {
            s.stroke_rounded_rect(r, 6, 2, mezclar(p.acento, p.vista, 200));
        } else {
            s.stroke_rounded_rect(r, 6, 1, p.borde());
        }
        let cy = r.centro().y;
        Icono::Atras.dibujar_centrado(s, r.x + 14, cy, 14, p.texto_tenue);
        Icono::Adelante.dibujar_centrado(s, r.right() as i32 - 14, cy, 14, p.texto_tenue);
        let w = ancho_texto_con(t, &Fuente::NORMAL) as i32;
        dibujar_texto_con(s, r.centro().x - w / 2, cy - Fuente::NORMAL.alto as i32 / 2, t, &Fuente::NORMAL, p.texto);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor::Point2D;

    #[test]
    fn clic_y_teclas() {
        const OP: &[&str] = &["Plana", "Esférica", "Cónica"];
        let r = Rect::new(0, 0, 200, 30);
        let mut s = Selector::nuevo(OP, 0);
        assert!(s.procesar(&Evento::MouseClick(Point2D::new(190, 10)), r));
        assert_eq!(s.texto(), "Esférica");
        s.procesar(&Evento::MouseClick(Point2D::new(5, 10)), r);
        s.procesar(&Evento::MouseClick(Point2D::new(5, 10)), r);
        assert_eq!(s.texto(), "Cónica", "da la vuelta");
        assert!(s.procesar(&Evento::TeclaPresionada(codigo::DERECHA), r));
        assert_eq!(s.indice, 0);
        s.foco = false;
        assert!(!s.procesar(&Evento::TeclaPresionada(codigo::DERECHA), r));
    }
}
