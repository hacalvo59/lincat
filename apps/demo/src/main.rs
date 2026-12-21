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

/// `n` cosas de memoria anónima (el kernel la entrega en cero).
fn reservar<T>(n: usize) -> Option<&'static mut [T]> {
    let p = kernel::mmap_anon(n.checked_mul(core::mem::size_of::<T>())?.max(1)).ok()?;
    // SAFETY: memoria nueva, alineada a página, en cero y válida todo el programa. Los píxeles
    // aceptan el cero; los tensores los inicializa el director al cargar la tabla.
    Some(unsafe { core::slice::from_raw_parts_mut(p as *mut T, n) })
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
    let mut d = match Display::abrir_primera(display::Salida::Cualquiera) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("rustgraph: no se pudo abrir la pantalla: {e}");
            return 1;
        }
    };
    let (w, h) = (d.width(), d.height());
    eprintln!("rustgraph showroom: {}x{} @ {} Hz", w, h, d.refresh_hz());

    // El caché de las letras (la memoria la da main). Sin él se dibuja igual, más despacio.
    let bytes_cache = rustgraph_texto::CASILLAS * core::mem::size_of::<rustgraph_texto::Casilla>();
    let cache = kernel::mmap_anon(bytes_cache).ok().map(|p| {
        // SAFETY: memoria nueva, alineada a página, en cero (una casilla en cero es válida) y
        // válida todo el programa.
        unsafe { core::slice::from_raw_parts_mut(p as *mut rustgraph_texto::Casilla, rustgraph_texto::CASILLAS) }
    });
    if !cache.is_some_and(rustgraph_texto::dar_cache) {
        eprintln!("rustgraph: sin caché de letras (no hubo memoria)");
    }

    // Memoria grande: la capa de la ventana, los bloques de las capas y los tensores.
    let (px_ventana, px_bloques, celdas) = Memoria::tamanos(w, h);
    let (Some(ventana), Some(bloques), Some(contenido), Some(tensores)) =
        (reservar(px_ventana), reservar(px_bloques), reservar(celdas), reservar(demo::TENSORES))
    else {
        eprintln!("rustgraph: no hay memoria para las capas");
        return 4;
    };
    let mut app = match App::nuevo(w, h, Memoria { ventana, bloques, contenido, tensores }) {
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

    // Un plano de la placa, encendido desde el arranque con un cuadrito transparente: P solo le
    // cambia la imagen y la posición. Encender o apagar un plano hace que la placa recalcule
    // cuánto lee por cuadro (parpadea); cambiarle la imagen, no.
    let plano: Option<u8> = match d.crear_plano(16, 16).and_then(|n| d.mostrar_plano(n, 0, 0, 16, 16).map(|_| n)) {
        Ok(n) => Some(n),
        Err(e) => {
            eprintln!("rustgraph: plano: {e} (P no va a poder subir ventanas)");
            None
        }
    };
    // ¿Tiene una ventana? ¿Dónde se mostró? ¿Hay que dejarlo transparente después del cuadro?
    let mut plano_arriba = false;
    let mut plano_en: Option<motor::Rect> = None;
    let mut vaciar_tras_cuadro = false;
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
        // ── La ventana del plano (P): la placa la pone encima; moverla no rearma nada ──
        let mut fallo = false;
        match (app.plano(), plano) {
            (Some(_), None) => {
                app.fallo_plano("la placa no dio un plano libre");
                fallo = true;
            }
            (Some((_, zona)), Some(n)) => {
                // Un buffer del tamaño con que se ve (al subir, o si cambió la escala).
                let rehacer = !plano_arriba || d.tamano_plano(n) != Some((zona.w, zona.h));
                let mut r = if rehacer { d.cambiar_tamano_plano(n, zona.w, zona.h) } else { Ok(()) };
                if r.is_ok() && (rehacer || app.plano_sucio()) {
                    if let Some(sp) = d.superficie_plano(n) {
                        app.aplanar_plano(&sp);
                    }
                }
                if r.is_ok() && (rehacer || plano_en != Some(zona)) {
                    r = d.mostrar_plano(n, zona.x, zona.y, zona.w, zona.h);
                    plano_en = Some(zona);
                }
                match r {
                    Ok(()) => plano_arriba = true,
                    Err(e) => {
                        eprintln!("rustgraph: plano: {e} (la ventana sigue en la pantalla)");
                        app.fallo_plano(motivo(e));
                        fallo = true;
                        vaciar_tras_cuadro = plano_arriba;
                        plano_arriba = false;
                        plano_en = None;
                    }
                }
            }
            (None, _) => {
                // Volvió a la pantalla: el plano se vacía recién después de mostrar la pantalla
                // con la ventana adentro (si no, un cuadro sin la ventana).
                if plano_arriba {
                    vaciar_tras_cuadro = true;
                    plano_arriba = false;
                    plano_en = None;
                }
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
        if vaciar_tras_cuadro {
            vaciar_tras_cuadro = false;
            if let Some(n) = plano {
                // Transparente y chico, pero encendido.
                let _ = d.cambiar_tamano_plano(n, 16, 16).and_then(|_| d.mostrar_plano(n, 0, 0, 16, 16));
            }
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
