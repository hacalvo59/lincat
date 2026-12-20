//! **El formulario «Nuevo proyecto»**: ubicación (con «Elegir…»), nombre, tipo (binario o
//! librería) y, si la ubicación es un workspace de Cargo, agregarlo a sus miembros.
//!
//! El formulario solo junta los datos; crear la carpeta y los archivos lo hace la app
//! ([`crate::App`]), y escribir en el workspace, [`agregar_miembro`]. El nombre es un campo del
//! catálogo ([`CAMPOS`]): lo lleva el director y lo escrito vive en su tensor.

use bus::Evento;
use kernel::{self as k, Ruta};
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_interfaz::LineasFijas;
use rustgraph_logica::{declarar, Lugar, Relaciones};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionNuevo {
    /// Elegir la ubicación con el diálogo de carpetas.
    Elegir,
    Crear,
    Cancelar,
}

/// El nombre del proyecto, declarado (su lugar lo da el formulario). Enter crea.
pub static CAMPOS: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    declarar(r.agregar(widget::LINEA, "mi_proyecto", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    r
};
const NOMBRE: u8 = 0;

/// El nombre más largo que se acepta.
pub const MAX_NOMBRE: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Parte {
    Elegir,
    Binario,
    Libreria,
    Workspace,
    Crear,
    Cancelar,
    Nombre,
}

pub struct FormNuevo {
    pub abierta: bool,
    pub ubicacion: Ruta,
    /// El nombre: lo lleva el director.
    campos: LineasFijas<1>,
    pub libreria: bool,
    /// `None`: la ubicación no es un workspace; `Some(si)`: lo es, y si se agrega a sus miembros.
    pub workspace: Option<bool>,
    /// Lo que está mal (se muestra en el formulario).
    pub error: &'static str,
    raton: Point2D,
    area: Rect,
}

impl FormNuevo {
    pub fn nuevo() -> Self {
        FormNuevo { abierta: false, ubicacion: Ruta::vacia(), campos: LineasFijas::cargar(&CAMPOS), libreria: false, workspace: None, error: "", raton: Point2D::new(0, 0), area: Rect::new(0, 0, 0, 0) }
    }

    /// Abre el formulario en la ubicación `ubicacion`.
    pub fn abrir(&mut self, ubicacion: &[u8]) {
        self.abierta = true;
        self.error = "";
        self.libreria = false;
        self.campos.poner(NOMBRE, "mi_proyecto");
        self.campos.enfocar(Some(NOMBRE));
        self.fijar_ubicacion(ubicacion);
    }

    /// Cambia la ubicación y mira si es un workspace.
    pub fn fijar_ubicacion(&mut self, ubicacion: &[u8]) {
        if let Ok(r) = Ruta::de(ubicacion) {
            self.ubicacion = r;
        }
        self.workspace = es_workspace(&self.ubicacion).then_some(true);
    }

    /// Lo escrito en el nombre.
    pub fn nombre(&self) -> CampoLinea {
        self.campos.campo(NOMBRE)
    }

    /// Pone el nombre (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_nombre(&mut self, texto: &str) -> bool {
        self.campos.poner(NOMBRE, texto)
    }

    /// El nombre, si es válido (letras, números, _ o -; sin empezar con número; hasta 64):
    /// sus bytes y cuántos son.
    pub fn nombre_valido(&self) -> Option<([u8; MAX_NOMBRE], usize)> {
        let c = self.nombre();
        let n = c.texto().trim();
        let ok = !n.is_empty() && n.len() <= MAX_NOMBRE && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') && !n.as_bytes()[0].is_ascii_digit();
        ok.then(|| {
            let mut b = [0u8; MAX_NOMBRE];
            b[..n.len()].copy_from_slice(n.as_bytes());
            (b, n.len())
        })
    }

    // ── Geometría ────────────────────────────────────────────────────

    /// El formulario centrado en `pantalla`.
    pub fn rect_en(pantalla: Rect) -> Rect {
        let (w, h) = (pantalla.w.saturating_sub(60).min(640), 420u32.min(pantalla.h.saturating_sub(40)));
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + (pantalla.h - h) as i32 / 2, w, h)
    }

    fn rect(&self, parte: Parte) -> Rect {
        let a = self.area;
        let (x, w) = (a.x + 24, a.w.saturating_sub(48));
        match parte {
            Parte::Elegir => Rect::new(a.right() as i32 - 24 - 110, a.y + 84, 110, 34),
            Parte::Nombre => Rect::new(x, a.y + 162, w, ALTO_CAMPO),
            Parte::Binario => Rect::new(x, a.y + 238, w / 2 - 6, 52),
            Parte::Libreria => Rect::new(x + w as i32 / 2 + 6, a.y + 238, w / 2 - 6, 52),
            Parte::Workspace => Rect::new(x, a.y + 304, w, 26),
            Parte::Cancelar => Rect::new(a.right() as i32 - 24 - 230, a.bottom() as i32 - 56, 110, 36),
            Parte::Crear => Rect::new(a.right() as i32 - 24 - 110, a.bottom() as i32 - 56, 110, 36),
        }
    }

    fn parte_en(&self, p: Point2D) -> Option<Parte> {
        [Parte::Elegir, Parte::Nombre, Parte::Binario, Parte::Libreria, Parte::Workspace, Parte::Cancelar, Parte::Crear]
            .into_iter()
            .find(|&x| (x != Parte::Workspace || self.workspace.is_some()) && self.rect(x).contains(p))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Un evento con el formulario abierto (es modal). `teclado` es el de la app.
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado) -> Option<AccionNuevo> {
        self.area = Self::rect_en(pantalla);
        self.campos.colocar(NOMBRE, self.rect(Parte::Nombre));
        if let Evento::MouseMove(p) | Evento::MouseClick(p) = *ev {
            self.raton = p;
        }
        // Un clic fuera del nombre le saca el foco; Esc no es suyo; lo demás, primero el campo
        // (Enter crea).
        if let Evento::MouseClick(p) = *ev {
            if !self.rect(Parte::Nombre).contains(p) {
                self.campos.enfocar(None);
            }
        }
        if !matches!(ev, Evento::TeclaPresionada(codigo::ESC)) {
            let en = self.campos.evento(ev, self.raton, teclado);
            if en.aceptado.is_some() {
                return self.crear();
            }
            if en.tomado {
                self.error = "";
                return None;
            }
        }
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                None
            }
            Evento::MouseClick(p) => {
                match self.parte_en(p) {
                    Some(Parte::Elegir) => return Some(AccionNuevo::Elegir),
                    Some(Parte::Nombre) => self.campos.enfocar(Some(NOMBRE)),
                    Some(Parte::Binario) => self.libreria = false,
                    Some(Parte::Libreria) => self.libreria = true,
                    Some(Parte::Workspace) => self.workspace = self.workspace.map(|si| !si),
                    Some(Parte::Cancelar) => return Some(AccionNuevo::Cancelar),
                    Some(Parte::Crear) => return self.crear(),
                    None => {}
                }
                None
            }
            Evento::TeclaPresionada(t) => match t {
                codigo::ESC => Some(AccionNuevo::Cancelar),
                codigo::ENTER | codigo::KP_ENTER => self.crear(),
                codigo::TAB => {
                    let foco = if self.campos.foco().is_some() { None } else { Some(NOMBRE) };
                    self.campos.enfocar(foco);
                    None
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn crear(&mut self) -> Option<AccionNuevo> {
        if self.nombre_valido().is_none() {
            self.error = "Nombre inválido: letras, números, _ o -, sin empezar con número";
            return None;
        }
        Some(AccionNuevo::Crear)
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect) {
        self.area = Self::rect_en(pantalla);
        self.campos.colocar(NOMBRE, self.rect(Parte::Nombre));
        let a = self.area;
        s.fill_rounded_rect(a, 12, p.vista);
        s.stroke_rounded_rect(a, 12, 1, p.borde());
        let s = &s.con_recorte(a);
        Icono::Cangrejo.dibujar(s, a.x + 22, a.y + 16, 34, p.acento);
        dibujar_texto_con(s, a.x + 66, a.y + 22, "Nuevo proyecto", &Fuente::TITULO, p.texto);
        let etiqueta = |y: i32, t: &str| dibujar_texto_con(s, a.x + 24, y, t, &Fuente::PEQUENA, p.texto_tenue);
        let encima = |x: Parte| self.rect(x).contains(self.raton);

        // Ubicación.
        etiqueta(a.y + 66, "UBICACIÓN (WORKSPACE)");
        let ub = Rect::new(a.x + 24, a.y + 84, a.w.saturating_sub(48 + 122), 34);
        s.fill_rounded_rect(ub, 6, p.fondo);
        let sub = s.con_recorte(ub.inset(4));
        dibujar_texto_con(&sub, ub.x + 10, ub.y + 7, core::str::from_utf8(self.ubicacion.como_bytes()).unwrap_or("?"), &Fuente::NORMAL, p.texto);
        let e = self.rect(Parte::Elegir);
        s.fill_rounded_rect(e, 6, if encima(Parte::Elegir) { p.control_hover() } else { p.control() });
        Icono::Carpeta.dibujar(s, e.x + 10, e.y + 8, 18, p.texto);
        dibujar_texto_con(s, e.x + 34, e.y + 7, "Elegir…", &Fuente::NORMAL, p.texto);

        // Nombre.
        etiqueta(a.y + 144, "NOMBRE DEL PROYECTO");
        self.campos.dibujar(s, p, NOMBRE);

        // Tipo.
        etiqueta(a.y + 220, "TIPO");
        for (parte, titulo, detalle, elegido) in [
            (Parte::Binario, "Binario", "un programa: src/main.rs", !self.libreria),
            (Parte::Libreria, "Librería", "para usar desde otros: src/lib.rs", self.libreria),
        ] {
            let r = self.rect(parte);
            s.fill_rounded_rect(r, 8, if elegido { p.acento } else if encima(parte) { p.control_hover() } else { p.control() });
            let (c, ct) = if elegido { (p.sobre_acento, p.sobre_acento) } else { (p.texto, p.texto_tenue) };
            dibujar_texto_con(s, r.x + 14, r.y + 6, titulo, &Fuente::NEGRITA, c);
            dibujar_texto_con(s, r.x + 14, r.y + 28, detalle, &Fuente::PEQUENA, ct);
        }

        // Workspace (solo si la ubicación lo es).
        if let Some(si) = self.workspace {
            let r = self.rect(Parte::Workspace);
            let caja = Rect::new(r.x, r.y + 3, 20, 20);
            s.fill_rounded_rect(caja, 4, if si { p.acento } else { p.control() });
            if si {
                Icono::Marca.dibujar(s, caja.x, caja.y, 20, p.sobre_acento);
            }
            dibujar_texto_con(s, r.x + 30, r.y + 3, "Agregarlo a los miembros del workspace (members de Cargo.toml)", &Fuente::NORMAL, p.texto);
        }

        if !self.error.is_empty() {
            dibujar_texto_con(s, a.x + 24, a.bottom() as i32 - 90, self.error, &Fuente::PEQUENA, p.destructivo);
        }
        for (parte, texto, sugerido) in [(Parte::Cancelar, "Cancelar", false), (Parte::Crear, "Crear", true)] {
            let r = self.rect(parte);
            let fondo = match (sugerido, encima(parte)) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let w = ancho_texto_con(texto, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 8, texto, &Fuente::NORMAL, if sugerido { p.sobre_acento } else { p.texto });
        }
    }
}

impl Default for FormNuevo {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// ¿La carpeta es un workspace de Cargo? (su `Cargo.toml` tiene una sección `[workspace]`).
pub fn es_workspace(carpeta: &Ruta) -> bool {
    let mut r = carpeta.clone();
    if r.unir(b"Cargo.toml").is_err() {
        return false;
    }
    let mut buf = [0u8; 64 * 1024];
    match k::leer_archivo(r.con_cero(), &mut buf) {
        Ok(n) => buf[..n].split(|&c| c == b'\n').any(|l| l.trim_ascii() == b"[workspace]"),
        Err(_) => false,
    }
}

/// Agrega `nombre` a los miembros del workspace de `carpeta` (en `members = [ … ]`; si no hay
/// `members`, la crea debajo de `[workspace]`). Escribe por un archivo aparte que se renombra.
pub fn agregar_miembro(carpeta: &Ruta, nombre: &str) -> k::Res<()> {
    let mut ruta = carpeta.clone();
    ruta.unir(b"Cargo.toml")?;
    let mut viejo = [0u8; 64 * 1024];
    let n = k::leer_archivo(ruta.con_cero(), &mut viejo)?;
    let viejo = &viejo[..n];
    let mut nuevo = [0u8; 64 * 1024 + 128];
    let mut m = 0;
    let mut poner = |b: &[u8], nuevo: &mut [u8]| -> k::Res<()> {
        if m + b.len() > nuevo.len() {
            return Err(k::Errno(27));
        }
        nuevo[m..m + b.len()].copy_from_slice(b);
        m += b.len();
        Ok(())
    };
    let comillas = |n: &str, nuevo: &mut [u8], poner: &mut dyn FnMut(&[u8], &mut [u8]) -> k::Res<()>| -> k::Res<()> {
        poner(b"\"", nuevo)?;
        poner(n.as_bytes(), nuevo)?;
        poner(b"\"", nuevo)
    };
    // ¿Dónde está `members = [`? Se agrega antes del `]` que la cierra.
    let busca = |hay: &[u8], aguja: &[u8]| hay.windows(aguja.len()).position(|w| w == aguja);
    let seccion = busca(viejo, b"[workspace]").ok_or(k::Errno(k::ENOENT))?;
    let members = busca(&viejo[seccion..], b"members").map(|i| seccion + i);
    match members.and_then(|i| busca(&viejo[i..], b"]").map(|c| (i, i + c))) {
        Some((i, cierre)) => {
            // ¿Lista vacía? (solo espacios entre `[` y `]`).
            let abre = busca(&viejo[i..cierre], b"[").map_or(cierre, |a| i + a + 1);
            let vacia = viejo[abre..cierre].iter().all(|c| c.is_ascii_whitespace());
            // Sin la coma que ya hubiera al final.
            let mut fin = cierre;
            while fin > abre && viejo[fin - 1].is_ascii_whitespace() {
                fin -= 1;
            }
            let coma = fin > abre && viejo[fin - 1] == b',';
            poner(&viejo[..fin], &mut nuevo)?;
            if !vacia && !coma {
                poner(b",", &mut nuevo)?;
            }
            if !vacia {
                poner(b" ", &mut nuevo)?;
            }
            comillas(nombre, &mut nuevo, &mut poner)?;
            poner(&viejo[cierre..], &mut nuevo)?;
        }
        None => {
            let fin_linea = seccion + busca(&viejo[seccion..], b"\n").map_or(viejo.len() - seccion, |x| x + 1);
            poner(&viejo[..fin_linea], &mut nuevo)?;
            if !viejo[..fin_linea].ends_with(b"\n") {
                poner(b"\n", &mut nuevo)?;
            }
            poner(b"members = [", &mut nuevo)?;
            comillas(nombre, &mut nuevo, &mut poner)?;
            poner(b"]\n", &mut nuevo)?;
            poner(&viejo[fin_linea..], &mut nuevo)?;
        }
    }
    let mut aparte = ruta.clone();
    aparte.agregar(b".guardando")?;
    let fd = k::crear(aparte.con_cero(), 0o644)?;
    let r = k::escribir_todo(fd, &nuevo[..m]);
    k::close(fd)?;
    r?;
    k::renombrar(aparte.con_cero(), ruta.con_cero())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_teclado::Distribucion;

    #[test]
    fn el_nombre_se_escribe_y_enter_crea_si_vale() {
        let mut f = FormNuevo::nuevo();
        let t = Teclado::nuevo(Distribucion::Us);
        let pantalla = Rect::new(0, 0, 1280, 760);
        f.abrir(b"/tmp");
        assert_eq!(f.nombre().texto(), "mi_proyecto");
        let tecla = |f: &mut FormNuevo, k: u32| f.procesar(&Evento::TeclaPresionada(k), pantalla, &t);
        // Retroceso borra; «2» lo deja bien.
        tecla(&mut f, codigo::RETROCESO);
        assert_eq!(f.nombre().texto(), "mi_proyect");
        assert_eq!(tecla(&mut f, codigo::ENTER), Some(AccionNuevo::Crear));
        assert_eq!(&f.nombre_valido().map(|(b, n)| b[..n].to_vec()).unwrap()[..], b"mi_proyect");
        // Con un punto no vale: Enter dice el error y escribir lo borra.
        tecla(&mut f, 52);
        assert_eq!(tecla(&mut f, codigo::ENTER), None);
        assert!(!f.error.is_empty());
        tecla(&mut f, codigo::RETROCESO);
        assert!(f.error.is_empty());
        // Tab le saca el foco: la tecla ya no escribe; otro Tab se lo devuelve.
        tecla(&mut f, codigo::TAB);
        tecla(&mut f, 30);
        assert_eq!(f.nombre().texto(), "mi_proyect");
        tecla(&mut f, codigo::TAB);
        tecla(&mut f, 30);
        assert_eq!(f.nombre().texto(), "mi_proyecta");
        // Esc cancela.
        assert_eq!(tecla(&mut f, codigo::ESC), Some(AccionNuevo::Cancelar));
    }
}
