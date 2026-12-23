//! El tablero de máquina de ejemplo.
//!
//!     cargo run --release -p tablero
//!
//! Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.

#![no_std]
#![no_main]

use rustgraph_arranque::arrancar_app;
use rustgraph_arranque::entry;
use tablero::Tablero;
use tablero::TABLERO;

// La función que arranca el programa.
entry!(principal);

fn principal() -> i32 {
    let mut app = Tablero::nuevo();
    arrancar_app(&TABLERO, &mut app)
}
