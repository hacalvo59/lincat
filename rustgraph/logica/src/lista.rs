//! La lista: su geometría y sus funciones (los números 37 a 43 del catálogo de Funciones).
//!
//! Las filas son de la app: la lista guarda solo cuántas hay (`poner_cuantos`), cuál está
//! elegida, desde cuál se ve, cuál tiene el puntero y el último clic (para el doble clic). Los
//! textos se dan al dibujar: puede mostrar un millón de filas sin copiar ninguna.

use crate::entrada::{Entrada, Suceso, DOBLE_CLIC_NS};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget, NINGUNO};
use rustgraph_catalogo::aviso;
use rustgraph_teclado::codigo;

/// El alto de cada fila.
pub const ALTO_FILA: i64 = 24;

/// El lugar de la lista, en píxeles.
pub fn area(t: &TensorWidget) -> [i64; 4] {
    t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso())
}

/// Cuántas filas hay.
pub fn cuantas(t: &TensorWidget) -> i64 {
    t.entero(c0::RENGLONES).max(0)
}

/// El alto de cada fila (guardado en Q64).
pub fn alto_fila(t: &TensorWidget) -> i64 {
    t.leer(Dir::c0(c0::ALTO_RENGLON)).piso().max(1)
}

/// Cuántas filas entran a la vista (al menos una).
pub fn visibles(t: &TensorWidget) -> i64 {
    (area(t)[3] / alto_fila(t)).max(1)
}

/// La primera que se ve.
pub fn desde(t: &TensorWidget) -> i64 {
    t.entero_cn(cn::DESDE).max(0)
}

/// La fila que está en (x, y), si hay.
pub fn fila_en(t: &TensorWidget, x: i64, y: i64) -> Option<i64> {
    let [ax, ay, aw, ah] = area(t);
    if !(x >= ax && x < ax + aw && y >= ay && y < ay + ah) {
        return None;
    }
    let f = desde(t) + (y - ay) / alto_fila(t);
    (f < cuantas(t)).then_some(f)
}

fn adentro(t: &TensorWidget, e: &Entrada) -> bool {
    let [ax, ay, aw, ah] = area(t);
    let (x, y) = (e.x.piso(), e.y.piso());
    x >= ax && x < ax + aw && y >= ay && y < ay + ah
}

fn esta(t: &TensorWidget, bit: u128) -> bool {
    t.bits(c0::ESTADO) & bit != 0
}

/// Que la elegida se vea (las teclas): si está arriba, sube; si está abajo, baja lo justo.
pub(crate) fn traer(t: &mut TensorWidget) {
    let e = t.entero(c0::ELEGIDO);
    if e < 0 {
        return;
    }
    let (d, v) = (desde(t), visibles(t));
    if e < d {
        t.poner_entero_cn(cn::DESDE, e);
    } else if e >= d + v {
        t.poner_entero_cn(cn::DESDE, e + 1 - v);
    }
}

/// `MARCAR_FILA`: cuando el puntero se mueve, guarda dónde quedó y marca la fila que está
/// debajo (o ninguna). Al final de la vuelta se vuelve a marcar ([`no_correr_de_mas`]), por si
/// las filas se corrieron debajo del puntero.
pub(crate) fn marcar_fila(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso == Suceso::Movio {
        t.poner_entero_cn(cn::PUNTERO_X, e.x.piso());
        t.poner_entero_cn(cn::PUNTERO_Y, e.y.piso());
        remarcar(t);
    }
}

/// Marca la fila que está debajo de donde quedó el puntero.
fn remarcar(t: &mut TensorWidget) {
    let f = fila_en(t, t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y)).unwrap_or(NINGUNO);
    t.poner_entero(c0::MARCADO, f);
}

/// `ENFOCAR_CON_CLIC`: un clic adentro le da el foco; uno afuera se lo saca.
pub(crate) fn enfocar_con_clic(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso == Suceso::Clic {
        let si = t.visible() && adentro(t, e);
        t.con_bits(c0::ESTADO, estado::FOCO, si);
    }
}

/// `ELEGIR_FILA`: un clic en una fila la elige y avisa «tocado». Si es el segundo clic en la
/// misma fila en menos de [`DOBLE_CLIC_NS`], avisa «abrir» (y olvida el clic, para que un
/// tercero no sea otro doble).
pub(crate) fn elegir_fila(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::Clic) {
        return;
    }
    let Some(f) = fila_en(t, e.x.piso(), e.y.piso()) else { return };
    t.poner_entero(c0::ELEGIDO, f);
    // De un clic (`r.un_clic()`: los resultados de una búsqueda), abre enseguida.
    if t.entero_cn(cn::UN_CLIC) != 0 {
        t.con_bits(c0::AVISO, 1 << aviso::ABRIR, true);
        return;
    }
    let (u, antes) = (t.entero_cn(cn::ULTIMO), t.entero_cn(cn::ULTIMO_NS) as u64);
    if u == f && e.ns.saturating_sub(antes) <= DOBLE_CLIC_NS {
        t.poner_entero_cn(cn::ULTIMO, NINGUNO);
        t.poner_entero_cn(cn::ULTIMO_NS, 0);
        t.con_bits(c0::AVISO, 1 << aviso::ABRIR, true);
        return;
    }
    t.poner_entero_cn(cn::ULTIMO, f);
    t.poner_entero_cn(cn::ULTIMO_NS, e.ns.min(i64::MAX as u64) as i64);
    t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
}

/// `MENU_DE_LA_FILA`: un clic derecho adentro avisa «menú». La fila que está debajo (si hay)
/// queda elegida y va en `PEDIDO`; si no hay, `PEDIDO` es ninguna (el menú de la lista).
pub(crate) fn menu_de_la_fila(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::ClicDerecho && adentro(t, e)) {
        return;
    }
    let f = fila_en(t, e.x.piso(), e.y.piso());
    if let Some(f) = f {
        t.poner_entero(c0::ELEGIDO, f);
    }
    t.poner_entero_cn(cn::PEDIDO, f.unwrap_or(NINGUNO));
    t.con_bits(c0::AVISO, 1 << aviso::MENU, true);
}

/// `CORRER_FILAS_CON_LA_RUEDA`: con el puntero adentro, la rueda corre las filas de a tres,
/// sin pasarse (la última fila queda abajo de todo).
pub(crate) fn correr_filas_con_la_rueda(t: &mut TensorWidget, e: &Entrada) {
    if let Suceso::Rueda(d) = e.suceso {
        if t.visible() && adentro(t, e) {
            let max = (cuantas(t) - visibles(t)).max(0);
            t.poner_entero_cn(cn::DESDE, (desde(t) - 3 * d as i64).clamp(0, max));
        }
    }
}

/// `ELEGIR_FILA_CON_TECLAS`: con el foco y alguna fila, la flecha de abajo elige la que sigue
/// (sin nada elegido, la primera), la de arriba la anterior, Inicio la primera, Fin la última,
/// Av Pág y Re Pág una vista más abajo o más arriba; la trae a la vista y avisa «tocado». Enter,
/// con una elegida, avisa «abrir». Las toma.
pub(crate) fn elegir_fila_con_teclas(t: &mut TensorWidget, e: &Entrada) {
    let n = cuantas(t);
    let Suceso::Tecla(k) = e.suceso else { return };
    if !(t.visible() && esta(t, estado::FOCO)) || n == 0 {
        return;
    }
    let v = visibles(t);
    let el = t.entero(c0::ELEGIDO);
    let hay = el >= 0;
    let nueva = match k {
        codigo::ENTER | codigo::KP_ENTER if hay => {
            t.con_bits(c0::AVISO, 1 << aviso::ABRIR, true);
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
            return;
        }
        codigo::ABAJO if !hay => 0,
        codigo::INICIO => 0,
        codigo::FIN => n - 1,
        codigo::ABAJO => (el + 1).min(n - 1),
        codigo::ARRIBA if hay => (el - 1).max(0),
        codigo::AV_PAG => (el.max(0) + v).min(n - 1),
        codigo::RE_PAG => (el.max(0) - v).max(0),
        _ => return,
    };
    t.poner_entero(c0::ELEGIDO, nueva);
    traer(t);
    t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
    t.con_bits(c0::ESTADO, estado::TOMADO, true);
}

/// `NO_CORRER_DE_MAS`: la primera que se ve nunca pasa de la que deja la última abajo de todo
/// (si la lista se achica, vuelve). Después vuelve a marcar la fila que quedó bajo el puntero.
pub(crate) fn no_correr_de_mas(t: &mut TensorWidget, _e: &Entrada) {
    ajustar(t);
    remarcar(t);
}

/// Que la primera que se ve no pase de la que deja la última abajo de todo.
pub(crate) fn ajustar(t: &mut TensorWidget) {
    let max = (cuantas(t) - visibles(t)).max(0);
    if desde(t) > max {
        t.poner_entero_cn(cn::DESDE, max);
    }
}
