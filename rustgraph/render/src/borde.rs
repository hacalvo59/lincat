//! La luz que corre por el borde: un cometa de luz (la cabeza brillante y la cola que se apaga)
//! que sigue el borde redondeado de un rectángulo. Quien la anima solo cambia dónde va la
//! cabeza (una fracción de la vuelta, de 0 a 1).
//!
//! ```text
//!     cola ░░▒▒▓▓█ cabeza →
//!    ╭──────────────────────╮
//!    │                      │      Dos luces enfrentadas: una en `fase`, la otra en
//!    ╰──────────────────────╯      `fase + 1/2`. Cuando una va arriba, la otra va abajo.
//!          ← cabeza █▓▓▒▒░░ cola
//! ```
//!
//! El borde se recorre a favor del reloj desde la esquina de arriba a la izquierda: arriba, la
//! esquina de arriba a la derecha, la derecha, y así. Las medidas van en dieciseisavos de
//! píxel; los ángulos de las esquinas, en Q64 (una vez por punto, no por píxel).

use motor::q64::Q64;
use motor::Rect;

use crate::{Rgb, Rumbo, Surface};

/// El borde redondeado de `r` (radio `radio` píxeles), metido `adentro` dieciseisavos: sus
/// tramos, para buscar el punto a una distancia dada.
#[derive(Copy, Clone, Debug)]
pub struct Borde {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    radio: i64,
    /// Lo largo de arriba (y de abajo) y de cada costado sin las esquinas, y de cada esquina.
    recto_h: i64,
    recto_v: i64,
    esquina: i64,
}

impl Borde {
    /// El borde de `r` con esquinas de `radio` píxeles, metido `adentro` dieciseisavos.
    pub fn de(r: Rect, radio: u32, adentro: i64) -> Borde {
        let x0 = r.x as i64 * 16 + adentro;
        let y0 = r.y as i64 * 16 + adentro;
        let x1 = (r.x as i64 + r.w as i64) * 16 - adentro;
        let y1 = (r.y as i64 + r.h as i64) * 16 - adentro;
        let radio = (radio as i64 * 16 - adentro).clamp(0, ((x1 - x0) / 2).min((y1 - y0) / 2).max(0));
        let recto_h = (x1 - x0 - 2 * radio).max(0);
        let recto_v = (y1 - y0 - 2 * radio).max(0);
        // Un cuarto de vuelta de radio `radio`: radio · π/2.
        let esquina = Q64::PI_2.mul(Q64::de_entero(radio)).piso();
        Borde { x0, y0, x1, y1, radio, recto_h, recto_v, esquina }
    }

    /// Lo largo de la vuelta entera, en dieciseisavos.
    pub fn largo(&self) -> i64 {
        2 * self.recto_h + 2 * self.recto_v + 4 * self.esquina
    }

    /// El punto a `s` dieciseisavos del comienzo (la punta de arriba a la izquierda del tramo de
    /// arriba), a favor del reloj; da la vuelta si `s` se pasa o es negativo.
    pub fn punto(&self, s: i64) -> (i32, i32) {
        let total = self.largo().max(1);
        let mut s = s.rem_euclid(total);
        let (r, h, v, q) = (self.radio, self.recto_h, self.recto_v, self.esquina);
        // Cada tramo: (largo, recto desde → hacia | esquina con su centro y su ángulo de partida).
        let esquina = |s: i64, cx: i64, cy: i64, cuartos: i64| -> (i32, i32) {
            if r == 0 {
                return (cx as i32, cy as i32);
            }
            // Ángulo = el de partida + lo recorrido / radio.
            let a = Q64::PI_2.mul(Q64::de_entero(cuartos)) + Q64::de_fraccion(s, r);
            Rumbo::de_angulo(a).punto((cx as i32, cy as i32), r as i32)
        };
        if s < h {
            return ((self.x0 + r + s) as i32, self.y0 as i32);
        }
        s -= h;
        if s < q {
            return esquina(s, self.x1 - r, self.y0 + r, 3);
        }
        s -= q;
        if s < v {
            return (self.x1 as i32, (self.y0 + r + s) as i32);
        }
        s -= v;
        if s < q {
            return esquina(s, self.x1 - r, self.y1 - r, 0);
        }
        s -= q;
        if s < h {
            return ((self.x1 - r - s) as i32, self.y1 as i32);
        }
        s -= h;
        if s < q {
            return esquina(s, self.x0 + r, self.y1 - r, 1);
        }
        s -= q;
        if s < v {
            return (self.x0 as i32, (self.y1 - r - s) as i32);
        }
        s -= v;
        esquina(s.min(q), self.x0 + r, self.y0 + r, 2)
    }
}

impl Surface {
    /// Una luz que corre por el borde de `r` (esquinas de `radio` píxeles): la cabeza en
    /// `cabeza` (fracción de la vuelta, de 0 a 1) y la cola hacia atrás, `largo` de la vuelta
    /// (fracción), de `grosor` dieciseisavos, del color `c` con `fuerza` (0 a 255) en la cabeza.
    /// Alrededor, un resplandor del mismo color, más ancho y casi transparente.
    pub fn luz_en_borde(&self, r: Rect, radio: u32, cabeza: Q64, largo: Q64, grosor: i32, c: Rgb, fuerza: u8) {
        if r.is_empty() || grosor <= 0 || fuerza == 0 {
            return;
        }
        let borde = Borde::de(r, radio, (grosor / 2) as i64);
        let total = borde.largo();
        if total <= 0 {
            return;
        }
        let inicio = Q64::de_entero(total).mul(cabeza).piso();
        let cola = Q64::de_entero(total).mul(largo).piso().clamp(16, total);
        // Un punto por píxel de cola: del más viejo (casi apagado) a la cabeza.
        let pasos = (cola / 16).max(1);
        for k in (0..=pasos).rev() {
            let s = inicio - cola * k / pasos;
            // Lo que queda de luz: (1 − k/pasos)², de 0 en la punta de la cola a 1 en la cabeza.
            let queda = (pasos - k) * 256 / pasos;
            let a = (fuerza as i64 * queda * queda / 65536) as u32;
            let p = borde.punto(s);
            // El resplandor y el núcleo. Cada punto se pisa con los de al lado: la luz se suma.
            // Fino: el resplandor apenas pasa del grosor (una vez y media) y el núcleo es la mitad.
            self.disco(p, grosor + grosor / 2, c, (a / 8) as u8);
            self.disco(p, grosor / 2 + 2, c, (a * 3 / 5) as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn el_borde_da_la_vuelta_por_sus_tramos() {
        // Sin esquinas: un cuadrado de 10 × 10 píxeles, de (0, 0) a (160, 160) dieciseisavos.
        let b = Borde::de(Rect::new(0, 0, 10, 10), 0, 0);
        assert_eq!(b.largo(), 640);
        assert_eq!(b.punto(0), (0, 0));
        assert_eq!(b.punto(80), (80, 0), "la mitad de arriba");
        assert_eq!(b.punto(160 + 80), (160, 80), "la mitad de la derecha");
        assert_eq!(b.punto(320 + 80), (80, 160), "la mitad de abajo, hacia la izquierda");
        assert_eq!(b.punto(480 + 80), (0, 80), "la mitad de la izquierda, hacia arriba");
        assert_eq!(b.punto(640 + 80), (80, 0), "da la vuelta");
        assert_eq!(b.punto(-80), (0, 80), "para atrás también");
    }

    #[test]
    fn las_esquinas_son_cuartos_de_circulo() {
        // Un círculo entero: 20 × 20 con radio 10. Cuatro esquinas, sin tramos rectos.
        let b = Borde::de(Rect::new(0, 0, 20, 20), 10, 0);
        let cuarto = b.largo() / 4;
        // Arranca arriba en el medio y a un cuarto está a la derecha, en el medio.
        assert_eq!(b.punto(0), (160, 0));
        assert_eq!(b.punto(cuarto), (320, 160));
        assert_eq!(b.punto(2 * cuarto), (160, 320));
        assert_eq!(b.punto(3 * cuarto), (0, 160));
    }

    #[test]
    fn la_luz_brilla_en_la_cabeza_y_se_apaga_en_la_cola() {
        let (w, h) = (120u32, 60u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        // El rectángulo de (10, 10) a (110, 50), sin esquinas: la vuelta mide 280 píxeles. La
        // cabeza a 1/4 de la vuelta (70 px: arriba, x = 80) y la cola de 1/8 (35 px, hacia x = 45).
        s.luz_en_borde(Rect::new(10, 10, 100, 40), 0, Q64::de_fraccion(1, 4), Q64::de_fraccion(1, 8), 32, Rgb::new(255, 255, 255), 255);
        let rojo = |x: u32, y: u32| (px[(y * w + x) as usize] >> 16) & 0xff;
        let cabeza = rojo(79, 11);
        let medio = rojo(62, 11);
        let punta = rojo(47, 11);
        assert!(cabeza > medio && medio > punta, "se apaga hacia la cola: {cabeza} {medio} {punta}");
        assert!(cabeza > 150, "la cabeza brilla: {cabeza}");
        // Adelante de la cabeza y abajo no hay luz.
        assert_eq!(rojo(95, 11), 0, "adelante de la cabeza");
        assert_eq!(rojo(60, 49), 0, "abajo");
    }
}
