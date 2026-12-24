//! La tira del fader: el deslizador parado (variante `FADER`), en varios valores, con el
//! puntero, arrastrado, con el foco, con otro rango y con la paleta verde.

use super::tensores::{armar, verde, vuelta, D};
use super::*;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::dibujar_todos;
use rustgraph_interfaz::fader::medio_tapa;
use rustgraph_logica::{Lugar, Suceso};

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

const TAM: (u32, u32) = (150, 280);

/// El fader «VOLUMEN» de 70 × 250 al medio de la celda, de `min` a `max`, en `v`.
fn fader(min: i64, max: i64, v: i64) -> D {
    let mut d = armar(&["volumen"], |r| {
        r.agregar(widget::DESLIZADOR, "VOLUMEN", Lugar::En([q(40), q(15), q(70), q(250)]), "volumen").unwrap();
        r.variante(variante::FADER).unwrap();
        r.rango(q(min), q(max)).unwrap();
    });
    assert!(d.poner_valor(0, q(v)));
    d
}

pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    let casos: [&str; 8] = [
        "d.poner_valor(0): abajo",
        "d.poner_valor(50)",
        "d.poner_valor(100): arriba",
        "el puntero sobre la tapa",
        "arrastrada a 80",
        "con el foco (Tab): el filo",
        "r.rango(-12, 6) y 0 (dB)",
        "p.acento verde",
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.to_string()).collect();
    tira(
        dir,
        &format!("fader-que-tocar{sufijo}"),
        p,
        p.escritorio,
        p.fondo,
        "El fader: el deslizador parado, como en una consola (abajo el mínimo, arriba el máximo)",
        TAM,
        8,
        &nombres,
        false,
        &|s, i| {
            let (d, pal) = match i {
                0 => (fader(0, 100, 0), *p),
                1 => (fader(0, 100, 50), *p),
                2 => (fader(0, 100, 100), *p),
                3 => {
                    let mut d = fader(0, 100, 50);
                    let y = medio_tapa(d.tensor(0).unwrap()) as i64;
                    vuelta(&mut d, 75, y, Suceso::Movio);
                    (d, *p)
                }
                4 => {
                    let mut d = fader(0, 100, 50);
                    let y = medio_tapa(d.tensor(0).unwrap()) as i64;
                    vuelta(&mut d, 75, y, Suceso::Movio);
                    vuelta(&mut d, 75, y, Suceso::Clic);
                    // La zona va de 15 + 24 + 11 = 50 y mide 250 − 76 = 174: el 80 está en 84,8 (va de a
                    // enteros, para abajo: en 84 da 80).
                    vuelta(&mut d, 75, 84, Suceso::Movio);
                    (d, *p)
                }
                5 => {
                    let mut d = fader(0, 100, 50);
                    vuelta(&mut d, 1, 1, Suceso::Tecla(rustgraph_teclado::codigo::TAB));
                    (d, *p)
                }
                6 => (fader(-12, 6, 0), *p),
                _ => (fader(0, 100, 72), verde(p)),
            };
            let _ = capa::CONTENIDO;
            dibujar_todos(s, &pal, &d, &[]);
        },
    );
}
