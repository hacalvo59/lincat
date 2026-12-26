//! El trabajo de torno: qué operaciones van y con qué. Cuatro pestañas, **Operaciones |
//! Medidas | Herramientas | Rosca**, con Aceptar y Cancelar.
//!
//! Se edita una copia del trabajo; Aceptar la devuelve solo si todo es válido (el error se ve
//! en la ventana, nunca se acepta a medias) y la app vuelve a escribir y verificar el programa.
//!
//! Es una tabla del catálogo, como la de las propiedades del grupo: el fondo, el título, las
//! pestañas, los controles (casillas, campos de una línea y una lista desplegable, con su
//! nombre al lado; cada uno se ve solo en su pestaña), la nota de la pieza, el error y los
//! botones. El foco pasa con Tab; Enter acepta y Esc cancela.

use crate::config::TextoFijo;
use crate::propiedades_grupo::sin_coma;
use bus::Evento;
use cam_biblioteca::torno::{PerfilTorno, ProcesoTorno, RoscaPedida};
use componentes::teclado::{codigo, Teclado};
use core::fmt::Write;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

const PESTANAS: [&str; 4] = ["Operaciones", "Medidas", "Herramientas", "Rosca"];
/// Los orígenes de trabajo del control (1 = G54 … 6 = G59).
const ORIGEN_TRABAJO_UI: &[&str] = &cam_biblioteca::generador::ORIGENES;

/// Un control del formulario, en orden de tabulación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    Refrentar,
    Desbastar,
    Acabar,
    Agujero,
    Tronzar,
    Origen,
    Diametro,
    SobreFrente,
    SobreX,
    SobreZ,
    Despeje,
    Picoteo,
    TCilindrar,
    TCuchilla,
    TMecha,
    TInterior,
    TRoscar,
    Rosca,
    RoscaDesde,
    RoscaHasta,
    RoscaPaso,
}

impl Control {
    const fn pestana(self) -> u8 {
        match self {
            Control::Refrentar | Control::Desbastar | Control::Acabar | Control::Agujero | Control::Tronzar | Control::Origen => 0,
            Control::Diametro | Control::SobreFrente | Control::SobreX | Control::SobreZ | Control::Despeje | Control::Picoteo => 1,
            Control::TCilindrar | Control::TCuchilla | Control::TMecha | Control::TInterior | Control::TRoscar => 2,
            Control::Rosca | Control::RoscaDesde | Control::RoscaHasta | Control::RoscaPaso => 3,
        }
    }
    /// Índice del campo de texto, si es uno.
    const fn campo(self) -> Option<usize> {
        match self {
            Control::Diametro => Some(0),
            Control::SobreFrente => Some(1),
            Control::SobreX => Some(2),
            Control::SobreZ => Some(3),
            Control::Despeje => Some(4),
            Control::Picoteo => Some(5),
            Control::TCilindrar => Some(6),
            Control::TCuchilla => Some(7),
            Control::TMecha => Some(8),
            Control::TInterior => Some(9),
            Control::TRoscar => Some(10),
            Control::RoscaDesde => Some(11),
            Control::RoscaHasta => Some(12),
            Control::RoscaPaso => Some(13),
            _ => None,
        }
    }
    /// ¿Es una casilla (sí o no)?
    const fn casilla(self) -> bool {
        matches!(self, Control::Refrentar | Control::Desbastar | Control::Acabar | Control::Agujero | Control::Tronzar | Control::Rosca)
    }
    /// Las opciones de la lista desplegable (los demás no tienen).
    const fn opciones(self) -> &'static [&'static str] {
        match self {
            Control::Origen => ORIGEN_TRABAJO_UI,
            _ => &[],
        }
    }
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::Refrentar => "Refrentar la cara del frente",
            Control::Desbastar => "Desbastar afuera",
            Control::Acabar => "Acabar afuera (y el de tronzar donde el de cilindrar no llega)",
            Control::Agujero => "El agujero (la mecha y el buril interior)",
            Control::Tronzar => "Tronzar al final",
            Control::Origen => "Origen de trabajo",
            Control::Diametro => "Diámetro del bruto (mm)",
            Control::SobreFrente => "Sobre el frente, para refrentar (mm)",
            Control::SobreX => "Sobremetal en el radio (mm)",
            Control::SobreZ => "Sobremetal por el eje (mm)",
            Control::Despeje => "Despeje de los rápidos (mm)",
            Control::Picoteo => "Picoteo del buril de tronzar (mm; vacío: de una)",
            Control::TCilindrar => "T del buril de cilindrar",
            Control::TCuchilla => "T del buril de tronzar (vacío: ninguno)",
            Control::TMecha => "T de la mecha (vacío: ninguna)",
            Control::TInterior => "T del buril interior (vacío: ninguno)",
            Control::TRoscar => "T del buril de roscar (vacío: ninguno)",
            Control::Rosca => "Rosca métrica de afuera",
            Control::RoscaDesde => "Z donde empieza (0 = el frente)",
            Control::RoscaHasta => "Z donde termina (hacia el plato, negativa)",
            Control::RoscaPaso => "Paso (mm por vuelta)",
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

const CONTROLES: [Control; 21] = [
    Control::Refrentar,
    Control::Desbastar,
    Control::Acabar,
    Control::Agujero,
    Control::Tronzar,
    Control::Origen,
    Control::Diametro,
    Control::SobreFrente,
    Control::SobreX,
    Control::SobreZ,
    Control::Despeje,
    Control::Picoteo,
    Control::TCilindrar,
    Control::TCuchilla,
    Control::TMecha,
    Control::TInterior,
    Control::TRoscar,
    Control::Rosca,
    Control::RoscaDesde,
    Control::RoscaHasta,
    Control::RoscaPaso,
];
/// Los campos de texto, en el orden de su índice.
const N_CAMPOS: usize = 14;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaTorno {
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
    pub const CONTROLES: u8 = 7;
    /// Sus nombres, en el mismo orden.
    pub const NOMBRES: u8 = CONTROLES + super::CONTROLES.len() as u8;
    pub const NOTA: u8 = NOMBRES + super::CONTROLES.len() as u8;
    pub const ERROR: u8 = NOTA + 1;
    pub const CANCELAR: u8 = ERROR + 1;
    pub const ACEPTAR: u8 = CANCELAR + 1;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = fila::ACEPTAR as usize + 1;
const N: usize = CAMPOS;
/// Las opciones de la lista desplegable.
const O: usize = ORIGEN_TRABAJO_UI.len();

const FUNCIONES: [&str; 7] = ["pestana_0", "pestana_1", "pestana_2", "pestana_3", "cancelar", "aceptar", "cambio"];
const CONDICIONES: [&str; 6] = ["pestana_0", "pestana_1", "pestana_2", "pestana_3", "sin_error", "hay_error"];
const TEXTOS: [&str; 3] = ["titulo", "nota", "error"];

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
        declarar(r.ver(CONDICIONES[c.pestana() as usize]));
        i += 1;
    }
    i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        declarar(r.agregar(widget::ETIQUETA, c.etiqueta(), CERO, ""));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver(CONDICIONES[c.pestana() as usize]));
        i += 1;
    }
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("nota"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::DESTRUCTIVO));
    declarar(r.ver("hay_error"));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Aceptar", CERO, "aceptar"));
    declarar(r.variante(variante::SUGERIDO));
    r
};

pub struct VentanaTorno<'a> {
    /// El trabajo que se edita (Aceptar lo deja acá).
    pub proceso: Option<ProcesoTorno>,
    /// Lo que se dice de la pieza (abajo).
    nota: TextoFijo<160>,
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

impl<'a> VentanaTorno<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana del trabajo de torno no se pudo cargar: {t}")
            }
        };
        Self { proceso: None, nota: TextoFijo::vacio(), pestana: 0, d, area: Rect::new(0, 0, 0, 0), puntero: Point2D::new(-1, -1), teclado, error: TextoFijo::vacio() }
    }

    /// Abre con una copia de `proceso`, el trabajo de la pieza `perfil`.
    pub fn abrir(&mut self, proceso: &ProcesoTorno, perfil: &PerfilTorno) {
        self.proceso = Some(*proceso);
        self.pestana = 0;
        self.error = TextoFijo::vacio();
        self.nota = TextoFijo::vacio();
        let (_, r_max) = perfil.afuera.radios();
        let largo = Q64::CERO - perfil.afuera.fin().x;
        let _ = write!(
            self.nota,
            "La pieza: Ø{} × {} mm{}.",
            texto_q(r_max + r_max).como_str(),
            texto_q(largo).como_str(),
            match perfil.agujero.map(|a| a.ciego.is_some()) {
                None => ", maciza",
                Some(false) => ", con un agujero pasante",
                Some(true) => ", con un agujero ciego",
            }
        );
        let p = *proceso;
        let t = |v: Option<u32>| {
            let mut t: TextoFijo<32> = TextoFijo::vacio();
            if let Some(v) = v {
                let _ = write!(t, "{v}");
            }
            t
        };
        let medida = |v: Option<Q64>| v.map_or(TextoFijo::vacio(), texto_q);
        let rosca = p.rosca.unwrap_or(RoscaPedida { z_frente: Q64::CERO, z_fondo: Q64::CERO, paso: Q64::CERO });
        let textos: [TextoFijo<32>; N_CAMPOS] = [
            texto_q(p.bruto.diametro),
            texto_q(p.bruto.sobre_frente),
            texto_q(p.sobre_x),
            texto_q(p.sobre_z),
            texto_q(p.despeje),
            medida(p.picoteo),
            t(Some(p.cilindrar)),
            t(p.cuchilla),
            t(p.mecha),
            t(p.interior),
            t(p.roscar),
            medida(p.rosca.map(|_| rosca.z_frente)),
            medida(p.rosca.map(|_| rosca.z_fondo)),
            medida(p.rosca.map(|_| rosca.paso)),
        ];
        for (k, t) in textos.iter().enumerate() {
            self.poner_texto(k as u8, t.como_str());
        }
        for (c, v) in [(Control::Refrentar, p.refrentar), (Control::Desbastar, p.desbastar), (Control::Acabar, p.acabar), (Control::Agujero, p.agujero), (Control::Tronzar, p.tronzar), (Control::Rosca, p.rosca.is_some())] {
            self.poner_valor(c, v as usize);
        }
        self.poner_valor(Control::Origen, p.origen.clamp(1, 6) as usize - 1);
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
        1 << self.pestana | (sin_error as u128) << 4 | (!sin_error as u128) << 5
    }

    // ── Lo que guardan los tensores ──────────────────────────────────

    /// El control del campo de texto `i`.
    fn control_campo(i: u8) -> Control {
        CONTROLES.into_iter().find(|c| c.campo() == Some(i as usize)).unwrap_or(Control::Diametro)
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

    /// ¿Hay una lista desplegable abierta? (Escape y Enter son de ella, no de la ventana.)
    fn lista_abierta(&self) -> bool {
        CONTROLES.into_iter().any(|c| !c.opciones().is_empty() && self.d.tensor(c.fila()).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// Pasa los controles al trabajo. `false` (con el error) si algo no vale.
    fn aplicar(&mut self) -> bool {
        self.error = TextoFijo::vacio();
        let Some(mut p) = self.proceso else { return false };
        let campos: [CampoLinea; N_CAMPOS] = core::array::from_fn(|i| self.linea(i as u8));
        let texto = |c: Control| c.campo().map_or("", |i| campos[i].texto().trim());
        let falla = |c: Control, que: &str| {
            let mut e: TextoFijo<160> = TextoFijo::vacio();
            let nombre = c.etiqueta();
            let corto = nombre.find(" (").map_or(nombre, |k| &nombre[..k]);
            let _ = write!(e, "{corto}: {que}");
            e
        };
        let medida = |c: Control| -> Result<Q64, TextoFijo<160>> {
            if texto(c).is_empty() {
                return Err(falla(c, "falta la medida."));
            }
            Q64::leer(sin_coma(texto(c)).como_bytes()).ok_or_else(|| falla(c, "no es una medida válida."))
        };
        let opcional = |c: Control| -> Result<Option<Q64>, TextoFijo<160>> { if texto(c).is_empty() { Ok(None) } else { medida(c).map(Some) } };
        let numero_t = |c: Control| -> Result<Option<u32>, TextoFijo<160>> {
            let t = texto(c);
            if t.is_empty() {
                return Ok(None);
            }
            t.parse::<u32>().ok().filter(|v| (1..=99).contains(v)).map(Some).ok_or_else(|| falla(c, "el número T va de 1 a 99."))
        };
        let positiva = |c: Control, v: Q64| if v > Q64::CERO { Ok(v) } else { Err(falla(c, "tiene que ser mayor que cero.")) };
        let no_negativa = |c: Control, v: Q64| if v >= Q64::CERO { Ok(v) } else { Err(falla(c, "no puede ser negativo.")) };
        let si = |c: Control| self.valor(c) != 0;
        let resultado = (|| {
            p.bruto.diametro = positiva(Control::Diametro, medida(Control::Diametro)?)?;
            p.bruto.sobre_frente = no_negativa(Control::SobreFrente, medida(Control::SobreFrente)?)?;
            p.sobre_x = no_negativa(Control::SobreX, medida(Control::SobreX)?)?;
            p.sobre_z = no_negativa(Control::SobreZ, medida(Control::SobreZ)?)?;
            p.despeje = positiva(Control::Despeje, medida(Control::Despeje)?)?;
            p.picoteo = match opcional(Control::Picoteo)? {
                Some(v) if v > Q64::CERO => Some(v),
                Some(v) if v == Q64::CERO => None,
                Some(_) => return Err(falla(Control::Picoteo, "no puede ser negativo.")),
                None => None,
            };
            p.cilindrar = numero_t(Control::TCilindrar)?.ok_or_else(|| falla(Control::TCilindrar, "hace falta el buril de cilindrar (afuera se trabaja siempre)."))?;
            p.cuchilla = numero_t(Control::TCuchilla)?;
            p.mecha = numero_t(Control::TMecha)?;
            p.interior = numero_t(Control::TInterior)?;
            p.roscar = numero_t(Control::TRoscar)?;
            p.refrentar = si(Control::Refrentar);
            p.desbastar = si(Control::Desbastar);
            p.acabar = si(Control::Acabar);
            p.agujero = si(Control::Agujero);
            p.tronzar = si(Control::Tronzar);
            p.origen = self.valor(Control::Origen).min(5) as u8 + 1;
            p.rosca = if si(Control::Rosca) {
                let desde = medida(Control::RoscaDesde)?;
                if desde > Q64::CERO {
                    return Err(falla(Control::RoscaDesde, "la rosca empieza en la pieza (0 o negativa)."));
                }
                let hasta = medida(Control::RoscaHasta)?;
                if hasta >= desde {
                    return Err(falla(Control::RoscaHasta, "tiene que quedar hacia el plato (más negativa que donde empieza)."));
                }
                let paso = positiva(Control::RoscaPaso, medida(Control::RoscaPaso)?)?;
                Some(RoscaPedida { z_frente: desde, z_fondo: hasta, paso })
            } else {
                None
            };
            if p.tronzar && p.cuchilla.is_none() {
                return Err(TextoFijo::de("Para tronzar hace falta la T del buril de tronzar."));
            }
            if p.rosca.is_some() && p.roscar.is_none() {
                return Err(TextoFijo::de("Para la rosca hace falta la T del buril de roscar."));
            }
            Ok(p)
        })();
        match resultado {
            Ok(p) => {
                self.proceso = Some(p);
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }

    // ── Disposición (la de siempre) ──────────────────────────────────

    fn titulo(&self) -> &'static str {
        "Trabajo de torno"
    }

    fn rect_control(&self, c: Control) -> Rect {
        let fila = CONTROLES.iter().filter(|o| o.pestana() == c.pestana()).position(|o| *o == c).unwrap_or(0) as i32;
        let x = self.area.x + 380;
        let w = (self.area.w as i32 - 400).clamp(80, 260) as u32;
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

    /// Pone cada cosa en su lugar dentro de `area` (solo si cambió). Las pestañas van dentro de
    /// su franja: las pone el director.
    fn ubicar(&mut self, area: Rect) {
        if area.w == 0 || area.h == 0 || area == self.area {
            return;
        }
        self.area = area;
        let mut lugares = [(fila::FONDO, area); N - PESTANAS.len()];
        let w = ancho_texto_con(self.titulo(), &Fuente::NEGRITA) as i32;
        lugares[1] = (fila::TITULO, Rect::new(area.x + (area.w as i32 - w) / 2, area.y + 14, w as u32, Fuente::NEGRITA.alto));
        lugares[2] = (fila::PESTANAS, Rect::new(area.x + 20, area.y + 56, area.w.saturating_sub(40), 30));
        for (k, c) in CONTROLES.into_iter().enumerate() {
            let r = self.rect_control(c);
            lugares[3 + k] = (c.fila(), r);
            let y = if c.casilla() { r.y + 2 } else { r.y + 7 };
            lugares[3 + CONTROLES.len() + k] = (c.fila_nombre(), Rect::new(area.x + 24, y, 350, Fuente::PEQUENA.alto));
        }
        let b = self.rect_boton(true);
        let resto = [
            (fila::NOTA, Rect::new(area.x + 24, area.y + 110 + 6 * 40 + 8, area.w.saturating_sub(48), Fuente::PEQUENA.alto)),
            (fila::ERROR, Rect::new(area.x + 32, b.y - 37, area.w.saturating_sub(64), Fuente::NORMAL.alto)),
            (fila::CANCELAR, self.rect_boton(false)),
            (fila::ACEPTAR, b),
        ];
        lugares[3 + 2 * CONTROLES.len()..].copy_from_slice(&resto);
        for (e, r) in lugares {
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// Lo que se ve de cada pieza al mover el puntero (para pedir dibujar solo si cambió algo).
    fn foto(&self) -> [(u128, i64, bool); N] {
        let visto = (estado::ENCIMA | estado::PRESIONADO | estado::ACTIVO | estado::ABIERTO) as u128;
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or((0, 0, false), |t| (t.bits(c0::ESTADO) as u128 & visto, t.entero(c0::MARCADO), t.visible())))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Devuelve `(redibujar, respuesta)`. Es modal: recibe todos los eventos.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaTorno>) {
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
                        codigo::ESC => return (true, Some(RespuestaTorno::Cancelar)),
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
                    Some("cancelar") => respuesta = Some(RespuestaTorno::Cancelar),
                    Some("aceptar") => respuesta = self.aceptar(),
                    _ => {}
                },
            }
        }
        self.refrescar();
        let movio = matches!(ev, Evento::MouseMove(_));
        (!movio || antes != self.foto() || respuesta.is_some(), respuesta)
    }

    fn aceptar(&mut self) -> Option<RespuestaTorno> {
        let ok = self.aplicar();
        self.refrescar();
        ok.then_some(RespuestaTorno::Aceptar)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.ubicar(area);
        self.refrescar();
        let textos = [self.titulo(), self.nota.como_str(), self.error.como_str()];
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &rustgraph_interfaz::capas::SinRenglones);
        // La raya bajo el título.
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        // Encima: la lista abierta de la desplegable.
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &textos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cam_biblioteca::biblioteca::Biblioteca;
    use cam_biblioteca::contorno::Figura;
    use cam_biblioteca::torno::perfil_de_figuras;
    use componentes::teclado::Distribucion;
    use motor::q64::Punto2;
    extern crate std;

    const AREA: Rect = Rect::new(0, 0, 760, 560);

    fn pieza() -> PerfilTorno {
        let l = |a: (i64, i64), b: (i64, i64)| Figura::Linea { a: Punto2::de_enteros(a.0, a.1), b: Punto2::de_enteros(b.0, b.1) };
        perfil_de_figuras([l((0, 0), (60, 0)), l((60, 0), (60, 10)), l((60, 10), (30, 10)), l((30, 10), (30, 15)), l((30, 15), (10, 15)), l((10, 15), (10, 0))].into_iter()).unwrap()
    }

    fn ventana() -> (VentanaTorno<'static>, ProcesoTorno) {
        let perfil = pieza();
        let p = ProcesoTorno::para(&perfil, &Biblioteca::de_fabrica()).unwrap();
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaTorno::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.ubicar(AREA);
        v.abrir(&p, &perfil);
        (v, p)
    }

    fn escribir(v: &mut VentanaTorno, c: Control, t: &str) {
        assert!(v.poner_texto(c.campo().unwrap() as u8, t));
    }

    fn clic(v: &mut VentanaTorno, p: Point2D) -> Option<RespuestaTorno> {
        v.procesar(&Evento::MouseMove(p), AREA);
        let a = v.procesar(&Evento::MouseClick(p), AREA).1;
        v.procesar(&Evento::MouseSuelto(p), AREA).1.or(a)
    }

    fn tecla(v: &mut VentanaTorno, k: u32) -> Option<RespuestaTorno> {
        let r = v.procesar(&Evento::TeclaPresionada(k), AREA).1;
        v.procesar(&Evento::TeclaLiberada(k), AREA);
        r
    }

    fn visible(v: &VentanaTorno, e: u8) -> bool {
        v.d.tensor(e).is_some_and(|t| t.visible())
    }

    #[test]
    fn abre_con_el_trabajo_y_lo_devuelve_igual() {
        let (mut v, p) = ventana();
        assert_eq!(v.nota.como_str(), "La pieza: Ø30 × 50 mm, maciza.");
        assert_eq!(v.linea(0).texto(), "32");
        assert_eq!(v.linea(6).texto(), "31");
        assert_eq!(v.linea(8).texto(), "", "sin agujero, sin mecha");
        assert_eq!(tecla(&mut v, codigo::ENTER), Some(RespuestaTorno::Aceptar), "{}", v.error());
        assert_eq!(v.proceso, Some(p), "sin tocar nada, el mismo trabajo");
    }

    #[test]
    fn valida_antes_de_aceptar() {
        let (mut v, _) = ventana();
        for (c, t, error) in [
            (Control::Diametro, "0", "mayor que cero"),
            (Control::Diametro, "x", "medida"),
            (Control::SobreX, "-1", "negativo"),
            (Control::TCilindrar, "", "buril de cilindrar"),
            (Control::TCilindrar, "100", "de 1 a 99"),
            (Control::Picoteo, "-2", "negativo"),
        ] {
            let (mut v2, _) = ventana();
            escribir(&mut v2, c, t);
            assert!(!v2.aplicar() && v2.error().contains(error), "{t}: {}", v2.error());
        }
        // Tronzar sin cuchilla, no.
        escribir(&mut v, Control::TCuchilla, "");
        assert!(!v.aplicar() && v.error().contains("buril de tronzar"), "{}", v.error());
        // Con error, Aceptar no cierra y el error se ve.
        let b = v.rect_boton(true).centro();
        assert_eq!(clic(&mut v, b), None);
        assert!(visible(&v, fila::ERROR));
        escribir(&mut v, Control::TCuchilla, "32");
        escribir(&mut v, Control::Diametro, "35,5");
        escribir(&mut v, Control::Picoteo, "");
        assert_eq!(clic(&mut v, b), Some(RespuestaTorno::Aceptar), "{}", v.error());
        let p = v.proceso.unwrap();
        assert_eq!((p.bruto.diametro, p.picoteo), (Q64::de_fraccion(71, 2), None));
    }

    #[test]
    fn pestanas_casillas_y_la_rosca() {
        let (mut v, _) = ventana();
        // Cada control se ve solo en su pestaña.
        assert!(visible(&v, Control::Refrentar.fila()) && !visible(&v, Control::Diametro.fila()) && visible(&v, fila::NOTA));
        // Sin refrentar: la casilla se destilda con un clic.
        let r = v.rect_control(Control::Refrentar).centro();
        clic(&mut v, r);
        // La rosca: en su pestaña, con la casilla y sus medidas.
        let t = v.rect_fila(fila::PESTANA + 3).centro();
        clic(&mut v, t);
        assert_eq!(v.pestana, 3);
        assert!(!visible(&v, Control::Refrentar.fila()) && visible(&v, Control::RoscaPaso.fila()));
        let r = v.rect_control(Control::Rosca).centro();
        clic(&mut v, r);
        assert!(!v.aplicar() && v.error().contains("Z donde empieza"), "sin medidas: {}", v.error());
        escribir(&mut v, Control::RoscaDesde, "0");
        escribir(&mut v, Control::RoscaHasta, "5");
        assert!(!v.aplicar() && v.error().contains("hacia el plato"), "{}", v.error());
        escribir(&mut v, Control::RoscaHasta, "-25");
        escribir(&mut v, Control::RoscaPaso, "1,5");
        assert!(v.aplicar(), "{}", v.error());
        let p = v.proceso.unwrap();
        assert!(!p.refrentar);
        assert_eq!(p.rosca, Some(RoscaPedida { z_frente: Q64::CERO, z_fondo: Q64::de_entero(-25), paso: Q64::de_fraccion(3, 2) }));
        // El origen, con su lista: con el foco, la flecha elige G55.
        let t = v.rect_fila(fila::PESTANA).centro();
        clic(&mut v, t);
        assert!(v.d.enfocar(Control::Origen.fila()));
        tecla(&mut v, codigo::ABAJO);
        assert!(v.aplicar());
        assert_eq!(v.proceso.unwrap().origen, 2);
        assert_eq!(tecla(&mut v, codigo::ESC), Some(RespuestaTorno::Cancelar));
    }

    #[test]
    fn se_dibuja_y_pide_dibujar_lo_justo() {
        let (mut v, _) = ventana();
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
        v.procesar(&Evento::MouseMove(Point2D::new(30, 500)), AREA);
        assert!(!v.procesar(&Evento::MouseMove(Point2D::new(31, 500)), AREA).0);
        let b = v.rect_boton(false).centro();
        assert!(v.procesar(&Evento::MouseMove(b), AREA).0);
    }
}
