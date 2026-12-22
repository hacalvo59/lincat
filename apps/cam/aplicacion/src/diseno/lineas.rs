//! Líneas especiales del croquis: la paralela por un punto, la perpendicular desde un punto y
//! la más cercana entre dos figuras. Aquí solo va la cuenta (Q64): el diseño crea la línea con
//! ella y la ata con las relaciones del croquis.

use motor::q64::{Punto2, Q64};

/// Lo que se toca menos que esto (mm) se toma como que se toca.
const TOCA: Q64 = Q64(18_446_744_073_709); // ≈ 1 µm

/// Una figura del croquis, con sus medidas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Figura {
    Segmento(Punto2, Punto2),
    Circulo(Punto2, Q64),
    /// Centro, radio, ángulo del comienzo y barrido antihorario (0 < barrido ≤ 2π).
    Arco { c: Punto2, r: Q64, desde: Q64, barrido: Q64 },
}

/// El pie de `p` en la recta que pasa por `a` y `b` (`None` si `a` = `b`).
pub fn pie_en_recta(a: Punto2, b: Punto2, p: Punto2) -> Option<Punto2> {
    let d = b - a;
    let l2 = d.punto(&d);
    if l2 == Q64::CERO {
        return None;
    }
    // d · ((p − a)·d) / |d|², multiplicando antes de dividir (así no se redondea t).
    let n = (p - a).punto(&d);
    Some(a + Punto2::new(d.x.mul_div(n, l2), d.y.mul_div(n, l2)))
}

/// La paralela al segmento `a`–`b` que pasa por `p`: el mismo segmento corrido de costado.
pub fn paralela(a: Punto2, b: Punto2, p: Punto2) -> Option<(Punto2, Punto2)> {
    let corrimiento = p - pie_en_recta(a, b, p)?;
    Some((a + corrimiento, b + corrimiento))
}

/// El pie de la perpendicular desde `p` a la figura: en la recta del segmento (aunque caiga
/// afuera) o en la circunferencia del círculo o del arco. `None` si no hay una sola.
pub fn perpendicular(f: Figura, p: Punto2) -> Option<Punto2> {
    match f {
        Figura::Segmento(a, b) => pie_en_recta(a, b, p),
        Figura::Circulo(c, r) | Figura::Arco { c, r, .. } => radial(c, r, p),
    }
}

/// El punto de la circunferencia en la dirección de `p` (`None` si `p` es el centro).
fn radial(c: Punto2, r: Q64, p: Punto2) -> Option<Punto2> {
    let d = p - c;
    if d.longitud() == Q64::CERO {
        return None;
    }
    Some(c + d.normalizar().escalar(r))
}

/// ¿El ángulo de `p` alrededor de `c` cae en el arco?
fn en_arco(c: Punto2, desde: Q64, barrido: Q64, p: Punto2) -> bool {
    croquis::angulo_positivo((p - c).angulo() - desde) <= barrido
}

/// Los extremos de la figura (el círculo no tiene).
fn extremos(f: Figura) -> [Option<Punto2>; 2] {
    match f {
        Figura::Segmento(a, b) => [Some(a), Some(b)],
        Figura::Circulo(..) => [None, None],
        Figura::Arco { c, r, desde, barrido } => [Some(c.polar(r, desde)), Some(c.polar(r, desde + barrido))],
    }
}

/// El punto de la figura más cerca de `p`.
fn mas_cerca_de(f: Figura, p: Punto2) -> Punto2 {
    match f {
        Figura::Segmento(a, b) => {
            let d = b - a;
            let l2 = d.punto(&d);
            if l2 == Q64::CERO {
                return a;
            }
            let t = ((p - a).punto(&d) / l2).clamp(Q64::CERO, Q64::UNO);
            a + d.escalar(t)
        }
        Figura::Circulo(c, r) => radial(c, r, p).unwrap_or(c.polar(r, Q64::CERO)),
        Figura::Arco { c, r, desde, barrido } => match radial(c, r, p) {
            Some(q) if en_arco(c, desde, barrido, q) => q,
            _ => {
                let (a, b) = (c.polar(r, desde), c.polar(r, desde + barrido));
                if a.distancia(&p) <= b.distancia(&p) { a } else { b }
            }
        },
    }
}

/// Centro y radio de un círculo o un arco.
fn circunferencia(f: Figura) -> Option<(Punto2, Q64)> {
    match f {
        Figura::Segmento(..) => None,
        Figura::Circulo(c, r) | Figura::Arco { c, r, .. } => Some((c, r)),
    }
}

/// ¿El punto (que está en la circunferencia) es de la figura?
fn es_de(f: Figura, q: Punto2) -> bool {
    match f {
        Figura::Arco { c, desde, barrido, .. } => en_arco(c, desde, barrido, q),
        _ => true,
    }
}

/// ¿Las dos figuras se tocan o se cortan?
fn se_tocan(f1: Figura, f2: Figura) -> bool {
    match (f1, f2) {
        (Figura::Segmento(a, b), Figura::Segmento(c, d)) => segmentos_se_cortan(a, b, c, d),
        (Figura::Segmento(a, b), otra) | (otra, Figura::Segmento(a, b)) => {
            let Some((c, r)) = circunferencia(otra) else { return false };
            cortes_recta_circulo(a, b, c, r).into_iter().flatten().any(|q| es_de(otra, q))
        }
        _ => {
            let (Some((c1, r1)), Some((c2, r2))) = (circunferencia(f1), circunferencia(f2)) else { return false };
            cortes_circulos(c1, r1, c2, r2).into_iter().flatten().any(|q| es_de(f1, q) && es_de(f2, q))
        }
    }
}

/// ¿Se cortan (o se tocan) los segmentos `a`–`b` y `c`–`d`?
fn segmentos_se_cortan(a: Punto2, b: Punto2, c: Punto2, d: Punto2) -> bool {
    let signo = |v: Q64| if v > TOCA.mul(TOCA) { 1 } else if v < -TOCA.mul(TOCA) { -1 } else { 0 };
    let (o1, o2) = (signo((b - a).cruz(&(c - a))), signo((b - a).cruz(&(d - a))));
    let (o3, o4) = (signo((d - c).cruz(&(a - c))), signo((d - c).cruz(&(b - c))));
    if o1 != o2 && o3 != o4 && o1 * o2 <= 0 && o3 * o4 <= 0 {
        return true;
    }
    // Alineados o tocándose en un extremo: lo dice la distancia.
    [(a, c, d), (b, c, d), (c, a, b), (d, a, b)].iter().any(|&(p, u, v)| croquis::distancia_segmento(p, u, v) <= TOCA)
}

/// Los puntos donde el segmento `a`–`b` corta la circunferencia (`c`, `r`).
fn cortes_recta_circulo(a: Punto2, b: Punto2, c: Punto2, r: Q64) -> [Option<Punto2>; 2] {
    let Some(pie) = pie_en_recta(a, b, c) else { return [None, None] };
    let h = pie.distancia(&c);
    if h > r + TOCA {
        return [None, None];
    }
    let medio = (r.mul(r) - h.mul(h)).max(Q64::CERO).raiz();
    let u = (b - a).normalizar();
    let en_segmento = |q: Punto2| croquis::distancia_segmento(q, a, b) <= TOCA;
    let (q1, q2) = (pie + u.escalar(medio), pie - u.escalar(medio));
    [Some(q1).filter(|q| en_segmento(*q)), Some(q2).filter(|q| en_segmento(*q))]
}

/// Los puntos donde se cortan dos circunferencias.
fn cortes_circulos(c1: Punto2, r1: Q64, c2: Punto2, r2: Q64) -> [Option<Punto2>; 2] {
    let d = c1.distancia(&c2);
    if d == Q64::CERO || d > r1 + r2 + TOCA || d < (r1 - r2).abs() - TOCA {
        return [None, None];
    }
    // Desde c1, a lo largo de la línea de centros: a = (d² + r1² − r2²) / 2d.
    let a = (d.mul(d) + r1.mul(r1) - r2.mul(r2)) / (d + d);
    let h = (r1.mul(r1) - a.mul(a)).max(Q64::CERO).raiz();
    let u = (c2 - c1).normalizar();
    let m = c1 + u.escalar(a);
    let n = u.izquierda();
    [Some(m + n.escalar(h)), Some(m - n.escalar(h))]
}

/// La línea más corta entre dos figuras: (el punto en la primera, el punto en la segunda).
/// `None` si se tocan o se cortan, o si son dos circunferencias con el mismo centro (todas
/// las líneas miden lo mismo).
pub fn mas_cercana(f1: Figura, f2: Figura) -> Option<(Punto2, Punto2)> {
    if se_tocan(f1, f2) {
        return None;
    }
    let mut mejor: Option<(Punto2, Punto2, Q64)> = None;
    let mut probar = |p: Punto2, q: Punto2| {
        let d = p.distancia(&q);
        if mejor.is_none_or(|(_, _, m)| d < m) {
            mejor = Some((p, q, d));
        }
    };
    // Los extremos de cada una contra la otra.
    for p in extremos(f1).into_iter().flatten() {
        probar(p, mas_cerca_de(f2, p));
    }
    for q in extremos(f2).into_iter().flatten() {
        probar(mas_cerca_de(f1, q), q);
    }
    // Lo de adentro de las figuras: por los centros.
    match (circunferencia(f1), circunferencia(f2)) {
        (Some((c1, r1)), Some((c2, r2))) => {
            if c1.distancia(&c2) == Q64::CERO {
                return None;
            }
            // Sobre la línea de centros: los dos puntos de cada circunferencia.
            let u = (c2 - c1).normalizar();
            for s1 in [r1, -r1] {
                for s2 in [r2, -r2] {
                    let (p, q) = (c1 + u.escalar(s1), c2 + u.escalar(s2));
                    if es_de(f1, p) && es_de(f2, q) {
                        probar(p, q);
                    }
                }
            }
        }
        (Some((c, r)), None) => {
            let Figura::Segmento(a, b) = f2 else { return None };
            let q = mas_cerca_de(Figura::Segmento(a, b), c);
            for p in [radial(c, r, q), radial(c, r, q).map(|p| c + c - p)].into_iter().flatten() {
                if es_de(f1, p) {
                    probar(p, mas_cerca_de(f2, p));
                }
            }
        }
        (None, Some((c, r))) => {
            let Figura::Segmento(a, b) = f1 else { return None };
            let p = mas_cerca_de(Figura::Segmento(a, b), c);
            for q in [radial(c, r, p), radial(c, r, p).map(|q| c + c - q)].into_iter().flatten() {
                if es_de(f2, q) {
                    probar(mas_cerca_de(f1, q), q);
                }
            }
        }
        (None, None) => {}
    }
    mejor.filter(|m| m.2 > TOCA).map(|(p, q, _)| (p, q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> Punto2 {
        Punto2::de_enteros(x, y)
    }
    fn cerca(a: Punto2, b: Punto2) -> bool {
        a.cerca(&b, Q64::de_fraccion(1, 10_000))
    }

    #[test]
    fn la_paralela_pasa_por_el_punto() {
        let (a, b) = paralela(p(0, 0), p(10, 0), p(3, 5)).unwrap();
        assert_eq!((a, b), (p(0, 5), p(10, 5)));
        let (a, b) = paralela(p(0, 0), p(10, 10), p(10, 0)).unwrap();
        assert!(cerca(a, p(5, -5)) && cerca(b, p(15, 5)), "{a:?} {b:?}");
        assert_eq!(paralela(p(1, 1), p(1, 1), p(3, 5)), None, "un segmento sin largo no tiene dirección");
    }

    #[test]
    fn el_pie_de_la_perpendicular() {
        assert_eq!(perpendicular(Figura::Segmento(p(0, 0), p(10, 0)), p(20, 7)), Some(p(20, 0)), "en la recta, aunque caiga afuera");
        let q = perpendicular(Figura::Circulo(p(0, 0), Q64::de_entero(5)), p(0, 9)).unwrap();
        assert!(cerca(q, p(0, 5)), "{q:?}");
        assert_eq!(perpendicular(Figura::Circulo(p(0, 0), Q64::de_entero(5)), p(0, 0)), None, "desde el centro, cualquiera");
    }

    #[test]
    fn la_mas_cercana_entre_segmentos() {
        // Paralelos de distinto largo: del extremo del corto al largo.
        let (a, b) = mas_cercana(Figura::Segmento(p(0, 0), p(10, 0)), Figura::Segmento(p(4, 3), p(6, 3))).unwrap();
        assert_eq!(a.distancia(&b), Q64::de_entero(3));
        // En T sin tocarse: del extremo al medio del otro.
        assert_eq!(mas_cercana(Figura::Segmento(p(0, 0), p(10, 0)), Figura::Segmento(p(5, 2), p(5, 8))), Some((p(5, 0), p(5, 2))));
        // Cruzados o tocándose: no hay.
        assert_eq!(mas_cercana(Figura::Segmento(p(0, 0), p(10, 10)), Figura::Segmento(p(0, 10), p(10, 0))), None);
        assert_eq!(mas_cercana(Figura::Segmento(p(0, 0), p(10, 0)), Figura::Segmento(p(10, 0), p(10, 5))), None);
    }

    #[test]
    fn la_mas_cercana_con_circulos_y_arcos() {
        let cinco = Q64::de_entero(5);
        // Recta y círculo separados: del pie al círculo, por el centro.
        let (a, b) = mas_cercana(Figura::Segmento(p(-10, 0), p(10, 0)), Figura::Circulo(p(0, 10), cinco)).unwrap();
        assert!(cerca(a, p(0, 0)) && cerca(b, p(0, 5)), "{a:?} {b:?}");
        // Dos círculos separados: por la línea de centros.
        let (a, b) = mas_cercana(Figura::Circulo(p(0, 0), cinco), Figura::Circulo(p(20, 0), cinco)).unwrap();
        assert!(cerca(a, p(5, 0)) && cerca(b, p(15, 0)), "{a:?} {b:?}");
        // Uno adentro de otro: del chico al grande, del lado donde están más juntos.
        let (a, b) = mas_cercana(Figura::Circulo(p(0, 0), Q64::de_entero(20)), Figura::Circulo(p(10, 0), cinco)).unwrap();
        assert!(cerca(a, p(20, 0)) && cerca(b, p(15, 0)), "{a:?} {b:?}");
        // Mismo centro: no hay una sola; cortándose: no hay.
        assert_eq!(mas_cercana(Figura::Circulo(p(0, 0), cinco), Figura::Circulo(p(0, 0), Q64::de_entero(9))), None);
        assert_eq!(mas_cercana(Figura::Circulo(p(0, 0), cinco), Figura::Circulo(p(8, 0), cinco)), None);
        assert_eq!(mas_cercana(Figura::Segmento(p(-10, 0), p(10, 0)), Figura::Circulo(p(0, 3), cinco)), None);
        // Un arco de arriba (de 0 a π) y una recta abajo: lo más cerca son sus extremos.
        let arco = Figura::Arco { c: p(0, 10), r: cinco, desde: Q64::CERO, barrido: Q64::PI };
        let (a, b) = mas_cercana(Figura::Segmento(p(-10, 0), p(10, 0)), arco).unwrap();
        assert!(cerca(b, p(5, 10)) || cerca(b, p(-5, 10)), "{b:?}");
        assert_eq!(a.distancia(&b), Q64::de_entero(10));
        // La recta corta el círculo pero no el arco: hay línea.
        let arco = Figura::Arco { c: p(0, 0), r: cinco, desde: Q64::CERO, barrido: Q64::PI };
        let (a, b) = mas_cercana(Figura::Segmento(p(-10, -3), p(10, -3)), arco).unwrap();
        assert_eq!(a.distancia(&b), Q64::de_entero(3), "{a:?} {b:?}");
    }
}
