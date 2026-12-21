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
    use rustgraph_interfaz::menu::ALTO_BARRA;
    use rustgraph_teclado::{codigo, Distribucion};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 760);
    const LUGAR: Rect = Rect::new(36, 0, 1244, ALTO_BARRA);

    /// Un suceso en (x, y).
    fn suceso(b: &mut BarraIde, ev: Evento) -> Option<u16> {
        let p = match ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) => p,
            _ => Point2D::new(0, 0),
        };
        b.procesar(&ev, p, &Teclado::nuevo(Distribucion::Us))
    }

    /// Se abre con un clic, pasa de un menú a otro con el puntero y las flechas, Esc la cierra y
    /// Enter elige la primera orden que se puede; abierta, su lista se dibuja debajo.
    #[test]
    fn se_abre_recorre_y_elige() {
        let y = 20;
        // Para apuntar: el centro de cada título, leído de su tensor.
        let x_de = |b: &BarraIde, i: u8| b.centro_titulo(i).x;
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (iniciar, hay, repo) in [(false, false, false), (true, true, false), (false, true, true)] {
                let mut b = BarraIde::nueva(LUGAR, PANT.h);
                b.poner_condiciones(iniciar, hay, repo);
                let git = x_de(&b, 2);
                let archivo = x_de(&b, 0);
                let pasos: [(&str, Evento, bool); 9] = [
                    ("sobre «Archivo»", Evento::MouseMove(Point2D::new(archivo, y)), false),
                    ("«Archivo» abierto", Evento::MouseClick(Point2D::new(archivo, y)), true),
                    ("sobre su segunda orden", Evento::MouseMove(Point2D::new(archivo, ALTO_BARRA as i32 + 50)), true),
                    ("pasando a «Git»", Evento::MouseMove(Point2D::new(git, y)), true),
                    ("sobre la primera de git", Evento::MouseMove(Point2D::new(git, ALTO_BARRA as i32 + 20)), true),
                    ("abajo", Evento::TeclaPresionada(codigo::ABAJO), true),
                    ("a la derecha: «IA»", Evento::TeclaPresionada(codigo::DERECHA), true),
                    ("Escape", Evento::TeclaPresionada(codigo::ESC), false),
                    ("afuera", Evento::MouseMove(Point2D::new(600, 400)), false),
                ];
                for (caso, ev, abierta) in pasos {
                    assert_eq!(suceso(&mut b, ev), None, "{caso}: no elige nada");
                    assert_eq!(b.abierto(), abierta, "{caso}");
                    let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
                    // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
                    let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
                    b.dibujar(&s, &p);
                    b.dibujar_lista(&s, &p);
                    let debajo = (ALTO_BARRA as usize + 10) * PANT.w as usize;
                    assert_eq!(px[debajo..debajo + 600].iter().any(|&c| c != 0), abierta, "{caso}: la lista, solo abierta");
                }
                // Elegir: «Git», abajo hasta una habilitada, Enter: la primera que se puede.
                suceso(&mut b, Evento::MouseClick(Point2D::new(git, y)));
                suceso(&mut b, Evento::TeclaPresionada(codigo::ABAJO));
                let elegida = suceso(&mut b, Evento::TeclaPresionada(codigo::ENTER));
                let primera = [id::GIT_CONFIRMAR, id::GIT_SUBIR, id::GIT_BAJAR, id::GIT_ACTUALIZAR, id::GIT_INICIAR].into_iter().find(|&o| b.habilitado(o));
                assert_eq!(elegida, primera, "git {iniciar} {hay} {repo}");
                if elegida.is_some() {
                    assert!(!b.abierto());
                }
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
