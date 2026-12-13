//! **El lanzador de órdenes** (Ctrl+Mayús+P en el IDE): una caja arriba de todo donde se
//! escribe parte del nombre de una orden y se elige de la lista. Las órdenes son los ítems de
//! los menús de la app (los mismos textos y atajos), así que no hay otra lista que mantener.
//!
//! Se encuentra sin mirar mayúsculas ni acentos («confirmar» encuentra «Confirmar», «menu»
//! encuentra «Menú»): primero lo que tiene las palabras escritas, después lo que tiene las letras
//! en orden («gcf» → «Git: Confirmar»). Lo deshabilitado se ve apagado y no se puede elegir.

use crate::campo::{CampoLinea, ALTO_CAMPO};
use crate::menu::Menu;
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Cuántas órdenes se listan como mucho.
pub const MAX_LANZADOR: usize = 128;
/// Cuántas filas se ven a la vez.
pub const FILAS_LANZADOR: usize = 12;
const ALTO_FILA: i32 = 28;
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

pub struct Lanzador {
    pub abierto: bool,
    pub campo: CampoLinea,
    /// Lo que se encontró: (menú, ítem), de lo mejor a lo peor.
    lista: [(u8, u8); MAX_LANZADOR],
    n: usize,
    elegida: usize,
    desde: usize,
    raton: Point2D,
}

impl Default for Lanzador {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl Lanzador {
    pub const fn nuevo() -> Self {
        let mut campo = CampoLinea::nuevo();
        campo.con_barra = true;
        Lanzador { abierto: false, campo, lista: [(0, 0); MAX_LANZADOR], n: 0, elegida: 0, desde: 0, raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    /// Abre vacío, con todas las órdenes.
    pub fn abrir(&mut self, menus: &[Menu]) {
        self.abierto = true;
        self.campo.fijar("");
        self.campo.foco = true;
        self.filtrar(menus);
    }

    /// Cuántas órdenes hay en la lista.
    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// La orden `i` de la lista: (menú, ítem).
    pub fn orden(&self, i: usize) -> Option<(usize, usize)> {
        self.lista[..self.n].get(i).map(|&(m, k)| (m as usize, k as usize))
    }

    /// Arma la lista con lo escrito.
    fn filtrar(&mut self, menus: &[Menu]) {
        let mut puntos = [0u32; MAX_LANZADOR];
        self.n = 0;
        let consulta = self.campo.texto();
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
        self.elegida = 0;
        self.desde = 0;
    }

    /// Dónde va, arriba y al medio de `pantalla` (tan alto como las filas que muestra).
    pub fn rect_en(&self, pantalla: Rect) -> Rect {
        let w = pantalla.w.saturating_sub(40).min(640);
        let filas = self.n.clamp(1, FILAS_LANZADOR) as i32;
        let h = (12 + ALTO_CAMPO as i32 + 8 + filas * ALTO_FILA + 8) as u32;
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + 40, w, h.min(pantalla.h.saturating_sub(50)))
    }

    fn rect_campo(a: Rect) -> Rect {
        Rect::new(a.x + 12, a.y + 12, a.w.saturating_sub(24), ALTO_CAMPO)
    }

    fn rect_fila(a: Rect, i: usize) -> Rect {
        Rect::new(a.x + 6, a.y + 12 + ALTO_CAMPO as i32 + 8 + i as i32 * ALTO_FILA, a.w.saturating_sub(12), ALTO_FILA as u32)
    }

    /// La orden elegible `i`, si se puede ejecutar.
    fn ejecutar(&mut self, i: usize, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) -> Option<AccionLanzador> {
        let (m, k) = self.orden(i)?;
        let id = menus.get(m)?.items.get(k)?.id;
        if !habilitado(id) {
            return None;
        }
        self.abierto = false;
        Some(AccionLanzador::Ejecutar(id))
    }

    /// Un evento con el lanzador abierto (es modal: todo lo usa él).
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) -> Option<AccionLanzador> {
        let a = self.rect_en(pantalla);
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                None
            }
            Evento::Rueda(d) => {
                self.desde = (self.desde as i64 - d as i64).clamp(0, self.n.saturating_sub(FILAS_LANZADOR) as i64) as usize;
                None
            }
            Evento::MouseClick(p) => {
                self.raton = p;
                if !a.contains(p) {
                    self.abierto = false;
                    return Some(AccionLanzador::Cerrar);
                }
                let i = (0..FILAS_LANZADOR).find(|&f| Self::rect_fila(a, f).contains(p))? + self.desde;
                self.ejecutar(i, menus, habilitado)
            }
            Evento::TeclaPresionada(t) => match t {
                codigo::ESC => {
                    self.abierto = false;
                    Some(AccionLanzador::Cerrar)
                }
                codigo::ENTER | codigo::KP_ENTER => self.ejecutar(self.elegida, menus, habilitado),
                codigo::ABAJO | codigo::ARRIBA => {
                    if self.n > 0 {
                        self.elegida = if t == codigo::ABAJO { (self.elegida + 1) % self.n } else { (self.elegida + self.n - 1) % self.n };
                        if self.elegida < self.desde {
                            self.desde = self.elegida;
                        } else if self.elegida >= self.desde + FILAS_LANZADOR {
                            self.desde = self.elegida + 1 - FILAS_LANZADOR;
                        }
                    }
                    None
                }
                _ => {
                    if self.campo.tecla(t, teclado) {
                        self.filtrar(menus);
                    }
                    None
                }
            },
            _ => None,
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, pantalla: Rect, menus: &[Menu], habilitado: &dyn Fn(u16) -> bool) {
        let a = self.rect_en(pantalla);
        s.fill_rounded_rect(Rect::new(a.x + 3, a.y + 5, a.w, a.h), 12, mezclar(Rgb::new(0, 0, 0), p.fondo, 70));
        s.fill_rounded_rect(a, 12, p.vista);
        s.stroke_rounded_rect(a, 12, 1, p.borde());
        let s = &s.con_recorte(a);
        self.campo.dibujar(s, p, Self::rect_campo(a), "Escribí una orden (por ejemplo: confirmar, terminal, buscar)");
        if self.n == 0 {
            dibujar_texto_con(s, a.x + 22, Self::rect_fila(a, 0).y + 6, "No hay órdenes con eso", &Fuente::NORMAL, p.texto_tenue);
        }
        for f in 0..FILAS_LANZADOR {
            let i = self.desde + f;
            let Some((m, k)) = self.orden(i) else { break };
            let (menu, item) = (&menus[m], &menus[m].items[k]);
            let r = Self::rect_fila(a, f);
            let si = habilitado(item.id);
            if i == self.elegida {
                s.fill_rounded_rect(r, 6, p.seleccion());
            }
            let y = r.y + (ALTO_FILA - Fuente::NORMAL.alto as i32) / 2;
            let color = if si { p.texto } else { p.texto_tenue };
            let x = r.x + 10;
            dibujar_texto_con(s, x, y, menu.titulo, &Fuente::NORMAL, p.texto_tenue);
            let x = x + ancho_texto_con(menu.titulo, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, x, y, ": ", &Fuente::NORMAL, p.texto_tenue);
            let x = x + ancho_texto_con(": ", &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, x, y, item.texto, &Fuente::NORMAL, color);
            if !item.atajo.is_empty() {
                let w = ancho_texto_con(item.atajo, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, r.right() as i32 - 10 - w, r.y + (ALTO_FILA - Fuente::PEQUENA.alto as i32) / 2, item.atajo, &Fuente::PEQUENA, p.texto_tenue);
            }
            if i != self.elegida && r.contains(self.raton) {
                p.resaltar(s, r, 6);
            }
        }
        if self.n > FILAS_LANZADOR {
            let lista = Rect::new(a.x, Self::rect_fila(a, 0).y, a.w, (FILAS_LANZADOR as i32 * ALTO_FILA) as u32);
            let alto = ((lista.h as u64 * FILAS_LANZADOR as u64 / self.n as u64) as u32).max(16);
            let y = lista.y + ((lista.h - alto) as u64 * self.desde as u64 / (self.n - FILAS_LANZADOR) as u64) as i32;
            s.fill_rect(Rect::new(a.right() as i32 - 6, y, 3, alto), mezclar(p.texto, p.vista, 70));
        }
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
        let mut l = Lanzador::nuevo();
        l.abrir(MENUS);
        assert_eq!(l.cantidad(), 6, "vacío: todas");
        for k in [34, 23, 20] {
            l.procesar(&Evento::TeclaPresionada(k), pantalla, &t, MENUS, &todo); // «git»
        }
        assert_eq!(l.cantidad(), 2);
        assert_eq!(l.orden(0), Some((2, 0)));
        l.procesar(&Evento::TeclaPresionada(codigo::ABAJO), pantalla, &t, MENUS, &todo);
        assert_eq!(l.procesar(&Evento::TeclaPresionada(codigo::ENTER), pantalla, &t, MENUS, &todo), Some(AccionLanzador::Ejecutar(53)));
        assert!(!l.abierto);
        // Lo deshabilitado no se ejecuta.
        l.abrir(MENUS);
        let sin_salir = |id: u16| id != 7;
        for k in [31, 30, 38] {
            l.procesar(&Evento::TeclaPresionada(k), pantalla, &t, MENUS, &sin_salir); // «sal»
        }
        assert_eq!(l.orden(0), Some((0, 1)));
        assert_eq!(l.procesar(&Evento::TeclaPresionada(codigo::ENTER), pantalla, &t, MENUS, &sin_salir), None);
        assert!(l.abierto);
        // Un clic en una fila la ejecuta; afuera, cierra.
        l.abrir(MENUS);
        let r = Lanzador::rect_fila(l.rect_en(pantalla), 2);
        assert_eq!(l.procesar(&Evento::MouseClick(Point2D::new(r.x + 5, r.y + 5)), pantalla, &t, MENUS, &todo), Some(AccionLanzador::Ejecutar(21)));
        l.abrir(MENUS);
        assert_eq!(l.procesar(&Evento::MouseClick(Point2D::new(2, 700)), pantalla, &t, MENUS, &todo), Some(AccionLanzador::Cerrar));
        // Se dibuja sin romper nada.
        let mut px = std::vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        l.abrir(MENUS);
        l.dibujar(&s, &Paleta::oscura(), pantalla, MENUS, &todo);
    }
}
