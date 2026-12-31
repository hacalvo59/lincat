//! Los colores: cada widget con su color propio, sin tocar el tema.
//!
//!     cargo run --release -p hola --bin colores
//!
//! `.color(…)` pinta solo el widget de su renglón: el que sigue vuelve al tema si no lleva el
//! suyo. Sirve un color con nombre (`VERDE`) o cualquier otro por su número (`0x00897B`).

#![no_std]
#![no_main]

use rustgraph_arranque::*;

entry!(principal);

/// «Común» no lleva variante ni color: el gris de los botones del tema. «Salir» es el sugerido:
/// el naranja del tema. La primera fila lleva relieve; la tercera, la forma de píldora:
/// oblongo, y circular con el ancho igual al alto.
static VENTANA: Relaciones<11, 0> = Relaciones::nueva()
    .etiqueta("Cada botón con su color", desde(40, 30))
    .boton("Marcha", en(40, 80, 120, 40), "marcha")
    .color(VERDE)
    .relieve()
    .boton("Pausa", en(180, 80, 120, 40), "pausa")
    .color(AMARILLO)
    .relieve()
    .boton("Parada", en(320, 80, 120, 40), "parada")
    .color(ROJO)
    .relieve()
    .boton("Común", en(40, 140, 120, 40), "nada")
    .boton("Turquesa", en(180, 140, 120, 40), "nada")
    .color(0x00897B)
    .boton("Salir", en(320, 140, 120, 40), SALIR)
    .sugerido()
    .boton("Oblongo", en(40, 200, 190, 40), "nada")
    .color(AZUL)
    .oblongo()
    .boton("Ir", en(250, 198, 44, 44), "nada")
    .color(VIOLETA)
    .oblongo()
    .relieve()
    .etiqueta("Este texto va en celeste", desde(40, 260))
    .color(CELESTE)
    .etiqueta("Esc o Salir para terminar", desde(40, 290));

/// Los botones de muestra no hacen nada: siguen.
fn al_tocar(_funcion: &'static str) -> Seguir {
    Seguir::Si
}

fn principal() -> i32 {
    arrancar_con(&VENTANA, &["marcha", "pausa", "parada", "nada"], al_tocar)
}
