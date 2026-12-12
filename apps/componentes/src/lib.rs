//! componentes: componentes de aplicación sobre RustGraph.
//!
//! Se dibujan dentro de un área (por ejemplo el `rect` de un `Tipo::Lienzo`
//! del árbol de `rustgraph-ui`) y reciben los `Evento` del bus. Sin alloc: lo
//! que necesita mucha memoria (el texto del editor) lo da la aplicación.
//!
//! - `teclado` y `editor`: son de RustGraph (`rustgraph-teclado`, `rustgraph-editor`); se
//!   reexportan acá para que las apps los sigan encontrando en el mismo lugar.
//! - `menu` y `herramientas` (barra de menús; barra de herramientas y divisor): son de RustGraph
//!   (`rustgraph-interfaz`); se reexportan acá.
//! - `reproduccion`: controles de simulación (reloj, velocidad, barra).
//! - `selector`: elegir una opción entre varias (◀ ▶).
//! - `campo` y `dialogo` (campo de una línea; abrir, guardar como y elegir carpeta): son de
//!   RustGraph (`rustgraph-interfaz`); se reexportan acá.
//! - `vista`: cámara 3D y vista de trayectorias de G-code con simulación.
#![no_std]

pub use rustgraph_interfaz::archivos as dialogo;
pub use rustgraph_interfaz::campo;
pub use rustgraph_editor as editor;
pub use rustgraph_interfaz::herramientas;
pub use rustgraph_interfaz::menu;
pub mod reproduccion;
pub mod selector;
pub use rustgraph_teclado as teclado;
pub mod vista;
