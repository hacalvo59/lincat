//! La ficha de la luz que corre por el borde (`r.luz_que_corre`): una tira con la animación
//! cuadro por cuadro (la fase que pone el reloj) y otra con lo que se puede tocar (el largo, el
//! grosor, el color, la forma, el tema de CNC).

use super::tensores::{armar, D};
use super::*;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::dibujar_todos;
use rustgraph_logica::{Lugar, LuzQueCorre};

fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([Q64::de_entero(x), Q64::de_entero(y), Q64::de_entero(w), Q64::de_entero(h)])
}

/// La luz del ejemplo: la misma del botón Marcha del tablero.
const LUZ: LuzQueCorre = LuzQueCorre { color: 0xFF_FF_FF, fuerza: 220, vuelta_ms: 3_000, largo: 18, grosor: 1 };

/// El tamaño de cada cuadro de las tiras y dónde va el botón.
const TAM: (u32, u32) = (280, 90);
const EN: (i64, i64, i64, i64) = (20, 22, 240, 46);

/// Un botón sugerido «Contacto» con la luz `l`, píldora si `pildora`, a los `ms` del reloj.
fn boton(l: LuzQueCorre, pildora: bool, ms: u64) -> D {
    let mut d = armar(&["contacto"], |r| {
        r.agregar(widget::BOTON, "Contacto", en(EN.0, EN.1, EN.2, EN.3), "contacto").unwrap();
        r.variante(variante::SUGERIDO).unwrap();
        if pildora {
            r.pildora().unwrap();
        }
        r.luz_que_corre(l).unwrap();
    });
    let _ = d.mover_luz(0, ms);
    d
}

fn pintar(s: &Surface, p: &Paleta, d: &D) {
    dibujar_todos(s, p, d, &[]);
}

/// Las dos tiras.
pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    // 1. La animación: ocho cuadros de una vuelta de 3 s, uno cada 375 ms.
    let cuadros: Vec<u64> = (0..8).map(|k| k * 375).collect();
    let nombres: Vec<String> = cuadros.iter().map(|ms| format!("d.mover_luz(0, {ms}): fase {}/8", ms / 375)).collect();
    tira(
        dir,
        &format!("luz-que-corre-cuadros{sufijo}"),
        p,
        p.escritorio,
        p.fondo,
        "La luz que corre, cuadro por cuadro: dos cometas enfrentados dan la vuelta al borde en 3 s",
        TAM,
        4,
        &nombres,
        false,
        &|s, i| pintar(s, p, &boton(LUZ, true, cuadros[i])),
    );
    // 2. Qué se puede tocar: una cosa por vez.
    let casos: [(&str, LuzQueCorre, bool, Option<u8>); 8] = [
        ("la de siempre: largo 18, grosor 1", LUZ, true, None),
        ("largo: 40 (más cola)", LuzQueCorre { largo: 40, ..LUZ }, true, None),
        ("largo: 6 (una chispa)", LuzQueCorre { largo: 6, ..LUZ }, true, None),
        ("grosor: 3", LuzQueCorre { grosor: 3, ..LUZ }, true, None),
        ("color: 0xFFD27F (cálida)", LuzQueCorre { color: 0xFF_D2_7F, ..LUZ }, true, None),
        ("fuerza: 90 (tenue)", LuzQueCorre { fuerza: 90, ..LUZ }, true, None),
        ("sin r.pildora(): esquinas de 6 px", LUZ, false, None),
        ("tema de CNC: ojo RESALTADO apagado", LUZ, true, Some(capa::RESALTADO)),
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.0.to_string()).collect();
    tira(
        dir,
        &format!("luz-que-corre-que-tocar{sufijo}"),
        p,
        p.escritorio,
        p.fondo,
        "Qué se puede tocar en la luz que corre: cambiando una cosa por vez (todas a los 375 ms)",
        TAM,
        4,
        &nombres,
        false,
        &|s, i| {
            let (_, l, pildora, ojo) = casos[i];
            let mut d = boton(l, pildora, 375);
            if let Some(o) = ojo {
                assert!(d.encender(0, o, false));
            }
            pintar(s, p, &d);
        },
    );
}
