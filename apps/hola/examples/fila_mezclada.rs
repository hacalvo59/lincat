//! La prueba de la fila mezclada: lo mismo que los tres botones, pero con widgets distintos en
//! la misma fila (un botón, un deslizador, una casilla y una etiqueta). La fila no sabe qué es
//! cada uno: lee la casilla 31 de la capa 0 de cada tensor y reparte. Lo de adentro de cada
//! widget (el riel del deslizador) lo rearma el director cuando le cambia el lugar.
//!
//! ```text
//! cargo run --release -p hola --example fila_mezclada
//! ```
//!
//! El botón y la casilla no se estiran; el deslizador y la etiqueta se reparten lo que sobra, y
//! la etiqueta se alinea al final de su parte (queda contra el borde derecho). A lo alto, todos
//! van centrados. La puerta se arma una sola vez: al estirar no se pierde lo que se movió (el
//! valor del deslizador, la casilla marcada); solo cambian los lugares.

#[path = "comun/acomodo.rs"]
mod acomodo;

use acomodo::{minimo_fila, repartir, Acomodo, Alinear, Fila, NoEntra};
use rustgraph_arranque::declarar;
use rustgraph_arranque::q;
use rustgraph_arranque::widget;
use rustgraph_arranque::App;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::TensorWidget;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;
use rustgraph_catalogo::capa;
use rustgraph_logica::tensor::cn;
use rustgraph_logica::Dir;

const NOMBRES: [&str; 4] = ["Aceptar", "Avance", "Activa", "Listo"];
const DESLIZADOR: u8 = 1;

/// La fila y lo que guarda cada uno en su casilla 31.
fn diseno() -> (Fila, [Acomodo; 4]) {
    let quieto = |minimo| Acomodo { estirar_ancho: false, estirar_alto: false, alinear_ancho: Alinear::Llenar, alinear_alto: Alinear::Centro, minimo };
    let boton = quieto((100, 34));
    let deslizador = Acomodo { estirar_ancho: true, alinear_ancho: Alinear::Llenar, ..quieto((160, 44)) };
    let casilla = quieto((110, 24));
    let etiqueta = Acomodo { estirar_ancho: true, alinear_ancho: Alinear::Fin, ..quieto((50, 20)) };
    (Fila { pareja: false, separacion: 12, margen: 12 }, [boton, deslizador, casilla, etiqueta])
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

fn main() {
    let (fila, hijos) = diseno();
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo: b"RustGraph: fila mezclada", fijo: false }, 640, 68).expect("abre");
    let minimo = minimo_fila(&fila, &hijos);
    ventana.poner_minimo(minimo.0, minimo.1).expect("el mínimo");
    println!("la fila necesita al menos {} × {}", minimo.0, minimo.1);
    let mut app = Mezcla;
    let inicio = std::time::Instant::now();
    let mut rel: Relaciones<4, 0> = Relaciones::nueva();
    let en = |w: u16, h: u16| Lugar::En([q(0), q(0), q(w as i64), q(h as i64)]);
    declarar(rel.agregar(widget::BOTON, NOMBRES[0], en(100, 34), "aceptar"));
    declarar(rel.agregar(widget::DESLIZADOR, NOMBRES[1], en(160, 44), "avance"));
    declarar(rel.rango(q(0), q(100)));
    declarar(rel.agregar(widget::CASILLA, NOMBRES[2], en(110, 24), "activa"));
    declarar(rel.agregar(widget::ETIQUETA, NOMBRES[3], en(50, 20), ""));
    let mut tensores: Vec<TensorWidget> = (0..4).map(|_| TensorWidget::nuevo()).collect();
    // Una sola puerta: al estirar solo cambian los lugares, no lo que el usuario movió.
    let mut puerta = Puerta::nueva(&rel, &app, ventana.tamano(), &mut tensores).expect("carga");
    for (e, h) in hijos.iter().enumerate() {
        assert!(puerta.director().poner_libre(e as u8, h.bits()), "el widget {e} existe");
    }
    let mut tamano = (0, 0);
    let mut de_nuevo = true;
    loop {
        if tamano != ventana.tamano() {
            tamano = ventana.tamano();
            acomodar(&mut puerta, &fila, tamano);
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

/// Lee las casillas 31 de los tensores, reparte la fila y pone cada lugar.
fn acomodar(puerta: &mut Puerta<'_, 4, 0>, fila: &Fila, tamano: (u32, u32)) {
    let mut leidos = [Acomodo::de(0); 4];
    for (e, l) in leidos.iter_mut().enumerate() {
        *l = Acomodo::de(puerta.director().libre(e as u8).expect("existe"));
    }
    let mut lugares = [[0u32; 4]; 4];
    match repartir(fila, &leidos, tamano, &mut lugares) {
        Ok(()) => {
            println!("{} × {}:", tamano.0, tamano.1);
            for (e, [x, y, w, h]) in lugares.iter().enumerate() {
                let r = [q(*x as i64), q(*y as i64), q(*w as i64), q(*h as i64)];
                puerta.director().poner_lugar(e as u8, r).expect("entra");
                print!("  {:<8} x={x:<4} y={y:<3} {w}×{h}", NOMBRES[e]);
                if e as u8 == DESLIZADOR {
                    let t = puerta.director().tensor(e as u8).expect("existe");
                    let [rx, _, rw, _] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
                    print!("   (riel x={rx} de {rw})");
                }
                println!();
            }
        }
        Err(NoEntra::Espacio(w, h)) => println!("{} × {}: no entran (la fila necesita {w} × {h})", tamano.0, tamano.1),
        Err(NoEntra::Hijos) => println!("la fila tiene más hijos de los que reparte"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_uno_se_porta_segun_su_casilla() {
        let (fila, hijos) = diseno();
        let mut l = [[0; 4]; 4];
        // 640: espacio 640 − 24 − 36 = 580; mínimos 100 + 160 + 110 + 50 = 420; sobran 160,
        // 80 al deslizador y 80 a la etiqueta. Alto útil 68 − 24 = 44, todos centrados.
        repartir(&fila, &hijos, (640, 68), &mut l).expect("entra");
        assert_eq!(l[0], [12, 17, 100, 34], "el botón no se estira");
        assert_eq!(l[1], [124, 12, 240, 44], "el deslizador toma su parte");
        assert_eq!(l[2], [376, 22, 110, 24], "la casilla no se estira");
        assert_eq!(l[3], [578, 24, 50, 20], "la etiqueta, al final de su parte: contra el margen derecho");
        assert_eq!(l[3][0] + l[3][2], 640 - 12);
    }

    #[test]
    fn al_estirar_solo_crecen_los_que_se_estiran() {
        let (fila, hijos) = diseno();
        let (mut a, mut b) = ([[0; 4]; 4], [[0; 4]; 4]);
        repartir(&fila, &hijos, (640, 68), &mut a).expect("entra");
        repartir(&fila, &hijos, (840, 68), &mut b).expect("entra");
        assert_eq!((b[0][2], b[2][2], b[3][2]), (a[0][2], a[2][2], a[3][2]), "botón, casilla y etiqueta miden lo mismo");
        assert_eq!(b[1][2], a[1][2] + 100, "el deslizador crece la mitad de lo que creció la ventana");
        assert_eq!(b[3][0], a[3][0] + 200, "la etiqueta sigue contra el borde derecho");
    }
}
