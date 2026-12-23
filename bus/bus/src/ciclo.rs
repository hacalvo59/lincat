//! **El ciclo T** (el planificador del bus, parte 3): vueltas de período fijo contadas con el
//! reloj invariante del procesador ([`kernel::reloj`]). La vuelta `k` empieza en
//! `inicio + k · T`, siempre en el mismo lugar, aunque una vuelta se atrase: el atraso no se
//! acumula.
//!
//! Quien atiende lo crítico espera el borde de cada vuelta girando (sin dormir: despertar cuesta
//! decenas de µs), corta los buzones en ese borde y atiende lo de esa vuelta. Si una vuelta se
//! pasa del período, las que no llegó a atender se cuentan como perdidas (nunca callado).

use kernel::reloj::{contador, Reloj};

/// Las vueltas de período `T`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ciclo {
    reloj: Reloj,
    /// El período, en cuentas del reloj y en ns.
    periodo: u64,
    pub periodo_ns: u64,
    /// El borde de la vuelta 0 (cuentas).
    inicio: u64,
}

impl Ciclo {
    /// Vueltas de `periodo_ns` desde ahora (la vuelta 0 empieza ya).
    pub fn nuevo(reloj: Reloj, periodo_ns: u64) -> Ciclo {
        let periodo = reloj.ns_a_cuentas(periodo_ns).max(1);
        Ciclo { reloj, periodo, periodo_ns, inicio: contador() }
    }

    /// La vuelta en curso.
    #[inline]
    pub fn vuelta(&self) -> u64 {
        contador().wrapping_sub(self.inicio) / self.periodo
    }

    /// Dónde empieza la vuelta `k` (cuentas del reloj).
    #[inline]
    pub fn borde(&self, k: u64) -> u64 {
        self.inicio.wrapping_add(k.wrapping_mul(self.periodo))
    }

    /// Espera, girando, el borde de la vuelta `k`. Devuelve cuánto se atrasó la llegada (ns):
    /// casi nada si se esperó; si el borde ya había pasado, cuánto hace.
    pub fn esperar_vuelta(&self, k: u64) -> u64 {
        let b = self.borde(k);
        loop {
            let c = contador();
            let pasado = c.wrapping_sub(b) as i64;
            if pasado >= 0 {
                return self.reloj.cuentas_a_ns(c).saturating_sub(self.reloj.cuentas_a_ns(b));
            }
            core::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn las_vueltas_no_acumulan_atraso() {
        let Ok(r) = Reloj::calibrar(10) else { return };
        let c = Ciclo::nuevo(r, 200_000); // 200 µs
        let k0 = c.vuelta() + 1;
        let mut peor = 0;
        for k in k0..k0 + 50 {
            peor = peor.max(c.esperar_vuelta(k));
            // Nunca antes de la vuelta pedida. Si el sistema frena el hilo más de una vuelta
            // (la máquina ocupada con otras pruebas), al volver ya puede ir por la siguiente.
            assert!(c.vuelta() >= k, "se llega a la vuelta pedida");
        }
        // 50 vueltas de 200 µs: el borde 50 está a 10 ms del primero, exacto (no se corre).
        let d = r.cuentas_a_ns(c.borde(k0 + 50)) - r.cuentas_a_ns(c.borde(k0));
        assert!(d.abs_diff(10_000_000) < 1_000, "{d} ns");
        // Un borde que ya pasó: no espera y dice cuánto hace.
        assert!(c.esperar_vuelta(k0) >= 9_000_000);
        std::println!("peor atraso al girar: {peor} ns");
    }
}
