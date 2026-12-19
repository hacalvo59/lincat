//! rustgraph-logica: la lógica de los widgets, separada del widget (La norma, 7 bis).
//!
//! - `tensor`: el tensor del widget, 7 matrices de 8 × 4 casillas Q64 (128 bits + 1 byte de
//!   control, lo mismo que viaja en el bus). Lleva datos y estado; la lógica no vive ahí.
//! - `entrada`: lo que trajo el bus en la vuelta (el puntero y el suceso).
//! - `funciones`: las funciones de la interfaz, una por número del catálogo de Funciones
//!   (`rustgraph-catalogo`), todas con la misma firma.
//!
//! Faltan los nodos de lógica (qué funciones, en qué orden) y el director que los corre en
//! cada vuelta del ciclo T (pasos 3 y 4 de «Cómo se construye»).
#![no_std]

pub mod entrada;
pub mod funciones;
pub mod tensor;

pub use entrada::{Entrada, Suceso};
pub use funciones::{funcion, Funcion};
pub use tensor::{Dir, TensorWidget};
