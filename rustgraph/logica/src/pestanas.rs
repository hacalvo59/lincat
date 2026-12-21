//! Las pestañas: su geometría y sus funciones (los números 30 a 36 del catálogo de Funciones).
//!
//! Los títulos son de la app (los archivos abiertos): la app se los da al director con
//! `poner_renglones`, que mide el ancho de cada uno y lo deja en el tensor. Desde ahí todo sale
//! del tensor: dónde cae cada pestaña, cuál está bajo el puntero, cuál está elegida, desde cuál
//! se ve, cuál se está arrastrando. El dibujo usa la misma geometría ([`lugares`]).

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget, NINGUNO};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, capa};

/// Pestañas a lo sumo: un byte de ancho por pestaña en las casillas `ANCHOS` (4 × 16).
pub const MAX_PESTANAS: usize = 64;
/// El alto de la barra de pestañas.
pub const ALTO_PESTANAS: i64 = 30;
/// Entre el borde de la pestaña y su texto.
pub const RELLENO: i64 = 10;
/// El lado de la «×» (y del punto de «sin guardar»).
pub const LADO_CERRAR: i64 = 16;
/// El ancho de cada flecha (`<` y `>`), cuando no entran todas.
pub const ANCHO_FLECHA: i64 = 22;
/// El ancho máximo de una pestaña.
pub const ANCHO_MAX: i64 = 220;
/// Lo que hay que correr el puntero, apretado, para que empiece a arrastrar.
pub const UMBRAL_ARRASTRE: i64 = 4;

/// El ancho de la pestaña de un título que mide `texto` píxeles.
pub const fn ancho_de(texto: i64) -> i64 {
    let a = texto + 2 * RELLENO + LADO_CERRAR + 4;
    if a < ANCHO_MAX { a } else { ANCHO_MAX }
}

/// El ancho de la pestaña `k` (lo dejó el director).
pub fn ancho(t: &TensorWidget, k: usize) -> i64 {
    if k >= MAX_PESTANAS {
        return 0;
    }
    let c = bits_cn(t, cn_anchos(k));
    ((c >> (8 * (k % 16))) & 0xFF) as i64
}

/// Los 128 bits crudos de una casilla de la capa Contenido.
pub fn bits_cn(t: &TensorWidget, casilla: u8) -> u128 {
    t.leer(Dir::nueva(capa::CONTENIDO, casilla)).0 as u128
}

pub(crate) fn poner_bits_cn(t: &mut TensorWidget, casilla: u8, v: u128) {
    assert!(t.escribir(Dir::nueva(capa::CONTENIDO, casilla), Q64(v as i128)), "la casilla existe");
}

fn cn_anchos(k: usize) -> u8 {
    cn::ANCHOS + (k / 16) as u8
}

/// Pone el ancho de la pestaña `k` (de 0 a 255).
pub(crate) fn poner_ancho(t: &mut TensorWidget, k: usize, a: i64) {
    if k >= MAX_PESTANAS {
        return;
    }
    let c = bits_cn(t, cn_anchos(k));
    let corre = 8 * (k % 16);
    let nuevo = (c & !(0xFFu128 << corre)) | ((a.clamp(0, 255) as u128) << corre);
    poner_bits_cn(t, cn_anchos(k), nuevo);
}

/// Un entero de la capa Contenido.
pub fn entero(t: &TensorWidget, casilla: u8) -> i64 {
    t.leer(Dir::nueva(capa::CONTENIDO, casilla)).piso()
}

pub(crate) fn poner(t: &mut TensorWidget, casilla: u8, v: i64) {
    assert!(t.escribir(Dir::nueva(capa::CONTENIDO, casilla), Q64::de_entero(v)), "la casilla existe");
}

/// Cuántas pestañas hay.
pub fn cuantas(t: &TensorWidget) -> usize {
    t.entero(c0::RENGLONES).clamp(0, MAX_PESTANAS as i64) as usize
}

/// El lugar de la barra, en píxeles.
fn area(t: &TensorWidget) -> [i64; 4] {
    t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso())
}

/// ¿No entran todas? (entonces van las flechas a la derecha).
pub fn sobran(t: &TensorWidget) -> bool {
    (0..cuantas(t)).map(|k| ancho(t, k)).sum::<i64>() > area(t)[2]
}

/// Recorre las pestañas que se ven, desde la primera que se ve: (número, x, y, ancho, alto).
/// La primera entra siempre, aunque no quepa.
pub fn lugares(t: &TensorWidget, mut f: impl FnMut(usize, [i64; 4])) {
    let [ax, ay, aw, ah] = area(t);
    let limite = ax + aw - if sobran(t) { 2 * ANCHO_FLECHA } else { 0 };
    let desde = entero(t, cn::DESDE).max(0) as usize;
    let mut x = ax;
    for k in desde..cuantas(t) {
        let w = ancho(t, k);
        if x + w > limite && k > desde {
            break;
        }
        f(k, [x, ay, w, ah]);
        x += w;
    }
}

/// La pestaña que está en (x, y), con su lugar.
pub fn en(t: &TensorWidget, x: i64, y: i64) -> Option<(usize, [i64; 4])> {
    let mut r = None;
    lugares(t, |k, l| {
        if x >= l[0] && x < l[0] + l[2] && y >= l[1] && y < l[1] + l[3] {
            r = Some((k, l));
        }
    });
    r
}

/// La «×» de la pestaña que está en `l`.
pub const fn cerrar_de(l: [i64; 4]) -> [i64; 4] {
    [l[0] + l[2] - RELLENO / 2 - LADO_CERRAR, l[1] + (l[3] - LADO_CERRAR) / 2, LADO_CERRAR, LADO_CERRAR]
}

const fn adentro(x: i64, y: i64, r: [i64; 4]) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn esta(t: &TensorWidget, bit: u128) -> bool {
    t.bits(c0::ESTADO) & bit != 0
}

fn px(e: &Entrada) -> (i64, i64) {
    (e.x.piso(), e.y.piso())
}

/// `MARCAR_PESTANA`: cuando el puntero se mueve, guarda dónde quedó y marca la pestaña que está
/// debajo (o ninguna) y si está sobre su «×» (`SOBRE_CERRAR`). Al final de la vuelta se vuelve
/// a marcar ([`traer_la_elegida`]), por si las pestañas se corrieron debajo del puntero.
pub(crate) fn marcar_pestana(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso != Suceso::Movio {
        return;
    }
    t.poner_entero_cn(cn::PUNTERO_X, e.x.piso());
    t.poner_entero_cn(cn::PUNTERO_Y, e.y.piso());
    remarcar(t);
}

/// Marca la pestaña que está debajo de donde quedó el puntero.
fn remarcar(t: &mut TensorWidget) {
    let (x, y) = (t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y));
    let (k, cerrar) = match en(t, x, y) {
        Some((k, l)) => (k as i64, adentro(x, y, cerrar_de(l))),
        None => (NINGUNO, false),
    };
    t.poner_entero(c0::MARCADO, k);
    t.con_bits(c0::ESTADO, estado::SOBRE_CERRAR, cerrar);
}

/// `TOCAR_PESTANA`: un clic encima. En las flechas (si no entran todas) corre las pestañas de
/// a una; en la «×» de una pestaña avisa «cerrar» (cuál, en `PEDIDO`); en una pestaña la
/// elige, avisa «tocado» y la deja apretada (por si se arrastra).
pub(crate) fn tocar_pestana(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::Clic && esta(t, estado::ENCIMA)) {
        return;
    }
    let (x, y) = px(e);
    if sobran(t) {
        let [ax, _, aw, _] = area(t);
        let xf = ax + aw - 2 * ANCHO_FLECHA;
        if x >= xf {
            let desde = entero(t, cn::DESDE);
            if x < xf + ANCHO_FLECHA {
                poner(t, cn::DESDE, (desde - 1).max(0));
            } else if desde + 1 < cuantas(t) as i64 {
                poner(t, cn::DESDE, desde + 1);
            }
            return;
        }
    }
    let Some((k, l)) = en(t, x, y) else { return };
    if adentro(x, y, cerrar_de(l)) {
        poner(t, cn::PEDIDO, k as i64);
        t.con_bits(c0::AVISO, 1 << aviso::CERRAR, true);
        return;
    }
    t.poner_entero(c0::ELEGIDO, k as i64);
    poner(t, cn::APRETADA, k as i64);
    poner(t, cn::X0, x);
    t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
}

/// `CERRAR_CON_EL_MEDIO`: un clic con el botón del medio en una pestaña avisa «cerrar».
pub(crate) fn cerrar_con_el_medio(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::ClicMedio) {
        return;
    }
    let (x, y) = px(e);
    if let Some((k, _)) = en(t, x, y) {
        poner(t, cn::PEDIDO, k as i64);
        t.con_bits(c0::AVISO, 1 << aviso::CERRAR, true);
    }
}

/// `MENU_DE_LA_PESTANA`: un clic derecho en una pestaña avisa «menú» (cuál, en `PEDIDO`; dónde,
/// el puntero de la vuelta).
pub(crate) fn menu_de_la_pestana(t: &mut TensorWidget, e: &Entrada) {
    if !(t.visible() && e.suceso == Suceso::ClicDerecho) {
        return;
    }
    let (x, y) = px(e);
    if let Some((k, _)) = en(t, x, y) {
        poner(t, cn::PEDIDO, k as i64);
        t.con_bits(c0::AVISO, 1 << aviso::MENU, true);
    }
}

/// `ARRASTRAR_PESTANA`: con una pestaña apretada, correr el puntero más de
/// [`UMBRAL_ARRASTRE`] píxeles a lo ancho empieza a arrastrar; soltar sobre otra pestaña la
/// mueve ahí (corre los anchos y las marcas, la deja elegida) y avisa «movido»: de dónde en
/// `DE`, adónde en `PEDIDO`. La app mueve sus títulos igual. Al soltar se olvida lo apretado.
pub(crate) fn arrastrar_pestana(t: &mut TensorWidget, e: &Entrada) {
    let apretada = entero(t, cn::APRETADA);
    match e.suceso {
        Suceso::Movio if apretada >= 0 => {
            if (e.x.piso() - entero(t, cn::X0)).abs() > UMBRAL_ARRASTRE {
                t.con_bits(c0::ESTADO, estado::ARRASTRANDO, true);
            }
        }
        Suceso::Suelto => {
            let arrastraba = esta(t, estado::ARRASTRANDO);
            poner(t, cn::APRETADA, NINGUNO);
            t.con_bits(c0::ESTADO, estado::ARRASTRANDO, false);
            let ay = area(t)[1];
            let Some((a, _)) = en(t, e.x.piso(), ay + 1) else { return };
            if apretada < 0 || !arrastraba || a as i64 == apretada {
                return;
            }
            mover(t, apretada as usize, a);
            t.poner_entero(c0::ELEGIDO, a as i64);
            poner(t, cn::DE, apretada);
            poner(t, cn::PEDIDO, a as i64);
            t.con_bits(c0::AVISO, 1 << aviso::MOVIDO, true);
        }
        _ => {}
    }
}

/// Lleva la pestaña `de` al lugar `a` (lo que hay en el medio se corre uno): su ancho y su
/// marca.
fn mover(t: &mut TensorWidget, de: usize, a: usize) {
    let marcas = bits_cn(t, cn::MARCAS);
    let w = ancho(t, de);
    let m = (marcas >> de) & 1;
    let mut nuevas = marcas;
    if de < a {
        for k in de..a {
            poner_ancho(t, k, ancho(t, k + 1));
            nuevas = (nuevas & !(1 << k)) | (((marcas >> (k + 1)) & 1) << k);
        }
    } else {
        for k in (a + 1..=de).rev() {
            poner_ancho(t, k, ancho(t, k - 1));
            nuevas = (nuevas & !(1 << k)) | (((marcas >> (k - 1)) & 1) << k);
        }
    }
    poner_ancho(t, a, w);
    nuevas = (nuevas & !(1 << a)) | (m << a);
    poner_bits_cn(t, cn::MARCAS, nuevas);
}

/// `CORRER_PESTANAS_CON_LA_RUEDA`: con el puntero encima, la rueda corre la primera que se ve
/// (de 0 a la última).
pub(crate) fn correr_pestanas_con_la_rueda(t: &mut TensorWidget, e: &Entrada) {
    if let Suceso::Rueda(d) = e.suceso {
        if t.visible() && esta(t, estado::ENCIMA) {
            let max = (cuantas(t) as i64 - 1).max(0);
            poner(t, cn::DESDE, (entero(t, cn::DESDE) - d as i64).clamp(0, max));
        }
    }
}

/// `TRAER_LA_ELEGIDA`: si la elegida cambió desde la última vez (se eligió otra, se movió, se
/// cerró una), corre las pestañas lo justo para que se vea; y vuelve a marcar la que quedó bajo
/// el puntero. Si no cambió, no las corre: así las flechas y la rueda pueden alejarse de ella.
pub(crate) fn traer_la_elegida(t: &mut TensorWidget, _e: &Entrada) {
    let elegida = t.entero(c0::ELEGIDO);
    if elegida != entero(t, cn::ULTIMO) {
        traer(t);
        poner(t, cn::ULTIMO, elegida);
    }
    remarcar(t);
}

/// Que la elegida se vea (lo hace también el director al recibir los renglones).
pub(crate) fn traer(t: &mut TensorWidget) {
    let elegida = t.entero(c0::ELEGIDO);
    if elegida < 0 || elegida as usize >= cuantas(t) {
        return;
    }
    if elegida < entero(t, cn::DESDE) {
        poner(t, cn::DESDE, elegida);
    }
    loop {
        let mut ve = false;
        lugares(t, |k, _| ve |= k as i64 == elegida);
        let desde = entero(t, cn::DESDE);
        if ve || desde >= elegida {
            break;
        }
        poner(t, cn::DESDE, desde + 1);
    }
}
