//! El vaciado por el procedimiento contra el de `trayectorias`: el mismo texto, renglón por
//! renglón (y que eso de verdad vaya por el procedimiento).

extern crate std;
use super::*;
use crate::generador::escritor;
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

fn polilinea(p: &[(i64, i64)]) -> Vec<Elemento> {
    p.windows(2).map(|w| linea(pt(n(w[0].0), n(w[0].1)), pt(n(w[1].0), n(w[1].1)))).collect()
}

fn piezas() -> Vec<(&'static str, Vec<Elemento>)> {
    let mut isla = redondeado(pt(n(0), n(0)), pt(n(80), n(50)), n(8));
    isla.push(arco(pt(n(40), n(25)), n(10), Q64::CERO, Q64::TAU));
    let mut dos_islas = redondeado(pt(n(0), n(0)), pt(n(90), n(40)), Q64::CERO);
    dos_islas.extend(redondeado(pt(n(15), n(12)), pt(n(30), n(28)), n(2)));
    dos_islas.push(arco(pt(n(65), n(20)), n(7), Q64::CERO, Q64::TAU));
    // Una U abierta arriba (cajera abierta), y otra con una isla adentro.
    let u = polilinea(&[(0, 40), (0, 0), (50, 0), (50, 40)]);
    let mut u_isla = polilinea(&[(0, 40), (0, 0), (60, 0), (60, 40)]);
    u_isla.push(arco(pt(n(30), n(18)), n(6), Q64::CERO, Q64::TAU));
    std::vec![
        ("rectángulo", redondeado(pt(n(10), n(10)), pt(n(60), n(40)), Q64::CERO)),
        ("redondeado con isla", isla),
        ("círculo", std::vec![arco(pt(n(20), n(20)), n(15), Q64::CERO, Q64::TAU)]),
        ("tercios", redondeado(pt(q(1, 3), q(2, 3)), pt(q(100, 3), q(71, 7)), q(5, 3))),
        ("muesca", polilinea(&[(0, 0), (40, 0), (40, 30), (22, 30), (22, 15), (18, 15), (18, 30), (0, 30), (0, 0)])),
        ("punta aguda", polilinea(&[(0, 0), (50, 8), (0, 16), (0, 0)])),
        ("más chica que la fresa", redondeado(pt(n(0), n(0)), pt(n(4), n(4)), Q64::CERO)),
        ("dos islas", dos_islas),
        ("abierta", u),
        ("abierta con isla", u_isla),
        ("angosta", redondeado(pt(n(0), n(0)), pt(n(70), n(9)), n(3))),
    ]
}

fn programa(nuevo: bool, figs: &[Elemento], p: &ParametrosCorte) -> Result<(String, Cortado), ErrorGenerar> {
    let mut e = figs.to_vec();
    let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
    let mut g = String::new();
    let mut s = |l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap());
    let mut w = escritor(&mut s as &mut dyn FnMut(&[u8]), p.decimales);
    let r = if nuevo { vaciar(&mut e, &mut c, p, &mut w) } else { crate::generador::vaciar(&mut e, &mut c, p, &mut w) };
    drop(w);
    r.map(|r| (g, r))
}

/// ¿Va por el procedimiento (entra en los lugares)?
fn por_el_procedimiento(figs: &[Elemento], p: &ParametrosCorte) -> bool {
    let mut e = figs.to_vec();
    let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
    ya_paso(p) && vaciar_en::<fn(&[u8])>(&mut e, &mut c, p, None).err() != Some(NO_ENTRA)
}

fn opciones() -> Vec<OpcionesVaciado> {
    let base = OpcionesVaciado { estrategia: EstrategiaCajera::Zigzag, ..OpcionesVaciado::DE_FABRICA };
    let mut v = Vec::new();
    for estrategia in [EstrategiaCajera::Zigzag, EstrategiaCajera::UnSentido, EstrategiaCajera::Espiral, EstrategiaCajera::Dinamico, EstrategiaCajera::DelMaterial] {
        let o = OpcionesVaciado { estrategia, ..base };
        v.push(o);
        v.push(OpcionesVaciado { helice: n(3), ..o });
        v.push(OpcionesVaciado { acabados: 2, separacion_acabado: q(1, 2), acabado_solo_al_fondo: true, ..o });
        v.push(OpcionesVaciado { acabados: 0, paso: q(7, 3), de_adentro: false, ..o });
    }
    v.push(OpcionesVaciado { angulo: n(30), ..base });
    v.push(OpcionesVaciado { angulo: q(100, 3), estrategia: EstrategiaCajera::UnSentido, helice: n(2), ..base });
    v.push(OpcionesVaciado { remecanizar: n(16), ..base });
    v.push(OpcionesVaciado { remecanizar: n(12), paso: n(1), ..base });
    v.push(OpcionesVaciado { solape_abierta: n(2), ..base });
    v
}

fn parametros() -> Vec<ParametrosCorte> {
    let base = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), rampa: false, ..ParametrosCorte::default() };
    let pasadas = [
        base,
        ParametrosCorte { z_avance: Some(q(5, 2)), profundidad: q(65, 10), sobremetal_pared: q(1, 5), ..base },
        ParametrosCorte { pasadas_z_acabado: 1, paso_z_acabado: q(3, 10), diametro: q(19, 3), ..base },
        ParametrosCorte { profundidad: q(20, 3), paso_z: q(7, 3), z_superficie: q(-1, 3), avance: q(2000, 3), avance_z: q(100, 3), ..base },
    ];
    let mut v = Vec::new();
    for p in pasadas {
        for o in opciones() {
            for rampa in [false, true] {
                v.push(ParametrosCorte { vaciado: o, rampa, ..p });
            }
        }
    }
    v
}

#[test]
fn el_vaciado_como_el_de_trayectorias() {
    let (mut programas, mut procedimiento, mut renglones) = (0, 0, 0);
    for (nombre, figs) in piezas() {
        for base in parametros() {
            for sentido in [Sentido::Concordante, Sentido::Convencional] {
                // Los decimales, repartidos (no cruzados): cada combinación con unos.
                for decimales in [[2u32, 3, 4][programas % 3]] {
                    let p = ParametrosCorte { sentido, decimales, ..base };
                    let (a, b) = (programa(true, &figs, &p), programa(false, &figs, &p));
                    assert_eq!(a, b, "{nombre}, {sentido:?}, {decimales} decimales, {p:?}");
                    programas += 1;
                    procedimiento += por_el_procedimiento(&figs, &p) as usize;
                    renglones += a.map_or(0, |(g, _)| g.lines().count());
                }
            }
        }
    }
    std::println!("{programas} vaciados iguales a los de trayectorias ({procedimiento} por el procedimiento): {renglones} renglones");
    assert!(procedimiento * 10 >= programas * 9, "por el procedimiento, solo {procedimiento} de {programas}");
}

#[test]
fn lo_que_no_entra_va_por_trayectorias() {
    // Una cajera grande con fresa chica, en un sentido (cada fila sube, va y baja): no entra en
    // los lugares.
    let figs = redondeado(pt(n(0), n(0)), pt(n(600), n(400)), Q64::CERO);
    let p = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), diametro: n(1), vaciado: OpcionesVaciado { estrategia: EstrategiaCajera::UnSentido, ..OpcionesVaciado::DE_FABRICA }, ..ParametrosCorte::default() };
    assert!(!por_el_procedimiento(&figs, &p));
    assert_eq!(programa(true, &figs, &p), programa(false, &figs, &p));
    let finos = ParametrosCorte { paso_z: q(1, 1000), diametro: n(6), ..p };
    assert!(!ya_paso(&finos));
    assert_eq!(programa(true, &piezas()[0].1, &finos), programa(false, &piezas()[0].1, &finos));
}
