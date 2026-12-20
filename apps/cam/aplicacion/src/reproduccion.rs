//! La barra de la reproducción del CAM (la simulación): al inicio, reproducir o pausar,
//! detener, paso, el riel del tiempo, el tiempo y la velocidad entre «−» y «+». Son piezas del
//! catálogo: botones con ícono, un deslizador que es solo el riel y dos etiquetas que dicen un
//! texto del CAM. El reloj de la simulación sigue en `componentes::reproduccion::Reproduccion`;
//! esta barra lo muestra y le pasa lo que se pide.

use componentes::reproduccion::{escribir_vel, formatear_tiempo, AccionReproduccion, Reproduccion, ALTO_REPRODUCCION};
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Lado de cada botón.
const LADO: i64 = 34;
/// Las partes del riel: el tiempo va de 0 al total en tantos pasos.
const RANGO: i64 = 100_000;

/// Las filas de la tabla.
pub mod fila {
    pub const BARRA: u8 = 0;
    pub const AL_INICIO: u8 = 1;
    pub const REPRODUCIR: u8 = 2;
    pub const DETENER: u8 = 3;
    pub const PASO: u8 = 4;
    pub const RIEL: u8 = 5;
    pub const TIEMPO: u8 = 6;
    pub const MAS_LENTO: u8 = 7;
    pub const VELOCIDAD: u8 = 8;
    pub const MAS_RAPIDO: u8 = 9;
}

/// Las filas: los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 10;
const N: usize = TENSORES;

const FUNCIONES: [&str; 7] = ["al_inicio", "reproducir", "detener", "paso", "ir", "mas_lento", "mas_rapido"];
const CONDICIONES: [&str; 1] = ["reproduciendo"];
const TEXTOS: [&str; 2] = ["tiempo", "velocidad"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Donde se declara (en marcha, el lugar de verdad lo pone `ubicar`).
const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(LADO), q(LADO)]);

/// La tabla de la barra.
static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En([Q64(0), Q64(0), q(1280), q(ALTO_REPRODUCCION as i64)]), ""));
    declarar(r.agregar(widget::HERRAMIENTA, "Al inicio", CERO, "al_inicio"));
    declarar(r.agregar(widget::HERRAMIENTA, "Reproducir o pausar", CERO, "reproducir"));
    declarar(r.activo_si("reproduciendo"));
    declarar(r.agregar(widget::HERRAMIENTA, "Detener", CERO, "detener"));
    declarar(r.agregar(widget::HERRAMIENTA, "Paso", CERO, "paso"));
    declarar(r.agregar(widget::DESLIZADOR, "Tiempo", Lugar::En([Q64(0), Q64(0), q(200), q(ALTO_REPRODUCCION as i64)]), "ir"));
    declarar(r.variante(variante::RIEL));
    declarar(r.rango(Q64(0), q(RANGO)));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("tiempo"));
    declarar(r.agregar(widget::HERRAMIENTA, "Más lento", CERO, "mas_lento"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("velocidad"));
    declarar(r.agregar(widget::HERRAMIENTA, "Más rápido", CERO, "mas_rapido"));
    r
};

/// Los dibujos de los botones: los íconos de siempre (reproducir o pausa según se simule).
struct Dibujos {
    reproduciendo: bool,
}

impl Renglones for Dibujos {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_icono(&self, e: u8, _k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, _acento: Rgb) {
        let icono = match e {
            fila::AL_INICIO => Icono::AlInicio,
            fila::REPRODUCIR if self.reproduciendo => Icono::Pausa,
            fila::REPRODUCIR => Icono::Reproducir,
            fila::DETENER => Icono::Detener,
            fila::PASO => Icono::Paso,
            fila::MAS_LENTO => Icono::Menos,
            fila::MAS_RAPIDO => Icono::Mas,
            _ => return,
        };
        icono.dibujar_centrado(s, cx, cy, lado, base);
    }
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// La barra de la reproducción.
pub struct BarraReproduccion<'a> {
    d: Director<'static, &'a mut [TensorWidget], N, 0>,
    area: Rect,
    /// El tiempo («m:ss.d / m:ss.d») y la velocidad («x2»), como se ven.
    tiempo: [u8; 48],
    n_tiempo: usize,
    velocidad: [u8; 8],
    n_velocidad: usize,
    puntero: Point2D,
}

impl<'a> BarraReproduccion<'a> {
    /// Carga la tabla en `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la barra de la reproducción no se pudo cargar: {t}")
            }
        };
        // El borde de la barra va arriba (lo dibuja `dibujar`), no abajo.
        assert!(d.encender(fila::BARRA, capa::BORDE, false), "la barra tiene borde");
        Self { d, area: Rect::new(0, 0, 0, 0), tiempo: [0; 48], n_tiempo: 0, velocidad: [0; 8], n_velocidad: 0, puntero: Point2D::new(-1, -1) }
    }

    fn texto_tiempo(&self) -> &str {
        core::str::from_utf8(&self.tiempo[..self.n_tiempo]).unwrap_or("")
    }

    fn texto_velocidad(&self) -> &str {
        core::str::from_utf8(&self.velocidad[..self.n_velocidad]).unwrap_or("")
    }

    /// Donde va cada cosa, como siempre: los cuatro botones a la izquierda, «−» y «+» a la
    /// derecha con la velocidad entre los dos, el riel en el medio y el tiempo a su derecha.
    fn rect_boton(&self, e: u8) -> Rect {
        let a = self.area;
        let y = a.y + (ALTO_REPRODUCCION as i32 - LADO as i32) / 2;
        let l = LADO as i32;
        let x = match e {
            fila::MAS_LENTO => a.right() as i32 - 3 * l - 64,
            fila::MAS_RAPIDO => a.right() as i32 - l - 8,
            k => a.x + 6 + (k as i32 - 1) * (l + 2),
        };
        Rect::new(x, y, l as u32, l as u32)
    }

    /// El riel: de 16 después de «Paso» a 190 antes de «−» (al menos 40).
    fn rect_riel(&self) -> Rect {
        let x0 = self.rect_boton(fila::PASO).right() as i32 + 16;
        let x1 = self.rect_boton(fila::MAS_LENTO).x - 190;
        Rect::new(x0, self.area.y, (x1 - x0).max(40) as u32, ALTO_REPRODUCCION)
    }

    /// Pone todo en su lugar y al día con el reloj: el pomo en el tiempo, el tiempo y la
    /// velocidad escritos (lo que cambia de lugar, solo si cambió).
    fn sincronizar(&mut self, area: Rect, rep: &Reproduccion) {
        let area = Rect::new(area.x, area.y, area.w, ALTO_REPRODUCCION);
        let mut t = [0u8; 48];
        let nt = formatear_tiempo(rep.tiempo_ms(), rep.total_ms(), &mut t);
        let (num, den) = rep.velocidad();
        let mut v = [0u8; 8];
        let nv = escribir_vel(b'x', num, den, &mut v);
        let velocidad_nueva = v[..nv] != self.velocidad[..self.n_velocidad];
        (self.tiempo, self.n_tiempo, self.velocidad, self.n_velocidad) = (t, nt, v, nv);
        if area != self.area || velocidad_nueva {
            self.area = area;
            let alto = Fuente::NORMAL.alto as i32;
            let ty = area.y + (ALTO_REPRODUCCION as i32 - alto) / 2;
            let riel = self.rect_riel();
            let (menos, mas) = (self.rect_boton(fila::MAS_LENTO), self.rect_boton(fila::MAS_RAPIDO));
            let mut lugares = [(fila::BARRA, area); 10];
            for (k, e) in [fila::AL_INICIO, fila::REPRODUCIR, fila::DETENER, fila::PASO, fila::MAS_LENTO, fila::MAS_RAPIDO].into_iter().enumerate() {
                lugares[k + 1] = (e, self.rect_boton(e));
            }
            let m = rustgraph_logica::director::medida::RIEL_MARGEN as i32;
            // El deslizador deja su margen a cada lado del riel: con él, el clic alcanza un poco
            // antes y un poco después (como antes).
            lugares[7] = (fila::RIEL, Rect::new(riel.x - m, riel.y, riel.w + 2 * m as u32, riel.h));
            let x_tiempo = riel.right() as i32 + 16;
            lugares[8] = (fila::TIEMPO, Rect::new(x_tiempo, ty, (menos.x - x_tiempo).max(0) as u32, alto as u32));
            let w = ancho_texto_con(self.texto_velocidad(), &Fuente::NORMAL) as i32;
            let centro = (menos.right() as i32 + mas.x) / 2;
            lugares[9] = (fila::VELOCIDAD, Rect::new(centro - w / 2, ty, w as u32, alto as u32));
            for (e, r) in lugares {
                // Cada uno va suelto en la pantalla: siempre entra.
                let _ = self.d.poner_lugar(e, lugar(r));
            }
        }
        let pomo = if rep.total_ms() == 0 { 0 } else { (rep.tiempo_ms().min(rep.total_ms()) as u128 * RANGO as u128 / rep.total_ms() as u128) as i64 };
        let _ = self.d.poner_valor(fila::RIEL, q(pomo));
    }

    fn condiciones(rep: &Reproduccion) -> u128 {
        rep.reproduciendo() as u128
    }

    /// Lo que se ve de los botones y del riel.
    fn foto(&self) -> [u128; N] {
        let visto = (estado::ENCIMA | estado::PRESIONADO | estado::ACTIVO) as u128;
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or(0, |t| t.bits(c0::ESTADO) as u128 & visto))
    }

    /// `(redibujar, acción)`: lo que se pidió ya está hecho en el reloj `rep`; la app resuelve
    /// lo suyo (el paso, detener).
    pub fn procesar(&mut self, ev: &Evento, area: Rect, rep: &mut Reproduccion) -> (bool, Option<AccionReproduccion>) {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return (false, None),
        };
        self.puntero = p;
        self.sincronizar(area, rep);
        let antes = (self.foto(), self.d.valor(fila::RIEL));
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), Self::condiciones(rep));
        let mut accion = None;
        for &f in s.funciones() {
            match FUNCIONES.get(f as usize).copied() {
                Some("al_inicio") => {
                    rep.fijar_tiempo(0);
                    accion = Some(AccionReproduccion::AlInicio);
                }
                Some("reproducir") if rep.reproduciendo() => {
                    rep.pausar();
                    accion = Some(AccionReproduccion::Pausar);
                }
                Some("reproducir") => {
                    rep.reproducir();
                    accion = Some(AccionReproduccion::Reproducir);
                }
                Some("detener") => {
                    rep.pausar();
                    rep.fijar_tiempo(0);
                    accion = Some(AccionReproduccion::Detener);
                }
                Some("paso") => {
                    rep.pausar();
                    accion = Some(AccionReproduccion::Paso);
                }
                Some("mas_lento") => rep.mas_lento(),
                Some("mas_rapido") => rep.mas_rapido(),
                _ => {}
            }
        }
        // El riel: lo que se movió el pomo es el tiempo nuevo.
        let valor = self.d.valor(fila::RIEL);
        if valor != antes.1 && accion.is_none() {
            let v = valor.map_or(0, |v| v.piso().clamp(0, RANGO)) as u128;
            rep.fijar_tiempo((v * rep.total_ms() as u128 / RANGO as u128) as u64);
            accion = Some(AccionReproduccion::IrA(rep.tiempo_ms()));
        }
        let cambio = antes.0 != self.foto() || valor != antes.1 || !s.funciones().is_empty();
        self.sincronizar(area, rep);
        (cambio || accion.is_some(), accion)
    }

    /// Dibuja la barra con lo que dice el reloj `rep`.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, rep: &Reproduccion) {
        self.sincronizar(area, rep);
        let q = self.puntero;
        self.d.vuelta(&Entrada::en(q.x as i64, q.y as i64, Suceso::Nada), Self::condiciones(rep));
        let a = self.area;
        if a.intersect(&s.bounds()).is_none() {
            return;
        }
        let textos = [self.texto_tiempo(), self.texto_velocidad()];
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &Dibujos { reproduciendo: rep.reproduciendo() });
        s.fill_rect(Rect::new(a.x, a.y, a.w, 1), p.borde());
    }

    /// El centro del botón `e` (de [`fila`]) y del riel (para las pruebas).
    pub fn centro(&self, e: u8) -> Point2D {
        if e == fila::RIEL { self.rect_riel().centro() } else { self.rect_boton(e).centro() }
    }

    /// Dónde está el riel (para las pruebas).
    pub fn riel(&self) -> Rect {
        let r = self.rect_riel();
        Rect::new(r.x, r.y + ALTO_REPRODUCCION as i32 / 2 - 3, r.w, 6)
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, &'a mut [TensorWidget], N, 0> {
        &self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    const AREA: Rect = Rect::new(0, 600, 1280, ALTO_REPRODUCCION);

    fn barra() -> BarraReproduccion<'static> {
        BarraReproduccion::nueva(Vec::leak(vec![TensorWidget::nuevo(); TENSORES]))
    }

    fn boton(b: &mut BarraReproduccion, rep: &mut Reproduccion, e: u8) -> Option<AccionReproduccion> {
        let p = b.centro(e);
        let a = b.procesar(&Evento::MouseClick(p), AREA, rep).1;
        b.procesar(&Evento::MouseSuelto(p), AREA, rep).1.or(a)
    }

    /// Cada botón hace lo de siempre en el reloj y lo dice; la velocidad sube y baja sin
    /// pasarse.
    #[test]
    fn cada_boton_hace_lo_de_siempre() {
        let mut b = barra();
        let mut rep = Reproduccion::nueva();
        rep.fijar_total(60_000);
        rep.fijar_tiempo(10_000);
        b.procesar(&Evento::MouseMove(Point2D::new(0, 0)), AREA, &mut rep);
        assert_eq!(boton(&mut b, &mut rep, fila::REPRODUCIR), Some(AccionReproduccion::Reproducir));
        assert!(rep.reproduciendo());
        assert_eq!(boton(&mut b, &mut rep, fila::REPRODUCIR), Some(AccionReproduccion::Pausar));
        assert!(!rep.reproduciendo());
        assert_eq!(boton(&mut b, &mut rep, fila::AL_INICIO), Some(AccionReproduccion::AlInicio));
        assert_eq!(rep.tiempo_ms(), 0);
        rep.fijar_tiempo(5_000);
        rep.reproducir();
        assert_eq!(boton(&mut b, &mut rep, fila::PASO), Some(AccionReproduccion::Paso));
        assert!(!rep.reproduciendo() && rep.tiempo_ms() == 5_000);
        assert_eq!(boton(&mut b, &mut rep, fila::DETENER), Some(AccionReproduccion::Detener));
        assert_eq!(rep.tiempo_ms(), 0);
        assert_eq!(rep.velocidad(), (1, 1));
        assert_eq!(boton(&mut b, &mut rep, fila::MAS_RAPIDO), None);
        assert_eq!(rep.velocidad(), (2, 1));
        for _ in 0..12 {
            boton(&mut b, &mut rep, fila::MAS_LENTO);
        }
        assert_eq!(rep.velocidad(), (1, 4), "en la más lenta queda");
    }

    /// El riel: un clic lleva el tiempo ahí y arrastrar lo sigue; afuera, al final; el pomo
    /// sigue al reloj.
    #[test]
    fn el_riel_lleva_el_tiempo() {
        let mut b = barra();
        let mut rep = Reproduccion::nueva();
        rep.fijar_total(60_000);
        b.procesar(&Evento::MouseMove(Point2D::new(0, 0)), AREA, &mut rep);
        let r = b.riel();
        let (_, a) = b.procesar(&Evento::MouseClick(Point2D::new(r.x + r.w as i32 / 2, r.y)), AREA, &mut rep);
        assert_eq!(a, Some(AccionReproduccion::IrA(rep.tiempo_ms())));
        assert!(rep.tiempo_ms().abs_diff(30_000) <= 60_000 / r.w as u64 + 1, "la mitad: {}", rep.tiempo_ms());
        let (_, a) = b.procesar(&Evento::MouseMove(Point2D::new(r.right() as i32 + 400, r.y - 30)), AREA, &mut rep);
        assert_eq!((a, rep.tiempo_ms()), (Some(AccionReproduccion::IrA(60_000)), 60_000));
        b.procesar(&Evento::MouseSuelto(Point2D::new(r.right() as i32 + 400, r.y)), AREA, &mut rep);
        let (_, a) = b.procesar(&Evento::MouseMove(Point2D::new(r.x, r.y)), AREA, &mut rep);
        assert_eq!(a, None, "suelto ya no lo sigue");
        // El reloj mueve el pomo.
        rep.fijar_tiempo(15_000);
        b.procesar(&Evento::MouseMove(Point2D::new(0, 0)), AREA, &mut rep);
        assert_eq!(b.director().valor(fila::RIEL), Some(q(RANGO / 4)));
    }

    /// Se dibuja con sus íconos (pausa mientras se simula), el tiempo y la velocidad, en los dos
    /// temas; el puntero encima de un botón pide dibujar una vez.
    #[test]
    fn se_dibuja_y_pide_dibujar_lo_justo() {
        let (w, h) = (1280usize, 700usize);
        let mut px = vec![0u32; w * h];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w as u32, h as u32, w as u32, 16, 8, 0) };
        let mut b = barra();
        let mut rep = Reproduccion::nueva();
        rep.fijar_total(90_000);
        rep.fijar_tiempo(12_500);
        let mut vistas = Vec::new();
        for pa in [Paleta::clara(), Paleta::oscura()] {
            for corre in [false, true] {
                if corre { rep.reproducir() } else { rep.pausar() }
                s.clear(Rgb::new(0, 0, 0));
                b.dibujar(&s, &pa, AREA, &rep);
                vistas.push(px.clone());
            }
        }
        assert!(vistas[0] != vistas[1], "reproducir y pausa se ven distintos");
        let fondo = px[(AREA.y as usize + 2) * w + 600];
        let tiempo = b.director().tensor(fila::TIEMPO).unwrap().rect(rustgraph_logica::Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as usize);
        assert!((tiempo[1]..tiempo[1] + tiempo[3]).any(|y| (tiempo[0]..tiempo[0] + 60).any(|x| px[y * w + x] != fondo)), "el tiempo se ve");
        rep.pausar();
        let p = b.centro(fila::DETENER);
        b.procesar(&Evento::MouseMove(Point2D::new(600, 300)), AREA, &mut rep);
        assert!(b.procesar(&Evento::MouseMove(p), AREA, &mut rep).0);
        assert!(!b.procesar(&Evento::MouseMove(Point2D::new(p.x + 1, p.y)), AREA, &mut rep).0);
    }
}
