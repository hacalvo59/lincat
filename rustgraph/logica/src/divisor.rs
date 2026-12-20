//! El divisor: su geometría y su función (el número 56 del catálogo de Funciones).
//!
//! Su lugar es el área que reparte entre dos zonas; su valor, el tamaño de la primera (en
//! píxeles). Entre las dos va la raya, de [`GROSOR`] píxeles, que se arrastra. Con la variante
//! `HORIZONTAL` la raya va acostada y las zonas quedan una arriba de la otra; sin ella, lado a
//! lado. El mínimo de su rango es lo menos que puede medir cada zona; el máximo, lo más que
//! puede medir la primera (si el área da para tanto).

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, capa, variante};

/// El grosor de la raya (su zona sensible).
pub const GROSOR: i64 = 6;

/// ¿Está acostado (una zona arriba de la otra)?
pub const fn horizontal(t: &TensorWidget) -> bool {
    t.variante(capa::CONTENIDO) == variante::HORIZONTAL
}

/// Su lugar, en píxeles.
pub fn lugar(t: &TensorWidget) -> [i64; 4] {
    t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso())
}

/// El tamaño de la primera zona, dentro de lo que permite el área: ninguna zona más chica que
/// el mínimo, y la primera no más grande que el máximo (si el área no da, lo que entre).
pub fn posicion(t: &TensorWidget) -> i64 {
    let l = lugar(t);
    let total = if horizontal(t) { l[3] } else { l[2] };
    let (min, max_pedido) = t.rango();
    let min = min.piso().max(0);
    let max = (total - min - GROSOR).max(0).min(max_pedido.piso().max(0));
    t.valor().piso().clamp(min.min(max), max)
}

/// Las tres partes: la primera zona, la raya y la segunda zona.
pub fn partes(t: &TensorWidget) -> [[i64; 4]; 3] {
    let [x, y, w, h] = lugar(t);
    let p = posicion(t);
    if horizontal(t) {
        [[x, y, w, p], [x, y + p, w, GROSOR], [x, y + p + GROSOR, w, (h - p - GROSOR).max(0)]]
    } else {
        [[x, y, p, h], [x + p, y, GROSOR, h], [x + p + GROSOR, y, (w - p - GROSOR).max(0), h]]
    }
}

/// ¿Se está arrastrando?
pub const fn arrastrando(t: &TensorWidget) -> bool {
    t.bits(c0::ESTADO) & estado::ARRASTRANDO != 0
}

fn poner_posicion(t: &mut TensorWidget, p: i64) {
    assert!(t.escribir(Dir::nueva(capa::CONTENIDO, cn::VALOR), Q64::de_entero(p)), "la casilla existe");
}

/// `ARRASTRAR_EL_DIVISOR`: a la vista. Primero deja la posición dentro de lo que permite el
/// área (si el área cambió). Un clic en la raya la toma (y guarda en `X0` dónde se la tomó);
/// moverse con ella tomada la lleva y, si cambió, avisa «cambiado»; soltar la deja. Solo esos
/// sucesos son suyos: los demás, a lo de abajo.
pub(crate) fn arrastrar_el_divisor(t: &mut TensorWidget, e: &Entrada) {
    t.con_bits(c0::ESTADO, estado::TOMADO, false);
    if !t.visible() {
        return;
    }
    let p = posicion(t);
    poner_posicion(t, p);
    let l = lugar(t);
    let coord = if horizontal(t) { e.y.piso() - l[1] } else { e.x.piso() - l[0] };
    let raya = partes(t)[1];
    let (x, y) = (e.x.piso(), e.y.piso());
    match e.suceso {
        Suceso::Clic if x >= raya[0] && x < raya[0] + raya[2] && y >= raya[1] && y < raya[1] + raya[3] => {
            t.con_bits(c0::ESTADO, estado::ARRASTRANDO, true);
            t.poner_entero_cn(cn::X0, coord - p);
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        Suceso::Movio if arrastrando(t) => {
            poner_posicion(t, (coord - t.entero_cn(cn::X0)).max(0));
            let nueva = posicion(t);
            poner_posicion(t, nueva);
            if nueva != p {
                t.con_bits(c0::AVISO, 1 << aviso::CAMBIADO, true);
            }
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        Suceso::Suelto if arrastrando(t) => {
            t.con_bits(c0::ESTADO, estado::ARRASTRANDO, false);
            t.con_bits(c0::ESTADO, estado::TOMADO, true);
        }
        _ => {}
    }
}
