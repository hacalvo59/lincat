//! La raya del modo Programa, del catálogo: reparte el cuerpo entre el editor del G-code (a la
//! izquierda) y la vista de la simulación (a la derecha). Se arrastra para darle más lugar a uno
//! o a otro; ninguno queda con menos de [`MINIMO`] píxeles.
//!
//! ```text
//!  ┌──────────────┬┬─────────────────────────┐
//!  │ G-code       ││  la vista               │
//!  │ N10 G0 X0 Y0 ││                         │
//!  └──────────────┴┴─────────────────────────┘
//!                 ↑ la raya (6 píxeles; del acento mientras se arrastra)
//! ```
//!
//! Una tabla de una fila (`divisor`). Su lugar es el cuerpo, que lo da la app antes de cada
//! vuelta y de cada dibujo; su valor, el ancho del editor.

use motor::q64::Q64;
use motor::Rect;
use bus::Evento;
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::widget;
use rustgraph_interfaz::capas::{dibujar_widgets_con, SinRenglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use rustgraph_render::Surface;

/// Los tensores que toma de la reserva de `main`.
pub const TENSORES: usize = 1;

/// Lo menos que mide cada lado.
pub const MINIMO: i64 = 260;

static FUNCIONES: [&str; 1] = ["repartir"];

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

static TABLA: Relaciones<TENSORES, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::DIVISOR, "", rustgraph_logica::Lugar::En([Q64(0), Q64(0), q(1000), q(600)]), "repartir"));
    declarar(r.rango(q(MINIMO), q(1 << 20)));
    r
};

fn rect(l: [i64; 4]) -> Rect {
    Rect::new(l[0] as i32, l[1] as i32, l[2].max(0) as u32, l[3].max(0) as u32)
}

/// La raya y su director.
pub struct DivisorPrograma<'a> {
    d: Director<'static, &'a mut [TensorWidget], TENSORES, 0>,
}

impl<'a> DivisorPrograma<'a> {
    /// Carga la tabla con `tensores` (al menos [`TENSORES`]) y el editor con `ancho` píxeles. Si
    /// no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo(tensores: &'a mut [TensorWidget], ancho: u32) -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [q(1 << 14), q(1 << 14)] };
        let mut d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la raya del programa no se pudo cargar: {t}")
            }
        };
        let _ = d.poner_valor(0, q(ancho as i64));
        Self { d }
    }

    fn ubicar(&mut self, cuerpo: Rect) {
        let _ = self.d.poner_lugar(0, [cuerpo.x, cuerpo.y, cuerpo.w as i32, cuerpo.h as i32].map(|v| q(v as i64)));
    }

    /// El editor, la raya y la vista, en el `cuerpo`.
    pub fn partir(&mut self, cuerpo: Rect) -> (Rect, Rect, Rect) {
        self.ubicar(cuerpo);
        let [a, b, c] = self.d.partir_divisor(0).unwrap_or([[0; 4]; 3]);
        (rect(a), rect(b), rect(c))
    }

    /// Atiende el ratón: `true` si la raya se movió (hay que redibujar todo el cuerpo).
    pub fn procesar(&mut self, ev: &Evento, cuerpo: Rect) -> bool {
        self.ubicar(cuerpo);
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return false,
        };
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), 0);
        s.funciones().contains(&0)
    }

    /// ¿Se está arrastrando? (Entonces el ratón es de ella.)
    pub fn arrastrando(&self) -> bool {
        self.d.tensor(0).is_some_and(rustgraph_logica::divisor::arrastrando)
    }

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, cuerpo: Rect) {
        self.ubicar(cuerpo);
        dibujar_widgets_con(s, p, &self.d, &[], &SinRenglones);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor::Point2D;

    /// Se arrastra con el clic en la raya, no deja ningún lado con menos del mínimo y, con el
    /// cuerpo más angosto, acota sin perder el ancho pedido.
    #[test]
    fn la_raya_se_arrastra_y_acota() {
        let mut t = [TensorWidget::nuevo()];
        let mut d = DivisorPrograma::nuevo(&mut t, 400);
        let cuerpo = Rect::new(0, 100, 1200, 500);
        let (ed, raya, vista) = d.partir(cuerpo);
        assert_eq!((ed.w, raya.x, raya.w, vista.x, vista.w), (400, 400, 6, 406, 794));
        // Clic en la raya y arrastre 100 a la derecha.
        assert!(!d.procesar(&Evento::MouseClick(Point2D::new(402, 300)), cuerpo));
        assert!(d.arrastrando());
        assert!(d.procesar(&Evento::MouseMove(Point2D::new(502, 300)), cuerpo));
        assert_eq!(d.partir(cuerpo).0.w, 500);
        // Hasta el borde: la vista se queda con el mínimo.
        d.procesar(&Evento::MouseMove(Point2D::new(1190, 300)), cuerpo);
        assert_eq!(d.partir(cuerpo).2.w as i64, MINIMO);
        d.procesar(&Evento::MouseSuelto(Point2D::new(1190, 300)), cuerpo);
        assert!(!d.arrastrando());
        // Un clic fuera de la raya no la toma.
        d.procesar(&Evento::MouseClick(Point2D::new(100, 300)), cuerpo);
        assert!(!d.arrastrando());
        d.procesar(&Evento::MouseSuelto(Point2D::new(100, 300)), cuerpo);
        // Más angosto: acota; vuelve a crecer: recupera el ancho.
        let ancho = d.partir(cuerpo).0.w;
        assert_eq!(d.partir(Rect::new(0, 100, 700, 500)).0.w as i64, 700 - MINIMO - 6);
        assert_eq!(d.partir(cuerpo).0.w, ancho);
    }
}
