//! CAM: abre la pantalla (DRM/KMS) y los dispositivos de entrada (evdev),
//! reserva la memoria grande con `mmap` y le pasa todo a `cam::App`.
//!
//!     cam [--config cam.conf] [programa.nc | dibujo.dxf | pieza.croquis]
//!
//! Se ejecuta desde una consola de texto (sin compositor gráfico).

#![no_std]
#![no_main]

use cam::config::{self, Config};
use cam::{App, Logo, Memoria};
use cam_biblioteca::contorno::{Contorno, Elemento};
use display::{Display, Salida};
use kernel::{self as k, Ruta};
use cam_biblioteca::proceso::PuntoCapa;
use rt::{argumentos, entorno, entry, eprintln};

entry!(run);

/// Espera cuando no hay nada que dibujar.
const REPOSO_NS: u64 = 1_000_000;
/// Tamaños máximos. Los editores piden además su memoria fija (historia y portapapeles).
const EDITOR_BYTES: usize = componentes::editor::bytes_memoria(64 << 20);
const DXF_BYTES: usize = 32 << 20;
/// El código W de la ventana del cubo.
const TEXTO_W_BYTES: usize = componentes::editor::bytes_memoria(4 << 20);
const DXF_ELEMENTOS: usize = 100_000;
const DXF_CONTORNOS: usize = 20_000;
/// Celdas de la simulación con material (por el triple: material, pieza y choques).
const MATERIAL_CELDAS: usize = 1 << 19;
const DXF_PUNTOS: usize = 20_000;
const LOGO_BYTES: usize = 16 << 20;

/// Memoria anónima de `n` elementos `T` (el kernel la entrega en cero; los
/// tipos que se piden aceptan ese valor). `None` si no hay memoria.
fn reservar<T>(n: usize) -> Option<&'static mut [T]> {
    let bytes = n.checked_mul(core::mem::size_of::<T>())?.max(1);
    let p = k::mmap_anon(bytes).ok()?;
    // SAFETY: memoria nueva, alineada a página, en cero y válida todo el programa.
    Some(unsafe { core::slice::from_raw_parts_mut(p as *mut T, n) })
}

fn ayuda() {
    eprintln!("CAM {} — edición, simulación y generación de G-code (RustGraph)", cam::VERSION);
    eprintln!();
    eprintln!("Uso: cam [--config <archivo>] [programa.nc | dibujo.dxf | pieza.croquis]");
    eprintln!();
    eprintln!("  --config <archivo>  configuración (por defecto ./cam.conf o ~/.config/cam/cam.conf)");
    eprintln!("  --ayuda, -h         esta ayuda");
    eprintln!("  --version           versión");
    eprintln!();
    eprintln!("Se ejecuta desde una consola de texto (Ctrl+Alt+F3), sin escritorio gráfico.");
}

/// Abre la pantalla: la de `pantalla =` en cam.conf o la primera de
/// /dev/dri/card0…card3 que funcione (según la máquina, la placa con salida
/// de video no siempre es card0).
fn abrir_pantalla(cfg: &Config) -> Option<Display> {
    let probar = |ruta: &[u8]| -> Option<Display> {
        let nombre = core::str::from_utf8(ruta).unwrap_or("?");
        let r = Ruta::de(ruta).ok()?;
        match Display::open_salida(r.con_cero(), Salida::de_texto(cfg.salida.como_bytes())) {
            Ok(d) => {
                let (w, h) = (d.width(), d.height());
                eprintln!("cam: pantalla {} · salida {} · {}×{}", nombre, d.nombre_salida(), w, h);
                Some(d)
            }
            Err(e) => {
                eprintln!("cam: {}: {e}", nombre);
                None
            }
        }
    };
    if !cfg.pantalla.esta_vacio() {
        return probar(cfg.pantalla.como_bytes());
    }
    (0..4u8).find_map(|i| probar(&[b'/', b'd', b'e', b'v', b'/', b'd', b'r', b'i', b'/', b'c', b'a', b'r', b'd', b'0' + i]))
}

/// Busca y lee la configuración. Devuelve (config, carpeta del archivo).
fn cargar_config(explicita: Option<&[u8]>) -> (Config, Ruta) {
    let mut candidatas: [Option<Ruta>; 3] = [None, None, None];
    match explicita {
        Some(r) => candidatas[0] = Ruta::de(r).ok(),
        None => {
            candidatas[0] = Ruta::de(b"cam.conf").ok();
            if let Some(home) = entorno(b"HOME") {
                let mut r = Ruta::de(home).ok();
                if let Some(r) = r.as_mut() {
                    let _ = r.unir(b".config/cam/cam.conf");
                }
                candidatas[1] = r;
            }
            // Con sudo, HOME es /root: también la del usuario que lo lanzó.
            if let Some(usuario) = entorno(b"SUDO_USER") {
                let mut r = Ruta::de(b"/home").ok();
                if let Some(r) = r.as_mut() {
                    let _ = r.unir(usuario);
                    let _ = r.unir(b".config/cam/cam.conf");
                }
                candidatas[2] = r;
            }
        }
    }
    let mut buf = [0u8; 64 * 1024];
    for r in candidatas.iter().flatten() {
        if let Ok(n) = k::leer_archivo(r.con_cero(), &mut buf) {
            let bytes = r.como_bytes();
            let carpeta = match bytes.iter().rposition(|&c| c == b'/') {
                Some(i) => Ruta::de(&bytes[..i]).unwrap_or(Ruta::vacia()),
                None => Ruta::de(b".").unwrap_or(Ruta::vacia()),
            };
            eprintln!("cam: configuración {}", core::str::from_utf8(bytes).unwrap_or("?"));
            return (config::leer(&buf[..n]), carpeta);
        }
    }
    if explicita.is_some() {
        eprintln!("cam: no se pudo leer la configuración indicada; se usan valores de fábrica");
    } else {
        eprintln!("cam: no encontré cam.conf; se usan valores de fábrica. Busqué en:");
        for r in candidatas.iter().flatten() {
            eprintln!("       {}", core::str::from_utf8(r.como_bytes()).unwrap_or("?"));
        }
    }
    (Config::default(), Ruta::de(b".").unwrap_or(Ruta::vacia()))
}

/// Lee y decodifica el logo (PNG). `None` si no hay o falla (se avisa).
fn cargar_logo(cfg: &Config, carpeta: &Ruta) -> Option<Logo<'static>> {
    let nombre = cfg.empresa_logo.como_bytes();
    if nombre.is_empty() {
        return None;
    }
    let ruta = if nombre.first() == Some(&b'/') { Ruta::de(nombre).ok()? } else {
        let mut r = carpeta.clone();
        r.unir(nombre).ok()?;
        r
    };
    let datos = reservar::<u8>(LOGO_BYTES)?;
    let n = match k::leer_archivo(ruta.con_cero(), datos) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("cam: no se pudo leer el logo {} (errno {})", core::str::from_utf8(ruta.como_bytes()).unwrap_or("?"), e.0);
            return None;
        }
    };
    let png = &datos[..n];
    let info = match rustgraph_imagen::info(png) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("cam: el logo no es un PNG válido: {:?}", e);
            return None;
        }
    };
    let trabajo = reservar::<u8>(info.tamano_trabajo())?;
    let pixeles = reservar::<u32>(info.pixeles())?;
    match rustgraph_imagen::decodificar(png, trabajo, pixeles) {
        Ok(i) => Some(Logo { pixeles, ancho: i.ancho, alto: i.alto }),
        Err(e) => {
            eprintln!("cam: no se pudo decodificar el logo: {:?}", e);
            None
        }
    }
}

fn run() -> i32 {
    // ── Argumentos ──
    let mut config_explicita: Option<&'static [u8]> = None;
    let mut archivo: Option<&'static [u8]> = None;
    let mut args = argumentos().skip(1);
    while let Some(a) = args.next() {
        match a {
            b"--ayuda" | b"-h" | b"--help" => {
                ayuda();
                return 0;
            }
            b"--version" => {
                eprintln!("cam {}", cam::VERSION);
                return 0;
            }
            b"--config" => match args.next() {
                Some(r) => config_explicita = Some(r),
                None => {
                    eprintln!("cam: falta el archivo después de --config");
                    return 2;
                }
            },
            otro if otro.starts_with(b"-") => {
                eprintln!("cam: opción desconocida {}", core::str::from_utf8(otro).unwrap_or("?"));
                ayuda();
                return 2;
            }
            otro => archivo = Some(otro),
        }
    }

    let (mut cfg, carpeta_cfg) = cargar_config(config_explicita);
    if let Some(home) = entorno(b"HOME").and_then(|h| core::str::from_utf8(h).ok()) {
        cfg.inicio = config::TextoFijo::de(home);
    }
    cfg.expandir_inicio();
    let logo = cargar_logo(&cfg, &carpeta_cfg);
    // Biblioteca de herramientas: la de cam.conf o herramientas.conf junto a él.
    if cfg.ruta_herramientas.esta_vacio() {
        let mut r = carpeta_cfg.clone();
        if r.unir(b"herramientas.conf").is_ok() {
            cfg.ruta_herramientas = config::TextoFijo::de(core::str::from_utf8(r.como_bytes()).unwrap_or(""));
        }
    }
    // Las máquinas del taller: las de cam.conf o maquinas.conf junto a él.
    if cfg.ruta_maquinas.esta_vacio() {
        let mut r = carpeta_cfg.clone();
        if r.unir(b"maquinas.conf").is_ok() {
            cfg.ruta_maquinas = config::TextoFijo::de(core::str::from_utf8(r.como_bytes()).unwrap_or(""));
        }
    }

    // Lugar de los paneles: paneles.conf junto a cam.conf.
    {
        let mut r = carpeta_cfg.clone();
        if r.unir(b"paneles.conf").is_ok() {
            cfg.ruta_paneles = config::TextoFijo::de(core::str::from_utf8(r.como_bytes()).unwrap_or(""));
        }
    }

    // ── Pantalla ──
    let Some(mut d) = abrir_pantalla(&cfg) else {
        eprintln!("cam: no se pudo abrir la pantalla.");
        eprintln!("     Ejecutalo desde una consola de texto, sin escritorio gráfico, con el usuario en el");
        eprintln!("     grupo 'video'. Si la placa es otra, indicala en cam.conf: pantalla = /dev/dri/cardN");
        return 1;
    };
    let (w, h) = (d.width(), d.height());
    eprintln!("cam: pantalla {}x{} @ {} Hz", w, h, d.refresh_hz());

    // El caché de las letras (la memoria la da main). Sin él se dibuja igual, más despacio.
    if !reservar::<rustgraph_texto::Casilla>(rustgraph_texto::CASILLAS).is_some_and(rustgraph_texto::dar_cache) {
        eprintln!("cam: sin caché de letras (no hubo memoria)");
    }

    // ── Memoria grande ──
    let memoria = (|| {
        Some(Memoria {
            editor: reservar::<u8>(EDITOR_BYTES)?,
            capa: reservar::<u32>(w as usize * h as usize)?,
            dxf_texto: reservar::<u8>(DXF_BYTES)?,
            dxf_elementos: reservar::<Elemento>(DXF_ELEMENTOS)?,
            dxf_contornos: reservar::<Contorno>(DXF_CONTORNOS)?,
            dxf_puntos: reservar::<PuntoCapa>(DXF_PUNTOS)?,
            diseno: reservar::<u8>(cam::diseno::bytes_memoria())?,
            diseno_color: reservar::<u32>(w as usize * h as usize)?,
            diseno_caras: reservar::<u32>(w as usize * h as usize)?,
            ensamble: reservar::<u8>(cam::ensamble::bytes_memoria())?,
            ensamble_color: reservar::<u32>(w as usize * h as usize)?,
            ensamble_caras: reservar::<u32>(w as usize * h as usize)?,
            pieza_aux: reservar::<u8>(cam::diseno::bytes_memoria())?,
            material: reservar::<motor::q64::Q64>(MATERIAL_CELDAS * 3)?,
            material_color: reservar::<u32>(w as usize * h as usize)?,
            cubos: reservar::<u8>(cam_biblioteca::capas::bytes_memoria())?,
            texto_w: reservar::<u8>(TEXTO_W_BYTES)?,
            archivos_nombres: reservar::<u8>(componentes::dialogo::BANCO_NOMBRES)?,
            archivos_entradas: reservar::<componentes::dialogo::Entrada>(componentes::dialogo::MAX_ENTRADAS)?,
            campos: reservar::<rustgraph_logica::TensorWidget>(cam::CAMPOS)?,
            previa: reservar::<cam::previa::Trazo>(cam::previa::MAX_TRAMOS)?,
            hoja: reservar::<u8>(cam::informe::HOJA_BYTES)?,
            hoja_renglones: reservar::<u32>(cam::informe::HOJA_RENGLONES)?,
            relieve: cam::tallado::MemoriaRelieve {
                alturas: reservar::<motor::q64::Q64>(cam::tallado::CELDAS)?,
                dist: reservar::<i64>(cam::tallado::CELDAS)?,
                trabajo: reservar::<i64>(cam::tallado::LARGO_TRABAJO)?,
                huella: reservar::<motor::q64::Q64>(cam::tallado::LARGO_HUELLA)?,
                z: reservar::<motor::q64::Q64>(cam::tallado::CELDAS)?,
                medio: reservar::<i64>(cam::tallado::CELDAS)?,
            },
            en_v: cam::tallado::MemoriaV {
                dist: reservar::<i64>(cam::tallado::CELDAS)?,
                rasgo: reservar::<u32>(cam::tallado::CELDAS)?,
                marca: reservar::<u8>(cam::tallado::CELDAS)?,
                trabajo: reservar::<i64>(cam::tallado::LARGO_TRABAJO_V)?,
            },
            tensor: reservar::<u64>(cam_biblioteca::tensor::PALABRAS)?,
            imagen_archivo: reservar::<u8>(cam::imagen_relieve::ARCHIVO_BYTES)?,
            imagen_trabajo: reservar::<u8>(cam::imagen_relieve::TRABAJO_BYTES)?,
            imagen_px: reservar::<u32>(cam::imagen_relieve::PIXELES)?,
            imagen_marcas: reservar::<u8>(cam::imagen_relieve::MARCAS)?,
            imagen_vuelta: reservar::<motor::q64::Punto2>(cam::imagen_relieve::VUELTA)?,
            torno: reservar::<motor::q64::Q64>(cam::torno::MUESTRAS)?,
            anillos: reservar::<cam_biblioteca::torno::Anillo>(cam::torno::ANILLOS)?,
        })
    })();
    let Some(memoria) = memoria else {
        eprintln!("cam: no hay memoria suficiente");
        return 3;
    };

    let ruta_herr = Ruta::de(cfg.ruta_herramientas.como_bytes()).unwrap_or(Ruta::vacia());
    let ruta_maq = Ruta::de(cfg.ruta_maquinas.como_bytes()).unwrap_or(Ruta::vacia());
    let mut app = App::nueva(w, h, cfg, memoria, logo, k::monotonic_ns());
    {
        let mut buf = [0u8; 128 * 1024];
        match k::leer_archivo(ruta_herr.con_cero(), &mut buf) {
            Ok(n) => app.cargar_herramientas(Some(&buf[..n])),
            Err(_) => app.cargar_herramientas(None),
        }
        match k::leer_archivo(ruta_maq.con_cero(), &mut buf) {
            Ok(n) => app.cargar_maquinas(Some(&buf[..n])),
            Err(_) => app.cargar_maquinas(None),
        }
    }
    if let Ok(r) = Ruta::de(app.config.ruta_paneles.como_bytes()) {
        let mut buf = [0u8; 4096];
        if let Ok(n) = k::leer_archivo(r.con_cero(), &mut buf) {
            app.cargar_paneles(&buf[..n]);
        }
    }
    if let Some(a) = archivo {
        let termina = |ext: &[u8]| a.len() > ext.len() && a[a.len() - ext.len()..].eq_ignore_ascii_case(ext);
        if termina(b".dxf") {
            app.importar_dxf(a);
        } else if termina(b".croquis") {
            app.abrir_diseno(a);
        } else {
            app.abrir_archivo(a);
            app.fijar_modo(cam::Modo::Programa);
        }
    }

    // ── Entrada ──
    let mut ins = input::abrir_todos(w, h, app.cursor());
    if ins.iter().all(|i| i.is_none()) {
        eprintln!("cam: no se pudo abrir ningún /dev/input/event*.");
        eprintln!("     Agregá tu usuario al grupo 'input' (sudo usermod -aG input $USER) y volvé a iniciar sesión.");
        return 4;
    }

    loop {
        for inp in ins.iter_mut().flatten() {
            // Ratón y touchpad mueven el mismo cursor.
            inp.fijar_posicion(app.cursor());
            while let Some(ev) = inp.leer_evento() {
                app.evento(&ev);
            }
        }
        if app.quiere_salir() {
            break;
        }
        let s = d.back();
        // La app redibuja la pantalla entera: el buffer trasero nunca queda viejo.
        if app.frame(&s, k::monotonic_ns()) {
            if let Err(e) = d.present() {
                eprintln!("cam: present falló: {e}");
                return 5;
            }
        } else {
            k::sleep_ns(REPOSO_NS);
        }
    }
    0
}
