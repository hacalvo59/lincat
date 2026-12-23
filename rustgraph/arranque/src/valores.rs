//! Los números que cambian: lo que la app mide y los medidores muestran (la carga, la
//! temperatura, si está en marcha). Cada número tiene un nombre; un medidor lo muestra con
//! `r.valor_de("x")`.
//!
//! ```text
//!  la app:     valores.poner("carga", q(38))
//!                               │
//!  el medidor: valor_de("carga") ┘   el arco llega a 38
//! ```

use motor::q64::Q64;

/// Cuántos números puede tener una app.
pub const MAX_VALORES: usize = 16;

/// Los números de la app, con su nombre y su valor de ahora.
pub struct Valores {
    /// Los nombres, en el orden en que los dio la app.
    nombres: &'static [&'static str],
    /// Los valores, uno por nombre (arrancan en cero).
    valores: [Q64; MAX_VALORES],
    /// Cuáles cambiaron desde la última vez que se mostraron (bit n = el número n).
    cambios: u16,
}

impl Valores {
    /// Los números con estos nombres, todos en cero. Si son más de los que entran, `None`.
    pub fn nuevos(nombres: &'static [&'static str]) -> Option<Valores> {
        if nombres.len() > MAX_VALORES {
            return None;
        }
        Some(Valores { nombres, valores: [Q64::CERO; MAX_VALORES], cambios: 0 })
    }

    /// Le da un valor nuevo al número `nombre`: `valores.poner("carga", q(38))`. Devuelve
    /// `false` si no hay ningún número con ese nombre.
    pub fn poner(&mut self, nombre: &str, v: Q64) -> bool {
        let Some(n) = self.nombres.iter().position(|&x| x == nombre) else {
            return false;
        };
        if self.valores[n] != v {
            self.valores[n] = v;
            self.cambios |= 1 << n;
        }
        true
    }

    /// El valor de ahora del número `nombre` (`None` si no existe).
    pub fn valor(&self, nombre: &str) -> Option<Q64> {
        self.nombres.iter().position(|&x| x == nombre).map(|n| self.valores[n])
    }

    /// Los nombres.
    pub fn nombres(&self) -> &'static [&'static str] {
        self.nombres
    }

    /// Cuántos números hay.
    pub fn len(&self) -> usize {
        self.nombres.len()
    }

    /// ¿No hay ninguno?
    pub fn is_empty(&self) -> bool {
        self.nombres.is_empty()
    }

    /// El valor del número `n` (en el orden de los nombres).
    pub(crate) fn de(&self, n: usize) -> Q64 {
        self.valores[n]
    }

    /// Cuáles cambiaron desde la última vez (bit n = el número n). Lo pregunta y lo olvida.
    pub(crate) fn tomar_cambios(&mut self) -> u16 {
        let c = self.cambios;
        self.cambios = 0;
        c
    }
}
