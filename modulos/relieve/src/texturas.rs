//! Molduras y texturas del relieve.
//!
//! - **Perfiles** (molduras): la forma sigue el borde del contorno (la guía) con un perfil de
//!   ancho dado, como una fresa de moldurar que lo recorre: bocel (redondo para afuera), media
//!   caña (redonda para adentro), gola (la S: adentro y después afuera) y chaflán (recto). Más
//!   adentro que el ancho, queda plano a la altura.
//! - **Texturas**: un dibujo que se repite sobre todo el contorno, con su paso y su giro:
//!   estrías (cañas redondas paralelas), ondas (suaves, de coseno) y martelado (hoyuelos
//!   redondos como los de un martillo, en una grilla corrida un poco en cada lugar, siempre
//!   igual: sin azar).
//!
//! Cada uno da un nivel de 0 a 1 que la tabla multiplica por la altura.

use motor::q64::{Punto2, Q64};

/// El perfil de una moldura (del borde hacia adentro).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Perfil {
    /// Cuarto de círculo para afuera (redondea la arista).
    Bocel,
    /// Cuarto de círculo para adentro (cóncavo).
    MediaCana,
    /// La S: media caña hasta la mitad del ancho y bocel después.
    Gola,
    /// Recto, de 0 en el borde a la altura en el ancho.
    Chaflan,
}

impl Perfil {
    /// El nivel a la fracción `u` del ancho (0 en el borde, 1 en el ancho y más allá).
    pub fn nivel(self, u: Q64) -> Q64 {
        let u = u.clamp(Q64::CERO, Q64::UNO);
        let bocel = |u: Q64| {
            let w = Q64::UNO - u;
            (Q64::UNO - w.mul(w)).max(Q64::CERO).raiz()
        };
        let cana = |u: Q64| Q64::UNO - (Q64::UNO - u.mul(u)).max(Q64::CERO).raiz();
        match self {
            Perfil::Bocel => bocel(u),
            Perfil::MediaCana => cana(u),
            Perfil::Gola => {
                let dos = u + u;
                if dos <= Q64::UNO { cana(dos).mul(Q64::MEDIO) } else { Q64::MEDIO + bocel(dos - Q64::UNO).mul(Q64::MEDIO) }
            }
            Perfil::Chaflan => u,
        }
    }
}

/// El dibujo de una textura.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Textura {
    /// Cañas redondas paralelas (medio círculo estirado a la altura), una por paso.
    Estrias,
    /// Ondas suaves: (1 + cos)/2, una por paso.
    Ondas,
    /// Hoyuelos redondos (el fondo, en 0) de algo más de medio paso, sobre la altura.
    Martelado,
}

/// Una textura lista para leer en cada punto: lo fijo calculado una vez.
#[derive(Copy, Clone, Debug)]
pub struct Patron {
    tipo: Textura,
    /// 1/paso.
    inv: Q64,
    cos: Q64,
    sin: Q64,
}

/// El radio de un hoyuelo del martelado, en pasos.
const RADIO_HOYUELO: Q64 = Q64::de_fraccion(3, 5);

impl Patron {
    /// `paso` > 0 (mm); `giro` en grados (la dirección de las estrías y las ondas).
    pub fn nuevo(tipo: Textura, paso: Q64, giro: Q64) -> Option<Patron> {
        if paso <= Q64::CERO {
            return None;
        }
        let (sin, cos) = (giro.mul(Q64::PI) / Q64::de_entero(180)).sin_cos();
        Some(Patron { tipo, inv: Q64::UNO / paso, cos, sin })
    }

    /// El nivel de la textura en `p` (0 a 1).
    pub fn nivel(&self, p: Punto2) -> Q64 {
        // En pasos, girado: u a lo ancho de las estrías, v a lo largo.
        let u = (p.x.mul(self.cos) + p.y.mul(self.sin)).mul(self.inv);
        let v = (p.y.mul(self.cos) - p.x.mul(self.sin)).mul(self.inv);
        let frac = |x: Q64| x - Q64::de_entero(x.piso());
        match self.tipo {
            Textura::Estrias => {
                let s = (frac(u) - Q64::MEDIO).mul(Q64::de_entero(2));
                (Q64::UNO - s.mul(s)).max(Q64::CERO).raiz()
            }
            Textura::Ondas => (Q64::UNO + frac(u).mul(Q64::TAU).cos()).mul(Q64::MEDIO),
            Textura::Martelado => {
                let (i0, j0) = (u.piso(), v.piso());
                let r2 = RADIO_HOYUELO.mul(RADIO_HOYUELO);
                let mut hondo = Q64::CERO;
                for dj in -1..=1 {
                    for di in -1..=1 {
                        let (i, j) = (i0 + di, j0 + dj);
                        let (cx, cy) = centro_hoyuelo(i, j);
                        let (dx, dy) = (u - cx, v - cy);
                        let d2 = dx.mul(dx) + dy.mul(dy);
                        if d2 < r2 {
                            // Un casquete esférico: hondo en el medio, 0 en su borde.
                            hondo = hondo.max((Q64::UNO - d2 / r2).raiz());
                        }
                    }
                }
                Q64::UNO - hondo
            }
        }
    }
}

/// El medio del hoyuelo de la casilla (i, j): su centro corrido hasta ±0,3 de paso, siempre
/// igual para la misma casilla.
fn centro_hoyuelo(i: i64, j: i64) -> (Q64, Q64) {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    let corrido = |b: u64| Q64::de_fraccion(((b & 0xFFFF) as i64 - 32768) * 3, 32768 * 10);
    (Q64::de_entero(i) + Q64::MEDIO + corrido(h), Q64::de_entero(j) + Q64::MEDIO + corrido(h >> 16))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }
    fn q(v: f64) -> Q64 {
        Q64((v * 18_446_744_073_709_551_616.0) as i128)
    }

    #[test]
    fn perfiles() {
        for p in [Perfil::Bocel, Perfil::MediaCana, Perfil::Gola, Perfil::Chaflan] {
            assert_eq!(p.nivel(Q64::CERO), Q64::CERO, "{p:?} en el borde");
            assert!((num(p.nivel(Q64::UNO)) - 1.0).abs() < 1e-9, "{p:?} en el ancho");
            assert!((num(p.nivel(Q64::de_entero(3))) - 1.0).abs() < 1e-9, "{p:?} más adentro");
            // Siempre sube.
            let mut antes = -1.0;
            for k in 0..=100 {
                let n = num(p.nivel(Q64::de_fraccion(k, 100)));
                assert!(n >= antes - 1e-12, "{p:?} baja en {k}");
                antes = n;
            }
        }
        let m = |p: Perfil| num(p.nivel(Q64::MEDIO));
        assert!((m(Perfil::Bocel) - 0.75f64.sqrt()).abs() < 1e-9);
        assert!((m(Perfil::MediaCana) - (1.0 - 0.75f64.sqrt())).abs() < 1e-9);
        assert!((m(Perfil::Gola) - 0.5).abs() < 1e-9 && (m(Perfil::Chaflan) - 0.5).abs() < 1e-9);
        assert!((num(Perfil::Gola.nivel(Q64::de_fraccion(1, 4))) - 0.5 * (1.0 - 0.75f64.sqrt())).abs() < 1e-9, "la gola: media caña en la primera mitad");
    }

    #[test]
    fn estrias_y_ondas() {
        let e = Patron::nuevo(Textura::Estrias, Q64::de_entero(4), Q64::CERO).unwrap();
        // Paso 4: lo alto en x = 2, 6…; 0 en x = 0, 4…; igual a lo largo de y.
        assert!((num(e.nivel(Punto2::new(q(2.0), q(7.3)))) - 1.0).abs() < 1e-9);
        assert!(num(e.nivel(Punto2::new(q(4.0), q(-3.0)))).abs() < 1e-9);
        assert!((num(e.nivel(Punto2::new(q(1.0), q(0.0)))) - 0.75f64.sqrt()).abs() < 1e-9);
        // Girada 90°: cambian de dirección.
        let g = Patron::nuevo(Textura::Estrias, Q64::de_entero(4), Q64::de_entero(90)).unwrap();
        assert!((num(g.nivel(Punto2::new(q(7.3), q(2.0)))) - 1.0).abs() < 1e-6);
        let o = Patron::nuevo(Textura::Ondas, Q64::de_entero(10), Q64::CERO).unwrap();
        assert!((num(o.nivel(Punto2::new(q(0.0), q(0.0)))) - 1.0).abs() < 1e-9);
        assert!(num(o.nivel(Punto2::new(q(5.0), q(0.0)))).abs() < 1e-9);
        assert!((num(o.nivel(Punto2::new(q(2.5), q(0.0)))) - 0.5).abs() < 1e-9);
        assert!(Patron::nuevo(Textura::Ondas, Q64::CERO, Q64::CERO).is_none());
    }

    #[test]
    fn martelado() {
        let m = Patron::nuevo(Textura::Martelado, Q64::de_entero(5), Q64::CERO).unwrap();
        // En el medio de cada hoyuelo, el fondo; entre medio, algo queda alto; siempre igual.
        let mut fondos = 0;
        let mut altos = 0;
        for j in -3..3 {
            for i in -3..3 {
                let (cx, cy) = centro_hoyuelo(i, j);
                let c = Punto2::new(cx.mul(Q64::de_entero(5)), cy.mul(Q64::de_entero(5)));
                assert!(num(m.nivel(c)).abs() < 1e-6, "el fondo del hoyuelo ({i}, {j})");
                fondos += 1;
                let esquina = Punto2::new(Q64::de_entero(5 * i), Q64::de_entero(5 * j));
                if num(m.nivel(esquina)) > 0.2 {
                    altos += 1;
                }
                assert_eq!(m.nivel(esquina), m.nivel(esquina));
            }
        }
        assert_eq!(fondos, 36);
        assert!(altos > 5, "quedan crestas entre los hoyuelos: {altos}");
        for k in 0..2000 {
            let p = Punto2::new(Q64::de_fraccion(k * 37 % 997, 13), Q64::de_fraccion(k * 91 % 991, 17));
            let n = m.nivel(p);
            assert!(n >= Q64::CERO && n <= Q64::UNO);
        }
    }

    #[test]
    fn en_la_tabla() {
        use crate::{largo_trabajo, Forma, FormaRelieve, Mezcla, Rejilla, Tabla};
        use std::vec;
        // Un cuadrado de 40 con bocel de 3 de alto y 8 de ancho, y encima estrías de 1 de paso 5
        // restadas.
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(40, 40), Q64::de_fraccion(1, 4)).unwrap();
        let (mut a, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx.max(r.ny))]);
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        let cuadrado = [Punto2::de_enteros(0, 0), Punto2::de_enteros(40, 0), Punto2::de_enteros(40, 40), Punto2::de_enteros(0, 40)];
        let f = FormaRelieve { forma: Forma::Perfil(Perfil::Bocel, Q64::de_entero(8)), altura: Q64::de_entero(3), base: Q64::CERO, mezcla: Mezcla::Sumar };
        assert_eq!(tabla.aplicar(&cuadrado, &FormaRelieve { forma: Forma::Perfil(Perfil::Bocel, -Q64::UNO), ..f }), Err(crate::ErrorRelieve::Forma));
        assert_eq!(tabla.aplicar(&cuadrado, &FormaRelieve { forma: Forma::Perfil(Perfil::Bocel, Q64::CERO), ..f }), Err(crate::ErrorRelieve::Memoria), "de borde a borde pide su memoria");
        tabla.aplicar(&cuadrado, &f).unwrap();
        let h = |tabla: &Tabla, x: f64, y: f64| num(tabla.altura_en(Punto2::new(q(x), q(y))).unwrap());
        assert!((h(&tabla, 20.0, 20.0) - 3.0).abs() < 1e-9, "adentro, plano a la altura");
        assert!((h(&tabla, 4.125, 20.0) - 3.0 * 0.75f64.sqrt()).abs() < 0.1, "a medio ancho del borde: {}", h(&tabla, 4.125, 20.0));
        // La primera celda (a 0,125 del borde): el bocel sube casi vertical ahí (redondea la
        // arista), ya va por 0,53.
        let u: f64 = 0.125 / 8.0;
        assert!((h(&tabla, 0.125, 20.0) - 3.0 * (1.0 - (1.0 - u).powi(2)).sqrt()).abs() < 1e-6, "en el borde: {}", h(&tabla, 0.125, 20.0));
        let e = FormaRelieve { forma: Forma::Textura(Textura::Estrias, Q64::de_entero(5), Q64::CERO), altura: Q64::UNO, base: Q64::CERO, mezcla: Mezcla::Restar };
        assert_eq!(tabla.aplicar(&cuadrado, &FormaRelieve { forma: Forma::Textura(Textura::Estrias, Q64::CERO, Q64::CERO), ..e }), Err(crate::ErrorRelieve::Forma));
        tabla.aplicar(&cuadrado, &e).unwrap();
        // La celda de x = 22,375 cae cerca de lo alto de la caña (x = 22,5): se resta casi 1.
        assert!((h(&tabla, 22.375, 20.0) - 2.0).abs() < 0.01, "{}", h(&tabla, 22.375, 20.0));
        // Junto al valle entre dos cañas (x = 20), el medio círculo ya sube empinado.
        let s: f64 = (20.125 / 5.0 - 4.0 - 0.5) * 2.0;
        assert!((h(&tabla, 20.125, 20.0) - (3.0 - (1.0 - s * s).sqrt())).abs() < 1e-6, "junto al valle: {}", h(&tabla, 20.125, 20.0));
    }

    #[test]
    fn de_borde_a_borde() {
        use crate::{largo_trabajo, Forma, FormaRelieve, Mezcla, Rejilla, Tabla};
        use std::vec;
        // Una cuña de 80 de largo que va de 10 de ancho a 30: el bocel de borde a borde deja el
        // lomo a la altura (4) en toda la línea del medio, angosta o ancha; un domo no.
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(100, 40), Q64::de_fraccion(1, 4)).unwrap();
        let n = r.celdas();
        let (mut a, mut d, mut t, mut m) = (vec![Q64::CERO; n], vec![0i64; n], vec![0i64; largo_trabajo(r.nx.max(r.ny))], vec![0i64; n]);
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap().con_medio(&mut m).unwrap();
        let cuna = [Punto2::de_enteros(10, 15), Punto2::de_enteros(90, 5), Punto2::de_enteros(90, 35), Punto2::de_enteros(10, 25)];
        let f = FormaRelieve { forma: Forma::Perfil(Perfil::Bocel, Q64::CERO), altura: Q64::de_entero(4), base: Q64::CERO, mezcla: Mezcla::Sumar };
        tabla.aplicar(&cuna, &f).unwrap();
        let h = |tabla: &Tabla, x: f64, y: f64| num(tabla.altura_en(Punto2::new(q(x), q(y))).unwrap());
        for x in [20.0, 40.0, 60.0, 75.0] {
            assert!(h(&tabla, x, 20.0) > 3.7, "el lomo en x = {x}: {}", h(&tabla, x, 20.0));
        }
        // A media distancia del borde al medio: el bocel a la mitad (√¾ de la altura).
        let medio_ancho = |x: f64| (10.0 + 20.0 * (x - 10.0) / 80.0) / 2.0;
        for x in [30.0, 60.0] {
            let y = 20.0 + medio_ancho(x) / 2.0;
            assert!((h(&tabla, x, y) - 4.0 * 0.75f64.sqrt()).abs() < 0.4, "a medio camino en x = {x}: {}", h(&tabla, x, y));
        }
        assert!(h(&tabla, 50.0, 20.0 + medio_ancho(50.0) - 0.125) < 2.0, "junto al borde, bajo");
        // El domo, con un solo alto para todo, deja la punta angosta más baja.
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        tabla.aplicar(&cuna, &FormaRelieve { forma: Forma::Domo, ..f }).unwrap();
        assert!(h(&tabla, 20.0, 20.0) < 3.5, "el domo en la punta angosta: {}", h(&tabla, 20.0, 20.0));
    }
}
