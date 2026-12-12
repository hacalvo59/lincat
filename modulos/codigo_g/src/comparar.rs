//! **Comparar un programa contra una referencia** (2026-12-06): simular el código G con el
//! intérprete y medir lo más lejos que queda de unos puntos de referencia (por ejemplo, lo que leen
//! los cubos). Lo usan las pruebas y los ejemplos, el CAM para verificar lo que exporta y el CNC
//! para verificar lo que importa. Sin asignación dinámica: quien compara da los búferes.
//!
//! - [`Cercania`]: los puntos de referencia, ordenados por celda (de 2^k mm); el más cercano a un
//!   punto se busca solo en las 9 celdas vecinas del plano.
//! - [`lejania`]: simula el programa, muestrea cada movimiento que elija el filtro y devuelve lo
//!   más lejos que quedó de la referencia (y cuántas muestras tomó).

use crate::trayectoria::{recorrer, ErrorTrayectoria, Movimiento};
use motor::q64::ancho::U256;
use motor::q64::{Ancho, Punto3, Q64};

/// Los puntos de referencia, ordenados por su celda del plano.
pub struct Cercania<'a> {
    puntos: &'a [Punto3],
    /// Los bits que se corre un crudo para dar su celda (64 + el exponente de la celda).
    bits: u32,
}

impl<'a> Cercania<'a> {
    /// Ordena `puntos` por celda: la celda mide 2^`celda` mm (con −1, medio milímetro). El
    /// parámetro no depende del formato del número.
    pub fn nueva(puntos: &'a mut [Punto3], celda: i32) -> Cercania<'a> {
        let bits = (64 + celda).clamp(0, 126) as u32;
        puntos.sort_unstable_by_key(|p| (p.x.0 >> bits, p.y.0 >> bits));
        Cercania { puntos, bits }
    }

    /// La distancia (Q64, mm) de `q` al punto de referencia más cercano en las 9 celdas vecinas;
    /// `None` si no hay ninguno tan cerca.
    pub fn distancia(&self, q: Punto3) -> Option<Q64> {
        let b = self.bits;
        let (cx, cy) = (q.x.0 >> b, q.y.0 >> b);
        // El cuadrado de la distancia, exacto en 256 bits (el de un Q64 no entra en 128).
        let mut mejor: Option<U256> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                let celda = (cx + dx, cy + dy);
                let desde = self.puntos.partition_point(|p| (p.x.0 >> b, p.y.0 >> b) < celda);
                for p in self.puntos[desde..].iter().take_while(|p| (p.x.0 >> b, p.y.0 >> b) == celda) {
                    let (ex, ey, ez) = (p.x.0 - q.x.0, p.y.0 - q.y.0, p.z.0 - q.z.0);
                    let d2 = Ancho::mul(ex, ex).sumar(Ancho::mul(ey, ey)).sumar(Ancho::mul(ez, ez)).magnitud();
                    mejor = Some(mejor.map_or(d2, |m| if d2.menor(m) { d2 } else { m }));
                }
            }
        }
        mejor.map(|d2: U256| Q64(d2.raiz() as i128))
    }
}

/// Lo que dio una comparación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lejania {
    /// Lo más lejos que quedó una muestra de la referencia (mm, Q64).
    pub maxima: Q64,
    pub muestras: u64,
    /// Muestras sin ningún punto de referencia en las celdas vecinas.
    pub sin_vecino: u64,
}

/// **La lejanía**: simula `programa` (con el origen de la pieza `origen`), toma una muestra cada
/// `paso` mm de cada movimiento que acepte `filtro` (sus dos puntas incluidas) y mide su distancia
/// a la referencia.
pub fn lejania(programa: &[u8], origen: Punto3, paso: Q64, mut filtro: impl FnMut(&Movimiento, Punto3) -> bool, referencia: &Cercania) -> Result<Lejania, ErrorTrayectoria> {
    let mut r = Lejania { maxima: Q64::CERO, muestras: 0, sin_vecino: 0 };
    let paso = paso.0.max(1);
    recorrer(programa, origen, Q64::CERO, |m| {
        let k = (m.longitud.0 + paso - 1) / paso;
        for j in 0..=k.max(1) {
            // (muestras: la cuenta entra en i64)
            let p = m.tramo.evaluar(Q64::de_fraccion(j as i64, k.max(1) as i64));
            if !filtro(m, p) {
                continue;
            }
            r.muestras += 1;
            match referencia.distancia(p) {
                Some(d) => r.maxima = r.maxima.max(d),
                None => r.sin_vecino += 1,
            }
        }
    })?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::trayectoria::TipoMovimiento;
    use std::vec::Vec;

    fn mm(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    #[test]
    fn la_cercania_busca_en_las_celdas_vecinas() {
        let mut pts: Vec<Punto3> = (0..=1000).map(|i| Punto3::new(Q64::de_fraccion(i, 10), Q64::CERO, Q64::CERO)).collect();
        let c = Cercania::nueva(&mut pts, -1);
        assert_eq!(c.distancia(Punto3::new(Q64::de_fraccion(5, 2), Q64::CERO, Q64::CERO)), Some(Q64::CERO));
        let d = c.distancia(Punto3::new(mm(10), Q64::de_fraccion(3, 10), Q64::CERO)).unwrap();
        assert!((d.0 - Q64::de_fraccion(3, 10).0).abs() < 4, "{d:?}");
        assert_eq!(c.distancia(Punto3::new(mm(50), mm(50), Q64::CERO)), None, "lejos de todo");
    }

    #[test]
    fn un_programa_contra_su_referencia() {
        // La referencia: la recta de (0,0,−1) a (100,0,−1) cada 0,002 mm, corrida 0,01 en Y (entre
        // dos puntos de referencia, una muestra queda a √(0,001² + 0,01²) ≈ 0,01005).
        let mut pts: Vec<Punto3> = (0..=50_000).map(|i| Punto3::new(Q64::de_fraccion(i, 500), Q64::de_fraccion(1, 100), mm(-1))).collect();
        let c = Cercania::nueva(&mut pts, -1);
        let prog = b"G0 X0 Y0 Z5\nG1 Z-1 F100\nG1 X100\nG0 Z5\n";
        // Solo lo que corta a la profundidad (no los rápidos ni la bajada).
        let r = lejania(prog, Punto3::ORIGEN, Q64::de_fraccion(1, 100), |m, _| m.tipo != TipoMovimiento::Rapido && m.tramo.inicio().z == m.tramo.fin().z, &c).unwrap();
        assert_eq!(r.sin_vecino, 0);
        assert!((r.maxima.0 - Q64::de_fraccion(1, 100).0).abs() < Q64::de_fraccion(1, 10_000).0, "{:?}", r);
        assert!(r.muestras >= 10_000);
    }
}
