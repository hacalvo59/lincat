//! **La secuencia** (id `SECUENCIA`, 0x6B): una recta y una curva son lo mismo, una secuencia de
//! puntos (2026-12-05). Una sola lectura para todo, sin tipos de tramo:
//!
//! - **los bits altos** de la posición dicen entre qué dos casillas de la tabla estamos, y
//!   **los bajos**, dónde entre las dos (una multiplicación);
//! - la casilla se lee de la tabla con el **dado del plano** por octavo (para la vuelta: la tabla
//!   de un octavo; para una lista de puntos, el octavo es enorme y el dado queda quieto);
//! - el **marco** la lleva a su lugar: centro y escala en X y en Y.
//!
//! Una recta es una lista de 2 puntos; un arco de círculo o de elipse, la vuelta con su marco; un
//! perfil de alturas, una lista de Z (en la X de la tabla). Qué curva es, es dato: la lectura es
//! siempre la misma.
//!
//! Dos relojes, para comparar:
//! - [`Secuencia`]: un tick = 1 µm de camino (cada pedazo dura lo que mide; encontrar el pedazo
//!   es una búsqueda);
//! - [`SecuenciaBits`]: cada pedazo dura 2^bits ticks (el pedazo son los bits altos de t, sin
//!   búsqueda; la velocidad pareja la pone la ejecución, con el ritmo de cada pedazo).

use crate::canales::{OCTAVO, VUELTA};
use motor::q64::{Punto2, Q64};

/// Para una lista de puntos: un octavo tan largo que nunca se llega a otro (el dado, quieto).
const SIN_OCTAVO: i64 = 1 << 40;
/// Para una lista de puntos: una vuelta tan larga que nunca da la vuelta.
const SIN_VUELTA: i64 = 1 << 62;

/// Un pedazo de secuencia: desde la casilla `inicio` recorre `cuantos` casillas (con signo) de
/// la tabla `tabla`, en el marco (`centro`, `ex`, `ey`). Con el reloj de µm, empieza en `t0` y
/// dura `n` ticks (`recip` = ⌈|cuantos|·2⁶⁴/n⌉: el avance sin dividir).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Pedazo {
    pub tabla: u8,
    pub inicio: i64,
    pub cuantos: i64,
    /// Cuántas casillas de la tabla salta cada paso (1: la siguiente; una recta del croquis
    /// del punto 3 al 7: 4). La vuelta, siempre 1.
    pub paso: i64,
    /// El centro tomado de una tabla por número (el centro de un arco del croquis: si la cota
    /// lo mueve, el pedazo no cambia): `tablas[tabla_c][ci]`, sumado si `con_c` = −1.
    pub tabla_c: u8,
    pub ci: usize,
    con_c: i128,
    /// El radio tomado de una tabla por número (el radio de la cota del croquis: si la cota
    /// cambia, el pedazo no): `tablas[tabla_r][ri]` (x = radio en X, y = radio en Y), si
    /// `con_r` = −1.
    pub tabla_r: u8,
    pub ri: usize,
    con_r: i128,
    octavo: i64,
    inv: u64,
    vuelta: i64,
    pub centro: Punto2,
    pub ex: Q64,
    pub ey: Q64,
    pub t0: i64,
    pub n: i64,
    recip: u128,
}

impl Pedazo {
    fn nuevo(tabla: u8, inicio: i64, cuantos: i64, octavo: i64, vuelta: i64, centro: Punto2, ex: Q64, ey: Q64, t0: i64, n: i64) -> Pedazo {
        let n = n.max(1);
        Pedazo {
            tabla,
            inicio,
            cuantos,
            paso: 1,
            tabla_c: tabla,
            ci: 0,
            con_c: 0,
            tabla_r: tabla,
            ri: 0,
            con_r: 0,
            octavo,
            inv: (1u64 << 40).div_ceil(octavo as u64),
            vuelta,
            centro,
            ex,
            ey,
            t0,
            n,
            recip: ((cuantos.unsigned_abs() as u128) << 64).div_ceil(n as u128),
        }
    }

    /// Una lista de puntos: de la casilla `inicio` a la `inicio + cuantos` de la tabla (una recta
    /// es `cuantos` = 1; un punto quieto, 0).
    pub fn lista(tabla: u8, inicio: i64, cuantos: i64, t0: i64, n: i64) -> Pedazo {
        Pedazo::nuevo(tabla, inicio, cuantos, SIN_OCTAVO, SIN_VUELTA, Punto2::ORIGEN, Q64::UNO, Q64::UNO, t0, n)
    }

    /// Una recta entre dos casillas cualesquiera de una tabla (dos puntos del croquis, por
    /// número): sin copiar los puntos. `a` = `b` es un punto quieto.
    pub fn recta(tabla: u8, a: i64, b: i64, t0: i64, n: i64) -> Pedazo {
        let mut p = Pedazo::lista(tabla, a, (a != b) as i64, t0, n);
        p.paso = b - a;
        p
    }

    /// Un arco de la vuelta con el centro en la casilla `ci` de la tabla `tabla_c` (el centro
    /// de un arco del croquis, por número).
    pub fn vuelta_en(tabla: u8, tabla_c: u8, ci: usize, rx: Q64, ry: Q64, a0: i64, barrido: i64, t0: i64, n: i64) -> Pedazo {
        let mut p = Pedazo::vuelta(tabla, Punto2::ORIGEN, rx, ry, a0, barrido, t0, n);
        p.tabla_c = tabla_c;
        p.ci = ci;
        p.con_c = -1;
        p
    }

    /// Un arco de la vuelta con el centro y el radio por número: el centro en `tablas[tabla_c][ci]`
    /// y el radio en `tablas[tabla_r][ri]` (el croquis acondicionado: sin copiar nada).
    pub fn vuelta_ref(tabla: u8, tabla_c: u8, ci: usize, tabla_r: u8, ri: usize, a0: i64, barrido: i64, t0: i64, n: i64) -> Pedazo {
        let mut p = Pedazo::vuelta_en(tabla, tabla_c, ci, Q64::CERO, Q64::CERO, a0, barrido, t0, n);
        p.tabla_r = tabla_r;
        p.ri = ri;
        p.con_r = -1;
        p
    }

    /// El mismo pedazo **anclado** a un punto por número: al leer se le suma `tablas[tabla_c][ci]`
    /// (las letras de un texto del croquis, ancladas a su punto de partida: mover el texto es mover
    /// un punto; el pedazo no cambia).
    pub fn anclar(mut self, tabla_c: u8, ci: usize) -> Pedazo {
        self.tabla_c = tabla_c;
        self.ci = ci;
        self.con_c = -1;
        self
    }

    /// El centro del marco, con el ancla si la tiene (para escribir un arco: su centro).
    pub fn centro_en(&self, tablas: &[&[Punto2]]) -> Punto2 {
        let c = tablas[self.tabla_c as usize][self.ci];
        Punto2::new(Q64(self.centro.x.0 + (c.x.0 & self.con_c)), Q64(self.centro.y.0 + (c.y.0 & self.con_c)))
    }

    /// Los radios del marco en X y en Y (de la tabla, si los toma de ahí).
    pub fn radios_en(&self, tablas: &[&[Punto2]]) -> (Q64, Q64) {
        let r = tablas[self.tabla_r as usize][self.ri];
        (Q64((self.ex.0 & !self.con_r) | (r.x.0 & self.con_r)), Q64((self.ey.0 & !self.con_r) | (r.y.0 & self.con_r)))
    }

    /// ¿Lee la vuelta (un arco), o una lista de puntos?
    pub fn es_arco(&self) -> bool {
        self.vuelta == VUELTA
    }

    /// Un arco de la vuelta (la tabla de un octavo, `canales::cargar_octavo`): de la casilla `a0`
    /// (1/16 de grado) recorre `barrido` casillas, con centro y radios en X y en Y.
    pub fn vuelta(tabla: u8, centro: Punto2, rx: Q64, ry: Q64, a0: i64, barrido: i64, t0: i64, n: i64) -> Pedazo {
        Pedazo::nuevo(tabla, a0.rem_euclid(VUELTA), barrido, OCTAVO, VUELTA, centro, rx, ry, t0, n)
    }

    /// El mismo pedazo empezando en otro tick.
    pub fn en_t(mut self, t0: i64, n: i64) -> Pedazo {
        let n = n.max(1);
        self.t0 = t0;
        self.n = n;
        self.recip = ((self.cuantos.unsigned_abs() as u128) << 64).div_ceil(n as u128);
        self
    }

    /// La casilla `k` (puede estar una vuelta antes o después), con el dado de su octavo, sin
    /// marco. Sin decisiones: máscaras de bits.
    #[inline(always)]
    fn casilla(&self, t: &[Punto2], mut k: i64) -> (i128, i128) {
        k += self.vuelta & (k >> 63);
        k -= self.vuelta & !((k - self.vuelta) >> 63);
        let o = ((k as u64 as u128 * self.inv as u128) >> 40) as i64;
        let r = k - o * self.octavo;
        let espejo = o & 1;
        let p = t[(r + espejo * (self.octavo - 2 * r)) as usize];
        // Las máscaras del octante, en 128 bits (el punto es Q64).
        let cambio = -((((o + 1) >> 1) & 1) as i128);
        let (x, y) = ((p.x.0 & !cambio) | (p.y.0 & cambio), (p.y.0 & !cambio) | (p.x.0 & cambio));
        let (mx, my) = (-((((o + 2) >> 2) & 1) as i128), -(((o >> 2) & 1) as i128));
        ((x ^ mx) - mx, (y ^ my) - my)
    }

    /// El punto a `mov` casillas del inicio (Q64: la parte entera, cuántas casillas; la
    /// fraccionaria, dónde entre dos), hacia donde va el pedazo.
    #[inline(always)]
    pub fn en(&self, tablas: &[&[Punto2]], mov: i64) -> Punto2 {
        let m = self.cuantos >> 63;
        let rel = (mov ^ m) - m;
        let k = self.inicio + (rel >> 32) * self.paso;
        let frac = rel & 0xFFFF_FFFF;
        let t = tablas[self.tabla as usize];
        let (x0, y0) = self.casilla(t, k);
        // La casilla siguiente solo si hay fracción (en la punta final no hay siguiente; sin
        // fracción no aporta): se suma un paso o nada, sin decidir.
        let (x1, y1) = self.casilla(t, k + self.paso * (frac != 0) as i64);
        // Entre dos casillas, con la fracción del contador (32 bits): en 128 bits.
        let frac = frac as i128;
        let x = x0 + ((x1 - x0).saturating_mul(frac) >> 32);
        let y = y0 + ((y1 - y0).saturating_mul(frac) >> 32);
        // El centro: el del marco más el de la tabla (si lo toma de una tabla; máscara).
        let c = tablas[self.tabla_c as usize][self.ci];
        let (cx, cy) = (self.centro.x.0 + (c.x.0 & self.con_c), self.centro.y.0 + (c.y.0 & self.con_c));
        // El radio: el del marco o el de la tabla (máscara).
        let r = tablas[self.tabla_r as usize][self.ri];
        let (ex, ey) = (Q64((self.ex.0 & !self.con_r) | (r.x.0 & self.con_r)), Q64((self.ey.0 & !self.con_r) | (r.y.0 & self.con_r)));
        Punto2::new(Q64(cx) + ex * Q64(x), Q64(cy) + ey * Q64(y))
    }
}

/// La secuencia con el reloj de µm: los pedazos en orden, cada uno desde su `t0`.
#[derive(Copy, Clone)]
pub struct Secuencia<'a> {
    pub pedazos: &'a [Pedazo],
    pub largo: i64,
    pub cerrada: bool,
}

impl Secuencia<'_> {
    /// El punto en el tick `u` (0 ≤ u ≤ largo).
    #[inline]
    pub fn punto(&self, u: i64, tablas: &[&[Punto2]]) -> Punto2 {
        let (mut lo, mut hi) = (0usize, self.pedazos.len());
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if self.pedazos[m].t0 <= u { lo = m } else { hi = m }
        }
        let p = &self.pedazos[lo];
        let local = (u - p.t0).clamp(0, p.n);
        p.en(tablas, ((local as u128 * p.recip) >> 32) as i64)
    }

    /// El tick dentro de la vuelta (cerrada: t mod largo; el final de cada vuelta es el final).
    #[inline]
    pub fn en_vuelta(&self, t: i64) -> i64 {
        let l = self.largo;
        if !self.cerrada { t.clamp(0, l) } else if t > 0 && t % l == 0 { l } else { t.rem_euclid(l) }
    }
}

/// La secuencia con el reloj de potencias de dos: cada pedazo dura 2^`bits` ticks. El pedazo son
/// los bits altos de t y el avance, un corrimiento: sin búsqueda ni división. El último pedazo
/// es la punta final (`cuantos` = 0).
#[derive(Copy, Clone)]
pub struct SecuenciaBits<'a> {
    pub pedazos: &'a [Pedazo],
    pub bits: u32,
}

impl SecuenciaBits<'_> {
    /// El punto en el tick `t` (0 ≤ t ≤ (pedazos − 1)·2^bits).
    #[inline]
    pub fn punto(&self, t: i64, tablas: &[&[Punto2]]) -> Punto2 {
        let i = ((t >> self.bits) as usize).min(self.pedazos.len() - 1);
        let p = &self.pedazos[i];
        let local = t & ((1i64 << self.bits) - 1);
        p.en(tablas, (local * p.cuantos.abs()) << (32 - self.bits))
    }

    pub fn largo(&self) -> i64 {
        ((self.pedazos.len() - 1) as i64) << self.bits
    }
}

/// La punta final de una lista de pedazos (para el reloj de bits): donde termina el último.
pub fn punta_final(p: &Pedazo) -> Pedazo {
    let mut f = *p;
    f.inicio = (p.inicio + p.cuantos * p.paso).rem_euclid(p.vuelta);
    f.cuantos = 0;
    f.recip = 0;
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canales::cargar_octavo;

    #[test]
    fn recta_arco_y_punto_con_la_misma_lectura() {
        let mut oct = [Punto2::ORIGEN; OCTAVO as usize + 1];
        cargar_octavo(&mut oct).unwrap();
        let lista = [Punto2::de_enteros(0, 0), Punto2::de_enteros(10, 0)];
        let tablas: [&[Punto2]; 2] = [&lista, &oct];
        // La recta de (0,0) a (10,0) en 1000 ticks; después un cuarto de círculo de radio 10
        // alrededor de (10,10), de −90° a 0°.
        let pz = [
            Pedazo::lista(0, 0, 1, 0, 1000),
            Pedazo::vuelta(1, Punto2::de_enteros(10, 10), Q64::de_entero(10), Q64::de_entero(10), -1440, 1440, 1000, 15708),
        ];
        let s = Secuencia { pedazos: &pz, largo: 16708, cerrada: false };
        assert_eq!(s.punto(0, &tablas), Punto2::de_enteros(0, 0));
        assert_eq!(s.punto(500, &tablas), Punto2::de_enteros(5, 0));
        assert_eq!(s.punto(1000, &tablas), Punto2::de_enteros(10, 0), "la recta entrega al arco");
        assert_eq!(s.punto(16708, &tablas), Punto2::de_enteros(20, 10), "el arco cae en su casilla");
        // Con el reloj de bits, lo mismo en sus puntas.
        let pb = [pz[0], pz[1], punta_final(&pz[1])];
        let b = SecuenciaBits { pedazos: &pb, bits: 12 };
        assert_eq!(b.punto(0, &tablas), Punto2::de_enteros(0, 0));
        assert_eq!(b.punto(2048, &tablas), Punto2::de_enteros(5, 0));
        assert_eq!(b.punto(4096, &tablas), Punto2::de_enteros(10, 0));
        assert_eq!(b.punto(b.largo(), &tablas), Punto2::de_enteros(20, 10));
    }
}
