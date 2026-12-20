//! La barra de menús del CAM: la pieza común de RustGraph (`rustgraph_interfaz::barra_menus`),
//! armada en tiempo de compilación con la lista de menús del CAM ([`crate::MENUS`]). «Enviar
//! por la red» depende de que haya una máquina configurada: lo dice la tabla [`SI`].

use crate::{id, MENUS};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_interfaz::barra_menus::{cada_texto_una_orden, cuantas_ordenes, filas_de, funciones_de, ordenes_de, relaciones_de, BarraDeMenus};
use rustgraph_logica::Relaciones;
use rustgraph_render::Surface;
use componentes::teclado::Teclado;

const _: () = assert!(cada_texto_una_orden(MENUS), "cada texto del CAM lleva a una sola orden");
const FILAS: usize = filas_de(MENUS);
const ORDENES: usize = cuantas_ordenes(MENUS);
/// Las condiciones del CAM (bit n = la condición n).
const CONDICIONES: [&str; 1] = ["hay_red"];
/// Las órdenes que dependen de una condición.
const SI: [(u16, &str); 1] = [(id::ENVIAR_RED, "hay_red")];

/// La barra del CAM.
pub static BARRA: Relaciones<FILAS, ORDENES> = relaciones_de(MENUS, &SI);
const FUNCIONES: [&str; ORDENES] = funciones_de(MENUS);
const ORDEN: [u16; ORDENES] = ordenes_de(MENUS);

/// La barra de menús del CAM.
pub struct BarraCam(BarraDeMenus<FILAS, ORDENES>);

impl BarraCam {
    /// Carga la tabla con la barra en `lugar`, en una pantalla de `alto`. Si no carga es una falla
    /// del programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(lugar: Rect, alto: u32) -> BarraCam {
        match BarraDeMenus::nueva(&BARRA, &FUNCIONES, &ORDEN, &CONDICIONES, &SI, lugar, alto) {
            Ok(b) => BarraCam(b),
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la barra del CAM no se pudo cargar: {t}")
            }
        }
    }

    /// ¿Hay una máquina configurada para mandarle el programa por la red?
    pub fn poner_red(&mut self, hay_red: bool) {
        self.0.poner_condiciones(hay_red as u128);
    }

    /// ¿Se puede elegir la orden `orden`?
    pub fn habilitado(&self, orden: u16) -> bool {
        self.0.habilitado(orden)
    }

    /// ¿Hay un menú abierto?
    pub fn abierto(&self) -> bool {
        self.0.abierto()
    }

    /// Le pasa el suceso (cerrada, las teclas son del CAM). Dice si hay que dibujarla y la orden,
    /// si se eligió una.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> (bool, Option<u16>) {
        self.0.procesar_con_cambio(ev, puntero, teclado)
    }

    /// Dibuja la barra y sus títulos (sin las listas).
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        self.0.dibujar(s, p);
    }

    /// Dibuja la lista abierta, encima de lo demás.
    pub fn dibujar_lista(&self, s: &Surface, p: &Paleta) {
        self.0.dibujar_lista(s, p);
    }

    /// Para las pruebas: el centro del título `i` (0: «Archivo»).
    #[cfg(test)]
    pub(crate) fn centro_titulo(&self, i: u8) -> Point2D {
        self.0.centro_titulo(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use componentes::teclado::{codigo, Distribucion};
    use rustgraph_interfaz::menu::{BarraMenu, ALTO_BARRA};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 800);
    const LUGAR: Rect = Rect::new(0, 0, 1280, ALTO_BARRA);

    /// Carga en una pantalla de portátil común (1366 × 768): todas las listas entran hasta el pie.
    #[test]
    fn entra_en_una_pantalla_de_768() {
        let b = BarraCam::nueva(Rect::new(0, 0, 1366, componentes::menu::ALTO_BARRA), 768);
        assert!(!b.abierto());
    }

    #[test]
    fn se_ve_y_contesta_como_la_de_antes() {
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
            for red in [false, true] {
                let mut vieja = BarraMenu::nueva(MENUS);
                assert!(vieja.fijar_habilitado(id::ENVIAR_RED, red));
                let mut nueva = BarraCam::nueva(LUGAR, PANT.h);
                nueva.poner_red(red);
                let archivo = nueva.centro_titulo(0);
                let ver = nueva.centro_titulo(2);
                let pasos: [(&str, Evento, Point2D); 8] = [
                    ("sobre «Archivo»", Evento::MouseMove(archivo), archivo),
                    ("«Archivo» abierto", Evento::MouseClick(archivo), archivo),
                    ("sobre una orden", Evento::MouseMove(Point2D::new(archivo.x, ALTO_BARRA as i32 + 80)), Point2D::new(archivo.x, ALTO_BARRA as i32 + 80)),
                    ("pasando a «Ver»", Evento::MouseMove(ver), ver),
                    ("abajo", Evento::TeclaPresionada(codigo::ABAJO), ver),
                    ("a la izquierda", Evento::TeclaPresionada(codigo::IZQUIERDA), ver),
                    ("a la izquierda otra vez: «Archivo»", Evento::TeclaPresionada(codigo::IZQUIERDA), ver),
                    ("Escape", Evento::TeclaPresionada(codigo::ESC), ver),
                ];
                for (caso, ev, puntero) in pasos {
                    let (ca, a) = vieja.procesar(&ev, LUGAR);
                    let (cb, b) = nueva.procesar(&ev, puntero, &t);
                    assert_eq!(a, b, "{caso}: contestan lo mismo");
                    assert!(cb || !ca, "{caso}: si la de antes pedía dibujar, esta también");
                    assert_eq!(vieja.esta_abierto(), nueva.abierto(), "{caso}: abierta igual");
                    let a = pintar(&p, &mut |s| {
                        vieja.dibujar(s, &p, LUGAR);
                        vieja.dibujar_desplegable(s, &p);
                    });
                    let b = pintar(&p, &mut |s| {
                        nueva.dibujar(s, &p);
                        nueva.dibujar_lista(s, &p);
                    });
                    assert!(a == b, "{caso} (red {red}): la barra del catálogo se ve como la de antes");
                }
                assert_eq!(nueva.habilitado(id::ENVIAR_RED), red);
            }
        }
    }
}
