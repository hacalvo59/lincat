//! El torno: la pieza gira y la herramienta, en la torreta, se mueve en dos ejes: por el eje de
//! la pieza (Z, longitudinal) y en el radio (X, transversal). La pieza es un perfil girado,
//! como las herramientas.
//!
//! - `perfil`: la media silueta de la pieza (rectas y arcos, del frente hacia el plato).
//! - `escritura`: el G-code del torno (X en diámetro, G18, G95, G96/G97, T0101).
//! - `operaciones`: refrentar, desbastar, acabar, ranurar y tronzar.
//! - `alcance`: hasta dónde llega una plaquita con sus dos filos; lo demás es para la cuchilla.

pub mod alcance;
pub mod escritura;
pub mod operaciones;
pub mod perfil;
