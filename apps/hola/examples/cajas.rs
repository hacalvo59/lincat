//! La prueba de las cajas: cada widget va en su propia caja y la caja sabe qué hacer cuando la
//! caja madre (la ventana, que la da el escritorio) cambia de tamaño. El widget solo se dibuja
//! dentro de su caja.
//!
//! ```text
//!  caja de la ventana (la da el escritorio)
//!   ├─ «Crece»           un panel: crece en las dos direcciones
//!   ├─ «Proporcional»    se mueve en proporción, con su tamaño
//!   ├─ «Esquina»         pegado abajo a la derecha
//!   └─ «Barra estirada»  pegada abajo, a todo el ancho
//! ```
//!
//! ```text
//! cargo run --release -p hola --example cajas
//! ```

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

/// El tamaño en que se diseñó la ventana: los lugares de abajo están dados para este tamaño.
const DISENO: (i64, i64) = (480, 300);

/// Qué hace una caja cuando la caja madre cambia de tamaño.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Regla {
    /// Se mueve en proporción y mantiene su tamaño (la de siempre, si no se dice nada).
    Proporcional,
    /// Mantiene su distancia a la esquina de abajo a la derecha.
    EsquinaAbajoDerecha,
    /// Pegada abajo, mantiene sus márgenes a los costados: se estira a lo ancho.
    BarraAbajo,
    /// Mantiene sus márgenes a los cuatro lados: crece en las dos direcciones.
    Crece,
}

/// La caja de un widget dentro de una caja madre de `madre` (ancho, alto), con su lugar `[x, y,
/// ancho, alto]` dado en el diseño.
fn caja(regla: Regla, [x, y, w, h]: [i64; 4], (mw, mh): (i64, i64)) -> [i64; 4] {
    let (dw, dh) = DISENO;
    match regla {
        Regla::Proporcional => {
            // El centro se mueve en proporción; el tamaño queda.
            let cx = (x + w / 2) * mw / dw;
            let cy = (y + h / 2) * mh / dh;
            [cx - w / 2, cy - h / 2, w, h]
        }
        Regla::EsquinaAbajoDerecha => [mw - (dw - x), mh - (dh - y), w, h],
        Regla::BarraAbajo => [x, mh - (dh - y), (mw - (dw - w)).max(1), h],
        Regla::Crece => [x, y, (mw - (dw - w)).max(1), (mh - (dh - h)).max(1)],
    }
}

/// Los widgets de la prueba: cada uno con su regla y su lugar en el diseño.
const WIDGETS: [(u8, &str, Regla, [i64; 4]); 4] = [
    (widget::PANEL, "Crece", Regla::Crece, [150, 90, 180, 110]),
    (widget::BOTON, "Proporcional", Regla::Proporcional, [30, 30, 140, 36]),
    (widget::BOTON, "Esquina", Regla::EsquinaAbajoDerecha, [330, 210, 120, 36]),
    (widget::BOTON, "Barra estirada", Regla::BarraAbajo, [20, 258, 440, 30]),
];

struct Prueba;

impl App for Prueba {
    fn funciones(&self) -> &'static [&'static str] {
        &["tocar"]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }
}

/// Las relaciones para una caja madre de `ancho` × `alto`: cada widget en su caja.
fn relaciones((ancho, alto): (u32, u32)) -> Relaciones<4, 0> {
    let mut r = Relaciones::nueva();
    for (tipo, texto, regla, lugar) in WIDGETS {
        let [x, y, w, h] = caja(regla, lugar, (ancho as i64, alto as i64));
        let destino = if tipo == widget::BOTON { "tocar" } else { "" };
        declarar(r.agregar(tipo, texto, Lugar::En([q(x), q(y), q(w), q(h)]), destino));
        if tipo == widget::BOTON {
            declarar(r.variante(variante::SUGERIDO));
        }
    }
    r
}

fn main() {
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let (w, h) = (DISENO.0 as u32, DISENO.1 as u32);
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo: b"RustGraph: las cajas", fijo: false }, w, h).expect("abre");
    let mut app = Prueba;
    let inicio = std::time::Instant::now();
    loop {
        let tamano = ventana.tamano();
        let rel = relaciones(tamano);
        let mut tensores: Vec<TensorWidget> = (0..WIDGETS.len()).map(|_| TensorWidget::nuevo()).collect();
        let mut puerta = Puerta::nueva(&rel, &app, tamano, &mut tensores).expect("carga");
        let mut de_nuevo = true;
        loop {
            ventana.atender().expect("el escritorio sigue");
            while let Some(e) = ventana.leer_evento() {
                puerta.evento(&e, &mut app);
            }
            if ventana.pidio_cerrar() {
                return;
            }
            if let Some((w, h)) = ventana.tomar_cambio() {
                println!("la caja madre mide {w} × {h}");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_el_tamano_del_diseno_nada_cambia() {
        for (_, _, regla, lugar) in WIDGETS {
            assert_eq!(caja(regla, lugar, DISENO), lugar, "{regla:?}");
        }
    }

    #[test]
    fn cada_regla_al_doble() {
        let doble = (960, 600);
        assert_eq!(caja(Regla::Proporcional, [30, 30, 140, 36], doble), [130, 78, 140, 36]);
        assert_eq!(caja(Regla::EsquinaAbajoDerecha, [330, 210, 120, 36], doble), [810, 510, 120, 36]);
        assert_eq!(caja(Regla::BarraAbajo, [20, 258, 440, 30], doble), [20, 558, 920, 30]);
        assert_eq!(caja(Regla::Crece, [150, 90, 180, 110], doble), [150, 90, 660, 410]);
    }
}
