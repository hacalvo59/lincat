//! El panel de la izquierda del diseño, del catálogo: el fondo y el borde que se agarra para
//! ensancharlo, las pestañas (Árbol, Propiedades, Trayectorias), el árbol de la pieza y, abajo,
//! la capa para lo nuevo (con sus dos flechitas).
//!
//! ```text
//!  [Árbol][Propiedades][Trayectorias] ┃
//!  ▣ Pieza1                           ┃
//!     ✎ Croquis1 (Superior)           ┃  ← el borde: se enciende con el puntero cerca
//!     ⬚ Extruir1                 6 mm ┃
//!  ─────────────────────────────────  ┃
//!  [<]       Capa: CONTORNO       [>] ┃
//! ```
//!
//! Con un comando, en lugar del árbol van sus propiedades: el ícono y el nombre del comando,
//! Aceptar y Cancelar, el mensaje, el nombre de los campos (los campos son del diseño), la
//! dirección, el tipo o el plano y la herramienta (desplegables), «Fusionar resultado» (una
//! casilla), cuántos hay elegidos y, con la densidad, los resultados. Con la ficha del material:
//! «Material», la lista de los materiales y el nombre de las tres medidas (los campos son del
//! diseño).
//!
//! Este módulo es la tabla y su director. Dónde va cada fila (la capa 0), qué filas tiene el
//! árbol, qué opciones tiene cada desplegable y qué se cumple lo dice el diseño; lo que pide cada
//! clic vuelve como un [`Pedido`].

use super::Fila;
use crate::config::TextoFijo;
use crate::iconos::{self as ic, Ico};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{aviso, capa, icono, variante, widget};
use rustgraph_interfaz::arbol::Marca;
use rustgraph_interfaz::capas::{dibujar_listas_con, dibujar_widgets_con, Renglones};
use rustgraph_logica::arbol::FilaArbol;
use rustgraph_logica::lista as li;
use rustgraph_logica::tensor::{c0, cn, estado, Dir};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Las filas de la tabla.
pub(super) mod fila {
    pub const FONDO: u8 = 0;
    pub const BORDE: u8 = 1;
    pub const CABECERA: u8 = 2;
    pub const ARBOL_PESTANA: u8 = 3;
    pub const PROPIEDADES: u8 = 4;
    pub const TRAYECTORIAS: u8 = 5;
    pub const ARBOL: u8 = 6;
    pub const RAYA: u8 = 7;
    pub const CAPA_ANTERIOR: u8 = 8;
    pub const CAPA: u8 = 9;
    pub const CAPA_SIGUIENTE: u8 = 10;
    /// Las propiedades del comando.
    pub const ICONO: u8 = 11;
    pub const TITULO: u8 = 12;
    pub const ACEPTAR: u8 = 13;
    pub const CANCELAR: u8 = 14;
    pub const MENSAJE_TITULO: u8 = 15;
    pub const MENSAJE: u8 = 16;
    pub const PARAMETROS: u8 = 17;
    pub const NOMBRE_CAMPO: u8 = 18;
    pub const NOMBRE_ALTURA: u8 = 19;
    pub const DIRECCION: u8 = 20;
    pub const FUSIONAR: u8 = 21;
    pub const HERR: u8 = 22;
    pub const TIPO: u8 = 23;
    pub const ELEGIDOS: u8 = 24;
    pub const RESULTADOS: u8 = 25;
    /// Los nombres de los resultados y, después, sus valores.
    pub const NOMBRE_RESULTADO: u8 = 26;
    pub const VALOR_RESULTADO: u8 = NOMBRE_RESULTADO + super::N_RESULTADOS as u8;
    /// La ficha del material: su título, la lista y el nombre de las tres medidas.
    pub const MATERIAL_TITULO: u8 = VALOR_RESULTADO + super::N_RESULTADOS as u8;
    pub const MATERIAL: u8 = MATERIAL_TITULO + 1;
    pub const NOMBRE_MEDIDA: u8 = MATERIAL + 1;
}

/// Los resultados de la densidad: masa, volumen, el centro de masa, cuántos cuerpos y la masa
/// de los seis primeros.
pub const N_RESULTADOS: usize = 12;
const NOMBRES_RESULTADOS: [&str; N_RESULTADOS] = ["Masa", "Volumen", "Centro de masa X", "Centro de masa Y", "Centro de masa Z", "Cuerpos", "  Cuerpo1", "  Cuerpo2", "  Cuerpo3", "  Cuerpo4", "  Cuerpo5", "  Cuerpo6"];

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = fila::NOMBRE_MEDIDA as usize + 3;

/// Las funciones: cada pestaña que se toca, un clic en una fila del árbol y las flechitas de
/// la capa.
static FUNCIONES: [&str; 12] = ["arbol", "trayectorias", "fila", "capa_anterior", "capa_siguiente", "aceptar", "cancelar", "direccion", "fusionar", "herr", "tipo", "material"];
/// Lo que se cumple (ver [`Condiciones`]): lo del panel, qué propiedades tiene el comando y
/// cuántos resultados se ven (`r`k) y si está la ficha del material.
static CONDICIONES: [&str; 14 + N_RESULTADOS] = ["ver_arbol", "comando", "trayectorias", "gestor", "agarre", "campo", "altura", "direccion", "fusionar", "herr", "tipo", "elegidos", "densidad", "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "material"];
/// Los textos que da el diseño: la capa, el nombre del comando, el del campo, cuántos hay
/// elegidos y el valor de cada resultado.
const TEXTOS: [&str; 4 + N_RESULTADOS] = ["capa", "titulo", "campo", "elegidos", "v0", "v1", "v2", "v3", "v4", "v5", "v6", "v7", "v8", "v9", "v10", "v11"];

/// Lo que pide un clic en el panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    PestanaArbol,
    PestanaTrayectorias,
    /// Un clic en la fila `k` del árbol.
    Fila(usize),
    CapaAnterior,
    CapaSiguiente,
    Aceptar,
    Cancelar,
    /// La opción elegida de la dirección, del tipo (o el plano) y de la herramienta.
    Direccion(usize),
    Tipo(usize),
    Herr(usize),
    /// La casilla «Fusionar resultado», marcada o no.
    Fusionar(bool),
    /// El material elegido en la ficha (su número en la lista).
    Material(usize),
}

/// Qué propiedades tiene el comando en curso.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Propiedades {
    pub campo: bool,
    pub altura: bool,
    pub direccion: bool,
    pub fusionar: bool,
    pub herr: bool,
    pub tipo: bool,
    pub elegidos: bool,
    /// Los resultados de la densidad que se ven (0: no es la densidad).
    pub resultados: usize,
    /// La ficha del material.
    pub material: bool,
}

/// Lo que se cumple en el panel.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Condiciones {
    /// Hay un comando en curso: se ven sus propiedades.
    pub comando: bool,
    /// Se ve el gestor de trayectorias.
    pub trayectorias: bool,
    /// Hay gestor (la pestaña Trayectorias se ve).
    pub gestor: bool,
    /// El borde se está arrastrando, o el puntero está cerca (se enciende).
    pub agarre: bool,
    /// Las propiedades del comando (sin comando, ninguna).
    pub propiedades: Propiedades,
}

impl Condiciones {
    fn bits(self) -> u128 {
        let ver_arbol = !self.comando && !self.trayectorias;
        let pr = if self.comando { self.propiedades } else { Propiedades::default() };
        let si = [ver_arbol, self.comando, self.trayectorias, self.gestor, self.agarre, pr.campo, pr.altura, pr.direccion, pr.fusionar, pr.herr, pr.tipo, pr.elegidos, pr.resultados > 0];
        let b = si.iter().enumerate().fold(0, |b, (i, &si)| b | (si as u128) << i);
        let b = (0..pr.resultados.min(N_RESULTADOS)).fold(b, |b, k| b | 1 << (si.len() + k));
        b | (pr.material as u128) << (si.len() + N_RESULTADOS)
    }
}

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (el diseño la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    // El fondo: la barra sin rayas, del color del fondo.
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
    declarar(r.activo_si("agarre"));
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.agregar(widget::HERRAMIENTA, "Árbol", CERO, "arbol"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("ver_arbol"));
    // Propiedades se elige sola, con un comando: no se toca.
    declarar(r.agregar(widget::HERRAMIENTA, "Propiedades", CERO, ""));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("comando"));
    declarar(r.si("comando"));
    declarar(r.agregar(widget::HERRAMIENTA, "Trayectorias", CERO, "trayectorias"));
    declarar(r.variante(variante::PESTANA));
    declarar(r.activo_si("trayectorias"));
    declarar(r.ver("gestor"));
    // Cada clic en una fila es un pedido (no hay carpetas: el árbol lo arma el diseño).
    declarar(r.agregar(widget::ARBOL, "", CERO, "fila"));
    declarar(r.al(aviso::ABRIR, "fila"));
    declarar(r.un_clic());
    declarar(r.ver("ver_arbol"));
    declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "capa_anterior"));
    declarar(r.icono(icono::ATRAS));
    declarar(r.ayuda("Capa anterior para lo nuevo"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("capa"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "capa_siguiente"));
    declarar(r.icono(icono::ADELANTE));
    declarar(r.ayuda("Capa siguiente para lo nuevo"));
    // Las propiedades del comando.
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.ver("comando"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("titulo"));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("comando"));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "aceptar"));
    declarar(r.ayuda("Aceptar (Enter)"));
    declarar(r.ver("comando"));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "cancelar"));
    declarar(r.ayuda("Cancelar (Esc)"));
    declarar(r.ver("comando"));
    declarar(r.agregar(widget::ETIQUETA, "Mensaje", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("comando"));
    // El mensaje: la caja teñida con el texto partido en renglones (la dibuja el diseño).
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.ver("comando"));
    declarar(r.agregar(widget::ETIQUETA, "Parámetros", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("campo"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("campo"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("campo"));
    declarar(r.agregar(widget::ETIQUETA, "Altura (mm)", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("altura"));
    declarar(r.agregar(widget::DESPLEGABLE, "Dirección", CERO, "direccion"));
    declarar(r.ver("direccion"));
    declarar(r.agregar(widget::CASILLA, "Fusionar resultado", CERO, "fusionar"));
    declarar(r.ver("fusionar"));
    declarar(r.agregar(widget::DESPLEGABLE, "Herramienta", CERO, "herr"));
    declarar(r.ver("herr"));
    declarar(r.agregar(widget::DESPLEGABLE, "Tipo", CERO, "tipo"));
    declarar(r.ver("tipo"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("elegidos"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("elegidos"));
    declarar(r.agregar(widget::ETIQUETA, "Resultados", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("densidad"));
    let mut k = 0;
    while k < N_RESULTADOS {
        declarar(r.agregar(widget::ETIQUETA, NOMBRES_RESULTADOS[k], CERO, ""));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver(CONDICIONES[13 + k]));
        k += 1;
    }
    let mut k = 0;
    while k < N_RESULTADOS {
        declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
        declarar(r.titulo_de(TEXTOS[4 + k]));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver(CONDICIONES[13 + k]));
        k += 1;
    }
    // La ficha del material.
    declarar(r.agregar(widget::ETIQUETA, "Material", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("material"));
    declarar(r.agregar(widget::DESPLEGABLE, "Material", CERO, "material"));
    declarar(r.ver("material"));
    let mut k = 0;
    while k < 3 {
        declarar(r.agregar(widget::ETIQUETA, super::trabajo::ETIQUETAS[k], CERO, ""));
        declarar(r.variante(variante::TENUE));
        declarar(r.ver("material"));
        k += 1;
    }
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Dónde va cada cosa del panel (la capa 0, la calcula el diseño).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Lugares {
    pub panel: Rect,
    pub cabecera: Rect,
    pub pestanas: [Rect; 3],
    pub arbol: Rect,
    pub raya: Rect,
    pub capa: Rect,
    pub capa_anterior: Rect,
    pub capa_siguiente: Rect,
    /// Las propiedades del comando (las que no tiene, en cero).
    pub icono: Rect,
    pub titulo: Rect,
    pub aceptar: Rect,
    pub cancelar: Rect,
    pub mensaje: Rect,
    pub campo: Rect,
    pub altura: Rect,
    pub direccion: Rect,
    pub fusionar: Rect,
    pub herr: Rect,
    pub tipo: Rect,
    /// Arriba a la izquierda de «Elegidos» y de los resultados, y el borde derecho del cuerpo.
    pub elegidos: Point2D,
    pub resultados: Point2D,
    pub derecha: i32,
    /// La ficha del material: dónde va «Material», la lista y cada campo de las medidas.
    pub ficha: Point2D,
    pub material: Rect,
    pub medidas: [Rect; 3],
}

/// Lo que da el diseño al dibujar: de cada fila del árbol su texto, su ícono, la nota de la
/// derecha y si va resaltada; el ícono del comando, el mensaje y las opciones de cada
/// desplegable.
pub struct DelPanel<'f> {
    pub filas: &'f [Fila],
    /// Las filas elegidas (la k: la fila k).
    pub activas: &'f [bool],
    pub icono: Ico,
    pub mensaje: &'f str,
    /// El mensaje es un error (rojo; si no, amarillo).
    pub error: bool,
    pub direccion: &'f [&'f str],
    pub tipo: &'f [&'f str],
    pub herr: &'f [TextoFijo<96>],
    pub tenue: Rgb,
    pub texto: Rgb,
    pub rojo: Rgb,
}

impl Renglones for DelPanel<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        match e {
            fila::ARBOL => self.filas.get(k).map_or("", |f| f.texto.como_str()),
            fila::DIRECCION => self.direccion.get(k).copied().unwrap_or(""),
            fila::TIPO => self.tipo.get(k).copied().unwrap_or(""),
            fila::HERR => self.herr.get(k).map_or("", |t| t.como_str()),
            fila::MATERIAL => super::trabajo::MATERIALES.get(k).copied().unwrap_or(""),
            _ => "",
        }
    }
    fn marca(&self, _e: u8, _k: usize) -> Marca {
        Marca::NINGUNA
    }
    fn resaltada(&self, e: u8, k: usize) -> bool {
        e == fila::ARBOL && self.activas.get(k).copied().unwrap_or(false)
    }
    fn icono_de_la_app(&self, e: u8, _k: usize) -> bool {
        e == fila::ARBOL
    }
    fn nota(&self, e: u8, k: usize) -> &str {
        if e == fila::ARBOL { self.filas.get(k).map_or("", |f| f.extra.como_str()) } else { "" }
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        match e {
            fila::MENSAJE_TITULO | fila::PARAMETROS | fila::RESULTADOS => Some(self.tenue),
            e if e >= fila::VALOR_RESULTADO => Some(self.texto),
            _ => None,
        }
    }
    fn dibujar_icono(&self, e: u8, k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        let verde = Rgb::new(80, 190, 110);
        match e {
            fila::ARBOL => {
                if let Some(f) = self.filas.get(k) {
                    f.icono.dibujar(s, cx, cy, lado, base, acento);
                }
            }
            fila::ACEPTAR => ic::ACEPTAR.dibujar(s, cx, cy, 18, verde, verde),
            fila::CANCELAR => ic::CANCELAR.dibujar(s, cx, cy, 18, self.rojo, self.rojo),
            _ => {}
        }
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        match e {
            fila::ICONO => self.icono.dibujar(s, r.centro().x, r.centro().y, 22, p.texto, p.acento),
            fila::MENSAJE => {
                // La caja teñida (roja si es un error), su raya a la izquierda y el texto.
                let tinte = if self.error { p.destructivo } else { Rgb::new(250, 196, 64) };
                s.fill_rounded_rect(r, 6, mezclar(tinte, p.fondo, if p.oscura { 46 } else { 70 }));
                s.fill_rect(Rect::new(r.x, r.y + 4, 3, r.h.saturating_sub(8)), tinte);
                let mut y = r.y + 7;
                super::envolver(self.mensaje, r.w.saturating_sub(20), &Fuente::PEQUENA, |renglon| {
                    dibujar_texto_con(s, r.x + 12, y, renglon, &Fuente::PEQUENA, p.texto);
                    y += 18;
                });
            }
            _ => {}
        }
    }
}

pub struct PanelDiseno<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    lugares: Option<Lugares>,
}

impl<'a> PanelDiseno<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el panel del diseño no se pudo cargar: {t}")
            }
        };
        // El fondo, sin la raya de abajo de la barra.
        let sin_raya = d.encender(fila::FONDO, capa::BORDE, false);
        debug_assert!(sin_raya, "el fondo tiene borde");
        Self { d, lugares: None }
    }

    /// La capa 0 de cada fila. Solo si cambió.
    pub fn ubicar(&mut self, l: Lugares) {
        if self.lugares == Some(l) {
            return;
        }
        self.lugares = Some(l);
        let p = l.panel;
        let _ = self.d.poner_lugar(fila::FONDO, lugar(p));
        // El borde: la raya de pie en la última columna del panel (de punta a punta).
        let _ = self.d.poner_lugar(fila::BORDE, lugar(Rect::new(p.right() as i32 - 7, p.y - 6, 12, p.h + 12)));
        let _ = self.d.poner_lugar(fila::CABECERA, lugar(l.cabecera));
        for (k, e) in [fila::ARBOL_PESTANA, fila::PROPIEDADES, fila::TRAYECTORIAS].into_iter().enumerate() {
            let _ = self.d.poner_lugar(e, lugar(l.pestanas[k]));
        }
        let _ = self.d.poner_lugar(fila::ARBOL, lugar(l.arbol));
        let _ = self.d.poner_lugar(fila::RAYA, lugar(l.raya));
        let _ = self.d.poner_lugar(fila::CAPA_ANTERIOR, lugar(l.capa_anterior));
        let _ = self.d.poner_lugar(fila::CAPA_SIGUIENTE, lugar(l.capa_siguiente));
        for (e, r) in [(fila::ICONO, l.icono), (fila::ACEPTAR, l.aceptar), (fila::CANCELAR, l.cancelar), (fila::MENSAJE, l.mensaje), (fila::DIRECCION, l.direccion), (fila::FUSIONAR, l.fusionar), (fila::HERR, l.herr), (fila::TIPO, l.tipo), (fila::MATERIAL, l.material)] {
            let _ = self.d.poner_lugar(e, lugar(r));
        }
        let (n, c) = (&Fuente::NEGRITA, &Fuente::PEQUENA);
        self.etiqueta(fila::MENSAJE_TITULO, l.mensaje.x, l.mensaje.y - 20, "Mensaje", n);
        self.etiqueta(fila::PARAMETROS, l.campo.x, l.campo.y - 38, "Parámetros", n);
        self.etiqueta(fila::NOMBRE_ALTURA, l.altura.x, l.altura.y - 18, "Altura (mm)", c);
        self.etiqueta(fila::RESULTADOS, l.resultados.x, l.resultados.y, "Resultados", n);
        self.etiqueta(fila::MATERIAL_TITULO, l.ficha.x, l.ficha.y, "Material", n);
        for (k, m) in l.medidas.iter().enumerate() {
            self.etiqueta(fila::NOMBRE_MEDIDA + k as u8, m.x, m.y - 20, super::trabajo::ETIQUETAS[k], c);
        }
        for (k, nombre) in NOMBRES_RESULTADOS.iter().enumerate() {
            self.etiqueta(fila::NOMBRE_RESULTADO + k as u8, l.resultados.x, l.resultados.y + 24 + 20 * k as i32, nombre, c);
        }
    }

    /// Pone la etiqueta `e` arriba a la izquierda en (`x`, `y`), del ancho de `texto`.
    fn etiqueta(&mut self, e: u8, x: i32, y: i32, texto: &str, f: &Fuente) {
        let w = ancho_texto_con(texto, f);
        let _ = self.d.poner_lugar(e, lugar(Rect::new(x, y, w, f.alto as u32)));
    }

    /// La desplegable `e` (con las opciones del diseño) ofrece `n` y tiene elegida la `k`.
    pub fn opciones(&mut self, e: u8, n: usize, k: usize) {
        let renglones = self.d.tensor(e).map_or(0, |t| t.entero(c0::RENGLONES));
        if renglones != n as i64 || self.indice(e) != k {
            let _ = self.d.poner_cuantos(e, n, Some(k));
        }
    }

    /// La opción elegida de la desplegable `e`.
    fn indice(&self, e: u8) -> usize {
        self.d.valor(e).map_or(0, |v| v.piso().max(0) as usize)
    }

    /// Marca o desmarca «Fusionar resultado».
    pub fn marcar_fusionar(&mut self, si: bool) {
        if (self.indice(fila::FUSIONAR) != 0) != si {
            let _ = self.d.poner_valor(fila::FUSIONAR, q(si as i64));
        }
    }

    /// La zona de la lista abierta de una desplegable, si hay una.
    pub fn lista_abierta(&self) -> Option<Rect> {
        [fila::DIRECCION, fila::HERR, fila::TIPO, fila::MATERIAL].into_iter().find_map(|e| {
            let t = self.d.tensor(e)?;
            (t.visible() && t.bits(c0::ESTADO) & estado::ABIERTO != 0).then(|| {
                let [x, y, w, h] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
                Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
            })
        })
    }

    /// El centro de la opción `k` de la lista abierta (pruebas).
    #[cfg(test)]
    pub fn centro_opcion(&self, k: usize) -> Option<Point2D> {
        let z = self.lista_abierta()?;
        let alto = 30;
        Some(Point2D::new(z.x + 40, z.y + 6 + k as i32 * alto + alto / 2))
    }

    /// Las filas del árbol (su nivel; ninguna es carpeta). El árbol queda sin elegida: lo
    /// elegido lo lleva el diseño.
    pub fn poner_filas(&mut self, niveles: &[u8]) {
        let mut filas = [FilaArbol::nueva(0, false, false); rustgraph_logica::arbol::MAX_FILAS];
        let n = niveles.len().min(filas.len());
        for (f, &nivel) in filas.iter_mut().zip(niveles) {
            *f = FilaArbol::nueva(nivel.min(rustgraph_logica::arbol::MAX_NIVEL), false, false);
        }
        // Son a lo sumo MAX_FILAS, sin pasarse del nivel, y la fila es un árbol: no falla.
        let r = self.d.poner_filas(fila::ARBOL, &filas[..n], None);
        debug_assert!(r.is_ok(), "las filas entran en el árbol");
    }

    /// Lo que se ve: encima, hundida, la marcada del árbol y desde dónde se ve (para pedir
    /// dibujar solo si cambió).
    fn foto(&self) -> u64 {
        let visto = estado::ENCIMA | estado::PRESIONADO;
        (0..TENSORES as u8).fold(0u64, |h, e| {
            let b = self.d.tensor(e).map_or(0, |t| (t.bits(c0::ESTADO) & visto) as u64 ^ (t.entero(c0::MARCADO) as u64) << 8 ^ (li::desde(t) as u64) << 32);
            h.rotate_left(5) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        })
    }

    /// Una vuelta con `entrada` y lo que se cumple. Devuelve (cambió lo que se ve, lo que se
    /// pidió).
    pub fn vuelta(&mut self, entrada: &Entrada, c: Condiciones) -> (bool, Option<Pedido>) {
        let antes = self.foto();
        let s = self.d.vuelta(entrada, c.bits());
        let mut pedido = None;
        for &f in s.funciones() {
            pedido = match f {
                0 => Some(Pedido::PestanaArbol),
                1 => Some(Pedido::PestanaTrayectorias),
                2 => self.d.elegido(fila::ARBOL).map(Pedido::Fila),
                3 => Some(Pedido::CapaAnterior),
                4 => Some(Pedido::CapaSiguiente),
                5 => Some(Pedido::Aceptar),
                6 => Some(Pedido::Cancelar),
                7 => Some(Pedido::Direccion(self.indice(fila::DIRECCION))),
                8 => Some(Pedido::Fusionar(self.indice(fila::FUSIONAR) != 0)),
                9 => Some(Pedido::Herr(self.indice(fila::HERR))),
                10 => Some(Pedido::Tipo(self.indice(fila::TIPO))),
                _ => Some(Pedido::Material(self.indice(fila::MATERIAL))),
            };
        }
        (antes != self.foto() || pedido.is_some(), pedido)
    }

    /// La primera fila del árbol que se ve y cuántas entran.
    pub fn desde_y_visibles(&self) -> (usize, usize) {
        self.d.tensor(fila::ARBOL).map_or((0, 0), |t| (li::desde(t) as usize, li::visibles(t) as usize))
    }

    /// ¿El punto está sobre algo del panel que atiende el director (una pestaña, el árbol, las
    /// flechitas de la capa)?
    pub fn tiene(&self, p: Point2D) -> bool {
        let l = match self.lugares {
            Some(l) => l,
            None => return false,
        };
        // El árbol, solo si se ve (con un comando, su lugar es de las propiedades).
        let arbol = self.d.tensor(fila::ARBOL).is_some_and(|t| t.visible()) && l.arbol.contains(p);
        let propiedad = [fila::ACEPTAR, fila::CANCELAR, fila::DIRECCION, fila::FUSIONAR, fila::HERR, fila::TIPO, fila::MATERIAL].into_iter().any(|e| self.d.tensor(e).is_some_and(|t| t.visible()) && self.d.lugar(e).is_some_and(|[x, y, w, h]| Rect::new(x as i32, y as i32, w as u32, h as u32).contains(p)));
        l.cabecera.contains(p) || arbol || propiedad || l.capa_anterior.contains(p) || l.capa_siguiente.contains(p) || self.lista_abierta().is_some_and(|z| z.contains(p))
    }

    /// Lo dibuja con lo que se cumple ahora (una vuelta quieta con el puntero en `raton`), sin
    /// las listas abiertas ni las ayudas (van encima del lienzo: [`PanelDiseno::dibujar_listas`]).
    /// `textos`: la capa, el nombre del comando, el del campo, cuántos hay elegidos y el valor de
    /// cada resultado. Pone en su lugar lo que mide lo que dice: el texto de la capa (centrado),
    /// el nombre del comando, el del campo, «Elegidos» y cada valor (pegado a la derecha).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, c: Condiciones, raton: Point2D, textos: &[&str; 4 + N_RESULTADOS], del: &DelPanel) {
        self.d.vuelta(&Entrada::en(raton.x as i64, raton.y as i64, rustgraph_logica::Suceso::Nada), c.bits());
        if let Some(l) = self.lugares {
            let f = &Fuente::PEQUENA;
            let w = ancho_texto_con(textos[0], f) as i32;
            let r = Rect::new(l.capa.centro().x - w / 2, l.capa.centro().y - f.alto as i32 / 2, w as u32, f.alto as u32);
            let _ = self.d.poner_lugar(fila::CAPA, lugar(r));
            self.etiqueta(fila::TITULO, l.titulo.x, l.titulo.y, textos[1], &Fuente::NEGRITA);
            self.etiqueta(fila::NOMBRE_CAMPO, l.campo.x, l.campo.y - 18, textos[2], f);
            self.etiqueta(fila::ELEGIDOS, l.elegidos.x, l.elegidos.y, textos[3], f);
            for k in 0..N_RESULTADOS {
                let w = ancho_texto_con(textos[4 + k], f) as i32;
                self.etiqueta(fila::VALOR_RESULTADO + k as u8, l.derecha - 12 - w, l.resultados.y + 24 + 20 * k as i32, textos[4 + k], f);
            }
        }
        dibujar_widgets_con(s, p, &self.d, textos, del);
    }

    /// Las listas abiertas y la ayuda bajo el puntero: encima de todo (del lienzo también).
    pub fn dibujar_listas(&self, s: &Surface, p: &Paleta, textos: &[&str; 4 + N_RESULTADOS], del: &DelPanel) {
        dibujar_listas_con(s, p, &self.d, textos, del);
    }
}
