//! **El formulario de git:** confirmar (el mensaje del commit y si se agregan todos los cambios)
//! o subir y bajar (la clave del remoto, si la pide).
//!
//! La clave se ve como puntos y no se guarda: la toma `main` para lanzar la orden y enseguida se
//! borra de la memoria ([`FormGit::olvidar_clave`]). Lo mismo al cancelar.

use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Para qué se abrió.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModoGit {
    Confirmar,
    Subir,
    Bajar,
}

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionGit {
    Aceptar,
    Cancelar,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Parte {
    Campo,
    Todo,
    Cancelar,
    Aceptar,
}

pub struct FormGit {
    pub abierta: bool,
    pub modo: ModoGit,
    /// El mensaje del commit.
    pub mensaje: CampoLinea,
    /// Agregar todos los cambios antes de confirmar.
    pub todo: bool,
    /// La clave del remoto (puntos; no se guarda).
    pub clave: CampoLinea,
    /// Cuántos archivos con cambios hay (para mostrarlo al confirmar).
    pub cambios: usize,
    pub error: &'static str,
    raton: Point2D,
    area: Rect,
}

impl Default for FormGit {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl FormGit {
    pub const fn nuevo() -> Self {
        let mut mensaje = CampoLinea::nuevo();
        mensaje.con_barra = true;
        let mut clave = CampoLinea::nuevo();
        clave.oculto = true;
        clave.con_barra = true;
        FormGit { abierta: false, modo: ModoGit::Confirmar, mensaje, todo: true, clave, cambios: 0, error: "", raton: Point2D::new(0, 0), area: Rect::new(0, 0, 0, 0) }
    }

    /// Abre para confirmar (el mensaje queda vacío y con el foco).
    pub fn abrir_confirmar(&mut self, cambios: usize) {
        self.abrir(ModoGit::Confirmar);
        self.cambios = cambios;
        self.mensaje.fijar("");
        self.todo = true;
    }

    /// Abre para subir o bajar (la clave vacía).
    pub fn abrir(&mut self, modo: ModoGit) {
        self.abierta = true;
        self.modo = modo;
        self.error = "";
        self.olvidar_clave();
        self.campo_mut().foco = true;
    }

    /// Borra la clave de la memoria.
    pub fn olvidar_clave(&mut self) {
        self.clave.borrar_todo();
    }

    fn campo_mut(&mut self) -> &mut CampoLinea {
        if self.modo == ModoGit::Confirmar { &mut self.mensaje } else { &mut self.clave }
    }

    fn campo(&self) -> &CampoLinea {
        if self.modo == ModoGit::Confirmar { &self.mensaje } else { &self.clave }
    }

    pub fn rect_en(pantalla: Rect) -> Rect {
        let (w, h) = (pantalla.w.saturating_sub(60).min(600), 300u32.min(pantalla.h.saturating_sub(40)));
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + (pantalla.h - h) as i32 / 2, w, h)
    }

    fn rect(&self, parte: Parte) -> Rect {
        let a = self.area;
        let (x, w) = (a.x + 24, a.w.saturating_sub(48));
        match parte {
            Parte::Campo => Rect::new(x, a.y + 134, w, ALTO_CAMPO),
            Parte::Todo => Rect::new(x, a.y + 184, w, 26),
            Parte::Cancelar => Rect::new(a.right() as i32 - 24 - 250, a.bottom() as i32 - 56, 110, 36),
            Parte::Aceptar => Rect::new(a.right() as i32 - 24 - 130, a.bottom() as i32 - 56, 130, 36),
        }
    }

    fn parte_en(&self, p: Point2D) -> Option<Parte> {
        [Parte::Campo, Parte::Todo, Parte::Cancelar, Parte::Aceptar].into_iter().find(|&x| (x != Parte::Todo || self.modo == ModoGit::Confirmar) && self.rect(x).contains(p))
    }

    /// Un evento con el formulario abierto (es modal). `teclado` es el de la app.
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado) -> Option<AccionGit> {
        self.area = Self::rect_en(pantalla);
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                None
            }
            Evento::MouseClick(p) => {
                self.raton = p;
                match self.parte_en(p) {
                    Some(Parte::Campo) => self.campo_mut().foco = true,
                    Some(Parte::Todo) => self.todo = !self.todo,
                    Some(Parte::Cancelar) => return self.cancelar(),
                    Some(Parte::Aceptar) => return self.aceptar(),
                    None => {}
                }
                None
            }
            Evento::TeclaPresionada(t) => match t {
                codigo::ESC => self.cancelar(),
                codigo::ENTER | codigo::KP_ENTER => self.aceptar(),
                _ => {
                    self.campo_mut().tecla(t, teclado);
                    self.error = "";
                    None
                }
            },
            _ => None,
        }
    }

    fn cancelar(&mut self) -> Option<AccionGit> {
        self.olvidar_clave();
        self.abierta = false;
        Some(AccionGit::Cancelar)
    }

    fn aceptar(&mut self) -> Option<AccionGit> {
        if self.modo == ModoGit::Confirmar && self.mensaje.texto().trim().is_empty() {
            self.error = "Escribí qué cambió (el mensaje del commit)";
            return None;
        }
        self.abierta = false;
        Some(AccionGit::Aceptar)
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect, rama: &str) {
        self.area = Self::rect_en(pantalla);
        let a = self.area;
        s.fill_rounded_rect(a, 12, p.vista);
        s.stroke_rounded_rect(a, 12, 1, p.borde());
        let s = &s.con_recorte(a);
        Icono::Cangrejo.dibujar(s, a.x + 22, a.y + 16, 34, p.acento);
        let (titulo, boton) = match self.modo {
            ModoGit::Confirmar => ("Confirmar cambios (commit)", "Confirmar"),
            ModoGit::Subir => ("Subir (push)", "Subir"),
            ModoGit::Bajar => ("Bajar (pull)", "Bajar"),
        };
        dibujar_texto_con(s, a.x + 66, a.y + 22, titulo, &Fuente::TITULO, p.texto);
        let mut b = [0u8; 160];
        let mut w = Escritor { b: &mut b, n: 0 };
        let _ = match self.modo {
            ModoGit::Confirmar => core::fmt::Write::write_fmt(&mut w, format_args!("Rama {rama} · {} archivo{} con cambios", self.cambios, if self.cambios == 1 { "" } else { "s" })),
            ModoGit::Subir => core::fmt::Write::write_fmt(&mut w, format_args!("Rama {rama} → el remoto (origin)")),
            ModoGit::Bajar => core::fmt::Write::write_fmt(&mut w, format_args!("El remoto (origin) → rama {rama}, solo si no hay que unir a mano")),
        };
        let n = w.n;
        dibujar_texto_con(s, a.x + 24, a.y + 72, core::str::from_utf8(&b[..n]).unwrap_or(""), &Fuente::NORMAL, p.texto_tenue);
        let etiqueta = if self.modo == ModoGit::Confirmar { "MENSAJE (QUÉ CAMBIÓ)" } else { "CLAVE DEL REMOTO (SI LA PIDE; NO SE GUARDA)" };
        dibujar_texto_con(s, a.x + 24, a.y + 114, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
        let marcador = if self.modo == ModoGit::Confirmar { "por ejemplo: arreglo del menú" } else { "vacía: sin clave" };
        self.campo().dibujar(s, p, self.rect(Parte::Campo), marcador);
        let encima = |x: Parte| self.rect(x).contains(self.raton);
        if self.modo == ModoGit::Confirmar {
            let r = self.rect(Parte::Todo);
            let caja = Rect::new(r.x, r.y + 3, 20, 20);
            s.fill_rounded_rect(caja, 4, if self.todo { p.acento } else { p.control() });
            if self.todo {
                Icono::Marca.dibujar(s, caja.x, caja.y, 20, p.sobre_acento);
            }
            dibujar_texto_con(s, r.x + 30, r.y + 3, "Agregar todos los cambios antes (git add -A)", &Fuente::NORMAL, p.texto);
        } else {
            dibujar_texto_con(s, a.x + 24, a.y + 184, "Con GitHub por https: un token de acceso.", &Fuente::PEQUENA, p.texto_tenue);
        }
        if !self.error.is_empty() {
            dibujar_texto_con(s, a.x + 24, a.bottom() as i32 - 84, self.error, &Fuente::PEQUENA, p.destructivo);
        }
        for (parte, texto, sugerido) in [(Parte::Cancelar, "Cancelar", false), (Parte::Aceptar, boton, true)] {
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

/// Escribe texto con formato en un arreglo fijo (lo que no entra, se corta).
struct Escritor<'b> {
    b: &'b mut [u8],
    n: usize,
}

impl core::fmt::Write for Escritor<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            let mut t = [0u8; 4];
            let t = c.encode_utf8(&mut t).as_bytes();
            if self.n + t.len() > self.b.len() {
                break;
            }
            self.b[self.n..self.n + t.len()].copy_from_slice(t);
            self.n += t.len();
        }
        Ok(())
    }
}
