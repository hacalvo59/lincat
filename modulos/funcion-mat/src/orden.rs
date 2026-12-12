//! **Orden de puntos (0x72, carga):** deja una lista de puntos en el orden en que se van a
//! recorrer. Ordena en el lugar, sin memoria extra.

use tabla::id;
use crate::{fuera, FueraDeDominio};
use motor::q64::ancho::U256;
use motor::q64::{Ancho, Punto2, Q64};

/// Los órdenes posibles.
pub mod orden {
    /// Como vienen.
    pub const DIBUJO: u8 = 0;
    /// El más cercano al anterior, empezando por el primero.
    pub const CERCANO: u8 = 1;
    /// Filas por Y, cada una al revés de la anterior.
    pub const ZIGZAG_X: u8 = 2;
    /// Filas por X, cada una al revés de la anterior.
    pub const ZIGZAG_Y: u8 = 3;
}

/// Distancia al cuadrado (para comparar, sin raíz), exacta en 256 bits: dos distancias
/// distintas nunca empatan por un redondeo.
fn d2(a: Punto2, b: Punto2) -> U256 {
    let (dx, dy) = ((b.x - a.x).0, (b.y - a.y).0);
    Ancho::mul(dx, dx).sumar(Ancho::mul(dy, dy)).magnitud()
}

/// Ordena `puntos` en el lugar. En los zigzag, dos puntos son de la misma fila si están a
/// menos de `tolerancia_fila`.
///
/// Dominio: `orden` de 0 a 3; tolerancia ≥ 0.
pub fn ordenar(puntos: &mut [Punto2], orden: u8, tolerancia_fila: Q64) -> Result<(), FueraDeDominio> {
    if orden > orden::ZIGZAG_Y {
        return Err(fuera(id::ORDEN, "el orden de los puntos va de 0 a 3"));
    }
    if tolerancia_fila < Q64::CERO {
        return Err(fuera(id::ORDEN, "la tolerancia de fila no puede ser negativa"));
    }
    let n = puntos.len();
    match orden {
        orden::DIBUJO => {}
        orden::CERCANO => {
            for i in 1..n {
                let prev = puntos[i - 1];
                let mut mejor = i;
                let mut d = d2(prev, puntos[i]);
                for j in i + 1..n {
                    let dj = d2(prev, puntos[j]);
                    if dj.menor(d) {
                        d = dj;
                        mejor = j;
                    }
                }
                puntos.swap(i, mejor);
            }
        }
        _ => {
            let x = orden == orden::ZIGZAG_X;
            let fila = |p: &Punto2| if x { p.y } else { p.x };
            let col = |p: &Punto2| if x { p.x } else { p.y };
            // Inserción (estable): por fila y, dentro de la fila, por columna.
            for i in 1..n {
                let mut j = i;
                while j > 0 && fila(&puntos[j]) < fila(&puntos[j - 1]) {
                    puntos.swap(j, j - 1);
                    j -= 1;
                }
            }
            let mut ini = 0;
            let mut sentido = false;
            while ini < n {
                let base = fila(&puntos[ini]);
                let mut fin = ini + 1;
                while fin < n && fila(&puntos[fin]) - base <= tolerancia_fila {
                    fin += 1;
                }
                let tramo = &mut puntos[ini..fin];
                for i in 1..tramo.len() {
                    let mut j = i;
                    while j > 0 && (col(&tramo[j]) < col(&tramo[j - 1])) != sentido && col(&tramo[j]) != col(&tramo[j - 1]) {
                        tramo.swap(j, j - 1);
                        j -= 1;
                    }
                }
                sentido = !sentido;
                ini = fin;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orden_de_los_puntos() {
        let base = [Punto2::de_enteros(0, 0), Punto2::de_enteros(50, 0), Punto2::de_enteros(10, 0), Punto2::de_enteros(0, 10), Punto2::de_enteros(50, 10), Punto2::de_enteros(10, 10)];
        let mut a = base;
        ordenar(&mut a, orden::ZIGZAG_X, Q64::UNO).unwrap();
        let e: [(i64, i64); 6] = [(0, 0), (10, 0), (50, 0), (50, 10), (10, 10), (0, 10)];
        assert_eq!(a, e.map(|(x, y)| Punto2::de_enteros(x, y)));
        let mut a = base;
        ordenar(&mut a, orden::CERCANO, Q64::UNO).unwrap();
        assert_eq!(a[..4], [Punto2::de_enteros(0, 0), Punto2::de_enteros(10, 0), Punto2::de_enteros(10, 10), Punto2::de_enteros(0, 10)]);
        let mut a = base;
        ordenar(&mut a, orden::ZIGZAG_Y, Q64::UNO).unwrap();
        assert_eq!(a[..2], [Punto2::de_enteros(0, 0), Punto2::de_enteros(0, 10)]);
        let mut a = base;
        ordenar(&mut a, orden::DIBUJO, Q64::UNO).unwrap();
        assert_eq!(a, base);
        assert!(ordenar(&mut a, 4, Q64::UNO).is_err());
        assert!(ordenar(&mut a, orden::CERCANO, -Q64::UNO).is_err());
    }
}
