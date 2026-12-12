//! **La medición del ciclo** (la norma, sección 10: medir el determinismo antes de llamarlo así).
//!
//! Un hilo fijo en un núcleo rápido entero, con prioridad de tiempo real y la memoria bloqueada,
//! despierta cada `periodo` µs durante `segundos`, y mide cuánto se atrasó cada despertar
//! respecto del instante pedido. Informa el mínimo, el medio, el 99 %, el 99,99 % y el máximo.
//!
//! Se corre desde la terminal real (Ctrl+Alt+F3), con permiso de tiempo real:
//!
//!     cargo build --release -p kernel --example ciclo
//!     sudo ./target/release/examples/ciclo 250 60        # 250 µs, 60 s
//!     sudo ./target/release/examples/ciclo 250 60 2      # en la CPU 2 a mano

use kernel::nucleos::{bloquear_memoria, fijar_en, prioridad_tiempo_real, Topologia, TipoNucleo};
use kernel::{dormir_hasta_ns, monotonic_ns};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let periodo_us: u64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(250);
    let segundos: u64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(10);
    // El núcleo: el pedido, o el primer núcleo rápido entero (sin compartirlo con su gemelo).
    let cpu: u16 = match args.get(3).and_then(|v| v.parse().ok()) {
        Some(c) => c,
        None => {
            let t = Topologia::leer();
            let mut v = [0u16; 64];
            let n = t.nucleos_enteros(TipoNucleo::Rendimiento, &mut v);
            if n > 1 { v[1] } else if n == 1 { v[0] } else { 0 }
        }
    };
    let ciclos = segundos * 1_000_000 / periodo_us;
    println!("Ciclo de {periodo_us} µs durante {segundos} s ({ciclos} ciclos), en la CPU {cpu}");
    let estado = |nombre: &str, r: Result<(), kernel::Errno>| match r {
        Ok(()) => println!("  {nombre}: sí"),
        Err(e) => println!("  {nombre}: NO ({e:?}; sin permiso, la medición no vale como tiempo real)"),
    };
    estado("memoria bloqueada", bloquear_memoria());
    estado("fijo en su núcleo", fijar_en(cpu));
    estado("prioridad de tiempo real (FIFO 90)", prioridad_tiempo_real(90));
    let realtime = std::fs::read_to_string("/sys/kernel/realtime").map(|s| s.trim() == "1").unwrap_or(false);
    println!("  kernel PREEMPT_RT: {}", if realtime { "sí" } else { "no" });

    // Los atrasos, en ns (reservados de antemano: nada se pide en el bucle).
    let mut atrasos: Vec<u64> = Vec::with_capacity(ciclos as usize);
    let periodo = periodo_us * 1000;
    let mut siguiente = monotonic_ns() + periodo * 10;
    for _ in 0..ciclos {
        dormir_hasta_ns(siguiente);
        let ahora = monotonic_ns();
        atrasos.push(ahora.saturating_sub(siguiente));
        siguiente += periodo;
        // Si un ciclo se pasó de todo el período, el siguiente se toma desde ahora (y queda contado).
        if ahora > siguiente {
            siguiente = ahora + periodo;
        }
    }
    let perdidos = atrasos.iter().filter(|&&a| a >= periodo).count();
    atrasos.sort_unstable();
    let n = atrasos.len();
    let pct = |p: f64| atrasos[(((n as f64) * p) as usize).min(n - 1)];
    let medio = atrasos.iter().sum::<u64>() as f64 / n as f64;
    let us = |ns: u64| ns as f64 / 1000.0;
    println!("\nAtraso de cada despertar (µs):");
    println!("  mínimo  {:9.2}", us(atrasos[0]));
    println!("  medio   {:9.2}", medio / 1000.0);
    println!("  99 %    {:9.2}", us(pct(0.99)));
    println!("  99,99 % {:9.2}", us(pct(0.9999)));
    println!("  máximo  {:9.2}", us(atrasos[n - 1]));
    println!("  ciclos que se pasaron del período entero: {perdidos} de {n}");
}
