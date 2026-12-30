//! El puntero del ratón: un triángulo negro con las tres puntas redondeadas y un filo claro
//! fino (para que se vea sobre lo oscuro). No hay compositor que lo ponga: lo dibuja la app,
//! al final de cada cuadro.
//!
//! La forma se calcula una sola vez, al compilar, con enteros: cada píxel se mira en 4 × 4
//! puntos y se cuenta cuántos caen adentro (el borde queda suave, sin escalones). Un punto
//! está adentro si está a menos de `radio` de un triángulo interior (así las puntas quedan
//! redondeadas): se comparan distancias al cuadrado, sin raíces.

use motor::Point2D;
use rustgraph_render::{Rgb, Surface};

/// Lo que mide la imagen del puntero, en píxeles.
pub const ANCHO_PUNTERO: usize = 24;
pub const ALTO_PUNTERO: usize = 22;

/// Puntos por píxel en cada eje (4 × 4 = 16 muestras).
const SUB: i64 = 4;
/// Unidad de las medidas: 1/8 de píxel.
const U: i64 = 8;

/// El triángulo interior (en 1/8 de píxel, con un píxel de margen para el filo).
const TRIANGULO: [(i64, i64); 3] = [(36, 36), (83, 138), (138, 83)];
/// Cuánto se redondea: el cuerpo negro y el filo claro, que lo rodea.
const RADIO_CUERPO: i64 = 3 * U / 2;
const RADIO_FILO: i64 = 3 * U / 2 + 5 * U / 4;

/// ¿`p` está dentro del triángulo (cualquier sentido de giro)?
const fn dentro(p: (i64, i64)) -> bool {
    let mut pos = false;
    let mut neg = false;
    let mut i = 0;
    while i < 3 {
        let a = TRIANGULO[i];
        let b = TRIANGULO[(i + 1) % 3];
        let c = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
        if c > 0 {
            pos = true;
        }
        if c < 0 {
            neg = true;
        }
        i += 1;
    }
    !(pos && neg)
}

/// ¿`p` está a `r` o menos del segmento `a`–`b`? (todo al cuadrado, sin raíces)
const fn cerca_del_lado(p: (i64, i64), a: (i64, i64), b: (i64, i64), r: i64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (px, py) = (p.0 - a.0, p.1 - a.1);
    let largo2 = dx * dx + dy * dy;
    let t = px * dx + py * dy;
    if t <= 0 {
        return px * px + py * py <= r * r;
    }
    if t >= largo2 {
        let (qx, qy) = (p.0 - b.0, p.1 - b.1);
        return qx * qx + qy * qy <= r * r;
    }
    let cruz = px * dy - py * dx;
    cruz * cruz <= r * r * largo2
}

const fn adentro(p: (i64, i64), r: i64) -> bool {
    dentro(p) || cerca_del_lado(p, TRIANGULO[0], TRIANGULO[1], r) || cerca_del_lado(p, TRIANGULO[1], TRIANGULO[2], r) || cerca_del_lado(p, TRIANGULO[2], TRIANGULO[0], r)
}

/// La cobertura (0 a 16) de cada píxel con radio `r`.
const fn mascara(r: i64) -> [[u8; ANCHO_PUNTERO]; ALTO_PUNTERO] {
    let mut m = [[0u8; ANCHO_PUNTERO]; ALTO_PUNTERO];
    let mut y = 0;
    while y < ALTO_PUNTERO {
        let mut x = 0;
        while x < ANCHO_PUNTERO {
            let mut n = 0;
            let mut sy = 0;
            while sy < SUB {
                let mut sx = 0;
                while sx < SUB {
                    // El centro de cada muestra, en 1/8 de píxel.
                    let p = (x as i64 * U + (2 * sx + 1) * U / (2 * SUB), y as i64 * U + (2 * sy + 1) * U / (2 * SUB));
                    if adentro(p, r) {
                        n += 1;
                    }
                    sx += 1;
                }
                sy += 1;
            }
            m[y][x] = n;
            x += 1;
        }
        y += 1;
    }
    m
}

const CUERPO: [[u8; ANCHO_PUNTERO]; ALTO_PUNTERO] = mascara(RADIO_CUERPO);
const FILO: [[u8; ANCHO_PUNTERO]; ALTO_PUNTERO] = mascara(RADIO_FILO);

/// La punta: el primer píxel negro de arriba (el de más a la izquierda en su fila).
const PUNTA: (i32, i32) = {
    let mut y = 0;
    let mut punta = (0, 0);
    let mut hallada = false;
    while y < ALTO_PUNTERO && !hallada {
        let mut x = 0;
        while x < ANCHO_PUNTERO {
            if CUERPO[y][x] >= 8 {
                punta = (x as i32, y as i32);
                hallada = true;
                break;
            }
            x += 1;
        }
        y += 1;
    }
    punta
};

/// Dibuja el puntero con la punta en `p`.
pub fn dibujar_puntero(s: &Surface, p: Point2D) {
    let (x0, y0) = (p.x - PUNTA.0, p.y - PUNTA.1);
    let (claro, negro) = (Rgb::new(235, 235, 235), Rgb::new(0, 0, 0));
    for y in 0..ALTO_PUNTERO {
        for x in 0..ANCHO_PUNTERO {
            let (f, c) = (FILO[y][x], CUERPO[y][x]);
            let (px, py) = (x0 + x as i32, y0 + y as i32);
            if f > 0 {
                s.blend_pixel(px, py, claro, (f as u32 * 255 / 16) as u8);
            }
            if c > 0 {
                s.blend_pixel(px, py, negro, (c as u32 * 255 / 16) as u8);
            }
        }
    }
}

/// Largo de cada brazo de la cruz, desde el centro, en píxeles.
pub const BRAZO_CRUZ: i32 = 14;
/// El hueco del centro: el punto que se marca queda a la vista.
const HUECO_CRUZ: i32 = 3;

/// Dibuja la cruz de dibujar con el centro en `p`: cuatro brazos finos y claros, con un filo
/// oscuro de un píxel a cada lado (se ve sobre lo claro y sobre lo oscuro), y un hueco en el
/// centro para que se vea el punto. Es el puntero para marcar un punto exacto en un dibujo.
pub fn dibujar_cruz(s: &Surface, p: Point2D) {
    let (claro, negro) = (Rgb::new(235, 235, 235), Rgb::new(0, 0, 0));
    for d in HUECO_CRUZ..=BRAZO_CRUZ {
        for (sx, sy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (x, y) = (p.x + sx * d, p.y + sy * d);
            // El filo, a los dos lados del brazo.
            s.blend_pixel(x + sy, y + sx, negro, 150);
            s.blend_pixel(x - sy, y - sx, negro, 150);
            s.blend_pixel(x, y, claro, 255);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_cruz_deja_el_centro_libre_y_tiene_sus_cuatro_brazos() {
        let mut px = [0u32; 41 * 41];
        // SAFETY: `px` mide 41 × 41 y vive más que la superficie.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 41, 41, 41, 16, 8, 0) };
        dibujar_cruz(&s, Point2D::new(20, 20));
        let en = |x: i32, y: i32| px[(y * 41 + x) as usize] & 0xFF_FFFF;
        let claro = (235 << 16) | (235 << 8) | 235;
        // El centro y el hueco, sin tocar.
        for d in 0..HUECO_CRUZ {
            assert_eq!(en(20 + d, 20), 0);
        }
        // Los cuatro brazos, claros hasta su largo y no más.
        for (sx, sy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for d in HUECO_CRUZ..=BRAZO_CRUZ {
                assert_eq!(en(20 + sx * d, 20 + sy * d), claro, "brazo {sx},{sy} en {d}");
            }
            assert_eq!(en(20 + sx * (BRAZO_CRUZ + 1), 20 + sy * (BRAZO_CRUZ + 1)), 0);
        }
    }

    #[test]
    fn la_forma_entra_entera_y_tiene_punta() {
        // Nada toca el borde de la imagen (el filo entero entra).
        for y in 0..ALTO_PUNTERO {
            for x in 0..ANCHO_PUNTERO {
                if x == 0 || y == 0 || x == ANCHO_PUNTERO - 1 || y == ALTO_PUNTERO - 1 {
                    assert_eq!(FILO[y][x], 0, "el filo toca el borde en {x},{y}");
                }
                // El cuerpo negro siempre queda dentro del filo claro.
                assert!(CUERPO[y][x] <= FILO[y][x]);
            }
        }
        // El centro del triángulo, lleno; la punta, arriba a la izquierda.
        assert_eq!(CUERPO[10][10], 16);
        assert!(PUNTA.0 <= 4 && PUNTA.1 <= 3, "{PUNTA:?}");
    }

    #[test]
    fn las_puntas_son_redondeadas() {
        // Arriba y abajo, el negro empieza y termina de a poco: la primera y la última fila con
        // cuerpo suman menos de tres píxeles llenos (la punta es chica y suave).
        let filas: [usize; 2] = [
            (0..ALTO_PUNTERO).find(|&y| CUERPO[y].iter().any(|&c| c > 0)).unwrap(),
            (0..ALTO_PUNTERO).rev().find(|&y| CUERPO[y].iter().any(|&c| c > 0)).unwrap(),
        ];
        for y in filas {
            assert!(CUERPO[y].iter().map(|&c| c as u32).sum::<u32>() < 48, "fila {y}: {:?}", CUERPO[y]);
        }
        // La punta de la derecha también.
        let x = (0..ANCHO_PUNTERO).rev().find(|&x| (0..ALTO_PUNTERO).any(|y| CUERPO[y][x] > 0)).unwrap();
        assert!((0..ALTO_PUNTERO).map(|y| CUERPO[y][x] as u32).sum::<u32>() < 48);
    }
}
