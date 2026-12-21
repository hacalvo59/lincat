//! La hoja de los parámetros de enlace: las cinco alturas (despeje, que se puede apagar; retiro;
//! plano de avance; tope del material; profundidad), cada una con su valor y su modo (absoluto,
//! incremental o asociativo: este toma la altura de la geometría o del stock, y el valor dice
//! cuánto da). El dibujo de las alturas lo hace el diálogo (`dibujos`).

use super::hoja::{casilla, chico, desplegable, etiqueta, linea, renglon, texto_app, Hoja};
use super::{VentanaOperacion, ALTURAS};
use crate::config::TextoFijo;
use crate::gestor::{Altura, ModoAltura};
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::q64::Q64;
use motor::Rect;

pub(super) const N: usize = 21;

pub(super) mod fila {
    /// Por altura, cuatro: el nombre, el campo, el valor (si es asociativa) y el modo.
    pub const fn nombre(k: usize) -> u8 {
        4 * k as u8
    }
    pub const fn campo(k: usize) -> u8 {
        4 * k as u8 + 1
    }
    pub const fn valor(k: usize) -> u8 {
        4 * k as u8 + 2
    }
    pub const fn modo(k: usize) -> u8 {
        4 * k as u8 + 3
    }
    pub const DESPEJE: u8 = 20;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 5] = [(4, fila::campo(0)), (5, fila::campo(1)), (6, fila::campo(2)), (7, fila::campo(3)), (8, fila::campo(4))];

const FUNCIONES: [&str; 6] = ["modo_0", "modo_1", "modo_2", "modo_3", "modo_4", "despeje"];
const CONDICIONES: [&str; 15] = [
    "editable_0", "editable_1", "editable_2", "editable_3", "editable_4", "asociativa_0", "asociativa_1", "asociativa_2", "asociativa_3", "asociativa_4", "activa_0", "activa_1", "activa_2", "activa_3", "activa_4",
];
const TEXTOS: [&str; 5] = ["valor_0", "valor_1", "valor_2", "valor_3", "valor_4"];
const MODOS: [(ModoAltura, &str); 3] = [(ModoAltura::Absoluto, "Absoluto"), (ModoAltura::Incremental, "Incremental"), (ModoAltura::Asociativo, "Asociativo")];

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    let mut k = 0;
    while k < 5 {
        assert!(etiqueta(&mut r, ALTURAS[k].0, variante::TENUE, "") == fila::nombre(k));
        assert!(linea(&mut r, CONDICIONES[k]) == fila::campo(k));
        assert!(texto_app(&mut r, TEXTOS[k], variante::TENUE, CONDICIONES[5 + k]) == fila::valor(k));
        assert!(desplegable(&mut r, "Modo", FUNCIONES[k], CONDICIONES[10 + k]) == fila::modo(k));
        k += 1;
    }
    assert!(casilla(&mut r, "despeje", "") == fila::DESPEJE);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &TEXTOS, tensores, "enlace")
}

/// ¿Se ve la altura `k`? (el despeje, solo encendido)
fn activa(v: &VentanaOperacion, k: usize) -> bool {
    v.altura(k).is_some()
}

pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    let mut b = 0u128;
    for k in 0..5 {
        let (activa, editable) = (activa(v, k), v.editable(4 + k));
        b |= ((activa && editable) as u128) << k | ((activa && !editable) as u128) << (5 + k) | (activa as u128) << (10 + k);
    }
    b
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let x = v.x_derecha();
    let mut l = [(fila::DESPEJE, v.rect_despeje_si()); N];
    for (k, (nombre, campo)) in ALTURAS.iter().enumerate() {
        let r = v.rect_campo_texto(*campo);
        l[4 * k] = (fila::nombre(k), chico(x, r.y + 6, nombre));
        l[4 * k + 1] = (fila::campo(k), r);
        l[4 * k + 2] = (fila::valor(k), renglon(r.x + 10, r.y + 6, r.right() as i32));
        l[4 * k + 3] = (fila::modo(k), v.rect_modo(k));
    }
    l
}

/// Lo que dicen las asociativas: la altura que resulta.
pub(super) fn textos(v: &VentanaOperacion) -> [TextoFijo<160>; 5] {
    core::array::from_fn(|k| TextoFijo::de(v.texto(4 + k).como_str()))
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e % 4 == 3 && e < fila::DESPEJE { MODOS.get(k).map_or("", |m| m.1) } else { "" }
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let modos: [Option<ModoAltura>; 5] = core::array::from_fn(|k| v.altura(k).map(|a| a.modo));
    let despeje = v.op().enlace.despeje.is_some();
    let h = &mut v.enlace;
    for (k, m) in modos.iter().enumerate() {
        if let Some(m) = m {
            h.elegir(fila::modo(k), MODOS.len(), MODOS.iter().position(|x| x.0 == *m).unwrap_or(0));
        }
    }
    h.marcar(fila::DESPEJE, despeje);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    if let Some(k) = FUNCIONES[..5].iter().position(|f| *f == nombre) {
        let m = MODOS[v.enlace.indice(fila::modo(k)).min(MODOS.len() - 1)].0;
        v.cambiar_modo(k, m);
        return true;
    }
    if nombre != "despeje" {
        return false;
    }
    let valor = Q64::leer(super::sin_coma(v.texto(4).como_str()).como_bytes()).unwrap_or(Q64::de_entero(50));
    let si = v.enlace.casilla(fila::DESPEJE);
    v.op_mut().enlace.despeje = si.then_some(Altura { valor, modo: ModoAltura::Absoluto });
    v.soltar_si_no_se_escribe();
    true
}
