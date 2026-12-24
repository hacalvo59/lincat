//! Las tiras del jog (el deslizador con el cero en el medio) y del brazo robot (con el ángulo
//! de cada articulación flotando encima).

use super::tensores::{verde, vuelta, D};
use super::*;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::dibujar_todos;
use rustgraph_logica::{Aplicacion, Director, Lugar, Opcion, Suceso, TensorWidget};

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(w), q(h)])
}

fn cargar(r: super::tensores::Rel) -> D {
    let r: &'static super::tensores::Rel = Box::leak(Box::new(r));
    let app = Aplicacion { funciones: &["jog"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(1200), q(900)] };
    Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga")
}

/// Un jog de 380 × 40 de `min` a `max` en `v`.
fn jog(min: i64, max: i64, v: i64) -> D {
    let mut r = super::tensores::Rel::nueva();
    r.agregar(widget::DESLIZADOR, "", en(20, 20, 380, 40), "jog").unwrap();
    r.variante(variante::JOG).unwrap();
    r.rango(q(min), q(max)).unwrap();
    let mut d = cargar(r);
    assert!(d.poner_valor(0, q(v)));
    d
}

/// Un brazo de 360 × 330 con los ángulos `angulos`.
fn brazo(angulos: &[i64]) -> D {
    const NOMBRES: [&str; 6] = ["J1", "J2", "J3", "J4", "J5", "J6"];
    let mut r = super::tensores::Rel::nueva();
    r.agregar(widget::BRAZO, "BRAZO", en(10, 10, 360, 330), "").unwrap();
    for n in &NOMBRES[..angulos.len()] {
        r.opcion(Opcion::parte(n, n)).unwrap();
    }
    let mut d = cargar(r);
    for (k, a) in angulos.iter().enumerate() {
        assert!(d.poner_parte(0, k, q(*a)));
    }
    d
}

pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    // 1. El jog.
    let casos: [&str; 8] = [
        "d.poner_valor(0): en el cero",
        "+120: lleno a la derecha",
        "-80: lleno a la izquierda",
        "en la punta: +200",
        "el puntero sobre la tapa",
        "con el foco (Tab): la cajita",
        "r.rango(0, 100): el cero a la izquierda",
        "p.acento verde",
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.to_string()).collect();
    tira(dir, &format!("jog-que-tocar{sufijo}"), p, p.escritorio, p.fondo, "El jog: el cero en el medio, lo lleno sale del cero hacia el valor", (420, 80), 2, &nombres, false, &|s, i| {
        let (d, pal) = match i {
            0 => (jog(-200, 200, 0), *p),
            1 => (jog(-200, 200, 120), *p),
            2 => (jog(-200, 200, -80), *p),
            3 => (jog(-200, 200, 200), *p),
            4 => {
                let mut d = jog(-200, 200, 65);
                let x = rustgraph_interfaz::jog::x_de(q(65), 20 + 64 + 8 + 30 + 8, 380 - 64 - 8 - 30 - 8 - 8 - 24, (q(-200), q(200)));
                vuelta(&mut d, x as i64, 40, Suceso::Movio);
                (d, *p)
            }
            5 => {
                let mut d = jog(-200, 200, 65);
                vuelta(&mut d, 1, 1, Suceso::Tecla(rustgraph_teclado::codigo::TAB));
                (d, *p)
            }
            6 => (jog(0, 100, 40), *p),
            _ => (jog(-200, 200, 65), verde(p)),
        };
        dibujar_todos(s, &pal, &d, &[]);
    });
    // 2. El brazo.
    let casos: [&str; 8] = [
        "todo en 0: parado derecho",
        "J1 +90: el hombro acostado",
        "J1 +50, J2 +75, J3 +55",
        "con signo: -40, +100, +60, +60",
        "dos eslabones",
        "seis eslabones (lo más)",
        "ojo RESALTADO apagado (CNC): sin anillos",
        "p.acento verde",
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.to_string()).collect();
    tira(dir, &format!("brazo-que-tocar{sufijo}"), p, p.escritorio, p.fondo, "El brazo: cada ángulo se suma a los de abajo; encima de cada articulación, su anillo", (380, 350), 4, &nombres, false, &|s, i| {
        let (d, pal) = match i {
            0 => (brazo(&[0, 0, 0, 0]), *p),
            1 => (brazo(&[90, 0, 0, 0]), *p),
            2 => (brazo(&[50, 75, 55, 0]), *p),
            3 => (brazo(&[-40, 100, 60, 60]), *p),
            4 => (brazo(&[40, 90]), *p),
            5 => (brazo(&[20, 40, 40, 30, 30, 20]), *p),
            6 => {
                let mut d = brazo(&[50, 75, 55, 0]);
                assert!(d.encender(0, capa::RESALTADO, false));
                (d, *p)
            }
            _ => (brazo(&[50, 75, 55, 0]), verde(p)),
        };
        dibujar_todos(s, &pal, &d, &[]);
    });
}
