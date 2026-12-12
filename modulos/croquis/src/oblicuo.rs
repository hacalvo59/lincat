//! **Lo oblicuo en la pasada exacta** (2026-12-06; en Q64 desde 2026-12-07): las relaciones que
//! no son horizontales ni verticales, propagadas con las operaciones del número (Q64: un
//! redondeo de 2⁻⁶⁴ cada una) y las cruces y los productos escalares exactos en 256 bits.
//!
//! - Concéntrico: los centros, copiados (exacto).
//! - Punto medio: (a + b) / 2.
//! - Simétrico: el reflejo sobre la recta.
//! - Paralelo / perpendicular con una distancia: el punto a esa distancia en la dirección de la
//!   otra recta (la unidad).
//! - Tangente recta–arco desde un punto conocido: el punto de contacto.
//! - Ángulo con una distancia: la dirección de la otra recta girada (seno y coseno).
//!
//! La revisión dice 2 (exacta), 1 (dentro de lo que dejan unos redondeos) o 0.

use crate::restriccion::Tipo;
use crate::{Croquis, Forma};
use motor::q64::{Ancho, Punto2, Q64};

/// La marca de «todavía no conocido» en las posiciones.
pub const NO: i128 = i128::MIN;

fn conocido(xs: &[i128], ys: &[i128], p: u16) -> bool {
    xs[p as usize] != NO && ys[p as usize] != NO
}

fn en(xs: &[i128], ys: &[i128], p: u16) -> Punto2 {
    Punto2::new(Q64(xs[p as usize]), Q64(ys[p as usize]))
}

fn poner(xs: &mut [i128], ys: &mut [i128], p: u16, q: Punto2) -> bool {
    xs[p as usize] = q.x.0;
    ys[p as usize] = q.y.0;
    true
}

fn linea(c: &Croquis, e: u16) -> Option<(u16, u16)> {
    match c.forma(e) {
        Forma::Linea { a, b } => Some((a, b)),
        _ => None,
    }
}

fn centro(c: &Croquis, e: u16) -> Option<u16> {
    match c.forma(e) {
        Forma::Arco { c: x, .. } | Forma::Circulo { c: x, .. } => Some(x),
        _ => None,
    }
}

/// La distancia de una cota entre a y b, si la hay.
fn distancia(c: &Croquis, a: u16, b: u16) -> Option<Q64> {
    c.vivas_restricciones().find_map(|r| match c.restricciones[r as usize].tipo {
        Tipo::Distancia { a: x, b: y, v } if (x == a && y == b) || (x == b && y == a) => Some(v),
        _ => None,
    })
}

/// La dirección `u` agrandada a unos 2¹⁰⁰ en crudo (los bits de sobra, como antes el Q62 sobre el
/// Q32): así la raíz de su largo tiene 36 bits más que el resultado y no agranda el error.
fn agrandar(u: Punto2) -> Punto2 {
    let bits = 128 - (u.x.0.unsigned_abs() | u.y.0.unsigned_abs()).leading_zeros();
    let k = 100u32.saturating_sub(bits);
    Punto2::new(Q64(u.x.0 << k), Q64(u.y.0 << k))
}

/// La dirección `u` girada el ángulo `v`.
fn girar(u: Punto2, v: Q64) -> Punto2 {
    let (s, co) = v.sin_cos();
    Punto2::new(u.x * co - u.y * s, u.x * s + u.y * co)
}

/// b = a + L·u/|u| (u una dirección de cualquier largo), con el sentido de la aproximación del
/// resolutor: L·u exacto en 256 bits y una sola división por coordenada.
fn a_distancia(c: &Croquis, xs: &mut [i128], ys: &mut [i128], a: u16, b: u16, u: Punto2) -> bool {
    let Some(l) = distancia(c, a, b) else { return false };
    let u = agrandar(u);
    let lu = u.longitud();
    if lu.0 == 0 {
        return false;
    }
    let aprox = (c.p(b) - c.p(a)).punto_ancho(&u);
    let l = if aprox < Ancho::CERO { -l } else { l };
    let pa = en(xs, ys, a);
    let paso = |k: Q64| Q64(Ancho::mul(l.0, k.0).dividir(lu.0).unwrap_or(0));
    poner(xs, ys, b, Punto2::new(pa.x + paso(u.x), pa.y + paso(u.y)))
}

/// Una pasada de las reglas oblicuas. Devuelve si cambió algo.
pub fn propagar(c: &Croquis, xs: &mut [i128], ys: &mut [i128]) -> bool {
    let mut cambio = false;
    for r in 0..c.n_restricciones {
        let tipo = c.restricciones[r].tipo;
        match tipo {
            Tipo::Concentrico { e1, e2 } => {
                if let (Some(a), Some(b)) = (centro(c, e1), centro(c, e2)) {
                    for (s, t) in [(a, b), (b, a)] {
                        if conocido(xs, ys, s) && !conocido(xs, ys, t) {
                            cambio |= poner(xs, ys, t, en(xs, ys, s));
                        }
                    }
                }
            }
            Tipo::PuntoMedio { p, e } => {
                let Some((a, b)) = linea(c, e) else { continue };
                if conocido(xs, ys, a) && conocido(xs, ys, b) && !conocido(xs, ys, p) {
                    let s = en(xs, ys, a) + en(xs, ys, b);
                    cambio |= poner(xs, ys, p, Punto2::new(s.x.div_entero(2), s.y.div_entero(2)));
                } else {
                    for (s, t) in [(a, b), (b, a)] {
                        if conocido(xs, ys, p) && conocido(xs, ys, s) && !conocido(xs, ys, t) {
                            let (m, q) = (en(xs, ys, p), en(xs, ys, s));
                            cambio |= poner(xs, ys, t, m + m - q);
                        }
                    }
                }
            }
            Tipo::Simetrico { p, q, e } => {
                let Some((a, b)) = linea(c, e) else { continue };
                if !(conocido(xs, ys, a) && conocido(xs, ys, b)) {
                    continue;
                }
                let pa = en(xs, ys, a);
                let d = en(xs, ys, b) - pa;
                let d2 = d.punto_ancho(&d);
                for (s, t) in [(p, q), (q, p)] {
                    if conocido(xs, ys, s) && !conocido(xs, ys, t) {
                        let ps = en(xs, ys, s);
                        // t = 2a − s + 2·d·((s − a)·d)/d²: el producto escalar (a Q64, su redondeo
                        // es despreciable frente al de la división), el numerador exacto en 256 bits y
                        // una sola división por coordenada (exacto cuando el resultado entra).
                        let punto = Q64((ps - pa).punto_ancho(&d).a_i128(64));
                        let k = |dc: Q64| Q64::cociente_ancho(Ancho::mul(dc.0 + dc.0, punto.0), d2);
                        cambio |= poner(xs, ys, t, Punto2::new(pa.x + pa.x - ps.x + k(d.x), pa.y + pa.y - ps.y + k(d.y)));
                    }
                }
            }
            Tipo::Paralelo { e1, e2 } | Tipo::Perpendicular { e1, e2 } => {
                let perp = matches!(tipo, Tipo::Perpendicular { .. });
                for (f, g) in [(e1, e2), (e2, e1)] {
                    let (Some((a1, b1)), Some((a2, b2))) = (linea(c, f), linea(c, g)) else { continue };
                    if !(conocido(xs, ys, a1) && conocido(xs, ys, b1)) {
                        continue;
                    }
                    // La dirección sin normalizar: `a_distancia` divide una sola vez.
                    let u = en(xs, ys, b1) - en(xs, ys, a1);
                    let w = if perp { u.izquierda() } else { u };
                    for (s, t) in [(a2, b2), (b2, a2)] {
                        if conocido(xs, ys, s) && !conocido(xs, ys, t) {
                            cambio |= a_distancia(c, xs, ys, s, t, w);
                        }
                    }
                }
            }
            Tipo::Tangente { e1, e2, .. } => {
                let (l, arco) = if linea(c, e1).is_some() { (e1, e2) } else { (e2, e1) };
                let (Some((a, b)), Some(ce)) = (linea(c, l), centro(c, arco)) else { continue };
                let Some(r) = c.radio_cota(arco) else { continue };
                for (s, t) in [(a, b), (b, a)] {
                    // Desde un punto conocido de la recta, el punto de contacto (el otro).
                    if !(conocido(xs, ys, s) && conocido(xs, ys, ce)) || conocido(xs, ys, t) {
                        continue;
                    }
                    let ps = en(xs, ys, s);
                    let d = en(xs, ys, ce) - ps;
                    // L² = D² − r², exacto en 256 bits.
                    let d2 = d.punto_ancho(&d);
                    let l2 = d2 - Ancho::mul(r.0, r.0);
                    if l2 <= Ancho::CERO {
                        continue;
                    }
                    // t = s + (L²·d ± L·r·⊥d) / D².
                    let (l2q, dq) = (Q64::cociente_ancho(l2, Ancho::mul(Q64::UNO.0, Q64::UNO.0)), Q64::cociente_ancho(d2, Ancho::mul(Q64::UNO.0, Q64::UNO.0)));
                    let lr = Q64::raiz_ancho(l2) * r;
                    let pt = c.p(t);
                    let mut mejor: Option<(Punto2, Ancho)> = None;
                    for sg in [Q64::UNO, -Q64::UNO] {
                        let x = ps.x + (l2q * d.x - sg * lr * d.y).mul_div(Q64::UNO, dq);
                        let y = ps.y + (l2q * d.y + sg * lr * d.x).mul_div(Q64::UNO, dq);
                        let q = Punto2::new(x, y);
                        let lejos = (q - pt).punto_ancho(&(q - pt));
                        if mejor.is_none_or(|m| lejos < m.1) {
                            mejor = Some((q, lejos));
                        }
                    }
                    if let Some((q, _)) = mejor {
                        cambio |= poner(xs, ys, t, q);
                    }
                }
            }
            Tipo::Angulo { e1, e2, v } => {
                let (Some((a1, b1)), Some((a2, b2))) = (linea(c, e1), linea(c, e2)) else { continue };
                if !(conocido(xs, ys, a1) && conocido(xs, ys, b1)) {
                    continue;
                }
                let w = girar(agrandar(en(xs, ys, b1) - en(xs, ys, a1)), v);
                if conocido(xs, ys, a2) && !conocido(xs, ys, b2) {
                    cambio |= a_distancia(c, xs, ys, a2, b2, w);
                }
            }
            _ => {}
        }
    }
    cambio
}

/// La revisión de una relación oblicua: 2 exacta, 1 dentro de lo que dejan unos redondeos
/// (unas unidades de 2⁻⁶⁴ mm), 0 no; `None` si no es de estas.
pub fn revisar(c: &Croquis, tipo: Tipo) -> Option<u8> {
    let p = |i: u16| c.p(i);
    let d = |a: u16, b: u16| p(b) - p(a);
    // El margen de «casi» para una cruz o un punto con un vector de largo |v|: k unidades de
    // 2⁻⁶⁴ mm por mm de |v| (el error de una dirección de 2⁻⁶⁴ rad crece con el largo), por |v|.
    let margen = |v: Punto2, k: i128| {
        let l = v.longitud().0.saturating_add(Q64::UNO.0);
        Ancho::mul(l, k * ((l >> 64) + 1))
    };
    let tres = |cero: bool, cerca: bool| Some(if cero { 2 } else if cerca { 1 } else { 0 });
    let abs = |a: Ancho| if a.es_negativo() { -a } else { a };
    match tipo {
        Tipo::Concentrico { e1, e2 } => {
            let (a, b) = (centro(c, e1)?, centro(c, e2)?);
            Some(2 * (p(a) == p(b)) as u8)
        }
        Tipo::PuntoMedio { p: m, e } => {
            let (a, b) = linea(c, e)?;
            let s = p(a) + p(b) - p(m) - p(m);
            tres(s.x.0 == 0 && s.y.0 == 0, s.x.0.abs() <= 1 && s.y.0.abs() <= 1)
        }
        Tipo::Simetrico { p: s, q: t, e } => {
            let (a, b) = linea(c, e)?;
            let v = d(a, b);
            let m2 = p(s) + p(t) - p(a) - p(a);
            let (cruz, punto) = (v.cruz_ancho(&m2), v.punto_ancho(&d(s, t)));
            tres(cruz == Ancho::CERO && punto == Ancho::CERO, abs(cruz) <= margen(v, 4) && abs(punto) <= margen(v, 4))
        }
        Tipo::Paralelo { e1, e2 } | Tipo::Perpendicular { e1, e2 } => {
            let ((a1, b1), (a2, b2)) = (linea(c, e1)?, linea(c, e2)?);
            let (v, w) = (d(a1, b1), d(a2, b2));
            let x = if matches!(tipo, Tipo::Paralelo { .. }) { v.cruz_ancho(&w) } else { v.punto_ancho(&w) };
            tres(x == Ancho::CERO, abs(x) <= margen(v, 4))
        }
        Tipo::Tangente { e1, e2, .. } => {
            let (l, arco) = if linea(c, e1).is_some() { (e1, e2) } else { (e2, e1) };
            let ((a, b), ce) = (linea(c, l)?, centro(c, arco)?);
            let r = c.radio_cota(arco)?;
            let v = d(a, b);
            // |v × (c − a)| − r·|v|, a unos ulps.
            let cruz = abs(v.cruz_ancho(&(p(ce) - p(a))));
            let rv = Ancho::mul(r.0, v.longitud().0);
            tres(false, abs(cruz - rv) <= margen(v, 4) + Ancho::mul(r.0, 4))
        }
        Tipo::Angulo { e1, e2, v: ang } => {
            let ((a1, b1), (a2, b2)) = (linea(c, e1)?, linea(c, e2)?);
            let w = girar(agrandar(d(a1, b1)), ang).normalizar();
            let cruz = w.cruz_ancho(&d(a2, b2));
            tres(cruz == Ancho::CERO, abs(cruz) <= margen(d(a2, b2), 8))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::pruebas::{croquis, nuevo, pt, q};
    use crate::{Resolutor, Resultado};
    use motor::q64::{Punto2, Q64};

    fn mm(v: i128) -> f64 {
        v as f64 / 18_446_744_073_709_551_616.0
    }

    /// Resolver y la pasada exacta; devuelve (exactas, un redondeo, total).
    fn resolver(c: &mut Croquis) -> (usize, usize, usize) {
        let s = nuevo::<Resolutor>();
        assert_eq!(s.resolver(c), Resultado::Resuelto);
        c.exacto()
    }

    fn fijo(c: &mut Croquis, x: i64, y: i64) -> u16 {
        let p = c.agregar_punto(pt(x, y)).unwrap();
        c.puntos[p as usize].fijo = true;
        p
    }

    #[test]
    fn paralelo_y_perpendicular_con_distancia() {
        for perp in [false, true] {
            let c = croquis();
            let (a1, b1) = (fijo(c, 0, 0), fijo(c, 30, 40));
            let a2 = fijo(c, 10, 0);
            let b2 = c.agregar_punto(if perp { pt(-15, 20) } else { pt(30, 26) }).unwrap();
            let (l1, l2) = (c.agregar_linea(a1, b1, 0).unwrap(), c.agregar_linea(a2, b2, 0).unwrap());
            let rel = if perp { Tipo::Perpendicular { e1: l1, e2: l2 } } else { Tipo::Paralelo { e1: l1, e2: l2 } };
            c.agregar_restriccion(rel, pt(0, 0)).unwrap();
            c.agregar_restriccion(Tipo::Distancia { a: a2, b: b2, v: q(33) }, pt(0, 0)).unwrap();
            let (bien, casi, total) = resolver(c);
            assert_eq!(bien + casi, total, "perp {perp}");
            // b2 = a2 + 33·(0,6; 0,8) o 33·(−0,8; 0,6), a un redondeo.
            let (ex, ey) = if perp { (10.0 - 26.4, 19.8) } else { (10.0 + 19.8, 26.4) };
            let b = c.p(b2);
            assert!((mm(b.x.0) - ex).abs() < 3e-10 && (mm(b.y.0) - ey).abs() < 3e-10, "perp {perp}: {b:?}");
        }
    }

    #[test]
    fn tangente_desde_un_punto() {
        let c = croquis();
        let a = fijo(c, 0, 0);
        let ce = fijo(c, 50, 0);
        let t = c.agregar_punto(pt(31, 25)).unwrap();
        let u = c.agregar_punto(pt(80, 0)).unwrap();
        let l = c.agregar_linea(a, t, 0).unwrap();
        let arco = c.agregar_arco(ce, u, t, 0).unwrap();
        c.agregar_restriccion(Tipo::Radio { e: arco, v: q(30) }, pt(0, 0)).unwrap();
        c.agregar_restriccion(Tipo::Tangente { e1: l, e2: arco, signo: -1 }, pt(0, 0)).unwrap();
        c.agregar_restriccion(Tipo::Horizontal { a: ce, b: u }, pt(0, 0)).unwrap();
        let (bien, casi, total) = resolver(c);
        assert_eq!(bien + casi, total);
        // El contacto desde (0, 0) a un círculo de R30 en (50, 0): (32, 24), justo.
        assert_eq!(c.p(t), Punto2::de_enteros(32, 24));
    }

    #[test]
    fn simetrico_y_punto_medio() {
        let c = croquis();
        let (a, b) = (fijo(c, 0, 0), fijo(c, 10, 10));
        let p = fijo(c, 3, 1);
        let qq = c.agregar_punto(pt(1, 2)).unwrap();
        let m = c.agregar_punto(pt(5, 4)).unwrap();
        let e = c.agregar_linea(a, b, 0).unwrap();
        c.agregar_restriccion(Tipo::Simetrico { p, q: qq, e }, pt(0, 0)).unwrap();
        c.agregar_restriccion(Tipo::PuntoMedio { p: m, e }, pt(0, 0)).unwrap();
        let (bien, casi, total) = resolver(c);
        assert_eq!((bien, casi, total), (2, 0, 2), "exactos");
        assert_eq!(c.p(qq), Punto2::de_enteros(1, 3));
        assert_eq!(c.p(m), Punto2::de_enteros(5, 5));
    }

    #[test]
    fn angulo_con_distancia() {
        let c = croquis();
        let (a1, b1) = (fijo(c, 0, 0), fijo(c, 10, 0));
        let a2 = fijo(c, 20, 0);
        let b2 = c.agregar_punto(pt(28, 6)).unwrap();
        let (l1, l2) = (c.agregar_linea(a1, b1, 0).unwrap(), c.agregar_linea(a2, b2, 0).unwrap());
        let treinta = Q64::de_entero(30).mul_div(Q64::PI, Q64::de_entero(180));
        c.agregar_restriccion(Tipo::Angulo { e1: l1, e2: l2, v: treinta }, pt(0, 0)).unwrap();
        c.agregar_restriccion(Tipo::Distancia { a: a2, b: b2, v: q(10) }, pt(0, 0)).unwrap();
        let (bien, casi, total) = resolver(c);
        assert_eq!(bien + casi, total);
        let b = c.p(b2);
        let a = mm(treinta.0);
        assert!((mm(b.x.0) - (20.0 + 10.0 * a.cos())).abs() < 3e-10 && (mm(b.y.0) - 10.0 * a.sin()).abs() < 3e-10, "{b:?}");
    }
}
