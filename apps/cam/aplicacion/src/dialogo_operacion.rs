//! Diálogo de una operación (las trayectorias 2D): árbol de
//! páginas a la izquierda, la página a la derecha, el resumen abajo a la
//! izquierda, ✓ en las páginas editadas y ⊘ en las que no aplican.
//!
//! Páginas: Tipo · Herramienta · Parámetros de corte · Enlace (con el dibujo
//! de las alturas) · Refrigerante. Edita una copia del grupo de máquina; al
//! aceptar valida con las alturas ya resueltas (como las usa el generador).

use crate::config::TextoFijo;
use crate::gestor::{agujeros_de_capa, huella_punto, Agujeros, Altura, GrupoMaquina, ModoAltura, OrigenOp, MAX_ELEGIDOS};
use cam_biblioteca::contorno::Elemento;
use cam_biblioteca::proceso::PuntoCapa;
use motor::q64::Punto2;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::generador::Sentido;
use cam_biblioteca::herramienta::{CorteLateral, TipoHerramienta};
use cam_biblioteca::proceso::{nombre_tipo, CicloPerforado, Profundidad, Refrigerante, TipoOperacion, CICLOS, MAX_PUENTES, ORDENES};
use componentes::campo::CampoLinea;
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Las páginas del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pagina {
    Tipo,
    Herramienta,
    Corte,
    /// Entrada y salida de los contornos (Lead In/Out).
    EntradaSalida,
    Enlace,
    Refrigerante,
    /// Los agujeros del perforado: de qué operación salen y cuáles (a mano).
    Geometria,
}

const PAGINAS: [(Pagina, &str); 7] = [
    (Pagina::Tipo, "Tipo de trayectoria"),
    (Pagina::Herramienta, "Herramienta"),
    (Pagina::Corte, "Parámetros de corte"),
    (Pagina::EntradaSalida, "Entrada / salida"),
    (Pagina::Enlace, "Parámetros de enlace"),
    (Pagina::Refrigerante, "Refrigerante"),
    (Pagina::Geometria, "Geometría"),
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
}

impl Dibujo<'_> {
    pub const VACIO: Dibujo<'static> = Dibujo { elementos: &[], puntos: &[], material: (Q64::CERO, Q64::CERO) };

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
    const fn siguiente(self) -> Filtro {
        match self {
            Filtro::Aptas => Filtro::Fresas,
            Filtro::Fresas => Filtro::Brocas,
            Filtro::Brocas => Filtro::Todas,
            Filtro::Todas => Filtro::Aptas,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Zona {
    Pagina(usize),
    Campo(usize),
    Sentido,
    Refrigerante,
    Ciclo,
    Retorno,
    Orden,
    CompPunta,
    Modo(usize),
    DespejeSi,
    Filtro,
    Herramienta(usize),
    Aceptar,
    Cancelar,
    SoloAlFondo,
    Compensacion,
    Chaflan,
    Estrategia,
    DeAdentro,
    DeLaAnterior,
    TipoTrayectoria,
    RoscaExterior,
    RoscaIzquierda,
    SoloAlFondoCajera,
    Perpendicular(usize),
    CopiarEntrada,
    AgujerosDe,
    AgujerosTodos,
    AgujerosEnOrden,
    Agujero(usize),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaOperacion {
    Aceptar,
    Cancelar,
}

const ALTO_FILA_HERR: i32 = 28;
const MAX_LISTA: usize = cam_biblioteca::biblioteca::MAX_HERRAMIENTAS;

/// Cuántos campos de texto lleva (sus tensores los da `main`).
pub const CAMPOS: usize = 48;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct VentanaOperacion<'a> {
    /// La copia del grupo que se edita (Aceptar la devuelve).
    pub grupo: GrupoMaquina,
    /// La operación como estaba al abrir (para las marcas ✓).
    original: crate::gestor::OperacionCam,
    pub indice: usize,
    pagina: Pagina,
    /// 0 comentario, 1 puentes, 2 paso lateral, 3 sobremetal, 4..=8 valores de las
    /// alturas, 9 picoteo, 10 espera, 11..=19 contorno (ver `POS_CONTORNO`),
    /// 20..=22 entrada (recta, radio, barrido), 23..=25 salida, 26 solape,
    /// 27 ancho y 28 punta del chaflán, 29..=37 cajera (ver `POS_CAJERA`), 38..=40
    /// planeado (paso, sobrepaso, extensión), 41 remecanizado (Ø de la anterior),
    /// 42 solape del lado abierto, 43..=46 agujeros (diámetro, paso radial, paso de la
    /// hélice o de la rosca, pasadas de rosca), 47 ancho del grabado.
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    foco: Option<usize>,
    hover: Option<Zona>,
    filtro: Filtro,
    primera: usize,
    area: Rect,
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
const TIPOS_ELEGIBLES: [TipoOperacion; 9] = [
    TipoOperacion::Perforado,
    TipoOperacion::FresadoCircular,
    TipoOperacion::MandrinadoHelicoidal,
    TipoOperacion::FresadoRosca,
    TipoOperacion::Grabado,
    TipoOperacion::Vaciado,
    TipoOperacion::Ranura,
    TipoOperacion::ContornoInterior,
    TipoOperacion::ContornoExterior,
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

const fn nombre_modo(m: ModoAltura) -> &'static str {
    match m {
        ModoAltura::Absoluto => "Absoluto",
        ModoAltura::Incremental => "Incremental",
        ModoAltura::Asociativo => "Asociativo",
    }
}

const fn siguiente_modo(m: ModoAltura) -> ModoAltura {
    match m {
        ModoAltura::Absoluto => ModoAltura::Incremental,
        ModoAltura::Incremental => ModoAltura::Asociativo,
        ModoAltura::Asociativo => ModoAltura::Absoluto,
    }
}

const fn nombre_refrigerante(r: Refrigerante) -> &'static str {
    match r {
        Refrigerante::Ninguno => "Sin refrigerante",
        Refrigerante::Inundacion => "Inundación (M8)",
        Refrigerante::Niebla => "Niebla (M7)",
    }
}

impl<'a> VentanaOperacion<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, grupo: GrupoMaquina, tensores: &'a mut [TensorWidget]) -> Self {
        Self {
            grupo,
            original: grupo.ops().first().copied().unwrap_or(crate::gestor::OP_VACIA),
            indice: 0,
            pagina: Pagina::Tipo,
            campos: Lineas::cargar_en(&DECLARADOS, tensores),
            foco: None,
            hover: None,
            filtro: Filtro::Aptas,
            primera: 0,
            area: Rect::new(0, 0, 0, 0),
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
        self.primera = 0;
        self.error = TextoFijo::vacio();
        self.foco = None;
        let o = self.grupo.ops()[i];
        self.campos.poner(0, o.comentario.como_str());
        let mut t: TextoFijo<8> = TextoFijo::vacio();
        let _ = write!(t, "{}", o.op.puentes);
        self.campos.poner(1, t.como_str());
        self.campos.poner(2, q(o.op.paso_lateral).como_str());
        self.campos.poner(3, q(o.op.sobremetal).como_str());
        let c = o.op.contorno;
        for (k, v) in [(11, c.sobremetal_pared), (12, c.sobremetal_piso), (14, c.separacion_desbaste), (16, c.separacion_acabado), (17, c.paso_z), (19, c.paso_z_acabado)] {
            self.campos.poner(k as u8, q(v).como_str());
        }
        for (k, v) in [(13, c.pasadas_desbaste), (15, c.pasadas_acabado), (18, c.pasadas_z_acabado)] {
            let mut t: TextoFijo<8> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            self.campos.poner(k as u8, t.como_str());
        }
        let es = c.entrada_salida;
        for (k, v) in [(20, es.entrada.largo_recta), (21, es.entrada.radio_arco), (22, es.entrada.barrido_arco), (23, es.salida.largo_recta), (24, es.salida.radio_arco), (25, es.salida.barrido_arco), (26, es.solape)] {
            self.campos.poner(k as u8, q(v).como_str());
        }
        self.campos.poner(41, q(o.op.cajera.opciones.remecanizar).como_str());
        self.campos.poner(42, q(o.op.cajera.opciones.solape_abierta).como_str());
        let ag = o.op.agujeros;
        for (k, v) in [(43, ag.diametro), (44, ag.paso_radial), (45, ag.paso_helice), (47, o.op.grabado_ancho)] {
            self.campos.poner(k as u8, q(v).como_str());
        }
        let mut t: TextoFijo<8> = TextoFijo::vacio();
        let _ = write!(t, "{}", ag.pasadas_rosca);
        self.campos.poner(46, t.como_str());
        let pl = o.op.planeado;
        for (k, v) in [(38, pl.paso), (39, pl.sobrepaso), (40, pl.extension)] {
            self.campos.poner(k as u8, q(v).como_str());
        }
        let cj = o.op.cajera;
        for (k, v) in [(29, cj.sobremetal_pared), (30, cj.sobremetal_piso), (31, cj.opciones.paso), (33, cj.opciones.separacion_acabado), (34, cj.paso_z), (36, cj.paso_z_acabado), (37, cj.opciones.helice)] {
            self.campos.poner(k as u8, q(v).como_str());
        }
        for (k, v) in [(32, cj.opciones.acabados), (35, cj.pasadas_z_acabado)] {
            let mut t: TextoFijo<8> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            self.campos.poner(k as u8, t.como_str());
        }
        let ch = c.chaflan.unwrap_or(cam_biblioteca::proceso::Chaflan { ancho: Q64::UNO, punta: Q64::de_fraccion(1, 2) });
        self.campos.poner(27, q(ch.ancho).como_str());
        self.campos.poner(28, q(ch.punta).como_str());
        self.campos.poner(9, q(o.op.perforado.picoteo).como_str());
        self.campos.poner(10, q(o.op.perforado.espera).como_str());
        self.refrescar_alturas();
        self.marcar_foco();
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
                Some(v) => { self.campos.poner((4 + k) as u8, q(v).como_str()); }
                None => { self.campos.poner((4 + k) as u8, "pasante"); }
            }
        }
    }

    /// Lo escrito en las alturas editables pasa a la operación (lo que no se lee, queda).
    fn tomar_alturas(&mut self) {
        for k in 0..5 {
            if !self.editable(4 + k) {
                continue;
            }
            if let Some(v) = Q64::leer(sin_coma(self.campos.campo((4 + k) as u8).texto()).como_bytes()) {
                if let Some(a) = self.modo_mut(k) {
                    a.valor = v;
                }
            }
        }
    }

    /// Cambia el modo de la altura `k` sin que la altura salte: el valor se
    /// convierte para dar la misma Z.
    fn cambiar_modo(&mut self, k: usize) {
        self.tomar_alturas();
        let z = self.grupo.alturas_resueltas(self.indice);
        let tope = if k == 3 { Q64::CERO } else { z[3].unwrap_or(Q64::CERO) };
        let zk = z[k];
        if let Some(a) = self.modo_mut(k) {
            a.modo = siguiente_modo(a.modo);
            if let Some(zk) = zk {
                match a.modo {
                    ModoAltura::Absoluto => a.valor = zk,
                    ModoAltura::Incremental => a.valor = zk - tope,
                    ModoAltura::Asociativo => {}
                }
            }
        }
        if self.foco.is_some_and(|f| !self.editable(f)) {
            self.foco = None;
        }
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
            Pagina::Geometria => self.op().op.tipo == TipoOperacion::Perforado,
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
                a.op.sentido != b.op.sentido || a.op.puentes != b.op.puentes || a.op.paso_lateral != b.op.paso_lateral || a.op.sobremetal != b.op.sobremetal || a.op.perforado != b.op.perforado || sin_guias(a.op.contorno) != sin_guias(b.op.contorno) || a.op.cajera != b.op.cajera || a.op.planeado != b.op.planeado || a.op.agujeros != b.op.agujeros || a.op.grabado_ancho != b.op.grabado_ancho
            }
            Pagina::Enlace => a.enlace != b.enlace,
            Pagina::Refrigerante => a.op.refrigerante != b.op.refrigerante,
            Pagina::Geometria => a.agujeros != b.agujeros,
            Pagina::EntradaSalida => a.op.contorno.entrada_salida != b.op.contorno.entrada_salida,
        }
    }

    /// Los campos de la página que se ven.
    fn campos_de(&self, p: Pagina) -> &'static [usize] {
        match p {
            Pagina::Tipo => &[0],
            Pagina::Corte => match self.op().op.tipo {
                TipoOperacion::Perforado => &[9, 10],
                TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior => &[1, 11, 12, 13, 14, 15, 16, 17, 18, 19, 27, 28],
                TipoOperacion::Vaciado => &[29, 30, 31, 32, 33, 34, 35, 36, 37, 41, 42],
                TipoOperacion::Planeado => &[38, 39, 40],
                TipoOperacion::FresadoCircular => &[43, 44],
                TipoOperacion::MandrinadoHelicoidal => &[43, 44, 45],
                TipoOperacion::FresadoRosca => &[43, 45, 46],
                TipoOperacion::Ranura => &[44],
                TipoOperacion::Grabado => &[1, 47],
            },
            Pagina::Enlace => &[4, 5, 6, 7, 8],
            Pagina::EntradaSalida => &[20, 21, 22, 23, 24, 25, 26],
            _ => &[],
        }
    }

    fn marcar_foco(&mut self) {
        self.campos.enfocar(self.foco.map(|i| i as u8));
    }

    // ── Disposición ──────────────────────────────────────────────────

    fn rect_arbol(&self) -> Rect {
        Rect::new(self.area.x + 12, self.area.y + 58, 200, PAGINAS.len() as u32 * 30 + 8)
    }

    fn rect_pagina(&self, k: usize) -> Rect {
        let a = self.rect_arbol();
        Rect::new(a.x + 4, a.y + 4 + k as i32 * 30, a.w - 8, 28)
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
            2 => self.area.y + 112,
            3 => self.area.y + 152,
            4..=8 => self.area.y + 80 + (campo - 4) as i32 * 46,
            9 => self.area.y + 118,
            10 => self.area.y + 164,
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
            43..=46 => {
                // En el orden en que la página los muestra.
                let fila = self.campos_de(Pagina::Corte).iter().position(|&c| c == campo).unwrap_or(0) as i32;
                self.area.y + 164 + fila * 46
            }
            41 | 42 => return Rect::new(x, self.area.y + 164 + (6 + campo as i32 - 41) * 46, 90, 30),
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
    /// tienen sus propios agujeros.
    fn siguiente_origen_agujeros(&mut self) {
        let ops = self.grupo.ops();
        let propio = ops[self.indice].origen;
        let sirve = |j: usize| {
            let o = &ops[j];
            j != self.indice && o.origen != propio && o.agujeros.de.is_none()
        };
        let actual = ops[self.indice].agujeros.de.and_then(|de| (0..ops.len()).find(|&j| ops[j].origen == de && ops[j].agujeros.de.is_none()));
        let desde = actual.map_or(0, |j| j + 1);
        let siguiente = (desde..ops.len()).find(|&j| sirve(j)).map(|j| ops[j].origen);
        self.op_mut().agujeros.de = siguiente;
    }

    fn rect_geometria(&self, z: Zona) -> Rect {
        let x = self.x_derecha();
        match z {
            Zona::AgujerosDe => Rect::new(x + 170, self.area.y + 72, (self.area.right() as i32 - 16 - x - 170).clamp(120, 420) as u32, 30),
            Zona::AgujerosTodos => Rect::new(x, self.area.y + 116, 150, 30),
            _ => Rect::new(x + 160, self.area.y + 116, 230, 30),
        }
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

    /// Centro del selector de tipo en el área dada (pruebas).
    #[cfg(test)]
    pub(crate) fn centro_tipo(&mut self, area: Rect) -> Point2D {
        self.area = area;
        self.rect_tipo().centro()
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

    /// La casilla «acabado solo al fondo» del contorno.
    fn rect_solo_al_fondo(&self) -> Rect {
        let c = self.rect_campo_texto(16);
        Rect::new(c.right() as i32 + 16, c.y + 5, 20, 20)
    }

    /// Selectores y casilla de la página de perforado.
    fn rect_perforado(&self, z: Zona) -> Rect {
        let x = self.x_derecha() + 170;
        match z {
            Zona::Ciclo => Rect::new(x, self.area.y + 72, 260, 30),
            Zona::Retorno => Rect::new(x, self.area.y + 210, 260, 30),
            Zona::Orden => Rect::new(x, self.area.y + 256, 260, 30),
            _ => Rect::new(x, self.area.y + 307, 20, 20),
        }
    }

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

    /// Las herramientas que muestra la lista con el filtro de ahora.
    fn lista(&self, bib: &Biblioteca) -> ([u32; MAX_LISTA], usize) {
        let tipo = self.op().op.tipo;
        let mut out = [0u32; MAX_LISTA];
        let mut n = 0;
        for f in bib.iter() {
            let h = &f.herramienta;
            let fresa = h.corte_lateral == CorteLateral::Si;
            let broca = h.tipo == TipoHerramienta::Broca;
            let entra = match self.filtro {
                Filtro::Aptas => match tipo {
                    TipoOperacion::Perforado => broca,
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

    fn zona_en(&self, p: Point2D, bib: &Biblioteca, dib: &Dibujo) -> Option<Zona> {
        if self.rect_boton(true).contains(p) {
            return Some(Zona::Aceptar);
        }
        if self.rect_boton(false).contains(p) {
            return Some(Zona::Cancelar);
        }
        if let Some(k) = (0..PAGINAS.len()).find(|&k| self.rect_pagina(k).contains(p)) {
            return Some(Zona::Pagina(k));
        }
        if !self.aplica(self.pagina) {
            return None;
        }
        match self.pagina {
            Pagina::Herramienta => {
                if self.rect_filtro().contains(p) {
                    return Some(Zona::Filtro);
                }
                let l = self.rect_lista();
                if l.contains(p) {
                    let i = self.primera + ((p.y - l.y) / ALTO_FILA_HERR) as usize;
                    return (i < self.lista(bib).1).then_some(Zona::Herramienta(i));
                }
                None
            }
            Pagina::Corte if self.campos_de(Pagina::Corte)[0] == 1 && Rect::new(self.x_derecha() + 170, self.area.y + 72, 240, 30).contains(p) => Some(Zona::Sentido),
            Pagina::Tipo if self.puede_cambiar_tipo() && self.rect_tipo().contains(p) => Some(Zona::TipoTrayectoria),
            Pagina::Corte if matches!(self.op().op.tipo, TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca | TipoOperacion::Ranura) => {
                if self.op().op.tipo == TipoOperacion::FresadoRosca {
                    if self.rect_casilla_rosca(0).contains(p) {
                        return Some(Zona::RoscaExterior);
                    }
                    if self.rect_casilla_rosca(1).contains(p) {
                        return Some(Zona::RoscaIzquierda);
                    }
                } else if Rect::new(self.x_derecha() + 170, self.area.y + 72, 240, 30).contains(p) {
                    return Some(Zona::Sentido);
                }
                self.campos_de(Pagina::Corte).iter().copied().find(|&c| self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            Pagina::Corte if self.op().op.tipo == TipoOperacion::Planeado => {
                if self.rect_estrategia().contains(p) {
                    return Some(Zona::Estrategia);
                }
                self.campos_de(Pagina::Corte).iter().copied().find(|&c| self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            Pagina::Corte if self.op().op.tipo == TipoOperacion::Vaciado => {
                if Rect::new(self.x_derecha() + 170, self.area.y + 72, 240, 30).contains(p) {
                    return Some(Zona::Sentido);
                }
                if self.rect_estrategia().contains(p) {
                    return Some(Zona::Estrategia);
                }
                if self.op().op.cajera.opciones.estrategia == cam_biblioteca::generador::EstrategiaCajera::Espiral && self.rect_de_adentro().contains(p) {
                    return Some(Zona::DeAdentro);
                }
                if self.rect_solo_al_fondo_cajera().contains(p) {
                    return Some(Zona::SoloAlFondoCajera);
                }
                if self.rect_de_la_anterior().contains(p) {
                    return Some(Zona::DeLaAnterior);
                }
                self.campos_de(Pagina::Corte).iter().copied().find(|&c| self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            Pagina::Corte if self.es_contorno() && self.rect_solo_al_fondo().contains(p) => Some(Zona::SoloAlFondo),
            Pagina::Corte if self.es_contorno() && self.rect_compensacion().contains(p) => Some(Zona::Compensacion),
            Pagina::Corte if self.es_contorno() && self.rect_chaflan().contains(p) => Some(Zona::Chaflan),
            Pagina::EntradaSalida => {
                if let Some(k) = (0..2).find(|&k| self.rect_perpendicular(k).contains(p)) {
                    return Some(Zona::Perpendicular(k));
                }
                if self.rect_copiar_entrada().contains(p) {
                    return Some(Zona::CopiarEntrada);
                }
                self.campos_de(Pagina::EntradaSalida).iter().copied().find(|&c| self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            Pagina::Corte if self.op().op.tipo == TipoOperacion::Perforado => {
                if let Some(z) = [Zona::Ciclo, Zona::Retorno, Zona::Orden, Zona::CompPunta].into_iter().find(|z| self.rect_perforado(*z).contains(p)) {
                    return Some(z);
                }
                [9, 10].into_iter().find(|&c| self.editable(c) && self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            Pagina::Refrigerante if self.rect_selector().contains(p) => Some(Zona::Refrigerante),
            Pagina::Geometria => {
                if let Some(z) = [Zona::AgujerosDe, Zona::AgujerosTodos, Zona::AgujerosEnOrden].into_iter().find(|z| self.rect_geometria(*z).contains(p)) {
                    return Some(z);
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
                mejor.map(|(k, _)| Zona::Agujero(k))
            }
            Pagina::Enlace => {
                if self.rect_despeje_si().contains(p) {
                    return Some(Zona::DespejeSi);
                }
                if let Some(k) = (0..5).find(|&k| self.rect_modo(k).contains(p)) {
                    return Some(Zona::Modo(k));
                }
                self.campos_de(Pagina::Enlace).iter().copied().find(|&c| self.editable(c) && self.rect_campo_texto(c).contains(p)).map(Zona::Campo)
            }
            pg => self.campos_de(pg).iter().copied().find(|&c| self.rect_campo_texto(c).contains(p)).map(Zona::Campo),
        }
    }

    // ── Edición ──────────────────────────────────────────────────────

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
        let texto = |c: &CampoLinea| -> TextoFijo<32> { sin_coma(c.texto()) };
        let mut leer = [Q64::CERO; 48];
        let mut enteros = [0u8; 48];
        let campos = self.campos.todos();
        for (i, c) in campos.iter().enumerate().skip(2) {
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
                match c.texto().trim().parse::<u8>() {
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
                match c.texto().trim().parse::<u8>() {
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
                match c.texto().trim().parse::<u8>() {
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
            match Q64::leer(texto(c).como_bytes()) {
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
        let Ok(puentes) = self.campos.campo(1).texto().trim().parse::<u8>() else {
            self.error = TextoFijo::de("Puentes: tiene que ser un número entero.");
            return false;
        };
        if puentes > MAX_PUENTES {
            let _ = write!(self.error, "Puentes: como mucho {MAX_PUENTES}.");
            return false;
        }
        let comentario = TextoFijo::de(self.campos.campo(0).texto());
        let editable: [bool; 5] = core::array::from_fn(|k| self.editable(4 + k));
        {
            let o = self.op_mut();
            o.comentario = comentario;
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
        let actual = self.foco.and_then(|f| campos[..n].iter().position(|&c| c == f));
        let i = match actual {
            Some(i) => (i as isize + d).rem_euclid(n as isize) as usize,
            None => 0,
        };
        self.foco = Some(campos[i]);
        self.marcar_foco();
    }

    pub fn procesar(&mut self, ev: &Evento, area: Rect, bib: &Biblioteca, dib: &Dibujo) -> (bool, Option<RespuestaOperacion>) {
        self.area = area;
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.zona_en(p, bib, dib);
                let c = h != self.hover;
                self.hover = h;
                (c, None)
            }
            Evento::Rueda(d) if self.pagina == Pagina::Herramienta => {
                let vis = (self.rect_lista().h as i32 / ALTO_FILA_HERR).max(1) as usize;
                let max = self.lista(bib).1.saturating_sub(vis);
                self.primera = (self.primera as i64 - d as i64).clamp(0, max as i64) as usize;
                (true, None)
            }
            Evento::MouseClick(p) => {
                let Some(z) = self.zona_en(p, bib, dib) else { return (false, None) };
                match z {
                    Zona::Aceptar => return if self.aplicar() { (true, Some(RespuestaOperacion::Aceptar)) } else { (true, None) },
                    Zona::Cancelar => return (true, Some(RespuestaOperacion::Cancelar)),
                    Zona::Pagina(k) => {
                        self.pagina = PAGINAS[k].0;
                        self.foco = None;
                    }
                    Zona::Campo(c) => self.foco = Some(c),
                    Zona::Perpendicular(k) => {
                        let es = &mut self.op_mut().op.contorno.entrada_salida;
                        let g = if k == 0 { &mut es.entrada } else { &mut es.salida };
                        g.perpendicular = !g.perpendicular;
                    }
                    Zona::CopiarEntrada => {
                        for (de, a) in [(20, 23), (21, 24), (22, 25)] {
                            let t: TextoFijo<32> = TextoFijo::de(self.campos.campo(de as u8).texto());
                            self.campos.poner(a as u8, t.como_str());
                        }
                        let es = &mut self.op_mut().op.contorno.entrada_salida;
                        es.salida.perpendicular = es.entrada.perpendicular;
                    }
                    Zona::Estrategia if self.op().op.tipo == TipoOperacion::Planeado => {
                        let pl = &mut self.op_mut().op.planeado;
                        pl.un_sentido = !pl.un_sentido;
                    }
                    Zona::Estrategia => {
                        use cam_biblioteca::generador::ESTRATEGIAS_CAJERA as E;
                        let o = &mut self.op_mut().op.cajera.opciones;
                        let i = E.iter().position(|x| *x == o.estrategia).unwrap_or(0);
                        o.estrategia = E[(i + 1) % E.len()];
                    }
                    Zona::TipoTrayectoria => {
                        let o = self.op_mut();
                        let i = TIPOS_ELEGIBLES.iter().position(|t| *t == o.op.tipo).map_or(0, |i| (i + 1) % TIPOS_ELEGIBLES.len());
                        o.op.tipo = TIPOS_ELEGIBLES[i];
                        o.op.puentes = cam_biblioteca::proceso::puentes_de(o.op.tipo);
                        o.tipo_manual = true;
                        self.foco = None;
                    }
                    Zona::RoscaExterior => {
                        let a = &mut self.op_mut().op.agujeros;
                        a.rosca_exterior = !a.rosca_exterior;
                    }
                    Zona::RoscaIzquierda => {
                        let a = &mut self.op_mut().op.agujeros;
                        a.rosca_izquierda = !a.rosca_izquierda;
                    }
                    Zona::DeLaAnterior => {
                        // El diámetro de la herramienta de la cajera anterior (la más cercana arriba).
                        let ops = self.grupo.ops();
                        let anterior = (0..self.indice).rev().find(|&j| ops[j].op.tipo == TipoOperacion::Vaciado).map(|j| ops[j].op.herramienta);
                        match anterior.and_then(|t| bib.buscar(t)) {
                            Some(f) => { self.campos.poner(41, q(f.herramienta.diametro).como_str()); }
                            None => self.error = TextoFijo::de("No hay una cajera antes de esta en el gestor: escribí el diámetro de la herramienta anterior."),
                        }
                    }
                    Zona::DeAdentro => {
                        let o = &mut self.op_mut().op.cajera.opciones;
                        o.de_adentro = !o.de_adentro;
                    }
                    Zona::SoloAlFondoCajera => {
                        let o = &mut self.op_mut().op.cajera.opciones;
                        o.acabado_solo_al_fondo = !o.acabado_solo_al_fondo;
                    }
                    Zona::Chaflan => {
                        let ancho = Q64::leer(sin_coma(self.campos.campo(27).texto()).como_bytes()).filter(|v| *v > Q64::CERO).unwrap_or(Q64::UNO);
                        let punta = Q64::leer(sin_coma(self.campos.campo(28).texto()).como_bytes()).filter(|v| *v >= Q64::CERO).unwrap_or(Q64::de_fraccion(1, 2));
                        let c = &mut self.op_mut().op.contorno;
                        c.chaflan = if c.chaflan.is_some() { None } else { Some(cam_biblioteca::proceso::Chaflan { ancho, punta }) };
                        if let Some(ch) = c.chaflan {
                            self.campos.poner(27, q(ch.ancho).como_str());
                            self.campos.poner(28, q(ch.punta).como_str());
                        }
                        if self.foco.is_some_and(|f| !self.editable(f)) {
                            self.foco = None;
                        }
                    }
                    Zona::Compensacion => {
                        use cam_biblioteca::generador::TIPOS_COMPENSACION as T;
                        let c = &mut self.op_mut().op.contorno.compensacion;
                        let i = T.iter().position(|x| x == c).unwrap_or(0);
                        *c = T[(i + 1) % T.len()];
                    }
                    Zona::SoloAlFondo => {
                        let c = &mut self.op_mut().op.contorno;
                        c.acabado_solo_al_fondo = !c.acabado_solo_al_fondo;
                    }
                    Zona::AgujerosDe => self.siguiente_origen_agujeros(),
                    Zona::AgujerosTodos => self.op_mut().agujeros = Agujeros { de: self.op().agujeros.de, ..Agujeros::TODOS },
                    Zona::AgujerosEnOrden => {
                        let (v, n, total) = self.candidatos(dib);
                        if total > MAX_ELEGIDOS {
                            self.error = TextoFijo::vacio();
                            let _ = write!(self.error, "Hay {total} agujeros: a mano se eligen hasta {MAX_ELEGIDOS}.");
                        } else {
                            let a = &mut self.op_mut().agujeros;
                            *a = Agujeros { de: None, ..Agujeros::TODOS };
                            for q in &v[..n] {
                                a.alternar(huella_punto(*q));
                            }
                        }
                    }
                    Zona::Agujero(k) => {
                        if self.op().agujeros.de.is_none() {
                            let (v, n, _) = self.candidatos(dib);
                            if k < n && !self.op_mut().agujeros.alternar(huella_punto(v[k])) {
                                self.error = TextoFijo::vacio();
                                let _ = write!(self.error, "A mano se eligen hasta {MAX_ELEGIDOS} agujeros.");
                            }
                        }
                    }
                    Zona::Ciclo => {
                        let f = &mut self.op_mut().op.perforado;
                        let i = CICLOS.iter().position(|c| *c == f.ciclo).unwrap_or(0);
                        f.ciclo = CICLOS[(i + 1) % CICLOS.len()];
                        if self.foco.is_some_and(|c| !self.editable(c)) {
                            self.foco = None;
                        }
                    }
                    Zona::Retorno => {
                        let f = &mut self.op_mut().op.perforado;
                        f.retorno_r = !f.retorno_r;
                    }
                    Zona::Orden => {
                        let f = &mut self.op_mut().op.perforado;
                        let i = ORDENES.iter().position(|c| *c == f.orden).unwrap_or(0);
                        f.orden = ORDENES[(i + 1) % ORDENES.len()];
                    }
                    Zona::CompPunta => {
                        let f = &mut self.op_mut().op.perforado;
                        f.comp_punta = !f.comp_punta;
                    }
                    Zona::Sentido => {
                        let o = self.op_mut();
                        o.op.sentido = if o.op.sentido == Sentido::Concordante { Sentido::Convencional } else { Sentido::Concordante };
                    }
                    Zona::Refrigerante => {
                        let o = self.op_mut();
                        o.op.refrigerante = match o.op.refrigerante {
                            Refrigerante::Ninguno => Refrigerante::Inundacion,
                            Refrigerante::Inundacion => Refrigerante::Niebla,
                            Refrigerante::Niebla => Refrigerante::Ninguno,
                        };
                    }
                    Zona::Modo(k) => self.cambiar_modo(k),
                    Zona::DespejeSi => {
                        let valor = Q64::leer(sin_coma(self.campos.campo(4).texto()).como_bytes()).unwrap_or(Q64::de_entero(50));
                        let e = &mut self.op_mut().enlace;
                        e.despeje = if e.despeje.is_some() { None } else { Some(Altura { valor, modo: ModoAltura::Absoluto }) };
                        if self.foco == Some(4) {
                            self.foco = None;
                        }
                    }
                    Zona::Filtro => {
                        self.filtro = self.filtro.siguiente();
                        self.primera = 0;
                    }
                    Zona::Herramienta(i) => {
                        let (l, _) = self.lista(bib);
                        self.op_mut().op.herramienta = l[i];
                    }
                }
                self.marcar_foco();
                (true, None)
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                match k {
                    codigo::ESC => return (true, Some(RespuestaOperacion::Cancelar)),
                    codigo::TAB => {
                        self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                        return (true, None);
                    }
                    codigo::ENTER | codigo::KP_ENTER => {
                        return if self.aplicar() { (true, Some(RespuestaOperacion::Aceptar)) } else { (true, None) };
                    }
                    _ => {}
                }
                match self.foco {
                    Some(i) => {
                        let t = self.teclado;
                        (self.campos.tecla(i as u8, k, &t), None)
                    }
                    None => (false, None),
                }
            }
            _ => (false, None),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, bib: &Biblioteca, dib: &Dibujo) {
        self.area = area;
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);
        let titulo = self.grupo.titulo(self.indice);
        let w = ancho_texto_con(titulo.como_str(), &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + ((area.w as i32 - w) / 2).max(12), area.y + 14, titulo.como_str(), &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        // Árbol de páginas.
        let verde = Rgb::new(80, 190, 110);
        let arbol = self.rect_arbol();
        s.fill_rounded_rect(arbol, 8, p.vista);
        for (k, (pg, t)) in PAGINAS.iter().enumerate() {
            let r = self.rect_pagina(k);
            if *pg == self.pagina {
                s.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            } else if self.hover == Some(Zona::Pagina(k)) {
                s.fill_rounded_rect(r, 6, p.control_hover());
            }
            let aplica = self.aplica(*pg);
            dibujar_texto_con(s, r.x + 26, r.y + 6, t, &Fuente::PEQUENA, if aplica { p.texto } else { p.texto_tenue });
            if !aplica {
                // ⊘ deshabilitada.
                s.stroke_rounded_rect(Rect::new(r.x + 6, r.y + 7, 14, 14), 7, 2, p.destructivo);
                s.draw_line(r.x + 9, r.y + 18, r.x + 17, r.y + 10, p.destructivo);
            } else if self.editada(*pg) {
                crate::iconos::ACEPTAR.dibujar(s, r.x + 13, r.y + 14, 14, verde, verde);
            }
        }
        // Resumen.
        self.dibujar_resumen(s, p, bib);
        // La página.
        let x = self.x_derecha();
        if !self.aplica(self.pagina) {
            dibujar_texto_con(s, x, area.y + 76, "No aplica a esta operación.", &Fuente::NORMAL, p.texto_tenue);
        } else {
            match self.pagina {
                Pagina::Tipo => self.dibujar_tipo(s, p),
                Pagina::Herramienta => self.dibujar_herramienta(s, p, bib),
                Pagina::Corte => self.dibujar_corte(s, p),
                Pagina::Enlace => self.dibujar_enlace(s, p),
                Pagina::Geometria => self.dibujar_geometria(s, p, dib),
                Pagina::EntradaSalida => self.dibujar_entrada_salida(s, p),
                Pagina::Refrigerante => {
                    dibujar_texto_con(s, x, area.y + 78, "Refrigerante", &Fuente::PEQUENA, p.texto_tenue);
                    self.selector(s, p, self.rect_selector(), nombre_refrigerante(self.op().op.refrigerante), Zona::Refrigerante);
                }
            }
        }
        // Error y botones.
        if !self.error.esta_vacio() {
            let r = Rect::new(x, self.rect_boton(true).y - 44, (area.right() as i32 - 16 - x).max(0) as u32, 32);
            s.fill_rounded_rect(r, 6, mezclar(p.destructivo, p.fondo, if p.oscura { 46 } else { 70 }));
            dibujar_texto_con(s, r.x + 12, r.y + 7, self.error.como_str(), &Fuente::PEQUENA, p.texto);
        }
        for (aceptar, t) in [(false, "Cancelar"), (true, "Aceptar")] {
            let r = self.rect_boton(aceptar);
            let hover = self.hover == Some(if aceptar { Zona::Aceptar } else { Zona::Cancelar });
            let fondo = match (aceptar, hover) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let tw = ancho_texto_con(t, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - tw) / 2, r.y + 7, t, &Fuente::NORMAL, if aceptar { p.sobre_acento } else { p.texto });
        }
    }

    fn selector(&self, s: &Surface, p: &Paleta, r: Rect, t: &str, z: Zona) {
        s.fill_rounded_rect(r, 6, if self.hover == Some(z) { p.control_hover() } else { p.control() });
        dibujar_texto_con(s, r.x + 10, r.y + (r.h as i32 - 18) / 2, t, &Fuente::PEQUENA, p.texto);
        // ▾: se elige con un clic (cada clic pasa al siguiente).
        let (cx, cy) = (r.right() as i32 - 14, r.centro().y);
        for d in 0..4 {
            s.fill_rect(Rect::new(cx - 3 + d, cy - 2 + d, (7 - 2 * d) as u32, 1), p.texto_tenue);
        }
    }

    fn dibujar_resumen(&self, s: &Surface, p: &Paleta, bib: &Biblioteca) {
        let r = self.rect_resumen();
        if r.h < 40 {
            return;
        }
        dibujar_texto_con(s, r.x, r.y, "Resumen", &Fuente::NEGRITA, p.texto_tenue);
        let o = self.op();
        let f = bib.buscar(o.op.herramienta);
        let (e, prof) = self.grupo.enlace_absoluto(self.indice);
        let mut y = r.y + 24;
        let mut fila = |et: &str, v: core::fmt::Arguments| {
            if y + 18 > r.bottom() as i32 {
                return;
            }
            let mut t: TextoFijo<48> = TextoFijo::vacio();
            let _ = t.write_fmt(v);
            dibujar_texto_con(s, r.x, y, et, &Fuente::PEQUENA, p.texto_tenue);
            let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.right() as i32 - w, y, t.como_str(), &Fuente::PEQUENA, p.texto);
            y += 19;
        };
        fila("Herramienta", format_args!("T{}", o.op.herramienta));
        if let Some(f) = f {
            fila("Diámetro", format_args!("{}", q(f.herramienta.diametro).como_str()));
            fila("Avance", format_args!("{}", q(f.corte.avance).como_str()));
            fila("Bajada", format_args!("{}", q(f.corte.avance_z).como_str()));
            fila("Rpm", format_args!("{}", f.corte.rpm));
        }
        match prof {
            Profundidad::Pasante => fila("Profundidad", format_args!("pasante")),
            Profundidad::Fija(d) => fila("Profundidad", format_args!("{}", q(d).como_str())),
        }
        fila("Retiro", format_args!("{}", q(e.retiro.unwrap_or(self.grupo.stock.z_seguro)).como_str()));
        match e.plano_avance {
            Some(z) => fila("Plano de avance", format_args!("{}", q(z).como_str())),
            None => fila("Plano de avance", format_args!("—")),
        }
        if o.op.tipo == TipoOperacion::Perforado {
            let c = o.op.perforado.ciclo.nombre();
            let g = c.rfind('(').map_or(c, |k| &c[k..]);
            fila("Ciclo", format_args!("{}", g.trim_matches(|ch| ch == '(' || ch == ')')));
        }
        fila("Refrigerante", format_args!("{}", match o.op.refrigerante {
            Refrigerante::Ninguno => "no",
            Refrigerante::Inundacion => "M8",
            Refrigerante::Niebla => "M7",
        }));
    }

    fn dibujar_tipo(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let o = self.op();
        let y0 = self.area.y + 70;
        dibujar_texto_con(s, x, y0, "Tipo", &Fuente::PEQUENA, p.texto_tenue);
        if self.puede_cambiar_tipo() {
            self.selector(s, p, self.rect_tipo(), nombre_tipo(o.op.tipo), Zona::TipoTrayectoria);
            if o.tipo_manual {
                let r = self.rect_tipo();
                dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "elegido a mano: la sincronización no lo cambia", &Fuente::PEQUENA, p.texto_tenue);
            }
        } else {
            dibujar_texto_con(s, self.rect_tipo().x, y0, nombre_tipo(o.op.tipo), &Fuente::NORMAL, p.texto);
        }
        let mut d: TextoFijo<96> = TextoFijo::vacio();
        match o.origen {
            OrigenOp::Maquinado { .. } => {
                let _ = write!(d, "Sale de un maquinado del trabajo (capa {}).", o.op.capa.como_str());
            }
            OrigenOp::Capa(c) => {
                let _ = write!(d, "Sale de la capa {} del dibujo.", c.como_str());
            }
            OrigenOp::Manual => d.agregar("Agregada a mano."),
        }
        dibujar_texto_con(s, x, y0 + 28, d.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        dibujar_texto_con(s, x, self.rect_campo_texto(0).y + 6, "Comentario", &Fuente::PEQUENA, p.texto_tenue);
        let mut c = self.rect_campo_texto(0);
        c.w = (self.area.right() as i32 - 16 - c.x).max(80) as u32;
        self.campos.dibujar_en(s, p, 0, c, "");
    }

    fn dibujar_herramienta(&self, s: &Surface, p: &Paleta, bib: &Biblioteca) {
        let f = self.rect_filtro();
        let mut t: TextoFijo<48> = TextoFijo::vacio();
        let _ = write!(t, "Filtro: {}", self.filtro.nombre());
        self.selector(s, p, f, t.como_str(), Zona::Filtro);
        let l = self.rect_lista();
        s.fill_rounded_rect(l, 8, p.vista);
        let sl = s.con_recorte(l);
        let (lista, n) = self.lista(bib);
        let vis = (l.h as i32 / ALTO_FILA_HERR).max(1) as usize;
        for fila in 0..vis {
            let i = self.primera + fila;
            if i >= n {
                break;
            }
            let Some(h) = bib.buscar(lista[i]) else { continue };
            let y = l.y + fila as i32 * ALTO_FILA_HERR;
            let r = Rect::new(l.x + 4, y + 2, l.w - 8, (ALTO_FILA_HERR - 4) as u32);
            if h.numero_t == self.op().op.herramienta {
                sl.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            } else if self.hover == Some(Zona::Herramienta(i)) {
                sl.fill_rounded_rect(r, 6, p.control_hover());
            }
            let mut a: TextoFijo<96> = TextoFijo::vacio();
            let _ = write!(a, "T{}   {}   Ø{}", h.numero_t, h.herramienta.nombre.como_str(), q(h.herramienta.diametro).como_str());
            dibujar_texto_con(&sl, r.x + 8, y + 6, a.como_str(), &Fuente::PEQUENA, p.texto);
            let mut c: TextoFijo<64> = TextoFijo::vacio();
            let _ = write!(c, "{} mm/min   {} rpm", q(h.corte.avance).como_str(), h.corte.rpm);
            let w = ancho_texto_con(c.como_str(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(&sl, r.right() as i32 - w - 10, y + 6, c.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
        if n == 0 {
            dibujar_texto_con(&sl, l.x + 12, l.y + 10, "Ninguna herramienta con este filtro.", &Fuente::PEQUENA, p.texto_tenue);
        }
    }

    fn dibujar_corte(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let o = self.op();
        if o.op.tipo == TipoOperacion::Perforado {
            let f = o.op.perforado;
            let etiqueta = |r: Rect, t: &str| dibujar_texto_con(s, x, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
            let r = self.rect_perforado(Zona::Ciclo);
            etiqueta(r, "Ciclo");
            self.selector(s, p, r, f.ciclo.nombre(), Zona::Ciclo);
            for (c, t, u, ayuda) in [(9, "Picoteo", "mm", "por picotazo (0 = el paso Z de la herramienta)"), (10, "Espera en el fondo", "s", "segundos, en el fondo de cada agujero")] {
                let r = self.rect_campo_texto(c);
                etiqueta(r, t);
                dibujar_texto_con(s, r.right() as i32 + 10, r.y + 6, ayuda, &Fuente::PEQUENA, p.texto_tenue);
                if self.editable(c) {
                    self.campos.dibujar_en(s, p, c as u8, r, u);
                } else {
                    s.fill_rounded_rect(r, 6, mezclar(p.control(), p.fondo, 128));
                    dibujar_texto_con(s, r.x + 10, r.y + 6, "no aplica", &Fuente::PEQUENA, p.texto_tenue);
                }
            }
            let r = self.rect_perforado(Zona::Retorno);
            etiqueta(r, "Entre agujeros vuelve");
            self.selector(s, p, r, if f.retorno_r { "Al plano R (G99)" } else { "Al retiro (G98)" }, Zona::Retorno);
            let r = self.rect_perforado(Zona::Orden);
            etiqueta(r, "Orden de los agujeros");
            self.selector(s, p, r, f.orden.nombre(), Zona::Orden);
            let c = self.rect_perforado(Zona::CompPunta);
            dibujar_texto_con(s, x, c.y + 2, "Compensar la punta", &Fuente::PEQUENA, p.texto_tenue);
            s.fill_rounded_rect(c, 4, if f.comp_punta { p.acento } else { p.control() });
            if f.comp_punta {
                crate::iconos::ACEPTAR.dibujar(s, c.centro().x, c.centro().y, 14, p.sobre_acento, p.sobre_acento);
            }
            dibujar_texto_con(s, c.right() as i32 + 10, c.y + 2, "suma el largo de la punta a la profundidad (los pasantes, siempre)", &Fuente::PEQUENA, p.texto_tenue);
            if f.ciclo == CicloPerforado::Roscado {
                dibujar_texto_con(s, x, c.bottom() as i32 + 18, "Roscado: el avance de bajada de la herramienta tiene que ser paso de la rosca × rpm.", &Fuente::PEQUENA, p.texto_tenue);
            }
            return;
        }
        if o.op.tipo == TipoOperacion::Vaciado {
            self.dibujar_corte_cajera(s, p);
            return;
        }
        if matches!(o.op.tipo, TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca | TipoOperacion::Ranura) {
            self.dibujar_corte_agujeros(s, p);
            return;
        }
        if o.op.tipo == TipoOperacion::Planeado {
            let r = self.rect_estrategia();
            dibujar_texto_con(s, x, r.y + 6, "Estrategia", &Fuente::PEQUENA, p.texto_tenue);
            self.selector(s, p, r, if o.op.planeado.un_sentido { "Un sentido" } else { "Zigzag" }, Zona::Estrategia);
            for (c, t, ayuda) in [(38, "Paso entre filas", "0 = el 75 % del diámetro; no puede pasar el diámetro"), (39, "Sobrepaso a los costados", "cuánto pasa el filo más allá del borde (0 = medio diámetro)"), (40, "Extensión de las filas", "cuánto más afuera empieza y termina cada fila (0 = 2 mm)")] {
                let r = self.rect_campo_texto(c);
                dibujar_texto_con(s, x, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
                self.campos.dibujar_en(s, p, c as u8, r, "mm");
                dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, ayuda, &Fuente::PEQUENA, p.texto_tenue);
            }
            dibujar_texto_con(s, x, self.area.y + 164 + 3 * 46 + 6, "Planea el rectángulo del material entero; baja con la fresa afuera. La profundidad es la de Parámetros de enlace.", &Fuente::PEQUENA, p.texto_tenue);
            return;
        }
        if self.campos_de(Pagina::Corte)[0] == 1 {
            dibujar_texto_con(s, x, self.area.y + 78, "Sentido", &Fuente::PEQUENA, p.texto_tenue);
            let t = if o.op.sentido == Sentido::Concordante { "Concordante (climb)" } else { "Convencional" };
            self.selector(s, p, Rect::new(x + 170, self.area.y + 72, 240, 30), t, Zona::Sentido);
            let r = self.rect_campo_texto(1);
            dibujar_texto_con(s, x, r.y + 6, "Puentes", &Fuente::PEQUENA, p.texto_tenue);
            self.campos.dibujar_en(s, p, 1, r, "");
            dibujar_texto_con(s, r.right() as i32 + 10, r.y + 6, "por pieza, en los contornos pasantes", &Fuente::PEQUENA, p.texto_tenue);
            if o.op.tipo == TipoOperacion::Grabado {
                let r = self.rect_campo_texto(47);
                dibujar_texto_con(s, x, r.y + 6, "Ancho de la línea", &Fuente::PEQUENA, p.texto_tenue);
                self.campos.dibujar_en(s, p, 47, r, "mm");
                dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "con fresa en V: la profundidad sale sola (0 = la de Parámetros de enlace)", &Fuente::PEQUENA, p.texto_tenue);
            }
            if self.es_contorno() {
                let r = self.rect_compensacion();
                dibujar_texto_con(s, r.x - 120, r.y + 6, "Compensación", &Fuente::PEQUENA, p.texto_tenue);
                self.selector(s, p, r, o.op.contorno.compensacion.nombre(), Zona::Compensacion);
                // Etiqueta de cada renglón y, en la segunda columna, la del campo.
                for (fila, t) in ["Sobremetal en la pared", "Pasadas de desbaste", "Pasadas de acabado", "Paso Z", "Pasadas de acabado en Z"].iter().enumerate() {
                    dibujar_texto_con(s, x, self.area.y + 164 + fila as i32 * 46 + 6, t, &Fuente::PEQUENA, p.texto_tenue);
                }
                for (k, &(_, col)) in POS_CONTORNO.iter().enumerate() {
                    let c = 11 + k;
                    let r = self.rect_campo_texto(c);
                    let u = if matches!(c, 13 | 15 | 18) { "" } else { "mm" };
                    self.campos.dibujar_en(s, p, c as u8, r, u);
                    if col == 1 {
                        let t = match c {
                            12 => "en el piso",
                            19 => "de",
                            _ => "separadas",
                        };
                        let w = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
                        dibujar_texto_con(s, r.x - w - 12, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
                    }
                    if c == 17 {
                        dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "0 = el de la herramienta", &Fuente::PEQUENA, p.texto_tenue);
                    }
                }
                // Chaflán 2D: casilla, ancho y punta.
                let ch = self.rect_chaflan();
                dibujar_texto_con(s, x, ch.y + 1, "Chaflán 2D", &Fuente::PEQUENA, p.texto_tenue);
                let on = o.op.contorno.chaflan.is_some();
                s.fill_rounded_rect(ch, 4, if on { p.acento } else { p.control() });
                if on {
                    crate::iconos::ACEPTAR.dibujar(s, ch.centro().x, ch.centro().y, 14, p.sobre_acento, p.sobre_acento);
                }
                for (c, t) in [(27, "ancho"), (28, "punta")] {
                    let r = self.rect_campo_texto(c);
                    if on {
                        self.campos.dibujar_en(s, p, c as u8, r, "mm");
                    } else {
                        s.fill_rounded_rect(r, 6, mezclar(p.control(), p.fondo, 128));
                    }
                    let w = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
                    dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.bottom() as i32 + 2, t, &Fuente::PEQUENA, p.texto_tenue);
                }
                if on {
                    let r = self.rect_campo_texto(28);
                    dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "fresa en V: una pasada; las pasadas y el sobremetal no se usan", &Fuente::PEQUENA, p.texto_tenue);
                }
                let c = self.rect_solo_al_fondo();
                let on = o.op.contorno.acabado_solo_al_fondo;
                s.fill_rounded_rect(c, 4, if on { p.acento } else { p.control() });
                if on {
                    crate::iconos::ACEPTAR.dibujar(s, c.centro().x, c.centro().y, 14, p.sobre_acento, p.sobre_acento);
                }
                dibujar_texto_con(s, c.right() as i32 + 8, c.y + 2, "solo al fondo", &Fuente::PEQUENA, p.texto_tenue);
            }
        } else {
            for (c, t) in [(2, "Paso lateral (mm, 0 = automático)"), (3, "Sobremetal (mm)")] {
                let r = self.rect_campo_texto(c);
                dibujar_texto_con(s, x, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
                self.campos.dibujar_en(s, p, c as u8, r, "mm");
            }
        }
    }

    fn dibujar_corte_agujeros(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let o = self.op();
        let rosca = o.op.tipo == TipoOperacion::FresadoRosca;
        if !rosca {
            dibujar_texto_con(s, x, self.area.y + 78, "Sentido", &Fuente::PEQUENA, p.texto_tenue);
            let t = if o.op.sentido == Sentido::Concordante { "Concordante (climb)" } else { "Convencional" };
            self.selector(s, p, Rect::new(x + 170, self.area.y + 72, 240, 30), t, Zona::Sentido);
        } else {
            dibujar_texto_con(s, x, self.area.y + 78, "Siempre concordante: interior sube, exterior baja.", &Fuente::PEQUENA, p.texto_tenue);
        }
        for &c in self.campos_de(Pagina::Corte) {
            let r = self.rect_campo_texto(c);
            let (t, ayuda) = match c {
                43 if rosca => ("Diámetro mayor", "0 = el del círculo dibujado"),
                43 => ("Diámetro del agujero", "0 = el del círculo dibujado (los puntos sueltos lo necesitan)"),
                44 => ("Paso radial", "entre pasadas (0 = el 45 % del diámetro; no pasa de 0,95 × el diámetro)"),
                45 if rosca => ("Paso de la rosca", "por ejemplo 1,75 para M12"),
                45 => ("Bajada por vuelta", "0 = la de una rampa de 3°"),
                _ => ("Pasadas", "radiales, de la menos honda a la final"),
            };
            dibujar_texto_con(s, x, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
            self.campos.dibujar_en(s, p, c as u8, r, if c == 46 { "" } else { "mm" });
            dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, ayuda, &Fuente::PEQUENA, p.texto_tenue);
        }
        if rosca {
            for (k, (t, on)) in [("Exterior (sobre un perno)", o.op.agujeros.rosca_exterior), ("A izquierda", o.op.agujeros.rosca_izquierda)].iter().enumerate() {
                let c = self.rect_casilla_rosca(k);
                s.fill_rounded_rect(c, 4, if *on { p.acento } else { p.control() });
                if *on {
                    crate::iconos::ACEPTAR.dibujar(s, c.centro().x, c.centro().y, 14, p.sobre_acento, p.sobre_acento);
                }
                dibujar_texto_con(s, c.right() as i32 + 8, c.y + 2, t, &Fuente::PEQUENA, p.texto_tenue);
            }
        }
        let nota = match o.op.tipo {
            TipoOperacion::FresadoCircular => "Baja en el centro de cada agujero (hace falta un agujero previo o una fresa que corte al centro) y va abriendo en vueltas.",
            TipoOperacion::MandrinadoHelicoidal => "Baja en hélice junto a la pared, de adentro hacia afuera; una vuelta plana en el fondo.",
            TipoOperacion::FresadoRosca => "La profundidad (Parámetros de enlace) es el largo de la rosca.",
            _ => "Cada figura de la capa tiene que ser un óvalo: dos rectas y dos semicírculos iguales.",
        };
        dibujar_texto_con(s, x, self.area.y + 164 + 4 * 46 + 12, nota, &Fuente::PEQUENA, p.texto_tenue);
    }

    fn dibujar_corte_cajera(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let o = self.op();
        let c = &o.op.cajera;
        dibujar_texto_con(s, x, self.area.y + 78, "Sentido", &Fuente::PEQUENA, p.texto_tenue);
        let t = if o.op.sentido == Sentido::Concordante { "Concordante (climb)" } else { "Convencional" };
        self.selector(s, p, Rect::new(x + 170, self.area.y + 72, 240, 30), t, Zona::Sentido);
        let r = self.rect_estrategia();
        dibujar_texto_con(s, x, r.y + 6, "Estrategia", &Fuente::PEQUENA, p.texto_tenue);
        self.selector(s, p, r, c.opciones.estrategia.nombre(), Zona::Estrategia);
        if c.opciones.estrategia == cam_biblioteca::generador::EstrategiaCajera::Espiral {
            let d = self.rect_de_adentro();
            let on = c.opciones.de_adentro;
            s.fill_rounded_rect(d, 4, if on { p.acento } else { p.control() });
            if on {
                crate::iconos::ACEPTAR.dibujar(s, d.centro().x, d.centro().y, 14, p.sobre_acento, p.sobre_acento);
            }
            dibujar_texto_con(s, d.right() as i32 + 8, d.y + 2, "de adentro hacia afuera (el paso no pasa de 0,95 × el radio)", &Fuente::PEQUENA, p.texto_tenue);
        }
        let dinamico = c.opciones.estrategia == cam_biblioteca::generador::EstrategiaCajera::Dinamico;
        if dinamico {
            dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "de adentro hacia afuera; la última vuelta va al borde", &Fuente::PEQUENA, p.texto_tenue);
        }
        let paso = if dinamico { "Paso lateral (ae)" } else { "Paso entre filas" };
        for (fila, t) in ["Sobremetal en la pared", paso, "Vueltas de acabado", "Paso Z", "Pasadas de acabado en Z", "Hélice de entrada (radio)", "Remecanizar (Ø anterior)", "Solape del lado abierto"].iter().enumerate() {
            dibujar_texto_con(s, x, self.area.y + 164 + fila as i32 * 46 + 6, t, &Fuente::PEQUENA, p.texto_tenue);
        }
        for (k, &(_, col)) in POS_CAJERA.iter().enumerate() {
            let campo = 29 + k;
            let r = self.rect_campo_texto(campo);
            self.campos.dibujar_en(s, p, campo as u8, r, if matches!(campo, 32 | 35) { "" } else { "mm" });
            if col == 1 {
                let t = match campo {
                    30 => "en el piso",
                    36 => "de",
                    _ => "separadas",
                };
                let w = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, r.x - w - 12, r.y + 6, t, &Fuente::PEQUENA, p.texto_tenue);
            }
            let ayuda = match campo {
                31 if dinamico => "0 = el 15 % del diámetro; menor que el diámetro",
                31 => "0 = el 45 % del diámetro",
                34 => "0 = el de la herramienta",
                37 => "0 = entra en rampa por la fila; si no entra, se achica",
                _ => "",
            };
            if !ayuda.is_empty() {
                dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, ayuda, &Fuente::PEQUENA, p.texto_tenue);
            }
        }
        // Remecanizado y solape del lado abierto.
        for campo in [41, 42] {
            self.campos.dibujar_en(s, p, campo as u8, self.rect_campo_texto(campo), "mm");
        }
        let r = self.rect_de_la_anterior();
        s.fill_rounded_rect(r, 6, if self.hover == Some(Zona::DeLaAnterior) { p.control_hover() } else { p.control() });
        dibujar_texto_con(s, r.x + 10, r.y + 6, "de la anterior", &Fuente::PEQUENA, p.texto);
        let r = self.rect_de_la_anterior();
        dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "0 = cajera común; si no, solo lo que la anterior no alcanzó", &Fuente::PEQUENA, p.texto_tenue);
        let r = self.rect_campo_texto(42);
        dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "cadenas abiertas: cuánto pasa el filo del lado abierto (0 = el radio)", &Fuente::PEQUENA, p.texto_tenue);
        let ch = self.rect_solo_al_fondo_cajera();
        let on = c.opciones.acabado_solo_al_fondo;
        s.fill_rounded_rect(ch, 4, if on { p.acento } else { p.control() });
        if on {
            crate::iconos::ACEPTAR.dibujar(s, ch.centro().x, ch.centro().y, 14, p.sobre_acento, p.sobre_acento);
        }
        dibujar_texto_con(s, ch.right() as i32 + 8, ch.y + 2, "solo al fondo", &Fuente::PEQUENA, p.texto_tenue);
    }

    fn dibujar_entrada_salida(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let es = self.op().op.contorno.entrada_salida;
        for (k, t) in ["Entrada", "Salida"].iter().enumerate() {
            let c = self.rect_campo_texto(20 + 3 * k);
            dibujar_texto_con(s, c.x, self.area.y + 74, t, &Fuente::NEGRITA, p.texto);
        }
        let r = self.rect_copiar_entrada();
        s.fill_rounded_rect(r, 6, if self.hover == Some(Zona::CopiarEntrada) { p.control_hover() } else { p.control() });
        dibujar_texto_con(s, r.x + 10, r.y + 4, "igual que la entrada", &Fuente::PEQUENA, p.texto);
        // Etiquetas de los renglones (la primera columna empieza más a la derecha).
        let x0 = x;
        for (fila, t) in ["Recta (mm)", "Perpendicular", "Arco: radio (mm)", "Arco: gira (°)"].iter().enumerate() {
            dibujar_texto_con(s, x0, self.area.y + 104 + fila as i32 * 46 + 6, t, &Fuente::PEQUENA, p.texto_tenue);
        }
        for c in 20..=25 {
            let u = if (c - 20) % 3 == 2 { "°" } else { "mm" };
            self.campos.dibujar_en(s, p, c as u8, self.rect_campo_texto(c), u);
        }
        for k in 0..2 {
            let c = self.rect_perpendicular(k);
            let on = if k == 0 { es.entrada.perpendicular } else { es.salida.perpendicular };
            s.fill_rounded_rect(c, 4, if on { p.acento } else { p.control() });
            if on {
                crate::iconos::ACEPTAR.dibujar(s, c.centro().x, c.centro().y, 14, p.sobre_acento, p.sobre_acento);
            }
        }
        let r = self.rect_campo_texto(26);
        dibujar_texto_con(s, x0, r.y + 6, "Solape (mm)", &Fuente::PEQUENA, p.texto_tenue);
        self.campos.dibujar_en(s, p, 26, r, "mm");
        dibujar_texto_con(s, r.right() as i32 + 12, r.y + 6, "en los cerrados, repasa el principio antes de salir", &Fuente::PEQUENA, p.texto_tenue);
        dibujar_texto_con(s, x0, r.bottom() as i32 + 18, "Van del lado de lo que se descarta. Si chocan con la pieza se achican; si ni así entran, ese contorno va sin ellas y se avisa.", &Fuente::PEQUENA, p.texto_tenue);
        self.dibujar_esquema_guias(s, p, &es);
    }

    /// Esquema en vivo: la pared, el recorrido y la entrada y la salida con sus medidas.
    fn dibujar_esquema_guias(&self, s: &Surface, p: &Paleta, es: &cam_biblioteca::generador::EntradaSalida) {
        let x0 = self.rect_campo_texto(23).right() as i32 + 140;
        let marco = Rect::new(x0, self.area.y + 96, (self.area.right() as i32 - 16 - x0).max(0) as u32, 250);
        if marco.w < 160 {
            return;
        }
        s.fill_rounded_rect(marco, 8, p.vista);
        // Puntos de cada guía (en mm, la pared sobre y = 0, lo descartado arriba).
        let mut pts = [[(Q64::CERO, Q64::CERO); 24]; 2];
        let mut np = [0usize; 2];
        let medio = Q64::de_entero(8);
        for (k, g) in [es.entrada, es.salida].iter().enumerate() {
            let entrada = k == 0;
            let base = if entrada { -medio } else { medio };
            let (r, th) = (g.radio_arco, g.barrido_arco * Q64::PI / Q64::de_entero(180));
            let mut arco = [(Q64::CERO, Q64::CERO); 17];
            let mut na = 0;
            let (mut ext, mut tan) = ((base, Q64::CERO), (Q64::UNO, Q64::CERO));
            if r > Q64::CERO && th > Q64::CERO {
                // Centro arriba del punto; el arco gira en sentido antihorario.
                let c = (base, r);
                let (a0, a1) = if entrada { (-Q64::PI_2 - th, -Q64::PI_2) } else { (-Q64::PI_2, -Q64::PI_2 + th) };
                for i in 0..=16 {
                    let a = a0 + (a1 - a0) * Q64::de_entero(i) / Q64::de_entero(16);
                    let (sn, cs) = a.sin_cos();
                    arco[na] = (c.0 + r * cs, c.1 + r * sn);
                    na += 1;
                }
                let a = if entrada { a0 } else { a1 };
                let (sn, cs) = a.sin_cos();
                ext = if entrada { arco[0] } else { arco[16] };
                tan = (-sn, cs);
            }
            let l = g.largo_recta;
            let recta = (l > Q64::CERO).then(|| {
                let d = if g.perpendicular { (Q64::CERO, if entrada { -Q64::UNO } else { Q64::UNO }) } else { tan };
                if entrada { ((ext.0 - d.0 * l, ext.1 - d.1 * l), ext) } else { (ext, (ext.0 + d.0 * l, ext.1 + d.1 * l)) }
            });
            let n = &mut np[k];
            if entrada {
                if let Some((a, b)) = recta {
                    pts[k][*n] = a;
                    pts[k][*n + 1] = b;
                    *n += 2;
                }
                for q in &arco[..na] {
                    pts[k][*n] = *q;
                    *n += 1;
                }
            } else {
                for q in &arco[..na] {
                    pts[k][*n] = *q;
                    *n += 1;
                }
                if let Some((a, b)) = recta {
                    pts[k][*n] = a;
                    pts[k][*n + 1] = b;
                    *n += 2;
                }
            }
        }
        // Escala: todo adentro del marco (la pared de −16 a 16 como mínimo).
        let (mut xmin, mut xmax, mut ymin, mut ymax) = (-medio * Q64::de_entero(2), medio * Q64::de_entero(2), -Q64::de_entero(4), Q64::de_entero(4));
        for k in 0..2 {
            for q in &pts[k][..np[k]] {
                xmin = xmin.min(q.0);
                xmax = xmax.max(q.0);
                ymin = ymin.min(q.1);
                ymax = ymax.max(q.1);
            }
        }
        let caja = (xmin, ymin, xmax, ymax);
        let en = |q: (Q64, Q64)| a_pantalla(marco, caja, Punto2::new(q.0, q.1));
        let sm = s.con_recorte(marco);
        // La pieza debajo de la pared.
        let izq = en((xmin, Q64::CERO));
        let der = en((xmax, ymin));
        sm.fill_rect(Rect::new(marco.x, izq.y, marco.w, (der.y.max(izq.y + 20) - izq.y) as u32 + 40), mezclar(p.texto_tenue, p.vista, 60));
        // El recorrido sobre la pared.
        let (a, b) = (en((-medio, Q64::CERO)), en((medio, Q64::CERO)));
        sm.fill_rect(Rect::new(a.x, a.y - 1, (b.x - a.x).max(1) as u32, 3), p.acento);
        let amarillo = Rgb::new(230, 180, 60);
        for k in 0..2 {
            for w in pts[k][..np[k]].windows(2) {
                let (u, v) = (en(w[0]), en(w[1]));
                sm.draw_line(u.x, u.y, v.x, v.y, amarillo);
                sm.draw_line(u.x, u.y + 1, v.x, v.y + 1, amarillo);
            }
            if np[k] > 0 {
                let q = en(pts[k][if k == 0 { 0 } else { np[k] - 1 }]);
                sm.fill_circle(q.x, q.y, 4, amarillo);
            }
        }
        dibujar_texto_con(&sm, marco.x + 10, marco.y + 8, "Lo que se descarta", &Fuente::PEQUENA, p.texto_tenue);
        dibujar_texto_con(&sm, marco.x + 10, marco.bottom() as i32 - 24, "Pieza", &Fuente::PEQUENA, p.texto_tenue);
    }

    fn dibujar_geometria(&self, s: &Surface, p: &Paleta, dib: &Dibujo) {
        let x = self.x_derecha();
        let a = self.op().agujeros;
        let r = self.rect_geometria(Zona::AgujerosDe);
        dibujar_texto_con(s, x, r.y + 6, "Agujeros de", &Fuente::PEQUENA, p.texto_tenue);
        let mut t: TextoFijo<128> = TextoFijo::vacio();
        match a.de.and_then(|de| self.grupo.ops().iter().position(|o| o.origen == de && o.agujeros.de.is_none())) {
            Some(j) => t.agregar(self.grupo.titulo(j).como_str()),
            None if a.de.is_some() => t.agregar("(una operación que ya no está)"),
            None => t.agregar("Esta operación"),
        }
        self.selector(s, p, r, t.como_str(), Zona::AgujerosDe);
        let (v, n, total) = self.candidatos(dib);
        let (_, elegidos) = self.grupo.agujeros_de(self.op());
        if a.de.is_none() {
            for (z, t) in [(Zona::AgujerosTodos, "Todos"), (Zona::AgujerosEnOrden, "Elegir todos para quitar")] {
                let r = self.rect_geometria(z);
                s.fill_rounded_rect(r, 6, if self.hover == Some(z) { p.control_hover() } else { p.control() });
                let w = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 6, t, &Fuente::PEQUENA, p.texto);
            }
        }
        let mut estado: TextoFijo<160> = TextoFijo::vacio();
        if a.de.is_some() {
            let _ = write!(estado, "Los mismos agujeros que esa operación ({}). Para elegir a mano, volvé a «Esta operación».", if elegidos.is_empty() { total } else { elegidos.len() });
        } else if elegidos.is_empty() {
            let _ = write!(estado, "Se perforan todos los de la geometría ({total}). Clic en un agujero para elegirlos a mano.");
        } else {
            let _ = write!(estado, "Se perforan {} de {total}, en el orden de los números. Clic suma o saca.", elegidos.len());
        }
        dibujar_texto_con(s, x, self.area.y + 158, estado.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        let plano = self.rect_plano();
        s.fill_rounded_rect(plano, 8, p.vista);
        let sp = s.con_recorte(plano);
        let caja = dib.caja(&v[..n]);
        if dib.material.0 > Q64::CERO && dib.material.1 > Q64::CERO {
            let a = a_pantalla(plano, caja, Punto2::new(Q64::CERO, dib.material.1));
            let b = a_pantalla(plano, caja, Punto2::new(dib.material.0, Q64::CERO));
            sp.fill_rect(Rect::new(a.x, a.y, (b.x - a.x).max(1) as u32, (b.y - a.y).max(1) as u32), mezclar(p.texto_tenue, p.vista, 40));
            sp.stroke_rect(Rect::new(a.x, a.y, (b.x - a.x).max(1) as u32, (b.y - a.y).max(1) as u32), 1, mezclar(p.texto_tenue, p.vista, 140));
        }
        for (k, q) in v[..n].iter().enumerate() {
            let c = a_pantalla(plano, caja, *q);
            let orden = elegidos.iter().position(|&h| h == huella_punto(*q));
            let hover = self.hover == Some(Zona::Agujero(k));
            match orden {
                Some(i) => {
                    sp.fill_circle(c.x, c.y, 6, p.acento);
                    let mut t: TextoFijo<8> = TextoFijo::vacio();
                    let _ = write!(t, "{}", i + 1);
                    dibujar_texto_con(&sp, c.x + 8, c.y - 18, t.como_str(), &Fuente::PEQUENA, p.texto);
                }
                None if elegidos.is_empty() => sp.fill_circle(c.x, c.y, 6, mezclar(p.acento, p.vista, 140)),
                None => {
                    sp.fill_circle(c.x, c.y, 6, p.texto_tenue);
                    sp.fill_circle(c.x, c.y, 5, p.vista);
                }
            }
            if hover {
                sp.fill_circle(c.x, c.y, 3, p.texto);
            }
        }
        if total == 0 {
            dibujar_texto_con(&sp, plano.x + 12, plano.y + 10, "Esta geometría no tiene agujeros (círculos o puntos).", &Fuente::PEQUENA, p.texto_tenue);
        } else if total > n {
            let mut t: TextoFijo<96> = TextoFijo::vacio();
            let _ = write!(t, "Se ven los primeros {n} de {total}.");
            dibujar_texto_con(&sp, plano.x + 12, plano.bottom() as i32 - 24, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
    }

    fn dibujar_enlace(&self, s: &Surface, p: &Paleta) {
        let x = self.x_derecha();
        let e = self.op().enlace;
        for (k, (nombre, campo)) in ALTURAS.iter().enumerate() {
            let r = self.rect_campo_texto(*campo);
            dibujar_texto_con(s, x, r.y + 6, nombre, &Fuente::PEQUENA, p.texto_tenue);
            let activa = k != 0 || e.despeje.is_some();
            if k == 0 {
                let c = self.rect_despeje_si();
                s.fill_rounded_rect(c, 4, if activa { p.acento } else { p.control() });
                if activa {
                    crate::iconos::ACEPTAR.dibujar(s, c.centro().x, c.centro().y, 14, p.sobre_acento, p.sobre_acento);
                }
            }
            if activa {
                if self.editable(*campo) {
                    self.campos.dibujar_en(s, p, (*campo) as u8, r, "mm");
                } else {
                    s.fill_rounded_rect(r, 6, mezclar(p.control(), p.fondo, 128));
                    dibujar_texto_con(s, r.x + 10, r.y + 6, self.campos.campo((*campo) as u8).texto(), &Fuente::PEQUENA, p.texto_tenue);
                }
                let modo = [e.despeje.map_or(ModoAltura::Absoluto, |d| d.modo), e.retiro.modo, e.plano_avance.modo, e.tope.modo, e.profundidad.modo][k];
                self.selector(s, p, self.rect_modo(k), nombre_modo(modo), Zona::Modo(k));
            }
        }
        // El dibujo de las alturas: la herramienta y una línea por altura.
        let (ea, prof) = self.grupo.enlace_absoluto(self.indice);
        let x0 = self.rect_modo(0).right() as i32 + 30;
        let dib = Rect::new(x0, self.area.y + 74, (self.area.right() as i32 - 20 - x0).max(0) as u32, 5 * 46);
        if dib.w < 140 {
            return;
        }
        let retiro = ea.retiro.unwrap_or(self.grupo.stock.z_seguro);
        let fondo = ea.tope - match prof {
            Profundidad::Fija(d) => d,
            Profundidad::Pasante => Q64::de_entero(20),
        };
        let arriba = ea.despeje.unwrap_or(retiro).max(retiro) + Q64::UNO;
        let abajo = fondo - Q64::UNO;
        let rango = (arriba - abajo).max(Q64::UNO);
        let y_de = |z: Q64| dib.y + ((arriba - z) / rango * Q64::de_entero(dib.h as i64)).redondear() as i32;
        // Material.
        let yt = y_de(ea.tope);
        s.fill_rect(Rect::new(dib.x, yt, dib.w / 2, (dib.bottom() as i32 - yt).max(0) as u32), mezclar(p.texto_tenue, p.fondo, 70));
        // Herramienta.
        let xh = dib.x + dib.w as i32 / 4;
        s.fill_rect(Rect::new(xh - 5, dib.y, 10, (y_de(fondo) - dib.y).max(0) as u32), mezclar(p.acento, p.fondo, 120));
        let linea = |z: Q64, nombre: &str, color: Rgb| {
            let y = y_de(z);
            s.fill_rect(Rect::new(dib.x, y, dib.w * 2 / 3, 1), color);
            let mut t: TextoFijo<48> = TextoFijo::vacio();
            let _ = write!(t, "{nombre} {}", q(z).como_str());
            dibujar_texto_con(s, dib.x + dib.w as i32 * 2 / 3 + 6, y - 9, t.como_str(), &Fuente::PEQUENA, color);
        };
        if let Some(d) = ea.despeje {
            linea(d, "Despeje", p.texto_tenue);
        }
        linea(retiro, "Retiro", p.acento);
        if let Some(pa) = ea.plano_avance {
            linea(pa, "Avance", Rgb::new(230, 180, 60));
        }
        linea(ea.tope, "Tope", p.texto);
        linea(fondo, "Fondo", p.destructivo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diseno::{FuenteMaquinado, Mecanizado};
    use crate::gestor::{propuesta_de, TipoMaquina};
    use cam_biblioteca::proceso::Proceso;

    /// Los tensores de los campos de una ventana de prueba.
    fn tensores() -> &'static mut [TensorWidget] {
        extern crate std;
        std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS])
    }

    fn ventana() -> VentanaOperacion<'static> {
        let b = Biblioteca::de_fabrica();
        let f = propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k: 1, capa: TextoFijo::de("CORTE 5"), mecanizado: Mecanizado::Vaciado(Q64::de_entero(5)), herr: 0, nombre: TextoFijo::de("Rebaje prof. 5") }, &b);
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[f], &b).unwrap();
        let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
        v.abrir(&g, 0, Pagina::Tipo);
        v.area = Rect::new(0, 0, 1000, 640);
        v
    }

    fn clic(v: &mut VentanaOperacion, p: Point2D) -> Option<RespuestaOperacion> {
        v.procesar(&Evento::MouseClick(p), Rect::new(0, 0, 1000, 640), &Biblioteca::de_fabrica(), &Dibujo::VACIO).1
    }

    #[test]
    fn paginas_marcas_y_herramienta() {
        let mut v = ventana();
        assert!(PAGINAS.iter().all(|(p, _)| !v.editada(*p)), "recién abierta, nada editado");
        // Herramienta: la lista muestra las que sirven (fresas) y elegir otra marca la página.
        let t = v.rect_pagina(indice_de(Pagina::Herramienta)).centro();
        clic(&mut v, t);
        assert_eq!(v.pagina, Pagina::Herramienta);
        let b = Biblioteca::de_fabrica();
        let (l, n) = v.lista(&b);
        assert!(n >= 2 && l[..n].iter().all(|&t| b.buscar(t).unwrap().herramienta.corte_lateral == CorteLateral::Si));
        let fila1 = Point2D::new(v.rect_lista().x + 20, v.rect_lista().y + ALTO_FILA_HERR + 10);
        clic(&mut v, fila1);
        assert_eq!(v.op().op.herramienta, l[1]);
        assert!(v.editada(Pagina::Herramienta));
        // Corte (es una cajera): el primer campo recibe el clic donde se dibuja.
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        let c = v.rect_campo_texto(29).centro();
        clic(&mut v, c);
        assert_eq!(v.foco, Some(29));
        let t = v.rect_pagina(indice_de(Pagina::Herramienta)).centro();
        clic(&mut v, t);
        // Filtro: brocas.
        let f = v.rect_filtro().centro();
        clic(&mut v, f);
        clic(&mut v, f);
        assert!(v.lista(&b).0[..v.lista(&b).1].iter().all(|&t| b.buscar(t).unwrap().herramienta.tipo == TipoHerramienta::Broca));
    }

    #[test]
    fn enlace_y_validacion() {
        let mut v = ventana();
        let t = v.rect_pagina(indice_de(Pagina::Enlace)).centro();
        clic(&mut v, t);
        // Despeje sí, 40.
        let d = v.rect_despeje_si().centro();
        clic(&mut v, d);
        v.campos.poner(4, "40");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.enlace_absoluto(0).0.despeje, Some(Q64::de_entero(40)));
        assert!(v.editada(Pagina::Enlace));
        // Despeje por debajo del retiro: no.
        v.campos.poner(4, "2");
        assert!(!v.aplicar() && v.error().contains("despeje"));
        v.campos.poner(4, "40");
        // Las asociativas muestran lo que resulta y no se escriben.
        assert_eq!(v.campos.campo(5).texto(), "5", "retiro = Z seguro del stock");
        assert_eq!(v.campos.campo(8).texto(), "-5", "fondo = tope − profundidad del maquinado");
        assert!(!v.editable(5) && !v.editable(8));
        let c = v.rect_campo_texto(5).centro();
        clic(&mut v, c);
        assert_ne!(v.foco, Some(5));
        // Cambiar el modo no hace saltar la altura: retiro absoluto 5, incremental 5.
        let m = v.rect_modo(1).centro();
        clic(&mut v, m);
        assert_eq!((v.op().enlace.retiro.modo, v.campos.campo(5).texto()), (ModoAltura::Absoluto, "5"));
        clic(&mut v, m);
        assert_eq!((v.op().enlace.retiro.modo, v.campos.campo(5).texto()), (ModoAltura::Incremental, "5"));
        assert_eq!(v.grupo.alturas_resueltas(0)[1], Some(Q64::de_entero(5)));
        // Profundidad en modo absoluto Z −8 (baja 8 desde el tope).
        let m = v.rect_modo(4).centro();
        clic(&mut v, m); // asociativo → absoluto
        assert_eq!(v.campos.campo(8).texto(), "-5", "sigue en la misma Z");
        v.campos.poner(8, "-8");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.enlace_absoluto(0).1, Profundidad::Fija(Q64::de_entero(8)));
        // Profundidad hacia arriba: no.
        v.campos.poner(8, "3");
        assert!(!v.aplicar() && v.error().contains("profundidad"));
        // Incremental: −8 desde el tope baja 8.
        let m = v.rect_modo(4).centro();
        clic(&mut v, m);
        assert_eq!(v.op().enlace.profundidad.modo, ModoAltura::Incremental);
        v.campos.poner(8, "-8");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.enlace_absoluto(0).1, Profundidad::Fija(Q64::de_entero(8)));
        // Refrigerante y Esc.
        v.campos.poner(8, "-8");
        let t = v.rect_pagina(indice_de(Pagina::Refrigerante)).centro();
        clic(&mut v, t);
        let r = v.rect_selector().centro();
        clic(&mut v, r);
        assert_eq!(v.op().op.refrigerante, Refrigerante::Inundacion);
        let a = v.rect_boton(true).centro();
        assert_eq!(clic(&mut v, a), Some(RespuestaOperacion::Aceptar));
    }

    #[test]
    fn pagina_de_perforado() {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Perforado;
        v.original.op.tipo = TipoOperacion::Perforado;
        assert!(v.aplica(Pagina::Corte), "en el perforado, Corte tiene el ciclo");
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        assert_eq!(v.campos_de(Pagina::Corte), [9, 10]);
        // Picoteo (de fábrica): el picoteo se escribe, la espera no aplica.
        assert!(v.editable(9) && !v.editable(10));
        let c = v.rect_campo_texto(10).centro();
        clic(&mut v, c);
        assert_ne!(v.foco, Some(10));
        // Ciclo siguiente: rompevirutas; picoteo 1,5.
        let c = v.rect_perforado(Zona::Ciclo).centro();
        clic(&mut v, c);
        assert_eq!(v.op().op.perforado.ciclo, CicloPerforado::Rompevirutas);
        v.campos.poner(9, "1,5");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.op().op.perforado.picoteo, Q64::de_fraccion(3, 2));
        assert!(v.editada(Pagina::Corte));
        // Retorno, orden y compensación de punta.
        for z in [Zona::Retorno, Zona::Orden, Zona::CompPunta] {
            let c = v.rect_perforado(z).centro();
            clic(&mut v, c);
        }
        let f = v.op().op.perforado;
        assert!(f.retorno_r && f.comp_punta && f.orden == cam_biblioteca::proceso::OrdenPuntos::Cercano);
        // Dando toda la vuelta a los ciclos hasta «con espera»: la espera se escribe.
        while v.op().op.perforado.ciclo != CicloPerforado::Espera {
            let c = v.rect_perforado(Zona::Ciclo).centro();
            clic(&mut v, c);
        }
        assert!(v.editable(10) && !v.editable(9));
        v.campos.poner(10, "x");
        assert!(!v.aplicar() && v.error().contains("Espera"));
        v.campos.poner(10, "0.4");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.op().op.perforado.espera, Q64::de_fraccion(2, 5));
    }

    #[test]
    fn geometria_del_perforado_a_mano_y_de_otra_operacion() {
        use cam_biblioteca::contorno::Figura;
        use cam_biblioteca::nombre::Nombre;
        let b = Biblioteca::de_fabrica();
        let f = |k: u16, capa: &str| propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k, capa: TextoFijo::de(capa), mecanizado: Mecanizado::Vaciado(Q64::de_entero(5)), herr: 0, nombre: TextoFijo::de(capa) }, &b);
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[f(1, "A"), f(2, "B")], &b).unwrap();
        for i in 0..2 {
            g.op_mut(i).unwrap().op.tipo = TipoOperacion::Perforado;
        }
        // Tres círculos en A (en fila) y un punto en B.
        let circulo = |x: i64, capa: &str| Elemento { figura: Figura::Arco { c: Punto2::de_enteros(x, 10), r: Q64::de_entero(2), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::nuevo(capa), entidad: 0 };
        let elementos = [circulo(0, "A"), circulo(50, "A"), circulo(100, "A")];
        let puntos = [PuntoCapa { p: Punto2::de_enteros(30, 30), capa: Nombre::nuevo("B") }];
        let dib = Dibujo { elementos: &elementos, puntos: &puntos, material: (Q64::de_entero(120), Q64::de_entero(60)) };
        let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
        v.abrir(&g, 0, Pagina::Geometria);
        let area = Rect::new(0, 0, 1000, 640);
        v.area = area;
        let clic = |v: &mut VentanaOperacion, p: Point2D| v.procesar(&Evento::MouseClick(p), area, &b, &dib).1;
        assert!(v.aplica(Pagina::Geometria));
        let (pv, n, total) = v.candidatos(&dib);
        assert_eq!((n, total), (3, 3));
        let en = |v: &VentanaOperacion, k: usize| a_pantalla(v.rect_plano(), dib.caja(&pv[..n]), pv[k]);
        // Elegir el tercero y después el primero: se perforan en ese orden.
        let (c2, c0) = (en(&v, 2), en(&v, 0));
        clic(&mut v, c2);
        clic(&mut v, c0);
        assert_eq!(v.op().agujeros.elegidos(), [huella_punto(pv[2]), huella_punto(pv[0])]);
        assert!(v.editada(Pagina::Geometria));
        // Otro clic lo saca.
        clic(&mut v, c2);
        assert_eq!(v.op().agujeros.elegidos(), [huella_punto(pv[0])]);
        // «Elegir todos para quitar»: los tres en el orden del dibujo; «Todos»: vuelve a todos.
        let z = v.rect_geometria(Zona::AgujerosEnOrden).centro();
        clic(&mut v, z);
        assert_eq!(v.op().agujeros.n, 3);
        let z = v.rect_geometria(Zona::AgujerosTodos).centro();
        clic(&mut v, z);
        assert_eq!(v.op().agujeros.n, 0);
        // La segunda toma los agujeros de la primera, y vuelve a los suyos.
        clic(&mut v, c0);
        v.abrir(&v.grupo.clone(), 1, Pagina::Geometria);
        assert_eq!(v.candidatos(&dib).2, 1, "la B tiene un agujero");
        let z = v.rect_geometria(Zona::AgujerosDe).centro();
        clic(&mut v, z);
        assert_eq!(v.op().agujeros.de, Some(v.grupo.ops()[0].origen));
        assert_eq!(v.candidatos(&dib).2, 3, "ahora ve los de A");
        assert_eq!(v.grupo.agujeros_de(v.op()).1.len(), 1, "y la elección de A");
        // Con agujeros de otra, un clic en el plano no elige nada.
        let c = a_pantalla(v.rect_plano(), dib.caja(&pv[..n]), pv[1]);
        clic(&mut v, c);
        assert_eq!(v.op().agujeros.n, 0);
        clic(&mut v, z);
        assert_eq!(v.op().agujeros.de, None, "después de las otras, vuelve a «Esta operación»");
    }

    #[test]
    fn pagina_de_corte_del_contorno() {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
        v.original.op.tipo = TipoOperacion::ContornoExterior;
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        assert_eq!(v.campos_de(Pagina::Corte).len(), 12, "puentes, 9 del contorno, ancho y punta del chaflán");
        // Clic en un campo de la segunda columna lo enfoca.
        let c = v.rect_campo_texto(14).centro();
        clic(&mut v, c);
        assert_eq!(v.foco, Some(14));
        for (k, t) in [(11, "0,2"), (12, "1"), (13, "2"), (14, "3"), (15, "1"), (16, "0.5"), (17, "1.5"), (18, "2"), (19, "0.25")] {
            v.campos.poner(k as u8, t);
        }
        let c = v.rect_solo_al_fondo().centro();
        clic(&mut v, c);
        assert!(v.aplicar(), "{}", v.error());
        let c = v.op().op.contorno;
        assert_eq!((c.pasadas_desbaste, c.pasadas_acabado, c.pasadas_z_acabado), (2, 1, 2));
        assert_eq!((c.sobremetal_pared, c.paso_z_acabado), (Q64::de_fraccion(1, 5), Q64::de_fraccion(1, 4)));
        assert!(c.acabado_solo_al_fondo && v.editada(Pagina::Corte));
        // Lo que no vale.
        for (k, t, error) in [(13, "0", "al menos una"), (13, "x", "número entero"), (14, "0", "separación"), (18, "1", ""), (13, "16", "Demasiadas")] {
            let previo: TextoFijo<32> = TextoFijo::de(v.campos.campo(k as u8).texto());
            v.campos.poner(k as u8, t);
            if k == 18 {
                v.campos.poner(19, "0");
            }
            assert!(!v.aplicar() && v.error().contains(error), "{k}={t}: {}", v.error());
            v.campos.poner(k as u8, previo.como_str());
            v.campos.poner(19, "0.25");
        }
        assert!(v.aplicar(), "{}", v.error());
    }

    #[test]
    fn pagina_de_entrada_y_salida() {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
        v.original.op.tipo = TipoOperacion::ContornoExterior;
        assert!(v.aplica(Pagina::EntradaSalida));
        let t = v.rect_pagina(indice_de(Pagina::EntradaSalida)).centro();
        clic(&mut v, t);
        assert_eq!(v.pagina, Pagina::EntradaSalida);
        let c = v.rect_campo_texto(21).centro();
        clic(&mut v, c);
        assert_eq!(v.foco, Some(21));
        for (k, t) in [(20, "5"), (21, "4"), (22, "90"), (26, "1,5")] {
            v.campos.poner(k as u8, t);
        }
        let c = v.rect_perpendicular(0).centro();
        clic(&mut v, c);
        let c = v.rect_copiar_entrada().centro();
        clic(&mut v, c);
        assert!(v.aplicar(), "{}", v.error());
        let es = v.op().op.contorno.entrada_salida;
        assert_eq!(es.entrada, es.salida, "la salida igual que la entrada");
        assert!(es.entrada.perpendicular && es.entrada.radio_arco == Q64::de_entero(4) && es.solape == Q64::de_fraccion(3, 2));
        assert!(v.editada(Pagina::EntradaSalida));
        v.campos.poner(22, "200");
        assert!(!v.aplicar() && v.error().contains("180"));
        v.campos.poner(22, "-1");
        assert!(!v.aplicar() && v.error().contains("negativos"));
        // En un vaciado no aplica.
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Vaciado;
        assert!(!v.aplica(Pagina::EntradaSalida));
    }

    #[test]
    fn compensacion_en_el_dialogo() {
        use cam_biblioteca::generador::TipoCompensacion as C;
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
        v.original.op.tipo = TipoOperacion::ContornoExterior;
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        let c = v.rect_compensacion().centro();
        clic(&mut v, c);
        assert_eq!(v.op().op.contorno.compensacion, C::Control);
        assert!(v.editada(Pagina::Corte) && !v.editada(Pagina::EntradaSalida));
        // Sin rectas de entrada y salida, G41/G42 no se aceptan.
        assert!(!v.aplicar() && v.error().contains("rectas de entrada y de salida"), "{}", v.error());
        v.campos.poner(20, "5");
        v.campos.poner(23, "5");
        assert!(v.aplicar(), "{}", v.error());
        // La vuelta entera vuelve a la computadora.
        for _ in 0..4 {
            clic(&mut v, c);
        }
        assert_eq!(v.op().op.contorno.compensacion, C::Computadora);
    }

    #[test]
    fn chaflan_en_el_dialogo() {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::ContornoExterior;
        v.original.op.tipo = TipoOperacion::ContornoExterior;
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        assert!(!v.editable(27), "sin chaflán, el ancho no se escribe");
        let c = v.rect_chaflan().centro();
        clic(&mut v, c);
        assert!(v.editable(27) && v.editable(28));
        let a = v.rect_campo_texto(27).centro();
        clic(&mut v, a);
        assert_eq!(v.foco, Some(27));
        v.campos.poner(27, "1,5");
        v.campos.poner(28, "0.3");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.op().op.contorno.chaflan, Some(cam_biblioteca::proceso::Chaflan { ancho: Q64::de_fraccion(3, 2), punta: Q64::de_fraccion(3, 10) }));
        assert!(v.editada(Pagina::Corte));
        v.campos.poner(27, "0");
        assert!(!v.aplicar() && v.error().contains("ancho"));
        // Otro clic lo saca.
        clic(&mut v, c);
        assert_eq!(v.op().op.contorno.chaflan, None);
        assert_ne!(v.foco, Some(27));
    }

    #[test]
    fn pagina_de_corte_de_la_cajera() {
        let mut v = ventana(); // la operación de fábrica es un vaciado
        assert_eq!(v.op().op.tipo, TipoOperacion::Vaciado);
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        assert_eq!(v.campos_de(Pagina::Corte), [29, 30, 31, 32, 33, 34, 35, 36, 37, 41, 42]);
        use cam_biblioteca::generador::EstrategiaCajera as E;
        let e = v.rect_estrategia().centro();
        clic(&mut v, e);
        assert_eq!(v.op().op.cajera.opciones.estrategia, E::UnSentido);
        clic(&mut v, e);
        assert_eq!(v.op().op.cajera.opciones.estrategia, E::Espiral);
        let d = v.rect_de_adentro().centro();
        clic(&mut v, d);
        assert!(!v.op().op.cajera.opciones.de_adentro, "de fábrica de adentro; el clic lo saca");
        let c = v.rect_campo_texto(37).centro();
        clic(&mut v, c);
        assert_eq!(v.foco, Some(37));
        for (k, t) in [(29, "0,3"), (30, "0.5"), (31, "2"), (32, "2"), (33, "0.5"), (34, "1.5"), (35, "1"), (36, "0.25"), (37, "2")] {
            v.campos.poner(k as u8, t);
        }
        let f = v.rect_solo_al_fondo_cajera().centro();
        clic(&mut v, f);
        assert!(v.aplicar(), "{}", v.error());
        let cj = v.op().op.cajera;
        assert_eq!((cj.opciones.acabados, cj.pasadas_z_acabado, cj.opciones.helice), (2, 1, Q64::de_entero(2)));
        assert!(cj.opciones.acabado_solo_al_fondo && v.editada(Pagina::Corte));
        v.campos.poner(33, "0");
        assert!(!v.aplicar() && v.error().contains("separación"));
        v.campos.poner(33, "0.5");
        v.campos.poner(32, "x");
        assert!(!v.aplicar() && v.error().contains("entero"));
    }

    #[test]
    fn pagina_de_corte_del_planeado() {
        let mut v = ventana();
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Planeado;
        v.original.op.tipo = TipoOperacion::Planeado;
        let t = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, t);
        assert_eq!(v.campos_de(Pagina::Corte), [38, 39, 40]);
        let e = v.rect_estrategia().centro();
        clic(&mut v, e);
        assert!(v.op().op.planeado.un_sentido);
        let c = v.rect_campo_texto(40).centro();
        clic(&mut v, c);
        assert_eq!(v.foco, Some(40));
        for (k, t) in [(38, "4"), (39, "2,5"), (40, "6")] {
            v.campos.poner(k as u8, t);
        }
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.op().op.planeado, cam_biblioteca::proceso::ParamPlaneado { paso: Q64::de_entero(4), sobrepaso: Q64::de_fraccion(5, 2), extension: Q64::de_entero(6), un_sentido: true });
        assert!(v.editada(Pagina::Corte));
        v.campos.poner(39, "-1");
        assert!(!v.aplicar() && v.error().contains("negativos"));
    }

    #[test]
    fn remecanizado_toma_el_diametro_de_la_anterior() {
        let b = Biblioteca::de_fabrica();
        let mut g = ventana().grupo;
        // Una segunda cajera, copia de la primera, con la fresa de 3.
        let j = g.copiar_despues(0).unwrap();
        let chica = b.iter().find(|f| f.herramienta.diametro == Q64::de_entero(3)).unwrap().numero_t;
        g.op_mut(j).unwrap().op.herramienta = chica;
        let mut v = VentanaOperacion::nueva(Teclado::default(), g, tensores());
        v.abrir(&g, j, Pagina::Corte);
        let area = Rect::new(0, 0, 1000, 640);
        v.area = area;
        let c = v.rect_de_la_anterior().centro();
        v.procesar(&Evento::MouseClick(c), area, &b, &Dibujo::VACIO);
        let grande = b.buscar(g.ops()[0].op.herramienta).unwrap().herramienta.diametro;
        assert_eq!(Q64::leer(v.campos.campo(41).texto().as_bytes()), Some(grande));
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.op().op.cajera.opciones.remecanizar, grande);
        // En la primera no hay anterior: lo dice.
        v.abrir(&g, 0, Pagina::Corte);
        v.procesar(&Evento::MouseClick(c), area, &b, &Dibujo::VACIO);
        assert!(v.error().contains("No hay una cajera antes"), "{}", v.error());
    }

    #[test]
    fn tipo_elegido_a_mano_y_pagina_de_rosca() {
        let mut v = ventana();
        assert!(v.puede_cambiar_tipo());
        let t = v.rect_tipo().centro();
        // Vaciado → Ranura (el siguiente en la lista de elegibles).
        clic(&mut v, t);
        assert_eq!(v.op().op.tipo, TipoOperacion::Ranura);
        assert!(v.op().tipo_manual && v.editada(Pagina::Tipo));
        // Dando la vuelta hasta la rosca.
        while v.op().op.tipo != TipoOperacion::FresadoRosca {
            clic(&mut v, t);
        }
        let c = v.rect_pagina(indice_de(Pagina::Corte)).centro();
        clic(&mut v, c);
        assert_eq!(v.campos_de(Pagina::Corte), [43, 45, 46]);
        // Sin paso, no.
        assert!(!v.aplicar() && v.error().contains("paso"), "{}", v.error());
        let f = v.rect_campo_texto(45).centro();
        clic(&mut v, f);
        assert_eq!(v.foco, Some(45));
        v.campos.poner(43, "12");
        v.campos.poner(45, "1,75");
        v.campos.poner(46, "3");
        for k in 0..2 {
            let cas = v.rect_casilla_rosca(k).centro();
            clic(&mut v, cas);
        }
        assert!(v.aplicar(), "{}", v.error());
        let a = v.op().op.agujeros;
        assert_eq!((a.diametro, a.paso_helice, a.pasadas_rosca, a.rosca_exterior, a.rosca_izquierda), (Q64::de_entero(12), Q64::de_fraccion(7, 4), 3, true, true));
        v.campos.poner(46, "0");
        assert!(!v.aplicar() && v.error().contains("Pasadas"));
        // El planeado no deja elegir el tipo.
        let i = v.indice;
        v.grupo.op_mut(i).unwrap().op.tipo = TipoOperacion::Planeado;
        assert!(!v.puede_cambiar_tipo());
    }
}
