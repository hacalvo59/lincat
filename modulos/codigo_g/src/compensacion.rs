//! Geometría de la compensación de radio en el control (G41/G42), para que el
//! intérprete simule lo que hace la máquina: cada tramo se corre el radio hacia
//! su lado; en las esquinas de afuera se agrega un arco alrededor del vértice y
//! en las de adentro los dos tramos se recortan en su cruce. Todo en Q64, solo
//! en el plano XY (G17).

use crate::trayectoria::{Arco, Plano, Tramo};
use motor::q64::{Punto3, Q64};

/// Por debajo de esto (mm o radianes) dos cosas se toman por iguales.
pub const TOL: Q64 = Q64::de_fraccion(1, 100_000);

/// Dos extremos a menos de esto se toman por unidos (mm): la mitad de la
/// resolución de un programa escrito con 3 decimales. Los tramos que en la
/// geometría eran tangentes, redondeados, quedan con esquinas de milésimas.
pub const JUNTOS: Q64 = Q64::de_fraccion(2, 1000);

/// ¿Los dos puntos están juntos (en XY)?
pub fn juntos(a: Punto3, b: Punto3) -> bool {
    largo((a.x - b.x, a.y - b.y)) <= JUNTOS
}

/// Seno del ángulo por debajo del cual una esquina se toma por tangente.
const TANGENTE: Q64 = Q64::de_fraccion(1, 10_000);

type V = (Q64, Q64);

fn largo(v: V) -> Q64 {
    (v.0 * v.0 + v.1 * v.1).raiz()
}

fn unitario(v: V) -> V {
    let l = largo(v);
    if l <= TOL { (Q64::CERO, Q64::CERO) } else { (v.0 / l, v.1 / l) }
}

fn xy(p: Punto3) -> V {
    (p.x, p.y)
}

fn a_punto(v: V, z: Q64) -> Punto3 {
    Punto3::new(v.0, v.1, z)
}

/// ¿El tramo cambia de lugar en XY? (si no, es una bajada o subida en Z).
pub fn mueve_xy(t: &Tramo) -> bool {
    match t {
        Tramo::Linea { inicio, fin } => largo((fin.x - inicio.x, fin.y - inicio.y)) > TOL,
        Tramo::Arco(_) => true,
    }
}

/// Dirección unitaria del recorrido en XY al principio o al final del tramo.
pub fn direccion(t: &Tramo, al_final: bool) -> V {
    match t {
        Tramo::Linea { inicio, fin } => unitario((fin.x - inicio.x, fin.y - inicio.y)),
        Tramo::Arco(a) => {
            let ang = a.angulo_inicio + if al_final { a.barrido } else { Q64::CERO };
            let (s, c) = ang.sin_cos();
            if a.barrido >= Q64::CERO { (-s, c) } else { (s, -c) }
        }
    }
}

/// El tramo corrido `r` hacia el lado `lado` (+1 izquierda del recorrido, −1
/// derecha). `None` si un arco se queda sin radio (la fresa no entra).
pub fn correr(t: &Tramo, lado: i8, r: Q64) -> Option<Tramo> {
    match t {
        Tramo::Linea { inicio, fin } => {
            let d = direccion(t, false);
            let k = if lado > 0 { r } else { -r };
            let (nx, ny) = (-d.1 * k, d.0 * k);
            Some(Tramo::Linea { inicio: Punto3::new(inicio.x + nx, inicio.y + ny, inicio.z), fin: Punto3::new(fin.x + nx, fin.y + ny, fin.z) })
        }
        Tramo::Arco(a) => {
            // En sentido antihorario la izquierda mira al centro.
            let hacia_el_centro = (lado > 0) == (a.barrido >= Q64::CERO);
            let radio = if hacia_el_centro { a.radio - r } else { a.radio + r };
            (radio > TOL).then_some(Tramo::Arco(Arco { radio, ..*a }))
        }
    }
}

/// Ángulo `b` llevado a estar a menos de media vuelta de... nada: normaliza un
/// barrido para que tenga el signo `positivo` y quede en (0, 2π].
fn barrido_en(d: Q64, positivo: bool) -> Q64 {
    let mut d = d;
    if positivo {
        while d <= TOL {
            d += Q64::TAU;
        }
        while d > Q64::TAU + TOL {
            d -= Q64::TAU;
        }
    } else {
        while d >= -TOL {
            d -= Q64::TAU;
        }
        while d < -Q64::TAU - TOL {
            d += Q64::TAU;
        }
    }
    d
}

/// El tramo con el principio y/o el final cambiados (sobre su misma recta o circunferencia).
pub fn recortar(t: &Tramo, desde: Option<V>, hasta: Option<V>) -> Tramo {
    match t {
        Tramo::Linea { inicio, fin } => {
            // La Z se interpola según dónde cae el punto nuevo sobre la recta.
            let (d, l) = (direccion(t, false), largo((fin.x - inicio.x, fin.y - inicio.y)));
            let z_en = |p: V| {
                if l <= TOL {
                    return inicio.z;
                }
                let s = ((p.0 - inicio.x) * d.0 + (p.1 - inicio.y) * d.1) / l;
                inicio.z + (fin.z - inicio.z) * s
            };
            let a = desde.map_or(*inicio, |p| a_punto(p, z_en(p)));
            let b = hasta.map_or(*fin, |p| a_punto(p, z_en(p)));
            Tramo::Linea { inicio: a, fin: b }
        }
        Tramo::Arco(a) => {
            let c = xy(a.centro);
            let ang = |p: V| Q64::atan2(p.1 - c.1, p.0 - c.0);
            let a0 = desde.map_or(a.angulo_inicio, ang);
            let a1 = hasta.map_or(a.angulo_inicio + a.barrido, ang);
            let barrido = barrido_en(a1 - a0, a.barrido >= Q64::CERO);
            // La cota axial, proporcional a lo que queda del barrido; el centro baja con el principio.
            let axial = if a.barrido.abs() > TOL { a.axial * barrido / a.barrido } else { a.axial };
            let z0 = a.centro.z + if a.barrido.abs() > TOL { a.axial * (a0 - a.angulo_inicio) / a.barrido } else { Q64::CERO };
            Tramo::Arco(Arco { centro: Punto3::new(a.centro.x, a.centro.y, z0), angulo_inicio: a0, barrido, axial, ..*a })
        }
    }
}

/// Arco alrededor del vértice `k` desde `desde` hasta `hasta` (radio = distancia), en
/// sentido horario si `horario`.
pub fn arco_de_esquina(k: Punto3, desde: Punto3, hasta: Punto3, horario: bool) -> Tramo {
    let a0 = Q64::atan2(desde.y - k.y, desde.x - k.x);
    let a1 = Q64::atan2(hasta.y - k.y, hasta.x - k.x);
    let radio = largo((desde.x - k.x, desde.y - k.y));
    Tramo::Arco(Arco { centro: Punto3::new(k.x, k.y, desde.z), radio, plano: Plano::XY, angulo_inicio: a0, barrido: barrido_en(a1 - a0, !horario), axial: hasta.z - desde.z })
}

/// Recta o circunferencia en XY.
enum Curva {
    Recta { p: V, d: V },
    Circulo { c: V, r: Q64 },
}

fn curva(t: &Tramo) -> Curva {
    match t {
        Tramo::Linea { inicio, .. } => Curva::Recta { p: xy(*inicio), d: direccion(t, false) },
        Tramo::Arco(a) => Curva::Circulo { c: xy(a.centro), r: a.radio },
    }
}

/// Cruces de una recta con una circunferencia.
fn recta_circulo(p: V, d: V, c: V, r: Q64, out: &mut [V; 2]) -> usize {
    // |p + t·d − c|² = r², con |d| = 1.
    let (fx, fy) = (p.0 - c.0, p.1 - c.1);
    let b = fx * d.0 + fy * d.1;
    let cc = fx * fx + fy * fy - r * r;
    let disc = b * b - cc;
    if disc < -TOL {
        return 0;
    }
    let s = disc.max(Q64::CERO).raiz();
    out[0] = (p.0 + d.0 * (-b - s), p.1 + d.1 * (-b - s));
    out[1] = (p.0 + d.0 * (-b + s), p.1 + d.1 * (-b + s));
    2
}

/// El cruce de dos tramos (como recta o circunferencia enteras) más cercano a `cerca`.
pub fn cruce(a: &Tramo, b: &Tramo, cerca: V) -> Option<V> {
    let mut pts = [(Q64::CERO, Q64::CERO); 2];
    let n = match (curva(a), curva(b)) {
        (Curva::Recta { p: p1, d: d1 }, Curva::Recta { p: p2, d: d2 }) => {
            let den = d1.0 * d2.1 - d1.1 * d2.0;
            if den.abs() <= TOL {
                return None;
            }
            let t = ((p2.0 - p1.0) * d2.1 - (p2.1 - p1.1) * d2.0) / den;
            pts[0] = (p1.0 + d1.0 * t, p1.1 + d1.1 * t);
            1
        }
        (Curva::Recta { p, d }, Curva::Circulo { c, r }) | (Curva::Circulo { c, r }, Curva::Recta { p, d }) => recta_circulo(p, d, c, r, &mut pts),
        (Curva::Circulo { c: c1, r: r1 }, Curva::Circulo { c: c2, r: r2 }) => {
            let (dx, dy) = (c2.0 - c1.0, c2.1 - c1.1);
            let dist = largo((dx, dy));
            if dist <= TOL || dist > r1 + r2 + TOL || dist < (r1 - r2).abs() - TOL {
                return None;
            }
            let a = (r1 * r1 - r2 * r2 + dist * dist) / (dist + dist);
            let h = (r1 * r1 - a * a).max(Q64::CERO).raiz();
            let (ux, uy) = (dx / dist, dy / dist);
            let (mx, my) = (c1.0 + ux * a, c1.1 + uy * a);
            pts[0] = (mx - uy * h, my + ux * h);
            pts[1] = (mx + uy * h, my - ux * h);
            2
        }
    };
    pts[..n].iter().copied().min_by_key(|p| {
        let (dx, dy) = (p.0 - cerca.0, p.1 - cerca.1);
        (dx * dx + dy * dy).0
    })
}

/// Cómo se unen dos tramos compensados del lado `lado` en su vértice.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Esquina {
    /// Siguen tangentes: no hace falta nada.
    Tangente,
    /// Esquina de afuera: arco alrededor del vértice.
    Afuera,
    /// Esquina de adentro: se recortan en el cruce.
    Adentro,
}

pub fn esquina(antes: &Tramo, despues: &Tramo, lado: i8) -> Esquina {
    let (a, b) = (direccion(antes, true), direccion(despues, false));
    let cruz = a.0 * b.1 - a.1 * b.0;
    let punto = a.0 * b.0 + a.1 * b.1;
    if cruz.abs() <= TANGENTE && punto > Q64::CERO {
        Esquina::Tangente
    } else if cruz.abs() <= TANGENTE || (cruz < Q64::CERO) == (lado > 0) {
        // Doblar hacia el lado contrario al de la fresa (o volver sobre sí) abre un hueco.
        Esquina::Afuera
    } else {
        Esquina::Adentro
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn p(x: i64, y: i64) -> Punto3 {
        Punto3::new(n(x), n(y), Q64::CERO)
    }
    fn cerca(a: V, b: V) -> bool {
        (a.0 - b.0).abs() < Q64::de_fraccion(1, 10_000) && (a.1 - b.1).abs() < Q64::de_fraccion(1, 10_000)
    }

    #[test]
    fn correr_rectas_y_arcos() {
        let l = Tramo::Linea { inicio: p(0, 0), fin: p(10, 0) };
        let Some(Tramo::Linea { inicio, .. }) = correr(&l, 1, n(3)) else { panic!() };
        assert!(cerca(xy(inicio), (n(0), n(3))), "a la izquierda de +X está +Y");
        let Some(Tramo::Linea { inicio, .. }) = correr(&l, -1, n(3)) else { panic!() };
        assert!(cerca(xy(inicio), (n(0), n(-3))));
        // Arco antihorario de radio 10: a la izquierda (hacia el centro) queda de 7.
        let a = Tramo::Arco(Arco { centro: p(0, 0), radio: n(10), plano: Plano::XY, angulo_inicio: Q64::CERO, barrido: Q64::PI_2, axial: Q64::CERO });
        let Some(Tramo::Arco(c)) = correr(&a, 1, n(3)) else { panic!() };
        assert_eq!(c.radio, n(7));
        let Some(Tramo::Arco(c)) = correr(&a, -1, n(3)) else { panic!() };
        assert_eq!(c.radio, n(13));
        assert!(correr(&a, 1, n(10)).is_none(), "la fresa no entra en el arco");
    }

    #[test]
    fn esquinas_y_cruces() {
        let ab = Tramo::Linea { inicio: p(0, 0), fin: p(10, 0) };
        let izq = Tramo::Linea { inicio: p(10, 0), fin: p(10, 10) };
        let der = Tramo::Linea { inicio: p(10, 0), fin: p(10, -10) };
        let sigue = Tramo::Linea { inicio: p(10, 0), fin: p(20, 0) };
        // Fresa a la izquierda: doblar a la izquierda es esquina de adentro; a la derecha, de afuera.
        assert_eq!(esquina(&ab, &izq, 1), Esquina::Adentro);
        assert_eq!(esquina(&ab, &der, 1), Esquina::Afuera);
        assert_eq!(esquina(&ab, &der, -1), Esquina::Adentro);
        assert_eq!(esquina(&ab, &sigue, 1), Esquina::Tangente);
        // El cruce de adentro: (7, 3) con radio 3.
        let (a, b) = (correr(&ab, 1, n(3)).unwrap(), correr(&izq, 1, n(3)).unwrap());
        assert!(cerca(cruce(&a, &b, (n(10), n(0))).unwrap(), (n(7), n(3))));
        // Recta contra circunferencia y dos circunferencias.
        let c = Tramo::Arco(Arco { centro: p(0, 0), radio: n(5), plano: Plano::XY, angulo_inicio: Q64::CERO, barrido: Q64::PI, axial: Q64::CERO });
        let horizontal = Tramo::Linea { inicio: p(-10, 3), fin: p(10, 3) };
        assert!(cerca(cruce(&horizontal, &c, (n(4), n(3))).unwrap(), (n(4), n(3))));
        let c2 = Tramo::Arco(Arco { centro: p(8, 0), radio: n(5), ..match c { Tramo::Arco(a) => a, _ => unreachable!() } });
        assert!(cerca(cruce(&c, &c2, (n(4), n(3))).unwrap(), (n(4), n(3))));
        // Recortar un arco por el principio conserva el sentido y achica el barrido.
        let r = recortar(&c, Some((Q64::CERO, n(5))), None);
        let Tramo::Arco(r) = r else { panic!() };
        assert!((r.barrido - Q64::PI_2).abs() < Q64::de_fraccion(1, 100_000));
        // Arco de esquina horario de (10, 3) a (13, 0) alrededor de (10, 0): un cuarto de vuelta.
        let Tramo::Arco(e) = arco_de_esquina(p(10, 0), p(10, 3), p(13, 0), true) else { panic!() };
        assert!((e.barrido + Q64::PI_2).abs() < Q64::de_fraccion(1, 100_000) && e.radio == n(3));
    }
}
