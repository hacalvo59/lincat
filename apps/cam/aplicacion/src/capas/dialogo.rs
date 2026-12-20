//! **La ventana «Capas del proceso»**: edita una COPIA de la lista de capas
//! (`cam_biblioteca::capas::ListaCapas`). Una fila por capa del proceso, en el orden del proceso:
//! la capa del dibujo, la operación, la profundidad y, si el taller la asigna, la herramienta del
//! setup y su compensación. A la izquierda, el bloque, la cara, el cambio de herramienta y cuánto
//! pasa lo pasante. «Generar» la devuelve a la app; «Cancelar» la descarta. Cada control cambia
//! solo su dato. Solo pantalla: el modelo y sus reglas están en la biblioteca.

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca};
use cam_biblioteca::capas::{Cambio, Compensa, FilaCapa, ListaCapas, Operacion};
use cam_biblioteca::lista::ListaFija;
use cam_biblioteca::proceso::{InfoCapa, MAX_CAPAS};
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::selector::Selector;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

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
    fn etiqueta(self) -> &'static str {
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

    /// El campo de texto del control, si es uno.
    fn campo(self) -> Option<usize> {
        match self {
            Control::Largo => Some(0),
            Control::Ancho => Some(1),
            Control::Espesor => Some(2),
            Control::Sobrepasada => Some(3),
            Control::ProfValor => Some(4),
            _ => None,
        }
    }

    fn de_fila(self) -> bool {
        matches!(self, Control::Capa | Control::Operacion | Control::Profundidad | Control::ProfValor | Control::Herramienta | Control::Compensa)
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaCapas {
    /// Generar con `VentanaCapas::lista`.
    Generar,
    Cancelar,
}

const ALTO_FILA: i32 = 42;
const ALTO_FILA_CAPA: i32 = 30;
const FILAS_VISIBLES: i32 = 7;
const ANCHO_IZQ: i32 = 340;

/// Cuántos campos de texto lleva (sus tensores los da `main`).
pub const CAMPOS: usize = 5;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct VentanaCapas<'a> {
    pub lista: ListaCapas,
    capas: ListaFija<InfoCapa, MAX_CAPAS>,
    biblioteca: Biblioteca,
    titulo: TextoFijo<120>,
    elegida: usize,
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    cara: Selector,
    cambio: Selector,
    capa: Selector,
    operacion: Selector,
    profundidad: Selector,
    herramienta: Selector,
    compensa: Selector,
    foco: Option<Control>,
    error: TextoFijo<200>,
    pub teclado: Teclado,
    hover: Option<Boton>,
    area: Rect,
}

fn texto_q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(3, &mut b))
}

impl<'a> VentanaCapas<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        Self {
            lista: ListaCapas::nueva([Q64::de_entero(600), Q64::de_entero(400), Q64::de_entero(18)]),
            capas: ListaFija::nueva(),
            biblioteca: Biblioteca::vacia(),
            titulo: TextoFijo::vacio(),
            elegida: 0,
            campos: Lineas::cargar_en(&DECLARADOS, tensores),
            cara: Selector::nuevo(CARA_UI, 5),
            cambio: Selector::nuevo(CAMBIO_UI, 0),
            capa: Selector::dinamico(0, 0),
            operacion: Selector::nuevo(OPERACION_UI, 0),
            profundidad: Selector::nuevo(PROF_UI, 0),
            herramienta: Selector::dinamico(1, 0),
            compensa: Selector::nuevo(COMPENSA_UI, 0),
            foco: None,
            error: TextoFijo::vacio(),
            teclado,
            hover: None,
            area: Rect::new(0, 0, 0, 0),
        }
    }

    /// Abre con una copia de la lista, las capas del dibujo y la biblioteca del taller.
    pub fn abrir(&mut self, lista: &ListaCapas, capas: &ListaFija<InfoCapa, MAX_CAPAS>, biblioteca: &Biblioteca, nombre_dibujo: &str) {
        self.lista = *lista;
        self.capas = *capas;
        self.biblioteca = *biblioteca;
        self.titulo = TextoFijo::de("Capas del proceso · ");
        self.titulo.agregar(nombre_dibujo);
        self.elegida = 0;
        self.foco = None;
        self.capa.cantidad = capas.len();
        self.herramienta.cantidad = biblioteca.len() + 1;
        self.cargar_todo();
    }

    fn fila(&self) -> Option<&FilaCapa> {
        self.lista.filas().get(self.elegida)
    }

    fn cargar_todo(&mut self) {
        let l = self.lista;
        for i in 0..3 {
            self.campos.poner(i as u8, texto_q(l.lados[i]).como_str());
        }
        self.campos.poner(3, texto_q(l.sobrepasada).como_str());
        self.cara.indice = (l.cara as usize).min(5);
        self.cambio.indice = if l.cambio == Cambio::Manual { 1 } else { 0 };
        self.cargar_fila();
    }

    fn cargar_fila(&mut self) {
        self.error = TextoFijo::vacio();
        let Some(f) = self.fila().copied() else {
            self.campos.poner(4, "");
            return;
        };
        self.capa.indice = self.capas.iter().position(|c| c.nombre.como_str().eq_ignore_ascii_case(f.capa.como_str())).unwrap_or(0);
        self.operacion.indice = Operacion::TODAS.iter().position(|o| *o == f.operacion).unwrap_or(0);
        self.profundidad.indice = if f.pasante { 0 } else { 1 };
        self.campos.poner(4, texto_q(if f.pasante { self.lista.profundidad(&f) } else { f.prof }).como_str());
        self.herramienta.indice = if f.herramienta == 0 { 0 } else { self.biblioteca.posicion(f.herramienta as u32).map_or(0, |i| i + 1) };
        self.compensa.indice = Compensa::TODAS.iter().position(|c| *c == f.compensa).unwrap_or(0);
    }

    /// Aplica UN control a su dato.
    fn aplicar(&mut self, c: Control) {
        self.error = TextoFijo::vacio();
        let medida = |me: &Self, c: Control, positiva: bool| -> Result<Q64, TextoFijo<200>> {
            let v = leer_decimal(me.campos.campo((c.campo().unwrap_or(0)) as u8).texto().trim()).filter(|v| *v > Q64::CERO || (!positiva && *v == Q64::CERO));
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
                Control::Cara => self.lista.cara = self.cara.indice.min(5) as u8,
                Control::Cambio => self.lista.cambio = if self.cambio.indice == 1 { Cambio::Manual } else { Cambio::Automatico },
                _ => {
                    let valor = if c == Control::ProfValor { Some(medida(self, c, true)?) } else { None };
                    let capa = self.capas.iter().nth(self.capa.indice).map(|k| k.nombre);
                    let operacion = Operacion::TODAS[self.operacion.indice.min(3)];
                    let herramienta = if self.herramienta.indice == 0 { 0 } else { self.biblioteca.en(self.herramienta.indice - 1).map_or(0, |f| f.numero_t.min(u16::MAX as u32) as u16) };
                    let compensa = Compensa::TODAS[self.compensa.indice.min(2)];
                    let pasante = self.profundidad.indice == 0;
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
                        Control::Herramienta => f.herramienta = herramienta,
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
        // Al pasar de pasante a fija, la medida que se ve es la que queda.
        if c == Control::Profundidad {
            if let Some(f) = self.lista.fila_mut(self.elegida) {
                if !f.pasante && f.prof == Q64::CERO {
                    f.prof = Q64::de_entero(3);
                }
            }
            self.cargar_fila();
        }
    }

    fn visible(&self, c: Control) -> bool {
        match self.fila() {
            None => !c.de_fila(),
            Some(f) => match c {
                Control::ProfValor => !f.pasante,
                // La compensación, solo en los contornos con herramienta del setup.
                Control::Compensa => f.operacion == Operacion::Contorno && f.herramienta != 0,
                _ => true,
            },
        }
    }

    fn mover_foco(&mut self, d: isize) {
        let visibles: [Option<Control>; CONTROLES.len()] = core::array::from_fn(|i| Some(CONTROLES[i]).filter(|c| self.visible(*c)));
        let lista = visibles.iter().flatten();
        let n = lista.clone().count() as isize;
        let i = self.foco.and_then(|f| lista.clone().position(|c| *c == f)).map_or(if d > 0 { -1 } else { n }, |i| i as isize);
        let j = i + d;
        self.foco = if j < 0 || j >= n { None } else { lista.clone().nth(j as usize).copied() };
        self.marcar_foco();
    }

    fn marcar_foco(&mut self) {
        self.campos.enfocar(self.foco.and_then(|f| f.campo()).map(|i| i as u8));
        let f = self.foco;
        self.cara.foco = f == Some(Control::Cara);
        self.cambio.foco = f == Some(Control::Cambio);
        self.capa.foco = f == Some(Control::Capa);
        self.operacion.foco = f == Some(Control::Operacion);
        self.profundidad.foco = f == Some(Control::Profundidad);
        self.herramienta.foco = f == Some(Control::Herramienta);
        self.compensa.foco = f == Some(Control::Compensa);
    }

    fn selector(&mut self, c: Control) -> Option<&mut Selector> {
        match c {
            Control::Cara => Some(&mut self.cara),
            Control::Cambio => Some(&mut self.cambio),
            Control::Capa => Some(&mut self.capa),
            Control::Operacion => Some(&mut self.operacion),
            Control::Profundidad => Some(&mut self.profundidad),
            Control::Herramienta => Some(&mut self.herramienta),
            Control::Compensa => Some(&mut self.compensa),
            _ => None,
        }
    }

    // ── Geometría ────────────────────────────────────────────────────

    fn rect_lista(&self) -> Rect {
        let a = self.area;
        let x = a.x + ANCHO_IZQ + 24;
        Rect::new(x, a.y + 84, (a.right() as i32 - x - 12).max(0) as u32, (ALTO_FILA_CAPA * FILAS_VISIBLES) as u32)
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

    fn boton_en(&self, p: Point2D) -> Option<Boton> {
        [Boton::Generar, Boton::Cancelar, Boton::Nueva, Boton::Subir, Boton::Bajar, Boton::Quitar].into_iter().find(|&b| self.rect_boton(b).contains(p))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaCapas>) {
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
                    let i = ((p.y - lista.y) / ALTO_FILA_CAPA) as usize;
                    if i < self.lista.filas().len() {
                        self.elegida = i;
                        self.cargar_fila();
                    }
                    self.foco = None;
                    self.marcar_foco();
                    return (true, None);
                }
                let tocado = CONTROLES.into_iter().find(|&c| self.visible(c) && self.rect_control(c).contains(p));
                self.foco = tocado;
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
                    codigo::ESC => return (true, Some(RespuestaCapas::Cancelar)),
                    codigo::TAB => {
                        self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                        return (true, None);
                    }
                    codigo::ENTER | codigo::KP_ENTER if self.foco.is_some() => {
                        self.mover_foco(1);
                        return (true, None);
                    }
                    67 => return (true, self.boton(Boton::Generar)), // F9
                    _ => {}
                }
                match self.foco {
                    None => {
                        let n = self.lista.filas().len();
                        if n > 0 && (k == codigo::ARRIBA || k == codigo::ABAJO) {
                            self.elegida = if k == codigo::ABAJO { (self.elegida + 1).min(n - 1) } else { self.elegida.saturating_sub(1) };
                            self.cargar_fila();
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
                        self.foco = Some(Control::Capa);
                        self.marcar_foco();
                    }
                    Err(_) => self.error = TextoFijo::de("No entran más capas."),
                }
            }
            Boton::Subir | Boton::Bajar => {
                if let Some(j) = self.lista.mover(self.elegida, b == Boton::Subir) {
                    self.elegida = j;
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

    /// El texto de la herramienta de una fila.
    fn texto_herramienta(&self, t: u16) -> TextoFijo<64> {
        let mut x: TextoFijo<64> = TextoFijo::vacio();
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
        let hay = self.fila().is_some();
        boton(Boton::Cancelar, "Cancelar", false, true);
        boton(Boton::Generar, "Generar desde los cubos", true, self.error.esta_vacio() && !self.lista.esta_vacia());
        boton(Boton::Nueva, "Nueva", false, true);
        boton(Boton::Subir, "Subir", false, hay);
        boton(Boton::Bajar, "Bajar", false, hay);
        boton(Boton::Quitar, "Quitar", false, hay);

        dibujar_texto_con(s, area.x + 12, area.y + 58, "Bloque y máquina", &Fuente::NEGRITA, p.texto);
        let lista = self.rect_lista();
        dibujar_texto_con(s, lista.x, area.y + 58, "Capas, en el orden del proceso", &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x + ANCHO_IZQ + 12, area.y + 56, 1, area.h.saturating_sub(100)), p.borde());

        // La lista.
        s.fill_rounded_rect(lista, 8, p.vista);
        if self.foco.is_none() {
            s.stroke_rounded_rect(lista, 8, 2, mezclar(p.acento, p.vista, 200));
        }
        let sl = s.con_recorte(lista);
        let desde = (self.elegida as i32 - FILAS_VISIBLES + 1).max(0) as usize;
        for (k, f) in self.lista.filas().iter().enumerate().skip(desde).take(FILAS_VISIBLES as usize) {
            let y = lista.y + (k - desde) as i32 * ALTO_FILA_CAPA;
            let r = Rect::new(lista.x + 4, y + 2, lista.w - 8, (ALTO_FILA_CAPA - 4) as u32);
            if k == self.elegida {
                sl.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            }
            let en_dibujo = self.capas.iter().any(|c| c.nombre.como_str().eq_ignore_ascii_case(f.capa.como_str()));
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let mut b = [0u8; 48];
            let _ = write!(t, "{}. {} · {} ", k + 1, if f.capa.como_str().is_empty() { "(sin capa)" } else { f.capa.como_str() }, f.operacion.nombre());
            if f.pasante {
                t.agregar("pasante");
            } else {
                let _ = write!(t, "a {} mm", f.prof.escribir_corto(2, &mut b));
            }
            if !en_dibujo {
                t.agregar("  (la capa no está en el dibujo)");
            }
            dibujar_texto_con(&sl, r.x + 8, y + 6, t.como_str(), &Fuente::NORMAL, if en_dibujo { p.texto } else { p.texto_tenue });
            let d = if f.herramienta == 0 { TextoFijo::<64>::de("el operador") } else { self.texto_herramienta(f.herramienta) };
            let wd = ancho_texto_con(d.como_str(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(&sl, r.right() as i32 - wd - 10, y + 8, d.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
        if self.lista.esta_vacia() {
            dibujar_texto_con(&sl, lista.x + 12, lista.y + 10, "Sin capas: tocá \"Nueva\".", &Fuente::NORMAL, p.texto_tenue);
        }

        // Los controles.
        for c in CONTROLES {
            if !self.visible(c) {
                continue;
            }
            let r = self.rect_control(c);
            let x_etiqueta = if c == Control::ProfValor { r.x - 34 } else if c.de_fila() { r.x - 110 } else { r.x - 140 };
            dibujar_texto_con(s, x_etiqueta, r.y + 7, c.etiqueta(), &Fuente::PEQUENA, p.texto_tenue);
            match c.campo() {
                Some(i) => self.campos.dibujar_en(s, p, i as u8, r, ""),
                None => match c {
                    Control::Capa => {
                        let f = self.fila().map_or(cam_biblioteca::nombre::Nombre::VACIO, |f| f.capa);
                        let mut t: TextoFijo<80> = TextoFijo::vacio();
                        match self.capas.iter().nth(self.capa.indice) {
                            Some(k) if k.nombre.como_str().eq_ignore_ascii_case(f.como_str()) => {
                                let _ = write!(t, "{} · {} figuras", k.nombre.como_str(), k.figuras + k.puntos);
                            }
                            _ => {
                                let _ = write!(t, "{} (no está en el dibujo)", f.como_str());
                            }
                        }
                        self.capa.dibujar_con(s, p, r, t.como_str());
                    }
                    Control::Herramienta => {
                        let t = self.texto_herramienta(self.fila().map_or(0, |f| f.herramienta));
                        self.herramienta.dibujar_con(s, p, r, t.como_str());
                    }
                    _ => {
                        if let Some(sel) = match c {
                            Control::Cara => Some(&self.cara),
                            Control::Cambio => Some(&self.cambio),
                            Control::Operacion => Some(&self.operacion),
                            Control::Profundidad => Some(&self.profundidad),
                            Control::Compensa => Some(&self.compensa),
                            _ => None,
                        } {
                            sel.dibujar(s, p, r);
                        }
                    }
                },
            }
        }
        // El pie: el error, o qué hace la capa elegida.
        let y = area.bottom() as i32 - 36;
        let x = area.x + 12;
        if self.error.esta_vacio() {
            let mut t: TextoFijo<200> = TextoFijo::vacio();
            if let Some(f) = self.fila() {
                let mut b = [0u8; 48];
                let _ = write!(t, "{} a {} mm. ", OPERACION_UI[self.operacion.indice.min(3)], self.lista.profundidad(f).escribir_corto(2, &mut b));
                t.agregar(match (f.herramienta, f.operacion) {
                    (0, _) => "La herramienta, el lado y el avance los pone el operador en el CNC.",
                    (_, Operacion::Vaciado) => "Con la herramienta del setup: las pasadas, con su ficha.",
                    _ => "Con la herramienta del setup: el operador la deja o la cambia.",
                });
                t.agregar(" F9 genera.");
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
    use cam_biblioteca::nombre::Nombre;
    use componentes::teclado::Distribucion;

    const AREA: Rect = Rect::new(20, 20, 1100, 680);

    fn ventana() -> VentanaCapas<'static> {
        extern crate std;
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut capas: ListaFija<InfoCapa, MAX_CAPAS> = ListaFija::nueva();
        for (n, f, pu) in [("MARCO", 8, 0), ("AGUJEROS", 0, 3)] {
            let _ = capas.agregar(InfoCapa { nombre: Nombre::nuevo(n), figuras: f, circulos: 0, puntos: pu });
        }
        let mut l = ListaCapas::nueva([Q64::de_entero(400), Q64::de_entero(300), Q64::de_entero(18)]);
        l.proponer(capas.iter().map(|c| (c.nombre, c.figuras as usize, c.puntos as usize))).unwrap();
        let mut v = VentanaCapas::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.abrir(&l, &capas, &Biblioteca::de_fabrica(), "pieza.dxf");
        v.area = AREA;
        v
    }

    fn enfocar(v: &mut VentanaCapas, c: Control) {
        v.foco = Some(c);
        v.marcar_foco();
    }

    fn teclas(v: &mut VentanaCapas, ks: &[u32]) {
        for &k in ks {
            v.procesar(&Evento::TeclaPresionada(k), AREA);
            v.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    #[test]
    fn cada_control_cambia_solo_lo_suyo() {
        let mut v = ventana();
        assert_eq!(v.lista.filas().len(), 2);
        // El marco: vaciado, fijo a 2,5 mm, con la T2 (la segunda de la biblioteca).
        enfocar(&mut v, Control::Operacion);
        teclas(&mut v, &[codigo::DERECHA]);
        assert_eq!(v.fila().unwrap().operacion, Operacion::Vaciado);
        enfocar(&mut v, Control::Profundidad);
        teclas(&mut v, &[codigo::DERECHA]);
        assert!(!v.fila().unwrap().pasante && v.visible(Control::ProfValor));
        enfocar(&mut v, Control::ProfValor);
        v.campos.poner(4, "");
        teclas(&mut v, &[3, 51, 6]); // "2,5"
        assert_eq!(v.fila().unwrap().prof, Q64::de_fraccion(5, 2));
        assert!(!v.visible(Control::Compensa), "sin herramienta, sin compensación");
        enfocar(&mut v, Control::Herramienta);
        teclas(&mut v, &[codigo::DERECHA, codigo::DERECHA]);
        assert_eq!(v.fila().unwrap().herramienta, 2);
        assert_eq!(v.fila().unwrap().capa.como_str(), "MARCO", "la capa no se tocó");
        // Una medida que no vale bloquea generar.
        enfocar(&mut v, Control::Espesor);
        v.campos.poner(2, "");
        teclas(&mut v, &[11]); // "0"
        assert!(v.error.como_str().contains("Espesor"), "{}", v.error.como_str());
        assert_eq!(v.boton(Boton::Generar), None);
        teclas(&mut v, &[codigo::RETROCESO, 3, 6]); // "25"
        assert_eq!(v.lista.lados[2], Q64::de_entero(25));
        assert_eq!(v.boton(Boton::Generar), Some(RespuestaCapas::Generar));
    }

    #[test]
    fn la_compensacion_solo_en_contornos_con_herramienta() {
        let mut v = ventana();
        assert!(!v.visible(Control::Compensa));
        enfocar(&mut v, Control::Herramienta);
        teclas(&mut v, &[codigo::DERECHA]);
        assert!(v.visible(Control::Compensa));
        enfocar(&mut v, Control::Compensa);
        teclas(&mut v, &[codigo::DERECHA]);
        assert_eq!(v.fila().unwrap().compensa, Compensa::Izquierda);
    }

    #[test]
    fn ordenar_agregar_quitar_y_dibujar() {
        let mut v = ventana();
        v.boton(Boton::Bajar);
        assert_eq!((v.elegida, v.lista.filas()[1].capa.como_str()), (1, "MARCO"));
        v.boton(Boton::Nueva);
        assert_eq!((v.lista.filas().len(), v.foco), (3, Some(Control::Capa)));
        teclas(&mut v, &[codigo::DERECHA]);
        assert_eq!(v.lista.filas()[2].capa.como_str(), "AGUJEROS");
        v.boton(Boton::Quitar);
        v.boton(Boton::Quitar);
        v.boton(Boton::Quitar);
        assert!(v.lista.esta_vacia());
        assert_eq!(v.boton(Boton::Generar), None, "sin capas no genera");
        extern crate std;
        let (w, h) = (1200u32, 760u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        v.dibujar(&s, &Paleta::oscura(), AREA);
        let mut v = ventana();
        v.dibujar(&s, &Paleta::clara(), AREA);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaCapas::Cancelar));
    }
}
