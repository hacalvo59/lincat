//! La transformación de un widget: su capa 0 (casillas 0 a 7). Mover, girar o escalar un widget
//! cambia solo estas casillas: su dibujo no se repite (lo estira y lo gira el compositor) y lo
//! de alrededor no se entera.
//!
//! - `CENTRO_X`, `CENTRO_Y`: cuánto se corre su centro, en píxeles (cero: donde lo colocó el
//!   director).
//! - `GIRO` (cuatro casillas): el cuaternión del giro, w, x, y, z (en la pantalla vale el giro
//!   alrededor del eje que sale de ella).
//! - `ESCALA`: cuánto se agranda (uno: como es).
//!
//! El ratón se lleva al widget antes de que lo vean sus funciones: el punto de la pantalla se
//! pasa por la transformación inversa, así un botón girado se toca donde se lo ve.

use crate::tensor::{c0, Dir, TensorWidget};
use motor::q64::{Cuaternion, Q64};
use rustgraph_catalogo::capa;

/// El giro guardado (un cuaternión todo en cero, de un tensor sin llenar, es la identidad).
pub fn giro(t: &TensorWidget) -> Cuaternion {
    let c = |k: u8| t.leer(Dir::c0(c0::GIRO + k));
    let q = Cuaternion { w: c(0), x: c(1), y: c(2), z: c(3) };
    if q.w == Q64::CERO && !q.rota() {
        Cuaternion::IDENTIDAD
    } else {
        q
    }
}

/// La escala guardada.
pub fn escala(t: &TensorWidget) -> Q64 {
    t.leer(Dir::c0(c0::ESCALA))
}

/// Cuánto se corre su centro, en píxeles.
pub fn corrimiento(t: &TensorWidget) -> (Q64, Q64) {
    (t.leer(Dir::c0(c0::CENTRO_X)), t.leer(Dir::c0(c0::CENTRO_Y)))
}

/// ¿Gira o se agranda? (Con solo un corrimiento, el dibujo de siempre alcanza: se dibuja
/// corrido.)
pub fn gira_o_escala(t: &TensorWidget) -> bool {
    giro(t).rota() || escala(t) != Q64::UNO
}

/// ¿Tiene alguna transformación?
pub fn transformado(t: &TensorWidget) -> bool {
    let (dx, dy) = corrimiento(t);
    gira_o_escala(t) || dx != Q64::CERO || dy != Q64::CERO
}

/// La parte lineal (2 × 2) en la pantalla: el giro por la escala. [a, b, c, d]: x' = a·x + b·y,
/// y' = c·x + d·y.
pub fn lineal(t: &TensorWidget) -> [Q64; 4] {
    let e = escala(t);
    let g = giro(t);
    if !g.rota() {
        return [e, Q64::CERO, Q64::CERO, e];
    }
    let m = g.matriz();
    [m[0][0] * e, m[0][1] * e, m[1][0] * e, m[1][1] * e]
}

/// Lo que dibuja el widget sin transformar, en píxeles: su lugar y las zonas de sus capas que
/// se salen de él (la lista de una desplegable, la ayuda de un botón de herramientas).
pub fn caja(t: &TensorWidget) -> [i64; 4] {
    let mut c = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    for m in capa::CONTENIDO..capa::RESERVA {
        let z = t.rect(Dir::nueva(m, crate::tensor::cn::ZONA_X)).map(|v| v.piso());
        if z[2] > 0 && z[3] > 0 {
            let (x0, y0) = (c[0].min(z[0]), c[1].min(z[1]));
            let (x1, y1) = ((c[0] + c[2]).max(z[0] + z[2]), (c[1] + c[3]).max(z[1] + z[3]));
            c = [x0, y0, x1 - x0, y1 - y0];
        }
    }
    c
}

/// El centro de la caja sin transformar, en píxeles: la esquina más la mitad entera del ancho y
/// del alto (la misma cuenta que el compositor, así el dibujo y el toque coinciden al píxel).
pub fn centro_propio(t: &TensorWidget) -> (Q64, Q64) {
    let [x, y, w, h] = caja(t);
    (Q64::de_entero(x + w / 2), Q64::de_entero(y + h / 2))
}

/// Dónde se ve su centro en la pantalla: el propio más el corrimiento.
pub fn centro(t: &TensorWidget) -> (Q64, Q64) {
    let (cx, cy) = centro_propio(t);
    let (dx, dy) = corrimiento(t);
    (cx + dx, cy + dy)
}

/// Lleva un punto de la pantalla al widget sin transformar (por la inversa). Si la
/// transformación lo deja de canto (escala cero), el punto queda donde no hay nada.
pub fn al_widget(t: &TensorWidget, x: Q64, y: Q64) -> (Q64, Q64) {
    if !transformado(t) {
        return (x, y);
    }
    let (cx, cy) = centro(t);
    let (px, py) = centro_propio(t);
    let [a, b, c, d] = lineal(t);
    let det = a * d - b * c;
    if det.abs() < Q64::de_fraccion(1, 4096) {
        return (Q64::de_entero(i32::MIN as i64), Q64::de_entero(i32::MIN as i64));
    }
    let (rx, ry) = (x - cx, y - cy);
    (px + (d * rx - b * ry) / det, py + (a * ry - c * rx) / det)
}

/// Guarda la transformación (lo de [`crate::Director::transformar`]).
pub(crate) fn poner(t: &mut TensorWidget, corrimiento: (Q64, Q64), giro: Cuaternion, escala: Q64) {
    let mut poner = |k: u8, v: Q64| assert!(t.escribir(Dir::c0(k), v), "la casilla existe");
    poner(c0::CENTRO_X, corrimiento.0);
    poner(c0::CENTRO_Y, corrimiento.1);
    poner(c0::GIRO, giro.w);
    poner(c0::GIRO + 1, giro.x);
    poner(c0::GIRO + 2, giro.y);
    poner(c0::GIRO + 3, giro.z);
    poner(c0::ESCALA, escala);
}
