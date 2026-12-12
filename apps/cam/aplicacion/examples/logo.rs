//! Genera un `logo.png` de muestra (RGBA, con transparencia) usando RustGraph.
//!
//!     cargo run --example logo -- logo.png

use motor::Rect;
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// PNG RGBA mínimo (DEFLATE sin comprimir).
fn png_rgba(ancho: u32, alto: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc(datos: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in datos {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        c ^ 0xFFFF_FFFF
    }
    fn chunk(out: &mut Vec<u8>, tipo: &[u8; 4], datos: &[u8]) {
        out.extend_from_slice(&(datos.len() as u32).to_be_bytes());
        let mut td = tipo.to_vec();
        td.extend_from_slice(datos);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc(&td).to_be_bytes());
    }
    let mut crudo = Vec::new();
    for y in 0..alto as usize {
        crudo.push(0);
        crudo.extend_from_slice(&rgba[y * ancho as usize * 4..(y + 1) * ancho as usize * 4]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, bloque) in crudo.chunks(65535).enumerate() {
        let ultimo = (i + 1) * 65535 >= crudo.len();
        z.push(ultimo as u8);
        z.extend_from_slice(&(bloque.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(bloque.len() as u16)).to_le_bytes());
        z.extend_from_slice(bloque);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &crudo {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&ancho.to_be_bytes());
    ihdr.extend_from_slice(&alto.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn main() {
    let salida = std::env::args().nth(1).unwrap_or_else(|| "logo.png".into());
    let (w, h) = (360u32, 200u32);
    // Se dibuja en blanco sobre negro: el brillo es la cobertura (alfa).
    let mut mascara = vec![0u32; (w * h) as usize];
    let s = unsafe { Surface::new(mascara.as_mut_ptr(), w, h, w, 16, 8, 0) };
    let blanco = Rgb::new(255, 255, 255);
    // Engranaje simple: disco con dientes y un agujero.
    let (cx, cy) = (100, 100);
    for i in 0..12 {
        let a = i as f64 * std::f64::consts::TAU / 12.0;
        let (dx, dy) = ((a.cos() * 70.0) as i32, (a.sin() * 70.0) as i32);
        s.fill_circle(cx + dx, cy + dy, 14, blanco);
    }
    s.fill_circle(cx, cy, 66, blanco);
    s.fill_circle(cx, cy, 30, Rgb::new(0, 0, 0));
    // Texto.
    let f = Fuente::TITULO.con_alto(44).negrita();
    dibujar_texto_con(&s, 190, 46, "TALLER", &f, blanco);
    let f2 = Fuente::NORMAL.con_alto(24);
    dibujar_texto_con(&s, 192, 104, "mecanizado", &f2, blanco);
    dibujar_texto_con(&s, 192, 134, "CNC", &f2, blanco);
    s.fill_rect(Rect::new(192, 96, ancho_texto_con("mecanizado", &f2), 2), blanco);
    // Azul Adwaita, con el brillo como transparencia.
    let (r, g, b) = (0x35u8, 0x84u8, 0xE4u8);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for &p in &mascara {
        let alfa = ((p >> 16) & 0xFF) as u8;
        rgba.extend_from_slice(&[r, g, b, alfa]);
    }
    std::fs::write(&salida, png_rgba(w, h, &rgba)).unwrap();
    println!("{salida}: {w}x{h} RGBA");
}
