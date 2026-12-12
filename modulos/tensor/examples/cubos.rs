//! Experimento (2026-12-05): **el tensor de cubos** (`tensor::cubos`). Cada cubo es una pieza
//! con 6 caras responsable de una acción; el bloque es de 8 × 4 carriles × 7 etapas.
//!
//! 1. La rosca cónica en un carril de cubos (Vuelta → Cónica → Suma), contra el tensor de hoy:
//!    igual bit a bit en todos los ticks.
//! 2. Tres carriles a la vez con el mismo contador: la rosca; la misma rosca llevada a una cara
//!    lateral con un dado; y un carril acoplado que sigue al segundo corrido 5 mm.
//! 3. El tiempo por punto.
//!
//!   cargo run --release -p tensor --example cubos

use funcion_mat::tornillo::angulo;
use motor::q64::{Punto2, Q64};
use tensor::cubos::{Bloque, Cubo};
use tensor::recetas::rosca_conica;
use std::hint::black_box;
use std::time::Instant;

fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

fn main() {
    // La pieza de siempre: rosca cónica NPT, radio 10, paso 1,5, 10 vueltas, tabla de 2^16.
    let bits = 16u8;
    let n = 1i64 << bits;
    let (r0, paso) = (Q64::de_entero(10), Q64::de_fraccion(3, 2));
    let caida = Q64(paso.0 >> 5);
    let (mut a, mut b) = (vec![Punto2::ORIGEN; n as usize], vec![Punto2::ORIGEN; n as usize]);
    angulo(r0, caida, bits, 0, &mut a, &mut b).unwrap();
    let tablas: [&[Punto2]; 2] = [&a, &b];
    let total = 10 * n;

    // ── 1. Un carril de cubos contra el tensor de hoy ──────────────────────────
    let mut bl = Bloque::default();
    bl.poner(0, 0, 0, Cubo::vuelta(Punto2::ORIGEN, bits, 0, 0, false));
    bl.poner(0, 0, 1, Cubo::conica(bits, 0, 1, false));
    bl.poner(0, 0, 2, Cubo::suma(Q64::CERO, paso, n as u64));
    let t_hoy = rosca_conica(Punto2::ORIGEN, Q64::CERO, bits, false, 0, paso).unwrap();
    let mut c = t_hoy.correr(&tablas).unwrap();
    let mut iguales = 0u64;
    for t in 0..=total {
        let hoy = c.tick();
        let cubo = bl.leer(t, &tablas)[0][0];
        assert_eq!(cubo, [hoy.x.0, hoy.y.0, hoy.z.0], "tick {t}");
        iguales += 1;
    }
    println!("El tensor de cubos (8 × 4 carriles × 7 etapas)\n");
    println!("  1. Rosca cónica en un carril (Vuelta → Cónica → Suma) contra el tensor de hoy:");
    println!("     {iguales} ticks, todos iguales bit a bit");

    // ── 2. Tres carriles a la vez ──────────────────────────────────────────────
    // Carril (0,1): la misma rosca y, en la etapa 3, un dado que la lleva a la cara +X de un
    // bloque (el eje de la rosca pasa a ser X; apoyada en x = 120, y = 40, z = 30).
    let e = |v: i64| Q64::de_entero(v).0;
    for (etapa, cubo) in [(0, Cubo::vuelta(Punto2::ORIGEN, bits, 0, 0, false)), (1, Cubo::conica(bits, 0, 1, false)), (2, Cubo::suma(Q64::CERO, -paso, n as u64))] {
        bl.poner(0, 1, etapa, cubo);
    }
    bl.poner(0, 1, 3, Cubo::dado([1, 2, 0], [1, 1, 1], [e(120), e(40), e(30)]));
    // Carril (0,2): sigue al (0,1) corrido 5 mm en Y (lee lo que le llega a su vecino en la
    // etapa 4, cuando el vecino ya terminó).
    bl.poner(0, 2, 4, Cubo::seguir([0, e(5), 0]));
    let mut ok = true;
    for t in (0..=total).step_by(997) {
        let s = bl.leer(t, &tablas);
        let (uno, dos, tres) = (s[0][0], s[0][1], s[0][2]);
        // El dado: (x, y, z) local → (z local + 120, x local + 40, y local + 30) en el bloque;
        // el carril 2 baja (−paso), así que su Z local es la del 1 con signo contrario.
        ok &= dos == [-uno[2] + e(120), uno[0] + e(40), uno[1] + e(30)];
        ok &= tres == [dos[0], dos[1] + e(5), dos[2]];
    }
    let s = bl.leer(5 * n + n / 4, &tablas);
    println!("\n  2. Tres carriles, el mismo contador (en el tick 5¼ vueltas):");
    println!("     rosca             ({:8.4}, {:8.4}, {:8.4})", mm(s[0][0][0]), mm(s[0][0][1]), mm(s[0][0][2]));
    println!("     con dado a +X     ({:8.4}, {:8.4}, {:8.4})", mm(s[0][1][0]), mm(s[0][1][1]), mm(s[0][1][2]));
    println!("     siguiendo, +5 Y   ({:8.4}, {:8.4}, {:8.4})", mm(s[0][2][0]), mm(s[0][2][1]), mm(s[0][2][2]));
    println!("     en todos los ticks probados, el dado y el acople exactos bit a bit: {ok}");

    // ── 3. El tiempo por punto ─────────────────────────────────────────────────
    let lecturas = 2_000_000i64;
    let ini = Instant::now();
    let mut acum = 0i128;
    let mut c = t_hoy.correr(&tablas).unwrap();
    for _ in 0..lecturas {
        acum ^= c.tick().x.0;
    }
    let hoy = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let mut solo = Bloque::default();
    solo.poner(0, 0, 0, Cubo::vuelta(Punto2::ORIGEN, bits, 0, 0, false));
    solo.poner(0, 0, 1, Cubo::conica(bits, 0, 1, false));
    solo.poner(0, 0, 2, Cubo::suma(Q64::CERO, paso, n as u64));
    let ini = Instant::now();
    for t in 0..lecturas {
        acum ^= solo.leer(black_box(t), &tablas)[0][0][0];
    }
    let un_carril = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let ini = Instant::now();
    for t in 0..lecturas {
        acum ^= bl.leer(black_box(t), &tablas)[0][2][0];
    }
    let tres = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    println!("\n  3. Tiempo por lectura:");
    println!("     tensor de hoy (un tick, con estado): {hoy:.1} ns");
    println!("     cubos, un carril (sin estado, cualquier t): {un_carril:.1} ns");
    println!("     cubos, los tres carriles juntos: {tres:.1} ns  [{}]", acum & 0xF);
}
