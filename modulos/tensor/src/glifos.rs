//! **La carga «glifo → forma»** (id `GLIFO`, 0x74): los comandos de una letra de la fuente
//! vectorial (`M` mover, `L` recta, `A` arco de elipse, `D` punto), tal cual están escritos, a
//! tramos en Q64. Cada trazo continuo es una forma abierta; el punto es un tramo quieto (en la
//! madera, una bajada). Los arcos van como `ElipseTabla`: leen la tabla de un octavo con el dado
//! del plano (los ángulos de la fuente, en 1/16 de grado, son casillas exactas); las puntas y el
//! largo salen de la misma tabla. Lo pesado (la raíz de los largos) vive solo acá, una vez.
//!
//! Las unidades de la fuente son 1/16 de unidad sobre una caja de 32, con la y hacia abajo y los
//! ángulos en 1/16 de grado. La escala es un corrimiento de bits: una subunidad vale
//! 2^(`correr` − 32) mm (con `correr` = 27, 1/32 mm: la mayúscula mide 10 mm). La y se da vuelta
//! sobre la línea base `base` (en subunidades). Un tick es 1 µm de camino.
//!
//! Sin alloc: los tramos y los trazos van a búferes que da quien carga.

use crate::canales::{en_vuelta, Tramo, VUELTA};
use motor::q64::{Punto2, Q64};

/// Un trazo continuo: los tramos `ini .. ini + n` de la carga y su largo en ticks. Un punto (`D`)
/// es un trazo de un tramo quieto, con su radio.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Trazo {
    pub ini: usize,
    pub n: usize,
    pub largo: i64,
    pub punto: bool,
    pub radio: Q64,
}

/// Lo que no entra.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Error {
    SinLugarTramos,
    SinLugarTrazos,
}

/// Dos puntas a menos de esto (en Q64: 2⁻²⁰ mm) son la misma: el arco que arranca donde terminó
/// la recta (el seno y el coseno de la tabla dejan unas unidades de 2⁻³² de diferencia).
/// Dos puntas a menos de 2⁻²⁰ mm se tocan (en Q64).
const PEGADO: i128 = 1 << 44;

/// La carga de una o más letras.
pub struct CargaGlifos<'a> {
    tramos: &'a mut [Tramo],
    trazos: &'a mut [Trazo],
    /// La tabla de un octavo (`canales::cargar_octavo`) y su número entre las tablas de lectura.
    octavo: &'a [Punto2],
    tabla: u8,
    nt: usize,
    nz: usize,
    correr: u32,
    base: i64,
    /// Corrimiento de la letra (subunidades).
    letra: i64,
    pluma: Punto2,
    /// Dónde termina el trazo abierto (None: no hay).
    fin: Option<Punto2>,
    error: Option<Error>,
}


/// Largo de a a b en Q64.
fn largo(a: Punto2, b: Punto2) -> i128 {
    // La longitud exacta (los cuadrados de un Q64 no entran en 128 bits: van en 256).
    (b - a).longitud().0
}

/// Q64 en mm → ticks de 1 µm (redondeado, al menos 1).
fn ticks(l: i128) -> i64 {
    ((l.saturating_mul(1000) + (1 << 63)) >> 64).max(1) as i64
}

/// El punto de la elipse en la casilla `k` de la vuelta (lo mismo que lee la Forma).
fn en_elipse(octavo: &[Punto2], c: Punto2, rx: Q64, ry: Q64, k: i64) -> Punto2 {
    let (co, s) = en_vuelta(octavo, k.rem_euclid(VUELTA));
    Punto2::new(c.x + rx * Q64(co), c.y + ry * Q64(s))
}

fn pegados(a: Punto2, b: Punto2) -> bool {
    (a.x.0 - b.x.0).abs() <= PEGADO && (a.y.0 - b.y.0).abs() <= PEGADO
}

impl<'a> CargaGlifos<'a> {
    pub fn nueva(tramos: &'a mut [Tramo], trazos: &'a mut [Trazo], octavo: &'a [Punto2], tabla: u8, correr: u32, base: i64) -> Self {
        CargaGlifos { tramos, trazos, octavo, tabla, nt: 0, nz: 0, correr, base, letra: 0, pluma: Punto2::ORIGEN, fin: None, error: None }
    }

    /// La letra que sigue arranca corrida `x` subunidades.
    pub fn letra(&mut self, x: i64) {
        self.letra = x;
        self.fin = None;
    }

    /// Un número de la fuente (subunidades de 2^(correr − 32) mm) → Q64.
    fn q(&self, v: i64) -> Q64 {
        Q64((v as i128) << (self.correr + 32))
    }

    /// Un punto de la fuente → el plano (y hacia arriba, la base en 0).
    fn plano(&self, x: i32, y: i32) -> Punto2 {
        Punto2::new(self.q(x as i64 + self.letra), self.q(self.base - y as i64))
    }

    fn empujar(&mut self, inicio: Punto2, tramo: impl FnOnce(i64) -> (Tramo, i64), fin: Punto2, punto: Option<Q64>) {
        if self.error.is_some() {
            return;
        }
        let seguir = punto.is_none() && self.fin.is_some_and(|f| pegados(f, inicio)) && self.nz > 0 && !self.trazos[self.nz - 1].punto;
        if !seguir {
            if self.nz == self.trazos.len() {
                self.error = Some(Error::SinLugarTrazos);
                return;
            }
            self.trazos[self.nz] = Trazo { ini: self.nt, n: 0, largo: 0, punto: punto.is_some(), radio: punto.unwrap_or(Q64::CERO) };
            self.nz += 1;
        }
        if self.nt == self.tramos.len() {
            self.error = Some(Error::SinLugarTramos);
            return;
        }
        let z = &mut self.trazos[self.nz - 1];
        let (t, n) = tramo(z.largo);
        self.tramos[self.nt] = t;
        self.nt += 1;
        z.n += 1;
        z.largo += n;
        self.fin = if punto.is_some() { None } else { Some(fin) };
    }

    /// Un comando de la fuente (como lo da `comandos_caracter`).
    pub fn comando(&mut self, cmd: u8, v: [i32; 6]) {
        match cmd {
            b'M' => self.pluma = self.plano(v[0], v[1]),
            b'L' => {
                let (a, b) = (self.pluma, self.plano(v[0], v[1]));
                let n = ticks(largo(a, b));
                self.empujar(a, |t0| (Tramo::Recta { a, b, t0, n }, n), b, None);
                self.pluma = b;
            }
            b'A' => {
                let c = self.plano(v[0], v[1]);
                let (rx, ry) = (self.q(v[2] as i64), self.q(v[3] as i64));
                // Con la y dada vuelta, el ángulo cambia de signo; las casillas son de 1/16 de
                // grado, la unidad de la fuente: el arco arranca y termina en casillas exactas.
                let (a0, barrido) = (-(v[4] as i64), -((v[5] - v[4]) as i64));
                let o = self.octavo;
                let (ini, fin) = (en_elipse(o, c, rx, ry, a0), en_elipse(o, c, rx, ry, a0 + barrido));
                // El largo: la suma de las cuerdas entre casillas, que es lo que lee la Forma.
                let (mut l, mut p) = (0i128, ini);
                let paso = if barrido < 0 { -1 } else { 1 };
                for j in 1..=barrido.abs() {
                    let q = en_elipse(o, c, rx, ry, a0 + paso * j);
                    l += largo(p, q);
                    p = q;
                }
                let n = ticks(l);
                let tabla = self.tabla;
                self.empujar(ini, |t0| (Tramo::elipse_tabla(c, rx, ry, tabla, a0, barrido, t0, n), n), fin, None);
                self.pluma = fin;
            }
            b'D' => {
                let p = self.plano(v[0], v[1]);
                let r = self.q(v[2] as i64);
                self.empujar(p, |t0| (Tramo::Recta { a: p, b: p, t0, n: 1 }, 1), p, Some(r));
            }
            _ => {}
        }
    }

    /// Lo cargado: (tramos, trazos).
    pub fn hecho(self) -> Result<(&'a [Tramo], &'a [Trazo]), Error> {
        if let Some(e) = self.error {
            return Err(e);
        }
        Ok((&self.tramos[..self.nt], &self.trazos[..self.nz]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canales::Forma;

    #[test]
    fn la_u_es_un_trazo_y_cierra_en_sus_puntas() {
        // La «U» de la fuente: recta, medio arco de elipse, recta (un solo trazo continuo).
        let mut tr = [Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 }; 8];
        let mut tz = [Trazo::default(); 4];
        let mut oct = [Punto2::ORIGEN; crate::canales::OCTAVO as usize + 1];
        crate::canales::cargar_octavo(&mut oct).unwrap();
        let mut c = CargaGlifos::nueva(&mut tr, &mut tz, &oct, 0, 27, 400);
        let s = |v: f64| (v * 16.0) as i32;
        c.comando(b'M', [s(2.0), s(5.0), 0, 0, 0, 0]);
        c.comando(b'L', [s(2.0), s(19.0), 0, 0, 0, 0]);
        c.comando(b'A', [s(7.5), s(19.0), s(5.5), s(6.0), s(180.0), 0]);
        c.comando(b'L', [s(13.0), s(5.0), 0, 0, 0, 0]);
        let (tramos, trazos) = c.hecho().unwrap();
        assert_eq!(trazos.len(), 1, "un solo trazo");
        let f = Forma { tramos, largo: trazos[0].largo, cerrada: false };
        let tablas: [&[Punto2]; 1] = [&oct];
        // Arriba a la izquierda (2, 20 unidades sobre la base) y arriba a la derecha (13, 20).
        // Subunidades de la fuente a 2^(27 − 32) mm, en Q64.
        let u = |v: i64| Q64(((v * 16) as i128) << (27 + 32));
        assert_eq!(f.punto(0, &tablas), Punto2::new(u(2), u(20)));
        assert_eq!(f.punto(f.largo, &tablas), Punto2::new(u(13), u(20)));
        // El fondo del arco: (7,5; 0) unidades sobre la base, en el medio del arco.
        let Tramo::ElipseTabla { t0, n, .. } = tramos[1] else { panic!() };
        let fondo = f.punto(t0 + n / 2, &tablas);
        // A 2⁻¹⁰ mm como mucho (2⁵⁴ en crudo Q64): 7,5 unidades son 15·8 subunidades.
        let x = Q64(((15 * 8) as i128) << (27 + 32));
        assert!((fondo.x.0 - x.0).abs() < 1 << 54 && fondo.y.0.abs() < 1 << 54, "{fondo:?}");
    }
}
