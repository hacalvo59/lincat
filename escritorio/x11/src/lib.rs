//! La ventana en un escritorio X11, sin libc ni bibliotecas. Sirve también dentro de un
//! escritorio Wayland que trae su X11 (Xwayland): ahí el escritorio le pone a la ventana su
//! propio marco, con su barra, sus botones y su sombra.
//!
//! ```text
//!  la app ──(pedidos, 4-40 B)──▶  socket /tmp/.X11-unix/X0  ──▶  el escritorio
//!     │                                                            │
//!     └──── dibuja en ──▶ memoria compartida (2 búferes) ◀── la muestra
//! ```
//!
//! - Se entra con la llave del usuario ([`llave`]), se crea la ventana con su título, su
//!   tamaño fijo y el aviso de cerrar, y se le pone un puntero invisible (RustGraph dibuja el
//!   suyo).
//! - Los píxeles van por la extensión MIT-SHM: la memoria se le pasa al escritorio una sola vez
//!   (su descriptor por el socket) y en cada cuadro solo va el pedido de mostrar un búfer. El
//!   escritorio avisa cuando lo terminó de copiar: recién ahí ese búfer se vuelve a usar.
//! - El ratón y el teclado llegan como eventos del bus (las teclas, con los mismos números del
//!   teclado propio de RustGraph).

#![no_std]

pub mod llave;
pub mod pedidos;

use bus::Evento;
use motor::Point2D;
use pedidos::Pedido;
use pedidos::leer_i16;
use pedidos::leer_u16;
use pedidos::leer_u32;
use rustgraph_render::Surface;

/// Lo que puede fallar al abrir o al hablar con el servidor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Falla {
    /// No se pudo conectar al socket (el número del sistema).
    Conectar(i32),
    /// El servidor no dejó entrar (sin llave, o la llave no sirve).
    Rechazo,
    /// El servidor no ofrece algo que hace falta (su nombre).
    Falta(&'static str),
    /// La pantalla no guarda los colores como RustGraph (0x00RRGGBB en 32 bits).
    Colores,
    /// No hubo memoria compartida para los píxeles.
    SinMemoria,
    /// Se cortó la conexión o falló al enviar o recibir.
    Conexion(i32),
    /// El servidor dijo que hubo un error (el pedido y el código).
    Protocolo(u8, u8),
    /// Un pedido no entró en su lugar (un título demasiado largo).
    PedidoLargo,
    /// El tamaño pedido no sirve (cero o demasiado grande).
    Tamano,
}

impl core::fmt::Display for Falla {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Falla::Conectar(e) => write!(f, "no se pudo conectar al X11 (error {e})"),
            Falla::Rechazo => write!(f, "el X11 no dejó entrar (¿falta la llave de XAUTHORITY?)"),
            Falla::Falta(n) => write!(f, "el X11 no ofrece {n}"),
            Falla::Colores => write!(f, "la pantalla del X11 no usa colores de 32 bits"),
            Falla::SinMemoria => write!(f, "no hubo memoria compartida para la ventana"),
            Falla::Conexion(e) => write!(f, "se cortó la conexión con el X11 (error {e})"),
            Falla::Protocolo(p, c) => write!(f, "el X11 dio un error (pedido {p}, código {c})"),
            Falla::PedidoLargo => write!(f, "un pedido no entró (¿el título es muy largo?)"),
            Falla::Tamano => write!(f, "el tamaño de la ventana no sirve"),
        }
    }
}

/// Lo más grande que puede ser un lado de la ventana.
pub const MAX_LADO: u32 = 8192;
/// Dónde queda el puntero cuando sale de la ventana: lejos de todo, para que nada quede
/// resaltado.
pub const FUERA: Point2D = Point2D::new(-10_000, -10_000);
/// Lo más largo que puede ser la ruta del socket (la de un socket Unix).
pub const MAX_RUTA: usize = 107;

/// Lo que se junta de lo que llega antes de leerlo.
const ENTRADA: usize = 16 * 1024;
/// La respuesta al saludo puede ser larga (todas las pantallas y sus colores).
const SALUDO: usize = 64 * 1024;
/// Los eventos que esperan a la app.
const MAX_EVENTOS: usize = 256;
/// Cada cuánto se muestra un cuadro como mucho: 60 por segundo.
const PERIODO_NS: u64 = 16_666_666;
/// Cuánto se espera una respuesta del servidor.
const ESPERA_NS: u64 = 5_000_000_000;

// Los pedidos del protocolo que se usan.
const CREAR_VENTANA: u8 = 1;
const MOSTRAR_VENTANA: u8 = 8;
const PEDIR_ATOMO: u8 = 16;
const PONER_PROPIEDAD: u8 = 18;
const CREAR_MAPA: u8 = 53;
const BORRAR_MAPA: u8 = 54;
const CREAR_PINCEL: u8 = 55;
const LLENAR_RECTANGULOS: u8 = 70;
const CREAR_PUNTERO: u8 = 93;
const BUSCAR_EXTENSION: u8 = 98;
// Los de MIT-SHM (van con el número de la extensión).
const SHM_VERSION: u8 = 0;
const SHM_PONER_IMAGEN: u8 = 3;
const SHM_ATAR_FD: u8 = 6;
// Los átomos que trae el protocolo.
const ATOMO: u32 = 4;
const TEXTO: u32 = 31;
const NOMBRE_VENTANA: u32 = 39;
const MEDIDAS_VENTANA: u32 = 40;
const TIPO_MEDIDAS: u32 = 41;
const CLASE_VENTANA: u32 = 67;
// Lo que la ventana quiere oír: teclas, botones, entrar y salir, moverse, pintar, el foco.
// Y los cambios de tamaño (StructureNotify).
const OIR: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x8000 | 0x2_0000 | 0x20_0000;
/// Lo más chica que puede quedar una ventana de tamaño libre.
const MIN_LIBRE: (u32, u32) = (160, 100);

/// Qué clase de ventana se abre.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Clase<'a> {
    /// La ventana de la app, con su título y el marco del escritorio. Con `fijo` el tamaño no
    /// cambia; si no, el escritorio la deja estirar y avisa el tamaño nuevo.
    Principal { titulo: &'a [u8], fijo: bool },
    /// Una ventana de primer nivel que pide su lugar en la pantalla (el escritorio puede no
    /// hacerle caso), con su título, el marco del escritorio y tamaño libre.
    Suelta { titulo: &'a [u8], x: i16, y: i16 },
    /// Una ventana dentro de otra (`padre`, el número que da [`Ventana::id`]), en un lugar fijo
    /// respecto de ella: se mueve con ella y no lleva marco. El escritorio no la estira; si la
    /// madre cambia de tamaño, el X11 la acomoda según su `gravedad`.
    Hija { padre: u32, x: i16, y: i16, gravedad: Gravedad },
}

/// Dónde se queda una ventana hija cuando la madre cambia de tamaño.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gravedad {
    /// En su lugar, contado desde arriba a la izquierda.
    ArribaIzquierda = 1,
    /// A la misma distancia de la esquina de abajo a la derecha.
    AbajoDerecha = 9,
}

/// Los números del protocolo que da el servidor al entrar.
#[derive(Copy, Clone, Default)]
struct Servidor {
    base: u32,
    mascara: u32,
    raiz: u32,
    profundidad: u8,
    /// El tamaño de la pantalla (de todos los monitores juntos).
    pantalla: (u32, u32),
}

/// Una ventana abierta en el X11.
pub struct Ventana {
    fd: i32,
    servidor: Servidor,
    siguiente_id: u32,
    secuencia: u16,
    ventana: u32,
    pincel: u32,
    shm: u8,
    shm_evento: u8,
    segmento: u32,
    cerrar_atomo: u32,
    entrada: [u8; ENTRADA],
    hay: usize,
    /// El tamaño de ahora y lo que entra en cada búfer (con tamaño libre, la pantalla entera:
    /// la memoria se pide una sola vez).
    ancho: u32,
    alto: u32,
    capacidad: (u32, u32),
    /// El escritorio cambió el tamaño y la app todavía no lo leyó.
    cambio: bool,
    pixeles: *mut u8,
    largo: usize,
    ocupado: [bool; 2],
    toca: usize,
    proximo_ns: u64,
    cerrar: bool,
    activa: bool,
    pide_dibujo: bool,
    falla: Option<Falla>,
    eventos: [Evento; MAX_EVENTOS],
    primero: usize,
    cuantos: usize,
    perdidos: u32,
}

/// La ruta del socket de la pantalla `display` (":0", ":1.0") en `ruta`: da su largo y el
/// número de la pantalla. Solo pantallas de esta máquina.
pub fn ruta_del_display<'a>(display: &'a [u8], ruta: &mut [u8; MAX_RUTA]) -> Option<(usize, &'a [u8])> {
    let resto = display.strip_prefix(b":")?;
    let numero = resto.split(|&c| c == b'.').next()?;
    if numero.is_empty() || !numero.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let base = b"/tmp/.X11-unix/X";
    let n = base.len() + numero.len();
    if n >= MAX_RUTA {
        return None;
    }
    ruta[..base.len()].copy_from_slice(base);
    ruta[base.len()..n].copy_from_slice(numero);
    Some((n, numero))
}

impl Ventana {
    /// Abre una ventana de `ancho` × `alto` con el título `titulo` en el X11 cuyo socket está en
    /// `ruta`, entrando con `llave` (si el servidor la pide). El escritorio le pone su marco.
    ///
    /// Con tamaño libre (ver [`Clase`]) el escritorio la deja agrandar, achicar y maximizar, y
    /// avisa el tamaño nuevo ([`Ventana::tomar_cambio`]); la memoria alcanza para la pantalla
    /// entera.
    pub fn abrir(ruta: &[u8], llave: Option<&[u8; llave::LARGO]>, clase: Clase<'_>, ancho: u32, alto: u32) -> Result<Ventana, Falla> {
        if ancho == 0 || alto == 0 || ancho > MAX_LADO || alto > MAX_LADO {
            return Err(Falla::Tamano);
        }
        let fd = kernel::unix_conectar(ruta).map_err(|e| Falla::Conectar(e.0))?;
        let mut v = Ventana {
            fd,
            servidor: Servidor::default(),
            siguiente_id: 0,
            secuencia: 0,
            ventana: 0,
            pincel: 0,
            shm: 0,
            shm_evento: 0,
            segmento: 0,
            cerrar_atomo: 0,
            entrada: [0; ENTRADA],
            hay: 0,
            ancho,
            alto,
            capacidad: (ancho, alto),
            cambio: false,
            pixeles: core::ptr::null_mut(),
            largo: 0,
            ocupado: [false; 2],
            toca: 0,
            proximo_ns: 0,
            cerrar: false,
            activa: false,
            pide_dibujo: true,
            falla: None,
            eventos: [Evento::Nulo; MAX_EVENTOS],
            primero: 0,
            cuantos: 0,
            perdidos: 0,
        };
        v.saludar(llave)?;
        let libre = matches!(clase, Clase::Principal { fijo: false, .. } | Clase::Suelta { .. });
        if libre {
            let (pw, ph) = v.servidor.pantalla;
            v.capacidad = (pw.max(ancho).min(MAX_LADO), ph.max(alto).min(MAX_LADO));
        }
        v.preparar_ventana(clase)?;
        v.preparar_memoria()?;
        Ok(v)
    }

    /// El ancho y el alto de la ventana.
    pub const fn tamano(&self) -> (u32, u32) {
        (self.ancho, self.alto)
    }

    /// ¿El escritorio pidió cerrarla (la cruz de su marco, Alt+F4)?
    pub const fn pidio_cerrar(&self) -> bool {
        self.cerrar
    }

    /// ¿Es la ventana de adelante (la que recibe el teclado)?
    pub const fn activa(&self) -> bool {
        self.activa
    }

    /// Cuántos eventos se perdieron porque la app no los leyó a tiempo (cero, si todo bien).
    pub const fn perdidos(&self) -> u32 {
        self.perdidos
    }

    /// Le dice al escritorio lo más chica que puede quedar la ventana (de tamaño libre): el
    /// escritorio frena el borde ahí. Por ejemplo, lo que hace falta para que lo de adentro no
    /// se encime.
    /// Lo más grande que puede llegar a ser la ventana (lo que entra en sus búferes): con tamaño
    /// libre, la pantalla entera; con tamaño fijo, el suyo.
    pub fn capacidad(&self) -> (u32, u32) {
        self.capacidad
    }

    pub fn poner_minimo(&mut self, ancho: u32, alto: u32) -> Result<(), Falla> {
        let (max_w, max_h) = self.capacidad;
        let (min_w, min_h) = (ancho.min(max_w), alto.min(max_h));
        let mut medidas = [0u8; 18 * 4];
        for (k, v) in [16 | 32, 0, 0, self.ancho, self.alto, min_w, min_h, max_w, max_h].iter().enumerate() {
            medidas[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        self.poner_propiedad(MEDIDAS_VENTANA, TIPO_MEDIDAS, 32, &medidas)
    }

    /// El número de la ventana en el X11 (para abrirle hijas).
    pub const fn id(&self) -> u32 {
        self.ventana
    }

    /// El tamaño nuevo, si el escritorio lo cambió desde la última vez que se preguntó.
    pub fn tomar_cambio(&mut self) -> Option<(u32, u32)> {
        core::mem::replace(&mut self.cambio, false).then_some((self.ancho, self.alto))
    }

    /// ¿El escritorio pide que se vuelva a mostrar (se destapó la ventana)? Lo pregunta y lo
    /// olvida.
    pub fn pide_dibujo(&mut self) -> bool {
        core::mem::replace(&mut self.pide_dibujo, false)
    }

    /// Atiende lo que mandó el escritorio, sin esperar: los eventos quedan para `leer_evento`.
    pub fn atender(&mut self) -> Result<(), Falla> {
        self.recibir()?;
        self.repartir(None);
        match self.falla {
            Some(f) => Err(f),
            None => Ok(()),
        }
    }

    /// El siguiente evento del ratón o del teclado.
    pub fn leer_evento(&mut self) -> Option<Evento> {
        if self.cuantos == 0 {
            return None;
        }
        let e = self.eventos[self.primero];
        self.primero = (self.primero + 1) % MAX_EVENTOS;
        self.cuantos -= 1;
        Some(e)
    }

    /// Un lienzo libre para dibujar, si hay: el escritorio puede estar copiando los dos, o
    /// todavía no pasó el tiempo de un cuadro.
    pub fn lienzo(&mut self) -> Option<Surface> {
        if self.pixeles.is_null() || kernel::monotonic_ns() < self.proximo_ns {
            return None;
        }
        let k = (0..2).map(|i| (self.toca + i) % 2).find(|&k| !self.ocupado[k])?;
        self.toca = k;
        // El cuadro siguiente se cuenta desde que empieza este (no desde que termina de
        // dibujarse: si no, un dibujo largo sumaría su tiempo al período).
        self.proximo_ns = kernel::monotonic_ns() + PERIODO_NS;
        // SAFETY: la memoria mide dos búferes de la capacidad y el tamaño de ahora entra en ella.
        Some(unsafe { Surface::new((self.pixeles as *mut u32).add(k * self.px_bufer()), self.ancho, self.alto, self.ancho, 16, 8, 0) })
    }

    /// Muestra lo dibujado en el último lienzo: el escritorio lo copia de la memoria compartida
    /// y avisa al terminar.
    pub fn presentar(&mut self) -> Result<(), Falla> {
        let k = self.toca;
        self.ocupado[k] = true;
        self.toca = (k + 1) % 2;
        let (w, h) = (self.ancho as u16, self.alto as u16);
        let desde = (k * self.px_bufer() * 4) as u32;
        let p = Pedido::nuevo(self.shm, SHM_PONER_IMAGEN)
            .u32(self.ventana)
            .u32(self.pincel)
            .u16(w)
            .u16(h)
            .u16(0)
            .u16(0)
            .u16(w)
            .u16(h)
            .i16(0)
            .i16(0)
            .u8(self.servidor.profundidad)
            .u8(2) // los píxeles seguidos (ZPixmap)
            .u8(1) // que avise al terminar
            .u8(0)
            .u32(self.segmento)
            .u32(desde);
        self.enviar(p, None)
    }

    // ── Por dentro ──────────────────────────────────────────────────────

    /// Los píxeles que entran en cada búfer.
    const fn px_bufer(&self) -> usize {
        self.capacidad.0 as usize * self.capacidad.1 as usize
    }

    /// Entra al servidor con la llave y toma sus números: la ventana raíz, su profundidad y
    /// cómo guarda los colores.
    fn saludar(&mut self, llave: Option<&[u8; llave::LARGO]>) -> Result<(), Falla> {
        let (nombre, dato): (&[u8], &[u8]) = match llave {
            Some(l) => (llave::NOMBRE, l),
            None => (b"", b""),
        };
        let mut p = pedidos::saludo(nombre, dato);
        let b = pedidos::bytes_saludo(&mut p);
        let mut copia = [0u8; 64];
        copia[..b.len()].copy_from_slice(b);
        self.mandar_bytes(&copia[..b.len()], None)?;
        // La respuesta: 8 bytes de cabecera y su largo (de a 4 bytes).
        let mut r = [0u8; SALUDO];
        self.leer_justo(&mut r[..8])?;
        let largo = 8 + leer_u16(&r, 6) as usize * 4;
        if largo > SALUDO {
            return Err(Falla::Falta("una respuesta al saludo más corta"));
        }
        self.leer_justo(&mut r[8..largo])?;
        if r[0] != 1 {
            return Err(Falla::Rechazo);
        }
        let d = &r[8..largo];
        let vendedor = leer_u16(d, 16) as usize;
        let formatos = d[21] as usize;
        if d[20] == 0 {
            return Err(Falla::Falta("una pantalla"));
        }
        self.servidor.base = leer_u32(d, 4);
        self.servidor.mascara = leer_u32(d, 8);
        let mut i = 32 + vendedor.div_ceil(4) * 4;
        // Cada formato: profundidad y bits por píxel.
        let formatos_en = i;
        i += formatos * 8;
        let pantalla = d.get(i..i + 40).ok_or(Falla::Falta("una pantalla completa"))?;
        self.servidor.raiz = leer_u32(pantalla, 0);
        self.servidor.pantalla = (leer_u16(pantalla, 20) as u32, leer_u16(pantalla, 22) as u32);
        let visual = leer_u32(pantalla, 32);
        self.servidor.profundidad = pantalla[38];
        let profundidades = pantalla[39] as usize;
        let bits = (0..formatos).map(|k| &d[formatos_en + k * 8..formatos_en + k * 8 + 2]).find(|f| f[0] == self.servidor.profundidad).map(|f| f[1]);
        if bits != Some(32) {
            return Err(Falla::Colores);
        }
        // Los colores del visual de la raíz: rojo, verde y azul donde los pone RustGraph.
        let mut j = i + 40;
        let mut colores_bien = false;
        for _ in 0..profundidades {
            let cab = d.get(j..j + 8).ok_or(Falla::Colores)?;
            let visuales = leer_u16(cab, 2) as usize;
            j += 8;
            for _ in 0..visuales {
                let vis = d.get(j..j + 24).ok_or(Falla::Colores)?;
                if leer_u32(vis, 0) == visual {
                    colores_bien = leer_u32(vis, 8) == 0xFF_0000 && leer_u32(vis, 12) == 0xFF00 && leer_u32(vis, 16) == 0xFF;
                }
                j += 24;
            }
        }
        if !colores_bien {
            return Err(Falla::Colores);
        }
        Ok(())
    }

    /// Crea la ventana, con su título, su tamaño fijo, el aviso de cerrar y un puntero
    /// invisible, y la muestra.
    fn preparar_ventana(&mut self, clase: Clase<'_>) -> Result<(), Falla> {
        let raiz = self.servidor.raiz;
        let (padre, x, y, gravedad) = match clase {
            Clase::Hija { padre, x, y, gravedad } => (padre, x, y, gravedad as u32),
            Clase::Suelta { x, y, .. } => (raiz, x, y, 1),
            Clase::Principal { .. } => (raiz, 0, 0, 1),
        };
        // El puntero invisible: un mapa de 1 × 1 en cero, de forma y de máscara.
        let mapa = self.nuevo_id();
        self.enviar(Pedido::nuevo(CREAR_MAPA, 1).u32(mapa).u32(raiz).u16(1).u16(1), None)?;
        let pincel_mapa = self.nuevo_id();
        self.enviar(Pedido::nuevo(CREAR_PINCEL, 0).u32(pincel_mapa).u32(mapa).u32(0x4 | 0x1_0000).u32(0).u32(0), None)?;
        self.enviar(Pedido::nuevo(LLENAR_RECTANGULOS, 0).u32(mapa).u32(pincel_mapa).i16(0).i16(0).u16(1).u16(1), None)?;
        let puntero = self.nuevo_id();
        let p = Pedido::nuevo(CREAR_PUNTERO, 0).u32(puntero).u32(mapa).u32(mapa).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0);
        self.enviar(p, None)?;
        self.enviar(Pedido::nuevo(BORRAR_MAPA, 0).u32(mapa), None)?;
        // La ventana: fondo negro, su gravedad, lo que oye y el puntero invisible.
        self.ventana = self.nuevo_id();
        let (w, h) = (self.ancho as u16, self.alto as u16);
        let p = Pedido::nuevo(CREAR_VENTANA, 0)
            .u32(self.ventana)
            .u32(padre)
            .i16(x)
            .i16(y)
            .u16(w)
            .u16(h)
            .u16(0)
            .u16(1) // la que se ve (InputOutput)
            .u32(0) // el visual de la madre
            .u32(0x2 | 0x20 | 0x800 | 0x4000)
            .u32(0)
            .u32(gravedad)
            .u32(OIR)
            .u32(puntero);
        self.enviar(p, None)?;
        // El pincel para mostrar la imagen (sin avisos de copia).
        self.pincel = self.nuevo_id();
        self.enviar(Pedido::nuevo(CREAR_PINCEL, 0).u32(self.pincel).u32(self.ventana).u32(0x1_0000).u32(0), None)?;
        let (titulo, fijo) = match clase {
            // Una hija no lleva título ni marco: se muestra y listo.
            Clase::Hija { .. } => return self.enviar(Pedido::nuevo(MOSTRAR_VENTANA, 0).u32(self.ventana), None),
            Clase::Suelta { titulo, .. } => (titulo, false),
            Clase::Principal { titulo, fijo } => (titulo, fijo),
        };
        // El título (el viejo y el de UTF-8), la clase y el tamaño fijo.
        let utf8 = self.atomo(b"UTF8_STRING")?;
        let nombre_net = self.atomo(b"_NET_WM_NAME")?;
        self.poner_propiedad(NOMBRE_VENTANA, TEXTO, 8, titulo)?;
        self.poner_propiedad(nombre_net, utf8, 8, titulo)?;
        self.poner_propiedad(CLASE_VENTANA, TEXTO, 8, b"lincat\0RustGraph\0")?;
        let mut medidas = [0u8; 18 * 4];
        let (wi, hi) = (self.ancho, self.alto);
        // flags: el mínimo y el máximo; después x, y, ancho, alto (viejos) y los dos tamaños.
        // Con tamaño libre, solo un mínimo chico y el máximo de la memoria.
        let (min_w, min_h) = if fijo { (wi, hi) } else { (MIN_LIBRE.0.min(wi), MIN_LIBRE.1.min(hi)) };
        let (max_w, max_h) = if fijo { (wi, hi) } else { self.capacidad };
        // La suelta pide además su lugar (USPosition y PPosition).
        let (lugar, lx, ly) = if let Clase::Suelta { x, y, .. } = clase { (1 | 4, x as i32 as u32, y as i32 as u32) } else { (0, 0, 0) };
        for (k, v) in [16 | 32 | lugar, lx, ly, wi, hi, min_w, min_h, max_w, max_h].iter().enumerate() {
            medidas[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        self.poner_propiedad(MEDIDAS_VENTANA, TIPO_MEDIDAS, 32, &medidas)?;
        // El aviso de cerrar: que el escritorio pregunte en vez de cortar la conexión.
        let protocolos = self.atomo(b"WM_PROTOCOLS")?;
        self.cerrar_atomo = self.atomo(b"WM_DELETE_WINDOW")?;
        let cerrar = self.cerrar_atomo.to_le_bytes();
        self.poner_propiedad(protocolos, ATOMO, 32, &cerrar)?;
        self.enviar(Pedido::nuevo(MOSTRAR_VENTANA, 0).u32(self.ventana), None)
    }

    /// La memoria compartida: dos búferes seguidos en un archivo en memoria, atados al servidor
    /// por MIT-SHM (versión 1.2 o más, la que acepta el descriptor).
    fn preparar_memoria(&mut self) -> Result<(), Falla> {
        let r = self.preguntar(Pedido::nuevo(BUSCAR_EXTENSION, 0).u16(7).u16(0).bytes(b"MIT-SHM"))?;
        if r[8] == 0 {
            return Err(Falla::Falta("MIT-SHM"));
        }
        self.shm = r[9];
        self.shm_evento = r[10];
        let r = self.preguntar(Pedido::nuevo(self.shm, SHM_VERSION))?;
        let (mayor, menor) = (leer_u16(&r, 8), leer_u16(&r, 10));
        if (mayor, menor) < (1, 2) {
            return Err(Falla::Falta("MIT-SHM 1.2"));
        }
        let uno = self.px_bufer() * 4;
        let largo = uno * 2;
        let memfd = kernel::memfd_crear(b"rustgraph-ventana").map_err(|_| Falla::SinMemoria)?;
        if kernel::ftruncate(memfd, largo as u64).is_err() {
            let _ = kernel::close(memfd);
            return Err(Falla::SinMemoria);
        }
        let Ok(p) = kernel::mmap_fd(memfd, largo, 0) else {
            let _ = kernel::close(memfd);
            return Err(Falla::SinMemoria);
        };
        self.pixeles = p;
        self.largo = largo;
        self.segmento = self.nuevo_id();
        let pedido = Pedido::nuevo(self.shm, SHM_ATAR_FD).u32(self.segmento).u8(0).u8(0).u8(0).u8(0);
        let r = self.enviar(pedido, Some(memfd));
        // El servidor ya tiene su copia del descriptor.
        let _ = kernel::close(memfd);
        r
    }

    fn nuevo_id(&mut self) -> u32 {
        let id = self.servidor.base | (self.siguiente_id & self.servidor.mascara);
        self.siguiente_id += 1;
        id
    }

    /// El número de un nombre (un «átomo»), preguntándole al servidor.
    fn atomo(&mut self, nombre: &[u8]) -> Result<u32, Falla> {
        let r = self.preguntar(Pedido::nuevo(PEDIR_ATOMO, 0).u16(nombre.len() as u16).u16(0).bytes(nombre))?;
        Ok(leer_u32(&r, 8))
    }

    fn poner_propiedad(&mut self, propiedad: u32, tipo: u32, formato: u8, datos: &[u8]) -> Result<(), Falla> {
        let cuantos = datos.len() as u32 / (formato as u32 / 8);
        let p = Pedido::nuevo(PONER_PROPIEDAD, 0).u32(self.ventana).u32(propiedad).u32(tipo).u8(formato).u8(0).u8(0).u8(0).u32(cuantos).bytes(datos);
        self.enviar(p, None)
    }

    /// Manda un pedido que tiene respuesta y la espera (los eventos que lleguen mientras tanto
    /// quedan para la app). Da los primeros 32 bytes de la respuesta.
    fn preguntar(&mut self, p: Pedido) -> Result<[u8; 32], Falla> {
        self.enviar(p, None)?;
        let esperada = self.secuencia;
        let limite = kernel::monotonic_ns() + ESPERA_NS;
        loop {
            self.recibir()?;
            if let Some(r) = self.repartir(Some(esperada)) {
                return Ok(r);
            }
            if let Some(f) = self.falla {
                return Err(f);
            }
            if kernel::monotonic_ns() > limite {
                return Err(Falla::Conexion(kernel::ETIMEDOUT));
            }
            kernel::sleep_ns(200_000);
        }
    }

    fn enviar(&mut self, mut p: Pedido, fd: Option<i32>) -> Result<(), Falla> {
        let mut copia = [0u8; pedidos::MAX_PEDIDO];
        let b = p.listo();
        let n = b.len();
        copia[..n].copy_from_slice(b);
        if p.roto {
            return Err(Falla::PedidoLargo);
        }
        self.secuencia = self.secuencia.wrapping_add(1);
        self.mandar_bytes(&copia[..n], fd)
    }

    fn mandar_bytes(&mut self, b: &[u8], fd: Option<i32>) -> Result<(), Falla> {
        let mut hecho = 0;
        let mut con_fd = fd;
        while hecho < b.len() {
            match kernel::enviar_con_fd(self.fd, &b[hecho..], con_fd) {
                Ok(n) => {
                    hecho += n;
                    con_fd = None;
                }
                Err(kernel::Errno(kernel::EAGAIN)) => kernel::sleep_ns(100_000),
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
        Ok(())
    }

    /// Lee exactamente lo que cabe en `b` (para el saludo, que llega antes que todo).
    fn leer_justo(&mut self, b: &mut [u8]) -> Result<(), Falla> {
        let limite = kernel::monotonic_ns() + ESPERA_NS;
        let mut hecho = 0;
        while hecho < b.len() {
            let mut fds = [-1; kernel::MAX_FD_RECIBIDOS];
            match kernel::recibir_con_fds(self.fd, &mut b[hecho..], &mut fds) {
                Ok((0, _)) => return Err(Falla::Conexion(0)),
                Ok((n, k)) => {
                    hecho += n;
                    cerrar_fds(&fds[..k]);
                }
                Err(kernel::Errno(kernel::EAGAIN)) => {
                    if kernel::monotonic_ns() > limite {
                        return Err(Falla::Conexion(kernel::ETIMEDOUT));
                    }
                    kernel::sleep_ns(200_000);
                }
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
        Ok(())
    }

    /// Junta lo que llegó, sin esperar.
    fn recibir(&mut self) -> Result<(), Falla> {
        loop {
            let mut fds = [-1; kernel::MAX_FD_RECIBIDOS];
            let libre = &mut self.entrada[self.hay..];
            if libre.is_empty() {
                return Ok(());
            }
            match kernel::recibir_con_fds(self.fd, libre, &mut fds) {
                Ok((0, _)) => return Err(Falla::Conexion(0)),
                Ok((n, k)) => {
                    self.hay += n;
                    cerrar_fds(&fds[..k]);
                }
                Err(kernel::Errno(kernel::EAGAIN)) => return Ok(()),
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
    }

    /// Atiende cada mensaje entero que llegó, en orden; lo que queda a medias se corre al
    /// principio. Si se espera la respuesta `esperada`, la da y deja el resto para después.
    fn repartir(&mut self, esperada: Option<u16>) -> Option<[u8; 32]> {
        let mut i = 0;
        let mut respuesta = None;
        while let Some(largo) = pedidos::largo_mensaje(&self.entrada[i..self.hay]) {
            if i + largo > self.hay {
                if largo > ENTRADA {
                    // Una respuesta que no entra nunca: no se espera ninguna así de larga.
                    self.falla = Some(Falla::Conexion(0));
                    self.hay = 0;
                    return None;
                }
                break;
            }
            let mut m = [0u8; 32];
            m.copy_from_slice(&self.entrada[i..i + 32]);
            i += largo;
            if m[0] == 1 {
                if Some(leer_u16(&m, 2)) == esperada {
                    respuesta = Some(m);
                    break;
                }
                continue;
            }
            self.atender_mensaje(&m);
        }
        self.entrada.copy_within(i..self.hay, 0);
        self.hay -= i;
        respuesta
    }

    fn atender_mensaje(&mut self, m: &[u8; 32]) {
        let codigo = m[0] & 0x7F;
        let punto = || Point2D::new(leer_i16(m, 24) as i32, leer_i16(m, 26) as i32);
        match codigo {
            // Un error: el pedido que lo dio y el código.
            0 => self.falla = Some(Falla::Protocolo(m[10], m[1])),
            // Teclas: los números del X11 son los del teclado más 8.
            2 => self.poner(Evento::TeclaPresionada(m[1].saturating_sub(8) as u32)),
            3 => self.poner(Evento::TeclaLiberada(m[1].saturating_sub(8) as u32)),
            // Botones: 1 izquierdo, 2 del medio, 3 derecho, 4 y 5 la rueda.
            4 => {
                let p = punto();
                match m[1] {
                    1 => self.poner(Evento::MouseClick(p)),
                    2 => self.poner(Evento::MouseMedio(p)),
                    3 => self.poner(Evento::MouseAuxClick(p)),
                    4 => self.poner(Evento::Rueda(1)),
                    5 => self.poner(Evento::Rueda(-1)),
                    _ => {}
                }
            }
            5 => {
                let p = punto();
                match m[1] {
                    1 => self.poner(Evento::MouseSuelto(p)),
                    2 => self.poner(Evento::MouseMedioSuelto(p)),
                    _ => {}
                }
            }
            // Moverse y entrar: dónde está el puntero; salir: lejos de todo.
            6 | 7 => self.poner(Evento::MouseMove(punto())),
            8 => self.poner(Evento::MouseMove(FUERA)),
            // El foco: la ventana pasa adelante o atrás.
            9 => self.activa = true,
            10 => self.activa = false,
            // Se destapó: hay que volver a mostrar.
            12 => self.pide_dibujo = true,
            // El escritorio cambió el tamaño o el lugar: se toma el tamaño (lo que entra).
            22 => {
                let w = (leer_u16(m, 20) as u32).clamp(1, self.capacidad.0);
                let h = (leer_u16(m, 22) as u32).clamp(1, self.capacidad.1);
                if (w, h) != (self.ancho, self.alto) {
                    self.ancho = w;
                    self.alto = h;
                    self.cambio = true;
                    self.pide_dibujo = true;
                }
            }
            // El escritorio pide cerrar.
            33 if leer_u32(m, 12) == self.cerrar_atomo && self.cerrar_atomo != 0 => self.cerrar = true,
            // El escritorio terminó de copiar un búfer: se puede volver a usar.
            c if c == self.shm_evento && self.shm != 0 => {
                let px = self.px_bufer() * 4;
                let desde = leer_u32(m, 16) as usize;
                if px > 0 && desde / px < 2 {
                    self.ocupado[desde / px] = false;
                }
            }
            _ => {}
        }
    }

    fn poner(&mut self, e: Evento) {
        if self.cuantos == MAX_EVENTOS {
            self.perdidos = self.perdidos.saturating_add(1);
            return;
        }
        self.eventos[(self.primero + self.cuantos) % MAX_EVENTOS] = e;
        self.cuantos += 1;
    }
}

/// Cierra los descriptores que el servidor haya mandado (no se usan).
fn cerrar_fds(fds: &[i32]) {
    for &f in fds {
        let _ = kernel::close(f);
    }
}

impl Drop for Ventana {
    fn drop(&mut self) {
        if !self.pixeles.is_null() {
            // SAFETY: la memoria se mapeó con este largo y nadie más la usa.
            let _ = unsafe { kernel::munmap(self.pixeles, self.largo) };
        }
        let _ = kernel::close(self.fd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_ruta_de_cada_pantalla() {
        let mut ruta = [0u8; MAX_RUTA];
        let (n, numero) = ruta_del_display(b":0", &mut ruta).expect("local");
        assert_eq!(&ruta[..n], b"/tmp/.X11-unix/X0");
        assert_eq!(numero, b"0");
        let (n, numero) = ruta_del_display(b":12.0", &mut ruta).expect("con pantalla");
        assert_eq!(&ruta[..n], b"/tmp/.X11-unix/X12");
        assert_eq!(numero, b"12");
        assert_eq!(ruta_del_display(b"otra:0", &mut ruta), None, "de otra máquina");
        assert_eq!(ruta_del_display(b":", &mut ruta), None);
        assert_eq!(ruta_del_display(b":a", &mut ruta), None);
    }
}
