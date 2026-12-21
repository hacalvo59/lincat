//! El reloj de la simulación: reproducir y pausar, la velocidad, el tiempo y lo que pide cada
//! control. La app llama a `avanzar(dt)` con el tiempo real transcurrido y lee `tiempo_ms()`.
//! Determinista y sin floats.
//!
//! Los controles (inicio, reproducir o pausa, detener, paso, la barra que se arrastra, el
//! tiempo y la velocidad) son de la app, con las piezas del catálogo: en el CAM,
//! `apps/cam/aplicacion/src/reproduccion.rs`. La barra que se dibujaba a mano acá se fue
//! (2026-12-21).

/// El alto de la barra de los controles.
pub const ALTO_REPRODUCCION: u32 = 44;

/// Velocidades disponibles (numerador, denominador).
pub const VELOCIDADES: [(u32, u32); 9] = [(1, 4), (1, 2), (1, 1), (2, 1), (4, 1), (8, 1), (16, 1), (32, 1), (64, 1)];

/// Lo que pidió el usuario y la app tiene que resolver.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionReproduccion {
    /// Volvió al inicio (tiempo 0).
    AlInicio,
    Reproducir,
    Pausar,
    /// Pausa y vuelve al inicio.
    Detener,
    /// Avanzar al próximo movimiento (la app sabe dónde empieza).
    Paso,
    /// El usuario movió la barra: nuevo tiempo.
    IrA(u64),
}

pub struct Reproduccion {
    reproduciendo: bool,
    velocidad: usize,
    tiempo_ms: u64,
    total_ms: u64,
    /// Resto de nanosegundos (×velocidad) que no llegó a un milisegundo.
    resto_ns: u64,
}

impl Default for Reproduccion {
    fn default() -> Self {
        Self::nueva()
    }
}

impl Reproduccion {
    pub const fn nueva() -> Self {
        Self { reproduciendo: false, velocidad: 2, tiempo_ms: 0, total_ms: 0, resto_ns: 0 }
    }

    pub const fn reproduciendo(&self) -> bool {
        self.reproduciendo
    }
    pub const fn tiempo_ms(&self) -> u64 {
        self.tiempo_ms
    }
    pub const fn total_ms(&self) -> u64 {
        self.total_ms
    }
    pub const fn velocidad(&self) -> (u32, u32) {
        VELOCIDADES[self.velocidad]
    }

    /// Duración del programa (al cargar o reinterpretar).
    pub fn fijar_total(&mut self, ms: u64) {
        self.total_ms = ms;
        self.tiempo_ms = self.tiempo_ms.min(ms);
    }

    pub fn fijar_tiempo(&mut self, ms: u64) {
        self.tiempo_ms = ms.min(self.total_ms);
        self.resto_ns = 0;
    }

    pub fn reproducir(&mut self) {
        if self.tiempo_ms >= self.total_ms {
            self.tiempo_ms = 0;
        }
        self.reproduciendo = self.total_ms > 0;
    }

    pub fn pausar(&mut self) {
        self.reproduciendo = false;
    }

    /// Una velocidad más lenta (en la más lenta, queda).
    pub fn mas_lento(&mut self) {
        self.velocidad = self.velocidad.saturating_sub(1);
    }

    /// Una velocidad más rápida (en la más rápida, queda).
    pub fn mas_rapido(&mut self) {
        self.velocidad = (self.velocidad + 1).min(VELOCIDADES.len() - 1);
    }

    /// Avanza el reloj `dt_ns` de tiempo real. Devuelve `true` si cambió.
    /// Al llegar al final se pausa solo.
    pub fn avanzar(&mut self, dt_ns: u64) -> bool {
        if !self.reproduciendo {
            return false;
        }
        let (num, den) = self.velocidad();
        let ns = self.resto_ns + dt_ns.saturating_mul(num as u64) / den as u64;
        self.resto_ns = ns % 1_000_000;
        let antes = self.tiempo_ms;
        self.tiempo_ms = (self.tiempo_ms + ns / 1_000_000).min(self.total_ms);
        if self.tiempo_ms >= self.total_ms {
            self.reproduciendo = false;
        }
        self.tiempo_ms != antes || !self.reproduciendo
    }
}

/// La velocidad «x2» o «x1/4» en `b` (`x` es la letra de adelante). Devuelve el largo.
pub fn escribir_vel(x: u8, num: u32, den: u32, b: &mut [u8; 8]) -> usize {
    b[0] = x;
    let mut n = 1;
    let mut d = [0u8; 4];
    let k = rustgraph_texto::u32_a_dec(num, &mut d);
    b[n..n + k].copy_from_slice(&d[..k]);
    n += k;
    if den > 1 {
        b[n] = b'/';
        n += 1;
        let k = rustgraph_texto::u32_a_dec(den, &mut d);
        b[n..n + k].copy_from_slice(&d[..k]);
        n += k;
    }
    n
}

/// "m:ss.d / m:ss.d" en `b`. Devuelve el largo.
pub fn formatear_tiempo(actual_ms: u64, total_ms: u64, b: &mut [u8; 48]) -> usize {
    fn uno(ms: u64, b: &mut [u8], mut n: usize) -> usize {
        let min = ms / 60_000;
        let seg = (ms / 1000) % 60;
        let dec = (ms / 100) % 10;
        let mut d = [0u8; 12];
        let k = rustgraph_texto::u32_a_dec(min.min(u32::MAX as u64) as u32, &mut d);
        b[n..n + k].copy_from_slice(&d[..k]);
        n += k;
        b[n] = b':';
        b[n + 1] = b'0' + (seg / 10) as u8;
        b[n + 2] = b'0' + (seg % 10) as u8;
        b[n + 3] = b'.';
        b[n + 4] = b'0' + dec as u8;
        n + 5
    }
    let n = uno(actual_ms, b, 0);
    b[n..n + 3].copy_from_slice(b" / ");
    uno(total_ms, b, n + 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloj_con_velocidad_y_final() {
        let mut r = Reproduccion::nueva();
        r.fijar_total(10_000);
        r.reproducir();
        assert!(r.avanzar(1_500_000_000));
        assert_eq!(r.tiempo_ms(), 1500);
        r.velocidad = 4; // x4
        r.avanzar(1_000_000_000);
        assert_eq!(r.tiempo_ms(), 5500);
        // Restos de menos de 1 ms se acumulan.
        r.velocidad = 0; // x1/4
        for _ in 0..4 {
            r.avanzar(1_000_000);
        }
        assert_eq!(r.tiempo_ms(), 5501);
        r.velocidad = 8;
        r.avanzar(10_000_000_000);
        assert_eq!(r.tiempo_ms(), 10_000);
        assert!(!r.reproduciendo(), "al final se pausa sola");
        r.reproducir();
        assert_eq!(r.tiempo_ms(), 0, "reproducir desde el final reinicia");
    }

    #[test]
    fn formato_de_tiempo() {
        let mut b = [0u8; 48];
        let n = formatear_tiempo(83_450, 605_000, &mut b);
        assert_eq!(&b[..n], b"1:23.4 / 10:05.0");
    }
}
