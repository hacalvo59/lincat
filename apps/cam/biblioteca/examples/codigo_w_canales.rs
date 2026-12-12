//! Prototipo del código W con **canales sobre un contador único** (`tensor::canales`):
//! Maquinado(t) = ( Forma(t mod L), Perfil(t) ). El mismo rectángulo redondeado del ejemplo
//! `codigo_w_contorno`, construido así y comparado con el CAM de hoy, los dos simulados con el
//! intérprete. Y una variante del arco: evaluado contra leído de una tabla.
//!
//! Las medidas son en f64 (es un instrumento, como las pruebas).
//!
//!   cargo run --release -p cam-biblioteca --example codigo_w_canales

use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::contorno::Contorno;
use cam_biblioteca::dxf::{leer, ItemDxf};
use cam_biblioteca::proceso::{generar_proceso, Proceso, PuntoCapa};
use cam_biblioteca::trayectoria::{recorrer, TipoMovimiento};
use funcion_mat::niveles::niveles;
use funcion_mat::tornillo::tamano;
use motor::q64::{Punto2, Punto3, Q64};
use tensor::canales::{perfil_contorno, DatosPuentes, Forma, Maquinado, Perfil, Tramo};
use std::collections::HashMap;
use std::fmt::Write as _;

fn mm(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}
fn mm64(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

fn dibujo() -> String {
    let mut t = String::from("  0\nSECTION\n  2\nENTITIES\n");
    for (a, b) in [((20, 10), (100, 10)), ((110, 20), (110, 60)), ((100, 70), (20, 70)), ((10, 60), (10, 20))] {
        t += &format!("  0\nLINE\n  8\nCORTE\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
    }
    for (c, a0, a1) in [((100, 20), 270, 360), ((100, 60), 0, 90), ((20, 60), 90, 180), ((20, 20), 180, 270)] {
        t += &format!("  0\nARC\n  8\nCORTE\n 10\n{}\n 20\n{}\n 40\n10\n 50\n{}\n 51\n{}\n", c.0, c.1, a0, a1);
    }
    t + "  0\nENDSEC\n  0\nEOF\n"
}

const PROCESO: &str = "material.nombre = MDF\nmaterial.largo = 120\nmaterial.ancho = 80\nmaterial.espesor = 12\n\
setup.origen = esquina\nsetup.z_seguro = 5\nsetup.sobrepasada = 0.5\n\
[operacion]\nnombre = contorno\ntipo = exterior\ncapa = CORTE\nherramienta = 1\nprofundidad = pasante\n\
sentido = concordante\npuentes = 2\ncontorno.paso_z = 4\n";

/// Los movimientos de corte de un programa, como puntos cada 0,01 mm (x, y, z).
fn muestras(g: &str) -> Vec<(f64, f64, f64)> {
    let mut v = Vec::new();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        if m.tipo == TipoMovimiento::Rapido {
            return;
        }
        let k = (mm(m.longitud) / 0.01).ceil().max(1.0) as i64;
        for j in 0..=k {
            let q = m.tramo.evaluar(Q64::de_fraccion(j, k));
            v.push((mm(q.x), mm(q.y), mm(q.z)));
        }
    })
    .unwrap();
    v
}

/// Largos de corte horizontal a cada Z (redondeada a µm).
fn largos_por_z(g: &str) -> Vec<(f64, f64)> {
    let mut h: HashMap<i64, f64> = HashMap::new();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        let (i, f) = (m.tramo.inicio(), m.tramo.fin());
        if m.tipo != TipoMovimiento::Rapido && i.z == f.z {
            *h.entry((mm(i.z) * 1000.0).round() as i64).or_default() += mm(m.longitud);
        }
    })
    .unwrap();
    let mut v: Vec<(f64, f64)> = h.into_iter().map(|(z, l)| (z as f64 / 1000.0, l)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// La distancia más grande de un punto de `a` al punto más cercano de `b` (con una grilla).
fn lejania(a: &[(f64, f64, f64)], b: &[(f64, f64, f64)]) -> f64 {
    let celda = |p: &(f64, f64, f64)| ((p.0 * 2.0).floor() as i64, (p.1 * 2.0).floor() as i64, (p.2 * 2.0).floor() as i64);
    let mut g: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in b.iter().enumerate() {
        g.entry(celda(p)).or_default().push(i);
    }
    a.iter()
        .map(|p| {
            let (cx, cy, cz) = celda(p);
            let mut mejor = f64::MAX;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(l) = g.get(&(cx + dx, cy + dy, cz + dz)) {
                            for &i in l {
                                let q = b[i];
                                mejor = mejor.min(((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2) + (p.2 - q.2).powi(2)).sqrt());
                            }
                        }
                    }
                }
            }
            mejor
        })
        .fold(0.0, f64::max)
}

fn main() {
    // ── El CAM de hoy ────────────────────────────────────────────────────────
    let (mut e, mut p) = (Vec::new(), Vec::new());
    leer(dibujo().as_bytes(), |i| match i {
        ItemDxf::Figura(f) => e.push(f),
        ItemDxf::Punto { p: q, capa, .. } => p.push(PuntoCapa { p: q, capa }),
    })
    .unwrap();
    let pr = Proceso::leer(PROCESO.as_bytes()).unwrap();
    let mut cs = vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
    let mut g_cam = String::new();
    generar_proceso(&mut e, &mut cs, &mut p, &pr, &Biblioteca::de_fabrica(), 4, |l| g_cam.push_str(std::str::from_utf8(l).unwrap())).unwrap();
    // Dónde arranca y hacia dónde va: el primer corte horizontal.
    let mut arranque: Option<(Punto3, Punto3)> = None;
    recorrer(g_cam.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        let (i, f) = (m.tramo.inicio(), m.tramo.fin());
        if arranque.is_none() && m.tipo != TipoMovimiento::Rapido && (i.x != f.x || i.y != f.y) {
            arranque = Some((i, f));
        }
    })
    .unwrap();
    let (ini, sig) = arranque.unwrap();

    // ── La Forma: el rectángulo corrido 3 mm, desde donde arranca el CAM ──────
    // Antihorario desde (20, 7); si el CAM va al revés, se invierte.
    let q = |x: i64, y: i64| Punto2::de_enteros(x, y);
    let arco_t = ((13.0 * std::f64::consts::FRAC_PI_2) * 1000.0).round() as i64;
    type Fig = (bool, Punto2, Punto2, Punto2, Q64); // (es arco, desde, hasta, centro, ángulo de partida)
    let mut figs: Vec<Fig> = vec![
        (false, q(20, 7), q(100, 7), q(0, 0), Q64::CERO),
        (true, q(100, 7), q(113, 20), q(100, 20), -Q64::PI_2),
        (false, q(113, 20), q(113, 60), q(0, 0), Q64::CERO),
        (true, q(113, 60), q(100, 73), q(100, 60), Q64::CERO),
        (false, q(100, 73), q(20, 73), q(0, 0), Q64::CERO),
        (true, q(20, 73), q(7, 60), q(20, 60), Q64::PI_2),
        (false, q(7, 60), q(7, 20), q(0, 0), Q64::CERO),
        (true, q(7, 20), q(20, 7), q(20, 20), Q64::PI),
    ];
    // El sentido: el producto vectorial entre (arranque − centro del rectángulo) y el avance.
    let (rx, ry, vx, vy) = (mm(ini.x) - 60.0, mm(ini.y) - 40.0, mm(sig.x) - mm(ini.x), mm(sig.y) - mm(ini.y));
    let antihorario = rx * vy - ry * vx > 0.0;
    let start = Punto2::new(ini.x, ini.y);
    if !antihorario {
        figs.reverse();
        for f in figs.iter_mut() {
            let (a, b) = (f.1, f.2);
            f.1 = b;
            f.2 = a;
            if f.0 {
                f.4 = f.4 + Q64::PI_2; // el arco al revés arranca donde terminaba
            }
        }
    }
    // Rotar para que la primera figura empiece en el arranque (el CAM arranca en una punta).
    let k0 = figs.iter().position(|f| f.1 == start).expect("el CAM arranca en una punta del camino");
    figs.rotate_left(k0);
    let mut tramos = Vec::new();
    let mut tramos_tabla = Vec::new();
    let bits = 17u8;
    let n_vuelta = 1i64 << bits;
    let mut t0 = 0i64;
    for &(es_arco, a, b, c, ang) in &figs {
        let n = if es_arco { arco_t } else { ((mm64(b.x) - mm64(a.x)).hypot(mm64(b.y) - mm64(a.y)) * 1000.0).round() as i64 };
        if es_arco {
            let barrido = if antihorario { Q64::PI_2 } else { -Q64::PI_2 };
            tramos.push(Tramo::Arco { c, r: Q64::de_entero(13), ang, barrido, t0, n });
            let inicio = ((mm64(ang) / std::f64::consts::TAU).rem_euclid(1.0) * n_vuelta as f64).round() as i64;
            let pasos = if antihorario { n_vuelta / 4 } else { -n_vuelta / 4 };
            tramos_tabla.push(Tramo::ArcoTabla { c, tabla: 0, bits, inicio, pasos, fin: b, t0, n });
        } else {
            tramos.push(Tramo::Recta { a, b, t0, n });
            tramos_tabla.push(Tramo::Recta { a, b, t0, n });
        }
        t0 += n;
    }
    let largo = t0;
    let mut tabla = vec![Punto2::ORIGEN; n_vuelta as usize];
    tamano(Q64::de_entero(13), bits, &mut tabla).unwrap();
    let tablas: [&[Punto2]; 1] = [&tabla];

    // ── El Perfil: la función de carga, con los mismos niveles, rampa y puentes ──
    let lista: Vec<(Q64, Q64)> = niveles(Q64::CERO, Q64::de_fraccion(25, 2), Q64::de_entero(4), 0, Q64::CERO).collect();
    let puentes = DatosPuentes { n: 2, medio: 6000, arriba: Q64::de_entero(-10), bajada: Q64::MEDIO };
    let mut quiebres = vec![(0i64, Q64::CERO); 4096];
    let (nq, total) = perfil_contorno(&lista, Q64::de_fraccion(524, 10_000), largo, Some(puentes), &mut quiebres).unwrap();
    let quiebres = &quiebres[..nq];
    let m = Maquinado { forma: Forma { tramos: &tramos, largo, cerrada: true }, perfil: Perfil { quiebres }, total };
    let m_tabla = Maquinado { forma: Forma { tramos: &tramos_tabla, largo, cerrada: true }, perfil: Perfil { quiebres }, total };

    // ── La salida: el programa leyendo el maquinado ───────────────────────────
    // Los t donde algo cambia: los bordes de los tramos (en cada vuelta) y los quiebres.
    let mut ts: Vec<i64> = quiebres.iter().map(|q| q.0).collect();
    for v in 0..=total / largo {
        for tr in &tramos {
            let t0 = tr.inicio_t();
            ts.push(v * largo + t0);
        }
    }
    ts.push(total);
    ts.retain(|&t| t <= total);
    ts.sort_unstable();
    ts.dedup();
    let mut g = String::new();
    let p0 = m.punto(0, &tablas);
    let _ = writeln!(g, "G0 Z5\nG0 X{:.4} Y{:.4}\nG1 Z{:.4} F200", mm64(p0.x), mm64(p0.y), mm64(p0.z));
    let mut zp = p0.z;
    for w in ts.windows(2) {
        let (ta, tb) = (w[0], w[1]);
        // Un salto en el perfil en ta (dos quiebres en el mismo t): vertical.
        let za = m.punto(ta, &tablas).z;
        if za != zp {
            let _ = writeln!(g, "G1 Z{:.4}", mm64(za));
        }
        let b = m.punto(tb, &tablas);
        // El z que llega al final de este pedazo (si en tb hay un salto, el de antes).
        let zb = if quiebres.iter().filter(|q| q.0 == tb).count() > 1 { quiebres.iter().find(|q| q.0 == tb).unwrap().1 } else { b.z };
        let u = (ta + 1).rem_euclid(largo);
        let es_arco = tramos.iter().find(|t| match **t {
            Tramo::Arco { t0, n, .. } => u >= t0 && u < t0 + n,
            _ => false,
        });
        match es_arco {
            Some(Tramo::Arco { c, barrido, .. }) => {
                let a = m.punto(ta, &tablas);
                let _ = writeln!(g, "{} X{:.4} Y{:.4} Z{:.4} I{:.4} J{:.4} F1000", if barrido.0 < 0 { "G2" } else { "G3" }, mm64(b.x), mm64(b.y), mm64(zb), mm64(c.x) - mm64(a.x), mm64(c.y) - mm64(a.y));
            }
            _ => {
                let _ = writeln!(g, "G1 X{:.4} Y{:.4} Z{:.4} F1000", mm64(b.x), mm64(b.y), mm64(zb));
            }
        }
        zp = zb;
    }

    // ── Tiempo del armado: carga del perfil + lectura de las puntas + escritura ──
    let n_rep = 300;
    let ini = std::time::Instant::now();
    let mut largo_total = 0usize;
    for _ in 0..n_rep {
        let mut qq = [(0i64, Q64::CERO); 512];
        let (nq2, total2) = perfil_contorno(&lista, Q64::de_fraccion(524, 10_000), largo, Some(puentes), &mut qq).unwrap();
        let mm2 = Maquinado { forma: Forma { tramos: &tramos, largo, cerrada: true }, perfil: Perfil { quiebres: &qq[..nq2] }, total: total2 };
        // Las puntas: los bordes de los tramos y los quiebres, en orden (sin pedir memoria).
        let mut ts2 = [0i64; 1024];
        let mut nt = 0;
        for q in &qq[..nq2] {
            ts2[nt] = q.0;
            nt += 1;
        }
        for v in 0..=total2 / largo {
            for tr in &tramos {
                if let Tramo::Recta { t0, .. } | Tramo::Arco { t0, .. } = *tr {
                    if v * largo + t0 <= total2 {
                        ts2[nt] = v * largo + t0;
                        nt += 1;
                    }
                }
            }
        }
        let ts2 = &mut ts2[..nt];
        ts2.sort_unstable();
        let mut texto = String::with_capacity(4096);
        for &t in ts2.iter() {
            let pt = mm2.punto(t, &tablas);
            let _ = writeln!(texto, "G1 X{:.4} Y{:.4} Z{:.4}", mm64(pt.x), mm64(pt.y), mm64(pt.z));
        }
        largo_total += texto.len();
    }
    let armado = ini.elapsed().as_micros() as f64 / n_rep as f64;

    // ── Comparación ───────────────────────────────────────────────────────────
    let (sc, sn) = (muestras(&g_cam), muestras(&g));
    let ida = lejania(&sn, &sc);
    let vuelta = lejania(&sc, &sn);
    println!("Prototipo: Maquinado(t) = ( Forma(t mod L), Perfil(t) ) — rectángulo 100 × 60 R10, MDF 12, fresa 6\n");
    println!("  Forma: {} tramos, L = {largo} ticks.  Perfil: {nq} quiebres.  Contador: de 0 a {total}", tramos.len());
    println!("  (un solo maquinado: {} vueltas de la forma con el perfil bajando; nada afuera)", (total + largo - 1) / largo);
    println!("\n  Contra el CAM de hoy (los dos simulados con el intérprete, puntos cada 0,01 mm):");
    println!("    del prototipo al CAM, lo más lejos: {ida:.4} mm;  del CAM al prototipo: {vuelta:.4} mm");
    println!("    largos de corte horizontal por Z (mm):");
    let (lc, ln) = (largos_por_z(&g_cam), largos_por_z(&g));
    for (z, l) in &lc {
        let otro = ln.iter().find(|(z2, _)| (z2 - z).abs() < 1e-6).map_or(0.0, |x| x.1);
        println!("      Z {z:>7.3}: CAM {l:>9.3}   prototipo {otro:>9.3}");
    }
    println!("    programa: CAM {} líneas, prototipo {} líneas", g_cam.lines().count(), g.lines().count());
    println!("\n  Armado (sin el offset, que es común): prototipo {armado:.1} µs por maquinado  [{largo_total}]");

    // ── Variante del arco: evaluado contra tabla ──────────────────────────────
    let mut dif = 0f64;
    let t_ev = std::time::Instant::now();
    let mut acum = 0i128;
    for t in (0..=total).step_by(7) {
        acum ^= m.punto(t, &tablas).x.0;
    }
    let t_ev = t_ev.elapsed();
    let t_ta = std::time::Instant::now();
    for t in (0..=total).step_by(7) {
        acum ^= m_tabla.punto(t, &tablas).x.0;
    }
    let t_ta = t_ta.elapsed();
    for t in (0..=total).step_by(7) {
        let (a, b) = (m.punto(t, &tablas), m_tabla.punto(t, &tablas));
        dif = dif.max((mm64(a.x) - mm64(b.x)).abs()).max((mm64(a.y) - mm64(b.y)).abs());
    }
    let lecturas = total / 7 + 1;
    println!("\n  Variante del arco (todas las lecturas cada 7 ticks, {lecturas} lecturas):");
    println!("    evaluado (seno y coseno): {:.1} ns por lectura", t_ev.as_nanos() as f64 / lecturas as f64);
    println!("    tabla de 2^{bits} puntos (cargada una vez): {:.1} ns por lectura", t_ta.as_nanos() as f64 / lecturas as f64);
    println!("    la mayor diferencia entre las dos: {:.2} µm  [{acum}]", dif * 1000.0);
}
