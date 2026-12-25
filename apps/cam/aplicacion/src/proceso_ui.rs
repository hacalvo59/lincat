//! Ventana "Proceso de mecanizado": material, setup y operaciones.
//!
//! Edita una COPIA del proceso. "Generar G-code" la devuelve a la app; "Cancelar"
//! la descarta. Cada control actualiza solo su propio dato (cambiar el sentido
//! de una operación no toca su capa, aunque la capa ya no esté en el dibujo).
//!
//! Es una tabla del catálogo: el fondo, los títulos, los seis botones (los que no tienen sentido
//! se apagan), la lista de las operaciones (sus filas las da la ventana), los diecinueve
//! controles (campos de una línea y listas desplegables, con su nombre al lado; las capas del
//! dibujo y las herramientas de la biblioteca son opciones de la app) y el pie.

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca, MAX_HERRAMIENTAS};
use cam_biblioteca::generador::Sentido;
use cam_biblioteca::lista::ListaFija;
use cam_biblioteca::nombre::Nombre;
use cam_biblioteca::proceso::{nombre_tipo, puentes_de, CaraMecanizado, InfoCapa, CARAS_MECANIZADO, Operacion, Origen, Proceso, Profundidad, TipoOperacion, MAX_CAPAS, MAX_OPERACIONES, MAX_PUENTES, TIPOS_OPERACION};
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

const TIPOS_UI: &[&str] = &["Perforado", "Grabado", "Vaciado", "Contorno interior", "Contorno exterior", "Desbaste 3D", "Acabado 3D"];
/// Las seis caras dando vuelta la pieza y los cuatro cantos de costado desde arriba (cabezal
/// lateral: el mismo recorrido, escrito en la trama de arriba).
const CARA_UI: &[&str] = &["Arriba", "Abajo", "Frente", "Atrás", "Izquierda", "Derecha", "Frente (de costado)", "Atrás (de costado)", "Izquierda (de costado)", "Derecha (de costado)"];
const CANTOS: [CaraMecanizado; 4] = [CaraMecanizado::Frente, CaraMecanizado::Atras, CaraMecanizado::Izquierda, CaraMecanizado::Derecha];
const ORIGEN_UI: &[&str] = &["Esquina inf. izq.", "Centro"];
const PROF_UI: &[&str] = &["Pasante", "Fija"];
const SENTIDO_UI: &[&str] = &["Concordante", "Convencional"];
const ACTIVA_UI: &[&str] = &["Sí", "No"];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    MatNombre,
    Largo,
    Ancho,
    Espesor,
    Cara,
    Origen,
    ZSeguro,
    Sobrepasada,
    OpNombre,
    OpTipo,
    OpCapa,
    OpHerramienta,
    OpProfundidad,
    OpProfValor,
    OpSentido,
    OpActiva,
    OpPasoLateral,
    OpSobremetal,
    OpPuentes,
}

const CONTROLES: [Control; 19] = [
    Control::MatNombre,
    Control::Largo,
    Control::Ancho,
    Control::Espesor,
    Control::Cara,
    Control::Origen,
    Control::ZSeguro,
    Control::Sobrepasada,
    Control::OpNombre,
    Control::OpTipo,
    Control::OpCapa,
    Control::OpHerramienta,
    Control::OpProfundidad,
    Control::OpProfValor,
    Control::OpSentido,
    Control::OpActiva,
    Control::OpPasoLateral,
    Control::OpSobremetal,
    Control::OpPuentes,
];

impl Control {
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::MatNombre => "Material",
            Control::Largo => "Largo X (mm)",
            Control::Ancho => "Ancho Y (mm)",
            Control::Espesor => "Espesor Z (mm)",
            Control::Cara => "Cara arriba",
            Control::Origen => "Cero de pieza",
            Control::ZSeguro => "Altura segura (mm)",
            Control::Sobrepasada => "Sobrepasada (mm)",
            Control::OpNombre => "Nombre",
            Control::OpTipo => "Tipo",
            Control::OpCapa => "Capa",
            Control::OpHerramienta => "Herramienta",
            Control::OpProfundidad => "Profundidad",
            Control::OpProfValor => "Profundidad (mm)",
            Control::OpSentido => "Sentido",
            Control::OpActiva => "Incluir",
            Control::OpPasoLateral => "Paso lateral",
            Control::OpSobremetal => "Sobremetal",
            Control::OpPuentes => "Puentes",
        }
    }

    /// ¿Es un campo de texto? (Los demás son listas desplegables.)
    const fn es_campo(self) -> bool {
        matches!(self, Control::MatNombre | Control::Largo | Control::Ancho | Control::Espesor | Control::ZSeguro | Control::Sobrepasada | Control::OpNombre | Control::OpProfValor | Control::OpPasoLateral | Control::OpSobremetal | Control::OpPuentes)
    }

    /// Las opciones de la lista desplegable (vacío: un campo, o las opciones son de la app).
    const fn opciones(self) -> &'static [&'static str] {
        match self {
            Control::Cara => CARA_UI,
            Control::Origen => ORIGEN_UI,
            Control::OpTipo => TIPOS_UI,
            Control::OpProfundidad => PROF_UI,
            Control::OpSentido => SENTIDO_UI,
            Control::OpActiva => ACTIVA_UI,
            _ => &[],
        }
    }

    /// La función que corre al elegir otra opción ("" en los campos: se miran sus cambios).
    const fn funcion(self) -> &'static str {
        match self {
            Control::Cara => "cara",
            Control::Origen => "origen",
            Control::OpTipo => "tipo",
            Control::OpCapa => "capa",
            Control::OpHerramienta => "herramienta",
            Control::OpProfundidad => "profundidad",
            Control::OpSentido => "sentido",
            Control::OpActiva => "activa",
            _ => "",
        }
    }

    /// La condición sin la cual no se ve ("" = siempre).
    const fn ver(self) -> &'static str {
        match self {
            Control::OpProfValor => "fija",
            // El paso lateral y el sobremetal no se muestran (los pone la ficha).
            Control::OpPasoLateral | Control::OpSobremetal => "nunca",
            Control::OpPuentes => "puentes",
            Control::OpNombre | Control::OpTipo | Control::OpCapa | Control::OpHerramienta | Control::OpProfundidad | Control::OpSentido | Control::OpActiva => "hay",
            _ => "",
        }
    }

    const fn es_de_operacion(self) -> bool {
        matches!(
            self,
            Control::OpNombre | Control::OpTipo | Control::OpCapa | Control::OpHerramienta | Control::OpProfundidad | Control::OpProfValor | Control::OpSentido | Control::OpActiva | Control::OpPasoLateral | Control::OpSobremetal | Control::OpPuentes
        )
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
    Borrar,
}

impl Boton {
    const TODOS: [Boton; 6] = [Boton::Cancelar, Boton::Generar, Boton::Nueva, Boton::Subir, Boton::Bajar, Boton::Borrar];

    const fn fila(self) -> u8 {
        fila::BOTONES + self as u8
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaProceso {
    /// Generar con `VentanaProceso::proceso`.
    Generar,
    Cancelar,
}

const ALTO_FILA: i32 = 42;
const ALTO_LISTA: i32 = 160;
const ANCHO_IZQ: i32 = 360;
/// Lugar del título "Setup" en la columna izquierda.
const ALTO_TITULO: i32 = 28;

/// Las filas de la tabla.
mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    /// «Material», «Setup» y «Operaciones (en orden)».
    pub const SUBTITULOS: u8 = 2;
    /// Cancelar, Generar, Nueva, Subir, Bajar, Borrar.
    pub const BOTONES: u8 = 5;
    pub const LISTA: u8 = 11;
    /// Los diecinueve controles, en el orden de `CONTROLES`.
    pub const CONTROLES: u8 = 12;
    /// Sus nombres, en el mismo orden.
    pub const NOMBRES: u8 = 31;
    pub const PIE: u8 = 50;
    pub const ERROR: u8 = 51;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = 52;
const N: usize = CAMPOS;
/// Las opciones de las listas desplegables de la tabla (las de la capa y la herramienta son de
/// la app).
const O: usize = CARA_UI.len() + ORIGEN_UI.len() + TIPOS_UI.len() + PROF_UI.len() + SENTIDO_UI.len() + ACTIVA_UI.len();

const FUNCIONES: [&str; 16] = ["cancelar", "generar", "nueva", "subir", "bajar", "borrar", "elegir", "siguiente", "cara", "origen", "tipo", "capa", "herramienta", "profundidad", "sentido", "activa"];
const CONDICIONES: [&str; 6] = ["hay", "fija", "puentes", "nunca", "sin_error", "hay_error"];
const TEXTOS: [&str; 3] = ["titulo", "pie", "error"];
const SUBTITULOS: [&str; 3] = ["Material", "Setup", "Operaciones (en orden)"];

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
    let mut i = 0;
    while i < SUBTITULOS.len() {
        declarar(r.agregar(widget::ETIQUETA, SUBTITULOS[i], CERO, ""));
        declarar(r.variante(variante::NEGRITA));
        i += 1;
    }
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Generar G-code", CERO, "generar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.si("sin_error"));
    declarar(r.agregar(widget::BOTON, "Nueva", CERO, "nueva"));
    declarar(r.agregar(widget::BOTON, "Subir", CERO, "subir"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Bajar", CERO, "bajar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Borrar", CERO, "borrar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::LISTA, "", Lugar::En([Q64(0), Q64(0), q(700), q(160)]), "elegir"));
    i = 0;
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

pub struct VentanaProceso<'a> {
    pub proceso: Proceso,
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

/// Los textos que da la ventana al dibujar: las filas de la lista y las opciones de la capa
/// («Todas las capas» y las del dibujo) y de la herramienta (las de la biblioteca); la última,
/// si la de la operación no está, lo dice.
struct Textos {
    filas: [TextoFijo<160>; MAX_OPERACIONES],
    capas: [TextoFijo<80>; MAX_CAPAS + 2],
    herramientas: [TextoFijo<80>; MAX_HERRAMIENTAS + 1],
}

impl Renglones for Textos {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::LISTA => self.filas.get(k).map(|t| t.como_str()),
            _ if e == Control::OpCapa.fila() => self.capas.get(k).map(|t| t.como_str()),
            _ if e == Control::OpHerramienta.fila() => self.herramientas.get(k).map(|t| t.como_str()),
            _ => None,
        };
        t.unwrap_or("")
    }
}

impl<'a> VentanaProceso<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana del proceso no se pudo cargar: {t}")
            }
        };
        Self {
            proceso: Proceso::default(),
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

    /// Abre con una copia del proceso, las capas del dibujo y la biblioteca (la lista con el
    /// foco).
    pub fn abrir(&mut self, proceso: &Proceso, capas: &ListaFija<InfoCapa, MAX_CAPAS>, biblioteca: &Biblioteca, nombre_dibujo: &str) {
        self.proceso = *proceso;
        self.capas = *capas;
        self.biblioteca.clone_from(biblioteca);
        self.titulo = TextoFijo::de("Proceso de mecanizado · ");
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

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    /// Una vuelta sin suceso: lo que cambió (la operación, el error) se ve ya.
    fn refrescar(&mut self) {
        let e = rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    fn condiciones(&self) -> u128 {
        let o = self.op();
        let sin_error = self.error.esta_vacio();
        let fija = o.is_some_and(|o| matches!(o.profundidad, Profundidad::Fija(_)));
        let puentes = o.is_some_and(|o| matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior));
        (o.is_some() as u128) | (fija as u128) << 1 | (puentes as u128) << 2 | (sin_error as u128) << 4 | (!sin_error as u128) << 5
    }

    fn op(&self) -> Option<&Operacion> {
        self.proceso.operacion(self.elegida)
    }

    // ── Lo que guardan los tensores ──────────────────────────────────

    fn linea(&self, c: Control) -> CampoLinea {
        self.d.linea(c.fila()).unwrap_or_else(CampoLinea::nuevo)
    }

    fn poner_texto(&mut self, c: Control, texto: &str) {
        // Lo que no entra (más de 255 bytes) no se pone: los nombres ya vienen acotados.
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

    /// La lista sabe cuántas operaciones hay y cuál va elegida.
    fn sincronizar_lista(&mut self) {
        let n = self.proceso.operaciones.len();
        let _ = self.d.poner_cuantos(fila::LISTA, n, (n > 0).then(|| self.elegida.min(n - 1)));
    }

    /// La capa de la operación en las opciones (0 = todas; `None`: no está en el dibujo).
    fn capa_de_la_op(&self) -> Option<usize> {
        let o = self.op()?;
        if o.capa.esta_en_blanco() {
            return Some(0);
        }
        self.capas.iter().position(|c| c.nombre.como_str().eq_ignore_ascii_case(o.capa.como_str())).map(|i| i + 1)
    }

    /// Las opciones de la capa y de la herramienta, más una al final si la de la operación no
    /// está (y entonces va elegida esa).
    fn sincronizar_opciones(&mut self) {
        let nc = self.capas.len() + 1;
        let (capa, extra_c) = match (self.op().is_some(), self.capa_de_la_op()) {
            (true, None) => (nc, 1),
            (_, k) => (k.unwrap_or(0), 0),
        };
        let nh = self.biblioteca.len();
        let (herr, extra_h) = match self.op().map(|o| self.biblioteca.posicion(o.herramienta)) {
            Some(None) => (nh, 1),
            k => (k.flatten().unwrap_or(0), 0),
        };
        let _ = self.d.poner_cuantos(Control::OpCapa.fila(), nc + extra_c, Some(capa));
        let _ = self.d.poner_cuantos(Control::OpHerramienta.fila(), nh + extra_h, Some(herr));
    }

    fn cargar_todo(&mut self) {
        let m = self.proceso.material;
        let s = self.proceso.setup;
        self.poner_texto(Control::MatNombre, m.nombre.como_str());
        self.poner_texto(Control::Largo, texto_q(m.largo).como_str());
        self.poner_texto(Control::Ancho, texto_q(m.ancho).como_str());
        self.poner_texto(Control::Espesor, texto_q(m.espesor).como_str());
        self.poner_texto(Control::ZSeguro, texto_q(s.z_seguro).como_str());
        self.poner_texto(Control::Sobrepasada, texto_q(s.sobrepasada).como_str());
        self.poner_indice(Control::Origen, if s.origen == Origen::Centro { 1 } else { 0 });
        let cara = match (s.lateral, CANTOS.iter().position(|c| *c == s.cara)) {
            (true, Some(i)) => CARAS_MECANIZADO.len() + i,
            _ => CARAS_MECANIZADO.iter().position(|c| *c == s.cara).unwrap_or(0),
        };
        self.poner_indice(Control::Cara, cara);
        self.cargar_operacion();
    }

    fn cargar_operacion(&mut self) {
        self.error = TextoFijo::vacio();
        self.sincronizar_lista();
        self.sincronizar_opciones();
        let Some(o) = self.op().copied() else {
            for c in [Control::OpNombre, Control::OpProfValor, Control::OpPasoLateral, Control::OpSobremetal, Control::OpPuentes] {
                self.poner_texto(c, "");
            }
            return;
        };
        self.poner_texto(Control::OpNombre, o.nombre.como_str());
        self.poner_indice(Control::OpTipo, TIPOS_OPERACION.iter().position(|t| *t == o.tipo).unwrap_or(0));
        let (prof, valor) = match o.profundidad {
            Profundidad::Pasante => (0, self.proceso.material.espesor),
            Profundidad::Fija(d) => (1, d),
        };
        self.poner_indice(Control::OpProfundidad, prof);
        self.poner_texto(Control::OpProfValor, texto_q(valor).como_str());
        self.poner_indice(Control::OpSentido, if o.sentido == Sentido::Concordante { 0 } else { 1 });
        self.poner_indice(Control::OpActiva, if o.activa { 0 } else { 1 });
        self.poner_texto(Control::OpPasoLateral, texto_q(o.paso_lateral).como_str());
        self.poner_texto(Control::OpSobremetal, texto_q(o.sobremetal).como_str());
        self.poner_texto(Control::OpPuentes, texto_q(Q64::de_entero(o.puentes as i64)).como_str());
    }

    /// Aplica UN control a su dato.
    fn aplicar(&mut self, c: Control) {
        self.error = TextoFijo::vacio();
        let mal = |c: Control| {
            let mut t = TextoFijo::vacio();
            let _ = write!(t, "\"{}\" no es una medida válida.", c.etiqueta());
            t
        };
        let medida = |me: &Self, c: Control, positiva: bool| -> Result<Q64, TextoFijo<200>> {
            let v = leer_decimal(me.linea(c).texto().trim()).ok_or_else(|| mal(c))?;
            if v < Q64::CERO || (positiva && v == Q64::CERO) {
                return Err(mal(c));
            }
            Ok(v)
        };
        let mut tipo_cambio = None;
        let r: Result<(), TextoFijo<200>> = (|| {
            match c {
                Control::MatNombre => self.proceso.material.nombre = Nombre::nuevo(self.linea(c).texto().trim()),
                Control::Largo => self.proceso.material.largo = medida(self, c, true)?,
                Control::Ancho => self.proceso.material.ancho = medida(self, c, true)?,
                Control::Espesor => self.proceso.material.espesor = medida(self, c, true)?,
                Control::Origen => self.proceso.setup.origen = if self.indice(c) == 1 { Origen::Centro } else { Origen::Esquina },
                Control::Cara => {
                    let i = self.indice(c);
                    let (cara, lateral) = match CARAS_MECANIZADO.get(i) {
                        Some(&c) => (c, false),
                        None => (CANTOS.get(i - CARAS_MECANIZADO.len()).copied().unwrap_or(CaraMecanizado::Frente), true),
                    };
                    self.proceso.setup.cara = cara;
                    self.proceso.setup.lateral = lateral;
                }
                Control::ZSeguro => self.proceso.setup.z_seguro = medida(self, c, true)?,
                Control::Sobrepasada => self.proceso.setup.sobrepasada = medida(self, c, false)?,
                _ => {
                    let valor_prof = if self.indice(Control::OpProfundidad) == 1 { Some(medida(self, Control::OpProfValor, true)?) } else { None };
                    let (paso_lateral, sobremetal) = match c {
                        Control::OpPasoLateral => (Some(medida(self, c, false)?), None),
                        Control::OpSobremetal => (None, Some(medida(self, c, false)?)),
                        _ => (None, None),
                    };
                    let puentes = match c {
                        Control::OpPuentes => Some(self.linea(c).texto().trim().parse::<u8>().ok().filter(|n| *n <= MAX_PUENTES).ok_or_else(|| {
                            let mut t = TextoFijo::vacio();
                            let _ = write!(t, "Puentes: un número entero de 0 a {MAX_PUENTES}.");
                            t
                        })?),
                        _ => None,
                    };
                    let nombre = Nombre::nuevo(self.linea(Control::OpNombre).texto().trim());
                    let tipo = TIPOS_OPERACION[self.indice(Control::OpTipo).min(TIPOS_OPERACION.len() - 1)];
                    // La opción de más al final (la que no está) no cambia nada.
                    let capa = match self.indice(Control::OpCapa) {
                        0 => Some(Nombre::VACIO),
                        i => self.capas.iter().nth(i - 1).map(|c| c.nombre),
                    };
                    let t = self.biblioteca.en(self.indice(Control::OpHerramienta)).map(|f| f.numero_t);
                    let (sentido, activa) = (if self.indice(Control::OpSentido) == 0 { Sentido::Concordante } else { Sentido::Convencional }, self.indice(Control::OpActiva) == 0);
                    let Some(o) = self.proceso.operacion_mut(self.elegida) else { return Ok(()) };
                    match c {
                        Control::OpNombre => o.nombre = nombre,
                        Control::OpTipo => {
                            if o.tipo != tipo {
                                o.puentes = puentes_de(tipo);
                                tipo_cambio = Some(o.puentes);
                            }
                            o.tipo = tipo;
                        }
                        Control::OpPuentes => o.puentes = puentes.unwrap_or(o.puentes),
                        Control::OpCapa => {
                            if let Some(n) = capa {
                                o.capa = n;
                            }
                        }
                        Control::OpHerramienta => {
                            if let Some(t) = t {
                                o.herramienta = t;
                            }
                        }
                        Control::OpProfundidad | Control::OpProfValor => o.profundidad = valor_prof.map_or(Profundidad::Pasante, Profundidad::Fija),
                        Control::OpSentido => o.sentido = sentido,
                        Control::OpActiva => o.activa = activa,
                        Control::OpPasoLateral => o.paso_lateral = paso_lateral.unwrap_or(o.paso_lateral),
                        Control::OpSobremetal => o.sobremetal = sobremetal.unwrap_or(o.sobremetal),
                        _ => {}
                    }
                }
            }
            Ok(())
        })();
        if let Err(t) = r {
            self.error = t;
        }
        if let Some(n) = tipo_cambio {
            self.poner_texto(Control::OpPuentes, texto_q(Q64::de_entero(n as i64)).como_str());
        }
        if matches!(c, Control::OpCapa | Control::OpHerramienta) {
            // La opción que decía «no está» se va al elegir otra.
            self.sincronizar_opciones();
        }
    }

    // ── Geometría (la de siempre) ────────────────────────────────────

    fn rect_boton(&self, b: Boton) -> Rect {
        let a = self.area;
        let x_ops = a.x + ANCHO_IZQ + 24;
        let y_botones = self.rect_lista().bottom() as i32 + 8;
        let ancho = 96;
        match b {
            Boton::Cancelar => Rect::new(a.x + 12, a.y + 8, 110, 32),
            Boton::Generar => Rect::new(a.right() as i32 - 172, a.y + 8, 160, 32),
            Boton::Nueva => Rect::new(x_ops, y_botones, ancho, 32),
            Boton::Subir => Rect::new(x_ops + 104, y_botones, ancho, 32),
            Boton::Bajar => Rect::new(x_ops + 208, y_botones, ancho, 32),
            Boton::Borrar => Rect::new(x_ops + 312, y_botones, ancho, 32),
        }
    }

    fn rect_lista(&self) -> Rect {
        let a = self.area;
        let x = a.x + ANCHO_IZQ + 24;
        Rect::new(x, a.y + 84, (a.right() as i32 - x - 12).max(0) as u32, ALTO_LISTA as u32)
    }

    fn rect_control(&self, c: Control) -> Rect {
        let a = self.area;
        let etiqueta = 150;
        // Columna izquierda: material y, con lugar para su título, setup.
        let fila_izq = |f: i32| {
            let titulo = if f >= 4 { ALTO_TITULO } else { 0 };
            Rect::new(a.x + 12 + etiqueta, a.y + 84 + f * ALTO_FILA + titulo, (ANCHO_IZQ - etiqueta - 12) as u32, 32)
        };
        // Formulario de operación: dos columnas debajo de la lista.
        let x_ops = a.x + ANCHO_IZQ + 24;
        let ancho_col = ((a.right() as i32 - x_ops - 12 - 12) / 2).max(200);
        let y0 = self.rect_lista().bottom() as i32 + 56;
        let fila_op = |col: i32, f: i32| Rect::new(x_ops + col * (ancho_col + 12) + 110, y0 + f * ALTO_FILA, (ancho_col - 110) as u32, 32);
        match c {
            Control::MatNombre => fila_izq(0),
            Control::Largo => fila_izq(1),
            Control::Ancho => fila_izq(2),
            Control::Espesor => fila_izq(3),
            Control::Cara => fila_izq(4),
            Control::Origen => fila_izq(5),
            Control::ZSeguro => fila_izq(6),
            Control::Sobrepasada => fila_izq(7),
            Control::OpNombre => fila_op(0, 0),
            Control::OpTipo => fila_op(0, 1),
            Control::OpCapa => fila_op(0, 2),
            Control::OpHerramienta => fila_op(0, 3),
            Control::OpProfundidad => fila_op(1, 0),
            Control::OpProfValor => fila_op(1, 1),
            Control::OpSentido => fila_op(1, 2),
            Control::OpActiva => fila_op(1, 3),
            Control::OpPasoLateral | Control::OpPuentes => fila_op(0, 4),
            Control::OpSobremetal => fila_op(1, 4),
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
        let sub = |t: &str, x: i32, y: i32| Rect::new(x, y, ancho_texto_con(t, &Fuente::NEGRITA), Fuente::NEGRITA.alto);
        lugares[2] = (fila::SUBTITULOS, sub(SUBTITULOS[0], area.x + 12, area.y + 58));
        lugares[3] = (fila::SUBTITULOS + 1, sub(SUBTITULOS[1], area.x + 12, area.y + 84 + 4 * ALTO_FILA + 4));
        lugares[4] = (fila::SUBTITULOS + 2, sub(SUBTITULOS[2], lista.x, area.y + 58));
        for (k, b) in Boton::TODOS.into_iter().enumerate() {
            lugares[5 + k] = (b.fila(), self.rect_boton(b));
        }
        lugares[11] = (fila::LISTA, lista);
        for (k, c) in CONTROLES.into_iter().enumerate() {
            let r = self.rect_control(c);
            lugares[12 + k] = (c.fila(), r);
            let x = if c.es_de_operacion() { r.x - 110 } else { r.x - 150 };
            lugares[31 + k] = (c.fila_nombre(), Rect::new(x, r.y + 7, (r.x - x - 4).max(0) as u32, Fuente::PEQUENA.alto));
        }
        let pie = Rect::new(area.x + 12, area.bottom() as i32 - 36, area.w.saturating_sub(24), Fuente::NORMAL.alto);
        lugares[50] = (fila::PIE, pie);
        lugares[51] = (fila::ERROR, pie);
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
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaProceso>) {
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
                    return (true, Some(RespuestaProceso::Cancelar));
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
                Some("borrar") => respuesta = self.boton(Boton::Borrar),
                Some("elegir") => {
                    if let Some(k) = self.d.elegido(fila::LISTA).filter(|&k| k < self.proceso.operaciones.len()) {
                        if k != self.elegida {
                            self.elegida = k;
                            self.cargar_operacion();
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

    fn boton(&mut self, b: Boton) -> Option<RespuestaProceso> {
        match b {
            Boton::Generar => return self.error.esta_vacio().then_some(RespuestaProceso::Generar),
            Boton::Cancelar => return Some(RespuestaProceso::Cancelar),
            Boton::Nueva => {
                let t = self.biblioteca.activa.or(self.biblioteca.en(0).map(|f| f.numero_t)).unwrap_or(1);
                if self.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::VACIO, t)).is_ok() {
                    self.elegida = self.proceso.operaciones.len() - 1;
                    self.cargar_operacion();
                    self.enfocar(Some(Control::OpTipo));
                } else {
                    self.error = TextoFijo::de("No entran más operaciones.");
                }
            }
            Boton::Subir | Boton::Bajar => {
                if let Some(j) = self.proceso.mover_operacion(self.elegida, if b == Boton::Subir { -1 } else { 1 }) {
                    self.elegida = j;
                    self.sincronizar_lista();
                }
            }
            Boton::Borrar => {
                if self.op().is_some() {
                    self.proceso.quitar_operacion(self.elegida);
                    self.elegida = self.elegida.min(self.proceso.operaciones.len().saturating_sub(1));
                    self.cargar_operacion();
                }
            }
        }
        None
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Los textos de la lista y de las opciones de la app.
    fn textos(&self) -> Textos {
        let mut x = Textos { filas: [TextoFijo::vacio(); MAX_OPERACIONES], capas: [TextoFijo::vacio(); MAX_CAPAS + 2], herramientas: [TextoFijo::vacio(); MAX_HERRAMIENTAS + 1] };
        for (i, (t, o)) in x.filas.iter_mut().zip(self.proceso.operaciones.iter()).enumerate() {
            let _ = write!(t, "{}. {}", i + 1, o.nombre.como_str());
            if !o.activa {
                t.agregar("  (no se incluye)");
            }
            let _ = write!(t, " · T{}", o.herramienta);
            match self.biblioteca.buscar(o.herramienta) {
                Some(f) => {
                    let mut b = [0u8; 48];
                    let _ = write!(t, " Ø{}", f.herramienta.diametro.escribir_corto(2, &mut b));
                }
                None => t.agregar(" (no existe)"),
            }
        }
        x.capas[0] = TextoFijo::de("Todas las capas");
        let mut nc = 1;
        for (t, c) in x.capas[1..].iter_mut().zip(self.capas.iter()) {
            t.agregar(if c.nombre.esta_en_blanco() { "(sin nombre)" } else { c.nombre.como_str() });
            let _ = write!(t, " · {}", c.figuras + c.puntos);
            nc += 1;
        }
        if let Some(o) = self.op() {
            if self.capa_de_la_op().is_none() {
                let _ = write!(x.capas[nc], "{} (no está en el dibujo)", o.capa.como_str());
            }
        }
        let mut nh = 0;
        for i in 0..self.biblioteca.len().min(MAX_HERRAMIENTAS) {
            if let Some(f) = self.biblioteca.en(i) {
                let _ = write!(x.herramientas[nh], "T{} {}", f.numero_t, f.herramienta.nombre.como_str());
                nh += 1;
            }
        }
        if let Some(o) = self.op() {
            if self.biblioteca.posicion(o.herramienta).is_none() {
                let _ = write!(x.herramientas[nh], "T{} (no existe)", o.herramienta);
            }
        }
        x
    }

    /// El pie sin error: la profundidad real de la operación elegida.
    fn pie(&self) -> TextoFijo<200> {
        let mut t: TextoFijo<200> = TextoFijo::vacio();
        let Some(o) = self.op() else {
            t.agregar("Sin operaciones: tocá \"Nueva\".");
            return t;
        };
        let mut b = [0u8; 48];
        if matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) && o.profundidad == Profundidad::Pasante {
            let sujeta = if o.puentes == 0 { "sin puentes, lo cortado se suelta" } else { "los puentes (6 × 2 mm) la dejan sujeta" };
            let _ = write!(t, "{}: corta a {} mm de profundidad; {sujeta}. F9 genera.", nombre_tipo(o.tipo), self.proceso.profundidad(o).escribir_corto(2, &mut b));
        } else {
            let baja = match self.biblioteca.buscar(o.herramienta) {
                Some(f) => self.proceso.profundidad_punta(o, &f.herramienta),
                None => self.proceso.profundidad(o),
            };
            let punta = if baja > self.proceso.profundidad(o) { " (con la punta de la broca)" } else { "" };
            let _ = write!(t, "{}: corta a {} mm de profundidad{punta}. Tab pasa al campo siguiente; F9 genera.", nombre_tipo(o.tipo), baja.escribir_corto(2, &mut b));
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
        // La raya bajo el título y la que separa el material de las operaciones.
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        s.fill_rect(Rect::new(area.x + ANCHO_IZQ + 12, area.y + 56, 1, area.h.saturating_sub(100)), p.borde());
        // Encima: la lista abierta de una desplegable.
        rustgraph_interfaz::capas::dibujar_listas_con(s, p, &self.d, &textos, &renglones);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use componentes::teclado::Distribucion;
    extern crate std;

    const AREA: Rect = Rect::new(20, 20, 1100, 680);

    fn ventana() -> VentanaProceso<'static> {
        let tensores = std::boxed::Box::leak(std::vec![TensorWidget::nuevo(); CAMPOS].into_boxed_slice());
        let mut capas: ListaFija<InfoCapa, MAX_CAPAS> = ListaFija::nueva();
        for (n, f) in [("CORTE", 1), ("AGUJEROS", 3)] {
            let _ = capas.agregar(InfoCapa { nombre: Nombre::nuevo(n), figuras: f, circulos: 0, puntos: 0 });
        }
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::default();
        let _ = pr.operaciones.agregar(Operacion::nueva(TipoOperacion::Perforado, Nombre::nuevo("AGUJEROS"), 4));
        let _ = pr.operaciones.agregar(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("CORTE"), 1));
        let mut v = VentanaProceso::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.ubicar(AREA);
        v.abrir(&pr, &capas, &b, "pieza.dxf");
        v
    }

    fn teclas(v: &mut VentanaProceso, ks: &[u32]) {
        for &k in ks {
            v.procesar(&Evento::TeclaPresionada(k), AREA);
            v.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    fn escribir(v: &mut VentanaProceso, c: Control, ks: &[u32]) {
        v.enfocar(Some(c));
        v.poner_texto(c, "");
        teclas(v, ks);
    }

    fn clic(v: &mut VentanaProceso, p: Point2D) -> Option<RespuestaProceso> {
        v.procesar(&Evento::MouseMove(p), AREA);
        let a = v.procesar(&Evento::MouseClick(p), AREA).1;
        v.procesar(&Evento::MouseSuelto(p), AREA).1.or(a)
    }

    fn apretar(v: &mut VentanaProceso, b: Boton) -> Option<RespuestaProceso> {
        let p = v.rect_boton(b).centro();
        clic(v, p)
    }

    #[test]
    fn carga_la_operacion_elegida() {
        let v = ventana();
        assert_eq!(v.indice(Control::OpCapa), 2, "AGUJEROS es la segunda capa (+1 por \"Todas\")");
        assert_eq!(v.indice(Control::OpHerramienta), 3, "T4 es la cuarta de la biblioteca");
        assert_eq!(v.indice(Control::OpTipo), 0);
        assert!(!v.visible(Control::OpPuentes) && !v.visible(Control::OpPasoLateral), "el perforado no lleva puentes");
        assert_eq!(v.textos().texto(Control::OpCapa.fila(), 0), "Todas las capas");
    }

    #[test]
    fn cada_control_cambia_solo_lo_suyo() {
        let mut v = ventana();
        // Capa que ya no está en el dibujo: lo dice, y cambiar el sentido no la toca.
        v.proceso.operacion_mut(0).unwrap().capa = Nombre::nuevo("VIEJA");
        v.cargar_operacion();
        assert_eq!(v.indice(Control::OpCapa), 3);
        assert_eq!(v.textos().texto(Control::OpCapa.fila(), 3), "VIEJA (no está en el dibujo)");
        v.enfocar(Some(Control::OpSentido));
        teclas(&mut v, &[codigo::ABAJO]);
        let o = v.op().unwrap();
        assert_eq!((o.sentido, o.capa.como_str()), (Sentido::Convencional, "VIEJA"));
        // Herramienta siguiente.
        v.enfocar(Some(Control::OpHerramienta));
        teclas(&mut v, &[codigo::ABAJO]);
        assert_eq!(v.op().unwrap().herramienta, 5);
        // Profundidad fija de 2,5.
        v.enfocar(Some(Control::OpProfundidad));
        teclas(&mut v, &[codigo::ABAJO]);
        assert!(v.visible(Control::OpProfValor));
        escribir(&mut v, Control::OpProfValor, &[3, 51, 6]); // "2,5"
        assert_eq!(v.op().unwrap().profundidad, Profundidad::Fija(Q64::de_fraccion(5, 2)));
        // Elegir «Todas las capas» con la lista abierta.
        v.enfocar(Some(Control::OpCapa));
        teclas(&mut v, &[codigo::ARRIBA, codigo::ARRIBA, codigo::ARRIBA]);
        assert_eq!(v.op().unwrap().capa, Nombre::VACIO);
        assert_eq!(v.indice(Control::OpCapa), 0, "la opción de más se fue");
    }

    #[test]
    fn material_valida_y_bloquea_generar() {
        let mut v = ventana();
        escribir(&mut v, Control::Espesor, &[11]); // "0"
        assert!(v.error().contains("Espesor"), "{}", v.error());
        assert_eq!(apretar(&mut v, Boton::Generar), None, "apagado no se toca");
        escribir(&mut v, Control::Espesor, &[3, 6]); // "25"
        assert_eq!(v.proceso.material.espesor, Q64::de_entero(25));
        assert_eq!(apretar(&mut v, Boton::Generar), Some(RespuestaProceso::Generar));
        // Los cantos de costado.
        v.enfocar(Some(Control::Cara));
        for _ in 0..7 {
            teclas(&mut v, &[codigo::ABAJO]);
        }
        assert_eq!((v.proceso.setup.cara, v.proceso.setup.lateral), (CaraMecanizado::Atras, true));
        // Enter en un campo pasa al siguiente.
        v.enfocar(Some(Control::Largo));
        teclas(&mut v, &[codigo::ENTER]);
        assert_eq!(v.foco(), Some(Control::Ancho));
    }

    #[test]
    fn lista_ordenar_y_dibujar() {
        let mut v = ventana();
        apretar(&mut v, Boton::Bajar);
        assert_eq!(v.elegida, 1);
        assert_eq!(v.proceso.operacion(1).unwrap().tipo, TipoOperacion::Perforado);
        assert!(!v.visible(Control::OpPuentes), "el perforado bajó con la elección: no lleva puentes");
        apretar(&mut v, Boton::Nueva);
        assert_eq!(v.proceso.operaciones.len(), 3);
        assert_eq!(v.foco(), Some(Control::OpTipo));
        apretar(&mut v, Boton::Borrar);
        assert_eq!(v.proceso.operaciones.len(), 2);
        // Un clic en la lista elige la operación.
        let l = v.rect_lista();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        clic(&mut v, Point2D::new(l.x + 40, l.y + alto / 2));
        assert_eq!(v.elegida, 0);
        assert!(v.visible(Control::OpPuentes), "el contorno lleva puentes");
        let (w, h) = (1200u32, 760u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            v.dibujar(&s, &pa, AREA);
        }
        // El puntero quieto en el fondo no pide dibujar.
        v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 30, AREA.bottom() as i32 - 60)), AREA);
        assert!(!v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 31, AREA.bottom() as i32 - 60)), AREA).0);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaProceso::Cancelar));
    }
}
