//! rustgraph-logica: la lógica de los widgets, separada del widget (La norma, 7 bis).
//!
//! - `tensor`: el tensor del widget, 7 matrices de 8 × 4 casillas Q64 (128 bits + 1 byte de
//!   control, lo mismo que viaja en el bus). Lleva datos y estado; la lógica no vive ahí.
//! - `arbol`: las filas y las funciones del árbol (sus nodos los da la app: él guarda solo
//!   las filas que se ven, con su nivel).
//! - `campo`: el campo de texto (su texto vive en el tensor; lo edita el campo de siempre).
//! - `dialogo`: la geometría y las funciones del diálogo (su texto lo da la app al abrirlo).
//! - `entrada`: lo que trajo el bus en la vuelta (el puntero y el suceso).
//! - `funciones`: las funciones de la interfaz, una por número del catálogo de Funciones
//!   (`rustgraph-catalogo`), todas con la misma firma.
//! - `lista`: la geometría y las funciones de la lista (sus filas las da la app).
//! - `nodos`: los nodos de lógica: qué funciones corren y en qué orden.
//! - `pestanas`: la geometría y las funciones de las pestañas (sus títulos los da la app).
//! - `widgets`: la carcasa de cada widget: qué enciende, qué nodo usa, cuántas opciones lleva.
//! - `relaciones`: lo que escribe el programador: una fila por widget usado (la entidad).
//! - `director`: une las tablas al cargar (plan fijo, errores al leer) y corre el plan en cada
//!   vuelta del ciclo T; devuelve qué funciones de la app hay que correr.
#![no_std]

pub mod acomodo;
pub mod arbol;
pub mod campo;
pub mod dialogo;
pub mod encadenar;
pub mod divisor;
pub mod globo;
pub mod vista;
pub mod linea;
pub mod transformacion;
pub mod pedir;
pub mod director;
pub mod entrada;
pub mod funciones;
pub mod lista;
pub mod luz;
pub mod nodos;
pub mod pestanas;
pub mod relaciones;
pub mod tensor;
pub mod widgets;

pub use acomodo::{Acomodo, Alinear, Direccion, Reparto};
pub use director::{bytes_memoria, Aplicacion, Director, ErrorCarga, Renglon, Salida, TipoError, LARGO_MENSAJE};
pub use encadenar::{desde, en};
pub use entrada::{Entrada, Suceso};
pub use funciones::{funcion, Funcion};
pub use luz::{Esquina, Luz, LuzQueCorre, MAX_GROSOR_LUZ, VUELTA_MAX_MS, VUELTA_MIN_MS};
pub use nodos::{nodo, Nodo};
pub use relaciones::{declarar, EnLugar, ErrorRelacion, Lugar, Opcion, Relacion, Relaciones, Sombra, MAX_ALCANCE_LUZ, MAX_BLUR_SOMBRA, MAX_DY_SOMBRA};
pub use tensor::{Dir, TensorWidget};
pub use widgets::{def, Contenedor, DefWidget, Valor};
