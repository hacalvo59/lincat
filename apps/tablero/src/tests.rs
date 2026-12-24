//! Pruebas del tablero sin pantalla.

extern crate std;

use std::borrow::ToOwned;
use std::vec::Vec;

use rustgraph_arranque::App;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::TensorWidget;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;
use rustgraph_arranque::LARGO_TEXTO;

use super::*;

/// Los tensores de los widgets del tablero.
fn tensores() -> Vec<TensorWidget> {
    (0..WIDGETS).map(|_| TensorWidget::nuevo()).collect()
}

#[test]
fn carga_sin_errores() {
    let mut t = tensores();
    let app = Tablero::nuevo();
    let puerta = Puerta::nueva(&TABLERO, &app, (1280, 600), &mut t);
    assert!(puerta.is_ok(), "{:?}", puerta.err());
}

#[test]
fn todos_los_textos_existen_y_entran() {
    let mut textos = Textos::nuevos(TEXTOS).unwrap();
    let mut valores = Valores::nuevos(VALORES).unwrap();
    let mut app = Tablero::nuevo();
    // Una hora y media de marcha, mirando cada 7 segundos.
    let mut ns = 0;
    while ns < 5_400_000_000_000 {
        app.al_pasar(ns, &mut textos, &mut valores);
        for n in 0..textos.len() {
            let v = textos.valor(n);
            assert!(!v.is_empty(), "el texto {} quedó vacío", TEXTOS[n]);
            assert!(v.len() < LARGO_TEXTO, "el texto {} no entra: {v}", TEXTOS[n]);
        }
        ns += 7_000_000_000;
    }
}

#[test]
fn en_pausa_el_tiempo_no_corre() {
    let mut textos = Textos::nuevos(TEXTOS).unwrap();
    let mut valores = Valores::nuevos(VALORES).unwrap();
    let mut app = Tablero::nuevo();
    app.al_pasar(3_000_000_000, &mut textos, &mut valores);
    let x_en_marcha = textos.valor(1).to_owned();
    assert_eq!(valores.valor("marcha"), Some(q(1)));
    assert_eq!(app.al_tocar("pausa", &mut textos, &mut valores), Seguir::Si);
    assert!(!app.en_marcha());
    assert_eq!(textos.valor(0), "EN PAUSA");
    // Pasan diez segundos en pausa: la X no se mueve y el husillo está quieto.
    app.al_pasar(13_000_000_000, &mut textos, &mut valores);
    assert_eq!(textos.valor(1), x_en_marcha);
    assert_eq!(textos.valor(4), "0");
    // En pausa: la luz de marcha apagada, la carga y la vibración en cero.
    assert_eq!(valores.valor("marcha"), Some(q(0)));
    assert_eq!(valores.valor("carga"), Some(q(0)));
    assert_eq!(valores.valor("vibracion"), Some(q(0)));
    // Marcha: sigue desde donde estaba.
    app.al_tocar("marcha", &mut textos, &mut valores);
    assert_eq!(textos.valor(0), "EN MARCHA");
    assert_eq!(app.al_tocar("salir", &mut textos, &mut valores), Seguir::Salir);
}

#[test]
fn los_numeros_quedan_en_el_rango_de_sus_medidores() {
    let mut textos = Textos::nuevos(TEXTOS).unwrap();
    let mut valores = Valores::nuevos(VALORES).unwrap();
    let mut app = Tablero::nuevo();
    let mut alarmas = 0;
    // Una hora y media de marcha, mirando cada 300 ms (la carga cambia cada 300 ms).
    let mut ns = 0;
    while ns < 5_400_000_000_000 {
        app.al_pasar(ns, &mut textos, &mut valores);
        let v = |n: &str| valores.valor(n).unwrap().piso();
        assert!((0..=100).contains(&v("carga")), "la carga: {}", v("carga"));
        assert!((0..=400).contains(&v("vibracion")), "la vibración: {}", v("vibracion"));
        for t in ["temp_husillo", "temp_x", "temp_z"] {
            assert!((200..=600).contains(&v(t)), "{t}: {}", v(t));
        }
        assert!([0, 2].contains(&v("alarma")));
        alarmas += (v("alarma") == 2) as u32;
        ns += 300_000_000;
    }
    assert!(alarmas > 0, "la alarma de vibración se enciende alguna vez");
}

#[test]
fn la_maquina_da_siempre_lo_mismo() {
    assert_eq!(leer(123_456), leer(123_456));
    // En la mitad del período, la X está en su punta: 150 mm.
    assert_eq!(leer(4_000).x_um, 150_000);
    assert_eq!(leer(0).x_um, 0);
    // La temperatura del husillo sube y se queda en 42 °C.
    assert_eq!(leer(0).temp_husillo_d, 220);
    assert_eq!(leer(10_000_000).temp_husillo_d, 420);
}

#[test]
fn los_numeros_se_escriben_bien() {
    assert_eq!(std::format!("{}", Milimetros(-2_500)), "   -2.500");
    assert_eq!(std::format!("{}", Milimetros(123_456)), "  123.456");
    assert_eq!(std::format!("{}", Milimetros(-150_000)), " -150.000");
    assert_eq!(std::format!("{}", Decimas(382)), "38,2");
    assert_eq!(std::format!("{}", Centesimas(235)), "2,35");
    assert_eq!(std::format!("{}", Miles(18_000)), "18 000");
    assert_eq!(std::format!("{}", Miles(950)), "950");
    assert_eq!(std::format!("{}", Reloj(754)), "00:12:34");
}

#[test]
fn el_boton_redondo_corta_el_refrigerante() {
    use rustgraph_arranque::Evento;
    use rustgraph_arranque::Point2D;
    let mut t = tensores();
    let mut app = Tablero::nuevo();
    let mut puerta = Puerta::nueva(&TABLERO, &app, (1280, 800), &mut t).unwrap();
    puerta.pasar(0, &mut app);
    // La entidad del botón y de la luz «Refrigerante».
    let llave = (0..WIDGETS as u8).find(|&e| puerta.director().widget(e) == Some(widget::CASILLA)).unwrap();
    let valor = |p: &mut Puerta<'_, WIDGETS, OPCIONES>, e: u8| p.director().tensor(e).map(|t| t.valor().piso());
    assert_eq!(valor(&mut puerta, llave), Some(1), "arranca prendido");
    // Un clic en el medio del círculo (452 + 46, 424 + 46).
    let medio = Point2D::new(498, 470);
    puerta.evento(&Evento::MouseMove(medio), &mut app);
    puerta.evento(&Evento::MouseClick(medio), &mut app);
    puerta.evento(&Evento::MouseSuelto(medio), &mut app);
    puerta.pasar(200_000_000, &mut app);
    assert_eq!(valor(&mut puerta, llave), Some(0), "un clic lo apaga");
    assert!(!app.refrigerante, "y la app se entera");
    puerta.evento(&Evento::MouseClick(medio), &mut app);
    puerta.evento(&Evento::MouseSuelto(medio), &mut app);
    puerta.pasar(400_000_000, &mut app);
    assert_eq!(valor(&mut puerta, llave), Some(1), "otro clic lo prende");
    assert!(app.refrigerante);
}

#[test]
fn el_fader_cambia_el_avance() {
    use rustgraph_arranque::Evento;
    use rustgraph_arranque::Point2D;
    let mut t = tensores();
    let mut app = Tablero::nuevo();
    let mut puerta = Puerta::nueva(&TABLERO, &app, (1280, 800), &mut t).unwrap();
    puerta.pasar(0, &mut app);
    assert_eq!(app.override_avance, 100);
    // El fader del avance: lugar (400, 92, 70, 270); recorre de 92 + 24 + 11 = 127 a 127 + 194
    // = 321. En 100 de 150, la tapa está en 321 − 194·100/150 = 191 (redondeado abajo: 192).
    let x = 435;
    let tapa = Point2D::new(x, 192);
    puerta.evento(&Evento::MouseMove(tapa), &mut app);
    puerta.evento(&Evento::MouseClick(tapa), &mut app);
    // Arrastrar hasta el medio del recorrido: 75 %.
    let medio = Point2D::new(x, 224);
    puerta.evento(&Evento::MouseMove(medio), &mut app);
    puerta.evento(&Evento::MouseSuelto(medio), &mut app);
    assert_eq!(app.override_avance, 75, "el fader en el medio: 75 %");
    assert_eq!(app.override_husillo, 100, "el otro no se movió");
    puerta.pasar(200_000_000, &mut app);
    assert_eq!(app.override_avance, 75, "y el reloj no lo pisa");
}
