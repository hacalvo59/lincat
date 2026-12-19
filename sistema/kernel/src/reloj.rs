//! **El reloj invariante del procesador** (el tiempo T del bus): un contador que avanza siempre
//! al mismo ritmo, aunque el procesador cambie de velocidad o duerma para ahorrar energía. Leerlo
//! es una instrucción (no una llamada al sistema), así que medir el tiempo no cuesta nada.
//!
//! - x86_64: el TSC (`rdtsc`); es invariante si `cpuid` 0x8000_0007 lo dice (bit 8 de EDX).
//! - aarch64: el contador genérico (`cntvct_el0`), que es invariante por diseño, con su
//!   frecuencia en `cntfrq_el0`.
//!
//! [`Reloj::calibrar`] mide su frecuencia contra el reloj monótono del sistema (o la lee, en
//! aarch64) y desde ahí [`Reloj::ahora_ns`] da nanosegundos con enteros, sin floats.

/// La lectura cruda del contador.
#[inline(always)]
pub fn contador() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: rdtsc no toca memoria.
        unsafe { core::arch::x86_64::_rdtsc() }
    }
    #[cfg(target_arch = "aarch64")]
    {
        let v: u64;
        // SAFETY: lee un registro del sistema, accesible desde el espacio de usuario.
        unsafe { core::arch::asm!("isb", "mrs {}, cntvct_el0", out(reg) v, options(nomem, nostack)) };
        v
    }
}

/// ¿El contador avanza siempre al mismo ritmo?
pub fn invariante() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: cpuid existe en todo x86_64.
        let max = unsafe { core::arch::x86_64::__cpuid(0x8000_0000) }.eax;
        if max < 0x8000_0007 {
            return false;
        }
        let r = unsafe { core::arch::x86_64::__cpuid(0x8000_0007) };
        r.edx & (1 << 8) != 0
    }
    #[cfg(target_arch = "aarch64")]
    {
        true
    }
}

/// El reloj calibrado: cuántas cuentas por segundo y un punto de partida común con el reloj
/// monótono del sistema.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Reloj {
    /// Cuentas por segundo.
    pub hz: u64,
    base_cuentas: u64,
    base_ns: u64,
}

/// Por qué no hay reloj invariante.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SinReloj {
    /// El procesador no garantiza que el contador sea parejo.
    NoInvariante,
    /// La calibración dio algo imposible (el contador no avanzó).
    Calibracion,
}

impl Reloj {
    /// Calibra el reloj: en x86_64 mide `ms` milisegundos contra el reloj monótono (20 alcanza
    /// para un error de pocas partes por millón); en aarch64 lee la frecuencia.
    pub fn calibrar(ms: u64) -> Result<Reloj, SinReloj> {
        if !invariante() {
            return Err(SinReloj::NoInvariante);
        }
        #[cfg(target_arch = "aarch64")]
        {
            let _ = ms;
            let hz: u64;
            // SAFETY: lee un registro del sistema.
            unsafe { core::arch::asm!("mrs {}, cntfrq_el0", out(reg) hz, options(nomem, nostack)) };
            if hz == 0 {
                return Err(SinReloj::Calibracion);
            }
            return Ok(Reloj { hz, base_cuentas: contador(), base_ns: crate::monotonic_ns() });
        }
        #[cfg(target_arch = "x86_64")]
        {
            // Cada punta se toma entre dos lecturas del contador (la llamada al sistema en medio).
            // Si el sistema interrumpe justo ahí, las dos lecturas se separan y la punta queda
            // corrida: de 16 intentos se queda con la más ajustada.
            let punta = || {
                let mut mejor = (u64::MAX, 0, 0);
                for _ in 0..16 {
                    let a = contador();
                    let ns = crate::monotonic_ns();
                    let b = contador();
                    if b.wrapping_sub(a) < mejor.0 {
                        mejor = (b.wrapping_sub(a), a / 2 + b / 2, ns);
                    }
                }
                (mejor.1, mejor.2)
            };
            let (c0, n0) = punta();
            crate::dormir_hasta_ns(n0 + ms.max(1) * 1_000_000);
            let (c1, n1) = punta();
            if c1 <= c0 || n1 <= n0 {
                return Err(SinReloj::Calibracion);
            }
            let hz = ((c1 - c0) as u128 * 1_000_000_000 / (n1 - n0) as u128) as u64;
            Ok(Reloj { hz, base_cuentas: c1, base_ns: n1 })
        }
    }

    /// Nanosegundos del reloj monótono, leídos del contador (sin llamar al sistema).
    #[inline]
    pub fn ahora_ns(&self) -> u64 {
        self.cuentas_a_ns(contador())
    }

    /// Una lectura del contador, en el reloj monótono (ns).
    #[inline]
    pub fn cuentas_a_ns(&self, c: u64) -> u64 {
        let d = c.wrapping_sub(self.base_cuentas) as i64 as i128;
        (self.base_ns as i128 + d * 1_000_000_000 / self.hz as i128) as u64
    }

    /// Cuántas cuentas son `ns` nanosegundos.
    #[inline]
    pub fn ns_a_cuentas(&self, ns: u64) -> u64 {
        (ns as u128 * self.hz as u128 / 1_000_000_000) as u64
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn el_reloj_del_procesador_sigue_al_del_sistema() {
        let Ok(r) = Reloj::calibrar(20) else {
            // Una máquina sin contador invariante: se dice y no se usa.
            assert!(!invariante());
            return;
        };
        assert!(r.hz > 1_000_000, "{} cuentas por segundo", r.hz);
        // A lo largo de 100 ms, las dos lecturas no se separan más que unas decenas de µs.
        let mut peor = 0i64;
        let fin = crate::monotonic_ns() + 100_000_000;
        while crate::monotonic_ns() < fin {
            let a = r.ahora_ns() as i64;
            let s = crate::monotonic_ns() as i64;
            let b = r.ahora_ns() as i64;
            peor = peor.max((s - (a + b) / 2).abs() - (b - a) / 2);
            crate::sleep_ns(1_000_000);
        }
        assert!(peor < 100_000, "se separaron {peor} ns");
        assert_eq!(r.ns_a_cuentas(1_000_000_000), r.hz);
        let c = contador();
        assert!(r.cuentas_a_ns(c + r.hz) - r.cuentas_a_ns(c) == 1_000_000_000);
    }
}
