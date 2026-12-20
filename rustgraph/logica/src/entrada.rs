//! Lo que trajo el bus en una vuelta del ciclo T, tal como lo leen las funciones: dónde está el
//! puntero y qué pasó. Lo arma el director con los registros del bus; las funciones solo lo
//! leen.

use bus::Evento;
use motor::q64::Q64;
use motor::Point2D;
use rustgraph_teclado::{Distribucion, Teclado};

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
    /// Se apretó el botón del medio del ratón (desde la versión 7).
    ClicMedio,
    /// La rueda del ratón: positivo, hacia arriba (desde la versión 7).
    Rueda(i32),
    /// Una tecla (su código, `rustgraph_teclado::codigo`).
    Tecla(u32),
    /// Se soltó una tecla (para el contenido de una vista, que lleva sus teclas de Mayús, Ctrl
    /// y Alt; desde la versión 14).
    TeclaSuelta(u32),
}

impl Suceso {
    /// ¿Es del ratón?
    pub const fn de_raton(self) -> bool {
        matches!(self, Suceso::Movio | Suceso::Clic | Suceso::Suelto | Suceso::ClicDerecho | Suceso::ClicMedio | Suceso::Rueda(_))
    }
}

/// La entrada de una vuelta. El puntero en píxeles, en Q64.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub x: Q64,
    pub y: Q64,
    pub suceso: Suceso,
    /// El momento, en nanosegundos (para el doble clic; 0 si no importa).
    pub ns: u64,
    /// La tecla de mayúsculas está apretada (Mayús + Tab va para atrás; desde la versión 10).
    pub mayus: bool,
    /// El teclado de la app: su distribución y sus Mayús, Ctrl, Alt y AltGr (con él escribe el
    /// campo de una línea: acentos, eñes, teclas muertas; desde la versión 15). Sin decirlo,
    /// el de EE. UU. sin nada apretado.
    pub teclado: Teclado,
}

/// Dos clics en la misma fila con esto o menos de diferencia son un doble clic.
pub const DOBLE_CLIC_NS: u64 = 450_000_000;

impl Entrada {
    /// El puntero en (`x`, `y`) píxeles enteros.
    pub const fn en(x: i64, y: i64, suceso: Suceso) -> Entrada {
        Entrada { x: Q64::de_entero(x), y: Q64::de_entero(y), suceso, ns: 0, mayus: false, teclado: Teclado::nuevo(Distribucion::Us) }
    }

    /// La misma entrada, en el momento `ns` (nanosegundos).
    pub const fn en_momento(self, ns: u64) -> Entrada {
        Entrada { ns, ..self }
    }

    /// La misma entrada, con la tecla de mayúsculas apretada o no (la app lo sabe por su
    /// teclado).
    pub const fn con_mayus(self, mayus: bool) -> Entrada {
        Entrada { mayus, ..self }
    }

    /// La misma entrada, con el teclado de la app (su distribución y lo que tiene apretado;
    /// también su Mayús).
    pub const fn con_teclado(self, teclado: Teclado) -> Entrada {
        Entrada { teclado, mayus: teclado.mayus, ..self }
    }

    /// La entrada de un evento del bus. `puntero`: dónde estaba el ratón (para los sucesos
    /// que no lo traen, como una tecla). Lo que no es para los widgets queda en `Nada`.
    pub const fn de_evento(ev: &Evento, puntero: Point2D) -> Entrada {
        let (p, suceso) = match *ev {
            Evento::MouseMove(p) => (p, Suceso::Movio),
            Evento::MouseClick(p) => (p, Suceso::Clic),
            Evento::MouseSuelto(p) => (p, Suceso::Suelto),
            Evento::MouseAuxClick(p) => (p, Suceso::ClicDerecho),
            Evento::MouseMedio(p) => (p, Suceso::ClicMedio),
            Evento::Rueda(d) => (puntero, Suceso::Rueda(d)),
            Evento::TeclaPresionada(k) => (puntero, Suceso::Tecla(k)),
            Evento::TeclaLiberada(k) => (puntero, Suceso::TeclaSuelta(k)),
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
        assert_eq!(Entrada::de_evento(&Evento::TeclaLiberada(1), aca), Entrada::en(5, 6, Suceso::TeclaSuelta(1)));
        assert_eq!(Entrada::de_evento(&Evento::Rueda(1), aca), Entrada::en(5, 6, Suceso::Rueda(1)));
        assert_eq!(Entrada::de_evento(&Evento::MouseMedio(Point2D::new(1, 2)), aca), Entrada::en(1, 2, Suceso::ClicMedio));
        assert_eq!(Entrada::de_evento(&Evento::Nulo, aca), Entrada::en(5, 6, Suceso::Nada));
    }
}
