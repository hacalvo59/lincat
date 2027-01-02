//! cam-biblioteca: estructuras de CAM compartidas por las apps del ecosistema
//! (la UI de cada app vive en su propio proyecto).
//!
//! - `gcode`: lectura de G-code línea a línea.
//! - `trayectoria`: intérprete G-code → movimientos (rectas, arcos, hélices).
//! - `simulacion`: tiempos, resumen del programa y reproducción en el tiempo.
//! - `herramienta`, `maquina`: configuración de herramientas y máquina.
//! - `dxf`: lector de DXF (rectas, arcos, círculos, polilíneas, puntos).
//! - `contorno`: figuras 2D, encadenado, orientación, anidamiento y offset.
//! - `generador`: contornos → G-code (compensación, pasadas, agujeros).
//! - `numeros`: conversiones y raíz del mecanizado, sin libm.
//! - `sujecion`: la morsa o las bridas que agarran el bloque (lo que se esquiva y se verifica).
//! - `torno`: el trabajo de torno (el medio perfil del croquis, el programa y su verificación).
//!
//! Filosofía RustGraph: `no_std`, sin alloc, registros de tamaño fijo y punto
//! fijo Q64.64 (`motor::q64`): determinista y sin límite práctico de
//! rango (±9·10¹⁸ mm, resolución 2⁻⁶⁴). Los programas se procesan en streaming,
//! así que su tamaño no está acotado por la memoria.
//!
//! Pendientes (llegaron sin código y quedan fuera del árbol): cinematica,
//! exportacion, operaciones, postprocesador, seguridad, simulacion_material.
#![no_std]

// Los módulos que viven en su propia biblioteca (2026-12-06), re-exportados para que lo que los
// usa por `cam_biblioteca::…` no se entere del cambio.
pub use codigo_g::{compensacion, gcode, simulacion, trayectoria};
pub use dibujo::{contorno, dxf};
pub use fijos::{lista, nombre, numeros};
pub use taller::{biblioteca, herramienta, maquina, maquinas, material, perfil};
pub use trayectorias::{agujeros, generador, sierra};
pub use trayectorias::relieve as generador_relieve;
pub use trayectorias::en_v as generador_en_v;

pub mod capas;
pub mod carga;
pub mod vuelta;
pub mod vaciado;
pub mod pasos;
pub mod perforado;
pub mod proceso;
pub mod sujecion;
pub mod torno;
pub mod tensor;
#[cfg(test)]
mod prueba_material;
