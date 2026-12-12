//! **La pantalla dividida:** paneles separados por divisores que se arrastran con el ratón (como
//! el explorador, el editor y la terminal de un IDE). Se arma partiendo paneles: cada corte divide
//! uno en dos, de lado (izquierda | derecha) o de alto (arriba / abajo), en milésimas.
//!
//! Hasta [`MAX_PANELES`] paneles. Ningún panel queda más chico que [`MINIMO`] píxeles al arrastrar.

use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::Surface;

pub const MAX_PANELES: usize = 16;
/// El grosor de un divisor (píxeles).
pub const GROSOR: i32 = 6;
/// El tamaño mínimo de un panel al arrastrar (píxeles).
pub const MINIMO: i32 = 40;
const MAX_PARTES: usize = 2 * MAX_PANELES - 1;
const NINGUNA: u8 = u8::MAX;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Parte {
    Libre,
    Panel(u16),
    /// `lado`: la línea es vertical (izquierda | derecha). `milesimas`: lo que se lleva `a`.
    Corte { lado: bool, milesimas: u16, a: u8, b: u8 },
}

pub struct Distribucion {
    partes: [Parte; MAX_PARTES],
    padre: [u8; MAX_PARTES],
    raiz: u8,
    /// El corte que se arrastra.
    arrastre: Option<u8>,
    raton: Point2D,
}

impl Distribucion {
    /// Un solo panel, el `id`.
    pub const fn con_panel(id: u16) -> Self {
        let mut partes = [Parte::Libre; MAX_PARTES];
        partes[0] = Parte::Panel(id);
        Self { partes, padre: [NINGUNA; MAX_PARTES], raiz: 0, arrastre: None, raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    fn libre(&self) -> Option<u8> {
        self.partes.iter().position(|p| *p == Parte::Libre).map(|i| i as u8)
    }

    fn parte_de(&self, id: u16) -> Option<u8> {
        self.partes.iter().position(|p| *p == Parte::Panel(id)).map(|i| i as u8)
    }

    pub fn tiene(&self, id: u16) -> bool {
        self.parte_de(id).is_some()
    }

    /// Parte el panel `id` en dos: el nuevo `nuevo` va después (a la derecha o abajo) o antes.
    /// `lado`: corte vertical (paneles uno al lado del otro). `milesimas`: lo que se lleva el
    /// primero. `false` si `id` no está, `nuevo` ya está o no hay lugar.
    pub fn dividir(&mut self, id: u16, nuevo: u16, lado: bool, milesimas: u16, despues: bool) -> bool {
        let Some(i) = self.parte_de(id) else { return false };
        if self.tiene(nuevo) {
            return false;
        }
        let Some(a) = self.libre() else { return false };
        self.partes[a as usize] = Parte::Panel(0); // reserva
        let Some(b) = self.libre() else {
            self.partes[a as usize] = Parte::Libre;
            return false;
        };
        let (pa, pb) = if despues { (id, nuevo) } else { (nuevo, id) };
        self.partes[a as usize] = Parte::Panel(pa);
        self.partes[b as usize] = Parte::Panel(pb);
        self.padre[a as usize] = i;
        self.padre[b as usize] = i;
        self.partes[i as usize] = Parte::Corte { lado, milesimas: milesimas.clamp(1, 999), a, b };
        true
    }

    /// Saca el panel `id`; su hermano ocupa el lugar de los dos. `false` si no está o es el único.
    pub fn quitar(&mut self, id: u16) -> bool {
        let Some(i) = self.parte_de(id) else { return false };
        let corte = self.padre[i as usize];
        if corte == NINGUNA {
            return false;
        }
        let Parte::Corte { a, b, .. } = self.partes[corte as usize] else { return false };
        let hermano = if a == i { b } else { a };
        // El hermano sube al lugar del corte.
        self.partes[corte as usize] = self.partes[hermano as usize];
        if let Parte::Corte { a: ha, b: hb, .. } = self.partes[corte as usize] {
            self.padre[ha as usize] = corte;
            self.padre[hb as usize] = corte;
        }
        self.partes[i as usize] = Parte::Libre;
        self.partes[hermano as usize] = Parte::Libre;
        self.padre[i as usize] = NINGUNA;
        self.padre[hermano as usize] = NINGUNA;
        if self.arrastre.is_some() {
            self.arrastre = None;
        }
        true
    }

    /// Cambia cuánto se lleva el primer lado del corte que tiene al panel `id` adentro.
    pub fn poner_milesimas(&mut self, id: u16, milesimas: u16) -> bool {
        let Some(i) = self.parte_de(id) else { return false };
        let c = self.padre[i as usize];
        match self.partes.get_mut(c as usize) {
            Some(Parte::Corte { milesimas: m, .. }) => {
                *m = milesimas.clamp(1, 999);
                true
            }
            _ => false,
        }
    }

    /// Las dos mitades de `r` en un corte (sin el divisor), y el divisor.
    fn partir(r: Rect, lado: bool, milesimas: u16) -> (Rect, Rect, Rect) {
        let largo = if lado { r.w } else { r.h } as i32;
        let primero = ((largo - GROSOR).max(0) as i64 * milesimas as i64 / 1000) as i32;
        let segundo = (largo - GROSOR - primero).max(0);
        if lado {
            (
                Rect::new(r.x, r.y, primero as u32, r.h),
                Rect::new(r.x + primero + GROSOR, r.y, segundo as u32, r.h),
                Rect::new(r.x + primero, r.y, GROSOR as u32, r.h),
            )
        } else {
            (
                Rect::new(r.x, r.y, r.w, primero as u32),
                Rect::new(r.x, r.y + primero + GROSOR, r.w, segundo as u32),
                Rect::new(r.x, r.y + primero, r.w, GROSOR as u32),
            )
        }
    }

    /// Recorre las partes con su recuadro: `f(parte, recuadro)`.
    fn recorrer(&self, i: u8, r: Rect, f: &mut impl FnMut(u8, Rect)) {
        f(i, r);
        if let Parte::Corte { lado, milesimas, a, b } = self.partes[i as usize] {
            let (ra, rb, _) = Self::partir(r, lado, milesimas);
            self.recorrer(a, ra, f);
            self.recorrer(b, rb, f);
        }
    }

    /// Cada panel con su recuadro en `area`.
    pub fn paneles(&self, area: Rect, mut f: impl FnMut(u16, Rect)) {
        self.recorrer(self.raiz, area, &mut |i, r| {
            if let Parte::Panel(id) = self.partes[i as usize] {
                f(id, r);
            }
        });
    }

    /// El recuadro del panel `id`.
    pub fn rect_de(&self, id: u16, area: Rect) -> Option<Rect> {
        let mut r = None;
        self.paneles(area, |x, rc| {
            if x == id {
                r = Some(rc);
            }
        });
        r
    }

    /// El corte cuyo divisor está bajo `p`, con el recuadro del corte.
    fn divisor_en(&self, p: Point2D, area: Rect) -> Option<(u8, Rect)> {
        let mut r = None;
        self.recorrer(self.raiz, area, &mut |i, rc| {
            if let Parte::Corte { lado, milesimas, .. } = self.partes[i as usize] {
                let (_, _, d) = Self::partir(rc, lado, milesimas);
                if d.contains(p) {
                    r = Some((i, rc));
                }
            }
        });
        r
    }

    /// El recuadro del corte `c`.
    fn rect_corte(&self, c: u8, area: Rect) -> Option<Rect> {
        let mut r = None;
        self.recorrer(self.raiz, area, &mut |i, rc| {
            if i == c {
                r = Some(rc);
            }
        });
        r
    }

    /// Arrastrar los divisores. `true` si hay que redibujar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        match *ev {
            Evento::MouseClick(p) => {
                self.arrastre = self.divisor_en(p, area).map(|(c, _)| c);
                self.arrastre.is_some()
            }
            Evento::MouseMove(p) => {
                let antes = self.raton;
                self.raton = p;
                let Some(c) = self.arrastre else {
                    // Para resaltar el divisor bajo el puntero.
                    return self.divisor_en(p, area).is_some() != self.divisor_en(antes, area).is_some();
                };
                let Some(r) = self.rect_corte(c, area) else { return false };
                if let Parte::Corte { lado, milesimas, .. } = &mut self.partes[c as usize] {
                    let (inicio, largo, pos) = if *lado { (r.x, r.w as i32, p.x) } else { (r.y, r.h as i32, p.y) };
                    let util = (largo - GROSOR).max(1);
                    let primero = (pos - inicio - GROSOR / 2).clamp(MINIMO.min(util / 2), (util - MINIMO).max(util / 2));
                    *milesimas = ((primero as i64 * 1000 + util as i64 / 2) / util as i64).clamp(1, 999) as u16;
                }
                true
            }
            Evento::MouseSuelto(_) => self.arrastre.take().is_some(),
            _ => false,
        }
    }

    /// ¿Se está arrastrando un divisor? (La app no le pasa el ratón a los paneles mientras.)
    pub const fn arrastrando(&self) -> bool {
        self.arrastre.is_some()
    }

    /// Dibuja los divisores (los paneles los dibuja cada uno).
    pub fn dibujar(&self, s: &Surface, p: &Paleta, area: Rect) {
        let raton = self.raton;
        self.recorrer(self.raiz, area, &mut |i, rc| {
            if let Parte::Corte { lado, milesimas, .. } = self.partes[i as usize] {
                let (_, _, d) = Self::partir(rc, lado, milesimas);
                let activo = self.arrastre == Some(i) || d.contains(raton);
                s.fill_rect(d, if activo { mezclar(p.acento, p.fondo, 120) } else { p.fondo });
                // La agarradera: una rayita en el medio.
                let (cx, cy) = (d.x + d.w as i32 / 2, d.y + d.h as i32 / 2);
                let r = if lado { Rect::new(cx - 1, cy - 14, 2, 28) } else { Rect::new(cx - 14, cy - 1, 28, 2) };
                s.fill_rect(r, mezclar(p.texto, p.fondo, 70));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPLORADOR: u16 = 1;
    const EDITOR: u16 = 2;
    const TERMINAL: u16 = 3;

    fn ide() -> Distribucion {
        let mut d = Distribucion::con_panel(EDITOR);
        assert!(d.dividir(EDITOR, EXPLORADOR, true, 200, false));
        assert!(d.dividir(EDITOR, TERMINAL, false, 750, true));
        d
    }

    #[test]
    fn partir_y_recuadros() {
        let d = ide();
        let area = Rect::new(0, 0, 1006, 806);
        let ex = d.rect_de(EXPLORADOR, area).unwrap();
        let ed = d.rect_de(EDITOR, area).unwrap();
        let te = d.rect_de(TERMINAL, area).unwrap();
        assert_eq!(ex, Rect::new(0, 0, 200, 806));
        assert_eq!((ed.x, ed.w), (206, 800));
        assert_eq!(ed.h + GROSOR as u32 + te.h, 806);
        assert_eq!(te.y, ed.y + ed.h as i32 + GROSOR);
        // Todo el área queda cubierta, sin superponerse: suma de áreas + divisores.
        let mut suma = 0u64;
        d.paneles(area, |_, r| suma += r.w as u64 * r.h as u64);
        assert_eq!(suma + 6 * 806 + 6 * 800, 1006 * 806);
        assert!(!ide().dividir(99, 5, true, 500, true));
        let mut x = ide();
        assert!(!x.dividir(EDITOR, TERMINAL, true, 500, true)); // ya está
    }

    #[test]
    fn arrastrar_el_divisor() {
        let mut d = ide();
        let area = Rect::new(0, 0, 1006, 806);
        // El divisor del explorador está en x = 200..206.
        assert!(d.procesar(&Evento::MouseClick(Point2D::new(203, 400)), area));
        assert!(d.arrastrando());
        d.procesar(&Evento::MouseMove(Point2D::new(303, 400)), area);
        d.procesar(&Evento::MouseSuelto(Point2D::new(303, 400)), area);
        assert_eq!(d.rect_de(EXPLORADOR, area).unwrap().w, 300);
        // No baja del mínimo.
        d.procesar(&Evento::MouseClick(Point2D::new(303, 400)), area);
        d.procesar(&Evento::MouseMove(Point2D::new(-500, 400)), area);
        d.procesar(&Evento::MouseSuelto(Point2D::new(0, 400)), area);
        assert_eq!(d.rect_de(EXPLORADOR, area).unwrap().w, MINIMO as u32);
        // Un clic fuera de los divisores no arrastra.
        assert!(!d.procesar(&Evento::MouseClick(Point2D::new(600, 100)), area));
    }

    #[test]
    fn quitar_y_tope() {
        let mut d = ide();
        let area = Rect::new(0, 0, 1006, 806);
        assert!(d.quitar(TERMINAL));
        assert_eq!(d.rect_de(EDITOR, area).unwrap().h, 806);
        assert!(!d.tiene(TERMINAL));
        assert!(d.quitar(EXPLORADOR));
        assert_eq!(d.rect_de(EDITOR, area).unwrap(), area);
        assert!(!d.quitar(EDITOR)); // el único
        // Hasta MAX_PANELES.
        let mut d = Distribucion::con_panel(0);
        for k in 1..MAX_PANELES as u16 {
            assert!(d.dividir(k - 1, k, k % 2 == 0, 500, true), "panel {k}");
        }
        assert!(!d.dividir(0, 100, true, 500, true));
        let mut n = 0;
        d.paneles(area, |_, _| n += 1);
        assert_eq!(n, MAX_PANELES);
    }
}
