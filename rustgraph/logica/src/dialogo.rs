//! El diálogo: su geometría y sus funciones (los números 47 a 49 del catálogo de Funciones;
//! el que pide un texto suma las suyas en `pedir`).
//!
//! Una caja en el medio de su lugar (casi siempre la pantalla entera) que pide atención: un
//! ícono, el título (su etiqueta), el texto que da la app al abrirlo (`abrir_dialogo`) y de uno
//! a tres botones, que son sus opciones (cada uno lleva a su función). Mientras está abierto,
//! todo suceso es suyo: lo de abajo no ve nada.
//!
//! El texto no se guarda: el director lo parte en renglones al abrir (para saber el alto de la
//! caja) y la app lo vuelve a dar al dibujar, como los títulos de las pestañas.

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, Dir, TensorWidget, NINGUNO, VIVO};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, capa};
use rustgraph_teclado::codigo;

/// El ancho de la caja (si entra).
pub const ANCHO: i64 = 440;
/// El relleno de adentro.
pub const RELLENO: i64 = 18;
/// El alto de los botones.
pub const ALTO_BOTON: i64 = 32;
/// El ancho de los botones.
pub const ANCHO_BOTON: i64 = 110;
/// El alto de cada renglón del texto.
pub const ALTO_RENGLON: i64 = 22;
/// El alto del título (con su ícono).
pub const ALTO_TITULO: i64 = 28;
/// Caracteres por renglón del texto.
pub const COLS: usize = 52;
/// Renglones del texto, como mucho.
pub const RENGLONES: usize = 10;
/// Bytes del texto, como mucho.
pub const MAX_TEXTO: usize = 512;
/// Botones, como mucho.
pub const MAX_BOTONES: usize = 3;
/// Lo que crece la caja del diálogo que pide un texto, por su campo.
pub const ALTO_LUGAR_CAMPO: i64 = 40;
/// El alto del campo del diálogo que pide un texto.
pub const ALTO_CAMPO: i64 = 32;

/// Parte `t` en renglones de a lo sumo [`COLS`] caracteres (corta en el último blanco y en los
/// saltos) y llama a `f` con cada uno; devuelve cuántos son.
pub fn partir(t: &str, mut f: impl FnMut(usize, &str)) -> usize {
    let mut k = 0;
    for parrafo in t.split('\n') {
        let mut resto = parrafo;
        loop {
            let mut corte = resto.len();
            let mut blanco = None;
            for (n, (i, c)) in resto.char_indices().enumerate() {
                if n == COLS {
                    corte = blanco.unwrap_or(i);
                    break;
                }
                if c == ' ' {
                    blanco = Some(i);
                }
            }
            f(k, &resto[..corte]);
            k += 1;
            resto = resto[corte..].trim_start_matches(' ');
            if resto.is_empty() {
                break;
            }
        }
    }
    k
}

/// La caja de un diálogo con `lineas` renglones de texto (y un campo, si `con_campo`), en
/// `lugar` ([x, y, ancho, alto]): de [`ANCHO`] (o lo que entre, menos 20), centrada a lo ancho
/// y a un tercio de alto.
pub const fn caja_en(lugar: [i64; 4], lineas: i64, con_campo: bool) -> [i64; 4] {
    let campo = if con_campo { ALTO_LUGAR_CAMPO } else { 0 };
    let h = RELLENO + ALTO_TITULO + lineas * ALTO_RENGLON + campo + 16 + ALTO_BOTON + RELLENO;
    let w = if ANCHO < lugar[2] - 20 { ANCHO } else { lugar[2] - 20 };
    [lugar[0] + (lugar[2] - w) / 2, lugar[1] + (lugar[3] - h) / 3, w, h]
}

/// La caja, en píxeles (la puso el director al abrirlo, en la `ZONA` de Contenido).
pub fn caja(t: &TensorWidget) -> [i64; 4] {
    t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso())
}

/// El campo del diálogo que pide un texto: debajo de los `lineas` renglones, de lado a lado.
pub const fn campo_en(caja: [i64; 4], lineas: i64) -> [i64; 4] {
    [caja[0] + RELLENO, caja[1] + RELLENO + ALTO_TITULO + lineas * ALTO_RENGLON + 4, caja[2] - 2 * RELLENO, ALTO_CAMPO]
}

/// El campo del diálogo que pide un texto, en píxeles (con la caja y los renglones del tensor).
pub fn campo(t: &TensorWidget) -> motor::Rect {
    let [x, y, w, h] = campo_en(caja(t), t.entero_cn(cn::LINEAS));
    motor::Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
}

/// El botón `i`, de derecha a izquierda (el primero a la derecha).
pub const fn boton(caja: [i64; 4], i: i64) -> [i64; 4] {
    let x = caja[0] + caja[2] - RELLENO - (i + 1) * (ANCHO_BOTON + 8) + 8;
    [x, caja[1] + caja[3] - RELLENO - ALTO_BOTON, ANCHO_BOTON, ALTO_BOTON]
}

/// La «×» de arriba a la derecha.
pub const fn cerrar(caja: [i64; 4]) -> [i64; 4] {
    [caja[0] + caja[2] - 32, caja[1] + 8, 22, 22]
}

/// Cuántos botones tiene (sus opciones).
pub fn botones(t: &TensorWidget) -> i64 {
    t.entero(c0::RENGLONES).clamp(0, MAX_BOTONES as i64)
}

const fn adentro(x: i64, y: i64, r: [i64; 4]) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// El botón que está en (x, y), si hay.
pub fn boton_en(t: &TensorWidget, x: i64, y: i64) -> Option<i64> {
    let c = caja(t);
    (0..botones(t)).find(|&i| adentro(x, y, boton(c, i)))
}

/// Marca el botón que está bajo el puntero guardado, y si está sobre la «×».
pub(crate) fn remarcar(t: &mut TensorWidget) {
    let (x, y) = (t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y));
    t.poner_entero(c0::MARCADO, boton_en(t, x, y).unwrap_or(NINGUNO));
    let sobre = adentro(x, y, cerrar(caja(t)));
    t.con_bits(c0::ESTADO, estado::SOBRE_CERRAR, sobre);
}

fn esconder(t: &mut TensorWidget) {
    t.con_bits(c0::ACTIVAS, VIVO, false);
}

/// `TOMAR_TODO`: a la vista, todo suceso es suyo (del ratón, donde sea, y las teclas).
pub(crate) fn tomar_todo(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && e.suceso != Suceso::Nada;
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
}

/// `MARCAR_BOTON`: cuando el puntero se mueve, guarda dónde quedó y marca el botón que está
/// debajo (o ninguno) y si está sobre la «×».
pub(crate) fn marcar_boton(t: &mut TensorWidget, e: &Entrada) {
    if e.suceso == Suceso::Movio {
        t.poner_entero_cn(cn::PUNTERO_X, e.x.piso());
        t.poner_entero_cn(cn::PUNTERO_Y, e.y.piso());
        remarcar(t);
    }
}

/// `ELEGIR_BOTON`: a la vista. Un clic en la «×», o Escape, avisa «cerrar» y lo esconde. Un
/// clic en un botón, o Enter, elige ese botón o el marcado (avisa «tocado»: corre la función de
/// esa opción) y lo esconde. Tab marca el botón siguiente (con Mayús, el anterior), dando la
/// vuelta; la flecha de la izquierda, el de la izquierda, y la de la derecha, el de la derecha.
/// El marcado es `ELEGIDO`.
pub(crate) fn elegir_boton(t: &mut TensorWidget, e: &Entrada) {
    elegir(t, e, false);
}

/// Lo de [`elegir_boton`]; con `con_campo` (el diálogo que pide un texto), las teclas que no son
/// Escape, Enter ni Tab van a su campo (las flechas mueven el cursor, no el botón marcado).
pub(crate) fn elegir(t: &mut TensorWidget, e: &Entrada, con_campo: bool) {
    if !t.visible() {
        return;
    }
    let n = botones(t);
    match e.suceso {
        Suceso::Clic => {
            let (x, y) = (e.x.piso(), e.y.piso());
            if adentro(x, y, cerrar(caja(t))) {
                t.con_bits(c0::AVISO, 1 << aviso::CERRAR, true);
                esconder(t);
            } else if let Some(i) = boton_en(t, x, y) {
                t.poner_entero(c0::ELEGIDO, i);
                t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
                esconder(t);
            }
        }
        Suceso::Tecla(k) if n > 0 => {
            let m = t.entero(c0::ELEGIDO).clamp(0, n - 1);
            match k {
                codigo::ESC => {
                    t.con_bits(c0::AVISO, 1 << aviso::CERRAR, true);
                    esconder(t);
                }
                codigo::ENTER | codigo::KP_ENTER => {
                    t.poner_entero(c0::ELEGIDO, m);
                    t.con_bits(c0::AVISO, 1 << aviso::TOCADO, true);
                    esconder(t);
                }
                codigo::TAB => t.poner_entero(c0::ELEGIDO, if e.mayus { (m + n - 1) % n } else { (m + 1) % n }),
                _ if con_campo => {
                    let mut c = crate::pedir::campo_de(t);
                    crate::campo::teclear(t, &mut c, k, e.mayus);
                }
                codigo::IZQUIERDA => t.poner_entero(c0::ELEGIDO, (m + 1).min(n - 1)),
                codigo::DERECHA => t.poner_entero(c0::ELEGIDO, (m - 1).max(0)),
                _ => {}
            }
        }
        _ => {}
    }
}

/// Abre el diálogo con `lineas` renglones de texto (y un campo, si `con_campo`): la caja va en
/// la `ZONA` de Contenido, el primer botón queda marcado y se ve. (Lo llama el director, que
/// revisa los topes.)
pub(crate) fn abrir(t: &mut TensorWidget, lineas: i64, con_campo: bool) {
    let lugar = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let c = caja_en(lugar, lineas, con_campo);
    t.poner_rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X), c.map(Q64::de_entero));
    t.poner_entero_cn(cn::LINEAS, lineas);
    t.poner_entero(c0::ELEGIDO, 0);
    t.con_bits(c0::ACTIVAS, VIVO, true);
    remarcar(t);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partir_corta_en_los_blancos_y_en_los_saltos() {
        extern crate std;
        let mut v = std::vec::Vec::new();
        let n = partir("uno dos\ntres", |_, t| v.push(std::string::String::from(t)));
        assert_eq!((n, v), (2, std::vec![std::string::String::from("uno dos"), std::string::String::from("tres")]));
        // Sesenta letras sin blancos: se cortan en 52.
        let mut largos = std::vec::Vec::new();
        let n = partir(&"a".repeat(60), |_, t| largos.push(t.len()));
        assert_eq!((n, largos), (2, std::vec![52, 8]));
    }

    #[test]
    fn la_caja_se_centra_y_los_botones_van_de_derecha_a_izquierda() {
        let c = caja_en([0, 0, 1000, 700], 2, false);
        assert_eq!(c, [280, (700 - (18 + 28 + 44 + 16 + 32 + 18)) / 3, 440, 156]);
        // En una pantalla angosta, lo que entre menos 20.
        assert_eq!(caja_en([0, 0, 300, 700], 1, false)[2], 280);
        // Con un campo, 40 más de alto, y el campo debajo del texto.
        assert_eq!(caja_en([0, 0, 1000, 700], 2, true)[3], 156 + ALTO_LUGAR_CAMPO);
        assert_eq!(campo_en(c, 2)[1], c[1] + RELLENO + ALTO_TITULO + 44 + 4);
        let (b0, b1) = (boton(c, 0), boton(c, 1));
        assert!(b0[0] > b1[0] && b0[0] + b0[2] == c[0] + c[2] - RELLENO);
    }
}
