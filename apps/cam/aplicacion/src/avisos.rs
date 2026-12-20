//! Los avisos y las preguntas del CAM: el diálogo del catálogo (`dialogo`), declarado en
//! [`AVISOS`]. Cada clase es una fila con su título y sus botones: el mensaje y el error con
//! «Aceptar», y las dos preguntas con su «sí» y «Cancelar». El título de un mensaje cambia con
//! lo que se avisa: lo da el CAM al abrirlo y vuelve al dibujar (el título de la fila queda
//! para cuando no da ninguno).
//!
//! El primer botón va a la función «si» y el segundo, Escape o la «×» a «no». Enter contesta el
//! botón marcado (al abrir, el primero: como antes, Enter es sí).

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, icono, widget};
use rustgraph_logica::dialogo::{partir, MAX_TEXTO, RENGLONES};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use componentes::teclado::Teclado;

/// Un aviso con «Aceptar».
pub const MENSAJE: u8 = 0;
/// Un error con «Aceptar» (con el ícono de advertencia).
pub const ERROR: u8 = 1;
/// Los cambios sin guardar: «Descartar» o «Cancelar».
pub const DESCARTAR: u8 = 2;
/// El archivo ya existe: «Reemplazar» o «Cancelar».
pub const REEMPLAZAR: u8 = 3;

const N: usize = 4;
const OPCIONES: usize = 6;
/// Donde se declaran: una pantalla cualquiera; al abrir, cada uno pasa a la de verdad.
const PANTALLA: [Q64; 4] = [Q64(0), Q64(0), Q64(1280 << 64), Q64(800 << 64)];
/// El título más largo que se guarda (en bytes; uno más largo se corta en una letra entera).
pub const MAX_TITULO: usize = 64;
/// Lo que se agrega al texto que no entra.
const SIGUE: &str = "…";

const FUNCIONES: [&str; 2] = ["si", "no"];
const SI: u16 = 0;

/// La tabla de los avisos del CAM.
pub static AVISOS: Relaciones<N, OPCIONES> = {
    let mut r = Relaciones::nueva();
    let filas: [(&str, &[&str], bool); N] = [
        ("Aviso", &["Aceptar"], false),
        ("Error", &["Aceptar"], true),
        ("Cambios sin guardar", &["Descartar", "Cancelar"], false),
        ("Reemplazar archivo", &["Reemplazar", "Cancelar"], false),
    ];
    let mut i = 0;
    while i < N {
        let (titulo, botones, advertencia) = filas[i];
        declarar(r.agregar(widget::DIALOGO, titulo, Lugar::En(PANTALLA), ""));
        let mut b = 0;
        while b < botones.len() {
            declarar(r.opcion(Opcion::nueva(botones[b], FUNCIONES[b])));
            b += 1;
        }
        declarar(r.al(aviso::CERRAR, "no"));
        if advertencia {
            declarar(r.icono(icono::ADVERTENCIA));
        }
        i += 1;
    }
    r
};

/// Los avisos del CAM, con el título y el texto del que está abierto.
pub struct Avisos {
    d: Director<'static, [TensorWidget; N], N, OPCIONES>,
    titulo: [u8; MAX_TITULO],
    largo_titulo: usize,
    texto: [u8; MAX_TEXTO],
    largo: usize,
    abierto: Option<u8>,
}

impl Avisos {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija y la prueban las
    /// pruebas): lo dice y para.
    pub fn nuevos() -> Avisos {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [PANTALLA[2], PANTALLA[3]] };
        let d = match Director::cargar(&AVISOS, &app, core::array::from_fn(|_| TensorWidget::nuevo())) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("los avisos del CAM no se pudieron cargar: {t}")
            }
        };
        Avisos { d, titulo: [0; MAX_TITULO], largo_titulo: 0, texto: [0; MAX_TEXTO], largo: 0, abierto: None }
    }

    /// Abre el aviso `e` con este título y este texto, en el medio de `pantalla`. Un texto que
    /// no entra en la caja (más de [`MAX_TEXTO`] bytes o de [`RENGLONES`] renglones) se corta en
    /// la última letra que entra y lleva «…». `false` si no se pudo poner en la pantalla: no
    /// abre nada.
    pub fn abrir(&mut self, e: u8, titulo: &str, texto: &str, pantalla: Rect) -> bool {
        let lugar = [Q64::de_entero(pantalla.x as i64), Q64::de_entero(pantalla.y as i64), Q64::de_entero(pantalla.w as i64), Q64::de_entero(pantalla.h as i64)];
        if self.d.poner_lugar(e, lugar).is_err() {
            return false;
        }
        let largo = que_entra(texto, &mut self.texto);
        let Ok(t) = core::str::from_utf8(&self.texto[..largo]) else { return false };
        if self.d.abrir_dialogo(e, t).is_err() {
            return false;
        }
        if let Some(a) = self.abierto.filter(|&a| a != e) {
            let _ = self.d.cerrar_dialogo(a);
        }
        self.largo = largo;
        self.largo_titulo = cortar(titulo, MAX_TITULO).len();
        self.titulo[..self.largo_titulo].copy_from_slice(&titulo.as_bytes()[..self.largo_titulo]);
        self.abierto = Some(e);
        true
    }

    /// ¿Hay uno abierto?
    pub fn abierto(&self) -> bool {
        self.abierto.is_some()
    }

    /// El que está abierto.
    pub fn cual(&self) -> Option<u8> {
        self.abierto
    }

    /// Lo cierra sin contestar.
    pub fn cerrar(&mut self) {
        if let Some(e) = self.abierto.take() {
            let _ = self.d.cerrar_dialogo(e);
        }
    }

    /// El texto que se ve (el del último que se abrió).
    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.texto[..self.largo]).unwrap_or("")
    }

    /// El título que se ve (el del último que se abrió).
    pub fn titulo(&self) -> &str {
        core::str::from_utf8(&self.titulo[..self.largo_titulo]).unwrap_or("")
    }

    /// Le pasa el suceso al que está abierto (lo toma todo: lo de abajo no ve nada). Dice si
    /// cambió algo de lo que se ve y la respuesta: `Some(true)` con el primer botón,
    /// `Some(false)` con el segundo, Escape o la «×».
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> (bool, Option<bool>) {
        let Some(e) = self.abierto else { return (false, None) };
        let antes = self.d.tensor(e).cloned();
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), 0);
        let r = s.funciones().last().map(|&f| f == SI);
        if !self.d.dialogo_abierto(e) {
            self.abierto = None;
        }
        (r.is_some() || antes.as_ref() != self.d.tensor(e), r)
    }

    /// Dibuja el que está abierto, encima de todo.
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        if let Some(e) = self.abierto {
            rustgraph_interfaz::capas::dibujar_uno_con(s, p, &self.d, e, &[], &[self.texto(), self.titulo()].as_slice());
        }
    }

    /// El director (para leer los tensores en las pruebas).
    pub fn director(&self) -> &Director<'static, [TensorWidget; N], N, OPCIONES> {
        &self.d
    }
}

impl Default for Avisos {
    fn default() -> Self {
        Self::nuevos()
    }
}

/// Lo más largo del principio de `t` que mide a lo sumo `n` bytes, sin partir una letra.
fn cortar(t: &str, n: usize) -> &str {
    if t.len() <= n {
        return t;
    }
    let mut i = n;
    while !t.is_char_boundary(i) {
        i -= 1;
    }
    &t[..i]
}

/// Copia en `b` lo que entra de `t` en la caja: todo si entra; si no, lo más largo del
/// principio que entra con «…» al final. Devuelve cuántos bytes copió.
fn que_entra(t: &str, b: &mut [u8; MAX_TEXTO]) -> usize {
    if t.len() <= MAX_TEXTO && partir(t, |_, _| ()) <= RENGLONES {
        b[..t.len()].copy_from_slice(t.as_bytes());
        return t.len();
    }
    let mut corte = cortar(t, MAX_TEXTO - SIGUE.len());
    loop {
        let n = corte.len();
        b[..n].copy_from_slice(corte.as_bytes());
        b[n..n + SIGUE.len()].copy_from_slice(SIGUE.as_bytes());
        let junto = core::str::from_utf8(&b[..n + SIGUE.len()]).unwrap_or("");
        if partir(junto, |_, _| ()) <= RENGLONES || corte.is_empty() {
            return n + SIGUE.len();
        }
        let mut i = n - 1;
        while !corte.is_char_boundary(i) {
            i -= 1;
        }
        corte = &corte[..i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use componentes::teclado::{codigo, Distribucion};
    use rustgraph_logica::dialogo as dl;
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 800);

    fn centro(r: [i64; 4]) -> Point2D {
        Point2D::new((r[0] + r[2] / 2) as i32, (r[1] + r[3] / 2) as i32)
    }

    #[test]
    fn cada_uno_abre_y_contesta() {
        let t = Teclado::nuevo(Distribucion::Us);
        let p0 = Point2D::new(0, 0);
        for e in 0..N as u8 {
            let pregunta = e >= DESCARTAR;
            // Enter: el primero (sí).
            let mut a = Avisos::nuevos();
            assert!(!a.abierto());
            assert!(a.abrir(e, "Guardado", "Se guardó «pieza.nc».", PANT));
            assert_eq!(a.cual(), Some(e));
            assert_eq!(a.procesar(&Evento::TeclaPresionada(codigo::ENTER), p0, &t), (true, Some(true)));
            assert!(!a.abierto(), "contestado, se cierra");
            assert_eq!(a.procesar(&Evento::TeclaPresionada(codigo::ENTER), p0, &t), (false, None), "cerrado no contesta");
            // Escape y la «×»: no.
            assert!(a.abrir(e, "", "¿Seguro?", PANT));
            assert_eq!(a.procesar(&Evento::TeclaPresionada(codigo::ESC), p0, &t), (true, Some(false)));
            assert!(a.abrir(e, "", "¿Seguro?", PANT));
            let caja = dl::caja(a.director().tensor(e).unwrap());
            let x = centro(dl::cerrar(caja));
            assert_eq!(a.procesar(&Evento::MouseClick(x), x, &t), (true, Some(false)));
            // Con el puntero: el primer botón es sí; el segundo, en las preguntas, no.
            assert!(a.abrir(e, "", "¿Seguro?", PANT));
            let b0 = centro(dl::boton(caja, 0));
            let (cambio, r) = a.procesar(&Evento::MouseMove(b0), b0, &t);
            assert!(cambio, "el botón bajo el puntero se resalta: hay que dibujar");
            assert_eq!(r, None);
            assert_eq!(a.procesar(&Evento::MouseMove(b0), b0, &t), (false, None), "sin cambio no pide dibujar");
            assert_eq!(a.procesar(&Evento::MouseClick(b0), b0, &t), (true, Some(true)));
            if pregunta {
                assert!(a.abrir(e, "", "¿Seguro?", PANT));
                let b1 = centro(dl::boton(caja, 1));
                assert_eq!(a.procesar(&Evento::MouseClick(b1), b1, &t), (true, Some(false)));
            }
            // Un clic afuera no contesta ni lo cierra.
            assert!(a.abrir(e, "", "¿Seguro?", PANT));
            let afuera = Point2D::new(5, 5);
            assert_eq!(a.procesar(&Evento::MouseClick(afuera), afuera, &t).1, None);
            assert!(a.abierto());
        }
    }

    #[test]
    fn el_titulo_es_el_que_da_el_cam() {
        let mut a = Avisos::nuevos();
        assert!(a.abrir(MENSAJE, "Red", "Se enviaron 120 líneas.", PANT));
        assert_eq!(a.titulo(), "Red");
        assert_eq!(a.texto(), "Se enviaron 120 líneas.");
        let largo = "ñ".repeat(40);
        assert!(a.abrir(ERROR, &largo, "x", PANT));
        assert_eq!(a.titulo(), "ñ".repeat(32), "se corta en una letra entera");
        // Se ve el título que da el CAM, no el de la fila.
        let pintar = |a: &Avisos, p: &Paleta| {
            let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
            a.dibujar(&s, p);
            px
        };
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut uno = Avisos::nuevos();
            let mut otro = Avisos::nuevos();
            assert!(uno.abrir(MENSAJE, "Red", "Listo.", PANT));
            assert!(otro.abrir(MENSAJE, "Archivo", "Listo.", PANT));
            let (x, y) = (pintar(&uno, &p), pintar(&otro, &p));
            assert!(x != y, "el título cambia lo que se ve");
            assert!(otro.abrir(MENSAJE, "Aviso", "Listo.", PANT));
            let z = pintar(&otro, &p);
            assert!(otro.abrir(MENSAJE, "", "Listo.", PANT));
            assert!(pintar(&otro, &p) == z, "sin título, el de la fila");
            let vacio = std::vec![0u32; (PANT.w * PANT.h) as usize];
            otro.procesar(&Evento::TeclaPresionada(codigo::ESC), Point2D::new(0, 0), &Teclado::nuevo(Distribucion::Us));
            assert!(pintar(&otro, &p) == vacio, "cerrado no se dibuja");
        }
    }

    #[test]
    fn el_texto_que_no_entra_se_corta_y_lo_dice() {
        let mut a = Avisos::nuevos();
        let largo = "palabra ".repeat(100);
        assert!(a.abrir(MENSAJE, "", &largo, PANT));
        assert!(a.texto().ends_with(SIGUE), "{}", a.texto());
        assert!(largo.starts_with(&a.texto()[..a.texto().len() - SIGUE.len()]));
        assert!(partir(a.texto(), |_, _| ()) <= RENGLONES);
        let renglones = "uno\n".repeat(20);
        assert!(a.abrir(MENSAJE, "", &renglones, PANT));
        assert_eq!(partir(a.texto(), |_, _| ()), RENGLONES);
        assert!(a.texto().ends_with(SIGUE));
        let acentos = "á".repeat(400);
        assert!(a.abrir(MENSAJE, "", &acentos, PANT));
        assert!(a.texto().len() <= MAX_TEXTO && a.texto().ends_with(SIGUE));
    }

    #[test]
    fn en_una_pantalla_grande_tambien_entra() {
        let mut a = Avisos::nuevos();
        let grande = Rect::new(0, 0, 3840, 2160);
        assert!(a.abrir(REEMPLAZAR, "", "¿Reemplazar «pieza.nc»?", grande));
        let caja = dl::caja(a.director().tensor(REEMPLAZAR).unwrap());
        assert_eq!(caja[0] + caja[2] / 2, 1920, "en el medio");
    }
}
