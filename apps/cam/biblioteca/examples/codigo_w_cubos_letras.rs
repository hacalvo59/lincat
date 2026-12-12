//! Experimento (2026-12-05): **la fuente vectorial propia en el tensor de cubos.**
//!
//! La fuente de RustGraph ya está escrita como un código: cada letra es un texto corto de trazos
//! (`M` mover, `L` recta, `A` arco de elipse, `D` punto). La carga «glifo → forma» (id GLIFO,
//! `tensor::glifos`) toma esos comandos tal cual (`texto::comandos_caracter`, los arcos como
//! arcos) y arma una Forma por trazo continuo, con rectas y elipses en Q64. Un carril de cubos
//! por trazo: Forma → Perfil → Dado, en la cara del frente de un bloque de 140 × 140 × 140.
//!
//! 1. Exactitud: cada tick sobre su curva (contra la elipse calculada aparte), las puntas
//!    pegadas, todo dentro de la pieza y a la profundidad pedida.
//! 2. Contra la pantalla: lo que dibuja la fuente (sus arcos pasados a rectas de 12°) y lo que
//!    leen los cubos (la elipse): la diferencia es la cuerda de la pantalla. A 10 mm no se ve; a
//!    100 mm, en la madera, sí.
//! 3. El programa de grabado leyendo los cubos (rectas G1; arcos de círculo G2/G3; elipses en
//!    cuerdas de 0,001 mm; los puntos, una bajada), simulado con el intérprete.
//! 4. El tiempo por lectura, y una imagen: arriba la fuente en pantalla, abajo lo que leen los
//!    cubos en la cara del bloque.
//!
//! Escala: 1/32 mm por subunidad de la fuente (mayúscula de 10 mm): correr 27 bits, exacto.
//! Las medidas son en f64 (es un instrumento, como las pruebas).
//!
//!   cargo run --release -p cam-biblioteca --example codigo_w_cubos_letras
//!   PALABRA=LINCAT cargo run --release -p cam-biblioteca --example codigo_w_cubos_letras

use cam_biblioteca::trayectoria::{recorrer, TipoMovimiento};
use motor::q64::{Punto2, Punto3, Q64};
use rustgraph_render::{Rgb, Surface};
use tensor::canales::{cargar_octavo, Forma, Perfil, Tramo, OCTAVO};
use tensor::cubos::{Bloque, Cubo, Datos, COLUMNAS, FILAS};
use tensor::glifos::{CargaGlifos, Trazo};
use rustgraph_texto::{comandos_caracter, dibujar_texto_con, trazos_caracter, Fuente};
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

const CORRER: u32 = 27;
const BASE: i64 = 400;

/// Un crudo Q64 (lo que leen los cubos) en mm, para mostrar.
fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

/// La cara del frente (−Y): el eje local x va a X, el y a Z y el z a −Y.
const EJE: [u8; 3] = [0, 2, 1];
const SIGNO: [i8; 3] = [1, 1, -1];

fn desorientar(q: [i128; 3]) -> [i128; 3] {
    let mut p = [0i128; 3];
    for i in 0..3 {
        let v = q[EJE[i] as usize];
        p[i] = if SIGNO[i] > 0 { v } else { -v };
    }
    p
}

fn dist_segmento(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (vx, vy, wx, wy) = (b.0 - a.0, b.1 - a.1, p.0 - a.0, p.1 - a.1);
    let l2 = vx * vx + vy * vy;
    let t = if l2 == 0.0 { 0.0 } else { ((wx * vx + wy * vy) / l2).clamp(0.0, 1.0) };
    (p.0 - a.0 - vx * t).hypot(p.1 - a.1 - vy * t)
}

fn main() {
    let palabra = std::env::var("PALABRA").unwrap_or_else(|_| "¡Ñandú!".into());
    let f = Fuente::NORMAL;

    // ── La carga «glifo → forma» ───────────────────────────────────────────────
    // La tabla de un octavo de vuelta (721 casillas de 1/16 de grado), cargada una vez.
    let mut octavo = vec![Punto2::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut octavo).unwrap();
    let tablas: [&[Punto2]; 1] = [&octavo];
    let mut buf_tramos = vec![Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 }; 512];
    let mut buf_trazos = vec![Trazo::default(); FILAS * COLUMNAS];
    // Los trazos de pantalla (los arcos ya en rectas de 12°), para comparar.
    let mut pantalla: Vec<((f64, f64), (f64, f64))> = Vec::new();
    let mut puntos_pantalla = 0usize;
    let (tramos, trazos, ancho_sub) = {
        let mut c = CargaGlifos::nueva(&mut buf_tramos, &mut buf_trazos, &octavo, 0, CORRER, BASE);
        let mut pluma = 0i64;
        for ch in palabra.chars() {
            c.letra(pluma);
            let avance = comandos_caracter(ch, |cmd, v| c.comando(cmd, v));
            let p = pluma;
            let a_mm = |x: i32, y: i32| ((x as i64 + p) as f64 / 32.0, (BASE - y as i64) as f64 / 32.0);
            trazos_caracter(ch, |x0, y0, x1, y1| pantalla.push((a_mm(x0, y0), a_mm(x1, y1))), |_, _, _| puntos_pantalla += 1);
            pluma += avance as i64 + f.espaciado as i64;
        }
        let (t, z) = c.hecho().expect("la palabra entra en un bloque");
        (t.to_vec(), z.to_vec(), pluma - f.espaciado as i64)
    };
    let formas: Vec<Forma> = trazos.iter().map(|z| Forma { tramos: &tramos[z.ini..z.ini + z.n], largo: z.largo, cerrada: false }).collect();
    let prof = Q64::de_entero(-1);
    let quiebres = [(0i64, prof)];
    let perfiles = [Perfil { quiebres: &quiebres }];
    let datos = Datos { puntos: &tablas, formas: &formas, perfiles: &perfiles, secuencias: &[], bits: &[] };
    let elipses = tramos.iter().filter(|t| matches!(t, Tramo::ElipseTabla { .. })).count();
    let circulos = tramos.iter().filter(|t| matches!(t, Tramo::ElipseTabla { rx, ry, .. } if rx == ry)).count();
    // Para comparar: las mismas elipses calculando seno y coseno en cada lectura.
    let rad = |v: i64| Q64::PI.mul_div(Q64(v as i128), Q64(2880));
    let tramos_sc: Vec<Tramo> = tramos
        .iter()
        .map(|t| match *t {
            Tramo::ElipseTabla { c, rx, ry, a0, barrido, t0, n, .. } => Tramo::Elipse { c, rx, ry, ang: rad(a0), barrido: rad(barrido), t0, n },
            otro => otro,
        })
        .collect();
    let formas_sc: Vec<Forma> = trazos.iter().map(|z| Forma { tramos: &tramos_sc[z.ini..z.ini + z.n], largo: z.largo, cerrada: false }).collect();
    let datos_sc = Datos { puntos: &tablas, formas: &formas_sc, perfiles: &perfiles, secuencias: &[], bits: &[] };

    let e = |v: i64| Q64::de_entero(v).0;
    // Las letras van en unidades de la fuente corridas CORRER bits sobre Q32: en Q64, 32 más.
    let apoyo = [e(70) - ((ancho_sub as i128) << (CORRER + 32)) / 2, 0, e(65)];
    let mut bl = Bloque::default();
    for k in 0..formas.len() {
        let (fi, co) = (k / COLUMNAS, k % COLUMNAS);
        bl.poner(fi, co, 0, Cubo::forma(k as u8));
        bl.poner(fi, co, 1, Cubo::perfil(0));
        bl.poner(fi, co, 2, Cubo::dado(EJE, SIGNO, apoyo));
    }
    let leer = |k: usize, t: i64| bl.leer_carril_con(k / COLUMNAS, k % COLUMNAS, t, &datos);
    let local = |k: usize, t: i64| {
        let b = leer(k, t);
        desorientar([b[0] - apoyo[0], b[1] - apoyo[1], b[2] - apoyo[2]])
    };

    println!("La fuente vectorial propia en el tensor de cubos: «{palabra}»");
    println!(
        "  {} letras → {} tramos ({} rectas, {} arcos de elipse —{} de círculo—, {} puntos) en {} trazos continuos = {} carriles (Forma → Perfil → Dado)\n",
        palabra.chars().count(),
        tramos.len(),
        tramos.len() - elipses - trazos.iter().filter(|z| z.punto).count(),
        elipses,
        circulos,
        trazos.iter().filter(|z| z.punto).count(),
        trazos.len(),
        trazos.len()
    );

    // ── 1. Exactitud ──────────────────────────────────────────────────────────
    let (mut dentro, mut a_prof) = (true, true);
    let (mut peor_recta, mut peor_elipse, mut peor_pegado) = (0.0f64, 0.0f64, 0i128);
    let mut leidos = 0u64;
    for (k, z) in trazos.iter().enumerate() {
        for t in 0..=z.largo {
            let b = leer(k, t);
            dentro &= b.iter().all(|&v| (0..=e(140)).contains(&v));
            let p = local(k, t);
            a_prof &= p[2] == prof.0;
            leidos += 1;
            let tr = formas[k].tramos.iter().rev().find(|x| x.inicio_t() <= t).unwrap();
            let u = ((t - tr.inicio_t()) as f64 / tr.largo_t().max(1) as f64).min(1.0);
            let (px, py) = (mm(p[0]), mm(p[1]));
            match *tr {
                Tramo::Recta { a, b, .. } => peor_recta = peor_recta.max(dist_segmento((px, py), (mm(a.x.0), mm(a.y.0)), (mm(b.x.0), mm(b.y.0)))),
                Tramo::ElipseTabla { c, rx, ry, a0, barrido, .. } => {
                    let a = (a0 as f64 + barrido as f64 * u) * std::f64::consts::PI / 2880.0;
                    let (ex, ey) = (mm(c.x.0) + mm(rx.0) * a.cos(), mm(c.y.0) + mm(ry.0) * a.sin());
                    peor_elipse = peor_elipse.max((px - ex).hypot(py - ey));
                }
                _ => unreachable!(),
            }
        }
        // Las puntas: donde termina un tramo arranca el siguiente.
        for w in formas[k].tramos.windows(2) {
            let (a, b) = (local(k, w[0].inicio_t() + w[0].largo_t()), local(k, w[1].inicio_t()));
            peor_pegado = peor_pegado.max((a[0] - b[0]).abs().max((a[1] - b[1]).abs()));
        }
    }
    println!("  1. En la cara del frente de un bloque de 140 × 140 × 140 ({leidos} ticks, todos leídos):");
    println!("     sobre su recta, lo más lejos: {peor_recta:.2e} mm · sobre su elipse (calculada aparte): {peor_elipse:.2e} mm");
    println!("     las puntas entre tramos, lo más separadas: {peor_pegado} × 2⁻⁶⁴ mm");
    println!("     dentro de la pieza: {dentro} · a 1 mm de profundidad, hacia adentro: {a_prof}");

    // ── 2. Contra la pantalla ──────────────────────────────────────────────────
    let mut cuerda = 0.0f64;
    for (k, z) in trazos.iter().enumerate() {
        if z.punto {
            continue;
        }
        for t in (0..=z.largo).step_by(5) {
            let p = local(k, t);
            let q = (mm(p[0]), mm(p[1]));
            let d = pantalla.iter().map(|s| dist_segmento(q, s.0, s.1)).fold(f64::MAX, f64::min);
            cuerda = cuerda.max(d);
        }
    }
    println!("\n  2. Contra la pantalla (la fuente pasa sus arcos a rectas de 12°; los cubos leen la elipse):");
    println!("     {} trazos de pantalla + {} puntos; lo más lejos entre los dos: {:.4} mm con la mayúscula de 10 mm", pantalla.len(), puntos_pantalla, cuerda);
    println!("     con letras de 100 mm (la misma carga, 10 veces): {:.3} mm en la madera — por eso el arco va como arco", cuerda * 10.0);

    // ── 3. El programa de grabado, leyendo los cubos ───────────────────────────
    let tol = 0.001f64;
    let mut g = String::from("G0 Z5\n");
    for (k, z) in trazos.iter().enumerate() {
        let p0 = local(k, 0);
        let _ = writeln!(g, "G0 X{:.4} Y{:.4}\nG1 Z{:.4} F200", mm(p0[0]), mm(p0[1]), mm(p0[2]));
        if !z.punto {
            for tr in formas[k].tramos {
                let (t0, n) = (tr.inicio_t(), tr.largo_t());
                match *tr {
                    Tramo::ElipseTabla { c, rx, ry, barrido, .. } if rx == ry => {
                        let (a, b) = (local(k, t0), local(k, t0 + n));
                        let _ = writeln!(g, "{} X{:.4} Y{:.4} I{:.4} J{:.4} F800", if barrido < 0 { "G2" } else { "G3" }, mm(b[0]), mm(b[1]), mm(c.x.0) - mm(a[0]), mm(c.y.0) - mm(a[1]));
                    }
                    Tramo::ElipseTabla { rx, ry, barrido, .. } => {
                        // Cuerdas con flecha ≤ tol sobre el radio mayor (en la escritura).
                        let r = mm(rx.0).max(mm(ry.0));
                        let paso = 2.0 * (2.0 * tol / r).sqrt();
                        let cuantas = (((barrido as f64).abs() * std::f64::consts::PI / 2880.0 / paso).ceil() as i64).max(1);
                        for j in 1..=cuantas {
                            let p = local(k, t0 + n * j / cuantas);
                            let _ = writeln!(g, "G1 X{:.4} Y{:.4} F800", mm(p[0]), mm(p[1]));
                        }
                    }
                    _ => {
                        let p = local(k, t0 + n);
                        let _ = writeln!(g, "G1 X{:.4} Y{:.4} F800", mm(p[0]), mm(p[1]));
                    }
                }
            }
        }
        g += "G0 Z5\n";
    }
    let (mut corte, mut fuera, mut bajadas) = (0.0, 0usize, 0usize);
    let mut muestras: Vec<(f64, f64)> = Vec::new();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        let (i, fi) = (m.tramo.inicio(), m.tramo.fin());
        if m.tipo == TipoMovimiento::Rapido {
            return;
        }
        if i.z == fi.z {
            corte += mm(m.longitud.0);
            fuera += (i.z != prof) as usize;
            let kk = (mm(m.longitud.0) / 0.01).ceil().max(1.0) as i64;
            for j in 0..=kk {
                let q = m.tramo.evaluar(Q64::de_fraccion(j, kk));
                muestras.push((mm(q.x.0), mm(q.y.0)));
            }
        } else {
            bajadas += 1;
        }
    })
    .unwrap();
    // El largo verdadero: las rectas y las elipses (por cuerdas finas).
    let mut verdadero = 0.0;
    for tr in &tramos {
        match *tr {
            Tramo::Recta { a, b, .. } => verdadero += (mm(b.x.0) - mm(a.x.0)).hypot(mm(b.y.0) - mm(a.y.0)),
            Tramo::ElipseTabla { rx, ry, a0, barrido, .. } => {
                let m = 20_000;
                let (ang, bar) = (a0 as f64 * std::f64::consts::PI / 2880.0, barrido as f64 * std::f64::consts::PI / 2880.0);
                for j in 0..m {
                    let (a0, a1) = (ang + bar * j as f64 / m as f64, ang + bar * (j + 1) as f64 / m as f64);
                    verdadero += (mm(rx.0) * (a1.cos() - a0.cos())).hypot(mm(ry.0) * (a1.sin() - a0.sin()));
                }
            }
            _ => {}
        }
    }
    // Del programa simulado a lo que leen los cubos: lo más lejos.
    let mut leidas: Vec<(f64, f64)> = Vec::new();
    for (k, z) in trazos.iter().enumerate() {
        for t in (0..=z.largo).step_by(2) {
            let p = local(k, t);
            leidas.push((mm(p[0]), mm(p[1])));
        }
    }
    let celda = |p: &(f64, f64)| ((p.0 * 4.0).floor() as i64, (p.1 * 4.0).floor() as i64);
    let mut grilla: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, p) in leidas.iter().enumerate() {
        grilla.entry(celda(p)).or_default().push(i);
    }
    let mut lejos = 0.0f64;
    for p in &muestras {
        let (cx, cy) = celda(p);
        let mut mejor = f64::MAX;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &i in grilla.get(&(cx + dx, cy + dy)).map_or(&[][..], |v| &v[..]) {
                    mejor = mejor.min((p.0 - leidas[i].0).hypot(p.1 - leidas[i].1));
                }
            }
        }
        lejos = lejos.max(mejor);
    }
    println!("\n  3. El programa de grabado leyendo los cubos ({} líneas), simulado con el intérprete:", g.lines().count());
    println!("     largo grabado {corte:.4} mm · largo verdadero de las curvas {verdadero:.4} mm · cortes fuera de la profundidad: {fuera}");
    println!("     del programa a lo que leen los cubos, lo más lejos: {lejos:.4} mm (cuerdas de {tol} mm y los 4 decimales) · bajadas: {bajadas} ({} trazos, {} de ellos puntos)", trazos.len(), trazos.iter().filter(|z| z.punto).count());

    // ── 4. El tiempo ───────────────────────────────────────────────────────────
    let largo_max = trazos.iter().map(|z| z.largo).max().unwrap();
    let lecturas = 1_000_000i64;
    let mut acum = 0i128;
    let ini = Instant::now();
    for t in 0..lecturas {
        let s = bl.leer_con(black_box(t % (largo_max + 1)), &datos);
        acum ^= s[0][0][0] ^ s[(trazos.len() - 1) / COLUMNAS][(trazos.len() - 1) % COLUMNAS][1];
    }
    let todo = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    // Lo mismo, con seno y coseno en cada lectura.
    let mut bl_sc = Bloque::default();
    for k in 0..formas_sc.len() {
        let (fi, co) = (k / COLUMNAS, k % COLUMNAS);
        bl_sc.poner(fi, co, 0, Cubo::forma(k as u8));
        bl_sc.poner(fi, co, 1, Cubo::perfil(0));
        bl_sc.poner(fi, co, 2, Cubo::dado(EJE, SIGNO, apoyo));
    }
    let ini = Instant::now();
    for t in 0..lecturas {
        let s = bl_sc.leer_con(black_box(t % (largo_max + 1)), &datos_sc);
        acum ^= s[0][0][0] ^ s[(trazos.len() - 1) / COLUMNAS][(trazos.len() - 1) % COLUMNAS][1];
    }
    let todo_sc = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    let mut dif = 0i128;
    for (k, z) in trazos.iter().enumerate() {
        for t in 0..=z.largo {
            let (a, b) = (leer(k, t), bl_sc.leer_carril_con(k / COLUMNAS, k % COLUMNAS, t, &datos_sc));
            dif = dif.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs());
        }
    }
    println!("\n  4. Tiempo por lectura, la palabra entera ({} carriles a la vez):", trazos.len());
    println!("     elipse de tabla (un octavo y el dado) {todo:.1} ns (~{:.1} por carril) · con seno y coseno en cada lectura {todo_sc:.1} ns (~{:.1} por carril)  [{}]", todo / trazos.len() as f64, todo_sc / trazos.len() as f64, acum & 1);
    println!("     entre las dos, lo más lejos: {:.2e} mm (la recta entre casillas de 1/16 de grado)", mm(dif));

    // ── La imagen ──────────────────────────────────────────────────────────────
    let (w, h) = (((ancho_sub as f64 / 32.0) * 10.0) as u32 + 80, 420u32);
    let mut buf = vec![0u32; (w * h) as usize];
    let s = unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) };
    s.clear(Rgb::new(250, 248, 242));
    dibujar_texto_con(&s, 40, 20, &palabra, &f.con_alto(160), Rgb::new(30, 30, 30));
    for (k, z) in trazos.iter().enumerate() {
        for t in (0..=z.largo).step_by(10) {
            let p = local(k, t);
            let (px, py) = (40.0 + mm(p[0]) * 10.0, 220.0 + 20.0 + (16.0 - (mm(p[1]) + 9.0)) * 10.0);
            s.fill_circle(px.round() as i32, py.round() as i32, if z.punto { 6 } else { 3 }, Rgb::new(150, 80, 20));
        }
    }
    let ruta = std::env::var("IMAGEN").unwrap_or_else(|_| "letras_cubos.png".into());
    rustgraph_png::guardar_png(&ruta, w, h, &buf).unwrap();
    println!("\n  imagen: {ruta}");
}
