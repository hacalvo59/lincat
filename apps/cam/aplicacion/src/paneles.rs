//! Paneles de herramientas: acoplados en la franja de debajo de la cinta
//! (centrados; si no entran todos, dos flechitas al final muestran los que
//! quedan afuera) o flotando donde los deje el ratón (se agarran de la izquierda).
//!
//! Cada panel guarda solo su lugar (la «capa 0»: acoplado en tal orden o
//! flotando en tal punto). Lo que muestra lo carga la app cada vez según en qué
//! parte del trabajo se esté y lo elegido, así que moverlo no toca el
//! contenido. Sin memoria dinámica: una tabla fija de paneles con un tope de
//! botones cada uno.
//!
//! Son del catálogo: cada panel es una tabla con su director (el fondo, la agarradera con el
//! título, el aviso de vacío y sus botones con ícono y sus rayas, cada uno con su condición
//! para verse) y la franja es otra (la barra, la marca de dónde cae lo que se arrastra y las
//! dos flechitas). La ayuda de cada botón la da la app (cambia con lo elegido). Este módulo
//! solo ubica: dice dónde va cada fila (la capa 0) y qué condiciones se cumplen.

use crate::cinta::Comando;
use crate::config::TextoFijo;
use crate::iconos::{self as ic, Ico};
use bus::Evento;
use core::fmt::Write;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{icono, variante, widget};
use rustgraph_interfaz::capas::{dibujar_listas_con, dibujar_widgets_con, Renglones};
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Alto de la franja de los paneles.
pub const ALTO_FRANJA: u32 = 40;
/// Botones por panel.
pub const MAX_BOTONES: usize = 24;
/// Lado de cada botón.
const LADO: i32 = 30;
/// Ancho de la agarradera.
const AGARRE: i32 = 14;
const ALTO_PANEL: i32 = ALTO_FRANJA as i32 - 6;
const SEPARACION: i32 = 9;
/// Entre panel y panel acoplados.
const HUECO: i32 = 6;
/// Cada flechita del final de la franja.
const ANCHO_FLECHA: i32 = 22;
/// Lugar que ocupan las dos flechitas (con su margen).
const ANCHO_FLECHAS: i32 = 2 * ANCHO_FLECHA + 2 + 8;

/// Los paneles que hay (su número es el índice en la tabla).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IdPanel {
    /// Uso continuo: elegir, deshacer, borrar… (según la parte del trabajo).
    Edicion = 0,
    /// Encuadrar, vistas y estilo.
    Vista = 1,
    /// Relaciones y cotas de lo elegido (en el sketch).
    Restricciones = 2,
}
pub const N_PANELES: usize = 3;
/// El panel de cada índice de la tabla.
pub const IDS: [IdPanel; N_PANELES] = [IdPanel::Edicion, IdPanel::Vista, IdPanel::Restricciones];
/// Nombre de cada panel en el archivo de lugares.
const CLAVES: [&str; N_PANELES] = ["edicion", "vista", "restricciones"];
const TITULOS: [&str; N_PANELES] = ["Edición", "Vista", "Restricciones"];

/// Dónde está un panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lugar {
    /// En la franja, en ese orden (de izquierda a derecha).
    Acoplado(u8),
    /// Flotando con su esquina en ese punto.
    Flotante(Point2D),
}

/// Cómo se ve un botón.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Clase {
    Normal,
    /// En uso (herramienta activa, vista elegida…).
    Encendido,
    /// Algo que ya está puesto (va después de una raya; el clic lo quita).
    Puesta,
}

#[derive(Copy, Clone)]
struct BotonPanel {
    icono: Ico,
    cmd: Comando,
    ayuda: TextoFijo<48>,
    clase: Clase,
    /// Raya antes del botón.
    raya: bool,
}

const BOTON_VACIO: BotonPanel = BotonPanel { icono: ic::BORRAR, cmd: Comando::App(0), ayuda: TextoFijo::vacio(), clase: Clase::Normal, raya: false };

struct Panel {
    lugar: Lugar,
    /// La app dice si el panel tiene sentido ahora (p. ej. dentro de un sketch).
    aplica: bool,
    /// Acoplado, pero sin lugar en la franja (se llega con las flechitas).
    oculto: bool,
    /// Texto cuando no hay botones (solo se ve acoplado: flotando, se esconde).
    vacio: &'static str,
    /// La raya va antes del botón que se agregue después.
    raya_pendiente: bool,
    botones: [BotonPanel; MAX_BOTONES],
    n: usize,
    /// Rectángulo en la pantalla (lo calcula `ubicar`).
    rect: Rect,
}

/// Agarrado de la agarradera: qué panel, dónde se lo tomó y dónde va el ratón.
#[derive(Copy, Clone, Debug)]
struct Arrastre {
    i: usize,
    dx: i32,
    dy: i32,
    raton: Point2D,
}

// ── Las tablas ───────────────────────────────────────────────────────

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Lugar de partida de cada fila (la app la ubica después).
const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

/// Las filas de un panel.
mod fila {
    pub const FONDO: u8 = 0;
    pub const AGARRE: u8 = 1;
    pub const VACIO: u8 = 2;
    pub const BOTON: u8 = 3;
    pub const RAYA: u8 = BOTON + super::MAX_BOTONES as u8;
}

/// Filas de cada panel: el fondo, la agarradera, el aviso de vacío, los botones y sus rayas.
pub const NP: usize = 3 + 2 * MAX_BOTONES;
/// Filas de la franja: la barra, dónde cae lo arrastrado y las dos flechitas.
pub const NF: usize = 4;
/// Los tensores que toman los paneles de la reserva de `main`.
pub const TENSORES: usize = NF + N_PANELES * NP;

/// La función de cada fila del panel: la agarradera y los botones (`b0`, `b1`…).
static FUNCIONES_PANEL: [&str; 1 + MAX_BOTONES] = ["agarre", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "b10", "b11", "b12", "b13", "b14", "b15", "b16", "b17", "b18", "b19", "b20", "b21", "b22", "b23"];
/// Las condiciones del panel: vacío; el botón k se ve (`b`k), está encendido (`a`k) y lleva raya
/// antes (`r`k).
static CONDICIONES_PANEL: [&str; 1 + 3 * MAX_BOTONES] = ["vacio", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "b10", "b11", "b12", "b13", "b14", "b15", "b16", "b17", "b18", "b19", "b20", "b21", "b22", "b23", "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10", "a11", "a12", "a13", "a14", "a15", "a16", "a17", "a18", "a19", "a20", "a21", "a22", "a23", "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "r16", "r17", "r18", "r19", "r20", "r21", "r22", "r23"];
const TEXTOS_PANEL: [&str; 1] = ["vacio"];

const AYUDA_AGARRE: &str = "Arrastralo: a la franja lo acopla; afuera, flota";

const fn tabla_panel(titulo: &'static str) -> Relaciones<NP, 0> {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::HERRAMIENTA, titulo, CERO, "agarre"));
    declarar(r.variante(variante::CHICA));
    declarar(r.ayuda(AYUDA_AGARRE));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("vacio"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("vacio"));
    let mut k = 0;
    while k < MAX_BOTONES {
        declarar(r.agregar(widget::HERRAMIENTA, "", CERO, FUNCIONES_PANEL[1 + k]));
        declarar(r.ayuda_de_la_app());
        declarar(r.ver(CONDICIONES_PANEL[1 + k]));
        declarar(r.activo_si(CONDICIONES_PANEL[1 + MAX_BOTONES + k]));
        k += 1;
    }
    let mut k = 0;
    while k < MAX_BOTONES {
        declarar(r.agregar(widget::SEPARADOR, "", CERO, ""));
        declarar(r.ver(CONDICIONES_PANEL[1 + 2 * MAX_BOTONES + k]));
        k += 1;
    }
    r
}

static TABLAS: [Relaciones<NP, 0>; N_PANELES] = [tabla_panel(TITULOS[0]), tabla_panel(TITULOS[1]), tabla_panel(TITULOS[2])];

/// Las filas de la franja.
mod franja {
    pub const BARRA: u8 = 0;
    pub const SOLTAR: u8 = 1;
    pub const ANTES: u8 = 2;
    pub const DESPUES: u8 = 3;
}

static FUNCIONES_FRANJA: [&str; 2] = ["antes", "despues"];
static CONDICIONES_FRANJA: [&str; 4] = ["antes", "despues", "flechas", "soltar"];

const fn tabla_franja() -> Relaciones<NF, 0> {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::HERRAMIENTAS, "", CERO, ""));
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.ver("soltar"));
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "antes"));
    declarar(r.icono(icono::ATRAS));
    declarar(r.si("antes"));
    declarar(r.ver("flechas"));
    declarar(r.ayuda_de_la_app());
    declarar(r.agregar(widget::HERRAMIENTA, "", CERO, "despues"));
    declarar(r.icono(icono::ADELANTE));
    declarar(r.si("despues"));
    declarar(r.ver("flechas"));
    declarar(r.ayuda_de_la_app());
    r
}

static TABLA_FRANJA: Relaciones<NF, 0> = tabla_franja();

/// Carga una tabla de los paneles. Si no carga es una falla del programa (la tabla es fija y la
/// prueban las pruebas): lo dice y para.
fn cargar<'a, const N: usize>(tabla: &'static Relaciones<N, 0>, funciones: &'static [&'static str], condiciones: &'static [&'static str], textos: &'static [&'static str], tensores: &'a mut [TensorWidget]) -> Director<'static, &'a mut [TensorWidget], N, 0> {
    // Los paneles flotan en cualquier lugar de la pantalla: la de la tabla es grande.
    let app = Aplicacion { funciones, condiciones, textos, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
    match Director::cargar(tabla, &app, tensores) {
        Ok(d) => d,
        Err(e) => {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("un panel del CAM no se pudo cargar: {t}")
        }
    }
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// Lo que se ve de cada fila: encima y hundida (para pedir dibujar solo si cambió).
fn foto<const N: usize>(d: &Director<'static, &mut [TensorWidget], N, 0>) -> u64 {
    let visto = estado::ENCIMA | estado::PRESIONADO;
    (0..N as u8).fold(0u64, |h, e| {
        let b = d.tensor(e).map_or(0, |t| (t.bits(c0::ESTADO) & visto) as u64 | (t.visible() as u64) << 8);
        h.rotate_left(5) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    })
}

/// ¿Hay algo hundido en la tabla?
fn hundido<const N: usize>(d: &Director<'static, &mut [TensorWidget], N, 0>) -> bool {
    (0..N as u8).any(|e| d.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & estado::PRESIONADO != 0))
}

/// Lejos de todo: lo que se le da a una tabla que no tiene el puntero encima.
const AFUERA: Entrada = Entrada::en(-(1 << 20), -(1 << 20), Suceso::Movio);

/// Lo que da la app al dibujar un panel: la ayuda y el ícono de cada botón.
struct DibujoPanel<'p>(&'p Panel);

impl Renglones for DibujoPanel<'_> {
    fn texto(&self, e: u8, _k: usize) -> &str {
        let k = (e as usize).wrapping_sub(fila::BOTON as usize);
        if k < self.0.n { self.0.botones[k].ayuda.como_str() } else { "" }
    }
    fn dibujar_icono(&self, e: u8, _k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        if e == fila::AGARRE {
            ic::AGARRE.dibujar(s, cx, cy, lado, base, acento);
            return;
        }
        let k = (e as usize).wrapping_sub(fila::BOTON as usize);
        if k < self.0.n {
            self.0.botones[k].icono.dibujar(s, cx, cy, lado, base, acento);
        }
    }
}

/// Lo que da la app al dibujar la franja: la ayuda de las flechitas.
struct DibujoFranja {
    antes: bool,
    despues: bool,
}

impl Renglones for DibujoFranja {
    fn texto(&self, e: u8, _k: usize) -> &str {
        match (e, self.antes, self.despues) {
            (franja::ANTES, true, _) => "Más paneles a la izquierda",
            (franja::ANTES, false, _) => "No hay más paneles a la izquierda",
            (franja::DESPUES, _, true) => "Más paneles a la derecha",
            (franja::DESPUES, _, false) => "No hay más paneles a la derecha",
            _ => "",
        }
    }
}

pub struct Paneles<'a> {
    paneles: [Panel; N_PANELES],
    /// La tabla de cada panel.
    d: [Director<'static, &'a mut [TensorWidget], NP, 0>; N_PANELES],
    /// La de la franja.
    df: Director<'static, &'a mut [TensorWidget], NF, 0>,
    franja: Rect,
    pantalla: Rect,
    arrastre: Option<Arrastre>,
    /// Primer acoplado que se muestra cuando no entran todos.
    primero: usize,
    /// Las flechitas (solo si no entran todos) y si hay algo para cada lado.
    flechas: Option<(Rect, Rect)>,
    hay_antes: bool,
    hay_despues: bool,
    /// Algún panel cambió de lugar (la app lo guarda y lo baja).
    pub movido: bool,
}

impl<'a> Paneles<'a> {
    /// `tensores`: [`TENSORES`] de la reserva de `main`.
    pub fn nuevos(tensores: &'a mut [TensorWidget]) -> Self {
        const P: Panel = Panel { lugar: Lugar::Acoplado(0), aplica: false, oculto: false, vacio: "", raya_pendiente: false, botones: [BOTON_VACIO; MAX_BOTONES], n: 0, rect: Rect { x: 0, y: 0, w: 0, h: 0 } };
        let mut paneles = [P; N_PANELES];
        for (i, p) in paneles.iter_mut().enumerate() {
            p.lugar = Lugar::Acoplado(i as u8);
        }
        let (tf, resto) = tensores.split_at_mut(NF);
        let (t0, resto) = resto.split_at_mut(NP);
        let (t1, resto) = resto.split_at_mut(NP);
        let t2 = &mut resto[..NP];
        let panel = |i: usize, t: &'a mut [TensorWidget]| cargar(&TABLAS[i], &FUNCIONES_PANEL, &CONDICIONES_PANEL, &TEXTOS_PANEL, t);
        Self {
            paneles,
            d: [panel(0, t0), panel(1, t1), panel(2, t2)],
            df: cargar(&TABLA_FRANJA, &FUNCIONES_FRANJA, &CONDICIONES_FRANJA, &[], tf),
            franja: Rect { x: 0, y: 0, w: 0, h: 0 },
            pantalla: Rect { x: 0, y: 0, w: 0, h: 0 },
            arrastre: None,
            primero: 0,
            flechas: None,
            hay_antes: false,
            hay_despues: false,
            movido: false,
        }
    }

    // ── Contenido (lo carga la app) ──────────────────────────────────

    /// Vacía el panel, dice si tiene sentido ahora y qué dice sin botones.
    pub fn empezar(&mut self, id: IdPanel, aplica: bool, vacio: &'static str) {
        let p = &mut self.paneles[id as usize];
        p.aplica = aplica;
        p.vacio = vacio;
        p.n = 0;
        p.raya_pendiente = false;
    }

    /// Agrega un botón. Lo puesto va después de una raya.
    pub fn agregar(&mut self, id: IdPanel, icono: Ico, cmd: Comando, ayuda: &str, clase: Clase) {
        let p = &mut self.paneles[id as usize];
        if p.n < MAX_BOTONES {
            let primera_puesta = clase == Clase::Puesta && p.n > 0 && p.botones[p.n - 1].clase != Clase::Puesta;
            let raya = p.n > 0 && (p.raya_pendiente || primera_puesta);
            p.botones[p.n] = BotonPanel { icono, cmd, ayuda: TextoFijo::de(ayuda), clase, raya };
            p.n += 1;
            p.raya_pendiente = false;
        }
    }

    /// Raya antes del próximo botón (grupos dentro de un panel).
    pub fn raya(&mut self, id: IdPanel) {
        self.paneles[id as usize].raya_pendiente = true;
    }

    pub fn lugar(&self, id: IdPanel) -> Lugar {
        self.paneles[id as usize].lugar
    }

    pub fn fijar_lugar(&mut self, id: IdPanel, l: Lugar) {
        self.paneles[id as usize].lugar = l;
        self.renumerar();
        self.ubicar(self.franja, self.pantalla);
    }

    /// ¿Se ve el panel? Acoplado se ve siempre que tenga sentido y entre en
    /// la franja (con su aviso si está vacío); flotando, solo si tiene algo
    /// para ofrecer.
    pub fn visible(&self, id: IdPanel) -> bool {
        self.visible_i(id as usize)
    }

    /// ¿Tiene sentido ahora? (Aunque esté oculto por falta de lugar.)
    fn presente(&self, i: usize) -> bool {
        let p = &self.paneles[i];
        if self.arrastre.is_some_and(|a| a.i == i) {
            return true;
        }
        p.aplica && (p.n > 0 || matches!(p.lugar, Lugar::Acoplado(_)))
    }

    fn visible_i(&self, i: usize) -> bool {
        let arrastrado = self.arrastre.is_some_and(|a| a.i == i);
        self.presente(i) && (arrastrado || !self.paneles[i].oculto)
    }

    pub fn rect(&self, id: IdPanel) -> Rect {
        self.paneles[id as usize].rect
    }

    /// ¿Un panel flotante (o uno que se está arrastrando) tapa el punto `p`?
    pub fn tapa(&self, p: Point2D) -> bool {
        (0..N_PANELES).any(|i| {
            let flota = !matches!(self.paneles[i].lugar, Lugar::Acoplado(_)) || self.arrastre.is_some_and(|a| a.i == i);
            flota && self.visible_i(i) && self.paneles[i].rect.contains(p)
        })
    }

    /// Las flechitas, si no entran todos los acoplados: (anteriores, siguientes).
    pub fn flechas(&self) -> Option<(Rect, Rect)> {
        self.flechas
    }

    /// ¿Quedó afuera de la franja por falta de lugar?
    pub fn oculto(&self, id: IdPanel) -> bool {
        self.presente(id as usize) && self.paneles[id as usize].oculto
    }

    /// Centro de la agarradera (para las pruebas y para quien la busque).
    pub fn centro_agarre(&self, id: IdPanel) -> Point2D {
        let r = self.rect(id);
        Point2D::new(r.x + AGARRE / 2, r.centro().y)
    }

    /// Centro del botón con esa ayuda, si está.
    pub fn centro_boton(&self, id: IdPanel, ayuda: &str) -> Option<Point2D> {
        let i = id as usize;
        let p = &self.paneles[i];
        (0..p.n).find(|&k| p.botones[k].ayuda.como_str() == ayuda).map(|k| self.rect_boton(i, k).centro())
    }

    /// Ayudas de los botones (para las pruebas): `f(ayuda, clase)`.
    pub fn botones(&self, id: IdPanel, mut f: impl FnMut(&str, Clase)) {
        let p = &self.paneles[id as usize];
        for b in &p.botones[..p.n] {
            f(b.ayuda.como_str(), b.clase);
        }
    }

    // ── Disposición ──────────────────────────────────────────────────

    fn ancho_cabeza(i: usize) -> i32 {
        AGARRE + 6 + ancho_texto_con(TITULOS[i], &Fuente::PEQUENA) as i32 + 10
    }

    fn ancho(&self, i: usize) -> i32 {
        let p = &self.paneles[i];
        let mut w = Self::ancho_cabeza(i);
        if p.n == 0 {
            w += ancho_texto_con(p.vacio, &Fuente::PEQUENA) as i32 + 10;
        } else {
            w += p.n as i32 * (LADO + 2) + 8 + p.botones[..p.n].iter().filter(|b| b.raya).count() as i32 * SEPARACION;
        }
        w
    }

    /// Ubica los paneles: los acoplados centrados en la franja (si no entran,
    /// los que entran desde `primero` y las flechitas al final); los
    /// flotantes donde están, sin salirse de la pantalla.
    pub fn ubicar(&mut self, franja: Rect, pantalla: Rect) {
        self.franja = franja;
        self.pantalla = pantalla;
        // Los acoplados que tienen sentido, en orden (el que se arrastra no cuenta).
        let mut orden = [0usize; N_PANELES];
        let mut n = 0;
        for i in 0..N_PANELES {
            self.paneles[i].oculto = false;
            let arrastrado = self.arrastre.is_some_and(|a| a.i == i);
            if matches!(self.paneles[i].lugar, Lugar::Acoplado(_)) && !arrastrado && self.presente(i) {
                orden[n] = i;
                n += 1;
            }
        }
        orden[..n].sort_unstable_by_key(|&i| match self.paneles[i].lugar {
            Lugar::Acoplado(k) => k,
            Lugar::Flotante(_) => u8::MAX,
        });
        let mut anchos = [0i32; N_PANELES];
        for k in 0..n {
            anchos[k] = self.ancho(orden[k]);
        }
        let total = |de: usize, a: usize| anchos[de..a].iter().sum::<i32>() + HUECO * (a - de).saturating_sub(1) as i32;
        let lugar = franja.w as i32 - 2 * HUECO;
        let (de, a, izq, der);
        if total(0, n) <= lugar {
            (de, a) = (0, n);
            (izq, der) = (franja.x + HUECO, franja.right() as i32 - HUECO);
            self.primero = 0;
            self.flechas = None;
        } else {
            // No entran: desde `primero`, los que quepan (al menos uno), y las flechitas.
            let lugar = lugar - ANCHO_FLECHAS;
            self.primero = self.primero.min(n.saturating_sub(1));
            // Si sobra lugar a la derecha, se corre para atrás.
            while self.primero > 0 && total(self.primero - 1, n) <= lugar {
                self.primero -= 1;
            }
            let mut fin = self.primero + 1;
            while fin < n && total(self.primero, fin + 1) <= lugar {
                fin += 1;
            }
            (de, a) = (self.primero, fin);
            (izq, der) = (franja.x + HUECO, franja.right() as i32 - HUECO - ANCHO_FLECHAS);
            let y = franja.y + (franja.h as i32 - ANCHO_FLECHA) / 2;
            let x = franja.right() as i32 - HUECO - 2 * ANCHO_FLECHA - 2;
            self.flechas = Some((Rect::new(x, y, ANCHO_FLECHA as u32, ANCHO_FLECHA as u32), Rect::new(x + ANCHO_FLECHA + 2, y, ANCHO_FLECHA as u32, ANCHO_FLECHA as u32)));
        }
        self.hay_antes = de > 0;
        self.hay_despues = a < n;
        for &i in orden[..de].iter().chain(&orden[a..n]) {
            self.paneles[i].oculto = true;
        }
        // Centrados en el lugar que hay (si uno solo no entra, desde la izquierda).
        let mut x = (izq + (der - izq - total(de, a)) / 2).max(izq);
        for k in de..a {
            let i = orden[k];
            self.paneles[i].rect = Rect::new(x, franja.y + 3, anchos[k] as u32, ALTO_PANEL as u32);
            x += anchos[k] + HUECO;
        }
        for i in 0..N_PANELES {
            let w = self.ancho(i);
            let esquina = match (self.arrastre, self.paneles[i].lugar) {
                (Some(a), _) if a.i == i => Point2D::new(a.raton.x - a.dx, a.raton.y - a.dy),
                (_, Lugar::Flotante(e)) => e,
                _ => continue,
            };
            let e = self.dentro_de_pantalla(esquina, w);
            self.paneles[i].rect = Rect::new(e.x, e.y, w as u32, ALTO_PANEL as u32);
        }
        self.poner_lugares();
    }

    /// La esquina de un panel de ancho `w` para que entre entero en la pantalla.
    fn dentro_de_pantalla(&self, e: Point2D, w: i32) -> Point2D {
        let s = self.pantalla;
        let x = e.x.min(s.right() as i32 - w).max(s.x);
        let y = e.y.min(s.bottom() as i32 - ALTO_PANEL).max(s.y);
        Point2D::new(x, y)
    }

    fn rect_agarre(&self, i: usize) -> Rect {
        let r = self.paneles[i].rect;
        // La agarradera y el título: de ahí se arrastra.
        Rect::new(r.x, r.y, (Self::ancho_cabeza(i) - 4) as u32, r.h)
    }

    fn rect_boton(&self, i: usize, k: usize) -> Rect {
        let p = &self.paneles[i];
        let mut x = p.rect.x + Self::ancho_cabeza(i);
        for (j, b) in p.botones[..p.n].iter().enumerate() {
            if b.raya {
                x += SEPARACION;
            }
            if j == k {
                return Rect::new(x, p.rect.y + (ALTO_PANEL - LADO) / 2, LADO as u32, LADO as u32);
            }
            x += LADO + 2;
        }
        Rect::new(0, 0, 0, 0)
    }

    /// Panel visible bajo `p` (el de más arriba: los flotantes tapan a los acoplados).
    fn panel_en(&self, p: Point2D) -> Option<usize> {
        let flotante = |i: usize| matches!(self.paneles[i].lugar, Lugar::Flotante(_));
        let mut hallado = None;
        for i in 0..N_PANELES {
            if self.visible_i(i) && self.paneles[i].rect.contains(p) && (hallado.is_none() || flotante(i)) {
                hallado = Some(i);
            }
        }
        hallado
    }

    /// Los acoplados quedan numerados 0, 1, 2… sin huecos.
    fn renumerar(&mut self) {
        let mut orden = [(u8::MAX, 0usize); N_PANELES];
        let mut n = 0;
        for (i, p) in self.paneles.iter().enumerate() {
            if let Lugar::Acoplado(k) = p.lugar {
                orden[n] = (k, i);
                n += 1;
            }
        }
        orden[..n].sort_unstable();
        for (k, &(_, i)) in orden[..n].iter().enumerate() {
            self.paneles[i].lugar = Lugar::Acoplado(k as u8);
        }
    }

    /// Suelta el panel `i` con el ratón en `p`.
    fn soltar(&mut self, a: Arrastre, p: Point2D) {
        let i = a.i;
        if self.franja.contains(p) {
            // Va antes del primer acoplado visible con el centro a la derecha
            // del ratón; si no hay, después del último que se ve.
            let mut antes_de: Option<u8> = None;
            let mut ultimo: Option<u8> = None;
            for (j, q) in self.paneles.iter().enumerate() {
                if let Lugar::Acoplado(k) = q.lugar {
                    if j != i && self.visible_i(j) {
                        ultimo = Some(ultimo.map_or(k, |u| u.max(k)));
                        if q.rect.centro().x > p.x {
                            antes_de = Some(antes_de.map_or(k, |a| a.min(k)));
                        }
                    }
                }
            }
            let orden = antes_de.unwrap_or_else(|| ultimo.map_or(0, |u| u.saturating_add(1)));
            for (j, q) in self.paneles.iter_mut().enumerate() {
                if let Lugar::Acoplado(k) = q.lugar {
                    if j != i && k >= orden {
                        q.lugar = Lugar::Acoplado(k.saturating_add(1));
                    }
                }
            }
            self.paneles[i].lugar = Lugar::Acoplado(orden);
        } else {
            let w = self.ancho(i);
            self.paneles[i].lugar = Lugar::Flotante(self.dentro_de_pantalla(Point2D::new(p.x - a.dx, p.y - a.dy), w));
        }
        self.renumerar();
        self.movido = true;
    }

    pub fn arrastrando(&self) -> bool {
        self.arrastre.is_some()
    }

    /// Pone cada fila de las tablas en su lugar: la franja, sus flechitas y dónde cae lo que
    /// se arrastra; cada panel con su fondo, su agarradera, el aviso de vacío, sus botones y
    /// sus rayas. Lo escondido se queda donde estaba.
    fn poner_lugares(&mut self) {
        let f = self.franja;
        if f.h > 0 {
            let _ = self.df.poner_lugar(franja::BARRA, lugar(f));
            let _ = self.df.poner_lugar(franja::SOLTAR, lugar(Rect::new(f.x + 2, f.y + 2, f.w.saturating_sub(4), f.h.saturating_sub(4))));
        }
        if let Some((izq, der)) = self.flechas {
            let _ = self.df.poner_lugar(franja::ANTES, lugar(izq));
            let _ = self.df.poner_lugar(franja::DESPUES, lugar(der));
        }
        for i in 0..N_PANELES {
            let r = self.paneles[i].rect;
            if r.w == 0 {
                continue;
            }
            let cabeza = Self::ancho_cabeza(i);
            let _ = self.d[i].poner_lugar(fila::FONDO, lugar(r));
            // La agarradera es un botón chico (el ícono y el título al lado, arriba): a la altura
            // de un renglón, centrada. Para agarrarla vale el alto entero (`rect_agarre`).
            let a = self.rect_agarre(i);
            let _ = self.d[i].poner_lugar(fila::AGARRE, lugar(Rect::new(a.x, r.centro().y - 11, a.w, 22)));
            let p = &self.paneles[i];
            if p.n == 0 {
                let w = ancho_texto_con(p.vacio, &Fuente::PEQUENA) + 10;
                let _ = self.d[i].poner_textos(&[p.vacio]);
                let _ = self.d[i].poner_lugar(fila::VACIO, lugar(Rect::new(r.x + cabeza, r.centro().y - 10, w, 20)));
            }
            for k in 0..p.n {
                let b = self.rect_boton(i, k);
                let _ = self.d[i].poner_lugar(fila::BOTON + k as u8, lugar(b));
                if p.botones[k].raya {
                    // La raya del catálogo va a 6 píxeles de su izquierda: en el medio del hueco.
                    let _ = self.d[i].poner_lugar(fila::RAYA + k as u8, lugar(Rect::new(b.x - SEPARACION / 2 - 7, b.y, SEPARACION as u32, LADO as u32)));
                }
            }
        }
    }

    /// Las condiciones de la tabla del panel `i`.
    fn condiciones(&self, i: usize) -> u128 {
        let p = &self.paneles[i];
        let mut c = (p.n == 0) as u128;
        for (k, b) in p.botones[..p.n].iter().enumerate() {
            c |= 1 << (1 + k);
            c |= ((b.clase != Clase::Normal) as u128) << (1 + MAX_BOTONES + k);
            c |= (b.raya as u128) << (1 + 2 * MAX_BOTONES + k);
        }
        c
    }

    /// Las condiciones de la franja.
    fn condiciones_franja(&self) -> u128 {
        let soltar = self.arrastre.is_some_and(|a| self.franja.contains(a.raton));
        self.hay_antes as u128 | (self.hay_despues as u128) << 1 | (self.flechas.is_some() as u128) << 2 | (soltar as u128) << 3
    }

    fn foto_todo(&self) -> u64 {
        self.d.iter().fold(foto(&self.df), |h, d| h.rotate_left(9) ^ foto(d))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// `(redibujar, comando, usado)`. Un clic en un panel (aunque no en un
    /// botón) es del panel; el movimiento solo se lo queda si se arrastra.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<Comando>, bool) {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return (false, None, false),
        };
        if let Some(a) = self.arrastre {
            match *ev {
                Evento::MouseMove(_) => {
                    self.arrastre = Some(Arrastre { raton: p, ..a });
                    self.ubicar(self.franja, self.pantalla);
                }
                Evento::MouseSuelto(_) => {
                    self.arrastre = None;
                    self.soltar(a, p);
                    self.ubicar(self.franja, self.pantalla);
                }
                _ => {}
            }
            let c = self.condiciones_franja();
            self.df.vuelta(&AFUERA, c);
            return (true, None, true);
        }
        let encima = self.panel_en(p);
        // Agarrar de la agarradera empieza a arrastrar (el botón de la agarradera no se hunde).
        if let (Evento::MouseClick(_), Some(i)) = (ev, encima) {
            if self.rect_agarre(i).contains(p) {
                let r = self.paneles[i].rect;
                self.arrastre = Some(Arrastre { i, dx: p.x - r.x, dy: p.y - r.y, raton: p });
                let c = self.condiciones(i);
                self.d[i].vuelta(&AFUERA, c);
                return (true, None, true);
            }
        }
        let antes = self.foto_todo();
        let habia_hundido = hundido(&self.df) || self.d.iter().any(hundido);
        let real = Entrada::de_evento(ev, p);
        let mut cmd = None;
        // Cada panel ve el puntero solo si es el de más arriba bajo él; los demás, afuera (el
        // soltar le llega a todos: el que tenía algo hundido lo suelta).
        for i in 0..N_PANELES {
            let e = if encima == Some(i) || matches!(ev, Evento::MouseSuelto(_)) { real } else { AFUERA };
            let c = if self.visible_i(i) { self.condiciones(i) } else { 0 };
            let s = self.d[i].vuelta(&e, c);
            if let Some(&f) = s.funciones().last() {
                let k = (f as usize).wrapping_sub(1);
                if k < self.paneles[i].n {
                    cmd = Some(self.paneles[i].botones[k].cmd);
                }
            }
        }
        let e = if encima.is_none() && self.franja.h > 0 { real } else { AFUERA };
        let c = self.condiciones_franja();
        let s = self.df.vuelta(&e, c);
        let mut corrio = false;
        for &f in s.funciones() {
            match FUNCIONES_FRANJA.get(f as usize) {
                Some(&"antes") if self.hay_antes => self.primero -= 1,
                Some(&"despues") if self.hay_despues => self.primero += 1,
                _ => continue,
            }
            corrio = true;
        }
        if corrio {
            self.ubicar(self.franja, self.pantalla);
        }
        let en_flechas = self.flechas.is_some_and(|(i, d)| i.contains(p) || d.contains(p));
        let usado = match *ev {
            Evento::MouseClick(_) => encima.is_some() || en_flechas,
            Evento::MouseSuelto(_) => habia_hundido,
            _ => false,
        };
        (antes != self.foto_todo() || cmd.is_some() || corrio, cmd, usado)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    fn dibujar_panel(&self, s: &Surface, p: &Paleta, i: usize) {
        dibujar_widgets_con(s, p, &self.d[i], &[self.paneles[i].vacio], &DibujoPanel(&self.paneles[i]));
    }

    /// La franja, sus flechitas y los paneles acoplados.
    pub fn dibujar_franja(&self, s: &Surface, p: &Paleta) {
        if self.franja.h == 0 {
            return;
        }
        dibujar_widgets_con(s, p, &self.df, &[], &DibujoFranja { antes: self.hay_antes, despues: self.hay_despues });
        for i in 0..N_PANELES {
            if matches!(self.paneles[i].lugar, Lugar::Acoplado(_)) && !self.arrastre.is_some_and(|a| a.i == i) && self.visible_i(i) {
                self.dibujar_panel(s, p, i);
            }
        }
    }

    /// Los flotantes y el que se arrastra (encima de la vista).
    pub fn dibujar_flotantes(&self, s: &Surface, p: &Paleta) {
        for i in 0..N_PANELES {
            let arrastrado = self.arrastre.is_some_and(|a| a.i == i);
            if (matches!(self.paneles[i].lugar, Lugar::Flotante(_)) || arrastrado) && self.visible_i(i) {
                self.dibujar_panel(s, p, i);
            }
        }
    }

    /// Ayuda del botón o la flechita bajo el ratón (al final: queda encima de todo).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        if self.arrastre.is_some() {
            return;
        }
        if self.franja.h > 0 {
            dibujar_listas_con(s, p, &self.df, &[], &DibujoFranja { antes: self.hay_antes, despues: self.hay_despues });
        }
        for i in 0..N_PANELES {
            if self.visible_i(i) {
                dibujar_listas_con(s, p, &self.d[i], &[self.paneles[i].vacio], &DibujoPanel(&self.paneles[i]));
            }
        }
    }

    // ── Archivo de lugares ───────────────────────────────────────────

    /// Lee los lugares (`vista = acoplado 1` o `= flotante x y`).
    /// Lo que no se entiende se deja como estaba.
    pub fn leer(&mut self, texto: &[u8]) {
        let Ok(t) = core::str::from_utf8(texto) else { return };
        for linea in t.lines() {
            let linea = linea.trim();
            if linea.starts_with('#') {
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { continue };
            let Some(i) = CLAVES.iter().position(|&c| c == clave.trim()) else { continue };
            let mut partes = valor.split_whitespace();
            let lugar = match (partes.next(), partes.next().and_then(|v| v.parse::<i32>().ok()), partes.next().and_then(|v| v.parse::<i32>().ok())) {
                (Some("acoplado"), Some(k), None) if (0..=u8::MAX as i32).contains(&k) => Lugar::Acoplado(k as u8),
                (Some("flotante"), Some(x), Some(y)) => Lugar::Flotante(Point2D::new(x, y)),
                _ => continue,
            };
            self.paneles[i].lugar = lugar;
        }
        self.renumerar();
    }

    /// Escribe los lugares, una línea por panel.
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        salida(b"# Lugar de los paneles del CAM (lo escribe el programa al moverlos)\n");
        for (i, p) in self.paneles.iter().enumerate() {
            let mut l: TextoFijo<64> = TextoFijo::vacio();
            let _ = match p.lugar {
                Lugar::Acoplado(k) => writeln!(l, "{} = acoplado {}", CLAVES[i], k),
                Lugar::Flotante(e) => writeln!(l, "{} = flotante {} {}", CLAVES[i], e.x, e.y),
            };
            salida(l.como_bytes());
        }
    }
}
