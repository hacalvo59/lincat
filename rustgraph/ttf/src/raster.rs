//! **Rasterizar:** el contorno de una letra a una máscara de cobertura (0–255).
//!
//! - Las coordenadas se escalan una vez a 1/256 de píxel (un solo redondeo).
//! - Las curvas (cuadráticas) se cortan en rectas con la fórmula de Bernstein en enteros: cada
//!   punto sale de los tres de control con un solo redondeo, sin acumular.
//! - Cada fila de píxeles se mide en 16 subfilas; en cada una, los cruces con el contorno y la
//!   regla de giro distinto de cero dan los tramos llenos, medidos en 1/256 de píxel.

use super::{Contornos, ErrorTtf, Ttf};

/// Rectas que puede tener una letra ya cortada.
pub const MAX_ARISTAS: usize = 2048;
/// El ancho máximo de una máscara (píxeles).
pub const MAX_LADO: usize = 256;
/// Cruces que puede tener una subfila.
const MAX_CRUCES: usize = 512;
/// Subfilas por fila de píxeles.
const SUBFILAS: i64 = 16;
/// Subunidades por píxel.
const SUB: i64 = 256;

/// Cómo quedó la máscara de una letra.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Mascara {
    pub ancho: u32,
    pub alto: u32,
    /// Dónde va su esquina, desde la pluma (x) y la línea base (y, hacia abajo), en píxeles.
    pub ox: i32,
    pub oy: i32,
    /// El avance de la pluma, en 1/256 de píxel.
    pub avance: i32,
}

/// Las rectas de la letra (en subunidades, y hacia abajo).
struct Aristas {
    a: [[i32; 4]; MAX_ARISTAS],
    n: usize,
    /// Guardar también las horizontales (para medir el área en las pruebas).
    horizontales: bool,
}

impl Aristas {
    fn recta(&mut self, x0: i64, y0: i64, x1: i64, y1: i64) -> Result<(), ErrorTtf> {
        if y0 == y1 && !self.horizontales {
            return Ok(()); // las horizontales no cruzan subfilas
        }
        if self.n == MAX_ARISTAS {
            return Err(ErrorTtf::SinLugar);
        }
        self.a[self.n] = [x0 as i32, y0 as i32, x1 as i32, y1 as i32];
        self.n += 1;
        Ok(())
    }

    /// Una curva cuadrática, en rectas: tantas como pida su curvatura (error < 1/16 px).
    fn curva(&mut self, p0: (i64, i64), p1: (i64, i64), p2: (i64, i64)) -> Result<(), ErrorTtf> {
        let dev = (p0.0 - 2 * p1.0 + p2.0).abs().max((p0.1 - 2 * p1.1 + p2.1).abs());
        let n = (1 + isqrt((dev / 128) as u64) as i64).min(64);
        let n2 = n * n;
        let punto = |k: i64| {
            let (a, b, c) = ((n - k) * (n - k), 2 * k * (n - k), k * k);
            let r = |u: i64, v: i64, w: i64| (a * u + b * v + c * w + n2 / 2).div_euclid(n2);
            (r(p0.0, p1.0, p2.0), r(p0.1, p1.1, p2.1))
        };
        let mut previo = p0;
        for k in 1..=n {
            let p = if k == n { p2 } else { punto(k) };
            self.recta(previo.0, previo.1, p.0, p.1)?;
            previo = p;
        }
        Ok(())
    }
}

fn isqrt(v: u64) -> u64 {
    if v < 2 {
        return v;
    }
    let mut x = v;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + v / x) / 2;
    }
    x
}

fn medio(a: (i64, i64), b: (i64, i64)) -> (i64, i64) {
    ((a.0 + b.0).div_euclid(2), (a.1 + b.1).div_euclid(2))
}

impl Ttf<'_> {
    /// Escala unidades de la fuente a subunidades (1/256 px) para `px` píxeles por eme.
    fn escalar(&self, v: i32, px: u32) -> i64 {
        let u = self.unidades as i64;
        (v as i64 * px as i64 * SUB * 2 + u).div_euclid(2 * u)
    }

    /// Rasteriza la letra `g` a `px` píxeles por eme en `salida` (ancho × alto, por filas).
    pub fn rasterizar(&self, g: u16, px: u32, salida: &mut [u8]) -> Result<Mascara, ErrorTtf> {
        let mut c = Contornos::nuevos();
        self.contornos(g, &mut c)?;
        let avance = self.escalar(self.avance(g) as i32, px) as i32;
        if c.n == 0 {
            return Ok(Mascara { avance, ..Mascara::default() });
        }
        // Los puntos en subunidades, con la y hacia abajo; y el recuadro.
        let mut x = [0i64; super::MAX_PUNTOS];
        let mut y = [0i64; super::MAX_PUNTOS];
        let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        for i in 0..c.n {
            x[i] = self.escalar(c.x[i], px);
            y[i] = -self.escalar(c.y[i], px);
            x0 = x0.min(x[i]);
            x1 = x1.max(x[i]);
            y0 = y0.min(y[i]);
            y1 = y1.max(y[i]);
        }
        let ox = x0.div_euclid(SUB);
        let oy = y0.div_euclid(SUB);
        let ancho = ((x1 + SUB - 1).div_euclid(SUB) - ox).max(1) as usize;
        let alto = ((y1 + SUB - 1).div_euclid(SUB) - oy).max(1) as usize;
        if ancho > MAX_LADO || ancho * alto > salida.len() {
            return Err(ErrorTtf::SinLugar);
        }
        for i in 0..c.n {
            x[i] -= ox * SUB;
            y[i] -= oy * SUB;
        }

        // Las rectas de cada contorno.
        let mut ar = Aristas { a: [[0; 4]; MAX_ARISTAS], n: 0, horizontales: false };
        let mut ini = 0usize;
        for k in 0..c.nc {
            let fin = c.fines[k] as usize;
            if fin < ini || fin >= c.n {
                return Err(ErrorTtf::LetraRota);
            }
            let n = fin - ini + 1;
            let p = |i: usize| (x[ini + i % n], y[ini + i % n]);
            let sobre = |i: usize| c.sobre[ini + i % n];
            match (0..n).find(|&i| sobre(i)) {
                Some(i0) => {
                    let mut actual = p(i0);
                    let mut control: Option<(i64, i64)> = None;
                    for j in 1..=n {
                        let q = p(i0 + j);
                        if sobre(i0 + j) {
                            match control.take() {
                                Some(cp) => ar.curva(actual, cp, q)?,
                                None => ar.recta(actual.0, actual.1, q.0, q.1)?,
                            }
                            actual = q;
                        } else {
                            if let Some(cp) = control {
                                let m = medio(cp, q);
                                ar.curva(actual, cp, m)?;
                                actual = m;
                            }
                            control = Some(q);
                        }
                    }
                }
                None => {
                    // Todos de control: los puntos de paso son los medios.
                    let inicio = medio(p(n - 1), p(0));
                    let mut actual = inicio;
                    for j in 0..n {
                        let cp = p(j);
                        let m = medio(cp, p(j + 1));
                        ar.curva(actual, cp, if j + 1 == n { inicio } else { m })?;
                        actual = m;
                    }
                }
            }
            ini = fin + 1;
        }

        // Fila por fila: 16 subfilas, cruces ordenados, giro distinto de cero.
        let mut cruces = [(0i64, 0i32); MAX_CRUCES];
        let tope = ancho as i64 * SUB;
        for fy in 0..alto {
            let mut acum = [0u32; MAX_LADO];
            for k in 0..SUBFILAS {
                let ys = fy as i64 * SUB + (2 * k + 1) * SUB / (2 * SUBFILAS);
                let mut nc = 0;
                for a in &ar.a[..ar.n] {
                    let (ax, ay, bx, by) = (a[0] as i64, a[1] as i64, a[2] as i64, a[3] as i64);
                    if ay == by {
                        continue;
                    }
                    // De arriba hacia abajo, con su sentido.
                    let (sx, sy, ex, ey, dir) = if ay < by { (ax, ay, bx, by, 1) } else { (bx, by, ax, ay, -1) };
                    if ys < sy || ys >= ey {
                        continue;
                    }
                    if nc == MAX_CRUCES {
                        return Err(ErrorTtf::SinLugar);
                    }
                    // La x del cruce, redondeada una vez.
                    let (num, den) = ((ys - sy) * (ex - sx), ey - sy);
                    let xc = sx + (2 * num + den).div_euclid(2 * den);
                    cruces[nc] = (xc, dir);
                    nc += 1;
                }
                // Ordenar por x (pocos cruces: inserción).
                for i in 1..nc {
                    let v = cruces[i];
                    let mut j = i;
                    while j > 0 && cruces[j - 1].0 > v.0 {
                        cruces[j] = cruces[j - 1];
                        j -= 1;
                    }
                    cruces[j] = v;
                }
                let mut giro = 0;
                for i in 0..nc {
                    giro += cruces[i].1;
                    if giro != 0 && i + 1 < nc {
                        let xa = cruces[i].0.clamp(0, tope);
                        let xb = cruces[i + 1].0.clamp(0, tope);
                        sumar_tramo(&mut acum[..ancho], xa, xb);
                    }
                }
            }
            for (px_, &v) in acum[..ancho].iter().enumerate() {
                salida[fy * ancho + px_] = ((v as u64 * 255 + (SUB * SUBFILAS / 2) as u64) / (SUB * SUBFILAS) as u64).min(255) as u8;
            }
        }
        Ok(Mascara { ancho: ancho as u32, alto: alto as u32, ox: ox as i32, oy: oy as i32, avance })
    }
}

/// Suma a cada píxel lo que el tramo [xa, xb) (en subunidades) le cubre.
fn sumar_tramo(acum: &mut [u32], xa: i64, xb: i64) {
    if xb <= xa {
        return;
    }
    let (pa, pb) = ((xa / SUB) as usize, (xb / SUB) as usize);
    if pa == pb {
        acum[pa] += (xb - xa) as u32;
        return;
    }
    acum[pa] += (SUB - xa % SUB) as u32;
    for v in &mut acum[pa + 1..pb] {
        *v += SUB as u32;
    }
    if pb < acum.len() {
        acum[pb] += (xb % SUB) as u32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::OPEN_SANS;
    extern crate std;

    /// El área exacta del contorno cortado (fórmula del cordón), en subunidades², para comparar.
    fn area_exacta(f: &Ttf, g: u16, px: u32) -> i64 {
        // Se rearman las rectas igual que al rasterizar (sin la traslación, que no cambia el área).
        let mut c = Contornos::nuevos();
        f.contornos(g, &mut c).unwrap();
        // Con las horizontales: la fórmula del cordón necesita todas las rectas.
        let mut ar = Aristas { a: [[0; 4]; MAX_ARISTAS], n: 0, horizontales: true };
        let mut ini = 0;
        for k in 0..c.nc {
            let fin = c.fines[k] as usize;
            let n = fin - ini + 1;
            let p = |i: usize| (f.escalar(c.x[ini + i % n], px), -f.escalar(c.y[ini + i % n], px));
            let sobre = |i: usize| c.sobre[ini + i % n];
            let i0 = (0..n).find(|&i| sobre(i)).unwrap();
            let mut actual = p(i0);
            let mut control = None;
            for j in 1..=n {
                let q = p(i0 + j);
                if sobre(i0 + j) {
                    match control.take() {
                        Some(cp) => ar.curva(actual, cp, q).unwrap(),
                        None => ar.recta(actual.0, actual.1, q.0, q.1).unwrap(),
                    }
                    actual = q;
                } else {
                    if let Some(cp) = control {
                        let m = medio(cp, q);
                        ar.curva(actual, cp, m).unwrap();
                        actual = m;
                    }
                    control = Some(q);
                }
            }
            ini = fin + 1;
        }
        let doble: i64 = ar.a[..ar.n].iter().map(|a| a[0] as i64 * a[3] as i64 - a[2] as i64 * a[1] as i64).sum();
        doble.abs() / 2
    }

    #[test]
    fn la_cobertura_mide_el_area() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let mut m = std::vec![0u8; 256 * 256];
        for (ch, px) in [('o', 40), ('A', 64), ('g', 32), ('&', 100), ('ñ', 48)] {
            let g = f.letra(ch);
            let r = f.rasterizar(g, px, &mut m).unwrap();
            let cubierto: i64 = m[..(r.ancho * r.alto) as usize].iter().map(|&v| v as i64).sum();
            // Lo cubierto, en subunidades² (255 = un píxel entero = 256²).
            let medido = cubierto * SUB * SUB / 255;
            let exacto = area_exacta(&f, g, px);
            // Menos de 1 % de diferencia (por la máscara de 8 bits y las 16 subfilas).
            assert!((medido - exacto).abs() * 100 < exacto, "{ch:?} a {px} px: medido {medido}, exacto {exacto}");
        }
    }

    #[test]
    fn la_o_tiene_su_hueco() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let mut m = std::vec![0u8; 256 * 256];
        let r = f.rasterizar(f.letra('o'), 64, &mut m).unwrap();
        let (w, h) = (r.ancho as usize, r.alto as usize);
        // El centro, vacío; el borde izquierdo a media altura, lleno.
        assert_eq!(m[(h / 2) * w + w / 2], 0);
        assert_eq!(m[(h / 2) * w + 2], 255);
        // La «o» queda sobre la línea base, a la altura de las minúsculas.
        assert!(r.oy < 0 && r.oy + r.alto as i32 >= 0 && r.oy + (r.alto as i32) < 3);
        assert!(r.avance > 0);
    }

    #[test]
    fn sin_lugar_lo_dice() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let mut chica = [0u8; 16];
        assert_eq!(f.rasterizar(f.letra('W'), 64, &mut chica), Err(ErrorTtf::SinLugar));
        let mut m = std::vec![0u8; 1024 * 1024];
        assert_eq!(f.rasterizar(f.letra('W'), 400, &mut m), Err(ErrorTtf::SinLugar));
        // El espacio: sin máscara, con avance.
        let r = f.rasterizar(f.letra(' '), 20, &mut chica).unwrap();
        assert_eq!((r.ancho, r.alto), (0, 0));
        assert!(r.avance > 0);
    }

    #[test]
    fn curvas_en_enteros_terminan_justo() {
        let mut ar = Aristas { a: [[0; 4]; MAX_ARISTAS], n: 0, horizontales: true };
        ar.curva((0, 0), (5000, 10000), (10000, 0)).unwrap();
        assert!(ar.n > 4);
        // Encadenadas y terminando exacto en el último punto.
        for i in 1..ar.n {
            assert_eq!((ar.a[i][0], ar.a[i][1]), (ar.a[i - 1][2], ar.a[i - 1][3]));
        }
        assert_eq!((ar.a[ar.n - 1][2], ar.a[ar.n - 1][3]), (10000, 0));
    }
}
