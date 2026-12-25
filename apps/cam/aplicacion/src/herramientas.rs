//! Ventana de setup de herramientas: lista de la biblioteca + formulario.
//!
//! Se edita una COPIA de la biblioteca: "Guardar" la devuelve a la app (que la
//! escribe en `herramientas.conf`), "Cancelar" la descarta. Cada cambio del
//! formulario se valida al instante: si es válido, actualiza la ficha; si no,
//! muestra el motivo y la ficha queda como estaba.
//!
//! Es una tabla del catálogo: el fondo, el título, los seis botones (los que no tienen sentido
//! se apagan), la lista de la biblioteca (sus filas las da la ventana), los veintiún
//! controles (campos de una línea y listas desplegables, con su nombre al lado; las medidas de
//! la punta se ven según el tipo de punta) y el renglón de abajo (la ayuda o el error). El foco
//! pasa con Tab; Enter en un campo pasa al siguiente.
//!
//! Vc y fz son optativos (vacíos, no se usan): con Vc las rpm salen solas y con fz el avance;
//! sus campos muestran lo calculado. No hay topes ni avisos: son datos del taller. El material
//! de la herramienta y el portaherramientas (Ø, largo y voladizo, los tres o ninguno) también
//! son optativos; el porta sirve para ver choques en el simulador.
//!
//! Arriba de la lista va el filtro (tipo, punta, material y Ø desde… a…): la lista muestra las
//! que lo cumplen y, siempre, la que se está editando (para que no desaparezca mientras se le
//! cambia el diámetro). Al cambiar el filtro, si la elegida no lo cumple, se elige la primera
//! que sí. Un Ø que no se entiende no filtra.

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca, ClasePunta, DatosCorte, Ficha, Filtro, MaterialHerramienta, Porta, MATERIALES, TIPOS};
use cam_biblioteca::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
use cam_biblioteca::nombre::Nombre;
use rustgraph_catalogo::{aviso, variante, widget};
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{declarar, Aplicacion, Director, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, Fuente};

const TIPOS_UI: &[&str] = &["Fresa", "Broca", "Sierra", "Agregado", "Macho", "Mandrinador", "Avellanador", "Grabador"];
const PUNTAS_UI: &[&str] = &["Plana", "Esférica", "Cónica"];
const LATERAL_UI: &[&str] = &["Sí", "No"];
const ENTRADA_UI: &[&str] = &["Directa", "Rampa", "Helicoidal"];
/// El material: «Sin decir» y después los de `MATERIALES`, en su orden.
const MATERIAL_UI: &[&str] = &["Sin decir", "Metal duro", "HSS", "Cobalto", "Diamante", "Cerámica"];
/// Las listas del filtro: la primera opción deja pasar todo; después, las de la ficha.
const F_TIPO_UI: &[&str] = &["Todos los tipos", "Fresa", "Broca", "Sierra", "Agregado", "Macho", "Mandrinador", "Avellanador", "Grabador"];
const F_PUNTA_UI: &[&str] = &["Toda punta", "Plana", "Esférica", "Cónica"];
const F_MATERIAL_UI: &[&str] = &["Todo material", "Metal duro", "HSS", "Cobalto", "Diamante", "Cerámica"];

/// Controles del formulario, en orden de tabulación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    Numero,
    Nombre,
    Tipo,
    Diametro,
    Largo,
    Punta,
    PuntaRadio,
    PuntaAngulo,
    PuntaLargo,
    Lateral,
    Entrada,
    Avance,
    AvanceZ,
    Rpm,
    PasoZ,
    CorrectorH,
    CorrectorD,
    Filos,
    Vc,
    Fz,
    Comentario,
    Material,
    PortaDiametro,
    PortaLargo,
    Voladizo,
    // El filtro de la lista.
    FTipo,
    FPunta,
    FMaterial,
    FDesde,
    FHasta,
}

const CONTROLES: [Control; 30] = [
    Control::Numero,
    Control::Nombre,
    Control::Tipo,
    Control::Diametro,
    Control::Largo,
    Control::Punta,
    Control::PuntaRadio,
    Control::PuntaAngulo,
    Control::PuntaLargo,
    Control::Lateral,
    Control::Entrada,
    Control::Avance,
    Control::AvanceZ,
    Control::Rpm,
    Control::PasoZ,
    Control::CorrectorH,
    Control::CorrectorD,
    Control::Filos,
    Control::Vc,
    Control::Fz,
    Control::Comentario,
    Control::Material,
    Control::PortaDiametro,
    Control::PortaLargo,
    Control::Voladizo,
    Control::FTipo,
    Control::FPunta,
    Control::FMaterial,
    Control::FDesde,
    Control::FHasta,
];

impl Control {
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::Numero => "Número T",
            Control::Nombre => "Nombre",
            Control::Tipo => "Tipo",
            Control::Diametro => "Diámetro (mm)",
            Control::Largo => "Largo de corte (mm)",
            Control::Punta => "Punta",
            Control::PuntaRadio => "Radio de punta (mm)",
            Control::PuntaAngulo => "Ángulo de punta (°)",
            Control::PuntaLargo => "Largo de punta (mm)",
            Control::Lateral => "Corte lateral",
            Control::Entrada => "Entrada",
            Control::Avance => "Avance (mm/min)",
            Control::AvanceZ => "Avance Z (mm/min)",
            Control::Rpm => "RPM",
            Control::PasoZ => "Paso Z (mm)",
            Control::CorrectorH => "Corrector H",
            Control::CorrectorD => "Corrector D",
            Control::Filos => "Filos",
            Control::Vc => "Vc (m/min)",
            Control::Fz => "fz (mm/filo)",
            Control::Comentario => "Comentario",
            Control::Material => "Material",
            Control::PortaDiametro => "Porta Ø (mm)",
            Control::PortaLargo => "Porta largo (mm)",
            Control::Voladizo => "Voladizo (mm)",
            Control::FTipo => "Filtrar por tipo",
            Control::FPunta => "Filtrar por punta",
            Control::FMaterial => "Filtrar por material",
            Control::FDesde => "Ø",
            Control::FHasta => "a",
        }
    }

    /// ¿Es del filtro de la lista (no de la ficha)?
    const fn es_filtro(self) -> bool {
        matches!(self, Control::FTipo | Control::FPunta | Control::FMaterial | Control::FDesde | Control::FHasta)
    }

    /// Índice del campo de texto (las listas desplegables no tienen).
    const fn campo(self) -> Option<usize> {
        Some(match self {
            Control::Numero => 0,
            Control::Nombre => 1,
            Control::Diametro => 2,
            Control::Largo => 3,
            Control::PuntaRadio => 4,
            Control::PuntaAngulo => 5,
            Control::PuntaLargo => 6,
            Control::Avance => 7,
            Control::AvanceZ => 8,
            Control::Rpm => 9,
            Control::PasoZ => 10,
            Control::CorrectorH => 11,
            Control::CorrectorD => 12,
            Control::Filos => 13,
            Control::Vc => 14,
            Control::Fz => 15,
            Control::Comentario => 16,
            Control::PortaDiametro => 17,
            Control::PortaLargo => 18,
            Control::Voladizo => 19,
            Control::FDesde => 20,
            Control::FHasta => 21,
            _ => return None,
        })
    }

    /// Las opciones de la lista desplegable (los campos no tienen).
    const fn opciones(self) -> &'static [&'static str] {
        match self {
            Control::Tipo => TIPOS_UI,
            Control::Punta => PUNTAS_UI,
            Control::Lateral => LATERAL_UI,
            Control::Entrada => ENTRADA_UI,
            Control::Material => MATERIAL_UI,
            Control::FTipo => F_TIPO_UI,
            Control::FPunta => F_PUNTA_UI,
            Control::FMaterial => F_MATERIAL_UI,
            _ => &[],
        }
    }

    /// La condición sin la cual no se ve ("" = siempre): las medidas de la punta.
    const fn ver(self) -> &'static str {
        match self {
            Control::PuntaRadio => "punta_esferica",
            Control::PuntaAngulo | Control::PuntaLargo => "punta_conica",
            _ => "",
        }
    }

    /// La condición del nombre al lado: las listas del filtro no lo llevan (dicen lo suyo
    /// adentro: «Todos los tipos»).
    const fn ver_nombre(self) -> &'static str {
        match self {
            Control::FTipo | Control::FPunta | Control::FMaterial => "nunca",
            _ => self.ver(),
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Boton {
    Guardar,
    Cancelar,
    Nueva,
    Duplicar,
    Borrar,
    Usar,
}

impl Boton {
    const TODOS: [Boton; 6] = [Boton::Cancelar, Boton::Guardar, Boton::Nueva, Boton::Duplicar, Boton::Borrar, Boton::Usar];

    const fn fila(self) -> u8 {
        match self {
            Boton::Cancelar => fila::BOTONES,
            Boton::Guardar => fila::BOTONES + 1,
            Boton::Nueva => fila::BOTONES + 2,
            Boton::Duplicar => fila::BOTONES + 3,
            Boton::Borrar => fila::BOTONES + 4,
            Boton::Usar => fila::BOTONES + 5,
        }
    }
}

/// Lo que pide la ventana al cerrarse.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaHerramientas {
    /// Guardar la biblioteca editada (`VentanaHerramientas::biblioteca`).
    Guardar,
    Cancelar,
}

const ALTO_FILA: i32 = 40;
const ANCHO_LISTA: i32 = 290;

/// Las filas de la tabla.
mod fila {
    pub const FONDO: u8 = 0;
    pub const TITULO: u8 = 1;
    /// Cancelar, Guardar, Nueva, Duplicar, Borrar, Usar.
    pub const BOTONES: u8 = 2;
    pub const LISTA: u8 = 8;
    /// Los treinta controles (los de la ficha y los del filtro), en el orden de `CONTROLES`.
    pub const CONTROLES: u8 = 9;
    /// Sus nombres, en el mismo orden.
    pub const NOMBRES: u8 = CONTROLES + super::CONTROLES.len() as u8;
    pub const AYUDA: u8 = NOMBRES + super::CONTROLES.len() as u8;
    pub const ERROR: u8 = AYUDA + 1;
}

/// Cuántos tensores lleva (los da `main`).
pub const CAMPOS: usize = fila::ERROR as usize + 1;
const N: usize = CAMPOS;
/// Las opciones de todas las listas desplegables.
const O: usize = {
    let (mut n, mut i) = (0, 0);
    while i < CONTROLES.len() {
        n += CONTROLES[i].opciones().len();
        i += 1;
    }
    n
};

const FUNCIONES: [&str; 10] = ["cancelar", "guardar", "nueva", "duplicar", "borrar", "usar", "elegir", "cambio", "siguiente", "filtrar"];
/// «nunca» no se cumple nunca: esconde los nombres de las listas del filtro.
const CONDICIONES: [&str; 6] = ["sin_error", "hay", "punta_esferica", "punta_conica", "hay_error", "nunca"];
const TEXTOS: [&str; 2] = ["ayuda", "error"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Donde se declara todo (en marcha, el lugar de verdad lo pone `ubicar`).
const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

/// La tabla de la ventana.
static TABLA: Relaciones<N, O> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([Q64(0), Q64(0), q(960), q(600)]), ""));
    declarar(r.agregar(widget::ETIQUETA, "Biblioteca de herramientas", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Guardar", CERO, "guardar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.si("sin_error"));
    declarar(r.agregar(widget::BOTON, "Nueva", CERO, "nueva"));
    declarar(r.agregar(widget::BOTON, "Duplicar", CERO, "duplicar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Borrar", CERO, "borrar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::BOTON, "Usar", CERO, "usar"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::LISTA, "", Lugar::En([Q64(0), Q64(0), q(278), q(400)]), "elegir"));
    let mut i = 0;
    while i < CONTROLES.len() {
        let c = CONTROLES[i];
        if c.campo().is_some() {
            declarar(r.agregar(widget::LINEA, "", CERO, ""));
            declarar(r.al(aviso::ACEPTAR, "siguiente"));
        } else {
            declarar(r.agregar(widget::DESPLEGABLE, c.etiqueta(), CERO, if c.es_filtro() { "filtrar" } else { "cambio" }));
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
        if !c.ver_nombre().is_empty() {
            declarar(r.ver(c.ver_nombre()));
        }
        i += 1;
    }
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("ayuda"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("sin_error"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::DESTRUCTIVO));
    declarar(r.ver("hay_error"));
    r
};

pub struct VentanaHerramientas<'a> {
    /// Copia en edición.
    pub biblioteca: Biblioteca,
    /// La elegida: su lugar en la biblioteca.
    elegida: usize,
    /// Lo que muestra la lista: lugares en la biblioteca (las que pasan el filtro y la elegida).
    vista: [u8; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS],
    n_vista: usize,
    /// El último filtro con que se eligió.
    filtro_aplicado: Filtro,
    d: Director<'static, &'a mut [TensorWidget], N, O>,
    error: TextoFijo<200>,
    pub teclado: Teclado,
    area: Rect,
    puntero: Point2D,
}

fn texto_q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(4, &mut b))
}

fn texto_u(v: u32) -> TextoFijo<32> {
    let mut t = TextoFijo::vacio();
    let _ = write!(t, "{v}");
    t
}

/// La fila de la tabla del campo de texto `e`.
fn fila_campo(e: u8) -> u8 {
    let i = CONTROLES.iter().position(|c| c.campo() == Some(e as usize)).unwrap_or(0);
    fila::CONTROLES + i as u8
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// Las filas de la lista: «T3   Fresa plana 6», y la activa lo dice.
struct Filas {
    textos: [TextoFijo<64>; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS],
}

impl Filas {
    /// Las de `vista` (lugares en `b`), en su orden.
    fn de(b: &Biblioteca, vista: &[u8]) -> Filas {
        let mut textos = [TextoFijo::vacio(); cam_biblioteca::biblioteca::MAX_HERRAMIENTAS];
        for (t, &i) in textos.iter_mut().zip(vista) {
            let Some(f) = b.en(i as usize) else { break };
            let _ = write!(t, "T{}   {}", f.numero_t, f.herramienta.nombre.como_str());
            if b.activa == Some(f.numero_t) {
                t.agregar("   (activa)");
            }
        }
        Filas { textos }
    }
}

impl Renglones for Filas {
    fn texto(&self, _e: u8, k: usize) -> &str {
        self.textos.get(k).map_or("", |t| t.como_str())
    }
}

impl<'a> VentanaHerramientas<'a> {
    /// `tensores`: los de la ventana (al menos [`CAMPOS`]). Si la tabla no carga es una falla
    /// del programa (es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la ventana de herramientas no se pudo cargar: {t}")
            }
        };
        Self { biblioteca: Biblioteca::vacia(), elegida: 0, vista: [0; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS], n_vista: 0, filtro_aplicado: Filtro { tipo: None, punta: None, material: None, desde: None, hasta: None }, d, error: TextoFijo::vacio(), teclado, area: Rect::new(0, 0, 0, 0), puntero: Point2D::new(-1, -1) }
    }

    /// Abre con una copia de `b`, elegida la herramienta activa (la lista con el foco).
    pub fn abrir(&mut self, b: &Biblioteca) {
        self.biblioteca.clone_from(b);
        self.elegida = b.activa.and_then(|t| b.posicion(t)).unwrap_or(0);
        self.cargar_controles();
        self.enfocar(None);
        self.sincronizar_lista();
        self.refrescar();
    }

    /// Una vuelta sin suceso: lo que cambió (la ficha, el error, la punta) se ve ya.
    fn refrescar(&mut self) {
        let e = rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    // ── Lo que guardan los tensores ──────────────────────────────────

    /// Lo escrito en el campo `e`.
    fn linea(&self, e: u8) -> CampoLinea {
        self.d.linea(fila_campo(e)).unwrap_or_else(CampoLinea::nuevo)
    }

    fn poner_texto(&mut self, e: u8, texto: &str) {
        // Lo que no entra (más de 255 bytes) no se pone: el nombre ya viene acotado.
        let _ = self.d.poner_texto(fila_campo(e), texto);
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
    #[cfg(test)]
    fn foco(&self) -> Option<Control> {
        CONTROLES.into_iter().find(|c| self.d.tiene_foco(c.fila()))
    }

    fn condiciones(&self) -> u128 {
        let sin_error = self.error.esta_vacio();
        let punta = self.indice(Control::Punta);
        (sin_error as u128) | ((!self.biblioteca.esta_vacia()) as u128) << 1 | ((punta == 1) as u128) << 2 | ((punta == 2) as u128) << 3 | ((!sin_error) as u128) << 4
    }

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    fn ficha(&self) -> Option<Ficha> {
        self.biblioteca.en(self.elegida).copied()
    }

    /// Controles ← ficha elegida.
    fn cargar_controles(&mut self) {
        self.error = TextoFijo::vacio();
        let Some(f) = self.ficha() else {
            for e in CONTROLES.iter().filter(|c| !c.es_filtro()).filter_map(|c| c.campo()) {
                self.poner_texto(e as u8, "");
            }
            return;
        };
        let h = f.herramienta;
        let (radio, angulo, largo) = match h.tipo_punta {
            TipoPunta::Plana => (h.diametro.mul(Q64::MEDIO), Q64::de_entero(90), Q64::UNO),
            TipoPunta::Esferica { radio } => (radio, Q64::de_entero(90), Q64::UNO),
            TipoPunta::Pasante { angulo, longitud } => (h.diametro.mul(Q64::MEDIO), angulo, longitud),
        };
        let opcional = |v: Option<Q64>| v.map_or(TextoFijo::vacio(), texto_q);
        let porta = |m: fn(&Porta) -> Q64| f.porta.as_ref().map_or(TextoFijo::vacio(), |p| texto_q(m(p)));
        let textos: [TextoFijo<32>; 20] = [
            texto_u(f.numero_t),
            TextoFijo::de(h.nombre.como_str()),
            texto_q(h.diametro),
            texto_q(h.longitud_corte),
            texto_q(radio),
            texto_q(angulo),
            texto_q(largo),
            texto_q(f.corte.avance),
            texto_q(f.corte.avance_z),
            texto_u(f.corte.rpm),
            texto_q(f.corte.paso_z),
            texto_u(f.corrector_h),
            texto_u(f.corrector_d),
            texto_u(f.corte.filos),
            opcional(f.corte.vc),
            opcional(f.corte.fz),
            TextoFijo::de(f.comentario.como_str()),
            porta(|p| p.diametro),
            porta(|p| p.largo),
            porta(|p| p.voladizo),
        ];
        for (e, t) in textos.iter().enumerate() {
            self.poner_texto(e as u8, t.como_str());
        }
        // El nombre y el comentario pueden ser más largos que 32: se toman enteros.
        self.poner_texto(1, h.nombre.como_str());
        self.poner_texto(16, f.comentario.como_str());
        self.poner_indice(Control::Tipo, TIPOS.iter().position(|(t, _)| *t == h.tipo).unwrap_or(0));
        self.poner_indice(Control::Punta, match h.tipo_punta {
            TipoPunta::Plana => 0,
            TipoPunta::Esferica { .. } => 1,
            TipoPunta::Pasante { .. } => 2,
        });
        self.poner_indice(Control::Material, MATERIALES.iter().position(|(m, _)| *m == f.material).map_or(0, |i| i + 1));
        self.poner_indice(Control::Lateral, if h.corte_lateral == CorteLateral::Si { 0 } else { 1 });
        self.poner_indice(Control::Entrada, match h.entrada {
            Entrada::Directa => 0,
            Entrada::Rampa => 1,
            Entrada::Helicoidal => 2,
        });
    }

    /// Ficha ← controles. Error con el nombre del campo si algo no se entiende.
    fn leer_controles(&self) -> Result<Ficha, TextoFijo<200>> {
        let mal = |c: Control| {
            let mut t = TextoFijo::vacio();
            let _ = write!(t, "\"{}\" no es un número válido.", c.etiqueta());
            t
        };
        let dec = |c: Control| leer_decimal(self.linea(c.campo().unwrap_or(0) as u8).texto().trim()).ok_or_else(|| mal(c));
        let ent = |c: Control| self.linea(c.campo().unwrap_or(0) as u8).texto().trim().parse::<u32>().map_err(|_| mal(c));
        // Vacío: no se usa.
        let opcional = |c: Control| {
            let t = self.linea(c.campo().unwrap_or(0) as u8);
            let t = t.texto().trim();
            if t.is_empty() { Ok(None) } else { leer_decimal(t).map(Some).ok_or_else(|| mal(c)) }
        };
        let tipo_punta = match self.indice(Control::Punta) {
            0 => TipoPunta::Plana,
            1 => TipoPunta::Esferica { radio: dec(Control::PuntaRadio)? },
            _ => TipoPunta::Pasante { angulo: dec(Control::PuntaAngulo)?, longitud: dec(Control::PuntaLargo)? },
        };
        let herramienta = Herramienta {
            nombre: Nombre::nuevo(self.linea(1).texto().trim()),
            tipo: TIPOS.get(self.indice(Control::Tipo)).map_or(TipoHerramienta::Fresa, |(t, _)| *t),
            diametro: dec(Control::Diametro)?,
            longitud_corte: dec(Control::Largo)?,
            tipo_punta,
            corte_lateral: if self.indice(Control::Lateral) == 0 { CorteLateral::Si } else { CorteLateral::No },
            entrada: [Entrada::Directa, Entrada::Rampa, Entrada::Helicoidal][self.indice(Control::Entrada).min(2)],
        };
        Ok(Ficha {
            numero_t: ent(Control::Numero)?,
            herramienta,
            corte: DatosCorte {
                avance: dec(Control::Avance)?,
                avance_z: dec(Control::AvanceZ)?,
                rpm: ent(Control::Rpm)?,
                paso_z: dec(Control::PasoZ)?,
                filos: ent(Control::Filos)?,
                vc: opcional(Control::Vc)?,
                fz: opcional(Control::Fz)?,
            },
            corrector_h: ent(Control::CorrectorH)?,
            corrector_d: ent(Control::CorrectorD)?,
            comentario: Nombre::nuevo(self.linea(16).texto().trim()),
            material: self.indice(Control::Material).checked_sub(1).and_then(|i| MATERIALES.get(i)).map_or(MaterialHerramienta::SinDato, |(m, _)| *m),
            // Los tres vacíos: sin porta. Uno solo vacío queda en cero y la ficha lo dice.
            porta: match (opcional(Control::PortaDiametro)?, opcional(Control::PortaLargo)?, opcional(Control::Voladizo)?) {
                (None, None, None) => None,
                (d, l, v) => Some(Porta { diametro: d.unwrap_or(Q64::CERO), largo: l.unwrap_or(Q64::CERO), voladizo: v.unwrap_or(Q64::CERO) }),
            },
            // Lo que el formulario todavía no muestra (el cuerpo, la hélice, el recubrimiento,
            // las plaquitas, la brida y el perfil escrito) sigue como estaba en la ficha.
            ..self.biblioteca.en(self.elegida).copied().unwrap_or_else(|| Ficha::nueva(1, herramienta))
        })
    }

    /// Aplica el formulario a la ficha elegida (si es válido).
    fn aplicar(&mut self) {
        let Some(actual) = self.ficha() else { return };
        match self.leer_controles() {
            Ok(f) => match self.biblioteca.reemplazar(actual.numero_t, f) {
                Ok(()) => {
                    self.error = TextoFijo::vacio();
                    self.elegida = self.biblioteca.posicion(f.numero_t).unwrap_or(0);
                    // Lo que sale de Vc y fz se ve en su campo.
                    if let Some(g) = self.ficha() {
                        if g.corte.vc.is_some() {
                            self.poner_texto(Control::Rpm.campo().unwrap_or(0) as u8, texto_u(g.corte.rpm).como_str());
                        }
                        if g.corte.fz.is_some() {
                            self.poner_texto(Control::Avance.campo().unwrap_or(0) as u8, texto_q(g.corte.avance).como_str());
                        }
                    }
                }
                Err(e) => {
                    let mut t: TextoFijo<200> = TextoFijo::vacio();
                    let _ = write!(t, "{}", cam_biblioteca::biblioteca::ErrorBiblioteca { linea: 0, tipo: e });
                    // Sin el prefijo "herramientas, línea 0: ".
                    let s = t.como_str();
                    self.error = TextoFijo::de(s.split_once(": ").map_or(s, |(_, r)| r));
                }
            },
            Err(t) => self.error = t,
        }
    }

    /// ¿Se ve el control? (La punta muestra sus medidas según el tipo.)
    #[cfg(test)]
    fn visible(&self, c: Control) -> bool {
        self.d.tensor(c.fila()).is_some_and(|t| t.visible())
    }

    /// ¿Hay una lista desplegable abierta? (Escape la cierra a ella, no a la ventana.)
    fn lista_abierta(&self) -> bool {
        CONTROLES.into_iter().any(|c| c.campo().is_none() && self.d.tensor(c.fila()).is_some_and(|t| t.bits(rustgraph_logica::tensor::c0::ESTADO) & rustgraph_logica::tensor::estado::ABIERTO != 0))
    }

    /// El filtro de la lista, como está escrito arriba de ella.
    fn filtro(&self) -> Filtro {
        let dec = |c: Control| leer_decimal(self.linea(c.campo().unwrap_or(0) as u8).texto().trim());
        Filtro {
            tipo: self.indice(Control::FTipo).checked_sub(1).and_then(|i| TIPOS.get(i)).map(|(t, _)| *t),
            punta: [None, Some(ClasePunta::Plana), Some(ClasePunta::Esferica), Some(ClasePunta::Conica)][self.indice(Control::FPunta).min(3)],
            material: self.indice(Control::FMaterial).checked_sub(1).and_then(|i| MATERIALES.get(i)).map(|(m, _)| *m),
            desde: dec(Control::FDesde),
            hasta: dec(Control::FHasta),
        }
    }

    /// Cambió el filtro: si la elegida no lo cumple, se elige la primera que sí.
    fn filtrar(&mut self) {
        let filtro = self.filtro();
        // Solo si cambió de verdad: un campo del filtro avisa también al soltarlo, y la ficha
        // que se está editando no tiene que saltar por eso.
        if filtro == self.filtro_aplicado {
            return;
        }
        self.filtro_aplicado = filtro;
        if self.ficha().is_some_and(|f| !filtro.deja(&f)) {
            if let Some(i) = (0..self.biblioteca.len()).find(|&i| self.biblioteca.en(i).is_some_and(|f| filtro.deja(f))) {
                self.elegida = i;
                self.cargar_controles();
            }
        }
    }

    /// La lista sabe cuáles muestra (las que pasan el filtro y la elegida) y cuál va elegida.
    fn sincronizar_lista(&mut self) {
        let filtro = self.filtro();
        self.n_vista = 0;
        for i in 0..self.biblioteca.len() {
            if i == self.elegida || self.biblioteca.en(i).is_some_and(|f| filtro.deja(f)) {
                self.vista[self.n_vista] = i as u8;
                self.n_vista += 1;
            }
        }
        let k = self.vista[..self.n_vista].iter().position(|&i| i as usize == self.elegida);
        let _ = self.d.poner_cuantos(fila::LISTA, self.n_vista, k);
    }

    /// Lo que dice el renglón de abajo sin error.
    fn ayuda(&self) -> TextoFijo<120> {
        let mut t: TextoFijo<120> = TextoFijo::vacio();
        let filtro = self.filtro();
        if !filtro.vacio() {
            let pasan = self.biblioteca.iter().filter(|f| filtro.deja(f)).count();
            if pasan == 0 {
                t.agregar("Ninguna herramienta cumple el filtro (se ve la elegida).");
            } else {
                let _ = write!(t, "Filtro: {pasan} de {}. ", self.biblioteca.len());
            }
            if pasan == 0 {
                return t;
            }
        }
        match self.biblioteca.ficha_activa().map(|f| f.numero_t) {
            Some(n) => {
                let _ = write!(t, "Herramienta activa: T{n}. Tab pasa al campo siguiente; Esc cancela.");
            }
            None => t.agregar("Sin herramienta activa: elegí una y tocá \"Usar\"."),
        }
        t
    }

    // ── Geometría (la de siempre) ────────────────────────────────────

    fn rect_boton(&self, b: Boton) -> Rect {
        let a = self.area;
        let lista_abajo = a.bottom() as i32 - 56;
        let ancho_b = (ANCHO_LISTA - 24) / 2;
        match b {
            Boton::Cancelar => Rect::new(a.x + 12, a.y + 8, 110, 32),
            Boton::Guardar => Rect::new(a.right() as i32 - 122, a.y + 8, 110, 32),
            Boton::Nueva => Rect::new(a.x + 12, lista_abajo - 40, ancho_b as u32, 32),
            Boton::Duplicar => Rect::new(a.x + 20 + ancho_b, lista_abajo - 40, ancho_b as u32, 32),
            Boton::Borrar => Rect::new(a.x + 12, lista_abajo, ancho_b as u32, 32),
            Boton::Usar => Rect::new(a.x + 20 + ancho_b, lista_abajo, ancho_b as u32, 32),
        }
    }

    /// La lista, debajo de las dos filas del filtro.
    fn rect_lista(&self) -> Rect {
        let a = self.area;
        Rect::new(a.x + 12, a.y + 132, (ANCHO_LISTA - 12) as u32, (a.h as i32 - 132 - 108).max(0) as u32)
    }

    /// Rect del control (su nombre a la izquierda, el control a la derecha), en dos columnas.
    fn rect_control(&self, c: Control) -> Rect {
        let a = self.area;
        // El filtro: dos filas arriba de la lista.
        let (fx, f1, f2) = (a.x + 12, a.y + 56, a.y + 94);
        match c {
            Control::FTipo => return Rect::new(fx, f1, 135, 32),
            Control::FPunta => return Rect::new(fx + 143, f1, 135, 32),
            Control::FMaterial => return Rect::new(fx, f2, 135, 32),
            Control::FDesde => return Rect::new(fx + 163, f2, 48, 32),
            Control::FHasta => return Rect::new(fx + 230, f2, 48, 32),
            _ => {}
        }
        let x0 = a.x + ANCHO_LISTA + 24;
        let ancho_col = ((a.w as i32 - ANCHO_LISTA - 48) / 2).max(200);
        let (col, fila) = match c {
            Control::Numero => (0, 0),
            Control::Nombre => (0, 1),
            Control::Tipo => (0, 2),
            Control::Diametro => (0, 3),
            Control::Largo => (0, 4),
            Control::Punta => (0, 5),
            Control::PuntaRadio | Control::PuntaAngulo => (0, 6),
            Control::PuntaLargo => (0, 7),
            Control::Lateral => (1, 0),
            Control::Entrada => (1, 1),
            Control::Avance => (1, 2),
            Control::AvanceZ => (1, 3),
            Control::Rpm => (1, 4),
            Control::PasoZ => (1, 5),
            Control::CorrectorH => (1, 6),
            Control::CorrectorD => (1, 7),
            Control::Filos => (0, 8),
            Control::Comentario => (0, 9),
            Control::Vc => (1, 8),
            Control::Fz => (1, 9),
            Control::Material => (0, 10),
            Control::PortaDiametro => (0, 11),
            Control::PortaLargo => (1, 10),
            Control::Voladizo => (1, 11),
            Control::FTipo | Control::FPunta | Control::FMaterial | Control::FDesde | Control::FHasta => (0, 0),
        };
        let etiqueta = 150;
        let x = x0 + col * (ancho_col + 12) + etiqueta;
        Rect::new(x, a.y + 60 + fila * ALTO_FILA, (ancho_col - etiqueta) as u32, 32)
    }

    /// Pone cada cosa en su lugar dentro de `area` (solo si cambió; sin lugar, queda donde
    /// estaba).
    fn ubicar(&mut self, area: Rect) {
        if area.w == 0 || area.h == 0 || area == self.area {
            return;
        }
        self.area = area;
        let mut lugares = [(fila::FONDO, area); N];
        let w = ancho_texto_con("Biblioteca de herramientas", &Fuente::NEGRITA) as i32;
        lugares[1] = (fila::TITULO, Rect::new(area.x + (area.w as i32 - w) / 2, area.y + 14, w as u32, Fuente::NEGRITA.alto));
        for (k, b) in Boton::TODOS.into_iter().enumerate() {
            lugares[2 + k] = (b.fila(), self.rect_boton(b));
        }
        lugares[8] = (fila::LISTA, self.rect_lista());
        for (k, c) in CONTROLES.into_iter().enumerate() {
            let r = self.rect_control(c);
            lugares[fila::CONTROLES as usize + k] = (c.fila(), r);
            let nombre = if c.es_filtro() {
                // «Ø» y «a», chicos, pegados a su campo.
                let w = ancho_texto_con(c.etiqueta(), &Fuente::PEQUENA) as i32;
                Rect::new(r.x - w - 5, r.y + 7, w as u32, Fuente::PEQUENA.alto)
            } else {
                Rect::new(r.x - 150, r.y + 7, 145, Fuente::PEQUENA.alto)
            };
            lugares[fila::NOMBRES as usize + k] = (c.fila_nombre(), nombre);
        }
        let abajo = Rect::new(area.x + ANCHO_LISTA + 24, area.bottom() as i32 - 40, (area.w as i32 - ANCHO_LISTA - 36).max(0) as u32, Fuente::NORMAL.alto);
        lugares[fila::AYUDA as usize] = (fila::AYUDA, abajo);
        lugares[fila::ERROR as usize] = (fila::ERROR, abajo);
        for (e, r) in lugares {
            // Cada uno va suelto: siempre entra (la lista de una desplegable, si no cabe hasta
            // el pie, queda donde estaba).
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// Lo que se ve de cada pieza al mover el puntero: su estado (encima, hundida, abierta…), el
    /// renglón marcado y si está a la vista (para pedir dibujar solo si cambió algo).
    fn foto(&self) -> [(u128, i64, bool); N] {
        use rustgraph_logica::tensor::c0;
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or((0, 0, false), |t| (t.bits(c0::ESTADO) as u128, t.entero(c0::MARCADO), t.visible())))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Devuelve `(redibujar, respuesta)`. Es modal: recibe todos los eventos.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaHerramientas>) {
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
                    return (true, Some(RespuestaHerramientas::Cancelar));
                }
                if self.teclado.ctrl && self.teclado.letra(k) == Some('s') {
                    return (true, self.boton(Boton::Guardar));
                }
            }
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => self.puntero = p,
            _ => {}
        }
        self.sincronizar_lista();
        let antes = self.foto();
        let s = self.d.vuelta(&rustgraph_logica::Entrada::de_evento(ev, self.puntero).con_teclado(self.teclado), self.condiciones());
        let (mut respuesta, mut aplicar, mut siguiente, mut filtrar) = (None, false, false, false);
        let mut corrio = [0u16; 8];
        let n = s.funciones().len().min(corrio.len());
        corrio[..n].copy_from_slice(&s.funciones()[..n]);
        for &f in &corrio[..n] {
            match FUNCIONES.get(f as usize).copied() {
                Some("cancelar") => respuesta = self.boton(Boton::Cancelar),
                Some("guardar") => respuesta = self.boton(Boton::Guardar),
                Some("nueva") => respuesta = self.boton(Boton::Nueva),
                Some("duplicar") => respuesta = self.boton(Boton::Duplicar),
                Some("borrar") => respuesta = self.boton(Boton::Borrar),
                Some("usar") => respuesta = self.boton(Boton::Usar),
                Some("elegir") => {
                    if let Some(i) = self.d.elegido(fila::LISTA).filter(|&k| k < self.n_vista).map(|k| self.vista[k] as usize) {
                        if i != self.elegida {
                            self.elegida = i;
                            self.cargar_controles();
                        }
                    }
                }
                Some("cambio") => aplicar = true,
                Some("filtrar") => filtrar = true,
                Some("siguiente") => siguiente = true,
                _ => {}
            }
        }
        // Lo escrito en un campo se valida al instante.
        for c in CONTROLES {
            if c.campo().is_some() && self.d.tomar_cambios(c.fila()) != 0 {
                if c.es_filtro() {
                    filtrar = true;
                } else {
                    aplicar = true;
                }
            }
        }
        if aplicar {
            self.aplicar();
        }
        if filtrar {
            self.filtrar();
        }
        if siguiente {
            // Enter en un campo: al siguiente, como Tab.
            self.d.vuelta(&rustgraph_logica::Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Tecla(codigo::TAB)), self.condiciones());
        }
        self.sincronizar_lista();
        self.refrescar();
        let movio = matches!(ev, Evento::MouseMove(_));
        (!movio || antes != self.foto() || respuesta.is_some(), respuesta)
    }

    fn boton(&mut self, b: Boton) -> Option<RespuestaHerramientas> {
        match b {
            Boton::Guardar => {
                if !self.error.esta_vacio() {
                    return None; // primero corregir
                }
                return Some(RespuestaHerramientas::Guardar);
            }
            Boton::Cancelar => return Some(RespuestaHerramientas::Cancelar),
            Boton::Nueva | Boton::Duplicar => {
                let t = self.biblioteca.t_libre();
                let base = if b == Boton::Duplicar { self.ficha() } else { None };
                let f = match base {
                    Some(f) => {
                        let mut nombre: TextoFijo<40> = TextoFijo::de(f.herramienta.nombre.como_str());
                        nombre.agregar(" copia");
                        Ficha { numero_t: t, corrector_h: t, corrector_d: t, herramienta: Herramienta { nombre: Nombre::nuevo(nombre.como_str()), ..f.herramienta }, ..f }
                    }
                    None => Ficha::nueva(
                        t,
                        Herramienta::nueva("Nueva herramienta", TipoHerramienta::Fresa, Q64::de_entero(6), Q64::de_entero(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa),
                    ),
                };
                if self.biblioteca.agregar(f).is_ok() {
                    self.elegida = self.biblioteca.posicion(t).unwrap_or(0);
                    self.cargar_controles();
                    self.enfocar(Some(Control::Nombre));
                } else {
                    self.error = TextoFijo::de("La biblioteca está llena.");
                }
            }
            Boton::Borrar => {
                if let Some(f) = self.ficha() {
                    self.biblioteca.quitar(f.numero_t);
                    self.elegida = self.elegida.min(self.biblioteca.len().saturating_sub(1));
                    self.cargar_controles();
                }
            }
            Boton::Usar => {
                if let Some(f) = self.ficha() {
                    self.biblioteca.activa = Some(f.numero_t);
                }
            }
        }
        None
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.ubicar(area);
        self.sincronizar_lista();
        self.refrescar();
        let ayuda = self.ayuda();
        let filas = Filas::de(&self.biblioteca, &self.vista[..self.n_vista]);
        let textos = [ayuda.como_str(), self.error.como_str()];
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &filas);
        // La raya bajo el título.
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        // Encima: la lista abierta de una desplegable.
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &textos);
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, &'a mut [TensorWidget], N, O> {
        &self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use componentes::teclado::Distribucion;
    extern crate std;

    const AREA: Rect = Rect::new(40, 40, 960, 600);

    fn ventana() -> VentanaHerramientas<'static> {
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaHerramientas::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.abrir(&Biblioteca::de_fabrica());
        v.ubicar(AREA);
        v
    }

    fn tecla(v: &mut VentanaHerramientas, k: u32) {
        v.procesar(&Evento::TeclaPresionada(k), AREA);
        v.procesar(&Evento::TeclaLiberada(k), AREA);
    }

    fn escribir(v: &mut VentanaHerramientas, c: Control, teclas: &[u32]) {
        v.enfocar(Some(c));
        v.poner_texto(c.campo().unwrap() as u8, "");
        for &k in teclas {
            tecla(v, k);
        }
    }

    fn apretar(v: &mut VentanaHerramientas, b: Boton) -> Option<RespuestaHerramientas> {
        let p = v.rect_boton(b).centro();
        clic(v, p)
    }

    fn clic(v: &mut VentanaHerramientas, p: Point2D) -> Option<RespuestaHerramientas> {
        v.procesar(&Evento::MouseMove(p), AREA);
        let a = v.procesar(&Evento::MouseClick(p), AREA).1;
        v.procesar(&Evento::MouseSuelto(p), AREA).1.or(a)
    }

    #[test]
    fn editar_no_borra_lo_que_el_formulario_no_muestra() {
        let texto = b"[T1]\nnombre = Fresa 8\ndiametro = 8\nlargo_corte = 20\nlargo_total = 60\nvastago = 6\nhelice = abajo 30\nrecubrimiento = tin\n";
        let b = Biblioteca::leer(texto).unwrap();
        let mut v = ventana();
        v.abrir(&b);
        escribir(&mut v, Control::Diametro, &[8]); // "7"
        let f = v.ficha().unwrap();
        assert_eq!(f.herramienta.diametro, Q64::de_entero(7), "{}", v.error());
        assert_eq!(f.cuerpo, b.buscar(1).unwrap().cuerpo);
        assert_eq!(f.helice, b.buscar(1).unwrap().helice);
        assert_eq!(f.recubrimiento, cam_biblioteca::perfil::Recubrimiento::TiN);
    }

    #[test]
    fn editar_valida_al_instante() {
        let mut v = ventana();
        assert_eq!(v.ficha().unwrap().numero_t, 1, "abre en la activa");
        // Diámetro "8,5" (coma decimal: tecla 51).
        escribir(&mut v, Control::Diametro, &[9, 51, 6]);
        assert_eq!(v.ficha().unwrap().herramienta.diametro, Q64::de_fraccion(17, 2));
        assert_eq!(v.error(), "");
        // Diámetro inválido: la ficha queda como estaba y se avisa; «Guardar» se apaga.
        escribir(&mut v, Control::Diametro, &[11]); // "0"
        assert_eq!(v.ficha().unwrap().herramienta.diametro, Q64::de_fraccion(17, 2));
        assert!(v.error().contains("diámetro"), "{}", v.error());
        assert_eq!(v.boton(Boton::Guardar), None, "no guarda con errores");
        assert_eq!(apretar(&mut v, Boton::Guardar), None, "apagado no se toca");
        escribir(&mut v, Control::Diametro, &[8]); // "7"
        assert_eq!(v.error(), "");
        assert_eq!(apretar(&mut v, Boton::Guardar), Some(RespuestaHerramientas::Guardar));
    }

    #[test]
    fn vc_y_fz_ponen_las_rpm_y_el_avance() {
        let mut v = ventana();
        let rpm = |v: &VentanaHerramientas| std::string::String::from(v.linea(Control::Rpm.campo().unwrap() as u8).texto());
        let avance = |v: &VentanaHerramientas| std::string::String::from(v.linea(Control::Avance.campo().unwrap() as u8).texto());
        assert_eq!(rpm(&v), "12000");
        // Vc 226 con la fresa de 6: 11990 rpm, y se ve en su campo.
        escribir(&mut v, Control::Vc, &[3, 3, 7]);
        assert_eq!(v.error(), "");
        assert_eq!(v.ficha().unwrap().corte.vc, Some(Q64::de_entero(226)));
        assert_eq!(v.ficha().unwrap().corte.rpm, 11_990);
        assert_eq!(rpm(&v), "11990");
        // fz 0,033 con 2 filos: 0,033 · 2 · 11990 = 791,34 mm/min.
        escribir(&mut v, Control::Fz, &[11, 51, 11, 4, 4]);
        assert_eq!(v.error(), "");
        assert_eq!(avance(&v), "791.34");
        // Con 3 filos, más avance; con otro diámetro, otras rpm.
        escribir(&mut v, Control::Filos, &[4]);
        assert_eq!(avance(&v), "1187.01");
        escribir(&mut v, Control::Diametro, &[2, 3]);
        assert_eq!(rpm(&v), "5995");
        // Vacío: no se usa (las rpm quedan las últimas calculadas: con Vc 2, 53).
        escribir(&mut v, Control::Vc, &[3, codigo::RETROCESO]);
        assert_eq!(v.ficha().unwrap().corte.vc, None);
        assert_eq!(v.ficha().unwrap().corte.rpm, 53);
        assert_eq!(rpm(&v), "53");
        // Cero filos no: se dice y la ficha queda.
        escribir(&mut v, Control::Filos, &[11]);
        assert!(v.error().contains("filo"), "{}", v.error());
        assert_eq!(v.ficha().unwrap().corte.filos, 3);
        escribir(&mut v, Control::Filos, &[3]);
        // El comentario va a la ficha.
        escribir(&mut v, Control::Comentario, &[2, 3]);
        assert_eq!(v.ficha().unwrap().comentario.como_str(), "12");
        assert_eq!(apretar(&mut v, Boton::Guardar), Some(RespuestaHerramientas::Guardar));
    }

    #[test]
    fn punta_cambia_los_campos_visibles() {
        let mut v = ventana();
        assert!(!v.visible(Control::PuntaRadio));
        v.enfocar(Some(Control::Punta));
        tecla(&mut v, codigo::ABAJO); // Esférica
        assert!(v.visible(Control::PuntaRadio) && !v.visible(Control::PuntaAngulo));
        assert!(matches!(v.ficha().unwrap().herramienta.tipo_punta, TipoPunta::Esferica { .. }));
        // Tab salta los campos ocultos; Enter en un campo pasa al siguiente.
        v.enfocar(Some(Control::Punta));
        tecla(&mut v, codigo::TAB);
        assert_eq!(v.foco(), Some(Control::PuntaRadio));
        tecla(&mut v, codigo::ENTER);
        assert_eq!(v.foco(), Some(Control::Lateral));
    }

    #[test]
    fn nueva_duplicar_borrar_y_usar() {
        let mut v = ventana();
        let n = v.biblioteca.len();
        apretar(&mut v, Boton::Duplicar);
        assert_eq!(v.biblioteca.len(), n + 1);
        let f = v.ficha().unwrap();
        assert_eq!(f.numero_t, 6);
        assert_eq!(f.herramienta.nombre.como_str(), "Fresa plana 6 copia");
        assert_eq!(v.foco(), Some(Control::Nombre), "listo para escribir el nombre");
        apretar(&mut v, Boton::Usar);
        assert_eq!(v.biblioteca.activa, Some(6));
        apretar(&mut v, Boton::Borrar);
        assert_eq!(v.biblioteca.len(), n);
        assert_eq!(v.biblioteca.activa, None);
        apretar(&mut v, Boton::Nueva);
        assert_eq!(v.ficha().unwrap().herramienta.nombre.como_str(), "Nueva herramienta");
        // Cambiar el número T a uno ocupado: avisa.
        escribir(&mut v, Control::Numero, &[3]); // "2"
        assert!(v.error().contains("T2"), "{}", v.error());
        // Sin herramientas, Duplicar, Borrar y Usar no hacen nada.
        let mut w = ventana();
        w.abrir(&Biblioteca::vacia());
        apretar(&mut w, Boton::Duplicar);
        assert!(w.biblioteca.esta_vacia());
    }

    /// Elige la opción `i` de la lista desplegable `c` con el teclado (desde la primera).
    fn elegir_opcion(v: &mut VentanaHerramientas, c: Control, i: usize) {
        v.enfocar(Some(c));
        for _ in 0..c.opciones().len() {
            tecla(v, codigo::ARRIBA);
        }
        for _ in 0..i {
            tecla(v, codigo::ABAJO);
        }
    }

    /// Los números T que muestra la lista.
    fn en_lista(v: &VentanaHerramientas) -> std::vec::Vec<u32> {
        v.vista[..v.n_vista].iter().map(|&i| v.biblioteca.en(i as usize).unwrap().numero_t).collect()
    }

    #[test]
    fn el_filtro_achica_la_lista() {
        let mut v = ventana();
        assert_eq!(en_lista(&v), [1, 2, 3, 4, 5]);
        // Brocas: la elegida (T1, fresa) no cumple: se elige la broca.
        elegir_opcion(&mut v, Control::FTipo, 2);
        assert_eq!(v.indice(Control::FTipo), 2);
        assert_eq!(en_lista(&v), [4]);
        assert_eq!(v.ficha().unwrap().numero_t, 4, "salta a la primera que cumple");
        assert_eq!(v.linea(1).texto(), "Broca 5", "y la muestra");
        assert!(v.ayuda().como_str().starts_with("Filtro: 1 de 5."), "{}", v.ayuda().como_str());
        // Todos los tipos (con la flecha pasa por «Fresa»: la broca no cumple y se elige la T1),
        // y Ø de 5 a 6.
        elegir_opcion(&mut v, Control::FTipo, 0);
        assert_eq!(v.ficha().unwrap().numero_t, 1);
        escribir(&mut v, Control::FDesde, &[6]);
        escribir(&mut v, Control::FHasta, &[7]);
        assert_eq!(en_lista(&v), [1, 3, 4, 5]);
        assert_eq!(v.error(), "", "el filtro no es un error de la ficha");
        // La elegida no desaparece mientras se le cambia el diámetro.
        escribir(&mut v, Control::Diametro, &[9]); // 8
        assert_eq!(v.ficha().unwrap().herramienta.diametro, Q64::de_entero(8));
        assert_eq!(en_lista(&v), [1, 3, 4, 5], "la fresa de 8 sigue: es la que se edita");
        // Elegida otra (la fila 2 es la T4), la de 8 ya no cumple y se va.
        let l = v.rect_lista();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        clic(&mut v, Point2D::new(l.x + 40, l.y + 2 * alto + 10));
        assert_eq!(v.ficha().unwrap().numero_t, 4);
        assert_eq!(en_lista(&v), [3, 4, 5]);
        // Con la flecha, la siguiente de la lista filtrada es la T5.
        tecla(&mut v, codigo::ABAJO);
        assert_eq!(v.ficha().unwrap().numero_t, 5);
        // Nada cumple: se ve la elegida y se dice.
        escribir(&mut v, Control::FDesde, &[2, 11, 11]); // 100
        assert_eq!(en_lista(&v), [5]);
        assert!(v.ayuda().como_str().contains("Ninguna"), "{}", v.ayuda().como_str());
        // Nueva: aparece aunque no cumpla (es la que se edita).
        apretar(&mut v, Boton::Nueva);
        assert_eq!(v.ficha().unwrap().numero_t, 6);
        assert!(en_lista(&v).contains(&6));
        // Sin filtro, todas; el filtro no se borra al cargar otra ficha.
        escribir(&mut v, Control::FDesde, &[codigo::RETROCESO]);
        escribir(&mut v, Control::FHasta, &[codigo::RETROCESO]);
        assert!(v.filtro().vacio());
        assert_eq!(en_lista(&v), [1, 2, 3, 4, 5, 6]);
        elegir_opcion(&mut v, Control::FPunta, 2);
        assert_eq!(en_lista(&v), [3], "esférica: salta a la T3");
        elegir_opcion(&mut v, Control::FPunta, 0);
        elegir_opcion(&mut v, Control::FMaterial, 1);
        assert!(v.ayuda().como_str().contains("Ninguna"), "ninguna dice su material");
    }

    #[test]
    fn material_y_portaherramientas() {
        let mut v = ventana();
        elegir_opcion(&mut v, Control::Material, 2);
        assert_eq!(v.ficha().unwrap().material, MaterialHerramienta::Hss);
        // El porta: con uno solo se dice; con los tres va a la ficha.
        escribir(&mut v, Control::PortaDiametro, &[3, 6]); // 25
        assert!(v.error().contains("portaherramientas"), "{}", v.error());
        assert_eq!(v.ficha().unwrap().porta, None);
        escribir(&mut v, Control::PortaLargo, &[5, 11]); // 40
        escribir(&mut v, Control::Voladizo, &[4, 11]); // 30
        assert_eq!(v.error(), "");
        assert_eq!(v.ficha().unwrap().porta, Some(Porta { diametro: Q64::de_entero(25), largo: Q64::de_entero(40), voladizo: Q64::de_entero(30) }));
        // Otra y de vuelta: se carga lo guardado.
        let l = v.rect_lista();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        clic(&mut v, Point2D::new(l.x + 40, l.y + alto + 10));
        assert_eq!(v.linea(Control::PortaDiametro.campo().unwrap() as u8).texto(), "");
        assert_eq!(v.indice(Control::Material), 0);
        clic(&mut v, Point2D::new(l.x + 40, l.y + 10));
        assert_eq!(v.linea(Control::Voladizo.campo().unwrap() as u8).texto(), "30");
        assert_eq!(v.indice(Control::Material), 2);
        // Los tres vacíos: sin porta.
        for c in [Control::PortaDiametro, Control::PortaLargo, Control::Voladizo] {
            escribir(&mut v, c, &[]);
            tecla(&mut v, codigo::RETROCESO);
        }
        assert_eq!(v.error(), "");
        assert_eq!(v.ficha().unwrap().porta, None);
    }

    #[test]
    fn clic_en_la_lista_y_dibujo() {
        let mut v = ventana();
        let l = v.rect_lista();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        clic(&mut v, Point2D::new(l.x + 40, l.y + 3 * alto + 10));
        assert_eq!(v.ficha().unwrap().numero_t, 4);
        assert_eq!(v.linea(1).texto(), "Broca 5");
        // Con la lista elegida, las flechas recorren.
        tecla(&mut v, codigo::ARRIBA);
        assert_eq!(v.ficha().unwrap().numero_t, 3);
        let (w, h) = (1100u32, 700u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::clara(), Paleta::oscura()] {
            v.dibujar(&s, &pa, AREA);
        }
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        rustgraph_png::guardar_surface_png(&std::format!("{capturas}/ventana_herramientas.png"), &s).ok();
        // El puntero quieto en el fondo no pide dibujar.
        v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 500, AREA.bottom() as i32 - 60)), AREA);
        assert!(!v.procesar(&Evento::MouseMove(Point2D::new(AREA.x + 501, AREA.bottom() as i32 - 60)), AREA).0);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaHerramientas::Cancelar));
    }
}
