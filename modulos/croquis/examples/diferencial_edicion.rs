//! **Diferencial de la edición** (2026-12-06, todo a Q64): casos al azar (semilla fija) de las
//! cuatro operaciones (empalme, chaflán, equidistancia, recortar); imprime por caso el resultado y
//! las figuras que quedan, con sus puntos en bits (Q64). Corrido con dos versiones, las salidas se
//! comparan con tolerancia.
//!
//!     cargo run --release -p croquis --example diferencial_edicion -- 4000 > salida.txt

use croquis::edicion::{chaflan, empalmar, equidistancia, recortar};
use croquis::{en_memoria, CeroValido, Croquis, Forma};
use motor::q64::{Punto2, Q64};
use std::fmt::Write;

fn nuevo<T: CeroValido>() -> &'static mut T {
    let palabras = std::mem::size_of::<T>() / 8 + 1;
    let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
    let bytes = unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
    en_memoria::<T>(bytes).unwrap()
}

struct Azar(u64);

impl Azar {
    fn u(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn e(&mut self, a: i64, b: i64) -> i64 {
        a + (self.u() % (b - a + 1) as u64) as i64
    }
    /// Un Q64 con milésimas en [a, b] mm.
    fn q(&mut self, a: i64, b: i64) -> Q64 {
        Q64::de_fraccion(self.e(a * 1000, b * 1000), 1000)
    }
}

/// Un polígono convexo de `n` lados alrededor de (200, 200): sus puntos y sus líneas.
fn poligono(c: &mut Croquis, z: &mut Azar, n: usize) -> (Vec<u16>, Vec<u16>) {
    let mut pts = Vec::new();
    for k in 0..n {
        let ang = Q64::TAU.mul(Q64::de_fraccion(k as i64, n as i64)) + z.q(0, 0) + Q64::de_fraccion(z.e(-200, 200), 1000);
        let r = z.q(60, 150);
        pts.push(c.agregar_punto(Punto2::new(Q64::de_entero(200), Q64::de_entero(200)).polar(r, ang)).unwrap());
    }
    let ls = (0..n).map(|k| c.agregar_linea(pts[k], pts[(k + 1) % n], 0).unwrap()).collect();
    (pts, ls)
}

fn volcar(c: &Croquis, s: &mut String) {
    for e in c.vivos_entidades() {
        let ent = c.entidades[e as usize];
        let pt = |i: u16| {
            let p = c.p(i);
            format!("{},{}", p.x.0, p.y.0)
        };
        let _ = match ent.forma {
            Forma::Linea { a, b } => writeln!(s, "  L {} {}", pt(a), pt(b)),
            Forma::Arco { c: cc, a, b } => writeln!(s, "  A {} {} {}", pt(cc), pt(a), pt(b)),
            Forma::Circulo { c: cc, r } => writeln!(s, "  C {} {}", pt(cc), r.0),
            _ => Ok(()),
        };
    }
}

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1000);
    let mut salida = String::new();
    for k in 0..n {
        let c: &mut Croquis = nuevo();
        let mut z = Azar(0xED1C_0000 + k * 104729);
        let resultado = match k % 4 {
            0 => {
                let lados = z.e(3, 6) as usize;
                let (pts, _) = poligono(c, &mut z, lados);
                let p = pts[z.e(0, pts.len() as i64 - 1) as usize];
                format!("{:?}", empalmar(c, p, z.q(1, 80)).map(|_| ()))
            }
            1 => {
                let lados = z.e(3, 6) as usize;
                let (pts, _) = poligono(c, &mut z, lados);
                let p = pts[z.e(0, pts.len() as i64 - 1) as usize];
                format!("{:?}", chaflan(c, p, z.q(1, 80)).map(|_| ()))
            }
            2 => {
                // Un polígono con una o dos esquinas redondeadas (o una cadena abierta, o un círculo).
                match z.e(0, 2) {
                    0 => {
                        let lados = z.e(3, 6) as usize;
                let (pts, _) = poligono(c, &mut z, lados);
                        for _ in 0..z.e(0, 2) {
                            let p = pts[z.e(0, pts.len() as i64 - 1) as usize];
                            let _ = empalmar(c, p, z.q(2, 20));
                        }
                        let sel: Vec<u16> = c.vivos_entidades().collect();
                        let d = Q64::de_fraccion(z.e(-30_000, 30_000).max(500), 1000) * if z.e(0, 1) == 0 { Q64::de_entero(-1) } else { Q64::UNO };
                        format!("{:?}", equidistancia(c, &sel, d))
                    }
                    1 => {
                        let (_, ls) = poligono(c, &mut z, 5);
                        let sel = &ls[..z.e(1, 4) as usize];
                        format!("{:?}", equidistancia(c, sel, z.q(1, 25)))
                    }
                    _ => {
                        let o = c.agregar_punto(Punto2::new(z.q(50, 300), z.q(50, 300))).unwrap();
                        let k = c.agregar_circulo(o, z.q(5, 80), 0).unwrap();
                        format!("{:?}", equidistancia(c, &[k], Q64::de_fraccion(z.e(-90_000, 30_000), 1000)))
                    }
                }
            }
            _ => {
                // Rectas y círculos que se cruzan; un clic sobre una figura al azar.
                let mut figs = Vec::new();
                for _ in 0..z.e(2, 4) {
                    let (a, b) = (c.agregar_punto(Punto2::new(z.q(0, 400), z.q(0, 400))).unwrap(), c.agregar_punto(Punto2::new(z.q(0, 400), z.q(0, 400))).unwrap());
                    figs.push(c.agregar_linea(a, b, 0).unwrap());
                }
                for _ in 0..z.e(0, 2) {
                    let o = c.agregar_punto(Punto2::new(z.q(100, 300), z.q(100, 300))).unwrap();
                    figs.push(c.agregar_circulo(o, z.q(20, 150), 0).unwrap());
                }
                let e = figs[z.e(0, figs.len() as i64 - 1) as usize];
                // El clic: un punto de la figura (a una fracción al azar).
                let q = match c.forma(e) {
                    Forma::Linea { a, b } => c.p(a) + (c.p(b) - c.p(a)).escalar(Q64::de_fraccion(z.e(1, 999), 1000)),
                    Forma::Circulo { c: cc, r } => c.p(cc).polar(r, Q64::TAU.mul(Q64::de_fraccion(z.e(0, 999), 1000))),
                    _ => Punto2::ORIGEN,
                };
                format!("{:?}", recortar(c, e, q))
            }
        };
        let _ = writeln!(salida, "caso {k} {resultado}");
        volcar(c, &mut salida);
    }
    print!("{salida}");
}
