//! El vaciado no muerde la pared. Dos fallas que se vieron al comparar el tensor con un camino
//! aparte, medidas acá con la figura exacta (sin bits):
//! - en un rincón entrante la fila se metía hasta (√2 − 1) punto en la pared: el centro se achicaba
//!   un punto más que el radio, y el primer punto apagado puede estar en diagonal; lo mismo en los
//!   enlaces en diagonal entre filas;
//! - la entrada de la vuelta, a dos radios por la normal, podía caer junto a otra pared y morderla
//!   al bajar (las islas, la C, una franja angosta).
//!
//! Cada punto de las filas y de los enlaces, y el punto de entrada de cada vuelta, tiene que quedar
//! a un radio o más de todas las paredes.
extern crate std;

use crate::capa::{Capa, Cara, Figura, Hacer, Herramienta, Mesa, Paso, Signo, Tipo, MAX_FIGURAS};
use crate::figura::{self, Tramo, MAX_TRAMOS, NADA};
use crate::{palabras, Hoja};
use motor::q64::Q64;
use std::vec::Vec;

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

fn recta(a: (i64, i64), b: (i64, i64)) -> Tramo {
    Tramo::Recta { a: (q(a.0), q(a.1)), b: (q(b.0), q(b.1)) }
}

fn poligono(p: &[(i64, i64)]) -> Vec<Tramo> {
    (0..p.len()).map(|k| recta(p[k], p[(k + 1) % p.len()])).collect()
}

fn arco(c: (i64, i64), r: i64, a: (i64, i64), b: (i64, i64)) -> Tramo {
    Tramo::Arco { c: (q(c.0), q(c.1)), r: q(r), a: (q(a.0), q(a.1)), b: (q(b.0), q(b.1)), antihorario: true }
}

fn circulo(c: (i64, i64), r: i64) -> Vec<Tramo> {
    std::vec![arco(c, r, (c.0 + r, c.1), (c.0 - r, c.1)), arco(c, r, (c.0 - r, c.1), (c.0 + r, c.1))]
}

/// Las piezas (en puntos; `true` se come, `false` queda): una franja a 45° tan angosta que su centro
/// es una cadena unida solo en diagonal, un rectángulo con una isla redonda, una L, dos islas, una C
/// un óvalo y tres islas juntas.
fn piezas(radio: usize) -> Vec<(&'static str, Vec<(Vec<Tramo>, bool)>)> {
    let k = 3 * radio as i64 / 2;
    std::vec![
        ("franja", std::vec![(poligono(&[(10, 10), (10 + 2 * k, 10), (100 + 2 * k, 100), (100, 100)]), true)]),
        ("isla", std::vec![(poligono(&[(10, 10), (130, 10), (130, 90), (10, 90)]), true), (circulo((70, 50), 15), false)]),
        ("ele", std::vec![(poligono(&[(10, 10), (130, 10), (130, 40), (50, 40), (50, 95), (10, 95)]), true)]),
        ("dos islas", std::vec![(poligono(&[(10, 10), (140, 10), (140, 100), (10, 100)]), true), (poligono(&[(30, 30), (60, 30), (60, 80), (30, 80)]), false), (circulo((100, 55), 20), false)]),
        ("ce", std::vec![(poligono(&[(10, 10), (140, 10), (140, 100), (10, 100), (10, 80), (115, 80), (115, 30), (10, 30)]), true)]),
        ("óvalo", std::vec![(std::vec![recta((40, 20), (110, 20)), arco((110, 50), 30, (110, 20), (110, 80)), recta((110, 80), (40, 80)), arco((40, 50), 30, (40, 80), (40, 20))], true)]),
        // Una isla alta con otra a cada lado, a un pasillo de la fresa más dos puntos: la entrada de
        // siempre de la del medio cae contra la vecina; de la pared de afuera, a más de la fresa.
        ("islas juntas", {
            let g = 2 * radio as i64 + 2;
            std::vec![
                (poligono(&[(10, 10), (140, 10), (140, 100), (10, 100)]), true),
                (poligono(&[(65, 30), (75, 30), (75, 80), (65, 80)]), false),
                (poligono(&[(55 - g, 30), (65 - g, 30), (65 - g, 80), (55 - g, 80)]), false),
                (poligono(&[(75 + g, 30), (85 + g, 30), (85 + g, 80), (75 + g, 80)]), false),
            ]
        }),
    ]
}

/// La distancia exacta de `p` a la pared más cercana.
fn lugar(todos: &[Tramo], p: (Q64, Q64)) -> Q64 {
    todos.iter().map(|&t| figura::dist2(figura::cercano(t, p), p)).min().unwrap().raiz()
}

/// La entrada de siempre: a dos radios por la normal del arranque.
fn de_siempre(tramos: &[Tramo], come: bool, r: usize) -> (Q64, Q64) {
    let mut ruta = [NADA; MAX_TRAMOS + 1];
    let rc = figura::recorrido(tramos, come, &mut ruta).unwrap();
    let (a, dir) = (rc.arranque, rc.direccion);
    let largo = (dir.0.mul(dir.0) + dir.1.mul(dir.1)).raiz();
    let d = q(2 * r as i64);
    (a.0 - dir.1.mul(d) / largo, a.1 + dir.0.mul(d) / largo)
}

#[test]
fn el_vaciado_no_muerde_la_pared() {
    let (ancho, alto) = (150, 110);
    let (mut filas, mut puntos, mut entradas, mut corridas) = (0, 0, 0, 0);
    // (radio, paso) en puntos: las dos fresas.
    for (r, paso) in [(6, 8), (8, 6)] {
        let tope = q(r as i64) - Q64::de_fraccion(1, 1000);
        for (nombre, figs) in piezas(r) {
            let todos: Vec<Tramo> = figs.iter().flat_map(|(t, _)| t.iter().copied()).collect();
            let mut figuras = [None; MAX_FIGURAS];
            let mut ini = 0u16;
            for (k, (t, come)) in figs.iter().enumerate() {
                figuras[k] = Some((Figura::Contorno { ini, n: t.len() as u16 }, if *come { Signo::Come } else { Signo::Queda }));
                ini += t.len() as u16;
            }
            let capa = Capa { cara: Cara::Arriba, hacer: Hacer::Vaciado, herramienta: 1, figuras, fondo: 10, tramos: &todos };
            let setup = [Herramienta { numero: 1, tipo: Tipo::Plana, diametro: 2 * r, largo_util: 10 }];
            let h = capa.revisar(&setup).unwrap();
            let n = palabras(ancho) * alto;
            let mut b: Vec<Vec<u64>> = (0..6).map(|_| std::vec![0u64; n]).collect();
            let mut it = b.iter_mut();
            let mut tomar = || Hoja::nueva(ancho, alto, it.next().unwrap()).unwrap();
            let mut figura = tomar();
            let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
            let mut pasos = Vec::new();
            capa.hacer(h, &mut figura, &mut mesa, paso, |p| pasos.push(p));
            let mirar = |p: (Q64, Q64), que: &str| {
                let l = lugar(&todos, p);
                assert!(l >= tope, "{nombre} (radio {r}): {que} en ({:?}, {:?}) queda a {:?} de la pared", p.0, p.1, l);
            };
            let (mut ultimo, mut entrada, mut k_vuelta, antes) = (None::<(usize, usize)>, None, 0, corridas);
            for p in pasos {
                match p {
                    Paso::Pedazo => ultimo = None,
                    Paso::Fila { y, x0, x1, al_reves, enlazada } => {
                        filas += 1;
                        let (desde, hasta) = if al_reves { (x1, x0) } else { (x0, x1) };
                        // El enlace desde la fila anterior, de a 1/8 de punto.
                        if let (true, Some((ux, uy))) = (enlazada, ultimo) {
                            for s in 0..=64 {
                                let t = Q64::de_fraccion(s, 64);
                                let (ax, ay) = (q(ux as i64), q(uy as i64));
                                mirar((ax + (q(desde as i64) - ax).mul(t), ay + (q(y as i64) - ay).mul(t)), "el enlace");
                            }
                        }
                        for x in x0..=x1 {
                            mirar((q(x as i64), q(y as i64)), "la fila");
                            puntos += 1;
                        }
                        ultimo = Some((hasta, y));
                    }
                    Paso::Entrada { x, y } => entrada = Some((x, y)),
                    Paso::Vuelta(..) => {
                        let (t, come) = &figs[k_vuelta];
                        let p = entrada.take().inspect(|_| corridas += 1).unwrap_or_else(|| de_siempre(t, *come, r));
                        mirar(p, "la entrada de la vuelta");
                        entradas += 1;
                        k_vuelta += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!(k_vuelta, figs.len(), "{nombre}: una vuelta por figura");
            if nombre == "islas juntas" {
                assert!(corridas > antes, "islas juntas (radio {r}): la vuelta del medio entra corrida");
            }
        }
    }
    std::eprintln!("vaciados sin morder: {filas} filas, {puntos} puntos y {entradas} entradas de vuelta a un radio o más de la pared ({corridas} entradas corridas a donde cabe la fresa)");
}
