//! El marco del diálogo: el fondo, el título (la operación), el árbol de las páginas, el
//! resumen de la operación, «No aplica» (en una página que no es de esta operación), el error y
//! los botones Cancelar y Aceptar. Las marcas del árbol (✓ editada, ⊘ no aplica) las dibuja el
//! diálogo encima.

use super::hoja::{boton, chico, etiqueta, lista, renglon, texto_app, Hoja, CERO};
use super::{VentanaOperacion, PAGINAS};
use crate::config::TextoFijo;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::proceso::{Profundidad, Refrigerante, TipoOperacion};
use core::fmt::Write;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{declarar, Relaciones, TensorWidget};
use motor::Rect;
use rustgraph_texto::{ancho_texto_con, Fuente};

pub(super) const N: usize = 28;

/// Los renglones del resumen.
const RESUMEN: usize = 10;

pub(super) mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    pub const ARBOL: u8 = 2;
    pub const RESUMEN: u8 = 3;
    /// Los nombres de los renglones del resumen.
    pub const NOMBRES: u8 = 4;
    /// Sus valores.
    pub const VALORES: u8 = 14;
    pub const NO_APLICA: u8 = 24;
    pub const ERROR: u8 = 25;
    pub const CANCELAR: u8 = 26;
    pub const ACEPTAR: u8 = 27;
}

const FUNCIONES: [&str; 3] = ["elegir_pagina", "cancelar", "aceptar"];
const CONDICIONES: [&str; 13] = ["resumen", "r_0", "r_1", "r_2", "r_3", "r_4", "r_5", "r_6", "r_7", "r_8", "r_9", "no_aplica", "hay_error"];
const TEXTOS: [&str; 12] = ["titulo", "error", "v_0", "v_1", "v_2", "v_3", "v_4", "v_5", "v_6", "v_7", "v_8", "v_9"];
const NOMBRES: [&str; RESUMEN] = ["Herramienta", "Diámetro", "Avance", "Bajada", "Rpm", "Profundidad", "Retiro", "Plano de avance", "Ciclo", "Refrigerante"];

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(declarar(r.agregar(widget::PANEL, "", CERO, "")) == fila::FONDO);
    assert!(texto_app(&mut r, "titulo", variante::NEGRITA, "") == fila::TITULO);
    assert!(lista(&mut r, "elegir_pagina", "") == fila::ARBOL);
    assert!(etiqueta(&mut r, "Resumen", variante::NEGRITA, "resumen") == fila::RESUMEN);
    let mut k = 0;
    while k < RESUMEN {
        assert!(etiqueta(&mut r, NOMBRES[k], variante::TENUE, CONDICIONES[1 + k]) == fila::NOMBRES + k as u8);
        k += 1;
    }
    k = 0;
    while k < RESUMEN {
        assert!(texto_app(&mut r, TEXTOS[2 + k], variante::NORMAL, CONDICIONES[1 + k]) == fila::VALORES + k as u8);
        k += 1;
    }
    assert!(etiqueta(&mut r, "No aplica a esta operación.", variante::NORMAL, "no_aplica") == fila::NO_APLICA);
    assert!(texto_app(&mut r, "error", variante::DESTRUCTIVO, "hay_error") == fila::ERROR);
    assert!(boton(&mut r, "Cancelar", "cancelar", variante::NORMAL, "") == fila::CANCELAR);
    assert!(boton(&mut r, "Aceptar", "aceptar", variante::SUGERIDO, "") == fila::ACEPTAR);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &TEXTOS, tensores, "marco")
}

/// Qué renglones del resumen tienen algo que decir.
fn con_valor(v: &VentanaOperacion, bib: &Biblioteca) -> [bool; RESUMEN] {
    let herramienta = bib.buscar(v.op().op.herramienta).is_some();
    let perforado = v.op().op.tipo == TipoOperacion::Perforado;
    [true, herramienta, herramienta, herramienta, herramienta, true, true, true, perforado, true]
}

/// Los renglones del resumen que se ven: los que tienen algo que decir y entran.
fn vistos(v: &VentanaOperacion, bib: &Biblioteca) -> [Option<i32>; RESUMEN] {
    let r = v.rect_resumen();
    let mut y = r.y + 24;
    let mut out = [None; RESUMEN];
    if r.h < 40 {
        return out;
    }
    for (k, si) in con_valor(v, bib).into_iter().enumerate() {
        if si && y + 18 <= r.bottom() as i32 {
            out[k] = Some(y);
            y += 19;
        }
    }
    out
}

pub(super) fn condiciones(v: &VentanaOperacion, bib: &Biblioteca) -> u128 {
    let mut b = (v.rect_resumen().h >= 40) as u128;
    for (k, y) in vistos(v, bib).into_iter().enumerate() {
        b |= (y.is_some() as u128) << (1 + k);
    }
    b | (!v.aplica(v.pagina) as u128) << 11 | (!v.error.esta_vacio() as u128) << 12
}

pub(super) fn lugares(v: &VentanaOperacion, bib: &Biblioteca) -> [(u8, Rect); N] {
    let a = v.area;
    let titulo = v.grupo.titulo(v.indice);
    let w = ancho_texto_con(titulo.como_str(), &Fuente::NEGRITA) as i32;
    let r = v.rect_resumen();
    let x = v.x_derecha();
    let mut l = [(fila::FONDO, a); N];
    l[1] = (fila::TITULO, Rect::new(a.x + ((a.w as i32 - w) / 2).max(12), a.y + 14, w.max(1) as u32, Fuente::NEGRITA.alto));
    l[2] = (fila::ARBOL, v.rect_arbol());
    l[3] = (fila::RESUMEN, Rect::new(r.x, r.y, ancho_texto_con("Resumen", &Fuente::NEGRITA), Fuente::NEGRITA.alto));
    for (k, y) in vistos(v, bib).into_iter().enumerate() {
        // Los que no se ven, en su lugar de siempre (no importa: no se ven).
        let y = y.unwrap_or(r.y + 24);
        l[4 + k] = (fila::NOMBRES + k as u8, chico(r.x, y, NOMBRES[k]));
        l[14 + k] = (fila::VALORES + k as u8, renglon(r.x + 110, y, r.right() as i32));
    }
    l[24] = (fila::NO_APLICA, Rect::new(x, a.y + 76, ancho_texto_con("No aplica a esta operación.", &Fuente::NORMAL), Fuente::NORMAL.alto));
    let b = v.rect_boton(true);
    l[25] = (fila::ERROR, Rect::new(x, b.y - 37, (a.right() as i32 - 16 - x).max(1) as u32, Fuente::NORMAL.alto));
    l[26] = (fila::CANCELAR, v.rect_boton(false));
    l[27] = (fila::ACEPTAR, b);
    l
}

pub(super) fn textos(v: &VentanaOperacion, bib: &Biblioteca) -> [TextoFijo<160>; 12] {
    let mut t: [TextoFijo<160>; 12] = [TextoFijo::vacio(); 12];
    t[0] = TextoFijo::de(v.grupo.titulo(v.indice).como_str());
    t[1] = v.error;
    let o = v.op();
    let (e, prof) = v.grupo.enlace_absoluto(v.indice);
    let mut b = [0u8; 48];
    let _ = write!(t[2], "T{}", o.op.herramienta);
    if let Some(f) = bib.buscar(o.op.herramienta) {
        t[3] = TextoFijo::de(f.herramienta.diametro.escribir_corto(3, &mut b));
        t[4] = TextoFijo::de(f.corte.avance.escribir_corto(3, &mut b));
        t[5] = TextoFijo::de(f.corte.avance_z.escribir_corto(3, &mut b));
        let _ = write!(t[6], "{}", f.corte.rpm);
    }
    t[7] = match prof {
        Profundidad::Pasante => TextoFijo::de("pasante"),
        Profundidad::Fija(d) => TextoFijo::de(d.escribir_corto(3, &mut b)),
    };
    t[8] = TextoFijo::de(e.retiro.unwrap_or(v.grupo.stock.z_seguro).escribir_corto(3, &mut b));
    t[9] = match e.plano_avance {
        Some(z) => TextoFijo::de(z.escribir_corto(3, &mut b)),
        None => TextoFijo::de("—"),
    };
    let c = o.op.perforado.ciclo.nombre();
    let g = c.rfind('(').map_or(c, |k| &c[k..]);
    t[10] = TextoFijo::de(g.trim_matches(|ch| ch == '(' || ch == ')'));
    t[11] = TextoFijo::de(match o.op.refrigerante {
        Refrigerante::DelMaterial => "del material",
        Refrigerante::Ninguno => "no",
        Refrigerante::Inundacion => "M8",
        Refrigerante::Niebla => "M7",
    });
    t
}

/// Las filas del árbol: los nombres de las páginas.
pub(super) struct Paginas;

impl Renglones for Paginas {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { PAGINAS.get(k).map_or("", |p| p.1) } else { "" }
    }
}

pub(super) fn sincronizar(v: &mut VentanaOperacion) {
    let k = PAGINAS.iter().position(|p| p.0 == v.pagina);
    let _ = v.marco.d.poner_cuantos(fila::ARBOL, PAGINAS.len(), k);
}

/// Lo que hacen las funciones del marco: `Some` con la respuesta (o `None` dentro si no es
/// para cerrar); `None` afuera si no es del marco.
pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str) -> Option<Option<super::RespuestaOperacion>> {
    match nombre {
        "elegir_pagina" => {
            if let Some(k) = v.marco.d.elegido(fila::ARBOL).filter(|&k| k < PAGINAS.len()) {
                v.ir_a(PAGINAS[k].0);
            }
            Some(None)
        }
        "cancelar" => Some(Some(super::RespuestaOperacion::Cancelar)),
        "aceptar" => Some(v.aplicar().then_some(super::RespuestaOperacion::Aceptar)),
        _ => None,
    }
}
