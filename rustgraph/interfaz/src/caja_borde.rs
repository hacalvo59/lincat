//! La caja del borde: opciones que no ocupan lugar. Al acercar el ratón al borde derecho de un
//! panel aparece una caja como la de los menús (misma sombra, fondo y borde); se recorre con el
//! resaltado y un clic elige. Al salir de la caja (y del borde), se esconde sola.
//!
//! Mientras está escondida queda solo una marca chica en el borde, para saber que está ahí.
//! Las opciones las da quien llama en cada evento y en cada cuadro (pueden cambiar: un texto
//! con el modelo elegido, una opción que se apaga…). Se dibuja al final del cuadro, encima de
//! todo: puede salirse del panel hacia arriba si no entra.

use crate::menu::{pintar_caja, ALTO_OPCION, MARGEN_OPCION};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;
use rustgraph_teclado::codigo;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// El ancho de la franja del borde que la hace aparecer.
pub const FRANJA: i32 = 24;

/// Una opción de la caja.
#[derive(Copy, Clone, Debug)]
pub struct OpcionCaja<'a> {
    pub texto: &'a str,
    /// El atajo, a la derecha y apagado ("" si no hay).
    pub atajo: &'a str,
    pub habilitada: bool,
}

impl<'a> OpcionCaja<'a> {
    pub const fn nueva(texto: &'a str, atajo: &'a str, habilitada: bool) -> Self {
        OpcionCaja { texto, atajo, habilitada }
    }
}

#[derive(Debug)]
pub struct CajaBorde {
    visible: bool,
    marcada: Option<usize>,
    /// El panel del último cuadro (para dibujarla al final, encima de todo).
    area: Rect,
}

impl Default for CajaBorde {
    fn default() -> Self {
        Self::nueva()
    }
}

impl CajaBorde {
    pub const fn nueva() -> Self {
        CajaBorde { visible: false, marcada: None, area: Rect::new(0, 0, 0, 0) }
    }

    pub const fn visible(&self) -> bool {
        self.visible
    }

    pub fn esconder(&mut self) {
        self.visible = false;
        self.marcada = None;
    }

    /// La franja del borde derecho de `area` que la hace aparecer.
    pub fn franja(area: Rect) -> Rect {
        Rect::new(area.right() as i32 - FRANJA, area.y, FRANJA as u32, area.h)
    }

    /// Dónde va la caja: pegada al borde derecho de `area`, con su pie abajo (si es más alta
    /// que el panel, sube por encima).
    pub fn rect(area: Rect, opciones: &[OpcionCaja]) -> Rect {
        let ancho = opciones
            .iter()
            .map(|o| ancho_texto_con(o.texto, &Fuente::NORMAL) as i32 + if o.atajo.is_empty() { 0 } else { ancho_texto_con(o.atajo, &Fuente::PEQUENA) as i32 + 24 })
            .max()
            .unwrap_or(0)
            + 2 * MARGEN_OPCION
            + 12;
        let alto = opciones.len() as i32 * ALTO_OPCION + 12;
        let x = area.right() as i32 - 8 - ancho;
        let y = (area.bottom() as i32 - 8 - alto).min(area.y + 8);
        Rect::new(x, y, ancho as u32, alto as u32)
    }

    fn rect_opcion(caja: Rect, i: usize) -> Rect {
        Rect::new(caja.x + 6, caja.y + 6 + i as i32 * ALTO_OPCION, caja.w.saturating_sub(12), ALTO_OPCION as u32)
    }

    fn opcion_en(caja: Rect, opciones: &[OpcionCaja], p: Point2D) -> Option<usize> {
        (0..opciones.len()).find(|&i| Self::rect_opcion(caja, i).contains(p))
    }

    /// Un evento. Devuelve `(usado, elegida)`: `usado` si era para la caja (que no lo vea nadie
    /// más) y la opción elegida con un clic.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, opciones: &[OpcionCaja]) -> (bool, Option<usize>) {
        self.area = area;
        let caja = Self::rect(area, opciones);
        match *ev {
            Evento::MouseMove(p) => {
                if self.visible {
                    if caja.contains(p) {
                        self.marcada = Self::opcion_en(caja, opciones, p);
                        return (true, None);
                    }
                    if !Self::franja(area).contains(p) {
                        self.esconder();
                    }
                    (false, None)
                } else {
                    if Self::franja(area).contains(p) {
                        self.visible = true;
                        self.marcada = None;
                    }
                    (false, None)
                }
            }
            Evento::MouseClick(p) if self.visible => {
                if !caja.contains(p) {
                    self.esconder();
                    return (false, None);
                }
                let elegida = Self::opcion_en(caja, opciones, p).filter(|&i| opciones[i].habilitada);
                if elegida.is_some() {
                    self.esconder();
                }
                (true, elegida)
            }
            Evento::MouseSuelto(p) if self.visible && caja.contains(p) => (true, None),
            Evento::TeclaPresionada(codigo::ESC) if self.visible => {
                self.esconder();
                (true, None)
            }
            _ => (false, None),
        }
    }

    /// La marca del borde (mientras está escondida): dibujarla con el panel.
    pub fn dibujar_marca(&self, s: &Surface, p: &Paleta, area: Rect) {
        if self.visible || area.h < 40 {
            return;
        }
        let alto = 36.min(area.h as i32 - 16);
        let r = Rect::new(area.right() as i32 - 7, area.y + (area.h as i32 - alto) / 2, 3, alto as u32);
        s.fill_rounded_rect(r, 1, mezclar(p.texto, p.vista, 40));
    }

    /// La caja abierta: al final del cuadro, encima de todo.
    pub fn dibujar(&self, s: &Surface, p: &Paleta, opciones: &[OpcionCaja]) {
        if !self.visible || opciones.is_empty() {
            return;
        }
        let caja = Self::rect(self.area, opciones);
        pintar_caja(s, p, caja);
        for (i, o) in opciones.iter().enumerate() {
            let r = Self::rect_opcion(caja, i);
            let color = if o.habilitada { p.texto } else { p.texto_tenue };
            dibujar_texto_con(s, r.x + MARGEN_OPCION - 4, r.y + (ALTO_OPCION - Fuente::NORMAL.alto as i32) / 2, o.texto, &Fuente::NORMAL, color);
            if !o.atajo.is_empty() {
                let w = ancho_texto_con(o.atajo, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, r.right() as i32 - MARGEN_OPCION - w, r.y + (ALTO_OPCION - Fuente::PEQUENA.alto as i32) / 2, o.atajo, &Fuente::PEQUENA, p.texto_tenue);
            }
            if self.marcada == Some(i) && o.habilitada {
                p.resaltar(s, r, 6);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPCIONES: [OpcionCaja; 3] = [OpcionCaja::nueva("Explicar", "", true), OpcionCaja::nueva("Revisar", "", false), OpcionCaja::nueva("Nueva", "Ctrl+N", true)];

    #[test]
    fn aparece_en_el_borde_se_recorre_y_se_esconde_al_salir() {
        let area = Rect::new(0, 500, 1000, 200);
        let mut c = CajaBorde::nueva();
        // Lejos del borde: nada.
        assert_eq!(c.procesar(&Evento::MouseMove(Point2D::new(500, 600)), area, &OPCIONES), (false, None));
        assert!(!c.visible());
        // En el borde derecho aparece.
        c.procesar(&Evento::MouseMove(Point2D::new(990, 600)), area, &OPCIONES);
        assert!(c.visible());
        let caja = CajaBorde::rect(area, &OPCIONES);
        assert!(caja.right() as i32 <= area.right() as i32 && caja.bottom() as i32 <= area.bottom() as i32);
        // Recorrerla marca la opción bajo el ratón.
        let r0 = CajaBorde::rect_opcion(caja, 0);
        let centro = |r: Rect| Point2D::new(r.x + r.w as i32 / 2, r.y + r.h as i32 / 2);
        assert_eq!(c.procesar(&Evento::MouseMove(centro(r0)), area, &OPCIONES), (true, None));
        assert_eq!(c.marcada, Some(0));
        // La apagada no se elige; la otra sí, y se esconde.
        let r1 = CajaBorde::rect_opcion(caja, 1);
        assert_eq!(c.procesar(&Evento::MouseClick(centro(r1)), area, &OPCIONES), (true, None));
        assert!(c.visible());
        let r2 = CajaBorde::rect_opcion(caja, 2);
        assert_eq!(c.procesar(&Evento::MouseClick(centro(r2)), area, &OPCIONES), (true, Some(2)));
        assert!(!c.visible());
        // Al salir de la caja (y del borde) se esconde sola.
        c.procesar(&Evento::MouseMove(Point2D::new(995, 690)), area, &OPCIONES);
        assert!(c.visible());
        c.procesar(&Evento::MouseMove(Point2D::new(300, 600)), area, &OPCIONES);
        assert!(!c.visible());
    }

    #[test]
    fn si_no_entra_en_el_panel_sube() {
        let area = Rect::new(0, 600, 800, 60);
        let caja = CajaBorde::rect(area, &OPCIONES);
        assert_eq!(caja.bottom() as i32, area.bottom() as i32 - 8);
        assert!(caja.y < area.y);
    }
}
