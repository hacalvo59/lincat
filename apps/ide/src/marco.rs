//! El marco del IDE: el lugar del logo (arriba a la izquierda, al lado de la barra de menús),
//! las pestañas de los paneles (Explorador y Buscar a la izquierda; Terminal e IA abajo) y la
//! barra de estado.
//!
//! ```text
//!  🦀 Archivo Editar …
//!  EXPLORADOR  BUSCAR      │ main.rs  lib.rs
//!  ━━━━━━━━━━              │
//!  …                       │ TERMINAL  IA
//!  src/main.rs                       Línea 3, Col 1 · Rust     rama main · 1 por subir
//! ```
//!
//! Es del catálogo: una tabla con la barra de estado y sus cuatro textos, el logo (una vista: el
//! cangrejo lo dibuja la app) y las dos filas de pestañas con las suyas. La app dice dónde va
//! cada cosa, qué se cumple (qué pestaña va elegida, qué se ve) y, al dibujar, los textos y su
//! color. El texto de la izquierda se corta para no pisar los de la derecha.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::arbol::Marca;
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, lo_que_entra, Fuente};

/// Las filas de la tabla.
pub mod fila {
    pub const ESTADO: u8 = 0;
    pub const IZQUIERDA: u8 = 1;
    pub const DETALLE: u8 = 2;
    pub const LINEA: u8 = 3;
    pub const GIT: u8 = 4;
    pub const LOGO: u8 = 5;
    pub const LATERAL: u8 = 6;
    pub const EXPLORADOR: u8 = 7;
    pub const BUSCAR: u8 = 8;
    pub const ABAJO: u8 = 9;
    pub const TERMINAL: u8 = 10;
    pub const IA: u8 = 11;
    pub const IA_CORRIENDO: u8 = 12;
    /// El editor sin archivo: su fondo y qué hacer.
    pub const SIN_ARCHIVO: u8 = 13;
    pub const SIN_ARCHIVO_TEXTO: u8 = 14;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 15;

/// Las funciones: una por pestaña (las dos de la IA piden lo mismo).
static FUNCIONES: [&str; 4] = ["explorador", "buscar", "terminal", "ia"];
/// Lo que se cumple (ver [`Condiciones`]).
static CONDICIONES: [&str; 11] = ["lateral", "explorador", "buscar", "abajo", "terminal", "ia", "ia_quieta", "ia_corriendo", "detalle", "linea", "sin_archivo"];
/// Los textos de la barra de estado.
static TEXTOS: [&str; 4] = ["izquierda", "detalle", "linea", "git"];

/// Lo que se separan los textos de la barra de los bordes y entre ellos.
const MARGEN: i32 = 12;
const ENTRE: i32 = 24;

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (la app la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    // La barra de estado: del color de la cabecera, con la raya de arriba.
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("izquierda"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("detalle"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("detalle"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("linea"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("linea"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("git"));
    declarar(r.variante(variante::TENUE));
    // El logo: el cangrejo sobre la cabecera (lo dibuja la app).
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    // Las pestañas del panel de la izquierda.
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.ver("lateral"));
    declarar(r.agregar(widget::HERRAMIENTA, "EXPLORADOR", CERO, "explorador"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("explorador"));
    declarar(r.ver("lateral"));
    declarar(r.agregar(widget::HERRAMIENTA, "BUSCAR", CERO, "buscar"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("buscar"));
    declarar(r.ver("lateral"));
    // Las del panel de abajo (la IA, con «…» mientras contesta).
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.ver("abajo"));
    declarar(r.agregar(widget::HERRAMIENTA, "TERMINAL", CERO, "terminal"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("terminal"));
    declarar(r.ver("abajo"));
    declarar(r.agregar(widget::HERRAMIENTA, "IA", CERO, "ia"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("ia"));
    declarar(r.ver("ia_quieta"));
    declarar(r.agregar(widget::HERRAMIENTA, "IA …", CERO, "ia"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("ia"));
    declarar(r.ver("ia_corriendo"));
    // El editor sin archivo: el fondo liso y qué hacer, al medio.
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.ver("sin_archivo"));
    declarar(r.agregar(widget::ETIQUETA, SIN_ARCHIVO, CERO, ""));
    declarar(r.ver("sin_archivo"));
    r
};

/// Lo que dice el editor sin archivo.
const SIN_ARCHIVO: &str = "Abrí un archivo desde el explorador";

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que pide un clic en el marco.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    Explorador,
    Buscar,
    Terminal,
    Ia,
}

/// Dónde va cada cosa: el logo, la barra de estado y, si se ven, la fila de las pestañas de
/// cada panel con el lugar de cada pestaña.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Lugares {
    pub logo: Rect,
    pub estado: Rect,
    /// La fila de las pestañas de la izquierda y sus dos (Explorador, Buscar).
    pub lateral: Option<(Rect, [Rect; 2])>,
    /// La de abajo y sus dos (Terminal, IA).
    pub abajo: Option<(Rect, [Rect; 2])>,
    /// El lugar del editor, si no tiene archivo.
    pub sin_archivo: Option<Rect>,
}

/// Lo que se cumple.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Condiciones {
    /// En el panel de la izquierda se ve la búsqueda (si no, el explorador).
    pub buscar: bool,
    /// En el de abajo se ve la IA (si no, la terminal).
    pub ia: bool,
    /// La IA está contestando.
    pub ia_corriendo: bool,
}

/// Los textos de la barra de estado y su color (`None`: el tenue).
#[derive(Copy, Clone, Debug, Default)]
pub struct Estado<'t> {
    /// A la izquierda: el aviso, el archivo o el proyecto.
    pub izquierda: (&'t str, Option<Rgb>),
    /// Lo que sigue al aviso (el porqué), en el color del texto.
    pub detalle: &'t str,
    /// A la derecha: línea, columna y lenguaje.
    pub linea: &'t str,
    /// A la derecha de todo: la rama de git (o «sin git»).
    pub git: (&'t str, Option<Rgb>),
}

/// Lo que da la app al dibujar: el color de cada texto y el cangrejo del logo.
struct DelMarco {
    colores: [Option<Rgb>; 4],
    cabecera: Rgb,
    tenue: Rgb,
}

impl Renglones for DelMarco {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn marca(&self, _e: u8, _k: usize) -> Marca {
        Marca::NINGUNA
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        match e {
            fila::IZQUIERDA => self.colores[0],
            fila::DETALLE => self.colores[1],
            fila::LINEA => self.colores[2],
            fila::GIT => self.colores[3],
            fila::SIN_ARCHIVO_TEXTO => Some(self.tenue),
            _ => None,
        }
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        if e == fila::LOGO {
            s.fill_rect(r, self.cabecera);
            Icono::Cangrejo.dibujar_centrado(s, r.x + r.w as i32 / 2 + 4, r.y + r.h as i32 / 2, 30, p.acento);
        }
    }
}

pub struct Marco<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    lugares: Option<Lugares>,
    raton: Point2D,
}

impl<'a> Marco<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el marco del IDE no se pudo cargar: {t}")
            }
        };
        // El logo, sin el borde de la vista: es parte de la barra de menús.
        let _ = d.encender(fila::LOGO, capa::BORDE, false);
        // El fondo del editor vacío: liso, sin sombra ni borde.
        let _ = d.encender(fila::SIN_ARCHIVO, capa::SOMBRA, false);
        let _ = d.encender(fila::SIN_ARCHIVO, capa::BORDE, false);
        Self { d, lugares: None, raton: Point2D::new(-1, -1) }
    }

    /// La capa 0 de cada fila. Solo si cambió.
    pub fn ubicar(&mut self, l: Lugares) {
        if self.lugares == Some(l) {
            return;
        }
        self.lugares = Some(l);
        let _ = self.d.poner_lugar(fila::LOGO, lugar(l.logo));
        let _ = self.d.poner_lugar(fila::ESTADO, lugar(l.estado));
        if let Some((f, [a, b])) = l.lateral {
            let _ = self.d.poner_lugar(fila::LATERAL, lugar(f));
            let _ = self.d.poner_lugar(fila::EXPLORADOR, lugar(a));
            let _ = self.d.poner_lugar(fila::BUSCAR, lugar(b));
        }
        if let Some((f, [a, b])) = l.abajo {
            let _ = self.d.poner_lugar(fila::ABAJO, lugar(f));
            let _ = self.d.poner_lugar(fila::TERMINAL, lugar(a));
            let _ = self.d.poner_lugar(fila::IA, lugar(b));
            let _ = self.d.poner_lugar(fila::IA_CORRIENDO, lugar(b));
        }
        if let Some(r) = l.sin_archivo {
            let _ = self.d.poner_lugar(fila::SIN_ARCHIVO, lugar(r));
            let f = &Fuente::NORMAL;
            let w = ancho_texto_con(SIN_ARCHIVO, f);
            let t = Rect::new(r.x + (r.w as i32 - w as i32) / 2, r.y + r.h as i32 / 2 - 10, w, f.alto as u32);
            let _ = self.d.poner_lugar(fila::SIN_ARCHIVO_TEXTO, lugar(t));
        }
    }

    fn bits(&self, c: Condiciones, estado: Option<&Estado>) -> u128 {
        let l = self.lugares.unwrap_or_default();
        let (lateral, abajo) = (l.lateral.is_some(), l.abajo.is_some());
        let si = [
            lateral,
            !c.buscar,
            c.buscar,
            abajo,
            !c.ia,
            c.ia,
            abajo && !c.ia_corriendo,
            abajo && c.ia_corriendo,
            estado.is_some_and(|e| !e.detalle.is_empty()),
            estado.is_some_and(|e| !e.linea.is_empty()),
            l.sin_archivo.is_some(),
        ];
        si.iter().enumerate().fold(0, |b, (i, &s)| b | (s as u128) << i)
    }

    /// Atiende el ratón. Devuelve lo que pidió un clic en una pestaña.
    pub fn procesar(&mut self, ev: &Evento, c: Condiciones) -> Option<Pedido> {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return None,
        };
        self.raton = p;
        let b = self.bits(c, None);
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), b);
        s.funciones().last().map(|&f| match f {
            0 => Pedido::Explorador,
            1 => Pedido::Buscar,
            2 => Pedido::Terminal,
            _ => Pedido::Ia,
        })
    }

    /// ¿El punto cae en una fila de pestañas (el clic es de ellas)?
    pub fn tiene(&self, p: Point2D) -> bool {
        let l = self.lugares.unwrap_or_default();
        l.lateral.is_some_and(|(f, _)| f.contains(p)) || l.abajo.is_some_and(|(f, _)| f.contains(p))
    }

    /// Dibuja todo con lo que se cumple y los textos de la barra de estado.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, c: Condiciones, e: &Estado) {
        let b = self.bits(c, Some(e));
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), b);
        let l = self.lugares.unwrap_or_default();
        let r = l.estado;
        let f = &Fuente::PEQUENA;
        let alto = f.alto as u32;
        let y = r.y + 5;
        // A la derecha, de afuera hacia adentro: git y la línea.
        let mut x = r.right() as i32 - 14;
        let mut puesto = [""; 4];
        for (fila, t) in [(fila::GIT, e.git.0), (fila::LINEA, e.linea)] {
            let w = ancho_texto_con(t, f) as i32;
            let _ = self.d.poner_lugar(fila, lugar(Rect::new(x - w, y, w as u32, alto)));
            if w > 0 {
                x -= w + ENTRE;
            }
        }
        // A la izquierda: lo que entra hasta los de la derecha.
        let limite = x + ENTRE - 20;
        let izq = lo_que_entra(e.izquierda.0, limite - (r.x + MARGEN), f);
        let wi = ancho_texto_con(izq, f) as i32;
        let _ = self.d.poner_lugar(fila::IZQUIERDA, lugar(Rect::new(r.x + MARGEN, y, wi as u32, alto)));
        let det = if izq.len() < e.izquierda.0.len() { "" } else { lo_que_entra(e.detalle, limite - (r.x + MARGEN + wi), f) };
        let wd = ancho_texto_con(det, f) as i32;
        let _ = self.d.poner_lugar(fila::DETALLE, lugar(Rect::new(r.x + MARGEN + wi, y, wd as u32, alto)));
        puesto[0] = izq;
        puesto[1] = det;
        puesto[2] = e.linea;
        puesto[3] = e.git.0;
        let del = DelMarco { colores: [e.izquierda.1, Some(p.texto), None, e.git.1], cabecera: p.cabecera, tenue: p.texto_tenue };
        dibujar_todos_con(s, p, &self.d, &puesto, &del);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn marco() -> Marco<'static> {
        Marco::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    fn lugares() -> Lugares {
        let fila = |y| (Rect::new(0, y, 400, 28), [Rect::new(8, y + 1, 90, 26), Rect::new(108, y + 1, 60, 26)]);
        Lugares { logo: Rect::new(0, 0, 48, 36), estado: Rect::new(0, 572, 800, 28), lateral: Some(fila(36)), abajo: Some(fila(400)), sin_archivo: None }
    }

    /// Un clic en cada pestaña pide lo suyo (las dos de la IA, lo mismo); fuera de ellas, nada.
    #[test]
    fn cada_pestana_pide_lo_suyo() {
        let mut m = marco();
        m.ubicar(lugares());
        let c = Condiciones::default();
        let clic = |m: &mut Marco, x: i32, y: i32, c: Condiciones| {
            m.procesar(&Evento::MouseMove(Point2D::new(x, y)), c);
            m.procesar(&Evento::MouseClick(Point2D::new(x, y)), c);
            m.procesar(&Evento::MouseSuelto(Point2D::new(x, y)), c)
        };
        assert_eq!(clic(&mut m, 120, 50, c), Some(Pedido::Buscar));
        assert_eq!(clic(&mut m, 20, 50, c), Some(Pedido::Explorador));
        assert_eq!(clic(&mut m, 120, 414, c), Some(Pedido::Ia));
        assert_eq!(clic(&mut m, 120, 414, Condiciones { ia_corriendo: true, ..c }), Some(Pedido::Ia), "la de «IA …» también");
        assert_eq!(clic(&mut m, 20, 414, c), Some(Pedido::Terminal));
        assert_eq!(clic(&mut m, 300, 200, c), None);
        assert!(m.tiene(Point2D::new(300, 40)) && !m.tiene(Point2D::new(300, 200)));
        // Sin panel abajo, sus pestañas no se tocan.
        m.ubicar(Lugares { abajo: None, ..lugares() });
        assert_eq!(clic(&mut m, 20, 414, c), None);
    }

    /// El texto de la izquierda se corta antes de los de la derecha; el detalle sigue al aviso.
    #[test]
    fn la_barra_no_pisa_sus_textos() {
        let mut m = marco();
        m.ubicar(lugares());
        let mut px = std::vec![0u32; 800 * 600];
        // SAFETY: el buffer mide 800 × 600 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 800, 600, 800, 16, 8, 0) };
        let p = Paleta::oscura();
        let largo = "Un aviso muy largo que no entra en la barra de estado de ninguna manera, aunque se achique la letra todo lo que se quiera";
        let e = Estado { izquierda: (largo, Some(p.destructivo)), detalle: "el porqué", linea: "Línea 3, Col 1  ·  Rust", git: ("rama main · 1 por subir", Some(p.acento)) };
        m.dibujar(&s, &p, Condiciones::default(), &e);
        fn rect(m: &Marco, e: u8) -> Rect {
            m.d.lugar(e).map(|[x, y, w, h]| Rect::new(x as i32, y as i32, w as u32, h as u32)).unwrap()
        }
        let (izq, linea, git) = (rect(&m, fila::IZQUIERDA), rect(&m, fila::LINEA), rect(&m, fila::GIT));
        assert!(izq.right() < linea.x as i64 && linea.right() < git.x as i64, "{izq:?} {linea:?} {git:?}");
        assert!(git.right() <= 800 - 14);
        assert!(!m.d.tensor(fila::DETALLE).unwrap().visible() || rect(&m, fila::DETALLE).w <= 1, "cortado el aviso, el detalle no va");
        // Corto: el detalle va pegado al aviso.
        let e = Estado { izquierda: ("No se pudo guardar: ", Some(p.destructivo)), ..e };
        m.dibujar(&s, &p, Condiciones::default(), &e);
        let (izq, det) = (rect(&m, fila::IZQUIERDA), rect(&m, fila::DETALLE));
        assert_eq!(det.x, izq.right() as i32);
        assert!(det.w > 10);
    }
}
