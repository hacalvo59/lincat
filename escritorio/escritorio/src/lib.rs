//! escritorio: **el escritorio**, lo que da vida a todo lo demás (el servidor gráfico de LINCAT,
//! sin otro debajo). Queda vivo mientras RustGraph dibuja, devuelve el resultado y desaparece:
//! aloja las ventanas y los objetos, ejecuta la tabla de lógica, convierte los cambios en avisos de
//! capa sobre el bus. Vino del crate del bus el 2026-12-06 (el bus quedó solo con los eventos).
//!
//! - `escritorio`: el director de orquesta (los objetos, los pedidos del bus, los cambios).
//! - `objeto`: el objeto universal, la única pieza del escritorio (una pila de matrices).
//! - `logica`: la tabla de lógica única que se ejecuta sobre el objeto destino.
//! - `tabla_ids`: cómo se atiende cada capa (los ids, en `rustgraph-catalogo`).
#![no_std]

pub mod contenido;
pub mod escritorio;
pub mod logica;
pub mod objeto;
pub mod tabla_ids;
