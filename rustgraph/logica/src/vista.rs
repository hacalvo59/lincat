//! La vista y el diálogo de archivos: sus funciones (los números 58 y 59 del catálogo de
//! Funciones).
//!
//! Un lugar cuyo contenido es de un módulo con su propia memoria, que da quien llama: el
//! editor (el texto, el deshacer), la terminal (las celdas, el historial). Eso no entra en un
//! tensor, ni hace falta: el tensor lleva dónde está, si tiene el foco y a quién va cada suceso;
//! el módulo, lo de adentro. Cuando un suceso es de su contenido, la vista lo toma y avisa
//! «entrada»: la app le pasa el evento a su módulo (con `procesar`) y lo dibuja en su lugar.

use crate::entrada::{Entrada, Suceso};
use crate::tensor::{c0, cn, estado, TensorWidget};
use rustgraph_catalogo::aviso;

fn avisar(t: &mut TensorWidget, tomar: bool) {
    t.con_bits(c0::AVISO, 1 << aviso::ENTRADA, true);
    if tomar {
        t.con_bits(c0::ESTADO, estado::TOMADO, true);
    }
}

/// `PASAR_A_SU_CONTENIDO`: a la vista. Del ratón es suyo lo que pasa encima o, apretado desde
/// ella, lo que sigue hasta soltar (arrastrar afuera); al salir el puntero, ese último
/// movimiento también se avisa (sin tomarlo), para que el contenido deje de marcar lo que tenía
/// bajo el puntero. Las teclas son suyas con el foco. Las teclas que se sueltan se avisan
/// siempre (sin tomarlas): el contenido lleva sus Mayús, Ctrl y Alt.
pub(crate) fn pasar_a_su_contenido(t: &mut TensorWidget, e: &Entrada) {
    t.con_bits(c0::ESTADO, estado::TOMADO, false);
    if !t.visible() {
        return;
    }
    let encima = t.bits(c0::ESTADO) & estado::ENCIMA != 0;
    let estaba = t.entero_cn(cn::ULTIMO) == 1;
    let apretada = t.entero_cn(cn::APRETADA) == 1;
    match e.suceso {
        Suceso::Clic | Suceso::ClicDerecho | Suceso::ClicMedio if encima => {
            t.poner_entero_cn(cn::APRETADA, 1);
            avisar(t, true);
        }
        Suceso::Suelto if apretada || encima => {
            t.poner_entero_cn(cn::APRETADA, 0);
            avisar(t, true);
        }
        Suceso::Suelto => t.poner_entero_cn(cn::APRETADA, 0),
        Suceso::Movio | Suceso::Rueda(_) if encima || apretada => avisar(t, true),
        Suceso::Movio if estaba => avisar(t, false),
        Suceso::Tecla(_) if t.bits(c0::ESTADO) & estado::FOCO != 0 => avisar(t, true),
        Suceso::TeclaSuelta(_) => avisar(t, false),
        _ => {}
    }
    t.poner_entero_cn(cn::ULTIMO, encima as i64);
}

/// `PASAR_TODO_A_SU_CONTENIDO`: a la vista (el diálogo de archivos abierto), todo suceso es
/// suyo y de su contenido: lo toma y avisa «entrada». Lo de abajo queda tapado.
pub(crate) fn pasar_todo_a_su_contenido(t: &mut TensorWidget, e: &Entrada) {
    let si = t.visible() && e.suceso != Suceso::Nada;
    t.con_bits(c0::ESTADO, estado::TOMADO, si);
    if si {
        t.con_bits(c0::AVISO, 1 << aviso::ENTRADA, true);
    }
}
