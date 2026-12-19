//! Barra de menú con menús desplegables.
//!
//! Los menús son tablas estáticas (`&'static [ItemMenu]`): sin alloc. Cada ítem
//! tiene un id que la barra devuelve al elegirlo. Los ítems se habilitan o no
//! en tiempo de ejecución (`fijar_habilitado`).
//!
//! Dibujo en dos pasadas: `dibujar` (la barra) y, AL FINAL del frame,
//! `dibujar_desplegable` (el menú abierto queda encima de todo).

use rustgraph_teclado::codigo;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// La caja flotante de los menús (sombra, fondo y borde): la usan también otras cajas que se
/// abren encima (la del borde, la del lanzador…), para que todo se vea igual.
pub fn pintar_caja(s: &Surface, p: &Paleta, d: Rect) {
    pintar_caja_por_capas(s, p, d, true, true, true);
}

/// La misma caja, capa por capa: la sombra, el fondo y el borde solo si su capa está encendida
/// (así un widget con la capa Sombra apagada, como en el tema de CNC, no la pinta). Con las tres
/// encendidas es igual a [`pintar_caja`], píxel por píxel.
pub fn pintar_caja_por_capas(s: &Surface, p: &Paleta, d: Rect, sombra: bool, fondo: bool, borde: bool) {
    let negro = Rgb::new(0, 0, 0);
    let color_fondo = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 14) } else { p.vista };
    let mut caja = Estilo::vacio();
    if sombra {
        caja = caja.con(Capa::Sombra { dx: 0, dy: 3, blur: 12, spread: 0, color: negro, alpha: if p.oscura { 150 } else { 70 } }, NORMAL);
    }
    if fondo {
        caja = caja.con(Capa::Relleno(Pintura::Solido(color_fondo)), NORMAL);
    }
    if borde {
        caja = caja.con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
    }
    s.pintar_estilo(d, 10, &caja, NORMAL);
}

/// Alto de cada opción de una caja (menú o caja del borde) y su margen.
pub const ALTO_OPCION: i32 = ALTO_ITEM;
pub const MARGEN_OPCION: i32 = PAD;

/// Alto de la barra.
pub const ALTO_BARRA: u32 = 44;
/// Alto de cada ítem del desplegable.
const ALTO_ITEM: i32 = 30;
const PAD: i32 = 12;
/// Ids de ítem válidos: 0..MAX_ID.
pub const MAX_ID: u16 = 256;

/// Un ítem del menú.
#[derive(Copy, Clone, Debug)]
pub struct ItemMenu {
    pub texto: &'static str,
    /// Atajo que se muestra a la derecha ("Ctrl+S"). Solo informativo.
    pub atajo: &'static str,
    pub id: u16,
    /// Línea divisoria antes de este ítem.
    pub separador: bool,
}

impl ItemMenu {
    /// Un ítem con su número. El número va de 0 a [`MAX_ID`] − 1: en una constante, otro no
    /// compila (la barra guarda un bit por número).
    pub const fn nuevo(texto: &'static str, atajo: &'static str, id: u16) -> Self {
        assert!(id < MAX_ID, "el número de un ítem de menú va de 0 a 255 (MAX_ID)");
        Self { texto, atajo, id, separador: false }
    }
    pub const fn con_separador(mut self) -> Self {
        self.separador = true;
        self
    }
}

/// Un menú de la barra.
#[derive(Copy, Clone, Debug)]
pub struct Menu {
    pub titulo: &'static str,
    pub items: &'static [ItemMenu],
}

/// Barra de menú.
pub struct BarraMenu {
    menus: &'static [Menu],
    abierto: Option<usize>,
    /// Ítem resaltado del menú abierto.
    marcado: Option<usize>,
    deshabilitados: [u64; (MAX_ID / 64) as usize],
    area: Rect,
    raton: Point2D,
}

impl BarraMenu {
    pub const fn nueva(menus: &'static [Menu]) -> Self {
        Self { menus, abierto: None, marcado: None, deshabilitados: [0; 4], area: Rect::new(0, 0, 0, 0), raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    pub const fn esta_abierto(&self) -> bool {
        self.abierto.is_some()
    }

    /// Habilita o apaga el ítem `id`. `false` si ningún menú de la barra tiene ese ítem (no
    /// cambia nada).
    #[must_use = "devuelve false si la barra no tiene ese ítem"]
    pub fn fijar_habilitado(&mut self, id: u16, si: bool) -> bool {
        if id >= MAX_ID || !self.menus.iter().any(|m| m.items.iter().any(|it| it.id == id)) {
            return false;
        }
        let (i, b) = ((id / 64) as usize, 1u64 << (id % 64));
        if si { self.deshabilitados[i] &= !b } else { self.deshabilitados[i] |= b }
        true
    }

    pub fn habilitado(&self, id: u16) -> bool {
        id >= MAX_ID || self.deshabilitados[(id / 64) as usize] & (1 << (id % 64)) == 0
    }

    fn rect_titulo(&self, i: usize) -> Rect {
        let mut x = self.area.x + 4;
        for (k, m) in self.menus.iter().enumerate() {
            let w = ancho_texto_con(m.titulo, &Fuente::NORMAL) as i32 + 2 * PAD;
            if k == i {
                return Rect::new(x, self.area.y + 3, w as u32, ALTO_BARRA - 6);
            }
            x += w;
        }
        Rect::new(0, 0, 0, 0)
    }

    /// Caja del desplegable abierto.
    pub fn rect_desplegable(&self) -> Option<Rect> {
        let i = self.abierto?;
        let m = &self.menus[i];
        let t = self.rect_titulo(i);
        let ancho = m.items.iter().map(|it| {
            let atajo = if it.atajo.is_empty() { 0 } else { ancho_texto_con(it.atajo, &Fuente::PEQUENA) as i32 + 3 * PAD };
            ancho_texto_con(it.texto, &Fuente::NORMAL) as i32 + atajo
        }).max().unwrap_or(0) + 2 * PAD + 8;
        let seps = m.items.iter().filter(|it| it.separador).count() as i32;
        let alto = m.items.len() as i32 * ALTO_ITEM + seps * 9 + 12;
        Some(Rect::new(t.x, self.area.y + ALTO_BARRA as i32, ancho.max(180) as u32, alto as u32))
    }

    fn rect_item(&self, k: usize) -> Rect {
        let Some(d) = self.rect_desplegable() else { return Rect::new(0, 0, 0, 0) };
        let m = &self.menus[self.abierto.unwrap_or(0)];
        let mut y = d.y + 6;
        for (j, it) in m.items.iter().enumerate() {
            if it.separador {
                y += 9;
            }
            if j == k {
                return Rect::new(d.x + 6, y, d.w - 12, ALTO_ITEM as u32);
            }
            y += ALTO_ITEM;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn item_en(&self, p: Point2D) -> Option<usize> {
        let m = &self.menus[self.abierto?];
        (0..m.items.len()).find(|&k| self.rect_item(k).contains(p))
    }

    fn mover_marca(&mut self, d: i32) {
        let Some(i) = self.abierto else { return };
        let items = self.menus[i].items;
        let n = items.len() as i32;
        let mut k = self.marcado.map_or(if d > 0 { -1 } else { n }, |k| k as i32);
        for _ in 0..n {
            k = (k + d).rem_euclid(n);
            if self.habilitado(items[k as usize].id) {
                self.marcado = Some(k as usize);
                return;
            }
        }
    }

    /// Procesa un evento. Devuelve `(redibujar, id elegido)`. Mientras hay un
    /// menú abierto, la barra se queda con el ratón y el teclado (el llamante
    /// no debe pasarle esos eventos a otros componentes).
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<u16>) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_BARRA);
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                if self.abierto.is_some() {
                    // Pasar de un título a otro con el menú abierto lo cambia.
                    if let Some(i) = (0..self.menus.len()).find(|&i| self.rect_titulo(i).contains(p)) {
                        if self.abierto != Some(i) {
                            self.abierto = Some(i);
                            self.marcado = None;
                            return (true, None);
                        }
                    }
                    let k = self.item_en(p).filter(|&k| self.habilitado(self.menus[self.abierto.unwrap_or(0)].items[k].id));
                    if k != self.marcado {
                        self.marcado = k;
                        return (true, None);
                    }
                }
                (false, None)
            }
            Evento::MouseClick(p) => {
                if let Some(i) = (0..self.menus.len()).find(|&i| self.rect_titulo(i).contains(p)) {
                    self.abierto = if self.abierto == Some(i) { None } else { Some(i) };
                    self.marcado = None;
                    return (true, None);
                }
                if self.abierto.is_some() {
                    let elegido = self.item_en(p).and_then(|k| {
                        let id = self.menus[self.abierto.unwrap_or(0)].items[k].id;
                        self.habilitado(id).then_some(id)
                    });
                    let dentro = self.rect_desplegable().is_some_and(|d| d.contains(p));
                    if elegido.is_some() || !dentro {
                        self.abierto = None;
                        self.marcado = None;
                    }
                    return (true, elegido);
                }
                (false, None)
            }
            Evento::TeclaPresionada(k) if self.abierto.is_some() => match k {
                codigo::ESC => {
                    self.abierto = None;
                    (true, None)
                }
                codigo::ABAJO => {
                    self.mover_marca(1);
                    (true, None)
                }
                codigo::ARRIBA => {
                    self.mover_marca(-1);
                    (true, None)
                }
                codigo::IZQUIERDA | codigo::DERECHA => {
                    let n = self.menus.len();
                    let i = self.abierto.unwrap_or(0);
                    self.abierto = Some(if k == codigo::DERECHA { (i + 1) % n } else { (i + n - 1) % n });
                    self.marcado = None;
                    (true, None)
                }
                codigo::ENTER | codigo::KP_ENTER => {
                    let id = self.marcado.map(|k| self.menus[self.abierto.unwrap_or(0)].items[k].id);
                    self.abierto = None;
                    self.marcado = None;
                    (true, id)
                }
                _ => (false, None),
            },
            _ => (false, None),
        }
    }

    /// Dibuja la barra (sin el desplegable).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = Rect::new(area.x, area.y, area.w, ALTO_BARRA);
        let barra = self.area;
        if barra.intersect(&s.bounds()).is_none() {
            return;
        }
        s.fill_rect(barra, p.cabecera);
        s.fill_rect(Rect::new(barra.x, barra.bottom() as i32 - 1, barra.w, 1), p.borde());
        for (i, m) in self.menus.iter().enumerate() {
            let r = self.rect_titulo(i);
            let activo = self.abierto == Some(i) || (self.abierto.is_none() && r.contains(self.raton));
            let ty = r.y + (r.h as i32 - Fuente::NORMAL.alto as i32) / 2;
            dibujar_texto_con(s, r.x + PAD, ty, m.titulo, &Fuente::NORMAL, p.texto);
            // El resaltado va encima del texto (matriz «Resaltado», z 3): se ve a través.
            if activo {
                p.resaltar(s, r, 6);
            }
        }
    }

    /// Dibuja el menú abierto. Llamar al final, encima de todo lo demás.
    pub fn dibujar_desplegable(&self, s: &Surface, p: &Paleta) {
        let Some(d) = self.rect_desplegable() else { return };
        let Some(i) = self.abierto else { return };
        pintar_caja(s, p, d);
        for (k, it) in self.menus[i].items.iter().enumerate() {
            let r = self.rect_item(k);
            if it.separador {
                s.fill_rect(Rect::new(d.x + 6, r.y - 5, d.w - 12, 1), p.borde());
            }
            let hab = self.habilitado(it.id);
            let color = if hab { p.texto } else { p.texto_tenue };
            let ty = r.y + (ALTO_ITEM - Fuente::NORMAL.alto as i32) / 2;
            dibujar_texto_con(s, r.x + PAD - 4, ty, it.texto, &Fuente::NORMAL, color);
            if !it.atajo.is_empty() {
                let w = ancho_texto_con(it.atajo, &Fuente::PEQUENA) as i32;
                let ya = r.y + (ALTO_ITEM - Fuente::PEQUENA.alto as i32) / 2;
                dibujar_texto_con(s, r.right() as i32 - PAD - w, ya, it.atajo, &Fuente::PEQUENA, p.texto_tenue);
            }
            if self.marcado == Some(k) && hab {
                p.resaltar(s, r, 6);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCHIVO: &[ItemMenu] = &[
        ItemMenu::nuevo("Abrir…", "Ctrl+O", 1),
        ItemMenu::nuevo("Guardar", "Ctrl+S", 2),
        ItemMenu::nuevo("Salir", "", 3).con_separador(),
    ];
    const VER: &[ItemMenu] = &[ItemMenu::nuevo("Simulación", "", 10)];
    const MENUS: &[Menu] = &[Menu { titulo: "Archivo", items: ARCHIVO }, Menu { titulo: "Ver", items: VER }];

    fn area() -> Rect {
        Rect::new(0, 0, 800, ALTO_BARRA)
    }

    #[test]
    fn abrir_y_elegir_con_raton() {
        let mut b = BarraMenu::nueva(MENUS);
        let t = b.rect_titulo(0);
        let (_, id) = b.procesar(&Evento::MouseClick(t.centro()), area());
        assert_eq!(id, None);
        assert!(b.esta_abierto());
        let guardar = b.rect_item(1).centro();
        b.procesar(&Evento::MouseMove(guardar), area());
        let (_, id) = b.procesar(&Evento::MouseClick(guardar), area());
        assert_eq!(id, Some(2));
        assert!(!b.esta_abierto());
    }

    #[test]
    fn deshabilitado_no_se_elige_y_clic_afuera_cierra() {
        let mut b = BarraMenu::nueva(MENUS);
        assert!(b.fijar_habilitado(2, false));
        b.procesar(&Evento::MouseClick(b.rect_titulo(0).centro()), area());
        let (_, id) = b.procesar(&Evento::MouseClick(b.rect_item(1).centro()), area());
        assert_eq!(id, None);
        assert!(b.esta_abierto(), "clic en ítem deshabilitado: el menú sigue abierto");
        b.procesar(&Evento::MouseClick(Point2D::new(700, 500)), area());
        assert!(!b.esta_abierto());
    }

    #[test]
    fn teclado_salta_deshabilitados() {
        let mut b = BarraMenu::nueva(MENUS);
        assert!(b.fijar_habilitado(2, false));
        b.procesar(&Evento::MouseClick(b.rect_titulo(0).centro()), area());
        b.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        b.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        let (_, id) = b.procesar(&Evento::TeclaPresionada(codigo::ENTER), area());
        assert_eq!(id, Some(3), "Abrir → (Guardar deshabilitado) → Salir");
        b.procesar(&Evento::MouseClick(b.rect_titulo(0).centro()), area());
        b.procesar(&Evento::TeclaPresionada(codigo::DERECHA), area());
        b.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        assert_eq!(b.procesar(&Evento::TeclaPresionada(codigo::ENTER), area()).1, Some(10));
    }

    #[test]
    fn un_item_que_no_esta_lo_dice() {
        static I: [ItemMenu; 1] = [ItemMenu::nuevo("Nuevo", "", 7)];
        static M: [Menu; 1] = [Menu { titulo: "Archivo", items: &I }];
        let mut b = BarraMenu::nueva(&M);
        assert!(!b.fijar_habilitado(8, false));
        assert!(b.habilitado(8));
        assert!(b.fijar_habilitado(7, false));
        assert!(!b.habilitado(7));
    }
}
