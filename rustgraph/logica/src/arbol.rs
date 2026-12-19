//! El árbol: sus filas y sus funciones (los números 44 a 46 del catálogo de Funciones; las
//! demás son las de la lista).
//!
//! Los nodos son de la app: ella sabe qué hay en cada carpeta y cómo se llama cada cosa. Al
//! árbol le da solo **las filas que se ven** (las de las carpetas abiertas), en orden, con un
//! byte cada una: su nivel, si es carpeta y si está abierta ([`FilaArbol`],
//! `Director::poner_filas`). Las filas van en la capa Reserva, 16 por casilla, en las casillas
//! 1 a 31: hasta [`MAX_FILAS`]. Con el nivel de cada fila alcanza para saber el padre, el
//! primer hijo y si una carpeta está dentro de otra, sin guardar los nodos.
//!
//! Abrir o cerrar una carpeta lo pide el árbol (aviso «alternar», cuál en `PEDIDO`) y lo hace
//! la app: cambia su carpeta y vuelve a dar las filas. Los textos, los íconos y las marcas se
//! dan al dibujar, como en la lista.

use crate::entrada::{Entrada, Suceso, DOBLE_CLIC_NS};
use crate::lista::{area, cuantas, fila_en, traer};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget, NINGUNO};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, capa};
use rustgraph_teclado::codigo;

/// El alto de cada fila (el de la lista).
pub const ALTO_FILA: i64 = crate::lista::ALTO_FILA;
/// Cuánto se corre cada nivel (y el ancho del triángulo de la carpeta).
pub const SANGRIA: i64 = 16;
/// Las filas que se ven, como mucho: 31 casillas de 16 bytes.
pub const MAX_FILAS: usize = 31 * 16;
/// El nivel más hondo (6 bits).
pub const MAX_NIVEL: u8 = 63;
/// Cuánto hay que correr el puntero apretado para que sea arrastre.
pub const UMBRAL_ARRASTRE: i64 = crate::pestanas::UMBRAL_ARRASTRE;

const CARPETA: u8 = 1 << 6;
const ABIERTA: u8 = 1 << 7;

/// Una fila que se ve: el byte que se guarda en el tensor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FilaArbol {
    /// Cuántas carpetas tiene arriba (0: está en la raíz; hasta [`MAX_NIVEL`]).
    pub nivel: u8,
    /// Es una carpeta (se abre y se cierra).
    pub carpeta: bool,
    /// La carpeta está abierta (sus hijos son las filas que siguen, un nivel más adentro).
    pub abierta: bool,
}

impl FilaArbol {
    pub const fn nueva(nivel: u8, carpeta: bool, abierta: bool) -> Self {
        FilaArbol { nivel, carpeta, abierta }
    }

    /// El byte: nivel en los 6 de abajo, después carpeta y abierta.
    pub const fn byte(self) -> u8 {
        (self.nivel & 0x3F) | if self.carpeta { CARPETA } else { 0 } | if self.abierta { ABIERTA } else { 0 }
    }

    pub const fn de_byte(b: u8) -> Self {
        FilaArbol { nivel: b & 0x3F, carpeta: b & CARPETA != 0, abierta: b & ABIERTA != 0 }
    }
}

const fn casilla_de(k: usize) -> u8 {
    1 + (k / 16) as u8
}

/// La fila `k` (fuera de las que hay: una vacía).
pub fn fila(t: &TensorWidget, k: i64) -> FilaArbol {
    if k < 0 || k >= cuantas(t) || k as usize >= MAX_FILAS {
        return FilaArbol::nueva(0, false, false);
    }
    let k = k as usize;
    let c = t.leer(Dir::nueva(capa::RESERVA, casilla_de(k))).0 as u128;
    FilaArbol::de_byte((c >> (8 * (k % 16))) as u8)
}

/// Pone la fila `k` (de 0 a [`MAX_FILAS`] − 1; el director revisa el tope).
pub(crate) fn poner_fila(t: &mut TensorWidget, k: usize, f: FilaArbol) {
    if k >= MAX_FILAS {
        return;
    }
    let d = Dir::nueva(capa::RESERVA, casilla_de(k));
    let c = t.leer(d).0 as u128;
    let corre = 8 * (k % 16);
    let nuevo = (c & !(0xFFu128 << corre)) | ((f.byte() as u128) << corre);
    assert!(t.escribir(d, Q64(nuevo as i128)), "la casilla existe");
}

/// El padre de la fila `k`: la de arriba más cercana con menos nivel.
pub fn padre(t: &TensorWidget, k: i64) -> Option<i64> {
    let n = fila(t, k).nivel;
    (0..k).rev().find(|&j| fila(t, j).nivel < n)
}

/// El primer hijo de la fila `k`, si es una carpeta abierta y tiene hijos: la que sigue, un
/// nivel más adentro.
pub fn primer_hijo(t: &TensorWidget, k: i64) -> Option<i64> {
    let f = fila(t, k);
    (f.carpeta && f.abierta && k + 1 < cuantas(t) && fila(t, k + 1).nivel == f.nivel + 1).then_some(k + 1)
}

/// ¿Está la fila `a` dentro de la `b` (o es la `b`)? Lo está si todas las de en medio, y ella,
/// tienen más nivel que `b`.
pub fn dentro(t: &TensorWidget, a: i64, b: i64) -> bool {
    if a == b {
        return true;
    }
    let n = fila(t, b).nivel;
    a > b && (b + 1..=a).all(|j| fila(t, j).nivel > n)
}

fn esta(t: &TensorWidget, bit: u128) -> bool {
    t.bits(c0::ESTADO) & bit != 0
}

fn adentro(t: &TensorWidget, x: i64, y: i64) -> bool {
    let [ax, ay, aw, ah] = area(t);
    x >= ax && x < ax + aw && y >= ay && y < ay + ah
}

/// Pide abrir o cerrar la carpeta de la fila `k`.
fn alternar(t: &mut TensorWidget, k: i64) {
    t.poner_entero_cn(cn::PEDIDO, k);
    t.con_bits(c0::AVISO, 1 << aviso::ALTERNAR, true);
}

/// Pide abrir la fila `k`: la carpeta se abre o se cierra; el archivo, «abrir».
fn abrir(t: &mut TensorWidget, k: i64) {
    if fila(t, k).carpeta {
        alternar(t, k);
    } else {
        t.con_bits(c0::AVISO, 1 << aviso::ABRIR, true);
    }
}

/// `TOCAR_NODO`: un clic en una fila. En el triángulo de una carpeta pide abrirla o cerrarla
/// (y no la elige). En el resto la elige, la deja apretada (por si se arrastra) y avisa
/// «tocado»; si el árbol es de un clic, o es el segundo clic en la misma fila en menos de
/// [`DOBLE_CLIC_NS`], la abre (la carpeta, «alternar»; el archivo, «abrir»).
pub(crate) fn tocar_nodo(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::Clic) {
        return;
    }
    let (x, y) = (e.x.piso(), e.y.piso());
    let Some(f) = fila_en(t, x, y) else { return };
    let nd = fila(t, f);
    let x_tri = area(t)[0] + nd.nivel as i64 * SANGRIA;
    if nd.carpeta && x >= x_tri && x < x_tri + SANGRIA {
        alternar(t, f);
        return;
    }
    t.poner_entero(c0::ELEGIDO, f);
    t.poner_entero_cn(cn::APRETADA, f);
    t.poner_entero_cn(cn::X0, x);
    t.poner_entero_cn(cn::Y0, y);
    if t.entero_cn(cn::UN_CLIC) != 0 {
        abrir(t, f);
        return;
    }
    let (u, antes) = (t.entero_cn(cn::ULTIMO), t.entero_cn(cn::ULTIMO_NS) as u64);
    if u == f && e.ns.saturating_sub(antes) <= DOBLE_CLIC_NS {
        t.poner_entero_cn(cn::ULTIMO, NINGUNO);
        t.poner_entero_cn(cn::ULTIMO_NS, 0);
        t.poner_entero_cn(cn::APRETADA, NINGUNO);
        abrir(t, f);
        return;
    }
    t.poner_entero_cn(cn::ULTIMO, f);
    t.poner_entero_cn(cn::ULTIMO_NS, e.ns.min(i64::MAX as u64) as i64);
    t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
}

/// `ARRASTRAR_NODO`: con una fila apretada, correr el puntero más de [`UMBRAL_ARRASTRE`]
/// píxeles empieza a arrastrar. Al soltar: sobre una carpeta que no sea ella ni esté dentro de
/// ella, avisa «movido» (cuál en `DE`, sobre cuál en `PEDIDO`); fuera del árbol, «afuera»
/// (cuál en `DE`, dónde en `PUNTERO_X` y `PUNTERO_Y`). Mover el nodo lo hace la app. Al soltar
/// se olvida lo apretado.
pub(crate) fn arrastrar_nodo(t: &mut TensorWidget, e: &Entrada) {
    let apretada = t.entero_cn(cn::APRETADA);
    let (x, y) = (e.x.piso(), e.y.piso());
    match e.suceso {
        Suceso::Movio if apretada >= 0 => {
            if (x - t.entero_cn(cn::X0)).abs() > UMBRAL_ARRASTRE || (y - t.entero_cn(cn::Y0)).abs() > UMBRAL_ARRASTRE {
                t.con_bits(c0::ESTADO, estado::ARRASTRANDO, true);
            }
        }
        Suceso::Suelto => {
            let arrastraba = esta(t, estado::ARRASTRANDO);
            t.poner_entero_cn(cn::APRETADA, NINGUNO);
            t.con_bits(c0::ESTADO, estado::ARRASTRANDO, false);
            if apretada < 0 || !arrastraba {
                return;
            }
            if !adentro(t, x, y) {
                t.poner_entero_cn(cn::DE, apretada);
                t.poner_entero_cn(cn::PUNTERO_X, x);
                t.poner_entero_cn(cn::PUNTERO_Y, y);
                t.con_bits(c0::AVISO, 1 << aviso::AFUERA, true);
                return;
            }
            match fila_en(t, x, y) {
                Some(sobre) if fila(t, sobre).carpeta && !dentro(t, sobre, apretada) => {
                    t.poner_entero_cn(cn::DE, apretada);
                    t.poner_entero_cn(cn::PEDIDO, sobre);
                    t.con_bits(c0::AVISO, 1 << aviso::MOVIDO, true);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// `ELEGIR_NODO_CON_TECLAS`: con el foco y alguna fila, la flecha de abajo elige la que sigue
/// (sin nada elegido, la primera), la de arriba la anterior, Inicio la primera y Fin la
/// última. Con una elegida: la derecha abre la carpeta cerrada o baja a su primer hijo; la
/// izquierda cierra la carpeta abierta o sube al padre; Enter abre (la carpeta, «alternar»; el
/// archivo, «abrir»). Las que hacen algo se toman. Después de cualquier tecla, la elegida se
/// trae a la vista.
pub(crate) fn elegir_nodo_con_teclas(t: &mut TensorWidget, e: &Entrada) {
    let Suceso::Tecla(k) = e.suceso else { return };
    if !(t.visible() && esta(t, estado::FOCO)) {
        return;
    }
    let n = cuantas(t);
    let el = t.entero(c0::ELEGIDO);
    let hay = el >= 0 && el < n;
    let ir = |t: &mut TensorWidget, f: i64| {
        t.poner_entero(c0::ELEGIDO, f);
        t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    };
    let hizo = if n == 0 {
        false
    } else {
        let nd = fila(t, el);
        match k {
            codigo::ABAJO if !hay => {
                ir(t, 0);
                true
            }
            codigo::INICIO => {
                ir(t, 0);
                true
            }
            codigo::FIN => {
                ir(t, n - 1);
                true
            }
            codigo::ABAJO => {
                ir(t, (el + 1).min(n - 1));
                true
            }
            codigo::ARRIBA if hay => {
                ir(t, (el - 1).max(0));
                true
            }
            codigo::DERECHA if hay && nd.carpeta && !nd.abierta => {
                alternar(t, el);
                true
            }
            codigo::DERECHA if hay => match primer_hijo(t, el) {
                Some(h) => {
                    ir(t, h);
                    true
                }
                None => false,
            },
            codigo::IZQUIERDA if hay && nd.carpeta && nd.abierta => {
                alternar(t, el);
                true
            }
            codigo::IZQUIERDA if hay => match padre(t, el) {
                Some(p) => {
                    ir(t, p);
                    true
                }
                None => false,
            },
            codigo::ENTER | codigo::KP_ENTER if hay => {
                abrir(t, el);
                true
            }
            _ => false,
        }
    };
    if hizo {
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
    }
    traer(t);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// proyecto/ (src/ (main.rs, lib.rs), Cargo.toml), todo abierto.
    fn ejemplo() -> TensorWidget {
        let mut t = TensorWidget::nuevo();
        let filas = [FilaArbol::nueva(0, true, true), FilaArbol::nueva(1, true, true), FilaArbol::nueva(2, false, false), FilaArbol::nueva(2, false, false), FilaArbol::nueva(1, false, false)];
        t.poner_entero(c0::RENGLONES, filas.len() as i64);
        for (k, f) in filas.iter().enumerate() {
            poner_fila(&mut t, k, *f);
        }
        t
    }

    #[test]
    fn el_nivel_alcanza_para_el_padre_el_hijo_y_lo_de_adentro() {
        let t = ejemplo();
        assert_eq!(fila(&t, 1), FilaArbol::nueva(1, true, true));
        assert_eq!((padre(&t, 0), padre(&t, 3), padre(&t, 4)), (None, Some(1), Some(0)));
        assert_eq!((primer_hijo(&t, 0), primer_hijo(&t, 1), primer_hijo(&t, 2)), (Some(1), Some(2), None));
        assert!(dentro(&t, 3, 1) && dentro(&t, 3, 0) && dentro(&t, 1, 1));
        assert!(!dentro(&t, 4, 1) && !dentro(&t, 0, 1) && !dentro(&t, 2, 3));
        // Fuera de las que hay: vacía.
        assert_eq!(fila(&t, 9), FilaArbol::nueva(0, false, false));
        // El byte va y vuelve.
        for b in [0u8, 0x3F, 0x40, 0x80, 0xC5] {
            assert_eq!(FilaArbol::de_byte(b).byte(), b);
        }
    }

    #[test]
    fn las_filas_llenan_la_reserva_sin_pisarse() {
        let mut t = TensorWidget::nuevo();
        t.poner_entero(c0::RENGLONES, MAX_FILAS as i64);
        for k in 0..MAX_FILAS {
            poner_fila(&mut t, k, FilaArbol::nueva((k % 64) as u8, k % 3 == 0, k % 5 == 0));
        }
        for k in 0..MAX_FILAS {
            assert_eq!(fila(&t, k as i64), FilaArbol::nueva((k % 64) as u8, k % 3 == 0, k % 5 == 0), "fila {k}");
        }
        // La casilla 0 de la Reserva (su variante) queda como estaba.
        assert_eq!(t.leer(Dir::nueva(capa::RESERVA, 0)), Q64(0));
    }
}
