//! La prueba de la fila mezclada: un botón, un deslizador, una casilla y una etiqueta en la
//! misma fila. El panel que reparte no sabe qué es cada uno: lee la casilla 31 de la capa 0 de
//! cada tensor. El mínimo de cada uno lo pide lo que muestra (su texto, el cuadrito de la
//! casilla, el riel más chico del deslizador), y lo de adentro (el riel) lo rearma el director
//! cuando le cambia el lugar.
//!
//! ```text
//! cargo run --release -p hola --example fila_mezclada
//! ```
//!
//! El botón y la casilla no se estiran; el deslizador y la etiqueta se reparten lo que sobra, y
//! la etiqueta se alinea al final de su parte (queda contra el borde derecho). A lo alto, todos
//! van centrados. Al estirar solo cambian los lugares: no se pierde lo que se movió.

use rustgraph_arranque::declarar;
use rustgraph_arranque::q;
use rustgraph_arranque::widget;
use rustgraph_arranque::Acomodo;
use rustgraph_arranque::Alinear;
use rustgraph_arranque::App;
use rustgraph_arranque::Direccion;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Reparto;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::TensorWidget;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;
use rustgraph_arranque::Q64;
use rustgraph_catalogo::capa;
use rustgraph_logica::tensor::cn;
use rustgraph_logica::Dir;

const ADENTRO: Lugar = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
const NOMBRES: [&str; 4] = ["Aceptar", "Avance", "Activa", "Listo"];
const DESLIZADOR: u8 = 2;

fn relaciones((ancho, alto): (u32, u32)) -> Relaciones<5, 0> {
    let quieto = Acomodo { alinear_alto: Alinear::Centro, ..Acomodo::QUIETO };
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "Fila", Lugar::En([q(0), q(0), q(ancho as i64), q(alto as i64)]), ""));
    declarar(r.reparto(Reparto { direccion: Direccion::Fila, pareja: false, separacion: 12, margen: 12 }));
    declarar(r.agregar(widget::BOTON, NOMBRES[0], ADENTRO, "aceptar"));
    declarar(r.acomodo(quieto));
    declarar(r.agregar(widget::DESLIZADOR, NOMBRES[1], ADENTRO, "avance"));
    declarar(r.rango(q(0), q(100)));
    declarar(r.acomodo(Acomodo { estirar_ancho: true, ..quieto }));
    declarar(r.agregar(widget::CASILLA, NOMBRES[2], ADENTRO, "activa"));
    declarar(r.acomodo(quieto));
    declarar(r.agregar(widget::ETIQUETA, NOMBRES[3], ADENTRO, ""));
    declarar(r.acomodo(Acomodo { estirar_ancho: true, alinear_ancho: Alinear::Fin, ..quieto }));
    r
}

struct Mezcla;

impl App for Mezcla {
    fn funciones(&self) -> &'static [&'static str] {
        &["aceptar", "avance", "activa"]
    }

    fn al_tocar(&mut self, funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        println!("  (tocaste {funcion})");
        Seguir::Si
    }
}

/// Dice dónde quedó cada uno (y el riel del deslizador).
fn decir(puerta: &mut Puerta<'_, 5, 0>, (w, h): (u32, u32)) {
    println!("{w} × {h}:");
    for (k, n) in NOMBRES.iter().enumerate() {
        let e = k as u8 + 1;
        let [x, y, w, h] = puerta.director().lugar(e).expect("existe");
        print!("  {n:<8} x={x:<4} y={y:<3} {w}×{h}");
        if e == DESLIZADOR {
            let t = puerta.director().tensor(e).expect("existe");
            let [rx, _, rw, _] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
            print!("   (riel x={rx} de {rw})");
        }
        println!();
    }
}

fn main() {
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo: b"RustGraph: fila mezclada", fijo: false }, 640, 68).expect("abre");
    let mut app = Mezcla;
    let rel = relaciones(ventana.tamano());
    let mut tensores: Vec<TensorWidget> = (0..5).map(|_| TensorWidget::nuevo()).collect();
    let mut puerta = Puerta::nueva(&rel, &app, ventana.tamano(), &mut tensores).expect("carga");
    let _ = puerta.director().encender(0, capa::SOMBRA, false);
    let _ = puerta.director().encender(0, capa::BORDE, false);
    let (mw, mh) = puerta.director().minimo(0).expect("existe");
    ventana.poner_minimo(mw as u32, mh as u32).expect("el mínimo");
    println!("la fila necesita al menos {mw} × {mh}");
    let inicio = std::time::Instant::now();
    let mut tamano = (0, 0);
    let mut de_nuevo = true;
    loop {
        if tamano != ventana.tamano() {
            tamano = ventana.tamano();
            match puerta.director().poner_lugar(0, [q(0), q(0), q(tamano.0 as i64), q(tamano.1 as i64)]) {
                Ok(()) => decir(&mut puerta, tamano),
                Err(e) => println!("{} × {}: no entra ({:?})", tamano.0, tamano.1, e.tipo),
            }
            de_nuevo = true;
        }
        ventana.atender().expect("el escritorio sigue");
        while let Some(e) = ventana.leer_evento() {
            puerta.evento(&e, &mut app);
        }
        if ventana.pidio_cerrar() {
            return;
        }
        let _ = ventana.tomar_cambio();
        de_nuevo |= ventana.pide_dibujo();
        puerta.pasar(inicio.elapsed().as_nanos() as u64, &mut app);
        let lienzo = if puerta.hay_que_dibujar() || de_nuevo { ventana.lienzo() } else { None };
        let Some(lienzo) = lienzo else {
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        };
        de_nuevo = false;
        puerta.dibujar(&lienzo);
        ventana.presentar().expect("muestra");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lugares(tamano: (u32, u32)) -> ([[i64; 4]; 4], [i64; 4]) {
        let rel = relaciones(tamano);
        let mut ts: Vec<TensorWidget> = (0..5).map(|_| TensorWidget::nuevo()).collect();
        let mut p = Puerta::nueva(&rel, &Mezcla, tamano, &mut ts).expect("carga");
        let l = core::array::from_fn(|k| p.director().lugar(k as u8 + 1).unwrap());
        let riel = p.director().tensor(DESLIZADOR).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        (l, riel)
    }

    #[test]
    fn al_estirar_solo_crecen_los_que_se_estiran_y_el_riel_con_el_deslizador() {
        let (a, riel_a) = lugares((640, 68));
        let (b, riel_b) = lugares((840, 68));
        assert_eq!((b[0][2], b[2][2], b[3][2]), (a[0][2], a[2][2], a[3][2]), "botón, casilla y etiqueta miden lo mismo");
        assert_eq!(b[1][2], a[1][2] + 100, "el deslizador crece la mitad de lo que creció la ventana");
        assert_eq!(riel_b[2], riel_a[2] + 100, "y su riel, lo mismo");
        assert_eq!(b[3][0] + b[3][2], 840 - 12, "la etiqueta, contra el margen derecho");
    }

    #[test]
    fn en_el_minimo_el_riel_queda_con_su_largo_mas_chico() {
        let rel = relaciones((640, 68));
        let mut ts: Vec<TensorWidget> = (0..5).map(|_| TensorWidget::nuevo()).collect();
        let mut p = Puerta::nueva(&rel, &Mezcla, (640, 68), &mut ts).expect("carga");
        let (w, h) = p.director().minimo(0).unwrap();
        p.director().poner_lugar(0, [q(0), q(0), q(w), q(h)]).expect("en el mínimo entra");
        let riel = p.director().tensor(DESLIZADOR).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        assert_eq!(riel[2], 80, "el riel más chico (RIEL_MINIMO)");
    }
}
