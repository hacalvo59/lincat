//! **Prototipo (2026-12-05): el tensor de cubos.** La idea: una matriz es plana (sus
//! casillas son números sueltos); si en lugar de casillas hay **cubos**, cada elemento es una
//! pieza con 6 caras que toca a sus vecinos, y el tensor pasa de depósito de datos a una red de
//! piezas que trabajan y se pasan el trabajo cara a cara.
//!
//! - **Un cubo** es responsable de una sola acción (su id de código W). Caras: **atrás** entra el
//!   paquete del cubo anterior; **adelante** sale el suyo; **arriba** llega el contador;
//!   **abajo** está su carga (los datos que puso su función finita, una vez); **a los costados**
//!   lee a sus vecinos (el acople).
//! - **El bloque:** 8 × 4 carriles × 7 etapas a lo hondo. A lo hondo, las etapas por las que pasa
//!   el trabajo; a lo ancho, lo que corre en paralelo (ejes, maquinados).
//! - **Una lectura:** cada carril pasa su paquete de etapa en etapa. Un cubo lee a sus vecinos
//!   en lo que les **llega** en esa etapa (no en lo que entregan): así el resultado no depende del
//!   orden en que se recorren los carriles. Determinista.
//!
//! Tamaño fijo, sin pedir memoria. Se prueba aparte del tensor para comparar.

use crate::canales::{Forma, Perfil};
use crate::secuencia::{Secuencia, SecuenciaBits};
use motor::q64::{Punto2, Q64};
use tabla::id;

pub const FILAS: usize = 8;
pub const COLUMNAS: usize = 4;
pub const ETAPAS: usize = 7;
/// Casillas de carga de un cubo.
pub const CARGA: usize = 8;

/// Las acciones de los cubos que no estaban en el tensor de 7 matrices: sus ids en la tabla.
pub mod accion {
    pub use tabla::id::{DADO, DIRECCION, ESCALON, FORMA, MAYA, PERFIL, SECUENCIA, SEGUIR};
}

/// Lo que leen los cubos, cargado una vez: las tablas de puntos (las vueltas), las formas y los
/// perfiles. Cada cubo nombra el suyo por número en su carga.
#[derive(Copy, Clone)]
pub struct Datos<'a> {
    pub puntos: &'a [&'a [Punto2]],
    pub formas: &'a [Forma<'a>],
    pub perfiles: &'a [Perfil<'a>],
    pub secuencias: &'a [Secuencia<'a>],
    /// Las secuencias con el reloj de bits (cada pedazo dura 2^bits ticks).
    pub bits: &'a [SecuenciaBits<'a>],
}

impl<'a> Datos<'a> {
    /// Solo tablas de puntos.
    pub const fn de_tablas(puntos: &'a [&'a [Punto2]]) -> Datos<'a> {
        Datos { puntos, formas: &[], perfiles: &[], secuencias: &[], bits: &[] }
    }
}

/// Lo que viaja de cubo en cubo: X, Y, Z (Q64 crudo).
pub type Paquete = [i128; 3];

/// Una acción ya resuelta (la función de su id, elegida una vez en la carga).
pub type Accion = fn(&Cubo, Paquete, Paquete, i64, &Datos) -> Paquete;

/// Un cubo: su acción, su sentido, qué tabla lee y su carga.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cubo {
    pub accion: u8,
    /// 1 = horario (la vuelta retrocede).
    pub horario: bool,
    pub tabla: u8,
    pub carga: [i128; CARGA],
}

impl Cubo {
    /// Un cubo vacío deja pasar el paquete tal cual.
    pub const VACIO: Cubo = Cubo { accion: 0, horario: false, tabla: 0, carga: [0; CARGA] };

    /// **Vuelta:** la forma de una vuelta de tabla alrededor de un pivote. Carga: 0 pivote X,
    /// 1 pivote Y, 2 bits de la vuelta, 3 inicio.
    pub fn vuelta(pivote: Punto2, bits: u8, inicio: u32, tabla: u8, horario: bool) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = pivote.x.0;
        c[1] = pivote.y.0;
        c[2] = bits as i128;
        c[3] = inicio as i128;
        Cubo { accion: id::VUELTA, horario, tabla, carga: c }
    }

    /// **Suma en Z:** la altura parte de `z0` y suma `cantidad` repartida en `ticks` (al más
    /// cercano entre medio, exacta cada `ticks`). Carga: 0 Z de partida, 1 cantidad, 2 ticks;
    /// 3 a 5, lo que la carga calcula una vez para que la lectura no divida (ver [`sumado`]).
    pub fn suma(z0: Q64, cantidad: Q64, ticks: u64) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = z0.0;
        c[1] = cantidad.0;
        c[2] = ticks as i128;
        // |cantidad| = cociente·ticks + resto (el resto < ticks); y el recíproco del resto,
        // ⌊resto · 2⁶⁴ / ticks⌋ (< 2⁶⁴): la lectura multiplica en lugar de dividir.
        let (m, n) = (cantidad.0.unsigned_abs(), ticks.max(1) as u128);
        let (cociente, resto) = (m / n, m % n);
        c[3] = cociente as i128;
        c[4] = ((resto << 64) / n) as i128;
        c[5] = resto as i128;
        Cubo { accion: id::SUMA, carga: c, ..Cubo::VACIO }
    }

    /// **Cónica:** en la vuelta v resta v · b[k] (la tabla `tabla`). Carga: 2 bits, 3 inicio.
    pub fn conica(bits: u8, inicio: u32, tabla: u8, horario: bool) -> Cubo {
        let mut c = [0; CARGA];
        c[2] = bits as i128;
        c[3] = inicio as i128;
        Cubo { accion: id::CONICA, horario, tabla, carga: c }
    }

    /// **Dado:** el eje local i va al eje `eje[i]` con signo `signo[i]`, y se apoya en `apoyo`.
    /// Carga: 0 ejes (2 bits cada uno), 1 signos (un bit cada uno), 2–4 el apoyo.
    pub fn dado(eje: [u8; 3], signo: [i8; 3], apoyo: Paquete) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = (eje[0] | eje[1] << 2 | eje[2] << 4) as i128;
        c[1] = ((signo[0] < 0) as i128) | ((signo[1] < 0) as i128) << 1 | ((signo[2] < 0) as i128) << 2;
        c[2..5].copy_from_slice(&apoyo);
        Cubo { accion: accion::DADO, carga: c, ..Cubo::VACIO }
    }

    /// **Forma:** el recorrido número `n` de los datos (Forma de `canales`), con t dentro de la
    /// vuelta. Carga: 0 el número.
    pub fn forma(n: u8) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = n as i128;
        Cubo { accion: accion::FORMA, carga: c, ..Cubo::VACIO }
    }

    /// **Perfil:** la altura número `n` de los datos (Perfil de `canales`). Carga: 0 el número.
    pub fn perfil(n: u8) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = n as i128;
        Cubo { accion: accion::PERFIL, carga: c, ..Cubo::VACIO }
    }

    /// **Secuencia:** la secuencia número `n` de los datos. `altura` = false: da X e Y (un
    /// recorrido); true: da la Z (un perfil: la X de su tabla es la altura). Carga: 0 el número,
    /// 1 si es altura.
    pub fn secuencia(n: u8, altura: bool) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = n as i128;
        c[1] = altura as i128;
        Cubo { accion: accion::SECUENCIA, carga: c, ..Cubo::VACIO }
    }

    /// **Secuencia con el reloj de bits:** la número `n` de `Datos::bits` (el pedazo son los
    /// bits altos de t). Carga: 0 el número, 1 si es altura, 2 = 1 (el reloj).
    pub fn secuencia_bits(n: u8, altura: bool) -> Cubo {
        let mut c = Cubo::secuencia(n, altura);
        c.carga[2] = 1;
        c
    }

    /// **Maya:** el paquete es un punto del lienzo (u, v en mm; z la altura, < 0 hacia adentro)
    /// y sale en el bloque de lados `lados`, en la cara que diga la palabra. Carga: 0 la palabra,
    /// 1–3 los lados.
    pub fn maya(m: crate::maya::Maya, lados: [i128; 3]) -> Cubo {
        let mut c = [0; CARGA];
        c[0] = m.0 as i128;
        c[1..4].copy_from_slice(&lados);
        Cubo { accion: accion::MAYA, carga: c, ..Cubo::VACIO }
    }

    /// **Dirección** (el contador como dirección): el tick se lee por campos, `[… | carril |
    /// local]`, con `bits_local` bits de local (pedazo y posición) y `bits_carril` de carril; lee
    /// el carril `base + carril` de `Datos::bits` en su tick local, desde su punto de partida.
    /// La tabla `tabla` (de `Datos::puntos`) tiene por carril: x = su largo en ticks, y = su punto
    /// de partida (un carril cerrado da la vuelta desde ahí) o −1 si es abierto. Lo que el campo
    /// direcciona de más (local después del largo, carril después del último) queda quieto: en
    /// el punto de partida (cerrado) o en la punta (abierto). Carga: 0 la tabla, 1 bits_local,
    /// 2 bits_carril, 3 la base, 4 cuántos carriles.
    pub fn direccion(tabla: u8, bits_local: u32, bits_carril: u32, base: u8, n: u8) -> Cubo {
        let mut c = [0; CARGA];
        c[..5].copy_from_slice(&[tabla as i128, bits_local as i128, bits_carril as i128, base as i128, n as i128]);
        Cubo { accion: accion::DIRECCION, carga: c, ..Cubo::VACIO }
    }

    /// **Escalón:** la Z de la pasada, z = máx(paso·(pasada + 1), tope): la pasada en los bits
    /// del contador desde `bits_hasta_pasada` (`bits_pasada` bits); el paso y el tope, del carril
    /// (tabla de `Datos::puntos`: x = paso, y = tope; los dos < 0). El carril se lee del contador
    /// como en la Dirección. Carga: 0 la tabla, 1 bits_local, 2 bits_carril, 3 bits_hasta_pasada,
    /// 4 bits_pasada, 5 cuántos carriles.
    pub fn escalon(tabla: u8, bits_local: u32, bits_carril: u32, bits_hasta_pasada: u32, bits_pasada: u32, n: u8) -> Cubo {
        let mut c = [0; CARGA];
        c[..6].copy_from_slice(&[tabla as i128, bits_local as i128, bits_carril as i128, bits_hasta_pasada as i128, bits_pasada as i128, n as i128]);
        Cubo { accion: accion::ESCALON, carga: c, ..Cubo::VACIO }
    }

    /// **Seguir:** el paquete del vecino de la izquierda más un corrimiento. Carga: 0–2.
    pub fn seguir(corrimiento: Paquete) -> Cubo {
        let mut c = [0; CARGA];
        c[..3].copy_from_slice(&corrimiento);
        Cubo { accion: accion::SEGUIR, carga: c, ..Cubo::VACIO }
    }

    /// La acción del cubo en el tick `t`: recibe el paquete por atrás, el del vecino por la
    /// izquierda, y entrega el suyo por adelante.
    pub fn actuar(&self, entra: Paquete, vecino: Paquete, t: i64, d: &Datos) -> Paquete {
        let tablas = d.puntos;
        let c = &self.carga;
        let mut p = entra;
        // El índice de una vuelta en el tick t (sin estado: del contador y la carga).
        let indice = |bits: i64, inicio: i64| {
            let k = if self.horario { inicio - t } else { inicio + t };
            (k & ((1i64 << bits) - 1)) as usize
        };
        match self.accion {
            0 => {}
            a if a == id::VUELTA => {
                let v = tablas[self.tabla as usize][indice(c[2] as i64, c[3] as i64)];
                p[0] += c[0] + v.x.0;
                p[1] += c[1] + v.y.0;
            }
            a if a == id::SUMA => {
                p[2] += sumado(c, t);
            }
            a if a == id::CONICA => {
                let (bits, inicio) = (c[2] as i64, c[3] as i64);
                let n = 1i64 << bits;
                let k = indice(bits, inicio);
                // Las veces que el índice pasó por 0 desde el arranque (correr bits, no dividir).
                let hecho = if self.horario { (n - inicio) & (n - 1) } else { inicio };
                let vueltas = (hecho + t) >> bits;
                let b = tablas[self.tabla as usize][k];
                p[0] -= b.x.0 * vueltas as i128;
                p[1] -= b.y.0 * vueltas as i128;
            }
            a if a == accion::DADO => {
                let mut q = [0i128; 3];
                for i in 0..3 {
                    let eje = ((c[0] >> (2 * i)) & 3) as usize;
                    q[eje] = if (c[1] >> i) & 1 == 1 { -p[i] } else { p[i] };
                }
                p = [q[0] + c[2], q[1] + c[3], q[2] + c[4]];
            }
            a if a == accion::SEGUIR => {
                p = [vecino[0] + c[0], vecino[1] + c[1], vecino[2] + c[2]];
            }
            a if a == accion::MAYA => {
                p = crate::maya::Maya(c[0] as u64).leer([c[1], c[2], c[3]], p).0;
            }
            a if a == accion::FORMA => {
                let f = &d.formas[c[0] as usize];
                let l = f.largo;
                let u = if !f.cerrada { t.clamp(0, l) } else if t > 0 && t % l == 0 { l } else { t.rem_euclid(l) };
                let q = f.punto(u, tablas);
                p[0] += q.x.0;
                p[1] += q.y.0;
            }
            a if a == accion::PERFIL => {
                p[2] += d.perfiles[c[0] as usize].z(t).0;
            }
            // Las que se escribieron después: la misma función que resuelve la carga.
            a if a == accion::SECUENCIA || a == accion::DIRECCION || a == accion::ESCALON => {
                return resolver_cubo(self)(self, p, vecino, t, d);
            }
            _ => {}
        }
        p
    }
}

/// La secuencia con el reloj de bits (cerrada: t dentro de la vuelta).
/// **Lo sumado en t** por una Suma: z0 ± ⌊(|cantidad|·t + ticks/2) / ticks⌋, la recta ideal
/// redondeada al más cercano (exacta cada `ticks`). Con |cantidad| = cociente·ticks + resto, es
/// cociente·t + ⌊(resto·t + ticks/2) / ticks⌋ exactamente; la segunda parte, chica (el resto es
/// menor que los ticks), con el recíproco y la corrección del resto: primero t por el recíproco
/// (a lo sumo uno de menos), después las mismas tres comprobaciones siempre (el tiempo no
/// depende del dato: tiempo real). Sin dividir.
#[inline(always)]
fn sumado(c: &[i128; CARGA], t: i64) -> i128 {
    let (n, t) = (c[2] as u128, t.max(0) as u128);
    let (cociente, recip, resto) = (c[3] as u128, c[4] as u128, c[5] as u128);
    let x = resto * t + n / 2;
    let mut q = (recip * t) >> 64;
    q += ((q + 1) * n <= x) as u128;
    q += ((q + 1) * n <= x) as u128;
    q -= (q * n > x) as u128;
    let s = cociente.saturating_mul(t).saturating_add(q).min(i128::MAX as u128) as i128;
    c[0] + if c[1] < 0 { -s } else { s }
}

fn secuencia_bits_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
    let s = &d.bits[c.carga[0] as usize];
    let q = s.punto(t.clamp(0, s.largo()), d.puntos);
    let alt = -c.carga[1];
    p[0] += q.x.0 & !alt;
    p[1] += q.y.0 & !alt;
    p[2] += q.x.0 & alt;
    p
}

/// El carril que direcciona el contador (y si existe).
#[inline(always)]
fn carril_de(t: i64, bits_local: i64, bits_carril: i64, n: i64) -> (usize, bool) {
    let crudo = (t >> bits_local) & ((1i64 << bits_carril) - 1);
    (crudo.min(n - 1) as usize, crudo < n)
}

/// La Dirección (ver `Cubo::direccion`).
fn direccion_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
    let k = c.carga.map(|v| v as i64);
    let (car, existe) = carril_de(t, k[1], k[2], k[4]);
    let local = t & ((1i64 << k[1]) - 1);
    let e = d.puntos[k[0] as usize][car];
    // El largo y la partida son ticks (enteros guardados en la tabla), no medidas.
    let (largo, y) = (e.x.0 as i64, e.y.0 as i64);
    let abierto = y >> 63;
    let partida = y & !abierto;
    // Dentro del largo: desde el punto de partida, dando la vuelta (una resta, sin dividir).
    let mut u = local + partida;
    u -= largo & -((u >= largo) as i64);
    // Fuera (lo que el campo direcciona de más): quieto en la partida o en la punta.
    let quieto = (largo & abierto) | (partida & !abierto);
    let dentro = -((existe && local < largo) as i64);
    let u = (u & dentro) | (quieto & !dentro);
    let q = d.bits[k[3] as usize + car].punto(u, d.puntos);
    p[0] += q.x.0;
    p[1] += q.y.0;
    p
}

/// El Escalón (ver `Cubo::escalon`).
fn escalon_directo(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
    let k = c.carga.map(|v| v as i64);
    let (car, _) = carril_de(t, k[1], k[2], k[5]);
    let pasada = (t >> k[3]) & ((1i64 << k[4]) - 1);
    let e = d.puntos[k[0] as usize][car];
    p[2] += (e.x.0 * (pasada + 1) as i128).max(e.y.0);
    p
}

/// La acción de un cubo, resuelta en la carga (la secuencia elige su reloj por la carga).
fn resolver_cubo(c: &Cubo) -> Accion {
    match c.accion {
        a if a == accion::SECUENCIA && c.carga[2] == 1 => secuencia_bits_directa,
        a if a == accion::DIRECCION => direccion_directa,
        a if a == accion::ESCALON => escalon_directo,
        a => resolver(a),
    }
}

/// La función de cada acción, para resolverla una vez en la carga (el código W elige la acción;
/// la lectura ya no decide nada). Cada una hace solo lo suyo.
fn resolver(accion: u8) -> Accion {
    fn vuelta(c: &Cubo, p: Paquete, v: Paquete, t: i64, d: &Datos) -> Paquete {
        c.actuar(p, v, t, d)
    }
    // Las de más uso, sin pasar por la elección: Vuelta, Cónica y Suma escritas directo.
    fn vuelta_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
        let tb = d.puntos;
        let (inicio, bits) = (c.carga[3] as i64, c.carga[2] as i64);
        let k = if c.horario { inicio - t } else { inicio + t };
        let w = tb[c.tabla as usize][(k & ((1i64 << bits) - 1)) as usize];
        p[0] += c.carga[0] + w.x.0;
        p[1] += c.carga[1] + w.y.0;
        p
    }
    fn conica_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
        let tb = d.puntos;
        let (bits, inicio) = (c.carga[2] as i64, c.carga[3] as i64);
        let n = 1i64 << bits;
        let k = if c.horario { inicio - t } else { inicio + t };
        let hecho = if c.horario { (n - inicio) & (n - 1) } else { inicio };
        let vueltas = (hecho + t) >> bits;
        let b = tb[c.tabla as usize][(k & (n - 1)) as usize];
        p[0] -= b.x.0 * vueltas as i128;
        p[1] -= b.y.0 * vueltas as i128;
        p
    }
    fn suma_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, _d: &Datos) -> Paquete {
        p[2] += sumado(&c.carga, t);
        p
    }
    fn forma_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
        let f = &d.formas[c.carga[0] as usize];
        let l = f.largo;
        let u = if !f.cerrada { t.clamp(0, l) } else if t > 0 && t % l == 0 { l } else { t.rem_euclid(l) };
        let q = f.punto(u, d.puntos);
        p[0] += q.x.0;
        p[1] += q.y.0;
        p
    }
    fn perfil_directo(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
        p[2] += d.perfiles[c.carga[0] as usize].z(t).0;
        p
    }
    fn secuencia_directa(c: &Cubo, mut p: Paquete, _v: Paquete, t: i64, d: &Datos) -> Paquete {
        let s = &d.secuencias[c.carga[0] as usize];
        let q = s.punto(s.en_vuelta(t), d.puntos);
        // Recorrido: X e Y; altura: la X de la tabla va a Z (máscaras, sin decidir).
        let alt = -c.carga[1];
        p[0] += q.x.0 & !alt;
        p[1] += q.y.0 & !alt;
        p[2] += q.x.0 & alt;
        p
    }
    fn maya_directa(c: &Cubo, p: Paquete, _v: Paquete, _t: i64, _d: &Datos) -> Paquete {
        crate::maya::Maya(c.carga[0] as u64).leer([c.carga[1], c.carga[2], c.carga[3]], p).0
    }
    fn dado_directo(c: &Cubo, p: Paquete, _v: Paquete, _t: i64, _d: &Datos) -> Paquete {
        let k = &c.carga;
        let mut q = [0i128; 3];
        for i in 0..3 {
            // El signo con una máscara (sin decidir): −1 si el bit está prendido.
            let m = -((k[1] >> i) & 1);
            q[((k[0] >> (2 * i)) & 3) as usize] = (p[i] ^ m) - m;
        }
        [q[0] + k[2], q[1] + k[3], q[2] + k[4]]
    }
    match accion {
        a if a == accion::DADO => dado_directo,
        a if a == accion::MAYA => maya_directa,
        a if a == accion::FORMA => forma_directa,
        a if a == accion::PERFIL => perfil_directo,
        a if a == accion::SECUENCIA => secuencia_directa,
        a if a == id::VUELTA => vuelta_directa,
        a if a == id::CONICA => conica_directa,
        a if a == id::SUMA => suma_directa,
        _ => vuelta,
    }
}

/// El bloque: 8 × 4 carriles, 7 etapas a lo hondo, y qué carriles están encendidos.
#[derive(Clone)]
pub struct Bloque {
    pub cubos: [[[Cubo; ETAPAS]; COLUMNAS]; FILAS],
    /// Un bit por carril (fila · 4 + columna).
    pub encendidos: u32,
    /// Ningún cubo lee a su vecino: cada carril puede ir solo, de punta a punta.
    pub sin_acople: bool,
    /// La acción de cada cubo, resuelta en la carga.
    acciones: [[[Accion; ETAPAS]; COLUMNAS]; FILAS],
    /// Las etapas con cubo de cada carril, en orden, y cuántas son (resuelto en la carga).
    etapas: [[([u8; ETAPAS], u8); COLUMNAS]; FILAS],
}

impl Default for Bloque {
    fn default() -> Self {
        Bloque {
            cubos: [[[Cubo::VACIO; ETAPAS]; COLUMNAS]; FILAS],
            encendidos: 0,
            sin_acople: true,
            acciones: [[[resolver(0); ETAPAS]; COLUMNAS]; FILAS],
            etapas: [[([0; ETAPAS], 0); COLUMNAS]; FILAS],
        }
    }
}

impl Bloque {
    pub fn poner(&mut self, fila: usize, columna: usize, etapa: usize, cubo: Cubo) {
        self.cubos[fila][columna][etapa] = cubo;
        self.acciones[fila][columna][etapa] = resolver_cubo(&cubo);
        self.encendidos |= 1 << (fila * COLUMNAS + columna);
        // La lista de etapas con cubo del carril, en orden (una vez, en la carga).
        let mut lista = [0u8; ETAPAS];
        let mut n = 0u8;
        for (e, c) in self.cubos[fila][columna].iter().enumerate() {
            if c.accion != 0 {
                lista[n as usize] = e as u8;
                n += 1;
            }
        }
        self.etapas[fila][columna] = (lista, n);
        if cubo.accion == accion::SEGUIR {
            self.sin_acople = false;
        }
    }

    /// La lectura de un carril sin acople, con todo resuelto en la carga: recorre solo sus
    /// etapas con cubo y llama directo a la acción de cada uno (no decide nada).
    pub fn leer_carril(&self, fila: usize, columna: usize, t: i64, tablas: &[&[Punto2]]) -> Paquete {
        self.leer_carril_con(fila, columna, t, &Datos::de_tablas(tablas))
    }

    /// Como `leer_carril`, con todos los datos (tablas, formas, perfiles).
    pub fn leer_carril_con(&self, fila: usize, columna: usize, t: i64, tablas: &Datos) -> Paquete {
        let (lista, n) = &self.etapas[fila][columna];
        let mut p = [0i128; 3];
        for &e in &lista[..*n as usize] {
            let e = e as usize;
            p = (self.acciones[fila][columna][e])(&self.cubos[fila][columna][e], p, [0; 3], t, tablas);
        }
        p
    }

    /// Una lectura en el tick `t`: cada carril encendido pasa su paquete de etapa en etapa.
    /// Devuelve lo que sale por adelante de cada carril.
    pub fn leer(&self, t: i64, tablas: &[&[Punto2]]) -> [[Paquete; COLUMNAS]; FILAS] {
        self.leer_con(t, &Datos::de_tablas(tablas))
    }

    /// Como `leer`, con todos los datos (tablas, formas, perfiles).
    pub fn leer_con(&self, t: i64, tablas: &Datos) -> [[Paquete; COLUMNAS]; FILAS] {
        // Solo los carriles encendidos, en una lista corta (sin copiar la grilla entera).
        let mut lista = [0u8; FILAS * COLUMNAS];
        let mut nl = 0usize;
        let mut resta = self.encendidos;
        while resta != 0 {
            lista[nl] = resta.trailing_zeros() as u8;
            resta &= resta - 1;
            nl += 1;
        }
        let mut llega = [[[0i128; 3]; COLUMNAS]; FILAS];
        if self.sin_acople {
            // Sin acoples, cada carril va de punta a punta solo (lo que le llega a un vecino no
            // importa).
            // Con las acciones resueltas en la carga (las mismas que la lectura de un carril).
            for &k in &lista[..nl] {
                let (f, c) = (k as usize / COLUMNAS, k as usize % COLUMNAS);
                llega[f][c] = self.leer_carril_con(f, c, t, tablas);
            }
            return llega;
        }
        let mut antes = [[0i128; 3]; FILAS * COLUMNAS];
        let mut ahora = antes;
        for e in 0..ETAPAS {
            for &k in &lista[..nl] {
                let k = k as usize;
                let cubo = &self.cubos[k / COLUMNAS][k % COLUMNAS][e];
                let vecino = if k % COLUMNAS > 0 { antes[k - 1] } else { [0; 3] };
                let accion = self.acciones[k / COLUMNAS][k % COLUMNAS][e];
                ahora[k] = if cubo.accion == 0 { antes[k] } else { accion(cubo, antes[k], vecino, t, tablas) };
            }
            for &k in &lista[..nl] {
                antes[k as usize] = ahora[k as usize];
            }
        }
        for &k in &lista[..nl] {
            llega[k as usize / COLUMNAS][k as usize % COLUMNAS] = antes[k as usize];
        }
        llega
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// El simplificador de la carga (lo que se puede resolver una vez, se resuelve en la carga)
// ──────────────────────────────────────────────────────────────────────────────

/// Lo que hizo el simplificador.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Simplificado {
    /// Cubos que un Seguir reemplazaba (no llegaban a ningún lado).
    pub sacados: usize,
    /// Pares de dados seguidos fundidos en uno.
    pub dados_fundidos: usize,
    /// Pares de sumas constantes juntadas.
    pub sumas_juntadas: usize,
}

impl Cubo {
    fn partes_dado(&self) -> ([usize; 3], [i128; 3], [i128; 3]) {
        let c = &self.carga;
        let eje = [(c[0] & 3) as usize, ((c[0] >> 2) & 3) as usize, ((c[0] >> 4) & 3) as usize];
        let signo = [1 - 2 * (c[1] & 1), 1 - 2 * ((c[1] >> 1) & 1), 1 - 2 * ((c[1] >> 2) & 1)];
        (eje, signo, [c[2], c[3], c[4]])
    }

    /// **Dos dados seguidos en uno** (primero `self`, después `otro`): el grupo de los 24 es
    /// cerrado, la composición es otro dado; el apoyo de `self` pasa por `otro`.
    pub fn componer_dado(&self, otro: &Cubo) -> Cubo {
        let (e1, s1, a1) = self.partes_dado();
        let (e2, s2, a2) = otro.partes_dado();
        let mut eje = [0u8; 3];
        let mut signo = [1i8; 3];
        for i in 0..3 {
            eje[i] = e2[e1[i]] as u8;
            signo[i] = (s1[i] * s2[e1[i]]) as i8;
        }
        let mut apoyo = a2;
        for j in 0..3 {
            apoyo[e2[j]] += s2[j] * a1[j];
        }
        Cubo::dado(eje, signo, apoyo)
    }
}

/// Lo que comparten los carriles: grupos con el mismo principio (los cubos antes del primer dado
/// o maya), que se calcula una vez por tick para todos.
#[derive(Copy, Clone, Debug)]
pub struct Compartido {
    /// Por grupo: el carril que calcula el principio, cuántas etapas lo forman, y los carriles.
    grupos: [(u8, u8, u32); FILAS * COLUMNAS],
    n: usize,
}

impl Compartido {
    /// Cuántos grupos hay, y cuántos carriles tiene el más grande.
    pub fn resumen(&self) -> (usize, usize) {
        (self.n, self.grupos[..self.n].iter().map(|g| g.2.count_ones() as usize).max().unwrap_or(0))
    }
}

impl Bloque {
    /// **Simplificar en la carga:** sacar lo que un Seguir reemplaza, fundir dados seguidos en
    /// uno y juntar sumas constantes seguidas. Las etapas no se corren (el Seguir lee a su vecino
    /// en su etapa), y **un carril que otro lee con Seguir no se toca**: sus paquetes de mitad de
    /// camino son dato de su vecino. La lectura da lo mismo, bit a bit.
    pub fn simplificar(&mut self) -> Simplificado {
        let mut h = Simplificado::default();
        for f in 0..FILAS {
            for c in 0..COLUMNAS {
                if self.encendidos & (1 << (f * COLUMNAS + c)) == 0 {
                    continue;
                }
                let leido = c + 1 < COLUMNAS && self.cubos[f][c + 1].iter().any(|x| x.accion == accion::SEGUIR);
                if leido {
                    continue;
                }
                let mut cs = self.cubos[f][c];
                if let Some(s) = (0..ETAPAS).rev().find(|&e| cs[e].accion == accion::SEGUIR) {
                    for cubo in cs.iter_mut().take(s) {
                        if cubo.accion != 0 {
                            *cubo = Cubo::VACIO;
                            h.sacados += 1;
                        }
                    }
                }
                let mut cambio = true;
                while cambio {
                    cambio = false;
                    let activos: [usize; ETAPAS] = core::array::from_fn(|i| i);
                    let act: [usize; ETAPAS] = {
                        let mut v = [usize::MAX; ETAPAS];
                        let mut n = 0;
                        for &e in &activos {
                            if cs[e].accion != 0 {
                                v[n] = e;
                                n += 1;
                            }
                        }
                        v
                    };
                    for w in act.windows(2) {
                        let (i, j) = (w[0], w[1]);
                        if j == usize::MAX {
                            break;
                        }
                        if cs[i].accion == accion::DADO && cs[j].accion == accion::DADO {
                            cs[i] = cs[i].componer_dado(&cs[j]);
                            cs[j] = Cubo::VACIO;
                            h.dados_fundidos += 1;
                            cambio = true;
                            break;
                        }
                        if cs[i].accion == id::SUMA && cs[j].accion == id::SUMA && cs[i].carga[1] == 0 && cs[j].carga[1] == 0 {
                            cs[i] = Cubo::suma(Q64(cs[i].carga[0] + cs[j].carga[0]), Q64::CERO, 1);
                            cs[j] = Cubo::VACIO;
                            h.sumas_juntadas += 1;
                            cambio = true;
                            break;
                        }
                    }
                }
                for (e, &cubo) in cs.iter().enumerate() {
                    if cubo != self.cubos[f][c][e] {
                        self.poner(f, c, e, cubo);
                    }
                }
            }
        }
        h
    }

    /// **Lo compartido:** agrupa los carriles con el mismo principio (los cubos antes del primer
    /// dado o maya). Solo sin acoples (con un Seguir, cada carril va por etapas).
    pub fn compartir(&self) -> Compartido {
        let mut comp = Compartido { grupos: [(0, 0, 0); FILAS * COLUMNAS], n: 0 };
        if !self.sin_acople {
            return comp;
        }
        let principio = |k: usize| {
            let (lista, n) = &self.etapas[k / COLUMNAS][k % COLUMNAS];
            let cs = &self.cubos[k / COLUMNAS][k % COLUMNAS];
            let largo = lista[..*n as usize].iter().position(|&e| cs[e as usize].accion == accion::DADO || cs[e as usize].accion == accion::MAYA).unwrap_or(*n as usize);
            (largo, lista, cs)
        };
        let mut resta = self.encendidos;
        while resta != 0 {
            let k = resta.trailing_zeros() as usize;
            resta &= resta - 1;
            let (largo, lista, cs) = principio(k);
            let igual = |g: &(u8, u8, u32)| {
                let (l2, lista2, cs2) = principio(g.0 as usize);
                largo > 0 && l2 == largo && (0..largo).all(|i| cs[lista[i] as usize] == cs2[lista2[i] as usize])
            };
            match comp.grupos[..comp.n].iter_mut().find(|g| igual(g)) {
                Some(g) => g.2 |= 1 << k,
                None => {
                    comp.grupos[comp.n] = (k as u8, largo as u8, 1 << k);
                    comp.n += 1;
                }
            }
        }
        comp
    }

    /// La lectura con lo compartido: el principio de cada grupo una vez, el resto por carril.
    /// Da lo mismo que `leer_con`, bit a bit.
    pub fn leer_compartido(&self, comp: &Compartido, t: i64, datos: &Datos) -> [[Paquete; COLUMNAS]; FILAS] {
        if comp.n == 0 {
            return self.leer_con(t, datos);
        }
        let mut llega = [[[0i128; 3]; COLUMNAS]; FILAS];
        for &(lider, largo, miembros) in &comp.grupos[..comp.n] {
            let (fl, cl) = (lider as usize / COLUMNAS, lider as usize % COLUMNAS);
            let (lista, _) = &self.etapas[fl][cl];
            let mut p = [0i128; 3];
            for &e in &lista[..largo as usize] {
                p = (self.acciones[fl][cl][e as usize])(&self.cubos[fl][cl][e as usize], p, [0; 3], t, datos);
            }
            let mut resta = miembros;
            while resta != 0 {
                let k = resta.trailing_zeros() as usize;
                resta &= resta - 1;
                let (f, c) = (k / COLUMNAS, k % COLUMNAS);
                let (lista, n) = &self.etapas[f][c];
                let mut q = p;
                for &e in &lista[largo as usize..*n as usize] {
                    q = (self.acciones[f][c][e as usize])(&self.cubos[f][c][e as usize], q, [0; 3], t, datos);
                }
                llega[f][c] = q;
            }
        }
        llega
    }
}

#[cfg(test)]
mod pruebas_simplificar {
    extern crate std;
    use super::*;

    #[test]
    fn simplificar_da_lo_mismo_y_dice_que_hizo() {
        let tablas: [&[Punto2]; 0] = [];
        let datos = Datos::de_tablas(&tablas);
        let mut bl = Bloque::default();
        let d1 = Cubo::dado([1, 2, 0], [1, -1, 1], [5, 6, 7]);
        let d2 = Cubo::dado([2, 0, 1], [-1, 1, -1], [11, -3, 2]);
        let fundir = [Cubo::suma(Q64::CERO, Q64::UNO, 100), d1, d2, Cubo::suma(Q64::de_entero(2), Q64::CERO, 1), Cubo::suma(Q64::de_entero(-5), Q64::CERO, 1)];
        // Fila 1: una rampa, dos dados seguidos y dos sumas constantes seguidas (nadie lo lee).
        for (e, c) in fundir.into_iter().enumerate() {
            bl.poner(1, 0, e, c);
        }
        // Fila 0: lo mismo, pero lo lee el Seguir de su vecino (no se toca); y el vecino tiene
        // cubos que su Seguir reemplaza (se sacan).
        for (e, c) in fundir.into_iter().enumerate() {
            bl.poner(0, 0, e, c);
        }
        for (e, c) in [Cubo::suma(Q64::UNO, Q64::UNO, 50), d1, Cubo::seguir([1, 2, 3])].into_iter().enumerate() {
            bl.poner(0, 1, e, c);
        }
        let leido = bl.cubos[0][0];
        let antes: std::vec::Vec<_> = (0..500).step_by(7).map(|t| bl.leer_con(t, &datos)).collect();
        let h = bl.simplificar();
        assert_eq!(h, Simplificado { sacados: 2, dados_fundidos: 1, sumas_juntadas: 1 });
        assert_eq!(bl.cubos[0][0], leido, "el carril que lee el Seguir, sin tocar");
        for (i, t) in (0..500).step_by(7).enumerate() {
            assert_eq!(bl.leer_con(t, &datos), antes[i], "t {t}");
        }
    }

    #[test]
    fn lo_compartido_se_calcula_una_vez_y_da_lo_mismo() {
        let tablas: [&[Punto2]; 0] = [];
        let datos = Datos::de_tablas(&tablas);
        let mut bl = Bloque::default();
        // 6 carriles con el mismo principio (una rampa) y un dado distinto cada uno; uno distinto.
        for k in 0..6usize {
            bl.poner(k / COLUMNAS, k % COLUMNAS, 0, Cubo::suma(Q64::CERO, Q64::UNO, 100));
            bl.poner(k / COLUMNAS, k % COLUMNAS, 1, Cubo::dado([(k % 3) as u8, ((k + 1) % 3) as u8, ((k + 2) % 3) as u8], [1, -1, 1], [k as i128, 0, 0]));
        }
        bl.poner(1, 3, 0, Cubo::suma(Q64::UNO, Q64::UNO, 7));
        let comp = bl.compartir();
        assert_eq!(comp.resumen(), (2, 6));
        for t in (0..1000).step_by(13) {
            assert_eq!(bl.leer_compartido(&comp, t, &datos), bl.leer_con(t, &datos), "t {t}");
        }
    }
}

#[cfg(test)]
mod pruebas_lectura {
    use super::*;
    use crate::canales::{cargar_octavo, OCTAVO};
    use crate::secuencia::{punta_final, Pedazo, SecuenciaBits};

    /// Todas las acciones, en un bloque: leer todos los carriles a la vez da lo mismo que leer
    /// cada carril (y `actuar` da lo mismo que la acción resuelta).
    #[test]
    fn todas_las_acciones_leen_igual_por_los_dos_caminos() {
        let mut oct = [Punto2::ORIGEN; OCTAVO as usize + 1];
        cargar_octavo(&mut oct).unwrap();
        let lista = [Punto2::de_enteros(0, 0), Punto2::de_enteros(10, 5)];
        let dir = [Punto2::new(Q64(1 << 12), Q64(-1))];
        let esc = [Punto2::new(Q64::de_entero(-2), Q64::de_entero(-5))];
        let tablas: [&[Punto2]; 4] = [&oct, &lista, &dir, &esc];
        let p0 = Pedazo::lista(1, 0, 1, 0, 0);
        let pz = [p0, punta_final(&p0)];
        let bits = [SecuenciaBits { pedazos: &pz, bits: 12 }];
        let datos = Datos { puntos: &tablas, formas: &[], perfiles: &[], secuencias: &[], bits: &bits };
        let mut bl = Bloque::default();
        let carriles: [&[Cubo]; 7] = [
            &[Cubo::vuelta(Punto2::ORIGEN, 8, 0, 0, false), Cubo::conica(8, 0, 0, false), Cubo::suma(Q64::CERO, Q64::UNO, 100)],
            &[Cubo::secuencia_bits(0, false), Cubo::suma(Q64::de_entero(-1), Q64::CERO, 1), Cubo::dado([1, 2, 0], [1, -1, 1], [5, 6, 7])],
            &[Cubo::direccion(2, 12, 1, 0, 1), Cubo::escalon(3, 12, 1, 13, 2, 1), Cubo::maya(crate::maya::Maya::estandar(8), [Q64::de_entero(140).0; 3])],
            &[Cubo::secuencia_bits(0, true)],
            &[Cubo::secuencia_bits(0, false)],
            // El acople: en la etapa 1, lo que su vecino de la izquierda hizo en la etapa 0.
            &[Cubo::VACIO, Cubo::seguir([1, 2, 3])],
            &[Cubo::dado([0, 1, 2], [1, 1, 1], [0; 3])],
        ];
        for (k, cs) in carriles.iter().enumerate() {
            for (e, &cubo) in cs.iter().enumerate() {
                bl.poner(k / COLUMNAS, k % COLUMNAS, e, cubo);
            }
        }
        let mut sin = Bloque::default();
        for (k, cs) in carriles.iter().enumerate().filter(|(k, _)| *k != 5) {
            for (e, &cubo) in cs.iter().enumerate() {
                sin.poner(k / COLUMNAS, k % COLUMNAS, e, cubo);
            }
        }
        for t in (0..1 << 15).step_by(37) {
            let todo = sin.leer_con(t, &datos);
            for k in [0usize, 1, 2, 3, 4, 6] {
                assert_eq!(todo[k / COLUMNAS][k % COLUMNAS], sin.leer_carril_con(k / COLUMNAS, k % COLUMNAS, t, &datos), "carril {k}, t {t}");
            }
            // Con acople (Seguir): el camino de las etapas, también con las acciones resueltas.
            let con = bl.leer_con(t, &datos);
            assert_eq!(con[1][1], [con[1][0][0] + 1, con[1][0][1] + 2, con[1][0][2] + 3], "seguir, t {t}");
            for k in [0usize, 1, 2, 3, 4, 6] {
                assert_eq!(con[k / COLUMNAS][k % COLUMNAS], todo[k / COLUMNAS][k % COLUMNAS], "con acople, carril {k}, t {t}");
            }
            // actuar (el camino genérico) da lo mismo que la acción resuelta.
            for cs in carriles.iter() {
                let (mut a, mut b) = ([0i128; 3], [0i128; 3]);
                for c in cs.iter().filter(|c| c.accion != 0) {
                    a = c.actuar(a, [0; 3], t, &datos);
                    b = resolver_cubo(c)(c, b, [0; 3], t, &datos);
                }
                assert_eq!(a, b, "actuar, t {t}");
            }
        }
    }
}
