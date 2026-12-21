//! La bienvenida del IDE: lo que se ve sin proyecto abierto.
//!
//! ```text
//!  ┌──────────────────────────────────────────────┐
//!  │ 🦀  RustGraph IDE                             │
//!  │     Creá un proyecto nuevo o abrí uno …      │
//!  │  [+ Nuevo proyecto]  [▭ Abrir carpeta]        │
//!  │  PROYECTOS RECIENTES                          │
//!  │  ▭ lincat                                  ✕  │
//!  │    /home/…/lincat                             │
//!  └──────────────────────────────────────────────┘
//! ```
//!
//! Es del catálogo: una tabla con el bloque (un panel), el lugar del cangrejo (una vista), el
//! nombre y qué hacer, los dos botones con su ícono, el título de los recientes (o que no hay
//! ninguno), los recientes (un árbol de un clic, de dos renglones: el nombre y la ruta) y la ✕
//! de cada uno, que aparece al pasar por su fila. La app da el lugar del bloque y, al dibujar,
//! los recientes; lo que pide cada clic vuelve como un [`Pedido`].

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{aviso, capa, icono, variante, widget};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::arbol::FilaArbol;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};

/// Cuántos recientes se muestran (los que recuerda la app).
pub const MAX: usize = crate::MAX_RECIENTES;

/// Las filas de la tabla.
pub mod fila {
    pub const BLOQUE: u8 = 0;
    pub const LOGO: u8 = 1;
    pub const NOMBRE: u8 = 2;
    pub const QUE_HACER: u8 = 3;
    pub const NUEVO: u8 = 4;
    pub const ABRIR: u8 = 5;
    pub const RECIENTES: u8 = 6;
    pub const NINGUNO: u8 = 7;
    pub const LISTA: u8 = 8;
    /// La ✕ del primero; las demás siguen.
    pub const QUITAR: u8 = 9;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = fila::QUITAR as usize + MAX;

static FUNCIONES: [&str; 3 + MAX] = ["nuevo", "abrir", "reciente", "quitar0", "quitar1", "quitar2", "quitar3", "quitar4", "quitar5", "quitar6", "quitar7"];
static CONDICIONES: [&str; 2 + MAX] = ["ninguno", "hay", "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7"];

/// El alto de cada reciente (dos renglones) y el ancho de la columna de las ✕.
pub const ALTO_FILA: u32 = 50;
const COLUMNA_X: u32 = 44;
/// Dónde empiezan los recientes, desde arriba del bloque.
const ARRIBA_LISTA: i32 = 210;

/// Lo que dice debajo del nombre.
const QUE_HACER: &str = "Creá un proyecto nuevo o abrí uno existente";
const AYUDA_QUITAR: &str = "Sacar de la lista (la carpeta no se toca)";

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.agregar(widget::ETIQUETA, "RustGraph IDE", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, QUE_HACER, CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::BOTON, "Nuevo proyecto", CERO, "nuevo"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.icono(icono::MAS));
    declarar(r.agregar(widget::BOTON, "Abrir carpeta", CERO, "abrir"));
    declarar(r.icono(icono::CARPETA));
    declarar(r.agregar(widget::ETIQUETA, "PROYECTOS RECIENTES", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "Todavía no hay ninguno.", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("ninguno"));
    declarar(r.agregar(widget::ARBOL, "", CERO, "reciente"));
    declarar(r.al(aviso::ABRIR, "reciente"));
    declarar(r.un_clic());
    declarar(r.ver("hay"));
    let mut k = 0;
    while k < MAX {
        declarar(r.agregar(widget::HERRAMIENTA, AYUDA_QUITAR, CERO, FUNCIONES[3 + k]));
        declarar(r.icono(icono::CERRAR));
        declarar(r.ver(CONDICIONES[2 + k]));
        k += 1;
    }
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que pide un clic.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    Nuevo,
    Abrir,
    /// Abrir el reciente `k`.
    Reciente(usize),
    /// Sacar el reciente `k` de la lista.
    Quitar(usize),
}

/// La fila del reciente `k` en el bloque `b` (con la columna de su ✕).
pub fn rect_fila(b: Rect, k: usize) -> Rect {
    Rect::new(b.x + 24, b.y + ARRIBA_LISTA + k as i32 * ALTO_FILA as i32, b.w.saturating_sub(48), ALTO_FILA)
}

/// La ✕ del reciente `k`.
pub fn rect_quitar(b: Rect, k: usize) -> Rect {
    let f = rect_fila(b, k);
    Rect::new(f.right() as i32 - 40, f.y + 9, 32, 32)
}

/// Cuántos de `n` recientes entran en el bloque `b`.
pub fn entran(b: Rect, n: usize) -> usize {
    (0..n.min(MAX)).take_while(|&k| rect_fila(b, k).bottom() <= b.bottom()).count()
}

/// Lo que da la app al dibujar: cada reciente, su nombre y su ruta.
struct DeLaBienvenida<'t> {
    recientes: &'t [(&'t str, &'t str)],
    tenue: Rgb,
}

impl Renglones for DeLaBienvenida<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::LISTA { self.recientes.get(k).map_or("", |r| r.0) } else { "" }
    }
    fn nota(&self, e: u8, k: usize) -> &str {
        if e == fila::LISTA { self.recientes.get(k).map_or("", |r| r.1) } else { "" }
    }
    fn icono(&self, _e: u8, _k: usize) -> Option<Icono> {
        Some(Icono::Carpeta)
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (e == fila::QUE_HACER).then_some(self.tenue)
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        if e == fila::LOGO {
            s.fill_rect(r, p.vista);
            Icono::Cangrejo.dibujar(s, r.x, r.y, r.w.min(r.h), p.acento);
        }
    }
}

pub struct Bienvenida<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    /// El bloque y cuántos recientes se ven (lo último que se ubicó).
    ubicado: Option<(Rect, usize)>,
    raton: Point2D,
}

impl<'a> Bienvenida<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nueva(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &[], paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la bienvenida del IDE no se pudo cargar: {t}")
            }
        };
        let _ = d.encender(fila::LOGO, capa::BORDE, false);
        if let Err(e) = d.poner_alto_fila(fila::LISTA, ALTO_FILA) {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("la bienvenida del IDE: {t}")
        }
        Self { d, ubicado: None, raton: Point2D::new(-1, -1) }
    }

    /// La capa 0 de cada fila en el bloque `b`, con `n` recientes. Solo si cambió.
    pub fn ubicar(&mut self, b: Rect, n: usize) {
        let n = entran(b, n);
        if self.ubicado == Some((b, n)) {
            return;
        }
        self.ubicado = Some((b, n));
        let d = &mut self.d;
        let _ = d.poner_lugar(fila::BLOQUE, lugar(b));
        let _ = d.poner_lugar(fila::LOGO, lugar(Rect::new(b.x + 24, b.y + 28, 64, 64)));
        let _ = d.poner_lugar(fila::NOMBRE, lugar(Rect::new(b.x + 100, b.y + 38, b.w.saturating_sub(124), 24)));
        let _ = d.poner_lugar(fila::QUE_HACER, lugar(Rect::new(b.x + 100, b.y + 66, b.w.saturating_sub(124), 24)));
        let _ = d.poner_lugar(fila::NUEVO, lugar(Rect::new(b.x + 32, b.y + 110, 190, 40)));
        let _ = d.poner_lugar(fila::ABRIR, lugar(Rect::new(b.x + 242, b.y + 110, 190, 40)));
        let _ = d.poner_lugar(fila::RECIENTES, lugar(Rect::new(b.x + 32, b.y + 178, 200, 20)));
        let _ = d.poner_lugar(fila::NINGUNO, lugar(Rect::new(b.x + 32, b.y + ARRIBA_LISTA + 2, 300, 24)));
        let f = rect_fila(b, 0);
        let lista = Rect::new(f.x, f.y, f.w.saturating_sub(COLUMNA_X), ALTO_FILA * n as u32);
        let _ = d.poner_lugar(fila::LISTA, lugar(lista));
        for k in 0..MAX {
            let _ = d.poner_lugar(fila::QUITAR + k as u8, lugar(rect_quitar(b, k)));
        }
        let filas = [FilaArbol::nueva(0, false, false); MAX];
        let _ = d.poner_filas(fila::LISTA, &filas[..n], None);
    }

    fn bits(&self) -> u128 {
        let (b, n) = self.ubicado.unwrap_or((Rect::new(0, 0, 0, 0), 0));
        // La ✕ de un reciente aparece con el puntero en su fila.
        let x = (0..n).find(|&k| rect_fila(b, k).contains(self.raton));
        let mut bits = (n == 0) as u128 | ((n > 0) as u128) << 1;
        if let Some(k) = x {
            bits |= 1 << (2 + k);
        }
        bits
    }

    /// Atiende el ratón y las teclas. Devuelve lo que pidió un clic.
    pub fn procesar(&mut self, ev: &Evento) -> Option<Pedido> {
        if let Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) = *ev {
            self.raton = p;
        }
        let b = self.bits();
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton), b);
        s.funciones().last().and_then(|&f| match f {
            0 => Some(Pedido::Nuevo),
            1 => Some(Pedido::Abrir),
            2 => self.d.elegido(fila::LISTA).map(Pedido::Reciente),
            k => Some(Pedido::Quitar(k as usize - 3)),
        })
    }

    /// Olvida el puntero (algo se abrió encima: ninguna ✕ ni resaltado queda encendido).
    pub fn sin_puntero(&mut self) {
        self.raton = Point2D::new(-1, -1);
    }

    /// Dibuja el bloque con los recientes: (nombre, ruta) de cada uno.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, recientes: &[(&str, &str)]) {
        let b = self.bits();
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), b);
        dibujar_todos_con(s, p, &self.d, &[], &DeLaBienvenida { recientes, tenue: p.texto_tenue });
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn bienvenida() -> Bienvenida<'static> {
        Bienvenida::nueva(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    const B: Rect = Rect { x: 100, y: 50, w: 760, h: 560 };

    /// Mover, apretar y soltar: lo que pidió cualquiera de los tres (el reciente se abre al
    /// apretar; los botones, al soltar).
    fn clic(v: &mut Bienvenida, p: Point2D) -> Option<Pedido> {
        let m = v.procesar(&Evento::MouseMove(p));
        let c = v.procesar(&Evento::MouseClick(p));
        let s = v.procesar(&Evento::MouseSuelto(p));
        m.or(c).or(s)
    }

    /// Cada botón pide lo suyo, un clic en un reciente lo abre y uno en su ✕ lo saca.
    #[test]
    fn cada_clic_pide_lo_suyo() {
        let mut v = bienvenida();
        v.ubicar(B, 3);
        assert_eq!(clic(&mut v, Point2D::new(B.x + 100, B.y + 130)), Some(Pedido::Nuevo));
        assert_eq!(clic(&mut v, Point2D::new(B.x + 300, B.y + 130)), Some(Pedido::Abrir));
        let f = rect_fila(B, 1);
        assert_eq!(clic(&mut v, Point2D::new(f.x + 20, f.y + 20)), Some(Pedido::Reciente(1)));
        assert_eq!(clic(&mut v, rect_quitar(B, 2).centro()), Some(Pedido::Quitar(2)));
        assert_eq!(clic(&mut v, Point2D::new(B.x + 600, B.y + 30)), None);
        // Una fila que no hay no se toca.
        let f = rect_fila(B, 4);
        assert_eq!(clic(&mut v, Point2D::new(f.x + 20, f.y + 20)), None);
        assert_eq!(clic(&mut v, rect_quitar(B, 4).centro()), None);
    }

    /// Los recientes que no entran en el bloque no se muestran.
    #[test]
    fn solo_los_que_entran() {
        assert_eq!(entran(B, 3), 3);
        assert_eq!(entran(Rect::new(0, 0, 600, 360), 8), 3);
        assert_eq!(entran(B, 20), 7, "(560 − 210) / 50");
    }

    /// El nombre arriba, la ruta debajo y la ✕ solo con el puntero en su fila; sin recientes,
    /// «Todavía no hay ninguno».
    #[test]
    fn la_x_aparece_al_pasar_por_la_fila() {
        let mut v = bienvenida();
        let p = Paleta::oscura();
        let mut px = std::vec![0u32; 1000 * 700];
        // SAFETY: el buffer mide 1000 × 700 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1000, 700, 1000, 16, 8, 0) };
        let recientes = [("lincat", "/home/hac/Escritorio/lincat"), ("otro", "/tmp/otro")];
        v.ubicar(B, 2);
        let x = rect_quitar(B, 0);
        let marcas = |px: &[u32]| (x.y..x.y + 32).flat_map(|y| (x.x..x.x + 32).map(move |xx| (xx, y))).filter(|&(xx, y)| px[(y * 1000 + xx) as usize] != px[(x.y * 1000 + x.x) as usize]).count();
        v.dibujar(&s, &p, &recientes);
        assert_eq!(marcas(&px), 0, "sin el puntero, la ✕ no se ve");
        let f = rect_fila(B, 0);
        v.procesar(&Evento::MouseMove(Point2D::new(f.x + 100, f.y + 20)));
        v.dibujar(&s, &p, &recientes);
        assert!(marcas(&px) > 10, "con el puntero en la fila, sí");
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&std::format!("{d}/bienvenida-ide.png"), &s).ok();
        }
        assert!(v.d.tensor(fila::NINGUNO).is_some_and(|t| !t.visible()));
        v.ubicar(B, 0);
        v.dibujar(&s, &p, &[]);
        assert!(v.d.tensor(fila::NINGUNO).is_some_and(|t| t.visible()));
        assert!(v.d.tensor(fila::LISTA).is_some_and(|t| !t.visible()));
    }
}
