//! Barra de herramientas (botones de ícono con ayuda) y divisor de paneles.

use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Alto de la barra de herramientas.
pub const ALTO_HERRAMIENTAS: u32 = 44;
const LADO_BOTON: u32 = 36;
const LADO_ICONO: u32 = 20;

/// Un botón de la barra. `id` 0 = separador.
#[derive(Copy, Clone, Debug)]
pub struct BotonHerramienta {
    pub icono: Icono,
    pub id: u16,
    /// Texto de ayuda al pasar el puntero.
    pub ayuda: &'static str,
}

impl BotonHerramienta {
    pub const fn nuevo(icono: Icono, id: u16, ayuda: &'static str) -> Self {
        Self { icono, id, ayuda }
    }
    pub const SEPARADOR: BotonHerramienta = BotonHerramienta { icono: Icono::Menos, id: 0, ayuda: "" };
}

/// Barra de botones con ícono. Un botón puede quedar "activo" (alternado),
/// p. ej. reproducir/pausa.
pub struct BarraHerramientas {
    botones: &'static [BotonHerramienta],
    hover: Option<usize>,
    presionado: Option<usize>,
    deshabilitados: u64,
    activos: u64,
    area: Rect,
}

impl BarraHerramientas {
    /// La barra con sus botones: hasta 64 (un bit por botón para apagado y activo). En una
    /// constante, más no compila.
    pub const fn nueva(botones: &'static [BotonHerramienta]) -> Self {
        assert!(botones.len() <= 64, "una barra de herramientas lleva hasta 64 botones");
        Self { botones, hover: None, presionado: None, deshabilitados: 0, activos: 0, area: Rect::new(0, 0, 0, 0) }
    }

    /// El bit del botón `id` (son hasta 64: cada uno el suyo). 0 si no hay ese botón.
    fn bit(&self, id: u16) -> u64 {
        self.botones.iter().position(|b| b.id == id).map_or(0, |i| 1 << i)
    }

    /// Habilita o apaga el botón `id`. `false` si la barra no lo tiene (no cambia nada).
    #[must_use = "devuelve false si la barra no tiene ese botón"]
    pub fn fijar_habilitado(&mut self, id: u16, si: bool) -> bool {
        let b = self.bit(id);
        if si { self.deshabilitados &= !b } else { self.deshabilitados |= b }
        b != 0
    }

    /// Deja el botón `id` alternado (activo) o no. `false` si la barra no lo tiene.
    #[must_use = "devuelve false si la barra no tiene ese botón"]
    pub fn fijar_activo(&mut self, id: u16, si: bool) -> bool {
        let b = self.bit(id);
        if si { self.activos |= b } else { self.activos &= !b }
        b != 0
    }

    fn habilitado_i(&self, i: usize) -> bool {
        self.deshabilitados & (1 << i) == 0
    }

    fn rect_boton(&self, i: usize) -> Rect {
        let mut x = self.area.x + 6;
        let y = self.area.y + (ALTO_HERRAMIENTAS - LADO_BOTON) as i32 / 2;
        for (k, b) in self.botones.iter().enumerate() {
            let w = if b.id == 0 { 13 } else { LADO_BOTON as i32 + 2 };
            if k == i {
                return Rect::new(x, y, if b.id == 0 { 1 } else { LADO_BOTON }, LADO_BOTON);
            }
            x += w;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn boton_en(&self, p: Point2D) -> Option<usize> {
        (0..self.botones.len()).find(|&i| self.botones[i].id != 0 && self.rect_boton(i).contains(p))
    }

    /// Devuelve `(redibujar, id activado)`.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<u16>) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_HERRAMIENTAS);
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None)
            }
            Evento::MouseClick(p) => {
                self.presionado = self.boton_en(p).filter(|&i| self.habilitado_i(i));
                (self.presionado.is_some(), None)
            }
            Evento::MouseSuelto(p) => {
                let antes = self.presionado.take();
                let id = antes.filter(|&i| self.boton_en(p) == Some(i)).map(|i| self.botones[i].id);
                (antes.is_some(), id)
            }
            _ => (false, None),
        }
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_HERRAMIENTAS);
        let barra = self.area;
        if barra.intersect(&s.bounds()).is_none() {
            return;
        }
        s.fill_rect(barra, p.fondo);
        s.fill_rect(Rect::new(barra.x, barra.bottom() as i32 - 1, barra.w, 1), p.borde());
        for (i, b) in self.botones.iter().enumerate() {
            let r = self.rect_boton(i);
            if b.id == 0 {
                s.fill_rect(Rect::new(r.x + 6, r.y + 6, 1, r.h - 12), p.borde());
                continue;
            }
            let hab = self.habilitado_i(i);
            let activo = self.activos & (1 << i) != 0;
            let fondo = if !hab {
                None
            } else if self.presionado == Some(i) {
                Some(p.control_presionado())
            } else if activo {
                Some(mezclar(p.acento, p.fondo, 70))
            } else if self.hover == Some(i) {
                Some(p.control_hover())
            } else {
                None
            };
            if let Some(f) = fondo {
                s.fill_rounded_rect(r, 8, f);
            }
            let color = if hab { p.texto } else { p.texto_tenue };
            b.icono.dibujar_centrado(s, r.centro().x, r.centro().y, LADO_ICONO, color);
        }
    }

    /// Ayuda del botón bajo el puntero. Llamar al final (queda encima).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        let Some(i) = self.hover else { return };
        let b = self.botones[i];
        if b.ayuda.is_empty() || self.presionado.is_some() {
            return;
        }
        let r = self.rect_boton(i);
        let w = ancho_texto_con(b.ayuda, &Fuente::PEQUENA) + 16;
        let caja = Rect::new(r.x, r.bottom() as i32 + 6, w, 24);
        s.fill_rounded_rect(caja, 6, mezclar(p.texto, p.fondo, 230));
        dibujar_texto_con(s, caja.x + 8, caja.y + 4, b.ayuda, &Fuente::PEQUENA, p.fondo);
    }
}

/// Divisor arrastrable entre dos paneles.
#[derive(Copy, Clone, Debug)]
pub struct Divisor {
    /// Tamaño del primer panel (px).
    pub posicion: u32,
    /// `true`: paneles lado a lado (divisor vertical). `false`: uno arriba del otro.
    pub vertical: bool,
    pub minimo: u32,
    arrastrando: bool,
    toque: i32,
}

/// Grosor de la zona sensible del divisor.
pub const GROSOR_DIVISOR: u32 = 6;

impl Divisor {
    pub const fn nuevo(posicion: u32, vertical: bool, minimo: u32) -> Self {
        Self { posicion, vertical, minimo, arrastrando: false, toque: 0 }
    }

    fn total(&self, area: Rect) -> u32 {
        if self.vertical { area.w } else { area.h }
    }

    fn acotar(&mut self, area: Rect) {
        let max = self.total(area).saturating_sub(self.minimo + GROSOR_DIVISOR);
        self.posicion = self.posicion.clamp(self.minimo.min(max), max.max(self.minimo.min(max)));
    }

    /// (panel 1, manija, panel 2).
    pub fn partir(&mut self, area: Rect) -> (Rect, Rect, Rect) {
        self.acotar(area);
        let p = self.posicion;
        let g = GROSOR_DIVISOR;
        if self.vertical {
            let resto = area.w.saturating_sub(p + g);
            (
                Rect::new(area.x, area.y, p, area.h),
                Rect::new(area.x + p as i32, area.y, g, area.h),
                Rect::new(area.x + (p + g) as i32, area.y, resto, area.h),
            )
        } else {
            let resto = area.h.saturating_sub(p + g);
            (
                Rect::new(area.x, area.y, area.w, p),
                Rect::new(area.x, area.y + p as i32, area.w, g),
                Rect::new(area.x, area.y + (p + g) as i32, area.w, resto),
            )
        }
    }

    pub const fn arrastrando(&self) -> bool {
        self.arrastrando
    }

    /// Devuelve `true` si cambió el tamaño (hay que redibujar todo el área).
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        let (_, manija, _) = self.partir(area);
        let coord = |p: Point2D| if self.vertical { p.x - area.x } else { p.y - area.y };
        match *ev {
            Evento::MouseClick(p) if manija.contains(p) => {
                self.arrastrando = true;
                self.toque = coord(p) - self.posicion as i32;
                false
            }
            Evento::MouseMove(p) if self.arrastrando => {
                let antes = self.posicion;
                self.posicion = (coord(p) - self.toque).max(0) as u32;
                self.acotar(area);
                self.posicion != antes
            }
            Evento::MouseSuelto(_) => {
                self.arrastrando = false;
                false
            }
            _ => false,
        }
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        let (_, m, _) = self.partir(area);
        s.fill_rect(m, p.fondo);
        let linea = if self.vertical {
            Rect::new(m.x + m.w as i32 / 2, m.y, 1, m.h)
        } else {
            Rect::new(m.x, m.y + m.h as i32 / 2, m.w, 1)
        };
        s.fill_rect(linea, if self.arrastrando { p.acento } else { p.borde() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTONES: &[BotonHerramienta] = &[
        BotonHerramienta::nuevo(Icono::Carpeta, 1, "Abrir"),
        BotonHerramienta::nuevo(Icono::Guardar, 2, "Guardar"),
        BotonHerramienta::SEPARADOR,
        BotonHerramienta::nuevo(Icono::Reproducir, 3, "Simular"),
    ];

    #[test]
    fn clic_completo_activa_y_deshabilitado_no() {
        let area = Rect::new(0, 0, 600, ALTO_HERRAMIENTAS);
        let mut b = BarraHerramientas::nueva(BOTONES);
        b.procesar(&Evento::MouseMove(Point2D::new(0, 0)), area);
        let c = b.rect_boton(3).centro();
        b.procesar(&Evento::MouseClick(c), area);
        assert_eq!(b.procesar(&Evento::MouseSuelto(c), area).1, Some(3));
        // Soltar fuera del botón cancela.
        b.procesar(&Evento::MouseClick(c), area);
        assert_eq!(b.procesar(&Evento::MouseSuelto(Point2D::new(500, 20)), area).1, None);
        assert!(b.fijar_habilitado(2, false));
        let g = b.rect_boton(1).centro();
        b.procesar(&Evento::MouseClick(g), area);
        assert_eq!(b.procesar(&Evento::MouseSuelto(g), area).1, None);
    }

    #[test]
    fn divisor_arrastra_y_respeta_minimos() {
        let area = Rect::new(0, 0, 1000, 600);
        let mut d = Divisor::nuevo(300, true, 100);
        let (a, m, b) = d.partir(area);
        assert_eq!((a.w, m.x, b.x, b.w), (300, 300, 306, 694));
        d.procesar(&Evento::MouseClick(Point2D::new(302, 50)), area);
        assert!(d.procesar(&Evento::MouseMove(Point2D::new(502, 60)), area));
        assert_eq!(d.posicion, 500);
        d.procesar(&Evento::MouseMove(Point2D::new(990, 60)), area);
        assert_eq!(d.posicion, 1000 - 100 - GROSOR_DIVISOR);
        d.procesar(&Evento::MouseMove(Point2D::new(-50, 60)), area);
        assert_eq!(d.posicion, 100);
        d.procesar(&Evento::MouseSuelto(Point2D::new(0, 0)), area);
        assert!(!d.procesar(&Evento::MouseMove(Point2D::new(700, 60)), area));
    }

    #[test]
    fn un_boton_que_no_esta_lo_dice() {
        static B: [BotonHerramienta; 2] = [BotonHerramienta::nuevo(Icono::Carpeta, 1, "a"), BotonHerramienta::nuevo(Icono::Buscar, 2, "b")];
        let mut b = BarraHerramientas::nueva(&B);
        assert!(!b.fijar_habilitado(9, false));
        assert!(!b.fijar_activo(9, true));
        assert!(b.fijar_activo(2, true));
        assert_eq!(b.activos, 0b10, "cada botón con su bit");
    }
}
