//! rustgraph-interfaz: las piezas generales de una interfaz (hechas con el modelo
//! de RustGraph): el árbol, las listas, las pestañas, la pantalla dividida con divisores, los
//! diálogos (mensaje, pregunta, pedir un texto; abrir, guardar como y elegir carpeta), el campo
//! de una línea, la tabla de atajos, la barra de menús, la barra de herramientas, el menú del
//! botón derecho, el aviso flotante y la barra de progreso.
//!
//! Todas siguen la misma forma que el editor y la terminal: `procesar(evento, área)` devuelve si
//! hay que redibujar y lo que pidió el usuario; `dibujar(superficie, paleta, área, …)` dibuja.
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
pub mod vista_archivos;
pub mod dialogo;
pub mod distribucion;
pub mod herramientas;
pub mod lanzador;
pub mod lineas;
pub mod lista;
pub mod menu;
pub mod menu_contextual;
pub mod pestanas;
pub mod puntero;

pub use arbol::{AccionArbol, Arbol, ErrorArbol, Marca, NodoArbol, NODO_VACIO};
pub use archivos::{DialogoArchivo, Lugar, ModoDialogo, RespuestaDialogo};
pub use campo::CampoLinea;
pub use atajos::{Atajos, Combinacion, ErrorAtajo, MAX_ATAJOS};
pub use aviso::{dibujar_aviso, dibujar_progreso, Reposo, REPOSO_AVISO_NS};
pub use dialogo::{Dialogo, Respuesta, TipoDialogo};
pub use distribucion::{Distribucion, MAX_PANELES};
pub use lanzador::{AccionLanzador, Lanzador};
pub use lineas::{solo_lineas, EnLasLineas, Lineas, LineasFijas};
pub use lista::{AccionLista, Lista};
pub use menu::{BarraMenu, ItemMenu, Menu};
pub use menu_contextual::MenuContextual;
pub use puntero::dibujar_puntero;
pub use pestanas::{AccionPestana, Pestanas, ALTO_PESTANAS, MAX_PESTANAS};

/// Cuánto puede pasar entre dos clics para que sean un doble clic.
pub const DOBLE_CLIC_NS: u64 = rustgraph_logica::entrada::DOBLE_CLIC_NS;
/// Cuántos píxeles hay que moverse con el botón apretado para que sea un arrastre.
pub const UMBRAL_ARRASTRE: i32 = 4;

/// ¿Es un doble clic? (`mismo`: sobre lo mismo que el anterior, que fue en `antes`).
pub(crate) fn doble_clic(mismo: bool, antes: u64, ahora: u64) -> bool {
    mismo && ahora.saturating_sub(antes) <= DOBLE_CLIC_NS
}
