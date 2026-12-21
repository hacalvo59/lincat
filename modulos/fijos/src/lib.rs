//! fijos: los registros de tamaño fijo que usan todas las bibliotecas del ecosistema
//! (sin asignación dinámica). Cada archivo, un módulo simple; el que lo necesita lo usa.
//!
//! - `nombre`: un nombre de 32 bytes (herramientas, capas, operaciones) y textos fijos de otro largo.
//! - `lista`: una lista de capacidad fija (para los registros de configuración).
//! - `numeros`: los números de trabajo del mecanizado (de Q64 a float para las islas que lo usan, y su raíz, sin libm).
#![no_std]

pub mod lista;
pub mod nombre;
pub mod numeros;
