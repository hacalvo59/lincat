//! taller: lo que hay en el taller (Q64.32, sin asignación dinámica). Lo usa sobre todo
//! el CNC: el operador elige con qué herramienta maquina (LA-NORMA: el CAM no sabe de ellas).
//!
//! - `herramienta`: las herramientas de corte (registro fijo).
//! - `biblioteca`: la biblioteca de herramientas del taller, con sus datos de corte.
//! - `maquina`: la configuración de la máquina: ejes, cinemática, puestos de herramienta.
#![no_std]

pub mod biblioteca;
pub mod herramienta;
pub mod maquina;
