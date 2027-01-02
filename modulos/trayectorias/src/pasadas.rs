//! Los niveles de Z de una pasada. El camino compensado vive en `modulos/recorte`.

pub(crate) use ::recorte::camino::{Camino, Recorrido};
use crate::generador::ParametrosCorte;

pub(crate) use funcion_mat::niveles::MISMA_Z;

/// Profundidades de las pasadas, de arriba al fondo: (arriba, abajo) de cada nivel
/// (Niveles, 0x26, de la biblioteca).
pub(crate) fn niveles(par: &ParametrosCorte) -> funcion_mat::niveles::Niveles {
    funcion_mat::niveles::niveles(par.z_superficie, par.profundidad, par.paso_z, par.pasadas_z_acabado, par.paso_z_acabado)
}
