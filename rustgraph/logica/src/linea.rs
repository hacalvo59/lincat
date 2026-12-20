//! El campo de una línea con UTF-8: dónde guarda su texto en el tensor y su función (el número
//! 60 del catálogo de Funciones).
//!
//! El texto vive en el tensor: hasta 255 bytes de UTF-8 en la capa Reserva (16 por casilla, en
//! las casillas 1 a 16; el largo en la 17), el cursor en la casilla `CURSOR` de la capa
//! Contenido y, en la casilla `MODO`, si se ve oculto, si acepta la «/» y la tecla muerta que
//! espera su letra. Escribir lo hace el campo de siempre (`rustgraph_entrada_texto::linea`):
//! la función lo arma con lo que hay en el tensor, le pasa la tecla con el teclado de la
//! entrada y guarda lo que quedó.

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_catalogo::{aviso, capa};
use rustgraph_entrada_texto::linea::{CampoLinea, PartesLinea, CAP_CAMPO};
use rustgraph_teclado::codigo;

/// Bytes del texto, como mucho.
pub const MAX_TEXTO: usize = CAP_CAMPO;
/// La casilla de la Reserva donde va el largo del texto.
const CASILLA_LARGO: u8 = 17;
/// El modo: lo escrito se ve como puntos (una clave).
pub const OCULTO: i64 = 1;
/// El modo: acepta la «/» (un mensaje; en un nombre de archivo no va).
pub const CON_BARRA: i64 = 2;
/// En el modo, desde este bit: la tecla muerta que espera (su código de carácter; 0, ninguna).
const BIT_MUERTA: u32 = 8;

/// El lugar del campo, en píxeles.
pub fn lugar(t: &TensorWidget) -> Rect {
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
}

/// El campo que guarda el tensor (con el foco del estado). Si lo guardado no es un campo (un
/// tensor sin llenar), uno vacío.
pub fn linea(t: &TensorWidget) -> CampoLinea {
    let mut bytes = [0u8; 256];
    for (k, trozo) in bytes.chunks_mut(16).enumerate() {
        let c = t.leer(Dir::nueva(capa::RESERVA, 1 + k as u8)).0 as u128;
        trozo.copy_from_slice(&c.to_le_bytes());
    }
    let mut texto = [0u8; CAP_CAMPO];
    texto.copy_from_slice(&bytes[..CAP_CAMPO]);
    let modo = t.entero_cn(cn::MODO);
    let p = PartesLinea {
        texto,
        largo: t.leer(Dir::nueva(capa::RESERVA, CASILLA_LARGO)).piso().clamp(0, CAP_CAMPO as i64) as usize,
        cursor: t.entero_cn(cn::CURSOR).max(0) as usize,
        muerta: char::from_u32((modo >> BIT_MUERTA) as u32).filter(|&c| c != '\0'),
        oculto: modo & OCULTO != 0,
        con_barra: modo & CON_BARRA != 0,
    };
    let mut c = CampoLinea::de_partes(&p).unwrap_or_default();
    c.foco = t.bits(c0::ESTADO) & estado::FOCO != 0;
    c
}

/// Guarda el campo en el tensor (menos el foco, que es del estado). Solo los bytes del texto:
/// lo que el campo tenga después (lo borrado, una clave vieja) queda en cero en el tensor.
pub(crate) fn guardar(t: &mut TensorWidget, c: &CampoLinea) {
    let p = c.partes();
    let mut bytes = [0u8; 256];
    let largo = p.largo.min(CAP_CAMPO);
    bytes[..largo].copy_from_slice(&p.texto[..largo]);
    for (k, trozo) in bytes.chunks(16).enumerate() {
        let mut b = [0u8; 16];
        b.copy_from_slice(trozo);
        assert!(t.escribir(Dir::nueva(capa::RESERVA, 1 + k as u8), Q64(u128::from_le_bytes(b) as i128)), "la casilla existe");
    }
    assert!(t.escribir(Dir::nueva(capa::RESERVA, CASILLA_LARGO), Q64::de_entero(p.largo as i64)), "la casilla existe");
    t.poner_entero_cn(cn::CURSOR, p.cursor as i64);
    let muerta = p.muerta.map_or(0, |c| c as i64) << BIT_MUERTA;
    t.poner_entero_cn(cn::MODO, muerta | if p.oculto { OCULTO } else { 0 } | if p.con_barra { CON_BARRA } else { 0 });
}

/// `ESCRIBIR_EN_LA_LINEA`: con el foco, la tecla va al campo con el teclado de la entrada
/// (escribe con acentos y eñes, espera la letra de una tecla muerta, borra, mueve el cursor).
/// Si la tomó, queda tomada; si cambió el texto, avisa «cambiado». Enter avisa «aceptar».
pub(crate) fn escribir_en_la_linea(t: &mut TensorWidget, e: &Entrada) {
    let Suceso::Tecla(k) = e.suceso else { return };
    if !(t.visible() && t.bits(c0::ESTADO) & estado::FOCO != 0) {
        return;
    }
    if matches!(k, codigo::ENTER | codigo::KP_ENTER) {
        t.con_bits(c0::AVISO, 1 << aviso::ACEPTAR, true);
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
        return;
    }
    let mut c = linea(t);
    let antes = c.partes();
    let movio = c.tecla(k, &e.teclado);
    let despues = c.partes();
    // Suya si hizo algo: escribió, borró, movió el cursor o dejó una tecla muerta esperando.
    if movio || despues != antes {
        if despues.texto[..despues.largo] != antes.texto[..antes.largo] {
            t.con_bits(c0::AVISO, 1 << aviso::CAMBIADO, true);
        }
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
        guardar(t, &c);
    }
}
