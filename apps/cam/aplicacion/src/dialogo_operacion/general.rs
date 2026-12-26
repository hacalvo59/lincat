//! La hoja general del diálogo: las páginas Tipo (el tipo, de dónde sale y el comentario),
//! Herramienta (el filtro y la lista), Refrigerante, Texto en el programa (una línea antes y
//! otra después), Punto de referencia (entrada y salida, X e Y) y Geometría (de qué operación salen los
//! agujeros y los botones para elegirlos; los agujeros sobre la pieza los dibuja el diálogo).

use super::hoja::{boton, chico, desplegable, etiqueta, lista, linea, renglon, texto_app, Hoja};
use super::{Filtro, Pagina, VentanaOperacion, MAX_LISTA, TIPOS_ELEGIBLES};
use crate::config::TextoFijo;
use crate::gestor::{huella_punto, Agujeros, OrigenOp, MAX_ELEGIDOS, MAX_OPS};
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::proceso::{nombre_tipo, Refrigerante, TipoOperacion};
use core::fmt::Write;
use rustgraph_catalogo::variante;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{Relaciones, TensorWidget};
use motor::Rect;

pub(super) const N: usize = 32;

pub(super) mod fila {
    pub const TIPO_NOMBRE: u8 = 0;
    pub const TIPO: u8 = 1;
    pub const TIPO_FIJO: u8 = 2;
    pub const MANUAL: u8 = 3;
    pub const ORIGEN: u8 = 4;
    pub const COMENTARIO_NOMBRE: u8 = 5;
    pub const COMENTARIO: u8 = 6;
    pub const FILTRO_NOMBRE: u8 = 7;
    pub const FILTRO: u8 = 8;
    pub const HERRAMIENTAS: u8 = 9;
    pub const SIN_HERRAMIENTAS: u8 = 10;
    pub const REFRIGERANTE_NOMBRE: u8 = 11;
    pub const REFRIGERANTE: u8 = 12;
    pub const AGUJEROS_DE_NOMBRE: u8 = 13;
    pub const AGUJEROS_DE: u8 = 14;
    pub const TODOS: u8 = 15;
    pub const EN_ORDEN: u8 = 16;
    pub const ESTADO: u8 = 17;
    pub const ANTES_NOMBRE: u8 = 18;
    pub const ANTES: u8 = 19;
    pub const DESPUES_NOMBRE: u8 = 20;
    pub const DESPUES: u8 = 21;
    pub const TEXTO_AYUDA: u8 = 22;
    pub const REF_AYUDA: u8 = 23;
    pub const ENTRADA_NOMBRE: u8 = 24;
    pub const ENTRADA_X: u8 = 25;
    pub const ENTRADA_Y: u8 = 26;
    pub const SALIDA_NOMBRE: u8 = 27;
    pub const SALIDA_X: u8 = 28;
    pub const SALIDA_Y: u8 = 29;
    pub const X: u8 = 30;
    pub const Y: u8 = 31;
}

/// Los campos de texto de la hoja: (campo del diálogo, fila).
pub(super) const CAMPOS_HOJA: [(usize, u8); 7] = [(0, fila::COMENTARIO), (48, fila::ANTES), (49, fila::DESPUES), (50, fila::ENTRADA_X), (51, fila::ENTRADA_Y), (52, fila::SALIDA_X), (53, fila::SALIDA_Y)];

const FUNCIONES: [&str; 7] = ["tipo", "filtro", "elegir_herramienta", "refrigerante", "agujeros_de", "todos", "en_orden"];
const CONDICIONES: [&str; 11] = ["tipo", "tipo_elegible", "tipo_fijo", "tipo_manual", "herramienta", "sin_herramientas", "refrigerante", "geometria", "agujeros_propios", "texto", "referencia"];
const TEXTOS: [&str; 3] = ["tipo", "origen", "estado"];

const REFRIGERANTES: [(Refrigerante, &str); 4] = [(Refrigerante::DelMaterial, "Según el material"), (Refrigerante::Ninguno, "Sin refrigerante"), (Refrigerante::Inundacion, "Inundación (M8)"), (Refrigerante::Niebla, "Niebla (M7)")];

static TABLA: Relaciones<N, 0> = {
    let mut r = Relaciones::nueva();
    assert!(etiqueta(&mut r, "Tipo", variante::TENUE, "tipo") == fila::TIPO_NOMBRE);
    assert!(desplegable(&mut r, "Tipo", "tipo", "tipo_elegible") == fila::TIPO);
    assert!(texto_app(&mut r, "tipo", variante::NORMAL, "tipo_fijo") == fila::TIPO_FIJO);
    assert!(etiqueta(&mut r, "elegido a mano: la sincronización no lo cambia", variante::TENUE, "tipo_manual") == fila::MANUAL);
    assert!(texto_app(&mut r, "origen", variante::TENUE, "tipo") == fila::ORIGEN);
    assert!(etiqueta(&mut r, "Comentario", variante::TENUE, "tipo") == fila::COMENTARIO_NOMBRE);
    assert!(linea(&mut r, "tipo") == fila::COMENTARIO);
    assert!(etiqueta(&mut r, "Filtro", variante::TENUE, "herramienta") == fila::FILTRO_NOMBRE);
    assert!(desplegable(&mut r, "Filtro", "filtro", "herramienta") == fila::FILTRO);
    assert!(lista(&mut r, "elegir_herramienta", "herramienta") == fila::HERRAMIENTAS);
    assert!(etiqueta(&mut r, "Ninguna herramienta con este filtro.", variante::TENUE, "sin_herramientas") == fila::SIN_HERRAMIENTAS);
    assert!(etiqueta(&mut r, "Refrigerante", variante::TENUE, "refrigerante") == fila::REFRIGERANTE_NOMBRE);
    assert!(desplegable(&mut r, "Refrigerante", "refrigerante", "refrigerante") == fila::REFRIGERANTE);
    assert!(etiqueta(&mut r, "Agujeros de", variante::TENUE, "geometria") == fila::AGUJEROS_DE_NOMBRE);
    assert!(desplegable(&mut r, "Agujeros de", "agujeros_de", "geometria") == fila::AGUJEROS_DE);
    assert!(boton(&mut r, "Todos", "todos", variante::NORMAL, "agujeros_propios") == fila::TODOS);
    assert!(boton(&mut r, "Elegir todos para quitar", "en_orden", variante::NORMAL, "agujeros_propios") == fila::EN_ORDEN);
    assert!(texto_app(&mut r, "estado", variante::TENUE, "geometria") == fila::ESTADO);
    assert!(etiqueta(&mut r, "Antes", variante::TENUE, "texto") == fila::ANTES_NOMBRE);
    assert!(linea(&mut r, "texto") == fila::ANTES);
    assert!(etiqueta(&mut r, "Después", variante::TENUE, "texto") == fila::DESPUES_NOMBRE);
    assert!(linea(&mut r, "texto") == fila::DESPUES);
    assert!(etiqueta(&mut r, "Una línea de G-code cada una, tal cual (por ejemplo M0 para parar). Vacías, nada.", variante::TENUE, "texto") == fila::TEXTO_AYUDA);
    assert!(etiqueta(&mut r, "Sube al retiro y va en rápido al punto: antes de empezar y al terminar. Vacíos, no va.", variante::TENUE, "referencia") == fila::REF_AYUDA);
    assert!(etiqueta(&mut r, "Entrada", variante::TENUE, "referencia") == fila::ENTRADA_NOMBRE);
    assert!(linea(&mut r, "referencia") == fila::ENTRADA_X);
    assert!(linea(&mut r, "referencia") == fila::ENTRADA_Y);
    assert!(etiqueta(&mut r, "Salida", variante::TENUE, "referencia") == fila::SALIDA_NOMBRE);
    assert!(linea(&mut r, "referencia") == fila::SALIDA_X);
    assert!(linea(&mut r, "referencia") == fila::SALIDA_Y);
    assert!(etiqueta(&mut r, "X", variante::TENUE, "referencia") == fila::X);
    assert!(etiqueta(&mut r, "Y", variante::TENUE, "referencia") == fila::Y);
    r
};

pub(super) fn cargar(tensores: &mut [TensorWidget]) -> Hoja<'_, N, 0> {
    Hoja::cargar(&TABLA, &FUNCIONES, &CONDICIONES, &TEXTOS, tensores, "general")
}

pub(super) fn condiciones(v: &VentanaOperacion, bib: &Biblioteca) -> u128 {
    let p = v.pagina;
    let tipo = p == Pagina::Tipo;
    let elegible = tipo && v.puede_cambiar_tipo();
    let geo = p == Pagina::Geometria;
    let c = [
        tipo,
        elegible,
        tipo && !elegible,
        elegible && v.op().tipo_manual,
        p == Pagina::Herramienta,
        p == Pagina::Herramienta && v.lista(bib).1 == 0,
        p == Pagina::Refrigerante,
        geo,
        geo && v.op().agujeros.de.is_none(),
        p == Pagina::Texto,
        p == Pagina::Referencia,
    ];
    c.iter().enumerate().fold(0, |b, (k, &si)| b | (si as u128) << k)
}

pub(super) fn lugares(v: &VentanaOperacion) -> [(u8, Rect); N] {
    let (a, x) = (v.area, v.x_derecha());
    let derecha = a.right() as i32 - 16;
    let y0 = a.y + 70;
    let t = v.rect_tipo();
    let mut c = v.rect_campo_texto(0);
    c.w = (derecha - c.x).max(80) as u32;
    let f = v.rect_filtro();
    let l = v.rect_lista();
    let s = v.rect_selector();
    let g = v.rect_agujeros_de();
    let ancho = |mut r: Rect| {
        r.w = (derecha - r.x).max(80) as u32;
        r
    };
    let (an, de) = (ancho(v.rect_campo_texto(48)), ancho(v.rect_campo_texto(49)));
    let (ex, sx) = (v.rect_campo_texto(50), v.rect_campo_texto(52));
    [
        (fila::TIPO_NOMBRE, chico(x, y0, "Tipo")),
        (fila::TIPO, t),
        (fila::TIPO_FIJO, renglon(t.x, y0, derecha)),
        (fila::MANUAL, chico(t.right() as i32 + 12, t.y + 6, "elegido a mano: la sincronización no lo cambia")),
        (fila::ORIGEN, renglon(x, y0 + 28, derecha)),
        (fila::COMENTARIO_NOMBRE, chico(x, c.y + 6, "Comentario")),
        (fila::COMENTARIO, c),
        (fila::FILTRO_NOMBRE, chico(x, f.y + 6, "Filtro")),
        (fila::FILTRO, f),
        (fila::HERRAMIENTAS, l),
        (fila::SIN_HERRAMIENTAS, chico(l.x + 12, l.y + 10, "Ninguna herramienta con este filtro.")),
        (fila::REFRIGERANTE_NOMBRE, chico(x, s.y + 6, "Refrigerante")),
        (fila::REFRIGERANTE, s),
        (fila::AGUJEROS_DE_NOMBRE, chico(x, g.y + 6, "Agujeros de")),
        (fila::AGUJEROS_DE, g),
        (fila::TODOS, v.rect_agujeros_todos()),
        (fila::EN_ORDEN, v.rect_agujeros_en_orden()),
        (fila::ESTADO, renglon(x, a.y + 158, derecha)),
        (fila::ANTES_NOMBRE, chico(x, an.y + 6, "Antes")),
        (fila::ANTES, an),
        (fila::DESPUES_NOMBRE, chico(x, de.y + 6, "Después")),
        (fila::DESPUES, de),
        (fila::TEXTO_AYUDA, renglon(x, a.y + 70, derecha)),
        (fila::REF_AYUDA, renglon(x, a.y + 70, derecha)),
        (fila::ENTRADA_NOMBRE, chico(x, ex.y + 6, "Entrada")),
        (fila::ENTRADA_X, ex),
        (fila::ENTRADA_Y, v.rect_campo_texto(51)),
        (fila::SALIDA_NOMBRE, chico(x, sx.y + 6, "Salida")),
        (fila::SALIDA_X, sx),
        (fila::SALIDA_Y, v.rect_campo_texto(53)),
        // X e Y encabezan sus columnas.
        (fila::X, chico(ex.x + 4, ex.y - 18, "X")),
        (fila::Y, chico(ex.x + 154, ex.y - 18, "Y")),
    ]
}

pub(super) fn textos(v: &VentanaOperacion, n_agujeros: usize) -> [TextoFijo<160>; 3] {
    let o = v.op();
    let mut origen = TextoFijo::vacio();
    match o.origen {
        OrigenOp::Maquinado { .. } => {
            let _ = write!(origen, "Sale de un maquinado del trabajo (capa {}).", o.op.capa.como_str());
        }
        OrigenOp::Capa(c) => {
            let _ = write!(origen, "Sale de la capa {} del dibujo.", c.como_str());
        }
        OrigenOp::Manual => origen.agregar("Agregada a mano."),
    }
    let mut estado = TextoFijo::vacio();
    let (_, elegidos) = v.grupo.agujeros_de(o);
    let total = n_agujeros;
    // El perforado perfora; las demás (circular, helicoidal, rosca) fresan.
    let hacen = if o.op.tipo == TipoOperacion::Perforado { "perforan" } else { "fresan" };
    if o.agujeros.de.is_some() {
        let _ = write!(estado, "Los mismos agujeros que esa operación ({}). Para elegir a mano, volvé a «Esta operación».", if elegidos.is_empty() { total } else { elegidos.len() });
    } else if elegidos.is_empty() {
        let _ = write!(estado, "Se {hacen} todos los de la geometría ({total}). Clic en un agujero para elegirlos a mano.");
    } else {
        let _ = write!(estado, "Se {hacen} {} de {total}, en el orden de los números. Clic suma o saca.", elegidos.len());
    }
    [TextoFijo::de(nombre_tipo(o.op.tipo)), origen, estado]
}

/// Las opciones y las filas de la hoja.
pub(super) struct Opciones {
    pub(super) herramientas: [TextoFijo<160>; MAX_LISTA],
    agujeros: [TextoFijo<128>; MAX_OPS + 2],
}

impl Renglones for Opciones {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::TIPO => TIPOS_ELEGIBLES.get(k).map(|t| nombre_tipo(*t)),
            fila::FILTRO => Filtro::TODOS.get(k).map(|f| f.nombre()),
            fila::HERRAMIENTAS => self.herramientas.get(k).map(|t| t.como_str()),
            fila::REFRIGERANTE => REFRIGERANTES.get(k).map(|r| r.1),
            fila::AGUJEROS_DE => self.agujeros.get(k).map(|t| t.como_str()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

pub(super) fn opciones(v: &VentanaOperacion, bib: &Biblioteca) -> Opciones {
    let mut o = Opciones { herramientas: [TextoFijo::vacio(); MAX_LISTA], agujeros: [TextoFijo::vacio(); MAX_OPS + 2] };
    let (l, n) = v.lista(bib);
    for (k, &t) in l[..n].iter().enumerate() {
        let Some(h) = bib.buscar(t) else { continue };
        let mut b = [0u8; 48];
        let _ = write!(o.herramientas[k], "T{}   {}   Ø{}   ·   ", h.numero_t, h.herramienta.nombre.como_str(), h.herramienta.diametro.escribir_corto(3, &mut b));
        let _ = write!(o.herramientas[k], "{} mm/min   {} rpm", h.corte.avance.escribir_corto(3, &mut b), h.corte.rpm);
        // Lo del taller: de dónde salen las rpm y el avance, y su comentario.
        if let Some(vc) = h.corte.vc {
            let _ = write!(o.herramientas[k], "   (Vc {}", vc.escribir_corto(3, &mut b));
            match h.corte.fz {
                Some(fz) => {
                    let _ = write!(o.herramientas[k], ", fz {})", fz.escribir_corto(3, &mut b));
                }
                None => o.herramientas[k].agregar(")"),
            }
        } else if let Some(fz) = h.corte.fz {
            let _ = write!(o.herramientas[k], "   (fz {})", fz.escribir_corto(3, &mut b));
        }
        if !h.comentario.esta_en_blanco() {
            let _ = write!(o.herramientas[k], "   ·   {}", h.comentario.como_str());
        }
    }
    let (cand, m, _, no_esta) = v.origenes_de_agujeros();
    o.agujeros[0] = TextoFijo::de("Esta operación");
    for (k, &j) in cand[..m].iter().enumerate() {
        let t = v.grupo.titulo(j);
        o.agujeros[k + 1] = TextoFijo::de(t.como_str());
    }
    if no_esta {
        o.agujeros[m + 1] = TextoFijo::de("(una operación que ya no está)");
    }
    o
}

/// Las desplegables y la lista dicen lo que tiene la operación.
pub(super) fn sincronizar(v: &mut VentanaOperacion, bib: &Biblioteca) {
    let tipo = TIPOS_ELEGIBLES.iter().position(|t| *t == v.op().op.tipo).unwrap_or(0);
    let filtro = Filtro::TODOS.iter().position(|f| *f == v.filtro).unwrap_or(0);
    let refrigerante = REFRIGERANTES.iter().position(|r| r.0 == v.op().op.refrigerante).unwrap_or(0);
    let (l, n) = v.lista(bib);
    let herramienta = l[..n].iter().position(|&t| t == v.op().op.herramienta);
    let (_, m, elegido, no_esta) = v.origenes_de_agujeros();
    let h = &mut v.general;
    h.elegir(fila::TIPO, TIPOS_ELEGIBLES.len(), tipo);
    h.elegir(fila::FILTRO, Filtro::TODOS.len(), filtro);
    h.elegir(fila::REFRIGERANTE, REFRIGERANTES.len(), refrigerante);
    h.elegir(fila::AGUJEROS_DE, m + 1 + no_esta as usize, elegido);
    let _ = h.d.poner_cuantos(fila::HERRAMIENTAS, n, herramienta);
}

/// Lo que hace cada función de la hoja (`false`: no es de la hoja).
pub(super) fn ejecutar(v: &mut VentanaOperacion, nombre: &str, bib: &Biblioteca, dib: &super::Dibujo) -> bool {
    match nombre {
        "tipo" => {
            let k = v.general.indice(fila::TIPO).min(TIPOS_ELEGIBLES.len() - 1);
            v.poner_tipo(TIPOS_ELEGIBLES[k]);
        }
        "filtro" => v.filtro = Filtro::TODOS[v.general.indice(fila::FILTRO).min(Filtro::TODOS.len() - 1)],
        "elegir_herramienta" => {
            let (l, n) = v.lista(bib);
            if let Some(k) = v.general.d.elegido(fila::HERRAMIENTAS).filter(|&k| k < n) {
                v.op_mut().op.herramienta = l[k];
            }
        }
        "refrigerante" => v.op_mut().op.refrigerante = REFRIGERANTES[v.general.indice(fila::REFRIGERANTE).min(REFRIGERANTES.len() - 1)].0,
        "agujeros_de" => {
            let (cand, m, _, _) = v.origenes_de_agujeros();
            match v.general.indice(fila::AGUJEROS_DE) {
                0 => v.op_mut().agujeros.de = None,
                k if k <= m => {
                    let de = v.grupo.ops()[cand[k - 1]].origen;
                    v.op_mut().agujeros.de = Some(de);
                }
                // La opción de más (la que ya no está) no cambia nada.
                _ => {}
            }
        }
        "todos" => {
            let de = v.op().agujeros.de;
            v.op_mut().agujeros = Agujeros { de, ..Agujeros::TODOS };
        }
        "en_orden" => {
            let (pv, n, total) = v.candidatos(dib);
            if total > MAX_ELEGIDOS {
                v.error = TextoFijo::vacio();
                let _ = write!(v.error, "Hay {total} agujeros: a mano se eligen hasta {MAX_ELEGIDOS}.");
            } else {
                let a = &mut v.op_mut().agujeros;
                *a = Agujeros { de: None, ..Agujeros::TODOS };
                for q in &pv[..n] {
                    a.alternar(huella_punto(*q));
                }
            }
        }
        _ => return false,
    }
    true
}
