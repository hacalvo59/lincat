//! **La lista:** filas de texto para elegir una (con el ratón o las flechas), abrirla (doble clic
//! o Enter) y desplazarse con la rueda. Los textos los tiene la app: la lista guarda solo qué
//! está elegido y desde dónde se ve, y pide cada texto al dibujar.

use crate::doble_clic;
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{dibujar_texto_con, Fuente};

pub const ALTO_FILA_LISTA: i32 = 24;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionLista {
    Elegir(usize),
    Abrir(usize),
    Menu { fila: Option<usize>, punto: Point2D },
}

pub struct Lista {
    elegida: Option<usize>,
    desde: usize,
    pub foco: bool,
    pub teclado: Teclado,
    pub fuente: Fuente,
    raton: Point2D,
    ultimo_clic: (usize, u64),
    ahora: u64,
}

impl Default for Lista {
    fn default() -> Self {
        Self::nueva()
    }
}

impl Lista {
    pub const fn nueva() -> Self {
        Self {
            elegida: None,
            desde: 0,
            foco: false,
            teclado: Teclado::nuevo(rustgraph_teclado::Distribucion::Us),
            fuente: Fuente::NORMAL,
            raton: Point2D::new(i32::MIN, i32::MIN),
            ultimo_clic: (usize::MAX, 0),
            ahora: 0,
        }
    }

    pub const fn elegida(&self) -> Option<usize> {
        self.elegida
    }

    pub fn elegir(&mut self, i: Option<usize>) {
        self.elegida = i;
    }

    fn visibles(area: Rect) -> usize {
        (area.h as i32 / ALTO_FILA_LISTA).max(1) as usize
    }

    fn traer(&mut self, area: Rect) {
        if let Some(e) = self.elegida {
            let v = Self::visibles(area);
            if e < self.desde {
                self.desde = e;
            } else if e >= self.desde + v {
                self.desde = e + 1 - v;
            }
        }
    }

    fn fila_en(&self, p: Point2D, area: Rect, n: usize) -> Option<usize> {
        if !area.contains(p) {
            return None;
        }
        let f = self.desde + ((p.y - area.y) / ALTO_FILA_LISTA) as usize;
        (f < n).then_some(f)
    }

    /// Un evento sobre `area`, con `n` filas: `(redibujar, lo que pidió)`.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, n: usize) -> (bool, Option<AccionLista>) {
        if let Some(e) = self.elegida {
            if e >= n {
                self.elegida = n.checked_sub(1);
            }
        }
        match *ev {
            Evento::MouseClick(p) => {
                let antes = self.foco;
                self.foco = area.contains(p);
                let Some(f) = self.fila_en(p, area, n) else { return (self.foco != antes, None) };
                self.elegida = Some(f);
                let (u, t) = self.ultimo_clic;
                self.ultimo_clic = (f, self.ahora);
                if doble_clic(u == f, t, self.ahora) {
                    self.ultimo_clic = (usize::MAX, 0);
                    return (true, Some(AccionLista::Abrir(f)));
                }
                (true, Some(AccionLista::Elegir(f)))
            }
            Evento::MouseAuxClick(p) if area.contains(p) => {
                let fila = self.fila_en(p, area, n);
                if fila.is_some() {
                    self.elegida = fila;
                }
                (true, Some(AccionLista::Menu { fila, punto: p }))
            }
            Evento::MouseMove(p) => {
                let antes = self.raton;
                self.raton = p;
                (area.contains(p) || area.contains(antes), None)
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                let max = n.saturating_sub(Self::visibles(area));
                self.desde = (self.desde as i64 - 3 * d as i64).clamp(0, max as i64) as usize;
                (true, None)
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) || !self.foco || n == 0 {
                    return (false, None);
                }
                let v = Self::visibles(area);
                let nueva = match (k, self.elegida) {
                    (codigo::ENTER | codigo::KP_ENTER, Some(e)) => return (true, Some(AccionLista::Abrir(e))),
                    (codigo::ABAJO, None) | (codigo::INICIO, _) => 0,
                    (codigo::FIN, _) => n - 1,
                    (codigo::ABAJO, Some(e)) => (e + 1).min(n - 1),
                    (codigo::ARRIBA, Some(e)) => e.saturating_sub(1),
                    (codigo::AV_PAG, e) => (e.unwrap_or(0) + v).min(n - 1),
                    (codigo::RE_PAG, e) => e.unwrap_or(0).saturating_sub(v),
                    _ => return (false, None),
                };
                self.elegida = Some(nueva);
                self.traer(area);
                (true, Some(AccionLista::Elegir(nueva)))
            }
            _ => (false, None),
        }
    }

    /// Dibuja las `n` filas; `texto(i)` da el texto de cada una.
    pub fn dibujar<'t>(&mut self, s: &Surface, p: &Paleta, area: Rect, momento_ns: u64, n: usize, texto: impl Fn(usize) -> &'t str) {
        self.ahora = momento_ns;
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.vista);
        let v = Self::visibles(area);
        self.desde = self.desde.min(n.saturating_sub(v));
        let dy = (ALTO_FILA_LISTA - self.fuente.alto as i32) / 2;
        for i in self.desde..(self.desde + v).min(n) {
            let y = area.y + (i - self.desde) as i32 * ALTO_FILA_LISTA;
            let r = Rect::new(area.x, y, area.w, ALTO_FILA_LISTA as u32);
            if self.elegida == Some(i) {
                s.fill_rect(r, if self.foco { p.seleccion() } else { mezclar(p.texto, p.vista, 30) });
            }
            dibujar_texto_con(s, area.x + 8, y + dy, texto(i), &self.fuente, p.texto);
            // Bajo el puntero: el resaltado encima del texto (matriz «Resaltado», z 3).
            if self.elegida != Some(i) && r.contains(self.raton) {
                p.resaltar(s, r, 0);
            }
        }
        if n > v {
            let alto = ((area.h as u64 * v as u64 / n as u64) as u32).max(16).min(area.h);
            let y = area.y + ((area.h - alto) as u64 * self.desde as u64 / (n - v) as u64) as i32;
            s.fill_rect(Rect::new(area.x + area.w as i32 - 6, y, 4, alto), mezclar(p.texto, p.vista, 70));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DOBLE_CLIC_NS;

    #[test]
    fn elegir_abrir_y_desplazar() {
        let mut l = Lista::nueva();
        let area = Rect::new(0, 0, 200, 5 * ALTO_FILA_LISTA as u32);
        let p = Point2D::new(10, ALTO_FILA_LISTA + 3);
        assert_eq!(l.procesar(&Evento::MouseClick(p), area, 20).1, Some(AccionLista::Elegir(1)));
        l.ahora = DOBLE_CLIC_NS / 2;
        assert_eq!(l.procesar(&Evento::MouseClick(p), area, 20).1, Some(AccionLista::Abrir(1)));
        // Fin va a la última y la trae a la vista.
        assert_eq!(l.procesar(&Evento::TeclaPresionada(codigo::FIN), area, 20).1, Some(AccionLista::Elegir(19)));
        assert_eq!(l.desde, 15);
        assert_eq!(l.procesar(&Evento::TeclaPresionada(codigo::RE_PAG), area, 20).1, Some(AccionLista::Elegir(14)));
        assert_eq!(l.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, 20).1, Some(AccionLista::Abrir(14)));
        // La rueda.
        l.procesar(&Evento::MouseMove(Point2D::new(10, 10)), area, 20);
        l.procesar(&Evento::Rueda(1), area, 20);
        assert_eq!(l.desde, 11);
        // Si la lista se achica, lo elegido no queda afuera.
        l.procesar(&Evento::Nulo, area, 3);
        assert_eq!(l.elegida(), Some(2));
    }
}
