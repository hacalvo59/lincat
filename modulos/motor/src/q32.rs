//! Punto fijo Q32.32 para CAM/CAD: 32 bits de parte entera y 32 de fracción en
//! un `i64`. Rango ±2 147 483 648 (más de 2 km en milímetros) con resolución
//! 2⁻³² ≈ 0,00000000023. Sin floats: los productos van en `i128`, así el
//! resultado es idéntico en cualquier máquina (determinista).
//!
//! - Aritmética saturada (nunca da la vuelta) con redondeo al más cercano.
//! - Lectura y escritura decimal EXACTAS (para G-code y DXF): "12.3456" se
//!   convierte sin pasar por `f64`.
//! - `sin`, `cos`, `atan2` y `raiz` con error de pocas unidades de 2⁻³².

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Número Q32.32.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Q32(pub i64);

const FRAC: u32 = 32;
const UNO_RAW: i64 = 1 << FRAC;

#[inline]
const fn sat(v: i128) -> i64 {
    if v > i64::MAX as i128 {
        i64::MAX
    } else if v < i64::MIN as i128 {
        i64::MIN
    } else {
        v as i64
    }
}

/// `a / b` redondeado al más cercano (b ≠ 0).
#[inline]
const fn div_redondeo(a: i128, b: i128) -> i128 {
    let medio = if b > 0 { b / 2 } else { -b / 2 };
    if (a >= 0) == (b > 0) { (a + medio) / b } else { (a - medio) / b }
}

/// Como `div_redondeo`, en 64 bits (mismo resultado cuando todo entra en i64;
/// mucho más rápido que la división de 128 bits).
const fn div_redondeo64(a: i64, b: i64) -> i64 {
    let medio = if b > 0 { b / 2 } else { -b / 2 };
    if (a >= 0) == (b > 0) { (a + medio) / b } else { (a - medio) / b }
}

/// Raíz cuadrada entera (piso) de un u128.
const fn isqrt_u128(v: u128) -> u128 {
    if v < 2 {
        return v;
    }
    // Newton desde una cota superior.
    let mut x = 1u128 << ((128 - v.leading_zeros()).div_ceil(2));
    loop {
        let y = (x + v / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// π/2 en Q64 (64 bits de fracción) para reducir ángulos sin perder precisión.
const PI_2_Q64: i128 = 0x1921f_b544_42d1_846a;

impl Q32 {
    pub const CERO: Q32 = Q32(0);
    pub const UNO: Q32 = Q32(UNO_RAW);
    pub const MEDIO: Q32 = Q32(UNO_RAW / 2);
    pub const MAX: Q32 = Q32(i64::MAX);
    pub const MIN: Q32 = Q32(i64::MIN);
    /// Menor valor positivo (2⁻³²).
    pub const EPSILON: Q32 = Q32(1);
    pub const PI: Q32 = Q32(13_493_037_705);
    pub const PI_2: Q32 = Q32((PI_2_Q64 >> 32) as i64 + ((PI_2_Q64 >> 31) & 1) as i64);
    pub const PI_4: Q32 = Q32(3_373_259_426);
    pub const TAU: Q32 = Q32(2 * 13_493_037_705);

    /// Entero → Q32 (satura fuera de rango).
    pub const fn de_entero(n: i64) -> Q32 {
        Q32(sat((n as i128) << FRAC))
    }

    /// `num / den` exacto al ulp más cercano (`den` ≠ 0).
    pub const fn de_fraccion(num: i64, den: i64) -> Q32 {
        Q32(sat(div_redondeo((num as i128) << FRAC, den as i128)))
    }

    /// Desde Q16.16 (el punto fijo de la UI).
    pub const fn de_q16(v: i32) -> Q32 {
        Q32((v as i64) << 16)
    }

    /// A Q16.16, redondeando y saturando.
    pub const fn a_q16(self) -> i32 {
        let v = (self.0 as i128 + (1 << 15)) >> 16;
        if v > i32::MAX as i128 { i32::MAX } else if v < i32::MIN as i128 { i32::MIN } else { v as i32 }
    }

    /// Parte entera hacia −∞.
    pub const fn piso(self) -> i64 {
        self.0 >> FRAC
    }

    /// Entero más cercano (las mitades se alejan del cero).
    pub const fn redondear(self) -> i64 {
        if self.0 >= 0 {
            ((self.0 as i128 + (UNO_RAW as i128 / 2)) >> FRAC) as i64
        } else {
            -(((-(self.0 as i128)) + (UNO_RAW as i128 / 2)) >> FRAC) as i64
        }
    }

    pub const fn abs(self) -> Q32 {
        Q32(self.0.saturating_abs())
    }

    pub const fn es_negativo(self) -> bool {
        self.0 < 0
    }

    pub const fn mul(self, o: Q32) -> Q32 {
        let p = self.0 as i128 * o.0 as i128;
        Q32(sat((p + (1i128 << (FRAC - 1))) >> FRAC))
    }

    /// División redondeada. `None` si `o` es cero.
    pub const fn dividir(self, o: Q32) -> Option<Q32> {
        if o.0 == 0 {
            return None;
        }
        Some(Q32(sat(div_redondeo((self.0 as i128) << FRAC, o.0 as i128))))
    }

    /// `self · a / b` sin perder precisión intermedia (`b` ≠ 0, si no satura).
    pub const fn mul_div(self, a: Q32, b: Q32) -> Q32 {
        if b.0 == 0 {
            return if (self.0 >= 0) == (a.0 >= 0) { Q32::MAX } else { Q32::MIN };
        }
        Q32(sat(div_redondeo(self.0 as i128 * a.0 as i128, b.0 as i128)))
    }

    /// Raíz cuadrada (0 para negativos).
    pub const fn raiz(self) -> Q32 {
        if self.0 <= 0 {
            return Q32::CERO;
        }
        Q32(isqrt_u128((self.0 as u128) << FRAC) as i64)
    }

    /// Raíz de un valor en Q64 (p. ej. una suma de productos Q32·Q32) → Q32.
    pub const fn raiz_q64(v: i128) -> Q32 {
        if v <= 0 {
            return Q32::CERO;
        }
        let r = isqrt_u128(v as u128);
        Q32(if r > i64::MAX as u128 { i64::MAX } else { r as i64 })
    }

    pub const fn min(self, o: Q32) -> Q32 {
        if self.0 <= o.0 { self } else { o }
    }

    pub const fn max(self, o: Q32) -> Q32 {
        if self.0 >= o.0 { self } else { o }
    }

    pub const fn clamp(self, lo: Q32, hi: Q32) -> Q32 {
        self.max(lo).min(hi)
    }

    // ── Trigonometría ────────────────────────────────────────────────

    /// Reduce el ángulo a `r ∈ [−π/4, π/4]` y el cuadrante `k` (mod 4).
    /// La reducción usa π/2 en Q64 para no perder precisión con ángulos grandes.
    const fn reducir(self) -> (Q32, u8) {
        let a = (self.0 as i128) << 32; // Q64
        // k = redondeo(a / (π/2))
        let k = div_redondeo(a, PI_2_Q64);
        let r = a - k * PI_2_Q64; // Q64, |r| ≤ π/4
        let r32 = (r + (1i128 << 31)) >> 32;
        (Q32(r32 as i64), (k.rem_euclid(4)) as u8)
    }

    /// Seno por serie de Taylor en |x| ≤ π/4 (términos hasta x¹³).
    const fn sin_reducido(x: Q32) -> Q32 {
        let x2 = x.mul(x);
        // Horner: x(1 − x²/(2·3)(1 − x²/(4·5)(1 − …)))
        let mut acc = Q32::UNO;
        let mut n: i64 = 13;
        while n >= 3 {
            // acc = 1 − x²/((n−1)·n) · acc
            let t = x2.mul(acc);
            acc = Q32(Q32::UNO.0 - div_redondeo64(t.0, (n - 1) * n));
            n -= 2;
        }
        x.mul(acc)
    }

    /// Coseno por serie de Taylor en |x| ≤ π/4 (términos hasta x¹⁴).
    const fn cos_reducido(x: Q32) -> Q32 {
        let x2 = x.mul(x);
        let mut acc = Q32::UNO;
        let mut n: i64 = 14;
        while n >= 2 {
            let t = x2.mul(acc);
            acc = Q32(Q32::UNO.0 - div_redondeo64(t.0, (n - 1) * n));
            n -= 2;
        }
        acc
    }

    /// Seno (ángulo en radianes).
    pub const fn sin(self) -> Q32 {
        let (r, k) = self.reducir();
        match k {
            0 => Q32::sin_reducido(r),
            1 => Q32::cos_reducido(r),
            2 => Q32(-Q32::sin_reducido(r).0),
            _ => Q32(-Q32::cos_reducido(r).0),
        }
    }

    /// Coseno (ángulo en radianes).
    pub const fn cos(self) -> Q32 {
        let (r, k) = self.reducir();
        match k {
            0 => Q32::cos_reducido(r),
            1 => Q32(-Q32::sin_reducido(r).0),
            2 => Q32(-Q32::cos_reducido(r).0),
            _ => Q32::sin_reducido(r),
        }
    }

    /// (seno, coseno) de una sola reducción y una sola evaluación de cada serie
    /// (da lo mismo, bit a bit, que `sin()` y `cos()` por separado).
    pub const fn sin_cos(self) -> (Q32, Q32) {
        let (r, k) = self.reducir();
        let (s, c) = (Q32::sin_reducido(r), Q32::cos_reducido(r));
        match k {
            0 => (s, c),
            1 => (c, Q32(-s.0)),
            2 => (Q32(-s.0), Q32(-c.0)),
            _ => (Q32(-c.0), s),
        }
    }

    /// atan(t) para t ∈ [0, 1].
    const fn atan_01(t: Q32) -> Q32 {
        const TAN_PI_8: i64 = 1_779_033_704;
        // Si t > tan(π/8): atan(t) = π/4 + atan((t − 1)/(t + 1)), con |u| ≤ tan(π/8).
        let (base, u) = if t.0 > TAN_PI_8 {
            let num = (t.0 - UNO_RAW) as i128;
            let den = (t.0 + UNO_RAW) as i128;
            (Q32::PI_4, Q32(div_redondeo(num << FRAC, den) as i64))
        } else {
            (Q32::CERO, t)
        };
        // Serie: u − u³/3 + u⁵/5 − … (|u| ≤ 0,4143: 2⁻³² se alcanza en ~u²⁷).
        let u2 = u.mul(u);
        let mut acc = Q32::CERO;
        let mut n: i64 = 27;
        while n >= 1 {
            // acc = 1/n − u²·acc
            acc = Q32(Q32::de_fraccion(1, n).0 - u2.mul(acc).0);
            n -= 2;
        }
        Q32(base.0 + u.mul(acc).0)
    }

    /// Ángulo de (x, y) en (−π, π]. `atan2(0, 0)` = 0.
    pub const fn atan2(y: Q32, x: Q32) -> Q32 {
        if x.0 == 0 && y.0 == 0 {
            return Q32::CERO;
        }
        let ax = x.0.unsigned_abs() as i128;
        let ay = y.0.unsigned_abs() as i128;
        let (num, den, invertir) = if ay <= ax { (ay, ax, false) } else { (ax, ay, true) };
        let t = Q32(div_redondeo(num << FRAC, den) as i64);
        let mut a = Q32::atan_01(t);
        if invertir {
            a = Q32(Q32::PI_2.0 - a.0);
        }
        if x.0 < 0 {
            a = Q32(Q32::PI.0 - a.0);
        }
        if y.0 < 0 {
            a = Q32(-a.0);
        }
        a
    }

    // ── Decimal exacto ───────────────────────────────────────────────

    /// Lee un decimal ("−12.3456", "+.5", "7"). Hasta 18 decimales; el resto se
    /// redondea. `None` si no es un número o no entra en el rango.
    pub fn leer(texto: &[u8]) -> Option<Q32> {
        let mut i = 0;
        let negativo = match texto.first() {
            Some(b'-') => { i = 1; true }
            Some(b'+') => { i = 1; false }
            _ => false,
        };
        let mut entero: i128 = 0;
        let mut frac: i128 = 0;
        let mut escala: i128 = 1;
        let mut digitos = 0;
        let mut punto = false;
        let mut redondeo_extra = false;
        while i < texto.len() {
            match texto[i] {
                b'0'..=b'9' => {
                    let d = (texto[i] - b'0') as i128;
                    digitos += 1;
                    if !punto {
                        entero = entero * 10 + d;
                        if entero > (1i128 << 40) {
                            return None;
                        }
                    } else if escala < 1_000_000_000_000_000_000 {
                        frac = frac * 10 + d;
                        escala *= 10;
                    } else if escala == 1_000_000_000_000_000_000 && !redondeo_extra {
                        // Primer dígito descartado: decide el redondeo.
                        if d >= 5 {
                            frac += 1;
                        }
                        redondeo_extra = true;
                    }
                }
                b'.' if !punto => punto = true,
                _ => return None,
            }
            i += 1;
        }
        if digitos == 0 {
            return None;
        }
        let raw = (entero << FRAC) + div_redondeo(frac << FRAC, escala);
        let raw = if negativo { -raw } else { raw };
        if raw > i64::MAX as i128 || raw < i64::MIN as i128 {
            return None;
        }
        Some(Q32(raw as i64))
    }

    /// Escribe el número con `decimales` cifras (0..=10), redondeado, en `buf`.
    /// Devuelve el texto. Sin ceros de más ni "-0".
    pub fn escribir(self, decimales: u32, buf: &mut [u8; 32]) -> &str {
        let decimales = decimales.min(10);
        let pot = 10i128.pow(decimales);
        // Valor escalado a 10^decimales, redondeado.
        let mut v = div_redondeo(self.0 as i128 * pot, UNO_RAW as i128);
        let negativo = v < 0;
        if negativo {
            v = -v;
        }
        let mut tmp = [0u8; 32];
        let mut n = 0;
        let mut d = 0;
        loop {
            if decimales > 0 && d == decimales {
                tmp[n] = b'.';
                n += 1;
            }
            tmp[n] = b'0' + (v % 10) as u8;
            n += 1;
            v /= 10;
            d += 1;
            if v == 0 && d > decimales {
                break;
            }
        }
        if negativo {
            tmp[n] = b'-';
            n += 1;
        }
        for k in 0..n {
            buf[k] = tmp[n - 1 - k];
        }
        // SAFETY de tipos: solo dígitos ASCII, '.' y '-'.
        core::str::from_utf8(&buf[..n]).unwrap_or("")
    }

    /// Como `escribir`, pero quita los ceros finales y el punto si sobra
    /// ("12.500" → "12.5", "3.000" → "3"): el estilo habitual del G-code.
    pub fn escribir_corto(self, decimales: u32, buf: &mut [u8; 32]) -> &str {
        let n = self.escribir(decimales, buf).len();
        let mut fin = n;
        if buf[..n].contains(&b'.') {
            while fin > 0 && buf[fin - 1] == b'0' {
                fin -= 1;
            }
            if fin > 0 && buf[fin - 1] == b'.' {
                fin -= 1;
            }
        }
        if &buf[..fin] == b"-0" {
            buf[0] = b'0';
            fin = 1;
        }
        core::str::from_utf8(&buf[..fin]).unwrap_or("")
    }
}

impl Add for Q32 {
    type Output = Q32;
    fn add(self, o: Q32) -> Q32 {
        Q32(self.0.saturating_add(o.0))
    }
}
impl Sub for Q32 {
    type Output = Q32;
    fn sub(self, o: Q32) -> Q32 {
        Q32(self.0.saturating_sub(o.0))
    }
}
impl Neg for Q32 {
    type Output = Q32;
    fn neg(self) -> Q32 {
        Q32(self.0.saturating_neg())
    }
}
impl Mul for Q32 {
    type Output = Q32;
    fn mul(self, o: Q32) -> Q32 {
        Q32::mul(self, o)
    }
}
/// División: si el divisor es cero, satura (usar `dividir` para detectarlo).
impl Div for Q32 {
    type Output = Q32;
    fn div(self, o: Q32) -> Q32 {
        match self.dividir(o) {
            Some(v) => v,
            None => if self.0 >= 0 { Q32::MAX } else { Q32::MIN },
        }
    }
}
impl AddAssign for Q32 {
    fn add_assign(&mut self, o: Q32) {
        *self = *self + o;
    }
}
impl SubAssign for Q32 {
    fn sub_assign(&mut self, o: Q32) {
        *self = *self - o;
    }
}

// ── Puntos y vectores 3D ─────────────────────────────────────────────

/// Vector 3D en Q32.32.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Vector3 {
    pub x: Q32,
    pub y: Q32,
    pub z: Q32,
}

/// Punto 3D en Q32.32.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Punto3 {
    pub x: Q32,
    pub y: Q32,
    pub z: Q32,
}

impl Vector3 {
    pub const CERO: Vector3 = Vector3::new(Q32::CERO, Q32::CERO, Q32::CERO);
    pub const X: Vector3 = Vector3::new(Q32::UNO, Q32::CERO, Q32::CERO);
    pub const Y: Vector3 = Vector3::new(Q32::CERO, Q32::UNO, Q32::CERO);
    pub const Z: Vector3 = Vector3::new(Q32::CERO, Q32::CERO, Q32::UNO);

    pub const fn new(x: Q32, y: Q32, z: Q32) -> Self {
        Self { x, y, z }
    }

    /// Eje unitario por índice (0 = X, 1 = Y, 2 = Z).
    pub const fn eje(i: usize) -> Self {
        match i {
            0 => Vector3::X,
            1 => Vector3::Y,
            _ => Vector3::Z,
        }
    }

    /// Producto escalar en Q64 (sin redondeo: para longitudes exactas).
    pub const fn punto_q64(&self, o: &Vector3) -> i128 {
        self.x.0 as i128 * o.x.0 as i128 + self.y.0 as i128 * o.y.0 as i128 + self.z.0 as i128 * o.z.0 as i128
    }

    /// Producto escalar.
    pub const fn punto(&self, o: &Vector3) -> Q32 {
        Q32(sat((self.punto_q64(o) + (1i128 << 31)) >> FRAC))
    }

    pub fn cruz(&self, o: &Vector3) -> Vector3 {
        Vector3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    /// Longitud (raíz exacta del producto escalar en Q64).
    pub const fn longitud(&self) -> Q32 {
        Q32::raiz_q64(self.punto_q64(self))
    }

    /// Vector unitario (cero si el vector es cero).
    pub fn normalizar(&self) -> Vector3 {
        let l = self.longitud();
        if l.0 == 0 {
            return Vector3::CERO;
        }
        Vector3::new(self.x / l, self.y / l, self.z / l)
    }

    pub fn escalar(&self, s: Q32) -> Vector3 {
        Vector3::new(self.x * s, self.y * s, self.z * s)
    }

    /// Componente por índice (0 = X, 1 = Y, 2 = Z).
    pub const fn comp(&self, i: usize) -> Q32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

impl Punto3 {
    pub const ORIGEN: Punto3 = Punto3::new(Q32::CERO, Q32::CERO, Q32::CERO);

    pub const fn new(x: Q32, y: Q32, z: Q32) -> Self {
        Self { x, y, z }
    }

    pub const fn de_enteros(x: i64, y: i64, z: i64) -> Self {
        Self::new(Q32::de_entero(x), Q32::de_entero(y), Q32::de_entero(z))
    }

    pub fn distancia(&self, o: &Punto3) -> Q32 {
        (*o - *self).longitud()
    }

    /// Componente por índice (0 = X, 1 = Y, 2 = Z).
    pub const fn comp(&self, i: usize) -> Q32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// Copia con la componente `i` cambiada.
    pub const fn con(mut self, i: usize, v: Q32) -> Punto3 {
        match i {
            0 => self.x = v,
            1 => self.y = v,
            _ => self.z = v,
        }
        self
    }

    /// Punto en `t` del segmento self→o (t = 0 en self, 1 en o).
    pub fn lerp(&self, o: &Punto3, t: Q32) -> Punto3 {
        *self + (*o - *self).escalar(t)
    }
}

impl Add for Vector3 {
    type Output = Vector3;
    fn add(self, o: Vector3) -> Vector3 {
        Vector3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for Vector3 {
    type Output = Vector3;
    fn sub(self, o: Vector3) -> Vector3 {
        Vector3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Neg for Vector3 {
    type Output = Vector3;
    fn neg(self) -> Vector3 {
        Vector3::new(-self.x, -self.y, -self.z)
    }
}
impl Add<Vector3> for Punto3 {
    type Output = Punto3;
    fn add(self, v: Vector3) -> Punto3 {
        Punto3::new(self.x + v.x, self.y + v.y, self.z + v.z)
    }
}
impl Sub<Vector3> for Punto3 {
    type Output = Punto3;
    fn sub(self, v: Vector3) -> Punto3 {
        Punto3::new(self.x - v.x, self.y - v.y, self.z - v.z)
    }
}
impl Sub for Punto3 {
    type Output = Vector3;
    fn sub(self, o: Punto3) -> Vector3 {
        Vector3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

/// Punto (o vector) 2D en Q32.32.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Punto2 {
    pub x: Q32,
    pub y: Q32,
}

impl Punto2 {
    pub const ORIGEN: Punto2 = Punto2 { x: Q32::CERO, y: Q32::CERO };

    pub const fn new(x: Q32, y: Q32) -> Self {
        Self { x, y }
    }

    pub const fn de_enteros(x: i64, y: i64) -> Self {
        Self::new(Q32::de_entero(x), Q32::de_entero(y))
    }

    /// Producto vectorial z (a × b) en Q64, sin redondeo.
    pub const fn cruz_q64(&self, o: &Punto2) -> i128 {
        self.x.0 as i128 * o.y.0 as i128 - self.y.0 as i128 * o.x.0 as i128
    }

    pub const fn cruz(&self, o: &Punto2) -> Q32 {
        let v = self.cruz_q64(o);
        Q32(if (v >> 32) > i64::MAX as i128 { i64::MAX } else if (v >> 32) < i64::MIN as i128 { i64::MIN } else { ((v + (1 << 31)) >> 32) as i64 })
    }

    pub fn punto(&self, o: &Punto2) -> Q32 {
        self.x * o.x + self.y * o.y
    }

    /// Longitud exacta (raíz de la suma en Q64).
    pub const fn longitud(&self) -> Q32 {
        Q32::raiz_q64(self.x.0 as i128 * self.x.0 as i128 + self.y.0 as i128 * self.y.0 as i128)
    }

    pub fn distancia(&self, o: &Punto2) -> Q32 {
        (*o - *self).longitud()
    }

    pub fn escalar(&self, s: Q32) -> Punto2 {
        Punto2::new(self.x * s, self.y * s)
    }

    /// Unitario (cero si es cero).
    pub fn normalizar(&self) -> Punto2 {
        let l = self.longitud();
        if l == Q32::CERO {
            return Punto2::ORIGEN;
        }
        Punto2::new(self.x / l, self.y / l)
    }

    /// Girado 90° antihorario (normal izquierda).
    pub fn izquierda(&self) -> Punto2 {
        Punto2::new(-self.y, self.x)
    }

    /// Ángulo en (−π, π].
    pub fn angulo(&self) -> Q32 {
        Q32::atan2(self.y, self.x)
    }

    /// Punto a distancia `r` en el ángulo `ang`.
    pub fn polar(&self, r: Q32, ang: Q32) -> Punto2 {
        let (s, c) = ang.sin_cos();
        Punto2::new(self.x + r * c, self.y + r * s)
    }

    /// ¿A menos de `tol` en cada eje? (comparación rápida de extremos).
    pub fn cerca(&self, o: &Punto2, tol: Q32) -> bool {
        (self.x - o.x).abs() <= tol && (self.y - o.y).abs() <= tol
    }
}

impl Add for Punto2 {
    type Output = Punto2;
    fn add(self, o: Punto2) -> Punto2 {
        Punto2::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Punto2 {
    type Output = Punto2;
    fn sub(self, o: Punto2) -> Punto2 {
        Punto2::new(self.x - o.x, self.y - o.y)
    }
}
impl Neg for Punto2 {
    type Output = Punto2;
    fn neg(self) -> Punto2 {
        Punto2::new(-self.x, -self.y)
    }
}

/// Caja alineada a los ejes (envolvente), en Q32.32.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Caja3 {
    pub min: Punto3,
    pub max: Punto3,
}

impl Caja3 {
    /// Caja vacía: cualquier `incluir` la reemplaza por el punto.
    pub const VACIA: Caja3 = Caja3 {
        min: Punto3::new(Q32::MAX, Q32::MAX, Q32::MAX),
        max: Punto3::new(Q32::MIN, Q32::MIN, Q32::MIN),
    };

    pub const fn new(min: Punto3, max: Punto3) -> Self {
        Self { min, max }
    }

    pub const fn es_vacia(&self) -> bool {
        self.min.x.0 > self.max.x.0 || self.min.y.0 > self.max.y.0 || self.min.z.0 > self.max.z.0
    }

    /// ¿min ≤ max en los tres ejes?
    pub const fn es_valida(&self) -> bool {
        !self.es_vacia()
    }

    pub const fn incluir(self, p: Punto3) -> Caja3 {
        Caja3 {
            min: Punto3::new(self.min.x.min(p.x), self.min.y.min(p.y), self.min.z.min(p.z)),
            max: Punto3::new(self.max.x.max(p.x), self.max.y.max(p.y), self.max.z.max(p.z)),
        }
    }

    pub const fn unir(self, o: Caja3) -> Caja3 {
        if o.es_vacia() {
            return self;
        }
        self.incluir(o.min).incluir(o.max)
    }

    pub const fn contiene(&self, p: Punto3) -> bool {
        p.x.0 >= self.min.x.0 && p.x.0 <= self.max.x.0
            && p.y.0 >= self.min.y.0 && p.y.0 <= self.max.y.0
            && p.z.0 >= self.min.z.0 && p.z.0 <= self.max.z.0
    }
}

// ── Cuaternión ───────────────────────────────────────────────────────

/// Rotación 3D en Q32.32 (cuaternión unitario w + xi + yj + zk). Es la de la
/// capa 0 del objeto universal y la de la cámara: todo número es Q32.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cuaternion {
    pub w: Q32,
    pub x: Q32,
    pub y: Q32,
    pub z: Q32,
}

impl Default for Cuaternion {
    fn default() -> Self {
        Self::IDENTIDAD
    }
}

impl Cuaternion {
    pub const IDENTIDAD: Cuaternion = Cuaternion { w: Q32::UNO, x: Q32::CERO, y: Q32::CERO, z: Q32::CERO };

    /// Giro de `angulo` (radianes) alrededor de `eje` (no hace falta que sea
    /// unitario; uno nulo da la identidad).
    pub fn desde_eje_angulo(eje: Vector3, angulo: Q32) -> Cuaternion {
        let e = eje.normalizar();
        if e.x == Q32::CERO && e.y == Q32::CERO && e.z == Q32::CERO {
            return Self::IDENTIDAD;
        }
        let (s, c) = (angulo * Q32::MEDIO).sin_cos();
        Cuaternion { w: c, x: e.x * s, y: e.y * s, z: e.z * s }
    }

    /// ¿Gira algo? (distinto de la identidad).
    pub const fn rota(&self) -> bool {
        self.x.0 != 0 || self.y.0 != 0 || self.z.0 != 0
    }

    /// Producto de Hamilton: primero `o`, después `self`.
    pub fn por(&self, o: &Cuaternion) -> Cuaternion {
        Cuaternion {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }

    /// Lo vuelve unitario (los productos repetidos se desvían de a poco).
    pub fn normalizado(&self) -> Cuaternion {
        let m = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).raiz();
        if m <= Q32::CERO {
            return Self::IDENTIDAD;
        }
        Cuaternion { w: self.w / m, x: self.x / m, y: self.y / m, z: self.z / m }
    }

    /// Matriz de rotación 3×3 (`m[fila][columna]`): columna 0 = adónde va X…
    pub fn matriz(&self) -> [[Q32; 3]; 3] {
        let q = self.normalizado();
        let (w, x, y, z) = (q.w, q.x, q.y, q.z);
        let dos = |v: Q32| v + v;
        [
            [Q32::UNO - dos(y * y + z * z), dos(x * y - w * z), dos(x * z + w * y)],
            [dos(x * y + w * z), Q32::UNO - dos(x * x + z * z), dos(y * z - w * x)],
            [dos(x * z - w * y), dos(y * z + w * x), Q32::UNO - dos(x * x + y * y)],
        ]
    }

    /// Rota un vector.
    pub fn rotar(&self, v: Vector3) -> Vector3 {
        let m = self.matriz();
        Vector3::new(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn f(v: Q32) -> f64 {
        v.0 as f64 / UNO_RAW as f64
    }
    fn q(v: f64) -> Q32 {
        Q32((v * UNO_RAW as f64).round() as i64)
    }
    /// Unidades de 2⁻³² entre `v` y el valor real.
    fn ulps(v: Q32, real: f64) -> f64 {
        (f(v) - real).abs() * UNO_RAW as f64
    }

    #[test]
    fn constantes() {
        assert!(ulps(Q32::PI, core::f64::consts::PI) < 1.0);
        assert!(ulps(Q32::PI_2, core::f64::consts::FRAC_PI_2) < 1.0);
        assert!(ulps(Q32::PI_4, core::f64::consts::FRAC_PI_4) < 1.0);
        assert!(ulps(Q32::TAU, core::f64::consts::TAU) < 2.0);
    }

    #[test]
    fn aritmetica_redondea_y_satura() {
        let a = Q32::de_entero(3);
        let b = Q32::de_entero(2);
        assert_eq!(a * b, Q32::de_entero(6));
        assert_eq!(a / b, Q32::de_fraccion(3, 2));
        assert_eq!(Q32::UNO.dividir(Q32::CERO), None);
        assert_eq!(Q32::MAX + Q32::UNO, Q32::MAX);
        assert_eq!(Q32::de_entero(1 << 40), Q32::MAX);
        assert_eq!(Q32::de_entero(-2_000_000_000).redondear(), -2_000_000_000);
        assert_eq!(Q32::de_fraccion(-5, 2).redondear(), -3);
        assert_eq!(Q32::de_fraccion(-5, 2).piso(), -3);
        assert_eq!(Q32::de_fraccion(1, 3).mul_div(Q32::de_entero(3), Q32::UNO), Q32::UNO - Q32(1));
        assert_eq!(Q32::de_q16(3 << 16).a_q16(), 3 << 16);
    }

    #[test]
    fn sin_cos_rapido_da_lo_mismo_bit_a_bit() {
        // Referencia: las series con la división de 128 bits de antes.
        const fn sin_ref(x: Q32) -> Q32 {
            let x2 = x.mul(x);
            let mut acc = Q32::UNO;
            let mut n: i64 = 13;
            while n >= 3 {
                let t = x2.mul(acc);
                acc = Q32(Q32::UNO.0 - div_redondeo(t.0 as i128, ((n - 1) * n) as i128) as i64);
                n -= 2;
            }
            x.mul(acc)
        }
        const fn cos_ref(x: Q32) -> Q32 {
            let x2 = x.mul(x);
            let mut acc = Q32::UNO;
            let mut n: i64 = 14;
            while n >= 2 {
                let t = x2.mul(acc);
                acc = Q32(Q32::UNO.0 - div_redondeo(t.0 as i128, ((n - 1) * n) as i128) as i64);
                n -= 2;
            }
            acc
        }
        const fn reducir_ref(x: Q32) -> (Q32, u8) {
            let a = (x.0 as i128) << 32;
            let k = div_redondeo(a, PI_2_Q64);
            let r = a - k * PI_2_Q64;
            let r32 = (r + (1i128 << 31)) >> 32;
            (Q32(r32 as i64), (k.rem_euclid(4)) as u8)
        }
        // Además de los ángulos de todos los días, los extremos del rango.
        for v in [i64::MAX, i64::MIN + 1, i64::MAX / 3, -(i64::MAX / 7), 1, -1, 0] {
            assert_eq!(Q32(v).reducir(), reducir_ref(Q32(v)), "{v}");
        }
        let mut v: i64 = -40 * UNO_RAW;
        let mut i = 0u64;
        while v < 40 * UNO_RAW {
            let a = Q32(v);
            assert_eq!(a.reducir(), reducir_ref(a));
            let (r, k) = reducir_ref(a);
            let (s, c) = (sin_ref(r), cos_ref(r));
            let esperado = match k {
                0 => (s, c),
                1 => (c, Q32(-s.0)),
                2 => (Q32(-s.0), Q32(-c.0)),
                _ => (Q32(-c.0), s),
            };
            assert_eq!(a.sin_cos(), esperado, "ángulo {}", v as f64 / UNO_RAW as f64);
            assert_eq!((a.sin(), a.cos()), esperado);
            // Paso irregular para no caer siempre en los mismos bits.
            i = i.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            v += 1_000_003 + (i >> 40) as i64;
        }
    }

    #[test]
    fn cuaternion_gira_y_compone() {
        let z = Vector3::new(Q32::CERO, Q32::CERO, Q32::UNO);
        let q = Cuaternion::desde_eje_angulo(z, Q32::PI_2);
        let v = q.rotar(Vector3::new(Q32::UNO, Q32::CERO, Q32::CERO));
        let cerca = |a: Q32, b: Q32| (a - b).abs() < Q32::de_fraccion(1, 1_000_000_000);
        assert!(cerca(v.x, Q32::CERO) && cerca(v.y, Q32::UNO) && cerca(v.z, Q32::CERO), "X va a Y");
        // Cuatro cuartos de vuelta: la identidad (salvo el signo).
        let mut t = Cuaternion::IDENTIDAD;
        for _ in 0..4 {
            t = q.por(&t).normalizado();
        }
        assert!(cerca(t.w.abs(), Q32::UNO) && cerca(t.z, Q32::CERO));
        assert!(!Cuaternion::IDENTIDAD.rota() && q.rota());
        assert_eq!(Cuaternion::desde_eje_angulo(Vector3::new(Q32::CERO, Q32::CERO, Q32::CERO), Q32::UNO), Cuaternion::IDENTIDAD);
    }

    #[test]
    fn raiz_exacta() {
        assert_eq!(Q32::de_entero(144).raiz(), Q32::de_entero(12));
        assert!(ulps(Q32::de_entero(2).raiz(), 2f64.sqrt()) <= 1.0);
        let v = Vector3::new(Q32::de_entero(3), Q32::de_entero(4), Q32::de_entero(12));
        assert_eq!(v.longitud(), Q32::de_entero(13));
        // Valores enormes: sin desbordar.
        let g = Vector3::new(Q32::de_entero(2_000_000_000), Q32::CERO, Q32::CERO);
        assert_eq!(g.longitud(), Q32::de_entero(2_000_000_000));
    }

    #[test]
    fn trigonometria_precisa() {
        let mut peor: f64 = 0.0;
        let mut a = -50.0f64;
        while a <= 50.0 {
            let x = q(a);
            let real = f(x); // el ángulo exacto que representa Q32
            peor = peor.max(ulps(x.sin(), real.sin())).max(ulps(x.cos(), real.cos()));
            a += 0.0137;
        }
        // f64 tiene ~1e-16 de error relativo: a 50 rad aporta < 0,1 ulp.
        assert!(peor < 8.0, "peor error sin/cos: {peor} ulps");
        assert_eq!(Q32::CERO.sin(), Q32::CERO);
        assert_eq!(Q32::CERO.cos(), Q32::UNO);
    }

    #[test]
    fn atan2_en_todos_los_cuadrantes() {
        let mut peor: f64 = 0.0;
        for i in 0..720 {
            let ang = (i as f64) * core::f64::consts::TAU / 720.0 - core::f64::consts::PI + 0.001;
            for r in [0.001, 1.0, 37.5, 150_000.0] {
                let (y, x) = (q(r * ang.sin()), q(r * ang.cos()));
                let real = f(y).atan2(f(x));
                peor = peor.max(ulps(Q32::atan2(y, x), real));
            }
        }
        assert!(peor < 8.0, "peor error atan2: {peor} ulps");
        assert_eq!(Q32::atan2(Q32::CERO, Q32::CERO), Q32::CERO);
        assert_eq!(Q32::atan2(Q32::CERO, -Q32::UNO), Q32::PI);
        assert_eq!(Q32::atan2(Q32::UNO, Q32::CERO), Q32::PI_2);
    }

    #[test]
    fn decimal_exacto_ida_y_vuelta() {
        let mut b = [0u8; 32];
        for (txt, dec, esperado) in [
            ("12.3456", 4, "12.3456"),
            ("-0.0005", 4, "-0.0005"),
            ("+.5", 3, "0.500"),
            ("7", 0, "7"),
            ("2000000000.125", 3, "2000000000.125"),
            ("-1.99995", 4, "-2.0000"),
        ] {
            let v = Q32::leer(txt.as_bytes()).unwrap();
            assert_eq!(v.escribir(dec, &mut b), esperado, "{txt}");
        }
        assert_eq!(Q32::leer(b"0.1").unwrap(), Q32::de_fraccion(1, 10));
        assert_eq!(Q32::leer(b"12.5").unwrap().escribir_corto(4, &mut b), "12.5");
        assert_eq!(Q32::leer(b"3.000").unwrap().escribir_corto(4, &mut b), "3");
        assert_eq!(Q32::leer(b"-0.00001").unwrap().escribir_corto(3, &mut b), "0");
        for malo in ["", "-", ".", "1.2.3", "12a", "99999999999999"] {
            assert_eq!(Q32::leer(malo.as_bytes()), None, "{malo}");
        }
    }

    #[test]
    fn vectores() {
        let a = Vector3::X;
        let b = Vector3::Y;
        assert_eq!(a.cruz(&b), Vector3::Z);
        assert_eq!(a.punto(&b), Q32::CERO);
        let p = Punto3::de_enteros(1, 2, 3);
        let r = Punto3::de_enteros(4, 6, 3);
        assert_eq!(p.distancia(&r), Q32::de_entero(5));
        assert_eq!(p.lerp(&r, Q32::MEDIO), Punto3::new(Q32::de_fraccion(5, 2), Q32::de_entero(4), Q32::de_entero(3)));
        let n = Vector3::new(Q32::de_entero(3), Q32::de_entero(4), Q32::CERO).normalizar();
        assert_eq!(n.x, Q32::de_fraccion(3, 5));
    }

    #[test]
    fn caja() {
        let c = Caja3::VACIA.incluir(Punto3::de_enteros(1, -2, 3)).incluir(Punto3::de_enteros(-1, 5, 0));
        assert_eq!(c, Caja3::new(Punto3::de_enteros(-1, -2, 0), Punto3::de_enteros(1, 5, 3)));
        assert!(Caja3::VACIA.es_vacia());
        assert!(c.contiene(Punto3::de_enteros(0, 0, 1)));
        assert!(!c.contiene(Punto3::de_enteros(2, 0, 1)));
        assert_eq!(c.unir(Caja3::VACIA), c);
    }
}
