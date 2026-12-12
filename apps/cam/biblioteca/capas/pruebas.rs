//! Pruebas del proceso por capas: un DXF con las figuras mezcladas, sus capas con su ajuste, y
//! las dos salidas.

extern crate std;
use super::*;
use codigo_g::trayectoria::recorrer;
use croquis::codigo_w::{leer, Compensa, Operacion, Programa};
use croquis::cubo::{Buferes, Carril};
use croquis::{en_memoria, CeroValido, Croquis};
use motor::q64::Q64;
use motor::q64::Punto3;
// Las tablas que lee el tensor son Q64.
use motor::q64::Punto2;
use tensor::canales::{cargar_octavo, Tramo, OCTAVO};
use tensor::glifos::Trazo;
use tensor::maya::cara;
use tensor::secuencia::Pedazo;
use std::{boxed::Box, format, string::String, vec, vec::Vec};

fn nuevo<T: CeroValido>() -> &'static mut T {
    let palabras = core::mem::size_of::<T>() / 8 + 1;
    let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
    let bytes = unsafe { core::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
    en_memoria::<T>(bytes).unwrap()
}

/// Un DXF con las figuras mezcladas: los agujeros primero, el círculo en el medio del marco, y
/// una recta en una capa que el proceso no nombra.
fn dibujo() -> String {
    let mut t = String::from("  0\nSECTION\n  2\nENTITIES\n");
    for (x, y) in [(300, 50), (330, 50)] {
        t += &format!("  0\nPOINT\n  8\nAGUJEROS\n 10\n{x}\n 20\n{y}\n");
    }
    for (a, b) in [((30, 20), (110, 20)), ((120, 30), (120, 70))] {
        t += &format!("  0\nLINE\n  8\nMARCO\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
    }
    t += "  0\nCIRCLE\n  8\nCIRCULO\n 10\n250\n 20\n150\n 40\n20\n";
    for (a, b) in [((110, 80), (30, 80)), ((20, 70), (20, 30))] {
        t += &format!("  0\nLINE\n  8\nMARCO\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
    }
    for (c, a0, a1) in [((110, 30), 270, 360), ((110, 70), 0, 90), ((30, 70), 90, 180), ((30, 30), 180, 270)] {
        t += &format!("  0\nARC\n  8\nMARCO\n 10\n{}\n 20\n{}\n 40\n10\n 50\n{a0}\n 51\n{a1}\n", c.0, c.1);
    }
    t += "  0\nLINE\n  8\nNOTAS\n 10\n0\n 20\n0\n 11\n10\n 21\n10\n";
    t + "  0\nENDSEC\n  0\nEOF\n"
}

fn proceso() -> ProcesoCapas {
    let mut p = ProcesoCapas::nuevo([Q64::de_entero(400), Q64::de_entero(300), Q64::de_entero(18)], cara::ARRIBA);
    p.cambio = Cambio::Manual;
    let a = |operacion, prof: i64, herramienta, compensa, giro, avance: i64| Ajuste { operacion, prof: Q64::de_entero(-prof), herramienta, compensa, giro, avance: Q64::de_entero(avance) };
    p.agregar("MARCO", a(Operacion::Contorno, 6, 3, Compensa::Izquierda, 18000, 1200)).unwrap();
    p.agregar("CIRCULO", a(Operacion::Vaciado, 3, 5, Compensa::No, 18000, 1000)).unwrap();
    p.agregar("AGUJEROS", a(Operacion::Perforado, 18, 8, Compensa::No, 3000, 300)).unwrap();
    p
}

fn octavo() -> Vec<Punto2> {
    let mut oct = vec![Punto2::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();
    oct
}

fn codigo_g(c: &Croquis, prog: &Programa, oct: &[Punto2]) -> String {
    let mut pedazos = vec![Pedazo::lista(0, 0, 0, 0, 0); 512];
    let mut carriles = vec![Carril::default(); 32];
    let mut radios = vec![Punto2::ORIGEN; c.n_entidades];
    let mut letras = vec![Punto2::ORIGEN; 64];
    let mut tramos = vec![Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 }; 64];
    let mut trazos = vec![Trazo::default(); 16];
    let mut puntos = vec![Punto2::ORIGEN; c.n_puntos];
    let mut b = Buferes { pedazos: &mut pedazos, carriles: &mut carriles, radios: &mut radios, texto: &mut letras, tramos: &mut tramos, trazos: &mut trazos };
    let mut s = String::new();
    escribir_g(c, prog, oct, &mut b, &mut puntos, None, &mut s).unwrap();
    s
}

#[test]
fn del_dxf_al_croquis_por_capas() {
    let (oct, c) = (octavo(), nuevo::<Croquis>());
    let (prog, h) = dxf_a_croquis(dibujo().as_bytes(), &proceso(), &oct, c).unwrap();
    assert_eq!(h, Leido { figuras: 9, puntos: 2, sin_capa: 1 }, "la recta de NOTAS se deja afuera");
    // Las puntas compartidas: el marco es una sola cadena (8 puntas + 4 centros), el círculo su
    // centro, y los dos agujeros.
    assert_eq!(c.n_puntos, 12 + 1 + 2);
    // Cada figura en la capa del ajuste de su capa del dibujo.
    let ops: Vec<Operacion> = (0..c.n_entidades).map(|e| prog.ajuste(c.entidades[e].capa).operacion).collect();
    assert_eq!(ops.iter().filter(|o| **o == Operacion::Perforado).count(), 2);
    assert_eq!(ops.iter().filter(|o| **o == Operacion::Vaciado).count(), 1);
    assert_eq!(ops.iter().filter(|o| **o == Operacion::Contorno).count(), 8);
}

#[test]
fn las_salidas_siguen_el_orden_del_proceso() {
    let (oct, c) = (octavo(), nuevo::<Croquis>());
    let (prog, _) = dxf_a_croquis(dibujo().as_bytes(), &proceso(), &oct, c).unwrap();
    // El código G: en el orden del proceso (marco, círculo, agujeros), aunque el DXF traiga los
    // agujeros primero; con las herramientas del setup y la compensación sobre una recta.
    let g = codigo_g(c, &prog, &oct);
    assert!(g.contains("(herramientas del setup: T3 · T5 · T8)"), "{g}");
    let pos = |x: &str| g.find(x).unwrap_or_else(|| panic!("falta {x}\n{g}"));
    assert!(pos("herramienta T3") < pos("herramienta T5") && pos("herramienta T5") < pos("herramienta T8"));
    assert!(g.lines().any(|l| l.starts_with("G41 D3 G1 ")), "{g}");
    assert_eq!(g.matches("G81 ").count(), 2);
    assert!(g.contains("(vaciado a 3 mm con la T5 del setup; solo el borde, las pasadas las arma el CNC"), "sin enchufe, el borde\n{g}");
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |_| {}).unwrap_or_else(|e| panic!("{e}\n{g}"));
    // El código W: escrito y vuelto a leer, los mismos ajustes en el mismo orden.
    let mut w = String::new();
    escribir_w(c, &prog, &mut w).unwrap();
    let d = nuevo::<Croquis>();
    let prog2 = leer(&w, d).unwrap();
    assert_eq!(c.n_entidades, d.n_entidades, "{w}");
    // Las entidades salen agrupadas por capa en el orden del proceso: las mismas operaciones.
    let ops = |c: &Croquis, p: &Programa| -> Vec<Operacion> { (0..c.n_entidades).map(|e| p.ajuste(c.entidades[e].capa).operacion).collect() };
    let (mut a, mut b) = (ops(c, &prog), ops(d, &prog2));
    a.sort_by_key(|o| *o as u8);
    b.sort_by_key(|o| *o as u8);
    assert_eq!(a, b, "{w}");
    assert_eq!(codigo_g(d, &prog2, &oct), g, "el código G del código W releído es el mismo");
}

#[test]
fn una_capa_del_dibujo_varias_veces_en_el_proceso() {
    // El marco se vacía a 3 mm y después se recorta pasante: las mismas figuras en dos capas.
    let mut p = proceso();
    p.agregar("MARCO", Ajuste { operacion: Operacion::Contorno, prof: Q64::de_entero(-19), ..Ajuste::INICIAL }).unwrap();
    let (oct, c) = (octavo(), nuevo::<Croquis>());
    let (prog, h) = dxf_a_croquis(dibujo().as_bytes(), &p, &oct, c).unwrap();
    assert_eq!(h, Leido { figuras: 9, puntos: 2, sin_capa: 1 }, "cada figura del dibujo cuenta una vez");
    assert_eq!(c.n_entidades, 8 + 1 + 2 + 8, "el marco, dos veces");
    assert_eq!(c.n_puntos, 15, "con los mismos puntos");
    let g = codigo_g(c, &prog, &oct);
    let a6 = g.find("(contorno a 6 mm").unwrap();
    let a19 = g.find("(contorno a 19 mm").unwrap_or_else(|| panic!("{g}"));
    assert!(a6 < g.find("(perforado").unwrap() && g.find("(perforado").unwrap() < a19, "en el orden del proceso\n{g}");
}

#[test]
fn del_proceso_de_siempre_al_proceso_por_capas() {
    use crate::proceso::{Operacion as Op, Proceso, Profundidad, TipoOperacion};
    use fijos::nombre::Nombre;
    use taller::biblioteca::Biblioteca;
    let mut p = Proceso::default();
    let op = |tipo, capa: &str, t, prof| {
        let mut o = Op::nueva(tipo, Nombre::nuevo(capa), t);
        o.profundidad = prof;
        o
    };
    p.operaciones.agregar(op(TipoOperacion::Vaciado, "CIRCULO", 2, Profundidad::Fija(Q64::de_entero(3)))).unwrap();
    p.operaciones.agregar(op(TipoOperacion::ContornoExterior, "MARCO", 2, Profundidad::Pasante)).unwrap();
    p.operaciones.agregar(op(TipoOperacion::Perforado, "AGUJEROS", 4, Profundidad::Pasante)).unwrap();
    p.operaciones.agregar(op(TipoOperacion::Planeado, "", 1, Profundidad::Fija(Q64::UNO))).unwrap();
    p.operaciones.agregar(op(TipoOperacion::Grabado, "", 5, Profundidad::Fija(Q64::UNO))).unwrap();
    p.operaciones.agregar(op(TipoOperacion::Perforado, "AGUJEROS", 99, Profundidad::Fija(Q64::de_entero(5)))).unwrap();
    let bib = Biblioteca::de_fabrica();
    // Con el setup compartido: las herramientas con el giro y el avance de su ficha.
    let (r, h) = desde_proceso(&p, &bib, true).unwrap();
    assert_eq!(h, Traducido { capas: 4, sin_traducir: 1, sin_capa: 1, sin_ficha: 1 });
    let k = r.capas();
    assert_eq!((k[0].ajuste.operacion, k[0].ajuste.prof, k[0].ajuste.herramienta), (Operacion::Vaciado, Q64::de_entero(-3), 2));
    let pasante = Q64(-(p.material.espesor + p.setup.sobrepasada).0);
    assert_eq!((k[1].ajuste.operacion, k[1].ajuste.prof, k[1].ajuste.compensa), (Operacion::Contorno, pasante, Compensa::No), "el lado, del operador");
    let f4 = bib.buscar(4).unwrap().corte;
    assert_eq!((k[2].ajuste.herramienta, k[2].ajuste.giro, k[2].ajuste.avance), (4, f4.rpm, f4.avance));
    assert_eq!((k[3].ajuste.herramienta, k[3].ajuste.giro), (99, 0), "sin ficha: el número, sin giro ni avance");
    assert_eq!(r.cara, cara::ARRIBA);
    // Sin el setup compartido: ninguna herramienta.
    let (r, _) = desde_proceso(&p, &bib, false).unwrap();
    assert!(r.capas().iter().all(|c| c.ajuste.herramienta == 0 && c.ajuste.giro == 0));
}

#[test]
fn de_las_figuras_ya_leidas_da_lo_mismo_que_del_dxf() {
    use crate::proceso::PuntoCapa;
    use dibujo::dxf::{leer as leer_dxf, ItemDxf};
    let (mut elementos, mut puntos) = (Vec::new(), Vec::new());
    leer_dxf(dibujo().as_bytes(), |i| match i {
        ItemDxf::Figura(e) => elementos.push(e),
        ItemDxf::Punto { p, capa, .. } => puntos.push(PuntoCapa { p, capa }),
    })
    .unwrap();
    let oct = octavo();
    let (c, d) = (nuevo::<Croquis>(), nuevo::<Croquis>());
    let (prog, _) = dxf_a_croquis(dibujo().as_bytes(), &proceso(), &oct, c).unwrap();
    let (prog2, h) = figuras_a_croquis(&elementos, &puntos, &proceso(), &oct, d).unwrap();
    assert_eq!(h, Leido { figuras: 9, puntos: 2, sin_capa: 1 });
    // Los puntos sueltos van después de las figuras: el croquis es otro, el código G el mismo.
    assert_eq!(codigo_g(d, &prog2, &oct), codigo_g(c, &prog, &oct));
}

#[test]
fn todo_de_una_vez_en_el_espacio() {
    use crate::proceso::{Operacion as Op, Proceso, Profundidad, PuntoCapa, TipoOperacion};
    use dibujo::dxf::{leer as leer_dxf, ItemDxf};
    use fijos::nombre::Nombre;
    use taller::biblioteca::Biblioteca;
    let (mut elementos, mut puntos) = (Vec::new(), Vec::new());
    leer_dxf(dibujo().as_bytes(), |i| match i {
        ItemDxf::Figura(e) => elementos.push(e),
        ItemDxf::Punto { p, capa, .. } => puntos.push(PuntoCapa { p, capa }),
    })
    .unwrap();
    let mut p = Proceso::default();
    for (tipo, capa, t, prof) in [(TipoOperacion::Vaciado, "CIRCULO", 2, Profundidad::Fija(Q64::de_entero(3))), (TipoOperacion::ContornoExterior, "MARCO", 1, Profundidad::Pasante), (TipoOperacion::Perforado, "AGUJEROS", 4, Profundidad::Pasante)] {
        let mut o = Op::nueva(tipo, Nombre::nuevo(capa), t);
        o.profundidad = prof;
        p.operaciones.agregar(o).unwrap();
    }
    // El espacio, en un bloque de bytes que empieza desalineado a propósito.
    let mut bytes = vec![0u8; bytes_memoria() + 1];
    assert!(Espacio::en(&mut bytes[1..bytes_memoria() / 2]).is_none(), "si no alcanza, no");
    let mut esp = Espacio::en(&mut bytes[1..]).unwrap();
    let mut buf = vec![0u8; 1 << 16];
    let mut g = EnBytes::nuevo(&mut buf);
    let bib = Biblioteca::de_fabrica();
    let (pc, t) = desde_proceso(&p, &bib, true).unwrap();
    let r = generar(&mut esp, &pc, &bib, &elementos, &puntos, &mut g).unwrap();
    let n = g.n;
    let texto = core::str::from_utf8(&buf[..n]).unwrap();
    assert_eq!((t.capas, r.leido.figuras, r.leido.puntos, r.resumen.agujeros, r.resumen.cambios), (3, 9, 2, 2, 3), "{texto}");
    assert!(texto.contains("(herramientas del setup: T2 · T1 · T4)"), "{texto}");
    recorrer(texto.as_bytes(), Punto3::ORIGEN, Q64::CERO, |_| {}).unwrap();
    // El código W del mismo croquis.
    let mut w = String::new();
    escribir_w(esp.croquis, &r.programa, &mut w).unwrap();
    assert!(w.starts_with("CW 1"), "{w}");
    // Si el programa no entra, lo dice.
    let mut chico = [0u8; 64];
    let mut g = EnBytes::nuevo(&mut chico);
    let e = generar(&mut esp, &pc, &bib, &elementos, &puntos, &mut g).unwrap_err();
    assert!(g.lleno && matches!(e, ErrorCapas::Salida(ErrorSalida::Texto)), "{e}");
}

/// Genera con el proceso de la app (vaciados con el setup del taller) desde un DXF.
fn generar_dxf(dxf: &str, ops: &[(crate::proceso::TipoOperacion, &str, u32, i64)]) -> (String, Generado) {
    use crate::proceso::{Operacion as Op, Proceso, Profundidad, PuntoCapa};
    use dibujo::dxf::{leer as leer_dxf, ItemDxf};
    use fijos::nombre::Nombre;
    use taller::biblioteca::Biblioteca;
    let (mut elementos, mut puntos) = (Vec::new(), Vec::new());
    leer_dxf(dxf.as_bytes(), |i| match i {
        ItemDxf::Figura(e) => elementos.push(e),
        ItemDxf::Punto { p, capa, .. } => puntos.push(PuntoCapa { p, capa }),
    })
    .unwrap();
    let mut p = Proceso::default();
    for &(tipo, capa, t, prof) in ops {
        let mut o = Op::nueva(tipo, Nombre::nuevo(capa), t);
        o.profundidad = Profundidad::Fija(Q64::de_entero(prof));
        p.operaciones.agregar(o).unwrap();
    }
    let bytes: &'static mut [u8] = Vec::leak(vec![0u8; bytes_memoria()]);
    let mut esp = Espacio::en(bytes).unwrap();
    let buf: &'static mut [u8] = Vec::leak(vec![0u8; 8 << 20]);
    let mut g = EnBytes::nuevo(buf);
    let bib = Biblioteca::de_fabrica();
    let (pc, _) = desde_proceso(&p, &bib, true).unwrap();
    let r = generar(&mut esp, &pc, &bib, &elementos, &puntos, &mut g).unwrap();
    let n = g.n;
    (String::from(core::str::from_utf8(&g.buf[..n]).unwrap()), r)
}

/// Lo que corta (G1/G2/G3 por debajo de la superficie) en la parte del programa de una capa.
fn cortes(g: &str, desde: &str) -> Vec<Punto3> {
    use codigo_g::trayectoria::TipoMovimiento;
    let i = g.find(desde).unwrap_or_else(|| panic!("falta {desde}\n{g}"));
    let mut v = Vec::new();
    let mut linea_desde = g[..i].lines().count() as u32;
    linea_desde = linea_desde.max(1);
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
        if m.linea >= linea_desde && m.tipo != TipoMovimiento::Rapido {
            let k = ((m.longitud.0 >> 62) as i64).max(1);
            for j in 0..=k {
                let p = m.tramo.evaluar(Q64::de_fraccion(j, k));
                if p.z.0 < 0 {
                    v.push(p);
                }
            }
        }
    })
    .unwrap_or_else(|e| panic!("{e}\n{g}"));
    v
}

fn dist(p: Punto3, cx: i64, cy: i64) -> f64 {
    let (dx, dy) = ((p.x.0 - ((cx as i128) << 64)) as f64 / 18_446_744_073_709_551_616.0, (p.y.0 - ((cy as i128) << 64)) as f64 / 18_446_744_073_709_551_616.0);
    (dx * dx + dy * dy).sqrt()
}

#[test]
fn el_vaciado_con_herramienta_arma_sus_pasadas() {
    use crate::proceso::TipoOperacion;
    // El círculo de radio 20 en (250, 150), con la T2 (fresa de 3 mm, paso en Z 0,5) a 3 mm.
    let (g, r) = generar_dxf(&dibujo(), &[(TipoOperacion::Vaciado, "CIRCULO", 2, 3)]);
    assert_eq!((r.vaciados, r.vaciados_con_borde), (1, 0), "{g}");
    assert!(g.contains("(vaciado a 3 mm con la T2 del setup; las pasadas del generador de trayectorias"), "{g}");
    let v = cortes(&g, "(vaciado");
    assert!(v.len() > 1000, "muchas pasadas: {}", v.len());
    let lejos = v.iter().map(|&p| dist(p, 250, 150)).fold(0.0, f64::max);
    assert!((lejos - 18.5).abs() < 0.01, "el acabado llega a 20 − 1,5 y no pasa: {lejos}");
    let fondo = v.iter().map(|p| p.z.0).min().unwrap();
    assert_eq!(fondo, Q64::de_entero(-3).0, "hasta la profundidad, ni un bit más");
    // Pasadas en Z de 0,5: seis niveles.
    let mut niveles: Vec<i128> = v.iter().map(|p| p.z.0).filter(|z| v.iter().filter(|q| q.z.0 == *z).count() > 50).collect();
    niveles.sort();
    niveles.dedup();
    assert_eq!(niveles.len(), 6, "{niveles:?}");
}

#[test]
fn el_vaciado_respeta_la_isla() {
    use crate::proceso::TipoOperacion;
    // Una cajera de 100 × 60 con una isla redonda de radio 10 en el medio, en la misma capa.
    let mut t = String::from("  0\nSECTION\n  2\nENTITIES\n");
    for (a, b) in [((0, 0), (100, 0)), ((100, 0), (100, 60)), ((100, 60), (0, 60)), ((0, 60), (0, 0))] {
        t += &format!("  0\nLINE\n  8\nCAJERA\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
    }
    t += "  0\nCIRCLE\n  8\nCAJERA\n 10\n50\n 20\n30\n 40\n10\n  0\nENDSEC\n  0\nEOF\n";
    let (g, r) = generar_dxf(&t, &[(TipoOperacion::Vaciado, "CAJERA", 1, 2)]);
    assert_eq!(r.vaciados, 1, "{g}");
    let v = cortes(&g, "(vaciado");
    let cerca = v.iter().map(|&p| dist(p, 50, 30)).fold(f64::MAX, f64::min);
    assert!((cerca - 13.0).abs() < 0.01, "la fresa de 6 mm no entra en la isla de radio 10: {cerca}");
    for p in &v {
        let (x, y) = (p.x.0 as f64 / 18_446_744_073_709_551_616.0, p.y.0 as f64 / 18_446_744_073_709_551_616.0);
        assert!(x >= 2.999 && x <= 97.001 && y >= 2.999 && y <= 57.001, "adentro del borde: {x} {y}");
    }
}

#[test]
fn sin_ficha_o_sin_lugar_el_vaciado_sale_con_el_borde() {
    use crate::proceso::TipoOperacion;
    // La T99 no está en la biblioteca.
    let (g, r) = generar_dxf(&dibujo(), &[(TipoOperacion::Vaciado, "CIRCULO", 99, 3)]);
    assert_eq!((r.vaciados, r.vaciados_con_borde), (0, 1));
    assert!(g.contains("(la T99 no está en la biblioteca del taller: solo el borde)"), "{g}");
    assert!(g.contains("G3 X230.0000 Y150.0000 I-20.0000 J0.0000"), "el borde\n{g}");
    // Un círculo de radio 2 con la fresa de 6 mm: no entra; nada a medias, el motivo y el borde.
    let t = "  0\nSECTION\n  2\nENTITIES\n  0\nCIRCLE\n  8\nCHICO\n 10\n50\n 20\n50\n 40\n2\n  0\nENDSEC\n  0\nEOF\n";
    let (g, r) = generar_dxf(t, &[(TipoOperacion::Vaciado, "CHICO", 1, 3)]);
    assert_eq!((r.vaciados, r.vaciados_con_borde), (0, 1), "{g}");
    assert!(g.contains("(el vaciado no se pudo armar: la herramienta no cabe"), "{g}");
    let despues = &g[g.find("(el vaciado no se pudo armar").unwrap()..];
    assert!(despues.contains("G3 X48.0000 Y50.0000 I-2.0000 J0.0000"), "el borde\n{g}");
    assert_eq!(g.matches("G1 Z").count(), 1, "una sola bajada: la del borde (nada a medias)\n{g}");
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |_| {}).unwrap();
}

#[test]
fn la_lista_de_capas_se_propone_se_guarda_y_se_lee() {
    use fijos::nombre::Nombre;
    use taller::biblioteca::Biblioteca;
    let mut l = ListaCapas::nueva([Q64::de_entero(400), Q64::de_entero(300), Q64::de_entero(18)]);
    let capas = [("MARCO EXTERIOR", 8, 0), ("AGUJEROS", 0, 2), ("REBAJE", 4, 0), ("TEXTO", 12, 0), ("VACIA", 0, 0), ("BISAGRAS", 0, 4)];
    l.proponer(capas.iter().map(|&(n, f, p)| (Nombre::nuevo(n), f, p))).unwrap();
    let ops: Vec<(&str, Operacion, bool)> = l.filas().iter().map(|f| (f.capa.como_str(), f.operacion, f.pasante)).collect();
    assert_eq!(ops, [("MARCO EXTERIOR", Operacion::Contorno, true), ("AGUJEROS", Operacion::Perforado, true), ("REBAJE", Operacion::Vaciado, false), ("TEXTO", Operacion::Grabado, false), ("BISAGRAS", Operacion::Perforado, true)], "la capa sin nada no entra");
    // Ordenar: el rebaje primero; quitar el texto; herramientas.
    assert_eq!(l.mover(2, true), Some(1));
    assert_eq!(l.mover(1, true), Some(0));
    assert_eq!(l.mover(0, true), None);
    l.quitar(3);
    l.fila_mut(0).unwrap().herramienta = 2;
    l.fila_mut(1).unwrap().herramienta = 1;
    l.fila_mut(1).unwrap().compensa = Compensa::Derecha;
    l.fila_mut(2).unwrap().herramienta = 77;
    l.cambio = Cambio::Manual;
    // Guardar y leer: lo mismo.
    let mut t = String::new();
    l.escribir(&mut t).unwrap();
    assert_eq!(ListaCapas::leer(&t), Ok(l), "{t}");
    assert!(t.contains("CAPA contorno pasante T1 derecha MARCO EXTERIOR\n"), "el nombre con espacios, al final\n{t}");
    // El proceso: la profundidad pasante, y el giro de la ficha.
    let (p, sin_ficha) = l.a_proceso(&Biblioteca::de_fabrica()).unwrap();
    assert_eq!(sin_ficha, 1, "la T77");
    let k = p.capas();
    assert_eq!(k[0].ajuste.operacion, Operacion::Vaciado);
    assert_eq!(k[1].ajuste.prof, Q64(-(Q64::de_entero(18) + Q64::MEDIO).0));
    assert_eq!((k[1].ajuste.giro, k[1].ajuste.compensa), (12_000, Compensa::Derecha));
    assert_eq!(p.cambio, Cambio::Manual);
    // Lo que no se entiende, con su línea.
    assert_eq!(ListaCapas::leer("CAPAS 1\nCAPA fresar 3 T0 no X\n").unwrap_err().linea, 2);
    assert!(ListaCapas::leer("BLOQUE 1 2 3\n").is_err(), "sin la versión");
}

/// Un espacio de trabajo para las pruebas.
fn espacio() -> Espacio<'static> {
    Espacio::en(Vec::leak(vec![0u8; bytes_memoria()])).unwrap()
}

#[test]
fn la_vista_lee_los_cubos_en_cada_cara() {
    // El dibujo armado desde el DXF, su código W, y leído de vuelta en otro espacio.
    let mut a = espacio();
    let (prog, _) = dxf_a_croquis(dibujo().as_bytes(), &proceso(), a.octavo, a.croquis).unwrap();
    let mut w = String::new();
    escribir_w(a.croquis, &prog, &mut w).unwrap();
    let mut b = espacio();
    let prog2 = leer_w(&mut b, &w).unwrap();
    // Las seis caras de la cruz; arriba mide 400 × 300.
    let v: Vec<CaraVista> = caras(&prog2).collect();
    assert_eq!(v.len(), 6);
    let arriba = v.iter().find(|c| c.cara == cara::ARRIBA).unwrap();
    assert_eq!(arriba.medidas, [400i128 << 64, 300i128 << 64]);
    // Todo lo que se dibuja cae en la cara de arriba; el círculo a radio 20 de su centro.
    let (o, d) = (arriba.origen, arriba.medidas);
    let mut agujeros = 0;
    let mut radio_max = 0.0f64;
    let mut radio_min = f64::MAX;
    let n = trazos(&mut b, &prog2, |t| {
        for p in [t.a, t.b] {
            assert!(p.x.0 >= o[0] && p.x.0 <= o[0] + d[0] && p.y.0 >= o[1] && p.y.0 <= o[1] + d[1], "{t:?}");
        }
        if t.agujero {
            agujeros += 1;
        }
        if t.operacion == Operacion::Vaciado {
            let r = dist(Punto3::new(Q64(t.a.x.0 - o[0]), Q64(t.a.y.0 - o[1]), Q64::CERO), 250, 150);
            radio_max = radio_max.max(r);
            radio_min = radio_min.min(r);
        }
    })
    .unwrap();
    assert_eq!((n, agujeros), (4, 2), "el marco, el círculo y los dos agujeros");
    assert!((radio_max - 20.0).abs() < 1e-3 && (radio_min - 20.0).abs() < 1e-3, "{radio_min} {radio_max}");
    // Desde el código W leído, el mismo código G que desde el dibujo.
    let bib = taller::biblioteca::Biblioteca::de_fabrica();
    let (mut g1, mut g2) = (String::new(), String::new());
    escribir_desde_croquis(&mut a, &prog, &bib, &mut g1).unwrap();
    escribir_desde_croquis(&mut b, &prog2, &bib, &mut g2).unwrap();
    assert_eq!(g1, g2);
}

#[test]
fn cambiar_una_cota_en_el_codigo_w_mueve_lo_que_se_dibuja() {
    let texto = include_str!("../../../../modulos/croquis/examples/programas/frente_de_cajon.cw");
    let cambiado = texto.replace("DH l1 r0 360", "DH l1 r0 300");
    let maximo_x = |t: &str| {
        let mut e = espacio();
        let prog = leer_w(&mut e, t).unwrap_or_else(|er| panic!("línea {}: {}", er.linea, er.que));
        let arriba = caras(&prog).find(|c| c.cara == cara::ARRIBA).unwrap();
        let mut x = i128::MIN;
        trazos(&mut e, &prog, |t| {
            for p in [t.a, t.b] {
                let dentro = p.y.0 >= arriba.origen[1] && p.y.0 <= arriba.origen[1] + arriba.medidas[1];
                if dentro && p.x.0 >= arriba.origen[0] && p.x.0 <= arriba.origen[0] + arriba.medidas[0] {
                    x = x.max(p.x.0 - arriba.origen[0]);
                }
            }
        })
        .unwrap();
        x
    };
    let (antes, despues) = (maximo_x(texto), maximo_x(&cambiado));
    assert!(antes > despues, "la cota más corta acorta lo dibujado: {antes} → {despues}");
    let corrido = (antes - despues) as f64 / 18_446_744_073_709_551_616.0;
    assert!((corrido - 60.0).abs() < 1e-3, "360 → 300: 60 mm, {corrido}");
    // Un error, con su línea.
    let mut e = espacio();
    let er = leer_w(&mut e, "CW 1\nBLOQUE 100 100 18\nTORNEAR 3\n").unwrap_err();
    assert_eq!(er.linea, 3, "{}", er.que);
}
