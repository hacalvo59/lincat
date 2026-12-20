//! rustgraph-ui: núcleo retenido de interfaz de usuario.
//!
//! La interfaz es un **árbol de nodos en un registro fijo** (`Arbol<N>`): sin
//! alloc, sin recursión, con tiempo por frame acotado y predecible (pensado para
//! interfaces de máquina con cero jitter). Encima hay atajos para armar la UI
//! rápido en código:
//!
//! ```ignore
//! let mut ui: Arbol<256> = Arbol::nuevo();
//! let fila = ui.fila(RAIZ);
//! let ok = ui.boton(fila, "Guardar");
//! ui.con(ok).variante(Variante::Sugerido);
//! // por frame:
//! ui.procesar(&evento);
//! while let Some(a) = ui.siguiente_accion() { /* a.id, a.tipo */ }
//! if ui.necesita_dibujar() { ui.dibujar(&superficie, &tema, momento_ns); }
//! ```
//!
//! Reglas que garantizan el determinismo:
//! - Un hijo siempre tiene id mayor que su padre. Medir = recorrer los ids de
//!   mayor a menor (hijos antes que padres); acomodar = de menor a mayor
//!   (padres antes que hijos). Dos pasadas lineales, O(N), sin pila.
//! - Las acciones salen por una cola fija (`Accion`), identificadas por id.
//! - Solo se redibuja si algo cambió (`necesita_dibujar`).
//! - La UI es datos: `nodos()` expone el registro completo para inspección,
//!   editores visuales o serialización.

#![no_std]

use rustgraph_aspecto::mezclar;
pub use rustgraph_aspecto::Icono;
use bus::Evento;
pub use rustgraph_entrada_texto::{cabe, ALTO_LINEA, Campo, NoCabe, PARPADEO_NS};
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, FOCO, HOVER, NORMAL, PRESIONADO};
use rustgraph_texto::{alto_texto, ancho_texto, ancho_texto_con, dibujar_texto, dibujar_texto_con, Fuente};
pub use rustgraph_widgets::{Theme, Variante};

// ══════════════════════════════════════════════════════════════════════════════
// 1. TIPOS BÁSICOS
// ══════════════════════════════════════════════════════════════════════════════

/// Identificador de nodo (índice en el registro).
pub type Id = u16;
/// Id inexistente.
pub const NINGUNO: Id = u16::MAX;
/// La raíz siempre es el nodo 0 (una columna que ocupa el área).
pub const RAIZ: Id = 0;

/// Capacidad fija del texto de un nodo, en bytes UTF-8.
pub const TEXTO_MAX: usize = 48;
/// Capacidad fija de la cola de acciones.
pub const ACCIONES_MAX: usize = 64;
/// Máximo de columnas de una grilla.
pub const GRILLA_MAX_COL: usize = 16;

/// Códigos de tecla (evdev).
pub mod tecla {
    pub const ESC: u32 = 1;
    pub const TAB: u32 = 15;
    pub const ENTER: u32 = 28;
    pub const ESPACIO: u32 = 57;
    pub const IZQUIERDA: u32 = 105;
    pub const DERECHA: u32 = 106;
    pub const INICIO: u32 = 102;
    pub const FIN: u32 = 107;
    /// MAYÚS izquierda/derecha: el árbol la rastrea para los campos de texto.
    pub const MAYUS_IZQ: u32 = 42;
    pub const MAYUS_DER: u32 = 54;
}

/// Texto de largo fijo (registro fijo): a lo sumo [`TEXTO_MAX`] bytes; uno más largo no entra y
/// se dice (no se corta callado).
#[derive(Copy, Clone)]
pub struct Texto {
    b: [u8; TEXTO_MAX],
    n: u8,
}

impl Texto {
    pub const VACIO: Texto = Texto { b: [0; TEXTO_MAX], n: 0 };

    /// El texto, o `None` si pasa de [`TEXTO_MAX`] bytes.
    pub fn de(s: &str) -> Option<Self> {
        if s.len() > TEXTO_MAX {
            return None;
        }
        let mut b = [0u8; TEXTO_MAX];
        b[..s.len()].copy_from_slice(s.as_bytes());
        Some(Texto { b, n: s.len() as u8 })
    }

    pub fn como_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n as usize]).unwrap_or("")
    }
}

impl core::fmt::Debug for Texto {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.como_str(), f)
    }
}

/// Tamaño pedido en un eje.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Medida {
    /// Píxeles exactos.
    Fija(u16),
    /// Lo que pida el contenido.
    Ajustar,
    /// Repartir el espacio libre con este peso (en el eje cruzado: estirar).
    Llenar(u8),
}

/// Alineación de los hijos en el eje cruzado del contenedor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alinear {
    Inicio,
    Centro,
    Fin,
    Estirar,
}

/// Clase de nodo.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Tipo {
    /// Hijos apilados verticalmente.
    Columna,
    /// Hijos en línea horizontal.
    Fila,
    /// Hijos en `columnas` columnas de igual ancho.
    Grilla { columnas: u8 },
    /// Columna con fondo de tarjeta (superficie elevada).
    Tarjeta,
    /// Texto.
    Etiqueta,
    /// Texto grande en negrita.
    Titulo,
    /// Botón con texto y/o ícono.
    Boton { variante: Variante, icono: Option<Icono> },
    /// Casilla de verificación con texto (`valor` 0/1).
    Casilla,
    /// Interruptor de encendido con texto (`valor` 0/1).
    Interruptor,
    /// Deslizador entre `min` y `max` (`valor`).
    Deslizador { min: i32, max: i32 },
    /// Barra de progreso de 0 a `max` (`valor`).
    Progreso { max: i32 },
    /// Campo de texto editable de una línea (`campo`). El estado completo
    /// (texto, cursor, selección, scroll y modo contraseña) vive en
    /// `Nodo::campo`, reutilizando `rustgraph-entrada-texto`.
    Campo,
    /// Línea divisoria.
    Separador,
    /// Espacio elástico.
    Espaciador,
    /// Área libre: la aplicación dibuja adentro (usar `rect(id)`).
    Lienzo,
}

impl Tipo {
    const fn es_contenedor(&self) -> bool {
        matches!(self, Tipo::Columna | Tipo::Fila | Tipo::Grilla { .. } | Tipo::Tarjeta)
    }
    const fn es_interactivo(&self) -> bool {
        matches!(self, Tipo::Boton { .. } | Tipo::Casilla | Tipo::Interruptor | Tipo::Deslizador { .. } | Tipo::Campo)
    }
}

/// Banderas de nodo.
pub mod bandera {
    pub const VISIBLE: u8 = 1;
    pub const HABILITADO: u8 = 2;
    /// Texto secundario (color tenue).
    pub const TENUE: u8 = 4;
}

/// Un registro del árbol. Tamaño fijo; los vínculos son ids.
#[derive(Copy, Clone, Debug)]
pub struct Nodo {
    pub tipo: Tipo,
    pub padre: Id,
    pub primer_hijo: Id,
    pub ultimo_hijo: Id,
    pub siguiente: Id,
    pub ancho: Medida,
    pub alto: Medida,
    /// Margen interior (contenedores).
    pub margen: u8,
    /// Espacio entre hijos (contenedores).
    pub espacio: u8,
    /// Alineación de los hijos en el eje cruzado (contenedores).
    pub alinear: Alinear,
    pub banderas: u8,
    pub texto: Texto,
    pub valor: i32,
    /// Estado del campo de texto (solo para `Tipo::Campo`; reutiliza
    /// `rustgraph-entrada-texto`). ~96 B/nodo, a cambio de cero lógica nueva.
    pub campo: Campo,
    /// Rect calculado por la disposición.
    pub rect: Rect,
    /// Tamaño intrínseco calculado al medir.
    medido: (u16, u16),
}

impl Nodo {
    const VACIO: Nodo = Nodo {
        tipo: Tipo::Espaciador,
        padre: NINGUNO,
        primer_hijo: NINGUNO,
        ultimo_hijo: NINGUNO,
        siguiente: NINGUNO,
        ancho: Medida::Ajustar,
        alto: Medida::Ajustar,
        margen: 0,
        espacio: 0,
        alinear: Alinear::Inicio,
        banderas: bandera::VISIBLE | bandera::HABILITADO,
        texto: Texto::VACIO,
        valor: 0,
        campo: Campo::nuevo(),
        rect: Rect::new(0, 0, 0, 0),
        medido: (0, 0),
    };

    pub const fn visible(&self) -> bool { self.banderas & bandera::VISIBLE != 0 }
    pub const fn habilitado(&self) -> bool { self.banderas & bandera::HABILITADO != 0 }
}

/// Qué pasó con un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoAccion {
    /// Botón activado (clic o Enter/Espacio).
    Clic,
    /// Cambió el valor (casilla, interruptor, deslizador).
    Cambio(i32),
}

/// Acción emitida por la UI hacia la aplicación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Accion {
    pub id: Id,
    pub tipo: TipoAccion,
}

// ══════════════════════════════════════════════════════════════════════════════
// 2. ÁRBOL
// ══════════════════════════════════════════════════════════════════════════════

/// Árbol de interfaz con capacidad fija de `N` nodos.
pub struct Arbol<const N: usize> {
    nodos: [Nodo; N],
    n: usize,
    area: Rect,
    hover: Id,
    presionado: Id,
    foco: Id,
    /// Estado de MAYÚS rastreado de los eventos de teclado: los campos de
    /// texto lo usan para mayúsculas y para extender la selección.
    mayus: bool,
    acciones: [Accion; ACCIONES_MAX],
    acc_ini: usize,
    acc_n: usize,
    /// Acciones descartadas porque la cola estaba llena.
    pub acciones_perdidas: u32,
    disposicion_sucia: bool,
    sucio: bool,
    /// Nodo de descarte para `con()` con un id inválido.
    basura: Nodo,
}

impl<const N: usize> Default for Arbol<N> {
    fn default() -> Self { Self::nuevo() }
}

impl<const N: usize> Arbol<N> {
    /// Árbol con la raíz (columna con margen 16) ya creada.
    pub fn nuevo() -> Self {
        let mut a = Self {
            nodos: [Nodo::VACIO; N],
            n: 0,
            area: Rect::new(0, 0, 0, 0),
            hover: NINGUNO,
            presionado: NINGUNO,
            foco: NINGUNO,
            mayus: false,
            acciones: [Accion { id: NINGUNO, tipo: TipoAccion::Clic }; ACCIONES_MAX],
            acc_ini: 0,
            acc_n: 0,
            acciones_perdidas: 0,
            disposicion_sucia: true,
            sucio: true,
            basura: Nodo::VACIO,
        };
        if N > 0 {
            let mut r = Nodo::VACIO;
            r.tipo = Tipo::Columna;
            r.ancho = Medida::Llenar(1);
            r.alto = Medida::Llenar(1);
            r.margen = 16;
            r.espacio = 12;
            a.nodos[0] = r;
            a.n = 1;
        }
        a
    }

    // ── Construcción ─────────────────────────────────────────────────────────

    /// Agrega un nodo como último hijo de `padre`. Devuelve `NINGUNO` si el
    /// registro está lleno, el padre no es un contenedor o el texto pasa de
    /// [`TEXTO_MAX`] bytes.
    pub fn agregar(&mut self, padre: Id, tipo: Tipo, texto: &str) -> Id {
        let p = padre as usize;
        if self.n >= N || p >= self.n || !self.nodos[p].tipo.es_contenedor() {
            return NINGUNO;
        }
        let Some(texto) = Texto::de(texto) else { return NINGUNO };
        let id = self.n as Id;
        let mut nodo = Nodo::VACIO;
        nodo.tipo = tipo;
        nodo.padre = padre;
        nodo.texto = texto;
        let padre_es_fila = matches!(self.nodos[p].tipo, Tipo::Fila);
        match tipo {
            Tipo::Columna | Tipo::Grilla { .. } => { nodo.espacio = 8; }
            Tipo::Fila => { nodo.espacio = 8; nodo.alinear = Alinear::Centro; }
            Tipo::Tarjeta => { nodo.margen = 12; nodo.espacio = 8; nodo.ancho = Medida::Llenar(1); }
            Tipo::Separador => {
                if padre_es_fila { nodo.alto = Medida::Llenar(1); } else { nodo.ancho = Medida::Llenar(1); }
            }
            Tipo::Espaciador => {
                if padre_es_fila { nodo.ancho = Medida::Llenar(1); } else { nodo.alto = Medida::Llenar(1); }
            }
            Tipo::Lienzo => { nodo.ancho = Medida::Llenar(1); nodo.alto = Medida::Llenar(1); }
            Tipo::Campo => { nodo.ancho = Medida::Llenar(1); }
            _ => {}
        }
        self.nodos[id as usize] = nodo;
        // Enlazar al final de la lista de hijos.
        let ult = self.nodos[p].ultimo_hijo;
        if ult == NINGUNO {
            self.nodos[p].primer_hijo = id;
        } else {
            self.nodos[ult as usize].siguiente = id;
        }
        self.nodos[p].ultimo_hijo = id;
        self.n += 1;
        self.disposicion_sucia = true;
        self.sucio = true;
        id
    }

    pub fn columna(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Columna, "") }
    pub fn fila(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Fila, "") }
    pub fn grilla(&mut self, padre: Id, columnas: u8) -> Id {
        self.agregar(padre, Tipo::Grilla { columnas: columnas.clamp(1, GRILLA_MAX_COL as u8) }, "")
    }
    pub fn tarjeta(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Tarjeta, "") }
    pub fn etiqueta(&mut self, padre: Id, t: &str) -> Id { self.agregar(padre, Tipo::Etiqueta, t) }
    pub fn titulo(&mut self, padre: Id, t: &str) -> Id { self.agregar(padre, Tipo::Titulo, t) }
    pub fn boton(&mut self, padre: Id, t: &str) -> Id {
        self.agregar(padre, Tipo::Boton { variante: Variante::Normal, icono: None }, t)
    }
    pub fn boton_icono(&mut self, padre: Id, icono: Icono) -> Id {
        self.agregar(padre, Tipo::Boton { variante: Variante::Normal, icono: Some(icono) }, "")
    }
    pub fn casilla(&mut self, padre: Id, t: &str, marcada: bool) -> Id {
        let id = self.agregar(padre, Tipo::Casilla, t);
        self.fijar_valor(id, marcada as i32);
        id
    }
    pub fn interruptor(&mut self, padre: Id, t: &str, encendido: bool) -> Id {
        let id = self.agregar(padre, Tipo::Interruptor, t);
        self.fijar_valor(id, encendido as i32);
        id
    }
    pub fn deslizador(&mut self, padre: Id, min: i32, max: i32, valor: i32) -> Id {
        let id = self.agregar(padre, Tipo::Deslizador { min, max: max.max(min) }, "");
        self.fijar_valor(id, valor);
        id
    }
    pub fn progreso(&mut self, padre: Id, max: i32, valor: i32) -> Id {
        let id = self.agregar(padre, Tipo::Progreso { max: max.max(1) }, "");
        self.fijar_valor(id, valor);
        id
    }
    /// Campo de texto editable de una línea, con texto inicial.
    /// [`NINGUNO`] si el árbol está lleno o el texto no entra en un campo
    /// (ver [`cabe`]).
    pub fn campo(&mut self, padre: Id, texto_inicial: &str) -> Id {
        if cabe(texto_inicial, false).is_err() { return NINGUNO; }
        let id = self.agregar(padre, Tipo::Campo, "");
        if id != NINGUNO {
            let entro = self.nodos[id as usize].campo.con_texto(texto_inicial);
            debug_assert!(entro.is_ok());
        }
        id
    }
    /// Campo en modo contraseña: dibuja asteriscos y guarda el texto real.
    pub fn campo_contrasena(&mut self, padre: Id, texto_inicial: &str) -> Id {
        let id = self.campo(padre, texto_inicial);
        if id != NINGUNO {
            self.nodos[id as usize].campo.poner_contrasena(true);
        }
        id
    }
    /// Campo multilínea (área de texto): acepta saltos con ENTER, envuelve
    /// las líneas al ancho de la caja y hace scroll vertical. Mide
    /// `LINEAS_AREA` líneas de alto por defecto.
    /// [`NINGUNO`] si el árbol está lleno o el texto no entra.
    pub fn area(&mut self, padre: Id, texto_inicial: &str) -> Id {
        if cabe(texto_inicial, true).is_err() { return NINGUNO; }
        let id = self.agregar(padre, Tipo::Campo, "");
        if id != NINGUNO {
            let n = &mut self.nodos[id as usize];
            n.campo.poner_multilinea(true);
            let entro = n.campo.con_texto(texto_inicial);
            debug_assert!(entro.is_ok());
        }
        id
    }
    pub fn separador(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Separador, "") }
    pub fn espaciador(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Espaciador, "") }
    pub fn lienzo(&mut self, padre: Id) -> Id { self.agregar(padre, Tipo::Lienzo, "") }

    /// Configurador encadenable de un nodo.
    pub fn con(&mut self, id: Id) -> Conf<'_> {
        self.disposicion_sucia = true;
        self.sucio = true;
        let nodo = if (id as usize) < self.n { &mut self.nodos[id as usize] } else { &mut self.basura };
        Conf { nodo }
    }

    // ── Estado ───────────────────────────────────────────────────────────────

    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }
    pub const fn capacidad(&self) -> usize { N }
    /// Registro completo (para inspección, editores visuales o serialización).
    pub fn nodos(&self) -> &[Nodo] { &self.nodos[..self.n] }
    pub fn nodo(&self, id: Id) -> Option<&Nodo> { self.nodos().get(id as usize) }
    pub fn rect(&self, id: Id) -> Rect { self.nodo(id).map(|n| n.rect).unwrap_or(Rect::new(0, 0, 0, 0)) }
    pub fn valor(&self, id: Id) -> i32 { self.nodo(id).map(|n| n.valor).unwrap_or(0) }
    pub fn texto(&self, id: Id) -> &str { self.nodo(id).map(|n| n.texto.como_str()).unwrap_or("") }
    pub fn foco(&self) -> Id { self.foco }
    pub fn hover(&self) -> Id { self.hover }
    /// ¿El foco está sobre un nodo Campo? El anfitrión lo usa para saber
    /// cuándo el cursor de texto parpadea (ver [`PARPADEO_NS`]).
    pub fn foco_es_campo(&self) -> bool {
        self.nodo(self.foco).map(|n| matches!(n.tipo, Tipo::Campo)).unwrap_or(false)
    }

    pub fn fijar_valor(&mut self, id: Id, v: i32) {
        if let Some(n) = self.nodos[..self.n].get_mut(id as usize) {
            let v = match n.tipo {
                Tipo::Deslizador { min, max } => v.clamp(min, max),
                Tipo::Progreso { max } => v.clamp(0, max),
                Tipo::Casilla | Tipo::Interruptor => (v != 0) as i32,
                _ => v,
            };
            if n.valor != v { n.valor = v; self.sucio = true; }
        }
    }

    /// Cambia el texto de un nodo. `false` si el nodo no existe o el texto no entra (en un
    /// campo, su tope; en los demás, [`TEXTO_MAX`] bytes).
    #[must_use = "devuelve false si el texto no entra"]
    pub fn fijar_texto(&mut self, id: Id, t: &str) -> bool {
        if let Some(n) = self.nodos[..self.n].get_mut(id as usize) {
            if matches!(n.tipo, Tipo::Campo) {
                // En un campo el texto vive en su propio estado (el `texto`
                // del nodo es el marcador); el cursor va al final.
                return match n.campo.con_texto(t) {
                    Ok(cambio) => { if cambio { self.sucio = true; } true }
                    Err(_) => false,
                };
            }
            let Some(texto) = Texto::de(t) else { return false };
            n.texto = texto;
            self.disposicion_sucia = true;
            self.sucio = true;
            return true;
        }
        false
    }

    /// Texto actual de un nodo Campo (`""` si el id no es un campo). Se puede
    /// leer en cualquier momento, incluso en modo contraseña.
    pub fn texto_campo(&self, id: Id) -> &str {
        self.nodo(id).map(|n| n.campo.texto()).unwrap_or("")
    }
    /// Selección de un nodo Campo: rango de bytes `(desde, hasta)`.
    pub fn seleccion_campo(&self, id: Id) -> (usize, usize) {
        self.nodo(id).map(|n| n.campo.seleccion()).unwrap_or((0, 0))
    }
    /// ¿El nodo Campo está en modo contraseña?
    pub fn campo_es_contrasena(&self, id: Id) -> bool {
        self.nodo(id).map(|n| n.campo.es_contrasena()).unwrap_or(false)
    }
    /// Marcador (placeholder) de un nodo Campo: se ve con la caja vacía y
    /// sin foco. Vive en `Nodo::texto`, que en un campo está libre. `false` si
    /// el nodo no es un campo (no toca la etiqueta de otro) o si el marcador
    /// pasa de [`TEXTO_MAX`] bytes.
    #[must_use = "devuelve false si no es un campo o el marcador no entra"]
    pub fn marcador(&mut self, id: Id, s: &str) -> bool {
        match self.nodos[..self.n].get_mut(id as usize) {
            Some(n) if matches!(n.tipo, Tipo::Campo) => {
                let Some(t) = Texto::de(s) else { return false };
                n.texto = t;
                self.sucio = true;
                true
            }
            _ => false,
        }
    }
    /// Reemplaza el texto de un nodo Campo (el cursor va al final).
    /// `Ok` dice si cambió algo (marca el árbol para redibujar); `Ok(false)`
    /// también si el id no es un campo. Si el texto no entra lo dice y no
    /// cambia nada.
    pub fn fijar_texto_campo(&mut self, id: Id, t: &str) -> Result<bool, NoCabe> {
        match self.nodos[..self.n].get_mut(id as usize) {
            Some(n) if matches!(n.tipo, Tipo::Campo) => {
                let cambio = n.campo.con_texto(t)?;
                if cambio { self.sucio = true; }
                Ok(cambio)
            }
            _ => Ok(false),
        }
    }

    fn fijar_bandera(&mut self, id: Id, b: u8, si: bool) {
        if let Some(n) = self.nodos[..self.n].get_mut(id as usize) {
            let antes = n.banderas;
            if si { n.banderas |= b } else { n.banderas &= !b }
            if antes != n.banderas { self.disposicion_sucia = true; self.sucio = true; }
        }
    }
    pub fn fijar_visible(&mut self, id: Id, si: bool) { self.fijar_bandera(id, bandera::VISIBLE, si); }
    pub fn fijar_habilitado(&mut self, id: Id, si: bool) { self.fijar_bandera(id, bandera::HABILITADO, si); }

    /// Área de pantalla que ocupa la raíz.
    pub fn fijar_area(&mut self, r: Rect) {
        if self.area != r { self.area = r; self.disposicion_sucia = true; self.sucio = true; }
    }

    /// `true` si hay algo nuevo que pintar.
    pub fn necesita_dibujar(&self) -> bool { self.sucio }
    /// Fuerza un redibujado (p. ej. tras cambiar de tema).
    pub fn invalidar(&mut self) { self.sucio = true; }

    /// Saca la acción más antigua de la cola.
    pub fn siguiente_accion(&mut self) -> Option<Accion> {
        if self.acc_n == 0 { return None; }
        let a = self.acciones[self.acc_ini];
        self.acc_ini = (self.acc_ini + 1) % ACCIONES_MAX;
        self.acc_n -= 1;
        Some(a)
    }

    fn emitir(&mut self, id: Id, tipo: TipoAccion) {
        if self.acc_n == ACCIONES_MAX {
            self.acciones_perdidas = self.acciones_perdidas.saturating_add(1);
            return;
        }
        let i = (self.acc_ini + self.acc_n) % ACCIONES_MAX;
        self.acciones[i] = Accion { id, tipo };
        self.acc_n += 1;
    }

    // ── Disposición: medir (ids ↓) y acomodar (ids ↑) ────────────────────────

    /// Recalcula tamaños y posiciones si hace falta. O(N), sin recursión.
    pub fn disponer(&mut self) {
        if !self.disposicion_sucia { return; }
        self.medir();
        self.acomodar();
        self.disposicion_sucia = false;
    }

    fn medir(&mut self) {
        for i in (0..self.n).rev() {
            let nodo = self.nodos[i];
            if !nodo.visible() { self.nodos[i].medido = (0, 0); continue; }
            let (mut w, mut h) = if nodo.tipo.es_contenedor() {
                self.medir_contenedor(&nodo)
            } else {
                medir_hoja(&nodo)
            };
            if let Medida::Fija(v) = nodo.ancho { w = v as u32; }
            if let Medida::Fija(v) = nodo.alto { h = v as u32; }
            self.nodos[i].medido = (w.min(u16::MAX as u32) as u16, h.min(u16::MAX as u32) as u16);
        }
    }

    fn medir_contenedor(&self, nodo: &Nodo) -> (u32, u32) {
        let m = nodo.margen as u32 * 2;
        let gap = nodo.espacio as u32;
        let (mut w, mut h, mut cuenta) = (0u32, 0u32, 0u32);
        match nodo.tipo {
            Tipo::Grilla { columnas } => {
                let c = columnas.max(1) as usize;
                let mut anchos = [0u32; GRILLA_MAX_COL];
                let mut alto_fila = 0u32;
                let mut filas = 0u32;
                for hijo in self.hijos_visibles(nodo) {
                    let (cw, ch) = (hijo.medido.0 as u32, hijo.medido.1 as u32);
                    let col = cuenta as usize % c;
                    anchos[col] = anchos[col].max(cw);
                    alto_fila = alto_fila.max(ch);
                    cuenta += 1;
                    if col == c - 1 { h += alto_fila; alto_fila = 0; filas += 1; }
                }
                if cuenta as usize % c != 0 { h += alto_fila; filas += 1; }
                let cols_usadas = (cuenta as usize).min(c);
                // Columnas de igual ancho: la más ancha manda.
                let max_col = anchos[..c].iter().copied().max().unwrap_or(0);
                w = max_col * cols_usadas as u32 + gap * (cols_usadas as u32).saturating_sub(1);
                h += gap * filas.saturating_sub(1);
            }
            Tipo::Fila => {
                for hijo in self.hijos_visibles(nodo) {
                    w += hijo.medido.0 as u32;
                    h = h.max(hijo.medido.1 as u32);
                    cuenta += 1;
                }
                w += gap * cuenta.saturating_sub(1);
            }
            _ => {
                for hijo in self.hijos_visibles(nodo) {
                    h += hijo.medido.1 as u32;
                    w = w.max(hijo.medido.0 as u32);
                    cuenta += 1;
                }
                h += gap * cuenta.saturating_sub(1);
            }
        }
        (w + m, h + m)
    }

    fn acomodar(&mut self) {
        for i in 0..self.n { self.nodos[i].rect = Rect::new(0, 0, 0, 0); }
        if self.n == 0 { return; }
        self.nodos[0].rect = self.area;
        for i in 0..self.n {
            let nodo = self.nodos[i];
            if !nodo.visible() || !nodo.tipo.es_contenedor() || nodo.rect.is_empty() { continue; }
            match nodo.tipo {
                Tipo::Fila => self.acomodar_lineal(&nodo, true),
                Tipo::Grilla { columnas } => self.acomodar_grilla(&nodo, columnas.max(1) as u32),
                _ => self.acomodar_lineal(&nodo, false),
            }
        }
    }

    /// Fila (`horizontal`) o columna: reparte el eje principal y alinea el cruzado.
    fn acomodar_lineal(&mut self, nodo: &Nodo, horizontal: bool) {
        let dentro = nodo.rect.inset(nodo.margen as u32);
        let (largo, cruz) = if horizontal { (dentro.w, dentro.h) } else { (dentro.h, dentro.w) };
        let gap = nodo.espacio as u32;
        // Pasada 1: lo que piden los fijos/ajustados y el peso total de los elásticos.
        let (mut ocupado, mut peso, mut cuenta) = (0u32, 0u32, 0u32);
        for hijo in self.hijos_visibles(nodo) {
            let medida = if horizontal { hijo.ancho } else { hijo.alto };
            match medida {
                Medida::Llenar(p) => peso += p.max(1) as u32,
                _ => ocupado += if horizontal { hijo.medido.0 } else { hijo.medido.1 } as u32,
            }
            cuenta += 1;
        }
        ocupado += gap * cuenta.saturating_sub(1);
        let libre = largo.saturating_sub(ocupado);
        // Pasada 2: posiciones.
        let mut cursor = 0u32;
        let mut repartido = 0u32;
        let mut peso_visto = 0u32;
        let mut id = nodo.primer_hijo;
        while id != NINGUNO {
            let h = self.nodos[id as usize];
            let este = id;
            id = h.siguiente;
            if !h.visible() { continue; }
            let (m_largo, m_cruz) = if horizontal { (h.ancho, h.alto) } else { (h.alto, h.ancho) };
            let (int_largo, int_cruz) = if horizontal {
                (h.medido.0 as u32, h.medido.1 as u32)
            } else {
                (h.medido.1 as u32, h.medido.0 as u32)
            };
            let l = match m_largo {
                Medida::Llenar(p) => {
                    // Reparto exacto: el acumulado redondea, no se pierden píxeles.
                    peso_visto += p.max(1) as u32;
                    let hasta = (libre as u64 * peso_visto as u64 / peso.max(1) as u64) as u32;
                    let l = hasta - repartido;
                    repartido = hasta;
                    l
                }
                _ => int_largo,
            };
            let estirar = matches!(m_cruz, Medida::Llenar(_)) || nodo.alinear == Alinear::Estirar;
            let c = if estirar { cruz } else { int_cruz.min(cruz) };
            let off_cruz = match nodo.alinear {
                Alinear::Centro => (cruz - c) / 2,
                Alinear::Fin => cruz - c,
                _ => 0,
            };
            let r = if horizontal {
                Rect::new(dentro.x + cursor as i32, dentro.y + off_cruz as i32, l, c)
            } else {
                Rect::new(dentro.x + off_cruz as i32, dentro.y + cursor as i32, c, l)
            };
            self.nodos[este as usize].rect = r;
            cursor = cursor.saturating_add(l + gap);
        }
    }

    fn acomodar_grilla(&mut self, nodo: &Nodo, columnas: u32) {
        let dentro = nodo.rect.inset(nodo.margen as u32);
        let gap = nodo.espacio as u32;
        let ancho_col = dentro.w.saturating_sub(gap * (columnas - 1)) / columnas;
        let mut k = 0u32;
        let mut y = dentro.y;
        let mut alto_fila = 0u32;
        let mut id = nodo.primer_hijo;
        while id != NINGUNO {
            let h = self.nodos[id as usize];
            let este = id;
            id = h.siguiente;
            if !h.visible() { continue; }
            let col = k % columnas;
            if col == 0 && k > 0 { y += (alto_fila + gap) as i32; alto_fila = 0; }
            let x = dentro.x + (col * (ancho_col + gap)) as i32;
            let estirar = matches!(h.ancho, Medida::Llenar(_)) || nodo.alinear == Alinear::Estirar;
            let w = if estirar { ancho_col } else { (h.medido.0 as u32).min(ancho_col) };
            let hh = h.medido.1 as u32;
            alto_fila = alto_fila.max(hh);
            self.nodos[este as usize].rect = Rect::new(x, y, w, hh);
            k += 1;
        }
    }

    fn hijos_visibles<'a>(&'a self, nodo: &Nodo) -> Hijos<'a, N> {
        Hijos { arbol: self, id: nodo.primer_hijo }
    }

    // ── Entrada ──────────────────────────────────────────────────────────────

    /// Nodo interactivo bajo el punto (el más profundo gana).
    pub fn nodo_en(&self, p: Point2D) -> Id {
        for i in (0..self.n).rev() {
            let n = &self.nodos[i];
            if n.tipo.es_interactivo() && n.visible() && n.habilitado() && n.rect.contains(p) {
                return i as Id;
            }
        }
        NINGUNO
    }

    /// Procesa un evento de entrada. Costo acotado: O(N) en el peor caso.
    pub fn procesar(&mut self, ev: &Evento) {
        self.disponer();
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.nodo_en(p);
                if h != self.hover { self.hover = h; self.sucio = true; }
                if self.presionado != NINGUNO {
                    match self.nodos[self.presionado as usize].tipo {
                        Tipo::Deslizador { .. } => self.arrastrar_deslizador(self.presionado, p),
                        // Arrastre de la selección del campo: el ancla queda
                        // donde cayó el clic y el cursor sigue al mouse.
                        Tipo::Campo => {
                            let r = self.nodos[self.presionado as usize].rect;
                            let antes = self.nodos[self.presionado as usize].campo.seleccion();
                            self.nodos[self.presionado as usize].campo.arrastrar_a(p, r);
                            if self.nodos[self.presionado as usize].campo.seleccion() != antes {
                                self.sucio = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Evento::MouseClick(p) => {
                let h = self.nodo_en(p);
                self.presionado = h;
                self.fijar_foco(h);
                self.sucio = true;
                if h != NINGUNO {
                    match self.nodos[h as usize].tipo {
                        Tipo::Deslizador { .. } => self.arrastrar_deslizador(h, p),
                        // El clic deja el cursor en la posición del mouse
                        // (colapsando la selección).
                        Tipo::Campo => {
                            let r = self.nodos[h as usize].rect;
                            let antes = self.nodos[h as usize].campo.seleccion();
                            self.nodos[h as usize].campo.clic(p, r);
                            if self.nodos[h as usize].campo.seleccion() != antes {
                                self.sucio = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Evento::MouseSuelto(p) => {
                let pr = self.presionado;
                self.presionado = NINGUNO;
                self.sucio = true;
                if pr != NINGUNO && self.nodo_en(p) == pr { self.activar(pr); }
            }
            Evento::TeclaPresionada(k) => {
                if k == tecla::MAYUS_IZQ || k == tecla::MAYUS_DER { self.mayus = true; return; }
                match k {
                    tecla::TAB => self.enfocar_siguiente(),
                    tecla::ESC if self.foco != NINGUNO => self.fijar_foco(NINGUNO),
                    // Con el foco en un campo, el teclado escribe ahí (ESPACIO
                    // inserta un espacio; ENTER y TAB no cambian el campo).
                    _ if self.foco != NINGUNO
                        && matches!(self.nodos[self.foco as usize].tipo, Tipo::Campo) => {
                        let cambio = self.nodos[self.foco as usize].campo.procesar_tecla(k, self.mayus);
                        if cambio { self.sucio = true; }
                    }
                    tecla::ENTER | tecla::ESPACIO if self.foco != NINGUNO => self.activar(self.foco),
                    tecla::IZQUIERDA | tecla::DERECHA if self.foco != NINGUNO => {
                        if let Tipo::Deslizador { min, max } = self.nodos[self.foco as usize].tipo {
                            let paso = ((max - min) / 20).max(1);
                            let v = self.nodos[self.foco as usize].valor
                                + if k == tecla::DERECHA { paso } else { -paso };
                            self.cambiar(self.foco, v);
                        }
                    }
                    _ => {}
                }
            }
            Evento::TeclaLiberada(k) => {
                if k == tecla::MAYUS_IZQ || k == tecla::MAYUS_DER { self.mayus = false; }
            }
            _ => {}
        }
    }

    /// Fija el foco global y lo refleja en los nodos Campo (el glow de foco y
    /// el cursor dependen del estado interno del campo; al perderlo se suelta
    /// la selección).
    fn fijar_foco(&mut self, id: Id) {
        if id == self.foco { return; }
        let viejo = self.foco;
        self.foco = id;
        if viejo != NINGUNO {
            if let Some(n) = self.nodos[..self.n].get_mut(viejo as usize) {
                if matches!(n.tipo, Tipo::Campo) { n.campo.poner_foco(false); }
            }
        }
        if id != NINGUNO {
            if let Some(n) = self.nodos[..self.n].get_mut(id as usize) {
                if matches!(n.tipo, Tipo::Campo) { n.campo.poner_foco(true); }
            }
        }
        self.sucio = true;
    }

    /// Clic o tecla de acción sobre un widget.
    fn activar(&mut self, id: Id) {
        match self.nodos[id as usize].tipo {
            Tipo::Boton { .. } => self.emitir(id, TipoAccion::Clic),
            Tipo::Casilla | Tipo::Interruptor => {
                let v = 1 - self.nodos[id as usize].valor;
                self.cambiar(id, v);
            }
            _ => {}
        }
    }

    fn cambiar(&mut self, id: Id, v: i32) {
        let antes = self.nodos[id as usize].valor;
        self.fijar_valor(id, v);
        let ahora = self.nodos[id as usize].valor;
        if ahora != antes { self.emitir(id, TipoAccion::Cambio(ahora)); }
    }

    fn arrastrar_deslizador(&mut self, id: Id, p: Point2D) {
        let n = self.nodos[id as usize];
        if let Tipo::Deslizador { min, max } = n.tipo {
            let x0 = n.rect.x + POMO as i32 / 2;
            let largo = (n.rect.w as i32 - POMO as i32).max(1);
            let rel = (p.x - x0).clamp(0, largo);
            let v = min + ((max - min) as i64 * rel as i64 / largo as i64) as i32;
            self.cambiar(id, v);
        }
    }

    /// Pasa el foco al siguiente widget interactivo (orden del registro).
    pub fn enfocar_siguiente(&mut self) {
        let inicio = if self.foco == NINGUNO { 0 } else { self.foco as usize + 1 };
        for k in 0..self.n {
            let i = (inicio + k) % self.n;
            let n = &self.nodos[i];
            if n.tipo.es_interactivo() && n.visible() && n.habilitado() && !n.rect.is_empty() {
                self.fijar_foco(i as Id);
                return;
            }
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────────────

    /// Pinta todo el árbol (padres antes que hijos) y limpia la marca de
    /// sucio. `momento_ns` alimenta el parpadeo del cursor de los campos.
    pub fn dibujar(&mut self, s: &Surface, tema: &Theme, momento_ns: u64) {
        self.disponer();
        for i in 0..self.n {
            let id = i as Id;
            let estado = estado(id == self.presionado, id == self.hover, id == self.foco);
            let n = &mut self.nodos[i];
            if !n.visible() || n.rect.is_empty() { continue; }
            dibujar_nodo(s, tema, n, estado, momento_ns);
        }
        self.sucio = false;
    }
}

/// Recorre los hijos visibles de un nodo.
struct Hijos<'a, const N: usize> { arbol: &'a Arbol<N>, id: Id }

impl<'a, const N: usize> Iterator for Hijos<'a, N> {
    type Item = &'a Nodo;
    fn next(&mut self) -> Option<&'a Nodo> {
        while self.id != NINGUNO {
            let n = &self.arbol.nodos[self.id as usize];
            self.id = n.siguiente;
            if n.visible() { return Some(n); }
        }
        None
    }
}

/// Configurador encadenable (`ui.con(id).ancho(..).margen(..)`).
pub struct Conf<'a> { nodo: &'a mut Nodo }

impl Conf<'_> {
    pub fn ancho(self, m: Medida) -> Self { self.nodo.ancho = m; self }
    pub fn alto(self, m: Medida) -> Self { self.nodo.alto = m; self }
    /// Tamaño fijo en ambos ejes.
    pub fn tam(self, w: u16, h: u16) -> Self { self.nodo.ancho = Medida::Fija(w); self.nodo.alto = Medida::Fija(h); self }
    /// Ocupa todo el espacio disponible en ambos ejes.
    pub fn llenar(self) -> Self { self.nodo.ancho = Medida::Llenar(1); self.nodo.alto = Medida::Llenar(1); self }
    pub fn margen(self, m: u8) -> Self { self.nodo.margen = m; self }
    pub fn espacio(self, e: u8) -> Self { self.nodo.espacio = e; self }
    pub fn alinear(self, a: Alinear) -> Self { self.nodo.alinear = a; self }
    pub fn tenue(self) -> Self { self.nodo.banderas |= bandera::TENUE; self }
    /// Modo contraseña de un nodo Campo (dibuja asteriscos; el texto queda real).
    pub fn contrasena(self, on: bool) -> Self {
        if matches!(self.nodo.tipo, Tipo::Campo) {
            self.nodo.campo.poner_contrasena(on);
        }
        self
    }
    /// Modo multilínea de un nodo Campo (ENTER inserta saltos; el texto se
    /// envuelve y hace scroll vertical).
    pub fn multilinea(self, on: bool) -> Self {
        if matches!(self.nodo.tipo, Tipo::Campo) {
            self.nodo.campo.poner_multilinea(on);
        }
        self
    }
    pub fn variante(self, v: Variante) -> Self {
        if let Tipo::Boton { variante, .. } = &mut self.nodo.tipo { *variante = v; }
        self
    }
    pub fn icono(self, i: Icono) -> Self {
        if let Tipo::Boton { icono, .. } = &mut self.nodo.tipo { *icono = Some(i); }
        self
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 3. MEDIDAS Y DIBUJO DE HOJAS
// ══════════════════════════════════════════════════════════════════════════════

const ALTO_CONTROL: u32 = 34;
/// Líneas de alto por defecto de un área de texto (medida `Fija`).
pub const LINEAS_AREA: u32 = 5;
const POMO: u32 = 20;
const ICONO: u32 = 16;

fn medir_hoja(n: &Nodo) -> (u32, u32) {
    let t = n.texto.como_str();
    match n.tipo {
        Tipo::Etiqueta => (ancho_texto(t), alto_texto()),
        Tipo::Titulo => (ancho_texto_con(t, &Fuente::TITULO.negrita()), Fuente::TITULO.alto),
        Tipo::Boton { icono, .. } => {
            let wt = if t.is_empty() { 0 } else { ancho_texto_con(t, &Fuente::NEGRITA) };
            match (icono, t.is_empty()) {
                (Some(_), true) => (ALTO_CONTROL, ALTO_CONTROL),
                (Some(_), false) => (wt + ICONO + 8 + 32, ALTO_CONTROL),
                (None, _) => (wt + 32, ALTO_CONTROL),
            }
        }
        Tipo::Casilla => (20 + 8 + ancho_texto(t), 28),
        Tipo::Interruptor => (ancho_texto(t) + 12 + 44, 28),
        Tipo::Deslizador { .. } => (180, 28),
        Tipo::Progreso { .. } => (180, 8),
        // Campo multilínea: LINEAS_AREA líneas de ALTO_LINEA px (el campo de
        // una línea y el área comparten Tipo::Campo; la medida distingue).
        Tipo::Campo if n.campo.es_multilinea() => (180, ALTO_LINEA as u32 * LINEAS_AREA),
        Tipo::Campo => (180, ALTO_CONTROL),
        Tipo::Separador => (1, 1),
        Tipo::Espaciador => (0, 0),
        Tipo::Lienzo => (64, 64),
        _ => (0, 0),
    }
}

/// Estado compuesto para los estilos por capas.
const fn estado(presionado: bool, hover: bool, foco: bool) -> u8 {
    let mut e = if presionado { PRESIONADO } else if hover { HOVER } else { NORMAL };
    if foco { e |= FOCO; }
    e
}

fn anillo_foco(t: &Theme) -> Estilo {
    let p = &t.paleta;
    Estilo::vacio().con(
        Capa::Borde { grosor: 2, pintura: Pintura::Solido(mezclar(p.acento, p.fondo, 150)), lado: Lado::Fuera },
        NORMAL,
    )
}

fn relleno(c: Rgb) -> Estilo { Estilo::vacio().con(Capa::Relleno(Pintura::Solido(c)), NORMAL) }

fn dibujar_nodo(s: &Surface, t: &Theme, n: &mut Nodo, estado: u8, momento_ns: u64) {
    let p = &t.paleta;
    let r = n.rect;
    let txt = n.texto.como_str();
    let habil = n.habilitado();
    let color_texto = if !habil || n.banderas & bandera::TENUE != 0 { p.texto_tenue } else { p.texto };
    let estado = if habil { estado } else { NORMAL };
    let ht = alto_texto() as i32;
    let ty = r.y + (r.h as i32 - ht) / 2;
    match n.tipo {
        Tipo::Tarjeta => s.pintar_estilo(r, t.radio_ventana, &t.panel, NORMAL),
        Tipo::Etiqueta => dibujar_texto(s, r.x, ty, txt, color_texto),
        Tipo::Titulo => {
            let f = Fuente::TITULO.negrita();
            dibujar_texto_con(s, r.x, r.y + (r.h as i32 - f.alto as i32) / 2, txt, &f, color_texto);
        }
        Tipo::Boton { variante, icono } => {
            let (estilo, color) = match variante {
                Variante::Sugerido => (&t.boton_sugerido, p.sobre_acento),
                Variante::Destructivo => (&t.boton_destructivo, p.sobre_acento),
                _ => (&t.boton, color_texto),
            };
            if !(variante == Variante::Plano && estado == NORMAL) {
                let radio = if txt.is_empty() && r.w == r.h { r.w / 2 } else { t.corner_radius };
                s.pintar_estilo(r, radio, estilo, estado);
            }
            let wt = if txt.is_empty() { 0 } else { ancho_texto_con(txt, &Fuente::NEGRITA) as i32 };
            let (li, sep) = match icono { Some(_) => (ICONO as i32, if txt.is_empty() { 0 } else { 8 }), None => (0, 0) };
            let x0 = r.x + (r.w as i32 - (li + sep + wt)) / 2;
            if let Some(ic) = icono { ic.dibujar(s, x0, r.y + (r.h as i32 - li) / 2, ICONO, color); }
            if !txt.is_empty() { dibujar_texto_con(s, x0 + li + sep, ty, txt, &Fuente::NEGRITA, color); }
        }
        Tipo::Casilla => {
            let lado = 20u32;
            let caja = Rect::new(r.x, r.y + (r.h as i32 - lado as i32) / 2, lado, lado);
            if n.valor != 0 {
                s.pintar_estilo(caja, 5, &t.casilla_marcada, estado);
                Icono::Marca.dibujar(s, caja.x + 2, caja.y + 2, 16, p.sobre_acento);
            } else {
                s.pintar_estilo(caja, 5, &t.casilla, estado);
            }
            dibujar_texto(s, r.x + lado as i32 + 8, ty, txt, color_texto);
        }
        Tipo::Interruptor => {
            dibujar_texto(s, r.x, ty, txt, color_texto);
            let pista = Rect::new(r.x + r.w as i32 - 44, r.y + (r.h as i32 - 24) / 2, 44, 24);
            let encendido = n.valor != 0;
            let fondo = match (encendido, estado & HOVER != 0) {
                (true, false) => p.acento,
                (true, true) => p.acento_hover(),
                (false, false) => p.riel(),
                (false, true) => p.control_presionado(),
            };
            s.pintar_estilo(pista, 12, &relleno(fondo), NORMAL);
            if estado & FOCO != 0 { s.pintar_estilo(pista, 12, &anillo_foco(t), NORMAL); }
            let px = if encendido { pista.x + 44 - 22 } else { pista.x + 2 };
            s.pintar_estilo(Rect::new(px, pista.y + 2, 20, 20), 10, &t.slider_pomo, NORMAL);
        }
        Tipo::Deslizador { min, max } => {
            let riel = Rect::new(r.x + POMO as i32 / 2, r.y + r.h as i32 / 2 - 2, r.w.saturating_sub(POMO), 4);
            s.pintar_estilo(riel, 2, &t.slider_riel, NORMAL);
            let rango = (max - min).max(1) as i64;
            let px = riel.x + ((n.valor - min) as i64 * riel.w as i64 / rango) as i32;
            let hecho = Rect::new(riel.x, riel.y, (px - riel.x).max(0) as u32, 4);
            if !hecho.is_empty() { s.pintar_estilo(hecho, 2, &relleno(if habil { p.acento } else { p.texto_tenue }), NORMAL); }
            let pomo = Rect::new(px - POMO as i32 / 2, r.y + (r.h as i32 - POMO as i32) / 2, POMO, POMO);
            s.pintar_estilo(pomo, POMO / 2, &t.slider_pomo, estado);
        }
        Tipo::Progreso { max } => {
            let barra = Rect::new(r.x, r.y + (r.h as i32 - 6) / 2, r.w, 6);
            s.pintar_estilo(barra, 3, &relleno(p.riel()), NORMAL);
            let w = (n.valor.max(0) as i64 * barra.w as i64 / max.max(1) as i64) as u32;
            if w > 0 { s.pintar_estilo(Rect::new(barra.x, barra.y, w, 6), 3, &relleno(p.acento), NORMAL); }
        }
        Tipo::Separador => {
            let linea = if r.w >= r.h { Rect::new(r.x, r.y + r.h as i32 / 2, r.w, 1) } else { Rect::new(r.x + r.w as i32 / 2, r.y, 1, r.h) };
            s.fill_rect(linea, p.borde());
        }
        Tipo::Lienzo => {
            s.pintar_estilo(r, 8, &Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.vista)), NORMAL)
                .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL), NORMAL);
        }
        Tipo::Campo => {
            // La caja (brillo de foco, borde, relleno, texto,
            // selección y cursor parpadeante) la dibuja el propio campo.
            // El `texto` del nodo es el marcador (placeholder).
            n.campo.dibujar(s, p, r, momento_ns, n.texto.como_str());
        }
        Tipo::Columna | Tipo::Fila | Tipo::Grilla { .. } | Tipo::Espaciador => {}
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 4. TESTS
// ══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn ui() -> Arbol<64> {
        let mut a = Arbol::<64>::nuevo();
        a.fijar_area(Rect::new(0, 0, 400, 300));
        a
    }

    #[test]
    fn texto_fijo_dice_cuando_no_entra() {
        let largo = "ñ".repeat(40); // 80 bytes
        assert!(Texto::de(&largo).is_none(), "pasa de TEXTO_MAX: lo dice");
        let justo = "ñ".repeat(TEXTO_MAX / 2);
        assert_eq!(Texto::de(&justo).unwrap().como_str(), justo);
        // Un nodo con texto largo no se crea; el árbol sigue igual.
        let mut a = ui();
        assert_eq!(a.boton(RAIZ, &largo), NINGUNO);
        assert_ne!(a.campo(RAIZ, "espa\u{f1}a"), NINGUNO, "el campo lleva UTF-8");
        assert_eq!(a.campo(RAIZ, "es\tpa"), NINGUNO, "pero no letras de control");
        let b = a.boton(RAIZ, "corto");
        assert!(!a.fijar_texto(b, &largo));
        assert_eq!(a.texto(b), "corto");
    }

    #[test]
    fn columna_apila_y_fila_reparte() {
        let mut a = ui();
        let b1 = a.boton(RAIZ, "Uno");
        let b2 = a.boton(RAIZ, "Dos");
        let fila = a.fila(RAIZ);
        a.con(fila).ancho(Medida::Llenar(1)).espacio(0);
        let x = a.boton(fila, "A");
        a.con(x).ancho(Medida::Llenar(1));
        let y = a.boton(fila, "B");
        a.con(y).ancho(Medida::Llenar(3));
        a.disponer();
        // Margen 16 y espacio 12 de la raíz.
        assert_eq!(a.rect(b1).y, 16);
        assert_eq!(a.rect(b2).y, 16 + 34 + 12);
        // La fila ocupa 400-32 = 368 px: 1/4 y 3/4.
        assert_eq!(a.rect(x).w + a.rect(y).w, 368);
        assert_eq!(a.rect(x).w, 92);
        assert_eq!(a.rect(y).x, a.rect(x).x + 92);
    }

    #[test]
    fn espaciador_empuja_al_final() {
        let mut a = ui();
        a.espaciador(RAIZ);
        let b = a.boton(RAIZ, "Abajo");
        a.disponer();
        let r = a.rect(b);
        assert_eq!(r.y + r.h as i32, 300 - 16);
    }

    #[test]
    fn grilla_columnas_iguales() {
        let mut a = ui();
        let g = a.grilla(RAIZ, 3);
        a.con(g).ancho(Medida::Llenar(1)).alinear(Alinear::Estirar);
        let ids: [Id; 5] = core::array::from_fn(|i| a.boton(g, if i % 2 == 0 { "x" } else { "largo" }));
        a.disponer();
        let w = a.rect(ids[0]).w;
        assert!(ids.iter().all(|&i| a.rect(i).w == w));
        assert_eq!(a.rect(ids[3]).x, a.rect(ids[0]).x);
        assert!(a.rect(ids[3]).y > a.rect(ids[0]).y);
    }

    #[test]
    fn oculto_no_ocupa_lugar_ni_recibe_clic() {
        let mut a = ui();
        let b1 = a.boton(RAIZ, "Uno");
        let b2 = a.boton(RAIZ, "Dos");
        a.fijar_visible(b1, false);
        a.disponer();
        assert_eq!(a.rect(b2).y, 16);
        assert!(a.rect(b1).is_empty());
    }

    #[test]
    fn clic_emite_accion_solo_si_suelta_encima() {
        let mut a = ui();
        let b = a.boton(RAIZ, "OK");
        a.disponer();
        let c = a.rect(b).centro();
        a.procesar(&Evento::MouseClick(c));
        a.procesar(&Evento::MouseSuelto(c));
        assert_eq!(a.siguiente_accion(), Some(Accion { id: b, tipo: TipoAccion::Clic }));
        // Presiona encima y suelta afuera: nada.
        a.procesar(&Evento::MouseClick(c));
        a.procesar(&Evento::MouseSuelto(Point2D::new(399, 299)));
        assert_eq!(a.siguiente_accion(), None);
    }

    #[test]
    fn casilla_e_interruptor_cambian_valor() {
        let mut a = ui();
        let c = a.casilla(RAIZ, "Malla", false);
        let i = a.interruptor(RAIZ, "Motor", true);
        a.disponer();
        for id in [c, i] {
            let p = a.rect(id).centro();
            a.procesar(&Evento::MouseClick(p));
            a.procesar(&Evento::MouseSuelto(p));
        }
        assert_eq!(a.valor(c), 1);
        assert_eq!(a.valor(i), 0);
        assert_eq!(a.siguiente_accion(), Some(Accion { id: c, tipo: TipoAccion::Cambio(1) }));
        assert_eq!(a.siguiente_accion(), Some(Accion { id: i, tipo: TipoAccion::Cambio(0) }));
    }

    #[test]
    fn deslizador_por_arrastre_y_teclado() {
        let mut a = ui();
        let d = a.deslizador(RAIZ, 0, 100, 50);
        a.disponer();
        let r = a.rect(d);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x, r.y + 10)));
        assert_eq!(a.valor(d), 0);
        a.procesar(&Evento::MouseMove(Point2D::new(r.x + r.w as i32 + 50, r.y + 10)));
        assert_eq!(a.valor(d), 100);
        a.procesar(&Evento::MouseSuelto(Point2D::new(0, 0)));
        a.procesar(&Evento::TeclaPresionada(tecla::IZQUIERDA));
        assert_eq!(a.valor(d), 95);
    }

    #[test]
    fn tab_recorre_solo_interactivos_habilitados() {
        let mut a = ui();
        a.etiqueta(RAIZ, "hola");
        let b1 = a.boton(RAIZ, "1");
        let b2 = a.boton(RAIZ, "2");
        let b3 = a.boton(RAIZ, "3");
        a.fijar_habilitado(b2, false);
        a.disponer();
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert_eq!(a.foco(), b1);
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert_eq!(a.foco(), b3);
        a.procesar(&Evento::TeclaPresionada(tecla::ENTER));
        assert_eq!(a.siguiente_accion(), Some(Accion { id: b3, tipo: TipoAccion::Clic }));
    }

    #[test]
    fn registro_lleno_devuelve_ninguno() {
        let mut a = Arbol::<3>::nuevo();
        assert_ne!(a.boton(RAIZ, "a"), NINGUNO);
        assert_ne!(a.boton(RAIZ, "b"), NINGUNO);
        assert_eq!(a.boton(RAIZ, "c"), NINGUNO);
        // Un hijo de algo que no es contenedor tampoco entra.
        let mut b = Arbol::<8>::nuevo();
        let btn = b.boton(RAIZ, "x");
        assert_eq!(b.etiqueta(btn, "no"), NINGUNO);
    }

    #[test]
    fn cola_de_acciones_acotada() {
        let mut a = ui();
        let b = a.boton(RAIZ, "x");
        a.disponer();
        let c = a.rect(b).centro();
        for _ in 0..(ACCIONES_MAX + 5) {
            a.procesar(&Evento::MouseClick(c));
            a.procesar(&Evento::MouseSuelto(c));
        }
        assert_eq!(a.acciones_perdidas, 5);
        let mut n = 0;
        while a.siguiente_accion().is_some() { n += 1; }
        assert_eq!(n, ACCIONES_MAX);
    }

    #[test]
    fn solo_redibuja_si_cambia_algo() {
        let mut a = ui();
        let b = a.boton(RAIZ, "x");
        let mut buf = std::vec![0u32; 400 * 300];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), 400, 300, 400, 16, 8, 0) };
        a.dibujar(&s, &Theme::plano_claro(), 0);
        assert!(!a.necesita_dibujar());
        a.procesar(&Evento::MouseMove(Point2D::new(399, 299))); // fuera de todo
        assert!(!a.necesita_dibujar());
        a.procesar(&Evento::MouseMove(a.rect(b).centro()));
        assert!(a.necesita_dibujar());
    }

    // ── Campo ─────────────────────────────────────────────────────────────────

    const FONDO: u32 = 0x0011AA22;
    /// Códigos evdev de letras (ver `rustgraph_entrada_texto::caracter_de`).
    const K_H: u32 = 35;
    const K_O: u32 = 24;
    const K_L: u32 = 38;
    const K_A: u32 = 30;

    fn px(buf: &[u32], w: u32, x: i32, y: i32) -> u32 {
        buf[y as usize * w as usize + x as usize]
    }

    /// Superficie limpia para pruebas de dibujo del árbol completo.
    fn lienzo() -> (std::vec::Vec<u32>, Surface) {
        let mut buf = std::vec![FONDO; 400 * 300];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), 400, 300, 400, 16, 8, 0) };
        (buf, s)
    }

    #[test]
    fn campo_mide_alto_control_y_llena_ancho() {
        let mut a = ui();
        let c = a.campo(RAIZ, "hola");
        a.disponer();
        let r = a.rect(c);
        assert_eq!(r.h, ALTO_CONTROL);
        // Columna raíz con margen 16 por lado.
        assert_eq!(r.w, 400 - 32);
        // El texto inicial queda guardado en el estado del nodo.
        assert_eq!(a.texto_campo(c), "hola");
    }

    #[test]
    fn clic_da_foco_y_teclado_escribe() {
        let mut a = ui();
        let c = a.campo(RAIZ, "");
        a.disponer();
        let r = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        assert_eq!(a.foco(), c);
        for k in [K_H, K_O, K_L, K_A] {
            a.procesar(&Evento::TeclaPresionada(k));
            a.procesar(&Evento::TeclaLiberada(k));
        }
        assert_eq!(a.texto_campo(c), "hola");
        // El desplazamiento de scroll queda a cero si cabe todo.
        assert_eq!(a.nodo(c).map(|n| n.campo.desp_px()), Some(0));
    }

    #[test]
    fn campo_no_emite_clic_y_espacio_no_activa_otros() {
        let mut a = ui();
        let _b = a.boton(RAIZ, "B");
        let c = a.campo(RAIZ, "x");
        a.disponer();
        let r = a.rect(c);
        let p = Point2D::new(r.x + 10, r.y + 10);
        a.procesar(&Evento::MouseClick(p));
        a.procesar(&Evento::MouseSuelto(p));
        assert!(a.siguiente_accion().is_none(), "el campo no es un botón");
        // El clic deja el cursor donde cayó (aquí antes de la "x") y el
        // ESPACIO se inserta ahí; no activa el botón enfocado antes.
        assert_eq!(a.seleccion_campo(c), (0, 0));
        a.procesar(&Evento::TeclaPresionada(tecla::ESPACIO));
        assert_eq!(a.texto_campo(c), " x");
        assert!(a.siguiente_accion().is_none());
    }

    #[test]
    fn mayus_rastreada_por_el_arbol_produce_mayusculas() {
        let mut a = ui();
        let c = a.campo(RAIZ, "");
        a.disponer();
        let r = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        a.procesar(&Evento::TeclaPresionada(tecla::MAYUS_IZQ));
        a.procesar(&Evento::TeclaPresionada(K_A));
        a.procesar(&Evento::TeclaLiberada(tecla::MAYUS_IZQ));
        a.procesar(&Evento::TeclaPresionada(K_A));
        assert_eq!(a.texto_campo(c), "Aa");
    }

    #[test]
    fn tab_recorre_el_campo_y_no_escribe() {
        let mut a = ui();
        let b = a.boton(RAIZ, "B");
        let c = a.campo(RAIZ, "");
        a.disponer();
        assert_eq!(a.foco(), NINGUNO);
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert_eq!(a.foco(), b);
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert_eq!(a.foco(), c);
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert_eq!(a.foco(), b, "TAB envuelve y sale del campo");
        assert_eq!(a.texto_campo(c), "", "el TAB nunca entra al campo");
    }

    #[test]
    fn perder_foco_suelta_la_seleccion() {
        let mut a = ui();
        let b = a.boton(RAIZ, "B");
        let c = a.campo(RAIZ, "abcd");
        a.disponer();
        let r = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        // El clic posiciona el cursor (aquí en 1, tras la "a") y da el foco.
        assert_eq!(a.seleccion_campo(c), (1, 1));
        a.procesar(&Evento::TeclaPresionada(tecla::MAYUS_IZQ));
        a.procesar(&Evento::TeclaPresionada(tecla::IZQUIERDA));
        assert_eq!(a.seleccion_campo(c), (0, 1));
        // Clic en otro widget: el campo pierde el foco y la selección se
        // colapsa en el cursor (que quedó en 0).
        let rb = a.rect(b);
        a.procesar(&Evento::MouseClick(Point2D::new(rb.x + 5, rb.y + 5)));
        assert_eq!(a.foco(), b);
        assert_eq!(a.seleccion_campo(c), (0, 0));
    }

    #[test]
    fn esc_suelta_el_foco_del_campo() {
        let mut a = ui();
        let c = a.campo(RAIZ, "");
        a.disponer();
        let r = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        a.procesar(&Evento::TeclaPresionada(K_H));
        a.procesar(&Evento::TeclaPresionada(tecla::MAYUS_IZQ));
        a.procesar(&Evento::TeclaPresionada(tecla::IZQUIERDA));
        assert_eq!(a.seleccion_campo(c), (0, 1));
        a.procesar(&Evento::TeclaPresionada(tecla::ESC));
        assert_eq!(a.foco(), NINGUNO);
        assert_eq!(a.seleccion_campo(c), (0, 0));
        // ESC ya sin foco: no pasa nada.
        a.procesar(&Evento::TeclaPresionada(tecla::ESC));
        assert_eq!(a.foco(), NINGUNO);
    }

    #[test]
    fn teclas_de_edicion_llegan_al_campo() {
        let mut a = ui();
        let c = a.campo(RAIZ, "abc");
        a.disponer();
        let r = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        // El clic deja el cursor tras la "a" (en 1).
        assert_eq!(a.seleccion_campo(c), (1, 1));
        a.procesar(&Evento::TeclaPresionada(rustgraph_entrada_texto::tecla::RETROCESO));
        assert_eq!(a.texto_campo(c), "bc");
        a.procesar(&Evento::TeclaPresionada(tecla::INICIO));
        a.procesar(&Evento::TeclaPresionada(rustgraph_entrada_texto::tecla::SUPRIMIR));
        assert_eq!(a.texto_campo(c), "c");
    }

    #[test]
    fn fijar_texto_campo_marca_redibujo() {
        let mut a = ui();
        let c = a.campo(RAIZ, "uno");
        let (buf, s) = lienzo();
        a.dibujar(&s, &Theme::plano_oscuro(), 0);
        let _ = buf;
        assert!(!a.necesita_dibujar());
        assert_eq!(a.fijar_texto_campo(c, "dos"), Ok(true));
        assert!(a.necesita_dibujar());
        assert_eq!(a.texto_campo(c), "dos");
        assert_eq!(a.fijar_texto_campo(c, "dos"), Ok(false), "el mismo texto no cambia nada");
        assert_eq!(a.fijar_texto_campo(c, "d\u{7}s"), Err(NoCabe::Caracter { posicion: 1 }));
        assert_eq!(a.fijar_texto_campo(c, "d\u{f3}s"), Ok(true), "con acento sí");
        assert_eq!(a.fijar_texto_campo(NINGUNO, "x"), Ok(false), "id inválido: no es un campo");
        let b = a.boton(RAIZ, "B");
        assert_eq!(a.fijar_texto_campo(b, "x"), Ok(false), "un botón no es campo");
    }

    #[test]
    fn campo_se_dibuja_en_su_rect() {
        let mut a = ui();
        let _c = a.campo(RAIZ, "hola");
        a.disponer();
        let r = a.rect(_c);
        let (buf, s) = lienzo();
        let tema = Theme::plano_oscuro();
        a.dibujar(&s, &tema, 0);
        let p = &tema.paleta;
        let vista = ((p.vista.r as u32) << 16) | ((p.vista.g as u32) << 8) | p.vista.b as u32;
        // Interior de la caja (lejos de bordes, esquinas, texto y cursor):
        // relleno opaco = color vista exacto.
        assert_eq!(px(&buf, 400, r.x + r.w as i32 / 2, r.y + 5), vista);
        // Fuera del glow del campo (r ± 2 px) el fondo no se toca.
        assert_eq!(px(&buf, 400, r.x - 3, r.y + r.h as i32 / 2), FONDO);
    }

    #[test]
    fn foco_es_campo_dice_donde_esta_el_foco() {
        let mut a = ui();
        let _b = a.boton(RAIZ, "B");
        a.campo(RAIZ, "");
        a.disponer();
        assert!(!a.foco_es_campo(), "sin foco aún");
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert!(!a.foco_es_campo(), "el foco está en el botón");
        a.procesar(&Evento::TeclaPresionada(tecla::TAB));
        assert!(a.foco_es_campo());
        a.procesar(&Evento::TeclaPresionada(tecla::ESC));
        assert!(!a.foco_es_campo());
    }

    #[test]
    fn el_cursor_del_campo_parpadea_con_el_momento() {
        let mut a = ui();
        let c = a.campo(RAIZ, "");
        a.disponer();
        let r = a.rect(c);
        let tema = Theme::plano_oscuro();
        let p = &tema.paleta;
        let acento = ((p.acento.r as u32) << 16) | ((p.acento.g as u32) << 8) | p.acento.b as u32;
        let vista = ((p.vista.r as u32) << 16) | ((p.vista.g as u32) << 8) | p.vista.b as u32;
        // Posición del cursor: caja (inset 2) + PAD, fila media del texto.
        let xc = r.x + 2 + 10;
        let yc = r.y + 2 + (r.h as i32 - 4 - alto_texto() as i32) / 2 + alto_texto() as i32 / 2;
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        // Fase par: píxel exacto de acento (el cursor es fill_rect).
        let (buf, s) = lienzo();
        a.dibujar(&s, &tema, 0);
        assert_eq!(px(&buf, 400, xc, yc), acento, "fase par: cursor visible");
        // Fase impar: oculto (queda el relleno puro de la caja).
        let (buf2, s2) = lienzo();
        a.dibujar(&s2, &tema, PARPADEO_NS);
        assert_eq!(px(&buf2, 400, xc, yc), vista, "fase impar: cursor oculto");
    }

    #[test]
    fn el_marcador_se_ve_vacio_y_sin_foco() {
        let mut a = ui();
        let c = a.campo(RAIZ, "");
        assert!(a.marcador(c, "Escribe aquí…"));
        // El marcador vive en `Nodo::texto`; el texto real sigue vacío.
        assert_eq!(a.texto(c), "Escribe aquí…");
        assert_eq!(a.texto_campo(c), "");
        a.disponer();
        let r = a.rect(c);
        let tema = Theme::plano_oscuro();
        let p = &tema.paleta;

        // Tinta que no es relleno ni cursor (el marco de foco también es
        // acento; el barrido por columnas del interior la evita).
        let tinta_real = |v: u32| -> bool {
            let (pr, pg, pb) = ((v >> 16) as i32, ((v >> 8) & 0xFF) as i32, (v & 0xFF) as i32);
            let d = |c: Rgb| (pr - c.r as i32).abs() + (pg - c.g as i32).abs() + (pb - c.b as i32).abs();
            d(p.vista) > 24 && d(p.acento) > 24
        };
        let interior = r.inset(4);
        let yt = interior.y + (interior.h as i32 - alto_texto() as i32) / 2;
        let hay_tinta = |buf: &[u32]| -> bool {
            (yt..yt + alto_texto() as i32).any(|y| {
                (interior.x..interior.right() as i32).any(|x| tinta_real(px(buf, 400, x, y)))
            })
        };

        // Vacío y sin foco: el marcador está.
        let (buf, s) = lienzo();
        a.dibujar(&s, &tema, 0);
        assert!(hay_tinta(&buf), "el marcador se dibuja");
        // Con foco (cursor en fase impar, sin texto): nada.
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        let (buf2, s2) = lienzo();
        a.dibujar(&s2, &tema, PARPADEO_NS);
        assert!(!hay_tinta(&buf2), "con foco no hay marcador");
        // Con texto: solo el texto (tinta), el marcador se retira.
        assert_eq!(a.fijar_texto_campo(c, "hola"), Ok(true));
        a.procesar(&Evento::TeclaPresionada(tecla::ESC)); // suelta el foco
        let (buf3, s3) = lienzo();
        a.dibujar(&s3, &tema, 0);
        assert!(hay_tinta(&buf3), "el texto se dibuja");
        assert_eq!(a.texto_campo(c), "hola");
    }

    #[test]
    fn marcador_en_otro_nodo_no_toca_la_etiqueta() {
        let mut a = ui();
        let e = a.etiqueta(RAIZ, "Panel de control");
        assert!(!a.marcador(e, "otra cosa"));
        assert_eq!(a.texto(e), "Panel de control", "marcador ignora no-campos");
        // fijar_texto en un campo escribe el texto real, no el marcador.
        let c = a.campo(RAIZ, "");
        assert!(a.marcador(c, "Escribe aquí…"));
        assert!(a.fijar_texto(c, "nuevo"));
        assert_eq!(a.texto_campo(c), "nuevo");
        assert_eq!(a.texto(c), "Escribe aquí…");
    }

    #[test]
    fn campo_contrasena_dibuja_asteriscos_y_guarda_texto() {
        let mut a = ui();
        let c = a.campo_contrasena(RAIZ, "secreto");
        assert!(a.campo_es_contrasena(c));
        a.disponer();
        let r = a.rect(c);
        let (buf, s) = lienzo();
        let tema = Theme::plano_oscuro();
        a.dibujar(&s, &tema, 0);
        let p = &tema.paleta;

        // Tinta: píxel del interior que ya no es el relleno puro (umbral
        // manhattan 24, como en los tests de `entrada_texto`).
        let es_tinta = |v: u32| -> bool {
            let (pr, pg, pb) = ((v >> 16) as i32, ((v >> 8) & 0xFF) as i32, (v & 0xFF) as i32);
            (pr - p.vista.r as i32).abs()
                + (pg - p.vista.g as i32).abs()
                + (pb - p.vista.b as i32).abs()
                > 24
        };
        // Extensiones de columnas con tinta en la franja del texto, dentro
        // del interior de la caja (sin el anillo de borde ni las esquinas
        // anti-aliaseadas).
        let interior = r.inset(4);
        let yt = interior.y + (interior.h as i32 - alto_texto() as i32) / 2;
        let mut ext: Option<(i32, i32)> = None;
        for y in yt..yt + alto_texto() as i32 {
            for x in interior.x..interior.right() as i32 {
                if es_tinta(px(&buf, 400, x, y)) {
                    ext = Some((ext.map(|e| e.0.min(x)).unwrap_or(x), ext.map(|e| e.1.max(x)).unwrap_or(x)));
                }
            }
        }
        let (x0, x1) = ext.expect("en modo contraseña hay asteriscos con tinta");
        let paso = ancho_texto("*") as i32;
        let x_asteriscos = interior.x + 8; // caja (inset 2) + PAD 10 → interior + 8
        assert_eq!(x0, x_asteriscos);
        // Solo se dibujan los asteriscos: la extensión no pasa de 7 pasos
        // (el texto real "secreto" es más largo y no se pinta).
        assert!(x1 <= x_asteriscos + paso * 7 + 2, "x1={x1}");
        assert_eq!(a.texto_campo(c), "secreto");
    }

    // ── Área de texto (campo multilínea) ─────────────────────────────────────

    #[test]
    fn area_mide_cinco_lineas_y_guarda_saltos() {
        let mut a = ui();
        let ar = a.area(RAIZ, "primera\nsegunda");
        a.disponer();
        let r = a.rect(ar);
        assert_eq!(r.h, ALTO_LINEA as u32 * LINEAS_AREA);
        assert_eq!(a.texto_campo(ar), "primera\nsegunda");
        // El marcador vive en Nodo::texto igual que en el campo de una línea.
        assert!(a.marcador(ar, "Escribe aquí…"));
        assert_eq!(a.texto_campo(ar), "primera\nsegunda");
        // El campo de una línea no cambia su alto.
        let c = a.campo(RAIZ, "");
        a.disponer();
        assert_eq!(a.rect(c).h, ALTO_CONTROL);
    }

    #[test]
    fn area_recibe_enter_y_envuelve() {
        let mut a = ui();
        let ar = a.area(RAIZ, "");
        a.disponer();
        let r = a.rect(ar);
        a.procesar(&Evento::MouseClick(Point2D::new(r.x + 20, r.y + 10)));
        assert_eq!(a.foco(), ar);
        for k in [K_H, K_O, K_L, K_A] {
            a.procesar(&Evento::TeclaPresionada(k));
            a.procesar(&Evento::TeclaLiberada(k));
        }
        a.procesar(&Evento::TeclaPresionada(tecla::ENTER));
        for k in [K_H, K_O, K_L, K_A] {
            a.procesar(&Evento::TeclaPresionada(k));
            a.procesar(&Evento::TeclaLiberada(k));
        }
        assert_eq!(a.texto_campo(ar), "hola\nhola");
        // El campo de una línea no inserta saltos (el ENTER queda para el árbol).
        let c = a.campo(RAIZ, "x");
        a.disponer();
        let rc = a.rect(c);
        a.procesar(&Evento::MouseClick(Point2D::new(rc.x + 20, rc.y + 10)));
        a.procesar(&Evento::TeclaPresionada(tecla::ENTER));
        assert_eq!(a.texto_campo(c), "x");
    }

    #[test]
    fn area_dibuja_dos_lineas() {
        let mut a = ui();
        let ar = a.area(RAIZ, "hola\nmundo");
        a.disponer();
        let r = a.rect(ar);
        let tema = Theme::plano_oscuro();
        let p = &tema.paleta;
        let tinta = |v: u32| -> bool {
            let (pr, pg, pb) = ((v >> 16) as i32, ((v >> 8) & 0xFF) as i32, (v & 0xFF) as i32);
            (pr - p.vista.r as i32).abs()
                + (pg - p.vista.g as i32).abs()
                + (pb - p.vista.b as i32).abs()
                > 24
        };
        let interior = r.inset(4);
        let caja = r.inset(2);
        let x0 = caja.x + 10; // PAD
        let y0 = caja.y + 6;
        let alto_t = alto_texto() as i32;
        let (buf, s) = lienzo();
        a.dibujar(&s, &tema, 0);
        let linea = |k: i32| -> Option<(i32, i32)> {
            let mut ext: Option<(i32, i32)> = None;
            for y in y0 + k * ALTO_LINEA..y0 + k * ALTO_LINEA + alto_t {
                for x in interior.x..interior.right() as i32 {
                    if tinta(px(&buf, 400, x, y)) {
                        ext = Some((ext.map(|e| e.0.min(x)).unwrap_or(x), ext.map(|e| e.1.max(x)).unwrap_or(x)));
                    }
                }
            }
            ext
        };
        let (x1, _) = linea(0).expect("la línea 1 está dibujada");
        let (x2, _) = linea(1).expect("la línea 2 está dibujada");
        assert_eq!(x1, x0);
        assert_eq!(x2, x0);
        // El interlineado queda limpio (2 px entre glifos).
        assert!(
            (y0 + alto_t..y0 + ALTO_LINEA).all(|y| {
                (interior.x..interior.right() as i32).all(|x| !tinta(px(&buf, 400, x, y)))
            }),
            "el interlineado no tiene tinta"
        );
    }
}
