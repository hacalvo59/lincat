//! **El formulario de git:** confirmar (el mensaje del commit y si se agregan todos los cambios)
//! o subir y bajar (la clave del remoto, si la pide).
//!
//! La clave se ve como puntos y no se guarda: la toma `main` para lanzar la orden y enseguida se
//! borra de la memoria ([`FormGit::olvidar_clave`]). Lo mismo al cancelar.
//!
//! Los dos campos (el mensaje y la clave) son del catálogo ([`CAMPOS`]): los lleva el director y
//! lo escrito vive en sus tensores (borrado, queda en cero).

use crate::Escritor;
use bus::Evento;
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

/// El mensaje del commit y la clave del remoto, declarados (se ve uno por vez; su lugar lo da el
/// formulario). Enter acepta.
pub static CAMPOS: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    declarar(r.agregar(widget::LINEA, "por ejemplo: arreglo del menú", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.agregar(widget::LINEA, "vacía: sin clave", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    r
};
const MENSAJE: u8 = 0;
const CLAVE: u8 = 1;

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
    /// El mensaje del commit y la clave del remoto (puntos; no se guarda): los lleva el director.
    campos: LineasFijas<2>,
    /// Agregar todos los cambios antes de confirmar.
    pub todo: bool,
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
    pub fn nuevo() -> Self {
        let mut campos = LineasFijas::cargar(&CAMPOS);
        let mut c = CampoLinea::nuevo();
        c.con_barra = true;
        campos.poner_campo(MENSAJE, &c);
        c.oculto = true;
        campos.poner_campo(CLAVE, &c);
        FormGit { abierta: false, modo: ModoGit::Confirmar, campos, todo: true, cambios: 0, error: "", raton: Point2D::new(0, 0), area: Rect::new(0, 0, 0, 0) }
    }

    /// Abre para confirmar (el mensaje queda vacío y con el foco).
    pub fn abrir_confirmar(&mut self, cambios: usize) {
        self.abrir(ModoGit::Confirmar);
        self.cambios = cambios;
        self.campos.poner(MENSAJE, "");
        self.todo = true;
    }

    /// Abre para subir o bajar (la clave vacía).
    pub fn abrir(&mut self, modo: ModoGit) {
        self.abierta = true;
        self.modo = modo;
        self.error = "";
        self.olvidar_clave();
        self.campos.enfocar(Some(self.campo()));
    }

    /// Borra la clave de la memoria (queda en cero en su tensor).
    pub fn olvidar_clave(&mut self) {
        self.campos.borrar(CLAVE);
    }

    /// El campo que se ve: el mensaje al confirmar, la clave al subir o bajar.
    fn campo(&self) -> u8 {
        if self.modo == ModoGit::Confirmar { MENSAJE } else { CLAVE }
    }

    /// El mensaje del commit.
    pub fn mensaje(&self) -> CampoLinea {
        self.campos.campo(MENSAJE)
    }

    /// Pone el mensaje del commit (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_mensaje(&mut self, texto: &str) -> bool {
        self.campos.poner(MENSAJE, texto)
    }

    /// Pone la clave (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_clave(&mut self, texto: &str) -> bool {
        self.campos.poner(CLAVE, texto)
    }

    /// Copia la clave en `b` y devuelve cuántos bytes son (quien la usa la borra después).
    pub fn clave_en(&self, b: &mut [u8]) -> usize {
        self.campos.texto_en(CLAVE, b)
    }

    /// El campo que se ve, en su lugar (el otro, fuera de la vista).
    fn acomodar(&mut self) {
        let r = self.rect(Parte::Campo);
        let fuera = Rect::new(-10_000, -10_000, r.w, r.h);
        let (visto, oculto) = if self.modo == ModoGit::Confirmar { (MENSAJE, CLAVE) } else { (CLAVE, MENSAJE) };
        self.campos.colocar(visto, r);
        self.campos.colocar(oculto, fuera);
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
        self.acomodar();
        if let Evento::MouseMove(p) | Evento::MouseClick(p) = *ev {
            self.raton = p;
        }
        // Esc no es del campo; lo demás, primero el campo (Enter acepta).
        if !matches!(ev, Evento::TeclaPresionada(codigo::ESC)) {
            let en = self.campos.evento(ev, self.raton, teclado);
            if en.aceptado.is_some() {
                return self.aceptar();
            }
            if en.tomado {
                // Escribió: el aviso de error ya no vale.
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
                self.raton = p;
                match self.parte_en(p) {
                    Some(Parte::Campo) => self.campos.enfocar(Some(self.campo())),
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
                _ => None,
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
        if self.modo == ModoGit::Confirmar && self.mensaje().texto().trim().is_empty() {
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
        self.acomodar();
        self.campos.dibujar(s, p, self.campo());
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

