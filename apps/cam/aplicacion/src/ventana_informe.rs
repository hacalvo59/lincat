//! Ventana del informe de la simulación: la hoja de setup a la vista, renglón por renglón.
//!
//! ```text
//!  ┌──────────────────────────────────────────────────────────┐
//!  │ [Cerrar]        Informe de la simulación    [Guardar hoja…]│
//!  ├──────────────────────────────────────────────────────────┤
//!  │ HOJA DE SETUP · pieza.nc                                  │
//!  │ Material: MDF 110 x 70 x 18                               │
//!  │ Tiempo: 0:47 min (corte 0:44, rápidos 0:03) …             │  ← la lista: rueda y
//!  │ HERRAMIENTAS (2) …                                        │    flechas la recorren
//!  └──────────────────────────────────────────────────────────┘
//! ```
//!
//! Es una tabla del catálogo: el fondo, el título, los dos botones y la lista, cuyos renglones
//! son los de la [`Hoja`]. Es modal: Esc cierra, Ctrl+S guarda.

use crate::informe::Hoja;
use bus::Evento;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{declarar, Aplicacion, Director, Lugar, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Lo que pide la ventana.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaInforme {
    Cerrar,
    /// Guardar la hoja en un archivo (la app pregunta dónde).
    Guardar,
}

/// Las filas de la tabla.
mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    pub const CERRAR: u8 = 2;
    pub const GUARDAR: u8 = 3;
    pub const LISTA: u8 = 4;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = fila::LISTA as usize + 1;
const N: usize = CAMPOS;
const TITULO: &str = "Informe de la simulación";

const FUNCIONES: [&str; 3] = ["cerrar", "guardar", "elegir"];
const CONDICIONES: [&str; 1] = ["hay"];
const TEXTOS: [&str; 0] = [];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([Q64(0), Q64(0), q(960), q(600)]), ""));
    declarar(r.agregar(widget::ETIQUETA, TITULO, CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::BOTON, "Cerrar", CERO, "cerrar"));
    declarar(r.agregar(widget::BOTON, "Guardar hoja…", CERO, "guardar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::LISTA, "", Lugar::En([Q64(0), Q64(0), q(900), q(500)]), "elegir"));
    r
};

/// Los renglones de la lista: los de la hoja.
struct Filas<'h, 'a>(&'h Hoja<'a>);

impl Renglones for Filas<'_, '_> {
    fn texto(&self, _e: u8, k: usize) -> &str {
        self.0.en(k)
    }
}

pub struct VentanaInforme<'a> {
    d: Director<'static, &'a mut [TensorWidget], N, 0>,
    pub teclado: Teclado,
    area: Rect,
    puntero: Point2D,
    renglones: usize,
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

impl<'a> VentanaInforme<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana del informe no se pudo cargar: {t}")
            }
        };
        Self { d, teclado, area: Rect::new(0, 0, 0, 0), puntero: Point2D::new(-1, -1), renglones: 0 }
    }

    /// Abre arriba de todo con los renglones de la hoja.
    pub fn abrir(&mut self, hoja: &Hoja) {
        self.renglones = hoja.len();
        let _ = self.d.poner_cuantos(fila::LISTA, self.renglones, (self.renglones > 0).then_some(0));
        if !self.d.enfocar(fila::LISTA) {
            self.d.sin_foco();
        }
        self.refrescar();
    }

    fn condiciones(&self) -> u128 {
        (self.renglones > 0) as u128
    }

    fn refrescar(&mut self) {
        let e = rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, rustgraph_logica::Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    pub fn rect_boton(&self, guardar: bool) -> Rect {
        let a = self.area;
        if guardar { Rect::new(a.right() as i32 - 162, a.y + 8, 150, 32) } else { Rect::new(a.x + 12, a.y + 8, 110, 32) }
    }

    pub fn rect_lista(&self) -> Rect {
        let a = self.area;
        Rect::new(a.x + 12, a.y + 56, a.w.saturating_sub(24), a.h.saturating_sub(68))
    }

    fn ubicar(&mut self, area: Rect) {
        if area.w == 0 || area.h == 0 || area == self.area {
            return;
        }
        self.area = area;
        let w = ancho_texto_con(TITULO, &Fuente::NEGRITA) as i32;
        for (e, r) in [
            (fila::FONDO, area),
            (fila::TITULO, Rect::new(area.x + (area.w as i32 - w) / 2, area.y + 14, w as u32, Fuente::NEGRITA.alto)),
            (fila::CERRAR, self.rect_boton(false)),
            (fila::GUARDAR, self.rect_boton(true)),
            (fila::LISTA, self.rect_lista()),
        ] {
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// `(redibujar, respuesta)`. Es modal: recibe todos los eventos.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaInforme>) {
        self.ubicar(area);
        match *ev {
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                return (false, None);
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                if k == codigo::ESC {
                    return (true, Some(RespuestaInforme::Cerrar));
                }
                if self.teclado.ctrl && self.teclado.letra(k) == Some('s') {
                    return (true, (self.renglones > 0).then_some(RespuestaInforme::Guardar));
                }
            }
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => self.puntero = p,
            _ => {}
        }
        let antes = self.d.tensor(fila::LISTA).cloned();
        let s = self.d.vuelta(&rustgraph_logica::Entrada::de_evento(ev, self.puntero).con_teclado(self.teclado), self.condiciones());
        let mut respuesta = None;
        for &f in s.funciones() {
            match FUNCIONES.get(f as usize).copied() {
                Some("cerrar") => respuesta = Some(RespuestaInforme::Cerrar),
                Some("guardar") => respuesta = Some(RespuestaInforme::Guardar),
                _ => {}
            }
        }
        self.refrescar();
        let movio = matches!(ev, Evento::MouseMove(_));
        (!movio || antes.as_ref() != self.d.tensor(fila::LISTA) || respuesta.is_some(), respuesta)
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, hoja: &Hoja) {
        self.ubicar(area);
        self.refrescar();
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &[], &Filas(hoja));
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, &'a mut [TensorWidget], N, 0> {
        &self.d
    }
}
