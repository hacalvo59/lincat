//! **La ventana «Capas del proceso»**: edita una COPIA de la lista de capas
//! (`cam_biblioteca::capas::ListaCapas`). Una fila por capa del proceso, en el orden del proceso:
//! la capa del dibujo, la operación, la profundidad y, si el taller la asigna, la herramienta del
//! setup y su compensación. A la izquierda, el bloque, la cara, el cambio de herramienta y cuánto
//! pasa lo pasante. «Generar» la devuelve a la app; «Cancelar» la descarta. Cada control cambia
//! solo su dato. Solo pantalla: el modelo y sus reglas están en la biblioteca.
//!
//! Es una tabla del catálogo: el fondo, los títulos, los seis botones (los que no tienen sentido
//! se apagan), la lista de las capas (sus filas las da la ventana), los doce controles (campos
//! de una línea y listas desplegables, con su nombre al lado; las capas del dibujo y las
//! herramientas del taller son opciones de la app) y el pie (qué hace la capa, o el error).

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca, MAX_HERRAMIENTAS};
use cam_biblioteca::capas::{Cambio, Compensa, FilaCapa, ListaCapas, Operacion};
use cam_biblioteca::lista::ListaFija;
use cam_biblioteca::proceso::{InfoCapa, MAX_CAPAS};
use rustgraph_catalogo::{aviso, variante, widget};
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Las caras, en el orden de `maya::cara` (el índice es la cara).
const CARA_UI: &[&str] = &["Abajo", "Izquierda", "Frente", "Derecha", "Fondo", "Arriba"];
const CAMBIO_UI: &[&str] = &["Automático (T M6)", "A mano (M0)"];
const OPERACION_UI: &[&str] = &["Contorno", "Vaciado", "Perforado", "Grabado"];
const PROF_UI: &[&str] = &["Pasante", "Fija"];
const COMPENSA_UI: &[&str] = &["Sin compensación", "Izquierda (G41)", "Derecha (G42)"];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    Largo,
    Ancho,
    Espesor,
    Cara,
    Cambio,
    Sobrepasada,
    Capa,
    Operacion,
    Profundidad,
    ProfValor,
    Herramienta,
    Compensa,
}

const CONTROLES: [Control; 12] = [
    Control::Largo,
    Control::Ancho,
    Control::Espesor,
    Control::Cara,
    Control::Cambio,
    Control::Sobrepasada,
    Control::Capa,
    Control::Operacion,
    Control::Profundidad,
    Control::ProfValor,
    Control::Herramienta,
    Control::Compensa,
];

impl Control {
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::Largo => "Largo (mm)",
            Control::Ancho => "Ancho (mm)",
            Control::Espesor => "Espesor (mm)",
            Control::Cara => "Cara",
            Control::Cambio => "Cambio",
            Control::Sobrepasada => "Sobrepasada (mm)",
            Control::Capa => "Capa",
            Control::Operacion => "Operación",
            Control::Profundidad => "Profundidad",
            Control::ProfValor => "mm",
            Control::Herramienta => "Herramienta",
            Control::Compensa => "Compensación",
        }
    }

    /// ¿Es un campo de texto? (Los demás son listas desplegables.)
    const fn es_campo(self) -> bool {
        matches!(self, Control::Largo | Control::Ancho | Control::Espesor | Control::Sobrepasada | Control::ProfValor)
    }

    /// Las opciones de la lista desplegable (vacío: un campo, o las opciones son de la app).
    const fn opciones(self) -> &'static [&'static str] {
        match self {
            Control::Cara => CARA_UI,
            Control::Cambio => CAMBIO_UI,
            Control::Operacion => OPERACION_UI,
            Control::Profundidad => PROF_UI,
            Control::Compensa => COMPENSA_UI,
            _ => &[],
        }
    }

    /// La función que corre al elegir otra opción ("" en los campos: se miran sus cambios).
    const fn funcion(self) -> &'static str {
        match self {
            Control::Cara => "cara",
            Control::Cambio => "cambio",
            Control::Capa => "capa",
            Control::Operacion => "operacion",
            Control::Profundidad => "profundidad",
            Control::Herramienta => "herramienta",
            Control::Compensa => "compensa",
            _ => "",
        }
    }

    /// La condición sin la cual no se ve ("" = siempre).
    const fn ver(self) -> &'static str {
        match self {
            Control::Capa | Control::Operacion | Control::Profundidad | Control::Herramienta => "hay",
            Control::ProfValor => "fija",
            // La compensación, solo en los contornos con herramienta del setup.
            Control::Compensa => "compensa",
            _ => "",
        }
    }

    const fn de_fila(self) -> bool {
        matches!(self, Control::Capa | Control::Operacion | Control::Profundidad | Control::ProfValor | Control::Herramienta | Control::Compensa)
    }

    /// La fila del control en la tabla y la de su nombre.
    const fn fila(self) -> u8 {
        fila::CONTROLES + self as u8
    }
    const fn fila_nombre(self) -> u8 {
        fila::NOMBRES + self as u8
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Boton {
    Cancelar,
    Generar,
    Nueva,
    Subir,
    Bajar,
    Quitar,
}

impl Boton {
    const TODOS: [Boton; 6] = [Boton::Cancelar, Boton::Generar, Boton::Nueva, Boton::Subir, Boton::Bajar, Boton::Quitar];

    const fn fila(self) -> u8 {
        fila::BOTONES + self as u8
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaCapas {
    /// Generar con `VentanaCapas::lista`.
    Generar,
    Cancelar,
}

const ALTO_FILA: i32 = 42;
const ALTO_LISTA: i32 = 210;
const ANCHO_IZQ: i32 = 340;

/// Las filas de la tabla.
mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    /// «Bloque y máquina» y «Capas, en el orden del proceso».
    pub const SUBTITULOS: u8 = 2;
    /// Cancelar, Generar, Nueva, Subir, Bajar, Quitar.
    pub const BOTONES: u8 = 4;
    pub const LISTA: u8 = 10;
    /// Los doce controles, en el orden de `CONTROLES`.
    pub const CONTROLES: u8 = 11;
    /// Sus nombres, en el mismo orden.
    pub const NOMBRES: u8 = 23;
    pub const PIE: u8 = 35;
    pub const ERROR: u8 = 36;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = 37;
const N: usize = CAMPOS;
/// Las opciones de las listas desplegables de la tabla (las de la capa y la herramienta son de
/// la app).
const O: usize = CARA_UI.len() + CAMBIO_UI.len() + OPERACION_UI.len() + PROF_UI.len() + COMPENSA_UI.len();

const FUNCIONES: [&str; 15] = ["cancelar", "generar", "nueva", "subir", "bajar", "quitar", "elegir", "siguiente", "cara", "cambio", "capa", "operacion", "profundidad", "herramienta", "compensa"];
const CONDICIONES: [&str; 6] = ["hay", "fija", "compensa", "sin_error", "hay_error", "puede_generar"];
const TEXTOS: [&str; 3] = ["titulo", "pie", "error"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Donde se declara todo (en marcha, el lugar de verdad lo pone `ubicar`).
const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

/// La tabla de la ventana.
static TABLA: Relaciones<N, O> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([Q64(0), Q64(0), q(1100), q(680)]), ""));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("titulo"));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, "Bloque y máquina", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, "Capas, en el orden del proceso", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Generar desde los cubos", CERO, "generar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.si("puede_generar"));
    declarar(r.agregar(widget::BOTON, "Nueva", CERO, "nueva"));
    declarar(r.agregar(widget::BOTON, "Subir", CERO, "subir"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Bajar", CERO, "bajar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Quitar", CERO, "quitar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::LISTA, "", Lugar::En([Q64(0), Q64(0), q(700), q(210)]), "elegir"));
    let mut i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        if c.es_campo() {
            declarar(r.agregar(widget::LINEA, "", CERO, ""));
            declarar(r.al(aviso::ACEPTAR, "siguiente"));
        } else {
            declarar(r.agregar(widget::DESPLEGABLE, c.etiqueta(), CERO, c.funcion()));
            let ops = c.opciones();
            let mut k = 0;
            while k < ops.len() {
                declarar(r.opcion(Opcion::nueva(ops[k], "")));
                k += 1;
            }
        }
        if !c.ver().is_empty() {
            declarar(r.ver(c.ver()));
        }
        i += 1;
    }
    i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        declarar(r.agregar(widget::ETIQUETA, c.etiqueta(), CERO, ""));
        declarar(r.variante(variante::TENUE));
        if !c.ver().is_empty() {
            declarar(r.ver(c.ver()));
        }
        i += 1;
    }
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("pie"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("sin_error"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::DESTRUCTIVO));
    declarar(r.ver("hay_error"));
    r
};

pub struct VentanaCapas<'a> {
    pub lista: ListaCapas,
    capas: ListaFija<InfoCapa, MAX_CAPAS>,
    biblioteca: Biblioteca,
    titulo: TextoFijo<120>,
    elegida: usize,
    d: Director<'static, &'a mut [TensorWidget], N, O>,
    error: TextoFijo<200>,
    pub teclado: Teclado,
    area: Rect,
    puntero: Point2D,
}

fn texto_q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(3, &mut b))
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// Los textos que da la ventana al dibujar: las filas de la lista y las opciones de la capa y
/// de la herramienta (la última, si la de la fila no está en el dibujo o en la biblioteca, lo
/// dice).
struct Textos {
    filas: [TextoFijo<160>; MAX_CAPAS],
    capas: [TextoFijo<80>; MAX_CAPAS + 1],
    herramientas: [TextoFijo<80>; MAX_HERRAMIENTAS + 2],
}

impl Renglones for Textos {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::LISTA => self.filas.get(k).map(|t| t.como_str()),
            _ if e == Control::Capa.fila() => self.capas.get(k).map(|t| t.como_str()),
            _ if e == Control::Herramienta.fila() => self.herramientas.get(k).map(|t| t.como_str()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

impl<'a> VentanaCapas<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana de las capas no se pudo cargar: {t}")
            }
        };
        Self {
            lista: ListaCapas::nueva([Q64::de_entero(600), Q64::de_entero(400), Q64::de_entero(18)]),
            capas: ListaFija::nueva(),
            biblioteca: Biblioteca::vacia(),
            titulo: TextoFijo::vacio(),
            elegida: 0,
            d,
            error: TextoFijo::vacio(),
            teclado,
            area: Rect::new(0, 0, 0, 0),
            puntero: Point2D::new(-1, -1),
        }
    }

    /// Abre con una copia de la lista, las capas del dibujo y la biblioteca del taller (la
    /// lista con el foco).
    pub fn abrir(&mut self, lista: &ListaCapas, capas: &ListaFija<InfoCapa, MAX_CAPAS>, biblioteca: &Biblioteca, nombre_dibujo: &str) {
        self.lista = *lista;
        self.capas = *capas;
        self.biblioteca.clone_from(biblioteca);
        self.titulo = TextoFijo::de("Capas del proceso · ");
        self.titulo.agregar(nombre_dibujo);
        self.elegida = 0;
        // El título cambia con el dibujo: se vuelve a ubicar.
        let area = self.area;
        self.area = Rect::new(0, 0, 0, 0);
        self.ubicar(area);
        self.cargar_todo();
        self.enfocar(None);
        self.refrescar();
    }

    /// Una vuelta sin suceso: lo que cambió (la fila, el error) se ve ya.
    fn refrescar(&mut self) {
        let e = rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    fn condiciones(&self) -> u128 {
        let f = self.fila();
        let sin_error = self.error.esta_vacio();
        let fija = f.is_some_and(|f| !f.pasante);
        let compensa = f.is_some_and(|f| f.operacion == Operacion::Contorno && f.herramienta != 0);
        let generar = sin_error && !self.lista.esta_vacia();
        (f.is_some() as u128) | (fija as u128) << 1 | (compensa as u128) << 2 | (sin_error as u128) << 3 | (!sin_error as u128) << 4 | (generar as u128) << 5
    }

    fn fila(&self) -> Option<&FilaCapa> {
        self.lista.filas().get(self.elegida)
    }

    // ── Lo que guardan los tensores ──────────────────────────────────

    fn linea(&self, c: Control) -> CampoLinea {
        self.d.linea(c.fila()).unwrap_or_else(CampoLinea::nuevo)
    }

    fn poner_texto(&mut self, c: Control, texto: &str) {
        // Una medida siempre entra (son unos pocos bytes).
        let _ = self.d.poner_texto(c.fila(), texto);
    }

    /// La opción elegida de la lista desplegable `c`.
    fn indice(&self, c: Control) -> usize {
        self.d.valor(c.fila()).map_or(0, |v| v.piso().max(0) as usize)
    }

    fn poner_indice(&mut self, c: Control, i: usize) {
        let _ = self.d.poner_valor(c.fila(), Q64::de_entero(i as i64));
    }

    /// El foco a un control, o a la lista.
    fn enfocar(&mut self, c: Option<Control>) {
        let e = c.map_or(fila::LISTA, Control::fila);
        if !self.d.enfocar(e) {
            self.d.sin_foco();
        }
    }

    /// El control que tiene el foco (`None`: la lista u otra cosa).
    fn foco(&self) -> Option<Control> {
        CONTROLES.into_iter().find(|c| self.d.tiene_foco(c.fila()))
    }

    /// ¿Se ve el control?
    #[cfg(test)]
    fn visible(&self, c: Control) -> bool {
        self.d.tensor(c.fila()).is_some_and(|t| t.visible())
    }

    /// ¿Hay una lista desplegable abierta? (Escape la cierra a ella, no a la ventana.)
    fn lista_abierta(&self) -> bool {
        CONTROLES.into_iter().any(|c| !c.es_campo() && self.d.tensor(c.fila()).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// La lista sabe cuántas filas hay y cuál va elegida.
    fn sincronizar_lista(&mut self) {
        let n = self.lista.filas().len();
        let _ = self.d.poner_cuantos(fila::LISTA, n, (n > 0).then(|| self.elegida.min(n - 1)));
    }

    /// La capa de la fila en las capas del dibujo (`None`: no está).
    fn capa_de_la_fila(&self) -> Option<usize> {
        let f = self.fila()?;
        self.capas.iter().position(|c| c.nombre.como_str().eq_ignore_ascii_case(f.capa.como_str()))
    }

    /// La herramienta de la fila en las opciones (0 = la pone el operador; `None`: no está en
    /// la biblioteca).
    fn herramienta_de_la_fila(&self) -> Option<usize> {
        match self.fila()?.herramienta {
            0 => Some(0),
            t => self.biblioteca.posicion(t as u32).map(|i| i + 1),
        }
    }

    /// Las opciones de la capa y de la herramienta: las del dibujo y las del taller, más una al
    /// final si la de la fila no está (y entonces va elegida esa).
    fn sincronizar_opciones(&mut self) {
        let nc = self.capas.len();
        let (capa, extra_c) = match (self.fila().is_some(), self.capa_de_la_fila()) {
            (true, None) => (nc, 1),
            (_, k) => (k.unwrap_or(0), 0),
        };
        let nh = self.biblioteca.len() + 1;
        let (herr, extra_h) = match (self.fila().is_some(), self.herramienta_de_la_fila()) {
            (true, None) => (nh, 1),
            (_, k) => (k.unwrap_or(0), 0),
        };
        let _ = self.d.poner_cuantos(Control::Capa.fila(), nc + extra_c, Some(capa));
        let _ = self.d.poner_cuantos(Control::Herramienta.fila(), nh + extra_h, Some(herr));
    }

    fn cargar_todo(&mut self) {
        let l = self.lista;
        for (i, c) in [Control::Largo, Control::Ancho, Control::Espesor].into_iter().enumerate() {
            self.poner_texto(c, texto_q(l.lados[i]).como_str());
        }
        self.poner_texto(Control::Sobrepasada, texto_q(l.sobrepasada).como_str());
        self.poner_indice(Control::Cara, (l.cara as usize).min(5));
        self.poner_indice(Control::Cambio, if l.cambio == Cambio::Manual { 1 } else { 0 });
        self.cargar_fila();
    }

    fn cargar_fila(&mut self) {
        self.error = TextoFijo::vacio();
        self.sincronizar_lista();
        self.sincronizar_opciones();
        let Some(f) = self.fila().copied() else {
            self.poner_texto(Control::ProfValor, "");
            return;
        };
        self.poner_indice(Control::Operacion, Operacion::TODAS.iter().position(|o| *o == f.operacion).unwrap_or(0));
        self.poner_indice(Control::Profundidad, if f.pasante { 0 } else { 1 });
        let prof = if f.pasante { self.lista.profundidad(&f) } else { f.prof };
        self.poner_texto(Control::ProfValor, texto_q(prof).como_str());
        self.poner_indice(Control::Compensa, Compensa::TODAS.iter().position(|c| *c == f.compensa).unwrap_or(0));
    }

    /// Aplica UN control a su dato.
    fn aplicar(&mut self, c: Control) {
        self.error = TextoFijo::vacio();
        let medida = |me: &Self, c: Control, positiva: bool| -> Result<Q64, TextoFijo<200>> {
            let v = leer_decimal(me.linea(c).texto().trim()).filter(|v| *v > Q64::CERO || (!positiva && *v == Q64::CERO));
            v.ok_or_else(|| {
                let mut t = TextoFijo::vacio();
                let _ = write!(t, "\"{}\" no es una medida válida.", c.etiqueta());
                t
            })
        };
        let r: Result<(), TextoFijo<200>> = (|| {
            match c {
                Control::Largo => self.lista.lados[0] = medida(self, c, true)?,
                Control::Ancho => self.lista.lados[1] = medida(self, c, true)?,
                Control::Espesor => self.lista.lados[2] = medida(self, c, true)?,
                Control::Sobrepasada => self.lista.sobrepasada = medida(self, c, false)?,
                Control::Cara => self.lista.cara = self.indice(c).min(5) as u8,
                Control::Cambio => self.lista.cambio = if self.indice(c) == 1 { Cambio::Manual } else { Cambio::Automatico },
                _ => {
                    let valor = if c == Control::ProfValor { Some(medida(self, c, true)?) } else { None };
                    // La opción de más al final (la que no está) no cambia nada.
                    let capa = self.capas.iter().nth(self.indice(Control::Capa)).map(|k| k.nombre);
                    let operacion = Operacion::TODAS[self.indice(Control::Operacion).min(3)];
                    let herramienta = match self.indice(Control::Herramienta) {
                        0 => Some(0),
                        i => self.biblioteca.en(i - 1).map(|f| f.numero_t.min(u16::MAX as u32) as u16),
                    };
                    let compensa = Compensa::TODAS[self.indice(Control::Compensa).min(2)];
                    let pasante = self.indice(Control::Profundidad) == 0;
                    let Some(f) = self.lista.fila_mut(self.elegida) else { return Ok(()) };
                    match c {
                        Control::Capa => {
                            if let Some(n) = capa {
                                f.capa = n;
                            }
                        }
                        Control::Operacion => f.operacion = operacion,
                        Control::Profundidad => f.pasante = pasante,
                        Control::ProfValor => f.prof = valor.unwrap_or(f.prof),
                        Control::Herramienta => {
                            if let Some(t) = herramienta {
                                f.herramienta = t;
                            }
                        }
                        Control::Compensa => f.compensa = compensa,
                        _ => {}
                    }
                }
            }
            Ok(())
        })();
        if let Err(t) = r {
            self.error = t;
        }
        match c {
            // Al pasar de pasante a fija, la medida que se ve es la que queda.
            Control::Profundidad => {
                if let Some(f) = self.lista.fila_mut(self.elegida) {
                    if !f.pasante && f.prof == Q64::CERO {
                        f.prof = Q64::de_entero(3);
                    }
                }
                self.cargar_fila();
            }
            // La opción que decía «no está» se va al elegir otra.
            Control::Capa | Control::Herramienta => self.sincronizar_opciones(),
            _ => {}
        }
    }

    // ── Geometría (la de siempre) ────────────────────────────────────

    fn rect_lista(&self) -> Rect {
        let a = self.area;
        let x = a.x + ANCHO_IZQ + 24;
        Rect::new(x, a.y + 84, (a.right() as i32 - x - 12).max(0) as u32, ALTO_LISTA as u32)
    }

    fn rect_boton(&self, b: Boton) -> Rect {
        let a = self.area;
        let x = a.x + ANCHO_IZQ + 24;
        let y = self.rect_lista().bottom() as i32 + 8;
        match b {
            Boton::Cancelar => Rect::new(a.x + 12, a.y + 8, 110, 32),
            Boton::Generar => Rect::new(a.right() as i32 - 232, a.y + 8, 220, 32),
            Boton::Nueva => Rect::new(x, y, 96, 32),
            Boton::Subir => Rect::new(x + 104, y, 96, 32),
            Boton::Bajar => Rect::new(x + 208, y, 96, 32),
            Boton::Quitar => Rect::new(x + 312, y, 96, 32),
        }
    }

    fn rect_control(&self, c: Control) -> Rect {
        let a = self.area;
        let etiqueta = 140;
        let izq = |f: i32| Rect::new(a.x + 12 + etiqueta, a.y + 84 + f * ALTO_FILA, (ANCHO_IZQ - etiqueta - 12) as u32, 32);
        let x = a.x + ANCHO_IZQ + 24 + 110;
        let ancho = (a.right() as i32 - x - 12).max(160);
        let y0 = self.rect_lista().bottom() as i32 + 56;
        let der = |f: i32, w: i32| Rect::new(x, y0 + f * ALTO_FILA, w as u32, 32);
        match c {
            Control::Largo => izq(0),
            Control::Ancho => izq(1),
            Control::Espesor => izq(2),
            Control::Cara => izq(3),
            Control::Cambio => izq(4),
            Control::Sobrepasada => izq(5),
            Control::Capa => der(0, ancho),
            Control::Operacion => der(1, ancho),
            Control::Profundidad => der(2, (ancho - 130).max(120)),
            Control::ProfValor => Rect::new(x + (ancho - 130).max(120) + 40, y0 + 2 * ALTO_FILA, 90, 32),
            Control::Herramienta => der(3, ancho),
            Control::Compensa => der(4, ancho),
        }
    }

    /// Pone cada cosa en su lugar dentro de `area` (solo si cambió; sin lugar, queda donde
    /// estaba). La ventana es la pantalla de su tabla: las listas desplegables no pasan de su
    /// pie.
    fn ubicar(&mut self, area: Rect) {
        if area.w == 0 || area.h == 0 || area == self.area {
            return;
        }
        self.area = area;
        self.d.poner_pantalla([q(area.right() as i64), q(area.bottom() as i64 - 8)]);
        let mut lugares = [(fila::FONDO, area); N];
        let w = ancho_texto_con(self.titulo.como_str(), &Fuente::NEGRITA) as i32;
        lugares[1] = (fila::TITULO, Rect::new(area.x + (area.w as i32 - w) / 2, area.y + 14, w as u32, Fuente::NEGRITA.alto));
        let lista = self.rect_lista();
        let ancho_sub = |t: &str| ancho_texto_con(t, &Fuente::NEGRITA);
        lugares[2] = (fila::SUBTITULOS, Rect::new(area.x + 12, area.y + 58, ancho_sub("Bloque y máquina"), Fuente::NEGRITA.alto));
        lugares[3] = (fila::SUBTITULOS + 1, Rect::new(lista.x, area.y + 58, ancho_sub("Capas, en el orden del proceso"), Fuente::NEGRITA.alto));
        for (k, b) in Boton::TODOS.into_iter().enumerate() {
            lugares[4 + k] = (b.fila(), self.rect_boton(b));
        }
        lugares[10] = (fila::LISTA, lista);
        for (k, c) in CONTROLES.into_iter().enumerate() {
            let r = self.rect_control(c);
            lugares[11 + k] = (c.fila(), r);
            let x = if c == Control::ProfValor { r.x - 34 } else if c.de_fila() { r.x - 110 } else { r.x - 140 };
            lugares[23 + k] = (c.fila_nombre(), Rect::new(x, r.y + 7, (r.x - x - 4).max(0) as u32, Fuente::PEQUENA.alto));
        }
        let pie = Rect::new(area.x + 12, area.bottom() as i32 - 36, area.w.saturating_sub(24), Fuente::NORMAL.alto);
        lugares[35] = (fila::PIE, pie);
        lugares[36] = (fila::ERROR, pie);
        for (e, r) in lugares {
            // Cada uno va suelto: siempre entra.
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// Lo que se ve de cada pieza al mover el puntero: su estado, el renglón marcado y si está
    /// a la vista (para pedir dibujar solo si cambió algo).
    fn foto(&self) -> [(u128, i64, bool); N] {
        let visto = (estado::ENCIMA | estado::PRESIONADO | estado::ACTIVO | estado::ABIERTO) as u128;
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or((0, 0, false), |t| (t.bits(c0::ESTADO) as u128 & visto, t.entero(c0::MARCADO), t.visible())))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Devuelve `(redibujar, respuesta)`. Es modal: recibe todos los eventos.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaCapas>) {
        self.ubicar(area);
        match *ev {
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                return (false, None);
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                if k == codigo::ESC && !self.lista_abierta() {
                    return (true, Some(RespuestaCapas::Cancelar));
                }
                if k == 67 {
                    // F9
                    return (true, self.boton(Boton::Generar));
                }
            }
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => self.puntero = p,
            _ => {}
        }
        let antes = self.foto();
        // Solo el campo con el foco cambia al teclear: se mira su texto antes y después.
        let campo = self.foco().filter(|c| c.es_campo());
        let texto_antes = campo.map(|c| TextoFijo::<256>::de(self.linea(c).texto()));
        let s = self.d.vuelta(&rustgraph_logica::Entrada::de_evento(ev, self.puntero).con_teclado(self.teclado), self.condiciones());
        let (mut respuesta, mut siguiente) = (None, false);
        let mut corrio = [0u16; 8];
        let n = s.funciones().len().min(corrio.len());
        corrio[..n].copy_from_slice(&s.funciones()[..n]);
        for &f in &corrio[..n] {
            match FUNCIONES.get(f as usize).copied() {
                Some("cancelar") => respuesta = self.boton(Boton::Cancelar),
                Some("generar") => respuesta = self.boton(Boton::Generar),
                Some("nueva") => respuesta = self.boton(Boton::Nueva),
                Some("subir") => respuesta = self.boton(Boton::Subir),
                Some("bajar") => respuesta = self.boton(Boton::Bajar),
                Some("quitar") => respuesta = self.boton(Boton::Quitar),
                Some("elegir") => {
                    if let Some(k) = self.d.elegido(fila::LISTA).filter(|&k| k < self.lista.filas().len()) {
                        if k != self.elegida {
                            self.elegida = k;
                            self.cargar_fila();
                        }
                    }
                }
                Some("siguiente") => siguiente = true,
                Some(nombre) => {
                    if let Some(c) = CONTROLES.into_iter().find(|c| c.funcion() == nombre) {
                        self.aplicar(c);
                    }
                }
                None => {}
            }
        }
        // Lo escrito en un campo se aplica al instante.
        if let (Some(c), Some(t)) = (campo, texto_antes) {
            if t.como_str() != self.linea(c).texto() {
                self.aplicar(c);
            }
        }
        if siguiente {
            // Enter en un campo: al siguiente, como Tab.
            self.d.vuelta(&rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Tecla(codigo::TAB)), self.condiciones());
        }
        self.refrescar();
        let movio = matches!(ev, Evento::MouseMove(_));
        (!movio || antes != self.foto() || respuesta.is_some(), respuesta)
    }

    fn boton(&mut self, b: Boton) -> Option<RespuestaCapas> {
        match b {
            Boton::Generar => {
                if self.lista.esta_vacia() {
                    self.error = TextoFijo::de("Sin capas: tocá \"Nueva\".");
                    return None;
                }
                return self.error.esta_vacio().then_some(RespuestaCapas::Generar);
            }
            Boton::Cancelar => return Some(RespuestaCapas::Cancelar),
            Boton::Nueva => {
                let capa = self.capas.iter().next().map_or(cam_biblioteca::nombre::Nombre::VACIO, |c| c.nombre);
                match self.lista.agregar(FilaCapa { capa, ..FilaCapa::nueva("", Operacion::Contorno, None) }) {
                    Ok(i) => {
                        self.elegida = i;
                        self.cargar_fila();
                        self.enfocar(Some(Control::Capa));
                    }
                    Err(_) => self.error = TextoFijo::de("No entran más capas."),
                }
            }
            Boton::Subir | Boton::Bajar => {
                if let Some(j) = self.lista.mover(self.elegida, b == Boton::Subir) {
                    self.elegida = j;
                    self.sincronizar_lista();
                }
            }
            Boton::Quitar => {
                if self.fila().is_some() {
                    self.lista.quitar(self.elegida);
                    self.elegida = self.elegida.min(self.lista.filas().len().saturating_sub(1));
                    self.cargar_fila();
                }
            }
        }
        None
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// El texto de una herramienta.
    fn texto_herramienta(&self, t: u16) -> TextoFijo<80> {
        let mut x: TextoFijo<80> = TextoFijo::vacio();
        if t == 0 {
            x.agregar("La pone el operador en el CNC");
        } else {
            match self.biblioteca.buscar(t as u32) {
                Some(f) => {
                    let mut b = [0u8; 48];
                    let _ = write!(x, "T{t} {} Ø{}", f.herramienta.nombre.como_str(), f.herramienta.diametro.escribir_corto(2, &mut b));
                }
                None => {
                    let _ = write!(x, "T{t} (no está en la biblioteca)");
                }
            }
        }
        x
    }

    /// Los textos de la lista y de las opciones de la app.
    fn textos(&self) -> Textos {
        let mut x = Textos { filas: [TextoFijo::vacio(); MAX_CAPAS], capas: [TextoFijo::vacio(); MAX_CAPAS + 1], herramientas: [TextoFijo::vacio(); MAX_HERRAMIENTAS + 2] };
        for (k, (t, f)) in x.filas.iter_mut().zip(self.lista.filas()).enumerate() {
            let en_dibujo = self.capas.iter().any(|c| c.nombre.como_str().eq_ignore_ascii_case(f.capa.como_str()));
            let mut b = [0u8; 48];
            let _ = write!(t, "{}. {} · {} · ", k + 1, if f.capa.como_str().is_empty() { "(sin capa)" } else { f.capa.como_str() }, f.operacion.nombre());
            if f.pasante {
                t.agregar("pasante");
            } else {
                let _ = write!(t, "a {} mm", f.prof.escribir_corto(2, &mut b));
            }
            t.agregar(" · ");
            let herramienta = if f.herramienta == 0 { TextoFijo::de("el operador") } else { self.texto_herramienta(f.herramienta) };
            t.agregar(herramienta.como_str());
            if !en_dibujo {
                t.agregar("  (la capa no está en el dibujo)");
            }
        }
        let mut nc = 0;
        for (t, k) in x.capas.iter_mut().zip(self.capas.iter()) {
            let _ = write!(t, "{} · {} figuras", k.nombre.como_str(), k.figuras + k.puntos);
            nc += 1;
        }
        if let Some(f) = self.fila() {
            if self.capa_de_la_fila().is_none() {
                let _ = write!(x.capas[nc], "{} (no está en el dibujo)", f.capa.como_str());
            }
        }
        x.herramientas[0] = self.texto_herramienta(0);
        let mut nh = 1;
        for i in 0..self.biblioteca.len().min(MAX_HERRAMIENTAS) {
            if let Some(f) = self.biblioteca.en(i) {
                x.herramientas[nh] = self.texto_herramienta(f.numero_t.min(u16::MAX as u32) as u16);
                nh += 1;
            }
        }
        if let Some(f) = self.fila() {
            if self.herramienta_de_la_fila().is_none() {
                x.herramientas[nh] = self.texto_herramienta(f.herramienta);
            }
        }
        x
    }

    /// El pie sin error: qué hace la capa elegida.
    fn pie(&self) -> TextoFijo<200> {
        let mut t: TextoFijo<200> = TextoFijo::vacio();
        if let Some(f) = self.fila() {
            let mut b = [0u8; 48];
            let _ = write!(t, "{} a {} mm. ", OPERACION_UI[self.indice(Control::Operacion).min(3)], self.lista.profundidad(f).escribir_corto(2, &mut b));
            t.agregar(match (f.herramienta, f.operacion) {
                (0, _) => "La herramienta, el lado y el avance los pone el operador en el CNC.",
                (_, Operacion::Vaciado) => "Con la herramienta del setup: las pasadas, con su ficha.",
                _ => "Con la herramienta del setup: el operador la deja o la cambia.",
            });
            t.agregar(" F9 genera.");
        } else {
            t.agregar("Sin capas: tocá \"Nueva\".");
        }
        t
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.ubicar(area);
        self.refrescar();
        let pie = self.pie();
        let renglones = self.textos();
        let textos = [self.titulo.como_str(), pie.como_str(), self.error.como_str()];
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &renglones);
        // La raya bajo el título y la que separa el bloque de las capas.
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        s.fill_rect(Rect::new(area.x + ANCHO_IZQ + 12, area.y + 56, 1, area.h.saturating_sub(100)), p.borde());
        // Encima: la lista abierta de una desplegable.
        rustgraph_interfaz::capas::dibujar_listas_con(s, p, &self.d, &textos, &renglones);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cam_biblioteca::nombre::Nombre;
    use componentes::teclado::Distribucion;
    extern crate std;

    const AREA: Rect = Rect::new(20, 20, 1100, 680);

    fn ventana() -> VentanaCapas<'static> {
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut capas: ListaFija<InfoCapa, MAX_CAPAS> = ListaFija::nueva();
        for (n, f, pu) in [("MARCO", 8, 0), ("AGUJEROS", 0, 3)] {
            let _ = capas.agregar(InfoCapa { nombre: Nombre::nuevo(n), figuras: f, circulos: 0, puntos: pu });
        }
        let mut l = ListaCapas::nueva([Q64::de_entero(400), Q64::de_entero(300), Q64::de_entero(18)]);
        l.proponer(capas.iter().map(|c| (c.nombre, c.figuras as usize, c.puntos as usize))).unwrap();
        let mut v = VentanaCapas::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.ubicar(AREA);
        v.abrir(&l, &capas, &Biblioteca::de_fabrica(), "pieza.dxf");
        v
    }

    fn teclas(v: &mut VentanaCapas, ks: &[u32]) {
        for &k in ks {
            v.procesar(&Evento::TeclaPresionada(k), AREA);
            v.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    fn escribir(v: &mut VentanaCapas, c: Control, ks: &[u32]) {
        v.enfocar(Some(c));
        v.poner_texto(c, "");
        teclas(v, ks);
    }

    fn clic(v: &mut VentanaCapas, p: Point2D) -> Option<RespuestaCapas> {
        v.procesar(&Evento::MouseMove(p), AREA);
        let a = v.procesar(&Evento::MouseClick(p), AREA).1;
        v.procesar(&Evento::MouseSuelto(p), AREA).1.or(a)
    }

    fn apretar(v: &mut VentanaCapas, b: Boton) -> Option<RespuestaCapas> {
        let p = v.rect_boton(b).centro();
        clic(v, p)
    }

    #[test]
    fn cada_control_cambia_solo_lo_suyo() {
        let mut v = ventana();
        assert_eq!(v.lista.filas().len(), 2);
        // El marco: vaciado, fijo a 2,5 mm, con la T2 (la segunda de la biblioteca).
        v.enfocar(Some(Control::Operacion));
        teclas(&mut v, &[codigo::ABAJO]);
        assert_eq!(v.fila().unwrap().operacion, Operacion::Vaciado);
        v.enfocar(Some(Control::Profundidad));
        teclas(&mut v, &[codigo::ABAJO]);
        assert!(!v.fila().unwrap().pasante && v.visible(Control::ProfValor));
        escribir(&mut v, Control::ProfValor, &[3, 51, 6]); // "2,5"
        assert_eq!(v.fila().unwrap().prof, Q64::de_fraccion(5, 2));
        assert!(!v.visible(Control::Compensa), "sin herramienta, sin compensación");
        v.enfocar(Some(Control::Herramienta));
        teclas(&mut v, &[codigo::ABAJO, codigo::ABAJO]);
        assert_eq!(v.fila().unwrap().herramienta, 2);
        assert_eq!(v.fila().unwrap().capa.como_str(), "MARCO", "la capa no se tocó");
        // Una medida que no vale bloquea generar.
        escribir(&mut v, Control::Espesor, &[11]); // "0"
        assert!(v.error.como_str().contains("Espesor"), "{}", v.error.como_str());
        assert_eq!(v.boton(Boton::Generar), None);
        assert_eq!(apretar(&mut v, Boton::Generar), None, "apagado no se toca");
        // Pasar el ratón por otro campo no borra el error.
        let p = v.rect_control(Control::Largo).centro();
        v.procesar(&Evento::MouseMove(p), AREA);
        assert!(v.error.como_str().contains("Espesor"), "el error sigue: {}", v.error.como_str());
        escribir(&mut v, Control::Espesor, &[3, 6]); // "25"
        assert_eq!(v.lista.lados[2], Q64::de_entero(25));
        assert_eq!(apretar(&mut v, Boton::Generar), Some(RespuestaCapas::Generar));
        // Enter en un campo pasa al siguiente.
        v.enfocar(Some(Control::Largo));
        teclas(&mut v, &[codigo::ENTER]);
        assert_eq!(v.foco(), Some(Control::Ancho));
    }

    #[test]
    fn la_compensacion_solo_en_contornos_con_herramienta() {
        let mut v = ventana();
        assert!(!v.visible(Control::Compensa));
        v.enfocar(Some(Control::Herramienta));
        teclas(&mut v, &[codigo::ABAJO]);
        assert!(v.visible(Control::Compensa));
        v.enfocar(Some(Control::Compensa));
        teclas(&mut v, &[codigo::ABAJO]);
        assert_eq!(v.fila().unwrap().compensa, Compensa::Izquierda);
    }

    #[test]
    fn la_capa_que_no_esta_lo_dice_y_se_cambia() {
        let mut v = ventana();
        v.lista.fila_mut(0).unwrap().capa = Nombre::nuevo("VIEJA");
        v.cargar_fila();
        // La opción de más, al final y elegida, dice que no está.
        assert_eq!(v.indice(Control::Capa), 2);
        assert_eq!(v.textos().texto(Control::Capa.fila(), 2), "VIEJA (no está en el dibujo)");
        assert!(v.textos().texto(fila::LISTA, 0).contains("(la capa no está en el dibujo)"));
        // Abrir la lista y elegir la segunda capa con un clic.
        let r = v.rect_control(Control::Capa);
        clic(&mut v, r.centro());
        assert!(v.lista_abierta());
        let alto = rustgraph_logica::director::medida::ALTO_OPCION as i32;
        let z = v.d.tensor(Control::Capa.fila()).unwrap().rect(rustgraph_logica::tensor::Dir::nueva(rustgraph_catalogo::capa::CONTENIDO, rustgraph_logica::tensor::cn::ZONA_X)).map(|q| q.piso() as i32);
        clic(&mut v, Point2D::new(z[0] + 20, z[1] + rustgraph_logica::director::medida::MARGEN as i32 + alto + alto / 2));
        assert_eq!(v.fila().unwrap().capa.como_str(), "AGUJEROS");
        assert_eq!(v.indice(Control::Capa), 1, "la opción de más se fue");
        assert!(!v.lista_abierta());
    }

    #[test]
    fn ordenar_agregar_quitar_y_dibujar() {
        let mut v = ventana();
        apretar(&mut v, Boton::Bajar);
        assert_eq!((v.elegida, v.lista.filas()[1].capa.como_str()), (1, "MARCO"));
        apretar(&mut v, Boton::Nueva);
        assert_eq!((v.lista.filas().len(), v.foco()), (3, Some(Control::Capa)));
        teclas(&mut v, &[codigo::ABAJO]);
        assert_eq!(v.lista.filas()[2].capa.como_str(), "AGUJEROS");
        // Un clic en la lista elige la fila.
        let l = v.rect_lista();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        clic(&mut v, Point2D::new(l.x + 40, l.y + alto / 2));
        assert_eq!(v.elegida, 0);
        let (w, h) = (1200u32, 760u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            v.dibujar(&s, &pa, AREA);
        }
        for _ in 0..3 {
            apretar(&mut v, Boton::Quitar);
        }
        assert!(v.lista.esta_vacia());
        assert_eq!(v.boton(Boton::Generar), None, "sin capas no genera");
        v.dibujar(&s, &Paleta::oscura(), AREA);
        // El puntero quieto en el fondo no pide dibujar.
        v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 30, AREA.bottom() as i32 - 60)), AREA);
        assert!(!v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 31, AREA.bottom() as i32 - 60)), AREA).0);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaCapas::Cancelar));
    }
}
