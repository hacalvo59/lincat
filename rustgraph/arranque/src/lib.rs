//! La puerta de entrada de RustGraph: lo que hace falta para que una app arranque.
//!
//! Una app dice dos cosas y nada más:
//!
//! - **qué widgets tiene** (sus [`Relaciones`]: etiqueta, lugar y destino de cada uno);
//! - **qué hace cuando se toca uno**, solo si hace algo suyo: salir, cerrar, aceptar y cancelar
//!   ya vienen hechas ([`SALIR`], [`CERRAR`], [`ACEPTAR`], [`CANCELAR`]).
//!
//! ```text
//!  use rustgraph_arranque::*;
//!
//!  static VENTANA: Relaciones<2, 0> = Relaciones::nueva()
//!      .etiqueta("Hola, mundo", en(40, 40, 300, 30))
//!      .boton("Salir", en(40, 90, 110, 34), SALIR).sugerido();
//!
//!  fn principal() -> i32 {
//!      arrancar(&VENTANA)
//!  }
//! ```
//!
//! [`arrancar`] hace todo lo demás, en este orden:
//!
//! ```text
//!  1. abre la pantalla            (la placa de video, sin escritorio gráfico)
//!  2. pide la memoria             (los tensores de los widgets y el caché de letras)
//!  3. carga los widgets           (si falta algo, lo dice y no arranca)
//!  4. abre el ratón y el teclado
//!  5. la vuelta, hasta salir:
//!       lee lo que llegó ─▶ los widgets responden ─▶ corre lo que tocaste ─▶ dibuja
//! ```
//!
//! La parte que no toca el hardware ([`Puerta`]) se prueba sin pantalla.

#![no_std]

mod entradas;
mod marco;
mod medir;
mod puerta;
mod textos;
mod valores;

#[cfg(test)]
mod tests;

pub use puerta::App;
pub use puerta::Puerta;
pub use puerta::MAX_FUNCIONES;
pub use puerta::MAX_GRAFICOS;
pub use puerta::PUNTOS_GRAFICO;
pub use puerta::Seguir;
pub use textos::Textos;
pub use textos::LARGO_TEXTO;
pub use valores::Valores;
pub use valores::MAX_VALORES;

// Lo que usa una app para declarar sus widgets, para no tener que buscarlo en otras piezas.
pub use bus::Evento;
pub use motor::q64::Q64;
pub use motor::Point2D;
pub use rustgraph_aspecto::color::*;
pub use rustgraph_aspecto::Paleta;
pub use rustgraph_catalogo::icono;
pub use rustgraph_catalogo::variante;
pub use rustgraph_catalogo::widget;
pub use rustgraph_catalogo::accion;
pub use rustgraph_logica::declarar;
pub use rustgraph_logica::desde;
pub use rustgraph_logica::en;
pub use rustgraph_logica::{Acomodo, Alinear, Direccion, Reparto};
pub use rustgraph_logica::Esquina;
pub use rustgraph_logica::Luz;
pub use rustgraph_logica::LuzQueCorre;
pub use rustgraph_logica::Lugar;
pub use rustgraph_logica::Opcion;
pub use rustgraph_logica::Relaciones;
pub use rustgraph_logica::Sombra;
pub use rustgraph_logica::TensorWidget;
pub use rustgraph_render::Surface;
#[cfg(not(test))]
use motor::Rect;

/// La marca del programa: `entry!(principal);` dice cuál es la función que arranca.
#[cfg(not(test))]
pub use rt::entry;

/// Un número entero de píxeles, en el número de RustGraph (Q64).
///
/// ```text
///  q(140)  →  140 píxeles
/// ```
pub const fn q(pixeles: i64) -> Q64 {
    Q64::de_entero(pixeles)
}

/// La acción salir: un widget con este destino termina el programa. La app no la escribe.
pub const SALIR: &str = rustgraph_catalogo::nombre_de_accion(accion::SALIR);
/// La acción cerrar: cierra la ventana (en una app de una sola ventana, termina el programa).
pub const CERRAR: &str = rustgraph_catalogo::nombre_de_accion(accion::CERRAR);
/// La acción aceptar: termina con [`salida::BIEN`].
pub const ACEPTAR: &str = rustgraph_catalogo::nombre_de_accion(accion::ACEPTAR);
/// La acción cancelar: termina con [`salida::CANCELADO`], para que el que la llamó lo sepa.
pub const CANCELAR: &str = rustgraph_catalogo::nombre_de_accion(accion::CANCELAR);

/// Lo que devuelve [`arrancar`] cuando termina: el código de salida del programa.
pub mod salida {
    /// Terminó bien: la app pidió salir (o se apretó Esc).
    pub const BIEN: i32 = 0;
    /// No se pudo abrir la pantalla.
    pub const SIN_PANTALLA: i32 = 1;
    /// La pantalla falló al mostrar un cuadro.
    pub const FALLO_PANTALLA: i32 = 2;
    /// No se pudo abrir ningún ratón ni teclado.
    pub const SIN_ENTRADA: i32 = 3;
    /// No hubo memoria.
    pub const SIN_MEMORIA: i32 = 4;
    /// Los widgets no cargaron (el mensaje dice qué falta).
    pub const NO_CARGO: i32 = 5;
    /// Terminó bien, con la acción cancelar.
    pub const CANCELADO: i32 = 6;
}

/// Espera cuando no hay nada que dibujar: 1 ms (no se nota y no gasta el procesador).
#[cfg(not(test))]
const REPOSO_NS: u64 = 1_000_000;

/// Arranca la app más simple, la que no tiene funciones propias: sus widgets solo llevan a las
/// acciones ([`SALIR`], [`CERRAR`], [`ACEPTAR`], [`CANCELAR`]). No vuelve hasta que termina.
///
/// Devuelve el código de salida (ver [`salida`]). Esc termina si ningún widget lo usa. Si la
/// app hace algo suyo al tocar, [`arrancar_con`].
#[cfg(not(test))]
pub fn arrancar<const R: usize, const O: usize>(relaciones: &'static Relaciones<R, O>) -> i32 {
    arrancar_app(relaciones, &mut puerta::Sola)
}

/// Arranca una app con funciones propias y no vuelve hasta que termina.
///
/// - `relaciones`: los widgets de la app.
/// - `funciones`: los nombres de sus destinos, los mismos que usan las relaciones (las acciones
///   no van: ya las conoce RustGraph).
/// - `al_tocar`: lo que hace la app cuando se toca un widget. Recibe el nombre del destino y
///   dice si sigue ([`Seguir::Si`]) o termina ([`Seguir::Salir`]).
///
/// Devuelve el código de salida (ver [`salida`]). Para una app con textos que cambian o con
/// reloj, [`arrancar_app`].
#[cfg(not(test))]
pub fn arrancar_con<const R: usize, const O: usize>(
    relaciones: &'static Relaciones<R, O>,
    funciones: &'static [&'static str],
    al_tocar: impl FnMut(&'static str) -> Seguir,
) -> i32 {
    let mut app = puerta::Simple { funciones, al_tocar };
    arrancar_app(relaciones, &mut app)
}

/// Arranca una [`App`] completa (con textos que cambian, reloj y colores propios) y no vuelve
/// hasta que termina. Devuelve el código de salida (ver [`salida`]).
#[cfg(not(test))]
pub fn arrancar_app<const R: usize, const O: usize>(
    relaciones: &'static Relaciones<R, O>,
    app: &mut impl App,
) -> i32 {
    match elegir_salida() {
        Salida::Wayland => en_ventana(relaciones, app),
        Salida::X11 => match abrir_x11(se_acomoda(relaciones)) {
            Some(v) => en_x11(relaciones, app, v),
            // Sin X11 que sirva, la ventana de Wayland con el marco propio.
            None if hay_wayland() => en_ventana(relaciones, app),
            None => salida::SIN_PANTALLA,
        },
        Salida::Pantalla => en_pantalla(relaciones, app),
    }
}

/// Por dónde se muestra la app.
#[cfg(not(test))]
#[derive(Copy, Clone, PartialEq, Eq)]
enum Salida {
    /// Una ventana de Wayland (con el marco del escritorio si lo dibuja, si no el propio).
    Wayland,
    /// Una ventana de X11: el escritorio le pone su marco (también el X11 de un escritorio
    /// Wayland, como GNOME).
    X11,
    /// La pantalla entera: la terminal real, sin escritorio.
    Pantalla,
}

/// La salida, sola: dentro de un escritorio, una ventana con el marco del escritorio (el de
/// Wayland si lo dibuja; si no, el del X11 que trae); si no hay ninguno de los dos, el marco
/// propio; sin escritorio, la pantalla entera. `RUSTGRAPH_SALIDA` (wayland, x11 o pantalla)
/// la elige a mano.
#[cfg(not(test))]
fn elegir_salida() -> Salida {
    match rt::entorno(b"RUSTGRAPH_SALIDA") {
        Some(b"wayland") => return Salida::Wayland,
        Some(b"x11") => return Salida::X11,
        Some(b"pantalla") => return Salida::Pantalla,
        _ => {}
    }
    let hay_x11 = rt::entorno(b"DISPLAY").is_some_and(|d| !d.is_empty());
    if hay_wayland() {
        let mut ruta = [0u8; MAX_RUTA];
        let marcos = ruta_del_escritorio(&mut ruta).is_some_and(|n| wayland::Ventana::ofrece_marcos(&ruta[..n]) == Ok(true));
        return if marcos || !hay_x11 { Salida::Wayland } else { Salida::X11 };
    }
    if hay_x11 { Salida::X11 } else { Salida::Pantalla }
}

/// ¿Corre dentro de un escritorio Wayland?
#[cfg(not(test))]
fn hay_wayland() -> bool {
    rt::entorno(b"WAYLAND_DISPLAY").is_some_and(|n| !n.is_empty())
}

/// ¿La app se acomoda sola a cualquier tamaño? Sí, si su primer widget es un panel que reparte
/// su espacio (`r.reparto`): entonces su ventana deja estirar, achicar y maximizar.
pub fn se_acomoda<const R: usize, const O: usize>(relaciones: &Relaciones<R, O>) -> bool {
    relaciones.fila(0).is_some_and(|f| f.reparto.is_some())
}

/// Abre la ventana en el X11 de `DISPLAY`, con la llave de `XAUTHORITY` (o `~/.Xauthority`):
/// de tamaño libre si la app se acomoda sola (`libre`); si no, del tamaño de siempre. Si no se
/// puede, lo dice.
#[cfg(not(test))]
fn abrir_x11(libre: bool) -> Option<x11::Ventana> {
    use core::fmt::Write as _;
    let display = rt::entorno(b"DISPLAY").unwrap_or(b"");
    let mut ruta = [0u8; x11::MAX_RUTA];
    let Some((largo, numero)) = x11::ruta_del_display(display, &mut ruta) else {
        let _ = writeln!(kernel::Stderr, "rustgraph: DISPLAY no es una pantalla de esta máquina");
        return None;
    };
    let llave = leer_llave_x11(numero);
    let mut titulo = [0u8; 64];
    let largo_titulo = titulo_del_programa(&mut titulo);
    match x11::Ventana::abrir(&ruta[..largo], llave.as_ref(), x11::Clase::Principal { titulo: &titulo[..largo_titulo], fijo: !libre }, VENTANA.0, VENTANA.1) {
        Ok(v) => Some(v),
        Err(e) => {
            let _ = writeln!(kernel::Stderr, "rustgraph: no se pudo abrir la ventana: {e}");
            None
        }
    }
}

/// La llave del X11 para la pantalla `numero`, del archivo de llaves del usuario.
#[cfg(not(test))]
fn leer_llave_x11(numero: &[u8]) -> Option<[u8; x11::llave::LARGO]> {
    let mut ruta = [0u8; 256];
    let largo = match rt::entorno(b"XAUTHORITY") {
        Some(a) if !a.is_empty() => juntar(&mut ruta, &[a, b"\0"])?,
        _ => juntar(&mut ruta, &[rt::entorno(b"HOME")?, b"/.Xauthority\0"])?,
    };
    let mut archivo = [0u8; 8 * 1024];
    let n = kernel::leer_archivo(&ruta[..largo], &mut archivo).ok()?;
    x11::llave::buscar(&archivo[..n], numero)
}

/// La app en una ventana de X11: el escritorio le pone su marco y da el ratón y el teclado; la
/// app dibuja igual que en la pantalla entera.
#[cfg(not(test))]
fn en_x11<const R: usize, const O: usize>(relaciones: &'static Relaciones<R, O>, app: &mut impl App, mut ventana: x11::Ventana) -> i32 {
    use core::fmt::Write as _;
    use kernel::Stderr;

    let mut puerta = match preparar(relaciones, app, ventana.tamano(), ventana.capacidad()) {
        Ok(p) => p,
        Err(codigo) => return codigo,
    };
    // Si la app se acomoda sola, la ventana no deja achicar más de lo que entra.
    if let Some((w, h)) = puerta.minimo() {
        if let Err(e) = ventana.poner_minimo(w, h) {
            let _ = writeln!(Stderr, "rustgraph: no se pudo poner el tamaño mínimo: {e}");
        }
    }
    let inicio = kernel::monotonic_ns();
    let mut medidor = medidor_nuevo();
    // El escritorio puede pedir que se muestre de nuevo (se destapó): se dibuja aunque la app
    // no haya cambiado.
    let mut de_nuevo = true;
    loop {
        if let Err(e) = ventana.atender() {
            let _ = writeln!(Stderr, "rustgraph: el escritorio cortó: {e}");
            return salida::FALLO_PANTALLA;
        }
        while let Some(evento) = ventana.leer_evento() {
            if puerta.evento(&evento, app) == Seguir::Salir {
                return puerta.codigo_de_salida();
            }
        }
        if ventana.pidio_cerrar() {
            return salida::BIEN;
        }
        // El escritorio cambió el tamaño (solo con tamaño libre): se reparte de nuevo.
        if let Some(tamano) = ventana.tomar_cambio() {
            if let Err(e) = puerta.poner_tamano(tamano) {
                decir_error_carga("lo de adentro no entra en la ventana", &e);
            }
            de_nuevo = true;
        }
        de_nuevo |= ventana.pide_dibujo();
        puerta.pasar(kernel::monotonic_ns() - inicio, app);
        decir_fallo(&mut puerta);
        medir(&mut medidor, "x11");
        let lienzo = if puerta.hay_que_dibujar() || de_nuevo { ventana.lienzo() } else { None };
        let Some(lienzo) = lienzo else {
            kernel::sleep_ns(REPOSO_NS);
            continue;
        };
        de_nuevo = false;
        let t0 = kernel::monotonic_ns();
        puerta.dibujar(&lienzo);
        if let Err(e) = ventana.presentar() {
            let _ = writeln!(Stderr, "rustgraph: la ventana falló: {e}");
            return salida::FALLO_PANTALLA;
        }
        medidor.cuadro(kernel::monotonic_ns() - t0);
    }
}

/// El tamaño de la ventana en el escritorio: el mismo de las fotos de las apps.
#[cfg(not(test))]
const VENTANA: (u32, u32) = (1280, 800);

/// Lo más largo que puede ser la ruta del socket del escritorio (la de un socket Unix).
#[cfg(not(test))]
const MAX_RUTA: usize = 107;

/// Dice por la salida de errores un error de carga, con su explicación.
#[cfg(not(test))]
fn decir_error_carga(que: &str, e: &rustgraph_logica::ErrorCarga) {
    use core::fmt::Write as _;
    let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
    let mensaje = match e.escribir(&mut buf) {
        Ok(m) => m,
        Err(cortado) => cortado,
    };
    let _ = writeln!(kernel::Stderr, "rustgraph: {que}: {mensaje}");
}

/// La app en toda la pantalla: la placa de video (DRM) y el ratón y el teclado (evdev).
#[cfg(not(test))]
fn en_pantalla<const R: usize, const O: usize>(relaciones: &'static Relaciones<R, O>, app: &mut impl App) -> i32 {
    use core::fmt::Write as _;
    use kernel::Stderr;

    // 1. La pantalla.
    let mut pantalla = match display::Display::abrir_primera(display::Salida::Cualquiera) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(Stderr, "rustgraph: no se pudo abrir la pantalla: {e}");
            return salida::SIN_PANTALLA;
        }
    };
    let ancho = pantalla.width();
    let alto = pantalla.height();

    // 2 y 3. La memoria y los widgets.
    let mut puerta = match preparar(relaciones, app, (ancho, alto), (ancho, alto)) {
        Ok(p) => p,
        Err(codigo) => return codigo,
    };

    // 4. El ratón y el teclado.
    let mut entradas = entradas::abrir(ancho, alto, puerta.puntero());
    if !entradas::alguna(&entradas) {
        let _ = writeln!(Stderr, "rustgraph: {}", entradas::AYUDA_PERMISOS);
        return salida::SIN_ENTRADA;
    }

    // 5. La vuelta.
    let inicio = kernel::monotonic_ns();
    let mut medidor = medidor_nuevo();
    loop {
        for entrada in entradas.iter_mut().flatten() {
            // Todos los dispositivos mueven el mismo puntero (ratón y panel táctil).
            entrada.fijar_posicion(puerta.puntero());
            while let Some(evento) = entrada.leer_evento() {
                if puerta.evento(&evento, app) == Seguir::Salir {
                    return puerta.codigo_de_salida();
                }
            }
        }
        puerta.pasar(kernel::monotonic_ns() - inicio, app);
        decir_fallo(&mut puerta);
        medir(&mut medidor, "pantalla");
        if !puerta.hay_que_dibujar() {
            kernel::sleep_ns(REPOSO_NS);
            continue;
        }
        let t0 = kernel::monotonic_ns();
        let lienzo = pantalla.back();
        puerta.dibujar(&lienzo);
        if let Err(e) = pantalla.present() {
            let _ = writeln!(Stderr, "rustgraph: la pantalla falló: {e}");
            return salida::FALLO_PANTALLA;
        }
        medidor.cuadro(kernel::monotonic_ns() - t0);
    }
}

/// La app en una ventana del escritorio (Wayland): el escritorio da el ratón y el teclado, y
/// la app dibuja igual que en la pantalla entera.
#[cfg(not(test))]
fn en_ventana<const R: usize, const O: usize>(relaciones: &'static Relaciones<R, O>, app: &mut impl App) -> i32 {
    use core::fmt::Write as _;
    use kernel::Stderr;

    // 1. La ventana: el socket del escritorio y el título (el nombre del programa).
    let mut ruta = [0u8; MAX_RUTA];
    let Some(largo) = ruta_del_escritorio(&mut ruta) else {
        let _ = writeln!(Stderr, "rustgraph: no se encontró el escritorio (falta XDG_RUNTIME_DIR o la ruta es muy larga)");
        return salida::SIN_PANTALLA;
    };
    let mut titulo = [0u8; 64];
    let largo_titulo = titulo_del_programa(&mut titulo);
    let titulo = core::str::from_utf8(&titulo[..largo_titulo]).unwrap_or("RustGraph");
    // El marco: si el escritorio sabe dibujarlo, lo dibuja él; si no (GNOME), lo dibuja
    // RustGraph (la barra de título, las esquinas y la sombra).
    let medidas = wayland::Medidas { contenido: VENTANA, barra: marco::BARRA, sombra: marco::SOMBRA };
    let mut ventana = match wayland::Ventana::abrir(&ruta[..largo], titulo.as_bytes(), medidas) {
        Ok(v) => v,
        Err(e) => {
            let _ = writeln!(Stderr, "rustgraph: no se pudo abrir la ventana: {e}");
            return salida::SIN_PANTALLA;
        }
    };
    let mut marco = if ventana.marco_escritorio() { None } else { Some(marco::Marco::nuevo(VENTANA)) };
    let (ancho_b, alto_b) = ventana.tamano_bufer();
    let forma = marco::Forma { ancho: ancho_b, alto: alto_b, margen: ventana.sombra() };
    if marco.is_some() {
        ventana.en_cada_bufer(|px| forma.pintar_sombra(px));
    }
    let m = ventana.sombra() as i32;
    let (ancho, alto) = ventana.tamano();
    let rect_ventana = Rect::new(m, m, ancho, alto);
    let c = marco.as_ref().map_or(Rect::new(0, 0, VENTANA.0, VENTANA.1), |k| k.rect_contenido());
    let rect_app = Rect::new(m + c.x, m + c.y, c.w, c.h);

    // 2 y 3. La memoria y los widgets, del tamaño de lo de adentro del marco.
    let mut puerta = match preparar(relaciones, app, VENTANA, VENTANA) {
        Ok(p) => p,
        Err(codigo) => return codigo,
    };

    // 4. La vuelta. Se dibuja cuando algo cambió y el escritorio ya pidió el cuadro siguiente.
    let inicio = kernel::monotonic_ns();
    let mut medidor = medidor_nuevo();
    loop {
        if let Err(e) = ventana.atender() {
            let _ = writeln!(Stderr, "rustgraph: el escritorio cortó: {e}");
            return salida::FALLO_PANTALLA;
        }
        if let Some(k) = marco.as_mut() {
            k.poner_activa(ventana.activa());
        }
        while let Some(evento) = ventana.leer_evento() {
            let reparto = match marco.as_mut() {
                Some(k) => k.evento(&evento),
                None => marco::Pedido::App(evento),
            };
            let pedido = match reparto {
                marco::Pedido::App(e) => {
                    if puerta.evento(&e, app) == Seguir::Salir {
                        return puerta.codigo_de_salida();
                    }
                    Ok(())
                }
                marco::Pedido::Nada => Ok(()),
                marco::Pedido::Arrastrar => ventana.arrastrar(),
                marco::Pedido::Menu(p) => ventana.menu(p),
                marco::Pedido::Cerrar => return salida::BIEN,
            };
            if let Err(e) = pedido {
                let _ = writeln!(Stderr, "rustgraph: la ventana falló: {e}");
                return salida::FALLO_PANTALLA;
            }
        }
        if ventana.pidio_cerrar() {
            return salida::BIEN;
        }
        puerta.pasar(kernel::monotonic_ns() - inicio, app);
        decir_fallo(&mut puerta);
        medir(&mut medidor, "wayland");
        let hay = puerta.hay_que_dibujar() || marco.as_ref().is_some_and(|k| k.cambio());
        let lienzo = if hay { ventana.lienzo() } else { None };
        let Some(lienzo) = lienzo else {
            kernel::sleep_ns(REPOSO_NS);
            continue;
        };
        // Los dos búferes se turnan: cada cuadro se dibuja entero, la app y su marco.
        let t0 = kernel::monotonic_ns();
        if let Some(adentro) = lienzo.sub(rect_app) {
            puerta.dibujar(&adentro);
        }
        if let Some(k) = marco.as_mut() {
            if let Some(entera) = lienzo.sub(rect_ventana) {
                k.dibujar(&entera, puerta.paleta(), titulo);
            }
            if let Some(px) = ventana.pixeles() {
                forma.opacar(px);
            }
        }
        if let Err(e) = ventana.presentar() {
            let _ = writeln!(Stderr, "rustgraph: la ventana falló: {e}");
            return salida::FALLO_PANTALLA;
        }
        medidor.cuadro(kernel::monotonic_ns() - t0);
    }
}

/// Lo común a las dos salidas: el caché de las letras, los tensores, los widgets cargados, el
/// fondo con luz y los valores de los gráficos. Si algo falla lo dice y da el código de salida.
#[cfg(not(test))]
fn preparar<const R: usize, const O: usize>(
    relaciones: &'static Relaciones<R, O>,
    app: &impl App,
    (ancho, alto): (u32, u32),
    capacidad: (u32, u32),
) -> Result<Puerta<'static, R, O>, i32> {
    use core::fmt::Write as _;
    use kernel::Stderr;

    // La memoria: el caché de las letras (sin él se dibuja igual, más despacio) y los
    // tensores de los widgets (el director los llena al cargar).
    let cache = reservar::<rustgraph_texto::Casilla>(rustgraph_texto::CASILLAS);
    let hay_cache = cache.is_some_and(rustgraph_texto::dar_cache);
    if !hay_cache {
        let _ = writeln!(Stderr, "rustgraph: sin caché de letras (no hubo memoria)");
    }
    let Some(tensores) = reservar::<rustgraph_logica::TensorWidget>(R) else {
        let _ = writeln!(Stderr, "rustgraph: no hay memoria para los widgets");
        return Err(salida::SIN_MEMORIA);
    };

    // Los widgets.
    let mut puerta = match Puerta::nueva(relaciones, app, (ancho, alto), tensores) {
        Ok(p) => p,
        Err(e) => {
            let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let mensaje = match e.escribir(&mut buf) {
                Ok(m) => m,
                Err(cortado) => cortado,
            };
            let _ = writeln!(Stderr, "rustgraph: los widgets no cargaron: {mensaje}");
            return Err(salida::NO_CARGO);
        }
    };
    // La app que se acomoda sola se reparte en el tamaño de verdad (la tabla trae uno de
    // ejemplo).
    if let Err(e) = puerta.poner_tamano((ancho, alto)) {
        decir_error_carga("lo de adentro no entra en la pantalla", &e);
        return Err(salida::NO_CARGO);
    }

    // El fondo con luz se pinta una sola vez en su propia memoria; después solo se copia.
    if app.luz().is_some() {
        // Para lo más grande que pueda llegar a ser la ventana.
        let pixeles = capacidad.0.max(ancho) as usize * capacidad.1.max(alto) as usize;
        let dado = match reservar::<u32>(pixeles) {
            Some(fondo) => puerta.dar_fondo(fondo),
            None => false,
        };
        if !dado {
            let _ = writeln!(Stderr, "rustgraph: sin memoria para el fondo (se pinta en cada cuadro)");
        }
    }

    // Los valores de antes de los gráficos que corren, en su propia memoria.
    let puntos = puerta.puntos_que_pide();
    if puntos > 0 {
        let dado = match reservar::<Q64>(puntos) {
            Some(m) => puerta.dar_historias(m),
            None => false,
        };
        if !dado {
            let _ = writeln!(Stderr, "rustgraph: sin memoria para los gráficos (muestran solo el número de ahora)");
        }
    }
    Ok(puerta)
}

/// El medidor de la vuelta: mide si `RUSTGRAPH_MEDIR=1` (ver [`medir`]).
#[cfg(not(test))]
fn medidor_nuevo() -> medir::Medidor {
    let activo = rt::entorno(b"RUSTGRAPH_MEDIR") == Some(b"1");
    medir::Medidor::nuevo(activo, kernel::monotonic_ns())
}

/// Una vuelta más: si pasó un segundo y se mide, dice cómo anduvo la salida `nombre`.
#[cfg(not(test))]
fn medir(medidor: &mut medir::Medidor, nombre: &str) {
    use core::fmt::Write as _;
    if let Some(s) = medidor.vuelta(kernel::monotonic_ns()) {
        let _ = writeln!(kernel::Stderr, "rustgraph {nombre}: {s}");
    }
}

/// Si un texto nuevo no entró en su caja, lo dice.
#[cfg(not(test))]
fn decir_fallo<const R: usize, const O: usize>(puerta: &mut Puerta<'static, R, O>) {
    use core::fmt::Write as _;
    if let Some(e) = puerta.tomar_fallo() {
        let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
        let mensaje = match e.escribir(&mut buf) {
            Ok(m) => m,
            Err(cortado) => cortado,
        };
        let _ = writeln!(kernel::Stderr, "rustgraph: un texto no entra: {mensaje}");
    }
}

/// La ruta del socket del escritorio en `ruta`: `WAYLAND_DISPLAY` si es absoluta, si no
/// `XDG_RUNTIME_DIR/WAYLAND_DISPLAY`. Da el largo, o `None` si falta algo o no entra.
#[cfg(not(test))]
fn ruta_del_escritorio(ruta: &mut [u8; MAX_RUTA]) -> Option<usize> {
    let nombre = rt::entorno(b"WAYLAND_DISPLAY")?;
    if nombre.first() == Some(&b'/') {
        return juntar(ruta, &[nombre]);
    }
    let dir = rt::entorno(b"XDG_RUNTIME_DIR")?;
    juntar(ruta, &[dir, b"/", nombre])
}

/// El título de la ventana: «RustGraph: » y el nombre del programa (sin su carpeta).
#[cfg(not(test))]
fn titulo_del_programa(titulo: &mut [u8; 64]) -> usize {
    let programa = rt::argumentos().next().unwrap_or(b"app");
    let nombre = programa.rsplit(|&c| c == b'/').next().unwrap_or(programa);
    let n = nombre.len().min(titulo.len() - 11);
    juntar(titulo, &[b"RustGraph: ", &nombre[..n]]).unwrap_or(0)
}

/// Copia los pedazos uno detrás de otro en `destino`. Da el largo, o `None` si no entran.
fn juntar(destino: &mut [u8], pedazos: &[&[u8]]) -> Option<usize> {
    let mut n = 0;
    for p in pedazos {
        destino.get_mut(n..n + p.len())?.copy_from_slice(p);
        n += p.len();
    }
    Some(n)
}

/// `n` cosas de memoria nueva, pedida al sistema (llega en cero). `None` si no hay.
#[cfg(not(test))]
fn reservar<T>(n: usize) -> Option<&'static mut [T]> {
    let bytes = n.checked_mul(core::mem::size_of::<T>())?.max(1);
    let p = kernel::mmap_anon(bytes).ok()?;
    // SAFETY: memoria nueva, alineada a página, en cero y válida todo el programa. Todo lo que se
    // pide (casillas del caché, tensores, píxeles del fondo y valores Q64 de los gráficos) acepta
    // el cero: el director llena los tensores al cargar.
    Some(unsafe { core::slice::from_raw_parts_mut(p as *mut T, n) })
}
