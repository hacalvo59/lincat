//! La pantalla de inicio: la tarjeta con el logo y los datos de la empresa y, al pie, la versión
//! y qué hacer para seguir. Dura unos segundos o hasta una tecla o un clic (lo decide la app).
//!
//! ```text
//!  ╭──────────────────────────────╮
//!  │          [  logo  ]          │
//!  │         Mi empresa           │
//!  │      Calle 123 · Ciudad      │
//!  │  ──────────────────────────  │
//!  │ CAM 0.1 · hecho con RustGraph│
//!  │ Pulsá una tecla o hacé clic… │
//!  ╰──────────────────────────────╯
//! ```
//!
//! Es del catálogo: una tabla con la tarjeta, el lugar del logo (una vista: el logo, o la
//! inicial de la empresa si no hay, lo dibuja la app), el nombre, las tres líneas de los datos,
//! la raya y las dos líneas del pie. El módulo ubica cada fila centrada (la capa 0); una línea
//! de datos vacía no ocupa lugar.

use crate::Logo;
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Las filas de la tabla.
mod fila {
    pub const TARJETA: u8 = 0;
    pub const LOGO: u8 = 1;
    pub const NOMBRE: u8 = 2;
    /// Las tres líneas de los datos (dirección, teléfono, correo).
    pub const DATO: u8 = 3;
    pub const RAYA: u8 = 6;
    pub const VERSION: u8 = 7;
    pub const SEGUIR: u8 = 8;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 9;

/// Los textos que da la app.
static TEXTOS: [&str; 5] = ["nombre", "dato0", "dato1", "dato2", "version"];

const SEGUIR: &str = "Pulsá una tecla o hacé clic para continuar";

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (el módulo la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de(TEXTOS[0]));
    declarar(r.variante(variante::NEGRITA));
    let mut k = 0;
    while k < 3 {
        // Con la letra normal y el color tenue (lo da la app).
        declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
        declarar(r.titulo_de(TEXTOS[1 + k]));
        k += 1;
    }
    declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de(TEXTOS[4]));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, SEGUIR, CERO, ""));
    declarar(r.variante(variante::TENUE));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da la app al dibujar: el logo (o la inicial) y el color de los datos (tenue, con la
/// letra normal de la etiqueta).
struct DibujoInicio<'l> {
    logo: Option<&'l Logo<'l>>,
    inicial: char,
    tenue: Rgb,
}

impl Renglones for DibujoInicio<'_> {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (fila::DATO..fila::DATO + 3).contains(&e).then_some(self.tenue)
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        match self.logo {
            Some(l) => {
                rustgraph_imagen::dibujar_ajustada(s, l.pixeles, l.ancho, l.alto, r);
            }
            None => {
                // Sin logo: un cuadrado del acento con la inicial de la empresa.
                let centro = r.centro().x;
                s.fill_rounded_rect(Rect::new(centro - 60, r.y + 10, 120, 120), 24, p.acento);
                let mut b = [0u8; 4];
                let t = self.inicial.encode_utf8(&mut b);
                let f = Fuente::TITULO.con_alto(64).negrita();
                let w = ancho_texto_con(t, &f) as i32;
                dibujar_texto_con(s, centro - w / 2, r.y + 36, t, &f, p.sobre_acento);
            }
        }
    }
}

pub struct Inicio<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
}

impl<'a> Inicio<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => Self { d },
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la pantalla de inicio del CAM no se pudo cargar: {t}")
            }
        }
    }

    /// La tarjeta, centrada en la pantalla de `ancho` × `alto`.
    pub fn tarjeta(ancho: u32, alto: u32) -> Rect {
        let (w, h) = (ancho.min(720).saturating_sub(40), alto.min(460).saturating_sub(40));
        Rect::new((ancho - w) as i32 / 2, (alto - h) as i32 / 2, w, h)
    }

    /// Pone la etiqueta `e` centrada en `centro`, arriba en `y`, del ancho de `texto`.
    fn centrar(&mut self, e: u8, centro: i32, y: i32, texto: &str, f: &Fuente) {
        let w = ancho_texto_con(texto, f) as i32;
        let _ = self.d.poner_lugar(e, lugar(Rect::new(centro - w / 2, y, w as u32, f.alto as u32)));
    }

    /// Lo ubica y lo dibuja: el logo (o la `inicial` si no hay), el nombre de la empresa, sus
    /// tres datos (los vacíos no ocupan lugar) y la `version` al pie.
    #[allow(clippy::too_many_arguments)]
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, ancho: u32, alto: u32, logo: Option<&Logo>, nombre: &str, datos: [&str; 3], version: &str) {
        let t = Self::tarjeta(ancho, alto);
        let centro = t.centro().x;
        let _ = self.d.poner_lugar(fila::TARJETA, lugar(t));
        let mut y = t.y + 28;
        let _ = self.d.poner_lugar(fila::LOGO, lugar(Rect::new(centro - 150, y, 300, 140)));
        y += 160;
        self.centrar(fila::NOMBRE, centro, y, nombre, &Fuente::NEGRITA);
        y += 40;
        for (k, dato) in datos.iter().enumerate() {
            self.centrar(fila::DATO + k as u8, centro, y, dato, &Fuente::NORMAL);
            if !dato.is_empty() {
                y += 26;
            }
        }
        let pie = t.bottom() as i32 - 56;
        // La raya va en el medio de su lugar, 6 píxeles adentro de cada punta.
        let _ = self.d.poner_lugar(fila::RAYA, lugar(Rect::new(t.x + 18, pie - 13, t.w.saturating_sub(36), 2)));
        self.centrar(fila::VERSION, centro, pie, version, &Fuente::PEQUENA);
        self.centrar(fila::SEGUIR, centro, pie + 20, SEGUIR, &Fuente::PEQUENA);
        let inicial = nombre.chars().next().unwrap_or('C');
        let dib = DibujoInicio { logo, inicial, tenue: p.texto_tenue };
        dibujar_todos_con(s, p, &self.d, &[nombre, datos[0], datos[1], datos[2], version], &dib);
    }

    /// Dónde quedó la fila `e` (pruebas).
    #[cfg(test)]
    fn rect(&self, e: u8) -> Rect {
        let [x, y, w, h] = self.d.lugar(e).unwrap();
        Rect::new(x as i32, y as i32, w as u32, h as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inicio() -> Inicio<'static> {
        Inicio::nuevo(crate::tests::reserva((0..TENSORES).map(|_| TensorWidget::nuevo()).collect()))
    }

    fn color(c: Rgb) -> u32 {
        let mut v = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), c);
        v[0]
    }

    #[test]
    fn la_tarjeta_centrada_con_sus_datos_y_la_inicial() {
        let mut a = inicio();
        let (ancho, alto) = (1280u32, 800u32);
        let mut px = std::vec![0u32; (ancho * alto) as usize];
        // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
        let p = Paleta::oscura();
        s.clear(p.escritorio);
        a.dibujar(&s, &p, ancho, alto, None, "Mi empresa", ["", "Tel. 555-0100", "correo@ejemplo"], "CAM 0.1 · hecho con RustGraph");
        let t = Inicio::tarjeta(ancho, alto);
        assert_eq!((t.centro().x, t.centro().y), (640, 400), "centrada");
        // La dirección vacía no ocupa lugar: el teléfono va donde iría ella.
        let (nombre, tel, correo) = (a.rect(fila::NOMBRE), a.rect(fila::DATO + 1), a.rect(fila::DATO + 2));
        assert_eq!((tel.y, correo.y), (nombre.y + 40, nombre.y + 66));
        // Todo centrado en la tarjeta y adentro de ella.
        for e in [fila::NOMBRE, fila::DATO + 1, fila::DATO + 2, fila::VERSION, fila::SEGUIR] {
            let r = a.rect(e);
            assert!((r.centro().x - 640).abs() <= 1, "fila {e} centrada");
            assert!(r.y > t.y && r.bottom() < t.bottom(), "fila {e} adentro");
        }
        // Sin logo, la inicial sobre el cuadrado del acento.
        let l = a.rect(fila::LOGO);
        assert_eq!(px[((l.y + 14) * ancho as i32 + l.centro().x) as usize], color(p.acento));
        // La raya acostada, del color del borde, a lo ancho de la tarjeta.
        let r = a.rect(fila::RAYA);
        let y = r.y + 1;
        assert!((t.x + 24..t.right() as i32 - 24).all(|x| px[(y * ancho as i32 + x) as usize] == color(p.borde())));
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&format!("{d}/inicio.png"), &s).ok();
        }
    }
}
