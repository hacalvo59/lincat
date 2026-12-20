//! El diálogo que pide un texto: sus funciones (los números 53 a 55 del catálogo de Funciones).
//!
//! Es el diálogo (`dialogo`: la caja, el ícono, el título, el texto que da la app, la «×» y los
//! botones, que son sus opciones) con un campo entre el texto y los botones. Lo escrito vive en
//! el tensor como en el campo de texto (`campo`: la Reserva y las casillas 26 a 31 de
//! Contenido), que no pisan nada del diálogo. Mientras está abierto, su campo tiene el foco:
//! Escape, Enter, Tab y los clics en los botones o en la «×» son del diálogo; las demás teclas,
//! del campo.

use crate::entrada::Entrada;
use crate::tensor::TensorWidget;
use rustgraph_entrada_texto::Campo;

/// El campo del diálogo, leído del tensor: con el foco (abierto, siempre lo tiene).
pub fn campo_de(t: &TensorWidget) -> Campo {
    let mut c = crate::campo::campo(t);
    c.poner_foco(true);
    c
}

/// `SELECCIONAR_EN_EL_DIALOGO`: a la vista, el clic en el campo deja el cursor (y lo deja
/// apretado); moverse apretado selecciona; soltar lo suelta. Moverse sin el botón apretado no
/// toca la selección.
pub(crate) fn seleccionar_en_el_dialogo(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() {
        crate::campo::seleccionar_en(t, e, crate::dialogo::campo(t));
    }
}

/// `ELEGIR_O_ESCRIBIR`: lo del diálogo (`ELEGIR_BOTON`), y las teclas que no son suyas, al campo
/// (si cambió el texto, avisa «cambiado»).
pub(crate) fn elegir_o_escribir(t: &mut TensorWidget, e: &Entrada) {
    crate::dialogo::elegir(t, e, true);
}

/// `AJUSTAR_EL_CAMPO_DEL_DIALOGO`: a la vista, corre el texto del campo para que el cursor se
/// vea y guarda el momento de la vuelta (el parpadeo).
pub(crate) fn ajustar_el_campo_del_dialogo(t: &mut TensorWidget, e: &Entrada) {
    if t.visible() {
        crate::campo::ajustar_en(t, e, crate::dialogo::campo(t));
    }
}
