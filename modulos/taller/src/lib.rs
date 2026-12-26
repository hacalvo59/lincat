//! taller: lo que hay en el taller (Q64.64, sin asignación dinámica). Lo usa sobre todo
//! el CNC: el operador elige con qué herramienta maquina (el CAM no sabe de ellas).
//!
//! - `herramienta`: las herramientas de corte (registro fijo).
//! - `perfil`: la media silueta de una herramienta (tramos de filo, cuerpo, vástago y
//!   rodamiento, rectos o en arco), su cuerpo, la hélice, el recubrimiento y las plaquitas.
//! - `biblioteca`: la biblioteca de herramientas del taller, con sus datos de corte.
//! - `material`: el grupo del material de la pieza (manda en los datos de corte y el refrigerante).
//! - `maquina`: una máquina: clase, ejes y cinemática, puestos, grupos, zonas, qué caras alcanza.
//! - `maquinas`: las máquinas del taller y su archivo (`maquinas.conf`).
#![no_std]

pub mod biblioteca;
pub mod herramienta;
pub mod maquina;
pub mod maquinas;
pub mod material;
pub mod perfil;
