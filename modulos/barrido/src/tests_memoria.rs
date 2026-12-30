//! El barrido completo en memoria, con la de 12 y después la de 3 sobre lo que quedó.
extern crate std;
use crate::memoria::*;
use std::vec::Vec;

/// El palpador: una décima de milímetro.
const GRANO: u32 = 100;

/// El sketch: el rectángulo de 200 × 100 a 6 y la cazoleta de Ø35 a 13 en (250, 50). El palpador
/// pregunta en el medio de cada punto.
fn sketch(x: u32, y: u32) -> u32 {
    let (mx, my) = ((x as f64 + 0.5) * 0.1, (y as f64 + 0.5) * 0.1);
    if ((mx - 250.0).powi(2) + (my - 50.0).powi(2)).sqrt() <= 17.5 {
        13_000
    } else if mx <= 200.0 && my <= 100.0 {
        6_000
    } else {
        0
    }
}

#[test]
fn el_barrido_completo_y_lo_que_queda() {
    let (ancho, alto) = (3000u32, 1300u32);
    let mut tiras = std::vec![Tira { y: 0, x0: 0, x1: 0, z: 0 }; 8192];
    let mut inicio = std::vec![0u32; alto as usize + 1];
    let n = leer(ancho, alto, sketch, &mut tiras, &mut inicio).unwrap();
    let l = Lectura { ancho, alto, grano: GRANO, tiras: &tiras[..n], inicio: &inicio };
    let puntos: u32 = l.tiras.iter().map(|t| t.x1 - t.x0 + 1).sum();
    std::eprintln!("leído: {} puntos del palpador, {n} tramos guardados ({} bytes), {puntos} con algo por sacar", ancho * alto, n * core::mem::size_of::<Tira>());

    let mut hecho = std::vec![0u32; (ancho * alto) as usize];
    let mut de_12 = Vec::new();
    procesar(&l, Herramienta { diametro: 12_000, paso: 5_400 }, &mut hecho, false, |p| de_12.push(p)).unwrap();
    let queda_12 = l.queda(&hecho);
    std::eprintln!("de 12: {} pasadas; queda {queda_12} puntos ({:.1} mm²)", de_12.len(), queda_12 as f64 * 0.01);

    let mut de_3 = Vec::new();
    procesar(&l, Herramienta { diametro: 3_000, paso: 1_350 }, &mut hecho, true, |p| de_3.push(p)).unwrap();
    let queda_3 = l.queda(&hecho);
    // Lo que ninguna fresa redonda de 3 saca: las cuatro esquinas del rectángulo (r² − π r² / 4).
    let esquinas = 4.0 * (1.5f64 * 1.5 - core::f64::consts::PI * 1.5 * 1.5 / 4.0);
    std::eprintln!("de 3: {} pasadas; queda {queda_3} puntos ({:.1} mm²); las esquinas R1,5 son {esquinas:.1} mm²", de_3.len(), queda_3 as f64 * 0.01);

    // Dónde queda: esquinas, paredes a lo largo de Y (cruzan las filas), paredes a lo largo de X, la cazoleta.
    let (mut esq, mut pared_y, mut pared_x, mut caz, mut otro, mut hondura, mut hondura_caz) = (0, 0, 0, 0, 0, 0.0f64, 0.0f64);
    for t in l.tiras {
        for x in t.x0..=t.x1 {
            if hecho[(t.y * ancho + x) as usize] >= t.z {
                continue;
            }
            let (mx, my) = ((x as f64 + 0.5) * 0.1, (t.y as f64 + 0.5) * 0.1);
            let (u, v) = (mx.min(200.0 - mx), my.min(100.0 - my));
            if t.z == 13_000 || ((mx - 250.0).powi(2) + (my - 50.0).powi(2)).sqrt() < 18.0 {
                caz += 1;
                hondura_caz = hondura_caz.max(17.5 - ((mx - 250.0).powi(2) + (my - 50.0).powi(2)).sqrt());
            } else if u < 1.5 && v < 1.5 {
                esq += 1;
            } else if u < v {
                pared_y += 1;
                hondura = hondura.max(u);
            } else if v < u {
                pared_x += 1;
            } else {
                otro += 1;
            }
        }
    }
    std::eprintln!("queda: esquinas {esq}, paredes a lo largo de Y {pared_y}, a lo largo de X {pared_x}, cazoleta {caz}, otro {otro}; lo más hondo del festón: paredes {hondura:.2} mm, cazoleta {hondura_caz:.2} mm");
    // Nada fuera de lo leído: lo hecho nunca pasa lo que pide el sketch.
    for y in 0..alto {
        for x in 0..ancho {
            assert!(hecho[(y * ancho + x) as usize] <= l.hondo(x, y), "pasó lo pedido en ({x}, {y})");
        }
    }
    // Lo que se sabe hoy (ver la evidencia): la de 3 saca casi todo lo que dejó la de 12, pero en
    // las paredes que cruzan las filas queda un festón y en la cazoleta, una franja entre filas.
    assert!(queda_3 < queda_12 / 4);
    assert!(pared_x == 0 && otro == 0, "las paredes a lo largo de las filas quedan limpias");
    assert!(hondura < 0.2, "el festón de la de 3 en las paredes: {hondura}");
}
