//! El menú del botón derecho del CAM: el menú contextual del catálogo, armado en tiempo de
//! compilación con [`MENUS`]. Cada situación (la vista del programa, el G-code, un comando a
//! medias, una cara, una arista, el croquis, lo elegido…) es una fila con sus órdenes; la que
//! vale la dice su condición (`si`), y las órdenes que tienen sentido solo a veces llevan la
//! suya (`ver`): sin ella no se ven. El título (lo elegido) es un texto que da el CAM al
//! abrirlo, y el dibujo de cada orden lo hace el CAM (sus íconos de dos tonos).
//!
//! Qué se cumple lo decide el diseño (`Diseno::contexto`) con los números de [`c`], y la
//! función de cada orden lleva a su [`Comando`].

use crate::cinta::Comando;
use crate::config::TextoFijo;
use crate::diseno::{Accion, Herramienta};
use crate::iconos::{self as ic, Ico};
use crate::id;
use bus::Evento;
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::widget;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Rgb, Surface};

/// Una orden del menú: su texto, su función (el mismo nombre lleva siempre al mismo comando),
/// adónde lleva, su dibujo, la condición sin la cual no se ve ("" = siempre) y si lleva una
/// raya arriba (empieza otro grupo).
#[derive(Copy, Clone)]
pub struct Orden {
    pub texto: &'static str,
    pub funcion: &'static str,
    pub cmd: Comando,
    pub icono: Ico,
    pub ver: &'static str,
    pub raya: bool,
    /// El texto de la app que se muestra en vez de `texto`, si lo da ("" = el suyo).
    pub texto_de: &'static str,
}

const fn o(texto: &'static str, funcion: &'static str, cmd: Comando, icono: Ico) -> Orden {
    Orden { texto, funcion, cmd, icono, ver: "", raya: false, texto_de: "" }
}

impl Orden {
    const fn raya(mut self) -> Orden {
        self.raya = true;
        self
    }
    const fn ver(mut self, condicion: &'static str) -> Orden {
        self.ver = condicion;
        self
    }
    const fn texto_de(mut self, texto_de_la_app: &'static str) -> Orden {
        self.texto_de = texto_de_la_app;
        self
    }
}

/// Un menú: su nombre, la condición con que vale y sus órdenes.
pub struct Menu {
    pub nombre: &'static str,
    pub si: &'static str,
    pub ordenes: &'static [Orden],
}

/// Las condiciones del CAM (bit n = la condición n), en el orden de [`CONDICIONES`].
pub mod c {
    pub const EN_VISTA: u32 = 0;
    pub const EN_EDITOR: u32 = 1;
    pub const EN_COMANDO: u32 = 2;
    pub const CARA_CON_BLOQUE: u32 = 3;
    pub const CARA_DE_SKETCH: u32 = 4;
    pub const CARA_DEL_BLOQUE: u32 = 5;
    pub const ARISTA_CON_BLOQUE: u32 = 6;
    pub const TRABAJO: u32 = 7;
    pub const SEL_3D: u32 = 8;
    pub const CARA_PLANA: u32 = 9;
    pub const DOS_CUERPOS: u32 = 10;
    pub const HAY_ARISTA: u32 = 11;
    pub const PIEZA_3D: u32 = 12;
    pub const HAY_OCULTOS: u32 = 13;
    pub const CROQUIS: u32 = 14;
    pub const CON_BLOQUE: u32 = 15;
    pub const BLOQUE_Y_CONTORNO: u32 = 16;
    pub const SIN_BLOQUE_Y_CONTORNO: u32 = 17;
    pub const COTAS: u32 = 18;
    pub const UNA_SOLA: u32 = 19;
    pub const ELEMENTOS: u32 = 20;
    /// Las relaciones que tienen sentido para lo elegido: una por cada clase de elección (la
    /// lista de `Diseno::relaciones_posibles`, en su orden).
    pub const REL_0: u32 = 21;
    pub const FIJAR_VARIOS: u32 = 31;
    pub const ESQUINAS: u32 = 32;
    pub const CONTORNO_CON_BLOQUE: u32 = 33;
    pub const CONTORNO_SIN_BLOQUE: u32 = 34;
    pub const SOLO_ENTIDADES: u32 = 35;
    pub const HAY_FIGURAS: u32 = 36;
    pub const UN_TEXTO: u32 = 37;
    /// La caja del botón «Línea» de la cinta (solo la abre ese botón).
    pub const CINTA_LINEA: u32 = 38;
    /// La caja del botón «Máquina» de la cinta, y si el taller tiene una segunda, una tercera
    /// y una cuarta máquina.
    pub const CINTA_MAQUINA: u32 = 39;
    pub const HAY_MAQUINA_2: u32 = 40;
}

/// Los nombres de las condiciones (bit n = la n).
pub const CONDICIONES: [&str; 43] = [
    "en_vista", "en_editor", "en_comando", "cara_con_bloque", "cara_de_sketch", "cara_del_bloque", "arista_con_bloque", "trabajo", "sel_3d", "cara_plana", "dos_cuerpos", "hay_arista", "pieza_3d", "hay_ocultos", "croquis", "con_bloque", "bloque_y_contorno", "sin_bloque_y_contorno", "cotas", "una_sola", "elementos", "rel_0", "rel_1", "rel_2", "rel_3", "rel_4", "rel_5", "rel_6", "rel_7", "rel_8", "rel_9", "fijar_varios", "esquinas", "contorno_con_bloque", "contorno_sin_bloque", "solo_entidades", "hay_figuras", "un_texto", "cinta_linea", "cinta_maquina", "hay_maquina_2", "hay_maquina_3", "hay_maquina_4",
];

use Comando::{App, Diseno as D};

const ISOMETRICA: Orden = o("Isométrica", "isometrica", App(id::ISOMETRICA), ic::ISOMETRICA);
const ENCUADRAR: Orden = o("Encuadrar", "encuadrar", App(id::ENCUADRAR), ic::ENCUADRAR);
const SOLIDO: Orden = o("Sólido", "solido", App(id::ESTILO_SOLIDO), ic::VISTA_SOLIDO);
const TRANSPARENTE: Orden = o("Transparente", "transparente", App(id::ESTILO_TRANSPARENTE), ic::VISTA_TRANSPARENTE);
const ALAMBRE: Orden = o("Alambre", "alambre", App(id::ESTILO_ALAMBRE), ic::VISTA_ALAMBRE);
const SUPERIOR: Orden = o("Superior", "superior", App(id::SUPERIOR), ic::SUPERIOR);
const INFERIOR: Orden = o("Inferior", "inferior", App(id::VISTA_ABAJO), ic::INFERIOR);
const FRONTAL: Orden = o("Frente", "frontal", App(id::FRONTAL), ic::FRONTAL);
const FONDO: Orden = o("Fondo", "fondo", App(id::VISTA_ATRAS), ic::FONDO);
const LATERAL_IZQ: Orden = o("Lateral izquierdo", "lateral_izquierdo", App(id::VISTA_IZQUIERDA), ic::LATERAL_IZQ);
const LATERAL: Orden = o("Lateral derecho", "lateral", App(id::LATERAL), ic::LATERAL);
const PROPIEDADES: Orden = o("Propiedades físicas", "propiedades_fisicas", App(id::PROPIEDADES_FISICAS), ic::MASA);
const REDONDEO: Orden = o("Redondeo", "redondeo", App(id::REDONDEO), ic::EMPALME);
const CHAFLAN_3D: Orden = o("Chaflán", "chaflan_3d", App(id::CHAFLAN_3D), ic::CHAFLAN);
const CORTAR_ADENTRO: Orden = o("Cortar adentro", "cortar_adentro", D(Accion::CortarExtrusion), ic::CORTAR);
const CORTAR_ALREDEDOR: Orden = o("Cortar alrededor", "cortar_alrededor", D(Accion::Extruir), ic::ALREDEDOR);
const EXTRUIR_SALIENTE: Orden = o("Extruir saliente", "extruir_saliente", D(Accion::Extruir), ic::EXTRUIR);
const EXTRUIR_CORTE: Orden = o("Extruir corte", "extruir_corte", D(Accion::CortarExtrusion), ic::CORTAR);
const BORRAR: Orden = o("Borrar", "borrar", D(Accion::Borrar), ic::BORRAR);
const fn rel(texto: &'static str, funcion: &'static str, a: Accion, icono: Ico, caso: &'static str) -> Orden {
    o(texto, funcion, D(a), icono).ver(caso)
}

/// Los menús del CAM, en el orden de la tabla.
pub const MENUS: &[Menu] = &[
    Menu {
        nombre: "Máquina",
        si: "cinta_maquina",
        ordenes: &[
            // El texto es el nombre de la máquina en el taller (lo da el CAM).
            o("Máquina 1", "maquina_1", App(id::MAQUINA_1), ic::MAQUINA).texto_de("maquina_1"),
            o("Máquina 2", "maquina_2", App(id::MAQUINA_2), ic::MAQUINA).texto_de("maquina_2").ver("hay_maquina_2"),
            o("Máquina 3", "maquina_3", App(id::MAQUINA_3), ic::MAQUINA).texto_de("maquina_3").ver("hay_maquina_3"),
            o("Máquina 4", "maquina_4", App(id::MAQUINA_4), ic::MAQUINA).texto_de("maquina_4").ver("hay_maquina_4"),
        ],
    },
    Menu {
        nombre: "Línea",
        si: "cinta_linea",
        ordenes: &[
            o("Línea", "linea", D(Accion::Herr(Herramienta::Linea)), ic::LINEA),
            o("Línea paralela", "linea_paralela", D(Accion::Herr(Herramienta::Paralela)), ic::PARALELO).raya(),
            o("Línea perpendicular", "linea_perpendicular", D(Accion::Herr(Herramienta::Perpendicular)), ic::PERPENDICULAR),
            o("Línea más cercana", "linea_mas_cercana", D(Accion::Herr(Herramienta::MasCercana)), ic::LINEA),
        ],
    },
    Menu {
        nombre: "Vista del programa",
        si: "en_vista",
        ordenes: &[ISOMETRICA, SUPERIOR, INFERIOR, FRONTAL, FONDO, LATERAL_IZQ, LATERAL, ENCUADRAR.raya(), o("Simular / pausa", "simular", App(id::REPRODUCIR), ic::REPRODUCIR).raya()],
    },
    Menu {
        nombre: "G-code",
        si: "en_editor",
        ordenes: &[
            o("Cortar", "cortar", App(id::CORTAR), ic::RECORTAR),
            o("Copiar", "copiar", App(id::COPIAR), ic::COPIAR),
            o("Pegar", "pegar", App(id::PEGAR), ic::IMPORTAR),
            o("Seleccionar todo", "seleccionar_todo", App(id::SELECCIONAR_TODO), ic::ELEGIR).raya(),
            o("Deshacer", "deshacer", App(id::DESHACER), ic::DESHACER).raya(),
            o("Rehacer", "rehacer", App(id::REHACER), ic::REHACER),
        ],
    },
    Menu {
        nombre: "Comando",
        si: "en_comando",
        ordenes: &[o("Aceptar", "aceptar_comando", App(id::ACEPTAR_COMANDO), ic::ACEPTAR), o("Cancelar", "cancelar_comando", App(id::CANCELAR_COMANDO), ic::CANCELAR)],
    },
    Menu {
        nombre: "Cara",
        si: "cara_con_bloque",
        ordenes: &[
            o("Sketch en esta cara", "sketch_en_cara", App(id::CROQUIS_EN_CARA), ic::CROQUIS_CARA),
            o("Editar su sketch", "editar_su_sketch", App(id::EDITAR_CROQUIS), ic::CROQUIS).ver("cara_de_sketch"),
            o("Cambiar profundidad", "cambiar_profundidad", App(id::EDITAR_EXTRUSION), ic::CORTAR).ver("cara_de_sketch"),
            o("Cambiar el material", "cambiar_material", App(id::MATERIAL), ic::CUERPO).ver("cara_del_bloque").raya(),
            ISOMETRICA.raya(),
            ENCUADRAR,
            SOLIDO.raya(),
            TRANSPARENTE,
            ALAMBRE,
        ],
    },
    Menu { nombre: "Arista", si: "arista_con_bloque", ordenes: &[REDONDEO, CHAFLAN_3D, ISOMETRICA.raya(), ENCUADRAR, SOLIDO.raya(), TRANSPARENTE, ALAMBRE] },
    Menu {
        nombre: "Trabajo",
        si: "trabajo",
        ordenes: &[
            o("Nuevo sketch", "nuevo_sketch", App(id::NUEVO_SKETCH), ic::CROQUIS_CARA),
            o("Material", "material", App(id::MATERIAL), ic::CUERPO),
            ISOMETRICA.raya(),
            ENCUADRAR,
            SOLIDO.raya(),
            TRANSPARENTE,
            ALAMBRE,
        ],
    },
    Menu {
        nombre: "Elegido en 3D",
        si: "sel_3d",
        ordenes: &[
            o("Croquis en esta cara", "croquis_en_cara", App(id::CROQUIS_EN_CARA), ic::CROQUIS_CARA).ver("cara_plana"),
            o("Editar croquis", "editar_croquis", App(id::EDITAR_CROQUIS), ic::CROQUIS),
            o("Combinar cuerpos", "combinar", App(id::COMBINAR), ic::COMBINAR).ver("dos_cuerpos").raya(),
            o("Dividir con este plano", "dividir", App(id::DIVIDIR), ic::DIVIDIR),
            o("Color del cuerpo", "color_cuerpo", App(id::COLOR_CUERPO), ic::CUERPO).raya(),
            o("Ocultar cuerpo", "ocultar_cuerpo", App(id::OCULTAR_CUERPO), ic::CUERPO),
            REDONDEO.ver("hay_arista").raya(),
            CHAFLAN_3D.ver("hay_arista"),
            o("Editar extrusión", "editar_extrusion", App(id::EDITAR_EXTRUSION), ic::EXTRUIR),
            ISOMETRICA.raya(),
            ENCUADRAR,
            PROPIEDADES.raya(),
        ],
    },
    Menu {
        nombre: "Pieza 3D",
        si: "pieza_3d",
        ordenes: &[
            o("Mostrar todos los cuerpos", "mostrar_cuerpos", App(id::MOSTRAR_CUERPOS), ic::CUERPO).ver("hay_ocultos"),
            ISOMETRICA.raya(),
            SUPERIOR,
            INFERIOR,
            FRONTAL,
            FONDO,
            LATERAL_IZQ,
            LATERAL,
            ENCUADRAR.raya(),
            o("Volver al croquis", "volver_al_croquis", App(id::VER_CROQUIS), ic::CROQUIS),
            SOLIDO.raya(),
            TRANSPARENTE,
            ALAMBRE,
            PROPIEDADES.raya(),
        ],
    },
    Menu {
        nombre: "Croquis",
        si: "croquis",
        ordenes: &[
            o("Terminar sketch", "terminar_sketch", App(id::TERMINAR_SKETCH), ic::ACEPTAR).ver("con_bloque"),
            CORTAR_ADENTRO.ver("bloque_y_contorno").raya(),
            CORTAR_ALREDEDOR.ver("bloque_y_contorno"),
            o("Borrar este sketch", "borrar_sketch", App(id::BORRAR_SKETCH), ic::BORRAR).ver("con_bloque").raya(),
            EXTRUIR_SALIENTE.ver("sin_bloque_y_contorno"),
            EXTRUIR_CORTE.ver("sin_bloque_y_contorno"),
            o("Línea", "linea", D(Accion::Herr(Herramienta::Linea)), ic::LINEA).raya(),
            o("Rectángulo", "rectangulo", D(Accion::Herr(Herramienta::Rectangulo)), ic::RECTANGULO),
            o("Círculo", "circulo", D(Accion::Herr(Herramienta::Circulo)), ic::CIRCULO),
            o("Arco", "arco", D(Accion::Herr(Herramienta::Arco)), ic::ARCO),
            o("Punto", "punto", D(Accion::Herr(Herramienta::Punto)), ic::PUNTO),
            o("Texto", "texto", D(Accion::Herr(Herramienta::Texto)), ic::TEXTO),
            o("Elegir todo", "elegir_todo", App(id::SELECCIONAR_TODO), ic::ELEGIR).raya(),
            ENCUADRAR,
            o("Pieza 3D", "pieza_3d", App(id::VISTA_3D), ic::PIEZA).raya(),
        ],
    },
    Menu { nombre: "Cotas", si: "cotas", ordenes: &[o("Editar valor", "editar_valor", App(id::EDITAR_ELEGIDO), ic::COTA).ver("una_sola"), BORRAR.raya()] },
    Menu {
        nombre: "Elementos",
        si: "elementos",
        ordenes: &[
            // Las relaciones, una clase de elección por vez (como en el panel).
            rel("Horizontal", "horizontal", Accion::Horizontal, ic::HORIZONTAL, "rel_0"),
            rel("Vertical", "vertical", Accion::Vertical, ic::VERTICAL, "rel_0"),
            rel("Cota", "cota", Accion::Cota, ic::COTA, "rel_0"),
            rel("Paralela", "paralela", Accion::Paralelo, ic::PARALELO, "rel_1"),
            rel("Perpendicular", "perpendicular", Accion::Perpendicular, ic::PERPENDICULAR, "rel_1"),
            rel("Igual", "igual", Accion::Igual, ic::IGUAL, "rel_1"),
            rel("Cota (ángulo o distancia)", "cota", Accion::Cota, ic::COTA, "rel_1"),
            rel("Cota (diámetro o radio)", "cota", Accion::Cota, ic::COTA, "rel_2"),
            rel("Cota horizontal (centro desde el cero)", "cota_h", Accion::CotaH, ic::COTA_H, "rel_2"),
            rel("Cota vertical (centro desde el cero)", "cota_v", Accion::CotaV, ic::COTA_V, "rel_2"),
            rel("Concéntrica", "concentrica", Accion::Concentrico, ic::CONCENTRICO, "rel_3"),
            rel("Igual", "igual", Accion::Igual, ic::IGUAL, "rel_3"),
            rel("Tangente", "tangente", Accion::Tangente, ic::TANGENTE, "rel_3"),
            rel("Tangente", "tangente", Accion::Tangente, ic::TANGENTE, "rel_4"),
            rel("Cota (del centro a la línea)", "cota", Accion::Cota, ic::COTA, "rel_4"),
            rel("Cota horizontal (centro desde la línea)", "cota_h", Accion::CotaH, ic::COTA_H, "rel_4"),
            rel("Cota vertical (centro desde la línea)", "cota_v", Accion::CotaV, ic::COTA_V, "rel_4"),
            rel("Fijar", "fijar", Accion::Fijar, ic::FIJAR, "rel_5"),
            rel("Horizontal", "horizontal", Accion::Horizontal, ic::HORIZONTAL, "rel_6"),
            rel("Vertical", "vertical", Accion::Vertical, ic::VERTICAL, "rel_6"),
            rel("Coincidente", "coincidente", Accion::Coincidente, ic::COINCIDENTE, "rel_6"),
            rel("Cota", "cota", Accion::Cota, ic::COTA, "rel_6"),
            rel("Cota horizontal", "cota_h", Accion::CotaH, ic::COTA_H, "rel_6"),
            rel("Cota vertical", "cota_v", Accion::CotaV, ic::COTA_V, "rel_6"),
            rel("Coincidente", "coincidente", Accion::Coincidente, ic::COINCIDENTE, "rel_7"),
            rel("Punto medio", "punto_medio", Accion::PuntoMedio, ic::PUNTO_MEDIO, "rel_7"),
            rel("Cota", "cota", Accion::Cota, ic::COTA, "rel_7"),
            rel("Coincidente", "coincidente", Accion::Coincidente, ic::COINCIDENTE, "rel_8"),
            rel("Cota horizontal (al centro)", "cota_h", Accion::CotaH, ic::COTA_H, "rel_8"),
            rel("Cota vertical (al centro)", "cota_v", Accion::CotaV, ic::COTA_V, "rel_8"),
            rel("Simétrica", "simetrica", Accion::Simetrico, ic::SIMETRICO, "rel_9"),
            rel("Fijar", "fijar", Accion::Fijar, ic::FIJAR, "fijar_varios"),
            o("Empalme", "empalme", D(Accion::Empalme), ic::EMPALME).ver("esquinas"),
            o("Chaflán", "chaflan", D(Accion::Chaflan), ic::CHAFLAN).ver("esquinas"),
            // Sólidos: contornos cerrados.
            CORTAR_ADENTRO.ver("contorno_con_bloque").raya(),
            CORTAR_ALREDEDOR.ver("contorno_con_bloque"),
            EXTRUIR_SALIENTE.ver("contorno_sin_bloque").raya(),
            EXTRUIR_CORTE.ver("contorno_sin_bloque"),
            o("Equidistancia", "equidistancia", D(Accion::Equidistancia), ic::EQUIDISTANCIA).ver("solo_entidades").raya(),
            // Lo que se hace con las figuras elegidas.
            o("Mover", "mover", D(Accion::Herr(Herramienta::Mover)), ic::MOVER).ver("hay_figuras").raya(),
            o("Copiar", "copiar_figuras", D(Accion::Herr(Herramienta::Copiar)), ic::COPIAR).ver("hay_figuras"),
            o("Rotar", "rotar", D(Accion::Herr(Herramienta::Rotar)), ic::ROTAR).ver("hay_figuras"),
            o("Simetría", "simetria", D(Accion::Herr(Herramienta::Espejo)), ic::ESPEJO).ver("hay_figuras"),
            o("Matriz lineal", "matriz_lineal", D(Accion::MatrizRectangular), ic::MATRIZ_RECT).ver("hay_figuras"),
            o("Matriz circular", "matriz_circular", D(Accion::Herr(Herramienta::MatrizCircular)), ic::MATRIZ_CIRC).ver("hay_figuras"),
            o("Construcción", "construccion", D(Accion::Construccion), ic::CONSTRUCCION).ver("hay_figuras"),
            o("Editar texto", "editar_texto", App(id::EDITAR_ELEGIDO), ic::TEXTO).ver("un_texto").raya(),
            BORRAR.raya(),
        ],
    },
];

const N: usize = MENUS.len();

const fn cuantas(menus: &[Menu]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < menus.len() {
        n += menus[i].ordenes.len();
        i += 1;
    }
    n
}

/// Las órdenes de todos los menús juntas.
const O: usize = cuantas(MENUS);

/// Todas las órdenes, en el orden de la tabla.
const ORDENES: [Orden; O] = {
    let mut t = [o("", "", App(0), ic::ELEGIR); O];
    let (mut n, mut i) = (0, 0);
    while i < N {
        let mut k = 0;
        while k < MENUS[i].ordenes.len() {
            t[n] = MENUS[i].ordenes[k];
            n += 1;
            k += 1;
        }
        i += 1;
    }
    t
};

/// La función de cada orden (su nombre). Uno repetido lleva siempre al mismo comando: lo dice
/// la prueba `cada_nombre_lleva_a_un_solo_comando`.
const FUNCIONES: [&str; O] = {
    let mut f = [""; O];
    let mut i = 0;
    while i < O {
        f[i] = ORDENES[i].funcion;
        i += 1;
    }
    f
};

/// Donde se declaran: una pantalla cualquiera; al abrir, la de verdad.
const PANTALLA: [Q64; 4] = [Q64(0), Q64(0), Q64(1280 << 64), Q64(800 << 64)];
/// Los textos de la app: el título de los menús y los nombres de las máquinas del taller.
const TEXTOS: [&str; 5] = ["elegido", "maquina_1", "maquina_2", "maquina_3", "maquina_4"];

/// La tabla de los menús del CAM.
pub static TABLA: Relaciones<N, O> = {
    let mut r = Relaciones::nueva();
    let mut i = 0;
    while i < N {
        let m = &MENUS[i];
        declarar(r.agregar(widget::CONTEXTUAL, m.nombre, Lugar::En(PANTALLA), ""));
        declarar(r.si(m.si));
        declarar(r.titulo_de(TEXTOS[0]));
        declarar(r.con_iconos());
        let mut k = 0;
        while k < m.ordenes.len() {
            let x = m.ordenes[k];
            let mut op = Opcion::nueva(x.texto, x.funcion);
            if !x.ver.is_empty() {
                op = op.ver(x.ver);
            }
            if x.raya {
                op = op.raya();
            }
            if !x.texto_de.is_empty() {
                op = op.texto_de(x.texto_de);
            }
            declarar(r.opcion(op));
            k += 1;
        }
        i += 1;
    }
    r
};

/// Lo que pasó al llamar al menú.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Llamado {
    /// Apareció.
    Abierto,
    /// No había nada que ofrecer ahí.
    Nada,
    /// Las órdenes no entran a lo alto en la pantalla: no apareció.
    NoEntra,
}

/// El menú del botón derecho del CAM.
pub struct MenuContextual {
    d: Director<'static, [TensorWidget; N], N, O>,
    condiciones: u128,
    titulo: TextoFijo<48>,
    /// Los nombres de las máquinas del taller (los textos de la caja «Máquina»).
    maquinas: [TextoFijo<48>; 4],
    pantalla: Rect,
}

/// Los dibujos de las órdenes, para el dibujo del catálogo.
struct Dibujos;

impl Renglones for Dibujos {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_icono(&self, e: u8, k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        if let Some(x) = orden(e, k) {
            x.icono.dibujar(s, cx, cy, lado, base, acento);
        }
    }
}

/// Las órdenes que se ven con estas condiciones (las del menú que vale, sin las que no tienen
/// su condición), en orden: lo que muestra el menú, sin abrirlo.
pub fn ordenes_con(condiciones: u128, mut f: impl FnMut(&Orden)) {
    let vale = |nombre: &str| nombre.is_empty() || CONDICIONES.iter().position(|&x| x == nombre).is_some_and(|n| condiciones & (1 << n) != 0);
    for m in MENUS.iter().filter(|m| vale(m.si)).take(1) {
        m.ordenes.iter().filter(|x| vale(x.ver)).for_each(&mut f);
    }
}

/// Los textos de la app, en el orden de [`TEXTOS`]: el título y los nombres de las máquinas.
fn textos_de<'a>(titulo: &'a TextoFijo<48>, maquinas: &'a [TextoFijo<48>; 4]) -> [&'a str; 5] {
    [titulo.como_str(), maquinas[0].como_str(), maquinas[1].como_str(), maquinas[2].como_str(), maquinas[3].como_str()]
}

/// La orden `k` del menú `e`.
fn orden(e: u8, k: usize) -> Option<&'static Orden> {
    MENUS.get(e as usize)?.ordenes.get(k)
}

impl MenuContextual {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija y la prueban las
    /// pruebas): lo dice y para.
    pub fn nuevo() -> Self {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[], pantalla: [PANTALLA[2], PANTALLA[3]] };
        let d = match Director::cargar(&TABLA, &app, core::array::from_fn(|_| TensorWidget::nuevo())) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("el menú contextual del CAM no se pudo cargar: {t}")
            }
        };
        // Los nombres de las máquinas de fábrica (las mismas que carga la app sin `maquinas.conf`).
        let mut c = Self { d, condiciones: 0, titulo: TextoFijo::vacio(), maquinas: [TextoFijo::vacio(); 4], pantalla: Rect::new(0, 0, 1280, 800) };
        let fabrica = cam_biblioteca::maquinas::Maquinas::de_fabrica();
        c.poner_maquinas(fabrica.iter().map(|m| m.nombre.como_str()));
        c
    }

    /// Los textos de la app, en el orden de [`TEXTOS`].
    fn textos(&self) -> [&str; 5] {
        textos_de(&self.titulo, &self.maquinas)
    }

    /// Los nombres de las máquinas del taller, en su orden (las que pasen de cuatro no entran:
    /// el taller no tiene más). Se miden al abrir la caja.
    pub fn poner_maquinas<'n>(&mut self, nombres: impl Iterator<Item = &'n str>) {
        self.maquinas = [TextoFijo::vacio(); 4];
        for (m, n) in self.maquinas.iter_mut().zip(nombres) {
            *m = TextoFijo::de(n);
        }
    }

    /// ¿Está a la vista?
    pub fn esta_abierto(&self) -> bool {
        self.abierto().is_some()
    }

    /// El menú a la vista.
    fn abierto(&self) -> Option<u8> {
        (0..N as u8).find(|&e| self.d.tensor(e).is_some_and(|t| t.visible()))
    }

    /// Lo esconde.
    pub fn cerrar(&mut self) {
        if self.esta_abierto() {
            self.condiciones = 0;
            // Sin ninguna condición, el que estaba a la vista se apaga y se esconde.
            self.d.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0);
        }
    }

    /// Lo llama en `p` (un clic derecho), sin salirse de `pantalla`: aparece el menú de la
    /// situación que dicen `condiciones` (bit n = la condición n de [`c`]), con `titulo` arriba.
    pub fn llamar(&mut self, p: Point2D, pantalla: Rect, condiciones: u128, titulo: &str) -> Llamado {
        if pantalla != self.pantalla {
            let lugar = |r: Rect| [Q64::de_entero(r.x as i64), Q64::de_entero(r.y as i64), Q64::de_entero(r.w as i64), Q64::de_entero(r.h as i64)];
            for e in 0..N as u8 {
                if self.d.poner_lugar(e, lugar(pantalla)).is_err() {
                    // Todos vuelven a la de antes (ahí entraban).
                    for k in 0..e {
                        let _ = self.d.poner_lugar(k, lugar(self.pantalla));
                    }
                    return Llamado::NoEntra;
                }
            }
            self.pantalla = pantalla;
        }
        self.titulo = TextoFijo::de(titulo);
        if self.d.poner_textos(&textos_de(&self.titulo, &self.maquinas)).is_err() {
            return Llamado::NoEntra;
        }
        self.condiciones = condiciones;
        let s = self.d.vuelta(&Entrada::en(p.x as i64, p.y as i64, Suceso::ClicDerecho), condiciones);
        if s.no_entra.is_some() {
            Llamado::NoEntra
        } else if self.esta_abierto() {
            Llamado::Abierto
        } else {
            Llamado::Nada
        }
    }

    /// Con el menú abierto se queda con todo: `(redibujar, comando elegido)`. Un clic afuera,
    /// Escape o el clic derecho lo esconden.
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> (bool, Option<Comando>) {
        let Some(e) = self.abierto() else { return (false, None) };
        if let Evento::MouseAuxClick(_) = ev {
            self.cerrar();
            return (true, None);
        }
        let antes = self.d.tensor(e).cloned();
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), self.condiciones);
        let cmd = s.funciones().last().map(|&f| ORDENES[f as usize].cmd);
        let enter = matches!(ev, Evento::TeclaPresionada(codigo::ENTER | codigo::KP_ENTER));
        if enter && self.esta_abierto() {
            // Enter sin nada marcado también lo cierra (como antes).
            self.cerrar();
        }
        (cmd.is_some() || antes.as_ref() != self.d.tensor(e), cmd)
    }

    /// La orden a la vista con ese texto, si la hay: su menú y su renglón.
    fn renglon_de(&self, texto: &str) -> Option<(u8, usize)> {
        let e = self.abierto()?;
        let n = self.d.tensor(e)?.entero(rustgraph_logica::tensor::c0::RENGLONES).max(0) as usize;
        let textos = self.textos();
        (0..n).find(|&k| self.d.renglon(e, k, &textos).is_some_and(|r| r.texto == texto)).map(|k| (e, k))
    }

    /// ¿Tiene a la vista una orden con ese texto?
    pub fn tiene(&self, texto: &str) -> bool {
        self.renglon_de(texto).is_some()
    }

    /// El centro de la orden con ese texto (para las pruebas).
    pub fn centro_de(&self, texto: &str) -> Option<Point2D> {
        let (e, k) = self.renglon_de(texto)?;
        let r = rustgraph_interfaz::capas::rect_de_renglon(self.d.tensor(e)?, k);
        Some(r.centro())
    }

    /// El título que se ve.
    pub fn titulo(&self) -> &str {
        self.titulo.como_str()
    }

    /// Dibuja el que está a la vista, encima de lo demás.
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        if let Some(e) = self.abierto() {
            rustgraph_interfaz::capas::dibujar_contextual(s, p, &self.d, e, &self.textos(), &Dibujos);
        }
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, [TensorWidget; N], N, O> {
        &self.d
    }
}

impl Default for MenuContextual {
    fn default() -> Self {
        Self::nuevo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_logica::Dir;
    extern crate std;

    #[test]
    fn cada_nombre_lleva_a_un_solo_comando() {
        for (i, a) in ORDENES.iter().enumerate() {
            for b in &ORDENES[..i] {
                if a.funcion == b.funcion {
                    assert!(a.cmd == b.cmd, "«{}» lleva a dos comandos", a.funcion);
                }
            }
        }
        assert_eq!(CONDICIONES[c::REL_0 as usize], "rel_0");
        assert_eq!(CONDICIONES[c::UN_TEXTO as usize], "un_texto");
        assert_eq!(CONDICIONES[c::FIJAR_VARIOS as usize], "fijar_varios");
    }

    const PANT: Rect = Rect::new(0, 0, 1280, 800);

    /// Aparece el menú de la situación, con su título, sus dibujos y solo lo que se ve; se
    /// elige con las flechas y Enter (lleva a su comando) o con un clic; Escape, el clic derecho
    /// y un clic afuera lo esconden; si no entra en la pantalla, lo dice y no aparece.
    #[test]
    fn aparece_elige_y_se_esconde() {
        use rustgraph_interfaz::capas::{dibujar_contextual, SinRenglones};
        let t = Teclado::nuevo(componentes::teclado::Distribucion::Us);
        let p = Point2D::new(300, 200);
        let mut m = MenuContextual::nuevo();
        assert!(!m.esta_abierto());
        let croquis = 1 << c::CROQUIS;
        assert_eq!(m.llamar(p, PANT, croquis, "Croquis en Arriba"), Llamado::Abierto);
        assert_eq!(m.titulo(), "Croquis en Arriba");
        assert!(m.tiene("Línea") && m.tiene("Pieza 3D") && !m.tiene("Terminar sketch") && !m.tiene("Extruir saliente"));
        // Abajo y Enter: la primera que se ve.
        let (cambio, cmd) = m.procesar(&Evento::TeclaPresionada(codigo::ABAJO), p, &t);
        assert!(cambio && cmd.is_none());
        let (_, cmd) = m.procesar(&Evento::TeclaPresionada(codigo::ENTER), p, &t);
        assert_eq!(cmd, Some(D(Accion::Herr(Herramienta::Linea))));
        assert!(!m.esta_abierto());
        // Con un clic, la que está ahí; con material y un contorno, las de cortar.
        let con = croquis | 1 << c::CON_BLOQUE | 1 << c::BLOQUE_Y_CONTORNO;
        assert_eq!(m.llamar(p, PANT, con, "Croquis"), Llamado::Abierto);
        assert!(m.tiene("Terminar sketch") && m.tiene("Cortar adentro") && !m.tiene("Extruir saliente"));
        let x = m.centro_de("Cortar alrededor").unwrap();
        m.procesar(&Evento::MouseMove(x), x, &t);
        assert_eq!(m.procesar(&Evento::MouseClick(x), x, &t).1, Some(D(Accion::Extruir)));
        assert!(!m.esta_abierto());
        // Escape, el clic derecho y un clic afuera lo esconden sin elegir nada.
        for ev in [Evento::TeclaPresionada(codigo::ESC), Evento::MouseAuxClick(p), Evento::MouseClick(Point2D::new(5, 5))] {
            assert_eq!(m.llamar(p, PANT, croquis, "Croquis"), Llamado::Abierto);
            assert_eq!(m.procesar(&ev, Point2D::new(5, 5), &t).1, None);
            assert!(!m.esta_abierto(), "{ev:?}");
        }
        // Sin ninguna situación, nada.
        assert_eq!(m.llamar(p, PANT, 0, ""), Llamado::Nada);
        // Los dibujos los hace el CAM: se ven.
        assert_eq!(m.llamar(p, PANT, croquis, "Croquis"), Llamado::Abierto);
        let pintar = |f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
            f(&s);
            px
        };
        let pa = Paleta::oscura();
        let e = m.abierto().unwrap();
        let con_dibujos = pintar(&|s| m.dibujar(s, &pa));
        let sin = pintar(&|s| dibujar_contextual(s, &pa, m.director(), e, &["Croquis"], &SinRenglones));
        assert!(con_dibujos != sin, "lleva sus dibujos");
        // Una pantalla chica: no entra, y lo dice.
        m.cerrar();
        assert_eq!(m.llamar(Point2D::new(10, 10), Rect::new(0, 0, 800, 120), croquis, "Croquis"), Llamado::NoEntra);
        assert!(!m.esta_abierto());
        for e in 0..N as u8 {
            let z = m.director().tensor(e).unwrap().rect(Dir::c0(rustgraph_logica::tensor::c0::LLAMADA_X)).map(|v| v.piso());
            assert_eq!(z, [0, 0, 1280, 800], "todos siguen en la de antes");
        }
        assert_eq!(m.llamar(p, PANT, croquis, "Croquis"), Llamado::Abierto, "en la de siempre, sí");
    }

    /// Las relaciones del menú son las del panel, clase por clase y en el mismo orden.
    #[test]
    fn las_relaciones_son_las_del_panel() {
        let elementos = MENUS.iter().find(|m| m.nombre == "Elementos").unwrap();
        for k in 0..10u8 {
            let caso = CONDICIONES[(c::REL_0 + k as u32) as usize];
            let menu: std::vec::Vec<(&str, Comando)> = elementos.ordenes.iter().filter(|x| x.ver == caso).map(|x| (x.texto, x.cmd)).collect();
            let mut panel = std::vec::Vec::new();
            crate::diseno::Diseno::relaciones_de_clase(k, |a, t, _| panel.push((t, Comando::Diseno(a))));
            assert!(!panel.is_empty(), "la clase {k} tiene relaciones");
            assert!(menu == panel, "clase {k}: {menu:?} y {panel:?}");
        }
        assert!(elementos.ordenes.iter().any(|x| x.ver == "fijar_varios" && x.cmd == Comando::Diseno(Accion::Fijar)));
    }
}
