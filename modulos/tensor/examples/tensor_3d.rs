//! Experimento (2026-12-05): **el tensor leído a lo hondo.** El tensor son 7 matrices de 8 × 4;
//! siempre se leyó de a una matriz (capa por capa). Mirado como un bloque de tres dimensiones,
//! cada casilla tiene una **fibra** que lo cruza por las capas.
//!
//! 1. Dos formas de guardar el mismo tensor: **por capas** (como hoy: 7 matrices de 32) y **de
//!    costado** (32 fibras de 8: la misma casilla de las 7 capas y una de reserva, 64 bytes
//!    justos, una línea de memoria).
//! 2. Casillas alineadas: en todas las capas, la misma casilla significa lo mismo (para X, Y y
//!    Z: de dónde parte, cuánto se mueve, en cuántos ticks). El punto es la **suma a lo hondo**:
//!    X = Σ capas (parte + mueve · t / ticks).
//! 3. Se mide con 1 tensor y con muchos (cuando el orden en memoria pesa), y se comprueba que
//!    las dos formas dan lo mismo bit a bit.
//! 4. La dirección de un byte: [3 bits de capa][3 de fila][2 de columna].
//!
//!   cargo run --release -p tensor --example tensor_3d

use std::hint::black_box;
use std::time::Instant;

const CAPAS: usize = 7;
const CASILLAS: usize = 32;
/// Las casillas alineadas: para el eje e (0 = X, 1 = Y, 2 = Z), 3e parte, 3e+1 mueve, 3e+2 ticks.
const fn parte(e: usize) -> usize {
    3 * e
}
const fn mueve(e: usize) -> usize {
    3 * e + 1
}
const fn ticks(e: usize) -> usize {
    3 * e + 2
}

/// Las casillas del recíproco de cada eje (las calcula la carga una vez): 9 + 2e alta, 10 + 2e baja.
const fn recip_alta(e: usize) -> usize {
    9 + 2 * e
}
const fn recip_baja(e: usize) -> usize {
    10 + 2 * e
}

/// **La carga** calcula el recíproco: ⌊|mueve| · 2⁶⁴ / ticks⌋, en dos mitades de 64 bits.
fn reciproco(m: i64, n: i64) -> (i64, i64) {
    if n == 0 {
        return (0, 0);
    }
    let r = ((m.unsigned_abs() as u128) << 64) / n as u128;
    ((r >> 64) as u64 as i64, r as u64 as i64)
}

/// **La lectura sin dividir:** multiplica por el recíproco y corre 64 bits; una multiplicación
/// más comprueba el resto y corrige el último bit. Da lo mismo, bit a bit, que dividir.
#[inline(always)]
fn aporte_recip(p: i64, m: i64, n: i64, alta: i64, baja: i64, t: i64) -> i64 {
    if n == 0 {
        return p;
    }
    let t = t.min(n) as u64 as u128;
    let am = m.unsigned_abs() as u128;
    let mut q = (alta as u64 as u128) * t + (((baja as u64 as u128) * t) >> 64);
    if am * t - q * n as u128 >= n as u128 {
        q += 1;
    }
    let q = q as i64;
    p + if m < 0 { -q } else { q }
}

/// Por capas (como hoy).
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct PorCapas {
    m: [[i64; CASILLAS]; CAPAS],
}

/// De costado: 32 fibras de 8 (7 capas + 1 de reserva), cada una de 64 bytes.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct DeCostado {
    f: [[i64; 8]; CASILLAS],
}

/// Lo que aporta una capa en el eje: parte + mueve · t / ticks (una multiplicación y división).
#[inline(always)]
fn aporte(p: i64, m: i64, n: i64, t: i64) -> i64 {
    if n == 0 {
        return p;
    }
    p + (m as i128 * t.min(n) as i128 / n as i128) as i64
}

impl PorCapas {
    /// Solo las capas encendidas (`activas`: un bit por capa, como la casilla de activación).
    #[inline(never)]
    fn punto_activas(&self, t: i64, activas: u8) -> [i64; 3] {
        let mut s = [0i64; 3];
        let mut resta = activas;
        while resta != 0 {
            let l = resta.trailing_zeros() as usize;
            resta &= resta - 1;
            let c = &self.m[l];
            for e in 0..3 {
                s[e] += aporte(c[parte(e)], c[mueve(e)], c[ticks(e)], t);
            }
        }
        s
    }

    /// Solo las encendidas y sin dividir (con el recíproco de la carga).
    #[inline(never)]
    fn punto_recip(&self, t: i64, activas: u8) -> [i64; 3] {
        let mut s = [0i64; 3];
        let mut resta = activas;
        while resta != 0 {
            let l = resta.trailing_zeros() as usize;
            resta &= resta - 1;
            let c = &self.m[l];
            for e in 0..3 {
                s[e] += aporte_recip(c[parte(e)], c[mueve(e)], c[ticks(e)], c[recip_alta(e)], c[recip_baja(e)], t);
            }
        }
        s
    }

    #[inline(never)]
    fn punto(&self, t: i64) -> [i64; 3] {
        let mut s = [0i64; 3];
        for e in 0..3 {
            for c in &self.m {
                s[e] += aporte(c[parte(e)], c[mueve(e)], c[ticks(e)], t);
            }
        }
        s
    }
}

impl DeCostado {
    #[inline(never)]
    fn punto(&self, t: i64) -> [i64; 3] {
        let mut s = [0i64; 3];
        for e in 0..3 {
            let (p, m, n) = (&self.f[parte(e)], &self.f[mueve(e)], &self.f[ticks(e)]);
            for l in 0..CAPAS {
                s[e] += aporte(p[l], m[l], n[l], t);
            }
        }
        s
    }
}

/// La dirección de una casilla en un byte.
const fn direccion(capa: usize, fila: usize, columna: usize) -> u8 {
    ((capa << 5) | (fila << 2) | columna) as u8
}

const fn desarmar(d: u8) -> (usize, usize, usize) {
    ((d >> 5) as usize, ((d >> 2) & 7) as usize, (d & 3) as usize)
}

fn main() {
    // Un generador fijo (los mismos datos siempre).
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut azar = |lo: i64, hi: i64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        lo + (s % (hi - lo) as u64) as i64
    };
    // Experimento del 2026-12-05, con sus propios enteros de 64 bits (2³² por mm).
    let q = |mm: i64| mm << 32;
    // Un maquinado típico: 3 capas encendidas que aportan a X, Y y Z; las demás en cero.
    let mut uno = || {
        let mut a = PorCapas { m: [[0; CASILLAS]; CAPAS] };
        for &capa in &[1usize, 2, 3] {
            for e in 0..3 {
                a.m[capa][parte(e)] = q(azar(-500, 500));
                a.m[capa][mueve(e)] = q(azar(-50, 50));
                a.m[capa][ticks(e)] = azar(1000, 1_000_000);
                let (alta, baja) = reciproco(a.m[capa][mueve(e)], a.m[capa][ticks(e)]);
                a.m[capa][recip_alta(e)] = alta;
                a.m[capa][recip_baja(e)] = baja;
            }
        }
        let mut b = DeCostado { f: [[0; 8]; CASILLAS] };
        for capa in 0..CAPAS {
            for k in 0..CASILLAS {
                b.f[k][capa] = a.m[capa][k];
            }
        }
        (a, b)
    };

    println!("El tensor leído a lo hondo (la suma de las capas en X, Y y Z)\n");
    println!("  tamaño: por capas {} bytes, de costado {} bytes (32 fibras de 64)", core::mem::size_of::<PorCapas>(), core::mem::size_of::<DeCostado>());
    for &n in &[1usize, 1_000, 100_000] {
        let (va, vb): (Vec<PorCapas>, Vec<DeCostado>) = (0..n).map(|_| uno()).unzip();
        let lecturas = 2_000_000usize.max(n);
        // Iguales bit a bit.
        for i in 0..n.min(1000) {
            for t in [0, 777, 123_456, 2_000_000] {
                assert_eq!(va[i].punto(t), vb[i].punto(t));
            }
        }
        let mut acum = 0i64;
        let ini = Instant::now();
        for k in 0..lecturas {
            let p = va[k % n].punto(black_box((k as i64 * 7919) % 1_000_000));
            acum ^= p[0] ^ p[1] ^ p[2];
        }
        let ta = ini.elapsed().as_nanos() as f64 / lecturas as f64;
        let ini = Instant::now();
        for k in 0..lecturas {
            let p = vb[k % n].punto(black_box((k as i64 * 7919) % 1_000_000));
            acum ^= p[0] ^ p[1] ^ p[2];
        }
        let tb = ini.elapsed().as_nanos() as f64 / lecturas as f64;
        let activas = 0b1110u8;
        for i in 0..n.min(1000) {
            assert_eq!(va[i].punto_activas(777, activas), va[i].punto(777));
        }
        let ini = Instant::now();
        for k in 0..lecturas {
            let p = va[k % n].punto_activas(black_box((k as i64 * 7919) % 1_000_000), activas);
            acum ^= p[0] ^ p[1] ^ p[2];
        }
        let tc = ini.elapsed().as_nanos() as f64 / lecturas as f64;
        for i in 0..n.min(1000) {
            for t in [0, 1, 777, 123_456, 999_999, 2_000_000] {
                assert_eq!(va[i].punto_recip(t, activas), va[i].punto(t), "el recíproco da lo mismo bit a bit");
            }
        }
        let ini = Instant::now();
        for k in 0..lecturas {
            let p = va[k % n].punto_recip(black_box((k as i64 * 7919) % 1_000_000), activas);
            acum ^= p[0] ^ p[1] ^ p[2];
        }
        let td = ini.elapsed().as_nanos() as f64 / lecturas as f64;
        println!("  {n:>7} tensores: por capas {ta:6.1} ns · de costado {tb:6.1} · solo encendidas {tc:6.1} · encendidas y sin dividir {td:6.1}  (iguales bit a bit)  [{}]", acum & 0xF);
    }

    // El recíproco contra la división, con datos extremos (signos, t = 0, t = ticks, ticks = 1).
    let mut casos = 0u64;
    for &m in &[1i64, -1, 7, -7, i64::MAX / 4, -(i64::MAX / 4), 500 << 32, -(500 << 32), 123_456_789_012] {
        for &n in &[1i64, 2, 3, 7, 1000, 999_983, 1 << 40] {
            let (alta, baja) = reciproco(m, n);
            for &t in &[0i64, 1, n / 3, n / 2, n - 1, n] {
                assert_eq!(aporte_recip(5, m, n, alta, baja, t), aporte(5, m, n, t), "m {m} n {n} t {t}");
                casos += 1;
            }
        }
    }
    let mut z = 0x1234_5678_9ABC_DEF1u64;
    for _ in 0..1_000_000 {
        z ^= z << 13;
        z ^= z >> 7;
        z ^= z << 17;
        let m = (z as i64) >> (z % 40);
        let n = (z >> 20) as i64 % (1 << 40) + 1;
        let t = (z >> 3) as i64 % (n + 1);
        let (alta, baja) = reciproco(m, n);
        assert_eq!(aporte_recip(0, m, n, alta, baja, t), aporte(0, m, n, t), "m {m} n {n} t {t}");
        casos += 1;
    }
    println!("\n  El recíproco contra la división: {casos} casos (extremos y al azar), todos iguales bit a bit");

    // La dirección de un byte.
    let mut vistas = [false; 256];
    for capa in 0..CAPAS {
        for fila in 0..8 {
            for col in 0..4 {
                let d = direccion(capa, fila, col);
                assert!(!vistas[d as usize], "dirección repetida");
                vistas[d as usize] = true;
                assert_eq!(desarmar(d), (capa, fila, col));
            }
        }
    }
    let usadas = vistas.iter().filter(|v| **v).count();
    println!("\n  Dirección de un byte: {usadas} casillas, cada una con su byte (sobran {} de 256)", 256 - usadas);
    println!("  Un cambio en el bus: 1 byte de dirección + 8 de dato = 9 bytes (el tensor entero: {} bytes)", core::mem::size_of::<PorCapas>());
}
