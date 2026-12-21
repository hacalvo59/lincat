//! **El lanzador de órdenes** (Ctrl+Mayús+P en el IDE): una caja arriba de todo donde se
//! escribe parte del nombre de una orden y se elige de la lista. Las órdenes son los ítems de
//! los menús de la app (los mismos textos y atajos), así que no hay otra lista que mantener.
//!
//! Se encuentra sin mirar mayúsculas ni acentos («confirmar» encuentra «Confirmar», «menu»
//! encuentra «Menú»): primero lo que tiene las palabras escritas, después lo que tiene las letras
//! en orden («gcf» → «Git: Confirmar»). Lo deshabilitado se ve apagado y no se puede elegir.
//!
//! Es del catálogo ([`TABLA`]): el fondo (un panel), lo que se escribe (una línea), las órdenes
//! (una lista de un clic: el menú en su columna, la orden y su atajo a la derecha) y lo que se ve
//! si no hay ninguna (una etiqueta). Las flechas mueven la elegida sin sacar el teclado de la
//! línea; Enter o un clic la ejecutan; Esc o un clic afuera cierran. Los tensores los da la app.

use crate::arbol::Marca;
use crate::campo::{CampoLinea, ALTO_CAMPO};
use crate::capas::{dibujar_todos_con, Renglones};
use crate::menu::Menu;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, capa, variante, widget};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, Fuente};

/// Cuántas órdenes se listan como mucho.
pub const MAX_LANZADOR: usize = 128;
/// Cuántas filas se ven a la vez.
pub const FILAS_LANZADOR: usize = 12;
const ALTO_FILA: i32 = 28;
/// Lo que se escribe como mucho (lo demás no entra en la búsqueda).
const MAX_ESCRITO: usize = 96;
/// Las letras que se comparan (lo demás de un texto largo no cuenta).
const MAX_LETRAS: usize = 96;

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionLanzador {
    /// Ejecutar la orden con este id (el del ítem del menú).
    Ejecutar(u16),
    Cerrar,
}

/// La letra sin acento y en minúscula (para comparar).
fn plana(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'Á' | 'À' | 'Â' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ñ' | 'Ñ' => 'n',
        _ => c.to_ascii_lowercase(),
    }
}

/// El texto con sus letras planas, en `buf`. Devuelve cuántas.
fn aplanar(t: &str, buf: &mut [char; MAX_LETRAS]) -> usize {
    let mut n = 0;
    for c in t.chars().take(MAX_LETRAS) {
        buf[n] = plana(c);
        n += 1;
    }
    n
}

/// ¿Qué tan bien encuentra `consulta` a `texto`? `None`: no lo encuentra. Más es mejor.
pub fn parecido(texto: &str, consulta: &str) -> Option<u32> {
    let mut t = ['\0'; MAX_LETRAS];
    let nt = aplanar(texto, &mut t);
    let t = &t[..nt];
    let mut q = ['\0'; MAX_LETRAS];
    let nq = aplanar(consulta.trim(), &mut q);
    let q = &q[..nq];
    if q.is_empty() {
        return Some(0);
    }
    // 1. Cada palabra escrita está en el texto (mejor si empieza una palabra, y si está antes).
    let mut puntos = 0u32;
    let mut todas = true;
    for palabra in q.split(|&c| c == ' ').filter(|p| !p.is_empty()) {
        let pos = (0..=t.len().saturating_sub(palabra.len())).filter(|&i| i + palabra.len() <= t.len()).find(|&i| t[i..i + palabra.len()] == *palabra);
        match pos {
            Some(i) => {
                let inicio = i == 0 || !t[i - 1].is_alphanumeric();
                puntos += if inicio { 300 } else { 200 } - (i as u32).min(99);
            }
            None => {
                todas = false;
                break;
            }
        }
    }
    if todas {
        return Some(10_000 + puntos);
    }
    // 2. Las letras en orden (sin los espacios), con menos saltos mejor.
    let (mut j, mut saltos, mut antes) = (0, 0u32, None);
    for (i, &c) in t.iter().enumerate() {
        if j < q.len() && q[j] == ' ' {
            j += 1;
        }
        if j < q.len() && c == q[j] {
            if antes.is_some_and(|a: usize| a + 1 != i) {
                saltos += 1;
            }
            antes = Some(i);
            j += 1;
        }
    }
    (j == q.len()).then(|| 5_000u32.saturating_sub(saltos * 50 + t.len() as u32))
}

/// Las filas de la tabla.
pub mod fila {
    pub const FONDO: u8 = 0;
    pub const ORDEN: u8 = 1;
    pub const LISTA: u8 = 2;
    pub const NADA: u8 = 3;
}

/// Los tensores que toma de la app.
pub const TENSORES: usize = 4;

static FUNCIONES: [&str; 2] = ["aceptar", "abrir"];
static CONDICIONES: [&str; 1] = ["vacia"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

/// Las piezas, declaradas. Si tuvieran un error, no compilaría.
pub static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::LINEA, "Escribí una orden (por ejemplo: confirmar, terminal, buscar)", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.agregar(widget::LISTA, "", CERO, "abrir"));
    declarar(r.al(aviso::ABRIR, "abrir"));
    declarar(r.un_clic());
    declarar(r.agregar(widget::ETIQUETA, "No hay órdenes con eso", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("vacia"));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da el lanzador al dibujar: cada orden con su menú y su atajo, apagada si no se puede.
struct DelLanzador<'b> {
    l: &'b Lanzador<'b>,
    menus: &'b [Menu],
    habilitado: &'b dyn Fn(u16) -> bool,
    ancho_menu: i32,
    tenue: Rgb,
}

impl DelLanzador<'_> {
    fn item(&self, k: usize) -> Option<(&'static str, &crate::menu::ItemMenu)> {
        let (m, i) = self.l.orden(k)?;
        let menu = self.menus.get(m)?;
        Some((menu.titulo, menu.items.get(i)?))
    }
}

impl Renglones for DelLanzador<'_> {
    fn texto(&self, e: u8, k: usize) -> &str {
        if e != fila::LISTA {
            return "";
        }
        self.item(k).map_or("", |(_, it)| it.texto)
    }
    fn antes(&self, e: u8, k: usize) -> &str {
        if e != fila::LISTA {
            return "";
        }
        self.item(k).map_or("", |(t, _)| t)
    }
    fn ancho_antes(&self, _e: u8) -> i32 {
        self.ancho_menu
    }
    fn nota(&self, e: u8, k: usize) -> &str {
        if e != fila::LISTA {
            return "";
        }
        self.item(k).map_or("", |(_, it)| it.atajo)
    }
    fn marca(&self, e: u8, k: usize) -> Marca {
        let apagada = e == fila::LISTA && self.item(k).is_some_and(|(_, it)| !(self.habilitado)(it.id));
        Marca { letra: '\0', color: apagada.then_some(self.tenue) }
    }
}

pub struct Lanzador<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    pub abierto: bool,
    /// Lo que se encontró: (menú, ítem), de lo mejor a lo peor.
    lista: [(u8, u8); MAX_LANZADOR],
    n: usize,
    /// Lo escrito cuando se armó la lista (si cambia, se arma de nuevo).
    escrito: [u8; MAX_ESCRITO],
    largo: usize,
    /// Dónde va (arriba y al medio de la pantalla), ya puesto en las piezas.
    lugar: Rect,
    raton: Point2D,
}

impl<'a> Lanzador<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &[], paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el lanzador no se pudo cargar: {t}")
            }
        };
        let _ = d.poner_alto_fila(fila::LISTA, ALTO_FILA as u32);
        // La lista va sobre el fondo, sin su propio borde.
        let _ = d.encender(fila::LISTA, capa::BORDE, false);
        Lanzador { d, abierto: false, lista: [(0, 0); MAX_LANZADOR], n: 0, escrito: [0; MAX_ESCRITO], largo: 0, lugar: Rect::new(0, 0, 0, 0), raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    /// Abre vacío, con todas las órdenes y el teclado en la línea.
    pub fn abrir(&mut self, menus: &[Menu]) {
        self.abierto = true;
        let mut c = CampoLinea::nuevo();
        c.con_barra = true;
        let _ = self.d.poner_linea(fila::ORDEN, &c);
        let _ = self.d.enfocar(fila::ORDEN);
        self.largo = 0;
        self.filtrar(menus, "");
    }

    /// Cuántas órdenes hay en la lista.
    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// La orden `i` de la lista: (menú, ítem).
    pub fn orden(&self, i: usize) -> Option<(usize, usize)> {
        self.lista[..self.n].get(i).map(|&(m, k)| (m as usize, k as usize))
    }

    /// La orden elegida.
    pub fn elegida(&self) -> Option<usize> {
        self.d.elegido(fila::LISTA)
    }

    /// Arma la lista con `consulta` y elige la primera.
    fn filtrar(&mut self, menus: &[Menu], consulta: &str) {
        let mut puntos = [0u32; MAX_LANZADOR];
        self.n = 0;
        for (m, menu) in menus.iter().enumerate().take(u8::MAX as usize) {
            for (k, item) in menu.items.iter().enumerate().take(u8::MAX as usize) {
                // Se busca en «Menú: ítem» (así «git sub» encuentra «Git: Subir»).
                let mut b = [0u8; 160];
                let mut n = 0;
                for parte in [menu.titulo, ": ", item.texto] {
                    let l = parte.len().min(b.len() - n);
                    b[n..n + l].copy_from_slice(&parte.as_bytes()[..l]);
                    n += l;
                }
                let texto = core::str::from_utf8(&b[..n]).unwrap_or(item.texto);
                let Some(p) = parecido(texto, consulta) else { continue };
                if self.n == MAX_LANZADOR {
                    break;
                }
                // En su lugar, por puntos (los iguales quedan en el orden de los menús).
                let lugar = puntos[..self.n].iter().position(|&x| x < p).unwrap_or(self.n);
                self.lista.copy_within(lugar..self.n, lugar + 1);
                puntos.copy_within(lugar..self.n, lugar + 1);
                self.lista[lugar] = (m as u8, k as u8);
                puntos[lugar] = p;
                self.n += 1;
            }
        }
        let _ = self.d.poner_cuantos(fila::LISTA, self.n, (self.n > 0).then_some(0));
        self.lugar = Rect::new(0, 0, 0, 0); // el alto cambia con las filas
    }

    /// Si lo escrito cambió, arma la lista de nuevo.
    fn seguir_lo_escrito(&mut self, menus: &[Menu]) {
        let Some(c) = self.d.linea(fila::ORDEN) else { return };
        let t = c.texto();
        let l = t.len().min(MAX_ESCRITO);
        if self.escrito[..self.largo] != t.as_bytes()[..l] {
            self.escrito[..l].copy_from_slice(&t.as_bytes()[..l]);
            self.largo = l;
            let mut b = [0u8; MAX_ESCRITO];
            b[..l].copy_from_slice(&self.escrito[..l]);
            let consulta = core::str::from_utf8(&b[..l]).unwrap_or("");
            self.filtrar(menus, consulta);
        }
    }

    /// Dónde va, arriba y al medio de `pantalla` (tan alto como las filas que muestra).
    pub fn rect_en(&self, pantalla: Rect) -> Rect {
        let w = pantalla.w.saturating_sub(40).min(640);
        let filas = self.n.clamp(1, FILAS_LANZADOR) as i32;
        let h = (12 + ALTO_CAMPO as i32 + 8 + filas * ALTO_FILA + 8) as u32;
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + 40, w, h.min(pantalla.h.saturating_sub(50)))
    }

    /// La zona de la lista dentro de `a` (la del lanzador).
    fn rect_lista(a: Rect) -> Rect {
        let y = a.y + 12 + ALTO_CAMPO as i32 + 8;
        Rect::new(a.x + 6, y, a.w.saturating_sub(12), (a.bottom() as i32 - 8 - y).max(1) as u32)
    }

    /// La capa 0 de cada pieza. Solo si cambió.
    fn acomodar(&mut self, pantalla: Rect) {
        let a = self.rect_en(pantalla);
        if a == self.lugar {
            return;
        }
        self.lugar = a;
        let _ = self.d.poner_lugar(fila::FONDO, lugar(a));
        let _ = self.d.poner_lugar(fila::ORDEN, lugar(Rect::new(a.x + 12, a.y + 12, a.w.saturating_sub(24), ALTO_CAMPO)));
        let l = Self::rect_lista(a);
        let _ = self.d.poner_lugar(fila::LISTA, lugar(l));
        let _ = self.d.poner_lugar(fila::NADA, lugar(Rect::new(l.x + 16, l.y + (ALTO_FILA - Fuente::NORMAL.alto as i32) / 2, l.w.saturating_sub(32), Fuente::NORMAL.alto as u32)));
    }

    /// La orden `i`, si se puede ejecutar.
    fn ejecutar(&mut self, i: Option<usize>, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) -> Option<AccionLanzador> {
        let (m, k) = self.orden(i?)?;
        let id = menus.get(m)?.items.get(k)?.id;
        if !habilitado(id) {
            return None;
        }
        self.abierto = false;
        Some(AccionLanzador::Ejecutar(id))
    }

    /// Un evento con el lanzador abierto (es modal: todo lo usa él).
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) -> Option<AccionLanzador> {
        self.acomodar(pantalla);
        if let Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) = *ev {
            self.raton = p;
        }
        match *ev {
            Evento::TeclaPresionada(codigo::ESC) => {
                self.abierto = false;
                return Some(AccionLanzador::Cerrar);
            }
            Evento::MouseClick(p) if !self.lugar.contains(p) => {
                self.abierto = false;
                return Some(AccionLanzador::Cerrar);
            }
            // Las flechas mueven la elegida; el teclado sigue en la línea.
            Evento::TeclaPresionada(t @ (codigo::ABAJO | codigo::ARRIBA)) => {
                if self.n > 0 {
                    let el = self.elegida().unwrap_or(0);
                    let el = if t == codigo::ABAJO { (el + 1) % self.n } else { (el + self.n - 1) % self.n };
                    let _ = self.d.poner_cuantos(fila::LISTA, self.n, Some(el));
                }
                return None;
            }
            _ => {}
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton).con_teclado(*teclado), (self.n == 0) as u128);
        self.seguir_lo_escrito(menus);
        // Enter en la línea o un clic en una orden: la elegida.
        let pedido = if s.funciones().is_empty() { None } else { self.ejecutar(self.elegida(), menus, habilitado) };
        // Que el teclado no se vaya de la línea (un clic en la lista se lo llevaría).
        if self.abierto && !self.d.tiene_foco(fila::ORDEN) {
            let _ = self.d.enfocar(fila::ORDEN);
        }
        pedido
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) {
        self.acomodar(pantalla);
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), (self.n == 0) as u128);
        let f = &Fuente::NORMAL;
        let ancho_menu = menus.iter().map(|m| ancho_texto_con(m.titulo, f) as i32).max().unwrap_or(0) + 16;
        let del = DelLanzador { l: self, menus, habilitado, ancho_menu, tenue: p.texto_tenue };
        dibujar_todos_con(s, p, &self.d, &[], &del);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::menu::ItemMenu;
    use rustgraph_teclado::Distribucion;

    const ARCHIVO: &[ItemMenu] = &[ItemMenu::nuevo("Guardar", "Ctrl+S", 3), ItemMenu::nuevo("Salir", "Ctrl+Q", 7)];
    const VER: &[ItemMenu] = &[ItemMenu::nuevo("Terminal", "Ctrl+J", 21), ItemMenu::nuevo("Menú de ejemplo", "", 9)];
    const GIT: &[ItemMenu] = &[ItemMenu::nuevo("Confirmar cambios (commit)…", "Ctrl+Mayús+G", 52), ItemMenu::nuevo("Subir (push)…", "", 53)];
    const MENUS: &[Menu] = &[Menu { titulo: "Archivo", items: ARCHIVO }, Menu { titulo: "Ver", items: VER }, Menu { titulo: "Git", items: GIT }];

    #[test]
    fn encuentra_sin_mayusculas_ni_acentos() {
        assert!(parecido("Git: Confirmar cambios", "confirmar").is_some());
        assert!(parecido("Ver: Menú de ejemplo", "MENU").is_some());
        assert!(parecido("Git: Subir (push)…", "git sub").is_some());
        assert!(parecido("Git: Confirmar cambios", "gcc").is_some(), "las letras en orden");
        assert!(parecido("Archivo: Guardar", "xyz").is_none());
        // Las palabras enteras antes que las letras sueltas; el principio de palabra antes.
        assert!(parecido("Ver: Terminal", "term").unwrap() > parecido("Archivo: Salir", "ar").unwrap_or(0).min(9_999));
        assert!(parecido("Ver: Terminal", "ter") > parecido("Git: Subir", "sbr"));
        assert!(parecido("Git: Subir", "sub") > parecido("Git: Confirmar cambios", "amb"));
    }

    #[test]
    fn filtra_elige_y_ejecuta() {
        let t = Teclado::nuevo(Distribucion::Us);
        let pantalla = Rect::new(0, 0, 1280, 760);
        let todo = |_: u16| true;
        let mut l = Lanzador::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak());
        let tecla = |l: &mut Lanzador, k: u32, h: &dyn Fn(u16) -> bool| {
            let r = l.procesar(&Evento::TeclaPresionada(k), pantalla, &t, MENUS, h);
            l.procesar(&Evento::TeclaLiberada(k), pantalla, &t, MENUS, h);
            r
        };
        l.abrir(MENUS);
        assert_eq!(l.cantidad(), 6, "vacío: todas");
        for k in [34, 23, 20] {
            tecla(&mut l, k, &todo); // «git»
        }
        assert_eq!(l.cantidad(), 2);
        assert_eq!(l.orden(0), Some((2, 0)));
        assert_eq!(l.elegida(), Some(0));
        tecla(&mut l, codigo::ABAJO, &todo);
        assert_eq!(l.elegida(), Some(1), "la flecha mueve la elegida");
        assert!(l.d.tiene_foco(fila::ORDEN), "y el teclado sigue en la línea");
        assert_eq!(tecla(&mut l, codigo::ENTER, &todo), Some(AccionLanzador::Ejecutar(53)));
        assert!(!l.abierto);
        // Lo deshabilitado no se ejecuta.
        l.abrir(MENUS);
        let sin_salir = |id: u16| id != 7;
        for k in [31, 30, 38] {
            tecla(&mut l, k, &sin_salir); // «sal»
        }
        assert_eq!(l.orden(0), Some((0, 1)));
        assert_eq!(tecla(&mut l, codigo::ENTER, &sin_salir), None);
        assert!(l.abierto);
        // Un clic en una fila la ejecuta; afuera, cierra.
        l.abrir(MENUS);
        let a = Lanzador::rect_lista(l.rect_en(pantalla));
        let p = Point2D::new(a.x + 40, a.y + 2 * ALTO_FILA + 5);
        let mut r = None;
        for ev in [Evento::MouseMove(p), Evento::MouseClick(p), Evento::MouseSuelto(p)] {
            r = l.procesar(&ev, pantalla, &t, MENUS, &todo).or(r);
        }
        assert_eq!(r, Some(AccionLanzador::Ejecutar(21)));
        l.abrir(MENUS);
        assert_eq!(l.procesar(&Evento::MouseClick(Point2D::new(2, 700)), pantalla, &t, MENUS, &todo), Some(AccionLanzador::Cerrar));
        // Esc cierra.
        l.abrir(MENUS);
        assert_eq!(tecla(&mut l, codigo::ESC, &todo), Some(AccionLanzador::Cerrar));
    }

    /// Se dibuja con las piezas: el menú tenue en su columna, la orden, el atajo a la derecha y
    /// lo apagado tenue; sin órdenes, lo dice.
    #[test]
    fn se_dibuja_con_las_piezas() {
        let pantalla = Rect::new(0, 0, 1280, 760);
        let p = Paleta::oscura();
        let mut px = std::vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        let mut l = Lanzador::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak());
        l.abrir(MENUS);
        let sin_salir = |id: u16| id != 7;
        l.dibujar(&s, &p, pantalla, MENUS, &sin_salir);
        let a = Lanzador::rect_lista(l.rect_en(pantalla));
        let color = |c: Rgb| {
            let mut v = [0u32; 1];
            // SAFETY: un píxel.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), c);
            v[0]
        };
        let hay = |x0: i32, x1: i32, fila: i32, c: u32| (x0..x1).any(|x| (a.y + fila * ALTO_FILA..a.y + (fila + 1) * ALTO_FILA).any(|y| px[(y * 1280 + x) as usize] == c));
        let (texto, tenue) = (color(p.texto), color(p.texto_tenue));
        // Fila 1: «Archivo» (tenue) «Salir» apagado; fila 0: «Guardar» en el color del texto.
        let ancho_menu = ancho_texto_con("Archivo", &Fuente::NORMAL) as i32 + 16;
        let x_orden = a.x + 8 + crate::capas::SANGRIA_ANTES + ancho_menu;
        assert!(hay(a.x + 8, x_orden - 16, 0, tenue), "el menú, tenue");
        assert!(hay(x_orden, x_orden + 60, 0, texto), "la orden");
        assert!(!hay(x_orden, x_orden + 60, 1, texto) && hay(x_orden, x_orden + 60, 1, tenue), "Salir, apagada");
        assert!(hay(a.right() as i32 - 80, a.right() as i32 - 8, 0, tenue), "el atajo a la derecha");
        // Sin órdenes: el aviso.
        let t = Teclado::nuevo(Distribucion::Us);
        for k in [45, 21, 44] {
            l.procesar(&Evento::TeclaPresionada(k), pantalla, &t, MENUS, &sin_salir); // «xyz»
        }
        assert_eq!(l.cantidad(), 0);
        l.dibujar(&s, &p, pantalla, MENUS, &sin_salir);
        assert!(l.d.tensor(fila::NADA).unwrap().visible());
        if let Ok(dir) = std::env::var("CAPTURAS") {
            l.abrir(MENUS);
            for k in [34, 23] {
                l.procesar(&Evento::TeclaPresionada(k), pantalla, &t, MENUS, &sin_salir);
            }
            l.dibujar(&s, &p, pantalla, MENUS, &sin_salir);
            let _ = std::fs::write(std::format!("{dir}/lanzador.ppm"), ppm(&px, 1280, 760));
        }
    }

    fn ppm(px: &[u32], w: usize, h: usize) -> std::vec::Vec<u8> {
        let mut v = std::format!("P6\n{w} {h}\n255\n").into_bytes();
        for &c in &px[..w * h] {
            v.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        v
    }
}
