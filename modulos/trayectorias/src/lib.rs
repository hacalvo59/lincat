//! trayectorias: **el generador de trayectorias**, de quien lo necesite (el CAM
//! cuando tiene una herramienta asignada, el CNC con la que eligió el operador, la optimización de
//! cortes). Recibe su pedido (`pedido`) y la herramienta; no depende del proceso del CAM.
//!
//! - `generador`: contornos → código G (compensación, pasadas, agujeros, planeado).
//! - `recorte`: por dónde puede andar el centro de la fresa sin morder (el offset).
//! - `pasadas`: el camino compensado de un contorno o de una cajera.
//! - `cadena`: sobre la línea con el tensor (el grabado y los contornos por la línea).
//! - `agujeros`, `perforado`: las operaciones sobre agujeros y ranuras, los ciclos.
//! - `pedido`: cómo perforar, cómo planear.
//! - `relieve`, `en_v`: el tallado de superficies y el tallado en V por la línea del medio.
//! - `sierra`: el disco que corta rectas.
//! - `bloque`: ensayo del vaciado en bloque (subprograma en XY, bajadas afuera, la pared con G41 D).
//! - `redonda`: ensayo de la cajera redonda escrita como la sierra (instrucción + setup).
//! - `torno`: la pieza que gira: el perfil, el G-code del torno y sus operaciones.
#![no_std]

pub mod agujeros;
pub mod bloque;
pub mod cadena;
pub mod en_v;
pub mod generador;
pub mod pasadas;
pub mod pedido;
pub mod perforado;
pub mod recorte;
pub mod redonda;
pub mod relieve;
pub mod sierra;
pub mod torno;
