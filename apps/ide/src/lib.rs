//! **El IDE de RustGraph**: un entorno para escribir programas hecho entero con la librería, sin
//! escritorio gráfico, sin memoria dinámica y sin libc.
//!
//! Etapa 1:
//! - la bienvenida: «Nuevo proyecto», «Abrir carpeta» y los proyectos recientes;
//! - la ventana de trabajo: el explorador (leído del disco a medida que se abren las carpetas),
//!   las pestañas con sus editores (cada uno con su texto, su cursor y su deshacer), y la
//!   terminal abajo, en la carpeta del proyecto;
//! - la barra de menús, la barra de estado y los diálogos (abrir carpeta, nombre del proyecto,
//!   cambios sin guardar).
//!
//! Todo lo de este archivo se prueba sin hardware. `main` abre la pantalla y la entrada, pide la
//! memoria grande ([`Memoria`]) y hace de puente con el intérprete de órdenes de la terminal.
#![no_std]

use bus::Evento;
use core::mem::MaybeUninit;
use kernel::{self as k, Errno, Ruta, TipoEntrada};
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_editor::{lenguaje, Editor};
use rustgraph_interfaz::menu::{BarraMenu, ItemMenu, Menu, ALTO_BARRA};
use rustgraph_interfaz::{AccionLanzador, Lanzador, MenuContextual};
use rustgraph_interfaz::{AccionArbol, AccionPestana, Arbol, Distribucion, Marca, ModoDialogo, NodoArbol, Pestanas, Respuesta, RespuestaDialogo, ALTO_PESTANAS};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_terminal::{medida_para, Celda, Terminal};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

// ── Tamaños ──────────────────────────────────────────────────────────

/// Archivos abiertos a la vez (una pestaña y un editor cada uno).
pub const MAX_ARCHIVOS: usize = 8;
/// Lo más grande que se abre (4 MB por archivo).
pub const BYTES_ARCHIVO: usize = 4 << 20;
/// La memoria de cada editor: el texto de un archivo más la fija del editor (historia y
/// portapapeles).
pub const BYTES_EDITOR: usize = rustgraph_editor::bytes_memoria(BYTES_ARCHIVO);
const _: () = assert!(BYTES_EDITOR > rustgraph_editor::MEMORIA_FIJA);
/// Nodos y bytes de nombres del explorador.
pub const MAX_NODOS: usize = 16 * 1024;
pub const BYTES_NOMBRES: usize = 1 << 20;
/// La terminal: hasta 400 columnas por 150 filas, con 5000 filas de historial.
pub const TERMINAL_COLUMNAS: u16 = 400;
pub const TERMINAL_FILAS: u16 = 150;
pub const TERMINAL_HISTORIAL: u32 = 5000;
/// Proyectos recientes que se recuerdan.
pub const MAX_RECIENTES: usize = 8;
/// Entradas de una carpeta que se listan (las de más se dicen).
const MAX_ENTRADAS: usize = 2048;
/// Alto del título «EXPLORADOR».
const ALTO_TITULO_EXPLORADOR: u32 = 28;
/// Alto de la barra de estado.
const ALTO_ESTADO: u32 = 28;

/// Celdas de la terminal (para que `main` las pida).
pub const CELDAS_TERMINAL: usize = rustgraph_terminal::celdas_memoria(TERMINAL_COLUMNAS, TERMINAL_FILAS, TERMINAL_HISTORIAL);

/// La memoria grande: la da `main` (mmap) o las pruebas. Las ranuras de los editores y el
/// diálogo de archivos se arman adentro (son estructuras grandes que no van en la app).
pub struct Memoria {
    /// `MAX_ARCHIVOS` ranuras para los editores.
    pub editores: &'static mut [MaybeUninit<Editor<'static>>],
    /// `MAX_ARCHIVOS × BYTES_EDITOR` bytes: la memoria de cada editor (su texto y su historia).
    pub textos: &'static mut [u8],
    /// `BYTES_ARCHIVO` bytes para leer del disco.
    pub lectura: &'static mut [u8],
    /// El explorador: `MAX_NODOS` nodos y `BYTES_NOMBRES` bytes de nombres.
    pub nodos: &'static mut [NodoArbol],
    pub nombres: &'static mut [u8],
    /// Las celdas de la terminal (`CELDAS_TERMINAL`).
    pub celdas: &'static mut [Celda],
    /// Lugar para el diálogo de archivos.
    pub archivos: &'static mut MaybeUninit<DialogoArchivo<'static>>,
    /// Los nombres que lista el diálogo de archivos (`archivos::BANCO_NOMBRES`).
    pub archivos_nombres: &'static mut [u8],
    /// Sus renglones (`archivos::MAX_ENTRADAS`).
    pub archivos_entradas: &'static mut [rustgraph_interfaz::archivos::Entrada],
    /// `BYTES_GIT` bytes para la salida de git.
    pub git: &'static mut [u8],
    /// El índice para completar: `indice::MAX_ENTRADAS` entradas y `indice::BYTES_INDICE` bytes.
    pub indice_entradas: &'static mut [indice::Entrada],
    pub indice_banco: &'static mut [u8],
    /// La búsqueda en el proyecto: `busqueda::MAX_FILAS` filas y `busqueda::BYTES_BUSQUEDA` bytes.
    pub busqueda_filas: &'static mut [busqueda::Fila],
    pub busqueda_banco: &'static mut [u8],
    /// La IA local: `ia::BYTES_IA` bytes (el pedido, la línea que se lee y la conversación).
    pub ia: &'static mut [u8],
}

// ── Menús ────────────────────────────────────────────────────────────

pub mod id {
    pub const NUEVO_PROYECTO: u16 = 1;
    pub const ABRIR_CARPETA: u16 = 2;
    pub const GUARDAR: u16 = 3;
    pub const GUARDAR_TODO: u16 = 4;
    pub const CERRAR_PESTANA: u16 = 5;
    pub const CERRAR_PROYECTO: u16 = 6;
    pub const SALIR: u16 = 7;
    pub const VER_EXPLORADOR: u16 = 20;
    pub const VER_TERMINAL: u16 = 21;
    pub const VER_MINIMAPA: u16 = 22;
    pub const TEMA: u16 = 23;
    pub const BUSCAR_PROYECTO: u16 = 24;
    pub const ORDENES: u16 = 25;
    pub const IA_PREGUNTAR: u16 = 60;
    pub const IA_EXPLICAR: u16 = 61;
    pub const IA_REVISAR: u16 = 62;
    pub const IA_INSERTAR: u16 = 63;
    pub const IA_NUEVA: u16 = 64;
    pub const IA_MODELO: u16 = 65;
    pub const NUEVO_ARCHIVO: u16 = 30;
    pub const NUEVA_CARPETA: u16 = 31;
    pub const RENOMBRAR: u16 = 32;
    pub const ELIMINAR: u16 = 33;
    pub const COPIAR: u16 = 34;
    pub const PEGAR: u16 = 35;
    pub const ATAJOS: u16 = 40;
    pub const ACERCA: u16 = 41;
    pub const GIT_INICIAR: u16 = 50;
    pub const GIT_ACTUALIZAR: u16 = 51;
    pub const GIT_CONFIRMAR: u16 = 52;
    pub const GIT_SUBIR: u16 = 53;
    pub const GIT_BAJAR: u16 = 54;
}

const MENU_ARCHIVO: &[ItemMenu] = &[
    ItemMenu::nuevo("Nuevo proyecto…", "Ctrl+Mayús+N", id::NUEVO_PROYECTO),
    ItemMenu::nuevo("Abrir carpeta…", "Ctrl+O", id::ABRIR_CARPETA),
    ItemMenu::nuevo("Guardar", "Ctrl+S", id::GUARDAR).con_separador(),
    ItemMenu::nuevo("Guardar todo", "Ctrl+Mayús+S", id::GUARDAR_TODO),
    ItemMenu::nuevo("Cerrar pestaña", "Ctrl+W", id::CERRAR_PESTANA).con_separador(),
    ItemMenu::nuevo("Cerrar proyecto", "", id::CERRAR_PROYECTO),
    ItemMenu::nuevo("Salir", "Ctrl+Q", id::SALIR).con_separador(),
];
const MENU_VER: &[ItemMenu] = &[
    ItemMenu::nuevo("Explorador", "Ctrl+B", id::VER_EXPLORADOR),
    ItemMenu::nuevo("Buscar en el proyecto", "Ctrl+Mayús+F", id::BUSCAR_PROYECTO),
    ItemMenu::nuevo("Todas las órdenes…", "Ctrl+Mayús+P", id::ORDENES),
    ItemMenu::nuevo("Terminal", "Ctrl+J", id::VER_TERMINAL),
    ItemMenu::nuevo("Minimapa", "", id::VER_MINIMAPA),
    ItemMenu::nuevo("Tema claro / oscuro", "", id::TEMA).con_separador(),
];
const MENU_IA: &[ItemMenu] = &[
    ItemMenu::nuevo("Preguntar a la IA", "Ctrl+Mayús+I", id::IA_PREGUNTAR),
    ItemMenu::nuevo("Explicar lo elegido", "", id::IA_EXPLICAR),
    ItemMenu::nuevo("Revisar lo elegido con la norma", "", id::IA_REVISAR),
    ItemMenu::nuevo("Insertar el código de la respuesta", "", id::IA_INSERTAR).con_separador(),
    ItemMenu::nuevo("Conversación nueva", "", id::IA_NUEVA),
    ItemMenu::nuevo("Cambiar de modelo", "", id::IA_MODELO),
];
const MENU_GIT: &[ItemMenu] = &[
    ItemMenu::nuevo("Confirmar cambios (commit)…", "Ctrl+Mayús+G", id::GIT_CONFIRMAR),
    ItemMenu::nuevo("Subir (push)…", "Ctrl+Mayús+U", id::GIT_SUBIR),
    ItemMenu::nuevo("Bajar (pull)…", "", id::GIT_BAJAR),
    ItemMenu::nuevo("Actualizar estado", "F5", id::GIT_ACTUALIZAR).con_separador(),
    ItemMenu::nuevo("Iniciar repositorio", "", id::GIT_INICIAR),
];
const MENU_AYUDA: &[ItemMenu] = &[ItemMenu::nuevo("Atajos de teclado", "F1", id::ATAJOS), ItemMenu::nuevo("Acerca del IDE", "", id::ACERCA)];
const MENUS: &[Menu] = &[
    Menu { titulo: "Archivo", items: MENU_ARCHIVO },
    Menu { titulo: "Ver", items: MENU_VER },
    Menu { titulo: "Git", items: MENU_GIT },
    Menu { titulo: "IA", items: MENU_IA },
    Menu { titulo: "Ayuda", items: MENU_AYUDA },
];

/// Una ranura de editor (para que `main` pida su lugar).
pub type EditorRanura = Editor<'static>;
pub use rustgraph_interfaz::DialogoArchivo;

/// El menú del botón derecho en el explorador.
const MENU_EXPLORADOR: &[ItemMenu] = &[
    ItemMenu::nuevo("Nuevo archivo", "", id::NUEVO_ARCHIVO),
    ItemMenu::nuevo("Nueva carpeta", "", id::NUEVA_CARPETA),
    ItemMenu::nuevo("Renombrar", "F2", id::RENOMBRAR).con_separador(),
    ItemMenu::nuevo("Eliminar", "Supr", id::ELIMINAR),
    ItemMenu::nuevo("Copiar", "Ctrl+C", id::COPIAR).con_separador(),
    ItemMenu::nuevo("Pegar", "Ctrl+V", id::PEGAR),
];

/// Los lenguajes que el editor reconoce por la extensión.
const LENGUAJES: &[&lenguaje::Lenguaje] = &[&indice::RUST_LINCAT, &lenguaje::TOML, &lenguaje::GCODE, &lenguaje::CODIGO_W, &lenguaje::TEXTO];

// ── Paneles de la ventana de trabajo ────────────────────────────────

const EXPLORADOR: u16 = 1;
const EDITOR: u16 = 2;
const TERMINAL: u16 = 3;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pantalla {
    Bienvenida,
    Trabajo,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Foco {
    Explorador,
    Editor,
    Terminal,
}

/// Lo que espera la respuesta de un diálogo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Pendiente {
    Nada,
    /// Cerrar la pestaña del editor `ranura`, que tiene cambios.
    CerrarCambios(usize),
    /// Antes de salir o de cambiar de proyecto: hay cambios sin guardar.
    SalirCambios,
    CambiarProyecto,
    CerrarProyecto,
    /// El explorador: el nombre del archivo o la carpeta nueva dentro del nodo carpeta.
    NuevoArchivo(u16),
    NuevaCarpeta(u16),
    /// El nombre nuevo del nodo.
    Renombrar(u16),
    /// Confirmar mandar el nodo a la papelera.
    Eliminar(u16),
    /// Confirmar reemplazar lo encontrado en el proyecto.
    ReemplazarProyecto,
}

/// Lo que muestra el panel de abajo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Abajo {
    Terminal,
    Ia,
}

/// Qué se le pidió a la IA.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PedidoIa {
    Chat,
    Modelos,
}

/// Cuántos modelos se recuerdan y lo más largo de un nombre.
pub const MAX_MODELOS: usize = 16;
pub const LARGO_MODELO: usize = 64;

/// Lo que muestra el panel de la izquierda.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lateral {
    Explorador,
    Buscar,
}

/// Para qué se abrió el diálogo de archivos.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum PedidoCarpeta {
    Abrir,
    DondeCrear,
}

/// El IDE.
pub struct App {
    w: u32,
    h: u32,
    pub paleta: Paleta,
    pub pantalla: Pantalla,
    barra: BarraMenu,
    dist: Distribucion,
    ver_explorador: bool,
    ver_terminal: bool,
    arbol: Arbol<'static>,
    editores: &'static mut [Editor<'static>],
    /// La ruta de cada ranura de editor (None = libre).
    rutas: [Option<Ruta>; MAX_ARCHIVOS],
    pestanas: Pestanas,
    terminal: Terminal<'static>,
    lectura: &'static mut [u8],
    /// La carpeta del proyecto abierto.
    proyecto: Option<Ruta>,
    recientes: [Option<Ruta>; MAX_RECIENTES],
    recientes_cambiados: bool,
    dialogos: dialogos::Dialogos,
    pendiente: Pendiente,
    archivos: &'static mut DialogoArchivo<'static>,
    archivos_abierto: bool,
    pedido_carpeta: PedidoCarpeta,
    /// El formulario «Nuevo proyecto».
    form: nuevo::FormNuevo,
    /// El menú del botón derecho en el explorador, y sobre qué nodo se abrió.
    menu: MenuContextual,
    menu_nodo: Option<u16>,
    /// Lo copiado en el explorador (para pegar).
    copiado: Option<Ruta>,
    /// El proyecto a abrir después de resolver los cambios sin guardar.
    proyecto_siguiente: Option<Ruta>,
    pub foco: Foco,
    teclado: Teclado,
    /// El estado de git del proyecto, y la orden que lo trae (la corre `main`).
    git: git::Git,
    /// Lo público del proyecto, para completar (se arma con el primer estado de git y al
    /// guardar un `.rs`).
    indice: indice::Indice,
    indice_pedido: bool,
    /// El panel de la izquierda: el explorador o la búsqueda en el proyecto.
    pub lateral: Lateral,
    busqueda: busqueda::Busqueda,
    panel_buscar: panel_buscar::PanelBuscar,
    /// Las carpetas vigiladas (lo hecho afuera aparece solo).
    vigilancia: vigilancia::Vigilancia,
    /// El panel de abajo: la terminal o la IA.
    pub abajo: Abajo,
    /// La IA local: el panel, la conversación, el pedido (que lanza `main`) y lo que se lee.
    panel_ia: panel_ia::PanelIa,
    conversacion: conversacion::Conversacion,
    pedido_ia: &'static mut [u8],
    n_pedido_ia: usize,
    lector_ia: ia::Lector<'static>,
    /// El pedido que espera a `main` y el que está corriendo.
    ia_pendiente: Option<PedidoIa>,
    ia_corriendo: Option<PedidoIa>,
    ia_cortar: bool,
    ia_error: bool,
    /// Los modelos instalados y el elegido (se guarda: `main` lo toma cuando cambia).
    modelos: [[u8; LARGO_MODELO]; MAX_MODELOS],
    largo_modelos: [u8; MAX_MODELOS],
    n_modelos: usize,
    modelo: [u8; LARGO_MODELO],
    n_modelo: usize,
    modelo_cambiado: bool,
    git_pedido: bool,
    git_corriendo: bool,
    /// Lo que llega es de otro proyecto (se cambió mientras corría): no se usa.
    git_descartar: bool,
    git_ultimo: u64,
    /// Ya se miró git en este proyecto (para decir «sin git» y no nada).
    git_visto: bool,
    /// Una orden de git pedida desde el menú (la corre `main`), y lo que va saliendo.
    tarea: Option<git::Tarea>,
    tarea_corriendo: bool,
    tarea_salida: [u8; 2048],
    tarea_n: usize,
    ultima_salida_tarea: usize,
    raton: Point2D,
    /// Inicio de la carpeta personal (para el diálogo).
    inicio: Option<Ruta>,
    /// Un aviso en la barra de estado.
    aviso: &'static str,
    aviso_error: bool,
    /// El porqué de una falla (la línea de git), después del aviso.
    detalle: [u8; 200],
    n_detalle: usize,
    /// El formulario de git (confirmar, subir, bajar).
    form_git: form_git::FormGit,
    /// El lanzador de órdenes (Ctrl+Mayús+P): las de los menús, buscadas por su nombre.
    lanzador: Lanzador,
    /// El mensaje del commit pedido (va a la orden como `$2`), terminado en 0.
    texto_tarea: [u8; 260],
    sucio: bool,
    parpadeo: u64,
    salir: bool,
    pedido_shell: bool,
    tamano_terminal: (u16, u16),
    tamano_cambiado: bool,
}

/// La marca `m` en todo lo que está dentro de `nodo` (lo ya leído del disco).
fn marcar_adentro(arbol: &mut Arbol<'static>, nodo: u16, m: Marca) {
    // Sin recursión: una pila fija (el árbol no pasa de `MAX_NODOS`; lo que no entra, sin marca).
    let mut pila = [0u16; 256];
    let mut n = 1;
    pila[0] = nodo;
    while n > 0 {
        n -= 1;
        let x = pila[n];
        // Los hijos primero a una lista (marcarlos cambia el árbol).
        let mut hijos = [0u16; 512];
        let mut k = 0;
        for c in arbol.hijos(x) {
            if k < hijos.len() {
                hijos[k] = c;
                k += 1;
            }
        }
        for &c in &hijos[..k] {
            arbol.marcar(c, m);
            if n < pila.len() && arbol.nodo(c).is_some_and(|x| x.carpeta) {
                pila[n] = c;
                n += 1;
            }
        }
    }
}

/// El nombre (lo de después de la última `/`).
fn nombre_de(ruta: &[u8]) -> &[u8] {
    let r = ruta.strip_suffix(b"/").unwrap_or(ruta);
    match r.iter().rposition(|&c| c == b'/') {
        Some(i) => &r[i + 1..],
        None => r,
    }
}

/// El ícono de un archivo del explorador: un cangrejo para los de Rust.
fn icono_archivo(nombre: &[u8], carpeta: bool) -> Option<Icono> {
    (!carpeta && nombre.ends_with(b".rs")).then_some(Icono::Cangrejo)
}

/// Ancho del cangrejo a la izquierda de la barra de menús.
const ANCHO_LOGO: u32 = 48;

/// La paleta del IDE: la de la librería con el acento naranja.
pub fn paleta(oscura: bool) -> Paleta {
    // El naranja de LINCAT ya es el acento de las dos paletas.
    if oscura { Paleta::oscura() } else { Paleta::clara() }
}

/// Un nombre de archivo o carpeta aceptable: no vacío, sin «/» ni ceros, y no «.» ni «..».
fn nombre_valido(n: &[u8]) -> bool {
    !n.is_empty() && n != b"." && n != b".." && !n.contains(&b'/') && !n.contains(&0)
}

/// Hasta `max` bytes de `t` alrededor de `pos`, cortados en principios de línea.
fn ventana(t: &[u8], pos: usize, max: usize) -> &[u8] {
    if t.len() <= max {
        return t;
    }
    let pos = pos.min(t.len());
    let mut ini = pos.saturating_sub(max / 2);
    let fin = (ini + max).min(t.len());
    ini = fin.saturating_sub(max);
    // Desde el principio de una línea entera, hasta el final de una línea.
    let ini = if ini == 0 { 0 } else { t[ini..fin].iter().position(|&c| c == b'\n').map_or(ini, |k| ini + k + 1) };
    let fin = if fin == t.len() { fin } else { t[ini..fin].iter().rposition(|&c| c == b'\n').map_or(fin, |k| ini + k + 1) };
    &t[ini..fin]
}

fn texto_de(b: &[u8]) -> &str {
    core::str::from_utf8(b).unwrap_or("?")
}

impl App {
    /// Arma el IDE en la memoria `m`. `inicio`: la carpeta personal ($HOME), para el diálogo.
    pub fn nueva(w: u32, h: u32, m: Memoria, inicio: Option<&[u8]>) -> App {
        // Las ranuras de los editores, cada una con su parte del texto.
        let n = m.editores.len().min(MAX_ARCHIVOS).min(m.textos.len() / BYTES_EDITOR);
        let mut resto: &'static mut [u8] = m.textos;
        for ranura in m.editores[..n].iter_mut() {
            let (texto, r) = resto.split_at_mut(BYTES_EDITOR);
            resto = r;
            // BYTES_EDITOR pasa de MEMORIA_FIJA (comprobado al compilar): siempre alcanza.
            let Ok(mut e) = Editor::nuevo(texto) else { unreachable!() };
            e.poner_lenguaje(&lenguaje::TEXTO);
            ranura.write(e);
        }
        // La memoria de la IA: el pedido, la línea que se lee y la conversación.
        let (pedido_ia, resto_ia) = m.ia.split_at_mut(ia::BYTES_PEDIDO.min(m.ia.len()));
        let (linea_ia, conv_ia) = resto_ia.split_at_mut(ia::MAX_LINEA.min(resto_ia.len()));
        // SAFETY: las `n` primeras ranuras quedaron inicializadas arriba.
        let editores: &'static mut [Editor<'static>] = unsafe { core::slice::from_raw_parts_mut(m.editores.as_mut_ptr() as *mut Editor<'static>, n) };
        let archivos = m.archivos.write(DialogoArchivo::nuevo(ModoDialogo::Carpeta, "Abrir carpeta de proyecto", m.archivos_nombres, m.archivos_entradas));
        // Los lugares rápidos del diálogo: la carpeta personal, el escritorio y la raíz.
        if let Some(i) = inicio {
            archivos.agregar_lugar("Inicio", i);
            for (nombre, sub) in [("Escritorio", &b"Escritorio"[..]), ("Documentos", b"Documentos")] {
                if let Ok(mut r) = Ruta::de(i) {
                    if r.unir(sub).is_ok() && k::estado(r.con_cero()).is_ok() {
                        archivos.agregar_lugar(nombre, r.como_bytes());
                    }
                }
            }
        }
        archivos.agregar_lugar("Raíz", b"/");
        let mut terminal = Terminal::nueva(m.celdas, 80, 24).unwrap_or_else(|_| panic!("la terminal necesita al menos 80 × 24 celdas"));
        terminal.foco = false;
        let mut dist = Distribucion::con_panel(EDITOR);
        dist.dividir(EDITOR, EXPLORADOR, true, 220, false);
        dist.dividir(EDITOR, TERMINAL, false, 700, true);
        App {
            w,
            h,
            paleta: paleta(true),
            git: git::Git::nuevo(m.git),
            indice: indice::Indice::nuevo(m.indice_entradas, m.indice_banco),
            indice_pedido: false,
            lateral: Lateral::Explorador,
            busqueda: busqueda::Busqueda::nueva(m.busqueda_filas, m.busqueda_banco),
            panel_buscar: panel_buscar::PanelBuscar::nuevo(),
            vigilancia: vigilancia::Vigilancia::nueva(),
            abajo: Abajo::Terminal,
            panel_ia: panel_ia::PanelIa::nuevo(Rect::new(0, 0, w, h)),
            conversacion: conversacion::Conversacion::nueva(conv_ia),
            pedido_ia,
            n_pedido_ia: 0,
            lector_ia: ia::Lector::nuevo(linea_ia),
            ia_pendiente: None,
            ia_corriendo: None,
            ia_cortar: false,
            ia_error: false,
            modelos: [[0; LARGO_MODELO]; MAX_MODELOS],
            largo_modelos: [0; MAX_MODELOS],
            n_modelos: 0,
            modelo: {
                let mut m = [0u8; LARGO_MODELO];
                m[..ia::MODELO_INICIAL.len()].copy_from_slice(ia::MODELO_INICIAL.as_bytes());
                m
            },
            n_modelo: ia::MODELO_INICIAL.len(),
            modelo_cambiado: false,
            git_pedido: false,
            git_corriendo: false,
            git_descartar: false,
            git_ultimo: 0,
            git_visto: false,
            tarea: None,
            tarea_corriendo: false,
            tarea_salida: [0; 2048],
            tarea_n: 0,
            ultima_salida_tarea: 0,
            pantalla: Pantalla::Bienvenida,
            barra: BarraMenu::nueva(MENUS),
            dist,
            ver_explorador: true,
            ver_terminal: true,
            arbol: {
                let mut a = Arbol::nuevo(m.nodos, m.nombres);
                a.icono_de = Some(icono_archivo);
                a.un_clic = true;
                a
            },
            editores,
            rutas: [const { None }; MAX_ARCHIVOS],
            pestanas: Pestanas::nuevas(),
            terminal,
            lectura: m.lectura,
            proyecto: None,
            recientes: [const { None }; MAX_RECIENTES],
            recientes_cambiados: false,
            dialogos: dialogos::Dialogos::nuevo(),
            pendiente: Pendiente::Nada,
            archivos,
            archivos_abierto: false,
            pedido_carpeta: PedidoCarpeta::Abrir,
            form: nuevo::FormNuevo::nuevo(),
            menu: MenuContextual::nuevo(),
            menu_nodo: None,
            copiado: None,
            proyecto_siguiente: None,
            foco: Foco::Editor,
            teclado: Teclado::default(),
            raton: Point2D::new(w as i32 / 2, h as i32 / 2),
            inicio: inicio.and_then(|i| Ruta::de(i).ok()),
            aviso: "",
            aviso_error: false,
            detalle: [0; 200],
            n_detalle: 0,
            form_git: form_git::FormGit::nuevo(),
            lanzador: Lanzador::nuevo(),
            texto_tarea: [0; 260],
            sucio: true,
            parpadeo: u64::MAX,
            salir: false,
            pedido_shell: false,
            tamano_terminal: (80, 24),
            tamano_cambiado: false,
        }
    }

    // ── Lo que pide `main` ──────────────────────────────────────────

    pub const fn quiere_salir(&self) -> bool {
        self.salir
    }

    pub const fn cursor(&self) -> Point2D {
        self.raton
    }

    /// La carpeta del proyecto abierto.
    pub fn proyecto(&self) -> Option<&[u8]> {
        self.proyecto.as_ref().map(|r| r.como_bytes())
    }

    /// ¿Hay que (re)lanzar el intérprete de la terminal en la carpeta del proyecto? Lo deja en no.
    pub fn tomar_pedido_shell(&mut self) -> bool {
        core::mem::take(&mut self.pedido_shell)
    }

    /// Lo que salió del programa de la terminal.
    pub fn recibir_terminal(&mut self, datos: &[u8]) {
        if !datos.is_empty() {
            self.terminal.recibir(datos);
            self.sucio = true;
        }
    }

    /// Lo que hay que mandarle al programa de la terminal; después, [`terminal_enviado`].
    pub fn terminal_para_enviar(&self) -> &[u8] {
        self.terminal.para_enviar()
    }

    pub fn terminal_enviado(&mut self, n: usize) {
        self.terminal.enviado(n);
    }

    /// El tamaño nuevo de la terminal (columnas, filas), si cambió desde la última vez.
    pub fn tomar_tamano_terminal(&mut self) -> Option<(u16, u16)> {
        core::mem::take(&mut self.tamano_cambiado).then_some(self.tamano_terminal)
    }

    /// El portapapeles compartido con las otras apps (lo da `main`).
    pub fn usar_portapapeles(&mut self, p: &'static rustgraph_portapapeles::Portapapeles) {
        for e in self.editores.iter_mut() {
            e.compartido = Some(p);
        }
        self.terminal.compartido = Some(p);
    }

    /// ¿Hay que correr la orden de git ([`git::ORDEN_ESTADO`]) en la carpeta del proyecto? Sí
    /// si alguien lo pidió (abrir, guardar, crear…) o pasó [`git::PERIODO_GIT_NS`]. Al decir
    /// que sí, la da por empezada: `main` pasa lo que sale a [`recibir_git`](Self::recibir_git)
    /// y al terminar llama a [`git_terminado`](Self::git_terminado).
    pub fn pedido_git(&mut self, ahora_ns: u64) -> bool {
        if self.proyecto.is_none() || self.git_corriendo {
            return false;
        }
        let toca = self.git_ultimo == 0 || ahora_ns.saturating_sub(self.git_ultimo) >= git::PERIODO_GIT_NS;
        if !self.git_pedido && !toca {
            return false;
        }
        self.git_pedido = false;
        self.git_corriendo = true;
        self.git_ultimo = ahora_ns.max(1);
        self.git.empezar();
        true
    }

    /// Lo que salió de la orden de git.
    pub fn recibir_git(&mut self, datos: &[u8]) {
        if !self.git_descartar {
            self.git.recibir(datos);
        }
    }

    /// Terminó la orden de git: `ok` si salió bien (código 0).
    pub fn git_terminado(&mut self, ok: bool) {
        self.git_corriendo = false;
        if core::mem::take(&mut self.git_descartar) {
            self.git_pedido = true;
            return;
        }
        let antes = self.git_visto;
        self.git_visto = true;
        if self.git.terminado(ok) || !antes {
            self.marcar_git();
        }
        if core::mem::take(&mut self.indice_pedido) {
            self.armar_indice();
        }
    }

    /// Arma el índice para completar: lo público de cada `.rs` del proyecto, sin lo que git
    /// ignora (por eso se arma después de mirar git).
    fn armar_indice(&mut self) {
        let Some(raiz) = self.proyecto.as_ref() else { return };
        let git = &self.git;
        self.indice.anotar_carpeta(raiz.como_bytes(), self.lectura, &mut |rel| es_ignorado(git, rel));
    }

    /// Cuántas palabras tiene el índice para completar, y si quedó algo afuera.
    pub fn indice(&self) -> (usize, bool) {
        (self.indice.cantidad(), self.indice.cortado)
    }

    /// Una orden de git pedida desde el menú, para que `main` la corra en la carpeta del
    /// proyecto (con los errores mezclados en la salida). La da por empezada.
    pub fn tomar_tarea(&mut self) -> Option<git::Tarea> {
        if self.tarea_corriendo || self.proyecto.is_none() {
            return None;
        }
        let t = self.tarea.take()?;
        self.tarea_corriendo = true;
        self.tarea_n = 0;
        Some(t)
    }

    /// Lo que salió de la orden (se guarda lo primero que entra).
    pub fn recibir_tarea(&mut self, datos: &[u8]) {
        let entra = datos.len().min(self.tarea_salida.len() - self.tarea_n);
        self.tarea_salida[self.tarea_n..self.tarea_n + entra].copy_from_slice(&datos[..entra]);
        self.tarea_n += entra;
    }

    /// Terminó la orden: lo dice en la barra de estado y vuelve a mirar git (y la carpeta del
    /// proyecto, por lo que la orden haya creado).
    pub fn tarea_terminada(&mut self, t: git::Tarea, ok: bool) {
        self.tarea_corriendo = false;
        self.form_git.olvidar_clave();
        self.avisar(if ok { t.hecho() } else { t.fallo() }, !ok);
        self.ultima_salida_tarea = self.tarea_n;
        if !ok {
            let l = git::por_que(&self.tarea_salida[..self.tarea_n]);
            // Cortado en un límite de carácter.
            let mut n = l.len().min(self.detalle.len());
            while n > 0 && core::str::from_utf8(&l[..n]).is_err() {
                n -= 1;
            }
            self.detalle[..n].copy_from_slice(&l[..n]);
            self.n_detalle = n;
        }
        if self.proyecto.is_some() {
            self.recargar_carpeta(0);
        }
        self.pedir_git();
    }

    /// El texto de la tarea que tomó `main` (el mensaje del commit, terminado en 0).
    pub fn texto_tarea(&self) -> &[u8] {
        let n = self.texto_tarea.iter().position(|&c| c == 0).unwrap_or(0);
        &self.texto_tarea[..=n]
    }

    /// Copia la clave del remoto para la tarea en `b` (vacía si no hay) y devuelve cuántos bytes
    /// son. `main` la usa al lanzar, la borra de `b` y enseguida llama a
    /// [`olvidar_clave`](Self::olvidar_clave).
    pub fn clave_tarea(&self, b: &mut [u8]) -> usize {
        self.form_git.clave_en(b)
    }

    /// Borra la clave de la memoria.
    pub fn olvidar_clave(&mut self) {
        self.form_git.olvidar_clave();
    }

    /// Lo que dijo la última orden (para ver por qué falló).
    pub fn salida_tarea(&self) -> &[u8] {
        &self.tarea_salida[..self.ultima_salida_tarea]
    }

    /// Los ítems del menú Git, según haya repositorio o no.
    fn habilitar_menus(&mut self) {
        let hay = self.proyecto.is_some();
        // Los ítems son de la barra del IDE: si uno faltara, las pruebas en debug lo dicen.
        let mut todos = self.barra.fijar_habilitado(id::GIT_INICIAR, hay && self.git_visto && !self.git.es_repo && !self.tarea_corriendo);
        todos &= self.barra.fijar_habilitado(id::GIT_ACTUALIZAR, hay);
        let repo = hay && self.git.es_repo && !self.tarea_corriendo;
        for i in [id::GIT_CONFIRMAR, id::GIT_SUBIR, id::GIT_BAJAR] {
            todos &= self.barra.fijar_habilitado(i, repo);
        }
        debug_assert!(todos, "un ítem de git no está en la barra del IDE");
    }

    /// Al cambiar de proyecto: lo de git era del otro (si la orden sigue corriendo, lo que traiga
    /// no se usa) y se pide de nuevo.
    fn olvidar_git(&mut self) {
        if self.git_corriendo {
            self.git_descartar = true;
        }
        self.git.terminado(false);
        self.git_pedido = true;
        self.git_visto = false;
        self.indice.vaciar();
        self.indice_pedido = true;
    }

    /// Pide mirar git otra vez (después de guardar, crear, renombrar…).
    fn pedir_git(&mut self) {
        self.git_pedido = true;
    }

    /// Pone en el explorador el estado de git: cada archivo con su letra y su color, y cada
    /// carpeta con el color del cambio más pesado que tiene adentro (con un punto). Lo que no
    /// se leyó todavía del disco marca a la carpeta más honda que sí se leyó.
    fn marcar_git(&mut self) {
        self.arbol.quitar_marcas();
        self.sucio = true;
        if self.proyecto.is_none() {
            return;
        }
        let (git, arbol, p) = (&self.git, &mut self.arbol, &self.paleta);
        let color = |e: git::EstadoArchivo| match e {
            git::EstadoArchivo::Cambiado => Rgb::new(226, 192, 100),
            git::EstadoArchivo::SinSeguir | git::EstadoArchivo::Agregado | git::EstadoArchivo::Renombrado => Rgb::new(120, 200, 140),
            git::EstadoArchivo::Borrado | git::EstadoArchivo::Conflicto => p.destructivo,
            git::EstadoArchivo::Ignorado => p.texto_tenue,
        };
        // El peso de la marca que ya tiene una carpeta (por su color).
        let peso_de = |m: Marca| -> u8 {
            [git::EstadoArchivo::Conflicto, git::EstadoArchivo::Cambiado, git::EstadoArchivo::Borrado, git::EstadoArchivo::SinSeguir]
                .into_iter()
                .find(|&e| m.letra == '•' && m.color == Some(color(e)))
                .map_or(0, |e| e.peso())
        };
        git.recorrer(|ruta, estado| {
            let carpeta_entera = ruta.ends_with(b"/");
            let ruta = ruta.strip_suffix(b"/").unwrap_or(ruta);
            let mut nodo = 0u16;
            let mut entero = true;
            let mut camino = [0u16; 64];
            let mut n = 0;
            for parte in ruta.split(|&c| c == b'/') {
                match arbol.hijo_llamado(nodo, parte) {
                    Some(h) => {
                        if n < camino.len() {
                            camino[n] = nodo;
                            n += 1;
                        }
                        nodo = h;
                    }
                    None => {
                        entero = false;
                        break;
                    }
                }
            }
            let marca = Marca { letra: estado.letra(), color: Some(color(estado)) };
            let punto = Marca { letra: '•', color: Some(color(estado)) };
            if entero {
                arbol.marcar(nodo, marca);
                // Una carpeta entera (sin seguir o ignorada): todo lo de adentro igual.
                if carpeta_entera {
                    marcar_adentro(arbol, nodo, marca);
                }
            } else if estado != git::EstadoArchivo::Ignorado && peso_de(arbol.nodo(nodo).map_or(Marca::NINGUNA, |x| x.marca)) < estado.peso() && nodo != 0 {
                arbol.marcar(nodo, punto);
            }
            // Las carpetas de arriba (menos la raíz), con el más pesado.
            if estado != git::EstadoArchivo::Ignorado {
                for &c in camino[..n].iter().filter(|&&c| c != 0) {
                    if peso_de(arbol.nodo(c).map_or(Marca::NINGUNA, |x| x.marca)) < estado.peso() && arbol.nodo(c).is_some_and(|x| x.marca.letra == '\0' || x.marca.letra == '•') {
                        arbol.marcar(c, punto);
                    }
                }
            }
        });
    }

    /// La distribución del teclado (la del sistema la lee `main`): llega a todos los paneles.
    pub fn fijar_teclado(&mut self, d: rustgraph_teclado::Distribucion) {
        self.teclado.distribucion = d;
        for e in self.editores.iter_mut() {
            e.teclado.distribucion = d;
        }
        self.terminal.teclado.distribucion = d;
        self.arbol.teclado.distribucion = d;
        self.archivos.teclado.distribucion = d;
        self.menu.teclado.distribucion = d;
    }

    /// Los proyectos recientes, uno por línea (lo que `main` guarda en su archivo).
    pub fn cargar_recientes(&mut self, texto: &[u8]) {
        let mut i = 0;
        for linea in texto.split(|&c| c == b'\n') {
            let linea = linea.strip_suffix(b"\r").unwrap_or(linea);
            if i < MAX_RECIENTES && !linea.is_empty() {
                if let Ok(r) = Ruta::de(linea) {
                    self.recientes[i] = Some(r);
                    i += 1;
                }
            }
        }
    }

    /// ¿Cambiaron los recientes? Escribe la lista en `salida` y dice cuántos bytes. `None` si no
    /// cambió nada.
    pub fn tomar_recientes(&mut self, salida: &mut [u8]) -> Option<usize> {
        if !core::mem::take(&mut self.recientes_cambiados) {
            return None;
        }
        let mut n = 0;
        for r in self.recientes.iter().flatten() {
            let b = r.como_bytes();
            if n + b.len() + 1 > salida.len() {
                break;
            }
            salida[n..n + b.len()].copy_from_slice(b);
            salida[n + b.len()] = b'\n';
            n += b.len() + 1;
        }
        Some(n)
    }

    fn avisar(&mut self, texto: &'static str, error: bool) {
        self.aviso = texto;
        self.aviso_error = error;
        self.n_detalle = 0;
        self.sucio = true;
    }

    /// Después de abrir un diálogo: si no entró (texto o botones de más), lo dice abajo y no
    /// deja nada pendiente.
    fn si_no_abrio(&mut self, abierto: bool) {
        if !abierto {
            self.pendiente = Pendiente::Nada;
            self.avisar("El diálogo no entra (texto demasiado largo): no se abrió", true);
        }
    }

    /// Como [`avisar`](Self::avisar), pero conserva el detalle ya escrito (va después de «: »).
    fn avisar_con_detalle(&mut self, texto: &'static str, error: bool) {
        let n = self.n_detalle;
        self.avisar(texto, error);
        self.n_detalle = n;
    }

    // ── IA local ────────────────────────────────────────────────────

    /// Muestra el panel de la IA (abre el de abajo si estaba cerrado) con el foco en la pregunta.
    fn mostrar_ia(&mut self) {
        if !self.ver_terminal {
            self.ejecutar(id::VER_TERMINAL);
        }
        self.abajo = Abajo::Ia;
        self.foco = Foco::Terminal;
        self.panel_ia.enfocar(true);
        self.sucio = true;
    }

    /// Lo que necesitan el panel y su caja: si llega una respuesta, el modelo (copiado, con su
    /// largo) y si la última respuesta trae código.
    fn estado_ia(&self) -> (bool, ([u8; LARGO_MODELO], usize), bool) {
        let corriendo = self.ia_corriendo == Some(PedidoIa::Chat) || self.ia_pendiente == Some(PedidoIa::Chat);
        let mut m = [0u8; LARGO_MODELO];
        m[..self.n_modelo].copy_from_slice(&self.modelo[..self.n_modelo]);
        (corriendo, (m, self.n_modelo), self.conversacion.ultimo_codigo().is_some())
    }

    /// ¿Hay un pedido a la IA esperando o corriendo?
    fn ia_ocupada(&self) -> bool {
        self.ia_pendiente.is_some() || self.ia_corriendo.is_some()
    }

    /// Lo que pide un botón (o el menú) del panel de la IA.
    fn accion_ia(&mut self, a: panel_ia::AccionIa) {
        use panel_ia::AccionIa;
        self.sucio = true;
        match a {
            AccionIa::Preguntar => {
                let pregunta = self.panel_ia.pregunta();
                let t = pregunta.bytes().trim_ascii();
                if !t.is_empty() && self.preguntar_ia(t, t, false) {
                    self.panel_ia.poner_pregunta("");
                }
            }
            AccionIa::Explicar => {
                let _ = self.preguntar_ia("Explicá qué hace este código, paso a paso y en simple.".as_bytes(), "Explicar".as_bytes(), true);
            }
            AccionIa::Revisar => {
                let _ = self.preguntar_ia("Revisá este código: las fallas que tenga y lo que no cumple la norma de LINCAT. Proponé el arreglo.".as_bytes(), b"Revisar", true);
            }
            AccionIa::Insertar => {
                let Some(rn) = self.ranura_activa() else {
                    self.avisar("No hay un archivo abierto donde insertar", true);
                    return;
                };
                let (c, e) = (&self.conversacion, &mut self.editores[rn]);
                match c.ultimo_codigo() {
                    Some(codigo) => {
                        if e.insertar(codigo) {
                            self.foco = Foco::Editor;
                            self.avisar("Código insertado (Ctrl+Z lo deshace)", false);
                        } else {
                            self.avisar("El código no entra en el archivo", true);
                        }
                    }
                    None => self.avisar("La última respuesta no trae código", true),
                }
            }
            AccionIa::Nueva => {
                if self.ia_corriendo == Some(PedidoIa::Chat) {
                    self.ia_cortar = true;
                }
                if self.ia_pendiente == Some(PedidoIa::Chat) {
                    self.ia_pendiente = None;
                }
                self.conversacion.vaciar();
                self.ia_error = false;
                self.panel_ia.seguir_final();
            }
            AccionIa::Parar => {
                if self.ia_pendiente == Some(PedidoIa::Chat) {
                    self.ia_pendiente = None;
                    let _ = self.conversacion.sumar(" [cortado]".as_bytes());
                }
                if self.ia_corriendo == Some(PedidoIa::Chat) {
                    self.ia_cortar = true;
                }
            }
            AccionIa::Modelo => {
                if self.n_modelos > 0 {
                    self.siguiente_modelo();
                } else if self.ia_ocupada() {
                    self.avisar("Esperá a que la IA termine de responder", true);
                } else {
                    // La lista de los modelos instalados; al llegar, se pasa al siguiente.
                    let n = ia::PEDIDO_MODELOS.len();
                    self.pedido_ia[..n].copy_from_slice(ia::PEDIDO_MODELOS);
                    self.n_pedido_ia = n;
                    self.ia_pendiente = Some(PedidoIa::Modelos);
                }
            }
        }
    }

    /// Arma el pedido del chat: la norma, lo conversado y la pregunta (con el código del editor
    /// activo si `con_codigo`, o lo elegido si hay algo elegido). `mostrar`: lo que queda escrito
    /// en la conversación. `false` si no se pudo.
    pub fn preguntar_ia(&mut self, pregunta: &[u8], mostrar: &[u8], con_codigo: bool) -> bool {
        if self.ia_ocupada() {
            self.avisar("Esperá a que la IA termine de responder (o tocá «Parar»)", true);
            return false;
        }
        // El código: lo elegido, o el archivo entero (si es largo, lo de alrededor del cursor).
        let mut ruta: &[u8] = b"";
        let mut codigo: &[u8] = b"";
        let mut elegido = false;
        if let Some(rn) = self.ranura_activa() {
            let e = &self.editores[rn];
            let (a, b) = e.seleccion();
            let (a, b) = (a.min(b), a.max(b));
            if b > a {
                elegido = true;
                codigo = &e.texto()[a..b.min(a + ia::MAX_ARCHIVO)];
            } else if con_codigo {
                codigo = ventana(e.texto(), a, ia::MAX_ARCHIVO);
            }
            if let Some(r) = self.rutas[rn].as_ref() {
                let r = r.como_bytes();
                let raiz = self.proyecto.as_ref().map_or(&b""[..], |p| p.como_bytes());
                ruta = r.strip_prefix(raiz).map_or(r, |x| x.strip_prefix(b"/").unwrap_or(x));
            }
        }
        if con_codigo && codigo.is_empty() {
            self.avisar("Abrí un archivo (o elegí el código) para que la IA lo mire", true);
            return false;
        }
        // Los mensajes: la norma, los turnos de antes y el nuevo.
        let mut partes: [[&[u8]; 1]; conversacion::MAX_TURNOS] = [[b""]; conversacion::MAX_TURNOS];
        let mut roles = [ia::Rol::Usuario; conversacion::MAX_TURNOS];
        let n_turnos = self.conversacion.cantidad().min(conversacion::MAX_TURNOS);
        for i in 0..n_turnos {
            if let Some((rol, t)) = self.conversacion.turno(i) {
                roles[i] = rol;
                partes[i] = [t];
            }
        }
        let nueva: [&[u8]; 6] = if codigo.is_empty() {
            [pregunta, b"", b"", b"", b"", b""]
        } else {
            [b"Archivo ", ruta, b":\n```rust\n", codigo, b"\n```\n\n", pregunta]
        };
        let sistema: [&[u8]; 1] = [ia::SISTEMA];
        let mut mensajes: [(ia::Rol, &[&[u8]]); conversacion::MAX_TURNOS + 2] = [(ia::Rol::Sistema, &[]); conversacion::MAX_TURNOS + 2];
        mensajes[0] = (ia::Rol::Sistema, &sistema);
        let mut m = 1;
        for i in 0..n_turnos {
            mensajes[m] = (roles[i], &partes[i]);
            m += 1;
        }
        mensajes[m] = (ia::Rol::Usuario, &nueva);
        m += 1;
        let mut nombre = [0u8; LARGO_MODELO];
        nombre[..self.n_modelo].copy_from_slice(&self.modelo[..self.n_modelo]);
        let Some(n) = ia::armar_chat(self.pedido_ia, texto_de(&nombre[..self.n_modelo]), &mensajes[..m]) else {
            self.avisar("La pregunta no entra: elegí menos código o empezá una conversación nueva", true);
            return false;
        };
        // Lo que se ve en la conversación (sin el código, que ya está en el editor).
        let mut visto = [0u8; 2048 + 300];
        let mut w = ia::Escritura { b: &mut visto, n: 0, lleno: false };
        w.poner(mostrar);
        if !codigo.is_empty() {
            w.poner(" (".as_bytes());
            w.poner(if ruta.is_empty() { b"el archivo" } else { ruta });
            w.poner(if elegido { ", lo elegido)".as_bytes() } else { b")" });
        }
        let nv = w.n;
        if !self.conversacion.preguntar(&visto[..nv]) {
            self.avisar("La conversación está llena: empezá una nueva", true);
            return false;
        }
        self.n_pedido_ia = n;
        self.ia_pendiente = Some(PedidoIa::Chat);
        self.ia_error = false;
        self.panel_ia.seguir_final();
        self.sucio = true;
        true
    }

    /// Pasa al modelo siguiente de los instalados.
    fn siguiente_modelo(&mut self) {
        if self.n_modelos == 0 {
            return;
        }
        let actual = &self.modelo[..self.n_modelo];
        let i = (0..self.n_modelos).position(|i| &self.modelos[i][..self.largo_modelos[i] as usize] == actual).map_or(0, |i| (i + 1) % self.n_modelos);
        let n = self.largo_modelos[i] as usize;
        self.modelo[..n].copy_from_slice(&self.modelos[i][..n]);
        self.n_modelo = n;
        self.modelo_cambiado = true;
        self.sucio = true;
    }

    /// El pedido a la IA que espera (el HTTP entero): `main` abre la conexión, lo manda y pasa
    /// lo que vuelve a [`recibir_ia`](Self::recibir_ia).
    pub fn tomar_pedido_ia(&mut self) -> Option<&[u8]> {
        let p = self.ia_pendiente.take()?;
        self.ia_corriendo = Some(p);
        self.ia_cortar = false;
        self.lector_ia.empezar();
        if p == PedidoIa::Modelos {
            self.n_modelos = 0;
        }
        Some(&self.pedido_ia[..self.n_pedido_ia])
    }

    /// ¿Hay que cortar la respuesta que está llegando? (`main` cierra la conexión y avisa con
    /// [`ia_terminada`](Self::ia_terminada)).
    pub fn cortar_ia(&self) -> bool {
        self.ia_cortar && self.ia_corriendo.is_some()
    }

    /// Lo que llegó de la IA.
    pub fn recibir_ia(&mut self, datos: &[u8]) {
        self.leer_ia(datos, false);
    }

    /// Lee `datos` (o lo último, si `fin`): el texto va a la conversación; los nombres, a la
    /// lista de modelos; un error, al aviso.
    fn leer_ia(&mut self, datos: &[u8], fin: bool) {
        let Some(pedido) = self.ia_corriendo else { return };
        let mut error = [0u8; 300];
        let mut n_error = None;
        let (lector, conv, modelos, largos, n_modelos) = (&mut self.lector_ia, &mut self.conversacion, &mut self.modelos, &mut self.largo_modelos, &mut self.n_modelos);
        let mut f = |p: ia::Pedazo| match p {
            ia::Pedazo::Texto(t) if pedido == PedidoIa::Chat => {
                let _ = conv.sumar(t);
            }
            ia::Pedazo::Linea(l) if pedido == PedidoIa::Modelos => ia::cada_texto(l, b"name", &mut |nombre| {
                if *n_modelos < MAX_MODELOS && nombre.len() <= LARGO_MODELO {
                    modelos[*n_modelos][..nombre.len()].copy_from_slice(nombre);
                    largos[*n_modelos] = nombre.len() as u8;
                    *n_modelos += 1;
                }
            }),
            ia::Pedazo::Error(e) => {
                let n = e.len().min(error.len());
                error[..n].copy_from_slice(&e[..n]);
                n_error = Some(n);
            }
            _ => {}
        };
        if fin {
            lector.terminar(&mut f);
        } else {
            lector.recibir(datos, &mut f);
        }
        if let Some(n) = n_error {
            self.ia_error = true;
            let n = n.min(self.detalle.len());
            self.detalle[..n].copy_from_slice(&error[..n]);
            self.n_detalle = n;
            self.avisar_con_detalle("La IA respondió con un error", true);
            if pedido == PedidoIa::Chat {
                let _ = self.conversacion.sumar(" [error]".as_bytes());
            }
        }
        self.sucio = true;
    }

    /// Terminó la conexión con la IA. `ok`: se cerró bien (no por un error ni porque se cortó).
    pub fn ia_terminada(&mut self, ok: bool) {
        let Some(pedido) = self.ia_corriendo else { return };
        self.leer_ia(&[], true);
        self.ia_corriendo = None;
        let cortado = core::mem::take(&mut self.ia_cortar);
        let codigo = self.lector_ia.codigo();
        if cortado {
            if pedido == PedidoIa::Chat {
                let _ = self.conversacion.sumar(" [cortado]".as_bytes());
            }
        } else if codigo == 0 || (!ok && !self.ia_error) {
            self.ia_error = true;
            self.avisar("La IA local no responde (Ollama en 127.0.0.1:11434)", true);
            if pedido == PedidoIa::Chat {
                let _ = self.conversacion.sumar("[sin respuesta]".as_bytes());
            }
        } else if pedido == PedidoIa::Modelos {
            if self.n_modelos == 0 {
                self.avisar("Ollama no tiene modelos instalados (ollama pull qwen2.5:7b)", true);
            } else {
                self.siguiente_modelo();
            }
        }
        self.sucio = true;
    }

    /// El modelo guardado (lo que `main` leyó de su archivo).
    pub fn cargar_modelo_ia(&mut self, t: &[u8]) {
        let t = t.trim_ascii();
        if !t.is_empty() && t.len() <= LARGO_MODELO {
            self.modelo[..t.len()].copy_from_slice(t);
            self.n_modelo = t.len();
        }
    }

    /// El modelo elegido, si cambió (para que `main` lo guarde).
    pub fn tomar_modelo_ia(&mut self) -> Option<&[u8]> {
        core::mem::take(&mut self.modelo_cambiado).then(|| &self.modelo[..self.n_modelo])
    }

    // ── Proyecto ────────────────────────────────────────────────────

    fn hay_cambios(&self) -> bool {
        (0..self.editores.len()).any(|i| self.rutas[i].is_some() && self.editores[i].modificado())
    }

    /// Abre la carpeta `ruta` como proyecto (si hay cambios sin guardar, pregunta antes).
    pub fn abrir_proyecto(&mut self, ruta: &[u8]) {
        let Ok(r) = Ruta::de(ruta) else {
            self.avisar("La ruta es demasiado larga", true);
            return;
        };
        if k::estado(r.con_cero()).is_err() {
            self.avisar("La carpeta no existe", true);
            return;
        }
        if self.hay_cambios() {
            self.proyecto_siguiente = Some(r);
            self.pendiente = Pendiente::CambiarProyecto;
            let abierto = self.dialogos.abrir(dialogos::CAMBIOS, "Hay archivos con cambios sin guardar.", self.pantalla_rect());
            self.si_no_abrio(abierto);
            return;
        }
        self.cerrar_todo();
        self.arbol.vaciar();
        self.olvidar_git();
        self.vigilancia.empezar();
        let raiz = self.arbol.agregar(None, nombre_de(r.como_bytes()), true, 0);
        self.proyecto = Some(r.clone());
        if let Ok(raiz) = raiz {
            self.cargar_carpeta(raiz);
            self.arbol.alternar(raiz);
            self.arbol.elegir(raiz);
        }
        self.recordar(r);
        self.pantalla = Pantalla::Trabajo;
        self.foco = Foco::Explorador;
        self.pedido_shell = true;
        self.avisar("", false);
    }

    /// Pone el proyecto primero en los recientes (sin repetir).
    fn recordar(&mut self, r: Ruta) {
        let ya = self.recientes.iter().position(|x| x.as_ref().is_some_and(|x| x.como_bytes() == r.como_bytes()));
        let hasta = ya.unwrap_or(MAX_RECIENTES - 1);
        for i in (1..=hasta).rev() {
            self.recientes[i] = self.recientes[i - 1].take();
        }
        self.recientes[0] = Some(r);
        self.recientes_cambiados = true;
    }

    fn cerrar_todo(&mut self) {
        while self.pestanas.cantidad() > 0 {
            self.pestanas.quitar(0);
        }
        for r in self.rutas.iter_mut() {
            *r = None;
        }
    }

    fn cerrar_proyecto(&mut self) {
        if self.hay_cambios() {
            self.pendiente = Pendiente::CerrarProyecto;
            let abierto = self.dialogos.abrir(dialogos::CAMBIOS, "Hay archivos con cambios sin guardar.", self.pantalla_rect());
            self.si_no_abrio(abierto);
            return;
        }
        self.cerrar_todo();
        self.arbol.vaciar();
        self.olvidar_git();
        self.vigilancia.parar();
        self.proyecto = None;
        self.pantalla = Pantalla::Bienvenida;
        self.sucio = true;
    }

    /// La ruta del nodo del explorador (la del proyecto más los nombres hasta el nodo).
    fn ruta_de(&self, nodo: u16) -> Option<Ruta> {
        let mut cadena = [0u16; 256];
        let mut n = 0;
        let mut x = Some(nodo);
        while let Some(id) = x {
            if n == cadena.len() {
                return None;
            }
            cadena[n] = id;
            n += 1;
            x = self.arbol.padre(id);
        }
        let mut r = self.proyecto.clone()?;
        // El último es la raíz (el proyecto mismo).
        for &id in cadena[..n.saturating_sub(1)].iter().rev() {
            r.unir(self.arbol.texto(id)).ok()?;
        }
        Some(r)
    }

    /// La carpeta del nodo: él mismo si es carpeta; si no, la de arriba (la raíz si no hay nodo).
    fn carpeta_de(&self, nodo: Option<u16>) -> u16 {
        match nodo {
            Some(n) if self.arbol.nodo(n).is_some_and(|x| x.carpeta) => n,
            Some(n) => self.arbol.padre(n).unwrap_or(0),
            None => 0,
        }
    }

    /// Vuelve a leer la carpeta del nodo (después de crear, renombrar, pegar o eliminar) y la
    /// deja abierta.
    fn recargar_carpeta(&mut self, nodo: u16) {
        if self.arbol.nodo(nodo).is_some_and(|x| x.dato == 1) {
            self.refrescar_carpeta(nodo);
        } else {
            self.cargar_carpeta(nodo);
        }
        self.pedir_git();
        if self.arbol.nodo(nodo).is_some_and(|x| !x.abierto) {
            self.arbol.alternar(nodo);
        }
    }

    /// Las pestañas de lo que estaba en `viejo` (o adentro): pasan a `nuevo`, o se cierran si
    /// `nuevo` es `None` (se mandó a la papelera).
    fn corregir_pestanas(&mut self, viejo: &[u8], nuevo: Option<&Ruta>) {
        for i in 0..self.editores.len() {
            let Some(r) = self.rutas[i].as_ref() else { continue };
            if !operaciones::esta_dentro(r.como_bytes(), viejo) {
                continue;
            }
            match nuevo {
                Some(n) => {
                    let resto = &r.como_bytes()[viejo.len()..];
                    let Ok(mut x) = Ruta::de(n.como_bytes()) else { continue };
                    if x.agregar(resto).is_ok() {
                        if let Some(p) = self.pestanas.buscar_dato(i as u32) {
                            self.pestanas.poner_titulo(p, texto_de(nombre_de(x.como_bytes())));
                        }
                        self.rutas[i] = Some(x);
                    }
                }
                None => self.quitar_ranura(i),
            }
        }
    }

    /// La papelera del usuario: `$XDG_DATA_HOME/Trash` (lo da `main`) o `inicio/.local/share/Trash`.
    fn papelera(&self) -> Option<Ruta> {
        let mut r = self.inicio.clone()?;
        r.unir(b".local/share/Trash").ok()?;
        Some(r)
    }

    /// Una acción del menú del explorador sobre el nodo `nodo` (o sobre la raíz).
    fn accion_explorador(&mut self, accion: u16, nodo: Option<u16>) {
        let carpeta = self.carpeta_de(nodo);
        let raiz = nodo.is_none_or(|n| self.arbol.padre(n).is_none());
        match accion {
            id::NUEVO_ARCHIVO => {
                self.pendiente = Pendiente::NuevoArchivo(carpeta);
                let abierto = self.dialogos.pedir(dialogos::NUEVO_ARCHIVO, "Nombre del archivo:", "nuevo.rs", self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
            id::NUEVA_CARPETA => {
                self.pendiente = Pendiente::NuevaCarpeta(carpeta);
                let abierto = self.dialogos.pedir(dialogos::NUEVA_CARPETA, "Nombre de la carpeta:", "nueva", self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
            id::RENOMBRAR if !raiz => {
                let n = nodo.unwrap_or(0);
                let mut actual = [0u8; 255];
                let t = self.arbol.texto(n);
                let l = t.len().min(255);
                actual[..l].copy_from_slice(&t[..l]);
                self.pendiente = Pendiente::Renombrar(n);
                let abierto = self.dialogos.pedir(dialogos::RENOMBRAR, "Nombre nuevo:", texto_de(&actual[..l]), self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
            id::ELIMINAR if !raiz => {
                let n = nodo.unwrap_or(0);
                self.pendiente = Pendiente::Eliminar(n);
                let texto = if self.arbol.nodo(n).is_some_and(|x| x.carpeta) {
                    "¿Mandar la carpeta y todo lo que tiene a la papelera? Se puede recuperar desde ahí."
                } else {
                    "¿Mandar el archivo a la papelera? Se puede recuperar desde ahí."
                };
                let abierto = self.dialogos.abrir(dialogos::ELIMINAR, texto, self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
            id::COPIAR if !raiz => {
                self.copiado = nodo.and_then(|n| self.ruta_de(n));
                self.avisar("Copiado: elegí una carpeta y pegá (Ctrl+V)", false);
            }
            id::COPIAR => self.avisar("La carpeta del proyecto no se copia desde acá", true),
            id::PEGAR => self.pegar_en(carpeta),
            id::RENOMBRAR | id::ELIMINAR => self.avisar("La carpeta del proyecto no se renombra ni se elimina desde acá", true),
            _ => {}
        }
    }

    /// Pega lo copiado dentro de la carpeta `carpeta` (con un nombre libre: nada se pisa).
    fn pegar_en(&mut self, carpeta: u16) {
        let Some(de) = self.copiado.clone() else {
            self.avisar("No hay nada copiado", true);
            return;
        };
        let Some(destino_carpeta) = self.ruta_de(carpeta) else { return };
        let Some(a) = operaciones::nombre_libre(&destino_carpeta, nombre_de(de.como_bytes())) else {
            self.avisar("No hay un nombre libre para pegar", true);
            return;
        };
        match operaciones::copiar(&de, &a, self.lectura) {
            Ok(()) => {
                self.recargar_carpeta(carpeta);
                self.avisar("Pegado", false);
            }
            Err(e) if e == operaciones::ADENTRO => self.avisar("Una carpeta no se puede pegar dentro de sí misma", true),
            Err(e) if e == operaciones::DEMASIADO => self.avisar("Demasiado grande u hondo para copiar de una vez", true),
            Err(_) => {
                self.recargar_carpeta(carpeta);
                self.avisar("No se pudo copiar todo", true);
            }
        }
    }

    /// Lee la carpeta del nodo y agrega sus entradas (carpetas primero, por nombre). Se hace
    /// una vez: el nodo queda anotado (`dato` = 1) y vigilado (lo de afuera aparece solo).
    fn cargar_carpeta(&mut self, nodo: u16) {
        if self.arbol.nodo(nodo).is_none_or(|n| !n.carpeta || n.dato == 1) {
            return;
        }
        if self.refrescar_carpeta(nodo) {
            self.arbol.poner_dato(nodo, 1);
            if let Some(r) = self.ruta_de(nodo) {
                self.vigilancia.vigilar(r.con_cero(), Some(nodo));
            }
        }
    }

    /// Deja los hijos del nodo iguales a lo que hay en el disco: saca lo que ya no está, suma lo
    /// nuevo en su lugar (carpetas primero, por nombre) y lo que sigue igual no se toca (ni sus
    /// carpetas abiertas). `false` si no se pudo leer.
    fn refrescar_carpeta(&mut self, nodo: u16) -> bool {
        let Some(ruta) = self.ruta_de(nodo) else { return false };
        // Los nombres van a `lectura` (sobra lugar); las entradas, a una lista fija.
        let mut entradas = [(0u32, 0u16, false); MAX_ENTRADAS];
        let (mut n, mut usados, mut de_mas) = (0usize, 0usize, false);
        let banco = &mut *self.lectura;
        let r = k::listar_carpeta(ruta.con_cero(), |nombre, tipo| {
            if nombre.first() == Some(&b'.') {
                return;
            }
            if n == MAX_ENTRADAS || usados + nombre.len() > banco.len() {
                de_mas = true;
                return;
            }
            banco[usados..usados + nombre.len()].copy_from_slice(nombre);
            entradas[n] = (usados as u32, nombre.len() as u16, tipo == TipoEntrada::Carpeta);
            usados += nombre.len();
            n += 1;
        });
        if r.is_err() {
            self.avisar("No se pudo leer la carpeta", true);
            return false;
        }
        let banco = &*self.lectura;
        let nombre = |e: &(u32, u16, bool)| &banco[e.0 as usize..e.0 as usize + e.1 as usize];
        // El orden del explorador: carpetas primero, después por nombre sin mirar mayúsculas.
        let orden = |c1: bool, n1: &[u8], c2: bool, n2: &[u8]| c2.cmp(&c1).then_with(|| n1.iter().map(u8::to_ascii_lowercase).cmp(n2.iter().map(u8::to_ascii_lowercase)));
        let lista = &mut entradas[..n];
        lista.sort_unstable_by(|a, b| orden(a.2, nombre(a), b.2, nombre(b)));
        // 1. Lo que ya no está (o cambió de carpeta a archivo), afuera.
        let mut hijos = [0u16; MAX_ENTRADAS];
        let mut k_hijos = 0;
        for h in self.arbol.hijos(nodo) {
            if k_hijos == hijos.len() {
                break;
            }
            hijos[k_hijos] = h;
            k_hijos += 1;
        }
        for &h in &hijos[..k_hijos] {
            let (t, c) = (self.arbol.texto(h), self.arbol.nodo(h).is_some_and(|x| x.carpeta));
            if !lista.iter().any(|e| nombre(e) == t && e.2 == c) {
                self.arbol.quitar(h);
            }
        }
        // 2. Lo nuevo, antes del primero que va después (los que quedan ya están en orden).
        k_hijos = 0;
        for h in self.arbol.hijos(nodo) {
            if k_hijos == hijos.len() {
                break;
            }
            hijos[k_hijos] = h;
            k_hijos += 1;
        }
        let mut j = 0;
        for e in lista.iter() {
            let (ne, ce) = (nombre(e), e.2);
            while j < k_hijos && orden(self.arbol.nodo(hijos[j]).is_some_and(|x| x.carpeta), self.arbol.texto(hijos[j]), ce, ne).is_lt() {
                j += 1;
            }
            if j < k_hijos && self.arbol.texto(hijos[j]) == ne {
                j += 1;
                continue;
            }
            let antes = (j < k_hijos).then(|| hijos[j]);
            if self.arbol.agregar_antes(Some(nodo), antes, ne, ce, 0).is_err() {
                de_mas = true;
                break;
            }
        }
        // Lo recién leído toma su estado de git.
        self.marcar_git();
        if de_mas {
            self.avisar("Hay más archivos de los que entran en el explorador", true);
        }
        true
    }

    /// Lo que cambió afuera (en la terminal, con otro programa): el explorador se pone al día y
    /// los archivos abiertos sin cambios se vuelven a leer. Lo llama `main` en cada vuelta (no
    /// espera). `true` si hubo algo.
    pub fn revisar_cambios(&mut self) -> bool {
        if self.proyecto.is_none() {
            return false;
        }
        let mut nodos = [0u16; 32];
        let (mut n, mut todo, mut rs, mut alguno) = (0usize, false, false, false);
        self.vigilancia.leer(|a| {
            alguno = true;
            match a {
                vigilancia::Aviso::Todo => todo = true,
                vigilancia::Aviso::Cambio { nodo, nombre } => {
                    rs |= nombre.ends_with(b".rs");
                    if let Some(x) = nodo.filter(|x| !nodos[..n].contains(x)) {
                        if n < nodos.len() {
                            nodos[n] = x;
                            n += 1;
                        } else {
                            todo = true;
                        }
                    }
                }
            }
        });
        if !alguno {
            return false;
        }
        let leida = |a: &Arbol, x: u16| a.nodo(x).is_some_and(|y| y.carpeta && y.dato == 1);
        if todo {
            for x in 0..self.arbol.cantidad() as u16 {
                if leida(&self.arbol, x) {
                    self.refrescar_carpeta(x);
                }
            }
        } else {
            for &x in &nodos[..n] {
                if leida(&self.arbol, x) {
                    self.refrescar_carpeta(x);
                }
            }
        }
        self.revisar_editores();
        self.pedir_git();
        self.indice_pedido |= rs || todo;
        self.sucio = true;
        true
    }

    /// Los archivos abiertos sin cambios que en el disco son otra cosa: se vuelven a leer (el
    /// cursor queda donde estaba). Los que tienen cambios sin guardar no se tocan.
    fn revisar_editores(&mut self) {
        let mut recargados = 0;
        for i in 0..self.editores.len() {
            let Some(r) = self.rutas[i].as_ref() else { continue };
            if self.editores[i].modificado() {
                continue;
            }
            let Ok(n) = k::leer_archivo(r.con_cero(), self.lectura) else { continue };
            let t = &self.lectura[..n];
            if t == self.editores[i].texto() || core::str::from_utf8(t).is_err() {
                continue;
            }
            let e = &mut self.editores[i];
            let pos = e.seleccion().0;
            if e.cargar(t).is_ok() {
                e.ir_a(pos.min(n), false);
                recargados += 1;
            }
        }
        if recargados > 0 {
            self.avisar("Se volvió a leer lo que cambió afuera", false);
        }
    }

    /// Abre en una pestaña el archivo del nodo (o la elige, si ya estaba abierto).
    fn abrir_nodo(&mut self, nodo: u16) {
        if let Some(r) = self.ruta_de(nodo) {
            self.abrir_archivo(r.como_bytes());
        }
    }

    /// Abre el archivo `ruta` en una pestaña.
    pub fn abrir_archivo(&mut self, ruta: &[u8]) {
        let Ok(r) = Ruta::de(ruta) else { return };
        if let Some(i) = (0..self.editores.len()).find(|&i| self.rutas[i].as_ref().is_some_and(|x| x.como_bytes() == r.como_bytes())) {
            self.activar_ranura(i);
            return;
        }
        let Some(ranura) = (0..self.editores.len()).find(|&i| self.rutas[i].is_none()) else {
            self.avisar("Ya hay 8 archivos abiertos: cerrá alguno", true);
            return;
        };
        let n = match k::leer_archivo(r.con_cero(), self.lectura) {
            Ok(n) => n,
            Err(Errno(27)) => {
                self.avisar("El archivo pasa de 4 MB", true);
                return;
            }
            Err(_) => {
                self.avisar("No se pudo leer el archivo", true);
                return;
            }
        };
        if core::str::from_utf8(&self.lectura[..n]).is_err() {
            self.avisar("No es un archivo de texto (UTF-8)", true);
            return;
        }
        let e = &mut self.editores[ranura];
        if e.cargar(&self.lectura[..n]).is_err() {
            self.avisar("El archivo no entra en el editor", true);
            return;
        }
        let nombre = texto_de(nombre_de(r.como_bytes()));
        e.poner_lenguaje(lenguaje::por_extension(nombre, LENGUAJES).unwrap_or(&lenguaje::TEXTO));
        // La lista se abre sola al escribir (con lo del proyecto y los avisos de la norma).
        e.completar_auto = true;
        e.minimapa = true;
        e.marcar_guardado();
        let Some(_) = self.pestanas.agregar(nombre, ranura as u32) else {
            self.avisar("No entran más pestañas", true);
            return;
        };
        // Su carpeta, vigilada: si cambia afuera, se vuelve a leer (aunque no esté abierta en el
        // explorador).
        if let Some(barra) = r.como_bytes().iter().rposition(|&c| c == b'/').filter(|&b| b > 0) {
            if let Ok(carpeta) = Ruta::de(&r.como_bytes()[..barra]) {
                self.vigilancia.vigilar(carpeta.con_cero(), None);
            }
        }
        self.rutas[ranura] = Some(r);
        self.activar_ranura(ranura);
        self.avisar("", false);
    }

    fn activar_ranura(&mut self, ranura: usize) {
        if let Some(p) = self.pestanas.buscar_dato(ranura as u32) {
            self.pestanas.elegir(p);
        }
        self.foco = Foco::Editor;
        self.sucio = true;
    }

    /// La ranura del editor de la pestaña elegida.
    fn ranura_activa(&self) -> Option<usize> {
        self.pestanas.activa().and_then(|p| self.pestanas.dato(p)).map(|d| d as usize)
    }

    /// Guarda el editor de la ranura: en un archivo aparte y renombrándolo encima (si algo
    /// falla a la mitad, el archivo original queda entero).
    fn guardar(&mut self, ranura: usize) -> bool {
        let Some(ruta) = self.rutas[ranura].clone() else { return false };
        let mut aparte = ruta.clone();
        if aparte.agregar(b".guardando").is_err() {
            return false;
        }
        let r = (|| {
            let fd = k::crear(aparte.con_cero(), 0o644)?;
            let escrito = k::escribir_todo(fd, self.editores[ranura].texto());
            let cerrado = k::close(fd);
            escrito.and(cerrado)?;
            k::renombrar(aparte.con_cero(), ruta.con_cero())
        })();
        match r {
            Ok(()) => {
                self.editores[ranura].marcar_guardado();
                if let Some(p) = self.pestanas.buscar_dato(ranura as u32) {
                    self.pestanas.marcar_modificada(p, false);
                }
                self.avisar("Guardado", false);
                self.pedir_git();
                self.indice_pedido |= ruta.como_bytes().ends_with(b".rs");
                true
            }
            Err(_) => {
                let _ = k::borrar(aparte.con_cero());
                self.avisar("No se pudo guardar", true);
                false
            }
        }
    }

    fn guardar_todo(&mut self) -> bool {
        let mut ok = true;
        for i in 0..self.editores.len() {
            if self.rutas[i].is_some() && self.editores[i].modificado() {
                ok &= self.guardar(i);
            }
        }
        ok
    }

    /// Cierra la pestaña `p` (si tiene cambios, pregunta).
    fn cerrar_pestana(&mut self, p: usize) {
        let Some(ranura) = self.pestanas.dato(p).map(|d| d as usize) else { return };
        if self.editores[ranura].modificado() {
            self.pendiente = Pendiente::CerrarCambios(ranura);
            let abierto = self.dialogos.abrir(dialogos::CAMBIOS_ARCHIVO, "El archivo tiene cambios sin guardar.", self.pantalla_rect());
            self.si_no_abrio(abierto);
            return;
        }
        self.quitar_ranura(ranura);
    }

    fn quitar_ranura(&mut self, ranura: usize) {
        if let Some(p) = self.pestanas.buscar_dato(ranura as u32) {
            self.pestanas.quitar(p);
        }
        self.rutas[ranura] = None;
        self.sucio = true;
    }

    /// Crea el proyecto `nombre` en `padre`: su carpeta, `Cargo.toml` y `src/main.rs` (binario)
    /// o `src/lib.rs` (librería); si `en_workspace`, lo agrega a los miembros del workspace de
    /// `padre`. Lo abre. `false` (y el motivo en el formulario) si no se pudo.
    fn crear_proyecto(&mut self, padre: &Ruta, nombre: &str, libreria: bool, en_workspace: bool) -> bool {
        let valido = !nombre.is_empty() && nombre.len() <= 64 && nombre.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') && !nombre.as_bytes()[0].is_ascii_digit();
        let falla = |a: &mut App, t: &'static str| {
            a.form.error = t;
            a.avisar(t, true);
            false
        };
        if !valido {
            return falla(self, "Nombre inválido: letras, números, _ o -, sin empezar con número");
        }
        let mut carpeta = padre.clone();
        if carpeta.unir(nombre.as_bytes()).is_err() {
            return falla(self, "La ruta es demasiado larga");
        }
        if k::estado(carpeta.con_cero()).is_ok() {
            return falla(self, "Ya existe una carpeta con ese nombre");
        }
        let fuente = if libreria { &b"lib.rs"[..] } else { b"main.rs" };
        let r = (|| {
            k::crear_carpeta(carpeta.con_cero(), 0o755)?;
            let mut src = carpeta.clone();
            src.unir(b"src")?;
            k::crear_carpeta(src.con_cero(), 0o755)?;
            let escribir = |ruta: &Ruta, partes: &[&[u8]]| -> k::Res<()> {
                let fd = k::crear(ruta.con_cero(), 0o644)?;
                let mut r = Ok(());
                for p in partes {
                    r = r.and(k::escribir_todo(fd, p));
                }
                k::close(fd)?;
                r
            };
            let mut cargo = carpeta.clone();
            cargo.unir(b"Cargo.toml")?;
            escribir(&cargo, &[b"[package]\nname = \"", nombre.as_bytes(), b"\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"])?;
            let mut principal = src.clone();
            principal.unir(fuente)?;
            if libreria {
                escribir(&principal, &[b"//! ", nombre.as_bytes(), b"\n\npub fn sumar(a: i64, b: i64) -> i64 {\n    a + b\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn suma() {\n        assert_eq!(sumar(2, 2), 4);\n    }\n}\n"])
            } else {
                escribir(&principal, &[b"fn main() {\n    println!(\"Hola desde ", nombre.as_bytes(), b"\");\n}\n"])
            }
        })();
        if r.is_err() {
            return falla(self, "No se pudo crear el proyecto");
        }
        let agregado = !en_workspace || nuevo::agregar_miembro(padre, nombre).is_ok();
        let c = carpeta.clone();
        self.abrir_proyecto(c.como_bytes());
        let mut principal = carpeta;
        if principal.unir(b"src").is_ok() && principal.unir(fuente).is_ok() {
            self.abrir_archivo(principal.como_bytes());
        }
        if !agregado {
            self.avisar("Proyecto creado, pero no se pudo agregar al workspace", true);
        }
        true
    }

    // ── Acciones ────────────────────────────────────────────────────

    fn abrir_dialogo_carpeta(&mut self, pedido: PedidoCarpeta) {
        self.pedido_carpeta = pedido;
        self.archivos.titulo = if pedido == PedidoCarpeta::Abrir { "Abrir carpeta de proyecto" } else { "Dónde crear el proyecto" };
        let desde = if pedido == PedidoCarpeta::DondeCrear && !self.form.ubicacion.como_bytes().is_empty() {
            self.form.ubicacion.clone()
        } else {
            // El proyecto abierto; si no hay, el último abierto (si todavía existe); si no, el inicio.
            let ultimo = self.recientes[0].clone().filter(operaciones::existe);
            self.proyecto.clone().or(ultimo).or_else(|| self.inicio.clone()).unwrap_or_else(|| Ruta::de(b"/").unwrap_or(Ruta::vacia()))
        };
        let _ = self.archivos.abrir_en(desde.como_bytes());
        self.archivos_abierto = true;
        self.sucio = true;
    }

    pub fn ejecutar(&mut self, accion: u16) {
        self.sucio = true;
        match accion {
            id::GIT_INICIAR if self.proyecto.is_some() && !self.git.es_repo => {
                self.tarea = Some(git::Tarea::Iniciar);
                self.avisar("Iniciando el repositorio…", false);
            }
            id::GIT_CONFIRMAR if self.proyecto.is_some() && self.git.es_repo && !self.tarea_corriendo => {
                let mut n = 0;
                self.git.recorrer(|_, e| n += (e != git::EstadoArchivo::Ignorado) as usize);
                if n == 0 {
                    self.avisar("No hay cambios para confirmar", false);
                } else {
                    self.form_git.abrir_confirmar(n);
                }
            }
            id::GIT_SUBIR if self.proyecto.is_some() && self.git.es_repo && !self.tarea_corriendo => self.form_git.abrir(form_git::ModoGit::Subir),
            id::GIT_BAJAR if self.proyecto.is_some() && self.git.es_repo && !self.tarea_corriendo => self.form_git.abrir(form_git::ModoGit::Bajar),
            id::GIT_ACTUALIZAR => {
                self.pedir_git();
                self.avisar("", false);
            }
            id::NUEVO_PROYECTO => {
                // La ubicación de entrada: la carpeta donde está el proyecto abierto, o el inicio.
                let desde = match self.proyecto.as_ref() {
                    Some(p) => {
                        let b = p.como_bytes();
                        let fin = b.iter().rposition(|&c| c == b'/').filter(|&i| i > 0).unwrap_or(b.len());
                        Ruta::de(&b[..fin]).ok()
                    }
                    None => self.inicio.clone(),
                };
                let desde = desde.unwrap_or_else(|| Ruta::de(b"/").unwrap_or(Ruta::vacia()));
                self.form.abrir(desde.como_bytes());
            }
            id::ABRIR_CARPETA => self.abrir_dialogo_carpeta(PedidoCarpeta::Abrir),
            id::GUARDAR => {
                if let Some(r) = self.ranura_activa() {
                    self.guardar(r);
                }
            }
            id::GUARDAR_TODO => {
                self.guardar_todo();
            }
            id::CERRAR_PESTANA => {
                if let Some(p) = self.pestanas.activa() {
                    self.cerrar_pestana(p);
                }
            }
            id::CERRAR_PROYECTO => self.cerrar_proyecto(),
            id::SALIR => {
                if self.hay_cambios() {
                    self.pendiente = Pendiente::SalirCambios;
                    let abierto = self.dialogos.abrir(dialogos::SALIR, "Hay archivos con cambios sin guardar.", self.pantalla_rect());
                    self.si_no_abrio(abierto);
                } else {
                    self.salir = true;
                }
            }
            id::ORDENES => self.lanzador.abrir(MENUS),
            id::IA_PREGUNTAR if self.pantalla == Pantalla::Trabajo => self.mostrar_ia(),
            id::IA_EXPLICAR if self.pantalla == Pantalla::Trabajo => {
                self.mostrar_ia();
                self.accion_ia(panel_ia::AccionIa::Explicar);
            }
            id::IA_REVISAR if self.pantalla == Pantalla::Trabajo => {
                self.mostrar_ia();
                self.accion_ia(panel_ia::AccionIa::Revisar);
            }
            id::IA_INSERTAR => self.accion_ia(panel_ia::AccionIa::Insertar),
            id::IA_NUEVA => self.accion_ia(panel_ia::AccionIa::Nueva),
            id::IA_MODELO => self.accion_ia(panel_ia::AccionIa::Modelo),
            id::BUSCAR_PROYECTO if self.pantalla == Pantalla::Trabajo => {
                if !self.ver_explorador {
                    self.ejecutar(id::VER_EXPLORADOR);
                }
                self.lateral = Lateral::Buscar;
                self.foco = Foco::Explorador;
                // Lo elegido en el editor va a «Buscar».
                let mut elegido = [0u8; busqueda::MAX_PATRON];
                let mut n = 0;
                if let Some(rn) = self.ranura_activa() {
                    let t = self.editores[rn].texto_seleccionado();
                    if t.len() <= elegido.len() {
                        elegido[..t.len()].copy_from_slice(t);
                        n = t.len();
                    }
                }
                self.panel_buscar.enfocar(core::str::from_utf8(&elegido[..n]).unwrap_or(""));
            }
            id::VER_EXPLORADOR => {
                self.ver_explorador = !self.ver_explorador;
                if self.ver_explorador {
                    self.dist.dividir(EDITOR, EXPLORADOR, true, 220, false);
                } else {
                    self.dist.quitar(EXPLORADOR);
                    if self.foco == Foco::Explorador {
                        self.foco = Foco::Editor;
                    }
                }
            }
            id::VER_TERMINAL => {
                self.ver_terminal = !self.ver_terminal;
                if self.ver_terminal {
                    self.dist.dividir(EDITOR, TERMINAL, false, 700, true);
                    self.foco = Foco::Terminal;
                } else {
                    self.dist.quitar(TERMINAL);
                    if self.foco == Foco::Terminal {
                        self.foco = Foco::Editor;
                    }
                }
            }
            id::VER_MINIMAPA => {
                let si = !self.editores.first().is_some_and(|e| e.minimapa);
                for e in self.editores.iter_mut() {
                    e.minimapa = si;
                }
            }
            id::TEMA => {
                self.paleta = paleta(!self.paleta.oscura);
                self.marcar_git();
            }
            id::ATAJOS => {
                let abierto = self.dialogos.abrir(
                dialogos::ATAJOS,
                "Ctrl+O abrir carpeta · Ctrl+Mayús+N nuevo proyecto · Ctrl+S guardar · Ctrl+Mayús+S guardar todo · Ctrl+W cerrar pestaña · Ctrl+Tab otra pestaña · Ctrl+B explorador · Ctrl+J terminal (y pasar el foco) · Ctrl+Q salir. En la terminal, Ctrl+Mayús+V pega.",
                self.pantalla_rect(),
                );
                self.si_no_abrio(abierto);
            }
            id::ACERCA => {
                let abierto = self.dialogos.abrir(dialogos::ACERCA, "Hecho entero con RustGraph: sin escritorio gráfico, sin memoria dinámica y sin libc. Software libre (GPLv3).", self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
            _ => {}
        }
    }

    /// La respuesta del diálogo a lo que estaba pendiente.
    fn responder(&mut self, r: Respuesta) {
        let p = core::mem::replace(&mut self.pendiente, Pendiente::Nada);
        let boton = match r {
            Respuesta::Boton(b) => Some(b),
            Respuesta::Cancelar => None,
        };
        match (p, boton) {
            (Pendiente::NuevoArchivo(c) | Pendiente::NuevaCarpeta(c), Some(0)) => {
                let mut nombre = [0u8; 255];
                let escrito = self.dialogos.escrito(if matches!(p, Pendiente::NuevoArchivo(_)) { dialogos::NUEVO_ARCHIVO } else { dialogos::NUEVA_CARPETA });
                let t = escrito.texto().trim();
                let n = t.len().min(255);
                nombre[..n].copy_from_slice(&t.as_bytes()[..n]);
                let nombre = &nombre[..n];
                if !nombre_valido(nombre) {
                    self.avisar("Nombre inválido (sin «/» y no vacío)", true);
                    return;
                }
                let Some(mut r) = self.ruta_de(c) else { return };
                if r.unir(nombre).is_err() {
                    return;
                }
                let archivo = matches!(p, Pendiente::NuevoArchivo(_));
                let hecho = if archivo { operaciones::crear_archivo(&r) } else { operaciones::crear_carpeta(&r) };
                match hecho {
                    Ok(()) => {
                        self.recargar_carpeta(c);
                        if archivo {
                            self.abrir_archivo(r.como_bytes());
                        }
                    }
                    Err(e) if e.0 == k::EEXIST => self.avisar("Ya existe uno con ese nombre", true),
                    Err(_) => self.avisar("No se pudo crear", true),
                }
            }
            (Pendiente::Renombrar(nodo), Some(0)) => {
                let mut nombre = [0u8; 255];
                let escrito = self.dialogos.escrito(dialogos::RENOMBRAR);
                let t = escrito.texto().trim();
                let n = t.len().min(255);
                nombre[..n].copy_from_slice(&t.as_bytes()[..n]);
                let nombre = &nombre[..n];
                if !nombre_valido(nombre) {
                    self.avisar("Nombre inválido (sin «/» y no vacío)", true);
                    return;
                }
                let (Some(viejo), Some(padre)) = (self.ruta_de(nodo), self.arbol.padre(nodo)) else { return };
                let Some(mut nuevo) = self.ruta_de(padre) else { return };
                if nuevo.unir(nombre).is_err() || nuevo.como_bytes() == viejo.como_bytes() {
                    return;
                }
                match operaciones::renombrar(&viejo, &nuevo) {
                    Ok(()) => {
                        self.corregir_pestanas(viejo.como_bytes(), Some(&nuevo));
                        if self.copiado.as_ref().is_some_and(|c| operaciones::esta_dentro(c.como_bytes(), viejo.como_bytes())) {
                            self.copiado = None;
                        }
                        self.recargar_carpeta(padre);
                        self.avisar("Renombrado", false);
                    }
                    Err(e) if e.0 == k::EEXIST => self.avisar("Ya existe uno con ese nombre", true),
                    Err(_) => self.avisar("No se pudo renombrar", true),
                }
            }
            (Pendiente::Eliminar(nodo), Some(0)) => {
                let (Some(r), Some(padre), Some(papelera)) = (self.ruta_de(nodo), self.arbol.padre(nodo), self.papelera()) else {
                    self.avisar("No se encontró la papelera", true);
                    return;
                };
                match operaciones::a_la_papelera(&r, &papelera, k::ahora_unix()) {
                    Ok(()) => {
                        self.corregir_pestanas(r.como_bytes(), None);
                        if self.copiado.as_ref().is_some_and(|c| operaciones::esta_dentro(c.como_bytes(), r.como_bytes())) {
                            self.copiado = None;
                        }
                        self.recargar_carpeta(padre);
                        self.avisar("Mandado a la papelera", false);
                    }
                    Err(_) => self.avisar("No se pudo mandar a la papelera (¿está en otro disco?)", true),
                }
            }
            (Pendiente::CerrarCambios(ranura), Some(0)) => {
                if self.guardar(ranura) {
                    self.quitar_ranura(ranura);
                }
            }
            (Pendiente::CerrarCambios(ranura), Some(1)) => self.quitar_ranura(ranura),
            (Pendiente::SalirCambios, Some(0)) => {
                if self.guardar_todo() {
                    self.salir = true;
                }
            }
            (Pendiente::SalirCambios, Some(1)) => self.salir = true,
            (Pendiente::CambiarProyecto | Pendiente::CerrarProyecto, Some(b @ (0 | 1))) => {
                if b == 0 && !self.guardar_todo() {
                    return;
                }
                // Descartar: los editores quedan sin cambios (se cierran igual).
                for e in self.editores.iter_mut() {
                    e.marcar_guardado();
                }
                if p == Pendiente::CerrarProyecto {
                    self.cerrar_proyecto();
                } else if let Some(r) = self.proyecto_siguiente.take() {
                    self.abrir_proyecto(r.como_bytes());
                }
            }
            (Pendiente::ReemplazarProyecto, Some(0)) => self.reemplazar_en_proyecto(),
            _ => {}
        }
    }

    // ── Buscar en el proyecto ───────────────────────────────────────

    /// Lo que pidió el panel de búsqueda.
    fn accion_buscar(&mut self, a: panel_buscar::AccionBuscar) {
        match a {
            panel_buscar::AccionBuscar::Buscar => self.buscar_en_proyecto(),
            panel_buscar::AccionBuscar::Abrir(i) => self.abrir_resultado(i),
            panel_buscar::AccionBuscar::ReemplazarTodo => {
                // Lo que se reemplaza es lo que se ve: si cambió lo escrito, se busca otra vez.
                let b = &self.busqueda;
                if b.patron() != self.panel_buscar.buscar().bytes() || b.op != self.panel_buscar.opciones() {
                    self.buscar_en_proyecto();
                }
                let b = &self.busqueda;
                if b.coincidencias == 0 {
                    return;
                }
                let mut t = [0u8; 300];
                let mut w = Escritor { b: &mut t, n: 0 };
                let s_ = |n: usize| if n == 1 { "" } else { "s" };
                let _ = core::fmt::Write::write_fmt(
                    &mut w,
                    format_args!(
                        "¿Cambiar {} resultado{} en {} archivo{} por «{}»? Los archivos abiertos quedan con los cambios sin guardar (se puede deshacer); los cerrados se guardan.",
                        b.coincidencias,
                        s_(b.coincidencias),
                        b.archivos,
                        s_(b.archivos),
                        self.panel_buscar.reemplazar().texto()
                    ),
                );
                let n = w.n;
                self.pendiente = Pendiente::ReemplazarProyecto;
                let abierto = self.dialogos.abrir(dialogos::REEMPLAZAR, texto_de(&t[..n]), self.pantalla_rect());
                self.si_no_abrio(abierto);
            }
        }
    }

    /// Busca lo escrito en el panel en todos los archivos de texto del proyecto (en los abiertos,
    /// lo que tiene el editor).
    fn buscar_en_proyecto(&mut self) {
        let Some(raiz) = self.proyecto.as_ref() else { return };
        let (git, editores, rutas) = (&self.git, &*self.editores, &self.rutas);
        let abierto = |r: &[u8]| -> Option<&[u8]> { (0..editores.len()).find(|&i| rutas[i].as_ref().is_some_and(|x| x.como_bytes() == r)).map(|i| editores[i].texto()) };
        self.busqueda.buscar(raiz.como_bytes(), self.panel_buscar.buscar().bytes(), self.panel_buscar.opciones(), self.lectura, &mut |rel| es_ignorado(git, rel), &abierto);
        self.panel_buscar.nuevos_resultados();
    }

    /// Abre la fila `i` de los resultados: el archivo, y si es una línea, con lo encontrado
    /// elegido.
    fn abrir_resultado(&mut self, i: usize) {
        let Some(f) = self.busqueda.fila(i).copied() else { return };
        let Some(archivo) = self.busqueda.fila(f.archivo as usize).copied() else { return };
        let mut rel = [0u8; kernel::RUTA_MAX];
        let t = self.busqueda.texto(&archivo).as_bytes();
        rel[..t.len()].copy_from_slice(t);
        let rel = &rel[..t.len()];
        if f.linea == 0 {
            self.ir_a_ubicacion(rel, 1, 0);
            return;
        }
        self.ir_a_ubicacion(rel, f.linea, f.columna);
        let largo = self.busqueda.patron().len();
        if let Some(rn) = self.ranura_activa().filter(|_| self.foco == Foco::Editor) {
            let e = &mut self.editores[rn];
            let (a, _) = e.seleccion();
            if rustgraph_editor::coincide(e.texto(), a, self.busqueda.patron(), self.busqueda.op, None) {
                e.ir_a(a + largo, true);
            }
        }
    }

    /// Cambia lo encontrado por lo escrito en «Reemplazar»: en los abiertos, en el editor (un
    /// paso de deshacer, sin guardar); en los cerrados, en el disco.
    fn reemplazar_en_proyecto(&mut self) {
        let Some(raiz) = self.proyecto.clone() else { return };
        let mut nuevo = [0u8; rustgraph_interfaz::campo::CAP_CAMPO];
        let reemplazo = self.panel_buscar.reemplazar();
        let t = reemplazo.bytes();
        nuevo[..t.len()].copy_from_slice(t);
        let nuevo = &nuevo[..t.len()];
        let mut patron = [0u8; busqueda::MAX_PATRON];
        let pb = self.busqueda.patron();
        patron[..pb.len()].copy_from_slice(pb);
        let patron = &patron[..pb.len()];
        let op = self.busqueda.op;
        let (mut cambios, mut archivos, mut fallas) = (0usize, 0usize, 0usize);
        for i in 0..self.busqueda.filas() {
            let Some(f) = self.busqueda.fila(i).copied().filter(|f| f.linea == 0) else { continue };
            let mut ruta = raiz.clone();
            if ruta.unir(self.busqueda.texto(&f).as_bytes()).is_err() {
                fallas += 1;
                continue;
            }
            let abierto = (0..self.editores.len()).find(|&k| self.rutas[k].as_ref().is_some_and(|x| x.como_bytes() == ruta.como_bytes()));
            let hechos = match abierto {
                Some(k) => {
                    let r = self.editores[k].reemplazar_todo(patron, nuevo, op);
                    if r.sin_lugar {
                        fallas += 1;
                    }
                    if let Some(p) = self.pestanas.buscar_dato(k as u32) {
                        self.pestanas.marcar_modificada(p, self.editores[k].modificado());
                    }
                    r.cuantos
                }
                None => match busqueda::reemplazar_en_disco(&ruta, patron, nuevo, op, self.lectura) {
                    Ok(c) => c,
                    Err(_) => {
                        fallas += 1;
                        0
                    }
                },
            };
            if hechos > 0 {
                cambios += hechos;
                archivos += 1;
            }
        }
        // Lo que quedó (nada, si salió todo bien).
        self.buscar_en_proyecto();
        self.pedir_git();
        self.indice_pedido = true;
        let mut t = [0u8; 120];
        let mut w = Escritor { b: &mut t, n: 0 };
        let _ = core::fmt::Write::write_fmt(&mut w, format_args!("{cambios} en {archivos} archivo{}", if archivos == 1 { "" } else { "s" }));
        let n = w.n;
        self.n_detalle = n.min(self.detalle.len());
        self.detalle[..self.n_detalle].copy_from_slice(&t[..self.n_detalle]);
        if fallas > 0 {
            self.avisar_con_detalle("Hubo archivos que no se pudieron cambiar", true);
        } else {
            self.avisar_con_detalle("Reemplazado", false);
        }
    }

    /// Para las pruebas: responde el diálogo de entrada con `texto` y «Aceptar».
    #[cfg(test)]
    fn responder_con_texto(&mut self, texto: &str) {
        let p = self.pendiente;
        let e = match p {
            Pendiente::NuevoArchivo(_) => dialogos::NUEVO_ARCHIVO,
            Pendiente::NuevaCarpeta(_) => dialogos::NUEVA_CARPETA,
            _ => dialogos::RENOMBRAR,
        };
        assert!(self.dialogos.pedir(e, "", texto, self.pantalla_rect()), "la respuesta de la prueba entra");
        self.dialogos.cerrar();
        self.pendiente = p;
        self.responder(Respuesta::Boton(0));
    }

    // ── Geometría ───────────────────────────────────────────────────

    pub const fn pantalla_rect(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    /// La barra de menús (a la derecha del cangrejo).
    fn rect_barra(&self) -> Rect {
        Rect::new(ANCHO_LOGO as i32, 0, self.w.saturating_sub(ANCHO_LOGO), ALTO_BARRA)
    }

    fn rect_estado(&self) -> Rect {
        Rect::new(0, self.h as i32 - ALTO_ESTADO as i32, self.w, ALTO_ESTADO)
    }

    /// El lugar de trabajo (entre la barra de menús y la de estado).
    fn rect_trabajo(&self) -> Rect {
        Rect::new(0, ALTO_BARRA as i32, self.w, self.h.saturating_sub(ALTO_BARRA + ALTO_ESTADO))
    }

    fn rect_archivos(&self) -> Rect {
        let (w, h) = (self.w.saturating_sub(80).min(900), self.h.saturating_sub(80).min(580));
        Rect::new((self.w - w) as i32 / 2, (self.h - h) as i32 / 2, w, h)
    }

    /// El árbol dentro del panel del explorador (debajo del título «EXPLORADOR»). El mismo
    /// rectángulo para dibujar y para los clics.
    /// La pestaña «Terminal» o «IA» en el título del panel de abajo.
    fn pestana_abajo(r: Rect, l: Abajo) -> Rect {
        let f = &Fuente::PEQUENA;
        let w1 = ancho_texto_con("TERMINAL", f) + 8;
        let (x, w) = match l {
            Abajo::Terminal => (r.x + 8, w1),
            Abajo::Ia => (r.x + 8 + w1 as i32 + 10, ancho_texto_con("IA …", f) + 8),
        };
        Rect::new(x, r.y + 1, w, ALTO_TITULO_EXPLORADOR - 2)
    }

    /// Lo de adentro del panel de abajo (sin su título).
    fn area_abajo(r: Rect) -> Rect {
        Rect::new(r.x, r.y + ALTO_TITULO_EXPLORADOR as i32, r.w, r.h.saturating_sub(ALTO_TITULO_EXPLORADOR))
    }

    /// La pestaña «Explorador» o «Buscar» en el título del panel de la izquierda.
    fn pestana_lateral(r: Rect, l: Lateral) -> Rect {
        let f = &Fuente::PEQUENA;
        let w1 = ancho_texto_con("EXPLORADOR", f) + 8;
        let (x, w) = match l {
            Lateral::Explorador => (r.x + 8, w1),
            Lateral::Buscar => (r.x + 8 + w1 as i32 + 10, ancho_texto_con("BUSCAR", f) + 8),
        };
        Rect::new(x, r.y + 1, w, ALTO_TITULO_EXPLORADOR - 2)
    }

    fn area_arbol(r: Rect) -> Rect {
        Rect::new(r.x, r.y + ALTO_TITULO_EXPLORADOR as i32, r.w, r.h.saturating_sub(ALTO_TITULO_EXPLORADOR))
    }

    /// Las pestañas y el editor dentro del panel del editor.
    fn partes_editor(r: Rect) -> (Rect, Rect) {
        let a = ALTO_PESTANAS as u32;
        (Rect::new(r.x, r.y, r.w, a.min(r.h)), Rect::new(r.x, r.y + a as i32, r.w, r.h.saturating_sub(a)))
    }

    // Bienvenida: el bloque central, sus dos botones y las filas de recientes.
    fn rect_bienvenida(&self) -> Rect {
        let t = self.rect_trabajo();
        let (w, h) = (t.w.saturating_sub(80).min(760), t.h.saturating_sub(60).min(560));
        Rect::new(t.x + (t.w - w) as i32 / 2, t.y + (t.h - h) as i32 / 2, w, h)
    }

    fn boton_bienvenida(&self, i: usize) -> Rect {
        let b = self.rect_bienvenida();
        Rect::new(b.x + 32 + i as i32 * 210, b.y + 110, 190, 40)
    }

    fn fila_reciente(&self, i: usize) -> Rect {
        let b = self.rect_bienvenida();
        Rect::new(b.x + 24, b.y + 210 + i as i32 * 50, b.w.saturating_sub(48), 46)
    }

    /// La ✕ de la fila `i`: la saca de los recientes.
    fn quitar_reciente_rect(&self, i: usize) -> Rect {
        let f = self.fila_reciente(i);
        Rect::new(f.right() as i32 - 40, f.y + 7, 32, 32)
    }

    /// Saca el proyecto `i` de los recientes (la carpeta no se toca).
    pub fn quitar_reciente(&mut self, i: usize) {
        if i >= MAX_RECIENTES || self.recientes[i].is_none() {
            return;
        }
        for k in i..MAX_RECIENTES - 1 {
            self.recientes[k] = self.recientes[k + 1].take();
        }
        self.recientes[MAX_RECIENTES - 1] = None;
        self.recientes_cambiados = true;
        self.avisar("Quitado de los recientes (la carpeta queda en el disco)", false);
    }

    // ── Eventos ─────────────────────────────────────────────────────

    pub fn evento(&mut self, ev: &Evento) {
        self.sucio = true;
        self.habilitar_menus();
        match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) | Evento::MouseAuxClick(p) => self.raton = p,
            Evento::TeclaLiberada(t) => {
                self.teclado.registrar(t, false);
            }
            Evento::TeclaPresionada(t) => {
                self.teclado.registrar(t, true);
            }
            Evento::Salir => {
                self.ejecutar(id::SALIR);
                return;
            }
            _ => {}
        }
        // 1. Lo modal: el diálogo de archivos y los diálogos.
        if self.archivos_abierto {
            let area = self.rect_archivos();
            if let (_, Some(r)) = self.archivos.procesar(ev, area) {
                self.archivos_abierto = false;
                if r == RespuestaDialogo::Aceptar {
                    let elegida = Ruta::de(self.archivos.ruta_elegida()).ok();
                    match (self.pedido_carpeta, elegida) {
                        (PedidoCarpeta::Abrir, Some(c)) => self.abrir_proyecto(c.como_bytes()),
                        (PedidoCarpeta::DondeCrear, Some(c)) => self.form.fijar_ubicacion(c.como_bytes()),
                        _ => {}
                    }
                }
            }
            return;
        }
        if self.lanzador.abierto {
            let pantalla = self.pantalla_rect();
            let barra = &self.barra;
            if let Some(AccionLanzador::Ejecutar(id)) = self.lanzador.procesar(ev, pantalla, &self.teclado, MENUS, &|id| barra.habilitado(id)) {
                self.ejecutar(id);
            }
            return;
        }
        if self.form_git.abierta {
            let pantalla = self.pantalla_rect();
            let teclado = self.teclado;
            if self.form_git.procesar(ev, pantalla, &teclado) == Some(form_git::AccionGit::Aceptar) {
                let t = match self.form_git.modo {
                    form_git::ModoGit::Confirmar => git::Tarea::Confirmar { todo: self.form_git.todo },
                    form_git::ModoGit::Subir => git::Tarea::Subir,
                    form_git::ModoGit::Bajar => git::Tarea::Bajar,
                };
                let mensaje = self.form_git.mensaje();
                let m = mensaje.texto().trim().as_bytes();
                let n = m.len().min(self.texto_tarea.len() - 1);
                self.texto_tarea[..n].copy_from_slice(&m[..n]);
                self.texto_tarea[n] = 0;
                self.tarea = Some(t);
                self.avisar(match t {
                    git::Tarea::Subir => "Subiendo…",
                    git::Tarea::Bajar => "Bajando…",
                    _ => "Confirmando…",
                }, false);
            }
            return;
        }
        if self.form.abierta {
            let pantalla = self.pantalla_rect();
            let teclado = self.teclado;
            match self.form.procesar(ev, pantalla, &teclado) {
                Some(nuevo::AccionNuevo::Elegir) => self.abrir_dialogo_carpeta(PedidoCarpeta::DondeCrear),
                Some(nuevo::AccionNuevo::Cancelar) => self.form.abierta = false,
                Some(nuevo::AccionNuevo::Crear) => {
                    let padre = self.form.ubicacion.clone();
                    let (nombre, n) = self.form.nombre_valido().unwrap_or(([0; nuevo::MAX_NOMBRE], 0));
                    let (lib, ws) = (self.form.libreria, self.form.workspace == Some(true));
                    if self.crear_proyecto(&padre, texto_de(&nombre[..n]), lib, ws) {
                        self.form.abierta = false;
                    }
                }
                None => {}
            }
            return;
        }
        if self.dialogos.abierto() {
            if let Some(r) = self.dialogos.procesar(ev, self.raton, &self.teclado) {
                self.responder(r);
            }
            return;
        }
        // El menú del botón derecho, si está abierto.
        if self.menu.abierto() {
            let pantalla = self.pantalla_rect();
            if let (_, Some(a)) = self.menu.procesar(ev, pantalla) {
                let nodo = self.menu_nodo.take();
                self.accion_explorador(a, nodo);
            }
            return;
        }
        // 2. La barra de menús.
        let barra = self.rect_barra();
        let (_, elegido) = self.barra.procesar(ev, barra);
        if let Some(a) = elegido {
            self.ejecutar(a);
            return;
        }
        if self.barra.esta_abierto() {
            return;
        }
        // 3. Los atajos.
        if let Evento::TeclaPresionada(t) = *ev {
            if self.atajo(t) {
                return;
            }
        }
        // 4. La pantalla.
        match self.pantalla {
            Pantalla::Bienvenida => self.evento_bienvenida(ev),
            Pantalla::Trabajo => self.evento_trabajo(ev),
        }
    }

    /// Los atajos de teclado. `true` si la tecla era uno.
    fn atajo(&mut self, t: u32) -> bool {
        if t == codigo::F1 {
            self.ejecutar(id::ATAJOS);
            return true;
        }
        if t == codigo::F5 && self.proyecto.is_some() {
            self.ejecutar(id::GIT_ACTUALIZAR);
            return true;
        }
        if !self.teclado.ctrl {
            return false;
        }
        let mayus = self.teclado.mayus;
        let accion = match self.teclado.letra(t) {
            Some('o') => id::ABRIR_CARPETA,
            Some('n') if mayus => id::NUEVO_PROYECTO,
            Some('g') if mayus => id::GIT_CONFIRMAR,
            Some('f') if mayus => id::BUSCAR_PROYECTO,
            Some('p') if mayus => id::ORDENES,
            Some('i') if mayus => id::IA_PREGUNTAR,
            Some('u') if mayus => id::GIT_SUBIR,
            Some('s') if mayus => id::GUARDAR_TODO,
            Some('s') => id::GUARDAR,
            Some('w') => id::CERRAR_PESTANA,
            Some('q') => id::SALIR,
            Some('b') => id::VER_EXPLORADOR,
            Some('j') => {
                // Con la terminal a la vista: pasa el foco (y vuelve al editor).
                if self.ver_terminal && self.pantalla == Pantalla::Trabajo {
                    self.foco = if self.foco == Foco::Terminal { Foco::Editor } else { Foco::Terminal };
                    return true;
                }
                id::VER_TERMINAL
            }
            _ if t == codigo::TAB && self.pantalla == Pantalla::Trabajo => {
                let n = self.pestanas.cantidad();
                if n > 0 {
                    let i = self.pestanas.activa().map_or(0, |a| if mayus { (a + n - 1) % n } else { (a + 1) % n });
                    self.pestanas.elegir(i);
                    self.foco = Foco::Editor;
                }
                return true;
            }
            _ => return false,
        };
        self.ejecutar(accion);
        true
    }

    fn evento_bienvenida(&mut self, ev: &Evento) {
        let Evento::MouseClick(p) = *ev else { return };
        if self.boton_bienvenida(0).contains(p) {
            self.ejecutar(id::NUEVO_PROYECTO);
        } else if self.boton_bienvenida(1).contains(p) {
            self.ejecutar(id::ABRIR_CARPETA);
        } else if let Some(i) = (0..MAX_RECIENTES).find(|&i| self.recientes[i].is_some() && self.quitar_reciente_rect(i).contains(p)) {
            self.quitar_reciente(i);
        } else if let Some(i) = (0..MAX_RECIENTES).find(|&i| self.recientes[i].is_some() && self.fila_reciente(i).contains(p)) {
            if let Some(r) = self.recientes[i].clone() {
                self.abrir_proyecto(r.como_bytes());
            }
        }
    }

    fn evento_trabajo(&mut self, ev: &Evento) {
        let area = self.rect_trabajo();
        if self.dist.procesar(ev, area) || self.dist.arrastrando() {
            return;
        }
        // La caja de las opciones de la IA (la lleva el director), antes que nadie: si toma el
        // suceso, nadie más lo ve (aunque el ratón salga del panel).
        if self.abajo == Abajo::Ia {
            if let Some(r) = self.dist.rect_de(TERMINAL, area) {
                let (corriendo, m, hay_codigo) = self.estado_ia();
                let teclado = self.teclado;
                let en = self.panel_ia.caja_evento(ev, self.raton, &teclado, self.foco == Foco::Terminal, Self::area_abajo(r), corriendo, hay_codigo, texto_de(&m.0[..m.1]));
                self.sucio |= en.cambio;
                if en.enfoco {
                    self.foco = Foco::Terminal;
                }
                if self.panel_ia.tomar_no_entra() {
                    self.avisar("Las opciones de la IA no entran en el panel: agrandalo (quedaron donde estaban)", true);
                }
                if let Some(a) = en.accion {
                    self.accion_ia(a);
                }
                if en.tomado {
                    self.sucio = true;
                    return;
                }
            }
        }
        // Un clic elige el panel que recibe el teclado.
        let panel_en = |p: Point2D| {
            let mut en = None;
            self.dist.paneles(area, |id, r| {
                if r.contains(p) {
                    en = Some(id);
                }
            });
            en
        };
        if let Evento::MouseClick(p) | Evento::MouseAuxClick(p) = *ev {
            self.foco = match panel_en(p) {
                Some(EXPLORADOR) => Foco::Explorador,
                Some(TERMINAL) => Foco::Terminal,
                Some(EDITOR) => Foco::Editor,
                _ => self.foco,
            };
        }
        // El ratón va al panel que tiene abajo; el teclado, al que tiene el foco.
        let destino = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseAuxClick(p) => panel_en(p),
            Evento::Rueda(_) => panel_en(self.raton),
            _ => Some(match self.foco {
                Foco::Explorador => EXPLORADOR,
                Foco::Editor => EDITOR,
                Foco::Terminal => TERMINAL,
            }),
        };
        // Soltar el botón va a todos (cada uno sabe si estaba arrastrando).
        let a_todos = matches!(ev, Evento::MouseSuelto(_));
        let (r_explorador, r_editor, r_terminal) = (self.dist.rect_de(EXPLORADOR, area), self.dist.rect_de(EDITOR, area), self.dist.rect_de(TERMINAL, area));
        // Las pestañas del panel de la izquierda: «Explorador» y «Buscar».
        if let (Evento::MouseClick(p), Some(r)) = (ev, r_explorador) {
            if let Some(l) = [Lateral::Explorador, Lateral::Buscar].into_iter().find(|&l| Self::pestana_lateral(r, l).contains(*p)) {
                self.lateral = l;
                if l == Lateral::Buscar {
                    self.panel_buscar.enfocar("");
                }
                return;
            }
        }
        if (a_todos || destino == Some(EXPLORADOR)) && self.lateral == Lateral::Buscar {
            if let Some(r) = r_explorador {
                let area = Self::area_arbol(r);
                if let Evento::TeclaPresionada(codigo::ESC) = ev {
                    self.foco = Foco::Editor;
                } else if let Some(a) = self.panel_buscar.procesar(ev, area, &self.teclado, self.busqueda.filas()) {
                    self.accion_buscar(a);
                }
            }
        }
        if (a_todos || destino == Some(EXPLORADOR)) && self.lateral == Lateral::Explorador {
            if let Some(r) = r_explorador {
                self.arbol.foco = self.foco == Foco::Explorador;
                // Las teclas del explorador: F2, Supr, Ctrl+C y Ctrl+V.
                if let (Evento::TeclaPresionada(t), Foco::Explorador) = (*ev, self.foco) {
                    let elegido = self.arbol.elegido();
                    let accion = match (t, self.teclado.ctrl, self.teclado.letra(t)) {
                        (codigo::F2, _, _) => Some(id::RENOMBRAR),
                        (codigo::SUPRIMIR, _, _) => Some(id::ELIMINAR),
                        (_, true, Some('c')) => Some(id::COPIAR),
                        (_, true, Some('v')) => Some(id::PEGAR),
                        _ => None,
                    };
                    if let Some(a) = accion {
                        self.accion_explorador(a, elegido);
                        return;
                    }
                }
                match self.arbol.procesar(ev, Self::area_arbol(r)) {
                    (_, Some(AccionArbol::Abrir(n))) => self.abrir_nodo(n),
                    (_, Some(AccionArbol::Alternar(n))) => self.cargar_carpeta(n),
                    (_, Some(AccionArbol::Menu { nodo, punto })) => {
                        self.menu_nodo = nodo;
                        let abierto = self.menu.abrir(MENU_EXPLORADOR, punto);
                        debug_assert!(abierto, "el menú del explorador entra en MAX_ITEMS");
                        self.menu.apagar(id::PEGAR, self.copiado.is_none());
                        let raiz = nodo.is_none_or(|n| self.arbol.padre(n).is_none());
                        for a in [id::RENOMBRAR, id::ELIMINAR, id::COPIAR] {
                            self.menu.apagar(a, raiz);
                        }
                    }
                    _ => {}
                }
            }
        }
        if a_todos || destino == Some(EDITOR) {
            if let Some(r) = r_editor {
                let (pest, ed) = Self::partes_editor(r);
                match self.pestanas.procesar(ev, pest) {
                    (_, Some(AccionPestana::Elegir(_))) => self.foco = Foco::Editor,
                    (_, Some(AccionPestana::Cerrar(i))) => self.cerrar_pestana(i),
                    _ => {
                        if let Some(rn) = self.ranura_activa() {
                            let e = &mut self.editores[rn];
                            e.poner_foco(self.foco == Foco::Editor);
                            // Completa con lo del proyecto y avisa lo que la norma no permite
                            // (salvo en las pruebas y los ejemplos).
                            let ruta = self.rutas[rn].as_ref().map_or(&b""[..], |r| r.como_bytes());
                            let de_prueba = [&b"/tests/"[..], b"/examples/", b"/benches/"].iter().any(|d| ruta.windows(d.len()).any(|w| w == *d))
                                || ruta.ends_with(b"tests.rs")
                                || e.texto()[..e.seleccion().1].windows(12).any(|w| w == b"#[cfg(test)]");
                            let rs = ruta.ends_with(b".rs");
                            let fuente = indice::FuenteLincat { indice: &self.indice, palabras: rs, avisos: rs && !de_prueba };
                            e.con_fuente(&fuente, |e| e.procesar(ev, ed));
                            let m = e.modificado();
                            if let Some(p) = self.pestanas.activa() {
                                self.pestanas.marcar_modificada(p, m);
                            }
                        }
                    }
                }
            }
        }
        // Las pestañas del panel de abajo: «Terminal» e «IA».
        if let (Evento::MouseClick(p), Some(r)) = (ev, r_terminal) {
            if let Some(l) = [Abajo::Terminal, Abajo::Ia].into_iter().find(|&l| Self::pestana_abajo(r, l).contains(*p)) {
                if l == Abajo::Ia {
                    self.mostrar_ia();
                } else {
                    self.abajo = Abajo::Terminal;
                }
                return;
            }
        }
        if (a_todos || destino == Some(TERMINAL)) && self.abajo == Abajo::Ia {
            if let Some(r) = r_terminal {
                self.panel_ia.procesar(ev, Self::area_abajo(r));
            }
        }
        if (a_todos || destino == Some(TERMINAL)) && self.abajo == Abajo::Terminal {
            if let Some(r) = r_terminal.map(Self::area_abajo) {
                // Ctrl+clic sobre una ubicación (`src/lib.rs:12:5`) abre el archivo ahí.
                if let (Evento::MouseClick(p), true) = (ev, self.teclado.ctrl) {
                    if let Some((u, _, texto)) = self.ubicacion_en(r, *p) {
                        self.ir_a_ubicacion(&texto[u.desde as usize..u.fin_ruta as usize], u.linea, u.columna);
                        return;
                    }
                }
                self.terminal.foco = self.foco == Foco::Terminal;
                self.terminal.procesar(ev, r);
            }
        }
    }

    /// La ubicación (`ruta:línea:columna`) que hay en la terminal bajo el punto `p`, con el texto
    /// de su renglón.
    fn ubicacion_en(&self, r: Rect, p: Point2D) -> Option<(ubicacion::Ubicacion, u16, [u8; TERMINAL_COLUMNAS as usize])> {
        let (c, f) = self.terminal.celda_en(r, &Fuente::MONO, p)?;
        let mut texto = [0u8; TERMINAL_COLUMNAS as usize];
        let n = self.terminal.texto_visible(f, &mut texto);
        let u = ubicacion::en(&texto[..n], c as usize)?;
        Some((u, f, texto))
    }

    /// Abre `ruta` (relativa a la carpeta del proyecto, como las escribe cargo) en la línea y
    /// la columna (1 = la primera; columna 0 = el principio).
    fn ir_a_ubicacion(&mut self, ruta: &[u8], linea: u32, columna: u32) {
        let completa = match (ruta.first(), &self.proyecto) {
            (Some(b'/'), _) => Ruta::de(ruta).ok(),
            (_, Some(p)) => {
                let mut r = p.clone();
                r.unir(ruta.strip_prefix(b"./").unwrap_or(ruta)).ok().map(|_| r)
            }
            _ => None,
        };
        let Some(r) = completa.filter(|r| k::estado(r.con_cero()).is_ok()) else {
            self.avisar("No se encontró ese archivo en el proyecto", true);
            return;
        };
        self.abrir_archivo(r.como_bytes());
        let Some(rn) = self.ranura_activa().filter(|&i| self.rutas[i].as_ref().is_some_and(|x| x.como_bytes() == r.como_bytes())) else { return };
        let e = &mut self.editores[rn];
        e.ir_a_linea(linea);
        // La columna, en caracteres (sin pasarse del fin de la línea).
        let ini = e.seleccion().0;
        let texto = e.texto();
        let mut pos = ini;
        for _ in 1..columna {
            match texto.get(pos) {
                None | Some(b'\n') => break,
                Some(&c) => pos += if c < 0x80 { 1 } else if c >= 0xF0 { 4 } else if c >= 0xE0 { 3 } else { 2 },
            }
        }
        e.ir_a(pos, false);
        self.foco = Foco::Editor;
    }

    /// Dibuja la pantalla entera si algo cambió (o si le toca parpadear al cursor). `true` si
    /// dibujó (hay que mostrarla).
    pub fn frame(&mut self, s: &Surface, ahora_ns: u64) -> bool {
        // El cursor del editor parpadea cada medio segundo.
        let fase = ahora_ns / 530_000_000;
        if fase != self.parpadeo && self.pantalla == Pantalla::Trabajo && self.foco == Foco::Editor {
            self.parpadeo = fase;
            self.sucio = true;
        }
        // El del campo del diálogo que pide un nombre, también.
        if self.dialogos.momento(ahora_ns) {
            self.sucio = true;
        }
        self.ajustar_terminal();
        if !self.sucio {
            return false;
        }
        self.sucio = false;
        self.dibujar(s, ahora_ns);
        true
    }

    /// La terminal toma el tamaño de su panel (y `main` se lo dice al programa).
    fn ajustar_terminal(&mut self) {
        let area = self.rect_trabajo();
        let Some(r) = self.dist.rect_de(TERMINAL, area).map(Self::area_abajo) else { return };
        let (c, f) = medida_para(r, &Fuente::MONO);
        let (c, f) = (c.clamp(2, TERMINAL_COLUMNAS), f.clamp(2, TERMINAL_FILAS));
        if (c, f) != self.tamano_terminal && self.terminal.redimensionar(c, f).is_ok() {
            self.tamano_terminal = (c, f);
            self.tamano_cambiado = true;
            self.sucio = true;
        }
    }

    fn dibujar(&mut self, s: &Surface, ahora: u64) {
        let p = self.paleta;
        s.clear(p.fondo);
        match self.pantalla {
            Pantalla::Bienvenida => self.dibujar_bienvenida(s, &p),
            Pantalla::Trabajo => self.dibujar_trabajo(s, &p, ahora),
        }
        self.dibujar_estado(s, &p);
        self.habilitar_menus();
        let barra = self.rect_barra();
        self.barra.dibujar(s, &p, barra);
        s.fill_rect(Rect::new(0, 0, ANCHO_LOGO, ALTO_BARRA), p.cabecera);
        Icono::Cangrejo.dibujar_centrado(s, ANCHO_LOGO as i32 / 2 + 4, ALTO_BARRA as i32 / 2, 30, p.acento);
        if self.form.abierta {
            s.velar(self.pantalla_rect(), Rgb::new(0, 0, 0), 140);
            let pant = self.pantalla_rect();
            self.form.dibujar(s, &p, pant);
        }
        if self.form_git.abierta {
            s.velar(self.pantalla_rect(), Rgb::new(0, 0, 0), 140);
            let pant = self.pantalla_rect();
            let mut rama = [0u8; 96];
            let n = self.git.rama().len().min(96);
            rama[..n].copy_from_slice(&self.git.rama()[..n]);
            self.form_git.dibujar(s, &p, pant, texto_de(&rama[..n]));
        }
        if self.lanzador.abierto {
            let barra = &self.barra;
            self.lanzador.dibujar(s, &p, self.pantalla_rect(), MENUS, &|id| barra.habilitado(id));
        }
        if self.archivos_abierto {
            let a = self.rect_archivos();
            s.velar(self.pantalla_rect(), Rgb::new(0, 0, 0), 140);
            self.archivos.dibujar(s, &p, a);
        }
        self.dialogos.dibujar(s, &p);
        // La caja de las opciones de la IA, encima de todo (puede salirse del panel).
        if self.abajo == Abajo::Ia && self.ver_terminal && self.pantalla == Pantalla::Trabajo {
            if let Some(r) = self.dist.rect_de(TERMINAL, self.rect_trabajo()) {
                let (_, m, _) = self.estado_ia();
                self.panel_ia.dibujar_caja(s, &p, Self::area_abajo(r), texto_de(&m.0[..m.1]));
            }
        }
        self.barra.dibujar_desplegable(s, &p);
        if self.menu.abierto() {
            let pant = self.pantalla_rect();
            self.menu.dibujar(s, &p, pant);
        }
        self.dibujar_cursor(s);
    }

    fn dibujar_bienvenida(&self, s: &Surface, p: &Paleta) {
        let b = self.rect_bienvenida();
        s.fill_rounded_rect(b, 12, p.vista);
        Icono::Cangrejo.dibujar(s, b.x + 24, b.y + 28, 64, p.acento);
        dibujar_texto_con(s, b.x + 100, b.y + 34, "RustGraph IDE", &Fuente::TITULO, p.texto);
        dibujar_texto_con(s, b.x + 100, b.y + 70, "Creá un proyecto nuevo o abrí uno existente", &Fuente::NORMAL, p.texto_tenue);
        for (i, (texto, icono)) in [("Nuevo proyecto", Icono::Mas), ("Abrir carpeta", Icono::Carpeta)].into_iter().enumerate() {
            let r = self.boton_bienvenida(i);
            let encima = r.contains(self.raton);
            let fondo = match (i, encima) {
                (0, true) => p.acento_hover(),
                (0, false) => p.acento,
                (_, true) => p.control_hover(),
                _ => p.control(),
            };
            let color = if i == 0 { p.sobre_acento } else { p.texto };
            s.fill_rounded_rect(r, 8, fondo);
            icono.dibujar(s, r.x + 14, r.y + 11, 18, color);
            dibujar_texto_con(s, r.x + 42, r.y + 10, texto, &Fuente::NORMAL, color);
        }
        dibujar_texto_con(s, b.x + 32, b.y + 178, "PROYECTOS RECIENTES", &Fuente::PEQUENA, p.texto_tenue);
        let mut alguno = false;
        for i in 0..MAX_RECIENTES {
            let Some(r) = self.recientes[i].as_ref() else { continue };
            let f = self.fila_reciente(i);
            if f.bottom() > b.bottom() {
                break;
            }
            alguno = true;
            if f.contains(self.raton) {
                s.fill_rounded_rect(f, 6, p.control_hover());
                s.fill_rect(Rect::new(f.x, f.y + 4, 3, f.h - 8), p.acento);
                // La ✕ para sacarlo de la lista (resaltada si el ratón está encima).
                let x = self.quitar_reciente_rect(i);
                if x.contains(self.raton) {
                    s.fill_rounded_rect(x, 6, p.destructivo);
                }
                Icono::Cerrar.dibujar(s, x.x, x.y, 32, if x.contains(self.raton) { Rgb::new(255, 255, 255) } else { p.texto_tenue });
            }
            Icono::Carpeta.dibujar(s, f.x + 10, f.y + 14, 18, p.texto);
            dibujar_texto_con(s, f.x + 38, f.y + 4, texto_de(nombre_de(r.como_bytes())), &Fuente::NEGRITA, p.texto);
            dibujar_texto_con(s, f.x + 38, f.y + 24, texto_de(r.como_bytes()), &Fuente::PEQUENA, p.texto_tenue);
        }
        if !alguno {
            dibujar_texto_con(s, b.x + 32, b.y + 212, "Todavía no hay ninguno.", &Fuente::NORMAL, p.texto_tenue);
        }
    }

    fn dibujar_trabajo(&mut self, s: &Surface, p: &Paleta, ahora: u64) {
        let area = self.rect_trabajo();
        let foco = self.foco;
        let mut paneles = [(0u16, Rect::new(0, 0, 0, 0)); 3];
        let mut n = 0;
        self.dist.paneles(area, |id, r| {
            if n < 3 {
                paneles[n] = (id, r);
                n += 1;
            }
        });
        for &(id, r) in &paneles[..n] {
            let s = &s.con_recorte(r);
            match id {
                EXPLORADOR => {
                    s.fill_rect(r, p.cabecera_inactiva);
                    for (l, t) in [(Lateral::Explorador, "EXPLORADOR"), (Lateral::Buscar, "BUSCAR")] {
                        let pr = Self::pestana_lateral(r, l);
                        let activa = self.lateral == l;
                        let color = match (activa, foco == Foco::Explorador) {
                            (true, true) => p.acento,
                            (true, false) => p.texto,
                            (false, _) => p.texto_tenue,
                        };
                        dibujar_texto_con(s, pr.x + 4, r.y + 6, t, &Fuente::PEQUENA, color);
                        if activa {
                            s.fill_rect(Rect::new(pr.x + 4, pr.bottom() as i32 - 3, pr.w.saturating_sub(8), 2), color);
                        } else if pr.contains(self.raton) {
                            p.resaltar(s, pr, 4);
                        }
                    }
                    if self.lateral == Lateral::Buscar {
                        let b = &self.busqueda;
                        let buscado = b.patron() == self.panel_buscar.buscar().bytes() && b.op == self.panel_buscar.opciones() && !b.patron().is_empty();
                        self.panel_buscar.dibujar(s, p, Self::area_arbol(r), b, buscado, foco == Foco::Explorador);
                    } else {
                        self.arbol.foco = foco == Foco::Explorador;
                        self.arbol.dibujar(s, p, Self::area_arbol(r), ahora);
                    }
                }
                EDITOR => {
                    let (pest, ed) = Self::partes_editor(r);
                    self.pestanas.dibujar(s, p, pest);
                    match self.ranura_activa() {
                        Some(rn) => {
                            let e = &mut self.editores[rn];
                            e.poner_foco(foco == Foco::Editor);
                            e.dibujar(s, p, ed, ahora);
                        }
                        None => {
                            s.fill_rect(ed, p.vista);
                            let t = "Abrí un archivo desde el explorador";
                            let w = ancho_texto_con(t, &Fuente::NORMAL) as i32;
                            dibujar_texto_con(s, ed.x + (ed.w as i32 - w) / 2, ed.y + ed.h as i32 / 2 - 10, t, &Fuente::NORMAL, p.texto_tenue);
                        }
                    }
                }
                TERMINAL => {
                    s.fill_rect(r, p.cabecera_inactiva);
                    let corriendo = self.ia_corriendo == Some(PedidoIa::Chat);
                    for (l, t) in [(Abajo::Terminal, "TERMINAL"), (Abajo::Ia, if corriendo { "IA …" } else { "IA" })] {
                        let pr = Self::pestana_abajo(r, l);
                        let activa = self.abajo == l;
                        let color = match (activa, foco == Foco::Terminal) {
                            (true, true) => p.acento,
                            (true, false) => p.texto,
                            (false, _) => p.texto_tenue,
                        };
                        dibujar_texto_con(s, pr.x + 4, r.y + 6, t, &Fuente::PEQUENA, color);
                        if activa {
                            s.fill_rect(Rect::new(pr.x + 4, pr.bottom() as i32 - 3, pr.w.saturating_sub(8), 2), color);
                        } else if pr.contains(self.raton) {
                            p.resaltar(s, pr, 4);
                        }
                    }
                    let r = Self::area_abajo(r);
                    if self.abajo == Abajo::Ia {
                        let estado = if self.ia_error {
                            "La IA local no respondió (Ollama en 127.0.0.1:11434). Mirá abajo el porqué."
                        } else {
                            "La IA corre en esta máquina (Ollama): nada sale de la computadora. Elegí código en el editor y tocá «Explicar» o «Revisar», o preguntá algo."
                        };
                        let (corriendo, m, _) = self.estado_ia();
                        self.panel_ia.dibujar(s, p, r, &self.conversacion, corriendo, estado, foco == Foco::Terminal, texto_de(&m.0[..m.1]));
                    } else {
                        s.fill_rect(r, p.vista);
                        self.terminal.foco = foco == Foco::Terminal;
                        self.terminal.dibujar(s, p, r, &Fuente::MONO);
                        // La ubicación bajo el ratón, subrayada (Ctrl+clic la abre).
                        if let Some((u, f, _)) = self.ubicacion_en(r, self.raton) {
                            self.terminal.subrayar(s, r, &Fuente::MONO, f, u.desde, u.hasta, p.acento);
                        }
                    }
                }
                _ => {}
            }
        }
        self.dist.dibujar(s, p, area);
    }

    fn dibujar_estado(&self, s: &Surface, p: &Paleta) {
        let r = self.rect_estado();
        s.fill_rect(r, p.cabecera_inactiva);
        s.fill_rect(Rect::new(r.x, r.y, r.w, 1), p.borde());
        let y = r.y + 5;
        // A la izquierda: el aviso o el archivo; a la derecha: línea, columna y lenguaje. Sobre
        // una ubicación de la terminal, cómo abrirla.
        let sobre_ubicacion = self.pantalla == Pantalla::Trabajo
            && self.abajo == Abajo::Terminal
            && self.dist.rect_de(TERMINAL, self.rect_trabajo()).and_then(|t| self.ubicacion_en(Self::area_abajo(t), self.raton)).is_some();
        if sobre_ubicacion {
            dibujar_texto_con(s, r.x + 12, y, "Ctrl+clic: abrir el archivo en esa línea", &Fuente::PEQUENA, p.acento);
        } else if !self.aviso.is_empty() {
            let color = if self.aviso_error { p.destructivo } else { p.acento };
            dibujar_texto_con(s, r.x + 12, y, self.aviso, &Fuente::PEQUENA, color);
            if self.n_detalle > 0 {
                let x = r.x + 12 + ancho_texto_con(self.aviso, &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, x, y, ": ", &Fuente::PEQUENA, color);
                let x = x + ancho_texto_con(": ", &Fuente::PEQUENA) as i32;
                dibujar_texto_con(s, x, y, texto_de(&self.detalle[..self.n_detalle]), &Fuente::PEQUENA, p.texto);
            }
        } else if let Some(rn) = self.ranura_activa().filter(|_| self.pantalla == Pantalla::Trabajo) {
            if let Some(ruta) = self.rutas[rn].as_ref() {
                let base = self.proyecto.as_ref().map_or(0, |x| x.como_bytes().len() + 1);
                let rel = ruta.como_bytes().get(base..).unwrap_or(ruta.como_bytes());
                dibujar_texto_con(s, r.x + 12, y, texto_de(rel), &Fuente::PEQUENA, p.texto_tenue);
            }
        } else if let Some(pr) = self.proyecto.as_ref() {
            dibujar_texto_con(s, r.x + 12, y, texto_de(pr.como_bytes()), &Fuente::PEQUENA, p.texto_tenue);
        }
        // A la derecha de todo: la rama de git y cuánto falta subir y bajar.
        let mut derecha = r.right() as i32 - 14;
        if self.git_visto && !self.git.es_repo && self.pantalla == Pantalla::Trabajo {
            let t = "sin git (menú Git)";
            let ancho = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, derecha - ancho, y, t, &Fuente::PEQUENA, p.texto_tenue);
            derecha -= ancho + 24;
        }
        if self.git.es_repo && self.pantalla == Pantalla::Trabajo {
            let mut b = [0u8; 160];
            let mut w = Escritor { b: &mut b, n: 0 };
            let rama = if self.git.rama().is_empty() { "(sin rama)" } else { texto_de(self.git.rama()) };
            let _ = core::fmt::Write::write_fmt(&mut w, format_args!("rama {rama}"));
            if self.git.adelante > 0 {
                let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" · {} por subir", self.git.adelante));
            }
            if self.git.atras > 0 {
                let _ = core::fmt::Write::write_fmt(&mut w, format_args!(" · {} por bajar", self.git.atras));
            }
            let n = w.n;
            let t = texto_de(&b[..n]);
            let ancho = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, derecha - ancho, y, t, &Fuente::PEQUENA, p.acento);
            derecha -= ancho + 24;
        }
        if let Some(rn) = self.ranura_activa().filter(|_| self.pantalla == Pantalla::Trabajo) {
            let e = &self.editores[rn];
            let mut b = [0u8; 96];
            let mut w = Escritor { b: &mut b, n: 0 };
            let _ = core::fmt::Write::write_fmt(&mut w, format_args!("Línea {}, Col {}  ·  {}{}", e.linea_cursor(), e.columna_cursor() + 1, e.lenguaje().nombre, if e.modificado() { "  ·  sin guardar" } else { "" }));
            let n = w.n;
            let t = texto_de(&b[..n]);
            let ancho = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, derecha - ancho, y, t, &Fuente::PEQUENA, p.texto_tenue);
        }
    }

    fn dibujar_cursor(&self, s: &Surface) {
        rustgraph_interfaz::dibujar_puntero(s, self.raton);
    }
}

/// ¿Git ignora la ruta `rel` (relativa a la raíz del proyecto)?
fn es_ignorado(git: &git::Git, rel: &[u8]) -> bool {
    let mut si = false;
    git.recorrer(|r, e| si |= e == git::EstadoArchivo::Ignorado && r.strip_suffix(b"/").unwrap_or(r) == rel);
    si
}

/// Escribe texto con formato en un arreglo fijo (lo que no entra se corta).
pub(crate) struct Escritor<'b> {
    pub(crate) b: &'b mut [u8],
    pub(crate) n: usize,
}

impl core::fmt::Write for Escritor<'_> {
    fn write_str(&mut self, t: &str) -> core::fmt::Result {
        let mut l = t.len().min(self.b.len() - self.n);
        while !t.is_char_boundary(l) {
            l -= 1;
        }
        self.b[self.n..self.n + l].copy_from_slice(&t.as_bytes()[..l]);
        self.n += l;
        Ok(())
    }
}

/// El formulario «Nuevo proyecto».
pub mod busqueda;
pub mod conversacion;
pub mod dialogos;
pub mod form_git;
pub mod git;
pub mod ia;
pub mod indice;
pub mod nuevo;
/// Crear, renombrar, copiar y mandar a la papelera (el explorador).
pub mod operaciones;
pub mod panel_ia;
pub mod panel_buscar;
pub mod recorrer;
pub mod ubicacion;
pub mod usuario;
pub mod vigilancia;

#[cfg(test)]
mod tests;
