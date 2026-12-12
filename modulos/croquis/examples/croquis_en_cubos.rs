//! Experimento (2026-12-05): **recorrer el croquis** (no construir por geometría
//! y volver a construir, sino recorrer la geometría del croquis, con un cubo como contenedor).
//! El CAM dibuja, el CNC maquina: sin compensación, la geometría tal cual.
//!
//! 1. El rectángulo redondeado como croquis de verdad: relaciones y cotas (100 × 60, R10),
//!    resuelto con el resolutor.
//! 2. Los cubos leen la tabla de puntos del croquis: las líneas son pedazos entre dos puntos por
//!    número, los arcos pedazos de la vuelta con el centro por número. No se copia la geometría:
//!    los pedazos solo tienen números de punto, el radio y los ángulos.
//! 3. Se cambia una cota (el ancho, de 100 a 120) y se resuelve: **los mismos pedazos y el mismo
//!    bloque de cubos, sin tocarlos**, leen la pieza nueva.
//! 4. En una cara del bloque de 140 (el dado y el apoyo), con la profundidad como intención.
//!
//!   cargo run --release -p croquis --example croquis_en_cubos

use croquis::restriccion::Tipo;
use croquis::{en_memoria, CeroValido, Croquis, Forma, Resolutor, Resultado};
// El croquis y el tensor, en Q64.
use motor::q64::{Punto2, Punto2 as P64, Q64};
use tensor::canales::{cargar_octavo, en_vuelta, OCTAVO, VUELTA};
use tensor::cubos::{Bloque, Cubo, Datos};
use tensor::secuencia::{punta_final, Pedazo, SecuenciaBits};
use std::hint::black_box;
use std::time::Instant;

/// Las tablas: 0 los puntos del croquis, 1 el octavo de la vuelta.
const PUNTOS: u8 = 0;
const OCT: u8 = 1;
const BITS: u32 = 17;

/// Un crudo Q64 en mm (solo para mostrar).
fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}
fn mm64(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

/// `T` en cero en el montón (el croquis y el resolutor son grandes).
fn nuevo<T: CeroValido>() -> &'static mut T {
    let palabras = std::mem::size_of::<T>() / 8 + 1;
    let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
    let bytes = unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
    en_memoria::<T>(bytes).unwrap()
}

/// Los puntos del croquis como tabla de lectura (la misma posición, sin las marcas).
fn tabla(c: &Croquis) -> Vec<P64> {
    c.puntos[..c.n_puntos].iter().map(|p| p.p).collect()
}

/// La casilla de la vuelta (1/16 de grado) de la dirección de c a p, y cuánto queda afuera de
/// ella (en 2⁻⁶⁴ mm, con radio r).
fn casilla(c: Punto2, p: Punto2, r: Q64, oct: &[P64]) -> (i64, i128) {
    // La casilla exacta de la biblioteca (productos cruzados en 256 bits, sin ángulos en float).
    let k = croquis::cubo::casilla(oct, p.x.0 - c.x.0, p.y.0 - c.y.0);
    let (co, s) = en_vuelta(oct, k);
    let q = P64::new(c.x + r * Q64(co), c.y + r * Q64(s));
    (k, (q.x.0 - p.x.0).abs().max((q.y.0 - p.y.0).abs()))
}

/// La carga «croquis → pedazos»: encadena las entidades por sus puntos compartidos y arma un
/// pedazo por entidad con solo números de punto (y, en los arcos, radio y ángulos). Devuelve los
/// pedazos (con la punta final) y lo más lejos que quedó la punta de un arco de su punto.
fn pedazos(c: &Croquis, oct: &[P64]) -> (Vec<Pedazo>, i128) {
    let ents: Vec<(u16, u16, Option<u16>)> = c
        .vivos_entidades()
        .filter_map(|e| match c.forma(e) {
            Forma::Linea { a, b } => Some((a, b, None)),
            Forma::Arco { c: ce, a, b } => Some((a, b, Some(ce))),
            _ => None,
        })
        .collect();
    let mut usada = vec![false; ents.len()];
    let mut orden = vec![0usize];
    usada[0] = true;
    let mut fin = ents[0].1;
    while orden.len() < ents.len() {
        let k = (0..ents.len()).find(|&k| !usada[k] && ents[k].0 == fin).expect("contorno cerrado, en sentido antihorario");
        usada[k] = true;
        orden.push(k);
        fin = ents[k].1;
    }
    let mut v = Vec::new();
    let mut peor = 0i128;
    for &k in &orden {
        let (a, b, centro) = ents[k];
        match centro {
            None => v.push(Pedazo::recta(PUNTOS, a as i64, b as i64, 0, 0)),
            Some(ce) => {
                let (pc, pa, pb) = (c.p(ce), c.p(a), c.p(b));
                let r = pa.distancia(&pc);
                let (ka, ea) = casilla(pc, pa, r, oct);
                let (kb, eb) = casilla(pc, pb, r, oct);
                peor = peor.max(ea).max(eb);
                let barrido = (kb - ka).rem_euclid(VUELTA);
                v.push(Pedazo::vuelta_en(OCT, PUNTOS, ce as usize, r, r, ka, barrido, 0, 0));
            }
        }
    }
    v.push(punta_final(v.last().unwrap()));
    (v, peor)
}

fn main() {
    let mut oct = vec![P64::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();

    // ── 1. El croquis ──────────────────────────────────────────────────────────
    let c: &mut Croquis = nuevo();
    c.limpiar();
    let mut pt = |x: i64, y: i64| c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
    let (b0, b1, r0, r1, t0, t1, l0, l1) = (pt(20, 10), pt(100, 10), pt(110, 20), pt(110, 60), pt(100, 70), pt(20, 70), pt(10, 60), pt(10, 20));
    let (cbr, ctr, ctl, cbl) = (pt(100, 20), pt(100, 60), pt(20, 60), pt(20, 20));
    let lb = c.agregar_linea(b0, b1, 0).unwrap();
    let abr = c.agregar_arco(cbr, b1, r0, 0).unwrap();
    let _lr = c.agregar_linea(r0, r1, 0).unwrap();
    let atr = c.agregar_arco(ctr, r1, t0, 0).unwrap();
    let _lt = c.agregar_linea(t0, t1, 0).unwrap();
    let atl = c.agregar_arco(ctl, t1, l0, 0).unwrap();
    let _ll = c.agregar_linea(l0, l1, 0).unwrap();
    let abl = c.agregar_arco(cbl, l1, b0, 0).unwrap();
    let _ = lb;
    let z = Punto2::ORIGEN;
    for t in [
        Tipo::Horizontal { a: b0, b: b1 },
        Tipo::Horizontal { a: t0, b: t1 },
        Tipo::Vertical { a: r0, b: r1 },
        Tipo::Vertical { a: l0, b: l1 },
        // Tangentes: el centro de cada esquina alineado con sus dos puntos de contacto.
        Tipo::Vertical { a: cbr, b: b1 },
        Tipo::Horizontal { a: cbr, b: r0 },
        Tipo::Horizontal { a: ctr, b: r1 },
        Tipo::Vertical { a: ctr, b: t0 },
        Tipo::Vertical { a: ctl, b: t1 },
        Tipo::Horizontal { a: ctl, b: l0 },
        Tipo::Horizontal { a: cbl, b: l1 },
        Tipo::Vertical { a: cbl, b: b0 },
        Tipo::Igual { e1: abr, e2: atr },
        Tipo::Igual { e1: atr, e2: atl },
        Tipo::Igual { e1: atl, e2: abl },
        Tipo::Radio { e: abl, v: Q64::de_entero(10) },
        Tipo::DistanciaV { a: b0, b: t1, v: Q64::de_entero(60), signo: 1 },
    ] {
        c.agregar_restriccion(t, z).unwrap();
    }
    let ancho = c.agregar_restriccion(Tipo::DistanciaH { a: l1, b: r0, v: Q64::de_entero(100), signo: 1 }, z).unwrap();
    c.puntos[cbl as usize].fijo = true;
    let res: &mut Resolutor = nuevo();
    let r = res.resolver(c);
    println!("Recorrer el croquis: el rectángulo redondeado (100 × 60, R10), leído por los cubos\n");
    println!("  1. El croquis: {} puntos, {} entidades, {} relaciones y cotas · resolutor: {r:?}, {:?}, {} grados libres", c.n_puntos, c.n_entidades, c.n_restricciones, c.estado, c.grados_libres);
    println!("     ancho medido en el croquis: {:.10} mm", mm(c.p(r0).x.0 - c.p(l1).x.0));
    assert_eq!(r, Resultado::Resuelto);

    // ── 2. Los cubos leen la tabla del croquis ────────────────────────────────
    let mut pts = tabla(c);
    let (pz, peor_arco) = pedazos(c, &oct);
    let n_lineas = pz[..pz.len() - 1].iter().filter(|p| p.tabla == PUNTOS).count();
    println!("\n  2. La carga: {} pedazos ({} líneas por número de punto, {} arcos con el centro por número) + la punta final; ninguna coordenada copiada", pz.len() - 1, n_lineas, pz.len() - 1 - n_lineas);
    let revisar = |pts: &[P64], pz: &[Pedazo], c: &Croquis| {
        let tablas: [&[P64]; 2] = [pts, &oct];
        let sb = SecuenciaBits { pedazos: pz, bits: BITS };
        let (mut puntas_lineas, mut sobre, mut gap) = (true, 0.0f64, 0i128);
        for (i, p) in pz[..pz.len() - 1].iter().enumerate() {
            let (ini, fin) = (sb.punto((i as i64) << BITS, &tablas), sb.punto(((i as i64 + 1) << BITS) - 1, &tablas));
            let _ = fin;
            if p.tabla == PUNTOS {
                puntas_lineas &= ini == pts[p.inicio as usize];
            }
            // Donde termina este pedazo arranca el siguiente.
            let (a, b) = (pz[i].en(&tablas, pz[i].cuantos.abs() << 32), pz[i + 1].en(&tablas, 0));
            gap = gap.max((a.x.0 - b.x.0).abs().max((a.y.0 - b.y.0).abs()));
            for j in 0..=256i64 {
                let q = sb.punto(((i as i64) << BITS) + (j << (BITS - 8)).min((1 << BITS) - 1), &tablas);
                let d = if p.tabla == PUNTOS {
                    let (a, b) = (pts[p.inicio as usize], pts[(p.inicio + p.paso) as usize]);
                    let (vx, vy, wx, wy) = (mm64(b.x.0 - a.x.0), mm64(b.y.0 - a.y.0), mm64(q.x.0 - a.x.0), mm64(q.y.0 - a.y.0));
                    (vx * wy - vy * wx).abs() / vx.hypot(vy)
                } else {
                    let ce = pts[p.ci];
                    ((mm64(q.x.0 - ce.x.0)).hypot(mm64(q.y.0 - ce.y.0)) - mm64(p.ex.0)).abs()
                };
                sobre = sobre.max(d);
            }
        }
        let _ = c;
        // La caja de lo leído.
        let (mut x0, mut x1, mut y0, mut y1) = (i128::MAX, i128::MIN, i128::MAX, i128::MIN);
        for t in (0..=sb.largo()).step_by(16) {
            let q = sb.punto(t, &tablas);
            x0 = x0.min(q.x.0);
            x1 = x1.max(q.x.0);
            y0 = y0.min(q.y.0);
            y1 = y1.max(q.y.0);
        }
        (puntas_lineas, sobre, gap, (x0, x1, y0, y1))
    };
    let (pl, sobre, gap, caja) = revisar(&pts, &pz, c);
    println!("     las puntas de las líneas, los puntos del croquis bit a bit: {pl}");
    println!("     cada lectura sobre su entidad del croquis, lo más lejos: {sobre:.2e} mm");
    println!("     las puntas de los arcos contra sus puntos del croquis: {peor_arco} × 2⁻⁶⁴ mm · entre pedazos, la junta más abierta: {gap} × 2⁻⁶⁴ mm");
    println!("     lo leído ocupa X {:.4} a {:.4}, Y {:.4} a {:.4} (ancho {:.6}, alto {:.6})", mm64(caja.0), mm64(caja.1), mm64(caja.2), mm64(caja.3), mm64(caja.1 - caja.0), mm64(caja.3 - caja.2));

    // El bloque de cubos: la secuencia del croquis (reloj de bits) → la profundidad → la cara.
    let dbits = [SecuenciaBits { pedazos: &pz, bits: BITS }];
    let e = |v: i64| Q64::de_entero(v).0;
    let mut bl = Bloque::default();
    bl.poner(0, 0, 0, Cubo::secuencia_bits(0, false));
    bl.poner(0, 0, 1, Cubo::suma(Q64::de_entero(-3), Q64::CERO, 1));
    // La cara del frente (−Y): x → X, y → Z, z → −Y; el rectángulo centrado en la cara.
    bl.poner(0, 0, 2, Cubo::dado([0, 2, 1], [1, 1, -1], [e(70) - e(60), 0, e(70) - e(40)]));

    // ── 3. Se cambia una cota: el ancho de 100 a 120 ─────────────────────────
    let leer_bloque = |pts: &[P64]| {
        let tablas: [&[P64]; 2] = [pts, &oct];
        let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &dbits };
        let (mut dentro, mut prof, mut x0, mut x1) = (true, true, i128::MAX, i128::MIN);
        for t in (0..=dbits[0].largo()).step_by(64) {
            let b = bl.leer_carril_con(0, 0, t, &datos);
            dentro &= b.iter().all(|&v| (0..=e(140)).contains(&v));
            prof &= b[1] == e(3);
            x0 = x0.min(b[0]);
            x1 = x1.max(b[0]);
        }
        (dentro, prof, mm64(x1 - x0))
    };
    let (d1, p1, a1) = leer_bloque(&pts);
    if let Tipo::DistanciaH { v, .. } = &mut c.restricciones[ancho as usize].tipo {
        *v = Q64::de_entero(120);
    }
    let r2 = res.resolver(c);
    let antes = pz.clone();
    pts = tabla(c);
    let (pz2, _) = pedazos(c, &oct);
    let (pl2, sobre2, gap2, caja2) = revisar(&pts, &antes, c);
    let (d2, p2, a2) = leer_bloque(&pts);
    println!("\n  3. Cambio la cota del ancho a 120 y resuelvo ({r2:?}, {:?}):", c.estado);
    println!("     los pedazos que saldrían de cargar de nuevo, iguales a los de antes: {} (los números de punto, las casillas y los barridos no cambian; el radio, sí: el resolutor trabaja con decimales y deja ruido)", pz2 == antes);
    for (i, (a, b)) in antes.iter().zip(&pz2).enumerate() {
        if a != b {
            println!("       pedazo {i}: radio {:.12} → {:.12}, de {} a {} unidades de 2⁻⁶⁴; casillas {} → {}, barrido {} → {}", mm64(a.ex.0), mm64(b.ex.0), a.ex.0, b.ex.0, a.inicio, b.inicio, a.cuantos, b.cuantos);
        }
    }
    println!("     con los MISMOS pedazos: puntas de las líneas exactas {pl2}; sobre su entidad {sobre2:.2e} mm; junta más abierta {gap2} × 2⁻⁶⁴ mm");
    println!("     lo leído: X {:.4} a {:.4} (ancho {:.6}), Y alto {:.6}", mm64(caja2.0), mm64(caja2.1), mm64(caja2.1 - caja2.0), mm64(caja2.3 - caja2.2));

    // ── 4. En la cara del bloque ──────────────────────────────────────────────
    println!("\n  4. El mismo bloque de cubos (secuencia del croquis → profundidad 3 mm → la cara del frente), sin tocarlo:");
    println!("     con 100: dentro de la pieza {d1}, a 3 mm hacia adentro {p1}, ancho en la cara {a1:.6} mm");
    println!("     con 120: dentro de la pieza {d2}, a 3 mm hacia adentro {p2}, ancho en la cara {a2:.6} mm");

    // ── El tiempo ──────────────────────────────────────────────────────────────
    let tablas: [&[P64]; 2] = [&pts, &oct];
    let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &dbits };
    let lecturas = 4_000_000i64;
    let largo = dbits[0].largo();
    let mut acum = 0i128;
    let ini = Instant::now();
    for k in 0..lecturas {
        acum ^= dbits[0].punto(black_box(k * 7919 % largo), &tablas).x.0;
    }
    let solo = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let ini = Instant::now();
    for k in 0..lecturas {
        acum ^= bl.leer_carril_con(0, 0, black_box(k * 7919 % largo), &datos)[0];
    }
    let carril = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    println!("\n  Tiempo por lectura: la secuencia del croquis {solo:.1} ns · el carril entero (secuencia → profundidad → cara) {carril:.1} ns  [{}]", acum & 1);
}
