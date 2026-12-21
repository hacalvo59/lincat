//! Lo que contesta un diálogo del catálogo (`widget::DIALOGO`, `widget::PEDIR`): la app
//! traduce los avisos del director a [`Respuesta`].

/// Lo que respondió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Respuesta {
    /// Eligió el botón número tal (el 0 es el primero).
    Boton(usize),
    /// Escape o la «×»: no eligió.
    Cancelar,
}
