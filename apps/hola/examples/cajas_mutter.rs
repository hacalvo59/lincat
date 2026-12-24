//! La prueba de las cajas del escritorio: ¿qué propiedades da el escritorio a un botón según la
//! caja donde va?
//!
//! ```text
//!  ┌ madre (ventana principal, tamaño libre) ────────┐     ┌ botón suelto (ventana ┐
//!  │ [hija fija]          (arriba a la izquierda)     │     │ de primer nivel)      │
//!  │                                                  │     │   llena su caja       │
//!  │                      [hija esquina] (pegada a la │     └───────────────────────┘
//!  │                       esquina por el X11)        │
//!  └──────────────────────────────────────────────────┘
//! ```
//!
//! - Las hijas son ventanas dentro de la madre, sin marco: se mueven con ella, en su lugar fijo.
//!   El escritorio no las estira; al estirar la madre, la «esquina» la acompaña sola (su
//!   gravedad, del X11).
//! - El botón suelto es su propia ventana: el escritorio la deja estirar, maximizar y mover, y el
//!   botón llena toda su caja; su lugar lo decide el escritorio.
//!
//! Cada pieza corre en su hilo, con su propia conexión, como un programa aparte.
//!
//! ```text
//! cargo run --release -p hola --example cajas_mutter
//! ```

use std::sync::mpsc;

use rustgraph_arranque::declarar;
use rustgraph_arranque::q;
use rustgraph_arranque::variante;
use rustgraph_arranque::widget;
use rustgraph_arranque::App;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Puerta;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::TensorWidget;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;

/// La madre y su diseño.
const MADRE: (u32, u32) = (480, 300);
/// Las hijas: su tamaño y su lugar dentro de la madre.
const HIJA: (u32, u32) = (150, 40);
const HIJA_FIJA: (i16, i16) = (30, 30);
const HIJA_ESQUINA: (i16, i16) = (300, 240);
/// Lo que se deja entre las hijas cuando la madre se achica.
const ENTRE: u32 = 10;

/// Lo más chica que puede quedar la madre sin que sus hijas se encimen: la fija mantiene su
/// lugar desde arriba a la izquierda y la esquina su distancia a la esquina de abajo a la
/// derecha; entre las dos, `ENTRE`. Con `RUSTGRAPH_SIN_MINIMO=1` no se pone (para comparar).
fn minimo_madre() -> (u32, u32) {
    let derecha = MADRE.0 - (HIJA_ESQUINA.0 as u32 + HIJA.0);
    let abajo = MADRE.1 - (HIJA_ESQUINA.1 as u32 + HIJA.1);
    let ancho = HIJA_FIJA.0 as u32 + HIJA.0 + ENTRE + HIJA.0 + derecha;
    let alto = HIJA_FIJA.1 as u32 + HIJA.1 + ENTRE + HIJA.1 + abajo;
    (ancho, alto)
}

/// El botón suelto: su tamaño al abrir y el lugar que pide.
const SUELTO: (u32, u32) = (220, 70);
const SUELTO_LUGAR: (i16, i16) = (700, 200);

struct Pieza {
    nombre: &'static str,
    toques: u32,
}

impl App for Pieza {
    fn funciones(&self) -> &'static [&'static str] {
        &["tocar"]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        self.toques += 1;
        println!("{}: tocado ({} veces)", self.nombre, self.toques);
        Seguir::Si
    }
}

/// Qué va adentro de cada caja: un botón que la llena (con un margen) o un letrero.
#[derive(Copy, Clone)]
enum Adentro {
    Boton(&'static str),
    Letrero(&'static str),
}

/// El widget de la pieza para una caja de `ancho` × `alto`.
fn relaciones(adentro: Adentro, (ancho, alto): (u32, u32)) -> Relaciones<1, 0> {
    let mut r = Relaciones::nueva();
    match adentro {
        Adentro::Boton(texto) => {
            let m = 4;
            let lugar = Lugar::En([q(m), q(m), q(ancho as i64 - 2 * m), q(alto as i64 - 2 * m)]);
            declarar(r.agregar(widget::BOTON, texto, lugar, "tocar"));
            declarar(r.variante(variante::SUGERIDO));
        }
        Adentro::Letrero(texto) => {
            let lugar = Lugar::En([q(30), q(130), q(420), q(30)]);
            declarar(r.agregar(widget::ETIQUETA, texto, lugar, ""));
        }
    }
    r
}

/// La ruta del X11 y la llave del usuario.
fn conexion() -> ([u8; x11::MAX_RUTA], usize, Option<[u8; x11::llave::LARGO]>) {
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    (ruta, largo, llave)
}

/// Abre la pieza, avisa su número por `id` (si se pide) y la atiende hasta que se cierra.
fn correr(nombre: &'static str, clase: x11::Clase<'static>, tamano: (u32, u32), adentro: Adentro, id: Option<mpsc::Sender<u32>>, minimo: Option<(u32, u32)>) {
    let (ruta, largo, llave) = conexion();
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), clase, tamano.0, tamano.1).expect("abre");
    if let Some((w, h)) = minimo {
        ventana.poner_minimo(w, h).expect("pone el mínimo");
        println!("{nombre}: no se achica de {w} × {h}");
    }
    if let Some(id) = id {
        id.send(ventana.id()).expect("avisa");
    }
    let mut app = Pieza { nombre, toques: 0 };
    let inicio = std::time::Instant::now();
    loop {
        let tamano = ventana.tamano();
        let rel = relaciones(adentro, tamano);
        let mut tensores = vec![TensorWidget::nuevo()];
        let mut puerta = Puerta::nueva(&rel, &app, tamano, &mut tensores).expect("carga");
        let mut de_nuevo = true;
        loop {
            ventana.atender().expect("el escritorio sigue");
            while let Some(e) = ventana.leer_evento() {
                puerta.evento(&e, &mut app);
            }
            if ventana.pidio_cerrar() {
                println!("{nombre}: cerrada, termina la prueba");
                std::process::exit(0);
            }
            if let Some((w, h)) = ventana.tomar_cambio() {
                println!("{nombre}: el escritorio le dio {w} × {h}");
                break;
            }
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
}

fn main() {
    // La madre primero: las hijas necesitan su número.
    let (avisa, recibe) = mpsc::channel();
    let madre = x11::Clase::Principal { titulo: b"RustGraph: madre", fijo: false };
    let letrero = Adentro::Letrero("Madre: estirala y movela");
    let minimo = (std::env::var("RUSTGRAPH_SIN_MINIMO").as_deref() != Ok("1")).then(minimo_madre);
    std::thread::spawn(move || correr("madre", madre, MADRE, letrero, Some(avisa), minimo));
    let padre = recibe.recv().expect("la madre abrió");

    let fija = x11::Clase::Hija { padre, x: HIJA_FIJA.0, y: HIJA_FIJA.1, gravedad: x11::Gravedad::ArribaIzquierda };
    std::thread::spawn(move || correr("hija fija", fija, HIJA, Adentro::Boton("Hija fija"), None, None));
    let esquina = x11::Clase::Hija { padre, x: HIJA_ESQUINA.0, y: HIJA_ESQUINA.1, gravedad: x11::Gravedad::AbajoDerecha };
    std::thread::spawn(move || correr("hija esquina", esquina, HIJA, Adentro::Boton("Hija esquina"), None, None));

    let suelto = x11::Clase::Suelta { titulo: b"RustGraph: boton suelto", x: SUELTO_LUGAR.0, y: SUELTO_LUGAR.1 };
    correr("botón suelto", suelto, SUELTO, Adentro::Boton("Boton suelto"), None, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_minimo_deja_a_las_hijas_sin_tocarse() {
        let (w, h) = minimo_madre();
        assert_eq!((w, h), (370, 140));
        // En el mínimo, la esquina queda a ENTRE de la fija, a lo ancho y a lo alto.
        let derecha = MADRE.0 - (HIJA_ESQUINA.0 as u32 + HIJA.0);
        let x_esquina = w - derecha - HIJA.0;
        assert_eq!(x_esquina, HIJA_FIJA.0 as u32 + HIJA.0 + ENTRE);
    }
}
