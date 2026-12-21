//! El reparto del trabajo: el explorador a la izquierda, el editor y, debajo, la terminal. Las
//! rayas que los separan son del catálogo (dos divisores): se arrastran para darle más lugar a
//! uno o a otro; ningún panel queda con menos de [`MINIMO`] píxeles.
//!
//! ```text
//!  ┌───────────┬┬──────────────────────────┐
//!  │ explorador││ editor                   │
//!  │           │├──────────────────────────┤  ← la raya acostada
//!  │           ││ terminal                 │
//!  └───────────┴┴──────────────────────────┘
//!              ↑ la raya de pie
//! ```
//!
//! Una tabla de dos filas (`divisor`): la de pie reparte el área entre el explorador y lo de la
//! derecha; la acostada, lo de la derecha entre el editor y la terminal. Si el explorador o la
//! terminal no se ven, su raya tampoco. Al volver a verse, arrancan con la parte de siempre
//! (el 22 % del ancho, el 30 % del alto).

use bus::Evento;
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::{dibujar_widgets_con, SinRenglones};
use rustgraph_logica::divisor::GROSOR;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, TensorWidget};
use rustgraph_render::Surface;

/// Los paneles.
pub const EXPLORADOR: u16 = 1;
pub const EDITOR: u16 = 2;
pub const TERMINAL: u16 = 3;

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 2;

/// Lo menos que mide cada panel.
pub const MINIMO: i64 = 40;
/// Lo que se lleva el explorador del ancho, y el editor del alto, al aparecer (en milésimas).
const PARTE_EXPLORADOR: i64 = 220;
const PARTE_EDITOR: i64 = 700;

const LATERAL: u8 = 0;
const ABAJO: u8 = 1;

static FUNCIONES: [&str; 1] = ["repartir"];
static CONDICIONES: [&str; 2] = ["lateral", "abajo"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(1000), q(600)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::DIVISOR, "", CERO, "repartir"));
    declarar(r.rango(q(MINIMO), q(1 << 20)));
    declarar(r.ver("lateral"));
    declarar(r.agregar(widget::DIVISOR, "", CERO, "repartir"));
    declarar(r.variante(variante::HORIZONTAL));
    declarar(r.rango(q(MINIMO), q(1 << 20)));
    declarar(r.ver("abajo"));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// Las dos zonas de `area` con la raya entre ellas, como las reparte el divisor: la primera
/// mide `valor`, sin dejar ninguna con menos de [`MINIMO`].
fn partir(area: Rect, acostado: bool, valor: i64) -> (Rect, Rect) {
    let total = if acostado { area.h } else { area.w } as i64;
    let max = (total - MINIMO - GROSOR).max(0);
    let v = valor.clamp(MINIMO.min(max), max);
    let (a, g) = (v as u32, GROSOR as u32);
    if acostado {
        (Rect::new(area.x, area.y, area.w, a), Rect::new(area.x, area.y + (a + g) as i32, area.w, area.h.saturating_sub(a + g)))
    } else {
        (Rect::new(area.x, area.y, a, area.h), Rect::new(area.x + (a + g) as i32, area.y, area.w.saturating_sub(a + g), area.h))
    }
}

pub struct Reparto<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    explorador: bool,
    terminal: bool,
    /// Al aparecer, la raya toma su parte de siempre con la próxima área.
    nuevo_lateral: bool,
    nuevo_abajo: bool,
}

impl<'a> Reparto<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]), con el explorador y la terminal
    /// a la vista. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &[], paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el reparto del IDE no se pudo cargar: {t}")
            }
        };
        Self { d, explorador: true, terminal: true, nuevo_lateral: true, nuevo_abajo: true }
    }

    /// ¿Se ve el panel `id`?
    pub fn tiene(&self, id: u16) -> bool {
        match id {
            EXPLORADOR => self.explorador,
            TERMINAL => self.terminal,
            _ => id == EDITOR,
        }
    }

    /// Muestra o esconde el explorador o la terminal (el editor siempre está).
    pub fn mostrar(&mut self, id: u16, si: bool) {
        match id {
            EXPLORADOR => {
                self.nuevo_lateral |= si && !self.explorador;
                self.explorador = si;
            }
            TERMINAL => {
                self.nuevo_abajo |= si && !self.terminal;
                self.terminal = si;
            }
            _ => {}
        }
    }

    fn bits(&self) -> u128 {
        self.explorador as u128 | (self.terminal as u128) << 1
    }

    /// Lo que mide la primera zona de la raya `e` en `zona` (la parte de siempre si recién
    /// aparece y todavía no se ubicó).
    fn valor(&self, e: u8, zona: Rect) -> i64 {
        match e {
            LATERAL if self.nuevo_lateral => zona.w as i64 * PARTE_EXPLORADOR / 1000,
            ABAJO if self.nuevo_abajo => zona.h as i64 * PARTE_EDITOR / 1000,
            _ => self.d.valor(e).map_or(0, |v| v.piso() as i64),
        }
    }

    /// Las rayas en `area` (y, si recién aparecen, con su parte de siempre).
    fn ubicar(&mut self, area: Rect) {
        if self.explorador {
            if self.nuevo_lateral {
                let _ = self.d.poner_valor(LATERAL, q(self.valor(LATERAL, area)));
                self.nuevo_lateral = false;
            }
            let _ = self.d.poner_lugar(LATERAL, lugar(area));
        }
        let derecha = self.derecha(area);
        if self.terminal {
            if self.nuevo_abajo {
                let _ = self.d.poner_valor(ABAJO, q(self.valor(ABAJO, derecha)));
                self.nuevo_abajo = false;
            }
            let _ = self.d.poner_lugar(ABAJO, lugar(derecha));
        }
    }

    /// Lo de la derecha del explorador (todo, si no se ve).
    fn derecha(&self, area: Rect) -> Rect {
        if self.explorador { partir(area, false, self.valor(LATERAL, area)).1 } else { area }
    }

    /// El lugar del panel `id` en `area`, si se ve.
    pub fn rect_de(&self, id: u16, area: Rect) -> Option<Rect> {
        let derecha = self.derecha(area);
        let (editor, terminal) = if self.terminal { partir(derecha, true, self.valor(ABAJO, derecha)) } else { (derecha, Rect::new(0, 0, 0, 0)) };
        match id {
            EXPLORADOR if self.explorador => Some(partir(area, false, self.valor(LATERAL, area)).0),
            EDITOR => Some(editor),
            TERMINAL if self.terminal => Some(terminal),
            _ => None,
        }
    }

    /// Cada panel que se ve, con su lugar.
    pub fn paneles(&self, area: Rect, mut f: impl FnMut(u16, Rect)) {
        for id in [EXPLORADOR, EDITOR, TERMINAL] {
            if let Some(r) = self.rect_de(id, area) {
                f(id, r);
            }
        }
    }

    /// Atiende el ratón. `true` si el suceso fue de una raya (agarrarla, moverla, soltarla).
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return false,
        };
        self.ubicar(area);
        let antes = self.arrastrando();
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), self.bits());
        antes || self.arrastrando() || !s.funciones().is_empty()
    }

    /// ¿Se está arrastrando una raya? (Entonces el ratón es de ella.)
    pub fn arrastrando(&self) -> bool {
        [LATERAL, ABAJO].iter().any(|&e| self.d.tensor(e).is_some_and(rustgraph_logica::divisor::arrastrando))
    }

    /// Las rayas que se ven (los paneles los dibuja cada uno).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.ubicar(area);
        self.d.vuelta(&Entrada::en(-1, -1, rustgraph_logica::Suceso::Nada), self.bits());
        dibujar_widgets_con(s, p, &self.d, &[], &SinRenglones);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use motor::Point2D;

    fn reparto() -> Reparto<'static> {
        Reparto::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    /// Arranca con las partes de siempre; las rayas se arrastran y no dejan ningún panel con
    /// menos del mínimo; un clic fuera de ellas no es suyo.
    #[test]
    fn las_rayas_reparten_y_se_arrastran() {
        let mut r = reparto();
        let area = Rect::new(0, 40, 1000, 600);
        assert!(!r.procesar(&Evento::MouseMove(Point2D::new(500, 300)), area));
        let ex = r.rect_de(EXPLORADOR, area).unwrap();
        let ed = r.rect_de(EDITOR, area).unwrap();
        let te = r.rect_de(TERMINAL, area).unwrap();
        assert_eq!((ex.x, ex.w, ed.x), (0, 220, 226));
        assert_eq!((ed.y, ed.h as i64, te.y), (40, 700 * 600 / 1000, 40 + 420 + 6));
        assert_eq!((ed.w, te.w, te.bottom()), (774, 774, 640));
        // La raya de pie: agarrar, mover 80, soltar.
        let raya = Point2D::new(223, 200);
        assert!(r.procesar(&Evento::MouseClick(raya), area));
        assert!(r.arrastrando());
        assert!(r.procesar(&Evento::MouseMove(Point2D::new(303, 200)), area));
        assert!(r.procesar(&Evento::MouseSuelto(Point2D::new(303, 200)), area));
        assert!(!r.arrastrando());
        assert_eq!(r.rect_de(EXPLORADOR, area).unwrap().w, 300);
        // La acostada, hasta abajo de todo: la terminal se queda con el mínimo.
        let raya = Point2D::new(700, 40 + 420 + 3);
        assert!(r.procesar(&Evento::MouseClick(raya), area));
        r.procesar(&Evento::MouseMove(Point2D::new(700, 639)), area);
        r.procesar(&Evento::MouseSuelto(Point2D::new(700, 639)), area);
        assert_eq!(r.rect_de(TERMINAL, area).unwrap().h as i64, MINIMO);
        // Un clic en el editor no es de las rayas.
        assert!(!r.procesar(&Evento::MouseClick(Point2D::new(600, 100)), area));
        assert!(!r.procesar(&Evento::MouseSuelto(Point2D::new(600, 100)), area));
    }

    /// Sin explorador o sin terminal, el editor se queda con su lugar; al volver, arrancan con
    /// su parte de siempre.
    #[test]
    fn esconder_y_mostrar() {
        let mut r = reparto();
        let area = Rect::new(0, 0, 1000, 600);
        r.mostrar(EXPLORADOR, false);
        r.mostrar(TERMINAL, false);
        assert_eq!(r.rect_de(EDITOR, area), Some(area));
        assert!(r.rect_de(EXPLORADOR, area).is_none() && !r.tiene(TERMINAL));
        let mut n = 0;
        r.paneles(area, |_, _| n += 1);
        assert_eq!(n, 1);
        r.mostrar(TERMINAL, true);
        r.procesar(&Evento::MouseMove(Point2D::new(1, 1)), area);
        assert_eq!(r.rect_de(EDITOR, area).unwrap().h, 420);
        assert_eq!(r.rect_de(EDITOR, area).unwrap().w, 1000);
        // Se dibujan solo las rayas que se ven.
        let mut px = std::vec![0x123456u32; 1000 * 600];
        // SAFETY: el buffer mide 1000 × 600 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1000, 600, 1000, 16, 8, 0) };
        r.dibujar(&s, &Paleta::oscura(), area);
        assert_ne!(px[423 * 1000 + 500], 0x123456, "la raya acostada");
        assert_eq!(px[100 * 1000 + 223], 0x123456, "sin la de pie");
    }
}
