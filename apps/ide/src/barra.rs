//! La barra de menús del IDE: widgets del catálogo (`barra` y un `titulo` por menú), declarados
//! en [`BARRA`] a partir de la misma lista de menús que usa el lanzador de órdenes
//! ([`crate::MENUS`]): cada menú es un título y cada ítem una orden, con su atajo y su raya.
//! Así lo que se ve en la barra y lo que ofrece el lanzador no pueden ser distintos.
//!
//! La función de cada orden lleva el nombre de su texto; [`ORDEN`] dice qué orden del IDE es.
//! Las de git dependen del proyecto: lo dice la tabla con sus condiciones ([`condicion_de`]).

use crate::{id, MENUS};
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::widget;
use rustgraph_interfaz::menu::ALTO_BARRA;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

/// La barra y un título por menú.
const FILAS: usize = 1 + MENUS.len();
/// Todas las órdenes de todos los menús.
const ORDENES: usize = {
    let (mut n, mut i) = (0, 0);
    while i < MENUS.len() {
        n += MENUS[i].items.len();
        i += 1;
    }
    n
};
/// Donde se declara: la pantalla de siempre; al cargar pasa al ancho de verdad.
const PANTALLA: [Q64; 4] = [Q64(0), Q64(0), Q64(1280 << 64), Q64(800 << 64)];

/// Las condiciones de la app (bit n = la condición n).
const CONDICIONES: [&str; 3] = ["puede_iniciar", "hay_proyecto", "hay_repo"];

/// La condición que habilita la orden `orden` ("" = siempre).
pub const fn condicion_de(orden: u16) -> &'static str {
    match orden {
        id::GIT_INICIAR => "puede_iniciar",
        id::GIT_ACTUALIZAR => "hay_proyecto",
        id::GIT_CONFIRMAR | id::GIT_SUBIR | id::GIT_BAJAR => "hay_repo",
        _ => "",
    }
}

/// La barra del IDE.
pub static BARRA: Relaciones<FILAS, ORDENES> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::BARRA, "", Lugar::En([PANTALLA[0], PANTALLA[1], PANTALLA[2], Q64((ALTO_BARRA as i128) << 64)]), ""));
    let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
    let mut i = 0;
    while i < MENUS.len() {
        declarar(r.agregar(widget::TITULO, MENUS[i].titulo, dentro, ""));
        let mut k = 0;
        while k < MENUS[i].items.len() {
            let it = &MENUS[i].items[k];
            let o = Opcion::nueva(it.texto, it.texto).atajo(it.atajo).si(condicion_de(it.id));
            declarar(r.opcion(if it.separador { o.raya() } else { o }));
            k += 1;
        }
        i += 1;
    }
    r
};

/// El nombre de la función de cada orden (su texto), en el orden de la tabla.
const FUNCIONES: [&str; ORDENES] = {
    let mut f = [""; ORDENES];
    let (mut n, mut i) = (0, 0);
    while i < MENUS.len() {
        let mut k = 0;
        while k < MENUS[i].items.len() {
            f[n] = MENUS[i].items[k].texto;
            n += 1;
            k += 1;
        }
        i += 1;
    }
    f
};

/// La orden del IDE de cada función.
const ORDEN: [u16; ORDENES] = {
    let mut o = [0; ORDENES];
    let (mut n, mut i) = (0, 0);
    while i < MENUS.len() {
        let mut k = 0;
        while k < MENUS[i].items.len() {
            o[n] = MENUS[i].items[k].id;
            n += 1;
            k += 1;
        }
        i += 1;
    }
    o
};

/// La barra de menús del IDE y lo que vale de cada condición.
pub struct BarraIde {
    d: Director<'static, [TensorWidget; FILAS], FILAS, ORDENES>,
    condiciones: u128,
}

impl BarraIde {
    /// Carga la tabla con la barra en `lugar`, en una pantalla de `alto` (hasta donde pueden
    /// bajar las listas). Si no carga es una falla del programa (la tabla es fija y la prueban
    /// las pruebas): lo dice y para.
    pub fn nueva(lugar: Rect, alto: u32) -> BarraIde {
        let q = |v: i64| Q64::de_entero(v);
        let ancho = lugar.x as i64 + lugar.w as i64;
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &[], paneles: &[], pantalla: [q(ancho), q(alto as i64)] };
        let cargada = Director::cargar(&BARRA, &app, core::array::from_fn(|_| TensorWidget::nuevo())).and_then(|mut d| {
            d.poner_lugar(0, [q(lugar.x as i64), q(lugar.y as i64), q(lugar.w as i64), q(lugar.h as i64)])?;
            Ok(d)
        });
        match cargada {
            Ok(d) => BarraIde { d, condiciones: 0 },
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
        let c = puede_iniciar as u128 | (hay_proyecto as u128) << 1 | (hay_repo as u128) << 2;
        if c != self.condiciones {
            self.condiciones = c;
            // Una vuelta sin suceso: el director anota en los tensores qué órdenes se pueden
            // elegir, y el dibujo lo muestra ya.
            self.d.vuelta(&Entrada::en(-1, -1, Suceso::Nada), c);
        }
    }

    /// ¿Se puede elegir la orden `orden`? (Lo pregunta también el lanzador.)
    pub fn habilitado(&self, orden: u16) -> bool {
        let si = condicion_de(orden);
        si.is_empty() || CONDICIONES.iter().position(|&c| c == si).is_some_and(|n| self.condiciones & (1 << n) != 0)
    }

    /// ¿Hay un menú abierto? (Mientras tanto, la barra se queda con el ratón y el teclado.)
    pub fn abierto(&self) -> bool {
        (1..FILAS as u8).any(|e| self.d.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// Le pasa el suceso. Con un menú abierto toma todo; si no, solo lo del ratón (las teclas son
    /// del IDE). Dice la orden si se eligió una.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<u16> {
        let es_tecla = matches!(ev, Evento::TeclaPresionada(_) | Evento::TeclaLiberada(_));
        if es_tecla && !self.abierto() {
            return None;
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), self.condiciones);
        s.funciones().iter().filter_map(|&f| ORDEN.get(f as usize).copied()).last()
    }

    /// Para las pruebas: el centro del título `i` (0: «Archivo»).
    #[cfg(test)]
    pub(crate) fn centro_titulo(&self, i: u8) -> Point2D {
        let r = self.d.tensor(i + 1).map(|t| t.rect(rustgraph_logica::tensor::Dir::c0(c0::LUGAR_X))).unwrap_or([Q64::CERO; 4]);
        Point2D::new((r[0].piso() + r[2].piso() / 2) as i32, (r[1].piso() + r[3].piso() / 2) as i32)
    }

    /// Dibuja la barra y sus títulos (sin las listas).
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        rustgraph_interfaz::capas::dibujar_widgets(s, p, &self.d, &[]);
    }

    /// Dibuja la lista abierta, encima de lo demás.
    pub fn dibujar_lista(&self, s: &Surface, p: &Paleta) {
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_interfaz::menu::BarraMenu;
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
        let x_de = |b: &BarraIde, i: u8| {
            let r = b.d.tensor(i + 1).unwrap().rect(rustgraph_logica::tensor::Dir::c0(c0::LUGAR_X));
            (r[0].piso() + r[2].piso() / 2) as i32
        };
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
