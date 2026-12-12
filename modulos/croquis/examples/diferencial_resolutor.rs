//! **Diferencial del resolutor** (2026-12-06, todo a Q64): croquis al azar en código W (semilla
//! fija), resueltos; imprime por caso el resultado, el estado, los grados de libertad y cada punto
//! en bits (Q64) con su marca de definido y dónde estaba antes de resolver. Corrido con dos versiones del resolutor, las salidas se
//! comparan con tolerancia.
//!
//!     cargo run --release -p croquis --example diferencial_resolutor -- 3000 > salida.txt
//!
//! Tres familias: marcos redondeados (como el frente de cajón) con cotas al azar y los puntos
//! corridos; rectas oblicuas (PARALELO, PERP, ANGULO, D, MEDIO), a veces con cotas que se
//! contradicen; y rectas tangentes a círculos.

use croquis::codigo_w::leer;
use croquis::{en_memoria, CeroValido, Croquis, Resolutor};
use std::fmt::Write;

fn nuevo<T: CeroValido>() -> &'static mut T {
    let palabras = std::mem::size_of::<T>() / 8 + 1;
    let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
    let bytes = unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
    en_memoria::<T>(bytes).unwrap()
}

/// Generador congruencial (semilla fija por caso).
struct Azar(u64);

impl Azar {
    fn u(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    /// Un entero en [a, b].
    fn e(&mut self, a: i64, b: i64) -> i64 {
        a + (self.u() % (b - a + 1) as u64) as i64
    }
    /// Un decimal con 3 cifras en [a, b].
    fn d(&mut self, a: i64, b: i64) -> f64 {
        self.e(a * 1000, b * 1000) as f64 / 1000.0
    }
    fn si(&mut self, de_cada: u64) -> bool {
        self.u() % de_cada == 0
    }
}

/// Marco redondeado: 4 rectas, 4 arcos tangentes, en escuadra, con cotas.
fn marco(z: &mut Azar) -> String {
    let (w, h) = (z.e(60, 600) as f64, z.e(40, 400) as f64);
    let r = z.e(2, (w.min(h) / 4.0) as i64) as f64;
    let (x0, y0) = (z.e(5, 50) as f64, z.e(5, 50) as f64);
    let mut t = String::from("CW 1\nBLOQUE 800 600 18\nMAYA 0 10\nCARA arriba\nCAPA grabado\nPROF 1\n");
    let p = |t: &mut String, n: &str, x: f64, y: f64, z: &mut Azar| {
        let _ = writeln!(t, "P {n} {:.3} {:.3}", x + z.d(-3, 3), y + z.d(-3, 3));
    };
    let (x1, y1) = (x0 + w, y0 + h);
    for (n, x, y) in [("b0", x0 + r, y0), ("b1", x1 - r, y0), ("r0", x1, y0 + r), ("r1", x1, y1 - r), ("t0", x1 - r, y1), ("t1", x0 + r, y1), ("l0", x0, y1 - r), ("l1", x0, y0 + r), ("c1", x1 - r, y0 + r), ("c2", x1 - r, y1 - r), ("c3", x0 + r, y1 - r), ("c4", x0 + r, y0 + r)] {
        p(&mut t, n, x, y, z);
    }
    t += "R b0 b1\nA c1 b1 r0\nR r0 r1\nA c2 r1 t0\nR t0 t1\nA c3 t1 l0\nR l0 l1\nA c4 l1 b0\n";
    t += "H b0 b1\nH t0 t1\nV r0 r1\nV l0 l1\nV c1 b1\nH c1 r0\nH c2 r1\nV c2 t0\nV c3 t1\nH c3 l0\nH c4 l1\nV c4 b0\nIGUAL c1 c2\nIGUAL c2 c3\nIGUAL c3 c4\n";
    if z.si(2) {
        let _ = writeln!(t, "RADIO c4 {}", z.e(2, (w.min(h) / 4.0) as i64));
    }
    if z.si(2) {
        let _ = writeln!(t, "DH l1 r0 {}", z.e(40, 600));
    }
    if z.si(2) {
        let _ = writeln!(t, "DV b0 t1 {}", z.e(30, 400));
    }
    if !z.si(3) {
        t += "FIJO c4\n";
    }
    t
}

/// Rectas oblicuas con relaciones y cotas (a veces contradictorias).
fn oblicuo(z: &mut Azar) -> String {
    let mut t = String::from("CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\n");
    let nombres = ["a", "b", "c", "d", "e", "f", "g", "h"];
    for n in nombres {
        let _ = writeln!(t, "P {n} {:.3} {:.3}", z.d(10, 300), z.d(10, 300));
    }
    let _ = writeln!(t, "P m {:.3} {:.3}", z.d(10, 300), z.d(10, 300));
    t += "R a b\nR c d\nR e f\nR g h\n";
    let rectas = [("a", "b"), ("c", "d"), ("e", "f"), ("g", "h")];
    for k in 0..z.e(2, 6) {
        let (i, j) = (z.e(0, 3) as usize, z.e(0, 3) as usize);
        if i == j {
            continue;
        }
        let (r1, r2) = (rectas[i], rectas[j]);
        let _ = match z.e(0, 4) {
            0 => writeln!(t, "PARALELO {} {} {} {}", r1.0, r1.1, r2.0, r2.1),
            1 => writeln!(t, "PERP {} {} {} {}", r1.0, r1.1, r2.0, r2.1),
            2 => writeln!(t, "ANGULO {} {} {} {} {}", r1.0, r1.1, r2.0, r2.1, z.e(-170, 170) as f64 / 2.0),
            3 => writeln!(t, "D {} {} {}", r1.0, r1.1, z.e(10, 250)),
            _ => writeln!(t, "MEDIO m {} {}", r1.0, r1.1),
        };
        if k == 0 {
            let _ = writeln!(t, "FIJO {}", r1.0);
        }
    }
    if z.si(2) {
        t += "FIJO a\nFIJO c\n";
    }
    t
}

/// Rectas tangentes a círculos.
fn tangentes(z: &mut Azar) -> String {
    let mut t = String::from("CW 1\nBLOQUE 400 400 18\nMAYA 0 9\nCARA arriba\nCAPA grabado\nPROF 1\n");
    let (cx, cy, r) = (z.d(100, 300), z.d(100, 300), z.e(10, 80));
    let _ = writeln!(t, "P o {cx:.3} {cy:.3}\nC o {r}");
    let (dx, dy) = (z.d(100, 200), z.d(100, 200));
    let _ = writeln!(t, "P q {:.3} {:.3}\nC q {}", cx + dx, cy + dy, z.e(10, 80));
    let _ = writeln!(t, "P a {:.3} {:.3}\nP b {:.3} {:.3}", cx - 50.0, cy + r as f64 + z.d(-5, 5), cx + dx + 50.0, cy + dy + z.d(-5, 5));
    t += "R a b\nTANG a b o\n";
    if z.si(2) {
        t += "TANG a b q\n";
    }
    if z.si(2) {
        let _ = writeln!(t, "RADIO q {}", z.e(10, 80));
    } else {
        t += "IGUAL o q\n";
    }
    t += "FIJO o\n";
    if z.si(2) {
        t += "FIJO q\n";
    }
    t
}

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1000);
    let c: &mut Croquis = nuevo();
    let r: &mut Resolutor = nuevo();
    let mut salida = String::new();
    for k in 0..n {
        let mut z = Azar(0x5EED_0000 + k * 7919);
        let texto = match k % 3 {
            0 => marco(&mut z),
            1 => oblicuo(&mut z),
            _ => tangentes(&mut z),
        };
        let _ = write!(salida, "caso {k} ");
        if let Err(e) = leer(&texto, c) {
            let _ = writeln!(salida, "no se lee: línea {} {}", e.linea, e.que);
            continue;
        }
        let antes: Vec<(i128, i128)> = (0..c.n_puntos).map(|i| (c.puntos[i].p.x.0, c.puntos[i].p.y.0)).collect();
        let res = r.resolver(c);
        let _ = writeln!(salida, "{:?} {:?} libres {}", res, c.estado, c.grados_libres);
        for i in 0..c.n_puntos {
            let p = c.puntos[i];
            let _ = writeln!(salida, "  p{i} {} {} {} {} {}", p.p.x.0, p.p.y.0, if p.definido { "def" } else { "-" }, antes[i].0, antes[i].1);
        }
    }
    print!("{salida}");
}
