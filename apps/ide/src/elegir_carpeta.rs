//! El diálogo para elegir una carpeta (abrir un proyecto, dónde crear uno): un widget del
//! catálogo (`archivos`), declarado en [`ELEGIR_CARPETA`]. Es una vista que, abierta, tapa todo:
//! el tensor lleva si está abierto, dónde y que todo suceso es suyo (aviso «entrada»); su
//! contenido es el `DialogoArchivo` de siempre, con la memoria que da `main` (lee las carpetas,
//! guarda los nombres), que lo atiende y lo dibuja.

use bus::Evento;
use core::cell::RefCell;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_interfaz::{DialogoArchivo, RespuestaDialogo};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

/// Donde se declara: un lugar cualquiera; al abrirlo pasa al de verdad.
const LUGAR: [Q64; 4] = [Q64(0), Q64(0), Q64(720 << 64), Q64(480 << 64)];

/// El diálogo para elegir una carpeta.
pub static ELEGIR_CARPETA: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ARCHIVOS, "Elegir carpeta", Lugar::En(LUGAR), ""));
    declarar(r.al(aviso::ENTRADA, "al_dialogo"));
    r
};

const FUNCIONES: [&str; 1] = ["al_dialogo"];

/// El tensor del diálogo (su contenido lo guarda el IDE).
pub struct ElegirCarpeta {
    d: Director<'static, [TensorWidget; 1], 1, 0>,
    lugar: Rect,
}

impl ElegirCarpeta {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo() -> ElegirCarpeta {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [LUGAR[2], LUGAR[3]] };
        let d = match Director::cargar(&ELEGIR_CARPETA, &app, [TensorWidget::nuevo()]) {
            Ok(d) => d,
            // La tabla es fija y la prueban las pruebas: si falla acá es una falla del IDE.
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el diálogo de carpetas no se pudo cargar: {t}")
            }
        };
        ElegirCarpeta { d, lugar: Rect::new(0, 0, 720, 480) }
    }

    /// Lo muestra en `lugar` (el contenido ya preparado: `abrir_en`). `false` si no se pudo poner
    /// ahí: no abre.
    pub fn abrir(&mut self, lugar: Rect) -> bool {
        let q = |v: i64| Q64::de_entero(v);
        if self.d.poner_lugar(0, [q(lugar.x as i64), q(lugar.y as i64), q(lugar.w as i64), q(lugar.h as i64)]).is_err() {
            return false;
        }
        self.lugar = lugar;
        self.d.abrir_archivos(0, true)
    }

    /// ¿Está abierto?
    pub fn abierto(&self) -> bool {
        self.d.dialogo_abierto(0)
    }

    /// Le pasa el suceso: abierto, todo es suyo y va a su contenido. Dice la respuesta si se
    /// contestó (y entonces se cierra).
    pub fn procesar(&mut self, archivos: &mut DialogoArchivo, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<RespuestaDialogo> {
        if !self.abierto() {
            return None;
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), 0);
        let mut r = None;
        if s.funciones().contains(&0) {
            r = archivos.procesar(ev, self.lugar).1;
        }
        if r.is_some() {
            let _ = self.d.abrir_archivos(0, false);
        }
        r
    }

    /// Lo dibuja si está abierto (su contenido, en su lugar).
    pub fn dibujar(&self, archivos: &mut DialogoArchivo, s: &Surface, p: &Paleta) {
        let contenido = Contenido(RefCell::new(archivos));
        rustgraph_interfaz::capas::dibujar_todos_con(s, p, &self.d, &[], &contenido);
    }
}

impl Default for ElegirCarpeta {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// El contenido: el diálogo de siempre lo dibuja en el lugar que da el director.
struct Contenido<'a, 'b>(RefCell<&'a mut DialogoArchivo<'b>>);

impl Renglones for Contenido<'_, '_> {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        self.0.borrow_mut().dibujar(s, p, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_interfaz::archivos::{Entrada as EntradaArchivo, BANCO_NOMBRES, MAX_ENTRADAS};
    use rustgraph_interfaz::ModoDialogo;
    use rustgraph_teclado::{codigo, Distribucion};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1000, 700);
    const LUGAR: Rect = Rect::new(140, 110, 720, 480);

    fn dialogo() -> DialogoArchivo<'static> {
        let nombres = std::vec![0u8; BANCO_NOMBRES].leak();
        let entradas = std::vec![EntradaArchivo::default(); MAX_ENTRADAS].leak();
        let mut a = DialogoArchivo::nuevo(ModoDialogo::Carpeta, "Abrir carpeta de proyecto", nombres, entradas);
        let _ = a.abrir_en(env!("CARGO_MANIFEST_DIR").as_bytes());
        a
    }

    #[test]
    fn se_ve_como_el_de_antes_y_contesta() {
        let pintar = |p: &Paleta, f: &mut dyn FnMut(&Surface)| {
            let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
            s.fill_rect(PANT, p.escritorio);
            f(&s);
            px
        };
        let t = Teclado::nuevo(Distribucion::Us);
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut viejo = dialogo();
            let mut nuevo = dialogo();
            let mut e = ElegirCarpeta::nuevo();
            assert!(!e.abierto());
            assert_eq!(e.procesar(&mut nuevo, &Evento::TeclaPresionada(codigo::ESC), Point2D::new(0, 0), &t), None, "cerrado no contesta");
            assert!(e.abrir(LUGAR) && e.abierto());
            // Abajo una vez (la lista), y se dibujan igual.
            let ev = Evento::TeclaPresionada(codigo::ABAJO);
            viejo.procesar(&ev, LUGAR);
            assert_eq!(e.procesar(&mut nuevo, &ev, Point2D::new(0, 0), &t), None);
            let a = pintar(&p, &mut |s| viejo.dibujar(s, &p, LUGAR));
            let b = pintar(&p, &mut |s| e.dibujar(&mut nuevo, s, &p));
            assert!(a == b, "el diálogo de carpetas del catálogo se ve como el de antes");
            // Escape: cancelar, y se cierra (ya no se dibuja).
            let r = e.procesar(&mut nuevo, &Evento::TeclaPresionada(codigo::ESC), Point2D::new(0, 0), &t);
            assert_eq!(r, Some(RespuestaDialogo::Cancelar));
            assert!(!e.abierto());
            let vacio = pintar(&p, &mut |_| {});
            assert!(pintar(&p, &mut |s| e.dibujar(&mut nuevo, s, &p)) == vacio, "cerrado no se dibuja");
        }
    }
}
