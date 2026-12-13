//! **La conversación con la IA:** las preguntas y las respuestas, en un banco de bytes que da
//! `main`. La respuesta en curso va creciendo a medida que llega. Si el banco se llena, se van
//! las preguntas más viejas (con su respuesta); si ni así entra, se dice ([`Conversacion::llena`]).

use crate::ia::Rol;

/// Cuántos turnos (preguntas más respuestas) se guardan.
pub const MAX_TURNOS: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct Turno {
    rol: Rol,
    ini: u32,
    largo: u32,
}

pub struct Conversacion {
    banco: &'static mut [u8],
    n_banco: usize,
    turnos: [Turno; MAX_TURNOS],
    n: usize,
    /// Algo no entró.
    pub llena: bool,
}

impl Conversacion {
    pub fn nueva(banco: &'static mut [u8]) -> Conversacion {
        Conversacion { banco, n_banco: 0, turnos: [Turno { rol: Rol::Usuario, ini: 0, largo: 0 }; MAX_TURNOS], n: 0, llena: false }
    }

    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_banco = 0;
        self.llena = false;
    }

    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// El turno `i`: quién habla y qué dijo.
    pub fn turno(&self, i: usize) -> Option<(Rol, &[u8])> {
        let t = self.turnos[..self.n].get(i)?;
        Some((t.rol, &self.banco[t.ini as usize..(t.ini + t.largo) as usize]))
    }

    /// Saca la pregunta más vieja con su respuesta (corre lo demás al principio).
    fn olvidar_la_primera(&mut self) -> bool {
        if self.n < 2 {
            return false;
        }
        let quitar = 2;
        let fin = (self.turnos[quitar - 1].ini + self.turnos[quitar - 1].largo) as usize;
        self.banco.copy_within(fin..self.n_banco, 0);
        self.n_banco -= fin;
        self.turnos.copy_within(quitar..self.n, 0);
        self.n -= quitar;
        for t in &mut self.turnos[..self.n] {
            t.ini -= fin as u32;
        }
        true
    }

    /// Hace lugar para `n` bytes y un turno más (olvidando lo más viejo). `false` si no se puede.
    fn lugar(&mut self, n: usize, turno_nuevo: bool) -> bool {
        while self.n_banco + n > self.banco.len() || (turno_nuevo && self.n == MAX_TURNOS) {
            // La respuesta en curso no se olvida.
            if self.n <= 2 || !self.olvidar_la_primera() {
                self.llena = true;
                return false;
            }
        }
        true
    }

    /// Suma la pregunta y una respuesta vacía (que irá creciendo). `false` si no entra.
    pub fn preguntar(&mut self, texto: &[u8]) -> bool {
        if !self.lugar(texto.len(), true) || self.n + 2 > MAX_TURNOS {
            self.llena = true;
            return false;
        }
        let ini = self.n_banco;
        self.banco[ini..ini + texto.len()].copy_from_slice(texto);
        self.n_banco += texto.len();
        self.turnos[self.n] = Turno { rol: Rol::Usuario, ini: ini as u32, largo: texto.len() as u32 };
        self.turnos[self.n + 1] = Turno { rol: Rol::Asistente, ini: self.n_banco as u32, largo: 0 };
        self.n += 2;
        true
    }

    /// Suma a la respuesta en curso (la última). `false` si no entra.
    pub fn sumar(&mut self, t: &[u8]) -> bool {
        if self.n == 0 || self.turnos[self.n - 1].rol != Rol::Asistente || !self.lugar(t.len(), false) {
            self.llena = true;
            return false;
        }
        let ini = self.n_banco;
        self.banco[ini..ini + t.len()].copy_from_slice(t);
        self.n_banco += t.len();
        self.turnos[self.n - 1].largo += t.len() as u32;
        true
    }

    /// El último bloque de código (entre ```) de la última respuesta, sin las marcas.
    pub fn ultimo_codigo(&self) -> Option<&[u8]> {
        let (rol, t) = self.turno(self.n.checked_sub(1)?)?;
        if rol != Rol::Asistente {
            return None;
        }
        // Las marcas ``` al principio de una línea; el bloque es lo de entre un par.
        let mut marcas = [0usize; 64];
        let mut k = 0;
        let mut i = 0;
        while i < t.len() {
            if (i == 0 || t[i - 1] == b'\n') && t[i..].starts_with(b"```") && k < marcas.len() {
                marcas[k] = i;
                k += 1;
            }
            i += 1;
        }
        if k < 2 {
            return None;
        }
        let par = if k % 2 == 0 { k - 2 } else { k - 3 };
        let (a, b) = (marcas[par], marcas[par + 1]);
        // Desde la línea siguiente a la que abre (que puede decir el lenguaje) hasta la que cierra.
        let desde = t[a..].iter().position(|&c| c == b'\n').map(|p| a + p + 1)?;
        (desde <= b).then(|| &t[desde..b])
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn conversacion(bytes: usize) -> Conversacion {
        Conversacion::nueva(Vec::leak(vec![0u8; bytes]))
    }

    #[test]
    fn preguntas_y_respuestas_que_crecen() {
        let mut c = conversacion(1000);
        assert!(!c.sumar(b"x"), "sin pregunta no hay respuesta");
        c.llena = false;
        assert!(c.preguntar(b"Que hace?"));
        assert!(c.sumar(b"Suma ") && c.sumar(b"dos numeros."));
        assert_eq!(c.turno(0), Some((Rol::Usuario, &b"Que hace?"[..])));
        assert_eq!(c.turno(1), Some((Rol::Asistente, &b"Suma dos numeros."[..])));
        assert_eq!(c.ultimo_codigo(), None);
        c.preguntar(b"Y en Rust?");
        c.sumar(b"Asi:\n```rust\nfn suma(a: u8, b: u8) -> u8 {\n    a.saturating_add(b)\n}\n```\nListo. Y tambien:\n```\nx\n```\n");
        assert_eq!(c.ultimo_codigo(), Some(&b"x\n"[..]), "el último bloque");
        c.sumar(b"```\nsin cerrar");
        assert_eq!(c.ultimo_codigo(), Some(&b"x\n"[..]), "el último cerrado");
        c.vaciar();
        assert_eq!(c.cantidad(), 0);
    }

    #[test]
    fn al_llenarse_se_olvida_lo_mas_viejo() {
        let mut c = conversacion(40);
        c.preguntar(b"uno");
        c.sumar(b"respuesta uno..........."); // 24 bytes
        c.preguntar(b"dos");
        c.sumar(b"respuesta dos");
        // No entra: se olvida «uno» y su respuesta.
        assert_eq!(c.cantidad(), 2);
        assert_eq!(c.turno(0), Some((Rol::Usuario, &b"dos"[..])));
        assert_eq!(c.turno(1), Some((Rol::Asistente, &b"respuesta dos"[..])));
        // Lo que no entra ni así, se dice.
        assert!(!c.sumar(&[b'x'; 40]));
        assert!(c.llena);
    }
}
