//! La puerta de entrada de RustGraph: lo que hace falta para que una app arranque.
//!
//! Una app dice dos cosas y nada más:
//!
//! - **qué widgets tiene** (sus [`Relaciones`]: etiqueta, lugar y destino de cada uno);
//! - **qué hace cuando se toca uno** (una función que recibe el nombre del destino).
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
mod puerta;
mod textos;
mod valores;

#[cfg(test)]
mod tests;

pub use puerta::App;
pub use puerta::Puerta;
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
pub use rustgraph_aspecto::Paleta;
pub use rustgraph_catalogo::icono;
pub use rustgraph_catalogo::variante;
pub use rustgraph_catalogo::widget;
pub use rustgraph_logica::declarar;
pub use rustgraph_logica::Esquina;
pub use rustgraph_logica::Luz;
pub use rustgraph_logica::LuzQueCorre;
pub use rustgraph_logica::Lugar;
pub use rustgraph_logica::Opcion;
pub use rustgraph_logica::Relaciones;
pub use rustgraph_logica::Sombra;
pub use rustgraph_logica::TensorWidget;
pub use rustgraph_render::Surface;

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
}

/// Espera cuando no hay nada que dibujar: 1 ms (no se nota y no gasta el procesador).
#[cfg(not(test))]
const REPOSO_NS: u64 = 1_000_000;

/// Arranca la app más simple y no vuelve hasta que termina.
///
/// - `relaciones`: los widgets de la app.
/// - `funciones`: los nombres de los destinos, los mismos que usan las relaciones.
/// - `al_tocar`: lo que hace la app cuando se toca un widget. Recibe el nombre del destino y
///   dice si sigue ([`Seguir::Si`]) o termina ([`Seguir::Salir`]).
///
/// Devuelve el código de salida (ver [`salida`]). Esc termina si ningún widget lo usa. Para
/// una app con textos que cambian o con reloj, [`arrancar_app`].
#[cfg(not(test))]
pub fn arrancar<const R: usize, const O: usize>(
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

    // 2. La memoria: el caché de las letras (sin él se dibuja igual, más despacio) y los
    //    tensores de los widgets (el director los llena al cargar).
    let cache = reservar::<rustgraph_texto::Casilla>(rustgraph_texto::CASILLAS);
    let hay_cache = cache.is_some_and(rustgraph_texto::dar_cache);
    if !hay_cache {
        let _ = writeln!(Stderr, "rustgraph: sin caché de letras (no hubo memoria)");
    }
    let Some(tensores) = reservar::<rustgraph_logica::TensorWidget>(R) else {
        let _ = writeln!(Stderr, "rustgraph: no hay memoria para los widgets");
        return salida::SIN_MEMORIA;
    };

    // 3. Los widgets.
    let mut puerta = match Puerta::nueva(relaciones, app, (ancho, alto), tensores) {
        Ok(p) => p,
        Err(e) => {
            let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let mensaje = match e.escribir(&mut buf) {
                Ok(m) => m,
                Err(cortado) => cortado,
            };
            let _ = writeln!(Stderr, "rustgraph: los widgets no cargaron: {mensaje}");
            return salida::NO_CARGO;
        }
    };

    // El fondo con luz se pinta una sola vez en su propia memoria; después solo se copia.
    if app.luz().is_some() {
        let pixeles = ancho as usize * alto as usize;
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

    // 4. El ratón y el teclado.
    let mut entradas = entradas::abrir(ancho, alto, puerta.puntero());
    if !entradas::alguna(&entradas) {
        let _ = writeln!(Stderr, "rustgraph: {}", entradas::AYUDA_PERMISOS);
        return salida::SIN_ENTRADA;
    }

    // 5. La vuelta.
    let inicio = kernel::monotonic_ns();
    loop {
        for entrada in entradas.iter_mut().flatten() {
            // Todos los dispositivos mueven el mismo puntero (ratón y panel táctil).
            entrada.fijar_posicion(puerta.puntero());
            while let Some(evento) = entrada.leer_evento() {
                if puerta.evento(&evento, app) == Seguir::Salir {
                    return salida::BIEN;
                }
            }
        }
        puerta.pasar(kernel::monotonic_ns() - inicio, app);
        if let Some(e) = puerta.tomar_fallo() {
            let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let mensaje = match e.escribir(&mut buf) {
                Ok(m) => m,
                Err(cortado) => cortado,
            };
            let _ = writeln!(Stderr, "rustgraph: un texto no entra: {mensaje}");
        }
        if !puerta.hay_que_dibujar() {
            kernel::sleep_ns(REPOSO_NS);
            continue;
        }
        let lienzo = pantalla.back();
        puerta.dibujar(&lienzo);
        if let Err(e) = pantalla.present() {
            let _ = writeln!(Stderr, "rustgraph: la pantalla falló: {e}");
            return salida::FALLO_PANTALLA;
        }
    }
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
