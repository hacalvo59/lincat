//! La ejecución de un tensor por ciclos (el código W). El tensor encierra el maquinado y
//! no tiene reloj: el reloj lo pone quien lo ejecuta (el simulador, la pantalla, el control
//! en cada ciclo del bus). La capa de velocidad traduce tiempo a camino: con el avance del
//! tensor (mm/min), el período del ciclo y lo que recorre un tick, un `Ritmo` (la suma de
//! bits para una razón) decide cuántos ticks enteros avanza el tensor en cada ciclo, sin que
//! el total se aparte nunca más de medio tick de lo exacto.

use crate::Corrida;
use funcion_mat::bits::Ritmo;
use funcion_mat::{fuera, FueraDeDominio};
use motor::q64::{Punto3, Q64};
use tabla::id;

/// Nanosegundos por minuto (el avance va en mm/min).
const NS_POR_MINUTO: u128 = 60_000_000_000;

/// Un tensor que corre de a ciclos.
pub struct Ciclos<'a> {
    corrida: Corrida<'a>,
    ritmo: Ritmo,
    faltan: u64,
}

impl<'a> Ciclos<'a> {
    /// Corre `total` ticks; cada tick recorre `largo_tick` mm de camino y cada ciclo dura
    /// `ciclo_ns` nanosegundos. El avance es el del tensor.
    pub fn nuevos(corrida: Corrida<'a>, largo_tick: Q64, ciclo_ns: u64, total: u64) -> Result<Ciclos<'a>, FueraDeDominio> {
        let avance = corrida.tensor().avance();
        if avance <= Q64::CERO || largo_tick <= Q64::CERO || ciclo_ns == 0 {
            return Err(fuera(id::CONTROL, "la ejecución necesita avance, largo de tick y ciclo positivos"));
        }
        // Ticks por ciclo = avance · ciclo / (minuto · largo del tick): los dos en crudo Q64.
        let ritmo = Ritmo::nuevo(avance.0 as u128 * ciclo_ns as u128, NS_POR_MINUTO * largo_tick.0 as u128)?;
        Ok(Ciclos { corrida, ritmo, faltan: total })
    }

    /// Un ciclo: el tensor avanza los ticks que tocan y entrega la posición objetivo. `None`
    /// cuando terminó.
    pub fn ciclo(&mut self) -> Option<Punto3> {
        if self.faltan == 0 {
            return None;
        }
        let k = self.ritmo.tick().min(self.faltan);
        self.corrida.saltar(k);
        self.faltan -= k;
        Some(self.corrida.punto())
    }

    /// Los ticks que faltan.
    pub const fn faltan(&self) -> u64 {
        self.faltan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tensor;

    #[test]
    fn el_ciclo_avanza_lo_que_pide_el_avance() {
        // Una recta de 10 mm en Z (Suma), ticks de 1 µm, 600 mm/min, ciclo de 1 ms:
        // 10 µm por ciclo = 10 ticks; 1000 ciclos.
        let mut t = Tensor::VACIO;
        t.suma(Q64::CERO, -Q64::de_entero(10), 10_000).unwrap();
        t.poner_avance(Q64::de_entero(600));
        let mut c = Ciclos::nuevos(t.correr(&[]).unwrap(), Q64::de_fraccion(1, 1000), 1_000_000, 10_000).unwrap();
        let mut n = 0;
        let mut ultimo = Punto3::ORIGEN;
        while let Some(p) = c.ciclo() {
            n += 1;
            ultimo = p;
        }
        assert_eq!((n, ultimo.z), (1000, -Q64::de_entero(10)));
        t.poner_avance(Q64::CERO);
        assert!(Ciclos::nuevos(t.correr(&[]).unwrap(), Q64::UNO, 1, 1).is_err());
    }
}
