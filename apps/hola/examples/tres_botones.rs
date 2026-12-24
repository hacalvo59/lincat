//! La prueba de los tres botones: lo mismo que la fila de GTK de `TMP/gtk/tres_botones.ui`,
//! armado con lo nuestro. Cada botón guarda en la casilla libre de su capa 0 (la 31) las
//! propiedades con que se acomoda, con el mismo significado que en GTK: si se estira a lo ancho
//! y a lo alto, cómo se alinea en su espacio y su mínimo. La fila (pareja, con su separación y
//! su margen) lee esas casillas y reparte el espacio cada vez que el escritorio lo cambia.
//!
//! ```text
//! cargo run --release -p hola --example tres_botones
//! ```
//!
//! Abre a 412 × 58, el tamaño de adentro de la ventana de GTK: ahí los botones tienen que
//! quedar donde los puso GTK (leído por el canal de accesibilidad: 12/122, 146/121, 279/121).
//! Con `RUSTGRAPH_SUELTA=1` la fila no es pareja: cada uno toma su mínimo y lo que sobra se
//! reparte entre los que se estiran (Dos no se estira y queda centrado en su lugar).
//!
//! ```text
//!  casilla 31 de la capa 0 (128 bits)
//!  bit 0      estirar a lo ancho     (hexpand)
//!  bit 1      estirar a lo alto      (vexpand)
//!  bits 2-4   alinear a lo ancho     (halign: 0 llenar, 1 inicio, 2 fin, 3 centro)
//!  bits 5-7   alinear a lo alto      (valign)
//!  bits 8-23  ancho mínimo           (width-request)
//!  bits 24-39 alto mínimo            (height-request)
//! ```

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

/// Cómo se alinea un widget en el espacio que le tocó (los mismos números que GTK).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Alinear {
    Llenar = 0,
    Inicio = 1,
    Fin = 2,
    Centro = 3,
}

impl Alinear {
    fn de(v: u128) -> Alinear {
        match v & 7 {
            1 => Alinear::Inicio,
            2 => Alinear::Fin,
            3 => Alinear::Centro,
            _ => Alinear::Llenar,
        }
    }
}

/// Las propiedades de acomodo de un widget: lo que va en su casilla 31.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Acomodo {
    estirar_ancho: bool,
    estirar_alto: bool,
    alinear_ancho: Alinear,
    alinear_alto: Alinear,
    minimo: (u16, u16),
}

impl Acomodo {
    fn bits(&self) -> u128 {
        self.estirar_ancho as u128
            | (self.estirar_alto as u128) << 1
            | (self.alinear_ancho as u128) << 2
            | (self.alinear_alto as u128) << 5
            | (self.minimo.0 as u128) << 8
            | (self.minimo.1 as u128) << 24
    }

    fn de(b: u128) -> Acomodo {
        Acomodo {
            estirar_ancho: b & 1 != 0,
            estirar_alto: b & 2 != 0,
            alinear_ancho: Alinear::de(b >> 2),
            alinear_alto: Alinear::de(b >> 5),
            minimo: ((b >> 8) as u16, (b >> 24) as u16),
        }
    }
}

/// La fila: lo que decide el contenedor (en GTK, las propiedades de la caja).
#[derive(Copy, Clone)]
struct Fila {
    pareja: bool,
    separacion: u32,
    margen: u32,
}

/// Lo mínimo que necesita la fila para que entren todos.
fn minimo_fila(f: &Fila, hijos: &[Acomodo]) -> (u32, u32) {
    let n = hijos.len() as u32;
    let anchos = hijos.iter().map(|h| h.minimo.0 as u32);
    let ancho = if f.pareja { anchos.max().unwrap_or(0) * n } else { anchos.sum() };
    let alto = hijos.iter().map(|h| h.minimo.1 as u32).max().unwrap_or(0);
    (ancho + f.separacion * n.saturating_sub(1) + 2 * f.margen, alto + 2 * f.margen)
}

/// Dónde queda un widget en el espacio `(desde, largo)` que le tocó, según cómo se alinea y lo
/// que mide (su mínimo).
fn alinear(desde: u32, largo: u32, mide: u32, a: Alinear) -> (u32, u32) {
    let mide = mide.min(largo);
    match a {
        Alinear::Llenar => (desde, largo),
        Alinear::Inicio => (desde, mide),
        Alinear::Fin => (desde + largo - mide, mide),
        Alinear::Centro => (desde + (largo - mide) / 2, mide),
    }
}

/// Reparte una fila de `ancho` × `alto` entre los `hijos`, como la fila de GTK: si es pareja,
/// cada uno recibe la misma parte; si no, cada uno su mínimo y lo que sobra entre los que se
/// estiran. Lo que no se divide justo (un píxel o dos) va a los primeros. Después cada uno se
/// alinea en su parte. Si no entran, lo dice.
fn repartir(f: &Fila, hijos: &[Acomodo], (ancho, alto): (u32, u32), lugares: &mut [[u32; 4]]) -> Result<(), (u32, u32)> {
    let minimo = minimo_fila(f, hijos);
    if ancho < minimo.0 || alto < minimo.1 {
        return Err(minimo);
    }
    let n = hijos.len() as u32;
    let espacio = ancho - 2 * f.margen - f.separacion * n.saturating_sub(1);
    let alto_util = alto - 2 * f.margen;
    let mut partes = [0u32; 8];
    if f.pareja {
        for (k, p) in partes[..hijos.len()].iter_mut().enumerate() {
            *p = espacio / n + ((k as u32) < espacio % n) as u32;
        }
    } else {
        let sobra = espacio - hijos.iter().map(|h| h.minimo.0 as u32).sum::<u32>();
        let estiran = hijos.iter().filter(|h| h.estirar_ancho).count() as u32;
        let mut k_estira = 0;
        for (k, h) in hijos.iter().enumerate() {
            partes[k] = h.minimo.0 as u32;
            if h.estirar_ancho {
                partes[k] += sobra / estiran + (k_estira < sobra % estiran) as u32;
                k_estira += 1;
            }
        }
    }
    let mut x = f.margen;
    for (k, h) in hijos.iter().enumerate() {
        let (lx, lw) = alinear(x, partes[k], h.minimo.0 as u32, h.alinear_ancho);
        // A lo alto la fila es una sola: cada uno tiene todo el alto y se alinea en él (si no se
        // estira, se queda en su mínimo aunque diga llenar).
        let alinear_alto = if h.estirar_alto { h.alinear_alto } else if h.alinear_alto == Alinear::Llenar { Alinear::Inicio } else { h.alinear_alto };
        let (ly, lh) = alinear(f.margen, alto_util, h.minimo.1 as u32, alinear_alto);
        lugares[k] = [lx, ly, lw, lh];
        x += partes[k] + f.separacion;
    }
    Ok(())
}

/// Lo de `TMP/gtk/tres_botones.ui`: fila pareja, separación 12, margen 12, y los tres
/// botones se estiran y llenan. Suelta: la fila no es pareja y Dos no se estira y va al centro.
fn diseno(suelta: bool) -> (Fila, [Acomodo; 3]) {
    let boton = Acomodo { estirar_ancho: true, estirar_alto: true, alinear_ancho: Alinear::Llenar, alinear_alto: Alinear::Llenar, minimo: (60, 34) };
    let mut hijos = [boton; 3];
    if suelta {
        hijos[1] = Acomodo { estirar_ancho: false, estirar_alto: false, alinear_ancho: Alinear::Centro, alinear_alto: Alinear::Centro, minimo: (80, 34) };
    }
    (Fila { pareja: !suelta, separacion: 12, margen: 12 }, hijos)
}

const NOMBRES: [&str; 3] = ["Uno", "Dos", "Tres"];

struct Tres;

impl App for Tres {
    fn funciones(&self) -> &'static [&'static str] {
        &["tocar"]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }
}

fn main() {
    let suelta = std::env::var_os("RUSTGRAPH_SUELTA").is_some();
    let (fila, hijos) = diseno(suelta);
    let display = std::env::var("DISPLAY").expect("hace falta un escritorio con X11 (DISPLAY)");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let (largo, numero) = x11::ruta_del_display(display.as_bytes(), &mut ruta).expect("DISPLAY local");
    let llave = std::env::var("XAUTHORITY")
        .ok()
        .and_then(|a| std::fs::read(a).ok())
        .and_then(|archivo| x11::llave::buscar(&archivo, numero));
    let titulo: &[u8] = if suelta { b"RustGraph: tres botones (suelta)" } else { b"RustGraph: tres botones" };
    let mut ventana = x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo, fijo: false }, 412, 58).expect("abre");
    let minimo = minimo_fila(&fila, &hijos);
    ventana.poner_minimo(minimo.0, minimo.1).expect("el mínimo");
    println!("la fila necesita al menos {} × {}", minimo.0, minimo.1);
    let mut app = Tres;
    let inicio = std::time::Instant::now();
    // Las relaciones: los tres botones, con un lugar que se corrige apenas se reparte.
    let mut rel: Relaciones<3, 0> = Relaciones::nueva();
    for n in NOMBRES {
        declarar(rel.agregar(widget::BOTON, n, Lugar::En([q(0), q(0), q(60), q(34)]), "tocar"));
    }
    loop {
        let tamano = ventana.tamano();
        let mut tensores: Vec<TensorWidget> = (0..3).map(|_| TensorWidget::nuevo()).collect();
        let mut puerta = Puerta::nueva(&rel, &app, tamano, &mut tensores).expect("carga");
        // Cada botón guarda cómo se acomoda en su casilla 31.
        for (e, h) in hijos.iter().enumerate() {
            assert!(puerta.director().poner_libre(e as u8, h.bits()), "el botón {e} existe");
        }
        // La fila lee las casillas, no el diseño: lo que manda es el tensor.
        let mut leidos = [hijos[0]; 3];
        for (e, l) in leidos.iter_mut().enumerate() {
            *l = Acomodo::de(puerta.director().libre(e as u8).expect("existe"));
        }
        let mut lugares = [[0u32; 4]; 3];
        match repartir(&fila, &leidos, tamano, &mut lugares) {
            Ok(()) => {
                print!("{} × {}:", tamano.0, tamano.1);
                for (e, [x, y, w, h]) in lugares.iter().enumerate() {
                    print!("  {} x={x} y={y} {w}×{h}", NOMBRES[e]);
                    let r = [q(*x as i64), q(*y as i64), q(*w as i64), q(*h as i64)];
                    puerta.director().poner_lugar(e as u8, r).expect("entra");
                }
                println!();
            }
            Err((w, h)) => println!("{} × {}: no entran (la fila necesita {w} × {h})", tamano.0, tamano.1),
        }
        let mut de_nuevo = true;
        loop {
            ventana.atender().expect("el escritorio sigue");
            while let Some(e) = ventana.leer_evento() {
                puerta.evento(&e, &mut app);
            }
            if ventana.pidio_cerrar() {
                return;
            }
            if ventana.tomar_cambio().is_some() {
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
    fn queda_igual_que_la_fila_de_gtk() {
        // Lo que dio GTK a 412 de ancho (leído por el canal de accesibilidad, sin su barra).
        let (fila, hijos) = diseno(false);
        let mut l = [[0; 4]; 3];
        repartir(&fila, &hijos, (412, 58), &mut l).expect("entra");
        assert_eq!(l, [[12, 12, 122, 34], [146, 12, 121, 34], [279, 12, 121, 34]]);
    }

    #[test]
    fn la_casilla_guarda_todo_y_lo_devuelve() {
        let (_, hijos) = diseno(true);
        for h in hijos {
            assert_eq!(Acomodo::de(h.bits()), h);
            assert!(h.bits() < 1 << 40, "entra en 40 bits");
        }
    }

    #[test]
    fn suelta_reparte_entre_los_que_se_estiran() {
        let (fila, hijos) = diseno(true);
        let mut l = [[0; 4]; 3];
        // 500: espacio 500 − 24 − 24 = 452; mínimos 60 + 80 + 60 = 200; sobran 252, 126 a cada
        // uno de los que se estiran. Dos queda de 80 en su lugar, centrado a lo alto.
        repartir(&fila, &hijos, (500, 100), &mut l).expect("entra");
        assert_eq!(l[0], [12, 12, 186, 76]);
        assert_eq!(l[1], [210, 33, 80, 34]);
        assert_eq!(l[2], [302, 12, 186, 76]);
    }

    #[test]
    fn si_no_entran_lo_dice() {
        let (fila, hijos) = diseno(false);
        let mut l = [[0; 4]; 3];
        assert_eq!(minimo_fila(&fila, &hijos), (228, 58));
        assert_eq!(repartir(&fila, &hijos, (227, 58), &mut l), Err((228, 58)));
    }
}
