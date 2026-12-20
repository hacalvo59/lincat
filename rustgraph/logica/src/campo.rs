//! El campo de texto: dónde guarda su texto en el tensor y sus funciones (los números 50 a 52
//! del catálogo de Funciones).
//!
//! El texto vive en el tensor: hasta 256 bytes de UTF-8 (acentos y eñes incluidos; sin letras
//! de control) en la capa Reserva (16 por casilla, en las casillas 1 a 16; el largo en la 17), y
//! el cursor, el ancla de la selección, lo corrido y el modo (con la tecla muerta que espera,
//! desde el bit 8) en la capa Contenido. Se escribe con el teclado de la entrada. Escribir, borrar, mover el cursor o seleccionar lo
//! hace el campo de siempre (`rustgraph_entrada_texto::Campo`): cada función lo arma con lo que
//! hay en el tensor, le pasa el suceso y guarda lo que quedó. La regla de cómo se edita está en
//! un solo lugar; el estado, en el tensor.

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_catalogo::{aviso, capa};
use rustgraph_entrada_texto::{Campo, PartesCampo, CAP_MAX};
use rustgraph_teclado::codigo;

/// Bytes del texto, como mucho.
pub const MAX_TEXTO: usize = CAP_MAX;
/// La casilla de la Reserva donde va el largo del texto.
const CASILLA_LARGO: u8 = 1 + (CAP_MAX / 16) as u8;
/// El modo: contraseña (se ven asteriscos).
pub const CONTRASENA: i64 = 1;
/// El modo: varios renglones (Enter salta de renglón; el texto se envuelve).
pub const MULTILINEA: i64 = 2;
/// Desde este bit del modo, la tecla muerta que espera su letra (0: ninguna).
const BIT_MUERTA: u32 = 8;

/// El lugar del campo, en píxeles.
pub fn lugar(t: &TensorWidget) -> Rect {
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
}

/// El campo que guarda el tensor (con el foco del estado). Si lo guardado no es un campo (un
/// tensor sin llenar), uno vacío.
pub fn campo(t: &TensorWidget) -> Campo {
    let mut texto = [0u8; CAP_MAX];
    for (k, trozo) in texto.chunks_mut(16).enumerate() {
        let c = t.leer(Dir::nueva(capa::RESERVA, 1 + k as u8)).0 as u128;
        trozo.copy_from_slice(&c.to_le_bytes());
    }
    let modo = t.entero_cn(cn::MODO);
    let p = PartesCampo {
        texto,
        largo: t.leer(Dir::nueva(capa::RESERVA, CASILLA_LARGO)).piso().clamp(0, CAP_MAX as i64) as usize,
        cursor: t.entero_cn(cn::CURSOR).max(0) as usize,
        ancla: t.entero_cn(cn::ANCLA).max(0) as usize,
        contrasena: modo & CONTRASENA != 0,
        multilinea: modo & MULTILINEA != 0,
        foco: t.bits(c0::ESTADO) & estado::FOCO != 0,
        desp: t.entero_cn(cn::DESP) as i32,
        despv: t.entero_cn(cn::DESPV) as i32,
        ancho_util: t.entero_cn(cn::ANCHO_UTIL) as i32,
        muerta: char::from_u32((modo >> BIT_MUERTA) as u32).filter(|&c| c != '\0'),
    };
    Campo::de_partes(&p).unwrap_or_else(|| {
        let mut c = Campo::nuevo();
        c.poner_foco(p.foco);
        c
    })
}

/// Guarda el campo en el tensor (menos el foco, que es del estado).
pub(crate) fn guardar(t: &mut TensorWidget, c: &Campo) {
    let p = c.partes();
    for (k, trozo) in p.texto.chunks(16).enumerate() {
        let mut b = [0u8; 16];
        b.copy_from_slice(trozo);
        assert!(t.escribir(Dir::nueva(capa::RESERVA, 1 + k as u8), Q64(u128::from_le_bytes(b) as i128)), "la casilla existe");
    }
    assert!(t.escribir(Dir::nueva(capa::RESERVA, CASILLA_LARGO), Q64::de_entero(p.largo as i64)), "la casilla existe");
    t.poner_entero_cn(cn::CURSOR, p.cursor as i64);
    t.poner_entero_cn(cn::ANCLA, p.ancla as i64);
    let muerta = p.muerta.map_or(0, |c| c as i64) << BIT_MUERTA;
    t.poner_entero_cn(cn::MODO, muerta | if p.contrasena { CONTRASENA } else { 0 } | if p.multilinea { MULTILINEA } else { 0 });
    t.poner_entero_cn(cn::DESP, p.desp as i64);
    t.poner_entero_cn(cn::DESPV, p.despv as i64);
    t.poner_entero_cn(cn::ANCHO_UTIL, p.ancho_util as i64);
}

fn punto(e: &Entrada) -> Point2D {
    Point2D::new(e.x.piso() as i32, e.y.piso() as i32)
}

/// `ESCRIBIR`: con el foco, la tecla va al campo con el teclado de la entrada (escribe con
/// acentos, eñes y teclas muertas, borra, mueve el cursor; con Mayús extiende la selección). Si la tomó, queda tomada; si cambió el texto, avisa «cambiado».
/// Enter en un campo de una línea avisa «aceptar» (lo que haga la app: buscar, renombrar).
pub(crate) fn escribir(t: &mut TensorWidget, e: &Entrada) {
    let Suceso::Tecla(k) = e.suceso else { return };
    if !(t.visible() && t.bits(c0::ESTADO) & estado::FOCO != 0) {
        return;
    }
    let mut c = campo(t);
    if matches!(k, codigo::ENTER | codigo::KP_ENTER) && !c.es_multilinea() {
        t.con_bits(c0::AVISO, 1 << aviso::ACEPTAR, true);
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
        return;
    }
    teclear(t, &mut c, k, e);
}

/// Le pasa la tecla `k` al campo `c` (leído de `t`); si la tomó, queda tomada y se guarda, y
/// si cambió el texto avisa «cambiado». (La usa también el diálogo que pide un texto.)
pub(crate) fn teclear(t: &mut TensorWidget, c: &mut Campo, k: u32, e: &Entrada) {
    let antes = c.partes();
    // El teclado de la app; la Mayús, la del teclado o la que dijo la entrada.
    let mut teclado = e.teclado;
    teclado.mayus |= e.mayus;
    if c.procesar_tecla_con(k, &teclado) {
        let p = c.partes();
        if p.largo != antes.largo || p.texto[..p.largo] != antes.texto[..antes.largo] {
            t.con_bits(c0::AVISO, 1 << aviso::CAMBIADO, true);
        }
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
        guardar(t, c);
    }
}

/// `SELECCIONAR_CON_EL_RATON`: un clic adentro deja el cursor donde cae (y lo deja apretado);
/// mover el puntero apretado selecciona desde ahí; soltar lo suelta.
pub(crate) fn seleccionar_con_el_raton(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() {
        seleccionar_en(t, e, lugar(t));
    }
}

/// El ratón en un campo que está en `r`: el clic adentro deja el cursor (y lo deja apretado),
/// moverse apretado selecciona, soltar lo suelta. (La usa también el diálogo que pide un texto.)
pub(crate) fn seleccionar_en(t: &mut TensorWidget, e: &Entrada, r: Rect) {
    match e.suceso {
        Suceso::Clic if r.contains(punto(e)) => {
            let mut c = campo(t);
            c.clic(punto(e), r);
            guardar(t, &c);
            t.poner_entero_cn(cn::APRETADA, 1);
        }
        Suceso::Movio if t.entero_cn(cn::APRETADA) == 1 => {
            let mut c = campo(t);
            c.arrastrar_a(punto(e), r);
            guardar(t, &c);
        }
        Suceso::Suelto => t.poner_entero_cn(cn::APRETADA, 0),
        _ => {}
    }
}

/// `AJUSTAR_LA_VISTA`: corre el texto para que el cursor se vea (como hacía el dibujo) y guarda
/// el momento de la vuelta, del que sale el parpadeo del cursor.
pub(crate) fn ajustar_la_vista(t: &mut TensorWidget, e: &Entrada) {
    ajustar_en(t, e, lugar(t));
}

/// Corre el texto del campo que está en `r` para que el cursor se vea y guarda el momento de la
/// vuelta. (La usa también el diálogo que pide un texto.)
pub(crate) fn ajustar_en(t: &mut TensorWidget, e: &Entrada, r: Rect) {
    let mut c = campo(t);
    c.ajustar(r);
    guardar(t, &c);
    t.poner_entero_cn(cn::ULTIMO_NS, e.ns.min(i64::MAX as u64) as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_campo_va_y_vuelve_del_tensor_igual() {
        let mut t = TensorWidget::nuevo();
        // Un tensor sin llenar es un campo vacío.
        assert_eq!(campo(&t).texto(), "");
        let mut c = Campo::nuevo();
        let largo = "abcdefghij".repeat(25);
        assert!(c.con_texto(&largo).unwrap());
        c.mover(-3, false);
        c.mover(-2, true);
        guardar(&mut t, &c);
        let d = campo(&t);
        assert_eq!(d.texto(), largo);
        assert_eq!(d.partes(), c.partes());
        // Con contraseña y el foco del estado.
        c.poner_contrasena(true);
        guardar(&mut t, &c);
        t.con_bits(c0::ESTADO, estado::FOCO, true);
        let d = campo(&t);
        assert!(d.es_contrasena() && d.tiene_foco());
        // El texto no pisa la variante de la Reserva (casilla 0).
        assert_eq!(t.variante(capa::RESERVA), 0);
    }
}
