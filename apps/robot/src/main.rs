//! El brazo robot de ejemplo.
//!
//!     cargo run --release -p robot
//!
//! Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.

#![no_std]
#![no_main]

use robot::Robot;
use robot::ROBOT;
use rustgraph_arranque::arrancar_app;
use rustgraph_arranque::entry;

// La función que arranca el programa.
entry!(principal);

fn principal() -> i32 {
    let mut app = Robot::nuevo();
    arrancar_app(&ROBOT, &mut app)
}
