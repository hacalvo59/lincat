//! **Las pestañas** (los archivos abiertos de un editor): elegir con un clic, cerrar con su «×» o
//! con el botón del medio, reordenar arrastrando, el menú del botón derecho, y flechas `< >`
//! cuando no entran todas. Una pestaña con cambios sin guardar muestra un punto en vez de la «×».
//!
//! Hasta [`MAX_PESTANAS`], con títulos de hasta [`MAX_TITULO`] bytes; al tope, `agregar` lo dice.

use crate::UMBRAL_ARRASTRE;
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const MAX_PESTANAS: usize = 32;
pub const MAX_TITULO: usize = 64;
/// Alto de la barra de pestañas.
pub const ALTO_PESTANAS: i32 = 30;
const RELLENO: i32 = 10;
const LADO_CERRAR: i32 = 16;
const ANCHO_FLECHA: i32 = 22;
const ANCHO_MAX: i32 = 220;

#[derive(Copy, Clone)]
struct Pestana {
    titulo: [u8; MAX_TITULO],
    n: u8,
    modificada: bool,
    dato: u32,
}

const VACIA: Pestana = Pestana { titulo: [0; MAX_TITULO], n: 0, modificada: false, dato: 0 };

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionPestana {
    Elegir(usize),
    /// Pidió cerrarla (la app decide: por ejemplo, preguntar si guarda).
    Cerrar(usize),
    /// La arrastró del lugar `de` al lugar `a` (ya quedó movida).
    Mover { de: usize, a: usize },
    Menu { pestana: usize, punto: Point2D },
}

pub struct Pestanas {
    p: [Pestana; MAX_PESTANAS],
    n: usize,
    activa: usize,
    /// La primera que se ve.
    desde: usize,
    raton: Point2D,
    apretada: Option<(usize, Point2D)>,
    arrastrando: bool,
    pub fuente: Fuente,
}

impl Default for Pestanas {
    fn default() -> Self {
        Self::nuevas()
    }
}

impl Pestanas {
    pub const fn nuevas() -> Self {
        Self { p: [VACIA; MAX_PESTANAS], n: 0, activa: 0, desde: 0, raton: Point2D::new(i32::MIN, i32::MIN), apretada: None, arrastrando: false, fuente: Fuente::NORMAL }
    }

    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// La pestaña elegida (si hay alguna).
    pub const fn activa(&self) -> Option<usize> {
        if self.n == 0 { None } else { Some(self.activa) }
    }

    pub fn elegir(&mut self, i: usize) {
        if i < self.n {
            self.activa = i;
        }
    }

    /// Agrega una pestaña (queda elegida). `None` si ya hay [`MAX_PESTANAS`]. El título se corta en
    /// [`MAX_TITULO`] bytes (sin romper un carácter).
    pub fn agregar(&mut self, titulo: &str, dato: u32) -> Option<usize> {
        if self.n == MAX_PESTANAS {
            return None;
        }
        let i = self.n;
        self.p[i] = VACIA;
        self.p[i].dato = dato;
        self.n += 1;
        self.poner_titulo(i, titulo);
        self.activa = i;
        Some(i)
    }

    /// Saca la pestaña `i`; la elegida pasa a la de al lado.
    pub fn quitar(&mut self, i: usize) {
        if i >= self.n {
            return;
        }
        self.p.copy_within(i + 1..self.n, i);
        self.n -= 1;
        if self.activa > i || self.activa >= self.n {
            self.activa = self.activa.saturating_sub(1);
        }
        self.desde = self.desde.min(self.n.saturating_sub(1));
    }

    pub fn poner_titulo(&mut self, i: usize, titulo: &str) {
        if i >= self.n {
            return;
        }
        if titulo.len() <= MAX_TITULO {
            self.p[i].titulo[..titulo.len()].copy_from_slice(titulo.as_bytes());
            self.p[i].n = titulo.len() as u8;
            return;
        }
        // No entra: lo que entra y «…» al final, para que se vea que falta algo.
        const PUNTOS: &str = "…";
        let mut n = MAX_TITULO - PUNTOS.len();
        while !titulo.is_char_boundary(n) {
            n -= 1;
        }
        self.p[i].titulo[..n].copy_from_slice(&titulo.as_bytes()[..n]);
        self.p[i].titulo[n..n + PUNTOS.len()].copy_from_slice(PUNTOS.as_bytes());
        self.p[i].n = (n + PUNTOS.len()) as u8;
    }

    pub fn titulo(&self, i: usize) -> &str {
        if i >= self.n {
            return "";
        }
        core::str::from_utf8(&self.p[i].titulo[..self.p[i].n as usize]).unwrap_or("?")
    }

    pub fn marcar_modificada(&mut self, i: usize, si: bool) {
        if i < self.n {
            self.p[i].modificada = si;
        }
    }

    pub fn modificada(&self, i: usize) -> bool {
        i < self.n && self.p[i].modificada
    }

    /// El número de la app guardado en la pestaña `i`.
    pub fn dato(&self, i: usize) -> Option<u32> {
        (i < self.n).then(|| self.p[i].dato)
    }

    /// La pestaña que tiene el dato `d`.
    pub fn buscar_dato(&self, d: u32) -> Option<usize> {
        self.p[..self.n].iter().position(|x| x.dato == d)
    }

    // ── Lugares ──────────────────────────────────────────────────────

    fn ancho(&self, i: usize) -> i32 {
        let t = self.titulo(i);
        ((ancho_texto_con(t, &self.fuente) as i32) + 2 * RELLENO + LADO_CERRAR + 4).min(ANCHO_MAX)
    }

    fn sobran(&self, area: Rect) -> bool {
        (0..self.n).map(|i| self.ancho(i)).sum::<i32>() > area.w as i32
    }

    /// Recorre las pestañas que se ven: (índice, su recuadro).
    fn lugares(&self, area: Rect, mut f: impl FnMut(usize, Rect)) {
        let limite = area.x + area.w as i32 - if self.sobran(area) { 2 * ANCHO_FLECHA } else { 0 };
        let mut x = area.x;
        for i in self.desde..self.n {
            let w = self.ancho(i);
            if x + w > limite && i > self.desde {
                break;
            }
            f(i, Rect::new(x, area.y, w as u32, area.h));
            x += w;
        }
    }

    fn en(&self, p: Point2D, area: Rect) -> Option<(usize, Rect)> {
        let mut r = None;
        self.lugares(area, |i, rc| {
            if rc.contains(p) {
                r = Some((i, rc));
            }
        });
        r
    }

    fn cerrar_de(r: Rect) -> Rect {
        Rect::new(r.x + r.w as i32 - RELLENO / 2 - LADO_CERRAR, r.y + (r.h as i32 - LADO_CERRAR) / 2, LADO_CERRAR as u32, LADO_CERRAR as u32)
    }

    /// Que la elegida se vea.
    fn traer_activa(&mut self, area: Rect) {
        if self.activa < self.desde {
            self.desde = self.activa;
        }
        loop {
            let mut ve = false;
            self.lugares(area, |i, _| ve |= i == self.activa);
            if ve || self.desde >= self.activa {
                break;
            }
            self.desde += 1;
        }
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<AccionPestana>) {
        match *ev {
            Evento::MouseClick(p) if area.contains(p) => {
                if self.sobran(area) {
                    let xf = area.x + area.w as i32 - 2 * ANCHO_FLECHA;
                    if p.x >= xf {
                        if p.x < xf + ANCHO_FLECHA {
                            self.desde = self.desde.saturating_sub(1);
                        } else if self.desde + 1 < self.n {
                            self.desde += 1;
                        }
                        return (true, None);
                    }
                }
                let Some((i, r)) = self.en(p, area) else { return (false, None) };
                if Self::cerrar_de(r).contains(p) {
                    return (true, Some(AccionPestana::Cerrar(i)));
                }
                self.activa = i;
                self.apretada = Some((i, p));
                (true, Some(AccionPestana::Elegir(i)))
            }
            Evento::MouseMedio(p) => match self.en(p, area) {
                Some((i, _)) => (true, Some(AccionPestana::Cerrar(i))),
                None => (false, None),
            },
            Evento::MouseAuxClick(p) => match self.en(p, area) {
                Some((i, _)) => (true, Some(AccionPestana::Menu { pestana: i, punto: p })),
                None => (false, None),
            },
            Evento::MouseMove(p) => {
                let antes = self.raton;
                self.raton = p;
                if let Some((_, p0)) = self.apretada {
                    if (p.x - p0.x).abs() > UMBRAL_ARRASTRE {
                        self.arrastrando = true;
                    }
                }
                (area.contains(p) || area.contains(antes), None)
            }
            Evento::MouseSuelto(p) => {
                let a = self.apretada.take();
                let arrastraba = core::mem::take(&mut self.arrastrando);
                match (a, arrastraba, self.en(Point2D::new(p.x, area.y + 1), area)) {
                    (Some((de, _)), true, Some((a, _))) if a != de => {
                        let x = self.p[de];
                        if de < a {
                            self.p.copy_within(de + 1..=a, de);
                        } else {
                            self.p.copy_within(a..de, a + 1);
                        }
                        self.p[a] = x;
                        self.activa = a;
                        (true, Some(AccionPestana::Mover { de, a }))
                    }
                    _ => (arrastraba, None),
                }
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                self.desde = (self.desde as i64 - d as i64).clamp(0, self.n.saturating_sub(1) as i64) as usize;
                (true, None)
            }
            _ => (false, None),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.traer_activa(area);
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.cabecera_inactiva);
        let dy = (area.h as i32 - self.fuente.alto as i32) / 2;
        let raton = self.raton;
        let activa = self.activa;
        let fuente = self.fuente;
        let mut lista = [(0usize, Rect::new(0, 0, 0, 0)); MAX_PESTANAS];
        let mut n = 0;
        self.lugares(area, |i, r| {
            lista[n] = (i, r);
            n += 1;
        });
        for &(i, r) in &lista[..n] {
            let elegida = i == activa;
            s.fill_rect(r, if elegida { p.vista } else if r.contains(raton) { p.cabecera } else { p.cabecera_inactiva });
            if elegida {
                s.fill_rect(Rect::new(r.x, r.y, r.w, 2), p.acento);
            }
            s.fill_rect(Rect::new(r.x + r.w as i32 - 1, r.y + 6, 1, r.h.saturating_sub(12)), p.borde());
            let sub = s.con_recorte(Rect::new(r.x, r.y, (r.w as i32 - LADO_CERRAR - RELLENO / 2) as u32, r.h));
            let color = if elegida { p.texto } else { p.texto_tenue };
            dibujar_texto_con(&sub, r.x + RELLENO, r.y + dy, self.titulo(i), &fuente, color);
            let c = Self::cerrar_de(r);
            if self.p[i].modificada && !r.contains(raton) {
                s.fill_circle(c.x + LADO_CERRAR / 2, c.y + LADO_CERRAR / 2, 4, color);
            } else if elegida || r.contains(raton) {
                if c.contains(raton) {
                    s.fill_rounded_rect(c, 3, mezclar(p.texto, p.vista, 40));
                }
                Icono::Cerrar.dibujar(s, c.x, c.y, LADO_CERRAR as u32, color);
            }
        }
        if self.sobran(area) {
            let xf = area.x + area.w as i32 - 2 * ANCHO_FLECHA;
            s.fill_rect(Rect::new(xf, area.y, 2 * ANCHO_FLECHA as u32, area.h), p.cabecera_inactiva);
            let lado = 16;
            let y = area.y + (area.h as i32 - lado) / 2;
            Icono::Atras.dibujar(s, xf + (ANCHO_FLECHA - lado) / 2, y, lado as u32, p.texto);
            Icono::Adelante.dibujar(s, xf + ANCHO_FLECHA + (ANCHO_FLECHA - lado) / 2, y, lado as u32, p.texto);
        }
        s.fill_rect(Rect::new(area.x, area.y + area.h as i32 - 1, area.w, 1), p.borde());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn area() -> Rect {
        Rect::new(0, 0, 600, ALTO_PESTANAS as u32)
    }

    /// El recuadro de la pestaña `i` (si se ve).
    fn lugar(t: &Pestanas, i: usize) -> Rect {
        let mut r = None;
        t.lugares(area(), |j, rc| {
            if j == i {
                r = Some(rc);
            }
        });
        r.unwrap()
    }

    #[test]
    fn agregar_elegir_cerrar() {
        let mut t = Pestanas::nuevas();
        assert_eq!(t.activa(), None);
        t.agregar("main.rs", 10).unwrap();
        t.agregar("lib.rs", 11).unwrap();
        t.agregar("Cargo.toml", 12).unwrap();
        assert_eq!(t.activa(), Some(2));
        // Clic en «main.rs».
        let r = lugar(&t, 0);
        let p = Point2D::new(r.x + 12, 10);
        assert_eq!(t.procesar(&Evento::MouseClick(p), area()).1, Some(AccionPestana::Elegir(0)));
        t.procesar(&Evento::MouseSuelto(p), area());
        // Clic en su «×».
        let c = Pestanas::cerrar_de(lugar(&t, 1));
        let pc = Point2D::new(c.x + 4, c.y + 4);
        assert_eq!(t.procesar(&Evento::MouseClick(pc), area()).1, Some(AccionPestana::Cerrar(1)));
        // Botón del medio también.
        assert_eq!(t.procesar(&Evento::MouseMedio(p), area()).1, Some(AccionPestana::Cerrar(0)));
        t.quitar(1);
        assert_eq!((t.titulo(1), t.dato(1)), ("Cargo.toml", Some(12)));
        assert_eq!(t.buscar_dato(12), Some(1));
        t.marcar_modificada(0, true);
        assert!(t.modificada(0));
        // Tope.
        for k in 0..MAX_PESTANAS {
            let r = t.agregar("x", k as u32);
            assert_eq!(r.is_some(), k < MAX_PESTANAS - 2);
        }
        // Un título largo se corta sin romper caracteres y con «…» al final: 30 «ñ» (60 bytes)
        // y los 3 bytes de «…» entran en 64.
        let mut u = Pestanas::nuevas();
        u.agregar(&"ñ".repeat(40), 0);
        assert_eq!(u.titulo(0), std::format!("{}…", "ñ".repeat(30)));
    }

    #[test]
    fn arrastrar_reordena_y_flechas() {
        let mut t = Pestanas::nuevas();
        for (k, n) in ["uno", "dos", "tres"].iter().enumerate() {
            t.agregar(n, k as u32);
        }
        let (a, c) = (lugar(&t, 0), lugar(&t, 2));
        t.procesar(&Evento::MouseClick(Point2D::new(a.x + 5, 10)), area());
        t.procesar(&Evento::MouseMove(Point2D::new(c.x + 10, 10)), area());
        let r = t.procesar(&Evento::MouseSuelto(Point2D::new(c.x + 10, 10)), area()).1;
        assert_eq!(r, Some(AccionPestana::Mover { de: 0, a: 2 }));
        assert_eq!((t.titulo(0), t.titulo(1), t.titulo(2)), ("dos", "tres", "uno"));
        assert_eq!((t.activa(), t.dato(2)), (Some(2), Some(0)));
        // Muchas: no entran, aparecen las flechas y la elegida siempre se ve.
        let mut m = Pestanas::nuevas();
        for k in 0..20 {
            m.agregar("archivo_largo.rs", k);
        }
        assert!(m.sobran(area()));
        let (w, h) = (600u32, 40u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        m.dibujar(&s, &Paleta::oscura(), area());
        let mut ve = false;
        m.lugares(area(), |i, _| ve |= i == 19);
        assert!(ve);
        // La flecha izquierda corre una.
        let antes = m.desde;
        m.procesar(&Evento::MouseClick(Point2D::new(600 - 2 * ANCHO_FLECHA + 5, 10)), area());
        assert_eq!(m.desde, antes - 1);
    }

    #[test]
    fn un_titulo_largo_se_corta_con_puntos() {
        let mut p = Pestanas::nuevas();
        let largo = "un_nombre_de_archivo_muy_largo_que_no_entra_en_la_pestana_ñandú.rs";
        assert!(largo.len() > MAX_TITULO);
        let i = p.agregar(largo, 0).unwrap();
        let t = p.titulo(i);
        assert!(t.len() <= MAX_TITULO && t.ends_with('…'), "se ve que falta algo: {t}");
        assert!(largo.starts_with(t.trim_end_matches('…')));
        p.poner_titulo(i, "corto.rs");
        assert_eq!(p.titulo(i), "corto.rs");
    }
}
