//! La prueba de los tres botones: lo mismo que la fila de la biblioteca del escritorio de
//! `TMP/gtk/tres_botones.ui`, armado con lo nuestro. Un panel que reparte en fila pareja (con
//! su separación y su margen) y tres botones que se estiran: cada uno guarda su acomodo en la
//! casilla 31 de su capa 0, y el director reparte cada vez que el escritorio cambia el espacio.
//!
//! ```text
//! cargo run --release -p hola --example tres_botones
//! ```
//!
//! Abre a 412 × 64: a lo ancho, los botones quedan donde los puso la biblioteca del escritorio
//! (leído por el canal de accesibilidad: 12/122, 146/121, 279/121). Con `RUSTGRAPH_SUELTA=1` la
//! fila no es pareja: cada uno toma su mínimo (su texto) y lo que sobra se reparte entre los que
//! se estiran (Dos no se estira y queda centrado en su lugar).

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

const ADENTRO: Lugar = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };

/// La fila y sus tres botones. Suelta: no es pareja, y Dos no se estira y va al centro.
fn relaciones(suelta: bool, (ancho, alto): (u32, u32)) -> Relaciones<4, 0> {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "Fila", Lugar::En([q(0), q(0), q(ancho as i64), q(alto as i64)]), ""));
    declarar(r.reparto(Reparto { direccion: Direccion::Fila, pareja: !suelta, separacion: 12, margen: 12 }));
    let llena = Acomodo { estirar_ancho: true, estirar_alto: true, ..Acomodo::QUIETO };
    let quieto = Acomodo { alinear_ancho: Alinear::Centro, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO };
    for (k, n) in ["Uno", "Dos", "Tres"].into_iter().enumerate() {
        declarar(r.agregar(widget::BOTON, n, ADENTRO, "tocar"));
        declarar(r.acomodo(if suelta && k == 1 { quieto } else { llena }));
    }
    r
}

struct Tres;

impl App for Tres {
    fn funciones(&self) -> &'static [&'static str] {
        &["tocar"]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }
}

/// Dice dónde quedó cada botón.
fn decir(puerta: &mut Puerta<'_, 4, 0>, (w, h): (u32, u32)) {
    print!("{w} × {h}:");
    for (e, n) in [(1u8, "Uno"), (2, "Dos"), (3, "Tres")] {
        let [x, y, w, h] = puerta.director().lugar(e).expect("existe");
        print!("  {n} x={x} y={y} {w}×{h}");
    }
    println!();
}

fn main() {
    let suelta = std::env::var_os("RUSTGRAPH_SUELTA").is_some();
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let titulo: &[u8] = if suelta { b"RustGraph: tres botones (suelta)" } else { b"RustGraph: tres botones" };
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo, fijo: false }, 412, 64).expect("abre");
    let mut app = Tres;
    let rel = relaciones(suelta, ventana.tamano());
    let mut tensores: Vec<TensorWidget> = (0..4).map(|_| TensorWidget::nuevo()).collect();
    let mut puerta = Puerta::nueva(&rel, &app, ventana.tamano(), &mut tensores).expect("carga");
    // El panel llena la ventana: sin su sombra ni su borde.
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

    #[test]
    fn queda_igual_que_la_fila_del_escritorio() {
        let rel = relaciones(false, (412, 64));
        let mut ts: Vec<TensorWidget> = (0..4).map(|_| TensorWidget::nuevo()).collect();
        let mut p = Puerta::nueva(&rel, &Tres, (412, 64), &mut ts).expect("carga");
        let l: Vec<[i64; 4]> = (1..4).map(|e| p.director().lugar(e).unwrap()).collect();
        assert_eq!(l, [[12, 12, 122, 40], [146, 12, 121, 40], [279, 12, 121, 40]]);
    }

    #[test]
    fn suelta_dos_queda_al_centro_con_su_minimo() {
        let rel = relaciones(true, (500, 100));
        let mut ts: Vec<TensorWidget> = (0..4).map(|_| TensorWidget::nuevo()).collect();
        let mut p = Puerta::nueva(&rel, &Tres, (500, 100), &mut ts).expect("carga");
        let (uno, dos, tres) = (p.director().lugar(1).unwrap(), p.director().lugar(2).unwrap(), p.director().lugar(3).unwrap());
        // Cada uno su mínimo (su texto) más la misma parte de lo que sobra (el píxel suelto, al
        // primero).
        let (m1, m3) = (p.director().minimo(1).unwrap().0, p.director().minimo(3).unwrap().0);
        let extra = (uno[2] - m1) - (tres[2] - m3);
        assert!(extra == 0 || extra == 1, "los que se estiran reciben la misma parte de lo que sobra: {extra}");
        assert_eq!(dos[1], 12 + (76 - dos[3]) / 2, "Dos, al centro a lo alto");
        assert_eq!(tres[0] + tres[2], 500 - 12, "Tres, hasta el margen derecho");
    }
}
