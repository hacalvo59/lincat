//! Experimento (2026-12-05): **el peor caso del tensor de cubos**, para tiempo real. El
//! determinismo (mismo dato, mismo resultado bit a bit) no depende del tiempo; lo que importa en
//! tiempo real es que el peor caso entre siempre en el ciclo, con margen. Cada lectura se mide
//! sola con el contador de ciclos del procesador: mínimo, mediana, 99 %, 99,99 % y máximo; con 1,
//! 8 y 32 carriles, y 32 acoplados en cadena; en reposo y con el procesador cargado.
//!
//! `TIEMPO_REAL=<núcleo>`: antes de medir, el hilo se fija a ese núcleo, pide prioridad de tiempo
//! real y bloquea la memoria (con las llamadas sin libc de `kernel`; hace falta permiso).
//! Se mide también la lectura **resuelta en la carga** (la acción de cada cubo y la lista de
//! etapas, elegidas una vez; la lectura no decide nada).
//!
//!   cargo run --release -p tensor --example cubos_peor_caso

use funcion_mat::tornillo::angulo;
use motor::q64::{Punto2, Q64};
use tensor::cubos::{Bloque, Cubo, COLUMNAS};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[cfg(target_arch = "x86_64")]
fn ciclos() -> u64 {
    // lfence: que no se adelante ni se atrase la lectura del contador.
    unsafe {
        core::arch::x86_64::_mm_lfence();
        let c = core::arch::x86_64::_rdtsc();
        core::arch::x86_64::_mm_lfence();
        c
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn ciclos() -> u64 {
    use std::sync::OnceLock;
    static INICIO: OnceLock<Instant> = OnceLock::new();
    INICIO.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// Ciclos del contador por nanosegundo (se mide contra el reloj normal durante 200 ms).
fn calibrar() -> f64 {
    let (c0, t0) = (ciclos(), Instant::now());
    while t0.elapsed().as_millis() < 200 {}
    (ciclos() - c0) as f64 / t0.elapsed().as_nanos() as f64
}

fn main() {
    let bits = 16u8;
    let n = 1i64 << bits;
    let (r0, paso) = (Q64::de_entero(10), Q64::de_fraccion(3, 2));
    let (mut a, mut b) = (vec![Punto2::ORIGEN; n as usize], vec![Punto2::ORIGEN; n as usize]);
    angulo(r0, Q64(paso.0 >> 5), bits, 0, &mut a, &mut b).unwrap();
    let tablas: [&[Punto2]; 2] = [&a, &b];

    // La Suma con tiempo fijo: igual bit a bit a la división (la rosca en un carril).
    let mut uno = Bloque::default();
    uno.poner(0, 0, 0, Cubo::vuelta(Punto2::ORIGEN, bits, 0, 0, false));
    uno.poner(0, 0, 1, Cubo::conica(bits, 0, 1, false));
    uno.poner(0, 0, 2, Cubo::suma(Q64::CERO, paso, n as u64));
    for t in (0..10 * n).step_by(3) {
        let z = uno.leer(t, &tablas)[0][0][2];
        let exacta = ((paso.0 as u128 * t as u128 + n as u128 / 2) / n as u128) as i128;
        assert_eq!(z, exacta, "t {t}");
    }

    // Los bloques: k carriles con la rosca; 32 acoplados en cadena (cada uno sigue al de la izquierda).
    let bloque = |k: usize, acople: bool| {
        let mut bl = Bloque::default();
        for i in 0..k {
            let (f, c) = (i / COLUMNAS, i % COLUMNAS);
            if acople && c > 0 {
                bl.poner(f, c, 4, Cubo::seguir([0, Q64::de_entero(1).0, 0]));
            } else {
                bl.poner(f, c, 0, Cubo::vuelta(Punto2::ORIGEN, bits, (i as u32 * 977) % n as u32, 0, i % 2 == 1));
                bl.poner(f, c, 1, Cubo::conica(bits, (i as u32 * 977) % n as u32, 1, i % 2 == 1));
                bl.poner(f, c, 2, Cubo::suma(Q64::CERO, paso, n as u64));
                bl.poner(f, c, 3, Cubo::dado([1, 2, 0], [1, -1, 1], [0, 0, 0]));
            }
        }
        bl
    };
    // Todo lo que se mide se reserva antes (con la memoria bloqueada no se pide más: la regla de
    // no pedir memoria vale también acá).
    const LECTURAS: usize = 400_000;
    let mut med: Vec<u64> = Vec::with_capacity(LECTURAS);
    // Tiempo real, si se pide: núcleo propio, prioridad fija y memoria bloqueada.
    if let Some(cpu) = std::env::var("TIEMPO_REAL").ok().and_then(|v| v.parse::<u16>().ok()) {
        use kernel::nucleos::{bloquear_memoria, fijar_en, prioridad_tiempo_real};
        let r = |x: Result<(), kernel::Errno>| match x {
            Ok(()) => "sí".to_string(),
            Err(e) => format!("no (errno {})", e.0),
        };
        println!("Tiempo real: fijado al núcleo {cpu}: {} · prioridad FIFO 80: {} · memoria bloqueada: {}\n", r(fijar_en(cpu)), r(prioridad_tiempo_real(80)), r(bloquear_memoria()));
    }
    let por_ns = calibrar();
    // El costo de medir (dos lecturas del contador seguidas), para restarlo.
    let base = (0..100_000).map(|_| {
        let c0 = ciclos();
        ciclos() - c0
    }).min().unwrap_or(0);

    let seguido = std::env::var_os("SEGUIDO").is_some();
    // La lectura resuelta da lo mismo, bit a bit, que la general.
    let prueba = bloque(32, false);
    for t in (0..10 * n).step_by(1009) {
        let g = prueba.leer(t, &tablas);
        for i in 0..32 {
            assert_eq!(prueba.leer_carril(i / COLUMNAS, i % COLUMNAS, t, &tablas), g[i / COLUMNAS][i % COLUMNAS], "t {t} carril {i}");
        }
    }
    println!("El peor caso del tensor de cubos (cada lectura medida sola; ns; contador {})\n", if seguido { "seguido, de a 5 ticks" } else { "saltando al azar" });
    println!("  {:<34} {:>7} {:>7} {:>7} {:>8} {:>8}", "", "mínimo", "mediana", "99 %", "99,99 %", "máximo");
    // SOLO_REPOSO=1: sin la carga de hilos propios (la carga va en otro proceso, en otros núcleos).
    let pasadas: &[bool] = if std::env::var_os("SOLO_REPOSO").is_some() { &[false] } else { &[false, true] };
    for &cargado in pasadas {
        // La carga: tantos hilos como núcleos menos uno, trabajando sin parar.
        let sigue = Arc::new(AtomicBool::new(true));
        let mut hilos = Vec::new();
        if cargado {
            let nucleos = std::thread::available_parallelism().map_or(4, |v| v.get());
            for h in 0..nucleos.saturating_sub(1) {
                let s = sigue.clone();
                hilos.push(std::thread::spawn(move || {
                    let mut v = vec![h as u64; 1 << 20];
                    let mut i = 0usize;
                    while s.load(Ordering::Relaxed) {
                        v[i & ((1 << 20) - 1)] = v[(i * 7919) & ((1 << 20) - 1)].wrapping_mul(6364136223846793005).wrapping_add(1);
                        i = i.wrapping_add(1);
                    }
                    black_box(v[0])
                }));
            }
        }
        for (nombre, k, acople, resuelto) in [
            ("1 carril", 1, false, false),
            ("1 carril, resuelto en la carga", 1, false, true),
            ("8 carriles", 8, false, false),
            ("8 carriles, resueltos", 8, false, true),
            ("32 carriles", 32, false, false),
            ("32 carriles, resueltos", 32, false, true),
            ("32 carriles acoplados en cadena", 32, true, false),
        ] {
            let bl = bloque(k, acople);
            let lecturas = LECTURAS;
            med.clear();
            let mut acum = 0i128;
            for i in 0..lecturas {
                // SEGUIDO=1: el contador avanza de a uno (como en la ejecución real); si no, salta al azar.
                let t = black_box(if seguido { i as i64 * 5 % (10 * n) } else { (i as i64 * 7919) % (10 * n) });
                let c0 = ciclos();
                if resuelto {
                    for j in 0..k {
                        acum ^= bl.leer_carril(j / COLUMNAS, j % COLUMNAS, t, &tablas)[0];
                    }
                } else {
                    let s = bl.leer(t, &tablas);
                    acum ^= s[0][0][0] ^ s[7][3][1];
                }
                let c1 = ciclos();
                med.push(c1 - c0 - base.min(c1 - c0));
            }
            black_box(acum);
            med.sort_unstable();
            let ns = |i: usize| med[i.min(lecturas - 1)] as f64 / por_ns;
            println!(
                "  {:<34} {:>7.1} {:>7.1} {:>7.1} {:>8.1} {:>8.1}",
                format!("{nombre}{}", if cargado { " (cargado)" } else { "" }),
                ns(0),
                ns(lecturas / 2),
                ns(lecturas * 99 / 100),
                ns(lecturas * 9999 / 10000),
                ns(lecturas - 1)
            );
        }
        sigue.store(false, Ordering::Relaxed);
        for h in hilos {
            let _ = h.join();
        }
    }
    println!("\n  Un ciclo de 1 ms son 1 000 000 ns; uno de 250 µs, 250 000 ns. ({por_ns:.2} ciclos por ns)");
}
