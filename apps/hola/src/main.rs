//! El primer programa: una ventana con un saludo y un botón para salir.
//!
//!     cargo run --release -p hola
//!
//! Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.

#![no_std]
#![no_main]

use rustgraph_arranque::arrancar;
use rustgraph_arranque::declarar;
use rustgraph_arranque::entry;
use rustgraph_arranque::q;
use rustgraph_arranque::variante;
use rustgraph_arranque::widget;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;

// La función que arranca el programa.
entry!(principal);

/// Los widgets de la ventana: un saludo y un botón.
static VENTANA: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();

    // El saludo: una etiqueta en x 40, y 40, de 300 × 30 píxeles. No hace nada al tocarla.
    let saludo = Lugar::En([q(40), q(40), q(300), q(30)]);
    declarar(r.agregar(widget::ETIQUETA, "Hola, mundo", saludo, ""));

    // El botón: al tocarlo, corre la función «salir» de la app.
    let boton = Lugar::En([q(40), q(90), q(110), q(34)]);
    declarar(r.agregar(widget::BOTON, "Salir", boton, "salir"));
    declarar(r.variante(variante::SUGERIDO));

    r
};

/// Las funciones de la app, por nombre.
const FUNCIONES: &[&str] = &["salir"];

/// Lo que hace la app cuando se toca un widget.
fn al_tocar(funcion: &'static str) -> Seguir {
    match funcion {
        "salir" => Seguir::Salir,
        _ => Seguir::Si,
    }
}

fn principal() -> i32 {
    arrancar(&VENTANA, FUNCIONES, al_tocar)
}
