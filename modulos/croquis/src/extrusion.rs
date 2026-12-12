//! Extrusiones 2,5D: un contorno cerrado del croquis (en el plano superior,
//! XY, a z = 0) se extruye como **saliente** (agrega material) una distancia
//! hacia arriba (+Z), hacia abajo (−Z) o repartida a los dos lados del plano
//! (simétrica), o como **corte** (quita material): los cortes se miden desde
//! la cara de arriba de la pieza hacia abajo, que es como entra la fresa; si
//! la profundidad llega al espesor, es pasante.
//!
//! El contorno se identifica por una figura suya (la «semilla»): se recorre
//! por los extremos compartidos hasta cerrar. Un círculo es un contorno solo.
//! Si el contorno deja de estar cerrado (se borró o recortó una parte), la
//! extrusión queda sin efecto hasta que se vuelva a cerrar.

use crate::{Croquis, Forma, MAX_ENTIDADES};
use core::fmt;
use motor::q64::{Ancho, Punto2, Q64};

pub const MAX_EXTRUSIONES: usize = 256;
/// Figuras por contorno.
pub const MAX_CONTORNO: usize = 256;
/// Vértices del polígono de un contorno (los arcos van en tramos).
pub const MAX_POLIGONO: usize = 1024;

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoExtrusion {
    /// Agrega material.
    Saliente,
    /// Quita material.
    Corte,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Direccion {
    /// Hacia +Z (arriba del plano).
    Positiva,
    /// Hacia −Z (abajo del plano).
    Negativa,
    /// Mitad y mitad desde el plano.
    Simetrica,
}

impl Direccion {
    pub fn nombre(self) -> &'static str {
        match self {
            Direccion::Positiva => "hacia arriba",
            Direccion::Negativa => "hacia abajo",
            Direccion::Simetrica => "a los dos lados",
        }
    }

    pub fn siguiente(self) -> Direccion {
        match self {
            Direccion::Positiva => Direccion::Negativa,
            Direccion::Negativa => Direccion::Simetrica,
            Direccion::Simetrica => Direccion::Positiva,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Extrusion {
    /// Una figura del contorno.
    pub semilla: u16,
    pub tipo: TipoExtrusion,
    pub direccion: Direccion,
    pub distancia: Q64,
    pub viva: bool,
}

impl Extrusion {
    /// Alturas (z mínima, z máxima) de un saliente (para un corte, ver
    /// [`Croquis::rango_extrusion`]).
    pub fn rango_z(&self) -> (Q64, Q64) {
        let d = self.distancia.abs();
        match self.direccion {
            Direccion::Positiva => (Q64::CERO, d),
            Direccion::Negativa => (-d, Q64::CERO),
            Direccion::Simetrica => (-d.mul(Q64::MEDIO), d - d.mul(Q64::MEDIO)),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorExtrusion {
    /// La figura no forma parte de un contorno cerrado (o se ramifica).
    NoCerrado,
    /// No entran más extrusiones.
    SinLugar,
    /// La distancia tiene que ser mayor que cero.
    Distancia,
}

impl fmt::Display for ErrorExtrusion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorExtrusion::NoCerrado => "la figura no forma un contorno cerrado (sin ramas)",
            ErrorExtrusion::SinLugar => "no entran más extrusiones",
            ErrorExtrusion::Distancia => "la distancia tiene que ser mayor que cero",
        })
    }
}

/// Tramo del recorrido de un contorno.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TramoContorno {
    pub e: u16,
    /// Se recorre de `a` a `b` (si no, al revés).
    pub adelante: bool,
}

fn usable(c: &Croquis, e: u16) -> bool {
    let ent = c.entidades[e as usize];
    ent.viva() && !ent.construccion && matches!(ent.forma, Forma::Linea { .. } | Forma::Arco { .. } | Forma::Circulo { .. })
}

/// Recorre el contorno cerrado que contiene `e`. Devuelve cuántos tramos
/// (`None` si no es cerrado o se ramifica).
pub fn contorno(c: &Croquis, e: u16, out: &mut [TramoContorno; MAX_CONTORNO]) -> Option<usize> {
    if (e as usize) >= c.n_entidades || !usable(c, e) {
        return None;
    }
    if matches!(c.forma(e), Forma::Circulo { .. }) {
        out[0] = TramoContorno { e, adelante: true };
        return Some(1);
    }
    let (inicio, mut punta) = c.extremos(e)?;
    out[0] = TramoContorno { e, adelante: true };
    let mut n = 1;
    let mut actual = e;
    loop {
        if punta == inicio {
            return Some(n);
        }
        // Exactamente otra figura usable con esa punta.
        let mut siguiente = None;
        for f in 0..c.n_entidades as u16 {
            if f == actual || !usable(c, f) {
                continue;
            }
            if let Some((a, b)) = c.extremos(f) {
                if a == punta || b == punta {
                    if siguiente.is_some() {
                        return None; // rama
                    }
                    siguiente = Some((f, a == punta));
                }
            }
        }
        let (f, adelante) = siguiente?;
        if f == e || n >= MAX_CONTORNO {
            return None;
        }
        out[n] = TramoContorno { e: f, adelante };
        n += 1;
        let (a, b) = c.extremos(f)?;
        punta = if adelante { b } else { a };
        actual = f;
    }
}

/// Polígono del contorno (los arcos en tramos de ~6°), en orden de recorrido.
pub fn poligono(c: &Croquis, tramos: &[TramoContorno], out: &mut [Punto2; MAX_POLIGONO]) -> usize {
    let mut n = 0;
    let mut poner = |p: Punto2, out: &mut [Punto2; MAX_POLIGONO]| {
        if n < MAX_POLIGONO {
            out[n] = p;
            n += 1;
        }
    };
    for t in tramos {
        match c.forma(t.e) {
            Forma::Linea { a, b } => poner(if t.adelante { c.p(a) } else { c.p(b) }, out),
            Forma::Circulo { c: cc, r } => {
                for k in 0..60 {
                    poner(c.p(cc).polar(r, Q64::TAU.mul(Q64::de_fraccion(k, 60))), out);
                }
            }
            Forma::Arco { c: cc, .. } => {
                let (ini, barrido) = c.angulos_arco(t.e).unwrap_or((Q64::CERO, Q64::CERO));
                let pasos = (barrido.mul(Q64::de_entero(30)).dividir(Q64::PI).unwrap_or(Q64::UNO).redondear()).clamp(2, 120);
                let r = c.radio(t.e);
                // Sin el último punto (es el primero del tramo siguiente).
                for k in 0..pasos {
                    let f = if t.adelante { Q64::de_fraccion(k, pasos) } else { Q64::UNO - Q64::de_fraccion(k, pasos) };
                    poner(c.p(cc).polar(r, ini + barrido.mul(f)), out);
                }
            }
            _ => {}
        }
    }
    n
}

/// Área con signo de un polígono (positiva = antihorario), en mm².
pub fn area(pts: &[Punto2]) -> Q64 {
    // La suma de las cruces, exacta en 256 bits (Q128); la mitad, a Q64 con un redondeo.
    let mut a = Ancho::CERO;
    for k in 0..pts.len() {
        a = a + pts[k].cruz_ancho(&pts[(k + 1) % pts.len()]);
    }
    Q64(a.a_i128(65))
}

impl Croquis {
    /// ¿La extrusión `i` tiene efecto (viva y con su contorno cerrado)?
    pub fn extrusion_valida(&self, i: usize) -> bool {
        let x = self.extrusiones[i];
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        x.viva && contorno(self, x.semilla, &mut t).is_some()
    }

    /// Extrusión que actúa sobre el contorno de `e`, si hay.
    pub fn extrusion_de(&self, e: u16) -> Option<usize> {
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        let n = contorno(self, e, &mut t)?;
        (0..self.n_extrusiones).find(|&i| self.extrusiones[i].viva && t[..n].iter().any(|x| x.e == self.extrusiones[i].semilla))
    }

    /// Extruye el contorno de `e` (o cambia su extrusión si ya tenía).
    pub fn extruir(&mut self, e: u16, tipo: TipoExtrusion, direccion: Direccion, distancia: Q64) -> Result<usize, ErrorExtrusion> {
        if distancia <= Q64::CERO {
            return Err(ErrorExtrusion::Distancia);
        }
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        contorno(self, e, &mut t).ok_or(ErrorExtrusion::NoCerrado)?;
        let nueva = Extrusion { semilla: e, tipo, direccion, distancia, viva: true };
        if let Some(i) = self.extrusion_de(e) {
            self.extrusiones[i] = nueva;
            return Ok(i);
        }
        // Una casilla libre (muerta o inválida) o una nueva.
        let libre = (0..self.n_extrusiones).find(|&i| !self.extrusiones[i].viva);
        let i = match libre {
            Some(i) => i,
            None if self.n_extrusiones < MAX_EXTRUSIONES => {
                self.n_extrusiones += 1;
                self.n_extrusiones - 1
            }
            None => return Err(ErrorExtrusion::SinLugar),
        };
        self.extrusiones[i] = nueva;
        Ok(i)
    }

    /// Quita la extrusión del contorno de `e` (si tenía).
    pub fn quitar_extrusion(&mut self, e: u16) -> bool {
        match self.extrusion_de(e) {
            Some(i) => {
                self.extrusiones[i].viva = false;
                true
            }
            None => false,
        }
    }

    /// Alturas de la pieza: (z de abajo, z de arriba) de los salientes.
    pub fn alturas_pieza(&self) -> Option<(Q64, Q64)> {
        let mut r: Option<(Q64, Q64)> = None;
        for i in 0..self.n_extrusiones {
            let x = self.extrusiones[i];
            if x.tipo == TipoExtrusion::Saliente && self.extrusion_valida(i) {
                let (lo, hi) = x.rango_z();
                r = Some(match r {
                    None => (lo, hi),
                    Some((a, b)) => (a.min(lo), b.max(hi)),
                });
            }
        }
        r
    }

    /// Alturas (z mínima, z máxima) de la extrusión `i`: un corte va desde
    /// la cara de arriba de la pieza hacia abajo.
    pub fn rango_extrusion(&self, i: usize) -> (Q64, Q64) {
        let x = self.extrusiones[i];
        match x.tipo {
            TipoExtrusion::Saliente => x.rango_z(),
            TipoExtrusion::Corte if self.cortes_por_direccion => x.rango_z(),
            TipoExtrusion::Corte => {
                let arriba = self.alturas_pieza().map_or(Q64::CERO, |(_, hi)| hi);
                (arriba - x.distancia.abs(), arriba)
            }
        }
    }

    /// Renumera las semillas (para `compactar`).
    pub(crate) fn renumerar_semillas(&mut self, viejo: u16, nuevo: u16) {
        for i in 0..self.n_extrusiones {
            if self.extrusiones[i].semilla == viejo {
                self.extrusiones[i].semilla = nuevo;
            }
        }
    }
}

const _: () = assert!(MAX_CONTORNO <= MAX_ENTIDADES);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, pt, q};

    fn rectangulo(c: &mut Croquis, x0: i64, y0: i64, x1: i64, y1: i64) -> u16 {
        let p = [c.agregar_punto(pt(x0, y0)).unwrap(), c.agregar_punto(pt(x1, y0)).unwrap(), c.agregar_punto(pt(x1, y1)).unwrap(), c.agregar_punto(pt(x0, y1)).unwrap()];
        let primera = c.agregar_linea(p[0], p[1], 0).unwrap();
        for i in 1..4 {
            c.agregar_linea(p[i], p[(i + 1) % 4], 0).unwrap();
        }
        primera
    }

    #[test]
    fn contornos_cerrados_abiertos_y_con_ramas() {
        let c = croquis();
        let l = rectangulo(c, 0, 0, 80, 40);
        let mut t = [TramoContorno { e: 0, adelante: true }; MAX_CONTORNO];
        assert_eq!(contorno(c, l + 2, &mut t), Some(4));
        let mut pol = [Punto2::ORIGEN; MAX_POLIGONO];
        let n = poligono(c, &t[..4], &mut pol);
        assert_eq!(n, 4);
        assert_eq!(area(&pol[..n]).abs(), q(3200));
        // Un círculo es un contorno.
        let cc = c.agregar_punto(pt(20, 20)).unwrap();
        let k = c.agregar_circulo(cc, q(5), 0).unwrap();
        assert_eq!(contorno(c, k, &mut t), Some(1));
        // Una línea suelta no.
        let (a, b) = (c.agregar_punto(pt(100, 0)).unwrap(), c.agregar_punto(pt(110, 0)).unwrap());
        let suelta = c.agregar_linea(a, b, 0).unwrap();
        assert_eq!(contorno(c, suelta, &mut t), None);
        // Una rama en una esquina: ya no es un contorno simple.
        let extra = c.agregar_punto(pt(120, 50)).unwrap();
        let esquina = c.extremos(l).unwrap().1;
        c.agregar_linea(esquina, extra, 0).unwrap();
        assert_eq!(contorno(c, l, &mut t), None);
    }

    #[test]
    fn extruir_cambiar_y_alturas() {
        let c = croquis();
        let placa = rectangulo(c, 0, 0, 100, 60);
        let cc = c.agregar_punto(pt(50, 30)).unwrap();
        let agujero = c.agregar_circulo(cc, q(10), 0).unwrap();
        assert_eq!(c.extruir(placa + 1, TipoExtrusion::Saliente, Direccion::Positiva, q(18)), Ok(0));
        assert_eq!(c.extruir(agujero, TipoExtrusion::Corte, Direccion::Positiva, q(18)), Ok(1));
        assert_eq!(c.alturas_pieza(), Some((Q64::CERO, q(18))));
        // Otra figura del mismo contorno cambia la misma extrusión.
        assert_eq!(c.extruir(placa + 3, TipoExtrusion::Saliente, Direccion::Simetrica, q(20)), Ok(0));
        assert_eq!(c.alturas_pieza(), Some((q(-10), q(10))));
        assert_eq!(c.extrusion_de(placa), Some(0));
        // Abrir el contorno la deja sin efecto; quitar libera la casilla.
        let (a, b) = c.extremos(placa + 2).unwrap();
        c.borrar_entidad(placa + 2);
        assert!(!c.extrusion_valida(0));
        assert_eq!(c.alturas_pieza(), None);
        let _ = (a, b);
        assert!(c.quitar_extrusion(agujero));
        assert_eq!(c.extruir(agujero, TipoExtrusion::Corte, Direccion::Negativa, q(5)), Ok(1), "reusa la casilla");
        // Sin pieza, el corte va desde z = 0; con la placa de nuevo, desde su cara de arriba.
        assert_eq!(c.rango_extrusion(1), (q(-5), Q64::CERO));
        let (p1, p2) = (c.extremos(placa + 1).unwrap().1, c.extremos(placa + 3).unwrap().0);
        c.agregar_linea(p1, p2, 0).unwrap();
        assert!(c.extrusion_valida(0), "el contorno se volvió a cerrar");
        assert_eq!(c.rango_extrusion(1), (q(5), q(10)));
        assert_eq!(c.extruir(agujero, TipoExtrusion::Corte, Direccion::Negativa, Q64::CERO), Err(ErrorExtrusion::Distancia));
    }
}
