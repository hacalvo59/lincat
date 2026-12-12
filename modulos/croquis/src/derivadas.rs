//! **Las derivadas exactas de los residuos** (el jacobiano analítico, 2026-12-06): para cada
//! relación del croquis (y la ecuación de cada arco), la derivada de su residuo respecto de cada
//! coordenada y cada radio que nombra. Sin paso: las diferencias finitas restan dos residuos casi
//! iguales y dividen por un número chico, y el redondeo del residuo se agranda (en f64 o en Q32);
//! el rango del análisis caía en el borde de su tolerancia (`docs/evidencia`, 2026-12-06).
//!
//! Cada residuo se arma con pocas piezas, y cada pieza tiene su derivada:
//! - **restas de coordenadas** (`lineal`): ±1 (o el coeficiente);
//! - **la distancia** |P − Q| (`dist`): la dirección unitaria (P − Q)/|P − Q|;
//! - **la cruz y el punto con una dirección normalizada** (`cruz_norm`, `punto_norm`), con
//!   u = B − A y w una suma de puntos con coeficientes enteros:
//!   f = (u × w)/|u| → ∂f/∂w = (−u_y, u_x)/|u|, ∂f/∂u = ((w_y, −w_x) − f·n)/|u|;
//!   g = (u · w)/|u| → ∂g/∂w = n, ∂g/∂u = (w − g·n)/|u|; n = u/|u|;
//! - **las dos direcciones normalizadas** (`ambas_normales`; paralela, perpendicular, ángulo,
//!   tangencia en la punta común), por la escala angular E:
//!   g = (u × w)/(|u||w|) → ∂g/∂w = ((−u_y, u_x)/|u| − g·n_w)/|w|, ∂g/∂u = ((w_y, −w_x)/|w| − g·n_u)/|u|;
//!   h = (u · w)/(|u||w|) → ∂h/∂w = (n_u − h·n_w)/|w|, ∂h/∂u = (n_w − h·n_u)/|u|;
//! - **el radio** (`radio`): en el círculo, su incógnita (derivada 1); en el arco, |a − c|.
//!
//! Un punto que aparece en dos piezas suma sus derivadas. **Todo en Q64**: cada operación del
//! número (un redondeo de 2⁻⁶⁴), y las cruces y los productos escalares exactos en 256 bits
//! (`Ancho`) antes de dividir. Una dirección de largo cero no aporta (como `normalizar`, que da
//! cero).

use crate::restriccion::{nodo_radio, Tipo, ESCALA_ANGULAR};
use crate::{Croquis, Forma};
use motor::q64::{Ancho, Q64};

/// Derivadas por fila (8 nodos × 2 coordenadas).
pub const POR_FILA: usize = 16;
/// El eje de un nodo de radio.
pub const EJE_RADIO: u8 = 2;
const UNO: Q64 = Q64::UNO;

/// Las derivadas de las (hasta) dos filas de una relación: nodo, eje (0 x, 1 y, 2 radio) y valor.
#[derive(Copy, Clone, Debug)]
pub struct Derivadas {
    pub n: [u8; 2],
    pub nodo: [[u32; POR_FILA]; 2],
    pub eje: [[u8; POR_FILA]; 2],
    pub valor: [[Q64; POR_FILA]; 2],
}

impl Derivadas {
    pub const VACIAS: Derivadas = Derivadas { n: [0; 2], nodo: [[0; POR_FILA]; 2], eje: [[0; POR_FILA]; 2], valor: [[Q64::CERO; POR_FILA]; 2] };

    /// Suma `v` a la derivada de la fila `f` respecto de (nodo, eje).
    fn sumar(&mut self, f: usize, nodo: u32, eje: u8, v: Q64) {
        let n = self.n[f] as usize;
        if let Some(i) = (0..n).find(|&i| self.nodo[f][i] == nodo && self.eje[f][i] == eje) {
            self.valor[f][i] = Q64(self.valor[f][i].0.saturating_add(v.0));
        } else if n < POR_FILA && v.0 != 0 {
            self.nodo[f][n] = nodo;
            self.eje[f][n] = eje;
            self.valor[f][n] = v;
            self.n[f] += 1;
        }
    }
}

type V = (Q64, Q64);

/// Un número por un entero chico (los coeficientes de las relaciones): exacto.
fn por(v: Q64, k: i64) -> Q64 {
    Q64(v.0.saturating_mul(k as i128))
}

/// El largo de un vector: la raíz de la suma de los cuadrados, exactos en 256 bits.
fn largo(v: V) -> Q64 {
    Q64::raiz_ancho(Ancho::mul(v.0 .0, v.0 .0) + Ancho::mul(v.1 .0, v.1 .0))
}

/// `num / l` con `num` una suma de productos (Q128) y `l` un largo: un redondeo.
fn sobre(num: Ancho, l: Q64) -> Q64 {
    Q64(num.dividir(l.0).unwrap_or(0))
}

/// Una suma de productos de dos números de largo 1 (Q128) a Q64: un redondeo.
fn a_q64(v: Ancho) -> Q64 {
    Q64(v.a_i128(64))
}

/// Lo que arma las derivadas de una relación.
struct Armar<'a> {
    c: &'a Croquis,
    d: Derivadas,
}

impl Armar<'_> {
    fn p(&self, i: u16) -> V {
        let q = self.c.p(i);
        (q.x, q.y)
    }

    /// Σ coef · P.
    fn suma(&self, terminos: &[(u16, i64)]) -> V {
        terminos.iter().fold((Q64::CERO, Q64::CERO), |(x, y), &(i, k)| {
            let q = self.p(i);
            (x + por(q.0, k), y + por(q.1, k))
        })
    }

    /// k · (Σ coef · P_eje): la derivada de una combinación lineal de coordenadas.
    fn lineal(&mut self, f: usize, eje: u8, terminos: &[(u16, i64)], k: Q64) {
        for &(i, coef) in terminos {
            self.d.sumar(f, i as u32, eje, por(k, coef));
        }
    }

    /// k · |P − Q|.
    fn dist(&mut self, f: usize, p: u16, q: u16, k: Q64) {
        let (a, b) = (self.p(p), self.p(q));
        let v = (a.0 - b.0, a.1 - b.1);
        let l = largo(v);
        if l.0 == 0 {
            return;
        }
        let (gx, gy) = (k * (v.0 / l), k * (v.1 / l));
        self.d.sumar(f, p as u32, 0, gx);
        self.d.sumar(f, p as u32, 1, gy);
        self.d.sumar(f, q as u32, 0, -gx);
        self.d.sumar(f, q as u32, 1, -gy);
    }

    /// k · radio(e): la incógnita del círculo, o |a − c| del arco.
    fn radio(&mut self, f: usize, e: u16, k: Q64) {
        match self.c.forma(e) {
            Forma::Circulo { .. } => self.d.sumar(f, nodo_radio(e), EJE_RADIO, k),
            Forma::Arco { c, a, .. } => self.dist(f, a, c, k),
            _ => {}
        }
    }

    /// k · (u × w)/|u| (`cruz`) o k · (u · w)/|u|, con u = B − A y w = Σ coef · P.
    fn con_normal(&mut self, f: usize, a: u16, b: u16, w: &[(u16, i64)], k: Q64, cruz: bool) {
        let (pa, pb) = (self.p(a), self.p(b));
        let (ux, uy) = (pb.0 - pa.0, pb.1 - pa.1);
        let l = largo((ux, uy));
        if l.0 == 0 {
            return;
        }
        let (wx, wy) = self.suma(w);
        let (nx, ny) = (ux / l, uy / l);
        // El valor (la cruz o el punto exactos en 256 bits, un redondeo) y las dos derivadas.
        let (valor, dw, base) = if cruz {
            (sobre(Ancho::mul(ux.0, wy.0) - Ancho::mul(uy.0, wx.0), l), (-ny, nx), (wy, -wx))
        } else {
            (sobre(Ancho::mul(ux.0, wx.0) + Ancho::mul(uy.0, wy.0), l), (nx, ny), (wx, wy))
        };
        let du = ((base.0 - valor * nx) / l, (base.1 - valor * ny) / l);
        let (dux, duy) = (k * du.0, k * du.1);
        self.d.sumar(f, b as u32, 0, dux);
        self.d.sumar(f, b as u32, 1, duy);
        self.d.sumar(f, a as u32, 0, -dux);
        self.d.sumar(f, a as u32, 1, -duy);
        let (dwx, dwy) = (k * dw.0, k * dw.1);
        for &(i, coef) in w {
            self.d.sumar(f, i as u32, 0, por(dwx, coef));
            self.d.sumar(f, i as u32, 1, por(dwy, coef));
        }
    }

    /// k · E · (u × w)/(|u||w|) (`cruz`) o k · E · (u · w)/(|u||w|), con u = B − A, w = D − C y
    /// E la escala angular: las dos direcciones normalizadas.
    fn ambas_normales(&mut self, f: usize, a: u16, b: u16, cc: u16, d: u16, k: Q64, cruz: bool) {
        let (pa, pb, pc, pd) = (self.p(a), self.p(b), self.p(cc), self.p(d));
        let (ux, uy, wx, wy) = (pb.0 - pa.0, pb.1 - pa.1, pd.0 - pc.0, pd.1 - pc.1);
        let (lu, lw) = (largo((ux, uy)), largo((wx, wy)));
        if lu.0 == 0 || lw.0 == 0 {
            return;
        }
        let (nux, nuy) = (ux / lu, uy / lu);
        let (nwx, nwy) = (wx / lw, wy / lw);
        // g = n_u × n_w (o n_u · n_w), exacto en 256 bits y un redondeo, y sus derivadas.
        let (g, au, aw) = if cruz {
            (a_q64(Ancho::mul(nux.0, nwy.0) - Ancho::mul(nuy.0, nwx.0)), (nwy, -nwx), (-nuy, nux))
        } else {
            (a_q64(Ancho::mul(nux.0, nwx.0) + Ancho::mul(nuy.0, nwy.0)), (nwx, nwy), (nux, nuy))
        };
        let du = ((au.0 - g * nux) / lu, (au.1 - g * nuy) / lu);
        let dw = ((aw.0 - g * nwx) / lw, (aw.1 - g * nwy) / lw);
        let k = por(k, ESCALA_ANGULAR);
        let (dux, duy, dwx, dwy) = (k * du.0, k * du.1, k * dw.0, k * dw.1);
        self.d.sumar(f, b as u32, 0, dux);
        self.d.sumar(f, b as u32, 1, duy);
        self.d.sumar(f, a as u32, 0, -dux);
        self.d.sumar(f, a as u32, 1, -duy);
        self.d.sumar(f, d as u32, 0, dwx);
        self.d.sumar(f, d as u32, 1, dwy);
        self.d.sumar(f, cc as u32, 0, -dwx);
        self.d.sumar(f, cc as u32, 1, -dwy);
    }

    fn cruz_norm(&mut self, f: usize, a: u16, b: u16, w: &[(u16, i64)], k: Q64) {
        self.con_normal(f, a, b, w, k, true);
    }

    fn punto_norm(&mut self, f: usize, a: u16, b: u16, w: &[(u16, i64)], k: Q64) {
        self.con_normal(f, a, b, w, k, false);
    }

    /// Los extremos de una línea.
    fn linea(&self, e: u16) -> Option<(u16, u16)> {
        match self.c.forma(e) {
            Forma::Linea { a, b } => Some((a, b)),
            _ => None,
        }
    }
}

/// El signo de una cota (±1).
fn s(signo: i8) -> Q64 {
    if signo < 0 { -UNO } else { UNO }
}

/// Extremo que comparten dos figuras con extremos (líneas y arcos).
fn extremo_comun(c: &Croquis, e1: u16, e2: u16) -> Option<u16> {
    let (a1, b1) = c.extremos(e1)?;
    let (a2, b2) = c.extremos(e2)?;
    [a1, b1].into_iter().find(|&x| x == a2 || x == b2)
}

/// **Las derivadas de la ecuación de un arco**: |b − c| − |a − c|.
pub fn de_arco(c: &Croquis, e: u16) -> Derivadas {
    let mut m = Armar { c, d: Derivadas::VACIAS };
    if let Forma::Arco { c: cc, a, b } = c.forma(e) {
        m.dist(0, b, cc, UNO);
        m.dist(0, a, cc, -UNO);
    }
    m.d
}

impl Tipo {
    /// **Las derivadas exactas** de los residuos de la relación (las mismas filas que
    /// `residuos`).
    pub fn derivadas(&self, c: &Croquis) -> Derivadas {
        let mut m = Armar { c, d: Derivadas::VACIAS };
        let medida = |m: &mut Armar, e: u16, k: Q64| match m.linea(e) {
            Some((a, b)) => m.dist(0, a, b, k),
            None => m.radio(0, e, k),
        };
        match *self {
            Tipo::Nada => {}
            Tipo::Horizontal { a, b } => m.lineal(0, 1, &[(b, 1), (a, -1)], UNO),
            Tipo::Vertical { a, b } => m.lineal(0, 0, &[(b, 1), (a, -1)], UNO),
            Tipo::Paralelo { e1, e2 } | Tipo::Perpendicular { e1, e2 } => {
                if let (Some((a1, b1)), Some((a2, b2))) = (m.linea(e1), m.linea(e2)) {
                    let cruz = matches!(self, Tipo::Paralelo { .. });
                    m.ambas_normales(0, a1, b1, a2, b2, UNO, cruz);
                }
            }
            Tipo::Igual { e1, e2 } => {
                medida(&mut m, e1, UNO);
                medida(&mut m, e2, -UNO);
            }
            Tipo::Tangente { e1, e2, signo } => {
                let es_linea = |e| matches!(c.forma(e), Forma::Linea { .. });
                match (es_linea(e1), es_linea(e2)) {
                    (true, false) | (false, true) => {
                        let (l, k) = if es_linea(e1) { (e1, e2) } else { (e2, e1) };
                        if let (Some((a, b)), Some(centro)) = (m.linea(l), c.centro(k)) {
                            match extremo_comun(c, l, k) {
                                Some(t) => m.ambas_normales(0, a, b, t, centro, UNO, false),
                                None => {
                                    m.cruz_norm(0, a, b, &[(centro, 1), (a, -1)], UNO);
                                    m.radio(0, k, -s(signo));
                                }
                            }
                        }
                    }
                    (false, false) if extremo_comun(c, e1, e2).is_some() => {
                        if let (Some(t), Some(c1), Some(c2)) = (extremo_comun(c, e1, e2), c.centro(e1), c.centro(e2)) {
                            m.ambas_normales(0, t, c1, t, c2, UNO, true);
                        }
                    }
                    (false, false) => {
                        if let (Some(a), Some(b)) = (c.centro(e1), c.centro(e2)) {
                            m.dist(0, a, b, UNO);
                        }
                        let (k1, k2) = match signo {
                            2 => (-UNO, UNO),
                            -2 => (UNO, -UNO),
                            _ => (-UNO, -UNO),
                        };
                        m.radio(0, e1, k1);
                        m.radio(0, e2, k2);
                    }
                    (true, true) => {}
                }
            }
            Tipo::Concentrico { e1, e2 } => {
                if let (Some(a), Some(b)) = (c.centro(e1), c.centro(e2)) {
                    m.lineal(0, 0, &[(b, 1), (a, -1)], UNO);
                    m.lineal(1, 1, &[(b, 1), (a, -1)], UNO);
                }
            }
            Tipo::EnEntidad { p: q, e } => match c.forma(e) {
                Forma::Linea { a, b } => m.cruz_norm(0, a, b, &[(q, 1), (a, -1)], UNO),
                Forma::Circulo { c: centro, .. } | Forma::Arco { c: centro, .. } => {
                    m.dist(0, q, centro, UNO);
                    m.radio(0, e, -UNO);
                }
                Forma::Punto { p: x } | Forma::Texto { p: x, .. } => m.dist(0, q, x, UNO),
                Forma::Nada => {}
            },
            Tipo::PuntoMedio { p: q, e } => {
                if let Some((a, b)) = c.extremos(e) {
                    m.lineal(0, 0, &[(q, 2), (a, -1), (b, -1)], UNO);
                    m.lineal(1, 1, &[(q, 2), (a, -1), (b, -1)], UNO);
                }
            }
            Tipo::Simetrico { p: x, q: y, e } => {
                if let Some((a, b)) = m.linea(e) {
                    m.cruz_norm(0, a, b, &[(x, 1), (y, 1), (a, -2)], UNO);
                    m.punto_norm(1, a, b, &[(y, 1), (x, -1)], UNO);
                }
            }
            Tipo::Distancia { a, b, .. } => m.dist(0, a, b, UNO),
            Tipo::DistanciaH { a, b, signo, .. } => m.lineal(0, 0, &[(b, 1), (a, -1)], s(signo)),
            Tipo::DistanciaV { a, b, signo, .. } => m.lineal(0, 1, &[(b, 1), (a, -1)], s(signo)),
            Tipo::DistanciaPuntoLinea { p: q, e, signo, .. } => {
                if let Some((a, b)) = m.linea(e) {
                    m.cruz_norm(0, a, b, &[(q, 1), (a, -1)], s(signo));
                }
            }
            Tipo::Radio { e, .. } => m.radio(0, e, UNO),
            Tipo::Diametro { e, .. } => m.radio(0, e, Q64::de_entero(2)),
            Tipo::Angulo { e1, e2, v } => {
                if let (Some((a1, b1)), Some((a2, b2))) = (m.linea(e1), m.linea(e2)) {
                    let (sen, cos) = v.sin_cos();
                    m.ambas_normales(0, a1, b1, a2, b2, cos, true);
                    m.ambas_normales(0, a1, b1, a2, b2, -sen, false);
                }
            }
        }
        m.d
    }
}
