//! Pruebas de la puerta sin pantalla: los eventos se inventan y el dibujo va a la memoria.

extern crate std;

use std::vec;

use bus::Evento;
use motor::Point2D;
use rustgraph_logica::TensorWidget;
use rustgraph_logica::TipoError;
use rustgraph_render::Surface;
use rustgraph_teclado::codigo;

use crate::declarar;
use crate::q;
use crate::variante;
use crate::widget;
use crate::Lugar;
use crate::Puerta;
use crate::Relaciones;
use crate::Seguir;

/// El primer programa del manual: un saludo y un botón para salir.
static VENTANA: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ETIQUETA, "Hola, mundo", Lugar::En([q(40), q(40), q(300), q(30)]), ""));
    declarar(r.agregar(widget::BOTON, "Salir", Lugar::En([q(40), q(90), q(110), q(34)]), "salir"));
    declarar(r.variante(variante::SUGERIDO));
    r
};

const FUNCIONES: &[&str] = &["salir"];

/// El medio del botón «Salir».
const MEDIO_BOTON: Point2D = Point2D::new(95, 107);

fn tensores() -> [TensorWidget; 2] {
    [TensorWidget::nuevo(), TensorWidget::nuevo()]
}

#[test]
fn tocar_el_boton_avisa_su_destino() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    let mut tocados = vec::Vec::new();
    let mut al_tocar = |nombre: &'static str| {
        tocados.push(nombre);
        Seguir::Si
    };
    // Apretar sobre el botón todavía no lo toca: se toca al soltar.
    assert_eq!(puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut al_tocar), Seguir::Si);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut al_tocar), Seguir::Si);
    assert_eq!(tocados, ["salir"]);
}

#[test]
fn la_app_decide_salir() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    let mut al_tocar = |nombre: &'static str| match nombre {
        "salir" => Seguir::Salir,
        _ => Seguir::Si,
    };
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut al_tocar);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut al_tocar), Seguir::Salir);
}

#[test]
fn soltar_afuera_no_toca() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    let mut veces = 0;
    let mut al_tocar = |_: &'static str| {
        veces += 1;
        Seguir::Si
    };
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut al_tocar);
    puerta.evento(&Evento::MouseSuelto(Point2D::new(400, 400)), &mut al_tocar);
    assert_eq!(veces, 0);
}

#[test]
fn esc_sin_dueno_sale() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    let mut al_tocar = |_: &'static str| Seguir::Si;
    let esc = Evento::TeclaPresionada(codigo::ESC);
    assert_eq!(puerta.evento(&esc, &mut al_tocar), Seguir::Salir);
}

#[test]
fn un_destino_que_la_app_no_tiene_no_carga() {
    let mut t = tensores();
    let Err(e) = Puerta::nueva(&VENTANA, &["guardar"], (640, 480), &mut t) else {
        panic!("tenía que fallar: la app no tiene «salir»");
    };
    assert_eq!(e.tipo, TipoError::SinDestino);
    let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
    let mensaje = e.escribir(&mut buf).unwrap();
    assert!(mensaje.contains("salir"), "{mensaje}");
}

#[test]
fn el_puntero_sigue_al_raton_y_pide_dibujo() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    // Arranca en el medio de la pantalla.
    assert_eq!(puerta.puntero(), Point2D::new(320, 240));
    let mut px = vec![0u32; 640 * 480];
    // SAFETY: `px` mide 640 × 480 y vive mientras se usa el lienzo.
    let lienzo = unsafe { Surface::new(px.as_mut_ptr(), 640, 480, 640, 16, 8, 0) };
    puerta.dibujar(&lienzo);
    assert!(!puerta.hay_que_dibujar());
    let mut al_tocar = |_: &'static str| Seguir::Si;
    puerta.evento(&Evento::MouseMove(Point2D::new(10, 20)), &mut al_tocar);
    assert_eq!(puerta.puntero(), Point2D::new(10, 20));
    assert!(puerta.hay_que_dibujar());
    // Un evento vacío no cambia nada.
    puerta.dibujar(&lienzo);
    puerta.evento(&Evento::Nulo, &mut al_tocar);
    assert!(!puerta.hay_que_dibujar());
}

#[test]
fn dibuja_el_boton_sugerido_en_naranja() {
    let mut t = tensores();
    let mut puerta = Puerta::nueva(&VENTANA, FUNCIONES, (640, 480), &mut t).unwrap();
    let mut px = vec![0u32; 640 * 480];
    // SAFETY: `px` mide 640 × 480 y vive mientras se usa el lienzo.
    let lienzo = unsafe { Surface::new(px.as_mut_ptr(), 640, 480, 640, 16, 8, 0) };
    puerta.dibujar(&lienzo);
    // Un punto del botón, lejos del texto: el naranja del acento (245, 130, 30).
    let punto = px[95 * 640 + 45];
    let (r, g, b) = ((punto >> 16) & 0xff, (punto >> 8) & 0xff, punto & 0xff);
    assert_eq!((r, g, b), (245, 130, 30), "punto {punto:06x}");
    // El fondo de la pantalla: el de la paleta oscura.
    let fondo = px[400 * 640 + 600] & 0xff_ffff;
    assert_eq!(fondo, 0x24_2427);
}
