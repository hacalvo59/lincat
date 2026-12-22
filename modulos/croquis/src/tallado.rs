//! Relieves del croquis: un contorno cerrado se levanta (o se talla) sobre la cara con una
//! forma (domo, plano o en ángulo), una altura, una base y una mezcla con lo que ya hay. Es el
//! dibujo del tallado de superficies: el CAM arma con esto la tabla de alturas de la cara
//! (módulo `relieve`) y la maquina.
//!
//! Como las extrusiones, el contorno se nombra por una figura suya (la semilla); si deja de
//! estar cerrado, el relieve queda sin efecto hasta que se vuelva a cerrar. Se aplican en el
//! orden de la lista: el orden importa cuando se mezclan.
//!
//! Un contorno «en V» no entra en la tabla: es un tallado en V por la línea del medio (lo hace
//! su propia operación del CAM); su altura es el tope (0 = el de la operación).

use crate::extrusion::{contorno, poligono, TramoContorno, MAX_CONTORNO, MAX_POLIGONO};
use crate::Croquis;
use core::fmt;
use motor::q64::{Punto2, Q64};

pub const MAX_RELIEVES: usize = 128;

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoForma {
    Domo,
    Plano,
    /// En ángulo: ver [`Relieve::angulo`].
    Angulo,
    /// Tallado en V por la línea del medio (no entra en la tabla de alturas).
    EnV,
}

pub const FORMAS: [TipoForma; 4] = [TipoForma::Domo, TipoForma::Plano, TipoForma::Angulo, TipoForma::EnV];

impl TipoForma {
    pub fn nombre(self) -> &'static str {
        match self {
            TipoForma::Domo => "domo",
            TipoForma::Plano => "plano",
            TipoForma::Angulo => "en ángulo",
            TipoForma::EnV => "en V",
        }
    }
    pub fn clave(self) -> &'static str {
        match self {
            TipoForma::Domo => "domo",
            TipoForma::Plano => "plano",
            TipoForma::Angulo => "angulo",
            TipoForma::EnV => "en_v",
        }
    }
    pub fn de_clave(c: &str) -> Option<TipoForma> {
        FORMAS.iter().copied().find(|f| f.clave() == c)
    }
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MezclaRelieve {
    Sumar,
    Restar,
    Mayor,
    Menor,
}

pub const MEZCLAS: [MezclaRelieve; 4] = [MezclaRelieve::Sumar, MezclaRelieve::Restar, MezclaRelieve::Mayor, MezclaRelieve::Menor];

impl MezclaRelieve {
    pub fn nombre(self) -> &'static str {
        match self {
            MezclaRelieve::Sumar => "sumar",
            MezclaRelieve::Restar => "restar (tallar)",
            MezclaRelieve::Mayor => "la más alta",
            MezclaRelieve::Menor => "la más baja",
        }
    }
    pub fn clave(self) -> &'static str {
        match self {
            MezclaRelieve::Sumar => "sumar",
            MezclaRelieve::Restar => "restar",
            MezclaRelieve::Mayor => "mayor",
            MezclaRelieve::Menor => "menor",
        }
    }
    pub fn de_clave(c: &str) -> Option<MezclaRelieve> {
        MEZCLAS.iter().copied().find(|m| m.clave() == c)
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Relieve {
    /// Una figura del contorno.
    pub semilla: u16,
    pub forma: TipoForma,
    pub mezcla: MezclaRelieve,
    pub viva: bool,
    /// Altura de la forma (mm, ≥ 0), sin contar la base.
    pub altura: Q64,
    /// A qué altura arranca en su borde (mm).
    pub base: Q64,
    /// Solo en ángulo: grados desde la horizontal (0 < a < 90).
    pub angulo: Q64,
}

impl Relieve {
    /// La forma para la tabla de alturas.
    pub fn forma_relieve(&self) -> relieve::FormaRelieve {
        relieve::FormaRelieve {
            forma: match self.forma {
                TipoForma::Domo => relieve::Forma::Domo,
                // El tallado en V no entra en la tabla (no se llama con él).
                TipoForma::Plano | TipoForma::EnV => relieve::Forma::Plano,
                TipoForma::Angulo => relieve::Forma::Angulo(self.angulo),
            },
            altura: self.altura,
            base: self.base,
            mezcla: match self.mezcla {
                MezclaRelieve::Sumar => relieve::Mezcla::Sumar,
                MezclaRelieve::Restar => relieve::Mezcla::Restar,
                MezclaRelieve::Mayor => relieve::Mezcla::Mayor,
                MezclaRelieve::Menor => relieve::Mezcla::Menor,
            },
        }
    }

    /// ¿Valen las medidas? Si no, el motivo.
    pub fn validar(&self) -> Result<(), ErrorRelieveCroquis> {
        if self.altura < Q64::CERO {
            return Err(ErrorRelieveCroquis::Altura);
        }
        if self.forma == TipoForma::Angulo && (self.angulo <= Q64::CERO || self.angulo >= Q64::de_entero(90)) {
            return Err(ErrorRelieveCroquis::Angulo);
        }
        Ok(())
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorRelieveCroquis {
    NoCerrado,
    SinLugar,
    Altura,
    Angulo,
}

impl fmt::Display for ErrorRelieveCroquis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorRelieveCroquis::NoCerrado => "la figura no forma un contorno cerrado (sin ramas)",
            ErrorRelieveCroquis::SinLugar => "no entran más relieves",
            ErrorRelieveCroquis::Altura => "la altura del relieve no puede ser negativa",
            ErrorRelieveCroquis::Angulo => "el ángulo tiene que ser mayor que 0° y menor que 90°",
        })
    }
}

impl Croquis {
    /// ¿El relieve `i` tiene efecto (vivo y con su contorno cerrado)?
    pub fn relieve_valido(&self, i: usize) -> bool {
        let x = self.relieves[i];
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        x.viva && contorno(self, x.semilla, &mut t).is_some()
    }

    /// El relieve del contorno de `e`, si hay.
    pub fn relieve_de(&self, e: u16) -> Option<usize> {
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let n = contorno(self, e, &mut t)?;
        (0..self.n_relieves).find(|&i| self.relieves[i].viva && t[..n].iter().any(|x| x.e == self.relieves[i].semilla))
    }

    /// Levanta el contorno de `e` con `r` (la semilla se pone sola), o cambia su relieve si ya
    /// tenía (queda en su lugar de la lista).
    pub fn poner_relieve(&mut self, e: u16, r: Relieve) -> Result<usize, ErrorRelieveCroquis> {
        r.validar()?;
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        contorno(self, e, &mut t).ok_or(ErrorRelieveCroquis::NoCerrado)?;
        let nuevo = Relieve { semilla: e, viva: true, ..r };
        if let Some(i) = self.relieve_de(e) {
            self.relieves[i] = nuevo;
            return Ok(i);
        }
        // Siempre al final (el orden es el de la mezcla): se corre la lista si sobran muertos.
        if self.n_relieves == MAX_RELIEVES {
            let mut k = 0;
            for i in 0..self.n_relieves {
                if self.relieves[i].viva {
                    self.relieves[k] = self.relieves[i];
                    k += 1;
                }
            }
            self.n_relieves = k;
            if k == MAX_RELIEVES {
                return Err(ErrorRelieveCroquis::SinLugar);
            }
        }
        self.relieves[self.n_relieves] = nuevo;
        self.n_relieves += 1;
        Ok(self.n_relieves - 1)
    }

    /// Quita el relieve del contorno de `e` (si tenía).
    pub fn quitar_relieve(&mut self, e: u16) -> bool {
        match self.relieve_de(e) {
            Some(i) => {
                self.relieves[i].viva = false;
                true
            }
            None => false,
        }
    }

    /// El polígono del contorno del relieve `i` (0 vértices si no vale).
    pub fn poligono_relieve(&self, i: usize, out: &mut [Punto2; MAX_POLIGONO]) -> usize {
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        match contorno(self, self.relieves[i].semilla, &mut t) {
            Some(n) if self.relieves[i].viva => poligono(self, &t[..n], out),
            _ => 0,
        }
    }

    /// ¿Hay algún relieve con efecto en la tabla (sin contar los en V)?
    pub fn hay_relieve(&self) -> bool {
        (0..self.n_relieves).any(|i| self.relieves[i].forma != TipoForma::EnV && self.relieve_valido(i))
    }

    /// ¿Hay algún contorno en V con efecto?
    pub fn hay_en_v(&self) -> bool {
        (0..self.n_relieves).any(|i| self.relieves[i].forma == TipoForma::EnV && self.relieve_valido(i))
    }

    /// El tope más hondo de los contornos en V (0 si ninguno dice el suyo).
    pub fn tope_en_v(&self) -> Q64 {
        (0..self.n_relieves).filter(|&i| self.relieves[i].forma == TipoForma::EnV && self.relieve_valido(i)).map(|i| self.relieves[i].altura).fold(Q64::CERO, Q64::max)
    }

    /// Los trazos (rectas y arcos, tal cual) de los contornos en V que valen.
    pub fn trazos_en_v(&self, mut f: impl FnMut(crate::Trazo)) {
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        for i in 0..self.n_relieves {
            let x = self.relieves[i];
            if x.forma != TipoForma::EnV || !x.viva {
                continue;
            }
            if let Some(n) = contorno(self, x.semilla, &mut t) {
                for tramo in &t[..n] {
                    self.trazos_de(tramo.e, &mut f);
                }
            }
        }
    }

    /// La caja (mínimo, máximo) de los contornos de los relieves que valen (sin los en V).
    pub fn caja_relieves(&self) -> Option<(Punto2, Punto2)> {
        let mut caja: Option<(Punto2, Punto2)> = None;
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        for i in 0..self.n_relieves {
            if self.relieves[i].forma == TipoForma::EnV {
                continue;
            }
            let n = self.poligono_relieve(i, &mut pol);
            for p in &pol[..n] {
                caja = Some(match caja {
                    None => (*p, *p),
                    Some((a, b)) => (Punto2::new(a.x.min(p.x), a.y.min(p.y)), Punto2::new(b.x.max(p.x), b.y.max(p.y))),
                });
            }
        }
        caja
    }

    /// Arma la tabla con los relieves que valen, en orden (los en V no entran). Devuelve
    /// cuántos se aplicaron.
    pub fn armar_relieve(&self, tabla: &mut relieve::Tabla) -> Result<usize, relieve::ErrorRelieve> {
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let mut n = 0;
        for i in 0..self.n_relieves {
            if self.relieves[i].forma == TipoForma::EnV {
                continue;
            }
            let k = self.poligono_relieve(i, &mut pol);
            if k >= 3 {
                tabla.aplicar(&pol[..k], &self.relieves[i].forma_relieve())?;
                n += 1;
            }
        }
        Ok(n)
    }

    /// Renumera las semillas de los relieves (para `compactar`).
    pub(crate) fn renumerar_semillas_relieve(&mut self, viejo: u16, nuevo: u16) {
        for i in 0..self.n_relieves {
            if self.relieves[i].semilla == viejo {
                self.relieves[i].semilla = nuevo;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::pruebas::{croquis, pt, q};
    use std::vec;

    pub(crate) const DOMO: Relieve = Relieve { semilla: 0, forma: TipoForma::Domo, mezcla: MezclaRelieve::Mayor, viva: true, altura: Q64::de_entero(5), base: Q64::CERO, angulo: Q64::CERO };

    #[test]
    fn poner_cambiar_quitar_y_armar() {
        let c = croquis();
        let cc = c.agregar_punto(pt(50, 50)).unwrap();
        let grande = c.agregar_circulo(cc, q(40), 0).unwrap();
        let chico = c.agregar_circulo(cc, q(10), 0).unwrap();
        assert_eq!(c.poner_relieve(grande, Relieve { forma: TipoForma::Plano, altura: q(2), mezcla: MezclaRelieve::Sumar, ..DOMO }), Ok(0));
        assert_eq!(c.poner_relieve(chico, DOMO), Ok(1));
        assert_eq!(c.poner_relieve(chico, Relieve { altura: q(6), ..DOMO }), Ok(1), "el mismo contorno cambia el suyo");
        assert_eq!(c.poner_relieve(chico, Relieve { altura: q(-1), ..DOMO }), Err(ErrorRelieveCroquis::Altura));
        assert_eq!(c.poner_relieve(chico, Relieve { forma: TipoForma::Angulo, angulo: q(90), ..DOMO }), Err(ErrorRelieveCroquis::Angulo));
        let (a, b) = (c.agregar_punto(pt(0, 0)).unwrap(), c.agregar_punto(pt(5, 0)).unwrap());
        let suelta = c.agregar_linea(a, b, 0).unwrap();
        assert_eq!(c.poner_relieve(suelta, DOMO), Err(ErrorRelieveCroquis::NoCerrado));
        assert!(c.hay_relieve());
        assert_eq!(c.caja_relieves().map(|(a, _)| a.x.redondear()), Some(10));
        // La tabla: plano 2 y el domo del chico, el más alto de los dos.
        let r = relieve::Rejilla::cubrir(Punto2::ORIGEN, pt(100, 100), q(1)).unwrap();
        let (mut h, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; relieve::largo_trabajo(100)]);
        let mut tabla = relieve::Tabla::nueva(r, &mut h, &mut d, &mut t).unwrap();
        assert_eq!(c.armar_relieve(&mut tabla), Ok(2));
        assert_eq!(tabla.altura_en(pt(30, 50)), Some(q(2)));
        assert!(tabla.altura_en(pt(50, 50)).unwrap() > q(5));
        assert!(c.quitar_relieve(chico));
        assert_eq!(c.relieve_de(chico), None);
        assert_eq!(c.poner_relieve(chico, DOMO), Ok(2), "uno nuevo va al final");
    }

    #[test]
    fn en_v_no_entra_en_la_tabla() {
        let c = croquis();
        let cc = c.agregar_punto(pt(50, 50)).unwrap();
        let aro = c.agregar_circulo(cc, q(20), 0).unwrap();
        assert!(!c.hay_en_v());
        assert_eq!(c.poner_relieve(aro, Relieve { forma: TipoForma::EnV, altura: q(4), ..DOMO }), Ok(0));
        assert!(c.hay_en_v() && !c.hay_relieve(), "en V no es relieve de la tabla");
        assert_eq!(c.caja_relieves(), None);
        assert_eq!(c.tope_en_v(), q(4));
        let mut trazos = 0;
        c.trazos_en_v(|t| trazos += usize::from(matches!(t, crate::Trazo::Arco { .. })));
        assert_eq!(trazos, 1, "el círculo tal cual");
        let r = relieve::Rejilla::cubrir(Punto2::ORIGEN, pt(100, 100), q(1)).unwrap();
        let (mut h, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; relieve::largo_trabajo(100)]);
        let mut tabla = relieve::Tabla::nueva(r, &mut h, &mut d, &mut t).unwrap();
        assert_eq!(c.armar_relieve(&mut tabla), Ok(0));
        assert!(!tabla.adentro(50, 50));
        assert_eq!(TipoForma::de_clave("en_v"), Some(TipoForma::EnV));
    }
}
