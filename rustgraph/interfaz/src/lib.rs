//! rustgraph-interfaz: el dibujo de los widgets del catálogo leído de su tensor (`capas`) y lo
//! que las apps arman con ellos: la barra de menús (`barra_menus`), el lanzador de órdenes, la
//! vista de archivos, el puntero; y los datos que esas piezas muestran: los nodos del árbol, la
//! lista de archivos de una carpeta, las tablas de menús y de atajos, las líneas, el campo de una
//! línea, el aviso flotante y la barra de progreso.
//!
//! Sin memoria dinámica: lo grande lo da la app; lo chico va en arreglos fijos con su tope.
#![no_std]

pub mod arbol;
/// Diálogo de archivos: abrir, guardar como y elegir una carpeta.
pub mod archivos;
pub mod atajos;
pub mod aviso;
/// Campo de texto de una línea (UTF-8, con teclas muertas).
pub mod campo;
/// El dibujo de los widgets de la lógica, leído de su tensor.
pub mod barra_menus;
pub mod capas;
pub mod graficos;
pub mod vista_archivos;
pub mod dialogo;
pub mod lanzador;
pub mod lineas;
pub mod brazo;
pub mod fader;
pub mod interruptor;
pub mod jog;
pub mod luz_borde;
pub mod medidores;
pub mod menu;
pub mod pestanas;
pub mod puntero;

pub use arbol::{AccionArbol, Arbol, ErrorArbol, Marca, NodoArbol, NODO_VACIO};
pub use archivos::{DialogoArchivo, Lugar, ModoDialogo, RespuestaDialogo};
pub use campo::CampoLinea;
pub use atajos::{Atajos, Combinacion, ErrorAtajo, MAX_ATAJOS};
pub use aviso::{dibujar_aviso, dibujar_progreso, Reposo, REPOSO_AVISO_NS};
pub use dialogo::Respuesta;
pub use lanzador::{AccionLanzador, Lanzador};
pub use lineas::{solo_lineas, EnLasLineas, Lineas, LineasFijas};
pub use menu::{ItemMenu, Menu};
pub use puntero::{dibujar_cruz, dibujar_puntero};
pub use pestanas::{AccionPestana, ALTO_PESTANAS};
