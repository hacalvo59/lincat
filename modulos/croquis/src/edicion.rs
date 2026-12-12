//! Operaciones de edición que cambian la topología del croquis: empalme
//! (redondear una esquina) y recortar (borrar el tramo entre intersecciones).
//!
//! Dejan restricciones para que el resultado siga siendo paramétrico:
//! - El empalme conserva el vértice como punto virtual sobre las dos rectas
//!   (las cotas y restricciones que lo usaban siguen valiendo), agrega el arco
//!   tangente a ambas y su cota de radio.
//! - Al recortar, cada extremo nuevo queda «sobre» la figura que lo cortó.
//!
//! **Todo en Q64** (2026-12-07; antes Q32 con direcciones en Q62): las intersecciones, los
//! parámetros, los ángulos y las uniones; los productos punto y cruz exactos en 256 bits y un
//! redondeo por cociente.

use crate::restriccion::{signo_tangente, Tipo};

use crate::{Croquis, Forma};
use core::fmt;
use motor::q64::{Ancho, Punto2, Q64};

/// 2π (crudo Q64).
const TAU: i128 = Q64::TAU.0;
/// Tolerancia de longitud de las decisiones (tangente, alineadas, pegados): 10⁻⁶ mm.
const EPS: i128 = Q64::de_fraccion(1, 1_000_000).0;
const MAX_CORTES: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorEdicion {
    /// El punto no es la unión de exactamente dos líneas.
    NoEsEsquina,
    /// Las dos líneas están alineadas: no hay esquina que redondear.
    Alineadas,
    /// El radio no entra en los lados de la esquina.
    RadioGrande,
    /// La distancia del chaflán no entra en los lados de la esquina.
    DistanciaGrande,
    /// No queda lugar para más puntos, figuras o restricciones.
    SinLugar,
    /// La figura no se puede recortar (p. ej. un punto suelto).
    NoRecortable,
    /// Para la equidistancia: la selección se ramifica o tiene figuras que
    /// no son líneas, arcos ni círculos.
    NoEsCadena,
    /// A esa distancia un arco o círculo desaparece.
    Desaparece,
    /// A esa distancia dos tramos ya no se tocan.
    NoSeUnen,
}

impl fmt::Display for ErrorEdicion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorEdicion::NoEsEsquina => "el punto tiene que ser la esquina de dos líneas",
            ErrorEdicion::Alineadas => "las dos líneas están alineadas",
            ErrorEdicion::RadioGrande => "el radio es más grande que los lados de la esquina",
            ErrorEdicion::DistanciaGrande => "la distancia es más grande que los lados de la esquina",
            ErrorEdicion::SinLugar => "el diseño está lleno",
            ErrorEdicion::NoRecortable => "esa figura no se puede recortar",
            ErrorEdicion::NoEsCadena => "elegí líneas, arcos o círculos que formen cadenas sin ramas",
            ErrorEdicion::Desaparece => "a esa distancia un arco o círculo desaparece",
            ErrorEdicion::NoSeUnen => "a esa distancia los tramos ya no se tocan",
        })
    }
}

// ── Números y vectores en Q64 ────────────────────────────────────────────
//
// Un valor es el crudo de un Q64 (i128, mm o radianes); los productos punto y cruz van exactos
// en 256 bits (`Ancho`) y los cocientes llevan un redondeo.

/// El uno (crudo Q64).
const UNO: i128 = Q64::UNO.0;

/// Una suma de productos (Q128) sobre un divisor Q64 (da Q64), redondeado; 0 si el divisor es 0.
fn cociente(n: Ancho, d: i128) -> i128 {
    n.dividir(d).unwrap_or(0)
}

/// Producto de dos Q64 (un redondeo).
fn mul(a: i128, b: i128) -> i128 {
    Q64(a).mul(Q64(b)).0
}

/// Cociente de dos Q64 (un redondeo).
fn div(a: i128, b: i128) -> i128 {
    Q64(a).dividir(Q64(b)).map_or(0, |q| q.0)
}

/// La raíz de una suma de productos (Q128) como largo Q64.
fn raiz(v: Ancho) -> i128 {
    Q64::raiz_ancho(v).0
}

/// Una suma de productos de dos números de largo 1 (Q128) a Q64: un redondeo (el seno o el
/// coseno entre dos direcciones unitarias).
fn q64(v: Ancho) -> i128 {
    v.a_i128(64)
}

/// Un cociente de dos sumas de productos en la misma escala como parámetro Q64.
fn parametro(n: Ancho, d: Ancho) -> i128 {
    Q64::cociente_ancho(n, d).0
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct V(i128, i128);

impl V {
    fn de(p: Punto2) -> V {
        V(p.x.0, p.y.0)
    }
    fn q(self) -> Punto2 {
        Punto2::new(Q64(self.0), Q64(self.1))
    }
    fn mas(self, o: V) -> V {
        V(self.0.saturating_add(o.0), self.1.saturating_add(o.1))
    }
    fn menos(self, o: V) -> V {
        V(self.0.saturating_sub(o.0), self.1.saturating_sub(o.1))
    }
    /// Por un escalar Q64 (un redondeo por componente).
    fn por(self, k: i128) -> V {
        V(mul(self.0, k), mul(self.1, k))
    }
    /// Producto punto, exacto.
    fn punto(self, o: V) -> Ancho {
        Ancho::mul(self.0, o.0) + Ancho::mul(self.1, o.1)
    }
    /// Producto cruz, exacto.
    fn cruz(self, o: V) -> Ancho {
        Ancho::mul(self.0, o.1) - Ancho::mul(self.1, o.0)
    }
    fn largo(self) -> i128 {
        raiz(self.punto(self))
    }
    /// La dirección unitaria (error de 2⁻⁶⁴ por componente: 5·10⁻¹⁸ mm por 100 mm).
    fn unitario(self) -> V {
        let l = self.largo();
        if l == 0 { V(0, 0) } else { V(div(self.0, l), div(self.1, l)) }
    }
    /// El vector girado un cuarto de vuelta (antihorario).
    fn perp(self) -> V {
        V(-self.1, self.0)
    }
    /// Ángulo en [0, 2π).
    fn angulo(self) -> i128 {
        ang_pos(Q64::atan2(Q64(self.1), Q64(self.0)).0)
    }
}

/// `v` agrandado a unos 2¹⁰⁰ en crudo: la raíz de su largo tiene 36 bits más que el resultado.
fn agrandar(v: V) -> V {
    let bits = 128 - (v.0.unsigned_abs() | v.1.unsigned_abs()).leading_zeros();
    let k = 100u32.saturating_sub(bits);
    V(v.0 << k, v.1 << k)
}

/// `o + dir·l/|dir|`: el punto a distancia `l` en la dirección `dir` (de cualquier largo), con una
/// sola división por coordenada (l·dir exacto en 256 bits).
fn a_lo_largo(o: V, dir: V, l: i128) -> V {
    let d = agrandar(dir);
    let ld = d.largo();
    if ld == 0 {
        return o;
    }
    o.mas(V(cociente(Ancho::mul(l, d.0), ld), cociente(Ancho::mul(l, d.1), ld)))
}

/// Ángulo llevado a [0, 2π).
fn ang_pos(a: i128) -> i128 {
    a.rem_euclid(TAU)
}

// ── Curvas e intersecciones ──────────────────────────────────────────────

#[derive(Copy, Clone, Debug)]
enum Curva {
    Seg { a: V, b: V },
    /// Circunferencia o arco: de `ini` con barrido `barrido` (2π = completa); Q64.
    Circ { c: V, r: i128, ini: i128, barrido: i128 },
}

fn curva(c: &Croquis, e: u16) -> Option<Curva> {
    match c.forma(e) {
        Forma::Linea { a, b } => Some(Curva::Seg { a: V::de(c.p(a)), b: V::de(c.p(b)) }),
        Forma::Circulo { c: cc, r } => Some(Curva::Circ { c: V::de(c.p(cc)), r: r.0, ini: 0, barrido: TAU }),
        Forma::Arco { c: cc, .. } => {
            let (ini, barrido) = c.angulos_arco(e)?;
            Some(Curva::Circ { c: V::de(c.p(cc)), r: c.radio(e).0, ini: ang_pos(ini.0), barrido: barrido.0 })
        }
        _ => None,
    }
}

impl Curva {
    fn completa(&self) -> bool {
        // 2π menos 10⁻⁹ rad.
        matches!(*self, Curva::Circ { barrido, .. } if barrido >= TAU - Q64::de_fraccion(1, 1_000_000_000).0)
    }

    /// Parámetro de `p` sobre la curva: fracción en un segmento, ángulo
    /// desde el inicio en un arco o circunferencia (Q64).
    fn parametro(&self, p: V) -> i128 {
        match *self {
            Curva::Seg { a, b } => {
                let d = b.menos(a);
                let l2 = d.punto(d);
                if l2 == Ancho::CERO { 0 } else { parametro(p.menos(a).punto(d), l2) }
            }
            Curva::Circ { c, ini, .. } => ang_pos(p.menos(c).angulo() - ini),
        }
    }

    /// Tolerancia en unidades del parámetro.
    fn eps(&self) -> i128 {
        match *self {
            Curva::Seg { a, b } => div(EPS, b.menos(a).largo().max(EPS)),
            Curva::Circ { r, .. } => div(EPS, r.max(EPS)),
        }
    }

    /// Largo del parámetro (1 en un segmento, el barrido en un arco).
    fn fin(&self) -> i128 {
        match *self {
            Curva::Seg { .. } => UNO,
            Curva::Circ { barrido, .. } => barrido,
        }
    }

    /// ¿`p` (que está sobre la curva extendida) cae dentro del tramo?
    fn contiene(&self, p: V) -> bool {
        if self.completa() {
            return true;
        }
        let t = self.parametro(p);
        let e = self.eps();
        t >= -e && t <= self.fin() + e || (matches!(self, Curva::Circ { .. }) && t >= TAU - e)
    }
}

/// Intersecciones de las curvas extendidas (rectas y circunferencias enteras).
fn cortes(x: &Curva, y: &Curva, out: &mut [V; 2]) -> usize {
    match (*x, *y) {
        (Curva::Seg { a: a1, b: b1 }, Curva::Seg { a: a2, b: b2 }) => {
            let (d1, d2) = (b1.menos(a1), b2.menos(a2));
            let den = d1.cruz(d2);
            // Paralelas: |d1 × d2| ≤ 2⁻⁴⁰·|d1||d2| (≈ 10⁻¹²).
            if den.magnitud() <= Ancho::mul(d1.largo(), d2.largo()).magnitud().corrido_der(40) {
                return 0;
            }
            let s = parametro(a2.menos(a1).cruz(d2), den);
            out[0] = a1.mas(d1.por(s));
            1
        }
        (Curva::Seg { a, b }, Curva::Circ { c, r, .. }) | (Curva::Circ { c, r, .. }, Curva::Seg { a, b }) => {
            let d = b.menos(a);
            let l2 = d.punto(d);
            let t0 = if l2 == Ancho::CERO { 0 } else { parametro(c.menos(a).punto(d), l2) };
            let pie = a.mas(d.por(t0));
            let h2 = Ancho::mul(r, r) - c.menos(pie).punto(c.menos(pie));
            if h2 < -Ancho::mul(EPS, r.max(UNO)) {
                return 0;
            }
            if h2 <= Ancho::mul(EPS, EPS) {
                out[0] = pie;
                return 1;
            }
            let h = a_lo_largo(V(0, 0), d, raiz(h2));
            out[0] = pie.menos(h);
            out[1] = pie.mas(h);
            2
        }
        (Curva::Circ { c: c1, r: r1, .. }, Curva::Circ { c: c2, r: r2, .. }) => {
            let dv = c2.menos(c1);
            let d = dv.largo();
            if d <= EPS || d > r1 + r2 + EPS || d < (r1 - r2).abs() - EPS {
                return 0;
            }
            // a = (r1² − r2² + d²) / 2d (exacto en 256 bits y un redondeo).
            let num = Ancho::mul(r1, r1) - Ancho::mul(r2, r2) + Ancho::mul(d, d);
            let a = cociente(num, 2 * d);
            let h2 = Ancho::mul(r1, r1) - Ancho::mul(a, a);
            let base = a_lo_largo(c1, dv, a);
            if h2 <= Ancho::mul(EPS, EPS) {
                out[0] = base;
                return 1;
            }
            let n = a_lo_largo(V(0, 0), dv.perp(), raiz(h2));
            out[0] = base.mas(n);
            out[1] = base.menos(n);
            2
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct Corte {
    t: i128,
    p: V,
    /// Figura que corta.
    f: u16,
}

// ── Empalme ──────────────────────────────────────────────────────────────

/// Esquina `p`: las dos líneas que se unen ahí y sus otros extremos.
fn esquina(c: &Croquis, p: u16) -> Result<([u16; 2], [u16; 2]), ErrorEdicion> {
    let mut lineas = [0u16; 2];
    let mut n = 0;
    for e in c.vivos_entidades() {
        if c.entidad_usa_punto(e, p) {
            match c.forma(e) {
                Forma::Linea { .. } if n < 2 => {
                    lineas[n] = e;
                    n += 1;
                }
                _ => return Err(ErrorEdicion::NoEsEsquina),
            }
        }
    }
    if n != 2 {
        return Err(ErrorEdicion::NoEsEsquina);
    }
    let otro = |l: u16| match c.forma(l) {
        Forma::Linea { a, b } => if a == p { b } else { a },
        _ => p,
    };
    let (a, b) = (otro(lineas[0]), otro(lineas[1]));
    let (vp, va, vb) = (V::de(c.p(p)), V::de(c.p(a)), V::de(c.p(b)));
    // Alineadas: el seno del ángulo entre los lados, ≤ 10⁻⁹.
    if q64(va.menos(vp).unitario().cruz(vb.menos(vp).unitario())).abs() <= Q64::de_fraccion(1, 1_000_000_000).0 {
        return Err(ErrorEdicion::Alineadas);
    }
    Ok((lineas, [a, b]))
}

/// Cambia el extremo `p` de la línea `l` por `nuevo`.
fn mover_extremo(c: &mut Croquis, l: u16, p: u16, nuevo: u16) {
    if let Forma::Linea { a, b } = &mut c.entidades[l as usize].forma {
        if *a == p {
            *a = nuevo;
        } else {
            *b = nuevo;
        }
    }
}

/// Redondea la esquina `p` (unión de dos líneas) con un arco de radio `r`.
/// Devuelve el arco. El vértice queda como punto virtual sobre las dos rectas.
pub fn empalmar(c: &mut Croquis, p: u16, r: Q64) -> Result<u16, ErrorEdicion> {
    if r <= Q64::CERO {
        return Err(ErrorEdicion::RadioGrande);
    }
    let (lineas, [a, b]) = esquina(c, p)?;
    let (vp, va, vb) = (V::de(c.p(p)), V::de(c.p(a)), V::de(c.p(b)));
    // Las direcciones de los lados, agrandadas: el coseno y el seno, de productos exactos y largos
    // con bits de sobra.
    let (w1, w2) = (agrandar(va.menos(vp)), agrandar(vb.menos(vp)));
    let l12 = Ancho::mul(w1.largo(), w2.largo());
    let (cos, sen) = (Q64::cociente_ancho(w1.punto(w2), l12).0, Q64::cociente_ancho(w1.cruz(w2), l12).0.abs());
    let rf = r.0;
    // Distancia del vértice a los puntos de tangencia: r / tan(φ/2) = r·(1 + cos)/sen.
    let t = cociente(Ancho::mul(rf, UNO + cos), sen);
    if t >= va.menos(vp).largo() - EPS || t >= vb.menos(vp).largo() - EPS {
        return Err(ErrorEdicion::RadioGrande);
    }
    let (t1, t2) = (a_lo_largo(vp, w1, t), a_lo_largo(vp, w2, t));
    // La bisectriz: la suma de las dos direcciones unitarias (agrandadas al mismo largo).
    let (n1, n2) = (a_lo_largo(V(0, 0), w1, 1 << 100), a_lo_largo(V(0, 0), w2, 1 << 100));
    let centro = a_lo_largo(vp, n1.mas(n2), raiz(Ancho::mul(t, t) + Ancho::mul(rf, rf)));
    // Lugar para todo antes de tocar nada.
    if c.n_puntos + 3 > crate::MAX_PUNTOS || c.n_entidades + 1 > crate::MAX_ENTIDADES || c.n_restricciones + 5 > crate::MAX_RESTRICCIONES {
        return Err(ErrorEdicion::SinLugar);
    }
    let pt1 = c.agregar_punto(t1.q()).ok_or(ErrorEdicion::SinLugar)?;
    let pt2 = c.agregar_punto(t2.q()).ok_or(ErrorEdicion::SinLugar)?;
    let pc = c.agregar_punto(centro.q()).ok_or(ErrorEdicion::SinLugar)?;
    mover_extremo(c, lineas[0], p, pt1);
    mover_extremo(c, lineas[1], p, pt2);
    // Arco antihorario de un punto de tangencia al otro (el tramo corto).
    let (ia, ib) = if t1.menos(centro).cruz(t2.menos(centro)) > Ancho::CERO { (pt1, pt2) } else { (pt2, pt1) };
    let capa = c.entidades[lineas[0] as usize].capa;
    let construccion = c.entidades[lineas[0] as usize].construccion;
    let arco = c.agregar_arco(pc, ia, ib, capa).ok_or(ErrorEdicion::SinLugar)?;
    c.entidades[arco as usize].construccion = construccion;
    let posicion = c.p(p);
    for l in lineas {
        c.agregar_restriccion(Tipo::EnEntidad { p, e: l }, Punto2::ORIGEN);
    }
    for l in lineas {
        let s = signo_tangente(c, l, arco);
        c.agregar_restriccion(Tipo::Tangente { e1: l, e2: arco, signo: s }, Punto2::ORIGEN);
    }
    c.agregar_restriccion(Tipo::Radio { e: arco, v: r }, posicion);
    Ok(arco)
}

// ── Chaflán ──────────────────────────────────────────────────────────────

/// Corta la esquina `p` (unión de dos líneas) con una recta a la distancia `d`
/// del vértice sobre cada lado. Devuelve la línea nueva. El vértice queda
/// virtual y las dos distancias como cotas (se pueden cambiar por separado).
pub fn chaflan(c: &mut Croquis, p: u16, d: Q64) -> Result<u16, ErrorEdicion> {
    if d <= Q64::CERO {
        return Err(ErrorEdicion::DistanciaGrande);
    }
    let (lineas, [a, b]) = esquina(c, p)?;
    let (vp, va, vb) = (V::de(c.p(p)), V::de(c.p(a)), V::de(c.p(b)));
    let df = d.0;
    if df >= va.menos(vp).largo() - EPS || df >= vb.menos(vp).largo() - EPS {
        return Err(ErrorEdicion::DistanciaGrande);
    }
    if c.n_puntos + 2 > crate::MAX_PUNTOS || c.n_entidades + 1 > crate::MAX_ENTIDADES || c.n_restricciones + 4 > crate::MAX_RESTRICCIONES {
        return Err(ErrorEdicion::SinLugar);
    }
    let t1 = a_lo_largo(vp, va.menos(vp), df);
    let t2 = a_lo_largo(vp, vb.menos(vp), df);
    let pt1 = c.agregar_punto(t1.q()).ok_or(ErrorEdicion::SinLugar)?;
    let pt2 = c.agregar_punto(t2.q()).ok_or(ErrorEdicion::SinLugar)?;
    mover_extremo(c, lineas[0], p, pt1);
    mover_extremo(c, lineas[1], p, pt2);
    let capa = c.entidades[lineas[0] as usize].capa;
    let construccion = c.entidades[lineas[0] as usize].construccion;
    let corte = c.agregar_linea(pt1, pt2, capa).ok_or(ErrorEdicion::SinLugar)?;
    c.entidades[corte as usize].construccion = construccion;
    for l in lineas {
        c.agregar_restriccion(Tipo::EnEntidad { p, e: l }, Punto2::ORIGEN);
    }
    // Las cotas, un poco afuera de cada lado (del lado del vértice).
    for (q, t) in [(pt1, t1), (pt2, t2)] {
        let medio = vp.mas(t.menos(vp).por(Q64::MEDIO.0));
        let afuera = medio.mas(medio.menos(t1.mas(t2.menos(t1).por(Q64::MEDIO.0))).unitario().por(mul(df, Q64::de_fraccion(2, 5).0)));
        c.agregar_restriccion(Tipo::Distancia { a: p, b: q, v: d }, afuera.q());
    }
    Ok(corte)
}

// ── Equidistancia ────────────────────────────────────────────────────────

const MAX_CADENA: usize = 128;

/// Tramo de una cadena recorrida: la figura y si se recorre de `a` a `b`.
#[derive(Copy, Clone, Debug)]
struct Tramo {
    e: u16,
    adelante: bool,
}

/// Inicio y fin del tramo en el sentido del recorrido.
fn puntas(c: &Croquis, t: Tramo) -> (u16, u16) {
    let (a, b) = c.extremos(t.e).unwrap_or((0, 0));
    if t.adelante { (a, b) } else { (b, a) }
}

/// Dirección de avance (unitaria) del tramo en el punto `x` (que es suyo).
fn tangente_en(c: &Croquis, t: Tramo, x: V) -> V {
    match c.forma(t.e) {
        Forma::Linea { .. } => {
            let (i, f) = puntas(c, t);
            V::de(c.p(f)).menos(V::de(c.p(i))).unitario()
        }
        Forma::Arco { c: cc, .. } => {
            let r = x.menos(V::de(c.p(cc)));
            let ccw = V(-r.1, r.0).unitario();
            if t.adelante { ccw } else { V(-ccw.0, -ccw.1) }
        }
        _ => V(0, 0),
    }
}

/// Curva desplazada `dl` hacia la izquierda del recorrido, y sus puntas.
fn desplazar(c: &Croquis, t: Tramo, dl: i128) -> Result<(Curva, V, V), ErrorEdicion> {
    let (i, f) = puntas(c, t);
    let (vi, vf) = (V::de(c.p(i)), V::de(c.p(f)));
    match c.forma(t.e) {
        Forma::Linea { .. } => {
            let n = a_lo_largo(V(0, 0), vf.menos(vi).perp(), dl);
            let (a, b) = (vi.mas(n), vf.mas(n));
            Ok((Curva::Seg { a, b }, a, b))
        }
        Forma::Arco { c: cc, .. } => {
            let centro = V::de(c.p(cc));
            let r = vi.menos(centro).largo();
            // Recorrido antihorario: la izquierda es el centro.
            let r2 = if t.adelante { r - dl } else { r + dl };
            if r2 <= EPS * 10 {
                return Err(ErrorEdicion::Desaparece);
            }
            let (a, b) = (a_lo_largo(centro, vi.menos(centro), r2), a_lo_largo(centro, vf.menos(centro), r2));
            Ok((Curva::Circ { c: centro, r: r2, ini: 0, barrido: TAU }, a, b))
        }
        _ => Err(ErrorEdicion::NoEsCadena),
    }
}

/// Copia a distancia `d` de las figuras `sel`: líneas y arcos encadenados
/// (por extremos compartidos) y círculos. `d` positivo va hacia afuera en las
/// cadenas cerradas y a la izquierda del recorrido en las abiertas (y agranda
/// los círculos); negativo, al revés. Devuelve cuántas figuras se crearon.
pub fn equidistancia(c: &mut Croquis, sel: &[u16], d: Q64) -> Result<usize, ErrorEdicion> {
    if sel.is_empty() || sel.len() > MAX_CADENA || d == Q64::CERO {
        return Err(ErrorEdicion::NoEsCadena);
    }
    for &e in sel {
        if !matches!(c.forma(e), Forma::Linea { .. } | Forma::Arco { .. } | Forma::Circulo { .. }) {
            return Err(ErrorEdicion::NoEsCadena);
        }
    }
    let df = d.0;
    // Ninguna punta se comparte entre más de dos figuras elegidas.
    for &e in sel {
        if let Some((a, b)) = c.extremos(e) {
            for x in [a, b] {
                let n = sel.iter().filter(|&&f| c.extremos(f).is_some_and(|(p, q)| p == x || q == x)).count();
                if n > 2 {
                    return Err(ErrorEdicion::NoEsCadena);
                }
            }
        }
    }
    // Primero se calcula todo y se comprueba; después se crea.
    let mut usado;
    let mut creadas = 0usize;
    let mut cadena = [Tramo { e: 0, adelante: true }; MAX_CADENA];
    // Dos pasadas: la primera solo comprueba (sin tocar `c`), la segunda crea.
    for crear in [false, true] {
        usado = [false; MAX_CADENA];
        for i in 0..sel.len() {
            if usado[i] {
                continue;
            }
            if let Forma::Circulo { c: cc, r } = c.forma(sel[i]) {
                usado[i] = true;
                let r2 = r.0.saturating_add(df);
                if r2 <= EPS * 10 {
                    return Err(ErrorEdicion::Desaparece);
                }
                if crear {
                    let capa = c.entidades[sel[i] as usize].capa;
                    let k = c.agregar_circulo(cc, Q64(r2), capa).ok_or(ErrorEdicion::SinLugar)?;
                    let pos = c.p(cc).polar(Q64(r2), Q64::PI_4 + Q64::PI_4 / Q64::de_entero(2));
                    c.agregar_restriccion(Tipo::Diametro { e: k, v: Q64(2 * r2) }, pos);
                    creadas += 1;
                }
                continue;
            }
            let n = armar_cadena(c, sel, i, &mut usado, &mut cadena);
            let tramos = &cadena[..n];
            let cerrada = n > 1 && puntas(c, tramos[0]).0 == puntas(c, tramos[n - 1]).1;
            let dl = if cerrada && area_recorrido(c, tramos) > Ancho::CERO { -df } else { df };
            creadas += offset_cadena(c, tramos, cerrada, dl, crear)?;
        }
    }
    c.estado = crate::Estado::Nuevo;
    Ok(creadas)
}

/// Arma la cadena que contiene `sel[i]`: empieza por una punta libre (si es
/// abierta) y sigue por los extremos compartidos.
fn armar_cadena(c: &Croquis, sel: &[u16], i: usize, usado: &mut [bool; MAX_CADENA], out: &mut [Tramo; MAX_CADENA]) -> usize {
    let vecino = |x: u16, salvo: u16, usado: &[bool; MAX_CADENA]| -> Option<usize> {
        (0..sel.len()).find(|&k| !usado[k] && sel[k] != salvo && c.extremos(sel[k]).is_some_and(|(p, q)| p == x || q == x))
    };
    // Retroceder hasta una punta libre (o dar la vuelta).
    let mut inicio = i;
    let mut adelante = true;
    let mut vistos = [false; MAX_CADENA];
    loop {
        vistos[inicio] = true;
        let (a, b) = c.extremos(sel[inicio]).unwrap_or((0, 0));
        let atras = if adelante { a } else { b };
        match vecino(atras, sel[inicio], usado) {
            Some(k) if !vistos[k] => {
                let (pa, _) = c.extremos(sel[k]).unwrap_or((0, 0));
                // El anterior termina en `atras`.
                adelante = pa != atras;
                inicio = k;
            }
            _ => break,
        }
    }
    let mut n = 0;
    let mut k = inicio;
    loop {
        usado[k] = true;
        out[n] = Tramo { e: sel[k], adelante };
        n += 1;
        let (_, fin) = puntas(c, out[n - 1]);
        match vecino(fin, sel[k], usado) {
            Some(j) if n < MAX_CADENA => {
                let (pa, _) = c.extremos(sel[j]).unwrap_or((0, 0));
                adelante = pa == fin;
                k = j;
            }
            _ => break,
        }
    }
    n
}

/// Área con signo del recorrido (positiva = antihorario; el doble, exacta en 256 bits), con los
/// arcos aproximados por su punto medio.
fn area_recorrido(c: &Croquis, tramos: &[Tramo]) -> Ancho {
    let mut pts = [V(0, 0); 2 * MAX_CADENA];
    let mut n = 0;
    for &t in tramos {
        let (i, _) = puntas(c, t);
        pts[n] = V::de(c.p(i));
        n += 1;
        if let (Forma::Arco { c: cc, .. }, Some((ini, barrido))) = (c.forma(t.e), c.angulos_arco(t.e)) {
            let medio = c.p(cc).polar(c.radio(t.e), ini + barrido.mul(Q64::MEDIO));
            pts[n] = V::de(medio);
            n += 1;
        }
    }
    let mut a = Ancho::CERO;
    for k in 0..n {
        a = a + pts[k].cruz(pts[(k + 1) % n]);
    }
    a
}

/// Desplaza una cadena. Con `crear = false` solo comprueba que se pueda.
fn offset_cadena(c: &mut Croquis, tramos: &[Tramo], cerrada: bool, dl: i128, crear: bool) -> Result<usize, ErrorEdicion> {
    let n = tramos.len();
    let mut curvas = [(Curva::Seg { a: V(0, 0), b: V(0, 0) }, V(0, 0), V(0, 0)); MAX_CADENA];
    for k in 0..n {
        curvas[k] = desplazar(c, tramos[k], dl)?;
    }
    // Uniones: unión k = fin del tramo k con el inicio del k+1.
    let uniones = if cerrada { n } else { n - 1 };
    let mut union = [V(0, 0); MAX_CADENA];
    let mut tangente = [false; MAX_CADENA];
    for k in 0..uniones {
        let j = (k + 1) % n;
        let (fin_k, ini_j) = (curvas[k].2, curvas[j].1);
        let vertice = V::de(c.p(puntas(c, tramos[k]).1));
        let (tk, tj) = (tangente_en(c, tramos[k], vertice), tangente_en(c, tramos[j], vertice));
        // Tangentes: el seno entre las dos direcciones < 10⁻⁶ y el mismo sentido.
        tangente[k] = q64(tk.cruz(tj)).abs() < EPS && tk.punto(tj) > Ancho::CERO;
        union[k] = if fin_k.menos(ini_j).largo() <= EPS {
            fin_k
        } else {
            let mut pts = [V(0, 0); 2];
            let m = cortes(&curvas[k].0, &curvas[j].0, &mut pts);
            let cerca = fin_k.mas(ini_j).por(Q64::MEDIO.0);
            let mejor = pts[..m].iter().copied().min_by_key(|p| p.menos(cerca).largo());
            match mejor {
                Some(p) if p.menos(vertice).largo() < 10 * dl.abs() + UNO => p,
                _ => return Err(ErrorEdicion::NoSeUnen),
            }
        };
    }
    if !crear {
        return Ok(0);
    }
    let necesarios = (uniones + 2, n + 2, 3 * n + 4);
    if c.n_puntos + necesarios.0 > crate::MAX_PUNTOS || c.n_entidades + necesarios.1 > crate::MAX_ENTIDADES || c.n_restricciones + necesarios.2 > crate::MAX_RESTRICCIONES {
        return Err(ErrorEdicion::SinLugar);
    }
    // Puntos de las uniones y, si es abierta, de las dos puntas.
    let mut pu = [0u16; MAX_CADENA];
    for k in 0..uniones {
        pu[k] = c.agregar_punto(union[k].q()).ok_or(ErrorEdicion::SinLugar)?;
    }
    let (p_ini, p_fin) = if cerrada {
        (pu[n - 1], pu[n - 1])
    } else {
        (c.agregar_punto(curvas[0].1.q()).ok_or(ErrorEdicion::SinLugar)?, c.agregar_punto(curvas[n - 1].2.q()).ok_or(ErrorEdicion::SinLugar)?)
    };
    let mut nuevas = [0u16; MAX_CADENA];
    for k in 0..n {
        let t = tramos[k];
        let ini = if k == 0 { p_ini } else { pu[k - 1] };
        let fin = if k == n - 1 && !cerrada { p_fin } else { pu[k] };
        let capa = c.entidades[t.e as usize].capa;
        nuevas[k] = match c.forma(t.e) {
            Forma::Linea { a: oa, b: ob } => {
                let l = c.agregar_linea(ini, fin, capa).ok_or(ErrorEdicion::SinLugar)?;
                c.agregar_restriccion(Tipo::Paralelo { e1: t.e, e2: l }, Punto2::ORIGEN);
                let u = c.p(ob) - c.p(oa);
                let lado = u.normalizar().cruz(&(c.p(ini) - c.p(oa)));
                let medio = |x: V, y: V| V(x.0 / 2 + y.0 / 2, x.1 / 2 + y.1 / 2);
                let medio_o = medio(V::de(c.p(oa)), V::de(c.p(ob)));
                let medio_n = medio(V::de(c.p(ini)), V::de(c.p(fin)));
                let pos = medio(medio_o, medio_n).q();
                c.agregar_restriccion(Tipo::DistanciaPuntoLinea { p: ini, e: t.e, v: Q64(dl.abs()), signo: crate::restriccion::signo_de(lado) }, pos);
                l
            }
            Forma::Arco { c: cc, .. } => {
                // El mismo centro: concéntrico sin más.
                let (a, b) = if t.adelante { (ini, fin) } else { (fin, ini) };
                c.agregar_arco(cc, a, b, capa).ok_or(ErrorEdicion::SinLugar)?
            }
            _ => return Err(ErrorEdicion::NoEsCadena),
        };
    }
    // Tangencias donde la original era tangente; radio a los arcos que no
    // quedan atados por una tangencia con una línea.
    for k in 0..uniones {
        if tangente[k] {
            let j = (k + 1) % n;
            c.agregar_restriccion(Tipo::Tangente { e1: nuevas[k], e2: nuevas[j], signo: 1 }, Punto2::ORIGEN);
        }
    }
    for k in 0..n {
        if !matches!(c.forma(nuevas[k]), Forma::Arco { .. }) {
            continue;
        }
        let es_linea = |x: usize| matches!(c.forma(nuevas[x]), Forma::Linea { .. });
        let antes = (k > 0 || cerrada) && tangente[(k + n - 1) % n] && es_linea((k + n - 1) % n);
        let despues = (k + 1 < n || cerrada) && k < uniones && tangente[k] && es_linea((k + 1) % n);
        if !antes && !despues {
            let r = c.radio(nuevas[k]);
            let cc = c.p(c.centro(nuevas[k]).unwrap_or(0));
            let (ini, barrido) = c.angulos_arco(nuevas[k]).unwrap_or((Q64::CERO, Q64::CERO));
            c.agregar_restriccion(Tipo::Radio { e: nuevas[k], v: r }, cc.polar(r.mul(Q64::de_fraccion(2, 3)), ini + barrido.mul(Q64::MEDIO)));
        }
    }
    // Puntas de una cadena abierta: sobre la normal de la punta original.
    if !cerrada {
        for (t, p_nuevo, del_inicio) in [(tramos[0], p_ini, true), (tramos[n - 1], p_fin, false)] {
            let (i, f) = puntas(c, t);
            let original = if del_inicio { i } else { f };
            let capa = c.entidades[t.e as usize].capa;
            match c.forma(t.e) {
                Forma::Linea { .. } => {
                    let g = c.agregar_linea(original, p_nuevo, capa).ok_or(ErrorEdicion::SinLugar)?;
                    c.entidades[g as usize].construccion = true;
                    c.agregar_restriccion(Tipo::Perpendicular { e1: t.e, e2: g }, Punto2::ORIGEN);
                }
                Forma::Arco { c: cc, .. } => {
                    let g = c.agregar_linea(cc, original, capa).ok_or(ErrorEdicion::SinLugar)?;
                    c.entidades[g as usize].construccion = true;
                    c.agregar_restriccion(Tipo::EnEntidad { p: p_nuevo, e: g }, Punto2::ORIGEN);
                }
                _ => {}
            }
        }
    }
    Ok(n)
}

// ── Recortar ─────────────────────────────────────────────────────────────

/// Intersecciones interiores de `e` con las demás figuras, ordenadas.
fn cortes_de(c: &Croquis, e: u16, ce: &Curva, out: &mut [Corte; MAX_CORTES]) -> usize {
    let mut n = 0;
    let eps = ce.eps();
    for f in c.vivos_entidades() {
        if f == e {
            continue;
        }
        let Some(cf) = curva(c, f) else { continue };
        let mut pts = [V(0, 0); 2];
        let k = cortes(ce, &cf, &mut pts);
        for &q in &pts[..k] {
            if !cf.contiene(q) || !ce.contiene(q) {
                continue;
            }
            let t = ce.parametro(q);
            let interior = if ce.completa() { true } else { t > eps && t < ce.fin() - eps };
            if !interior {
                continue;
            }
            // Sin repetidos (dos figuras que cortan en el mismo lugar).
            if out[..n].iter().any(|x: &Corte| (x.t - t).abs() <= eps) {
                continue;
            }
            if n < MAX_CORTES {
                out[n] = Corte { t, p: q, f };
                n += 1;
            }
        }
    }
    // Orden por parámetro (inserción: son pocos).
    for i in 1..n {
        let mut j = i;
        while j > 0 && out[j - 1].t > out[j].t {
            out.swap(j - 1, j);
            j -= 1;
        }
    }
    n
}

/// Punto nuevo en `x` atado a la figura que cortó.
fn punto_de_corte(c: &mut Croquis, x: Corte) -> Result<u16, ErrorEdicion> {
    let p = c.agregar_punto(x.p.q()).ok_or(ErrorEdicion::SinLugar)?;
    c.agregar_restriccion(Tipo::EnEntidad { p, e: x.f }, Punto2::ORIGEN).ok_or(ErrorEdicion::SinLugar)?;
    Ok(p)
}

/// `viejo` dejó de ser extremo y lo reemplaza `nuevo`: si quedó sin uso, las
/// horizontales y verticales pasan a `nuevo` y el resto de lo que lo usaba se
/// va con él (salvo que esté anclado).
fn soltar(c: &mut Croquis, viejo: u16, nuevo: u16) {
    if c.usos_punto(viejo) > 0 || c.puntos[viejo as usize].fijo {
        return;
    }
    for i in 0..c.n_restricciones {
        let t = &mut c.restricciones[i].tipo;
        if matches!(t, Tipo::Horizontal { .. } | Tipo::Vertical { .. }) && t.usa_punto(viejo) {
            t.cambiar_punto(viejo, nuevo);
            if t.degenerada() {
                *t = Tipo::Nada;
            }
        }
    }
    c.borrar_punto(viejo);
}

/// Recorta la figura `e` en el tramo donde se hizo clic (`q`): se borra la
/// parte entre las dos intersecciones más cercanas (o hasta el extremo). Si no
/// la corta nada, se borra entera.
pub fn recortar(c: &mut Croquis, e: u16, q: Punto2) -> Result<(), ErrorEdicion> {
    let ce = curva(c, e).ok_or(ErrorEdicion::NoRecortable)?;
    let mut lista = [Corte { t: 0, p: V(0, 0), f: 0 }; MAX_CORTES];
    let n = cortes_de(c, e, &ce, &mut lista);
    let cs = &lista[..n];
    let tq = ce.parametro(V::de(q));
    if c.n_puntos + 2 > crate::MAX_PUNTOS || c.n_entidades + 1 > crate::MAX_ENTIDADES || c.n_restricciones + 6 > crate::MAX_RESTRICCIONES {
        return Err(ErrorEdicion::SinLugar);
    }
    let capa = c.entidades[e as usize].capa;
    let construccion = c.entidades[e as usize].construccion;
    match c.forma(e) {
        Forma::Linea { a, b } => {
            let lo = cs.iter().rev().find(|x| x.t < tq).copied();
            let hi = cs.iter().find(|x| x.t > tq).copied();
            match (lo, hi) {
                (None, None) => c.borrar_entidad(e),
                (Some(x), None) => {
                    let px = punto_de_corte(c, x)?;
                    c.entidades[e as usize].forma = Forma::Linea { a, b: px };
                    soltar(c, b, px);
                }
                (None, Some(x)) => {
                    let px = punto_de_corte(c, x)?;
                    c.entidades[e as usize].forma = Forma::Linea { a: px, b };
                    soltar(c, a, px);
                }
                (Some(x1), Some(x2)) => {
                    let p1 = punto_de_corte(c, x1)?;
                    let p2 = punto_de_corte(c, x2)?;
                    c.entidades[e as usize].forma = Forma::Linea { a, b: p1 };
                    let nueva = c.agregar_linea(p2, b, capa).ok_or(ErrorEdicion::SinLugar)?;
                    c.entidades[nueva as usize].construccion = construccion;
                    // Los dos tramos siguen en la misma recta.
                    c.agregar_restriccion(Tipo::EnEntidad { p: p2, e }, Punto2::ORIGEN);
                    c.agregar_restriccion(Tipo::EnEntidad { p: b, e }, Punto2::ORIGEN);
                }
            }
        }
        Forma::Circulo { c: cc, .. } => {
            if n < 2 {
                c.borrar_entidad(e);
                return Ok(());
            }
            // Tramo cíclico que contiene el clic: del corte anterior al siguiente.
            let lo = cs.iter().rev().find(|x| x.t < tq).copied().unwrap_or(cs[n - 1]);
            let hi = cs.iter().find(|x| x.t > tq).copied().unwrap_or(cs[0]);
            let ph = punto_de_corte(c, hi)?;
            let pl = punto_de_corte(c, lo)?;
            // Queda el arco antihorario de `hi` a `lo`.
            c.entidades[e as usize].forma = Forma::Arco { c: cc, a: ph, b: pl };
        }
        Forma::Arco { c: cc, a, b } => {
            let lo = cs.iter().rev().find(|x| x.t < tq).copied();
            let hi = cs.iter().find(|x| x.t > tq).copied();
            match (lo, hi) {
                (None, None) => c.borrar_entidad(e),
                (Some(x), None) => {
                    let px = punto_de_corte(c, x)?;
                    c.entidades[e as usize].forma = Forma::Arco { c: cc, a, b: px };
                    soltar(c, b, px);
                }
                (None, Some(x)) => {
                    let px = punto_de_corte(c, x)?;
                    c.entidades[e as usize].forma = Forma::Arco { c: cc, a: px, b };
                    soltar(c, a, px);
                }
                (Some(x1), Some(x2)) => {
                    let p1 = punto_de_corte(c, x1)?;
                    let p2 = punto_de_corte(c, x2)?;
                    c.entidades[e as usize].forma = Forma::Arco { c: cc, a, b: p1 };
                    let nuevo = c.agregar_arco(cc, p2, b, capa).ok_or(ErrorEdicion::SinLugar)?;
                    c.entidades[nuevo as usize].construccion = construccion;
                    c.agregar_restriccion(Tipo::Igual { e1: e, e2: nuevo }, Punto2::ORIGEN);
                }
            }
        }
        _ => return Err(ErrorEdicion::NoRecortable),
    }
    c.estado = crate::Estado::Nuevo;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, nuevo, pt, q};
    use crate::solver::{Resolutor, Resultado};
    use crate::Estado;

    fn cerca(a: Punto2, b: Punto2) -> bool {
        a.distancia(&b) < Q64::de_fraccion(1, 1000)
    }

    /// Rectángulo 0,0–80,40 anclado y acotado (definido). Devuelve las esquinas.
    fn rectangulo(c: &mut Croquis) -> [u16; 4] {
        let p = [c.agregar_punto(pt(0, 0)).unwrap(), c.agregar_punto(pt(80, 0)).unwrap(), c.agregar_punto(pt(80, 40)).unwrap(), c.agregar_punto(pt(0, 40)).unwrap()];
        for i in 0..4 {
            c.agregar_linea(p[i], p[(i + 1) % 4], 0).unwrap();
        }
        c.puntos[p[0] as usize].fijo = true;
        c.agregar_restriccion(Tipo::Horizontal { a: p[0], b: p[1] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Horizontal { a: p[3], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[1], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[0], b: p[3] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::DistanciaH { a: p[0], b: p[1], v: q(80), signo: 1 }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::DistanciaV { a: p[0], b: p[3], v: q(40), signo: 1 }, Punto2::ORIGEN);
        p
    }

    #[test]
    fn el_empalme_es_tangente_hasta_el_ultimo_bit() {
        // Esquinas en ángulos al azar, lejos del origen: la distancia del centro del arco a cada
        // recta es el radio a pocos bits (con las direcciones en Q64 el error llegaba a 10⁻⁸ mm).
        let (mut peor, mut medidas) = (0i128, 0);
        for k in 0..40i64 {
            let c = croquis();
            let v = c.agregar_punto(Punto2::new(Q64::de_fraccion(312_345 + 977 * k, 1000), Q64::de_fraccion(187_654 - 331 * k, 1000))).unwrap();
            let ang = |j: i64| Q64::de_fraccion(j, 100);
            let a = c.agregar_punto(c.p(v).polar(Q64::de_entero(140), ang(17 * k))).unwrap();
            let b = c.agregar_punto(c.p(v).polar(Q64::de_entero(95), ang(17 * k + 60 + 7 * k % 150))).unwrap();
            c.agregar_linea(a, v, 0).unwrap();
            c.agregar_linea(v, b, 0).unwrap();
            let r = Q64::de_fraccion(5_000 + 311 * k, 1000);
            let arco = empalmar(c, v, r).unwrap();
            let Forma::Arco { c: cc, a: t1, b: t2 } = c.forma(arco) else { panic!() };
            for (t, otro) in [(t1, a), (t2, b), (t1, b), (t2, a)] {
                // La recta que termina en t (la de a o la de b).
                if !(0..c.n_entidades as u16).any(|e| matches!(c.forma(e), Forma::Linea { a: x, b: y } if (x == t && y == otro) || (y == t && x == otro))) {
                    continue;
                }
                let (p, q, ce) = (V::de(c.p(t)), V::de(c.p(otro)), V::de(c.p(cc)));
                let d = q.menos(p);
                let cruz = d.cruz(ce.menos(p));
                let dist = cociente(if cruz.es_negativo() { -cruz } else { cruz }, d.largo());
                peor = peor.max((dist - r.0).abs());
                medidas += 1;
            }
        }
        // Las dos tangencias de cada empalme; 2⁻⁶⁴ mm por unidad: pocos bits.
        assert_eq!(medidas, 80);
        assert!(peor <= 8, "error de tangencia: {peor} × 2⁻⁶⁴ mm");
    }

    #[test]
    fn empalme_de_las_cuatro_esquinas_sigue_definido() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let p = rectangulo(c);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido);
        let arco = empalmar(c, p[2], q(10)).unwrap();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        // Tangencias en (70,40) y (80,30); centro en (70,30).
        assert!(cerca(c.p(c.centro(arco).unwrap()), pt(70, 30)));
        let (ea, eb) = c.extremos(arco).unwrap();
        assert!(cerca(c.p(ea), pt(80, 30)) && cerca(c.p(eb), pt(70, 40)), "{:?} {:?}", c.p(ea), c.p(eb));
        let (_, barrido) = c.angulos_arco(arco).unwrap();
        assert!((barrido - Q64::PI_2).abs() < Q64::de_fraccion(1, 10_000), "un cuarto de vuelta");
        assert!(c.puntos[p[2] as usize].vivo && c.usos_punto(p[2]) == 0, "el vértice queda virtual");
        // Las otras tres (la del origen también: el anclaje sigue).
        for k in [0, 1, 3] {
            empalmar(c, p[k], q(5)).unwrap();
        }
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido);
        assert_eq!(c.vivos_entidades().count(), 8);
        // Cambiar el ancho: los empalmes acompañan.
        let cota = c.vivas_restricciones().find(|&i| matches!(c.restricciones[i as usize].tipo, Tipo::DistanciaH { .. })).unwrap();
        c.restricciones[cota as usize].tipo.fijar_valor(q(100));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.p(c.centro(arco).unwrap()), pt(90, 30)), "{:?}", c.p(c.centro(arco).unwrap()));
    }

    #[test]
    fn chaflan_de_una_esquina_sigue_definido_y_es_editable() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let p = rectangulo(c);
        let corte = chaflan(c, p[2], q(10)).unwrap();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        let (x, y) = c.extremos(corte).unwrap();
        let mut ext = [c.p(x), c.p(y)];
        ext.sort_by_key(|v| v.x.0);
        assert!(cerca(ext[0], pt(70, 40)) && cerca(ext[1], pt(80, 30)), "{ext:?}");
        // Asimétrico: una de las cotas a 20.
        let cota = c.vivas_restricciones().filter(|&i| matches!(c.restricciones[i as usize].tipo, Tipo::Distancia { .. })).last().unwrap();
        c.restricciones[cota as usize].tipo.fijar_valor(q(20));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (x, y) = c.extremos(corte).unwrap();
        let largo = c.p(x).distancia(&c.p(y));
        let esperado = Q64::de_entero(500).raiz(); // √(10² + 20²)
        assert!((largo - esperado).abs() < Q64::de_fraccion(1, 1000), "{largo:?}");
        assert_eq!(chaflan(c, p[1], q(41)), Err(ErrorEdicion::DistanciaGrande));
    }

    fn lineas_de(c: &Croquis) -> usize {
        c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. }) && !c.entidades[e as usize].construccion).count()
    }

    #[test]
    fn equidistancia_de_un_rectangulo() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        rectangulo(c);
        let sel: [u16; 4] = [0, 1, 2, 3];
        // Hacia afuera.
        assert_eq!(equidistancia(c, &sel, q(5)), Ok(4));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        let (lo, hi) = c.caja().unwrap();
        assert!(cerca(lo, pt(-5, -5)) && cerca(hi, pt(85, 45)), "{lo:?} {hi:?}");
        // Si cambia el ancho del original, la copia acompaña.
        let cota = c.vivas_restricciones().find(|&i| matches!(c.restricciones[i as usize].tipo, Tipo::DistanciaH { .. })).unwrap();
        c.restricciones[cota as usize].tipo.fijar_valor(q(100));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.caja().unwrap().1, pt(105, 45)));
        // Hacia adentro (sobre el original).
        let c2 = croquis();
        rectangulo(c2);
        equidistancia(c2, &sel, q(-5)).unwrap();
        assert_eq!(r.resolver(c2), Resultado::Resuelto);
        let nuevas: [u16; 4] = [4, 5, 6, 7];
        let mut lo = pt(1000, 1000);
        let mut hi = pt(-1000, -1000);
        for e in nuevas {
            let (a, b) = c2.extremos(e).unwrap();
            for p in [c2.p(a), c2.p(b)] {
                lo = Punto2::new(lo.x.min(p.x), lo.y.min(p.y));
                hi = Punto2::new(hi.x.max(p.x), hi.y.max(p.y));
            }
        }
        assert!(cerca(lo, pt(5, 5)) && cerca(hi, pt(75, 35)), "{lo:?} {hi:?}");
    }

    #[test]
    fn equidistancia_con_empalmes_sigue_tangente() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let p = rectangulo(c);
        for k in 0..4 {
            empalmar(c, p[k], q(10)).unwrap();
        }
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let sel: [u16; 8] = core::array::from_fn(|i| i as u16);
        assert_eq!(equidistancia(c, &sel, q(5)), Ok(8));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        let arcos: [u16; 4] = {
            let mut v = [0u16; 4];
            let mut n = 0;
            for e in 8..c.n_entidades as u16 {
                if matches!(c.forma(e), Forma::Arco { .. }) {
                    v[n] = e;
                    n += 1;
                }
            }
            assert_eq!(n, 4);
            v
        };
        for a in arcos {
            assert!((c.radio(a) - q(15)).abs() < Q64::de_fraccion(1, 1000), "{:?}", c.radio(a));
        }
        let (lo, hi) = c.caja().unwrap();
        assert!(cerca(lo, pt(-5, -5)) && cerca(hi, pt(85, 45)), "{lo:?} {hi:?}");
        // Hacia adentro 10: los arcos de radio 10 desaparecen.
        let c2 = croquis();
        let p = rectangulo(c2);
        for k in 0..4 {
            empalmar(c2, p[k], q(10)).unwrap();
        }
        assert_eq!(equidistancia(c2, &sel, q(-10)), Err(ErrorEdicion::Desaparece));
        assert_eq!(c2.vivos_entidades().count(), 8, "no creó nada");
    }

    #[test]
    fn equidistancia_abierta_circulos_y_errores() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        // Una L anclada y acotada.
        let (a, b, d) = (c.agregar_punto(pt(0, 0)).unwrap(), c.agregar_punto(pt(40, 0)).unwrap(), c.agregar_punto(pt(40, 30)).unwrap());
        let l1 = c.agregar_linea(a, b, 0).unwrap();
        let l2 = c.agregar_linea(b, d, 0).unwrap();
        c.puntos[a as usize].fijo = true;
        c.agregar_restriccion(Tipo::Horizontal { a, b }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: b, b: d }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Distancia { a, b, v: q(40) }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Distancia { a: b, b: d, v: q(30) }, Punto2::ORIGEN);
        // Elegidas en desorden: igual se encadenan. Izquierda de a→b→d = arriba/adentro.
        assert_eq!(equidistancia(c, &[l2, l1], q(3)), Ok(2));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
        assert_eq!(lineas_de(c), 4);
        let esquina = c.punto_cercano(pt(37, 3), Q64::de_fraccion(1, 100));
        assert!(esquina.is_some(), "la esquina de la copia está en (37, 3)");
        // Círculo: más grande.
        let cc = c.agregar_punto(pt(100, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(8), 0).unwrap();
        assert_eq!(equidistancia(c, &[k], q(2)), Ok(1));
        let nuevo_k = c.vivos_entidades().last().unwrap();
        assert_eq!(c.radio(nuevo_k), q(10));
        assert_eq!(equidistancia(c, &[k], q(-9)), Err(ErrorEdicion::Desaparece));
        // Tres líneas en un mismo punto: se ramifica.
        let e = c.agregar_punto(pt(40, -30)).unwrap();
        let l3 = c.agregar_linea(b, e, 0).unwrap();
        assert_eq!(equidistancia(c, &[l1, l2, l3], q(1)), Err(ErrorEdicion::NoEsCadena));
    }

    #[test]
    fn empalme_rechaza_lo_que_no_puede() {
        let c = croquis();
        let p = rectangulo(c);
        assert_eq!(empalmar(c, p[1], q(45)), Err(ErrorEdicion::RadioGrande));
        let suelto = c.agregar_punto(pt(5, 5)).unwrap();
        assert_eq!(empalmar(c, suelto, q(1)), Err(ErrorEdicion::NoEsEsquina));
        let (a, b, m) = (c.agregar_punto(pt(0, 100)).unwrap(), c.agregar_punto(pt(20, 100)).unwrap(), c.agregar_punto(pt(10, 100)).unwrap());
        c.agregar_linea(a, m, 0).unwrap();
        c.agregar_linea(m, b, 0).unwrap();
        assert_eq!(empalmar(c, m, q(1)), Err(ErrorEdicion::Alineadas));
        assert_eq!(c.vivos_entidades().count(), 6, "no tocó nada");
    }

    #[test]
    fn recortar_lineas_en_cruz() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        // Horizontal larga cortada por dos verticales.
        let (a, b) = (c.agregar_punto(pt(0, 0)).unwrap(), c.agregar_punto(pt(100, 0)).unwrap());
        let h = c.agregar_linea(a, b, 0).unwrap();
        c.agregar_restriccion(Tipo::Horizontal { a, b }, Punto2::ORIGEN);
        for x in [30, 70] {
            let (p, q2) = (c.agregar_punto(pt(x, -20)).unwrap(), c.agregar_punto(pt(x, 20)).unwrap());
            c.agregar_linea(p, q2, 0).unwrap();
        }
        // Clic en el medio: quedan dos tramos alineados.
        recortar(c, h, pt(50, 0)).unwrap();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (x, y) = c.extremos(h).unwrap();
        assert!(cerca(c.p(x), pt(0, 0)) && cerca(c.p(y), pt(30, 0)));
        let otra = c.vivos_entidades().last().unwrap();
        let (x, y) = c.extremos(otra).unwrap();
        assert!(cerca(c.p(x), pt(70, 0)) && cerca(c.p(y), pt(100, 0)));
        // Clic en un extremo: se acorta hasta el corte; el extremo viejo se va.
        let v = 1; // la vertical de x = 30
        recortar(c, v, pt(30, 15)).unwrap();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (x, y) = c.extremos(v).unwrap();
        assert!(cerca(c.p(x), pt(30, -20)) && cerca(c.p(y), pt(30, 0)), "{:?} {:?}", c.p(x), c.p(y));
        assert!(c.punto_cercano(pt(30, 20), Q64::de_fraccion(1, 100)).is_none(), "el extremo recortado ya no está");
        // Sin cortes: se borra entera.
        let (p, q2) = (c.agregar_punto(pt(0, 50)).unwrap(), c.agregar_punto(pt(10, 50)).unwrap());
        let suelta = c.agregar_linea(p, q2, 0).unwrap();
        recortar(c, suelta, pt(5, 50)).unwrap();
        assert!(!c.entidades[suelta as usize].viva());
    }

    #[test]
    fn recortar_circulo_y_arco() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(10), 0).unwrap();
        let (a, b) = (c.agregar_punto(pt(-20, 0)).unwrap(), c.agregar_punto(pt(20, 0)).unwrap());
        c.agregar_linea(a, b, 0).unwrap();
        // Clic arriba: queda la mitad de abajo (arco de (-10,0) a (10,0) antihorario).
        recortar(c, k, pt(0, 10)).unwrap();
        assert!(matches!(c.forma(k), Forma::Arco { .. }));
        let (ea, eb) = c.extremos(k).unwrap();
        assert!(cerca(c.p(ea), pt(-10, 0)) && cerca(c.p(eb), pt(10, 0)), "{:?} {:?}", c.p(ea), c.p(eb));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        // Una vertical por el centro corta el arco: recortar el cuarto izquierdo.
        let (p, q2) = (c.agregar_punto(pt(0, -20)).unwrap(), c.agregar_punto(pt(0, 5)).unwrap());
        c.agregar_linea(p, q2, 0).unwrap();
        recortar(c, k, pt(-7, -7)).unwrap();
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let (ea, eb) = c.extremos(k).unwrap();
        assert!(cerca(c.p(ea), pt(0, -10)) && cerca(c.p(eb), pt(10, 0)), "{:?} {:?}", c.p(ea), c.p(eb));
        // Un círculo con un solo corte (tangente) se borra.
        let c2 = c.agregar_punto(pt(50, 10)).unwrap();
        let k2 = c.agregar_circulo(c2, q(3), 0).unwrap();
        recortar(c, k2, pt(50, 13)).unwrap();
        assert!(!c.entidades[k2 as usize].viva());
    }
}
