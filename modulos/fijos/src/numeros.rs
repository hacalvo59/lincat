//! Números de trabajo del mecanizado y su simulación: pasar de Q64 a coma
//! flotante (solo las islas que todavía calculan en float: la simulación del material de la app) y lo poco que `core` no trae. Sin libm: cada función hace solo lo
//! que este cálculo necesita, en pasos fijos.

use motor::q64::Q64;

const UNO: f64 = 18_446_744_073_709_551_616.0;

#[inline]
pub fn num(v: Q64) -> f64 {
    v.0 as f64 / UNO
}

/// Al Q64 más cercano (que un f64 pueda dar: 53 bits significativos).
#[inline]
pub fn a_q64(v: f64) -> Q64 {
    let e = v * UNO;
    Q64(if e < 0.0 { (e - 0.5) as i128 } else { (e + 0.5) as i128 })
}

/// Raíz cuadrada: semilla por el exponente y seis pasos de Newton.
#[inline]
pub fn raiz(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = f64::from_bits((x.to_bits() >> 1) + (1023u64 << 51));
    for _ in 0..6 {
        r = 0.5 * (r + x / r);
    }
    r
}

/// El entero de arriba, para contar pasos (lo negativo da 0).
#[inline]
pub fn techo(x: f64) -> usize {
    let t = x.max(0.0) as usize;
    if (t as f64) < x { t + 1 } else { t }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn raices_exactas_en_todo_el_rango() {
        let mut x = 1e-6f64;
        while x < 1e10 {
            assert!((raiz(x) - x.sqrt()).abs() <= x.sqrt() * 1e-14, "{x}");
            x *= 1.07;
        }
    }

    #[test]
    fn techo_cuenta_pasos() {
        assert_eq!((techo(-2.0), techo(0.0), techo(0.01), techo(3.0), techo(3.2)), (0, 0, 1, 3, 4));
    }
}
