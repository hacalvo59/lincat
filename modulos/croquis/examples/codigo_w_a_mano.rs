//! Experimento (2026-12-05): **el código W escrito a mano.** Un frente de cajón escrito en texto,
//! leído (`croquis::codigo_w::leer`: el croquis sobre la maya), cargado en cubos (croquis →
//! profundidad → Maya), vuelto a escribir (`codigo_w::escribir`) y vuelto a leer: iguales bit a
//! bit. Y un cambio a mano en el texto.
//!
//!   cargo run --release -p croquis --example codigo_w_a_mano

#[path = "comun/carga.rs"]
mod carga;
use carga::*;

use ::codigo_g::comparar::{lejania, Cercania};
use ::codigo_g::trayectoria::TipoMovimiento;
use croquis::codigo_g;
use croquis::codigo_w::{escribir, leer, Programa};
use motor::q64::Punto3;
use croquis::{Croquis, Forma, Resolutor};
use motor::q64::{Punto2, Q64};
use tensor::canales::{cargar_octavo, OCTAVO};
use tensor::cubos::{Bloque, Cubo, Datos, COLUMNAS};
use tensor::maya::cara;
use tensor::secuencia::{Pedazo, SecuenciaBits};

/// Cada cuántos ticks se lee para comparar con el código G simulado (1: todos).
const PASO_LECTURA: usize = 1;

const PROGRAMA: &str = include_str!("programas/frente_de_cajon.cw");

/// El cubo cargado de un croquis leído: los carriles y sus tablas.
struct Cargado {
    pts: Vec<P64>,
    rad: Vec<P64>,
    txt: Vec<P64>,
    pz: Vec<Vec<Pedazo>>,
    prof: Vec<Q64>,
    nombres: Vec<String>,
    tipos: Vec<Tipo>,
    carriles: Vec<Carril>,
}

/// Leer el código W y cargarlo: acondicionar y cargar con la biblioteca (`croquis::cubo`).
fn cargar(texto: &str, c: &mut Croquis, oct: &[P64]) -> (Programa, Cargado) {
    let prog = leer(texto, c).unwrap_or_else(|e| panic!("línea {}: {}", e.linea, e.que));
    // Con relaciones o cotas: el resolutor y la pasada exacta, antes de acondicionar.
    if c.n_restricciones > 0 {
        let res: &mut Resolutor = nuevo();
        res.resolver(c);
        let (bien, casi, total) = c.exacto();
        assert_eq!(bien + casi, total, "todas las restricciones, exactas o al medio bit");
    }
    acondicionar(c, oct);
    let cv = cargar_vec(c, oct);
    let k = 64 + prog.maya.celda_bits();
    let cara_de = |p: Punto2| cara::NOMBRES[(prog.maya.casilla((p.x.0 >> k) as i64, (p.y.0 >> k) as i64) % 6) as usize];
    let mut cg = Cargado { pts: c.puntos[..c.n_puntos].iter().map(|p| p.p).collect(), rad: cv.rad, txt: cv.txt, pz: cv.pz, prof: Vec::new(), nombres: Vec::new(), tipos: cv.carriles.iter().map(|k| k.tipo).collect(), carriles: cv.carriles.clone() };
    let mut trazo = 0;
    for (j, k) in cv.carriles.iter().enumerate() {
        cg.prof.push(prog.prof[k.capa as usize]);
        let punto = match c.forma(k.entidad) {
            Forma::Linea { a, .. } | Forma::Arco { a, .. } => a,
            Forma::Circulo { c: ce, .. } => ce,
            Forma::Punto { p } | Forma::Texto { p, .. } => p,
            Forma::Nada => 0,
        };
        let que = match k.tipo {
            Tipo::Cadena => format!("{} pedazos", cg.pz[j].len() - 1),
            Tipo::Circulo => "círculo".to_string(),
            Tipo::Agujero => "agujero".to_string(),
            Tipo::Texto => {
                trazo += 1;
                format!("«{}», trazo {trazo}", c.texto(k.entidad).unwrap().como_str())
            }
        };
        cg.nombres.push(format!("{} ({que})", cara_de(c.p(punto))));
    }
    (prog, cg)
}

/// Todas las lecturas del bloque (cada carril de punta a punta, de a `paso` ticks).
fn lecturas(prog: &Programa, cg: &Cargado, oct: &[P64], paso: usize) -> Vec<Vec<[i128; 3]>> {
    let bits: Vec<SecuenciaBits> = cg.pz.iter().map(|v| SecuenciaBits { pedazos: v, bits: BITS }).collect();
    let lados = prog.lados.map(|l| l.0);
    let mut bl = Bloque::default();
    for k in 0..cg.pz.len() {
        let (f, co) = (k / COLUMNAS, k % COLUMNAS);
        bl.poner(f, co, 0, Cubo::secuencia_bits(k as u8, false));
        // La profundidad: quieta, o la bajada del agujero (el ciclo: de la superficie al fondo).
        let z = if cg.tipos[k] == Tipo::Agujero { Cubo::suma(Q64::CERO, cg.prof[k], 1 << BITS) } else { Cubo::suma(cg.prof[k], Q64::CERO, 1) };
        bl.poner(f, co, 1, z);
        bl.poner(f, co, 2, Cubo::maya(prog.maya, lados));
    }
    let tablas: [&[P64]; 4] = [&cg.pts, oct, &cg.rad, &cg.txt];
    let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &bits };
    (0..cg.pz.len()).map(|k| (0..=bits[k].largo()).step_by(paso).map(|t| bl.leer_carril_con(k / COLUMNAS, k % COLUMNAS, t, &datos)).collect()).collect()
}

fn main() {
    let mut oct = vec![P64::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();

    // ── 1. Leer el programa escrito a mano ─────────────────────────────────────
    let c: &mut Croquis = nuevo();
    let (prog, cg) = cargar(PROGRAMA, c, &oct);
    println!("El código W escrito a mano: un frente de cajón\n");
    println!("  1. Leído: {} líneas de texto → {} puntos, {} entidades; bloque {} × {} × {}; palabra de maya {:#018x}", PROGRAMA.lines().count(), c.n_puntos, c.n_entidades, mm(prog.lados[0].0), mm(prog.lados[1].0), mm(prog.lados[2].0), prog.maya.0);
    let lect = lecturas(&prog, &cg, &oct, 16);
    let lados = prog.lados.map(|l| l.0);
    println!("     {} carriles (croquis → profundidad → Maya):", cg.pz.len());
    for (k, v) in lect.iter().enumerate() {
        let dentro = v.iter().all(|p| (0..3).all(|i| (0..=lados[i]).contains(&p[i])));
        // La profundidad, medida en el bloque: lo más hondo respecto de la cara.
        println!("       {:<28} a {} mm · dentro de la pieza: {dentro}", cg.nombres[k], -mm(cg.prof[k].0));
    }

    // ── 2. Escribirlo de vuelta y volver a leerlo ─────────────────────────────
    let mut escrito = String::new();
    escribir(c, &prog, &mut escrito).unwrap();
    let d: &mut Croquis = nuevo();
    let (prog2, cg2) = cargar(&escrito, d, &oct);
    let lect2 = lecturas(&prog2, &cg2, &oct, 16);
    let iguales: usize = lect.iter().zip(&lect2).map(|(a, b)| a.iter().zip(b).filter(|(x, y)| x == y).count()).sum();
    let total: usize = lect.iter().map(|v| v.len()).sum();
    println!("\n  2. El cubo lo escribe en código W ({} líneas, {} bytes) y se vuelve a leer:", escrito.lines().count(), escrito.len());
    for l in escrito.lines().take(8) {
        println!("       │ {l}");
    }
    println!("       │ …");
    println!("     pedazos iguales: {} · {iguales} de {total} lecturas iguales bit a bit", cg.pz == cg2.pz);

    // ── 3. Un cambio a mano ───────────────────────────────────────────────────
    let cambiado = PROGRAMA.replace("PROF 2                    # la ranura del marco", "PROF 4                    # la ranura del marco, más honda");
    let e: &mut Croquis = nuevo();
    let (prog3, cg3) = cargar(&cambiado, e, &oct);
    let lect3 = lecturas(&prog3, &cg3, &oct, 16);
    let (mut bajaron, mut quietos, mut n_marco, mut n_resto) = (0usize, 0usize, 0usize, 0usize);
    for (k, (a, b)) in lect.iter().zip(&lect3).enumerate() {
        for (x, y) in a.iter().zip(b) {
            if k == 0 {
                n_marco += 1;
                bajaron += (*y == [x[0], x[1], x[2] - q64(2)]) as usize;
            } else {
                n_resto += 1;
                quietos += (x == y) as usize;
            }
        }
    }
    println!("\n  3. Cambio a mano «PROF 2» por «PROF 4» en la ranura del marco y lo leo:");
    println!("     la ranura: {bajaron} de {n_marco} lecturas 2 mm más abajo, justo · lo demás: {quietos} de {n_resto} lecturas sin cambiar");

    // ── 4. El código G, cara por cara (el tensor de texto lee el cubo) ─────────
    let bits: Vec<SecuenciaBits> = cg.pz.iter().map(|v| SecuenciaBits { pedazos: v, bits: BITS }).collect();
    let tablas: [&[P64]; 4] = [&cg.pts, &oct, &cg.rad, &cg.txt];
    let kb = 64 + prog.maya.celda_bits();
    let casilla_de = |k: usize| {
        let p = bits[k].punto(0, &tablas);
        prog.maya.casilla((p.x.0 >> kb) as i64, (p.y.0 >> kb) as i64)
    };
    // El escritor de la biblioteca (`croquis::codigo_g`): el tensor de texto lee el cubo.
    let refs: Vec<&[Pedazo]> = cg.pz.iter().map(|v| &v[..]).collect();
    let mut texto_g = String::new();
    let resumen = codigo_g::escribir(&prog, &cg.carriles, &refs, &tablas, &mut texto_g).unwrap();
    // Un programa por cara, para simularlo con el origen de su cara.
    let mut programas: Vec<(u8, String)> = Vec::new();
    for l in texto_g.lines() {
        if let Some(r) = l.strip_prefix("(cara ") {
            let nombre = r.split(':').next().unwrap();
            programas.push((cara::NOMBRES.iter().position(|&n| n == nombre).unwrap() as u8, String::new()));
        }
        // El encabezado (antes de la primera cara) no es de ninguna cara.
        let Some(g) = programas.last_mut().map(|p| &mut p.1) else { continue };
        g.push_str(l);
        g.push('\n');
    }
    // Simulados con el intérprete, contra lo que leen los cubos (en la cara: u, v y la altura).
    let (mut lejos, mut bytes_g, mut lineas_g) = (0.0f64, 0usize, 0usize);
    for (cas, g) in &programas {
        bytes_g += g.len();
        lineas_g += g.lines().count();
        // Las bajadas verticales solo cuentan en los agujeros (ahí la bajada es el maquinado; en
        // las demás pasadas es la entrada, que no es parte del dibujo).
        let o = prog.maya.origen(*cas).unwrap();
        let agujeros: Vec<(i64, i64)> = (0..cg.pz.len())
            .filter(|&k| cg.tipos[k] == Tipo::Agujero && casilla_de(k) == *cas)
            .map(|k| {
                let p = bits[k].punto(0, &tablas);
                ((mm64(p.x.0 - o[0]) * 1e4).round() as i64, (mm64(p.y.0 - o[1]) * 1e4).round() as i64)
            })
            .collect();
        // La referencia: lo que leen los cubos de esta cara, en sus coordenadas (u, v y la altura).
        let mut referencia: Vec<Punto3> = Vec::new();
        for k in (0..cg.pz.len()).filter(|&k| casilla_de(k) == *cas) {
            for t in (0..=bits[k].largo()).step_by(PASO_LECTURA) {
                let p = bits[k].punto(t, &tablas);
                // La profundidad del croquis (Q64) pasa exacta a Q64; la referencia, sin redondeo.
                let prof = cg.prof[k].0;
                let w = if cg.tipos[k] == Tipo::Agujero { prof * t as i128 >> BITS } else { prof };
                referencia.push(Punto3::new(Q64(p.x.0 - o[0]), Q64(p.y.0 - o[1]), Q64(w)));
            }
        }
        // El módulo de comparación (`::codigo_g::comparar`): solo lo que corta en la pieza (z ≤ 0).
        let cerca = Cercania::nueva(&mut referencia, -1);
        let r = lejania(g.as_bytes(), Punto3::ORIGEN, Q64::de_fraccion(1, 100), |m, p| {
            let i = m.tramo.inicio();
            let en_agujero = agujeros.contains(&((mm64(i.x.0) * 1e4).round() as i64, (mm64(i.y.0) * 1e4).round() as i64));
            m.tipo != TipoMovimiento::Rapido && p.z.0 <= 0 && (i.z == m.tramo.fin().z || en_agujero)
        }, &cerca)
        .unwrap();
        assert_eq!(r.sin_vecino, 0, "toda muestra tiene un punto de los cubos cerca");
        lejos = lejos.max(mm64(r.maxima.0));
    }
    let g81: usize = programas.iter().map(|p| p.1.matches("G81").count()).sum();
    println!("\n  4. El código G (`croquis::codigo_g`: el tensor de texto lee el cubo, sin herramienta): {} caras, {lineas_g} líneas, {bytes_g} bytes ({g81} agujeros con G81; el círculo, en dos medias vueltas G3)", resumen.caras);
    for l in texto_g.lines().filter(|l| l.starts_with('(')) {
        println!("       │ {l}");
    }
    println!("     simulados con el intérprete, contra lo que leen los cubos: lo más lejos {lejos:.4} mm (las cuerdas de 0,001 mm de las letras, los 4 decimales y medio tick)");
    println!("     el mismo cubo en código W escrito: {} bytes", escrito.len());

    // ── 5. La intención: cambiar una cota a mano ──────────────────────────────
    let cambiado = PROGRAMA.replace("DH l1 r0 360", "DH l1 r0 300");
    let f: &mut Croquis = nuevo();
    let (prog5, cg5) = cargar(&cambiado, f, &oct);
    let exactas = f.exacto();
    let lect5 = lecturas(&prog5, &cg5, &oct, 16);
    let ancho = |v: &[[i128; 3]]| {
        let (a, b) = v.iter().fold((i128::MAX, i128::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
        mm64(b - a)
    };
    let quietos5: usize = lect.iter().zip(&lect5).skip(1).map(|(a, b)| a.iter().zip(b).filter(|(x, y)| x == y).count()).sum();
    let resto: usize = lect.iter().skip(1).map(|v| v.len()).sum();
    println!("\n  5. La intención: el marco con relaciones y cotas ({} en el código W); cambio a mano «DH l1 r0 360» por «DH l1 r0 300»:", c.n_restricciones);
    println!("     resuelto y con la pasada exacta: {} de {} restricciones exactas, {} al medio bit", exactas.0, exactas.2, exactas.1);
    println!("     el camino del marco: de {:.10} a {:.10} mm de ancho, entre sus lados · lo demás: {quietos5} de {resto} lecturas sin cambiar", ancho(&lect[0]), ancho(&lect5[0]));
}
