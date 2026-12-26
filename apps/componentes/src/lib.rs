//! componentes: componentes de aplicación sobre RustGraph.
//!
//! Se dibujan dentro de un área (por ejemplo la de una vista del catálogo) y reciben los `Evento`
//! del bus. Sin alloc: lo que necesita mucha memoria (el texto del editor) lo da la aplicación.
//!
//! - `teclado` y `editor`: son de RustGraph (`rustgraph-teclado`, `rustgraph-editor`); se
//!   reexportan acá para que las apps los sigan encontrando en el mismo lugar.
//! - `menu` (las tablas de los menús): es de RustGraph (`rustgraph-interfaz`); se reexporta acá.
//! - `reproduccion`: el reloj de la simulación (tiempo, velocidad); los controles son de la app,
//!   con las piezas del catálogo.
//! - `campo` y `dialogo` (campo de una línea; abrir, guardar como y elegir carpeta): son de
//!   RustGraph (`rustgraph-interfaz`); se reexportan acá.
//! - `vista`: cámara 3D y vista de trayectorias de G-code con simulación.
#![no_std]

pub use rustgraph_interfaz::archivos as dialogo;
pub use rustgraph_interfaz::campo;
pub use rustgraph_editor as editor;
pub use rustgraph_interfaz::menu;
pub mod pieza_girada;
pub mod reproduccion;
pub use rustgraph_teclado as teclado;
pub mod vista;
