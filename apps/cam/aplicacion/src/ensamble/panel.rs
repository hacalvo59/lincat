//! **El panel de la izquierda del ensamblaje**, del catálogo: una sola tabla con el fondo, las
//! dos pestañas (Componentes y Relaciones; la elegida encendida) y lo de cada una.
//!
//! - Componentes: la lista de los componentes (sus filas las da el ensamblaje) y, con uno
//!   elegido, su colocación: los seis campos de la posición y los giros (Enter o Tab los
//!   aplican; Esc vuelve a lo que tenía), el color en una lista desplegable, la casilla de
//!   ocultarlo y el botón de quitarlo.
//! - Relaciones: la lista de las relaciones y la relación nueva: qué falta elegir y, con las
//!   dos caras elegidas, el tipo (desplegable), el valor si es distancia o ángulo y el botón de
//!   agregarla.
//!
//! La vista de la derecha sigue igual (es la pieza): lo que cae afuera del panel lo atiende el
//! ensamblaje.

use super::{Ensamble, Solapa, TipoRelacion, ANCHO_PANEL, MAX_COMPONENTES, MAX_RELACIONES};
use crate::config::TextoFijo;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use rustgraph_catalogo::{aviso, variante, widget};
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, Suceso, TensorWidget};
use componentes::teclado::codigo;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::Fuente;

/// Cuántos tensores lleva el panel (los da `main`): uno por fila de su tabla.
pub const CAMPOS: usize = 32;
const N: usize = CAMPOS;
const O: usize = 0;

/// Las filas de la tabla.
pub(super) mod fila {
    pub const FONDO: u8 = 0;
    pub const FRANJA: u8 = 1;
    /// Las dos pestañas (Componentes, Relaciones).
    #[cfg(test)]
    pub const SOLAPAS: u8 = 2;
    pub const COMPONENTES: u8 = 4;
    pub const COLOCACION: u8 = 5;
    /// Los seis campos: X, Y, Z y los giros.
    pub const CAMPOS: u8 = 6;
    pub const NOMBRES: u8 = 12;
    pub const COLOR: u8 = 18;
    pub const NOMBRE_COLOR: u8 = 19;
    pub const OCULTO: u8 = 20;
    pub const NOMBRE_OCULTO: u8 = 21;
    pub const QUITAR: u8 = 22;
    pub const RELACIONES: u8 = 23;
    pub const SIN_RELACIONES: u8 = 24;
    pub const NUEVA: u8 = 25;
    pub const ESTADO: u8 = 26;
    pub const TIPO: u8 = 27;
    pub const NOMBRE_TIPO: u8 = 28;
    pub const VALOR: u8 = 29;
    pub const NOMBRE_VALOR: u8 = 30;
    pub const AGREGAR: u8 = 31;
}

/// Los nombres de los seis campos del componente elegido.
pub(super) const ETIQUETAS_CAMPOS: [&str; 6] = ["X (mm)", "Y (mm)", "Z (mm)", "Giro X (°)", "Giro Y (°)", "Giro Z (°)"];
/// Los colores de `diseno::COLORES`, en su orden.
const COLORES_UI: [&str; 8] = ["Acero", "Madera", "Verde", "Rosa", "Violeta", "Celeste", "Amarillo", "Gris"];
/// Los tipos de `TipoRelacion::TODAS`, en su orden.
const TIPOS_UI: [&str; 4] = ["Coincidente", "Concéntrica", "Distancia", "Ángulo"];

const FUNCIONES: [&str; 10] = ["solapa_0", "solapa_1", "elegir", "aplicar", "color", "ocultar", "quitar", "elegir_relacion", "tipo", "agregar"];
const CONDICIONES: [&str; 6] = ["solapa_0", "solapa_1", "elegido", "sin_relaciones", "dos_caras", "con_valor"];
const TEXTOS: [&str; 3] = ["colocacion", "estado", "valor"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Donde se declara todo (en marcha, el lugar de verdad lo pone `ubicar_panel`).
const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

static TABLA: Relaciones<N, O> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    let franja = declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En([Q64(0), Q64(0), q(ANCHO_PANEL as i64 - 1), q(30)]), ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::HERRAMIENTA, "Componentes", Lugar::Dentro { de: franja, ancho: Q64(0), alto: Q64(0) }, "solapa_0"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("solapa_0"));
    declarar(r.agregar(widget::HERRAMIENTA, "Relaciones", Lugar::Dentro { de: franja, ancho: Q64(0), alto: Q64(0) }, "solapa_1"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("solapa_1"));
    // Componentes.
    declarar(r.agregar(widget::LISTA, "", CERO, "elegir"));
    declarar(r.ver("solapa_0"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("colocacion"));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("elegido"));
    let mut k = 0;
    while k < 6 {
        declarar(r.agregar(widget::LINEA, "", CERO, ""));
        declarar(r.al(aviso::ACEPTAR, "aplicar"));
        declarar(r.ver("elegido"));
        k += 1;
    }
    k = 0;
    while k < 6 {
        declarar(r.agregar(widget::ETIQUETA, ETIQUETAS_CAMPOS[k], CERO, ""));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver("elegido"));
        k += 1;
    }
    // Las opciones las da el panel (se corren si no entran hasta el pie).
    declarar(r.agregar(widget::DESPLEGABLE, "Color", CERO, "color"));
    declarar(r.ver("elegido"));
    declarar(r.agregar(widget::ETIQUETA, "Color", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("elegido"));
    declarar(r.agregar(widget::CASILLA, "", CERO, "ocultar"));
    declarar(r.ver("elegido"));
    declarar(r.agregar(widget::ETIQUETA, "Oculto", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("elegido"));
    declarar(r.agregar(widget::BOTON, "Quitar", CERO, "quitar"));
    declarar(r.variante(variante::DESTRUCTIVO));
    declarar(r.ver("elegido"));
    // Relaciones.
    declarar(r.agregar(widget::LISTA, "", CERO, "elegir_relacion"));
    declarar(r.ver("solapa_1"));
    declarar(r.agregar(widget::ETIQUETA, "Sin relaciones.", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("sin_relaciones"));
    declarar(r.agregar(widget::ETIQUETA, "Relación nueva", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("solapa_1"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("estado"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("solapa_1"));
    declarar(r.agregar(widget::DESPLEGABLE, "Tipo", CERO, "tipo"));
    declarar(r.ver("dos_caras"));
    declarar(r.agregar(widget::ETIQUETA, "Tipo", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("dos_caras"));
    declarar(r.agregar(widget::LINEA, "", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "agregar"));
    declarar(r.ver("con_valor"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("valor"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("con_valor"));
    declarar(r.agregar(widget::BOTON, "Agregar relación", CERO, "agregar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.ver("dos_caras"));
    r
};

/// El director del panel.
pub(super) type DirectorPanel<'a> = Director<'static, &'a mut [TensorWidget], N, O>;

/// Carga la tabla en los tensores. Si no carga es una falla del programa (es fija y la prueban
/// las pruebas): lo dice y para.
pub(super) fn cargar(tensores: &mut [TensorWidget]) -> DirectorPanel<'_> {
    let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1920), q(1080)] };
    match Director::cargar(&TABLA, &app, tensores) {
        Ok(d) => d,
        Err(e) => {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("el panel del ensamblaje no se pudo cargar: {t}")
        }
    }
}

/// Las filas de las dos listas.
struct Textos {
    componentes: [TextoFijo<80>; MAX_COMPONENTES],
    relaciones: [TextoFijo<120>; MAX_RELACIONES],
}

impl Renglones for Textos {
    fn texto(&self, e: u8, k: usize) -> &str {
        let t = match e {
            fila::COMPONENTES => self.componentes.get(k).map(|t| t.como_str()),
            fila::RELACIONES => self.relaciones.get(k).map(|t| t.como_str()),
            fila::COLOR => COLORES_UI.get(k).copied(),
            fila::TIPO => TIPOS_UI.get(k).copied(),
            _ => None,
        };
        t.unwrap_or("")
    }
}

const fn con_valor(t: TipoRelacion) -> bool {
    matches!(t, TipoRelacion::Distancia | TipoRelacion::Angulo)
}

impl Ensamble<'_> {
    pub(super) fn rect_panel(&self) -> Rect {
        Rect::new(self.area.x, self.area.y, ANCHO_PANEL, self.area.h)
    }

    /// Pone cada pieza en su lugar (solo si cambió el área).
    fn ubicar_panel(&mut self) {
        let a = self.area;
        if a.w == 0 || a.h == 0 || a == self.ubicado {
            return;
        }
        self.ubicado = a;
        self.d.poner_pantalla([q(a.x as i64 + ANCHO_PANEL as i64), q(a.bottom() as i64 - 4)]);
        let (x, w) = (a.x, ANCHO_PANEL as i32);
        let alto_fila = rustgraph_logica::lista::ALTO_FILA as i32;
        let mut l = [(fila::FONDO, self.rect_panel()); N];
        l[1] = (fila::FRANJA, Rect::new(x, a.y, ANCHO_PANEL - 1, 30));
        // Componentes.
        let lista = Rect::new(x + 6, a.y + 36, ANCHO_PANEL - 12, MAX_COMPONENTES as u32 * alto_fila as u32);
        l[2] = (fila::COMPONENTES, lista);
        let y = lista.bottom() as i32 + 16;
        l[3] = (fila::COLOCACION, Rect::new(x + 10, y, ANCHO_PANEL - 20, Fuente::NEGRITA.alto));
        let campo = |k: i32| Rect::new(x + 110, y + 26 + k * 34, ANCHO_PANEL - 120, 28);
        let nombre = |r: Rect| Rect::new(x + 10, r.y + 7, 96, Fuente::PEQUENA.alto);
        // El color primero: su lista tiene lugar para abrirse abajo.
        let r = campo(0);
        l[16] = (fila::COLOR, r);
        l[17] = (fila::NOMBRE_COLOR, nombre(r));
        for k in 0..6 {
            let r = campo(k + 1);
            l[4 + k as usize] = (fila::CAMPOS + k as u8, r);
            l[10 + k as usize] = (fila::NOMBRES + k as u8, nombre(r));
        }
        let fin = campo(7);
        l[18] = (fila::OCULTO, Rect::new(x + 10, fin.y + 4, 20, 20));
        l[19] = (fila::NOMBRE_OCULTO, Rect::new(x + 36, fin.y + 7, 70, Fuente::PEQUENA.alto));
        l[20] = (fila::QUITAR, fin);
        // Relaciones: diez a la vista (más, se corre).
        let lista = Rect::new(x + 6, a.y + 36, ANCHO_PANEL - 12, 10 * alto_fila as u32);
        l[21] = (fila::RELACIONES, lista);
        l[22] = (fila::SIN_RELACIONES, Rect::new(x + 10, a.y + 42, ANCHO_PANEL - 20, Fuente::PEQUENA.alto));
        let y = lista.bottom() as i32 + 14;
        l[23] = (fila::NUEVA, Rect::new(x + 10, y, ANCHO_PANEL - 20, Fuente::NEGRITA.alto));
        l[24] = (fila::ESTADO, Rect::new(x + 10, y + 22, ANCHO_PANEL - 20, Fuente::PEQUENA.alto));
        let campo = |k: i32| Rect::new(x + 110, y + 44 + k * 34, ANCHO_PANEL - 120, 28);
        let r = campo(0);
        l[25] = (fila::TIPO, r);
        l[26] = (fila::NOMBRE_TIPO, nombre(r));
        let r = campo(1);
        l[27] = (fila::VALOR, r);
        l[28] = (fila::NOMBRE_VALOR, nombre(r));
        l[29] = (fila::AGREGAR, Rect::new(x + 10, campo(2).y + 6, (w - 20) as u32, 30));
        for (e, r) in l.into_iter().take(30) {
            // Cada uno va suelto y las desplegables se corren: entra mientras quepa un renglón de
            // su lista; si no, queda donde estaba hasta que el área crezca.
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// Los textos de la app: la colocación de quién, qué falta elegir y el nombre del valor.
    fn textos_app(&self) -> (TextoFijo<80>, &'static str, &'static str) {
        let mut col = TextoFijo::vacio();
        if let Some(i) = self.elegido {
            let _ = write!(col, "Colocación de {}", self.componentes[i].nombre.como_str());
        }
        let estado = match self.caras_sel {
            [None, _] => "Clic en una cara de un componente.",
            [Some(_), None] => "Mayús+clic en una cara de otro componente.",
            _ => "Elegí el tipo y Agregar.",
        };
        let valor = if self.tipo_rel == TipoRelacion::Angulo { "Ángulo (°)" } else { "Distancia (mm)" };
        (col, estado, valor)
    }

    fn textos(&self) -> Textos {
        let mut t = Textos { componentes: [TextoFijo::vacio(); MAX_COMPONENTES], relaciones: [TextoFijo::vacio(); MAX_RELACIONES] };
        for (i, c) in self.componentes[..self.n].iter().enumerate() {
            t.componentes[i] = TextoFijo::de(c.nombre.como_str());
            if c.oculto {
                t.componentes[i].agregar(" (oculto)");
            }
        }
        let nombre = |c: u8| self.componentes[(c as usize).min(MAX_COMPONENTES - 1)].nombre;
        for (i, r) in self.relaciones[..self.n_rel].iter().enumerate() {
            let f = &mut t.relaciones[i];
            // El tipo y el valor primero: los nombres largos se cortan al final.
            let _ = write!(f, "{}", r.tipo.nombre());
            if con_valor(r.tipo) {
                let mut b = [0u8; 48];
                let _ = write!(f, " {}{}", r.valor.escribir_corto(2, &mut b), if r.tipo == TipoRelacion::Angulo { "°" } else { " mm" });
            }
            let _ = write!(f, " · {} – {}", nombre(r.a.comp).como_str(), nombre(r.b.comp).como_str());
        }
        t
    }

    fn condiciones(&self) -> u128 {
        let comp = self.solapa == Solapa::Componentes;
        let dos = !comp && self.caras_sel[1].is_some();
        (comp as u128) | (!comp as u128) << 1 | ((comp && self.elegido.is_some()) as u128) << 2 | ((!comp && self.n_rel == 0) as u128) << 3 | (dos as u128) << 4 | ((dos && con_valor(self.tipo_rel)) as u128) << 5
    }

    /// Las listas y los controles dicen lo que tiene el ensamblaje (cambia también por la vista
    /// y por la app: un clic en la pieza, un componente agregado).
    fn sincronizar(&mut self) {
        let _ = self.d.poner_cuantos(fila::COMPONENTES, self.n, self.elegido);
        let _ = self.d.poner_cuantos(fila::RELACIONES, self.n_rel, self.sel_rel);
        if let Some(i) = self.elegido {
            let c = self.componentes[i];
            let color = crate::diseno::COLORES.iter().position(|x| *x == c.color).unwrap_or(0);
            if self.indice(fila::COLOR) != color || self.d.tensor(fila::COLOR).is_some_and(|t| t.entero(c0::RENGLONES) == 0) {
                let _ = self.d.poner_cuantos(fila::COLOR, COLORES_UI.len(), Some(color));
            }
            if (self.indice(fila::OCULTO) != 0) != c.oculto {
                let _ = self.d.poner_valor(fila::OCULTO, Q64::de_entero(c.oculto as i64));
            }
        }
        let tipo = TipoRelacion::TODAS.iter().position(|t| *t == self.tipo_rel).unwrap_or(0);
        if self.indice(fila::TIPO) != tipo || self.d.tensor(fila::TIPO).is_some_and(|t| t.entero(c0::RENGLONES) == 0) {
            let _ = self.d.poner_cuantos(fila::TIPO, TIPOS_UI.len(), Some(tipo));
        }
    }

    /// Una vuelta sin suceso: lo que cambió (lo que se ve, lo elegido) queda al día.
    fn refrescar(&mut self) {
        self.sincronizar();
        let e = Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada);
        self.d.vuelta(&e, self.condiciones());
    }

    fn indice(&self, e: u8) -> usize {
        self.d.valor(e).map_or(0, |v| v.piso().max(0) as usize)
    }

    pub(super) fn linea(&self, e: u8) -> CampoLinea {
        self.d.linea(e).unwrap_or_else(CampoLinea::nuevo)
    }

    pub(super) fn poner_campo(&mut self, k: u8, texto: &str) {
        // Las medidas son cortas: siempre entran.
        let _ = self.d.poner_texto(fila::CAMPOS + k, texto);
    }

    /// El campo con el foco (los seis de la colocación y el valor).
    pub(super) fn campo_con_foco(&self) -> Option<u8> {
        (fila::CAMPOS..fila::CAMPOS + 6).chain([fila::VALOR]).find(|&e| self.d.tiene_foco(e))
    }

    pub(super) fn sin_foco_en_campos(&mut self) {
        if self.campo_con_foco().is_some_and(|e| e != fila::VALOR) {
            self.d.sin_foco();
        }
    }

    /// Lleva el foco al valor de la relación (se ve solo con distancia o ángulo).
    pub(super) fn enfocar_valor(&mut self, si: bool) {
        self.refrescar();
        if si {
            if !self.d.enfocar(fila::VALOR) {
                self.d.sin_foco();
            }
        } else if self.d.tiene_foco(fila::VALOR) {
            self.d.sin_foco();
        }
    }

    /// ¿Hay una lista desplegable abierta?
    fn lista_abierta(&self) -> bool {
        [fila::COLOR, fila::TIPO].into_iter().any(|e| self.d.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// ¿Hay algo del panel con el foco? (las teclas van a él)
    fn panel_con_foco(&self) -> bool {
        (0..N as u8).any(|e| self.d.tiene_foco(e))
    }

    /// Lo que se ve de cada pieza (para pedir dibujar solo si cambió algo).
    fn foto(&self) -> [(u128, i64, bool); N] {
        let visto = (estado::ENCIMA | estado::PRESIONADO | estado::ACTIVO | estado::ABIERTO) as u128;
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or((0, 0, false), |t| (t.bits(c0::ESTADO) as u128 & visto, t.entero(c0::MARCADO), t.visible())))
    }

    /// Una vuelta del panel con el suceso. Devuelve si hay que dibujar y si el panel se quedó
    /// con el suceso (un clic en el panel o una tecla con el foco en él).
    pub(super) fn procesar_panel(&mut self, ev: &Evento) -> (bool, bool) {
        self.ubicar_panel();
        self.sincronizar();
        let panel = self.rect_panel();
        let mut suyo = match *ev {
            Evento::MouseClick(p) | Evento::MouseSuelto(p) => panel.contains(p) || self.lista_abierta(),
            Evento::Rueda(_) => panel.contains(self.raton) || self.lista_abierta(),
            Evento::TeclaPresionada(_) => self.panel_con_foco() || self.lista_abierta(),
            _ => false,
        };
        // Escape con un campo de la colocación: vuelve a lo que tenía.
        if let Evento::TeclaPresionada(codigo::ESC) = *ev {
            if !self.lista_abierta() {
                if let Some(e) = self.campo_con_foco() {
                    if e != fila::VALOR {
                        self.cargar_campos();
                    }
                    self.d.sin_foco();
                    return (true, true);
                }
                return (false, false);
            }
        }
        if let Evento::TeclaPresionada(_) = *ev {
            if !suyo {
                return (false, false);
            }
        }
        let tab_en_campo = matches!(*ev, Evento::TeclaPresionada(codigo::TAB)) && self.campo_con_foco().is_some_and(|e| e != fila::VALOR);
        let antes = self.foto();
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton).con_teclado(self.teclado), self.condiciones());
        let mut corrio = [0u16; 8];
        let n = s.funciones().len().min(corrio.len());
        corrio[..n].copy_from_slice(&s.funciones()[..n]);
        let mut cambio = n > 0;
        for &f in &corrio[..n] {
            match FUNCIONES.get(f as usize).copied() {
                Some("solapa_0") => self.solapa = Solapa::Componentes,
                Some("solapa_1") => self.solapa = Solapa::Relaciones,
                Some("elegir") => {
                    let k = self.d.elegido(fila::COMPONENTES).filter(|&k| k < self.n);
                    if k != self.elegido {
                        self.elegido = k;
                        self.cargar_campos();
                    }
                }
                Some("aplicar") => self.aplicar_campos(),
                Some("color") => {
                    if let Some(i) = self.elegido {
                        self.componentes[i].color = crate::diseno::COLORES[self.indice(fila::COLOR).min(crate::diseno::COLORES.len() - 1)];
                        // Solo la apariencia: no se retraza.
                        self.modificado = true;
                    }
                }
                Some("ocultar") => {
                    if let Some(i) = self.elegido {
                        self.componentes[i].oculto = self.indice(fila::OCULTO) != 0;
                        self.tocar();
                    }
                }
                Some("quitar") => {
                    if let Some(i) = self.elegido {
                        self.quitar(i);
                    }
                }
                Some("elegir_relacion") => self.sel_rel = self.d.elegido(fila::RELACIONES).filter(|&k| k < self.n_rel),
                Some("tipo") => self.fijar_tipo_relacion(TipoRelacion::TODAS[self.indice(fila::TIPO).min(TipoRelacion::TODAS.len() - 1)]),
                Some("agregar") => {
                    self.agregar_relacion_elegida();
                }
                _ => {}
            }
        }
        if tab_en_campo {
            // Tab en un campo de la colocación: pasa al siguiente y aplica (el foco queda en el
            // siguiente: aplicar vuelve a cargar los campos).
            let siguiente = self.campo_con_foco();
            self.aplicar_campos();
            if let Some(e) = siguiente {
                let _ = self.d.enfocar(e);
            }
            cambio = true;
        }
        self.refrescar();
        suyo |= cambio;
        (antes != self.foto() || cambio || matches!(ev, Evento::TeclaPresionada(_)) && suyo, suyo)
    }

    pub(super) fn dibujar_panel(&mut self, s: &Surface, p: &Paleta) {
        self.ubicar_panel();
        self.refrescar();
        let (col, estado, valor) = self.textos_app();
        let textos = [col.como_str(), estado, valor];
        let renglones = self.textos();
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &textos, &renglones);
        let a = self.rect_panel();
        s.fill_rect(Rect::new(a.right() as i32 - 1, a.y, 1, a.h), p.borde());
        if self.solapa == Solapa::Relaciones {
            // La raya arriba de la relación nueva.
            let y = a.y + 36 + 10 * rustgraph_logica::lista::ALTO_FILA as i32 + 8;
            s.fill_rect(Rect::new(a.x + 10, y, ANCHO_PANEL - 20, 1), p.borde());
        }
        rustgraph_interfaz::capas::dibujar_listas_con(s, p, &self.d, &textos, &renglones);
    }

    /// ¿El puntero está en el panel? (la vista no lo atiende)
    pub(super) fn en_panel(&self, p: Point2D) -> bool {
        self.rect_panel().contains(p) || self.lista_abierta()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Componente, Ensamble, Solapa, TipoRelacion};
    use super::fila;
    use crate::masa::Solido;
    use componentes::teclado::{codigo, Distribucion, Teclado};
    use bus::Evento;
    use motor::q64::Q64;
    use motor::{Point2D, Rect};
    use rustgraph_aspecto::Paleta;
    use rustgraph_logica::tensor::{c0, Dir};
    use rustgraph_logica::TensorWidget;
    use rustgraph_render::Surface;
    extern crate std;

    const AREA: Rect = Rect::new(0, 100, 1000, 640);

    fn reserva<T: Clone + 'static>(n: usize, v: T) -> &'static mut [T] {
        std::boxed::Box::leak(std::vec![v; n].into_boxed_slice())
    }

    fn ensamble() -> Ensamble<'static> {
        let w = (AREA.w * AREA.h) as usize;
        let mut e = Ensamble::nuevo(reserva(super::super::bytes_memoria(), 0u8), reserva(w, 0u32), reserva(w, 0u32), Teclado::nuevo(Distribucion::Latinoamerica), reserva(super::CAMPOS, TensorWidget::nuevo())).unwrap();
        let pieza = Solido::nuevo();
        for nombre in ["placa", "perno"] {
            e.agregar(Componente::nuevo(nombre, ""), &pieza, true);
        }
        e.procesar(&Evento::MouseMove(Point2D::new(500, 400)), AREA);
        e
    }

    fn lugar(e: &Ensamble, f: u8) -> [i32; 4] {
        e.d.tensor(f).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32)
    }

    fn centro(e: &Ensamble, f: u8) -> Point2D {
        let l = lugar(e, f);
        Point2D::new(l[0] + l[2] / 2, l[1] + l[3] / 2)
    }

    fn clic(e: &mut Ensamble, p: Point2D) -> bool {
        e.procesar(&Evento::MouseMove(p), AREA);
        let a = e.procesar(&Evento::MouseClick(p), AREA);
        e.procesar(&Evento::MouseSuelto(p), AREA) | a
    }

    fn tocar(e: &mut Ensamble, f: u8) -> bool {
        let p = centro(e, f);
        clic(e, p)
    }

    fn teclas(e: &mut Ensamble, ks: &[u32]) {
        for &k in ks {
            e.procesar(&Evento::TeclaPresionada(k), AREA);
            e.procesar(&Evento::TeclaLiberada(k), AREA);
        }
    }

    fn visible(e: &Ensamble, f: u8) -> bool {
        e.d.tensor(f).is_some_and(|t| t.visible())
    }

    #[test]
    fn elegir_colocar_y_volver_con_escape() {
        let mut e = ensamble();
        assert_eq!(e.elegido(), Some(1), "el último agregado queda elegido");
        // Un clic en la primera fila elige la placa.
        let l = lugar(&e, fila::COMPONENTES);
        clic(&mut e, Point2D::new(l[0] + 40, l[1] + 12));
        assert_eq!(e.elegido(), Some(0));
        assert!(visible(&e, fila::CAMPOS) && visible(&e, fila::QUITAR));
        // X = 12,5 con Enter.
        tocar(&mut e, fila::CAMPOS);
        e.poner_campo(0, "");
        teclas(&mut e, &[3, 51, 6, codigo::ENTER]); // "2,5"
        assert_eq!(e.componentes()[0].posicion[0], Q64::de_fraccion(5, 2));
        // Y escrito y Escape: vuelve a lo que tenía.
        tocar(&mut e, fila::CAMPOS + 1);
        teclas(&mut e, &[9, codigo::ESC]); // "8"
        assert_eq!(e.linea(fila::CAMPOS + 1).texto(), "0");
        assert!(e.campo_con_foco().is_none());
        // Tab aplica y pasa al siguiente.
        tocar(&mut e, fila::CAMPOS + 2);
        e.poner_campo(2, "");
        teclas(&mut e, &[5, codigo::TAB]); // "4"
        assert_eq!(e.componentes()[0].posicion[2], Q64::de_entero(4));
        assert_eq!(e.campo_con_foco(), Some(fila::CAMPOS + 3));
        // Lo que no es número lo dice y no coloca.
        e.poner_campo(3, "");
        teclas(&mut e, &[30, codigo::ENTER]); // "a"
        assert!(e.aviso().contains("Giro X"), "{}", e.aviso());
        assert_eq!(e.componentes()[0].giro[0], Q64::CERO);
    }

    #[test]
    fn color_ocultar_y_quitar() {
        let mut e = ensamble();
        // El color en la desplegable: con el foco, la flecha elige el siguiente.
        tocar(&mut e, fila::COLOR);
        teclas(&mut e, &[codigo::ESC]);
        teclas(&mut e, &[codigo::ABAJO]);
        assert_eq!(e.componentes()[1].color, crate::diseno::COLORES[1]);
        tocar(&mut e, fila::OCULTO);
        assert!(e.componentes()[1].oculto);
        assert!(e.textos().componentes[1].como_str().ends_with("(oculto)"));
        tocar(&mut e, fila::QUITAR);
        assert_eq!(e.componentes().len(), 1);
        assert!(!visible(&e, fila::CAMPOS), "sin elegido no hay colocación");
    }

    #[test]
    fn pestanas_y_relacion_nueva() {
        let mut e = ensamble();
        tocar(&mut e, fila::SOLAPAS + 1);
        assert_eq!(e.solapa, Solapa::Relaciones);
        assert!(visible(&e, fila::SIN_RELACIONES) && !visible(&e, fila::COMPONENTES) && !visible(&e, fila::TIPO));
        // Con las dos caras elegidas aparece el tipo; distancia pide el valor.
        let (a, b) = (super::super::RefCara { comp: 0, cara: 1 }, super::super::RefCara { comp: 1, cara: 1 });
        e.caras_sel = [Some(a), Some(b)];
        e.procesar(&Evento::MouseMove(Point2D::new(120, 300)), AREA);
        assert!(visible(&e, fila::TIPO) && !visible(&e, fila::VALOR));
        e.fijar_tipo_relacion(TipoRelacion::Distancia);
        assert!(visible(&e, fila::VALOR));
        assert_eq!(e.campo_con_foco(), Some(fila::VALOR), "el valor queda listo para escribir");
        // Sin valor, lo dice.
        teclas(&mut e, &[codigo::ENTER]);
        assert!(e.aviso().contains("valor"), "{}", e.aviso());
        tocar(&mut e, fila::SOLAPAS);
        assert_eq!(e.solapa, Solapa::Componentes);
    }

    #[test]
    fn se_dibuja_y_el_puntero_quieto_no_pide_dibujar() {
        let mut e = ensamble();
        let (w, h) = (1000u32, 760u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            e.dibujar(&s, &pa, AREA);
        }
        tocar(&mut e, fila::SOLAPAS + 1);
        e.dibujar(&s, &Paleta::oscura(), AREA);
        // En el panel, el puntero quieto en el fondo no cambia nada.
        e.procesar(&Evento::MouseMove(Point2D::new(20, 700)), AREA);
        assert!(!e.procesar_panel(&Evento::MouseMove(Point2D::new(21, 700))).0);
    }
}
