//! Lee, desde afuera, dónde quedaron los botones de una app del escritorio y avisa cada vez que
//! cambian (por ejemplo, al estirar la ventana). No carga nada de la app: pregunta por el canal
//! de accesibilidad.
//!
//! ```text
//! gtk4-builder-tool preview --id=fila TMP/gtk/tres_botones.ui &
//! cargo run --release -p accesibilidad --example lugares -- builder 30
//! ```
//!
//! El primer dato es un pedazo del nombre de la app; el segundo, cuántos segundos mirar.

use accesibilidad::{Accesibilidad, Lugar, Nodo, Widget, BOTON};

fn main() {
    let mut args = std::env::args().skip(1);
    let pedazo = args.next().unwrap_or_else(|| "builder".into());
    let segundos: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(30);
    let Ok(sesion) = std::env::var("DBUS_SESSION_BUS_ADDRESS") else {
        eprintln!("no hay bus de la sesión (DBUS_SESSION_BUS_ADDRESS)");
        std::process::exit(1);
    };
    let mut a = match Accesibilidad::abrir(sesion.as_bytes()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("no se pudo abrir el canal de accesibilidad: {e}");
            std::process::exit(1);
        }
    };
    let app = match a.buscar_app(pedazo.as_bytes()) {
        Ok(Some(app)) => app,
        Ok(None) => {
            eprintln!("no hay ninguna app con «{pedazo}» en el nombre");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("falló la búsqueda: {e}");
            std::process::exit(1);
        }
    };
    println!("app: {}", a.nombre(&app).map(|t| t.como_str().to_string()).unwrap_or_default());
    let mut pila = vec![Nodo::VACIO; 512];
    let mut antes: Vec<(String, Lugar)> = Vec::new();
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(segundos);
    while std::time::Instant::now() < fin {
        let mut salida = [Widget::VACIO; 64];
        let inicio = std::time::Instant::now();
        let n = match a.recorrer(&app, BOTON, &mut pila, &mut salida) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("se cortó: {e}");
                return;
            }
        };
        let tardo = inicio.elapsed();
        let ahora: Vec<(String, Lugar)> = salida[..n].iter().map(|w| (w.nombre.como_str().to_string(), w.lugar)).collect();
        if ahora != antes {
            println!("── {} botones (leídos en {:.1} ms)", n, tardo.as_secs_f64() * 1000.0);
            for (nombre, l) in &ahora {
                println!("  {:<12} x={:<5} y={:<5} {}×{}", nombre, l.x, l.y, l.ancho, l.alto);
            }
            antes = ahora;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
