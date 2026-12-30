extern crate std;
use super::*;
use codigo_g::gcode::Lineas;
use codigo_g::trayectoria::{Interprete, TipoMovimiento, Tramo};
use motor::q64::Punto3;
use std::string::String;
use std::vec::Vec;

/// Cada punto de la imagen mide medio milímetro.
const GRANO: u32 = 500;

fn f(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

/// Una imagen de `ancho × alto` puntos, con lo encendido donde `dentro(x mm, y mm)` da una profundidad.
fn imagen(ancho: usize, alto: usize, dentro: impl Fn(f64, f64) -> Option<u32>) -> (Vec<u8>, Vec<u32>) {
    let (mut luz, mut hondo) = (std::vec![0u8; ancho * alto], std::vec![0u32; ancho * alto]);
    for y in 0..alto {
        for x in 0..ancho {
            let (mx, my) = (x as f64 * 0.5, y as f64 * 0.5);
            if let Some(z) = dentro(mx, my) {
                luz[y * ancho + x] = 1;
                hondo[y * ancho + x] = z;
            }
        }
    }
    (luz, hondo)
}

/// Barre, decodifica y devuelve el código G y las tiras.
fn programa(im: &Imagen, b: Barrido) -> (String, u32) {
    let mut g = String::new();
    let mut d = Decodificador::nuevo(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), im.grano, Q64::de_entero(5), Q64::de_entero(3000), Q64::de_entero(1000));
    let mut visto = std::vec![0u8; im.ancho * im.alto];
    let n = barrer(im, b, &mut visto, |l| d.leer(l)).unwrap();
    (g, n)
}

/// Los tramos que corta (no los rápidos), en mm: (inicio, fin).
fn cortes(g: &str) -> Vec<((f64, f64, f64), (f64, f64, f64))> {
    let mut v = Vec::new();
    let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
    let mut tomar = |m: codigo_g::trayectoria::Movimiento| {
        if m.tipo != TipoMovimiento::Rapido {
            if let Tramo::Linea { inicio: a, fin: b } = m.tramo {
                v.push(((f(a.x), f(a.y), f(a.z)), (f(b.x), f(b.y), f(b.z))));
            }
        }
    };
    for l in Lineas::nuevo(g.as_bytes()) {
        if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
            tomar(m);
            while let Some(m) = it.siguiente() {
                tomar(m);
            }
        }
    }
    it.fin().unwrap();
    while let Some(m) = it.siguiente() {
        tomar(m);
    }
    v
}

fn distancia(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let u = if l2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    ((p.0 - a.0 - u * dx).powi(2) + (p.1 - a.1 - u * dy).powi(2)).sqrt()
}

/// La agujereadora: una cruz (un solo punto encendido) a 13. Baja de una y sube.
#[test]
fn la_cruz_de_la_agujereadora() {
    let (luz, hondo) = imagen(100, 100, |x, y| (x == 20.0 && y == 30.0).then_some(13_000));
    let im = Imagen { ancho: 100, alto: 100, grano: GRANO, luz: &luz, hondo: &hondo };
    let (g, n) = programa(&im, Barrido { cada_filas: 1, paso: 0 });
    assert_eq!(n, 1);
    assert_eq!(g, "G0 Z5\nG0 X20 Y30\nG1 Z-13 F1000\nG0 Z5\n");
}

/// Dos objetos en la misma imagen, a distinta profundidad, con la fresa de 12 (radio 6). Los 1
/// son por donde pasa el centro: el rectángulo de 200 × 100 a 6 (centro de 6 a 194 × de 6 a 94) y
/// la cazoleta de Ø35 a 13 en (250, 50) (centro hasta radio 11,5). Filas cada 5 mm, pasos de 5.
#[test]
fn dos_objetos_a_distinta_profundidad() {
    let (ancho, alto) = (640, 260);
    let (luz, hondo) = imagen(ancho, alto, |x, y| {
        if (6.0..=194.0).contains(&x) && (6.0..=94.0).contains(&y) {
            Some(6_000)
        } else if ((x - 250.0).powi(2) + (y - 50.0).powi(2)).sqrt() <= 11.5 {
            Some(13_000)
        } else {
            None
        }
    });
    let im = Imagen { ancho, alto, grano: GRANO, luz: &luz, hondo: &hondo };
    let (g, n) = programa(&im, Barrido { cada_filas: 10, paso: 5_000 });
    let c = cortes(&g);
    let camino: f64 = c.iter().map(|(a, b)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2) + (b.2 - a.2).powi(2)).sqrt()).sum();
    // Lo que tocó la fresa en el fondo de cada objeto.
    let al_fondo = |z: f64| -> Vec<((f64, f64), (f64, f64))> { c.iter().filter(|(_, b)| (b.2 - z).abs() < 1e-6).map(|(a, b)| if (a.2 - z).abs() < 1e-6 { ((a.0, a.1), (b.0, b.1)) } else { ((b.0, b.1), (b.0, b.1)) }).collect() };
    let (rect, redondo) = (al_fondo(-6.0), al_fondo(-13.0));
    let tocado = |p: (f64, f64), t: &[((f64, f64), (f64, f64))]| t.iter().any(|&(a, b)| distancia(p, a, b) <= 6.0 + 1e-9);
    // Lo que quedó sin pasar en el fondo (grilla de 0,5), sin contar las esquinas R6 del rectángulo.
    let mut sin_rect = 0;
    let mut peor_y = 0.0f64;
    for i in 0..=400 {
        for j in 0..=200 {
            let p = (i as f64 * 0.5, j as f64 * 0.5);
            let (u, v) = (p.0.min(200.0 - p.0), p.1.min(100.0 - p.1));
            if u < 6.0 && v < 6.0 && ((6.0 - u).powi(2) + (6.0 - v).powi(2)).sqrt() > 6.0 {
                continue;
            }
            if !tocado(p, &rect) {
                if sin_rect < 5 {
                    std::eprintln!("sin pasar en el rectángulo: {p:?}");
                }
                sin_rect += 1;
                peor_y = peor_y.max(p.1);
            }
        }
    }
    let mut sin_redondo = 0;
    let (mut pegado, mut lejos) = (0.0f64, f64::MAX);
    for i in -36..=36 {
        for j in -36..=36 {
            let p = (250.0 + i as f64 * 0.5, 50.0 + j as f64 * 0.5);
            if ((p.0 - 250.0).powi(2) + (p.1 - 50.0).powi(2)).sqrt() <= 17.5 && !tocado(p, &redondo) {
                pegado = pegado.max(((p.0 - 250.0).powi(2) + (p.1 - 50.0).powi(2)).sqrt());
                lejos = lejos.min(((p.0 - 250.0).powi(2) + (p.1 - 50.0).powi(2)).sqrt());
                sin_redondo += 1;
            }
        }
    }
    let z_min = c.iter().map(|(a, b)| a.2.min(b.2)).fold(0.0, f64::min);
    std::eprintln!("entradas {n}, líneas {}, camino {camino:.0} mm, sin pasar: rectángulo {sin_rect} (hasta y {peor_y}), cazoleta {sin_redondo} (a radio de {lejos:.2} a {pegado:.2}), z mínima {z_min}", g.lines().count());
    // El rectángulo llega a 6 (5 + 1: la última, más corta, sale sola) y la cazoleta a 13 (5 + 5 + 3).
    assert!(g.contains("G1 Z-5 F1000") && g.contains("G1 Z-6 F1000") && g.contains("G1 Z-10 F1000") && g.contains("G1 Z-13 F1000"), "{g}");
    assert_eq!(z_min, -13.0);
    assert!(!rect.is_empty() && !redondo.is_empty());
}

/// El bisel: a lo largo de la fila el gris baja parejo de 0 a 6 mm en 10 mm y después sigue a 6.
/// La fila es paralela al eje X: la Z sigue el gris sin levantar.
#[test]
fn el_bisel_es_un_degrade() {
    let (ancho, alto) = (100, 1);
    let (luz, hondo) = imagen(ancho, alto, |x, _| (x >= 10.0 && x <= 40.0).then(|| if x < 20.0 { ((x - 10.0) * 600.0) as u32 } else { 6_000 }));
    let im = Imagen { ancho, alto, grano: GRANO, luz: &luz, hondo: &hondo };
    let (g, n) = programa(&im, Barrido { cada_filas: 1, paso: 0 });
    std::eprintln!("bisel: entradas {n}, líneas {}\n{g}", g.lines().count());
    assert_eq!(n, 1, "una sola entrada: no levanta en el degradé");
    let c = cortes(&g);
    // Baja de a poco: cada tramo del degradé es más hondo que el anterior, y termina a 6.
    assert!(c.iter().any(|(a, b)| (a.2 - b.2).abs() > 0.0 && (a.0 - b.0).abs() > 0.0), "{g}");
    assert!(g.contains("G1 X20 Y0 Z-6 F3000\nG1 X40 Y0 Z-6 F3000"), "{g}");
}
