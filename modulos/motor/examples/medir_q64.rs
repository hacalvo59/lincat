//! Velocidad de las operaciones del Q64 contra las del Q32 (2026-12-06). En un núcleo rápido:
//!     taskset -c 2 cargo run --release -p motor --example medir_q64
use motor::q32::Q32;
use motor::q64::Q64;
use std::hint::black_box as bb;
use std::time::Instant;

fn medir(n: u64, f: impl Fn(u64) -> i128) -> f64 {
    let t = Instant::now();
    let mut acc = 0i128;
    for i in 0..n {
        acc = acc.wrapping_add(f(i));
    }
    bb(acc);
    t.elapsed().as_nanos() as f64 / n as f64
}

fn main() {
    let n = 5_000_000;
    let (a32, b32) = (bb(Q32::de_fraccion(12345, 77)), bb(Q32::de_fraccion(-311, 9)));
    let (a64, b64) = (bb(Q64::de_fraccion(12345, 77)), bb(Q64::de_fraccion(-311, 9)));
    let filas: [(&str, f64, f64); 5] = [
        ("producto", medir(n, |i| a32.mul(Q32(b32.0 + i as i64)).0 as i128), medir(n, |i| a64.mul(Q64(b64.0 + i as i128)).0)),
        ("cociente", medir(n, |i| a32.dividir(Q32(b32.0 + i as i64)).unwrap().0 as i128), medir(n, |i| a64.dividir(Q64(b64.0 + i as i128)).unwrap().0)),
        ("raíz", medir(n / 4, |i| Q32(a32.0 + i as i64).raiz().0 as i128), medir(n / 4, |i| Q64(a64.0 + i as i128).raiz().0)),
        ("seno y coseno", medir(n / 4, |i| Q32(a32.0 + i as i64).sin_cos().0 .0 as i128), medir(n / 4, |i| Q64(a64.0 + i as i128).sin_cos().0 .0)),
        ("atan2", medir(n / 4, |i| Q32::atan2(Q32(a32.0 + i as i64), b32).0 as i128), medir(n / 4, |i| Q64::atan2(Q64(a64.0 + i as i128), b64).0)),
    ];
    println!("{:16} {:>10} {:>10} {:>8}", "operación", "Q32 (ns)", "Q64 (ns)", "veces");
    for (nombre, q32, q64) in filas {
        println!("{nombre:16} {q32:10.2} {q64:10.2} {:8.1}", q64 / q32);
    }
}
