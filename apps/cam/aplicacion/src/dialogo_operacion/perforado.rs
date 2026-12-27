//! La hoja de los parámetros de corte del perforado: el ciclo, el picoteo y la espera (cada uno
//! se escribe solo en los ciclos que lo usan), a dónde vuelve entre agujeros, el orden, la
//! compensación de la punta y el chaflán de la boca (con el avellanador).

use super::hoja::{casilla, chico, desplegable, etiqueta, linea, Hoja};
use super::VentanaOperacion;
use cam_biblioteca::proceso::{CicloPerforado, CICLOS, ORDENES};
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 21;

pub(super) mod fila {
    pub const CICLO_NOMBRE: u8 = 0;
    pub const CICLO: u8 = 1;
    pub const PICOTEO_NOMBRE: u8 = 2;
    pub const PICOTEO: u8 = 3;
    pub const PICOTEO_NO: u8 = 4;
    pub const PICOTEO_AYUDA: u8 = 5;
    pub const ESPERA_NOMBRE: u8 = 6;
    pub const ESPERA: u8 = 7;
    pub const ESPERA_NO: u8 = 8;
    pub const ESPERA_AYUDA: u8 = 9;
    pub const RETORNO_NOMBRE: u8 = 10;
    pub const RETORNO: u8 = 11;
    pub const ORDEN_NOMBRE: u8 = 12;
    pub const ORDEN: u8 = 13;
    pub const PUNTA_NOMBRE: u8 = 14;
    pub const PUNTA: u8 = 15;
    pub const PUNTA_AYUDA: u8 = 16;
    pub const NOTA: u8 = 17;
    pub const CHAFLAN_NOMBRE: u8 = 18;
    pub const CHAFLAN: u8 = 19;
    pub const CHAFLAN_AYUDA: u8 = 20;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 3] = [(9, fila::PICOTEO), (10, fila::ESPERA), (55, fila::CHAFLAN)];

const FUNCIONES: [&str; 4] = ["ciclo", "retorno", "orden", "comp_punta"];
const CONDICIONES: [&str; 5] = ["picoteo", "sin_picoteo", "espera", "sin_espera", "roscado"];
const RETORNOS: [&str; 2] = ["Al retiro (G98)", "Al plano R (G99)"];

const AYUDA_PICOTEO: &str = "por picotazo (0 = el paso Z de la herramienta)";
const AYUDA_ESPERA: &str = "segundos, en el fondo de cada agujero";
const AYUDA_PUNTA: &str = "suma el largo de la punta a la profundidad (los pasantes, siempre)";
const NOTA: &str = "Roscado: el avance de bajada de la herramienta tiene que ser paso de la rosca × rpm.";
const AYUDA_CHAFLAN: &str = "con el avellanador: la hondura sale de cada agujero (0 = sin chaflán)";

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Ciclo", variante::TENUE, "") == fila::CICLO_NOMBRE);
    assert!(desplegable(&mut r, "Ciclo", "ciclo", "") == fila::CICLO);
    assert!(etiqueta(&mut r, "Picoteo (mm)", variante::TENUE, "") == fila::PICOTEO_NOMBRE);
    assert!(linea(&mut r, "picoteo") == fila::PICOTEO);
    assert!(etiqueta(&mut r, "no aplica", variante::TENUE, "sin_picoteo") == fila::PICOTEO_NO);
    assert!(etiqueta(&mut r, AYUDA_PICOTEO, variante::TENUE, "") == fila::PICOTEO_AYUDA);
    assert!(etiqueta(&mut r, "Espera en el fondo (s)", variante::TENUE, "") == fila::ESPERA_NOMBRE);
    assert!(linea(&mut r, "espera") == fila::ESPERA);
    assert!(etiqueta(&mut r, "no aplica", variante::TENUE, "sin_espera") == fila::ESPERA_NO);
    assert!(etiqueta(&mut r, AYUDA_ESPERA, variante::TENUE, "") == fila::ESPERA_AYUDA);
    assert!(etiqueta(&mut r, "Entre agujeros vuelve", variante::TENUE, "") == fila::RETORNO_NOMBRE);
    assert!(desplegable(&mut r, "Entre agujeros vuelve", "retorno", "") == fila::RETORNO);
    assert!(etiqueta(&mut r, "Orden de los agujeros", variante::TENUE, "") == fila::ORDEN_NOMBRE);
    assert!(desplegable(&mut r, "Orden de los agujeros", "orden", "") == fila::ORDEN);
    assert!(etiqueta(&mut r, "Compensar la punta", variante::TENUE, "") == fila::PUNTA_NOMBRE);
    assert!(casilla(&mut r, "comp_punta", "") == fila::PUNTA);
    assert!(etiqueta(&mut r, AYUDA_PUNTA, variante::TENUE, "") == fila::PUNTA_AYUDA);
    assert!(etiqueta(&mut r, NOTA, variante::TENUE, "roscado") == fila::NOTA);
    assert!(etiqueta(&mut r, "Chaflán de la boca (mm)", variante::TENUE, "") == fila::CHAFLAN_NOMBRE);
    assert!(linea(&mut r, "") == fila::CHAFLAN);
    assert!(etiqueta(&mut r, AYUDA_CHAFLAN, variante::TENUE, "") == fila::CHAFLAN_AYUDA);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &[], tensores, "perforado")
}

pub(super) fn condiciones(v: &VentanaOperacion) -> u128 {
    let (picoteo, espera) = (v.editable(9), v.editable(10));
    let c = [picoteo, !picoteo, espera, !espera, v.op().op.perforado.ciclo == CicloPerforado::Roscado];
    c.iter().enumerate().fold(0, |b, (k, &si)| b | (si as u128) << k)
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let x = v.x_derecha();
    let ciclo = v.rect_ciclo();
    let (pic, esp) = (v.rect_campo_texto(9), v.rect_campo_texto(10));
    let (ret, ord, punta) = (v.rect_retorno(), v.rect_orden(), v.rect_comp_punta());
    let ch = v.rect_campo_texto(55);
    [
        (fila::CICLO_NOMBRE, chico(x, ciclo.y + 6, "Ciclo")),
        (fila::CICLO, ciclo),
        (fila::PICOTEO_NOMBRE, chico(x, pic.y + 6, "Picoteo (mm)")),
        (fila::PICOTEO, pic),
        (fila::PICOTEO_NO, chico(pic.x + 10, pic.y + 6, "no aplica")),
        (fila::PICOTEO_AYUDA, chico(pic.right() as i32 + 10, pic.y + 6, AYUDA_PICOTEO)),
        (fila::ESPERA_NOMBRE, chico(x, esp.y + 6, "Espera en el fondo (s)")),
        (fila::ESPERA, esp),
        (fila::ESPERA_NO, chico(esp.x + 10, esp.y + 6, "no aplica")),
        (fila::ESPERA_AYUDA, chico(esp.right() as i32 + 10, esp.y + 6, AYUDA_ESPERA)),
        (fila::RETORNO_NOMBRE, chico(x, ret.y + 6, "Entre agujeros vuelve")),
        (fila::RETORNO, ret),
        (fila::ORDEN_NOMBRE, chico(x, ord.y + 6, "Orden de los agujeros")),
        (fila::ORDEN, ord),
        (fila::PUNTA_NOMBRE, chico(x, punta.y + 2, "Compensar la punta")),
        (fila::PUNTA, punta),
        (fila::PUNTA_AYUDA, chico(punta.right() as i32 + 10, punta.y + 2, AYUDA_PUNTA)),
        (fila::NOTA, chico(x, ch.bottom() as i32 + 18, NOTA)),
        (fila::CHAFLAN_NOMBRE, chico(x, ch.y + 6, "Chaflán de la boca (mm)")),
        (fila::CHAFLAN, ch),
        (fila::CHAFLAN_AYUDA, chico(ch.right() as i32 + 10, ch.y + 6, AYUDA_CHAFLAN)),
    ]
}

pub(super) struct Opciones;

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::CICLO => CICLOS.get(k).map(|c| c.nombre()),
            fila::RETORNO => RETORNOS.get(k).copied(),
            fila::ORDEN => ORDENES.get(k).map(|o| o.nombre()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let f = v.op().op.perforado;
    let h = &mut v.perforado;
    h.elegir(fila::CICLO, CICLOS.len(), CICLOS.iter().position(|c| *c == f.ciclo).unwrap_or(0));
    h.elegir(fila::RETORNO, RETORNOS.len(), f.retorno_r as usize);
    h.elegir(fila::ORDEN, ORDENES.len(), ORDENES.iter().position(|o| *o == f.orden).unwrap_or(0));
    h.marcar(fila::PUNTA, f.comp_punta);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    match nombre {
        "ciclo" => {
            let k = v.perforado.indice(fila::CICLO).min(CICLOS.len() - 1);
            v.op_mut().op.perforado.ciclo = CICLOS[k];
            v.soltar_si_no_se_escribe();
        }
        "retorno" => {
            let si = v.perforado.indice(fila::RETORNO) == 1;
            v.op_mut().op.perforado.retorno_r = si;
        }
        "orden" => {
            let k = v.perforado.indice(fila::ORDEN).min(ORDENES.len() - 1);
            v.op_mut().op.perforado.orden = ORDENES[k];
        }
        "comp_punta" => {
            let si = v.perforado.casilla(fila::PUNTA);
            v.op_mut().op.perforado.comp_punta = si;
        }
        _ => return false,
    }
    true
}
