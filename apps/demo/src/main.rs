//! Demo: abre la pantalla (DRM) y los dispositivos de entrada (evdev) y le pasa
//! todo a `demo::App`, que tiene la lógica y se prueba sin hardware.

#![no_std]
#![no_main]

use demo::{entrada, App, Memoria};
use display::Display;
use rt::{entry, eprintln};

entry!(run);

/// Espera cuando no hay nada que dibujar.
const REPOSO_NS: u64 = 1_000_000;

/// `n` píxeles de memoria anónima (el kernel la entrega en cero).
fn reservar(n: usize) -> Option<&'static mut [u32]> {
    let p = kernel::mmap_anon(n.checked_mul(4)?.max(1)).ok()?;
    // SAFETY: memoria nueva, alineada a página, en cero y válida todo el programa.
    Some(unsafe { core::slice::from_raw_parts_mut(p as *mut u32, n) })
}

fn run() -> i32 {
    let mut d = match Display::open(b"/dev/dri/card1\0") {
        Ok(d) => d,
        Err(e) => {
            eprintln!("rustgraph: no se pudo abrir la pantalla: {e}");
            return 1;
        }
    };
    let (w, h) = (d.width(), d.height());
    eprintln!("rustgraph showroom: {}x{} @ {} Hz", w, h, d.refresh_hz());

    // Memoria grande: la capa de la ventana y los bloques de las capas.
    let (px_ventana, px_bloques, celdas) = Memoria::tamanos(w, h);
    let (Some(ventana), Some(bloques), Some(contenido)) = (reservar(px_ventana), reservar(px_bloques), reservar(celdas)) else {
        eprintln!("rustgraph: no hay memoria para las capas");
        return 4;
    };
    let mut app = match App::nuevo(w, h, Memoria { ventana, bloques, contenido }) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("rustgraph: capas: {e:?}");
            return 4;
        }
    };
    let mut ins = entrada::abrir(w, h, app.cursor());
    if !entrada::alguna(&ins) {
        // Sin entrada no habría forma de salir (ni ESC): mejor no arrancar.
        eprintln!("rustgraph: {}", entrada::AYUDA_PERMISOS);
        return 3;
    }

    loop {
        // ── 1. Eventos de todos los dispositivos ──
        for inp in ins.iter_mut().flatten() {
            // Todos los dispositivos mueven el MISMO cursor (ratón + touchpad).
            inp.fijar_posicion(app.cursor());
            while let Some(ev) = inp.leer_evento() {
                app.evento(&ev);
            }
        }
        if app.quiere_salir() {
            break;
        }

        // ── 2. Frame: solo dibuja (y presenta) si algo cambió ──
        let s = d.back();
        if app.frame(&s) {
            if let Err(e) = d.present() {
                eprintln!("rustgraph: present falló: {e}");
                return 2;
            }
            app.tras_present();
        } else if app.quiere_salir() {
            break;
        } else {
            // Nada cambió: dormir 1 ms en vez de girar al 100 % de CPU
            // (latencia de entrada imperceptible).
            kernel::sleep_ns(REPOSO_NS);
        }
    }
    0
}
