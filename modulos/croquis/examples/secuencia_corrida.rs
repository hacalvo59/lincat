//! **Experimento: correr una figura moviendo la lectura** (2026-12-07). ¿Funciona la filosofía del
//! tensor para correr un contorno?
//!
//! La figura es una secuencia de puntos que recorre el contador: rectas, un arco tangente, una
//! esquina viva hacia afuera y una esquina hacia adentro. El corrimiento **no sabe qué es recta o
//! arco**: en cada tick toma el punto anterior y el siguiente de la secuencia, saca la dirección y
//! mueve el punto `R` mm hacia un costado.
//!
//! El juez es independiente: la distancia exacta de cada punto corrido a la figura verdadera (las
//! rectas y el arco calculados aparte). Se mide hacia adentro (una cajera) y hacia afuera.
//!
//!     cargo run --release -p croquis --example secuencia_corrida

#[path = "comun/carga.rs"]
mod carga;
use carga::*;

use croquis::codigo_w::leer;
use croquis::{distancia_segmento, Croquis};
use motor::q64::{Punto2, Q64};
use croquis::cubo::casilla;
use tensor::canales::{cargar_octavo, en_vuelta, OCTAVO, VUELTA};
use tensor::secuencia::SecuenciaBits;

/// La figura (antihoraria, en la cara de arriba): abajo de (0,0) a (100,0), esquina viva hacia
/// afuera; sube a (100,40); arco tangente de R20 con centro (80,40) hasta (80,60); arriba hasta
/// (40,60); baja a (40,30), esquina hacia adentro; a la izquierda hasta (0,30) y baja al inicio.
const FIGURA: &str = "CW 1
BLOQUE 200 200 18
MAYA 0 8
CARA arriba
PROF 3
P a 0 0
P b 100 0
P c 100 40
P o 80 40
P d 80 60
P e 40 60
P f 40 30
P g 0 30
R a b
R b c
A o c d
R d e
R e f
R f g
R g a
";

/// Cuánto se corre (mm).
const R: i64 = 3;

fn main() {
    let c: &mut Croquis = nuevo();
    let mut oct = vec![P64::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();
    leer(FIGURA, c).unwrap_or_else(|e| panic!("línea {}: {}", e.linea, e.que));
    acondicionar(c, &oct);
    let cv = cargar_vec(c, &oct);
    let pts: Vec<P64> = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
    let tablas: [&[P64]; 4] = [&pts, &oct, &cv.rad, &cv.txt];
    let s = SecuenciaBits { pedazos: &cv.pz[0], bits: BITS };
    let n = s.largo();
    let p = |t: i64| s.punto(t, &tablas);
    let cerrada = p(0) == p(n);

    // El juez: la figura verdadera, aparte (por nombre de punto: a b c o d e f g = 0..7).
    let q = |i: usize| c.p(i as u16);
    let (a, b, cc, o, d, e, f, g) = (q(0), q(1), q(2), q(3), q(4), q(5), q(6), q(7));
    let r_arco = Q64::de_entero(20);
    let distancia = |x: Punto2| -> Q64 {
        let mut m = distancia_segmento(x, a, b);
        for (u, v) in [(b, cc), (d, e), (e, f), (f, g), (g, a)] {
            m = m.min(distancia_segmento(x, u, v));
        }
        // El arco: el cuarto de vuelta de 0° a 90° alrededor de o.
        let v = x - o;
        let en_arco = if v.x >= Q64::CERO && v.y >= Q64::CERO { (v.longitud() - r_arco).abs() } else { x.distancia(&cc).min(x.distancia(&d)) };
        m.min(en_arco)
    };

    println!("Experimento: correr una figura moviendo la lectura (la figura no se toca)\n");
    println!("  La secuencia: {} pedazos, {} ticks, cerrada: {cerrada}", cv.pz[0].len() - 1, n);
    let r = Q64::de_entero(R);
    let tol = Q64::de_fraccion(1, 1_000_000_000_000); // 10⁻¹² mm
    for (nombre, lado) in [("hacia adentro (cajera)", 1i128), ("hacia afuera (contorno exterior)", -1)] {
        // La matriz que mueve la lectura: el punto del tick, corrido R a la izquierda (adentro) o
        // a la derecha (afuera) de la dirección que dan sus vecinos en la secuencia.
        let corrido = |t: i64| -> Punto2 {
            let (antes, despues) = if cerrada { ((t - 1).rem_euclid(n), (t + 1).rem_euclid(n)) } else { ((t - 1).max(0), (t + 1).min(n)) };
            let dir = (p(despues) - p(antes)).normalizar();
            let izq = dir.izquierda();
            let k = Q64(r.0 * lado);
            p(t) + Punto2::new(izq.x * k, izq.y * k)
        };
        // Bandas: justo (±10⁻¹² mm), las cuerdas de la tabla (±10⁻⁵ mm: el arco leído en tramos de
        // 1/16°, que es el método, no el número), y lo demás (pisa o lejos, de verdad).
        let cuerda = Q64::de_fraccion(1, 100_000);
        let (mut justos, mut cuerdas, mut pisa, mut lejos) = (0u64, 0u64, 0u64, 0u64);
        let mut peor_justo = Q64::CERO;
        let (mut peor_pisa, mut donde_pisa) = (Q64::CERO, Punto2::ORIGEN);
        let mut saltos: Vec<(Punto2, Punto2, Q64)> = Vec::new();
        let mut previo = corrido(0);
        let paso_normal = p(1).distancia(&p(0));
        for t in 0..n {
            let x = corrido(t);
            let dist = distancia(x);
            let error = (dist - r).abs();
            if error <= tol {
                justos += 1;
                peor_justo = peor_justo.max(error);
            } else if error <= cuerda {
                cuerdas += 1;
            } else if dist < r {
                pisa += 1;
                if r - dist > peor_pisa {
                    peor_pisa = r - dist;
                    donde_pisa = x;
                }
            } else {
                lejos += 1;
            }
            // Un salto entre dos lecturas seguidas (mucho más que un tick de la figura).
            let salto = x.distancia(&previo);
            if t > 0 && salto > Q64(paso_normal.0 * 50) {
                saltos.push((previo, x, salto));
            }
            previo = x;
        }
        println!("\n  {nombre}, R = {R} mm:");
        println!("    a R justo (±10⁻¹² mm): {justos} de {n} ticks; el peor: {:.3e} mm", mm(peor_justo.0));
        println!("    a R ± 10⁻⁵ mm (las cuerdas de 1/16° del arco leído; el método, no el número): {cuerdas} ticks");
        println!("    más cerca que R (la lectura se pisa): {pisa} ticks; lo más que se mete: {:.6} mm, cerca de ({:.3}, {:.3})", mm(peor_pisa.0), mm(donde_pisa.x.0), mm(donde_pisa.y.0));
        println!("    más lejos que R: {lejos} ticks");
        for (de, a, largo) in &saltos {
            println!("    un salto de {:.4} mm entre ({:.3}, {:.3}) y ({:.3}, {:.3}): un hueco sin recorrer", mm(largo.0), mm(de.x.0), mm(de.y.0), mm(a.x.0), mm(a.y.0));
        }
        if saltos.is_empty() {
            println!("    sin saltos: la lectura corrida es continua");
        }
    }
    // ── Con las dos reglas de las esquinas ───────────────────────────────────────────────────
    // Las esquinas, leyendo la secuencia: donde la dirección de llegada y la de salida difieren
    // (más de 10⁻² en el seno, o dan la vuelta). En el arco leído, de casilla a casilla cambia 1/16° (0,0011).
    let unit = |v: Punto2| v.normalizar();
    let mut esquinas: Vec<(i64, Punto2, Punto2)> = Vec::new(); // (tick, dirección de llegada, de salida)
    for t in 0..n {
        let (antes, despues) = ((t - 1).rem_euclid(n), (t + 1).rem_euclid(n));
        let (din, dout) = (unit(p(t) - p(antes)), unit(p(despues) - p(t)));
        if din.cruz(&dout).abs() > Q64::de_fraccion(1, 100) || din.punto(&dout) < Q64::CERO {
            esquinas.push((t, din, dout));
        }
    }
    println!("\n  Con las dos reglas de las esquinas ({} esquinas encontradas leyendo la secuencia):", esquinas.len());
    for (nombre, lado) in [("hacia adentro (cajera)", 1i128), ("hacia afuera (contorno exterior)", -1)] {
        let k = Q64(r.0 * lado);
        let desplazar = |base: Punto2, dir: Punto2| { let n = dir.izquierda(); base + Punto2::new(n.x * k, n.y * k) };
        // Por esquina, una sola vez: si cierra, cuántos ticks se saltan de cada lado y el punto
        // de la esquina (el cruce de las dos lecturas corridas); si abre, la vuelta por la tabla.
        let mut saltar: Vec<(i64, i64)> = Vec::new(); // rangos [desde, hasta] de ticks que no se leen
        let mut agregar: Vec<(i64, Vec<Punto2>)> = Vec::new(); // puntos que se leen en ese tick
        for &(t, din, dout) in &esquinas {
            let cruz = din.cruz(&dout);
            let cierra = (cruz > Q64::CERO) == (lado > 0);
            let v = p(t);
            if cierra {
                // L = R·tan(φ/2) = R·sen/(1 + cos); el punto: v + R·(n_entra + n_sale)/(1 + cos).
                let (sen, cos) = (cruz.abs(), din.punto(&dout));
                let l = (r * sen).mul_div(Q64::UNO, Q64::UNO + cos);
                let largo_tick = |a: i64, b: i64| p(b.rem_euclid(n)).distancia(&p(a.rem_euclid(n)));
                let k_in = (l / largo_tick(t - 1, t)).piso() + 1;
                let k_out = (l / largo_tick(t, t + 1)).piso() + 1;
                saltar.push((t - k_in, t + k_out));
                let (ni, no) = (din.izquierda(), dout.izquierda());
                let m = Punto2::new(ni.x + no.x, ni.y + no.y);
                let f = k.mul_div(Q64::UNO, Q64::UNO + cos);
                agregar.push((t, vec![v + Punto2::new(m.x * f, m.y * f)]));
            } else {
                // La vuelta: las casillas de la tabla entre la normal de llegada y la de salida.
                let (ni, no) = (desplazar(v, din) - v, desplazar(v, dout) - v);
                let (ka, kb) = (casilla(&oct, ni.x.0, ni.y.0), casilla(&oct, no.x.0, no.y.0));
                let barrido = if lado > 0 { -((ka - kb).rem_euclid(VUELTA)) } else { (kb - ka).rem_euclid(VUELTA) };
                let mut pts = vec![v + ni];
                let paso = barrido.signum();
                let mut kk = ka + paso;
                while (kb - kk).rem_euclid(VUELTA) != 0 && (kk - ka).abs() < VUELTA {
                    let (co, se) = en_vuelta(&oct, kk.rem_euclid(VUELTA));
                    pts.push(v + Punto2::new(r * Q64(co), r * Q64(se)));
                    kk += paso;
                }
                pts.push(v + no);
                agregar.push((t, pts));
            }
        }
        // El recorrido: tick por tick, saltando lo que se pisa y agregando las esquinas.
        let dentro = |t: i64| saltar.iter().any(|&(a, b)| { let (a, b, t) = (a.rem_euclid(n), b.rem_euclid(n), t); if a <= b { t >= a && t <= b } else { t >= a || t <= b } });
        let mut camino: Vec<Punto2> = Vec::new();
        for t in 0..n {
            if let Some((_, pts)) = agregar.iter().find(|(te, _)| *te == t) {
                camino.extend_from_slice(pts);
                continue;
            }
            if dentro(t) {
                continue;
            }
            let (antes, despues) = ((t - 1).rem_euclid(n), (t + 1).rem_euclid(n));
            camino.push(desplazar(p(t), unit(p(despues) - p(antes))));
        }
        let (mut justos, mut cuerdas, mut pisa, mut lejos, mut saltos) = (0u64, 0u64, 0u64, 0u64, 0u64);
        let (mut peor_justo, mut peor_otro, mut salto_max) = (Q64::CERO, Q64::CERO, Q64::CERO);
        let cuerda = Q64::de_fraccion(1, 100_000);
        for (i, &x) in camino.iter().enumerate() {
            let error = (distancia(x) - r).abs();
            if error <= tol { justos += 1; peor_justo = peor_justo.max(error); }
            else if error <= cuerda { cuerdas += 1; }
            else if distancia(x) < r { pisa += 1; peor_otro = peor_otro.max(error); }
            else { lejos += 1; peor_otro = peor_otro.max(error); }
            let previo = camino[(i + camino.len() - 1) % camino.len()];
            let d = x.distancia(&previo);
            salto_max = salto_max.max(d);
            if d > Q64::de_fraccion(1, 100) { saltos += 1; }
        }
        println!("\n  {nombre}: {} puntos en el camino", camino.len());
        println!("    a R justo (±10⁻¹² mm): {justos}; el peor: {:.3e} mm", mm(peor_justo.0));
        println!("    las cuerdas del arco leído (±10⁻⁵ mm): {cuerdas}");
        println!("    se pisa: {pisa} · más lejos: {lejos} · el peor de esos: {:.3e} mm", mm(peor_otro.0));
        println!("    saltos de más de 0,01 mm: {saltos}; el mayor paso entre dos puntos seguidos: {:.6} mm", mm(salto_max.0));
    }

    // Dónde están las esquinas (para leer los resultados).
    let o0 = |x: Punto2| (mm(x.x.0), mm(x.y.0));
    println!("\n  Las esquinas de la figura: vivas hacia afuera en {:?}, {:?}, {:?} y {:?}; hacia adentro en {:?}; el arco, tangente en {:?} y {:?}.", o0(a), o0(b), o0(g), o0(e), o0(f), o0(cc), o0(d));
}
