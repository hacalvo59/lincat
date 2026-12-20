//! Controles de reproducción (simulación): inicio, reproducir/pausa, detener,
//! paso, barra de progreso arrastrable, tiempo y velocidad.
//!
//! El reloj de la simulación vive acá: la app llama a `avanzar(dt)` con el
//! tiempo real transcurrido y lee `tiempo_ms()`. Determinista y sin floats.

use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const ALTO_REPRODUCCION: u32 = 44;
const LADO: u32 = 34;

/// Velocidades disponibles (numerador, denominador).
pub const VELOCIDADES: [(u32, u32); 9] = [(1, 4), (1, 2), (1, 1), (2, 1), (4, 1), (8, 1), (16, 1), (32, 1), (64, 1)];

/// Lo que pidió el usuario y la app tiene que resolver.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionReproduccion {
    /// Volvió al inicio (tiempo 0).
    AlInicio,
    Reproducir,
    Pausar,
    /// Pausa y vuelve al inicio.
    Detener,
    /// Avanzar al próximo movimiento (la app sabe dónde empieza).
    Paso,
    /// El usuario movió la barra: nuevo tiempo.
    IrA(u64),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    Inicio,
    Reproducir,
    Detener,
    Paso,
    Menos,
    Mas,
}

const CONTROLES: [Control; 4] = [Control::Inicio, Control::Reproducir, Control::Detener, Control::Paso];

pub struct Reproduccion {
    reproduciendo: bool,
    velocidad: usize,
    tiempo_ms: u64,
    total_ms: u64,
    /// Resto de nanosegundos (×velocidad) que no llegó a un milisegundo.
    resto_ns: u64,
    arrastrando: bool,
    hover: Option<Control>,
    area: Rect,
}

impl Default for Reproduccion {
    fn default() -> Self {
        Self::nueva()
    }
}

impl Reproduccion {
    pub const fn nueva() -> Self {
        Self { reproduciendo: false, velocidad: 2, tiempo_ms: 0, total_ms: 0, resto_ns: 0, arrastrando: false, hover: None, area: Rect::new(0, 0, 0, 0) }
    }

    pub const fn reproduciendo(&self) -> bool {
        self.reproduciendo
    }
    pub const fn tiempo_ms(&self) -> u64 {
        self.tiempo_ms
    }
    pub const fn total_ms(&self) -> u64 {
        self.total_ms
    }
    pub const fn velocidad(&self) -> (u32, u32) {
        VELOCIDADES[self.velocidad]
    }

    /// Duración del programa (al cargar o reinterpretar).
    pub fn fijar_total(&mut self, ms: u64) {
        self.total_ms = ms;
        self.tiempo_ms = self.tiempo_ms.min(ms);
    }

    pub fn fijar_tiempo(&mut self, ms: u64) {
        self.tiempo_ms = ms.min(self.total_ms);
        self.resto_ns = 0;
    }

    pub fn reproducir(&mut self) {
        if self.tiempo_ms >= self.total_ms {
            self.tiempo_ms = 0;
        }
        self.reproduciendo = self.total_ms > 0;
    }

    pub fn pausar(&mut self) {
        self.reproduciendo = false;
    }

    /// Una velocidad más lenta (en la más lenta, queda).
    pub fn mas_lento(&mut self) {
        self.velocidad = self.velocidad.saturating_sub(1);
    }

    /// Una velocidad más rápida (en la más rápida, queda).
    pub fn mas_rapido(&mut self) {
        self.velocidad = (self.velocidad + 1).min(VELOCIDADES.len() - 1);
    }

    /// Avanza el reloj `dt_ns` de tiempo real. Devuelve `true` si cambió.
    /// Al llegar al final se pausa solo.
    pub fn avanzar(&mut self, dt_ns: u64) -> bool {
        if !self.reproduciendo {
            return false;
        }
        let (num, den) = self.velocidad();
        let ns = self.resto_ns + dt_ns.saturating_mul(num as u64) / den as u64;
        self.resto_ns = ns % 1_000_000;
        let antes = self.tiempo_ms;
        self.tiempo_ms = (self.tiempo_ms + ns / 1_000_000).min(self.total_ms);
        if self.tiempo_ms >= self.total_ms {
            self.reproduciendo = false;
        }
        self.tiempo_ms != antes || !self.reproduciendo
    }

    fn rect_control(&self, c: Control) -> Rect {
        let y = self.area.y + (ALTO_REPRODUCCION - LADO) as i32 / 2;
        let x = match c {
            Control::Inicio => 0,
            Control::Reproducir => 1,
            Control::Detener => 2,
            Control::Paso => 3,
            Control::Menos => return Rect::new(self.area.right() as i32 - 3 * LADO as i32 - 64, y, LADO, LADO),
            Control::Mas => return Rect::new(self.area.right() as i32 - LADO as i32 - 8, y, LADO, LADO),
        };
        Rect::new(self.area.x + 6 + x * (LADO as i32 + 2), y, LADO, LADO)
    }

    fn rect_riel(&self) -> Rect {
        let x0 = self.rect_control(Control::Paso).right() as i32 + 16;
        let x1 = self.rect_control(Control::Menos).x - 190;
        Rect::new(x0, self.area.y + ALTO_REPRODUCCION as i32 / 2 - 3, (x1 - x0).max(40) as u32, 6)
    }

    fn control_en(&self, p: Point2D) -> Option<Control> {
        CONTROLES.into_iter().chain([Control::Menos, Control::Mas]).find(|&c| self.rect_control(c).contains(p))
    }

    fn tiempo_en(&self, x: i32) -> u64 {
        let r = self.rect_riel();
        let rel = (x - r.x).clamp(0, r.w as i32) as u64;
        rel * self.total_ms / r.w.max(1) as u64
    }

    /// Devuelve `(redibujar, acción)`.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<AccionReproduccion>) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_REPRODUCCION);
        match *ev {
            Evento::MouseMove(p) => {
                if self.arrastrando {
                    self.fijar_tiempo(self.tiempo_en(p.x));
                    return (true, Some(AccionReproduccion::IrA(self.tiempo_ms)));
                }
                let h = self.control_en(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None)
            }
            Evento::MouseClick(p) => {
                let riel = self.rect_riel();
                let zona = Rect::new(riel.x - 8, self.area.y, riel.w + 16, ALTO_REPRODUCCION);
                if zona.contains(p) {
                    self.arrastrando = true;
                    self.fijar_tiempo(self.tiempo_en(p.x));
                    return (true, Some(AccionReproduccion::IrA(self.tiempo_ms)));
                }
                let accion = match self.control_en(p) {
                    Some(Control::Inicio) => {
                        self.fijar_tiempo(0);
                        Some(AccionReproduccion::AlInicio)
                    }
                    Some(Control::Reproducir) if self.reproduciendo => {
                        self.pausar();
                        Some(AccionReproduccion::Pausar)
                    }
                    Some(Control::Reproducir) => {
                        self.reproducir();
                        Some(AccionReproduccion::Reproducir)
                    }
                    Some(Control::Detener) => {
                        self.pausar();
                        self.fijar_tiempo(0);
                        Some(AccionReproduccion::Detener)
                    }
                    Some(Control::Paso) => {
                        self.pausar();
                        Some(AccionReproduccion::Paso)
                    }
                    Some(Control::Menos) => {
                        self.mas_lento();
                        None
                    }
                    Some(Control::Mas) => {
                        self.mas_rapido();
                        None
                    }
                    None => return (false, None),
                };
                (true, accion)
            }
            Evento::MouseSuelto(_) => {
                let antes = self.arrastrando;
                self.arrastrando = false;
                (antes, None)
            }
            _ => (false, None),
        }
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_REPRODUCCION);
        let a = self.area;
        if a.intersect(&s.bounds()).is_none() {
            return;
        }
        s.fill_rect(a, p.fondo);
        s.fill_rect(Rect::new(a.x, a.y, a.w, 1), p.borde());
        let boton = |c: Control, icono: Icono, activo: bool| {
            let r = self.rect_control(c);
            if activo {
                s.fill_rounded_rect(r, 8, mezclar(p.acento, p.fondo, 80));
            } else if self.hover == Some(c) {
                s.fill_rounded_rect(r, 8, p.control_hover());
            }
            icono.dibujar_centrado(s, r.centro().x, r.centro().y, 18, p.texto);
        };
        boton(Control::Inicio, Icono::AlInicio, false);
        boton(Control::Reproducir, if self.reproduciendo { Icono::Pausa } else { Icono::Reproducir }, self.reproduciendo);
        boton(Control::Detener, Icono::Detener, false);
        boton(Control::Paso, Icono::Paso, false);
        boton(Control::Menos, Icono::Menos, false);
        boton(Control::Mas, Icono::Mas, false);

        // Barra de progreso.
        let riel = self.rect_riel();
        s.fill_rounded_rect(riel, 3, p.riel());
        let lleno = if self.total_ms == 0 { 0 } else { (riel.w as u64 * self.tiempo_ms / self.total_ms) as u32 };
        s.fill_rounded_rect(Rect::new(riel.x, riel.y, lleno.max(6), riel.h), 3, p.acento);
        let cx = riel.x + lleno as i32;
        s.fill_circle(cx, riel.y + 3, 8, if self.arrastrando { p.acento_presionado() } else { p.texto });
        s.fill_circle(cx, riel.y + 3, 6, p.vista);

        // Tiempo "m:ss.d / m:ss.d".
        let mut b = [0u8; 48];
        let n = formatear_tiempo(self.tiempo_ms, self.total_ms, &mut b);
        let t = core::str::from_utf8(&b[..n]).unwrap_or("");
        let ty = a.y + (ALTO_REPRODUCCION as i32 - Fuente::MONO.alto as i32) / 2;
        dibujar_texto_con(s, riel.right() as i32 + 16, ty, t, &Fuente::MONO, p.texto);

        // Velocidad entre los botones − y +.
        let (num, den) = self.velocidad();
        let mut v = [0u8; 8];
        let nv = if den == 1 { escribir_vel(b'x', num, 0, &mut v) } else { escribir_vel(b'x', num, den, &mut v) };
        let vt = core::str::from_utf8(&v[..nv]).unwrap_or("");
        let menos = self.rect_control(Control::Menos);
        let mas = self.rect_control(Control::Mas);
        let w = ancho_texto_con(vt, &Fuente::NORMAL) as i32;
        let centro = (menos.right() as i32 + mas.x) / 2;
        dibujar_texto_con(s, centro - w / 2, a.y + (ALTO_REPRODUCCION as i32 - Fuente::NORMAL.alto as i32) / 2, vt, &Fuente::NORMAL, p.texto);
    }
}

/// La velocidad «x2» o «x1/4» en `b` (`x` es la letra de adelante). Devuelve el largo.
pub fn escribir_vel(x: u8, num: u32, den: u32, b: &mut [u8; 8]) -> usize {
    b[0] = x;
    let mut n = 1;
    let mut d = [0u8; 4];
    let k = rustgraph_texto::u32_a_dec(num, &mut d);
    b[n..n + k].copy_from_slice(&d[..k]);
    n += k;
    if den > 1 {
        b[n] = b'/';
        n += 1;
        let k = rustgraph_texto::u32_a_dec(den, &mut d);
        b[n..n + k].copy_from_slice(&d[..k]);
        n += k;
    }
    n
}

/// "m:ss.d / m:ss.d" en `b`. Devuelve el largo.
pub fn formatear_tiempo(actual_ms: u64, total_ms: u64, b: &mut [u8; 48]) -> usize {
    fn uno(ms: u64, b: &mut [u8], mut n: usize) -> usize {
        let min = ms / 60_000;
        let seg = (ms / 1000) % 60;
        let dec = (ms / 100) % 10;
        let mut d = [0u8; 12];
        let k = rustgraph_texto::u32_a_dec(min.min(u32::MAX as u64) as u32, &mut d);
        b[n..n + k].copy_from_slice(&d[..k]);
        n += k;
        b[n] = b':';
        b[n + 1] = b'0' + (seg / 10) as u8;
        b[n + 2] = b'0' + (seg % 10) as u8;
        b[n + 3] = b'.';
        b[n + 4] = b'0' + dec as u8;
        n + 5
    }
    let n = uno(actual_ms, b, 0);
    b[n..n + 3].copy_from_slice(b" / ");
    uno(total_ms, b, n + 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloj_con_velocidad_y_final() {
        let mut r = Reproduccion::nueva();
        r.fijar_total(10_000);
        r.reproducir();
        assert!(r.avanzar(1_500_000_000));
        assert_eq!(r.tiempo_ms(), 1500);
        r.velocidad = 4; // x4
        r.avanzar(1_000_000_000);
        assert_eq!(r.tiempo_ms(), 5500);
        // Restos de menos de 1 ms se acumulan.
        r.velocidad = 0; // x1/4
        for _ in 0..4 {
            r.avanzar(1_000_000);
        }
        assert_eq!(r.tiempo_ms(), 5501);
        r.velocidad = 8;
        r.avanzar(10_000_000_000);
        assert_eq!(r.tiempo_ms(), 10_000);
        assert!(!r.reproduciendo(), "al final se pausa sola");
        r.reproducir();
        assert_eq!(r.tiempo_ms(), 0, "reproducir desde el final reinicia");
    }

    #[test]
    fn botones_y_barra() {
        let area = Rect::new(0, 500, 1200, ALTO_REPRODUCCION);
        let mut r = Reproduccion::nueva();
        r.fijar_total(60_000);
        r.procesar(&Evento::MouseMove(Point2D::new(0, 0)), area);
        let play = r.rect_control(Control::Reproducir).centro();
        assert_eq!(r.procesar(&Evento::MouseClick(play), area).1, Some(AccionReproduccion::Reproducir));
        assert_eq!(r.procesar(&Evento::MouseClick(play), area).1, Some(AccionReproduccion::Pausar));
        let riel = r.rect_riel();
        let (_, a) = r.procesar(&Evento::MouseClick(Point2D::new(riel.x + riel.w as i32 / 2, riel.y)), area);
        assert_eq!(a, Some(AccionReproduccion::IrA(30_000)));
        let (_, a) = r.procesar(&Evento::MouseMove(Point2D::new(riel.right() as i32 + 50, riel.y)), area);
        assert_eq!(a, Some(AccionReproduccion::IrA(60_000)));
        r.procesar(&Evento::MouseSuelto(Point2D::new(0, 0)), area);
        let det = r.rect_control(Control::Detener).centro();
        assert_eq!(r.procesar(&Evento::MouseClick(det), area).1, Some(AccionReproduccion::Detener));
        assert_eq!(r.tiempo_ms(), 0);
        let mas = r.rect_control(Control::Mas).centro();
        r.procesar(&Evento::MouseClick(mas), area);
        assert_eq!(r.velocidad(), (2, 1));
    }

    #[test]
    fn formato_de_tiempo() {
        let mut b = [0u8; 48];
        let n = formatear_tiempo(83_450, 605_000, &mut b);
        assert_eq!(&b[..n], b"1:23.4 / 10:05.0");
    }
}
