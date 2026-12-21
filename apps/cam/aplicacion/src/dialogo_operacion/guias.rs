//! La hoja de la entrada y la salida de los contornos: la recta (perpendicular o no), el arco
//! (radio y cuánto gira) de cada una, «igual que la entrada» y el solape. El esquema en vivo lo
//! dibuja el diálogo (`dibujos`).

use super::hoja::{boton, casilla, chico, etiqueta, linea, Hoja};
use super::VentanaOperacion;
use rustgraph_catalogo::variante;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;
use rustgraph_texto::Fuente;

pub(super) const N: usize = 19;

pub(super) mod fila {
    pub const ENTRADA: u8 = 0;
    pub const SALIDA: u8 = 1;
    pub const COPIAR: u8 = 2;
    /// Los cuatro nombres de los renglones.
    pub const RENGLONES: u8 = 3;
    /// Los campos 20 a 25 (la entrada: recta, radio, giro; después la salida).
    pub const CAMPOS: u8 = 7;
    pub const PERPENDICULAR: u8 = 13;
    pub const SOLAPE_NOMBRE: u8 = 15;
    pub const SOLAPE: u8 = 16;
    pub const SOLAPE_AYUDA: u8 = 17;
    pub const NOTA: u8 = 18;
}

pub(super) const CAMPOS_HOJA: [(usize, u8); 7] = [
    (20, fila::CAMPOS),
    (21, fila::CAMPOS + 1),
    (22, fila::CAMPOS + 2),
    (23, fila::CAMPOS + 3),
    (24, fila::CAMPOS + 4),
    (25, fila::CAMPOS + 5),
    (26, fila::SOLAPE),
];

const FUNCIONES: [&str; 3] = ["perpendicular_0", "perpendicular_1", "copiar_entrada"];
const RENGLONES: [&str; 4] = ["Recta (mm)", "Perpendicular", "Arco: radio (mm)", "Arco: gira (°)"];
const AYUDA_SOLAPE: &str = "en los cerrados, repasa el principio antes de salir";
const NOTA: &str = "Van del lado de lo que se descarta. Si chocan con la pieza se achican; si ni así entran, ese contorno va sin ellas y se avisa.";

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Entrada", variante::NEGRITA, "") == fila::ENTRADA);
    assert!(etiqueta(&mut r, "Salida", variante::NEGRITA, "") == fila::SALIDA);
    assert!(boton(&mut r, "igual que la entrada", "copiar_entrada", variante::NORMAL, "") == fila::COPIAR);
    let mut k = 0;
    while k < RENGLONES.len() {
        assert!(etiqueta(&mut r, RENGLONES[k], variante::TENUE, "") == fila::RENGLONES + k as u8);
        k += 1;
    }
    k = 0;
    while k < 6 {
        assert!(linea(&mut r, "") == fila::CAMPOS + k as u8);
        k += 1;
    }
    assert!(casilla(&mut r, "perpendicular_0", "") == fila::PERPENDICULAR);
    assert!(casilla(&mut r, "perpendicular_1", "") == fila::PERPENDICULAR + 1);
    assert!(etiqueta(&mut r, "Solape (mm)", variante::TENUE, "") == fila::SOLAPE_NOMBRE);
    assert!(linea(&mut r, "") == fila::SOLAPE);
    assert!(etiqueta(&mut r, AYUDA_SOLAPE, variante::TENUE, "") == fila::SOLAPE_AYUDA);
    assert!(etiqueta(&mut r, NOTA, variante::TENUE, "") == fila::NOTA);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &[], &[], tensores, "entrada y salida")
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let (a, x) = (v.area, v.x_derecha());
    let negrita = |x: i32, t: &str| Rect::new(x, a.y + 74, rustgraph_texto::ancho_texto_con(t, &Fuente::NEGRITA), Fuente::NEGRITA.alto);
    let mut l = [(fila::ENTRADA, negrita(v.rect_campo_texto(20).x, "Entrada")); N];
    l[1] = (fila::SALIDA, negrita(v.rect_campo_texto(23).x, "Salida"));
    l[2] = (fila::COPIAR, v.rect_copiar_entrada());
    for (k, t) in RENGLONES.iter().enumerate() {
        l[3 + k] = (fila::RENGLONES + k as u8, chico(x, a.y + 104 + k as i32 * 46 + 6, t));
    }
    for k in 0..6 {
        l[7 + k] = (fila::CAMPOS + k as u8, v.rect_campo_texto(20 + k));
    }
    l[13] = (fila::PERPENDICULAR, v.rect_perpendicular(0));
    l[14] = (fila::PERPENDICULAR + 1, v.rect_perpendicular(1));
    let s = v.rect_campo_texto(26);
    l[15] = (fila::SOLAPE_NOMBRE, chico(x, s.y + 6, "Solape (mm)"));
    l[16] = (fila::SOLAPE, s);
    l[17] = (fila::SOLAPE_AYUDA, chico(s.right() as i32 + 12, s.y + 6, AYUDA_SOLAPE));
    l[18] = (fila::NOTA, chico(x, s.bottom() as i32 + 18, NOTA));
    l
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let es = v.op().op.contorno.entrada_salida;
    v.guias.marcar(fila::PERPENDICULAR, es.entrada.perpendicular);
    v.guias.marcar(fila::PERPENDICULAR + 1, es.salida.perpendicular);
}

pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> bool {
    match nombre {
        "perpendicular_0" | "perpendicular_1" => {
            let k = (nombre == "perpendicular_1") as u8;
            let si = v.guias.casilla(fila::PERPENDICULAR + k);
            let es = &mut v.op_mut().op.contorno.entrada_salida;
            if k == 0 { es.entrada.perpendicular = si } else { es.salida.perpendicular = si }
        }
        "copiar_entrada" => {
            for (de, a) in [(20, 23), (21, 24), (22, 25)] {
                let t = v.texto(de);
                v.poner(a, t.como_str());
            }
            let es = &mut v.op_mut().op.contorno.entrada_salida;
            es.salida.perpendicular = es.entrada.perpendicular;
        }
        _ => return false,
    }
    true
}
