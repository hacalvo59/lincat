//! Ejemplo del código W: **la construcción** de un contorno real, verificada
//! en simulación. Un rectángulo de 100 × 60 con esquinas de radio 10 (cuatro rectas y cuatro
//! arcos), en MDF de 12, cortado por fuera con fresa de 6, en pasadas de 4 mm, con rampa y dos
//! puentes.
//!
//! 1. El maquinado escrito en código W: las capas del tensor y lo que les carga cada función.
//! 2. El programa que arma el CAM (que recorre ese mismo tensor), recorrido por el intérprete
//!    de RustGraph: ¿el camino es el contorno corrido el radio? ¿los puentes están donde dice
//!    el tensor?
//! 3. Cuánto ocupa como programa de texto contra el tensor.
//!
//! Las medidas son en f64 (es un instrumento, como las pruebas).
//!
//!   cargo run --release -p cam-biblioteca --example codigo_w_contorno

use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::contorno::Contorno;
use cam_biblioteca::dxf::{leer, ItemDxf};
use cam_biblioteca::proceso::{generar_proceso, Proceso, PuntoCapa};
use cam_biblioteca::trayectoria::{recorrer, TipoMovimiento};
use funcion_mat::niveles::niveles;
use motor::q64::{Punto3, Q64};
use tensor::Tensor;

fn mm(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}
/// Lo que da el tensor (Q64) en mm.
fn mm64(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

/// El dibujo: rectángulo de (10, 10) a (110, 70) con esquinas de radio 10.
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

/// Distancia de un punto al camino ideal: el rectángulo corrido 3 mm hacia afuera (lados en
/// x = 7 y 113, y = 7 y 73; esquinas de radio 13 con los mismos centros).
fn al_camino(x: f64, y: f64) -> f64 {
    let (qx, qy) = (x.clamp(20.0, 100.0), y.clamp(20.0, 60.0));
    (((x - qx).powi(2) + (y - qy).powi(2)).sqrt() - 13.0).abs()
}

fn main() {
    // ── 1. El maquinado en código W ────────────────────────────────────────────
    // Lo que calcula cada función finita una vez (la carga):
    let radio = 3.0;
    let largo = 2.0 * 80.0 + 2.0 * 40.0 + std::f64::consts::TAU * 13.0; // el camino corrido
    let ticks = (largo * 1000.0).round() as u64;
    let (medio, alto, espesor) = (6.0 / 2.0 + radio, 2.0, 12.0);
    let lugar = 2.0 * (medio + (alto + 2.0) / 0.5 + radio);
    let n_puentes = 2u32.min((largo / lugar) as u32);
    let arriba = alto - espesor;
    let profundidad = Q64::de_fraccion(25, 2);
    let lista: Vec<(Q64, Q64)> = niveles(Q64::CERO, profundidad, Q64::de_entero(4), 0, Q64::CERO).collect();
    let rampa_mm = 4.0 / 0.0524;

    // El tensor del último nivel (el más cargado: la rampa hasta el fondo y los puentes).
    let (za, zb) = *lista.last().unwrap();
    let mut t = Tensor::VACIO;
    t.cadena(ticks, 0).unwrap();
    t.suma(za, zb - za, (rampa_mm * 1000.0) as u64).unwrap();
    t.puentes(zb, za, n_puentes, ticks, (medio * 1000.0) as u64, Q64((arriba * 18_446_744_073_709_551_616.0) as i128), Q64::MEDIO).unwrap();
    t.poner_avance(Q64::de_entero(1000));

    println!("Código W — construcción de un contorno: rectángulo 100 × 60 con esquinas R10, MDF 12, fresa 6\n");
    println!("  La carga (funciones finitas, una vez):");
    println!("    Offset 3 mm afuera     → el camino: 4 rectas + 4 arcos de R13, {largo:.3} mm = {ticks} ticks");
    println!("    Niveles (0x73)         → {:?}", lista.iter().map(|(_, b)| mm(*b)).collect::<Vec<_>>());
    println!("    Puentes                → {n_puentes} de {} mm de alto, punta en Z {arriba}, medio ancho {medio} mm", alto);
    println!("    Rampa                  → {rampa_mm:.3} mm por pasada de 4 (3°)");
    println!("\n  El maquinado (un tensor de {} bytes; el último nivel):", core::mem::size_of::<Tensor>());
    println!("    0 Control      modos [horario: exterior concordante]  avance {} mm/min", mm64(t.avance()));
    println!("    2 Eleva        0x20 Suma en Z         de {} a {} en {:.0} ticks (la rampa)", mm(za), mm(zb), rampa_mm * 1000.0);
    println!("    5 Profundidad  0x51 Tope con puentes  entre {} y {}; {n_puentes} puentes", mm(zb), mm(za));
    println!("    6 Trayectoria  0x68 Cadena            {ticks} ticks sobre el camino de la carga");

    // El perfil de Z que dice el tensor en la última vuelta (después de la rampa).
    let c0 = t.correr(&[]).unwrap();
    let z_en = |s: u64| {
        let mut c = c0;
        c.saltar(s);
        mm64(c.punto().z)
    };
    let largo_arriba = (0..ticks).step_by(10).filter(|&s| (z_en(s) - arriba).abs() < 1e-9).count() as f64 * 0.01;
    println!("    → en esa vuelta, el tensor deja {largo_arriba:.2} mm de camino a la altura de los puentes ({n_puentes} × {:.0})", 2.0 * medio);

    // ── 2. El programa del CAM, recorrido por el intérprete ────────────────────
    let (mut e, mut p) = (Vec::new(), Vec::new());
    leer(dibujo().as_bytes(), |i| match i {
        ItemDxf::Figura(f) => e.push(f),
        ItemDxf::Punto { p: q, capa, .. } => p.push(PuntoCapa { p: q, capa }),
    })
    .unwrap();
    let pr = Proceso::leer(PROCESO.as_bytes()).unwrap();
    let b = Biblioteca::de_fabrica();
    let mut cs = vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
    let mut g = String::new();
    generar_proceso(&mut e, &mut cs, &mut p, &pr, &b, 4, |l| g.push_str(std::str::from_utf8(l).unwrap())).unwrap();
    let (mut lejos, mut muestras, mut arriba_g, mut fondo_g) = (0f64, 0u64, 0f64, 0f64);
    let (zf, za_puente) = (mm(zb), arriba);
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        if m.tipo == TipoMovimiento::Rapido {
            return;
        }
        let (i, f) = (m.tramo.inicio(), m.tramo.fin());
        let l = mm(m.longitud);
        let pasos = (l / 0.05).ceil().max(1.0) as i64;
        let horizontal = (mm(i.z) - mm(f.z)).abs() < 1e-9;
        for k in 0..=pasos {
            let q = m.tramo.evaluar(Q64::de_fraccion(k, pasos));
            // Solo lo que corta de costado (no las bajadas verticales del arranque).
            if l > 1e-6 && ((mm(q.x) - mm(i.x)).abs() > 0.0 || (mm(q.y) - mm(i.y)).abs() > 0.0 || k > 0) && !(mm(f.x) == mm(i.x) && mm(f.y) == mm(i.y)) {
                lejos = lejos.max(al_camino(mm(q.x), mm(q.y)));
                muestras += 1;
            }
        }
        if horizontal && (mm(i.z) - za_puente).abs() < 1e-6 {
            arriba_g += l;
        }
        if horizontal && (mm(i.z) - zf).abs() < 1e-6 {
            fondo_g += l;
        }
    })
    .unwrap();
    let lineas = g.lines().count();
    println!("\n  El programa del CAM (recorre ese mismo tensor), simulado con el intérprete:");
    println!("    {muestras} puntos de corte; el que más se aparta del camino ideal: {lejos:.1e} mm (el programa va con 4 decimales)");
    println!("    a la altura de los puentes (Z {za_puente}): {arriba_g:.2} mm de camino; en el fondo (Z {zf}): {fondo_g:.2} mm");

    // ── 3. Lo que ocupa ───────────────────────────────────────────────────────
    println!("\n  Como programa de texto: {lineas} líneas, {} bytes", g.len());
    println!("  Como código W: un tensor de {} bytes por nivel ({} niveles) + el camino (8 figuras) + los niveles", core::mem::size_of::<Tensor>(), lista.len());
}
