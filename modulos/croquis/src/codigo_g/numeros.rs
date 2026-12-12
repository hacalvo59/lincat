//! Los decimales del código G: escribir números es la acción del tensor de texto (LA-NORMA), y el
//! redondeo, a 4 decimales, vive acá. Y cuántas cuerdas lleva una elipse (el código G no la tiene).

use core::fmt::Write;
use motor::q64::Q64;

/// La flecha máxima de una cuerda de elipse: 1 µm (crudo Q64).
const FLECHA: i128 = Q64::de_fraccion(1, 1000).0;

/// Un número en mm (crudo Q64) con 4 decimales: la escritura del motor, con un solo redondeo y
/// la guarda de los empates (la mitad, lejos del cero).
pub(super) fn mm4<W: Write>(out: &mut W, v: i128) -> core::fmt::Result {
    let mut b = [0u8; 48];
    out.write_str(Q64(v).escribir(4, &mut b))
}

/// Un número en mm sin decimales de más (para comentarios y el avance).
pub(super) fn corto<W: Write>(out: &mut W, v: i128) -> core::fmt::Result {
    let mut b = [0u8; 48];
    out.write_str(Q64(v).escribir_corto(4, &mut b))
}

/// Raíz entera (piso).
fn raiz(v: u128) -> u128 {
    if v < 2 {
        return v;
    }
    let mut x = 1u128 << (128 - v.leading_zeros()).div_ceil(2);
    loop {
        let y = (x + v / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// Cuántas casillas de la vuelta caben en una cuerda de flecha ≤ 1 µm con radio `r`:
/// θ = √(8·flecha/r) radianes, en casillas θ·2880/π (π² ≈ 98 696 044 / 10⁷). `r` en crudo Q64.
pub(super) fn casillas_por_cuerda(r: i128) -> i64 {
    let k2 = 8 * FLECHA * 2880 * 2880 * 10_000_000 / (r.max(1).saturating_mul(98_696_044));
    (raiz(k2.max(1) as u128) as i64).max(1)
}

/// Escribe en un búfer fijo.
pub(super) struct Fijo<'a> {
    pub b: &'a mut [u8],
    pub n: usize,
}

impl Write for Fijo<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let s = s.as_bytes();
        if self.n + s.len() > self.b.len() {
            return Err(core::fmt::Error);
        }
        self.b[self.n..self.n + s.len()].copy_from_slice(s);
        self.n += s.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use motor::q64::Q64;

    fn texto(f: impl Fn(&mut std::string::String)) -> std::string::String {
        let mut t = std::string::String::new();
        f(&mut t);
        t
    }

    #[test]
    fn los_numeros_a_4_decimales() {
        let s = |v: i128| texto(|t| mm4(t, v).unwrap());
        assert_eq!(s(Q64::de_entero(12).0), "12.0000");
        assert_eq!(s(-Q64::de_fraccion(29, 2).0), "-14.5000");
        assert_eq!(s(Q64::de_fraccion(1, 3).0), "0.3333");
        assert_eq!(s(-(1 << 10)), "0.0000", "sin «-0»");
        let c = |v: i128| texto(|t| corto(t, v).unwrap());
        assert_eq!(c(Q64::de_entero(1200).0), "1200");
        assert_eq!(c(Q64::de_fraccion(1601, 2).0), "800.5");
    }

    #[test]
    fn la_cuerda_de_la_elipse() {
        // Con R10: θ = √(8·0,001/10) = 0,02828 rad = 25,9 casillas.
        assert_eq!(casillas_por_cuerda(Q64::de_entero(10).0), 25);
        assert!(casillas_por_cuerda(Q64::de_entero(1000).0) < casillas_por_cuerda(Q64::de_entero(1).0));
    }
}
