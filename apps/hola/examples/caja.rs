//! La prueba de la caja: el escritorio da el espacio (una ventana de tamaño libre, con su marco)
//! y adentro va un solo botón nuestro, siempre al medio. Sirve para ver qué hace el escritorio
//! solo (el marco, agrandar, achicar, maximizar, acomodar a media pantalla) y qué nos toca a
//! nosotros (llenar el espacio nuevo).
//!
//! ```text
//! cargo run --release -p hola --example caja
//! ```
//!
//! Cada vez que el escritorio cambia el espacio, escribe el tamaño nuevo y vuelve a poner el
//! botón al medio. Al cerrar, dice cuántos cambios hubo y cuántas veces se tocó el botón.

use rustgraph_arranque::declarar;
use rustgraph_arranque::q;
use rustgraph_arranque::variante;
use rustgraph_arranque::widget;
use rustgraph_arranque::App;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::TensorWidget;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;

/// El botón: su tamaño.
const BOTON: (u32, u32) = (140, 40);

struct Caja {
    toques: u32,
}

impl App for Caja {
    fn funciones(&self) -> &'static [&'static str] {
        &["tocar"]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        self.toques += 1;
        println!("se tocó el botón ({} veces)", self.toques);
        Seguir::Si
    }
}

/// El botón al medio de una caja de `ancho` × `alto`.
fn relaciones((ancho, alto): (u32, u32)) -> Relaciones<1, 0> {
    let mut r = Relaciones::nueva();
    let x = (ancho.saturating_sub(BOTON.0) / 2) as i64;
    let y = (alto.saturating_sub(BOTON.1) / 2) as i64;
    let lugar = Lugar::En([q(x), q(y), q(BOTON.0 as i64), q(BOTON.1 as i64)]);
    declarar(r.agregar(widget::BOTON, "Tocame", lugar, "tocar"));
    declarar(r.variante(variante::SUGERIDO));
    r
}

fn main() {
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo: b"RustGraph: la caja", fijo: false }, 320, 180).expect("abre");
    let mut app = Caja { toques: 0 };
    let mut cambios = 0;
    let inicio = std::time::Instant::now();
    loop {
        // El espacio de ahora: el botón va a su medio.
        let tamano = ventana.tamano();
        let rel = relaciones(tamano);
        let mut tensores = vec![TensorWidget::nuevo()];
        let mut puerta = Puerta::nueva(&rel, &app, tamano, &mut tensores).expect("carga");
        let mut de_nuevo = true;
        loop {
            ventana.atender().expect("el escritorio sigue");
            while let Some(e) = ventana.leer_evento() {
                puerta.evento(&e, &mut app);
            }
            if ventana.pidio_cerrar() {
                println!("cerrada: {cambios} cambios de tamaño, {} toques", app.toques);
                return;
            }
            if let Some((w, h)) = ventana.tomar_cambio() {
                cambios += 1;
                println!("el escritorio dio {w} × {h}");
                break;
            }
            de_nuevo |= ventana.pide_dibujo();
            puerta.pasar(inicio.elapsed().as_nanos() as u64, &mut app);
            let lienzo = if puerta.hay_que_dibujar() || de_nuevo { ventana.lienzo() } else { None };
            let Some(lienzo) = lienzo else {
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            };
            de_nuevo = false;
            puerta.dibujar(&lienzo);
            ventana.presentar().expect("muestra");
        }
    }
}
