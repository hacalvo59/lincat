//! La hoja de los parámetros de corte de los agujeros fresados: el fresado circular, el
//! mandrinado helicoidal, el fresado de rosca y la ranura. Cada tipo muestra sus campos (el
//! diámetro, el paso radial, la bajada o el paso de la rosca, las pasadas) y la rosca, sus dos
//! casillas.

use super::hoja::{casilla, chico, desplegable, etiqueta, linea, renglon, texto_app, Hoja};
use super::{Pagina, VentanaOperacion, SENTIDOS};
use crate::config::TextoFijo;
use cam_biblioteca::generador::Sentido;
use cam_biblioteca::proceso::TipoOperacion;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 22;

pub(super) mod fila {
    pub const SENTIDO_NOMBRE: u8 = 0;
    pub const SENTIDO: u8 = 1;
    pub const ROSCA_NOTA: u8 = 2;
    /// Los campos 43 a 46: (nombre, campo, ayuda) desde aquí.
    pub const CAMPOS: u8 = 3;
    pub const EXTERIOR: u8 = 15;
    pub const EXTERIOR_NOMBRE: u8 = 16;
    pub const IZQUIERDA: u8 = 17;
    pub const IZQUIERDA_NOMBRE: u8 = 18;
    pub const NOTA: u8 = 19;
    pub const TENSOR: u8 = 20;
    pub const TENSOR_NOMBRE: u8 = 21;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 4] = [(43, fila::CAMPOS + 1), (44, fila::CAMPOS + 4), (45, fila::CAMPOS + 7), (46, fila::CAMPOS + 10)];

const FUNCIONES: [&str; 4] = ["sentido_agujeros", "rosca_exterior", "rosca_izquierda", "ranura_tensor"];
const CONDICIONES: [&str; 7] = ["no_rosca", "rosca", "c43", "c44", "c45", "c46", "ranura"];
const TEXTOS: [&str; 5] = ["n43", "a43", "n45", "a45", "nota"];

const ROSCA_NOTA: &str = "Siempre concordante: interior sube, exterior baja.";
const AYUDA_44: &str = "entre pasadas (0 = el 45 % del diámetro; no pasa de 0,95 × el diámetro)";
const AYUDA_46: &str = "radiales, de la menos honda a la final";
const TENSOR: &str = "Por el tensor (entra a pique; del ancho de la fresa va por el medio, más ancha la pared con G41)";

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Sentido", variante::TENUE, "no_rosca") == fila::SENTIDO_NOMBRE);
    assert!(desplegable(&mut r, "Sentido", "sentido_agujeros", "no_rosca") == fila::SENTIDO);
    assert!(etiqueta(&mut r, ROSCA_NOTA, variante::TENUE, "rosca") == fila::ROSCA_NOTA);
    // 43: diámetro.
    assert!(texto_app(&mut r, "n43", variante::TENUE, "c43") == fila::CAMPOS);
    assert!(linea(&mut r, "c43") == fila::CAMPOS + 1);
    assert!(texto_app(&mut r, "a43", variante::TENUE, "c43") == fila::CAMPOS + 2);
    // 44: paso radial.
    assert!(etiqueta(&mut r, "Paso radial (mm)", variante::TENUE, "c44") == fila::CAMPOS + 3);
    assert!(linea(&mut r, "c44") == fila::CAMPOS + 4);
    assert!(etiqueta(&mut r, AYUDA_44, variante::TENUE, "c44") == fila::CAMPOS + 5);
    // 45: bajada por vuelta o paso de la rosca.
    assert!(texto_app(&mut r, "n45", variante::TENUE, "c45") == fila::CAMPOS + 6);
    assert!(linea(&mut r, "c45") == fila::CAMPOS + 7);
    assert!(texto_app(&mut r, "a45", variante::TENUE, "c45") == fila::CAMPOS + 8);
    // 46: pasadas de la rosca.
    assert!(etiqueta(&mut r, "Pasadas", variante::TENUE, "c46") == fila::CAMPOS + 9);
    assert!(linea(&mut r, "c46") == fila::CAMPOS + 10);
    assert!(etiqueta(&mut r, AYUDA_46, variante::TENUE, "c46") == fila::CAMPOS + 11);
    assert!(casilla(&mut r, "rosca_exterior", "rosca") == fila::EXTERIOR);
    assert!(etiqueta(&mut r, "Exterior (sobre un perno)", variante::TENUE, "rosca") == fila::EXTERIOR_NOMBRE);
    assert!(casilla(&mut r, "rosca_izquierda", "rosca") == fila::IZQUIERDA);
    assert!(etiqueta(&mut r, "A izquierda", variante::TENUE, "rosca") == fila::IZQUIERDA_NOMBRE);
    assert!(texto_app(&mut r, "nota", variante::TENUE, "") == fila::NOTA);
    assert!(casilla(&mut r, "ranura_tensor", "ranura") == fila::TENSOR);
    assert!(etiqueta(&mut r, TENSOR, variante::TENUE, "ranura") == fila::TENSOR_NOMBRE);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &TEXTOS, tensores, "agujeros")
}

fn es_rosca(v: &VentanaOperacion) -> bool {
    v.op().op.tipo == TipoOperacion::FresadoRosca
}

pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    let campos = v.campos_de(Pagina::Corte);
    let rosca = es_rosca(v);
    let ranura = v.op().op.tipo == TipoOperacion::Ranura;
    let c = [!rosca, rosca, campos.contains(&43), campos.contains(&44), campos.contains(&45), campos.contains(&46), ranura];
    c.iter().enumerate().fold(0, |b, (k, &si)| b | (si as u128) << k)
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let x = v.x_derecha();
    let derecha = v.area.right() as i32 - 16;
    let s = v.rect_sentido();
    let mut l = [(fila::SENTIDO_NOMBRE, chico(x, s.y + 6, "Sentido")); N];
    l[1] = (fila::SENTIDO, s);
    l[2] = (fila::ROSCA_NOTA, chico(x, v.area.y + 78, ROSCA_NOTA));
    for k in 0..4 {
        let r = v.rect_campo_texto(43 + k);
        let f = fila::CAMPOS + 3 * k as u8;
        l[3 + 3 * k] = (f, renglon(x, r.y + 6, r.x - 8));
        l[4 + 3 * k] = (f + 1, r);
        l[5 + 3 * k] = (f + 2, renglon(r.right() as i32 + 12, r.y + 6, derecha));
    }
    let (ext, izq) = (v.rect_casilla_rosca(0), v.rect_casilla_rosca(1));
    l[15] = (fila::EXTERIOR, ext);
    l[16] = (fila::EXTERIOR_NOMBRE, chico(ext.right() as i32 + 8, ext.y + 2, "Exterior (sobre un perno)"));
    l[17] = (fila::IZQUIERDA, izq);
    l[18] = (fila::IZQUIERDA_NOMBRE, chico(izq.right() as i32 + 8, izq.y + 2, "A izquierda"));
    l[19] = (fila::NOTA, renglon(x, v.area.y + 164 + 4 * 46 + 12, derecha));
    // La ranura no tiene las casillas de la rosca: la suya va en el lugar de la primera.
    l[20] = (fila::TENSOR, ext);
    l[21] = (fila::TENSOR_NOMBRE, chico(ext.right() as i32 + 8, ext.y + 2, TENSOR));
    l
}

pub(super) fn textos(v: &VentanaOperacion) -> [TextoFijo<160>; 5] {
    let rosca = es_rosca(v);
    let (n43, a43) = if rosca { ("Diámetro mayor (mm)", "0 = el del círculo dibujado") } else { ("Diámetro del agujero (mm)", "0 = el del círculo dibujado (los puntos sueltos lo necesitan)") };
    let (n45, a45) = if rosca { ("Paso de la rosca (mm)", "por ejemplo 1,75 para M12") } else { ("Bajada por vuelta (mm)", "0 = la de una rampa de 3°") };
    let nota = match v.op().op.tipo {
        TipoOperacion::FresadoCircular => "Baja en el centro de cada agujero (hace falta un agujero previo o una fresa que corte al centro) y va abriendo en vueltas.",
        TipoOperacion::MandrinadoHelicoidal => "Baja en hélice junto a la pared, de adentro hacia afuera; una vuelta plana en el fondo.",
        TipoOperacion::FresadoRosca => "La profundidad (Parámetros de enlace) es el largo de la rosca.",
        _ => "Cada figura de la capa tiene que ser un óvalo: dos rectas y dos semicírculos iguales.",
    };
    [n43, a43, n45, a45, nota].map(TextoFijo::de)
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::SENTIDO { SENTIDOS.get(k).map_or("", |s| s.1) } else { "" }
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let o = v.op().op;
    let h = &mut v.agujeros;
    h.elegir(fila::SENTIDO, SENTIDOS.len(), (o.sentido == Sentido::Convencional) as usize);
    h.marcar(fila::EXTERIOR, o.agujeros.rosca_exterior);
    h.marcar(fila::IZQUIERDA, o.agujeros.rosca_izquierda);
    h.marcar(fila::TENSOR, o.agujeros.tensor);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    match nombre {
        "sentido_agujeros" => {
            let s = SENTIDOS[v.agujeros.indice(fila::SENTIDO).min(1)].0;
            v.op_mut().op.sentido = s;
        }
        "rosca_exterior" => {
            let si = v.agujeros.casilla(fila::EXTERIOR);
            v.op_mut().op.agujeros.rosca_exterior = si;
        }
        "rosca_izquierda" => {
            let si = v.agujeros.casilla(fila::IZQUIERDA);
            v.op_mut().op.agujeros.rosca_izquierda = si;
        }
        "ranura_tensor" => {
            let si = v.agujeros.casilla(fila::TENSOR);
            v.op_mut().op.agujeros.tensor = si;
        }
        _ => return false,
    }
    true
}
