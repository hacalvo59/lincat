//! **Buzones por jerarquía** (el planificador del bus, parte 1). Un anillo por cada una de
//! las 8 jerarquías de la cabecera (0 = la más urgente). Quien atiende el bus saca siempre
//! del buzón más urgente que tenga algo, y dentro de cada uno, en el orden de llegada.
//!
//! Lo no consumido queda retenido en su buzón: nada se pierde ni se reordena. Un buzón lleno
//! no descarta callado: `publicar` devuelve `false` (quien publica sabe que tiene que
//! reintentar) y se cuenta. Un evento que no es registro (ratón, teclado) va con la
//! jerarquía común.
//!
//! **Varios productores** (`P`): cada uno tiene su propio anillo por jerarquía, así cada anillo
//! sigue siendo de un productor y un consumidor, sin cerrojos. Cada productor es un solo hilo y
//! publica con su número ([`Buzones::publicar_de`]).
//!
//! **El corte de una vuelta** ([`Buzones::cortar`]): en el borde de la vuelta, quien atiende
//! anota hasta dónde llegó cada productor y atiende solo eso, en un orden fijo (productor 0,
//! después el 1…): el resultado no depende de quién llegó primero. Lo publicado después espera a
//! la vuelta siguiente, y una tanda (paquetes con «sigue otro») nunca queda partida entre dos
//! vueltas: si el corte cae en medio, la tanda entera pasa a la siguiente.

use crate::evento_registro::{JERARQUIA_COMUN, JERARQUIA_MASK};
use crate::Evento;
use ring::Ring;

/// Cuántas jerarquías hay (3 bits de la cabecera).
pub const JERARQUIAS: usize = JERARQUIA_MASK as usize + 1;

/// Los buzones: por cada productor (`P`), 8 anillos de `N` casillas (de 32 bytes).
pub struct Buzones<const N: usize, const P: usize = 1> {
    buzon: [[Ring<Evento, N>; JERARQUIAS]; P],
}

/// Hasta dónde se atiende en una vuelta: por productor y jerarquía.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Corte<const P: usize> {
    hasta: [[usize; JERARQUIAS]; P],
}

/// ¿El evento dice que viene otro de la misma tanda?
const fn sigue(ev: &Evento) -> bool {
    match ev.registro() {
        Some(r) => r.sigue(),
        None => false,
    }
}

impl<const N: usize, const P: usize> Buzones<N, P> {
    pub const fn nuevos() -> Self {
        Self { buzon: [const { [const { Ring::new() }; JERARQUIAS] }; P] }
    }

    /// La jerarquía de un evento: la de su cabecera; si no es un registro, la común.
    pub const fn jerarquia_de(ev: &Evento) -> usize {
        match ev.registro() {
            Some(r) => r.jerarquia() as usize,
            None => JERARQUIA_COMUN as usize,
        }
    }

    /// Como [`publicar_de`](Self::publicar_de) con el productor 0.
    pub fn publicar(&self, ev: Evento) -> bool {
        self.publicar_de(0, ev)
    }

    /// El productor `p` (un solo hilo) lo deja en su buzón de la jerarquía del evento. `false`:
    /// ese buzón está lleno o `p` no existe (no se descartó nada de lo que ya estaba; este no
    /// entró y quien publica lo tiene que reintentar).
    pub fn publicar_de(&self, p: usize, ev: Evento) -> bool {
        match self.buzon.get(p) {
            Some(b) => b[Self::jerarquia_de(&ev)].push(ev),
            None => false,
        }
    }

    /// El próximo evento: de la jerarquía más urgente que tenga algo (dentro de ella, el
    /// productor de número más bajo).
    pub fn recibir(&self) -> Option<Evento> {
        (0..JERARQUIAS).find_map(|j| self.recibir_de(j))
    }

    /// El próximo evento de una jerarquía (un trabajador que atiende solo esa).
    pub fn recibir_de(&self, jerarquia: usize) -> Option<Evento> {
        if jerarquia >= JERARQUIAS {
            return None;
        }
        self.buzon.iter().find_map(|b| b[jerarquia].pop())
    }

    /// El corte de esta vuelta: hasta dónde llegó cada productor en cada jerarquía, sin partir
    /// una tanda.
    pub fn cortar(&self) -> Corte<P> {
        let mut c = Corte { hasta: [[0; JERARQUIAS]; P] };
        for (p, b) in self.buzon.iter().enumerate() {
            for (j, r) in b.iter().enumerate() {
                let mut hasta = r.corte();
                // Si el último antes del corte dice «sigue otro», la tanda no terminó: el corte
                // retrocede hasta su comienzo.
                let mut n = r.antes_del_corte(hasta);
                while n > 0 && r.peek_en(n - 1).is_some_and(|e| sigue(&e)) {
                    n -= 1;
                    hasta = hasta.wrapping_sub(1);
                }
                c.hasta[p][j] = hasta;
            }
        }
        c
    }

    /// El próximo evento de la jerarquía `jerarquia` dentro del corte: primero todo lo del
    /// productor 0, después lo del 1… (un orden fijo).
    pub fn recibir_del_corte(&self, corte: &Corte<P>, jerarquia: usize) -> Option<Evento> {
        if jerarquia >= JERARQUIAS {
            return None;
        }
        self.buzon.iter().enumerate().find_map(|(p, b)| b[jerarquia].pop_antes(corte.hasta[p][jerarquia]))
    }

    /// Cuántos esperan en una jerarquía (de todos los productores).
    pub fn pendientes(&self, jerarquia: usize) -> usize {
        self.buzon.iter().map(|b| b.get(jerarquia).map_or(0, |r| r.len())).sum()
    }

    /// Los que no entraron en una jerarquía (buzón lleno) desde el arranque.
    pub fn rechazados(&self, jerarquia: usize) -> u32 {
        self.buzon.iter().map(|b| b.get(jerarquia).map_or(0, |r| r.perdidos())).sum()
    }

    pub fn estan_vacios(&self) -> bool {
        self.buzon.iter().all(|b| b.iter().all(|r| r.is_empty()))
    }
}

impl<const N: usize, const P: usize> Default for Buzones<N, P> {
    fn default() -> Self {
        Self::nuevos()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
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

    fn de(p: u8, v: i64, sigue: bool) -> Evento {
        let r = Registro::q64(p, 0, Q64::de_entero(v)).con_jerarquia(0);
        (if sigue { r.con_control(crate::evento_registro::CONTROL_SIGUE) } else { r }).into()
    }

    #[test]
    fn el_corte_atiende_lo_de_la_vuelta_en_orden_fijo_y_sin_partir_tandas() {
        let b: Buzones<16, 2> = Buzones::nuevos();
        // El productor 1 llega primero, pero el 0 se atiende antes (orden fijo).
        assert!(b.publicar_de(1, de(1, 10, false)));
        assert!(b.publicar_de(0, de(0, 1, false)));
        // El 0 deja una tanda a medias: «sigue otro» sin el último.
        assert!(b.publicar_de(0, de(0, 2, true)));
        let c = b.cortar();
        let v = |e: Option<Evento>| e.and_then(|e| e.registro()).map(|r| (r.entidad(), Q64(r.dato as i128).redondear()));
        assert_eq!(v(b.recibir_del_corte(&c, 0)), Some((0, 1)));
        assert_eq!(v(b.recibir_del_corte(&c, 0)), Some((1, 10)), "después, el productor 1");
        assert_eq!(b.recibir_del_corte(&c, 0), None, "la tanda a medias espera");
        // Lo que llega durante la vuelta queda para la siguiente.
        assert!(b.publicar_de(0, de(0, 3, false)));
        assert!(b.publicar_de(1, de(1, 11, false)));
        assert_eq!(b.recibir_del_corte(&c, 0), None);
        let c = b.cortar();
        let mut vuelta = std::vec::Vec::new();
        while let Some(e) = b.recibir_del_corte(&c, 0) {
            vuelta.push(v(Some(e)).unwrap());
        }
        assert_eq!(vuelta, [(0, 2), (0, 3), (1, 11)], "la tanda entera, juntos");
        assert!(!b.publicar_de(2, de(0, 0, false)), "un productor que no existe");
    }
}
