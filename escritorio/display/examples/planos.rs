//! Lista los planos superpuestos de una tarjeta, sin tomarla (se puede correr desde el escritorio).
//!
//!     cargo run -p display --example planos -- /dev/dri/card1
fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "/dev/dri/card1".into());
    let mut c = ruta.clone().into_bytes();
    c.push(0);
    println!("Planos superpuestos de {ruta}:");
    match display::planos(&c, |p| {
        println!(
            "  plano {}: CRTC posibles {:#b} · {} · {} · {} formatos",
            p.id,
            p.posibles,
            if p.en_uso { "en uso" } else { "libre" },
            if p.argb { "con opacidad (ARGB8888)" } else { "sin opacidad" },
            p.formatos
        );
    }) {
        Ok(n) => println!("  {n} planos"),
        Err(e) => println!("  error: {e}"),
    }
}
