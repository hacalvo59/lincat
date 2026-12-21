//! Captura PNG del showroom con el tema oscuro.
//!
//! Genera una imagen estática del frame completo (la ventana del muestrario y sus piezas del
//! catálogo, el escritorio con sus ObjetoUniversal, la vista cartesiana y la barra de estado) y la guarda como PNG para documentar el progreso desde la terminal.
//!
//!     cargo run --release -p demo --example captura_png -- captura.png

use demo::{App, Memoria, TensorWidget, TENSORES};
use rustgraph_render::Surface;
use rustgraph_png::guardar_surface_png;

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

    // Un frame como en la pantalla: dibuja las capas de las ventanas una vez y arma todo
    // (ventana, escritorio, barra, puntero).
    app.frame(&s);

    let ruta = std::env::args().nth(1).unwrap_or_else(|| "captura_oscuro.png".into());
    if let Err(e) = guardar_surface_png(&ruta, &s) {
        eprintln!("error guardando PNG: {e}");
        std::process::exit(1);
    }

    eprintln!("PNG guardado en {ruta}  ({W}x{H}, tema oscuro)");
}
