//! Restricciones y cotas, con sus ecuaciones (residuos que el resolutor
//! lleva a cero). Los residuos están en unidades de longitud para que todas
//! pesen parecido: p. ej. «paralelo» es |v|·sen(ángulo), no el ángulo.

use crate::{Croquis, Forma, MAX_PUNTOS};
use motor::q64::{Ancho, Punto2, Q64};

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tipo {
    Nada,
    // ── Relaciones geométricas ──
    /// Los dos puntos a la misma altura.
    Horizontal { a: u16, b: u16 },
    Vertical { a: u16, b: u16 },
    Paralelo { e1: u16, e2: u16 },
    Perpendicular { e1: u16, e2: u16 },
    /// Igual longitud (líneas) o igual radio (círculos y arcos).
    Igual { e1: u16, e2: u16 },
    /// Línea–círculo: `signo` = lado de la línea donde queda el centro (±1).
    /// Círculo–círculo: 1 exterior, 2 interior (r1 > r2), −2 interior (r2 > r1).
    Tangente { e1: u16, e2: u16, signo: i8 },
    Concentrico { e1: u16, e2: u16 },
    /// El punto sobre la línea (recta) o la circunferencia.
    EnEntidad { p: u16, e: u16 },
    PuntoMedio { p: u16, e: u16 },
    /// `p` y `q` simétricos respecto de la línea `e`.
    Simetrico { p: u16, q: u16, e: u16 },
    // ── Cotas (mueven la geometría) ──
    Distancia { a: u16, b: u16, v: Q64 },
    /// Distancia horizontal; `signo` = sentido de b respecto de a.
    DistanciaH { a: u16, b: u16, v: Q64, signo: i8 },
    DistanciaV { a: u16, b: u16, v: Q64, signo: i8 },
    DistanciaPuntoLinea { p: u16, e: u16, v: Q64, signo: i8 },
    Radio { e: u16, v: Q64 },
    Diametro { e: u16, v: Q64 },
    /// Ángulo de la dirección de `e1` a la de `e2` (radianes, con signo).
    Angulo { e1: u16, e2: u16, v: Q64 },
}

/// Nodo del resolutor para el radio del círculo `e`.
pub const fn nodo_radio(e: u16) -> u32 {
    MAX_PUNTOS as u32 + e as u32
}

fn s(signo: i8) -> Q64 {
    if signo < 0 { -Q64::UNO } else { Q64::UNO }
}

impl Tipo {
    pub fn es_cota(&self) -> bool {
        matches!(
            self,
            Tipo::Distancia { .. }
                | Tipo::DistanciaH { .. }
                | Tipo::DistanciaV { .. }
                | Tipo::DistanciaPuntoLinea { .. }
                | Tipo::Radio { .. }
                | Tipo::Diametro { .. }
                | Tipo::Angulo { .. }
        )
    }

    /// Valor de la cota (en mm, o en grados para el ángulo, siempre ≥ 0).
    pub fn valor(&self) -> Option<Q64> {
        match *self {
            Tipo::Distancia { v, .. }
            | Tipo::DistanciaH { v, .. }
            | Tipo::DistanciaV { v, .. }
            | Tipo::DistanciaPuntoLinea { v, .. }
            | Tipo::Radio { v, .. }
            | Tipo::Diametro { v, .. } => Some(v),
            Tipo::Angulo { v, .. } => Some(v.abs().mul_div(Q64::de_entero(180), Q64::PI)),
            _ => None,
        }
    }

    /// Cambia el valor de la cota (mismas unidades que `valor`).
    pub fn fijar_valor(&mut self, nuevo: Q64) {
        let nuevo = nuevo.abs();
        match self {
            Tipo::Distancia { v, .. }
            | Tipo::DistanciaH { v, .. }
            | Tipo::DistanciaV { v, .. }
            | Tipo::DistanciaPuntoLinea { v, .. }
            | Tipo::Radio { v, .. }
            | Tipo::Diametro { v, .. } => *v = nuevo,
            Tipo::Angulo { v, .. } => {
                let rad = nuevo.mul_div(Q64::PI, Q64::de_entero(180));
                *v = if v.es_negativo() { -rad } else { rad };
            }
            _ => {}
        }
    }

    pub fn nombre(&self) -> &'static str {
        match self {
            Tipo::Nada => "",
            Tipo::Horizontal { .. } => "Horizontal",
            Tipo::Vertical { .. } => "Vertical",
            Tipo::Paralelo { .. } => "Paralelo",
            Tipo::Perpendicular { .. } => "Perpendicular",
            Tipo::Igual { .. } => "Igual",
            Tipo::Tangente { .. } => "Tangente",
            Tipo::Concentrico { .. } => "Concéntrico",
            Tipo::EnEntidad { .. } => "Sobre",
            Tipo::PuntoMedio { .. } => "Punto medio",
            Tipo::Simetrico { .. } => "Simétrico",
            Tipo::Distancia { .. } => "Distancia",
            Tipo::DistanciaH { .. } => "Distancia horizontal",
            Tipo::DistanciaV { .. } => "Distancia vertical",
            Tipo::DistanciaPuntoLinea { .. } => "Distancia a línea",
            Tipo::Radio { .. } => "Radio",
            Tipo::Diametro { .. } => "Diámetro",
            Tipo::Angulo { .. } => "Ángulo",
        }
    }

    pub(crate) fn puntos(&self) -> [Option<u16>; 3] {
        match *self {
            Tipo::Horizontal { a, b } | Tipo::Vertical { a, b } => [Some(a), Some(b), None],
            Tipo::Distancia { a, b, .. } | Tipo::DistanciaH { a, b, .. } | Tipo::DistanciaV { a, b, .. } => [Some(a), Some(b), None],
            Tipo::EnEntidad { p, .. } | Tipo::PuntoMedio { p, .. } | Tipo::DistanciaPuntoLinea { p, .. } => [Some(p), None, None],
            Tipo::Simetrico { p, q, .. } => [Some(p), Some(q), None],
            _ => [None; 3],
        }
    }

    pub(crate) fn entidades(&self) -> [Option<u16>; 2] {
        match *self {
            Tipo::Paralelo { e1, e2 }
            | Tipo::Perpendicular { e1, e2 }
            | Tipo::Igual { e1, e2 }
            | Tipo::Tangente { e1, e2, .. }
            | Tipo::Concentrico { e1, e2 }
            | Tipo::Angulo { e1, e2, .. } => [Some(e1), Some(e2)],
            Tipo::EnEntidad { e, .. }
            | Tipo::PuntoMedio { e, .. }
            | Tipo::Simetrico { e, .. }
            | Tipo::DistanciaPuntoLinea { e, .. }
            | Tipo::Radio { e, .. }
            | Tipo::Diametro { e, .. } => [Some(e), None],
            _ => [None; 2],
        }
    }

    pub fn usa_punto(&self, p: u16) -> bool {
        self.puntos().contains(&Some(p))
    }

    pub fn usa_entidad(&self, e: u16) -> bool {
        self.entidades().contains(&Some(e))
    }

    pub fn cambiar_punto(&mut self, viejo: u16, nuevo: u16) {
        let c = |x: &mut u16| {
            if *x == viejo {
                *x = nuevo;
            }
        };
        match self {
            Tipo::Horizontal { a, b } | Tipo::Vertical { a, b } => {
                c(a);
                c(b);
            }
            Tipo::Distancia { a, b, .. } | Tipo::DistanciaH { a, b, .. } | Tipo::DistanciaV { a, b, .. } => {
                c(a);
                c(b);
            }
            Tipo::EnEntidad { p, .. } | Tipo::PuntoMedio { p, .. } | Tipo::DistanciaPuntoLinea { p, .. } => c(p),
            Tipo::Simetrico { p, q, .. } => {
                c(p);
                c(q);
            }
            _ => {}
        }
    }

    /// Cambia cada punto `p` por `fp(p)` y cada figura `e` por `fe(e)`.
    pub fn renumerar(&mut self, fp: impl Fn(u16) -> u16, fe: impl Fn(u16) -> u16) {
        match self {
            Tipo::Nada => {}
            Tipo::Horizontal { a, b } | Tipo::Vertical { a, b } => {
                *a = fp(*a);
                *b = fp(*b);
            }
            Tipo::Distancia { a, b, .. } | Tipo::DistanciaH { a, b, .. } | Tipo::DistanciaV { a, b, .. } => {
                *a = fp(*a);
                *b = fp(*b);
            }
            Tipo::Paralelo { e1, e2 }
            | Tipo::Perpendicular { e1, e2 }
            | Tipo::Igual { e1, e2 }
            | Tipo::Tangente { e1, e2, .. }
            | Tipo::Concentrico { e1, e2 }
            | Tipo::Angulo { e1, e2, .. } => {
                *e1 = fe(*e1);
                *e2 = fe(*e2);
            }
            Tipo::EnEntidad { p, e } | Tipo::PuntoMedio { p, e } | Tipo::DistanciaPuntoLinea { p, e, .. } => {
                *p = fp(*p);
                *e = fe(*e);
            }
            Tipo::Simetrico { p, q, e } => {
                *p = fp(*p);
                *q = fp(*q);
                *e = fe(*e);
            }
            Tipo::Radio { e, .. } | Tipo::Diametro { e, .. } => *e = fe(*e),
        }
    }

    pub fn cambiar_entidad(&mut self, viejo: u16, nuevo: u16) {
        let c = |x: &mut u16| {
            if *x == viejo {
                *x = nuevo;
            }
        };
        match self {
            Tipo::Paralelo { e1, e2 }
            | Tipo::Perpendicular { e1, e2 }
            | Tipo::Igual { e1, e2 }
            | Tipo::Tangente { e1, e2, .. }
            | Tipo::Concentrico { e1, e2 }
            | Tipo::Angulo { e1, e2, .. } => {
                c(e1);
                c(e2);
            }
            Tipo::EnEntidad { e, .. }
            | Tipo::PuntoMedio { e, .. }
            | Tipo::Simetrico { e, .. }
            | Tipo::DistanciaPuntoLinea { e, .. }
            | Tipo::Radio { e, .. }
            | Tipo::Diametro { e, .. } => c(e),
            _ => {}
        }
    }

    /// Restricción sin sentido (p. ej. tras fusionar puntos).
    pub fn degenerada(&self) -> bool {
        match *self {
            Tipo::Horizontal { a, b } | Tipo::Vertical { a, b } => a == b,
            Tipo::Distancia { a, b, .. } | Tipo::DistanciaH { a, b, .. } | Tipo::DistanciaV { a, b, .. } => a == b,
            Tipo::Simetrico { p, q, .. } => p == q,
            Tipo::Paralelo { e1, e2 } | Tipo::Perpendicular { e1, e2 } | Tipo::Igual { e1, e2 } | Tipo::Tangente { e1, e2, .. } | Tipo::Concentrico { e1, e2 } | Tipo::Angulo { e1, e2, .. } => e1 == e2,
            _ => false,
        }
    }

    /// Cantidad de ecuaciones.
    pub fn n_ecuaciones(&self) -> usize {
        match self {
            Tipo::Nada => 0,
            Tipo::Concentrico { .. } | Tipo::PuntoMedio { .. } | Tipo::Simetrico { .. } => 2,
            _ => 1,
        }
    }

    /// Nodos (puntos y radios de círculo) de los que depende. Devuelve cuántos.
    pub fn nodos(&self, c: &Croquis, out: &mut [u32; 8]) -> usize {
        let mut n = 0;
        let mut poner = |x: u32| {
            if n < 8 && !out[..n].contains(&x) {
                out[n] = x;
                n += 1;
            }
        };
        for p in self.puntos().into_iter().flatten() {
            poner(p as u32);
        }
        for e in self.entidades().into_iter().flatten() {
            match c.forma(e) {
                Forma::Linea { a, b } => {
                    poner(a as u32);
                    poner(b as u32);
                }
                Forma::Circulo { c, .. } => {
                    poner(c as u32);
                    poner(nodo_radio(e));
                }
                Forma::Arco { c, a, b } => {
                    // El radio sale de |a − c|; b entra por la tangencia en un
                    // extremo compartido (y queda atado por la ecuación del arco).
                    poner(c as u32);
                    poner(a as u32);
                    poner(b as u32);
                }
                Forma::Punto { p } | Forma::Texto { p, .. } => poner(p as u32),
                Forma::Nada => {}
            }
        }
        n
    }

    /// Residuos de las ecuaciones (`n_ecuaciones()` valores en `out`).
    pub fn residuos(&self, c: &Croquis, out: &mut [Q64; 2]) {
        let p = |i: u16| c.p(i);
        let dir = |e: u16| -> (Punto2, Punto2) {
            match c.forma(e) {
                Forma::Linea { a, b } => (c.p(a), c.p(b) - c.p(a)),
                _ => (Punto2::ORIGEN, Punto2::ORIGEN),
            }
        };
        out[1] = Q64::CERO;
        out[0] = match *self {
            Tipo::Nada => Q64::CERO,
            Tipo::Horizontal { a, b } => p(b).y - p(a).y,
            Tipo::Vertical { a, b } => p(b).x - p(a).x,
            // Las dos direcciones normalizadas (por la escala angular): achicar una recta no cumple
            // la relación (con la segunda sin normalizar, el resolutor colapsaba rectas).
            Tipo::Paralelo { e1, e2 } => angular(dir(e1).1.normalizar().cruz(&dir(e2).1.normalizar())),
            Tipo::Perpendicular { e1, e2 } => angular(dir(e1).1.normalizar().punto(&dir(e2).1.normalizar())),
            Tipo::Igual { e1, e2 } => medida(c, e1) - medida(c, e2),
            Tipo::Tangente { e1, e2, signo } => {
                let es_linea = |e| matches!(c.forma(e), Forma::Linea { .. });
                match (es_linea(e1), es_linea(e2)) {
                    (true, false) | (false, true) => {
                        let (l, k) = if es_linea(e1) { (e1, e2) } else { (e2, e1) };
                        let (a, u) = dir(l);
                        let centro = c.centro(k).map(&p).unwrap_or(Punto2::ORIGEN);
                        match extremo_comun(c, l, k) {
                            // Tangente en el extremo compartido: el radio es
                            // perpendicular a la línea ahí (la forma por distancia
                            // tiene raíz doble y el análisis vería un grado libre).
                            Some(t) => angular(u.normalizar().punto(&(centro - p(t)).normalizar())),
                            None => u.normalizar().cruz(&(centro - a)) - s(signo).mul(c.radio(k)),
                        }
                    }
                    (false, false) if extremo_comun(c, e1, e2).is_some() => {
                        // Dos arcos unidos: los centros y la unión, alineados.
                        let t = p(extremo_comun(c, e1, e2).unwrap_or(0));
                        let (c1, c2) = match (c.centro(e1), c.centro(e2)) {
                            (Some(a), Some(b)) => (p(a), p(b)),
                            _ => (Punto2::ORIGEN, Punto2::ORIGEN),
                        };
                        angular((c1 - t).normalizar().cruz(&(c2 - t).normalizar()))
                    }
                    (false, false) => {
                        let d = match (c.centro(e1), c.centro(e2)) {
                            (Some(a), Some(b)) => p(a).distancia(&p(b)),
                            _ => Q64::CERO,
                        };
                        let (r1, r2) = (c.radio(e1), c.radio(e2));
                        match signo {
                            2 => d - (r1 - r2),
                            -2 => d - (r2 - r1),
                            _ => d - (r1 + r2),
                        }
                    }
                    (true, true) => Q64::CERO,
                }
            }
            Tipo::Concentrico { e1, e2 } => {
                let (a, b) = match (c.centro(e1), c.centro(e2)) {
                    (Some(a), Some(b)) => (p(a), p(b)),
                    _ => (Punto2::ORIGEN, Punto2::ORIGEN),
                };
                out[1] = b.y - a.y;
                b.x - a.x
            }
            Tipo::EnEntidad { p: q, e } => match c.forma(e) {
                Forma::Linea { .. } => {
                    let (a, u) = dir(e);
                    u.normalizar().cruz(&(p(q) - a))
                }
                Forma::Circulo { .. } | Forma::Arco { .. } => {
                    let centro = c.centro(e).map(&p).unwrap_or(Punto2::ORIGEN);
                    p(q).distancia(&centro) - c.radio(e)
                }
                Forma::Punto { p: x } | Forma::Texto { p: x, .. } => p(q).distancia(&p(x)),
                Forma::Nada => Q64::CERO,
            },
            Tipo::PuntoMedio { p: q, e } => {
                let (a, b) = c.extremos(e).map(|(a, b)| (p(a), p(b))).unwrap_or((Punto2::ORIGEN, Punto2::ORIGEN));
                // 2q − a − b (en vez de q − (a+b)/2: sin dividir, mismo cero).
                out[1] = p(q).y + p(q).y - a.y - b.y;
                p(q).x + p(q).x - a.x - b.x
            }
            Tipo::Simetrico { p: x, q: y, e } => {
                let (a, u) = dir(e);
                let n = u.normalizar();
                let m2 = p(x) + p(y) - a - a; // 2·(m − a)
                out[1] = n.punto(&(p(y) - p(x)));
                n.cruz(&m2)
            }
            Tipo::Distancia { a, b, v } => p(a).distancia(&p(b)) - v,
            Tipo::DistanciaH { a, b, v, signo } => s(signo).mul(p(b).x - p(a).x) - v,
            Tipo::DistanciaV { a, b, v, signo } => s(signo).mul(p(b).y - p(a).y) - v,
            Tipo::DistanciaPuntoLinea { p: q, e, v, signo } => {
                let (a, u) = dir(e);
                s(signo).mul(u.normalizar().cruz(&(p(q) - a))) - v
            }
            Tipo::Radio { e, v } => c.radio(e) - v,
            Tipo::Diametro { e, v } => c.radio(e) + c.radio(e) - v,
            Tipo::Angulo { e1, e2, v } => {
                let n = dir(e1).1.normalizar();
                let w = dir(e2).1.normalizar();
                let (sen, cos) = v.sin_cos();
                angular(n.cruz(&w).mul(cos) - n.punto(&w).mul(sen))
            }
        };
    }
}

/// **La escala angular** (mm): las relaciones entre dos direcciones (paralela, perpendicular,
/// ángulo, tangencia en la punta común) dan el seno o el coseno del ángulo entre las dos
/// direcciones normalizadas, por esta escala; así la tolerancia del resolutor (10⁻⁶ mm) equivale
/// a 4·10⁻⁹ rad. Una potencia de dos: la cuenta es exacta.
pub const ESCALA_ANGULAR: i64 = 256;

fn angular(v: Q64) -> Q64 {
    Q64(v.0.saturating_mul(ESCALA_ANGULAR as i128))
}

/// Extremo que comparten dos figuras con extremos (líneas y arcos).
fn extremo_comun(c: &Croquis, e1: u16, e2: u16) -> Option<u16> {
    let (a1, b1) = c.extremos(e1)?;
    let (a2, b2) = c.extremos(e2)?;
    [a1, b1].into_iter().find(|&x| x == a2 || x == b2)
}

/// Longitud (líneas) o radio (círculos y arcos).
fn medida(c: &Croquis, e: u16) -> Q64 {
    match c.forma(e) {
        Forma::Linea { a, b } => c.p(a).distancia(&c.p(b)),
        _ => c.radio(e),
    }
}

/// Tipo de tangencia que corresponde a la posición actual (para crearla).
pub fn signo_tangente(c: &Croquis, e1: u16, e2: u16) -> i8 {
    let es_linea = |e| matches!(c.forma(e), Forma::Linea { .. });
    if es_linea(e1) != es_linea(e2) {
        let (l, k) = if es_linea(e1) { (e1, e2) } else { (e2, e1) };
        let Some((a, b)) = c.extremos(l) else { return 1 };
        let centro = c.centro(k).map(|x| c.p(x)).unwrap_or(Punto2::ORIGEN);
        let u = c.p(b) - c.p(a);
        if u.cruz_ancho(&(centro - c.p(a))) < Ancho::CERO { -1 } else { 1 }
    } else {
        let d = match (c.centro(e1), c.centro(e2)) {
            (Some(a), Some(b)) => c.p(a).distancia(&c.p(b)),
            _ => Q64::CERO,
        };
        let (r1, r2) = (c.radio(e1), c.radio(e2));
        if d >= r1.max(r2) { 1 } else if r1 >= r2 { 2 } else { -2 }
    }
}

/// Signo de una cota horizontal/vertical según la posición actual.
pub fn signo_de(v: Q64) -> i8 {
    if v.es_negativo() { -1 } else { 1 }
}
