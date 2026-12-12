//! Experimento (2026-12-05): **el rectángulo redondeado en el tensor de cubos.**
//!
//! 1. En un carril de cubos (Forma → Perfil), contra el prototipo de canales: igual bit a bit.
//! 2. El programa escrito leyendo el carril de cubos, contra el CAM de hoy (los dos simulados con
//!    el intérprete).
//! 3. **El dado de verdad:** un bloque de 140 × 140 × 140 con el mismo rectángulo maquinado en sus
//!    6 caras, en un solo bloque de cubos: 6 carriles (Forma → Perfil → Dado), el mismo contador.
//! 4. El tiempo por lectura.
//!
//! Las medidas son en f64 (es un instrumento, como las pruebas).
//!
//!   cargo run --release -p cam-biblioteca --example codigo_w_cubos_rectangulo

use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::contorno::Contorno;
use cam_biblioteca::dxf::{leer, ItemDxf};
use cam_biblioteca::proceso::{generar_proceso, Proceso, PuntoCapa};
use cam_biblioteca::trayectoria::{recorrer, TipoMovimiento};
use funcion_mat::niveles::niveles;
use motor::q64::{Punto2, Punto3, Q64};
use tensor::canales::{perfil_contorno, DatosPuentes, Forma, Maquinado, Perfil, Tramo};
use tensor::cubos::{Bloque, Cubo, Datos, COLUMNAS};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}
/// Un crudo Q64 (lo que leen los cubos) en mm.
fn mm64(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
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

fn muestras(g: &str) -> Vec<(f64, f64, f64)> {
    let mut v = Vec::new();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        if m.tipo == TipoMovimiento::Rapido {
            return;
        }
        let k = (mm(m.longitud.0) / 0.01).ceil().max(1.0) as i64;
        for j in 0..=k {
            let q = m.tramo.evaluar(Q64::de_fraccion(j, k));
            v.push((mm(q.x.0), mm(q.y.0), mm(q.z.0)));
        }
    })
    .unwrap();
    v
}

fn largos_por_z(g: &str) -> Vec<(f64, f64)> {
    let mut h: HashMap<i64, f64> = HashMap::new();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        let (i, f) = (m.tramo.inicio(), m.tramo.fin());
        if m.tipo != TipoMovimiento::Rapido && i.z == f.z {
            *h.entry((mm(i.z.0) * 1000.0).round() as i64).or_default() += mm(m.longitud.0);
        }
    })
    .unwrap();
    let mut v: Vec<(f64, f64)> = h.into_iter().map(|(z, l)| (z as f64 / 1000.0, l)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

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

/// Una orientación del dado: el eje local i va al eje `eje[i]` con signo `signo[i]`.
fn orientar(eje: [u8; 3], signo: [i8; 3], p: [i128; 3]) -> [i128; 3] {
    let mut q = [0i128; 3];
    for i in 0..3 {
        q[eje[i] as usize] = if signo[i] > 0 { p[i] } else { -p[i] };
    }
    q
}

fn desorientar(eje: [u8; 3], signo: [i8; 3], q: [i128; 3]) -> [i128; 3] {
    let mut p = [0i128; 3];
    for i in 0..3 {
        let v = q[eje[i] as usize];
        p[i] = if signo[i] > 0 { v } else { -v };
    }
    p
}

fn main() {
    // ── El CAM de hoy ─────────────────────────────────────────────────────────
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
    let mut arranque: Option<(Punto3, Punto3)> = None;
    recorrer(g_cam.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        let (i, f) = (m.tramo.inicio(), m.tramo.fin());
        if arranque.is_none() && m.tipo != TipoMovimiento::Rapido && (i.x != f.x || i.y != f.y) {
            arranque = Some((i, f));
        }
    })
    .unwrap();
    let (ini, sig) = arranque.unwrap();

    // ── La carga: la forma (el rectángulo corrido 3 mm) y el perfil ────────────
    let q = |x: i64, y: i64| Punto2::de_enteros(x, y);
    let arco_t = ((13.0 * std::f64::consts::FRAC_PI_2) * 1000.0).round() as i64;
    let mut figs: Vec<(bool, Punto2, Punto2, Punto2, Q64)> = vec![
        (false, q(20, 7), q(100, 7), q(0, 0), Q64::CERO),
        (true, q(100, 7), q(113, 20), q(100, 20), -Q64::PI_2),
        (false, q(113, 20), q(113, 60), q(0, 0), Q64::CERO),
        (true, q(113, 60), q(100, 73), q(100, 60), Q64::CERO),
        (false, q(100, 73), q(20, 73), q(0, 0), Q64::CERO),
        (true, q(20, 73), q(7, 60), q(20, 60), Q64::PI_2),
        (false, q(7, 60), q(7, 20), q(0, 0), Q64::CERO),
        (true, q(7, 20), q(20, 7), q(20, 20), Q64::PI),
    ];
    let (rx, ry, vx, vy) = (mm(ini.x.0) - 60.0, mm(ini.y.0) - 40.0, mm(sig.x.0) - mm(ini.x.0), mm(sig.y.0) - mm(ini.y.0));
    let antihorario = rx * vy - ry * vx > 0.0;
    if !antihorario {
        figs.reverse();
        for f in figs.iter_mut() {
            std::mem::swap(&mut f.1, &mut f.2);
            if f.0 {
                f.4 = f.4 + Q64::PI_2;
            }
        }
    }
    let start = Punto2::new(ini.x, ini.y);
    let k0 = figs.iter().position(|f| f.1 == start).expect("el CAM arranca en una punta");
    figs.rotate_left(k0);
    let mut tramos = Vec::new();
    let mut t0 = 0i64;
    for &(es_arco, a, b, c, ang) in &figs {
        let n = if es_arco { arco_t } else { ((mm64(b.x.0) - mm64(a.x.0)).hypot(mm64(b.y.0) - mm64(a.y.0)) * 1000.0).round() as i64 };
        tramos.push(if es_arco { Tramo::Arco { c, r: Q64::de_entero(13), ang, barrido: if antihorario { Q64::PI_2 } else { -Q64::PI_2 }, t0, n } } else { Tramo::Recta { a, b, t0, n } });
        t0 += n;
    }
    let largo = t0;
    let lista: Vec<(Q64, Q64)> = niveles(Q64::CERO, Q64::de_fraccion(25, 2), Q64::de_entero(4), 0, Q64::CERO).collect();
    let puentes = DatosPuentes { n: 2, medio: 6000, arriba: Q64::de_entero(-10), bajada: Q64::MEDIO };
    let mut quiebres = vec![(0i64, Q64::CERO); 4096];
    let (nq, total) = perfil_contorno(&lista, Q64::de_fraccion(524, 10_000), largo, Some(puentes), &mut quiebres).unwrap();
    let quiebres = &quiebres[..nq];
    let forma = Forma { tramos: &tramos, largo, cerrada: true };
    let perfil = Perfil { quiebres };
    let m = Maquinado { forma, perfil, total };
    let formas = [forma];
    let perfiles = [perfil];
    let datos = Datos { puntos: &[], formas: &formas, perfiles: &perfiles, secuencias: &[], bits: &[] };

    println!("El rectángulo redondeado en el tensor de cubos (100 × 60 R10, MDF 12, fresa 6, 2 puentes)\n");

    // ── 1. Un carril de cubos contra el prototipo de canales ──────────────────
    let mut bl = Bloque::default();
    bl.poner(0, 0, 0, Cubo::forma(0));
    bl.poner(0, 0, 1, Cubo::perfil(0));
    for t in 0..=total {
        let a = m.punto(t, &[]);
        assert_eq!(bl.leer_carril_con(0, 0, t, &datos), [a.x.0, a.y.0, a.z.0], "t {t}");
    }
    println!("  1. Un carril de cubos (Forma → Perfil) contra el prototipo de canales:");
    println!("     {} ticks (el maquinado entero), todos iguales bit a bit", total + 1);

    // ── 2. El programa leyendo el carril de cubos, contra el CAM ──────────────
    let mut ts: Vec<i64> = quiebres.iter().map(|q| q.0).collect();
    for v in 0..=total / largo {
        for tr in &tramos {
            if let Tramo::Recta { t0, .. } | Tramo::Arco { t0, .. } = *tr {
                ts.push(v * largo + t0);
            }
        }
    }
    ts.push(total);
    ts.retain(|&t| t <= total);
    ts.sort_unstable();
    ts.dedup();
    let punto = |t: i64| bl.leer_carril_con(0, 0, t, &datos);
    let mut g = String::new();
    let p0 = punto(0);
    let _ = writeln!(g, "G0 Z5\nG0 X{:.4} Y{:.4}\nG1 Z{:.4} F200", mm64(p0[0]), mm64(p0[1]), mm64(p0[2]));
    let mut zp = p0[2];
    for w in ts.windows(2) {
        let (ta, tb) = (w[0], w[1]);
        let za = punto(ta)[2];
        if za != zp {
            let _ = writeln!(g, "G1 Z{:.4}", mm64(za));
        }
        let b = punto(tb);
        let zb = if quiebres.iter().filter(|q| q.0 == tb).count() > 1 { quiebres.iter().find(|q| q.0 == tb).unwrap().1 .0 } else { b[2] };
        let u = (ta + 1).rem_euclid(largo);
        match tramos.iter().find(|t| matches!(**t, Tramo::Arco { t0, n, .. } if u >= t0 && u < t0 + n)) {
            Some(Tramo::Arco { c, barrido, .. }) => {
                let a = punto(ta);
                let _ = writeln!(g, "{} X{:.4} Y{:.4} Z{:.4} I{:.4} J{:.4} F1000", if barrido.0 < 0 { "G2" } else { "G3" }, mm64(b[0]), mm64(b[1]), mm64(zb), mm64(c.x.0) - mm64(a[0]), mm64(c.y.0) - mm64(a[1]));
            }
            _ => {
                let _ = writeln!(g, "G1 X{:.4} Y{:.4} Z{:.4} F1000", mm64(b[0]), mm64(b[1]), mm64(zb));
            }
        }
        zp = zb;
    }
    let (sc, sn) = (muestras(&g_cam), muestras(&g));
    println!("\n  2. El programa leyendo el carril de cubos, contra el CAM de hoy (simulados con el intérprete):");
    println!("     del carril al CAM, lo más lejos: {:.4} mm; del CAM al carril: {:.4} mm", lejania(&sn, &sc), lejania(&sc, &sn));
    let (lc, ln) = (largos_por_z(&g_cam), largos_por_z(&g));
    for (z, l) in &lc {
        let otro = ln.iter().find(|(z2, _)| (z2 - z).abs() < 1e-6).map_or(0.0, |x| x.1);
        println!("     Z {z:>7.3}: CAM {l:>9.3}   cubos {otro:>9.3}");
    }

    // ── 3. El dado de verdad: las 6 caras de un bloque de 140 × 140 × 140 ──────
    let e = |v: i64| Q64::de_entero(v).0;
    let lado = e(140);
    let mitad = lado / 2;
    // El rectángulo está centrado en (60, 40) en sus coordenadas: se lo lleva al centro de la cara.
    let centro_dibujo = [e(60), e(40), 0];
    let caras: [(&str, [u8; 3], [i8; 3], [i128; 3]); 6] = [
        ("arriba  (+Z)", [0, 1, 2], [1, 1, 1], [mitad, mitad, lado]),
        ("abajo   (−Z)", [0, 1, 2], [1, -1, -1], [mitad, mitad, 0]),
        ("derecha (+X)", [1, 2, 0], [1, 1, 1], [lado, mitad, mitad]),
        ("izq.    (−X)", [1, 2, 0], [-1, 1, -1], [0, mitad, mitad]),
        ("fondo   (+Y)", [0, 2, 1], [-1, 1, 1], [mitad, lado, mitad]),
        ("frente  (−Y)", [0, 2, 1], [1, 1, -1], [mitad, 0, mitad]),
    ];
    let mut seis = Bloque::default();
    for (i, &(_, eje, signo, centro)) in caras.iter().enumerate() {
        let r = orientar(eje, signo, centro_dibujo);
        let apoyo = [centro[0] - r[0], centro[1] - r[1], centro[2] - r[2]];
        let (f, c) = (i / COLUMNAS, i % COLUMNAS);
        seis.poner(f, c, 0, Cubo::forma(0));
        seis.poner(f, c, 1, Cubo::perfil(0));
        seis.poner(f, c, 2, Cubo::dado(eje, signo, apoyo));
    }
    println!("\n  3. El mismo rectángulo en las 6 caras de un bloque de 140 × 140 × 140, en un solo bloque de cubos:");
    let mut todo = true;
    for (i, &(nombre, eje, signo, centro)) in caras.iter().enumerate() {
        let (f, c) = (i / COLUMNAS, i % COLUMNAS);
        let r = orientar(eje, signo, centro_dibujo);
        let apoyo = [centro[0] - r[0], centro[1] - r[1], centro[2] - r[2]];
        let (mut dentro, mut exacto, mut n) = (true, true, 0u64);
        let (mut pmin, mut pmax) = (i128::MAX, i128::MIN);
        for t in (0..=total).step_by(101) {
            let b = seis.leer_con(t, &datos)[f][c];
            let local = bl.leer_carril_con(0, 0, t, &datos);
            dentro &= b.iter().all(|&v| (0..=lado).contains(&v));
            exacto &= desorientar(eje, signo, [b[0] - apoyo[0], b[1] - apoyo[1], b[2] - apoyo[2]]) == local;
            let normal = eje[2] as usize;
            let prof = (b[normal] - centro[normal]) * signo[2] as i128;
            pmin = pmin.min(prof);
            pmax = pmax.max(prof);
            n += 1;
        }
        todo &= dentro && exacto;
        println!("     {nombre}: {n} puntos dentro de la pieza: {dentro} · profundidad de {} a {} mm · exacto bit a bit: {exacto}", mm64(pmin), mm64(pmax));
    }
    println!("     todo exacto: {todo}");

    // ── 4. El tiempo por lectura ──────────────────────────────────────────────
    let lecturas = 2_000_000i64;
    let mut acum = 0i128;
    let ini = Instant::now();
    for k in 0..lecturas {
        acum ^= m.punto(black_box(k * 3 % total), &[]).x.0;
    }
    let canal = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let ini = Instant::now();
    for k in 0..lecturas {
        acum ^= bl.leer_carril_con(0, 0, black_box(k * 3 % total), &datos)[0];
    }
    let un_carril = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let ini = Instant::now();
    for k in 0..lecturas {
        let s = seis.leer_con(black_box(k * 3 % total), &datos);
        acum ^= s[0][0][0] ^ s[1][1][2];
    }
    let seis_t = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    // Lo compartido: las 6 caras hacen Forma → Perfil iguales; se calcula una vez por tick.
    let comp = seis.compartir();
    let mut iguales_comp = true;
    for t in (0..=total).step_by(101) {
        iguales_comp &= seis.leer_compartido(&comp, t, &datos) == seis.leer_con(t, &datos);
    }
    let ini = Instant::now();
    for k in 0..lecturas {
        let s = seis.leer_compartido(&comp, black_box(k * 3 % total), &datos);
        acum ^= s.iter().flatten().flatten().fold(0, |a, &v| a ^ v);
    }
    let seis_comp = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let ini = Instant::now();
    for k in 0..lecturas {
        let s = seis.leer_con(black_box(k * 3 % total), &datos);
        acum ^= s.iter().flatten().flatten().fold(0, |a, &v| a ^ v);
    }
    let seis_todo = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    println!("\n  4. Tiempo por lectura (contador seguido): canales {canal:.1} ns · cubos, un carril {un_carril:.1} ns · cubos, las 6 caras {seis_t:.1} ns  [{}]", acum & 1);
    println!("     lo compartido ({:?} grupos y carriles en el mayor): las 6 caras {seis_todo:.1} ns → {seis_comp:.1} ns, iguales bit a bit: {iguales_comp}", comp.resumen());
    println!("     programa: CAM {} líneas · cubos {} líneas", g_cam.lines().count(), g.lines().count());
}
