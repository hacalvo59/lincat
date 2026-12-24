//! Pruebas del robot sin pantalla.

extern crate std;

use std::vec::Vec;

use rustgraph_arranque::Evento;
use rustgraph_arranque::Point2D;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::TensorWidget;

use super::*;

fn tensores() -> Vec<TensorWidget> {
    (0..WIDGETS).map(|_| TensorWidget::nuevo()).collect()
}

fn clic(puerta: &mut Puerta<'_, WIDGETS, OPCIONES>, app: &mut Robot, x: i32, y: i32) {
    let p = Point2D::new(x, y);
    puerta.evento(&Evento::MouseMove(p), app);
    puerta.evento(&Evento::MouseClick(p), app);
    puerta.evento(&Evento::MouseSuelto(p), app);
}

#[test]
fn carga_sin_errores() {
    let mut t = tensores();
    let app = Robot::nuevo();
    let puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t);
    assert!(puerta.is_ok(), "{:?}", puerta.err());
}

#[test]
fn acercar_no_se_pasa() {
    // 60°/s durante medio segundo: 30°.
    assert_eq!(acercar(0, 90_000, 500_000_000, VELOCIDAD), 30_000);
    assert_eq!(acercar(0, 10_000, 500_000_000, VELOCIDAD), 10_000, "no se pasa del destino");
    assert_eq!(acercar(0, -90_000, 500_000_000, VELOCIDAD), -30_000, "para los dos lados");
}

#[test]
fn el_jog_mueve_el_brazo() {
    let mut t = tensores();
    let mut app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t).unwrap();
    puerta.pasar(0, &mut app);
    // El jog de J2: lugar (852, 252, 368, 40). Un clic sobre su máximo (a la derecha del
    // riel) lo lleva a la punta: +150°.
    let brazo = (0..WIDGETS as u8).find(|&e| puerta.director().widget(e) == Some(widget::BRAZO)).unwrap();
    clic(&mut puerta, &mut app, 852 + 360, 252 + 20);
    let j2 = app.ahora[1] / 1000;
    assert_eq!(j2, 150, "J2 a la punta");
    assert_eq!(app.ahora[0], 0, "J1 no se movió");
    puerta.pasar(100_000_000, &mut app);
    let en_brazo = puerta.director().tensor(brazo).unwrap().parte(1).piso();
    assert_eq!(en_brazo, j2, "el brazo muestra el ángulo del jog");
}

#[test]
fn el_automatico_recorre_las_poses_y_a_cero_vuelve() {
    let mut t = tensores();
    let mut app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t).unwrap();
    puerta.pasar(0, &mut app);
    // El botón AUTO: el círculo de 120 al medio de (860, 600, 120, 150).
    clic(&mut puerta, &mut app, 920, 660);
    assert!(app.automatico);
    // Diez segundos de a 20 ms: llega a la primera pose, espera y sigue.
    let mut ns = 0;
    while ns < 10_000_000_000 {
        ns += 20_000_000;
        puerta.pasar(ns, &mut app);
    }
    assert!(app.pose >= 1, "pasó a la pose siguiente: {}", app.pose);
    // A cero: vuelve a manual y a cero, a velocidad pareja.
    clic(&mut puerta, &mut app, 1115, 640);
    assert!(!app.automatico);
    while ns < 16_000_000_000 {
        ns += 20_000_000;
        puerta.pasar(ns, &mut app);
    }
    assert_eq!(app.ahora, [0; JUNTAS], "volvió a cero");
}

#[test]
fn los_textos_entran() {
    let mut textos = Textos::nuevos(TEXTOS).unwrap();
    for m in ["AUTOMÁTICO", "MANUAL", "MOVIENDO"] {
        assert!(textos.poner("modo", format_args!("{m}")));
    }
}

#[test]
fn el_modo_se_ve_desde_la_primera_vuelta() {
    // Al arrancar de verdad el reloj ya corrió: la primera vuelta no llega en cero.
    let mut t = tensores();
    let mut app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t).expect("carga");
    puerta.pasar(3_700_000, &mut app);
    assert_eq!(puerta.textos().valor(0), "MANUAL");
}
