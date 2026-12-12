//! **Los enteros de 256 bits** (2026-12-06, la migración a Q64): lo que necesita un Q64.64 para
//! multiplicar, dividir y sacar raíces con un solo redondeo. Rust no tiene un entero de 256 bits:
//! se arma con palabras de 64 y de 128.
//!
//! - [`U256`]: sin signo, (alto, bajo). El producto de dos `u128` (cuatro productos de 64, sin
//!   saltos), la división por un `u128` (el algoritmo D de Knuth, en palabras de 64 bits), la raíz
//!   entera y el corrimiento de 64 con redondeo.
//! - [`Ancho`]: con signo (complemento a dos), para acumular productos exactos de Q64 (Q128),
//!   como `i128` acumula los productos de Q32.

/// Un entero sin signo de 256 bits.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct U256 {
    pub alto: u128,
    pub bajo: u128,
}

impl U256 {
    pub const CERO: U256 = U256 { alto: 0, bajo: 0 };

    pub const fn de(v: u128) -> U256 {
        U256 { alto: 0, bajo: v }
    }

    /// `v · 2^k`, para k < 128.
    pub const fn corrido(v: u128, k: u32) -> U256 {
        if k == 0 { U256::de(v) } else { U256 { alto: v >> (128 - k), bajo: v << k } }
    }

    /// El producto exacto de dos `u128`: cuatro productos de 64 por 64, sin saltos.
    pub const fn mul(a: u128, b: u128) -> U256 {
        let (a1, a0, b1, b0) = (a >> 64, a as u64 as u128, b >> 64, b as u64 as u128);
        let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
        // El medio: p01 + p10 + la parte alta de p00, con sus acarreos.
        let (m, c1) = p01.overflowing_add(p10);
        let (m, c2) = m.overflowing_add(p00 >> 64);
        let bajo = (m << 64) | (p00 as u64 as u128);
        let alto = p11 + (m >> 64) + (((c1 as u128) + (c2 as u128)) << 64);
        U256 { alto, bajo }
    }

    pub const fn sumar(self, o: U256) -> U256 {
        let (bajo, c) = self.bajo.overflowing_add(o.bajo);
        U256 { alto: self.alto.wrapping_add(o.alto).wrapping_add(c as u128), bajo }
    }

    pub const fn restar(self, o: U256) -> U256 {
        let (bajo, b) = self.bajo.overflowing_sub(o.bajo);
        U256 { alto: self.alto.wrapping_sub(o.alto).wrapping_sub(b as u128), bajo }
    }

    pub const fn menor(self, o: U256) -> bool {
        self.alto < o.alto || (self.alto == o.alto && self.bajo < o.bajo)
    }

    pub const fn es_cero(self) -> bool {
        self.alto == 0 && self.bajo == 0
    }

    /// Cuántos bits ocupa.
    pub const fn bits(self) -> u32 {
        if self.alto != 0 { 256 - self.alto.leading_zeros() } else { 128 - self.bajo.leading_zeros() }
    }

    /// `(self + 2^(k−1)) >> k` (redondeo al más cercano, las mitades hacia arriba), para
    /// 0 < k < 128; `None` si no entra en un `u128`.
    pub const fn corrido_redondeo(self, k: u32) -> Option<u128> {
        let v = self.sumar(U256::de(1u128 << (k - 1)));
        if (v.alto >> k) != 0 {
            return None;
        }
        Some((v.alto << (128 - k)) | (v.bajo >> k))
    }

    /// **La división** por `d` (≠ 0): el cociente y el resto. `None` si el cociente no entra en
    /// un `u128` (es decir, si `alto ≥ d`). El algoritmo D de Knuth, en palabras de 64 bits.
    pub const fn dividir(self, d: u128) -> Option<(u128, u128)> {
        if d == 0 || self.alto >= d {
            return None;
        }
        if d >> 64 == 0 {
            // Divisor de una palabra: tres pasos de 128 / 64 (el resto siempre < d).
            let d = d as u64 as u128;
            // alto < d < 2⁶⁴: la palabra más alta es cero y el primer resto es alto.
            let (n1, n0) = (self.bajo >> 64, self.bajo as u64 as u128);
            let c = (self.alto << 64) | n1;
            let (q1, r) = (c / d, c % d);
            let c = (r << 64) | n0;
            let (q0, r) = (c / d, c % d);
            return Some(((q1 << 64) | q0, r));
        }
        // Normalizar: el bit alto del divisor en 1.
        let s = d.leading_zeros();
        let v = d << s;
        let (v1, v0) = ((v >> 64) as u64, v as u64);
        let n = U256::corrido_ancho(self, s);
        // u[4..0]: el dividendo corrido, en palabras de 64 (u4 sale del corrimiento).
        let mut u = [n.1 as u64, (n.1 >> 64) as u64, n.2 as u64, (n.2 >> 64) as u64, n.0 as u64];
        let b: u128 = 1 << 64;
        let mut q = [0u64; 3];
        let mut j = 2usize;
        loop {
            // La estimación del dígito del cociente con las dos palabras altas.
            let num = ((u[j + 2] as u128) << 64) | u[j + 1] as u128;
            let mut qhat = num / v1 as u128;
            let mut rhat = num % v1 as u128;
            while qhat >= b || qhat * v0 as u128 > ((rhat << 64) | u[j] as u128) {
                qhat -= 1;
                rhat += v1 as u128;
                if rhat >= b {
                    break;
                }
            }
            // u[j..=j+2] −= qhat · v (el producto en tres palabras, y la resta con su préstamo).
            let p0 = qhat * v0 as u128;
            let p1 = qhat * v1 as u128 + (p0 >> 64);
            let (pp0, pp1, pp2) = (p0 as u64, p1 as u64, (p1 >> 64) as u64);
            let (r0, b0) = u[j].overflowing_sub(pp0);
            let (r1, b1a) = u[j + 1].overflowing_sub(pp1);
            let (r1, b1b) = r1.overflowing_sub(b0 as u64);
            let (r2, b2a) = u[j + 2].overflowing_sub(pp2);
            let (r2, b2b) = r2.overflowing_sub((b1a || b1b) as u64);
            u[j] = r0;
            u[j + 1] = r1;
            u[j + 2] = r2;
            if b2a || b2b {
                // Se restó de más: volver a sumar v.
                qhat -= 1;
                let (s0, c0) = u[j].overflowing_add(v0);
                let (s1, c1a) = u[j + 1].overflowing_add(v1);
                let (s1, c1b) = s1.overflowing_add(c0 as u64);
                u[j] = s0;
                u[j + 1] = s1;
                u[j + 2] = u[j + 2].wrapping_add((c1a || c1b) as u64);
            }
            q[j] = qhat as u64;
            if j == 0 {
                break;
            }
            j -= 1;
        }
        if q[2] != 0 {
            return None;
        }
        // El resto queda en las dos palabras bajas (u[2] es cero), corrido.
        let resto = (((u[1] as u128) << 64) | u[0] as u128) >> s;
        Some((((q[1] as u128) << 64) | q[0] as u128, resto))
    }

    /// `self · 2^s` en 3 partes (lo que sale por arriba, alto, bajo), para s < 128.
    const fn corrido_ancho(n: U256, s: u32) -> (u128, u128, u128) {
        if s == 0 {
            return (0, n.bajo, n.alto);
        }
        let sale = n.alto >> (128 - s);
        let alto = (n.alto << s) | (n.bajo >> (128 - s));
        let bajo = n.bajo << s;
        (sale, bajo, alto)
    }

    /// La división redondeada al más cercano (las mitades se alejan del cero).
    pub const fn dividir_redondeo(self, d: u128) -> Option<u128> {
        match self.dividir(d) {
            Some((q, r)) => {
                // r ≥ d − r  ⟺  2r ≥ d (sin desbordar).
                if r >= d - r { q.checked_add(1) } else { Some(q) }
            }
            None => None,
        }
    }

    /// **La raíz entera** (piso) de un número de 256 bits.
    pub const fn raiz(self) -> u128 {
        if self.alto == 0 && self.bajo < 2 {
            return self.bajo;
        }
        // Newton desde una cota superior (la raíz entra en 128 bits). La cota sale de las 64
        // cifras de arriba (corridas un número par de lugares, 2m): √v < (⌊√arriba⌋ + 1)·2^m.
        // Trae unos 32 bits buenos: dos o tres vueltas en vez de siete u ocho.
        let b = self.bits();
        let m = if b > 64 { (b - 63) / 2 } else { 0 };
        let c = 2 * m;
        let arriba = if c == 0 {
            self.bajo as u64
        } else if c >= 128 {
            (self.alto >> (c - 128)) as u64
        } else {
            ((self.alto << (128 - c)) | (self.bajo >> c)) as u64
        };
        let s = raiz_u64(arriba) as u128 + 1;
        let mut x: u128 = if s.leading_zeros() <= m { u128::MAX } else { s << m };
        loop {
            let q = match self.dividir(x) {
                Some((q, _)) => q,
                None => u128::MAX,
            };
            // y = (x + q) / 2, sin desbordar.
            let y = (x >> 1) + (q >> 1) + (x & q & 1);
            if y >= x {
                return x;
            }
            x = y;
        }
    }
}

/// La raíz entera (piso) de un `u64`: Newton desde una cota superior, en 64 bits.
const fn raiz_u64(v: u64) -> u64 {
    if v < 2 {
        return v;
    }
    let k = (64 - v.leading_zeros()).div_ceil(2);
    let mut x: u64 = 1 << k;
    loop {
        let y = (x + v / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// **Un entero de 256 bits con signo** (complemento a dos): la suma exacta de productos de
/// Q64 (Q128), como `i128` lo es para Q32.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ancho {
    pub alto: i128,
    pub bajo: u128,
}

impl Ancho {
    pub const CERO: Ancho = Ancho { alto: 0, bajo: 0 };

    pub const fn de(v: i128) -> Ancho {
        Ancho { alto: if v < 0 { -1 } else { 0 }, bajo: v as u128 }
    }

    pub const fn es_negativo(self) -> bool {
        self.alto < 0
    }

    pub const fn neg(self) -> Ancho {
        let (bajo, c) = (!self.bajo).overflowing_add(1);
        Ancho { alto: (!self.alto).wrapping_add(c as i128), bajo }
    }

    pub const fn sumar(self, o: Ancho) -> Ancho {
        let (bajo, c) = self.bajo.overflowing_add(o.bajo);
        Ancho { alto: self.alto.wrapping_add(o.alto).wrapping_add(c as i128), bajo }
    }

    pub const fn restar(self, o: Ancho) -> Ancho {
        self.sumar(o.neg())
    }

    /// La magnitud sin signo.
    pub const fn magnitud(self) -> U256 {
        let v = if self.es_negativo() { self.neg() } else { self };
        U256 { alto: v.alto as u128, bajo: v.bajo }
    }

    const fn con_signo(m: U256, negativo: bool) -> Ancho {
        let v = Ancho { alto: m.alto as i128, bajo: m.bajo };
        if negativo { v.neg() } else { v }
    }

    /// El producto exacto de dos `i128`.
    pub const fn mul(a: i128, b: i128) -> Ancho {
        Ancho::con_signo(U256::mul(a.unsigned_abs(), b.unsigned_abs()), (a < 0) != (b < 0))
    }

    pub const fn menor(self, o: Ancho) -> bool {
        self.alto < o.alto || (self.alto == o.alto && self.bajo < o.bajo)
    }

    /// `self / 2^k` redondeado al más cercano (las mitades se alejan del cero), saturado a un
    /// `i128` (para 0 < k < 128): de Q128 a Q64 con un redondeo.
    pub const fn a_i128(self, k: u32) -> i128 {
        let neg = self.es_negativo();
        match self.magnitud().corrido_redondeo(k) {
            Some(m) if m <= i128::MAX as u128 => if neg { -(m as i128) } else { m as i128 },
            _ => if neg { i128::MIN } else { i128::MAX },
        }
    }

    /// `self / d` redondeado (las mitades se alejan del cero), saturado; `None` si `d` es cero.
    pub const fn dividir(self, d: i128) -> Option<i128> {
        if d == 0 {
            return None;
        }
        let neg = self.es_negativo() != (d < 0);
        Some(match self.magnitud().dividir_redondeo(d.unsigned_abs()) {
            Some(m) if m <= i128::MAX as u128 => if neg { -(m as i128) } else { m as i128 },
            _ => if neg { i128::MIN } else { i128::MAX },
        })
    }

    /// La raíz entera (piso) de un valor no negativo (0 si es negativo), saturada a un `i128`.
    pub const fn raiz(self) -> i128 {
        if self.es_negativo() {
            return 0;
        }
        let r = self.magnitud().raiz();
        if r > i128::MAX as u128 { i128::MAX } else { r as i128 }
    }

    /// Los bits que ocupa la magnitud.
    pub const fn bits(self) -> u32 {
        self.magnitud().bits()
    }

    /// El valor como `i128`, si entra (si no, saturado).
    pub const fn a_i128_entero(self) -> i128 {
        let m = self.magnitud();
        let neg = self.es_negativo();
        if m.alto != 0 || m.bajo > i128::MAX as u128 {
            return if neg { i128::MIN } else { i128::MAX };
        }
        if neg { -(m.bajo as i128) } else { m.bajo as i128 }
    }

    /// **El cociente de dos sumas de productos** con 64 bits de fracción: `self · 2⁶⁴ / d`,
    /// redondeado (las mitades se alejan del cero) y saturado; `None` si `d` es cero. Es el
    /// cociente de dos Q128 dado en Q64 (por ejemplo, un producto escalar dividido por un
    /// largo al cuadrado). Si `d` pasa de 128 bits, los dos se achican igual: el error queda
    /// por debajo de 2⁻⁶³ unidades del resultado.
    pub const fn cociente(self, d: Ancho) -> Option<i128> {
        let (n, d_m) = (self.magnitud(), d.magnitud());
        if d_m.es_cero() {
            return None;
        }
        let neg = self.es_negativo() != d.es_negativo();
        let s = d_m.bits().saturating_sub(128);
        let (n, dd) = (n.corrido_der(s), d_m.corrido_der(s).bajo);
        let saturado = if neg { i128::MIN } else { i128::MAX };
        if n.bits() + 64 > 256 {
            return Some(saturado);
        }
        let n64 = U256 { alto: (n.alto << 64) | (n.bajo >> 64), bajo: n.bajo << 64 };
        Some(match n64.dividir_redondeo(dd) {
            Some(m) if m <= i128::MAX as u128 => if neg { -(m as i128) } else { m as i128 },
            _ => saturado,
        })
    }
}

/// El orden de las magnitudes.
impl Ord for U256 {
    fn cmp(&self, o: &U256) -> core::cmp::Ordering {
        (self.alto, self.bajo).cmp(&(o.alto, o.bajo))
    }
}
impl PartialOrd for U256 {
    fn partial_cmp(&self, o: &U256) -> Option<core::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

/// El orden de los enteros (con signo): así `<`, `min` y `max` valen como en `i128`.
impl Ord for Ancho {
    fn cmp(&self, o: &Ancho) -> core::cmp::Ordering {
        (self.alto, self.bajo).cmp(&(o.alto, o.bajo))
    }
}
impl PartialOrd for Ancho {
    fn partial_cmp(&self, o: &Ancho) -> Option<core::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
/// Suma, resta y negación exactas (las sumas de productos de Q64 entran de sobra en 256 bits).
impl core::ops::Add for Ancho {
    type Output = Ancho;
    fn add(self, o: Ancho) -> Ancho {
        self.sumar(o)
    }
}
impl core::ops::Sub for Ancho {
    type Output = Ancho;
    fn sub(self, o: Ancho) -> Ancho {
        self.restar(o)
    }
}
impl core::ops::Neg for Ancho {
    type Output = Ancho;
    fn neg(self) -> Ancho {
        Ancho::neg(self)
    }
}

impl U256 {
    /// `self >> k`, truncando (0 ≤ k ≤ 255).
    pub const fn corrido_der(self, k: u32) -> U256 {
        if k == 0 {
            self
        } else if k >= 128 {
            U256 { alto: 0, bajo: if k >= 256 { 0 } else { self.alto >> (k - 128) } }
        } else {
            U256 { alto: self.alto >> k, bajo: (self.bajo >> k) | (self.alto << (128 - k)) }
        }
    }
}
