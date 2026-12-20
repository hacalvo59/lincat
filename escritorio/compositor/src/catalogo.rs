//! Un widget del catálogo en el compositor: su capa se dibuja una vez y el compositor la pone
//! en la pantalla con la transformación de su capa 0 (corrida, girada, agrandada), sin volver a
//! dibujarla. Lo mismo que el objeto universal, para los widgets que maneja el director.

use crate::{Afin, Widget};
use escritorio::tabla_ids::{id, CONTROL};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_interfaz::capas::{dibujar_uno_con, Renglones};
use rustgraph_logica::tensor::{c0, VIVO};
use rustgraph_logica::transformacion as tf;
use rustgraph_logica::{Director, TensorWidget};
use rustgraph_render::Surface;

/// El widget `e` del director, con lo que su dibujo pide de la app (los textos y los
/// renglones). Todo lo que dibuja va en su capa Contenido: su forma, su sombra, su borde y su
/// resaltado los dibuja junto, como en el dibujo directo (con los ojos de cada capa).
pub struct DelCatalogo<'a, S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize> {
    pub director: &'a Director<'a, S, R, O>,
    pub e: u8,
    pub textos: &'a [&'a str],
    pub renglones: &'a dyn Renglones,
}

impl<S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize> DelCatalogo<'_, S, R, O> {
    fn tensor(&self) -> Option<&TensorWidget> {
        self.director.tensor(self.e)
    }
}

impl<S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>, const R: usize, const O: usize> Widget for DelCatalogo<'_, S, R, O> {
    fn id(&self) -> u8 {
        self.e
    }

    /// Vivo (se compone), la transformación y, si alguna capa de apariencia está encendida, el
    /// Contenido (donde va todo su dibujo).
    fn activas(&self) -> u8 {
        let Some(t) = self.tensor() else { return 0 };
        let a = t.bits(c0::ACTIVAS);
        let vivo = if a & VIVO != 0 { CONTROL } else { 0 };
        let apariencia = a & 0b0111_1110 != 0;
        vivo | 1 << id::TRANSFORMACION | if apariencia { 1 << id::CONTENIDO } else { 0 }
    }

    fn tamano(&self) -> (u32, u32) {
        self.tensor().map_or((0, 0), |t| {
            let [_, _, w, h] = tf::caja(t);
            (w.max(0) as u32, h.max(0) as u32)
        })
    }

    /// Lo que la sombra de un widget pinta afuera de su caja.
    fn margen(&self, _m: u8) -> u32 {
        16
    }

    fn afin(&self) -> Option<Afin> {
        let t = self.tensor()?;
        if !t.visible() {
            return None;
        }
        let (centro_x, centro_y) = tf::centro(t);
        let [a, b, c, d] = tf::lineal(t);
        Some(Afin { centro_x, centro_y, a, b, c, d })
    }

    /// Dibuja el widget entero, sin transformar, con su caja en `r`: la vista se corre para que
    /// la esquina de su caja caiga en la de `r`.
    fn rasterizar(&self, m: u8, s: &Surface, r: Rect, _densidad: Q64, p: &Paleta) {
        let Some(t) = self.tensor() else { return };
        if m != id::CONTENIDO {
            return;
        }
        let [x, y, _, _] = tf::caja(t);
        let corrida = s.trasladada(r.x - x as i32, r.y - y as i32);
        dibujar_uno_con(&corrida, p, self.director, self.e, self.textos, self.renglones);
    }

    fn densidad_fija(&self) -> bool {
        true
    }
}
