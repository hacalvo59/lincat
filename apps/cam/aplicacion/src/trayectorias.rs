//! Panel Trayectorias: la barra de botones y
//! el árbol del grupo de máquina, con sus grupos y operaciones.
//!
//! ```text
//!  [✓✓][✓✗][↻][↻✗][~][▣][G1][👁][↑][↓][▶][⤒][⤓][⧉][🗑]
//!  ▣ Grupo de máquina-1
//!     ⚙ Propiedades - Fresadora
//!        Archivos · Herramientas · Stock
//!     ▭ Grupo de trayectorias-1
//!        ✓ 1 - Vaciado - [Cero: Arriba] - [Plano herr.: Arriba] - Rebaje prof. 6
//!        ✗ 2 - Contorno exterior - …                     (sucia)
//!     ▶──────────────  (flecha de inserción)
//! ```
//!
//! El panel no guarda operaciones: las lee del gestor. Solo guarda lo elegido,
//! el paso y el desplazamiento; lo que se pide vuelve como una `AccionTray`.

use crate::cinta::dibujar_ayuda_en;
use crate::config::TextoFijo;
use crate::dialogo_operacion::Pagina;
use rustgraph_interfaz::{solo_lineas, LineasFijas};
use rustgraph_logica::Relaciones;
use componentes::teclado::{codigo, Teclado};
use crate::gestor::{GrupoMaquina, MAX_OPS};
use crate::iconos::{self as ic, Ico};
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, Fuente};

const LADO_BOTON: i32 = 26;
const ALTO_FILA: i32 = 22;
const SANGRIA: i32 = 16;

/// Lo que el panel le pide a la app.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionTray {
    /// Regenerar las elegidas (o todas si no hay ninguna) / solo las sucias.
    Regenerar { solo_sucias: bool },
    Backplot,
    Verificar,
    Post,
    AlternarVisibles,
    FlechaArriba,
    FlechaAbajo,
    FlechaAqui,
    Subir,
    Bajar,
    CopiarDespues,
    Borrar,
    /// Que las elegidas entren o no al programa (Toggle posting).
    AlternarActivas,
    /// Bloquear o desbloquear las elegidas.
    AlternarBloqueadas,
    /// Grupo de trayectorias nuevo.
    GrupoNuevo,
    /// Propiedades del grupo de máquina: 0 archivos, 1 herramientas, 2 stock.
    Propiedades(u8),
    /// Abrir el diálogo de la operación en una página.
    Editar(u8, Pagina),
    /// Nombre nuevo del grupo de trayectorias.
    Renombrar(u8, TextoFijo<32>),
}

/// Los botones de la barra: (ícono, ayuda, qué hacen). `None` = lo resuelve el panel.
const BOTONES: [(Ico, &str, Option<AccionTray>); 18] = [
    (ic::ELEGIR_TODAS, "Elegir todas las operaciones", None),
    (ic::ELEGIR_SUCIAS, "Elegir las operaciones sucias", None),
    (ic::REGENERAR, "Regenerar las elegidas (o todas)", Some(AccionTray::Regenerar { solo_sucias: false })),
    (ic::REGENERAR_SUCIAS, "Regenerar las sucias", Some(AccionTray::Regenerar { solo_sucias: true })),
    (ic::BACKPLOT, "Backplot: ver el recorrido de las elegidas", Some(AccionTray::Backplot)),
    (ic::VERIFICAR, "Verify: simular con material las elegidas", Some(AccionTray::Verificar)),
    (ic::POST, "Post: el G-code de las elegidas", Some(AccionTray::Post)),
    (ic::VER_TRAYECTORIAS, "Mostrar u ocultar las trayectorias de las elegidas (Alt+T)", Some(AccionTray::AlternarVisibles)),
    (ic::FLECHA_ARRIBA, "Flecha de inserción: un lugar arriba", Some(AccionTray::FlechaArriba)),
    (ic::FLECHA_ABAJO, "Flecha de inserción: un lugar abajo", Some(AccionTray::FlechaAbajo)),
    (ic::FLECHA_AQUI, "Flecha de inserción: después de lo elegido", Some(AccionTray::FlechaAqui)),
    (ic::SUBIR, "Subir la operación elegida", Some(AccionTray::Subir)),
    (ic::BAJAR, "Bajar la operación elegida", Some(AccionTray::Bajar)),
    (ic::COPIAR, "Copiar la operación elegida después", Some(AccionTray::CopiarDespues)),
    (ic::BORRAR, "Borrar las elegidas", Some(AccionTray::Borrar)),
    (ic::CANCELAR, "Que las elegidas entren o no al programa", Some(AccionTray::AlternarActivas)),
    (ic::FIJAR, "Bloquear o desbloquear las elegidas", Some(AccionTray::AlternarBloqueadas)),
    (ic::GRUPO, "Grupo de trayectorias nuevo (lo próximo entra ahí)", Some(AccionTray::GrupoNuevo)),
];

/// Una fila del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fila {
    Maquina,
    Propiedades,
    /// 0 archivos, 1 herramientas, 2 stock.
    Seccion(u8),
    Grupo(u8),
    Op(u8),
    /// Hijo de la operación elegida (sola): 0 parámetros, 1 herramienta, 2 geometría.
    Hijo(u8, u8),
    /// La flecha de inserción (va entre filas).
    Flecha,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Zona {
    Boton(usize),
    Fila(usize),
}

/// El campo del nombre de un grupo, declarado (del catálogo: lo lleva el director).
static DECLARADOS: Relaciones<1, 0> = solo_lineas();
const NOMBRE: u8 = 0;

pub struct PanelTrayectorias {
    /// Bit i = la operación i está elegida.
    pub elegidas: u32,
    hover: Option<Zona>,
    /// Filas que se corrieron hacia arriba con la rueda.
    desplazamiento: usize,
    raton: Point2D,
    /// El grupo cuyo nombre se está escribiendo (segundo clic sobre el grupo elegido).
    renombrando: Option<u8>,
    campo: LineasFijas<1>,
    /// El grupo elegido con el último clic (para el segundo clic).
    grupo_elegido: Option<u8>,
}

impl Default for PanelTrayectorias {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl PanelTrayectorias {
    pub fn nuevo() -> Self {
        Self { elegidas: 0, hover: None, desplazamiento: 0, raton: Point2D::new(0, 0), renombrando: None, campo: LineasFijas::cargar(&DECLARADOS), grupo_elegido: None }
    }

    /// Las filas en orden: la máquina, sus propiedades, y cada grupo con sus
    /// operaciones (en el orden del gestor); la flecha donde corresponde.
    /// La operación que se despliega: la elegida, si es una sola.
    fn expandida(&self) -> Option<usize> {
        (self.elegidas.count_ones() == 1).then(|| self.elegidas.trailing_zeros() as usize)
    }

    fn filas(g: &GrupoMaquina, exp: Option<usize>, mut f: impl FnMut(Fila, i32)) {
        f(Fila::Maquina, 0);
        f(Fila::Propiedades, 1);
        for s in 0..3 {
            f(Fila::Seccion(s), 2);
        }
        let mut flecha_puesta = false;
        for (k, _) in g.grupos().iter().enumerate() {
            f(Fila::Grupo(k as u8), 1);
            for (i, o) in g.ops().iter().enumerate() {
                if o.grupo as usize != k {
                    continue;
                }
                if !flecha_puesta && g.insercion == i {
                    f(Fila::Flecha, 2);
                    flecha_puesta = true;
                }
                f(Fila::Op(i as u8), 2);
                if exp == Some(i) {
                    for h in 0..3 {
                        f(Fila::Hijo(i as u8, h), 3);
                    }
                }
            }
        }
        if !flecha_puesta {
            f(Fila::Flecha, 2);
        }
    }

    fn por_fila(area: Rect) -> usize {
        let barra = Self::alto_barra(area);
        ((area.h as i32 - barra - 4).max(0) / ALTO_FILA) as usize
    }

    /// Botones por renglón y renglones de la barra.
    fn columnas(area: Rect) -> usize {
        ((area.w as i32 - 8) / (LADO_BOTON + 2)).max(1) as usize
    }

    fn alto_barra(area: Rect) -> i32 {
        let renglones = BOTONES.len().div_ceil(Self::columnas(area)) as i32;
        renglones * (LADO_BOTON + 2) + 6
    }

    fn rect_boton(area: Rect, b: usize) -> Rect {
        let c = Self::columnas(area);
        let (fila, col) = ((b / c) as i32, (b % c) as i32);
        Rect::new(area.x + 4 + col * (LADO_BOTON + 2), area.y + 4 + fila * (LADO_BOTON + 2), LADO_BOTON as u32, LADO_BOTON as u32)
    }

    fn rect_fila(&self, area: Rect, i: usize) -> Option<Rect> {
        let visible = i.checked_sub(self.desplazamiento)?;
        if visible >= Self::por_fila(area) {
            return None;
        }
        let y = area.y + Self::alto_barra(area) + visible as i32 * ALTO_FILA;
        Some(Rect::new(area.x + 2, y, area.w.saturating_sub(4), ALTO_FILA as u32))
    }

    fn zona_en(&self, area: Rect, g: &GrupoMaquina, p: Point2D) -> Option<Zona> {
        if !area.contains(p) {
            return None;
        }
        if let Some(b) = (0..BOTONES.len()).find(|&b| Self::rect_boton(area, b).contains(p)) {
            return Some(Zona::Boton(b));
        }
        let mut z = None;
        let mut n = 0;
        Self::filas(g, self.expandida(), |_, _| {
            if self.rect_fila(area, n).is_some_and(|r| r.contains(p)) {
                z = Some(Zona::Fila(n));
            }
            n += 1;
        });
        z
    }

    fn fila_n(g: &GrupoMaquina, exp: Option<usize>, k: usize) -> Option<Fila> {
        let mut n = 0;
        let mut f = None;
        Self::filas(g, exp, |fila, _| {
            if n == k {
                f = Some(fila);
            }
            n += 1;
        });
        f
    }

    /// La primera operación elegida.
    pub fn primera(&self, g: &GrupoMaquina) -> Option<usize> {
        (0..g.ops().len()).find(|&i| self.elegidas >> i & 1 == 1)
    }

    /// Deja solo bits de operaciones que existen.
    pub fn acotar(&mut self, n_ops: usize) {
        if n_ops < MAX_OPS {
            self.elegidas &= (1u32 << n_ops) - 1;
        }
    }

    /// ¿Se está escribiendo el nombre de un grupo? (el teclado es del panel).
    pub const fn renombrando(&self) -> bool {
        self.renombrando.is_some()
    }

    /// Termina de renombrar: Enter (o un clic afuera) confirma, Esc deja el nombre.
    fn terminar_nombre(&mut self, confirmar: bool) -> Option<AccionTray> {
        let k = self.renombrando.take()?;
        self.campo.enfocar(None);
        confirmar.then(|| AccionTray::Renombrar(k, TextoFijo::de(self.campo.campo(NOMBRE).texto())))
    }

    /// Deja de escribir el nombre sin cambiarlo (el panel se ocultó).
    pub fn cancelar_nombre(&mut self) {
        let _ = self.terminar_nombre(false);
    }

    /// Una tecla mientras se escribe el nombre de un grupo.
    pub fn tecla(&mut self, k: u32, t: &Teclado) -> (bool, Option<AccionTray>) {
        match k {
            codigo::ENTER | codigo::KP_ENTER => (true, self.terminar_nombre(true)),
            codigo::ESC => (true, self.terminar_nombre(false)),
            _ => (self.campo.tecla(NOMBRE, k, t), None),
        }
    }

    /// Atiende un evento del panel. Devuelve (hay que redibujar, lo que se pide).
    pub fn procesar(&mut self, ev: &Evento, area: Rect, g: &GrupoMaquina, sucias: &[bool], ctrl: bool) -> (bool, Option<AccionTray>) {
        if let (Evento::MouseClick(p), Some(k)) = (*ev, self.renombrando) {
            // Un clic en el campo mueve el cursor; afuera, confirma el nombre.
            if self.zona_en(area, g, p).and_then(|z| if let Zona::Fila(f) = z { Self::fila_n(g, self.expandida(), f) } else { None }) == Some(Fila::Grupo(k)) {
                return (false, None);
            }
            return (true, self.terminar_nombre(true));
        }
        if let Evento::MouseClick(p) = *ev {
            let fila = self.zona_en(area, g, p).and_then(|z| if let Zona::Fila(f) = z { Self::fila_n(g, self.expandida(), f) } else { None });
            match fila {
                Some(Fila::Grupo(k)) if !ctrl && self.grupo_elegido == Some(k) => {
                    // Segundo clic sobre el grupo elegido: escribir el nombre.
                    self.renombrando = Some(k);
                    self.campo.poner(NOMBRE, g.grupos()[k as usize].como_str());
                    self.campo.enfocar(Some(NOMBRE));
                    return (true, None);
                }
                Some(Fila::Grupo(k)) => self.grupo_elegido = Some(k),
                _ => self.grupo_elegido = None,
            }
        }
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                let h = self.zona_en(area, g, p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None)
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                let mut total: usize = 0;
                Self::filas(g, self.expandida(), |_, _| total += 1);
                let max = total.saturating_sub(Self::por_fila(area));
                self.desplazamiento = if d > 0 { self.desplazamiento.saturating_sub(3) } else { (self.desplazamiento + 3).min(max) };
                (true, None)
            }
            Evento::MouseClick(p) => match self.zona_en(area, g, p) {
                Some(Zona::Boton(0)) => {
                    self.elegidas = if g.ops().len() >= 32 { u32::MAX } else { (1u32 << g.ops().len()) - 1 };
                    (true, None)
                }
                Some(Zona::Boton(1)) => {
                    self.elegidas = 0;
                    for (i, &s) in sucias.iter().enumerate().take(g.ops().len()) {
                        if s {
                            self.elegidas |= 1 << i;
                        }
                    }
                    (true, None)
                }
                Some(Zona::Boton(b)) => (true, BOTONES[b].2),
                Some(Zona::Fila(k)) => match Self::fila_n(g, self.expandida(), k) {
                    Some(Fila::Op(i)) => {
                        let bit = 1u32 << i;
                        self.elegidas = if ctrl { self.elegidas ^ bit } else { bit };
                        (true, None)
                    }
                    Some(Fila::Grupo(k)) => {
                        // Elegir el grupo = elegir sus operaciones.
                        let mut m = 0;
                        for (i, o) in g.ops().iter().enumerate() {
                            if o.grupo == k {
                                m |= 1 << i;
                            }
                        }
                        self.elegidas = if ctrl { self.elegidas | m } else { m };
                        (true, None)
                    }
                    Some(Fila::Seccion(s)) => (true, Some(AccionTray::Propiedades(s))),
                    Some(Fila::Hijo(i, h)) => (true, Some(AccionTray::Editar(i, [Pagina::Corte, Pagina::Herramienta, Pagina::Geometria][h.min(2) as usize]))),
                    _ => (false, None),
                },
                None => (false, None),
            },
            _ => (false, None),
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, area: Rect, g: &GrupoMaquina, sucias: &[bool]) {
        s.fill_rect(area, p.fondo);
        // Barra.
        for (b, (ico, _, _)) in BOTONES.iter().enumerate() {
            let r = Self::rect_boton(area, b);
            if self.hover == Some(Zona::Boton(b)) {
                s.fill_rounded_rect(r, 4, p.control_hover());
            }
            ico.dibujar(s, r.centro().x, r.centro().y, 18, p.texto, p.acento);
        }
        let barra = Self::alto_barra(area);
        s.fill_rect(Rect::new(area.x + 4, area.y + barra - 3, area.w.saturating_sub(8), 1), p.borde());
        // Árbol.
        let rojo = p.destructivo;
        let verde = Rgb::new(80, 190, 110);
        let mut n = 0;
        Self::filas(g, self.expandida(), |fila, nivel| {
            let k = n;
            n += 1;
            let Some(r) = self.rect_fila(area, k) else { return };
            let x = r.x + 6 + nivel * SANGRIA;
            let cy = r.centro().y;
            if self.hover == Some(Zona::Fila(k)) && fila != Fila::Flecha {
                s.fill_rounded_rect(r, 4, p.control_hover());
            }
            let texto = |s: &Surface, x: i32, t: &str, color: Rgb| dibujar_texto_con(s, x, r.y + 3, t, &Fuente::PEQUENA, color);
            match fila {
                Fila::Maquina => {
                    ic::MAQUINA.dibujar(s, x + 8, cy, 16, p.texto, p.acento);
                    dibujar_texto_con(s, x + 22, r.y + 3, "Grupo de máquina-1", &Fuente::NEGRITA, p.texto);
                }
                Fila::Propiedades => {
                    ic::AJUSTES.dibujar(s, x + 8, cy, 16, p.texto, p.acento);
                    let mut t: TextoFijo<48> = TextoFijo::vacio();
                    t.agregar("Propiedades - ");
                    t.agregar(g.maquina.nombre());
                    texto(s, x + 22, t.como_str(), p.texto);
                }
                Fila::Seccion(sec) => {
                    let (ico, t) = match sec {
                        0 => (ic::ABRIR, "Archivos"),
                        1 => (ic::HERRAMIENTAS, "Herramientas"),
                        _ => (ic::CUERPO, "Stock"),
                    };
                    ico.dibujar(s, x + 8, cy, 14, p.texto_tenue, p.acento);
                    texto(s, x + 22, t, p.texto_tenue);
                }
                Fila::Grupo(k) => {
                    ic::GRUPO.dibujar(s, x + 8, cy, 16, p.texto, p.acento);
                    if self.renombrando == Some(k) {
                        let c = Rect::new(x + 20, r.y, (r.right() as i32 - x - 24).max(40) as u32, r.h);
                        self.campo.dibujar_en(s, p, NOMBRE, c, "");
                    } else {
                        texto(s, x + 22, g.grupos()[k as usize].como_str(), p.texto);
                    }
                }
                Fila::Op(i) => {
                    let i = i as usize;
                    let o = &g.ops()[i];
                    let elegida = self.elegidas >> i & 1 == 1;
                    let fondo_fila = if elegida {
                        mezclar(p.acento, p.fondo, 60)
                    } else if self.hover == Some(Zona::Fila(k)) {
                        p.control_hover()
                    } else {
                        p.fondo
                    };
                    if elegida {
                        s.fill_rounded_rect(r, 4, fondo_fila);
                    }
                    // Tilde verde = elegida; cruz roja = sucia.
                    if sucias.get(i).copied().unwrap_or(false) {
                        ic::CANCELAR.dibujar(s, x + 8, cy, 14, rojo, rojo);
                    } else if elegida {
                        ic::ACEPTAR.dibujar(s, x + 8, cy, 14, verde, verde);
                    } else {
                        ic::TRAYECTORIAS.dibujar(s, x + 8, cy, 14, p.texto_tenue, p.acento);
                    }
                    let color = if !o.op.activa || o.huerfana { mezclar(p.texto_tenue, p.fondo, 140) } else { p.texto };
                    texto(s, x + 22, g.titulo(i).como_str(), color);
                    let mut marcas: TextoFijo<32> = TextoFijo::vacio();
                    if o.huerfana {
                        marcas.agregar("sin origen ");
                    }
                    if !o.visible {
                        marcas.agregar("oculta ");
                    }
                    if o.bloqueada {
                        marcas.agregar("bloqueada");
                    }
                    if !marcas.esta_vacio() {
                        let w = rustgraph_texto::ancho_texto_con(marcas.como_str().trim_end(), &Fuente::PEQUENA) as i32;
                        s.fill_rect(Rect::new(r.right() as i32 - w - 10, r.y + 1, (w + 8) as u32, r.h - 2), fondo_fila);
                        texto(s, r.right() as i32 - w - 6, marcas.como_str().trim_end(), p.texto_tenue);
                    }
                }
                Fila::Hijo(i, h) => {
                    let o = &g.ops()[i as usize];
                    let mut t: TextoFijo<64> = TextoFijo::vacio();
                    let ico = match h {
                        0 => {
                            t.agregar("Parámetros");
                            ic::AJUSTES
                        }
                        1 => {
                            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("Herramienta T{}", o.op.herramienta));
                            ic::HERRAMIENTAS
                        }
                        _ => {
                            t.agregar("Geometría - ");
                            t.agregar(o.op.capa.como_str());
                            ic::CUERPO
                        }
                    };
                    ico.dibujar(s, x + 8, cy, 14, p.texto_tenue, p.acento);
                    texto(s, x + 22, t.como_str(), p.texto_tenue);
                }
                Fila::Flecha => {
                    // La flecha roja: dónde entra la próxima operación.
                    let y = cy;
                    for d in 0..6 {
                        s.fill_rect(Rect::new(x + d, y - 5 + d, 1, (11 - 2 * d) as u32), rojo);
                    }
                    s.fill_rect(Rect::new(x + 8, y, (r.right() as i32 - x - 14).max(0) as u32, 1), rojo);
                }
            }
        });
        // Ayuda del botón bajo el ratón.
        if let Some(Zona::Boton(b)) = self.hover {
            dibujar_ayuda_en(s, p, Self::rect_boton(area, b), BOTONES[b].1);
        }
    }
}

#[cfg(test)]
impl PanelTrayectorias {
    /// Centro de la fila de la operación `i` (pruebas).
    pub fn centro_op(&self, area: Rect, g: &GrupoMaquina, i: usize) -> Option<Point2D> {
        let mut k = 0;
        let mut r = None;
        Self::filas(g, self.expandida(), |f, _| {
            if f == Fila::Op(i as u8) {
                r = self.rect_fila(area, k).map(|x| x.centro());
            }
            k += 1;
        });
        r
    }

    /// Centro de la fila del grupo `k` (pruebas).
    pub fn centro_grupo(&self, area: Rect, g: &GrupoMaquina, k: usize) -> Option<Point2D> {
        let mut n = 0;
        let mut r = None;
        Self::filas(g, self.expandida(), |f, _| {
            if f == Fila::Grupo(k as u8) {
                r = self.rect_fila(area, n).map(|x| x.centro());
            }
            n += 1;
        });
        r
    }

    /// Centro del hijo `h` de la operación desplegada (pruebas).
    pub fn centro_hijo(&self, area: Rect, g: &GrupoMaquina, i: usize, h: u8) -> Option<Point2D> {
        let mut k = 0;
        let mut r = None;
        Self::filas(g, self.expandida(), |f, _| {
            if f == Fila::Hijo(i as u8, h) {
                r = self.rect_fila(area, k).map(|x| x.centro());
            }
            k += 1;
        });
        r
    }

    /// Centro del botón `b` de la barra (pruebas).
    pub fn centro_boton(area: Rect, b: usize) -> Point2D {
        Self::rect_boton(area, b).centro()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diseno::{FuenteMaquinado, Mecanizado};
    use crate::gestor::{propuesta_de, TipoMaquina};
    use cam_biblioteca::biblioteca::Biblioteca;
    use cam_biblioteca::proceso::Proceso;
    use motor::q64::Q64;

    fn gestor() -> GrupoMaquina {
        let b = Biblioteca::de_fabrica();
        let f = |k: u16, capa: &str, m: Mecanizado| propuesta_de(&FuenteMaquinado { trama: None, hoja: 3, k, capa: TextoFijo::de(capa), mecanizado: m, herr: 0, nombre: TextoFijo::de(capa) }, &b);
        let mut g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        g.sincronizar(&[f(0, "PIEZA", Mecanizado::Exterior), f(1, "CORTE 5", Mecanizado::Vaciado(Q64::de_entero(5)))], &b).unwrap();
        g
    }

    #[test]
    fn las_filas_y_la_flecha() {
        let g = gestor();
        let mut filas = std::vec::Vec::new();
        PanelTrayectorias::filas(&g, None, |f, _| filas.push(f));
        assert_eq!(filas, [Fila::Maquina, Fila::Propiedades, Fila::Seccion(0), Fila::Seccion(1), Fila::Seccion(2), Fila::Grupo(0), Fila::Op(0), Fila::Op(1), Fila::Flecha]);
    }

    #[test]
    fn clics_eligen_y_piden() {
        let g = gestor();
        let area = Rect::new(0, 0, 300, 600);
        let mut panel = PanelTrayectorias::nuevo();
        let clic = |panel: &mut PanelTrayectorias, p: Point2D, ctrl: bool| panel.procesar(&Evento::MouseClick(p), area, &g, &[false, true], ctrl);
        // Fila de la operación 1 (índice 7 en el árbol).
        let r1 = panel.rect_fila(area, 7).unwrap();
        clic(&mut panel, r1.centro(), false);
        assert_eq!(panel.elegidas, 0b10);
        let r0 = panel.rect_fila(area, 6).unwrap();
        clic(&mut panel, r0.centro(), true);
        assert_eq!(panel.elegidas, 0b11, "Ctrl suma");
        // Elegir sucias: solo la 1.
        clic(&mut panel, PanelTrayectorias::rect_boton(area, 1).centro(), false);
        assert_eq!(panel.elegidas, 0b10);
        // Regenerar.
        let (_, a) = clic(&mut panel, PanelTrayectorias::rect_boton(area, 2).centro(), false);
        assert_eq!(a, Some(AccionTray::Regenerar { solo_sucias: false }));
        // Stock (fila 4).
        let r4 = panel.rect_fila(area, 4).unwrap();
        let (_, a) = clic(&mut panel, r4.centro(), false);
        assert_eq!(a, Some(AccionTray::Propiedades(2)));
    }
}
