//! El globo de ayuda: su función (el número 57 del catálogo de Funciones).
//!
//! Su lugar es lo que explica (un botón, una zona); su texto, su etiqueta. Aparece cuando el
//! puntero se queda quieto [`REPOSO_NS`] sobre su lugar y se va cuando se mueve. No toma ningún
//! suceso: lo de abajo sigue viendo el ratón. El momento lo trae la entrada de cada vuelta.

use crate::entrada::Entrada;
use crate::tensor::{c0, cn, estado, Dir, TensorWidget};

/// Lo que tiene que quedarse quieto el puntero para que aparezca.
pub const REPOSO_NS: u64 = 600_000_000;

/// Dónde quedó el puntero (desde ahí se dibuja).
pub fn punto(t: &TensorWidget) -> (i64, i64) {
    (t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y))
}

/// `MOSTRAR_AL_QUEDARSE_QUIETO`: cuando el puntero se mueve a otro punto, guarda el punto y el
/// momento; en cada vuelta, queda abierto (`ABIERTO`) si el puntero está sobre su lugar desde
/// hace [`REPOSO_NS`] o más.
pub(crate) fn mostrar_al_quedarse_quieto(t: &mut TensorWidget, e: &Entrada) {
    let (x, y) = (e.x.piso(), e.y.piso());
    if e.suceso.de_raton() && (x, y) != punto(t) {
        t.poner_entero_cn(cn::PUNTERO_X, x);
        t.poner_entero_cn(cn::PUNTERO_Y, y);
        t.poner_entero_cn(cn::ULTIMO_NS, e.ns.min(i64::MAX as u64) as i64);
    }
    let (px, py) = punto(t);
    let [lx, ly, lw, lh] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let sobre = px >= lx && px < lx + lw && py >= ly && py < ly + lh;
    let desde = t.entero_cn(cn::ULTIMO_NS).max(0) as u64;
    let quieto = sobre && e.ns.saturating_sub(desde) >= REPOSO_NS;
    t.con_bits(c0::ESTADO, estado::ABIERTO, t.visible() && quieto);
}
