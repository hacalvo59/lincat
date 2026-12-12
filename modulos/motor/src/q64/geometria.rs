//! **Puntos, vectores, caja y cuaternión en Q64.64**: los mismos nombres y la misma forma que los
//! de [`crate::q32`]. Los productos punto y cruz se acumulan exactos en 256 bits ([`Ancho`]) y se
//! redondean una vez; la longitud es la raíz de esa suma exacta.

use super::ancho::Ancho;
use super::Q64;
use core::ops::{Add, Neg, Sub};

/// Vector 3D en Q64.64.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Vector3 {
    pub x: Q64,
    pub y: Q64,
    pub z: Q64,
}

/// Punto 3D en Q64.64.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Punto3 {
    pub x: Q64,
    pub y: Q64,
    pub z: Q64,
}

/// Punto (o vector) 2D en Q64.64.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Punto2 {
    pub x: Q64,
    pub y: Q64,
}

/// Σ aᵢ·bᵢ exacto (Q128).
const fn suma_productos(a: &[Q64], b: &[Q64]) -> Ancho {
    let mut s = Ancho::CERO;
    let mut i = 0;
    while i < a.len() {
        s = s.sumar(Ancho::mul(a[i].0, b[i].0));
        i += 1;
    }
    s
}

/// a·b − c·d exacto y un redondeo.
const fn dif_productos(a: Q64, b: Q64, c: Q64, d: Q64) -> Q64 {
    Q64(Ancho::mul(a.0, b.0).restar(Ancho::mul(c.0, d.0)).a_i128(64))
}

impl Vector3 {
    pub const CERO: Vector3 = Vector3::new(Q64::CERO, Q64::CERO, Q64::CERO);
    pub const X: Vector3 = Vector3::new(Q64::UNO, Q64::CERO, Q64::CERO);
    pub const Y: Vector3 = Vector3::new(Q64::CERO, Q64::UNO, Q64::CERO);
    pub const Z: Vector3 = Vector3::new(Q64::CERO, Q64::CERO, Q64::UNO);

    pub const fn new(x: Q64, y: Q64, z: Q64) -> Self {
        Self { x, y, z }
    }

    pub const fn eje(i: usize) -> Self {
        match i {
            0 => Self::X,
            1 => Self::Y,
            _ => Self::Z,
        }
    }

    /// Producto punto exacto (Q128).
    pub const fn punto_ancho(&self, o: &Vector3) -> Ancho {
        suma_productos(&[self.x, self.y, self.z], &[o.x, o.y, o.z])
    }

    pub const fn punto(&self, o: &Vector3) -> Q64 {
        Q64(self.punto_ancho(o).a_i128(64))
    }

    /// Producto cruz: cada componente, una diferencia exacta de productos y un redondeo.
    pub const fn cruz(&self, o: &Vector3) -> Vector3 {
        Vector3::new(dif_productos(self.y, o.z, self.z, o.y), dif_productos(self.z, o.x, self.x, o.z), dif_productos(self.x, o.y, self.y, o.x))
    }

    /// Longitud exacta (la raíz de la suma exacta de los cuadrados).
    pub const fn longitud(&self) -> Q64 {
        Q64::raiz_ancho(self.punto_ancho(self))
    }

    pub fn normalizar(&self) -> Vector3 {
        let l = self.longitud();
        if l.0 == 0 {
            return Vector3::CERO;
        }
        Vector3::new(self.x / l, self.y / l, self.z / l)
    }

    pub fn escalar(&self, s: Q64) -> Vector3 {
        Vector3::new(self.x * s, self.y * s, self.z * s)
    }

    pub const fn comp(&self, i: usize) -> Q64 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
}

impl Punto3 {
    pub const ORIGEN: Punto3 = Punto3::new(Q64::CERO, Q64::CERO, Q64::CERO);

    /// Desde un punto Q32 (exacto): para el borde con lo que todavía es Q32 (la migración).
    pub const fn de_q32(p: crate::q32::Punto3) -> Punto3 {
        Punto3 { x: Q64::de_q32(p.x), y: Q64::de_q32(p.y), z: Q64::de_q32(p.z) }
    }

    /// A un punto Q32 (un redondeo por coordenada).
    pub const fn a_q32(self) -> crate::q32::Punto3 {
        crate::q32::Punto3 { x: self.x.a_q32(), y: self.y.a_q32(), z: self.z.a_q32() }
    }

    pub const fn new(x: Q64, y: Q64, z: Q64) -> Self {
        Self { x, y, z }
    }

    pub const fn de_enteros(x: i64, y: i64, z: i64) -> Self {
        Self::new(Q64::de_entero(x), Q64::de_entero(y), Q64::de_entero(z))
    }

    pub fn distancia(&self, o: &Punto3) -> Q64 {
        (*o - *self).longitud()
    }

    pub const fn comp(&self, i: usize) -> Q64 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    pub const fn con(mut self, i: usize, v: Q64) -> Punto3 {
        match i {
            0 => self.x = v,
            1 => self.y = v,
            _ => self.z = v,
        }
        self
    }

    pub fn lerp(&self, o: &Punto3, t: Q64) -> Punto3 {
        Punto3::new(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t, self.z + (o.z - self.z) * t)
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
    fn add(self, o: Vector3) -> Punto3 {
        Punto3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub<Vector3> for Punto3 {
    type Output = Punto3;
    fn sub(self, o: Vector3) -> Punto3 {
        Punto3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Sub for Punto3 {
    type Output = Vector3;
    fn sub(self, o: Punto3) -> Vector3 {
        Vector3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Punto2 {
    pub const ORIGEN: Punto2 = Punto2 { x: Q64::CERO, y: Q64::CERO };

    /// Desde un punto Q32 (exacto): para el borde con lo que todavía es Q32 (la migración).
    pub const fn de_q32(p: crate::q32::Punto2) -> Punto2 {
        Punto2 { x: Q64::de_q32(p.x), y: Q64::de_q32(p.y) }
    }

    /// A un punto Q32 (un redondeo por coordenada).
    pub const fn a_q32(self) -> crate::q32::Punto2 {
        crate::q32::Punto2 { x: self.x.a_q32(), y: self.y.a_q32() }
    }

    pub const fn new(x: Q64, y: Q64) -> Self {
        Self { x, y }
    }

    pub const fn de_enteros(x: i64, y: i64) -> Self {
        Self::new(Q64::de_entero(x), Q64::de_entero(y))
    }

    /// Producto vectorial z (a × b), exacto (Q128).
    pub const fn cruz_ancho(&self, o: &Punto2) -> Ancho {
        Ancho::mul(self.x.0, o.y.0).restar(Ancho::mul(self.y.0, o.x.0))
    }

    pub const fn cruz(&self, o: &Punto2) -> Q64 {
        Q64(self.cruz_ancho(o).a_i128(64))
    }

    /// Producto punto exacto (Q128).
    pub const fn punto_ancho(&self, o: &Punto2) -> Ancho {
        suma_productos(&[self.x, self.y], &[o.x, o.y])
    }

    pub const fn punto(&self, o: &Punto2) -> Q64 {
        Q64(self.punto_ancho(o).a_i128(64))
    }

    /// Longitud exacta (la raíz de la suma exacta).
    pub const fn longitud(&self) -> Q64 {
        Q64::raiz_ancho(self.punto_ancho(self))
    }

    pub fn distancia(&self, o: &Punto2) -> Q64 {
        (*o - *self).longitud()
    }

    pub fn escalar(&self, s: Q64) -> Punto2 {
        Punto2::new(self.x * s, self.y * s)
    }

    /// Unitario (cero si es cero).
    pub fn normalizar(&self) -> Punto2 {
        let l = self.longitud();
        if l.0 == 0 {
            return Punto2::ORIGEN;
        }
        Punto2::new(self.x / l, self.y / l)
    }

    /// Girado 90° antihorario (normal izquierda).
    pub fn izquierda(&self) -> Punto2 {
        Punto2::new(-self.y, self.x)
    }

    /// Ángulo en (−π, π].
    pub fn angulo(&self) -> Q64 {
        Q64::atan2(self.y, self.x)
    }

    /// Punto a distancia `r` en el ángulo `ang`.
    pub fn polar(&self, r: Q64, ang: Q64) -> Punto2 {
        let (s, c) = ang.sin_cos();
        Punto2::new(self.x + r * c, self.y + r * s)
    }

    pub fn cerca(&self, o: &Punto2, tol: Q64) -> bool {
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

/// Caja alineada a los ejes (envolvente), en Q64.64.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Caja3 {
    pub min: Punto3,
    pub max: Punto3,
}

impl Caja3 {
    pub const VACIA: Caja3 = Caja3 { min: Punto3::new(Q64::MAX, Q64::MAX, Q64::MAX), max: Punto3::new(Q64::MIN, Q64::MIN, Q64::MIN) };

    pub const fn new(min: Punto3, max: Punto3) -> Self {
        Self { min, max }
    }

    pub const fn es_vacia(&self) -> bool {
        self.min.x.0 > self.max.x.0 || self.min.y.0 > self.max.y.0 || self.min.z.0 > self.max.z.0
    }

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
        p.x.0 >= self.min.x.0 && p.x.0 <= self.max.x.0 && p.y.0 >= self.min.y.0 && p.y.0 <= self.max.y.0 && p.z.0 >= self.min.z.0 && p.z.0 <= self.max.z.0
    }
}

/// Rotación 3D en Q64.64 (cuaternión unitario w + xi + yj + zk).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cuaternion {
    pub w: Q64,
    pub x: Q64,
    pub y: Q64,
    pub z: Q64,
}

impl Default for Cuaternion {
    fn default() -> Self {
        Self::IDENTIDAD
    }
}

impl Cuaternion {
    pub const IDENTIDAD: Cuaternion = Cuaternion { w: Q64::UNO, x: Q64::CERO, y: Q64::CERO, z: Q64::CERO };

    /// Giro de `angulo` (radianes) alrededor de `eje` (uno nulo da la identidad).
    pub fn desde_eje_angulo(eje: Vector3, angulo: Q64) -> Cuaternion {
        let e = eje.normalizar();
        if e == Vector3::CERO {
            return Self::IDENTIDAD;
        }
        let (s, c) = (angulo * Q64::MEDIO).sin_cos();
        Cuaternion { w: c, x: e.x * s, y: e.y * s, z: e.z * s }
    }

    pub const fn rota(&self) -> bool {
        self.x.0 != 0 || self.y.0 != 0 || self.z.0 != 0
    }

    /// Producto de Hamilton (primero `o`, después `self`): cada componente, una suma exacta de
    /// cuatro productos y un redondeo.
    pub fn por(&self, o: &Cuaternion) -> Cuaternion {
        let s = |t: [(Q64, Q64, bool); 4]| {
            let mut a = Ancho::CERO;
            for (p, q, menos) in t {
                let m = Ancho::mul(p.0, q.0);
                a = if menos { a.restar(m) } else { a.sumar(m) };
            }
            Q64(a.a_i128(64))
        };
        let (a, b) = (self, o);
        Cuaternion {
            w: s([(a.w, b.w, false), (a.x, b.x, true), (a.y, b.y, true), (a.z, b.z, true)]),
            x: s([(a.w, b.x, false), (a.x, b.w, false), (a.y, b.z, false), (a.z, b.y, true)]),
            y: s([(a.w, b.y, false), (a.x, b.z, true), (a.y, b.w, false), (a.z, b.x, false)]),
            z: s([(a.w, b.z, false), (a.x, b.y, false), (a.y, b.x, true), (a.z, b.w, false)]),
        }
    }

    /// Lo vuelve unitario.
    pub fn normalizado(&self) -> Cuaternion {
        let m = Q64::raiz_ancho(suma_productos(&[self.w, self.x, self.y, self.z], &[self.w, self.x, self.y, self.z]));
        if m.0 <= 0 {
            return Self::IDENTIDAD;
        }
        Cuaternion { w: self.w / m, x: self.x / m, y: self.y / m, z: self.z / m }
    }

    /// Matriz de rotación 3×3 (`m[fila][columna]`).
    pub fn matriz(&self) -> [[Q64; 3]; 3] {
        let q = self.normalizado();
        let (w, x, y, z) = (q.w, q.x, q.y, q.z);
        let dos = |v: Q64| v + v;
        [
            [Q64::UNO - dos(y * y + z * z), dos(x * y - w * z), dos(x * z + w * y)],
            [dos(x * y + w * z), Q64::UNO - dos(x * x + z * z), dos(y * z - w * x)],
            [dos(x * z - w * y), dos(y * z + w * x), Q64::UNO - dos(x * x + y * y)],
        ]
    }

    /// Rota un vector.
    pub fn rotar(&self, v: Vector3) -> Vector3 {
        let m = self.matriz();
        let fila = |f: [Q64; 3]| Q64(suma_productos(&f, &[v.x, v.y, v.z]).a_i128(64));
        Vector3::new(fila(m[0]), fila(m[1]), fila(m[2]))
    }
}
