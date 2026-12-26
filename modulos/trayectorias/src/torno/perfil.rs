//! El perfil de la pieza de torno: su media silueta, girada sobre el eje. Es la misma idea que
//! el perfil de una herramienta, pero en las medidas del torno:
//!
//! - **z** va por el eje: `z = 0` es la cara del frente ya refrentada y la pieza crece hacia el
//!   plato (z negativa);
//! - **r** es el radio (en el programa se escribe el diámetro, `X = 2·r`).
//!
//! El perfil arranca en la cara del frente, a un radio (cero si la cara llega al eje, o el
//! comienzo de un chaflán), y sigue tramo por tramo hacia el plato: rectas y arcos que nunca
//! vuelven hacia el frente (un tramo recto puede subir o bajar en el mismo lugar del eje: es un
//! escalón). Cada figura se guarda con `x = z` e `y = r`, como cualquier figura del dibujo.

use dibujo::contorno::Figura;
use motor::q64::{Punto2, Q64};

/// Los tramos de un perfil, como mucho.
pub const MAX_TRAMOS: usize = 32;

/// Lo que se toma por igual al comparar medidas del perfil (mm).
const TOL: Q64 = Q64::de_fraccion(1, 1_000_000);

/// Qué está mal en el perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorPerfil {
    /// Más de [`MAX_TRAMOS`].
    Lleno,
    /// Un radio negativo (el perfil pasa del eje).
    Negativo,
    /// Un tramo que vuelve hacia el frente (la herramienta no llega por afuera).
    Vuelve,
    /// Un arco cuyo radio no alcanza a unir sus puntas, o sin largo.
    ArcoImposible,
    /// Sin tramos.
    Vacio,
}

impl core::fmt::Display for ErrorPerfil {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.mensaje())
    }
}

impl ErrorPerfil {
    pub const fn mensaje(self) -> &'static str {
        match self {
            ErrorPerfil::Lleno => "el perfil de la pieza admite hasta 32 tramos",
            ErrorPerfil::Negativo => "el perfil de la pieza no puede pasar del eje",
            ErrorPerfil::Vuelve => "un tramo del perfil vuelve hacia el frente: el torno no llega por afuera",
            ErrorPerfil::ArcoImposible => "un arco del perfil necesita largo y un radio que alcance a unir sus puntas",
            ErrorPerfil::Vacio => "el perfil de la pieza no tiene tramos",
        }
    }
}

/// La media silueta de la pieza.
#[derive(Debug, Clone, Copy)]
pub struct PerfilPieza {
    tramos: [Figura; MAX_TRAMOS],
    /// Las puntas de los tramos, tal como se dieron: el tramo `i` va de `puntas[i]` a
    /// `puntas[i + 1]` (las del arco no se recalculan desde su centro).
    puntas: [Punto2; MAX_TRAMOS + 1],
    n: u8,
}

impl PerfilPieza {
    /// Un perfil que arranca en la cara del frente (z = 0) a `radio`.
    pub const fn nuevo(radio: Q64) -> Self {
        let p = Punto2 { x: Q64::CERO, y: radio };
        Self { tramos: [Figura::Linea { a: p, b: p }; MAX_TRAMOS], puntas: [p; MAX_TRAMOS + 1], n: 0 }
    }

    pub fn tramos(&self) -> &[Figura] {
        &self.tramos[..self.n as usize]
    }

    /// Cada tramo con sus puntas: `(desde, hasta, figura)`.
    pub fn con_puntas(&self) -> impl Iterator<Item = (Punto2, Punto2, &Figura)> + '_ {
        self.tramos().iter().enumerate().map(|(i, f)| (self.puntas[i], self.puntas[i + 1], f))
    }

    /// Dónde arranca (en la cara del frente).
    pub fn inicio(&self) -> Punto2 {
        self.puntas[0]
    }

    /// Dónde termina (el lado del plato).
    pub fn fin(&self) -> Punto2 {
        self.puntas[self.n as usize]
    }

    fn poner(&mut self, f: Figura, hasta: Punto2) -> Result<(), ErrorPerfil> {
        if self.n as usize == MAX_TRAMOS {
            return Err(ErrorPerfil::Lleno);
        }
        self.tramos[self.n as usize] = f;
        self.n += 1;
        self.puntas[self.n as usize] = hasta;
        Ok(())
    }

    /// Una recta hasta `z`, `r`.
    pub fn recta(&mut self, z: Q64, r: Q64) -> Result<(), ErrorPerfil> {
        if r < Q64::CERO {
            return Err(ErrorPerfil::Negativo);
        }
        if z > self.fin().x + TOL {
            return Err(ErrorPerfil::Vuelve);
        }
        let (a, b) = (self.fin(), Punto2::new(z, r));
        self.poner(Figura::Linea { a, b }, b)
    }

    /// Un arco de `radio` hasta `z`, `r`. Convexo: abombado hacia afuera (un canto redondeado);
    /// cóncavo: hundido hacia el eje (una garganta).
    pub fn arco(&mut self, z: Q64, r: Q64, radio: Q64, convexo: bool) -> Result<(), ErrorPerfil> {
        if r < Q64::CERO {
            return Err(ErrorPerfil::Negativo);
        }
        let a = self.fin();
        let b = Punto2::new(z, r);
        let d = b - a;
        let cuerda = d.longitud();
        let mitad = cuerda.mul(Q64::MEDIO);
        if cuerda <= TOL || radio <= Q64::CERO || radio < mitad - TOL {
            return Err(ErrorPerfil::ArcoImposible);
        }
        let h = (radio * radio - mitad * mitad).max(Q64::CERO).raiz();
        // Yendo hacia el plato, el material queda a la izquierda (hacia el eje): el centro de un
        // arco convexo está de ese lado; el de uno cóncavo, del otro.
        let izq = d.normalizar().izquierda();
        let medio = Punto2::new(a.x + d.x.mul(Q64::MEDIO), a.y + d.y.mul(Q64::MEDIO));
        let c = if convexo { medio + izq.escalar(h) } else { medio - izq.escalar(h) };
        let ang = (a - c).angulo();
        let mut barrido = (b - c).angulo() - ang;
        // Convexo: con el centro a la izquierda, antihorario (G3); cóncavo, horario (G2). Siempre
        // el arco menor.
        if convexo {
            while barrido <= Q64::CERO {
                barrido += Q64::TAU;
            }
        } else {
            while barrido >= Q64::CERO {
                barrido -= Q64::TAU;
            }
        }
        // No puede volver hacia el frente ni pasar del eje.
        if pasa_por(ang, barrido, Q64::CERO) || pasa_por(ang, barrido, Q64::PI) {
            return Err(ErrorPerfil::Vuelve);
        }
        if pasa_por(ang, barrido, -Q64::PI_2) && c.y - radio < -TOL {
            return Err(ErrorPerfil::Negativo);
        }
        self.poner(Figura::Arco { c, r: radio, ang, barrido }, b)
    }

    /// El mismo perfil corrido `dz` por el eje y `dr` en el radio (el sobremetal: la pieza
    /// corrida hacia el frente y hacia afuera).
    pub fn corrido(&self, dz: Q64, dr: Q64) -> PerfilPieza {
        let mut p = *self;
        let m = |q: Punto2| Punto2::new(q.x + dz, q.y + dr);
        for f in p.tramos[..p.n as usize].iter_mut() {
            *f = match *f {
                Figura::Linea { a, b } => Figura::Linea { a: m(a), b: m(b) },
                Figura::Arco { c, r, ang, barrido } => Figura::Arco { c: m(c), r, ang, barrido },
            };
        }
        for q in p.puntas[..=p.n as usize].iter_mut() {
            *q = m(*q);
        }
        p
    }

    pub fn validar(&self) -> Result<(), ErrorPerfil> {
        if self.n == 0 {
            return Err(ErrorPerfil::Vacio);
        }
        Ok(())
    }

    /// El radio más chico y el más grande del perfil. El más chico es el de lo que gira (un
    /// escalón no cuenta: la cara del frente que llega al eje no hace del eje un radio).
    pub fn radios(&self) -> (Q64, Q64) {
        let mut mayor = self.inicio().y;
        let mut menor: Option<Q64> = None;
        for (a, b, f) in self.con_puntas() {
            mayor = mayor.max(a.y).max(b.y);
            if (a.x - b.x).abs() > TOL {
                menor = Some(menor.map_or(a.y.min(b.y), |m| m.min(a.y).min(b.y)));
            }
            if let Figura::Arco { c, r, ang, barrido } = *f {
                if pasa_por(ang, barrido, Q64::PI_2) {
                    mayor = mayor.max(c.y + r);
                }
                if pasa_por(ang, barrido, -Q64::PI_2) {
                    menor = menor.map(|m| m.min(c.y - r));
                }
            }
        }
        (menor.unwrap_or(mayor), mayor)
    }

    /// El radio del perfil a `z` (`None` fuera de él). En un escalón, el mayor de los dos.
    pub fn radio_en(&self, z: Q64) -> Option<Q64> {
        let mut hallado: Option<Q64> = None;
        for (a, b, f) in self.con_puntas() {
            if z > a.x + TOL || z < b.x - TOL {
                continue;
            }
            let r = match *f {
                Figura::Linea { .. } if (a.x - b.x).abs() <= TOL => a.y.max(b.y),
                Figura::Linea { .. } => a.y + (b.y - a.y).mul_div(a.x - z, a.x - b.x),
                Figura::Arco { c, r, ang, barrido } => {
                    let d = z - c.x;
                    let s = (r * r - d * d).max(Q64::CERO).raiz();
                    // Todo el arco está arriba o abajo de su centro (no pasa por 0 ni por π).
                    let medio = ang + barrido.mul(Q64::MEDIO);
                    if medio.sin() >= Q64::CERO { c.y + s } else { c.y - s }
                }
            };
            hallado = Some(hallado.map_or(r, |h| h.max(r)));
        }
        hallado
    }

    /// Las z (sin orden) donde el perfil puede cruzar el radio `r`: los cruces de cada tramo y
    /// las puntas de los tramos. Entre dos seguidas, el perfil queda de un solo lado de `r`.
    pub fn cortes(&self, r: Q64, mut f: impl FnMut(Q64)) {
        for (a, b, t) in self.con_puntas() {
            f(a.x);
            f(b.x);
            match *t {
                Figura::Linea { .. } => {
                    if (a.y < r) != (b.y < r) && (a.y - b.y).abs() > TOL {
                        f(a.x + (b.x - a.x).mul_div(r - a.y, b.y - a.y));
                    }
                }
                Figura::Arco { c, r: radio, .. } => {
                    let d = r - c.y;
                    if d.abs() <= radio {
                        let s = (radio * radio - d * d).max(Q64::CERO).raiz();
                        for z in [c.x - s, c.x + s] {
                            if z <= a.x + TOL && z >= b.x - TOL {
                                f(z);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// ¿El arco que arranca en `ang` con `barrido` pasa (por dentro, sin contar las puntas) por el
/// ángulo `x`?
fn pasa_por(ang: Q64, barrido: Q64, x: Q64) -> bool {
    let mut d = if barrido >= Q64::CERO { x - ang } else { ang - x };
    while d <= Q64::CERO {
        d += Q64::TAU;
    }
    while d > Q64::TAU {
        d -= Q64::TAU;
    }
    let tol = Q64::de_fraccion(1, 1_000_000);
    d > tol && d < barrido.abs() - tol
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

    /// Un eje con un canto redondeado, un escalón y una garganta.
    pub(crate) fn eje() -> PerfilPieza {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(8)).unwrap(); // la cara del frente
        p.arco(q(-2), q(10), q(2), true).unwrap(); // el canto redondeado
        p.recta(q(-20), q(10)).unwrap();
        p.recta(q(-20), q(15)).unwrap(); // el escalón
        p.recta(q(-30), q(15)).unwrap();
        p.arco(q(-36), q(15), q(5), false).unwrap(); // la garganta
        p.recta(q(-50), q(15)).unwrap();
        p
    }

    #[test]
    fn el_radio_en_cada_lugar() {
        let p = eje();
        assert_eq!(p.radio_en(q(-10)), Some(q(10)));
        assert_eq!(p.radio_en(q(-20)), Some(q(15)), "en el escalón, el mayor");
        assert!(cerca(p.radio_en(q(-2)).unwrap(), q(10)));
        // El canto: centro en (-2, 8), radio 2; a z = -1, r = 8 + √3.
        assert!(cerca(p.radio_en(q(-1)).unwrap(), q(8) + Q64::de_entero(3).raiz()));
        // La garganta: centro en (-33, 15 + 4); en el medio, 19 - 5 = 14.
        assert!(cerca(p.radio_en(q(-33)).unwrap(), q(14)));
        assert_eq!(p.radio_en(q(-51)), None);
        let (menor, mayor) = p.radios();
        assert!(cerca(menor, q(8)), "la cara del frente no cuenta: el menor es donde arranca el canto");
        assert_eq!(mayor, q(15));
    }

    #[test]
    fn lo_que_no_es_un_perfil_de_torno() {
        let mut p = PerfilPieza::nuevo(q(5));
        p.recta(q(-10), q(5)).unwrap();
        assert_eq!(p.recta(q(-5), q(8)), Err(ErrorPerfil::Vuelve));
        assert_eq!(p.recta(q(-12), q(-1)), Err(ErrorPerfil::Negativo));
        assert_eq!(p.arco(q(-20), q(5), q(2), true), Err(ErrorPerfil::ArcoImposible));
        // Media vuelta justa entre dos puntos a la misma altura: no vuelve.
        assert!(p.arco(q(-20), q(5), q(5), true).is_ok());
        assert_eq!(PerfilPieza::nuevo(q(1)).validar(), Err(ErrorPerfil::Vacio));
    }

    #[test]
    fn el_perfil_corrido_por_el_sobremetal() {
        let p = eje().corrido(Q64::MEDIO, Q64::de_fraccion(1, 5));
        assert_eq!(p.radio_en(q(-10) + Q64::MEDIO), Some(q(10) + Q64::de_fraccion(1, 5)));
        assert_eq!(p.inicio().x, Q64::MEDIO);
    }
}
