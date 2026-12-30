//! La hoja de los parámetros de corte del tallado. El relieve: desbaste por niveles o acabado en
//! filas, la dirección de las filas, el paso lateral y el sobremetal del desbaste. El tallado en
//! V: el paso lateral de las vueltas del fondo plano.

use super::hoja::{chico, desplegable, etiqueta, linea, Hoja};
use super::VentanaOperacion;
use cam_biblioteca::proceso::TipoOperacion;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 13;

pub(super) mod fila {
    pub const ESTRATEGIA_NOMBRE: u8 = 0;
    pub const ESTRATEGIA: u8 = 1;
    pub const DIRECCION_NOMBRE: u8 = 2;
    pub const DIRECCION: u8 = 3;
    /// Los dos campos: (nombre, campo, ayuda) desde aquí.
    pub const CAMPOS: u8 = 4;
    pub const NOTA: u8 = 10;
    /// El tallado en V: la ayuda del paso lateral y su nota.
    pub const AYUDA_V: u8 = 11;
    pub const NOTA_V: u8 = 12;
}

/// Paso lateral (2) y sobremetal (3): los campos de la operación.
pub(super) const CAMPOS_HOJA: [(usize, u8); 2] = [(2, fila::CAMPOS + 1), (3, fila::CAMPOS + 4)];

const FUNCIONES: [&str; 2] = ["estrategia_relieve", "direccion_relieve"];
const ESTRATEGIAS: [&str; 3] = ["Desbaste por niveles", "Acabado en filas", "Desbaste por el tensor"];
const DIRECCIONES: [&str; 2] = ["Filas a lo largo de X", "Filas a lo largo de Y"];
const CAMPOS: [(&str, &str); 2] = [
    ("Paso lateral (mm)", "entre filas; 0 = la mitad del diámetro (desbaste) o un décimo (acabado)"),
    ("Sobremetal (mm)", "lo que deja el desbaste sobre el relieve para el acabado"),
];
const NOTA: &str = "Talla el relieve de la cara (Tallado → Relieve en el diseño). La profundidad es la del fondo del relieve.";
const AYUDA_V: &str = "entre vueltas del fondo plano; 0 = un décimo del diámetro";
const NOTA_V: &str = "La fresa en V sigue el medio de los contornos cerrados de la capa. La profundidad es el tope: más ancho, queda fondo plano.";
const CONDICIONES: [&str; 2] = ["relieve", "en_v"];

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Estrategia", variante::TENUE, "relieve") == fila::ESTRATEGIA_NOMBRE);
    assert!(desplegable(&mut r, "Estrategia", "estrategia_relieve", "relieve") == fila::ESTRATEGIA);
    assert!(etiqueta(&mut r, "Dirección", variante::TENUE, "relieve") == fila::DIRECCION_NOMBRE);
    assert!(desplegable(&mut r, "Dirección", "direccion_relieve", "relieve") == fila::DIRECCION);
    // El paso lateral (de los dos); su ayuda y el sobremetal, del relieve.
    let mut k = 0;
    while k < CAMPOS.len() {
        let ver = if k == 0 { "" } else { "relieve" };
        assert!(etiqueta(&mut r, CAMPOS[k].0, variante::TENUE, ver) == fila::CAMPOS + 3 * k as u8);
        assert!(linea(&mut r, ver) == fila::CAMPOS + 3 * k as u8 + 1);
        assert!(etiqueta(&mut r, CAMPOS[k].1, variante::TENUE, "relieve") == fila::CAMPOS + 3 * k as u8 + 2);
        k += 1;
    }
    assert!(etiqueta(&mut r, NOTA, variante::TENUE, "relieve") == fila::NOTA);
    assert!(etiqueta(&mut r, AYUDA_V, variante::TENUE, "en_v") == fila::AYUDA_V);
    assert!(etiqueta(&mut r, NOTA_V, variante::TENUE, "en_v") == fila::NOTA_V);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &[], tensores, "relieve")
}

/// Relieve (bit 0) o tallado en V (bit 1).
pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    match v.op().op.tipo {
        TipoOperacion::Relieve => 1,
        TipoOperacion::TalladoV => 2,
        _ => 0,
    }
}

/// El desplegable de la dirección, debajo de la estrategia.
pub(super) fn rect_direccion(v: &VentanaOperacion) -> Rect {
    let e = v.rect_estrategia();
    Rect::new(e.x, e.y + 46, e.w, e.h)
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let x = v.x_derecha();
    let e = v.rect_estrategia();
    let d = rect_direccion(v);
    let mut l = [(fila::ESTRATEGIA_NOMBRE, chico(x, e.y + 6, "Estrategia")); N];
    l[1] = (fila::ESTRATEGIA, e);
    l[2] = (fila::DIRECCION_NOMBRE, chico(x, d.y + 6, "Dirección"));
    l[3] = (fila::DIRECCION, d);
    for (k, (nombre, ayuda)) in CAMPOS.iter().enumerate() {
        let r = v.rect_campo_texto(2 + k);
        let f = fila::CAMPOS + 3 * k as u8;
        l[4 + 3 * k] = (f, chico(x, r.y + 6, nombre));
        l[5 + 3 * k] = (f + 1, r);
        l[6 + 3 * k] = (f + 2, chico(r.right() as i32 + 12, r.y + 6, ayuda));
    }
    l[10] = (fila::NOTA, chico(x, v.rect_campo_texto(3).y + 46 + 6, NOTA));
    let p = v.rect_campo_texto(2);
    l[11] = (fila::AYUDA_V, chico(p.right() as i32 + 12, p.y + 6, AYUDA_V));
    l[12] = (fila::NOTA_V, chico(x, p.y + 46 + 6, NOTA_V));
    l
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        match e {
            fila::ESTRATEGIA => ESTRATEGIAS.get(k).copied().unwrap_or(""),
            fila::DIRECCION => DIRECCIONES.get(k).copied().unwrap_or(""),
            _ => "",
        }
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let r = v.op().op.relieve;
    v.relieve.elegir(fila::ESTRATEGIA, ESTRATEGIAS.len(), if r.tensor && !r.acabado { 2 } else { r.acabado as usize });
    v.relieve.elegir(fila::DIRECCION, DIRECCIONES.len(), r.en_y as usize);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    match nombre {
        "estrategia_relieve" => {
            let k = v.relieve.indice(fila::ESTRATEGIA);
            let r = &mut v.op_mut().op.relieve;
            (r.acabado, r.tensor) = (k == 1, k == 2);
            true
        }
        "direccion_relieve" => {
            let si = v.relieve.indice(fila::DIRECCION) == 1;
            v.op_mut().op.relieve.en_y = si;
            true
        }
        _ => false,
    }
}
