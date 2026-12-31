//! El primer programa: una ventana con un saludo y un botón para salir.
//!
//!     cargo run --release -p hola
//!
//! Desde el escritorio abre una ventana; desde una consola de texto (Ctrl+Alt+F3), sin
//! escritorio gráfico, ocupa toda la pantalla.

#![no_std]
#![no_main]

use rustgraph_arranque::*;

entry!(principal);

/// Los widgets: un saludo en x 40, y 40 (del tamaño de su texto) y un botón que sale.
static VENTANA: Relaciones<2, 0> = Relaciones::nueva()
    .etiqueta("Hola, mundo", desde(40, 40))
    .boton("Salir", en(40, 90, 110, 34), SALIR).sugerido();

fn principal() -> i32 {
    arrancar(&VENTANA)
}
