//! El contorno por el procedimiento contra el de `trayectorias`: el mismo texto, renglón por
//! renglón, en lo que ya pasó (y que eso de verdad vaya por el procedimiento).

extern crate std;
use super::*;
use crate::generador::{escritor, EntradaSalida, Esquinas, Guia, PasadasXY, TipoCompensacion};
use fijos::nombre::Nombre;
use std::string::String;
use std::vec::Vec;

fn n(v: i64) -> Q64 {
    Q64::de_entero(v)
}

fn q(v: i64, d: i64) -> Q64 {
    Q64::de_fraccion(v, d)
}

fn pt(x: Q64, y: Q64) -> Punto2 {
    Punto2::new(x, y)
}

fn linea(a: Punto2, b: Punto2) -> Elemento {
    Elemento { figura: Figura::Linea { a, b }, capa: Nombre::VACIO, entidad: 0 }
}

fn arco(c: Punto2, r: Q64, ang: Q64, barrido: Q64) -> Elemento {
    Elemento { figura: Figura::Arco { c, r, ang, barrido }, capa: Nombre::VACIO, entidad: 0 }
}

/// Un rectángulo (a, b) con esquinas de radio `r` (0: vivas), antihorario.
fn redondeado(a: Punto2, b: Punto2, r: Q64) -> Vec<Elemento> {
    let (x0, y0, x1, y1) = (a.x, a.y, b.x, b.y);
    let mut v = std::vec![linea(pt(x0 + r, y0), pt(x1 - r, y0))];
    if r > Q64::CERO {
        v.push(arco(pt(x1 - r, y0 + r), r, -Q64::PI_2, Q64::PI_2));
    }
    v.push(linea(pt(x1, y0 + r), pt(x1, y1 - r)));
    if r > Q64::CERO {
        v.push(arco(pt(x1 - r, y1 - r), r, Q64::CERO, Q64::PI_2));
    }
    v.push(linea(pt(x1 - r, y1), pt(x0 + r, y1)));
    if r > Q64::CERO {
        v.push(arco(pt(x0 + r, y1 - r), r, Q64::PI_2, Q64::PI_2));
    }
    v.push(linea(pt(x0, y1 - r), pt(x0, y0 + r)));
    if r > Q64::CERO {
        v.push(arco(pt(x0 + r, y0 + r), r, Q64::PI, Q64::PI_2));
    }
    v
}

/// Las piezas: un rectángulo vivo, uno redondeado con una isla redonda adentro, un círculo entero,
/// una línea abierta con un arco, un arco chico (que con pocos decimales va en cuerdas o no se
/// escribe), una figura más chica que la resolución y medidas en tercios.
fn piezas() -> Vec<(&'static str, Vec<Elemento>)> {
    // Dos contornos más juntos que la fresa: el offset de cada uno se corta junto al otro y queda
    // en recorridos abiertos.
    let mut dos = redondeado(pt(n(0), n(0)), pt(n(20), n(20)), Q64::CERO);
    dos.extend(redondeado(pt(n(22), n(5)), pt(n(40), n(15)), Q64::CERO));
    let mut circulo_y_caja = std::vec![arco(pt(n(10), n(10)), n(10), Q64::CERO, Q64::TAU)];
    circulo_y_caja.extend(redondeado(pt(n(22), n(5)), pt(n(40), n(15)), n(2)));
    // Una caja con una vecina pegada a cada punta: su offset se corta en dos recorridos abiertos
    // largos que se reparten los puentes según su largo (la 71 × 55, con 3 puentes, queda justo
    // en el centésimo).
    let con_vecinas = |largo: i64, alto: i64| {
        let mut e = redondeado(pt(n(0), n(0)), pt(n(largo), n(alto)), Q64::CERO);
        e.extend(redondeado(pt(n(-12), n(5)), pt(n(-2), n(15)), Q64::CERO));
        e.extend(redondeado(pt(n(largo + 2), n(5)), pt(n(largo + 12), n(15)), Q64::CERO));
        e
    };
    let mut isla = redondeado(pt(n(0), n(0)), pt(n(80), n(50)), n(8));
    isla.push(arco(pt(n(40), n(25)), n(10), Q64::CERO, Q64::TAU));
    std::vec![
        ("rectángulo", redondeado(pt(n(10), n(10)), pt(n(60), n(40)), Q64::CERO)),
        ("redondeado con isla", isla),
        ("círculo", std::vec![arco(pt(n(20), n(20)), n(15), Q64::CERO, Q64::TAU)]),
        ("abierta", std::vec![linea(pt(n(0), n(0)), pt(n(30), n(0))), arco(pt(n(30), n(10)), n(10), -Q64::PI_2, Q64::PI), linea(pt(n(30), n(20)), pt(n(5), n(25)))]),
        ("arco chico", std::vec![linea(pt(n(0), n(0)), pt(n(10), n(0))), arco(pt(n(10), q(3, 100)), q(3, 100), -Q64::PI_2, Q64::PI), linea(pt(n(10), q(6, 100)), pt(n(0), q(6, 100))), linea(pt(n(0), q(6, 100)), pt(n(0), n(0)))]),
        ("más chica que la resolución", std::vec![linea(pt(n(5), n(5)), pt(n(5) + q(3, 10_000), n(5)))]),
        ("tercios", redondeado(pt(q(1, 3), q(2, 3)), pt(q(100, 3), q(71, 7)), q(5, 3))),
        // Las juntas no se tocan justo (menos de la tolerancia de unión, más que la resolución).
        ("juntas flojas", std::vec![linea(pt(n(0), n(0)), pt(n(20), n(0))), linea(pt(n(20) + q(6, 10_000), n(0)), pt(n(20), n(10))), linea(pt(n(20), n(10) + q(4, 10_000)), pt(n(0), n(10))), linea(pt(n(0), n(10)), pt(n(0), q(7, 10_000)))]),
        // Un pedacito de menos de media micra en el medio.
        ("un pedacito", std::vec![linea(pt(n(0), n(0)), pt(n(10), n(0))), linea(pt(n(10), n(0)), pt(n(10) + q(3, 10_000_000), n(0))), linea(pt(n(10) + q(3, 10_000_000), n(0)), pt(n(10), n(5))), linea(pt(n(10), n(5)), pt(n(0), n(0)))]),
        // Esquinas de radio 0,03: con pocos decimales son una recta.
        ("esquinas chicas", redondeado(pt(n(0), n(0)), pt(n(30), n(20)), q(3, 100))),
        // Con rampa: más corta que la bajada (idas y vueltas, o varias vueltas de hélice).
        ("abierta corta", std::vec![linea(pt(n(0), n(0)), pt(q(7, 3), n(1)))]),
        // Cada ida baja 1/7 en 3 mm: con bajada a 100/3 el avance inclinado da 700 justo.
        ("recta de 3", std::vec![linea(pt(n(0), n(0)), pt(n(3), n(0)))]),
        // Mide justo dos puentes (con la fresa de 19/3), y la cuenta da una nada de menos: los
        // tiene igual.
        ("círculo de dos puentes justos", std::vec![arco(pt(n(40), n(40)), Q64(203_555_074_894_218_751_701), Q64::CERO, Q64::TAU)]),
        // Compensadas: una muesca más angosta que la fresa (no entra en ella), una punta aguda, y
        // una más chica que la fresa por dentro (no entra en ningún lado).
        ("muesca", std::vec![linea(pt(n(0), n(0)), pt(n(40), n(0))), linea(pt(n(40), n(0)), pt(n(40), n(30))), linea(pt(n(40), n(30)), pt(n(22), n(30))), linea(pt(n(22), n(30)), pt(n(22), n(15))), linea(pt(n(22), n(15)), pt(n(18), n(15))), linea(pt(n(18), n(15)), pt(n(18), n(30))), linea(pt(n(18), n(30)), pt(n(0), n(30))), linea(pt(n(0), n(30)), pt(n(0), n(0)))]),
        ("punta aguda", std::vec![linea(pt(n(0), n(0)), pt(n(50), n(8))), linea(pt(n(50), n(8)), pt(n(0), n(16))), linea(pt(n(0), n(16)), pt(n(0), n(0)))]),
        ("más chica que la fresa", redondeado(pt(n(0), n(0)), pt(n(4), n(4)), Q64::CERO)),
        ("dos juntos", dos),
        ("larga con dos vecinas", con_vecinas(120, 20)),
        ("alta con dos vecinas", con_vecinas(71, 55)),
        ("círculo y caja juntos", circulo_y_caja),
        ("círculo chico", std::vec![arco(pt(n(5), n(5)), q(4, 3), Q64::CERO, -Q64::TAU)]),
    ]
}

fn programa(nuevo: bool, figs: &[Elemento], p: &ParametrosCorte) -> Result<(String, Cortado), ErrorGenerar> {
    let mut e = figs.to_vec();
    let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
    let mut g = String::new();
    let mut s = |l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap());
    let mut w = escritor(&mut s as &mut dyn FnMut(&[u8]), p.decimales);
    let puntos = [pt(n(70), n(70)), pt(q(1, 3), n(75))];
    let r = if nuevo { cortar(&mut e, &mut c, &puntos, p, &mut w) } else { crate::generador::cortar(&mut e, &mut c, &puntos, p, &mut w) };
    drop(w);
    r.map(|r| (g, r))
}

/// Parámetros de lo que ya pasó: sin puentes, sin entradas; con y sin plano de avance, acabado en
/// Z, un solo nivel y medidas en tercios (cada uno con y sin rampa).
fn parametros() -> Vec<ParametrosCorte> {
    let base = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), rampa: false, ..ParametrosCorte::default() };
    std::vec![
        base,
        ParametrosCorte { z_avance: Some(q(5, 2)), profundidad: q(65, 10), ..base },
        ParametrosCorte { pasadas_z_acabado: 2, paso_z_acabado: q(3, 10), ..base },
        ParametrosCorte { paso_z: Q64::CERO, ..base },
        ParametrosCorte { profundidad: q(20, 3), paso_z: q(7, 3), z_superficie: q(-1, 3), avance: q(2000, 3), ..base },
        ParametrosCorte { profundidad: n(30), paso_z: n(12), avance_z: n(300), ..base },
        ParametrosCorte { avance_z: q(100, 3), avance: n(1000), ..base },
        // El plano de avance bajo (por debajo de la superficie) y dos niveles casi iguales.
        ParametrosCorte { z_avance: Some(n(-3)), ..base },
        ParametrosCorte { pasadas_z_acabado: 1, paso_z_acabado: q(1, 100_000), ..base },
        // Se suelta: con puentes (los que entran), varios niveles debajo de su punta.
        ParametrosCorte { puentes: 4, espesor: n(6), ..base },
        ParametrosCorte { puentes: 3, espesor: n(6), ..base },
        // El offset: esquinas agudas o vivas, otra fresa, el acabado solo al fondo.
        ParametrosCorte { esquinas: Esquinas::Agudas, diametro: n(10), ..base },
        ParametrosCorte { esquinas: Esquinas::Ninguna, diametro: q(7, 2), ..base },
        ParametrosCorte { pasadas: PasadasXY { acabado: 1, acabado_solo_al_fondo: true, ..PasadasXY::UNA }, ..base },
        // Pasadas laterales y sobremetal.
        ParametrosCorte { pasadas: PasadasXY::nuevas(2, n(2), 1, q(1, 4), true).unwrap(), sobremetal_pared: q(1, 5), ..base },
        ParametrosCorte { pasadas: PasadasXY::nuevas(3, q(7, 3), 0, Q64::CERO, false).unwrap(), puentes: 2, espesor: n(6), ..base },
        // Entradas y salidas: recta y arco, solo recta tangente, solo arco; con puentes; con la
        // herramienta (la D de G41/G42).
        ParametrosCorte { entrada_salida: EntradaSalida { entrada: Guia { largo_recta: n(4), perpendicular: true, radio_arco: n(3), barrido_arco: n(90) }, salida: Guia { largo_recta: n(3), perpendicular: false, radio_arco: Q64::CERO, barrido_arco: Q64::CERO }, solape: q(1, 2) }, herramienta: Some((7, Nombre::VACIO)), ..base },
        ParametrosCorte { entrada_salida: EntradaSalida { entrada: Guia { largo_recta: q(13, 3), perpendicular: false, radio_arco: Q64::CERO, barrido_arco: Q64::CERO }, salida: Guia { largo_recta: Q64::CERO, perpendicular: false, radio_arco: q(5, 2), barrido_arco: n(60) }, solape: n(2) }, puentes: 2, espesor: n(6), ..base },
        ParametrosCorte { entrada_salida: EntradaSalida { entrada: Guia { largo_recta: n(25), perpendicular: true, radio_arco: n(12), barrido_arco: n(90) }, salida: Guia { largo_recta: n(25), perpendicular: true, radio_arco: n(12), barrido_arco: n(90) }, solape: Q64::CERO }, pasadas: PasadasXY::nuevas(2, n(2), 0, Q64::CERO, false).unwrap(), ..base },
        // El segundo nivel cruza la punta del puente (−4) a un tercio de su rampa, dentro del puente.
        ParametrosCorte { puentes: 2, espesor: n(6), paso_z: n(3), ..base },
        ParametrosCorte { puentes: 2, espesor: n(6), profundidad: q(13, 2), paso_z: q(3, 4), z_avance: Some(n(3)), ..base },
        ParametrosCorte { puentes: 3, espesor: n(3), profundidad: n(3), paso_z: q(1, 3), z_superficie: q(1, 7), ..base },
        ParametrosCorte { puentes: 9, espesor: n(12), profundidad: n(12), paso_z: n(5), diametro: q(19, 3), ..base },
    ]
    .into_iter()
    .flat_map(|p| [p, ParametrosCorte { rampa: true, ..p }])
    .collect()
}

#[test]
fn el_contorno_como_el_de_trayectorias() {
    let (mut programas, mut renglones) = (0, 0);
    for (nombre, figs) in piezas() {
        for base in parametros() {
            for lado in [Lado::Centro, Lado::Exterior, Lado::Interior] {
                for compensacion in [TipoCompensacion::Sin, TipoCompensacion::Computadora, TipoCompensacion::Control, TipoCompensacion::Desgaste, TipoCompensacion::DesgasteInverso] {
                    for sentido in [Sentido::Concordante, Sentido::Convencional] {
                        for decimales in [1, 2, 3, 4, 6] {
                            let p = ParametrosCorte { lado, compensacion, sentido, decimales, ..base };
                            assert!(ya_paso(&p), "{nombre}: {p:?}");
                            let (a, b) = (programa(true, &figs, &p), programa(false, &figs, &p));
                            assert_eq!(a, b, "{nombre}, {lado:?}, {compensacion:?}, {sentido:?}, {decimales} decimales, {p:?}");
                            programas += 1;
                            renglones += a.map_or(0, |(g, _)| g.lines().count());
                        }
                    }
                }
            }
        }
    }
    std::println!("{programas} contornos iguales a los de trayectorias: {renglones} renglones");
}

#[test]
fn lo_que_no_paso_va_por_trayectorias() {
    let figs = &piezas()[1].1;
    let base = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), rampa: false, lado: Lado::Centro, ..ParametrosCorte::default() };
    // Más niveles de los que se anotan (un paso de una micra en 6 mm).
    let finos = ParametrosCorte { paso_z: q(1, 1000), ..base };
    assert!(!ya_paso(&finos));
    assert_eq!(programa(true, figs, &finos), programa(false, figs, &finos));
    // Una figura que no entra en los lugares también va por allá (lo ve la corrida en seco), con y
    // sin rampa.
    let muchas: Vec<Elemento> = (0..2000).map(|i| linea(pt(n(i), n(0)), pt(n(i + 1), n(0)))).collect();
    for p in [base, ParametrosCorte { rampa: true, ..base }] {
        assert!(ya_paso(&p));
        assert!(contorno::<fn(&[u8])>(Figuras::Pieza(&muchas), false, None, None, &p, None).is_err());
        assert_eq!(programa(true, &muchas, &p), programa(false, &muchas, &p));
    }
}

#[test]
fn la_z_de_cada_vuelta_es_una_sola_division() {
    // Un tercio de −2: una división entera del total (la de `trayectorias`), no un tercio ya
    // redondeado por dos. La diferencia es de 2⁻⁶⁴ mm: en el programa no se ve.
    let (za, zb) = (Q64::CERO, n(-2));
    assert_eq!(parte_de(za, zb, 1, 3), Q64(-(2i128 << 64) / 3));
    assert_eq!(parte_de(za, zb, 2, 3), Q64(-(4i128 << 64) / 3));
    assert_eq!(parte_de(za, zb, 3, 3), zb);
    assert_ne!(parte_de(za, zb, 2, 3), za + (zb - za).mul(Q64::de_fraccion(2, 3)));
}



