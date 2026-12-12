//! finitas: la biblioteca de funciones finitas (cada cálculo una vez, con su id).
//!
//! Cada función recibe sus argumentos y devuelve su resultado, nada más. No sabe qué es
//! un CAM, un CNC ni una ventana, y no pertenece a ninguna app. Cada una tiene su id en
//! la tabla (`tabla`), el dominio declarado (fuera de él devuelve [`FueraDeDominio`],
//! nunca se calla), la precisión medida en Q64 y una prueba contra una referencia.
//!
//! Los ids están en el módulo `tabla`.
//!
//! Las funciones se usan, no se comparten: cargan sus valores en la matriz una vez y se
//! desvinculan. Después, todo lo que se mueve lo hace la suma de bits (`bits`), que es
//! la misma para todos los casos y por eso también está una sola vez.
//!
//! Sin alloc ni libc. Lo grande (las tablas de una vuelta) lo da quien llama, con su
//! tamaño calculado por `tornillo::bytes_tabla`.
#![no_std]

pub mod bits;
pub mod niveles;
pub mod orden;
pub mod tornillo;

/// El argumento quedó fuera del dominio de la función `id`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FueraDeDominio {
    /// Id de la función que rechazó el argumento.
    pub id: u8,
    /// Qué argumento y por qué, en castellano para el usuario.
    pub motivo: &'static str,
}

pub const fn fuera(id: u8, motivo: &'static str) -> FueraDeDominio {
    FueraDeDominio { id, motivo }
}
