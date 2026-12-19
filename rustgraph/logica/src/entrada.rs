//! Lo que trajo el bus en una vuelta del ciclo T, tal como lo leen las funciones: dónde está el
//! puntero y qué pasó. Lo arma el director con los registros del bus; las funciones solo lo
//! leen.

use bus::Evento;
use motor::q64::Q64;
use motor::Point2D;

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
    /// Se apretó el botón derecho del ratón.
    ClicDerecho,
    /// Una tecla (su código, `rustgraph_teclado::codigo`).
    Tecla(u32),
}

impl Suceso {
    /// ¿Es del ratón?
    pub const fn de_raton(self) -> bool {
        matches!(self, Suceso::Movio | Suceso::Clic | Suceso::Suelto | Suceso::ClicDerecho)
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

    /// La entrada de un evento del bus. `puntero`: dónde estaba el ratón (para los sucesos
    /// que no lo traen, como una tecla). Lo que no es para los widgets queda en `Nada`.
    pub const fn de_evento(ev: &Evento, puntero: Point2D) -> Entrada {
        let (p, suceso) = match *ev {
            Evento::MouseMove(p) => (p, Suceso::Movio),
            Evento::MouseClick(p) => (p, Suceso::Clic),
            Evento::MouseSuelto(p) => (p, Suceso::Suelto),
            Evento::MouseAuxClick(p) => (p, Suceso::ClicDerecho),
            Evento::TeclaPresionada(k) => (puntero, Suceso::Tecla(k)),
            _ => (puntero, Suceso::Nada),
        };
        Entrada::en(p.x as i64, p.y as i64, suceso)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn del_evento_a_la_entrada() {
        let aca = Point2D::new(5, 6);
        assert_eq!(Entrada::de_evento(&Evento::MouseClick(Point2D::new(1, 2)), aca), Entrada::en(1, 2, Suceso::Clic));
        assert_eq!(Entrada::de_evento(&Evento::TeclaPresionada(1), aca), Entrada::en(5, 6, Suceso::Tecla(1)));
        assert_eq!(Entrada::de_evento(&Evento::Rueda(1), aca), Entrada::en(5, 6, Suceso::Nada));
    }
}
