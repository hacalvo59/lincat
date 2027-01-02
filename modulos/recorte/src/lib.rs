//! **El recorte:** por dónde puede andar el centro de una herramienta redonda sin morder el
//! dibujo. La paralela a un contorno (el offset), validada contra **todos** los bordes (no solo
//! la esquina vecina), con sus esquinas redondeadas o vivas; el camino que sale, encadenado
//! ([`camino`]); y las filas de una cajera libres de bordes.
//!
//! No sabe de ninguna app: lo usa el CAM y lo puede usar cualquier otra (el control, el
//! optimizador de cortes, el CAD). Recibe figuras y devuelve figuras, en Q64.
//!
//! Regla única: un punto del camino vale si está a un radio o más de cada figura del dibujo.
//! Cada figura compensada (y cada redondeo de esquina) se parte donde su distancia a otra vale
//! justo el radio y se queda lo válido; así salen bien las muescas angostas, los cuellos y las
//! islas pegadas al borde.
//!
//! **Todo en Q64.** Las distancias al cuadrado y los productos escalares van en 256 bits
//! (`Ancho`, unidades de 2⁻¹²⁸ mm²): exactos, sin redondeo.
#![no_std]

pub mod camino;

use dibujo::contorno::{Contorno, Elemento, Figura};
use motor::q64::{Ancho, Punto2, Q64};

/// Lo que se perdona al medir contra el radio (mm): la tolerancia de unión del dibujo.
pub const EPS: Q64 = Q64::de_fraccion(2, 1000);
/// Extremos de dos tramos que se consideran el mismo punto (mm).
pub const PEGADOS: Q64 = Q64::de_fraccion(4, 1000);
/// Cuánto puede apartarse una cuerda de su arco al armar las filas (mm).
const FLECHA: Q64 = Q64::de_fraccion(4, 1000);
const TAU: Q64 = Q64::TAU;
/// Cortes por tramo y tramos por fila.
const MAX_CORTES: usize = 512;
pub const MAX_INTERVALOS: usize = 256;

/// Figura vacía (para llenar tablas).
pub const VACIA: Figura = Figura::Linea { a: Punto2::ORIGEN, b: Punto2::ORIGEN };

// ── Números ─────────────────────────────────────────────────────────

const fn q(num: i64, den: i64) -> Q64 {
    Q64::de_fraccion(num, den)
}

/// El cuadrado de una longitud, exacto (256 bits).
const fn cuad(v: Q64) -> Ancho {
    Ancho::mul(v.0, v.0)
}

/// Largo al cuadrado de un vector, exacto.
const fn d2(v: Punto2) -> Ancho {
    cuad(v.x).sumar(cuad(v.y))
}

/// Producto escalar, exacto.
const fn punto_ancho(a: Punto2, b: Punto2) -> Ancho {
    a.punto_ancho(&b)
}

/// Un cociente de dos sumas de productos como Q64 (`num / den`), redondeado y saturado.
const fn cociente(num: Ancho, den: Ancho) -> Q64 {
    Q64::cociente_ancho(num, den)
}

/// Un área en mm² (`num / den`, exacta salvo el redondeo de num/den), para los umbrales.
const fn mm2(num: i64, den: i64) -> Ancho {
    Ancho::mul(Q64::de_fraccion(num, den).0, Q64::UNO.0)
}

/// La raíz de una suma de productos (no negativa) como Q64: un largo.
const fn raiz(v: Ancho) -> Q64 {
    Q64::raiz_ancho(v)
}

/// `v` escalado por `num / den` (los tres Q64), con una sola división por componente.
fn escalar_por(v: Punto2, num: Q64, den: Q64) -> Punto2 {
    Punto2::new(v.x.mul_div(num, den), v.y.mul_div(num, den))
}

/// ¿Tienen el mismo signo, los dos distintos de cero? (`a·b > 0`)
const fn mismo_signo(a: Q64, b: Q64) -> bool {
    (a.0 > 0 && b.0 > 0) || (a.0 < 0 && b.0 < 0)
}

// ── La figura ───────────────────────────────────────────────────────

/// El punto a la fracción `t` (0 a 1).
pub fn en(f: &Figura, t: Q64) -> Punto2 {
    match *f {
        Figura::Linea { a, b } => Punto2::new(a.x + (b.x - a.x).mul(t), a.y + (b.y - a.y).mul(t)),
        Figura::Arco { c, r, ang, barrido } => c.polar(r, ang + barrido.mul(t)),
    }
}

pub fn largo(f: &Figura) -> Q64 {
    match *f {
        Figura::Linea { a, b } => (b - a).longitud(),
        Figura::Arco { r, barrido, .. } => r.mul(barrido.abs()),
    }
}

/// La parte de `t0` a `t1`.
pub fn parte(f: &Figura, t0: Q64, t1: Q64) -> Figura {
    match *f {
        Figura::Linea { .. } => Figura::Linea { a: en(f, t0), b: en(f, t1) },
        Figura::Arco { c, r, ang, barrido } => Figura::Arco { c, r, ang: ang + barrido.mul(t0), barrido: barrido.mul(t1 - t0) },
    }
}

/// Dirección de avance (sin normalizar) en `t`.
fn tangente(f: &Figura, t: Q64) -> Punto2 {
    match *f {
        Figura::Linea { a, b } => b - a,
        Figura::Arco { c, barrido, .. } => {
            let v = (en(f, t) - c).izquierda();
            if barrido < Q64::CERO { -v } else { v }
        }
    }
}

/// Caja (la del círculo entero si es un arco).
fn caja(f: &Figura) -> [Q64; 4] {
    match *f {
        Figura::Linea { a, b } => [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)],
        Figura::Arco { c, r, .. } => [c.x - r, c.y - r, c.x + r, c.y + r],
    }
}

fn se_tocan(m: [Q64; 4], z: [Q64; 4], holgura: Q64) -> bool {
    m[0] <= z[2] + holgura && m[2] + holgura >= z[0] && m[1] <= z[3] + holgura && m[3] + holgura >= z[1]
}

fn cerca_de(f: &Figura, z: [Q64; 4], holgura: Q64) -> bool {
    se_tocan(caja(f), z, holgura)
}

/// Fracción del punto del arco en la dirección de `p` desde el centro, si cae dentro del barrido.
fn t_de(f: &Figura, p: Punto2) -> Option<Q64> {
    let Figura::Arco { c, ang, barrido, .. } = *f else { return None };
    let v = (p - c).angulo();
    let mut a = if barrido < Q64::CERO { ang - v } else { v - ang };
    while a < Q64::CERO {
        a += TAU;
    }
    while a >= TAU {
        a -= TAU;
    }
    let total = barrido.abs();
    (total > Q64::CERO && a <= total).then(|| a / total)
}

/// Distancia al cuadrado de `p` a la figura (Q64).
fn distancia2(f: &Figura, p: Punto2) -> Ancho {
    match *f {
        Figura::Linea { a, b } => {
            let v = b - a;
            let l2 = d2(v);
            let t = if l2 > Ancho::CERO { cociente(punto_ancho(p - a, v), l2).clamp(Q64::CERO, Q64::UNO) } else { Q64::CERO };
            d2(p - Punto2::new(a.x + v.x.mul(t), a.y + v.y.mul(t)))
        }
        Figura::Arco { c, r, barrido, .. } => {
            if barrido.abs() >= TAU - q(1, 1_000_000) || t_de(f, p).is_some() {
                cuad((p - c).longitud() - r)
            } else {
                d2(p - en(f, Q64::CERO)).min(d2(p - en(f, Q64::UNO)))
            }
        }
    }
}

// ── El índice y los bordes ──────────────────────────────────────────

/// Grupos del índice de cercanía.
const GRUPOS: usize = 1024;

/// Cajas de grupos de figuras seguidas, para no mirar todo el dibujo por tramo.
pub struct Indice {
    cajas: [[Q64; 4]; GRUPOS],
    cada: usize,
}

impl Indice {
    pub fn nuevo(elementos: &[Elemento]) -> Indice {
        let cada = (elementos.len() / GRUPOS + 1).max(8);
        let mut cajas = [[Q64::MAX, Q64::MAX, Q64::MIN, Q64::MIN]; GRUPOS];
        for (i, e) in elementos.iter().enumerate() {
            let (m, c) = (caja(&e.figura), &mut cajas[i / cada]);
            *c = [c[0].min(m[0]), c[1].min(m[1]), c[2].max(m[2]), c[3].max(m[3])];
        }
        Indice { cajas, cada }
    }
}

/// Las figuras que la fresa no puede morder: contornos cerrados de la
/// operación, o un borde con sus islas.
#[derive(Copy, Clone)]
pub struct Bordes<'a> {
    pub elementos: &'a [Elemento],
    pub contornos: &'a [Contorno],
    /// Un bit por contorno. `None` = todos los contornos cerrados.
    pub elegidos: Option<&'a [u64]>,
    pub indice: &'a Indice,
}

impl Bordes<'_> {
    /// Las figuras que pueden estar a `holgura` o menos de `zona`.
    fn cada_cerca(&self, zona: [Q64; 4], holgura: Q64, f: &mut impl FnMut(&Figura) -> bool) -> bool {
        let ix = self.indice;
        let uno = |c: &Contorno, f: &mut dyn FnMut(&Figura) -> bool| {
            let fin = (c.ini + c.n) as usize;
            let mut i = c.ini as usize;
            while i < fin {
                let g = i / ix.cada;
                let sigue = ((g + 1) * ix.cada).min(fin);
                if se_tocan(ix.cajas[g], zona, holgura) && !self.elementos[i..sigue].iter().all(|e| f(&e.figura)) {
                    return false;
                }
                i = sigue;
            }
            true
        };
        match self.elegidos {
            None => self.contornos.iter().filter(|c| c.cerrado).all(|c| uno(c, f)),
            Some(bits) => bits.iter().enumerate().all(|(k, &palabra)| {
                let mut resta = palabra;
                while resta != 0 {
                    let i = k * 64 + resta.trailing_zeros() as usize;
                    resta &= resta - 1;
                    if !uno(&self.contornos[i], f) {
                        return false;
                    }
                }
                true
            }),
        }
    }

    /// ¿La recta `a`–`b` queda a un radio o más de todo?
    pub fn libre(&self, a: Punto2, b: Punto2, radio: Q64) -> bool {
        let recta = Figura::Linea { a, b };
        let zona = caja(&recta);
        let min2 = cuad((radio - EPS - EPS - FLECHA).max(Q64::CERO));
        self.cada_cerca(zona, radio + EPS, &mut |f| {
            if !cerca_de(f, zona, radio) {
                return true;
            }
            let mut ok = true;
            cuerdas(f, &mut |p, q| {
                let lado = |o: Punto2, d: Punto2, v: Punto2| (d - o).cruz_ancho(&(v - o)) > Ancho::CERO;
                let cruza = lado(a, b, p) != lado(a, b, q) && lado(p, q, a) != lado(p, q, b);
                let otra = Figura::Linea { a: p, b: q };
                let d = distancia2(&recta, p).min(distancia2(&recta, q)).min(distancia2(&otra, a)).min(distancia2(&otra, b));
                ok &= !cruza && d >= min2;
            });
            ok
        })
    }
}

/// La figura como cuerdas (una sola si es recta).
pub fn cuerdas(f: &Figura, cada: &mut impl FnMut(Punto2, Punto2)) {
    match *f {
        Figura::Linea { a, b } => cada(a, b),
        Figura::Arco { r, barrido, .. } => {
            let paso = ((FLECHA * Q64::de_entero(8)) / r.max(FLECHA)).raiz().min(q(1, 5));
            let n = (-(-(barrido.abs() / paso)).piso()).clamp(1, 4096);
            let mut previo = en(f, Q64::CERO);
            for k in 1..=n {
                let p = en(f, Q64::de_fraccion(k, n));
                cada(previo, p);
                previo = p;
            }
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Falla {
    /// Más cortes o tramos que lugar.
    Lleno,
}

/// Cortes de un tramo (fracciones en 0..1).
struct Cortes {
    t: [Q64; MAX_CORTES],
    n: usize,
    lleno: bool,
}

impl Cortes {
    fn poner(&mut self, t: Q64) {
        // Lo que está a menos de 10⁻⁹ de una punta no la parte.
        // (el margen de antes: 4·2⁻³²)
        if t <= Q64(4 << 32) || t >= Q64::UNO - Q64(4 << 32) {
            return;
        }
        if self.n == MAX_CORTES {
            self.lleno = true;
            return;
        }
        let mut i = self.n;
        while i > 0 && self.t[i - 1] > t {
            self.t[i] = self.t[i - 1];
            i -= 1;
        }
        self.t[i] = t;
        self.n += 1;
    }
}

/// Puntos del candidato sobre la recta infinita por `o` con dirección `d`.
fn con_recta(cand: &Figura, o: Punto2, d: Punto2, f: &mut impl FnMut(Q64)) {
    match *cand {
        Figura::Linea { a, b } => {
            let v = b - a;
            let den = v.cruz_ancho(&d);
            // Paralelas (|v × d| ≤ 10⁻¹² mm²): no se cortan.
            if den.magnitud() > mm2(1, 1_000_000_000_000).magnitud() {
                f(cociente((o - a).cruz_ancho(&d), den));
            }
        }
        Figura::Arco { c, r, .. } => {
            let l2 = d2(d);
            if l2 <= Ancho::CERO {
                return;
            }
            let s = cociente(punto_ancho(c - o, d), l2);
            let pie = o + Punto2::new(d.x.mul(s), d.y.mul(s));
            let h2 = cuad(r) - d2(pie - c);
            if h2 < Ancho::CERO {
                return;
            }
            let k = raiz(h2) / raiz(l2);
            let dk = Punto2::new(d.x.mul(k), d.y.mul(k));
            for p in [pie + dk, pie - dk] {
                if let Some(t) = t_de(cand, p) {
                    f(t);
                }
            }
        }
    }
}

/// Puntos del candidato a distancia `r2` de `c2`.
fn con_circulo(cand: &Figura, c2: Punto2, r2: Q64, f: &mut impl FnMut(Q64)) {
    match *cand {
        Figura::Linea { a, b } => {
            let v = b - a;
            let l2 = d2(v);
            if l2 <= Ancho::CERO {
                return;
            }
            let t0 = cociente(punto_ancho(c2 - a, v), l2);
            let h2 = cuad(r2) - d2(Punto2::new(a.x + v.x.mul(t0), a.y + v.y.mul(t0)) - c2);
            if h2 >= Ancho::CERO {
                let k = raiz(h2) / raiz(l2);
                f(t0 - k);
                f(t0 + k);
            }
        }
        Figura::Arco { c, r, .. } => {
            let v = c2 - c;
            let dv2 = d2(v);
            // Centros a menos de 10⁻⁶ mm: concéntricos.
            if dv2 <= mm2(1, 1_000_000_000_000) {
                return;
            }
            let d = raiz(dv2);
            // x = (d² + r² − r2²) / 2d
            let x = Q64((dv2 + cuad(r) - cuad(r2)).dividir(2 * d.0).unwrap_or(0));
            let h2 = cuad(r) - cuad(x);
            if h2 < Ancho::CERO {
                return;
            }
            let u = Punto2::new(v.x / d, v.y / d);
            let pie = c + Punto2::new(u.x.mul(x), u.y.mul(x));
            let hh = raiz(h2);
            let h = Punto2::new(-u.y.mul(hh), u.x.mul(hh));
            for p in [pie + h, pie - h] {
                if let Some(t) = t_de(cand, p) {
                    f(t);
                }
            }
        }
    }
}

/// Veces que se puede partir al medio lo que no entra en una tabla.
const DIVISIONES: u32 = 24;

/// Lo que quedó de un candidato.
#[derive(Copy, Clone, Default)]
struct Validos {
    trozos: u32,
    al_inicio: bool,
    al_final: bool,
}

/// Emite lo válido de un candidato (partiéndolo si tiene más cortes que lugar).
fn partes_validas(cand: &Figura, bordes: &Bordes, radio: Q64, poner: &mut dyn FnMut(Figura), divisiones: u32) -> Result<Validos, Falla> {
    match partes_de_una(cand, bordes, radio, poner) {
        Err(Falla::Lleno) if divisiones > 0 => {
            let a = partes_validas(&parte(cand, Q64::CERO, Q64::MEDIO), bordes, radio, poner, divisiones - 1)?;
            let b = partes_validas(&parte(cand, Q64::MEDIO, Q64::UNO), bordes, radio, poner, divisiones - 1)?;
            let seguido = (a.al_final && b.al_inicio) as u32;
            Ok(Validos { trozos: a.trozos + b.trozos - seguido, al_inicio: a.al_inicio, al_final: b.al_final })
        }
        otro => otro,
    }
}

#[inline(never)]
fn partes_de_una(cand: &Figura, bordes: &Bordes, radio: Q64, poner: &mut dyn FnMut(Figura)) -> Result<Validos, Falla> {
    let largo_cand = largo(cand);
    let zona = caja(cand);
    let mut cortes = Cortes { t: [Q64::CERO; MAX_CORTES], n: 0, lleno: false };
    let mut cercanas = [VACIA; 64];
    let mut nc = 0usize;
    bordes.cada_cerca(zona, radio + EPS, &mut |f| {
        let o = *f;
        if !cerca_de(&o, zona, radio + EPS) {
            return true;
        }
        if nc < cercanas.len() {
            cercanas[nc] = o;
        }
        nc += 1;
        // Solo los puntos donde la distancia a esa figura es justo el radio.
        let mut probar = |t: Q64| {
            if t > Q64::CERO && t < Q64::UNO {
                let d = raiz(distancia2(&o, en(cand, t)));
                if (d - radio).abs() < q(1, 10_000) {
                    cortes.poner(t);
                }
            }
        };
        let (ini, fin) = (en(&o, Q64::CERO), en(&o, Q64::UNO));
        match o {
            Figura::Linea { a, b } => {
                let v = b - a;
                let l = v.longitud();
                if l > Q64::CERO {
                    let n = escalar_por(v.izquierda(), radio, l);
                    con_recta(cand, a + n, v, &mut probar);
                    con_recta(cand, a - n, v, &mut probar);
                }
            }
            Figura::Arco { c, r, .. } => {
                con_circulo(cand, c, r + radio, &mut probar);
                if r != radio {
                    con_circulo(cand, c, (r - radio).abs(), &mut probar);
                }
            }
        }
        con_circulo(cand, ini, radio, &mut probar);
        con_circulo(cand, fin, radio, &mut probar);
        !cortes.lleno
    });
    if cortes.lleno {
        return Err(Falla::Lleno);
    }
    let min2 = cuad((radio - EPS).max(Q64::CERO));
    let vale = |t: Q64| {
        let p = en(cand, t);
        if nc <= cercanas.len() {
            cercanas[..nc].iter().all(|o| distancia2(o, p) >= min2)
        } else {
            bordes.cada_cerca([p.x, p.y, p.x, p.y], radio + EPS, &mut |f| !cerca_de(f, [p.x, p.y, p.x, p.y], radio) || distancia2(f, p) >= min2)
        }
    };
    let casi_nada = q(1, 1_000_000);
    let mut v = Validos::default();
    let mut desde: Option<Q64> = None;
    let mut t0 = Q64::CERO;
    for k in 0..=cortes.n {
        let t1 = if k == cortes.n { Q64::UNO } else { cortes.t[k] };
        if (t1 - t0).mul(largo_cand) > casi_nada {
            if vale((t0 + t1).mul(Q64::MEDIO)) {
                desde.get_or_insert(t0);
                v.al_inicio |= t0.mul(largo_cand) <= casi_nada;
            } else if let Some(d) = desde.take() {
                poner(parte(cand, d, t0));
                v.trozos += 1;
            }
        }
        t0 = t1;
    }
    if let Some(d) = desde {
        poner(parte(cand, d, Q64::UNO));
        v.trozos += 1;
        v.al_final = true;
    }
    Ok(v)
}

/// La figura corrida `d` a la izquierda (`None` si el arco desaparece).
fn corrida(o: &Figura, d: Q64) -> Option<Figura> {
    let casi_nada = q(1, 1_000_000);
    match *o {
        Figura::Linea { a, b } => {
            let l = (b - a).longitud();
            if l < casi_nada {
                return None;
            }
            let m = escalar_por((b - a).izquierda(), d, l);
            Some(Figura::Linea { a: a + m, b: b + m })
        }
        // En un arco antihorario la izquierda es hacia el centro.
        Figura::Arco { c, r, ang, barrido } => {
            let r2 = if barrido < Q64::CERO { r + d } else { r - d };
            (r2 > casi_nada).then_some(Figura::Arco { c, r: r2, ang, barrido })
        }
    }
}

/// Giro de `t1` a `t2`.
fn giro_entre(t1: Punto2, t2: Punto2, d: Q64) -> Q64 {
    let (cruz, punto) = (t1.cruz_ancho(&t2), punto_ancho(t1, t2));
    // El seno del giro: cruz / (|t1|·|t2|).
    let seno = cociente(cruz, Ancho::mul(t1.longitud().0, t2.longitud().0));
    // Vuelta atrás (antiparalelas, |seno| ≤ 10⁻⁷): media vuelta hacia el lado de la compensación.
    if punto < Ancho::CERO && seno.abs() <= Q64::de_fraccion(1, 10_000_000) {
        return if d > Q64::CERO { -Q64::PI } else { Q64::PI };
    }
    Q64::atan2_ancho(cruz, punto)
}

/// Donde `cand` se cruza con el corrido de su vecina, lo más cerca de su punta
/// `punta` (0 o 1). Más allá está a menos de un radio de esa vecina.
fn cruce_vecino(cand: &Figura, vecino: &Figura, punta: Q64) -> Option<Q64> {
    let mut mejor: Option<Q64> = None;
    // A menos de 10⁻⁵ mm de la vecina.
    let tol2 = cuad(q(1, 100_000));
    let mut ver = |t: Q64| {
        if t >= Q64(-4 << 32) && t <= Q64::UNO + Q64(4 << 32) && distancia2(vecino, en(cand, t)) < tol2 && mejor.is_none_or(|m| (t - punta).abs() < (m - punta).abs()) {
            mejor = Some(t.clamp(Q64::CERO, Q64::UNO));
        }
    };
    match *vecino {
        Figura::Linea { a, b } => con_recta(cand, a, b - a, &mut ver),
        Figura::Arco { c, r, .. } => con_circulo(cand, c, r, &mut ver),
    }
    mejor
}

/// Compensa un contorno cerrado `d` a la izquierda (d < 0: derecha) dejando
/// solo lo que no muerde ningún borde. Entrega los trozos en el orden del
/// contorno y devuelve cuántas figuras quedaron sin alcanzar.
/// En las esquinas que abren (las de afuera del camino), `esquinas` dice si la
/// fresa da la vuelta con un arco o sigue derecho hasta que las dos rectas se
/// cruzan (esquina viva).
pub fn compensar(contorno: &[Elemento], bordes: &Bordes, d: Q64, esquinas: Esquinas, poner: &mut impl FnMut(Figura)) -> Result<u32, Falla> {
    let (n, radio) = (contorno.len(), d.abs());
    let casi_nada = q(1, 1_000_000);
    let mut sin_alcanzar = 0;
    let figura = |k: usize| contorno[k].figura;
    // La vecina con largo, hacia adelante o hacia atrás.
    let vecina = |i: usize, salto: usize| {
        let mut j = (i + salto) % n;
        while j != i && largo(&figura(j)) < casi_nada {
            j = (j + salto) % n;
        }
        j
    };
    for i in 0..n {
        let o = figura(i);
        let largo_o = largo(&o);
        if largo_o < casi_nada {
            continue;
        }
        let j = vecina(i, 1);
        // Un círculo entero: las tangentes de las puntas son la misma (a menos de 3·10⁻⁵ mm).
        let circulo = j == i && d2(tangente(&o, Q64::CERO) - tangente(&o, Q64::UNO)) < mm2(1, 1_000_000_000);
        let giro = if circulo { Q64::CERO } else { giro_entre(tangente(&o, Q64::UNO), tangente(&figura(j), Q64::CERO), d) };
        let mut trozos = 0;
        if let Some(cand) = corrida(&o, d) {
            // En un rincón las dos figuras se cortan donde se cruzan (si no, con
            // la tolerancia quedarían pisadas y el camino iría y volvería).
            let (mut desde, mut hasta) = (Q64::CERO, Q64::UNO);
            if !circulo && j != i {
                let h = vecina(i, n - 1);
                let previa = figura(h);
                if mismo_signo(giro_entre(tangente(&previa, Q64::UNO), tangente(&o, Q64::CERO), d), d) {
                    if let Some(t) = corrida(&previa, d).and_then(|v| cruce_vecino(&cand, &v, Q64::CERO)) {
                        desde = t;
                    }
                }
                if mismo_signo(giro, d) {
                    if let Some(t) = corrida(&figura(j), d).and_then(|v| cruce_vecino(&cand, &v, Q64::UNO)) {
                        hasta = t;
                    }
                }
            }
            trozos = if desde < hasta {
                partes_validas(&parte(&cand, desde, hasta), bordes, radio, poner, DIVISIONES)?.trozos
            } else {
                // La tapan las dos vecinas: solo importa si quedó material.
                partes_validas(&cand, bordes, radio, &mut |_| {}, DIVISIONES)?.trozos.min(1)
            };
        }
        // Un trozo: normal (los rincones se recortan solos). Ninguno o varios: quedó material.
        if trozos != 1 && largo_o > q(1, 100) {
            sin_alcanzar += 1;
        }
        // El redondeo de la esquina con la figura siguiente (si abre hacia ese lado).
        if giro.abs() > q(1, 1_000_000) && mismo_signo(giro, -d) {
            let lado = |t: Punto2| if d > Q64::CERO { t.izquierda() } else { -t.izquierda() };
            let normal = lado(tangente(&o, Q64::UNO));
            if esquinas.redondea(giro) {
                let esquina = Figura::Arco { c: en(&o, Q64::UNO), r: radio, ang: normal.angulo(), barrido: giro };
                partes_validas(&esquina, bordes, radio, poner, DIVISIONES)?;
            } else {
                // Viva: las dos rectas tangentes siguen hasta cruzarse, a r / cos(giro/2) de la esquina.
                let (n1, n2) = (normal.normalizar(), lado(tangente(&figura(j), Q64::CERO)).normalizar());
                let (c1, c2) = (en(&o, Q64::UNO), en(&figura(j), Q64::CERO));
                let punta = c1 + (n1 + n2).escalar(radio / (Q64::UNO + n1.punto(&n2)));
                for tramo in [Figura::Linea { a: c1 + n1.escalar(radio), b: punta }, Figura::Linea { a: punta, b: c2 + n2.escalar(radio) }] {
                    partes_validas(&tramo, bordes, radio, poner, DIVISIONES)?;
                }
            }
        }
    }
    Ok(sin_alcanzar)
}

/// El giro de las filas del zigzag. Las cuentas de la fila se hacen en el marco
/// girado (allí la fila es y = cte) y sus extremos vuelven al dibujo: el dibujo no
/// se toca. Sin giro los puntos pasan tal cual (el zigzag de siempre, bit a bit), y
/// los giros de 90°, 180° y 270° son exactos.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Giro {
    cos: Q64,
    sin: Q64,
}

impl Giro {
    pub const NINGUNO: Giro = Giro { cos: Q64::UNO, sin: Q64::CERO };

    /// El giro de `grados` (hacia la izquierda, desde +X). Seno y coseno se sacan una vez.
    pub fn de_grados(grados: Q64) -> Giro {
        let vuelta = Q64::de_entero(360);
        let g = grados - vuelta.mul(Q64::de_entero((grados / vuelta).piso()));
        let cuarto = Q64::de_entero(90);
        let (sin, cos) = if g == Q64::CERO {
            (Q64::CERO, Q64::UNO)
        } else if g == cuarto {
            (Q64::UNO, Q64::CERO)
        } else if g == cuarto + cuarto {
            (Q64::CERO, -Q64::UNO)
        } else if g == cuarto + cuarto + cuarto {
            (-Q64::UNO, Q64::CERO)
        } else {
            (g.mul(Q64::PI) / Q64::de_entero(180)).sin_cos()
        };
        Giro { cos, sin }
    }

    fn hay(self) -> bool {
        self != Giro::NINGUNO
    }

    /// Del dibujo al marco girado.
    pub fn al_marco(self, p: Punto2) -> Punto2 {
        if !self.hay() {
            return p;
        }
        Punto2::new(self.cos.mul(p.x) + self.sin.mul(p.y), self.cos.mul(p.y) - self.sin.mul(p.x))
    }

    /// Del marco girado al dibujo.
    pub fn al_dibujo(self, p: Punto2) -> Punto2 {
        if !self.hay() {
            return p;
        }
        Punto2::new(self.cos.mul(p.x) - self.sin.mul(p.y), self.sin.mul(p.x) + self.cos.mul(p.y))
    }

    /// El alto (mínimo y máximo de y en el marco) de una caja del dibujo.
    fn alto(self, m: [Q64; 4]) -> (Q64, Q64) {
        if !self.hay() {
            return (m[1], m[3]);
        }
        let (mut lo, mut hi) = (Q64::MAX, Q64::MIN);
        for (x, y) in [(m[0], m[1]), (m[2], m[1]), (m[2], m[3]), (m[0], m[3])] {
            let v = self.al_marco(Punto2::new(x, y)).y;
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (lo, hi)
    }
}

/// Tramos de la fila `y` por donde puede ir el centro de la fresa: dentro de
/// la región (par-impar) y a un radio o más de sus bordes, entre `x.0` y `x.1`,
/// en el sentido de la pasada. Si son más de los que entran, va por mitades.
/// La fila es la del marco girado por `giro` (y, x y los tramos, en ese marco).
pub fn fila(bordes: &Bordes, giro: Giro, y: Q64, radio: Q64, x: (Q64, Q64), adelante: bool, poner: &mut dyn FnMut(Q64, Q64)) -> Result<(), Falla> {
    fila_en(bordes, giro, y, radio, x, adelante, poner, DIVISIONES)
}

#[allow(clippy::too_many_arguments)]
fn fila_en(bordes: &Bordes, giro: Giro, y: Q64, radio: Q64, x: (Q64, Q64), adelante: bool, poner: &mut dyn FnMut(Q64, Q64), divisiones: u32) -> Result<(), Falla> {
    match fila_de_una(bordes, giro, y, radio, x, adelante, poner) {
        Err(Falla::Lleno) if divisiones > 0 => {
            let m = (x.0 + x.1).mul(Q64::MEDIO);
            let (a, b) = if adelante { ((x.0, m), (m, x.1)) } else { ((m, x.1), (x.0, m)) };
            fila_en(bordes, giro, y, radio, a, adelante, poner, divisiones - 1)?;
            fila_en(bordes, giro, y, radio, b, adelante, poner, divisiones - 1)
        }
        otro => otro,
    }
}

/// La X donde la recta de `p` a `q` cruza la altura `y`.
fn x_en(p: Punto2, q: Punto2, y: Q64) -> Q64 {
    p.x + (q.x - p.x).mul_div(y - p.y, q.y - p.y)
}

#[inline(never)]
fn fila_de_una(bordes: &Bordes, giro: Giro, y: Q64, radio: Q64, (desde, hasta): (Q64, Q64), adelante: bool, poner: &mut dyn FnMut(Q64, Q64)) -> Result<(), Falla> {
    let mut libres = [(Q64::CERO, Q64::CERO); MAX_INTERVALOS];
    // Los cruces a la izquierda de la ventana solo cambian el par-impar.
    let mut adentro = false;
    // La zona del dibujo que toca la fila: girada, la recta entera para el par-impar
    // (cruza todo) y la caja del tramo de la ventana para el radio.
    let (banda, ventana) = if giro.hay() {
        let (p, q) = (giro.al_dibujo(Punto2::new(desde, y)), giro.al_dibujo(Punto2::new(hasta, y)));
        ([Q64::MIN, Q64::MIN, Q64::MAX, Q64::MAX], [p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y)])
    } else {
        let b = [Q64::MIN, y, Q64::MAX, y];
        (b, b)
    };
    let mut xs = [Q64::CERO; 2 * MAX_INTERVALOS];
    let mut n = 0usize;
    let mut lleno = false;
    bordes.cada_cerca(banda, FLECHA, &mut |f| {
        let (bajo, alto) = giro.alto(caja(f));
        if bajo - FLECHA > y || alto + FLECHA < y {
            return true;
        }
        cuerdas(f, &mut |a, b| {
            let (a, b) = (giro.al_marco(a), giro.al_marco(b));
            if (a.y > y) != (b.y > y) {
                let x = x_en(a, b, y);
                if x < desde {
                    adentro = !adentro;
                    return;
                }
                if x >= hasta {
                    return;
                }
                if n == xs.len() {
                    lleno = true;
                    return;
                }
                let mut i = n;
                while i > 0 && xs[i - 1] > x {
                    xs[i] = xs[i - 1];
                    i -= 1;
                }
                xs[i] = x;
                n += 1;
            }
        });
        !lleno
    });
    if lleno {
        return Err(Falla::Lleno);
    }
    let mut nl = 0usize;
    let mut abre = desde;
    for k in 0..=n {
        let x = if k == n { hasta } else { xs[k] };
        if adentro && x > abre {
            if nl == MAX_INTERVALOS {
                return Err(Falla::Lleno);
            }
            libres[nl] = (abre, x);
            nl += 1;
        }
        abre = x;
        adentro = !adentro;
    }
    let r2 = cuad(radio);
    bordes.cada_cerca(ventana, radio, &mut |f| {
        let (bajo, alto) = giro.alto(caja(f));
        if bajo - radio > y || alto + radio < y {
            return true;
        }
        cuerdas(f, &mut |a, b| {
            let (a, b) = (giro.al_marco(a), giro.al_marco(b));
            // Donde la recta y = cte pasa a menos de un radio de la cuerda.
            let (mut lo, mut hi) = (Q64::MAX, Q64::MIN);
            for p in [a, b] {
                let dy2 = cuad(y - p.y);
                if dy2 < r2 {
                    let h = raiz(r2 - dy2);
                    lo = lo.min(p.x - h);
                    hi = hi.max(p.x + h);
                }
            }
            let v = b - a;
            let l = v.longitud();
            if l > Q64::CERO {
                let m = escalar_por(v.izquierda(), radio, l);
                let esquinas = [a + m, b + m, b - m, a - m];
                for i in 0..4 {
                    let (p, q) = (esquinas[i], esquinas[(i + 1) % 4]);
                    if (p.y > y) != (q.y > y) {
                        let x = x_en(p, q, y);
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
            }
            if lo >= hi {
                return;
            }
            let mut i = 0;
            while i < nl {
                let (x0, x1) = libres[i];
                if x1 <= lo || x0 >= hi {
                    i += 1;
                } else if x0 < lo && x1 > hi {
                    if nl == MAX_INTERVALOS {
                        lleno = true;
                        return;
                    }
                    libres.copy_within(i + 1..nl, i + 2);
                    libres[i] = (x0, lo);
                    libres[i + 1] = (hi, x1);
                    nl += 1;
                    i += 2;
                } else if x0 < lo {
                    libres[i].1 = lo;
                    i += 1;
                } else if x1 > hi {
                    libres[i].0 = hi;
                    i += 1;
                } else {
                    libres.copy_within(i + 1..nl, i);
                    nl -= 1;
                }
            }
        });
        !lleno
    });
    if lleno {
        return Err(Falla::Lleno);
    }
    for k in 0..nl {
        let (a, b) = if adelante { libres[k] } else { let (a, b) = libres[nl - 1 - k]; (b, a) };
        poner(a, b);
    }
    Ok(())
}

/// Las esquinas de afuera de un contorno compensado (donde el camino abre).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Esquinas {
    /// La fresa da la vuelta con un arco en todas (de fábrica).
    Todas,
    /// Solo en las agudas (las de 135° o menos: giran 45° o más); las otras, vivas.
    Agudas,
    /// Vivas: las rectas siguen hasta cruzarse. Las que giran más de 150° van con
    /// arco igual (la punta se iría a casi 4 radios de la esquina).
    Ninguna,
}

pub const ESQUINAS: [Esquinas; 3] = [Esquinas::Todas, Esquinas::Agudas, Esquinas::Ninguna];

impl Esquinas {
    pub const fn nombre(self) -> &'static str {
        match self {
            Esquinas::Todas => "Redondear todas",
            Esquinas::Agudas => "Redondear las agudas",
            Esquinas::Ninguna => "Vivas (sin redondear)",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            Esquinas::Todas => "todas",
            Esquinas::Agudas => "agudas",
            Esquinas::Ninguna => "ninguna",
        }
    }
    /// ¿Va con arco la esquina que gira `giro` (radianes)?
    pub fn redondea(self, giro: Q64) -> bool {
        match self {
            Esquinas::Todas => true,
            Esquinas::Agudas => giro.abs() >= Q64::PI_4,
            Esquinas::Ninguna => giro.abs() > Q64::PI.mul(Q64::de_fraccion(5, 6)),
        }
    }
}
