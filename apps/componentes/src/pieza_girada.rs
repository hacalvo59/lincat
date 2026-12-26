//! La pieza del torno girada, en 3D: la que quedó en la simulación (sus anillos, del frente al
//! plato), dada vuelta alrededor del eje Z en gajos y sombreada con una luz fija.
//!
//! Sin memoria de profundidad: con la cámara ortográfica, un anillo que está más lejos que otro
//! (por el eje, mirado desde la cámara) nunca lo tapa. Se dibujan del más lejano al más cercano
//! y, en cada uno, primero el agujero (la pared de atrás), después la cara que mira a la cámara
//! y al final el costado de afuera; de cada superficie solo lo que mira a la cámara.

use crate::vista::Camara;
use codigo_g::torno::Anillo;
use motor::q64::{Q64, Vector3};
use motor::Rect;
use rustgraph_render::{Rgb, Surface};

/// Los gajos de la vuelta.
pub const GAJOS: usize = 48;

/// Lo que lleva cada gajo: el coseno y el seno del borde y del medio.
struct Vuelta {
    borde: [(Q64, Q64); GAJOS + 1],
    medio: [(Q64, Q64); GAJOS],
}

impl Vuelta {
    fn nueva() -> Self {
        let angulo = |k: i64, de: i64| Q64::TAU.mul_div(Q64::de_entero(k), Q64::de_entero(de));
        let mut v = Vuelta { borde: [(Q64::UNO, Q64::CERO); GAJOS + 1], medio: [(Q64::UNO, Q64::CERO); GAJOS] };
        for k in 0..=GAJOS {
            let (s, c) = angulo(k as i64, GAJOS as i64).sin_cos();
            v.borde[k] = (c, s);
        }
        v.borde[GAJOS] = v.borde[0];
        for k in 0..GAJOS {
            let (s, c) = angulo(2 * k as i64 + 1, 2 * GAJOS as i64).sin_cos();
            v.medio[k] = (c, s);
        }
        v
    }
}

/// La proyección ya armada: un punto (ρ cos θ, ρ sen θ, z) va a la pantalla con dos productos
/// por coordenada.
struct Proyeccion {
    /// Por gajo (borde k): lo que suma ρ en x y en y de la pantalla.
    ax: [Q64; GAJOS + 1],
    ay: [Q64; GAJOS + 1],
    /// Lo que suma z, y dónde cae el cero.
    zx: Q64,
    zy: Q64,
    x0: Q64,
    y0: Q64,
}

impl Proyeccion {
    fn nueva(c: &Camara, area: Rect, v: &Vuelta) -> Self {
        let (r, u, _) = c.ejes();
        let e = c.escala;
        let centro = area.centro();
        let o = c.objetivo;
        let mut p = Proyeccion {
            ax: [Q64::CERO; GAJOS + 1],
            ay: [Q64::CERO; GAJOS + 1],
            zx: r.z * e,
            zy: -(u.z * e),
            x0: Q64::de_entero(centro.x as i64) - (o.x * r.x + o.y * r.y + o.z * r.z) * e,
            y0: Q64::de_entero(centro.y as i64) + (o.x * u.x + o.y * u.y + o.z * u.z) * e,
        };
        for (k, &(cs, sn)) in v.borde.iter().enumerate() {
            p.ax[k] = (cs * r.x + sn * r.y) * e;
            p.ay[k] = -((cs * u.x + sn * u.y) * e);
        }
        p
    }

    /// El punto de radio `rho` en el borde `k`, a la altura `z`, en la pantalla.
    fn punto(&self, rho: Q64, k: usize, z: Q64) -> (i64, i64) {
        ((self.x0 + rho * self.ax[k] + z * self.zx).redondear(), (self.y0 + rho * self.ay[k] + z * self.zy).redondear())
    }
}

/// El color con la luz: la base por `luz` (de 0 a 1).
fn con_luz(base: Rgb, luz: Q64) -> Rgb {
    let f = |c: u8| (Q64::de_entero(c as i64) * luz).redondear().clamp(0, 255) as u8;
    Rgb::new(f(base.r), f(base.g), f(base.b))
}

/// Un triángulo lleno, recortado a `recorte` (renglón por renglón).
fn triangulo(s: &Surface, recorte: Rect, mut p: [(i64, i64); 3], color: Rgb) {
    p.sort_unstable_by_key(|q| q.1);
    let [a, b, c] = p;
    let (arriba, abajo) = (recorte.y as i64, recorte.bottom() as i64 - 1);
    let (izq, der) = (recorte.x as i64, recorte.right() as i64 - 1);
    if c.1 < arriba || a.1 > abajo || p.iter().all(|q| q.0 < izq) || p.iter().all(|q| q.0 > der) {
        return;
    }
    // La x de un lado a la altura y.
    let en = |p: (i64, i64), q: (i64, i64), y: i64| if q.1 == p.1 { p.0.min(q.0) } else { p.0 + (y - p.1) * (q.0 - p.0) / (q.1 - p.1) };
    let en_otro = |p: (i64, i64), q: (i64, i64), y: i64| if q.1 == p.1 { p.0.max(q.0) } else { p.0 + (y - p.1) * (q.0 - p.0) / (q.1 - p.1) };
    for y in a.1.max(arriba)..=c.1.min(abajo) {
        let x1 = en(a, c, y);
        let x2 = if y < b.1 { en_otro(a, b, y) } else { en_otro(b, c, y) };
        let (x1, x2) = (x1.min(x2).max(izq), x1.max(x2).min(der));
        if x1 <= x2 {
            s.fill_rect(Rect::new(x1 as i32, y as i32, (x2 - x1 + 1) as u32, 1), color);
        }
    }
}

/// Un cuadrilátero (dos triángulos).
fn cuadro(s: &Surface, recorte: Rect, p: [(i64, i64); 4], color: Rgb) {
    triangulo(s, recorte, [p[0], p[1], p[2]], color);
    triangulo(s, recorte, [p[0], p[2], p[3]], color);
}

/// Dibuja la pieza de `anillos` (del frente al plato, como los da la simulación) con la cámara
/// `c` en `area`, del color `base` con la luz.
pub fn dibujar(s: &Surface, area: Rect, c: &Camara, anillos: &[Anillo], base: Rgb) {
    if anillos.is_empty() {
        return;
    }
    let vuelta = Vuelta::nueva();
    let pr = Proyeccion::nueva(c, area, &vuelta);
    let (_, u, w) = c.ejes();
    // La luz: desde la cámara y un poco de arriba.
    let luz = (w.escalar(Q64::de_fraccion(8, 10)) + u.escalar(Q64::de_fraccion(6, 10))).normalizar();
    let sombra = |n: Vector3| {
        let l = n.normalizar().punto(&luz).max(Q64::CERO);
        con_luz(base, Q64::de_fraccion(28, 100) + l.mul(Q64::de_fraccion(72, 100)))
    };
    // Del más lejano al más cercano: si la cámara mira hacia −Z (w.z > 0), el plato queda lejos.
    let desde_el_plato = w.z > Q64::CERO;
    let n = anillos.len();
    for i in 0..n {
        let a = &anillos[if desde_el_plato { n - 1 - i } else { i }];
        let largo = a.z0 - a.z1;
        if largo <= Q64::CERO {
            continue;
        }
        // Las pendientes de los dos radios (por mm de z, yendo hacia el frente).
        let pend_afuera = (a.afuera[0] - a.afuera[1]) / largo;
        let pend_hueco = (a.hueco[0] - a.hueco[1]) / largo;
        // El agujero: su pared mira al eje.
        if a.hueco[0] > Q64::CERO || a.hueco[1] > Q64::CERO {
            for k in 0..GAJOS {
                let (cs, sn) = vuelta.medio[k];
                let n = Vector3::new(-cs, -sn, pend_hueco);
                if n.punto(&w) > Q64::CERO {
                    let p = [pr.punto(a.hueco[0], k, a.z0), pr.punto(a.hueco[0], k + 1, a.z0), pr.punto(a.hueco[1], k + 1, a.z1), pr.punto(a.hueco[1], k, a.z1)];
                    cuadro(s, area, p, sombra(n));
                }
            }
        }
        // La cara que mira a la cámara: la del frente o la del plato.
        if w.z != Q64::CERO {
            let (z, h, r, n) = if desde_el_plato { (a.z0, a.hueco[0], a.afuera[0], Vector3::Z) } else { (a.z1, a.hueco[1], a.afuera[1], -Vector3::Z) };
            let color = sombra(n);
            for k in 0..GAJOS {
                cuadro(s, area, [pr.punto(h, k, z), pr.punto(r, k, z), pr.punto(r, k + 1, z), pr.punto(h, k + 1, z)], color);
            }
        }
        // El costado de afuera.
        for k in 0..GAJOS {
            let (cs, sn) = vuelta.medio[k];
            let n = Vector3::new(cs, sn, -pend_afuera);
            if n.punto(&w) > Q64::CERO {
                let p = [pr.punto(a.afuera[0], k, a.z0), pr.punto(a.afuera[0], k + 1, a.z0), pr.punto(a.afuera[1], k + 1, a.z1), pr.punto(a.afuera[1], k, a.z1)];
                cuadro(s, area, p, sombra(n));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    /// Un buje: Ø40 por 30 de largo con un agujero de Ø20, visto de costado y en isométrica.
    #[test]
    fn el_buje_de_costado_y_en_isometrica() {
        let (w, h) = (200u32, 160u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(0, 0, w, h);
        let buje = [Anillo { z0: Q64::CERO, z1: q(-30), afuera: [q(20), q(20)], hueco: [q(10), q(10)] }];
        let mut c = Camara { objetivo: motor::q64::Punto3::new(Q64::CERO, Q64::CERO, q(-15)), escala: q(2), ..Camara::default() };
        c.torno();
        dibujar(&s, area, &c, &buje, Rgb::new(200, 200, 200));
        // De costado (mirando desde +Y, el eje acostado): se ve el rectángulo de 60 × 80 px
        // entero, Ø40 × 30 a 2 px por mm; afuera, nada.
        let en = |px: &[u32], x: i64, y: i64| px[(y as u32 * w + x as u32) as usize];
        assert_ne!(en(&px, 100, 80), 0, "el medio de la pieza");
        assert_ne!(en(&px, 100, 80 - 38), 0, "cerca de arriba");
        assert_eq!(en(&px, 100, 80 - 42), 0, "arriba de la pieza, nada");
        assert_eq!(en(&px, 100 + 32, 80), 0, "delante de la cara, nada");
        // Lo de arriba (mirando la luz) es más claro que lo de abajo.
        let brillo = |p: u32| (p >> 16 & 0xff) + (p >> 8 & 0xff) + (p & 0xff);
        assert!(brillo(en(&px, 100, 80 - 30)) > brillo(en(&px, 100, 80 + 30)), "{:x} {:x}", en(&px, 100, 50), en(&px, 100, 110));
        // En isométrica, una arandela de 5 de largo: se ve la cara del frente y, por el medio
        // del agujero, el fondo (de lado a lado).
        px.fill(0);
        let arandela = [Anillo { z1: q(-5), ..buje[0] }];
        c.isometrica();
        c.objetivo = motor::q64::Punto3::new(Q64::CERO, Q64::CERO, Q64::de_fraccion(-5, 2));
        dibujar(&s, area, &c, &arandela, Rgb::new(200, 200, 200));
        assert!(px.iter().filter(|p| **p != 0).count() > 2000);
        assert_eq!(en(&px, 100, 80), 0, "por el agujero se ve el fondo: {:x}", en(&px, 100, 80));
        // Larga (30), por el agujero se ve su pared.
        px.fill(0);
        c.objetivo = motor::q64::Punto3::new(Q64::CERO, Q64::CERO, q(-15));
        dibujar(&s, area, &c, &buje, Rgb::new(200, 200, 200));
        assert_ne!(en(&px, 100, 80), 0, "la pared del agujero");
    }
}
