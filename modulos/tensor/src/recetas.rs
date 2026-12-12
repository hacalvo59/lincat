//! Recetas: el tornillo (círculo, hélice, rosca cónica) armado con las posiciones de un
//! tensor. Tabla 0 = la vuelta (`tornillo::tamano`, o la `a` de `tornillo::angulo`);
//! tabla 1 = la `b` de `tornillo::angulo`.

use crate::Tensor;
use funcion_mat::FueraDeDominio;
use motor::q64::{Punto2, Q64};
use tabla::flag;

/// **Círculo:** rota (la vuelta de la tabla 0 alrededor de `centro`) y el sentido.
pub fn circulo(centro: Punto2, bits: u8, horario: bool, inicio: u32) -> Result<Tensor, FueraDeDominio> {
    let mut t = Tensor::VACIO;
    t.poner_flag(flag::HORARIO, horario);
    t.vuelta(centro, bits, inicio, 0)?;
    Ok(t)
}

/// **Hélice:** el círculo + eleva (la Z parte de `z0` y sube `paso` por vuelta; negativo
/// baja). La rosca es una hélice por cada radio de `tornillo::profundidad`.
pub fn helice(centro: Punto2, z0: Q64, bits: u8, horario: bool, inicio: u32, paso: Q64) -> Result<Tensor, FueraDeDominio> {
    let mut t = circulo(centro, bits, horario, inicio)?;
    t.suma(z0, paso, 1u64 << bits)?;
    Ok(t)
}

/// **Rosca cónica:** la hélice + ángulo (la cónica lee la tabla 1).
pub fn rosca_conica(centro: Punto2, z0: Q64, bits: u8, horario: bool, inicio: u32, paso: Q64) -> Result<Tensor, FueraDeDominio> {
    let mut t = helice(centro, z0, bits, horario, inicio, paso)?;
    t.conica(bits, inicio, 1)?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use funcion_mat::tornillo::{angulo, puntos_tabla, tamano};
    use motor::q64::Punto3;
    use std::vec;
    use std::vec::Vec;

    fn f(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    fn tabla(radio: Q64, bits: u8) -> Vec<Punto2> {
        let mut t = vec![Punto2::ORIGEN; puntos_tabla(bits)];
        tamano(radio, bits, &mut t).unwrap();
        t
    }

    #[test]
    fn circulo_vuelve_al_inicio_sin_bajar() {
        let bits = 10;
        let t = tabla(Q64::de_entero(4), bits);
        let tablas: [&[Punto2]; 1] = [&t];
        let mut m = circulo(Punto2::de_enteros(100, 50), bits, false, 0).unwrap().correr(&tablas).unwrap();
        let primero = m.tick();
        assert_eq!(primero, Punto3::de_enteros(104, 50, 0));
        for _ in 1..puntos_tabla(bits) {
            assert_eq!(m.tick().z, Q64::CERO);
        }
        assert_eq!(m.tick(), primero);
    }

    /// M10 × 1,5, 10 vueltas, 2^16 pasos por vuelta: contra la hélice ideal en f64.
    #[test]
    fn helice_contra_coma_flotante() {
        let (bits, r, paso) = (16u8, 4.25, Q64::de_fraccion(3, 2));
        let t = tabla(Q64::de_fraccion(17, 4), bits);
        for horario in [false, true] {
            let tablas: [&[Punto2]; 1] = [&t];
            let mut m = helice(Punto2::ORIGEN, Q64::CERO, bits, horario, 0, paso).unwrap().correr(&tablas).unwrap();
            let n = puntos_tabla(bits);
            let mut error: f64 = 0.0;
            for i in 0..10 * n {
                let q = m.tick();
                let a = core::f64::consts::TAU * i as f64 / n as f64 * if horario { -1.0 } else { 1.0 };
                let z = 1.5 * i as f64 / n as f64;
                error = error.max((f(q.x) - r * a.cos()).abs()).max((f(q.y) - r * a.sin()).abs()).max((f(q.z) - z).abs());
            }
            // Después de 10 vueltas la Z es exacta.
            assert_eq!(m.tick().z, paso * Q64::de_entero(10));
            std::println!("Hélice M10 × 1,5 (horario {horario}): error máximo {error:.3e} mm");
            assert!(error < 1e-8, "{error}");
        }
    }

    /// Rosca cónica NPT (1/32 en el radio): 10 vueltas, solo restas por paso.
    #[test]
    fn rosca_conica_contra_coma_flotante() {
        let bits = 16u8;
        let (r0, paso_rosca) = (Q64::de_entero(10), Q64::de_fraccion(3, 2));
        let caida = Q64(paso_rosca.0 >> 5);
        let n = puntos_tabla(bits);
        let (mut a, mut b) = (vec![Punto2::ORIGEN; n], vec![Punto2::ORIGEN; n]);
        for (horario, inicio) in [(false, 0u32), (true, 0), (false, 1000), (true, 1000)] {
            angulo(r0, caida, bits, if horario { flag::HORARIO } else { 0 }, &mut a, &mut b).unwrap();
            let tablas: [&[Punto2]; 2] = [&a, &b];
            let mut m = rosca_conica(Punto2::ORIGEN, Q64::CERO, bits, horario, inicio, paso_rosca).unwrap().correr(&tablas).unwrap();
            // El radio cae parejo a partir del índice 0; si se empieza en otro lado, la
            // primera vuelta parcial sigue la espiral desde ahí.
            let hecho0 = if horario { (n - inicio as usize) % n } else { inicio as usize };
            let mut error: f64 = 0.0;
            for i in 0..10 * n {
                let q = m.tick();
                let vueltas = (hecho0 + i) as f64 / n as f64;
                let r = 10.0 - f(caida) * vueltas;
                let ang = core::f64::consts::TAU * (inicio as f64 / n as f64 + i as f64 / n as f64 * if horario { -1.0 } else { 1.0 });
                error = error.max((f(q.x) - r * ang.cos()).abs()).max((f(q.y) - r * ang.sin()).abs());
            }
            std::println!("Rosca cónica NPT (horario {horario}, inicio {inicio}): error máximo {error:.3e} mm");
            assert!(error < 1e-8, "{error}");
        }
        assert!(angulo(r0, r0, bits, 0, &mut vec![Punto2::ORIGEN; n], &mut vec![Punto2::ORIGEN; n]).is_err());
    }
}
