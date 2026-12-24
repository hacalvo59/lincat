//! Una foto del robot, sin pantalla: lo dibuja en memoria con el mismo código que el programa y
//! lo guarda en un PNG. El brazo, en automático, a mitad de camino entre dos poses.
//!
//!     cargo run --release -p robot --example captura_robot -- robot.png

use robot::Robot;
use robot::ROBOT;
use robot::WIDGETS;
use rustgraph_arranque::Evento;
use rustgraph_arranque::Point2D;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Surface;
use rustgraph_arranque::TensorWidget;

const ANCHO: u32 = 1280;
const ALTO: u32 = 800;

fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "robot.png".into());
    let mut tensores: Vec<TensorWidget> = (0..WIDGETS).map(|_| TensorWidget::nuevo()).collect();
    let mut app = Robot::nuevo();
    let mut puerta = Puerta::nueva(&ROBOT, &app, (ANCHO, ALTO), &mut tensores).expect("el robot carga");
    puerta.pasar(0, &mut app);
    // Con un número de pose (`-- foto.png 2`): el brazo quieto en esa pose, en manual.
    if let Some(n) = std::env::args().nth(2).and_then(|n| n.parse::<usize>().ok()) {
        app.ahora = robot::POSES[n % robot::POSES.len()].map(|g| g * 1000);
        app.destino = app.ahora;
        // En el momento 0 la app publica todo (después, solo lo que cambia).
        puerta.pasar(0, &mut app);
        return foto(&mut puerta, &mut app, &ruta);
    }
    // AUTO prendido y un rato de marcha, de a 20 ms.
    let auto = Point2D::new(920, 660);
    puerta.evento(&Evento::MouseMove(auto), &mut app);
    puerta.evento(&Evento::MouseClick(auto), &mut app);
    puerta.evento(&Evento::MouseSuelto(auto), &mut app);
    let mut ns = 0;
    while ns < 2_000_000_000 {
        ns += 20_000_000;
        puerta.pasar(ns, &mut app);
    }
    foto(&mut puerta, &mut app, &ruta);
}

/// Saca la foto con el puntero a un costado, para que no tape nada.
fn foto(puerta: &mut Puerta<'_, WIDGETS, { robot::OPCIONES }>, app: &mut Robot, ruta: &str) {
    let costado = Point2D::new(ANCHO as i32 - 30, ALTO as i32 - 30);
    puerta.evento(&Evento::MouseMove(costado), app);
    let mut px = vec![0u32; (ANCHO * ALTO) as usize];
    // SAFETY: `px` mide ANCHO × ALTO y vive mientras se usa el lienzo.
    let lienzo = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
    puerta.dibujar(&lienzo);
    rustgraph_png::guardar_png(ruta, ANCHO, ALTO, &px).expect("se guarda el PNG");
    println!("{ruta}");
}
