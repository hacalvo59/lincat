//! Arcos, discos y trazos con el borde suavizado: lo que dibujan los medidores (el arco de tres
//! cuartos, la luz redonda, la aguja).
//!
//! Las medidas van en **dieciseisavos de píxel** (16 = un píxel), así el centro de un arco o la
//! punta de una aguja caen entre dos píxeles sin saltar. Cada píxel se mide desde su centro:
//! la distancia al borde, en dieciseisavos, da cuánto del píxel cae adentro (`cobertura16`).
//!
//! ```text
//!          hasta                 Un arco: entre dos radios (dentro y fuera) y entre dos
//!            ╲   ░░░░░           rumbos (desde y hasta), a favor del reloj.
//!             ╲░░     ░░
//!             ░╲        ░        Rumbo: hacia dónde apunta, como un vector de largo 65536
//!            ░  ●centro  ░       (x a la derecha, y hacia abajo). Se arma una vez por dibujo
//!            ░          ░        con el seno y el coseno de Q64; por píxel, solo productos.
//!             ░        ╱
//!              ░░    ╱ desde
//! ```

use motor::q64::Q64;

use crate::{cobertura16, isqrt64, Rgb, Surface};

/// Hacia dónde apunta algo, como un vector de largo 65536 (x a la derecha, y hacia abajo).
/// Es un detalle del dibujo por píxel: lo de afuera habla en ángulos Q64.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rumbo {
    pub x: i32,
    pub y: i32,
}

impl Rumbo {
    /// El rumbo del ángulo `a` (en radianes Q64), medido a favor del reloj desde la derecha:
    /// 0 apunta a la derecha, π/2 abajo, π a la izquierda, 3π/2 arriba.
    pub const fn de_angulo(a: Q64) -> Rumbo {
        let (s, c) = a.sin_cos();
        // De Q64 (64 bits de fracción) a 16 bits de fracción, redondeado.
        let x = ((c.0 + (1 << 47)) >> 48) as i32;
        let y = ((s.0 + (1 << 47)) >> 48) as i32;
        Rumbo { x, y }
    }

    /// El punto a `radio` (dieciseisavos) de `centro` en este rumbo.
    pub const fn punto(self, centro: (i32, i32), radio: i32) -> (i32, i32) {
        let dx = (self.x as i64 * radio as i64 + (1 << 15)) >> 16;
        let dy = (self.y as i64 * radio as i64 + (1 << 15)) >> 16;
        (centro.0 + dx as i32, centro.1 + dy as i32)
    }
}

/// Un arco: el anillo entre `dentro` y `fuera` (radios en dieciseisavos) alrededor de `centro`
/// (en dieciseisavos), desde el rumbo `desde` hasta `hasta` a favor del reloj. `largo` dice si
/// da más de media vuelta. Con `puntas_redondas`, cada punta termina en medio círculo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Arco {
    pub centro: (i32, i32),
    pub dentro: i32,
    pub fuera: i32,
    pub desde: Rumbo,
    pub hasta: Rumbo,
    pub largo: bool,
    pub puntas_redondas: bool,
}

/// El píxel (`x`, `y`) medido desde su centro, en dieciseisavos, relativo a `c`.
#[inline]
const fn desde_centro(x: i32, y: i32, c: (i32, i32)) -> (i64, i64) {
    ((x as i64) * 16 + 8 - c.0 as i64, (y as i64) * 16 + 8 - c.1 as i64)
}

/// Lo que mide (`vx`, `vy`), en dieciseisavos.
#[inline]
fn largo(vx: i64, vy: i64) -> i64 {
    isqrt64((vx * vx + vy * vy) as u64) as i64
}

/// Cuánto del píxel cubre lo que está a menos de `radio` del punto (`vx`, `vy` desde el centro
/// del píxel).
#[inline]
fn cubre_disco(vx: i64, vy: i64, radio: i64) -> u32 {
    cobertura16((largo(vx, vy) - radio).clamp(-64, 64) as i32) as u32
}

impl Surface {
    /// Pinta el arco `a` del color `c` con opacidad `alfa`. El borde (por los dos radios y por
    /// los dos rumbos) queda suavizado.
    pub fn arco(&self, a: &Arco, c: Rgb, alfa: u8) {
        if a.fuera <= a.dentro || alfa == 0 {
            return;
        }
        let medio = (a.fuera + a.dentro) / 2;
        let radio_punta = ((a.fuera - a.dentro) / 2) as i64;
        let punta_desde = a.desde.punto(a.centro, medio);
        let punta_hasta = a.hasta.punto(a.centro, medio);
        let zona = caja(a.centro, a.fuera + 16);
        let Some(zona) = zona.intersect(&self.bounds()) else { return };
        let (dx, dy) = (a.desde.x as i64, a.desde.y as i64);
        let (hx, hy) = (a.hasta.x as i64, a.hasta.y as i64);
        for y in zona.y..zona.y + zona.h as i32 {
            for x in zona.x..zona.x + zona.w as i32 {
                let (vx, vy) = desde_centro(x, y, a.centro);
                let d = largo(vx, vy);
                // Entre los dos radios.
                let radial = cobertura16((d - a.fuera as i64).clamp(-64, 64) as i32) as u32
                    * cobertura16((a.dentro as i64 - d).clamp(-64, 64) as i32) as u32
                    / 255;
                // Entre los dos rumbos: la distancia (con signo, positiva adentro) a la recta de
                // cada uno. Hasta media vuelta, adentro de las dos; más, adentro de alguna.
                let lado_desde = (dx * vy - dy * vx) >> 16;
                let lado_hasta = (vx * hy - vy * hx) >> 16;
                let a1 = cobertura16((-lado_desde).clamp(-64, 64) as i32) as u32;
                let a2 = cobertura16((-lado_hasta).clamp(-64, 64) as i32) as u32;
                let angular = if a.largo { a1.max(a2) } else { a1.min(a2) };
                let mut cubre = radial * angular / 255;
                if a.puntas_redondas {
                    let (px, py) = desde_centro(x, y, punta_desde);
                    let (qx, qy) = desde_centro(x, y, punta_hasta);
                    cubre = cubre.max(cubre_disco(px, py, radio_punta)).max(cubre_disco(qx, qy, radio_punta));
                }
                if cubre > 0 {
                    self.blend_pixel(x, y, c, (cubre * alfa as u32 / 255) as u8);
                }
            }
        }
    }

    /// Un círculo lleno de radio `radio` alrededor de `centro` (los dos en dieciseisavos), con
    /// el borde suavizado.
    pub fn disco(&self, centro: (i32, i32), radio: i32, c: Rgb, alfa: u8) {
        if radio <= 0 || alfa == 0 {
            return;
        }
        let Some(zona) = caja(centro, radio + 16).intersect(&self.bounds()) else { return };
        for y in zona.y..zona.y + zona.h as i32 {
            for x in zona.x..zona.x + zona.w as i32 {
                let (vx, vy) = desde_centro(x, y, centro);
                let cubre = cubre_disco(vx, vy, radio as i64);
                if cubre > 0 {
                    self.blend_pixel(x, y, c, (cubre * alfa as u32 / 255) as u8);
                }
            }
        }
    }

    /// Un trazo de `a` a `b` (en dieciseisavos) de `ancho` dieciseisavos, con las puntas
    /// redondas y el borde suavizado: la aguja de un medidor.
    pub fn trazo(&self, a: (i32, i32), b: (i32, i32), ancho: i32, c: Rgb, alfa: u8) {
        if ancho <= 0 || alfa == 0 {
            return;
        }
        let radio = (ancho / 2) as i64;
        let (sx, sy) = ((b.0 - a.0) as i64, (b.1 - a.1) as i64);
        let largo2 = sx * sx + sy * sy;
        let l = largo(sx, sy).max(1);
        // 1 / largo, en 32 bits de fracción: la distancia a la recta sin dividir por píxel.
        let inversa = (1i128 << 32) / l as i128;
        let x0 = a.0.min(b.0) - ancho - 16;
        let x1 = a.0.max(b.0) + ancho + 16;
        let y0 = a.1.min(b.1) - ancho - 16;
        let y1 = a.1.max(b.1) + ancho + 16;
        let zona = motor::Rect::new(x0 >> 4, y0 >> 4, ((x1 - x0) >> 4) as u32 + 2, ((y1 - y0) >> 4) as u32 + 2);
        let Some(zona) = zona.intersect(&self.bounds()) else { return };
        for y in zona.y..zona.y + zona.h as i32 {
            for x in zona.x..zona.x + zona.w as i32 {
                let (vx, vy) = desde_centro(x, y, a);
                // Cuánto avanza a lo largo del trazo (en largo², sin dividir).
                let t = vx * sx + vy * sy;
                let d = if t <= 0 {
                    largo(vx, vy)
                } else if t >= largo2 {
                    largo(vx - sx, vy - sy)
                } else {
                    (((sx * vy - sy * vx).abs() as i128 * inversa) >> 32) as i64
                };
                let cubre = cobertura16((d - radio).clamp(-64, 64) as i32) as u32;
                if cubre > 0 {
                    self.blend_pixel(x, y, c, (cubre * alfa as u32 / 255) as u8);
                }
            }
        }
    }
}

/// Los píxeles que tapa un cuadrado de medio lado `medio` alrededor de `centro` (los dos en
/// dieciseisavos).
fn caja(centro: (i32, i32), medio: i32) -> motor::Rect {
    let x0 = (centro.0 - medio) >> 4;
    let y0 = (centro.1 - medio) >> 4;
    let lado = ((2 * medio) >> 4) as u32 + 2;
    motor::Rect::new(x0, y0, lado, lado)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    /// Una superficie de `w` × `h` en negro, para mirar lo pintado.
    fn lienzo(px: &mut [u32], w: u32, h: u32) -> Surface {
        // SAFETY: `px` mide w × h y vive mientras dura la prueba.
        unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) }
    }

    const BLANCO: Rgb = Rgb::new(255, 255, 255);

    fn rojo(p: u32) -> u32 {
        (p >> 16) & 0xff
    }

    #[test]
    fn el_rumbo_sale_del_angulo() {
        assert_eq!(Rumbo::de_angulo(Q64::CERO), Rumbo { x: 65536, y: 0 });
        assert_eq!(Rumbo::de_angulo(Q64::PI_2), Rumbo { x: 0, y: 65536 });
        assert_eq!(Rumbo::de_angulo(Q64::PI), Rumbo { x: -65536, y: 0 });
        assert_eq!(Rumbo::de_angulo(Q64::PI_2).punto((160, 160), 320), (160, 480));
    }

    #[test]
    fn el_arco_pinta_solo_entre_sus_radios_y_sus_rumbos() {
        let (w, h) = (100u32, 100u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = lienzo(&mut px, w, h);
        // Tres cuartos de vuelta, de abajo a la izquierda (135°) a abajo a la derecha (45°),
        // entre los radios 30 y 40, centrado en (50, 50).
        let arco = Arco {
            centro: (50 * 16, 50 * 16),
            dentro: 30 * 16,
            // Medio píxel más: el borde de afuera cae en el medio de un píxel.
            fuera: 40 * 16 + 8,
            desde: Rumbo::de_angulo(Q64::PI_4.mul(Q64::de_entero(3))),
            hasta: Rumbo::de_angulo(Q64::PI_4),
            largo: true,
            puntas_redondas: false,
        };
        s.arco(&arco, BLANCO, 255);
        let en = |x: usize, y: usize| rojo(px[y * w as usize + x]);
        // Arriba (en el anillo): lleno. A la izquierda y a la derecha: lleno.
        assert_eq!(en(50, 15), 255);
        assert_eq!(en(15, 50), 255);
        assert_eq!(en(85, 50), 255);
        // Abajo, en el hueco del arco: nada. Adentro y afuera del anillo: nada.
        assert_eq!(en(50, 85), 0);
        assert_eq!(en(50, 50), 0);
        assert_eq!(en(50, 5), 0);
        // El borde de afuera queda a medias (suavizado), no de golpe.
        let borde = en(50, 9);
        assert!(borde > 0 && borde < 255, "el borde de afuera: {borde}");
    }

    #[test]
    fn un_arco_corto_no_pinta_el_lado_de_enfrente() {
        let (w, h) = (100u32, 100u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = lienzo(&mut px, w, h);
        // Un cuarto de vuelta arriba a la derecha: de arriba (270°) a la derecha (0°).
        let arco = Arco {
            centro: (50 * 16, 50 * 16),
            dentro: 20 * 16,
            fuera: 40 * 16,
            desde: Rumbo::de_angulo(Q64::PI_2.mul(Q64::de_entero(3))),
            hasta: Rumbo::de_angulo(Q64::CERO),
            largo: false,
            puntas_redondas: true,
        };
        s.arco(&arco, BLANCO, 255);
        let en = |x: usize, y: usize| rojo(px[y * w as usize + x]);
        assert_eq!(en(72, 28), 255, "el medio del cuarto");
        assert_eq!(en(28, 72), 0, "el cuarto de enfrente");
        assert_eq!(en(28, 28), 0, "arriba a la izquierda");
        // La punta redonda pasa un poco de la línea de arriba (x = 50).
        assert!(en(47, 20) > 0, "la punta redonda");
    }

    #[test]
    fn el_disco_y_el_trazo_suavizan_el_borde() {
        let (w, h) = (60u32, 60u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        let s = lienzo(&mut px, w, h);
        s.disco((20 * 16, 20 * 16), 10 * 16, BLANCO, 255);
        let en = |px: &[u32], x: usize, y: usize| rojo(px[y * w as usize + x]);
        assert_eq!(en(&px, 20, 20), 255);
        assert_eq!(en(&px, 20, 35), 0);
        // Con la mitad de opacidad, la mitad del color.
        let mut px2 = std::vec![0u32; (w * h) as usize];
        let s2 = lienzo(&mut px2, w, h);
        s2.disco((20 * 16, 20 * 16), 10 * 16, BLANCO, 128);
        assert_eq!(en(&px2, 20, 20), 128);
        // Un trazo de 4 píxeles de ancho en diagonal: el medio lleno, lejos nada.
        let mut px3 = std::vec![0u32; (w * h) as usize];
        let s3 = lienzo(&mut px3, w, h);
        s3.trazo((10 * 16, 10 * 16), (50 * 16, 50 * 16), 4 * 16, BLANCO, 255);
        assert_eq!(en(&px3, 30, 30), 255);
        assert_eq!(en(&px3, 40, 20), 0);
        // Las puntas son redondas: un poco antes del comienzo todavía pinta, lejos ya no.
        assert!(en(&px3, 9, 9) > 0);
        assert_eq!(en(&px3, 5, 5), 0);
    }
}
