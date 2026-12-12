//! **Lectura y escritura decimal exactas de Q64** (para el G-code, el DXF y el código W): sin
//! pasar por floats. Hasta 20 decimales (2⁻⁶⁴ son 5,4·10⁻²⁰); el resto se redondea.

use super::ancho::U256;
use super::{con_signo, Q64, FRAC};

/// Los decimales de la guarda de los empates (ver [`Q64::escribir`]).
pub const GUARDA: u32 = 12;

/// 10^n para n ≤ 20.
const fn pot10(n: u32) -> u128 {
    let mut p = 1u128;
    let mut i = 0;
    while i < n {
        p *= 10;
        i += 1;
    }
    p
}

impl Q64 {
    /// Lee un decimal ("−12.3456", "+.5", "7"). Hasta 20 decimales; el resto se redondea.
    /// `None` si no es un número o no entra en el rango (±2⁶²).
    pub fn leer(texto: &[u8]) -> Option<Q64> {
        let mut i = 0;
        let negativo = match texto.first() {
            Some(b'-') => {
                i = 1;
                true
            }
            Some(b'+') => {
                i = 1;
                false
            }
            _ => false,
        };
        let (mut entero, mut frac, mut decimales, mut digitos) = (0u128, 0u128, 0u32, 0);
        let (mut punto, mut redondeo_hecho) = (false, false);
        while i < texto.len() {
            match texto[i] {
                b'0'..=b'9' => {
                    let d = (texto[i] - b'0') as u128;
                    digitos += 1;
                    if !punto {
                        entero = entero * 10 + d;
                        if entero > 1u128 << 62 {
                            return None;
                        }
                    } else if decimales < 20 {
                        frac = frac * 10 + d;
                        decimales += 1;
                    } else if !redondeo_hecho {
                        // El primer dígito descartado decide el redondeo.
                        if d >= 5 {
                            frac += 1;
                        }
                        redondeo_hecho = true;
                    }
                }
                b'.' if !punto => punto = true,
                _ => return None,
            }
            i += 1;
        }
        if digitos == 0 {
            return None;
        }
        // La fracción en Q64: frac · 2⁶⁴ / 10^decimales, redondeada.
        let f = U256::corrido(frac, FRAC).dividir_redondeo(pot10(decimales))?;
        let m = (entero << FRAC).checked_add(f)?;
        Some(Q64(con_signo(m, negativo)))
    }

    /// Escribe el número con `decimales` cifras (0..=20), redondeado, en `buf`. Sin "-0".
    ///
    /// **Los empates:** con menos de [`GUARDA`] decimales se redondea en dos pasos: primero a
    /// `GUARDA` decimales y después a los pedidos (las mitades se alejan del cero). Una medida
    /// que es una mitad exacta (107,5 con 0 decimales) suele llegar por senos, cosenos y
    /// productos unos ulps por debajo o por encima; sin la guarda, ese ruido de 10⁻¹⁷ mm
    /// decidiría el lado. Con la guarda, todo lo que está a menos de 5·10⁻¹³ de la mitad se
    /// escribe como la mitad: muy por encima del ruido del Q64, muy por debajo de cualquier medida.
    pub fn escribir(self, decimales: u32, buf: &mut [u8; 48]) -> &str {
        let decimales = decimales.min(20);
        let m = self.0.unsigned_abs();
        let (mut entero, f) = (m >> FRAC, m & ((1u128 << FRAC) - 1));
        let p = pot10(decimales);
        // La fracción a 10^d: f · 10^d / 2⁶⁴ redondeada; con menos decimales que la guarda,
        // pasando antes por 10^GUARDA.
        let (fino, p_fino) = if decimales < GUARDA { (GUARDA, pot10(GUARDA)) } else { (decimales, p) };
        let mut fd = match U256::mul(f, p_fino).corrido_redondeo(FRAC) {
            Some(v) => v,
            None => 0,
        };
        if fino > decimales {
            let paso = pot10(fino - decimales);
            fd = (fd + paso / 2) / paso;
        }
        if fd == p {
            entero += 1;
            fd = 0;
        }
        let negativo = self.0 < 0 && (entero != 0 || fd != 0);
        let mut tmp = [0u8; 48];
        let mut n = 0;
        for _ in 0..decimales {
            tmp[n] = b'0' + (fd % 10) as u8;
            fd /= 10;
            n += 1;
        }
        if decimales > 0 {
            tmp[n] = b'.';
            n += 1;
        }
        loop {
            tmp[n] = b'0' + (entero % 10) as u8;
            entero /= 10;
            n += 1;
            if entero == 0 {
                break;
            }
        }
        if negativo {
            tmp[n] = b'-';
            n += 1;
        }
        for k in 0..n {
            buf[k] = tmp[n - 1 - k];
        }
        core::str::from_utf8(&buf[..n]).unwrap_or("")
    }

    /// **El decimal más corto que vuelve al mismo Q64** al leerlo (para guardar datos: un
    /// archivo o el código W). 0,1 sale "0.1"; un valor calculado sale con las cifras que necesite
    /// (hasta 20). Leer lo escrito da el mismo número, bit a bit.
    pub fn escribir_justo(self, buf: &mut [u8; 48]) -> &str {
        let mut d = 0;
        while d < 20 {
            let mut prueba = [0u8; 48];
            let n = self.escribir_corto(d, &mut prueba).len();
            if Q64::leer(&prueba[..n]) == Some(self) {
                break;
            }
            d += 1;
        }
        self.escribir_corto(d, buf)
    }

    /// Como `escribir`, sin ceros finales ni punto de más ("12.500" → "12.5").
    pub fn escribir_corto(self, decimales: u32, buf: &mut [u8; 48]) -> &str {
        let n = self.escribir(decimales, buf).len();
        let mut fin = n;
        if buf[..n].contains(&b'.') {
            while fin > 0 && buf[fin - 1] == b'0' {
                fin -= 1;
            }
            if fin > 0 && buf[fin - 1] == b'.' {
                fin -= 1;
            }
        }
        core::str::from_utf8(&buf[..fin]).unwrap_or("")
    }
}
