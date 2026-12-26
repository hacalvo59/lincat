//! La simulación del torno: la barra como un radio por cada muestra a lo largo del eje, y el
//! programa que la va rebajando. Lee el G-code de torno (G18: `X` en diámetro, `Z` por el eje,
//! `I` y `K` del centro del arco, `I` en el radio) y dice qué quedó y si algún rápido (G0)
//! cortó material (un choque).
//!
//! La punta se toma como un punto en la cota programada: el acabado va con el perfil tal cual
//! (el control compensa el radio de la punta), así que la pieza simulada es el perfil. Las
//! cuchillas de ranurar y de tronzar tienen ancho: su filo programado es el del lado del frente
//! y ocupan de `z` a `z − ancho` (los anchos los da quien llama, por el lugar en la torreta).
//!
//! Lo que queda separado del plato se cae: cuando un corte llega al eje (al refrentar o al
//! tronzar), todo lo que está adelante de ese lugar deja de estar en la barra. Después de
//! tronzar, lo que queda es lo que sigue en el plato; la pieza es lo que se cayó.
//!
//! La memoria la da quien llama: un radio por muestra ([`PiezaTorno::muestras`]).

use crate::gcode::{ErrorGcode, Lineas};
use motor::q64::Q64;

/// Lo que se toma por igual al comparar radios (mm).
const TOL: Q64 = Q64::de_fraccion(1, 10_000);
/// Lo que se toma por igual al contar muestras (en muestras: el paso no siempre es exacto en
/// binario, como 0,1).
const CASI: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Cuerdas de un arco, como mucho.
const MAX_CUERDAS: i64 = 4096;

/// La barra en el torno.
pub struct PiezaTorno<'a> {
    radios: &'a mut [Q64],
    /// La z de la primera muestra (el frente del bruto) y la distancia entre muestras.
    z_frente: Q64,
    paso: Q64,
}

/// Lo que pasó al simular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResumenTorno {
    /// Movimientos de corte y rápidos leídos.
    pub cortes: u32,
    pub rapidos: u32,
    /// Rápidos que sacaron material, y la línea del primero.
    pub choques: u32,
    pub primer_choque: Option<u32>,
}

/// Qué impidió simular.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorTorno {
    Lectura(ErrorGcode),
    /// Un arco sin centro (sin I ni K) o de radio cero, en esa línea.
    Arco(u32),
}

impl core::fmt::Display for ErrorTorno {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ErrorTorno::Lectura(e) => write!(f, "{e}"),
            ErrorTorno::Arco(l) => write!(f, "línea {l}: arco sin centro"),
        }
    }
}

impl<'a> PiezaTorno<'a> {
    /// Cuántas muestras hacen falta para una barra de `z_frente` a `z_fondo`, de a `paso`.
    pub fn muestras(z_frente: Q64, z_fondo: Q64, paso: Q64) -> usize {
        if paso <= Q64::CERO || z_frente <= z_fondo {
            return 0;
        }
        ((z_frente - z_fondo) / paso + CASI).piso().max(0) as usize + 1
    }

    /// La barra entera, de `radio`, en las muestras que da quien llama (la primera en
    /// `z_frente`, cada una `paso` más hacia el plato).
    pub fn nueva(radios: &'a mut [Q64], radio: Q64, z_frente: Q64, paso: Q64) -> Self {
        for r in radios.iter_mut() {
            *r = radio;
        }
        Self { radios, z_frente, paso }
    }

    /// La z de la muestra `i`.
    pub fn z(&self, i: usize) -> Q64 {
        self.z_frente - self.paso * Q64::de_entero(i as i64)
    }

    /// El radio que quedó en cada muestra: `(z, radio)`.
    pub fn radios(&self) -> impl Iterator<Item = (Q64, Q64)> + '_ {
        self.radios.iter().enumerate().map(|(i, r)| (self.z(i), *r))
    }

    /// El radio que quedó en la muestra más cercana a `z` (`None` fuera de la barra).
    pub fn radio_en(&self, z: Q64) -> Option<Q64> {
        if z > self.z_frente + TOL {
            return None;
        }
        let i = ((self.z_frente - z) / self.paso + Q64::MEDIO).piso();
        self.radios.get(i as usize).copied()
    }

    /// Las muestras (índices) entre `z_alto` y `z_bajo`.
    fn entre(&self, z_alto: Q64, z_bajo: Q64) -> (usize, usize) {
        let n = self.radios.len() as i64;
        let desde = (-(-((self.z_frente - z_alto) / self.paso - CASI)).piso()).clamp(0, n);
        let hasta = (((self.z_frente - z_bajo) / self.paso + CASI).piso() + 1).clamp(0, n);
        (desde as usize, hasta.max(desde) as usize)
    }

    /// Pasa la cuchilla de ancho `ancho` con el filo de `(za, ra)` a `(zb, rb)` en recto.
    /// Devuelve si sacó material.
    fn barrer(&mut self, za: Q64, ra: Q64, zb: Q64, rb: Q64, ancho: Q64) -> bool {
        let (z_alto, z_bajo) = (za.max(zb), za.min(zb) - ancho);
        let (desde, hasta) = self.entre(z_alto, z_bajo);
        let mut saco = false;
        for i in desde..hasta {
            let zi = self.z(i);
            // Las posiciones del filo que tapan zi: z entre zi y zi + ancho.
            let (lo, hi) = (zi.max(za.min(zb)), (zi + ancho).min(za.max(zb)));
            if lo > hi + TOL {
                continue;
            }
            let r_en = |z: Q64| if (zb - za).abs() <= Q64::de_fraccion(1, 1_000_000) { ra.min(rb) } else { ra + (rb - ra).mul_div(z - za, zb - za) };
            let r = r_en(lo).min(r_en(hi)).max(Q64::CERO);
            if r < self.radios[i] - TOL {
                saco = true;
            }
            if r < self.radios[i] {
                self.radios[i] = r;
            }
        }
        // Lo que quedó adelante de un corte hasta el eje se cae.
        if let Some(i) = (desde..hasta).rev().find(|&i| self.radios[i] <= Q64::CERO) {
            for r in self.radios[..i].iter_mut() {
                *r = Q64::CERO;
            }
        }
        saco
    }

    /// Simula el programa. `anchos`: el ancho de cuchilla de cada lugar de la torreta que lo
    /// tiene (el resto, punta).
    pub fn simular(&mut self, texto: &[u8], anchos: &[(u32, Q64)]) -> Result<ResumenTorno, ErrorTorno> {
        let mut res = ResumenTorno::default();
        // Arranca lejos: afuera de la barra y adelante.
        let lejos = self.radios.iter().fold(Q64::CERO, |a, r| a.max(*r)) + Q64::de_entero(10);
        let (mut z, mut r) = (self.z_frente + Q64::de_entero(10), lejos);
        let mut modo = 0u8;
        let mut ancho = Q64::CERO;
        for l in Lineas::nuevo(texto) {
            let l = l.map_err(ErrorTorno::Lectura)?;
            for g in l.codigos(b'G') {
                let g = g.piso();
                if (0..=3).contains(&g) {
                    modo = g as u8;
                }
            }
            if let Some(t) = l.valor(b'T') {
                let lugar = (t.piso() / 100) as u32;
                ancho = anchos.iter().find(|(n, _)| *n == lugar).map_or(Q64::CERO, |(_, a)| *a);
            }
            let (nx, nz) = (l.valor(b'X'), l.valor(b'Z'));
            if nx.is_none() && nz.is_none() {
                continue;
            }
            let (zb, rb) = (nz.unwrap_or(z), nx.map_or(r, |x| x.mul(Q64::MEDIO)));
            match modo {
                0 => {
                    res.rapidos += 1;
                    if self.barrer(z, r, zb, rb, ancho) {
                        res.choques += 1;
                        res.primer_choque.get_or_insert(l.numero_linea);
                    }
                }
                1 => {
                    res.cortes += 1;
                    self.barrer(z, r, zb, rb, ancho);
                }
                _ => {
                    res.cortes += 1;
                    let (i, k) = (l.valor(b'I'), l.valor(b'K'));
                    if i.is_none() && k.is_none() {
                        return Err(ErrorTorno::Arco(l.numero_linea));
                    }
                    let (cz, cr) = (z + k.unwrap_or(Q64::CERO), r + i.unwrap_or(Q64::CERO));
                    let radio = ((z - cz) * (z - cz) + (r - cr) * (r - cr)).raiz();
                    if radio <= Q64::de_fraccion(1, 1_000_000) {
                        return Err(ErrorTorno::Arco(l.numero_linea));
                    }
                    // En (z, r): G3 antihorario, G2 horario.
                    let a0 = Q64::atan2(r - cr, z - cz);
                    let mut barrido = Q64::atan2(rb - cr, zb - cz) - a0;
                    if modo == 3 {
                        while barrido <= Q64::CERO {
                            barrido += Q64::TAU;
                        }
                    } else {
                        while barrido >= Q64::CERO {
                            barrido -= Q64::TAU;
                        }
                    }
                    let n = (-(-(radio.mul(barrido.abs()) / self.paso)).piso()).clamp(1, MAX_CUERDAS);
                    let (mut pz, mut pr) = (z, r);
                    for j in 1..=n {
                        let (qz, qr) = if j == n {
                            (zb, rb)
                        } else {
                            let (s, c) = (a0 + barrido.mul_div(Q64::de_entero(j), Q64::de_entero(n))).sin_cos();
                            (cz + radio * c, cr + radio * s)
                        };
                        self.barrer(pz, pr, qz, qr, ancho);
                        (pz, pr) = (qz, qr);
                    }
                }
            }
            (z, r) = (zb, rb);
        }
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    #[test]
    fn la_barra_rebajada_y_el_choque() {
        let paso = Q64::de_fraccion(1, 10);
        let n = PiezaTorno::muestras(q(1), q(-30), paso);
        assert_eq!(n, 311);
        let mut buf = std::vec![Q64::CERO; n];
        let mut p = PiezaTorno::nueva(&mut buf, q(10), q(1), paso);
        let prog = b"G0 X22 Z2\nG0 X16\nG1 Z-20 F0.2\nG1 X22\nG0 Z2\nG0 X0\nG1 Z0\nG3 X10 Z-5 I0 K-5\n";
        let res = p.simular(prog, &[]).unwrap();
        assert_eq!((res.choques, res.cortes, res.rapidos), (0, 4, 4));
        assert_eq!(p.radio_en(q(-10)), Some(q(8)));
        assert_eq!(p.radio_en(q(-25)), Some(q(10)));
        assert_eq!(p.radio_en(Q64::MEDIO), Some(q(0)), "adelante de la cara no queda nada");
        // El arco: centro en (-5, 0), radio 5: a z = -1, r = 3.
        assert!((p.radio_en(q(-1)).unwrap() - q(3)).abs() < Q64::de_fraccion(2, 100));
        // Un rápido que entra en el material.
        let res = p.simular(b"G0 X30\nG0 Z-25\nG0 X10\n", &[]).unwrap();
        assert_eq!((res.choques, res.primer_choque), (1, Some(3)));
    }

    #[test]
    fn la_cuchilla_con_ancho() {
        let paso = Q64::de_fraccion(1, 10);
        let mut buf = std::vec![Q64::CERO; PiezaTorno::muestras(q(0), q(-40), paso)];
        let mut p = PiezaTorno::nueva(&mut buf, q(10), q(0), paso);
        p.simular(b"T0202\nG0 X22 Z-10\nG1 X12 F0.1\nG0 X22\n", &[(2, q(3))]).unwrap();
        assert_eq!(p.radio_en(q(-10)), Some(q(6)));
        assert_eq!(p.radio_en(q(-13)), Some(q(6)));
        assert_eq!(p.radio_en(Q64::de_fraccion(-133, 10)), Some(q(10)), "pasado el ancho, entero");
        assert_eq!(p.radio_en(Q64::de_fraccion(-97, 10)), Some(q(10)));
        // Tronzar: lo de adelante se cae, lo de atrás sigue en el plato.
        p.simular(b"G0 X22 Z-30\nG1 X0 F0.1\nG0 X22\n", &[(2, q(3))]).unwrap();
        assert_eq!(p.radio_en(q(-20)), Some(q(0)));
        assert_eq!(p.radio_en(q(-35)), Some(q(10)));
    }
}
