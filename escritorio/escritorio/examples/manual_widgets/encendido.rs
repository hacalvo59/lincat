//! La tira del botón redondo de encendido: una casilla con la variante `ENCENDIDO`, apagada,
//! prendida, con el puntero, hundida, de varios tamaños y con el tema de CNC.

use super::tensores::{armar, verde, vuelta, D};
use super::*;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::dibujar_todos;
use rustgraph_logica::{Lugar, Suceso};

fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([Q64::de_entero(x), Q64::de_entero(y), Q64::de_entero(w), Q64::de_entero(h)])
}

const TAM: (u32, u32) = (200, 170);

/// El botón «Encendido» en (50, 15), de `lado` (más la etiqueta), prendido o no.
fn boton(lado: i64, prendido: bool, etiqueta: &'static str) -> D {
    let x = (TAM.0 as i64 - lado) / 2;
    let mut d = armar(&["encender"], |r| {
        r.agregar(widget::CASILLA, etiqueta, en(x, 15, lado, lado + 22), "encender").unwrap();
        r.variante(variante::ENCENDIDO).unwrap();
    });
    assert!(d.poner_valor(0, Q64::de_entero(prendido as i64)));
    d
}

pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    let casos: [&str; 8] = [
        "apagado: r.variante(ENCENDIDO)",
        "prendido (un clic o Espacio)",
        "el puntero encima",
        "un clic: se prende (hundido)",
        "chico: 60 px",
        "sin etiqueta: \"\"",
        "p.acento verde",
        "ojo CONTENIDO apagado: el cuerpo",
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.to_string()).collect();
    tira(
        dir,
        &format!("encendido-que-tocar{sufijo}"),
        p,
        p.escritorio,
        p.fondo,
        "El botón redondo de encendido: una casilla que se da vuelta, dibujada como la de un aparato",
        TAM,
        4,
        &nombres,
        false,
        &|s, i| {
            let medio = (TAM.0 as i64 / 2, 15 + 50);
            let (d, pal) = match i {
                0 => (boton(100, false, "Encendido"), *p),
                1 => (boton(100, true, "Encendido"), *p),
                2 => {
                    let mut d = boton(100, false, "Encendido");
                    vuelta(&mut d, medio.0, medio.1, Suceso::Movio);
                    (d, *p)
                }
                3 => {
                    let mut d = boton(100, false, "Encendido");
                    vuelta(&mut d, medio.0, medio.1, Suceso::Movio);
                    vuelta(&mut d, medio.0, medio.1, Suceso::Clic);
                    (d, *p)
                }
                4 => (boton(60, true, "Bomba"), *p),
                5 => (boton(100, true, ""), *p),
                6 => (boton(100, true, "Encendido"), verde(p)),
                _ => {
                    let mut d = boton(100, true, "Encendido");
                    assert!(d.encender(0, capa::CONTENIDO, false));
                    (d, *p)
                }
            };
            dibujar_todos(s, &pal, &d, &[]);
        },
    );
}
