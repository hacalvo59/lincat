//! El perforado por el procedimiento contra el de `trayectorias`: el mismo texto, renglón por
//! renglón, con medidas exactas en Q64 (también las que no caen en ningún decimal).

extern crate std;
use super::*;
use crate::generador::escritor;
use std::string::String;
use std::vec::Vec;
use trayectorias::pedido::{CICLOS, ORDENES};

fn n(v: i64) -> Q64 {
    Q64::de_entero(v)
}

fn q(v: i64, d: i64) -> Q64 {
    Q64::de_fraccion(v, d)
}

type Perforar = fn(&[Punto2], &ParametrosCorte, &Perforado, bool, &mut Escritor<&mut dyn FnMut(&[u8])>) -> Result<u32, ErrorGenerar>;

/// El programa de un camino, con los decimales pedidos; o su error.
fn programa(camino: Perforar, puntos: &[Punto2], p: &ParametrosCorte, f: &Perforado, fijos: bool, decimales: u32) -> Result<(String, u32), ErrorGenerar> {
    let mut g = String::new();
    let mut s = |l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap());
    let mut w = escritor(&mut s as &mut dyn FnMut(&[u8]), decimales);
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    let r = camino(puntos, p, f, fijos, &mut w);
    drop(w);
    r.map(|k| (g, k))
}

fn nuevo(puntos: &[Punto2], p: &ParametrosCorte, f: &Perforado, fijos: bool, w: &mut Escritor<&mut dyn FnMut(&[u8])>) -> Result<u32, ErrorGenerar> {
    perforar(puntos, p, f, fijos, w)
}

fn viejo(puntos: &[Punto2], p: &ParametrosCorte, f: &Perforado, fijos: bool, w: &mut Escritor<&mut dyn FnMut(&[u8])>) -> Result<u32, ErrorGenerar> {
    trayectorias::perforado::perforar(puntos, p, f, fijos, w)
}

fn agujeros() -> [Punto2; 7] {
    let p = |x: Q64, y: Q64| Punto2::new(x, y);
    [p(n(10), n(10)), p(n(30), n(10)), p(n(30), n(40)), p(q(125, 10), q(100, 3)), p(n(55), n(5)), p(q(301, 10), q(99, 10)), p(q(-7, 3), q(22, 7))]
}

/// Parámetros que buscan las esquinas: el fondo que no cae en el picoteo, un plano de avance, el
/// plano R igual al retiro, pasadas de acabado en Z, sin paso Z (un solo golpe) y medidas en
/// tercios.
fn parametros() -> Vec<ParametrosCorte> {
    let base = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), ..ParametrosCorte::default() };
    std::vec![
        base,
        ParametrosCorte { profundidad: q(65, 10), z_avance: Some(q(25, 10)), ..base },
        ParametrosCorte { z_avance: Some(n(10)), ..base },
        ParametrosCorte { z_seguro: q(1, 2), ..base },
        ParametrosCorte { pasadas_z_acabado: 2, paso_z_acabado: q(3, 10), ..base },
        ParametrosCorte { paso_z: Q64::CERO, ..base },
        ParametrosCorte { profundidad: q(20, 3), paso_z: q(7, 3), z_superficie: q(-1, 3), z_seguro: q(31, 3), avance_z: q(350, 3), ..base },
    ]
}

#[test]
fn el_perforado_como_el_de_trayectorias() {
    let (mut programas, mut renglones) = (0, 0);
    for p in parametros() {
        for ciclo in CICLOS {
            for retorno_r in [false, true] {
                for fijos in [false, true] {
                    // Un picoteo menor que el despeje (0,3 < 0,5): la vuelta al fondo no pasa del plano R.
                    for picoteo in [Q64::CERO, q(3, 2), q(3, 10)] {
                        for decimales in [3, 4] {
                            let f = Perforado { ciclo, retorno_r, picoteo, espera: q(1, 3), ..Perforado::DE_FABRICA };
                            let (a, b) = (programa(nuevo, &agujeros(), &p, &f, fijos, decimales), programa(viejo, &agujeros(), &p, &f, fijos, decimales));
                            assert_eq!(a, b, "{ciclo:?}, G99 {retorno_r}, fijos {fijos}, picoteo {picoteo:?}, {p:?}");
                            programas += 1;
                            renglones += a.map_or(0, |(g, _)| g.lines().count());
                        }
                    }
                }
            }
        }
    }
    std::println!("{programas} perforados iguales a los de trayectorias: {renglones} renglones");
}

#[test]
fn el_orden_como_el_de_trayectorias() {
    for o in ORDENES {
        let (mut a, mut b) = (agujeros(), agujeros());
        ordenar(&mut a, o, q(1, 10)).unwrap();
        trayectorias::perforado::ordenar(&mut b, o, q(1, 10)).unwrap();
        assert_eq!(a, b, "{o:?}");
    }
}

#[test]
fn muchos_agujeros_van_de_a_tandas() {
    // 1024 agujeros (la tanda del proceso) no entran juntos en los lugares: el W corre varias veces.
    let puntos: Vec<Punto2> = (0..1024).map(|i| Punto2::new(q(i % 37, 3), q(i / 37, 7))).collect();
    let p = parametros()[1];
    for ciclo in CICLOS {
        for retorno_r in [false, true] {
            for fijos in [false, true] {
                let f = Perforado { ciclo, retorno_r, espera: q(1, 2), ..Perforado::DE_FABRICA };
                assert_eq!(programa(nuevo, &puntos, &p, &f, fijos, 3), programa(viejo, &puntos, &p, &f, fijos, 3), "{ciclo:?}, G99 {retorno_r}, fijos {fijos}");
            }
        }
    }
    // Un picoteo fino y hondo: el ciclo de un agujero ocupa casi todo, va de a uno.
    let hondo = ParametrosCorte { profundidad: n(40), ..parametros()[0] };
    let f = Perforado { ciclo: CicloPerforado::Picoteo, picoteo: q(1, 10), ..Perforado::DE_FABRICA };
    assert_eq!(programa(nuevo, &puntos[..5], &hondo, &f, false, 3), programa(viejo, &puntos[..5], &hondo, &f, false, 3));
    // Más fino todavía: no entra, y se dice.
    let f = Perforado { picoteo: q(1, 20), ..f };
    assert_eq!(programa(nuevo, &puntos[..5], &hondo, &f, false, 3), Err(NO_ENTRA));
}

#[test]
fn los_errores_como_los_de_trayectorias() {
    let p = parametros()[0];
    let casos = [
        (p, Perforado { espera: n(-1), ..Perforado::DE_FABRICA }),
        (p, Perforado { picoteo: n(-1), ..Perforado::DE_FABRICA }),
        // El fondo arriba del plano R (una profundidad negativa), con el de siempre y con otro ciclo.
        (ParametrosCorte { profundidad: n(-3), ..p }, Perforado::DE_FABRICA),
        (ParametrosCorte { profundidad: n(-3), ..p }, Perforado { ciclo: CicloPerforado::Taladrado, ..Perforado::DE_FABRICA }),
    ];
    for (p, f) in casos {
        for fijos in [false, true] {
            let a = programa(nuevo, &agujeros(), &p, &f, fijos, 3);
            assert!(a.is_err(), "{f:?}");
            assert_eq!(a, programa(viejo, &agujeros(), &p, &f, fijos, 3), "{f:?}");
        }
    }
    // Sin agujeros, nada.
    assert_eq!(programa(nuevo, &[], &p, &Perforado::DE_FABRICA, false, 3), programa(viejo, &[], &p, &Perforado::DE_FABRICA, false, 3));
}
