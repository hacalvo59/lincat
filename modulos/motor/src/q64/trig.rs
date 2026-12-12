//! **Seno, coseno y `atan2` en Q64.** La reducción del ángulo usa π/2 en Q126 (y un producto de
//! 256 bits), así un ángulo grande no pierde bits. Las series de Taylor alcanzan 2⁻⁶⁴: el seno
//! hasta x²³ y el coseno hasta x²⁴ en |x| ≤ π/4; la arcotangente hasta u⁵¹ en |u| ≤ tan(π/8).

use super::ancho::U256;
use super::{div_redondeo, Q64, UNO_RAW};

/// π/2 en Q126 (calculada con 80 cifras).
const PI_2_Q126: u128 = 133_628_573_008_120_843_482_460_046_645_233_847_913;
/// tan(π/8) = √2 − 1, en Q64.
const TAN_PI_8: i128 = 7_640_891_576_956_012_809;

impl Q64 {
    /// Reduce el ángulo a `r ∈ [−π/4, π/4]` y el cuadrante `k` (mod 4).
    const fn reducir(self) -> (Q64, u8) {
        let k = div_redondeo(self.0, Q64::PI_2.0);
        // r = a − k·π/2, en Q126: a·2⁶² − k·(π/2 en Q126), con magnitudes de 256 bits.
        let a = U256::corrido(self.0.unsigned_abs(), 62);
        let kp = U256::mul(k.unsigned_abs(), PI_2_Q126);
        // a y k tienen el mismo signo (k es el redondeo de a / (π/2)).
        let (dif, neg) = if a.menor(kp) { (kp.restar(a), true) } else { (a.restar(kp), false) };
        let r = match dif.corrido_redondeo(62) {
            Some(m) => m as i128,
            None => 0,
        };
        let r = if neg != (self.0 < 0) { -r } else { r };
        (Q64(r), k.rem_euclid(4) as u8)
    }

    /// Seno por Taylor en |x| ≤ π/4 (hasta x²³).
    const fn sin_reducido(x: Q64) -> Q64 {
        let x2 = x.mul(x);
        let mut acc = Q64::UNO;
        let mut n: i64 = 23;
        while n >= 3 {
            // acc = 1 − x²/((n−1)·n) · acc
            acc = Q64(UNO_RAW - x2.mul(acc).div_entero((n - 1) * n).0);
            n -= 2;
        }
        x.mul(acc)
    }

    /// Coseno por Taylor en |x| ≤ π/4 (hasta x²⁴).
    const fn cos_reducido(x: Q64) -> Q64 {
        let x2 = x.mul(x);
        let mut acc = Q64::UNO;
        let mut n: i64 = 24;
        while n >= 2 {
            acc = Q64(UNO_RAW - x2.mul(acc).div_entero((n - 1) * n).0);
            n -= 2;
        }
        acc
    }

    pub const fn sin(self) -> Q64 {
        self.sin_cos().0
    }

    pub const fn cos(self) -> Q64 {
        self.sin_cos().1
    }

    /// (seno, coseno), de una sola reducción.
    pub const fn sin_cos(self) -> (Q64, Q64) {
        let (r, k) = self.reducir();
        let (s, c) = (Q64::sin_reducido(r), Q64::cos_reducido(r));
        match k {
            0 => (s, c),
            1 => (c, Q64(-s.0)),
            2 => (Q64(-s.0), Q64(-c.0)),
            _ => (Q64(-c.0), s),
        }
    }

    /// atan(t) para t ∈ [0, 1].
    const fn atan_01(t: Q64) -> Q64 {
        // Si t > tan(π/8): atan(t) = π/4 + atan((t − 1)/(t + 1)), con |u| ≤ tan(π/8).
        let (base, u) = if t.0 > TAN_PI_8 {
            let num = Q64(t.0 - UNO_RAW);
            let den = Q64(t.0 + UNO_RAW);
            (Q64::PI_4, match num.dividir(den) {
                Some(v) => v,
                None => Q64::CERO,
            })
        } else {
            (Q64::CERO, t)
        };
        // u − u³/3 + u⁵/5 − … hasta u⁵¹ (|u| ≤ 0,4143: 2⁻⁶⁴ se alcanza antes).
        let u2 = u.mul(u);
        let mut acc = Q64::CERO;
        let mut n: i64 = 51;
        while n >= 1 {
            // acc = 1/n − u²·acc
            acc = Q64(div_redondeo(UNO_RAW, n as i128) - u2.mul(acc).0);
            n -= 2;
        }
        Q64(base.0 + u.mul(acc).0)
    }

    /// Ángulo de (x, y) en (−π, π]. `atan2(0, 0)` = 0.
    pub const fn atan2(y: Q64, x: Q64) -> Q64 {
        if x.0 == 0 && y.0 == 0 {
            return Q64::CERO;
        }
        let (ax, ay) = (x.0.unsigned_abs(), y.0.unsigned_abs());
        let (num, den, invertir) = if ay <= ax { (ay, ax, false) } else { (ax, ay, true) };
        // t = num / den ∈ [0, 1], en Q64.
        let t = match U256::corrido(num, 64).dividir_redondeo(den) {
            Some(m) => Q64(m as i128),
            None => Q64::UNO,
        };
        let mut a = Q64::atan_01(t);
        if invertir {
            a = Q64(Q64::PI_2.0 - a.0);
        }
        if x.0 < 0 {
            a = Q64(Q64::PI.0 - a.0);
        }
        if y.0 < 0 {
            a = Q64(-a.0);
        }
        a
    }
}
