//! Pruebas del escritor de código G: con y sin herramientas del setup, simuladas con el intérprete.

extern crate std;
use super::*;
use crate::codigo_w::leer;
use crate::cubo::{acondicionar, cargar, Buferes};
use crate::pruebas::croquis;
use ::codigo_g::trayectoria::recorrer;
use motor::q64::{Punto3, Q64};
use tensor::canales::{cargar_octavo, Tramo, OCTAVO};
use tensor::glifos::Trazo;
use std::{string::String, vec, vec::Vec};

/// Un tablero de 400 x 300 x 18: un marco redondeado (T3, compensación izquierda), un círculo
/// (T5, derecha), un agujero (T8) y una línea grabada sin herramienta asignada.
const CON_HERRAMIENTAS: &str = "CW 1
BLOQUE 400 300 18
MAYA 0 9
CAMBIO manual
CARA arriba
CAPA contorno
HERRAMIENTA 3
COMPENSA izquierda
GIRO 18000
AVANCE 1200
PROF 6
P b0 30 20
P b1 110 20
P r0 120 30
P r1 120 70
P t0 110 80
P t1 30 80
P l0 20 70
P l1 20 30
P c1 110 30
P c2 110 70
P c3 30 70
P c4 30 30
R b0 b1
A c1 b1 r0
R r0 r1
A c2 r1 t0
R t0 t1
A c3 t1 l0
R l0 l1
A c4 l1 b0
HERRAMIENTA 5
COMPENSA derecha
PROF 3
P o 250 150
C o 20
CAPA perforado
HERRAMIENTA 8
COMPENSA no
GIRO 3000
AVANCE 300
PROF 18
P m 300 50
AGUJERO m
CAPA grabado
HERRAMIENTA 0
PROF 1
P g0 200 250
P g1 350 250
R g0 g1
";

fn cargar_y_escribir(texto: &str) -> (String, Resumen) {
    let c = croquis();
    let prog = leer(texto, c).unwrap();
    let mut oct = vec![Punto2::ORIGEN; OCTAVO as usize + 1];
    cargar_octavo(&mut oct).unwrap();
    acondicionar(c, &oct);
    let mut pedazos = vec![Pedazo::lista(0, 0, 0, 0, 0); 512];
    let mut carriles = vec![Carril::default(); 32];
    let mut radios = vec![Punto2::ORIGEN; c.n_entidades];
    let mut letras = vec![Punto2::ORIGEN; 256];
    let mut tramos = vec![Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 }; 256];
    let mut trazos = vec![Trazo::default(); 32];
    let hc = cargar(c, &oct, &mut Buferes { pedazos: &mut pedazos, carriles: &mut carriles, radios: &mut radios, texto: &mut letras, tramos: &mut tramos, trazos: &mut trazos }).unwrap();
    let pts: Vec<Punto2> = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
    let tablas: [&[Punto2]; 4] = [&pts, &oct, &radios[..hc.radios], &letras[..hc.texto]];
    let refs: Vec<&[Pedazo]> = carriles[..hc.carriles].iter().map(|k| &pedazos[k.ini..k.ini + k.n]).collect();
    let mut s = String::new();
    let r = escribir(&prog, &carriles[..hc.carriles], &refs, &tablas, &mut s).unwrap();
    (s, r)
}

#[test]
fn con_las_herramientas_del_setup() {
    let (s, r) = cargar_y_escribir(CON_HERRAMIENTAS);
    if std::env::var("MOSTRAR").is_ok() {
        std::println!("{s}");
    }
    // El encabezado: la pieza, las herramientas en el orden del proceso, el estado inicial.
    assert!(s.starts_with("(LINCAT · bloque 400 x 300 x 18)\n(herramientas del setup: T3 · T5 · T8)\n"), "{s}");
    assert!(s.contains("G21 G90 G17 G40 G49 G80\n"));
    // Tres cambios, a mano, cada uno con la máquina al cero y el largo de su herramienta.
    assert_eq!(r.cambios, 3, "{s}");
    assert_eq!(s.matches("G53 G0 Z0\nG53 G0 X0 Y0\nM5\nM0 (cambiar a mano a la herramienta T").count(), 3, "{s}");
    for t in ["G43 H3", "G43 H5", "G43 H8", "S18000 M3", "S3000 M3"] {
        assert!(s.contains(t), "falta {t}\n{s}");
    }
    // En el orden del proceso: T3, T5, T8, y el grabado al final.
    let pos = |x: &str| s.find(x).unwrap_or_else(|| panic!("falta {x}"));
    assert!(pos("herramienta T3") < pos("herramienta T5") && pos("herramienta T5") < pos("herramienta T8") && pos("herramienta T8") < pos("(grabado"));
    // La compensación entra sobre una recta: el marco, desde el medio de su recta más larga; el
    // círculo, desde el centro; y se anula al salir.
    let lineas: Vec<&str> = s.lines().collect();
    let g41 = lineas.iter().position(|l| l.starts_with("G41 D3 G1 ")).expect("G41 sobre una recta");
    assert!(lineas[g41 - 1].starts_with("G1 Z-6.0000 F1200"), "la bajada con su avance: {}", lineas[g41 - 1]);
    assert!(lineas[g41 - 2].starts_with("G0 X70.0000 Y"), "desde el medio de la recta más larga (x = 70): {}", lineas[g41 - 2]);
    assert!(lineas.iter().any(|l| l.starts_with("G42 D5 G1 ")), "el círculo entra con G42 sobre una recta");
    assert!(lineas.iter().any(|l| l.starts_with("G40 G1 X250.0000 Y150.0000")), "y sale al centro anulándola");
    assert!(lineas.iter().any(|l| *l == "G40"), "el marco la anula al terminar");
    assert!(lineas.iter().any(|l| l.starts_with("G81 X300.0000 Y50.0000 Z-18.0000 R1 F300")));
    assert!(s.ends_with("G0 Z5\nM5\nM30\n"));
    // El intérprete lo acepta entero.
    recorrer(s.as_bytes(), Punto3::ORIGEN, Q64::CERO, |_| {}).unwrap_or_else(|e| panic!("{e}\n{s}"));
}

#[test]
fn sin_herramientas_el_operador_las_pone() {
    let sin: String = CON_HERRAMIENTAS.lines().filter(|l| !l.starts_with("HERRAMIENTA") && !l.starts_with("COMPENSA") && !l.starts_with("GIRO") && !l.starts_with("AVANCE") && !l.starts_with("CAMBIO")).map(|l| std::format!("{l}\n")).collect();
    let (s, r) = cargar_y_escribir(&sin);
    assert!(s.contains("(sin herramientas asignadas: el operador las pone en el CNC)"), "{s}");
    assert_eq!(r.cambios, 0);
    assert!(!s.contains("G53") && !s.contains("G41") && !s.contains(" F"), "{s}");
    assert!(s.contains("(contorno a 6 mm: el operador pone la herramienta, el offset, el lado y el avance)"));
    recorrer(s.as_bytes(), Punto3::ORIGEN, Q64::CERO, |_| {}).unwrap_or_else(|e| panic!("{e}\n{s}"));
}
