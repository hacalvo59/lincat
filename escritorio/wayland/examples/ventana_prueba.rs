//! Abre una ventana de prueba en el escritorio unos segundos, la pinta de naranja con una franja
//! que corre, y cuenta los eventos que llegan.
//!
//!     cargo run --release -p wayland --example ventana_prueba

use motor::Rect;
use rustgraph_render::Rgb;
use wayland::Ventana;

fn main() {
    let dir = std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR");
    let nombre = std::env::var("WAYLAND_DISPLAY").expect("WAYLAND_DISPLAY");
    let ruta = if nombre.starts_with('/') { nombre } else { format!("{dir}/{nombre}") };
    let segundos: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut v = Ventana::abrir(ruta.as_bytes(), b"RustGraph: prueba de ventana", wayland::Medidas { contenido: (480, 300), barra: 0, sombra: 0 }).expect("abre");
    println!("abierta: {:?}", v.tamano());
    let inicio = std::time::Instant::now();
    let (mut cuadros, mut eventos) = (0u32, 0u32);
    while inicio.elapsed().as_secs() < segundos && !v.pidio_cerrar() {
        v.atender().expect("atiende");
        while let Some(e) = v.leer_evento() {
            eventos += 1;
            println!("evento: {e:?}");
        }
        if let Some(s) = v.lienzo() {
            s.clear(Rgb::new(30, 30, 34));
            let x = (inicio.elapsed().as_millis() as i32 / 4) % 480;
            s.fill_rect(Rect::new(x, 0, 40, 300), Rgb::new(247, 129, 30));
            v.presentar().expect("presenta");
            cuadros += 1;
        } else {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    println!("cuadros: {cuadros}, eventos: {eventos}, perdidos: {}", v.perdidos());
}
