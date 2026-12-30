//! Diseño de piezas: croquis 2D paramétrico ([`croquis`]) dentro del
//! CAM. Se dibuja con el ratón (líneas, rectángulos, círculos, arcos y puntos),
//! se atan las figuras con restricciones y cotas que mueven la geometría, y el
//! resultado pasa directo al proceso de mecanizado (sin DXF de por medio).
//!
//! Colores: azul = todavía se puede mover (subdefinido); blanco/negro =
//! totalmente definido; punteado = geometría de construcción (no se mecaniza).
//!
//! Toda la memoria grande (croquis, resolutor e historia para deshacer) la da
//! quien crea el diseño, en un solo bloque de [`bytes_memoria`] bytes.

use crate::config::TextoFijo;
use croquis::tallado::{MezclaRelieve, Relieve, TipoForma};
use crate::iconos::{self as ic, Ico};
use crate::render3d::{self, EstiloVista};
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use cam_biblioteca::contorno::Figura;
use cam_biblioteca::dxf::{self, ErrorDxf, ItemDxf};
use rustgraph_interfaz::{solo_lineas, LineasFijas};
use rustgraph_logica::Relaciones;
use componentes::teclado::{codigo, Teclado};
use componentes::vista::{Camara, PasoVentana, ZoomVentana, VENTANA_MIN};
use croquis::extrusion::{self, Direccion, TipoExtrusion, TramoContorno, MAX_CONTORNO, MAX_POLIGONO};
use croquis::transformar::{self as tr, Transformacion};
use croquis::restriccion::{signo_de, signo_tangente};
use croquis::{CeroValido, Croquis, Estado, Forma, Resolutor, Resultado, Tipo, Trazo, MAX_ENTIDADES};
use motor::q64::{Caja3, Punto2, Punto3, Vector3, Q64};
use motor::{Point2D, Rect};
use rustgraph_render::{LineStyle, Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Estados guardados para deshacer.
pub const HISTORIA: usize = 32;
/// Ancho inicial del panel de la izquierda (árbol de la pieza o propiedades
/// del comando); se cambia arrastrando su borde derecho.
pub const ANCHO_PANEL: u32 = 250;
/// Límites del ancho del panel.
const PANEL_MIN: u32 = 200;
const PANEL_MAX: u32 = 560;
/// Mitad de la franja del borde que se agarra para cambiar el ancho.
const AGARRE: i32 = 4;
/// Capas que se ofrecen (el proceso propone la operación según el nombre).
pub const CAPAS: [&str; 3] = ["CONTORNO", "AGUJEROS", "GRABADO"];
/// Distancia de enganche, en píxeles.
const ENGANCHE_PX: i64 = 10;
/// Se puede elegir todo el sketch: lo que no entrara quedaría sin maquinar.
const SELECCION_MAX: usize = MAX_ENTIDADES;

mod fuentes;
mod herr_maquinado;
mod lineas;
pub use fuentes::{FuenteMaquinado, MAX_FUENTES};
use crate::carteles;
mod panel;
mod tallado;
mod trabajo;
pub use herr_maquinado::HerrCorta;
/// Los tensores del panel de la izquierda (los toma de la reserva de `main`).
pub const TENSORES_PANEL: usize = panel::TENSORES + carteles::TENSORES;
use herr_maquinado::{HerrMaquinados, ListaHerr};
pub use trabajo::{Bloque, MATERIALES};
use trabajo::{EsperaCara, FichaMaterial, Marcas, HOJA_BLOQUE};

const fn alinear(n: usize) -> usize {
    (n + 15) & !15
}

/// Qué clase de paso de la historia es.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Paso {
    Cambio,
    /// Solo entró a un sketch: deshacer lo saltea.
    Entrada,
}

/// Lo que se deshace además del croquis de la hoja de ese paso: el material,
/// los sketchs, los pasantes, cuerpos, operaciones y biseles.
#[derive(Copy, Clone)]
struct EstadoPieza {
    paso: Paso,
    hoja: u8,
    n_hojas: u8,
    apoyos: [Apoyo; MAX_HOJAS],
    borradas: u32,
    bloque: Option<Bloque>,
    pasante: Marcas,
    separada: Marcas,
    herr_maq: HerrMaquinados,
    operaciones: [OpCuerpo; MAX_OPERACIONES],
    n_operaciones: usize,
    biseles: [BiselDiseno; crate::masa::MAX_BISELES],
    n_biseles: usize,
}

/// Bytes de la historia: los croquis y, después, el estado de la pieza de cada paso.
const fn bytes_historia() -> usize {
    (alinear(core::mem::size_of::<Croquis>()) + alinear(core::mem::size_of::<EstadoPieza>())) * HISTORIA
}

/// Bytes de memoria para [`Diseno::nuevo`].
pub const fn bytes_memoria() -> usize {
    // El croquis activo, uno guardado por plano, la historia y el resolutor.
    64 + alinear(core::mem::size_of::<Croquis>()) * (1 + MAX_HOJAS) + bytes_historia() + alinear(core::mem::size_of::<Resolutor>()) + alinear(core::mem::size_of::<crate::masa::Solido>()) + 16
}

/// Toma un `T` del principio de `buf` (alineado), en cero, y devuelve el resto.
fn tomar<'a, T: CeroValido>(buf: &'a mut [u8]) -> Option<(&'a mut T, &'a mut [u8])> {
    let desfase = buf.as_ptr().align_offset(core::mem::align_of::<T>());
    if desfase > buf.len() {
        return None;
    }
    let (_, resto) = buf.split_at_mut(desfase);
    let n = alinear(core::mem::size_of::<T>()).min(resto.len());
    if n < core::mem::size_of::<T>() {
        return None;
    }
    let (este, resto) = resto.split_at_mut(n);
    Some((croquis::en_memoria::<T>(este)?, resto))
}

// ── Planos de trabajo ────────────────────────────────────────────────

/// Plano donde se dibuja el croquis (y hacia dónde se extruye).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Plano {
    /// XY: la cara que ve la fresa. Extrusión hacia +Z.
    Superior,
    /// XZ (mirando desde el frente): X a la derecha, Z arriba. Extrusión
    /// positiva hacia quien mira (−Y).
    Frontal,
    /// YZ (mirando desde la derecha): Y a la derecha, Z arriba. Extrusión
    /// positiva hacia quien mira (+X).
    Lateral,
}

pub const PLANOS: [Plano; 3] = [Plano::Superior, Plano::Frontal, Plano::Lateral];

impl Plano {
    pub fn nombre(self) -> &'static str {
        match self {
            Plano::Superior => "Superior",
            Plano::Frontal => "Frontal",
            Plano::Lateral => "Lateral",
        }
    }
    fn indice(self) -> usize {
        self as usize
    }
    fn clave(self) -> &'static str {
        match self {
            Plano::Superior => "superior",
            Plano::Frontal => "frontal",
            Plano::Lateral => "lateral",
        }
    }
    /// Punto del mundo → coordenadas del croquis de este plano (proyección).
    pub fn local(self, p: Punto3) -> Punto2 {
        match self {
            Plano::Superior => Punto2::new(p.x, p.y),
            Plano::Frontal => Punto2::new(p.x, p.z),
            Plano::Lateral => Punto2::new(p.y, p.z),
        }
    }

    /// Punto del croquis (u, v) a distancia `w` del plano → mundo.
    pub fn mundo(self, q: Punto2, w: Q64) -> Punto3 {
        match self {
            Plano::Superior => Punto3::new(q.x, q.y, w),
            Plano::Frontal => Punto3::new(q.x, -w, q.y),
            Plano::Lateral => Punto3::new(w, q.x, q.y),
        }
    }
}

/// Hojas de dibujo: las tres primeras, los planos de los archivos anteriores;
/// las demás son los sketchs (cada uno en una cara).
pub const MAX_HOJAS: usize = 32;

/// Dónde se apoya una hoja de croquis.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Apoyo {
    Plano(Plano),
    /// Una de las seis caras del material.
    Bloque(cam_biblioteca::proceso::CaraMecanizado),
    /// Tapa de la extrusión `k` de la hoja `hoja`: `cara` 1 = la del lado +w
    /// de esa hoja, 0 = la del lado −w (como las caras de la vista 3D).
    Cara { hoja: u8, k: u16, cara: u8 },
    /// Cara lateral plana de la extrusión `k` de la hoja `hoja`: la del lado
    /// recto `figura` (una línea del croquis).
    Lado { hoja: u8, k: u16, figura: u16 },
}

/// Marco de una hoja de croquis: origen y ejes (u, v en el dibujo; w hacia
/// donde se extruye), ortonormales y derechos. Los tres planos son casos
/// particulares; una tapa es el marco de su hoja corrido (e invertido si mira
/// hacia −w); una cara lateral, un marco sobre el lado recto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Soporte {
    pub o: Punto3,
    pub u: Vector3,
    pub v: Vector3,
    pub w: Vector3,
}

impl Soporte {
    pub const fn de(base: Plano) -> Self {
        let (u, v, w) = match base {
            Plano::Superior => (Vector3::X, Vector3::Y, Vector3::Z),
            Plano::Frontal => (Vector3::X, Vector3::Z, Vector3::new(Q64::CERO, Q64(-Q64::UNO.0), Q64::CERO)),
            Plano::Lateral => (Vector3::Y, Vector3::Z, Vector3::X),
        };
        Self { o: Punto3::ORIGEN, u, v, w }
    }
    /// Punto de la hoja (u, v) a distancia `w` → mundo.
    pub fn mundo(&self, q: Punto2, w: Q64) -> Punto3 {
        self.o + self.u.escalar(q.x) + self.v.escalar(q.y) + self.w.escalar(w)
    }
    /// Punto del mundo → coordenadas de la hoja (proyección).
    pub fn local(&self, p: Punto3) -> Punto2 {
        let d = p - self.o;
        Punto2::new(d.punto(&self.u), d.punto(&self.v))
    }
    /// Distancia (con signo) del punto al plano de la hoja.
    pub fn altura(&self, p: Punto3) -> Q64 {
        (p - self.o).punto(&self.w)
    }
    /// La hoja de una tapa a distancia `w`: mirando hacia +w (`afuera` en ese
    /// sentido) o hacia −w (con u invertida, para verla desde ese lado).
    pub fn en_tapa(&self, w: Q64, hacia_mas: bool) -> Self {
        let o = self.o + self.w.escalar(w);
        if hacia_mas { Self { o, ..*self } } else { Self { o, u: -self.u, v: self.v, w: -self.w } }
    }
    /// El marco del sólido (Q64, el mismo).
    pub fn marco(&self) -> crate::masa::Marco {
        let v3 = |v: Vector3| [v.x, v.y, v.z];
        crate::masa::Marco { o: [self.o.x, self.o.y, self.o.z], u: v3(self.u), v: v3(self.v), w: v3(self.w) }
    }
    /// El plano de trabajo más parecido (por hacia dónde mira).
    pub fn plano_cercano(&self) -> Plano {
        let (x, y, z) = (self.w.x.abs(), self.w.y.abs(), self.w.z.abs());
        if z >= x && z >= y {
            Plano::Superior
        } else if y >= x {
            Plano::Frontal
        } else {
            Plano::Lateral
        }
    }
}

/// Operaciones entre cuerpos que se guardan (en orden).
pub const MAX_OPERACIONES: usize = 12;

/// Las direcciones de un saliente, en el orden de su lista.
const DIRECCIONES: [Direccion; 3] = [Direccion::Positiva, Direccion::Negativa, Direccion::Simetrica];
/// Los tipos de combinar, en el orden de su lista.
const TIPOS_COMBINAR: [TipoCombinar; 3] = [TipoCombinar::Sumar, TipoCombinar::Restar, TipoCombinar::Comun];

/// Cómo se combinan los cuerpos.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoCombinar {
    Sumar,
    Restar,
    Comun,
}

impl TipoCombinar {
    pub fn nombre(self) -> &'static str {
        match self {
            TipoCombinar::Sumar => "sumar",
            TipoCombinar::Restar => "restar",
            TipoCombinar::Comun => "común",
        }
    }
    fn clave(self) -> &'static str {
        match self {
            TipoCombinar::Comun => "comun",
            _ => self.nombre(),
        }
    }
}

/// Operación entre cuerpos (los cuerpos se numeran como en ese momento).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OpCuerpo {
    /// Al cuerpo `principal` se le suman, restan o intersecan los de `otros` (máscara), que desaparecen.
    Combinar { tipo: TipoCombinar, principal: u8, otros: u16 },
    /// Corta todos los cuerpos con el plano a esa distancia: cada uno queda en dos.
    Dividir { plano: Plano, distancia: Q64 },
}

/// Redondeo o chaflán de las aristas de una tapa de una extrusión (las que
/// la separan de los lados de las figuras `figuras`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct BiselDiseno {
    pub hoja: u8,
    pub k: u16,
    pub tapa: u8,
    pub medida: Q64,
    pub chaflan: bool,
    pub figuras: [u16; crate::masa::MAX_LADOS_BISEL],
    pub n: u8,
}

/// Objetos y capas de los avisos de cambio (`Evento::cambio_capa` del bus):
/// la pieza entera es el objeto 0 y cada cuerpo, `OBJETO_CUERPO + c`; la capa
/// 0 es la transformación, la 1 el contenido (geometría) y la 2 la apariencia.
pub const OBJETO_PIEZA: u8 = 0;
pub const OBJETO_CUERPO: u8 = 64;
pub const CAPA_GEOMETRIA: u8 = 1;
pub const CAPA_APARIENCIA: u8 = 2;

/// Apariencia de un cuerpo (la capa de apariencia del objeto): color y si se ve.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Apariencia {
    pub color: [u8; 3],
    pub oculto: bool,
}

/// Colores que se ofrecen para los cuerpos (el primero, acero).
pub const COLORES: [[u8; 3]; 8] = [
    [160, 176, 200],
    [214, 168, 112],
    [126, 190, 140],
    [212, 128, 140],
    [154, 140, 210],
    [112, 190, 206],
    [214, 200, 110],
    [190, 190, 190],
];

// ── Herramientas y acciones ──────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Herramienta {
    Seleccionar,
    Linea,
    Rectangulo,
    Circulo,
    Arco,
    Punto,
    /// Borra el tramo de figura entre intersecciones.
    Recortar,
    /// Texto para grabar.
    Texto,
    /// Transformaciones de lo elegido.
    Mover,
    Copiar,
    Rotar,
    Espejo,
    MatrizCircular,
    /// Líneas especiales: la paralela a una línea por un punto, la perpendicular desde un
    /// punto a una figura y la más cercana entre dos figuras.
    Paralela,
    Perpendicular,
    MasCercana,
}

impl Herramienta {
    /// Herramientas que trabajan sobre lo elegido (no lo borran al elegirlas).
    fn usa_seleccion(self) -> bool {
        matches!(self, Herramienta::Mover | Herramienta::Copiar | Herramienta::Rotar | Herramienta::Espejo | Herramienta::MatrizCircular)
    }

    fn indicacion(self, pasos: usize) -> &'static str {
        match (self, pasos) {
            (Herramienta::Seleccionar, _) => "Clic elige una figura o un área cerrada (Mayús suma). Ventana: a la derecha, lo de adentro; a la izquierda, lo que toca. Ctrl+arrastrar desplaza.",
            (Herramienta::Mover | Herramienta::Copiar, 0) => "Clic en el punto base.",
            (Herramienta::Mover, _) => "Clic en el destino o escribí «dx dy» y Enter.",
            (Herramienta::Copiar, _) => "Clic en cada destino (o «dx dy» y Enter) para copiar. Esc termina.",
            (Herramienta::Rotar, 0) => "Rotar: clic en el centro.",
            (Herramienta::Rotar, 1) => "Rotar: escribí el ángulo (grados, antihorario) y Enter, o clic en una referencia.",
            (Herramienta::Rotar, _) => "Rotar: clic donde tiene que quedar la referencia.",
            (Herramienta::Espejo, 0) => "Espejo: clic en el primer punto del eje.",
            (Herramienta::Espejo, _) => "Espejo: clic en el segundo punto del eje (se hace una copia reflejada).",
            (Herramienta::MatrizCircular, _) => "Matriz circular: clic en el centro.",
            (Herramienta::Linea, 0) => "Línea: clic en el primer punto.",
            (Herramienta::Linea, _) => "Línea: clic en el siguiente punto o escribí el largo y Enter. Esc termina.",
            (Herramienta::Rectangulo, 0) => "Rectángulo: clic en una esquina.",
            (Herramienta::Rectangulo, _) => "Rectángulo: clic en la esquina opuesta o escribí «ancho alto» y Enter.",
            (Herramienta::Circulo, 0) => "Círculo: clic en el centro.",
            (Herramienta::Circulo, _) => "Círculo: clic para el radio o escribí el diámetro y Enter.",
            (Herramienta::Arco, 0) => "Arco: clic en el centro.",
            (Herramienta::Arco, 1) => "Arco: clic en el punto inicial (o escribí el radio y Enter).",
            (Herramienta::Arco, _) => "Arco: clic en el punto final (sentido antihorario).",
            (Herramienta::Punto, _) => "Punto: clic donde va el agujero o la marca.",
            (Herramienta::Recortar, _) => "Recortar: clic en el tramo que sobra (se borra hasta los cortes más cercanos).",
            (Herramienta::Texto, 0) => "Texto: clic donde empieza (sobre la línea base).",
            (Herramienta::Texto, _) => "Texto: escribí el texto; Tab pasa a la altura (mm de las mayúsculas). Enter lo pone.",
            (Herramienta::Paralela, 0) => "Paralela: clic en la línea de referencia.",
            (Herramienta::Paralela, _) => "Paralela: clic en el punto por donde pasa (queda atada a la referencia). Esc termina.",
            (Herramienta::Perpendicular, 0) => "Perpendicular: clic en la línea, el círculo o el arco.",
            (Herramienta::Perpendicular, _) => "Perpendicular: clic en el punto de donde sale (queda atada a la figura). Esc termina.",
            (Herramienta::MasCercana, 0) => "Más cercana: clic en la primera figura (línea, círculo o arco).",
            (Herramienta::MasCercana, _) => "Más cercana: clic en la segunda figura.",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Accion {
    Herr(Herramienta),
    Horizontal,
    Vertical,
    Paralelo,
    Perpendicular,
    Igual,
    Tangente,
    Concentrico,
    Coincidente,
    PuntoMedio,
    Simetrico,
    Fijar,
    Cota,
    CotaH,
    CotaV,
    Construccion,
    Borrar,
    Empalme,
    Chaflan,
    Equidistancia,
    Extruir,
    CortarExtrusion,
    /// Relieve (tallado de superficies) de los contornos elegidos.
    Relieve,
    MatrizRectangular,
    CapaAnterior,
    CapaSiguiente,
}

/// Franja de arriba del panel (pestañas Árbol / Propiedades).
const ALTO_CABECERA: i32 = 30;

/// Zonas del panel de la izquierda que responden al ratón.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Zona {
    PestanaArbol,
    PestanaTrayectorias,
    Fila(usize),
    CampoTexto,
    CampoAltura,
    CapaAnterior,
    CapaSiguiente,
    /// El campo de la medida `i` de la ficha del material.
    Medida(usize),
}

/// Qué hace un clic en una fila del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum FilaAccion {
    Nada,
    /// Editar el croquis de ese plano.
    Hoja(usize),
    /// Elegir el contorno de la extrusión `k` de la hoja.
    Extrusion(usize, usize),
    /// Elegir un cuerpo (para combinar).
    Cuerpo(usize),
    /// Elegir una operación entre cuerpos (Supr la borra).
    Operacion(usize),
    /// Elegir un redondeo o chaflán 3D (Supr lo borra).
    Bisel(usize),
    Material,
    NuevoSketch,
}

/// Fila del árbol de la pieza.
#[derive(Copy, Clone)]
struct Fila {
    nivel: i32,
    icono: Ico,
    texto: TextoFijo<40>,
    extra: TextoFijo<24>,
    accion: FilaAccion,
}

/// Rectángulos del panel de propiedades del comando.
struct Disposicion {
    aceptar: Rect,
    cancelar: Rect,
    mensaje: Rect,
    campo: Option<Rect>,
    campo_altura: Option<Rect>,
    direccion: Option<Rect>,
    /// «Fusionar resultado» (salientes), el tipo de combinar y el plano de dividir.
    fusionar: Option<Rect>,
    tipo: Option<Rect>,
    /// La herramienta de un corte del sketch de arriba.
    herr: Option<Rect>,
    /// Debajo de los campos (para «Elegidos: N»).
    y_fin: i32,
}

/// Cómo se mecaniza un contorno extruido.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mecanizado {
    /// La pieza: contorno exterior, pasante.
    Exterior,
    /// Hueco pasante: contorno interior, pasante.
    InteriorPasante,
    /// Vaciado hasta esa profundidad desde la cara de arriba (un corte no
    /// pasante, o el rebaje alrededor de lo que sobresale).
    Vaciado(Q64),
    /// Redondeo (o chaflán) de la boca de un contorno, en escalones: el contorno entero,
    /// por afuera (`exterior`: la pieza, lo que sobresale) o por adentro (un hueco); la
    /// boca está a `desde` de la cara.
    Borde { medida: Q64, chaflan: bool, desde: Q64, exterior: bool },
}

/// Papel de cada extrusión al mecanizar.
#[derive(Copy, Clone, Debug)]
struct Rol {
    /// Su borde es el de la pieza (corte exterior pasante).
    exterior: bool,
    /// Vaciado de su interior hasta su cara de arriba (es más baja que la pieza).
    rebaje: Option<Q64>,
    /// Si es un corte: cómo se hace.
    corte: Option<Mecanizado>,
    /// Es isla del rebaje de estas extrusiones.
    isla_de: [bool; extrusion::MAX_EXTRUSIONES],
    /// No se puede hacer desde arriba.
    omitida: bool,
}

impl Default for Rol {
    fn default() -> Self {
        Rol { exterior: false, rebaje: None, corte: None, isla_de: [false; extrusion::MAX_EXTRUSIONES], omitida: false }
    }
}

/// Lo que el proceso necesita de la pieza extruida.
#[derive(Copy, Clone, Debug)]
pub struct PlanPieza {
    pub espesor: Q64,
    /// Capa (como la nombra `trazos_mecanizado`) y su operación.
    pub grupos: [(TextoFijo<24>, Mecanizado); cam_biblioteca::proceso::MAX_OPERACIONES],
    /// Número T elegido para cada grupo (0 = el que proponga el proceso).
    pub herr: [u32; cam_biblioteca::proceso::MAX_OPERACIONES],
    pub n: usize,
    /// Extrusiones que no se pueden hacer desde arriba (material sin nada
    /// debajo, cortes que no abren arriba).
    pub omitidos: u32,
    /// Vaciados (cortes no pasantes y rebajes).
    pub parciales: u32,
    /// Maquinados distintos que no entran en el proceso: no se genera a medias.
    pub sin_lugar: u32,
    /// Los de una pared: la trama con que se escriben (de costado).
    pub tramas: [Option<cam_biblioteca::generador::Trama>; cam_biblioteca::proceso::MAX_OPERACIONES],
}

impl PlanPieza {
    fn vacio(espesor: Q64) -> Self {
        Self { espesor, grupos: core::array::from_fn(|_| (TextoFijo::vacio(), Mecanizado::Exterior)), herr: [0; cam_biblioteca::proceso::MAX_OPERACIONES], n: 0, omitidos: 0, parciales: 0, sin_lugar: 0, tramas: [None; cam_biblioteca::proceso::MAX_OPERACIONES] }
    }

    fn poner_pared(&mut self, nombre: TextoFijo<24>, m: Mecanizado, herr: u32, trama: cam_biblioteca::generador::Trama) {
        let antes = self.n;
        self.poner_con(nombre, m, herr);
        if self.n > antes {
            self.tramas[antes] = Some(trama);
        }
    }

    fn poner(&mut self, nombre: TextoFijo<24>, m: Mecanizado) {
        self.poner_con(nombre, m, 0);
    }

    fn poner_con(&mut self, nombre: TextoFijo<24>, m: Mecanizado, herr: u32) {
        if self.grupos[..self.n].iter().any(|g| g.0 == nombre) {
            return;
        }
        if self.n < self.grupos.len() {
            self.grupos[self.n] = (nombre, m);
            self.herr[self.n] = herr;
            self.n += 1;
        } else {
            self.sin_lugar += 1;
        }
    }
}

/// Elemento elegido.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sel {
    Punto(u16),
    Entidad(u16),
    Restriccion(u16),
}

/// Algo elegido de la pieza en 3D: una cara o la arista entre dos caras
/// (las caras como las deja la vista sombreada, ver `masa::id_cara`: (prisma + 1) << 16 | cara;
/// 0 = el fondo, para las aristas del contorno).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sel3 {
    Cara(u32),
    Arista(u32, u32),
}

const SELECCION_3D: usize = 16;

/// Lo que el Redondeo haría con las aristas elegidas en 3D. Cada objetivo
/// lleva el índice de su arista en la selección.
#[derive(Copy, Clone, Debug, PartialEq)]
struct ObjetivosBisel {
    /// Hoja, extrusión, tapa y figura de un bisel de tapa.
    tapas: [(u8, u16, u8, u16, u8); SELECCION_3D],
    n_tapas: usize,
    /// Hoja, extrusión y las dos figuras de una esquina del croquis.
    esquinas: [(u8, u16, u16, u16, u8); SELECCION_3D],
    n_esquinas: usize,
    motivo: Option<&'static str>,
    saltadas: usize,
}

impl ObjetivosBisel {
    const NADA: Self = Self { tapas: [(0, 0, 0, 0, 0); SELECCION_3D], n_tapas: 0, esquinas: [(0, 0, 0, 0, 0); SELECCION_3D], n_esquinas: 0, motivo: None, saltadas: 0 };
}

/// Grupo de los lados del arco de una esquina en vista previa (`+` su número):
/// no es ninguna figura del croquis.
const GRUPO_ESQUINA_PREVIA: u16 = 0x7F00;

/// Punto bajo el cursor, ya enganchado.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Enganche {
    pos: Punto2,
    /// Punto existente (se reutiliza: coincidencia).
    punto: Option<u16>,
    /// Sobre esta entidad (se agrega «sobre»).
    sobre: Option<u16>,
    /// Inferencia respecto del punto anterior: 1 horizontal, 2 vertical.
    alineado: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Arrastre {
    Nada,
    /// Moviendo un punto (con el resolutor).
    Punto(u16),
    /// Moviendo el texto de una cota.
    Cota(u16),
    /// Desplazando la vista desde esta posición de pantalla.
    Vista(Point2D),
    /// Ventana de selección desde esta esquina (pantalla).
    Ventana(Point2D),
}

/// Qué edita el campo numérico.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Entrada {
    Nada,
    /// Medida para la herramienta en curso.
    Herramienta,
    /// Valor de la cota `r`.
    Cota(u16),
    /// Radio para empalmar las esquinas elegidas.
    Empalme,
    /// Distancia del chaflán de las esquinas elegidas.
    Chaflan,
    /// Distancia de la copia equidistante de lo elegido.
    Equidistancia,
    /// Texto nuevo en `pasos[0]` (contenido y altura).
    Texto,
    /// Cambiar el texto de la figura `e`.
    EditarTexto(u16),
    /// La ficha del material.
    Material,
    /// Distancia de la extrusión (saliente o corte) de los contornos elegidos.
    Extrusion(TipoExtrusion),
    /// El relieve de los contornos elegidos: «altura forma mezcla…» (ver `diseno::tallado`).
    Relieve,
    /// «columnas filas dx dy» de la matriz rectangular.
    MatrizRect,
    /// «cantidad [ángulo]» de la matriz circular (centro en `pasos[0]`).
    MatrizCirc,
    /// Densidad del material (propiedades físicas a la vista).
    Densidad,
    /// Combinar los cuerpos elegidos (el tipo se elige en el panel).
    Combinar,
    /// Redondeo (false) o chaflán (true) de las aristas elegidas en 3D.
    Bisel(bool),
    /// Dividir los cuerpos con un plano (distancia en el campo).
    Dividir,
}

/// Los campos de lo que se escribe, declarados (el marcador lo pone el dibujo).
static DECLARADOS: Relaciones<2, 0> = solo_lineas();
/// El campo de la medida o del texto.
const TEXTO: u8 = 0;
/// El campo de la altura del texto.
const ALTURA: u8 = 1;

pub struct Diseno<'a> {
    /// El croquis del plano activo (el que se edita).
    pub croquis: &'a mut Croquis,
    /// Los croquis de cada plano (el del activo se actualiza al cambiar).
    guardados: [&'a mut Croquis; MAX_HOJAS],
    /// Hojas de croquis (las 3 primeras son los planos) y la que se edita.
    apoyos: [Apoyo; MAX_HOJAS],
    n_hojas: usize,
    hoja: usize,
    /// Hoja que se está proyectando al dibujar en 3D.
    plano_proy: core::cell::Cell<Soporte>,
    resolutor: &'a mut Resolutor,
    historia: &'a mut [u8],
    hist_ini: usize,
    hist_n: usize,
    hist_pos: usize,
    /// Cambios sin guardar.
    pub modificado: bool,
    pub herramienta: Herramienta,
    /// Último radio de empalme (se propone el mismo).
    radio_empalme: Q64,
    /// Última altura de texto.
    altura_texto: Q64,
    /// Última distancia de chaflán.
    distancia_chaflan: Q64,
    /// Última distancia de equidistancia.
    distancia_equidistancia: Q64,
    /// El último relieve escrito (lo que no se dice en el próximo queda así).
    relieve_ultimo: Relieve,
    /// Última extrusión (distancia y dirección) y la dirección que se está eligiendo.
    distancia_extrusion: Q64,
    direccion_extrusion: Direccion,
    /// Vista 3D de la pieza (en vez del croquis).
    vista3d: bool,
    pub camara: Camara,
    /// Arrastre en la vista 3D: desde dónde y si desplaza (si no, orbita).
    orbita: Option<(Point2D, bool)>,
    /// Botón del medio en 3D: el punto de la pieza alrededor del que se rota.
    pivote: Option<Punto3>,
    /// Últimos valores de las matrices.
    matriz_rect: TextoFijo<48>,
    matriz_circ: TextoFijo<32>,
    pasos: [Enganche; 3],
    n_pasos: usize,
    /// La figura de referencia de las líneas especiales (paralela, perpendicular, más cercana).
    ref_entidad: u16,
    seleccion: [Sel; SELECCION_MAX],
    n_sel: usize,
    capa: usize,
    capa_previa: usize,
    origen: u16,
    // Vista: centro en mm y escala en píxeles por mm.
    centro: Punto2,
    escala: Q64,
    area: Rect,
    raton: Point2D,
    cursor: Enganche,
    sobre_lienzo: bool,
    arrastre: Arrastre,
    arrastro: bool,
    entrada: Entrada,
    /// Los campos de lo que se escribe: el de la medida o el texto ([`TEXTO`]) y el de la altura del
    /// texto ([`ALTURA`]). Del catálogo: los lleva el director.
    campos: LineasFijas<2>,
    /// El campo de la medida muestra un valor propuesto (la medida de ahora): la primera tecla que
    /// escribe lo reemplaza entero; una flecha o el retroceso lo dejan para corregirlo.
    reemplazar: bool,
    pub teclado: Teclado,
    aviso: TextoFijo<240>,
    aviso_error: bool,
    /// Las piezas del catálogo del panel: el fondo, el borde, las pestañas, el árbol, la capa y
    /// las propiedades del comando.
    panel: panel::PanelDiseno<'a>,
    /// Los carteles del lienzo: lo que espera el comando, la ventana de acercar y la pieza a medias.
    carteles: carteles::Carteles<'a>,
    /// Cómo se ve la pieza en 3D.
    pub estilo: EstiloVista,
    /// Imagen sombreada de la pieza y la cara de cada píxel (del tamaño del
    /// lienzo), y de qué cámara/pieza son (para no volver a trazar).
    capa3d: &'a mut [u32],
    caras3d: &'a mut [u32],
    /// De qué plano y extrusión es cada prisma de la vista sombreada.
    origen3d: [(u8, u16); crate::masa::MAX_PRISMAS],
    /// Caras y aristas elegidas, la que está bajo el puntero, y su descripción.
    sel3d: [Sel3; SELECCION_3D],
    /// Dónde se eligió cada cosa (pantalla): para saber qué figura es una arista de una tapa.
    pos3d: [Point2D; SELECCION_3D],
    n_sel3d: usize,
    hover3d: Option<Sel3>,
    pos_hover3d: Point2D,
    info3d: TextoFijo<120>,
    /// Clic en 3D que todavía no se movió (si se mueve, orbita; si no, elige).
    pulsado3d: Option<Point2D>,
    clave3d: u64,
    area3d: Rect,
    /// Cuerpos: qué salientes no se fusionan (cuerpo aparte), las operaciones
    /// entre cuerpos, los cuerpos elegidos (en el árbol) y la operación elegida.
    separada: Marcas,
    /// El material (`None`: archivo anterior), los sketchs borrados (un bit por
    /// hoja) y los maquinados que atraviesan.
    bloque: Option<Bloque>,
    borradas: u32,
    pasante: Marcas,
    /// La herramienta de cada maquinado, las que hay, y la elegida al cortar
    /// (`herr_tocada`: se cambió en el panel).
    herr_maq: HerrMaquinados,
    lista_herr: ListaHerr,
    herr_elegida: u8,
    herr_tocada: bool,
    ficha: FichaMaterial,
    esperando_cara: EsperaCara,
    sel_maquinado: Option<(usize, usize)>,
    operaciones: [OpCuerpo; MAX_OPERACIONES],
    n_operaciones: usize,
    sel_cuerpos: u16,
    sel_operacion: Option<usize>,
    /// Redondeos y chaflanes de aristas 3D, el elegido en el árbol y el panel.
    biseles: [BiselDiseno; crate::masa::MAX_BISELES],
    n_biseles: usize,
    sel_bisel: Option<usize>,
    medida_bisel: Q64,
    /// Estado de los paneles: fusionar la extrusión, combinar y dividir.
    fusionar: bool,
    tipo_combinar: TipoCombinar,
    combinar: (u8, u16),
    plano_dividir: Plano,
    n_cuerpos3d: usize,
    /// Sólido armado (en la memoria grande), de qué hoja y extrusión es cada
    /// prisma, si sigue valiendo y cuántas veces se rearmó.
    solido_cache: core::cell::RefCell<&'a mut crate::masa::Solido>,
    origen_cache: core::cell::Cell<[(u8, u16); crate::masa::MAX_PRISMAS]>,
    solido_vigente: core::cell::Cell<bool>,
    /// Qué vista previa de maquinado tiene el sólido armado (0: ninguna).
    previa_clave: core::cell::Cell<u64>,
    /// Redondeo abierto: lo que haría con lo elegido (se ve antes del Enter).
    previa_bisel: ObjetivosBisel,
    /// Por cada bisel del sólido armado, la arista elegida que lo pide en
    /// vista previa (`u8::MAX`: es uno de verdad).
    bisel_previo: core::cell::Cell<[u8; crate::masa::MAX_BISELES]>,
    generacion: core::cell::Cell<u64>,
    perdidos: core::cell::Cell<u32>,
    /// Avisos de cambio (qué capa de qué objeto cambió): los publica la edición
    /// y los atiende quien arma el sólido y dibuja.
    cambios: bus::Bus,
    /// Extruir o Cortar sin nada elegido: espera el clic en el contorno.
    esperando_contorno: Option<TipoExtrusion>,
    /// Apariencia de cada cuerpo.
    pub apariencias: [Apariencia; crate::masa::MAX_CUERPOS],
    /// Densidad del material (g/mm³) y las propiedades físicas calculadas.
    pub densidad: Q64,
    fisicas: Option<crate::masa::Propiedades>,
    /// Ancho del panel y si se está arrastrando su borde (o el puntero está encima).
    ancho_panel: u32,
    /// Hay grupo de máquina (la app lo dice): aparece la pestaña Trayectorias.
    pub hay_gestor: bool,
    /// La pestaña Trayectorias está elegida (el cuerpo lo dibuja la app).
    ver_trayectorias: bool,
    arrastrando_panel: bool,
    sobre_borde: bool,
    /// Nombre de la pieza en el árbol (lo pone la app).
    pub nombre: TextoFijo<64>,
    /// Orientación de la vista 3D ("" = girada a mano).
    nombre_vista: &'static str,
    /// La vista de antes del último cambio de vista (Alt+P la trae de vuelta).
    vista_previa: Option<(Camara, &'static str)>,
    /// Marcas de restricción ya dibujadas por entidad (para no encimarlas).
    marcas: [u8; MAX_ENTIDADES],
    /// F1: la ventana de zoom en curso.
    ventana: ZoomVentana,
    /// F9: los ejes del mundo de lado a lado de la vista.
    ejes_largos: bool,
    /// Alt+F9: los gnomones (cero de pieza y plano de construcción) con su nombre.
    gnomones: bool,
    /// La cara del bloque que se mecaniza (la elige la app con el proceso).
    cara_mec: cam_biblioteca::proceso::CaraMecanizado,
}

fn texto_q(v: Q64, decimales: u32) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(decimales, &mut b))
}

/// La dirección de `a` hacia `b`; hacia +X si son el mismo punto.
fn direccion_a(a: Punto2, b: Punto2) -> Punto2 {
    let d = (b - a).normalizar();
    if d == Punto2::ORIGEN { Punto2::new(Q64::UNO, Q64::CERO) } else { d }
}

/// Las medidas escritas para una herramienta: una o dos, separadas por espacio, «x», «;» o «*».
/// `None` si alguna no es un número o si hay más de dos.
fn leer_medidas(t: &str) -> Option<([Q64; 2], usize)> {
    let mut v = [Q64::CERO; 2];
    let mut n = 0;
    for p in t.split(|c: char| c == ' ' || c == 'x' || c == 'X' || c == ';' || c == '*').filter(|p| !p.is_empty()) {
        if n == 2 {
            return None;
        }
        v[n] = Q64::leer(p.replace_coma().como_bytes())?;
        n += 1;
    }
    Some((v, n))
}

/// Con los decimales fijos («100.00»), como se muestran las medidas y las propiedades.
fn texto_fijo(v: Q64, decimales: u32) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir(decimales, &mut b))
}

fn punto_medio(a: Punto2, b: Punto2) -> Punto2 {
    Punto2::new((a.x + b.x).mul(Q64::MEDIO), (a.y + b.y).mul(Q64::MEDIO))
}

/// Recorta el segmento a `r` (Cohen–Sutherland). Coordenadas de pantalla.
fn recortar(mut a: (i64, i64), mut b: (i64, i64), r: Rect) -> Option<((i32, i32), (i32, i32))> {
    let (x0, y0, x1, y1) = (r.x as i64, r.y as i64, r.right() as i64 - 1, r.bottom() as i64 - 1);
    let codigo = |p: (i64, i64)| (if p.0 < x0 { 1 } else if p.0 > x1 { 2 } else { 0 }) | (if p.1 < y0 { 4 } else if p.1 > y1 { 8 } else { 0 });
    let (mut ca, mut cb) = (codigo(a), codigo(b));
    for _ in 0..8 {
        if ca | cb == 0 {
            return Some(((a.0 as i32, a.1 as i32), (b.0 as i32, b.1 as i32)));
        }
        if ca & cb != 0 {
            return None;
        }
        let fuera = if ca != 0 { ca } else { cb };
        let (dx, dy) = ((b.0 - a.0) as i128, (b.1 - a.1) as i128);
        let p = if fuera & 8 != 0 {
            (a.0 + (dx * (y1 - a.1) as i128 / dy) as i64, y1)
        } else if fuera & 4 != 0 {
            (a.0 + (dx * (y0 - a.1) as i128 / dy) as i64, y0)
        } else if fuera & 2 != 0 {
            (x1, a.1 + (dy * (x1 - a.0) as i128 / dx) as i64)
        } else {
            (x0, a.1 + (dy * (x0 - a.0) as i128 / dx) as i64)
        };
        if fuera == ca {
            a = p;
            ca = codigo(a);
        } else {
            b = p;
            cb = codigo(b);
        }
    }
    None
}

impl<'a> Diseno<'a> {
    /// Crea el diseño en `memoria` (al menos [`bytes_memoria`] bytes).
    /// El panel de la izquierda y los carteles del lienzo toman `tensores` (al menos
    /// [`TENSORES_PANEL`]).
    pub fn nuevo(memoria: &'a mut [u8], teclado: Teclado, tensores: &'a mut [rustgraph_logica::TensorWidget]) -> Option<Self> {
        let (del_panel, de_carteles) = tensores.split_at_mut(panel::TENSORES);
        let (croquis, resto) = tomar::<Croquis>(memoria)?;
        let mut resto = resto;
        let mut hojas: [Option<&'a mut Croquis>; MAX_HOJAS] = Default::default();
        for h in hojas.iter_mut() {
            let (g, r) = tomar::<Croquis>(resto)?;
            *h = Some(g);
            resto = r;
        }
        let guardados = hojas.map(|h| h.expect("hoja"));
        let (resolutor, resto) = tomar::<Resolutor>(resto)?;
        let (solido, resto) = tomar::<crate::masa::Solido>(resto)?;
        let desfase = resto.as_ptr().align_offset(16);
        if desfase > resto.len() {
            return None;
        }
        let historia = &mut resto[desfase..];
        if historia.len() < bytes_historia() {
            return None;
        }
        let mut d = Self {
            croquis,
            guardados,
            apoyos: [Apoyo::Plano(Plano::Superior); MAX_HOJAS],
            n_hojas: 3,
            hoja: 0,
            plano_proy: core::cell::Cell::new(Soporte::de(Plano::Superior)),
            resolutor,
            historia,
            hist_ini: 0,
            hist_n: 0,
            hist_pos: 0,
            modificado: false,
            herramienta: Herramienta::Seleccionar,
            radio_empalme: Q64::de_entero(5),
            altura_texto: Q64::de_entero(10),
            distancia_chaflan: Q64::de_entero(5),
            distancia_equidistancia: Q64::de_entero(5),
            relieve_ultimo: Relieve { semilla: 0, forma: TipoForma::Domo, mezcla: MezclaRelieve::Mayor, viva: true, altura: Q64::de_entero(5), base: Q64::CERO, angulo: Q64::de_entero(45), paso: Q64::CERO },
            distancia_extrusion: Q64::de_entero(18),
            direccion_extrusion: Direccion::Positiva,
            vista3d: false,
            camara: Camara::default(),
            orbita: None,
            pivote: None,
            matriz_rect: TextoFijo::de("3 2 20 20"),
            matriz_circ: TextoFijo::de("6"),
            pasos: [Enganche { pos: Punto2::ORIGEN, punto: None, sobre: None, alineado: 0 }; 3],
            n_pasos: 0,
            ref_entidad: 0,
            seleccion: [Sel::Punto(0); SELECCION_MAX],
            n_sel: 0,
            capa: 0,
            capa_previa: 0,
            origen: 0,
            centro: Punto2::de_enteros(60, 40),
            escala: Q64::de_entero(4),
            area: Rect::new(0, 0, 0, 0),
            raton: Point2D::new(0, 0),
            cursor: Enganche { pos: Punto2::ORIGEN, punto: None, sobre: None, alineado: 0 },
            sobre_lienzo: false,
            arrastre: Arrastre::Nada,
            arrastro: false,
            entrada: Entrada::Nada,
            campos: LineasFijas::cargar(&DECLARADOS),
            reemplazar: false,
            teclado,
            aviso: TextoFijo::vacio(),
            aviso_error: false,
            panel: panel::PanelDiseno::nuevo(del_panel),
            carteles: carteles::Carteles::nuevo(de_carteles),
            estilo: EstiloVista::Solido,
            capa3d: &mut [],
            caras3d: &mut [],
            origen3d: [(0, 0); crate::masa::MAX_PRISMAS],
            sel3d: [Sel3::Cara(0); SELECCION_3D],
            pos3d: [Point2D::new(0, 0); SELECCION_3D],
            n_sel3d: 0,
            hover3d: None,
            pos_hover3d: Point2D::new(0, 0),
            info3d: TextoFijo::vacio(),
            pulsado3d: None,
            clave3d: 0,
            area3d: Rect::new(0, 0, 0, 0),
            separada: Marcas::NINGUNA,
            bloque: None,
            borradas: 0,
            pasante: Marcas::NINGUNA,
            herr_maq: HerrMaquinados::NINGUNA,
            lista_herr: ListaHerr::VACIA,
            herr_elegida: 0,
            herr_tocada: false,
            ficha: FichaMaterial::nueva(),
            esperando_cara: EsperaCara::Nada,
            sel_maquinado: None,
            operaciones: [OpCuerpo::Dividir { plano: Plano::Superior, distancia: Q64::CERO }; MAX_OPERACIONES],
            n_operaciones: 0,
            sel_cuerpos: 0,
            sel_operacion: None,
            biseles: [BiselDiseno { hoja: 0, k: 0, tapa: 0, medida: Q64::CERO, chaflan: false, figuras: [0; crate::masa::MAX_LADOS_BISEL], n: 0 }; crate::masa::MAX_BISELES],
            n_biseles: 0,
            sel_bisel: None,
            medida_bisel: Q64::de_entero(2),
            fusionar: true,
            tipo_combinar: TipoCombinar::Sumar,
            combinar: (0, 0),
            plano_dividir: Plano::Frontal,
            n_cuerpos3d: 1,
            solido_cache: core::cell::RefCell::new(solido),
            origen_cache: core::cell::Cell::new([(0, 0); crate::masa::MAX_PRISMAS]),
            solido_vigente: core::cell::Cell::new(false),
            previa_clave: core::cell::Cell::new(0),
            previa_bisel: ObjetivosBisel::NADA,
            bisel_previo: core::cell::Cell::new([u8::MAX; crate::masa::MAX_BISELES]),
            generacion: core::cell::Cell::new(0),
            perdidos: core::cell::Cell::new(0),
            cambios: bus::Bus::nuevo(),
            esperando_contorno: None,
            apariencias: core::array::from_fn(|c| Apariencia { color: COLORES[c % COLORES.len()], oculto: false }),
            densidad: Q64::de_fraccion(27, 10_000),
            fisicas: None,
            ancho_panel: ANCHO_PANEL,
            hay_gestor: false,
            ver_trayectorias: false,
            arrastrando_panel: false,
            sobre_borde: false,
            nombre: TextoFijo::de("Pieza"),
            nombre_vista: "Isométrica",
            vista_previa: None,
            marcas: [0; MAX_ENTIDADES],
            ventana: ZoomVentana::default(),
            ejes_largos: false,
            gnomones: false,
            cara_mec: cam_biblioteca::proceso::CaraMecanizado::Arriba,
        };
        d.limpiar();
        Some(d)
    }

    /// Diseño vacío (con el origen anclado), en el plano superior.
    pub fn limpiar(&mut self) {
        for (k, g) in self.guardados.iter_mut().enumerate() {
            vaciar_croquis(g, k != 0);
        }
        vaciar_croquis(self.croquis, false);
        self.reiniciar_hojas();
        self.reiniciar_cuerpos();
        self.bloque = None;
        self.vista3d = false;
        self.hoja = 0;
        self.origen = 0;
        self.capa = 0;
        self.reiniciar_estado();
        self.centro = Punto2::de_enteros(60, 40);
        self.escala = Q64::de_entero(4);
    }

    fn reiniciar_estado(&mut self) {
        self.avisar_cambio(OBJETO_PIEZA, CAPA_GEOMETRIA);
        self.n_pasos = 0;
        self.n_sel = 0;
        self.arrastre = Arrastre::Nada;
        self.entrada = Entrada::Nada;
        self.esperando_contorno = None;
        self.esperando_cara = EsperaCara::Nada;
        self.sel_maquinado = None;
        self.n_sel3d = 0;
        self.proponer("");
        self.campos.desenfocar(TEXTO);
        self.herramienta = Herramienta::Seleccionar;
        self.aviso = TextoFijo::vacio();
        self.resolver();
        self.hist_ini = 0;
        self.hist_n = 0;
        self.hist_pos = 0;
        self.guardar_estado(Paso::Cambio);
        self.hist_pos = 0;
        self.modificado = false;
    }

    /// Después de cargar un croquis desde afuera (archivo o DXF).
    fn tras_cargar(&mut self) {
        self.buscar_origen();
        self.capa = 0;
        self.reiniciar_estado();
        self.encuadrar();
    }

    /// El origen: el punto 0 si es un anclaje en (0,0); si no, uno nuevo.
    fn buscar_origen(&mut self) {
        let p0 = self.croquis.puntos[0];
        self.origen = if self.croquis.n_puntos > 0 && p0.vivo && p0.fijo && p0.p == Punto2::ORIGEN {
            0
        } else {
            match self.croquis.punto_cercano(Punto2::ORIGEN, Q64::EPSILON).filter(|&i| self.croquis.puntos[i as usize].fijo) {
                Some(i) => i,
                None => {
                    let i = self.croquis.agregar_punto(Punto2::ORIGEN).unwrap_or(0);
                    self.croquis.puntos[i as usize].fijo = true;
                    i
                }
            }
        };
    }

    // ── Planos ───────────────────────────────────────────────────────

    /// Plano base de la hoja que se edita.
    pub fn plano(&self) -> Plano {
        self.soporte(self.hoja).plano_cercano()
    }

    /// Hoja que se edita (0, 1, 2 = planos superior, frontal, lateral).
    pub fn hoja(&self) -> usize {
        self.hoja
    }

    pub fn n_hojas(&self) -> usize {
        self.n_hojas
    }

    fn reiniciar_hojas(&mut self) {
        self.n_hojas = 3;
        self.borradas = 0;
        for (i, p) in PLANOS.iter().enumerate() {
            self.apoyos[i] = Apoyo::Plano(*p);
        }
    }

    /// El croquis de un plano (el activo es el que se está editando).
    pub fn croquis_de(&self, p: Plano) -> &Croquis {
        self.croquis_de_hoja(p.indice())
    }

    pub fn croquis_de_hoja(&self, h: usize) -> &Croquis {
        if h == self.hoja { &*self.croquis } else { &*self.guardados[h] }
    }

    /// Plano de la hoja `h`: el de su apoyo (una cara sigue a su extrusión).
    pub fn soporte(&self, h: usize) -> Soporte {
        self.soporte_n(h, MAX_HOJAS)
    }

    fn soporte_n(&self, h: usize, fondo: usize) -> Soporte {
        if h >= MAX_HOJAS {
            return Soporte::de(Plano::Superior); // el bloque está en el mundo
        }
        match self.apoyos[h] {
            Apoyo::Plano(p) => Soporte::de(p),
            Apoyo::Bloque(cara) => self.soporte_bloque(cara),
            Apoyo::Cara { hoja, k, cara } => {
                let padre = hoja as usize;
                if fondo == 0 || padre >= h {
                    return Soporte::de(Plano::Superior);
                }
                let sp = self.soporte_n(padre, fondo - 1);
                let k = (k as usize).min(extrusion::MAX_EXTRUSIONES - 1);
                if self.bloque.is_some() {
                    // El piso de un maquinado mira hacia afuera, como su sketch.
                    let hondo = if self.pasante.es(padre, k) { Q64::CERO } else { self.croquis_de_hoja(padre).extrusiones[k].distancia.abs() };
                    return sp.en_tapa(-hondo, true);
                }
                let (w0, w1) = self.croquis_de_hoja(padre).rango_extrusion(k);
                if cara == 1 { sp.en_tapa(w0.max(w1), true) } else { sp.en_tapa(w0.min(w1), false) }
            }
            Apoyo::Lado { hoja, k, figura } => {
                let padre = hoja as usize;
                if fondo == 0 || padre >= h {
                    return Soporte::de(Plano::Superior);
                }
                let sp = self.soporte_n(padre, fondo - 1);
                self.soporte_lado(sp, padre, k as usize, figura).unwrap_or(sp)
            }
        }
    }

    /// Marco de la cara lateral de la extrusión `k` (de la hoja `padre`, con
    /// marco `sp`) sobre el lado recto `figura`: u a lo largo del lado, w hacia
    /// afuera del material, origen en el comienzo del lado al pie de la extrusión.
    fn soporte_lado(&self, sp: Soporte, padre: usize, k: usize, figura: u16) -> Option<Soporte> {
        let c = self.croquis_de_hoja(padre);
        if k >= c.n_extrusiones || !c.entidades.get(figura as usize).is_some_and(|e| e.viva()) {
            return None;
        }
        let Forma::Linea { a, b } = c.forma(figura) else { return None };
        let (pa, pb) = (c.p(a), c.p(b));
        let d = Punto2::new(pb.x - pa.x, pb.y - pa.y);
        if d.x == Q64::CERO && d.y == Q64::CERO {
            return None;
        }
        // Normal hacia afuera del material: afuera del contorno en un saliente,
        // adentro del hueco en un corte.
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let np = poligono_de(c, k, &mut pol);
        let n = Punto2::new(d.y, -d.x).normalizar();
        let medio = punto_medio(pa, pb);
        let prueba = Punto2::new(medio.x + n.x.mul(Q64::de_fraccion(1, 20)), medio.y + n.y.mul(Q64::de_fraccion(1, 20)));
        let afuera = !dentro_poligono(&pol[..np], prueba);
        let corte = c.extrusiones[k].tipo == TipoExtrusion::Corte;
        let n = if afuera != corte { n } else { Punto2::new(-n.x, -n.y) };
        let w = (sp.u.escalar(n.x) + sp.v.escalar(n.y)).normalizar();
        if let Some(b) = self.bloque {
            // Derecho como su sketch (v = hacia afuera de él) y con el cero en
            // la esquina de abajo a la izquierda de la pared.
            let v = sp.w;
            let u = v.cruz(&w).normalizar();
            let hondo = if self.pasante.es(padre, k) {
                b.esquinas().iter().fold(Q64::CERO, |m, &e| m.max(-sp.altura(e)))
            } else {
                c.extrusiones[k].distancia.abs()
            };
            let (a, z) = (sp.mundo(pa, -hondo), sp.mundo(pb, -hondo));
            let o = if (z - a).punto(&u) < Q64::CERO { z } else { a };
            return Some(Soporte { o, u, v, w });
        }
        let (w0, w1) = c.rango_extrusion(k);
        let o = sp.mundo(pa, w0.min(w1));
        let u = (sp.u.escalar(d.x) + sp.v.escalar(d.y)).normalizar();
        let v = w.cruz(&u).normalizar();
        Some(Soporte { o, u, v, w })
    }

    /// Nombre de una hoja: «Plano Superior» o «Cara de Extruir1».
    pub fn nombre_hoja(&self, h: usize) -> TextoFijo<40> {
        let mut t: TextoFijo<40> = TextoFijo::vacio();
        match self.apoyos[h] {
            Apoyo::Plano(p) => {
                let _ = write!(t, "Plano {}", p.nombre());
            }
            _ if self.bloque.is_some() => {
                let _ = write!(t, "Sketch {} · {}", self.numero_sketch(h), self.lugar_sketch(h).como_str());
            }
            Apoyo::Bloque(_) => {}
            Apoyo::Cara { hoja, k, .. } => {
                let _ = write!(t, "Cara de {}", self.nombre_extrusion(hoja as usize, k as usize).como_str());
            }
            Apoyo::Lado { hoja, k, .. } => {
                let _ = write!(t, "Lado de {}", self.nombre_extrusion(hoja as usize, k as usize).como_str());
            }
        }
        t
    }

    /// Espesor de la extrusión en la que se apoya la hoja (para proponer un corte pasante).
    fn espesor_apoyo(&self, h: usize) -> Option<Q64> {
        match self.apoyos[h] {
            Apoyo::Cara { hoja, k, .. } => {
                let (w0, w1) = self.rango_de(hoja as usize, k as usize);
                Some((w1 - w0).abs())
            }
            Apoyo::Plano(_) | Apoyo::Bloque(_) | Apoyo::Lado { .. } => None,
        }
    }

    /// Hoja nueva apoyada en una tapa (o la que ya había). `None` si no entran más.
    #[cfg(test)]
    fn hoja_en_cara(&mut self, hoja: usize, k: usize, cara: u32) -> Option<usize> {
        self.hoja_en(Apoyo::Cara { hoja: hoja as u8, k: k as u16, cara: cara.min(1) as u8 })
    }

    /// Hoja con ese apoyo (la que ya había o una nueva). `None` si no entran más.
    fn hoja_en(&mut self, apoyo: Apoyo) -> Option<usize> {
        if let Some(h) = (3..self.n_hojas).find(|&h| self.apoyos[h] == apoyo) {
            return Some(h);
        }
        if self.n_hojas == MAX_HOJAS {
            return None;
        }
        let h = self.n_hojas;
        vaciar_croquis(self.guardados[h], true);
        self.apoyos[h] = apoyo;
        self.n_hojas += 1;
        Some(h)
    }

    /// Croquis en la tapa `cara` de la extrusión `k` de la hoja `hoja` (para las pruebas).
    #[cfg(test)]
    pub fn croquis_en_cara(&mut self, hoja: usize, k: usize, cara: u32) -> Option<usize> {
        let h = self.hoja_en_cara(hoja, k, cara)?;
        self.fijar_hoja(h);
        self.fijar_3d(false);
        Some(h)
    }

    /// Cuerpos elegidos, en orden: los de las caras elegidas en 3D y los del árbol.
    fn cuerpos_elegidos(&self, out: &mut [u8; crate::masa::MAX_CUERPOS]) -> usize {
        let mut n = 0;
        let mut poner = |c: u8, out: &mut [u8; crate::masa::MAX_CUERPOS]| {
            if !out[..n].contains(&c) && n < crate::masa::MAX_CUERPOS {
                out[n] = c;
                n += 1;
            }
        };
        if self.vista3d {
            for s in &self.sel3d[..self.n_sel3d] {
                let f = match *s {
                    Sel3::Cara(f) => f,
                    Sel3::Arista(a, b) => a.max(b),
                };
                if f != 0 {
                    poner(crate::masa::cuerpo_de_cara(f) as u8, out);
                }
            }
        }
        for c in 0..crate::masa::MAX_CUERPOS {
            if self.sel_cuerpos & (1 << c) != 0 {
                poner(c as u8, out);
            }
        }
        n
    }

    /// Elige cuerpos por máscara (como en el árbol).
    pub fn elegir_cuerpos(&mut self, mascara: u16) {
        self.sel_cuerpos = mascara;
    }

    pub fn fijar_tipo_combinar(&mut self, t: TipoCombinar) {
        self.tipo_combinar = t;
    }

    /// Centro de «Fusionar resultado» en el panel, si está a la vista.
    pub fn centro_fusionar_publico(&self) -> Option<Point2D> {
        self.disposicion().fusionar.map(|r| r.centro())
    }

    /// Abre Redondeo o Chaflán para las aristas elegidas en 3D.
    /// Sin aristas elegidas se abre igual: los clics en 3D las suman.
    pub fn abrir_bisel(&mut self, chaflan: bool) -> bool {
        if !self.vista3d {
            if self.bloque.is_none() {
                self.avisar("Elegí una o más aristas de la pieza en 3D (Mayús suma).", true);
                return false;
            }
            self.fijar_3d(true);
        }
        // Solo aristas: las caras elegidas no se redondean.
        let mut n = 0;
        for i in 0..self.n_sel3d {
            if matches!(self.sel3d[i], Sel3::Arista(..)) {
                self.sel3d[n] = self.sel3d[i];
                self.pos3d[n] = self.pos3d[i];
                n += 1;
            }
        }
        self.n_sel3d = n;
        self.herramienta = Herramienta::Seleccionar;
        self.entrada = Entrada::Bisel(chaflan);
        self.previa_bisel = self.clasificar_bisel();
        self.proponer(texto_q(self.medida_bisel, 3).como_str());
        self.campos.enfocar(Some(TEXTO));
        self.aviso = TextoFijo::vacio();
        true
    }

    /// ¿Es una cara lateral (de una figura) y no una tapa ni un bisel?
    fn es_lado(c: u32) -> bool {
        (2..crate::masa::CARA_BISEL).contains(&c)
    }

    /// Redondea o achaflana las aristas elegidas en 3D. Las verticales
    /// (entre dos lados) son esquinas del croquis: empalme o chaflán 2D; las
    /// de una tapa (y el borde de un agujero), un bisel de la extrusión.
    fn aplicar_bisel(&mut self, medida: Q64, chaflan: bool) {
        self.medida_bisel = medida;
        let o = self.clasificar_bisel();
        let mut motivo = o.motivo;
        let mut saltadas = o.saltadas;
        let mut hechas = 0;
        for &(h, k, tapa, figura, _) in &o.tapas[..o.n_tapas] {
            if self.sumar_bisel(h as usize, k as usize, tapa, figura, medida, chaflan) {
                hechas += 1;
            } else {
                saltadas += 1;
                motivo = motivo.or(Some("No entran más redondeos en la pieza"));
            }
        }
        let saltadas = saltadas.min(self.n_sel3d);
        if hechas > 0 {
            // Los biseles son un paso: si un empalme falla, vuelve hasta acá.
            self.confirmar();
        }
        // Esquinas: empalme o chaflán en el croquis (una por vez: cambian las figuras).
        for &(h, _, e1, e2, _) in &o.esquinas[..o.n_esquinas] {
            self.fijar_hoja(h as usize);
            let c = &*self.croquis;
            if !c.entidades.get(e1 as usize).is_some_and(|x| x.viva()) || !c.entidades.get(e2 as usize).is_some_and(|x| x.viva()) {
                continue;
            }
            self.n_sel = 0;
            self.elegir(Sel::Entidad(e1), true);
            self.elegir(Sel::Entidad(e2), true);
            let ok = if chaflan { self.chaflan(medida) } else { self.empalmar(medida) };
            hechas += ok as usize;
        }
        self.n_sel = 0;
        self.n_sel3d = 0;
        let motivo = motivo.unwrap_or("Esa arista todavía no se redondea");
        if hechas == 0 {
            let mut t: TextoFijo<200> = TextoFijo::vacio();
            let _ = write!(t, "{}.", motivo);
            self.avisar(t.como_str(), true);
        } else {
            self.tocar();
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "{} arista(s) {}.", hechas, if chaflan { "con chaflán" } else { "redondeadas" });
            if saltadas > 0 {
                let _ = write!(t, " {} no: {}.", saltadas, motivo);
            }
            self.avisar(t.como_str(), saltadas > 0);
        }
    }

    /// Si lo tocado es parte de la vista previa del Redondeo (la superficie
    /// de un bisel o el arco de una esquina, o una arista suya), el índice de
    /// la arista elegida que la pide.
    fn arista_de_la_previa(&self, s: Sel3) -> Option<usize> {
        let caras = match s {
            Sel3::Cara(f) => [f, 0],
            Sel3::Arista(a, b) => [a, b],
        };
        let previo = self.bisel_previo.get();
        let o = &self.previa_bisel;
        let j = caras.iter().find_map(|&f| {
            let c = f & 0xFFFF;
            if c & crate::masa::CARA_BISEL != 0 {
                let bi = (c & !crate::masa::CARA_BISEL) as usize;
                previo.get(bi).copied().filter(|&j| j != u8::MAX)
            } else if Self::es_lado(c) && (c - 2) as u16 >= GRUPO_ESQUINA_PREVIA {
                o.esquinas[..o.n_esquinas].get(((c - 2) as u16 - GRUPO_ESQUINA_PREVIA) as usize).map(|e| e.4)
            } else {
                None
            }
        })? as usize;
        (j < self.n_sel3d).then_some(j)
    }

    /// Qué haría el Redondeo con las aristas elegidas: biseles de tapa,
    /// esquinas del croquis y, si alguna no se puede, por qué.
    fn clasificar_bisel(&self) -> ObjetivosBisel {
        let mut o = ObjetivosBisel::NADA;
        for (j, s) in self.sel3d[..self.n_sel3d].iter().enumerate() {
            let Sel3::Arista(a, b) = *s else { continue };
            let (oa, ob) = (self.origen_cara(a), self.origen_cara(b));
            let antes = o.n_tapas + o.n_esquinas;
            let tapa_de = |o: &mut ObjetivosBisel, h: usize, k: usize, tapa: u32, figura: u16| {
                if o.n_tapas < SELECCION_3D {
                    o.tapas[o.n_tapas] = (h as u8, k as u16, tapa as u8, figura, j as u8);
                    o.n_tapas += 1;
                }
            };
            match (oa, ob) {
                // Vertical: esquina del croquis.
                (Some((h, k, ca)), Some((h2, k2, cb))) if (h, k) == (h2, k2) && Self::es_lado(ca) && Self::es_lado(cb) => {
                    if h == HOJA_BLOQUE {
                        // Las verticales del material: con un sketch en su tapa.
                        o.motivo = Some("Las esquinas del material no se redondean así: dibujá el contorno con Empalme y Cortar alrededor");
                        o.saltadas += 1;
                        continue;
                    }
                    if o.n_esquinas < SELECCION_3D {
                        o.esquinas[o.n_esquinas] = (h as u8, k as u16, (ca - 2) as u16, (cb - 2) as u16, j as u8);
                        o.n_esquinas += 1;
                    }
                }
                // Tapa y lado de la misma extrusión.
                (Some((h, k, c1)), Some((h2, k2, c2))) if (h, k) == (h2, k2) && (c1 < 2) != (c2 < 2) && (Self::es_lado(c1) || Self::es_lado(c2)) => {
                    let (tapa, lado) = if c1 < 2 { (c1, c2) } else { (c2, c1) };
                    tapa_de(&mut o, h, k, tapa, (lado - 2) as u16);
                }
                // Tapa de un saliente y lado de un corte: el borde del hueco.
                (Some(p), Some(q)) if (p.2 < 2 && Self::es_lado(q.2)) || (q.2 < 2 && Self::es_lado(p.2)) => {
                    let ((hp, kp, tp), (hq, kq, lq)) = if p.2 < 2 { (p, q) } else { (q, p) };
                    if hq == HOJA_BLOQUE || self.croquis_de_hoja(hq).extrusiones[kq].tipo != TipoExtrusion::Corte {
                        o.motivo = Some("Ese borde todavía no se redondea (solo los de una tapa, las verticales y los bordes de los huecos)");
                        o.saltadas += 1;
                        continue;
                    }
                    // La tapa del corte más cercana a la cara del saliente.
                    let (p0, p1) = self.rango_de(hp, kp);
                    let punto_cara = self.soporte(hp).mundo(Punto2::ORIGEN, if tp == 1 { p0.max(p1) } else { p0.min(p1) });
                    let cara_w = self.soporte(hq).altura(punto_cara);
                    let (q0, q1) = self.rango_de(hq, kq);
                    let (q0, q1) = (q0.min(q1), q0.max(q1));
                    let tapa = if (q1 - cara_w).abs() <= (q0 - cara_w).abs() { 1 } else { 0 };
                    tapa_de(&mut o, hq, kq, tapa, (lq - 2) as u16);
                }
                // Tapa y fondo (contorno visto de frente): la figura más cercana al clic.
                (Some((h, k, tapa)), None) | (None, Some((h, k, tapa))) if tapa < 2 => {
                    let f = a.max(b);
                    let i = crate::masa::prisma_de_cara(f).saturating_sub(1);
                    let p = self.pos3d[j];
                    let g = {
                        let sol = self.solido();
                        render3d::grupo_en_tapa(&sol, &self.camara, self.area3d, render3d::centro_px(p.x as i64), render3d::centro_px(p.y as i64), i, tapa)
                    };
                    if let Some(g) = g {
                        tapa_de(&mut o, h, k, tapa, g);
                    }
                }
                // Dos tapas de volúmenes distintos: no es una arista, es donde se
                // ve terminar el piso de un hueco desde esta vista.
                (Some(p), Some(q)) if p.2 < 2 && q.2 < 2 => {
                    o.motivo = Some("Eso no es una arista: es el borde de un hueco visto de costado. Girá la vista y elegí el borde de arriba");
                }
                _ => {}
            }
            if o.n_tapas + o.n_esquinas == antes {
                o.motivo = o.motivo.or(Some("Esa arista todavía no se redondea (solo las de una tapa, las verticales y los bordes de los huecos)"));
                o.saltadas += 1;
            }
        }
        o
    }

    /// Redondea (o achaflana) los lados `figuras` de la tapa `tapa` del maquinado `k` del sketch
    /// `h` (255: el bloque), sin elegir aristas en 3D (para las pruebas).
    #[cfg(test)]
    pub fn redondear_lados(&mut self, h: usize, k: usize, tapa: u8, figuras: &[u16], medida: Q64, chaflan: bool) -> bool {
        let ok = figuras.iter().all(|&f| self.sumar_bisel(h, k, tapa, f, medida, chaflan));
        self.confirmar();
        self.tocar();
        ok
    }

    /// Suma una figura a un bisel de la misma tapa y medida (o abre uno nuevo).
    fn sumar_bisel(&mut self, h: usize, k: usize, tapa: u8, figura: u16, medida: Q64, chaflan: bool) -> bool {
        let igual = |b: &BiselDiseno| b.hoja as usize == h && b.k as usize == k && b.tapa == tapa && b.medida == medida && b.chaflan == chaflan;
        if let Some(b) = self.biseles[..self.n_biseles].iter_mut().find(|b| igual(b)) {
            if b.figuras[..b.n as usize].contains(&figura) {
                return true;
            }
            if (b.n as usize) < crate::masa::MAX_LADOS_BISEL {
                b.figuras[b.n as usize] = figura;
                b.n += 1;
                return true;
            }
        }
        if self.n_biseles == crate::masa::MAX_BISELES {
            return false;
        }
        let mut figuras = [0u16; crate::masa::MAX_LADOS_BISEL];
        figuras[0] = figura;
        self.biseles[self.n_biseles] = BiselDiseno { hoja: h as u8, k: k as u16, tapa, medida, chaflan, figuras, n: 1 };
        self.n_biseles += 1;
        true
    }

    /// Nombre de un bisel en el árbol (Redondeo1, Chaflán2…) y su medida.
    fn nombre_bisel(&self, i: usize) -> (TextoFijo<24>, TextoFijo<32>) {
        let b = self.biseles[i];
        let n = self.biseles[..=i].iter().filter(|x| x.chaflan == b.chaflan).count();
        let (mut a, mut e): (TextoFijo<24>, TextoFijo<32>) = (TextoFijo::vacio(), TextoFijo::vacio());
        let _ = if b.chaflan { write!(a, "Chaflán{}", n) } else { write!(a, "Redondeo{}", n) };
        let _ = write!(e, "{}{} mm · {}", if b.chaflan { "" } else { "R" }, texto_q(b.medida, 2).como_str(), b.n);
        (a, e)
    }

    /// Cuerpos de lo elegido (en 3D o en el árbol) como máscara.
    fn mascara_elegidos(&self) -> u16 {
        let mut cs = [0u8; crate::masa::MAX_CUERPOS];
        let n = self.cuerpos_elegidos(&mut cs);
        cs[..n].iter().fold(0u16, |m, &c| m | (1 << c))
    }

    /// Pasa los cuerpos elegidos al color siguiente (solo cambia la apariencia:
    /// no se rearma ni se retraza nada).
    pub fn cambiar_color_elegidos(&mut self) -> bool {
        let m = self.mascara_elegidos();
        if m == 0 {
            self.avisar("Elegí una cara del cuerpo (en 3D) o el cuerpo en el árbol.", true);
            return false;
        }
        for c in 0..crate::masa::MAX_CUERPOS {
            if m & (1 << c) != 0 {
                let a = &mut self.apariencias[c];
                let i = COLORES.iter().position(|x| *x == a.color).map_or(0, |i| (i + 1) % COLORES.len());
                a.color = COLORES[i];
                self.avisar_cambio(OBJETO_CUERPO + c as u8, CAPA_APARIENCIA);
            }
        }
        self.modificado = true;
        true
    }

    /// Oculta los cuerpos elegidos (o, con `false`, muestra todos).
    pub fn ocultar_elegidos(&mut self, ocultar: bool) -> bool {
        let m = if ocultar { self.mascara_elegidos() } else { u16::MAX };
        if m == 0 {
            self.avisar("Elegí una cara del cuerpo (en 3D) o el cuerpo en el árbol.", true);
            return false;
        }
        for c in 0..crate::masa::MAX_CUERPOS {
            if m & (1 << c) != 0 && self.apariencias[c].oculto != ocultar {
                self.apariencias[c].oculto = ocultar;
                self.avisar_cambio(OBJETO_CUERPO + c as u8, CAPA_APARIENCIA);
            }
        }
        self.n_sel3d = 0;
        self.sel_cuerpos = 0;
        self.modificado = true;
        true
    }

    /// Cuántas veces se rearmó el sólido (para ver que un cambio de color no lo rearma).
    pub fn generacion_solido(&self) -> u64 {
        self.atender_cambios();
        self.generacion.get()
    }

    /// Por qué la pieza no está entera (`None` = está entera).
    pub fn pieza_incompleta(&self) -> Option<&'static str> {
        self.solido().tope().motivo()
    }

    /// ¿El sólido guardado coincide con uno armado de cero? (para las pruebas)
    #[cfg(test)]
    pub fn verificar_cache(&self) -> bool {
        let mut fresco = crate::masa::Solido::nuevo();
        let origen = self.armar_solido(&mut fresco);
        let (sol, o2) = self.solido_y_origen();
        let (a, b) = (sol.propiedades().map(|p| p.volumen), fresco.propiedades().map(|p| p.volumen));
        origen == o2 && sol.n_prismas == fresco.n_prismas && sol.n_cuerpos == fresco.n_cuerpos && match (a, b) {
            (Some(x), Some(y)) => (x - y).abs() < Q64::de_fraccion(1, 1_000_000),
            (None, None) => true,
            _ => false,
        }
    }

    /// Abre Combinar: el primer cuerpo elegido recibe a los demás.
    pub fn abrir_combinar(&mut self) -> bool {
        if self.bloque.is_some() {
            self.avisar("En un trabajo hay un solo material: no hay cuerpos que combinar.", true);
            return false;
        }
        let mut cs = [0u8; crate::masa::MAX_CUERPOS];
        let n = self.cuerpos_elegidos(&mut cs);
        if n < 2 {
            self.avisar("Elegí dos o más cuerpos (caras en 3D con Mayús, o en el árbol): el primero recibe a los demás.", true);
            return false;
        }
        let otros = cs[1..n].iter().fold(0u16, |m, &c| m | (1 << c));
        self.combinar = (cs[0], otros);
        self.herramienta = Herramienta::Seleccionar;
        self.entrada = Entrada::Combinar;
        self.aviso = TextoFijo::vacio();
        true
    }

    /// Abre Dividir: con una cara plana elegida, su plano; si no, el último plano por el medio de la pieza.
    pub fn abrir_dividir(&mut self) -> bool {
        if self.bloque.is_some() {
            self.avisar("En un trabajo el material solo se quita: no se divide.", true);
            return false;
        }
        if self.cantidad_cuerpos() == 0 {
            self.avisar("No hay sólido para dividir.", true);
            return false;
        }
        let cara = self.sel3d[..self.n_sel3d].iter().find_map(|s| match *s {
            Sel3::Cara(f) => self.origen_cara(f).filter(|o| o.2 < 2),
            Sel3::Arista(..) => None,
        });
        let distancia = match cara {
            Some((h, k, cara)) => {
                let sp = self.soporte(h);
                let (w0, w1) = self.croquis_de_hoja(h).rango_extrusion(k);
                let tapa = if cara == 1 { sp.en_tapa(w0.max(w1), true) } else { sp.en_tapa(w0.min(w1), false) };
                // Dividir va con un plano de trabajo: el más parecido, pasando por la cara.
                self.plano_dividir = tapa.plano_cercano();
                Soporte::de(self.plano_dividir).altura(tapa.o)
            }
            None => self.medio_de_la_pieza(self.plano_dividir),
        };
        self.herramienta = Herramienta::Seleccionar;
        self.entrada = Entrada::Dividir;
        self.proponer(texto_q(Self::w_a_mundo(self.plano_dividir, distancia), 3).como_str());
        self.campos.enfocar(Some(TEXTO));
        self.aviso = TextoFijo::vacio();
        true
    }

    /// w del plano base ↔ coordenada del mundo (X, Y o Z): el frontal mide hacia −Y.
    fn w_a_mundo(pl: Plano, w: Q64) -> Q64 {
        if pl == Plano::Frontal { -w } else { w }
    }

    fn eje_de(pl: Plano) -> &'static str {
        match pl {
            Plano::Superior => "Z",
            Plano::Frontal => "Y",
            Plano::Lateral => "X",
        }
    }

    /// Distancia del plano (w de su plano base) que pasa por el medio de la pieza.
    fn medio_de_la_pieza(&self, pl: Plano) -> Q64 {
        let c = self.caja3d();
        let (lo, hi) = (c.min, c.max);
        match pl {
            Plano::Superior => (lo.z + hi.z) * Q64::MEDIO,
            Plano::Frontal => -((lo.y + hi.y) * Q64::MEDIO),
            Plano::Lateral => (lo.x + hi.x) * Q64::MEDIO,
        }
    }

    fn agregar_operacion(&mut self, op: OpCuerpo) -> bool {
        if self.n_operaciones == MAX_OPERACIONES {
            self.avisar("No entran más operaciones entre cuerpos.", true);
            return false;
        }
        self.operaciones[self.n_operaciones] = op;
        self.n_operaciones += 1;
        self.n_sel3d = 0;
        self.sel_cuerpos = 0;
        self.confirmar();
        true
    }

    /// Nombre de una operación en el árbol (Combinar1, Dividir2…).
    fn nombre_operacion(&self, i: usize) -> (TextoFijo<24>, TextoFijo<32>) {
        let (mut nc, mut nd) = (0, 0);
        let (mut a, mut b): (TextoFijo<24>, TextoFijo<32>) = (TextoFijo::vacio(), TextoFijo::vacio());
        for (j, op) in self.operaciones[..=i.min(self.n_operaciones.saturating_sub(1))].iter().enumerate() {
            match *op {
                OpCuerpo::Combinar { tipo, .. } => {
                    nc += 1;
                    if j == i {
                        let _ = write!(a, "Combinar{}", nc);
                        b.agregar(tipo.nombre());
                    }
                }
                OpCuerpo::Dividir { plano, distancia } => {
                    nd += 1;
                    if j == i {
                        let _ = write!(a, "Dividir{}", nd);
                        let _ = write!(b, "{} {} mm", Self::eje_de(plano), texto_q(Self::w_a_mundo(plano, distancia), 2).como_str());
                    }
                }
            }
        }
        (a, b)
    }

    /// Croquis en la cara elegida en 3D (una tapa de una extrusión).
    pub fn croquis_en_cara_elegida(&mut self) -> bool {
        let cara = self.sel3d[..self.n_sel3d].iter().find_map(|s| match *s {
            Sel3::Cara(f) => self.origen_cara(f),
            Sel3::Arista(..) => None,
        });
        let Some((hoja, k, cara)) = cara else {
            self.avisar("Elegí una cara plana de la pieza (clic en 3D).", true);
            return false;
        };
        if hoja == HOJA_BLOQUE {
            let Some(cara) = trabajo::cara_del_bloque(cara) else {
                self.avisar("Esa cara es curva: el sketch va en caras planas.", true);
                return false;
            };
            return self.sketch_en_bloque(cara);
        }
        let apoyo = if cara < 2 {
            Apoyo::Cara { hoja: hoja as u8, k: k as u16, cara: cara as u8 }
        } else {
            // Cara lateral: solo si es plana (el lado de una línea).
            let figura = (cara - 2) as u16;
            if !Self::es_lado(cara) || !matches!(self.croquis_de_hoja(hoja).forma(figura), Forma::Linea { .. }) {
                self.avisar("Esa cara es curva: el croquis va en caras planas (tapas o lados rectos).", true);
                return false;
            }
            Apoyo::Lado { hoja: hoja as u8, k: k as u16, figura }
        };
        if self.bloque.is_some() {
            return self.sketch_en(apoyo);
        }
        let Some(h) = self.hoja_en(apoyo) else {
            self.avisar("No entran más croquis en caras.", true);
            return false;
        };
        let modificado = self.modificado;
        self.fijar_hoja(h);
        self.fijar_3d(false);
        self.modificado = modificado || h + 1 == self.n_hojas;
        self.encuadrar();
        true
    }

    /// Cambia el plano de trabajo (guarda el croquis actual y trae el otro).
    /// La historia de deshacer empieza de nuevo en el plano elegido.
    pub fn fijar_plano(&mut self, p: Plano) {
        self.fijar_hoja(p.indice());
    }

    /// Cambia la hoja que se edita (guarda la actual y trae la otra). La
    /// historia es una sola para todo el trabajo.
    pub fn fijar_hoja(&mut self, h: usize) {
        self.entrar_en_hoja(h, Paso::Entrada);
    }

    fn entrar_en_hoja(&mut self, h: usize, paso: Paso) {
        if h >= self.n_hojas || (h == self.hoja && paso == Paso::Entrada) {
            return;
        }
        self.traer_hoja(h);
        self.buscar_origen();
        self.fijar_aristas();
        self.n_pasos = 0;
        self.n_sel = 0;
        self.arrastre = Arrastre::Nada;
        self.entrada = Entrada::Nada;
        self.esperando_contorno = None;
        self.proponer("");
        self.campos.desenfocar(TEXTO);
        self.herramienta = Herramienta::Seleccionar;
        self.aviso = TextoFijo::vacio();
        self.resolver();
        self.guardar_estado(paso);
        self.avisar_cambio(OBJETO_PIEZA, CAPA_GEOMETRIA);
        self.encuadrar();
    }

    /// Guarda el croquis activo en su hoja y pone activo el de `h`.
    fn traer_hoja(&mut self, h: usize) {
        if h == self.hoja {
            return;
        }
        let actual: *const Croquis = &*self.croquis;
        // SAFETY: el croquis activo y los guardados son memorias distintas.
        self.guardados[self.hoja].copiar_desde(unsafe { &*actual });
        let nuevo: *const Croquis = &*self.guardados[h];
        self.croquis.copiar_desde(unsafe { &*nuevo });
        self.hoja = h;
    }

    /// ¿Algún plano que no es el superior tiene extrusiones?
    pub fn hay_extrusiones_laterales(&self) -> bool {
        (1..self.n_hojas).any(|h| {
            let c = self.croquis_de_hoja(h);
            (0..c.n_extrusiones).any(|i| c.extrusion_valida(i))
        })
    }

    // ── Archivos ─────────────────────────────────────────────────────

    /// Carga un `.croquis` (con sus secciones `plano frontal` y `plano lateral`).
    pub fn leer(&mut self, texto: &[u8]) -> Result<(), croquis::archivo::ErrorArchivo> {
        let t = core::str::from_utf8(texto).map_err(|_| croquis::archivo::ErrorArchivo { linea: 0, motivo: "no es texto UTF-8" })?;
        // Partir en secciones: la primera es el plano superior.
        // Secciones: (hoja, desde, hasta, línea donde empieza).
        let mut cortes = [(0usize, 0usize, t.len(), 0u32); MAX_HOJAS];
        let mut n = 1;
        let mut pos = 0;
        self.reiniciar_hojas();
        self.bloque = None;
        self.vista3d = false;
        let error = |linea: usize, motivo: &'static str| croquis::archivo::ErrorArchivo { linea: linea as u32 + 1, motivo };
        let mut desde_cuerpos: Option<(usize, usize)> = None;
        self.reiniciar_cuerpos();
        for (i, linea) in t.split_inclusive('\n').enumerate() {
            let l = linea.trim();
            let hoja = if let Some(cara) = l.strip_prefix("hoja bloque ") {
                let cara = cam_biblioteca::proceso::CARAS_MECANIZADO.iter().copied().find(|&c| trabajo::clave_cara(c) == cara.trim()).ok_or_else(|| error(i, "cara desconocida"))?;
                if self.n_hojas == MAX_HOJAS {
                    return Err(error(i, "demasiadas hojas"));
                }
                self.apoyos[self.n_hojas] = Apoyo::Bloque(cara);
                self.n_hojas += 1;
                Some(self.n_hojas - 1)
            } else if let Some(nombre) = l.strip_prefix("plano ") {
                Some(PLANOS.iter().position(|p| p.clave() == nombre.trim()).ok_or_else(|| error(i, "plano desconocido"))?)
            } else if let Some(resto) = l.strip_prefix("hoja lado ") {
                // «hoja lado <hoja> <extrusión> <figura>»
                let mut v = [0usize; 3];
                let mut k = 0;
                for p in resto.split_whitespace() {
                    if k < 3 {
                        v[k] = p.parse().map_err(|_| error(i, "hoja mal escrita"))?;
                    }
                    k += 1;
                }
                if k != 3 || v[0] >= self.n_hojas || v[1] >= extrusion::MAX_EXTRUSIONES || v[2] >= MAX_ENTIDADES {
                    return Err(error(i, "hoja mal escrita"));
                }
                if self.n_hojas == MAX_HOJAS {
                    return Err(error(i, "demasiadas hojas"));
                }
                self.apoyos[self.n_hojas] = Apoyo::Lado { hoja: v[0] as u8, k: v[1] as u16, figura: v[2] as u16 };
                self.n_hojas += 1;
                Some(self.n_hojas - 1)
            } else if let Some(resto) = l.strip_prefix("hoja cara ") {
                // «hoja cara <hoja> <extrusión> <tapa>»
                let mut v = [0usize; 3];
                let mut k = 0;
                for p in resto.split_whitespace() {
                    if k < 3 {
                        v[k] = p.parse().map_err(|_| error(i, "hoja mal escrita"))?;
                    }
                    k += 1;
                }
                if k != 3 || v[0] >= self.n_hojas || v[1] >= extrusion::MAX_EXTRUSIONES || v[2] > 1 {
                    return Err(error(i, "hoja mal escrita"));
                }
                if self.n_hojas == MAX_HOJAS {
                    return Err(error(i, "demasiadas hojas"));
                }
                self.apoyos[self.n_hojas] = Apoyo::Cara { hoja: v[0] as u8, k: v[1] as u16, cara: v[2] as u8 };
                self.n_hojas += 1;
                Some(self.n_hojas - 1)
            } else {
                None
            };
            if l == "cuerpos" {
                // Lo último: los cuerpos (se leen después de los croquis).
                cortes[n - 1].2 = pos;
                desde_cuerpos = Some((pos + linea.len(), i + 1));
                break;
            }
            if let Some(h) = hoja {
                cortes[n - 1].2 = pos;
                if n < MAX_HOJAS {
                    cortes[n] = (h, pos + linea.len(), t.len(), i as u32 + 1);
                    n += 1;
                }
            }
            pos += linea.len();
        }
        for (k, g) in self.guardados.iter_mut().enumerate() {
            vaciar_croquis(g, k != 0);
        }
        for &(h, a, b, desde) in &cortes[..n] {
            let g = &mut *self.guardados[h];
            if let Err(mut e) = croquis::archivo::leer(&texto[a..b], g) {
                if e.linea > 0 {
                    e.linea += desde;
                }
                self.limpiar();
                return Err(e);
            }
            g.cortes_por_direccion = h != 0;
        }
        if let Some((desde, linea0)) = desde_cuerpos {
            if let Err(e) = self.leer_cuerpos(&t[desde..], linea0) {
                self.limpiar();
                return Err(e);
            }
        }
        let g0: *const Croquis = &*self.guardados[0];
        // SAFETY: memorias distintas.
        self.croquis.copiar_desde(unsafe { &*g0 });
        self.hoja = 0;
        if self.bloque.is_none() && (0..self.n_hojas).any(|h| matches!(self.apoyos[h], Apoyo::Bloque(_))) {
            self.limpiar();
            return Err(error(0, "tiene sketchs en el material pero no dice qué material es"));
        }
        self.tras_cargar();
        if self.bloque.is_some() {
            self.encuadrar_3d();
        }
        Ok(())
    }

    /// Escribe el `.croquis`: el plano superior y, si tienen algo, las
    /// secciones de los otros planos.
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        croquis::archivo::escribir(self.croquis_de(Plano::Superior), &mut salida);
        for h in 1..self.n_hojas {
            let c = self.croquis_de_hoja(h);
            // Las hojas en caras van siempre (las numera el orden); los planos, si tienen algo.
            let es_cara = matches!(self.apoyos[h], Apoyo::Cara { .. } | Apoyo::Lado { .. } | Apoyo::Bloque(_));
            if !es_cara && c.vivos_entidades().next().is_none() {
                continue;
            }
            let mut t: TextoFijo<48> = TextoFijo::vacio();
            match self.apoyos[h] {
                Apoyo::Plano(p) => {
                    let _ = write!(t, "plano {}\n", p.clave());
                }
                Apoyo::Bloque(cara) => {
                    let _ = write!(t, "hoja bloque {}\n", trabajo::clave_cara(cara));
                }
                Apoyo::Cara { hoja, k, cara } => {
                    let _ = write!(t, "hoja cara {} {} {}\n", hoja, k, cara);
                }
                Apoyo::Lado { hoja, k, figura } => {
                    let _ = write!(t, "hoja lado {} {} {}\n", hoja, k, figura);
                }
            }
            salida(t.como_bytes());
            croquis::archivo::escribir(c, &mut salida);
        }
        // Cuerpos: al final (lo leen después de los croquis).
        let hay_separadas = self.separada.alguna();
        let de_fabrica = |c: usize, a: &Apariencia| a.color == COLORES[c % COLORES.len()] && !a.oculto;
        let hay_apariencias = self.apariencias.iter().enumerate().any(|(c, a)| !de_fabrica(c, a));
        if self.bloque.is_some() || hay_separadas || self.n_operaciones > 0 || self.n_biseles > 0 || hay_apariencias {
            salida(b"cuerpos\n");
            if let Some(b) = self.bloque {
                let mut t: TextoFijo<128> = TextoFijo::vacio();
                let _ = write!(t, "material {} {} {}", texto_q(b.largo, 6).como_str(), texto_q(b.ancho, 6).como_str(), texto_q(b.espesor, 6).como_str());
                let _ = write!(t, " {}\n", b.material());
                salida(t.como_bytes());
            }
            for h in 0..self.n_hojas {
                if self.borradas & (1 << h) != 0 {
                    let mut t: TextoFijo<32> = TextoFijo::vacio();
                    let _ = write!(t, "borrada {}\n", h);
                    salida(t.como_bytes());
                }
                let c = self.croquis_de_hoja(h);
                for k in 0..c.n_extrusiones {
                    if c.extrusiones[k].viva && self.pasante.es(h, k) {
                        let mut t: TextoFijo<32> = TextoFijo::vacio();
                        let _ = write!(t, "pasante {} {}\n", h, k);
                        salida(t.como_bytes());
                    }
                    if c.extrusiones[k].viva && self.herr_maq.de(h, k) != 0 {
                        let mut t: TextoFijo<40> = TextoFijo::vacio();
                        let _ = write!(t, "herramienta {} {} {}\n", h, k, self.herr_maq.de(h, k));
                        salida(t.como_bytes());
                    }
                }
            }
            for h in 0..self.n_hojas {
                for k in 0..extrusion::MAX_EXTRUSIONES {
                    if self.separada.es(h, k) {
                        let mut t: TextoFijo<32> = TextoFijo::vacio();
                        let _ = write!(t, "separada {} {}\n", h, k);
                        salida(t.como_bytes());
                    }
                }
            }
            for (c, a) in self.apariencias.iter().enumerate() {
                if !de_fabrica(c, a) {
                    let mut t: TextoFijo<64> = TextoFijo::vacio();
                    let _ = write!(t, "apariencia {} {} {} {} {}\n", c, a.color[0], a.color[1], a.color[2], if a.oculto { "oculto" } else { "visible" });
                    salida(t.como_bytes());
                }
            }
            for b in &self.biseles[..self.n_biseles] {
                let mut t: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(t, "{} {} {} {} {}", if b.chaflan { "chaflan" } else { "redondeo" }, b.hoja, b.k, b.tapa, texto_q(b.medida, 4).como_str());
                for f in &b.figuras[..b.n as usize] {
                    let _ = write!(t, " {}", f);
                }
                t.agregar("\n");
                salida(t.como_bytes());
            }
            for op in &self.operaciones[..self.n_operaciones] {
                let mut t: TextoFijo<64> = TextoFijo::vacio();
                match *op {
                    OpCuerpo::Combinar { tipo, principal, otros } => {
                        let _ = write!(t, "combinar {} {} {}\n", tipo.clave(), principal, otros);
                    }
                    OpCuerpo::Dividir { plano, distancia } => {
                        let _ = write!(t, "dividir {} {}\n", plano.clave(), texto_q(distancia, 4).como_str());
                    }
                }
                salida(t.como_bytes());
            }
        }
    }

    /// Lee la sección `cuerpos`: «separada h k», «combinar tipo principal máscara», «dividir plano distancia».
    fn leer_cuerpos(&mut self, t: &str, linea0: usize) -> Result<(), croquis::archivo::ErrorArchivo> {
        for (i, l) in t.lines().enumerate() {
            let error = |motivo: &'static str| croquis::archivo::ErrorArchivo { linea: (linea0 + i) as u32 + 1, motivo };
            let mut p = l.split_whitespace();
            match p.next() {
                None => {}
                Some("herramienta") => {
                    let mut num = || p.next().and_then(|x| x.parse::<usize>().ok());
                    match (num(), num(), num()) {
                        (Some(h), Some(k), Some(t)) if h < MAX_HOJAS && k < extrusion::MAX_EXTRUSIONES && (1..=255).contains(&t) => self.herr_maq.poner(h, k, t as u8),
                        _ => return Err(error("herramienta mal escrita")),
                    }
                }
                Some("separada") => {
                    let h: usize = p.next().and_then(|x| x.parse().ok()).ok_or(error("separada mal escrita"))?;
                    let k: usize = p.next().and_then(|x| x.parse().ok()).ok_or(error("separada mal escrita"))?;
                    if h >= MAX_HOJAS || k >= extrusion::MAX_EXTRUSIONES {
                        return Err(error("separada mal escrita"));
                    }
                    self.separada.poner(h, k, true);
                }
                Some("material") => {
                    let mut medida = || p.next().and_then(|x| Q64::leer(x.as_bytes())).filter(|v| *v > Q64::CERO).ok_or(error("material mal escrito"));
                    let (largo, ancho, espesor) = (medida()?, medida()?, medida()?);
                    // El nombre puede tener espacios: el resto de la línea.
                    let nombre = l.trim().splitn(5, ' ').nth(4).unwrap_or("").trim();
                    let tipo = MATERIALES.iter().position(|&m| m == nombre).ok_or(error("material desconocido"))?;
                    self.bloque = Some(Bloque { tipo: tipo as u8, largo, ancho, espesor });
                }
                Some("borrada") => {
                    let h = p.next().and_then(|x| x.parse::<usize>().ok()).filter(|h| (3..self.n_hojas).contains(h)).ok_or(error("borrada mal escrita"))?;
                    self.borradas |= 1 << h;
                }
                Some("pasante") => {
                    let mut num = || p.next().and_then(|x| x.parse::<usize>().ok());
                    match (num(), num()) {
                        (Some(h), Some(k)) if h < MAX_HOJAS && k < extrusion::MAX_EXTRUSIONES => self.pasante.poner(h, k, true),
                        _ => return Err(error("pasante mal escrito")),
                    }
                }
                Some("combinar") => {
                    let tipo = match p.next() {
                        Some("sumar") => TipoCombinar::Sumar,
                        Some("restar") => TipoCombinar::Restar,
                        Some("comun") => TipoCombinar::Comun,
                        _ => return Err(error("tipo de combinar desconocido")),
                    };
                    let principal: u8 = p.next().and_then(|x| x.parse().ok()).ok_or(error("combinar mal escrito"))?;
                    let otros: u16 = p.next().and_then(|x| x.parse().ok()).ok_or(error("combinar mal escrito"))?;
                    if self.n_operaciones == MAX_OPERACIONES {
                        return Err(error("demasiadas operaciones de cuerpos"));
                    }
                    self.operaciones[self.n_operaciones] = OpCuerpo::Combinar { tipo, principal, otros };
                    self.n_operaciones += 1;
                }
                Some("dividir") => {
                    let plano = p.next().and_then(|x| PLANOS.iter().copied().find(|q| q.clave() == x)).ok_or(error("plano desconocido"))?;
                    let distancia = p.next().and_then(|x| Q64::leer(x.as_bytes())).ok_or(error("dividir mal escrito"))?;
                    if self.n_operaciones == MAX_OPERACIONES {
                        return Err(error("demasiadas operaciones de cuerpos"));
                    }
                    self.operaciones[self.n_operaciones] = OpCuerpo::Dividir { plano, distancia };
                    self.n_operaciones += 1;
                }
                Some(que @ ("redondeo" | "chaflan")) => {
                    let mut num = || p.next().and_then(|x| x.parse::<usize>().ok());
                    let (h, k, tapa) = (num(), num(), num());
                    let (Some(h), Some(k), Some(tapa)) = (h, k, tapa) else { return Err(error("redondeo mal escrito")) };
                    let medida = p.next().and_then(|x| Q64::leer(x.as_bytes())).ok_or(error("redondeo mal escrito"))?;
                    let mut figuras = [0u16; crate::masa::MAX_LADOS_BISEL];
                    let mut n = 0;
                    for x in p {
                        if n == crate::masa::MAX_LADOS_BISEL {
                            return Err(error("demasiadas aristas en un redondeo"));
                        }
                        figuras[n] = x.parse().map_err(|_| error("redondeo mal escrito"))?;
                        n += 1;
                    }
                    if (h >= MAX_HOJAS && h != HOJA_BLOQUE) || k >= extrusion::MAX_EXTRUSIONES || tapa > 1 || n == 0 {
                        return Err(error("redondeo mal escrito"));
                    }
                    if self.n_biseles == crate::masa::MAX_BISELES {
                        return Err(error("demasiados redondeos y chaflanes"));
                    }
                    self.biseles[self.n_biseles] = BiselDiseno { hoja: h as u8, k: k as u16, tapa: tapa as u8, medida, chaflan: que == "chaflan", figuras, n: n as u8 };
                    self.n_biseles += 1;
                }
                Some("apariencia") => {
                    let mut num = || p.next().and_then(|x| x.parse::<usize>().ok());
                    let (c, r, g, b) = (num(), num(), num(), num());
                    let (Some(c), Some(r), Some(g), Some(b)) = (c, r, g, b) else { return Err(error("apariencia mal escrita")) };
                    let oculto = match p.next() {
                        Some("oculto") => true,
                        Some("visible") | None => false,
                        _ => return Err(error("apariencia mal escrita")),
                    };
                    if c >= crate::masa::MAX_CUERPOS || r > 255 || g > 255 || b > 255 {
                        return Err(error("apariencia mal escrita"));
                    }
                    self.apariencias[c] = Apariencia { color: [r as u8, g as u8, b as u8], oculto };
                }
                Some(_) => return Err(error("línea de cuerpos desconocida")),
            }
        }
        Ok(())
    }

    /// Escribe el DXF (sin la geometría de construcción).
    pub fn escribir_dxf(&self, salida: impl FnMut(&[u8])) {
        croquis::dxf::escribir(self.croquis, salida);
    }

    /// Importa un DXF como diseño nuevo (sin restricciones: todo queda libre).
    /// Devuelve las entidades ignoradas.
    pub fn importar_dxf(&mut self, texto: &[u8]) -> Result<u32, ErrorDxf> {
        // Diseño nuevo: todos los planos vacíos y el DXF en el superior.
        self.limpiar();
        self.croquis.limpiar();
        match self.leer_dxf_en_croquis(texto) {
            Ok((ignoradas, lleno)) => {
                self.tras_cargar();
                if lleno {
                    self.avisar("El dibujo tiene más figuras de las que entran en el diseño: se cargó una parte.", true);
                }
                Ok(ignoradas)
            }
            Err(e) => {
                self.limpiar();
                Err(e)
            }
        }
    }

    /// Agrega el DXF al croquis activo: (entidades ignoradas, no entró entero).
    fn leer_dxf_en_croquis(&mut self, texto: &[u8]) -> Result<(u32, bool), ErrorDxf> {
        let c = &mut *self.croquis;
        let tol = Q64::de_fraccion(1, 1000);
        let mut lleno = false;
        let punto = |c: &mut Croquis, p: motor::q64::Punto2| -> Option<u16> {
            let p = p;
            match c.punto_cercano(p, tol) {
                Some(i) => Some(i),
                None => c.agregar_punto(p),
            }
        };
        let info = dxf::leer(texto, |item| {
            let ok = match item {
                ItemDxf::Figura(e) => {
                    let capa = c.agregar_capa(e.capa.como_str()).unwrap_or(0);
                    match e.figura {
                        Figura::Linea { a, b } => (|| {
                            let (pa, pb) = (punto(c, a)?, punto(c, b)?);
                            if pa != pb { c.agregar_linea(pa, pb, capa) } else { Some(0) }
                        })(),
                        f @ Figura::Arco { c: centro, r, .. } if f.es_circulo() => (|| {
                            let pc = punto(c, centro)?;
                            c.agregar_circulo(pc, r, capa)
                        })(),
                        f @ Figura::Arco { c: centro, barrido, .. } => (|| {
                            let pc = punto(c, centro)?;
                            let (ini, fin) = if barrido.es_negativo() { (f.fin(), f.inicio()) } else { (f.inicio(), f.fin()) };
                            let (pa, pb) = (punto(c, ini)?, punto(c, fin)?);
                            c.agregar_arco(pc, pa, pb, capa)
                        })(),
                    }
                }
                ItemDxf::Punto { p, capa, .. } => (|| {
                    let k = c.agregar_capa(capa.como_str()).unwrap_or(0);
                    let pp = punto(c, p)?;
                    c.agregar_punto_suelto(pp, k)
                })(),
            };
            lleno |= ok.is_none();
        })?;
        Ok((info.ignoradas, lleno))
    }

    /// Borra el sketch donde se está.
    pub fn borrar_sketch_actual(&mut self) {
        if self.en_sketch() {
            self.borrar_sketch(self.hoja);
        }
    }

    /// Le dice al diseño cuánto lugar tiene antes de dibujarse (para encuadrar).
    pub fn fijar_area(&mut self, area: Rect) {
        self.area = area;
    }

    /// Un DXF como trabajo nuevo: el material alrededor del dibujo (10 mm de
    /// margen) y el dibujo en un sketch de la cara de arriba.
    pub fn importar_dxf_trabajo(&mut self, texto: &[u8]) -> Result<u32, ErrorDxf> {
        self.importar_dxf(texto)?;
        let parte = self.aviso_error.then_some(self.aviso).filter(|a| !a.esta_vacio());
        let mut b = Bloque::default();
        let mut corre = Punto2::ORIGEN;
        if let Some((lo, hi)) = self.croquis.caja() {
            let margen = Q64::de_entero(10);
            corre = Punto2::new(margen - lo.x, margen - lo.y);
            b.largo = hi.x - lo.x + margen + margen;
            b.ancho = hi.y - lo.y + margen + margen;
        }
        self.nuevo_trabajo(b);
        self.sketch_en_bloque(cam_biblioteca::proceso::CaraMecanizado::Arriba);
        // El sketch arranca vacío (solo su origen): se lee de nuevo el DXF, corrido.
        self.croquis.limpiar();
        let ignoradas = self.leer_dxf_en_croquis(texto)?;
        let c = &mut *self.croquis;
        for p in c.puntos[..c.n_puntos].iter_mut() {
            p.p = p.p + corre;
        }
        c.cortes_por_direccion = true;
        self.buscar_origen();
        self.resolver();
        self.confirmar();
        self.encuadrar();
        match parte {
            Some(a) => self.avisar(a.como_str(), true),
            None => self.avisar("El dibujo quedó en un sketch de la cara de arriba. Revisá el espesor: clic en el material del árbol.", false),
        }
        Ok(ignoradas.0)
    }

    /// Recorre las figuras a mecanizar (sin construcción) con el nombre de su capa.
    pub fn trazos(&self, mut f: impl FnMut(Trazo, &str)) {
        let c = &*self.croquis;
        c.trazos(|t, capa| f(t, c.capa(capa)));
    }

    /// Polígono del contorno de la extrusión `i`.
    fn poligono_extrusion(&self, i: usize, out: &mut [Punto2; MAX_POLIGONO]) -> usize {
        poligono_de(&*self.croquis, i, out)
    }


    fn reiniciar_cuerpos(&mut self) {
        self.separada = Marcas::NINGUNA;
        self.pasante = Marcas::NINGUNA;
        self.herr_maq = HerrMaquinados::NINGUNA;
        self.n_operaciones = 0;
        self.sel_cuerpos = 0;
        self.sel_operacion = None;
        self.n_biseles = 0;
        self.sel_bisel = None;
        self.apariencias = core::array::from_fn(|c| Apariencia { color: COLORES[c % COLORES.len()], oculto: false });
    }

    /// Cuerpo base de cada saliente, en orden: el que se fusiona va al de su
    /// cara (o al principal, si está en un plano); el separado abre uno nuevo.
    fn asignar_cuerpos(&self) -> ([[u8; extrusion::MAX_EXTRUSIONES]; MAX_HOJAS], usize) {
        let mut de = [[u8::MAX; extrusion::MAX_EXTRUSIONES]; MAX_HOJAS];
        let mut n = 0usize;
        let mut principal: Option<u8> = None;
        for h in 0..self.n_hojas {
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if c.extrusiones[k].tipo == TipoExtrusion::Corte || !c.extrusion_valida(k) {
                    continue;
                }
                let mut nuevo = || {
                    let b = n.min(crate::masa::MAX_CUERPOS - 1) as u8;
                    // Se cuentan todos: pasarse deja la pieza marcada.
                    n += 1;
                    b
                };
                let cuerpo = if self.separada.es(h, k) {
                    nuevo()
                } else {
                    match self.apoyos[h] {
                        Apoyo::Cara { hoja, k: kp, .. } | Apoyo::Lado { hoja, k: kp, .. } if de[hoja as usize][kp as usize] != u8::MAX => de[hoja as usize][kp as usize],
                        _ => *principal.get_or_insert_with(nuevo),
                    }
                };
                de[h][k] = cuerpo;
            }
        }
        (de, n)
    }

    /// Cuerpos finales: los base, después de las operaciones (sin geometría).
    pub fn cantidad_cuerpos(&self) -> usize {
        if self.bloque.is_some() {
            return 1;
        }
        // Los que existen: pasarse del máximo queda marcado en el sólido (`Tope`).
        let mut n = self.asignar_cuerpos().1.min(crate::masa::MAX_CUERPOS);
        for op in &self.operaciones[..self.n_operaciones] {
            match *op {
                OpCuerpo::Combinar { principal, otros, .. } => {
                    if (principal as usize) < n {
                        let quitar = (0..n).filter(|&j| j != principal as usize && otros & (1 << j) != 0).count();
                        n -= quitar;
                    }
                }
                OpCuerpo::Dividir { .. } => n = (n * 2).min(crate::masa::MAX_CUERPOS),
            }
        }
        n
    }

    /// Arma el árbol de los cuerpos en el sólido (si hay más de uno u operaciones).
    fn armar_cuerpos(&self, s: &mut crate::masa::Solido, n_base: usize) {
        use crate::masa::Nodo;
        if n_base <= 1 && self.n_operaciones == 0 {
            return; // un solo cuerpo: todo junto (como siempre)
        }
        let mut raices = [0u16; crate::masa::MAX_CUERPOS];
        let mut n = 0;
        for b in 0..n_base {
            if let Some(i) = s.nodo(Nodo::Base(b as u8)) {
                raices[n] = i;
                n += 1;
            }
        }
        for op in &self.operaciones[..self.n_operaciones] {
            match *op {
                OpCuerpo::Combinar { tipo, principal, otros } => {
                    let p = principal as usize;
                    if p >= n {
                        continue;
                    }
                    let mut acc = raices[p];
                    for j in 0..n {
                        if j == p || otros & (1 << j) == 0 {
                            continue;
                        }
                        let nodo = match tipo {
                            TipoCombinar::Sumar => Nodo::Union(acc, raices[j]),
                            TipoCombinar::Restar => Nodo::Resta(acc, raices[j]),
                            TipoCombinar::Comun => Nodo::Inter(acc, raices[j]),
                        };
                        acc = s.nodo(nodo).unwrap_or(acc);
                    }
                    raices[p] = acc;
                    // Los otros desaparecen (de atrás para adelante).
                    for j in (0..n).rev() {
                        if j != p && otros & (1 << j) != 0 {
                            raices.copy_within(j + 1..n, j);
                            n -= 1;
                        }
                    }
                }
                OpCuerpo::Dividir { plano, distancia } => {
                    let Some(pr) = s.agregar_semiespacio(plano, distancia) else { continue };
                    let Some(medio) = s.nodo(Nodo::Prisma(pr)) else { continue };
                    let mut nuevas = [0u16; crate::masa::MAX_CUERPOS];
                    let mut m = 0;
                    for &r in &raices[..n] {
                        for nodo in [Nodo::Inter(r, medio), Nodo::Resta(r, medio)] {
                            if m == crate::masa::MAX_CUERPOS {
                                s.marcar(crate::masa::Tope::Cuerpos);
                            } else if let Some(i) = s.nodo(nodo) {
                                nuevas[m] = i;
                                m += 1;
                            }
                        }
                    }
                    raices = nuevas;
                    n = m;
                }
            }
        }
        s.fijar_cuerpos(&raices[..n]);
    }

    /// Arma la pieza como prismas en `s` (vacío) y devuelve, por prisma, de
    /// qué hoja y extrusión sale.
    fn armar_solido(&self, s: &mut crate::masa::Solido) -> [(u8, u16); crate::masa::MAX_PRISMAS] {
        let mut origen = [(0u8, 0u16); crate::masa::MAX_PRISMAS];
        if let Some(b) = self.bloque {
            self.armar_trabajo(b, s, &mut origen);
            self.armar_biseles(s, &origen);
            return origen;
        }
        let (de, n_base) = self.asignar_cuerpos();
        if n_base > crate::masa::MAX_CUERPOS {
            s.marcar(crate::masa::Tope::Cuerpos);
        }
        let n_base = n_base.min(crate::masa::MAX_CUERPOS);
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        for h in 0..self.n_hojas {
            let c = self.croquis_de_hoja(h);
            let sp = self.soporte(h);
            for k in 0..c.n_extrusiones {
                if !c.extrusion_valida(k) {
                    continue;
                }
                let mut grupos = [0u16; MAX_POLIGONO];
                let n = poligono_con_grupos(c, k, &mut pol, &mut grupos);
                if n == MAX_POLIGONO {
                    s.marcar(crate::masa::Tope::Contorno); // cortado ahí
                }
                let n = self.esquinas_previas(h, k, &mut pol, &mut grupos, n);
                let (w0, w1) = c.rango_extrusion(k);
                let corte = c.extrusiones[k].tipo == TipoExtrusion::Corte;
                // En el marco de la hoja (plano, tapa o lado).
                let antes = s.n_prismas;
                s.agregar_en(sp.marco(), (0..n).map(|j| ([pol[j].x, pol[j].y], grupos[j])), w0.min(w1), w0.max(w1), corte);
                if s.n_prismas > antes {
                    origen[antes] = (h as u8, k as u16);
                    if !corte {
                        s.fijar_cuerpo_ultimo(de[h][k].min(crate::masa::MAX_CUERPOS as u8 - 1));
                    }
                }
            }
        }
        self.armar_biseles(s, &origen);
        self.armar_cuerpos(s, n_base);
        origen
    }

    /// Redondeos y chaflanes: sobre el prisma de su maquinado (o del bloque).
    fn armar_biseles(&self, s: &mut crate::masa::Solido, origen: &[(u8, u16); crate::masa::MAX_PRISMAS]) {
        // El conservado, no la banda de afuera, es el que tiene el contorno.
        let prisma = |s: &crate::masa::Solido, h: u8, k: u16| (0..s.n_prismas).rev().find(|&i| origen[i] == (h, k));
        for b in &self.biseles[..self.n_biseles] {
            let Some(i) = prisma(s, b.hoja, b.k) else { continue };
            let mut grupos = [0u16; crate::masa::MAX_LADOS_BISEL];
            grupos[..b.n as usize].copy_from_slice(&b.figuras[..b.n as usize]);
            s.agregar_bisel(crate::masa::Bisel { prisma: i as u16, tapa: b.tapa, medida: b.medida, chaflan: b.chaflan, grupos, n: b.n as usize });
        }
        // Vista previa del Redondeo abierto: uno por arista, para saber cuál es cuál.
        let mut previo = [u8::MAX; crate::masa::MAX_BISELES];
        if let Some((medida, chaflan)) = self.medida_previa_bisel() {
            let o = &self.previa_bisel;
            for &(h, k, tapa, figura, j) in &o.tapas[..o.n_tapas] {
                let Some(i) = prisma(s, h, k) else { continue };
                let mut grupos = [0u16; crate::masa::MAX_LADOS_BISEL];
                grupos[0] = figura;
                let bi = s.n_biseles;
                if s.agregar_bisel(crate::masa::Bisel { prisma: i as u16, tapa, medida, chaflan, grupos, n: 1 }) {
                    previo[bi] = j;
                }
            }
        }
        self.bisel_previo.set(previo);
    }

    /// Medida escrita en el Redondeo abierto, si es válida (para la vista previa).
    fn medida_previa_bisel(&self) -> Option<(Q64, bool)> {
        let Entrada::Bisel(chaflan) = self.entrada else { return None };
        let m = Q64::leer(self.campos.campo(TEXTO).texto().trim().replace_coma().como_bytes())?;
        (m > Q64::CERO).then_some((m, chaflan))
    }

    /// Las esquinas del Redondeo abierto en el polígono de la extrusión `k` de
    /// la hoja `h`: cambia el vértice por el arco (o el chaflán). Solo entre
    /// dos rectas y si entra; si no, queda como está. Devuelve los puntos.
    fn esquinas_previas(&self, h: usize, k: usize, pol: &mut [Punto2; MAX_POLIGONO], grupos: &mut [u16; MAX_POLIGONO], mut n: usize) -> usize {
        let Some((medida, chaflan)) = self.medida_previa_bisel() else { return n };
        let o = &self.previa_bisel;
        const TRAMOS: usize = 8;
        for (q, &(hq, kq, e1, e2, _)) in o.esquinas[..o.n_esquinas].iter().enumerate() {
            if (hq as usize, kq as usize) != (h, k) || n < 3 || n + TRAMOS > MAX_POLIGONO {
                continue;
            }
            let par = |a: u16, b: u16| (a, b) == (e1, e2) || (a, b) == (e2, e1);
            // El vértice j empieza la segunda figura; las dos son rectas de un punto.
            let Some(j) = (0..n).find(|&j| par(grupos[(j + n - 1) % n], grupos[j])) else { continue };
            let (ja, jb) = ((j + n - 1) % n, (j + 1) % n);
            if grupos[(j + n - 2) % n] == grupos[ja] || grupos[jb] == grupos[j] {
                continue; // no es una recta (arco o curva): sin vista previa
            }
            let p = pol[j];
            let (da, db) = (pol[ja] - p, pol[jb] - p);
            let (la, lb) = (da.longitud(), db.longitud());
            let (u, v) = (da.normalizar(), db.normalizar());
            let c = u.punto(&v);
            if c.abs() > Q64::de_fraccion(999, 1000) {
                continue; // en línea o vuelta atrás
            }
            // Distancia del vértice a cada tangente: d (chaflán) o r/tan(θ/2).
            let t = if chaflan {
                medida
            } else {
                match ((Q64::UNO + c) / (Q64::UNO - c)).raiz().mul(medida) {
                    t if t > Q64::CERO => t,
                    _ => continue,
                }
            };
            if t >= la || t >= lb {
                continue;
            }
            let (t1, t2) = (p + u.escalar(t), p + v.escalar(t));
            let g = GRUPO_ESQUINA_PREVIA + q as u16;
            let fin = grupos[j];
            let mut nuevos = [(Punto2::ORIGEN, 0u16); TRAMOS + 1];
            let mut m = 0;
            nuevos[m] = (t1, g);
            m += 1;
            if !chaflan {
                // Centro sobre la bisectriz, a r/sen(θ/2) del vértice.
                let s2 = ((Q64::UNO - c) / Q64::de_entero(2)).raiz();
                let centro = p + (u + v).normalizar().escalar(medida / s2);
                let (a1, a2) = ((t1 - centro).angulo(), (t2 - centro).angulo());
                let mut barrido = a2 - a1;
                if barrido > Q64::PI {
                    barrido -= Q64::TAU;
                } else if barrido < -Q64::PI {
                    barrido += Q64::TAU;
                }
                for i in 1..TRAMOS {
                    nuevos[m] = (centro.polar(medida, a1 + barrido * Q64::de_fraccion(i as i64, TRAMOS as i64)), g);
                    m += 1;
                }
            }
            nuevos[m] = (t2, fin);
            m += 1;
            // Corre la cola y pone los nuevos en lugar del vértice.
            pol.copy_within(j + 1..n, j + m);
            grupos.copy_within(j + 1..n, j + m);
            for (i, &(pt, gr)) in nuevos[..m].iter().enumerate() {
                pol[j + i] = pt;
                grupos[j + i] = gr;
            }
            n += m - 1;
        }
        n
    }

    /// ¿La pieza tiene algo que el mecanizado 2,5D del plano superior no
    /// cubre (otros planos, caras, cuerpos, redondeos)? Entonces va en 3D.
    pub fn necesita_3d(&self) -> bool {
        if self.bloque.is_some() {
            return self.trabajo_necesita_3d();
        }
        let fuera_del_superior = (1..self.n_hojas).any(|h| {
            let c = self.croquis_de_hoja(h);
            (0..c.n_extrusiones).any(|k| c.extrusion_valida(k))
        });
        fuera_del_superior || self.n_biseles > 0 || self.n_operaciones > 0
    }

    /// La cara del bloque que se mecaniza: de ella salen el plan y los trazos.
    pub fn fijar_cara_mecanizado(&mut self, cara: cam_biblioteca::proceso::CaraMecanizado) {
        self.cara_mec = cara;
    }

    pub fn cara_mecanizado(&self) -> cam_biblioteca::proceso::CaraMecanizado {
        self.cara_mec
    }

    /// Caja de la pieza (mín, máx) en mm, si hay sólido.
    pub fn caja_solido(&self) -> Option<(crate::masa::P3, crate::masa::P3)> {
        self.solido().caja()
    }

    /// Ejes de la máquina (U, V, W) en el mundo para cada cara: W apunta a la
    /// herramienta; (U, V, W) es derecho (la pieza se da vuelta, no se espeja).
    pub(crate) fn ejes_cara(cara: cam_biblioteca::proceso::CaraMecanizado) -> [[Q64; 3]; 3] {
        // La tabla es una sola: la de la biblioteca.
        let e = cara.ejes();
        core::array::from_fn(|k| core::array::from_fn(|i| Q64::de_entero(e[k][i] as i64)))
    }

    /// Caja de la pieza en los ejes de la máquina para esa cara: (mín, máx) de U, V, W.
    pub(crate) fn caja_maquina(&self, cara: cam_biblioteca::proceso::CaraMecanizado) -> Option<(crate::masa::P3, crate::masa::P3)> {
        let (lo, hi) = self.solido().caja()?;
        let e = Self::ejes_cara(cara);
        let (mut a, mut b) = ([Q64::MAX; 3], [Q64::MIN; 3]);
        for k in 0..8 {
            let p = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
            for (c, eje) in e.iter().enumerate() {
                let v = p[0] * eje[0] + p[1] * eje[1] + p[2] * eje[2];
                a[c] = a[c].min(v);
                b[c] = b[c].max(v);
            }
        }
        Some((a, b))
    }

    /// Medidas del bloque (largo U, ancho V, alto W) mecanizando esa cara.
    /// Esquinas del bloque que envuelve la pieza, vista desde arriba: la de
    /// abajo a la izquierda es el cero de pieza en X e Y, la de arriba en Z.
    pub fn esquinas_bloque(&self) -> Option<(crate::masa::P3, crate::masa::P3)> {
        self.caja_maquina(cam_biblioteca::proceso::CaraMecanizado::Arriba)
    }

    pub fn medidas_bloque(&self, cara: cam_biblioteca::proceso::CaraMecanizado) -> Option<crate::masa::P3> {
        let (a, b) = self.caja_maquina(cara)?;
        Some([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
    }


    /// Usa el sólido de la pieza (para ponerlo en un ensamblaje).
    pub fn con_solido<R>(&self, f: impl FnOnce(&crate::masa::Solido) -> R) -> R {
        let s = self.solido();
        f(&s)
    }

    /// Volumen y centro de masa de la pieza (`None` si no hay sólido).
    pub fn propiedades_fisicas(&self) -> Option<crate::masa::Propiedades> {
        self.solido().propiedades()
    }

    /// Las propiedades físicas en f64 (para las pruebas).
    #[cfg(test)]
    pub fn propiedades_f(&self) -> Option<crate::masa::PropiedadesF> {
        self.propiedades_fisicas().map(|p| p.en_f64())
    }

    /// Abre «Propiedades físicas» en el panel (con la densidad para editar).
    pub fn abrir_propiedades_fisicas(&mut self) {
        self.fisicas = self.propiedades_fisicas();
        if self.fisicas.is_none() {
            self.avisar("No hay sólido: elegí un contorno cerrado y Extruir (B).", true);
            return;
        }
        self.herramienta = Herramienta::Seleccionar;
        self.n_pasos = 0;
        self.entrada = Entrada::Densidad;
        self.proponer(texto_q(self.densidad, 6).como_str());
        self.campos.enfocar(Some(TEXTO));
        self.aviso = TextoFijo::vacio();
    }

    /// Densidad escrita en el campo (si es válida) o la guardada.
    fn densidad_actual(&self) -> Q64 {
        if self.entrada == Entrada::Densidad {
            if let Some(d) = Q64::leer(self.campos.campo(TEXTO).texto().trim().replace_coma().como_bytes()) {
                if d > Q64::CERO {
                    return d;
                }
            }
        }
        self.densidad
    }
}

/// Polígono del contorno de la extrusión `i` de `c` (arcos en tramos).
fn poligono_de(c: &Croquis, i: usize, out: &mut [Punto2; MAX_POLIGONO]) -> usize {
    let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
    match extrusion::contorno(c, c.extrusiones[i].semilla, &mut tramos) {
        Some(n) => extrusion::poligono(c, &tramos[..n], out),
        None => 0,
    }
}

/// Como [`poligono_de`], con la figura de cada lado (las caras laterales de
/// un mismo arco o círculo son una sola cara en la vista sombreada).
fn poligono_con_grupos(c: &Croquis, i: usize, out: &mut [Punto2; MAX_POLIGONO], grupos: &mut [u16; MAX_POLIGONO]) -> usize {
    poligono_de_semilla(c, c.extrusiones[i].semilla, out, grupos)
}

/// El polígono del contorno de la figura `semilla`, con la figura de cada punto.
fn poligono_de_semilla(c: &Croquis, semilla: u16, out: &mut [Punto2; MAX_POLIGONO], grupos: &mut [u16; MAX_POLIGONO]) -> usize {
    let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
    let Some(nt) = extrusion::contorno(c, semilla, &mut tramos) else { return 0 };
    // Mismos puntos que `extrusion::poligono`: se cuentan por tramo.
    let mut n = 0;
    let mut tramo1 = [TramoContorno { e: 0, adelante: true }; 1];
    let mut uno = [Punto2::ORIGEN; MAX_POLIGONO];
    for t in &tramos[..nt] {
        tramo1[0] = *t;
        let k = extrusion::poligono(c, &tramo1, &mut uno);
        for j in 0..k {
            if n < MAX_POLIGONO {
                out[n] = uno[j];
                grupos[n] = t.e;
                n += 1;
            }
        }
    }
    n
}

impl<'a> Diseno<'a> {

    /// ¿El contorno de la extrusión `i` queda dentro del de `j`?
    fn dentro_de(&self, i: usize, j: usize) -> bool {
        let mut pi = [Punto2::ORIGEN; MAX_POLIGONO];
        let mut pj = [Punto2::ORIGEN; MAX_POLIGONO];
        let (ni, nj) = (self.poligono_extrusion(i, &mut pi), self.poligono_extrusion(j, &mut pj));
        if ni == 0 || nj < 3 {
            return false;
        }
        // Rayo horizontal desde un punto de `i`.
        let q = pi[0];
        let mut dentro = false;
        for k in 0..nj {
            let (a, b) = (pj[k], pj[(k + 1) % nj]);
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (b.x - a.x).mul_div(q.y - a.y, b.y - a.y);
                if q.x < x {
                    dentro = !dentro;
                }
            }
        }
        dentro
    }

    /// Qué hace cada extrusión al mecanizar desde arriba.
    fn roles(&self, (abajo, arriba): (Q64, Q64)) -> [Rol; extrusion::MAX_EXTRUSIONES] {
        let c = &*self.croquis;
        let mut roles = [Rol::default(); extrusion::MAX_EXTRUSIONES];
        let validas: [bool; extrusion::MAX_EXTRUSIONES] = core::array::from_fn(|i| i < c.n_extrusiones && c.extrusion_valida(i));
        let es_saliente = |i: usize| validas[i] && c.extrusiones[i].tipo == TipoExtrusion::Saliente;
        for i in 0..c.n_extrusiones {
            if !validas[i] {
                continue;
            }
            let (lo, hi) = c.rango_extrusion(i);
            let r = &mut roles[i];
            match c.extrusiones[i].tipo {
                TipoExtrusion::Saliente => {
                    if lo > abajo {
                        // Material flotando (sin nada debajo): no se hace desde arriba.
                        r.omitida = true;
                        continue;
                    }
                    let contenida = (0..c.n_extrusiones).any(|j| j != i && es_saliente(j) && self.dentro_de(i, j));
                    r.exterior = !contenida;
                    if hi < arriba {
                        r.rebaje = Some(arriba - hi);
                    }
                }
                TipoExtrusion::Corte if hi < arriba => r.omitida = true,
                TipoExtrusion::Corte if lo <= abajo => r.corte = Some(Mecanizado::InteriorPasante),
                TipoExtrusion::Corte => r.corte = Some(Mecanizado::Vaciado(arriba - lo.max(abajo))),
            }
        }
        // Islas: un saliente dentro de otro con rebaje y más alto que él.
        for i in 0..c.n_extrusiones {
            if !es_saliente(i) || roles[i].omitida {
                continue;
            }
            let hi = c.rango_extrusion(i).1;
            for j in 0..c.n_extrusiones {
                if j != i && es_saliente(j) && roles[j].rebaje.is_some() && hi > c.rango_extrusion(j).1 && self.dentro_de(i, j) {
                    roles[i].isla_de[j] = true;
                }
            }
        }
        roles
    }

    /// Nombre de capa (para el proceso) de cada mecanizado.
    pub(super) fn nombre_mecanizado(m: Mecanizado, rebaje: bool) -> TextoFijo<24> {
        match m {
            Mecanizado::Exterior => TextoFijo::de("PIEZA"),
            Mecanizado::InteriorPasante => TextoFijo::de("CORTE PASANTE"),
            Mecanizado::Vaciado(d) => {
                let mut t: TextoFijo<24> = TextoFijo::de(if rebaje { "REBAJE " } else { "CORTE " });
                t.agregar(texto_q(d, 2).como_str());
                t
            }
            Mecanizado::Borde { medida, chaflan, desde, exterior } => {
                // «REDONDEO 3», «CHAFLAN 2 EXT», «REDONDEO 2.5 EXT P12.5».
                let mut t: TextoFijo<24> = TextoFijo::de(if chaflan { "CHAFLAN " } else { "REDONDEO " });
                t.agregar(texto_q(medida, 2).como_str());
                if exterior {
                    t.agregar(" EXT");
                }
                if desde > Q64::CERO {
                    t.agregar(" P");
                    t.agregar(texto_q(desde, 2).como_str());
                }
                t
            }
        }
    }

    /// Plan para mecanizar la pieza extruida (`None` si no hay salientes).
    pub fn plan_pieza(&self) -> Option<PlanPieza> {
        if let Some(b) = self.bloque {
            return Some(self.plan_trabajo(b));
        }
        let c = &*self.croquis;
        let alturas = c.alturas_pieza()?;
        let roles = self.roles(alturas);
        let mut plan = PlanPieza::vacio(alturas.1 - alturas.0);
        let poner = |plan: &mut PlanPieza, m: Mecanizado, rebaje: bool| plan.poner(Self::nombre_mecanizado(m, rebaje), m);
        for i in 0..c.n_extrusiones {
            let r = roles[i];
            if r.omitida {
                plan.omitidos += 1;
            }
            if r.exterior {
                poner(&mut plan, Mecanizado::Exterior, false);
            }
            if let Some(d) = r.rebaje {
                poner(&mut plan, Mecanizado::Vaciado(d), true);
                plan.parciales += 1;
            }
            if let Some(m) = r.corte {
                if matches!(m, Mecanizado::Vaciado(_)) {
                    plan.parciales += 1;
                }
                poner(&mut plan, m, false);
            }
        }
        Some(plan)
    }

    /// Como `trazos`, pero los contornos extruidos van con la capa de su
    /// operación (PIEZA, REBAJE n, CORTE PASANTE, CORTE n); un contorno puede
    /// salir más de una vez (el borde de la pieza y el de un rebaje, o una
    /// isla dentro de un rebaje). Se omite lo que no se puede hacer desde arriba.
    pub fn trazos_mecanizado(&self, aire: Q64, mut f: impl FnMut(Trazo, &str)) {
        // Los contornos en V de la cara van con su capa interna (los toma su operación).
        self.con_croquis_de_cara(|cs| {
            for c in cs {
                c.trazos_en_v(|t| f(t, crate::tallado::CAPA_EN_V));
            }
        });
        if let Some(b) = self.bloque {
            return self.trazos_trabajo(b, aire, &mut f);
        }
        let c = &*self.croquis;
        let alturas = c.alturas_pieza();
        // Figura → extrusión (65535 = ninguna: con 8 bits la 255 se perdía).
        let mut de = [u16::MAX; MAX_ENTIDADES];
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        if alturas.is_some() {
            for i in 0..c.n_extrusiones {
                if c.extrusion_valida(i) {
                    if let Some(n) = extrusion::contorno(c, c.extrusiones[i].semilla, &mut tramos) {
                        for t in &tramos[..n] {
                            de[t.e as usize] = i as u16;
                        }
                    }
                }
            }
        }
        let roles = alturas.map(|h| self.roles(h));
        for e in c.vivos_entidades() {
            let ent = c.entidades[e as usize];
            if ent.construccion {
                continue;
            }
            let (i, roles) = match (de[e as usize], &roles) {
                (u16::MAX, _) | (_, None) => {
                    c.trazos_de(e, |t| f(t, c.capa(ent.capa)));
                    continue;
                }
                (i, Some(r)) => (i as usize, r),
            };
            let r = roles[i];
            let mut emitir = |m: Mecanizado, rebaje: bool| {
                let nombre = Self::nombre_mecanizado(m, rebaje);
                c.trazos_de(e, |t| f(t, nombre.como_str()));
            };
            if r.exterior {
                emitir(Mecanizado::Exterior, false);
            }
            if let Some(d) = r.rebaje {
                emitir(Mecanizado::Vaciado(d), true);
            }
            if let Some(m) = r.corte {
                emitir(m, false);
            }
            for j in 0..c.n_extrusiones {
                if r.isla_de[j] {
                    if let Some(d) = roles[j].rebaje {
                        emitir(Mecanizado::Vaciado(d), true);
                    }
                }
            }
        }
    }

    /// ¿Hay algo para mecanizar?
    pub fn tiene_figuras(&self) -> bool {
        if let Some(b) = self.bloque {
            let mut hay = false;
            self.trazos_trabajo(b, Q64::UNO, &mut |_, _| hay = true);
            // El relieve no deja trazos (se maquina con su tabla) pero es trabajo; el tallado en
            // V deja los suyos.
            return hay || self.hay_relieve_cara() || self.hay_en_v_cara();
        }
        let mut hay = false;
        self.croquis.trazos(|_, _| hay = true);
        hay
    }

    // ── Historia ─────────────────────────────────────────────────────

    fn ranura(&mut self, i: usize) -> &mut Croquis {
        let paso = alinear(core::mem::size_of::<Croquis>());
        let k = (self.hist_ini + i) % HISTORIA;
        let b = &mut self.historia[k * paso..(k + 1) * paso];
        // SAFETY: la ranura está alineada (paso múltiplo de 16 desde una base
        // alineada a 16) y es del tamaño de Croquis; sus bytes son siempre un
        // Croquis válido (memoria en cero al crear o una copia).
        unsafe { &mut *(b.as_mut_ptr() as *mut Croquis) }
    }

    fn ranura_pieza(&mut self, i: usize) -> *mut EstadoPieza {
        let k = (self.hist_ini + i) % HISTORIA;
        let ini = alinear(core::mem::size_of::<Croquis>()) * HISTORIA + k * alinear(core::mem::size_of::<EstadoPieza>());
        self.historia[ini..ini + core::mem::size_of::<EstadoPieza>()].as_mut_ptr() as *mut EstadoPieza
    }

    /// Escribe cuerpos, operaciones y biseles en el paso actual de la historia.
    fn guardar_pieza(&mut self) {
        let r = self.ranura_pieza(self.hist_pos);
        // SAFETY: la escribió `guardar_estado` al hacer el paso.
        let paso = unsafe { (*r).paso };
        self.escribir_pieza(paso);
    }

    fn escribir_pieza(&mut self, paso: Paso) {
        let e = EstadoPieza {
            paso,
            hoja: self.hoja as u8,
            n_hojas: self.n_hojas as u8,
            apoyos: self.apoyos,
            borradas: self.borradas,
            bloque: self.bloque,
            pasante: self.pasante,
            separada: self.separada,
            herr_maq: self.herr_maq,
            operaciones: self.operaciones,
            n_operaciones: self.n_operaciones,
            biseles: self.biseles,
            n_biseles: self.n_biseles,
        };
        let r = self.ranura_pieza(self.hist_pos);
        // SAFETY: la ranura está alineada a 16, adentro de la historia y es solo de este estado.
        unsafe { r.write(e) };
    }

    /// Guarda el estado actual como el más nuevo de la historia.
    fn guardar_estado(&mut self, paso: Paso) {
        if self.hist_n > 0 {
            self.hist_pos += 1;
        }
        if self.hist_pos >= HISTORIA {
            self.hist_ini = (self.hist_ini + 1) % HISTORIA;
            self.hist_pos = HISTORIA - 1;
        }
        let pos = self.hist_pos;
        let c: *const Croquis = &*self.croquis;
        // SAFETY: `c` es el croquis actual, distinto de las ranuras.
        self.ranura(pos).copiar_desde(unsafe { &*c });
        self.escribir_pieza(paso);
        self.hist_n = self.hist_pos + 1;
    }

    /// Confirma un cambio: historia y "modificado".
    fn confirmar(&mut self) {
        self.guardar_estado(Paso::Cambio);
        self.tocar();
    }

    /// Marca el diseño como modificado y avisa que cambió la geometría.
    fn tocar(&mut self) {
        self.modificado = true;
        self.avisar_cambio(OBJETO_PIEZA, CAPA_GEOMETRIA);
    }

    /// Publica en el bus que cambió la capa `capa` del objeto `objeto`.
    /// Si el bus está lleno no se pierde: lo cuenta en `perdidos()` y
    /// `atender_cambios` rearma todo.
    fn avisar_cambio(&self, objeto: u8, capa: u8) {
        let _ = self.cambios.publicar_cambio_capa(objeto, capa);
    }

    /// Atiende los avisos pendientes: si cambió la geometría (o se perdieron
    /// avisos), el sólido se vuelve a armar la próxima vez que se pida.
    fn atender_cambios(&self) {
        let mut geometria = false;
        while let Some(e) = self.cambios.recibir_registro() {
            if e.es_cambio_capa() && e.matriz() == CAPA_GEOMETRIA {
                geometria = true;
            }
        }
        // Bus lleno: se perdieron avisos, se asume que todo cambió.
        if self.cambios.perdidos() != self.perdidos.get() {
            self.perdidos.set(self.cambios.perdidos());
            geometria = true;
        }
        // La vista previa del maquinado sigue a la profundidad escrita y a lo elegido.
        let previa = self.clave_previa();
        if previa != self.previa_clave.get() {
            self.previa_clave.set(previa);
            geometria = true;
        }
        if geometria {
            self.solido_vigente.set(false);
        }
        if !self.solido_vigente.get() {
            if let Ok(mut s) = self.solido_cache.try_borrow_mut() {
                s.reiniciar();
                let origen = self.armar_solido(&mut s);
                self.origen_cache.set(origen);
                self.solido_vigente.set(true);
                self.generacion.set(self.generacion.get() + 1);
            }
        }
    }

    /// El sólido de la pieza (armado de nuevo solo si cambió la geometría).
    fn solido(&self) -> core::cell::Ref<'_, crate::masa::Solido> {
        self.atender_cambios();
        core::cell::Ref::map(self.solido_cache.borrow(), |s| &**s)
    }

    /// El sólido y de qué hoja y extrusión es cada prisma.
    fn solido_y_origen(&self) -> (core::cell::Ref<'_, crate::masa::Solido>, [(u8, u16); crate::masa::MAX_PRISMAS]) {
        let s = self.solido();
        (s, self.origen_cache.get())
    }

    /// Vuelve al último estado confirmado tras un intento fallido, sin perder
    /// la selección ni los pasos de la herramienta (siguen siendo válidos).
    fn volver(&mut self) {
        let (sel, n, pasos, np) = (self.seleccion, self.n_sel, self.pasos, self.n_pasos);
        self.restaurar(self.hist_pos);
        self.resolver();
        self.seleccion = sel;
        self.n_sel = n;
        self.pasos = pasos;
        self.n_pasos = np;
    }

    fn restaurar(&mut self, i: usize) {
        let r = self.ranura_pieza(i);
        // SAFETY: solo se restauran pasos que escribió `guardar_estado`.
        let e = unsafe { r.read() };
        let hoja = e.hoja as usize;
        if hoja != self.hoja {
            // Las otras hojas no cambiaron desde su último paso (siempre hay
            // una entrada antes de editar una hoja).
            let actual: *const Croquis = &*self.croquis;
            // SAFETY: el croquis activo y los guardados son memorias distintas.
            self.guardados[self.hoja].copiar_desde(unsafe { &*actual });
            self.hoja = hoja;
        }
        let r: *const Croquis = self.ranura(i);
        // SAFETY: la ranura y el croquis actual son memorias distintas.
        self.croquis.copiar_desde(unsafe { &*r });
        self.n_hojas = e.n_hojas as usize;
        self.apoyos = e.apoyos;
        self.borradas = e.borradas;
        self.bloque = e.bloque;
        self.pasante = e.pasante;
        self.separada = e.separada;
        self.herr_maq = e.herr_maq;
        self.operaciones = e.operaciones;
        self.n_operaciones = e.n_operaciones;
        self.biseles = e.biseles;
        self.n_biseles = e.n_biseles;
        self.sel_bisel = None;
        self.sel_operacion = None;
        self.sel_maquinado = None;
        self.avisar_cambio(OBJETO_PIEZA, CAPA_GEOMETRIA);
        self.n_sel = 0;
        self.n_pasos = 0;
    }

    fn es_entrada(&mut self, i: usize) -> bool {
        let r = self.ranura_pieza(i);
        // SAFETY: los pasos hasta `hist_n` los escribió `guardar_estado`.
        unsafe { (*r).paso == Paso::Entrada }
    }

    /// Deshace el último cambio, esté en el sketch que esté (entrar a uno no es un cambio).
    pub fn deshacer(&mut self) -> bool {
        let mut p = self.hist_pos;
        while p > 0 && self.es_entrada(p) {
            p -= 1;
        }
        if p == 0 {
            return false;
        }
        self.hist_pos = p - 1;
        self.ir_al_paso();
        true
    }

    pub fn rehacer(&mut self) -> bool {
        let mut p = self.hist_pos + 1;
        while p < self.hist_n && self.es_entrada(p) {
            p += 1;
        }
        if p >= self.hist_n {
            return false;
        }
        self.hist_pos = p;
        self.ir_al_paso();
        true
    }

    fn ir_al_paso(&mut self) {
        let antes = self.hoja;
        self.restaurar(self.hist_pos);
        self.tocar();
        self.resolver();
        self.esperando_contorno = None;
        self.buscar_origen();
        if self.bloque.is_some() && !self.es_sketch(self.hoja) {
            self.fijar_3d(true);
        } else if antes != self.hoja && !self.vista3d {
            self.encuadrar();
        }
    }

    // ── Resolver ─────────────────────────────────────────────────────

    fn resolver(&mut self) -> Resultado {
        self.resolutor.resolver(self.croquis)
    }

    /// Aplica un cambio y resuelve: si las restricciones chocan, lo deshace y avisa.
    fn intentar(&mut self, cambio: impl FnOnce(&mut Croquis) -> bool, error: &str) -> bool {
        if !cambio(self.croquis) {
            self.volver();
            return false;
        }
        match self.resolver() {
            Resultado::Resuelto if self.hay_degeneradas() => {
                // Se "cumplió" encogiendo una figura a nada (p. ej. paralela y
                // perpendicular a la vez): es un conflicto.
                self.volver();
                self.avisar(error, true);
                false
            }
            Resultado::Resuelto => {
                self.confirmar();
                true
            }
            Resultado::Conflicto => {
                self.volver();
                self.avisar(error, true);
                false
            }
            Resultado::Grande => {
                self.volver();
                self.avisar("El grupo de figuras atadas es demasiado grande para resolverlo.", true);
                false
            }
        }
    }

    /// ¿Alguna línea quedó sin largo o algún círculo/arco sin radio?
    fn hay_degeneradas(&self) -> bool {
        let c = &*self.croquis;
        let min = Q64::de_fraccion(1, 1000);
        c.vivos_entidades().any(|e| match c.forma(e) {
            Forma::Linea { a, b } => c.p(a).distancia(&c.p(b)) < min,
            Forma::Circulo { .. } | Forma::Arco { .. } => c.radio(e) < min,
            _ => false,
        })
    }

    fn avisar(&mut self, t: &str, error: bool) {
        self.aviso = TextoFijo::de(t);
        self.aviso_error = error;
    }

    /// Aviso desde la app (se ve en la franja de indicaciones del diseño).
    pub fn avisar_publico(&mut self, t: &str) {
        self.avisar(t, false);
    }

    /// Texto del aviso actual (para la barra de estado y los tests).
    pub fn aviso(&self) -> &str {
        self.aviso.como_str()
    }

    /// Resumen para la barra de estado: (texto, es problema).
    pub fn estado(&self, t: &mut TextoFijo<120>) -> bool {
        if let Some(b) = self.bloque.filter(|_| self.vista3d) {
            let v = |q| texto_q(q, 2);
            let _ = write!(t, "{} {} × {} × {}", b.material(), v(b.largo).como_str(), v(b.ancho).como_str(), v(b.espesor).como_str());
            return false;
        }
        let c = &*self.croquis;
        let n = c.vivos_entidades().count();
        match c.estado {
            _ if n == 0 => {
                t.agregar("Diseño vacío");
                false
            }
            Estado::Definido => {
                t.agregar("Totalmente definido");
                false
            }
            Estado::Subdefinido | Estado::Nuevo => {
                let _ = write!(t, "Subdefinido: faltan {} {}", c.grados_libres, if c.grados_libres == 1 { "medida" } else { "medidas" });
                false
            }
            Estado::Conflicto => {
                t.agregar("Restricciones en conflicto");
                true
            }
        }
    }

    // ── Vista ────────────────────────────────────────────────────────

    fn lienzo(&self) -> Rect {
        let w = self.ancho_panel();
        Rect::new(self.area.x + w as i32, self.area.y, self.area.w.saturating_sub(w), self.area.h)
    }

    /// El lienzo sin la franja de indicaciones de abajo (lo que se ve del dibujo).
    fn util(&self) -> Rect {
        self.lienzo()
    }

    fn a_pantalla(&self, p: Punto2) -> (i64, i64) {
        let l = self.util();
        let cx = l.x as i64 + l.w as i64 / 2;
        let cy = l.y as i64 + l.h as i64 / 2;
        let dx = (p.x - self.centro.x).mul(self.escala);
        let dy = (p.y - self.centro.y).mul(self.escala);
        (cx + dx.redondear(), cy - dy.redondear())
    }

    fn a_mm(&self, x: i32, y: i32) -> Punto2 {
        let l = self.util();
        let cx = l.x as i64 + l.w as i64 / 2;
        let cy = l.y as i64 + l.h as i64 / 2;
        let dx = Q64::de_entero(x as i64 - cx).dividir(self.escala).unwrap_or(Q64::CERO);
        let dy = Q64::de_entero(cy - y as i64).dividir(self.escala).unwrap_or(Q64::CERO);
        Punto2::new(self.centro.x + dx, self.centro.y + dy)
    }

    /// Posición en pantalla de un punto del dibujo (para pruebas y capturas).
    pub fn punto_en_pantalla(&self, p: Punto2) -> Point2D {
        let (x, y) = self.a_pantalla(p);
        Point2D::new(x as i32, y as i32)
    }

    /// `px` píxeles en mm.
    fn px_mm(&self, px: i64) -> Q64 {
        Q64::de_entero(px).dividir(self.escala).unwrap_or(Q64::MAX)
    }

    /// Encuadra todo el dibujo.
    pub fn encuadrar(&mut self) {
        let l = self.util();
        // El croquis y lo que se ve de los otros planos.
        let mut caja = self.croquis.caja();
        let c3 = self.caja3d();
        let hay_otros = (0..self.n_hojas).any(|h| h != self.hoja && self.croquis_de_hoja(h).n_extrusiones > 0);
        if hay_otros {
            let sp = self.soporte(self.hoja);
            let (a, b) = (sp.local(c3.min), sp.local(c3.max));
            let (a, b) = (Punto2::new(a.x.min(b.x), a.y.min(b.y)), Punto2::new(a.x.max(b.x), a.y.max(b.y)));
            caja = Some(match caja {
                None => (a, b),
                Some((lo, hi)) => (Punto2::new(lo.x.min(a.x), lo.y.min(a.y)), Punto2::new(hi.x.max(b.x), hi.y.max(b.y))),
            });
        }
        if let Some((a, b)) = self.silueta_bloque() {
            caja = Some(match caja {
                None => (a, b),
                Some((lo, hi)) => (Punto2::new(lo.x.min(a.x), lo.y.min(a.y)), Punto2::new(hi.x.max(b.x), hi.y.max(b.y))),
            });
        }
        let Some((mut lo, mut hi)) = caja else {
            self.centro = Punto2::de_enteros(60, 40);
            self.escala = Q64::de_entero(4);
            return;
        };
        // Que entren también los textos de las cotas.
        for r in self.croquis.vivas_restricciones() {
            let res = self.croquis.restricciones[r as usize];
            if res.tipo.es_cota() {
                lo = Punto2::new(lo.x.min(res.pos.x), lo.y.min(res.pos.y));
                hi = Punto2::new(hi.x.max(res.pos.x), hi.y.max(res.pos.y));
            }
        }
        self.centro = punto_medio(lo, hi);
        let (w, h) = ((hi.x - lo.x).max(Q64::UNO), (hi.y - lo.y).max(Q64::UNO));
        let (lw, lh) = (Q64::de_entero(l.w.max(200) as i64 - 80), Q64::de_entero(l.h.max(200) as i64 - 80));
        let ex = lw.dividir(w).unwrap_or(Q64::UNO);
        let ey = lh.dividir(h).unwrap_or(Q64::UNO);
        self.escala = ex.min(ey).clamp(Q64::de_fraccion(1, 100), Q64::de_entero(400));
    }

    fn zoom(&mut self, pasos: i32, en: Point2D) {
        let antes = self.a_mm(en.x, en.y);
        let f = if pasos > 0 { Q64::de_fraccion(5, 4) } else { Q64::de_fraccion(4, 5) };
        for _ in 0..pasos.unsigned_abs() {
            self.escala = self.escala.mul(f).clamp(Q64::de_fraccion(1, 100), Q64::de_entero(400));
        }
        // Que el punto bajo el ratón quede en el mismo lugar.
        let despues = self.a_mm(en.x, en.y);
        self.centro = self.centro + (antes - despues);
    }

    // ── Enganche y selección ─────────────────────────────────────────

    /// Punto bajo `pantalla`, enganchado a puntos, figuras y alineaciones.
    fn enganchar(&self, x: i32, y: i32) -> Enganche {
        let q = self.a_mm(x, y);
        let tol = self.px_mm(ENGANCHE_PX);
        let c = &*self.croquis;
        if let Some(i) = c.punto_cercano(q, tol) {
            return Enganche { pos: c.p(i), punto: Some(i), sobre: None, alineado: 0 };
        }
        let mut pos = q;
        let mut alineado = 0;
        // Alinear con el punto anterior (horizontal / vertical).
        if self.n_pasos > 0 && matches!(self.herramienta, Herramienta::Linea) {
            let prev = self.pasos[self.n_pasos - 1].pos;
            if (q.y - prev.y).abs() <= tol {
                pos.y = prev.y;
                alineado = 1;
            } else if (q.x - prev.x).abs() <= tol {
                pos.x = prev.x;
                alineado = 2;
            }
        }
        if alineado == 0 {
            if let Some(e) = c.entidad_cercana(q, tol.mul(Q64::de_fraccion(3, 5))) {
                let sobre = match c.forma(e) {
                    Forma::Linea { a, b } => Some(croquis::proyectar_recta(q, c.p(a), c.p(b))),
                    Forma::Circulo { .. } | Forma::Arco { .. } => {
                        let cc = c.p(c.centro(e).unwrap_or(0));
                        let r = c.radio(e);
                        Some(cc.polar(r, (q - cc).angulo()))
                    }
                    _ => None,
                };
                if let Some(p) = sobre {
                    return Enganche { pos: p, punto: None, sobre: Some(e), alineado: 0 };
                }
            }
        }
        // Redondeo a la grilla fina según el zoom (1 mm, 0,5 o 0,1).
        let paso = if self.escala >= Q64::de_entero(20) {
            Q64::de_fraccion(1, 10)
        } else if self.escala >= Q64::de_entero(6) {
            Q64::MEDIO
        } else {
            Q64::UNO
        };
        let redondear = |v: Q64| Q64::de_entero(v.dividir(paso).unwrap_or(Q64::CERO).redondear()).mul(paso);
        if alineado != 1 {
            pos.y = redondear(pos.y);
        }
        if alineado != 2 {
            pos.x = redondear(pos.x);
        }
        Enganche { pos, punto: None, sobre: None, alineado }
    }

    fn esta_elegido(&self, s: Sel) -> bool {
        self.seleccion[..self.n_sel].contains(&s)
    }

    fn elegir(&mut self, s: Sel, sumar: bool) {
        if !sumar {
            self.n_sel = 0;
        }
        if let Some(i) = self.seleccion[..self.n_sel].iter().position(|&x| x == s) {
            if sumar {
                self.seleccion.copy_within(i + 1..self.n_sel, i);
                self.n_sel -= 1;
            }
            return;
        }
        if self.n_sel < SELECCION_MAX {
            self.seleccion[self.n_sel] = s;
            self.n_sel += 1;
        }
    }

    /// Elegidos (para los tests y las acciones).
    pub fn seleccion(&self) -> &[Sel] {
        &self.seleccion[..self.n_sel]
    }

    pub fn elegir_varios(&mut self, s: &[Sel]) {
        self.n_sel = 0;
        for &x in s {
            self.elegir(x, true);
        }
    }

    /// Caja del texto de la cota `r` en pantalla.
    fn caja_cota(&self, r: u16) -> Option<Rect> {
        let res = self.croquis.restricciones[r as usize];
        if !res.tipo.es_cota() {
            return None;
        }
        let t = self.texto_cota(&res.tipo);
        let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32 + 8;
        let (x, y) = self.a_pantalla(res.pos);
        Some(Rect::new(x as i32 - w / 2, y as i32 - 10, w as u32, 20))
    }

    fn texto_cota(&self, t: &Tipo) -> TextoFijo<32> {
        let v = t.valor().unwrap_or(Q64::CERO);
        let mut s: TextoFijo<32> = TextoFijo::vacio();
        match t {
            Tipo::Radio { .. } => s.agregar("R"),
            Tipo::Diametro { .. } => s.agregar("Ø"),
            _ => {}
        }
        s.agregar(texto_q(v, 2).como_str());
        if matches!(t, Tipo::Angulo { .. }) {
            s.agregar("°");
        }
        s
    }

    /// Lo que hay bajo el ratón (cota, punto o figura).
    fn bajo(&self, x: i32, y: i32) -> Option<Sel> {
        let c = &*self.croquis;
        for r in c.vivas_restricciones() {
            if self.caja_cota(r).is_some_and(|b| b.contains(Point2D::new(x, y))) {
                return Some(Sel::Restriccion(r));
            }
        }
        let q = self.a_mm(x, y);
        let tol = self.px_mm(ENGANCHE_PX - 2);
        if let Some(p) = c.punto_cercano(q, tol) {
            if p != self.origen || c.usos_punto(p) > 0 {
                return Some(Sel::Punto(p));
            }
        }
        c.entidad_cercana(q, tol).map(Sel::Entidad)
    }

    // ── Dibujo de figuras ────────────────────────────────────────────

    fn capa_actual(&mut self) -> u8 {
        self.croquis.agregar_capa(CAPAS[self.capa]).unwrap_or(0)
    }

    /// Línea de `a` a `b` (con las restricciones inferidas). `largo`: cota.
    fn crear_linea(&mut self, a: Enganche, b: Enganche, largo: Option<Q64>) -> Option<u16> {
        let capa = self.capa_actual();
        let alineado = b.alineado;
        let escala = self.escala;
        let ok = self.intentar(
            |c| {
                let pa = match a.punto { Some(p) => p, None => match c.agregar_punto(a.pos) { Some(p) => p, None => return false } };
                let pb = match b.punto { Some(p) => p, None => match c.agregar_punto(b.pos) { Some(p) => p, None => return false } };
                if pa == pb {
                    return false;
                }
                let Some(l) = c.agregar_linea(pa, pb, capa) else { return false };
                for (p, e) in [(pa, a), (pb, b)] {
                    if let (None, Some(ent)) = (e.punto, e.sobre) {
                        c.agregar_restriccion(Tipo::EnEntidad { p, e: ent }, Punto2::ORIGEN);
                    }
                }
                let (pa_pos, pb_pos) = (c.p(pa), c.p(pb));
                match alineado {
                    1 => {
                        c.agregar_restriccion(Tipo::Horizontal { a: pa, b: pb }, Punto2::ORIGEN);
                    }
                    2 => {
                        c.agregar_restriccion(Tipo::Vertical { a: pa, b: pb }, Punto2::ORIGEN);
                    }
                    _ => {}
                }
                if let Some(v) = largo {
                    let n = (pb_pos - pa_pos).normalizar().izquierda();
                    let off = Q64::de_entero(18).dividir(escala).unwrap_or(Q64::UNO);
                    c.agregar_restriccion(Tipo::Distancia { a: pa, b: pb, v }, punto_medio(pa_pos, pb_pos) + n.escalar(off));
                }
                let _ = l;
                true
            },
            "Esa línea choca con las restricciones que ya hay.",
        );
        if !ok {
            return None;
        }
        // El extremo final (para seguir encadenando).
        let ultima = (0..self.croquis.n_entidades as u16).rev().find(|&e| matches!(self.croquis.forma(e), Forma::Linea { .. }))?;
        self.croquis.extremos(ultima).map(|(_, b)| b)
    }

    fn crear_rectangulo(&mut self, a: Enganche, b: Punto2, medidas: Option<(Q64, Q64)>) -> bool {
        let capa = self.capa_actual();
        let escala = self.escala;
        self.intentar(
            |c| {
                let p0 = match a.punto { Some(p) => p, None => match c.agregar_punto(a.pos) { Some(p) => p, None => return false } };
                let o = c.p(p0);
                if b.x == o.x || b.y == o.y {
                    return false;
                }
                let (Some(p1), Some(p2), Some(p3)) = (c.agregar_punto(Punto2::new(b.x, o.y)), c.agregar_punto(b), c.agregar_punto(Punto2::new(o.x, b.y))) else { return false };
                let p = [p0, p1, p2, p3];
                for i in 0..4 {
                    if c.agregar_linea(p[i], p[(i + 1) % 4], capa).is_none() {
                        return false;
                    }
                }
                c.agregar_restriccion(Tipo::Horizontal { a: p0, b: p1 }, Punto2::ORIGEN);
                c.agregar_restriccion(Tipo::Horizontal { a: p3, b: p2 }, Punto2::ORIGEN);
                c.agregar_restriccion(Tipo::Vertical { a: p1, b: p2 }, Punto2::ORIGEN);
                c.agregar_restriccion(Tipo::Vertical { a: p0, b: p3 }, Punto2::ORIGEN);
                if let (None, Some(ent)) = (a.punto, a.sobre) {
                    c.agregar_restriccion(Tipo::EnEntidad { p: p0, e: ent }, Punto2::ORIGEN);
                }
                if let Some((w, h)) = medidas {
                    let off = Q64::de_entero(20).dividir(escala).unwrap_or(Q64::UNO);
                    let abajo = if b.y > o.y { -off } else { off };
                    let izq = if b.x > o.x { -off } else { off };
                    c.agregar_restriccion(Tipo::DistanciaH { a: p0, b: p1, v: w, signo: signo_de(b.x - o.x) }, Punto2::new(punto_medio(o, b).x, o.y + abajo));
                    c.agregar_restriccion(Tipo::DistanciaV { a: p0, b: p3, v: h, signo: signo_de(b.y - o.y) }, Punto2::new(o.x + izq, punto_medio(o, b).y));
                }
                true
            },
            "Ese rectángulo choca con las restricciones que ya hay.",
        )
    }

    fn crear_circulo(&mut self, centro: Enganche, r: Q64, diametro: bool) -> bool {
        if r <= Q64::CERO {
            return false;
        }
        let capa = self.capa_actual();
        self.intentar(
            |c| {
                let pc = match centro.punto { Some(p) => p, None => match c.agregar_punto(centro.pos) { Some(p) => p, None => return false } };
                let Some(k) = c.agregar_circulo(pc, r, capa) else { return false };
                if let (None, Some(ent)) = (centro.punto, centro.sobre) {
                    c.agregar_restriccion(Tipo::EnEntidad { p: pc, e: ent }, Punto2::ORIGEN);
                }
                if diametro {
                    let pos = c.p(pc).polar(r + r.mul(Q64::de_fraccion(1, 2)), Q64::PI_4);
                    c.agregar_restriccion(Tipo::Diametro { e: k, v: r + r }, pos);
                }
                true
            },
            "Ese círculo choca con las restricciones que ya hay.",
        )
    }

    fn crear_arco(&mut self, centro: Enganche, ini: Enganche, fin: Punto2, radio: Option<Q64>) -> bool {
        let capa = self.capa_actual();
        self.intentar(
            |c| {
                let pc = match centro.punto { Some(p) => p, None => match c.agregar_punto(centro.pos) { Some(p) => p, None => return false } };
                let cc = c.p(pc);
                let pa = match ini.punto { Some(p) => p, None => match c.agregar_punto(ini.pos) { Some(p) => p, None => return false } };
                let r = c.p(pa).distancia(&cc);
                if r == Q64::CERO {
                    return false;
                }
                // El final, sobre la circunferencia.
                let Some(pb) = c.agregar_punto(cc.polar(r, (fin - cc).angulo())) else { return false };
                let Some(arco) = c.agregar_arco(pc, pa, pb, capa) else { return false };
                if let Some(v) = radio {
                    let pos = cc.polar(r.mul(Q64::de_fraccion(1, 2)), (c.p(pa) - cc).angulo() + Q64::de_fraccion(1, 4));
                    c.agregar_restriccion(Tipo::Radio { e: arco, v }, pos);
                }
                true
            },
            "Ese arco choca con las restricciones que ya hay.",
        )
    }

    fn crear_punto(&mut self, e: Enganche) -> bool {
        let capa = self.capa_actual();
        self.intentar(
            |c| {
                let p = match e.punto { Some(p) => p, None => match c.agregar_punto(e.pos) { Some(p) => p, None => return false } };
                if c.vivos_entidades().any(|x| c.forma(x) == (Forma::Punto { p })) {
                    return false;
                }
                if c.agregar_punto_suelto(p, capa).is_none() {
                    return false;
                }
                if let (None, Some(ent)) = (e.punto, e.sobre) {
                    c.agregar_restriccion(Tipo::EnEntidad { p, e: ent }, Punto2::ORIGEN);
                }
                true
            },
            "Ese punto choca con las restricciones que ya hay.",
        )
    }

    /// Clic de una herramienta de dibujo.
    fn clic_herramienta(&mut self, e: Enganche) {
        let i = self.n_pasos;
        match (self.herramienta, i) {
            (Herramienta::Punto, _) => {
                self.crear_punto(e);
            }
            (Herramienta::Linea, 0) | (Herramienta::Rectangulo, 0) | (Herramienta::Circulo, 0) | (Herramienta::Arco, 0 | 1) => {
                self.pasos[i] = e;
                self.n_pasos += 1;
            }
            (Herramienta::Linea, _) => {
                let a = self.pasos[i - 1];
                if let Some(fin) = self.crear_linea(a, e, None) {
                    // Encadenar desde el final (el punto ya existe).
                    self.pasos[0] = Enganche { pos: self.croquis.p(fin), punto: Some(fin), sobre: None, alineado: 0 };
                    self.n_pasos = 1;
                }
            }
            (Herramienta::Rectangulo, _) => {
                if self.crear_rectangulo(self.pasos[0], e.pos, None) {
                    self.n_pasos = 0;
                }
            }
            (Herramienta::Circulo, _) => {
                let c = self.pasos[0];
                if self.crear_circulo(c, c.pos.distancia(&e.pos), false) {
                    self.n_pasos = 0;
                }
            }
            (Herramienta::Arco, _) => {
                if self.crear_arco(self.pasos[0], self.pasos[1], e.pos, None) {
                    self.n_pasos = 0;
                }
            }
            (Herramienta::Recortar, _) => {
                let q = self.a_mm(self.raton.x, self.raton.y);
                let Some(ent) = self.croquis.entidad_cercana(q, self.px_mm(ENGANCHE_PX - 2)) else {
                    self.avisar("Clic sobre la figura que querés recortar.", true);
                    return;
                };
                let mut fallo = None;
                self.intentar(
                    |c| match croquis::edicion::recortar(c, ent, q) {
                        Ok(()) => true,
                        Err(e) => {
                            fallo = Some(e);
                            false
                        }
                    },
                    "Ese recorte deja restricciones que no se pueden cumplir.",
                );
                if let Some(e) = fallo {
                    let mut t: TextoFijo<160> = TextoFijo::vacio();
                    let _ = write!(t, "No se pudo recortar: {e}.");
                    self.avisar(t.como_str(), true);
                }
                self.n_sel = 0;
            }
            (Herramienta::Texto, _) => {
                self.pasos[0] = e;
                self.n_pasos = 1;
                self.abrir_texto(Entrada::Texto, "", self.altura_texto);
            }
            (Herramienta::Mover | Herramienta::Copiar | Herramienta::Espejo, 0) | (Herramienta::Rotar, 0 | 1) => {
                self.pasos[i] = e;
                self.n_pasos += 1;
            }
            (Herramienta::Mover | Herramienta::Copiar | Herramienta::Rotar | Herramienta::Espejo, _) => {
                let Some(t) = self.transformacion_en_curso(e.pos) else { return };
                let copiar = matches!(self.herramienta, Herramienta::Copiar | Herramienta::Espejo);
                if self.transformar(t, copiar) {
                    if self.herramienta == Herramienta::Copiar {
                        // Sigue copiando desde el mismo punto base.
                    } else {
                        self.herramienta = Herramienta::Seleccionar;
                        self.n_pasos = 0;
                    }
                }
            }
            (Herramienta::MatrizCircular, _) => {
                self.pasos[0] = e;
                self.n_pasos = 1;
                self.entrada = Entrada::MatrizCirc;
                let t = self.matriz_circ;
                self.proponer(t.como_str());
                self.campos.enfocar(Some(TEXTO));
            }
            (Herramienta::Paralela | Herramienta::Perpendicular | Herramienta::MasCercana, 0) => {
                if let Some(ent) = self.figura_bajo_raton(self.herramienta == Herramienta::Paralela) {
                    self.ref_entidad = ent;
                    self.pasos[0] = e;
                    self.n_pasos = 1;
                }
            }
            (Herramienta::Paralela, _) => {
                self.crear_paralela(self.ref_entidad, e);
            }
            (Herramienta::Perpendicular, _) => {
                self.crear_perpendicular(self.ref_entidad, e);
            }
            (Herramienta::MasCercana, _) => {
                if let Some(otra) = self.figura_bajo_raton(false) {
                    if self.crear_mas_cercana(self.ref_entidad, otra) {
                        self.n_pasos = 0;
                    }
                }
            }
            (Herramienta::Seleccionar, _) => {}
        }
    }

    // ── Líneas especiales ───────────────────────────────────────────

    /// La figura bajo el ratón: una línea (`solo_lineas`) o una línea, un círculo o un arco.
    /// Si no hay, lo dice.
    fn figura_bajo_raton(&mut self, solo_lineas: bool) -> Option<u16> {
        let q = self.a_mm(self.raton.x, self.raton.y);
        let ent = self.croquis.entidad_cercana(q, self.px_mm(ENGANCHE_PX - 2)).filter(|&e| match self.croquis.forma(e) {
            Forma::Linea { .. } => true,
            Forma::Circulo { .. } | Forma::Arco { .. } => !solo_lineas,
            _ => false,
        });
        if ent.is_none() {
            self.avisar(if solo_lineas { "Clic sobre una línea." } else { "Clic sobre una línea, un círculo o un arco." }, true);
        } else {
            // Un aviso de un clic anterior ya no vale: vuelve la indicación del paso.
            self.aviso = TextoFijo::vacio();
        }
        ent
    }

    /// La figura `e` del croquis con sus medidas (las líneas especiales hacen la cuenta con ella).
    fn figura(&self, e: u16) -> Option<lineas::Figura> {
        let c = &*self.croquis;
        Some(match c.forma(e) {
            Forma::Linea { a, b } => lineas::Figura::Segmento(c.p(a), c.p(b)),
            Forma::Circulo { c: pc, r } => lineas::Figura::Circulo(c.p(pc), r),
            Forma::Arco { c: pc, a, b } => {
                let centro = c.p(pc);
                let desde = (c.p(a) - centro).angulo();
                let barrido = croquis::angulo_positivo((c.p(b) - centro).angulo() - desde);
                lineas::Figura::Arco { c: centro, r: c.p(a).distancia(&centro), desde, barrido: if barrido == Q64::CERO { Q64::TAU } else { barrido } }
            }
            _ => return None,
        })
    }

    /// El extremo de la figura `e` que está en `pos` (para no duplicar el punto).
    fn extremo_en(&self, e: u16, pos: Punto2) -> Option<u16> {
        let (a, b) = self.croquis.extremos(e)?;
        [a, b].into_iter().find(|&p| self.croquis.p(p).cerca(&pos, Q64::de_fraccion(1, 1_000_000)))
    }

    /// La paralela a la línea `r` que pasa por el punto de `e`, atada a `r`.
    fn crear_paralela(&mut self, r: u16, e: Enganche) -> bool {
        let Some(lineas::Figura::Segmento(a, b)) = self.figura(r) else { return false };
        let Some((pa_pos, pb_pos)) = lineas::paralela(a, b, e.pos) else { return false };
        if pa_pos.cerca(&a, Q64::de_fraccion(1, 1_000_000)) {
            self.avisar("La paralela caería sobre la misma línea: clic a un costado.", true);
            return false;
        }
        let capa = self.capa_actual();
        self.intentar(
            |c| {
                let (Some(pa), Some(pb)) = (c.agregar_punto(pa_pos), c.agregar_punto(pb_pos)) else { return false };
                let Some(l) = c.agregar_linea(pa, pb, capa) else { return false };
                c.agregar_restriccion(Tipo::Paralelo { e1: r, e2: l }, Punto2::ORIGEN);
                if let Some(q) = e.punto {
                    c.agregar_restriccion(Tipo::EnEntidad { p: q, e: l }, Punto2::ORIGEN);
                }
                true
            },
            "Esa paralela choca con las restricciones que ya hay.",
        )
    }

    /// La perpendicular desde el punto de `e` a la figura `r` (a una línea, o por el centro a un
    /// círculo o un arco), atada a `r`.
    fn crear_perpendicular(&mut self, r: u16, e: Enganche) -> bool {
        let Some(f) = self.figura(r) else { return false };
        let Some(pie) = lineas::perpendicular(f, e.pos) else {
            self.avisar("Desde el centro no hay una sola perpendicular: clic en otro lado.", true);
            return false;
        };
        if pie.cerca(&e.pos, Q64::de_fraccion(1, 1_000_000)) {
            self.avisar("El punto está sobre la figura: clic afuera de ella.", true);
            return false;
        }
        let capa = self.capa_actual();
        let forma = self.croquis.forma(r);
        self.intentar(
            |c| {
                let pa = match e.punto { Some(p) => p, None => match c.agregar_punto(e.pos) { Some(p) => p, None => return false } };
                let Some(pb) = c.agregar_punto(pie) else { return false };
                let Some(l) = c.agregar_linea(pa, pb, capa) else { return false };
                c.agregar_restriccion(Tipo::EnEntidad { p: pb, e: r }, Punto2::ORIGEN);
                match forma {
                    Forma::Circulo { c: pc, .. } | Forma::Arco { c: pc, .. } => c.agregar_restriccion(Tipo::EnEntidad { p: pc, e: l }, Punto2::ORIGEN),
                    _ => c.agregar_restriccion(Tipo::Perpendicular { e1: r, e2: l }, Punto2::ORIGEN),
                };
                if let (None, Some(s)) = (e.punto, e.sobre) {
                    c.agregar_restriccion(Tipo::EnEntidad { p: pa, e: s }, Punto2::ORIGEN);
                }
                true
            },
            "Esa perpendicular choca con las restricciones que ya hay.",
        )
    }

    /// La línea más corta entre las figuras `r1` y `r2`; sus extremos quedan sobre ellas.
    fn crear_mas_cercana(&mut self, r1: u16, r2: u16) -> bool {
        if r1 == r2 {
            self.avisar("Elegí dos figuras distintas.", true);
            return false;
        }
        let (Some(f1), Some(f2)) = (self.figura(r1), self.figura(r2)) else { return false };
        let Some((p1, p2)) = lineas::mas_cercana(f1, f2) else {
            self.avisar("Esas figuras se tocan (o tienen el mismo centro): no hay una línea más cercana.", true);
            return false;
        };
        let (x1, x2) = (self.extremo_en(r1, p1), self.extremo_en(r2, p2));
        let capa = self.capa_actual();
        self.intentar(
            |c| {
                let mut punto = |existente: Option<u16>, pos: Punto2, ent: u16| -> Option<u16> {
                    match existente {
                        Some(p) => Some(p),
                        None => {
                            let p = c.agregar_punto(pos)?;
                            c.agregar_restriccion(Tipo::EnEntidad { p, e: ent }, Punto2::ORIGEN);
                            Some(p)
                        }
                    }
                };
                let (Some(a), Some(b)) = (punto(x1, p1, r1), punto(x2, p2, r2)) else { return false };
                c.agregar_linea(a, b, capa).is_some()
            },
            "Esa línea choca con las restricciones que ya hay.",
        )
    }

    fn abrir_texto(&mut self, entrada: Entrada, contenido: &str, altura: Q64) {
        self.entrada = entrada;
        self.proponer(contenido);
        self.campos.enfocar(Some(TEXTO));
        self.campos.poner(ALTURA, texto_q(altura, 2).como_str());
        self.campos.desenfocar(ALTURA);
    }

    /// Pone (o cambia) el texto con el contenido y la altura de los campos.
    fn aplicar_texto(&mut self, entrada: Entrada) -> bool {
        let contenido: TextoFijo<96> = TextoFijo::de(self.campos.campo(TEXTO).texto().trim());
        let Some(altura) = Q64::leer(self.campos.campo(ALTURA).texto().trim().replace_coma().como_bytes()).filter(|a| *a > Q64::CERO) else {
            self.avisar("La altura tiene que ser un número mayor que cero.", true);
            return false;
        };
        if contenido.esta_vacio() {
            self.avisar("El texto está vacío.", true);
            return false;
        }
        self.altura_texto = altura;
        let capa = self.capa_actual();
        let ancla = self.pasos[0];
        let t = contenido.como_str();
        let ok = match entrada {
            Entrada::Texto => self.intentar(
                |c| {
                    let p = match ancla.punto { Some(p) => p, None => match c.agregar_punto(ancla.pos) { Some(p) => p, None => return false } };
                    if let (None, Some(ent)) = (ancla.punto, ancla.sobre) {
                        c.agregar_restriccion(Tipo::EnEntidad { p, e: ent }, Punto2::ORIGEN);
                    }
                    c.agregar_texto(p, t, altura, capa).is_some()
                },
                "",
            ),
            Entrada::EditarTexto(e) => self.intentar(
                |c| match c.texto_mut(e) {
                    Some(x) => {
                        x.fijar(t);
                        x.altura = altura;
                        true
                    }
                    None => false,
                },
                "",
            ),
            _ => false,
        };
        if ok {
            self.n_pasos = 0;
        } else if self.aviso.esta_vacio() {
            self.avisar("No entran más textos en el diseño.", true);
        }
        ok
    }

    /// Figuras elegidas.
    fn figuras_sel(&self, out: &mut [u16; SELECCION_MAX]) -> usize {
        let mut n = 0;
        for s in self.seleccion() {
            if let Sel::Entidad(e) = *s {
                out[n] = e;
                n += 1;
            }
        }
        n
    }

    /// Transforma (o copia transformado) lo elegido.
    pub fn transformar(&mut self, t: Transformacion, copiar: bool) -> bool {
        let mut sel = [0u16; SELECCION_MAX];
        let n = self.figuras_sel(&mut sel);
        if n == 0 {
            self.avisar("Elegí primero las figuras (clic, Mayús+clic o una ventana).", true);
            return false;
        }
        let mut fallo = None;
        let ok = self.intentar(
            |c| match tr::transformar(c, &sel[..n], t, copiar) {
                Ok(_) => true,
                Err(e) => {
                    fallo = Some(e);
                    false
                }
            },
            "Lo elegido está atado a otras figuras y no puede quedar ahí (soltá esas restricciones o usá Copiar).",
        );
        if let Some(e) = fallo {
            let mut x: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(x, "No se pudo: {e}.");
            self.avisar(x.como_str(), true);
        }
        ok
    }

    /// Matriz rectangular de lo elegido (contando el original).
    pub fn matriz_rectangular(&mut self, columnas: u32, filas: u32, dx: Q64, dy: Q64) -> bool {
        let mut sel = [0u16; SELECCION_MAX];
        let n = self.figuras_sel(&mut sel);
        if n == 0 || columnas == 0 || filas == 0 || columnas * filas < 2 || columnas * filas > 1000 {
            self.avisar("Hace falta lo elegido y al menos 2 elementos (columnas × filas, hasta 1000).", true);
            return false;
        }
        let mut fallo = None;
        let ok = self.intentar(
            |c| match tr::matriz_rectangular(c, &sel[..n], columnas, filas, dx, dy) {
                Ok(_) => true,
                Err(e) => {
                    fallo = Some(e);
                    false
                }
            },
            "",
        );
        if let Some(e) = fallo {
            let mut x: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(x, "No se pudo hacer la matriz: {e}.");
            self.avisar(x.como_str(), true);
        }
        ok
    }

    /// Matriz circular de lo elegido alrededor de `centro` (contando el original).
    pub fn matriz_circular(&mut self, centro: Punto2, cantidad: u32, angulo: Q64) -> bool {
        let mut sel = [0u16; SELECCION_MAX];
        let n = self.figuras_sel(&mut sel);
        if n == 0 || !(2..=360).contains(&cantidad) {
            self.avisar("Hace falta lo elegido y una cantidad entre 2 y 360.", true);
            return false;
        }
        let mut fallo = None;
        let ok = self.intentar(
            |c| match tr::matriz_circular(c, &sel[..n], centro, cantidad, angulo) {
                Ok(_) => true,
                Err(e) => {
                    fallo = Some(e);
                    false
                }
            },
            "",
        );
        if let Some(e) = fallo {
            let mut x: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(x, "No se pudo hacer la matriz: {e}.");
            self.avisar(x.como_str(), true);
        }
        ok
    }

    /// La transformación que se está armando con la herramienta (para la
    /// vista previa y el clic final), con el cursor en `q`.
    fn transformacion_en_curso(&self, q: Punto2) -> Option<Transformacion> {
        match (self.herramienta, self.n_pasos) {
            (Herramienta::Mover | Herramienta::Copiar, 1) => Some(Transformacion::Traslacion(q - self.pasos[0].pos)),
            (Herramienta::Rotar, 2) => {
                let c = self.pasos[0].pos;
                let angulo = (q - c).angulo() - (self.pasos[1].pos - c).angulo();
                Some(Transformacion::Rotacion { centro: c, angulo })
            }
            (Herramienta::Espejo, 1) if q != self.pasos[0].pos => Some(Transformacion::Espejo { a: self.pasos[0].pos, b: q }),
            _ => None,
        }
    }

    /// Esquinas a empalmar según la selección: los puntos elegidos, o el
    /// punto que comparten dos líneas elegidas.
    fn esquinas_sel(&self, out: &mut [u16; SELECCION_MAX]) -> usize {
        let c = &*self.croquis;
        let (e, ne) = self.entidades_sel();
        let (_, np) = self.puntos_sel();
        if np == 0 && ne == 2 {
            if let (Some((a1, b1)), Some((a2, b2))) = (c.extremos(e[0]), c.extremos(e[1])) {
                if let Some(p) = [a1, b1].into_iter().find(|&x| x == a2 || x == b2) {
                    out[0] = p;
                    return 1;
                }
            }
            return 0;
        }
        if ne > 0 {
            return 0;
        }
        let mut n = 0;
        for s in self.seleccion() {
            if let Sel::Punto(p) = *s {
                out[n] = p;
                n += 1;
            }
        }
        n
    }

    /// Empalma las esquinas elegidas con radio `r` (todas o ninguna).
    pub fn empalmar(&mut self, r: Q64) -> bool {
        self.esquinas(false, r)
    }

    /// Chaflán de distancia `d` en las esquinas elegidas (todas o ninguna).
    pub fn chaflan(&mut self, d: Q64) -> bool {
        self.esquinas(true, d)
    }

    /// Copia equidistante de las figuras elegidas a distancia `d` (positivo:
    /// hacia afuera o a la izquierda; negativo: hacia adentro).
    pub fn equidistancia(&mut self, d: Q64) -> bool {
        let (_, ne) = self.entidades_sel();
        let mut sel = [0u16; SELECCION_MAX];
        let mut n = 0;
        for s in self.seleccion() {
            if let Sel::Entidad(e) = *s {
                sel[n] = e;
                n += 1;
            }
        }
        if ne == 0 || n != self.n_sel {
            self.avisar(requisito(Accion::Equidistancia), true);
            return false;
        }
        if d == Q64::CERO {
            self.avisar("La distancia no puede ser cero.", true);
            return false;
        }
        self.distancia_equidistancia = d;
        let mut fallo = None;
        let ok = self.intentar(
            |c| match croquis::edicion::equidistancia(c, &sel[..n], d) {
                Ok(_) => true,
                Err(e) => {
                    fallo = Some(e);
                    false
                }
            },
            "La copia no se puede atar a las figuras originales.",
        );
        if let Some(e) = fallo {
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(t, "No se pudo hacer la equidistancia: {e}.");
            self.avisar(t.como_str(), true);
        }
        if ok {
            self.n_sel = 0;
        }
        ok
    }

    fn esquinas(&mut self, chaflan: bool, v: Q64) -> bool {
        let mut esquinas = [0u16; SELECCION_MAX];
        let n = self.esquinas_sel(&mut esquinas);
        if n == 0 {
            self.avisar(requisito(if chaflan { Accion::Chaflan } else { Accion::Empalme }), true);
            return false;
        }
        if v <= Q64::CERO {
            self.avisar("La medida tiene que ser mayor que cero.", true);
            return false;
        }
        if chaflan {
            self.distancia_chaflan = v;
        } else {
            self.radio_empalme = v;
        }
        let mut fallo = None;
        let ok = self.intentar(
            |c| {
                for &p in &esquinas[..n] {
                    let r = if chaflan { croquis::edicion::chaflan(c, p, v) } else { croquis::edicion::empalmar(c, p, v) };
                    if let Err(e) = r {
                        fallo = Some(e);
                        return false;
                    }
                }
                true
            },
            "Con esa medida las restricciones no se pueden cumplir.",
        );
        if let Some(e) = fallo {
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(t, "No se pudo {}: {e}.", if chaflan { "hacer el chaflán" } else { "empalmar" });
            self.avisar(t.como_str(), true);
        }
        if ok {
            self.n_sel = 0;
        }
        ok
    }

    /// Medida escrita para la herramienta en curso.
    fn medida_herramienta(&mut self, texto: &str) -> bool {
        let Some((v, n)) = leer_medidas(texto) else {
            self.avisar("No es una medida válida.", true);
            return false;
        };
        let con_signo = self.herramienta.usa_seleccion();
        if n == 0 || (!con_signo && (v[0] <= Q64::CERO || (n == 2 && v[1] <= Q64::CERO))) {
            self.avisar("La medida tiene que ser mayor que cero.", true);
            return false;
        }
        let cursor = self.cursor.pos;
        match (self.herramienta, self.n_pasos) {
            (Herramienta::Linea, k) if k >= 1 && n == 1 => {
                let a = self.pasos[k - 1];
                let dir = direccion_a(a.pos, cursor);
                let b = Enganche { pos: a.pos + dir.escalar(v[0]), punto: None, sobre: None, alineado: self.cursor.alineado };
                if let Some(fin) = self.crear_linea(a, b, Some(v[0])) {
                    self.pasos[0] = Enganche { pos: self.croquis.p(fin), punto: Some(fin), sobre: None, alineado: 0 };
                    self.n_pasos = 1;
                    return true;
                }
                false
            }
            (Herramienta::Rectangulo, 1) => {
                let o = self.pasos[0].pos;
                let (w, h) = if n == 2 { (v[0], v[1]) } else { (v[0], v[0]) };
                let sx = if cursor.x < o.x { -w } else { w };
                let sy = if cursor.y < o.y { -h } else { h };
                if self.crear_rectangulo(self.pasos[0], Punto2::new(o.x + sx, o.y + sy), Some((w, h))) {
                    self.n_pasos = 0;
                    return true;
                }
                false
            }
            (Herramienta::Circulo, 1) if n == 1 => {
                if self.crear_circulo(self.pasos[0], v[0].mul(Q64::MEDIO), true) {
                    self.n_pasos = 0;
                    return true;
                }
                false
            }
            (Herramienta::Arco, 1) if n == 1 => {
                // Radio: el inicio va en la dirección del cursor.
                let c = self.pasos[0].pos;
                let dir = direccion_a(c, cursor);
                self.pasos[1] = Enganche { pos: c + dir.escalar(v[0]), punto: None, sobre: None, alineado: 0 };
                self.n_pasos = 2;
                self.avisar("Radio fijado: clic en el punto final del arco.", false);
                true
            }
            (Herramienta::Mover | Herramienta::Copiar, 1) => {
                let d = if n == 2 { Punto2::new(v[0], v[1]) } else { Punto2::new(v[0], Q64::CERO) };
                let copiar = self.herramienta == Herramienta::Copiar;
                if self.transformar(Transformacion::Traslacion(d), copiar) && !copiar {
                    self.herramienta = Herramienta::Seleccionar;
                    self.n_pasos = 0;
                }
                true
            }
            (Herramienta::Rotar, 1 | 2) if n == 1 => {
                let angulo = v[0].mul_div(Q64::PI, Q64::de_entero(180));
                if self.transformar(Transformacion::Rotacion { centro: self.pasos[0].pos, angulo }, false) {
                    self.herramienta = Herramienta::Seleccionar;
                    self.n_pasos = 0;
                }
                true
            }
            _ => {
                self.avisar("Esta herramienta no usa una medida ahora.", true);
                false
            }
        }
    }

    // ── Restricciones sobre la selección ─────────────────────────────

    fn puntos_sel(&self) -> ([u16; 4], usize) {
        let mut v = [0u16; 4];
        let mut n = 0;
        for s in self.seleccion() {
            if let Sel::Punto(p) = *s {
                if n < 4 {
                    v[n] = p;
                }
                n += 1;
            }
        }
        (v, n)
    }

    fn entidades_sel(&self) -> ([u16; 4], usize) {
        let mut v = [0u16; 4];
        let mut n = 0;
        for s in self.seleccion() {
            if let Sel::Entidad(e) = *s {
                if n < 4 {
                    v[n] = e;
                }
                n += 1;
            }
        }
        (v, n)
    }

    fn es_linea(&self, e: u16) -> bool {
        matches!(self.croquis.forma(e), Forma::Linea { .. })
    }

    fn es_curva(&self, e: u16) -> bool {
        matches!(self.croquis.forma(e), Forma::Circulo { .. } | Forma::Arco { .. })
    }

    /// Posición para el texto de una cota nueva.
    fn pos_cota(&self, base: Punto2) -> Punto2 {
        base + Punto2::new(Q64::CERO, self.px_mm(22))
    }

    /// Ejecuta una acción del panel (o su tecla).
    pub fn accion(&mut self, a: Accion) {
        self.esperando_contorno = None;
        if self.bloque.is_some() {
            let maquina = matches!(a, Accion::Extruir | Accion::CortarExtrusion | Accion::Relieve);
            if maquina && !self.es_sketch(self.hoja) {
                self.avisar("Primero un sketch: elegí Sketch y hacé clic en una cara del material.", true);
                return;
            }
            if self.vista3d && !maquina {
                match a {
                    Accion::Herr(Herramienta::Seleccionar) => self.esperando_cara = EsperaCara::Nada,
                    // Dibujar desde el bloque: primero en qué cara.
                    Accion::Herr(h) if !h.usa_seleccion() => self.pedir_cara(Some(h)),
                    Accion::CapaAnterior | Accion::CapaSiguiente => {}
                    _ => {
                        self.avisar("Eso se hace adentro de un sketch: clic en el sketch del árbol.", true);
                        return;
                    }
                }
                if matches!(a, Accion::Herr(_)) {
                    return;
                }
            }
            if maquina && self.vista3d {
                self.n_sel = 0;
                self.fijar_3d(false);
            }
        }
        if matches!(a, Accion::Extruir | Accion::CortarExtrusion) && self.entidades_sel().1 == 0 && !self.preparar_extrusion(a) {
            return;
        }
        let (p, np) = self.puntos_sel();
        let (e, ne) = self.entidades_sel();
        let solo = |np2: usize, ne2: usize| np == np2 && ne == ne2;
        let c = &*self.croquis;
        let nueva: Option<(Tipo, Punto2)> = match a {
            Accion::Herr(h) => {
                // El texto va a GRABADO; al dejar la herramienta vuelve la capa de antes.
                if h.usa_seleccion() && self.figuras_sel(&mut [0u16; SELECCION_MAX]) == 0 {
                    self.avisar("Elegí primero las figuras (clic, Mayús+clic o una ventana).", true);
                    return;
                }
                if h != Herramienta::Seleccionar {
                    self.fijar_3d(false);
                }
                if h == Herramienta::Texto && self.herramienta != Herramienta::Texto {
                    self.capa_previa = self.capa;
                    self.capa = CAPAS.iter().position(|&x| x == "GRABADO").unwrap_or(self.capa);
                } else if h != Herramienta::Texto && self.herramienta == Herramienta::Texto {
                    self.capa = self.capa_previa;
                }
                self.herramienta = h;
                self.n_pasos = 0;
                self.entrada = Entrada::Nada;
                self.campos.desenfocar(TEXTO);
                self.proponer("");
                if h != Herramienta::Seleccionar && !h.usa_seleccion() {
                    self.n_sel = 0;
                }
                self.aviso = TextoFijo::vacio();
                return;
            }
            Accion::Horizontal | Accion::Vertical => {
                let par = if solo(0, 1) && self.es_linea(e[0]) { c.extremos(e[0]) } else if solo(2, 0) { Some((p[0], p[1])) } else { None };
                par.map(|(x, y)| (if a == Accion::Horizontal { Tipo::Horizontal { a: x, b: y } } else { Tipo::Vertical { a: x, b: y } }, Punto2::ORIGEN))
            }
            Accion::Paralelo | Accion::Perpendicular if solo(0, 2) && self.es_linea(e[0]) && self.es_linea(e[1]) => Some((
                if a == Accion::Paralelo { Tipo::Paralelo { e1: e[0], e2: e[1] } } else { Tipo::Perpendicular { e1: e[0], e2: e[1] } },
                Punto2::ORIGEN,
            )),
            Accion::Igual if solo(0, 2) && (self.es_linea(e[0]) == self.es_linea(e[1])) => Some((Tipo::Igual { e1: e[0], e2: e[1] }, Punto2::ORIGEN)),
            Accion::Tangente if solo(0, 2) && (self.es_curva(e[0]) || self.es_curva(e[1])) => {
                Some((Tipo::Tangente { e1: e[0], e2: e[1], signo: signo_tangente(c, e[0], e[1]) }, Punto2::ORIGEN))
            }
            Accion::Concentrico if solo(0, 2) && self.es_curva(e[0]) && self.es_curva(e[1]) => Some((Tipo::Concentrico { e1: e[0], e2: e[1] }, Punto2::ORIGEN)),
            Accion::Coincidente if solo(2, 0) => {
                let (x, y) = if p[1] == self.origen { (p[1], p[0]) } else { (p[0], p[1]) };
                self.intentar(
                    |c| {
                        c.fusionar(x, y);
                        true
                    },
                    "Esos puntos no pueden coincidir sin violar otras restricciones.",
                );
                self.n_sel = 0;
                return;
            }
            Accion::Coincidente if solo(1, 1) => Some((Tipo::EnEntidad { p: p[0], e: e[0] }, Punto2::ORIGEN)),
            Accion::PuntoMedio if solo(1, 1) && (self.es_linea(e[0]) || matches!(c.forma(e[0]), Forma::Arco { .. })) => {
                Some((Tipo::PuntoMedio { p: p[0], e: e[0] }, Punto2::ORIGEN))
            }
            Accion::Simetrico if solo(2, 1) && self.es_linea(e[0]) => Some((Tipo::Simetrico { p: p[0], q: p[1], e: e[0] }, Punto2::ORIGEN)),
            Accion::Fijar if np > 0 && ne == 0 => {
                let fijar = !(0..np.min(4)).all(|i| c.puntos[p[i] as usize].fijo);
                let sel: [Sel; SELECCION_MAX] = self.seleccion;
                let n = self.n_sel;
                self.intentar(
                    |c| {
                        for s in &sel[..n] {
                            if let Sel::Punto(q) = *s {
                                c.puntos[q as usize].fijo = fijar;
                            }
                        }
                        true
                    },
                    "Ese punto no puede quedar fijo donde está.",
                );
                return;
            }
            Accion::Cota => {
                let pm = |x: u16, y: u16| punto_medio(c.p(x), c.p(y));
                if solo(0, 1) && self.es_linea(e[0]) {
                    let (x, y) = c.extremos(e[0]).unwrap_or((0, 0));
                    Some((Tipo::Distancia { a: x, b: y, v: c.p(x).distancia(&c.p(y)) }, self.pos_cota(pm(x, y))))
                } else if solo(2, 0) {
                    Some((Tipo::Distancia { a: p[0], b: p[1], v: c.p(p[0]).distancia(&c.p(p[1])) }, self.pos_cota(pm(p[0], p[1]))))
                } else if solo(0, 1) && matches!(c.forma(e[0]), Forma::Circulo { .. }) {
                    let cc = c.p(c.centro(e[0]).unwrap_or(0));
                    let r = c.radio(e[0]);
                    Some((Tipo::Diametro { e: e[0], v: r + r }, cc.polar(r + self.px_mm(24), Q64::PI_4)))
                } else if solo(0, 1) && matches!(c.forma(e[0]), Forma::Arco { .. }) {
                    let cc = c.p(c.centro(e[0]).unwrap_or(0));
                    let r = c.radio(e[0]);
                    let (ini, barrido) = c.angulos_arco(e[0]).unwrap_or((Q64::CERO, Q64::CERO));
                    Some((Tipo::Radio { e: e[0], v: r }, cc.polar(r.mul(Q64::de_fraccion(2, 3)), ini + barrido.mul(Q64::MEDIO))))
                } else if solo(1, 1) && self.es_linea(e[0]) {
                    let (x, y) = c.extremos(e[0]).unwrap_or((0, 0));
                    let u = (c.p(y) - c.p(x)).normalizar();
                    let d = u.cruz(&(c.p(p[0]) - c.p(x)));
                    let pie = croquis::proyectar_recta(c.p(p[0]), c.p(x), c.p(y));
                    Some((Tipo::DistanciaPuntoLinea { p: p[0], e: e[0], v: d.abs(), signo: signo_de(d) }, self.pos_cota(punto_medio(pie, c.p(p[0])))))
                } else if let Some((l, k)) = (solo(0, 2) && self.es_curva(e[0]) != self.es_curva(e[1]) && (self.es_linea(e[0]) || self.es_linea(e[1])))
                    .then(|| if self.es_linea(e[0]) { (e[0], e[1]) } else { (e[1], e[0]) })
                {
                    // De la línea (una arista de la cara, por ejemplo) al centro del círculo o arco.
                    let pc = c.centro(k).unwrap_or(0);
                    let (x, y) = c.extremos(l).unwrap_or((0, 0));
                    let u = (c.p(y) - c.p(x)).normalizar();
                    let d = u.cruz(&(c.p(pc) - c.p(x)));
                    let pie = croquis::proyectar_recta(c.p(pc), c.p(x), c.p(y));
                    Some((Tipo::DistanciaPuntoLinea { p: pc, e: l, v: d.abs(), signo: signo_de(d) }, self.pos_cota(punto_medio(pie, c.p(pc)))))
                } else if solo(0, 2) && self.es_linea(e[0]) && self.es_linea(e[1]) {
                    let d = |x: u16| c.extremos(x).map(|(a, b)| c.p(b) - c.p(a)).unwrap_or(Punto2::ORIGEN);
                    let v = Q64::atan2(d(e[0]).cruz(&d(e[1])), d(e[0]).punto(&d(e[1])));
                    let (a1, _) = c.extremos(e[0]).unwrap_or((0, 0));
                    Some((Tipo::Angulo { e1: e[0], e2: e[1], v }, self.pos_cota(c.p(a1))))
                } else {
                    None
                }
            }
            Accion::CotaH | Accion::CotaV => {
                // Un círculo o un arco se ubica por su centro: solo, desde el cero de la pieza (la
                // esquina); con un punto elegido, desde ese punto.
                let redondo = |x: u16| matches!(c.forma(x), Forma::Circulo { .. } | Forma::Arco { .. });
                let par = if solo(0, 1) && self.es_linea(e[0]) {
                    c.extremos(e[0])
                } else if solo(2, 0) {
                    Some((p[0], p[1]))
                } else if solo(0, 1) && redondo(e[0]) {
                    c.centro(e[0]).map(|k| (self.origen, k))
                } else if solo(1, 1) && redondo(e[0]) {
                    c.centro(e[0]).map(|k| (p[0], k))
                } else if solo(0, 2) && redondo(e[0]) != redondo(e[1]) && (self.es_linea(e[0]) || self.es_linea(e[1])) {
                    // Desde una línea (una arista de la cara): la horizontal mide desde una
                    // vertical y la vertical desde una horizontal.
                    let (l, k) = if self.es_linea(e[0]) { (e[0], e[1]) } else { (e[1], e[0]) };
                    c.extremos(l).zip(c.centro(k)).map(|((x, _), k)| (x, k))
                } else {
                    None
                };
                par.map(|(x, y)| {
                    let (px, py) = (c.p(x), c.p(y));
                    if a == Accion::CotaH {
                        let d = py.x - px.x;
                        (Tipo::DistanciaH { a: x, b: y, v: d.abs(), signo: signo_de(d) }, Punto2::new(punto_medio(px, py).x, px.y.max(py.y) + self.px_mm(24)))
                    } else {
                        let d = py.y - px.y;
                        (Tipo::DistanciaV { a: x, b: y, v: d.abs(), signo: signo_de(d) }, Punto2::new(px.x.max(py.x) + self.px_mm(30), punto_medio(px, py).y))
                    }
                })
            }
            Accion::Construccion if ne > 0 => {
                let sel: [Sel; SELECCION_MAX] = self.seleccion;
                let n = self.n_sel;
                self.intentar(
                    |c| {
                        for s in &sel[..n] {
                            if let Sel::Entidad(x) = *s {
                                c.entidades[x as usize].construccion = !c.entidades[x as usize].construccion;
                            }
                        }
                        true
                    },
                    "",
                );
                return;
            }
            Accion::Borrar => {
                self.borrar_seleccion();
                return;
            }
            Accion::MatrizRectangular => {
                if self.figuras_sel(&mut [0u16; SELECCION_MAX]) == 0 {
                    self.avisar("Elegí primero las figuras (clic, Mayús+clic o una ventana).", true);
                } else {
                    self.entrada = Entrada::MatrizRect;
                    let t = self.matriz_rect;
                    self.proponer(t.como_str());
                    self.campos.enfocar(Some(TEXTO));
                    self.avisar("Matriz rectangular: «columnas filas dx dy» (contando el original) y Enter.", false);
                }
                return;
            }
            Accion::Extruir | Accion::CortarExtrusion => {
                let tipo = if a == Accion::Extruir { TipoExtrusion::Saliente } else { TipoExtrusion::Corte };
                let mut contornos = [0u16; SELECCION_MAX];
                match self.contornos_sel(&mut contornos) {
                    Some(n) if n > 0 => {
                        // Si ya tenía extrusión, se propone la suya.
                        let espesor = self.croquis.alturas_pieza().map(|(lo, hi)| hi - lo);
                        let (d, dir) = match self.croquis.extrusion_de(contornos[0]) {
                            // En un trabajo: hacia adentro, y de fábrica pasante.
                            Some(i) if self.bloque.is_some() => (self.hondo(self.hoja, i), Direccion::Negativa),
                            None if self.bloque.is_some() => (self.hasta_el_otro_lado(self.hoja), Direccion::Negativa),
                            Some(i) => (self.croquis.extrusiones[i].distancia, self.croquis.extrusiones[i].direccion),
                            // Un corte nuevo: pasante (el espesor de la pieza).
                            // En una cara: hacia adentro de la pieza, del espesor de lo de abajo.
                            None if tipo == TipoExtrusion::Corte && self.hoja >= 3 => (self.espesor_apoyo(self.hoja).unwrap_or(self.distancia_extrusion), Direccion::Negativa),
                            None if tipo == TipoExtrusion::Corte => (espesor.unwrap_or(self.distancia_extrusion), self.direccion_extrusion),
                            None if self.hoja >= 3 => (self.distancia_extrusion, Direccion::Positiva),
                            None => (self.distancia_extrusion, self.direccion_extrusion),
                        };
                        self.direccion_extrusion = dir;
                        self.fusionar = self.croquis.extrusion_de(contornos[0]).is_none_or(|k| !self.separada.es(self.hoja, k));
                        self.entrada = Entrada::Extrusion(tipo);
                        // La herramienta: la de su clase si ya era un maquinado.
                        self.herr_elegida = match self.croquis.extrusion_de(contornos[0]) {
                            Some(i) if self.bloque.is_some() => self.herr_clase(self.hoja, i),
                            _ => 0,
                        };
                        self.herr_tocada = false;
                        self.proponer(texto_q(d, 3).como_str());
                        self.campos.enfocar(Some(TEXTO));
                        self.aviso = TextoFijo::vacio();
                        if self.bloque.is_some() {
                            // Vista previa: el corte se ve en 3D mientras se escribe.
                            self.fijar_3d(true);
                        }
                    }
                    Some(_) => self.avisar(requisito(a), true),
                    None => self.avisar("Lo elegido no forma un contorno cerrado (sin ramas): no se puede extruir.", true),
                }
                return;
            }
            Accion::Relieve => {
                let mut contornos = [0u16; SELECCION_MAX];
                match self.contornos_sel(&mut contornos) {
                    Some(n) if n > 0 => {
                        // Si ya tenía relieve, se propone el suyo; si no, el último.
                        let r = self.croquis.relieve_de(contornos[0]).map_or(self.relieve_ultimo, |i| self.croquis.relieves[i]);
                        self.entrada = Entrada::Relieve;
                        self.proponer(tallado::texto(&r).como_str());
                        self.campos.enfocar(Some(TEXTO));
                        self.aviso = TextoFijo::vacio();
                    }
                    Some(_) => self.avisar(requisito(a), true),
                    None => self.avisar("Lo elegido no forma un contorno cerrado (sin ramas): no se puede levantar en relieve.", true),
                }
                return;
            }
            Accion::Equidistancia => {
                let (_, ne) = self.entidades_sel();
                if ne == 0 || ne != self.n_sel {
                    self.avisar(requisito(a), true);
                } else {
                    self.entrada = Entrada::Equidistancia;
                    self.proponer(texto_q(self.distancia_equidistancia, 3).como_str());
                    self.campos.enfocar(Some(TEXTO));
                    self.avisar("Distancia y Enter: positiva hacia afuera (o a la izquierda), negativa hacia adentro.", false);
                }
                return;
            }
            Accion::Empalme | Accion::Chaflan => {
                let mut esquinas = [0u16; SELECCION_MAX];
                if self.esquinas_sel(&mut esquinas) == 0 {
                    self.avisar(requisito(a), true);
                } else if a == Accion::Empalme {
                    self.entrada = Entrada::Empalme;
                    self.proponer(texto_q(self.radio_empalme, 3).como_str());
                    self.campos.enfocar(Some(TEXTO));
                    self.avisar("Radio del empalme y Enter.", false);
                } else {
                    self.entrada = Entrada::Chaflan;
                    self.proponer(texto_q(self.distancia_chaflan, 3).como_str());
                    self.campos.enfocar(Some(TEXTO));
                    self.avisar("Distancia del chaflán (desde la esquina, en cada lado) y Enter.", false);
                }
                return;
            }
            Accion::CapaAnterior | Accion::CapaSiguiente => {
                self.capa = if a == Accion::CapaSiguiente { (self.capa + 1) % CAPAS.len() } else { (self.capa + CAPAS.len() - 1) % CAPAS.len() };
                if ne > 0 {
                    let capa = self.capa_actual();
                    let sel: [Sel; SELECCION_MAX] = self.seleccion;
                    let n = self.n_sel;
                    self.intentar(
                        |c| {
                            for s in &sel[..n] {
                                if let Sel::Entidad(x) = *s {
                                    c.entidades[x as usize].capa = capa;
                                }
                            }
                            true
                        },
                        "",
                    );
                }
                return;
            }
            _ => None,
        };
        let Some((tipo, pos)) = nueva else {
            self.avisar(requisito(a), true);
            return;
        };
        let cota = tipo.es_cota();
        if self.intentar(|c| c.agregar_restriccion(tipo, pos).is_some(), "Esa restricción choca con las que ya hay (o sobra).") {
            self.aviso = TextoFijo::vacio();
            if cota {
                // Editar el valor enseguida.
                let r = (self.croquis.n_restricciones - 1) as u16;
                self.n_sel = 0;
                self.elegir(Sel::Restriccion(r), false);
                self.editar_cota(r);
            }
        }
    }

    fn borrar_seleccion(&mut self) {
        if self.n_sel == 0 {
            return;
        }
        if self.bloque.is_some() && !self.preparar_borrado() {
            return;
        }
        let sel: [Sel; SELECCION_MAX] = self.seleccion;
        let n = self.n_sel;
        let origen = self.origen;
        // Primero las restricciones (los números no cambian al borrar).
        self.intentar(
            |c| {
                for s in &sel[..n] {
                    match *s {
                        Sel::Restriccion(r) => c.quitar_restriccion(r),
                        Sel::Entidad(e) => c.borrar_entidad(e),
                        Sel::Punto(p) if p != origen => c.borrar_punto(p),
                        Sel::Punto(_) => {}
                    }
                }
                true
            },
            "",
        );
        self.n_sel = 0;
        self.sel_maquinado = None;
    }

    /// Pone en el campo de la medida un valor propuesto: la primera tecla que escribe lo
    /// reemplaza (vacío no hay nada que reemplazar).
    fn proponer(&mut self, t: &str) -> bool {
        self.reemplazar = !t.is_empty();
        self.campos.poner(TEXTO, t)
    }

    fn editar_cota(&mut self, r: u16) {
        let Some(v) = self.croquis.restricciones[r as usize].tipo.valor() else { return };
        self.entrada = Entrada::Cota(r);
        self.proponer(texto_q(v, 3).como_str());
        self.campos.enfocar(Some(TEXTO));
    }

    /// Fija el valor de la cota `r` y resuelve (si choca, vuelve atrás).
    pub fn fijar_cota(&mut self, r: u16, v: Q64) -> bool {
        if v <= Q64::CERO {
            self.avisar("La medida tiene que ser mayor que cero.", true);
            return false;
        }
        self.intentar(
            |c| {
                c.restricciones[r as usize].tipo.fijar_valor(v);
                true
            },
            "Con esa medida las restricciones no se pueden cumplir.",
        )
    }

    fn aplicar_entrada(&mut self) {
        if let e @ (Entrada::Texto | Entrada::EditarTexto(_)) = self.entrada {
            if self.aplicar_texto(e) {
                self.entrada = Entrada::Nada;
                self.campos.desenfocar(TEXTO);
                self.campos.desenfocar(ALTURA);
                self.proponer("");
            }
            return;
        }
        let t: TextoFijo<64> = TextoFijo::de(self.campos.campo(TEXTO).texto().trim());
        let entrada = self.entrada;
        if entrada == Entrada::Material {
            if self.aplicar_material() {
                self.entrada = Entrada::Nada;
                self.avisar("Listo el material. Ahora Sketch: clic en la cara que vas a trabajar.", false);
            }
            return;
        }
        self.entrada = Entrada::Nada;
        self.campos.desenfocar(TEXTO);
        self.proponer("");
        match entrada {
            Entrada::Bisel(chaflan) => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                _ if !self.sel3d[..self.n_sel3d].iter().any(|s| matches!(s, Sel3::Arista(..))) => {
                    // Sigue abierto: falta elegir.
                    self.entrada = entrada;
                    self.proponer(t.como_str());
                    self.campos.enfocar(Some(TEXTO));
                    self.avisar("Hacé clic en las aristas que querés redondear y después Enter.", true);
                }
                Some(m) if m > Q64::CERO => self.aplicar_bisel(m, chaflan),
                _ => self.avisar("La medida tiene que ser un número mayor que cero.", true),
            },
            Entrada::Combinar => {
                let (principal, otros) = self.combinar;
                self.agregar_operacion(OpCuerpo::Combinar { tipo: self.tipo_combinar, principal, otros });
            }
            Entrada::Dividir => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(d) => {
                    let distancia = Self::w_a_mundo(self.plano_dividir, d);
                    self.agregar_operacion(OpCuerpo::Dividir { plano: self.plano_dividir, distancia });
                }
                None => self.avisar("No es una medida válida.", true),
            },
            Entrada::Densidad => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(d) if d > Q64::CERO => self.densidad = d,
                _ => {
                    self.avisar("La densidad tiene que ser un número mayor que cero (g/mm³).", true);
                    self.entrada = Entrada::Densidad;
                    self.proponer(t.como_str());
                    self.campos.enfocar(Some(TEXTO));
                }
            },
            Entrada::Cota(r) => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(v) => {
                    self.fijar_cota(r, v);
                }
                None => self.avisar("No es una medida válida.", true),
            },
            Entrada::Herramienta => {
                self.medida_herramienta(t.como_str());
            }
            Entrada::Extrusion(tipo) => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(d) => {
                    let dir = self.direccion_extrusion;
                    let mut contornos = [0u16; SELECCION_MAX];
                    let nc = self.contornos_sel(&mut contornos).unwrap_or(0);
                    // (La entrada ya se cerró: se mira el sketch.)
                    let con_herr = self.sketch_con_herramientas(self.hoja);
                    let hecho = self.extruir(tipo, dir, d);
                    if hecho && con_herr {
                        // Parte del mismo paso del corte.
                        self.aplicar_eleccion_herr(&contornos[..nc]);
                        self.guardar_pieza();
                    }
                    if hecho && self.bloque.is_none() {
                        // Fusionar o no (solo salientes).
                        for &semilla in &contornos[..nc] {
                            if let Some(k) = self.croquis.extrusion_de(semilla) {
                                self.separada.poner(self.hoja, k, tipo == TipoExtrusion::Saliente && !self.fusionar);
                            }
                        }
                        // Es parte del mismo paso de la extrusión.
                        self.guardar_pieza();
                    }
                }
                None => self.avisar("No es una medida válida.", true),
            },
            Entrada::Relieve => {
                self.aplicar_relieve(t.como_str());
            }
            Entrada::MatrizRect => {
                let mut v = [Q64::CERO; 4];
                let mut n = 0;
                for p in t.como_str().split(|c: char| c == ' ' || c == ';' || c == 'x' || c == 'X').filter(|p| !p.is_empty()) {
                    if n < 4 {
                        v[n] = Q64::leer(p.replace_coma().como_bytes()).unwrap_or(Q64::MIN);
                    }
                    n += 1;
                }
                if n != 4 || v.iter().any(|x| *x == Q64::MIN) || v[0] < Q64::UNO || v[1] < Q64::UNO {
                    self.avisar("Escribí «columnas filas dx dy», por ejemplo «4 3 25 20».", true);
                } else {
                    self.matriz_rect = TextoFijo::de(t.como_str());
                    if self.matriz_rectangular(v[0].redondear() as u32, v[1].redondear() as u32, v[2], v[3]) {
                        self.aviso = TextoFijo::vacio();
                    }
                }
            }
            Entrada::MatrizCirc => {
                let mut v = [Q64::CERO; 2];
                let mut n = 0;
                for p in t.como_str().split(|c: char| c == ' ' || c == ';').filter(|p| !p.is_empty()) {
                    if n < 2 {
                        v[n] = Q64::leer(p.replace_coma().como_bytes()).unwrap_or(Q64::MIN);
                    }
                    n += 1;
                }
                if n == 0 || n > 2 || v[..n].iter().any(|x| *x == Q64::MIN) {
                    self.avisar("Escribí «cantidad» o «cantidad ángulo», por ejemplo «6» o «4 90».", true);
                } else {
                    let angulo = if n == 2 { v[1].mul_div(Q64::PI, Q64::de_entero(180)) } else { Q64::TAU };
                    self.matriz_circ = TextoFijo::de(t.como_str());
                    let centro = self.pasos[0].pos;
                    if self.matriz_circular(centro, v[0].redondear().max(0) as u32, angulo) {
                        self.aviso = TextoFijo::vacio();
                        self.herramienta = Herramienta::Seleccionar;
                        self.n_pasos = 0;
                    }
                }
            }
            Entrada::Equidistancia => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(d) => {
                    if self.equidistancia(d) {
                        self.aviso = TextoFijo::vacio();
                    }
                }
                None => self.avisar("No es una medida válida.", true),
            },
            Entrada::Empalme | Entrada::Chaflan => match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                Some(v) => {
                    if self.esquinas(entrada == Entrada::Chaflan, v) {
                        self.aviso = TextoFijo::vacio();
                    }
                }
                None => self.avisar("No es una medida válida.", true),
            },
            Entrada::Texto | Entrada::EditarTexto(_) | Entrada::Material | Entrada::Nada => {}
        }
    }

    /// El área cerrada más chica que contiene `q`: una figura de su contorno
    /// (la semilla) y su polígono en `pol`. `None` si `q` no está en ninguna.
    fn area_en(&self, q: Punto2, pol: &mut [Punto2; MAX_POLIGONO]) -> Option<(u16, usize)> {
        let c = &*self.croquis;
        let mut visto = [false; MAX_ENTIDADES];
        let mut mejor: Option<(u16, Q64)> = None;
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        for e in c.vivos_entidades() {
            if visto[e as usize] {
                continue;
            }
            let Some(nt) = extrusion::contorno(c, e, &mut tramos) else { continue };
            for t in &tramos[..nt] {
                visto[t.e as usize] = true;
            }
            let np = extrusion::poligono(c, &tramos[..nt], pol);
            if np < 3 || !dentro_poligono(&pol[..np], q) {
                continue;
            }
            let a = extrusion::area(&pol[..np]).abs();
            if mejor.is_none_or(|(_, m)| a < m) {
                mejor = Some((e, a));
            }
        }
        let (e, _) = mejor?;
        let nt = extrusion::contorno(c, e, &mut tramos)?;
        Some((e, extrusion::poligono(c, &tramos[..nt], pol)))
    }

    /// Elige (o suma, con Mayús) el área cerrada que contiene `q`.
    pub fn elegir_area(&mut self, q: Punto2, sumar: bool) -> bool {
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let Some((e, _)) = self.area_en(q, &mut pol) else { return false };
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let Some(nt) = extrusion::contorno(&*self.croquis, e, &mut tramos) else { return false };
        if !sumar {
            self.n_sel = 0;
        }
        for t in &tramos[..nt] {
            if !self.esta_elegido(Sel::Entidad(t.e)) {
                self.elegir(Sel::Entidad(t.e), true);
            }
        }
        true
    }

    /// Elige con una ventana entre dos esquinas de pantalla: de izquierda a
    /// derecha, lo que queda adentro entero; de derecha a izquierda, lo que
    /// la toca.
    pub fn elegir_ventana(&mut self, desde: Point2D, hasta: Point2D, sumar: bool) {
        let (a, b) = (self.a_mm(desde.x, desde.y), self.a_mm(hasta.x, hasta.y));
        let (lo, hi) = (Punto2::new(a.x.min(b.x), a.y.min(b.y)), Punto2::new(a.x.max(b.x), a.y.max(b.y)));
        let entera = hasta.x >= desde.x;
        if !sumar {
            self.n_sel = 0;
        }
        let dentro = |q: Punto2| q.x >= lo.x && q.x <= hi.x && q.y >= lo.y && q.y <= hi.y;
        let c = &*self.croquis;
        let mut elegidas = [0u16; SELECCION_MAX];
        let mut n = 0;
        for e in c.vivos_entidades() {
            // Muestras de la figura (los segmentos, cada décimo).
            let (mut todas, mut alguna) = (true, false);
            c.trazos_de(e, |t| {
                let mut ver = |q: Punto2| {
                    if dentro(q) {
                        alguna = true;
                    } else {
                        todas = false;
                    }
                };
                match t {
                    Trazo::Linea { a, b } => {
                        for k in 0..=10 {
                            ver(a + (b - a).escalar(Q64::de_fraccion(k, 10)));
                        }
                    }
                    Trazo::Arco { c: cc, r, ang, barrido } => {
                        for k in 0..=24 {
                            ver(cc.polar(r, ang + barrido.mul(Q64::de_fraccion(k, 24))));
                        }
                    }
                    Trazo::Punto(q) => ver(q),
                }
            });
            if (entera && todas) || (!entera && alguna) {
                if n < SELECCION_MAX {
                    elegidas[n] = e;
                    n += 1;
                }
            }
        }
        for &e in &elegidas[..n] {
            if !self.esta_elegido(Sel::Entidad(e)) {
                self.elegir(Sel::Entidad(e), true);
            }
        }
    }

    /// Fantasma de lo elegido transformado (vista previa).
    fn dibujar_fantasma(&self, s: &Surface, t: Transformacion, color: Rgb, area: Rect) {
        let c = &*self.croquis;
        for sel in self.seleccion() {
            let Sel::Entidad(e) = *sel else { continue };
            c.trazos_de(e, |tz| {
                let seg = |a: Punto2, b: Punto2| self.linea(s, t.aplicar(a), t.aplicar(b), Some(LineStyle::Dashed { dash: 4, gap: 3 }), color, area);
                match tz {
                    Trazo::Linea { a, b } => seg(a, b),
                    Trazo::Arco { c: cc, r, ang, barrido } => {
                        let n = 32;
                        let mut ant = cc.polar(r, ang);
                        for k in 1..=n {
                            let q = cc.polar(r, ang + barrido.mul(Q64::de_fraccion(k, n)));
                            seg(ant, q);
                            ant = q;
                        }
                    }
                    Trazo::Punto(q) => seg(q, q),
                }
            });
        }
    }

    // ── Extrusiones y vista 3D ───────────────────────────────────────

    /// Recorre los contornos cerrados del croquis, una vez cada uno.
    fn cada_contorno(&self, mut f: impl FnMut(u16, &[TramoContorno]) -> bool) {
        let c = &*self.croquis;
        let mut visto = [false; MAX_ENTIDADES];
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        for e in c.vivos_entidades() {
            if visto[e as usize] {
                continue;
            }
            let Some(n) = extrusion::contorno(c, e, &mut tramos) else { continue };
            for t in &tramos[..n] {
                visto[t.e as usize] = true;
            }
            if !f(e, &tramos[..n]) {
                return;
            }
        }
    }

    fn hay_contorno(&self) -> bool {
        let mut hay = false;
        self.cada_contorno(|_, _| {
            hay = true;
            false
        });
        hay
    }

    /// Extruir sin figuras elegidas: toma el único contorno sin extruir o queda
    /// esperando el clic. `true` = ya hay qué extruir.
    fn preparar_extrusion(&mut self, a: Accion) -> bool {
        let (mut hay, mut libres, mut unico) = (false, 0u32, 0u16);
        self.cada_contorno(|e, tramos| {
            hay = true;
            if !tramos.iter().any(|t| self.croquis.extrusion_de(t.e).is_some()) {
                libres += 1;
                unico = e;
            }
            libres < 2
        });
        if !hay {
            self.avisar("No hay ningún contorno cerrado: dibujá un rectángulo, un círculo o líneas que cierren.", true);
            return false;
        }
        self.fijar_3d(false);
        self.herramienta = Herramienta::Seleccionar;
        self.n_pasos = 0;
        self.n_sel = 0;
        if libres == 1 {
            self.elegir(Sel::Entidad(unico), false);
            return true;
        }
        self.entrada = Entrada::Nada;
        self.campos.desenfocar(TEXTO);
        if self.bloque.is_some() {
            self.esperando_contorno = Some(if a == Accion::Extruir { TipoExtrusion::Saliente } else { TipoExtrusion::Corte });
            self.avisar("Hacé clic adentro del contorno cerrado que querés maquinar. Esc cancela.", false);
        } else if a == Accion::Extruir {
            self.esperando_contorno = Some(TipoExtrusion::Saliente);
            self.avisar("Extruir: hacé clic adentro del contorno cerrado que querés levantar. Esc cancela.", false);
        } else {
            self.esperando_contorno = Some(TipoExtrusion::Corte);
            self.avisar("Cortar: hacé clic adentro del contorno cerrado que querés cortar. Esc cancela.", false);
        }
        false
    }

    /// El clic que esperaba Extruir (o Cortar).
    fn seguir_extrusion(&mut self) {
        let Some(tipo) = self.esperando_contorno else { return };
        if self.entidades_sel().1 == 0 {
            return; // clic afuera: sigue esperando
        }
        if self.contornos_sel(&mut [0u16; SELECCION_MAX]).is_some_and(|n| n > 0) {
            self.accion(if tipo == TipoExtrusion::Corte { Accion::CortarExtrusion } else { Accion::Extruir });
        } else {
            self.n_sel = 0;
            self.avisar("Eso no cierra un contorno: hacé clic adentro de un área cerrada. Esc cancela.", true);
        }
    }

    /// Figuras elegidas, una por contorno cerrado (`None` si alguna no cierra).
    fn contornos_sel(&self, out: &mut [u16; SELECCION_MAX]) -> Option<usize> {
        let c = &*self.croquis;
        let mut n = 0;
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        for s in self.seleccion() {
            let Sel::Entidad(e) = *s else { continue };
            let k = extrusion::contorno(c, e, &mut tramos)?;
            // Uno por contorno.
            if !out[..n].iter().any(|&x| tramos[..k].iter().any(|t| t.e == x)) {
                out[n] = e;
                n += 1;
            }
        }
        Some(n)
    }

    /// Extruye (o corta) los contornos elegidos. Distancia cero quita la extrusión.
    /// Levanta los contornos elegidos con el relieve escrito en `t` (altura 0: lo quita).
    pub fn aplicar_relieve(&mut self, t: &str) -> bool {
        let mut contornos = [0u16; SELECCION_MAX];
        let n = match self.contornos_sel(&mut contornos) {
            Some(n) if n > 0 => n,
            Some(_) => {
                self.avisar(requisito(Accion::Relieve), true);
                return false;
            }
            None => {
                self.avisar("Lo elegido no forma un contorno cerrado (sin ramas): no se puede levantar en relieve.", true);
                return false;
            }
        };
        let base = self.croquis.relieve_de(contornos[0]).map_or(self.relieve_ultimo, |i| self.croquis.relieves[i]);
        let invertir = tallado::invertir(t);
        let r = match tallado::leer(t, base) {
            Ok(r) => r,
            Err(m) => {
                let mut x: TextoFijo<200> = TextoFijo::vacio();
                let _ = write!(x, "Relieve: {m}.");
                self.avisar(x.como_str(), true);
                // Se queda escribiendo, con lo que había.
                self.entrada = Entrada::Relieve;
                self.proponer(t);
                self.campos.enfocar(Some(TEXTO));
                return false;
            }
        };
        if r.forma == croquis::tallado::TipoForma::Imagen && self.croquis.imagen.ruta().is_empty() {
            self.avisar("Primero elegí la imagen del sketch: Tallado → Imagen.", true);
            return false;
        }
        // Un 0 solo lo quita; «0 plano» es un fondo (una forma de altura 0).
        let quitar = Q64::leer(t.trim().replace_coma().como_bytes()) == Some(Q64::CERO);
        let mut fallo = None;
        let ok = self.intentar(
            |c| {
                if let Some(v) = invertir {
                    c.imagen.invertir = v;
                }
                for &e in &contornos[..n] {
                    if quitar {
                        c.quitar_relieve(e);
                    } else if let Err(x) = c.poner_relieve(e, r) {
                        fallo = Some(x);
                        return false;
                    }
                }
                true
            },
            "",
        );
        if let Some(e) = fallo {
            let mut x: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(x, "No se pudo poner el relieve: {e}.");
            self.avisar(x.como_str(), true);
        }
        // El último relieve propone el próximo (el tallado en V y la imagen no: son otra cosa).
        if ok && r.altura > Q64::CERO && !matches!(r.forma, croquis::tallado::TipoForma::EnV | croquis::tallado::TipoForma::Imagen) {
            self.relieve_ultimo = r;
        }
        ok
    }

    /// La caja de los contornos cerrados elegidos (donde van los contornos de una imagen).
    pub fn caja_elegida(&self) -> Option<(Punto2, Punto2)> {
        let mut contornos = [0u16; SELECCION_MAX];
        let n = self.contornos_sel(&mut contornos)?;
        let c = &*self.croquis;
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let mut caja: Option<(Punto2, Punto2)> = None;
        for &e in &contornos[..n] {
            let k = extrusion::contorno(c, e, &mut tramos)?;
            let np = extrusion::poligono(c, &tramos[..k], &mut pol);
            for p in &pol[..np] {
                caja = Some(match caja {
                    None => (*p, *p),
                    Some((a, b)) => (Punto2::new(a.x.min(p.x), a.y.min(p.y)), Punto2::new(b.x.max(p.x), b.y.max(p.y))),
                });
            }
        }
        caja
    }

    /// Cuántas líneas más (con sus puntos) entran en el sketch.
    pub fn lugar_libre(&self) -> usize {
        let c = &*self.croquis;
        (MAX_ENTIDADES - c.n_entidades).min(croquis::MAX_PUNTOS - c.n_puntos)
    }

    /// Agrega como líneas cerradas, en la capa actual, las vueltas que da `f` (cada una a
    /// `agregar`, que dice si entró). Todo junto: se deshace de una vez. Si sale bien, avisa
    /// `aviso`.
    pub fn agregar_vueltas(&mut self, f: impl FnOnce(&mut dyn FnMut(&[Punto2]) -> bool) -> bool, aviso: &str) -> bool {
        let capa = self.capa_actual();
        let ok = self.intentar(
            |c| {
                f(&mut |v: &[Punto2]| {
                    let mut primero = None;
                    let mut anterior: Option<u16> = None;
                    for p in v {
                        let Some(k) = c.agregar_punto(*p) else { return false };
                        if let Some(a) = anterior {
                            if c.agregar_linea(a, k, capa).is_none() {
                                return false;
                            }
                        }
                        primero = primero.or(Some(k));
                        anterior = Some(k);
                    }
                    match (primero, anterior) {
                        (Some(a), Some(b)) if a != b => c.agregar_linea(b, a, capa).is_some(),
                        _ => false,
                    }
                })
            },
            "No se pudieron dibujar los contornos de la imagen.",
        );
        if ok {
            self.avisar(aviso, false);
        } else if self.aviso().is_empty() {
            self.avisar("No entraron los contornos de la imagen en el sketch.", true);
        }
        ok
    }

    /// ¿Se puede poner una imagen? (en un sketch, con contornos cerrados elegidos; si no, lo
    /// avisa).
    pub fn puede_poner_imagen(&mut self) -> bool {
        let mut contornos = [0u16; SELECCION_MAX];
        match self.contornos_sel(&mut contornos) {
            Some(n) if n > 0 && self.en_sketch() => true,
            None if self.en_sketch() => {
                self.avisar("Lo elegido no forma un contorno cerrado (sin ramas): no se le puede poner una imagen.", true);
                false
            }
            _ => {
                self.avisar("Elegí en el sketch el contorno cerrado (un rectángulo, un círculo…) donde va la imagen.", true);
                false
            }
        }
    }

    /// Pone la imagen de `ruta` en el sketch y levanta con ella los contornos elegidos (con la
    /// altura que tenían si ya eran «imagen»; si no, 3 mm sumados).
    pub fn poner_imagen(&mut self, ruta: &[u8], ancho: usize, alto: usize) -> bool {
        let mut contornos = [0u16; SELECCION_MAX];
        let n = match self.contornos_sel(&mut contornos) {
            Some(n) if n > 0 => n,
            _ => return self.puede_poner_imagen(),
        };
        let r = match self.croquis.relieve_de(contornos[0]).map(|i| self.croquis.relieves[i]) {
            Some(r) if r.forma == croquis::tallado::TipoForma::Imagen => r,
            _ => croquis::tallado::Relieve { forma: croquis::tallado::TipoForma::Imagen, mezcla: croquis::tallado::MezclaRelieve::Sumar, altura: Q64::de_entero(3), base: Q64::CERO, ..self.relieve_ultimo },
        };
        let mut fallo = None;
        let ok = self.intentar(
            |c| {
                if let Err(x) = c.imagen.fijar_ruta(ruta) {
                    fallo = Some(x);
                    return false;
                }
                for &e in &contornos[..n] {
                    if let Err(x) = c.poner_relieve(e, r) {
                        fallo = Some(x);
                        return false;
                    }
                }
                true
            },
            "",
        );
        let mut x: TextoFijo<240> = TextoFijo::vacio();
        match fallo {
            Some(e) => {
                let _ = write!(x, "No se pudo poner la imagen: {e}.");
            }
            None if ok => {
                let mut b = [0u8; 48];
                let _ = write!(x, "Imagen de {ancho} × {alto} píxeles con {} mm de alto (lo claro, arriba). Para cambiarla: Relieve, por ejemplo «5 imagen» o «imagen invertida».", r.altura.escribir_corto(3, &mut b));
            }
            None => {}
        }
        if !x.como_str().is_empty() {
            self.avisar(x.como_str(), fallo.is_some());
        }
        ok
    }

    pub fn extruir(&mut self, tipo: TipoExtrusion, direccion: Direccion, distancia: Q64) -> bool {
        if self.bloque.is_some() {
            return self.maquinar(tipo, distancia);
        }
        let mut contornos = [0u16; SELECCION_MAX];
        let n = match self.contornos_sel(&mut contornos) {
            Some(n) if n > 0 => n,
            Some(_) => {
                self.avisar(requisito(Accion::Extruir), true);
                return false;
            }
            None => {
                self.avisar("Lo elegido no forma un contorno cerrado (sin ramas): no se puede extruir.", true);
                return false;
            }
        };
        if distancia.es_negativo() {
            self.avisar("La distancia no puede ser negativa (la dirección se cambia con Tab).", true);
            return false;
        }
        let mut fallo = None;
        let ok = self.intentar(
            |c| {
                for &e in &contornos[..n] {
                    if distancia == Q64::CERO {
                        c.quitar_extrusion(e);
                    } else if let Err(x) = c.extruir(e, tipo, direccion, distancia) {
                        fallo = Some(x);
                        return false;
                    }
                }
                true
            },
            "",
        );
        if let Some(e) = fallo {
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(t, "No se pudo extruir: {e}.");
            self.avisar(t.como_str(), true);
        }
        if ok && distancia > Q64::CERO {
            if tipo == TipoExtrusion::Saliente {
                self.distancia_extrusion = distancia;
                self.direccion_extrusion = direccion;
            }
            self.n_sel = 0;
            self.fijar_3d(true);
        }
        ok
    }

    pub fn vista_3d(&self) -> bool {
        self.vista3d
    }

    /// Pasa a la vista 3D (encuadrando la pieza) o vuelve al croquis.
    pub fn fijar_3d(&mut self, si: bool) {
        // Con material solo se dibuja adentro de un sketch.
        let si = si || (self.bloque.is_some() && !self.es_sketch(self.hoja));
        if !si {
            self.esperando_cara = EsperaCara::Nada;
        }
        if si {
            self.esperando_contorno = None;
        }
        if si && !self.vista3d {
            self.camara.isometrica();
            self.nombre_vista = "Isométrica";
            let caja = self.caja3d();
            self.camara.encuadrar(caja, self.util());
        }
        self.vista3d = si;
        self.orbita = None;
        self.pulsado3d = None;
        if !si {
            self.n_sel3d = 0;
            self.hover3d = None;
            self.info3d = TextoFijo::vacio();
        }
    }

    pub fn alternar_3d(&mut self) {
        self.fijar_3d(!self.vista3d);
    }

    /// Caja de la pieza: los dibujos de los tres planos y las alturas de
    /// sus extrusiones, en el mundo.
    fn caja3d(&self) -> Caja3 {
        if let Some(b) = self.bloque {
            return Caja3::new(Punto3::ORIGEN, Punto3::new(b.largo, b.ancho, b.espesor));
        }
        let mut caja = Caja3::VACIA;
        for h in 0..self.n_hojas {
            let c = self.croquis_de_hoja(h);
            let sp = self.soporte(h);
            let Some((lo, hi)) = c.caja() else { continue };
            let (mut zl, mut zh) = (Q64::CERO, Q64::CERO);
            for i in 0..c.n_extrusiones {
                if c.extrusion_valida(i) {
                    let (a, b) = c.rango_extrusion(i);
                    zl = zl.min(a);
                    zh = zh.max(b);
                }
            }
            for (q, w) in [(lo, zl), (hi, zh), (Punto2::new(lo.x, hi.y), zl), (Punto2::new(hi.x, lo.y), zh)] {
                caja = caja.incluir(sp.mundo(q, w));
            }
        }
        if caja.es_vacia() {
            caja = Caja3::new(Punto3::ORIGEN, Punto3::new(Q64::de_entero(100), Q64::de_entero(100), Q64::CERO));
        }
        caja
    }

    /// Muestra la pieza en 3D con la orientación que deja `orientar`, encuadrada.
    pub fn ver_3d(&mut self, nombre: &'static str, orientar: fn(&mut Camara)) {
        if self.vista3d {
            self.vista_previa = Some((self.camara, self.nombre_vista));
        }
        self.vista3d = true;
        self.orbita = None;
        orientar(&mut self.camara);
        let caja = self.caja3d();
        self.camara.encuadrar(caja, self.util());
        self.nombre_vista = nombre;
    }

    /// El nombre de la vista estándar en que se está («Arriba», «Isométrica»…).
    pub fn nombre_vista(&self) -> &'static str {
        self.nombre_vista
    }

    /// Vuelve a la vista de antes (Alt+P). `false` si no hay.
    pub fn vista_anterior(&mut self) -> bool {
        let Some((c, n)) = self.vista_previa.take() else { return false };
        self.vista_previa = Some((self.camara, self.nombre_vista));
        self.camara = c;
        self.nombre_vista = n;
        self.vista3d = true;
        self.orbita = None;
        true
    }

    /// Aleja la vista por `f` (< 1) alrededor de su centro: F2 = ½, Alt+F2 = 0,8.
    pub fn alejar(&mut self, f: Q64) {
        if self.vista3d {
            self.camara.escala = (self.camara.escala * f).clamp(Q64::de_fraccion(1, 10_000), Q64::de_entero(100_000));
        } else {
            self.escala = self.escala.mul(f).clamp(Q64::de_fraccion(1, 100), Q64::de_entero(400));
        }
    }

    /// F1: la próxima ventana que se marque en el lienzo lo llena.
    pub fn empezar_zoom_ventana(&mut self) {
        self.ventana.empezar();
    }

    /// ¿Se está esperando la ventana de zoom (F1)?
    pub fn esperando_ventana(&self) -> bool {
        self.ventana.activo()
    }

    /// Acerca (`pasos` > 0) o aleja alrededor del centro del lienzo (RePág / AvPág).
    pub fn zoom_centro(&mut self, pasos: i32) {
        let util = self.util();
        let c = util.centro();
        if self.vista3d {
            self.camara.zoom(pasos, c, util);
        } else {
            self.zoom(pasos, c);
        }
    }

    /// El lienzo sin el panel (para las pruebas).
    #[cfg(test)]
    pub fn lienzo_util(&self) -> Rect {
        self.util()
    }

    /// F9: ejes del mundo de lado a lado sí/no.
    pub fn alternar_ejes(&mut self) {
        self.ejes_largos = !self.ejes_largos;
    }

    pub fn ejes_largos(&self) -> bool {
        self.ejes_largos
    }

    /// Alt+F9: gnomones sí/no.
    pub fn alternar_gnomones(&mut self) {
        self.gnomones = !self.gnomones;
    }

    pub fn gnomones(&self) -> bool {
        self.gnomones
    }

    /// La ventana `a`–`b` (pantalla) llena el lienzo. `false` si es muy chica.
    fn zoom_ventana(&mut self, a: Point2D, b: Point2D) -> bool {
        let util = self.util();
        if self.vista3d {
            return self.camara.zoom_ventana(a, b, util);
        }
        let (w, h) = ((a.x - b.x).abs() as i64, (a.y - b.y).abs() as i64);
        if w < VENTANA_MIN as i64 || h < VENTANA_MIN as i64 {
            return false;
        }
        self.centro = self.a_mm(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2);
        let f = Q64::de_fraccion(util.w as i64, w).min(Q64::de_fraccion(util.h as i64, h));
        self.escala = self.escala.mul(f).clamp(Q64::de_fraccion(1, 100), Q64::de_entero(400));
        true
    }

    /// El punto del mundo bajo el ratón: en el sketch, sobre su hoja; en 3D,
    /// donde el rayo corta el plano de arriba (z = 0). `None` fuera del lienzo.
    pub fn cursor_mundo(&self) -> Option<Punto3> {
        if !self.sobre_lienzo {
            return None;
        }
        if !self.vista3d {
            return Some(self.soporte(self.hoja).mundo(self.cursor.pos, Q64::CERO));
        }
        let p = self.camara.punto_en(self.raton, self.util());
        let (_, _, h) = self.camara.ejes();
        // Vista de canto (el rayo corre paralelo a z = 0): el punto a la profundidad del objetivo.
        match (-p.z).dividir(h.z) {
            Some(t) if h.z != Q64::CERO => Some(p + h.escalar(t)),
            _ => Some(p),
        }
    }

    /// Para la barra de estado: X Y Z del cursor, planos y estilo de vista.
    pub fn estado_vista(&self, t: &mut TextoFijo<200>) {
        if let Some(c) = self.cursor_mundo() {
            let v = |q| texto_q(q, 3);
            let _ = write!(t, "X {}  Y {}  Z {}      ", v(c.x).como_str(), v(c.y).como_str(), v(c.z).como_str());
        }
        let sp = self.soporte(self.hoja);
        let z = (sp.o - Punto3::ORIGEN).punto(&sp.w);
        if self.hoja < 3 {
            let _ = write!(t, "Plano constr. {}", self.plano().nombre());
        } else {
            let _ = write!(t, "Plano constr. {}", self.nombre_hoja(self.hoja).como_str());
        }
        // Tres ejes: la herramienta siempre baja por Z del mundo.
        let _ = write!(t, "   Plano herr. Arriba   Cero Arriba   Z {}", texto_q(z, 3).como_str());
        if self.vista3d {
            let estilo = match self.estilo {
                EstiloVista::Solido => "Sólido",
                EstiloVista::Transparente => "Transparente",
                EstiloVista::Alambre => "Alambre",
            };
            let _ = write!(t, "   {estilo}");
        }
    }

    /// Borra lo elegido, con Supr o F5.
    pub fn borrar_elegido(&mut self) -> bool {
        self.tecla(codigo::SUPRIMIR)
    }

    /// Sombreado ↔ alambre (Alt+S).
    pub fn alternar_sombreado(&mut self) {
        let e = if self.vista3d && self.estilo != EstiloVista::Alambre { EstiloVista::Alambre } else { EstiloVista::Solido };
        self.fijar_estilo(e);
    }

    /// Translucidez sí/no (Ctrl+T).
    pub fn alternar_translucidez(&mut self) {
        let e = if self.vista3d && self.estilo == EstiloVista::Transparente { EstiloVista::Solido } else { EstiloVista::Transparente };
        self.fijar_estilo(e);
    }

    /// Encuadra lo que se ve: la pieza en 3D o el croquis en 2D.
    pub fn encuadrar_vista(&mut self) {
        if self.vista3d {
            let caja = self.caja3d();
            self.camara.encuadrar(caja, self.util());
        } else {
            self.encuadrar();
        }
    }

    /// Memoria para la vista sombreada (al menos ancho×alto del lienzo, cada una).
    pub fn fijar_lienzo3d(&mut self, color: &'a mut [u32], caras: &'a mut [u32]) {
        self.capa3d = color;
        self.caras3d = caras;
        self.clave3d = 0;
    }

    /// Cambia el estilo de la vista 3D (y pasa a 3D si estaba en el croquis).
    pub fn fijar_estilo(&mut self, e: EstiloVista) {
        self.estilo = e;
        self.fijar_3d(true);
    }

    /// Cuerpos ocultos (bit c = cuerpo c).
    fn mascara_ocultos(&self) -> u16 {
        self.apariencias.iter().enumerate().fold(0u16, |m, (c, a)| if a.oculto { m | (1 << c) } else { m })
    }

    /// Traza la vista sombreada si cambió la cámara, el área, la geometría
    /// (aviso del bus) o qué cuerpos se ven. Un cambio de color no retraza: la
    /// imagen guarda la luz de cada píxel y el color se pone al componer.
    fn preparar_3d(&mut self, area: Rect) {
        let n = area.w as usize * area.h as usize;
        if n == 0 || self.capa3d.len() < n || self.caras3d.len() < n {
            return;
        }
        let (n_cuerpos, origen) = {
            let (sol, origen) = self.solido_y_origen();
            (sol.cantidad_cuerpos(), origen)
        };
        // Moviendo la vista: uno de cada 3×3 píxeles.
        let paso = if self.orbita.is_some() { 3u64 } else { 1 };
        let ocultos = self.mascara_ocultos();
        let mut h = Fnv::nuevo();
        let c = self.camara;
        // Los 128 bits de cada número (con `as u64` se perdería la parte entera).
        for v in [c.objetivo.x, c.objetivo.y, c.objetivo.z, c.escala, c.orientacion.w, c.orientacion.x, c.orientacion.y, c.orientacion.z] {
            h.q64(v);
        }
        h.u64(((area.x as u64) << 48) ^ ((area.y as u64) << 32) ^ ((area.w as u64) << 16) ^ area.h as u64);
        h.u64(paso ^ ((ocultos as u64) << 8));
        h.u64(self.generacion.get());
        let clave = h.0;
        if clave == self.clave3d && self.area3d == area {
            return;
        }
        {
            // La vista se carga una vez por cuadro; después cada píxel la lee.
            self.solido_cache.borrow_mut().cargar_vista(render3d::direccion_rayos(&self.camara, None));
            let sol = self.solido_cache.borrow();
            let mut tr = render3d::Trazador::nuevo(&sol, &self.camara, area, [255, 255, 255]);
            tr.ocultos = ocultos;
            render3d::trazar_area(&tr, area, paso as usize, self.capa3d, self.caras3d);
        }
        if self.origen3d != origen {
            // Cambió la pieza: lo elegido ya no corresponde.
            self.n_sel3d = 0;
            self.hover3d = None;
        }
        self.origen3d = origen;
        self.n_cuerpos3d = n_cuerpos;
        self.clave3d = clave;
        self.area3d = area;
    }

    /// Cara de la pieza bajo el punto de pantalla (0 = ninguna), según la última vista sombreada.
    pub fn cara_en(&self, p: Point2D) -> u32 {
        let a = self.area3d;
        if !self.vista3d || !a.contains(p) {
            return 0;
        }
        let i = (p.y - a.y) as usize * a.w as usize + (p.x - a.x) as usize;
        self.caras3d.get(i).copied().unwrap_or(0)
    }

    /// Pone la imagen sombreada sobre el lienzo (con aristas donde cambia la cara).
    fn componer_3d(&self, s: &Surface, p: &Paleta) {
        let a = self.area3d;
        let (w, h) = (a.w as usize, a.h as usize);
        if w == 0 || self.caras3d.len() < w * h {
            return;
        }
        let arista = if p.oscura { Rgb::new(16, 20, 28) } else { Rgb::new(30, 34, 44) };
        let transparente = self.estilo == EstiloVista::Transparente;
        let alambre = self.estilo == EstiloVista::Alambre;
        let elegida = |s: Sel3| self.sel3d[..self.n_sel3d].contains(&s);
        let resaltar = |s: Sel3| if elegida(s) { 2 } else if self.hover3d == Some(s) { 1 } else { 0 };
        let hay_resaltado = self.n_sel3d > 0 || self.hover3d.is_some();
        let par = |a: u32, b: u32| Sel3::Arista(a.min(b), a.max(b));
        let color_sel = Rgb::new(255, 160, 40);
        // Color del cuerpo (su capa de apariencia) por la luz del píxel.
        let color_de = |i: usize, cara: u32| {
            let luz = (self.capa3d[i] & 0xFF) as u32;
            let base = self.apariencias[crate::masa::cuerpo_de_cara(cara)].color;
            Rgb::new((base[0] as u32 * luz / 255) as u8, (base[1] as u32 * luz / 255) as u8, (base[2] as u32 * luz / 255) as u8)
        };
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let cara = self.caras3d[i];
                let der = if x + 1 < w { self.caras3d[i + 1] } else { cara };
                let aba = if y + 1 < h { self.caras3d[i + w] } else { cara };
                let borde = der != cara || aba != cara;
                if cara == 0 && !borde {
                    continue;
                }
                let (px, py) = (a.x + x as i32, a.y + y as i32);
                if hay_resaltado {
                    // Arista elegida o bajo el puntero: gruesa, en naranja o celeste.
                    let r = [(der != cara).then(|| resaltar(par(cara, der))), (aba != cara).then(|| resaltar(par(cara, aba)))]
                        .into_iter()
                        .flatten()
                        .max()
                        .unwrap_or(0);
                    if r > 0 {
                        let c = if r == 2 { color_sel } else { p.acento };
                        s.set_pixel(px, py, c);
                        s.set_pixel(px + 1, py, c);
                        s.set_pixel(px, py + 1, c);
                        continue;
                    }
                }
                if alambre {
                    if cara != 0 && hay_resaltado {
                        match resaltar(Sel3::Cara(cara)) {
                            2 => s.blend_pixel(px, py, color_sel, 90),
                            1 => s.blend_pixel(px, py, p.acento, 70),
                            _ => {}
                        }
                    }
                    continue;
                }
                if transparente {
                    if cara != 0 {
                        s.blend_pixel(px, py, color_de(i, cara), 120);
                    }
                } else if borde {
                    s.set_pixel(px, py, arista);
                } else {
                    s.set_pixel(px, py, color_de(i, cara));
                }
                if cara != 0 && hay_resaltado {
                    match resaltar(Sel3::Cara(cara)) {
                        2 => s.blend_pixel(px, py, color_sel, 110),
                        1 => s.blend_pixel(px, py, p.acento, 80),
                        _ => {}
                    }
                }
                if cara != 0 && self.sel_cuerpos & (1 << crate::masa::cuerpo_de_cara(cara)) != 0 {
                    s.blend_pixel(px, py, color_sel, 80);
                }
            }
        }
    }

    /// Cara o arista bajo el punto de pantalla: la arista gana si hay un
    /// cambio de cara a menos de 3 px.
    fn elegible_3d(&self, p: Point2D) -> Option<Sel3> {
        let f0 = self.cara_en(p);
        let mut otra: Option<(i32, u32)> = None;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let f = self.cara_en(Point2D::new(p.x + dx, p.y + dy));
                let d = dx * dx + dy * dy;
                if f != f0 && d <= 9 && otra.is_none_or(|(od, _)| d < od) {
                    otra = Some((d, f));
                }
            }
        }
        match (f0, otra) {
            (_, Some((_, f))) => Some(Sel3::Arista(f0.min(f), f0.max(f))),
            (0, None) => None,
            (f, None) => Some(Sel3::Cara(f)),
        }
    }

    /// El punto de la pieza bajo `p` en la vista 3D (el primero que toca el
    /// rayo del píxel); si no toca nada, el de la profundidad del centro.
    fn pivote_en(&self, p: Point2D) -> Punto3 {
        let area = if self.area3d.w > 0 { self.area3d } else { self.util() };
        let delante = self.camara.punto_en(p, area);
        let t = {
            let sol = self.solido();
            let mut tr = render3d::Trazador::nuevo(&sol, &self.camara, area, [255, 255, 255]);
            tr.ocultos = self.mascara_ocultos();
            let mut rayo = render3d::Rayo::nuevo();
            let im = tr.trazar(render3d::centro_px(p.x as i64), render3d::centro_px(p.y as i64), &mut rayo);
            if im.cara == 0 {
                return delante;
            }
            im.t
        };
        // El rayo sale de `delante` + hacia·1e5 y va hacia −hacia (ver render3d::trazar).
        let (_, _, h) = self.camara.ejes();
        let k = Q64::de_entero(100_000) - t;
        delante + h.escalar(k)
    }

    /// Punto del plano superior (z = 0) en la pantalla de la vista 3D.
    pub fn punto_en_pantalla_3d(&self, q: Punto2) -> Point2D {
        let (x, y) = self.camara.proyectar(Plano::Superior.mundo(q, Q64::CERO), self.util());
        Point2D::new(x.clamp(-100_000, 100_000) as i32, y.clamp(-100_000, 100_000) as i32)
    }

    /// Punto del mundo en la pantalla de la vista 3D.
    pub fn punto_3d(&self, x: i64, y: i64, z: i64) -> Point2D {
        let (px, py) = self.camara.proyectar(Punto3::new(Q64::de_entero(x), Q64::de_entero(y), Q64::de_entero(z)), self.util());
        Point2D::new(px as i32, py as i32)
    }

    /// Como [`Self::punto_3d`], con decimales (para las pruebas).
    #[cfg(test)]
    pub fn punto_3d_f(&self, x: f64, y: f64, z: f64) -> Point2D {
        let q = |v: f64| Q64((v * 18_446_744_073_709_551_616.0) as i128);
        let (px, py) = self.camara.proyectar(Punto3::new(q(x), q(y), q(z)), self.util());
        Point2D::new(px as i32, py as i32)
    }

    /// Lo elegido en 3D.
    pub fn seleccion_3d(&self) -> &[Sel3] {
        &self.sel3d[..self.n_sel3d]
    }

    fn elegir_3d(&mut self, s: Option<Sel3>, sumar: bool, en: Point2D) {
        if !sumar {
            self.n_sel3d = 0;
        }
        if let Some(s) = s {
            if let Some(i) = self.sel3d[..self.n_sel3d].iter().position(|&x| x == s) {
                self.sel3d.copy_within(i + 1..self.n_sel3d, i);
                self.pos3d.copy_within(i + 1..self.n_sel3d, i);
                self.n_sel3d -= 1;
            } else if self.n_sel3d < SELECCION_3D {
                self.sel3d[self.n_sel3d] = s;
                self.pos3d[self.n_sel3d] = en;
                self.n_sel3d += 1;
            }
        }
        self.actualizar_info3d();
    }

    /// Plano y extrusión de una cara (`None` para el fondo).
    fn origen_cara(&self, cara: u32) -> Option<(usize, usize, u32)> {
        let i = crate::masa::prisma_de_cara(cara);
        if i == 0 || i > self.origen3d.len() {
            return None;
        }
        let (h, k) = self.origen3d[i - 1];
        Some((h as usize, k as usize, cara & 0xFFFF))
    }

    /// Nombre de una extrusión como en el árbol (Extruir1, Corte2…).
    fn nombre_extrusion(&self, hoja: usize, k: usize) -> TextoFijo<24> {
        let (mut ns, mut nc) = (0, 0);
        for q in 0..self.n_hojas {
            let c = self.croquis_de_hoja(q);
            if c.vivos_entidades().next().is_none() {
                continue;
            }
            for j in 0..c.n_extrusiones {
                if !c.extrusion_valida(j) {
                    continue;
                }
                let corte = c.extrusiones[j].tipo == TipoExtrusion::Corte;
                if corte { nc += 1 } else { ns += 1 }
                if q == hoja && j == k {
                    let mut t: TextoFijo<24> = TextoFijo::vacio();
                    let _ = if corte { write!(t, "Corte{}", nc) } else { write!(t, "Extruir{}", ns) };
                    return t;
                }
            }
        }
        TextoFijo::de("la pieza")
    }

    /// Largo de una figura del croquis (mm).
    fn largo_figura(c: &Croquis, e: u16) -> Option<Q64> {
        match c.forma(e) {
            Forma::Linea { a, b } => Some((c.p(b) - c.p(a)).longitud()),
            Forma::Circulo { .. } => Some(Q64::TAU * c.radio(e)),
            Forma::Arco { .. } => c.angulos_arco(e).map(|(_, b)| c.radio(e) * b.abs()),
            _ => None,
        }
    }

    /// Descripción de una cara o arista para la barra de estado.
    fn describir_en_trabajo(&self, s: Sel3) -> TextoFijo<120> {
        let mut t: TextoFijo<120> = TextoFijo::vacio();
        let f = match s {
            Sel3::Cara(f) => f,
            Sel3::Arista(a, b) => {
                t.agregar("Arista · ");
                a.max(b)
            }
        };
        if let Some((h, k, cara)) = self.origen_cara(f) {
            if h == HOJA_BLOQUE {
                t.agregar(trabajo::cara_del_bloque(cara).map_or("redondeo del material", trabajo::nombre_cara));
            } else {
                let parte = if cara < 2 { "Piso" } else if Self::es_lado(cara) { "Pared" } else { "Redondeo" };
                let _ = write!(t, "{} de {} (Sketch {})", parte, self.nombre_maquinado(h, k).como_str(), self.numero_sketch(h));
            }
        }
        t
    }

    fn describir_3d(&self, s: Sel3, en: Point2D) -> TextoFijo<120> {
        let mut t: TextoFijo<120> = TextoFijo::vacio();
        if self.bloque.is_some() {
            return self.describir_en_trabajo(s);
        }
        match s {
            Sel3::Cara(f) => {
                if let Some((pl, k, cara)) = self.origen_cara(f) {
                    let tipo = if cara < 2 { "Cara plana" } else if Self::es_lado(cara) { "Cara lateral" } else { "Superficie de redondeo" };
                    let _ = write!(t, "{} de {} ({})", tipo, self.nombre_extrusion(pl, k).como_str(), self.nombre_hoja(pl).como_str());
                    if self.n_cuerpos3d > 1 {
                        let _ = write!(t, " · Cuerpo{}", crate::masa::cuerpo_de_cara(f) + 1);
                    }
                }
            }
            Sel3::Arista(a, b) => {
                // El largo sale de la figura de la cara lateral (si la otra es una tapa o el fondo),
                // o de la altura del prisma (entre dos laterales del mismo).
                let lado = [a, b].into_iter().find(|&f| self.origen_cara(f).is_some_and(|(_, _, c)| Self::es_lado(c)));
                let otra = if lado == Some(a) { b } else { a };
                let mut largo = None;
                let mut de = TextoFijo::<24>::de("la pieza");
                if let Some(f) = lado {
                    let (pl, k, cara) = self.origen_cara(f).unwrap_or((0, 0, 0));
                    de = self.nombre_extrusion(pl, k);
                    let c = self.croquis_de_hoja(pl);
                    match self.origen_cara(otra) {
                        Some((pl2, k2, c2)) if Self::es_lado(c2) && pl2 == pl && k2 == k => {
                            let (w0, w1) = c.rango_extrusion(k);
                            largo = Some((w1 - w0).abs());
                        }
                        Some((_, _, c2)) if c2 >= 2 => {}
                        _ if cara >= crate::masa::CARA_BISEL => {}
                        _ => largo = Self::largo_figura(c, (cara - 2) as u16),
                    }
                } else if let Some((pl, k, cara)) = self.origen_cara(a.max(b)).filter(|o| o.2 < 2) {
                    // Contorno de una tapa: la figura del lado más cercano al clic.
                    de = self.nombre_extrusion(pl, k);
                    let (sol, _) = self.solido_y_origen();
                    let i = crate::masa::prisma_de_cara(a.max(b)) - 1;
                    let p = (render3d::centro_px(en.x as i64), render3d::centro_px(en.y as i64));
                    if let Some(g) = render3d::grupo_en_tapa(&sol, &self.camara, self.area3d, p.0, p.1, i, cara) {
                        largo = Self::largo_figura(self.croquis_de_hoja(pl), g);
                    }
                }
                match largo {
                    Some(l) => {
                        let _ = write!(t, "Arista de {}: {} mm", de.como_str(), texto_fijo(l, 2).como_str());
                    }
                    None => {
                        let _ = write!(t, "Arista de {}", de.como_str());
                    }
                }
            }
        }
        t
    }

    fn actualizar_info3d(&mut self) {
        self.info3d = match (self.hover3d, self.n_sel3d) {
            (Some(s), _) => self.describir_3d(s, self.pos_hover3d),
            (None, 1) => self.describir_3d(self.sel3d[0], self.pos3d[0]),
            (None, 0) => TextoFijo::vacio(),
            (None, n) => {
                let mut t: TextoFijo<120> = TextoFijo::vacio();
                let _ = write!(t, "{} elementos elegidos", n);
                t
            }
        };
    }

    /// ¿La extrusión tiene alguna cara elegida en 3D? (para resaltarla en el árbol)
    fn extrusion_elegida_3d(&self, pl: usize, k: usize) -> bool {
        self.vista3d
            && self.sel3d[..self.n_sel3d].iter().any(|s| {
                let caras = match *s {
                    Sel3::Cara(f) => [f, 0],
                    Sel3::Arista(a, b) => [a, b],
                };
                caras.iter().any(|&f| self.origen_cara(f).is_some_and(|(p2, k2, _)| p2 == pl && k2 == k))
            })
    }

    /// Plano y extrusión de lo primero elegido en 3D.
    fn origen_elegido_3d(&self) -> Option<(usize, usize)> {
        let s = *self.sel3d[..self.n_sel3d].first()?;
        let caras = match s {
            Sel3::Cara(f) => [f, 0],
            Sel3::Arista(a, b) => [a.max(b), a.min(b)],
        };
        caras.iter().find_map(|&f| self.origen_cara(f)).map(|(pl, k, _)| (pl, k))
    }

    /// Editar el croquis de lo elegido en 3D (con su contorno elegido).
    pub fn editar_croquis_elegido(&mut self) -> bool {
        let Some((pl, k)) = self.origen_elegido_3d() else { return false };
        if pl == HOJA_BLOQUE {
            return self.croquis_en_cara_elegida();
        }
        if self.bloque.is_some() {
            self.elegir_maquinado(pl, k);
            return true;
        }
        self.fijar_hoja(pl);
        self.fijar_3d(false);
        let semilla = self.croquis.extrusiones[k].semilla;
        self.n_sel = 0;
        self.elegir(Sel::Entidad(semilla), false);
        true
    }

    /// Cambiar la distancia de la extrusión de lo elegido en 3D.
    pub fn editar_extrusion_elegida(&mut self) -> bool {
        let Some((pl, k)) = self.origen_elegido_3d() else { return false };
        if pl == HOJA_BLOQUE {
            self.abrir_material();
            return true;
        }
        let corte = self.croquis_de_hoja(pl).extrusiones[k].tipo == TipoExtrusion::Corte;
        if !self.editar_croquis_elegido() {
            return false;
        }
        self.accion(if corte { Accion::CortarExtrusion } else { Accion::Extruir });
        true
    }

    /// Indicación para la barra de estado: (texto, es error).
    pub fn indicacion(&self) -> (&str, bool) {
        if let Some(motivo) = self.pieza_incompleta() {
            (motivo, true)
        } else if !self.aviso.esta_vacio() {
            (self.aviso.como_str(), self.aviso_error)
        } else if self.vista3d && !self.info3d.esta_vacio() {
            (self.info3d.como_str(), false)
        } else if self.entrada == Entrada::Material {
            ("Material del trabajo: elegí cuál, escribí las medidas (Tab pasa de una a otra) y Enter.", false)
        } else if let Entrada::Extrusion(tipo) = self.entrada {
            // Pidiendo la profundidad: no la ayuda de elegir.
            let t = match (tipo, self.bloque.is_some()) {
                (TipoExtrusion::Corte, true) => "Cortar adentro: escribí la profundidad y Enter (0 lo quita). Esc cancela.",
                (_, true) => "Cortar alrededor: escribí la profundidad y Enter (0 lo quita). Esc cancela.",
                (TipoExtrusion::Corte, false) => "Cortar: escribí la profundidad y Enter (0 lo quita). Esc cancela.",
                (_, false) => "Extruir: escribí la distancia y Enter (0 lo quita). Esc cancela.",
            };
            (t, false)
        } else if self.vista3d && self.bloque.is_some() {
            ("Clic elige una cara: Sketch entra a dibujar en ella. En el árbol, un clic entra a ese sketch. Arrastrar gira, Mayús+arrastrar desplaza, rueda acerca.", false)
        } else if self.vista3d {
            ("Pieza 3D: clic elige caras y aristas (Mayús suma); arrastrar orbita, Mayús+arrastrar desplaza, rueda acerca. Esc vuelve al croquis.", false)
        } else if self.herramienta == Herramienta::Seleccionar
            && self.entrada == Entrada::Nada
            // Con pocas figuras (esto corre en cada cuadro): decir qué se puede hacer.
            && (1..=16).contains(&self.n_sel)
            && self.contornos_sel(&mut [0u16; SELECCION_MAX]).is_some_and(|n| n > 0)
        {
            if self.bloque.is_some() {
                ("Contorno elegido: Cortar adentro (N) o Cortar alrededor (B), también con el botón derecho.", false)
            } else {
                ("Contorno cerrado elegido: Extruir (B) o Cortar (N). También con el botón derecho o en la pestaña Sólidos 3D.", false)
            }
        } else if self.en_sketch() && !self.en_comando() {
            ("Dibujá en la cara. Con el contorno cerrado, Cortar. Esc termina el sketch.", false)
        } else {
            (self.herramienta.indicacion(self.n_pasos), false)
        }
    }

    /// La vista (el viewport): todo lo que no es el panel, en 2D y en 3D.
    pub fn vista(&self) -> Rect {
        self.lienzo()
    }

    /// Posición del cursor en el croquis (mm), si está sobre el dibujo 2D.
    pub fn cursor_mm(&self) -> Option<Punto2> {
        (self.sobre_lienzo && !self.vista3d).then_some(self.cursor.pos)
    }

    // ── Panel: árbol de la pieza o propiedades del comando ───────────

    fn rect_panel(&self) -> Rect {
        Rect::new(self.area.x, self.area.y, self.ancho_panel(), self.area.h)
    }

    /// Ancho del panel de la izquierda (sin pasarse de la mitad del área).
    pub fn ancho_panel(&self) -> u32 {
        let tope = if self.area.w == 0 { PANEL_MAX } else { (self.area.w / 2).clamp(PANEL_MIN, PANEL_MAX) };
        self.ancho_panel.clamp(PANEL_MIN, tope)
    }

    /// ¿`p` está sobre el borde derecho del panel (donde se agarra)?
    fn en_borde_panel(&self, p: Point2D) -> bool {
        let x = self.area.x + self.ancho_panel() as i32;
        (p.x - x).abs() <= AGARRE && p.y >= self.area.y && p.y < self.area.bottom() as i32
    }

    /// ¿El panel muestra las propiedades de un comando (en vez del árbol)?
    pub fn en_comando(&self) -> bool {
        self.herramienta != Herramienta::Seleccionar || self.entrada != Entrada::Nada
    }

    /// ¿El panel muestra el gestor de trayectorias? (lo dibuja y atiende la app).
    pub fn mostrando_trayectorias(&self) -> bool {
        self.ver_trayectorias && self.hay_gestor && !self.en_comando()
    }

    /// Muestra u oculta el gestor de trayectorias (Alt+O).
    pub fn ver_gestor(&mut self, si: bool) {
        self.ver_trayectorias = si;
    }

    /// El cuerpo del panel (debajo de las pestañas, arriba de la capa).
    pub fn rect_cuerpo_panel(&self) -> Rect {
        let r = self.rect_panel();
        let (rc, _, _) = self.rect_capa();
        let y = r.y + ALTO_CABECERA;
        Rect::new(r.x, y, r.w.saturating_sub(1), (rc.y - 6 - y).max(0) as u32)
    }

    /// Las pestañas del panel, medidas por su texto: Árbol, Propiedades, Trayectorias.
    fn rect_pestana_n(&self, n: usize) -> Rect {
        let r = self.rect_panel();
        let mut x = r.x + 6;
        for (i, t) in ["Árbol", "Propiedades", "Trayectorias"].iter().enumerate() {
            let w = ancho_texto_con(t, &Fuente::PEQUENA) + 16;
            if i == n {
                return Rect::new(x, r.y + 4, w, (ALTO_CABECERA - 4) as u32);
            }
            x += w as i32 + 2;
        }
        Rect::new(x, r.y, 0, 0)
    }

    fn rect_capa(&self) -> (Rect, Rect, Rect) {
        let r = self.rect_panel();
        let rc = Rect::new(r.x + 10, r.bottom() as i32 - 34, r.w - 20, 24);
        (rc, Rect::new(rc.x, rc.y, 30, rc.h), Rect::new(rc.right() as i32 - 30, rc.y, 30, rc.h))
    }

    /// El lugar de la fila `i` del árbol (corrida lo que corrió la rueda).
    fn rect_fila(&self, i: usize) -> Rect {
        let a = self.lugares_panel().arbol;
        let (desde, _) = self.panel.desde_y_visibles();
        let alto = rustgraph_logica::arbol::ALTO_FILA as i32;
        Rect::new(a.x, a.y + (i as i32 - desde as i32) * alto, a.w, alto as u32)
    }

    /// Dónde va cada cosa del panel (la capa 0 de sus piezas del catálogo).
    fn lugares_panel(&self) -> panel::Lugares {
        let r = self.rect_panel();
        let (rc, izq, der) = self.rect_capa();
        let cabecera = Rect::new(r.x, r.y, r.w.saturating_sub(1), ALTO_CABECERA as u32);
        let y = r.y + ALTO_CABECERA + 6;
        let arbol = Rect::new(r.x + 4, y, r.w.saturating_sub(8), (rc.y - 14 - y).max(0) as u32);
        let pestanas = [self.rect_pestana_n(0), self.rect_pestana_n(1), self.rect_pestana_n(2)];
        let raya = Rect::new(r.x + 4, rc.y - 9, r.w.saturating_sub(8), 2);
        let mut l = panel::Lugares { panel: r, cabecera, pestanas, arbol, raya, capa: rc, capa_anterior: izq, capa_siguiente: der, ..Default::default() };
        if self.en_comando() {
            let d = self.disposicion();
            let y0 = d.aceptar.y;
            l.icono = Rect::new(r.x + 11, y0 + 3, 22, 22);
            l.titulo = Rect::new(r.x + 40, y0 + 4, 0, 0);
            (l.aceptar, l.cancelar, l.mensaje) = (d.aceptar, d.cancelar, d.mensaje);
            let nada = Rect::new(r.x, r.y, 0, 0);
            l.campo = d.campo.unwrap_or(nada);
            l.altura = d.campo_altura.unwrap_or(nada);
            l.direccion = d.direccion.unwrap_or(nada);
            l.fusionar = d.fusionar.unwrap_or(nada);
            l.herr = d.herr.unwrap_or(nada);
            l.tipo = d.tipo.unwrap_or(nada);
            l.elegidos = Point2D::new(r.x + 10, d.y_fin.max(d.mensaje.bottom() as i32 + 16));
            l.resultados = Point2D::new(r.x + 10, d.y_fin + 4);
            l.derecha = r.right() as i32;
            if self.entrada == Entrada::Material {
                let f = self.rect_ficha(&d);
                l.ficha = Point2D::new(f.x, f.y);
                l.material = FichaMaterial::rect_material(f.x, f.y, f.w);
                l.medidas = [0, 1, 2].map(|i| FichaMaterial::rect_medida(i, f.x, f.y, f.w));
            }
        }
        l
    }

    /// ¿El comando trabaja sobre lo elegido (y lo cuenta en el panel)?
    fn usa_seleccion(&self) -> bool {
        self.herramienta.usa_seleccion() || matches!(self.entrada, Entrada::Empalme | Entrada::Chaflan | Entrada::Equidistancia | Entrada::Extrusion(_) | Entrada::MatrizRect)
    }

    /// Cuántos resultados de la densidad se muestran (0: no es la densidad).
    fn n_resultados(&self) -> usize {
        match (self.entrada, self.fisicas) {
            (Entrada::Densidad, Some(f)) if f.n_cuerpos > 1 => 6 + f.n_cuerpos.min(6),
            (Entrada::Densidad, Some(_)) => 5,
            _ => 0,
        }
    }

    /// Lo que se cumple en el panel.
    fn condiciones_panel(&self) -> panel::Condiciones {
        let comando = self.en_comando();
        let propiedades = if comando {
            let d = self.disposicion();
            let resultados = self.n_resultados();
            panel::Propiedades { campo: d.campo.is_some(), altura: d.campo_altura.is_some(), direccion: d.direccion.is_some(), fusionar: d.fusionar.is_some(), herr: d.herr.is_some(), tipo: d.tipo.is_some(), elegidos: self.usa_seleccion() && resultados == 0, resultados, material: self.entrada == Entrada::Material }
        } else {
            panel::Propiedades::default()
        };
        panel::Condiciones { comando, trayectorias: self.mostrando_trayectorias(), gestor: self.hay_gestor, agarre: self.arrastrando_panel || self.sobre_borde, propiedades }
    }

    /// Ubica las piezas del panel y le da al árbol sus filas.
    fn preparar_panel(&mut self) {
        let l = self.lugares_panel();
        self.panel.ubicar(l);
        let mut niveles = [0u8; rustgraph_logica::arbol::MAX_FILAS];
        let mut n = 0;
        self.filas(|_, f| {
            if n < niveles.len() {
                niveles[n] = f.nivel.clamp(0, 63) as u8;
                n += 1;
            }
        });
        self.panel.poner_filas(&niveles[..n]);
        if self.en_comando() {
            let dir = DIRECCIONES.iter().position(|&d| d == self.direccion_extrusion).unwrap_or(0);
            self.panel.opciones(panel::fila::DIRECCION, DIRECCIONES.len(), dir);
            let tipo = if self.entrada == Entrada::Combinar { TIPOS_COMBINAR.iter().position(|&t| t == self.tipo_combinar) } else { Some(self.plano_dividir.indice()) };
            self.panel.opciones(panel::fila::TIPO, 3, tipo.unwrap_or(0));
            let (t, n) = self.opciones_herr();
            let k = t[..n].iter().position(|&t| t == self.herr_elegida).unwrap_or(0);
            self.panel.opciones(panel::fila::HERR, n, k);
            self.panel.marcar_fusionar(self.fusionar);
            self.panel.opciones(panel::fila::MATERIAL, trabajo::MATERIALES.len(), self.ficha.tipo);
        }
    }

    /// Atiende lo que pide el panel.
    fn pedido_panel(&mut self, x: panel::Pedido) {
        let z = match x {
            panel::Pedido::PestanaArbol => Zona::PestanaArbol,
            panel::Pedido::PestanaTrayectorias => Zona::PestanaTrayectorias,
            panel::Pedido::Fila(i) => Zona::Fila(i),
            panel::Pedido::CapaAnterior => Zona::CapaAnterior,
            panel::Pedido::CapaSiguiente => Zona::CapaSiguiente,
            panel::Pedido::Aceptar => return self.aceptar_comando(),
            panel::Pedido::Cancelar => return self.terminar(),
            panel::Pedido::Direccion(k) => {
                self.direccion_extrusion = DIRECCIONES[k.min(DIRECCIONES.len() - 1)];
                return;
            }
            panel::Pedido::Fusionar(si) => {
                self.fusionar = si;
                return;
            }
            panel::Pedido::Material(k) => {
                self.ficha.tipo = k.min(trabajo::MATERIALES.len() - 1);
                return;
            }
            panel::Pedido::Herr(k) => {
                let (t, n) = self.opciones_herr();
                if k < n {
                    self.elegir_herr(t[k]);
                }
                return;
            }
            panel::Pedido::Tipo(k) => {
                let k = k.min(2);
                if self.entrada == Entrada::Combinar {
                    self.tipo_combinar = TIPOS_COMBINAR[k];
                } else {
                    self.plano_dividir = PLANOS[k];
                    let m = self.medio_de_la_pieza(self.plano_dividir);
                    self.proponer(texto_q(Self::w_a_mundo(self.plano_dividir, m), 3).como_str());
                }
                return;
            }
        };
        self.clic_panel(z);
    }

    /// ¿La fila va resaltada (es lo elegido o lo que se edita)?
    fn fila_activa(&self, f: &Fila) -> bool {
        f.extra.como_str() == "editando"
            || matches!(f.accion, FilaAccion::Extrusion(h, k) if self.sel_maquinado.is_some_and(|(hs, ks)| hs == h && self.misma_clase(h, ks, k)))
            || matches!(f.accion, FilaAccion::Extrusion(pl, k) if self.extrusion_elegida_3d(pl, k))
            || matches!(f.accion, FilaAccion::Cuerpo(c) if self.sel_cuerpos & (1 << c) != 0)
            || matches!(f.accion, FilaAccion::Operacion(i) if self.sel_operacion == Some(i))
            || matches!(f.accion, FilaAccion::Bisel(i) if self.sel_bisel == Some(i))
    }

    /// Filas del árbol de la pieza, en orden.
    fn filas(&self, mut f: impl FnMut(usize, &Fila)) {
        let mut i = 0;
        let mut emitir = |fila: Fila| {
            f(i, &fila);
            i += 1;
        };
        if let Some(b) = self.bloque {
            self.filas_trabajo(b, &mut emitir);
            return;
        }
        let fila = |nivel: i32, icono: Ico, texto: &str, extra: &str, accion: FilaAccion| Fila { nivel, icono, texto: TextoFijo::de(texto), extra: TextoFijo::de(extra), accion };
        emitir(fila(0, ic::PIEZA, self.nombre.como_str(), "", FilaAccion::Nada));
        // Carpeta de cuerpos, si hay más de uno.
        let nc = self.cantidad_cuerpos();
        if nc > 1 || self.n_operaciones > 0 {
            let mut e: TextoFijo<24> = TextoFijo::vacio();
            let _ = write!(e, "{}", nc);
            emitir(fila(1, ic::PIEZA, "Cuerpos", e.como_str(), FilaAccion::Nada));
            for c in 0..nc {
                let mut t: TextoFijo<40> = TextoFijo::vacio();
                let _ = write!(t, "Cuerpo{}", c + 1);
                let extra = if self.apariencias[c.min(crate::masa::MAX_CUERPOS - 1)].oculto { "oculto" } else { "" };
                emitir(fila(2, ic::CUERPO, t.como_str(), extra, FilaAccion::Cuerpo(c)));
            }
        }
        emitir(fila(1, ic::ORIGEN, "Origen", "", FilaAccion::Nada));
        let (mut n_croquis, mut n_saliente, mut n_corte) = (0, 0, 0);
        for h in 0..self.n_hojas {
            let c = self.croquis_de_hoja(h);
            let n = c.vivos_entidades().count();
            let en_cara = h >= 3;
            // Las hojas en caras se muestran aunque estén vacías (se acaban de crear).
            if n == 0 && !en_cara {
                continue;
            }
            n_croquis += 1;
            let mut t: TextoFijo<40> = TextoFijo::vacio();
            match self.apoyos[h] {
                Apoyo::Bloque(_) => {}
                Apoyo::Plano(p) => {
                    let _ = write!(t, "Croquis{} ({})", n_croquis, p.nombre());
                }
                Apoyo::Cara { hoja, k, .. } => {
                    let _ = write!(t, "Croquis{} (cara de {})", n_croquis, self.nombre_extrusion(hoja as usize, k as usize).como_str());
                }
                Apoyo::Lado { hoja, k, .. } => {
                    let _ = write!(t, "Croquis{} (lado de {})", n_croquis, self.nombre_extrusion(hoja as usize, k as usize).como_str());
                }
            }
            let mut e: TextoFijo<24> = TextoFijo::vacio();
            if en_cara && h == self.hoja && !self.vista3d {
                e.agregar("editando");
            } else {
                let _ = write!(e, "{} {}", n, if n == 1 { "figura" } else { "figuras" });
            }
            emitir(fila(1, if en_cara { ic::CROQUIS_CARA } else { ic::CROQUIS }, t.como_str(), e.como_str(), FilaAccion::Hoja(h)));
            for k in 0..c.n_extrusiones {
                if !c.extrusion_valida(k) {
                    continue;
                }
                let x = c.extrusiones[k];
                let mut t: TextoFijo<40> = TextoFijo::vacio();
                let icono = if x.tipo == TipoExtrusion::Corte {
                    n_corte += 1;
                    let _ = write!(t, "Corte{}", n_corte);
                    ic::CORTAR
                } else {
                    n_saliente += 1;
                    let _ = write!(t, "Extruir{}", n_saliente);
                    ic::EXTRUIR
                };
                let mut e: TextoFijo<24> = TextoFijo::vacio();
                let _ = write!(e, "{} mm", texto_q(x.distancia.abs(), 2).como_str());
                if x.tipo == TipoExtrusion::Saliente && self.separada.es(h, k) {
                    e.agregar(" · aparte");
                }
                emitir(fila(2, icono, t.como_str(), e.como_str(), FilaAccion::Extrusion(h, k)));
            }
        }
        for i in 0..self.n_biseles {
            let (t, e) = self.nombre_bisel(i);
            emitir(fila(1, if self.biseles[i].chaflan { ic::CHAFLAN } else { ic::EMPALME }, t.como_str(), e.como_str(), FilaAccion::Bisel(i)));
        }
        for i in 0..self.n_operaciones {
            let (t, e) = self.nombre_operacion(i);
            let icono = if matches!(self.operaciones[i], OpCuerpo::Combinar { .. }) { ic::COMBINAR } else { ic::DIVIDIR };
            emitir(fila(1, icono, t.como_str(), e.como_str(), FilaAccion::Operacion(i)));
        }
    }

    /// Título e ícono del comando en curso.
    fn titulo_comando(&self) -> (&'static str, Ico) {
        match self.entrada {
            Entrada::Material => return ("Material del trabajo", ic::CUERPO),
            Entrada::Extrusion(TipoExtrusion::Saliente) if self.bloque.is_some() => return ("Cortar alrededor", ic::ALREDEDOR),
            Entrada::Extrusion(_) if self.bloque.is_some() => return ("Cortar adentro", ic::CORTAR),
            Entrada::Empalme => return ("Empalme", ic::EMPALME),
            Entrada::Chaflan => return ("Chaflán", ic::CHAFLAN),
            Entrada::Equidistancia => return ("Equidistancia", ic::EQUIDISTANCIA),
            Entrada::Texto => return ("Texto", ic::TEXTO),
            Entrada::EditarTexto(_) => return ("Editar texto", ic::TEXTO),
            Entrada::Extrusion(TipoExtrusion::Saliente) => return ("Extruir saliente", ic::EXTRUIR),
            Entrada::Extrusion(_) => return ("Extruir corte", ic::CORTAR),
            Entrada::Relieve => return ("Relieve", ic::RELIEVE),
            Entrada::MatrizRect => return ("Matriz lineal", ic::MATRIZ_RECT),
            Entrada::MatrizCirc => return ("Matriz circular", ic::MATRIZ_CIRC),
            Entrada::Cota(_) => return ("Cota", ic::COTA),
            Entrada::Densidad => return ("Propiedades físicas", ic::MASA),
            Entrada::Combinar => return ("Combinar cuerpos", ic::COMBINAR),
            Entrada::Bisel(false) => return ("Redondeo", ic::EMPALME),
            Entrada::Bisel(true) => return ("Chaflán", ic::CHAFLAN),
            Entrada::Dividir => return ("Dividir cuerpos", ic::DIVIDIR),
            Entrada::Herramienta | Entrada::Nada => {}
        }
        match self.herramienta {
            Herramienta::Seleccionar => ("Elegir", ic::ELEGIR),
            Herramienta::Linea => ("Línea", ic::LINEA),
            Herramienta::Rectangulo => ("Rectángulo", ic::RECTANGULO),
            Herramienta::Circulo => ("Círculo", ic::CIRCULO),
            Herramienta::Arco => ("Arco", ic::ARCO),
            Herramienta::Punto => ("Punto", ic::PUNTO),
            Herramienta::Recortar => ("Recortar", ic::RECORTAR),
            Herramienta::Texto => ("Texto", ic::TEXTO),
            Herramienta::Mover => ("Mover", ic::MOVER),
            Herramienta::Copiar => ("Copiar", ic::COPIAR),
            Herramienta::Rotar => ("Rotar", ic::ROTAR),
            Herramienta::Espejo => ("Simetría", ic::ESPEJO),
            Herramienta::MatrizCircular => ("Matriz circular", ic::MATRIZ_CIRC),
            Herramienta::Paralela => ("Línea paralela", ic::PARALELO),
            Herramienta::Perpendicular => ("Línea perpendicular", ic::PERPENDICULAR),
            Herramienta::MasCercana => ("Línea más cercana", ic::LINEA),
        }
    }

    /// Texto del recuadro «Mensaje»: (texto, es error).
    fn mensaje_comando(&self) -> (TextoFijo<320>, bool) {
        if !self.aviso.esta_vacio() {
            return (TextoFijo::de(self.aviso.como_str()), self.aviso_error);
        }
        let mut t: TextoFijo<320> = TextoFijo::vacio();
        match self.entrada {
            Entrada::Material => t.agregar("Elegí el material y sus medidas (Tab pasa de una a otra). Enter lo aplica: los sketchs siguen en sus caras."),
            Entrada::Extrusion(tipo) if self.bloque.is_some() => {
                let que = if tipo == TipoExtrusion::Corte { "Quita lo de adentro del contorno" } else { "Quita lo de alrededor y deja el contorno" };
                let total = self.hasta_el_otro_lado(self.hoja);
                let _ = write!(t, "{}. {} mm o más es pasante. Enter aplica; 0 lo quita.", que, texto_q(total, 2).como_str());
            }
            Entrada::Extrusion(TipoExtrusion::Corte) if self.hoja == 0 => {
                t.agregar("Profundidad desde la cara de arriba de la pieza (el espesor o más = pasante). Enter o Aceptar aplica; 0 lo quita.")
            }
            Entrada::Extrusion(tipo) => {
                let que = if tipo == TipoExtrusion::Corte { "Corte" } else { "Saliente" };
                let _ = write!(t, "{} {} (Tab cambia la dirección). Enter o Aceptar aplica; 0 lo quita.", que, self.direccion_extrusion.nombre());
            }
            Entrada::Empalme => t.agregar("Escribí el radio y Enter: se redondean las esquinas elegidas."),
            Entrada::Chaflan => t.agregar("Escribí la distancia y Enter: se cortan las esquinas elegidas."),
            Entrada::Equidistancia => t.agregar("Distancia positiva hacia afuera (o a la izquierda), negativa hacia adentro. Enter aplica."),
            Entrada::Relieve => t.agregar("Altura (mm) y: domo, plano o ángulo N; sumar, restar, mayor o menor; base N. «0 plano» es un fondo; 0 solo lo quita; «v» talla en V por el medio; «imagen», con la del botón Imagen; molduras: «3 bocel 10», media caña, gola, chaflán; texturas: «1 estrías 5 giro 30», ondas, martelado."),
            Entrada::MatrizRect => t.agregar("Escribí «columnas filas dx dy» (mm) y Enter."),
            Entrada::MatrizCirc => t.agregar("Escribí «cantidad [ángulo total]» y Enter."),
            Entrada::Cota(_) => t.agregar("Escribí el valor de la cota y Enter. Esc deja el que tenía."),
            Entrada::Combinar => {
                let (p, otros) = self.combinar;
                let _ = write!(t, "Al Cuerpo{} se le aplican los otros {} cuerpo(s) elegidos, que desaparecen. Elegí el tipo y Aceptar.", p + 1, otros.count_ones());
            }
            Entrada::Bisel(chaflan) => {
                let n = self.sel3d[..self.n_sel3d].iter().filter(|s| matches!(s, Sel3::Arista(..))).count();
                let que = if chaflan { "la distancia del chaflán" } else { "el radio" };
                let _ = match n {
                    0 => write!(t, "Hacé clic en las aristas (cada clic suma o quita una). Escribí {} y Enter.", que),
                    1 => write!(t, "1 arista elegida (un clic suma o quita otra). Escribí {} y Enter.", que),
                    _ => write!(t, "{} aristas elegidas (un clic suma o quita otra). Escribí {} y Enter.", n, que),
                };
            }
            Entrada::Dividir => t.agregar("Corta todos los cuerpos con el plano: cada uno queda en dos. Elegí el plano y la distancia; Enter divide."),
            Entrada::Densidad => t.agregar("Propiedades de toda la pieza. Cambiá la densidad del material y mirá la masa; Enter la guarda."),
            _ => t.agregar(self.herramienta.indicacion(self.n_pasos)),
        }
        (t, false)
    }

    /// Rótulo del campo de medida del comando.
    fn etiqueta_campo(&self) -> &'static str {
        match self.entrada {
            Entrada::Extrusion(TipoExtrusion::Corte) => "Profundidad (mm)",
            Entrada::Extrusion(_) => "Distancia (mm)",
            Entrada::Empalme => "Radio (mm)",
            Entrada::Chaflan | Entrada::Equidistancia => "Distancia (mm)",
            Entrada::Relieve => "Altura, forma, mezcla",
            Entrada::MatrizRect => "Columnas, filas, dx, dy",
            Entrada::MatrizCirc => "Cantidad y ángulo",
            Entrada::Densidad => "Densidad (g/mm³)",
            Entrada::Bisel(false) => "Radio (mm)",
            Entrada::Bisel(true) => "Distancia (mm)",
            Entrada::Dividir => match self.plano_dividir {
                Plano::Superior => "Altura del plano: Z (mm)",
                Plano::Frontal => "Posición del plano: Y (mm)",
                Plano::Lateral => "Posición del plano: X (mm)",
            },
            Entrada::Texto | Entrada::EditarTexto(_) => "Texto",
            _ => match self.herramienta {
                Herramienta::Linea => "Largo (mm)",
                Herramienta::Rectangulo => "Ancho y alto (mm)",
                Herramienta::Circulo => "Diámetro (mm)",
                Herramienta::Arco => "Radio (mm)",
                Herramienta::Mover | Herramienta::Copiar => "Desplazamiento dx dy (mm)",
                Herramienta::Rotar => "Ángulo (grados)",
                _ => "Medida",
            },
        }
    }

    fn disposicion(&self) -> Disposicion {
        let r = self.rect_panel();
        let (x, w) = (r.x + 10, r.w - 20);
        let y0 = r.y + ALTO_CABECERA + 8;
        let aceptar = Rect::new(r.right() as i32 - 70, y0, 28, 28);
        let cancelar = Rect::new(r.right() as i32 - 38, y0, 28, 28);
        let (texto, _) = self.mensaje_comando();
        let mut renglones = 0;
        envolver(texto.como_str(), w - 20, &Fuente::PEQUENA, |_| renglones += 1);
        let ym = y0 + 40 + 20;
        let mensaje = Rect::new(x, ym, w, renglones.max(1) as u32 * 18 + 14);
        let mut y = mensaje.bottom() as i32 + 16 + 20;
        let (mut campo, mut campo_altura, mut direccion, mut fusionar, mut tipo) = (None, None, None, None, None);
        if matches!(self.entrada, Entrada::Combinar | Entrada::Dividir) {
            y += 18;
            tipo = Some(Rect::new(x, y, w, 26));
            y += 34;
        }
        if !matches!(self.entrada, Entrada::Nada | Entrada::Herramienta | Entrada::Cota(_) | Entrada::Combinar | Entrada::Material) {
            y += 18;
            campo = Some(Rect::new(x, y, w, 28));
            y += 36;
            if matches!(self.entrada, Entrada::Texto | Entrada::EditarTexto(_)) {
                y += 18;
                campo_altura = Some(Rect::new(x, y, w.min(120), 28));
                y += 36;
            }
            // En un trabajo se maquina siempre hacia adentro del material.
            let con_direccion = self.bloque.is_none() && (self.entrada == Entrada::Extrusion(TipoExtrusion::Saliente) || (matches!(self.entrada, Entrada::Extrusion(_)) && self.hoja != 0));
            if con_direccion {
                direccion = Some(Rect::new(x, y, w, 26));
                y += 34;
            }
            if self.bloque.is_none() && self.entrada == Entrada::Extrusion(TipoExtrusion::Saliente) {
                fusionar = Some(Rect::new(x, y, w, 24));
                y += 32;
            }
        }
        let mut herr = None;
        if self.con_eleccion_herr() {
            herr = Some(Rect::new(x, y, w, 26));
            y += 34;
        }
        Disposicion { aceptar, cancelar, mensaje, campo, campo_altura, direccion, fusionar, tipo, herr, y_fin: y }
    }

    fn rect_ficha(&self, d: &Disposicion) -> Rect {
        let r = self.rect_panel();
        Rect::new(r.x + 10, d.y_fin, r.w - 20, 0)
    }

    fn zona_en(&self, p: Point2D) -> Option<Zona> {
        if !self.rect_panel().contains(p) {
            return None;
        }
        // Las pestañas, el árbol y la capa los atiende el director del panel.
        if self.en_comando() {
            let d = self.disposicion();
            if self.entrada == Entrada::Material {
                let r = self.rect_ficha(&d);
                if let Some(i) = self.ficha.medida_en(p, r.x, r.y, r.w) {
                    return Some(Zona::Medida(i));
                }
            }
            let candidatos = [(d.campo, Zona::CampoTexto), (d.campo_altura, Zona::CampoAltura)];
            return candidatos.iter().find(|(r, _)| r.is_some_and(|r| r.contains(p))).map(|(_, z)| *z);
        }
        None
    }

    /// Centro de la fila del árbol con ese texto (para las pruebas).
    #[cfg(test)]
    pub fn centro_fila(&self, texto: &str) -> Option<Point2D> {
        let mut hallada = None;
        self.filas(|i, f| {
            if hallada.is_none() && f.texto.como_str() == texto {
                hallada = Some(self.rect_fila(i).centro());
            }
        });
        hallada
    }

    /// Centro de «Fusionar resultado» y del botón de tipo/plano del panel (para las pruebas).
    #[cfg(test)]
    pub fn centro_fusionar(&self) -> Option<Point2D> {
        self.disposicion().fusionar.map(|r| r.centro())
    }
    #[cfg(test)]
    pub fn centro_tipo(&self) -> Option<Point2D> {
        self.disposicion().tipo.map(|r| r.centro())
    }

    /// Centro de la lista de los materiales de la ficha (para las pruebas).
    #[cfg(test)]
    pub fn centro_material(&self) -> Option<Point2D> {
        (self.entrada == Entrada::Material).then(|| {
            let f = self.rect_ficha(&self.disposicion());
            FichaMaterial::rect_material(f.x, f.y, f.w).centro()
        })
    }

    /// Centro de la opción `k` de la lista abierta del panel (para las pruebas).
    #[cfg(test)]
    pub fn centro_opcion(&self, k: usize) -> Option<Point2D> {
        self.panel.centro_opcion(k)
    }

    /// Centro del botón Aceptar del panel de propiedades (para las pruebas).
    #[cfg(test)]
    pub fn centro_aceptar(&self) -> Point2D {
        self.disposicion().aceptar.centro()
    }

    /// Termina el comando en curso (sin aplicar la medida a medio escribir).
    pub fn terminar(&mut self) {
        for _ in 0..4 {
            if !self.en_comando() {
                break;
            }
            self.cancelar();
        }
    }

    /// Aceptar: aplica la medida escrita (si hay) y termina el comando.
    pub fn aceptar_comando(&mut self) {
        if self.entrada != Entrada::Nada {
            self.aplicar_entrada();
            if self.entrada != Entrada::Nada {
                return; // no se pudo: queda para corregir
            }
        }
        let aviso = self.aviso;
        let error = self.aviso_error;
        self.terminar();
        // El resultado de lo aplicado sigue a la vista.
        self.aviso = aviso;
        self.aviso_error = error;
    }

    fn clic_panel(&mut self, z: Zona) {
        match z {
            Zona::PestanaArbol => {
                self.ver_trayectorias = false;
                if self.en_comando() {
                    self.terminar();
                }
            }
            Zona::PestanaTrayectorias => {
                if self.en_comando() {
                    self.terminar();
                }
                self.ver_trayectorias = true;
            }
            Zona::CampoTexto => {
                self.campos.enfocar(Some(TEXTO));
                self.campos.desenfocar(ALTURA);
            }
            Zona::CampoAltura => {
                self.campos.desenfocar(TEXTO);
                self.campos.enfocar(Some(ALTURA));
            }
            Zona::CapaAnterior => self.accion(Accion::CapaAnterior),
            Zona::CapaSiguiente => self.accion(Accion::CapaSiguiente),
            Zona::Medida(i) => self.ficha.enfocar(i),
            Zona::Fila(i) => {
                let mut accion = FilaAccion::Nada;
                self.filas(|k, f| {
                    if k == i {
                        accion = f.accion;
                    }
                });
                match accion {
                    FilaAccion::Nada => {}
                    FilaAccion::Material => self.abrir_material(),
                    FilaAccion::NuevoSketch => self.nuevo_sketch(),
                    FilaAccion::Hoja(h) if self.bloque.is_some() => {
                        self.editar_sketch(h);
                    }
                    FilaAccion::Extrusion(h, k) if self.bloque.is_some() => {
                        // Un clic lo elige en su sketch; otro edita su profundidad.
                        if self.sel_maquinado == Some((h, k)) && !self.vista3d && self.n_sel > 0 {
                            let corte = self.croquis.extrusiones[k].tipo == TipoExtrusion::Corte;
                            self.sel_maquinado = None;
                            self.accion(if corte { Accion::CortarExtrusion } else { Accion::Extruir });
                        } else {
                            self.elegir_maquinado(h, k);
                            self.avisar("Maquinado elegido: otro clic cambia su profundidad y su herramienta, Supr lo borra.", false);
                        }
                    }
                    FilaAccion::Hoja(h) => {
                        self.fijar_hoja(h);
                        self.fijar_3d(false);
                    }
                    FilaAccion::Cuerpo(c) => {
                        let bit = 1u16 << c;
                        self.sel_operacion = None;
                        if self.teclado.mayus {
                            self.sel_cuerpos ^= bit;
                        } else {
                            self.sel_cuerpos = if self.sel_cuerpos == bit { 0 } else { bit };
                        }
                    }
                    FilaAccion::Bisel(i) => {
                        self.sel_operacion = None;
                        self.sel_bisel = if self.sel_bisel == Some(i) { None } else { Some(i) };
                        self.sel_maquinado = None;
                        self.avisar("Redondeo elegido: Supr lo borra.", false);
                    }
                    FilaAccion::Operacion(i) => {
                        self.sel_bisel = None;
                        self.sel_cuerpos = 0;
                        self.sel_operacion = if self.sel_operacion == Some(i) { None } else { Some(i) };
                        self.avisar("Operación elegida: Supr la borra.", false);
                    }
                    FilaAccion::Extrusion(pl, k) => {
                        self.fijar_hoja(pl);
                        self.fijar_3d(false);
                        let semilla = self.croquis.extrusiones[k].semilla;
                        self.n_sel = 0;
                        self.elegir(Sel::Entidad(semilla), false);
                    }
                }
            }
        }
    }

    pub fn activo(&self, a: Accion) -> bool {
        match a {
            Accion::Herr(h) => h == self.herramienta,
            _ => false,
        }
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Procesa un evento en `area` (panel + lienzo). `true` = redibujar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        self.area = area;
        match *ev {
            Evento::TeclaPresionada(k) => {
                self.teclado.registrar(k, true);
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
            }
            _ => {}
        }
        let lienzo = self.lienzo();
        if let Evento::MouseMove(p) = *ev {
            if self.ventana.desde().is_some() {
                self.raton = p;
                self.sobre_lienzo = lienzo.contains(p);
            }
        }
        match self.ventana.evento(ev, self.util()) {
            PasoVentana::Ninguno => {}
            PasoVentana::Usado => return true,
            PasoVentana::Aplicar(a, b) => {
                self.zoom_ventana(a, b);
                return true;
            }
        }
        // Con una lista del panel abierta, las teclas son de ella (Esc la cierra, Enter elige).
        if let Evento::TeclaPresionada(_) | Evento::TeclaLiberada(_) = *ev {
            if self.panel.lista_abierta().is_some() {
                let c = self.condiciones_panel();
                let (_, pedido) = self.panel.vuelta(&rustgraph_logica::Entrada::de_evento(ev, self.raton), c);
                if let Some(x) = pedido {
                    self.pedido_panel(x);
                }
                return true;
            }
        }
        // El panel del catálogo: las pestañas, el árbol, la capa y las propiedades del comando
        // (no mientras se arrastra su borde).
        if !self.arrastrando_panel && !(matches!(*ev, Evento::MouseClick(p) if self.en_borde_panel(p))) {
            let p = match *ev {
                Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => Some(p),
                Evento::Rueda(_) => Some(self.raton),
                _ => None,
            };
            if let Some(p) = p {
                self.preparar_panel();
                let c = self.condiciones_panel();
                let (cambio, pedido) = self.panel.vuelta(&rustgraph_logica::Entrada::de_evento(ev, p), c);
                if let Some(x) = pedido {
                    self.pedido_panel(x);
                    return true;
                }
                // Un clic en ellas es de ellas (el soltar sigue: puede terminar un arrastre del
                // lienzo).
                match *ev {
                    Evento::MouseClick(p) if self.panel.tiene(p) => return true,
                    Evento::Rueda(_) if self.panel.tiene(p) => return cambio,
                    _ => {}
                }
            }
        }
        match *ev {
            Evento::MouseMove(p) if self.arrastrando_panel => {
                let w = (p.x - self.area.x).max(0) as u32;
                self.ancho_panel = w.clamp(PANEL_MIN, PANEL_MAX);
                self.ancho_panel = self.ancho_panel();
                true
            }
            Evento::MouseClick(p) if self.en_borde_panel(p) => {
                self.arrastrando_panel = true;
                true
            }
            Evento::MouseSuelto(_) if self.arrastrando_panel => {
                self.arrastrando_panel = false;
                true
            }
            // Botón del medio: en 3D rota alrededor del punto de la
            // pieza bajo el cursor; con Mayús, o en el sketch, desplaza.
            Evento::MouseMedio(p) if lienzo.contains(p) => {
                if self.vista3d {
                    self.pulsado3d = None;
                    self.orbita = Some((p, self.teclado.mayus));
                    self.pivote = if self.teclado.mayus { None } else { Some(self.pivote_en(p)) };
                } else {
                    self.arrastre = Arrastre::Vista(p);
                }
                true
            }
            Evento::MouseMedioSuelto(_) => {
                self.orbita = None;
                self.pivote = None;
                if matches!(self.arrastre, Arrastre::Vista(_)) {
                    self.arrastre = Arrastre::Nada;
                }
                true
            }
            Evento::MouseMove(p) => {
                self.sobre_borde = self.en_borde_panel(p);
                self.raton = p;
                self.sobre_lienzo = lienzo.contains(p);
                if self.vista3d {
                    // Un clic que se mueve más de 4 px pasa a orbitar.
                    if let Some(desde) = self.pulsado3d {
                        if (p.x - desde.x).abs() > 4 || (p.y - desde.y).abs() > 4 {
                            self.pulsado3d = None;
                            self.orbita = Some((desde, self.teclado.mayus));
                        }
                    }
                    if self.orbita.is_none() && self.pulsado3d.is_none() {
                        let h = if lienzo.contains(p) { self.elegible_3d(p) } else { None };
                        if h != self.hover3d {
                            self.hover3d = h;
                            self.pos_hover3d = p;
                            self.actualizar_info3d();
                        }
                    }
                    if let Some((desde, desplazar)) = self.orbita {
                        let (dx, dy) = (p.x - desde.x, p.y - desde.y);
                        if desplazar {
                            self.camara.desplazar(dx, dy);
                        } else {
                            match self.pivote {
                                Some(c) => self.camara.orbitar_alrededor(c, dx, dy),
                                None => self.camara.orbitar(dx, dy),
                            }
                            self.nombre_vista = "";
                        }
                        self.orbita = Some((p, desplazar));
                    }
                    return true;
                }
                match self.arrastre {
                    Arrastre::Punto(q) => {
                        self.arrastro = true;
                        let destino = self.enganchar_sin(p.x, p.y, q);
                        self.resolutor.arrastrar(self.croquis, q, destino);
                    }
                    Arrastre::Cota(r) => {
                        self.arrastro = true;
                        self.croquis.restricciones[r as usize].pos = self.a_mm(p.x, p.y);
                    }
                    Arrastre::Ventana(_) => {
                        self.arrastro = true;
                    }
                    Arrastre::Vista(desde) => {
                        self.arrastro = true;
                        let d = self.a_mm(desde.x, desde.y) - self.a_mm(p.x, p.y);
                        self.centro = self.centro + d;
                        self.arrastre = Arrastre::Vista(p);
                    }
                    Arrastre::Nada => {}
                }
                self.cursor = self.enganchar(p.x, p.y);
                true
            }
            Evento::MouseClick(p) => {
                if self.rect_panel().contains(p) {
                    if let Some(z) = self.zona_en(p) {
                        self.clic_panel(z);
                    }
                    return true;
                }
                if !lienzo.contains(p) {
                    return false;
                }
                if self.vista3d {
                    self.pulsado3d = Some(p);
                    return true;
                }
                self.raton = p;
                self.cursor = self.enganchar(p.x, p.y);
                if self.herramienta != Herramienta::Seleccionar {
                    if self.entrada != Entrada::Nada {
                        self.entrada = Entrada::Nada;
                        self.campos.desenfocar(TEXTO);
                        self.proponer("");
                    }
                    let e = self.cursor;
                    self.clic_herramienta(e);
                    return true;
                }
                // Elegir.
                if let Entrada::Cota(_) = self.entrada {
                    self.aplicar_entrada();
                }
                let sumar = self.teclado.mayus;
                self.arrastro = false;
                if self.teclado.ctrl {
                    self.arrastre = Arrastre::Vista(p);
                    return true;
                }
                match self.bajo(p.x, p.y) {
                    Some(s) => {
                        let ya = self.esta_elegido(s) && self.n_sel == 1;
                        // Sin Mayús, un clic sobre algo ya elegido conserva la
                        // selección (para arrastrar); con Mayús, suma o quita.
                        self.sel_maquinado = None;
                        if sumar || !self.esta_elegido(s) {
                            self.elegir(s, sumar);
                        }
                        self.arrastre = match s {
                            Sel::Punto(q) => Arrastre::Punto(q),
                            Sel::Restriccion(r) => {
                                if ya {
                                    self.editar_cota(r);
                                }
                                Arrastre::Cota(r)
                            }
                            Sel::Entidad(_) => Arrastre::Nada,
                        };
                    }
                    None => {
                        self.arrastre = if self.teclado.ctrl { Arrastre::Vista(p) } else { Arrastre::Ventana(p) };
                    }
                }
                true
            }
            Evento::MouseSuelto(p) if self.vista3d => {
                if self.pulsado3d.take().is_some() {
                    // Clic sin arrastrar: elige (Mayús suma o quita).
                    let s = self.elegible_3d(p);
                    self.aviso = TextoFijo::vacio();
                    if matches!(self.entrada, Entrada::Bisel(_)) {
                        // Con Redondeo abierto, cada clic suma o quita una arista;
                        // un clic en lo que se ve redondeado quita la suya.
                        if let Some(j) = s.and_then(|s| self.arista_de_la_previa(s)) {
                            self.sel3d.copy_within(j + 1..self.n_sel3d, j);
                            self.pos3d.copy_within(j + 1..self.n_sel3d, j);
                            self.n_sel3d -= 1;
                            self.actualizar_info3d();
                        } else if matches!(s, Some(Sel3::Arista(..))) {
                            self.elegir_3d(s, true, p);
                        }
                        self.previa_bisel = self.clasificar_bisel();
                        return true;
                    }
                    self.elegir_3d(s, self.teclado.mayus, p);
                    self.sel_maquinado = None;
                    self.seguir_cara();
                }
                self.orbita = None;
                true
            }
            Evento::MouseSuelto(_) => {
                let a = self.arrastre;
                self.arrastre = Arrastre::Nada;
                match a {
                    Arrastre::Punto(_) | Arrastre::Cota(_) if self.arrastro => {
                        self.resolver();
                        self.confirmar();
                    }
                    Arrastre::Ventana(desde) => {
                        self.sel_maquinado = None;
                        let hasta = self.raton;
                        let sumar = self.teclado.mayus;
                        if (hasta.x - desde.x).abs() > 4 || (hasta.y - desde.y).abs() > 4 {
                            self.elegir_ventana(desde, hasta, sumar);
                        } else {
                            // Clic sin arrastrar: el área cerrada de ahí (o nada).
                            let q = self.a_mm(hasta.x, hasta.y);
                            if !self.elegir_area(q, sumar) && !sumar {
                                self.n_sel = 0;
                            }
                        }
                    }
                    _ => {}
                }
                if !matches!(a, Arrastre::Vista(_)) {
                    self.seguir_extrusion();
                }
                self.arrastro = false;
                true
            }
            Evento::MouseAuxClick(_) => {
                self.cancelar();
                true
            }
            Evento::Rueda(d) if self.vista3d => {
                if lienzo.contains(self.raton) {
                    let area = self.util();
                    self.camara.zoom(d, self.raton, area);
                    return true;
                }
                false
            }
            Evento::Rueda(d) => {
                if lienzo.contains(self.raton) {
                    self.zoom(d, self.raton);
                    self.cursor = self.enganchar(self.raton.x, self.raton.y);
                    return true;
                }
                false
            }
            Evento::TeclaPresionada(k) => self.tecla(k),
            _ => false,
        }
    }

    /// Enganche para arrastrar `q`: no se engancha a sí mismo.
    fn enganchar_sin(&self, x: i32, y: i32, q: u16) -> Punto2 {
        let e = self.enganchar(x, y);
        if e.punto == Some(q) { self.a_mm(x, y) } else { e.pos }
    }

    /// Esc: primero la medida, después el paso de la herramienta, después la
    /// herramienta, después la selección.
    fn cancelar(&mut self) {
        if self.esperando_contorno.take().is_some() {
            self.aviso = TextoFijo::vacio();
            return;
        }
        if self.entrada != Entrada::Nada {
            if self.entrada == Entrada::Texto {
                self.n_pasos = 0;
            }
            if matches!(self.entrada, Entrada::Extrusion(_)) && self.bloque.is_some() && self.es_sketch(self.hoja) {
                // Se miraba la vista previa: de vuelta al sketch.
                self.fijar_3d(false);
            }
            self.entrada = Entrada::Nada;
            self.campos.desenfocar(TEXTO);
            self.campos.desenfocar(ALTURA);
            self.proponer("");
        } else if self.n_pasos > 0 {
            self.n_pasos = 0;
        } else if self.herramienta != Herramienta::Seleccionar {
            if self.herramienta == Herramienta::Texto {
                self.capa = self.capa_previa;
            }
            self.herramienta = Herramienta::Seleccionar;
        } else {
            self.n_sel = 0;
        }
        self.aviso = TextoFijo::vacio();
    }

    fn tecla(&mut self, k: u32) -> bool {
        let t = self.teclado;
        if t.ctrl {
            return match t.letra(k) {
                Some('z') if !t.mayus => self.deshacer(),
                Some('z') | Some('y') => self.rehacer(),
                Some('a') => {
                    self.seleccionar_todo();
                    true
                }
                _ => false,
            };
        }
        // Campo de medida abierto.
        if self.entrada == Entrada::Material {
            match k {
                codigo::ENTER | codigo::KP_ENTER => self.aplicar_entrada(),
                codigo::ESC => self.cancelar(),
                codigo::TAB => self.ficha.enfocar((self.ficha.foco + if t.mayus { 2 } else { 1 }) % 3),
                _ => {
                    let i = self.ficha.foco;
                    self.ficha.campos.tecla(i as u8, k, &t);
                }
            }
            return true;
        }
        if self.entrada != Entrada::Nada {
            let texto = matches!(self.entrada, Entrada::Texto | Entrada::EditarTexto(_));
            match k {
                codigo::ENTER | codigo::KP_ENTER => self.aplicar_entrada(),
                codigo::ESC => self.cancelar(),
                codigo::TAB if self.bloque.is_none() && (self.entrada == Entrada::Extrusion(TipoExtrusion::Saliente) || (matches!(self.entrada, Entrada::Extrusion(_)) && self.hoja != 0)) => {
                    self.direccion_extrusion = self.direccion_extrusion.siguiente();
                }
                codigo::TAB if texto => {
                    let altura = self.campos.foco() == Some(ALTURA);
                    self.campos.enfocar(Some(if altura { TEXTO } else { ALTURA }));
                }
                codigo::TAB if self.entrada == Entrada::Herramienta && self.usa_dos_medidas() => {
                    // Del ancho al alto (o de dx a dy): un espacio las separa.
                    if !self.campos.campo(TEXTO).texto().trim_end().contains(' ') && !self.campos.campo(TEXTO).texto().is_empty() {
                        self.campos.tecla(TEXTO, codigo::ESPACIO, &t);
                    }
                }
                _ if texto && self.campos.foco() == Some(ALTURA) => {
                    self.campos.tecla(ALTURA, k, &t);
                }
                _ => {
                    // El valor propuesto se reemplaza con la primera tecla que escribe.
                    if self.reemplazar && !texto && t.caracter(k).is_some() {
                        self.campos.borrar(TEXTO);
                    }
                    self.reemplazar = false;
                    self.campos.tecla(TEXTO, k, &t);
                }
            }
            return true;
        }
        if k == codigo::ESC {
            if self.vista3d && self.esperando_cara != EsperaCara::Nada {
                self.esperando_cara = EsperaCara::Nada;
                self.aviso = TextoFijo::vacio();
            } else if self.vista3d && self.n_sel3d > 0 {
                self.elegir_3d(None, false, Point2D::new(0, 0));
            } else if self.vista3d {
                // Con material no hay a dónde volver: se entra por el árbol o por la cara.
                if self.bloque.is_none() {
                    self.fijar_3d(false);
                }
            } else if self.en_sketch() && !self.en_comando() && self.n_sel == 0 && self.n_pasos == 0 && self.esperando_contorno.is_none() {
                self.terminar_sketch();
            } else {
                self.cancelar();
            }
            return true;
        }
        if k == codigo::SUPRIMIR || k == codigo::RETROCESO {
            if let Some(i) = self.sel_bisel.take() {
                if i < self.n_biseles {
                    self.biseles.copy_within(i + 1..self.n_biseles, i);
                    self.n_biseles -= 1;
                    self.confirmar();
                    self.avisar("Redondeo borrado.", false);
                }
                return true;
            }
            if let Some(i) = self.sel_operacion.take() {
                if i < self.n_operaciones {
                    self.operaciones.copy_within(i + 1..self.n_operaciones, i);
                    self.n_operaciones -= 1;
                    self.confirmar();
                    self.avisar("Operación borrada.", false);
                }
                return true;
            }
            if let Some((h, k)) = self.sel_maquinado.take() {
                self.borrar_maquinado(h, k);
                return true;
            }
            if !self.vista3d || self.bloque.is_none() {
                self.borrar_seleccion();
            }
            return true;
        }
        if matches!(k, codigo::ENTER | codigo::KP_ENTER) {
            return self.editar_elegido();
        }
        // Un número empieza una medida (si la herramienta la usa).
        if let Some(ch) = t.caracter(k) {
            let signo = ch == '-' && self.herramienta.usa_seleccion();
            if (ch.is_ascii_digit() || ch == '.' || ch == ',' || signo) && self.herramienta != Herramienta::Seleccionar && self.n_pasos > 0 {
                self.entrada = Entrada::Herramienta;
                self.proponer("");
                self.campos.enfocar(Some(TEXTO));
                self.campos.tecla(TEXTO, k, &t);
                return true;
            }
        }
        let a = match t.letra(k) {
            Some('s') => Accion::Herr(Herramienta::Seleccionar),
            Some('l') => Accion::Herr(Herramienta::Linea),
            Some('r') => Accion::Herr(Herramienta::Rectangulo),
            Some('c') => Accion::Herr(Herramienta::Circulo),
            Some('a') => Accion::Herr(Herramienta::Arco),
            Some('p') => Accion::Herr(Herramienta::Punto),
            Some('h') => Accion::Horizontal,
            Some('v') => Accion::Vertical,
            Some('e') => Accion::Igual,
            Some('t') => Accion::Tangente,
            Some('o') => Accion::Coincidente,
            Some('m') => Accion::PuntoMedio,
            Some('f') => Accion::Fijar,
            Some('d') => Accion::Cota,
            Some('x') => Accion::Construccion,
            Some('k') => Accion::Herr(Herramienta::Recortar),
            Some('g') => Accion::Empalme,
            Some('j') => Accion::Chaflan,
            Some('u') => Accion::Equidistancia,
            Some('b') => Accion::Extruir,
            Some('w') => Accion::Herr(Herramienta::Mover),
            Some('y') => Accion::Herr(Herramienta::Rotar),
            Some('i') => Accion::Herr(Herramienta::Espejo),
            Some('n') => Accion::CortarExtrusion,
            Some('q') => Accion::Herr(Herramienta::Texto),
            _ => return false,
        };
        self.accion(a);
        true
    }

    /// Elige todas las figuras del croquis.
    pub fn seleccionar_todo(&mut self) {
        self.n_sel = 0;
        for (lugar, e) in self.seleccion.iter_mut().zip(self.croquis.vivos_entidades()) {
            *lugar = Sel::Entidad(e);
            self.n_sel += 1;
        }
    }

    /// Editar lo elegido: el valor de una cota o el contenido de un texto.
    pub fn editar_elegido(&mut self) -> bool {
        match *self.seleccion() {
            [Sel::Restriccion(r)] => {
                self.editar_cota(r);
                true
            }
            [Sel::Entidad(e)] if self.croquis.texto(e).is_some() => {
                let (contenido, altura) = {
                    let t = self.croquis.texto(e).unwrap_or(&self.croquis.textos[0]);
                    (TextoFijo::<96>::de(t.como_str()), t.altura)
                };
                self.abrir_texto(Entrada::EditarTexto(e), contenido.como_str(), altura);
                true
            }
            _ => false,
        }
    }

    /// Botón derecho sobre el dibujo: si lo de abajo no está elegido, pasa a
    /// ser lo elegido. Sobre el fondo no cambia nada.
    pub fn elegir_con_derecho(&mut self, p: Point2D) {
        if self.vista3d {
            if let Some(s) = self.elegible_3d(p) {
                if !self.sel3d[..self.n_sel3d].contains(&s) {
                    self.elegir_3d(Some(s), false, p);
                }
            }
            return;
        }
        if self.en_comando() {
            return;
        }
        if let Some(s) = self.bajo(p.x, p.y) {
            if !self.esta_elegido(s) {
                self.elegir(s, false);
            }
        }
    }

    /// Relaciones y cotas que tienen sentido para lo elegido: `f(acción,
    /// texto, ícono)`. Las ofrecen el botón derecho y el panel de restricciones.
    pub fn relaciones_posibles(&self, mut rel: impl FnMut(Accion, &'static str, Ico)) {
        if let Some(k) = self.clase_relaciones() {
            Self::relaciones_de_clase(k, &mut rel);
        }
        if self.fijar_varios() {
            rel(Accion::Fijar, "Fijar", ic::FIJAR);
        }
    }

    /// Las relaciones de la clase de elección `k` (ver [`Diseno::clase_relaciones`]), en orden
    /// (las mismas que ofrece el menú del botón derecho: lo dice una prueba).
    pub fn relaciones_de_clase(k: u8, mut rel: impl FnMut(Accion, &'static str, Ico)) {
        match Some(k) {
            Some(0) => {
                rel(Accion::Horizontal, "Horizontal", ic::HORIZONTAL);
                rel(Accion::Vertical, "Vertical", ic::VERTICAL);
                rel(Accion::Cota, "Cota", ic::COTA);
            }
            Some(1) => {
                rel(Accion::Paralelo, "Paralela", ic::PARALELO);
                rel(Accion::Perpendicular, "Perpendicular", ic::PERPENDICULAR);
                rel(Accion::Igual, "Igual", ic::IGUAL);
                rel(Accion::Cota, "Cota (ángulo o distancia)", ic::COTA);
            }
            Some(2) => {
                rel(Accion::Cota, "Cota (diámetro o radio)", ic::COTA);
                rel(Accion::CotaH, "Cota horizontal (centro desde el cero)", ic::COTA_H);
                rel(Accion::CotaV, "Cota vertical (centro desde el cero)", ic::COTA_V);
            }
            Some(3) => {
                rel(Accion::Concentrico, "Concéntrica", ic::CONCENTRICO);
                rel(Accion::Igual, "Igual", ic::IGUAL);
                rel(Accion::Tangente, "Tangente", ic::TANGENTE);
            }
            Some(4) => {
                rel(Accion::Tangente, "Tangente", ic::TANGENTE);
                rel(Accion::Cota, "Cota (del centro a la línea)", ic::COTA);
                rel(Accion::CotaH, "Cota horizontal (centro desde la línea)", ic::COTA_H);
                rel(Accion::CotaV, "Cota vertical (centro desde la línea)", ic::COTA_V);
            }
            Some(5) => {
                rel(Accion::Fijar, "Fijar", ic::FIJAR);
            }
            Some(6) => {
                rel(Accion::Horizontal, "Horizontal", ic::HORIZONTAL);
                rel(Accion::Vertical, "Vertical", ic::VERTICAL);
                rel(Accion::Coincidente, "Coincidente", ic::COINCIDENTE);
                rel(Accion::Cota, "Cota", ic::COTA);
                rel(Accion::CotaH, "Cota horizontal", ic::COTA_H);
                rel(Accion::CotaV, "Cota vertical", ic::COTA_V);
            }
            Some(7) => {
                rel(Accion::Coincidente, "Coincidente", ic::COINCIDENTE);
                rel(Accion::PuntoMedio, "Punto medio", ic::PUNTO_MEDIO);
                rel(Accion::Cota, "Cota", ic::COTA);
            }
            Some(8) => {
                rel(Accion::Coincidente, "Coincidente", ic::COINCIDENTE);
                rel(Accion::CotaH, "Cota horizontal (al centro)", ic::COTA_H);
                rel(Accion::CotaV, "Cota vertical (al centro)", ic::COTA_V);
            }
            Some(9) => {
                rel(Accion::Simetrico, "Simétrica", ic::SIMETRICO);
            }
            _ => {}
        }
    }

    /// La clase de lo elegido para las relaciones (0 a 9, en el orden de
    /// [`Diseno::relaciones_posibles`]): una línea, dos líneas, una curva, dos curvas, una
    /// línea y una curva, un punto, dos puntos, un punto y una línea, un punto y una curva, dos
    /// puntos y una línea. `None` si no hay relaciones para lo elegido.
    pub fn clase_relaciones(&self) -> Option<u8> {
        if self.n_sel == 0 || self.en_comando() {
            return None;
        }
        let (_, np) = self.puntos_sel();
        let (e, ne) = self.entidades_sel();
        let nr = self.n_sel - np - ne;
        if nr != 0 || ne > 4 {
            return None;
        }
        let ents = &e[..ne];
        let nl = ents.iter().filter(|&&x| self.es_linea(x)).count();
        let nc = ents.iter().filter(|&&x| self.es_curva(x)).count();
        match (np, nl, nc, ne) {
            (0, 1, 0, 1) => Some(0),
            (0, 2, 0, 2) => Some(1),
            (0, 0, 1, 1) => Some(2),
            (0, 0, 2, 2) => Some(3),
            (0, 1, 1, 2) => Some(4),
            (1, 0, 0, 0) => Some(5),
            (2, 0, 0, 0) => Some(6),
            (1, 1, 0, 1) => Some(7),
            (1, 0, 1, 1) => Some(8),
            (2, 1, 0, 1) => Some(9),
            _ => None,
        }
    }

    /// ¿Se puede fijar todo lo elegido junto? (Varios puntos solos.)
    pub fn fijar_varios(&self) -> bool {
        if self.n_sel == 0 || self.en_comando() {
            return false;
        }
        let (_, np) = self.puntos_sel();
        let (_, ne) = self.entidades_sel();
        let nr = self.n_sel - np - ne;
        nr == 0 && np > 1 && ne == 0
    }

    /// Restricciones ya puestas que tocan lo elegido: `f(número, nombre, ícono)`.
    /// Una línea elegida trae también las de sus dos extremos juntos
    /// (horizontal, vertical, cotas de largo).
    pub fn restricciones_puestas(&self, mut f: impl FnMut(u16, &'static str, Ico)) {
        let c = &*self.croquis;
        for r in c.vivas_restricciones() {
            let t = c.restricciones[r as usize].tipo;
            let toca = self.seleccion().iter().any(|s| match *s {
                Sel::Restriccion(x) => x == r,
                Sel::Punto(p) => t.usa_punto(p),
                Sel::Entidad(e) => t.usa_entidad(e) || c.extremos(e).is_some_and(|(a, b)| self.es_linea(e) && t.usa_punto(a) && t.usa_punto(b)),
            });
            if toca {
                f(r, t.nombre(), icono_restriccion(&t));
            }
        }
    }

    /// Quita la restricción `r` (la figura queda donde está).
    pub fn quitar_restriccion(&mut self, r: u16) -> bool {
        if !self.croquis.vivas_restricciones().any(|x| x == r) {
            return false;
        }
        // Que no quede elegida una restricción que ya no está.
        let mut n = 0;
        for k in 0..self.n_sel {
            if self.seleccion[k] != Sel::Restriccion(r) {
                self.seleccion[n] = self.seleccion[k];
                n += 1;
            }
        }
        self.n_sel = n;
        self.intentar(
            |c| {
                c.quitar_restriccion(r);
                true
            },
            "",
        )
    }

    /// ¿Se está dibujando en 2D (un sketch, o un croquis sin material)?
    pub fn dibujando_croquis(&self) -> bool {
        !self.vista3d && (self.bloque.is_none() || self.en_sketch())
    }

    /// Qué se cumple para el menú del botón derecho según lo elegido (bit n = la condición n
    /// de `contextual::c`) y su título. Las órdenes de cada situación están en la tabla
    /// (`contextual::MENUS`).
    pub fn contexto(&self) -> (u128, TextoFijo<48>) {
        use crate::contextual::c;
        let b = |n: u32, si: bool| if si { 1u128 << n } else { 0 };
        let mut titulo: TextoFijo<48> = TextoFijo::vacio();
        if self.en_comando() {
            titulo.agregar(self.titulo_comando().0);
            return (b(c::EN_COMANDO, true), titulo);
        }
        if self.vista3d && self.bloque.is_some() {
            if let Some(&s) = self.sel3d[..self.n_sel3d].first() {
                titulo = TextoFijo::de(self.describir_3d(s, self.pos3d[0]).como_str());
                return match s {
                    Sel3::Cara(f) => {
                        let de_sketch = matches!(self.origen_cara(f), Some((h, ..)) if h != HOJA_BLOQUE);
                        (b(c::CARA_CON_BLOQUE, true) | b(c::CARA_DE_SKETCH, de_sketch) | b(c::CARA_DEL_BLOQUE, !de_sketch), titulo)
                    }
                    Sel3::Arista(..) => (b(c::ARISTA_CON_BLOQUE, true), titulo),
                };
            }
            titulo.agregar("Trabajo");
            return (b(c::TRABAJO, true), titulo);
        }
        if self.vista3d {
            if self.n_sel3d > 0 {
                titulo = if self.n_sel3d == 1 {
                    let d = self.describir_3d(self.sel3d[0], self.pos3d[0]);
                    TextoFijo::de(d.como_str())
                } else {
                    let mut t: TextoFijo<48> = TextoFijo::vacio();
                    let _ = write!(t, "{} elementos", self.n_sel3d);
                    t
                };
                let plana = |(h, _, c): (usize, usize, u32)| c < 2 || (Self::es_lado(c) && matches!(self.croquis_de_hoja(h).forma((c - 2) as u16), Forma::Linea { .. }));
                let cara_plana = matches!(self.sel3d[0], Sel3::Cara(f) if self.origen_cara(f).is_some_and(plana));
                let mut cs = [0u8; crate::masa::MAX_CUERPOS];
                let dos = self.cuerpos_elegidos(&mut cs) >= 2;
                let arista = self.sel3d[..self.n_sel3d].iter().any(|s| matches!(s, Sel3::Arista(..)));
                return (b(c::SEL_3D, true) | b(c::CARA_PLANA, cara_plana) | b(c::DOS_CUERPOS, dos) | b(c::HAY_ARISTA, arista), titulo);
            }
            titulo.agregar("Pieza 3D");
            return (b(c::PIEZA_3D, true) | b(c::HAY_OCULTOS, self.mascara_ocultos() != 0), titulo);
        }
        if self.n_sel == 0 {
            let _ = write!(titulo, "Croquis en {}", self.nombre_hoja(self.hoja).como_str());
            let hay = self.hay_contorno();
            let bloque = self.bloque.is_some();
            return (b(c::CROQUIS, true) | b(c::CON_BLOQUE, bloque) | b(c::BLOQUE_Y_CONTORNO, bloque && hay) | b(c::SIN_BLOQUE_Y_CONTORNO, !bloque && hay), titulo);
        }
        let (_, np) = self.puntos_sel();
        let (e, ne) = self.entidades_sel();
        let nr = self.n_sel - np - ne;
        let ents = &e[..ne.min(4)];
        let nl = ents.iter().filter(|&&x| self.es_linea(x)).count();
        // Título: qué hay elegido.
        let nombre = |n: usize, uno: &'static str, varios: &'static str| if n == 1 { uno } else { varios };
        match (np, ne, nr) {
            (0, 0, n) => {
                let _ = write!(titulo, "{} {}", n, nombre(n, "cota o relación", "cotas o relaciones"));
            }
            (0, n, 0) if nl == n.min(4) && ne <= 4 => {
                let _ = write!(titulo, "{} {}", n, nombre(n, "línea", "líneas"));
            }
            (n, 0, 0) => {
                let _ = write!(titulo, "{} {}", n, nombre(n, "punto", "puntos"));
            }
            _ => {
                let _ = write!(titulo, "{} elementos", self.n_sel);
            }
        }
        if nr == self.n_sel {
            return (b(c::COTAS, true) | b(c::UNA_SOLA, self.n_sel == 1), titulo);
        }
        let mut cond = b(c::ELEMENTOS, true);
        // Relaciones y cotas que tienen sentido para lo elegido (las mismas del panel).
        if let Some(k) = self.clase_relaciones() {
            cond |= b(c::REL_0 + k as u32, true);
        }
        cond |= b(c::FIJAR_VARIOS, self.fijar_varios());
        cond |= b(c::ESQUINAS, nr == 0 && ne <= 4 && self.esquinas_sel(&mut [0u16; SELECCION_MAX]) > 0);
        let mut cont = [0u16; SELECCION_MAX];
        let contorno = ne > 0 && ne == self.n_sel && self.contornos_sel(&mut cont).is_some_and(|n| n > 0);
        let bloque = self.bloque.is_some();
        cond |= b(c::CONTORNO_CON_BLOQUE, contorno && bloque) | b(c::CONTORNO_SIN_BLOQUE, contorno && !bloque);
        cond |= b(c::SOLO_ENTIDADES, ne > 0 && ne == self.n_sel);
        cond |= b(c::HAY_FIGURAS, self.figuras_sel(&mut [0u16; SELECCION_MAX]) > 0);
        cond |= b(c::UN_TEXTO, ne == 1 && np == 0 && self.croquis.texto(e[0]).is_some());
        (cond, titulo)
    }

    /// ¿El diseño quiere el teclado entero (campo de medida abierto)?
    pub fn escribiendo(&self) -> bool {
        self.entrada != Entrada::Nada
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = area;
        let lienzo = self.lienzo();
        self.dibujar_panel(s, p);

        // Lienzo.
        s.fill_rect(lienzo, p.vista);
        let sl = s.con_recorte(lienzo);
        if self.vista3d {
            let util = self.util();
            self.preparar_3d(util);
            self.dibujar_3d(&sl, p, util);
        } else {
            self.dibujar_grilla(&sl, p, lienzo);
            self.dibujar_referencias(&sl, p, lienzo);
            self.dibujar_area_bajo_raton(&sl, p, lienzo);
            self.dibujar_figuras(&sl, p, lienzo);
            self.dibujar_etiquetas_extrusion(&sl, p, lienzo);
            self.dibujar_restricciones(&sl, p, lienzo);
            self.dibujar_vista_previa(&sl, p, lienzo);
            self.dibujar_medida_en_cursor(&sl, p);
        }
        self.dibujar_triedro(&sl, p, lienzo);
        if self.ventana.activo() {
            self.ventana.dibujar(&sl, self.raton, p.acento);
        }
        // Los carteles: lo que espera el comando y, donde se está mirando, si la pieza quedó a
        // medias (no puede pasar por entera).
        let (pedido, ventana, incompleta) = (self.pedido(), self.ventana.activo(), self.pieza_incompleta());
        self.carteles.dibujar(s, p, lienzo, pedido, ventana, incompleta);
        if self.en_comando() {
            self.dibujar_listas_panel(s, p);
        }
    }

    /// Lo que espera el comando: el cartel de arriba del lienzo.
    fn pedido(&self) -> Option<&'static str> {
        let trabajo = self.bloque.is_some();
        let texto = match (self.esperando_contorno, self.esperando_cara) {
            (_, EsperaCara::Sketch(_)) if self.vista3d => "Sketch: clic en una cara del material  (Esc cancela)",
            _ if self.vista3d => return None,
            (Some(TipoExtrusion::Saliente), _) if trabajo => "Cortar alrededor: clic adentro del contorno  (Esc cancela)",
            (Some(_), _) if trabajo => "Cortar adentro: clic adentro del contorno  (Esc cancela)",
            (Some(TipoExtrusion::Saliente), _) => "Extruir: clic adentro del contorno  (Esc cancela)",
            (Some(_), _) => "Cortar: clic adentro del contorno  (Esc cancela)",
            _ => return None,
        };
        Some(texto)
    }

    /// Con Elegir, el área cerrada bajo el ratón (si no hay una figura) se
    /// ilumina apenas: es la que elige un clic.
    fn dibujar_area_bajo_raton(&self, s: &Surface, p: &Paleta, area: Rect) {
        if !self.sobre_lienzo || self.herramienta != Herramienta::Seleccionar || self.arrastre != Arrastre::Nada {
            return;
        }
        if self.bajo(self.raton.x, self.raton.y).is_some() {
            return;
        }
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let Some((_, np)) = self.area_en(self.a_mm(self.raton.x, self.raton.y), &mut pol) else { return };
        let mut sp = [(0i32, 0i32); MAX_POLIGONO];
        for k in 0..np {
            let (x, y) = self.a_pantalla(pol[k]);
            sp[k] = (x.clamp(-100_000, 100_000) as i32, y.clamp(-100_000, 100_000) as i32);
        }
        rellenar(s, &sp[..np], mezclar(Rgb::new(90, 160, 255), p.vista, 40), area);
    }

    /// Lo extruido en los otros planos, proyectado (tenue) sobre el plano de
    /// trabajo, para saber dónde dibujar.
    fn dibujar_referencias(&self, s: &Surface, p: &Paleta, area: Rect) {
        let color = mezclar(Rgb::new(150, 170, 200), p.vista, 160);
        let estilo = Some(LineStyle::Dashed { dash: 4, gap: 3 });
        let actual = self.soporte(self.hoja);
        if let Some((lo, hi)) = self.silueta_bloque() {
            // El material, visto desde esta cara.
            let borde = mezclar(Rgb::new(214, 168, 112), p.vista, 230);
            let q = [lo, Punto2::new(hi.x, lo.y), hi, Punto2::new(lo.x, hi.y)];
            for k in 0..4 {
                self.linea(s, q[k], q[(k + 1) % 4], None, borde, area);
            }
        }
        for h in 0..self.n_hojas {
            if h == self.hoja || (self.bloque.is_some() && !self.es_sketch(h)) {
                continue;
            }
            let c = self.croquis_de_hoja(h);
            let sp = self.soporte(h);
            for i in 0..c.n_extrusiones {
                if !c.extrusion_valida(i) {
                    continue;
                }
                let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
                let Some(nt) = extrusion::contorno(c, c.extrusiones[i].semilla, &mut tramos) else { continue };
                let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
                let np = extrusion::poligono(c, &tramos[..nt], &mut pol);
                let (z0, z1) = self.rango_de(h, i);
                let llevar = |q: Punto2, w: Q64| actual.local(sp.mundo(q, w));
                for k in 0..np {
                    let (a, b) = (pol[k], pol[(k + 1) % np]);
                    for w in [z0, z1] {
                        self.linea(s, llevar(a, w), llevar(b, w), estilo, color, area);
                    }
                }
                for t in &tramos[..nt] {
                    if let Some((a, b)) = c.extremos(t.e) {
                        let q = c.p(if t.adelante { a } else { b });
                        self.linea(s, llevar(q, z0), llevar(q, z1), estilo, color, area);
                    }
                }
            }
        }
    }

    /// Altura de cada contorno extruido, junto a su figura semilla.
    fn dibujar_etiquetas_extrusion(&self, s: &Surface, p: &Paleta, area: Rect) {
        let c = &*self.croquis;
        for i in 0..c.n_extrusiones {
            if !c.extrusion_valida(i) {
                continue;
            }
            let x = c.extrusiones[i];
            let base = match c.forma(x.semilla) {
                Forma::Linea { a, b } => punto_medio(c.p(a), c.p(b)),
                Forma::Circulo { c: cc, r } => c.p(cc) - Punto2::new(Q64::CERO, r),
                Forma::Arco { c: cc, .. } => c.p(cc),
                _ => continue,
            };
            let mut t: TextoFijo<32> = TextoFijo::vacio();
            if self.bloque.is_some() {
                t = self.nombre_maquinado(self.hoja, i);
            } else {
                t.agregar(match (x.tipo, x.direccion) {
                    (TipoExtrusion::Corte, _) => "corte ",
                    (_, Direccion::Positiva) => "+",
                    (_, Direccion::Negativa) => "−",
                    (_, Direccion::Simetrica) => "±",
                });
                t.agregar(texto_q(x.distancia, 2).como_str());
            }
            let (px, py) = self.a_pantalla(base);
            if !area.contains(Point2D::new(px as i32, py as i32)) {
                continue;
            }
            let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32 + 8;
            let caja = Rect::new(px as i32 - w / 2, py as i32 + 6, w as u32, 18);
            // En un trabajo todo corta: el rojo queda para los errores.
            let color = if self.bloque.is_some() {
                Rgb::new(214, 168, 112)
            } else if x.tipo == TipoExtrusion::Corte {
                Rgb::new(230, 90, 80)
            } else {
                Rgb::new(90, 190, 120)
            };
            s.fill_rounded_rect(caja, 4, mezclar(color, p.vista, 70));
            dibujar_texto_con(s, caja.x + 4, caja.y + 1, t.como_str(), &Fuente::PEQUENA, color);
        }
    }

    // ── Vista 3D ─────────────────────────────────────────────────────

    fn proyectar(&self, q: Punto2, z: Q64, area: Rect) -> (i64, i64) {
        self.camara.proyectar(self.plano_proy.get().mundo(q, z), area)
    }

    fn linea3d(&self, s: &Surface, a: Punto2, za: Q64, b: Punto2, zb: Q64, color: Rgb, area: Rect) {
        if let Some(((x0, y0), (x1, y1))) = recortar(self.proyectar(a, za, area), self.proyectar(b, zb, area), area) {
            s.draw_line(x0, y0, x1, y1, color);
        }
    }

    /// Trazo del croquis sobre un plano z.
    fn trazo3d(&self, s: &Surface, t: Trazo, z: Q64, color: Rgb, area: Rect) {
        match t {
            Trazo::Linea { a, b } => self.linea3d(s, a, z, b, z, color, area),
            Trazo::Arco { c, r, ang, barrido } => {
                let n = (barrido.mul(Q64::de_entero(24)).dividir(Q64::PI).unwrap_or(Q64::UNO).redondear()).clamp(4, 96);
                let mut ant = c.polar(r, ang);
                for k in 1..=n {
                    let q = c.polar(r, ang + barrido.mul(Q64::de_fraccion(k, n)));
                    self.linea3d(s, ant, z, q, z, color, area);
                    ant = q;
                }
            }
            Trazo::Punto(q) => {
                let (x, y) = self.proyectar(q, z, area);
                s.fill_rect(Rect::new(x as i32 - 1, y as i32 - 1, 3, 3), color);
            }
        }
    }

    fn dibujar_3d(&self, s: &Surface, p: &Paleta, area: Rect) {
        let caja = self.caja3d();
        self.plano_proy.set(Soporte::de(Plano::Superior));
        // Grilla del plano superior (z = 0) y ejes.
        let fina = mezclar(p.texto, p.vista, if p.oscura { 22 } else { 28 });
        let ancho = (caja.max.x - caja.min.x).max(caja.max.y - caja.min.y).max(Q64::de_entero(10));
        let paso = [1i64, 5, 10, 50, 100, 500, 1000].iter().copied().find(|&k| Q64::de_entero(k * 12) >= ancho).unwrap_or(1000);
        let paso_q = Q64::de_entero(paso);
        let (x0, x1) = (Q64::de_entero((caja.min.x.piso() / paso - 2) * paso), Q64::de_entero((caja.max.x.piso() / paso + 3) * paso));
        let (y0, y1) = (Q64::de_entero((caja.min.y.piso() / paso - 2) * paso), Q64::de_entero((caja.max.y.piso() / paso + 3) * paso));
        let mut x = x0;
        while x <= x1 {
            self.linea3d(s, Punto2::new(x, y0), Q64::CERO, Punto2::new(x, y1), Q64::CERO, fina, area);
            x += paso_q;
        }
        let mut y = y0;
        while y <= y1 {
            self.linea3d(s, Punto2::new(x0, y), Q64::CERO, Punto2::new(x1, y), Q64::CERO, fina, area);
            y += paso_q;
        }
        let eje = Q64::de_entero(40).dividir(self.camara.escala).unwrap_or(Q64::UNO);
        self.linea3d(s, Punto2::ORIGEN, Q64::CERO, Punto2::new(eje, Q64::CERO), Q64::CERO, Rgb::new(220, 80, 70), area);
        self.linea3d(s, Punto2::ORIGEN, Q64::CERO, Punto2::new(Q64::CERO, eje), Q64::CERO, Rgb::new(90, 180, 90), area);
        self.linea3d(s, Punto2::ORIGEN, Q64::CERO, Punto2::ORIGEN, eje, Rgb::new(90, 140, 230), area);
        if self.ejes_largos {
            // F9: los tres ejes del mundo más allá del borde de la vista.
            let l = Q64::de_entero(area.w as i64 + area.h as i64).dividir(self.camara.escala).unwrap_or(Q64::de_entero(10_000));
            let l = l + (self.camara.objetivo - Punto3::ORIGEN).longitud();
            let (o, mx, px) = (Q64::CERO, -l, l);
            self.linea3d(s, Punto2::new(mx, o), o, Punto2::new(px, o), o, Rgb::new(220, 80, 70), area);
            self.linea3d(s, Punto2::new(o, mx), o, Punto2::new(o, px), o, Rgb::new(90, 180, 90), area);
            self.linea3d(s, Punto2::ORIGEN, mx, Punto2::ORIGEN, px, Rgb::new(90, 140, 230), area);
        }
        if self.gnomones {
            self.gnomon_3d(s, Punto3::ORIGEN, [Vector3::X, Vector3::Y, Vector3::Z], "Cero", area);
            let sp = self.soporte(self.hoja);
            if sp.o != Punto3::ORIGEN || sp.u != Vector3::X || sp.v != Vector3::Y {
                self.gnomon_3d(s, sp.o, [sp.u, sp.v, sp.w], "Plano constr.", area);
            }
        }
        if let Some(b) = self.bloque {
            // El material en bruto: se ve de dónde salió lo que queda (lo tapa la pieza).
            let color = mezclar(Rgb::new(214, 168, 112), p.vista, 190);
            let (o, l) = (Punto2::ORIGEN, Punto2::new(b.largo, b.ancho));
            let q = [o, Punto2::new(l.x, o.y), l, Punto2::new(o.x, l.y)];
            for k in 0..4 {
                for z in [Q64::CERO, b.espesor] {
                    self.linea3d(s, q[k], z, q[(k + 1) % 4], z, color, area);
                }
                self.linea3d(s, q[k], Q64::CERO, q[k], b.espesor, color, area);
            }
        }
        self.componer_3d(s, p);
        let (_, _, hacia) = self.camara.ejes();
        for h in 0..self.n_hojas {
            if self.bloque.is_some() && !self.es_sketch(h) {
                continue;
            }
            let sp = self.soporte(h);
            if self.bloque.is_some() && self.estilo == EstiloVista::Solido && sp.w.punto(&hacia) <= Q64::CERO {
                continue; // su cara mira para el otro lado
            }
            self.plano_proy.set(sp);
            self.dibujar_3d_plano(s, p, h, area);
        }
        self.plano_proy.set(Soporte::de(Plano::Superior));
        // Resumen.
        let mut t: TextoFijo<96> = TextoFijo::vacio();
        if let Some(b) = self.bloque {
            let v = |q| texto_q(q, 2);
            let _ = write!(t, "{}  {} × {} × {} mm", b.material(), v(b.largo).como_str(), v(b.ancho).como_str(), v(b.espesor).como_str());
            dibujar_texto_con(s, area.x + 12, area.y + 12, t.como_str(), &Fuente::PEQUENA, p.texto);
            return;
        }
        let c = self.croquis_de(Plano::Superior);
        match c.alturas_pieza() {
            Some((lo, hi)) => {
                let _ = write!(t, "Espesor de la pieza: {} mm", texto_q(hi - lo, 2).como_str());
            }
            None => t.agregar("Sin extrusiones: elegí un contorno cerrado y Extruir (B)."),
        }
        dibujar_texto_con(s, area.x + 12, area.y + 12, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
    }

    /// Lo de un plano en 3D: sus extrusiones y el croquis sin extruir.
    fn dibujar_3d_plano(&self, s: &Surface, p: &Paleta, pl: usize, area: Rect) {
        let c = self.croquis_de_hoja(pl);
        // El croquis que no está extruido va sobre la cara de arriba de la
        // pieza (ahí se graba), o sobre el plano si no hay pieza; al final.
        let tenue = mezclar(p.texto, p.vista, 170);
        let mut extruida = [false; MAX_ENTIDADES];
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        for i in 0..c.n_extrusiones {
            if c.extrusiones[i].viva {
                if let Some(n) = extrusion::contorno(c, c.extrusiones[i].semilla, &mut tramos) {
                    for t in &tramos[..n] {
                        extruida[t.e as usize] = true;
                    }
                }
            }
        }
        // Extrusiones: salientes de la más baja a la más alta, después los cortes.
        let mut orden = [0usize; extrusion::MAX_EXTRUSIONES];
        let mut n = 0;
        for i in 0..c.n_extrusiones {
            if c.extrusion_valida(i) {
                orden[n] = i;
                n += 1;
            }
        }
        let clave = |i: usize| (c.extrusiones[i].tipo == TipoExtrusion::Corte, self.rango_de(pl, i).1);
        for a in 1..n {
            let mut b = a;
            while b > 0 && clave(orden[b]) < clave(orden[b - 1]) {
                orden.swap(b, b - 1);
                b -= 1;
            }
        }
        let tope = c.alturas_pieza().map(|(_, hi)| hi);
        // En la vista sólida las aristas salen de la imagen sombreada.
        if self.estilo != EstiloVista::Solido {
            for &i in &orden[..n] {
                self.dibujar_solido(s, p, c, i, self.rango_de(pl, i), area);
            }
        }
        let z = if pl == 0 { tope.unwrap_or(Q64::CERO) } else { Q64::CERO };
        for e in c.vivos_entidades() {
            if !extruida[e as usize] && !c.entidades[e as usize].construccion {
                c.trazos_de(e, |t| self.trazo3d(s, t, z, tenue, area));
            }
        }
    }

    /// Aristas de un contorno extruido: las de arriba, las de abajo y las
    /// verticales en las uniones de las figuras.
    fn dibujar_solido(&self, s: &Surface, p: &Paleta, c: &Croquis, i: usize, (z0, z1): (Q64, Q64), area: Rect) {
        let x = c.extrusiones[i];
        let mut tramos = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let Some(nt) = extrusion::contorno(c, x.semilla, &mut tramos) else { return };
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let np = extrusion::poligono(c, &tramos[..nt], &mut pol);
        if np < 3 {
            return;
        }
        let corte = x.tipo == TipoExtrusion::Corte;
        // Solo aristas: en transparente el relleno ya viene sombreado.
        let arista = if corte {
            Rgb::new(230, 90, 80)
        } else if p.oscura {
            Rgb::new(200, 225, 255)
        } else {
            Rgb::new(30, 60, 110)
        };
        let abajo = mezclar(arista, p.vista, 120);
        for k in 0..np {
            let (a, b) = (pol[k], pol[(k + 1) % np]);
            self.linea3d(s, a, z0, b, z0, abajo, area);
        }
        for k in 0..np {
            let (a, b) = (pol[k], pol[(k + 1) % np]);
            self.linea3d(s, a, z1, b, z1, arista, area);
        }
        // Verticales: en las uniones de las figuras (y cuatro en un círculo).
        for t in &tramos[..nt] {
            match c.forma(t.e) {
                Forma::Circulo { c: cc, r } => {
                    for k in 0..4 {
                        let q = c.p(cc).polar(r, Q64::PI_2.mul(Q64::de_entero(k)));
                        self.linea3d(s, q, z0, q, z1, arista, area);
                    }
                }
                _ => {
                    if let Some((a, b)) = c.extremos(t.e) {
                        let q = c.p(if t.adelante { a } else { b });
                        self.linea3d(s, q, z0, q, z1, arista, area);
                    }
                }
            }
        }
    }

    fn linea(&self, s: &Surface, a: Punto2, b: Punto2, estilo: Option<LineStyle>, color: Rgb, r: Rect) {
        if let Some(((x0, y0), (x1, y1))) = recortar(self.a_pantalla(a), self.a_pantalla(b), r) {
            match estilo {
                Some(e) => s.draw_line_styled(x0, y0, x1, y1, e, color),
                None => s.draw_line(x0, y0, x1, y1, color),
            }
        }
    }

    /// Línea de 2 px (para lo elegido).
    fn linea_gruesa(&self, s: &Surface, a: Punto2, b: Punto2, color: Rgb, r: Rect) {
        let (pa, pb) = (self.a_pantalla(a), self.a_pantalla(b));
        let vertical = (pb.1 - pa.1).abs() > (pb.0 - pa.0).abs();
        for d in 0..2 {
            let (oa, ob) = if vertical { ((pa.0 + d, pa.1), (pb.0 + d, pb.1)) } else { ((pa.0, pa.1 + d), (pb.0, pb.1 + d)) };
            if let Some(((x0, y0), (x1, y1))) = recortar(oa, ob, r) {
                s.draw_line(x0, y0, x1, y1, color);
            }
        }
    }

    fn arco(&self, s: &Surface, c: Punto2, r: Q64, ini: Q64, barrido: Q64, estilo: Option<LineStyle>, grueso: bool, color: Rgb, area: Rect) {
        let r_px = r.mul(self.escala).redondear().max(1);
        let n = ((r_px as i64 * barrido.redondear().max(1) / 3).clamp(12, 360)) as i64;
        let mut ant = c.polar(r, ini);
        for i in 1..=n {
            let ang = ini + barrido.mul(Q64::de_fraccion(i, n));
            let q = c.polar(r, ang);
            if grueso {
                self.linea_gruesa(s, ant, q, color, area);
            } else {
                self.linea(s, ant, q, estilo, color, area);
            }
            ant = q;
        }
    }

    /// Dibuja un trazo (de un texto o una vista previa).
    fn trazo(&self, s: &Surface, t: Trazo, estilo: Option<LineStyle>, grueso: bool, color: Rgb, area: Rect) {
        match t {
            Trazo::Linea { a, b } => {
                if grueso {
                    self.linea_gruesa(s, a, b, color, area);
                } else {
                    self.linea(s, a, b, estilo, color, area);
                }
            }
            Trazo::Arco { c, r, ang, barrido } => self.arco(s, c, r, ang, barrido, estilo, grueso, color, area),
            Trazo::Punto(q) => {
                let (x, y) = self.a_pantalla(q);
                s.fill_rect(Rect::new(x as i32 - 1, y as i32 - 1, 3, 3), color);
            }
        }
    }

    /// Nombre del eje horizontal (`true`) o vertical de la hoja: el del mundo al que más se parece.
    fn letra_eje(&self, horizontal: bool) -> &'static str {
        let sp = self.soporte(self.hoja);
        let v = if horizontal { sp.u } else { sp.v };
        let (x, y, z) = (v.x.abs(), v.y.abs(), v.z.abs());
        let neg = |q: Q64| q < Q64::CERO;
        if x >= y && x >= z {
            if neg(v.x) { "-X" } else { "X" }
        } else if y >= z {
            if neg(v.y) { "-Y" } else { "Y" }
        } else if neg(v.z) {
            "-Z"
        } else {
            "Z"
        }
    }

    /// Gnomón en 3D: tres flechas de `largo` píxeles desde `o` y su nombre.
    fn gnomon_3d(&self, s: &Surface, o: Punto3, ejes: [Vector3; 3], nombre: &str, area: Rect) {
        let largo = Q64::de_entero(56).dividir(self.camara.escala).unwrap_or(Q64::UNO);
        let colores = [Rgb::new(230, 85, 75), Rgb::new(100, 195, 100), Rgb::new(95, 145, 240)];
        let (ox, oy) = self.camara.proyectar(o, area);
        for k in 0..3 {
            let (x, y) = self.camara.proyectar(o + ejes[k].escalar(largo), area);
            if let Some(((a, b), (c, d))) = recortar((ox, oy), (x, y), area) {
                s.draw_line(a, b, c, d, colores[k]);
                s.draw_line(a + 1, b, c + 1, d, colores[k]);
            }
            let (lx, ly) = (x.clamp(-100_000, 100_000) as i32, y.clamp(-100_000, 100_000) as i32);
            dibujar_texto_con(s, lx + 3, ly - 8, ["X", "Y", "Z"][k], &Fuente::PEQUENA, colores[k]);
        }
        let (ox, oy) = (ox.clamp(-100_000, 100_000) as i32, oy.clamp(-100_000, 100_000) as i32);
        dibujar_texto_con(s, ox + 6, oy + 4, nombre, &Fuente::PEQUENA, colores[2]);
    }

    fn dibujar_grilla(&self, s: &Surface, p: &Paleta, area: Rect) {
        // Paso de grilla: 1, 5, 10, 50, 100… mm, que quede a ≥ 12 px.
        let pasos = [1i64, 5, 10, 50, 100, 500, 1000, 5000];
        let paso = pasos.iter().copied().find(|&k| Q64::de_entero(k).mul(self.escala) >= Q64::de_entero(12)).unwrap_or(10_000);
        let lo = self.a_mm(area.x, area.bottom() as i32);
        let hi = self.a_mm(area.right() as i32, area.y);
        let fina = mezclar(p.texto, p.vista, if p.oscura { 18 } else { 22 });
        let gruesa = mezclar(p.texto, p.vista, if p.oscura { 36 } else { 44 });
        let x0 = lo.x.piso().div_euclid(paso) * paso;
        let mut x = x0;
        let mut guarda = 0;
        while Q64::de_entero(x) <= hi.x && guarda < 2000 {
            let col = if x % (paso * 10) == 0 { gruesa } else { fina };
            let (sx, _) = self.a_pantalla(Punto2::new(Q64::de_entero(x), Q64::CERO));
            s.fill_rect(Rect::new(sx as i32, area.y, 1, area.h), col);
            x += paso;
            guarda += 1;
        }
        let mut y = lo.y.piso().div_euclid(paso) * paso;
        guarda = 0;
        while Q64::de_entero(y) <= hi.y && guarda < 2000 {
            let col = if y % (paso * 10) == 0 { gruesa } else { fina };
            let (_, sy) = self.a_pantalla(Punto2::new(Q64::CERO, Q64::de_entero(y)));
            s.fill_rect(Rect::new(area.x, sy as i32, area.w, 1), col);
            y += paso;
            guarda += 1;
        }
        // Ejes en el origen.
        let (ox, oy) = self.a_pantalla(Punto2::ORIGEN);
        let (rojo, verde) = match self.plano() {
            Plano::Superior => (Rgb::new(220, 80, 70), Rgb::new(90, 180, 90)), // X, Y
            Plano::Frontal => (Rgb::new(220, 80, 70), Rgb::new(90, 140, 230)), // X, Z
            Plano::Lateral => (Rgb::new(90, 180, 90), Rgb::new(90, 140, 230)), // Y, Z
        };
        if let Some(((a, b), (c, d))) = recortar((ox, oy), (ox + 40, oy), area) {
            s.draw_line(a, b, c, d, rojo);
        }
        if let Some(((a, b), (c, d))) = recortar((ox, oy), (ox, oy - 40), area) {
            s.draw_line(a, b, c, d, verde);
        }
        s.fill_rect(Rect::new(ox as i32 - 2, oy as i32 - 2, 5, 5), p.texto_tenue);
        if self.ejes_largos {
            // F9: los ejes del plano de lado a lado (el origen puede quedar fuera).
            let (x0, x1) = (area.x as i64, area.right() as i64);
            let (y0, y1) = (area.y as i64, area.bottom() as i64);
            if let Some(((a, b), (c, d))) = recortar((x0, oy), (x1, oy), area) {
                s.draw_line(a, b, c, d, rojo);
                dibujar_texto_con(s, c - 16, b - 18, self.letra_eje(true), &Fuente::PEQUENA, rojo);
            }
            if let Some(((a, b), (c, d))) = recortar((ox, y1), (ox, y0), area) {
                s.draw_line(a, b, c, d, verde);
                dibujar_texto_con(s, a + 6, d + 4, self.letra_eje(false), &Fuente::PEQUENA, verde);
            }
        }
        if self.gnomones {
            // Alt+F9: el origen de la hoja (plano de construcción) y dónde cae el del mundo.
            let (lx, ly) = (ox as i32 + 8, oy as i32 + 6);
            if area.contains(Point2D::new(lx, ly)) {
                dibujar_texto_con(s, lx, ly, "Plano constr.", &Fuente::PEQUENA, p.texto_tenue);
            }
            let w = self.soporte(self.hoja).local(Punto3::ORIGEN);
            let (wx, wy) = self.a_pantalla(w);
            if (wx, wy) != (ox, oy) || self.hoja >= 3 {
                let (wx, wy) = (wx.clamp(-100_000, 100_000) as i32, wy.clamp(-100_000, 100_000) as i32);
                s.fill_circle(wx, wy, 3, p.texto_tenue);
                dibujar_texto_con(s, wx + 8, wy - 18, "Cero", &Fuente::PEQUENA, p.texto_tenue);
            } else if area.contains(Point2D::new(lx, ly + 16)) {
                dibujar_texto_con(s, lx, ly + 16, "Cero", &Fuente::PEQUENA, p.texto_tenue);
            }
        }
    }

    fn color_entidad(&self, p: &Paleta, e: u16) -> Rgb {
        let c = &*self.croquis;
        let ent = c.entidades[e as usize];
        let definida = match ent.forma {
            Forma::Linea { a, b } => c.puntos[a as usize].definido && c.puntos[b as usize].definido,
            Forma::Circulo { c: cc, .. } => c.puntos[cc as usize].definido && ent.radio_definido,
            Forma::Arco { c: cc, a, b } => c.puntos[cc as usize].definido && c.puntos[a as usize].definido && c.puntos[b as usize].definido,
            Forma::Punto { p: q } | Forma::Texto { p: q, .. } => c.puntos[q as usize].definido,
            Forma::Nada => false,
        };
        if c.estado == Estado::Conflicto {
            p.destructivo
        } else if definida {
            p.texto
        } else {
            Rgb::new(90, 160, 255)
        }
    }

    fn dibujar_figuras(&self, s: &Surface, p: &Paleta, area: Rect) {
        let c = &*self.croquis;
        let naranja = Rgb::new(255, 150, 40);
        let bajo = if self.sobre_lienzo && self.arrastre == Arrastre::Nada && self.herramienta == Herramienta::Seleccionar { self.bajo(self.raton.x, self.raton.y) } else { None };
        let a_recortar = if self.sobre_lienzo && self.herramienta == Herramienta::Recortar {
            c.entidad_cercana(self.a_mm(self.raton.x, self.raton.y), self.px_mm(ENGANCHE_PX - 2))
        } else {
            None
        };
        let esquinas = self.esquinas_cara(self.hoja);
        for e in c.vivos_entidades() {
            let ent = c.entidades[e as usize];
            let elegida = self.esta_elegido(Sel::Entidad(e));
            // Las aristas de la cara: el borde del material ya se ve; se marcan solo al tocarlas
            // (gruesas, para que se vea que se eligen) o elegidas.
            let arista = self.es_arista_cara(e, &esquinas);
            let tocada = bajo == Some(Sel::Entidad(e));
            if arista && !elegida && !tocada {
                continue;
            }
            let mut color = if elegida { naranja } else { self.color_entidad(p, e) };
            if tocada && !elegida {
                color = if arista { mezclar(naranja, p.vista, 170) } else { mezclar(Rgb::new(255, 255, 255), color, 90) };
            }
            let elegida = elegida || a_recortar == Some(e) || (arista && tocada);
            if a_recortar == Some(e) {
                color = p.destructivo;
            }
            let estilo = ent.construccion.then_some(LineStyle::Dashed { dash: 6, gap: 4 });
            if ent.construccion && !elegida {
                color = mezclar(color, p.vista, 140);
            }
            match ent.forma {
                Forma::Linea { a, b } => {
                    if elegida {
                        self.linea_gruesa(s, c.p(a), c.p(b), color, area);
                    } else {
                        self.linea(s, c.p(a), c.p(b), estilo, color, area);
                    }
                }
                Forma::Circulo { c: cc, r } => self.arco(s, c.p(cc), r, Q64::CERO, Q64::TAU, estilo, elegida, color, area),
                Forma::Arco { c: cc, .. } => {
                    let (ini, barrido) = c.angulos_arco(e).unwrap_or((Q64::CERO, Q64::TAU));
                    self.arco(s, c.p(cc), c.radio(e), ini, barrido, estilo, elegida, color, area);
                }
                Forma::Punto { p: q } => {
                    let (x, y) = self.a_pantalla(c.p(q));
                    s.draw_line(x as i32 - 5, y as i32, x as i32 + 5, y as i32, color);
                    s.draw_line(x as i32, y as i32 - 5, x as i32, y as i32 + 5, color);
                }
                Forma::Texto { .. } => c.trazos_de(e, |t| self.trazo(s, t, estilo, elegida, color, area)),
                Forma::Nada => {}
            }
        }
        // Puntos: extremos y centros (chicos), anclados con un cuadrado.
        for i in 0..c.n_puntos {
            let pt = c.puntos[i];
            if !pt.vivo || (i as u16 == self.origen && c.usos_punto(i as u16) == 0) {
                continue;
            }
            let (x, y) = self.a_pantalla(pt.p);
            if !area.contains(Point2D::new(x as i32, y as i32)) {
                continue;
            }
            let elegido = self.esta_elegido(Sel::Punto(i as u16));
            let sobre = bajo == Some(Sel::Punto(i as u16));
            let color = if elegido { naranja } else if pt.definido { p.texto } else { Rgb::new(90, 160, 255) };
            let lado = if elegido || sobre { 7 } else { 4 };
            if pt.fijo {
                s.stroke_rect(Rect::new(x as i32 - 5, y as i32 - 5, 11, 11), 1, color);
            }
            s.fill_rect(Rect::new(x as i32 - lado / 2, y as i32 - lado / 2, lado as u32, lado as u32), color);
        }
    }

    /// Dónde va la marca de una restricción geométrica.
    fn lugar_marca(&mut self, t: &Tipo) -> Option<Punto2> {
        let c = &*self.croquis;
        let centro_entidad = |e: u16| -> Punto2 {
            match c.forma(e) {
                Forma::Linea { a, b } => punto_medio(c.p(a), c.p(b)),
                Forma::Circulo { c: cc, r } => c.p(cc) + Punto2::new(Q64::CERO, r),
                Forma::Arco { c: cc, .. } => {
                    let (ini, barrido) = c.angulos_arco(e).unwrap_or((Q64::CERO, Q64::CERO));
                    c.p(cc).polar(c.radio(e), ini + barrido.mul(Q64::MEDIO))
                }
                Forma::Punto { p } | Forma::Texto { p, .. } => c.p(p),
                Forma::Nada => Punto2::ORIGEN,
            }
        };
        let (base, e) = match *t {
            Tipo::Horizontal { a, b } | Tipo::Vertical { a, b } => {
                // Sobre la línea a–b si existe.
                let l = c.vivos_entidades().find(|&e| matches!(c.forma(e), Forma::Linea { a: x, b: y } if (x == a && y == b) || (x == b && y == a)));
                (punto_medio(c.p(a), c.p(b)), l)
            }
            Tipo::Paralelo { e1, .. } | Tipo::Perpendicular { e1, .. } | Tipo::Igual { e1, .. } | Tipo::Tangente { e1, .. } | Tipo::Concentrico { e1, .. } => (centro_entidad(e1), Some(e1)),
            Tipo::EnEntidad { p, .. } | Tipo::PuntoMedio { p, .. } => (c.p(p), None),
            Tipo::Simetrico { p, q, .. } => (punto_medio(c.p(p), c.p(q)), None),
            _ => return None,
        };
        let k = e.map(|e| {
            let m = &mut self.marcas[e as usize];
            *m = m.saturating_add(1);
            *m as i64 - 1
        });
        let off = self.px_mm(14 + 16 * k.unwrap_or(0));
        Some(base + Punto2::new(off, self.px_mm(10)))
    }

    fn dibujar_restricciones(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.marcas.fill(0);
        let tenue = mezclar(p.texto, p.vista, 150);
        let naranja = Rgb::new(255, 150, 40);
        let n = self.croquis.n_restricciones;
        for r in 0..n as u16 {
            let res = self.croquis.restricciones[r as usize];
            if res.tipo == Tipo::Nada {
                continue;
            }
            let elegida = self.esta_elegido(Sel::Restriccion(r));
            if res.tipo.es_cota() {
                self.dibujar_cota(s, p, r, elegida, area);
                continue;
            }
            let marca = match res.tipo {
                Tipo::Horizontal { .. } => "H",
                Tipo::Vertical { .. } => "V",
                Tipo::Paralelo { .. } => "//",
                Tipo::Perpendicular { .. } => "90",
                Tipo::Igual { .. } => "=",
                Tipo::Tangente { .. } => "T",
                Tipo::Concentrico { .. } => "C",
                Tipo::EnEntidad { .. } => "•",
                Tipo::PuntoMedio { .. } => "M",
                Tipo::Simetrico { .. } => "S",
                _ => "",
            };
            let Some(pos) = self.lugar_marca(&res.tipo) else { continue };
            let (x, y) = self.a_pantalla(pos);
            if !area.contains(Point2D::new(x as i32, y as i32)) {
                continue;
            }
            let w = ancho_texto_con(marca, &Fuente::PEQUENA) as i32 + 6;
            let caja = Rect::new(x as i32, y as i32 - 8, w as u32, 16);
            s.fill_rounded_rect(caja, 4, mezclar(p.texto, p.vista, 30));
            dibujar_texto_con(s, caja.x + 3, caja.y, marca, &Fuente::PEQUENA, if elegida { naranja } else { tenue });
        }
    }

    fn dibujar_cota(&self, s: &Surface, p: &Paleta, r: u16, elegida: bool, area: Rect) {
        let c = &*self.croquis;
        let res = c.restricciones[r as usize];
        let color = if elegida { Rgb::new(255, 150, 40) } else { mezclar(p.texto, p.vista, 200) };
        let fina = Some(LineStyle::Solid);
        let pos = res.pos;
        match res.tipo {
            Tipo::Distancia { a, b, .. } => {
                let (pa, pb) = (c.p(a), c.p(b));
                let n = (pb - pa).normalizar().izquierda();
                let d = n.punto(&(pos - pa));
                let (qa, qb) = (pa + n.escalar(d), pb + n.escalar(d));
                self.linea(s, pa, qa, fina, color, area);
                self.linea(s, pb, qb, fina, color, area);
                self.linea(s, qa, qb, None, color, area);
            }
            Tipo::DistanciaH { a, b, .. } => {
                let (pa, pb) = (c.p(a), c.p(b));
                let (qa, qb) = (Punto2::new(pa.x, pos.y), Punto2::new(pb.x, pos.y));
                self.linea(s, pa, qa, fina, color, area);
                self.linea(s, pb, qb, fina, color, area);
                self.linea(s, qa, qb, None, color, area);
            }
            Tipo::DistanciaV { a, b, .. } => {
                let (pa, pb) = (c.p(a), c.p(b));
                let (qa, qb) = (Punto2::new(pos.x, pa.y), Punto2::new(pos.x, pb.y));
                self.linea(s, pa, qa, fina, color, area);
                self.linea(s, pb, qb, fina, color, area);
                self.linea(s, qa, qb, None, color, area);
            }
            Tipo::DistanciaPuntoLinea { p: q, e, .. } => {
                if let Some((x, y)) = c.extremos(e) {
                    let pie = croquis::proyectar_recta(c.p(q), c.p(x), c.p(y));
                    self.linea(s, c.p(q), pie, None, color, area);
                }
            }
            Tipo::Radio { e, .. } | Tipo::Diametro { e, .. } => {
                if let Some(cc) = c.centro(e) {
                    let cc = c.p(cc);
                    let borde = cc.polar(c.radio(e), (pos - cc).angulo());
                    let desde = if matches!(res.tipo, Tipo::Diametro { .. }) { cc.polar(c.radio(e), (pos - cc).angulo() + Q64::PI) } else { cc };
                    self.linea(s, desde, borde, None, color, area);
                    self.linea(s, borde, pos, None, color, area);
                }
            }
            Tipo::Angulo { e1, .. } => {
                if let Some((x, _)) = c.extremos(e1) {
                    self.linea(s, c.p(x), pos, Some(LineStyle::Dashed { dash: 3, gap: 3 }), color, area);
                }
            }
            _ => {}
        }
        if let Some(caja) = self.caja_cota(r) {
            s.fill_rounded_rect(caja, 4, mezclar(p.texto, p.vista, if elegida { 60 } else { 28 }));
            let t = self.texto_cota(&res.tipo);
            dibujar_texto_con(s, caja.x + 4, caja.y + 2, t.como_str(), &Fuente::PEQUENA, color);
            if self.entrada == Entrada::Cota(r) {
                let campo = Rect::new(caja.x - 20, caja.y - 7, caja.w.max(70) + 40, 32);
                self.campos.dibujar_en(s, p, TEXTO, campo, "");
            }
        }
    }

    /// La medida que se está escribiendo para la herramienta, si es una figura que se puede
    /// mostrar (mayores que cero). Mientras se escribe, la vista previa la sigue.
    pub(crate) fn medida_escrita(&self) -> Option<([Q64; 2], usize)> {
        if self.entrada != Entrada::Herramienta {
            return None;
        }
        let (v, n) = leer_medidas(self.campos.campo(TEXTO).texto())?;
        (n > 0 && v[..n].iter().all(|&m| m > Q64::CERO)).then_some((v, n))
    }

    /// Para las pruebas: dónde va el campo de la medida escrita (junto al cursor) y si el panel
    /// también muestra uno.
    #[cfg(test)]
    pub(crate) fn campo_de_medida(&self) -> (Option<Rect>, bool) {
        let en_figura = (self.entrada == Entrada::Herramienta && self.sobre_lienzo).then(|| self.rect_medida(110));
        (en_figura, self.disposicion().campo.is_some())
    }

    /// ¿La herramienta en curso lleva dos medidas (ancho y alto, dx y dy)?
    fn usa_dos_medidas(&self) -> bool {
        matches!(self.herramienta, Herramienta::Rectangulo | Herramienta::Mover | Herramienta::Copiar)
    }

    /// Lugar de la medida junto al cursor (arriba a la derecha), de `ancho` píxeles.
    fn rect_medida(&self, ancho: u32) -> Rect {
        let (x, y) = self.a_pantalla(self.cursor.pos);
        Rect::new(x as i32 + 14, y as i32 - 40, ancho, 26)
    }

    /// La medida de la figura mientras se estira: en un recuadro junto al cursor, para que se vea
    /// que se puede escribir encima. Cuando se escribe, el campo toma su lugar.
    fn etiqueta_medida(&self, s: &Surface, p: &Paleta, texto: &str) {
        if self.entrada == Entrada::Herramienta {
            return;
        }
        let r = self.rect_medida(ancho_texto_con(texto, &Fuente::PEQUENA) + 16);
        s.fill_rounded_rect(r, 4, mezclar(p.vista, Rgb::new(0, 0, 0), 200));
        s.stroke_rect(r, 1, mezclar(p.texto_tenue, p.vista, 140));
        dibujar_texto_con(s, r.x + 8, r.y + 6, texto, &Fuente::PEQUENA, p.texto_tenue);
    }

    /// El campo de la medida escrita, en la figura misma (no en el panel).
    fn dibujar_medida_en_cursor(&self, s: &Surface, p: &Paleta) {
        if self.entrada != Entrada::Herramienta || !self.sobre_lienzo {
            return;
        }
        let campo = self.campos.campo(TEXTO);
        let texto = campo.texto();
        let marcador = self.etiqueta_campo();
        let ancho = ancho_texto_con(if texto.is_empty() { marcador } else { texto }, &Fuente::PEQUENA) + 40;
        let mut r = self.rect_medida(ancho.max(110));
        // Qué medida es: el diámetro del círculo, el radio del arco.
        let signo = match self.herramienta {
            Herramienta::Circulo => "Ø",
            Herramienta::Arco => "R",
            _ => "",
        };
        if !signo.is_empty() {
            dibujar_texto_con(s, r.x, r.y + 6, signo, &Fuente::PEQUENA, p.texto);
            r.x += ancho_texto_con(signo, &Fuente::PEQUENA) as i32 + 4;
        }
        self.campos.dibujar_en(s, p, TEXTO, r, marcador);
    }

    fn dibujar_vista_previa(&self, s: &Surface, p: &Paleta, area: Rect) {
        if let Arrastre::Ventana(desde) = self.arrastre {
            if self.arrastro {
                let h = self.raton;
                let r = Rect::new(desde.x.min(h.x), desde.y.min(h.y), (h.x - desde.x).unsigned_abs(), (h.y - desde.y).unsigned_abs());
                let entera = h.x >= desde.x;
                let color = if entera { Rgb::new(90, 160, 255) } else { Rgb::new(110, 200, 120) };
                let estilo = if entera { LineStyle::Solid } else { LineStyle::Dashed { dash: 5, gap: 4 } };
                let (x0, y0, x1, y1) = (r.x, r.y, r.right() as i32, r.bottom() as i32);
                for (a, b, c2, d) in [(x0, y0, x1, y0), (x1, y0, x1, y1), (x1, y1, x0, y1), (x0, y1, x0, y0)] {
                    s.draw_line_styled(a, b, c2, d, estilo, color);
                }
            }
        }
        if !self.sobre_lienzo {
            return;
        }
        let cur = self.cursor;
        let guia = mezclar(Rgb::new(90, 160, 255), p.vista, 200);
        // Marca del enganche.
        let (x, y) = self.a_pantalla(cur.pos);
        let (x, y) = (x as i32, y as i32);
        if cur.punto.is_some() {
            s.stroke_rect(Rect::new(x - 6, y - 6, 13, 13), 1, Rgb::new(255, 210, 60));
        } else if cur.sobre.is_some() {
            s.draw_line(x - 6, y + 6, x + 6, y - 6, Rgb::new(255, 210, 60));
        }
        if self.entrada == Entrada::Texto {
            let altura = Q64::leer(self.campos.campo(ALTURA).texto().trim().replace_coma().como_bytes()).unwrap_or(self.altura_texto);
            let campo = self.campos.campo(TEXTO);
            let contenido = if campo.texto().is_empty() { "Texto" } else { campo.texto() };
            let t = croquis::Texto::nuevo(contenido, altura);
            croquis::trazos_texto(self.pasos[0].pos, &t, |tr| self.trazo(s, tr, None, false, guia, area));
            return;
        }
        if self.herramienta == Herramienta::Seleccionar || self.n_pasos == 0 {
            return;
        }
        let a = self.pasos[0].pos;
        let estilo = Some(LineStyle::Dashed { dash: 5, gap: 3 });
        let escrita = self.medida_escrita();
        if let Some(t) = self.transformacion_en_curso(cur.pos) {
            self.dibujar_fantasma(s, t, guia, area);
            match t {
                Transformacion::Espejo { a: e0, b: e1 } => self.linea(s, e0, e1, Some(LineStyle::Center { long: 12, short: 3, gap: 3 }), guia, area),
                Transformacion::Rotacion { centro, .. } => {
                    self.linea(s, centro, self.pasos[1].pos, estilo, guia, area);
                    self.linea(s, centro, cur.pos, estilo, guia, area);
                }
                Transformacion::Traslacion(_) => self.linea(s, a, cur.pos, estilo, guia, area),
            }
            return;
        }
        match self.herramienta {
            Herramienta::Linea => {
                let a = self.pasos[self.n_pasos - 1].pos;
                let b = match escrita {
                    Some((v, 1)) => a + direccion_a(a, cur.pos).escalar(v[0]),
                    _ => cur.pos,
                };
                self.linea(s, a, b, None, guia, area);
                if cur.alineado != 0 {
                    dibujar_texto_con(s, x + 10, y + 8, if cur.alineado == 1 { "H" } else { "V" }, &Fuente::PEQUENA, guia);
                }
                let mut t: TextoFijo<32> = TextoFijo::vacio();
                t.agregar(texto_q(a.distancia(&b), 2).como_str());
                self.etiqueta_medida(s, p, t.como_str());
            }
            Herramienta::Rectangulo => {
                let b = match escrita {
                    Some((v, n)) => {
                        let (w, h) = if n == 2 { (v[0], v[1]) } else { (v[0], v[0]) };
                        Punto2::new(if cur.pos.x < a.x { a.x - w } else { a.x + w }, if cur.pos.y < a.y { a.y - h } else { a.y + h })
                    }
                    None => cur.pos,
                };
                let (q1, q3) = (Punto2::new(b.x, a.y), Punto2::new(a.x, b.y));
                self.linea(s, a, q1, None, guia, area);
                self.linea(s, q1, b, None, guia, area);
                self.linea(s, b, q3, None, guia, area);
                self.linea(s, q3, a, None, guia, area);
                let mut t: TextoFijo<48> = TextoFijo::vacio();
                let _ = write!(t, "{} × {}", texto_q((b.x - a.x).abs(), 2).como_str(), texto_q((b.y - a.y).abs(), 2).como_str());
                self.etiqueta_medida(s, p, t.como_str());
            }
            Herramienta::Circulo => {
                let r = match escrita {
                    Some((v, 1)) => v[0].mul(Q64::MEDIO),
                    _ => a.distancia(&cur.pos),
                };
                self.arco(s, a, r, Q64::CERO, Q64::TAU, None, false, guia, area);
                self.linea(s, a, a + direccion_a(a, cur.pos).escalar(r), estilo, guia, area);
                let mut t: TextoFijo<32> = TextoFijo::vacio();
                t.agregar("Ø");
                t.agregar(texto_q(r + r, 2).como_str());
                self.etiqueta_medida(s, p, t.como_str());
            }
            Herramienta::Arco => {
                if self.n_pasos == 1 {
                    let r = match escrita {
                        Some((v, 1)) => v[0],
                        _ => a.distancia(&cur.pos),
                    };
                    self.linea(s, a, a + direccion_a(a, cur.pos).escalar(r), estilo, guia, area);
                    let mut t: TextoFijo<32> = TextoFijo::vacio();
                    t.agregar("R");
                    t.agregar(texto_q(r, 2).como_str());
                    self.etiqueta_medida(s, p, t.como_str());
                } else {
                    let ini = self.pasos[1].pos;
                    let r = a.distancia(&ini);
                    let a0 = (ini - a).angulo();
                    let mut barrido = croquis::angulo_positivo((cur.pos - a).angulo() - a0);
                    if barrido == Q64::CERO {
                        barrido = Q64::TAU;
                    }
                    self.arco(s, a, r, a0, barrido, None, false, guia, area);
                    self.linea(s, a, ini, estilo, guia, area);
                }
            }
            // Las líneas especiales: la que va a quedar, con el cursor.
            Herramienta::Paralela => {
                if let Some(lineas::Figura::Segmento(a, b)) = self.figura(self.ref_entidad) {
                    if let Some((q1, q2)) = lineas::paralela(a, b, cur.pos) {
                        self.linea(s, q1, q2, None, guia, area);
                        self.linea(s, punto_medio(a, b), punto_medio(q1, q2), estilo, guia, area);
                    }
                }
            }
            Herramienta::Perpendicular => {
                if let Some(pie) = self.figura(self.ref_entidad).and_then(|f| lineas::perpendicular(f, cur.pos)) {
                    self.linea(s, cur.pos, pie, None, guia, area);
                }
            }
            _ => {}
        }
    }

    /// Indicación de la herramienta, aviso y campo de medida, abajo.
    /// Ejes abajo a la izquierda y el nombre de la vista.
    fn dibujar_triedro(&self, s: &Surface, p: &Paleta, area: Rect) {
        let (bx, by) = (area.x + 44, area.bottom() as i32 - 58);
        let rojo = Rgb::new(230, 85, 75);
        let verde = Rgb::new(100, 195, 100);
        let azul = Rgb::new(95, 145, 240);
        let mut nombre: TextoFijo<48> = TextoFijo::vacio();
        if self.vista3d {
            let (r, u, _) = self.camara.ejes();
            let ejes = [(Punto3::new(Q64::UNO, Q64::CERO, Q64::CERO), rojo, "X"), (Punto3::new(Q64::CERO, Q64::UNO, Q64::CERO), verde, "Y"), (Punto3::new(Q64::CERO, Q64::CERO, Q64::UNO), azul, "Z")];
            for (e, color, letra) in ejes {
                let dx = ((e.x * r.x + e.y * r.y + e.z * r.z) * Q64::de_entero(30)).redondear() as i32;
                let dy = ((e.x * u.x + e.y * u.y + e.z * u.z) * Q64::de_entero(30)).redondear() as i32;
                s.draw_line(bx, by, bx + dx, by - dy, color);
                s.draw_line(bx + 1, by, bx + dx + 1, by - dy, color);
                dibujar_texto_con(s, bx + dx * 4 / 3 - 4, by - dy * 4 / 3 - 8, letra, &Fuente::PEQUENA, color);
            }
            if self.nombre_vista.is_empty() {
                nombre.agregar("*3D");
            } else {
                let _ = write!(nombre, "*{}", self.nombre_vista);
            }
        } else {
            let sp = self.soporte(self.hoja);
            // Cada eje de la hoja: el del mundo al que más se parece (con signo).
            let eje = |v: Vector3| -> (&'static str, Rgb) {
                let (x, y, z) = (v.x.abs(), v.y.abs(), v.z.abs());
                if x >= y && x >= z {
                    (if v.x < Q64::CERO { "-X" } else { "X" }, rojo)
                } else if y >= z {
                    (if v.y < Q64::CERO { "-Y" } else { "Y" }, verde)
                } else {
                    (if v.z < Q64::CERO { "-Z" } else { "Z" }, azul)
                }
            };
            let ((h, ch), (v, cv)) = (eje(sp.u), eje(sp.v));
            for k in 0..2 {
                s.draw_line(bx, by + k, bx + 30, by + k, ch);
                s.draw_line(bx + k, by, bx + k, by - 30, cv);
            }
            dibujar_texto_con(s, bx + 34, by - 8, h, &Fuente::PEQUENA, ch);
            dibujar_texto_con(s, bx - 4, by - 48, v, &Fuente::PEQUENA, cv);
            if self.hoja < 3 {
                let _ = write!(nombre, "*{}", self.plano().nombre());
            } else {
                let _ = write!(nombre, "*{}", self.nombre_hoja(self.hoja).como_str());
            }
        }
        dibujar_texto_con(s, area.x + 14, area.bottom() as i32 - 24, nombre.como_str(), &Fuente::PEQUENA, p.texto_tenue);
    }

    /// El panel de la izquierda: las piezas del catálogo (el fondo, el borde, las pestañas, el
    /// árbol y la capa) y, con un comando, sus propiedades en el cuerpo.
    fn dibujar_panel(&mut self, s: &Surface, p: &Paleta) {
        self.preparar_panel();
        let r = self.rect_panel();
        let comando = self.en_comando();
        // Las filas del árbol, con lo que va resaltado.
        let vacia = Fila { nivel: 0, icono: ic::CUERPO, texto: TextoFijo::vacio(), extra: TextoFijo::vacio(), accion: FilaAccion::Nada };
        let mut filas = [vacia; rustgraph_logica::arbol::MAX_FILAS];
        let mut activas = [false; rustgraph_logica::arbol::MAX_FILAS];
        let mut n = 0;
        self.filas(|_, f| {
            if n < filas.len() {
                filas[n] = *f;
                activas[n] = self.fila_activa(f);
                n += 1;
            }
        });
        let mut tc: TextoFijo<40> = TextoFijo::vacio();
        let _ = write!(tc, "Capa: {}", CAPAS[self.capa]);
        let c = self.condiciones_panel();
        let raton = self.raton;
        self.con_textos_panel(tc.como_str(), &filas[..n], &activas[..n], p, |panel, textos, del| panel.dibujar(s, p, c, raton, textos, del));
        // La muestra del color de cada cuerpo, a la derecha de su fila.
        if c == (panel::Condiciones { comando: false, trayectorias: false, ..c }) {
            let (desde, visibles) = self.panel.desde_y_visibles();
            let cuerpo = s.con_recorte(self.lugares_panel().arbol);
            for (i, f) in filas[..n].iter().enumerate().skip(desde).take(visibles) {
                if let FilaAccion::Cuerpo(k) = f.accion {
                    let rf = self.rect_fila(i);
                    let col = self.apariencias[k.min(crate::masa::MAX_CUERPOS - 1)].color;
                    cuerpo.fill_rounded_rect(Rect::new(rf.right() as i32 - 18, rf.y + 6, 12, 12), 3, Rgb::new(col[0], col[1], col[2]));
                }
            }
        }
        if comando {
            let (rc, _, _) = self.rect_capa();
            let cab = ALTO_CABECERA;
            let cuerpo = s.con_recorte(Rect::new(r.x, r.y + cab, r.w - 1, (rc.y - r.y - cab - 6).max(0) as u32));
            self.dibujar_propiedades(&cuerpo, p);
            if self.entrada == Entrada::Material {
                let r = self.rect_ficha(&self.disposicion());
                self.ficha.dibujar(&cuerpo, p, r.x, r.y, r.w);
            }
        }
    }

    /// Los campos de escribir del comando (lo demás son piezas del catálogo).
    fn dibujar_propiedades(&self, s: &Surface, p: &Paleta) {
        let d = self.disposicion();
        if let Some(c) = d.campo {
            self.campos.dibujar_en(s, p, TEXTO, c, "");
        }
        if let Some(c) = d.campo_altura {
            self.campos.dibujar_en(s, p, ALTURA, c, "mm");
        }
    }

    /// Arma los textos del panel (la capa, el comando, el campo, lo elegido y los resultados) y
    /// lo que da al dibujar, y llama a `f` con ellos.
    fn con_textos_panel(&mut self, capa: &str, filas: &[Fila], activas: &[bool], p: &Paleta, f: impl FnOnce(&mut panel::PanelDiseno<'a>, &[&str; 4 + panel::N_RESULTADOS], &panel::DelPanel)) {
        let (titulo, icono) = self.titulo_comando();
        let (mensaje, error) = self.mensaje_comando();
        let mut elegidos: TextoFijo<40> = TextoFijo::vacio();
        if let Entrada::Extrusion(_) = self.entrada {
            // Se maquinan contornos: contarlos, no sus tramos.
            let n = self.contornos_sel(&mut [0u16; SELECCION_MAX]).unwrap_or(0);
            let _ = write!(elegidos, "{} {}", n, if n == 1 { "contorno" } else { "contornos" });
        } else {
            let _ = write!(elegidos, "Elegidos: {}", self.n_sel);
        }
        let mut valores = [TextoFijo::<64>::vacio(); panel::N_RESULTADOS];
        if let (Entrada::Densidad, Some(fi)) = (self.entrada, self.fisicas) {
            let densidad = self.densidad_actual();
            let _ = write!(valores[0], "{} g", texto_fijo(fi.volumen * densidad, 2).como_str());
            let _ = write!(valores[1], "{} mm³", texto_fijo(fi.volumen, 2).como_str());
            for k in 0..3 {
                let _ = write!(valores[2 + k], "{} mm", texto_fijo(fi.centro[k], 2).como_str());
            }
            let _ = write!(valores[5], "{}", fi.n_cuerpos);
            for c in 0..fi.n_cuerpos.min(6) {
                let _ = write!(valores[6 + c], "{} g", texto_fijo(fi.por_cuerpo[c] * densidad, 2).como_str());
            }
        }
        let mut textos = [""; 4 + panel::N_RESULTADOS];
        textos[0] = capa;
        textos[1] = titulo;
        textos[2] = self.etiqueta_campo();
        textos[3] = elegidos.como_str();
        for (t, v) in textos[4..].iter_mut().zip(valores.iter()) {
            *t = v.como_str();
        }
        let mut dirs = [TextoFijo::<64>::vacio(); 3];
        for (t, d) in dirs.iter_mut().zip(DIRECCIONES) {
            let _ = write!(t, "Dirección: {}   (Tab)", d.nombre());
        }
        let mut tipos = [TextoFijo::<64>::vacio(); 3];
        for (k, t) in tipos.iter_mut().enumerate() {
            if self.entrada == Entrada::Combinar {
                let _ = write!(t, "Tipo: {}", TIPOS_COMBINAR[k].nombre());
            } else {
                let _ = write!(t, "Plano: {}", PLANOS[k].nombre());
            }
        }
        let (ts, n) = self.opciones_herr();
        let mut herr = [TextoFijo::<96>::vacio(); cam_biblioteca::biblioteca::MAX_HERRAMIENTAS + 1];
        for (h, &t) in herr.iter_mut().zip(&ts[..n]) {
            *h = self.texto_opcion_herr(t);
        }
        let dirs_s = [dirs[0].como_str(), dirs[1].como_str(), dirs[2].como_str()];
        let tipos_s = [tipos[0].como_str(), tipos[1].como_str(), tipos[2].como_str()];
        let del = panel::DelPanel { filas, activas, icono, mensaje: mensaje.como_str(), error, direccion: &dirs_s, tipo: &tipos_s, herr: &herr[..n], tenue: p.texto_tenue, texto: p.texto, rojo: p.destructivo };
        f(&mut self.panel, &textos, &del);
    }

    /// Las listas abiertas y las ayudas del panel: encima del lienzo.
    fn dibujar_listas_panel(&mut self, s: &Surface, p: &Paleta) {
        let mut tc: TextoFijo<40> = TextoFijo::vacio();
        let _ = write!(tc, "Capa: {}", CAPAS[self.capa]);
        self.con_textos_panel(tc.como_str(), &[], &[], p, |panel, textos, del| panel.dibujar_listas(s, p, textos, del));
    }
}

/// Hash FNV-1a (para saber si la vista sombreada sigue valiendo, y las huellas
/// de las operaciones del gestor de trayectorias).
#[derive(Copy, Clone)]
pub struct Fnv(pub u64);
impl Fnv {
    pub const fn nuevo() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    /// Un número Q64 entero: sus 128 bits (con `as u64` se perderían la parte entera y el signo).
    pub fn q64(&mut self, v: motor::q64::Q64) {
        self.u64(v.0 as u64);
        self.u64((v.0 >> 64) as u64);
    }
    /// Unos bytes y su largo (así «ab» + «c» no da lo mismo que «a» + «bc»).
    pub fn bytes(&mut self, b: &[u8]) {
        self.u64(b.len() as u64);
        for &x in b {
            self.0 = (self.0 ^ x as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Parte `t` en renglones de hasta `ancho` px, por palabras: `f(renglón)`.
fn envolver(t: &str, ancho: u32, fuente: &Fuente, mut f: impl FnMut(&str)) {
    let b = t.as_bytes();
    let (mut ini, mut fin) = (0usize, 0usize);
    for i in 0..=b.len() {
        if i == b.len() || b[i] == b' ' {
            if fin > ini && ancho_texto_con(&t[ini..i], fuente) > ancho {
                f(&t[ini..fin]);
                ini = fin + 1;
            }
            fin = i;
        }
    }
    if ini < b.len() {
        f(&t[ini..]);
    }
}

/// ¿`q` está dentro del polígono? (regla par-impar)
fn dentro_poligono(pol: &[Punto2], q: Punto2) -> bool {
    let mut dentro = false;
    for k in 0..pol.len() {
        let (a, b) = (pol[k], pol[(k + 1) % pol.len()]);
        if (a.y > q.y) != (b.y > q.y) {
            let x = a.x + (b.x - a.x).mul_div(q.y - a.y, b.y - a.y);
            if q.x < x {
                dentro = !dentro;
            }
        }
    }
    dentro
}

/// Deja un croquis vacío con el origen anclado.
fn vaciar_croquis(c: &mut Croquis, cortes_por_direccion: bool) {
    c.limpiar();
    c.cortes_por_direccion = cortes_por_direccion;
    if let Some(o) = c.agregar_punto(Punto2::ORIGEN) {
        c.puntos[o as usize].fijo = true;
    }
}

/// Rellena un polígono (pantalla) por barrido, regla par-impar.
fn rellenar(s: &Surface, pts: &[(i32, i32)], color: Rgb, area: Rect) {
    if pts.len() < 3 {
        return;
    }
    let ymin = pts.iter().map(|p| p.1).min().unwrap_or(0).max(area.y);
    let ymax = pts.iter().map(|p| p.1).max().unwrap_or(0).min(area.bottom() as i32 - 1);
    let mut xs = [0i32; 256];
    for y in ymin..=ymax {
        let mut n = 0;
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
                let x = a.0 as i64 + (y - a.1) as i64 * (b.0 - a.0) as i64 / (b.1 - a.1) as i64;
                if n < xs.len() {
                    xs[n] = x as i32;
                    n += 1;
                }
            }
        }
        // Orden (inserción: son pocos).
        for i in 1..n {
            let mut j = i;
            while j > 0 && xs[j - 1] > xs[j] {
                xs.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut i = 0;
        while i + 1 < n {
            let (x0, x1) = (xs[i].max(area.x), xs[i + 1].min(area.right() as i32 - 1));
            if x1 >= x0 {
                s.fill_rect(Rect::new(x0, y, (x1 - x0 + 1) as u32, 1), color);
            }
            i += 2;
        }
    }
}

/// Qué hay que elegir para cada acción (cuando falta).

/// Ícono de cada restricción (el mismo que su botón).
fn icono_restriccion(t: &Tipo) -> Ico {
    match t {
        Tipo::Horizontal { .. } => ic::HORIZONTAL,
        Tipo::Vertical { .. } => ic::VERTICAL,
        Tipo::Paralelo { .. } => ic::PARALELO,
        Tipo::Perpendicular { .. } => ic::PERPENDICULAR,
        Tipo::Igual { .. } => ic::IGUAL,
        Tipo::Tangente { .. } => ic::TANGENTE,
        Tipo::Concentrico { .. } => ic::CONCENTRICO,
        Tipo::EnEntidad { .. } => ic::COINCIDENTE,
        Tipo::PuntoMedio { .. } => ic::PUNTO_MEDIO,
        Tipo::Simetrico { .. } => ic::SIMETRICO,
        Tipo::DistanciaH { .. } => ic::COTA_H,
        Tipo::DistanciaV { .. } => ic::COTA_V,
        _ => ic::COTA,
    }
}

fn requisito(a: Accion) -> &'static str {
    match a {
        Accion::Horizontal | Accion::Vertical => "Elegí una línea o dos puntos.",
        Accion::Paralelo | Accion::Perpendicular => "Elegí dos líneas.",
        Accion::Igual => "Elegí dos líneas, o dos círculos/arcos.",
        Accion::Tangente => "Elegí un círculo o arco y otra figura.",
        Accion::Concentrico => "Elegí dos círculos o arcos.",
        Accion::Coincidente => "Elegí dos puntos, o un punto y una figura.",
        Accion::PuntoMedio => "Elegí un punto y una línea.",
        Accion::Simetrico => "Elegí dos puntos y la línea que hace de eje.",
        Accion::Fijar => "Elegí uno o más puntos.",
        Accion::Cota => "Elegí una línea, dos puntos, un círculo, un arco, un punto y una línea, o dos líneas.",
        Accion::CotaH | Accion::CotaV => "Elegí una línea, dos puntos o un círculo (se mide su centro desde el cero, o desde un punto elegido con él).",
        Accion::Construccion => "Elegí una o más figuras.",
        Accion::Extruir | Accion::CortarExtrusion => "Elegí una figura de cada contorno cerrado a extruir.",
        Accion::Relieve => "Elegí una figura de cada contorno cerrado a levantar en relieve.",
        Accion::Equidistancia => "Elegí las líneas, arcos o círculos a copiar (solo figuras).",
        Accion::Empalme | Accion::Chaflan => "Elegí una o más esquinas (puntos donde se unen dos líneas), o las dos líneas.",
        _ => "",
    }
}

/// Coma decimal → punto (se acepta "12,5").
trait ComaDecimal {
    fn replace_coma(&self) -> TextoFijo<64>;
}

impl ComaDecimal for str {
    fn replace_coma(&self) -> TextoFijo<64> {
        let mut t: TextoFijo<64> = TextoFijo::vacio();
        for ch in self.chars() {
            let mut b = [0u8; 4];
            t.agregar(if ch == ',' { "." } else { ch.encode_utf8(&mut b) });
        }
        t
    }
}

impl ComaDecimal for TextoFijo<64> {
    fn replace_coma(&self) -> TextoFijo<64> {
        self.como_str().replace_coma()
    }
}

