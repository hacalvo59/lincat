//! **El formulario «Nuevo proyecto»**: ubicación (con «Elegir…»), nombre, tipo (binario o
//! librería) y, si la ubicación es un workspace de Cargo, agregarlo a sus miembros.
//!
//! El formulario solo junta los datos; crear la carpeta y los archivos lo hace la app
//! ([`crate::App`]), y escribir en el workspace, [`agregar_miembro`].
//!
//! Es del catálogo: una tabla con el fondo (un panel), el cangrejo (una vista), el título, los
//! nombres de cada parte, la ubicación y el nombre (campos de una línea: lo escrito vive en sus
//! tensores), «Elegir…» (un botón con la carpeta), el tipo (una desplegable), el workspace (una
//! casilla, si la ubicación lo es), lo que está mal (en rojo) y Cancelar y Crear. Los tensores
//! los da la reserva de `main`.

use bus::Evento;
use kernel::{self as k, Ruta};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{aviso, capa, icono, variante, widget};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::tensor::{c0, estado};
#[cfg(test)]
use rustgraph_logica::tensor::{cn, Dir};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionNuevo {
    /// Elegir la ubicación con el diálogo de carpetas.
    Elegir,
    Crear,
    Cancelar,
}

/// Las filas de la tabla.
pub mod fila {
    pub const FONDO: u8 = 0;
    pub const LOGO: u8 = 1;
    pub const TITULO: u8 = 2;
    pub const NOMBRE_UBICACION: u8 = 3;
    pub const UBICACION: u8 = 4;
    pub const ELEGIR: u8 = 5;
    pub const NOMBRE_NOMBRE: u8 = 6;
    pub const NOMBRE: u8 = 7;
    pub const NOMBRE_TIPO: u8 = 8;
    pub const TIPO: u8 = 9;
    pub const WORKSPACE: u8 = 10;
    pub const ERROR: u8 = 11;
    pub const CANCELAR: u8 = 12;
    pub const CREAR: u8 = 13;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 14;

static FUNCIONES: [&str; 5] = ["elegir", "crear", "cancelar", "tipo", "workspace"];
static CONDICIONES: [&str; 2] = ["workspace", "error"];
static TEXTOS: [&str; 1] = ["error"];

/// Las dos opciones del tipo.
const TIPOS: [&str; 2] = ["Binario: un programa (src/main.rs)", "Librería: para usar desde otros (src/lib.rs)"];

/// El nombre más largo que se acepta.
pub const MAX_NOMBRE: usize = 64;

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.agregar(widget::ETIQUETA, "Nuevo proyecto", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, "UBICACIÓN (WORKSPACE)", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::LINEA, "La carpeta donde crearlo", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "crear"));
    declarar(r.agregar(widget::BOTON, "Elegir…", CERO, "elegir"));
    declarar(r.icono(icono::CARPETA));
    declarar(r.agregar(widget::ETIQUETA, "NOMBRE DEL PROYECTO", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::LINEA, "mi_proyecto", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "crear"));
    declarar(r.agregar(widget::ETIQUETA, "TIPO", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::DESPLEGABLE, "Tipo", CERO, "tipo"));
    declarar(r.agregar(widget::CASILLA, "Agregarlo a los miembros del workspace (members de Cargo.toml)", CERO, "workspace"));
    declarar(r.ver("workspace"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("error"));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Crear", CERO, "crear"));
    declarar(r.variante(variante::SUGERIDO));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da el formulario al dibujar: las opciones del tipo, el rojo del error y el cangrejo.
struct DelFormulario {
    rojo: Rgb,
}

impl Renglones for DelFormulario {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e == fila::TIPO { TIPOS.get(k).copied().unwrap_or("") } else { "" }
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (e == fila::ERROR).then_some(self.rojo)
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        if e == fila::LOGO {
            s.fill_rect(r, p.vista);
            Icono::Cangrejo.dibujar(s, r.x, r.y, r.w.min(r.h), p.acento);
        }
    }
}

pub struct FormNuevo<'a> {
    pub abierta: bool,
    pub ubicacion: Ruta,
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    pub libreria: bool,
    /// `None`: la ubicación no es un workspace; `Some(si)`: lo es, y si se agrega a sus miembros.
    pub workspace: Option<bool>,
    /// Lo que está mal (se muestra en el formulario).
    pub error: &'static str,
    raton: Point2D,
    /// El formulario, donde se ubicó la última vez.
    area: Option<Rect>,
}

impl<'a> FormNuevo<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el formulario «Nuevo proyecto» no se pudo cargar: {t}")
            }
        };
        let _ = d.encender(fila::LOGO, capa::BORDE, false);
        let _ = d.poner_cuantos(fila::TIPO, TIPOS.len(), Some(0));
        // En la ubicación se escribe una ruta: la «/» vale.
        let mut c = d.linea(fila::UBICACION).unwrap_or_else(CampoLinea::nuevo);
        c.con_barra = true;
        let _ = d.poner_linea(fila::UBICACION, &c);
        FormNuevo { abierta: false, ubicacion: Ruta::vacia(), d, libreria: false, workspace: None, error: "", raton: Point2D::new(0, 0), area: None }
    }

    /// Abre el formulario en la ubicación `ubicacion`.
    pub fn abrir(&mut self, ubicacion: &[u8]) {
        self.abierta = true;
        self.error = "";
        self.libreria = false;
        let _ = self.d.poner_cuantos(fila::TIPO, TIPOS.len(), Some(0));
        self.poner_nombre("mi_proyecto");
        let _ = self.d.enfocar(fila::NOMBRE);
        self.fijar_ubicacion(ubicacion);
    }

    /// Cambia la ubicación (también la que se ve) y mira si es un workspace.
    pub fn fijar_ubicacion(&mut self, ubicacion: &[u8]) {
        if let Ok(r) = Ruta::de(ubicacion) {
            self.ubicacion = r;
        }
        let _ = self.d.poner_texto(fila::UBICACION, core::str::from_utf8(self.ubicacion.como_bytes()).unwrap_or(""));
        self.mirar_workspace();
    }

    /// ¿La ubicación es un workspace? Se ofrece agregarlo, marcado.
    fn mirar_workspace(&mut self) {
        self.workspace = es_workspace(&self.ubicacion).then_some(true);
        let _ = self.d.poner_valor(fila::WORKSPACE, q(1));
    }

    /// Lo escrito en el nombre.
    pub fn nombre(&self) -> CampoLinea {
        self.d.linea(fila::NOMBRE).unwrap_or_else(CampoLinea::nuevo)
    }

    /// Pone el nombre (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_nombre(&mut self, texto: &str) -> bool {
        self.d.poner_texto(fila::NOMBRE, texto).is_ok()
    }

    /// El nombre, si es válido (letras, números, _ o -; sin empezar con número; hasta 64):
    /// sus bytes y cuántos son.
    pub fn nombre_valido(&self) -> Option<([u8; MAX_NOMBRE], usize)> {
        let c = self.nombre();
        let n = c.texto().trim();
        let ok = !n.is_empty() && n.len() <= MAX_NOMBRE && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') && !n.as_bytes()[0].is_ascii_digit();
        ok.then(|| {
            let mut b = [0u8; MAX_NOMBRE];
            b[..n.len()].copy_from_slice(n.as_bytes());
            (b, n.len())
        })
    }

    // ── Geometría ────────────────────────────────────────────────────

    /// El formulario centrado en `pantalla`.
    pub fn rect_en(pantalla: Rect) -> Rect {
        let (w, h) = (pantalla.w.saturating_sub(60).min(640), 420u32.min(pantalla.h.saturating_sub(40)));
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + (pantalla.h - h) as i32 / 2, w, h)
    }

    /// El lugar de la fila `e` en el formulario `a`.
    pub fn rect_de(a: Rect, e: u8) -> Rect {
        let (x, w) = (a.x + 24, a.w.saturating_sub(48));
        let abajo = a.bottom() as i32;
        match e {
            fila::FONDO => a,
            fila::LOGO => Rect::new(a.x + 22, a.y + 16, 34, 34),
            fila::TITULO => Rect::new(a.x + 66, a.y + 22, w.saturating_sub(60), 24),
            fila::NOMBRE_UBICACION => Rect::new(x, a.y + 66, w, 16),
            fila::UBICACION => Rect::new(x, a.y + 84, w.saturating_sub(122), ALTO_CAMPO),
            fila::ELEGIR => Rect::new(a.right() as i32 - 24 - 110, a.y + 84, 110, ALTO_CAMPO),
            fila::NOMBRE_NOMBRE => Rect::new(x, a.y + 144, w, 16),
            fila::NOMBRE => Rect::new(x, a.y + 162, w, ALTO_CAMPO),
            fila::NOMBRE_TIPO => Rect::new(x, a.y + 220, w, 16),
            fila::TIPO => Rect::new(x, a.y + 238, w, 34),
            fila::WORKSPACE => Rect::new(x, a.y + 290, w, 26),
            fila::ERROR => Rect::new(x, abajo - 90, w, 18),
            fila::CANCELAR => Rect::new(a.right() as i32 - 24 - 230, abajo - 56, 110, 36),
            _ => Rect::new(a.right() as i32 - 24 - 110, abajo - 56, 110, 36),
        }
    }

    /// Ubica cada fila en el formulario centrado en `pantalla`. Solo si cambió.
    fn ubicar(&mut self, pantalla: Rect) {
        let a = Self::rect_en(pantalla);
        if self.area == Some(a) {
            return;
        }
        self.area = Some(a);
        for e in 0..TENSORES as u8 {
            let _ = self.d.poner_lugar(e, lugar(Self::rect_de(a, e)));
        }
    }

    fn bits(&self) -> u128 {
        (self.workspace.is_some() as u128) | ((!self.error.is_empty()) as u128) << 1
    }

    /// ¿Está abierta la lista del tipo? (las teclas son de ella: Esc la cierra).
    fn lista_abierta(&self) -> bool {
        self.d.tensor(fila::TIPO).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0)
    }

    /// La opción `k` del tipo con la lista abierta (para las pruebas).
    #[cfg(test)]
    pub fn opcion_tipo(&self, k: usize) -> Option<Rect> {
        let t = self.d.tensor(fila::TIPO).filter(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0)?;
        let [x, y, w, _] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        Some(Rect::new(x as i32, y as i32 + 6 + 30 * k as i32, w as u32, 30))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Un evento con el formulario abierto (es modal). `teclado` es el de la app.
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado) -> Option<AccionNuevo> {
        self.ubicar(pantalla);
        if let Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) = *ev {
            self.raton = p;
        }
        // Esc cierra la lista del tipo si está abierta; si no, cancela.
        if matches!(ev, Evento::TeclaPresionada(codigo::ESC)) && !self.lista_abierta() {
            return Some(AccionNuevo::Cancelar);
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton).con_teclado(*teclado), self.bits());
        let tomado = s.tomado;
        // Escribir (una tecla que tomó un campo, no Enter) borra lo que estaba mal.
        if tomado && matches!(*ev, Evento::TeclaPresionada(k) if k != codigo::ENTER && k != codigo::KP_ENTER) {
            self.error = "";
        }
        let mut pedido = None;
        for &f in s.funciones() {
            match f {
                0 => pedido = Some(AccionNuevo::Elegir),
                1 => pedido = self.crear(),
                2 => pedido = Some(AccionNuevo::Cancelar),
                3 => self.libreria = self.d.valor(fila::TIPO).is_some_and(|v| v.piso() == 1),
                4 => self.workspace = self.workspace.map(|_| self.d.valor(fila::WORKSPACE).is_some_and(|v| v.piso() != 0)),
                _ => {}
            }
        }
        // Lo escrito en la ubicación es la ubicación.
        if self.d.tomar_cambios(fila::UBICACION) != 0 {
            let c = self.d.linea(fila::UBICACION).unwrap_or_else(CampoLinea::nuevo);
            if let Ok(r) = Ruta::de(c.texto().trim().as_bytes()) {
                if r.como_bytes() != self.ubicacion.como_bytes() {
                    self.ubicacion = r;
                    self.mirar_workspace();
                }
            }
        }
        if pedido.is_some() {
            return pedido;
        }
        // Enter sin nada con el foco crea.
        if !tomado && matches!(ev, Evento::TeclaPresionada(codigo::ENTER | codigo::KP_ENTER)) {
            return self.crear();
        }
        None
    }

    fn crear(&mut self) -> Option<AccionNuevo> {
        if self.nombre_valido().is_none() {
            self.error = "Nombre inválido: letras, números, _ o -, sin empezar con número";
            let _ = self.d.enfocar(fila::NOMBRE);
            return None;
        }
        Some(AccionNuevo::Crear)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect) {
        self.ubicar(pantalla);
        let b = self.bits();
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), b);
        dibujar_todos_con(s, p, &self.d, &[self.error], &DelFormulario { rojo: p.destructivo });
    }
}

/// ¿La carpeta es un workspace de Cargo? (su `Cargo.toml` tiene una sección `[workspace]`).
pub fn es_workspace(carpeta: &Ruta) -> bool {
    let mut r = carpeta.clone();
    if r.unir(b"Cargo.toml").is_err() {
        return false;
    }
    let mut buf = [0u8; 64 * 1024];
    match k::leer_archivo(r.con_cero(), &mut buf) {
        Ok(n) => buf[..n].split(|&c| c == b'\n').any(|l| l.trim_ascii() == b"[workspace]"),
        Err(_) => false,
    }
}

/// Agrega `nombre` a los miembros del workspace de `carpeta` (en `members = [ … ]`; si no hay
/// `members`, la crea debajo de `[workspace]`). Escribe por un archivo aparte que se renombra.
pub fn agregar_miembro(carpeta: &Ruta, nombre: &str) -> k::Res<()> {
    let mut ruta = carpeta.clone();
    ruta.unir(b"Cargo.toml")?;
    let mut viejo = [0u8; 64 * 1024];
    let n = k::leer_archivo(ruta.con_cero(), &mut viejo)?;
    let viejo = &viejo[..n];
    let mut nuevo = [0u8; 64 * 1024 + 128];
    let mut m = 0;
    let mut poner = |b: &[u8], nuevo: &mut [u8]| -> k::Res<()> {
        if m + b.len() > nuevo.len() {
            return Err(k::Errno(27));
        }
        nuevo[m..m + b.len()].copy_from_slice(b);
        m += b.len();
        Ok(())
    };
    let comillas = |n: &str, nuevo: &mut [u8], poner: &mut dyn FnMut(&[u8], &mut [u8]) -> k::Res<()>| -> k::Res<()> {
        poner(b"\"", nuevo)?;
        poner(n.as_bytes(), nuevo)?;
        poner(b"\"", nuevo)
    };
    // ¿Dónde está `members = [`? Se agrega antes del `]` que la cierra.
    let busca = |hay: &[u8], aguja: &[u8]| hay.windows(aguja.len()).position(|w| w == aguja);
    let seccion = busca(viejo, b"[workspace]").ok_or(k::Errno(k::ENOENT))?;
    let members = busca(&viejo[seccion..], b"members").map(|i| seccion + i);
    match members.and_then(|i| busca(&viejo[i..], b"]").map(|c| (i, i + c))) {
        Some((i, cierre)) => {
            // ¿Lista vacía? (solo espacios entre `[` y `]`).
            let abre = busca(&viejo[i..cierre], b"[").map_or(cierre, |a| i + a + 1);
            let vacia = viejo[abre..cierre].iter().all(|c| c.is_ascii_whitespace());
            // Sin la coma que ya hubiera al final.
            let mut fin = cierre;
            while fin > abre && viejo[fin - 1].is_ascii_whitespace() {
                fin -= 1;
            }
            let coma = fin > abre && viejo[fin - 1] == b',';
            poner(&viejo[..fin], &mut nuevo)?;
            if !vacia && !coma {
                poner(b",", &mut nuevo)?;
            }
            if !vacia {
                poner(b" ", &mut nuevo)?;
            }
            comillas(nombre, &mut nuevo, &mut poner)?;
            poner(&viejo[cierre..], &mut nuevo)?;
        }
        None => {
            let fin_linea = seccion + busca(&viejo[seccion..], b"\n").map_or(viejo.len() - seccion, |x| x + 1);
            poner(&viejo[..fin_linea], &mut nuevo)?;
            if !viejo[..fin_linea].ends_with(b"\n") {
                poner(b"\n", &mut nuevo)?;
            }
            poner(b"members = [", &mut nuevo)?;
            comillas(nombre, &mut nuevo, &mut poner)?;
            poner(b"]\n", &mut nuevo)?;
            poner(&viejo[fin_linea..], &mut nuevo)?;
        }
    }
    let mut aparte = ruta.clone();
    aparte.agregar(b".guardando")?;
    let fd = k::crear(aparte.con_cero(), 0o644)?;
    let r = k::escribir_todo(fd, &nuevo[..m]);
    k::close(fd)?;
    r?;
    k::renombrar(aparte.con_cero(), ruta.con_cero())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_teclado::Distribucion;

    pub(crate) fn form() -> FormNuevo<'static> {
        FormNuevo::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    #[test]
    fn el_nombre_se_escribe_y_enter_crea_si_vale() {
        let mut f = form();
        let t = Teclado::nuevo(Distribucion::Us);
        let pantalla = Rect::new(0, 0, 1280, 760);
        f.abrir(b"/tmp");
        assert_eq!(f.nombre().texto(), "mi_proyecto");
        let tecla = |f: &mut FormNuevo, k: u32| f.procesar(&Evento::TeclaPresionada(k), pantalla, &t);
        // Retroceso borra; «2» lo deja bien.
        tecla(&mut f, codigo::RETROCESO);
        assert_eq!(f.nombre().texto(), "mi_proyect");
        assert_eq!(tecla(&mut f, codigo::ENTER), Some(AccionNuevo::Crear));
        assert_eq!(&f.nombre_valido().map(|(b, n)| b[..n].to_vec()).unwrap()[..], b"mi_proyect");
        // Con un punto no vale: Enter dice el error y escribir lo borra.
        tecla(&mut f, 52);
        assert_eq!(tecla(&mut f, codigo::ENTER), None);
        assert!(!f.error.is_empty());
        tecla(&mut f, codigo::RETROCESO);
        assert!(f.error.is_empty());
        // Tab le pasa el foco a lo que sigue: la tecla ya no escribe; un clic se lo devuelve.
        tecla(&mut f, codigo::TAB);
        tecla(&mut f, 30);
        assert_eq!(f.nombre().texto(), "mi_proyect");
        let n = FormNuevo::rect_de(FormNuevo::rect_en(pantalla), fila::NOMBRE).centro();
        f.procesar(&Evento::MouseClick(n), pantalla, &t);
        f.procesar(&Evento::MouseSuelto(n), pantalla, &t);
        tecla(&mut f, codigo::FIN);
        tecla(&mut f, 30);
        assert_eq!(f.nombre().texto(), "mi_proyecta");
        // Esc cancela.
        assert_eq!(tecla(&mut f, codigo::ESC), Some(AccionNuevo::Cancelar));
    }

    /// El tipo se elige de la lista (Esc la cierra sin cancelar), «Elegir…» pide la carpeta y
    /// escribir la ubicación la cambia.
    #[test]
    fn el_tipo_de_la_lista_y_la_ubicacion_escrita() {
        let mut f = form();
        let t = Teclado::nuevo(Distribucion::Us);
        let pantalla = Rect::new(0, 0, 1280, 760);
        let a = FormNuevo::rect_en(pantalla);
        f.abrir(b"/tmp");
        let clic = |f: &mut FormNuevo, p: Point2D| {
            let m = f.procesar(&Evento::MouseMove(p), pantalla, &t);
            let c = f.procesar(&Evento::MouseClick(p), pantalla, &t);
            let s = f.procesar(&Evento::MouseSuelto(p), pantalla, &t);
            m.or(c).or(s)
        };
        let cabeza = FormNuevo::rect_de(a, fila::TIPO).centro();
        clic(&mut f, cabeza);
        assert!(f.opcion_tipo(1).is_some(), "la lista abierta");
        assert_eq!(f.procesar(&Evento::TeclaPresionada(codigo::ESC), pantalla, &t), None, "Esc cierra la lista");
        assert!(f.opcion_tipo(1).is_none() && f.abierta);
        clic(&mut f, cabeza);
        let o = f.opcion_tipo(1).unwrap();
        clic(&mut f, Point2D::new(o.x + 20, o.y + 15));
        assert!(f.libreria);
        assert_eq!(clic(&mut f, FormNuevo::rect_de(a, fila::ELEGIR).centro()), Some(AccionNuevo::Elegir));
        assert_eq!(clic(&mut f, FormNuevo::rect_de(a, fila::CANCELAR).centro()), Some(AccionNuevo::Cancelar));
        // Escribir en la ubicación (con la «/», que en el nombre no va): al final, «/x».
        clic(&mut f, FormNuevo::rect_de(a, fila::UBICACION).centro());
        f.procesar(&Evento::TeclaPresionada(codigo::FIN), pantalla, &t);
        for k in [53, 45] {
            f.procesar(&Evento::TeclaPresionada(k), pantalla, &t);
        }
        assert_eq!(f.ubicacion.como_bytes(), b"/tmp/x");
    }

    /// El formulario con la lista del tipo abierta y el error en rojo (guarda su imagen con
    /// CAPTURAS).
    #[test]
    fn se_dibuja_con_la_lista_y_el_error() {
        let mut f = form();
        let t = Teclado::nuevo(Distribucion::Us);
        let pantalla = Rect::new(0, 0, 800, 520);
        f.abrir(b"/home/usuario/proyectos");
        f.poner_nombre("1malo");
        f.procesar(&Evento::TeclaPresionada(codigo::ENTER), pantalla, &t);
        assert!(!f.error.is_empty());
        let mut px = std::vec![0u32; 800 * 520];
        // SAFETY: el buffer mide 800 × 520 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 800, 520, 800, 16, 8, 0) };
        let p = Paleta::oscura();
        f.dibujar(&s, &p, pantalla);
        let e = FormNuevo::rect_de(FormNuevo::rect_en(pantalla), fila::ERROR);
        let mut v = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), p.destructivo);
        assert!((e.y..e.y + 18).any(|y| (e.x..e.x + 200).any(|x| px[(y * 800 + x) as usize] == v[0])), "el error en rojo");
        let cabeza = FormNuevo::rect_de(FormNuevo::rect_en(pantalla), fila::TIPO).centro();
        f.procesar(&Evento::MouseMove(cabeza), pantalla, &t);
        f.procesar(&Evento::MouseClick(cabeza), pantalla, &t);
        f.procesar(&Evento::MouseSuelto(cabeza), pantalla, &t);
        f.dibujar(&s, &p, pantalla);
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&std::format!("{d}/nuevo-proyecto-ide.png"), &s).ok();
        }
    }
}
