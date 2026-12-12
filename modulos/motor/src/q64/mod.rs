//! **Punto fijo Q64.64** (LA-NORMA §1, decidido el 2026-12-06): 64 bits de parte entera y 64 de
//! fracción en un `i128`. Rango ±9,2·10¹⁸ (en mm, más que de sobra) con resolución
//! 2⁻⁶⁴ ≈ 0,000000000000000000054. Sin floats: los productos van en 256 bits ([`ancho`]), así
//! el resultado es idéntico en cualquier máquina.
//!
//! La misma forma que [`crate::q32`] (los mismos nombres de tipos y funciones), para que migrar un
//! módulo sea cambiar el tipo:
//! - aritmética saturada (nunca da la vuelta), redondeo al más cercano (las mitades se alejan del
//!   cero, también en el producto);
//! - lectura y escritura decimal exactas, hasta 20 cifras ([`decimal`]);
//! - `sin`, `cos`, `atan2` ([`trig`]) y `raiz` con error de pocas unidades de 2⁻⁶⁴;
//! - los puntos, vectores, caja y cuaternión ([`geometria`]);
//! - el paso desde y hacia Q32 (`de_q32`, `a_q32`), para migrar por etapas.
//!
//! Un módulo por responsabilidad: `ancho` (los enteros de 256 bits), `trig`, `decimal`,
//! `geometria`.

pub mod ancho;
mod decimal;
mod geometria;
#[cfg(test)]
mod pruebas;
mod trig;
#[cfg(test)]
mod vectores;

pub use ancho::Ancho;
pub use geometria::{Caja3, Cuaternion, Punto2, Punto3, Vector3};

use crate::q32::Q32;
use ancho::U256;
use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Número Q64.64.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Q64(pub i128);

const FRAC: u32 = 64;
const UNO_RAW: i128 = 1 << FRAC;

/// Una magnitud (sin signo) con su signo, saturada a un `i128`.
const fn con_signo(m: u128, negativo: bool) -> i128 {
    if negativo {
        if m >= 1u128 << 127 { i128::MIN } else { -(m as i128) }
    } else if m > i128::MAX as u128 {
        i128::MAX
    } else {
        m as i128
    }
}

/// `a / b` redondeado al más cercano (las mitades se alejan del cero), para `i128` (b ≠ 0).
const fn div_redondeo(a: i128, b: i128) -> i128 {
    let medio = (b / 2).abs();
    if (a >= 0) == (b > 0) { (a + medio) / b } else { (a - medio) / b }
}

impl Q64 {
    pub const CERO: Q64 = Q64(0);
    pub const UNO: Q64 = Q64(UNO_RAW);
    pub const MEDIO: Q64 = Q64(UNO_RAW / 2);
    pub const MAX: Q64 = Q64(i128::MAX);
    pub const MIN: Q64 = Q64(i128::MIN);
    /// Menor valor positivo (2⁻⁶⁴).
    pub const EPSILON: Q64 = Q64(1);
    /// π, π/2, π/4 y 2π (calculadas con 80 cifras y redondeadas al más cercano).
    pub const PI: Q64 = Q64(57_952_155_664_616_982_739);
    pub const PI_2: Q64 = Q64(28_976_077_832_308_491_370);
    pub const PI_4: Q64 = Q64(14_488_038_916_154_245_685);
    pub const TAU: Q64 = Q64(115_904_311_329_233_965_478);

    /// Entero → Q64 (siempre entra).
    pub const fn de_entero(n: i64) -> Q64 {
        Q64((n as i128) << FRAC)
    }

    /// `num / den` al ulp más cercano (`den` ≠ 0; si es cero, satura).
    pub const fn de_fraccion(num: i64, den: i64) -> Q64 {
        if den == 0 {
            return if num >= 0 { Q64::MAX } else { Q64::MIN };
        }
        let n = U256::corrido(num.unsigned_abs() as u128, FRAC);
        let neg = (num < 0) != (den < 0);
        match n.dividir_redondeo(den.unsigned_abs() as u128) {
            Some(m) => Q64(con_signo(m, neg)),
            None => if neg { Q64::MIN } else { Q64::MAX },
        }
    }

    /// Desde Q32 (exacto).
    pub const fn de_q32(v: Q32) -> Q64 {
        Q64((v.0 as i128) << 32)
    }

    /// A Q32, redondeando (las mitades se alejan del cero) y saturando.
    pub const fn a_q32(self) -> Q32 {
        let m = self.0.unsigned_abs();
        let r = (m >> 32) + ((m >> 31) & 1);
        let v = con_signo(r, self.0 < 0);
        Q32(if v > i64::MAX as i128 { i64::MAX } else if v < i64::MIN as i128 { i64::MIN } else { v as i64 })
    }

    /// Parte entera hacia −∞.
    pub const fn piso(self) -> i64 {
        (self.0 >> FRAC) as i64
    }

    /// Entero más cercano (las mitades se alejan del cero).
    pub const fn redondear(self) -> i64 {
        let m = self.0.unsigned_abs();
        let r = ((m >> FRAC) + ((m >> (FRAC - 1)) & 1)) as i128;
        (if self.0 < 0 { -r } else { r }) as i64
    }

    pub const fn abs(self) -> Q64 {
        Q64(self.0.saturating_abs())
    }

    pub const fn es_negativo(self) -> bool {
        self.0 < 0
    }

    /// **El producto**: 256 bits exactos y un redondeo.
    pub const fn mul(self, o: Q64) -> Q64 {
        let neg = (self.0 < 0) != (o.0 < 0);
        match U256::mul(self.0.unsigned_abs(), o.0.unsigned_abs()).corrido_redondeo(FRAC) {
            Some(m) => Q64(con_signo(m, neg)),
            None => if neg { Q64::MIN } else { Q64::MAX },
        }
    }

    /// **La división** redondeada. `None` si `o` es cero.
    pub const fn dividir(self, o: Q64) -> Option<Q64> {
        if o.0 == 0 {
            return None;
        }
        let neg = (self.0 < 0) != (o.0 < 0);
        Some(match U256::corrido(self.0.unsigned_abs(), FRAC).dividir_redondeo(o.0.unsigned_abs()) {
            Some(m) => Q64(con_signo(m, neg)),
            None => if neg { Q64::MIN } else { Q64::MAX },
        })
    }

    /// `self · a / b` con el producto exacto (`b` ≠ 0, si no satura).
    pub const fn mul_div(self, a: Q64, b: Q64) -> Q64 {
        let neg = ((self.0 < 0) != (a.0 < 0)) != (b.0 < 0);
        if b.0 == 0 {
            return if neg { Q64::MIN } else { Q64::MAX };
        }
        match U256::mul(self.0.unsigned_abs(), a.0.unsigned_abs()).dividir_redondeo(b.0.unsigned_abs()) {
            Some(m) => Q64(con_signo(m, neg)),
            None => if neg { Q64::MIN } else { Q64::MAX },
        }
    }

    /// Raíz cuadrada (0 para negativos): ⌊√(x·2⁶⁴)⌋.
    pub const fn raiz(self) -> Q64 {
        if self.0 <= 0 {
            return Q64::CERO;
        }
        Q64(con_signo(U256::corrido(self.0 as u128, FRAC).raiz(), false))
    }

    /// Raíz de una suma exacta de productos de Q64 (Q128) → Q64: la longitud de un vector.
    pub const fn raiz_ancho(v: Ancho) -> Q64 {
        Q64(v.raiz())
    }

    /// El cociente de dos sumas de productos (Q128 / Q128) en Q64, redondeado; si `den` es
    /// cero, satura con el signo de `num`.
    pub const fn cociente_ancho(num: Ancho, den: Ancho) -> Q64 {
        match num.cociente(den) {
            Some(v) => Q64(v),
            None => if num.es_negativo() { Q64::MIN } else { Q64::MAX },
        }
    }

    /// El ángulo de (x, y) dados como sumas de productos (solo importa la proporción): se
    /// achican los dos a 126 bits si hace falta y va por [`Q64::atan2`].
    pub const fn atan2_ancho(y: Ancho, x: Ancho) -> Q64 {
        let b = if y.bits() > x.bits() { y.bits() } else { x.bits() };
        let k = b.saturating_sub(126);
        if k == 0 {
            Q64::atan2(Q64(y.a_i128_entero()), Q64(x.a_i128_entero()))
        } else {
            Q64::atan2(Q64(y.a_i128(k)), Q64(x.a_i128(k)))
        }
    }

    pub const fn min(self, o: Q64) -> Q64 {
        if self.0 <= o.0 { self } else { o }
    }

    pub const fn max(self, o: Q64) -> Q64 {
        if self.0 >= o.0 { self } else { o }
    }

    pub const fn clamp(self, lo: Q64, hi: Q64) -> Q64 {
        self.max(lo).min(hi)
    }

    /// `self / n` para un entero chico, redondeado (la división de 128 bits nativa).
    pub const fn div_entero(self, n: i64) -> Q64 {
        if n == 0 {
            return if self.0 >= 0 { Q64::MAX } else { Q64::MIN };
        }
        Q64(div_redondeo(self.0, n as i128))
    }
}

impl Add for Q64 {
    type Output = Q64;
    fn add(self, o: Q64) -> Q64 {
        Q64(self.0.saturating_add(o.0))
    }
}
impl Sub for Q64 {
    type Output = Q64;
    fn sub(self, o: Q64) -> Q64 {
        Q64(self.0.saturating_sub(o.0))
    }
}
impl Neg for Q64 {
    type Output = Q64;
    fn neg(self) -> Q64 {
        Q64(self.0.saturating_neg())
    }
}
impl Mul for Q64 {
    type Output = Q64;
    fn mul(self, o: Q64) -> Q64 {
        Q64::mul(self, o)
    }
}
/// División: si el divisor es cero, satura (usar `dividir` para detectarlo).
impl Div for Q64 {
    type Output = Q64;
    fn div(self, o: Q64) -> Q64 {
        match self.dividir(o) {
            Some(v) => v,
            None => if self.0 >= 0 { Q64::MAX } else { Q64::MIN },
        }
    }
}
impl AddAssign for Q64 {
    fn add_assign(&mut self, o: Q64) {
        *self = *self + o;
    }
}
impl SubAssign for Q64 {
    fn sub_assign(&mut self, o: Q64) {
        *self = *self - o;
    }
}
