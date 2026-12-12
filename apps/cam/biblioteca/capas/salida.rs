//! **Las salidas del proceso por capas**: el código W (el cubo en texto, para el CNC propio) y el
//! código G (el tensor de texto lee el cubo, cara por cara, en el orden del proceso, con la
//! herramienta del setup si la hay). Sin asignación dinámica: los búferes los da quien escribe.

use croquis::codigo_g::{self, Pasadas, Resumen};
use croquis::codigo_w::{self, Programa};
use croquis::cubo::{cargar, Buferes, ErrorCarga};
use croquis::Croquis;
use motor::q64::Punto2;
use tensor::secuencia::Pedazo;

/// Cuántos carriles puede escribir el código G de una vez (uno por entidad, como mucho).
const MAX_CARRILES: usize = super::espacio::CARRILES;

/// Lo que no se pudo escribir.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorSalida {
    Carga(ErrorCarga),
    /// Más puntos o carriles que los búferes.
    SinLugar,
    Texto,
}

impl core::fmt::Display for ErrorSalida {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            ErrorSalida::Carga(e) => write!(f, "el croquis no se pudo cargar en el cubo ({e:?})"),
            ErrorSalida::SinLugar => f.write_str("el dibujo tiene más puntos o recorridos de los que caben"),
            ErrorSalida::Texto => f.write_str("el programa no entra donde se escribe"),
        }
    }
}

/// Escribir texto en una porción de bytes; si no entra, falla y `lleno` lo dice.
pub struct EnBytes<'a> {
    pub buf: &'a mut [u8],
    pub n: usize,
    pub lleno: bool,
}

impl<'a> EnBytes<'a> {
    pub fn nuevo(buf: &'a mut [u8]) -> EnBytes<'a> {
        EnBytes { buf, n: 0, lleno: false }
    }
}

impl core::fmt::Write for EnBytes<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let b = s.as_bytes();
        if self.n + b.len() > self.buf.len() {
            self.lleno = true;
            return Err(core::fmt::Error);
        }
        self.buf[self.n..self.n + b.len()].copy_from_slice(b);
        self.n += b.len();
        Ok(())
    }
}

/// **El código W** del croquis y su programa.
pub fn escribir_w<W: core::fmt::Write>(c: &Croquis, prog: &Programa, out: &mut W) -> core::fmt::Result {
    codigo_w::escribir(c, prog, out)
}

/// **El código G**: carga el croquis en el cubo (`b`, y `puntos` para la tabla de sus puntos) y lo
/// escribe; con `pasadas`, los vaciados con herramienta van con sus pasadas (si no, el borde).
pub fn escribir_g<W: core::fmt::Write>(c: &Croquis, prog: &Programa, octavo: &[Punto2], b: &mut Buferes, puntos: &mut [Punto2], pasadas: Option<&mut dyn Pasadas>, out: &mut W) -> Result<Resumen, ErrorSalida> {
    let h = cargar(c, octavo, b).map_err(ErrorSalida::Carga)?;
    if puntos.len() < c.n_puntos || h.carriles > MAX_CARRILES {
        return Err(ErrorSalida::SinLugar);
    }
    // Los puntos del croquis a la tabla que lee el tensor.
    for (i, p) in c.puntos[..c.n_puntos].iter().enumerate() {
        puntos[i] = p.p;
    }
    let tablas: [&[Punto2]; 4] = [&puntos[..c.n_puntos], octavo, &b.radios[..h.radios], &b.texto[..h.texto]];
    let mut refs: [&[Pedazo]; MAX_CARRILES] = [&[]; MAX_CARRILES];
    for (k, ca) in b.carriles[..h.carriles].iter().enumerate() {
        refs[k] = &b.pedazos[ca.ini..ca.ini + ca.n];
    }
    codigo_g::escribir_con(prog, &b.carriles[..h.carriles], &refs[..h.carriles], &tablas, pasadas, out).map_err(|_| ErrorSalida::Texto)
}
