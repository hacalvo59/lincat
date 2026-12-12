//! Paneles de herramientas: acoplados en la franja de debajo de la cinta
//! (centrados; si no entran todos, dos flechitas al final muestran los que
//! quedan afuera) o flotando donde los deje el ratón (se agarran de la izquierda).
//!
//! Cada panel guarda solo su lugar (la «capa 0»: acoplado en tal orden o
//! flotando en tal punto). Lo que muestra lo carga la app cada vez según en qué
//! parte del trabajo se esté y lo elegido, así que moverlo no toca el
//! contenido. Sin memoria dinámica: una tabla fija de paneles con un tope de
//! botones cada uno.

use crate::cinta::{caja_flotante, dibujar_ayuda_en, Comando};
use crate::config::TextoFijo;
use crate::iconos::{self as ic, Ico};
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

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

/// Lo que puede estar bajo el ratón.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Bajo {
    Boton(usize, usize),
    /// Flechita: `false` la de la izquierda (anteriores), `true` la otra.
    Flecha(bool),
}

pub struct Paneles {
    paneles: [Panel; N_PANELES],
    franja: Rect,
    pantalla: Rect,
    arrastre: Option<Arrastre>,
    hover: Option<Bajo>,
    presionado: Option<Bajo>,
    /// Primer acoplado que se muestra cuando no entran todos.
    primero: usize,
    /// Las flechitas (solo si no entran todos) y si hay algo para cada lado.
    flechas: Option<(Rect, Rect)>,
    hay_antes: bool,
    hay_despues: bool,
    /// Algún panel cambió de lugar (la app lo guarda y lo baja).
    pub movido: bool,
}

impl Paneles {
    pub const fn nuevos() -> Self {
        const P: Panel = Panel { lugar: Lugar::Acoplado(0), aplica: false, oculto: false, vacio: "", raya_pendiente: false, botones: [BOTON_VACIO; MAX_BOTONES], n: 0, rect: Rect { x: 0, y: 0, w: 0, h: 0 } };
        let mut paneles = [P; N_PANELES];
        let mut i = 0;
        while i < N_PANELES {
            paneles[i].lugar = Lugar::Acoplado(i as u8);
            i += 1;
        }
        Self {
            paneles,
            franja: Rect { x: 0, y: 0, w: 0, h: 0 },
            pantalla: Rect { x: 0, y: 0, w: 0, h: 0 },
            arrastre: None,
            hover: None,
            presionado: None,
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

    fn bajo(&self, p: Point2D) -> Option<Bajo> {
        if let Some(i) = self.panel_en(p) {
            return (0..self.paneles[i].n).find(|&k| self.rect_boton(i, k).contains(p)).map(|k| Bajo::Boton(i, k));
        }
        let (izq, der) = self.flechas?;
        if izq.contains(p) {
            Some(Bajo::Flecha(false))
        } else if der.contains(p) {
            Some(Bajo::Flecha(true))
        } else {
            None
        }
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

    // ── Eventos ──────────────────────────────────────────────────────

    /// `(redibujar, comando, usado)`. Un clic en un panel (aunque no en un
    /// botón) es del panel; el movimiento solo se lo queda si se arrastra.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<Comando>, bool) {
        match *ev {
            Evento::MouseMove(p) => {
                if let Some(a) = self.arrastre.as_mut() {
                    a.raton = p;
                    self.ubicar(self.franja, self.pantalla);
                    return (true, None, true);
                }
                let h = self.bajo(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None, false)
            }
            Evento::MouseClick(p) => {
                if let Some(i) = self.panel_en(p) {
                    if self.rect_agarre(i).contains(p) {
                        let r = self.paneles[i].rect;
                        self.arrastre = Some(Arrastre { i, dx: p.x - r.x, dy: p.y - r.y, raton: p });
                        self.hover = None;
                        return (true, None, true);
                    }
                    self.presionado = self.bajo(p);
                    return (self.presionado.is_some(), None, true);
                }
                match self.bajo(p) {
                    Some(f @ Bajo::Flecha(_)) => {
                        self.presionado = Some(f);
                        (true, None, true)
                    }
                    _ => (false, None, false),
                }
            }
            Evento::MouseSuelto(p) => {
                if let Some(a) = self.arrastre.take() {
                    self.soltar(a, p);
                    self.ubicar(self.franja, self.pantalla);
                    return (true, None, true);
                }
                let Some(antes) = self.presionado.take() else { return (false, None, false) };
                if self.bajo(p) != Some(antes) {
                    return (true, None, true);
                }
                match antes {
                    Bajo::Boton(i, k) => (true, Some(self.paneles[i].botones[k].cmd), true),
                    Bajo::Flecha(siguientes) => {
                        if siguientes && self.hay_despues {
                            self.primero += 1;
                        } else if !siguientes && self.hay_antes {
                            self.primero -= 1;
                        }
                        self.ubicar(self.franja, self.pantalla);
                        (true, None, true)
                    }
                }
            }
            _ => (false, None, false),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// La franja, sus flechitas y los paneles acoplados.
    pub fn dibujar_franja(&self, s: &Surface, p: &Paleta) {
        if self.franja.h == 0 {
            return;
        }
        s.fill_rect(self.franja, p.fondo);
        s.fill_rect(Rect::new(self.franja.x, self.franja.bottom() as i32 - 1, self.franja.w, 1), p.borde());
        for i in 0..N_PANELES {
            if matches!(self.paneles[i].lugar, Lugar::Acoplado(_)) && !self.arrastre.is_some_and(|a| a.i == i) && self.visible_i(i) {
                self.dibujar_panel(s, p, i);
            }
        }
        if let Some((izq, der)) = self.flechas {
            for (r, siguientes, hay) in [(izq, false, self.hay_antes), (der, true, self.hay_despues)] {
                if hay && self.presionado == Some(Bajo::Flecha(siguientes)) {
                    s.fill_rounded_rect(r, 5, p.control_presionado());
                } else if hay && self.hover == Some(Bajo::Flecha(siguientes)) {
                    s.fill_rounded_rect(r, 5, p.control_hover());
                }
                // Encendida si hay paneles escondidos de ese lado; apagada si no.
                let color = if hay { p.acento } else { mezclar(p.texto, p.fondo, 60) };
                triangulo(s, r.centro(), siguientes, color);
            }
        }
    }

    /// Los flotantes y el que se arrastra (encima de la vista).
    pub fn dibujar_flotantes(&self, s: &Surface, p: &Paleta) {
        if let Some(a) = self.arrastre {
            // Dónde caería si se suelta acá.
            if self.franja.contains(a.raton) {
                s.stroke_rounded_rect(self.franja, 6, 2, p.acento);
            }
        }
        for i in 0..N_PANELES {
            let arrastrado = self.arrastre.is_some_and(|a| a.i == i);
            if (matches!(self.paneles[i].lugar, Lugar::Flotante(_)) || arrastrado) && self.visible_i(i) {
                caja_flotante(s, self.paneles[i].rect, 8, p);
                self.dibujar_panel(s, p, i);
            }
        }
    }

    fn dibujar_panel(&self, s: &Surface, p: &Paleta, i: usize) {
        let panel = &self.paneles[i];
        let r = panel.rect;
        if matches!(panel.lugar, Lugar::Acoplado(_)) && !self.arrastre.is_some_and(|a| a.i == i) {
            s.fill_rounded_rect(r, 6, p.cabecera);
            s.stroke_rounded_rect(r, 6, 1, p.borde());
        }
        // Agarradera: dos columnas de puntos.
        let tenue = mezclar(p.texto, p.fondo, 110);
        for f in 0..4 {
            for c in 0..2 {
                s.fill_rect(Rect::new(r.x + 4 + c * 4, r.centro().y - 7 + f * 4, 2, 2), tenue);
            }
        }
        let sv = s.con_recorte(r);
        dibujar_texto_con(&sv, r.x + AGARRE + 6, r.centro().y - 8, TITULOS[i], &Fuente::PEQUENA, p.texto_tenue);
        if panel.n == 0 {
            dibujar_texto_con(&sv, r.x + Self::ancho_cabeza(i), r.centro().y - 8, panel.vacio, &Fuente::PEQUENA, mezclar(p.texto, p.fondo, 130));
            return;
        }
        for (k, b) in panel.botones[..panel.n].iter().enumerate() {
            let rb = self.rect_boton(i, k);
            if b.raya {
                sv.fill_rect(Rect::new(rb.x - SEPARACION / 2 - 1, rb.y + 4, 1, rb.h.saturating_sub(8)), p.borde());
            }
            let sobre = self.hover == Some(Bajo::Boton(i, k));
            let fondo = if self.presionado == Some(Bajo::Boton(i, k)) {
                Some(p.control_presionado())
            } else if sobre && b.clase == Clase::Puesta {
                Some(mezclar(p.destructivo, p.fondo, 110))
            } else if sobre {
                Some(p.control_hover())
            } else if b.clase != Clase::Normal {
                Some(mezclar(p.acento, p.fondo, if b.clase == Clase::Encendido { 90 } else { 70 }))
            } else {
                None
            };
            if let Some(f) = fondo {
                sv.fill_rounded_rect(rb, 6, f);
            }
            b.icono.dibujar(&sv, rb.centro().x, rb.centro().y, (LADO - 10) as u32, p.texto, p.acento);
        }
    }

    /// Ayuda del botón o la flechita bajo el ratón (al final: queda encima de todo).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        if self.presionado.is_some() || self.arrastre.is_some() {
            return;
        }
        match self.hover {
            Some(Bajo::Boton(i, k)) if self.visible_i(i) && k < self.paneles[i].n => {
                dibujar_ayuda_en(s, p, self.rect_boton(i, k), self.paneles[i].botones[k].ayuda.como_str());
            }
            Some(Bajo::Flecha(siguientes)) => {
                let (r, texto) = match (self.flechas, siguientes) {
                    (Some((_, d)), true) => (d, if self.hay_despues { "Más paneles a la derecha" } else { "No hay más paneles a la derecha" }),
                    (Some((i, _)), false) => (i, if self.hay_antes { "Más paneles a la izquierda" } else { "No hay más paneles a la izquierda" }),
                    (None, _) => return,
                };
                dibujar_ayuda_en(s, p, r, texto);
            }
            _ => {}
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

/// Flechita rellena de 5 px apuntando a la izquierda o a la derecha.
fn triangulo(s: &Surface, c: Point2D, derecha: bool, color: Rgb) {
    for k in 0..5 {
        let x = if derecha { c.x - 2 + k } else { c.x + 2 - k };
        let alto = (5 - k) * 2 - 1;
        s.fill_rect(Rect::new(x, c.y - alto / 2, 1, alto as u32), color);
    }
}
