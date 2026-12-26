//! codigo-g: leer, interpretar y simular código G (en streaming, sin asignación
//! dinámica, en Q64.64). Lo usan el CAM (para verificar lo que escribe), el CNC (para importar un
//! programa) y las herramientas de prueba.
//!
//! - `gcode`: la lectura línea a línea.
//! - `trayectoria`: el intérprete, de líneas a movimientos (rectas, arcos, hélices, ciclos).
//! - `compensacion`: la geometría de la compensación de radio del control (G41/G42).
//! - `simulacion`: los tiempos, el resumen del programa y la reproducción en el tiempo.
//! - `comparar`: simular un programa y medir lo más lejos que queda de una referencia (lo que
//!   leen los cubos): para verificar lo que se exporta y lo que se importa.
//! - `torno`: la simulación del torno (la barra como un radio por muestra a lo largo del eje).
#![no_std]

pub mod comparar;
pub mod compensacion;
pub mod gcode;
pub mod simulacion;
pub mod torno;
pub mod trayectoria;
