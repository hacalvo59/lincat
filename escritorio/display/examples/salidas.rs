//! Lista las salidas de video de una tarjeta, sin tomarla (se puede correr desde el escritorio).
//!
//!     cargo run -p display --example salidas -- /dev/dri/card1
fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "/dev/dri/card1".into());
    let mut c = ruta.clone().into_bytes();
    c.push(0);
    println!("Salidas de {ruta}:");
    if let Err(e) = display::salidas(&c, |tipo, n, conectada, modos, w, h| {
        println!("  {tipo}-{n}: {} · {modos} modos · preferido {w}×{h}", if conectada { "conectada" } else { "desconectada" });
    }) {
        println!("  error: {e}");
    }
}
