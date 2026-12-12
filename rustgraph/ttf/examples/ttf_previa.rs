//! Texto con una fuente TrueType, en un PNG.
//!
//!     cargo run -p rustgraph-ttf --example ttf_previa -- salida.png [fuente.ttf] [oscuro|claro]

use rustgraph_aspecto::Paleta;
use rustgraph_render::Surface;
use rustgraph_ttf::{bytes_cache, Letras, Ttf};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let salida = args.get(1).map(String::as_str).unwrap_or("ttf.png");
    let datos = match args.get(2) {
        Some(r) => std::fs::read(r).expect("no se pudo leer la fuente"),
        None => include_bytes!("../pruebas/OpenSans-Regular.ttf").to_vec(),
    };
    let p = if args.get(3).map(String::as_str) == Some("claro") { Paleta::clara() } else { Paleta::oscura() };
    let ttf = Ttf::leer(&datos).expect("no es una fuente TrueType que se pueda leer");

    let (w, h) = (900u32, 420u32);
    let mut px = vec![0u32; (w * h) as usize];
    // SAFETY: `px` vive hasta el final y mide w × h.
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    s.clear(p.vista);
    let mut cache = vec![0u8; bytes_cache(256, 96)];
    let mut y = 20;
    for (tam, texto) in [
        (14, "LINCAT: diseño, CAM y CNC para todos. Ñandú, pingüino, acción, 25 € — 0123456789"),
        (20, "RustGraph dibuja sus letras sin floats ni bibliotecas de afuera."),
        (32, "Fresado, tallado en V y grabado"),
        (56, "Áé Ññ Üü & @ 1/2"),
        (90, "Q64 ¿?¡!"),
    ] {
        let mut l = Letras::nuevas(ttf, tam, &mut cache, 96);
        y += l.ascendente();
        l.dibujar(&s, 20, y, texto, p.texto);
        y += l.alto_linea() - l.ascendente() + 6;
        if l.faltaron > 0 {
            eprintln!("a {tam} px faltaron {} letras", l.faltaron);
        }
    }
    rustgraph_png::guardar_surface_png(salida, &s).unwrap();
    println!("guardado en {salida}");
}
