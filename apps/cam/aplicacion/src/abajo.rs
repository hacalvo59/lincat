//! Lo de abajo de la pantalla: las pestañas del trabajo (Trabajo F2 y Programa F3) y la barra
//! de estado (a la izquierda qué hacer o el último aviso; a la derecha el estado y las unidades).
//!
//! ```text
//!  ┌───────────┐ Programa  F3
//!  │ Trabajo F2│
//!  └━━━━━━━━━━━┘
//!  Dibujá en la cara…                         Plano constr. Sketch 1   Z 18      mm
//! ```
//!
//! Es del catálogo: una tabla con la fila de las pestañas, sus dos pestañas, la barra de estado
//! y sus dos textos. La app dice dónde va cada cosa (la capa 0), cuál es la parte del trabajo
//! elegida y, al dibujar, los dos textos y su color (un aviso en rojo). El texto de la izquierda
//! se corta para no pisar el de la derecha.

use crate::Modo;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Rgb;
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Las filas de la tabla.
mod fila {
    pub const PESTANAS: u8 = 0;
    pub const TRABAJO: u8 = 1;
    pub const PROGRAMA: u8 = 2;
    pub const ESTADO: u8 = 3;
    pub const IZQUIERDA: u8 = 4;
    pub const DERECHA: u8 = 5;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 6;

/// La función de cada pestaña (y la condición de que sea la elegida: la misma lista).
static NOMBRES: [&str; 2] = ["trabajo", "programa"];
/// Los textos de la barra de estado.
static TEXTOS: [&str; 2] = ["izquierda", "derecha"];

/// El ancho de cada pestaña y lo que se corre la primera desde el borde.
const ANCHO_PESTANA: u32 = 108;
const MARGEN: i32 = 8;
/// Lo que se separan los textos de la barra de los bordes (y entre ellos).
const MARGEN_TEXTO: i32 = 12;
const ENTRE_TEXTOS: i32 = 20;

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (la app la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::HERRAMIENTA, "Trabajo  F2", CERO, NOMBRES[0]));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si(NOMBRES[0]));
    declarar(r.agregar(widget::HERRAMIENTA, "Programa  F3", CERO, NOMBRES[1]));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si(NOMBRES[1]));
    // La barra de estado: del color de la cabecera (sin rayas: la de arriba es la de abajo de
    // las pestañas).
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de(TEXTOS[0]));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de(TEXTOS[1]));
    declarar(r.variante(variante::TENUE));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da la app al dibujar: el color de cada texto de la barra.
struct Colores([Option<Rgb>; 2]);

impl Renglones for Colores {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        match e {
            fila::IZQUIERDA => self.0[0],
            fila::DERECHA => self.0[1],
            _ => None,
        }
    }
}

/// El tramo más largo del principio de `t` que entra en `ancho` píxeles (sin partir una letra).
pub fn lo_que_entra(t: &str, ancho: i32) -> &str {
    let f = &Fuente::PEQUENA;
    if ancho_texto_con(t, f) as i32 <= ancho {
        return t;
    }
    let mut fin = 0;
    for (i, c) in t.char_indices() {
        let j = i + c.len_utf8();
        if ancho_texto_con(&t[..j], f) as i32 > ancho {
            break;
        }
        fin = j;
    }
    &t[..fin]
}

pub struct Abajo<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    /// Dónde se ubicaron la fila de las pestañas y la barra la última vez.
    pestanas: Rect,
    estado: Rect,
    /// Dónde quedó el puntero (para la vuelta quieta del dibujo).
    raton: Point2D,
}

impl<'a> Abajo<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &NOMBRES, condiciones: &NOMBRES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("lo de abajo del CAM no se pudo cargar: {t}")
            }
        };
        // La fila y la capa existen (la tabla es fija).
        let apagada = d.encender(fila::ESTADO, capa::BORDE, false);
        debug_assert!(apagada, "la barra de estado tiene borde");
        let cero = Rect::new(0, 0, 0, 0);
        Self { d, pestanas: cero, estado: cero, raton: Point2D::new(-1, -1) }
    }

    /// El lugar de la pestaña de `m` (Trabajo o Programa) en la fila `a`.
    pub fn rect_pestana(a: Rect, m: Modo) -> Rect {
        let x = match m {
            Modo::Programa => MARGEN + ANCHO_PESTANA as i32 + 4,
            _ => MARGEN,
        };
        Rect::new(a.x + x, a.y, ANCHO_PESTANA, a.h.saturating_sub(4))
    }

    /// La capa 0: la fila de las pestañas, cada pestaña y la barra de estado. Solo si cambió.
    pub fn ubicar(&mut self, pestanas: Rect, estado: Rect) {
        if (pestanas, estado) == (self.pestanas, self.estado) {
            return;
        }
        self.pestanas = pestanas;
        self.estado = estado;
        let _ = self.d.poner_lugar(fila::PESTANAS, lugar(pestanas));
        let _ = self.d.poner_lugar(fila::TRABAJO, lugar(Self::rect_pestana(pestanas, Modo::Diseno)));
        let _ = self.d.poner_lugar(fila::PROGRAMA, lugar(Self::rect_pestana(pestanas, Modo::Programa)));
        let _ = self.d.poner_lugar(fila::ESTADO, lugar(estado));
    }

    /// La pestaña de la parte del trabajo `m` va elegida (el ensamblaje no tiene pestaña).
    fn condiciones(m: Modo) -> u128 {
        match m {
            Modo::Diseno => 1,
            Modo::Programa => 2,
            _ => 0,
        }
    }

    /// Lo que se ve: encima y hundida (para pedir dibujar solo si cambió).
    fn foto(&self) -> u64 {
        let visto = estado::ENCIMA | estado::PRESIONADO;
        (0..TENSORES as u8).fold(0u64, |h, e| {
            let b = self.d.tensor(e).map_or(0, |t| (t.bits(c0::ESTADO) & visto) as u64);
            h.rotate_left(5) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        })
    }

    /// Atiende un evento del ratón con la parte del trabajo `m`. Devuelve (hay que redibujar, la
    /// parte que se pidió con un clic en su pestaña).
    pub fn procesar(&mut self, ev: &Evento, m: Modo) -> (bool, Option<Modo>) {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return (false, None),
        };
        self.raton = p;
        let antes = self.foto();
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), Self::condiciones(m));
        let pedido = s.funciones().last().map(|&f| if f == 0 { Modo::Diseno } else { Modo::Programa });
        (pedido.is_some() || antes != self.foto(), pedido)
    }

    /// Lo dibuja con la parte del trabajo `m` elegida y los dos textos de la barra de estado,
    /// cada uno con su color (`None`: tenue). El de la izquierda se corta si pisa al otro.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, m: Modo, izquierda: (&str, Option<Rgb>), derecha: (&str, Option<Rgb>)) {
        // Una vuelta quieta: la pestaña elegida sigue a la parte del trabajo (F2, F3).
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), Self::condiciones(m));
        let a = self.estado;
        let f = &Fuente::PEQUENA;
        let y = a.y + (a.h as i32 - f.alto as i32) / 2;
        let wd = ancho_texto_con(derecha.0, f) as i32;
        let xd = a.right() as i32 - MARGEN_TEXTO - wd;
        let izq = lo_que_entra(izquierda.0, xd - ENTRE_TEXTOS - (a.x + MARGEN_TEXTO));
        let wi = ancho_texto_con(izq, f) as i32;
        let _ = self.d.poner_lugar(fila::IZQUIERDA, lugar(Rect::new(a.x + MARGEN_TEXTO, y, wi as u32, f.alto as u32)));
        let _ = self.d.poner_lugar(fila::DERECHA, lugar(Rect::new(xd, y, wd as u32, f.alto as u32)));
        dibujar_todos_con(s, p, &self.d, &[izq, derecha.0], &Colores([izquierda.1, derecha.1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abajo() -> Abajo<'static> {
        Abajo::nuevo(crate::tests::reserva((0..TENSORES).map(|_| TensorWidget::nuevo()).collect()))
    }

    const PESTANAS: Rect = Rect::new(0, 748, 1280, 24);
    const ESTADO: Rect = Rect::new(0, 772, 1280, 28);

    #[test]
    fn un_clic_en_la_pestana_pide_su_parte() {
        let mut a = abajo();
        a.ubicar(PESTANAS, ESTADO);
        let pr = Abajo::rect_pestana(PESTANAS, Modo::Programa).centro();
        assert_eq!(a.procesar(&Evento::MouseMove(pr), Modo::Diseno), (true, None), "encima: se marca");
        assert_eq!(a.procesar(&Evento::MouseMove(pr), Modo::Diseno), (false, None), "quieto: nada");
        a.procesar(&Evento::MouseClick(pr), Modo::Diseno);
        assert_eq!(a.procesar(&Evento::MouseSuelto(pr), Modo::Diseno).1, Some(Modo::Programa));
        let tr = Abajo::rect_pestana(PESTANAS, Modo::Diseno).centro();
        a.procesar(&Evento::MouseMove(tr), Modo::Programa);
        a.procesar(&Evento::MouseClick(tr), Modo::Programa);
        assert_eq!(a.procesar(&Evento::MouseSuelto(tr), Modo::Programa).1, Some(Modo::Diseno));
        // Afuera no pide nada.
        let afuera = Point2D::new(600, 760);
        a.procesar(&Evento::MouseClick(afuera), Modo::Diseno);
        assert_eq!(a.procesar(&Evento::MouseSuelto(afuera), Modo::Diseno).1, None);
    }

    #[test]
    fn lo_que_entra_no_parte_letras() {
        let t = "Línea más larga que el lugar";
        assert_eq!(lo_que_entra(t, 10_000), t);
        assert_eq!(lo_que_entra(t, 0), "");
        let corto = lo_que_entra(t, ancho_texto_con("Lín", &Fuente::PEQUENA) as i32);
        assert_eq!(corto, "Lín");
    }

    #[test]
    fn se_dibuja_con_la_elegida_y_el_aviso_en_rojo() {
        let mut a = abajo();
        a.ubicar(PESTANAS, ESTADO);
        let (ancho, alto) = (1280u32, 800u32);
        let mut px = std::vec![0u32; (ancho * alto) as usize];
        // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
        let p = Paleta::oscura();
        let color = |c: Rgb| {
            let mut v = [0u32; 1];
            // SAFETY: un píxel, vivo mientras se usa la vista.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), c);
            v[0]
        };
        let largo = std::format!("Un aviso muy largo que no entra entero en la barra de estado{}", " porque sigue".repeat(40));
        let largo = largo.as_str();
        assert!(ancho_texto_con(largo, &Fuente::PEQUENA) > ancho, "no entra");
        a.dibujar(&s, &p, Modo::Programa, (largo, Some(p.destructivo)), ("10 movimientos   mm", None));
        let en = |x: i32, y: i32| px[(y * ancho as i32 + x) as usize];
        // La pestaña de Programa es la elegida: la raya del acento abajo.
        let r = Abajo::rect_pestana(PESTANAS, Modo::Programa);
        assert_eq!(en(r.centro().x, r.bottom() as i32 - 1), color(p.acento));
        let t = Abajo::rect_pestana(PESTANAS, Modo::Diseno);
        assert_ne!(en(t.centro().x, t.bottom() as i32 - 1), color(p.acento));
        // El aviso va en rojo y no llega al texto de la derecha.
        let fila: std::vec::Vec<i32> = (ESTADO.y..ESTADO.bottom() as i32).flat_map(|y| (0..ancho as i32).map(move |x| (x, y))).filter(|&(x, y)| en(x, y) == color(p.destructivo)).map(|(x, _)| x).collect();
        assert!(!fila.is_empty(), "el aviso en rojo");
        let wd = ancho_texto_con("10 movimientos   mm", &Fuente::PEQUENA) as i32;
        assert!(fila.iter().all(|&x| x < ancho as i32 - MARGEN_TEXTO - wd - ENTRE_TEXTOS + 1), "cortado antes del de la derecha");
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&format!("{d}/abajo.png"), &s).ok();
        }
    }
}
