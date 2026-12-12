//! motor: geometría entera pura. Sin I/O, sin floats, sin desbordes
//! silenciosos (todo se calcula en i64/u64 y se satura al volver a i32/u32).
#![no_std]

// La geometría vieja en Q16.16 (`fixed`, `geometria3d`) pasó a `temporal/motor`
// (2026-11-30): la forma la arman las capas de `funcion-mat`.
// ── Punto fijo Q32.32 para CAM/CAD (rango ±2·10⁹, resolución 2⁻³²) ──
pub mod q32;
// ── Punto fijo Q64.64 (LA-NORMA §1, 2026-12-06: el número de todo el ecosistema) ──
pub mod q64;

#[inline]
const fn sat_i32(v: i64) -> i32 {
    if v > i32::MAX as i64 {
        i32::MAX
    } else if v < i32::MIN as i64 {
        i32::MIN
    } else {
        v as i32
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Point2D {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Vector2D {
    pub dx: i32,
    pub dy: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Vector2D {
    pub const fn new(dx: i32, dy: i32) -> Self {
        Self { dx, dy }
    }
}

impl Point2D {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Distancia Manhattan, sin desbordar.
    pub const fn manhattan(&self, o: &Point2D) -> u64 {
        (self.x as i64 - o.x as i64).unsigned_abs() + (self.y as i64 - o.y as i64).unsigned_abs()
    }

    /// Distancia euclídea al cuadrado (u128: no desborda nunca).
    pub const fn dist_sq(&self, o: &Point2D) -> u128 {
        let dx = (self.x as i64 - o.x as i64).unsigned_abs() as u128;
        let dy = (self.y as i64 - o.y as i64).unsigned_abs() as u128;
        dx * dx + dy * dy
    }

    pub const fn offset(&self, v: Vector2D) -> Point2D {
        Point2D::new(
            sat_i32(self.x as i64 + v.dx as i64),
            sat_i32(self.y as i64 + v.dy as i64),
        )
    }
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    pub const fn area(&self) -> u64 {
        self.w as u64 * self.h as u64
    }

    /// Borde derecho (exclusivo), en i64 para no desbordar.
    pub const fn right(&self) -> i64 {
        self.x as i64 + self.w as i64
    }

    pub const fn bottom(&self) -> i64 {
        self.y as i64 + self.h as i64
    }

    pub const fn centro(&self) -> Point2D {
        Point2D::new(
            sat_i32(self.x as i64 + (self.w / 2) as i64),
            sat_i32(self.y as i64 + (self.h / 2) as i64),
        )
    }

    pub const fn contains(&self, p: Point2D) -> bool {
        (p.x as i64) >= self.x as i64
            && (p.x as i64) < self.right()
            && (p.y as i64) >= self.y as i64
            && (p.y as i64) < self.bottom()
    }

    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x0 = self.x.max(o.x) as i64;
        let y0 = self.y.max(o.y) as i64;
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(Rect::new(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32))
        }
    }

    /// Caja mínima que contiene a ambos. Un rect vacío no aporta nada.
    pub const fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let x0 = if self.x < o.x { self.x } else { o.x };
        let y0 = if self.y < o.y { self.y } else { o.y };
        let x1 = if self.right() > o.right() { self.right() } else { o.right() };
        let y1 = if self.bottom() > o.bottom() { self.bottom() } else { o.bottom() };
        let w = x1 - x0 as i64;
        let h = y1 - y0 as i64;
        Rect::new(
            x0,
            y0,
            if w > u32::MAX as i64 { u32::MAX } else { w as u32 },
            if h > u32::MAX as i64 { u32::MAX } else { h as u32 },
        )
    }

    /// Agranda `n` píxeles por cada lado (saturando).
    pub const fn outset(&self, n: u32) -> Rect {
        let w = self.w as u64 + n as u64 * 2;
        let h = self.h as u64 + n as u64 * 2;
        Rect::new(
            sat_i32(self.x as i64 - n as i64),
            sat_i32(self.y as i64 - n as i64),
            if w > u32::MAX as u64 { u32::MAX } else { w as u32 },
            if h > u32::MAX as u64 { u32::MAX } else { h as u32 },
        )
    }

    pub const fn translate(&self, v: Vector2D) -> Rect {
        Rect::new(
            sat_i32(self.x as i64 + v.dx as i64),
            sat_i32(self.y as i64 + v.dy as i64),
            self.w,
            self.h,
        )
    }

    /// Encoge `n` píxeles por cada lado (nunca por debajo de tamaño 0).
    pub const fn inset(&self, n: u32) -> Rect {
        let n2 = n as u64 * 2;
        let w = if (self.w as u64) > n2 { self.w - (n * 2) } else { 0 };
        let h = if (self.h as u64) > n2 { self.h - (n * 2) } else { 0 };
        Rect::new(sat_i32(self.x as i64 + n as i64), sat_i32(self.y as i64 + n as i64), w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_desbordes() {
        let a = Point2D::new(i32::MIN, i32::MIN);
        let b = Point2D::new(i32::MAX, i32::MAX);
        assert_eq!(a.manhattan(&b), 2 * (u32::MAX as u64));
        assert!(a.dist_sq(&b) > 0);
        assert_eq!(Rect::new(0, 0, u32::MAX, u32::MAX).area(), (u32::MAX as u64).pow(2));
        assert_eq!(Rect::new(i32::MAX, 0, 10, 10).centro().x, i32::MAX);
    }

    #[test]
    fn interseccion() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.intersect(&Rect::new(5, 5, 10, 10)), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(a.intersect(&Rect::new(10, 0, 5, 5)), None);
        assert_eq!(a.intersect(&Rect::new(-5, -5, 10, 10)), Some(Rect::new(0, 0, 5, 5)));
    }

    #[test]
    fn contiene_e_inset() {
        let r = Rect::new(-5, -5, 10, 10);
        assert!(r.contains(Point2D::new(-5, -5)));
        assert!(!r.contains(Point2D::new(5, 0)));
        assert_eq!(r.inset(2), Rect::new(-3, -3, 6, 6));
        assert!(r.inset(9).is_empty());
    }

    #[test]
    fn union_y_outset() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.union(&Rect::new(20, 5, 5, 20)), Rect::new(0, 0, 25, 25));
        assert_eq!(a.union(&Rect::new(50, 50, 0, 0)), a);
        assert_eq!(Rect::default().union(&a), a);
        assert_eq!(a.outset(3), Rect::new(-3, -3, 16, 16));
    }
}
