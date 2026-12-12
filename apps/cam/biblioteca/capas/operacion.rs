//! **Del proceso de siempre a la lista de capas** (y de ahí al proceso por capas): cada operación
//! activa del proceso de la app (`proceso::Proceso`) es una fila, en el mismo orden.
//!
//! - Perforado, grabado y vaciado tienen su operación; los contornos (por dentro o por fuera) son
//!   el contorno, **sin compensación escrita**: el lado lo elige el operador en el CNC (el CAM
//!   dibuja; LA-NORMA).
//! - La profundidad pasante es el espesor más la sobrepasada.
//! - Si el taller comparte el setup (`con_herramientas`), la herramienta de la operación con el
//!   giro y el avance de su ficha; si no, ninguna (el operador la pone).
//! - Lo que todavía no tiene su lugar en el modelo de cubos (planeado, 3D, fresado circular,
//!   helicoidal, rosca, ranura) y las operaciones sin capa se cuentan y quedan en el camino de
//!   siempre.

use super::{ErrorCapas, FilaCapa, ListaCapas, ProcesoCapas};
use crate::proceso::{CaraMecanizado, Proceso, Profundidad, TipoOperacion};
use croquis::codigo_w::{Compensa, Operacion};
use motor::q64::Q64;
use taller::biblioteca::Biblioteca;
use tensor::maya::cara;

/// Lo traducido.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Traducido {
    pub capas: usize,
    /// Operaciones que todavía no tienen su lugar en el modelo de cubos.
    pub sin_traducir: usize,
    /// Operaciones sin capa del dibujo (todas las capas): el proceso por capas necesita una.
    pub sin_capa: usize,
    /// Herramientas que no están en la biblioteca del taller: van con su número, sin giro ni avance.
    pub sin_ficha: usize,
}

/// La cara de la maya de la cara de mecanizado.
fn cara_de(c: CaraMecanizado) -> u8 {
    match c {
        CaraMecanizado::Arriba => cara::ARRIBA,
        CaraMecanizado::Abajo => cara::ABAJO,
        CaraMecanizado::Frente => cara::FRENTE,
        CaraMecanizado::Atras => cara::FONDO,
        CaraMecanizado::Izquierda => cara::IZQUIERDA,
        CaraMecanizado::Derecha => cara::DERECHA,
    }
}

/// **Traducir** el proceso de la app a la lista de capas (`con_herramientas`: el taller comparte
/// el setup; si no, ninguna herramienta).
pub fn lista_desde_proceso(p: &Proceso, con_herramientas: bool) -> Result<(ListaCapas, Traducido), ErrorCapas> {
    let m = &p.material;
    let mut l = ListaCapas::nueva([m.largo, m.ancho, m.espesor]);
    l.cara = cara_de(p.setup.cara);
    l.sobrepasada = p.setup.sobrepasada;
    let mut h = Traducido::default();
    for o in p.operaciones.iter().filter(|o| o.activa) {
        let operacion = match o.tipo {
            TipoOperacion::Perforado => Operacion::Perforado,
            TipoOperacion::Grabado => Operacion::Grabado,
            TipoOperacion::Vaciado => Operacion::Vaciado,
            TipoOperacion::ContornoInterior | TipoOperacion::ContornoExterior => Operacion::Contorno,
            _ => {
                h.sin_traducir += 1;
                continue;
            }
        };
        if o.capa.como_str().is_empty() {
            h.sin_capa += 1;
            continue;
        }
        let (pasante, prof) = match o.profundidad {
            Profundidad::Pasante => (true, Q64::CERO),
            Profundidad::Fija(v) => (false, v.abs()),
        };
        let herramienta = if con_herramientas { o.herramienta.min(u16::MAX as u32) as u16 } else { 0 };
        l.agregar(FilaCapa { capa: o.capa, operacion, pasante, prof, herramienta, compensa: Compensa::No })?;
        h.capas += 1;
    }
    Ok((l, h))
}

/// **Traducir** el proceso de la app al proceso por capas (por la lista de capas).
pub fn desde_proceso(p: &Proceso, biblioteca: &Biblioteca, con_herramientas: bool) -> Result<(ProcesoCapas, Traducido), ErrorCapas> {
    let (l, mut h) = lista_desde_proceso(p, con_herramientas)?;
    let (r, sin_ficha) = l.a_proceso(biblioteca)?;
    h.sin_ficha = sin_ficha;
    Ok((r, h))
}
