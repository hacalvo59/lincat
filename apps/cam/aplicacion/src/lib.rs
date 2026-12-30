//! CAM: edición, simulación y generación de G-code, construida solo con RustGraph.
//!
//! La lógica vive en `App` y no toca la pantalla ni los dispositivos de entrada
//! (eso lo hace `main.rs`), así se prueba sin hardware. Los archivos y la red sí
//! se usan directamente (con `kernel`).
//!
//! Etapa 1: inicio con los datos y el logo de la empresa; abrir, editar,
//! guardar y guardar como; importar DXF → G-code; simulación con la línea en
//! ejecución resaltada; exportar a USB o enviar por red a la CNC.
#![cfg_attr(not(test), no_std)]

mod abajo;
mod carteles;
mod divisor;
mod inicio;
mod capas;
mod cubo;
pub mod avisos;
pub mod barra;
pub mod barras;
pub mod cinta;
pub mod reproduccion;
pub mod config;
pub mod contextual;
pub mod dialogo_operacion;
pub mod diseno;
pub mod ensamble;
pub mod gestor;
pub mod herramientas;
mod herramienta_dibujo;
pub mod iconos;
pub mod masa;
pub mod material;
pub mod render3d;
pub mod tallado;
pub mod imagen_relieve;
pub mod trayectorias;
pub mod paneles;
pub mod proceso_ui;
pub mod informe;
pub mod previa;
pub mod ventana_informe;
pub mod propiedades_grupo;
pub mod ventana_torno;
pub mod torno;

use barras::{BarraChica, BarraEnsamble, BarraRapida};
use cinta::{Cinta, Comando, ALTO_BOTONES, ALTO_CINTA};
use paneles::IdPanel;
use config::{Config, TextoFijo};
use diseno::Diseno;
use core::fmt::Write;
use rustgraph_aspecto::Paleta;
use bus::Evento;
use herramientas::{RespuestaHerramientas, VentanaHerramientas};
use proceso_ui::{RespuestaProceso, VentanaProceso};
use cam_biblioteca::proceso::{capas_del_dibujo, generar_proceso_con, Proceso, PuntoCapa, RelieveCara};
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::maquina::{Clase, Maquina};
use cam_biblioteca::maquinas::Maquinas;
use cam_biblioteca::contorno::{Contorno, Elemento};
use cam_biblioteca::dxf::{self, ItemDxf};
use componentes::dialogo::{DialogoArchivo, ModoDialogo, RespuestaDialogo};
use rustgraph_interfaz::vista_archivos::VistaArchivos;
use componentes::editor::Editor;
use componentes::menu::{ItemMenu, Menu, ALTO_BARRA};
use componentes::reproduccion::{AccionReproduccion, Reproduccion, ALTO_REPRODUCCION};
use reproduccion::BarraReproduccion;
use componentes::teclado::{codigo, Teclado};
use componentes::vista::{linea_de_error, Camara, VistaTrayectoria};
use kernel::{self as k, Errno, Ruta};
use cam_biblioteca::simulacion::Reproductor;
use motor::q64::{Punto2 as P64, Punto3 as P3, Q64};
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const VERSION: &str = "0.1.0";

// ── Menús y barra de herramientas ────────────────────────────────────

pub mod id {
    pub const NUEVO: u16 = 1;
    pub const ABRIR: u16 = 2;
    pub const GUARDAR: u16 = 3;
    pub const GUARDAR_COMO: u16 = 4;
    pub const IMPORTAR_DXF: u16 = 5;
    pub const EXPORTAR_USB: u16 = 6;
    pub const ENVIAR_RED: u16 = 7;
    pub const SALIR: u16 = 8;
    pub const DESHACER: u16 = 10;
    pub const REHACER: u16 = 11;
    pub const CORTAR: u16 = 12;
    pub const COPIAR: u16 = 13;
    pub const PEGAR: u16 = 14;
    pub const SELECCIONAR_TODO: u16 = 15;
    pub const ISOMETRICA: u16 = 20;
    pub const SUPERIOR: u16 = 21;
    pub const FRONTAL: u16 = 22;
    pub const LATERAL: u16 = 23;
    pub const ENCUADRAR: u16 = 24;
    pub const TEMA: u16 = 25;
    pub const REPRODUCIR: u16 = 30;
    pub const DETENER: u16 = 31;
    pub const PASO: u16 = 32;
    pub const AL_INICIO: u16 = 33;
    pub const VER_MATERIAL: u16 = 105;
    pub const VERIFICAR: u16 = 106;
    pub const ACERCA: u16 = 40;
    pub const HERRAMIENTAS: u16 = 50;
    pub const PROCESO: u16 = 60;
    pub const GENERAR: u16 = 61;
    pub const MECANIZAR: u16 = 62;
    pub const MODO_DISENO: u16 = 70;
    pub const MODO_PROGRAMA: u16 = 71;
    pub const NUEVO_DISENO: u16 = 72;
    pub const ABRIR_DISENO: u16 = 73;
    pub const GUARDAR_DISENO: u16 = 74;
    pub const GUARDAR_DISENO_COMO: u16 = 75;
    pub const EXPORTAR_DXF: u16 = 76;
    pub const VISTA_3D: u16 = 77;
    /// Volver del 3D al croquis.
    pub const VER_CROQUIS: u16 = 78;
    /// Editar el croquis de un plano.
    pub const PLANO_SUPERIOR: u16 = 79;
    pub const PLANO_FRONTAL: u16 = 80;
    pub const PLANO_LATERAL: u16 = 81;
    /// Masa, volumen y centro de masa de la pieza.
    pub const PROPIEDADES_FISICAS: u16 = 82;
    /// Aceptar o cancelar el comando en curso del diseño (botón derecho).
    pub const ACEPTAR_COMANDO: u16 = 83;
    pub const CANCELAR_COMANDO: u16 = 84;
    /// Editar la cota o el texto elegido.
    pub const EDITAR_ELEGIDO: u16 = 85;
    /// Estilo de la vista 3D de la pieza.
    pub const ESTILO_SOLIDO: u16 = 86;
    pub const ESTILO_TRANSPARENTE: u16 = 87;
    pub const ESTILO_ALAMBRE: u16 = 88;
    /// Editar el croquis o la extrusión de la cara/arista elegida en 3D.
    pub const EDITAR_CROQUIS: u16 = 89;
    pub const EDITAR_EXTRUSION: u16 = 90;
    /// Croquis nuevo en la cara elegida en 3D.
    pub const CROQUIS_EN_CARA: u16 = 91;
    /// Operaciones entre cuerpos.
    pub const COMBINAR: u16 = 92;
    pub const DIVIDIR: u16 = 93;
    /// Redondeo y chaflán de las aristas elegidas en 3D.
    pub const REDONDEO: u16 = 94;
    pub const CHAFLAN_3D: u16 = 95;
    /// Apariencia de los cuerpos.
    pub const COLOR_CUERPO: u16 = 96;
    pub const OCULTAR_CUERPO: u16 = 97;
    pub const MOSTRAR_CUERPOS: u16 = 98;
    /// Ensamblajes.
    pub const MODO_ENSAMBLE: u16 = 99;
    pub const INSERTAR_COMPONENTE: u16 = 100;
    pub const INSERTAR_PIEZA_ACTUAL: u16 = 101;
    pub const ABRIR_ENSAMBLE: u16 = 102;
    pub const GUARDAR_ENSAMBLE: u16 = 103;
    pub const PROPIEDADES_ENSAMBLE: u16 = 104;
    pub const EXTRUIR: u16 = 107;
    pub const CORTAR_EXTRUSION: u16 = 108;
    /// Vistas que completan las siete estándar (Alt+3, Alt+4, Alt+6) y la anterior (Alt+P).
    pub const VISTA_ATRAS: u16 = 120;
    pub const VISTA_ABAJO: u16 = 121;
    pub const VISTA_IZQUIERDA: u16 = 122;
    pub const VISTA_ANTERIOR: u16 = 123;
    /// Alejar 50 % (F2) y 80 % (Alt+F2).
    pub const ALEJAR_50: u16 = 124;
    pub const ALEJAR_80: u16 = 125;
    /// Borrar lo elegido (F5).
    pub const BORRAR: u16 = 126;
    /// Sombreado (Alt+S) y translucidez (Ctrl+T).
    pub const ALTERNAR_SOMBREADO: u16 = 127;
    pub const ALTERNAR_TRANSLUCIDEZ: u16 = 128;
    /// Máquina → la máquina 1, 2, 3 o 4 del taller (crea el grupo de máquina con ella).
    pub const MAQUINA_1: u16 = 129;
    pub const MAQUINA_2: u16 = 130;
    pub const MAQUINA_3: u16 = 147;
    pub const MAQUINA_4: u16 = 148;
    /// Muestra u oculta el gestor de trayectorias (Alt+O).
    pub const GESTOR_TRAYECTORIAS: u16 = 131;
    /// Mostrar u ocultar las trayectorias de las elegidas (Alt+T).
    pub const ALTERNAR_TRAYECTORIAS: u16 = 132;
    /// Post: generar el G-code de las operaciones y guardarlo.
    pub const POST: u16 = 133;
    /// Operación nueva: planeado de la cara de arriba del material.
    pub const PLANEADO: u16 = 134;
    pub const GENERAR_CUBOS: u16 = 135;
    pub const CAPAS: u16 = 136;
    pub const CUBO: u16 = 137;
    /// Zoom con ventana (F1), ejes (F9), gnomones (Alt+F9), acercar y alejar (RePág / AvPág).
    pub const ZOOM_VENTANA: u16 = 138;
    pub const EJES: u16 = 139;
    pub const GNOMONES: u16 = 140;
    pub const ACERCAR: u16 = 141;
    pub const ALEJAR: u16 = 142;
    pub const NUEVO_SKETCH: u16 = 109;
    pub const MATERIAL: u16 = 110;
    pub const TERMINAR_SKETCH: u16 = 111;
    pub const BORRAR_SKETCH: u16 = 112;
    /// El botón «Línea» de la cinta: abre la caja con la línea y las especiales.
    pub const MENU_LINEA: u16 = 143;
    /// El botón «Máquina» de la cinta: abre la caja con las máquinas del taller.
    pub const MENU_MAQUINA: u16 = 149;
    /// El informe de la simulación y su hoja de setup.
    pub const INFORME: u16 = 144;
    /// Tallado → Imagen: levantar el contorno elegido con una imagen en grises.
    pub const IMAGEN_RELIEVE: u16 = 145;
    /// Tallado → Contornos: dibujar en el sketch los contornos de una imagen.
    pub const CONTORNOS_IMAGEN: u16 = 146;
}

const M_ARCHIVO: &[ItemMenu] = &[
    ItemMenu::nuevo("Nuevo", "Ctrl+N", id::NUEVO),
    ItemMenu::nuevo("Abrir…", "Ctrl+O", id::ABRIR),
    ItemMenu::nuevo("Guardar", "Ctrl+S", id::GUARDAR),
    ItemMenu::nuevo("Guardar como…", "Ctrl+Mayús+S", id::GUARDAR_COMO),
    ItemMenu::nuevo("Importar DXF…", "Ctrl+I", id::IMPORTAR_DXF).con_separador(),
    ItemMenu::nuevo("Exportar a USB…", "", id::EXPORTAR_USB).con_separador(),
    ItemMenu::nuevo("Enviar a la CNC por red", "", id::ENVIAR_RED),
    ItemMenu::nuevo("Salir", "Ctrl+Q", id::SALIR).con_separador(),
];
const M_EDITAR: &[ItemMenu] = &[
    ItemMenu::nuevo("Deshacer", "Ctrl+Z", id::DESHACER),
    ItemMenu::nuevo("Rehacer", "Ctrl+Y", id::REHACER),
    ItemMenu::nuevo("Cortar", "Ctrl+X", id::CORTAR).con_separador(),
    ItemMenu::nuevo("Copiar", "Ctrl+C", id::COPIAR),
    ItemMenu::nuevo("Pegar", "Ctrl+V", id::PEGAR),
    ItemMenu::nuevo("Seleccionar todo", "Ctrl+A", id::SELECCIONAR_TODO).con_separador(),
    ItemMenu::nuevo("Borrar lo elegido", "F5", id::BORRAR),
];
const M_VER: &[ItemMenu] = &[
    ItemMenu::nuevo("Superior", "Alt+1", id::SUPERIOR),
    ItemMenu::nuevo("Frente", "Alt+2", id::FRONTAL),
    ItemMenu::nuevo("Fondo", "Alt+3", id::VISTA_ATRAS),
    ItemMenu::nuevo("Inferior", "Alt+4", id::VISTA_ABAJO),
    ItemMenu::nuevo("Lateral derecho", "Alt+5", id::LATERAL),
    ItemMenu::nuevo("Lateral izquierdo", "Alt+6", id::VISTA_IZQUIERDA),
    ItemMenu::nuevo("Isométrica", "Alt+7", id::ISOMETRICA),
    ItemMenu::nuevo("Vista anterior", "Alt+P", id::VISTA_ANTERIOR),
    ItemMenu::nuevo("Encuadrar", "Alt+F1", id::ENCUADRAR).con_separador(),
    ItemMenu::nuevo("Zoom ventana", "F1", id::ZOOM_VENTANA),
    ItemMenu::nuevo("Acercar", "RePág", id::ACERCAR),
    ItemMenu::nuevo("Alejar", "AvPág", id::ALEJAR),
    ItemMenu::nuevo("Alejar 50 %", "F2", id::ALEJAR_50),
    ItemMenu::nuevo("Alejar 80 %", "Alt+F2", id::ALEJAR_80),
    ItemMenu::nuevo("Ejes sí/no", "F9", id::EJES).con_separador(),
    // «Bloque 3D / sketch» va en «Trabajo»: con él, «Ver» no entraría en una pantalla de 768.
    ItemMenu::nuevo("Gnomones sí/no", "Alt+F9", id::GNOMONES),
    ItemMenu::nuevo("Sólido", "", id::ESTILO_SOLIDO).con_separador(),
    ItemMenu::nuevo("Sombreado sí/no", "Alt+S", id::ALTERNAR_SOMBREADO),
    ItemMenu::nuevo("Translucidez sí/no", "Ctrl+T", id::ALTERNAR_TRANSLUCIDEZ),
    ItemMenu::nuevo("Transparente", "", id::ESTILO_TRANSPARENTE),
    ItemMenu::nuevo("Alambre", "", id::ESTILO_ALAMBRE),
    ItemMenu::nuevo("Tema claro / oscuro", "", id::TEMA).con_separador(),
];
const M_SIMULACION: &[ItemMenu] = &[
    ItemMenu::nuevo("Reproducir / pausa", "", id::REPRODUCIR),
    ItemMenu::nuevo("Material / recorrido", "", id::VER_MATERIAL),
    ItemMenu::nuevo("Verificar choques", "", id::VERIFICAR),
    ItemMenu::nuevo("Informe y hoja de setup", "", id::INFORME),
    ItemMenu::nuevo("Detener", "", id::DETENER),
    ItemMenu::nuevo("Paso", "", id::PASO),
    ItemMenu::nuevo("Al inicio", "", id::AL_INICIO),
];
const M_DISENO: &[ItemMenu] = &[
    ItemMenu::nuevo("Ir al trabajo", "", id::MODO_DISENO),
    ItemMenu::nuevo("Ir al programa", "", id::MODO_PROGRAMA),
    ItemMenu::nuevo("Trabajo nuevo", "", id::NUEVO_DISENO).con_separador(),
    ItemMenu::nuevo("Abrir trabajo o DXF…", "", id::ABRIR_DISENO),
    ItemMenu::nuevo("Guardar trabajo", "", id::GUARDAR_DISENO),
    ItemMenu::nuevo("Guardar trabajo como…", "", id::GUARDAR_DISENO_COMO),
    ItemMenu::nuevo("Exportar el sketch a DXF…", "", id::EXPORTAR_DXF).con_separador(),
    ItemMenu::nuevo("Material…", "", id::MATERIAL).con_separador(),
    ItemMenu::nuevo("Nuevo sketch", "", id::NUEVO_SKETCH),
    ItemMenu::nuevo("Cortar adentro…", "N", id::CORTAR_EXTRUSION).con_separador(),
    ItemMenu::nuevo("Cortar alrededor…", "B", id::EXTRUIR),
    ItemMenu::nuevo("Bloque 3D / sketch", "", id::VISTA_3D),
    ItemMenu::nuevo("Mecanizar el trabajo…", "Ctrl+M", id::MECANIZAR).con_separador(),
];
const M_PROCESO: &[ItemMenu] = &[
    ItemMenu::nuevo("Mecanizar el diseño…", "Ctrl+M", id::MECANIZAR),
    ItemMenu::nuevo("Importar DXF…", "Ctrl+I", id::IMPORTAR_DXF),
    ItemMenu::nuevo("Proceso de mecanizado…", "Ctrl+P", id::PROCESO).con_separador(),
    ItemMenu::nuevo("Generar G-code", "", id::GENERAR),
    ItemMenu::nuevo("Capas del proceso (cubos)…", "", id::CAPAS),
    ItemMenu::nuevo("Generar desde los cubos (por capas)", "", id::GENERAR_CUBOS),
    ItemMenu::nuevo("El cubo: la maya y su código W…", "", id::CUBO),
];
const M_HERRAMIENTAS: &[ItemMenu] = &[ItemMenu::nuevo("Biblioteca de herramientas…", "", id::HERRAMIENTAS)];
const M_AYUDA: &[ItemMenu] = &[ItemMenu::nuevo("Acerca de CAM", "", id::ACERCA)];
const MENUS: &[Menu] = &[
    Menu { titulo: "Archivo", items: M_ARCHIVO },
    Menu { titulo: "Editar", items: M_EDITAR },
    Menu { titulo: "Ver", items: M_VER },
    Menu { titulo: "Trabajo", items: M_DISENO },
    Menu { titulo: "Proceso", items: M_PROCESO },
    Menu { titulo: "Herramientas", items: M_HERRAMIENTAS },
    Menu { titulo: "Simulación", items: M_SIMULACION },
    Menu { titulo: "Ayuda", items: M_AYUDA },
];

const EXT_GCODE: &[&str] = &["nc", "ngc", "tap", "gcode", "cnc", "txt"];
const EXT_DXF: &[&str] = &["dxf"];
const EXT_PNG: &[&str] = &["png"];
const EXT_DISENO: &[&str] = &["croquis", "dxf"];
const EXT_CROQUIS: &[&str] = &["croquis"];
const EXT_ENSAMBLE: &[&str] = &["ensamble"];
const EXT_HOJA: &[&str] = &["txt"];
/// Alto de las pestañas Diseño / Programa.
/// Pestañas de abajo (Modelo / Programa).
const ALTO_PESTANAS: u32 = 26;

// ── Memoria que da `main` ────────────────────────────────────────────

/// Buffers grandes (en `main` salen de `mmap`; en los tests, de `Vec`).
pub struct Memoria<'a> {
    /// Texto del programa.
    pub editor: &'a mut [u8],
    /// Capa de la vista 3D (al menos ancho×alto de la pantalla).
    pub capa: &'a mut [u32],
    /// Archivo DXF leído.
    pub dxf_texto: &'a mut [u8],
    pub dxf_elementos: &'a mut [Elemento],
    pub dxf_contornos: &'a mut [Contorno],
    pub dxf_puntos: &'a mut [PuntoCapa],
    /// Diseño de piezas: al menos `diseno::bytes_memoria()` bytes.
    pub diseno: &'a mut [u8],
    /// Vista sombreada de la pieza: imagen y cara de cada píxel (ancho×alto cada una).
    pub diseno_color: &'a mut [u32],
    pub diseno_caras: &'a mut [u32],
    /// Ensamblaje: las piezas de los componentes (`ensamble::bytes_memoria()`),
    /// su vista (ancho×alto cada una) y la memoria de una pieza para leer las
    /// de los componentes (`diseno::bytes_memoria()`; vacía = no se insertan archivos).
    pub ensamble: &'a mut [u8],
    pub ensamble_color: &'a mut [u32],
    pub ensamble_caras: &'a mut [u32],
    pub pieza_aux: &'a mut [u8],
    /// Simulación con material: tres números por celda y su imagen (ancho×alto).
    pub material: &'a mut [Q64],
    pub material_color: &'a mut [u32],
    /// El croquis y los búferes del proceso por capas (`cam_biblioteca::capas::bytes_memoria()`;
    /// vacía = sin «Generar desde los cubos»).
    pub cubos: &'a mut [u8],
    /// El texto del código W de la ventana del cubo.
    pub texto_w: &'a mut [u8],
    /// Los nombres que lista el diálogo de archivos (`dialogo::BANCO_NOMBRES`).
    pub archivos_nombres: &'a mut [u8],
    /// Sus renglones (`dialogo::MAX_ENTRADAS`).
    pub archivos_entradas: &'a mut [componentes::dialogo::Entrada],
    /// Los tensores de la cinta y de los campos de texto de los diálogos (al menos [`CAMPOS`]).
    pub campos: &'a mut [rustgraph_logica::TensorWidget],
    /// La vista previa del recorrido en el diálogo de operación (hasta [`previa::MAX_TRAMOS`]
    /// tramos; con menos, se ve hasta donde entra y lo dice).
    pub previa: &'a mut [previa::Trazo],
    /// La hoja de setup del informe: sus bytes ([`informe::HOJA_BYTES`]) y dónde empieza cada
    /// renglón ([`informe::HOJA_RENGLONES`]).
    pub hoja: &'a mut [u8],
    pub hoja_renglones: &'a mut [u32],
    /// La tabla del relieve (tallado de superficies) y su trabajo.
    pub relieve: tallado::MemoriaRelieve<'a>,
    /// La línea del medio del tallado en V.
    pub en_v: tallado::MemoriaV<'a>,
    /// Las hojas de bits del vaciado por el tensor ([`cam_biblioteca::tensor::PALABRAS`]).
    pub tensor: &'a mut [u64],
    /// La imagen de los relieves «imagen»: el archivo PNG ([`imagen_relieve::ARCHIVO_BYTES`]),
    /// su trabajo ([`imagen_relieve::TRABAJO_BYTES`]) y los píxeles ([`imagen_relieve::PIXELES`]).
    pub imagen_archivo: &'a mut [u8],
    pub imagen_trabajo: &'a mut [u8],
    pub imagen_px: &'a mut [u32],
    /// Para sacar los contornos de una imagen: las marcas ([`imagen_relieve::MARCAS`]) y una
    /// vuelta ([`imagen_relieve::VUELTA`]).
    pub imagen_marcas: &'a mut [u8],
    pub imagen_vuelta: &'a mut [motor::q64::Punto2],
    /// La barra del torno al verificar: dos radios por muestra y la herramienta ([`torno::MUESTRAS`]).
    pub torno: &'a mut [Q64],
    /// La pieza del torno que salió de la verificación, para verla girada ([`torno::ANILLOS`]).
    pub anillos: &'a mut [cam_biblioteca::torno::Anillo],
}

/// Cuántos tensores del catálogo (unos 4 KB cada uno) llevan la cinta, las barras chicas, la
/// reproducción y los campos de texto de los diálogos.
pub const CAMPOS: usize = cinta::TENSORES + barras::TENSORES + reproduccion::TENSORES + propiedades_grupo::CAMPOS + herramientas::CAMPOS + proceso_ui::CAMPOS + capas::dialogo::CAMPOS + ensamble::CAMPOS + dialogo_operacion::CAMPOS + paneles::TENSORES + trayectorias::TENSORES + abajo::TENSORES + inicio::TENSORES + divisor::TENSORES + carteles::TENSORES + 2 * diseno::TENSORES_PANEL + ventana_informe::CAMPOS + ventana_torno::CAMPOS;

/// Corta los primeros `n` tensores de `resto` (lo que queda sigue en `resto`).
fn tomar<'a>(resto: &mut &'a mut [rustgraph_logica::TensorWidget], n: usize) -> &'a mut [rustgraph_logica::TensorWidget] {
    let (a, b) = core::mem::take(resto).split_at_mut(n);
    *resto = b;
    a
}

/// Logo ya decodificado (píxeles 0xAARRGGBB).
#[derive(Copy, Clone)]
pub struct Logo<'a> {
    pub pixeles: &'a [u32],
    pub ancho: u32,
    pub alto: u32,
}

// ── Estado ───────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Proposito {
    Abrir,
    GuardarComo,
    ImportarDxf,
    ExportarUsb,
    AbrirDiseno,
    GuardarDisenoComo,
    ExportarDxf,
    InsertarComponente,
    AbrirEnsamble,
    GuardarEnsambleComo,
    /// La hoja de setup del informe (texto).
    GuardarHoja,
    /// La imagen en grises de un relieve (PNG).
    ImagenRelieve,
    /// La imagen de la que se sacan contornos para el sketch (PNG).
    ContornosImagen,
}

/// Qué se ve en el cuerpo de la ventana.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Modo {
    Diseno,
    Programa,
    Ensamble,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Pendiente {
    NuevoEnsamble,
    AbrirEnsamble,
    Nuevo,
    Abrir,
    /// Generar G-code (reemplaza el programa del editor).
    Generar,
    /// Generar desde los cubos (también reemplaza el programa del editor).
    GenerarCubos,
    NuevoDiseno,
    AbrirDiseno,
    Salir,
    /// Reemplazar el archivo elegido en el diálogo.
    Sobrescribir(Proposito),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Modal {
    Ninguno,
    Dialogo(Proposito),
    /// Pregunta sí/no; `si` ejecuta la acción pendiente.
    Pregunta(Pendiente),
    /// Aviso con un solo botón.
    Mensaje { error: bool },
    /// Biblioteca de herramientas.
    Herramientas,
    /// Proceso de mecanizado del dibujo importado.
    Proceso,
    /// Propiedades del grupo de máquina.
    PropiedadesGrupo,
    /// El trabajo de torno (sus operaciones y herramientas).
    Torno,
    /// Diálogo de una operación del gestor.
    Operacion,
    /// Las capas del proceso (generar desde los cubos).
    Capas,
    /// El cubo: la maya y su código W.
    Cubo,
    /// El informe de la simulación (la hoja de setup).
    Informe,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pantalla {
    /// Presentación con los datos de la empresa; `hasta_ns` 0 = hasta un clic.
    Inicio { hasta_ns: u64 },
    Principal,
}

const CORRIDO: &str = "El dibujo tenía coordenadas negativas: se corrió para adentro del material (el cero es la esquina del material).";

pub struct App<'a> {
    ancho: u32,
    alto: u32,
    pub config: Config,
    usar_claro: bool,
    pantalla: Pantalla,
    modal: Modal,
    /// El texto entero del último aviso (el que se ve puede ir cortado).
    modal_texto: TextoFijo<480>,
    avisos: avisos::Avisos,
    menu: barra::BarraCam,
    /// Cinta de comandos, acceso rápido y barras flotantes de las vistas.
    pub cinta: Cinta<'a>,
    rapida: BarraRapida<'a>,
    /// Menú del botón derecho.
    pub contextual: contextual::MenuContextual,
    /// Paneles acoplables y flotantes (debajo de la cinta).
    pub paneles: paneles::Paneles<'a>,
    divisor: divisor::DivisorPrograma<'a>,
    pub editor: Editor<'a>,
    pub vista: VistaTrayectoria<'a>,
    /// La cámara de antes del último cambio de vista del programa (Alt+P).
    camara_previa: Option<Camara>,
    pub reproduccion: Reproduccion,
    /// La barra de la reproducción (del catálogo); el reloj es `reproduccion`.
    pub barra_reproduccion: BarraReproduccion<'a>,
    /// Los carteles de la vista del programa: la ventana de acercar, arriba; el error del
    /// G-code (o que la capa no alcanza), abajo en rojo.
    carteles_programa: carteles::Carteles<'a>,
    /// El material que va cortando el programa.
    pub sim: material::SimMaterial<'a>,
    /// Programa: ver el material (o el recorrido en líneas).
    pub ver_material: bool,
    /// El bloque de la vista lo puso el proceso (si no, se supone del recorrido).
    bloque_del_proceso: bool,
    /// La vuelta de ejes del programa generado (un canto de costado se ve, se simula y se
    /// informa con la cara arriba); `None` si el programa se abrió o se escribió a mano.
    ejes_programa: Option<cam_biblioteca::gcode::Ejes>,
    dialogo: DialogoArchivo<'a>,
    /// El diálogo de archivos del catálogo: el tensor (abierto, dónde); su contenido es `dialogo`.
    vista_archivos: VistaArchivos,
    /// Herramientas del taller y la activa.
    pub biblioteca: Biblioteca,
    /// Las máquinas del taller (`maquinas.conf`; sin archivo, las de fábrica).
    pub maquinas: Maquinas,
    ventana_herramientas: VentanaHerramientas<'a>,
    /// Propiedades del grupo de máquina (Archivos, Herramientas, Stock).
    ventana_propiedades: propiedades_grupo::VentanaPropiedades<'a>,
    /// El trabajo de torno (Proceso, con un programa de torno a la vista).
    ventana_torno: ventana_torno::VentanaTorno<'a>,
    ventana_operacion: dialogo_operacion::VentanaOperacion<'a>,
    /// El recorrido de la operación del diálogo, con lo que se está editando.
    previa: previa::Previa<'a>,
    /// La hoja de setup y su ventana; lo que dio la última verificación con el material.
    hoja: informe::Hoja<'a>,
    /// La memoria de la tabla del relieve (tallado de superficies).
    relieve: tallado::MemoriaRelieve<'a>,
    /// La memoria del tallado en V.
    en_v: tallado::MemoriaV<'a>,
    /// Las hojas de bits del vaciado por el tensor.
    tensor: &'a mut [u64],
    /// La imagen de los relieves «imagen» (la última leída).
    imagen: imagen_relieve::CacheImagen<'a>,
    /// La rejilla y el Z del fondo del relieve del último programa (para comparar la pieza en
    /// el simulador): las alturas quedan en `relieve.alturas`.
    relieve_armado: Option<(relieve::Rejilla, Q64)>,
    ventana_informe: ventana_informe::VentanaInforme<'a>,
    verificacion: Option<informe::Verificacion>,
    dxf_texto: &'a mut [u8],
    dxf_elementos: &'a mut [Elemento],
    dxf_contornos: &'a mut [Contorno],
    dxf_puntos: &'a mut [PuntoCapa],
    /// La barra del torno al verificar (un radio por muestra).
    torno_muestras: &'a mut [Q64],
    /// El último trabajo de torno armado (para verificar su programa).
    torno_trabajo: Option<(cam_biblioteca::torno::ProcesoTorno, cam_biblioteca::torno::PerfilTorno)>,
    /// El espacio del proceso por capas (generar desde los cubos).
    cubos: Option<cam_biblioteca::capas::Espacio<'a>>,
    /// La lista de capas del proceso; `lista_editada`: se editó en su ventana o se leyó de
    /// `pieza.capas` (si no, sale del proceso de siempre cada vez).
    lista_capas: cam_biblioteca::capas::ListaCapas,
    lista_editada: bool,
    ventana_capas: capas::dialogo::VentanaCapas<'a>,
    /// La ventana del cubo: el código W en su editor, su programa leído, el error y el botón
    /// bajo el puntero.
    editor_w: Editor<'a>,
    cubo_prog: Option<cam_biblioteca::capas::Programa>,
    cubo_error: TextoFijo<200>,
    cubo_hover: Option<u8>,
    /// La cara agrandada (su casilla), o toda la cruz.
    cubo_cara: Option<u8>,
    /// Dibujo importado: cantidades válidas en los buffers y su archivo.
    dxf_n_elementos: usize,
    dxf_n_puntos: usize,
    /// Puntos agregados después de los del dibujo: los agujeros elegidos a mano
    /// de cada operación de agujeros del gestor (una capa «#AGUJEROS k» por operación).
    dxf_n_puntos_op: usize,
    /// Lo mismo con los círculos: en el fresado circular, el helicoidal y la rosca el
    /// agujero elegido que es un círculo va copiado entero (lleva su diámetro).
    dxf_n_elementos_op: usize,
    /// Las operaciones del gestor (un bit cada una) que van al proceso con su capa
    /// «#AGUJEROS k»: al generar quedan al día aunque su capa ya no se llame igual.
    ops_con_elegidos: u32,
    /// La tabla de radios del control (registro D = número T) para simular G41/G42.
    radios: [Q64; cam_biblioteca::trayectoria::MAX_REGISTROS_D],
    dxf_ignoradas: u32,
    dxf_ruta: Ruta,
    dxf_cargado: bool,
    /// El dibujo salió del diseño (solo así hay modelo para las operaciones 3D).
    dxf_del_diseno: bool,
    /// Bloque de la pieza al pasar el diseño a proceso (esquinas): de ahí es el cero.
    dxf_bloque: Option<(crate::masa::P3, crate::masa::P3)>,
    /// Proceso de mecanizado del dibujo.
    pub proceso: Proceso,
    /// El grupo de máquina del trabajo (gestor de trayectorias), si ya se eligió máquina.
    pub gestor: Option<gestor::GrupoMaquina>,
    /// El panel Trayectorias (lo elegido y el desplazamiento).
    pub panel_tray: trayectorias::PanelTrayectorias<'a>,
    /// Las pestañas del trabajo y la barra de estado.
    abajo: abajo::Abajo<'a>,
    /// La pantalla de inicio.
    inicio: inicio::Inicio<'a>,
    /// Armando el dibujo para el gestor: sin ventana Proceso ni `.proceso` suelto.
    armando_gestor: bool,
    /// Huella del trabajo con que se armó el dibujo del gestor por última vez.
    huella_armada: Option<u64>,
    ventana_proceso: VentanaProceso<'a>,
    logo: Option<Logo<'a>>,
    /// Diseño de piezas (croquis paramétrico).
    pub diseno: Diseno<'a>,
    /// Ensamblaje, la pieza auxiliar que lee los componentes y su archivo.
    pub ensamble: ensamble::Ensamble<'a>,
    pieza_aux: Option<Diseno<'a>>,
    archivo_ensamble: Ruta,
    tiene_archivo_ensamble: bool,
    barra_ensamble: BarraEnsamble<'a>,
    modo: Modo,
    archivo_diseno: Ruta,
    tiene_archivo_diseno: bool,
    titulo_diseno: TextoFijo<120>,
    archivo: Ruta,
    tiene_archivo: bool,
    /// Nombre mostrado si no hay archivo (p. ej. "pieza.dxf (sin guardar)").
    titulo_sin_archivo: TextoFijo<120>,
    teclado: Teclado,
    raton: Point2D,
    version_cargada: u64,
    /// Versión del editor justo después de generar G-code: si sigue igual, el
    /// programa es el generado sin tocar y se puede regenerar sin preguntar.
    version_generada: u64,
    ultimo_ns: u64,
    parpadeo: u64,
    sucio: bool,
    saliendo: bool,
}

/// Último componente de una ruta (con o sin 0 final).
fn nombre_de(ruta: &[u8]) -> &str {
    let r = ruta.strip_suffix(b"\0").unwrap_or(ruta);
    let i = r.iter().rposition(|&c| c == b'/').map_or(0, |i| i + 1);
    core::str::from_utf8(&r[i..]).unwrap_or("?")
}

/// Carpeta de una ruta (sin la barra final).
fn carpeta_de(ruta: &[u8]) -> &[u8] {
    let r = ruta.strip_suffix(b"\0").unwrap_or(ruta);
    match r.iter().rposition(|&c| c == b'/') {
        Some(0) => b"/",
        Some(i) => &r[..i],
        None => b".",
    }
}

fn texto_errno(e: Errno) -> &'static str {
    match e.0 {
        2 => "no existe",
        13 => "permiso denegado",
        17 => "ya existe",
        20 => "no es una carpeta",
        21 => "es una carpeta",
        27 => "es demasiado grande",
        28 => "no queda espacio en el disco",
        30 => "el disco es de solo lectura",
        36 => "la ruta es demasiado larga",
        110 => "se agotó el tiempo de espera",
        111 => "conexión rechazada",
        113 | 101 => "no hay ruta hasta el equipo",
        _ => "error del sistema",
    }
}

/// Comprueba que `ruta` se puede abrir para leer y que entra en `capacidad`
/// bytes (si no, `EFBIG`), sin leerla.
fn tamano_legible(ruta: &Ruta, capacidad: usize) -> Result<(), Errno> {
    const SEEK_END: u32 = 2;
    let fd = k::open(ruta.con_cero(), k::O_RDONLY | k::O_CLOEXEC)?;
    let tamano = k::lseek(fd, 0, SEEK_END);
    let _ = k::close(fd);
    match tamano {
        Ok(n) if n > capacidad as u64 => Err(Errno(27)),
        // Una carpeta o un dispositivo no admiten lseek: que lo diga la lectura.
        _ => Ok(()),
    }
}

impl<'a> App<'a> {
    pub fn nueva(ancho: u32, alto: u32, config: Config, m: Memoria<'a>, logo: Option<Logo<'a>>, ahora_ns: u64) -> Self {
        // La memoria la pide main con editor::bytes_memoria: si no alcanza es un error del programa.
        let mut editor = Editor::nuevo(m.editor).unwrap_or_else(|e| panic!("{}", e.mensaje()));
        editor.teclado = Teclado::nuevo(config.teclado);
        let mut vista = VistaTrayectoria::nueva(m.capa);
        vista.con_anillos(m.anillos);
        vista.config = config.simulacion;
        vista.teclado = Teclado::nuevo(config.teclado);
        let mut dialogo = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir", m.archivos_nombres, m.archivos_entradas);
        dialogo.teclado = Teclado::nuevo(config.teclado);
        if !config.inicio.esta_vacio() {
            dialogo.agregar_lugar("Inicio", config.inicio.como_bytes());
        }
        dialogo.agregar_lugar("Programas", config.carpeta.como_bytes());
        dialogo.agregar_lugar("USB", config.usb.como_bytes());
        dialogo.agregar_lugar("Raíz", b"/");
        assert!(m.campos.len() >= CAMPOS, "memoria de los campos: hacen falta {CAMPOS} tensores");
        let mut campos = m.campos;
        let mut diseno = Diseno::nuevo(m.diseno, Teclado::nuevo(config.teclado), tomar(&mut campos, diseno::TENSORES_PANEL)).expect("memoria del diseño");
        diseno.fijar_lienzo3d(m.diseno_color, m.diseno_caras);
        let ensamble = ensamble::Ensamble::nuevo(m.ensamble, m.ensamble_color, m.ensamble_caras, Teclado::nuevo(config.teclado), tomar(&mut campos, ensamble::CAMPOS)).expect("memoria del ensamblaje");
        let tensores_aux = tomar(&mut campos, diseno::TENSORES_PANEL);
        let pieza_aux = if m.pieza_aux.is_empty() { None } else { Diseno::nuevo(m.pieza_aux, Teclado::nuevo(config.teclado), tensores_aux) };
        let hasta = if config.segundos_inicio == 0 { 1 } else { ahora_ns + config.segundos_inicio as u64 * 1_000_000_000 };
        let mut app = Self {
            ancho,
            alto,
            usar_claro: config.tema_claro,
            config,
            pantalla: Pantalla::Inicio { hasta_ns: hasta },
            modal: Modal::Ninguno,
            modal_texto: TextoFijo::vacio(),
            avisos: avisos::Avisos::nuevos(),
            menu: barra::BarraCam::nueva(Rect::new(0, 0, ancho, ALTO_BARRA), alto),
            cinta: Cinta::nueva(tomar(&mut campos, cinta::TENSORES)),
            rapida: BarraChica::rapida(tomar(&mut campos, barras::NR)),
            contextual: contextual::MenuContextual::nuevo(),
            paneles: paneles::Paneles::nuevos(tomar(&mut campos, paneles::TENSORES)),
            divisor: divisor::DivisorPrograma::nuevo(tomar(&mut campos, divisor::TENSORES), (ancho * 2 / 5).max(320)),
            editor,
            vista,
            camara_previa: None,
            reproduccion: Reproduccion::nueva(),
            barra_reproduccion: BarraReproduccion::nueva(tomar(&mut campos, reproduccion::TENSORES)),
            carteles_programa: carteles::Carteles::nuevo(tomar(&mut campos, carteles::TENSORES)),
            sim: material::SimMaterial::nueva(m.material, m.material_color),
            ver_material: true,
            bloque_del_proceso: false,
            ejes_programa: None,
            dialogo,
            vista_archivos: VistaArchivos::nuevo(),
            biblioteca: Biblioteca::de_fabrica(),
            maquinas: Maquinas::de_fabrica(),
            ventana_herramientas: VentanaHerramientas::nueva(Teclado::nuevo(config.teclado), tomar(&mut campos, herramientas::CAMPOS)),
            ventana_operacion: dialogo_operacion::VentanaOperacion::nueva(Teclado::nuevo(config.teclado), gestor::GrupoMaquina::nuevo(gestor::TipoMaquina::Fresadora, Proceso::default().setup), tomar(&mut campos, dialogo_operacion::CAMPOS)),
            previa: previa::Previa::nueva(m.previa),
            hoja: informe::Hoja::nueva(m.hoja, m.hoja_renglones),
            relieve: m.relieve,
            en_v: m.en_v,
            tensor: m.tensor,
            imagen: imagen_relieve::CacheImagen::nueva(m.imagen_archivo, m.imagen_trabajo, m.imagen_px, m.imagen_marcas, m.imagen_vuelta),
            relieve_armado: None,
            ventana_informe: ventana_informe::VentanaInforme::nueva(Teclado::nuevo(config.teclado), tomar(&mut campos, ventana_informe::CAMPOS)),
            verificacion: None,
            ventana_propiedades: propiedades_grupo::VentanaPropiedades::nueva(Teclado::nuevo(config.teclado), gestor::GrupoMaquina::nuevo(gestor::TipoMaquina::Fresadora, Proceso::default().setup), Proceso::default().material, tomar(&mut campos, propiedades_grupo::CAMPOS)),
            ventana_torno: ventana_torno::VentanaTorno::nueva(Teclado::nuevo(config.teclado), tomar(&mut campos, ventana_torno::CAMPOS)),
            dxf_texto: m.dxf_texto,
            dxf_elementos: m.dxf_elementos,
            dxf_contornos: m.dxf_contornos,
            dxf_puntos: m.dxf_puntos,
            torno_muestras: m.torno,
            torno_trabajo: None,
            cubos: cam_biblioteca::capas::Espacio::en(m.cubos),
            lista_capas: cam_biblioteca::capas::ListaCapas::nueva([Q64::de_entero(600), Q64::de_entero(400), Q64::de_entero(18)]),
            lista_editada: false,
            ventana_capas: capas::dialogo::VentanaCapas::nueva(Teclado::nuevo(config.teclado), tomar(&mut campos, capas::dialogo::CAMPOS)),
            editor_w: {
                let mut e = Editor::nuevo(m.texto_w).unwrap_or_else(|e| panic!("{}", e.mensaje()));
                e.poner_lenguaje(&componentes::editor::lenguaje::CODIGO_W);
                e.teclado = Teclado::nuevo(config.teclado);
                e
            },
            cubo_prog: None,
            cubo_error: TextoFijo::vacio(),
            cubo_hover: None,
            cubo_cara: None,
            dxf_n_elementos: 0,
            dxf_n_puntos: 0,
            dxf_n_puntos_op: 0,
            dxf_n_elementos_op: 0,
            ops_con_elegidos: 0,
            radios: [Q64::CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D],
            dxf_ignoradas: 0,
            dxf_ruta: Ruta::vacia(),
            dxf_cargado: false,
            dxf_del_diseno: false,
            dxf_bloque: None,
            proceso: Proceso::default(),
            gestor: None,
            panel_tray: trayectorias::PanelTrayectorias::nuevo(tomar(&mut campos, trayectorias::TENSORES)),
            abajo: abajo::Abajo::nuevo(tomar(&mut campos, abajo::TENSORES)),
            inicio: inicio::Inicio::nuevo(tomar(&mut campos, inicio::TENSORES)),
            armando_gestor: false,
            huella_armada: None,
            ventana_proceso: VentanaProceso::nueva(Teclado::nuevo(config.teclado), tomar(&mut campos, proceso_ui::CAMPOS)),
            logo,
            diseno,
            ensamble,
            pieza_aux,
            archivo_ensamble: Ruta::vacia(),
            tiene_archivo_ensamble: false,
            barra_ensamble: BarraChica::ensamble(tomar(&mut campos, barras::NE)),
            modo: Modo::Diseno,
            archivo_diseno: Ruta::vacia(),
            tiene_archivo_diseno: false,
            titulo_diseno: TextoFijo::de("trabajo sin título"),
            archivo: Ruta::vacia(),
            tiene_archivo: false,
            titulo_sin_archivo: TextoFijo::de("sin título"),
            teclado: Teclado::nuevo(config.teclado),
            raton: Point2D::new(ancho as i32 / 2, alto as i32 / 2),
            version_cargada: u64::MAX,
            version_generada: u64::MAX,
            ultimo_ns: ahora_ns,
            parpadeo: 0,
            sucio: true,
            saliendo: false,
        };
        app.editor.poner_foco(true);
        app.diseno.fijar_area(app.area_diseno());
        app.diseno.fijar_herramientas(&app.biblioteca);
        app.diseno.nuevo_trabajo(diseno::Bloque::default());
        app.diseno.abrir_material();
        if let Some(a) = app.config.aviso {
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "Revisá la línea {} de cam.conf (\"{}\"): se usó el valor de fábrica.", a.linea, a.clave.como_str());
            app.mensaje("Configuración", t.como_str(), false);
        }
        app
    }

    pub const fn pantalla(&self) -> Pantalla {
        self.pantalla
    }
    pub const fn quiere_salir(&self) -> bool {
        self.saliendo
    }
    pub const fn cursor(&self) -> Point2D {
        self.raton
    }
    /// Texto del aviso o pregunta abierta (para los tests y la consola).
    pub fn texto_modal(&self) -> Option<&str> {
        (self.modal != Modal::Ninguno).then(|| self.modal_texto.como_str())
    }
    pub fn hay_dialogo(&self) -> bool {
        matches!(self.modal, Modal::Dialogo(_))
    }
    pub fn archivo(&self) -> Option<&[u8]> {
        self.tiene_archivo.then(|| self.archivo.como_bytes())
    }
    pub fn archivo_diseno(&self) -> Option<&[u8]> {
        self.tiene_archivo_diseno.then(|| self.archivo_diseno.como_bytes())
    }
    pub const fn modo(&self) -> Modo {
        self.modo
    }
    pub fn fijar_modo(&mut self, m: Modo) {
        // La cinta acompaña: el programa se simula, el trabajo se maquina.
        if m == Modo::Programa && self.modo != m && self.cinta.pestana < cinta::PESTANA_SIMULACION {
            self.cinta.pestana = cinta::PESTANA_SIMULACION;
        }
        if m == Modo::Diseno && self.modo != m && self.cinta.pestana >= cinta::PESTANA_SIMULACION {
            self.cinta.pestana = if self.diseno.en_sketch() { cinta::PESTANA_SKETCH } else { cinta::PESTANA_MATERIAL };
        }
        self.modo = m;
        self.vista.invalidar();
        self.sucio = true;
        self.sincronizar_areas();
    }

    fn paleta(&self) -> Paleta {
        if self.usar_claro { Paleta::clara() } else { Paleta::oscura() }
    }

    // ── Disposición ──────────────────────────────────────────────────

    /// Los botones de la cinta (sus pestañas van debajo de los paneles).
    fn area_cinta(&self) -> Rect {
        Rect::new(0, ALTO_BARRA as i32, self.ancho, ALTO_BOTONES)
    }
    /// Pestañas de la cinta (Material, Sketch…), debajo de la franja de paneles.
    fn area_pestanas_cinta(&self) -> Rect {
        Rect::new(0, self.area_franja().bottom() as i32, self.ancho, cinta::ALTO_PESTANAS)
    }
    fn alto_estado(&self) -> u32 {
        28
    }
    /// Fila de pestañas de abajo (encima de la barra de estado).
    fn area_pestanas(&self) -> Rect {
        Rect::new(0, (self.alto - self.alto_estado() - ALTO_PESTANAS) as i32, self.ancho, ALTO_PESTANAS)
    }
    /// ¿El panel tiene sentido en esta parte del trabajo? Los de uso
    /// continuo, siempre; Restricciones, en el sketch.
    fn panel_aplica(&self, id: IdPanel) -> bool {
        let principal = self.pantalla == Pantalla::Principal && self.modo != Modo::Ensamble;
        match id {
            IdPanel::Edicion | IdPanel::Vista => principal,
            IdPanel::Restricciones => principal && self.modo == Modo::Diseno && self.diseno.dibujando_croquis(),
        }
    }
    /// Franja de los paneles, debajo de la cinta: siempre está (así nada
    /// salta al cambiar de parte del trabajo o soltar un panel).
    fn area_franja(&self) -> Rect {
        let h = if self.pantalla == Pantalla::Principal { paneles::ALTO_FRANJA } else { 0 };
        Rect::new(0, (ALTO_BARRA + ALTO_BOTONES) as i32, self.ancho, h)
    }
    fn area_cuerpo(&self) -> Rect {
        let f = self.area_franja();
        let y = self.area_pestanas_cinta().bottom() as i32;
        let h = self.alto.saturating_sub(ALTO_BARRA + ALTO_CINTA + f.h + ALTO_REPRODUCCION + ALTO_PESTANAS + self.alto_estado());
        Rect::new(0, y, self.ancho, h)
    }
    /// En el modo diseño, el cuerpo llega hasta las pestañas de abajo.
    fn area_diseno(&self) -> Rect {
        let f = self.area_franja();
        let y = self.area_pestanas_cinta().bottom() as i32;
        let h = self.alto.saturating_sub(ALTO_BARRA + ALTO_CINTA + f.h + ALTO_PESTANAS + self.alto_estado());
        Rect::new(0, y, self.ancho, h)
    }
    /// Carga lo que muestra cada panel (según la parte del trabajo y lo
    /// elegido) y los ubica.
    fn actualizar_paneles(&mut self) {
        use paneles::Clase;
        let diseno = self.modo == Modo::Diseno;
        let croquis = diseno && self.diseno.dibujando_croquis();
        let pn = &mut self.paneles;
        // Edición: lo de uso continuo.
        let id = IdPanel::Edicion;
        pn.empezar(id, self.pantalla == Pantalla::Principal && self.modo != Modo::Ensamble, "");
        pn.agregar(id, iconos::DESHACER, Comando::App(id::DESHACER), "Deshacer (Ctrl+Z)", Clase::Normal);
        pn.agregar(id, iconos::REHACER, Comando::App(id::REHACER), "Rehacer (Ctrl+Y)", Clase::Normal);
        if croquis {
            let elegir = Comando::Diseno(diseno::Accion::Herr(diseno::Herramienta::Seleccionar));
            pn.raya(id);
            pn.agregar(id, iconos::ELEGIR, elegir, "Elegir (S)", if self.diseno.activo(diseno::Accion::Herr(diseno::Herramienta::Seleccionar)) { Clase::Encendido } else { Clase::Normal });
            pn.agregar(id, iconos::BORRAR, Comando::Diseno(diseno::Accion::Borrar), "Borrar lo elegido (Supr)", Clase::Normal);
        } else if self.modo == Modo::Programa {
            pn.raya(id);
            pn.agregar(id, iconos::RECORTAR, Comando::App(id::CORTAR), "Cortar (Ctrl+X)", Clase::Normal);
            pn.agregar(id, iconos::COPIAR, Comando::App(id::COPIAR), "Copiar (Ctrl+C)", Clase::Normal);
            pn.agregar(id, iconos::IMPORTAR, Comando::App(id::PEGAR), "Pegar (Ctrl+V)", Clase::Normal);
            pn.agregar(id, iconos::ELEGIR, Comando::App(id::SELECCIONAR_TODO), "Seleccionar todo (Ctrl+A)", Clase::Normal);
        }
        // Vista: encuadrar, vistas y estilo (la barra que antes flotaba sobre el dibujo).
        let id = IdPanel::Vista;
        pn.empezar(id, self.pantalla == Pantalla::Principal && self.modo != Modo::Ensamble, "");
        let en_3d = self.diseno.vista_3d();
        let estilo = self.diseno.estilo;
        let botones = if diseno { barras::VISTA_MODELO } else { barras::VISTA_PROGRAMA };
        for b in botones {
            if b.id == 0 {
                pn.raya(id);
                continue;
            }
            let encendido = diseno
                && match b.id {
                    id::VER_CROQUIS => !en_3d,
                    id::ESTILO_SOLIDO => en_3d && estilo == render3d::EstiloVista::Solido,
                    id::ESTILO_TRANSPARENTE => en_3d && estilo == render3d::EstiloVista::Transparente,
                    id::ESTILO_ALAMBRE => en_3d && estilo == render3d::EstiloVista::Alambre,
                    _ => false,
                };
            pn.agregar(id, b.icono, Comando::App(b.id), b.ayuda, if encendido { Clase::Encendido } else { Clase::Normal });
        }
        // Restricciones: en el sketch, según lo elegido.
        let id = IdPanel::Restricciones;
        let aplica = self.panel_aplica(id);
        let pn = &mut self.paneles;
        pn.empezar(id, aplica, "Elegí figuras o puntos: acá salen sus relaciones");
        if aplica {
            self.diseno.relaciones_posibles(|a, t, i| pn.agregar(id, i, Comando::Diseno(a), t, Clase::Normal));
            self.diseno.restricciones_puestas(|r, t, i| {
                let mut ayuda: TextoFijo<48> = TextoFijo::de("Quitar: ");
                ayuda.agregar(t);
                pn.agregar(id, i, Comando::QuitarRestriccion(r), ayuda.como_str(), Clase::Puesta);
            });
        }
        let franja = self.area_franja();
        self.paneles.ubicar(franja, Rect::new(0, 0, self.ancho, self.alto));
    }
    /// Lee el lugar de los paneles (archivo `paneles.conf`).
    pub fn cargar_paneles(&mut self, texto: &[u8]) {
        self.paneles.leer(texto);
        self.sucio = true;
    }
    /// Guarda el lugar de los paneles (si hay archivo indicado).
    fn guardar_paneles(&mut self) {
        let Ok(ruta) = Ruta::de(self.config.ruta_paneles.como_bytes()) else { return };
        if ruta.como_bytes().is_empty() {
            return;
        }
        let mut buf = [0u8; 1024];
        let mut n = 0;
        self.paneles.escribir(|l| {
            let k = l.len().min(buf.len() - n);
            buf[n..n + k].copy_from_slice(&l[..k]);
            n += k;
        });
        if let Err(e) = k::guardar_seguro(ruta.con_cero(), &buf[..n], 0o644) {
            self.error_archivo("guardar", ruta.como_bytes(), e);
        }
    }
    /// Lo que se ve del modelo (sin el panel de la izquierda).
    fn area_lienzo(&self) -> Rect {
        let a = self.area_diseno();
        let w = self.diseno.ancho_panel();
        Rect::new(a.x + w as i32, a.y, a.w.saturating_sub(w), a.h)
    }
    fn areas(&mut self) -> (Rect, Rect) {
        let cuerpo = self.area_cuerpo();
        let (izq, _, der) = self.divisor.partir(cuerpo);
        (Rect::new(izq.x + 8, izq.y + 8, izq.w.saturating_sub(8), izq.h.saturating_sub(16)), Rect::new(der.x, der.y, der.w, der.h))
    }
    fn area_reproduccion(&self) -> Rect {
        Rect::new(0, (self.alto - ALTO_REPRODUCCION - ALTO_PESTANAS - self.alto_estado()) as i32, self.ancho, ALTO_REPRODUCCION)
    }
    /// Ubica las barras chicas: el acceso rápido a la derecha de los menús y
    /// la de la vista arriba, al centro de lo que se ve.
    fn ubicar_barras(&mut self) {
        let fin_menus = MENUS.iter().map(|m| ancho_texto_con(m.titulo, &Fuente::NORMAL) as i32 + 24).sum::<i32>() + 4;
        self.rapida.ubicar(Point2D::new(fin_menus + 14, (ALTO_BARRA as i32 - 30) / 2));
        let e = self.area_diseno();
        let le = Rect::new(e.x + ensamble::ANCHO_PANEL as i32, e.y, e.w.saturating_sub(ensamble::ANCHO_PANEL), e.h);
        self.barra_ensamble.ubicar(Point2D::new(le.x + (le.w as i32 - self.barra_ensamble.ancho() as i32) / 2, le.y + 8));
    }
    fn area_estado(&self) -> Rect {
        Rect::new(0, (self.alto - self.alto_estado()) as i32, self.ancho, self.alto_estado())
    }
    fn area_dialogo(&self) -> Rect {
        let (w, h) = (self.ancho.min(860).saturating_sub(40), self.alto.min(600).saturating_sub(60));
        Rect::new((self.ancho - w) as i32 / 2, (self.alto - h) as i32 / 2, w, h)
    }
    fn area_herramientas_ventana(&self) -> Rect {
        let (w, h) = (self.ancho.min(1120).saturating_sub(40), self.alto.min(700).saturating_sub(40));
        Rect::new((self.ancho - w) as i32 / 2, (self.alto - h) as i32 / 2, w, h)
    }

    // ── Avisos ───────────────────────────────────────────────────────

    /// Un aviso con «Aceptar» (`error`: con el ícono de advertencia). Si no entra en la
    /// pantalla, va a la consola.
    fn mensaje(&mut self, titulo: &str, texto: &str, error: bool) {
        let e = if error { avisos::ERROR } else { avisos::MENSAJE };
        self.modal_texto = TextoFijo::de(texto);
        self.modal = if self.abrir_aviso(e, titulo, texto) { Modal::Mensaje { error } } else { Modal::Ninguno };
        self.sucio = true;
    }

    /// Pregunta `aviso` (una de las preguntas de [`avisos`]): con el sí hace `accion`. Si no
    /// entra en la pantalla, no hace nada y lo dice en la consola.
    fn preguntar(&mut self, accion: Pendiente, aviso: u8, texto: &str) {
        self.modal_texto = TextoFijo::de(texto);
        self.modal = if self.abrir_aviso(aviso, "", texto) { Modal::Pregunta(accion) } else { Modal::Ninguno };
        self.sucio = true;
    }

    /// Abre el aviso en la pantalla entera. `false` si no entra: lo escribe en la consola.
    fn abrir_aviso(&mut self, e: u8, titulo: &str, texto: &str) -> bool {
        if self.avisos.abrir(e, titulo, texto, Rect::new(0, 0, self.ancho, self.alto)) {
            return true;
        }
        for t in ["CAM: el aviso no entra en la pantalla: ", titulo, ": ", texto, "\n"] {
            let _ = k::escribir_todo(2, t.as_bytes());
        }
        false
    }

    fn error_archivo(&mut self, que: &str, ruta: &[u8], e: Errno) {
        let mut t: TextoFijo<240> = TextoFijo::vacio();
        let _ = write!(t, "No se pudo {} \"{}\": {}.", que, nombre_de(ruta), texto_errno(e));
        self.mensaje("Error", t.como_str(), true);
    }

    // ── Archivos ─────────────────────────────────────────────────────

    /// Abre un programa G-code.
    pub fn abrir_archivo(&mut self, ruta: &[u8]) -> bool {
        let Ok(r) = Ruta::de(ruta) else {
            self.error_archivo("abrir", ruta, Errno(k::ENAMETOOLONG));
            return false;
        };
        // Antes de tocar el editor: si el archivo no se puede leer o no entra,
        // el programa actual (y su archivo) quedan como estaban.
        if let Err(e) = tamano_legible(&r, self.editor.capacidad()) {
            self.error_abrir(ruta, e);
            return false;
        }
        match self.editor.cargar_desde(|buf| k::leer_archivo(r.con_cero(), buf)) {
            Ok(()) => {
                self.archivo = r;
                self.tiene_archivo = true;
                self.olvidar_bloque();
                self.programa_cambiado(true);
                true
            }
            Err(e) => {
                // Falló a mitad de la lectura (el archivo cambió o se fue el
                // disco): el editor quedó vacío, así que ya no es aquel archivo.
                // Si no, Guardar lo pisaría con un programa vacío.
                self.editor.cargar(b"").ok();
                self.tiene_archivo = false;
                self.titulo_sin_archivo = TextoFijo::de("sin título");
        self.olvidar_bloque();
                self.programa_cambiado(true);
                self.error_abrir(ruta, e);
                false
            }
        }
    }

    fn error_abrir(&mut self, ruta: &[u8], e: Errno) {
        if e.0 == 27 {
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "\"{}\" es más grande que el espacio del editor ({} MB).", nombre_de(ruta), self.editor.capacidad() >> 20);
            self.mensaje("Archivo demasiado grande", t.como_str(), true);
        } else {
            self.error_archivo("abrir", ruta, e);
        }
    }

    /// Guarda el programa en `ruta`. Con `es_documento` pasa a ser el archivo actual.
    fn guardar_en(&mut self, ruta: &[u8], es_documento: bool) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        match k::guardar_seguro(r.con_cero(), self.editor.texto(), 0o644) {
            Ok(()) => {
                if es_documento {
                    self.archivo = r;
                    self.tiene_archivo = true;
                    self.editor.marcar_guardado();
                } else {
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "Programa copiado en {}.", core::str::from_utf8(r.como_bytes()).unwrap_or("?"));
                    self.mensaje("Exportado", t.como_str(), false);
                }
                self.sucio = true;
                true
            }
            Err(e) => {
                self.error_archivo("guardar", ruta, e);
                false
            }
        }
    }

    /// Guarda en el archivo actual (o pide nombre si no hay).
    pub fn guardar(&mut self) -> bool {
        if self.tiene_archivo {
            let r = self.archivo.clone();
            self.guardar_en(r.como_bytes(), true)
        } else {
            self.abrir_dialogo(Proposito::GuardarComo);
            false
        }
    }

    pub fn nuevo(&mut self) {
        self.editor.cargar(b"").ok();
        self.tiene_archivo = false;
        self.titulo_sin_archivo = TextoFijo::de("sin título");
        self.olvidar_bloque();
        self.programa_cambiado(true);
    }

    /// Importa un DXF: lo carga, toma su proceso guardado (`pieza.proceso`) o
    /// propone uno, y abre la ventana de proceso para revisarlo y generar.
    /// Lee la imagen de `ruta` (si no se puede, lo dice) y la pone en los contornos elegidos
    /// del sketch.
    pub fn poner_imagen_relieve(&mut self, ruta: &[u8]) -> bool {
        let Ok(t) = core::str::from_utf8(ruta) else {
            self.mensaje("Imagen del relieve", "La ruta del archivo no es texto: no se puede guardar en el sketch.", true);
            return false;
        };
        // Se vuelve a leer aunque sea la misma ruta: el archivo pudo cambiar.
        self.imagen.olvidar();
        let (ancho, alto) = match self.imagen.cargar(t) {
            Ok((w, h, _)) => (w, h),
            Err(m) => {
                let mut x: TextoFijo<200> = TextoFijo::vacio();
                let _ = write!(x, "No se puso: {m}.");
                self.mensaje("Imagen del relieve", x.como_str(), true);
                return false;
            }
        };
        let ok = self.diseno.poner_imagen(ruta, ancho, alto);
        self.sucio = true;
        ok
    }

    /// Dibuja en el sketch, adentro de los contornos elegidos, los contornos de la imagen de
    /// `ruta` (lo oscuro sobre papel claro, o al revés), simplificados hasta que entran.
    pub fn contornos_de_imagen(&mut self, ruta: &[u8]) -> bool {
        let titulo = "Contornos de una imagen";
        let Some(caja) = self.diseno.caja_elegida() else {
            self.mensaje(titulo, "Elegí en el sketch el contorno cerrado donde van.", true);
            return false;
        };
        let Ok(t) = core::str::from_utf8(ruta) else {
            self.mensaje(titulo, "La ruta del archivo no es texto.", true);
            return false;
        };
        let plan = match self.imagen.plan_contornos(t, caja, self.diseno.lugar_libre()) {
            Ok(p) => p,
            Err(m) => {
                let mut x: TextoFijo<200> = TextoFijo::vacio();
                let _ = write!(x, "No se dibujaron: {m}.");
                self.mensaje(titulo, x.como_str(), true);
                return false;
            }
        };
        let mut aviso: TextoFijo<240> = TextoFijo::vacio();
        let mut b = [0u8; 48];
        let _ = write!(
            aviso,
            "{} contornos ({} líneas) de lo {} de la imagen, simplificados a {} mm. Elegilos para el relieve, el tallado en V o el corte.",
            plan.vueltas,
            plan.lineas,
            if plan.oscuro { "oscuro" } else { "claro" },
            plan.opciones.tolerancia.escribir_corto(2, &mut b)
        );
        let imagen = &mut self.imagen;
        let ok = self.diseno.agregar_vueltas(|agregar| imagen.recorrer(&plan, |v| agregar(v)), aviso.como_str());
        self.sucio = true;
        ok
    }

    pub fn importar_dxf(&mut self, ruta: &[u8]) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        let n = match k::leer_archivo(r.con_cero(), self.dxf_texto) {
            Ok(n) => n,
            Err(e) => {
                self.error_archivo("leer", ruta, e);
                return false;
            }
        };
        let (mut ne, mut np, mut lleno) = (0usize, 0usize, false);
        let (elementos, puntos) = (&mut *self.dxf_elementos, &mut *self.dxf_puntos);
        let leido = dxf::leer(&self.dxf_texto[..n], |item| match item {
            ItemDxf::Figura(e) => {
                if ne < elementos.len() {
                    elementos[ne] = e;
                    ne += 1;
                } else {
                    lleno = true;
                }
            }
            ItemDxf::Punto { p, capa, .. } => {
                if np < puntos.len() {
                    puntos[np] = PuntoCapa { p, capa };
                    np += 1;
                } else {
                    lleno = true;
                }
            }
        });
        let info = match leido {
            Ok(i) => i,
            Err(e) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}");
                self.mensaje("DXF inválido", t.como_str(), true);
                return false;
            }
        };
        if lleno {
            self.mensaje("DXF demasiado grande", "El dibujo tiene más figuras de las que entran en memoria.", true);
            return false;
        }
        if ne == 0 && np == 0 {
            self.mensaje("DXF vacío", "No se encontraron figuras para mecanizar (LINE, ARC, CIRCLE, POLYLINE, POINT).", true);
            return false;
        }
        let corrido = self.meter_en_el_material(ne, np);
        self.cargar_dibujo(ne, np, info.ignoradas, r);
        self.dxf_del_diseno = false;
        self.dxf_bloque = None;
        if corrido {
            self.diseno.avisar_publico(CORRIDO);
        }
        true
    }

    /// Un solo cero: la esquina del material. Un dibujo con coordenadas negativas
    /// quedaría afuera, así que se corre para adentro (10 mm de margen).
    fn meter_en_el_material(&mut self, ne: usize, np: usize) -> bool {
        let Some((min, _)) = cam_biblioteca::proceso::caja_dibujo(&self.dxf_elementos[..ne], &self.dxf_puntos[..np]) else { return false };
        let falta = |v: Q64| if v < Q64::CERO { Q64::de_entero(10) - v } else { Q64::CERO };
        self.correr_dibujo(ne, np, falta(min.x), falta(min.y))
    }

    fn correr_dibujo(&mut self, ne: usize, np: usize, dx: Q64, dy: Q64) -> bool {
        use cam_biblioteca::contorno::Figura;
        if dx == Q64::CERO && dy == Q64::CERO {
            return false;
        }
        let d = P64::new(dx, dy);
        for e in self.dxf_elementos[..ne].iter_mut() {
            e.figura = match e.figura {
                Figura::Linea { a, b } => Figura::Linea { a: a + d, b: b + d },
                Figura::Arco { c, r, ang, barrido } => Figura::Arco { c: c + d, r, ang, barrido },
            };
        }
        for p in self.dxf_puntos[..np].iter_mut() {
            p.p = p.p + d;
        }
        true
    }

    /// Deja listo el dibujo que está en los buffers (`ne` figuras, `np`
    /// puntos): toma el proceso guardado junto a `ruta` o propone uno, y abre
    /// la ventana de proceso.
    fn cargar_dibujo(&mut self, ne: usize, np: usize, ignoradas: u32, ruta: Ruta) {
        self.dxf_n_elementos = ne;
        self.dxf_n_puntos = np;
        self.dxf_n_puntos_op = 0;
        self.dxf_n_elementos_op = 0;
        self.ops_con_elegidos = 0;
        self.dxf_ignoradas = ignoradas;
        self.dxf_ruta = ruta;
        self.dxf_cargado = true;
        self.cargar_lista_capas();
        // Para el gestor: el proceso propuesto (sus capas sueltas), sin ventana.
        if self.armando_gestor {
            let mut p = Proceso::proponer(&self.dxf_elementos[..ne], &self.dxf_puntos[..np], &self.biblioteca);
            p.setup = self.gestor.as_ref().map_or(p.setup, |g| g.stock);
            self.proceso = p;
            return;
        }
        // Proceso guardado junto al dibujo, o uno propuesto.
        let ruta_proceso = self.ruta_proceso();
        let mut buf = [0u8; 32 * 1024];
        let guardado = if ruta_proceso.como_bytes().is_empty() {
            None
        } else {
            k::leer_archivo(ruta_proceso.con_cero(), &mut buf).ok().map(|n| Proceso::leer(&buf[..n]))
        };
        self.proceso = match guardado {
            Some(Ok(p)) => p,
            otro => {
                if let Some(Err(e)) = otro {
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "{e}. Se propone un proceso nuevo.");
                    self.mensaje("Proceso guardado ilegible", t.como_str(), true);
                }
                let mut p = Proceso::proponer(&self.dxf_elementos[..ne], &self.dxf_puntos[..np], &self.biblioteca);
                p.setup.z_seguro = self.config.corte.z_seguro;
                p
            }
        };
        self.abrir_proceso();
    }

    // ── Diseño ───────────────────────────────────────────────────────

    /// Pasa el diseño al proceso de mecanizado (sin DXF de por medio).
    pub fn mecanizar_diseno(&mut self) -> bool {
        if self.pieza_a_medias() {
            return false;
        }
        // Lo que no sale desde ninguna cara (formato viejo sin material con otros planos, una
        // pared que no está alineada…) no se mecaniza: se dice y se sigue con el resto.
        if self.diseno.necesita_3d() && !self.armando_gestor {
            self.diseno.avisar_publico("OJO: hay trabajo que no se hace desde ninguna cara del material (otros planos del formato viejo, una pared inclinada…): no entra en el programa. Rehacelo sobre el material.");
        }
        // La cara que se mecaniza: la del proceso si tiene trabajo; si no, arriba; si no, la
        // primera que tenga. Cada cara es un recorrido de su croquis, como la de arriba.
        let caras = self.diseno.caras_con_trabajo();
        if self.diseno.bloque().is_some() {
            use cam_biblioteca::proceso::{CaraMecanizado, CARAS_MECANIZADO};
            let tiene = |c: CaraMecanizado| CARAS_MECANIZADO.iter().position(|&x| x == c).is_some_and(|i| caras & (1 << i) != 0);
            let elegida = self.proceso.setup.cara;
            let cara = if tiene(elegida) {
                elegida
            } else if tiene(CaraMecanizado::Arriba) || caras == 0 {
                CaraMecanizado::Arriba
            } else {
                CARAS_MECANIZADO[caras.trailing_zeros() as usize]
            };
            self.proceso.setup.cara = cara;
            self.diseno.fijar_cara_mecanizado(cara);
        }
        // Se mecaniza desde arriba (en un archivo anterior, el plano superior).
        if self.diseno.bloque().is_none() {
            self.diseno.fijar_plano(diseno::Plano::Superior);
        }
        if !self.diseno.tiene_figuras() {
            let falta = if self.diseno.bloque().is_some() {
                "El trabajo está vacío: hacé un sketch en la cara de arriba y maquinalo (Cortar adentro o alrededor). Solo dibujar no corta."
            } else {
                "El diseño está vacío: dibujá la pieza en la pestaña Diseño."
            };
            self.mensaje("Mecanizar el trabajo", falta, false);
            return false;
        }
        let (mut ne, mut np, mut lleno) = (0usize, 0usize, false);
        let (elementos, puntos) = (&mut *self.dxf_elementos, &mut *self.dxf_puntos);
        // El borde de afuera de un relieve deja pasar la fresa más grande.
        let mayor = self.biblioteca.iter().map(|f| f.herramienta.diametro).fold(Q64::de_entero(6), |a, b| a.max(b));
        // Los trazos salen del croquis (Q64) y entran exactos al dibujo (Q64).
        self.diseno.trazos_mecanizado(mayor + Q64::UNO, |t, capa| {
            let capa = cam_biblioteca::nombre::Nombre::nuevo(capa);
            match t {
                croquis::Trazo::Punto(p) => {
                    if np < puntos.len() {
                        puntos[np] = PuntoCapa { p: p, capa };
                        np += 1;
                    } else {
                        lleno = true;
                    }
                }
                otro => {
                    let figura = match otro {
                        croquis::Trazo::Linea { a, b } => cam_biblioteca::contorno::Figura::Linea { a: a, b: b },
                        croquis::Trazo::Arco { c, r, ang, barrido } => cam_biblioteca::contorno::Figura::Arco { c: c, r: r, ang: ang, barrido: barrido },
                        croquis::Trazo::Punto(_) => return,
                    };
                    if ne < elementos.len() {
                        elementos[ne] = Elemento { figura, capa, entidad: ne as u32 };
                        ne += 1;
                    } else {
                        lleno = true;
                    }
                }
            }
        });
        if lleno {
            self.mensaje("Diseño demasiado grande", "El diseño tiene más figuras de las que entran en memoria.", true);
            return false;
        }
        let plan = self.diseno.plan_pieza();
        // Con sólido, el cero en la esquina del bloque vista desde la cara que se mecaniza, arriba.
        let (cara, lateral) = (self.proceso.setup.cara, self.proceso.setup.lateral);
        let bloque = plan.as_ref().and(self.diseno.esquinas_bloque());
        let caja_cara = plan.as_ref().and(self.diseno.caja_maquina(cara));
        let corrido = match caja_cara {
            Some((a, _)) => {
                self.correr_dibujo(ne, np, -a[0], -a[1]);
                false
            }
            None => self.meter_en_el_material(ne, np),
        };
        let ruta = if self.tiene_archivo_diseno { self.archivo_diseno.clone() } else { Ruta::vacia() };
        self.cargar_dibujo(ne, np, 0, ruta);
        // El proceso guardado junto al dibujo trae su cara: manda la que se eligió acá.
        self.proceso.setup.cara = cara;
        self.proceso.setup.lateral = lateral && cara.es_canto();
        self.dxf_del_diseno = true;
        self.dxf_bloque = bloque;
        if corrido {
            self.diseno.avisar_publico(CORRIDO);
        }
        if let Some(b) = self.diseno.bloque() {
            self.proceso.material.nombre = cam_biblioteca::nombre::Nombre::nuevo(b.material());
            self.proceso.material.grupo = b.grupo();
        }
        // Pieza extruida: el espesor y la profundidad de cada corte salen del diseño.
        if let Some(plan) = plan {
            if !self.aplicar_plan(&plan) {
                self.dxf_cargado = false;
                self.mensaje(
                    "Demasiados maquinados distintos",
                    "El proceso admite 32 maquinados distintos (por tipo y profundidad) y esta pieza tiene más. No se arma a medias: igualá profundidades.",
                    true,
                );
                return false;
            }
            if let Some((a, b)) = caja_cara {
                self.proceso.material.largo = b[0] - a[0];
                self.proceso.material.ancho = b[1] - a[1];
                self.proceso.material.espesor = b[2] - a[2];
            }
            // Otras caras con trabajo: cada una es su programa (la pieza se da vuelta).
            let otras = caras.count_ones().saturating_sub(1);
            if otras > 0 && !self.armando_gestor {
                let mut t: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(t, "Programa de la cara {}. Hay trabajo en {} cara(s) más: elegí la cara en el proceso y generá su programa.", cara.nombre(), otras);
                self.diseno.avisar_publico(t.como_str());
            }
            self.sincronizar_gestor();
            if !self.armando_gestor {
                self.abrir_proceso();
            }
        }
        true
    }

    /// Carga las máquinas del taller desde el texto de `maquinas.conf` (`None` si el archivo
    /// no existe: quedan las de fábrica). Con error, avisa y usa las de fábrica.
    pub fn cargar_maquinas(&mut self, texto: Option<&[u8]>) {
        self.maquinas = match texto.map(Maquinas::leer) {
            None => Maquinas::de_fabrica(),
            Some(Ok(m)) if m.len() > 0 => m,
            Some(Ok(_)) => {
                self.mensaje("Máquinas del taller", "El archivo de máquinas no tiene ninguna. Se cargaron las de fábrica.", true);
                Maquinas::de_fabrica()
            }
            Some(Err(e)) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}. Se cargaron las máquinas de fábrica (una fresadora y un router de tres ejes y un centro de mecanizado).");
                self.mensaje("Máquinas del taller", t.como_str(), true);
                Maquinas::de_fabrica()
            }
        };
        self.contextual.poner_maquinas(self.maquinas.iter().map(|m| m.nombre.como_str()));
        self.sucio = true;
    }

    /// Máquina → la máquina `n` del taller: crea el grupo de máquina con ella (o se la cambia) y
    /// avisa el trabajo en caras que no alcanza sin dar vuelta la pieza. Un torno arma el
    /// trabajo de torno con el croquis (ver [`torno`]).
    pub fn elegir_maquina_del_taller(&mut self, n: usize) {
        let Some(m) = self.maquinas.get(n) else { return };
        let tipo = match m.clase {
            Clase::Fresadora => gestor::TipoMaquina::Fresadora,
            Clase::Router => gestor::TipoMaquina::Router,
            Clase::Torno => {
                let nombre = m.nombre;
                self.trabajo_de_torno(nombre.como_str());
                return;
            }
        };
        let nombre = TextoFijo::de(m.nombre.como_str());
        self.elegir_maquina(tipo);
        if let Some(g) = self.gestor.as_mut() {
            g.nombre_maquina = nombre;
        }
        self.avisar_caras_sin_alcance();
    }

    /// El grupo de máquina que se crea sin elegir máquina (Mecanizar): con la primera del taller
    /// que trabaja por caras (si no hay ninguna, una fresadora).
    fn grupo_de_fabrica(&self) -> gestor::GrupoMaquina {
        let primera = self.maquinas.iter().find_map(|m| {
            let tipo = match m.clase {
                Clase::Fresadora => gestor::TipoMaquina::Fresadora,
                Clase::Router => gestor::TipoMaquina::Router,
                Clase::Torno => return None,
            };
            Some((tipo, TextoFijo::de(m.nombre.como_str())))
        });
        let (tipo, nombre) = primera.unwrap_or((gestor::TipoMaquina::Fresadora, TextoFijo::de("Fresadora")));
        let mut g = gestor::GrupoMaquina::nuevo(tipo, self.proceso.setup);
        g.nombre_maquina = nombre;
        g
    }

    /// La ficha de la máquina del grupo: la del taller con su nombre; si el taller ya no la
    /// tiene (un trabajo de otro taller), una de tres ejes de su clase.
    pub fn ficha_maquina(&self) -> Option<Maquina> {
        let g = self.gestor.as_ref()?;
        if let Some(m) = self.maquinas.buscar(g.nombre_maquina.como_str()) {
            return Some(m.clone());
        }
        let clase = match g.maquina {
            gestor::TipoMaquina::Fresadora => Clase::Fresadora,
            gestor::TipoMaquina::Router => Clase::Router,
        };
        Some(Maquina::tres_ejes(g.nombre_maquina.como_str(), clase, cam_biblioteca::maquina::CambioHerramienta::Manual))
    }

    /// Las caras con trabajo que la máquina del grupo no alcanza sin dar vuelta la pieza (bit =
    /// posición en `CARAS_MECANIZADO`; sin grupo, ninguna).
    pub fn caras_sin_alcance(&self) -> u8 {
        let Some(m) = self.ficha_maquina() else { return 0 };
        let caras = self.diseno.caras_con_trabajo();
        let mut fuera = 0;
        for (i, c) in cam_biblioteca::proceso::CARAS_MECANIZADO.iter().enumerate() {
            if caras & (1 << i) != 0 && m.alcanza(c.ejes()[2]).is_none() {
                fuera |= 1 << i;
            }
        }
        fuera
    }

    /// Dice qué caras con trabajo pide dar vuelta la pieza en la máquina elegida (nada, si las
    /// alcanza todas).
    fn avisar_caras_sin_alcance(&mut self) {
        let fuera = self.caras_sin_alcance();
        if fuera == 0 {
            return;
        }
        let mut t: TextoFijo<240> = TextoFijo::vacio();
        let nombre = self.gestor.as_ref().map(|g| g.nombre_maquina).unwrap_or(TextoFijo::vacio());
        let _ = write!(t, "OJO: la «{}» no alcanza sin dar vuelta la pieza", nombre.como_str());
        let mut primera = true;
        for (i, c) in cam_biblioteca::proceso::CARAS_MECANIZADO.iter().enumerate() {
            if fuera & (1 << i) != 0 {
                let _ = write!(t, "{} {}", if primera { ":" } else { "," }, c.nombre());
                primera = false;
            }
        }
        t.agregar(". Cada una es un setup aparte (se da vuelta la pieza).");
        self.diseno.avisar_publico(t.como_str());
    }

    /// Máquina → Fresadora / Router: crea el grupo de máquina (o le cambia el
    /// tipo), lo pone al día con el trabajo y muestra el gestor.
    pub fn elegir_maquina(&mut self, tipo: gestor::TipoMaquina) {
        self.fijar_modo(Modo::Diseno);
        if let Some(g) = self.gestor.as_mut() {
            g.maquina = tipo;
        } else {
            self.gestor = Some(gestor::GrupoMaquina::nuevo(tipo, self.proceso.setup));
            // Las operaciones salen de los maquinados (si el trabajo todavía no
            // tiene, aparecen al regenerar).
            if self.diseno.tiene_figuras() {
                self.preparar_gestor(true);
            }
            self.fijar_modo(Modo::Diseno);
        }
        self.diseno.hay_gestor = true;
        self.diseno.ver_gestor(true);
        self.sucio = true;
    }

    /// Las sucias del gestor (bit por operación).
    pub fn sucias(&self) -> [bool; gestor::MAX_OPS] {
        core::array::from_fn(|i| self.operacion_sucia(i).unwrap_or(false))
    }

    /// El error que muestra la ventana de propiedades del grupo (pruebas).
    #[cfg(test)]
    pub fn ventana_propiedades_error(&self) -> &str {
        self.ventana_propiedades.error()
    }

    /// El nombre que Post propone para el programa: el de Propiedades →
    /// Archivos (o el del trabajo) con su extensión.
    pub fn nombre_programa_post(&self) -> TextoFijo<255> {
        let (nombre, ext) = match self.gestor.as_ref() {
            Some(g) => (g.archivos.nombre_nc.como_str(), g.archivos.extension.como_str()),
            None => ("", "nc"),
        };
        let base = if !nombre.is_empty() {
            nombre
        } else if self.archivo_diseno.como_bytes().is_empty() {
            "pieza"
        } else {
            let n = nombre_de(self.archivo_diseno.como_bytes());
            n.strip_suffix(".croquis").unwrap_or(n)
        };
        let mut t: TextoFijo<255> = TextoFijo::de(base);
        t.agregar(".");
        t.agregar(ext);
        t
    }

    /// El material del trabajo (nombre y medidas del bloque), para el stock.
    fn material_del_trabajo(&self) -> cam_biblioteca::proceso::Material {
        let mut m = self.proceso.material;
        if let Some(b) = self.diseno.bloque() {
            m.nombre = cam_biblioteca::nombre::Nombre::nuevo(b.material());
            (m.largo, m.ancho, m.espesor) = (b.largo, b.ancho, b.espesor);
            m.grupo = b.grupo();
        }
        m
    }

    /// Propiedades del grupo de máquina en la pestaña `pestana` (0 archivos,
    /// 1 herramientas, 2 stock).
    pub fn abrir_propiedades_grupo(&mut self, pestana: u8) {
        let Some(g) = self.gestor else {
            self.mensaje("Propiedades", "Primero elegí la máquina: pestaña Máquina → Fresadora (o Router).", false);
            return;
        };
        let m = self.material_del_trabajo();
        self.ventana_propiedades.abrir(&g, m, pestana);
        self.modal = Modal::PropiedadesGrupo;
        self.sucio = true;
    }

    /// Diálogo de la operación `i` del gestor, en la página `pagina`.
    pub fn abrir_operacion(&mut self, i: usize, pagina: dialogo_operacion::Pagina) {
        let Some(g) = self.gestor else { return };
        if i >= g.ops().len() {
            return;
        }
        // El dibujo al día (la página Geometría muestra sus agujeros).
        if self.diseno.bloque().is_some() {
            self.preparar_gestor(true);
        }
        let Some(g) = self.gestor else { return };
        if g.ops()[i].bloqueada {
            self.mensaje("Operación bloqueada", "La operación está bloqueada: desbloqueala primero (botón del candado en la barra de Trayectorias).", false);
            return;
        }
        self.ventana_operacion.abrir(&g, i, pagina);
        self.modal = Modal::Operacion;
        self.previa.olvidar();
        self.armar_previa();
        self.sucio = true;
    }

    pub fn ventana_operacion_error(&self) -> &str {
        self.ventana_operacion.error()
    }

    /// Lo elegido en el panel, o todas si no hay nada elegido.
    fn elegidas_o_todas(&self) -> u32 {
        let n = self.gestor.as_ref().map_or(0, |g| g.ops().len());
        let todas = if n >= 32 { u32::MAX } else { (1u32 << n) - 1 };
        if self.panel_tray.elegidas & todas != 0 { self.panel_tray.elegidas & todas } else { todas }
    }

    /// Lo que pide el panel Trayectorias.
    pub fn accion_trayectorias(&mut self, a: trayectorias::AccionTray) {
        use trayectorias::AccionTray as A;
        let elegidas = self.elegidas_o_todas();
        let primera = self.gestor.as_ref().and_then(|g| self.panel_tray.primera(g));
        match a {
            A::Regenerar { solo_sucias } => {
                self.regenerar_gestor(solo_sucias);
            }
            A::Post => {
                // Nunca un G-code viejo: se regenera lo elegido y se guarda.
                if self.regenerar_gestor(false) {
                    self.modal = Modal::Ninguno;
                    self.abrir_dialogo(Proposito::GuardarComo);
                    // El nombre y la extensión de Propiedades → Archivos (o los del trabajo).
                    let nombre = self.nombre_programa_post();
                    self.dialogo.fijar_nombre(nombre.como_str());
                }
            }
            A::Backplot | A::Verificar => {
                if self.regenerar_gestor(false) {
                    self.modal = Modal::Ninguno;
                    self.ejecutar(if a == A::Backplot { id::REPRODUCIR } else { id::VERIFICAR });
                }
            }
            A::Propiedades(pestana) => self.abrir_propiedades_grupo(pestana),
            A::Editar(i, pagina) => self.abrir_operacion(i as usize, pagina),
            A::Renombrar(k, nombre) => {
                let Some(g) = self.gestor.as_mut() else { return };
                if g.grupos().get(k as usize).is_some_and(|n| *n == nombre) {
                    return;
                }
                if g.renombrar_grupo(k as usize, nombre.como_str()) {
                    self.diseno.modificado = true;
                } else {
                    self.mensaje("Renombrar grupo", "El nombre no puede quedar vacío ni pasar de 32 letras: quedó el anterior.", true);
                }
            }
            _ => {
                let Some(g) = self.gestor.as_mut() else { return };
                match a {
                    A::AlternarVisibles => g.alternar_visibles(elegidas),
                    A::FlechaArriba => g.mover_flecha(g.insercion.saturating_sub(1)),
                    A::FlechaAbajo => g.mover_flecha(g.insercion + 1),
                    A::FlechaAqui => {
                        if let Some(u) = (0..g.ops().len()).rev().find(|&i| self.panel_tray.elegidas >> i & 1 == 1) {
                            g.mover_flecha(u + 1);
                        }
                    }
                    A::Subir | A::Bajar => {
                        if let Some(i) = primera {
                            if let Some(j) = g.mover(i, if a == A::Subir { -1 } else { 1 }) {
                                self.panel_tray.elegidas = 1 << j;
                            }
                        }
                    }
                    A::CopiarDespues => {
                        if let Some(i) = primera {
                            match g.copiar_despues(i) {
                                Ok(j) => self.panel_tray.elegidas = 1 << j,
                                Err(e) => {
                                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                                    let _ = write!(t, "No se copió: {e}.");
                                    self.mensaje("Gestor de trayectorias", t.como_str(), true);
                                }
                            }
                        }
                    }
                    A::AlternarActivas => g.alternar_activas(elegidas),
                    A::AlternarBloqueadas => g.alternar_bloqueadas(elegidas),
                    A::OrdenarPorHerramienta => {
                        let (antes, despues) = g.ordenar_por_herramienta();
                        self.panel_tray.elegidas = 0;
                        let mut t: TextoFijo<240> = TextoFijo::vacio();
                        if despues < antes {
                            let _ = write!(t, "Ordenado por herramienta: {antes} cambios de herramienta pasan a {despues}. Lo de una misma capa, el planeado, el contorno de afuera y el remecanizado siguen en su orden. Regenerá para ver el programa nuevo.");
                        } else {
                            let _ = write!(t, "Ya estaba en el mejor orden: {antes} cambios de herramienta. Lo de una misma capa, el planeado, el contorno de afuera y el remecanizado no se mueven.");
                        }
                        self.mensaje("Ordenar por herramienta", t.como_str(), false);
                    }
                    A::GrupoNuevo => {
                        if let Err(e) = g.grupo_nuevo_al_final() {
                            let mut t: TextoFijo<240> = TextoFijo::vacio();
                            let _ = write!(t, "No se creó: {e}.");
                            self.mensaje("Gestor de trayectorias", t.como_str(), true);
                        }
                    }
                    A::Borrar => {
                        if self.panel_tray.elegidas != 0 {
                            g.borrar(self.panel_tray.elegidas);
                            self.panel_tray.elegidas = 0;
                        }
                    }
                    _ => {}
                }
                self.diseno.modificado = true;
            }
        }
        self.sucio = true;
    }

    /// Regenera las operaciones elegidas (o todas): arma el dibujo desde el
    /// trabajo, el proceso con ellas y el G-code. `solo_sucias`: de esas, las
    /// sucias. Devuelve si se generó.
    fn regenerar_gestor(&mut self, solo_sucias: bool) -> bool {
        if self.gestor.is_none() {
            self.mensaje("Gestor de trayectorias", "Primero elegí la máquina: pestaña Máquina → Fresadora (o Router).", false);
            return false;
        }
        if !self.preparar_gestor(false) {
            return false;
        }
        let mut mascara = self.elegidas_o_todas();
        if solo_sucias {
            let sucias = self.sucias();
            for (i, &s) in sucias.iter().enumerate() {
                if !s {
                    mascara &= !(1 << i);
                }
            }
        }
        let material = self.proceso.material;
        let Some(g) = self.gestor.as_ref() else { return false };
        let mut proceso = g.a_proceso_de(material, mascara);
        // La tabla de radios del control: la simulación tiene que correr G41/G42 como la máquina.
        match g.radios(&self.biblioteca, mascara) {
            Ok(r) => self.fijar_radios(r),
            Err(t) => {
                let mut m: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(m, "La herramienta T{t} se usa con compensación en el control y por desgaste en el mismo programa: su registro D no puede tener el radio y el desgaste a la vez. Usá una sola de las dos.");
                self.mensaje("Compensación de radio", m.como_str(), true);
                return false;
            }
        }
        if let Err(t) = self.agujeros_elegidos(&mut proceso, mascara) {
            self.mensaje("Agujeros elegidos", t.como_str(), true);
            return false;
        }
        if proceso.operaciones.esta_vacia() {
            let t = if solo_sucias { "No hay operaciones sucias entre las elegidas." } else { "No hay operaciones activas entre las elegidas." };
            self.mensaje("Regenerar", t, false);
            return false;
        }
        self.proceso = proceso;
        self.con_cambios(Pendiente::Generar);
        self.version_generada == self.editor.version() && matches!(self.modal, Modal::Ninguno | Modal::Mensaje { error: false })
    }

    /// El tipo de la operación abierta en el diálogo (pruebas).
    #[cfg(test)]
    pub(crate) fn gestor_en_dialogo_tipo(&self) -> cam_biblioteca::proceso::TipoOperacion {
        self.ventana_operacion.grupo.ops()[self.ventana_operacion.indice].op.tipo
    }

    /// Elige en el diálogo el tipo siguiente (pruebas).
    #[cfg(test)]
    pub(crate) fn tipo_siguiente_en_dialogo(&mut self) {
        self.ventana_operacion.siguiente_tipo();
    }

    #[cfg(test)]
    pub(crate) fn fijar_radios_para_pruebas(&mut self, r: [Q64; cam_biblioteca::trayectoria::MAX_REGISTROS_D]) {
        self.fijar_radios(r);
    }

    /// La tabla de radios del control, en todas las simulaciones (vista, material, reproductor).
    fn fijar_radios(&mut self, r: [Q64; cam_biblioteca::trayectoria::MAX_REGISTROS_D]) {
        self.radios = r;
        self.vista.fijar_radios(&r);
        self.sim.fijar_radios(&r);
    }

    /// Los perforados con agujeros elegidos a mano: sus agujeros, en el orden
    /// elegido, van a una capa propia después de los puntos del dibujo.
    fn agujeros_elegidos(&mut self, proceso: &mut Proceso, mascara: u32) -> Result<(), TextoFijo<160>> {
        self.dxf_n_puntos_op = 0;
        self.dxf_n_elementos_op = 0;
        self.ops_con_elegidos = 0;
        let Some(g) = self.gestor else { return Ok(()) };
        let puestos = self.poner_agujeros_elegidos(&g, proceso, mascara, (0, 0), "#AGUJEROS")?;
        (self.dxf_n_puntos_op, self.dxf_n_elementos_op, self.ops_con_elegidos) = puestos;
        Ok(())
    }

    /// Lo de `agujeros_elegidos` con el grupo `g`: los puntos (y los círculos) van desde `desde`
    /// después de los del dibujo, en capas «`prefijo` k». Devuelve cuántos puntos y círculos puso
    /// y qué operaciones (un bit cada una) cambiaron de capa.
    fn poner_agujeros_elegidos(&mut self, g: &gestor::GrupoMaquina, proceso: &mut Proceso, mascara: u32, desde: (usize, usize), prefijo: &str) -> Result<(usize, usize, u32), TextoFijo<160>> {
        let (mut puestos, mut puestos_e) = (0usize, 0usize);
        let mut ops = 0u32;
        let (ne, np) = (self.dxf_n_elementos, self.dxf_n_puntos);
        for (k, i) in g.indices_en_proceso(mascara).enumerate() {
            let o = &g.ops()[i];
            let (capa, elegidos) = g.agujeros_de(o);
            if !gestor::de_agujeros(o.op.tipo) || elegidos.is_empty() {
                continue;
            }
            let mut nombre: TextoFijo<32> = TextoFijo::vacio();
            let _ = write!(nombre, "{prefijo} {k}");
            let nombre = cam_biblioteca::nombre::Nombre::nuevo(nombre.como_str());
            // El fresado circular, el helicoidal y la rosca toman el diámetro del círculo:
            // el elegido que es un círculo va copiado entero (los círculos se hacen antes
            // que los puntos sueltos, cada grupo en el orden elegido).
            let con_circulos = o.op.tipo != cam_biblioteca::proceso::TipoOperacion::Perforado;
            let mut faltan = 0;
            for &h in elegidos {
                if con_circulos {
                    let igual = |c: &cam_biblioteca::nombre::Nombre| capa.esta_en_blanco() || c.como_str().eq_ignore_ascii_case(capa.como_str());
                    let circulo = self.dxf_elementos[..ne].iter().find(|e| igual(&e.capa) && e.figura.es_circulo() && matches!(e.figura, cam_biblioteca::contorno::Figura::Arco { c, .. } if gestor::huella_punto(c) == h)).copied();
                    if let Some(mut e) = circulo {
                        let j = ne + desde.1 + puestos_e;
                        if j >= self.dxf_elementos.len() {
                            return Err(TextoFijo::de("No entran todos los agujeros elegidos en la memoria del dibujo."));
                        }
                        e.capa = nombre;
                        self.dxf_elementos[j] = e;
                        puestos_e += 1;
                        continue;
                    }
                }
                let mut hallado = None;
                gestor::agujeros_de_capa(&self.dxf_elementos[..ne], &self.dxf_puntos[..np], &capa, |p| {
                    if hallado.is_none() && gestor::huella_punto(p) == h {
                        hallado = Some(p);
                    }
                });
                let Some(p) = hallado else {
                    faltan += 1;
                    continue;
                };
                let j = np + desde.0 + puestos;
                if j >= self.dxf_puntos.len() {
                    return Err(TextoFijo::de("No entran todos los agujeros elegidos en la memoria de puntos."));
                }
                self.dxf_puntos[j] = PuntoCapa { p, capa: nombre };
                puestos += 1;
            }
            if faltan > 0 {
                let mut t: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(t, "{}: {faltan} de los agujeros elegidos ya no están en el dibujo. Elegilos de nuevo en Geometría.", g.titulo(i).como_str());
                return Err(t);
            }
            // «Como en el dibujo» = en el orden en que se eligieron.
            if let Some(op) = proceso.operacion_mut(k) {
                op.capa = nombre;
                ops |= 1 << i;
            }
        }
        Ok((puestos, puestos_e, ops))
    }

    /// Arma la vista previa del recorrido de la operación del diálogo, si se ve su página y
    /// cambió algo (sus parámetros, su geometría o el material). Se genera como el programa de
    /// verdad, solo esa operación (aunque esté desactivada), con los agujeros elegidos en el
    /// diálogo puestos después de los del gestor. Dice si la volvió a armar.
    fn armar_previa(&mut self) -> bool {
        if !matches!(self.modal, Modal::Operacion) || self.ventana_operacion.pagina() != dialogo_operacion::Pagina::Vista {
            return false;
        }
        let i = self.ventana_operacion.indice;
        let mut g = self.ventana_operacion.grupo;
        let Some(o) = g.op_mut(i) else { return false };
        o.op.activa = true;
        let o = g.ops()[i];
        let (ne, np) = (self.dxf_n_elementos, self.dxf_n_puntos);
        let geometria = if o.op.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve { self.diseno.huella_relieve_cara() } else { gestor::huella_capa(&self.dxf_elementos[..ne], &self.dxf_puntos[..np], &g.agujeros_de(&o).0) };
        let material = self.proceso.material;
        let huella = g.huella(i, geometria, &material);
        if self.previa.vigente(huella) {
            return false;
        }
        if o.huerfana {
            self.previa.fallo(huella, "La geometría de esta operación ya no está en el trabajo.");
            return true;
        }
        let mascara = 1u32 << i;
        let mut proceso = g.a_proceso_de(material, mascara);
        let (desde, desde_e) = (self.dxf_n_puntos_op, self.dxf_n_elementos_op);
        let (extra, extra_e) = match self.poner_agujeros_elegidos(&g, &mut proceso, mascara, (desde, desde_e), "#PREVIA") {
            Ok((n, ne, _)) => (n, ne),
            Err(t) => {
                self.previa.fallo(huella, t.como_str());
                return true;
            }
        };
        let radios = g.radios(&self.biblioteca, mascara).unwrap_or([Q64::CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D]);
        let ficha = self.ficha_maquina();
        let alcance = ficha.as_ref().and_then(|m| m.alcanza(proceso.setup.cara.ejes()[2]));
        let mut proceso = proceso.segun_maquina(alcance);
        proceso.almacen = almacen_de(ficha.as_ref());
        let ejes = proceso.ejes_de_vuelta();
        let biblioteca = &self.biblioteca;
        let decimales = self.config.corte.decimales;
        let corrimiento = proceso.desplazamiento();
        // El relieve de la cara, si la operación es de relieve.
        let tallado::MemoriaRelieve { alturas, dist, trabajo, huella: huella_fresa, z, medio } = &mut self.relieve;
        let imagen = &mut self.imagen;
        let tabla = if tallado::usa_relieve(&proceso) {
            match self.diseno.con_croquis_de_cara(|cs| tallado::armar(cs, &proceso, &biblioteca, alturas, dist, trabajo, medio, imagen)) {
                Ok(Some(t)) => Some(t),
                Ok(None) => {
                    self.previa.fallo(huella, "La cara no tiene relieve: Tallado → Relieve en un contorno del sketch.");
                    return true;
                }
                Err(m) => {
                    self.previa.fallo(huella, m);
                    return true;
                }
            }
        } else {
            None
        };
        let mut rc = tabla.as_ref().map(|t| RelieveCara { tabla: t, huella: huella_fresa, z });
        let en_v = &mut self.en_v;
        let tensor = &mut *self.tensor;
        let (elementos, contornos, puntos) = (&mut self.dxf_elementos[..ne + desde_e + extra_e], &mut *self.dxf_contornos, &mut self.dxf_puntos[..np + desde + extra]);
        self.previa.armar(huella, &radios, ejes, corrimiento, |salida| generar_proceso_con(elementos, contornos, puntos, &proceso, &biblioteca, decimales, rc.as_mut(), Some(en_v), Some(tensor), salida).map(|_| ()));
        true
    }

    /// ¿La operación `i` del gestor está sucia respecto del último dibujo
    /// armado desde el trabajo? (`None` si no hay gestor o no existe).
    pub fn operacion_sucia(&self, i: usize) -> Option<bool> {
        let g = self.gestor.as_ref()?;
        let o = g.ops().get(i)?;
        Some(g.sucia(i, self.geometria_de(o), &self.proceso.material))
    }

    /// La huella de la geometría que usa una operación: la de su capa en el dibujo armado.
    fn geometria_de(&self, o: &gestor::OperacionCam) -> u64 {
        // El relieve no tiene trazos: su geometría es la del relieve de la cara.
        if o.op.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve {
            return self.diseno.huella_relieve_cara();
        }
        let capa = self.gestor.as_ref().map_or(o.op.capa, |g| g.agujeros_de(o).0);
        gestor::huella_capa(&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos], &capa)
    }

    /// La huella del trabajo entero (su archivo sin el gestor).
    fn huella_del_trabajo(&self) -> u64 {
        let mut h = diseno::Fnv::nuevo();
        self.diseno.escribir(|b| {
            for &x in b {
                h.0 = (h.0 ^ x as u64).wrapping_mul(0x0100_0000_01b3);
            }
        });
        h.0
    }

    /// Arma el dibujo desde el trabajo y pone al día el gestor, sin ventanas.
    /// `silencioso`: si algo no deja (pieza a medias, vacía…), no avisa.
    pub fn preparar_gestor(&mut self, silencioso: bool) -> bool {
        let modal = self.modal;
        self.armando_gestor = true;
        let ok = self.diseno.bloque().is_some() && (!silencioso || self.diseno.pieza_incompleta().is_none()) && self.mecanizar_diseno();
        self.armando_gestor = false;
        if silencioso {
            // Lo que se haya avisado en silencio no se ve.
            if !matches!(modal, Modal::Pregunta(_) | Modal::Mensaje { .. }) {
                self.avisos.cerrar();
            }
            self.modal = modal;
        }
        if ok {
            self.huella_armada = Some(self.huella_del_trabajo());
        }
        ok
    }

    /// Pone al día el gestor de trayectorias con el trabajo (Máquina →
    /// Fresadora la primera vez): una operación por clase de maquinados y una por
    /// capa suelta (grabados, puntos) del proceso propuesto.
    fn sincronizar_gestor(&mut self) {
        let mut maq = [diseno::FuenteMaquinado { trama: None, hoja: 0, k: 0, capa: TextoFijo::vacio(), mecanizado: diseno::Mecanizado::Exterior, herr: 0, nombre: TextoFijo::vacio() }; diseno::MAX_FUENTES];
        let biblioteca = &self.biblioteca;
        let n = match self.diseno.maquinados_2d(&mut maq) {
            Some(Ok(n)) => n,
            Some(Err(())) => return,
            None => return,
        };
        let vacia = gestor::Fuente { origen: gestor::OrigenOp::Manual, propuesta: cam_biblioteca::proceso::Operacion::nueva(cam_biblioteca::proceso::TipoOperacion::Grabado, cam_biblioteca::nombre::Nombre::VACIO, 1), herramienta_elegida: false, nombre: TextoFijo::vacio() };
        let mut fuentes = [vacia; gestor::MAX_OPS];
        let mut nf = 0;
        for f in &maq[..n] {
            fuentes[nf] = gestor::propuesta_de(f, &biblioteca);
            nf += 1;
        }
        // El relieve de la cara: desbaste y acabado, por su capa interna; el tallado en V, por
        // la suya.
        let mut internas = [None; 3];
        if self.diseno.hay_relieve_cara() {
            let [d, a] = tallado::propuestas(&biblioteca);
            (internas[0], internas[1]) = (Some(d), Some(a));
        }
        if self.diseno.hay_en_v_cara() {
            internas[2] = Some(tallado::propuesta_en_v(&biblioteca, self.diseno.tope_en_v_cara()));
        }
        for o in internas.into_iter().flatten() {
            if nf < fuentes.len() {
                let mut nombre: TextoFijo<48> = TextoFijo::vacio();
                nombre.agregar(o.nombre.como_str());
                fuentes[nf] = gestor::Fuente { origen: gestor::OrigenOp::Capa(o.capa), propuesta: o, herramienta_elegida: false, nombre };
                nf += 1;
            }
        }
        for o in self.proceso.operaciones.iter() {
            let de_maquinado = maq[..n].iter().any(|f| f.capa.como_str().eq_ignore_ascii_case(o.capa.como_str()));
            let ya = fuentes[..nf].iter().any(|f| f.origen == gestor::OrigenOp::Capa(o.capa));
            if !de_maquinado && !ya && o.tipo != cam_biblioteca::proceso::TipoOperacion::Relieve && nf < fuentes.len() {
                let mut nombre: TextoFijo<48> = TextoFijo::vacio();
                nombre.agregar(o.capa.como_str());
                fuentes[nf] = gestor::Fuente { origen: gestor::OrigenOp::Capa(o.capa), propuesta: *o, herramienta_elegida: false, nombre };
                nf += 1;
            }
        }
        if self.gestor.is_none() {
            self.gestor = Some(self.grupo_de_fabrica());
        }
        let Some(g) = self.gestor.as_mut() else { return };
        if let Err(e) = g.sincronizar(&fuentes[..nf], &biblioteca) {
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "No entran todas las operaciones: {e}.");
            self.diseno.avisar_publico(t.como_str());
        }
    }

    /// Pieza con caras, cuerpos, redondeos u otros planos: desbaste y acabado
    /// 3D desde arriba sobre el mapa de alturas (se arma al generar).
    /// Una pieza que no entró entera no se mecaniza ni se verifica: lo dice.
    fn pieza_a_medias(&mut self) -> bool {
        let Some(motivo) = self.diseno.pieza_incompleta() else { return false };
        self.mensaje("La pieza está incompleta", motivo, true);
        true
    }

    /// `false`: no entran todos los maquinados en el proceso.
    fn aplicar_plan(&mut self, plan: &diseno::PlanPieza) -> bool {
        use cam_biblioteca::nombre::Nombre;
        use cam_biblioteca::proceso::{Operacion, Profundidad, TipoOperacion};
        if plan.sin_lugar > 0 {
            return false;
        }
        self.proceso.material.espesor = plan.espesor;
        // El plan es todo fresado: la herramienta tiene que cortar de costado.
        let biblioteca = &self.biblioteca;
        let fresa = |t: u32| biblioteca.buscar(t).is_some_and(|f| f.herramienta.corte_lateral == cam_biblioteca::herramienta::CorteLateral::Si);
        let herramienta = biblioteca.activa.filter(|&t| fresa(t)).or_else(|| biblioteca.iter().map(|f| f.numero_t).find(|&t| fresa(t))).unwrap_or(1);
        // Lo que perfora (la broca, el escariador, el mandrinador, el avellanador, el macho).
        let broca = |t: u32| biblioteca.buscar(t).is_some_and(|f| f.herramienta.perfora());
        for (g, (nombre, m)) in plan.grupos[..plan.n].iter().enumerate() {
            let (mut tipo, prof) = match *m {
                diseno::Mecanizado::Exterior => (TipoOperacion::ContornoExterior, Profundidad::Pasante),
                diseno::Mecanizado::InteriorPasante => (TipoOperacion::ContornoInterior, Profundidad::Pasante),
                diseno::Mecanizado::Vaciado(d) => (TipoOperacion::Vaciado, Profundidad::Fija(d)),
                diseno::Mecanizado::Borde { medida, desde, exterior, .. } => (if exterior { TipoOperacion::ContornoExterior } else { TipoOperacion::ContornoInterior }, Profundidad::Fija(desde + medida)),
            };
            let perfil = if let diseno::Mecanizado::Borde { medida, chaflan, desde, .. } = *m { Some(cam_biblioteca::proceso::Perfil { medida, chaflan, desde }) } else { None };
            // La herramienta que eligió el maquinado (el trabajo ya vio que
            // sirve): una broca perfora sus agujeros.
            let elegida = plan.herr[g];
            // Un chaflán lo hace la fresa en V (si hay): la forma es la de la fresa.
            let en_v = biblioteca.iter().find(|f| f.herramienta.corte_lateral == cam_biblioteca::herramienta::CorteLateral::Si && f.herramienta.tan_medio_angulo_punta().is_some_and(|t| t > Q64::CERO)).map(|f| f.numero_t);
            let propia = if matches!(m, diseno::Mecanizado::Borde { chaflan: true, .. }) { en_v.unwrap_or(herramienta) } else { herramienta };
            let con = if elegida != 0 && (fresa(elegida) || broca(elegida)) { elegida } else { propia };
            if broca(con) {
                tipo = TipoOperacion::Perforado;
            }
            let sirve = |t: u32| if tipo == TipoOperacion::Perforado { broca(t) } else { fresa(t) };
            let capa = Nombre::nuevo(nombre.como_str());
            let existe = self.proceso.operaciones.iter().any(|o| o.capa.como_str().eq_ignore_ascii_case(nombre.como_str()));
            if !existe && self.proceso.operaciones.agregar(Operacion::nueva(tipo, capa, con)).is_err() {
                return false;
            }
            for o in self.proceso.operaciones.iter_mut() {
                if o.capa.como_str().eq_ignore_ascii_case(nombre.como_str()) {
                    if o.tipo != tipo || !sirve(o.herramienta) || (elegida != 0 && o.herramienta != con) {
                        // Se propuso como otra cosa, o el maquinado dice otra herramienta.
                        o.herramienta = con;
                        o.puentes = cam_biblioteca::proceso::puentes_de(tipo);
                        let mut t: TextoFijo<96> = TextoFijo::vacio();
                        let _ = write!(t, "{} · {}", cam_biblioteca::proceso::nombre_tipo(tipo), nombre.como_str());
                        o.nombre = Nombre::nuevo(t.como_str());
                    }
                    o.tipo = tipo;
                    o.profundidad = prof;
                    o.contorno.perfil = perfil;
                    o.trama = plan.tramas[g];
                    if perfil.is_some() {
                        o.puentes = 0;
                    }
                }
            }
        }
        // El relieve de la cara: desbaste y acabado; los contornos en V, su tallado (los que ya
        // están quedan como el usuario los dejó); sin relieve o sin contornos en V, se quitan.
        let (con_relieve, con_en_v) = (self.diseno.hay_relieve_cara(), self.diseno.hay_en_v_cara());
        let mut nuevas = [None; 3];
        if con_relieve {
            let [d, a] = tallado::propuestas(&biblioteca);
            (nuevas[0], nuevas[1]) = (Some(d), Some(a));
        }
        if con_en_v {
            nuevas[2] = Some(tallado::propuesta_en_v(&biblioteca, self.diseno.tope_en_v_cara()));
        }
        for o in nuevas.into_iter().flatten() {
            let existe = self.proceso.operaciones.iter().any(|x| x.capa.como_str() == o.capa.como_str());
            if !existe && self.proceso.operaciones.agregar(o).is_err() {
                return false;
            }
        }
        let sobra = |x: &Operacion| (!con_relieve && x.tipo == TipoOperacion::Relieve) || (!con_en_v && x.capa.como_str() == tallado::CAPA_EN_V);
        if self.proceso.operaciones.iter().any(sobra) {
            let quedan: [Option<Operacion>; cam_biblioteca::proceso::MAX_OPERACIONES] = core::array::from_fn(|i| self.proceso.operaciones.iter().nth(i).copied().filter(|x| !sobra(x)));
            self.proceso.operaciones = cam_biblioteca::lista::ListaFija::nueva();
            for o in quedan.into_iter().flatten() {
                let _ = self.proceso.operaciones.agregar(o);
            }
        }
        // Orden: lo que no suelta la pieza primero (vaciados e interiores), el
        // contorno exterior al final (estable dentro de cada tipo).
        use cam_biblioteca::proceso::TIPOS_OPERACION;
        let mut ops = [Operacion::nueva(TipoOperacion::Grabado, Nombre::VACIO, 1); cam_biblioteca::proceso::MAX_OPERACIONES];
        let mut n = 0;
        for o in self.proceso.operaciones.iter() {
            ops[n] = *o;
            n += 1;
        }
        let clave = |o: &Operacion| cam_biblioteca::proceso::orden_recomendado(o.tipo);
        let _ = TIPOS_OPERACION;
        for i in 1..n {
            let mut j = i;
            while j > 0 && clave(&ops[j]) < clave(&ops[j - 1]) {
                ops.swap(j, j - 1);
                j -= 1;
            }
        }
        self.proceso.operaciones = cam_biblioteca::lista::ListaFija::de(&ops[..n]);
        if self.diseno.bloque().is_none() && self.diseno.hay_extrusiones_laterales() {
            self.diseno.avisar_publico("Lo extruido en los planos frontal y lateral o en croquis sobre caras no se mecaniza todavía (solo lo del plano superior, desde arriba).");
        }
        if plan.omitidos > 0 {
            let mut t: TextoFijo<160> = TextoFijo::vacio();
            let _ = write!(t, "{} extrusión(es) no se pueden mecanizar desde arriba (no tienen material debajo o no abren arriba) y se omitieron.", plan.omitidos);
            self.diseno.avisar_publico(t.como_str());
        }
        true
    }

    // ── Ensamblaje ───────────────────────────────────────────────────

    /// Lee la pieza de `ruta` en la pieza auxiliar. Devuelve un mensaje si no se pudo.
    fn cargar_pieza_aux(&mut self, ruta: &[u8]) -> Result<(), TextoFijo<240>> {
        let error = |t: &str| {
            let mut m: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(m, "{} ({})", t, nombre_de(ruta));
            m
        };
        let Some(aux) = self.pieza_aux.as_mut() else { return Err(error("No hay memoria para leer piezas")) };
        let Ok(r) = Ruta::de(ruta) else { return Err(error("Ruta inválida")) };
        let n = k::leer_archivo(r.con_cero(), self.dxf_texto).map_err(|_| error("No se pudo leer la pieza"))?;
        aux.leer(&self.dxf_texto[..n]).map_err(|_| error("La pieza tiene un error"))?;
        if let Some(motivo) = aux.pieza_incompleta() {
            return Err(error(motivo));
        }
        if aux.con_solido(|s| s.caja().is_none()) {
            return Err(error("La pieza no tiene sólido (nada extruido)"));
        }
        Ok(())
    }

    /// Inserta la pieza del archivo `ruta` como componente nuevo.
    pub fn insertar_componente(&mut self, ruta: &[u8]) -> bool {
        if let Err(m) = self.cargar_pieza_aux(ruta) {
            self.mensaje("Insertar componente", m.como_str(), true);
            return false;
        }
        let nombre = nombre_de(ruta);
        let nombre = nombre.strip_suffix(".croquis").unwrap_or(nombre);
        let c = ensamble::Componente::nuevo(nombre, core::str::from_utf8(ruta).unwrap_or(""));
        let (ens, aux) = (&mut self.ensamble, &self.pieza_aux);
        let hecho = aux.as_ref().is_some_and(|a| a.con_solido(|s| ens.agregar(c, s, true).is_some()));
        if hecho && self.ensamble.componentes().len() == 1 {
            self.ensamble.encuadrar();
        }
        self.fijar_modo(Modo::Ensamble);
        self.sucio = true;
        hecho
    }

    /// Inserta la pieza que se está diseñando (tiene que estar guardada: el
    /// ensamblaje la nombra por su archivo).
    pub fn insertar_pieza_actual(&mut self) -> bool {
        if self.pieza_a_medias() {
            return false;
        }
        if !self.tiene_archivo_diseno || self.diseno.modificado {
            self.mensaje("Insertar la pieza actual", "Guardá la pieza primero: el ensamblaje la nombra por su archivo.", false);
            return false;
        }
        if self.diseno.caja_solido().is_none() {
            self.mensaje("Insertar la pieza actual", "La pieza no tiene sólido (nada extruido).", false);
            return false;
        }
        let ruta = self.archivo_diseno.clone();
        let nombre = nombre_de(ruta.como_bytes());
        let nombre = nombre.strip_suffix(".croquis").unwrap_or(nombre);
        let c = ensamble::Componente::nuevo(nombre, core::str::from_utf8(ruta.como_bytes()).unwrap_or(""));
        let ens = &mut self.ensamble;
        let hecho = self.diseno.con_solido(|s| ens.agregar(c, s, true).is_some());
        if hecho && self.ensamble.componentes().len() == 1 {
            self.ensamble.encuadrar();
        }
        self.fijar_modo(Modo::Ensamble);
        hecho
    }

    /// Abre un `.ensamble`: vuelve a leer las piezas de sus componentes.
    pub fn abrir_ensamble(&mut self, ruta: &[u8]) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        let n = match k::leer_archivo(r.con_cero(), self.dxf_texto) {
            Ok(n) => n,
            Err(e) => {
                self.error_archivo("abrir", ruta, e);
                return false;
            }
        };
        let mut lista = [ensamble::Componente::nuevo("", ""); ensamble::MAX_COMPONENTES];
        let mut nl = 0;
        if let Err(linea) = ensamble::Ensamble::leer(&self.dxf_texto[..n], |c| {
            if nl < lista.len() {
                lista[nl] = c;
                nl += 1;
            }
        }) {
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "{}: error en la línea {}.", nombre_de(ruta), linea);
            self.mensaje("Abrir ensamblaje", t.como_str(), true);
            return false;
        }
        self.ensamble.vaciar();
        let mut faltan = 0;
        for c in &lista[..nl] {
            if self.cargar_pieza_aux(c.ruta.como_bytes()).is_err() {
                faltan += 1;
                continue;
            }
            let (ens, aux) = (&mut self.ensamble, &self.pieza_aux);
            if let Some(a) = aux.as_ref() {
                a.con_solido(|s| ens.agregar(*c, s, false));
            }
        }
        // Las relaciones nombran componentes por número: solo si se leyeron todos.
        if faltan == 0 {
            if let Ok(n) = k::leer_archivo(r.con_cero(), self.dxf_texto) {
                self.ensamble.leer_relaciones(&self.dxf_texto[..n]);
            }
        }
        self.ensamble.modificado = false;
        self.archivo_ensamble = r;
        self.tiene_archivo_ensamble = true;
        self.fijar_modo(Modo::Ensamble);
        self.ensamble.encuadrar();
        if faltan > 0 {
            let mut t: TextoFijo<240> = TextoFijo::vacio();
            let _ = write!(t, "No se pudieron leer {} pieza(s) del ensamblaje (¿se movieron los archivos?).", faltan);
            self.mensaje("Abrir ensamblaje", t.como_str(), true);
        }
        true
    }

    fn guardar_ensamble_en(&mut self, ruta: &[u8]) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        let mut buf = [0u8; 8 * 1024];
        let mut n = 0;
        self.ensamble.escribir(|l| {
            let k = l.len().min(buf.len() - n);
            buf[n..n + k].copy_from_slice(&l[..k]);
            n += k;
        });
        match k::guardar_seguro(r.con_cero(), &buf[..n], 0o644) {
            Ok(()) => {
                self.ensamble.modificado = false;
                self.archivo_ensamble = r;
                self.tiene_archivo_ensamble = true;
                true
            }
            Err(e) => {
                self.error_archivo("guardar", ruta, e);
                false
            }
        }
    }

    fn mostrar_propiedades_ensamble(&mut self) {
        let densidad = self.diseno.densidad;
        match self.ensamble.propiedades(densidad) {
            Some(p) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let v = |q: Q64, d: u32| {
                    let mut b = [0u8; 48];
                    TextoFijo::<48>::de(q.escribir_corto(d, &mut b))
                };
                let _ = write!(
                    t,
                    "{} componente(s). Masa {} g (densidad {} g/mm³), volumen {} mm³. Centro de masa: X {}  Y {}  Z {} mm.",
                    p.componentes,
                    v(p.masa, 2).como_str(),
                    v(densidad, 4).como_str(),
                    v(p.volumen, 2).como_str(),
                    v(p.centro[0], 2).como_str(),
                    v(p.centro[1], 2).como_str(),
                    v(p.centro[2], 2).como_str()
                );
                self.mensaje("Propiedades físicas del ensamblaje", t.como_str(), false);
            }
            None => self.mensaje("Propiedades físicas del ensamblaje", "El ensamblaje está vacío.", false),
        }
    }

    /// Lee un diseño (`.croquis`) o importa un DXF para editarlo.
    pub fn abrir_diseno(&mut self, ruta: &[u8]) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        let n = match k::leer_archivo(r.con_cero(), self.dxf_texto) {
            Ok(n) => n,
            Err(e) => {
                self.error_archivo("abrir", ruta, e);
                return false;
            }
        };
        let es_dxf = ruta.len() > 4 && ruta[ruta.len() - 4..].eq_ignore_ascii_case(b".dxf");
        self.modo = Modo::Diseno;
        self.sucio = true;
        self.diseno.fijar_area(self.area_diseno());
        if es_dxf {
            match self.diseno.importar_dxf_trabajo(&self.dxf_texto[..n]) {
                Ok(ignoradas) => {
                    self.tiene_archivo_diseno = false;
                    let mut t = TextoFijo::de(nombre_de(ruta));
                    t.agregar(" (sin guardar)");
                    self.titulo_diseno = t;
                    // Se guarda como .croquis junto al DXF.
                    let mut sugerido = Ruta::de(&ruta[..ruta.len() - 4]).unwrap_or(Ruta::vacia());
                    let _ = sugerido.agregar(b".croquis");
                    self.archivo_diseno = sugerido;
                    self.diseno.modificado = true;
                    if ignoradas > 0 {
                        let mut t: TextoFijo<240> = TextoFijo::vacio();
                        let _ = write!(t, "Se ignoraron {} entidades no soportadas del DXF.", ignoradas);
                        self.mensaje("DXF importado", t.como_str(), false);
                    }
                    true
                }
                Err(e) => {
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "{e}");
                    self.mensaje("DXF inválido", t.como_str(), true);
                    false
                }
            }
        } else {
            // La sección del gestor de trayectorias va al final («maquina …»).
            let texto = &self.dxf_texto[..n];
            let corte = (0..n).find(|&i| (i == 0 || texto[i - 1] == b'\n') && texto[i..].starts_with(b"maquina ")).unwrap_or(n);
            let gestor = match core::str::from_utf8(&texto[corte..]) {
                Ok(t) if corte < n => Some(gestor::GrupoMaquina::leer(t).map_err(|e| (texto[..corte].iter().filter(|&&b| b == b'\n').count() as u32 + e.linea, e.motivo))),
                Ok(_) => None,
                Err(_) => Some(Err((0, "no es texto UTF-8"))),
            };
            if let Some(Err((linea, motivo))) = gestor {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "Línea {linea}: {motivo} (gestor de trayectorias).");
                self.mensaje("Diseño ilegible", t.como_str(), true);
                return false;
            }
            match self.diseno.leer(&self.dxf_texto[..corte]) {
                Ok(()) => {
                    self.gestor = gestor.and_then(|g| g.ok());
                    self.archivo_diseno = r;
                    self.tiene_archivo_diseno = true;
                    if self.diseno.bloque().is_none() {
                        self.diseno.avisar_publico("Archivo anterior, sin material: se abre como estaba. Nuevo arranca un trabajo con material.");
                    }
                    true
                }
                Err(e) => {
                    self.tiene_archivo_diseno = false;
                    self.titulo_diseno = TextoFijo::de("trabajo sin título");
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "{e}");
                    self.mensaje("Diseño ilegible", t.como_str(), true);
                    false
                }
            }
        }
    }

    /// Escribe el diseño (`.croquis`) o su DXF en `ruta`.
    fn guardar_diseno_en(&mut self, ruta: &[u8], dxf: bool) -> bool {
        let Ok(r) = Ruta::de(ruta) else { return false };
        // El texto se arma en el buffer de lectura de DXF (grande y libre ahora).
        let (buf, diseno) = (&mut *self.dxf_texto, &self.diseno);
        let mut n = 0usize;
        let mut lleno = false;
        let mut poner = |l: &[u8]| {
            if n + l.len() <= buf.len() {
                buf[n..n + l.len()].copy_from_slice(l);
                n += l.len();
            } else {
                lleno = true;
            }
        };
        if dxf {
            diseno.escribir_dxf(&mut poner);
        } else {
            diseno.escribir(&mut poner);
            if let Some(g) = &self.gestor {
                g.escribir(&mut poner);
            }
        }
        if lleno {
            self.mensaje("Diseño demasiado grande", "No entra en el espacio para guardar.", true);
            return false;
        }
        match k::guardar_seguro(r.con_cero(), &self.dxf_texto[..n], 0o644) {
            Ok(()) => {
                if dxf {
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "Diseño exportado en {}.", nombre_de(ruta));
                    self.mensaje("Exportado", t.como_str(), false);
                } else {
                    self.archivo_diseno = r;
                    self.tiene_archivo_diseno = true;
                    self.diseno.modificado = false;
                }
                self.sucio = true;
                true
            }
            Err(e) => {
                self.error_archivo("guardar", ruta, e);
                false
            }
        }
    }

    /// Guarda el trabajo (con su gestor de trayectorias) en `ruta`.
    pub fn guardar_diseno_como(&mut self, ruta: &[u8]) -> bool {
        self.guardar_diseno_en(ruta, false)
    }

    /// Guarda el diseño en su archivo (o pide nombre).
    pub fn guardar_diseno(&mut self) -> bool {
        if self.tiene_archivo_diseno {
            let r = self.archivo_diseno.clone();
            self.guardar_diseno_en(r.como_bytes(), false)
        } else {
            self.abrir_dialogo(Proposito::GuardarDisenoComo);
            false
        }
    }

    pub fn nuevo_diseno(&mut self) {
        self.diseno.fijar_area(self.area_diseno());
        self.diseno.nuevo_trabajo(diseno::Bloque::default());
        self.diseno.abrir_material();
        self.gestor = None;
        self.cinta.pestana = cinta::PESTANA_MATERIAL;
        self.tiene_archivo_diseno = false;
        self.archivo_diseno = Ruta::vacia();
        self.titulo_diseno = TextoFijo::de("trabajo sin título");
        self.modo = Modo::Diseno;
        self.sucio = true;
    }

    /// `pieza.dxf` → `pieza.proceso` (junto al dibujo).
    fn ruta_proceso(&self) -> Ruta {
        let b = self.dxf_ruta.como_bytes();
        if b.is_empty() {
            return Ruta::vacia();
        }
        let base = if b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".dxf") {
            &b[..b.len() - 4]
        } else if b.len() > 8 && b[b.len() - 8..].eq_ignore_ascii_case(b".croquis") {
            &b[..b.len() - 8]
        } else {
            b
        };
        let mut r = Ruta::de(base).unwrap_or(Ruta::vacia());
        let _ = r.agregar(b".proceso");
        r
    }

    fn abrir_proceso(&mut self) {
        if !self.dxf_cargado {
            self.mensaje("Proceso de mecanizado", "Primero importá un dibujo DXF (Proceso → Importar DXF).", false);
            return;
        }
        let capas = capas_del_dibujo(&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos]);
        let nombre: TextoFijo<80> = if self.dxf_ruta.como_bytes().is_empty() { TextoFijo::de("diseño sin guardar") } else { TextoFijo::de(nombre_de(self.dxf_ruta.como_bytes())) };
        let proceso = self.proceso;
        let biblioteca = &self.biblioteca;
        self.ventana_proceso.abrir(&proceso, &capas, &biblioteca, nombre.como_str());
        self.modal = Modal::Proceso;
        self.sucio = true;
    }

    /// Genera el programa del proceso en el editor y guarda el proceso junto al dibujo.
    pub fn generar_programa(&mut self) -> bool {
        if !self.dxf_cargado {
            self.mensaje("Generar G-code", "Primero importá un dibujo DXF (Proceso → Importar DXF).", false);
            return false;
        }
        if self.dxf_del_diseno && self.pieza_a_medias() {
            return false;
        }
        // Se cambió la cara en el proceso: los trazos y el plan son de otro croquis. Se arma el
        // de la cara nueva (el proceso se abre para revisarlo).
        if self.dxf_del_diseno && self.diseno.bloque().is_some() && !self.diseno.necesita_3d() && self.diseno.cara_mecanizado() != self.proceso.setup.cara {
            let cara = self.proceso.setup.cara;
            if self.mecanizar_diseno() {
                let mut t: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(t, "Se armó el proceso de la cara {}: revisalo y generá.", cara.nombre());
                self.diseno.avisar_publico(t.como_str());
            }
            return false;
        }
        // Los agujeros elegidos, solo si el proceso usa sus capas (las arma el gestor).
        let usa_elegidos = self.proceso.operaciones.iter().any(|o| o.capa.como_str().starts_with("#AGUJEROS "));
        let (ne, np) = if usa_elegidos { (self.dxf_n_elementos + self.dxf_n_elementos_op, self.dxf_n_puntos + self.dxf_n_puntos_op) } else { (self.dxf_n_elementos, self.dxf_n_puntos) };
        let proceso = self.proceso;
        let proceso = self.proceso_segun_maquina(&proceso);
        // Las huellas del gestor, ANTES de generar: el generador reorienta los
        // contornos del dibujo (concordante) y después ya no es el del trabajo.
        let huellas: [u64; gestor::MAX_OPS] = match (&self.gestor, self.dxf_del_diseno) {
            (Some(g), true) => core::array::from_fn(|i| g.ops().get(i).map_or(0, |o| self.geometria_de(o))),
            _ => [0; gestor::MAX_OPS],
        };
        let biblioteca = &self.biblioteca;
        let decimales = self.config.corte.decimales;
        // El relieve de la cara (la tabla de alturas), si hay operaciones de relieve.
        let tallado::MemoriaRelieve { alturas, dist, trabajo, huella: huella_fresa, z, medio } = &mut self.relieve;
        let imagen = &mut self.imagen;
        let tabla = if tallado::usa_relieve(&proceso) {
            match self.diseno.con_croquis_de_cara(|cs| tallado::armar(cs, &proceso, &biblioteca, alturas, dist, trabajo, medio, imagen)) {
                Ok(Some(t)) => Some(t),
                Ok(None) => {
                    self.mensaje("No se pudo generar el G-code", "Hay operaciones de relieve pero la cara no tiene relieve: Tallado → Relieve en un contorno del sketch.", true);
                    return false;
                }
                Err(m) => {
                    self.mensaje("No se pudo generar el G-code", m, true);
                    return false;
                }
            }
        } else {
            None
        };
        // El fondo del relieve en Z, como lo usa el generador (el de la primera operación).
        let fondo = tabla.as_ref().and_then(|t| {
            let o = proceso.operaciones.iter().find(|o| o.activa && o.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve)?;
            let prof = match o.profundidad {
                cam_biblioteca::proceso::Profundidad::Pasante => t.extremos().0.max(Q64::CERO),
                cam_biblioteca::proceso::Profundidad::Fija(d) => d,
            };
            Some((t.rejilla, o.enlace.tope - prof))
        });
        let mut rc = tabla.as_ref().map(|t| RelieveCara { tabla: t, huella: huella_fresa, z });
        let en_v = &mut self.en_v;
        let tensor = &mut *self.tensor;
        let (elementos, contornos, puntos) = (&mut self.dxf_elementos[..ne], &mut *self.dxf_contornos, &mut self.dxf_puntos[..np]);
        // Ensayo sin escribir: si el proceso tiene un error o el programa no
        // entra, se avisa y el editor queda como estaba.
        let mut total = 0usize;
        let ensayo = generar_proceso_con(elementos, contornos, puntos, &proceso, &biblioteca, decimales, rc.as_mut(), Some(&mut *en_v), Some(&mut *tensor), |l| total += l.len());
        match ensayo {
            Err(e) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}.");
                self.mensaje("No se pudo generar el G-code", t.como_str(), true);
                return false;
            }
            Ok(_) if total > self.editor.capacidad() => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "El programa generado ({} MB) no entra en el editor ({} MB).", total >> 20, self.editor.capacidad() >> 20);
                self.mensaje("G-code demasiado grande", t.como_str(), true);
                return false;
            }
            Ok(_) => {}
        }
        let (elementos, contornos, puntos) = (&mut self.dxf_elementos[..ne], &mut *self.dxf_contornos, &mut self.dxf_puntos[..np]);
        let mut resumen = None;
        let mut error = None;
        let carga = self.editor.cargar_desde(|buf| {
            let mut pos = 0usize;
            let mut desborde = false;
            match generar_proceso_con(elementos, contornos, puntos, &proceso, &biblioteca, decimales, rc.as_mut(), Some(&mut *en_v), Some(&mut *tensor), |linea| {
                if pos + linea.len() <= buf.len() {
                    buf[pos..pos + linea.len()].copy_from_slice(linea);
                    pos += linea.len();
                } else {
                    desborde = true;
                }
            }) {
                Ok(r) if !desborde => {
                    resumen = Some(r);
                    Ok(pos)
                }
                Ok(_) => Err(()),
                Err(e) => {
                    error = Some(e);
                    Err(())
                }
            }
        });
        self.tiene_archivo = false;
        let mut titulo = if self.dxf_ruta.como_bytes().is_empty() { TextoFijo::de("diseño") } else { TextoFijo::de(nombre_de(self.dxf_ruta.como_bytes())) };
        titulo.agregar(" → G-code (sin guardar)");
        self.titulo_sin_archivo = titulo;
        // El bloque de material en la vista (con el cero de pieza elegido): la pieza llega a
        // z = 0; el sobreespesor del stock queda arriba (lo saca el planeado). Y lo que lo agarra.
        self.vista.material = Some(proceso.caja_bloque());
        let piezas = proceso.piezas_sujecion();
        let mut sujecion = [motor::q64::Caja3::VACIA; cam_biblioteca::sujecion::MAX_PIEZAS];
        for (s, p) in sujecion.iter_mut().zip(piezas.iter()) {
            *s = *p;
        }
        self.fijar_sujecion(&sujecion[..piezas.len()]);
        self.bloque_del_proceso = true;
        self.fijar_ejes_programa(proceso.ejes_de_vuelta());
        self.relieve_armado = fondo;
        self.sim.fijar_bloque(self.vista.material, false);
        self.fijar_pieza_simulada(&proceso);
        self.programa_cambiado(true);
        match (carga, resumen, error) {
            (Ok(()), Some(rs), _) => {
                self.modo = Modo::Programa;
                // Lo que sigue es simular y verificar: que esté a la vista.
                self.cinta.pestana = cinta::PESTANA_SIMULACION;
                self.editor.marcar_modificado();
                self.version_generada = self.editor.version();
                // Las operaciones del gestor que entraron quedan al día (su huella).
                if self.dxf_del_diseno {
                    if let Some(g) = self.gestor.as_mut() {
                        let ops = g.ops();
                        let entro: [bool; gestor::MAX_OPS] = core::array::from_fn(|i| ops.get(i).is_some_and(|o| o.op.activa && (proceso.operaciones.iter().any(|c| c.capa.como_str().eq_ignore_ascii_case(o.op.capa.como_str())) || usa_elegidos && self.ops_con_elegidos >> i & 1 == 1)));
                        g.marcar_generadas(&proceso.material, |i| huellas[i], |i| entro[i]);
                    }
                }
                // Guardar el proceso junto al dibujo.
                let mut buf = [0u8; 32 * 1024];
                let mut n = 0;
                proceso.escribir(|l| {
                    let k = l.len().min(buf.len() - n);
                    buf[n..n + k].copy_from_slice(&l[..k]);
                    n += k;
                });
                let ruta_proceso = self.ruta_proceso();
                let guardado = if ruta_proceso.como_bytes().is_empty() { Ok(()) } else { k::guardar_seguro(ruta_proceso.con_cero(), &buf[..n], 0o644) };
                let plural = |n: u32, uno: &'static str, varios: &'static str| if n == 1 { uno } else { varios };
                let mut t: TextoFijo<480> = TextoFijo::vacio();
                let _ = write!(
                    t,
                    "{} {}: {} {}, {} {} y {} {} de herramienta; {} líneas.",
                    rs.operaciones,
                    plural(rs.operaciones, "operación", "operaciones"),
                    rs.contornos,
                    plural(rs.contornos, "contorno", "contornos"),
                    rs.agujeros,
                    plural(rs.agujeros, "agujero", "agujeros"),
                    rs.cambios_herramienta,
                    plural(rs.cambios_herramienta, "cambio", "cambios"),
                    rs.lineas
                );
                if rs.sin_puentes > 0 {
                    let _ = write!(t, " OJO: {} {} sin puentes (no entran): se suelta al cortar.", rs.sin_puentes, plural(rs.sin_puentes, "contorno", "contornos"));
                }
                if rs.sin_alcanzar > 0 {
                    let _ = write!(t, " La fresa no entra en {} {} del dibujo: ahí queda material.", rs.sin_alcanzar, plural(rs.sin_alcanzar, "tramo", "tramos"));
                }
                if rs.sin_entrada > 0 {
                    let _ = write!(t, " OJO: en {} {} la entrada o la salida chocaban con la pieza: va sin ellas.", rs.sin_entrada, plural(rs.sin_entrada, "contorno", "contornos"));
                }
                if rs.diametro_distinto > 0 {
                    let _ = write!(t, " OJO: {} {} no {} del diámetro de la herramienta que los perfora: el agujero sale del tamaño de la herramienta.", rs.diametro_distinto, plural(rs.diametro_distinto, "círculo", "círculos"), plural(rs.diametro_distinto, "es", "son"));
                }
                if rs.broca_grande > 0 {
                    let _ = write!(t, " OJO: en {} {} la broca es igual o más grande que el agujero que termina el escariador o el mandrinador: no le deja nada que cortar.", rs.broca_grande, plural(rs.broca_grande, "círculo", "círculos"));
                }
                if rs.chaflanes > 0 {
                    let _ = write!(t, " El avellanador hace el chaflán de la boca en {} {} de agujero.", rs.chaflanes, plural(rs.chaflanes, "medida", "medidas"));
                }
                let grupo = proceso.material.grupo;
                if let Some(tn) = rs.sin_datos_material {
                    let otras = rs.n_sin_datos_material - 1;
                    let _ = write!(t, " OJO: la T{tn}");
                    if otras > 0 {
                        let _ = write!(t, " y {} {} más", otras, plural(otras, "herramienta", "herramientas"));
                    }
                    let _ = write!(t, " no {} datos de corte para {}: {} con los de siempre (los de la madera).", plural(rs.n_sin_datos_material, "tiene", "tienen"), grupo.en_frase(), plural(rs.n_sin_datos_material, "va", "van"));
                } else if grupo != cam_biblioteca::material::GrupoMaterial::Madera {
                    let _ = write!(t, " Con los datos de corte de cada herramienta para {}.", grupo.en_frase());
                }
                if rs.cajeras_por_vueltas > 0 {
                    let _ = write!(t, " En {} las cajeras van por vueltas de la figura, de adentro hacia afuera y con paso fino.", grupo.en_frase());
                }
                if rs.rampas_en_metal > 0 {
                    let _ = write!(t, " En {} nada entra a pique: {} {} con entrada directa en su herramienta {} en rampa.", grupo.en_frase(), rs.rampas_en_metal, plural(rs.rampas_en_metal, "operación", "operaciones"), plural(rs.rampas_en_metal, "va", "van"));
                }
                if proceso.almacen > 0 {
                    let _ = write!(t, " Centro de mecanizado: {} {} desde el almacén, con la siguiente preparada y el largo de cada una (G43).", rs.cambios_herramienta, plural(rs.cambios_herramienta, "cambio", "cambios"));
                }
                let sujecion = proceso.setup.sujecion.tipo;
                if let Some(z) = rs.retiro_subido {
                    let mut b = [0u8; 48];
                    let _ = write!(t, " Los retiros suben a Z{} para pasar por arriba de {}.", z.escribir_corto(3, &mut b), sujecion.en_frase());
                }
                if sujecion != cam_biblioteca::sujecion::TipoSujecion::Ninguna {
                    let _ = write!(t, " Verificar marca lo que toque {}.", sujecion.en_frase());
                }
                if self.dxf_ignoradas > 0 {
                    let _ = write!(t, " Se ignoraron {} entidades no soportadas del DXF.", self.dxf_ignoradas);
                }
                if guardado.is_err() {
                    t.agregar(" (No se pudo guardar el .proceso junto al dibujo.)");
                }
                let avisos = rs.sin_puentes + rs.sin_alcanzar + rs.diametro_distinto + rs.broca_grande + rs.sin_entrada + rs.n_sin_datos_material > 0;
                self.mensaje(if avisos { "G-code generado, con avisos" } else { "G-code generado" }, t.como_str(), avisos);
                true
            }
            (_, _, Some(e)) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}.");
                self.mensaje("No se pudo generar el G-code", t.como_str(), true);
                false
            }
            _ => {
                self.mensaje("G-code demasiado grande", "El programa generado no entra en el editor.", true);
                false
            }
        }
    }

    /// Carga la biblioteca desde el texto de `herramientas.conf` (`None` si el
    /// archivo no existe: queda la de fábrica). Con error, avisa y usa la de fábrica.
    pub fn cargar_herramientas(&mut self, texto: Option<&[u8]>) {
        self.biblioteca = match texto.map(Biblioteca::leer) {
            None => Biblioteca::de_fabrica(),
            Some(Ok(b)) => b,
            Some(Err(e)) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "{e}. Se cargaron las herramientas de fábrica (el archivo no se toca hasta guardar).");
                self.mensaje("Biblioteca de herramientas", t.como_str(), true);
                Biblioteca::de_fabrica()
            }
        };
        self.diseno.fijar_herramientas(&self.biblioteca);
        self.sucio = true;
    }

    /// Escribe la biblioteca en su archivo.
    pub fn guardar_herramientas(&mut self) -> bool {
        let ruta = match Ruta::de(self.config.ruta_herramientas.como_bytes()) {
            Ok(r) if !r.como_bytes().is_empty() => r,
            _ => {
                self.mensaje("Biblioteca de herramientas", "No hay archivo de herramientas: indicá \"herramientas = ruta\" en cam.conf.", true);
                return false;
            }
        };
        let mut buf = [0u8; 64 * 1024];
        let mut n = 0;
        self.biblioteca.escribir(|l| {
            let k = l.len().min(buf.len() - n);
            buf[n..n + k].copy_from_slice(&l[..k]);
            n += k;
        });
        match k::guardar_seguro(ruta.con_cero(), &buf[..n], 0o644) {
            Ok(()) => true,
            Err(e) => {
                self.error_archivo("guardar", ruta.como_bytes(), e);
                false
            }
        }
    }

    /// Envía el programa a la CNC por TCP (configuración `red.ip` / `red.puerto`).
    pub fn enviar_por_red(&mut self) -> bool {
        let Some(ip) = self.config.red_ip else {
            self.mensaje("Red sin configurar", "Indicá la dirección de la CNC en cam.conf (red.ip y red.puerto).", true);
            return false;
        };
        let puerto = self.config.red_puerto;
        let resultado = k::tcp_conectar(ip, puerto, 3000).and_then(|fd| {
            let r = k::escribir_todo(fd, self.editor.texto()).and_then(|_| k::cerrar_envio(fd));
            let _ = k::close(fd);
            r
        });
        let mut t: TextoFijo<240> = TextoFijo::vacio();
        match resultado {
            Ok(()) => {
                let _ = write!(t, "Se enviaron {} bytes a {}.{}.{}.{}:{}.", self.editor.texto().len(), ip[0], ip[1], ip[2], ip[3], puerto);
                self.mensaje("Enviado", t.como_str(), false);
                true
            }
            Err(e) => {
                let _ = write!(t, "No se pudo enviar a {}.{}.{}.{}:{}: {}.", ip[0], ip[1], ip[2], ip[3], puerto, texto_errno(e));
                self.mensaje("Error de red", t.como_str(), true);
                false
            }
        }
    }

    /// El texto cambió (carga o edición): reinterpretar y reiniciar la simulación.
    /// El programa ya no es el del proceso: ni su bloque ni su pieza.
    fn olvidar_bloque(&mut self) {
        self.bloque_del_proceso = false;
        self.vista.material = None;
        self.fijar_sujecion(&[]);
        self.fijar_ejes_programa(None);
    }

    /// Lo que agarra el bloque (las mordazas o las bridas), para la vista y el simulador.
    pub(crate) fn fijar_sujecion(&mut self, piezas: &[motor::q64::Caja3]) {
        self.vista.sujecion = core::array::from_fn(|i| piezas.get(i).copied());
        self.sim.fijar_sujecion(piezas);
    }

    /// La vuelta de ejes del programa, para la vista, el simulador y el informe.
    fn fijar_ejes_programa(&mut self, ejes: Option<cam_biblioteca::gcode::Ejes>) {
        self.ejes_programa = ejes;
        self.vista.fijar_ejes(ejes);
        self.sim.fijar_ejes(ejes);
    }

    /// El proceso de la cara como lo hace la máquina del grupo ([`Proceso::segun_maquina`]):
    /// de costado si llega con el cabezal o con una mecha horizontal, en la cara si la pone
    /// arriba la mesa. Si la mecha horizontal no sirve (la cara tiene otros maquinados), lo dice.
    fn proceso_segun_maquina(&mut self, proceso: &Proceso) -> Proceso {
        use cam_biblioteca::maquina::Alcance;
        let cara = proceso.setup.cara;
        let ficha = self.ficha_maquina();
        let alcance = ficha.as_ref().and_then(|m| m.alcanza(cara.ejes()[2]));
        let mut p = proceso.segun_maquina(alcance);
        p.almacen = almacen_de(ficha.as_ref());
        if let (true, Some(Alcance::Puesto(t)), cam_biblioteca::proceso::Llegada::DadaVuelta) = (cara.es_canto(), alcance, p.setup.llegada) {
            let mut aviso: TextoFijo<200> = TextoFijo::vacio();
            let _ = write!(aviso, "La mecha horizontal T{t} solo perfora y la cara {} tiene otros maquinados: va dando vuelta la pieza.", cara.nombre());
            self.diseno.avisar_publico(aviso.como_str());
        }
        p
    }

    /// La pieza exacta del diseño, para marcar los cortes que le entran.
    fn fijar_pieza_simulada(&mut self, proceso: &Proceso) {
        use cam_biblioteca::proceso::TipoOperacion;
        // Lo grabado, lo tallado en V y lo perforado entra en la pieza a propósito: ahí no se
        // compara.
        let a_proposito = proceso.operaciones.iter().any(|o| o.activa && matches!(o.tipo, TipoOperacion::Grabado | TipoOperacion::Perforado | TipoOperacion::TalladoV));
        if a_proposito || !self.dxf_del_diseno || self.dxf_bloque.is_none() || self.dxf_bloque != self.diseno.esquinas_bloque() {
            return;
        }
        let cara = proceso.setup.cara;
        let Some((lo, hi)) = self.diseno.caja_maquina(cara) else { return };
        let e = Diseno::ejes_cara(cara);
        let d = proceso.desplazamiento();
        let (dx, dy) = (d.x, d.y);
        let sim = &mut self.sim;
        // Dentro del relieve, la pieza llega a su superficie (fondo + altura): la más baja de las
        // celdas vecinas, porque la tabla va de a celdas y el simulador tiene las suyas.
        let relieve = self.relieve_armado.filter(|_| cara == self.diseno.cara_mecanizado() || self.diseno.bloque().is_none());
        let alturas = &*self.relieve.alturas;
        let superficie = |x: Q64, y: Q64| -> Option<Q64> {
            let (r, fondo) = relieve?;
            let (i, j) = r.celda_de(P64::new(x - dx, y - dy))?;
            let mut h = Q64::MAX;
            for jj in j.saturating_sub(1)..=(j + 1).min(r.ny - 1) {
                for ii in i.saturating_sub(1)..=(i + 1).min(r.nx - 1) {
                    let v = alturas[jj * r.nx + ii];
                    if v < relieve::LIMITE_RELIEVE {
                        h = h.min(v);
                    }
                }
            }
            (h < Q64::MAX).then(|| (fondo + h).min(Q64::CERO))
        };
        self.diseno.con_solido(|sol| {
            sim.fijar_pieza(|x, y| {
                let (u, v) = (x - dx + lo[0], y - dy + lo[1]);
                let o = [u * e[0][0] + v * e[1][0], u * e[0][1] + v * e[1][1], u * e[0][2] + v * e[1][2]];
                let solida = sol.altura_recta(o, e[2]).map(|t| t - hi[2]);
                match (solida, superficie(x, y)) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, _) => a,
                }
            });
        });
    }

    /// Corre el programa entero sobre el material, desde el bloque entero (así no queda nada de
    /// una herramienta o un porta de antes), y deja a la vista lo que quedó sin cortar.
    fn verificar(&mut self) {
        // Un programa de torno se verifica con la barra simulada.
        if self.torno_trabajo.is_some() && torno::es_de_torno(self.editor.texto()) {
            let (bien, t) = self.verificar_torno();
            self.mensaje(if bien { "Verificar el torno" } else { "Verificar el torno, con avisos" }, t.como_str(), !bien);
            return;
        }
        self.ver_material = true;
        self.reproduccion.pausar();
        let total = self.vista.duracion_ms();
        self.reproduccion.fijar_tiempo(total);
        self.sim.reiniciar();
        self.sim.llevar_a(self.editor.texto(), self.config.simulacion, &self.biblioteca, total, total);
        self.sim.mostrar_sobrante(true);
        self.verificacion = self.sim.tiene_bloque().then(|| {
            let c = self.sim.choques();
            informe::Verificacion { rapidos: c.rapidos, mordidas: c.mordidas, porta: c.porta, sujecion: c.sujecion, primera_linea: c.primera_linea, sobrante: self.sim.sobrante() }
        });
    }

    /// El informe de la simulación: verifica el programa entero y arma la hoja de setup.
    fn abrir_informe(&mut self) {
        if self.editor.texto().iter().all(|b| b.is_ascii_whitespace()) {
            self.mensaje("Informe", "No hay programa: generá o abrí uno.", true);
            return;
        }
        self.verificar();
        let nombre = if self.tiene_archivo { nombre_de(self.archivo.como_bytes()) } else { "" };
        informe::escribir_hoja(&mut self.hoja, nombre, self.editor.texto(), self.config.simulacion, &self.radios, self.ejes_programa, &self.biblioteca, self.verificacion.as_ref());
        self.ventana_informe.abrir(&self.hoja);
        self.modal = Modal::Informe;
    }

    /// Escribe la hoja de setup en `ruta`.
    fn guardar_hoja_en(&mut self, ruta: &[u8]) {
        let Ok(r) = Ruta::de(ruta) else { return };
        match k::guardar_seguro(r.con_cero(), self.hoja.texto(), 0o644) {
            Ok(()) => {
                let mut t: TextoFijo<240> = TextoFijo::vacio();
                let _ = write!(t, "Hoja de setup guardada en {}.", core::str::from_utf8(r.como_bytes()).unwrap_or("?"));
                self.mensaje("Hoja de setup", t.como_str(), false);
            }
            Err(e) => self.error_archivo("guardar", ruta, e),
        }
    }

    fn programa_cambiado(&mut self, encuadrar: bool) {
        let (_, area_vista) = self.areas();
        // Un programa de torno se lee con la X en diámetro; la barra no es un bloque.
        let es_torno = torno::es_de_torno(self.editor.texto());
        self.vista.fijar_torno(es_torno);
        self.vista.cargar(self.editor.texto(), self.editor.version(), area_vista, encuadrar);
        self.version_cargada = self.editor.version();
        // El material: el del proceso o, si no hay, el que se supone del recorrido.
        if es_torno {
            self.sim.fijar_bloque(None, true);
        } else if self.bloque_del_proceso {
            self.sim.reiniciar();
        } else {
            let supuesto = self.vista.resumen().map(|r| r.caja_corte).filter(|c| !c.es_vacia() && c.min.z < Q64::CERO).map(|c| {
                let margen = Q64::de_entero(5);
                motor::q64::Caja3::new(P3::new(c.min.x - margen, c.min.y - margen, c.min.z), P3::new(c.max.x + margen, c.max.y + margen, Q64::CERO))
            });
            self.sim.fijar_bloque(supuesto, true);
        }
        self.reproduccion.pausar();
        self.reproduccion.fijar_total(self.vista.duracion_ms());
        self.reproduccion.fijar_tiempo(0);
        self.editor.resaltar_linea(None);
        // Otro programa: la verificación de antes ya no vale.
        self.verificacion = None;
        self.sim.mostrar_sobrante(false);
        self.sucio = true;
    }

    // ── Diálogos ─────────────────────────────────────────────────────

    fn abrir_dialogo(&mut self, p: Proposito) {
        let (modo, titulo, ext) = match p {
            Proposito::Abrir => (ModoDialogo::Abrir, "Abrir programa", EXT_GCODE),
            Proposito::GuardarComo => (ModoDialogo::Guardar, "Guardar programa como", EXT_GCODE),
            Proposito::ImportarDxf => (ModoDialogo::Abrir, "Importar dibujo DXF", EXT_DXF),
            Proposito::ExportarUsb => (ModoDialogo::Guardar, "Exportar a USB", EXT_GCODE),
            Proposito::AbrirDiseno => (ModoDialogo::Abrir, "Abrir diseño o DXF", EXT_DISENO),
            Proposito::GuardarDisenoComo => (ModoDialogo::Guardar, "Guardar diseño como", EXT_CROQUIS),
            Proposito::ExportarDxf => (ModoDialogo::Guardar, "Exportar diseño a DXF", EXT_DXF),
            Proposito::InsertarComponente => (ModoDialogo::Abrir, "Insertar componente (pieza)", EXT_CROQUIS),
            Proposito::AbrirEnsamble => (ModoDialogo::Abrir, "Abrir ensamblaje", EXT_ENSAMBLE),
            Proposito::GuardarEnsambleComo => (ModoDialogo::Guardar, "Guardar ensamblaje como", EXT_ENSAMBLE),
            Proposito::GuardarHoja => (ModoDialogo::Guardar, "Guardar la hoja de setup", EXT_HOJA),
            Proposito::ImagenRelieve => (ModoDialogo::Abrir, "Imagen del relieve (PNG; lo claro, alto)", EXT_PNG),
            Proposito::ContornosImagen => (ModoDialogo::Abrir, "Imagen para sacar sus contornos (PNG)", EXT_PNG),
        };
        self.dialogo.modo = modo;
        self.dialogo.titulo = titulo;
        self.dialogo.extensiones = ext;
        let es_diseno = matches!(p, Proposito::ImagenRelieve | Proposito::ContornosImagen | Proposito::AbrirDiseno | Proposito::GuardarDisenoComo | Proposito::ExportarDxf | Proposito::InsertarComponente | Proposito::AbrirEnsamble | Proposito::GuardarEnsambleComo);
        let inicio: Ruta = match p {
            Proposito::ExportarUsb => Ruta::de(self.config.usb.como_bytes()).unwrap_or(Ruta::vacia()),
            _ if es_diseno && !self.archivo_diseno.como_bytes().is_empty() => Ruta::de(carpeta_de(self.archivo_diseno.como_bytes())).unwrap_or(Ruta::vacia()),
            _ if self.tiene_archivo => Ruta::de(carpeta_de(self.archivo.como_bytes())).unwrap_or(Ruta::vacia()),
            _ => Ruta::de(self.config.carpeta.como_bytes()).unwrap_or(Ruta::vacia()),
        };
        // Si la carpeta no existe: la personal y, si no, la raíz.
        if self.dialogo.abrir_en(inicio.como_bytes()).is_err() {
            let home = Ruta::de(self.config.inicio.como_bytes()).unwrap_or(Ruta::vacia());
            if home.como_bytes().is_empty() || self.dialogo.abrir_en(home.como_bytes()).is_err() {
                let _ = self.dialogo.abrir_en(b"/");
            }
        }
        let mut copia: TextoFijo<255> = match p {
            Proposito::Abrir | Proposito::ImportarDxf | Proposito::AbrirDiseno | Proposito::InsertarComponente | Proposito::AbrirEnsamble | Proposito::ImagenRelieve | Proposito::ContornosImagen => TextoFijo::vacio(),
            Proposito::GuardarEnsambleComo => TextoFijo::de(if self.tiene_archivo_ensamble { nombre_de(self.archivo_ensamble.como_bytes()) } else { "conjunto.ensamble" }),
            Proposito::GuardarHoja => {
                // «pieza.nc» → «pieza.hoja.txt».
                let base = if self.tiene_archivo { nombre_de(self.archivo.como_bytes()) } else { "pieza.nc" };
                let mut t = TextoFijo::de(base.rsplit_once('.').map_or(base, |(b, _)| b));
                t.agregar(".hoja.txt");
                t
            }
            Proposito::GuardarDisenoComo | Proposito::ExportarDxf => {
                let base = if self.archivo_diseno.como_bytes().is_empty() { "pieza.croquis" } else { nombre_de(self.archivo_diseno.como_bytes()) };
                let base = base.strip_suffix(".croquis").unwrap_or(base);
                let mut t = TextoFijo::de(base);
                t.agregar(if p == Proposito::ExportarDxf { ".dxf" } else { ".croquis" });
                t
            }
            _ if self.tiene_archivo => TextoFijo::de(nombre_de(self.archivo.como_bytes())),
            _ => TextoFijo::de("pieza.nc"),
        };
        if copia.como_str() == ".croquis" || copia.como_str() == ".dxf" {
            copia = TextoFijo::de("pieza.croquis");
        }
        self.dialogo.fijar_nombre(copia.como_str());
        let lugar = self.area_dialogo();
        if !self.vista_archivos.abrir(lugar) {
            self.mensaje("Archivos", "El diálogo de archivos no entra en la pantalla: no se abrió.", true);
            return;
        }
        self.modal = Modal::Dialogo(p);
        self.sucio = true;
    }

    fn respuesta_dialogo(&mut self, p: Proposito, r: RespuestaDialogo) {
        self.modal = Modal::Ninguno;
        if r == RespuestaDialogo::Cancelar {
            return;
        }
        let ruta = match Ruta::de(self.dialogo.ruta_elegida()) {
            Ok(r) => r,
            Err(_) => return,
        };
        match p {
            Proposito::Abrir => {
                self.abrir_archivo(ruta.como_bytes());
            }
            Proposito::ImportarDxf => {
                self.importar_dxf(ruta.como_bytes());
            }
            Proposito::ImagenRelieve => {
                self.poner_imagen_relieve(ruta.como_bytes());
            }
            Proposito::ContornosImagen => {
                self.contornos_de_imagen(ruta.como_bytes());
            }
            Proposito::AbrirDiseno => {
                self.abrir_diseno(ruta.como_bytes());
            }
            Proposito::InsertarComponente => {
                self.insertar_componente(ruta.como_bytes());
            }
            Proposito::AbrirEnsamble => {
                self.abrir_ensamble(ruta.como_bytes());
            }
            Proposito::GuardarComo | Proposito::ExportarUsb | Proposito::GuardarDisenoComo | Proposito::ExportarDxf | Proposito::GuardarEnsambleComo | Proposito::GuardarHoja => {
                if self.dialogo.elegida_existe() {
                    let mut t: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(t, "\"{}\" ya existe. ¿Querés reemplazarlo?", nombre_de(ruta.como_bytes()));
                    self.preguntar(Pendiente::Sobrescribir(p), avisos::REEMPLAZAR, t.como_str());
                } else {
                    self.guardar_segun(p, ruta.como_bytes());
                }
            }
        }
    }

    fn guardar_segun(&mut self, p: Proposito, ruta: &[u8]) {
        match p {
            Proposito::GuardarDisenoComo => {
                self.guardar_diseno_en(ruta, false);
            }
            Proposito::ExportarDxf => {
                self.guardar_diseno_en(ruta, true);
            }
            Proposito::GuardarEnsambleComo => {
                self.guardar_ensamble_en(ruta);
            }
            Proposito::GuardarHoja => self.guardar_hoja_en(ruta),
            _ => {
                self.guardar_en(ruta, p == Proposito::GuardarComo);
            }
        }
    }

    /// Con cambios sin guardar, primero pregunta.
    fn con_cambios(&mut self, accion: Pendiente) {
        // Regenerar sobre el G-code recién generado (sin tocar) no pierde nada.
        let generado_intacto = matches!(accion, Pendiente::Generar | Pendiente::GenerarCubos) && self.editor.version() == self.version_generada;
        let programa = self.editor.modificado() && !generado_intacto;
        let diseno = self.diseno.modificado;
        let ensamble = self.ensamble.modificado;
        let (hay, texto) = match accion {
            Pendiente::NuevoEnsamble | Pendiente::AbrirEnsamble => (ensamble, "El ensamblaje tiene cambios sin guardar. ¿Descartarlos?"),
            Pendiente::Salir if ensamble && (programa || diseno) => (true, "El ensamblaje y otros documentos tienen cambios sin guardar. ¿Descartarlos?"),
            Pendiente::Salir if ensamble => (true, "El ensamblaje tiene cambios sin guardar. ¿Descartarlos?"),
            Pendiente::NuevoDiseno | Pendiente::AbrirDiseno => (diseno, "El diseño tiene cambios sin guardar. ¿Descartarlos?"),
            Pendiente::Salir if programa && diseno => (true, "El programa y el diseño tienen cambios sin guardar. ¿Descartarlos?"),
            Pendiente::Salir if diseno => (true, "El diseño tiene cambios sin guardar. ¿Descartarlos?"),
            Pendiente::Generar | Pendiente::GenerarCubos => (programa, "Generar reemplaza el programa del editor, que tiene cambios sin guardar. ¿Descartarlos?"),
            _ => (programa, "El programa tiene cambios sin guardar. ¿Descartarlos?"),
        };
        if hay {
            self.preguntar(accion, avisos::DESCARTAR, texto);
        } else {
            self.hacer(accion);
        }
    }

    fn hacer(&mut self, accion: Pendiente) {
        match accion {
            Pendiente::Nuevo => self.nuevo(),
            Pendiente::Abrir => self.abrir_dialogo(Proposito::Abrir),
            Pendiente::Generar => {
                self.generar_programa();
            }
            Pendiente::GenerarCubos => {
                self.generar_por_capas();
            }
            Pendiente::NuevoDiseno => self.nuevo_diseno(),
            Pendiente::NuevoEnsamble => {
                self.ensamble.vaciar();
                self.tiene_archivo_ensamble = false;
                self.archivo_ensamble = Ruta::vacia();
            }
            Pendiente::AbrirEnsamble => self.abrir_dialogo(Proposito::AbrirEnsamble),
            Pendiente::AbrirDiseno => self.abrir_dialogo(Proposito::AbrirDiseno),
            Pendiente::Salir => self.saliendo = true,
            Pendiente::Sobrescribir(p) => {
                let r = Ruta::de(self.dialogo.ruta_elegida()).unwrap_or(Ruta::vacia());
                self.guardar_segun(p, r.como_bytes());
            }
        }
    }

    // ── Acciones ─────────────────────────────────────────────────────

    pub fn ejecutar(&mut self, accion: u16) {
        self.ejecutar_sin_sincronizar(accion);
        self.sincronizar_areas();
    }

    /// El diseño se entera enseguida de su área: la franja de los paneles
    /// aparece al entrar a un sketch y desaparece al salir.
    fn sincronizar_areas(&mut self) {
        self.diseno.fijar_area(self.area_diseno());
    }

    fn ejecutar_sin_sincronizar(&mut self, accion: u16) {
        self.sucio = true;
        let (_, area_vista) = self.areas();
        let diseno = self.modo == Modo::Diseno;
        match accion {
            // En el ensamblaje los comandos de archivo son del ensamblaje.
            id::NUEVO if self.modo == Modo::Ensamble => self.con_cambios(Pendiente::NuevoEnsamble),
            id::ABRIR if self.modo == Modo::Ensamble => self.con_cambios(Pendiente::AbrirEnsamble),
            id::GUARDAR if self.modo == Modo::Ensamble => self.ejecutar(id::GUARDAR_ENSAMBLE),
            id::GUARDAR_COMO if self.modo == Modo::Ensamble => self.abrir_dialogo(Proposito::GuardarEnsambleComo),
            id::DESHACER | id::REHACER if self.modo == Modo::Ensamble => self.ensamble.avisar("El ensamblaje todavía no tiene deshacer."),
            // Editan el programa: nunca a escondidas desde otra pestaña.
            id::CORTAR | id::COPIAR | id::PEGAR if self.modo != Modo::Programa => {}
            id::NUEVO | id::NUEVO_DISENO if diseno || accion == id::NUEVO_DISENO => self.con_cambios(Pendiente::NuevoDiseno),
            id::ABRIR | id::ABRIR_DISENO if diseno || accion == id::ABRIR_DISENO => self.con_cambios(Pendiente::AbrirDiseno),
            id::GUARDAR | id::GUARDAR_DISENO if diseno || accion == id::GUARDAR_DISENO => {
                self.guardar_diseno();
            }
            id::GUARDAR_COMO | id::GUARDAR_DISENO_COMO if diseno || accion == id::GUARDAR_DISENO_COMO => self.abrir_dialogo(Proposito::GuardarDisenoComo),
            id::EXPORTAR_DXF => self.abrir_dialogo(Proposito::ExportarDxf),
            id::MECANIZAR => {
                // Prepara el gestor (elige Fresadora si no hay máquina) y lo
                // muestra; el proceso queda con todas sus operaciones.
                if self.diseno.bloque().is_some() {
                    self.fijar_modo(Modo::Diseno);
                    if self.preparar_gestor(false) {
                        if let Some(g) = self.gestor.as_ref() {
                            self.proceso = g.a_proceso(self.proceso.material);
                        }
                        self.diseno.hay_gestor = true;
                        self.diseno.ver_gestor(true);
                    }
                } else {
                    self.mecanizar_diseno();
                }
            }
            id::MODO_DISENO => self.fijar_modo(Modo::Diseno),
            id::IMAGEN_RELIEVE => {
                if diseno && self.diseno.puede_poner_imagen() {
                    self.abrir_dialogo(Proposito::ImagenRelieve);
                }
            }
            id::CONTORNOS_IMAGEN => {
                if diseno && self.diseno.puede_poner_imagen() {
                    self.abrir_dialogo(Proposito::ContornosImagen);
                }
            }
            id::VISTA_3D => {
                if diseno {
                    self.diseno.alternar_3d();
                } else {
                    self.fijar_modo(Modo::Diseno);
                    self.diseno.fijar_3d(true);
                }
            }
            id::ESTILO_SOLIDO | id::ESTILO_TRANSPARENTE | id::ESTILO_ALAMBRE => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.fijar_estilo(match accion {
                    id::ESTILO_SOLIDO => render3d::EstiloVista::Solido,
                    id::ESTILO_TRANSPARENTE => render3d::EstiloVista::Transparente,
                    _ => render3d::EstiloVista::Alambre,
                });
            }
            id::COLOR_CUERPO => {
                self.diseno.cambiar_color_elegidos();
            }
            id::OCULTAR_CUERPO | id::MOSTRAR_CUERPOS => {
                self.diseno.ocultar_elegidos(accion == id::OCULTAR_CUERPO);
            }
            id::REDONDEO | id::CHAFLAN_3D => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.abrir_bisel(accion == id::CHAFLAN_3D);
            }
            id::COMBINAR => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.abrir_combinar();
            }
            id::DIVIDIR => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.abrir_dividir();
            }
            id::CROQUIS_EN_CARA => {
                self.fijar_modo(Modo::Diseno);
                // Con una cara elegida entra; si no, espera el clic.
                self.diseno.nuevo_sketch();
            }
            id::EDITAR_CROQUIS => {
                self.diseno.editar_croquis_elegido();
            }
            id::EXTRUIR => self.comando(Comando::Diseno(diseno::Accion::Extruir)),
            id::CORTAR_EXTRUSION => self.comando(Comando::Diseno(diseno::Accion::CortarExtrusion)),
            id::EDITAR_EXTRUSION => {
                self.diseno.editar_extrusion_elegida();
            }
            id::ACEPTAR_COMANDO => self.diseno.aceptar_comando(),
            id::CANCELAR_COMANDO => self.diseno.terminar(),
            id::EDITAR_ELEGIDO => {
                self.diseno.editar_elegido();
            }
            id::SELECCIONAR_TODO if diseno => self.diseno.seleccionar_todo(),
            id::PROPIEDADES_FISICAS => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.abrir_propiedades_fisicas();
            }
            id::VER_CROQUIS => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.fijar_3d(false);
            }
            id::NUEVO_SKETCH => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.nuevo_sketch();
            }
            id::MATERIAL => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.abrir_material();
            }
            id::MENU_LINEA => self.abrir_caja_linea(),
            id::MENU_MAQUINA => self.abrir_caja_maquina(),
            id::TERMINAR_SKETCH => {
                if self.diseno.en_sketch() {
                    self.diseno.terminar_sketch();
                }
            }
            id::BORRAR_SKETCH => self.diseno.borrar_sketch_actual(),
            id::PLANO_SUPERIOR | id::PLANO_FRONTAL | id::PLANO_LATERAL => {
                self.fijar_modo(Modo::Diseno);
                let pl = match accion {
                    id::PLANO_SUPERIOR => diseno::Plano::Superior,
                    id::PLANO_FRONTAL => diseno::Plano::Frontal,
                    _ => diseno::Plano::Lateral,
                };
                self.diseno.fijar_plano(pl);
                self.diseno.fijar_3d(false);
            }
            id::ISOMETRICA if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.isometrica()),
            id::SUPERIOR if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.superior()),
            id::FRONTAL if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.frontal()),
            id::LATERAL if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.lateral()),
            id::VISTA_ATRAS if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.atras()),
            id::VISTA_ABAJO if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.abajo()),
            id::VISTA_IZQUIERDA if self.modo == Modo::Ensamble => self.ensamble.orientar(|c| c.izquierda()),
            id::ENCUADRAR if self.modo == Modo::Ensamble => self.ensamble.encuadrar(),
            id::MODO_ENSAMBLE => self.fijar_modo(Modo::Ensamble),
            id::INSERTAR_COMPONENTE => {
                self.fijar_modo(Modo::Ensamble);
                if self.pieza_aux.is_some() {
                    self.abrir_dialogo(Proposito::InsertarComponente);
                } else {
                    self.mensaje("Insertar componente", "No hay memoria para leer piezas.", true);
                }
            }
            id::INSERTAR_PIEZA_ACTUAL => {
                self.insertar_pieza_actual();
            }
            id::ABRIR_ENSAMBLE => self.con_cambios(Pendiente::AbrirEnsamble),
            id::GUARDAR_ENSAMBLE => {
                if self.tiene_archivo_ensamble {
                    let r = self.archivo_ensamble.clone();
                    self.guardar_ensamble_en(r.como_bytes());
                } else {
                    self.abrir_dialogo(Proposito::GuardarEnsambleComo);
                }
            }
            id::PROPIEDADES_ENSAMBLE => self.mostrar_propiedades_ensamble(),
            id::ISOMETRICA | id::SUPERIOR | id::FRONTAL | id::LATERAL | id::VISTA_ATRAS | id::VISTA_ABAJO | id::VISTA_IZQUIERDA if diseno => {
                let (nombre, orientar) = vista_estandar(accion);
                self.diseno.ver_3d(nombre, orientar);
            }
            id::VISTA_ANTERIOR if diseno => {
                self.diseno.vista_anterior();
            }
            id::ZOOM_VENTANA if diseno => self.diseno.empezar_zoom_ventana(),
            id::ACERCAR | id::ALEJAR if diseno => self.diseno.zoom_centro(if accion == id::ACERCAR { 1 } else { -1 }),
            id::EJES => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.alternar_ejes();
            }
            id::GNOMONES => {
                self.fijar_modo(Modo::Diseno);
                self.diseno.alternar_gnomones();
            }
            id::ALEJAR_50 | id::ALEJAR_80 if diseno => self.diseno.alejar(if accion == id::ALEJAR_50 { Q64::de_fraccion(1, 2) } else { Q64::de_fraccion(4, 5) }),
            id::BORRAR if diseno => {
                self.diseno.borrar_elegido();
            }
            id::MAQUINA_1 | id::MAQUINA_2 | id::MAQUINA_3 | id::MAQUINA_4 => {
                let n = [id::MAQUINA_1, id::MAQUINA_2, id::MAQUINA_3, id::MAQUINA_4].iter().position(|&x| x == accion).unwrap_or(0);
                self.elegir_maquina_del_taller(n);
            }
            id::GESTOR_TRAYECTORIAS => {
                self.fijar_modo(Modo::Diseno);
                if self.gestor.is_none() {
                    self.mensaje("Gestor de trayectorias", "Primero elegí la máquina: pestaña Máquina → Fresadora (o Router).", false);
                } else {
                    let ver = !self.diseno.mostrando_trayectorias();
                    self.diseno.ver_gestor(ver);
                }
            }
            id::ALTERNAR_TRAYECTORIAS => self.accion_trayectorias(trayectorias::AccionTray::AlternarVisibles),
            id::POST => self.accion_trayectorias(trayectorias::AccionTray::Post),
            id::PLANEADO => {
                let biblioteca = &self.biblioteca;
                match self.gestor.as_mut() {
                    None => self.mensaje("Planeado", "Primero elegí la máquina: pestaña Máquina → Fresadora (o Router).", false),
                    Some(g) => match g.agregar_planeado(&biblioteca) {
                        Ok(i) => {
                            self.panel_tray.elegidas = 1 << i;
                            self.diseno.modificado = true;
                            self.fijar_modo(Modo::Diseno);
                            self.diseno.ver_gestor(true);
                        }
                        Err(e) => {
                            let mut t: TextoFijo<160> = TextoFijo::vacio();
                            let _ = write!(t, "No entra otra operación: {e}.");
                            self.mensaje("Planeado", t.como_str(), true);
                        }
                    },
                }
            }
            id::ALTERNAR_SOMBREADO | id::ALTERNAR_TRANSLUCIDEZ => {
                self.fijar_modo(Modo::Diseno);
                if accion == id::ALTERNAR_SOMBREADO {
                    self.diseno.alternar_sombreado();
                } else {
                    self.diseno.alternar_translucidez();
                }
            }
            id::MODO_PROGRAMA => self.fijar_modo(Modo::Programa),
            id::DESHACER if diseno => {
                self.diseno.deshacer();
            }
            id::REHACER if diseno => {
                self.diseno.rehacer();
            }
            id::ENCUADRAR if diseno => self.diseno.encuadrar_vista(),
            id::NUEVO => self.con_cambios(Pendiente::Nuevo),
            id::ABRIR => self.con_cambios(Pendiente::Abrir),
            id::GUARDAR => {
                self.guardar();
            }
            id::GUARDAR_COMO => self.abrir_dialogo(Proposito::GuardarComo),
            // Importar no toca el editor; lo que lo reemplaza es Generar, que pregunta.
            id::IMPORTAR_DXF => self.abrir_dialogo(Proposito::ImportarDxf),
            id::EXPORTAR_USB => self.abrir_dialogo(Proposito::ExportarUsb),
            id::ENVIAR_RED => {
                self.enviar_por_red();
            }
            id::SALIR => self.con_cambios(Pendiente::Salir),
            id::DESHACER => {
                self.editor.deshacer();
            }
            id::REHACER => {
                self.editor.rehacer();
            }
            id::CORTAR => {
                self.editor.cortar();
            }
            id::COPIAR => {
                self.editor.copiar();
            }
            id::PEGAR => {
                self.editor.pegar();
            }
            id::SELECCIONAR_TODO => self.editor.seleccionar_todo(),
            id::ISOMETRICA | id::SUPERIOR | id::FRONTAL | id::LATERAL | id::VISTA_ATRAS | id::VISTA_ABAJO | id::VISTA_IZQUIERDA => {
                self.camara_previa = Some(self.vista.camara);
                (vista_estandar(accion).1)(&mut self.vista.camara);
                self.vista.encuadrar(area_vista);
            }
            id::VISTA_ANTERIOR => {
                if let Some(c) = self.camara_previa.replace(self.vista.camara) {
                    self.vista.camara = c;
                    self.vista.invalidar();
                }
            }
            id::ALEJAR_50 | id::ALEJAR_80 => {
                let f = if accion == id::ALEJAR_50 { Q64::de_fraccion(1, 2) } else { Q64::de_fraccion(4, 5) };
                self.vista.camara.escala = (self.vista.camara.escala * f).clamp(Q64::de_fraccion(1, 10_000), Q64::de_entero(100_000));
                self.vista.invalidar();
            }
            id::ENCUADRAR => self.vista.encuadrar(area_vista),
            id::ZOOM_VENTANA if self.modo == Modo::Programa => self.vista.empezar_zoom_ventana(),
            id::ACERCAR | id::ALEJAR => {
                self.vista.camara.zoom(if accion == id::ACERCAR { 1 } else { -1 }, area_vista.centro(), area_vista);
                self.vista.invalidar();
            }
            id::TEMA => {
                self.usar_claro = !self.usar_claro;
                self.vista.invalidar();
            }
            id::REPRODUCIR | id::PASO | id::DETENER | id::AL_INICIO | id::VER_MATERIAL | id::VERIFICAR | id::INFORME if diseno => {
                self.fijar_modo(Modo::Programa);
                self.ejecutar(accion);
            }
            id::REPRODUCIR => {
                if self.reproduccion.reproduciendo() {
                    self.reproduccion.pausar();
                } else {
                    self.reproduccion.reproducir();
                }
            }
            id::DETENER => {
                self.reproduccion.pausar();
                self.reproduccion.fijar_tiempo(0);
                self.editor.resaltar_linea(None);
            }
            id::PASO => self.paso(),
            id::VER_MATERIAL => self.ver_material = !self.ver_material,
            id::VERIFICAR => self.verificar(),
            id::INFORME => self.abrir_informe(),
            id::AL_INICIO => self.reproduccion.fijar_tiempo(0),
            id::ACERCA => self.pantalla = Pantalla::Inicio { hasta_ns: 0 },
            // Con un trabajo y su gestor, el proceso son las propiedades del grupo
            // (la ventana Proceso queda para un DXF importado).
            // Con un programa de torno a la vista, el proceso es el trabajo de torno.
            id::PROCESO if self.torno_trabajo.is_some() && (torno::es_de_torno(self.editor.texto()) || self.editor.texto().is_empty()) => self.abrir_trabajo_torno(),
            id::PROCESO if self.gestor.is_some() && (self.dxf_del_diseno || !self.dxf_cargado) => self.abrir_propiedades_grupo(2),
            id::PROCESO => self.abrir_proceso(),
            id::GENERAR => self.con_cambios(Pendiente::Generar),
            id::GENERAR_CUBOS => self.pedir_generar_por_capas(),
            id::CAPAS => self.abrir_capas(),
            id::CUBO => self.abrir_cubo(),
            id::HERRAMIENTAS => {
                self.ventana_herramientas.abrir(&self.biblioteca);
                self.modal = Modal::Herramientas;
            }
            _ => {}
        }
    }

    /// Botón de la cinta.
    fn comando(&mut self, cmd: Comando) {
        self.sucio = true;
        match cmd {
            Comando::App(a) => self.ejecutar(a),
            Comando::Diseno(a) => {
                // Los comandos de croquis se usan sobre el dibujo 2D (con material, él pide la cara).
                self.fijar_modo(Modo::Diseno);
                if self.diseno.bloque().is_none() {
                    self.diseno.fijar_3d(false);
                }
                self.diseno.accion(a);
            }
            Comando::QuitarRestriccion(r) => {
                self.diseno.quitar_restriccion(r);
            }
        }
    }

    /// Abre el menú del botón derecho en `p` (si ahí hay algo que ofrecer). Si sus órdenes
    /// no entran en la pantalla, lo avisa.
    fn abrir_contextual(&mut self, p: Point2D) -> bool {
        use contextual::c;
        let pantalla = Rect::new(0, 0, self.ancho, self.alto);
        let lienzo = self.area_lienzo();
        let (editor, vista) = self.areas();
        let (cond, titulo) = if self.modo == Modo::Diseno {
            if !lienzo.contains(p) {
                return false;
            }
            self.diseno.elegir_con_derecho(p);
            self.diseno.contexto()
        } else if vista.contains(p) {
            (1 << c::EN_VISTA, TextoFijo::de("Vista del programa"))
        } else if editor.contains(p) {
            (1 << c::EN_EDITOR, TextoFijo::de("G-code"))
        } else {
            return false;
        };
        self.sucio = true;
        match self.contextual.llamar(p, pantalla, cond, titulo.como_str()) {
            contextual::Llamado::Abierto => true,
            contextual::Llamado::Nada => false,
            contextual::Llamado::NoEntra => {
                self.mensaje("Menú", "Las órdenes del menú no entran en la pantalla: agrandá la ventana.", true);
                true
            }
        }
    }

    /// La caja del botón «Línea» de la cinta, colgando debajo del botón: la línea y las
    /// especiales (paralela, perpendicular, más cercana).
    fn abrir_caja_linea(&mut self) {
        let pantalla = Rect::new(0, 0, self.ancho, self.alto);
        let p = match self.cinta.rect_comando(Comando::App(id::MENU_LINEA)) {
            Some(r) => Point2D::new(r.x, r.bottom() as i32),
            None => self.raton,
        };
        if self.contextual.llamar(p, pantalla, 1 << contextual::c::CINTA_LINEA, "Línea") == contextual::Llamado::NoEntra {
            self.mensaje("Menú", "Las órdenes del menú no entran en la pantalla: agrandá la ventana.", true);
        }
    }

    /// La caja del botón «Máquina» de la cinta, colgando debajo del botón: las máquinas del
    /// taller, por su nombre.
    fn abrir_caja_maquina(&mut self) {
        let pantalla = Rect::new(0, 0, self.ancho, self.alto);
        let p = match self.cinta.rect_comando(Comando::App(id::MENU_MAQUINA)) {
            Some(r) => Point2D::new(r.x, r.bottom() as i32),
            None => self.raton,
        };
        let mut cond = 1u128 << contextual::c::CINTA_MAQUINA;
        for k in 1..self.maquinas.len().min(4) {
            cond |= 1 << (contextual::c::HAY_MAQUINA_2 + k as u32 - 1);
        }
        if self.contextual.llamar(p, pantalla, cond, "Máquina") == contextual::Llamado::NoEntra {
            self.mensaje("Menú", "Las órdenes del menú no entran en la pantalla: agrandá la ventana.", true);
        }
    }

    /// ¿El botón de la cinta se ve encendido?
    fn comando_activo(&self, cmd: Comando) -> bool {
        let diseno = self.modo == Modo::Diseno;
        match cmd {
            Comando::Diseno(a) => diseno && !self.diseno.vista_3d() && self.diseno.activo(a),
            Comando::App(id::VISTA_3D) => diseno && self.diseno.vista_3d(),
            Comando::App(id::MENU_LINEA) => {
                use crate::diseno::Herramienta as H;
                diseno && !self.diseno.vista_3d() && matches!(self.diseno.herramienta, H::Linea | H::Paralela | H::Perpendicular | H::MasCercana)
            }
            Comando::App(id::REPRODUCIR) => self.reproduccion.reproduciendo(),
            Comando::App(id::VER_MATERIAL) => self.ver_material,
            Comando::App(id::PLANO_SUPERIOR) => diseno && !self.diseno.vista_3d() && self.diseno.hoja() == 0,
            Comando::App(id::PLANO_FRONTAL) => diseno && !self.diseno.vista_3d() && self.diseno.hoja() == 1,
            Comando::App(id::PLANO_LATERAL) => diseno && !self.diseno.vista_3d() && self.diseno.hoja() == 2,
            Comando::App(_) | Comando::QuitarRestriccion(_) => false,
        }
    }

    /// Avanza la simulación hasta el final del movimiento siguiente.
    fn paso(&mut self) {
        self.reproduccion.pausar();
        let ahora = self.reproduccion.tiempo_ms();
        let a_q = |ms: u64| Q64::de_fraccion(ms.min(i64::MAX as u64) as i64, 1000);
        let a_ms = |q: Q64| (q * Q64::de_entero(1000)).redondear().max(0) as u64;
        let Ok(mut r) = Reproductor::nuevo(self.editor.texto(), self.config.simulacion, P3::ORIGEN, Q64::CERO) else { return };
        r.fijar_radios(&self.radios);
        // El movimiento en curso; si ya terminó justo ahora, el siguiente.
        let mut fin = r.estado_en(a_q(ahora)).ok().flatten().and(r.movimiento_actual()).map(|m| a_ms(m.tiempo_fin));
        if fin.is_some_and(|f| f <= ahora) {
            fin = r.estado_en(a_q(ahora + 1)).ok().flatten().and(r.movimiento_actual()).map(|m| a_ms(m.tiempo_fin));
        }
        if let Some(f) = fin {
            self.reproduccion.fijar_tiempo(f.max(1));
        }
    }

    /// Atajos de teclado globales. `true` si se usó la tecla.
    /// Atajos globales del teclado.
    fn atajo(&mut self, k: u32) -> bool {
        // Códigos evdev: 1…7 de la fila de números = 2…8; F1 = 59 … F10 = 68.
        const F1: u32 = 59;
        let t = self.teclado;
        let accion = match (t.ctrl, t.alt, t.mayus, self.teclado.letra(k), k) {
            (true, false, false, Some('n'), _) => id::NUEVO,
            (true, false, false, Some('o'), _) => id::ABRIR,
            (true, false, false, Some('s'), _) => id::GUARDAR,
            (true, false, true, Some('s'), _) => id::GUARDAR_COMO,
            (true, false, _, Some('i'), _) => id::IMPORTAR_DXF,
            (true, false, _, Some('q'), _) => id::SALIR,
            (true, false, _, Some('p'), _) => id::PROCESO,
            (true, false, _, Some('m'), _) => id::MECANIZAR,
            (true, false, false, Some('z'), _) => id::DESHACER,
            (true, false, false, Some('y'), _) => id::REHACER,
            (true, false, false, Some('t'), _) => id::ALTERNAR_TRANSLUCIDEZ,
            // Vistas: Alt+1 arriba, 2 frente, 3 atrás, 4 abajo, 5 derecha, 6 izquierda, 7 iso.
            (false, true, _, _, 2) => id::SUPERIOR,
            (false, true, _, _, 3) => id::FRONTAL,
            (false, true, _, _, 4) => id::VISTA_ATRAS,
            (false, true, _, _, 5) => id::VISTA_ABAJO,
            (false, true, _, _, 6) => id::LATERAL,
            (false, true, _, _, 7) => id::VISTA_IZQUIERDA,
            (false, true, _, _, 8) => id::ISOMETRICA,
            (false, true, _, Some('p'), _) => id::VISTA_ANTERIOR,
            (false, true, _, Some('s'), _) => id::ALTERNAR_SOMBREADO,
            (false, true, _, Some('o'), _) => id::GESTOR_TRAYECTORIAS,
            (false, true, _, Some('t'), _) => id::ALTERNAR_TRAYECTORIAS,
            (false, true, _, _, k) if k == F1 => id::ENCUADRAR,
            (false, false, _, _, k) if k == F1 => id::ZOOM_VENTANA,
            (false, true, _, _, k) if k == F1 + 8 => id::GNOMONES,
            (false, false, _, _, k) if k == F1 + 8 => id::EJES,
            // RePág / AvPág acercan y alejan el dibujo (en el programa los usa el editor).
            (false, false, _, _, codigo::RE_PAG) if self.modo == Modo::Diseno => id::ACERCAR,
            (false, false, _, _, codigo::AV_PAG) if self.modo == Modo::Diseno => id::ALEJAR,
            (false, true, _, _, k) if k == F1 + 1 => id::ALEJAR_80,
            (false, false, _, _, k) if k == F1 + 1 => id::ALEJAR_50,
            (false, false, _, _, k) if k == F1 + 4 => id::BORRAR,
            _ => return false,
        };
        self.ejecutar(accion);
        true
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn evento(&mut self, ev: &Evento) {
        let antes = self.diseno.en_sketch();
        self.atender(ev);
        if self.paneles.movido {
            self.paneles.movido = false;
            self.guardar_paneles();
        }
        self.sincronizar_areas();
        // La cinta acompaña al sketch: adentro, dibujar; al salir, maquinar.
        let ahora = self.diseno.en_sketch();
        if self.modo == Modo::Diseno && antes != ahora {
            if ahora {
                self.cinta.pestana = cinta::PESTANA_SKETCH;
            } else if self.cinta.pestana == cinta::PESTANA_SKETCH {
                self.cinta.pestana = cinta::PESTANA_MAQUINADO;
            }
            self.sucio = true;
        }
    }

    fn atender(&mut self, ev: &Evento) {
        if let Evento::MouseMove(p) = *ev {
            self.raton = Point2D::new(p.x.clamp(0, self.ancho as i32 - 1), p.y.clamp(0, self.alto as i32 - 1));
            self.sucio = true; // el cursor se dibuja encima de todo
        }
        match *ev {
            Evento::TeclaPresionada(k) => {
                self.teclado.registrar(k, true);
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
            }
            _ => {}
        }
        if let Pantalla::Inicio { .. } = self.pantalla {
            if matches!(ev, Evento::MouseClick(_) | Evento::TeclaPresionada(_)) {
                self.pantalla = Pantalla::Principal;
                self.sucio = true;
            }
            return;
        }
        // Modal: se queda con todo (pero los modificadores llegan igual al editor).
        match self.modal {
            Modal::Dialogo(p) => {
                let (c, r) = self.vista_archivos.procesar(&mut self.dialogo, ev, self.raton, &self.teclado);
                self.sucio |= c;
                if let Some(r) = r {
                    self.respuesta_dialogo(p, r);
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Pregunta(_) | Modal::Mensaje { .. } => {
                self.evento_modal(ev);
                self.editor_modificadores(ev);
                return;
            }
            Modal::Cubo => {
                self.evento_cubo(ev);
                self.editor_modificadores(ev);
                return;
            }
            Modal::Capas => {
                let (c, r) = self.ventana_capas.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(capas::dialogo::RespuestaCapas::Generar) => self.capas_aceptadas(),
                    Some(capas::dialogo::RespuestaCapas::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Proceso => {
                let (c, r) = self.ventana_proceso.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(RespuestaProceso::Generar) => {
                        self.modal = Modal::Ninguno;
                        self.proceso = self.ventana_proceso.proceso;
                        self.con_cambios(Pendiente::Generar);
                    }
                    Some(RespuestaProceso::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Operacion => {
                let (c, r) = self.ventana_operacion.procesar(ev, self.area_herramientas_ventana(), &self.biblioteca, &dialogo_operacion::Dibujo { elementos: &self.dxf_elementos[..self.dxf_n_elementos], puntos: &self.dxf_puntos[..self.dxf_n_puntos], material: (self.proceso.material.largo, self.proceso.material.ancho), recorrido: self.previa.trazos(), aviso_recorrido: self.previa.aviso() });
                self.sucio |= c;
                match r {
                    Some(dialogo_operacion::RespuestaOperacion::Aceptar) => {
                        self.modal = Modal::Ninguno;
                        self.gestor = Some(self.ventana_operacion.grupo);
                        self.diseno.modificado = true;
                    }
                    Some(dialogo_operacion::RespuestaOperacion::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.sucio |= self.armar_previa();
                self.editor_modificadores(ev);
                return;
            }
            Modal::Torno => {
                let (c, r) = self.ventana_torno.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(ventana_torno::RespuestaTorno::Aceptar) => {
                        self.modal = Modal::Ninguno;
                        if let (Some(p), Some((_, perfil))) = (self.ventana_torno.proceso, self.torno_trabajo) {
                            self.programa_de_torno(p, perfil);
                        }
                    }
                    Some(ventana_torno::RespuestaTorno::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::PropiedadesGrupo => {
                let (c, r) = self.ventana_propiedades.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(propiedades_grupo::RespuestaPropiedades::Aceptar) => {
                        self.modal = Modal::Ninguno;
                        self.gestor = Some(self.ventana_propiedades.grupo);
                        self.proceso.setup = self.ventana_propiedades.grupo.stock;
                        self.diseno.modificado = true;
                    }
                    Some(propiedades_grupo::RespuestaPropiedades::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Informe => {
                let (c, r) = self.ventana_informe.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(ventana_informe::RespuestaInforme::Cerrar) => self.modal = Modal::Ninguno,
                    Some(ventana_informe::RespuestaInforme::Guardar) => self.abrir_dialogo(Proposito::GuardarHoja),
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Herramientas => {
                let (c, r) = self.ventana_herramientas.procesar(ev, self.area_herramientas_ventana());
                self.sucio |= c;
                match r {
                    Some(RespuestaHerramientas::Guardar) => {
                        self.modal = Modal::Ninguno;
                        self.biblioteca.clone_from(&self.ventana_herramientas.biblioteca);
                        self.diseno.fijar_herramientas(&self.biblioteca);
                        self.sim.reiniciar();
                        self.guardar_herramientas();
                    }
                    Some(RespuestaHerramientas::Cancelar) => self.modal = Modal::Ninguno,
                    None => {}
                }
                self.editor_modificadores(ev);
                return;
            }
            Modal::Ninguno => {}
        }
        // Paneles: encima de todo lo demás (pueden flotar sobre la cinta o el menú).
        if !self.menu.abierto() && !self.contextual.esta_abierto() {
            self.actualizar_paneles();
            let (c, cmd, usado) = self.paneles.procesar(ev);
            self.sucio |= c;
            if let Some(cmd) = cmd {
                self.comando(cmd);
            }
            if usado {
                self.editor_modificadores(ev);
                return;
            }
        }
        // Escribiendo el nombre de un grupo de trayectorias: el teclado es del panel.
        if self.panel_tray.renombrando() && (self.modo != Modo::Diseno || !self.diseno.mostrando_trayectorias()) {
            self.panel_tray.cancelar_nombre();
        }
        if self.modal == Modal::Ninguno && self.panel_tray.renombrando() {
            if let Evento::TeclaPresionada(k) = *ev {
                if !matches!(k, codigo::MAYUS_IZQ | codigo::MAYUS_DER | codigo::CTRL_IZQ | codigo::CTRL_DER | codigo::ALT_IZQ | codigo::ALTGR) {
                    let t = self.teclado;
                    let (c, a) = self.panel_tray.tecla(k, &t);
                    self.sucio |= c;
                    if let Some(a) = a {
                        self.accion_trayectorias(a);
                    }
                }
                return;
            }
            if let Evento::TeclaLiberada(_) = *ev {
                return;
            }
        }
        // Menú abierto: se queda con el ratón y el teclado.
        let menu_abierto = self.menu.abierto();
        let (c, elegido) = self.menu.procesar(ev, self.raton, &self.teclado);
        self.sucio |= c;
        if let Some(a) = elegido {
            self.ejecutar(a);
            return;
        }
        if menu_abierto || self.menu.abierto() {
            self.editor_modificadores(ev);
            return;
        }
        if self.contextual.esta_abierto() {
            let (c, cmd) = self.contextual.procesar(ev, self.raton, &self.teclado);
            self.sucio |= c;
            if let Some(cmd) = cmd {
                self.comando(cmd);
            }
            self.editor_modificadores(ev);
            return;
        }
        if let Evento::MouseAuxClick(p) = *ev {
            if self.abrir_contextual(p) {
                return;
            }
        }
        if let Evento::TeclaPresionada(k) = *ev {
            if self.atajo(k) {
                return;
            }
        }
        self.ubicar_barras();
        let (c, a, usado) = self.rapida.procesar(ev);
        self.sucio |= c;
        if let Some(a) = a {
            self.ejecutar(a);
            return;
        }
        if usado {
            return;
        }
        let activos = cinta::activos(|c| self.comando_activo(c));
        let (c, cmd) = self.cinta.procesar(ev, self.area_cinta(), self.area_pestanas_cinta(), activos);
        self.sucio |= c;
        if let Some(cmd) = cmd {
            self.comando(cmd);
            return;
        }
        if matches!(*ev, Evento::MouseClick(p) if self.area_cinta().contains(p) || self.area_franja().contains(p) || self.area_pestanas_cinta().contains(p)) {
            return;
        }
        if self.modo == Modo::Ensamble {
            let (c, a, usado) = self.barra_ensamble.procesar(ev);
            self.sucio |= c;
            if let Some(a) = a {
                self.ejecutar(a);
                return;
            }
            if usado {
                return;
            }
        }
        let (pestanas, estado) = (self.area_pestanas(), self.area_estado());
        self.abajo.ubicar(pestanas, estado);
        let (c, pedido) = self.abajo.procesar(ev, self.modo);
        self.sucio |= c;
        if let Some(m) = pedido {
            self.fijar_modo(m);
            return;
        }
        // Un clic en las pestañas o en la barra de estado es de ellas.
        if matches!(*ev, Evento::MouseClick(p) if pestanas.contains(p) || estado.contains(p)) {
            return;
        }
        if self.modo == Modo::Diseno {
            self.diseno.hay_gestor = self.gestor.is_some();
            if self.diseno.mostrando_trayectorias() {
                let r = self.diseno.rect_cuerpo_panel();
                let dentro = match *ev {
                    Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) | Evento::MouseAuxClick(p) | Evento::MouseMedio(p) => r.contains(p),
                    Evento::Rueda(_) => r.contains(self.raton),
                    _ => false,
                };
                if dentro || matches!(ev, Evento::MouseMove(_)) || (self.panel_tray.renombrando() && matches!(ev, Evento::MouseClick(_))) {
                    let sucias = self.sucias();
                    let ctrl = self.teclado.ctrl;
                    if let Some(g) = self.gestor.as_ref() {
                        let (c, a) = self.panel_tray.procesar(ev, r, g, &sucias, ctrl);
                        self.sucio |= c;
                        if let Some(a) = a {
                            self.accion_trayectorias(a);
                        }
                    }
                    if dentro {
                        return;
                    }
                }
            }
            let area = self.area_diseno();
            self.sucio |= self.diseno.procesar(ev, area);
            // Con el gestor a la vista, lo que cambió en el trabajo se ve enseguida
            // (al soltar el ratón o la tecla: no en medio de un arrastre).
            if self.gestor.is_some() && self.diseno.mostrando_trayectorias() && matches!(ev, Evento::MouseSuelto(_) | Evento::TeclaLiberada(_)) && self.huella_armada != Some(self.huella_del_trabajo()) {
                self.preparar_gestor(true);
                self.sucio = true;
            }
            return;
        }
        if self.modo == Modo::Ensamble {
            let area = self.area_diseno();
            self.sucio |= self.ensamble.procesar(ev, area);
            return;
        }
        let cuerpo = self.area_cuerpo();
        if self.divisor.procesar(ev, cuerpo) {
            self.vista.invalidar();
            self.sucio = true;
        }
        if self.divisor.arrastrando() {
            return;
        }
        let area = self.area_reproduccion();
        let (c, a) = self.barra_reproduccion.procesar(ev, area, &mut self.reproduccion);
        self.sucio |= c;
        if let Some(a) = a {
            if a == AccionReproduccion::Paso {
                self.paso();
            }
            if matches!(a, AccionReproduccion::Detener) {
                self.editor.resaltar_linea(None);
            }
            self.sucio = true;
        }
        let (area_editor, area_vista) = self.areas();
        self.sucio |= self.editor.procesar(ev, area_editor);
        self.sucio |= self.vista.procesar(ev, area_vista);
    }

    /// Pasa solo las teclas de modificador al editor y la vista (para que no
    /// queden "apretadas" si se soltaron con un diálogo abierto).
    fn editor_modificadores(&mut self, ev: &Evento) {
        if let Evento::TeclaLiberada(k) = *ev {
            self.editor.teclado.registrar(k, false);
            self.vista.teclado.registrar(k, false);
        }
    }

    fn evento_modal(&mut self, ev: &Evento) {
        let (cambio, respuesta) = self.avisos.procesar(ev, self.raton, &self.teclado);
        self.sucio |= cambio;
        if let Some(r) = respuesta {
            let modal = self.modal;
            self.modal = Modal::Ninguno;
            if let (Modal::Pregunta(accion), true) = (modal, r) {
                self.hacer(accion);
            }
            self.sucio = true;
        }
    }

    // ── Frame ────────────────────────────────────────────────────────

    /// Avanza el reloj y, si algo cambió, dibuja en `s`. `true` = hay que mostrarlo.
    pub fn frame(&mut self, s: &Surface, ahora_ns: u64) -> bool {
        let dt = ahora_ns.saturating_sub(self.ultimo_ns);
        self.ultimo_ns = ahora_ns;
        if let Pantalla::Inicio { hasta_ns } = self.pantalla {
            if hasta_ns != 0 && ahora_ns >= hasta_ns {
                self.pantalla = Pantalla::Principal;
                self.sucio = true;
            }
        }
        // Texto editado: reinterpretar (sin reencuadrar la vista).
        if self.editor.version() != self.version_cargada {
            self.programa_cambiado(false);
        }
        if self.reproduccion.avanzar(dt) {
            self.sucio = true;
        }
        self.editor.solo_lectura = self.reproduccion.reproduciendo();
        // Parpadeo del cursor del editor.
        let fase = ahora_ns / 530_000_000;
        if self.editor.tiene_foco() && fase != self.parpadeo && self.pantalla == Pantalla::Principal && self.modal == Modal::Ninguno {
            self.parpadeo = fase;
            self.sucio = true;
        }
        // Estado de los botones.
        let red = self.config.red_ip.is_some();
        if red != self.menu.habilitado(id::ENVIAR_RED) {
            self.menu.poner_red(red);
            self.sucio = true;
        }
        if !self.sucio {
            return false;
        }
        self.sucio = false;
        self.dibujar(s, ahora_ns);
        true
    }

    pub fn dibujar(&mut self, s: &Surface, ahora_ns: u64) {
        let p = self.paleta();
        if let Pantalla::Inicio { .. } = self.pantalla {
            self.dibujar_inicio(s, &p);
            self.dibujar_cursor(s);
            return;
        }
        s.clear(p.fondo);
        self.menu.dibujar(s, &p);
        self.dibujar_marca(s, &p);
        self.ubicar_barras();
        self.dibujar_documento(s, &p);
        self.rapida.dibujar(s, &p);
        let area_cinta = self.area_cinta();
        let pestanas_cinta = self.area_pestanas_cinta();
        let activos = cinta::activos(|c| self.comando_activo(c));
        self.cinta.dibujar(s, &p, area_cinta, pestanas_cinta, activos);
        if self.cinta.recien_recortada() {
            let _ = k::escribir_todo(2, "CAM: los botones de la cinta no entran a lo ancho de la pantalla: se ven cortados a la derecha\n".as_bytes());
        }
        self.actualizar_paneles();
        self.paneles.dibujar_franja(s, &p);
        if self.modo == Modo::Ensamble {
            let a = self.area_diseno();
            self.ensamble.dibujar(s, &p, a);
            self.barra_ensamble.dibujar(s, &p);
        } else if self.modo == Modo::Diseno {
            let a = self.area_diseno();
            self.diseno.nombre = self.nombre_pieza();
            self.diseno.hay_gestor = self.gestor.is_some();
            self.diseno.dibujar(s, &p, a);
            if self.diseno.mostrando_trayectorias() {
                if let Some(g) = self.gestor.as_ref() {
                    let r = self.diseno.rect_cuerpo_panel();
                    let sucias = self.sucias();
                    self.panel_tray.acotar(g.ops().len());
                    self.panel_tray.dibujar(&s.con_recorte(r), &p, r, g, &sucias);
                }
            }
        } else {
            let cuerpo = self.area_cuerpo();
            self.divisor.dibujar(s, &p, cuerpo);
            let (area_editor, area_vista) = self.areas();
            // La vista primero: sabe qué línea se está ejecutando.
            let simulando = self.reproduccion.reproduciendo() || self.reproduccion.tiempo_ms() > 0;
            let tiempo = simulando.then_some(self.reproduccion.tiempo_ms());
            self.vista.dibujar(s, &p, area_vista, self.editor.texto(), tiempo);
            if self.ver_material && self.vista.error().is_none() && self.sim.tiene_bloque() {
                let total = self.vista.duracion_ms();
                self.sim.llevar_a(self.editor.texto(), self.config.simulacion, &self.biblioteca, tiempo.unwrap_or(0), total);
                let punta = tiempo.and(self.vista.estado()).map(|e| e.posicion);
                self.sim.dibujar(s, &p, area_vista, &self.vista.camara, punta, self.reproduccion.reproduciendo());
            }
            // Los avisos de la vista, en carteles del catálogo.
            let mut rojo = TextoFijo::<200>::de("");
            if !self.vista.capa_alcanza(area_vista) {
                rojo.agregar(componentes::vista::CAPA_CHICA);
            } else if let Some(e) = self.vista.error() {
                let _ = core::fmt::Write::write_fmt(&mut rojo, format_args!("{e}"));
            }
            let rojo = (!rojo.como_str().is_empty()).then_some(rojo.como_str());
            self.carteles_programa.dibujar(s, &p, area_vista, None, self.vista.esperando_ventana(), rojo);
            if simulando {
                self.editor.resaltar_linea(self.vista.estado().map(|e| e.linea));
            }
            self.editor.dibujar(s, &p, area_editor, ahora_ns);
            let area = self.area_reproduccion();
            self.barra_reproduccion.dibujar(s, &p, area, &self.reproduccion);
        }
        self.dibujar_abajo(s, &p);
        self.paneles.dibujar_flotantes(s, &p);
        // Encima de todo. Con una caja abierta (la del botón «Línea»), la ayuda del botón no:
        // quedaría debajo de la caja asomando.
        if !self.contextual.esta_abierto() {
            self.cinta.dibujar_ayuda(s, &p);
        }
        self.rapida.dibujar_ayuda(s, &p);
        if self.modo == Modo::Ensamble {
            self.barra_ensamble.dibujar_ayuda(s, &p);
        }
        self.paneles.dibujar_ayuda(s, &p);
        self.menu.dibujar_lista(s, &p);
        self.contextual.dibujar(s, &p);
        match self.modal {
            Modal::Dialogo(_) => self.vista_archivos.dibujar(&mut self.dialogo, s, &p),
            Modal::Pregunta(_) | Modal::Mensaje { .. } => self.avisos.dibujar(s, &p),
            Modal::Herramientas => {
                let a = self.area_herramientas_ventana();
                self.ventana_herramientas.dibujar(s, &p, a);
            }
            Modal::Informe => {
                let a = self.area_herramientas_ventana();
                self.ventana_informe.dibujar(s, &p, a, &self.hoja);
            }
            Modal::PropiedadesGrupo => {
                let a = self.area_herramientas_ventana();
                self.ventana_propiedades.dibujar(s, &p, a);
            }
            Modal::Torno => {
                let a = self.area_herramientas_ventana();
                self.ventana_torno.dibujar(s, &p, a);
            }
            Modal::Operacion => {
                let a = self.area_herramientas_ventana();
                self.ventana_operacion.dibujar(s, &p, a, &self.biblioteca, &dialogo_operacion::Dibujo { elementos: &self.dxf_elementos[..self.dxf_n_elementos], puntos: &self.dxf_puntos[..self.dxf_n_puntos], material: (self.proceso.material.largo, self.proceso.material.ancho), recorrido: self.previa.trazos(), aviso_recorrido: self.previa.aviso() });
            }
            Modal::Proceso => {
                let a = self.area_herramientas_ventana();
                self.ventana_proceso.dibujar(s, &p, a);
            }
            Modal::Capas => {
                let a = self.area_herramientas_ventana();
                self.ventana_capas.dibujar(s, &p, a);
            }
            Modal::Cubo => self.dibujar_cubo(s, &p, ahora_ns),
            Modal::Ninguno => {}
        }
        self.dibujar_cursor(s);
    }

    /// Logo y nombre de la empresa a la derecha de la barra de menú.
    fn dibujar_marca(&self, s: &Surface, p: &Paleta) {
        let nombre = self.config.empresa_nombre.como_str();
        let w = ancho_texto_con(nombre, &Fuente::PEQUENA) as i32;
        let x = self.ancho as i32 - 12 - w;
        if let Some(l) = self.logo {
            // El logo a la izquierda del nombre, alineado a su derecha.
            let caja = Rect::new(x - 84, 6, 76, ALTO_BARRA - 12);
            let _ = rustgraph_imagen::dibujar_ajustada(s, l.pixeles, l.ancho, l.alto, caja);
        }
        dibujar_texto_con(s, x, (ALTO_BARRA as i32 - Fuente::PEQUENA.alto as i32) / 2, nombre, &Fuente::PEQUENA, p.texto_tenue);
    }

    /// La pantalla de inicio: el fondo del escritorio y la tarjeta (del catálogo).
    fn dibujar_inicio(&mut self, s: &Surface, p: &Paleta) {
        s.clear(p.escritorio);
        let mut t: TextoFijo<64> = TextoFijo::vacio();
        let _ = write!(t, "CAM {VERSION} · hecho con RustGraph");
        let c = &self.config;
        let datos = [c.empresa_direccion.como_str(), c.empresa_telefono.como_str(), c.empresa_email.como_str()];
        self.inicio.dibujar(s, p, self.ancho, self.alto, self.logo.as_ref(), c.empresa_nombre.como_str(), datos, t.como_str());
    }

    /// Nombre de la pieza para el árbol (el archivo sin la extensión).
    fn nombre_pieza(&self) -> TextoFijo<64> {
        if !self.tiene_archivo_diseno {
            return TextoFijo::de(if self.diseno.bloque().is_some() { "Trabajo" } else { "Pieza1" });
        }
        let n = nombre_de(self.archivo_diseno.como_bytes());
        TextoFijo::de(n.rsplit_once('.').map(|(a, _)| a).filter(|a| !a.is_empty()).unwrap_or(n))
    }

    /// Nombre del documento al centro de la barra de menú.
    fn dibujar_documento(&self, s: &Surface, p: &Paleta) {
        let mut t: TextoFijo<200> = TextoFijo::vacio();
        let modificado = if self.modo == Modo::Ensamble {
            t.agregar(if self.tiene_archivo_ensamble { nombre_de(self.archivo_ensamble.como_bytes()) } else { "ensamblaje sin título" });
            self.ensamble.modificado
        } else if self.modo == Modo::Diseno {
            t.agregar(if self.tiene_archivo_diseno { nombre_de(self.archivo_diseno.como_bytes()) } else { self.titulo_diseno.como_str() });
            self.diseno.modificado
        } else {
            t.agregar(if self.tiene_archivo { nombre_de(self.archivo.como_bytes()) } else { self.titulo_sin_archivo.como_str() });
            self.editor.modificado()
        };
        if modificado {
            t.agregar(" *");
        }
        let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32;
        let x = (self.ancho as i32 - w) / 2;
        // Que no pise el acceso rápido.
        let x = x.max(self.rapida.rect().right() as i32 + 16);
        dibujar_texto_con(s, x, (ALTO_BARRA as i32 - Fuente::PEQUENA.alto as i32) / 2, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
    }

    /// Las pestañas del trabajo y la barra de estado: los textos y su color los arma la app.
    fn dibujar_abajo(&mut self, s: &Surface, p: &Paleta) {
        let (pestanas, estado) = (self.area_pestanas(), self.area_estado());
        self.abajo.ubicar(pestanas, estado);
        let modo = self.modo;
        if modo == Modo::Ensamble {
            let mut d: TextoFijo<64> = TextoFijo::vacio();
            let _ = write!(d, "{} componente(s)      mm", self.ensamble.componentes().len());
            self.abajo.dibujar(s, p, modo, (self.ensamble.indicacion(), None), (d.como_str(), None));
            return;
        }
        if modo == Modo::Diseno {
            // Izquierda: qué hacer (o el último aviso). Derecha: cursor, estado, unidades.
            let (ind, error) = self.diseno.indicacion();
            let mut d: TextoFijo<200> = TextoFijo::vacio();
            self.diseno.estado_vista(&mut d);
            d.agregar("      ");
            let mut e: TextoFijo<120> = TextoFijo::vacio();
            let problema = self.diseno.estado(&mut e);
            d.agregar(e.como_str());
            d.agregar("      mm");
            let rojo = |si: bool| si.then_some(p.destructivo);
            self.abajo.dibujar(s, p, modo, (ind, rojo(error)), (d.como_str(), rojo(problema)));
            return;
        }
        let mut t: TextoFijo<200> = TextoFijo::vacio();
        let _ = write!(t, "Línea {}, Col {}   {} líneas", self.editor.linea_cursor(), self.editor.columna_cursor(), self.editor.total_lineas());
        match self.biblioteca.ficha_activa() {
            Some(f) => {
                let mut b = [0u8; 48];
                let _ = write!(t, "   T{} {} Ø{}", f.numero_t, f.herramienta.nombre.como_str(), f.herramienta.diametro.escribir_corto(3, &mut b));
            }
            None => t.agregar("   sin herramienta activa"),
        }
        // Derecha: resumen del programa o el error.
        let mut d: TextoFijo<200> = TextoFijo::vacio();
        let color = if let Some(e) = self.vista.error() {
            let _ = write!(d, "{e}");
            let _ = linea_de_error(e);
            Some(p.destructivo)
        } else if let Some(r) = self.vista.resumen() {
            let mut b1 = [0u8; 48];
            let total_s = r.tiempo_total.redondear().max(0) as u64;
            let _ = write!(
                d,
                "{} movimientos   {} mm   {}:{:02} min",
                r.movimientos,
                r.distancia_total.escribir(0, &mut b1),
                total_s / 60,
                total_s % 60
            );
            None
        } else {
            None
        };
        self.abajo.dibujar(s, p, modo, (t.como_str(), None), (d.como_str(), color));
    }

    /// Puntero (no hay compositor: lo dibuja la app). Dentro de la vista (el viewport, en 2D y en
    /// 3D, del diseño y del ensamble), la cruz, para marcar el punto exacto; en lo demás (menús,
    /// paneles, botones), la flecha.
    fn dibujar_cursor(&self, s: &Surface) {
        if self.puntero_en_cruz() {
            rustgraph_interfaz::dibujar_cruz(s, self.raton);
        } else {
            rustgraph_interfaz::dibujar_puntero(s, self.raton);
        }
    }

    /// ¿El ratón está dentro de la vista, sin nada encima? (Ahí el puntero es la cruz.)
    pub(crate) fn puntero_en_cruz(&self) -> bool {
        let vista = match self.modo {
            Modo::Diseno => Some(self.diseno.vista()),
            Modo::Ensamble => Some(self.ensamble.lienzo()),
            _ => None,
        };
        self.pantalla == Pantalla::Principal
            && vista.is_some_and(|r| r.contains(self.raton))
            && self.modal == Modal::Ninguno
            && !self.menu.abierto()
            && !self.contextual.esta_abierto()
            && !self.paneles.tapa(self.raton)
    }
}

/// Los lugares del almacén de la máquina, si es un centro de mecanizado (cambio automático con
/// almacén); 0 si no (el programa cambia con T M6, como siempre).
fn almacen_de(m: Option<&Maquina>) -> u32 {
    m.filter(|m| m.con_almacen()).map_or(0, |m| m.almacen)
}

#[cfg(test)]
mod tests;

/// Nombre y orientación de una vista estándar (las siete estándar).
fn vista_estandar(v: u16) -> (&'static str, fn(&mut Camara)) {
    match v {
        id::SUPERIOR => ("Superior", Camara::superior),
        id::FRONTAL => ("Frente", Camara::frontal),
        id::VISTA_ATRAS => ("Fondo", Camara::atras),
        id::VISTA_ABAJO => ("Inferior", Camara::abajo),
        id::LATERAL => ("Lateral derecho", Camara::lateral),
        id::VISTA_IZQUIERDA => ("Lateral izquierdo", Camara::izquierda),
        _ => ("Isométrica", Camara::isometrica),
    }
}
