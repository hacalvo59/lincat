//! El panel de la izquierda del diseño, del catálogo: el fondo y el borde que se agarra para
//! ensancharlo, las pestañas (Árbol, Propiedades, Trayectorias), el árbol de la pieza y, abajo,
//! la capa para lo nuevo (con sus dos flechitas).
//!
//! ```text
//!  [Árbol][Propiedades][Trayectorias] ┃
//!  ▣ Pieza1                           ┃
//!     ✎ Croquis1 (Superior)           ┃  ← el borde: se enciende con el puntero cerca
//!     ⬚ Extruir1                 6 mm ┃
//!  ─────────────────────────────────  ┃
//!  [<]       Capa: CONTORNO       [>] ┃
//! ```
//!
//! Este módulo es la tabla y su director. Dónde va cada fila (la capa 0), qué filas tiene el
//! árbol y qué se cumple lo dice el diseño; lo que pide cada clic vuelve como un [`Pedido`]. Las
//! propiedades de un comando se dibujan encima, en el cuerpo del panel.

use super::Fila;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, capa, icono, variante, widget};
use rustgraph_interfaz::arbol::Marca;
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::arbol::FilaArbol;
use rustgraph_logica::lista as li;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};

/// Las filas de la tabla.
pub(super) mod fila {
    pub const FONDO: u8 = 0;
    pub const BORDE: u8 = 1;
    pub const CABECERA: u8 = 2;
    pub const ARBOL_PESTANA: u8 = 3;
    pub const PROPIEDADES: u8 = 4;
    pub const TRAYECTORIAS: u8 = 5;
    pub const ARBOL: u8 = 6;
    pub const RAYA: u8 = 7;
    pub const CAPA_ANTERIOR: u8 = 8;
    pub const CAPA: u8 = 9;
    pub const CAPA_SIGUIENTE: u8 = 10;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 11;

/// Las funciones: cada pestaña que se toca, un clic en una fila del árbol y las flechitas de
/// la capa.
static FUNCIONES: [&str; 5] = ["arbol", "trayectorias", "fila", "capa_anterior", "capa_siguiente"];
/// Lo que se cumple (ver [`Condiciones`]).
static CONDICIONES: [&str; 5] = ["ver_arbol", "comando", "trayectorias", "gestor", "agarre"];
const TEXTOS: [&str; 1] = ["capa"];

/// Lo que pide un clic en el panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    PestanaArbol,
    PestanaTrayectorias,
    /// Un clic en la fila `k` del árbol.
    Fila(usize),
    CapaAnterior,
    CapaSiguiente,
}

/// Lo que se cumple en el panel.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Condiciones {
    /// Hay un comando en curso: se ven sus propiedades.
    pub comando: bool,
    /// Se ve el gestor de trayectorias.
    pub trayectorias: bool,
    /// Hay gestor (la pestaña Trayectorias se ve).
    pub gestor: bool,
    /// El borde se está arrastrando, o el puntero está cerca (se enciende).
    pub agarre: bool,
}

impl Condiciones {
    fn bits(self) -> u128 {
        let ver_arbol = !self.comando && !self.trayectorias;
        [ver_arbol, self.comando, self.trayectorias, self.gestor, self.agarre].iter().enumerate().fold(0, |b, (i, &si)| b | (si as u128) << i)
    }
}

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (el diseño la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    // El fondo: la barra sin rayas, del color del fondo.
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
    declarar(r.activo_si("agarre"));
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::HERRAMIENTA, "Árbol", CERO, "arbol"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("ver_arbol"));
    // Propiedades se elige sola, con un comando: no se toca.
    declarar(r.agregar(widget::HERRAMIENTA, "Propiedades", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("comando"));
    declarar(r.si("comando"));
    declarar(r.agregar(widget::HERRAMIENTA, "Trayectorias", CERO, "trayectorias"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("trayectorias"));
    declarar(r.ver("gestor"));
    // Cada clic en una fila es un pedido (no hay carpetas: el árbol lo arma el diseño).
    declarar(r.agregar(widget::ARBOL, "", CERO, "fila"));
    declarar(r.al(aviso::ABRIR, "fila"));
    declarar(r.un_clic());
    declarar(r.ver("ver_arbol"));
    declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "capa_anterior"));
    declarar(r.icono(icono::ATRAS));
    declarar(r.ayuda("Capa anterior para lo nuevo"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("capa"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "capa_siguiente"));
    declarar(r.icono(icono::ADELANTE));
    declarar(r.ayuda("Capa siguiente para lo nuevo"));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Dónde va cada cosa del panel (la capa 0, la calcula el diseño).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lugares {
    pub panel: Rect,
    pub cabecera: Rect,
    pub pestanas: [Rect; 3],
    pub arbol: Rect,
    pub raya: Rect,
    pub capa: Rect,
    pub capa_anterior: Rect,
    pub capa_siguiente: Rect,
}

/// Lo que da el diseño al dibujar: de cada fila del árbol su texto, su ícono, la nota de la
/// derecha y si va resaltada.
pub struct DelArbol<'f> {
    pub filas: &'f [Fila],
    /// Las filas elegidas (la k: la fila k).
    pub activas: &'f [bool],
}

impl Renglones for DelArbol<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { self.filas.get(k).map_or("", |f| f.texto.como_str()) } else { "" }
    }
    fn marca(&self, _e: u8, _k: usize) -> Marca {
        Marca::NINGUNA
    }
    fn resaltada(&self, e: u8, k: usize) -> bool {
        e == fila::ARBOL && self.activas.get(k).copied().unwrap_or(false)
    }
    fn icono_de_la_app(&self, e: u8, _k: usize) -> bool {
        e == fila::ARBOL
    }
    fn nota(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { self.filas.get(k).map_or("", |f| f.extra.como_str()) } else { "" }
    }
    fn dibujar_icono(&self, e: u8, k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        if let Some(f) = self.filas.get(k).filter(|_| e == fila::ARBOL) {
            f.icono.dibujar(s, cx, cy, lado, base, acento);
        }
    }
}

pub struct PanelDiseno<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    lugares: Option<Lugares>,
}

impl<'a> PanelDiseno<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el panel del diseño no se pudo cargar: {t}")
            }
        };
        // El fondo, sin la raya de abajo de la barra.
        let sin_raya = d.encender(fila::FONDO, capa::BORDE, false);
        debug_assert!(sin_raya, "el fondo tiene borde");
        Self { d, lugares: None }
    }

    /// La capa 0 de cada fila. Solo si cambió.
    pub fn ubicar(&mut self, l: Lugares) {
        if self.lugares == Some(l) {
            return;
        }
        self.lugares = Some(l);
        let p = l.panel;
        let _ = self.d.poner_lugar(fila::FONDO, lugar(p));
        // El borde: la raya de pie en la última columna del panel (de punta a punta).
        let _ = self.d.poner_lugar(fila::BORDE, lugar(Rect::new(p.right() as i32 - 7, p.y - 6, 12, p.h + 12)));
        let _ = self.d.poner_lugar(fila::CABECERA, lugar(l.cabecera));
        for (k, e) in [fila::ARBOL_PESTANA, fila::PROPIEDADES, fila::TRAYECTORIAS].into_iter().enumerate() {
            let _ = self.d.poner_lugar(e, lugar(l.pestanas[k]));
        }
        let _ = self.d.poner_lugar(fila::ARBOL, lugar(l.arbol));
        let _ = self.d.poner_lugar(fila::RAYA, lugar(l.raya));
        let _ = self.d.poner_lugar(fila::CAPA_ANTERIOR, lugar(l.capa_anterior));
        let _ = self.d.poner_lugar(fila::CAPA_SIGUIENTE, lugar(l.capa_siguiente));
    }

    /// Las filas del árbol (su nivel; ninguna es carpeta). El árbol queda sin elegida: lo
    /// elegido lo lleva el diseño.
    pub fn poner_filas(&mut self, niveles: &[u8]) {
        let mut filas = [FilaArbol::nueva(0, false, false); rustgraph_logica::arbol::MAX_FILAS];
        let n = niveles.len().min(filas.len());
        for (f, &nivel) in filas.iter_mut().zip(niveles) {
            *f = FilaArbol::nueva(nivel.min(rustgraph_logica::arbol::MAX_NIVEL), false, false);
        }
        // Son a lo sumo MAX_FILAS, sin pasarse del nivel, y la fila es un árbol: no falla.
        let r = self.d.poner_filas(fila::ARBOL, &filas[..n], None);
        debug_assert!(r.is_ok(), "las filas entran en el árbol");
    }

    /// Lo que se ve: encima, hundida, la marcada del árbol y desde dónde se ve (para pedir
    /// dibujar solo si cambió).
    fn foto(&self) -> u64 {
        let visto = estado::ENCIMA | estado::PRESIONADO;
        (0..TENSORES as u8).fold(0u64, |h, e| {
            let b = self.d.tensor(e).map_or(0, |t| (t.bits(c0::ESTADO) & visto) as u64 ^ (t.entero(c0::MARCADO) as u64) << 8 ^ (li::desde(t) as u64) << 32);
            h.rotate_left(5) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        })
    }

    /// Una vuelta con `entrada` y lo que se cumple. Devuelve (cambió lo que se ve, lo que se
    /// pidió).
    pub fn vuelta(&mut self, entrada: &Entrada, c: Condiciones) -> (bool, Option<Pedido>) {
        let antes = self.foto();
        let s = self.d.vuelta(entrada, c.bits());
        let mut pedido = None;
        for &f in s.funciones() {
            pedido = match f {
                0 => Some(Pedido::PestanaArbol),
                1 => Some(Pedido::PestanaTrayectorias),
                2 => self.d.elegido(fila::ARBOL).map(Pedido::Fila),
                3 => Some(Pedido::CapaAnterior),
                _ => Some(Pedido::CapaSiguiente),
            };
        }
        (antes != self.foto() || pedido.is_some(), pedido)
    }

    /// La primera fila del árbol que se ve y cuántas entran.
    pub fn desde_y_visibles(&self) -> (usize, usize) {
        self.d.tensor(fila::ARBOL).map_or((0, 0), |t| (li::desde(t) as usize, li::visibles(t) as usize))
    }

    /// ¿El punto está sobre algo del panel que atiende el director (una pestaña, el árbol, las
    /// flechitas de la capa)?
    pub fn tiene(&self, p: Point2D) -> bool {
        let l = match self.lugares {
            Some(l) => l,
            None => return false,
        };
        // El árbol, solo si se ve (con un comando, su lugar es de las propiedades).
        let arbol = self.d.tensor(fila::ARBOL).is_some_and(|t| t.visible()) && l.arbol.contains(p);
        l.cabecera.contains(p) || arbol || l.capa_anterior.contains(p) || l.capa_siguiente.contains(p)
    }

    /// Lo dibuja con lo que se cumple ahora (una vuelta quieta con el puntero en `raton`): el
    /// texto de la capa centrado en su lugar, y el árbol con lo que da el diseño.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, c: Condiciones, raton: Point2D, capa: &str, arbol: &DelArbol) {
        self.d.vuelta(&Entrada::en(raton.x as i64, raton.y as i64, rustgraph_logica::Suceso::Nada), c.bits());
        if let Some(l) = self.lugares {
            let f = &rustgraph_texto::Fuente::PEQUENA;
            let w = rustgraph_texto::ancho_texto_con(capa, f) as i32;
            let r = Rect::new(l.capa.centro().x - w / 2, l.capa.centro().y - f.alto as i32 / 2, w as u32, f.alto as u32);
            let _ = self.d.poner_lugar(fila::CAPA, lugar(r));
        }
        dibujar_todos_con(s, p, &self.d, &[capa], arbol);
    }
}
