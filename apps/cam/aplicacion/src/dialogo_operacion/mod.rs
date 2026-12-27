//! Diálogo de una operación (las trayectorias 2D): árbol de páginas a la izquierda, la página a
//! la derecha, el resumen abajo a la izquierda, ✓ en las páginas editadas y ⊘ en las que no
//! aplican.
//!
//! Páginas: Tipo · Herramienta · Parámetros de corte · Entrada / salida · Enlace (con el dibujo
//! de las alturas) · Refrigerante · Geometría. Edita una copia del grupo de máquina; al aceptar
//! valida con las alturas ya resueltas (como las usa el generador).
//!
//! Es del catálogo, en hojas: cada una es una tabla con su director (el marco, con el árbol, el
//! resumen, el error y los botones; y una por grupo de páginas: general, perforado, contorno,
//! cajera, agujeros, planeado, entrada y salida, enlace). Se ve y atiende el marco y la hoja de
//! la página elegida. Lo que es dibujo de la operación (el esquema de la entrada y la salida, los
//! agujeros sobre la pieza, las alturas) lo dibuja el diálogo encima (`dibujos`).

mod agujeros;
mod cajera;
mod contorno;
mod dibujos;
mod enlace;
mod general;
mod guias;
mod hoja;
mod marco;
mod perforado;
mod planeado;
mod relieve;
#[cfg(test)]
mod tests;

use crate::config::TextoFijo;
use crate::gestor::{agujeros_de_capa, huella_punto, Altura, GrupoMaquina, ModoAltura, MAX_ELEGIDOS};
use cam_biblioteca::generador::{EstrategiaCajera, Sentido};
use cam_biblioteca::contorno::Elemento;
use cam_biblioteca::proceso::PuntoCapa;
use motor::q64::Punto2;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::herramienta::{CorteLateral, TipoHerramienta};
use cam_biblioteca::proceso::{CicloPerforado, Profundidad, TipoOperacion, MAX_PUENTES};
use rustgraph_logica::{Entrada, Suceso, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use hoja::Hoja;

/// Las páginas del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pagina {
    Tipo,
    Herramienta,
    Corte,
    /// Entrada y salida de los contornos (Lead In/Out).
    EntradaSalida,
    Enlace,
    /// Adonde va la herramienta antes de empezar y al terminar.
    Referencia,
    Refrigerante,
    /// Una línea de G-code antes de la operación y otra después.
    Texto,
    /// Los agujeros del perforado: de qué operación salen y cuáles (a mano).
    Geometria,
    /// El recorrido con lo que se está editando, visto desde arriba.
    Vista,
}

const PAGINAS: [(Pagina, &str); 10] = [
    (Pagina::Tipo, "Tipo de trayectoria"),
    (Pagina::Herramienta, "Herramienta"),
    (Pagina::Corte, "Parámetros de corte"),
    (Pagina::EntradaSalida, "Entrada / salida"),
    (Pagina::Enlace, "Parámetros de enlace"),
    (Pagina::Referencia, "Punto de referencia"),
    (Pagina::Refrigerante, "Refrigerante"),
    (Pagina::Texto, "Texto en el programa"),
    (Pagina::Geometria, "Geometría"),
    (Pagina::Vista, "Vista previa"),
];

/// Dónde está la página en el árbol.
#[cfg(test)]
fn indice_de(p: Pagina) -> usize {
    PAGINAS.iter().position(|(x, _)| *x == p).unwrap_or(0)
}

/// El dibujo armado desde el trabajo (para ver y elegir los agujeros).
#[derive(Copy, Clone)]
pub struct Dibujo<'a> {
    pub elementos: &'a [Elemento],
    pub puntos: &'a [PuntoCapa],
    /// Largo y ancho del material (el cero del dibujo en su esquina), para
    /// dibujar los agujeros sobre la pieza.
    pub material: (Q64, Q64),
    /// El recorrido de la operación con lo que se está editando (la página Vista previa) y lo
    /// que hay que decir de él (un error, o que no entró todo).
    pub recorrido: &'a [crate::previa::Trazo],
    pub aviso_recorrido: &'a str,
}

impl Dibujo<'_> {
    pub const VACIO: Dibujo<'static> = Dibujo { elementos: &[], puntos: &[], material: (Q64::CERO, Q64::CERO), recorrido: &[], aviso_recorrido: "" };

    /// La caja que se dibuja: el material y los agujeros.
    fn caja(&self, v: &[Punto2]) -> (Q64, Q64, Q64, Q64) {
        let c = caja_de(v);
        if self.material.0 <= Q64::CERO || self.material.1 <= Q64::CERO {
            return c;
        }
        let m = (Q64::CERO, Q64::CERO, self.material.0, self.material.1);
        if v.is_empty() { m } else { (c.0.min(m.0), c.1.min(m.1), c.2.max(m.2), c.3.max(m.3)) }
    }
}

/// Agujeros que se dibujan (y se pueden elegir) en la página Geometría.
const MAX_VISTOS: usize = 512;

/// Las cinco alturas de enlace (y su campo de valor).
const ALTURAS: [(&str, usize); 5] = [("Despeje", 4), ("Retiro", 5), ("Plano de avance", 6), ("Tope del material", 7), ("Profundidad", 8)];

/// Filtro de la lista de herramientas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Filtro {
    Aptas,
    Fresas,
    Brocas,
    Todas,
}

impl Filtro {
    const fn nombre(self) -> &'static str {
        match self {
            Filtro::Aptas => "Las que sirven",
            Filtro::Fresas => "Fresas",
            Filtro::Brocas => "Brocas",
            Filtro::Todas => "Todas",
        }
    }
    const TODOS: [Filtro; 4] = [Filtro::Aptas, Filtro::Fresas, Filtro::Brocas, Filtro::Todas];
}


#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaOperacion {
    Aceptar,
    Cancelar,
}

const MAX_LISTA: usize = cam_biblioteca::biblioteca::MAX_HERRAMIENTAS;

/// Cuántos tensores lleva (los da `main`): los de todas sus hojas.
pub const CAMPOS: usize = marco::N + general::N + perforado::N + contorno::N + cajera::N + agujeros::N + planeado::N + relieve::N + guias::N + enlace::N;

/// Las hojas de las páginas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Id {
    General,
    Perforado,
    Contorno,
    Cajera,
    Agujeros,
    Planeado,
    Relieve,
    Guias,
    Enlace,
}

const IDS: [Id; 9] = [Id::General, Id::Perforado, Id::Contorno, Id::Cajera, Id::Agujeros, Id::Planeado, Id::Relieve, Id::Guias, Id::Enlace];

/// Lo mismo con la hoja `id`, sea cual sea su tabla.
macro_rules! con_hoja {
    ($v:expr, $id:expr, $h:ident => $cuerpo:expr) => {
        match $id {
            Id::General => {
                let $h = &mut $v.general;
                $cuerpo
            }
            Id::Perforado => {
                let $h = &mut $v.perforado;
                $cuerpo
            }
            Id::Contorno => {
                let $h = &mut $v.contorno;
                $cuerpo
            }
            Id::Cajera => {
                let $h = &mut $v.cajera;
                $cuerpo
            }
            Id::Agujeros => {
                let $h = &mut $v.agujeros;
                $cuerpo
            }
            Id::Planeado => {
                let $h = &mut $v.planeado;
                $cuerpo
            }
            Id::Relieve => {
                let $h = &mut $v.relieve;
                $cuerpo
            }
            Id::Guias => {
                let $h = &mut $v.guias;
                $cuerpo
            }
            Id::Enlace => {
                let $h = &mut $v.enlace;
                $cuerpo
            }
        }
    };
}

/// Como [`con_hoja`], para leer.
macro_rules! ver_hoja {
    ($v:expr, $id:expr, $h:ident => $cuerpo:expr) => {
        match $id {
            Id::General => {
                let $h = &$v.general;
                $cuerpo
            }
            Id::Perforado => {
                let $h = &$v.perforado;
                $cuerpo
            }
            Id::Contorno => {
                let $h = &$v.contorno;
                $cuerpo
            }
            Id::Cajera => {
                let $h = &$v.cajera;
                $cuerpo
            }
            Id::Agujeros => {
                let $h = &$v.agujeros;
                $cuerpo
            }
            Id::Planeado => {
                let $h = &$v.planeado;
                $cuerpo
            }
            Id::Relieve => {
                let $h = &$v.relieve;
                $cuerpo
            }
            Id::Guias => {
                let $h = &$v.guias;
                $cuerpo
            }
            Id::Enlace => {
                let $h = &$v.enlace;
                $cuerpo
            }
        }
    };
}

/// Los campos de texto de cada hoja: (campo del diálogo, fila).
const fn campos_de_la_hoja(id: Id) -> &'static [(usize, u8)] {
    match id {
        Id::General => &general::CAMPOS_HOJA,
        Id::Perforado => &perforado::CAMPOS_HOJA,
        Id::Contorno => &contorno::CAMPOS_HOJA,
        Id::Cajera => &cajera::CAMPOS_HOJA,
        Id::Agujeros => &agujeros::CAMPOS_HOJA,
        Id::Planeado => &planeado::CAMPOS_HOJA,
        Id::Relieve => &relieve::CAMPOS_HOJA,
        Id::Guias => &guias::CAMPOS_HOJA,
        Id::Enlace => &enlace::CAMPOS_HOJA,
    }
}

/// Dónde está el campo `i`: en qué hoja y en qué fila.
fn donde(i: usize) -> Option<(Id, u8)> {
    IDS.into_iter().find_map(|id| campos_de_la_hoja(id).iter().find(|c| c.0 == i).map(|c| (id, c.1)))
}

/// Los sentidos de corte, con su nombre.
const SENTIDOS: [(Sentido, &str); 2] = [(Sentido::Concordante, "Concordante (climb)"), (Sentido::Convencional, "Convencional")];

pub struct VentanaOperacion<'a> {
    /// La copia del grupo que se edita (Aceptar la devuelve).
    pub grupo: GrupoMaquina,
    /// La operación como estaba al abrir (para las marcas ✓).
    original: crate::gestor::OperacionCam,
    pub indice: usize,
    pagina: Pagina,
    marco: Hoja<'a, { marco::N }, 0>,
    general: Hoja<'a, { general::N }, 0>,
    perforado: Hoja<'a, { perforado::N }, 0>,
    contorno: Hoja<'a, { contorno::N }, 0>,
    cajera: Hoja<'a, { cajera::N }, 0>,
    agujeros: Hoja<'a, { agujeros::N }, 0>,
    planeado: Hoja<'a, { planeado::N }, 0>,
    relieve: Hoja<'a, { relieve::N }, 0>,
    guias: Hoja<'a, { guias::N }, 0>,
    enlace: Hoja<'a, { enlace::N }, 0>,
    filtro: Filtro,
    /// El agujero bajo el puntero (en la página Geometría).
    hover_agujero: Option<usize>,
    area: Rect,
    puntero: Point2D,
    teclado: Teclado,
    error: TextoFijo<160>,
}

fn q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(3, &mut b))
}

/// «12,5» → «12.5», sin alloc.
fn sin_coma(t: &str) -> TextoFijo<32> {
    let mut r: TextoFijo<32> = TextoFijo::vacio();
    for ch in t.trim().chars() {
        let mut b = [0u8; 4];
        r.agregar(if ch == ',' { "." } else { ch.encode_utf8(&mut b) });
    }
    r
}

/// Caja (xmin, ymin, xmax, ymax) de los agujeros.
fn caja_de(v: &[Punto2]) -> (Q64, Q64, Q64, Q64) {
    let mut c = (Q64::CERO, Q64::CERO, Q64::UNO, Q64::UNO);
    for (k, q) in v.iter().enumerate() {
        c = if k == 0 { (q.x, q.y, q.x, q.y) } else { (c.0.min(q.x), c.1.min(q.y), c.2.max(q.x), c.3.max(q.y)) };
    }
    c
}

/// Del dibujo al recuadro, sin deformar, con margen e Y hacia arriba.
fn a_pantalla(r: Rect, c: (Q64, Q64, Q64, Q64), q: Punto2) -> Point2D {
    let margen = 24;
    let (w, h) = ((r.w as i64 - 2 * margen).max(1), (r.h as i64 - 2 * margen).max(1));
    let (dx, dy) = ((c.2 - c.0).max(Q64::UNO), (c.3 - c.1).max(Q64::UNO));
    let escala = (Q64::de_entero(w) / dx).min(Q64::de_entero(h) / dy);
    // Centrado en el recuadro.
    let ox = r.x as i64 + margen + (w - (dx * escala).redondear()) / 2;
    let oy = r.y as i64 + margen + (h - (dy * escala).redondear()) / 2;
    let x = ox + ((q.x - c.0) * escala).redondear();
    let y = oy + ((c.3 - q.y) * escala).redondear();
    Point2D::new(x as i32, y as i32)
}


/// (renglón, columna) de los campos 11..=19 del contorno en Parámetros de corte.
const POS_CONTORNO: [(i32, i32); 9] = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1), (3, 0), (4, 0), (4, 1)];

const fn nombre_contorno(campo: usize) -> &'static str {
    match campo {
        11 => "Sobremetal de pared",
        12 => "Sobremetal de piso",
        13 => "Pasadas de desbaste",
        14 => "Separación de desbaste",
        15 => "Pasadas de acabado",
        16 => "Separación de acabado",
        17 => "Paso Z",
        18 => "Pasadas de acabado en Z",
        _ => "Paso de acabado en Z",
    }
}

const fn nombre_guia(campo: usize) -> &'static str {
    match campo {
        20 => "Recta de entrada",
        21 => "Radio del arco de entrada",
        22 => "Giro del arco de entrada",
        23 => "Recta de salida",
        24 => "Radio del arco de salida",
        25 => "Giro del arco de salida",
        _ => "Solape",
    }
}

/// Los tipos que se pueden elegir en la página Tipo (los que trabajan sobre la
/// geometría de la capa; no el 3D ni el planeado).
const TIPOS_ELEGIBLES: [TipoOperacion; 11] = [
    TipoOperacion::Perforado,
    TipoOperacion::FresadoCircular,
    TipoOperacion::MandrinadoHelicoidal,
    TipoOperacion::FresadoRosca,
    TipoOperacion::Grabado,
    TipoOperacion::TalladoV,
    TipoOperacion::Vaciado,
    TipoOperacion::Ranura,
    TipoOperacion::ContornoInterior,
    TipoOperacion::ContornoExterior,
    TipoOperacion::Sierra,
];

/// (renglón, columna) de los campos 29..=37 de la cajera en Parámetros de corte.
const POS_CAJERA: [(i32, i32); 9] = [(0, 0), (0, 1), (1, 0), (2, 0), (2, 1), (3, 0), (4, 0), (4, 1), (5, 0)];

const fn nombre_cajera(campo: usize) -> &'static str {
    match campo {
        29 => "Sobremetal de pared",
        30 => "Sobremetal de piso",
        31 => "Paso entre filas",
        32 => "Vueltas de acabado",
        33 => "Separación del acabado",
        34 => "Paso Z",
        35 => "Pasadas de acabado en Z",
        36 => "Paso de acabado en Z",
        _ => "Radio de la hélice",
    }
}

/// Lo que no vale en los parámetros de una cajera.
fn validar_cajera(c: &cam_biblioteca::proceso::ParamCajera) -> Option<&'static str> {
    let o = &c.opciones;
    if [c.sobremetal_pared, c.sobremetal_piso, c.paso_z, c.paso_z_acabado, o.paso, o.separacion_acabado, o.helice].iter().any(|v| *v < Q64::CERO) {
        Some("Los sobremetales, pasos, separaciones y la hélice no pueden ser negativos.")
    } else if o.acabados > 1 && o.separacion_acabado <= Q64::CERO {
        Some("Con varias vueltas de acabado, la separación tiene que ser mayor que cero.")
    } else if c.pasadas_z_acabado > 0 && c.paso_z_acabado <= Q64::CERO {
        Some("Las pasadas de acabado en Z necesitan un paso mayor que cero.")
    } else if o.remecanizar < Q64::CERO || o.solape_abierta < Q64::CERO {
        Some("El diámetro de la anterior y el solape no pueden ser negativos.")
    } else {
        None
    }
}

/// Lo que no vale en los parámetros de un contorno.
fn validar_contorno(c: &cam_biblioteca::proceso::ParamContorno) -> Option<&'static str> {
    use cam_biblioteca::generador::MAX_PASADAS_XY;
    if [c.sobremetal_pared, c.sobremetal_piso, c.separacion_desbaste, c.separacion_acabado, c.paso_z, c.paso_z_acabado].iter().any(|v| *v < Q64::CERO) {
        Some("Los sobremetales, separaciones y pasos no pueden ser negativos.")
    } else if c.pasadas_desbaste == 0 {
        Some("Tiene que haber al menos una pasada de desbaste.")
    } else if c.pasadas_desbaste as usize + c.pasadas_acabado as usize > MAX_PASADAS_XY {
        Some("Demasiadas pasadas laterales: entre desbaste y acabado, hasta 16.")
    } else if (c.pasadas_desbaste > 1 && c.separacion_desbaste <= Q64::CERO) || (c.pasadas_acabado > 0 && c.separacion_acabado <= Q64::CERO) {
        Some("Con varias pasadas laterales, la separación tiene que ser mayor que cero.")
    } else if c.pasadas_z_acabado > 0 && c.paso_z_acabado <= Q64::CERO {
        Some("Las pasadas de acabado en Z necesitan un paso mayor que cero.")
    } else if [c.entrada_salida.entrada, c.entrada_salida.salida].iter().any(|g| g.largo_recta < Q64::CERO || g.radio_arco < Q64::CERO || g.barrido_arco < Q64::CERO) || c.entrada_salida.solape < Q64::CERO {
        Some("La entrada, la salida y el solape no pueden ser negativos.")
    } else if [c.entrada_salida.entrada, c.entrada_salida.salida].iter().any(|g| g.barrido_arco > Q64::de_entero(180)) {
        Some("El arco de entrada o de salida gira como mucho 180°.")
    } else if c.chaflan.is_some_and(|ch| ch.ancho <= Q64::CERO || ch.punta < Q64::CERO) {
        Some("El chaflán necesita un ancho mayor que cero, y la punta no puede ser negativa.")
    } else if c.chaflan.is_some() && c.compensacion == cam_biblioteca::generador::TipoCompensacion::Control {
        Some("El chaflán compensa en la computadora o por desgaste, no en el control.")
    } else if c.compensacion.con_codigos() && (c.entrada_salida.entrada.largo_recta <= Q64::CERO || c.entrada_salida.salida.largo_recta <= Q64::CERO) {
        Some("Con G41/G42 hacen falta rectas de entrada y de salida (página Entrada / salida): ahí arranca y se anula la compensación.")
    } else {
        None
    }
}


impl<'a> VentanaOperacion<'a> {
    /// `tensores`: los de sus hojas (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, grupo: GrupoMaquina, tensores: &'a mut [TensorWidget]) -> Self {
        let (t, resto) = tensores.split_at_mut(marco::N);
        let marco = marco::cargar(t);
        let (t, resto) = resto.split_at_mut(general::N);
        let general = general::cargar(t);
        let (t, resto) = resto.split_at_mut(perforado::N);
        let perforado = perforado::cargar(t);
        let (t, resto) = resto.split_at_mut(contorno::N);
        let contorno = contorno::cargar(t);
        let (t, resto) = resto.split_at_mut(cajera::N);
        let cajera = cajera::cargar(t);
        let (t, resto) = resto.split_at_mut(agujeros::N);
        let agujeros = agujeros::cargar(t);
        let (t, resto) = resto.split_at_mut(planeado::N);
        let planeado = planeado::cargar(t);
        let (t, resto) = resto.split_at_mut(relieve::N);
        let relieve = relieve::cargar(t);
        let (t, resto) = resto.split_at_mut(guias::N);
        let guias = guias::cargar(t);
        let enlace = enlace::cargar(&mut resto[..enlace::N]);
        Self {
            grupo,
            original: grupo.ops().first().copied().unwrap_or(crate::gestor::OP_VACIA),
            indice: 0,
            pagina: Pagina::Tipo,
            marco,
            general,
            perforado,
            contorno,
            cajera,
            agujeros,
            planeado,
            relieve,
            guias,
            enlace,
            filtro: Filtro::Aptas,
            hover_agujero: None,
            area: Rect::new(0, 0, 0, 0),
            puntero: Point2D::new(-1, -1),
            teclado,
            error: TextoFijo::vacio(),
        }
    }

    /// Abre la operación `i` de una copia del grupo, en la página `pagina`.
    pub fn abrir(&mut self, grupo: &GrupoMaquina, i: usize, pagina: Pagina) {
        self.grupo = *grupo;
        self.original = grupo.ops()[i];
        self.indice = i;
        self.pagina = pagina;
        self.filtro = Filtro::Aptas;
        self.error = TextoFijo::vacio();
        let o = self.grupo.ops()[i];
        self.poner(0, o.comentario.como_str());
        let mut t: TextoFijo<8> = TextoFijo::vacio();
        let _ = write!(t, "{}", o.op.puentes);
        self.poner(1, t.como_str());
        self.poner(2, q(o.op.paso_lateral).como_str());
        self.poner(3, q(o.op.sobremetal).como_str());
        let c = o.op.contorno;
        for (k, v) in [(11, c.sobremetal_pared), (12, c.sobremetal_piso), (14, c.separacion_desbaste), (16, c.separacion_acabado), (17, c.paso_z), (19, c.paso_z_acabado)] {
            self.poner(k, q(v).como_str());
        }
        for (k, v) in [(13, c.pasadas_desbaste), (15, c.pasadas_acabado), (18, c.pasadas_z_acabado)] {
            let mut t: TextoFijo<8> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            self.poner(k, t.como_str());
        }
        let es = c.entrada_salida;
        for (k, v) in [(20, es.entrada.largo_recta), (21, es.entrada.radio_arco), (22, es.entrada.barrido_arco), (23, es.salida.largo_recta), (24, es.salida.radio_arco), (25, es.salida.barrido_arco), (26, es.solape)] {
            self.poner(k, q(v).como_str());
        }
        self.poner(41, q(o.op.cajera.opciones.remecanizar).como_str());
        self.poner(42, q(o.op.cajera.opciones.solape_abierta).como_str());
        self.poner(54, q(o.op.cajera.opciones.angulo).como_str());
        let ag = o.op.agujeros;
        for (k, v) in [(43, ag.diametro), (44, ag.paso_radial), (45, ag.paso_helice), (47, o.op.grabado_ancho)] {
            self.poner(k, q(v).como_str());
        }
        let mut t: TextoFijo<8> = TextoFijo::vacio();
        let _ = write!(t, "{}", ag.pasadas_rosca);
        self.poner(46, t.como_str());
        let pl = o.op.planeado;
        for (k, v) in [(38, pl.paso), (39, pl.sobrepaso), (40, pl.extension)] {
            self.poner(k, q(v).como_str());
        }
        let cj = o.op.cajera;
        for (k, v) in [(29, cj.sobremetal_pared), (30, cj.sobremetal_piso), (31, cj.opciones.paso), (33, cj.opciones.separacion_acabado), (34, cj.paso_z), (36, cj.paso_z_acabado), (37, cj.opciones.helice)] {
            self.poner(k, q(v).como_str());
        }
        for (k, v) in [(32, cj.opciones.acabados), (35, cj.pasadas_z_acabado)] {
            let mut t: TextoFijo<8> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            self.poner(k, t.como_str());
        }
        let ch = c.chaflan.unwrap_or(cam_biblioteca::proceso::Chaflan { ancho: Q64::UNO, punta: Q64::de_fraccion(1, 2) });
        self.poner(27, q(ch.ancho).como_str());
        self.poner(28, q(ch.punta).como_str());
        self.poner(9, q(o.op.perforado.picoteo).como_str());
        self.poner(10, q(o.op.perforado.espera).como_str());
        self.poner(55, q(o.op.perforado.chaflan).como_str());
        self.poner(48, o.op.texto_antes.como_str());
        self.poner(49, o.op.texto_despues.como_str());
        for (k, r) in [(50, o.op.referencia.entrada), (52, o.op.referencia.salida)] {
            let (x, y) = r.map_or((TextoFijo::vacio(), TextoFijo::vacio()), |r| (q(r.x), q(r.y)));
            self.poner(k, x.como_str());
            self.poner(k + 1, y.como_str());
        }
        self.refrescar_alturas();
        self.sin_foco();
    }

    /// La página que se ve.
    pub fn pagina(&self) -> Pagina {
        self.pagina
    }

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    /// La altura `k` (0 despeje … 4 profundidad), si existe.
    fn altura(&self, k: usize) -> Option<Altura> {
        let e = &self.op().enlace;
        [e.despeje, Some(e.retiro), Some(e.plano_avance), Some(e.tope), Some(e.profundidad)][k]
    }

    /// ¿Se puede escribir en el campo? Las asociativas toman la altura de la
    /// geometría o del stock: el campo muestra cuánto da, en gris.
    fn editable(&self, campo: usize) -> bool {
        match campo {
            4..=8 => self.altura(campo - 4).is_some_and(|a| a.modo != ModoAltura::Asociativo),
            27 | 28 => self.op().op.contorno.chaflan.is_some(),
            9 => matches!(self.op().op.perforado.ciclo, CicloPerforado::Picoteo | CicloPerforado::Rompevirutas),
            10 => self.op().op.perforado.ciclo == CicloPerforado::Espera,
            _ => true,
        }
    }

    /// Los campos de las alturas, desde la operación: el valor escrito, o en las
    /// asociativas la Z que resulta.
    fn refrescar_alturas(&mut self) {
        let z = self.grupo.alturas_resueltas(self.indice);
        for k in 0..5 {
            let Some(a) = self.altura(k) else { continue };
            let v = if a.modo == ModoAltura::Asociativo { z[k] } else { Some(a.valor) };
            match v {
                // Un número escrito o «pasante»: siempre entra en el campo.
                Some(v) => { self.poner(4 + k, q(v).como_str()); }
                None => { self.poner(4 + k, "pasante"); }
            }
        }
    }

    /// Lo escrito en las alturas editables pasa a la operación (lo que no se lee, queda).
    fn tomar_alturas(&mut self) {
        for k in 0..5 {
            if !self.editable(4 + k) {
                continue;
            }
            if let Some(v) = Q64::leer(sin_coma(self.texto(4 + k).como_str()).como_bytes()) {
                if let Some(a) = self.modo_mut(k) {
                    a.valor = v;
                }
            }
        }
    }

    /// Cambia el modo de la altura `k` sin que la altura salte: el valor se
    /// convierte para dar la misma Z.
    fn cambiar_modo(&mut self, k: usize, modo: ModoAltura) {
        self.tomar_alturas();
        let z = self.grupo.alturas_resueltas(self.indice);
        let tope = if k == 3 { Q64::CERO } else { z[3].unwrap_or(Q64::CERO) };
        let zk = z[k];
        if let Some(a) = self.modo_mut(k) {
            a.modo = modo;
            if let Some(zk) = zk {
                match a.modo {
                    ModoAltura::Absoluto => a.valor = zk,
                    ModoAltura::Incremental => a.valor = zk - tope,
                    ModoAltura::Asociativo => {}
                }
            }
        }
        self.soltar_si_no_se_escribe();
        self.refrescar_alturas();
    }

    fn op(&self) -> &crate::gestor::OperacionCam {
        &self.grupo.ops()[self.indice]
    }

    fn op_mut(&mut self) -> &mut crate::gestor::OperacionCam {
        let i = self.indice;
        self.grupo.op_mut(i).expect("la operación existe mientras el diálogo está abierto")
    }

    /// ¿La página aplica a esta operación? (⊘ si no).
    fn aplica(&self, p: Pagina) -> bool {
        match p {
            Pagina::Geometria => crate::gestor::de_agujeros(self.op().op.tipo),
            Pagina::EntradaSalida => self.es_contorno(),
            _ => true,
        }
    }

    /// ¿La página tiene algo cambiado respecto de lo que había? (✓).
    fn editada(&self, p: Pagina) -> bool {
        let (a, b) = (self.op(), &self.original);
        match p {
            Pagina::Tipo => a.comentario != b.comentario || a.op.tipo != b.op.tipo,
            Pagina::Herramienta => a.op.herramienta != b.op.herramienta,
            Pagina::Corte => {
                // Lo del contorno menos la entrada y la salida (que tienen su página).
                let sin_guias = |c: cam_biblioteca::proceso::ParamContorno| cam_biblioteca::proceso::ParamContorno { entrada_salida: cam_biblioteca::generador::EntradaSalida::NINGUNA, ..c };
                a.op.sentido != b.op.sentido || a.op.puentes != b.op.puentes || a.op.paso_lateral != b.op.paso_lateral || a.op.sobremetal != b.op.sobremetal || a.op.perforado != b.op.perforado || sin_guias(a.op.contorno) != sin_guias(b.op.contorno) || a.op.cajera != b.op.cajera || a.op.planeado != b.op.planeado || a.op.agujeros != b.op.agujeros || a.op.grabado_ancho != b.op.grabado_ancho || a.op.relieve != b.op.relieve
            }
            Pagina::Enlace => a.enlace != b.enlace,
            Pagina::Refrigerante => a.op.refrigerante != b.op.refrigerante,
            Pagina::Texto => a.op.texto_antes != b.op.texto_antes || a.op.texto_despues != b.op.texto_despues,
            Pagina::Referencia => a.op.referencia != b.op.referencia,
            Pagina::Geometria => a.agujeros != b.agujeros,
            Pagina::EntradaSalida => a.op.contorno.entrada_salida != b.op.contorno.entrada_salida,
            Pagina::Vista => false,
        }
    }

    /// Los campos de la página que se ven.
    fn campos_de(&self, p: Pagina) -> &'static [usize] {
        match p {
            Pagina::Tipo => &[0],
            Pagina::Corte => match self.op().op.tipo {
                TipoOperacion::Perforado => &[9, 10, 55],
                TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior => &[1, 11, 12, 13, 14, 15, 16, 17, 18, 19, 27, 28],
                TipoOperacion::Vaciado => match self.op().op.cajera.opciones.estrategia {
                    EstrategiaCajera::Zigzag | EstrategiaCajera::UnSentido | EstrategiaCajera::DelMaterial => &[29, 30, 31, 32, 33, 34, 35, 36, 37, 41, 42, 54],
                    _ => &[29, 30, 31, 32, 33, 34, 35, 36, 37, 41, 42],
                },
                TipoOperacion::Planeado => &[38, 39, 40],
                TipoOperacion::FresadoCircular => &[43, 44],
                TipoOperacion::MandrinadoHelicoidal => &[43, 44, 45],
                TipoOperacion::FresadoRosca => &[43, 45, 46],
                TipoOperacion::Ranura => &[44],
                TipoOperacion::Grabado => &[1, 47],
                TipoOperacion::Relieve => &[2, 3],
                TipoOperacion::TalladoV => &[2],
                // La sierra no tiene nada propio: la profundidad y el disco ya tienen su página.
                TipoOperacion::Sierra => &[],
            },
            Pagina::Enlace => &[4, 5, 6, 7, 8],
            Pagina::EntradaSalida => &[20, 21, 22, 23, 24, 25, 26],
            Pagina::Texto => &[48, 49],
            Pagina::Referencia => &[50, 51, 52, 53],
            _ => &[],
        }
    }
    /// Los agujeros que ve la operación (los propios o los de la otra), hasta
    /// `MAX_VISTOS`, y cuántos hay en total.
    fn candidatos(&self, dib: &Dibujo) -> ([Punto2; MAX_VISTOS], usize, usize) {
        let (capa, _) = self.grupo.agujeros_de(self.op());
        let mut v = [Punto2::ORIGEN; MAX_VISTOS];
        let (mut n, mut total) = (0, 0);
        agujeros_de_capa(dib.elementos, dib.puntos, &capa, |q| {
            if n < MAX_VISTOS {
                v[n] = q;
                n += 1;
            }
            total += 1;
        });
        (v, n, total)
    }

    /// «Agujeros de»: esta operación y después cada una de las otras 2D que
    /// Las herramientas que muestra la lista con el filtro de ahora.
    fn lista(&self, bib: &Biblioteca) -> ([u32; MAX_LISTA], usize) {
        let tipo = self.op().op.tipo;
        let mut out = [0u32; MAX_LISTA];
        let mut n = 0;
        for f in bib.iter() {
            let h = &f.herramienta;
            let fresa = h.corte_lateral == CorteLateral::Si;
            let broca = h.perfora();
            let entra = match self.filtro {
                Filtro::Aptas => match tipo {
                    // Lo que perfora: la broca, el escariador, el mandrinador, el avellanador, el macho.
                    TipoOperacion::Perforado => h.perfora(),
                    TipoOperacion::Grabado => true,
                    _ => fresa,
                },
                Filtro::Fresas => fresa && h.tipo == TipoHerramienta::Fresa,
                Filtro::Brocas => broca,
                Filtro::Todas => true,
            };
            if entra && n < out.len() {
                out[n] = f.numero_t;
                n += 1;
            }
        }
        (out, n)
    }
    fn modo_mut(&mut self, k: usize) -> Option<&mut Altura> {
        let e = &mut self.op_mut().enlace;
        match k {
            0 => e.despeje.as_mut(),
            1 => Some(&mut e.retiro),
            2 => Some(&mut e.plano_avance),
            3 => Some(&mut e.tope),
            _ => Some(&mut e.profundidad),
        }
    }

    /// Pasa los campos a la operación y valida. `false` (con el error) si algo no vale.
    fn aplicar(&mut self) -> bool {
        self.error = TextoFijo::vacio();
        // El paso lateral y el sobremetal (2 y 3) solo tienen campo en el relieve (y el paso, en
        // el tallado en V): si no, quedan.
        let mut leer = [Q64::CERO; 48];
        (leer[2], leer[3]) = (self.op().op.paso_lateral, self.op().op.sobremetal);
        let con_campos: &[(usize, &str)] = match self.op().op.tipo {
            TipoOperacion::Relieve => &[(2, "Paso lateral"), (3, "Sobremetal")],
            TipoOperacion::TalladoV => &[(2, "Paso lateral")],
            _ => &[],
        };
        {
            for &(k, nombre) in con_campos {
                let t: TextoFijo<256> = self.texto(k);
                match Q64::leer(sin_coma(t.como_str()).como_bytes()) {
                    Some(v) => leer[k] = v,
                    None => {
                        let _ = write!(self.error, "{nombre}: no es una medida válida.");
                        return false;
                    }
                }
            }
        }
        let mut enteros = [0u8; 48];
        for i in 4..48 {
            let texto: TextoFijo<256> = self.texto(i);
            let c = texto.como_str();
            if !self.editable(i) {
                continue;
            }
            let tipo = self.op().op.tipo;
            if (43..=47).contains(&i) && !self.campos_de(Pagina::Corte).contains(&i) {
                continue;
            }
            if i == 46 {
                if tipo != TipoOperacion::FresadoRosca {
                    continue;
                }
                match c.trim().parse::<u8>() {
                    Ok(v) if v >= 1 => enteros[i] = v,
                    _ => {
                        self.error = TextoFijo::de("Pasadas de la rosca: un número entero, de 1 para arriba.");
                        return false;
                    }
                }
                continue;
            }
            if matches!(i, 32 | 35) {
                if self.op().op.tipo != TipoOperacion::Vaciado {
                    continue;
                }
                match c.trim().parse::<u8>() {
                    Ok(v) => enteros[i] = v,
                    Err(_) => {
                        let _ = write!(self.error, "{}: tiene que ser un número entero.", nombre_cajera(i));
                        return false;
                    }
                }
                continue;
            }
            if ((29..=37).contains(&i) || i == 41 || i == 42) && self.op().op.tipo != TipoOperacion::Vaciado {
                continue;
            }
            if (38..=40).contains(&i) && self.op().op.tipo != TipoOperacion::Planeado {
                continue;
            }
            if matches!(i, 13 | 15 | 18) {
                // Cantidades de pasadas: enteros.
                if !self.es_contorno() {
                    continue;
                }
                match c.trim().parse::<u8>() {
                    Ok(v) => enteros[i] = v,
                    Err(_) => {
                        let _ = write!(self.error, "{}: tiene que ser un número entero.", nombre_contorno(i));
                        return false;
                    }
                }
                continue;
            }
            if (11..=28).contains(&i) && !self.es_contorno() {
                continue;
            }
            match Q64::leer(sin_coma(c).como_bytes()) {
                Some(v) => leer[i] = v,
                None => {
                    let nombre = match i {
                        2 => "Paso lateral",
                        3 => "Sobremetal",
                        9 => "Picoteo",
                        10 => "Espera",
                        11..=19 => nombre_contorno(i),
                        20..=26 => nombre_guia(i),
                        29..=37 => nombre_cajera(i),
                        43 => "Diámetro",
                        44 => "Paso radial",
                        45 => "Paso",
                        47 => "Ancho del grabado",
                        41 => "Diámetro de la herramienta anterior",
                        42 => "Solape del lado abierto",
                        38 => "Paso del planeado",
                        39 => "Sobrepaso",
                        40 => "Extensión",
                        27 => "Ancho del chaflán",
                        28 => "Punta del chaflán",
                        k => ALTURAS[k - 4].0,
                    };
                    let _ = write!(self.error, "{nombre}: no es una medida válida.");
                    return false;
                }
            }
        }
        let Ok(puentes) = self.texto(1).como_str().trim().parse::<u8>() else {
            self.error = TextoFijo::de("Puentes: tiene que ser un número entero.");
            return false;
        };
        if puentes > MAX_PUENTES {
            let _ = write!(self.error, "Puentes: como mucho {MAX_PUENTES}.");
            return false;
        }
        let comentario = TextoFijo::de(self.texto(0).como_str());
        // El texto en el programa: una línea de G-code cada uno (vacío, nada).
        let mut textos = [cam_biblioteca::proceso::TextoPrograma::VACIO; 2];
        for (k, nombre) in [(0, "Antes de la operación"), (1, "Después de la operación")] {
            let t = self.texto(48 + k);
            let t = t.como_str().trim();
            if t.len() > 64 {
                let _ = write!(self.error, "{nombre}: como mucho 64 letras.");
                return false;
            }
            if let Err(m) = cam_biblioteca::proceso::validar_texto_programa(t) {
                let _ = write!(self.error, "{nombre}: {m}.");
                return false;
            }
            textos[k] = cam_biblioteca::proceso::TextoPrograma::nuevo(t);
        }
        // El ángulo de las filas (zigzag y un sentido); vacío = 0.
        let angulo = if self.campos_de(Pagina::Corte).contains(&54) {
            let t = self.texto(54);
            let t = t.como_str().trim();
            if t.is_empty() {
                Some(Q64::CERO)
            } else {
                match Q64::leer(sin_coma(t).como_bytes()) {
                    Some(v) => Some(v),
                    None => {
                        self.error = TextoFijo::de("Ángulo de las filas: tiene que ser un número (grados).");
                        return false;
                    }
                }
            }
        } else {
            None
        };
        // El chaflán de la boca (perforado): vacío = sin chaflán.
        let chaflan_boca = if self.campos_de(Pagina::Corte).contains(&55) {
            let t = self.texto(55);
            let t = t.como_str().trim();
            if t.is_empty() {
                Some(Q64::CERO)
            } else {
                match Q64::leer(sin_coma(t).como_bytes()) {
                    Some(v) if v >= Q64::CERO => Some(v),
                    _ => {
                        self.error = TextoFijo::de("Chaflán de la boca: tiene que ser una medida (0 = sin chaflán).");
                        return false;
                    }
                }
            }
        } else {
            None
        };
        // Los puntos de referencia: X e Y, o ninguno.
        let mut referencia = cam_biblioteca::proceso::Referencia::NINGUNA;
        for (k, nombre) in [(50, "Entrada"), (52, "Salida")] {
            let (x, y) = (self.texto(k), self.texto(k + 1));
            let (x, y) = (x.como_str().trim(), y.como_str().trim());
            let r = match (x.is_empty(), y.is_empty()) {
                (true, true) => None,
                (false, false) => match (Q64::leer(sin_coma(x).como_bytes()), Q64::leer(sin_coma(y).como_bytes())) {
                    (Some(x), Some(y)) => Some(motor::q64::Punto2::new(x, y)),
                    _ => {
                        let _ = write!(self.error, "{nombre}: X e Y tienen que ser medidas.");
                        return false;
                    }
                },
                _ => {
                    let _ = write!(self.error, "{nombre}: hacen falta X e Y (o ninguno de los dos).");
                    return false;
                }
            };
            if k == 50 {
                referencia.entrada = r;
            } else {
                referencia.salida = r;
            }
        }
        let editable: [bool; 5] = core::array::from_fn(|k| self.editable(4 + k));
        {
            let o = self.op_mut();
            o.comentario = comentario;
            (o.op.texto_antes, o.op.texto_despues) = (textos[0], textos[1]);
            o.op.referencia = referencia;
            if let Some(a) = angulo {
                o.op.cajera.opciones.angulo = a;
            }
            o.op.puentes = puentes;
            o.op.paso_lateral = leer[2];
            o.op.sobremetal = leer[3];
            if matches!(o.op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) {
                let c = &mut o.op.contorno;
                c.sobremetal_pared = leer[11];
                c.sobremetal_piso = leer[12];
                c.pasadas_desbaste = enteros[13];
                c.separacion_desbaste = leer[14];
                c.pasadas_acabado = enteros[15];
                c.separacion_acabado = leer[16];
                c.paso_z = leer[17];
                c.pasadas_z_acabado = enteros[18];
                c.paso_z_acabado = leer[19];
                let es = &mut c.entrada_salida;
                (es.entrada.largo_recta, es.entrada.radio_arco, es.entrada.barrido_arco) = (leer[20], leer[21], leer[22]);
                (es.salida.largo_recta, es.salida.radio_arco, es.salida.barrido_arco) = (leer[23], leer[24], leer[25]);
                es.solape = leer[26];
                if c.chaflan.is_some() {
                    c.chaflan = Some(cam_biblioteca::proceso::Chaflan { ancho: leer[27], punta: leer[28] });
                }
            }
            if matches!(o.op.tipo, TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca | TipoOperacion::Ranura) {
                let a = &mut o.op.agujeros;
                match o.op.tipo {
                    TipoOperacion::FresadoCircular => (a.diametro, a.paso_radial) = (leer[43], leer[44]),
                    TipoOperacion::MandrinadoHelicoidal => (a.diametro, a.paso_radial, a.paso_helice) = (leer[43], leer[44], leer[45]),
                    TipoOperacion::FresadoRosca => (a.diametro, a.paso_helice, a.pasadas_rosca) = (leer[43], leer[45], enteros[46]),
                    _ => a.paso_radial = leer[44],
                }
            }
            if o.op.tipo == TipoOperacion::Grabado {
                o.op.grabado_ancho = leer[47];
            }
            if o.op.tipo == TipoOperacion::Planeado {
                let pl = &mut o.op.planeado;
                (pl.paso, pl.sobrepaso, pl.extension) = (leer[38], leer[39], leer[40]);
            }
            if o.op.tipo == TipoOperacion::Vaciado {
                let c = &mut o.op.cajera;
                c.sobremetal_pared = leer[29];
                c.sobremetal_piso = leer[30];
                c.opciones.paso = leer[31];
                c.opciones.acabados = enteros[32];
                c.opciones.separacion_acabado = leer[33];
                c.paso_z = leer[34];
                c.pasadas_z_acabado = enteros[35];
                c.paso_z_acabado = leer[36];
                c.opciones.helice = leer[37];
                c.opciones.remecanizar = leer[41];
                c.opciones.solape_abierta = leer[42];
            }
            if o.op.tipo == TipoOperacion::Perforado {
                if matches!(o.op.perforado.ciclo, CicloPerforado::Picoteo | CicloPerforado::Rompevirutas) {
                    o.op.perforado.picoteo = leer[9];
                }
                if o.op.perforado.ciclo == CicloPerforado::Espera {
                    o.op.perforado.espera = leer[10];
                }
                if let Some(c) = chaflan_boca {
                    o.op.perforado.chaflan = c;
                }
            }
            if let Some(d) = o.enlace.despeje.as_mut().filter(|_| editable[0]) {
                d.valor = leer[4];
            }
            for (k, a) in [&mut o.enlace.retiro, &mut o.enlace.plano_avance, &mut o.enlace.tope, &mut o.enlace.profundidad].into_iter().enumerate() {
                if editable[k + 1] {
                    a.valor = leer[k + 5];
                }
            }
        }
        // Validar como lo va a usar el generador: las alturas ya resueltas.
        let (e, prof) = self.grupo.enlace_absoluto(self.indice);
        let retiro = e.retiro.unwrap_or(self.grupo.stock.z_seguro);
        let error = if retiro <= e.tope {
            Some("El retiro tiene que estar arriba del tope del material.")
        } else if e.despeje.is_some_and(|d| d < retiro) {
            Some("El despeje tiene que estar a la altura del retiro o más arriba.")
        } else if self.op().enlace.plano_avance.modo != ModoAltura::Asociativo && e.plano_avance.is_some_and(|p| p <= e.tope) {
            Some("El plano de avance tiene que estar arriba del tope del material.")
        } else if matches!(prof, Profundidad::Fija(d) if d <= Q64::CERO) {
            Some("La profundidad tiene que bajar desde el tope (mayor que cero).")
        } else if self.op().op.paso_lateral < Q64::CERO || self.op().op.sobremetal < Q64::CERO {
            Some("El paso lateral y el sobremetal no pueden ser negativos.")
        } else if self.op().op.perforado.picoteo < Q64::CERO || self.op().op.perforado.espera < Q64::CERO {
            Some("El picoteo y la espera no pueden ser negativos.")
        } else if let Some(m) = self.es_contorno().then(|| validar_contorno(&self.op().op.contorno)).flatten() {
            Some(m)
        } else if let Some(m) = (self.op().op.tipo == TipoOperacion::Vaciado).then(|| validar_cajera(&self.op().op.cajera)).flatten() {
            Some(m)
        } else if [self.op().op.agujeros.diametro, self.op().op.agujeros.paso_radial, self.op().op.agujeros.paso_helice, self.op().op.grabado_ancho].iter().any(|v| *v < Q64::CERO) {
            Some("El diámetro, los pasos y el ancho no pueden ser negativos.")
        } else if self.op().op.tipo == TipoOperacion::FresadoRosca && self.op().op.agujeros.paso_helice <= Q64::CERO {
            Some("La rosca necesita el paso (por ejemplo 1,75 para M12).")
        } else if self.op().op.tipo == TipoOperacion::Planeado && [self.op().op.planeado.paso, self.op().op.planeado.sobrepaso, self.op().op.planeado.extension].iter().any(|v| *v < Q64::CERO) {
            Some("El paso, el sobrepaso y la extensión no pueden ser negativos.")
        } else {
            None
        };
        if let Some(m) = error {
            self.error = TextoFijo::de(m);
            return false;
        }
        true
    }
    // ── Los campos, en sus hojas ─────────────────────────────────────

    /// Lo escrito en el campo `i`.
    fn texto(&self, i: usize) -> TextoFijo<256> {
        match donde(i) {
            Some((id, f)) => ver_hoja!(self, id, h => TextoFijo::de(h.linea(f).texto())),
            None => TextoFijo::vacio(),
        }
    }

    /// Pone el texto del campo `i`.
    fn poner(&mut self, i: usize, t: &str) {
        if let Some((id, f)) = donde(i) {
            con_hoja!(self, id, h => h.poner(f, t));
        }
    }

    /// El campo con el foco.
    fn foco(&self) -> Option<usize> {
        IDS.into_iter().find_map(|id| campos_de_la_hoja(id).iter().find(|c| ver_hoja!(self, id, h => h.d.tiene_foco(c.1))).map(|c| c.0))
    }

    /// El foco al campo `i` (y a ningún otro lado).
    fn enfocar_campo(&mut self, i: usize) {
        self.sin_foco();
        if let Some((id, f)) = donde(i) {
            con_hoja!(self, id, h => h.enfocar(f));
        }
    }

    /// Nada con el foco, en ninguna hoja.
    fn sin_foco(&mut self) {
        self.marco.d.sin_foco();
        for id in IDS {
            con_hoja!(self, id, h => h.d.sin_foco());
        }
    }

    /// Si el campo con el foco ya no se escribe (cambió el ciclo, se apagó el chaflán), lo suelta.
    fn soltar_si_no_se_escribe(&mut self) {
        if self.foco().is_some_and(|f| !self.editable(f)) {
            self.sin_foco();
        }
    }

    /// El tipo elegido a mano en la página Tipo.
    fn poner_tipo(&mut self, t: TipoOperacion) {
        let o = self.op_mut();
        if o.op.tipo != t {
            o.op.tipo = t;
            o.op.puentes = cam_biblioteca::proceso::puentes_de(t);
            o.tipo_manual = true;
            let mut p: TextoFijo<8> = TextoFijo::vacio();
            let _ = write!(p, "{}", o.op.puentes);
            self.poner(1, p.como_str());
            // El foco queda en la desplegable del tipo: las flechas siguen eligiendo.
            self.soltar_si_no_se_escribe();
        }
    }

    /// Pasa a la página `p`.
    fn ir_a(&mut self, p: Pagina) {
        if self.pagina != p {
            self.pagina = p;
            self.sin_foco();
            self.hover_agujero = None;
        }
    }

    /// De qué otras operaciones se pueden tomar los agujeros (las 2D que tienen los suyos): sus
    /// índices, cuántas, cuál de las opciones va elegida (0 = esta operación) y si la elegida
    /// ya no está (va como una opción de más, al final).
    fn origenes_de_agujeros(&self) -> ([usize; crate::gestor::MAX_OPS], usize, usize, bool) {
        let ops = self.grupo.ops();
        let propio = ops[self.indice].origen;
        let mut cand = [0usize; crate::gestor::MAX_OPS];
        let mut n = 0;
        for (j, o) in ops.iter().enumerate() {
            if j != self.indice && o.origen != propio && o.agujeros.de.is_none() && n < cand.len() {
                cand[n] = j;
                n += 1;
            }
        }
        let (elegido, no_esta) = match ops[self.indice].agujeros.de {
            None => (0, false),
            Some(de) => match cand[..n].iter().position(|&j| ops[j].origen == de) {
                Some(k) => (k + 1, false),
                None => (n + 1, true),
            },
        };
        (cand, n, elegido, no_esta)
    }

    /// La hoja de la página elegida (ninguna si la página no aplica a esta operación).
    fn hoja_activa(&self) -> Option<Id> {
        if !self.aplica(self.pagina) || self.pagina == Pagina::Vista {
            return None;
        }
        Some(match self.pagina {
            Pagina::Tipo | Pagina::Herramienta | Pagina::Refrigerante | Pagina::Texto | Pagina::Referencia | Pagina::Geometria | Pagina::Vista => Id::General,
            Pagina::EntradaSalida => Id::Guias,
            Pagina::Enlace => Id::Enlace,
            Pagina::Corte => match self.op().op.tipo {
                TipoOperacion::Perforado => Id::Perforado,
                TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior | TipoOperacion::Grabado | TipoOperacion::Sierra => Id::Contorno,
                TipoOperacion::Vaciado => Id::Cajera,
                TipoOperacion::Planeado => Id::Planeado,
                TipoOperacion::Relieve | TipoOperacion::TalladoV => Id::Relieve,
                TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca | TipoOperacion::Ranura => Id::Agujeros,
            },
        })
    }

    /// Las condiciones de la hoja `id`.
    fn condiciones(&self, id: Id, bib: &Biblioteca) -> u128 {
        match id {
            Id::General => general::condiciones(self, bib),
            Id::Perforado => perforado::condiciones(self),
            Id::Contorno => contorno::condiciones(self),
            Id::Cajera => cajera::condiciones(self),
            Id::Agujeros => agujeros::condiciones(self),
            Id::Planeado => 0,
            Id::Relieve => relieve::condiciones(self),
            Id::Guias => 0,
            Id::Enlace => enlace::condiciones(self),
        }
    }

    /// Ubica el marco y la hoja activa, y les pone lo que tiene la operación.
    fn preparar(&mut self, bib: &Biblioteca) {
        let pie = Rect::new(self.area.x, self.area.y, self.area.w, self.area.h.saturating_sub(8));
        let l = marco::lugares(self, bib);
        self.marco.ubicar(pie, &l);
        marco::sincronizar(self);
        match self.hoja_activa() {
            Some(Id::General) => {
                let l = general::lugares(self);
                self.general.ubicar(pie, &l);
                general::sincronizar(self, bib);
            }
            Some(Id::Perforado) => {
                let l = perforado::lugares(self);
                self.perforado.ubicar(pie, &l);
                perforado::sincronizar(self);
            }
            Some(Id::Contorno) => {
                let l = contorno::lugares(self);
                self.contorno.ubicar(pie, &l);
                contorno::sincronizar(self);
            }
            Some(Id::Cajera) => {
                let l = cajera::lugares(self);
                self.cajera.ubicar(pie, &l);
                cajera::sincronizar(self);
            }
            Some(Id::Agujeros) => {
                let l = agujeros::lugares(self);
                self.agujeros.ubicar(pie, &l);
                agujeros::sincronizar(self);
            }
            Some(Id::Planeado) => {
                let l = planeado::lugares(self);
                self.planeado.ubicar(pie, &l);
                planeado::sincronizar(self);
            }
            Some(Id::Relieve) => {
                let l = relieve::lugares(self);
                self.relieve.ubicar(pie, &l);
                relieve::sincronizar(self);
            }
            Some(Id::Guias) => {
                let l = guias::lugares(self);
                self.guias.ubicar(pie, &l);
                guias::sincronizar(self);
            }
            Some(Id::Enlace) => {
                let l = enlace::lugares(self);
                self.enlace.ubicar(pie, &l);
                enlace::sincronizar(self);
            }
            None => {}
        }
    }

    /// Una vuelta sin suceso en el marco y la hoja activa: lo que cambió se ve ya.
    fn refrescar(&mut self, bib: &Biblioteca) {
        self.preparar(bib);
        let e = Entrada::en(self.puntero.x as i64, self.puntero.y as i64, Suceso::Nada);
        let c = marco::condiciones(self, bib);
        self.marco.vuelta(&e, c);
        if let Some(id) = self.hoja_activa() {
            let c = self.condiciones(id, bib);
            con_hoja!(self, id, h => h.vuelta(&e, c));
        }
    }

    /// Lo que se ve (para pedir dibujar solo si cambió algo).
    fn foto(&self) -> u64 {
        let h = self.hoja_activa().map_or(0, |id| ver_hoja!(self, id, h => h.foto()));
        self.marco.foto() ^ h.rotate_left(1) ^ (self.hover_agujero.map_or(u64::MAX, |k| k as u64)).rotate_left(7)
    }

    /// ¿Hay una lista desplegable abierta?
    fn lista_abierta(&self) -> bool {
        self.marco.lista_abierta() || self.hoja_activa().is_some_and(|id| ver_hoja!(self, id, h => h.lista_abierta()))
    }

    /// Lo que hace una función (de cualquier hoja). `Some` cierra el diálogo con esa respuesta.
    fn ejecutar(&mut self, nombre: &str, bib: &Biblioteca, dib: &Dibujo) -> Option<RespuestaOperacion> {
        if let Some(r) = marco::ejecutar(self, nombre) {
            return r;
        }
        let _ = general::ejecutar(self, nombre, bib, dib)
            || perforado::ejecutar(self, nombre)
            || contorno::ejecutar(self, nombre)
            || cajera::ejecutar(self, nombre, bib)
            || agujeros::ejecutar(self, nombre)
            || planeado::ejecutar(self, nombre)
            || relieve::ejecutar(self, nombre)
            || guias::ejecutar(self, nombre)
            || enlace::ejecutar(self, nombre);
        None
    }

    /// El agujero de la página Geometría más cerca de `p` (a 9 píxeles como mucho).
    fn agujero_en(&self, p: Point2D, dib: &Dibujo) -> Option<usize> {
        if self.pagina != Pagina::Geometria || !self.aplica(Pagina::Geometria) || !self.rect_plano().contains(p) {
            return None;
        }
        let (v, n, _) = self.candidatos(dib);
        let (plano, caja) = (self.rect_plano(), dib.caja(&v[..n]));
        let mut mejor: Option<(usize, i32)> = None;
        for (k, q) in v[..n].iter().enumerate() {
            let c = a_pantalla(plano, caja, *q);
            let d = (c.x - p.x).abs().max((c.y - p.y).abs());
            if d <= 9 && mejor.is_none_or(|(_, m)| d < m) {
                mejor = Some((k, d));
            }
        }
        mejor.map(|(k, _)| k)
    }

    /// Un clic en un agujero: lo suma o lo saca de los elegidos a mano.
    fn clic_agujero(&mut self, k: usize, dib: &Dibujo) {
        if self.op().agujeros.de.is_none() {
            let (v, n, _) = self.candidatos(dib);
            if k < n && !self.op_mut().agujeros.alternar(huella_punto(v[k])) {
                self.error = TextoFijo::vacio();
                let _ = write!(self.error, "A mano se eligen hasta {MAX_ELEGIDOS} agujeros.");
            }
        }
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn procesar(&mut self, ev: &Evento, area: Rect, bib: &Biblioteca, dib: &Dibujo) -> (bool, Option<RespuestaOperacion>) {
        self.area = area;
        match *ev {
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                return (false, None);
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                // Con una lista abierta, las teclas son de ella.
                if !self.lista_abierta() {
                    match k {
                        codigo::ESC => return (true, Some(RespuestaOperacion::Cancelar)),
                        codigo::TAB => {
                            self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                            self.refrescar(bib);
                            return (true, None);
                        }
                        codigo::ENTER | codigo::KP_ENTER => {
                            let r = self.aplicar().then_some(RespuestaOperacion::Aceptar);
                            self.refrescar(bib);
                            return (true, r);
                        }
                        _ => {}
                    }
                }
            }
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => self.puntero = p,
            _ => {}
        }
        self.preparar(bib);
        let antes = self.foto();
        if let Evento::MouseMove(p) = *ev {
            self.hover_agujero = if self.lista_abierta() { None } else { self.agujero_en(p, dib) };
        }
        if let Evento::MouseClick(p) = *ev {
            if !self.lista_abierta() {
                if let Some(k) = self.agujero_en(p, dib) {
                    self.clic_agujero(k, dib);
                    self.refrescar(bib);
                    return (true, None);
                }
                // El foco es de una sola hoja: el clic en la página se lo saca al marco, y al revés.
                let en_pagina = p.x >= self.x_derecha() - 8 && p.y > self.area.y + 48 && p.y < self.rect_boton(true).y - 44;
                if en_pagina {
                    self.marco.d.sin_foco();
                } else if let Some(id) = self.hoja_activa() {
                    con_hoja!(self, id, h => h.d.sin_foco());
                }
            }
        }
        let e = Entrada::de_evento(ev, self.puntero).con_teclado(self.teclado);
        let c = marco::condiciones(self, bib);
        let corrio_marco = self.marco.vuelta(&e, c);
        let corrio_hoja = match self.hoja_activa() {
            Some(id) => {
                let c = self.condiciones(id, bib);
                con_hoja!(self, id, h => h.vuelta(&e, c))
            }
            None => hoja::Corrio { nombres: [""; 8], n: 0 },
        };
        let mut respuesta = None;
        let mut corrio = corrio_marco.n + corrio_hoja.n > 0;
        for nombre in corrio_marco.iter().chain(corrio_hoja.iter()) {
            if let Some(r) = self.ejecutar(nombre, bib, dib) {
                respuesta = Some(r);
            }
        }
        // Lo escrito cambia lo que se ve (el texto del campo).
        corrio |= matches!(ev, Evento::TeclaPresionada(_));
        self.refrescar(bib);
        let movio = matches!(ev, Evento::MouseMove(_));
        (corrio && !movio || antes != self.foto() || respuesta.is_some(), respuesta)
    }

    fn mover_foco(&mut self, d: isize) {
        let mut campos = [0usize; 48];
        let mut n = 0;
        for &c in self.campos_de(self.pagina) {
            if self.editable(c) {
                campos[n] = c;
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        let actual = self.foco().and_then(|f| campos[..n].iter().position(|&c| c == f));
        let i = match actual {
            Some(i) => (i as isize + d).rem_euclid(n as isize) as usize,
            None => 0,
        };
        self.enfocar_campo(campos[i]);
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, bib: &Biblioteca, dib: &Dibujo) {
        self.area = area;
        self.refrescar(bib);
        let tm = marco::textos(self, bib);
        let tm: [&str; 12] = core::array::from_fn(|k| tm[k].como_str());
        self.marco.dibujar(s, p, &tm, &marco::Paginas);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        self.dibujar_marcas(s, p);
        let activa = self.hoja_activa();
        match activa {
            Some(Id::General) => {
                let n = self.candidatos(dib).2;
                let t = general::textos(self, n);
                let o = general::opciones(self, bib);
                self.general.dibujar(s, p, &[t[0].como_str(), t[1].como_str(), t[2].como_str()], &o);
            }
            Some(Id::Perforado) => self.perforado.dibujar(s, p, &[], &perforado::Opciones),
            Some(Id::Contorno) => self.contorno.dibujar(s, p, &[], &contorno::Opciones),
            Some(Id::Cajera) => {
                let t = cajera::textos(self);
                self.cajera.dibujar(s, p, &[t[0].como_str(), t[1].como_str()], &cajera::Opciones);
            }
            Some(Id::Agujeros) => {
                let t = agujeros::textos(self);
                let t: [&str; 5] = core::array::from_fn(|k| t[k].como_str());
                self.agujeros.dibujar(s, p, &t, &agujeros::Opciones);
            }
            Some(Id::Planeado) => self.planeado.dibujar(s, p, &[], &planeado::Opciones),
            Some(Id::Relieve) => self.relieve.dibujar(s, p, &[], &relieve::Opciones),
            Some(Id::Guias) => self.guias.dibujar(s, p, &[], &rustgraph_interfaz::capas::SinRenglones),
            Some(Id::Enlace) => {
                let t = enlace::textos(self);
                let t: [&str; 5] = core::array::from_fn(|k| t[k].como_str());
                self.enlace.dibujar(s, p, &t, &enlace::Opciones);
            }
            None => {}
        }
        self.dibujar_dibujos(s, p, dib);
        // Encima de todo, la lista abierta de una desplegable.
        self.marco.dibujar_listas(s, p, &tm, &marco::Paginas);
        match activa {
            Some(Id::General) => {
                let n = self.candidatos(dib).2;
                let t = general::textos(self, n);
                let o = general::opciones(self, bib);
                self.general.dibujar_listas(s, p, &[t[0].como_str(), t[1].como_str(), t[2].como_str()], &o);
            }
            Some(Id::Perforado) => self.perforado.dibujar_listas(s, p, &[], &perforado::Opciones),
            Some(Id::Contorno) => self.contorno.dibujar_listas(s, p, &[], &contorno::Opciones),
            Some(Id::Cajera) => self.cajera.dibujar_listas(s, p, &[], &cajera::Opciones),
            Some(Id::Agujeros) => self.agujeros.dibujar_listas(s, p, &[], &agujeros::Opciones),
            Some(Id::Planeado) => self.planeado.dibujar_listas(s, p, &[], &planeado::Opciones),
            Some(Id::Relieve) => self.relieve.dibujar_listas(s, p, &[], &relieve::Opciones),
            Some(Id::Enlace) => self.enlace.dibujar_listas(s, p, &[], &enlace::Opciones),
            Some(Id::Guias) | None => {}
        }
    }

    /// El foco a lo que está en `p` en la página (pruebas).
    #[cfg(test)]
    fn enfocar_en(&mut self, p: Point2D) -> bool {
        self.sin_foco();
        self.hoja_activa().is_some_and(|id| con_hoja!(self, id, h => h.enfocar_en(p.x as i64, p.y as i64)))
    }

    /// Las piezas del marco y de la hoja activa que no se pudieron ubicar (pruebas).
    #[cfg(test)]
    fn mal_ubicadas(&self) -> usize {
        let h = self.hoja_activa().map_or(0, |id| ver_hoja!(self, id, h => h.mal_ubicadas(self.area)));
        self.marco.mal_ubicadas(self.area) + h
    }

    /// El tipo siguiente de los que se eligen, como si se lo eligiera en la página Tipo (pruebas).
    #[cfg(test)]
    pub(crate) fn siguiente_tipo(&mut self) {
        let i = TIPOS_ELEGIBLES.iter().position(|t| *t == self.op().op.tipo).map_or(0, |i| (i + 1) % TIPOS_ELEGIBLES.len());
        self.poner_tipo(TIPOS_ELEGIBLES[i]);
    }

    // ── Disposición ──────────────────────────────────────────────────

    /// El árbol de las páginas (una lista de filas de 24).
    fn rect_arbol(&self) -> Rect {
        Rect::new(self.area.x + 12, self.area.y + 58, 200, PAGINAS.len() as u32 * rustgraph_logica::lista::ALTO_FILA as u32)
    }

    fn rect_pagina(&self, k: usize) -> Rect {
        let a = self.rect_arbol();
        let alto = rustgraph_logica::lista::ALTO_FILA as i32;
        Rect::new(a.x, a.y + k as i32 * alto, a.w, alto as u32)
    }
    fn rect_resumen(&self) -> Rect {
        let a = self.rect_arbol();
        Rect::new(a.x, a.bottom() as i32 + 12, a.w, (self.area.bottom() as i32 - 70 - a.bottom() as i32 - 12).max(0) as u32)
    }

    fn x_derecha(&self) -> i32 {
        self.rect_arbol().right() as i32 + 20
    }

    fn rect_campo_texto(&self, campo: usize) -> Rect {
        let x = self.x_derecha() + 170;
        let y = match campo {
            0 => self.area.y + 130,
            1 => self.area.y + 118,
            // El paso lateral y el sobremetal del relieve: debajo de la estrategia y la dirección
            // (el tallado en V no las tiene: el paso va arriba).
            2 if self.op().op.tipo == TipoOperacion::TalladoV => self.area.y + 118,
            2 => self.area.y + 118 + 2 * 46,
            3 => self.area.y + 118 + 3 * 46,
            4..=8 => self.area.y + 80 + (campo - 4) as i32 * 46,
            9 => self.area.y + 118,
            10 => self.area.y + 164,
            55 => self.area.y + 344,
            11..=19 => {
                let (fila, col) = POS_CONTORNO[campo - 11];
                return Rect::new(x + col * 230, self.area.y + 164 + fila * 46, 90, 30);
            }
            20..=25 => {
                // Dos columnas (entrada, salida): recta, (perpendicular), radio, barrido.
                let (col, k) = ((campo - 20) / 3, (campo - 20) % 3);
                let fila = [0, 2, 3][k];
                return Rect::new(x + col as i32 * 200, self.area.y + 104 + fila * 46, 90, 30);
            }
            26 => self.area.y + 104 + 4 * 46 + 16,
            38..=40 => self.area.y + 164 + (campo - 38) as i32 * 46,
            47 => self.area.y + 164,
            50..=53 => {
                // Entrada arriba, salida abajo; X a la izquierda, Y a la derecha.
                let (fila, col) = ((campo as i32 - 50) / 2, (campo as i32 - 50) % 2);
                return Rect::new(x + col * 150, self.area.y + 124 + fila * 64, 100, 30);
            }
            48 => self.area.y + 104,
            49 => self.area.y + 168,
            43..=46 => {
                // En el orden en que la página los muestra.
                let fila = self.campos_de(Pagina::Corte).iter().position(|&c| c == campo).unwrap_or(0) as i32;
                self.area.y + 164 + fila * 46
            }
            41 | 42 => return Rect::new(x, self.area.y + 164 + (6 + campo as i32 - 41) * 46, 90, 30),
            54 => {
                // A la derecha de la estrategia, tras su nombre.
                let e = self.rect_estrategia();
                return Rect::new(e.right() as i32 + 200, e.y, 90, 30);
            }
            29..=37 => {
                let (fila, col) = POS_CAJERA[campo - 29];
                return Rect::new(x + col * 230, self.area.y + 164 + fila * 46, 90, 30);
            }
            27 | 28 => {
                let y = self.area.y + 164 + 5 * 46;
                return Rect::new(if campo == 27 { x + 110 } else { x + 230 }, y, 90, 30);
            }
            _ => self.area.y,
        };
        Rect::new(x, y, 110, 30)
    }

    fn rect_modo(&self, k: usize) -> Rect {
        let c = self.rect_campo_texto(4 + k);
        Rect::new(c.right() as i32 + 8, c.y, 130, 30)
    }

    /// El selector del sentido de corte (y de los otros selectores de arriba de la página).
    fn rect_sentido(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 72, 240, 30)
    }

    fn rect_agujeros_de(&self) -> Rect {
        let x = self.x_derecha();
        Rect::new(x + 170, self.area.y + 72, (self.area.right() as i32 - 16 - x - 170).clamp(120, 420) as u32, 30)
    }

    fn rect_agujeros_todos(&self) -> Rect {
        Rect::new(self.x_derecha(), self.area.y + 116, 150, 30)
    }

    fn rect_agujeros_en_orden(&self) -> Rect {
        Rect::new(self.x_derecha() + 160, self.area.y + 116, 230, 30)
    }

    fn rect_ciclo(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 72, 260, 30)
    }

    fn rect_retorno(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 210, 260, 30)
    }

    fn rect_orden(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 256, 260, 30)
    }

    fn rect_comp_punta(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 307, 20, 20)
    }
    /// Donde se dibuja la vista previa del recorrido: todo lo de la derecha.
    fn rect_previa(&self) -> Rect {
        let x = self.x_derecha();
        let y = self.area.y + 70;
        Rect::new(x, y, (self.area.right() as i32 - 16 - x).max(40) as u32, (self.area.bottom() as i32 - 120 - y).max(40) as u32)
    }

    fn rect_plano(&self) -> Rect {
        let x = self.x_derecha();
        let y = self.area.y + 186;
        Rect::new(x, y, (self.area.right() as i32 - 16 - x).max(40) as u32, (self.area.bottom() as i32 - 120 - y).max(40) as u32)
    }

    /// La casilla «perpendicular» de la entrada (0) o de la salida (1).
    fn rect_perpendicular(&self, k: usize) -> Rect {
        let c = self.rect_campo_texto(20 + 3 * k);
        Rect::new(c.x, c.y + 46 + 5, 20, 20)
    }

    /// «La salida igual que la entrada».
    fn rect_copiar_entrada(&self) -> Rect {
        let c = self.rect_campo_texto(23);
        Rect::new(c.x + 70, self.area.y + 70, 150, 26)
    }

    fn es_contorno(&self) -> bool {
        matches!(self.op().op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior)
    }

    /// El selector de la estrategia de la cajera (zigzag o un sentido).
    fn rect_estrategia(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 118, 240, 30)
    }

    /// La casilla «de adentro hacia afuera» de la espiral (a la derecha de la estrategia).
    fn rect_de_adentro(&self) -> Rect {
        let e = self.rect_estrategia();
        Rect::new(e.right() as i32 + 16, e.y + 5, 20, 20)
    }

    /// ¿Se puede elegir el tipo? (no en el 3D ni en el planeado, que no tienen geometría del dibujo).
    fn puede_cambiar_tipo(&self) -> bool {
        TIPOS_ELEGIBLES.contains(&self.op().op.tipo)
    }

    fn rect_tipo(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 64, 260, 30)
    }

    /// Las casillas de la rosca: 0 exterior, 1 a izquierda.
    fn rect_casilla_rosca(&self, k: usize) -> Rect {
        let y = self.area.y + 164 + 3 * 46 + 5;
        Rect::new(self.x_derecha() + 170 + k as i32 * 200, y, 20, 20)
    }

    /// El botón «de la anterior» del remecanizado.
    fn rect_de_la_anterior(&self) -> Rect {
        let c = self.rect_campo_texto(41);
        Rect::new(c.right() as i32 + 8, c.y, 110, 30)
    }

    /// La casilla «solo al fondo» de las vueltas de acabado de la cajera.
    fn rect_solo_al_fondo_cajera(&self) -> Rect {
        let c = self.rect_campo_texto(33);
        Rect::new(c.right() as i32 + 16, c.y + 5, 20, 20)
    }

    /// La casilla «Chaflán 2D».
    fn rect_chaflan(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 164 + 5 * 46 + 5, 20, 20)
    }

    /// El selector del tipo de compensación (a la derecha del sentido).
    fn rect_compensacion(&self) -> Rect {
        Rect::new(self.x_derecha() + 560, self.area.y + 72, 200, 30)
    }

    /// Las esquinas de afuera del contorno (a la derecha del paso Z, bajo la compensación).
    fn rect_esquinas(&self) -> Rect {
        let c = self.rect_compensacion();
        Rect::new(c.x, self.rect_campo_texto(17).y, c.w, c.h)
    }

    /// La casilla «acabado solo al fondo» del contorno.
    fn rect_solo_al_fondo(&self) -> Rect {
        let c = self.rect_campo_texto(16);
        Rect::new(c.right() as i32 + 16, c.y + 5, 20, 20)
    }

    /// Selectores y casilla de la página de perforado.
    fn rect_despeje_si(&self) -> Rect {
        let c = self.rect_campo_texto(4);
        Rect::new(c.x - 32, c.y + 5, 20, 20)
    }

    fn rect_selector(&self) -> Rect {
        Rect::new(self.x_derecha() + 170, self.area.y + 72, 240, 30)
    }

    fn rect_filtro(&self) -> Rect {
        Rect::new(self.x_derecha(), self.area.y + 70, 220, 28)
    }

    fn rect_lista(&self) -> Rect {
        let x = self.x_derecha();
        Rect::new(x, self.area.y + 106, (self.area.right() as i32 - 16 - x).max(0) as u32, (self.area.bottom() as i32 - 76 - (self.area.y + 106)).max(0) as u32)
    }

    fn rect_boton(&self, aceptar: bool) -> Rect {
        let (w, h) = (110u32, 34u32);
        let y = self.area.bottom() as i32 - h as i32 - 16;
        let x = self.area.right() as i32 - 16 - w as i32 - if aceptar { 0 } else { w as i32 + 10 };
        Rect::new(x, y, w, h)
    }

}
