//! La hoja de los parámetros de corte de la cajera (el vaciado): el sentido, la estrategia (la
//! espiral, de adentro hacia afuera si se quiere), los sobremetales, el paso, el acabado, el paso
//! Z, la hélice de entrada, el remecanizado (con el diámetro de la anterior) y el solape del
//! lado abierto. En zigzag y un sentido, el ángulo de las filas (al lado de la estrategia).

use super::hoja::{boton, casilla, chico, chico_a_la_izquierda, desplegable, etiqueta, linea, renglon, texto_app, Hoja};
use super::{VentanaOperacion, POS_CAJERA, SENTIDOS};
use crate::config::TextoFijo;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::generador::{EstrategiaCajera, Sentido, ESTRATEGIAS_CAJERA};
use cam_biblioteca::proceso::TipoOperacion;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 39;

pub(super) mod fila {
    pub const SENTIDO_NOMBRE: u8 = 0;
    pub const SENTIDO: u8 = 1;
    pub const ESTRATEGIA_NOMBRE: u8 = 2;
    pub const ESTRATEGIA: u8 = 3;
    pub const DE_ADENTRO: u8 = 4;
    pub const DE_ADENTRO_NOMBRE: u8 = 5;
    pub const DINAMICO: u8 = 6;
    /// Los ocho nombres de los renglones.
    pub const RENGLONES: u8 = 7;
    /// Los campos 29 a 37.
    pub const CAMPOS: u8 = 15;
    /// Los nombres de la segunda columna (30, 33, 36).
    pub const COLUMNA: u8 = 24;
    pub const AYUDA_PASO: u8 = 27;
    pub const AYUDA_PASO_Z: u8 = 28;
    pub const AYUDA_HELICE: u8 = 29;
    pub const REMECANIZAR: u8 = 30;
    pub const SOLAPE: u8 = 31;
    pub const DE_LA_ANTERIOR: u8 = 32;
    pub const AYUDA_REMECANIZAR: u8 = 33;
    pub const AYUDA_SOLAPE: u8 = 34;
    pub const SOLO_AL_FONDO: u8 = 35;
    pub const SOLO_AL_FONDO_NOMBRE: u8 = 36;
    pub const ANGULO_NOMBRE: u8 = 37;
    /// El campo 54: el ángulo de las filas (solo en zigzag y un sentido).
    pub const ANGULO: u8 = 38;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 12] = [
    (29, fila::CAMPOS),
    (30, fila::CAMPOS + 1),
    (31, fila::CAMPOS + 2),
    (32, fila::CAMPOS + 3),
    (33, fila::CAMPOS + 4),
    (34, fila::CAMPOS + 5),
    (35, fila::CAMPOS + 6),
    (36, fila::CAMPOS + 7),
    (37, fila::CAMPOS + 8),
    (41, fila::REMECANIZAR),
    (42, fila::SOLAPE),
    (54, fila::ANGULO),
];

const FUNCIONES: [&str; 5] = ["sentido_cajera", "estrategia_cajera", "de_adentro", "de_la_anterior", "solo_al_fondo_cajera"];
const CONDICIONES: [&str; 3] = ["espiral", "dinamico", "filas"];
const TEXTOS: [&str; 2] = ["paso", "ayuda_paso"];

const DE_ADENTRO: &str = "de adentro hacia afuera (el paso no pasa de 0,95 × el radio)";
const DINAMICO: &str = "de adentro hacia afuera; la última vuelta va al borde";
/// Los renglones (el segundo lo da la app: cambia con la estrategia).
const RENGLONES: [&str; 8] = ["Sobremetal en la pared (mm)", "", "Vueltas de acabado", "Paso Z (mm)", "Pasadas de acabado en Z", "Hélice de entrada (radio, mm)", "Remecanizar (Ø anterior, mm)", "Solape del lado abierto (mm)"];
const COLUMNA: [(usize, &str); 3] = [(30, "en el piso"), (33, "separadas"), (36, "de")];
const TEXTO_ANGULO: &str = "ángulo de las filas (°)";
const AYUDA_PASO_Z: &str = "0 = el de la herramienta";
const AYUDA_HELICE: &str = "0 = entra en rampa por la fila; si no entra, se achica";
const AYUDA_REMECANIZAR: &str = "0 = cajera común; si no, solo lo que la anterior no alcanzó";
const AYUDA_SOLAPE: &str = "cadenas abiertas: cuánto pasa el filo del lado abierto (0 = el radio)";

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Sentido", variante::TENUE, "") == fila::SENTIDO_NOMBRE);
    assert!(desplegable(&mut r, "Sentido", "sentido_cajera", "") == fila::SENTIDO);
    assert!(etiqueta(&mut r, "Estrategia", variante::TENUE, "") == fila::ESTRATEGIA_NOMBRE);
    assert!(desplegable(&mut r, "Estrategia", "estrategia_cajera", "") == fila::ESTRATEGIA);
    assert!(casilla(&mut r, "de_adentro", "espiral") == fila::DE_ADENTRO);
    assert!(etiqueta(&mut r, DE_ADENTRO, variante::TENUE, "espiral") == fila::DE_ADENTRO_NOMBRE);
    assert!(etiqueta(&mut r, DINAMICO, variante::TENUE, "dinamico") == fila::DINAMICO);
    let mut k = 0;
    while k < RENGLONES.len() {
        let e = if k == 1 { texto_app(&mut r, "paso", variante::TENUE, "") } else { etiqueta(&mut r, RENGLONES[k], variante::TENUE, "") };
        assert!(e == fila::RENGLONES + k as u8);
        k += 1;
    }
    k = 0;
    while k < 9 {
        assert!(linea(&mut r, "") == fila::CAMPOS + k as u8);
        k += 1;
    }
    k = 0;
    while k < COLUMNA.len() {
        assert!(etiqueta(&mut r, COLUMNA[k].1, variante::TENUE, "") == fila::COLUMNA + k as u8);
        k += 1;
    }
    assert!(texto_app(&mut r, "ayuda_paso", variante::TENUE, "") == fila::AYUDA_PASO);
    assert!(etiqueta(&mut r, AYUDA_PASO_Z, variante::TENUE, "") == fila::AYUDA_PASO_Z);
    assert!(etiqueta(&mut r, AYUDA_HELICE, variante::TENUE, "") == fila::AYUDA_HELICE);
    assert!(linea(&mut r, "") == fila::REMECANIZAR);
    assert!(linea(&mut r, "") == fila::SOLAPE);
    assert!(boton(&mut r, "de la anterior", "de_la_anterior", variante::NORMAL, "") == fila::DE_LA_ANTERIOR);
    assert!(etiqueta(&mut r, AYUDA_REMECANIZAR, variante::TENUE, "") == fila::AYUDA_REMECANIZAR);
    assert!(etiqueta(&mut r, AYUDA_SOLAPE, variante::TENUE, "") == fila::AYUDA_SOLAPE);
    assert!(casilla(&mut r, "solo_al_fondo_cajera", "") == fila::SOLO_AL_FONDO);
    assert!(etiqueta(&mut r, "solo al fondo", variante::TENUE, "") == fila::SOLO_AL_FONDO_NOMBRE);
    assert!(etiqueta(&mut r, TEXTO_ANGULO, variante::TENUE, "filas") == fila::ANGULO_NOMBRE);
    assert!(linea(&mut r, "filas") == fila::ANGULO);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &TEXTOS, tensores, "cajera")
}

fn estrategia(v: &VentanaOperacion) -> EstrategiaCajera {
    v.op().op.cajera.opciones.estrategia
}

pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    let e = estrategia(v);
    // Según el material: en la madera son filas (el ángulo vale); en el metal, vueltas.
    let filas = matches!(e, EstrategiaCajera::Zigzag | EstrategiaCajera::UnSentido | EstrategiaCajera::DelMaterial);
    (e == EstrategiaCajera::Espiral) as u128 | ((e == EstrategiaCajera::Dinamico) as u128) << 1 | (filas as u128) << 2
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let (a, x) = (v.area, v.x_derecha());
    let derecha = a.right() as i32 - 16;
    let s = v.rect_sentido();
    let mut l = [(fila::SENTIDO_NOMBRE, chico(x, s.y + 6, "Sentido")); N];
    l[1] = (fila::SENTIDO, s);
    let e = v.rect_estrategia();
    l[2] = (fila::ESTRATEGIA_NOMBRE, chico(x, e.y + 6, "Estrategia"));
    l[3] = (fila::ESTRATEGIA, e);
    let d = v.rect_de_adentro();
    l[4] = (fila::DE_ADENTRO, d);
    l[5] = (fila::DE_ADENTRO_NOMBRE, chico(d.right() as i32 + 8, d.y + 2, DE_ADENTRO));
    l[6] = (fila::DINAMICO, chico(e.right() as i32 + 12, e.y + 6, DINAMICO));
    for k in 0..RENGLONES.len() {
        l[7 + k] = (fila::RENGLONES + k as u8, renglon(x, a.y + 164 + k as i32 * 46 + 6, x + 166));
    }
    for k in 0..POS_CAJERA.len() {
        l[15 + k] = (fila::CAMPOS + k as u8, v.rect_campo_texto(29 + k));
    }
    for (k, (campo, t)) in COLUMNA.iter().enumerate() {
        let r = v.rect_campo_texto(*campo);
        l[24 + k] = (fila::COLUMNA + k as u8, chico_a_la_izquierda(r.x - 12, r.y + 6, t));
    }
    let ayuda = |c: usize| {
        let r = v.rect_campo_texto(c);
        renglon(r.right() as i32 + 12, r.y + 6, derecha)
    };
    l[27] = (fila::AYUDA_PASO, ayuda(31));
    l[28] = (fila::AYUDA_PASO_Z, ayuda(34));
    l[29] = (fila::AYUDA_HELICE, ayuda(37));
    l[30] = (fila::REMECANIZAR, v.rect_campo_texto(41));
    l[31] = (fila::SOLAPE, v.rect_campo_texto(42));
    let b = v.rect_de_la_anterior();
    l[32] = (fila::DE_LA_ANTERIOR, b);
    l[33] = (fila::AYUDA_REMECANIZAR, chico(b.right() as i32 + 12, b.y + 6, AYUDA_REMECANIZAR));
    l[34] = (fila::AYUDA_SOLAPE, ayuda(42));
    let f = v.rect_solo_al_fondo_cajera();
    l[35] = (fila::SOLO_AL_FONDO, f);
    l[36] = (fila::SOLO_AL_FONDO_NOMBRE, chico(f.right() as i32 + 8, f.y + 2, "solo al fondo"));
    let g = v.rect_campo_texto(54);
    l[37] = (fila::ANGULO_NOMBRE, chico_a_la_izquierda(g.x - 12, g.y + 6, TEXTO_ANGULO));
    l[38] = (fila::ANGULO, g);
    l
}

pub(super) fn textos(v: &VentanaOperacion) -> [TextoFijo<160>; 2] {
    let dinamico = estrategia(v) == EstrategiaCajera::Dinamico;
    if dinamico {
        [TextoFijo::de("Paso lateral (ae, mm)"), TextoFijo::de("0 = el 15 % del diámetro; menor que el diámetro")]
    } else if estrategia(v) == EstrategiaCajera::DelMaterial {
        [TextoFijo::de("Paso (mm)"), TextoFijo::de("0 = filas al 45 % (madera) o vueltas al 15 % del diámetro (metal)")]
    } else if estrategia(v).pared_en_el_control() {
        [TextoFijo::de("Paso entre vueltas (mm)"), TextoFijo::de("0 = el 45 % del diámetro; la pared la compensa el control (D = T)")]
    } else {
        [TextoFijo::de("Paso entre filas (mm)"), TextoFijo::de("0 = el 45 % del diámetro")]
    }
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::SENTIDO => SENTIDOS.get(k).map(|s| s.1),
            fila::ESTRATEGIA => ESTRATEGIAS_CAJERA.get(k).map(|c| c.nombre()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let o = v.op().op;
    let h = &mut v.cajera;
    h.elegir(fila::SENTIDO, SENTIDOS.len(), (o.sentido == Sentido::Convencional) as usize);
    h.elegir(fila::ESTRATEGIA, ESTRATEGIAS_CAJERA.len(), ESTRATEGIAS_CAJERA.iter().position(|c| *c == o.cajera.opciones.estrategia).unwrap_or(0));
    h.marcar(fila::DE_ADENTRO, o.cajera.opciones.de_adentro);
    h.marcar(fila::SOLO_AL_FONDO, o.cajera.opciones.acabado_solo_al_fondo);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str, bib: &Biblioteca) -> bool {
    match nombre {
        "sentido_cajera" => {
            let s = SENTIDOS[v.cajera.indice(fila::SENTIDO).min(1)].0;
            v.op_mut().op.sentido = s;
        }
        "estrategia_cajera" => {
            let e = ESTRATEGIAS_CAJERA[v.cajera.indice(fila::ESTRATEGIA).min(ESTRATEGIAS_CAJERA.len() - 1)];
            v.op_mut().op.cajera.opciones.estrategia = e;
        }
        "de_adentro" => {
            let si = v.cajera.casilla(fila::DE_ADENTRO);
            v.op_mut().op.cajera.opciones.de_adentro = si;
        }
        "solo_al_fondo_cajera" => {
            let si = v.cajera.casilla(fila::SOLO_AL_FONDO);
            v.op_mut().op.cajera.opciones.acabado_solo_al_fondo = si;
        }
        "de_la_anterior" => {
            // El diámetro de la herramienta de la cajera anterior (la más cercana arriba).
            let ops = v.grupo.ops();
            let anterior = (0..v.indice).rev().find(|&j| ops[j].op.tipo == TipoOperacion::Vaciado).map(|j| ops[j].op.herramienta);
            match anterior.and_then(|t| bib.buscar(t)) {
                Some(f) => {
                    let d: TextoFijo<32> = super::q(f.herramienta.diametro);
                    v.poner(41, d.como_str());
                }
                None => v.error = TextoFijo::de("No hay una cajera antes de esta en el gestor: escribí el diámetro de la herramienta anterior."),
            }
        }
        _ => return false,
    }
    true
}
