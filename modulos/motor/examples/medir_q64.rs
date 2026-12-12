//! Velocidad de las operaciones del Q64 (nanosegundos por operación). En un núcleo rápido:
//!     taskset -c 2 cargo run --release -p motor --example medir_q64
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
    let (a, b) = (bb(Q64::de_fraccion(12345, 77)), bb(Q64::de_fraccion(-311, 9)));
    let filas: [(&str, f64); 5] = [
        ("producto", medir(n, |i| a.mul(Q64(b.0 + i as i128)).0)),
        ("cociente", medir(n, |i| a.dividir(Q64(b.0 + i as i128)).unwrap().0)),
        ("raíz", medir(n / 4, |i| Q64(a.0 + i as i128).raiz().0)),
        ("seno y coseno", medir(n / 4, |i| Q64(a.0 + i as i128).sin_cos().0 .0)),
        ("atan2", medir(n / 4, |i| Q64::atan2(Q64(a.0 + i as i128), b).0)),
    ];
    println!("{:16} {:>10}", "operación", "Q64 (ns)");
    for (nombre, ns) in filas {
        println!("{nombre:16} {ns:10.2}");
    }
}
