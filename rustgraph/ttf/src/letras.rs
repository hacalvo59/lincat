//! **Dibujar texto:** las letras de una fuente TrueType en una superficie, a un tamaño. Cada
//! letra se rasteriza una vez y queda en la caché (la memoria la da la app, [`bytes_cache`]);
//! una letra que no entra en una ranura se dibuja igual, rasterizándola cada vez.

use super::{ErrorTtf, Mascara, Ttf};
use motor::Rect;
use rustgraph_render::{Rgb, Surface};

/// Bytes de la cabecera de cada ranura de la caché.
pub const CABECERA: usize = 16;
/// Lado de la máscara de trabajo para las letras que no entran en una ranura.
const LADO_DIRECTO: usize = 160;

/// Bytes de una caché de `ranuras` letras de hasta `lado` × `lado` píxeles.
pub const fn bytes_cache(ranuras: usize, lado: usize) -> usize {
    ranuras * (CABECERA + lado * lado)
}

/// Texto con una fuente TrueType a un tamaño.
pub struct Letras<'f, 'c> {
    ttf: Ttf<'f>,
    /// Píxeles por eme.
    px: u32,
    cache: &'c mut [u8],
    lado: usize,
    ranuras: usize,
    /// Letras que no se pudieron dibujar (demasiado grandes o rotas).
    pub faltaron: u32,
}

impl<'f, 'c> Letras<'f, 'c> {
    /// `cache` mide [`bytes_cache`]`(ranuras, lado)` (o más).
    pub fn nuevas(ttf: Ttf<'f>, px: u32, cache: &'c mut [u8], lado: usize) -> Self {
        let ranuras = if lado == 0 { 0 } else { cache.len() / (CABECERA + lado * lado) };
        let mut l = Letras { ttf, px, cache, lado, ranuras, faltaron: 0 };
        l.vaciar();
        l
    }

    /// Cambia el tamaño (vacía la caché).
    pub fn poner_tamano(&mut self, px: u32) {
        self.px = px;
        self.vaciar();
    }

    pub const fn tamano(&self) -> u32 {
        self.px
    }

    fn vaciar(&mut self) {
        for r in 0..self.ranuras {
            let i = r * (CABECERA + self.lado * self.lado);
            self.cache[i..i + 2].copy_from_slice(&0u16.to_le_bytes());
        }
    }

    /// Alto de una línea de texto (píxeles): ascendente, descendente y el espacio entre líneas.
    pub fn alto_linea(&self) -> i32 {
        let t = &self.ttf;
        let u = t.unidades as i64;
        let v = (t.ascendente as i64 - t.descendente as i64 + t.entre_lineas as i64) * self.px as i64;
        ((2 * v + u) / (2 * u)) as i32
    }

    /// Cuánto sube la letra más alta sobre la línea base (píxeles).
    pub fn ascendente(&self) -> i32 {
        let u = self.ttf.unidades as i64;
        ((2 * self.ttf.ascendente as i64 * self.px as i64 + u) / (2 * u)) as i32
    }

    /// El ancho del texto (píxeles).
    pub fn ancho(&self, texto: &str) -> i32 {
        let mut pluma = 0i64;
        for c in texto.chars() {
            let g = self.ttf.letra(c);
            let u = self.ttf.unidades as i64;
            pluma += (self.ttf.avance(g) as i64 * self.px as i64 * 256 * 2 + u) / (2 * u);
        }
        ((pluma + 128) >> 8) as i32
    }

    /// La ranura de la letra `g` (en la caché), rasterizándola si no estaba. `None` si no entra
    /// o no hay caché.
    fn ranura(&mut self, g: u16) -> Option<usize> {
        if self.ranuras == 0 {
            return None;
        }
        let paso = CABECERA + self.lado * self.lado;
        let r = (g as usize).wrapping_mul(2654435761) % self.ranuras;
        let i = r * paso;
        let clave = g.wrapping_add(1);
        if u16::from_le_bytes([self.cache[i], self.cache[i + 1]]) == clave {
            return Some(i);
        }
        let (cab, mascara) = self.cache[i..i + paso].split_at_mut(CABECERA);
        let lado = self.lado;
        match self.ttf.rasterizar_en(g, self.px, mascara, lado) {
            Ok(m) => {
                cab[0..2].copy_from_slice(&clave.to_le_bytes());
                cab[2..4].copy_from_slice(&(m.ancho as u16).to_le_bytes());
                cab[4..6].copy_from_slice(&(m.alto as u16).to_le_bytes());
                cab[6..8].copy_from_slice(&(m.ox as i16).to_le_bytes());
                cab[8..10].copy_from_slice(&(m.oy as i16).to_le_bytes());
                cab[10..14].copy_from_slice(&m.avance.to_le_bytes());
                Some(i)
            }
            Err(_) => {
                cab[0..2].copy_from_slice(&0u16.to_le_bytes());
                None
            }
        }
    }

    /// Dibuja `texto` con la pluma en `x` y la línea base en `y`. Devuelve el avance (píxeles).
    pub fn dibujar(&mut self, s: &Surface, x: i32, y: i32, texto: &str, color: Rgb) -> i32 {
        let mut pluma = (x as i64) << 8;
        for c in texto.chars() {
            let g = self.ttf.letra(c);
            let xp = ((pluma + 128) >> 8) as i32;
            match self.ranura(g) {
                Some(i) => {
                    let cab = &self.cache[i..i + CABECERA];
                    let rd = |k: usize| i16::from_le_bytes([cab[k], cab[k + 1]]);
                    let m = Mascara {
                        ancho: u16::from_le_bytes([cab[2], cab[3]]) as u32,
                        alto: u16::from_le_bytes([cab[4], cab[5]]) as u32,
                        ox: rd(6) as i32,
                        oy: rd(8) as i32,
                        avance: i32::from_le_bytes([cab[10], cab[11], cab[12], cab[13]]),
                    };
                    let mascara = &self.cache[i + CABECERA..i + CABECERA + (m.ancho * m.alto) as usize];
                    pintar(s, xp + m.ox, y + m.oy, &m, mascara, color);
                    pluma += m.avance as i64;
                }
                None => {
                    // Sin caché o grande: se rasteriza en una máscara de trabajo.
                    let mut trabajo = [0u8; LADO_DIRECTO * LADO_DIRECTO];
                    match self.ttf.rasterizar_en(g, self.px, &mut trabajo, LADO_DIRECTO) {
                        Ok(m) => {
                            pintar(s, xp + m.ox, y + m.oy, &m, &trabajo[..(m.ancho * m.alto) as usize], color);
                            pluma += m.avance as i64;
                        }
                        Err(_) => {
                            self.faltaron += 1;
                            let u = self.ttf.unidades as i64;
                            pluma += (self.ttf.avance(g) as i64 * self.px as i64 * 512 + u) / (2 * u);
                        }
                    }
                }
            }
        }
        (((pluma + 128) >> 8) as i32) - x
    }
}

impl Ttf<'_> {
    /// Como `rasterizar`, pero con un ancho máximo `lado` (y alto `lado`).
    pub(crate) fn rasterizar_en(&self, g: u16, px: u32, salida: &mut [u8], lado: usize) -> Result<Mascara, ErrorTtf> {
        let r = self.rasterizar(g, px, &mut salida[..lado * lado])?;
        if r.ancho as usize > lado || r.alto as usize > lado {
            return Err(ErrorTtf::SinLugar);
        }
        Ok(r)
    }
}

/// Mezcla la máscara con `color` sobre la superficie.
fn pintar(s: &Surface, x: i32, y: i32, m: &Mascara, mascara: &[u8], color: Rgb) {
    let caja = Rect::new(x, y, m.ancho, m.alto);
    if caja.intersect(&s.bounds()).is_none() {
        return;
    }
    for fy in 0..m.alto as usize {
        for fx in 0..m.ancho as usize {
            let a = mascara[fy * m.ancho as usize + fx];
            if a > 0 {
                s.blend_pixel(x + fx as i32, y + fy as i32, color, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::OPEN_SANS;
    use motor::Point2D;
    extern crate std;

    #[test]
    fn dibuja_con_cache_y_sin_ella() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let (w, h) = (300u32, 80u32);
        let mut px1 = std::vec![0u32; (w * h) as usize];
        let mut px2 = std::vec![0u32; (w * h) as usize];
        let mut px3 = std::vec![0u32; (w * h) as usize];
        // SAFETY: los arreglos viven toda la prueba y miden w × h.
        let s1 = unsafe { Surface::new(px1.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let s2 = unsafe { Surface::new(px2.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let s3 = unsafe { Surface::new(px3.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let blanco = Rgb::new(255, 255, 255);
        let mut cache = std::vec![0u8; bytes_cache(64, 64)];
        let mut con = Letras::nuevas(f, 28, &mut cache, 64);
        let mut sin = Letras::nuevas(f, 28, &mut [], 64);
        let texto = "Año ñandú, 25 €";
        let a1 = con.dibujar(&s1, 10, 50, texto, blanco);
        // La segunda vez, ya desde la caché (en otra imagen).
        let a1b = con.dibujar(&s3, 10, 50, texto, blanco);
        let a2 = sin.dibujar(&s2, 10, 50, texto, blanco);
        assert_eq!((a1, a1b), (a2, a2));
        assert_eq!(a1, con.ancho(texto));
        assert_eq!((con.faltaron, sin.faltaron), (0, 0));
        // Mismos píxeles con y sin caché, y desde la caché.
        assert!(px1 == px2);
        assert!(px1 == px3);
        // Algo se dibujó, y nada fuera de la caja del texto.
        let caja = Rect::new(10 - 2, 50 - con.ascendente() - 2, a1 as u32 + 4, con.alto_linea() as u32 + 4);
        let mut pintados = 0;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if px1[(y as u32 * w + x as u32) as usize] != 0 {
                    pintados += 1;
                    assert!(caja.contains(Point2D::new(x, y)), "fuera de la caja en ({x},{y})");
                }
            }
        }
        assert!(pintados > 500);
    }

    #[test]
    fn una_letra_enorme_no_entra_y_lo_dice() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let (w, h) = (100u32, 100u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: como arriba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let mut cache = std::vec![0u8; bytes_cache(4, 32)];
        let mut l = Letras::nuevas(f, 400, &mut cache, 32);
        l.dibujar(&s, 0, 90, "W", Rgb::new(255, 255, 255));
        assert_eq!(l.faltaron, 1);
        // A un tamaño que entra en la máscara de trabajo pero no en la ranura: se dibuja igual.
        l.poner_tamano(90);
        l.dibujar(&s, 0, 90, "W", Rgb::new(255, 255, 255));
        assert_eq!(l.faltaron, 1);
    }
}
