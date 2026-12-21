//! **El panel «Buscar en el proyecto»** (en el lugar del explorador): qué buscar, con qué
//! reemplazar, las opciones (mayúsculas, palabra entera) y la lista de resultados: una fila por
//! archivo y debajo sus líneas, con lo encontrado marcado. Un clic en una línea la abre.
//!
//! El panel solo guarda las opciones; los resultados los tiene [`Busqueda`]. Lo que pide
//! (buscar, abrir, reemplazar todo) lo hace la app.
//!
//! Es del catálogo: una tabla con el fondo, «Buscar» y «Reemplazar» (líneas: lo escrito vive
//! en sus tensores), «Todo» (un botón, apagado sin resultados), las dos opciones (casillas), el
//! resumen y los resultados: una lista de un clic que pide las filas al dibujar (hasta las
//! 10.000 de la búsqueda, sin copiarlas), con el número de la línea tenue adelante y lo
//! encontrado marcado. Los tensores los da la reserva de `main`.

use crate::busqueda::Busqueda;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, capa, variante, widget};
use rustgraph_editor::OpcionesBusqueda;
use rustgraph_interfaz::arbol::Marca;
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};

/// Alto de cada fila de resultados.
pub const ALTO_RESULTADO: i32 = rustgraph_logica::lista::ALTO_FILA as i32;
const MARGEN: i32 = 8;
/// El ancho de «Todo» y el de la primera casilla.
const ANCHO_TODO: u32 = 64;
const ANCHO_MAYUSCULAS: u32 = 116;

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionBuscar {
    /// Buscar de nuevo (Enter en «Buscar» o al cambiar una opción).
    Buscar,
    /// Abrir la fila `i` de los resultados.
    Abrir(usize),
    /// Reemplazar todo lo encontrado (la app pregunta antes).
    ReemplazarTodo,
}

/// Las filas de la tabla.
pub mod fila {
    pub const FONDO: u8 = 0;
    pub const BUSCAR: u8 = 1;
    pub const REEMPLAZAR: u8 = 2;
    pub const TODO: u8 = 3;
    pub const MAYUSCULAS: u8 = 4;
    pub const PALABRA: u8 = 5;
    pub const RESUMEN: u8 = 6;
    pub const LISTA: u8 = 7;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 8;

static FUNCIONES: [&str; 4] = ["buscar", "todo", "opciones", "abrir"];
static CONDICIONES: [&str; 1] = ["hay"];
static TEXTOS: [&str; 1] = ["resumen"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::LINEA, "Buscar", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "buscar"));
    declarar(r.agregar(widget::LINEA, "Reemplazar", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "buscar"));
    declarar(r.agregar(widget::BOTON, "Todo", CERO, "todo"));
    declarar(r.si("hay"));
    declarar(r.agregar(widget::CASILLA, "Mayúsculas", CERO, "opciones"));
    declarar(r.agregar(widget::CASILLA, "Palabra entera", CERO, "opciones"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("resumen"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::LISTA, "", CERO, "abrir"));
    declarar(r.al(aviso::ABRIR, "abrir"));
    declarar(r.un_clic());
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da el panel al dibujar: cada resultado (la ruta del archivo en el acento; la línea,
/// con su número y lo encontrado) y el color del resumen.
struct DelPanel<'b> {
    b: &'b Busqueda,
    /// Los números de las líneas que se ven, ya escritos.
    numeros: &'b [([u8; 12], usize)],
    desde: usize,
    acento: Rgb,
    resumen: Option<Rgb>,
}

impl Renglones for DelPanel<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e != fila::LISTA {
            return "";
        }
        self.b.fila(k).map_or("", |f| self.b.texto(f))
    }
    fn antes(&self, e: u8, k: usize) -> &str {
        if e != fila::LISTA {
            return "";
        }
        match (self.b.fila(k), k.checked_sub(self.desde).and_then(|i| self.numeros.get(i))) {
            (Some(f), Some((n, l))) if f.linea != 0 => core::str::from_utf8(&n[..*l]).unwrap_or(""),
            _ => "",
        }
    }
    fn marcado(&self, e: u8, k: usize) -> Option<(usize, usize)> {
        let f = self.b.fila(k).filter(|f| e == fila::LISTA && f.linea != 0)?;
        Some((f.en_vista as usize, (f.en_vista + f.largo) as usize))
    }
    fn marca(&self, e: u8, k: usize) -> Marca {
        let archivo = e == fila::LISTA && self.b.fila(k).is_some_and(|f| f.linea == 0);
        Marca { letra: '\0', color: archivo.then_some(self.acento) }
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        if e == fila::RESUMEN { self.resumen } else { None }
    }
}

pub struct PanelBuscar<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    pub mayusculas: bool,
    pub palabra: bool,
    /// La fila elegida de los resultados.
    pub elegida: Option<usize>,
    /// El campo o la lista que tenía el teclado cuando el panel lo perdió (vuelve con él).
    foco: u8,
    area: Option<Rect>,
    /// Cuántos resultados se le dieron a la lista.
    filas: usize,
    raton: Point2D,
}

impl<'a> PanelBuscar<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el panel de búsqueda no se pudo cargar: {t}")
            }
        };
        let _ = d.encender(fila::FONDO, capa::SOMBRA, false);
        let _ = d.encender(fila::FONDO, capa::BORDE, false);
        // Los dos aceptan la «/» (las rutas); vacíos, siempre entran.
        let mut c = CampoLinea::nuevo();
        c.con_barra = true;
        let _ = d.poner_linea(fila::BUSCAR, &c);
        let _ = d.poner_linea(fila::REEMPLAZAR, &c);
        PanelBuscar { d, mayusculas: false, palabra: false, elegida: None, foco: fila::BUSCAR, area: None, filas: 0, raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    /// Las opciones elegidas.
    pub const fn opciones(&self) -> OpcionesBusqueda {
        OpcionesBusqueda { mayusculas: self.mayusculas, palabra: self.palabra, atras: false }
    }

    /// Lo escrito en «Buscar».
    pub fn buscar(&self) -> CampoLinea {
        self.d.linea(fila::BUSCAR).unwrap_or_else(CampoLinea::nuevo)
    }

    /// Lo escrito en «Reemplazar».
    pub fn reemplazar(&self) -> CampoLinea {
        self.d.linea(fila::REEMPLAZAR).unwrap_or_else(CampoLinea::nuevo)
    }

    /// Pone el texto de «Reemplazar» (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_reemplazar(&mut self, texto: &str) -> bool {
        self.d.poner_texto(fila::REEMPLAZAR, texto).is_ok()
    }

    /// El teclado al campo «Buscar», con `texto` si no está vacío (lo elegido en el editor; si
    /// pasa de 255 bytes queda lo que había).
    pub fn enfocar(&mut self, texto: &str) {
        if !texto.is_empty() && !texto.contains('\n') {
            let _ = self.d.poner_texto(fila::BUSCAR, texto);
        }
        self.foco = fila::BUSCAR;
        let _ = self.d.enfocar(fila::BUSCAR);
    }

    /// Después de buscar: la lista desde arriba, sin elegida.
    pub fn nuevos_resultados(&mut self) {
        self.elegida = None;
        let _ = self.d.poner_cuantos(fila::LISTA, 0, None);
        self.filas = 0;
    }

    /// El lugar de la fila `e` en el panel `area`.
    pub fn rect_de(area: Rect, e: u8) -> Rect {
        let (x, w) = (area.x + MARGEN, area.w.saturating_sub(2 * MARGEN as u32));
        let y1 = area.y + MARGEN;
        let y2 = y1 + ALTO_CAMPO as i32 + 6;
        let y3 = y2 + ALTO_CAMPO as i32 + 8;
        let y4 = y3 + 30;
        let y5 = y4 + 22;
        match e {
            fila::FONDO => area,
            fila::BUSCAR => Rect::new(x, y1, w, ALTO_CAMPO),
            fila::REEMPLAZAR => Rect::new(x, y2, w.saturating_sub(ANCHO_TODO + 4), ALTO_CAMPO),
            fila::TODO => Rect::new(x + w as i32 - ANCHO_TODO as i32, y2 + 2, ANCHO_TODO, ALTO_CAMPO - 4),
            fila::MAYUSCULAS => Rect::new(x, y3, ANCHO_MAYUSCULAS, 24),
            fila::PALABRA => Rect::new(x + ANCHO_MAYUSCULAS as i32, y3, w.saturating_sub(ANCHO_MAYUSCULAS), 24),
            fila::RESUMEN => Rect::new(x, y4, w, 18),
            _ => Rect::new(area.x, y5, area.w, (area.bottom() as i32 - y5).max(0) as u32),
        }
    }

    /// Cada fila en su lugar (solo si cambió) y los resultados en la lista.
    fn acomodar(&mut self, area: Rect, n: usize) {
        if self.area != Some(area) {
            self.area = Some(area);
            for e in 0..TENSORES as u8 {
                let _ = self.d.poner_lugar(e, lugar(Self::rect_de(area, e)));
            }
        }
        if self.filas != n {
            self.filas = n;
            let _ = self.d.poner_cuantos(fila::LISTA, n, self.elegida.filter(|&k| k < n));
        }
        let _ = self.d.poner_valor(fila::MAYUSCULAS, q(self.mayusculas as i64));
        let _ = self.d.poner_valor(fila::PALABRA, q(self.palabra as i64));
    }

    /// Lo que tiene el teclado adentro del panel.
    fn con_foco(&self) -> Option<u8> {
        (0..TENSORES as u8).find(|&e| self.d.tiene_foco(e))
    }

    /// Un evento sobre el panel (`area`). `n` = cuántas filas de resultados hay.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, teclado: &Teclado, n: usize) -> Option<AccionBuscar> {
        self.acomodar(area, n);
        if let Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) = *ev {
            self.raton = p;
        }
        // El panel vuelve a tener el teclado: lo que lo tenía.
        if self.con_foco().is_none() && matches!(ev, Evento::TeclaPresionada(_)) {
            let _ = self.d.enfocar(self.foco);
        }
        // Flecha abajo en un campo, con resultados: a la lista.
        if matches!(ev, Evento::TeclaPresionada(codigo::ABAJO)) && n > 0 && matches!(self.con_foco(), Some(fila::BUSCAR | fila::REEMPLAZAR)) {
            let el = self.elegida.unwrap_or(0).min(n - 1);
            self.elegida = Some(el);
            let _ = self.d.poner_cuantos(fila::LISTA, n, Some(el));
            let _ = self.d.enfocar(fila::LISTA);
            self.foco = fila::LISTA;
            return None;
        }
        let b = (n > 0) as u128;
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton).con_teclado(*teclado), b);
        if let Some(e) = self.con_foco() {
            self.foco = e;
        }
        self.elegida = self.d.elegido(fila::LISTA);
        let mut pedido = None;
        for &f in s.funciones() {
            pedido = match f {
                0 => Some(AccionBuscar::Buscar),
                1 => (n > 0).then_some(AccionBuscar::ReemplazarTodo),
                2 => {
                    self.mayusculas = self.d.valor(fila::MAYUSCULAS).is_some_and(|v| v.piso() != 0);
                    self.palabra = self.d.valor(fila::PALABRA).is_some_and(|v| v.piso() != 0);
                    Some(AccionBuscar::Buscar)
                }
                _ => self.elegida.filter(|&k| k < n).map(AccionBuscar::Abrir),
            };
        }
        pedido
    }

    /// Dibuja el panel en `area`. `buscado`: ya se buscó lo que hay escrito (si no, se invita a
    /// apretar Enter). `con_foco`: el panel tiene el teclado.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, b: &Busqueda, buscado: bool, con_foco: bool) {
        let n = if buscado { b.filas() } else { 0 };
        self.acomodar(area, n);
        // Sin el teclado, nada del panel lo muestra (se recuerda quién lo tenía).
        if !con_foco {
            if let Some(e) = self.con_foco() {
                self.foco = e;
            }
            self.d.sin_foco();
        } else if self.con_foco().is_none() {
            let _ = self.d.enfocar(self.foco);
        }
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), (n > 0) as u128);
        // El resumen.
        let mut t = [0u8; 120];
        let mut w = crate::Escritor { b: &mut t, n: 0 };
        let _ = if self.buscar().bytes().is_empty() {
            core::fmt::Write::write_str(&mut w, "Escribí qué buscar y Enter")
        } else if !buscado {
            core::fmt::Write::write_str(&mut w, "Enter para buscar")
        } else if b.coincidencias == 0 {
            core::fmt::Write::write_fmt(&mut w, format_args!("Sin resultados ({} archivos mirados)", b.mirados))
        } else {
            let s_ = |n: usize| if n == 1 { "" } else { "s" };
            core::fmt::Write::write_fmt(&mut w, format_args!("{} resultado{} en {} archivo{}{}", b.coincidencias, s_(b.coincidencias), b.archivos, s_(b.archivos), if b.cortado { " (no entró todo)" } else { "" }))
        };
        let n_t = w.n;
        let resumen = core::str::from_utf8(&t[..n_t]).unwrap_or("");
        // Los números de las líneas que se ven.
        let (desde, v) = self.d.tensor(fila::LISTA).map_or((0, 0), |t| (rustgraph_logica::lista::desde(t) as usize, rustgraph_logica::lista::visibles(t) as usize));
        let mut numeros = [([0u8; 12], 0usize); 64];
        for (i, k) in (desde..(desde + v).min(n)).take(64).enumerate() {
            if let Some(f) = b.fila(k) {
                let mut num = [0u8; 12];
                let l = rustgraph_texto::u32_a_dec(f.linea, &mut num);
                numeros[i] = (num, l);
            }
        }
        let del = DelPanel { b, numeros: &numeros, desde, acento: p.acento, resumen: (b.cortado && buscado).then_some(p.destructivo) };
        dibujar_todos_con(s, p, &self.d, &[resumen], &del);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_teclado::Distribucion;

    fn panel() -> PanelBuscar<'static> {
        PanelBuscar::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    fn clic(pb: &mut PanelBuscar, area: Rect, t: &Teclado, n: usize, p: Point2D) -> Option<AccionBuscar> {
        let m = pb.procesar(&Evento::MouseMove(p), area, t, n);
        let c = pb.procesar(&Evento::MouseClick(p), area, t, n);
        let s = pb.procesar(&Evento::MouseSuelto(p), area, t, n);
        m.or(c).or(s)
    }

    #[test]
    fn teclas_y_clics() {
        let mut pb = panel();
        let t = Teclado::nuevo(Distribucion::Us);
        let area = Rect::new(0, 30, 280, 600);
        pb.enfocar("");
        for k in [19, 23, 34] {
            assert_eq!(pb.procesar(&Evento::TeclaPresionada(k), area, &t, 0), None); // «rig»
        }
        assert_eq!(pb.buscar().texto(), "rig");
        assert_eq!(pb.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, 0), Some(AccionBuscar::Buscar));
        // Tab va a «Reemplazar».
        pb.procesar(&Evento::TeclaPresionada(codigo::TAB), area, &t, 0);
        pb.procesar(&Evento::TeclaPresionada(30), area, &t, 0);
        assert_eq!(pb.reemplazar().texto(), "a");
        // Un clic en «Buscar» le devuelve el teclado; con acento (latinoamericano).
        let b = PanelBuscar::rect_de(area, fila::BUSCAR);
        clic(&mut pb, area, &t, 0, Point2D::new(b.x + 5, b.y + 5));
        let lat = Teclado::nuevo(Distribucion::Latinoamerica);
        pb.procesar(&Evento::TeclaPresionada(codigo::FIN), area, &lat, 0);
        for k in [26, 30] {
            pb.procesar(&Evento::TeclaPresionada(k), area, &lat, 0);
        }
        assert_eq!(pb.buscar().texto(), "rigá");
        assert_eq!(pb.reemplazar().texto(), "a");
        // Las opciones vuelven a buscar.
        let c = PanelBuscar::rect_de(area, fila::MAYUSCULAS);
        assert_eq!(clic(&mut pb, area, &t, 0, Point2D::new(c.x + 10, c.y + 12)), Some(AccionBuscar::Buscar));
        assert!(pb.opciones().mayusculas && !pb.opciones().palabra);
        // «Todo» sin resultados no hace nada; con resultados, pide reemplazar.
        let todo = PanelBuscar::rect_de(area, fila::TODO).centro();
        assert_eq!(clic(&mut pb, area, &t, 0, todo), None);
        assert_eq!(clic(&mut pb, area, &t, 5, todo), Some(AccionBuscar::ReemplazarTodo));
        // Un clic en la lista abre esa fila; las flechas eligen y Enter abre.
        let l = PanelBuscar::rect_de(area, fila::LISTA);
        assert_eq!(clic(&mut pb, area, &t, 5, Point2D::new(l.x + 5, l.y + ALTO_RESULTADO + 3)), Some(AccionBuscar::Abrir(1)));
        pb.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area, &t, 5);
        assert_eq!(pb.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, 5), Some(AccionBuscar::Abrir(2)));
        assert_eq!(clic(&mut pb, area, &t, 5, Point2D::new(l.x + 5, l.y + 5 * ALTO_RESULTADO + 3)), None, "más allá de la última");
        // Con muchas, elegir hacia abajo hace bajar la vista.
        for _ in 0..200 {
            pb.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area, &t, 300);
        }
        assert_eq!(pb.elegida, Some(202));
        let t_ = pb.d.tensor(fila::LISTA).unwrap();
        let (desde, v) = (rustgraph_logica::lista::desde(t_), rustgraph_logica::lista::visibles(t_));
        assert!(desde > 0 && desde <= 202 && 202 < desde + v);
        // Desde un campo, la flecha abajo pasa a la lista.
        clic(&mut pb, area, &t, 300, Point2D::new(b.x + 5, b.y + 5));
        pb.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area, &t, 300);
        assert_eq!(pb.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, 300), Some(AccionBuscar::Abrir(202)));
    }
}
