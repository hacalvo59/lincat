//! Los carteles de una vista, del catálogo: lo que espera el comando («Sketch: clic en una cara
//! del material») y la indicación de la ventana de acercar, arriba al centro, en el acento; y
//! abajo, en rojo, lo que anda mal (en el lienzo del diseño, por qué la pieza quedó a medias; en
//! la vista del programa, el error del G-code). Los usan el diseño y la vista del programa.
//!
//! ```text
//!  ┌──────────────────────────────────────────────┐
//!  │      ╭───────────────────────────────╮       │
//!  │      │ Cortar adentro: clic adentro… │       │  ← el pedido (o la ventana)
//!  │      ╰───────────────────────────────╯       │
//!  │                                              │
//!  │ ╭──────────────────────────────────────────╮ │
//!  │ │ Un maquinado quedó sin contorno          │ │  ← lo que anda mal (rojo)
//!  │ ╰──────────────────────────────────────────╯ │
//!  └──────────────────────────────────────────────┘
//! ```
//!
//! Cada uno es una etiqueta del catálogo con la variante cartel. Los textos los da la vista al
//! dibujar; el módulo pone dónde va cada uno (el ancho del texto más sus márgenes). No toman el
//! ratón: la vista sigue recibiendo todo.

use componentes::vista::INDICACION_VENTANA;
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::{dibujar_widgets_con, Renglones, MARGEN_CARTEL};
use rustgraph_interfaz::arbol::Marca;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Las filas de la tabla.
pub(crate) mod fila {
    pub const PEDIDO: u8 = 0;
    pub const VENTANA: u8 = 1;
    pub const ROJO: u8 = 2;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 3;

static CONDICIONES: [&str; 3] = ["pedido", "ventana", "rojo"];
const TEXTOS: [&str; 2] = ["pedido", "rojo"];

/// El alto de cada cartel.
const ALTO: u32 = 34;

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("pedido"));
    declarar(r.variante(variante::CARTEL));
    declarar(r.ver("pedido"));
    declarar(r.agregar(widget::ETIQUETA, INDICACION_VENTANA, CERO, ""));
    declarar(r.variante(variante::CARTEL));
    declarar(r.ver("ventana"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("rojo"));
    declarar(r.variante(variante::CARTEL));
    declarar(r.ver("rojo"));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// El rojo del cartel de abajo (el resto, del acento).
struct Colores(Rgb);

impl Renglones for Colores {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn marca(&self, _e: u8, _k: usize) -> Marca {
        Marca::NINGUNA
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (e == fila::ROJO).then_some(self.0)
    }
}

/// Los carteles y su director.
pub struct Carteles<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
}

impl<'a> Carteles<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &[], condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => Self { d },
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("los carteles de la vista no se pudieron cargar: {t}")
            }
        }
    }

    /// Dibuja en el `lienzo` los que van: el `pedido` del comando, la indicación de la `ventana`
    /// de acercar y, abajo en `rojo`, lo que anda mal (la pieza a medias, el error del G-code).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, lienzo: Rect, pedido: Option<&str>, ventana: bool, rojo: Option<&str>) {
        let f = &Fuente::NEGRITA;
        // Arriba al centro, debajo de la barra flotante de la vista.
        let arriba = |t: &str| {
            let w = ancho_texto_con(t, f) + 2 * MARGEN_CARTEL as u32;
            Rect::new(lienzo.x + (lienzo.w as i32 - w as i32) / 2, lienzo.y + 56, w, ALTO)
        };
        if let Some(t) = pedido {
            let _ = self.d.poner_lugar(fila::PEDIDO, lugar(arriba(t)));
        }
        if ventana {
            let _ = self.d.poner_lugar(fila::VENTANA, lugar(arriba(INDICACION_VENTANA)));
        }
        // Abajo, a lo ancho.
        let abajo = Rect::new(lienzo.x + 8, lienzo.bottom() as i32 - 78, lienzo.w.saturating_sub(16), ALTO);
        let _ = self.d.poner_lugar(fila::ROJO, lugar(abajo));
        let cond = pedido.is_some() as u128 | (ventana as u128) << 1 | (rojo.is_some() as u128) << 2;
        self.d.vuelta(&Entrada::en(0, 0, rustgraph_logica::Suceso::Nada), cond);
        let textos = [pedido.unwrap_or(""), rojo.unwrap_or("")];
        dibujar_widgets_con(&s.con_recorte(lienzo), p, &self.d, &textos, &Colores(p.destructivo));
    }
}
