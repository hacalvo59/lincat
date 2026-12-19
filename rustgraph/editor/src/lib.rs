//! rustgraph-editor: editor de texto multilínea (pensado para G-code, sirve para cualquier texto).
//!
//! - El texto vive en un almacén que da la aplicación (`&mut [u8]`, puede ser
//!   de varios MB reservado con `mmap`): la librería no reserva memoria.
//! - UTF-8: el cursor siempre queda en un límite de carácter.
//! - Fuente monoespaciada, números de línea, resaltado de sintaxis G-code,
//!   línea en ejecución resaltada (para la simulación) y centrada sola.
//! - Teclado (con distribución), ratón (clic, arrastre, rueda), selección,
//!   copiar/cortar/pegar (portapapeles interno), deshacer/rehacer.
//! - Buscar y reemplazar: distinguir mayúsculas, palabra entera, hacia atrás; reemplazar,
//!   reemplazar todo (un solo deshacer) y contar; las coincidencias visibles, resaltadas.
//! - Ayudas (`ayudas.rs`): sangría automática, Tab/Mayús+Tab en bloque, el par de cada
//!   paréntesis (resaltado, Ctrl+M salta), mover líneas (Alt+↑/↓), mayúsculas/minúsculas
//!   (Ctrl+Mayús+U / Ctrl+U); las guías de sangría y el margen derecho al dibujar.
//! - Marcas en el margen (`marcas.rs`): marcadores (Ctrl+F2 pone/saca, F2 va a la siguiente),
//!   errores y avisos que pone la app; siguen a su línea al editar, deshacer y rehacer.
//! - Minimapa (`minimapa.rs`): el texto en chico a la derecha; un clic lleva la vista ahí.
//! - Líneas y cursor se siguen de forma incremental: el costo de editar y de
//!   dibujar no depende del tamaño del archivo (salvo saltos lejanos).
#![no_std]

use rustgraph_teclado::{codigo, Teclado};
use rustgraph_aspecto::{mezclar, EsquemaCodigo, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{dibujar_texto_con, x_columna, Fuente};

mod arrastrar;
mod ayuda;
mod ayudas;
mod completar;
mod transformar;
mod modal;
mod etiquetas;
mod fragmentos;
mod imprimir;
pub mod lenguaje;
mod marcas;
mod minimapa;
mod navegar;
mod plegar;

pub use ayuda::{MAX_AYUDA, REPOSO_NS};
use ayuda::Ayuda;
pub use completar::{FuenteCompletar, OrigenSugerencia, LIMITE_PALABRAS, MAX_EXPLICACION, MAX_SUGERENCIAS};
use completar::Completar;
pub use fragmentos::{MAX_FRAGMENTO, MAX_HUECOS};
use fragmentos::Huecos;
pub use imprimir::{ErrorPdf, COLS_RENGLON, MAX_PAGINAS, RENGLONES_PAGINA};

pub use etiquetas::{Etiqueta, TipoEtiqueta, MAX_ETIQUETAS};
use etiquetas::Etiquetas;
pub use lenguaje::{Clase, Estado, Fragmento, Lenguaje};
pub use marcas::{Marca, TipoMarca, MAX_MARCAS};
pub use transformar::{EstiloNombre, MAX_LINEAS_BLOQUE};
pub use navegar::DOBLE_CLIC_NS;
pub use plegar::MAX_PLIEGUES;
use plegar::Pliegues;
use arrastrar::Arrastre;
pub use modal::{ModoModal, MAX_ORDEN};
use modal::Modal;
use navegar::{Ampliar, Bloque, Clic};
use marcas::Marcas;

/// Alto de cada línea en píxeles.
pub const ALTO_LINEA: i32 = 20;
/// Margen interior.
const MARGEN: i32 = 6;
/// Ancho de la barra de desplazamiento.
const BARRA: i32 = 8;
/// Ancho de la columna de las marcas, a la izquierda de los números.
const COL_MARCAS: i32 = 10;
/// Ancho de la columna de los triángulos de plegar, a la derecha de los números.
const COL_PLIEGUE: i32 = 12;
/// Columnas que ocupa un tabulador.
const COLS_TAB: u32 = 4;
/// Cada cuántas líneas se guarda el estado del lector (comentarios o cadenas abiertas).
const PASO_ESTADOS: u32 = 256;
/// Cuántos estados se guardan (hasta la línea `PASO_ESTADOS × MAX_ESTADOS`; más allá se lee
/// desde el último).
const MAX_ESTADOS: usize = 4096;
const OPS_HISTORIA: usize = 256;
const BYTES_HISTORIA: usize = 32 * 1024;
const BYTES_PORTAPAPELES: usize = 16 * 1024;
/// Lo que el editor toma de la memoria que le dan, además del texto: los bytes de la historia
/// (deshacer) y los del portapapeles propio.
pub const MEMORIA_FIJA: usize = BYTES_HISTORIA + BYTES_PORTAPAPELES;

/// Bytes que hay que darle a [`Editor::nuevo`] para un texto de hasta `texto` bytes.
pub const fn bytes_memoria(texto: usize) -> usize {
    texto + MEMORIA_FIJA
}

/// La memoria que se le dio al editor no alcanza (menos de [`MEMORIA_FIJA`] más un byte de texto).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SinMemoria {
    pub dada: usize,
}

impl SinMemoria {
    pub const fn mensaje(&self) -> &'static str {
        "la memoria del editor no alcanza: pedirla con editor::bytes_memoria(bytes del texto)"
    }
}
/// Lo más largo que se busca (bytes): la búsqueda se guarda para resaltar sus coincidencias.
pub const MAX_PATRON: usize = 128;
/// Período de parpadeo del cursor.
const PARPADEO_NS: u64 = 530_000_000;

#[derive(Copy, Clone, Debug)]
struct Op {
    insertar: bool,
    pos: usize,
    /// Inicio de sus bytes en `hist_datos`.
    ini: usize,
    largo: usize,
    grupo: u32,
    /// Par borrar + insertar del mismo largo y en el mismo lugar (mover líneas, mayúsculas):
    /// se deshace y se rehace copiando los bytes, sin mover el resto del texto.
    en_lugar: bool,
    /// En un par `en_lugar` que movió líneas: cuántas líneas tenía la primera parte (0 = no
    /// movió líneas). Con eso las marcas vuelven a su línea al deshacer.
    giro: u32,
}

/// Una operación vacía (para llenar la historia).
const OP_VACIA: Op = Op { insertar: false, pos: 0, ini: 0, largo: 0, grupo: 0, en_lugar: false, giro: 0 };

/// Cómo se busca.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct OpcionesBusqueda {
    /// Distinguir mayúsculas de minúsculas (en letras ASCII; las demás se comparan tal cual).
    pub mayusculas: bool,
    /// Solo palabras enteras: ni antes ni después una letra, un dígito o `_`.
    pub palabra: bool,
    /// Hacia atrás, desde el principio de la selección.
    pub atras: bool,
}

/// ¿Está `patron` en la posición `i` de `texto`, con las opciones `op`? (Lo mismo que usa el
/// editor al buscar; sirve para buscar en otros textos igual.) Si `previo` es `Some(b)`, para la
/// palabra entera se toma `b` como el byte de antes de `i`.
pub fn coincide(texto: &[u8], i: usize, patron: &[u8], op: OpcionesBusqueda, previo: Option<u8>) -> bool {
    let m = patron.len();
    if m == 0 || i + m > texto.len() {
        return false;
    }
    let t = &texto[i..i + m];
    let iguales = if op.mayusculas { t == patron } else { t.iter().zip(patron).all(|(a, b)| a.eq_ignore_ascii_case(b)) };
    if !iguales {
        return false;
    }
    if op.palabra {
        let antes = match previo {
            Some(b) => de_palabra(b),
            None => i > 0 && de_palabra(texto[i - 1]),
        };
        let despues = i + m < texto.len() && de_palabra(texto[i + m]);
        return !antes && !despues;
    }
    true
}

/// Lo que hizo un «reemplazar todo».
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Reemplazos {
    /// Cuántas coincidencias se reemplazaron.
    pub cuantos: usize,
    /// Se puede deshacer con un solo paso. Si no entraban todas en la historia, se hicieron
    /// igual, la historia se vació y esto queda en `false` (lo avisa, no se calla).
    pub deshacible: bool,
    /// Alguna no entró en el almacén: se reemplazaron las anteriores y se paró ahí.
    pub sin_lugar: bool,
}

/// ¿Es un byte de palabra? (letra, dígito, `_`; los bytes de caracteres no ASCII, también).
const fn de_palabra(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// Error al cargar texto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorEditor {
    /// El texto no entra en el almacén.
    NoEntra { necesario: usize, capacidad: usize },
}

/// Editor de texto sobre un almacén externo.
pub struct Editor<'a> {
    buf: &'a mut [u8],
    n: usize,
    cur: usize,
    anc: usize,
    /// Línea del cursor (0 = primera).
    cur_linea: u32,
    total_lineas: u32,
    /// Columna (celdas) que se intenta mantener al subir/bajar.
    col_deseada: Option<u32>,
    primera: u32,
    primera_off: usize,
    desp_x: i32,
    resaltada: Option<u32>,
    /// Centrar la línea resaltada en el próximo dibujo (cuando se sepa el área).
    centrar_pendiente: bool,
    /// Traer el cursor a la vista en el próximo dibujo (se movió antes de conocer el área).
    ajuste_pendiente: bool,
    modificado: bool,
    version: u64,
    foco: bool,
    arrastrando: bool,
    /// Última posición del puntero (para la rueda).
    raton: Point2D,
    /// Área del último dibujo (para el ratón y el paginado).
    area: Rect,
    /// Solo lectura (p. ej. mientras se simula).
    pub solo_lectura: bool,
    /// El lenguaje (sus colores, ayudas y fragmentos). Se cambia con `poner_lenguaje`.
    lenguaje: &'static Lenguaje,
    /// El estado del lector al comienzo de las líneas 0, `PASO_ESTADOS`, 2 × `PASO_ESTADOS`…
    /// (solo los primeros `n_estados` valen).
    estados: [Estado; MAX_ESTADOS],
    n_estados: usize,
    /// Las marcas en el texto (subrayados, resaltados).
    etiquetas: Etiquetas,
    pub teclado: Teclado,
    pub fuente: Fuente,
    hist: [Op; OPS_HISTORIA],
    n_hist: usize,
    /// Operaciones aplicadas (el resto, hasta `n_hist`, se pueden rehacer).
    pos_hist: usize,
    /// Los bytes de la historia (de la memoria que da quien llama).
    hist_datos: &'a mut [u8],
    grupo: u32,
    /// El portapapeles propio (de la memoria que da quien llama).
    porta: &'a mut [u8],
    n_porta: usize,
    /// El portapapeles compartido con los otros widgets y las otras apps (lo da la app). Sin él,
    /// el editor usa solo el suyo.
    pub compartido: Option<&'a rustgraph_portapapeles::Portapapeles>,
    /// El último problema con el compartido (`NO_ENTRA`: lo copiado no entra en el del editor).
    pub error_portapapeles: Option<rustgraph_portapapeles::Errno>,
    /// La búsqueda actual (para resaltar sus coincidencias); vacía, ninguna.
    busqueda: [u8; MAX_PATRON],
    n_busqueda: usize,
    op_busqueda: OpcionesBusqueda,
    /// Las marcas del margen (marcadores, errores, avisos); siguen a su línea al editar.
    marcas: Marcas,
    /// Columna del margen derecho (una raya vertical); `None`, sin raya.
    pub margen_derecho: Option<u32>,
    /// Enter copia la sangría de la línea.
    pub sangria_auto: bool,
    /// Tab pone espacios (hasta la próxima parada) en vez de un tabulador.
    pub sangria_con_espacios: bool,
    /// Columnas de cada nivel de sangría (1 a 16; el tabulador siempre ocupa 4).
    pub ancho_sangria: u8,
    /// Rayas verticales en cada nivel de sangría.
    pub guias_sangria: bool,
    /// Resalta el paréntesis que hace par con el del cursor.
    pub resaltar_pares: bool,
    /// La columna con el texto en chico, a la derecha.
    pub minimapa: bool,
    /// Arrastrando sobre el minimapa.
    arrastre_mini: bool,
    /// La lista de completar.
    completar: Completar,
    /// La lista de completar se abre sola al escribir dos letras.
    pub completar_auto: bool,
    /// Palabras que la app suma a la lista de completar (nombres de su dominio).
    pub palabras_app: &'static [&'static str],
    /// Los huecos del fragmento en curso.
    huecos: Huecos,
    /// Tab justo después del atajo de un fragmento lo expande.
    pub fragmentos_con_tab: bool,
    /// La ayuda al pasar el mouse.
    ayuda: Ayuda,
    /// Escribir `(`, `[`, `{` o una comilla pone también su cierre (o rodea la selección).
    pub cerrar_pares: bool,
    /// El último clic (doble y triple clic).
    clic: Clic,
    /// La selección en bloque.
    bloque: Bloque,
    /// Las selecciones de antes de ampliar.
    ampliar: Ampliar,
    /// Los bloques plegados.
    pliegues: Pliegues,
    /// El arrastre de texto (llevar la selección con el ratón).
    arrastre: Arrastre,
    /// El modo modal encendido.
    pub modal: bool,
    estado_modal: Modal,
    /// En el visual de modal: dónde está el cursor (la selección termina después).
    vista_visual: Option<usize>,
}

fn cuenta_saltos(b: &[u8]) -> u32 {
    b.iter().filter(|&&c| c == b'\n').count() as u32
}

const fn es_continuacion(b: u8) -> bool {
    b & 0xC0 == 0x80
}

impl<'a> Editor<'a> {
    /// Un editor vacío sobre `memoria`, que da quien llama: [`bytes_memoria`] de los bytes del
    /// texto (el texto usa lo que sobra de [`MEMORIA_FIJA`]). Si no alcanza, lo dice.
    pub fn nuevo(memoria: &'a mut [u8]) -> Result<Self, SinMemoria> {
        let dada = memoria.len();
        if dada <= MEMORIA_FIJA {
            return Err(SinMemoria { dada });
        }
        let (almacen, fija) = memoria.split_at_mut(dada - MEMORIA_FIJA);
        let (hist_datos, porta) = fija.split_at_mut(BYTES_HISTORIA);
        Ok(Self {
            buf: almacen,
            n: 0,
            cur: 0,
            anc: 0,
            cur_linea: 0,
            total_lineas: 1,
            col_deseada: None,
            primera: 0,
            primera_off: 0,
            desp_x: 0,
            resaltada: None,
            centrar_pendiente: false,
            ajuste_pendiente: false,
            modificado: false,
            version: 0,
            foco: false,
            arrastrando: false,
            raton: Point2D::new(i32::MIN, i32::MIN),
            area: Rect::new(0, 0, 0, 0),
            solo_lectura: false,
            lenguaje: &lenguaje::GCODE,
            estados: [Estado::Normal; MAX_ESTADOS],
            n_estados: 1,
            etiquetas: Etiquetas::nuevas(),
            teclado: Teclado::default(),
            fuente: Fuente::MONO,
            hist: [OP_VACIA; OPS_HISTORIA],
            n_hist: 0,
            pos_hist: 0,
            hist_datos,
            grupo: 0,
            porta,
            n_porta: 0,
            compartido: None,
            error_portapapeles: None,
            busqueda: [0; MAX_PATRON],
            n_busqueda: 0,
            op_busqueda: OpcionesBusqueda { mayusculas: true, palabra: false, atras: false },
            marcas: Marcas::nuevas(),
            margen_derecho: None,
            sangria_auto: true,
            sangria_con_espacios: false,
            ancho_sangria: 4,
            guias_sangria: true,
            resaltar_pares: true,
            minimapa: false,
            arrastre_mini: false,
            completar: Completar::nuevo(),
            completar_auto: false,
            palabras_app: &[],
            huecos: Huecos::nuevos(),
            fragmentos_con_tab: true,
            ayuda: Ayuda::nueva(),
            cerrar_pares: false,
            clic: Clic { pos: 0, momento: 0, veces: 0 },
            bloque: Bloque { activo: false, ancla: (0, 0), punta: (0, 0) },
            ampliar: Ampliar::nuevo(),
            pliegues: Pliegues::nuevos(),
            arrastre: Arrastre::Nada,
            modal: false,
            estado_modal: Modal::nuevo(),
            vista_visual: None,
        })
    }

    // ── Contenido ────────────────────────────────────────────────────

    /// Reemplaza todo el texto (al abrir un archivo). Borra la historia.
    pub fn cargar(&mut self, datos: &[u8]) -> Result<(), ErrorEditor> {
        if datos.len() > self.buf.len() {
            return Err(ErrorEditor::NoEntra { necesario: datos.len(), capacidad: self.buf.len() });
        }
        self.buf[..datos.len()].copy_from_slice(datos);
        self.n = datos.len();
        self.cur = 0;
        self.anc = 0;
        self.cur_linea = 0;
        self.total_lineas = cuenta_saltos(datos) + 1;
        self.primera = 0;
        self.primera_off = 0;
        self.desp_x = 0;
        self.col_deseada = None;
        self.resaltada = None;
        self.modificado = false;
        self.n_hist = 0;
        self.pos_hist = 0;
        self.marcas.limpiar(None);
        self.etiquetas.limpiar(None);
        self.pliegues = Pliegues::nuevos();
        self.n_estados = 1;
        self.version += 1;
        Ok(())
    }

    /// Carga llenando el almacén directamente (p. ej. leyendo un archivo), sin
    /// buffer intermedio. `llenar` devuelve cuántos bytes escribió. Si falla,
    /// el editor queda vacío.
    pub fn cargar_desde<E>(&mut self, llenar: impl FnOnce(&mut [u8]) -> Result<usize, E>) -> Result<(), E> {
        let r = llenar(self.buf);
        let n = match r {
            Ok(n) => n.min(self.buf.len()),
            Err(_) => 0,
        };
        self.n = n;
        self.total_lineas = cuenta_saltos(&self.buf[..n]) + 1;
        self.cur = 0;
        self.anc = 0;
        self.cur_linea = 0;
        self.primera = 0;
        self.primera_off = 0;
        self.desp_x = 0;
        self.col_deseada = None;
        self.resaltada = None;
        self.modificado = false;
        self.n_hist = 0;
        self.pos_hist = 0;
        self.marcas.limpiar(None);
        self.etiquetas.limpiar(None);
        self.pliegues = Pliegues::nuevos();
        self.n_estados = 1;
        self.version += 1;
        r.map(|_| ())
    }

    pub fn texto(&self) -> &[u8] {
        &self.buf[..self.n]
    }

    pub const fn capacidad(&self) -> usize {
        self.buf.len()
    }

    /// ¿Hay cambios sin guardar?
    pub const fn modificado(&self) -> bool {
        self.modificado
    }

    /// Llamar después de guardar.
    pub fn marcar_guardado(&mut self) {
        self.modificado = false;
    }

    /// Marca el texto como no guardado (p. ej. un programa recién generado).
    pub fn marcar_modificado(&mut self) {
        self.modificado = true;
    }

    /// Cambia con cada modificación del texto (para reinterpretar el G-code).
    pub const fn version(&self) -> u64 {
        self.version
    }

    pub const fn total_lineas(&self) -> u32 {
        self.total_lineas
    }

    /// Línea del cursor (1 = primera, como en el G-code).
    pub const fn linea_cursor(&self) -> u32 {
        self.cur_linea + 1
    }

    /// Columna del cursor (1 = primera).
    pub fn columna_cursor(&self) -> u32 {
        self.columna_de(self.cur) + 1
    }

    pub const fn tiene_foco(&self) -> bool {
        self.foco
    }

    pub fn poner_foco(&mut self, si: bool) {
        self.foco = si;
        if !si {
            self.arrastrando = false;
        }
    }

    /// Rango seleccionado (bytes), vacío si no hay selección.
    pub fn seleccion(&self) -> (usize, usize) {
        (self.cur.min(self.anc), self.cur.max(self.anc))
    }

    pub fn texto_seleccionado(&self) -> &[u8] {
        let (a, b) = self.seleccion();
        &self.buf[a..b]
    }

    /// Resalta la línea en ejecución (1 = primera) y la trae a la vista.
    pub fn resaltar_linea(&mut self, linea: Option<u32>) {
        if linea == self.resaltada {
            return;
        }
        self.resaltada = linea;
        if self.area.h == 0 {
            // Todavía no se sabe cuántas líneas entran: se centra al dibujar.
            self.centrar_pendiente = linea.is_some();
            return;
        }
        self.traer_resaltada();
    }

    /// Si la línea resaltada no se ve, la centra.
    fn traer_resaltada(&mut self) {
        self.centrar_pendiente = false;
        if let Some(l) = self.resaltada {
            let l0 = l.saturating_sub(1).min(self.total_lineas - 1);
            let vis = self.lineas_visibles();
            self.mostrar_linea(l0);
            if l0 < self.primera || self.filas_entre(self.primera, l0) >= vis {
                let p = self.mover_filas(l0, -((vis / 2) as i64));
                self.primera_off = self.offset_de_linea(p);
                self.primera = p;
            }
        }
    }

    pub const fn linea_resaltada(&self) -> Option<u32> {
        self.resaltada
    }

    // ── Lenguaje ─────────────────────────────────────────────────────

    /// Cambia el lenguaje (los colores, las ayudas y los fragmentos).
    pub fn poner_lenguaje(&mut self, l: &'static Lenguaje) {
        self.lenguaje = l;
        self.n_estados = 1;
    }

    pub const fn lenguaje(&self) -> &'static Lenguaje {
        self.lenguaje
    }

    /// Algo cambió en la línea `linea`: los estados guardados de después ya no valen.
    fn estados_desde(&mut self, linea: u32) {
        self.n_estados = self.n_estados.min((linea / PASO_ESTADOS) as usize + 1);
    }

    /// El estado del lector al comienzo de la línea `l` (que empieza en `off`): se lee desde el
    /// último estado guardado antes, y se guardan los que se pasan.
    fn estado_en_linea(&mut self, l: u32) -> Estado {
        if !self.lenguaje.cruza_lineas() {
            return Estado::Normal;
        }
        let k = ((l / PASO_ESTADOS) as usize).min(self.n_estados - 1);
        let mut e = self.estados[k];
        let mut linea = k as u32 * PASO_ESTADOS;
        let mut off = self.offset_de_linea(linea);
        while linea < l {
            let fin = self.fin_linea(off);
            e = self.lenguaje.leer_linea(&self.buf[off..fin], e, |_, _, _| {});
            linea += 1;
            off = fin + 1;
            if linea % PASO_ESTADOS == 0 && (linea / PASO_ESTADOS) as usize == self.n_estados && self.n_estados < MAX_ESTADOS {
                self.estados[self.n_estados] = e;
                self.n_estados += 1;
            }
        }
        e
    }

    // ── Líneas y columnas ────────────────────────────────────────────

    fn inicio_linea(&self, pos: usize) -> usize {
        self.buf[..pos].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1)
    }

    fn fin_linea(&self, pos: usize) -> usize {
        self.buf[pos..self.n].iter().position(|&c| c == b'\n').map_or(self.n, |i| pos + i)
    }

    fn anterior(&self, mut pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        pos -= 1;
        while pos > 0 && es_continuacion(self.buf[pos]) {
            pos -= 1;
        }
        pos
    }

    fn siguiente(&self, mut pos: usize) -> usize {
        if pos >= self.n {
            return self.n;
        }
        pos += 1;
        while pos < self.n && es_continuacion(self.buf[pos]) {
            pos += 1;
        }
        pos
    }

    /// Celdas desde el inicio de la línea hasta `pos` (tab = próximo múltiplo de 4).
    fn columna_de(&self, pos: usize) -> u32 {
        let mut col = 0;
        for &c in &self.buf[self.inicio_linea(pos)..pos] {
            if c == b'\t' {
                col = (col / COLS_TAB + 1) * COLS_TAB;
            } else if !es_continuacion(c) {
                col += 1;
            }
        }
        col
    }

    /// Posición en la línea que empieza en `ini` más cercana a la columna `col`.
    fn pos_de_columna(&self, ini: usize, col: u32) -> usize {
        let fin = self.fin_linea(ini);
        let mut c = 0;
        let mut p = ini;
        while p < fin {
            let sig = self.siguiente(p);
            let ancho = if self.buf[p] == b'\t' { (c / COLS_TAB + 1) * COLS_TAB - c } else { 1 };
            if c + ancho > col {
                // Más cerca del inicio o del final de este carácter.
                return if col - c <= ancho / 2 { p } else { sig };
            }
            c += ancho;
            p = sig;
        }
        fin
    }

    /// Offset del inicio de la línea `l0` (0 = primera), partiendo del ancla
    /// conocida más cercana (inicio, cursor o primera visible).
    fn offset_de_linea(&self, l0: u32) -> usize {
        let l0 = l0.min(self.total_lineas - 1);
        let anclas = [(0u32, 0usize), (self.cur_linea, self.inicio_linea(self.cur)), (self.primera, self.primera_off)];
        let (mut l, mut off) = anclas.into_iter().min_by_key(|(l, _)| l.abs_diff(l0)).unwrap_or((0, 0));
        while l < l0 {
            off = self.fin_linea(off) + 1;
            l += 1;
        }
        while l > l0 {
            off = self.inicio_linea(off - 1);
            l -= 1;
        }
        off
    }

    /// Mueve el cursor a `pos` (texto sin cambios entre medio), siguiendo la línea.
    fn mover_cursor(&mut self, pos: usize) {
        let pos = pos.min(self.n);
        if pos > self.cur {
            self.cur_linea += cuenta_saltos(&self.buf[self.cur..pos]);
        } else {
            self.cur_linea -= cuenta_saltos(&self.buf[pos..self.cur]);
        }
        self.cur = pos;
    }

    /// Lleva el cursor a `pos`; con `extender` conserva el ancla (selección).
    pub fn ir_a(&mut self, pos: usize, extender: bool) {
        let mut pos = pos.min(self.n);
        while pos < self.n && es_continuacion(self.buf[pos]) {
            pos += 1;
        }
        self.mover_cursor(pos);
        if !extender {
            self.anc = self.cur;
        }
        self.ajustar_vista();
    }

    /// Lleva el cursor al inicio de la línea `linea` (1 = primera).
    pub fn ir_a_linea(&mut self, linea: u32) {
        let off = self.offset_de_linea(linea.saturating_sub(1));
        self.col_deseada = None;
        self.ir_a(off, false);
    }

    // ── Edición con historia ─────────────────────────────────────────

    /// Las marcas siguen a sus líneas: se insertan `saltos` saltos en `pos`, que es donde está
    /// el cursor (todas las ediciones lo llevan ahí antes).
    fn marcas_al_insertar(&mut self, pos: usize, saltos: u32) {
        debug_assert_eq!(self.cur, pos);
        if saltos > 0 {
            let al_inicio = pos == 0 || self.buf[pos - 1] == b'\n';
            self.marcas.insertadas(self.cur_linea, saltos, al_inicio);
        }
    }

    /// Lo que sigue al texto (marcas, etiquetas, huecos, estados) antes de insertar `largo`
    /// bytes con `saltos` saltos en `pos`.
    fn al_insertar(&mut self, pos: usize, largo: usize, saltos: u32) {
        self.pliegues.insertadas(self.cur_linea, saltos);
        self.marcas_al_insertar(pos, saltos);
        self.etiquetas.insertados(pos, largo);
        self.huecos.insertados(pos, largo);
        self.estados_desde(self.cur_linea);
    }

    fn crudo_insertar(&mut self, pos: usize, b: &[u8]) -> bool {
        if self.n + b.len() > self.buf.len() {
            return false;
        }
        let saltos = cuenta_saltos(b);
        self.al_insertar(pos, b.len(), saltos);
        self.buf.copy_within(pos..self.n, pos + b.len());
        self.buf[pos..pos + b.len()].copy_from_slice(b);
        self.n += b.len();
        self.total_lineas += saltos;
        true
    }

    /// **La cola:** la parte libre al final del almacén, donde se arma un texto nuevo antes de
    /// ponerlo (sin memoria aparte). Cuántos bytes hay para armar un reemplazo de [a, b): lo
    /// nuevo tiene que entrar dos veces (armado en la cola y ya puesto).
    pub(crate) fn lugar_en_cola(&self, a: usize, b: usize) -> usize {
        (self.buf.len() - (self.n - (b - a))) / 2
    }

    /// Inserta en `a`, con historia y en el grupo actual, los `m` bytes de la cola. Deja el
    /// cursor al final. Quien llama comprobó que entran (`n + 2m <= capacidad`).
    pub(crate) fn insertar_desde_cola(&mut self, a: usize, m: usize) {
        let cap = self.buf.len();
        debug_assert!(self.n + 2 * m <= cap);
        let saltos = cuenta_saltos(&self.buf[cap - m..]);
        self.mover_cursor(a);
        self.al_insertar(a, m, saltos);
        self.buf.copy_within(a..self.n, a + m);
        self.buf.copy_within(cap - m..cap, a);
        self.n += m;
        self.total_lineas += saltos;
        self.anotar(true, a, a, m);
        self.cur = a + m;
        self.cur_linea += saltos;
        self.anc = self.cur;
    }

    /// Cambia [a, b) por los `m` bytes armados en la cola, con historia, en un solo grupo nuevo.
    /// Deja el cursor al final de lo nuevo. `false` si no entra.
    pub(crate) fn reemplazar_por_cola(&mut self, a: usize, b: usize, m: usize) -> bool {
        if self.solo_lectura || m > self.lugar_en_cola(a, b) {
            return false;
        }
        self.grupo = self.grupo.wrapping_add(1);
        self.borrar_rango(a, b);
        self.insertar_desde_cola(a, m);
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    fn crudo_borrar(&mut self, a: usize, b: usize) {
        debug_assert_eq!(self.cur, a);
        let saltos = cuenta_saltos(&self.buf[a..b]);
        if saltos > 0 {
            self.marcas.borradas(self.cur_linea, saltos);
        }
        self.pliegues.borradas(self.cur_linea, saltos);
        self.etiquetas.borrados(a, b);
        self.huecos.borrados(a, b);
        self.estados_desde(self.cur_linea);
        self.total_lineas -= saltos;
        self.buf.copy_within(b..self.n, a);
        self.n -= b - a;
    }

    /// Anota una operación (el texto ya fue modificado o está por modificarse).
    fn anotar(&mut self, insertar: bool, pos: usize, datos_desde: usize, largo: usize) {
        // Lo deshecho y no rehecho se descarta.
        self.n_hist = self.pos_hist;
        let usados = if self.n_hist > 0 { self.hist[self.n_hist - 1].ini + self.hist[self.n_hist - 1].largo } else { 0 };
        // Escritura seguida: se agranda la última operación.
        if insertar && self.n_hist > 0 {
            let u = self.hist[self.n_hist - 1];
            let es_salto = self.buf[datos_desde..datos_desde + largo].contains(&b'\n');
            // Solo si esa inserción está sola en su grupo: si vino con un borrado (escribir sobre
            // una selección, reemplazar), el borrado quedaría en otro grupo y deshacer dejaría un
            // texto que nunca existió.
            let sola = self.n_hist == 1 || self.hist[self.n_hist - 2].grupo != u.grupo;
            if u.insertar && sola && u.grupo == self.grupo.wrapping_sub(1) && u.pos + u.largo == pos && !es_salto && usados + largo <= BYTES_HISTORIA {
                let (d, h) = (datos_desde, usados);
                for i in 0..largo {
                    self.hist_datos[h + i] = self.buf[d + i];
                }
                self.hist[self.n_hist - 1].largo += largo;
                // Pasa al grupo de esta edición: la próxima letra se sigue sumando.
                self.hist[self.n_hist - 1].grupo = self.grupo;
                return;
            }
        }
        if largo > BYTES_HISTORIA {
            // No entra: la historia se pierde (no se puede deshacer esto).
            self.n_hist = 0;
            self.pos_hist = 0;
            return;
        }
        let mut usados = usados;
        if self.n_hist == OPS_HISTORIA || usados + largo > BYTES_HISTORIA {
            // Historia llena: se reinicia (se pierde lo más viejo).
            self.n_hist = 0;
            usados = 0;
        }
        self.hist_datos[usados..usados + largo].copy_from_slice(&self.buf[datos_desde..datos_desde + largo]);
        self.hist[self.n_hist] = Op { insertar, pos, ini: usados, largo, grupo: self.grupo, en_lugar: false, giro: 0 };
        self.n_hist += 1;
        self.pos_hist = self.n_hist;
    }

    fn tocado(&mut self) {
        self.modificado = true;
        self.version += 1;
        self.col_deseada = None;
    }

    /// Borra [a, b) con historia (dentro del grupo actual).
    fn borrar_rango(&mut self, a: usize, b: usize) {
        if a >= b {
            return;
        }
        self.mover_cursor(a);
        self.anotar(false, a, a, b - a);
        self.crudo_borrar(a, b);
        self.anc = self.cur;
    }

    /// Inserta en el cursor reemplazando la selección. `false` si no entra o es
    /// de solo lectura.
    pub fn insertar(&mut self, texto: &[u8]) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (a, b) = self.seleccion();
        if self.n - (b - a) + texto.len() > self.buf.len() {
            return false;
        }
        self.borrar_rango(a, b);
        let pos = self.cur;
        self.crudo_insertar(pos, texto);
        self.anotar(true, pos, pos, texto.len());
        self.cur += texto.len();
        self.cur_linea += cuenta_saltos(texto);
        self.anc = self.cur;
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Borra la selección o el carácter anterior.
    pub fn retroceso(&mut self) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (a, b) = self.seleccion();
        let (a, b) = if a == b { (self.anterior(self.cur), self.cur) } else { (a, b) };
        if a == b {
            return false;
        }
        self.borrar_rango(a, b);
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Borra la selección o el carácter siguiente.
    pub fn suprimir(&mut self) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (a, b) = self.seleccion();
        let (a, b) = if a == b { (self.cur, self.siguiente(self.cur)) } else { (a, b) };
        if a == b {
            return false;
        }
        self.borrar_rango(a, b);
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Deshace el último cambio (todas las operaciones de su grupo).
    pub fn deshacer(&mut self) -> bool {
        if self.pos_hist == 0 || self.solo_lectura {
            return false;
        }
        if self.hist[self.pos_hist - 1].en_lugar {
            // El par (borrar, insertar): vuelven los bytes de antes.
            let (borrado, puesto) = (self.hist[self.pos_hist - 2], self.hist[self.pos_hist - 1]);
            self.pos_hist -= 2;
            self.copiar_en_lugar(borrado, puesto.giro, true);
            return true;
        }
        let grupo = self.hist[self.pos_hist - 1].grupo;
        while self.pos_hist > 0 && self.hist[self.pos_hist - 1].grupo == grupo {
            let op = self.hist[self.pos_hist - 1];
            if op.insertar {
                self.mover_cursor(op.pos);
                self.crudo_borrar(op.pos, op.pos + op.largo);
            } else {
                self.mover_cursor(op.pos);
                self.reinsertar(op);
            }
            self.pos_hist -= 1;
        }
        self.anc = self.cur;
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Rehace lo último deshecho.
    pub fn rehacer(&mut self) -> bool {
        if self.pos_hist >= self.n_hist || self.solo_lectura {
            return false;
        }
        if self.hist[self.pos_hist].en_lugar {
            let puesto = self.hist[self.pos_hist + 1];
            self.pos_hist += 2;
            self.copiar_en_lugar(puesto, puesto.giro, false);
            return true;
        }
        let grupo = self.hist[self.pos_hist].grupo;
        while self.pos_hist < self.n_hist && self.hist[self.pos_hist].grupo == grupo {
            let op = self.hist[self.pos_hist];
            self.mover_cursor(op.pos);
            if op.insertar {
                self.reinsertar(op);
            } else {
                self.crudo_borrar(op.pos, op.pos + op.largo);
            }
            self.pos_hist += 1;
        }
        self.anc = self.cur;
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Inserta los bytes de una operación de la historia en `op.pos` y deja el
    /// cursor al final.
    fn reinsertar(&mut self, op: Op) {
        if self.n + op.largo > self.buf.len() {
            return;
        }
        self.al_insertar(op.pos, op.largo, cuenta_saltos(&self.hist_datos[op.ini..op.ini + op.largo]));
        self.buf.copy_within(op.pos..self.n, op.pos + op.largo);
        self.buf[op.pos..op.pos + op.largo].copy_from_slice(&self.hist_datos[op.ini..op.ini + op.largo]);
        self.n += op.largo;
        let saltos = cuenta_saltos(&self.buf[op.pos..op.pos + op.largo]);
        self.total_lineas += saltos;
        self.cur = op.pos + op.largo;
        self.cur_linea += saltos;
    }

    pub fn copiar(&mut self) -> bool {
        let (a, b) = self.seleccion();
        if a == b || b - a > BYTES_PORTAPAPELES {
            return false;
        }
        self.porta[..b - a].copy_from_slice(&self.buf[a..b]);
        self.n_porta = b - a;
        self.publicar_porta();
        true
    }

    /// Lo copiado (`porta`) pasa al compartido, si hay.
    pub(crate) fn publicar_porta(&mut self) {
        if let Some(p) = self.compartido {
            self.error_portapapeles = p.copiar(&self.porta[..self.n_porta]).err();
        }
    }

    /// Antes de pegar: trae lo del compartido (lo pudo copiar otra app). `false` si no entra (se
    /// dice en `error_portapapeles` y no se pega nada); con otro problema, sigue con el propio.
    pub(crate) fn traer_porta(&mut self) -> bool {
        let Some(p) = self.compartido else { return true };
        match p.pegar(&mut self.porta) {
            Ok(n) => {
                self.n_porta = n;
                self.error_portapapeles = None;
                true
            }
            Err(e) if e == rustgraph_portapapeles::NO_ENTRA => {
                self.n_porta = 0;
                self.error_portapapeles = Some(e);
                false
            }
            Err(e) => {
                self.error_portapapeles = Some(e);
                true
            }
        }
    }

    pub fn cortar(&mut self) -> bool {
        if self.copiar() { self.retroceso() } else { false }
    }

    pub fn pegar(&mut self) -> bool {
        if !self.traer_porta() || self.n_porta == 0 {
            return false;
        }
        let mut tmp = [0u8; BYTES_PORTAPAPELES];
        let n = self.n_porta;
        tmp[..n].copy_from_slice(&self.porta[..n]);
        self.insertar(&tmp[..n])
    }

    pub fn seleccionar_todo(&mut self) {
        self.anc = 0;
        self.mover_cursor(self.n);
        self.ajustar_vista();
    }

    /// Busca `patron` desde el cursor (da la vuelta al llegar al final) y lo
    /// selecciona, distinguiendo mayúsculas. `false` si no aparece.
    pub fn buscar(&mut self, patron: &[u8]) -> bool {
        self.buscar_con(patron, OpcionesBusqueda { mayusculas: true, ..OpcionesBusqueda::default() })
    }

    /// ¿Está `patron` en la posición `i`, con estas opciones?
    fn coincide_en(&self, i: usize, patron: &[u8], op: OpcionesBusqueda) -> bool {
        self.coincide_tras(i, patron, op, None)
    }

    /// Como [`coincide_en`](Self::coincide_en), pero si `previo` es `Some(b)`, para la palabra
    /// entera se toma `b` como el byte de antes de `i` (el que había antes de un reemplazo).
    fn coincide_tras(&self, i: usize, patron: &[u8], op: OpcionesBusqueda, previo: Option<u8>) -> bool {
        coincide(&self.buf[..self.n], i, patron, op, previo)
    }

    /// La primera coincidencia desde `desde` hacia adelante (sin dar la vuelta).
    fn siguiente_coincidencia(&self, desde: usize, patron: &[u8], op: OpcionesBusqueda) -> Option<usize> {
        if patron.is_empty() || patron.len() > self.n {
            return None;
        }
        (desde..=self.n - patron.len()).find(|&i| self.coincide_en(i, patron, op))
    }

    /// Busca `patron` con las opciones `op` y lo selecciona: hacia adelante desde el final de
    /// la selección, o hacia atrás desde su principio; da la vuelta al llegar a la punta.
    /// `false` si no aparece.
    pub fn buscar_con(&mut self, patron: &[u8], op: OpcionesBusqueda) -> bool {
        if patron.is_empty() || patron.len() > self.n {
            return false;
        }
        let m = patron.len();
        let ultimo = self.n - m;
        let (sa, sb) = self.seleccion();
        let hallado = if op.atras {
            // Las que empiezan antes de `sa`, de la más cercana a la más lejana; después, el resto.
            let antes = sa.min(ultimo + 1);
            (0..antes).rev().chain((antes..=ultimo).rev()).find(|&i| self.coincide_en(i, patron, op))
        } else {
            (sb.min(ultimo + 1)..=ultimo).chain(0..sb.min(ultimo + 1)).find(|&i| self.coincide_en(i, patron, op))
        };
        match hallado {
            Some(i) => {
                self.ir_a(i, false);
                self.ir_a(i + m, true);
                true
            }
            None => false,
        }
    }

    /// Cuántas veces está `patron` (sin superponerse), con las opciones `op`.
    pub fn contar(&self, patron: &[u8], op: OpcionesBusqueda) -> usize {
        let (mut k, mut desde) = (0, 0);
        while let Some(i) = self.siguiente_coincidencia(desde, patron, op) {
            k += 1;
            desde = i + patron.len();
        }
        k
    }

    /// **La búsqueda que se resalta:** sus coincidencias visibles se pintan al dibujar. `false`
    /// si el patrón pasa de [`MAX_PATRON`] bytes (y no se resalta nada).
    pub fn fijar_busqueda(&mut self, patron: &[u8], op: OpcionesBusqueda) -> bool {
        if patron.len() > MAX_PATRON {
            self.n_busqueda = 0;
            return false;
        }
        self.busqueda[..patron.len()].copy_from_slice(patron);
        self.n_busqueda = patron.len();
        self.op_busqueda = op;
        true
    }

    /// Cambia [a, b) por `nuevo`, con historia, dentro del grupo actual; deja el cursor al
    /// final de lo nuevo. `false` si no entra en el almacén.
    fn cambiar_rango(&mut self, a: usize, b: usize, nuevo: &[u8]) -> bool {
        if self.n - (b - a) + nuevo.len() > self.buf.len() {
            return false;
        }
        self.borrar_rango(a, b);
        self.crudo_insertar(a, nuevo);
        self.anotar(true, a, a, nuevo.len());
        self.cur = a + nuevo.len();
        self.cur_linea += cuenta_saltos(nuevo);
        self.anc = self.cur;
        true
    }

    /// **Reemplazar:** si la selección es una coincidencia de `patron`, la cambia por `nuevo`
    /// (un paso de deshacer); después busca la siguiente. `false` si ya no hay ninguna, si es de
    /// solo lectura o si no entra.
    pub fn reemplazar(&mut self, patron: &[u8], nuevo: &[u8], op: OpcionesBusqueda) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (sa, sb) = self.seleccion();
        if sb - sa == patron.len() && self.coincide_en(sa, patron, op) {
            if !self.cambiar_rango(sa, sb, nuevo) {
                return false;
            }
            self.grupo = self.grupo.wrapping_add(1);
            self.tocado();
        }
        self.buscar_con(patron, op)
    }

    /// **Reemplazar todo:** cambia cada coincidencia de `patron` por `nuevo`, de la primera a la
    /// última, como un solo paso de deshacer. Si no entran todas en la historia, se hacen igual y
    /// lo dice (`deshacible = false`).
    pub fn reemplazar_todo(&mut self, patron: &[u8], nuevo: &[u8], op: OpcionesBusqueda) -> Reemplazos {
        let mut r = Reemplazos { cuantos: 0, deshacible: true, sin_lugar: false };
        if self.solo_lectura || patron.is_empty() {
            return r;
        }
        let k = self.contar(patron, op);
        if k == 0 {
            return r;
        }
        // Cada reemplazo son dos operaciones (borrar e insertar) con sus bytes. Si no entran a
        // continuación de lo que hay, se empieza la historia de nuevo; si ni así entran, no se
        // anota nada (no se podría deshacer a medias).
        let ops = 2 * k;
        let bytes = k * (patron.len() + nuevo.len());
        let usados = if self.pos_hist > 0 { self.hist[self.pos_hist - 1].ini + self.hist[self.pos_hist - 1].largo } else { 0 };
        if self.pos_hist + ops > OPS_HISTORIA || usados + bytes > BYTES_HISTORIA {
            self.n_hist = 0;
            self.pos_hist = 0;
            r.deshacible = ops <= OPS_HISTORIA && bytes <= BYTES_HISTORIA;
        }
        // Las coincidencias son las del texto original: justo detrás de un reemplazo, la palabra
        // entera mira el último byte del patrón (el que había), no el de lo nuevo.
        let ultimo = patron[patron.len() - 1];
        let mut desde = 0;
        let mut pegado = false;
        while desde + patron.len() <= self.n {
            let hallado = (desde..=self.n - patron.len())
                .find(|&i| self.coincide_tras(i, patron, op, if pegado && i == desde { Some(ultimo) } else { None }));
            let Some(i) = hallado else { break };
            self.mover_cursor(i);
            if !self.cambiar_rango(i, i + patron.len(), nuevo) {
                r.sin_lugar = true;
                break;
            }
            r.cuantos += 1;
            desde = i + nuevo.len();
            pegado = true;
        }
        if !r.deshacible {
            self.n_hist = 0;
            self.pos_hist = 0;
        }
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        r
    }

    // ── Vista ────────────────────────────────────────────────────────

    fn lineas_visibles(&self) -> u32 {
        (((self.area.h as i32 - 2 * MARGEN) / ALTO_LINEA).max(1)) as u32
    }

    fn ancho_numeros(&self) -> i32 {
        let digitos = {
            let (mut d, mut v) = (1, self.total_lineas);
            while v >= 10 {
                v /= 10;
                d += 1;
            }
            d.max(3)
        };
        COL_MARCAS + x_columna(&self.fuente, digitos) + 2 * MARGEN + COL_PLIEGUE
    }

    /// Lo que ocupa la derecha: la barra y, si está, el minimapa.
    fn ancho_derecho(&self) -> i32 {
        BARRA + if self.minimapa { minimapa::ANCHO } else { 0 }
    }

    /// Desplaza la vista `lineas` (positivo = hacia abajo) sin mover el cursor.
    pub fn desplazar(&mut self, lineas: i32) {
        let destino = self.mover_filas(self.primera, lineas as i64);
        self.primera_off = self.offset_de_linea(destino);
        self.primera = destino;
    }

    /// Mantiene el cursor visible.
    fn ajustar_vista(&mut self) {
        if self.area.h == 0 {
            // Todavía no se sabe cuántas líneas entran: se ajusta en el primer dibujo.
            self.ajuste_pendiente = true;
            return;
        }
        self.ajuste_pendiente = false;
        let vis = self.lineas_visibles();
        // El cursor nunca queda en una línea oculta: se abre su pliegue.
        if self.pliegues.oculta(self.cur_linea) {
            self.mostrar_linea(self.cur_linea);
        }
        if self.cur_linea < self.primera {
            self.primera = self.cur_linea;
            self.primera_off = self.inicio_linea(self.cur);
        } else if self.filas_entre(self.primera, self.cur_linea) >= vis {
            let destino = self.mover_filas(self.cur_linea, 1 - vis as i64);
            self.primera_off = self.offset_de_linea(destino);
            self.primera = destino;
        }
        if self.area.w > 0 {
            let x = x_columna(&self.fuente, self.columna_de(self.cur));
            let ancho = self.area.w as i32 - self.ancho_numeros() - 2 * MARGEN - self.ancho_derecho();
            let celda = x_columna(&self.fuente, 1);
            if x < self.desp_x {
                self.desp_x = (x - 4 * celda).max(0);
            } else if x > self.desp_x + ancho - celda {
                self.desp_x = x - ancho + 4 * celda;
            }
        }
    }

    fn posicion_en(&self, p: Point2D) -> usize {
        let fila = ((p.y - self.area.y - MARGEN).max(0) / ALTO_LINEA) as u32;
        let linea = self.mover_filas(self.primera, fila as i64);
        let ini = self.offset_de_linea(linea);
        let x = p.x - (self.area.x + self.ancho_numeros() + MARGEN) + self.desp_x;
        let celda = x_columna(&self.fuente, 1).max(1);
        let col = ((x + celda / 2).max(0) / celda) as u32;
        self.pos_de_columna(ini, col)
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Procesa un evento sobre el área `area`. Devuelve `true` si hay que redibujar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        self.area = area;
        match *ev {
            Evento::MouseClick(p) => {
                let dentro = area.contains(p);
                let antes = self.foco;
                self.poner_foco(dentro);
                self.completar.abierto = false;
                if dentro && self.rect_minimapa().is_some_and(|r| r.contains(p)) {
                    self.arrastre_mini = true;
                    self.minimapa_a(p.y);
                    return true;
                }
                let num_w = self.ancho_numeros();
                if dentro && p.x >= area.x + num_w - COL_PLIEGUE && p.x < area.x + num_w {
                    // El triángulo del margen: plegar o desplegar esa línea.
                    let fila = ((p.y - area.y - MARGEN).max(0) / ALTO_LINEA) as u32;
                    let l = self.mover_filas(self.primera, fila as i64);
                    return self.alternar_pliegue(l + 1);
                }
                if dentro {
                    let pos = self.posicion_en(p);
                    self.col_deseada = None;
                    self.ampliar = Ampliar::nuevo();
                    if self.teclado.alt {
                        // Alt+clic: empieza un bloque.
                        self.bloque.activo = false;
                        self.ir_a(pos, false);
                        let (l, c) = (self.cur_linea, self.columna_de(self.cur));
                        self.bloque_hasta(l, c);
                        self.arrastrando = true;
                        return true;
                    }
                    self.bloque.activo = false;
                    // Apretar sobre la selección empieza a arrastrarla (salvo un doble o
                    // triple clic en curso).
                    let c = self.clic;
                    let multiple = c.veces > 0 && c.pos == pos && self.ayuda.ahora.saturating_sub(c.momento) <= DOBLE_CLIC_NS;
                    if !multiple && self.apretar_para_arrastrar(pos) {
                        self.arrastrando = true;
                        return true;
                    }
                    self.ir_a(pos, self.teclado.mayus);
                    self.arrastrando = self.clic_en(pos) == 1;
                }
                dentro || antes
            }
            Evento::MouseMove(p) => {
                self.puntero_movido(p);
                self.raton = p;
                if self.arrastre_mini {
                    self.minimapa_a(p.y);
                    return true;
                }
                if !self.arrastrando {
                    return false;
                }
                let pos = self.posicion_en(p);
                if self.mover_arrastre(pos) {
                    return true;
                }
                if self.bloque.activo {
                    let (l, c) = (self.linea_de(pos), self.columna_de(pos));
                    let c = c.max(self.columna_en_x(p.x));
                    self.bloque_hasta(l, c);
                    return true;
                }
                self.ir_a(pos, true);
                true
            }
            Evento::MouseSuelto(_) => {
                self.arrastrando = false;
                self.arrastre_mini = false;
                if self.soltar_arrastre() {
                    return true;
                }
                false
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                self.desplazar(-3 * d);
                true
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                false
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) || !self.foco {
                    return false;
                }
                self.tecla(k)
            }
            _ => false,
        }
    }

    /// Una tecla: primero la lista de completar y los fragmentos; después, la edición.
    fn tecla(&mut self, k: u32) -> bool {
        use codigo::*;
        let (ctrl, alt, mayus) = (self.teclado.ctrl, self.teclado.alt, self.teclado.mayus);
        if self.modal {
            if let Some(r) = self.tecla_modal(k) {
                return r;
            }
        }
        // Ampliar y achicar (Alt+Mayús+→/←) recuerdan; cualquier otra tecla olvida.
        if !(alt && mayus && (k == DERECHA || k == IZQUIERDA)) {
            self.ampliar = Ampliar::nuevo();
        }
        if alt && mayus {
            return match k {
                DERECHA => self.ampliar_seleccion(),
                IZQUIERDA => self.achicar_seleccion(),
                ARRIBA => self.bloque_vertical(false),
                ABAJO => self.bloque_vertical(true),
                _ => false,
            };
        }
        if self.bloque.activo {
            if let Some(r) = self.tecla_bloque(k) {
                return r;
            }
        }
        if ctrl && !alt && (k == IZQUIERDA || k == DERECHA) {
            let p = if k == IZQUIERDA { self.palabra_anterior(self.cur) } else { self.palabra_siguiente(self.cur) };
            self.col_deseada = None;
            self.ir_a(p, mayus);
            return true;
        }
        if self.completar.abierto && !ctrl && !alt {
            if let Some(r) = self.tecla_completar(k) {
                return r;
            }
        }
        if ctrl && k == ESPACIO {
            return self.abrir_completar();
        }
        // Ctrl+Mayús+[ / ]: plegar y desplegar el bloque de la línea del cursor.
        if ctrl && mayus && !alt && (k == 26 || k == 27) {
            let l = self.cur_linea + 1;
            return if k == 26 { self.plegar(l) } else { self.desplegar(l) };
        }
        // Ctrl+/ (la tecla de la barra en el teclado de EE. UU.): comentar.
        if ctrl && !alt && k == 53 {
            return self.comentar();
        }
        if !ctrl && !alt && self.cerrar_pares {
            if k == RETROCESO {
                if let Some(r) = self.borrar_par() {
                    return r;
                }
            }
            // Con una tecla muerta esperando, la tecla va a escribir (abajo), no a los pares.
            if let Some(c) = self.teclado.caracter(k).filter(|_| self.teclado.muerta.is_none()) {
                if let Some(r) = self.escribir_par(c) {
                    self.despues_de_tecla(false);
                    return r;
                }
            }
        }
        if !ctrl && !alt {
            if k == ESC && self.huecos.activos() {
                self.terminar_fragmento();
                return true;
            }
            if k == TAB && self.huecos.activos() {
                return self.siguiente_hueco(mayus);
            }
            if k == TAB && !mayus && self.fragmentos_con_tab {
                if let Some((desde, f)) = self.fragmento_antes_del_cursor() {
                    return self.expandir_fragmento(desde, f);
                }
            }
        }
        let letra = !ctrl && !alt && self.teclado.caracter(k).is_some_and(|c| c.is_alphanumeric() || c == '_');
        let r = self.tecla_edicion(k);
        self.despues_de_tecla(letra);
        r
    }

    /// Las teclas con la selección en bloque. `None`: la tecla termina el bloque y sigue normal.
    fn tecla_bloque(&mut self, k: u32) -> Option<bool> {
        use codigo::*;
        let t = self.teclado;
        if t.ctrl {
            return match t.letra(k) {
                Some('c') => Some(self.copiar_bloque()),
                Some('x') => Some(self.copiar_bloque() && self.escribir_en_bloque(b"", false)),
                _ => {
                    self.bloque.activo = false;
                    None
                }
            };
        }
        match k {
            ESC => {
                self.bloque.activo = false;
                Some(true)
            }
            RETROCESO => Some(self.escribir_en_bloque(b"", true)),
            SUPRIMIR => Some(self.escribir_en_bloque(b"", false)),
            _ => match self.teclado.escribir(k) {
                e if !e.es_nada() => {
                    let mut b = [0u8; 8];
                    Some(self.escribir_en_bloque(e.utf8(&mut b), false))
                }
                _ => {
                    self.bloque.activo = false;
                    None
                }
            },
        }
    }

    /// La columna (redondeada) de la x `x` de la pantalla, aunque pase el final de la línea.
    fn columna_en_x(&self, x: i32) -> u32 {
        let x = x - (self.area.x + self.ancho_numeros() + MARGEN) + self.desp_x;
        let celda = x_columna(&self.fuente, 1).max(1);
        ((x + celda / 2).max(0) / celda) as u32
    }

    fn tecla_edicion(&mut self, k: u32) -> bool {
        use codigo::*;
        let ext = self.teclado.mayus;
        if self.teclado.ctrl {
            return match (k, self.teclado.letra(k)) {
                (_, Some('a')) => { self.seleccionar_todo(); true }
                (_, Some('c')) => { self.copiar(); false }
                (_, Some('x')) => self.cortar(),
                (_, Some('v')) => self.pegar(),
                (_, Some('z')) if self.teclado.mayus => self.rehacer(),
                (_, Some('z')) => self.deshacer(),
                (_, Some('y')) => self.rehacer(),
                (_, Some('m')) => self.ir_al_par(),
                (_, Some('u')) => self.cambiar_mayusculas(self.teclado.mayus),
                (F2, _) => self.alternar_marcador(),
                (INICIO, _) => { self.ir_a(0, ext); true }
                (FIN, _) => { self.ir_a(self.n, ext); true }
                _ => false,
            };
        }
        if self.teclado.alt {
            return match k {
                ARRIBA => self.mover_lineas(false),
                ABAJO => self.mover_lineas(true),
                _ => false,
            };
        }
        match k {
            F2 => self.ir_a_siguiente_marca(None, ext),
            IZQUIERDA => {
                let (a, b) = self.seleccion();
                let p = if a != b && !ext { a } else { self.anterior(self.cur) };
                self.col_deseada = None;
                self.ir_a(p, ext);
                true
            }
            DERECHA => {
                let (a, b) = self.seleccion();
                let p = if a != b && !ext { b } else { self.siguiente(self.cur) };
                self.col_deseada = None;
                self.ir_a(p, ext);
                true
            }
            ARRIBA | ABAJO | RE_PAG | AV_PAG => {
                let paso = match k {
                    ARRIBA => -1,
                    ABAJO => 1,
                    RE_PAG => -(self.lineas_visibles() as i64),
                    _ => self.lineas_visibles() as i64,
                };
                let col = *self.col_deseada.get_or_insert(self.columna_de(self.cur));
                let destino = self.mover_filas(self.cur_linea, paso);
                let ini = self.offset_de_linea(destino);
                let pos = self.pos_de_columna(ini, col);
                self.ir_a(pos, ext);
                self.col_deseada = Some(col);
                true
            }
            INICIO => {
                let ini = self.inicio_linea(self.cur);
                self.col_deseada = None;
                self.ir_a(ini, ext);
                true
            }
            FIN => {
                let fin = self.fin_linea(self.cur);
                self.col_deseada = None;
                self.ir_a(fin, ext);
                true
            }
            RETROCESO => self.retroceso(),
            SUPRIMIR => self.suprimir(),
            ENTER | KP_ENTER => self.nueva_linea(),
            TAB if ext => self.quitar_sangria(),
            TAB => self.tabular(),
            _ => {
                let e = self.teclado.escribir(k);
                let mut b = [0u8; 8];
                !e.es_nada() && self.insertar(e.utf8(&mut b))
            }
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Dibuja el editor en `area`.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, momento_ns: u64) {
        self.area = area;
        self.ayuda.ahora = momento_ns;
        if self.ayuda.quieto_desde.is_none() {
            self.ayuda.quieto_desde = Some(momento_ns);
        }
        if self.ajuste_pendiente {
            self.ajustar_vista();
        }
        if self.centrar_pendiente {
            self.traer_resaltada();
        }
        let s = &s.con_recorte(area);
        if s.bounds().is_empty() {
            return;
        }
        s.fill_rect(area, p.vista);
        let num_w = self.ancho_numeros();
        s.fill_rect(Rect::new(area.x, area.y, num_w as u32, area.h), mezclar(p.texto, p.vista, 10));
        let x_texto = area.x + num_w + MARGEN;
        let ancho_texto = (area.w as i32 - num_w - MARGEN - self.ancho_derecho()).max(0) as u32;
        let zona_texto = Rect::new(x_texto, area.y, ancho_texto, area.h);
        let st = s.con_recorte(zona_texto);
        let vis = self.lineas_visibles();
        let (sa, sb) = self.seleccion();
        let alto_fuente = self.fuente.alto as i32;
        let dy_texto = (ALTO_LINEA - alto_fuente) / 2;
        let parpadeo = (momento_ns / PARPADEO_NS) % 2 == 0;
        let par = if self.resaltar_pares && self.foco { self.par_del_cursor() } else { None };
        let esquema = p.codigo();
        let mut estado = self.estado_en_linea(self.primera);
        let celda = x_columna(&self.fuente, 1);
        // El margen derecho: en todo el alto (las líneas lo vuelven a pintar sobre su fondo).
        let x_margen = self.margen_derecho.map(|c| x_texto - self.desp_x + x_columna(&self.fuente, c));
        let color_margen = mezclar(p.texto, p.vista, 30);
        if let Some(x) = x_margen {
            st.fill_rect(Rect::new(x, area.y, 1, area.h), color_margen);
        }

        let mut off = self.primera_off;
        let mut linea = self.primera;
        for fila in 0..vis {
            if linea >= self.total_lineas || off > self.n {
                break;
            }
            let fin = self.fin_linea(off);
            let y = area.y + MARGEN + fila as i32 * ALTO_LINEA;
            let fondo_linea = Rect::new(x_texto - MARGEN, y, ancho_texto + MARGEN as u32, ALTO_LINEA as u32);

            // Fondo: línea en ejecución, o la del cursor si hay foco.
            let en_ejecucion = self.resaltada == Some(linea + 1);
            if en_ejecucion {
                s.fill_rect(fondo_linea, mezclar(p.acento, p.vista, 70));
                // Marcador en el margen.
                for i in 0..6 {
                    s.fill_rect(Rect::new(area.x + 3, y + ALTO_LINEA / 2 - i, (6 - i) as u32, (2 * i + 1) as u32), p.acento);
                }
            } else if self.foco && linea == self.cur_linea && sa == sb {
                s.fill_rect(fondo_linea, mezclar(p.texto, p.vista, 12));
            }
            if let Some(x) = x_margen {
                st.fill_rect(Rect::new(x, y, 1, ALTO_LINEA as u32), color_margen);
            }

            // La marca de la línea, en su columna (la más importante si hay varias).
            if let Some(t) = self.marcas.principal(linea) {
                let r = Rect::new(area.x + 2, y + ALTO_LINEA / 2 - 3, 6, 6);
                match t {
                    TipoMarca::Error => s.fill_rect(r, p.destructivo),
                    TipoMarca::Aviso => s.stroke_rect(r, 2, p.destructivo),
                    TipoMarca::Marcador => s.fill_rect(r, p.acento),
                }
            }

            // Las guías de sangría: una raya en el comienzo de cada nivel.
            if self.guias_sangria {
                let unidad = self.ancho_sangria.clamp(1, 16) as u32;
                let niveles = self.columnas_de_sangria(off, fin) / unidad;
                for k in 0..niveles {
                    let xg = x_texto - self.desp_x + x_columna(&self.fuente, k * unidad);
                    st.fill_rect(Rect::new(xg, y, 1, ALTO_LINEA as u32), mezclar(p.texto, p.vista, 28));
                }
            }

            // Número de línea, alineado a la derecha.
            let mut nb = [0u8; 12];
            let num = rustgraph_texto::u32_a_dec(linea + 1, &mut nb);
            let num_txt = core::str::from_utf8(&nb[..num]).unwrap_or("");
            let color_num = if en_ejecucion || linea == self.cur_linea { p.texto } else { p.texto_tenue };
            let x_num = area.x + num_w - COL_PLIEGUE - MARGEN - x_columna(&self.fuente, num as u32);
            dibujar_texto_con(s, x_num, y + dy_texto, num_txt, &self.fuente, color_num);

            // Las coincidencias de la búsqueda, en esta línea.
            if self.n_busqueda > 0 {
                let (pat, op) = (&self.busqueda[..self.n_busqueda], self.op_busqueda);
                let mut i = off;
                while i + pat.len() <= fin {
                    if self.coincide_en(i, pat, op) {
                        let xa = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(i));
                        let xb = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(i + pat.len()));
                        st.fill_rect(Rect::new(xa, y + 1, (xb - xa).max(0) as u32, (ALTO_LINEA - 2) as u32), mezclar(p.acento, p.vista, 90));
                        i += pat.len();
                    } else {
                        i += 1;
                    }
                }
            }

            // La selección en bloque (aunque pase el final de la línea).
            if self.bloque.activo {
                let (l0, l1, c0, c1) = self.bloque.caja();
                if linea >= l0 && linea <= l1 {
                    let xa = x_texto - self.desp_x + x_columna(&self.fuente, c0);
                    let xb = x_texto - self.desp_x + x_columna(&self.fuente, c1);
                    st.fill_rect(Rect::new(xa, y, (xb - xa).max(2) as u32, ALTO_LINEA as u32), p.seleccion());
                }
            }

            // Selección.
            if sa < sb && sb >= off && sa <= fin {
                let a = sa.max(off);
                let b = sb.min(fin);
                let xa = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(a));
                let mut xb = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(b));
                if sb > fin {
                    xb += x_columna(&self.fuente, 1) / 2; // el salto de línea seleccionado
                }
                st.fill_rect(Rect::new(xa, y, (xb - xa).max(0) as u32, ALTO_LINEA as u32), p.seleccion());
            }

            // Los tramos resaltados (debajo del texto).
            for et in self.etiquetas.todas() {
                if et.tipo == TipoEtiqueta::Resaltado {
                    if let Some((xa, xb)) = self.tramo_x(x_texto, off, fin, et.de, et.hasta) {
                        st.fill_rect(Rect::new(xa, y, (xb - xa) as u32, ALTO_LINEA as u32), mezclar(p.acento, p.vista, 50));
                    }
                }
            }

            // Los huecos del fragmento en curso: un recuadro (o una raya, si está vacío).
            for (de, hasta) in self.huecos.visibles() {
                if de >= off && de <= fin {
                    match self.tramo_x(x_texto, off, fin, de, hasta) {
                        Some((xa, xb)) => st.stroke_rect(Rect::new(xa, y + 1, (xb - xa) as u32, (ALTO_LINEA - 2) as u32), 1, p.acento),
                        None => {
                            let xa = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(de));
                            st.fill_rect(Rect::new(xa, y + 2, 1, (ALTO_LINEA - 4) as u32), p.acento);
                        }
                    }
                }
            }

            // El par de paréntesis del cursor.
            if let Some((pa, pb)) = par {
                for q in [pa, pb] {
                    if q >= off && q < fin {
                        let xq = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(q));
                        let r = Rect::new(xq, y + 1, celda.max(1) as u32, (ALTO_LINEA - 2) as u32);
                        st.fill_rect(r, mezclar(p.acento, p.vista, 60));
                        st.stroke_rect(r, 1, mezclar(p.acento, p.vista, 200));
                    }
                }
            }

            // El texto, por tramos del color de su clase.
            estado = self.dibujar_linea(&st, &esquema, off, fin, x_texto - self.desp_x, y + dy_texto, estado);

            // Errores y avisos: subrayado ondulado.
            for et in self.etiquetas.todas() {
                let color = match et.tipo {
                    TipoEtiqueta::Error => esquema.error,
                    TipoEtiqueta::Aviso => esquema.aviso,
                    TipoEtiqueta::Resaltado => continue,
                };
                if let Some((xa, xb)) = self.tramo_x(x_texto, off, fin, et.de, et.hasta) {
                    let yb = y + ALTO_LINEA - 4;
                    for x in xa..xb {
                        let dy = ((x - xa) / 2) % 2;
                        st.fill_rect(Rect::new(x, yb + dy, 1, 1), color);
                    }
                }
            }

            // Cursor: una raya; en modal (fuera de insertar), un recuadro de una letra, sin parpadear.
            let modal_bloque = self.modal && self.estado_modal.modo != ModoModal::Insertar;
            let cpos = self.cursor_visual();
            if self.foco && (parpadeo || modal_bloque) && cpos >= off && cpos <= fin {
                let xc = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(cpos));
                if modal_bloque {
                    let celda = x_columna(&self.fuente, 1).max(2);
                    st.stroke_rect(Rect::new(xc, y + 1, celda as u32, (ALTO_LINEA - 2) as u32), 1, p.texto);
                } else if linea == self.cur_linea {
                    st.fill_rect(Rect::new(xc, y + 2, 2, (ALTO_LINEA - 4) as u32), p.texto);
                }
            }

            // Dónde caería el texto que se arrastra.
            if let Some(d) = self.destino_arrastre() {
                if d >= off && d <= fin {
                    let xd = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(d));
                    st.fill_rect(Rect::new(xd - 1, y + 1, 3, (ALTO_LINEA - 2) as u32), p.acento);
                }
            }

            // El triángulo de plegar (▾ se puede, ▸ plegado) y, si está plegado, «…» al final.
            let plegada = self.pliegues.de(linea).is_some();
            if plegada || self.region_plegable(linea).is_some() {
                let cx = area.x + num_w - COL_PLIEGUE / 2;
                let cy = y + ALTO_LINEA / 2;
                let color = mezclar(p.texto, p.vista, 140);
                for i in 0..4 {
                    if plegada {
                        s.fill_rect(Rect::new(cx - 2 + i, cy - 3 + i, 1, (7 - 2 * i) as u32), color);
                    } else {
                        s.fill_rect(Rect::new(cx - 3 + i, cy - 2 + i, (7 - 2 * i) as u32, 1), color);
                    }
                }
            }
            if plegada {
                let xf = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(fin) + 1);
                let caja = Rect::new(xf, y + 3, x_columna(&self.fuente, 3) as u32 + 4, (ALTO_LINEA - 6) as u32);
                st.fill_rect(caja, mezclar(p.texto, p.vista, 24));
                dibujar_texto_con(&st, xf + 2, y + dy_texto, "…", &self.fuente, p.texto_tenue);
            }

            // La línea siguiente que se ve (saltando lo plegado; el lector pasa igual por ahí).
            off = fin + 1;
            linea += 1;
            while linea < self.total_lineas && self.pliegues.oculta(linea) && off <= self.n {
                let f = self.fin_linea(off);
                estado = self.lenguaje.leer_linea(&self.buf[off..f], estado, |_, _, _| {});
                off = f + 1;
                linea += 1;
            }
        }

        if let Some(r) = self.rect_minimapa() {
            let e0 = self.estado_en_linea(self.primera_mini());
            self.dibujar_minimapa(s, p, &esquema, r, e0);
        }

        // Barra de desplazamiento.
        if self.total_lineas > vis {
            let riel = Rect::new(area.x + area.w as i32 - BARRA, area.y, BARRA as u32, area.h);
            let alto = ((area.h as u64 * vis as u64 / self.total_lineas as u64) as u32).max(16).min(area.h);
            let y = area.y + ((area.h - alto) as u64 * self.primera as u64 / (self.total_lineas - vis) as u64) as i32;
            s.fill_rect(Rect::new(riel.x + 2, y, (BARRA - 4) as u32, alto), mezclar(p.texto, p.vista, 70));
        }

        // El modo modal, abajo a la derecha (con la orden que se escribe).
        if self.modal {
            let mut t = [0u8; MAX_ORDEN + 12];
            let n = match self.linea_orden_modal() {
                Some((tipo, o)) => {
                    t[0] = tipo;
                    t[1..1 + o.len()].copy_from_slice(o);
                    1 + o.len()
                }
                None => {
                    let nombre: &[u8] = match self.estado_modal.modo {
                        ModoModal::Normal => b"NORMAL",
                        ModoModal::Insertar => b"INSERTAR",
                        ModoModal::Visual => b"VISUAL",
                        ModoModal::VisualLineas => b"VISUAL LINEAS",
                        ModoModal::Orden => b":",
                    };
                    t[..nombre.len()].copy_from_slice(nombre);
                    nombre.len()
                }
            };
            let texto = core::str::from_utf8(&t[..n]).unwrap_or("");
            let w = x_columna(&self.fuente, texto.chars().count() as u32 + 2);
            let r = Rect::new(area.x + area.w as i32 - self.ancho_derecho() - w - 4, area.y + area.h as i32 - ALTO_LINEA - 2, w as u32, ALTO_LINEA as u32);
            s.fill_rect(r, mezclar(p.acento, p.vista, 60));
            dibujar_texto_con(s, r.x + x_columna(&self.fuente, 1), r.y + dy_texto, texto, &self.fuente, p.texto);
        }

        // Encima de todo: la lista de completar y el cartel de ayuda.
        if self.completar.abierto {
            self.dibujar_completar(s, p, x_texto);
        }
        self.dibujar_ayuda(s, p);

        // Borde (foco: acento).
        if self.foco {
            s.stroke_rect(area, 2, mezclar(p.acento, p.vista, 200));
        } else {
            s.stroke_rect(area, 1, p.borde());
        }
    }

    /// Las x (en pantalla) del tramo [de, hasta) recortado a la línea [ini, fin); `None` si no
    /// la toca.
    fn tramo_x(&self, x_texto: i32, ini: usize, fin: usize, de: usize, hasta: usize) -> Option<(i32, i32)> {
        let (a, b) = (de.max(ini), hasta.min(fin));
        if a >= b {
            return None;
        }
        let xa = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(a));
        let xb = x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(b));
        Some((xa, xb))
    }

    /// El texto de una línea, por tramos del color de su clase (los tabuladores no se dibujan:
    /// solo corren la columna). Devuelve el estado para la línea siguiente.
    fn dibujar_linea(&self, s: &Surface, e: &EsquemaCodigo, ini: usize, fin: usize, x0: i32, y: i32, estado: Estado) -> Estado {
        let t = &self.buf[ini..fin];
        let mut col: u32 = 0;
        self.lenguaje.leer_linea(t, estado, |a, b, clase| {
            let color = clase.color(e);
            let mut i = a;
            while i < b {
                if t[i] == b'\t' {
                    col = (col / COLS_TAB + 1) * COLS_TAB;
                    i += 1;
                    continue;
                }
                let (c0, mut j) = (col, i);
                while j < b && t[j] != b'\t' {
                    if !es_continuacion(t[j]) {
                        col += 1;
                    }
                    j += 1;
                }
                let texto = core::str::from_utf8(&t[i..j]).unwrap_or("?");
                dibujar_texto_con(s, x0 + x_columna(&self.fuente, c0), y, texto, &self.fuente, color);
                i = j;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    pub(crate) fn editor<'b>(buf: &'b mut [u8], texto: &str) -> Editor<'b> {
        let mut e = Editor::nuevo(buf).unwrap();
        e.cargar(texto.as_bytes()).unwrap();
        e.area = Rect::new(0, 0, 400, 10 * ALTO_LINEA as u32 + 2 * MARGEN as u32);
        e.poner_foco(true);
        e
    }
    pub(crate) fn tecla(e: &mut Editor, k: u32) {
        e.procesar(&Evento::TeclaPresionada(k), e.area);
        e.procesar(&Evento::TeclaLiberada(k), e.area);
    }
    pub(crate) fn txt<'b>(e: &'b Editor) -> &'b str {
        core::str::from_utf8(e.texto()).unwrap()
    }

    #[test]
    fn dos_editores_comparten_el_portapapeles() {
        let c = std::format!("{}/rg-editor-porta-{}", std::env::temp_dir().display(), std::process::id());
        let _ = std::fs::remove_dir_all(&c);
        std::fs::create_dir_all(&c).unwrap();
        let p = rustgraph_portapapeles::Portapapeles::en(c.as_bytes()).unwrap();
        let (mut b1, mut b2) = (vec![0u8; crate::bytes_memoria(1024)], vec![0u8; crate::bytes_memoria(1024)]);
        let mut ide = editor(&mut b1, "G0 X0\nG1 X10 F800\n");
        let mut cam = editor(&mut b2, "");
        ide.compartido = Some(&p);
        cam.compartido = Some(&p);
        // Copiar en uno (Ctrl+A, Ctrl+C) y pegar en el otro (Ctrl+V).
        ide.seleccionar_todo();
        assert!(ide.copiar());
        assert!(cam.pegar());
        assert_eq!(txt(&cam), "G0 X0\nG1 X10 F800\n");
        // Lo copiado afuera (otra app) también se pega.
        p.copiar(b"; desde otra app").unwrap();
        assert!(ide.pegar());
        assert!(txt(&ide).ends_with("; desde otra app"));
        // Lo que no entra en el portapapeles del editor se dice y no se pega a medias.
        p.copiar(&vec![b'x'; BYTES_PORTAPAPELES + 1]).unwrap();
        let antes = std::string::String::from(txt(&cam));
        assert!(!cam.pegar());
        assert_eq!(cam.error_portapapeles, Some(rustgraph_portapapeles::NO_ENTRA));
        assert_eq!(txt(&cam), antes);
        let _ = std::fs::remove_dir_all(&c);
    }

    #[test]
    fn las_teclas_muertas_escriben_acentos() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "");
        e.teclado.distribucion = rustgraph_teclado::Distribucion::Latinoamerica;
        // c a n c i ´ o n, espacio, ´ b → «canción ´b»: lo que no combina no se pierde.
        for k in [46, 30, 49, 46, 23, 26, 24, 49, 57, 26, 48] {
            tecla(&mut e, k);
        }
        assert_eq!(txt(&e), "canción ´b");
    }

    #[test]
    fn escribir_y_lineas() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "");
        assert!(e.insertar(b"G0 X0\nG1 X10"));
        assert_eq!(e.total_lineas(), 2);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (2, 7));
        tecla(&mut e, codigo::ENTER);
        assert_eq!(e.total_lineas(), 3);
        assert_eq!(e.linea_cursor(), 3);
        assert!(e.modificado());
    }

    #[test]
    fn utf8_y_flechas() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "(año ñu)");
        e.ir_a(0, false);
        for _ in 0..3 {
            tecla(&mut e, codigo::DERECHA);
        }
        assert_eq!(e.cur, 4, "la ñ ocupa 2 bytes");
        tecla(&mut e, codigo::RETROCESO);
        assert_eq!(txt(&e), "(ao ñu)");
        tecla(&mut e, codigo::FIN);
        for _ in 0..3 {
            tecla(&mut e, codigo::IZQUIERDA);
        }
        tecla(&mut e, codigo::SUPRIMIR); // borra la ñ entera (2 bytes)
        assert_eq!(txt(&e), "(ao u)");
    }

    #[test]
    fn arriba_abajo_conserva_columna() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X100 Y200\nM3\nG0 Z5 F600");
        e.ir_a(9, false); // línea 1, columna 10
        tecla(&mut e, codigo::ABAJO);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (2, 3)); // M3 es corta: al final
        tecla(&mut e, codigo::ABAJO);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (3, 10)); // vuelve a la columna 10
        tecla(&mut e, codigo::ARRIBA);
        tecla(&mut e, codigo::ARRIBA);
        assert_eq!(e.cur, 9);
    }

    #[test]
    fn deshacer_rehacer_agrupa_escritura() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G0\n");
        e.ir_a(e.texto().len(), false);
        let mut t = Teclado::nuevo(rustgraph_teclado::Distribucion::Us);
        t.mayus = true;
        e.teclado = t;
        for k in [34, 2] { tecla(&mut e, k); } // "G!"
        e.teclado.mayus = false;
        tecla(&mut e, 45); // x
        assert_eq!(txt(&e), "G0\nG!x");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G0\n", "la palabra escrita se deshace de una vez");
        assert!(e.rehacer());
        assert_eq!(txt(&e), "G0\nG!x");
        assert_eq!(e.linea_cursor(), 2);
        // Reemplazar una selección se deshace como un solo paso.
        e.seleccionar_todo();
        e.insertar(b"M30");
        assert_eq!(txt(&e), "M30");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G0\nG!x");
        assert_eq!(e.total_lineas(), 2);
    }

    #[test]
    fn copiar_pegar_y_buscar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X1\nG1 X2\nG1 X3");
        assert!(e.buscar(b"X2"));
        assert_eq!(e.texto_seleccionado(), b"X2");
        assert_eq!(e.linea_cursor(), 2);
        e.teclado.ctrl = true;
        tecla(&mut e, 46); // Ctrl+C
        e.teclado.ctrl = false;
        tecla(&mut e, codigo::FIN);
        tecla(&mut e, codigo::ESPACIO);
        e.teclado.ctrl = true;
        tecla(&mut e, 47); // Ctrl+V
        e.teclado.ctrl = false;
        assert_eq!(txt(&e), "G1 X1\nG1 X2 X2\nG1 X3");
        assert!(e.buscar(b"X1"), "da la vuelta al final");
        assert_eq!(e.linea_cursor(), 1);
        assert!(!e.buscar(b"Z9"));
    }

    #[test]
    fn distribucion_latinoamericana_escribe_comentarios() {
        let mut b = vec![0u8; crate::bytes_memoria(256)];
        let mut e = editor(&mut b, "");
        e.teclado = Teclado::nuevo(rustgraph_teclado::Distribucion::Latinoamerica);
        tecla(&mut e, codigo::MAYUS_IZQ); // queda presionada hasta liberar
        e.procesar(&Evento::TeclaPresionada(codigo::MAYUS_IZQ), e.area);
        tecla(&mut e, 9); // Mayús+8 = "("
        e.procesar(&Evento::TeclaLiberada(codigo::MAYUS_IZQ), e.area);
        tecla(&mut e, 39); // ñ
        e.procesar(&Evento::TeclaPresionada(codigo::MAYUS_IZQ), e.area);
        tecla(&mut e, 10); // ")"
        assert_eq!(txt(&e), "(ñ)");
    }

    #[test]
    fn almacen_lleno_y_solo_lectura() {
        let mut b = vec![0u8; crate::bytes_memoria(8)];
        let mut e = editor(&mut b, "G0 X1");
        assert!(!e.insertar(b"2345"), "no entra");
        assert!(e.insertar(b"23"));
        assert_eq!(e.cargar(b"123456789"), Err(ErrorEditor::NoEntra { necesario: 9, capacidad: 8 }));
        e.solo_lectura = true;
        assert!(!e.insertar(b"x"));
    }

    #[test]
    fn archivo_grande_y_resaltado_centrado() {
        let mut texto = std::string::String::new();
        for i in 0..100_000 {
            texto.push_str(&std::format!("N{i} G1 X{i}\n"));
        }
        let mut b = vec![0u8; crate::bytes_memoria(texto.len() + 64)];
        let mut e = editor(&mut b, &texto);
        assert_eq!(e.total_lineas(), 100_001);
        e.resaltar_linea(Some(50_000));
        assert!(e.primera < 50_000 && 50_000 <= e.primera + e.lineas_visibles());
        let esperado = std::format!("N{} ", e.primera);
        assert_eq!(&e.texto()[e.primera_off..e.primera_off + esperado.len()], esperado.as_bytes());
        e.ir_a_linea(99_999);
        assert_eq!(e.linea_cursor(), 99_999);
        // Editar al final y deshacer no rompe el conteo.
        e.insertar(b"M30\n");
        assert_eq!(e.total_lineas(), 100_002);
        e.deshacer();
        assert_eq!(e.total_lineas(), 100_001);
    }

    #[test]
    fn resaltar_antes_de_conocer_el_area_centra_al_dibujar() {
        let mut texto = std::string::String::new();
        for i in 1..=200 {
            texto.push_str(&std::format!("N{i}\n"));
        }
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = Editor::nuevo(&mut b).unwrap();
        e.cargar(texto.as_bytes()).unwrap();
        e.resaltar_linea(Some(100));
        let (w, h) = (300u32, 220u32);
        let mut px = vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        e.dibujar(&s, &Paleta::oscura(), Rect::new(0, 0, w, h), 0);
        let vis = e.lineas_visibles();
        assert_eq!(e.primera, 99 - vis / 2, "la línea 100 queda en el medio");
    }

    #[test]
    fn clic_y_arrastre_seleccionan() {
        let mut b = vec![0u8; crate::bytes_memoria(256)];
        let mut e = editor(&mut b, "G1 X100\nG1 Y200");
        let area = e.area;
        let celda = x_columna(&e.fuente, 1);
        let x0 = area.x + e.ancho_numeros() + MARGEN;
        let y1 = area.y + MARGEN + ALTO_LINEA + 5;
        e.procesar(&Evento::MouseClick(Point2D::new(x0 + 3 * celda, area.y + MARGEN + 5)), area);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (1, 4));
        e.procesar(&Evento::MouseMove(Point2D::new(x0 + 4 * celda, y1)), area);
        e.procesar(&Evento::MouseSuelto(Point2D::new(0, 0)), area);
        assert_eq!(e.texto_seleccionado(), b"X100\nG1 Y");
        // Clic afuera: pierde el foco.
        e.procesar(&Evento::MouseClick(Point2D::new(1000, 1000)), area);
        assert!(!e.tiene_foco());
    }

    #[test]
    fn dibuja_sin_salirse_del_area() {
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = editor(&mut b, "G0 X0 (inicio)\nG1 X10 F600 ; corte\nM30");
        e.resaltar_linea(Some(2));
        let (w, h) = (500u32, 300u32);
        let mut px = vec![0x00123456u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(40, 30, 300, 120);
        e.dibujar(&s, &Paleta::oscura(), area, 0);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let dentro = area.contains(Point2D::new(x, y));
                let cambiado = px[(y as u32 * w + x as u32) as usize] != 0x00123456;
                assert!(dentro || !cambiado, "pintó fuera en ({x},{y})");
            }
        }
        // La línea en ejecución tiene el fondo de acento.
        let y = area.y + MARGEN + ALTO_LINEA + 1;
        let x = area.x + area.w as i32 - BARRA - 3;
        let p = Paleta::oscura();
        assert_eq!(px[(y as u32 * w + x as u32) as usize], s.pack(mezclar(p.acento, p.vista, 70)));
    }

    // ── Buscar y reemplazar ─────────────────────────────────────────

    const MAY: OpcionesBusqueda = OpcionesBusqueda { mayusculas: true, palabra: false, atras: false };
    const SIN_MAY: OpcionesBusqueda = OpcionesBusqueda { mayusculas: false, palabra: false, atras: false };
    const PALABRA: OpcionesBusqueda = OpcionesBusqueda { mayusculas: true, palabra: true, atras: false };

    #[test]
    fn buscar_mayusculas_y_vuelta() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10\ng1 X20\nG1 X30");
        e.ir_a(0, false);
        // Distinguiendo mayúsculas: solo las «G1».
        assert!(e.buscar_con(b"G1", MAY));
        assert_eq!(e.seleccion(), (0, 2));
        assert!(e.buscar_con(b"G1", MAY));
        assert_eq!(e.seleccion(), (14, 16));
        // Da la vuelta al final.
        assert!(e.buscar_con(b"G1", MAY));
        assert_eq!(e.seleccion(), (0, 2));
        // Sin distinguir: también la «g1».
        assert!(e.buscar_con(b"G1", SIN_MAY));
        assert_eq!(e.seleccion(), (7, 9));
        assert_eq!(e.linea_cursor(), 2);
        assert!(!e.buscar_con(b"G2", SIN_MAY));
        assert!(!e.buscar_con(b"", MAY));
        assert_eq!(e.contar(b"G1", MAY), 2);
        assert_eq!(e.contar(b"G1", SIN_MAY), 3);
    }

    #[test]
    fn buscar_palabra_entera() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "X10 X1 X1_A X1\nñX1");
        e.ir_a(0, false);
        assert_eq!(e.contar(b"X1", MAY), 5);
        // Entera: ni dentro de «X10», ni de «X1_A», ni pegada a la «ñ».
        assert_eq!(e.contar(b"X1", PALABRA), 2);
        assert!(e.buscar_con(b"X1", PALABRA));
        assert_eq!(e.seleccion(), (4, 6));
        assert!(e.buscar_con(b"X1", PALABRA));
        assert_eq!(e.seleccion(), (12, 14));
        assert!(e.buscar_con(b"X1", PALABRA));
        assert_eq!(e.seleccion(), (4, 6));
    }

    #[test]
    fn buscar_hacia_atras() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "ab ab ab");
        let atras = OpcionesBusqueda { atras: true, ..MAY };
        e.ir_a(8, false);
        assert!(e.buscar_con(b"ab", atras));
        assert_eq!(e.seleccion(), (6, 8));
        assert!(e.buscar_con(b"ab", atras));
        assert_eq!(e.seleccion(), (3, 5));
        assert!(e.buscar_con(b"ab", atras));
        assert_eq!(e.seleccion(), (0, 2));
        // Da la vuelta al principio.
        assert!(e.buscar_con(b"ab", atras));
        assert_eq!(e.seleccion(), (6, 8));
    }

    #[test]
    fn reemplazar_uno_por_uno() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "F100 F100 F100");
        e.ir_a(0, false);
        // Sin selección: solo busca la primera.
        assert!(e.reemplazar(b"F100", b"F2000", MAY));
        assert_eq!(txt(&e), "F100 F100 F100");
        assert_eq!(e.seleccion(), (0, 4));
        // Con la coincidencia seleccionada: la cambia y selecciona la siguiente.
        assert!(e.reemplazar(b"F100", b"F2000", MAY));
        assert_eq!(txt(&e), "F2000 F100 F100");
        assert_eq!(e.seleccion(), (6, 10));
        assert!(e.reemplazar(b"F100", b"F2000", MAY));
        assert_eq!(txt(&e), "F2000 F2000 F100");
        // La última: la cambia y avisa que no queda ninguna.
        assert!(!e.reemplazar(b"F100", b"F2000", MAY));
        assert_eq!(txt(&e), "F2000 F2000 F2000");
        assert!(!e.reemplazar(b"F100", b"F2000", MAY));
        assert_eq!(txt(&e), "F2000 F2000 F2000");
        // Cada reemplazo es un paso de deshacer.
        assert!(e.deshacer());
        assert_eq!(txt(&e), "F2000 F2000 F100");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "F2000 F100 F100");
        assert!(e.rehacer());
        assert_eq!(txt(&e), "F2000 F2000 F100");
    }

    #[test]
    fn reemplazar_todo_un_solo_deshacer() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X1\ng1 X2\nG1 X3");
        e.ir_a(17, false);
        assert!(e.insertar(b"(fin)"));
        let antes = "G1 X1\ng1 X2\nG1 X3(fin)";
        assert_eq!(txt(&e), antes);
        let r = e.reemplazar_todo(b"G1", b"G01", SIN_MAY);
        assert_eq!(r, Reemplazos { cuantos: 3, deshacible: true, sin_lugar: false });
        assert_eq!(txt(&e), "G01 X1\nG01 X2\nG01 X3(fin)");
        assert_eq!(e.total_lineas(), 3);
        assert!(e.deshacer());
        assert_eq!(txt(&e), antes);
        assert_eq!(e.total_lineas(), 3);
        // La escritura de antes sigue en la historia.
        assert!(e.rehacer());
        assert_eq!(txt(&e), "G01 X1\nG01 X2\nG01 X3(fin)");
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G1 X1\ng1 X2\nG1 X3");
        // Lo nuevo puede contener el patrón: no se vuelve a reemplazar.
        let r = e.reemplazar_todo(b"X", b"XX", MAY);
        assert_eq!(r.cuantos, 3);
        assert_eq!(txt(&e), "G1 XX1\ng1 XX2\nG1 XX3");
        // Borrar todas.
        let r = e.reemplazar_todo(b"\n", b"", MAY);
        assert_eq!(r.cuantos, 2);
        assert_eq!(txt(&e), "G1 XX1g1 XX2G1 XX3");
        assert_eq!(e.total_lineas(), 1);
        assert_eq!(e.linea_cursor(), 1);
    }

    #[test]
    fn reemplazar_todo_palabra_mira_el_original() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        // En el original, «-a» entera está solo al principio (la segunda va pegada a una «a»).
        let mut e = editor(&mut b, "-a-a");
        assert_eq!(e.contar(b"-a", PALABRA), 1);
        let r = e.reemplazar_todo(b"-a", b"-", PALABRA);
        // Lo nuevo no crea coincidencias que no estaban.
        assert_eq!(r.cuantos, 1);
        assert_eq!(txt(&e), "--a");
        // Y no se pierde una que sí estaba: «-» entera dos veces seguidas.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "--");
        assert_eq!(e.contar(b"-", PALABRA), 2);
        let r = e.reemplazar_todo(b"-", b"x", PALABRA);
        assert_eq!(r.cuantos, 2);
        assert_eq!(txt(&e), "xx");
    }

    #[test]
    fn reemplazar_todo_sin_lugar_en_la_historia() {
        // 200 coincidencias = 400 operaciones: más que la historia. Se hace igual y lo dice.
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut texto = std::string::String::new();
        for _ in 0..200 {
            texto.push_str("a ");
        }
        let mut e = editor(&mut b, &texto);
        assert!(e.insertar(b"z"));
        let r = e.reemplazar_todo(b"a", b"b", MAY);
        assert_eq!(r, Reemplazos { cuantos: 200, deshacible: false, sin_lugar: false });
        assert_eq!(e.contar(b"b", MAY), 200);
        assert_eq!(e.contar(b"a", MAY), 0);
        // No queda nada a medias para deshacer.
        assert!(!e.deshacer());
        // El almacén lleno: se hace lo que entra y lo dice.
        let mut b2 = vec![0u8; crate::bytes_memoria(8)];
        let mut e = editor(&mut b2, "a a a a");
        let r = e.reemplazar_todo(b"a", b"bb", MAY);
        assert!(r.sin_lugar);
        assert_eq!(r.cuantos, 1);
        assert_eq!(txt(&e), "bb a a a");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "a a a a");
    }

    #[test]
    fn escribir_sobre_seleccion_y_seguir() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "X10");
        e.ir_a(1, false);
        e.ir_a(3, true);
        assert!(e.insertar(b"2"));
        assert!(e.insertar(b"5"));
        assert_eq!(txt(&e), "X25");
        // Deshacer nunca deja un texto que no existió («X»).
        assert!(e.deshacer());
        assert_eq!(txt(&e), "X2");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "X10");
    }

    #[test]
    fn busqueda_resaltada_y_solo_lectura() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 G1");
        assert!(e.fijar_busqueda(b"G1", MAY));
        assert!(!e.fijar_busqueda(&[b'a'; MAX_PATRON + 1], MAY));
        assert!(e.fijar_busqueda(&[b'a'; MAX_PATRON], MAY));
        e.solo_lectura = true;
        assert!(!e.reemplazar(b"G1", b"G0", MAY));
        assert_eq!(e.reemplazar_todo(b"G1", b"G0", MAY).cuantos, 0);
        assert_eq!(txt(&e), "G1 G1");
    }

    #[test]
    fn todo_encendido_dibuja_dentro_y_en_su_lugar() {
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = editor(&mut b, "fn main() {\n    let x = (1);\n}\nG1 X10 ; corte");
        e.minimapa = true;
        e.margen_derecho = Some(10);
        assert!(e.marcar(1, TipoMarca::Error));
        assert!(e.marcar(2, TipoMarca::Marcador));
        e.ir_a(24, false); // junto al «(» (byte 24, columna 12 de la línea 2)
        e.resaltar_linea(Some(4));
        let (w, h) = (500u32, 300u32);
        let mut px = vec![0x00123456u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(40, 30, 400, 160);
        let p = Paleta::oscura();
        e.dibujar(&s, &p, area, 0);
        let en = |x: i32, y: i32| px[(y as u32 * w + x as u32) as usize];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                assert!(area.contains(Point2D::new(x, y)) || en(x, y) == 0x00123456, "pintó fuera en ({x},{y})");
            }
        }
        // Las marcas: el error de la línea 1 y el marcador de la 2, en su columna.
        let y1 = area.y + MARGEN + ALTO_LINEA / 2;
        assert_eq!(en(area.x + 4, y1), s.pack(p.destructivo));
        assert_eq!(en(area.x + 4, y1 + ALTO_LINEA), s.pack(p.acento));
        // El margen derecho, en la columna 10 (en una fila sin texto ahí).
        let x_texto = area.x + e.ancho_numeros() + MARGEN;
        let x_margen = x_texto + x_columna(&e.fuente, 10);
        let y_vacia = area.y + MARGEN + 6 * ALTO_LINEA;
        assert_eq!(en(x_margen, y_vacia), s.pack(mezclar(p.texto, p.vista, 30)));
        // La guía de sangría de la línea 2 (4 espacios), en la columna 0.
        let y2 = area.y + MARGEN + ALTO_LINEA + 1;
        assert_eq!(en(x_texto, y2), s.pack(mezclar(p.texto, p.vista, 28)));
        // El par de paréntesis: el borde del «(» (columna 12 de la línea 2).
        let x_par = x_texto + x_columna(&e.fuente, 12);
        assert_eq!(en(x_par, y2), s.pack(mezclar(p.acento, p.vista, 200)));
    }

    #[test]
    fn el_estado_cruza_lineas_y_se_corrige_al_editar() {
        let mut texto = std::string::String::new();
        for i in 0..2000 {
            match i {
                10 => texto.push_str("let a = 1; /* abre\n"),
                1000 => texto.push_str("cierra */ let b = 2;\n"),
                _ => texto.push_str("fn f() {}\n"),
            }
        }
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let mut e = editor(&mut b, &texto);
        e.poner_lenguaje(&lenguaje::RUST);
        assert_eq!(e.estado_en_linea(5), Estado::Normal);
        assert_eq!(e.estado_en_linea(600), Estado::Bloque(0));
        assert_eq!(e.estado_en_linea(1001), Estado::Normal);
        // Se guardaron los estados de las líneas 256, 512 y 768 (y los de más allá de 1001, no).
        assert_eq!(e.n_estados, 4);
        // Borrar el «/*» de la línea 10: lo de después ya no está en un comentario.
        let ini = e.offset_de_linea(10) + 11;
        e.ir_a(ini, false);
        e.ir_a(ini + 2, true);
        assert!(e.retroceso());
        assert_eq!(e.n_estados, 1);
        assert_eq!(e.estado_en_linea(600), Estado::Normal);
        // Deshacer lo vuelve a abrir.
        assert!(e.deshacer());
        assert_eq!(e.estado_en_linea(600), Estado::Bloque(0));
        // El G-code no cruza líneas: no guarda nada.
        e.poner_lenguaje(&lenguaje::GCODE);
        assert_eq!(e.estado_en_linea(1500), Estado::Normal);
        assert_eq!(e.n_estados, 1);
    }

    #[test]
    fn gcode_con_los_colores_del_tema() {
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = editor(&mut b, "G1 M3 X5");
        let (w, h) = (500u32, 100u32);
        let mut px = vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(0, 0, 400, 60);
        let p = Paleta::oscura();
        e.poner_foco(false);
        e.dibujar(&s, &p, area, 0);
        let esquema = p.codigo();
        let x_texto = e.ancho_numeros() + MARGEN;
        // Busca en la primera línea el color de cada palabra.
        let hay = |col0: u32, col1: u32, color| {
            let (xa, xb) = (x_texto + x_columna(&e.fuente, col0), x_texto + x_columna(&e.fuente, col1));
            (MARGEN..MARGEN + ALTO_LINEA).any(|y| (xa..xb).any(|x| px[(y as u32 * w + x as u32) as usize] == s.pack(color)))
        };
        assert!(hay(0, 2, esquema.clave), "la G con el color de las claves");
        assert!(hay(3, 5, esquema.especial), "la M con el color especial");
        assert!(hay(6, 8, esquema.normal), "la X normal");
        assert!(!hay(0, 2, esquema.especial));
        assert_eq!(esquema.clave, p.acento);
    }

    #[test]
    fn mover_el_cursor_antes_del_primer_dibujo() {
        let mut texto = std::string::String::new();
        for i in 0..100 {
            texto.push_str(&std::format!("linea {i}\n"));
        }
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = Editor::nuevo(&mut b).unwrap();
        e.cargar(texto.as_bytes()).unwrap();
        // Sin área todavía: ir a la línea 8 no corre la vista como si entrara una sola línea.
        e.ir_a_linea(8);
        assert_eq!(e.primera, 0);
        // En el primer dibujo se ajusta con el área de verdad (entra la 8: no se mueve).
        let (w, h) = (400u32, 300u32);
        let mut px = vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        e.dibujar(&s, &Paleta::oscura(), Rect::new(0, 0, w, h), 0);
        assert_eq!(e.primera, 0);
        // Y si no entra (la 80), queda a la vista.
        let mut b2 = vec![0u8; crate::bytes_memoria(4096)];
        let mut e = Editor::nuevo(&mut b2).unwrap();
        e.cargar(texto.as_bytes()).unwrap();
        e.ir_a_linea(80);
        e.dibujar(&s, &Paleta::oscura(), Rect::new(0, 0, w, h), 0);
        let vis = e.lineas_visibles();
        assert!(e.primera <= 79 && 79 < e.primera + vis);
    }
}
