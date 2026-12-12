//! **Buzones por jerarquía** (el planificador del bus, parte 1). Un anillo por cada una de
//! las 8 jerarquías de la cabecera (0 = la más urgente). Quien atiende el bus saca siempre
//! del buzón más urgente que tenga algo, y dentro de cada uno, en el orden de llegada.
//!
//! Lo no consumido queda retenido en su buzón: nada se pierde ni se reordena. Un buzón lleno
//! no descarta callado: `publicar` devuelve `false` (quien publica sabe que tiene que
//! reintentar) y se cuenta. Un evento que no es registro (ratón, teclado) va con la
//! jerarquía común.

use crate::evento_registro::{JERARQUIA_COMUN, JERARQUIA_MASK};
use crate::Evento;
use ring::Ring;

/// Cuántas jerarquías hay (3 bits de la cabecera).
pub const JERARQUIAS: usize = JERARQUIA_MASK as usize + 1;

/// Los 8 buzones, de `N` casillas cada uno (de 32 bytes).
pub struct Buzones<const N: usize> {
    buzon: [Ring<Evento, N>; JERARQUIAS],
}

impl<const N: usize> Buzones<N> {
    pub const fn nuevos() -> Self {
        Self { buzon: [const { Ring::new() }; JERARQUIAS] }
    }

    /// La jerarquía de un evento: la de su cabecera; si no es un registro, la común.
    pub const fn jerarquia_de(ev: &Evento) -> usize {
        match ev.registro() {
            Some(r) => r.jerarquia() as usize,
            None => JERARQUIA_COMUN as usize,
        }
    }

    /// Lo deja en el buzón de su jerarquía. `false`: ese buzón está lleno (no se descartó
    /// nada de lo que ya estaba; este no entró y quien publica lo tiene que reintentar).
    pub fn publicar(&self, ev: Evento) -> bool {
        self.buzon[Self::jerarquia_de(&ev)].push(ev)
    }

    /// El próximo evento: del buzón más urgente que tenga algo.
    pub fn recibir(&self) -> Option<Evento> {
        self.buzon.iter().find_map(|b| b.pop())
    }

    /// El próximo evento de una jerarquía (un trabajador que atiende solo esa).
    pub fn recibir_de(&self, jerarquia: usize) -> Option<Evento> {
        self.buzon.get(jerarquia)?.pop()
    }

    /// Cuántos esperan en una jerarquía.
    pub fn pendientes(&self, jerarquia: usize) -> usize {
        self.buzon.get(jerarquia).map_or(0, |b| b.len())
    }

    /// Los que no entraron en una jerarquía (buzón lleno) desde el arranque.
    pub fn rechazados(&self, jerarquia: usize) -> u32 {
        self.buzon.get(jerarquia).map_or(0, |b| b.perdidos())
    }

    pub fn estan_vacios(&self) -> bool {
        self.buzon.iter().all(|b| b.is_empty())
    }
}

impl<const N: usize> Default for Buzones<N> {
    fn default() -> Self {
        Self::nuevos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evento_registro::Evento as Registro;
    use motor::q64::Q64;

    fn dato(j: u8, v: i64) -> Evento {
        Registro::q64(1, 0, Q64::de_entero(v)).con_jerarquia(j).into()
    }

    #[test]
    fn sale_primero_lo_mas_urgente_y_en_orden_de_llegada() {
        let b: Buzones<8> = Buzones::nuevos();
        for (j, v) in [(5, 1), (0, 2), (3, 3), (0, 4), (7, 5), (3, 6)] {
            assert!(b.publicar(dato(j, v)));
        }
        assert!(b.publicar(Evento::Rueda(1)), "un evento de la ventana va con la común (3)");
        let orden: [i64; 6] = core::array::from_fn(|_| match b.recibir() {
            Some(Evento::Registro { dato, .. }) => (Q64(dato as i128)).redondear(),
            Some(Evento::Rueda(_)) => 100,
            _ => -1,
        });
        assert_eq!(orden, [2, 4, 3, 6, 100, 1], "0, 0, 3, 3, la rueda (3), 5");
        assert_eq!(b.recibir(), Some(dato(7, 5)));
        assert!(b.estan_vacios() && b.recibir().is_none());
    }

    #[test]
    fn un_buzon_lleno_lo_dice_y_no_pierde_lo_que_tenia() {
        let b: Buzones<4> = Buzones::nuevos();
        for v in 0..4 {
            assert!(b.publicar(dato(2, v)));
        }
        assert!(!b.publicar(dato(2, 99)), "lleno: no entra y lo dice");
        assert_eq!(b.rechazados(2), 1);
        assert!(b.publicar(dato(1, 7)), "las otras jerarquías siguen andando");
        // Lo retenido sale entero y en orden, después de lo más urgente.
        assert_eq!(b.recibir(), Some(dato(1, 7)));
        for v in 0..4 {
            assert_eq!(b.recibir_de(2), Some(dato(2, v)));
        }
        assert_eq!(b.pendientes(2), 0);
    }
}
