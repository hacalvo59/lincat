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

/// El motivo de una falla de la placa, corto, para la barra del demo.
fn motivo(e: display::DisplayError) -> &'static str {
    match e {
        display::DisplayError::SinPlano => "la placa no dio un plano libre",
        display::DisplayError::Sys(_, op) => op,
        _ => "error de la placa",
    }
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

    // El plano de la placa en uso (número, ancho, alto) y dónde se mostró por última vez.
    let mut plano: Option<(u8, u32, u32)> = None;
    let mut plano_en: Option<motor::Rect> = None;
    // El plano que hay que soltar después de mostrar el cuadro (no antes: parpadearía).
    let mut soltar: Option<u8> = None;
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
        let mut dibujo = app.frame(&s);
        let mut fallo = false;
        // ── La ventana del plano (P): la placa la pone encima; moverla no rearma nada ──
        match app.plano() {
            Some((_, zona)) => {
                // Un buffer del tamaño con que se ve; si cambió (escala), uno nuevo.
                let rehacer = plano.is_none_or(|(_, w, h)| (w, h) != (zona.w, zona.h));
                if rehacer {
                    // El viejo se suelta recién cuando el nuevo ya se ve (si no, parpadea).
                    soltar = plano.take().map(|(n, _, _)| n);
                    plano_en = None;
                    match d.crear_plano(zona.w, zona.h) {
                        Ok(n) => plano = Some((n, zona.w, zona.h)),
                        Err(e) => {
                            eprintln!("rustgraph: plano: {e} (la ventana sigue en la pantalla)");
                            app.fallo_plano(motivo(e));
                            fallo = true;
                        }
                    }
                }
                if let Some((n, _, _)) = plano {
                    if rehacer || app.plano_sucio() {
                        if let Some(sp) = d.superficie_plano(n) {
                            app.aplanar_plano(&sp);
                        }
                    }
                    if plano_en != Some(zona) {
                        if let Err(e) = d.mostrar_plano(n, zona.x, zona.y, zona.w, zona.h) {
                            eprintln!("rustgraph: plano: {e} (la ventana sigue en la pantalla)");
                            d.soltar_plano(n);
                            plano = None;
                            app.fallo_plano(motivo(e));
                            fallo = true;
                        } else {
                            plano_en = Some(zona);
                        }
                    }
                }
            }
            None => {
                // Vuelve a la pantalla: el plano se saca recién después de mostrar la pantalla
                // con la ventana adentro (si no, un cuadro sin la ventana: parpadeo).
                soltar = plano.take().map(|(n, _, _)| n);
                plano_en = None;
            }
        }
        // Si la placa falló, la ventana vuelve a la pantalla en este mismo cuadro.
        if fallo {
            dibujo |= app.frame(&s);
        }
        if dibujo {
            if let Err(e) = d.present() {
                eprintln!("rustgraph: present falló: {e}");
                return 2;
            }
            app.tras_present();
        }
        if let Some(n) = soltar.take() {
            d.soltar_plano(n);
        }
        if !dibujo {
            if app.quiere_salir() {
                break;
            }
            // Nada cambió: dormir 1 ms en vez de girar al 100 % de CPU
            // (latencia de entrada imperceptible).
            kernel::sleep_ns(REPOSO_NS);
        }
    }
    0
}
