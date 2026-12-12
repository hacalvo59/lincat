//! dibujo: el dibujo 2D que entra al ecosistema (Q64.32, sin asignación dinámica).
//!
//! - `contorno`: figuras 2D (recta, arco), encadenado, orientación, anidamiento y offset.
//! - `dxf`: el lector de DXF en texto, en streaming (rectas, arcos, círculos, polilíneas, puntos).
#![no_std]

pub mod contorno;
pub mod dxf;
