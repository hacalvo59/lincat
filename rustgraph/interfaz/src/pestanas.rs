//! Lo que piden las pestañas del catálogo (`widget::PESTANAS`) y su alto: la app traduce los
//! avisos del director a [`AccionPestana`] para atenderlos en un solo lugar.

use motor::Point2D;

/// Alto de la barra de pestañas.
pub const ALTO_PESTANAS: i32 = rustgraph_logica::pestanas::ALTO_PESTANAS as i32;

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionPestana {
    Elegir(usize),
    /// Pidió cerrarla (la app decide: por ejemplo, preguntar si guarda).
    Cerrar(usize),
    /// La arrastró del lugar `de` al lugar `a` (ya quedó movida).
    Mover { de: usize, a: usize },
    Menu { pestana: usize, punto: Point2D },
}
