//! Ventana de setup de herramientas: lista de la biblioteca + formulario.
//!
//! Se edita una COPIA de la biblioteca: "Guardar" la devuelve a la app (que la
//! escribe en `herramientas.conf`), "Cancelar" la descarta. Cada cambio del
//! formulario se valida al instante: si es válido, actualiza la ficha; si no,
//! muestra el motivo y la ficha queda como estaba.

use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use cam_biblioteca::biblioteca::{leer_decimal, Biblioteca, DatosCorte, Ficha, TIPOS};
use cam_biblioteca::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
use cam_biblioteca::nombre::Nombre;
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::selector::Selector;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

const TIPOS_UI: &[&str] = &["Fresa", "Broca", "Sierra", "Agregado", "Macho", "Mandrinador", "Avellanador", "Grabador"];
const PUNTAS_UI: &[&str] = &["Plana", "Esférica", "Cónica"];
const LATERAL_UI: &[&str] = &["Sí", "No"];
const ENTRADA_UI: &[&str] = &["Directa", "Rampa", "Helicoidal"];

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
}

const CONTROLES: [Control; 17] = [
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
];

impl Control {
    fn etiqueta(self) -> &'static str {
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
        }
    }

    /// Índice del campo de texto (los selectores no tienen).
    fn campo(self) -> Option<usize> {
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
            _ => return None,
        })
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

/// Lo que pide la ventana al cerrarse.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaHerramientas {
    /// Guardar la biblioteca editada (`VentanaHerramientas::biblioteca`).
    Guardar,
    Cancelar,
}

const ALTO_FILA_LISTA: i32 = 34;
const ALTO_FILA: i32 = 42;
const ANCHO_LISTA: i32 = 290;

/// Cuántos campos de texto lleva (sus tensores los da `main`).
pub const CAMPOS: usize = 13;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct VentanaHerramientas<'a> {
    /// Copia en edición.
    pub biblioteca: Biblioteca,
    elegida: usize,
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    tipo: Selector,
    punta: Selector,
    lateral: Selector,
    entrada: Selector,
    /// `None` = la lista tiene el foco.
    foco: Option<Control>,
    error: TextoFijo<200>,
    pub teclado: Teclado,
    hover: Option<Boton>,
    area: Rect,
    primera: usize,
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

impl<'a> VentanaHerramientas<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Self {
        Self {
            biblioteca: Biblioteca::vacia(),
            elegida: 0,
            campos: Lineas::cargar_en(&DECLARADOS, tensores),
            tipo: Selector::nuevo(TIPOS_UI, 0),
            punta: Selector::nuevo(PUNTAS_UI, 0),
            lateral: Selector::nuevo(LATERAL_UI, 0),
            entrada: Selector::nuevo(ENTRADA_UI, 0),
            foco: None,
            error: TextoFijo::vacio(),
            teclado,
            hover: None,
            area: Rect::new(0, 0, 0, 0),
            primera: 0,
        }
    }

    /// Abre con una copia de `b`, elegida la herramienta activa.
    pub fn abrir(&mut self, b: &Biblioteca) {
        self.biblioteca = *b;
        self.elegida = b.activa.and_then(|t| b.posicion(t)).unwrap_or(0);
        self.foco = None;
        self.primera = 0;
        self.cargar_controles();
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
            for e in 0..CAMPOS as u8 {
                self.campos.poner(e, "");
            }
            return;
        };
        let h = f.herramienta;
        let (radio, angulo, largo) = match h.tipo_punta {
            TipoPunta::Plana => (h.diametro.mul(Q64::MEDIO), Q64::de_entero(90), Q64::UNO),
            TipoPunta::Esferica { radio } => (radio, Q64::de_entero(90), Q64::UNO),
            TipoPunta::Pasante { angulo, longitud } => (h.diametro.mul(Q64::MEDIO), angulo, longitud),
        };
        let textos: [TextoFijo<32>; 13] = [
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
        ];
        for (e, t) in textos.iter().enumerate() {
            self.campos.poner(e as u8, t.como_str());
        }
        // El nombre puede ser más largo que 32: se toma entero.
        self.campos.poner(1, h.nombre.como_str());
        self.tipo.indice = TIPOS.iter().position(|(t, _)| *t == h.tipo).unwrap_or(0);
        self.punta.indice = match h.tipo_punta {
            TipoPunta::Plana => 0,
            TipoPunta::Esferica { .. } => 1,
            TipoPunta::Pasante { .. } => 2,
        };
        self.lateral.indice = if h.corte_lateral == CorteLateral::Si { 0 } else { 1 };
        self.entrada.indice = match h.entrada {
            Entrada::Directa => 0,
            Entrada::Rampa => 1,
            Entrada::Helicoidal => 2,
        };
    }

    /// Ficha ← controles. Error con el nombre del campo si algo no se entiende.
    fn leer_controles(&self) -> Result<Ficha, TextoFijo<200>> {
        let mal = |c: Control| {
            let mut t = TextoFijo::vacio();
            let _ = write!(t, "\"{}\" no es un número válido.", c.etiqueta());
            t
        };
        let dec = |c: Control| leer_decimal(self.campos.campo((c.campo().unwrap_or(0)) as u8).texto().trim()).ok_or_else(|| mal(c));
        let ent = |c: Control| self.campos.campo((c.campo().unwrap_or(0)) as u8).texto().trim().parse::<u32>().map_err(|_| mal(c));
        let tipo_punta = match self.punta.indice {
            0 => TipoPunta::Plana,
            1 => TipoPunta::Esferica { radio: dec(Control::PuntaRadio)? },
            _ => TipoPunta::Pasante { angulo: dec(Control::PuntaAngulo)?, longitud: dec(Control::PuntaLargo)? },
        };
        let herramienta = Herramienta {
            nombre: Nombre::nuevo(self.campos.campo(1).texto().trim()),
            tipo: TIPOS.get(self.tipo.indice).map_or(TipoHerramienta::Fresa, |(t, _)| *t),
            diametro: dec(Control::Diametro)?,
            longitud_corte: dec(Control::Largo)?,
            tipo_punta,
            corte_lateral: if self.lateral.indice == 0 { CorteLateral::Si } else { CorteLateral::No },
            entrada: [Entrada::Directa, Entrada::Rampa, Entrada::Helicoidal][self.entrada.indice.min(2)],
        };
        Ok(Ficha {
            numero_t: ent(Control::Numero)?,
            herramienta,
            corte: DatosCorte { avance: dec(Control::Avance)?, avance_z: dec(Control::AvanceZ)?, rpm: ent(Control::Rpm)?, paso_z: dec(Control::PasoZ)? },
            corrector_h: ent(Control::CorrectorH)?,
            corrector_d: ent(Control::CorrectorD)?,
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

    /// Controles visibles (la punta muestra sus medidas según el tipo).
    fn visible(&self, c: Control) -> bool {
        match c {
            Control::PuntaRadio => self.punta.indice == 1,
            Control::PuntaAngulo | Control::PuntaLargo => self.punta.indice == 2,
            _ => true,
        }
    }

    fn mover_foco(&mut self, d: isize) {
        let visibles: [Option<Control>; 17] = core::array::from_fn(|i| Some(CONTROLES[i]).filter(|c| self.visible(*c)));
        let lista = visibles.iter().flatten();
        let n = lista.clone().count() as isize;
        let i = self.foco.and_then(|f| lista.clone().position(|c| *c == f)).map_or(if d > 0 { -1 } else { n }, |i| i as isize);
        let j = i + d;
        self.foco = if j < 0 || j >= n { None } else { lista.clone().nth(j as usize).copied() };
        self.marcar_foco();
    }

    fn marcar_foco(&mut self) {
        self.campos.enfocar(self.foco.and_then(|f| f.campo()).map(|i| i as u8));
        self.tipo.foco = self.foco == Some(Control::Tipo);
        self.punta.foco = self.foco == Some(Control::Punta);
        self.lateral.foco = self.foco == Some(Control::Lateral);
        self.entrada.foco = self.foco == Some(Control::Entrada);
    }

    // ── Geometría ────────────────────────────────────────────────────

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

    fn rect_lista(&self) -> Rect {
        let a = self.area;
        Rect::new(a.x + 12, a.y + 56, (ANCHO_LISTA - 12) as u32, (a.h as i32 - 56 - 108).max(0) as u32)
    }

    /// Rect del control (etiqueta a la izquierda, control a la derecha), en dos columnas.
    fn rect_control(&self, c: Control) -> Rect {
        let a = self.area;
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
        };
        let etiqueta = 150;
        let x = x0 + col * (ancho_col + 12) + etiqueta;
        Rect::new(x, a.y + 60 + fila * ALTO_FILA, (ancho_col - etiqueta) as u32, 32)
    }

    fn boton_en(&self, p: Point2D) -> Option<Boton> {
        [Boton::Guardar, Boton::Cancelar, Boton::Nueva, Boton::Duplicar, Boton::Borrar, Boton::Usar].into_iter().find(|&b| self.rect_boton(b).contains(p))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Devuelve `(redibujar, respuesta)`. Es modal: recibe todos los eventos.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaHerramientas>) {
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
                    let i = self.primera + ((p.y - lista.y) / ALTO_FILA_LISTA) as usize;
                    if i < self.biblioteca.len() {
                        self.elegida = i;
                        self.cargar_controles();
                    }
                    self.foco = None;
                    self.marcar_foco();
                    return (true, None);
                }
                // Controles.
                let tocado = CONTROLES.into_iter().find(|&c| self.visible(c) && self.rect_control(c).contains(p));
                self.foco = tocado;
                self.marcar_foco();
                if let Some(c) = tocado {
                    let r = self.rect_control(c);
                    if self.selector(c).is_some_and(|s| s.procesar(ev, r)) {
                        self.aplicar();
                    }
                }
                (true, None)
            }
            Evento::Rueda(d) => {
                let vis = (self.rect_lista().h as i32 / ALTO_FILA_LISTA).max(1) as usize;
                let max = self.biblioteca.len().saturating_sub(vis);
                self.primera = (self.primera as i64 - d as i64).clamp(0, max as i64) as usize;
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
                    codigo::ESC => return (true, Some(RespuestaHerramientas::Cancelar)),
                    codigo::TAB => {
                        self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                        return (true, None);
                    }
                    codigo::ENTER | codigo::KP_ENTER => {
                        self.mover_foco(1);
                        return (true, None);
                    }
                    _ => {}
                }
                if self.teclado.ctrl && self.teclado.letra(k) == Some('s') {
                    return (true, self.boton(Boton::Guardar));
                }
                match self.foco {
                    None => {
                        let n = self.biblioteca.len();
                        if n > 0 && (k == codigo::ARRIBA || k == codigo::ABAJO) {
                            self.elegida = if k == codigo::ABAJO { (self.elegida + 1).min(n - 1) } else { self.elegida.saturating_sub(1) };
                            self.cargar_controles();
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
                            self.aplicar();
                        }
                        (true, None)
                    }
                }
            }
            _ => (false, None),
        }
    }

    fn selector(&mut self, c: Control) -> Option<&mut Selector> {
        match c {
            Control::Tipo => Some(&mut self.tipo),
            Control::Punta => Some(&mut self.punta),
            Control::Lateral => Some(&mut self.lateral),
            Control::Entrada => Some(&mut self.entrada),
            _ => None,
        }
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
                    self.foco = Some(Control::Nombre);
                    self.marcar_foco();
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
        self.area = area;
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);
        let titulo = "Biblioteca de herramientas";
        let w = ancho_texto_con(titulo, &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + (area.w as i32 - w) / 2, area.y + 14, titulo, &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());

        let boton = |b: Boton, t: &str, sugerido: bool, habilitado: bool| {
            let r = self.rect_boton(b);
            let fondo = match (sugerido, self.hover == Some(b) && habilitado) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let tw = ancho_texto_con(t, &Fuente::NORMAL) as i32;
            let color = if !habilitado { p.texto_tenue } else if sugerido { p.sobre_acento } else { p.texto };
            dibujar_texto_con(s, r.x + (r.w as i32 - tw) / 2, r.y + 7, t, &Fuente::NORMAL, color);
        };
        let hay = !self.biblioteca.esta_vacia();
        boton(Boton::Cancelar, "Cancelar", false, true);
        boton(Boton::Guardar, "Guardar", true, self.error.esta_vacio());
        boton(Boton::Nueva, "Nueva", false, true);
        boton(Boton::Duplicar, "Duplicar", false, hay);
        boton(Boton::Borrar, "Borrar", false, hay);
        boton(Boton::Usar, "Usar", false, hay);

        // Lista.
        let lista = self.rect_lista();
        s.fill_rounded_rect(lista, 8, p.vista);
        if self.foco.is_none() {
            s.stroke_rounded_rect(lista, 8, 2, mezclar(p.acento, p.vista, 200));
        }
        let sl = s.con_recorte(lista);
        let vis = (lista.h as i32 / ALTO_FILA_LISTA).max(1) as usize;
        if self.elegida < self.primera {
            self.primera = self.elegida;
        } else if self.elegida >= self.primera + vis {
            self.primera = self.elegida + 1 - vis;
        }
        for fila in 0..vis {
            let i = self.primera + fila;
            let Some(f) = self.biblioteca.en(i) else { break };
            let y = lista.y + fila as i32 * ALTO_FILA_LISTA;
            let r = Rect::new(lista.x + 4, y + 2, lista.w - 8, (ALTO_FILA_LISTA - 4) as u32);
            if i == self.elegida {
                sl.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            }
            let mut t: TextoFijo<64> = TextoFijo::vacio();
            let _ = write!(t, "T{}", f.numero_t);
            dibujar_texto_con(&sl, r.x + 8, y + 8, t.como_str(), &Fuente::NEGRITA, p.texto);
            dibujar_texto_con(&sl, r.x + 52, y + 8, f.herramienta.nombre.como_str(), &Fuente::NORMAL, p.texto);
            if self.biblioteca.activa == Some(f.numero_t) {
                Icono::Marca.dibujar(&sl, r.right() as i32 - 26, y + 8, 18, p.acento);
            }
        }

        // Formulario.
        for c in CONTROLES {
            if !self.visible(c) {
                continue;
            }
            let r = self.rect_control(c);
            dibujar_texto_con(s, r.x - 150, r.y + 7, c.etiqueta(), &Fuente::PEQUENA, p.texto_tenue);
            match c.campo() {
                Some(i) => self.campos.dibujar_en(s, p, i as u8, r, ""),
                None => match c {
                    Control::Tipo => self.tipo.dibujar(s, p, r),
                    Control::Punta => self.punta.dibujar(s, p, r),
                    Control::Lateral => self.lateral.dibujar(s, p, r),
                    _ => self.entrada.dibujar(s, p, r),
                },
            }
        }
        // Estado: error o ayuda.
        let y = area.bottom() as i32 - 40;
        let x = area.x + ANCHO_LISTA + 24;
        if self.error.esta_vacio() {
            let activa = self.biblioteca.ficha_activa().map(|f| f.numero_t);
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            match activa {
                Some(n) => {
                    let _ = write!(t, "Herramienta activa: T{n}. Tab pasa al campo siguiente; Esc cancela.");
                }
                None => t.agregar("Sin herramienta activa: elegí una y tocá \"Usar\"."),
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
    use componentes::teclado::Distribucion;

    const AREA: Rect = Rect::new(40, 40, 960, 600);

    fn ventana() -> VentanaHerramientas<'static> {
        extern crate std;
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaHerramientas::nueva(Teclado::nuevo(Distribucion::Latinoamerica), tensores);
        v.abrir(&Biblioteca::de_fabrica());
        v.area = AREA;
        v
    }

    fn escribir(v: &mut VentanaHerramientas, c: Control, texto_teclas: &[u32]) {
        v.foco = Some(c);
        v.marcar_foco();
        v.campos.poner((c.campo().unwrap()) as u8, "");
        for &k in texto_teclas {
            v.procesar(&Evento::TeclaPresionada(k), AREA);
            v.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    #[test]
    fn editar_valida_al_instante() {
        let mut v = ventana();
        assert_eq!(v.ficha().unwrap().numero_t, 1, "abre en la activa");
        // Diámetro "8,5" (coma decimal: tecla 51).
        escribir(&mut v, Control::Diametro, &[9, 51, 6]);
        assert_eq!(v.ficha().unwrap().herramienta.diametro, Q64::de_fraccion(17, 2));
        assert_eq!(v.error(), "");
        // Diámetro inválido: la ficha queda como estaba y se avisa.
        escribir(&mut v, Control::Diametro, &[11]); // "0"
        assert_eq!(v.ficha().unwrap().herramienta.diametro, Q64::de_fraccion(17, 2));
        assert!(v.error().contains("diámetro"), "{}", v.error());
        assert_eq!(v.boton(Boton::Guardar), None, "no guarda con errores");
        escribir(&mut v, Control::Diametro, &[8]); // "7"
        assert_eq!(v.error(), "");
        assert_eq!(v.boton(Boton::Guardar), Some(RespuestaHerramientas::Guardar));
    }

    #[test]
    fn punta_cambia_los_campos_visibles() {
        let mut v = ventana();
        assert!(!v.visible(Control::PuntaRadio));
        v.foco = Some(Control::Punta);
        v.marcar_foco();
        v.procesar(&Evento::TeclaPresionada(codigo::DERECHA), AREA); // Esférica
        assert!(v.visible(Control::PuntaRadio) && !v.visible(Control::PuntaAngulo));
        assert!(matches!(v.ficha().unwrap().herramienta.tipo_punta, TipoPunta::Esferica { .. }));
        // Tab salta los campos ocultos.
        v.foco = Some(Control::Punta);
        v.mover_foco(1);
        assert_eq!(v.foco, Some(Control::PuntaRadio));
        v.mover_foco(1);
        assert_eq!(v.foco, Some(Control::Lateral));
    }

    #[test]
    fn nueva_duplicar_borrar_y_usar() {
        let mut v = ventana();
        let n = v.biblioteca.len();
        v.boton(Boton::Duplicar);
        assert_eq!(v.biblioteca.len(), n + 1);
        let f = v.ficha().unwrap();
        assert_eq!(f.numero_t, 6);
        assert_eq!(f.herramienta.nombre.como_str(), "Fresa plana 6 copia");
        assert_eq!(v.foco, Some(Control::Nombre), "listo para escribir el nombre");
        v.boton(Boton::Usar);
        assert_eq!(v.biblioteca.activa, Some(6));
        v.boton(Boton::Borrar);
        assert_eq!(v.biblioteca.len(), n);
        assert_eq!(v.biblioteca.activa, None);
        v.boton(Boton::Nueva);
        assert_eq!(v.ficha().unwrap().herramienta.nombre.como_str(), "Nueva herramienta");
        // Cambiar el número T a uno ocupado: avisa.
        escribir(&mut v, Control::Numero, &[3]); // "2"
        assert!(v.error().contains("T2"), "{}", v.error());
    }

    #[test]
    fn clic_en_la_lista_y_dibujo() {
        let mut v = ventana();
        let l = v.rect_lista();
        v.procesar(&Evento::MouseClick(Point2D::new(l.x + 40, l.y + 3 * ALTO_FILA_LISTA + 10)), AREA);
        assert_eq!(v.ficha().unwrap().numero_t, 4);
        assert_eq!(v.campos.campo(1).texto(), "Broca 5");
        extern crate std;
        let (w, h) = (1100u32, 700u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        v.dibujar(&s, &Paleta::oscura(), AREA);
        assert_eq!(v.procesar(&Evento::TeclaPresionada(codigo::ESC), AREA).1, Some(RespuestaHerramientas::Cancelar));
    }
}
