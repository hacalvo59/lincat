//! Captura PNG de la corrección de rotación: ventanas del escritorio giradas
//! y ampliadas SIN agujeros en el contenido, con la barra de título más
//! grande (la ventana es lo principal).
//!
//!     cargo run --release -p demo --example captura_rotacion -- captura_rotacion.png

use demo::{App, Memoria, TensorWidget, TENSORES};
use motor::q64::Q64;
use rustgraph_png::guardar_surface_png;
use rustgraph_render::Surface;

const W: u32 = 1280;
const H: u32 = 720;

fn main() {
    // Buffer de píxeles en memoria (0x00RRGGBB, fila por fila).
    let mut buf = vec![0u32; (W * H) as usize];
    // SAFETY: buf vive mientras viva la Surface.
    let s = unsafe { Surface::new(buf.as_mut_ptr(), W, H, W, 16, 8, 0) };

    // App con tema oscuro (usar_claro = false por defecto).
    let (pv, pb, pc) = Memoria::tamanos(W, H);
    let mem = Memoria { ventana: Vec::leak(vec![0u32; pv]), bloques: Vec::leak(vec![0u32; pb]), contenido: Vec::leak(vec![0u32; pc]), tensores: Vec::leak(vec![TensorWidget::nuevo(); TENSORES]) };
    let mut app = Box::new(App::nuevo(W, H, mem).expect("capas"));
    // Ventana 11: girada 45° y ampliada 2× (el caso que dejaba agujeros y,
    // ampliado más aún, mataba el proceso con el índice fuera de rango).
    app.transformar_ventana(11, Q64::de_entero(2), Q64(Q64::PI_2.0 / 2));
    // Ventana 10: 22.5° y 1.25×.
    app.transformar_ventana(10, Q64::de_fraccion(5, 4), Q64(Q64::PI_2.0 / 4));
    // Ventana 12: −30° sin escala (control).
    app.transformar_ventana(12, Q64::CERO, Q64(-(Q64::PI_2.0 / 3)));
    app.activar_ventana(11);

    // Un frame como en la pantalla: dibuja las capas una vez (con la activa
    // ya elegida) y arma todo con las ventanas transformadas.
    app.frame(&s);

    let ruta = std::env::args().nth(1).unwrap_or_else(|| "captura_rotacion.png".into());
    if let Err(e) = guardar_surface_png(&ruta, &s) {
        eprintln!("error guardando PNG: {e}");
        std::process::exit(1);
    }

    eprintln!("PNG guardado en {ruta}  ({W}x{H}, rotación sin agujeros, cabecera 46 px)");
}
