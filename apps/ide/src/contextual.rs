//! El menú del botón derecho del explorador: un widget del catálogo (`contextual`), declarado en
//! [`MENU`]. Cada orden lleva a su función, y las que dependen de algo lo dicen en la tabla:
//! «Pegar» pide que haya algo copiado y las que tocan un archivo, que no sea la raíz.
//!
//! Se abre en el punto del clic derecho y no se sale de la pantalla. Con el menú abierto, un
//! clic (también el derecho) afuera lo cierra, y adentro elige la orden de debajo; las flechas
//! marcan y Enter elige; Escape lo cierra.

use crate::id;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::widget;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

const ORDENES: usize = 6;
/// Donde se declara: la pantalla de siempre; al abrirlo pasa a la de verdad.
const PANTALLA: [Q64; 4] = [Q64(0), Q64(0), Q64(1280 << 64), Q64(800 << 64)];

/// El menú del explorador.
pub static MENU: Relaciones<1, ORDENES> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::CONTEXTUAL, "", Lugar::En(PANTALLA), ""));
    declarar(r.opcion(Opcion::nueva("Nuevo archivo", "nuevo_archivo")));
    declarar(r.opcion(Opcion::nueva("Nueva carpeta", "nueva_carpeta")));
    declarar(r.opcion(Opcion::nueva("Renombrar", "renombrar").atajo("F2").si("no_es_la_raiz").raya()));
    declarar(r.opcion(Opcion::nueva("Eliminar", "eliminar").atajo("Supr").si("no_es_la_raiz")));
    declarar(r.opcion(Opcion::nueva("Copiar", "copiar").atajo("Ctrl+C").si("no_es_la_raiz").raya()));
    declarar(r.opcion(Opcion::nueva("Pegar", "pegar").atajo("Ctrl+V").si("hay_copia")));
    r
};

const FUNCIONES: [&str; ORDENES] = ["nuevo_archivo", "nueva_carpeta", "renombrar", "eliminar", "copiar", "pegar"];
/// La orden del IDE de cada función.
const ORDEN: [u16; ORDENES] = [id::NUEVO_ARCHIVO, id::NUEVA_CARPETA, id::RENOMBRAR, id::ELIMINAR, id::COPIAR, id::PEGAR];
const CONDICIONES: [&str; 2] = ["hay_copia", "no_es_la_raiz"];

/// El menú del explorador y las condiciones con que se abrió.
pub struct MenuExplorador {
    d: Director<'static, [TensorWidget; 1], 1, ORDENES>,
    condiciones: u128,
}

impl MenuExplorador {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo() -> MenuExplorador {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &[], paneles: &[], pantalla: [PANTALLA[2], PANTALLA[3]] };
        let d = match Director::cargar(&MENU, &app, [TensorWidget::nuevo()]) {
            Ok(d) => d,
            // La tabla es fija y la prueban las pruebas: si falla acá es una falla del IDE.
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el menú del explorador no se pudo cargar: {t}")
            }
        };
        MenuExplorador { d, condiciones: 0 }
    }

    /// Lo abre en `punto`, sin salirse de `pantalla`. `hay_copia` prende «Pegar»; en la raíz se
    /// apagan las órdenes que tocan un archivo. `false` si la pantalla no lo alcanza.
    pub fn abrir(&mut self, punto: Point2D, pantalla: Rect, hay_copia: bool, raiz: bool) -> bool {
        let lugar = [Q64::de_entero(pantalla.x as i64), Q64::de_entero(pantalla.y as i64), Q64::de_entero(pantalla.w as i64), Q64::de_entero(pantalla.h as i64)];
        if self.d.poner_lugar(0, lugar).is_err() {
            return false;
        }
        self.condiciones = hay_copia as u128 | ((!raiz as u128) << 1);
        self.d.vuelta(&Entrada::en(punto.x as i64, punto.y as i64, Suceso::ClicDerecho), self.condiciones);
        self.abierto()
    }

    /// ¿Está abierto?
    pub fn abierto(&self) -> bool {
        self.d.tensor(0).is_some_and(|t| t.visible())
    }

    /// Le pasa el suceso (abierto, lo toma todo). Dice la orden del IDE si se eligió una.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<u16> {
        if !self.abierto() {
            return None;
        }
        // Abierto, el clic derecho es como el izquierdo: afuera cierra, adentro elige.
        let ev = match *ev {
            Evento::MouseAuxClick(p) => Evento::MouseClick(p),
            otro => otro,
        };
        let s = self.d.vuelta(&Entrada::de_evento(&ev, puntero).con_teclado(*teclado), self.condiciones);
        s.funciones().iter().filter_map(|&f| ORDEN.get(f as usize).copied()).last()
    }

    /// Lo dibuja si está abierto, encima de todo.
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        rustgraph_interfaz::capas::dibujar(s, p, &self.d, 0, &[]);
    }
}

impl Default for MenuExplorador {
    fn default() -> Self {
        Self::nuevo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_teclado::{codigo, Distribucion};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 760);

    /// Abierto en cualquier rincón, entra entero en la pantalla, junto al punto (si no entra
    /// del lado de abajo o de la derecha, va del otro); con el puntero encima de una orden, esa
    /// se resalta.
    #[test]
    fn entra_en_la_pantalla_junto_al_punto() {
        let pintar = |p: &Paleta, f: &mut dyn FnMut(&Surface)| {
            let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
            s.fill_rect(PANT, p.vista);
            f(&s);
            px
        };
        let t = Teclado::nuevo(Distribucion::Us);
        for p in [Paleta::oscura(), Paleta::clara()] {
            let fondo = pintar(&p, &mut |_| {});
            for (x, y) in [(100, 100), (1270, 750), (5, 740), (1200, 10)] {
                for (hay_copia, raiz) in [(false, false), (true, true)] {
                    let punto = Point2D::new(x, y);
                    let mut m = MenuExplorador::nuevo();
                    assert!(m.abrir(punto, PANT, hay_copia, raiz));
                    let a = pintar(&p, &mut |s| m.dibujar(s, &p));
                    // Lo pintado: una caja junto al punto.
                    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
                    for (k, (c, f)) in a.iter().zip(&fondo).enumerate() {
                        if c != f {
                            let (px, py) = ((k as u32 % PANT.w) as i32, (k as u32 / PANT.w) as i32);
                            (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
                        }
                    }
                    assert!(x0 <= x1 && y1 - y0 > 100, "en {x},{y}: se dibujó");
                    assert!((x0 - 20..=x1 + 20).contains(&x) && (y0 - 20..=y1 + 20).contains(&y), "en {x},{y}: junto al punto ({x0},{y0})-({x1},{y1})");
                    // Con el puntero encima de la primera orden, cambia.
                    let encima = Point2D::new(x0 + 40, y0 + 16);
                    m.procesar(&Evento::MouseMove(encima), encima, &t);
                    let b = pintar(&p, &mut |s| m.dibujar(s, &p));
                    assert!(a != b, "en {x},{y}: la orden bajo el puntero se resalta");
                }
            }
        }
    }

    #[test]
    fn elige_y_se_cierra() {
        let t = Teclado::nuevo(Distribucion::Us);
        let mut m = MenuExplorador::nuevo();
        assert!(!m.abierto());
        let punto = Point2D::new(100, 100);
        // Con el teclado: abajo marca la primera; Enter la elige y lo cierra.
        assert!(m.abrir(punto, PANT, false, false));
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ABAJO), punto, &t), None);
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), punto, &t), Some(id::NUEVO_ARCHIVO));
        assert!(!m.abierto());
        // Sin copia, «Pegar» está apagada: arriba marca la última prendida («Copiar»).
        assert!(m.abrir(punto, PANT, false, false));
        m.procesar(&Evento::TeclaPresionada(codigo::ARRIBA), punto, &t);
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), punto, &t), Some(id::COPIAR));
        // En la raíz solo quedan las dos de crear (y Pegar, con copia).
        assert!(m.abrir(punto, PANT, true, true));
        m.procesar(&Evento::TeclaPresionada(codigo::ARRIBA), punto, &t);
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), punto, &t), Some(id::PEGAR));
        assert!(m.abrir(punto, PANT, true, true));
        for _ in 0..2 {
            m.procesar(&Evento::TeclaPresionada(codigo::ABAJO), punto, &t);
        }
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), punto, &t), Some(id::NUEVA_CARPETA));
        // Un clic en una orden la elige; un clic derecho afuera lo cierra sin elegir; Escape, igual.
        assert!(m.abrir(punto, PANT, false, false));
        let sobre = Point2D::new(120, 112);
        assert_eq!(m.procesar(&Evento::MouseClick(sobre), sobre, &t), Some(id::NUEVO_ARCHIVO));
        assert!(m.abrir(punto, PANT, false, false));
        let afuera = Point2D::new(900, 600);
        assert_eq!(m.procesar(&Evento::MouseAuxClick(afuera), afuera, &t), None);
        assert!(!m.abierto(), "el clic derecho afuera lo cierra, no lo lleva");
        assert!(m.abrir(punto, PANT, false, false));
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ESC), punto, &t), None);
        assert!(!m.abierto());
        assert_eq!(m.procesar(&Evento::TeclaPresionada(codigo::ENTER), punto, &t), None, "cerrado no elige");
    }
}
