//! La hoja de los parámetros de corte del contorno y del grabado: el sentido y los puentes; el
//! grabado, el ancho de la línea; el contorno, la compensación, las pasadas (sobremetales,
//! desbaste, acabado, paso Z), el chaflán 2D, el acabado solo al fondo y las esquinas de afuera
//! (redondeadas o vivas).

use super::hoja::{casilla, chico, chico_a_la_izquierda, desplegable, etiqueta, linea, Hoja};
use super::{VentanaOperacion, POS_CONTORNO, SENTIDOS};
use crate::config::TextoFijo;
use cam_biblioteca::generador::{Sentido, ESQUINAS, TIPOS_COMPENSACION};
use cam_biblioteca::proceso::TipoOperacion;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::q64::Q64;
use motor::Rect;

pub(super) const N: usize = 40;

pub(super) mod fila {
    pub const SENTIDO_NOMBRE: u8 = 0;
    pub const SENTIDO: u8 = 1;
    pub const PUENTES_NOMBRE: u8 = 2;
    pub const PUENTES: u8 = 3;
    pub const PUENTES_AYUDA: u8 = 4;
    pub const GRABADO_NOMBRE: u8 = 5;
    pub const GRABADO: u8 = 6;
    pub const GRABADO_AYUDA: u8 = 7;
    pub const COMPENSACION_NOMBRE: u8 = 8;
    pub const COMPENSACION: u8 = 9;
    /// Los cinco nombres de los renglones.
    pub const RENGLONES: u8 = 10;
    /// Los campos 11 a 19.
    pub const CAMPOS: u8 = 15;
    /// Los nombres de la segunda columna (12, 14, 16, 19).
    pub const COLUMNA: u8 = 24;
    pub const AYUDA_PASO_Z: u8 = 28;
    pub const CHAFLAN_NOMBRE: u8 = 29;
    pub const CHAFLAN: u8 = 30;
    pub const ANCHO: u8 = 31;
    pub const PUNTA: u8 = 32;
    pub const ANCHO_NOMBRE: u8 = 33;
    pub const PUNTA_NOMBRE: u8 = 34;
    pub const CHAFLAN_AYUDA: u8 = 35;
    pub const SOLO_AL_FONDO: u8 = 36;
    pub const SOLO_AL_FONDO_NOMBRE: u8 = 37;
    pub const ESQUINAS_NOMBRE: u8 = 38;
    pub const ESQUINAS: u8 = 39;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 13] = [
    (1, fila::PUENTES),
    (47, fila::GRABADO),
    (11, fila::CAMPOS),
    (12, fila::CAMPOS + 1),
    (13, fila::CAMPOS + 2),
    (14, fila::CAMPOS + 3),
    (15, fila::CAMPOS + 4),
    (16, fila::CAMPOS + 5),
    (17, fila::CAMPOS + 6),
    (18, fila::CAMPOS + 7),
    (19, fila::CAMPOS + 8),
    (27, fila::ANCHO),
    (28, fila::PUNTA),
];

const FUNCIONES: [&str; 5] = ["sentido_contorno", "compensacion", "chaflan", "solo_al_fondo", "esquinas"];
const CONDICIONES: [&str; 3] = ["grabado", "contorno", "chaflan"];

const AYUDA_PUENTES: &str = "por pieza, en los contornos pasantes";
const AYUDA_GRABADO: &str = "con fresa en V: la profundidad sale sola (0 = la de Parámetros de enlace)";
const AYUDA_CHAFLAN: &str = "fresa en V: una pasada; las pasadas y el sobremetal no se usan";
const RENGLONES: [&str; 5] = ["Sobremetal en la pared (mm)", "Pasadas de desbaste", "Pasadas de acabado", "Paso Z (mm)", "Pasadas de acabado en Z"];
/// Los nombres de la segunda columna: (campo, nombre).
const COLUMNA: [(usize, &str); 4] = [(12, "en el piso"), (14, "separadas"), (16, "separadas"), (19, "de")];

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Sentido", variante::TENUE, "") == fila::SENTIDO_NOMBRE);
    assert!(desplegable(&mut r, "Sentido", "sentido_contorno", "") == fila::SENTIDO);
    assert!(etiqueta(&mut r, "Puentes", variante::TENUE, "") == fila::PUENTES_NOMBRE);
    assert!(linea(&mut r, "") == fila::PUENTES);
    assert!(etiqueta(&mut r, AYUDA_PUENTES, variante::TENUE, "") == fila::PUENTES_AYUDA);
    assert!(etiqueta(&mut r, "Ancho de la línea (mm)", variante::TENUE, "grabado") == fila::GRABADO_NOMBRE);
    assert!(linea(&mut r, "grabado") == fila::GRABADO);
    assert!(etiqueta(&mut r, AYUDA_GRABADO, variante::TENUE, "grabado") == fila::GRABADO_AYUDA);
    assert!(etiqueta(&mut r, "Compensación", variante::TENUE, "contorno") == fila::COMPENSACION_NOMBRE);
    assert!(desplegable(&mut r, "Compensación", "compensacion", "contorno") == fila::COMPENSACION);
    let mut k = 0;
    while k < RENGLONES.len() {
        assert!(etiqueta(&mut r, RENGLONES[k], variante::TENUE, "contorno") == fila::RENGLONES + k as u8);
        k += 1;
    }
    k = 0;
    while k < 9 {
        assert!(linea(&mut r, "contorno") == fila::CAMPOS + k as u8);
        k += 1;
    }
    k = 0;
    while k < COLUMNA.len() {
        assert!(etiqueta(&mut r, COLUMNA[k].1, variante::TENUE, "contorno") == fila::COLUMNA + k as u8);
        k += 1;
    }
    assert!(etiqueta(&mut r, "0 = el de la herramienta", variante::TENUE, "contorno") == fila::AYUDA_PASO_Z);
    assert!(etiqueta(&mut r, "Chaflán 2D", variante::TENUE, "contorno") == fila::CHAFLAN_NOMBRE);
    assert!(casilla(&mut r, "chaflan", "contorno") == fila::CHAFLAN);
    assert!(linea(&mut r, "chaflan") == fila::ANCHO);
    assert!(linea(&mut r, "chaflan") == fila::PUNTA);
    assert!(etiqueta(&mut r, "ancho", variante::TENUE, "chaflan") == fila::ANCHO_NOMBRE);
    assert!(etiqueta(&mut r, "punta", variante::TENUE, "chaflan") == fila::PUNTA_NOMBRE);
    assert!(etiqueta(&mut r, AYUDA_CHAFLAN, variante::TENUE, "chaflan") == fila::CHAFLAN_AYUDA);
    assert!(casilla(&mut r, "solo_al_fondo", "contorno") == fila::SOLO_AL_FONDO);
    assert!(etiqueta(&mut r, "solo al fondo", variante::TENUE, "contorno") == fila::SOLO_AL_FONDO_NOMBRE);
    assert!(etiqueta(&mut r, "Esquinas", variante::TENUE, "contorno") == fila::ESQUINAS_NOMBRE);
    assert!(desplegable(&mut r, "Esquinas", "esquinas", "contorno") == fila::ESQUINAS);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &[], tensores, "contorno")
}

pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    let contorno = v.es_contorno();
    let c = [v.op().op.tipo == TipoOperacion::Grabado, contorno, contorno && v.op().op.contorno.chaflan.is_some()];
    c.iter().enumerate().fold(0, |b, (k, &si)| b | (si as u128) << k)
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let (a, x) = (v.area, v.x_derecha());
    let s = v.rect_sentido();
    let mut l = [(fila::SENTIDO_NOMBRE, chico(x, s.y + 6, "Sentido")); N];
    l[1] = (fila::SENTIDO, s);
    let p = v.rect_campo_texto(1);
    l[2] = (fila::PUENTES_NOMBRE, chico(x, p.y + 6, "Puentes"));
    l[3] = (fila::PUENTES, p);
    l[4] = (fila::PUENTES_AYUDA, chico(p.right() as i32 + 10, p.y + 6, AYUDA_PUENTES));
    let g = v.rect_campo_texto(47);
    l[5] = (fila::GRABADO_NOMBRE, chico(x, g.y + 6, "Ancho de la línea (mm)"));
    l[6] = (fila::GRABADO, g);
    l[7] = (fila::GRABADO_AYUDA, chico(g.right() as i32 + 12, g.y + 6, AYUDA_GRABADO));
    let c = v.rect_compensacion();
    l[8] = (fila::COMPENSACION_NOMBRE, chico(c.x - 120, c.y + 6, "Compensación"));
    l[9] = (fila::COMPENSACION, c);
    for (k, t) in RENGLONES.iter().enumerate() {
        l[10 + k] = (fila::RENGLONES + k as u8, chico(x, a.y + 164 + k as i32 * 46 + 6, t));
    }
    for k in 0..POS_CONTORNO.len() {
        l[15 + k] = (fila::CAMPOS + k as u8, v.rect_campo_texto(11 + k));
    }
    for (k, (campo, t)) in COLUMNA.iter().enumerate() {
        let r = v.rect_campo_texto(*campo);
        l[24 + k] = (fila::COLUMNA + k as u8, chico_a_la_izquierda(r.x - 12, r.y + 6, t));
    }
    let r = v.rect_campo_texto(17);
    l[28] = (fila::AYUDA_PASO_Z, chico(r.right() as i32 + 12, r.y + 6, "0 = el de la herramienta"));
    let ch = v.rect_chaflan();
    l[29] = (fila::CHAFLAN_NOMBRE, chico(x, ch.y + 1, "Chaflán 2D"));
    l[30] = (fila::CHAFLAN, ch);
    let (an, pu) = (v.rect_campo_texto(27), v.rect_campo_texto(28));
    l[31] = (fila::ANCHO, an);
    l[32] = (fila::PUNTA, pu);
    let debajo = |r: Rect, t: &str| {
        let c = chico(0, r.bottom() as i32 + 2, t);
        Rect::new(r.x + (r.w as i32 - c.w as i32) / 2, c.y, c.w, c.h)
    };
    l[33] = (fila::ANCHO_NOMBRE, debajo(an, "ancho"));
    l[34] = (fila::PUNTA_NOMBRE, debajo(pu, "punta"));
    l[35] = (fila::CHAFLAN_AYUDA, chico(pu.right() as i32 + 12, pu.y + 6, AYUDA_CHAFLAN));
    let f = v.rect_solo_al_fondo();
    l[36] = (fila::SOLO_AL_FONDO, f);
    l[37] = (fila::SOLO_AL_FONDO_NOMBRE, chico(f.right() as i32 + 8, f.y + 2, "solo al fondo"));
    let e = v.rect_esquinas();
    l[38] = (fila::ESQUINAS_NOMBRE, chico(e.x - 120, e.y + 6, "Esquinas"));
    l[39] = (fila::ESQUINAS, e);
    l
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::SENTIDO => SENTIDOS.get(k).map(|s| s.1),
            fila::COMPENSACION => TIPOS_COMPENSACION.get(k).map(|c| c.nombre()),
            fila::ESQUINAS => ESQUINAS.get(k).map(|e| e.nombre()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let o = v.op().op;
    let h = &mut v.contorno;
    h.elegir(fila::SENTIDO, SENTIDOS.len(), (o.sentido == Sentido::Convencional) as usize);
    h.elegir(fila::COMPENSACION, TIPOS_COMPENSACION.len(), TIPOS_COMPENSACION.iter().position(|c| *c == o.contorno.compensacion).unwrap_or(0));
    h.elegir(fila::ESQUINAS, ESQUINAS.len(), ESQUINAS.iter().position(|e| *e == o.contorno.esquinas).unwrap_or(0));
    h.marcar(fila::CHAFLAN, o.contorno.chaflan.is_some());
    h.marcar(fila::SOLO_AL_FONDO, o.contorno.acabado_solo_al_fondo);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    match nombre {
        "sentido_contorno" => {
            let s = SENTIDOS[v.contorno.indice(fila::SENTIDO).min(1)].0;
            v.op_mut().op.sentido = s;
        }
        "compensacion" => {
            let c = TIPOS_COMPENSACION[v.contorno.indice(fila::COMPENSACION).min(TIPOS_COMPENSACION.len() - 1)];
            v.op_mut().op.contorno.compensacion = c;
        }
        "esquinas" => {
            let e = ESQUINAS[v.contorno.indice(fila::ESQUINAS).min(ESQUINAS.len() - 1)];
            v.op_mut().op.contorno.esquinas = e;
        }
        "chaflan" => {
            let ancho = Q64::leer(super::sin_coma(v.texto(27).como_str()).como_bytes()).filter(|v| *v > Q64::CERO).unwrap_or(Q64::UNO);
            let punta = Q64::leer(super::sin_coma(v.texto(28).como_str()).como_bytes()).filter(|v| *v >= Q64::CERO).unwrap_or(Q64::de_fraccion(1, 2));
            let si = v.contorno.casilla(fila::CHAFLAN);
            let c = &mut v.op_mut().op.contorno;
            c.chaflan = si.then_some(cam_biblioteca::proceso::Chaflan { ancho, punta });
            if let Some(ch) = c.chaflan {
                let (a, p): (TextoFijo<32>, TextoFijo<32>) = (super::q(ch.ancho), super::q(ch.punta));
                v.poner(27, a.como_str());
                v.poner(28, p.como_str());
            }
            v.soltar_si_no_se_escribe();
        }
        "solo_al_fondo" => {
            let si = v.contorno.casilla(fila::SOLO_AL_FONDO);
            v.op_mut().op.contorno.acabado_solo_al_fondo = si;
        }
        _ => return false,
    }
    true
}
