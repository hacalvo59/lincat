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
//! let mut l = Lineas::cargar(&CAMPOS);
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

/// `N` campos de una línea, cargados por el director (sus tensores, adentro).
pub struct Lineas<const N: usize> {
    d: Director<'static, [TensorWidget; N], N, 0>,
}

impl<const N: usize> Lineas<N> {
    /// Carga los campos. Las relaciones son fijas (las prueban las pruebas de quien las
    /// declara): si no se pueden cargar es una falla del programa, no del usuario.
    ///
    /// # Panics
    ///
    /// Si las relaciones no son solo campos de una línea de lugar fijo que llevan a «aceptar».
    pub fn cargar(rel: &'static Relaciones<N, 0>) -> Self {
        // Todo lo que hace falta: la función de Enter. Sin paneles ni textos.
        let grande = Q64::de_entero(1 << 20);
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [grande, grande] };
        match Director::cargar(rel, &app, core::array::from_fn(|_| TensorWidget::nuevo())) {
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

    /// Dibuja el campo `e` (su marcador: la etiqueta declarada).
    pub fn dibujar(&self, s: &Surface, p: &Paleta, e: u8) {
        crate::capas::dibujar(s, p, &self.d, e, &[]);
    }

    /// El director de los campos (para leer sus tensores).
    pub fn director(&self) -> &Director<'static, [TensorWidget; N], N, 0> {
        &self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_catalogo::{aviso, widget};
    use rustgraph_logica::{declarar, Lugar};
    use rustgraph_teclado::Distribucion;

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
        let mut l = Lineas::cargar(&DOS);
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
        let casilla = |l: &Lineas<2>, k: u8| l.director().tensor(1).unwrap().leer(Dir::nueva(capa::RESERVA, k)).0;
        assert!(l.poner(1, "una clave bastante larga"));
        assert!(l.poner(1, "otra"));
        assert_eq!(casilla(&l, 2), 0, "lo que sobraba de la clave larga");
        l.borrar(1);
        assert!((1..=17).all(|k| casilla(&l, k) == 0));
        assert_eq!(l.campo(1).texto(), "");
    }
}
