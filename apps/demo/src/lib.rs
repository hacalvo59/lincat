//! Lógica del demo (showroom), separada de la pantalla y de la entrada para
//! poder probarla sin hardware: `main.rs` solo abre DRM/evdev y le pasa a la
//! `App` los eventos y el buffer trasero.
//!
//! - Izquierda: una ventana del catálogo con botones, casilla y deslizador ([`TABLA`]).
//! - Derecha: vista cartesiana (una vista del catálogo) con malla, ejes y el boceto (puntos con
//!   snap): ese contenido lo dibuja el demo.
//! - Abajo: la barra de estado (un panel y etiquetas del catálogo).
//! - Ventanas del escritorio (ObjetoUniversal): clic para seleccionar, arrastre
//!   para mover, botones de cabecera (minimizar/cerrar), flechas del teclado
//!   numérico para mover, R rota (cuaternión), +/- escalan, T/Q pintan la capa 1,
//!   M minimiza/restaura, X cierra.
//! - Capas (norma de RustGraph: cada capa se dibuja una vez): lo que no flota (fondo, la ventana
//!   del muestrario, la vista, la barra) es la VENTANA, la capa de abajo: vive en su memoria y
//!   solo se redibuja la zona que cambia ella misma. Las piezas del catálogo avisan lo que
//!   cambió por el bus (`tomar_cambios`) y su zona se redibuja. Las ventanas A, B y C son
//!   widgets del compositor: sus matrices se dibujan una vez y moverlas,
//!   rotarlas o escalarlas solo arma esa zona (ventana copiada + capas encima).
#![cfg_attr(not(test), no_std)]

use escritorio::escritorio::Escritorio;
use bus::evento_registro::Evento as EventoRegistro;
use escritorio::logica::{COMPUTO_ARCO, COMPUTO_CERRADO, COMPUTO_LINEA};
use escritorio::objeto::{BotonCabecera, ObjetoUniversal, ACTIVO, CON_MARCO, VISIBLE};
use compositor::{Compositor, Error as ErrorCapas};
use escritorio::contenido::{Contenido, ErrorContenido, CELDAS_BLOQUE};
use escritorio::objeto::ConContenido;
use bus::{Bus, Evento};
use input as tecla;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_interfaz::puntero::{dibujar_puntero, ALTO_PUNTERO, ANCHO_PUNTERO};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, Suceso};
use rustgraph_render::{rasterizaciones_totales, reiniciar_rasterizaciones, Danio, DanioDoble, Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, lo_que_entra, Fuente};

pub use rustgraph_logica::TensorWidget;

// ── La tabla del catálogo ────────────────────────────────────────────

/// Las filas de la tabla.
pub mod fila {
    /// La ventana del muestrario (su ✕ sale del demo).
    pub const VENTANA: u8 = 0;
    pub const TEMA: u8 = 1;
    pub const MALLA: u8 = 2;
    pub const SALIR: u8 = 3;
    pub const AYUDA1: u8 = 4;
    pub const AYUDA3: u8 = 6;
    pub const CASILLA: u8 = 7;
    pub const PASO: u8 = 8;
    pub const AYUDA4: u8 = 9;
    pub const AYUDA6: u8 = 11;
    /// La vista cartesiana: su contenido (malla, ejes, boceto) lo dibuja el demo.
    pub const VISTA: u8 = 12;
    /// La barra de estado: el fondo, los números, el plano y «ESC: salir».
    pub const BARRA: u8 = 13;
    pub const ESTADO: u8 = 14;
    pub const PLANO: u8 = 15;
    pub const ESC: u8 = 16;
}

/// Los tensores que toma de la reserva de `main` (ver [`Memoria`]).
pub const TENSORES: usize = 17;

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// Un lugar en píxeles.
const fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(w), q(h)])
}

/// La ventana del muestrario: dónde va y su ancho (el alto depende de la pantalla).
const VX: i64 = 16;
const VY: i64 = 28;
const VW: i64 = 310;

/// Las piezas, declaradas. Si tuvieran un error, no compilaría.
pub static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::VENTANA, "RustGraph · estilos", en(VX, VY, VW, 300), "salir"));
    declarar(r.agregar(widget::BOTON, "Tema", en(VX + 12, VY + 58, 120, 40), "tema"));
    declarar(r.agregar(widget::BOTON, "Malla", en(VX + 144, VY + 58, 120, 40), "malla"));
    declarar(r.agregar(widget::BOTON, "Salir", en(VX + 12, VY + 110, 120, 40), "salir"));
    declarar(r.agregar(widget::ETIQUETA, "Tab mueve el foco", en(VX + 144, VY + 108, 160, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "Esp/Ent activan", en(VX + 144, VY + 128, 160, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "Arrastrá la malla", en(VX + 144, VY + 148, 160, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::CASILLA, "Mostrar malla", en(VX + 12, VY + 178, 260, 24), "casilla"));
    declarar(r.agregar(widget::DESLIZADOR, "Paso", en(VX + 12, VY + 214, 280, 44), "paso"));
    declarar(r.rango(q(16), q(120)));
    declarar(r.agregar(widget::ETIQUETA, "Rueda: zoom también", en(VX + 12, VY + 272, 280, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "Clic corto: punto · C limpia", en(VX + 12, VY + 292, 280, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "Las piezas son del catálogo", en(VX + 12, VY + 312, 280, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::VISTA, "", en(0, 0, 64, 64), ""));
    declarar(r.agregar(widget::PANEL, "", en(0, 0, 64, 40), ""));
    declarar(r.agregar(widget::ETIQUETA, "", en(0, 0, 64, 20), ""));
    declarar(r.titulo_de("estado"));
    declarar(r.agregar(widget::ETIQUETA, "", en(0, 0, 64, 20), ""));
    declarar(r.titulo_de("plano"));
    declarar(r.agregar(widget::ETIQUETA, ESC_SALIR, en(0, 0, 64, 20), ""));
    declarar(r.variante(variante::TENUE));
    r
};

const ESC_SALIR: &str = "ESC: salir";

/// Las funciones adonde llevan las piezas.
static FUNCIONES: [&str; 5] = ["tema", "malla", "salir", "casilla", "paso"];
/// Los textos que da el demo al dibujar.
static TEXTOS: [&str; 2] = ["estado", "plano"];

/// El demo cargado: sus tensores, de la reserva de `main`.
type Piezas = Director<'static, &'static mut [TensorWidget], TENSORES, 0>;

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

// ── Botones del showroom ─────────────────────────────────────────────

/// Botones del showroom (Tema, Malla, Salir): cada uno pide un cálculo al escritorio.
pub const NBOT: usize = 3;

/// Id de las piezas del catálogo en el bus de capas (0..=127 entra en el registro de 64 bits),
/// lejos de los ids de los ObjetoUniversal del escritorio.
const ID_PIEZA_BASE: u8 = 100;
/// Id de la ventana que muestra el último cálculo.
const ID_VENTANA_CALCULO: u8 = 12;

/// Escala de un paso de +/- (×1.25 y su inversa).
const ESCALA_PASO: Q64 = Q64::de_fraccion(5, 4);
const ESCALA_PASO_INV: Q64 = Q64::de_fraccion(4, 5);
/// Rotación de un toque de R (radianes, ~14°).
const ROTACION_PASO: Q64 = Q64::de_fraccion(1, 4);

/// Lo que la sombra de la ventana del muestrario sobresale de su lugar.
const MARGEN_PANEL: u32 = 32;
/// Lo que pueden sobresalir las otras piezas (sombra, brillo del foco, el pomo).
const MARGEN_PIEZA: u32 = 12;
/// Unidad de mundo del boceto: 1 nodo de malla = UNI.
const UNI: i32 = 16;
/// Puntos del boceto (tamaño fijo).
const MAX_PTS: usize = 32;
/// Lo que ocupa a lo sumo el texto del plano en la barra.
const ANCHO_PLANO: u32 = 300;
/// El largo del texto de la barra.
const LARGO_ESTADO: usize = 256;

/// Bloques de capas del compositor (16 KB cada uno: 4 MB).
pub const BLOQUES: usize = 256;

/// Bloques de la reserva de contenido de las ventanas (64 × 64 celdas cada uno).
pub const BLOQUES_CONTENIDO: usize = 16;

/// Memoria grande del demo: la da `main` (mmap) o las pruebas.
pub struct Memoria {
    /// La capa de la ventana: ancho × alto píxeles.
    pub ventana: &'static mut [u32],
    /// Reserva de bloques para las capas de los widgets (`BLOQUES` × `PX_BLOQUE`).
    pub bloques: &'static mut [u32],
    /// Reserva de contenido de las ventanas (`BLOQUES_CONTENIDO` × `CELDAS_BLOQUE` celdas).
    pub contenido: &'static mut [u32],
    /// Los tensores de las piezas del catálogo ([`TENSORES`]).
    pub tensores: &'static mut [TensorWidget],
}

impl Memoria {
    /// Lo que necesita cada parte (en `u32`) para una pantalla de `w` × `h`: ventana, bloques
    /// de capas y contenido. Los tensores son [`TENSORES`].
    pub const fn tamanos(w: u32, h: u32) -> (usize, usize, usize) {
        (compositor::px_ventana(w, h), BLOQUES * compositor::PX_BLOQUE, BLOQUES_CONTENIDO * CELDAS_BLOQUE)
    }
}

/// Lo que puede fallar al armar el demo (nunca callado).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorApp {
    Capas(ErrorCapas),
    Contenido(ErrorContenido),
    /// La tabla de las piezas no se pudo cargar (pocos tensores).
    Piezas,
}

impl From<ErrorCapas> for ErrorApp {
    fn from(e: ErrorCapas) -> Self {
        ErrorApp::Capas(e)
    }
}

/// Zona que ocupa el puntero con la punta en (x, y).
const fn rect_cursor(x: i32, y: i32) -> Rect {
    Rect::new(x - 4, y - 4, ANCHO_PUNTERO as u32 + 8, ALTO_PUNTERO as u32 + 8)
}

/// Firma barata (FNV-1a) de una lista de valores: si cambia, cambió lo que se ve.
fn firma(vals: &[i32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in vals {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Mezcla `a` sobre `b` con peso `t`/255.
fn mezcla(a: Rgb, b: Rgb, t: u32) -> Rgb {
    let m = |x: u8, y: u8| ((x as u32 * t + y as u32 * (255 - t)) / 255) as u8;
    Rgb::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}

/// Un texto de largo fijo (sin alloc): lo que no entra se corta (en una letra entera).
struct Linea<const N: usize> {
    b: [u8; N],
    n: usize,
}

impl<const N: usize> Linea<N> {
    const fn nueva() -> Self {
        Self { b: [0; N], n: 0 }
    }

    fn como_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for Linea<N> {
    fn write_str(&mut self, t: &str) -> core::fmt::Result {
        let mut fin = t.len().min(N - self.n);
        while !t.is_char_boundary(fin) {
            fin -= 1;
        }
        self.b[self.n..self.n + fin].copy_from_slice(&t.as_bytes()[..fin]);
        self.n += fin;
        Ok(())
    }
}

/// Flecha hacia arriba en la capa `capa` (16 × 16) de la ventana `id` (para que se vea la
/// rotación).
fn dibujar_flecha(esc: &mut Escritorio, id: u8, capa: u8, color: u32) {
    for y in 4..13 {
        esc.poner_celda(id, capa, 7, y, color);
        esc.poner_celda(id, capa, 8, y, color);
    }
    for i in 0..4 {
        for x in (7 - i)..=(8 + i) {
            esc.poner_celda(id, capa, x, 1 + i, color);
        }
    }
}

/// Un aro fino en la capa `capa` (64 × 64) de la ventana `id`: el contenido de más resolución
/// que 16 × 16 (con 16 celdas el aro sería escalonado).
fn dibujar_aro(esc: &mut Escritorio, id: u8, capa: u8, color: u32) {
    for y in 0..64i32 {
        for x in 0..64i32 {
            let d2 = (2 * x - 63) * (2 * x - 63) + (2 * y - 63) * (2 * y - 63);
            // Radio 26 a 28 celdas (en dobles: 52² a 56²).
            if (52 * 52..=56 * 56).contains(&d2) {
                esc.poner_celda(id, capa, x as u32, y as u32, color);
            }
        }
    }
}

/// La ventana `o` con la reserva de contenido del escritorio (para el compositor).
fn con<'e, 'a>(o: &'e ObjetoUniversal, esc: &'e Escritorio<'a>) -> ConContenido<'e, 'a> {
    ConContenido { objeto: o, contenido: &esc.contenido }
}

/// Lo que da el demo al dibujar las piezas: el color del plano y el contenido de la vista.
struct DelDemo<'a> {
    app: &'a App,
    plano: Rgb,
}

impl Renglones for DelDemo<'_> {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (e == fila::PLANO).then_some(self.plano)
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        if e == fila::VISTA {
            self.app.dibujar_malla(&s.con_recorte(r.inset(2)), p);
        }
    }
}

/// El demo entero: estado, eventos, daño y dibujo. Sin I/O.
pub struct App {
    w: u32,
    h: u32,
    usar_claro: bool,
    /// Las piezas del catálogo: la ventana del muestrario, la vista y la barra.
    d: Piezas,
    escritorio: Escritorio<'static>,
    ultimo_resultado: u32,
    saliendo: bool,
    /// Los botones que pidieron su cálculo y todavía no lo tuvieron (bus lleno).
    pendiente: [bool; NBOT],

    // Cursor y arrastres
    mx: i32,
    my: i32,
    ventana_arrastrando: bool,
    win_grab: (i32, i32),
    arrastrando: bool,
    grab: (i32, i32),
    inicio_pan: (i32, i32),

    // Vista cartesiana y boceto
    vista: Rect,
    off_x: i32,
    off_y: i32,
    pts: [(i32, i32); MAX_PTS],
    n_pts: usize,

    // Barra de estado
    barra: Rect,

    // Bus de capas: productores = las piezas del catálogo y el escritorio;
    // consumidor = el dibujo (marca daño).
    bus_capas: Bus,
    perdidos_vistos: u32,

    // Daño y firmas de lo que no viaja por flags
    danio: DanioDoble,
    firma_vista: u64,
    firma_barra: u64,
    cursor_prev: (i32, i32, bool),
    claro_prev: bool,

    // KPIs de la barra (lo que se muestra queda fijo durante el dibujo)
    skips: u32,
    skips_mostrado: u32,
    rast_mostrado: usize,

    /// Para qué tema se ajustaron las capas (255: todavía no).
    calibrado_para: u8,

    // Capas: la ventana (lo que no flota) y las de los widgets que flotan.
    comp: Compositor<'static>,
    /// Zonas de la ventana que cambiaron ellas mismas (se redibujan en su capa).
    danio_ventana: Danio,
    /// Vuelta del ciclo t (las matrices de efecto se atienden según su ciclo).
    t: u32,
    /// Capas dibujadas, y si alguna no tuvo lugar (se muestra, nunca callado).
    capas_mostrado: u32,
    sin_lugar: bool,
    /// La ventana que va en un plano de la placa (P la sube y la baja).
    plano: Option<u8>,
    /// Por qué la placa no dio el plano (se muestra en la barra).
    falla_plano: Option<&'static str>,
    /// Píxeles de la ventana redibujados desde el arranque (prueba de que mover
    /// widgets no la toca).
    px_ventana_redibujados: u64,
}

impl App {
    /// `mem`: la capa de la ventana, la reserva de bloques y los tensores (ver `Memoria`).
    pub fn nuevo(w: u32, h: u32, mem: Memoria) -> Result<Self, ErrorApp> {
        // ── Las piezas del catálogo ──
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &TEXTOS, paneles: &[], pantalla: [q(w as i64), q(h as i64)] };
        let mut d = Director::cargar(&TABLA, &app, mem.tensores).map_err(|_| ErrorApp::Piezas)?;
        let hpanel = h.saturating_sub(180).max(360);
        let _ = d.poner_lugar(fila::VENTANA, lugar(Rect::new(VX as i32, VY as i32, VW as u32, hpanel)));
        let _ = d.poner_valor(fila::CASILLA, Q64::UNO);
        let _ = d.poner_valor(fila::PASO, q(40));
        // Vista cartesiana a la derecha de la ventana; barra de estado abajo.
        let vx = (VX + VW) as i32 + 16;
        let vy = VY as i32 + 16;
        let vista = Rect::new(vx, vy, w.saturating_sub(vx as u32 + 16).max(64), h.saturating_sub(vy as u32 + 96).max(64));
        let barra = Rect::new(16, h as i32 - 56, w.saturating_sub(32), 40);
        let _ = d.poner_lugar(fila::VISTA, lugar(vista));
        let _ = d.poner_lugar(fila::BARRA, lugar(barra));
        let f = &Fuente::NORMAL;
        let (ty, alto) = (barra.y + (barra.h as i32 - f.alto as i32) / 2, f.alto as u32);
        let wesc = ancho_texto_con(ESC_SALIR, f);
        let xesc = barra.right() as i32 - 12 - wesc as i32;
        let xplano = (xesc - 24 - ANCHO_PLANO as i32).max(barra.x + 12);
        let _ = d.poner_lugar(fila::ESC, lugar(Rect::new(xesc, ty, wesc, alto)));
        let _ = d.poner_lugar(fila::PLANO, lugar(Rect::new(xplano, ty, ANCHO_PLANO, alto)));
        let _ = d.poner_lugar(fila::ESTADO, lugar(Rect::new(barra.x + 12, ty, (xplano - 24 - barra.x - 12).max(1) as u32, alto)));
        // El estado inicial no es un "cambio": el primer cuadro dibuja todo.
        for e in 0..TENSORES as u8 {
            d.tomar_cambios(e);
        }

        // ── Escritorio: un solo registro de ObjetoUniversal ──
        let mut escritorio = Escritorio::nuevo(Contenido::nuevo(mem.contenido));
        // Objetos de cómputo (sin marco): destino de los requests de los botones.
        for bi in 0..NBOT {
            escritorio.registrar(ObjetoUniversal::calculo(bi as u8));
        }
        // Ventanas: capa 1 = fondo de color, capa 2 = flecha encima (z mayor).
        let (wm, hm) = (w as i32, h as i32);
        let ventanas: [(u8, Rect, &'static str, u32, u32); 3] = [
            (10, Rect::new(wm / 2 - 240, hm / 2 - 80, 200, 120), "Ventana A", COMPUTO_LINEA, 0x004400),
            (11, Rect::new(wm / 2 + 40, hm / 2 - 80, 200, 120), "Ventana B", COMPUTO_ARCO, 0x000044),
            (ID_VENTANA_CALCULO, Rect::new(wm / 2 - 100, hm / 2 + 60, 200, 100), "Ventana C", COMPUTO_CERRADO, 0x440000),
        ];
        for (id, r, titulo, flag, color) in ventanas {
            let mut v = ObjetoUniversal::ventana(id, r, titulo);
            v.activar_flag(flag);
            escritorio.registrar(v);
            // Capa 1 (16 × 16): el fondo; capa 2 (16 × 16): la flecha; capa 3 (64 × 64): un aro.
            for (capa, lado) in [(1, 16), (2, 16), (3, 64)] {
                escritorio.crear_capa(id, capa, lado, lado).map_err(ErrorApp::Contenido)?;
            }
            escritorio.llenar_capa(id, 1, color);
            dibujar_flecha(&mut escritorio, id, 2, 0xE8E8F0);
            dibujar_aro(&mut escritorio, id, 3, 0xF0C040);
            if let Some(v) = escritorio.buscar_mut(id) {
                v.tomar_cambios(); // el estado inicial no es un "cambio"
            }
        }
        escritorio.activar(Some(10));

        let mut app = Self {
            w,
            h,
            usar_claro: false,
            d,
            escritorio,
            ultimo_resultado: 0,
            saliendo: false,
            pendiente: [false; NBOT],
            mx: w as i32 / 2,
            my: h as i32 / 2,
            ventana_arrastrando: false,
            win_grab: (0, 0),
            arrastrando: false,
            grab: (0, 0),
            inicio_pan: (0, 0),
            vista,
            off_x: 0,
            off_y: 0,
            pts: [(0, 0); MAX_PTS],
            n_pts: 0,
            barra,
            bus_capas: Bus::nuevo(),
            perdidos_vistos: 0,
            danio: DanioDoble::nuevo(Rect::new(0, 0, w, h)),
            firma_vista: 0,
            firma_barra: 0,
            cursor_prev: (w as i32 / 2, h as i32 / 2, false),
            claro_prev: false,
            skips: 0,
            skips_mostrado: 0,
            rast_mostrado: 0,
            calibrado_para: 255,
            comp: {
                // Formato de la pantalla DRM (XRGB8888); `calibrar` lo ajusta.
                // SAFETY: vista sin píxeles: solo se usa su formato.
                let formato = unsafe { Surface::new(core::ptr::null_mut(), 0, 0, 0, 16, 8, 0) };
                Compositor::nuevo(w, h, mem.ventana, mem.bloques, &formato)?
            },
            danio_ventana: Danio::nuevo(),
            t: 0,
            capas_mostrado: 0,
            sin_lugar: false,
            plano: None,
            falla_plano: None,
            px_ventana_redibujados: 0,
        };
        app.danio_ventana.marcar(Rect::new(0, 0, w, h));
        app.firma_vista = app.calc_firma_vista();
        app.firma_barra = app.calc_firma_barra();
        Ok(app)
    }

    /// Posición del cursor (para sincronizar los dispositivos de entrada).
    pub const fn cursor(&self) -> Point2D {
        Point2D::new(self.mx, self.my)
    }

    /// El usuario pidió salir (ESC, el botón "Salir" o la ✕ de la ventana).
    pub const fn quiere_salir(&self) -> bool {
        self.saliendo
    }

    fn paleta(&self) -> Paleta {
        if self.usar_claro { Paleta::clara() } else { Paleta::oscura() }
    }

    fn paso_malla(&self) -> i32 {
        self.d.valor(fila::PASO).map_or(40, |v| v.redondear() as i32).max(2)
    }

    fn malla_visible(&self) -> bool {
        self.d.valor(fila::CASILLA).is_some_and(|v| v != Q64::CERO)
    }

    /// Origen (0, 0) del mundo en pantalla.
    fn origen(&self) -> (i32, i32) {
        (self.vista.x + self.vista.w as i32 / 2 + self.off_x, self.vista.y + self.vista.h as i32 / 2 + self.off_y)
    }

    /// La zona de la pieza `e` en la pantalla, con lo que puede sobresalir.
    fn zona_pieza(&self, e: u8) -> Option<Rect> {
        let [x, y, w, h] = self.d.lugar(e)?;
        let m = if e == fila::VENTANA { MARGEN_PANEL } else { MARGEN_PIEZA };
        Some(Rect::new(x as i32, y as i32, w as u32, h as u32).outset(m))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Procesa un evento de entrada.
    pub fn evento(&mut self, ev: &Evento) {
        match *ev {
            Evento::MouseMove(p) => {
                self.mx = p.x.clamp(0, self.w as i32 - 1);
                self.my = p.y.clamp(0, self.h as i32 - 1);
                if self.ventana_arrastrando {
                    // Arrastrar la ventana activa: solo cambia su capa 0.
                    let (dx, dy) = (self.mx - self.win_grab.0, self.my - self.win_grab.1);
                    if let Some(v) = self.escritorio.activo_mut() {
                        v.mover(dx, dy);
                    }
                    self.win_grab = (self.mx, self.my);
                } else if self.arrastrando {
                    // Pan pegado al mouse.
                    self.off_x = (self.inicio_pan.0 + (self.mx - self.grab.0)).clamp(-2000, 2000);
                    self.off_y = (self.inicio_pan.1 + (self.my - self.grab.1)).clamp(-2000, 2000);
                }
            }
            Evento::MouseClick(p) => self.clic(p),
            Evento::MouseSuelto(_) => {
                if self.arrastrando {
                    // Clic corto (sin mover): fija un punto con snap al nodo más cercano.
                    let mov = (self.mx - self.grab.0).abs().max((self.my - self.grab.1).abs());
                    if mov <= 4 && self.n_pts < MAX_PTS {
                        let paso = self.paso_malla();
                        let (ox, oy) = self.origen();
                        // Pantalla → mundo (redondeo hacia −∞ también en negativos).
                        let wx = ((self.mx - ox) * UNI + paso / 2).div_euclid(paso);
                        let wy = ((self.my - oy) * UNI + paso / 2).div_euclid(paso);
                        let snap = |v: i32| (v + UNI / 2).div_euclid(UNI) * UNI;
                        self.pts[self.n_pts] = (snap(wx), snap(wy));
                        self.n_pts += 1;
                    }
                }
                self.arrastrando = false;
                self.ventana_arrastrando = false;
            }
            Evento::Rueda(delta) => {
                // Ruleta = zoom: mueve el deslizador para que todo quede sincronizado.
                let v = self.paso_malla();
                let nv = if delta > 0 { v - 4 } else { v + 4 }.clamp(16, 120);
                let _ = self.d.poner_valor(fila::PASO, q(nv as i64));
            }
            Evento::TeclaPresionada(k) => self.tecla(k),
            _ => {}
        }
        // Las piezas del catálogo: clic, soltar, Tab, Espacio y Enter los atienden ellas.
        if let Evento::Rueda(_) = *ev {
            return;
        }
        // Debajo de una ventana del escritorio (o arrastrando una) las piezas no tienen el
        // puntero: la ventana flota encima. Soltar igual les llega, afuera de todas.
        let tapado = self.ventana_arrastrando || self.escritorio.en_punto(self.mx, self.my).is_some();
        let entrada = match *ev {
            Evento::MouseSuelto(_) if tapado => Entrada::en(-1, -1, Suceso::Suelto),
            Evento::MouseMove(_) | Evento::MouseClick(_) if tapado => Entrada::en(-1, -1, Suceso::Movio),
            _ if tapado => Entrada::de_evento(ev, Point2D::new(-1, -1)),
            _ => Entrada::de_evento(ev, Point2D::new(self.mx, self.my)),
        };
        let salida = self.d.vuelta(&entrada, 0);
        for &f in salida.funciones() {
            match f {
                0..=2 => self.pendiente[f as usize] = true,
                // La casilla y el deslizador: su valor se lee al dibujar.
                _ => {}
            }
        }
    }

    fn clic(&mut self, p: Point2D) {
        if let Some(id) = self.escritorio.en_punto(p.x, p.y) {
            self.escritorio.activar(Some(id));
            self.arrastrando = false;
            // Botones de la cabecera: mapeo inverso a locales, así que sirve
            // igual con la ventana girada o ampliada.
            match self.escritorio.buscar(id).and_then(|o| o.boton_en(p.x, p.y)) {
                Some(BotonCabecera::Cerrar) => {
                    self.escritorio.cerrar(id);
                    self.ventana_arrastrando = false;
                }
                Some(BotonCabecera::Minimizar) => {
                    if let Some(v) = self.escritorio.buscar_mut(id) {
                        if v.esta_minimizado() { v.restaurar() } else { v.minimizar() }
                    }
                    self.ventana_arrastrando = false;
                }
                None => {
                    self.ventana_arrastrando = true;
                    self.win_grab = (p.x, p.y);
                }
            }
        } else if self.vista.contains(p) {
            // Clic dentro de la vista = agarrar el pan (o fijar punto si no se mueve).
            self.arrastrando = true;
            self.ventana_arrastrando = false;
            self.grab = (p.x, p.y);
            self.inicio_pan = (self.off_x, self.off_y);
        }
    }

    fn tecla(&mut self, k: u32) {
        let Ok(k) = u16::try_from(k) else { return };
        match k {
            tecla::KEY_ESC => self.saliendo = true,
            // Pan de la vista: A/D/W/S o flechas.
            tecla::KEY_A | tecla::KEY_LEFT => self.off_x = (self.off_x - 40).max(-2000),
            tecla::KEY_D | tecla::KEY_RIGHT => self.off_x = (self.off_x + 40).min(2000),
            tecla::KEY_W | tecla::KEY_UP => self.off_y = (self.off_y - 40).max(-2000),
            tecla::KEY_S | tecla::KEY_DOWN => self.off_y = (self.off_y + 40).min(2000),
            tecla::KEY_ENTER => { self.off_x = 0; self.off_y = 0; }
            tecla::KEY_C => self.n_pts = 0,
            // La ventana activa a un plano de la placa (o de vuelta a la pantalla).
            tecla::KEY_P => {
                if self.plano.is_some() {
                    self.bajar_plano();
                } else if let Some(id) = self.escritorio.activo() {
                    let puede = self.escritorio.buscar(id).map(|o| o.afin_2d()).is_some_and(|(cx, cy, [a, b, c, d])| {
                        Compositor::puede_ir_a_plano(&compositor::Afin { centro_x: cx, centro_y: cy, a, b, c, d })
                    });
                    if puede {
                        self.comp.poner_en_plano(id, true);
                        self.plano = Some(id);
                        self.falla_plano = None;
                        self.marcar_zona(id);
                    } else {
                        self.falla_plano = Some("girada no va a un plano");
                    }
                }
                self.marcar_ventana(self.barra);
            }
            // Contenido de la ventana activa (capa 1).
            tecla::KEY_T | tecla::KEY_Q => {
                if let Some(id) = self.escritorio.activo() {
                    self.escritorio.llenar_capa(id, 1, if k == tecla::KEY_T { 0x00FF00 } else { 0xFF0000 });
                }
            }
            // Ventana activa: cerrar o minimizar/restaurar.
            tecla::KEY_X => {
                if let Some(id) = self.escritorio.activo() {
                    self.escritorio.cerrar(id);
                    self.ventana_arrastrando = false;
                }
            }
            _ => {
                let Some(v) = self.escritorio.activo_mut() else { return };
                match k {
                    // Transformación (capa 0): teclado numérico mueve, R rota, +/- escalan.
                    tecla::KEY_KP4 => v.mover(-40, 0),
                    tecla::KEY_KP6 => v.mover(40, 0),
                    tecla::KEY_KP8 => v.mover(0, -40),
                    tecla::KEY_KP2 => v.mover(0, 40),
                    tecla::KEY_R => {
                        v.rotar(ROTACION_PASO);
                        // Los planos no giran: girada vuelve a la pantalla.
                        if self.plano.is_some() {
                            self.bajar_plano();
                        }
                    }
                    // En 1/8 u 8 la escala ya no cambia: se ve en la pantalla.
                    tecla::KEY_KPPLUS | tecla::KEY_EQUAL => { v.escalar(ESCALA_PASO); }
                    tecla::KEY_KPMINUS | tecla::KEY_MINUS => { v.escalar(ESCALA_PASO_INV); }
                    tecla::KEY_M => {
                        if v.esta_minimizado() { v.restaurar() } else { v.minimizar() }
                    }
                    _ => {}
                }
            }
        }
    }

    // ── Frame ────────────────────────────────────────────────────────

    /// Avanza un frame. Si hay algo que mostrar lo dibuja en `s` (el buffer
    /// trasero) y devuelve `true`: el llamante hace present y `tras_present`.
    /// Sin cambios no toca nada y devuelve `false`.
    pub fn frame(&mut self, s: &Surface) -> bool {
        reiniciar_rasterizaciones();
        self.acciones();
        if self.saliendo {
            return false;
        }
        if self.calibrado_para != self.usar_claro as u8 {
            self.calibrar(s);
        }
        self.recolectar_danio();
        if !self.danio.hay_cambios() {
            self.skips += 1;
            return false;
        }

        // Lo que muestra la barra queda fijo durante todo el dibujo.
        self.skips_mostrado = self.skips;
        self.skips = 0;
        // 1. La ventana: solo las zonas que cambiaron ellas mismas.
        let ventana = self.comp.ventana();
        self.danio_ventana.recortar(Rect::new(0, 0, self.w, self.h));
        let zonas = self.danio_ventana;
        for r in zonas.rects() {
            self.dibujar_ventana(&ventana.con_recorte(*r));
            self.px_ventana_redibujados += r.area();
        }
        self.danio_ventana.limpiar();
        // 2. Armar la salida: ventana copiada + widgets encima + cursor.
        let a_pintar = self.danio.a_pintar();
        let puntero = Point2D::new(self.mx, self.my);
        for r in a_pintar.rects() {
            let (comp, esc) = (&mut self.comp, &self.escritorio);
            comp.componer(s, *r, en_orden(esc));
            dibujar_puntero(&s.con_recorte(*r), puntero);
        }
        true
    }

    /// Marca una zona de la ventana (cambió ella misma) y la de la salida.
    fn marcar_ventana(&mut self, r: Rect) {
        self.danio_ventana.marcar(r);
        self.danio.marcar(r);
    }

    /// Dibuja de nuevo todas las capas de los widgets (tema nuevo o flags perdidos).
    fn rasterizar_widgets(&mut self) {
        let paleta = self.paleta();
        for o in self.escritorio.objetos.iter() {
            let w = con(o, &self.escritorio);
            if self.comp.rasterizar_todo(&w, &paleta).is_err() {
                self.sin_lugar = true;
            }
            let (antes, ahora) = self.comp.tomar_danio(&w);
            self.danio.marcar(antes);
            self.danio.marcar(ahora);
        }
    }

    /// Llamar después de cada present.
    pub fn tras_present(&mut self) {
        self.danio.tras_present();
        self.rast_mostrado = rasterizaciones_totales();
        self.capas_mostrado = self.comp.capas_dibujadas;
    }

    /// Acciones de los botones del showroom y contenido dinámico.
    fn acciones(&mut self) {
        for bi in 0..NBOT {
            if !self.pendiente[bi] {
                continue;
            }
            // El botón envía un Request al escritorio para calcular.
            let flags = match bi {
                0 => COMPUTO_LINEA,
                1 => COMPUTO_LINEA | COMPUTO_ARCO,
                _ => COMPUTO_LINEA | COMPUTO_ARCO | COMPUTO_CERRADO,
            };
            let req = EventoRegistro::request_con_flags(bi as u8, 0, flags, 100);
            if !self.escritorio.bus.publicar_registro(req) {
                continue; // Bus lleno: el pedido queda para la vuelta siguiente.
            }
            self.pendiente[bi] = false;
            if let Some(res) = self.escritorio.procesar_un_evento() {
                self.ultimo_resultado = res;
            }
            let _ = self.escritorio.bus.recibir_registro(); // la respuesta ya se usó
            match bi {
                0 => self.usar_claro = !self.usar_claro,
                1 => {
                    let v = if self.malla_visible() { Q64::CERO } else { Q64::UNO };
                    let _ = self.d.poner_valor(fila::CASILLA, v);
                }
                _ => self.saliendo = true,
            }
        }
        // La ventana C muestra el último cálculo en su capa 1 (solo marca si cambió).
        let color = if self.ultimo_resultado > 0 { 0x00FF00 | ((self.ultimo_resultado & 0xFF) << 16) } else { 0x440000 };
        self.escritorio.llenar_capa(ID_VENTANA_CALCULO, 1, color);
    }

    /// Marca para rearmar la zona que ocupa la ventana `id`.
    fn marcar_zona(&mut self, id: u8) {
        if let Some(o) = self.escritorio.buscar(id) {
            let r = self.comp.area(&con(o, &self.escritorio));
            self.danio.marcar(r);
        }
    }

    /// La ventana del plano vuelve a la pantalla (también si la placa no tiene un plano libre).
    pub fn bajar_plano(&mut self) {
        if let Some(id) = self.plano.take() {
            self.comp.poner_en_plano(id, false);
            self.marcar_zona(id);
            self.marcar_ventana(self.barra);
        }
    }

    /// La placa no dio (o no pudo mostrar) el plano: la ventana vuelve a la pantalla y el
    /// motivo queda en la barra.
    pub fn fallo_plano(&mut self, motivo: &'static str) {
        self.bajar_plano();
        self.falla_plano = Some(motivo);
        self.marcar_ventana(self.barra);
    }

    /// La ventana que va en un plano y dónde se ve, si hay una.
    pub fn plano(&self) -> Option<(u8, Rect)> {
        let id = self.plano?;
        let o = self.escritorio.buscar(id)?;
        Some((id, self.comp.area(&con(o, &self.escritorio))))
    }

    /// ¿Hay que volver a aplanar la ventana del plano? (sus capas cambiaron).
    pub fn plano_sucio(&mut self) -> bool {
        self.plano.is_some_and(|id| self.comp.tomar_plano_sucio(id))
    }

    /// Aplana la ventana del plano en `s` (el buffer del plano). Devuelve dónde va.
    pub fn aplanar_plano(&self, s: &Surface) -> Option<Rect> {
        let o = self.escritorio.buscar(self.plano?)?;
        self.comp.aplanar(&con(o, &self.escritorio), s)
    }

    /// Cambios → flags → daño.
    fn recolectar_danio(&mut self) {
        // Las piezas del catálogo y los objetos convierten lo que les cambió en flags del bus...
        for e in 0..TENSORES as u8 {
            let m = self.d.tomar_cambios(e);
            // La vista anota dónde está el puntero (para su módulo): eso no se ve. Lo que muestra
            // lo sigue su firma.
            if m != 0 && e != fila::VISTA {
                // Lleno: el bus lo cuenta en perdidos() y la vuelta repinta todo.
                let _ = self.bus_capas.publicar_cambio_capa(ID_PIEZA_BASE + e, m.trailing_zeros() as u8);
            }
        }
        self.escritorio.publicar_cambios(&self.bus_capas);
        // ...y el dibujo los consume: cada uno marca su zona vieja y nueva.
        while let Some(ev) = self.bus_capas.recibir() {
            let Some(flag) = ev.registro() else { continue };
            if !flag.es_cambio_capa() {
                continue;
            }
            let (id, capa) = (flag.entidad(), flag.matriz());
            let pieza = id.wrapping_sub(ID_PIEZA_BASE);
            if (pieza as usize) < TENSORES {
                // Las piezas del catálogo son parte de la ventana.
                if let Some(r) = self.zona_pieza(pieza) {
                    self.marcar_ventana(r);
                }
            } else {
                // Widget del escritorio: el compositor decide (transformación =
                // solo armar la zona; otra matriz = redibujar esa capa).
                let (comp, esc, danio) = (&mut self.comp, &self.escritorio, &mut self.danio);
                comp.aviso(id, capa, |i| esc.buscar(i).map(|o| con(o, esc)), |r| danio.marcar(r));
            }
        }
        {
            let paleta = self.paleta();
            let (comp, esc, danio) = (&mut self.comp, &self.escritorio, &mut self.danio);
            if comp.atender_pendientes(self.t, &paleta, |i| esc.buscar(i).map(|o| con(o, esc)), |r| danio.marcar(r)).is_err() {
                self.sin_lugar = true;
            }
            self.t = self.t.wrapping_add(1);
        }
        // Si el bus perdió flags no sabemos qué cambió: se rehace todo.
        if self.bus_capas.perdidos() != self.perdidos_vistos {
            self.perdidos_vistos = self.bus_capas.perdidos();
            self.rasterizar_widgets();
            self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        }
        // Lo que no viaja por flags (el contenido de la vista) se compara por firma.
        let f = self.calc_firma_vista();
        if f != self.firma_vista {
            self.firma_vista = f;
            self.marcar_ventana(self.vista);
        }
        let cursor = (self.mx, self.my, self.arrastrando || self.ventana_arrastrando);
        if cursor != self.cursor_prev {
            self.danio.marcar(rect_cursor(self.cursor_prev.0, self.cursor_prev.1));
            self.danio.marcar(rect_cursor(cursor.0, cursor.1));
            self.cursor_prev = cursor;
        }
        if self.usar_claro != self.claro_prev {
            self.claro_prev = self.usar_claro;
            self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        }
        // Barra: si cambió lo que muestra, o si igual se dibuja (Skip/Rast).
        let f = self.calc_firma_barra();
        if f != self.firma_barra || self.danio.hay_cambios() {
            self.firma_barra = f;
            self.marcar_ventana(self.barra);
        }
    }

    fn calc_firma_vista(&self) -> u64 {
        let mut vals = [0i32; 5 + 2 * MAX_PTS];
        vals[0] = self.off_x;
        vals[1] = self.off_y;
        vals[2] = self.paso_malla();
        vals[3] = self.malla_visible() as i32;
        vals[4] = self.n_pts as i32;
        for (i, p) in self.pts[..self.n_pts].iter().enumerate() {
            vals[5 + 2 * i] = p.0;
            vals[6 + 2 * i] = p.1;
        }
        firma(&vals[..5 + 2 * self.n_pts])
    }

    fn calc_firma_barra(&self) -> u64 {
        let ult = if self.n_pts > 0 { self.pts[self.n_pts - 1] } else { (0, 0) };
        firma(&[
            self.mx, self.my, self.paso_malla(), self.off_x, self.off_y, self.n_pts as i32,
            ult.0, ult.1, self.ultimo_resultado as i32, self.ventanas_visibles() as i32,
        ])
    }

    fn ventanas_visibles(&self) -> usize {
        self.escritorio.objetos.iter().filter(|o| o.tiene(CON_MARCO) && o.tiene(VISIBLE)).count()
    }

    /// Transforma una ventana del escritorio (demos y capturas): escala y rota
    /// alrededor de su centro. `false` si el id no existe.
    pub fn transformar_ventana(&mut self, id: u8, escala: Q64, angulo: Q64) -> bool {
        match self.escritorio.buscar_mut(id) {
            Some(v) => {
                if escala != Q64::CERO {
                    v.escalar(escala);
                }
                if angulo != Q64::CERO {
                    v.rotar(angulo);
                }
                true
            }
            None => false,
        }
    }

    /// Activa una ventana del escritorio (demos y capturas).
    pub fn activar_ventana(&mut self, id: u8) {
        self.escritorio.activar(Some(id));
    }

    /// Ajusta las capas a la pantalla y al tema: el formato de color de la pantalla, y todo
    /// dibujado de nuevo (la ventana entera y las capas de los widgets).
    pub fn calibrar(&mut self, pantalla: &Surface) {
        if self.comp.fijar_formato(pantalla).is_err() {
            self.sin_lugar = true;
        }
        self.calibrado_para = self.usar_claro as u8;
        self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        self.rasterizar_widgets();
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// La escena completa desde cero: la ventana dibujada de nuevo, los
    /// widgets encima con sus capas y el puntero (referencia de las pruebas y
    /// de las capturas; el frame normal copia la capa de la ventana).
    pub fn escena(&self, s: &Surface) {
        self.dibujar_ventana(s);
        self.comp.poner_widgets(s, s.bounds(), en_orden(&self.escritorio));
        dibujar_puntero(s, Point2D::new(self.mx, self.my));
    }

    /// La ventana (la capa de abajo): todo lo que no flota. Se llama con el
    /// recorte puesto en la zona que cambió.
    fn dibujar_ventana(&self, s: &Surface) {
        let p = self.paleta();
        // Fondo: borra lo que hubiera en la zona.
        s.clear(p.escritorio);
        let mut estado = Linea::<LARGO_ESTADO>::nueva();
        self.escribir_estado(&mut estado);
        let ancho = self.d.lugar(fila::ESTADO).map_or(0, |l| l[2] as i32);
        let estado = lo_que_entra(estado.como_str(), ancho, &Fuente::NORMAL);
        // P: la ventana activa en un plano de la placa (se ve igual; la mueve la placa).
        let (plano, color) = match (self.plano, self.falla_plano) {
            (Some(_), _) => ("Plano: sí (la mueve la placa)", p.acento),
            (None, Some(m)) => (m, p.destructivo),
            (None, None) => ("Plano: no (P)", p.texto_tenue),
        };
        let ancho = self.d.lugar(fila::PLANO).map_or(0, |l| l[2] as i32);
        let plano = lo_que_entra(plano, ancho, &Fuente::NORMAL);
        dibujar_todos_con(s, &p, &self.d, &[estado, plano], &DelDemo { app: self, plano: color });
    }

    /// Los números de la barra: el ratón, la malla, el boceto y los contadores.
    fn escribir_estado(&self, t: &mut Linea<LARGO_ESTADO>) {
        use core::fmt::Write;
        let _ = write!(t, "Mouse: {} {}   Paso: {}   Pan: {} {}   Pts: {}", self.mx, self.my, self.paso_malla(), self.off_x, self.off_y, self.n_pts);
        if self.n_pts > 0 {
            let (ux, uy) = self.pts[self.n_pts - 1];
            let _ = write!(t, " ({} {})", ux / UNI, uy / UNI);
        }
        // Capas de widgets dibujadas: mover o rotar una ventana no las aumenta. Skip: frames
        // dormidos desde el último dibujo (descanso por flag).
        let capas = if self.sin_lugar { "Capas (sin lugar!)" } else { "Capas" };
        let _ = write!(
            t,
            "   Rast: {}   {}: {}   Esc: {}   Win: {}   Skip: {}",
            self.rast_mostrado,
            capas,
            self.capas_mostrado,
            self.ultimo_resultado,
            self.ventanas_visibles(),
            self.skips_mostrado
        );
    }

    /// El contenido de la vista cartesiana: malla cada `paso` px, ejes por el origen y el
    /// boceto. `s` viene recortada al interior de la vista.
    fn dibujar_malla(&self, s: &Surface, p: &Paleta) {
        let interior = s.bounds();
        if interior.is_empty() {
            return;
        }
        let paso = self.paso_malla();
        let (ox, oy) = self.origen();
        if self.malla_visible() {
            let c = mezcla(p.texto_tenue, p.vista, 70);
            // Primera línea visible: el múltiplo de `paso` (desde el origen) más a la izquierda.
            let mut x = ox - (ox - interior.x).div_euclid(paso) * paso;
            while (x as i64) < interior.right() {
                s.fill_rect(Rect::new(x, interior.y, 1, interior.h), c);
                x += paso;
            }
            let mut y = oy - (oy - interior.y).div_euclid(paso) * paso;
            while (y as i64) < interior.bottom() {
                s.fill_rect(Rect::new(interior.x, y, interior.w, 1), c);
                y += paso;
            }
        }
        // Ejes.
        let eje = mezcla(p.acento, p.vista, 200);
        s.fill_rect(Rect::new(ox, interior.y, 1, interior.h), eje);
        s.fill_rect(Rect::new(interior.x, oy, interior.w, 1), eje);
        // Boceto: los puntos unidos en orden.
        let a_pantalla = |q: (i32, i32)| (ox + q.0 * paso / UNI, oy + q.1 * paso / UNI);
        for i in 1..self.n_pts {
            let (x0, y0) = a_pantalla(self.pts[i - 1]);
            let (x1, y1) = a_pantalla(self.pts[i]);
            s.draw_line(x0, y0, x1, y1, p.texto);
        }
        for q in &self.pts[..self.n_pts] {
            let (x, y) = a_pantalla(*q);
            s.fill_circle(x, y, 4, p.acento);
        }
    }
}

/// Los objetos del escritorio en orden de dibujo: inactivos y el activo encima
/// (los de cómputo no se componen: su byte de activación no tiene control).
fn en_orden<'e, 'a>(esc: &'e Escritorio<'a>) -> impl Iterator<Item = ConContenido<'e, 'a>> + 'e {
    esc.objetos.iter().filter(|o| !o.tiene(ACTIVO)).chain(esc.objetos.iter().filter(|o| o.tiene(ACTIVO))).map(move |o| con(o, esc))
}

/// Apertura de los dispositivos de entrada, compartida por los binarios.
pub mod entrada {
    use input::Input;
    use kernel as k;
    use motor::Point2D;

    /// Dispositivos evdev a probar (event0..event31: teclados USB, ratones
    /// inalámbricos y touchpads suelen estar más allá del 7).
    pub const MAX_ENTRADAS: usize = 32;

    /// Abre todos los /dev/input/eventN que se dejen abrir, acotados a la
    /// pantalla `w`×`h` y con el cursor en `cursor`.
    pub fn abrir(w: u32, h: u32, cursor: Point2D) -> [Option<Input>; MAX_ENTRADAS] {
        let mut ins: [Option<Input>; MAX_ENTRADAS] = [const { None }; MAX_ENTRADAS];
        let mut ruta = *b"/dev/input/event00\0";
        for (i, slot) in ins.iter_mut().enumerate() {
            // "/dev/input/eventN\0" con N de uno o dos dígitos.
            let n = if i < 10 {
                ruta[16] = b'0' + i as u8;
                ruta[17] = 0;
                18
            } else {
                ruta[16] = b'0' + (i / 10) as u8;
                ruta[17] = b'0' + (i % 10) as u8;
                ruta[18] = 0;
                19
            };
            if let Ok(mut inp) = Input::open(&ruta[..n]) {
                inp.fijar_limites(w, h);
                inp.fijar_posicion(cursor);
                *slot = Some(inp);
            }
        }
        ins
    }

    /// ¿Se abrió al menos un dispositivo?
    pub fn alguna(ins: &[Option<Input>]) -> bool {
        ins.iter().any(|i| i.is_some())
    }

    /// Epoll sobre los dispositivos abiertos: el proceso DUERME hasta que
    /// llegue entrada real (o venza el timeout) — sin sondeo, el kernel
    /// despierta al proceso. Sistema dedicado: la única fuente de
    /// despertares es la propia app.
    pub struct Esperador {
        ep: i32,
    }

    impl Esperador {
        /// Crea el epoll y registra todos los dispositivos abiertos.
        pub fn nuevo(ins: &[Option<Input>; MAX_ENTRADAS]) -> Result<Self, k::Errno> {
            let ep = k::epoll_crear()?;
            let mut registrados = 0usize;
            for (i, slot) in ins.iter().enumerate() {
                if let Some(inp) = slot {
                    if k::epoll_agregar(ep, inp.fd(), i as u64).is_ok() {
                        registrados += 1;
                    }
                }
            }
            if registrados == 0 {
                let _ = k::close(ep);
                return Err(k::Errno(22)); // EINVAL: no hay nada que esperar
            }
            Ok(Self { ep })
        }

        /// Duerme hasta que haya entrada o venza `timeout_ms`. Devuelve si
        /// hay entrada lista: los eventos se leen después con `leer_evento`.
        pub fn esperar(&self, timeout_ms: i32) -> bool {
            let mut evs = [k::EpollEvento::nuevo(); 8];
            matches!(k::epoll_esperar(self.ep, &mut evs, timeout_ms), Ok(n) if n > 0)
        }
    }

    /// Mensaje para cuando no se pudo abrir ninguno.
    pub const AYUDA_PERMISOS: &str = "no se pudo abrir ningún /dev/input/event*.\n  \
        Agregá tu usuario al grupo 'input' (sudo usermod -aG input $USER) y volvé a \
        iniciar sesión, o ejecutá con sudo.";
}

#[cfg(test)]
mod tests;
