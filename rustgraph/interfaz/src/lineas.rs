//! **Los campos de una línea de un formulario**, llevados por el director: la app declara sus
//! campos (`widget::LINEA`, cada uno con su marcador como etiqueta y su aviso «aceptar») en unas
//! [`Relaciones`] fijas, y [`Lineas`] los carga, los coloca donde los pone el formulario, les pasa
//! los sucesos con el teclado de la app y los dibuja. El texto de cada campo vive en su tensor
//! (hasta 255 bytes de UTF-8, con acentos, eñes y teclas muertas).
//!
//! Lo demás del formulario (sus botones propios, una lista de resultados) sigue siendo suyo: el
//! foco entre los campos y lo suyo lo lleva el formulario. Por eso Tab no va a los campos: lo
//! decide el formulario (`Lineas::evento` devuelve que no lo tomó).
//!
//! ```ignore
//! static CAMPOS: Relaciones<2, 0> = {
//!     let mut r = Relaciones::nueva();
//!     let q = Q64::de_entero;
//!     declarar(r.agregar(widget::LINEA, "Buscar", Lugar::En([q(0), q(0), q(60), q(34)]), ""));
//!     declarar(r.al(aviso::ACEPTAR, "aceptar"));
//!     declarar(r.agregar(widget::LINEA, "Reemplazar", Lugar::En([q(0), q(0), q(60), q(34)]), ""));
//!     declarar(r.al(aviso::ACEPTAR, "aceptar"));
//!     r
//! };
//! let mut l = LineasFijas::cargar(&CAMPOS);      // pocos: sus tensores, adentro
//! let mut m = Lineas::cargar_en(&MUCHOS, memoria); // muchos: en la memoria que da `main`
//! l.colocar(0, rect_buscar);
//! let en = l.evento(&ev, puntero, &teclado);   // en.aceptado == Some(0): Enter en «Buscar»
//! l.dibujar(s, p, 0);
//! ```

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_logica::{Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};

/// La única función adonde llevan los campos: «aceptar» (Enter).
const FUNCIONES: [&str; 1] = ["aceptar"];

/// `N` campos de una línea sin marcador (el formulario lo da al dibujar, con
/// [`Lineas::dibujar_en`]), cada uno con su «aceptar»: `static CAMPOS: Relaciones<8, 0> =
/// solo_lineas();`. Si no entraran, no compilaría.
pub const fn solo_lineas<const N: usize>() -> Relaciones<N, 0> {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    let mut i = 0;
    while i < N {
        rustgraph_logica::declarar(r.agregar(rustgraph_catalogo::widget::LINEA, "", rustgraph_logica::Lugar::En([q(0), q(0), q(60), q(34)]), ""));
        rustgraph_logica::declarar(r.al(rustgraph_catalogo::aviso::ACEPTAR, "aceptar"));
        i += 1;
    }
    r
}

/// Lo que pasó con un suceso en los campos.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EnLasLineas {
    /// Lo tomó un campo: nadie más lo ve.
    pub tomado: bool,
    /// Cambió el texto o el aspecto de un campo: hay que volver a dibujar.
    pub cambio: bool,
    /// Enter en el campo `n`.
    pub aceptado: Option<u8>,
    /// El campo que tiene el foco después del suceso (un clic se lo da).
    pub foco: Option<u8>,
}

/// `N` campos de una línea, cargados por el director. Sus tensores (unos 4 KB cada uno) van en
/// `S`: adentro si son pocos ([`LineasFijas`]), o en la memoria que da `main` (`&mut
/// [TensorWidget]`, al menos `N`) si son muchos.
pub struct Lineas<S, const N: usize> {
    d: Director<'static, S, N, 0>,
}

/// Pocos campos, con sus tensores adentro.
pub type LineasFijas<const N: usize> = Lineas<[TensorWidget; N], N>;

impl<const N: usize> LineasFijas<N> {
    /// Carga los campos con sus tensores adentro.
    ///
    /// # Panics
    ///
    /// Como [`Lineas::cargar_en`].
    pub fn cargar(rel: &'static Relaciones<N, 0>) -> Self {
        Self::cargar_en(rel, core::array::from_fn(|_| TensorWidget::nuevo()))
    }
}

impl<S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const N: usize> Lineas<S, N> {
    /// Carga los campos en `tensores` (al menos `N`; los deja como nuevos). Las relaciones son
    /// fijas (las prueban las pruebas de quien las declara): si no se pueden cargar es una falla
    /// del programa, no del usuario.
    ///
    /// # Panics
    ///
    /// Si las relaciones no son solo campos de una línea de lugar fijo que llevan a «aceptar», o
    /// si faltan tensores.
    pub fn cargar_en(rel: &'static Relaciones<N, 0>, mut tensores: S) -> Self {
        for t in tensores.as_mut().iter_mut() {
            *t = TensorWidget::nuevo();
        }
        // Todo lo que hace falta: la función de Enter. Sin paneles ni textos.
        let grande = Q64::de_entero(1 << 20);
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [grande, grande] };
        match Director::cargar(rel, &app, tensores) {
            Ok(d) => Lineas { d },
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("los campos no se pudieron cargar: {t}")
            }
        }
    }

    /// El campo `e`, armado con lo que guarda su tensor (vacío si no existe).
    pub fn campo(&self, e: u8) -> CampoLinea {
        self.d.linea(e).unwrap_or_else(CampoLinea::nuevo)
    }

    /// Todos los campos, armados con lo que guardan sus tensores (para leerlos juntos al
    /// validar un formulario).
    pub fn todos(&self) -> [CampoLinea; N] {
        core::array::from_fn(|e| self.campo(e as u8))
    }

    /// Lo escrito en el campo `e`, en bytes (UTF-8), en `b`; devuelve cuántos.
    pub fn texto_en(&self, e: u8, b: &mut [u8]) -> usize {
        let c = self.campo(e);
        let t = c.bytes();
        let n = t.len().min(b.len());
        b[..n].copy_from_slice(&t[..n]);
        n
    }

    /// Pone el texto del campo `e`. `false` si pasa de 255 bytes o el campo no existe (y no
    /// cambia nada).
    pub fn poner(&mut self, e: u8, texto: &str) -> bool {
        self.d.poner_texto(e, texto).is_ok()
    }

    /// Borra el texto del campo `e` (una clave): queda en cero en el tensor y en la copia que se
    /// usó para borrarlo. Conserva el modo.
    pub fn borrar(&mut self, e: u8) {
        let mut c = self.campo(e);
        c.borrar_todo();
        self.d.poner_linea(e, &c).ok();
    }

    /// Pone el campo `e` entero, con su modo (oculto, con la «/»). `false` si no existe o el
    /// texto no entra.
    pub fn poner_campo(&mut self, e: u8, c: &CampoLinea) -> bool {
        self.d.poner_linea(e, c).is_ok()
    }

    /// Coloca el campo `e` en `r` (el formulario lo acomoda a su lugar). `false` si no existe.
    pub fn colocar(&mut self, e: u8, r: Rect) -> bool {
        let q = |v: i64| Q64::de_entero(v);
        self.d.poner_lugar(e, [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]).is_ok()
    }

    /// El foco al campo `e`, o a ninguno (lo tiene algo del formulario o de la app).
    pub fn enfocar(&mut self, e: Option<u8>) {
        match e {
            Some(e) if self.d.enfocar(e) => {}
            _ => self.d.sin_foco(),
        }
    }

    /// Le saca el foco al campo `e`, si lo tenía (si lo tiene otro, queda donde está).
    pub fn desenfocar(&mut self, e: u8) {
        if self.foco() == Some(e) {
            self.d.sin_foco();
        }
    }

    /// El campo que tiene el foco.
    pub fn foco(&self) -> Option<u8> {
        (0..N as u8).find(|&e| self.d.tiene_foco(e))
    }

    /// Un suceso para los campos, con el teclado de la app. Tab no es de ellos: queda para el
    /// formulario.
    pub fn evento(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> EnLasLineas {
        let foco = self.foco();
        if matches!(ev, Evento::TeclaPresionada(codigo::TAB)) {
            return EnLasLineas { tomado: false, cambio: false, aceptado: None, foco };
        }
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), 0);
        let mut cambio = false;
        for e in 0..N as u8 {
            cambio |= self.d.tomar_cambios(e) != 0;
        }
        let aceptado = if s.funciones().is_empty() { None } else { foco };
        EnLasLineas { tomado: s.tomado, cambio, aceptado, foco: self.foco() }
    }

    /// Una tecla para el campo `e`, de un formulario que lleva él mismo el foco y los clics:
    /// el campo toma el foco y la tecla va por su función del catálogo (escribir en la línea),
    /// con el teclado de la app. `true` si hizo algo (escribió, borró, movió el cursor o dejó una
    /// tecla muerta esperando). Enter y Tab no van: son del formulario (`false`).
    pub fn tecla(&mut self, e: u8, k: u32, teclado: &Teclado) -> bool {
        if matches!(k, codigo::ENTER | codigo::KP_ENTER | codigo::TAB) || !self.d.enfocar(e) {
            return false;
        }
        let s = self.d.vuelta(&Entrada::en(0, 0, rustgraph_logica::Suceso::Tecla(k)).con_teclado(*teclado), 0);
        for e in 0..N as u8 {
            self.d.tomar_cambios(e);
        }
        s.tomado
    }

    /// Dibuja el campo `e` en `r` con `marcador` (lo que se ve vacío), leído de su tensor: para
    /// el formulario que da el lugar y el marcador al dibujar (las unidades de cada número).
    pub fn dibujar_en(&self, s: &Surface, p: &Paleta, e: u8, r: Rect, marcador: &str) {
        if self.d.tensor(e).is_some() {
            self.campo(e).dibujar(s, p, r, marcador);
        }
    }

    /// Dibuja el campo `e` (su marcador: la etiqueta declarada).
    pub fn dibujar(&self, s: &Surface, p: &Paleta, e: u8) {
        crate::capas::dibujar(s, p, &self.d, e, &[]);
    }

    /// El director de los campos (para leer sus tensores).
    pub fn director(&self) -> &Director<'static, S, N, 0> {
        &self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_catalogo::{aviso, widget};
    use rustgraph_logica::{declarar, Lugar};
    use rustgraph_teclado::Distribucion;
    extern crate std;

    static DOS: Relaciones<2, 0> = {
        let mut r = Relaciones::nueva();
        let q = Q64::de_entero;
        declarar(r.agregar(widget::LINEA, "Buscar", Lugar::En([q(0), q(0), q(60), q(34)]), ""));
        declarar(r.al(aviso::ACEPTAR, "aceptar"));
        declarar(r.agregar(widget::LINEA, "Reemplazar", Lugar::En([q(0), q(0), q(60), q(34)]), ""));
        declarar(r.al(aviso::ACEPTAR, "aceptar"));
        r
    };

    #[test]
    fn escriben_aceptan_y_dejan_tab_al_formulario() {
        let mut l = LineasFijas::cargar(&DOS);
        let t = Teclado::nuevo(Distribucion::Latinoamerica);
        let p = Point2D::new(0, 0);
        assert!(l.colocar(0, Rect::new(10, 10, 200, 34)) && l.colocar(1, Rect::new(10, 50, 200, 34)));
        assert!(!l.colocar(2, Rect::new(0, 0, 10, 10)));
        // Sin foco, la tecla no es de nadie.
        assert!(!l.evento(&Evento::TeclaPresionada(30), p, &t).tomado);
        // Un clic en el segundo le da el foco.
        let en = l.evento(&Evento::MouseClick(Point2D::new(20, 60)), Point2D::new(20, 60), &t);
        assert_eq!(en.foco, Some(1));
        // Con acento: la tecla muerta y la vocal.
        for k in [26, 30] {
            assert!(l.evento(&Evento::TeclaPresionada(k), p, &t).tomado);
        }
        assert_eq!(l.campo(1).texto(), "á");
        let mut b = [0u8; 8];
        let n = l.texto_en(1, &mut b);
        assert_eq!(&b[..n], "á".as_bytes());
        // Enter: lo acepta el que tiene el foco.
        assert_eq!(l.evento(&Evento::TeclaPresionada(codigo::ENTER), p, &t).aceptado, Some(1));
        // Tab queda para el formulario.
        let en = l.evento(&Evento::TeclaPresionada(codigo::TAB), p, &t);
        assert!(!en.tomado && en.foco == Some(1));
        // El foco lo pone el formulario.
        l.enfocar(Some(0));
        assert_eq!(l.foco(), Some(0));
        l.desenfocar(1);
        assert_eq!(l.foco(), Some(0), "lo tiene otro: queda");
        l.desenfocar(0);
        assert_eq!(l.foco(), None);
        l.enfocar(Some(0));
        l.enfocar(None);
        assert_eq!(l.foco(), None);
        // El texto lo puede dar la app; 256 bytes no entran.
        assert!(l.poner(0, "cajón"));
        assert_eq!(l.campo(0).texto(), "cajón");
        let largo = [b'x'; 256];
        assert!(!l.poner(0, core::str::from_utf8(&largo).unwrap()));
        assert_eq!(l.campo(0).texto(), "cajón");
        // Lo borrado no queda en el tensor (ni lo que sobra de un texto más largo).
        use rustgraph_catalogo::capa;
        use rustgraph_logica::Dir;
        let casilla = |l: &LineasFijas<2>, k: u8| l.director().tensor(1).unwrap().leer(Dir::nueva(capa::RESERVA, k)).0;
        assert!(l.poner(1, "una clave bastante larga"));
        assert!(l.poner(1, "otra"));
        assert_eq!(casilla(&l, 2), 0, "lo que sobraba de la clave larga");
        l.borrar(1);
        assert!((1..=17).all(|k| casilla(&l, k) == 0));
        assert_eq!(l.campo(1).texto(), "");
    }

    #[test]
    fn el_formulario_que_lleva_el_foco_le_pasa_las_teclas() {
        let mut l = LineasFijas::cargar(&DOS);
        let t = Teclado::nuevo(Distribucion::Latinoamerica);
        // La tecla va al campo que dice el formulario (toma el foco).
        assert!(l.tecla(1, 30, &t));
        assert_eq!((l.campo(1).texto(), l.foco()), ("a", Some(1)));
        // La tecla muerta espera (hizo algo); la vocal la completa.
        assert!(l.tecla(0, 26, &t) && l.tecla(0, 18, &t));
        assert_eq!(l.campo(0).texto(), "é");
        // Retroceso borra; sin nada que borrar, no hace nada.
        assert!(l.tecla(0, codigo::RETROCESO, &t));
        assert!(!l.tecla(0, codigo::RETROCESO, &t));
        // Enter y Tab son del formulario; un campo que no existe, nada.
        assert!(!l.tecla(0, codigo::ENTER, &t) && !l.tecla(0, codigo::TAB, &t) && !l.tecla(5, 30, &t));
        // Se dibuja donde dice el formulario, igual que el campo de siempre.
        let p = Paleta::oscura();
        let (w, h) = (220u32, 40u32);
        let pintar = |f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (w * h) as usize];
            // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
            f(&s);
            px
        };
        let r = Rect::new(4, 3, 200, 34);
        let mut c = CampoLinea::nuevo();
        c.fijar("a");
        // El foco quedó en el otro campo.
        assert_eq!(l.foco(), Some(0));
        assert_eq!(pintar(&|s| l.dibujar_en(s, &p, 1, r, "mm")), pintar(&|s| c.dibujar(s, &p, r, "mm")));
    }

    static CINCO: Relaciones<5, 0> = solo_lineas();

    #[test]
    fn solo_lineas_declara_n_campos() {
        let mut l = LineasFijas::cargar(&CINCO);
        let t = Teclado::nuevo(Distribucion::Us);
        assert!(l.tecla(4, 30, &t));
        assert_eq!(l.campo(4).texto(), "a");
        assert!(!l.tecla(5, 30, &t));
        let todos = l.todos();
        assert_eq!((todos[0].texto(), todos[4].texto()), ("", "a"));
    }

    #[test]
    fn muchos_van_en_la_memoria_de_main() {
        // Lo que tenía la memoria no importa: se deja como nuevo.
        let mut memoria = std::vec![TensorWidget::nuevo(); 3];
        memoria[0].poner_entero(rustgraph_logica::tensor::c0::RENGLONES, 99);
        let mut l: Lineas<&mut [TensorWidget], 2> = Lineas::cargar_en(&DOS, &mut memoria[..]);
        assert!(l.poner(0, "mesa") && l.poner(1, "silla"));
        assert_eq!((l.campo(0).texto(), l.campo(1).texto()), ("mesa", "silla"));
    }
}
