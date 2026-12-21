//! **El formulario de git:** confirmar (el mensaje del commit y si se agregan todos los cambios)
//! o subir y bajar (la clave del remoto, si la pide).
//!
//! La clave se ve como puntos y no se guarda: la toma `main` para lanzar la orden y enseguida se
//! borra de la memoria ([`FormGit::olvidar_clave`]). Lo mismo al cancelar.
//!
//! Es del catálogo: una tabla con el fondo, el cangrejo, el título y el botón de cada modo, lo
//! que va a pasar, el mensaje y la clave (líneas: lo escrito vive en sus tensores; borrado,
//! queda en cero), «agregar todos los cambios» (una casilla), lo que está mal en rojo y
//! Cancelar. Cada modo muestra lo suyo. Los tensores los da la reserva de `main`.

use crate::Escritor;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{aviso, capa, variante, widget};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_interfaz::capas::{dibujar_todos_con, Renglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};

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

/// Las filas de la tabla.
pub mod fila {
    pub const FONDO: u8 = 0;
    pub const LOGO: u8 = 1;
    pub const TITULO_CONFIRMAR: u8 = 2;
    pub const TITULO_SUBIR: u8 = 3;
    pub const TITULO_BAJAR: u8 = 4;
    pub const DETALLE: u8 = 5;
    pub const NOMBRE_MENSAJE: u8 = 6;
    pub const NOMBRE_CLAVE: u8 = 7;
    pub const MENSAJE: u8 = 8;
    pub const CLAVE: u8 = 9;
    pub const TODO: u8 = 10;
    pub const TOKEN: u8 = 11;
    pub const ERROR: u8 = 12;
    pub const CANCELAR: u8 = 13;
    pub const CONFIRMAR: u8 = 14;
    pub const SUBIR: u8 = 15;
    pub const BAJAR: u8 = 16;
}

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 17;

static FUNCIONES: [&str; 3] = ["aceptar", "cancelar", "todo"];
static CONDICIONES: [&str; 5] = ["confirmar", "subir", "bajar", "remoto", "error"];
static TEXTOS: [&str; 2] = ["detalle", "error"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

const CERO: rustgraph_logica::Lugar = rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(30), q(30)]);

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", CERO, ""));
    declarar(r.agregar(widget::VISTA, "", CERO, ""));
    declarar(r.agregar(widget::ETIQUETA, "Confirmar cambios (commit)", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("confirmar"));
    declarar(r.agregar(widget::ETIQUETA, "Subir (push)", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("subir"));
    declarar(r.agregar(widget::ETIQUETA, "Bajar (pull)", CERO, ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.ver("bajar"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("detalle"));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "MENSAJE (QUÉ CAMBIÓ)", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("confirmar"));
    declarar(r.agregar(widget::ETIQUETA, "CLAVE DEL REMOTO (SI LA PIDE; NO SE GUARDA)", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("remoto"));
    declarar(r.agregar(widget::LINEA, "por ejemplo: arreglo del menú", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.ver("confirmar"));
    declarar(r.agregar(widget::LINEA, "vacía: sin clave", CERO, ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.ver("remoto"));
    declarar(r.agregar(widget::CASILLA, "Agregar todos los cambios antes (git add -A)", CERO, "todo"));
    declarar(r.ver("confirmar"));
    declarar(r.agregar(widget::ETIQUETA, "Por https, la clave suele ser un token de acceso.", CERO, ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("remoto"));
    declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de("error"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("error"));
    declarar(r.agregar(widget::BOTON, "Cancelar", CERO, "cancelar"));
    declarar(r.agregar(widget::BOTON, "Confirmar", CERO, "aceptar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.ver("confirmar"));
    declarar(r.agregar(widget::BOTON, "Subir", CERO, "aceptar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.ver("subir"));
    declarar(r.agregar(widget::BOTON, "Bajar", CERO, "aceptar"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.ver("bajar"));
    r
};

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w.max(1) as i64), q(r.h.max(1) as i64)]
}

/// Lo que da el formulario al dibujar: el rojo del error y el cangrejo.
struct DelFormulario {
    rojo: Rgb,
}

impl Renglones for DelFormulario {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn color(&self, e: u8) -> Option<Rgb> {
        (e == fila::ERROR).then_some(self.rojo)
    }
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
        if e == fila::LOGO {
            s.fill_rect(r, p.vista);
            Icono::Cangrejo.dibujar(s, r.x, r.y, r.w.min(r.h), p.acento);
        }
    }
}

pub struct FormGit<'a> {
    pub abierta: bool,
    pub modo: ModoGit,
    /// El mensaje del commit y la clave del remoto (puntos; no se guarda): los lleva el director.
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
    /// Agregar todos los cambios antes de confirmar.
    pub todo: bool,
    /// Cuántos archivos con cambios hay (para mostrarlo al confirmar).
    pub cambios: usize,
    pub error: &'static str,
    raton: Point2D,
    area: Option<Rect>,
}

impl<'a> FormGit<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el formulario de git no se pudo cargar: {t}")
            }
        };
        let _ = d.encender(fila::LOGO, capa::BORDE, false);
        // El mensaje acepta la «/»; la clave se ve como puntos.
        let mut c = CampoLinea::nuevo();
        c.con_barra = true;
        let _ = d.poner_linea(fila::MENSAJE, &c);
        c.oculto = true;
        let _ = d.poner_linea(fila::CLAVE, &c);
        let _ = d.poner_valor(fila::TODO, q(1));
        FormGit { abierta: false, modo: ModoGit::Confirmar, d, todo: true, cambios: 0, error: "", raton: Point2D::new(0, 0), area: None }
    }

    /// Abre para confirmar (el mensaje queda vacío y con el foco).
    pub fn abrir_confirmar(&mut self, cambios: usize) {
        self.abrir(ModoGit::Confirmar);
        self.cambios = cambios;
        let _ = self.d.poner_texto(fila::MENSAJE, "");
        self.todo = true;
        let _ = self.d.poner_valor(fila::TODO, q(1));
    }

    /// Abre para subir o bajar (la clave vacía).
    pub fn abrir(&mut self, modo: ModoGit) {
        self.abierta = true;
        self.modo = modo;
        self.error = "";
        self.olvidar_clave();
        let _ = self.d.enfocar(self.campo());
    }

    /// Borra la clave de la memoria (queda en cero en su tensor; conserva los puntos).
    pub fn olvidar_clave(&mut self) {
        let mut c = self.d.linea(fila::CLAVE).unwrap_or_else(CampoLinea::nuevo);
        c.borrar_todo();
        let _ = self.d.poner_linea(fila::CLAVE, &c);
    }

    /// El campo que se ve: el mensaje al confirmar, la clave al subir o bajar.
    fn campo(&self) -> u8 {
        if self.modo == ModoGit::Confirmar { fila::MENSAJE } else { fila::CLAVE }
    }

    /// El mensaje del commit.
    pub fn mensaje(&self) -> CampoLinea {
        self.d.linea(fila::MENSAJE).unwrap_or_else(CampoLinea::nuevo)
    }

    /// Pone el mensaje del commit (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_mensaje(&mut self, texto: &str) -> bool {
        self.d.poner_texto(fila::MENSAJE, texto).is_ok()
    }

    /// Pone la clave (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_clave(&mut self, texto: &str) -> bool {
        self.d.poner_texto(fila::CLAVE, texto).is_ok()
    }

    /// Copia la clave en `b` y devuelve cuántos bytes son (quien la usa la borra después).
    pub fn clave_en(&self, b: &mut [u8]) -> usize {
        let c = self.d.linea(fila::CLAVE).unwrap_or_else(CampoLinea::nuevo);
        let t = c.bytes();
        let n = t.len().min(b.len());
        b[..n].copy_from_slice(&t[..n]);
        n
    }

    pub fn rect_en(pantalla: Rect) -> Rect {
        let (w, h) = (pantalla.w.saturating_sub(60).min(600), 300u32.min(pantalla.h.saturating_sub(40)));
        Rect::new(pantalla.x + (pantalla.w - w) as i32 / 2, pantalla.y + (pantalla.h - h) as i32 / 2, w, h)
    }

    /// El lugar de la fila `e` en el formulario `a`.
    pub fn rect_de(a: Rect, e: u8) -> Rect {
        let (x, w) = (a.x + 24, a.w.saturating_sub(48));
        let abajo = a.bottom() as i32;
        let aceptar = Rect::new(a.right() as i32 - 24 - 130, abajo - 56, 130, 36);
        match e {
            fila::FONDO => a,
            fila::LOGO => Rect::new(a.x + 22, a.y + 16, 34, 34),
            fila::TITULO_CONFIRMAR | fila::TITULO_SUBIR | fila::TITULO_BAJAR => Rect::new(a.x + 66, a.y + 22, w.saturating_sub(60), 24),
            fila::DETALLE => Rect::new(x, a.y + 70, w, 22),
            fila::NOMBRE_MENSAJE | fila::NOMBRE_CLAVE => Rect::new(x, a.y + 114, w, 16),
            fila::MENSAJE | fila::CLAVE => Rect::new(x, a.y + 134, w, ALTO_CAMPO),
            fila::TODO | fila::TOKEN => Rect::new(x, a.y + 184, w, 26),
            fila::ERROR => Rect::new(x, abajo - 84, w, 18),
            fila::CANCELAR => Rect::new(a.right() as i32 - 24 - 250, abajo - 56, 110, 36),
            _ => aceptar,
        }
    }

    fn ubicar(&mut self, pantalla: Rect) {
        let a = Self::rect_en(pantalla);
        if self.area == Some(a) {
            return;
        }
        self.area = Some(a);
        for e in 0..TENSORES as u8 {
            let _ = self.d.poner_lugar(e, lugar(Self::rect_de(a, e)));
        }
    }

    fn bits(&self) -> u128 {
        let m = self.modo;
        let si = [m == ModoGit::Confirmar, m == ModoGit::Subir, m == ModoGit::Bajar, m != ModoGit::Confirmar, !self.error.is_empty()];
        si.iter().enumerate().fold(0, |b, (i, &s)| b | (s as u128) << i)
    }

    /// Un evento con el formulario abierto (es modal). `teclado` es el de la app.
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect, teclado: &Teclado) -> Option<AccionGit> {
        self.ubicar(pantalla);
        if let Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) = *ev {
            self.raton = p;
        }
        if matches!(ev, Evento::TeclaPresionada(codigo::ESC)) {
            return self.cancelar();
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, self.raton).con_teclado(*teclado), self.bits());
        let tomado = s.tomado;
        // Escribió (una tecla que tomó el campo, no Enter): el aviso de error ya no vale.
        if tomado && matches!(*ev, Evento::TeclaPresionada(k) if k != codigo::ENTER && k != codigo::KP_ENTER) {
            self.error = "";
        }
        let mut pedido = None;
        for &f in s.funciones() {
            match f {
                0 => pedido = self.aceptar(),
                1 => pedido = self.cancelar(),
                _ => self.todo = self.d.valor(fila::TODO).is_some_and(|v| v.piso() != 0),
            }
        }
        if pedido.is_some() {
            return pedido;
        }
        if !tomado && matches!(ev, Evento::TeclaPresionada(codigo::ENTER | codigo::KP_ENTER)) {
            return self.aceptar();
        }
        None
    }

    fn cancelar(&mut self) -> Option<AccionGit> {
        self.olvidar_clave();
        self.abierta = false;
        Some(AccionGit::Cancelar)
    }

    fn aceptar(&mut self) -> Option<AccionGit> {
        if self.modo == ModoGit::Confirmar && self.mensaje().texto().trim().is_empty() {
            self.error = "Escribí qué cambió (el mensaje del commit)";
            let _ = self.d.enfocar(fila::MENSAJE);
            return None;
        }
        self.abierta = false;
        Some(AccionGit::Aceptar)
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect, rama: &str) {
        self.ubicar(pantalla);
        let _ = self.d.poner_valor(fila::TODO, q(self.todo as i64));
        let b = self.bits();
        self.d.vuelta(&Entrada::en(self.raton.x as i64, self.raton.y as i64, Suceso::Nada), b);
        let mut t = [0u8; 160];
        let mut w = Escritor { b: &mut t, n: 0 };
        let _ = match self.modo {
            ModoGit::Confirmar => core::fmt::Write::write_fmt(&mut w, format_args!("Rama {rama} · {} archivo{} con cambios", self.cambios, if self.cambios == 1 { "" } else { "s" })),
            ModoGit::Subir => core::fmt::Write::write_fmt(&mut w, format_args!("Rama {rama} → el remoto (origin)")),
            ModoGit::Bajar => core::fmt::Write::write_fmt(&mut w, format_args!("El remoto (origin) → rama {rama}, solo si no hay que unir a mano")),
        };
        let n = w.n;
        let detalle = core::str::from_utf8(&t[..n]).unwrap_or("");
        dibujar_todos_con(s, p, &self.d, &[detalle, self.error], &DelFormulario { rojo: p.destructivo });
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_teclado::Distribucion;

    fn form() -> FormGit<'static> {
        FormGit::nuevo(std::vec![TensorWidget::nuevo(); TENSORES].leak())
    }

    const PANTALLA: Rect = Rect { x: 0, y: 0, w: 800, h: 500 };

    fn clic(f: &mut FormGit, t: &Teclado, p: Point2D) -> Option<AccionGit> {
        let m = f.procesar(&Evento::MouseMove(p), PANTALLA, t);
        let c = f.procesar(&Evento::MouseClick(p), PANTALLA, t);
        let s = f.procesar(&Evento::MouseSuelto(p), PANTALLA, t);
        m.or(c).or(s)
    }

    /// Confirmar: sin mensaje dice qué falta; lo escrito va al mensaje (no a la clave); la
    /// casilla cambia «todo»; Confirmar acepta.
    #[test]
    fn confirmar_pide_el_mensaje_y_la_casilla_cambia_todo() {
        let mut f = form();
        let t = Teclado::nuevo(Distribucion::Us);
        let a = FormGit::rect_en(PANTALLA);
        f.abrir_confirmar(2);
        assert_eq!(clic(&mut f, &t, FormGit::rect_de(a, fila::CONFIRMAR).centro()), None);
        assert!(!f.error.is_empty() && f.abierta, "sin mensaje no confirma");
        for k in [30, 53, 30] {
            f.procesar(&Evento::TeclaPresionada(k), PANTALLA, &t);
        }
        assert_eq!(f.mensaje().texto(), "a/a", "la «/» vale en el mensaje");
        assert!(f.error.is_empty(), "escribir borra el error");
        assert_eq!(f.clave_en(&mut [0u8; 16]), 0);
        let casilla = FormGit::rect_de(a, fila::TODO);
        clic(&mut f, &t, Point2D::new(casilla.x + 10, casilla.y + 13));
        assert!(!f.todo);
        assert_eq!(clic(&mut f, &t, FormGit::rect_de(a, fila::CONFIRMAR).centro()), Some(AccionGit::Aceptar));
        assert!(!f.abierta);
    }

    /// Subir: lo escrito va a la clave (con puntos); Esc cancela y la borra.
    #[test]
    fn la_clave_se_escribe_y_al_cancelar_se_borra() {
        let mut f = form();
        let t = Teclado::nuevo(Distribucion::Us);
        f.abrir(ModoGit::Subir);
        for k in [30, 31] {
            f.procesar(&Evento::TeclaPresionada(k), PANTALLA, &t);
        }
        let mut b = [0u8; 16];
        let n = f.clave_en(&mut b);
        assert_eq!(&b[..n], b"as");
        assert!(f.d.linea(fila::CLAVE).unwrap().oculto, "se ve como puntos");
        assert_eq!(f.procesar(&Evento::TeclaPresionada(codigo::ESC), PANTALLA, &t), Some(AccionGit::Cancelar));
        assert_eq!(f.clave_en(&mut b), 0);
        // Enter acepta (sin clave también).
        f.abrir(ModoGit::Bajar);
        assert_eq!(f.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA, &t), Some(AccionGit::Aceptar));
    }

    /// Cada modo muestra su título, su campo y su botón (guarda las imágenes con CAPTURAS).
    #[test]
    fn cada_modo_muestra_lo_suyo() {
        let mut f = form();
        let mut px = std::vec![0u32; 800 * 500];
        // SAFETY: el buffer mide 800 × 500 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 800, 500, 800, 16, 8, 0) };
        let p = Paleta::oscura();
        for (modo, nombre) in [(ModoGit::Confirmar, "confirmar"), (ModoGit::Subir, "subir")] {
            if modo == ModoGit::Confirmar {
                f.abrir_confirmar(3);
            } else {
                f.abrir(modo);
            }
            f.dibujar(&s, &p, PANTALLA, "main");
            let ve = |e: u8| f.d.tensor(e).is_some_and(|t| t.visible());
            let confirmar = modo == ModoGit::Confirmar;
            assert_eq!(ve(fila::TITULO_CONFIRMAR), confirmar);
            assert_eq!(ve(fila::MENSAJE), confirmar);
            assert_eq!(ve(fila::TODO), confirmar);
            assert_eq!(ve(fila::CONFIRMAR), confirmar);
            assert_eq!(ve(fila::CLAVE), !confirmar);
            assert_eq!(ve(fila::SUBIR), !confirmar);
            assert!(!ve(fila::BAJAR));
            if let Ok(d) = std::env::var("CAPTURAS") {
                rustgraph_png::guardar_surface_png(&std::format!("{d}/git-{nombre}-ide.png"), &s).ok();
            }
        }
    }
}
