//! Mide el costo de dibujar texto con la fuente vectorial.
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto, ancho_texto};
fn main() {
    let (w, h) = (1920u32, 1080u32);
    let mut buf = vec![0u32; (w * h) as usize];
    let s = unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) };
    let linea = "Optimizador de cortes: placa 2750×1830 mm, Ø8 ±0,1 · 45°";
    let n = 200;
    let t = std::time::Instant::now();
    for i in 0..n { dibujar_texto(&s, 10, (i % 50) * 20, linea, Rgb::new(255, 255, 255)); }
    let dt = t.elapsed();
    let chars = linea.chars().count() * n as usize;
    println!("{chars} caracteres en {:?} → {:.2} µs/carácter (ancho línea {} px)", dt, dt.as_secs_f64() * 1e6 / chars as f64, ancho_texto(linea));
}
