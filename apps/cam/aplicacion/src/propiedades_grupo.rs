//! Propiedades del grupo de máquina:
//! cuatro pestañas, **Archivos | Herramientas | Stock | Sujeción**, con Aceptar y Cancelar.
//!
//! Se edita una copia del grupo; Aceptar la devuelve solo si todo es válido
//! (el error se ve en la ventana, nunca se acepta a medias).
//!
//! Es una tabla del catálogo: el fondo, el título (dice la máquina), las cuatro pestañas, los
//! veinticinco controles (campos de una línea, casillas y listas desplegables, con su nombre al
//! lado; cada uno se ve solo en su pestaña, y en Sujeción solo los de la morsa o los de las
//! bridas), la línea del material (en Stock), la de la sujeción, el error y los botones
//! Cancelar y Aceptar. El foco pasa con Tab; Enter acepta y Esc cancela.

use crate::config::TextoFijo;
use crate::gestor::{CalculoAvance, GrupoMaquina};
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use cam_biblioteca::proceso::{Material, Origen, CARAS_MECANIZADO};
use cam_biblioteca::sujecion::{Sujecion, TipoSujecion, MARGEN, TIPOS_SUJECION};
use rustgraph_catalogo::{variante, widget};
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

const PESTANAS: [&str; 4] = ["Archivos", "Herramientas", "Stock", "Sujeción"];
const AVANCES: [CalculoAvance; 4] = [CalculoAvance::DeLaHerramienta, CalculoAvance::DelMaterial, CalculoAvance::PorDefecto, CalculoAvance::AMano];
const AVANCE_UI: &[&str] = &["De la herramienta", "Del material", "Por defecto", "A mano"];
const ORIGEN_UI: &[&str] = &["Esquina del material", "Centro del material"];
const CARA_UI: &[&str] = &["Arriba", "Abajo", "Frente", "Atrás", "Izquierda", "Derecha"];
const _: () = assert!(CARA_UI.len() == CARAS_MECANIZADO.len());
const SUJECION_UI: &[&str] = &["Ninguna", "Morsa", "Bridas"];
const _: () = assert!(SUJECION_UI.len() == TIPOS_SUJECION.len());
const CANTIDAD_UI: &[&str] = &["2: a la izquierda y a la derecha", "4: también adelante y atrás"];
/// Las condiciones de lo que se ve solo con la morsa o solo con las bridas.
const VER_MORSA: u8 = 6;
const VER_BRIDAS: u8 = 7;
/// Los orígenes de trabajo del control (1 = G54 … 6 = G59).
const ORIGEN_TRABAJO_UI: &[&str] = &cam_biblioteca::generador::ORIGENES;

/// Un control del formulario, en orden de tabulación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    NombreNc,
    Extension,
    Post,
    CiclosFijos,
    Avance,
    Secuencial,
    Repetidas,
    Programa,
    SecuenciaInicio,
    SecuenciaPaso,
    Origen,
    Cara,
    OrigenTrabajo,
    ZSeguro,
    Sobrepasada,
    Sobreespesor,
    Sujecion,
    MorsaAsoma,
    MorsaLargo,
    MorsaGrueso,
    BridaAlto,
    BridaLargo,
    BridaAncho,
    BridaEntra,
    BridaCantidad,
}

impl Control {
    const fn pestana(self) -> u8 {
        match self {
            Control::NombreNc | Control::Extension | Control::Post | Control::CiclosFijos => 0,
            Control::Avance | Control::Secuencial | Control::Repetidas | Control::Programa | Control::SecuenciaInicio | Control::SecuenciaPaso => 1,
            Control::Origen | Control::Cara | Control::OrigenTrabajo | Control::ZSeguro | Control::Sobrepasada | Control::Sobreespesor => 2,
            _ => 3,
        }
    }
    /// La condición con que se ve: la de su pestaña, o la de la morsa o las bridas.
    const fn vista(self) -> u8 {
        match self {
            Control::MorsaAsoma | Control::MorsaLargo | Control::MorsaGrueso => VER_MORSA,
            Control::BridaAlto | Control::BridaLargo | Control::BridaAncho | Control::BridaEntra | Control::BridaCantidad => VER_BRIDAS,
            _ => self.pestana(),
        }
    }
    /// Índice del campo de texto, si es uno.
    const fn campo(self) -> Option<usize> {
        match self {
            Control::NombreNc => Some(0),
            Control::Extension => Some(1),
            Control::Post => Some(2),
            Control::Programa => Some(3),
            Control::SecuenciaInicio => Some(4),
            Control::SecuenciaPaso => Some(5),
            Control::ZSeguro => Some(6),
            Control::Sobrepasada => Some(7),
            Control::Sobreespesor => Some(8),
            Control::MorsaAsoma => Some(9),
            Control::MorsaLargo => Some(10),
            Control::MorsaGrueso => Some(11),
            Control::BridaAlto => Some(12),
            Control::BridaLargo => Some(13),
            Control::BridaAncho => Some(14),
            Control::BridaEntra => Some(15),
            _ => None,
        }
    }
    /// ¿Es una casilla (sí o no)?
    const fn casilla(self) -> bool {
        matches!(self, Control::CiclosFijos | Control::Secuencial | Control::Repetidas)
    }
    /// Las opciones de la lista desplegable (los demás no tienen).
    const fn opciones(self) -> &'static [&'static str] {
        match self {
            Control::Avance => AVANCE_UI,
            Control::Origen => ORIGEN_UI,
            Control::Cara => CARA_UI,
            Control::OrigenTrabajo => ORIGEN_TRABAJO_UI,
            Control::Sujecion => SUJECION_UI,
            Control::BridaCantidad => CANTIDAD_UI,
            _ => &[],
        }
    }
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::NombreNc => "Nombre del programa",
            Control::Extension => "Extensión",
            Control::Post => "Post",
            Control::CiclosFijos => "Perforados con ciclos fijos (G81…)",
            Control::Avance => "Cálculo de avances",
            Control::Secuencial => "Numerar herramientas en orden",
            Control::Repetidas => "Avisar números repetidos",
            Control::Programa => "Número de programa",
            Control::SecuenciaInicio => "Secuencia: inicio",
            Control::SecuenciaPaso => "Secuencia: paso",
            Control::Origen => "Cero de pieza",
            Control::Cara => "Cara a mecanizar",
            Control::OrigenTrabajo => "Origen de trabajo",
            Control::ZSeguro => "Z seguro (mm)",
            Control::Sobrepasada => "Sobrepasada (mm)",
            Control::Sobreespesor => "Sobreespesor arriba (mm)",
            Control::Sujecion => "Con qué se agarra el bloque",
            Control::MorsaAsoma => "Asoma arriba de la morsa (mm)",
            Control::MorsaLargo => "Largo de las mordazas (mm)",
            Control::MorsaGrueso => "Grueso de cada mordaza (mm)",
            Control::BridaAlto => "Alto sobre la cara (mm)",
            Control::BridaLargo => "Largo de cada brida (mm)",
            Control::BridaAncho => "Ancho de cada brida (mm)",
            Control::BridaEntra => "Entra sobre el bloque (mm)",
            Control::BridaCantidad => "Cuántas bridas",
        }
    }
    /// La fila del control en la tabla y la de su nombre.
    const fn fila(self) -> u8 {
        fila::CONTROLES + self as u8
    }
    const fn fila_nombre(self) -> u8 {
        fila::NOMBRES + self as u8
    }
}

const CONTROLES: [Control; 25] = [
    Control::NombreNc,
    Control::Extension,
    Control::Post,
    Control::CiclosFijos,
    Control::Avance,
    Control::Secuencial,
    Control::Repetidas,
    Control::Programa,
    Control::SecuenciaInicio,
    Control::SecuenciaPaso,
    Control::Origen,
    Control::Cara,
    Control::OrigenTrabajo,
    Control::ZSeguro,
    Control::Sobrepasada,
    Control::Sobreespesor,
    Control::Sujecion,
    Control::MorsaAsoma,
    Control::MorsaLargo,
    Control::MorsaGrueso,
    Control::BridaAlto,
    Control::BridaLargo,
    Control::BridaAncho,
    Control::BridaEntra,
    Control::BridaCantidad,
];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaPropiedades {
    Aceptar,
    Cancelar,
}

/// Las filas de la tabla.
mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    /// La franja de las pestañas y sus cuatro pestañas.
    pub const PESTANAS: u8 = 2;
    #[cfg(test)]
    pub const PESTANA: u8 = 3;
    /// Los controles, en el orden de `CONTROLES`.
    pub const CONTROLES: u8 = PESTANAS + 1 + super::PESTANAS.len() as u8;
    /// Sus nombres, en el mismo orden.
    pub const NOMBRES: u8 = CONTROLES + super::CONTROLES.len() as u8;
    pub const MATERIAL: u8 = NOMBRES + super::CONTROLES.len() as u8;
    /// Lo que hace la sujeción elegida (en Sujeción).
    pub const SUJECION: u8 = MATERIAL + 1;
    pub const ERROR: u8 = SUJECION + 1;
    pub const CANCELAR: u8 = ERROR + 1;
    pub const ACEPTAR: u8 = CANCELAR + 1;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = fila::ACEPTAR as usize + 1;
const N: usize = CAMPOS;
/// Las opciones de las seis listas desplegables.
const O: usize = AVANCE_UI.len() + ORIGEN_UI.len() + CARA_UI.len() + ORIGEN_TRABAJO_UI.len() + SUJECION_UI.len() + CANTIDAD_UI.len();

const FUNCIONES: [&str; 7] = ["pestana_0", "pestana_1", "pestana_2", "pestana_3", "cancelar", "aceptar", "cambio"];
const CONDICIONES: [&str; 8] = ["pestana_0", "pestana_1", "pestana_2", "pestana_3", "sin_error", "hay_error", "ver_morsa", "ver_bridas"];
const TEXTOS: [&str; 4] = ["titulo", "material", "sujecion", "error"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Donde se declara todo (en marcha, el lugar de verdad lo pone `ubicar`).
const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

/// La tabla de la ventana.
static TABLA: Relaciones<N, O> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([Q64(0), Q64(0), q(700), q(560)]), ""));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("titulo"));
    declarar(r.variante(variante::NEGRITA));
    let franja = declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En([Q64(0), Q64(0), q(660), q(30)]), ""));
    declarar(r.variante(variante::PESTANA));
    let mut k = 0;
    while k < PESTANAS.len() {
        declarar(r.agregar(widget::HERRAMIENTA, PESTANAS[k], Lugar::Dentro { de: franja, ancho: Q64(0), alto: Q64(0) }, FUNCIONES[k]));
        declarar(r.variante(variante::PESTANA));
        declarar(r.activo_si(CONDICIONES[k]));
        k += 1;
    }
    let mut i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        if c.campo().is_some() {
            declarar(r.agregar(widget::LINEA, "", CERO, ""));
        } else if c.casilla() {
            declarar(r.agregar(widget::CASILLA, "", CERO, "cambio"));
        } else {
            declarar(r.agregar(widget::DESPLEGABLE, c.etiqueta(), CERO, "cambio"));
            let ops = c.opciones();
            let mut k = 0;
            while k < ops.len() {
                declarar(r.opcion(Opcion::nueva(ops[k], "")));
                k += 1;
            }
        }
        declarar(r.ver(CONDICIONES[c.vista() as usize]));
        i += 1;
    }
    i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        declarar(r.agregar(widget::ETIQUETA, c.etiqueta(), CERO, ""));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver(CONDICIONES[c.vista() as usize]));
        i += 1;
    }
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("material"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("pestana_2"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("sujecion"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("pestana_3"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::DESTRUCTIVO));
    declarar(r.ver("hay_error"));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Aceptar", CERO, "aceptar"));
    declarar(r.variante(variante::SUGERIDO));
    r
};

pub struct VentanaPropiedades<'a> {
    pub grupo: GrupoMaquina,
    material: Material,
    pestana: u8,
    d: Director<'static, &'a mut [TensorWidget], N, O>,
    area: Rect,
    puntero: Point2D,
    teclado: Teclado,
    error: TextoFijo<160>,
}

fn texto_q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(4, &mut b))
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

impl<'a> VentanaPropiedades<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, grupo: GrupoMaquina, material: Material, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana de propiedades no se pudo cargar: {t}")
            }
        };
        Self { grupo, material, pestana: 0, d, area: Rect::new(0, 0, 0, 0), puntero: Point2D::new(-1, -1), teclado, error: TextoFijo::vacio() }
    }

    /// Abre con una copia del grupo, en la pestaña `pestana` (0 archivos, 1 herramientas, 2 stock,
    /// 3 sujeción).
    pub fn abrir(&mut self, grupo: &GrupoMaquina, material: Material, pestana: u8) {
        self.grupo = *grupo;
        self.material = material;
        self.pestana = pestana.min(3);
        self.error = TextoFijo::vacio();
        // El título cambia con la máquina: se vuelve a ubicar.
        let area = self.area;
        self.area = Rect::new(0, 0, 0, 0);
        self.ubicar(area);
        let g = self.grupo;
        let num = |v: u32| {
            let mut t: TextoFijo<32> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            t
        };
        let textos: [TextoFijo<32>; 6] = [num(g.herramientas.programa), num(g.herramientas.secuencia_inicio), num(g.herramientas.secuencia_paso), texto_q(g.stock.z_seguro), texto_q(g.stock.sobrepasada), texto_q(g.stock.sobreespesor)];
        self.poner_texto(0, g.archivos.nombre_nc.como_str());
        self.poner_texto(1, g.archivos.extension.como_str());
        self.poner_texto(2, g.archivos.post.como_str());
        for (k, t) in textos.iter().enumerate() {
            self.poner_texto(3 + k as u8, t.como_str());
        }
        self.poner_valor(Control::CiclosFijos, g.archivos.ciclos_fijos as usize);
        self.poner_valor(Control::Secuencial, g.herramientas.secuencial as usize);
        self.poner_valor(Control::Repetidas, g.herramientas.avisar_repetidas as usize);
        self.poner_valor(Control::Avance, AVANCES.iter().position(|a| *a == g.herramientas.avance).unwrap_or(0));
        self.poner_valor(Control::Origen, (g.stock.origen == Origen::Centro) as usize);
        self.poner_valor(Control::Cara, CARAS_MECANIZADO.iter().position(|c| *c == g.stock.cara).unwrap_or(0));
        self.poner_valor(Control::OrigenTrabajo, g.stock.origen_trabajo.clamp(1, 6) as usize - 1);
        // La sujeción: la del grupo en los campos de su tipo y la de siempre en los del otro (así,
        // al cambiar de tipo, los campos ya tienen algo).
        let su = g.stock.sujecion;
        let de = |t: TipoSujecion| if su.tipo == t { su } else { Sujecion::de_tipo(t) };
        let (m, b) = (de(TipoSujecion::Morsa), de(TipoSujecion::Bridas));
        for (c, v) in [(Control::MorsaAsoma, m.alto), (Control::MorsaLargo, m.largo), (Control::MorsaGrueso, m.ancho), (Control::BridaAlto, b.alto), (Control::BridaLargo, b.largo), (Control::BridaAncho, b.ancho), (Control::BridaEntra, b.entra)] {
            if let Some(i) = c.campo() {
                self.poner_texto(i as u8, texto_q(v).como_str());
            }
        }
        self.poner_valor(Control::Sujecion, TIPOS_SUJECION.iter().position(|t| *t == su.tipo).unwrap_or(0));
        self.poner_valor(Control::BridaCantidad, (b.cantidad == 4) as usize);
        self.d.sin_foco();
        self.refrescar();
    }

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    /// Una vuelta sin suceso: lo que cambió (la pestaña, el error) se ve ya.
    fn refrescar(&mut self) {
        let e = rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    fn condiciones(&self) -> u128 {
        let sin_error = self.error.esta_vacio();
        let (en_sujecion, tipo) = (self.pestana == 3, self.grupo.stock.sujecion.tipo);
        let ver = |t: TipoSujecion, bit: u8| ((en_sujecion && tipo == t) as u128) << bit;
        1 << self.pestana | (sin_error as u128) << 4 | (!sin_error as u128) << 5 | ver(TipoSujecion::Morsa, VER_MORSA) | ver(TipoSujecion::Bridas, VER_BRIDAS)
    }

    // ── Lo que guardan los tensores ──────────────────────────────────

    /// El control del campo de texto `i`.
    fn control_campo(i: u8) -> Control {
        CONTROLES.into_iter().find(|c| c.campo() == Some(i as usize)).unwrap_or(Control::NombreNc)
    }

    /// Lo escrito en el campo `i`.
    fn linea(&self, i: u8) -> CampoLinea {
        self.d.linea(Self::control_campo(i).fila()).unwrap_or_else(CampoLinea::nuevo)
    }

    /// `false` si no entra (más de 255 bytes; lo de la app ya viene acotado).
    fn poner_texto(&mut self, i: u8, texto: &str) -> bool {
        self.d.poner_texto(Self::control_campo(i).fila(), texto).is_ok()
    }

    /// La opción elegida (o 0/1 de una casilla).
    fn valor(&self, c: Control) -> usize {
        self.d.valor(c.fila()).map_or(0, |v| v.piso().max(0) as usize)
    }

    fn poner_valor(&mut self, c: Control, v: usize) {
        let _ = self.d.poner_valor(c.fila(), Q64::de_entero(v as i64));
    }

    /// El grupo ← las casillas y las listas (siempre valen).
    fn leer_opciones(&mut self) {
        let (ciclos, secuencial, repetidas) = (self.valor(Control::CiclosFijos) != 0, self.valor(Control::Secuencial) != 0, self.valor(Control::Repetidas) != 0);
        let avance = AVANCES[self.valor(Control::Avance).min(AVANCES.len() - 1)];
        let origen = if self.valor(Control::Origen) == 1 { Origen::Centro } else { Origen::Esquina };
        let cara = CARAS_MECANIZADO[self.valor(Control::Cara).min(CARAS_MECANIZADO.len() - 1)];
        let origen_trabajo = self.valor(Control::OrigenTrabajo).min(5) as u8 + 1;
        let sujecion = TIPOS_SUJECION[self.valor(Control::Sujecion).min(TIPOS_SUJECION.len() - 1)];
        let g = &mut self.grupo;
        // Solo el tipo (para ver sus campos); las medidas pasan al aceptar.
        if g.stock.sujecion.tipo != sujecion {
            g.stock.sujecion = Sujecion { tipo: sujecion, ..g.stock.sujecion };
        }
        g.archivos.ciclos_fijos = ciclos;
        g.herramientas.secuencial = secuencial;
        g.herramientas.avisar_repetidas = repetidas;
        g.herramientas.avance = avance;
        g.stock.origen = origen;
        g.stock.cara = cara;
        g.stock.origen_trabajo = origen_trabajo;
    }

    /// ¿Hay una lista desplegable abierta? (Escape y Enter son de ella, no de la ventana.)
    fn lista_abierta(&self) -> bool {
        CONTROLES.into_iter().any(|c| !c.opciones().is_empty() && self.d.tensor(c.fila()).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// Pasa los campos al grupo. `false` (con el error) si algo no vale.
    fn aplicar(&mut self) -> bool {
        self.leer_opciones();
        self.error = TextoFijo::vacio();
        let campos: [CampoLinea; 16] = core::array::from_fn(|i| self.linea(i as u8));
        let texto = |i: usize| campos[i].texto().trim();
        let entero = |i: usize, que: &str| -> Result<u32, TextoFijo<160>> {
            texto(i).parse::<u32>().map_err(|_| {
                let mut e: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(e, "{que}: tiene que ser un número entero.");
                e
            })
        };
        let medida = |i: usize, que: &str| -> Result<Q64, TextoFijo<160>> {
            Q64::leer(sin_coma(texto(i)).como_bytes()).ok_or_else(|| {
                let mut e: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(e, "{que}: no es una medida válida.");
                e
            })
        };
        let resultado = (|| {
            let ext = texto(1);
            if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(TextoFijo::de("Extensión: solo letras y números (sin punto), por ejemplo «nc»."));
            }
            let programa = entero(3, "Número de programa")?;
            let inicio = entero(4, "Secuencia: inicio")?;
            let paso = entero(5, "Secuencia: paso")?;
            if paso == 0 {
                return Err(TextoFijo::de("Secuencia: el paso no puede ser cero."));
            }
            let z = medida(6, "Z seguro")?;
            if z <= Q64::CERO {
                return Err(TextoFijo::de("Z seguro: tiene que estar arriba de la pieza (mayor que cero)."));
            }
            let sobre = medida(7, "Sobrepasada")?;
            if sobre < Q64::CERO {
                return Err(TextoFijo::de("Sobrepasada: no puede ser negativa."));
            }
            // Vacío = 0 (la cara de arriba del material ya es la de la pieza).
            let espesor = if texto(8).is_empty() { Q64::CERO } else { medida(8, "Sobreespesor arriba")? };
            if espesor < Q64::CERO {
                return Err(TextoFijo::de("Sobreespesor arriba: no puede ser negativo."));
            }
            if espesor >= z {
                return Err(TextoFijo::de("Sobreespesor arriba: tiene que quedar debajo del Z seguro."));
            }
            let sujecion = self.sujecion_escrita(espesor, &medida)?;
            Ok((programa, inicio, paso, z, sobre, espesor, sujecion))
        })();
        match resultado {
            Ok((programa, inicio, paso, z, sobre, espesor, sujecion)) => {
                let g = &mut self.grupo;
                g.archivos.nombre_nc = TextoFijo::de(texto(0));
                g.archivos.extension = TextoFijo::de(texto(1));
                g.archivos.post = TextoFijo::de(texto(2));
                g.herramientas.programa = programa;
                g.herramientas.secuencia_inicio = inicio;
                g.herramientas.secuencia_paso = paso;
                g.stock.z_seguro = z;
                g.stock.sobrepasada = sobre;
                g.stock.sobreespesor = espesor;
                g.stock.sujecion = sujecion;
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }

    /// La sujeción de los campos del tipo elegido, si agarra el bloque (con `espesor` de
    /// sobreespesor arriba).
    fn sujecion_escrita(&self, espesor: Q64, medida: &dyn Fn(usize, &str) -> Result<Q64, TextoFijo<160>>) -> Result<Sujecion, TextoFijo<160>> {
        let tipo = self.grupo.stock.sujecion.tipo;
        let campo = |c: Control| medida(c.campo().unwrap_or(0), c.etiqueta().split(" (").next().unwrap_or(""));
        let s = match tipo {
            TipoSujecion::Ninguna => Sujecion::NINGUNA,
            TipoSujecion::Morsa => Sujecion { alto: campo(Control::MorsaAsoma)?, largo: campo(Control::MorsaLargo)?, ancho: campo(Control::MorsaGrueso)?, ..Sujecion::MORSA },
            TipoSujecion::Bridas => Sujecion {
                alto: campo(Control::BridaAlto)?,
                largo: campo(Control::BridaLargo)?,
                ancho: campo(Control::BridaAncho)?,
                entra: campo(Control::BridaEntra)?,
                cantidad: if self.valor(Control::BridaCantidad) == 1 { 4 } else { 2 },
                ..Sujecion::BRIDAS
            },
        };
        s.validar(self.caja_bloque(espesor)).map_err(|e| {
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(t, "Sujeción: {}.", e.mensaje());
            t
        })?;
        Ok(s)
    }

    /// El bloque, con la esquina en el cero (la sujeción no depende de dónde está el cero).
    fn caja_bloque(&self, sobreespesor: Q64) -> motor::q64::Caja3 {
        let m = &self.material;
        motor::q64::Caja3::new(motor::q64::Punto3::new(Q64::CERO, Q64::CERO, -m.espesor), motor::q64::Punto3::new(m.largo, m.ancho, sobreespesor))
    }

    /// Lo que hace la sujeción elegida.
    fn texto_sujecion(&self) -> TextoFijo<160> {
        let su = self.grupo.stock.sujecion;
        let mut t: TextoFijo<160> = TextoFijo::vacio();
        match su.tipo {
            TipoSujecion::Ninguna => t.agregar("Sin nada que esquivar (pegado, al vacío o atornillado por abajo)."),
            TipoSujecion::Morsa => t.agregar("Las mordazas aprietan adelante y atrás, centradas. Verificar marca lo que las toque."),
            TipoSujecion::Bridas => {
                // Lo escrito, si es una medida; si no, lo del grupo.
                let alto = Q64::leer(sin_coma(self.linea(Control::BridaAlto.campo().unwrap_or(0) as u8).texto().trim()).como_bytes()).unwrap_or(su.alto);
                let _ = write!(t, "Los retiros pasan a Z{} o más arriba (el alto + {}). Verificar marca lo que las toque.", texto_q(self.grupo.stock.sobreespesor.max(Q64::CERO) + alto + MARGEN).como_str(), texto_q(MARGEN).como_str());
            }
        }
        t
    }

    // ── Disposición (la de siempre) ──────────────────────────────────

    fn titulo(&self) -> TextoFijo<64> {
        let mut t: TextoFijo<64> = TextoFijo::vacio();
        let _ = write!(t, "Propiedades del grupo de máquina - {}", self.grupo.nombre_maquina.como_str());
        t
    }

    fn texto_material(&self) -> TextoFijo<128> {
        let m = &self.material;
        let mut t: TextoFijo<128> = TextoFijo::vacio();
        let _ = write!(t, "Material: {} · {} × {} × {} mm (se cambia en la pestaña Material)", m.nombre.como_str(), texto_q(m.largo).como_str(), texto_q(m.ancho).como_str(), texto_q(m.espesor).como_str());
        t
    }

    fn rect_control(&self, c: Control) -> Rect {
        // Los de la morsa y los de las bridas, debajo de la lista del tipo, en los mismos renglones.
        let debajo = matches!(c.vista(), VER_MORSA | VER_BRIDAS) as i32;
        let fila = debajo + CONTROLES.iter().filter(|o| o.vista() == c.vista()).position(|o| *o == c).unwrap_or(0) as i32;
        let x = self.area.x + 250;
        let w = (self.area.w as i32 - 270).clamp(80, 320) as u32;
        let y = self.area.y + 110 + fila * 40;
        if c.casilla() {
            Rect::new(x, y + 2, 20, 20)
        } else {
            Rect::new(x, y, w, 30)
        }
    }

    fn rect_boton(&self, aceptar: bool) -> Rect {
        let (w, h) = (110u32, 34u32);
        let y = self.area.bottom() as i32 - h as i32 - 16;
        let x = self.area.right() as i32 - 16 - w as i32 - if aceptar { 0 } else { w as i32 + 10 };
        Rect::new(x, y, w, h)
    }

    /// Dónde quedó la fila `e` (la pone el director: las pestañas se reparten la franja).
    #[cfg(test)]
    fn rect_fila(&self, e: u8) -> Rect {
        let Some(t) = self.d.tensor(e) else { return Rect::new(0, 0, 0, 0) };
        let [x, y, w, h] = t.rect(rustgraph_logica::tensor::Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
    }

    /// Pone cada cosa en su lugar dentro de `area` (solo si cambió; sin lugar, queda donde
    /// estaba). Las pestañas van dentro de su franja: las pone el director.
    fn ubicar(&mut self, area: Rect) {
        if area.w == 0 || area.h == 0 || area == self.area {
            return;
        }
        self.area = area;
        let mut lugares = [(fila::FONDO, area); N - PESTANAS.len()];
        let w = ancho_texto_con(self.titulo().como_str(), &Fuente::NEGRITA) as i32;
        lugares[1] = (fila::TITULO, Rect::new(area.x + (area.w as i32 - w) / 2, area.y + 14, w as u32, Fuente::NEGRITA.alto));
        lugares[2] = (fila::PESTANAS, Rect::new(area.x + 20, area.y + 56, area.w.saturating_sub(40), 30));
        for (k, c) in CONTROLES.into_iter().enumerate() {
            let r = self.rect_control(c);
            lugares[3 + k] = (c.fila(), r);
            let y = if c.casilla() { r.y + 2 } else { r.y + 7 };
            lugares[3 + CONTROLES.len() + k] = (c.fila_nombre(), Rect::new(area.x + 24, y, 220, Fuente::PEQUENA.alto));
        }
        let b = self.rect_boton(true);
        let resto = [
            (fila::MATERIAL, Rect::new(area.x + 24, area.y + 110 + 6 * 40 + 8, area.w.saturating_sub(48), Fuente::PEQUENA.alto)),
            (fila::SUJECION, Rect::new(area.x + 24, area.y + 110 + 6 * 40 + 8, area.w.saturating_sub(48), Fuente::PEQUENA.alto)),
            (fila::ERROR, Rect::new(area.x + 32, b.y - 37, area.w.saturating_sub(64), Fuente::NORMAL.alto)),
            (fila::CANCELAR, self.rect_boton(false)),
            (fila::ACEPTAR, b),
        ];
        lugares[3 + 2 * CONTROLES.len()..].copy_from_slice(&resto);
        for (e, r) in lugares {
            // Cada uno va suelto: siempre entra (la lista de una desplegable, si no cabe hasta
            // el pie, queda donde estaba).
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
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaPropiedades>) {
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
                if !self.lista_abierta() {
                    match k {
                        codigo::ESC => return (true, Some(RespuestaPropiedades::Cancelar)),
                        codigo::ENTER | codigo::KP_ENTER => return (true, self.aceptar()),
                        _ => {}
                    }
                }
            }
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => self.puntero = p,
            _ => {}
        }
        let antes = self.foto();
        let s = self.d.vuelta(&rustgraph_logica::Entrada::de_evento(ev, self.puntero).con_teclado(self.teclado), self.condiciones());
        let mut respuesta = None;
        let mut corrio = [0u16; 8];
        let n = s.funciones().len().min(corrio.len());
        corrio[..n].copy_from_slice(&s.funciones()[..n]);
        for &f in &corrio[..n] {
            match f {
                0..=3 => {
                    if f as u8 != self.pestana {
                        self.pestana = f as u8;
                        self.d.sin_foco();
                    }
                }
                _ => match FUNCIONES.get(f as usize).copied() {
                    Some("cancelar") => respuesta = Some(RespuestaPropiedades::Cancelar),
                    Some("aceptar") => respuesta = self.aceptar(),
                    _ => {}
                },
            }
        }
        self.leer_opciones();
        self.refrescar();
        let movio = matches!(ev, Evento::MouseMove(_));
        (!movio || antes != self.foto() || respuesta.is_some(), respuesta)
    }

    fn aceptar(&mut self) -> Option<RespuestaPropiedades> {
        let ok = self.aplicar();
        self.refrescar();
        ok.then_some(RespuestaPropiedades::Aceptar)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.ubicar(area);
        self.refrescar();
        let (titulo, material, sujecion) = (self.titulo(), self.texto_material(), self.texto_sujecion());
        let textos = [titulo.como_str(), material.como_str(), sujecion.como_str(), self.error.como_str()];
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &rustgraph_interfaz::capas::SinRenglones);
        // La raya bajo el título.
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        // Encima: la lista abierta de una desplegable.
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &textos);
    }
}

/// «12,5» → «12.5», sin alloc.
pub(crate) fn sin_coma(t: &str) -> TextoFijo<32> {
    let mut r: TextoFijo<32> = TextoFijo::vacio();
    for ch in t.chars() {
        let mut b = [0u8; 4];
        r.agregar(if ch == ',' { "." } else { ch.encode_utf8(&mut b) });
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gestor::TipoMaquina;
    use cam_biblioteca::proceso::{CaraMecanizado, Proceso};
    use componentes::teclado::Distribucion;
    extern crate std;

    const AREA: Rect = Rect::new(0, 0, 700, 560);

    fn ventana() -> VentanaPropiedades<'static> {
        let g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaPropiedades::nueva(Teclado::nuevo(Distribucion::Latinoamerica), g, Proceso::default().material, tensores);
        v.ubicar(AREA);
        v.abrir(&g, Proceso::default().material, 0);
        v
    }

    fn escribir(v: &mut VentanaPropiedades, c: Control, t: &str) {
        assert!(v.poner_texto(c.campo().unwrap() as u8, t));
    }

    fn clic(v: &mut VentanaPropiedades, p: Point2D) -> Option<RespuestaPropiedades> {
        v.procesar(&Evento::MouseMove(p), AREA);
        let a = v.procesar(&Evento::MouseClick(p), AREA).1;
        v.procesar(&Evento::MouseSuelto(p), AREA).1.or(a)
    }

    fn tecla(v: &mut VentanaPropiedades, k: u32) -> Option<RespuestaPropiedades> {
        let r = v.procesar(&Evento::TeclaPresionada(k), AREA).1;
        v.procesar(&Evento::TeclaLiberada(k), AREA);
        r
    }

    fn visible(v: &VentanaPropiedades, e: u8) -> bool {
        v.d.tensor(e).is_some_and(|t| t.visible())
    }

    #[test]
    fn valida_antes_de_aceptar() {
        let mut v = ventana();
        escribir(&mut v, Control::Extension, ".nc");
        assert!(!v.aplicar());
        assert!(v.error().contains("Extensión"));
        escribir(&mut v, Control::Extension, "tap");
        escribir(&mut v, Control::ZSeguro, "0");
        assert!(!v.aplicar() && v.error().contains("Z seguro"));
        escribir(&mut v, Control::ZSeguro, "12,5");
        escribir(&mut v, Control::SecuenciaPaso, "0");
        assert!(!v.aplicar() && v.error().contains("paso"));
        // Con error, Aceptar no cierra y el error se ve.
        let b = v.rect_boton(true).centro();
        assert_eq!(clic(&mut v, b), None);
        assert!(visible(&v, fila::ERROR));
        escribir(&mut v, Control::SecuenciaPaso, "5");
        escribir(&mut v, Control::NombreNc, "tapa 3");
        assert_eq!(clic(&mut v, b), Some(RespuestaPropiedades::Aceptar), "{}", v.error());
        assert!(!visible(&v, fila::ERROR));
        assert_eq!(v.grupo.archivos.extension.como_str(), "tap");
        assert_eq!(v.grupo.archivos.nombre_nc.como_str(), "tapa 3");
        assert_eq!(v.grupo.stock.z_seguro, Q64::de_fraccion(25, 2));
        assert_eq!(v.grupo.herramientas.secuencia_paso, 5);
        assert_eq!(v.grupo.stock.sobreespesor, Q64::CERO, "de fábrica, sin sobreespesor");
        // El sobreespesor de arriba: una medida, no negativa y debajo del Z seguro; vacío es 0.
        for (t, error) in [("x", "Sobreespesor"), ("-1", "negativo"), ("12,5", "Z seguro")] {
            escribir(&mut v, Control::Sobreespesor, t);
            assert!(!v.aplicar() && v.error().contains(error), "{t}: {}", v.error());
        }
        escribir(&mut v, Control::Sobreespesor, "1,5");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.stock.sobreespesor, Q64::de_fraccion(3, 2));
        escribir(&mut v, Control::Sobreespesor, "");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.stock.sobreespesor, Q64::CERO);
    }

    #[test]
    fn se_escribe_tecleando_con_acentos() {
        let mut v = ventana();
        escribir(&mut v, Control::NombreNc, "");
        // Un clic en el campo le da el foco; la tecla muerta y la «e» dan «é».
        let r = v.rect_control(Control::NombreNc).centro();
        clic(&mut v, r);
        assert!(v.d.tiene_foco(Control::NombreNc.fila()));
        for k in [26, 18, 30] {
            tecla(&mut v, k);
        }
        assert_eq!(v.linea(0).texto(), "éa");
        // Retroceso borra la última; Tab pasa a la extensión.
        tecla(&mut v, codigo::RETROCESO);
        assert_eq!(v.linea(0).texto(), "é");
        tecla(&mut v, codigo::TAB);
        assert!(v.d.tiene_foco(Control::Extension.fila()));
        // Enter acepta.
        assert_eq!(tecla(&mut v, codigo::ENTER), Some(RespuestaPropiedades::Aceptar), "{}", v.error());
        assert_eq!(v.grupo.archivos.nombre_nc.como_str(), "é");
    }

    #[test]
    fn pestanas_casillas_y_listas() {
        let mut v = ventana();
        // Cada control se ve solo en su pestaña.
        assert!(visible(&v, Control::NombreNc.fila()) && !visible(&v, Control::Origen.fila()) && !visible(&v, fila::MATERIAL));
        let t = v.rect_fila(fila::PESTANA + 2).centro();
        clic(&mut v, t);
        assert_eq!(v.pestana, 2);
        assert!(!visible(&v, Control::NombreNc.fila()) && visible(&v, Control::Origen.fila()) && visible(&v, fila::MATERIAL));
        assert!(v.d.tensor(fila::PESTANA + 2).is_some_and(|t| t.bits(c0::ESTADO) & estado::ACTIVO != 0), "la elegida se ve encendida");
        // La lista del cero de pieza: un clic la abre y Esc la cierra (no cierra la ventana).
        let origen = v.rect_control(Control::Origen).centro();
        clic(&mut v, origen);
        assert!(v.lista_abierta());
        assert_eq!(tecla(&mut v, codigo::ESC), None, "Esc es de la lista abierta");
        assert!(!v.lista_abierta());
        // Con el foco, las flechas eligen.
        assert!(v.d.enfocar(Control::Origen.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert_eq!(v.grupo.stock.origen, Origen::Centro);
        assert!(v.d.enfocar(Control::Cara.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert_eq!(v.grupo.stock.cara, CaraMecanizado::Abajo);
        // La casilla de numerar en orden se destilda con un clic.
        let t = v.rect_fila(fila::PESTANA + 1).centro();
        clic(&mut v, t);
        assert!(v.grupo.herramientas.secuencial);
        let sec = v.rect_control(Control::Secuencial).centro();
        clic(&mut v, sec);
        assert!(!v.grupo.herramientas.secuencial);
        let b = v.rect_boton(true).centro();
        assert_eq!(clic(&mut v, b), Some(RespuestaPropiedades::Aceptar));
        assert!(!v.grupo.herramientas.secuencial && v.grupo.stock.origen == Origen::Centro);
        assert_eq!(tecla(&mut v, codigo::ESC), Some(RespuestaPropiedades::Cancelar));
        let b = v.rect_boton(false).centro();
        assert_eq!(clic(&mut v, b), Some(RespuestaPropiedades::Cancelar));
    }

    #[test]
    fn la_sujecion() {
        let mut v = ventana();
        let t = v.rect_fila(fila::PESTANA + 3).centro();
        clic(&mut v, t);
        assert_eq!(v.pestana, 3);
        // Sin sujeción: solo la lista y lo que hace.
        assert!(visible(&v, Control::Sujecion.fila()) && visible(&v, fila::SUJECION));
        assert!(!visible(&v, Control::MorsaAsoma.fila()) && !visible(&v, Control::BridaAlto.fila()));
        assert!(v.texto_sujecion().como_str().contains("Sin nada"));
        // La morsa: sus tres campos, con lo de siempre.
        assert!(v.d.enfocar(Control::Sujecion.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert_eq!(v.grupo.stock.sujecion.tipo, TipoSujecion::Morsa);
        assert!(visible(&v, Control::MorsaAsoma.fila()) && !visible(&v, Control::BridaAlto.fila()));
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.stock.sujecion, Sujecion::MORSA);
        // Una morsa que no agarra (el bloque de 18 asoma 20): no se acepta.
        escribir(&mut v, Control::MorsaAsoma, "20");
        assert!(!v.aplicar() && v.error().contains("Sujeción") && v.error().contains("no agarra"), "{}", v.error());
        // Las bridas, cuatro, de 12,5 de alto: los retiros a 14,5.
        assert!(v.d.enfocar(Control::Sujecion.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert!(!visible(&v, Control::MorsaAsoma.fila()) && visible(&v, Control::BridaAlto.fila()) && visible(&v, Control::BridaCantidad.fila()));
        assert_eq!(v.rect_control(Control::BridaAlto).y, v.rect_control(Control::MorsaAsoma).y, "en el mismo renglón");
        escribir(&mut v, Control::BridaAlto, "12,5");
        assert!(v.d.enfocar(Control::BridaCantidad.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert!(v.texto_sujecion().como_str().contains("Z14.5"), "{}", v.texto_sujecion().como_str());
        let b = v.rect_boton(true).centro();
        assert_eq!(clic(&mut v, b), Some(RespuestaPropiedades::Aceptar), "{}", v.error());
        assert_eq!(v.grupo.stock.sujecion, Sujecion { alto: Q64::de_fraccion(25, 2), cantidad: 4, ..Sujecion::BRIDAS });
        if let Ok(dir) = std::env::var("CAPTURAS") {
            let (w, h) = (800u32, 600u32);
            let mut px = std::vec![0u32; (w * h) as usize];
            // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
            v.dibujar(&s, &Paleta::oscura(), AREA);
            rustgraph_png::guardar_surface_png(&std::format!("{dir}/propiedades_sujecion.png"), &s).ok();
        }
        // Bridas que entran más que su largo: el error lo dice.
        escribir(&mut v, Control::BridaEntra, "70");
        assert!(!v.aplicar() && v.error().contains("entran demasiado"), "{}", v.error());
        escribir(&mut v, Control::BridaEntra, "x");
        assert!(!v.aplicar() && v.error().contains("Entra sobre el bloque"), "{}", v.error());
        // Al volver a abrir, cada tipo muestra lo suyo.
        let g = { let mut g = v.grupo; g.stock.sujecion = Sujecion { alto: Q64::de_entero(3), ..Sujecion::MORSA }; g };
        v.abrir(&g, Proceso::default().material, 3);
        assert_eq!(v.linea(Control::MorsaAsoma.campo().unwrap() as u8).texto(), "3");
        assert_eq!(v.linea(Control::BridaAlto.campo().unwrap() as u8).texto(), "15");
    }

    #[test]
    fn se_dibuja_y_pide_dibujar_lo_justo() {
        let mut v = ventana();
        let (w, h) = (800u32, 600u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            for k in 0..4 {
                v.pestana = k;
                v.dibujar(&s, &pa, AREA);
            }
        }
        // El puntero quieto en el fondo no pide dibujar; sobre un botón, sí.
        v.procesar(&Evento::MouseMove(Point2D::new(30, 500)), AREA);
        assert!(!v.procesar(&Evento::MouseMove(Point2D::new(31, 500)), AREA).0);
        let b = v.rect_boton(false).centro();
        assert!(v.procesar(&Evento::MouseMove(b), AREA).0);
    }
}
