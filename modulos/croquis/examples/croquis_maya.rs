//! Experimento (2026-12-05): **el cubo contenedor** (LA-NORMA, 2 quater). El croquis vive en el
//! lienzo de la maya; el cubo tiene toda la información; el código G y el código W son dos lecturas
//! del mismo cubo.
//!
//! En el lienzo de un bloque de 140 × 140 × 140 (la cruz, celdas de 256 mm):
//! - el rectángulo redondeado (croquis con relaciones y cotas) en la celda del frente;
//! - una ranura que da la vuelta por las 4 caras laterales (una línea por cara).
//!
//! 1. El croquis resuelto y **acondicionado al cubo** (las puntas de los arcos en su casilla
//!    exacta con el radio de la cota; el radio, por referencia).
//! 2. Cambio de cota (ancho 100 → 120): los mismos pedazos, las juntas cerradas.
//! 3. La maya: cada carril (croquis → profundidad → Maya) en su cara; la vuelta de la ranura
//!    cierra en las 4 esquinas.
//! 4. Alterar un bit del byte de cara: girar, espejar, saliente, llevar al fondo.
//! 5. El código G (cara por cara, con G2/G3 en los arcos), simulado con el intérprete.
//! 6. El código W: el cubo en bytes, vuelto a leer, igual bit a bit.
//!
//!   cargo run --release -p croquis --example croquis_maya

use ::codigo_g::comparar::{lejania, Cercania};
use ::codigo_g::trayectoria::TipoMovimiento;
use croquis::restriccion::Tipo;
use croquis::{Croquis, Resolutor};
use motor::q64::{Punto2, Q64};
use motor::q64::Punto3;
use tensor::canales::{cargar_octavo, OCTAVO};
use tensor::cubos::{Bloque, Cubo, Datos, COLUMNAS};
use tensor::maya::{cara, ByteCara, Maya};
use tensor::secuencia::{punta_final, Pedazo, SecuenciaBits};
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

#[path = "comun/carga.rs"]
mod carga;
use carga::*;

fn main() {
    let mut oct = vec![P64::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();
    let maya = Maya::estandar(CELDA_BITS);
    // El tensor (los cubos) trabaja en Q64; el croquis, en Q64 (la migración por etapas).
    let lados = [q(140), q(140), q(140)];
    let celda = |casilla: u8| maya.origen(casilla).unwrap();
    let celda32 = |casilla: u8| maya.origen(casilla).unwrap();

    // ── El croquis en el lienzo ───────────────────────────────────────────────
    let c: &mut Croquis = nuevo();
    c.limpiar();
    let of = celda(2); // la celda del frente
    let (ox, oy) = ((of[0] >> 64) as i64, (of[1] >> 64) as i64);
    let (x0, y0, w, h, r) = (15, 20, 100, 60, 10);
    let mut pt = |x: i64, y: i64| c.agregar_punto(Punto2::de_enteros(ox + x, oy + y)).unwrap();
    let (b0, b1, r0, r1, t0, t1, l0, l1) = (pt(x0 + r, y0), pt(x0 + w - r, y0), pt(x0 + w, y0 + r), pt(x0 + w, y0 + h - r), pt(x0 + w - r, y0 + h), pt(x0 + r, y0 + h), pt(x0, y0 + h - r), pt(x0, y0 + r));
    let (cbr, ctr, ctl, cbl) = (pt(x0 + w - r, y0 + r), pt(x0 + w - r, y0 + h - r), pt(x0 + r, y0 + h - r), pt(x0 + r, y0 + r));
    c.agregar_linea(b0, b1, 0).unwrap();
    let abr = c.agregar_arco(cbr, b1, r0, 0).unwrap();
    c.agregar_linea(r0, r1, 0).unwrap();
    let atr = c.agregar_arco(ctr, r1, t0, 0).unwrap();
    c.agregar_linea(t0, t1, 0).unwrap();
    let atl = c.agregar_arco(ctl, t1, l0, 0).unwrap();
    c.agregar_linea(l0, l1, 0).unwrap();
    let abl = c.agregar_arco(cbl, l1, b0, 0).unwrap();
    let z = Punto2::ORIGEN;
    for t in [
        Tipo::Horizontal { a: b0, b: b1 },
        Tipo::Horizontal { a: t0, b: t1 },
        Tipo::Vertical { a: r0, b: r1 },
        Tipo::Vertical { a: l0, b: l1 },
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
        Tipo::Radio { e: abl, v: Q64::de_entero(r) },
        Tipo::DistanciaV { a: b0, b: t1, v: Q64::de_entero(h), signo: 1 },
    ] {
        c.agregar_restriccion(t, z).unwrap();
    }
    let ancho = c.agregar_restriccion(Tipo::DistanciaH { a: l1, b: r0, v: Q64::de_entero(w), signo: 1 }, z).unwrap();
    c.puntos[cbl as usize].fijo = true;
    // La ranura: en cada cara lateral, una línea a 110 mm de altura, de borde a borde.
    for casilla in [1u8, 2, 3, 4] {
        let o = celda32(casilla);
        let (a, b) = (c.agregar_punto(Punto2::new(Q64(o[0]), Q64(o[1] + q(110)))).unwrap(), c.agregar_punto(Punto2::new(Q64(o[0] + q(140)), Q64(o[1] + q(110)))).unwrap());
        c.puntos[a as usize].fijo = true;
        c.puntos[b as usize].fijo = true;
        c.agregar_linea(a, b, 0).unwrap();
    }
    // El texto: «LINCAT», de 10 mm, centrado en la cara de arriba.
    let palabra = "LINCAT";
    let alto_letra = Q64::de_entero(10);
    let oa = celda32(5);
    let p_texto = c.agregar_punto(Punto2::new(Q64(oa[0] + q(70) - ancho_texto(palabra, alto_letra) / 2), Q64(oa[1] + q(65)))).unwrap();
    c.puntos[p_texto as usize].fijo = true;
    let e_texto = c.agregar_texto(p_texto, palabra, alto_letra, 0).unwrap();

    // ── 1. Resolver y acondicionar ─────────────────────────────────────────────
    let res: &mut Resolutor = nuevo();
    let acondicionar = |c: &mut Croquis| carga::acondicionar(c, &oct);
    let r1 = res.resolver(c);
    let ex1 = c.exacto();
    let mov1 = acondicionar(c);
    // La carga de la biblioteca: las cadenas del croquis y, después, un carril por trazo de las
    // letras, ancladas al punto del texto.
    let cg1 = cargar_vec(c, &oct);
    let pz = cg1.pz.clone();
    let n_croquis = cg1.carriles.iter().filter(|k| k.tipo == carga::Tipo::Cadena).count();
    let txt = cg1.txt.clone();
    let t = c.texto(e_texto).unwrap();
    let (contenido, altura) = (t.como_str().to_string(), t.altura);
    let profs: Vec<Q64> = (0..pz.len()).map(|k| if k == 0 { Q64::de_entero(-3) } else if k < n_croquis { Q64::de_entero(-5) } else { Q64::de_entero(-1) }).collect();
    let profundidad = |k: usize| profs[k];
    println!("El cubo contenedor: el croquis en el lienzo de la maya, leído por los cubos (bloque 140³, palabra de maya {:#018x})\n", maya.0);

    let juntas = |pts: &[P64], rad: &[P64], pz: &[Vec<Pedazo>]| {
        let tablas: [&[P64]; 4] = [pts, &oct, rad, &txt];
        let mut peor = 0i128;
        for v in pz {
            for i in 0..v.len() - 1 {
                let (a, b) = (v[i].en(&tablas, v[i].cuantos.abs() << 32), v[i + 1].en(&tablas, 0));
                peor = peor.max((a.x.0 - b.x.0).abs().max((a.y.0 - b.y.0).abs()));
            }
        }
        peor
    };
    let mut pts: Vec<P64> = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
    let mut rad = cg1.rad.clone();
    println!("  1. El croquis: {} puntos, {} entidades, {} relaciones y cotas · {r1:?}, {:?}, {} grados libres", c.n_puntos, c.n_entidades, c.n_restricciones, c.estado, c.grados_libres);
    println!("     la pasada exacta (en enteros): {} de {} restricciones exactas, {} al medio bit", ex1.0, ex1.2, ex1.1);
    println!("     acondicionado al cubo: la punta que más se movió, {} × 2⁻⁶⁴ mm · {} cadenas del croquis + {} trazos de «{palabra}», {} pedazos · las juntas, lo más abiertas: {} × 2⁻⁶⁴ mm", mov1.0, n_croquis, pz.len() - n_croquis, pz.iter().map(|v| v.len() - 1).sum::<usize>(), juntas(&pts, &rad, &pz));

    // ── 2. Cambio de cota ──────────────────────────────────────────────────────
    if let Tipo::DistanciaH { v, .. } = &mut c.restricciones[ancho as usize].tipo {
        *v = Q64::de_entero(120);
    }
    let r2 = res.resolver(c);
    let ex2 = c.exacto();
    let mov2 = acondicionar(c);
    let cg2 = cargar_vec(c, &oct);
    let pz2 = cg2.pz[..n_croquis].to_vec();
    pts = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
    rad = cg2.rad.clone();
    let ancho_leido = {
        let tablas: [&[P64]; 4] = [&pts, &oct, &rad, &txt];
        let s = SecuenciaBits { pedazos: &pz[0], bits: BITS };
        let (mut a, mut b) = (i128::MAX, i128::MIN);
        for t in (0..=s.largo()).step_by(8) {
            let x = s.punto(t, &tablas).x.0;
            a = a.min(x);
            b = b.max(x);
        }
        mm64(b - a)
    };
    println!("\n  2. Cambio la cota del ancho a 120 ({r2:?}, {:?}); la pasada exacta: {} de {} restricciones exactas, {} a una unidad de 2⁻⁶⁴ mm; acondicionado: la punta que más se movió, {} × 2⁻⁶⁴ mm", c.estado, ex2.0, ex2.2, ex2.1, mov2.0);
    println!("     los pedazos de cargar de nuevo, iguales a los de antes: {} · con los mismos pedazos, las juntas: {} × 2⁻⁶⁴ mm · ancho leído {ancho_leido:.10} mm", pz2[..] == pz[..n_croquis], juntas(&pts, &rad, &pz));

    // ── 3. La maya: los carriles en sus caras ──────────────────────────────────
    let bits_v: Vec<SecuenciaBits> = pz.iter().map(|v| SecuenciaBits { pedazos: v, bits: BITS }).collect();
    let armar = |m: Maya| {
        let mut bl = Bloque::default();
        for k in 0..pz.len() {
            let (f, co) = (k / COLUMNAS, k % COLUMNAS);
            bl.poner(f, co, 0, Cubo::secuencia_bits(k as u8, false));
            bl.poner(f, co, 1, Cubo::suma(profundidad(k), Q64::CERO, 1));
            bl.poner(f, co, 2, Cubo::maya(m, lados));
        }
        bl
    };
    let bl = armar(maya);
    let tablas: [&[P64]; 4] = [&pts, &oct, &rad, &txt];
    let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &bits_v };
    let mut por_cara = String::new();
    let mut todo_dentro = true;
    for (k, s) in bits_v.iter().enumerate() {
        let (f, co) = (k / COLUMNAS, k % COLUMNAS);
        let p0 = s.punto(0, &tablas);
        let cas = maya.casilla((p0.x.0 >> (64 + CELDA_BITS)) as i64, (p0.y.0 >> (64 + CELDA_BITS)) as i64);
        let cr = maya.byte(cas).cara() as usize;
        let mut dentro = true;
        for t in (0..=s.largo()).step_by(32) {
            let b = bl.leer_carril_con(f, co, t, &datos);
            dentro &= b.iter().all(|&v| (0..=q64(140)).contains(&v));
        }
        todo_dentro &= dentro;
        if k <= n_croquis {
            let nombre = if k == n_croquis { format!("arriba: «{palabra}», {} trazos", pz.len() - n_croquis) } else { cara::NOMBRES[cr].to_string() };
            let _ = write!(por_cara, "{}{nombre} ({} mm)", if k > 0 { ", " } else { "" }, -mm(profundidad(k).0));
        }
    }
    // La vuelta de la ranura en la superficie (sin profundidad): el final de una cara es el
    // principio de la siguiente.
    let sup = |k: usize, t: i64| {
        let p = bits_v[k].punto(t, &tablas);
        maya.leer(lados, [p.x.0, p.y.0, 0]).0
    };
    let mut cierra = true;
    for (a, b) in [(1usize, 2usize), (2, 3), (3, 4), (4, 1)] {
        cierra &= sup(a, bits_v[a].largo()) == sup(b, 0);
    }
    println!("\n  3. La maya: {} carriles (croquis → profundidad → Maya), uno por cadena: {por_cara}", pz.len());
    println!("     todo dentro de la pieza: {todo_dentro} · la ranura da la vuelta y cierra exacto en las 4 esquinas (en la superficie): {cierra}");
    // Mover el texto es mover un punto: 5 mm a la derecha, con los mismos pedazos.
    let mut movido = pts.clone();
    movido[p_texto as usize].x = movido[p_texto as usize].x + Q64::de_entero(5);
    let tablas_m: [&[P64]; 4] = [&movido, &oct, &rad, &txt];
    let datos_m = Datos { puntos: &tablas_m, formas: &[], perfiles: &[], secuencias: &[], bits: &bits_v };
    let (mut corridos, mut nt) = (0u64, 0u64);
    for k in n_croquis..pz.len() {
        let (f, co) = (k / COLUMNAS, k % COLUMNAS);
        for t in (0..=bits_v[k].largo()).step_by(64) {
            let (a, b) = (bl.leer_carril_con(f, co, t, &datos), bl.leer_carril_con(f, co, t, &datos_m));
            corridos += (b == [a[0] + q64(5), a[1], a[2]]) as u64;
            nt += 1;
        }
    }
    println!("     el texto, en la cara de arriba a 1 mm; muevo su punto 5 mm: {corridos} de {nt} lecturas corridas justo 5 mm, con los mismos pedazos");

    // ── 4. Alterar un bit ──────────────────────────────────────────────────────
    let local = |t: i64| {
        let p = bits_v[0].punto(t, &tablas);
        (p.x.0 - of[0], p.y.0 - of[1])
    };
    let variantes: [(&str, ByteCara, fn(i128, i128) -> [i128; 3]); 5] = [
        ("como está (frente)", ByteCara::nuevo(cara::FRENTE, 0, false, false), |u, v| [u, q64(3), v]),
        ("giro 90° (2 bits)", ByteCara::nuevo(cara::FRENTE, 1, false, false), |u, v| [q64(140) - v, q64(3), u]),
        ("espejo (1 bit)", ByteCara::nuevo(cara::FRENTE, 0, true, false), |u, v| [q64(140) - u, q64(3), v]),
        ("saliente (1 bit)", ByteCara::nuevo(cara::FRENTE, 0, false, true), |u, v| [u, q64(-3), v]),
        ("al fondo (3 bits)", ByteCara::nuevo(cara::FONDO, 0, false, false), |u, v| [q64(140) - u, q64(137), v]),
    ];
    println!("\n  4. Alterar el byte de la celda del frente (el rectángulo, a 3 mm):");
    for (nombre, byte, esperado) in variantes {
        let m = maya.con_byte(2, byte);
        let blv = armar(m);
        let (mut iguales, mut n) = (0u64, 0u64);
        for t in (0..=bits_v[0].largo()).step_by(16) {
            let (u, v) = local(t);
            iguales += (blv.leer_carril_con(0, 0, t, &datos) == esperado(u, v)) as u64;
            n += 1;
        }
        println!("     {nombre:<20} byte {:#04x} → palabra {:#018x}: {iguales} de {n} lecturas donde se espera, bit a bit", byte.0, m.0);
    }

    // ── 5. El código G, cara por cara ─────────────────────────────────────────
    let mut programas: Vec<(usize, String)> = Vec::new();
    for (k, v) in pz.iter().enumerate() {
        let s = &bits_v[k];
        let p0 = s.punto(0, &tablas);
        let cas = maya.casilla((p0.x.0 >> (64 + CELDA_BITS)) as i64, (p0.y.0 >> (64 + CELDA_BITS)) as i64);
        let o = celda(cas);
        let cr = maya.byte(cas).cara() as usize;
        let i = match programas.iter().position(|p| p.0 == cr) {
            Some(i) => i,
            None => {
                programas.push((cr, format!("(cara {}: el CNC pone el origen y la herramienta)\nG0 Z5\n", cara::NOMBRES[cr])));
                programas.len() - 1
            }
        };
        let g = &mut programas[i].1;
        let l = |p: P64| (mm64(p.x.0 - o[0]), mm64(p.y.0 - o[1]));
        let a = l(p0);
        let _ = writeln!(g, "G0 X{:.4} Y{:.4}\nG1 Z{:.4} F200", a.0, a.1, mm(profundidad(k).0));
        for (j, pzz) in v[..v.len() - 1].iter().enumerate() {
            let fin = l(s.punto(((j as i64 + 1) << BITS) - 0, &tablas));
            let (rx, ry) = pzz.radios_en(&tablas);
            if pzz.es_arco() && rx == ry {
                let ce = l(pzz.centro_en(&tablas));
                let ini = l(s.punto((j as i64) << BITS, &tablas));
                let _ = writeln!(g, "{} X{:.4} Y{:.4} I{:.4} J{:.4} F800", if pzz.cuantos > 0 { "G3" } else { "G2" }, fin.0, fin.1, ce.0 - ini.0, ce.1 - ini.1);
            } else if pzz.es_arco() {
                // Una elipse (las letras): el código G no la tiene; cuerdas de flecha ≤ 0,001 mm.
                let r = mm64(rx.0).max(mm64(ry.0));
                let paso = 2.0 * (2.0 * 0.001 / r).sqrt();
                let cuantas = (((pzz.cuantos as f64).abs() * std::f64::consts::PI / 2880.0 / paso).ceil() as i64).max(1);
                for m in 1..=cuantas {
                    let q = l(s.punto(((j as i64) << BITS) + (m << BITS) / cuantas, &tablas));
                    let _ = writeln!(g, "G1 X{:.4} Y{:.4} F800", q.0, q.1);
                }
            } else {
                let _ = writeln!(g, "G1 X{:.4} Y{:.4} F800", fin.0, fin.1);
            }
        }
        g.push_str("G0 Z5\n");
    }
    let mut lejos = 0.0f64;
    let mut bytes_g = 0usize;
    for (cr, g) in &programas {
        bytes_g += g.len();
        // La referencia: lo que leen los cubos de esa cara (todos los ticks), en sus coordenadas.
        let mut referencia: Vec<Punto3> = Vec::new();
        for (k, s) in bits_v.iter().enumerate() {
            let p0 = s.punto(0, &tablas);
            let cas = maya.casilla((p0.x.0 >> (64 + CELDA_BITS)) as i64, (p0.y.0 >> (64 + CELDA_BITS)) as i64);
            if maya.byte(cas).cara() as usize != *cr {
                continue;
            }
            let o = celda(cas);
            for t in 0..=s.largo() {
                let p = s.punto(t, &tablas);
                // La referencia, en Q64 sin redondeo (la profundidad del croquis, Q64, pasa exacta).
                referencia.push(Punto3::new(Q64(p.x.0 - o[0]), Q64(p.y.0 - o[1]), profundidad(k)));
            }
        }
        // El módulo de comparación (`::codigo_g::comparar`): lo que corta a su profundidad.
        let cerca = Cercania::nueva(&mut referencia, -1);
        let r = lejania(g.as_bytes(), Punto3::ORIGEN, Q64::de_fraccion(1, 100), |m, _| m.tipo != TipoMovimiento::Rapido && m.tramo.inicio().z == m.tramo.fin().z, &cerca).unwrap();
        assert_eq!(r.sin_vecino, 0, "toda muestra tiene un punto de los cubos cerca");
        lejos = lejos.max(mm64(r.maxima.0));
    }
    println!("\n  5. El código G: {} programas (uno por cara: el código G tiene 3 planos, la maya 6 caras), {} líneas, {bytes_g} bytes", programas.len(), programas.iter().map(|p| p.1.lines().count()).sum::<usize>());
    println!("     simulados con el intérprete, contra lo que leen los cubos: lo más lejos {lejos:.4} mm (las cuerdas de 0,001 mm de las letras, los 4 decimales y medio tick)");

    // ── 6. El código W: el cubo en bytes ──────────────────────────────────────
    let mut w = Vec::new();
    w.extend_from_slice(b"CW\x01");
    w.extend_from_slice(&maya.0.to_le_bytes());
    // En bytes van las medidas del croquis (Q64): la tabla del tensor sale de ellas, exacta.
    for l in lados {
        w.extend_from_slice(&l.to_le_bytes());
    }
    w.extend_from_slice(&(pts.len() as u16).to_le_bytes());
    for p in pts.iter().map(|p| p) {
        w.extend_from_slice(&p.x.0.to_le_bytes());
        w.extend_from_slice(&p.y.0.to_le_bytes());
    }
    let arcos: Vec<(usize, i128)> = rad.iter().enumerate().filter(|(_, r)| r.x.0 != 0).map(|(i, r)| (i, r.x.0)).collect();
    w.extend_from_slice(&(arcos.len() as u16).to_le_bytes());
    for (i, r) in &arcos {
        w.extend_from_slice(&(*i as u16).to_le_bytes());
        w.extend_from_slice(&r.to_le_bytes());
    }
    w.push(n_croquis as u8);
    for (k, v) in pz[..n_croquis].iter().enumerate() {
        w.extend_from_slice(&profundidad(k).0.to_le_bytes());
        w.push((v.len() - 1) as u8);
        for p in &v[..v.len() - 1] {
            if p.tabla == OCT {
                w.push(b'A');
                for x in [p.ci as i64, p.ri as i64, p.inicio, p.cuantos] {
                    w.extend_from_slice(&(x as i16).to_le_bytes());
                }
            } else {
                w.push(b'R');
                for x in [p.inicio, p.inicio + p.paso] {
                    w.extend_from_slice(&(x as u16).to_le_bytes());
                }
            }
        }
    }
    // Los textos: el punto, la altura, la profundidad y las letras (la fuente es de todos: al leer
    // se vuelven a armar con la carga Glifo).
    w.push(1);
    w.extend_from_slice(&p_texto.to_le_bytes());
    w.extend_from_slice(&altura.0.to_le_bytes());
    w.extend_from_slice(&profundidad(n_croquis).0.to_le_bytes());
    w.push(contenido.len() as u8);
    w.extend_from_slice(contenido.as_bytes());
    // Leerlo de vuelta, de cero.
    let mut i = 3usize;
    let mut tomar = |n: usize| {
        let s = &w[i..i + n];
        i += n;
        s.to_vec()
    };
    let leer_i128 = |b: Vec<u8>| i128::from_le_bytes(b.try_into().unwrap());
    let m2 = Maya(u64::from_le_bytes(tomar(8).try_into().unwrap()));
    let lados2 = [leer_i128(tomar(16)), leer_i128(tomar(16)), leer_i128(tomar(16))];
    let np = u16::from_le_bytes(tomar(2).try_into().unwrap()) as usize;
    let pts2: Vec<P64> = (0..np).map(|_| Punto2::new(Q64(leer_i128(tomar(16))), Q64(leer_i128(tomar(16))))).collect();
    let na = u16::from_le_bytes(tomar(2).try_into().unwrap()) as usize;
    let mut rad2 = vec![P64::ORIGEN; rad.len()];
    for _ in 0..na {
        let e = u16::from_le_bytes(tomar(2).try_into().unwrap()) as usize;
        let r = Q64(leer_i128(tomar(16)));
        rad2[e] = P64::new(r, r);
    }
    let nc = tomar(1)[0] as usize;
    let mut pz3: Vec<Vec<Pedazo>> = Vec::new();
    let mut prof3 = Vec::new();
    for _ in 0..nc {
        prof3.push(Q64(leer_i128(tomar(16))));
        let n = tomar(1)[0] as usize;
        let mut v = Vec::new();
        for _ in 0..n {
            let kind = tomar(1)[0];
            if kind == b'A' {
                let x: Vec<i64> = (0..4).map(|_| i16::from_le_bytes(tomar(2).try_into().unwrap()) as i64).collect();
                v.push(Pedazo::vuelta_ref(OCT, PUNTOS, x[0] as usize, RADIOS, x[1] as usize, x[2], x[3], 0, 0));
            } else {
                let a = u16::from_le_bytes(tomar(2).try_into().unwrap()) as i64;
                let b = u16::from_le_bytes(tomar(2).try_into().unwrap()) as i64;
                v.push(Pedazo::recta(PUNTOS, a, b, 0, 0));
            }
        }
        v.push(punta_final(v.last().unwrap()));
        pz3.push(v);
    }
    let mut txt2 = Vec::new();
    for _ in 0..tomar(1)[0] {
        let p = u16::from_le_bytes(tomar(2).try_into().unwrap());
        let alt = Q64(leer_i128(tomar(16)));
        let prof = Q64(leer_i128(tomar(16)));
        let n = tomar(1)[0] as usize;
        let letras = String::from_utf8(tomar(n)).unwrap();
        for v in pedazos_de_texto(p, &letras, alt, &oct, &mut txt2) {
            pz3.push(v);
            prof3.push(prof);
        }
    }
    let bits3: Vec<SecuenciaBits> = pz3.iter().map(|v| SecuenciaBits { pedazos: v, bits: BITS }).collect();
    let mut bl3 = Bloque::default();
    for k in 0..pz3.len() {
        let (f, co) = (k / COLUMNAS, k % COLUMNAS);
        bl3.poner(f, co, 0, Cubo::secuencia_bits(k as u8, false));
        bl3.poner(f, co, 1, Cubo::suma(prof3[k], Q64::CERO, 1));
        bl3.poner(f, co, 2, Cubo::maya(m2, lados2));
    }
    let tablas3: [&[P64]; 4] = [&pts2, &oct, &rad2, &txt2];
    let datos3 = Datos { puntos: &tablas3, formas: &[], perfiles: &[], secuencias: &[], bits: &bits3 };
    let (mut iguales, mut n) = (0u64, 0u64);
    for t in (0..=bits_v.iter().map(|s| s.largo()).max().unwrap()).step_by(7) {
        iguales += (bl.leer_con(t, &datos) == bl3.leer_con(t, &datos3)) as u64;
        n += 1;
    }
    // El control: un cambio de 1 µm en la tabla releída (un punto; un radio) tiene que verse.
    let um = q64(1) / 1000;
    let mut pts_mal = pts2.clone();
    pts_mal[0].x.0 += um;
    let mut rad_mal = rad2.clone();
    let e_arco = rad2.iter().position(|r| r.x.0 != 0).unwrap();
    rad_mal[e_arco] = P64::new(Q64(rad2[e_arco].x.0 + um), Q64(rad2[e_arco].y.0 + um));
    let (mut distintas_p, mut distintas_r) = (0u64, 0u64);
    for t in (0..=bits_v.iter().map(|s| s.largo()).max().unwrap()).step_by(7) {
        let bien = bl.leer_con(t, &datos);
        let tp: [&[P64]; 4] = [&pts_mal, &oct, &rad2, &txt2];
        let tr: [&[P64]; 4] = [&pts2, &oct, &rad_mal, &txt2];
        distintas_p += (bien != bl3.leer_con(t, &Datos { puntos: &tp, formas: &[], perfiles: &[], secuencias: &[], bits: &bits3 })) as u64;
        distintas_r += (bien != bl3.leer_con(t, &Datos { puntos: &tr, formas: &[], perfiles: &[], secuencias: &[], bits: &bits3 })) as u64;
    }
    println!("\n  6. El código W: el cubo en {} bytes (palabra de maya, lados, la tabla del croquis, radios, {} pedazos de 5 a 9 bytes, y el texto: punto, altura, profundidad y «{contenido}»)", w.len(), pz[..n_croquis].iter().map(|v| v.len() - 1).sum::<usize>());
    println!("     leído de vuelta desde los bytes: pedazos iguales {} · {iguales} de {n} lecturas del bloque entero iguales bit a bit", pz3 == pz);
    println!("     control: 1 µm de más en un punto de la tabla releída da {distintas_p} lecturas distintas; 1 µm de más en un radio, {distintas_r} (la comparación ve lo que dice ver)");
    println!("     (el código G de lo mismo: {bytes_g} bytes, con 4 decimales y una cara por programa)");

    // ── El tiempo ──────────────────────────────────────────────────────────────
    let lecturas = 2_000_000i64;
    let largo = bits_v.iter().map(|s| s.largo()).max().unwrap();
    let mut acum = 0i128;
    let ini = Instant::now();
    for k in 0..lecturas {
        let s = bl.leer_con(black_box(k * 7919 % largo), &datos);
        acum ^= s.iter().flatten().flatten().fold(0, |a, &v| a ^ v);
    }
    let ns = ini.elapsed().as_nanos() as f64 / lecturas as f64;
    println!("\n  Tiempo por lectura: el bloque entero ({} carriles: croquis → profundidad → Maya) {ns:.1} ns, ~{:.1} por carril  [{}]", pz.len(), ns / pz.len() as f64, acum & 1);
}
