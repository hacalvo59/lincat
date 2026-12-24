//! Una foto del tablero, sin pantalla: lo dibuja en memoria con el mismo código que el
//! programa y lo guarda en un PNG.
//!
//!     cargo run --release -p tablero --example captura_tablero -- tablero.png

use rustgraph_arranque::Evento;
use rustgraph_arranque::Point2D;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Surface;
use rustgraph_arranque::TensorWidget;
use tablero::Tablero;
use tablero::TABLERO;
use tablero::WIDGETS;

/// El tamaño de la foto.
const ANCHO: u32 = 1280;
const ALTO: u32 = 800;

fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "tablero.png".into());
    let mut tensores: Vec<TensorWidget> = (0..WIDGETS).map(|_| TensorWidget::nuevo()).collect();
    let mut app = Tablero::nuevo();
    let mut puerta = Puerta::nueva(&TABLERO, &app, (ANCHO, ALTO), &mut tensores).expect("el tablero carga");
    let mut historias = vec![rustgraph_arranque::Q64::CERO; puerta.puntos_que_pide()];
    assert!(puerta.dar_historias(&mut historias));
    // Doce minutos y medio de marcha, con un minuto de pausa en el medio: las temperaturas ya
    // subieron. Los últimos 24 segundos, de a una décima: la línea de la vibración.
    let mut ns = 0;
    while ns < 754_300_000_000 {
        puerta.pasar(ns, &mut app);
        if ns == 300_000_000_000 {
            puerta.evento(&Evento::MouseMove(Point2D::new(1000, 536)), &mut app);
            puerta.evento(&Evento::MouseClick(Point2D::new(1000, 536)), &mut app);
            puerta.evento(&Evento::MouseSuelto(Point2D::new(1000, 536)), &mut app);
        }
        if ns == 360_000_000_000 {
            puerta.evento(&Evento::MouseMove(Point2D::new(1080, 482)), &mut app);
            puerta.evento(&Evento::MouseClick(Point2D::new(1080, 482)), &mut app);
            puerta.evento(&Evento::MouseSuelto(Point2D::new(1080, 482)), &mut app);
        }
        ns += if ns + 30_000_000_000 > 754_300_000_000 { 100_000_000 } else { 1_000_000_000 };
    }
    puerta.pasar(754_300_000_000, &mut app);
    // El puntero, a un costado, para que no tape nada.
    let costado = Point2D::new(ANCHO as i32 - 30, ALTO as i32 - 30);
    puerta.evento(&Evento::MouseMove(costado), &mut app);
    let mut px = vec![0u32; (ANCHO * ALTO) as usize];
    // SAFETY: `px` mide ANCHO × ALTO y vive mientras se usa el lienzo.
    let lienzo = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
    puerta.dibujar(&lienzo);
    rustgraph_png::guardar_png(&ruta, ANCHO, ALTO, &px).expect("se guarda el PNG");
    println!("{ruta}");
}
