//! La barra de menús del IDE: la pieza común de RustGraph (`rustgraph_interfaz::barra_menus`),
//! armada en tiempo de compilación con la misma lista de menús que usa el lanzador de órdenes
//! ([`crate::MENUS`]). Las órdenes de git dependen del proyecto: lo dice la tabla [`SI`].

use crate::{id, MENUS};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_interfaz::barra_menus::{cuantas_ordenes, filas_de, funciones_de, ordenes_de, relaciones_de, cada_texto_una_orden, BarraDeMenus};
use rustgraph_logica::Relaciones;
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

const _: () = assert!(cada_texto_una_orden(MENUS), "cada texto del IDE lleva a una sola orden");
const FILAS: usize = filas_de(MENUS);
const ORDENES: usize = cuantas_ordenes(MENUS);
/// Las condiciones de la app (bit n = la condición n).
const CONDICIONES: [&str; 3] = ["puede_iniciar", "hay_proyecto", "hay_repo"];
/// Las órdenes que dependen de una condición.
const SI: [(u16, &str); 5] = [
    (id::GIT_INICIAR, "puede_iniciar"),
    (id::GIT_ACTUALIZAR, "hay_proyecto"),
    (id::GIT_CONFIRMAR, "hay_repo"),
    (id::GIT_SUBIR, "hay_repo"),
    (id::GIT_BAJAR, "hay_repo"),
];

/// La barra del IDE.
pub static BARRA: Relaciones<FILAS, ORDENES> = relaciones_de(MENUS, &SI);
const FUNCIONES: [&str; ORDENES] = funciones_de(MENUS);
const ORDEN: [u16; ORDENES] = ordenes_de(MENUS);

/// La barra de menús del IDE.
pub struct BarraIde(BarraDeMenus<FILAS, ORDENES>);

impl BarraIde {
    /// Carga la tabla con la barra en `lugar`, en una pantalla de `alto`. Si no carga es una falla
    /// del programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(lugar: Rect, alto: u32) -> BarraIde {
        match BarraDeMenus::nueva(&BARRA, &FUNCIONES, &ORDEN, &CONDICIONES, &SI, lugar, alto) {
            Ok(b) => BarraIde(b),
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la barra del IDE no se pudo cargar: {t}")
            }
        }
    }

    /// Lo que vale de cada condición: se puede iniciar un repositorio, hay un proyecto abierto,
    /// el proyecto es un repositorio (y no corre otra orden de git).
    pub fn poner_condiciones(&mut self, puede_iniciar: bool, hay_proyecto: bool, hay_repo: bool) {
        self.0.poner_condiciones(puede_iniciar as u128 | (hay_proyecto as u128) << 1 | (hay_repo as u128) << 2);
    }

    /// ¿Se puede elegir la orden `orden`? (Lo pregunta también el lanzador.)
    pub fn habilitado(&self, orden: u16) -> bool {
        self.0.habilitado(orden)
    }

    /// ¿Hay un menú abierto?
    pub fn abierto(&self) -> bool {
        self.0.abierto()
    }

    /// Le pasa el suceso (cerrada, las teclas son del IDE). Dice la orden si se eligió una.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<u16> {
        self.0.procesar(ev, puntero, teclado)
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
    use rustgraph_interfaz::menu::{BarraMenu, ALTO_BARRA};
    use rustgraph_teclado::{codigo, Distribucion};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 760);
    const LUGAR: Rect = Rect::new(36, 0, 1244, ALTO_BARRA);

    /// Lo mismo a las dos barras: un suceso en (x, y).
    fn a_las_dos(vieja: &mut BarraMenu, nueva: &mut BarraIde, ev: Evento) -> (Option<u16>, Option<u16>) {
        let p = match ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) => p,
            _ => Point2D::new(0, 0),
        };
        let t = Teclado::nuevo(Distribucion::Us);
        (vieja.procesar(&ev, LUGAR).1, nueva.procesar(&ev, p, &t))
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
        let y = 20;
        // Para apuntar: el centro de cada título, leído de su tensor.
        let x_de = |b: &BarraIde, i: u8| b.centro_titulo(i).x;
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (iniciar, hay, repo) in [(false, false, false), (true, true, false), (false, true, true)] {
                let mut vieja = BarraMenu::nueva(MENUS);
                for (o, si) in [(id::GIT_INICIAR, iniciar), (id::GIT_ACTUALIZAR, hay), (id::GIT_CONFIRMAR, repo), (id::GIT_SUBIR, repo), (id::GIT_BAJAR, repo)] {
                    assert!(vieja.fijar_habilitado(o, si));
                }
                let mut nueva = BarraIde::nueva(LUGAR, PANT.h);
                nueva.poner_condiciones(iniciar, hay, repo);
                let git = x_de(&nueva, 2);
                let archivo = x_de(&nueva, 0);
                let pasos: [(&str, Evento); 9] = [
                    ("sobre «Archivo»", Evento::MouseMove(Point2D::new(archivo, y))),
                    ("«Archivo» abierto", Evento::MouseClick(Point2D::new(archivo, y))),
                    ("sobre su segunda orden", Evento::MouseMove(Point2D::new(archivo, ALTO_BARRA as i32 + 50))),
                    ("pasando a «Git»", Evento::MouseMove(Point2D::new(git, y))),
                    ("sobre la primera de git", Evento::MouseMove(Point2D::new(git, ALTO_BARRA as i32 + 20))),
                    ("abajo", Evento::TeclaPresionada(codigo::ABAJO)),
                    ("a la derecha: «IA»", Evento::TeclaPresionada(codigo::DERECHA)),
                    ("Escape", Evento::TeclaPresionada(codigo::ESC)),
                    ("afuera", Evento::MouseMove(Point2D::new(600, 400))),
                ];
                for (caso, ev) in pasos {
                    let (a, b) = a_las_dos(&mut vieja, &mut nueva, ev);
                    assert_eq!(a, b, "{caso}: contestan lo mismo");
                    assert_eq!(vieja.esta_abierto(), nueva.abierto(), "{caso}: abierta igual");
                    let a = pintar(&p, &mut |s| {
                        vieja.dibujar(s, &p, LUGAR);
                        vieja.dibujar_desplegable(s, &p);
                    });
                    let b = pintar(&p, &mut |s| {
                        nueva.dibujar(s, &p);
                        nueva.dibujar_lista(s, &p);
                    });
                    assert!(a == b, "{caso} (git {iniciar} {hay} {repo}): la barra del catálogo se ve como la de antes");
                }
                // Elegir: «Git», abajo hasta una habilitada, Enter.
                a_las_dos(&mut vieja, &mut nueva, Evento::MouseClick(Point2D::new(git, y)));
                a_las_dos(&mut vieja, &mut nueva, Evento::TeclaPresionada(codigo::ABAJO));
                let (a, b) = a_las_dos(&mut vieja, &mut nueva, Evento::TeclaPresionada(codigo::ENTER));
                assert_eq!(a, b, "Enter elige la misma");
                assert!(!nueva.abierto());
            }
        }
    }

    #[test]
    fn las_teclas_son_del_ide_con_la_barra_cerrada() {
        let t = Teclado::nuevo(Distribucion::Us);
        let mut b = BarraIde::nueva(LUGAR, PANT.h);
        let p = Point2D::new(600, 400);
        for k in [codigo::TAB, codigo::ENTER, codigo::ABAJO, codigo::DERECHA] {
            assert_eq!(b.procesar(&Evento::TeclaPresionada(k), p, &t), None);
            assert!(!b.abierto(), "cerrada, las teclas no la tocan");
        }
        // Las condiciones: «Iniciar repositorio» solo si se puede.
        assert!(b.habilitado(id::GUARDAR) && !b.habilitado(id::GIT_INICIAR));
        b.poner_condiciones(true, true, false);
        assert!(b.habilitado(id::GIT_INICIAR) && b.habilitado(id::GIT_ACTUALIZAR) && !b.habilitado(id::GIT_SUBIR));
        assert_eq!(FUNCIONES.len(), ORDEN.len());
        assert_eq!(ORDEN[0], id::NUEVO_PROYECTO);
    }
}
