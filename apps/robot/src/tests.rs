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

/// El `n`-ésimo widget de la clase `w` (desde 0).
fn buscar(puerta: &mut Puerta<'_, WIDGETS, OPCIONES>, w: u8, n: usize) -> u8 {
    (0..WIDGETS as u8).filter(|&e| puerta.director().widget(e) == Some(w)).nth(n).expect("existe")
}

/// El lugar de un widget.
fn lugar(puerta: &mut Puerta<'_, WIDGETS, OPCIONES>, e: u8) -> [i32; 4] {
    puerta.director().lugar(e).expect("existe").map(|v| v as i32)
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
    // El jog de J2: un clic sobre su máximo (a la derecha del riel) lo lleva a la punta: +150°.
    let brazo = buscar(&mut puerta, widget::BRAZO, 0);
    let jog = buscar(&mut puerta, widget::DESLIZADOR, 1);
    let [x, y, w, h] = lugar(&mut puerta, jog);
    clic(&mut puerta, &mut app, x + w - 8, y + h / 2);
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
    // El botón AUTO: el círculo al medio de su lugar.
    let auto = buscar(&mut puerta, widget::CASILLA, 0);
    let [x, y, w, _] = lugar(&mut puerta, auto);
    clic(&mut puerta, &mut app, x + w / 2, y + 60);
    assert!(app.automatico);
    // Diez segundos de a 20 ms: llega a la primera pose, espera y sigue.
    let mut ns = 0;
    while ns < 10_000_000_000 {
        ns += 20_000_000;
        puerta.pasar(ns, &mut app);
    }
    assert!(app.pose >= 1, "pasó a la pose siguiente: {}", app.pose);
    // A cero: vuelve a manual y a cero, a velocidad pareja.
    let a_cero = buscar(&mut puerta, widget::BOTON, 0);
    let [x, y, w, h] = lugar(&mut puerta, a_cero);
    clic(&mut puerta, &mut app, x + w / 2, y + h / 2);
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

#[test]
fn se_acomoda_a_la_pantalla_y_entra_en_una_chica() {
    // El robot se acomoda solo: la ventana deja estirar y achicar.
    assert!(rustgraph_arranque::se_acomoda(&ROBOT));
    let mut t = tensores();
    let app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t).expect("carga");
    let (w, h) = puerta.minimo().expect("se acomoda");
    // Entra en una pantalla de 1366 × 768 con la barra del escritorio y el título de la ventana.
    assert!(w <= 1000 && h <= 680, "el mínimo es {w} × {h}");
    // En el mínimo, en 1280 × 800 y en una pantalla grande, todo entra y nada se pisa.
    for tamano in [(w, h), (1280, 800), (1920, 1080)] {
        puerta.poner_tamano(tamano).expect("entra");
        let brazo = buscar(&mut puerta, widget::BRAZO, 0);
        let [bx, by, bw, bh] = lugar(&mut puerta, brazo);
        let jog = buscar(&mut puerta, widget::DESLIZADOR, 0);
        let [jx, _, jw, _] = lugar(&mut puerta, jog);
        let salir = buscar(&mut puerta, widget::BOTON, 1);
        let [sx, sy, sw, sh] = lugar(&mut puerta, salir);
        assert!(bx + bw < jx, "{tamano:?}: el brazo a la izquierda de los jog");
        assert!(sx + sw <= tamano.0 as i32 && sy + sh <= tamano.1 as i32, "{tamano:?}: Salir adentro de la pantalla");
        assert!(by >= 0 && bh >= 360, "{tamano:?}: el brazo con su alto");
        assert_eq!(jx + jw + 18 + 24, tamano.0 as i32, "{tamano:?}: los jog llegan al margen del panel");
    }
    // Uno menos que el mínimo no entra: lo dice.
    assert!(puerta.poner_tamano((w - 1, h)).is_err());
}

#[test]
fn en_una_pantalla_grande_crece_el_brazo_y_no_los_mandos() {
    let mut t = tensores();
    let app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (1280, 800), &mut t).expect("carga");
    let brazo = buscar(&mut puerta, widget::BRAZO, 0);
    let salir = buscar(&mut puerta, widget::BOTON, 1);
    let (b1, s1) = (lugar(&mut puerta, brazo), lugar(&mut puerta, salir));
    puerta.poner_tamano((1920, 1080)).expect("entra");
    let (b2, s2) = (lugar(&mut puerta, brazo), lugar(&mut puerta, salir));
    assert_eq!(b2[2] - b1[2], 640, "el brazo se lleva todo lo que creció a lo ancho");
    assert_eq!((s2[2], s2[3]), (s1[2], s1[3]), "los botones miden lo mismo");
}
