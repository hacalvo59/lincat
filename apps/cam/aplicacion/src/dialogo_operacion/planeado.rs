//! La hoja de los parámetros de corte del planeado: la estrategia (zigzag o un sentido), el paso
//! entre filas, el sobrepaso a los costados y la extensión de las filas.

use super::hoja::{chico, desplegable, etiqueta, linea, Hoja};
use super::VentanaOperacion;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 12;

pub(super) mod fila {
    pub const ESTRATEGIA_NOMBRE: u8 = 0;
    pub const ESTRATEGIA: u8 = 1;
    /// Los tres campos: (nombre, campo, ayuda) desde aquí.
    pub const CAMPOS: u8 = 2;
    pub const NOTA: u8 = 11;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 3] = [(38, fila::CAMPOS + 1), (39, fila::CAMPOS + 4), (40, fila::CAMPOS + 7)];

const FUNCIONES: [&str; 1] = ["estrategia_planeado"];
const ESTRATEGIAS: [&str; 2] = ["Zigzag", "Un sentido"];
const CAMPOS: [(&str, &str); 3] = [
    ("Paso entre filas (mm)", "0 = el 75 % del diámetro; no puede pasar el diámetro"),
    ("Sobrepaso a los costados (mm)", "cuánto pasa el filo más allá del borde (0 = medio diámetro)"),
    ("Extensión de las filas (mm)", "cuánto más afuera empieza y termina cada fila (0 = 2 mm)"),
];
const NOTA: &str = "Planea el rectángulo del material entero; baja con la fresa afuera. La profundidad es la de Parámetros de enlace.";

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Estrategia", variante::TENUE, "") == fila::ESTRATEGIA_NOMBRE);
    assert!(desplegable(&mut r, "Estrategia", "estrategia_planeado", "") == fila::ESTRATEGIA);
    let mut k = 0;
    while k < CAMPOS.len() {
        assert!(etiqueta(&mut r, CAMPOS[k].0, variante::TENUE, "") == fila::CAMPOS + 3 * k as u8);
        assert!(linea(&mut r, "") == fila::CAMPOS + 3 * k as u8 + 1);
        assert!(etiqueta(&mut r, CAMPOS[k].1, variante::TENUE, "") == fila::CAMPOS + 3 * k as u8 + 2);
        k += 1;
    }
    assert!(etiqueta(&mut r, NOTA, variante::TENUE, "") == fila::NOTA);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &[], &[], tensores, "planeado")
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let x = v.x_derecha();
    let e = v.rect_estrategia();
    let mut l = [(fila::ESTRATEGIA_NOMBRE, chico(x, e.y + 6, "Estrategia")); N];
    l[1] = (fila::ESTRATEGIA, e);
    for (k, (nombre, ayuda)) in CAMPOS.iter().enumerate() {
        let r = v.rect_campo_texto(38 + k);
        let f = fila::CAMPOS + 3 * k as u8;
        l[2 + 3 * k] = (f, chico(x, r.y + 6, nombre));
        l[3 + 3 * k] = (f + 1, r);
        l[4 + 3 * k] = (f + 2, chico(r.right() as i32 + 12, r.y + 6, ayuda));
    }
    l[11] = (fila::NOTA, chico(x, v.area.y + 164 + 3 * 46 + 6, NOTA));
    l
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::ESTRATEGIA { ESTRATEGIAS.get(k).copied().unwrap_or("") } else { "" }
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let un_sentido = v.op().op.planeado.un_sentido;
    v.planeado.elegir(fila::ESTRATEGIA, ESTRATEGIAS.len(), un_sentido as usize);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    if nombre != "estrategia_planeado" {
        return false;
    }
    let si = v.planeado.indice(fila::ESTRATEGIA) == 1;
    v.op_mut().op.planeado.un_sentido = si;
    true
}
