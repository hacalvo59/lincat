//! Sacar los contornos de una imagen: el borde entre lo claro y lo oscuro (a un umbral de gris)
//! como vueltas cerradas de puntos sobre la cara, listas para dibujarlas en el sketch.
//!
//! El borde se sigue por cuadrados (los centros de cuatro píxeles vecinos): en cada lado que
//! cruza el umbral va un punto, en el lugar exacto entre los dos grises (así la curva no queda
//! en escalones). Alrededor de la imagen todo cuenta como oscuro: las vueltas siempre cierran.
//! Después cada vuelta se simplifica (se quitan los puntos que quedan a menos de la tolerancia
//! de la recta entre sus vecinos) y las que encierran menos del área mínima (manchas, ruido) se
//! descartan.
//!
//! Memoria: una marca por cuadrado ([`largo_marcas`]) y los puntos de una vuelta ya simplificada
//! los da quien llama.

use crate::imagen::Imagen;
use crate::ErrorRelieve;
use motor::q64::{Punto2, Q64};

/// Puntos que se miran juntos al simplificar (una recta más larga se parte).
const VENTANA: usize = 256;

/// Las marcas para una imagen de `ancho` × `alto` (un cuadrado más por lado).
pub const fn largo_marcas(ancho: usize, alto: usize) -> usize {
    (ancho + 1) * (alto + 1)
}

/// Cómo se sacan los contornos.
#[derive(Copy, Clone, Debug)]
pub struct Opciones {
    /// Lo que pasa de este gris (0…255, con la inversión de la imagen) es «adentro».
    pub umbral: u32,
    /// Lo más que un punto quitado queda lejos de la recta que lo reemplaza (mm).
    pub tolerancia: Q64,
    /// Las vueltas que encierran menos que esto no salen (mm²).
    pub area_min: Q64,
    /// Lo más de tramos de una vuelta: si tiene más, se simplifica de nuevo con el doble de
    /// tolerancia hasta que entre.
    pub max_tramos: usize,
}

/// Saca los contornos de `img`: `vuelta(puntos)` por cada vuelta cerrada (el último punto vuelve
/// al primero), en el orden en que se encuentran recorriendo la imagen de arriba hacia abajo.
/// `salida` guarda los puntos de una vuelta ya simplificada. Devuelve cuántas vueltas salieron.
pub fn contornos(img: &Imagen, op: &Opciones, marcas: &mut [u8], salida: &mut [Punto2], mut vuelta: impl FnMut(&[Punto2])) -> Result<usize, ErrorRelieve> {
    let (w, h) = (img.ancho, img.alto);
    if marcas.len() < largo_marcas(w, h) || op.umbral > 255 || op.tolerancia < Q64::CERO || op.max_tramos < 3 || salida.len() < 4 {
        return Err(ErrorRelieve::Memoria);
    }
    let marcas = &mut marcas[..largo_marcas(w, h)];
    marcas.fill(0);
    let cw = w + 1;
    let g = Grilla { img, umbral: op.umbral };
    let mut n = 0;
    for cy in 0..=h {
        for cx in 0..=w {
            let (segs, k) = g.segmentos(cx, cy);
            for s in 0..k {
                if marcas[cy * cw + cx] & (1 << s) != 0 {
                    continue;
                }
                // Una vuelta nueva: se sigue hasta volver a este segmento.
                let mut simp = Simplificador::nuevo(op.tolerancia);
                let (mut x, mut y, mut sal) = (cx, cy, segs[s].1);
                simp.agregar(g.punto(cx, cy, segs[s].0), salida)?;
                marcas[cy * cw + cx] |= 1 << s;
                loop {
                    simp.agregar(g.punto(x, y, sal), salida)?;
                    let entra;
                    (x, y, entra) = match sal {
                        ARRIBA => (x, y - 1, ABAJO),
                        DERECHA => (x + 1, y, IZQUIERDA),
                        ABAJO => (x, y + 1, ARRIBA),
                        _ => (x - 1, y, DERECHA),
                    };
                    let (ss, kk) = g.segmentos(x, y);
                    let Some(j) = (0..kk).find(|&j| ss[j].0 == entra) else {
                        // No pasa: los segmentos de un cuadrado y su vecino siempre se tocan.
                        return Err(ErrorRelieve::Contorno);
                    };
                    if marcas[y * cw + x] & (1 << j) != 0 {
                        break;
                    }
                    marcas[y * cw + x] |= 1 << j;
                    sal = ss[j].1;
                }
                let mut m = simp.terminar(salida)?;
                // El último repite el primero: se cierra solo.
                if m > 1 && salida[m - 1] == salida[0] {
                    m -= 1;
                }
                let mut tol = op.tolerancia;
                while m > op.max_tramos {
                    tol = if tol > Q64::CERO { tol + tol } else { img.lado.div_entero(4) };
                    m = simplificar_en_lugar(&mut salida[..m], tol);
                }
                if m >= 3 && area(&salida[..m]).abs() >= op.area_min {
                    vuelta(&salida[..m]);
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

/// El área con signo de una vuelta (positiva si va contra el reloj).
pub fn area(p: &[Punto2]) -> Q64 {
    let mut a = Q64::CERO;
    for k in 0..p.len() {
        a += p[k].cruz(&p[(k + 1) % p.len()]);
    }
    a.mul(Q64::MEDIO)
}

const ARRIBA: u8 = 0;
const DERECHA: u8 = 1;
const ABAJO: u8 = 2;
const IZQUIERDA: u8 = 3;

/// Los cuadrados: el (cx, cy) tiene sus esquinas en los centros de los píxeles (cx−1, cy−1),
/// (cx, cy−1), (cx, cy) y (cx−1, cy) (y para abajo); lo de afuera de la imagen es 0.
struct Grilla<'i, 'a> {
    img: &'i Imagen<'a>,
    umbral: u32,
}

impl Grilla<'_, '_> {
    fn gris(&self, x: isize, y: isize) -> u32 {
        if x < 0 || y < 0 || x >= self.img.ancho as isize || y >= self.img.alto as isize {
            0
        } else {
            self.img.gris(x as usize, y as usize)
        }
    }

    /// Las esquinas (arriba izquierda, arriba derecha, abajo derecha, abajo izquierda).
    fn esquinas(&self, cx: usize, cy: usize) -> [u32; 4] {
        let (x, y) = (cx as isize, cy as isize);
        [self.gris(x - 1, y - 1), self.gris(x, y - 1), self.gris(x, y), self.gris(x - 1, y)]
    }

    /// Los segmentos del borde que cruzan el cuadrado (del lado por donde entra al lado por
    /// donde sale), hasta dos. Van con lo de adentro a la izquierda (la imagen se ve igual que
    /// la cara): el borde de afuera de una figura va contra el reloj y el de un hueco, a favor.
    fn segmentos(&self, cx: usize, cy: usize) -> ([(u8, u8); 2], usize) {
        let e = self.esquinas(cx, cy);
        let a = |k: usize| u8::from(e[k] > self.umbral);
        let caso = a(0) << 3 | a(1) << 2 | a(2) << 1 | a(3);
        // Las sillas (dos esquinas opuestas adentro) se deciden por el medio del cuadrado.
        let medio = 2 * (e[0] + e[1] + e[2] + e[3]) > 8 * self.umbral + 4;
        let uno = |s: (u8, u8)| ([s, (0, 0)], 1);
        // Cada caso y su contrario son el mismo segmento al revés.
        match caso {
            1 => uno((ABAJO, IZQUIERDA)),
            14 => uno((IZQUIERDA, ABAJO)),
            2 => uno((DERECHA, ABAJO)),
            13 => uno((ABAJO, DERECHA)),
            3 => uno((DERECHA, IZQUIERDA)),
            12 => uno((IZQUIERDA, DERECHA)),
            4 => uno((ARRIBA, DERECHA)),
            11 => uno((DERECHA, ARRIBA)),
            6 => uno((ARRIBA, ABAJO)),
            9 => uno((ABAJO, ARRIBA)),
            8 => uno((IZQUIERDA, ARRIBA)),
            7 => uno((ARRIBA, IZQUIERDA)),
            // Unidas por el medio: se cortan las dos esquinas de afuera (como 7 y 13); si no,
            // quedan dos esquinas sueltas (como 4 y 1).
            5 if medio => ([(ARRIBA, IZQUIERDA), (ABAJO, DERECHA)], 2),
            5 => ([(ARRIBA, DERECHA), (ABAJO, IZQUIERDA)], 2),
            // Como 11 y 14; si no, como 8 y 2.
            10 if medio => ([(DERECHA, ARRIBA), (IZQUIERDA, ABAJO)], 2),
            10 => ([(IZQUIERDA, ARRIBA), (DERECHA, ABAJO)], 2),
            _ => ([(0, 0); 2], 0),
        }
    }

    /// El punto del borde en el lado `lado` del cuadrado, sobre la cara (mm). Un lado lo
    /// comparten dos cuadrados: se calcula siempre de izquierda a derecha o de arriba hacia
    /// abajo, así los dos dan el mismo punto, bit a bit.
    fn punto(&self, cx: usize, cy: usize, lado: u8) -> Punto2 {
        let (x, y) = (cx as isize, cy as isize);
        // (esquina a, esquina b, si el lado es horizontal), en píxeles.
        let ((ax, ay), horizontal) = match lado {
            ARRIBA => ((x - 1, y - 1), true),
            ABAJO => ((x - 1, y), true),
            IZQUIERDA => ((x - 1, y - 1), false),
            _ => ((x, y - 1), false),
        };
        let (bx, by) = if horizontal { (ax + 1, ay) } else { (ax, ay + 1) };
        let (va, vb) = (self.gris(ax, ay) as i64, self.gris(bx, by) as i64);
        // Donde el gris pasa por umbral + ½ (uno de los dos está arriba y el otro no).
        let t = if va == vb { Q64::MEDIO } else { Q64::de_fraccion(2 * self.umbral as i64 + 1 - 2 * va, 2 * (vb - va)) };
        let (px, py) = if horizontal { (Q64::de_entero(ax as i64) + t, Q64::de_entero(ay as i64)) } else { (Q64::de_entero(ax as i64), Q64::de_entero(ay as i64) + t) };
        let i = self.img;
        Punto2::new(i.origen.x + (px + Q64::MEDIO).mul(i.lado), i.origen.y + (Q64::de_entero(i.alto as i64) - py - Q64::MEDIO).mul(i.lado))
    }
}

/// Simplifica una línea de puntos a medida que llegan: del último punto que quedó (el ancla),
/// se sigue mientras todos los de en medio queden cerca de la recta al punto nuevo.
struct Simplificador {
    tol2: Q64,
    ventana: [Punto2; VENTANA],
    n: usize,
    ancla: Option<Punto2>,
    m: usize,
}

impl Simplificador {
    fn nuevo(tol: Q64) -> Simplificador {
        Simplificador { tol2: tol.mul(tol), ventana: [Punto2::ORIGEN; VENTANA], n: 0, ancla: None, m: 0 }
    }

    fn escribir(&mut self, p: Punto2, salida: &mut [Punto2]) -> Result<(), ErrorRelieve> {
        if self.m == salida.len() {
            return Err(ErrorRelieve::Contorno);
        }
        salida[self.m] = p;
        self.m += 1;
        self.ancla = Some(p);
        Ok(())
    }

    fn agregar(&mut self, p: Punto2, salida: &mut [Punto2]) -> Result<(), ErrorRelieve> {
        let Some(a) = self.ancla else { return self.escribir(p, salida) };
        if p == a || (self.n > 0 && p == self.ventana[self.n - 1]) {
            return Ok(());
        }
        if self.n < VENTANA && self.ventana[..self.n].iter().all(|q| cerca(a, p, *q, self.tol2)) {
            self.ventana[self.n] = p;
            self.n += 1;
            return Ok(());
        }
        // No entra: el anterior queda y es el ancla nueva.
        let ultimo = self.ventana[self.n - 1];
        self.escribir(ultimo, salida)?;
        self.ventana[0] = p;
        self.n = 1;
        Ok(())
    }

    fn terminar(mut self, salida: &mut [Punto2]) -> Result<usize, ErrorRelieve> {
        if self.n > 0 {
            let ultimo = self.ventana[self.n - 1];
            self.escribir(ultimo, salida)?;
        }
        Ok(self.m)
    }
}

/// ¿`q` queda a menos de √tol2 de la recta a → b? (sin dividir).
fn cerca(a: Punto2, b: Punto2, q: Punto2, tol2: Q64) -> bool {
    let (d, v) = (b - a, q - a);
    let l2 = d.punto(&d);
    if l2 == Q64::CERO {
        return v.punto(&v) <= tol2;
    }
    let c = d.cruz(&v);
    c.mul(c) <= tol2.mul(l2)
}

/// Vuelve a simplificar una vuelta cerrada en su lugar; devuelve cuántos puntos quedan.
fn simplificar_en_lugar(p: &mut [Punto2], tol: Q64) -> usize {
    let n = p.len();
    let mut s = Simplificador::nuevo(tol);
    for r in 0..n {
        let q = p[r];
        // Escribe a lo sumo uno por cada uno leído, antes de leer el siguiente: no pisa nada.
        let _ = s.agregar(q, p);
    }
    s.terminar(p).unwrap_or(n)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    /// Una imagen de grises dada por `f(x, y)` (centro del píxel), 1 mm por píxel.
    fn imagen(w: usize, h: usize, f: impl Fn(f64, f64) -> u32) -> Vec<u32> {
        (0..w * h).map(|k| { let g = f((k % w) as f64 + 0.5, (k / w) as f64 + 0.5).min(255); 0xFF00_0000 | g << 16 | g << 8 | g }).collect()
    }

    fn sacar(img: &Imagen, op: &Opciones) -> Vec<Vec<Punto2>> {
        let mut marcas = vec![0u8; largo_marcas(img.ancho, img.alto)];
        let mut salida = vec![Punto2::ORIGEN; 4096];
        let mut v = Vec::new();
        let n = contornos(img, op, &mut marcas, &mut salida, |p| v.push(p.to_vec())).unwrap();
        assert_eq!(n, v.len());
        v
    }

    const OP: Opciones = Opciones { umbral: 127, tolerancia: Q64::de_fraccion(1, 20), area_min: Q64::CERO, max_tramos: 256 };

    #[test]
    fn un_cuadrado_claro_da_su_borde() {
        // Un cuadrado blanco de 10 × 10 píxeles en una imagen negra de 20 × 20: el borde está
        // a medio camino entre los centros de un píxel blanco y uno negro (sobre el borde del
        // píxel); con los rincones cortados en diagonal (medio píxel), 8 puntos.
        let px = imagen(20, 20, |x, y| if (5.0..15.0).contains(&x) && (5.0..15.0).contains(&y) { 255 } else { 0 });
        let img = Imagen { ancho: 20, alto: 20, px: &px, origen: Punto2::ORIGEN, lado: Q64::UNO, invertir: false };
        let v = sacar(&img, &OP);
        assert_eq!(v.len(), 1);
        let p = &v[0];
        assert_eq!(p.len(), 8, "{:?}", p.iter().map(|q| (num(q.x), num(q.y))).collect::<Vec<_>>());
        for q in p {
            let (x, y) = (num(q.x), num(q.y));
            assert!((4.99..=15.01).contains(&x) && (4.99..=15.01).contains(&y), "({x}, {y})");
            assert!([5.0, 15.0].iter().any(|b| (x - b).abs() < 0.51) && [5.0, 15.0].iter().any(|b| (y - b).abs() < 0.51), "en el borde: ({x}, {y})");
        }
        let a = num(area(p)).abs();
        assert!((a - 99.5).abs() < 0.01, "10 × 10 menos los rincones: {a}");
        // Invertida: lo de afuera (negro) es adentro, más el marco de afuera de la imagen.
        let inv = sacar(&Imagen { invertir: true, ..img }, &OP);
        assert_eq!(inv.len(), 2, "el borde de la imagen y el del cuadrado");
    }

    #[test]
    fn un_circulo_gris_sale_redondo_y_liviano() {
        // Un disco de radio 30 con el borde suave (los grises del medio): la vuelta queda a la
        // tolerancia del círculo y con pocos puntos.
        let px = imagen(80, 80, |x, y| { let d = ((x - 40.0).powi(2) + (y - 40.0).powi(2)).sqrt(); (255.0 * (31.0 - d).clamp(0.0, 2.0) / 2.0) as u32 });
        let img = Imagen { ancho: 80, alto: 80, px: &px, origen: Punto2::de_enteros(100, 0), lado: Q64::UNO, invertir: false };
        let v = sacar(&img, &OP);
        assert_eq!(v.len(), 1);
        let p = &v[0];
        assert!(p.len() < 120 && p.len() > 30, "{} puntos", p.len());
        for q in p {
            let r = ((num(q.x) - 140.0).powi(2) + (num(q.y) - 40.0).powi(2)).sqrt();
            assert!((r - 30.0).abs() < 0.3, "radio {r}");
        }
        assert!(area(p) > Q64::CERO, "contra el reloj (y para arriba en la cara)");
        // Con un tope de 16 tramos: se simplifica más hasta que entra.
        let v = sacar(&img, &Opciones { max_tramos: 16, ..OP });
        assert!(v[0].len() <= 16 && v[0].len() >= 8, "{}", v[0].len());
    }

    #[test]
    fn letra_con_hueco_y_manchas() {
        // Un aro (radio 20 con hueco de 10) y tres manchas de un píxel: con área mínima, solo
        // el aro (su borde de afuera y el del hueco, en sentidos contrarios).
        let px = imagen(60, 60, |x, y| {
            let d = ((x - 30.0).powi(2) + (y - 30.0).powi(2)).sqrt();
            let mancha = [(3.5, 3.5), (56.5, 10.5), (5.5, 55.5)].iter().any(|&(a, b)| (x - a).abs() < 0.6 && (y - b).abs() < 0.6);
            if (10.0..20.0).contains(&d) || mancha { 255 } else { 0 }
        });
        let img = Imagen { ancho: 60, alto: 60, px: &px, origen: Punto2::ORIGEN, lado: Q64::UNO, invertir: false };
        assert_eq!(sacar(&img, &OP).len(), 5);
        let v = sacar(&img, &Opciones { area_min: Q64::de_entero(4), ..OP });
        assert_eq!(v.len(), 2);
        let (a0, a1) = (area(&v[0]), area(&v[1]));
        assert!(a0.es_negativo() != a1.es_negativo(), "el hueco va al revés");
        let mut aa = [num(a0).abs(), num(a1).abs()];
        aa.sort_by(f64::total_cmp);
        assert!((aa[0] - 314.16).abs() < 15.0 && (aa[1] - 1256.6).abs() < 30.0, "{aa:?}");
    }

    #[test]
    fn errores_y_siempre_igual() {
        let px = imagen(30, 30, |x, y| (x * 7.0 + y * 3.0) as u32 % 256);
        let img = Imagen { ancho: 30, alto: 30, px: &px, origen: Punto2::ORIGEN, lado: Q64::de_fraccion(1, 2), invertir: false };
        let mut marcas = vec![0u8; largo_marcas(30, 30) - 1];
        let mut salida = vec![Punto2::ORIGEN; 4096];
        assert_eq!(contornos(&img, &OP, &mut marcas, &mut salida, |_| {}), Err(ErrorRelieve::Memoria));
        let mut marcas = vec![0u8; largo_marcas(30, 30)];
        let mut chica = vec![Punto2::ORIGEN; 4];
        assert_eq!(contornos(&img, &Opciones { tolerancia: Q64::CERO, ..OP }, &mut marcas, &mut chica, |_| {}), Err(ErrorRelieve::Contorno), "no entra una vuelta");
        assert_eq!(sacar(&img, &OP), sacar(&img, &OP));
    }
}
