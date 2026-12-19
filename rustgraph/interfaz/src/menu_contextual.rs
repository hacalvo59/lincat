//! **El menú del botón derecho:** una lista de órdenes que aparece donde se hizo el clic (sin
//! salirse de la pantalla). Se elige con un clic o con las flechas y Enter; un clic afuera o
//! Escape lo cierra. Cada orden puede mostrar su atajo y estar apagada. Los ítems son los mismos
//! de la barra de menús ([`ItemMenu`]).

use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub use crate::menu::ItemMenu;

const ALTO_ITEM: i32 = 26;
const RELLENO: i32 = 12;
/// Cuántas órdenes puede tener un menú.
pub const MAX_ITEMS: usize = 64;

pub struct MenuContextual {
    items: &'static [ItemMenu],
    abierto: bool,
    punto: Point2D,
    /// Las órdenes apagadas (por su lugar en la lista).
    apagadas: u64,
    marcado: Option<usize>,
    pub teclado: Teclado,
    pub fuente: Fuente,
}

impl Default for MenuContextual {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl MenuContextual {
    pub const fn nuevo() -> Self {
        Self { items: &[], abierto: false, punto: Point2D::new(0, 0), apagadas: 0, marcado: None, teclado: Teclado::nuevo(rustgraph_teclado::Distribucion::Us), fuente: Fuente::NORMAL }
    }

    /// Abre el menú con `items` en el punto `p`. Con más de [`MAX_ITEMS`] no se abre y devuelve
    /// `false` (no se corta callado).
    #[must_use = "devuelve false si hay más ítems que MAX_ITEMS y no se abrió"]
    pub fn abrir(&mut self, items: &'static [ItemMenu], p: Point2D) -> bool {
        if items.len() > MAX_ITEMS {
            return false;
        }
        self.items = items;
        self.punto = p;
        self.abierto = true;
        self.apagadas = 0;
        self.marcado = None;        true
    }

    pub fn cerrar(&mut self) {
        self.abierto = false;
    }

    pub const fn abierto(&self) -> bool {
        self.abierto
    }

    /// Apaga (o prende) la orden `orden`.
    pub fn apagar(&mut self, orden: u16, si: bool) {
        for (i, it) in self.items.iter().enumerate() {
            if it.id == orden {
                if si {
                    self.apagadas |= 1 << i;
                } else {
                    self.apagadas &= !(1 << i);
                }
            }
        }
    }

    fn prendida(&self, i: usize) -> bool {
        self.apagadas & (1 << i) == 0
    }

    fn rayas_hasta(&self, i: usize) -> i32 {
        self.items[..=i.min(self.items.len().saturating_sub(1))].iter().filter(|x| x.separador).count() as i32
    }

    /// El recuadro del menú, sin salirse de `pantalla`.
    fn caja(&self, pantalla: Rect) -> Rect {
        let ancho_texto = self.items.iter().map(|x| ancho_texto_con(x.texto, &self.fuente) as i32).max().unwrap_or(0);
        let ancho_atajo = self.items.iter().map(|x| ancho_texto_con(x.atajo, &self.fuente) as i32).max().unwrap_or(0);
        let w = ancho_texto + ancho_atajo + 3 * RELLENO + 16;
        let h = self.items.len() as i32 * ALTO_ITEM + self.rayas_hasta(self.items.len()) * 9 + 8;
        let x = self.punto.x.min(pantalla.x + pantalla.w as i32 - w).max(pantalla.x);
        let y = if self.punto.y + h > pantalla.y + pantalla.h as i32 { (self.punto.y - h).max(pantalla.y) } else { self.punto.y };
        Rect::new(x, y, w as u32, h as u32)
    }

    fn rect_item(&self, caja: Rect, i: usize) -> Rect {
        let y = caja.y + 4 + i as i32 * ALTO_ITEM + self.rayas_hasta(i) * 9;
        Rect::new(caja.x + 4, y, caja.w - 8, ALTO_ITEM as u32)
    }

    fn item_en(&self, p: Point2D, caja: Rect) -> Option<usize> {
        (0..self.items.len()).find(|&i| self.rect_item(caja, i).contains(p))
    }

    /// Un evento con el menú abierto: `(redibujar, orden elegida)`.
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect) -> (bool, Option<u16>) {
        if !self.abierto {
            return (false, None);
        }
        let caja = self.caja(pantalla);
        match *ev {
            Evento::MouseMove(p) => {
                let antes = self.marcado;
                self.marcado = self.item_en(p, caja).filter(|&i| self.prendida(i));
                (antes != self.marcado, None)
            }
            Evento::MouseClick(p) | Evento::MouseAuxClick(p) => {
                if !caja.contains(p) {
                    self.abierto = false;
                    return (true, None);
                }
                match self.item_en(p, caja) {
                    Some(i) if self.prendida(i) => {
                        self.abierto = false;
                        (true, Some(self.items[i].id))
                    }
                    _ => (false, None),
                }
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                let n = self.items.len();
                let paso = |m: &Self, desde: usize, sube: bool| -> Option<usize> {
                    (1..=n).map(|d| if sube { (desde + n * 2 - d) % n } else { (desde + d) % n }).find(|&i| m.prendida(i))
                };
                match k {
                    codigo::ESC => {
                        self.abierto = false;
                        (true, None)
                    }
                    codigo::ABAJO => {
                        self.marcado = paso(self, self.marcado.unwrap_or(n - 1), false);
                        (true, None)
                    }
                    codigo::ARRIBA => {
                        self.marcado = paso(self, self.marcado.unwrap_or(0), true);
                        (true, None)
                    }
                    codigo::ENTER | codigo::KP_ENTER => match self.marcado {
                        Some(i) => {
                            self.abierto = false;
                            (true, Some(self.items[i].id))
                        }
                        None => (false, None),
                    },
                    _ => (false, None),
                }
            }
            _ => (false, None),
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, pantalla: Rect) {
        if !self.abierto {
            return;
        }
        let caja = self.caja(pantalla);
        s.fill_rounded_rect(Rect::new(caja.x + 2, caja.y + 3, caja.w, caja.h), 6, mezclar(rustgraph_render::Rgb::new(0, 0, 0), p.fondo, 90));
        s.fill_rounded_rect(caja, 6, p.fondo);
        s.stroke_rounded_rect(caja, 6, 1, p.borde());
        let dy = (ALTO_ITEM - self.fuente.alto as i32) / 2;
        for (i, it) in self.items.iter().enumerate() {
            let r = self.rect_item(caja, i);
            if it.separador {
                s.fill_rect(Rect::new(caja.x + 8, r.y - 5, caja.w - 16, 1), p.borde());
            }
            let color = if self.prendida(i) { p.texto } else { p.texto_tenue };
            dibujar_texto_con(s, r.x + RELLENO, r.y + dy, it.texto, &self.fuente, color);
            let wa = ancho_texto_con(it.atajo, &self.fuente) as i32;
            dibujar_texto_con(s, r.x + r.w as i32 - RELLENO - wa, r.y + dy, it.atajo, &self.fuente, p.texto_tenue);
            // El resaltado encima del texto (matriz «Resaltado», z 3): se ve a través.
            if self.marcado == Some(i) {
                p.resaltar(s, r, 4);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &[ItemMenu] = &[
        ItemMenu::nuevo("Cortar", "Ctrl+X", 1),
        ItemMenu::nuevo("Copiar", "Ctrl+C", 2),
        ItemMenu::nuevo("Pegar", "Ctrl+V", 3),
        ItemMenu::nuevo("Seleccionar todo", "Ctrl+A", 4).con_separador(),
    ];
    const PANTALLA: Rect = Rect::new(0, 0, 800, 600);

    #[test]
    fn elegir_con_raton_y_teclado() {
        let mut m = MenuContextual::nuevo();
        assert!(m.abrir(ITEMS, Point2D::new(100, 100)));
        let caja = m.caja(PANTALLA);
        let r = m.rect_item(caja, 1);
        assert_eq!(m.procesar(&Evento::MouseClick(Point2D::new(r.x + 5, r.y + 5)), PANTALLA).1, Some(2));
        assert!(!m.abierto());
        // Con «Copiar» apagada, las flechas la saltan.
        assert!(m.abrir(ITEMS, Point2D::new(100, 100)));
        m.apagar(2, true);
        m.procesar(&Evento::TeclaPresionada(codigo::ABAJO), PANTALLA);
        m.procesar(&Evento::TeclaPresionada(codigo::ABAJO), PANTALLA);
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA).1, Some(3));
        // Un clic en una apagada no hace nada; afuera, cierra.
        assert!(m.abrir(ITEMS, Point2D::new(100, 100)));
        m.apagar(2, true);
        let r = m.rect_item(m.caja(PANTALLA), 1);
        assert_eq!(m.procesar(&Evento::MouseClick(Point2D::new(r.x + 5, r.y + 5)), PANTALLA).1, None);
        assert!(m.abierto());
        m.procesar(&Evento::MouseClick(Point2D::new(700, 500)), PANTALLA);
        assert!(!m.abierto());
    }

    #[test]
    fn no_se_sale_de_la_pantalla() {
        let mut m = MenuContextual::nuevo();
        assert!(m.abrir(ITEMS, Point2D::new(790, 590)));
        let c = m.caja(PANTALLA);
        assert!(c.x + c.w as i32 <= 800 && c.y + c.h as i32 <= 600 && c.x >= 0 && c.y >= 0);
    }

    #[test]
    fn con_demasiados_items_no_se_abre() {
        static MUCHOS: [ItemMenu; MAX_ITEMS + 1] = [ItemMenu::nuevo("x", "", 1); MAX_ITEMS + 1];
        let mut m = MenuContextual::nuevo();
        assert!(!m.abrir(&MUCHOS, Point2D::new(0, 0)));
        assert!(!m.abierto);
        assert!(m.abrir(&MUCHOS[..MAX_ITEMS], Point2D::new(0, 0)));
    }
}
