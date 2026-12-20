//! **Los diálogos:** una caja en el medio de la pantalla que pide atención. Tres formas: un
//! mensaje (con un botón), una pregunta (con dos o tres botones: «¿Guardar los cambios?») y
//! pedir un texto (un campo y Aceptar / Cancelar). Enter elige el botón marcado, Escape cancela,
//! Tab pasa al botón siguiente. Mientras está abierto, la app no le pasa los eventos a lo demás.

use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use rustgraph_entrada_texto::Campo;
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const MAX_TITULO_DIALOGO: usize = 96;
pub const MAX_TEXTO_DIALOGO: usize = 512;
pub const MAX_BOTONES: usize = 3;
const ANCHO: i32 = 440;
const RELLENO: i32 = 18;
const ALTO_BOTON: i32 = 32;
const ALTO_RENGLON: i32 = 22;
/// Caracteres por renglón del texto.
/// Caracteres por renglón del texto.
pub const COLS: usize = 52;
/// Renglones del texto: lo que no entra no se abre.
pub const RENGLONES: usize = 10;

/// Qué pinta tiene (el ícono).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoDialogo {
    Informacion,
    Advertencia,
    Pregunta,
    Entrada,
}

/// Lo que respondió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Respuesta {
    /// Eligió el botón número tal (el 0 es el primero).
    Boton(usize),
    /// Escape o la «×»: no eligió.
    Cancelar,
}

pub struct Dialogo {
    abierto: bool,
    tipo: TipoDialogo,
    titulo: [u8; MAX_TITULO_DIALOGO],
    n_titulo: usize,
    texto: [u8; MAX_TEXTO_DIALOGO],
    n_texto: usize,
    botones: [&'static str; MAX_BOTONES],
    n_botones: usize,
    /// El botón marcado (el que elige Enter).
    marcado: usize,
    campo: Campo,
    /// El botón del ratón quedó apretado en el campo (moverse selecciona).
    apretado: bool,
    raton: Point2D,
    pub teclado: Teclado,
    pub fuente: Fuente,
}

impl Default for Dialogo {
    fn default() -> Self {
        Self::nuevo()
    }
}

fn copiar(destino: &mut [u8], t: &str) -> usize {
    destino[..t.len()].copy_from_slice(t.as_bytes());
    t.len()
}

/// Parte `t` en renglones de a lo sumo [`COLS`] caracteres (corta en el último blanco) y
/// llama a `f` con cada uno; devuelve cuántos son.
fn partir(t: &str, mut f: impl FnMut(usize, &str)) -> usize {
    let mut k = 0;
    for parrafo in t.split('\n') {
        let mut resto = parrafo;
        loop {
            let mut corte = resto.len();
            let mut blanco = None;
            for (n, (i, c)) in resto.char_indices().enumerate() {
                if n == COLS {
                    corte = blanco.unwrap_or(i);
                    break;
                }
                if c == ' ' {
                    blanco = Some(i);
                }
            }
            f(k, &resto[..corte]);
            k += 1;
            resto = resto[corte..].trim_start_matches(' ');
            if resto.is_empty() {
                break;
            }
        }
    }
    k
}

impl Dialogo {
    pub const fn nuevo() -> Self {
        Self {
            abierto: false,
            tipo: TipoDialogo::Informacion,
            titulo: [0; MAX_TITULO_DIALOGO],
            n_titulo: 0,
            texto: [0; MAX_TEXTO_DIALOGO],
            n_texto: 0,
            botones: [""; MAX_BOTONES],
            n_botones: 0,
            marcado: 0,
            campo: Campo::nuevo(),
            apretado: false,
            raton: Point2D::new(i32::MIN, i32::MIN),
            teclado: Teclado::nuevo(rustgraph_teclado::Distribucion::Us),
            fuente: Fuente::NORMAL,
        }
    }

    pub const fn abierto(&self) -> bool {
        self.abierto
    }

    pub fn cerrar(&mut self) {
        self.abierto = false;
    }

    /// Abre un diálogo con `botones` (de 1 a [`MAX_BOTONES`]; el primero queda marcado). Sin
    /// botones lleva «Aceptar». `false` (y no abre) si el título pasa de [`MAX_TITULO_DIALOGO`]
    /// bytes, el texto de [`MAX_TEXTO_DIALOGO`] o de [`RENGLONES`] renglones, o hay más de
    /// [`MAX_BOTONES`] botones: no se corta nada callado.
    #[must_use = "devuelve false si algo no entra y el diálogo no se abre"]
    pub fn abrir(&mut self, tipo: TipoDialogo, titulo: &str, texto: &str, botones: &[&'static str]) -> bool {
        let largo = texto.len() > MAX_TEXTO_DIALOGO || partir(texto, |_, _| ()) > RENGLONES;
        if titulo.len() > MAX_TITULO_DIALOGO || largo || botones.len() > MAX_BOTONES {
            return false;
        }
        self.tipo = tipo;
        self.n_titulo = copiar(&mut self.titulo, titulo);
        self.n_texto = copiar(&mut self.texto, texto);
        self.n_botones = botones.len().clamp(1, MAX_BOTONES);
        for (i, b) in botones.iter().take(MAX_BOTONES).enumerate() {
            self.botones[i] = b;
        }
        if botones.is_empty() {
            self.botones[0] = "Aceptar";
        }
        self.marcado = 0;
        self.apretado = false;
        self.abierto = true;
        self.campo.poner_foco(tipo == TipoDialogo::Entrada);
        true
    }

    /// Un mensaje con «Aceptar».
    #[must_use = "devuelve false si algo no entra"]
    pub fn mensaje(&mut self, titulo: &str, texto: &str) -> bool {
        self.abrir(TipoDialogo::Informacion, titulo, texto, &["Aceptar"])
    }

    /// Una pregunta con «Sí» y «No».
    #[must_use = "devuelve false si algo no entra"]
    pub fn confirmar(&mut self, titulo: &str, texto: &str) -> bool {
        self.abrir(TipoDialogo::Pregunta, titulo, texto, &["Sí", "No"])
    }

    /// Pide un texto (con `inicial` ya escrito y seleccionado). `false` (y no abre) si algo no
    /// entra, también `inicial` en el campo.
    #[must_use = "devuelve false si algo no entra"]
    pub fn entrada(&mut self, titulo: &str, texto: &str, inicial: &str) -> bool {
        if rustgraph_entrada_texto::cabe(inicial, false).is_err() {
            return false;
        }
        if !self.abrir(TipoDialogo::Entrada, titulo, texto, &["Aceptar", "Cancelar"]) {
            return false;
        }
        self.campo.vaciar();
        let entro = self.campo.con_texto(inicial);
        self.campo.seleccionar_todo();
        entro.is_ok()
    }

    /// Lo escrito en el campo (en un diálogo de entrada).
    pub fn texto_escrito(&self) -> &str {
        self.campo.texto()
    }

    // ── Lugares ──────────────────────────────────────────────────────

    /// Los renglones del texto (cortando en blancos y en los saltos).
    fn renglones(&self, f: impl FnMut(usize, &str)) {
        let t = core::str::from_utf8(&self.texto[..self.n_texto]).unwrap_or("");
        partir(t, f);
    }

    fn n_renglones(&self) -> i32 {
        let mut n = 0;
        self.renglones(|_, _| n += 1);
        n
    }

    /// El recuadro de la caja, centrado en la pantalla.
    fn caja(&self, pantalla: Rect) -> Rect {
        let campo = if self.tipo == TipoDialogo::Entrada { 40 } else { 0 };
        let h = RELLENO + 28 + self.n_renglones() * ALTO_RENGLON + campo + 16 + ALTO_BOTON + RELLENO;
        let w = ANCHO.min(pantalla.w as i32 - 20);
        Rect::new(pantalla.x + (pantalla.w as i32 - w) / 2, pantalla.y + (pantalla.h as i32 - h) / 3, w as u32, h as u32)
    }

    fn rect_campo(&self, caja: Rect) -> Rect {
        let y = caja.y + RELLENO + 28 + self.n_renglones() * ALTO_RENGLON + 4;
        Rect::new(caja.x + RELLENO, y, (caja.w as i32 - 2 * RELLENO) as u32, 32)
    }

    /// Los botones, de derecha a izquierda (el primero a la derecha).
    fn rect_boton(&self, caja: Rect, i: usize) -> Rect {
        let w = 110;
        let x = caja.x + caja.w as i32 - RELLENO - (i as i32 + 1) * (w + 8) + 8;
        Rect::new(x, caja.y + caja.h as i32 - RELLENO - ALTO_BOTON, w as u32, ALTO_BOTON as u32)
    }

    fn rect_cerrar(caja: Rect) -> Rect {
        Rect::new(caja.x + caja.w as i32 - 32, caja.y + 8, 22, 22)
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Un evento con el diálogo abierto (`pantalla`: el área donde se centra). Devuelve si hay que
    /// redibujar y, si respondió, qué (y el diálogo se cierra).
    pub fn procesar(&mut self, ev: &Evento, pantalla: Rect) -> (bool, Option<Respuesta>) {
        if !self.abierto {
            return (false, None);
        }
        let caja = self.caja(pantalla);
        let r = match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                // Solo con el botón apretado en el campo: moverse sin apretar no toca la selección.
                if self.tipo == TipoDialogo::Entrada && self.apretado {
                    self.campo.arrastrar_a(p, self.rect_campo(caja));
                }
                (true, None)
            }
            Evento::MouseSuelto(_) => {
                self.apretado = false;
                (false, None)
            }
            Evento::MouseClick(p) => {
                if Self::rect_cerrar(caja).contains(p) {
                    (true, Some(Respuesta::Cancelar))
                } else if let Some(i) = (0..self.n_botones).find(|&i| self.rect_boton(caja, i).contains(p)) {
                    (true, Some(Respuesta::Boton(i)))
                } else {
                    if self.tipo == TipoDialogo::Entrada && self.rect_campo(caja).contains(p) {
                        self.campo.clic(p, self.rect_campo(caja));
                        self.apretado = true;
                    }
                    (true, None)
                }
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                match k {
                    codigo::ESC => (true, Some(Respuesta::Cancelar)),
                    codigo::ENTER | codigo::KP_ENTER => (true, Some(Respuesta::Boton(self.marcado))),
                    codigo::TAB => {
                        let n = self.n_botones;
                        self.marcado = if self.teclado.mayus { (self.marcado + n - 1) % n } else { (self.marcado + 1) % n };
                        (true, None)
                    }
                    _ if self.tipo == TipoDialogo::Entrada => (self.campo.procesar_tecla_con(k, &self.teclado), None),
                    codigo::IZQUIERDA => {
                        self.marcado = (self.marcado + 1).min(self.n_botones - 1);
                        (true, None)
                    }
                    codigo::DERECHA => {
                        self.marcado = self.marcado.saturating_sub(1);
                        (true, None)
                    }
                    _ => (false, None),
                }
            }
            _ => (false, None),
        };
        if r.1.is_some() {
            self.abierto = false;
        }
        r
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Dibuja el diálogo (oscurece lo de atrás) en el medio de `pantalla`.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, pantalla: Rect, momento_ns: u64) {
        if !self.abierto {
            return;
        }
        // Lo de atrás, oscurecido (cada píxel, mezclado con negro).
        let s = &s.con_recorte(pantalla);
        let b = s.bounds();
        for y in b.y..b.y + b.h as i32 {
            for x in b.x..b.x + b.w as i32 {
                s.blend_pixel(x, y, rustgraph_render::Rgb::new(0, 0, 0), 110);
            }
        }
        let caja = self.caja(pantalla);
        s.fill_rounded_rect(Rect::new(caja.x + 2, caja.y + 4, caja.w, caja.h), 10, rustgraph_render::Rgb::new(0, 0, 0));
        s.fill_rounded_rect(caja, 10, p.fondo);
        s.stroke_rounded_rect(caja, 10, 1, p.borde());
        // El ícono, el título y la «×».
        let icono = match self.tipo {
            TipoDialogo::Informacion | TipoDialogo::Entrada => Icono::Info,
            TipoDialogo::Advertencia => Icono::Advertencia,
            TipoDialogo::Pregunta => Icono::Info,
        };
        let color_icono = if self.tipo == TipoDialogo::Advertencia { p.destructivo } else { p.acento };
        icono.dibujar(s, caja.x + RELLENO, caja.y + RELLENO, 22, color_icono);
        let titulo = core::str::from_utf8(&self.titulo[..self.n_titulo]).unwrap_or("");
        let negrita = Fuente::NEGRITA;
        dibujar_texto_con(s, caja.x + RELLENO + 30, caja.y + RELLENO + 2, titulo, &negrita, p.texto);
        let c = Self::rect_cerrar(caja);
        if c.contains(self.raton) {
            s.fill_rounded_rect(c, 4, mezclar(p.texto, p.fondo, 40));
        }
        Icono::Cerrar.dibujar(s, c.x + 3, c.y + 3, 16, p.texto_tenue);
        // El texto.
        let y0 = caja.y + RELLENO + 28;
        let fuente = self.fuente;
        self.renglones(|k, t| dibujar_texto_con(s, caja.x + RELLENO, y0 + k as i32 * ALTO_RENGLON, t, &fuente, p.texto));
        // El campo.
        if self.tipo == TipoDialogo::Entrada {
            let rc = self.rect_campo(caja);
            self.campo.dibujar(s, p, rc, momento_ns, "");
        }
        // Los botones: el marcado, con el acento.
        for i in 0..self.n_botones {
            let r = self.rect_boton(caja, i);
            let marcado = i == self.marcado;
            let fondo = if marcado { p.acento } else if r.contains(self.raton) { p.control_hover() } else { p.control() };
            s.fill_rounded_rect(r, 6, fondo);
            let t = self.botones[i];
            let w = ancho_texto_con(t, &self.fuente) as i32;
            let color = if marcado { p.sobre_acento } else { p.texto };
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + (ALTO_BOTON - self.fuente.alto as i32) / 2, t, &self.fuente, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    const PANTALLA: Rect = Rect::new(0, 0, 1000, 700);

    #[test]
    fn mensaje_y_pregunta() {
        let mut d = Dialogo::nuevo();
        assert!(d.mensaje("Listo", "El programa se guardó."));
        assert!(d.abierto());
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA).1, Some(Respuesta::Boton(0)));
        assert!(!d.abierto());
        // Pregunta de tres botones: Tab marca el siguiente; un clic en «Cancelar».
        assert!(d.abrir(TipoDialogo::Advertencia, "Cambios sin guardar", "¿Guardar «pieza.nc» antes de cerrar?", &["Guardar", "No guardar", "Cancelar"]));
        d.procesar(&Evento::TeclaPresionada(codigo::TAB), PANTALLA);
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA).1, Some(Respuesta::Boton(1)));
        assert!(d.confirmar("Borrar", "¿Seguro?"));
        let caja = d.caja(PANTALLA);
        let b = d.rect_boton(caja, 1);
        let p = Point2D::new(b.x + 5, b.y + 5);
        assert_eq!(d.procesar(&Evento::MouseClick(p), PANTALLA).1, Some(Respuesta::Boton(1)));
        // Escape y la «×».
        assert!(d.confirmar("Borrar", "¿Seguro?"));
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ESC), PANTALLA).1, Some(Respuesta::Cancelar));
        assert!(d.confirmar("Borrar", "¿Seguro?"));
        let c = Dialogo::rect_cerrar(d.caja(PANTALLA));
        assert_eq!(d.procesar(&Evento::MouseClick(Point2D::new(c.x + 3, c.y + 3)), PANTALLA).1, Some(Respuesta::Cancelar));
        // Cerrado no responde.
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA), (false, None));
    }

    #[test]
    fn pedir_un_texto() {
        let mut d = Dialogo::nuevo();
        assert!(!d.entrada("Renombrar", "El nombre nuevo:", "ma\u{7}ana.nc"), "una letra de control no va");
        assert!(!d.abierto());
        assert!(d.entrada("Renombrar", "El nombre nuevo:", "ma\u{f1}ana.nc"), "con eñe entra");
        assert_eq!(d.texto_escrito(), "ma\u{f1}ana.nc");
        assert!(d.entrada("Renombrar", "El nombre nuevo del archivo:", "pieza.nc"));
        assert_eq!(d.texto_escrito(), "pieza.nc");
        // Escribir reemplaza lo seleccionado.
        for k in [25, 18, 46, 24] {
            d.procesar(&Evento::TeclaPresionada(k), PANTALLA); // p e c o
            d.procesar(&Evento::TeclaLiberada(k), PANTALLA);
        }
        assert_eq!(d.texto_escrito(), "peco");
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ENTER), PANTALLA).1, Some(Respuesta::Boton(0)));
        assert_eq!(d.texto_escrito(), "peco");
    }

    #[test]
    fn moverse_sin_apretar_no_toca_la_seleccion() {
        let mut d = Dialogo::nuevo();
        assert!(d.entrada("Renombrar", "El nombre nuevo del archivo:", "pieza.nc"));
        let caja = d.caja(PANTALLA);
        let rc = d.rect_campo(caja);
        let antes = d.campo.partes();
        // Pasar el puntero por el campo y por los botones, sin apretar: todo sigue elegido.
        for p in [{ let b = d.rect_boton(caja, 1); Point2D::new(b.x + 10, b.y + 10) }, Point2D::new(rc.x + 5, rc.y + 10)] {
            d.procesar(&Evento::MouseMove(p), PANTALLA);
        }
        assert_eq!(d.campo.partes(), antes, "la falla de antes: moverse elegía");
        // Apretado en el campo, moverse elige; soltado, ya no.
        d.procesar(&Evento::MouseClick(Point2D::new(rc.x + 12, rc.y + 10)), PANTALLA);
        d.procesar(&Evento::MouseMove(Point2D::new(rc.x + 40, rc.y + 10)), PANTALLA);
        let elegido = d.campo.partes();
        assert_ne!(elegido.cursor, elegido.ancla);
        d.procesar(&Evento::MouseSuelto(Point2D::new(rc.x + 40, rc.y + 10)), PANTALLA);
        d.procesar(&Evento::MouseMove(Point2D::new(rc.x + 90, rc.y + 10)), PANTALLA);
        assert_eq!(d.campo.partes(), elegido);
    }

    #[test]
    fn texto_largo_y_dibujo() {
        let mut d = Dialogo::nuevo();
        // Lo que no entra lo dice y no abre: bytes de más, renglones de más, botones de más.
        assert!(!d.mensaje("Mucho texto", &"palabra ".repeat(100)));
        assert!(!d.mensaje("Mucho texto", &"a\n".repeat(RENGLONES + 1)));
        assert!(!d.abrir(TipoDialogo::Pregunta, "t", "x", &["1", "2", "3", "4"]));
        assert!(!d.abierto());
        // Lo justo entra entero.
        let largo = "palabra ".repeat(60);
        assert!(d.mensaje("Mucho texto", &largo));
        let mut n = 0;
        d.renglones(|_, t| {
            assert!(t.chars().count() <= COLS);
            n += 1;
        });
        assert_eq!(n, RENGLONES);
        let (w, h) = (1000u32, 700u32);
        let mut px = std::vec![0x00808080u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        d.dibujar(&s, &Paleta::oscura(), PANTALLA, 0);
        // Lo de atrás quedó más oscuro.
        assert!(px[5] < 0x00808080);
    }
}
