//! Experimento (2026-12-05): **la secuencia** (una recta y una curva son lo
//! mismo, una secuencia de puntos). Una sola lectura para rectas, arcos, elipses y alturas
//! (`tensor::secuencia`), contra lo de hoy (Forma con sus tipos de tramo, y Perfil):
//!
//! 1. El rectángulo redondeado entero (rampa, niveles, puentes): Forma → Perfil contra
//!    Secuencia → Secuencia (la de la altura es la misma acción), en todos los ticks.
//! 2. «¡Ñandú!» (rectas, elipses de tabla, puntos): Forma contra Secuencia, en todos los ticks.
//! 3. Los dos relojes: µm (el pedazo dura lo que mide, se lo busca) y potencias de dos (el
//!    pedazo son los bits altos de t, sin búsqueda).
//! 4. El tiempo.
//!
//!   cargo run --release -p cam-biblioteca --example codigo_w_secuencia

use funcion_mat::niveles::niveles;
use motor::q64::{Punto2, Q64};
use tensor::canales::{cargar_octavo, perfil_contorno, DatosPuentes, Forma, Perfil, Tramo, OCTAVO};
use tensor::cubos::{Bloque, Cubo, Datos, COLUMNAS, FILAS};
use tensor::glifos::{CargaGlifos, Trazo};
use tensor::secuencia::{punta_final, Pedazo, Secuencia, SecuenciaBits};
use rustgraph_texto::{comandos_caracter, Fuente};
use std::hint::black_box;
use std::time::Instant;

/// Las tablas: 0 la lista de puntos, 1 el octavo de la vuelta, 2 la lista de alturas.
const LISTA: u8 = 0;
const VUELTA_T: u8 = 1;
const ALTURAS: u8 = 2;

/// Un crudo Q64 en mm.
fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

/// La carga «tramos → pedazos»: cada tramo, un pedazo de la misma lectura.
fn pedazos_de(tramos: &[Tramo], lista: &mut Vec<Punto2>) -> Vec<Pedazo> {
    tramos
        .iter()
        .map(|t| match *t {
            Tramo::Recta { a, b, t0, n } => {
                let i = lista.len() as i64;
                lista.push(a);
                lista.push(b);
                Pedazo::lista(LISTA, i, if a == b { 0 } else { 1 }, t0, n)
            }
            Tramo::Arco { c, r, ang, barrido, t0, n } => {
                // Radianes → casillas de 1/16 de grado (los del rectángulo son cuartos exactos).
                let k = |v: Q64| ((v.0 * 2880 * 2 + Q64::PI.0).div_euclid(2 * Q64::PI.0)) as i64;
                Pedazo::vuelta(VUELTA_T, c, r, r, k(ang), k(barrido), t0, n)
            }
            Tramo::ElipseTabla { c, rx, ry, a0, barrido, t0, n, .. } => Pedazo::vuelta(VUELTA_T, c, rx, ry, a0, barrido, t0, n),
            _ => unreachable!("tramo sin pasar"),
        })
        .collect()
}

/// La carga «perfil → pedazos»: entre dos quiebres, una lista de dos alturas.
fn pedazos_de_perfil(q: &[(i64, Q64)], alturas: &mut Vec<Punto2>) -> Vec<Pedazo> {
    let mut v = Vec::new();
    for w in q.windows(2) {
        if w[1].0 > w[0].0 {
            let i = alturas.len() as i64;
            alturas.push(Punto2::new(w[0].1, Q64::CERO));
            alturas.push(Punto2::new(w[1].1, Q64::CERO));
            v.push(Pedazo::lista(ALTURAS, i, 1, w[0].0, w[1].0 - w[0].0));
        }
    }
    v
}

fn main() {
    let mut octavo = vec![Punto2::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut octavo).unwrap();

    // ── El rectángulo redondeado (100 × 60 R10, fresa 6: el camino a 13 del centro de cada
    //    esquina), antihorario desde (20, 7) ───────────────────────────────────
    let q = |x: i64, y: i64| Punto2::de_enteros(x, y);
    let arco_t = ((13.0 * std::f64::consts::FRAC_PI_2) * 1000.0).round() as i64;
    let figs = [
        (false, q(20, 7), q(100, 7), q(0, 0), Q64::CERO),
        (true, q(100, 7), q(113, 20), q(100, 20), -Q64::PI_2),
        (false, q(113, 20), q(113, 60), q(0, 0), Q64::CERO),
        (true, q(113, 60), q(100, 73), q(100, 60), Q64::CERO),
        (false, q(100, 73), q(20, 73), q(0, 0), Q64::CERO),
        (true, q(20, 73), q(7, 60), q(20, 60), Q64::PI_2),
        (false, q(7, 60), q(7, 20), q(0, 0), Q64::CERO),
        (true, q(7, 20), q(20, 7), q(20, 20), Q64::PI),
    ];
    let mut tramos = Vec::new();
    let mut t0 = 0i64;
    for &(es_arco, a, b, c, ang) in &figs {
        let n = if es_arco { arco_t } else { ((mm(b.x.0) - mm(a.x.0)).hypot(mm(b.y.0) - mm(a.y.0)) * 1000.0).round() as i64 };
        tramos.push(if es_arco { Tramo::Arco { c, r: Q64::de_entero(13), ang, barrido: Q64::PI_2, t0, n } } else { Tramo::Recta { a, b, t0, n } });
        t0 += n;
    }
    let largo = t0;
    let lista_z: Vec<(Q64, Q64)> = niveles(Q64::CERO, Q64::de_fraccion(25, 2), Q64::de_entero(4), 0, Q64::CERO).collect();
    let puentes = DatosPuentes { n: 2, medio: 6000, arriba: Q64::de_entero(-10), bajada: Q64::MEDIO };
    let mut quiebres = vec![(0i64, Q64::CERO); 4096];
    let (nq, total) = perfil_contorno(&lista_z, Q64::de_fraccion(524, 10_000), largo, Some(puentes), &mut quiebres).unwrap();
    let quiebres = &quiebres[..nq];

    // ── «¡Ñandú!» con la carga de glifos ─────────────────────────────────────
    let palabra = "¡Ñandú!";
    let f = Fuente::NORMAL;
    let mut buf_t = vec![Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 }; 512];
    let mut buf_z = vec![Trazo::default(); FILAS * COLUMNAS];
    let (tramos_l, trazos) = {
        let mut c = CargaGlifos::nueva(&mut buf_t, &mut buf_z, &octavo, VUELTA_T, 27, 400);
        let mut pluma = 0i64;
        for ch in palabra.chars() {
            c.letra(pluma);
            pluma += comandos_caracter(ch, |cmd, v| c.comando(cmd, v)) as i64 + f.espaciado as i64;
        }
        let (t, z) = c.hecho().unwrap();
        (t.to_vec(), z.to_vec())
    };

    // ── La carga de las secuencias (todo a pedazos de la misma lectura) ───────
    let (mut lista, mut alturas) = (Vec::new(), Vec::new());
    let pz_rect = pedazos_de(&tramos, &mut lista);
    let pz_perfil = pedazos_de_perfil(quiebres, &mut alturas);
    let pz_letras: Vec<Vec<Pedazo>> = trazos.iter().map(|z| pedazos_de(&tramos_l[z.ini..z.ini + z.n], &mut lista)).collect();
    let tablas: [&[Punto2]; 3] = [&lista, &octavo, &alturas];

    let forma = Forma { tramos: &tramos, largo, cerrada: true };
    let perfil = Perfil { quiebres };
    let formas_l: Vec<Forma> = trazos.iter().map(|z| Forma { tramos: &tramos_l[z.ini..z.ini + z.n], largo: z.largo, cerrada: false }).collect();
    let mut formas = vec![forma];
    formas.extend(formas_l.iter().copied());
    let perfiles = [perfil];
    let mut secuencias = vec![
        Secuencia { pedazos: &pz_rect, largo, cerrada: true },
        Secuencia { pedazos: &pz_perfil, largo: quiebres[nq - 1].0, cerrada: false },
    ];
    for (k, z) in trazos.iter().enumerate() {
        secuencias.push(Secuencia { pedazos: &pz_letras[k], largo: z.largo, cerrada: false });
    }
    let datos = Datos { puntos: &tablas, formas: &formas, perfiles: &perfiles, secuencias: &secuencias, bits: &[] };

    println!("La secuencia: una sola lectura para rectas, curvas y alturas\n");
    println!("  tipos de tramo que lee hoy la Forma: Recta, Arco, ArcoTabla, Elipse, ElipseTabla (5) + el Perfil aparte");
    println!("  la Secuencia: 1 (los bits altos eligen el par de casillas, los bajos ubican; el dado por octavo; el marco)");
    println!("  tablas: lista de puntos {} · octavo de la vuelta {} · alturas {}\n", lista.len(), octavo.len(), alturas.len());

    // ── 1. El rectángulo entero ───────────────────────────────────────────────
    let mut hoy = Bloque::default();
    hoy.poner(0, 0, 0, Cubo::forma(0));
    hoy.poner(0, 0, 1, Cubo::perfil(0));
    let mut sec = Bloque::default();
    sec.poner(0, 0, 0, Cubo::secuencia(0, false));
    sec.poner(0, 0, 1, Cubo::secuencia(1, true));
    let (mut dxy, mut dz, mut puntas) = (0i128, 0i128, true);
    for t in 0..=total {
        let (a, b) = (hoy.leer_carril_con(0, 0, t, &datos), sec.leer_carril_con(0, 0, t, &datos));
        dxy = dxy.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
        dz = dz.max((a[2] - b[2]).abs());
    }
    for v in 0..=total / largo {
        for tr in &tramos {
            let t = v * largo + tr.inicio_t();
            if t <= total {
                let (a, b) = (hoy.leer_carril_con(0, 0, t, &datos), sec.leer_carril_con(0, 0, t, &datos));
                puntas &= a[..2] == b[..2];
            }
        }
    }
    println!("  1. El rectángulo redondeado entero ({} ticks): Forma → Perfil contra Secuencia → Secuencia", total + 1);
    println!("     en X e Y, lo más lejos: {:.2e} mm (el arco de hoy calcula seno y coseno; la secuencia lee el octavo y une casillas de 1/16°)", mm(dxy));
    println!("     en Z, lo más lejos: {dz} × 2⁻⁶⁴ mm · las puntas de los tramos, iguales bit a bit: {puntas}");

    // ── 2. «¡Ñandú!» ─────────────────────────────────────────────────────────
    let (mut dl, mut iguales, mut leidos) = (0i128, 0u64, 0u64);
    for (k, z) in trazos.iter().enumerate() {
        for t in 0..=z.largo {
            let (a, b) = (formas_l[k].punto(t, &tablas), secuencias[2 + k].punto(t, &tablas));
            let d = (a.x.0 - b.x.0).abs().max((a.y.0 - b.y.0).abs());
            dl = dl.max(d);
            iguales += (d == 0) as u64;
            leidos += 1;
        }
    }
    println!("\n  2. «{palabra}» ({} carriles, {leidos} ticks): Forma contra Secuencia", trazos.len());
    println!("     iguales bit a bit: {iguales} de {leidos}; lo más lejos: {dl} × 2⁻⁶⁴ mm (las rectas: a + (b − a)·u/n contra la fracción de casilla)");

    // ── 3. El reloj de bits ───────────────────────────────────────────────────
    let bits = 17u32;
    let mut pb_rect = pz_rect.clone();
    pb_rect.push(punta_final(pz_rect.last().unwrap()));
    let sb = SecuenciaBits { pedazos: &pb_rect, bits };
    let su = &secuencias[0];
    let (mut vert, mut lejos) = (true, 0.0f64);
    for (i, p) in pz_rect.iter().enumerate() {
        vert &= sb.punto((i as i64) << bits, &tablas) == su.punto(p.t0, &tablas);
        for j in 0..=64i64 {
            let local = j << (bits - 6);
            let a = sb.punto(((i as i64) << bits) + local.min((1 << bits) - 1), &tablas);
            let b = su.punto(p.t0 + ((local.min((1 << bits) - 1) * p.n + (1 << (bits - 1))) >> bits), &tablas);
            let d = (mm(a.x.0) - mm(b.x.0)).hypot(mm(a.y.0) - mm(b.y.0));
            lejos = lejos.max(d);
        }
    }
    vert &= sb.punto(sb.largo(), &tablas) == su.punto(largo, &tablas);
    println!("\n  3. Reloj de bits (cada pedazo dura 2^{bits} ticks; el pedazo = t >> {bits}): una vuelta del rectángulo, {} ticks", sb.largo());
    println!("     las puntas, iguales al reloj de µm bit a bit: {vert}; entre las dos, lo más lejos: {lejos:.4} mm (el tick de µm más cercano)");
    println!("     la velocidad: en µm sale pareja; en bits la pone la ejecución (el Ritmo de cada pedazo: n µm en 2^{bits} ticks)");

    // ── 4. El tiempo ───────────────────────────────────────────────────────────
    let lecturas = 4_000_000i64;
    let mut acum = 0i128;
    let medir = |nombre: &str, acum: &mut i128, f: &dyn Fn(i64) -> i128| {
        let ini = Instant::now();
        for k in 0..lecturas {
            *acum ^= f(black_box(k));
        }
        let ns = ini.elapsed().as_nanos() as f64 / lecturas as f64;
        println!("     {nombre:<52} {ns:>6.1} ns");
    };
    println!("\n  4. Tiempo por lectura (t salteado: k·7919):");
    medir("forma del rectángulo, hoy (busca el tramo, elige el tipo)", &mut acum, &|k| forma.punto(k * 7919 % largo, &tablas).x.0);
    medir("forma del rectángulo, secuencia µm (busca el pedazo)", &mut acum, &|k| su.punto(k * 7919 % largo, &tablas).x.0);
    medir("forma del rectángulo, secuencia bits (sin búsqueda)", &mut acum, &|k| sb.punto(k * 7919 % sb.largo(), &tablas).x.0);
    let sp = &secuencias[1];
    medir("perfil, hoy", &mut acum, &|k| perfil.z(k * 7919 % total).0);
    medir("perfil, secuencia µm", &mut acum, &|k| sp.punto(k * 7919 % total, &tablas).x.0);
    medir("el rectángulo entero en cubos, hoy (Forma → Perfil)", &mut acum, &|k| hoy.leer_carril_con(0, 0, k * 7919 % total, &datos)[2]);
    medir("el rectángulo entero en cubos, Secuencia → Secuencia", &mut acum, &|k| sec.leer_carril_con(0, 0, k * 7919 % total, &datos)[2]);
    // «¡Ñandú!» carril por carril, con t dentro del largo de cada trazo (en un bloque con un
    // solo contador, los trazos cortos ya terminaron en casi todos los ticks: no sirve para
    // comparar).
    println!("     «{palabra}», carril por carril (· punto, / recta, ) elipse):");
    for (k, z) in trazos.iter().enumerate() {
        let (fh, fs) = (&formas_l[k], &secuencias[2 + k]);
        let l = z.largo + 1;
        let tipos: String = fh.tramos.iter().map(|t| match t { Tramo::Recta { a, b, .. } if a == b => '·', Tramo::Recta { .. } => '/', _ => ')' }).collect();
        let ini = Instant::now();
        for i in 0..lecturas / 8 {
            acum ^= fh.punto(black_box(i * 7919 % l), &tablas).x.0;
        }
        let a = ini.elapsed().as_nanos() as f64 / (lecturas / 8) as f64;
        let ini = Instant::now();
        for i in 0..lecturas / 8 {
            acum ^= fs.punto(black_box(i * 7919 % l), &tablas).x.0;
        }
        let b = ini.elapsed().as_nanos() as f64 / (lecturas / 8) as f64;
        println!("     carril {k:>2} [{tipos:<4}] largo {:>6}: hoy {a:>5.1} ns · secuencia {b:>5.1} ns", z.largo);
    }
    println!("     [{}]", acum & 1);
}
