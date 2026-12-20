//! Ventana "Proceso de mecanizado": material, setup y operaciones.
//!
//! Edita una COPIA del proceso. "Generar G-code" la devuelve a la app; "Cancelar"
//! la descarta. Cada control actualiza solo su propio dato (cambiar el sentido
//! de una operación no toca su capa, aunque la capa ya no esté en el dibujo).

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca};
use cam_biblioteca::generador::Sentido;
use cam_biblioteca::lista::ListaFija;
use cam_biblioteca::nombre::Nombre;
use cam_biblioteca::proceso::{nombre_tipo, puentes_de, CaraMecanizado, InfoCapa, CARAS_MECANIZADO, Operacion, Origen, Proceso, Profundidad, TipoOperacion, MAX_CAPAS, MAX_PUENTES, TIPOS_OPERACION};
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::selector::Selector;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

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
    fn etiqueta(self) -> &'static str {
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

    fn campo(self) -> Option<usize> {
        Some(match self {
            Control::MatNombre => 0,
            Control::Largo => 1,
            Control::Ancho => 2,
            Control::Espesor => 3,
            Control::ZSeguro => 4,
            Control::Sobrepasada => 5,
            Control::OpNombre => 6,
            Control::OpProfValor => 7,
            Control::OpPasoLateral => 8,
            Control::OpSobremetal => 9,
            Control::OpPuentes => 10,
            _ => return None,
        })
    }

    fn es_de_operacion(self) -> bool {
        matches!(
            self,
            Control::OpNombre | Control::OpTipo | Control::OpCapa | Control::OpHerramienta | Control::OpProfundidad | Control::OpProfValor | Control::OpSentido | Control::OpActiva | Control::OpPasoLateral | Control::OpSobremetal | Control::OpPuentes
        )
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Boton {
    Generar,
    Cancelar,
    Nueva,
    Subir,
    Bajar,
    Borrar,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaProceso {
    /// Generar con `VentanaProceso::proceso`.
    Generar,
    Cancelar,
}

const ALTO_FILA: i32 = 42;
const ALTO_FILA_OP: i32 = 32;
const ANCHO_IZQ: i32 = 360;
/// Lugar del título "Setup" en la columna izquierda.
const ALTO_TITULO: i32 = 28;

/// Cuántos campos de texto lleva (sus tensores los da `main`).
pub const CAMPOS: usize = 11;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct VentanaProceso<'a> {
    pub proceso: Proceso,
    capas: ListaFija<InfoCapa, MAX_CAPAS>,
    biblioteca: Biblioteca,
    titulo: TextoFijo<120>,
    elegida: usize,
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    origen: Selector,
    cara: Selector,
    tipo: Selector,
    capa: Selector,
    herramienta: Selector,
    profundidad: Selector,
    sentido: Selector,
    activa: Selector,
    foco: Option<Control>,
    /// La lista de operaciones tiene el foco (flechas eligen).
    foco_lista: bool,
    error: TextoFijo<200>,
    pub teclado: Teclado,
    hover: Option<Boton>,
    area: Rect,
}

fn texto_q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(3, &mut b))
}

impl<'a> VentanaProceso<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        Self {
            proceso: Proceso::default(),
            capas: ListaFija::nueva(),
            biblioteca: Biblioteca::vacia(),
            titulo: TextoFijo::vacio(),
            elegida: 0,
            campos: Lineas::cargar_en(&DECLARADOS, tensores),
            origen: Selector::nuevo(ORIGEN_UI, 0),
            cara: Selector::nuevo(CARA_UI, 0),
            tipo: Selector::nuevo(TIPOS_UI, 0),
            capa: Selector::dinamico(1, 0),
            herramienta: Selector::dinamico(0, 0),
            profundidad: Selector::nuevo(PROF_UI, 0),
            sentido: Selector::nuevo(SENTIDO_UI, 0),
            activa: Selector::nuevo(ACTIVA_UI, 0),
            foco: None,
            foco_lista: true,
            error: TextoFijo::vacio(),
            teclado,
            hover: None,
            area: Rect::new(0, 0, 0, 0),
        }
    }

    /// Abre con una copia del proceso, las capas del dibujo y la biblioteca.
    pub fn abrir(&mut self, proceso: &Proceso, capas: &ListaFija<InfoCapa, MAX_CAPAS>, biblioteca: &Biblioteca, nombre_dibujo: &str) {
        self.proceso = *proceso;
        self.capas = *capas;
        self.biblioteca = *biblioteca;
        self.titulo = TextoFijo::de("Proceso de mecanizado · ");
        self.titulo.agregar(nombre_dibujo);
        self.elegida = 0;
        self.foco = None;
        self.foco_lista = true;
        self.capa.cantidad = capas.len() + 1;
        self.herramienta.cantidad = biblioteca.len();
        self.cargar_todo();
    }

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    fn op(&self) -> Option<&Operacion> {
        self.proceso.operacion(self.elegida)
    }

    fn cargar_todo(&mut self) {
        let m = self.proceso.material;
        let s = self.proceso.setup;
        self.campos.poner(0, m.nombre.como_str());
        self.campos.poner(1, texto_q(m.largo).como_str());
        self.campos.poner(2, texto_q(m.ancho).como_str());
        self.campos.poner(3, texto_q(m.espesor).como_str());
        self.campos.poner(4, texto_q(s.z_seguro).como_str());
        self.campos.poner(5, texto_q(s.sobrepasada).como_str());
        self.origen.indice = if s.origen == Origen::Centro { 1 } else { 0 };
        self.cara.indice = match (s.lateral, CANTOS.iter().position(|c| *c == s.cara)) {
            (true, Some(i)) => CARAS_MECANIZADO.len() + i,
            _ => CARAS_MECANIZADO.iter().position(|c| *c == s.cara).unwrap_or(0),
        };
        self.cargar_operacion();
    }

    fn cargar_operacion(&mut self) {
        self.error = TextoFijo::vacio();
        let Some(o) = self.op().copied() else {
            for i in 6..11 {
                self.campos.poner(i as u8, "");
            }
            return;
        };
        self.campos.poner(6, o.nombre.como_str());
        self.tipo.indice = TIPOS_OPERACION.iter().position(|t| *t == o.tipo).unwrap_or(0);
        self.capa.indice = if o.capa.esta_en_blanco() {
            0
        } else {
            self.capas.iter().position(|c| c.nombre.como_str().eq_ignore_ascii_case(o.capa.como_str())).map_or(0, |i| i + 1)
        };
        self.herramienta.indice = self.biblioteca.posicion(o.herramienta).unwrap_or(0);
        let (prof, valor) = match o.profundidad {
            Profundidad::Pasante => (0, self.proceso.material.espesor),
            Profundidad::Fija(d) => (1, d),
        };
        self.profundidad.indice = prof;
        self.campos.poner(7, texto_q(valor).como_str());
        self.sentido.indice = if o.sentido == Sentido::Concordante { 0 } else { 1 };
        self.activa.indice = if o.activa { 0 } else { 1 };
        self.campos.poner(8, texto_q(o.paso_lateral).como_str());
        self.campos.poner(9, texto_q(o.sobremetal).como_str());
        self.campos.poner(10, texto_q(Q64::de_entero(o.puentes as i64)).como_str());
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
            let v = leer_decimal(me.campos.campo((c.campo().unwrap_or(0)) as u8).texto().trim()).ok_or_else(|| mal(c))?;
            if v < Q64::CERO || (positiva && v == Q64::CERO) {
                return Err(mal(c));
            }
            Ok(v)
        };
        let mut tipo_cambio = None;
        let r: Result<(), TextoFijo<200>> = (|| {
            match c {
                Control::MatNombre => self.proceso.material.nombre = Nombre::nuevo(self.campos.campo(0).texto().trim()),
                Control::Largo => self.proceso.material.largo = medida(self, c, true)?,
                Control::Ancho => self.proceso.material.ancho = medida(self, c, true)?,
                Control::Espesor => self.proceso.material.espesor = medida(self, c, true)?,
                Control::Origen => self.proceso.setup.origen = if self.origen.indice == 1 { Origen::Centro } else { Origen::Esquina },
                Control::Cara => {
                    let i = self.cara.indice;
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
                    let valor_prof = if self.profundidad.indice == 1 { Some(medida(self, Control::OpProfValor, true)?) } else { None };
                    let (paso_lateral, sobremetal) = match c {
                        Control::OpPasoLateral => (Some(medida(self, c, false)?), None),
                        Control::OpSobremetal => (None, Some(medida(self, c, false)?)),
                        _ => (None, None),
                    };
                    let puentes = match c {
                        Control::OpPuentes => Some(self.campos.campo(10).texto().trim().parse::<u8>().ok().filter(|n| *n <= MAX_PUENTES).ok_or_else(|| {
                            let mut t = TextoFijo::vacio();
                            let _ = write!(t, "Puentes: un número entero de 0 a {MAX_PUENTES}.");
                            t
                        })?),
                        _ => None,
                    };
                    let nombre = Nombre::nuevo(self.campos.campo(6).texto().trim());
                    let tipo = TIPOS_OPERACION[self.tipo.indice.min(TIPOS_OPERACION.len() - 1)];
                    let capa = if self.capa.indice == 0 { Nombre::VACIO } else { self.capas.iter().nth(self.capa.indice - 1).map_or(Nombre::VACIO, |c| c.nombre) };
                    let t = self.biblioteca.en(self.herramienta.indice).map(|f| f.numero_t);
                    let (sentido, activa) = (if self.sentido.indice == 0 { Sentido::Concordante } else { Sentido::Convencional }, self.activa.indice == 0);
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
                        Control::OpCapa => o.capa = capa,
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
            self.campos.poner(10, texto_q(Q64::de_entero(n as i64)).como_str());
        }
    }

    fn visible(&self, c: Control) -> bool {
        match c {
            Control::OpProfValor => self.profundidad.indice == 1 && self.op().is_some(),
            Control::OpPasoLateral | Control::OpSobremetal => false,
            Control::OpPuentes => self.op().is_some_and(|o| matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior)),
            c if c.es_de_operacion() => self.op().is_some(),
            _ => true,
        }
    }

    fn mover_foco(&mut self, d: isize) {
        let visibles: [Option<Control>; CONTROLES.len()] = core::array::from_fn(|i| Some(CONTROLES[i]).filter(|c| self.visible(*c)));
        let lista = visibles.iter().flatten();
        let n = lista.clone().count() as isize;
        let i = self.foco.and_then(|f| lista.clone().position(|c| *c == f)).map_or(if d > 0 { -1 } else { n }, |i| i as isize);
        let j = i + d;
        self.foco = if j < 0 || j >= n { None } else { lista.clone().nth(j as usize).copied() };
        self.foco_lista = self.foco.is_none();
        self.marcar_foco();
    }

    fn marcar_foco(&mut self) {
        self.campos.enfocar(self.foco.and_then(|f| f.campo()).map(|i| i as u8));
        let f = self.foco;
        self.origen.foco = f == Some(Control::Origen);
        self.cara.foco = f == Some(Control::Cara);
        self.tipo.foco = f == Some(Control::OpTipo);
        self.capa.foco = f == Some(Control::OpCapa);
        self.herramienta.foco = f == Some(Control::OpHerramienta);
        self.profundidad.foco = f == Some(Control::OpProfundidad);
        self.sentido.foco = f == Some(Control::OpSentido);
        self.activa.foco = f == Some(Control::OpActiva);
    }

    fn selector(&mut self, c: Control) -> Option<&mut Selector> {
        match c {
            Control::Origen => Some(&mut self.origen),
            Control::Cara => Some(&mut self.cara),
            Control::OpTipo => Some(&mut self.tipo),
            Control::OpCapa => Some(&mut self.capa),
            Control::OpHerramienta => Some(&mut self.herramienta),
            Control::OpProfundidad => Some(&mut self.profundidad),
            Control::OpSentido => Some(&mut self.sentido),
            Control::OpActiva => Some(&mut self.activa),
            _ => None,
        }
    }

    // ── Geometría ────────────────────────────────────────────────────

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
        Rect::new(x, a.y + 84, (a.right() as i32 - x - 12).max(0) as u32, (ALTO_FILA_OP * 5) as u32)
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

    fn boton_en(&self, p: Point2D) -> Option<Boton> {
        [Boton::Generar, Boton::Cancelar, Boton::Nueva, Boton::Subir, Boton::Bajar, Boton::Borrar].into_iter().find(|&b| self.rect_boton(b).contains(p))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaProceso>) {
        self.area = area;
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let c = h != self.hover;
                self.hover = h;
                (c, None)
            }
            Evento::MouseClick(p) => {
                if let Some(b) = self.boton_en(p) {
                    return (true, self.boton(b));
                }
                let lista = self.rect_lista();
                if lista.contains(p) {
                    let i = ((p.y - lista.y) / ALTO_FILA_OP) as usize;
                    if i < self.proceso.operaciones.len() {
                        self.elegida = i;
                        self.cargar_operacion();
                    }
                    self.foco = None;
                    self.foco_lista = true;
                    self.marcar_foco();
                    return (true, None);
                }
                let tocado = CONTROLES.into_iter().find(|&c| self.visible(c) && self.rect_control(c).contains(p));
                self.foco = tocado;
                self.foco_lista = false;
                self.marcar_foco();
                if let Some(c) = tocado {
                    let r = self.rect_control(c);
                    if self.selector(c).is_some_and(|s| s.procesar(ev, r)) {
                        self.aplicar(c);
                    }
                }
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
                    codigo::ESC => return (true, Some(RespuestaProceso::Cancelar)),
                    codigo::TAB => {
                        self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                        return (true, None);
                    }
                    codigo::ENTER | codigo::KP_ENTER if self.foco.is_some() => {
                        self.mover_foco(1);
                        return (true, None);
                    }
                    _ => {}
                }
                if k == 67 {
                    // F9
                    return (true, self.boton(Boton::Generar));
                }
                match self.foco {
                    None => {
                        let n = self.proceso.operaciones.len();
                        if self.foco_lista && n > 0 && (k == codigo::ARRIBA || k == codigo::ABAJO) {
                            self.elegida = if k == codigo::ABAJO { (self.elegida + 1).min(n - 1) } else { self.elegida.saturating_sub(1) };
                            self.cargar_operacion();
                            return (true, None);
                        }
                        (false, None)
                    }
                    Some(c) => {
                        let cambio = match c.campo() {
                            Some(i) => {
                                let t = self.teclado;
                                self.campos.tecla(i as u8, k, &t)
                            }
                            None => {
                                let r = self.rect_control(c);
                                self.selector(c).is_some_and(|s| s.procesar(ev, r))
                            }
                        };
                        if cambio {
                            self.aplicar(c);
                        }
                        (true, None)
                    }
                }
            }
            _ => (false, None),
        }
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
                    self.foco = Some(Control::OpTipo);
                    self.foco_lista = false;
                    self.marcar_foco();
                } else {
                    self.error = TextoFijo::de("No entran más operaciones.");
                }
            }
            Boton::Subir | Boton::Bajar => {
                if let Some(j) = self.proceso.mover_operacion(self.elegida, if b == Boton::Subir { -1 } else { 1 }) {
                    self.elegida = j;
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

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = area;
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);
        let w = ancho_texto_con(self.titulo.como_str(), &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + (area.w as i32 - w) / 2, area.y + 14, self.titulo.como_str(), &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());

        let boton = |b: Boton, t: &str, sugerido: bool, hab: bool| {
            let r = self.rect_boton(b);
            let fondo = match (sugerido, self.hover == Some(b) && hab) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let tw = ancho_texto_con(t, &Fuente::NORMAL) as i32;
            let color = if !hab { p.texto_tenue } else if sugerido { p.sobre_acento } else { p.texto };
            dibujar_texto_con(s, r.x + (r.w as i32 - tw) / 2, r.y + 7, t, &Fuente::NORMAL, color);
        };
        let hay = self.op().is_some();
        boton(Boton::Cancelar, "Cancelar", false, true);
        boton(Boton::Generar, "Generar G-code", true, self.error.esta_vacio());
        boton(Boton::Nueva, "Nueva", false, true);
        boton(Boton::Subir, "Subir", false, hay);
        boton(Boton::Bajar, "Bajar", false, hay);
        boton(Boton::Borrar, "Borrar", false, hay);

        // Títulos de sección.
        dibujar_texto_con(s, area.x + 12, area.y + 58, "Material", &Fuente::NEGRITA, p.texto);
        dibujar_texto_con(s, area.x + 12, area.y + 84 + 4 * ALTO_FILA + 4, "Setup", &Fuente::NEGRITA, p.texto);
        let lista = self.rect_lista();
        dibujar_texto_con(s, lista.x, area.y + 58, "Operaciones (en orden)", &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x + ANCHO_IZQ + 12, area.y + 56, 1, area.h.saturating_sub(100)), p.borde());

        // Lista de operaciones.
        s.fill_rounded_rect(lista, 8, p.vista);
        if self.foco_lista {
            s.stroke_rounded_rect(lista, 8, 2, mezclar(p.acento, p.vista, 200));
        }
        let sl = s.con_recorte(lista);
        for (i, o) in self.proceso.operaciones.iter().enumerate() {
            let y = lista.y + i as i32 * ALTO_FILA_OP;
            let r = Rect::new(lista.x + 4, y + 2, lista.w - 8, (ALTO_FILA_OP - 4) as u32);
            if i == self.elegida {
                sl.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            }
            let color = if o.activa { p.texto } else { p.texto_tenue };
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            let _ = write!(t, "{}. {}", i + 1, o.nombre.como_str());
            if !o.activa {
                t.agregar("  (no se incluye)");
            }
            dibujar_texto_con(&sl, r.x + 8, y + 7, t.como_str(), &Fuente::NORMAL, color);
            let mut d: TextoFijo<80> = TextoFijo::vacio();
            let _ = write!(d, "T{}", o.herramienta);
            if let Some(f) = self.biblioteca.buscar(o.herramienta) {
                let mut b = [0u8; 48];
                let _ = write!(d, " Ø{}", f.herramienta.diametro.escribir_corto(2, &mut b));
            } else {
                d.agregar(" (no existe)");
            }
            let wd = ancho_texto_con(d.como_str(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(&sl, r.right() as i32 - wd - 10, y + 9, d.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
        if self.proceso.operaciones.esta_vacia() {
            dibujar_texto_con(&sl, lista.x + 12, lista.y + 10, "Sin operaciones: tocá \"Nueva\".", &Fuente::NORMAL, p.texto_tenue);
        }

        // Controles.
        for c in CONTROLES {
            if !self.visible(c) {
                continue;
            }
            let r = self.rect_control(c);
            let x_etiqueta = if c.es_de_operacion() { r.x - 110 } else { r.x - 150 };
            dibujar_texto_con(s, x_etiqueta, r.y + 7, c.etiqueta(), &Fuente::PEQUENA, p.texto_tenue);
            match c.campo() {
                Some(i) => self.campos.dibujar_en(s, p, i as u8, r, ""),
                None => match c {
                    Control::OpCapa => {
                        let t = if self.capa.indice == 0 {
                            TextoFijo::<64>::de("Todas las capas")
                        } else {
                            self.capas.iter().nth(self.capa.indice - 1).map_or(TextoFijo::vacio(), |c| {
                                let mut t: TextoFijo<64> = TextoFijo::de(if c.nombre.esta_en_blanco() { "(sin nombre)" } else { c.nombre.como_str() });
                                let _ = write!(t, " · {}", c.figuras + c.puntos);
                                t
                            })
                        };
                        self.capa.dibujar_con(s, p, r, t.como_str());
                    }
                    Control::OpHerramienta => {
                        let mut t: TextoFijo<64> = TextoFijo::vacio();
                        match self.op().and_then(|o| self.biblioteca.buscar(o.herramienta)) {
                            Some(f) => {
                                let _ = write!(t, "T{} {}", f.numero_t, f.herramienta.nombre.como_str());
                            }
                            None => {
                                let _ = write!(t, "T{} (no existe)", self.op().map_or(0, |o| o.herramienta));
                            }
                        }
                        self.herramienta.dibujar_con(s, p, r, t.como_str());
                    }
                    _ => {
                        if let Some(sel) = match c {
                            Control::Origen => Some(&self.origen),
                            Control::Cara => Some(&self.cara),
                            Control::OpTipo => Some(&self.tipo),
                            Control::OpProfundidad => Some(&self.profundidad),
                            Control::OpSentido => Some(&self.sentido),
                            Control::OpActiva => Some(&self.activa),
                            _ => None,
                        } {
                            sel.dibujar(s, p, r);
                        }
                    }
                },
            }
        }
        // Pie: error, o la profundidad real de la operación elegida.
        let y = area.bottom() as i32 - 36;
        let x = area.x + 12;
        if self.error.esta_vacio() {
            let mut t: TextoFijo<200> = TextoFijo::vacio();
            if let Some(o) = self.op() {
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
            }
            dibujar_texto_con(s, x, y, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        } else {
            Icono::Advertencia.dibujar(s, x, y - 2, 18, p.destructivo);
            dibujar_texto_con(s, x + 24, y, self.error.como_str(), &Fuente::PEQUENA, p.destructivo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cam_biblioteca::proceso::{InfoCapa, MAX_CAPAS};
    use componentes::teclado::Distribucion;

    const AREA: Rect = Rect::new(20, 20, 1100, 680);

    fn ventana() -> VentanaProceso<'static> {
        extern crate std;
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut capas: ListaFija<InfoCapa, MAX_CAPAS> = ListaFija::nueva();
        for (n, f) in [("CORTE", 1), ("AGUJEROS", 3)] {
            let _ = capas.agregar(InfoCapa { nombre: Nombre::nuevo(n), figuras: f, circulos: 0, puntos: 0 });
        }
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::default();
        let _ = pr.operaciones.agregar(Operacion::nueva(TipoOperacion::Perforado, Nombre::nuevo("AGUJEROS"), 4));
        let _ = pr.operaciones.agregar(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("CORTE"), 1));
        let mut v = VentanaProceso::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.abrir(&pr, &capas, &b, "pieza.dxf");
        v.area = AREA;
        v
    }

    fn enfocar(v: &mut VentanaProceso, c: Control) {
        v.foco = Some(c);
        v.foco_lista = false;
        v.marcar_foco();
    }

    fn teclas(v: &mut VentanaProceso, ks: &[u32]) {
        for &k in ks {
            v.procesar(&Evento::TeclaPresionada(k), AREA);
            v.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    #[test]
    fn carga_la_operacion_elegida() {
        let v = ventana();
        assert_eq!(v.capa.indice, 2, "AGUJEROS es la segunda capa (+1 por \"Todas\")");
        assert_eq!(v.herramienta.indice, 3, "T4 es la cuarta de la biblioteca");
        assert_eq!(v.tipo.indice, 0);
    }

    #[test]
    fn cada_control_cambia_solo_lo_suyo() {
        let mut v = ventana();
        // Capa que ya no está en el dibujo: cambiar el sentido no la toca.
        v.proceso.operacion_mut(0).unwrap().capa = Nombre::nuevo("VIEJA");
        v.cargar_operacion();
        enfocar(&mut v, Control::OpSentido);
        teclas(&mut v, &[codigo::DERECHA]);
        let o = v.op().unwrap();
        assert_eq!((o.sentido, o.capa.como_str()), (Sentido::Convencional, "VIEJA"));
        // Herramienta siguiente.
        enfocar(&mut v, Control::OpHerramienta);
        teclas(&mut v, &[codigo::DERECHA]);
        assert_eq!(v.op().unwrap().herramienta, 5);
        // Profundidad fija de 2,5.
        enfocar(&mut v, Control::OpProfundidad);
        teclas(&mut v, &[codigo::DERECHA]);
        enfocar(&mut v, Control::OpProfValor);
        v.campos.poner(7, "");
        teclas(&mut v, &[3, 51, 6]); // "2,5"
        assert_eq!(v.op().unwrap().profundidad, Profundidad::Fija(Q64::de_fraccion(5, 2)));
    }

    #[test]
    fn material_valida_y_bloquea_generar() {
        let mut v = ventana();
        enfocar(&mut v, Control::Espesor);
        v.campos.poner(3, "");
        teclas(&mut v, &[11]); // "0"
        assert!(v.error().contains("Espesor"), "{}", v.error());
        assert_eq!(v.boton(Boton::Generar), None);
        teclas(&mut v, &[codigo::RETROCESO, 3, 6]); // "25"
        assert_eq!(v.proceso.material.espesor, Q64::de_entero(25));
        assert_eq!(v.boton(Boton::Generar), Some(RespuestaProceso::Generar));
    }

    #[test]
    fn lista_ordenar_y_dibujar() {
        let mut v = ventana();
        v.boton(Boton::Bajar);
        assert_eq!(v.elegida, 1);
        assert_eq!(v.proceso.operacion(1).unwrap().tipo, TipoOperacion::Perforado);
        v.boton(Boton::Nueva);
        assert_eq!(v.proceso.operaciones.len(), 3);
        assert_eq!(v.foco, Some(Control::OpTipo));
        v.boton(Boton::Borrar);
        assert_eq!(v.proceso.operaciones.len(), 2);
        extern crate std;
        let (w, h) = (1200u32, 760u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        v.dibujar(&s, &Paleta::oscura(), AREA);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaProceso::Cancelar));
    }
}
