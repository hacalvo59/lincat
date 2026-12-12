//! Experimento (2026-12-06): **el contador como dirección** (el croquis entero en
//! la maya, cómo transitarla, y en las repeticiones del mismo bloque bajar unidades en Z,
//! ordenando el punto de partida).
//!
//! El tick se lee por campos, `t = [pasada | carril | pedazo | posición]`: **un solo carril de
//! cubos** (Dirección → Escalón → Maya) recorre el trabajo entero de una cara, contando.
//!
//! 1. Los campos de cada cara y cuánto del contador se usa.
//! 2. Un carril para toda la cara contra la lectura carril por carril: igual bit a bit.
//! 3. Las pasadas: la Z de cada una, del contador (z = máx(paso·(pasada + 1), tope)).
//! 4. El punto de partida: el medio de la recta más larga; la bajada entre pasadas cae ahí.
//! 5. Recorrer contando, saltando lo que el campo direcciona de más.
//! 6. Los números para decidir el reloj de camino.
//!
//!   cargo run --release -p croquis --example contador_direccion

#[path = "comun/carga.rs"]
mod carga;
use carga::*;

use croquis::codigo_w::{leer, Programa};
use croquis::{Croquis, Resolutor};
use tensor::canales::{cargar_octavo, OCTAVO};
use tensor::cubos::{Bloque, Cubo, Datos};
use tensor::maya::cara;
use tensor::secuencia::{Pedazo, SecuenciaBits};
use std::hint::black_box;
use std::time::Instant;

const PROGRAMA: &str = include_str!("programas/marco_en_pasadas.cw");
/// El paso de cada pasada (mm, hacia abajo).
const PASO: i64 = -3;
/// Las tablas: las 4 de la carga (puntos, octavo, radios, letras) y las 2 del contador.
const DIR: u8 = 4;
const ESC: u8 = 5;

fn bits_para(n: usize) -> u32 {
    (n.max(1) as u64).next_power_of_two().trailing_zeros()
}

/// El trabajo de una cara: sus carriles, sus campos y sus tablas.
struct Cara {
    nombre: &'static str,
    carriles: Vec<usize>,
    bl: u32,
    bc: u32,
    bp: u32,
    pasadas: i64,
    dir: Vec<P64>,
    esc: Vec<P64>,
}

fn main() {
    let mut oct = vec![P64::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();
    let c: &mut Croquis = nuevo();
    let prog: Programa = leer(PROGRAMA, c).unwrap_or_else(|e| panic!("línea {}: {}", e.linea, e.que));
    if c.n_restricciones > 0 {
        let r: &mut Resolutor = nuevo();
        r.resolver(c);
        c.exacto();
    }
    acondicionar(c, &oct);
    let cv = cargar_vec(c, &oct);
    let pts: Vec<P64> = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
    let lados = prog.lados.map(|l| l.0);
    let kb = 64 + prog.maya.celda_bits();
    let tablas4: [&[P64]; 4] = [&pts, &oct, &cv.rad, &cv.txt];
    let bits_todos: Vec<SecuenciaBits> = cv.pz.iter().map(|v| SecuenciaBits { pedazos: v, bits: BITS }).collect();
    let casilla = |k: usize| {
        let p = bits_todos[k].punto(0, &tablas4);
        prog.maya.casilla((p.x.0 >> kb) as i64, (p.y.0 >> kb) as i64)
    };

    // ── La carga del contador: cada cara, sus carriles y sus campos ────────────
    let mut caras: Vec<Cara> = Vec::new();
    for k in 0..cv.pz.len() {
        let cas = casilla(k);
        match caras.iter_mut().find(|f| f.nombre == cara::NOMBRES[cas as usize % 6]) {
            Some(f) => f.carriles.push(k),
            None => caras.push(Cara { nombre: cara::NOMBRES[cas as usize % 6], carriles: vec![k], bl: 0, bc: 0, bp: 0, pasadas: 0, dir: vec![], esc: vec![] }),
        }
    }
    for f in caras.iter_mut() {
        let max_pedazos = f.carriles.iter().map(|&k| cv.pz[k].len() - 1).max().unwrap();
        f.bl = BITS + bits_para(max_pedazos);
        f.bc = bits_para(f.carriles.len());
        for &k in &f.carriles {
            let v = &cv.pz[k];
            let largo = ((v.len() - 1) as i64) << BITS;
            let s = &bits_todos[k];
            let cerrado = s.punto(0, &tablas4) == s.punto(s.largo(), &tablas4);
            // El punto de partida de un carril cerrado: el medio de su recta más larga.
            let partida = if cerrado {
                let largo_mm = |p: &Pedazo| {
                    let (a, b) = (p.en(&tablas4, 0), p.en(&tablas4, p.cuantos.abs() << 32));
                    if p.es_arco() { 0.0 } else { mm64(b.x.0 - a.x.0).hypot(mm64(b.y.0 - a.y.0)) }
                };
                let j = (0..v.len() - 1).max_by(|&a, &b| largo_mm(&v[a]).total_cmp(&largo_mm(&v[b]))).unwrap();
                ((j as i64) << BITS) + (1 << (BITS - 1))
            } else {
                -1
            };
            // El largo y la partida son ticks (enteros en la tabla); el escalón, medidas Q64.
            f.dir.push(P64::new(Q64(largo as i128), Q64(partida as i128)));
            let tope = prog.prof[cv.carriles[k].capa as usize];
            f.esc.push(P64::new(Q64(q64(PASO)), tope));
            f.pasadas = f.pasadas.max(((tope.0 + q(PASO) + 1) / q(PASO)) as i64);
        }
        f.bp = bits_para(f.pasadas as usize);
    }

    println!("El contador como dirección: un carril de cubos (Dirección → Escalón → Maya) por cara\n");
    println!("  1. Los campos de cada cara, t = [pasada | carril | pedazo | posición]:");
    for f in &caras {
        let espacio = 1i64 << (f.bl + f.bc + f.bp);
        let util: i64 = f.dir.iter().map(|d| d.x.0 as i64).sum::<i64>() * f.pasadas;
        println!(
            "     {:<7} {} carriles, {} pasadas: pasada {} bits · carril {} · pedazo {} · posición {} = {} bits; se usan {util} de {espacio} ticks ({:.0} %)",
            f.nombre,
            f.carriles.len(),
            f.pasadas,
            f.bp,
            f.bc,
            f.bl - BITS,
            BITS,
            f.bl + f.bc + f.bp,
            100.0 * util as f64 / espacio as f64
        );
    }

    // ── 2. Un carril por cara contra la lectura carril por carril ──────────────
    println!("\n  2. Un carril para toda la cara, contra cada carril leído aparte (con su Z de la pasada):");
    let mut tiempos = Vec::new();
    for f in &caras {
        let bits: Vec<SecuenciaBits> = f.carriles.iter().map(|&k| bits_todos[k]).collect();
        let tablas: [&[P64]; 6] = [&pts, &oct, &cv.rad, &cv.txt, &f.dir, &f.esc];
        let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &bits };
        let n = f.carriles.len() as u8;
        let mut uno = Bloque::default();
        uno.poner(0, 0, 0, Cubo::direccion(DIR, f.bl, f.bc, 0, n));
        uno.poner(0, 0, 1, Cubo::escalon(ESC, f.bl, f.bc, f.bl + f.bc, f.bp, n));
        uno.poner(0, 0, 2, Cubo::maya(prog.maya, lados));
        let (mut iguales, mut total) = (0u64, 0u64);
        for p in 0..f.pasadas {
            for (ci, &k) in f.carriles.iter().enumerate() {
                let (largo, partida) = (f.dir[ci].x.0 as i64, f.dir[ci].y.0 as i64);
                let z = (q64(PASO) * (p + 1) as i128).max(f.esc[ci].y.0);
                // El carril aparte: su secuencia en el tick que le toca, con su Z, en su cara.
                let mut aparte = Bloque::default();
                aparte.poner(0, 0, 0, Cubo::secuencia_bits(ci as u8, false));
                aparte.poner(0, 0, 1, Cubo::suma(Q64(z), Q64::CERO, 1));
                aparte.poner(0, 0, 2, Cubo::maya(prog.maya, lados));
                for local in (0..largo).step_by(97) {
                    let u = if partida >= 0 { (local + partida) % largo } else { local };
                    let t = (p << (f.bl + f.bc)) | ((ci as i64) << f.bl) | local;
                    iguales += (uno.leer_carril_con(0, 0, t, &datos) == aparte.leer_carril_con(0, 0, u, &datos)) as u64;
                    total += 1;
                }
                let _ = k;
            }
        }
        println!("     {:<7} {iguales} de {total} lecturas iguales bit a bit", f.nombre);
        // El tiempo de la lectura de un carril que recorre toda la cara.
        let espacio = 1i64 << (f.bl + f.bc + f.bp);
        let lecturas = 2_000_000i64;
        let mut acum = 0i128;
        let ini = Instant::now();
        for i in 0..lecturas {
            acum ^= uno.leer_carril_con(0, 0, black_box(i * 7919 % espacio), &datos)[2];
        }
        tiempos.push((f.nombre, ini.elapsed().as_nanos() as f64 / lecturas as f64, acum & 1));
    }

    // ── 3 y 4. Las pasadas y el punto de partida ──────────────────────────────
    let f = &caras[0];
    let bits: Vec<SecuenciaBits> = f.carriles.iter().map(|&k| bits_todos[k]).collect();
    let tablas: [&[P64]; 6] = [&pts, &oct, &cv.rad, &cv.txt, &f.dir, &f.esc];
    let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &bits };
    let n = f.carriles.len() as u8;
    let mut uno = Bloque::default();
    uno.poner(0, 0, 0, Cubo::direccion(DIR, f.bl, f.bc, 0, n));
    uno.poner(0, 0, 1, Cubo::escalon(ESC, f.bl, f.bc, f.bl + f.bc, f.bp, n));
    uno.poner(0, 0, 2, Cubo::maya(prog.maya, lados));
    println!("\n  3. Las pasadas de la cara {} (la Z sale de los bits de pasada del contador):", f.nombre);
    let mut repetidas = 0;
    for (ci, e) in f.esc.iter().enumerate() {
        let zs: Vec<f64> = (0..f.pasadas).map(|p| mm64((e.x.0 * (p + 1) as i128).max(e.y.0))).collect();
        repetidas += zs.windows(2).filter(|w| w[0] == w[1]).count();
        if ci < 2 {
            println!("     carril {ci} (tope {} mm): Z por pasada {:?}", mm64(e.y.0), zs);
        }
    }
    println!("     carriles·pasada que repiten el tope (el recorrido los salta, punto 5): {repetidas} de {}", f.pasadas * f.carriles.len() as i64);
    // El punto de partida del marco (carril 0): el primer tick de cada pasada cae ahí, y la
    // bajada entre pasadas es vertical (el último tick de una y el primero de la otra, en el plano).
    let (largo, partida) = (f.dir[0].x.0 as i64, f.dir[0].y.0 as i64);
    let elegido = bits[0].punto(partida, &tablas);
    let mut en_partida = true;
    let mut vertical = true;
    for p in 0..f.pasadas {
        let t0 = p << (f.bl + f.bc);
        let a = uno.leer_carril_con(0, 0, t0, &datos);
        en_partida &= prog.maya.leer(lados, [elegido.x.0, elegido.y.0, a[2] - lados[2]]).0 == a;
        if p + 1 < f.pasadas {
            let fin = uno.leer_carril_con(0, 0, t0 + largo - 1, &datos);
            let sig = uno.leer_carril_con(0, 0, (p + 1) << (f.bl + f.bc), &datos);
            vertical &= (fin[0] - sig[0]).abs() < q64(1) / 100 && (fin[1] - sig[1]).abs() < q64(1) / 100 && sig[2] < fin[2];
        }
    }
    let k = 64 + prog.maya.celda_bits();
    let o = prog.maya.origen(prog.maya.casilla((elegido.x.0 >> k) as i64, (elegido.y.0 >> k) as i64)).unwrap();
    println!("\n  4. El punto de partida del marco, elegido en la carga: el medio de su recta más larga, ({:.1}, {:.1}) en la cara", mm64(elegido.x.0 - o[0]), mm64(elegido.y.0 - o[1]));
    println!("     cada pasada empieza ahí: {en_partida} · la bajada a la pasada siguiente cae ahí, vertical: {vertical}");

    // ── 5. Recorrer contando ──────────────────────────────────────────────────
    println!("\n  5. Recorrer contando, saltando lo que el campo direcciona de más y las pasadas que repiten el tope:");
    for f in &caras {
        let (mut t, mut pasos, mut saltos, mut repetidas) = (0i64, 0i64, 0i64, 0i64);
        let fin = 1i64 << (f.bl + f.bc + f.bp);
        let ml = (1i64 << f.bl) - 1;
        while t < fin {
            let ci = ((t >> f.bl) & ((1i64 << f.bc) - 1)) as usize;
            let p = t >> (f.bl + f.bc);
            if p >= f.pasadas {
                break;
            }
            if ci >= f.carriles.len() {
                t = (p + 1) << (f.bl + f.bc);
                saltos += 1;
                continue;
            }
            if (t & ml) >= f.dir[ci].x.0 as i64 {
                t = (t | ml) + 1;
                saltos += 1;
                continue;
            }
            // Una pasada que repite el tope de su carril: ya se cortó; al carril siguiente.
            let z = |p: i64| (f.esc[ci].x.0 * (p + 1) as i128).max(f.esc[ci].y.0);
            if p > 0 && z(p) == z(p - 1) {
                t = (t | ml) + 1;
                repetidas += 1;
                continue;
            }
            pasos += 1;
            t += 1;
        }
        let util: i64 = f.dir.iter().map(|d| d.x.0 as i64).sum::<i64>() * f.pasadas;
        println!("     {:<7} {pasos} ticks recorridos de {util} direccionados en pasadas, {saltos} saltos de campo y {repetidas} carriles·pasada repetidos saltados", f.nombre);
    }

    // ── 6. Para decidir el reloj de camino ────────────────────────────────────
    println!("\n  6. Para decidir el reloj de camino:");
    let mut largos: Vec<f64> = Vec::new();
    for v in &cv.pz {
        for p in &v[..v.len() - 1] {
            let (a, b) = (p.en(&tablas4, 0), p.en(&tablas4, p.cuantos.abs() << 32));
            let l = if p.es_arco() {
                let (rx, _) = p.radios_en(&tablas4);
                mm64(rx.0) * (p.cuantos.abs() as f64) * std::f64::consts::PI / 2880.0
            } else {
                mm64(b.x.0 - a.x.0).hypot(mm64(b.y.0 - a.y.0))
            };
            if l > 0.0 {
                largos.push(l);
            }
        }
    }
    largos.sort_by(f64::total_cmp);
    let (corto, largo) = (largos[0], largos[largos.len() - 1]);
    println!("     los pedazos miden de {corto:.3} a {largo:.3} mm; con el reloj de bits duran todos 2^{BITS} ticks:");
    println!("     el Ritmo de la ejecución (µm por tick) va de {:.4} a {:.4}: un número por pedazo, {:.0} veces de diferencia", corto * 1000.0 / (1u64 << BITS) as f64, largo * 1000.0 / (1u64 << BITS) as f64, largo / corto);
    for (nombre, ns, a) in &tiempos {
        println!("     una lectura del carril que recorre toda la cara {nombre}: {ns:.1} ns, sin buscar en ningún nivel  [{a}]");
    }
}
