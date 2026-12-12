//! **Niveles (0x73, carga):** las profundidades de las pasadas, de arriba al fondo: el
//! desbaste baja de a `paso_z` hasta dejar las pasadas de acabado, que bajan de a
//! `paso_acabado` hasta el fondo. Exacto en Q64.

use motor::q64::Q64;

/// 10⁻⁷ mm: dos Z más cerca que esto son la misma.
pub const MISMA_Z: Q64 = Q64::de_fraccion(1, 10_000_000);

/// Los niveles, uno por vez: (arriba, abajo) de cada pasada.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Niveles {
    z: Q64,
    fin: Q64,
    fondo: Q64,
    paso: Q64,
    paso_acabado: Q64,
}

/// Los niveles desde `superficie` hasta `superficie − profundidad`. Con `paso_z` ≤ 0, el
/// desbaste va de una sola vez. Termina siempre (con cualquier valor).
pub fn niveles(superficie: Q64, profundidad: Q64, paso_z: Q64, pasadas_acabado: u8, paso_acabado: Q64) -> Niveles {
    let (arriba, fondo) = (superficie, superficie - profundidad);
    let acabado = paso_acabado * Q64::de_entero(pasadas_acabado as i64);
    let fin = if pasadas_acabado == 0 { fondo } else { (fondo + acabado).min(arriba) };
    let paso = if paso_z.0 <= 0 { arriba - fin } else { paso_z };
    Niveles { z: arriba, fin, fondo, paso, paso_acabado }
}

impl Iterator for Niveles {
    type Item = (Q64, Q64);

    fn next(&mut self) -> Option<(Q64, Q64)> {
        if self.z <= self.fondo + MISMA_Z {
            return None;
        }
        let previo = self.z;
        self.z = if self.z > self.fin + MISMA_Z {
            if self.z - self.paso < self.fin + MISMA_Z { self.fin } else { self.z - self.paso }
        } else if self.z - self.paso_acabado < self.fondo + MISMA_Z {
            self.fondo
        } else {
            self.z - self.paso_acabado
        };
        // Si un paso no baja (paso de acabado 0), se termina en el fondo.
        if self.z >= previo {
            self.z = self.fondo;
        }
        Some((previo, self.z))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn q(v: i64, d: i64) -> Q64 {
        Q64::de_fraccion(v, d)
    }

    #[test]
    fn desbaste_y_acabado() {
        // 6 mm de a 2,5 con dos pasadas de acabado de 0,5.
        let v: Vec<_> = niveles(Q64::CERO, q(6, 1), q(5, 2), 2, q(1, 2)).collect();
        let e = [(0, 1), (-25, 10), (-25, 10), (-50, 10), (-50, 10), (-55, 10), (-55, 10), (-60, 10)];
        let e: Vec<_> = e.chunks(2).map(|p| (q(p[0].0, p[0].1), q(p[1].0, p[1].1))).collect();
        assert_eq!(v, e);
        // Sin paso: una sola pasada.
        assert_eq!(niveles(Q64::UNO, q(3, 1), Q64::CERO, 0, Q64::CERO).collect::<Vec<_>>(), [(Q64::UNO, q(-2, 1))]);
        // Profundidad 0 o negativa: nada.
        assert_eq!(niveles(Q64::CERO, Q64::CERO, Q64::UNO, 0, Q64::CERO).count(), 0);
        // Acabado sin paso: termina igual (en el fondo).
        assert_eq!(niveles(Q64::CERO, q(2, 1), Q64::UNO, 3, Q64::CERO).last(), Some((Q64::de_entero(-1), q(-2, 1))));
    }
}
