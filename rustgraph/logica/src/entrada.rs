//! Lo que trajo el bus en una vuelta del ciclo T, tal como lo leen las funciones: dónde está el
//! puntero y qué pasó. Lo arma el director con los registros del bus; las funciones solo lo
//! leen.

use motor::q64::Q64;

/// Qué pasó en la vuelta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Suceso {
    /// Nada: el puntero quedó donde estaba.
    Nada,
    /// El puntero se movió.
    Movio,
    /// Se apretó el botón del ratón.
    Clic,
    /// Se soltó el botón del ratón.
    Suelto,
    /// Una tecla (su código, `rustgraph_teclado::codigo`).
    Tecla(u32),
}

impl Suceso {
    /// ¿Es del ratón?
    pub const fn de_raton(self) -> bool {
        matches!(self, Suceso::Movio | Suceso::Clic | Suceso::Suelto)
    }
}

/// La entrada de una vuelta. El puntero en píxeles, en Q64.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub x: Q64,
    pub y: Q64,
    pub suceso: Suceso,
}

impl Entrada {
    /// El puntero en (`x`, `y`) píxeles enteros.
    pub const fn en(x: i64, y: i64, suceso: Suceso) -> Entrada {
        Entrada { x: Q64::de_entero(x), y: Q64::de_entero(y), suceso }
    }
}
