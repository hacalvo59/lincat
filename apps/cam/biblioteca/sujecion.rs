//! La sujeción del material en la fresadora: la morsa o las bridas.
//!
//! Es parte del setup (el stock): con qué se agarra el bloque a la mesa. El CAM no la
//! maquina; la tiene que **esquivar**. Para eso sirve de dos maneras:
//!
//! - al generar, las alturas de retiro y de despeje no quedan nunca abajo de lo más alto de
//!   la sujeción (más [`MARGEN`]): los rápidos pasan por arriba;
//! - al verificar, la herramienta que baja sobre una mordaza o una brida es un choque, igual
//!   que un rápido por el material.
//!
//! Las piezas de la sujeción son cajas, en las coordenadas del programa, que salen del bloque
//! (su caja) y de unas pocas medidas:
//!
//! - **Morsa:** dos mordazas que aprietan el bloque por adelante y por atrás (en Y), centradas
//!   a lo largo (en X). El bloque asoma `alto` arriba de ellas.
//! - **Bridas:** dos (a la izquierda y a la derecha, en el medio de cada lado) o cuatro
//!   (también adelante y atrás). Cada una entra `entra` sobre la cara de arriba y sale hacia
//!   afuera hasta su `largo`; se levanta `alto` arriba de la cara (con la tuerca).
//!
//! Todo en Q64, sin alloc: a lo sumo [`MAX_PIEZAS`] cajas.

use crate::lista::ListaFija;
use motor::q64::{Caja3, Punto3, Q64};

/// Las piezas que puede tener una sujeción (cuatro bridas, o las dos mordazas).
pub const MAX_PIEZAS: usize = 4;

/// Lo que los rápidos pasan por arriba de lo más alto de la sujeción (mm).
pub const MARGEN: Q64 = Q64::de_entero(2);

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum TipoSujecion {
    /// Sin decir (pegado, al vacío o con tornillos por abajo): no hay nada que esquivar.
    #[default]
    Ninguna,
    Morsa,
    Bridas,
}

pub const TIPOS_SUJECION: [TipoSujecion; 3] = [TipoSujecion::Ninguna, TipoSujecion::Morsa, TipoSujecion::Bridas];

impl TipoSujecion {
    pub const fn clave(self) -> &'static str {
        match self {
            TipoSujecion::Ninguna => "ninguna",
            TipoSujecion::Morsa => "morsa",
            TipoSujecion::Bridas => "bridas",
        }
    }

    pub fn de_clave(c: &str) -> Option<Self> {
        TIPOS_SUJECION.iter().copied().find(|t| t.clave() == c)
    }

    pub const fn nombre(self) -> &'static str {
        match self {
            TipoSujecion::Ninguna => "Ninguna",
            TipoSujecion::Morsa => "Morsa",
            TipoSujecion::Bridas => "Bridas",
        }
    }

    /// «la morsa», «las bridas»: para los mensajes.
    pub const fn en_frase(self) -> &'static str {
        match self {
            TipoSujecion::Ninguna => "la sujeción",
            TipoSujecion::Morsa => "la morsa",
            TipoSujecion::Bridas => "las bridas",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sujecion {
    pub tipo: TipoSujecion,
    /// Morsa: cuánto asoma el bloque arriba de las mordazas. Bridas: cuánto se levanta cada
    /// brida (con su tuerca) arriba de la cara del bloque.
    pub alto: Q64,
    /// Morsa: el largo de las mordazas (en X, centradas en el bloque). Bridas: el largo de
    /// cada brida, de su punta hacia afuera.
    pub largo: Q64,
    /// Morsa: el grueso de cada mordaza (en Y, hacia afuera del bloque). Bridas: el ancho de
    /// cada una.
    pub ancho: Q64,
    /// Bridas: cuánto entra cada una sobre la cara del bloque, desde el borde.
    pub entra: Q64,
    /// Bridas: 2 (izquierda y derecha) o 4 (también adelante y atrás).
    pub cantidad: u8,
}

impl Default for Sujecion {
    fn default() -> Self {
        Self::NINGUNA
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorSujecion {
    /// Una medida en cero o negativa (dice cuál).
    Medida(&'static str),
    /// La morsa no agarra: el bloque asoma todo su espesor o más.
    MorsaNoAgarra,
    /// Las bridas entran más que su largo, o se cruzan en el medio del bloque.
    BridasEntran,
    /// Ni 2 ni 4 bridas.
    Cantidad,
}

impl ErrorSujecion {
    pub const fn mensaje(self) -> &'static str {
        match self {
            ErrorSujecion::Medida(m) => m,
            ErrorSujecion::MorsaNoAgarra => "la morsa no agarra: el bloque asoma todo su espesor (o más) arriba de las mordazas",
            ErrorSujecion::BridasEntran => "las bridas entran demasiado: más que su largo, o hasta el medio del bloque",
            ErrorSujecion::Cantidad => "las bridas van de a 2 (izquierda y derecha) o de a 4",
        }
    }
}

const fn q(n: i64) -> Q64 {
    Q64::de_entero(n)
}

impl Sujecion {
    pub const NINGUNA: Sujecion = Sujecion { tipo: TipoSujecion::Ninguna, alto: q(0), largo: q(0), ancho: q(0), entra: q(0), cantidad: 0 };

    /// Una morsa de 150 mm de mordaza y 25 de grueso, con el bloque asomando 5.
    pub const MORSA: Sujecion = Sujecion { tipo: TipoSujecion::Morsa, alto: q(5), largo: q(150), ancho: q(25), entra: q(0), cantidad: 0 };

    /// Dos bridas de 60 × 20, que entran 15 y se levantan 15 arriba de la cara.
    pub const BRIDAS: Sujecion = Sujecion { tipo: TipoSujecion::Bridas, alto: q(15), largo: q(60), ancho: q(20), entra: q(15), cantidad: 2 };

    /// La de siempre de cada tipo (al elegirlo en la lista).
    pub const fn de_tipo(t: TipoSujecion) -> Sujecion {
        match t {
            TipoSujecion::Ninguna => Self::NINGUNA,
            TipoSujecion::Morsa => Self::MORSA,
            TipoSujecion::Bridas => Self::BRIDAS,
        }
    }

    /// ¿Agarra bien el bloque `b`? (la caja del bloque en el programa).
    pub fn validar(&self, b: Caja3) -> Result<(), ErrorSujecion> {
        let positivo = |v: Q64, m: &'static str| if v > Q64::CERO { Ok(()) } else { Err(ErrorSujecion::Medida(m)) };
        match self.tipo {
            TipoSujecion::Ninguna => Ok(()),
            TipoSujecion::Morsa => {
                positivo(self.alto, "lo que asoma el bloque arriba de la morsa tiene que ser más que 0")?;
                positivo(self.largo, "el largo de las mordazas tiene que ser más que 0")?;
                positivo(self.ancho, "el grueso de las mordazas tiene que ser más que 0")?;
                if self.alto >= b.max.z - b.min.z {
                    return Err(ErrorSujecion::MorsaNoAgarra);
                }
                Ok(())
            }
            TipoSujecion::Bridas => {
                positivo(self.alto, "el alto de las bridas tiene que ser más que 0")?;
                positivo(self.largo, "el largo de las bridas tiene que ser más que 0")?;
                positivo(self.ancho, "el ancho de las bridas tiene que ser más que 0")?;
                positivo(self.entra, "lo que entra cada brida sobre el bloque tiene que ser más que 0")?;
                if self.cantidad != 2 && self.cantidad != 4 {
                    return Err(ErrorSujecion::Cantidad);
                }
                let dos = q(2);
                let cruza_x = self.entra * dos >= b.max.x - b.min.x;
                let cruza_y = self.cantidad == 4 && self.entra * dos >= b.max.y - b.min.y;
                if self.entra >= self.largo || cruza_x || cruza_y {
                    return Err(ErrorSujecion::BridasEntran);
                }
                Ok(())
            }
        }
    }

    /// Las piezas de la sujeción alrededor del bloque `b` (en las coordenadas del programa).
    /// Una sujeción que no valida no tiene piezas.
    pub fn piezas(&self, b: Caja3) -> ListaFija<Caja3, MAX_PIEZAS> {
        let mut l = ListaFija::nueva();
        if self.validar(b).is_err() {
            return l;
        }
        let medio = |a: Q64, c: Q64| (a + c).mul(Q64::MEDIO);
        let caja = |x0: Q64, y0: Q64, z0: Q64, x1: Q64, y1: Q64, z1: Q64| Caja3::new(Punto3::new(x0, y0, z0), Punto3::new(x1, y1, z1));
        match self.tipo {
            TipoSujecion::Ninguna => {}
            TipoSujecion::Morsa => {
                let (cx, mx) = (medio(b.min.x, b.max.x), self.largo.mul(Q64::MEDIO));
                let arriba = b.max.z - self.alto;
                let _ = l.agregar(caja(cx - mx, b.min.y - self.ancho, b.min.z, cx + mx, b.min.y, arriba));
                let _ = l.agregar(caja(cx - mx, b.max.y, b.min.z, cx + mx, b.max.y + self.ancho, arriba));
            }
            TipoSujecion::Bridas => {
                let (z0, z1) = (b.max.z, b.max.z + self.alto);
                let fuera = self.largo - self.entra;
                let (cx, cy, m) = (medio(b.min.x, b.max.x), medio(b.min.y, b.max.y), self.ancho.mul(Q64::MEDIO));
                let _ = l.agregar(caja(b.min.x - fuera, cy - m, z0, b.min.x + self.entra, cy + m, z1));
                let _ = l.agregar(caja(b.max.x - self.entra, cy - m, z0, b.max.x + fuera, cy + m, z1));
                if self.cantidad == 4 {
                    let _ = l.agregar(caja(cx - m, b.min.y - fuera, z0, cx + m, b.min.y + self.entra, z1));
                    let _ = l.agregar(caja(cx - m, b.max.y - self.entra, z0, cx + m, b.max.y + fuera, z1));
                }
            }
        }
        l
    }

    /// La altura que los rápidos tienen que pasar: lo más alto de la sujeción más el
    /// [`MARGEN`] (`None`: no hay sujeción).
    pub fn altura_libre(&self, b: Caja3) -> Option<Q64> {
        self.piezas(b).iter().map(|c| c.max.z + MARGEN).max()
    }
}

/// ¿La herramienta con la punta en `p` y de radio `radio` (un cilindro que sube desde la
/// punta) se mete en la caja `c`? Perdona `tol` de lado y de alto.
pub fn toca(c: &Caja3, p: [Q64; 3], radio: Q64, tol: Q64) -> bool {
    if p[2] >= c.max.z - tol {
        return false;
    }
    let afuera = |v: Q64, a: Q64, b: Q64| if v < a { a - v } else if v > b { v - b } else { Q64::CERO };
    let (dx, dy) = (afuera(p[0], c.min.x, c.max.x), afuera(p[1], c.min.y, c.max.y));
    let r = radio - tol;
    (dx == Q64::CERO && dy == Q64::CERO) || (r > Q64::CERO && dx * dx + dy * dy < r * r)
}

/// ¿La herramienta se mete en la caja `c` en algún punto de la recta de `a` a `b`? Se mira de
/// a un cuarto del radio (y no menos de 0,1 mm).
pub fn recorrido_toca(c: &Caja3, a: [Q64; 3], b: [Q64; 3], radio: Q64, tol: Q64) -> bool {
    // Lo que seguro no la toca: arriba de ella o lejos de costado.
    if a[2].min(b[2]) >= c.max.z - tol {
        return false;
    }
    let lejos = |u: Q64, v: Q64, lo: Q64, hi: Q64| u.max(v) < lo - radio || u.min(v) > hi + radio;
    if lejos(a[0], b[0], c.min.x, c.max.x) || lejos(a[1], b[1], c.min.y, c.max.y) {
        return false;
    }
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let largo = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).raiz();
    let paso = radio.mul(Q64::de_fraccion(1, 4)).max(Q64::de_fraccion(1, 10));
    let n = (largo / paso).piso().clamp(0, 1 << 14) as i64 + 1;
    (0..=n).any(|k| {
        let t = Q64::de_fraccion(k, n);
        toca(c, [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t], radio, tol)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bloque() -> Caja3 {
        // 200 × 100 × 30, con la cara de arriba en z = 0.
        Caja3::new(Punto3::new(q(0), q(0), q(-30)), Punto3::new(q(200), q(100), q(0)))
    }

    #[test]
    fn las_piezas_de_la_morsa_y_las_bridas() {
        let b = bloque();
        assert!(Sujecion::NINGUNA.piezas(b).esta_vacia());
        assert_eq!(Sujecion::NINGUNA.altura_libre(b), None);

        // La morsa: dos mordazas de 150 centradas en X, por adelante y por atrás, 5 abajo de la cara.
        let m = Sujecion::MORSA.piezas(b);
        assert_eq!(m.len(), 2);
        let v: [Caja3; 2] = [*m.iter().next().unwrap(), *m.iter().nth(1).unwrap()];
        assert_eq!((v[0].min.x, v[0].max.x, v[0].min.y, v[0].max.y, v[0].max.z), (q(25), q(175), q(-25), q(0), q(-5)));
        assert_eq!((v[1].min.y, v[1].max.y), (q(100), q(125)));
        // Abajo de la cara: el retiro de siempre ya pasa.
        assert_eq!(Sujecion::MORSA.altura_libre(b), Some(q(-3)));

        // Dos bridas: entran 15 sobre la cara, salen 45 afuera, 20 de ancho en el medio de cada lado.
        let br = Sujecion::BRIDAS.piezas(b);
        assert_eq!(br.len(), 2);
        let i = *br.iter().next().unwrap();
        assert_eq!((i.min.x, i.max.x, i.min.y, i.max.y, i.min.z, i.max.z), (q(-45), q(15), q(40), q(60), q(0), q(15)));
        let d = *br.iter().nth(1).unwrap();
        assert_eq!((d.min.x, d.max.x), (q(185), q(245)));
        assert_eq!(Sujecion::BRIDAS.altura_libre(b), Some(q(17)));
        let cuatro = Sujecion { cantidad: 4, ..Sujecion::BRIDAS };
        let c = cuatro.piezas(b);
        assert_eq!(c.len(), 4);
        let atras = *c.iter().nth(3).unwrap();
        assert_eq!((atras.min.x, atras.max.x, atras.min.y, atras.max.y), (q(90), q(110), q(85), q(145)));
    }

    #[test]
    fn las_que_no_agarran() {
        let b = bloque();
        assert_eq!(Sujecion { alto: q(30), ..Sujecion::MORSA }.validar(b), Err(ErrorSujecion::MorsaNoAgarra));
        assert!(matches!(Sujecion { largo: q(0), ..Sujecion::MORSA }.validar(b), Err(ErrorSujecion::Medida(_))));
        assert_eq!(Sujecion { cantidad: 3, ..Sujecion::BRIDAS }.validar(b), Err(ErrorSujecion::Cantidad));
        assert_eq!(Sujecion { entra: q(60), ..Sujecion::BRIDAS }.validar(b), Err(ErrorSujecion::BridasEntran));
        // Cuatro bridas que entran 50 en un bloque de 100 de ancho: se cruzan en el medio.
        assert_eq!(Sujecion { cantidad: 4, entra: q(50), largo: q(80), ..Sujecion::BRIDAS }.validar(b), Err(ErrorSujecion::BridasEntran));
        // La que no valida no tiene piezas (ni altura).
        assert!(Sujecion { cantidad: 3, ..Sujecion::BRIDAS }.piezas(b).esta_vacia());
        for t in TIPOS_SUJECION {
            assert_eq!(TipoSujecion::de_clave(t.clave()), Some(t));
            assert_eq!(Sujecion::de_tipo(t).validar(b), Ok(()));
        }
    }

    #[test]
    fn la_herramienta_que_toca() {
        let b = bloque();
        let br = *Sujecion::BRIDAS.piezas(b).iter().next().unwrap(); // x −45..15, y 40..60, z 0..15
        let (r, tol) = (q(3), Q64::de_fraccion(4, 100));
        // Arriba de la brida: no. Al costado, a más del radio: no. Encima, más abajo de su tope: sí.
        assert!(!toca(&br, [q(0), q(50), q(16)], r, tol));
        assert!(!toca(&br, [q(19), q(50), q(-2)], r, tol));
        assert!(toca(&br, [q(17), q(50), q(-2)], r, tol));
        assert!(toca(&br, [q(0), q(50), q(10)], r, tol));
        // En diagonal a la esquina (15, 60): a 2,83 mm toca una fresa de 3 de radio; a 3,54 no.
        assert!(toca(&br, [q(17), q(62), q(-1)], r, tol));
        assert!(!toca(&br, [Q64::de_fraccion(35, 2), Q64::de_fraccion(125, 2), q(-1)], r, tol));
        // Un corte a lo largo del borde izquierdo del bloque, a −2: pasa por debajo de la brida.
        assert!(recorrido_toca(&br, [q(0), q(0), q(-2)], [q(0), q(100), q(-2)], r, tol));
        // El mismo corte con la herramienta afuera de la brida (x = 20): no.
        assert!(!recorrido_toca(&br, [q(20), q(0), q(-2)], [q(20), q(100), q(-2)], r, tol));
        // Un rápido por arriba del retiro: no.
        assert!(!recorrido_toca(&br, [q(-100), q(50), q(17)], [q(300), q(50), q(17)], r, tol));
        // Un rápido a z 10 que cruza la brida: sí.
        assert!(recorrido_toca(&br, [q(-100), q(50), q(10)], [q(300), q(50), q(10)], r, tol));
    }
}
