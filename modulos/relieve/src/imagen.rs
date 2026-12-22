//! Relieve desde una imagen en grises: cada punto de la cara sube según lo claro de la imagen
//! puesta encima (blanco = la altura entera, negro = la base; o al revés si se invierte).
//!
//! La imagen la decodifica quien llama (píxeles 0xAARRGGBB, fila por fila de arriba hacia
//! abajo, como los da el PNG); acá solo se lee. Lo transparente es bajo (como el negro): una
//! figura recortada sobre fondo transparente se levanta sola. Entre píxeles se interpola
//! (bilineal) para que la superficie no quede en escalones; afuera del rectángulo de la imagen
//! queda la base.

use crate::ErrorRelieve;
use motor::q64::{Punto2, Q64};

/// Píxeles por lado, como mucho.
pub const MAX_LADO_IMAGEN: usize = 4096;

/// Una imagen puesta sobre la cara.
#[derive(Copy, Clone, Debug)]
pub struct Imagen<'a> {
    pub ancho: usize,
    pub alto: usize,
    /// Píxeles 0xAARRGGBB, fila por fila de arriba hacia abajo.
    pub px: &'a [u32],
    /// La esquina de abajo a la izquierda de la imagen sobre la cara (mm).
    pub origen: Punto2,
    /// El lado de un píxel sobre la cara (mm).
    pub lado: Q64,
    /// Negro alto, blanco bajo.
    pub invertir: bool,
}

impl<'a> Imagen<'a> {
    /// La imagen lo más grande que entra en la caja (a, b) sin deformarse, centrada.
    pub fn ajustada(ancho: usize, alto: usize, px: &'a [u32], a: Punto2, b: Punto2, invertir: bool) -> Result<Imagen<'a>, ErrorRelieve> {
        if ancho == 0 || alto == 0 || ancho > MAX_LADO_IMAGEN || alto > MAX_LADO_IMAGEN || px.len() < ancho * alto {
            return Err(ErrorRelieve::Imagen);
        }
        let (w, h) = (b.x - a.x, b.y - a.y);
        if w <= Q64::CERO || h <= Q64::CERO {
            return Err(ErrorRelieve::Imagen);
        }
        let lado = w.div_entero(ancho as i64).min(h.div_entero(alto as i64));
        if lado <= Q64::CERO {
            return Err(ErrorRelieve::Imagen);
        }
        let (iw, ih) = (lado.mul(Q64::de_entero(ancho as i64)), lado.mul(Q64::de_entero(alto as i64)));
        let origen = Punto2::new(a.x + (w - iw).div_entero(2), a.y + (h - ih).div_entero(2));
        Ok(Imagen { ancho, alto, px, origen, lado, invertir })
    }

    /// Lo claro del píxel (x, y desde arriba), de 0 a 255, con la inversión y lo transparente.
    pub fn gris(&self, x: usize, y: usize) -> u32 {
        let c = self.px[y * self.ancho + x];
        let (a, r, g, b) = (c >> 24, (c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
        let mut l = (299 * r + 587 * g + 114 * b + 500) / 1000;
        if self.invertir {
            l = 255 - l;
        }
        (l * a + 127) / 255
    }

    /// Lo claro en `p` de la cara, de 0 a 1 (0 afuera de la imagen).
    pub fn nivel(&self, p: Punto2) -> Q64 {
        self.nivel_con(p, Q64::UNO / self.lado)
    }

    /// [`Imagen::nivel`] con 1/lado ya calculado (una división por tabla, no por celda).
    pub(crate) fn nivel_con(&self, p: Punto2, inv: Q64) -> Q64 {
        // En píxeles, con el centro de cada uno en los enteros.
        let u = (p.x - self.origen.x).mul(inv) - Q64::MEDIO;
        let v = Q64::de_entero(self.alto as i64) - (p.y - self.origen.y).mul(inv) - Q64::MEDIO;
        let (w, h) = (self.ancho as i64, self.alto as i64);
        if u < -Q64::MEDIO || v < -Q64::MEDIO || u >= Q64::de_entero(w) - Q64::MEDIO || v >= Q64::de_entero(h) - Q64::MEDIO {
            return Q64::CERO;
        }
        let (x0, y0) = (u.piso(), v.piso());
        let (fx, fy) = (u - Q64::de_entero(x0), v - Q64::de_entero(y0));
        let ix = |x: i64| x.clamp(0, w - 1) as usize;
        let iy = |y: i64| y.clamp(0, h - 1) as usize;
        let g = |x: i64, y: i64| Q64::de_entero(self.gris(ix(x), iy(y)) as i64);
        let arriba = g(x0, y0) + (g(x0 + 1, y0) - g(x0, y0)).mul(fx);
        let abajo = g(x0, y0 + 1) + (g(x0 + 1, y0 + 1) - g(x0, y0 + 1)).mul(fx);
        (arriba + (abajo - arriba).mul(fy)).div_entero(255)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::{largo_trabajo, Forma, FormaRelieve, Mezcla, Rejilla, Tabla, SIN_RELIEVE};
    use std::vec;
    use std::vec::Vec;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    #[test]
    fn grises_inversion_y_transparencia() {
        let px = [0xFFFF_FFFF, 0xFF00_0000, 0x00FF_FFFF, 0xFF80_8080, 0x80FF_FFFF, 0xFFFF_0000];
        let img = Imagen { ancho: 6, alto: 1, px: &px, origen: Punto2::ORIGEN, lado: Q64::UNO, invertir: false };
        assert_eq!((0..6).map(|x| img.gris(x, 0)).collect::<Vec<_>>(), [255, 0, 0, 128, 128, 76]);
        let inv = Imagen { invertir: true, ..img };
        assert_eq!((0..6).map(|x| inv.gris(x, 0)).collect::<Vec<_>>(), [0, 255, 0, 127, 0, 179], "lo transparente sigue bajo");
    }

    #[test]
    fn ajustada_centrada_y_sin_deformar() {
        let px = vec![0u32; 200 * 100];
        let img = Imagen::ajustada(200, 100, &px, Punto2::de_enteros(10, 0), Punto2::de_enteros(60, 50), false).unwrap();
        assert_eq!(img.lado, Q64::de_fraccion(1, 4));
        assert_eq!(img.origen, Punto2::new(Q64::de_entero(10), Q64::de_fraccion(25, 2)));
        assert_eq!(Imagen::ajustada(0, 10, &px, Punto2::ORIGEN, Punto2::de_enteros(1, 1), false).unwrap_err(), ErrorRelieve::Imagen);
        assert_eq!(Imagen::ajustada(300, 100, &px, Punto2::ORIGEN, Punto2::de_enteros(1, 1), false).unwrap_err(), ErrorRelieve::Imagen, "faltan píxeles");
        assert_eq!(Imagen::ajustada(200, 100, &px, Punto2::ORIGEN, Punto2::de_enteros(0, 1), false).unwrap_err(), ErrorRelieve::Imagen, "caja vacía");
    }

    #[test]
    fn nivel_interpolado_y_afuera() {
        // Dos píxeles de 1 mm: negro a la izquierda, blanco a la derecha.
        let px = [0xFF00_0000, 0xFFFF_FFFF];
        let img = Imagen { ancho: 2, alto: 1, px: &px, origen: Punto2::ORIGEN, lado: Q64::UNO, invertir: false };
        let n = |x: f64, y: f64| num(img.nivel(Punto2::new(Q64((x * 18_446_744_073_709_551_616.0) as i128), Q64((y * 18_446_744_073_709_551_616.0) as i128))));
        assert!(n(0.5, 0.5).abs() < 1e-9 && (n(1.5, 0.5) - 1.0).abs() < 1e-9, "en el centro de cada píxel");
        assert!((n(1.0, 0.5) - 0.5).abs() < 1e-9, "entre los dos, la mitad");
        assert!((n(0.1, 0.9)).abs() < 1e-9 && (n(1.9, 0.1) - 1.0).abs() < 1e-9, "en el borde, el del píxel");
        assert_eq!(n(-0.1, 0.5), 0.0);
        assert_eq!(n(2.1, 0.5), 0.0);
        assert_eq!(n(1.0, 1.2), 0.0);
    }

    #[test]
    fn rampa_de_grises_en_la_tabla() {
        // Una rampa de 64 grises (negro a la izquierda, blanco a la derecha) sobre un cuadrado
        // de 32 mm, adentro de un rectángulo que deja afuera una franja: base 1, altura 4.
        let px: Vec<u32> = (0..64 * 64).map(|k| { let g = ((k % 64) * 255 / 63) as u32; 0xFF00_0000 | g << 16 | g << 8 | g }).collect();
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(32, 32), Q64::de_fraccion(1, 2)).unwrap();
        let (mut a, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx.max(r.ny))]);
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        let img = Imagen::ajustada(64, 64, &px, Punto2::ORIGEN, Punto2::de_enteros(32, 32), false).unwrap();
        let rect = [Punto2::de_enteros(0, 0), Punto2::de_enteros(32, 0), Punto2::de_enteros(32, 28), Punto2::de_enteros(0, 28)];
        let f = FormaRelieve { forma: Forma::Imagen, altura: Q64::de_entero(4), base: Q64::UNO, mezcla: Mezcla::Sumar };
        assert_eq!(tabla.aplicar(&rect, &f), Err(ErrorRelieve::Forma), "sin la imagen");
        assert_eq!(tabla.aplicar_imagen(&rect, &FormaRelieve { forma: Forma::Plano, ..f }, &img), Err(ErrorRelieve::Forma));
        let n = tabla.aplicar_imagen(&rect, &f, &img).unwrap();
        assert_eq!(n, 64 * 56);
        let r = tabla.rejilla;
        for j in 0..r.ny {
            for i in 0..r.nx {
                let h = tabla.altura(i, j);
                if j >= 56 {
                    assert_eq!(h, SIN_RELIEVE, "afuera del contorno no se toca");
                    continue;
                }
                // Cada celda de ½ mm cae entre dos píxeles: la altura sube pareja con x.
                let x = num(r.centro(i, j).x);
                let esperada = 1.0 + 4.0 * ((x * 2.0 - 0.5).clamp(0.0, 63.0) * (255.0 / 63.0)).floor().max(0.0) / 255.0;
                assert!((num(h) - esperada).abs() < 4.0 / 255.0 + 1e-9, "({i}, {j}): {} contra {esperada}", num(h));
            }
        }
        // Lo mismo siempre.
        let primera: Vec<Q64> = tabla.alturas().to_vec();
        tabla.aplicar_imagen(&rect, &FormaRelieve { mezcla: Mezcla::Mayor, ..f }, &img).unwrap();
        assert_eq!(tabla.alturas(), &primera[..]);
    }
}
