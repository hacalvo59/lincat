//! Hasta dónde llega una plaquita. Yendo hacia el plato, la plaquita tiene dos filos: el de
//! adelante y el de atrás. Si el perfil **baja** más empinado que el filo de atrás (la pared de
//! una garganta que mira al plato, un escalón para abajo), el filo de atrás se comería la pieza;
//! si **sube** más empinado que el de adelante, se la comería el de adelante.
//!
//! El alcance es el perfil que la plaquita sí puede seguir: donde el perfil se pone más empinado
//! que lo que el filo deja, sigue en recta a ese ángulo (la sombra del filo) hasta volver a tocar
//! la pieza. Lo que queda entre la sombra y la pieza es una **zona** para otra herramienta (la
//! cuchilla, que tiene sus dos costados derechos).
//!
//! Los ángulos llevan una holgura ([`HOLGURA`]): el filo no pasa rozando la pieza.

use super::perfil::{ErrorPerfil, PerfilPieza, MAX_TRAMOS};
use dibujo::contorno::Figura;
use motor::q64::{Punto2, Q64};

/// Lo que el filo queda apartado de la pieza (grados).
pub const HOLGURA: Q64 = Q64::de_entero(2);
/// Zonas que la plaquita no alcanza, como mucho.
pub const MAX_ZONAS: usize = 16;

const NADA: Q64 = Q64::de_fraccion(1, 1_000_000_000);
const TOL: Q64 = Q64::de_fraccion(1, 1_000_000);

/// Lo que la plaquita puede seguir y las zonas que le quedan a otra herramienta (cada una de
/// la z más alta a la más baja).
#[derive(Debug, Clone, Copy)]
pub struct Alcance {
    pub perfil: PerfilPieza,
    zonas: [(Q64, Q64); MAX_ZONAS],
    n: usize,
}

impl Alcance {
    pub fn zonas(&self) -> &[(Q64, Q64)] {
        &self.zonas[..self.n]
    }

    /// Suma la zona de `alto` a `bajo`, juntándola con las que se tocan.
    fn poner(&mut self, alto: Q64, bajo: Q64) -> Result<(), ErrorAlcance> {
        let (mut alto, mut bajo) = (alto.max(bajo), alto.min(bajo));
        if alto - bajo <= TOL {
            return Ok(());
        }
        let mut k = 0;
        while k < self.n {
            let (a, b) = self.zonas[k];
            if a >= bajo - TOL && b <= alto + TOL {
                alto = alto.max(a);
                bajo = bajo.min(b);
                self.zonas[k] = self.zonas[self.n - 1];
                self.n -= 1;
            } else {
                k += 1;
            }
        }
        if self.n == MAX_ZONAS {
            return Err(ErrorAlcance::Zonas);
        }
        // En orden, del frente al plato.
        let mut i = self.n;
        while i > 0 && self.zonas[i - 1].0 < alto {
            self.zonas[i] = self.zonas[i - 1];
            i -= 1;
        }
        self.zonas[i] = (alto, bajo);
        self.n += 1;
        Ok(())
    }
}

/// Qué impidió calcular el alcance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorAlcance {
    Perfil(ErrorPerfil),
    /// Más de [`MAX_ZONAS`] zonas.
    Zonas,
    /// Los ángulos no dejan bajar ni subir nada.
    Angulos,
}

impl ErrorAlcance {
    pub const fn mensaje(self) -> &'static str {
        match self {
            ErrorAlcance::Perfil(e) => e.mensaje(),
            ErrorAlcance::Zonas => "el perfil tiene más de 16 zonas que la plaquita no alcanza",
            ErrorAlcance::Angulos => "los ángulos de la plaquita no le dejan seguir el perfil",
        }
    }
}

impl From<ErrorPerfil> for ErrorAlcance {
    fn from(e: ErrorPerfil) -> Self {
        ErrorAlcance::Perfil(e)
    }
}

fn grados(g: Q64) -> Q64 {
    g.mul_div(Q64::PI, Q64::de_entero(180))
}

/// El alcance de una plaquita que baja a lo más `bajada` grados y sube a lo más `subida`
/// grados yendo hacia el plato (los dos ya con la holgura: el ángulo del filo menos
/// [`HOLGURA`]). Con 90 o más, sube o baja a escuadra.
pub fn alcance(p: &PerfilPieza, bajada: Q64, subida: Q64) -> Result<Alcance, ErrorAlcance> {
    p.validar()?;
    if bajada <= Q64::CERO || subida <= Q64::CERO {
        return Err(ErrorAlcance::Angulos);
    }
    let mut a = Alcance { perfil: *p, zonas: [(Q64::CERO, Q64::CERO); MAX_ZONAS], n: 0 };
    let noventa = Q64::de_entero(90);
    // Lo que sube: al revés es lo que baja.
    if subida < noventa {
        let s = p.inicio().x + p.fin().x;
        let mut zonas = [(Q64::CERO, Q64::CERO); MAX_ZONAS];
        let mut n = 0;
        let inv = sombra(&p.invertido()?, grados(subida), &mut |alto, bajo| {
            if n == MAX_ZONAS {
                return Err(ErrorAlcance::Zonas);
            }
            zonas[n] = (s - bajo, s - alto);
            n += 1;
            Ok(())
        })?;
        a.perfil = inv.invertido()?;
        for (alto, bajo) in zonas[..n].iter() {
            a.poner(*alto, *bajo)?;
        }
    }
    if bajada < noventa {
        let mut zonas = [(Q64::CERO, Q64::CERO); MAX_ZONAS];
        let mut n = 0;
        a.perfil = sombra(&a.perfil, grados(bajada), &mut |alto, bajo| {
            if n == MAX_ZONAS {
                return Err(ErrorAlcance::Zonas);
            }
            zonas[n] = (alto, bajo);
            n += 1;
            Ok(())
        })?;
        for (alto, bajo) in zonas[..n].iter() {
            a.poner(*alto, *bajo)?;
        }
    }
    Ok(a)
}

/// ¿Yendo por `t` baja más empinado que el ángulo de coseno `cb` y seno `sb`?
fn empinada(t: Punto2, cb: Q64, sb: Q64) -> bool {
    t.y < -NADA && (-t.y).mul(cb) > (-t.x).max(Q64::CERO).mul(sb) + NADA
}

/// Por dónde va un arco en el ángulo `th` (antihorario si `barrido` es positivo).
fn tangente(th: Q64, barrido: Q64) -> Punto2 {
    let (s, c) = th.sin_cos();
    if barrido > Q64::CERO {
        Punto2::new(-s, c)
    } else {
        Punto2::new(s, -c)
    }
}

/// El primer punto del tramo, de `desde` a `hasta`, donde baja más empinado que el ángulo.
fn primer_empinado(desde: Punto2, hasta: Punto2, f: &Figura, beta: Q64) -> Option<Punto2> {
    let (sb, cb) = beta.sin_cos();
    match *f {
        Figura::Linea { .. } => empinada(hasta - desde, cb, sb).then_some(desde),
        Figura::Arco { c, r, barrido, .. } => {
            let (t0, t1) = ((desde - c).angulo(), (hasta - c).angulo());
            if empinada(tangente(t0, barrido), cb, sb) {
                return Some(desde);
            }
            if !empinada(tangente(t1, barrido), cb, sb) {
                return None;
            }
            // Donde la tangente apunta justo al ángulo (hacia el plato y abajo).
            let th = if barrido > Q64::CERO { Q64::PI_2 + beta } else { Q64::PI + Q64::PI_2 + beta };
            Some(c.polar(r, th))
        }
    }
}

/// ¿El ángulo `th` está en el arco que arranca en `ang` con `barrido` (puntas incluidas)?
fn en_arco(ang: Q64, barrido: Q64, th: Q64) -> bool {
    let mut d = if barrido >= Q64::CERO { th - ang } else { ang - th };
    while d < Q64::CERO {
        d += Q64::TAU;
    }
    while d > Q64::TAU {
        d -= Q64::TAU;
    }
    let tol = Q64::de_fraccion(1, 1_000_000);
    d <= barrido.abs() + tol || d >= Q64::TAU - tol
}

/// Dónde la recta que sale de `s` hacia `e` toca el tramo (lo primero, más allá de `s`).
fn cruce(s: Punto2, e: Punto2, desde: Punto2, hasta: Punto2, f: &Figura) -> Option<Punto2> {
    let lejos = Q64::de_fraccion(1, 1_000_000);
    match *f {
        Figura::Linea { .. } => {
            let d = hasta - desde;
            let den = e.cruz(&d);
            if den.abs() <= NADA {
                return None;
            }
            let q = desde - s;
            let t = q.cruz(&e) / den;
            let k = q.cruz(&d) / den;
            (k > lejos && t >= -TOL && t <= Q64::UNO + TOL).then(|| s + e.escalar(k))
        }
        Figura::Arco { c, r, ang, barrido } => {
            let q = s - c;
            let b = e.punto(&q);
            let disc = b * b - (q.punto(&q) - r * r);
            if disc < Q64::CERO {
                return None;
            }
            let raiz = disc.raiz();
            for k in [-b - raiz, -b + raiz] {
                if k > lejos {
                    let x = s + e.escalar(k);
                    if en_arco(ang, barrido, (x - c).angulo()) && x.x <= desde.x + TOL && x.x >= hasta.x - TOL {
                        return Some(x);
                    }
                }
            }
            None
        }
    }
}

/// El perfil con la sombra del filo de atrás donde baja más que `beta` (radianes). Cada zona
/// que queda debajo se pasa a `zona(alto, bajo)`.
fn sombra(p: &PerfilPieza, beta: Q64, zona: &mut dyn FnMut(Q64, Q64) -> Result<(), ErrorAlcance>) -> Result<PerfilPieza, ErrorAlcance> {
    let mut t = [(Punto2::ORIGEN, Punto2::ORIGEN, Figura::Linea { a: Punto2::ORIGEN, b: Punto2::ORIGEN }); MAX_TRAMOS];
    let mut n = 0;
    for (a, b, f) in p.con_puntas() {
        t[n] = (a, b, *f);
        n += 1;
    }
    let (sb, cb) = beta.sin_cos();
    let e = Punto2::new(-cb, -sb);
    let mut out = PerfilPieza::desde(p.inicio());
    let (mut i, mut cur) = (0, p.inicio());
    while i < n {
        let (_, b, f) = t[i];
        let Some(s) = primer_empinado(cur, b, &f, beta) else {
            out.seguir(&f, b)?;
            cur = b;
            i += 1;
            continue;
        };
        out.seguir(&f, s)?;
        // La sombra: en recta hasta volver a tocar la pieza (en este tramo o en los que siguen).
        let hallado = (i..n).find_map(|j| {
            let (a, b, f) = t[j];
            cruce(s, e, if j == i { s } else { a }, b, &f).map(|x| (j, x))
        });
        match hallado {
            Some((j, x)) => {
                out.seguir(&Figura::Linea { a: s, b: x }, x)?;
                zona(s.x, x.x)?;
                (i, cur) = (j, x);
            }
            None => {
                // No vuelve a tocar: la sombra llega hasta el final de la pieza.
                let fin = p.fin();
                let r = (s.y - (s.x - fin.x).mul_div(sb, cb)).max(fin.y);
                out.seguir(&Figura::Linea { a: s, b: fin }, Punto2::new(fin.x, r))?;
                zona(s.x, fin.x)?;
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() < Q64::de_fraccion(1, 10_000)
    }

    /// Un eje con escalón para arriba, un escalón para abajo y una garganta de media vuelta.
    fn eje() -> PerfilPieza {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(10)).unwrap();
        p.recta(q(-10), q(10)).unwrap();
        p.recta(q(-10), q(15)).unwrap(); // sube: la plaquita llega
        p.recta(q(-20), q(15)).unwrap();
        p.recta(q(-20), q(12)).unwrap(); // baja a escuadra: no llega
        p.recta(q(-30), q(12)).unwrap();
        p.arco(q(-40), q(12), q(5), false).unwrap(); // la garganta
        p.recta(q(-50), q(12)).unwrap();
        p
    }

    #[test]
    fn la_sombra_del_filo_de_atras() {
        let a = alcance(&eje(), q(30), q(91)).unwrap();
        let z = a.zonas();
        assert_eq!(z.len(), 2, "{z:?}");
        // El escalón para abajo: de -20 baja a 30° hasta tocar el Ø24 en 15 − 3·cot… a 3/tan 30.
        let t30 = Q64::de_entero(3).raiz() / q(3);
        assert!(cerca(z[0].0, q(-20)) && cerca(z[0].1, q(-20) - q(3).mul_div(Q64::UNO, t30)), "{z:?}");
        // La garganta: la sombra sale del borde (-30, 12) y vuelve a la garganta del otro lado.
        assert!(cerca(z[1].0, q(-30)), "{z:?}");
        assert!(z[1].1 < q(-35) && z[1].1 > q(-40), "{z:?}");
        // El perfil que sigue la plaquita nunca queda por debajo de la pieza, y en las zonas, arriba.
        let pieza = eje();
        for k in 0..=500 {
            let zz = -Q64::de_fraccion(k, 10);
            let (ra, rp) = (a.perfil.radio_en(zz).unwrap(), pieza.radio_en(zz).unwrap());
            assert!(ra >= rp - Q64::de_fraccion(1, 10_000), "z {zz:?}");
        }
        assert!(a.perfil.radio_en(q(-21)).unwrap() > q(12) + Q64::MEDIO);
        assert_eq!(a.perfil.fin(), pieza.fin());
    }

    #[test]
    fn la_que_no_llega_a_escuadra_ni_para_arriba() {
        // Una plaquita neutra (sube y baja 50°): el escalón para arriba también le queda.
        let a = alcance(&eje(), q(50), q(50)).unwrap();
        // El escalón que sube, el que baja y la garganta de los dos lados (no se tocan).
        assert_eq!(a.zonas().len(), 4, "{:?}", a.zonas());
        assert!(cerca(a.zonas()[0].1, q(-10)), "el escalón que sube, hasta su pie: {:?}", a.zonas());
        // Sin escalones ni gargantas no queda nada.
        let mut liso = PerfilPieza::nuevo(q(0));
        liso.recta(q(0), q(10)).unwrap();
        liso.recta(q(-30), q(10)).unwrap();
        assert!(alcance(&liso, q(30), q(91)).unwrap().zonas().is_empty());
        assert_eq!(alcance(&liso, Q64::CERO, q(91)).unwrap_err(), ErrorAlcance::Angulos);
        // La sombra que no vuelve a tocar llega hasta el final de la pieza.
        let mut cae = PerfilPieza::nuevo(q(0));
        cae.recta(q(0), q(10)).unwrap();
        cae.recta(q(-10), q(10)).unwrap();
        cae.recta(q(-10), q(5)).unwrap();
        cae.recta(q(-12), q(5)).unwrap();
        let a = alcance(&cae, q(30), q(91)).unwrap();
        assert_eq!(a.zonas(), &[(q(-10), q(-12))]);
        assert_eq!(a.perfil.fin().x, q(-12));
    }
}
