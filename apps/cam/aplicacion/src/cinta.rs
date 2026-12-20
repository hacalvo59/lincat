//! Cinta de comandos: botones con
//! ícono y texto agrupados en pestañas (Croquis, Pieza, Proceso, Simulación),
//! más dos barras chicas: la de acceso rápido (en la barra de menú) y la
//! flotante de la vista (encuadrar y orientaciones).

use crate::diseno::{Accion, Herramienta};
use crate::iconos::{self as ic, Ico};
use crate::id;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use motor::{Point2D, Rect};
use motor::q64::Q64;
use rustgraph_catalogo::{variante, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{declarar, Aplicacion, Dir, Director, Entrada, Lugar, Relaciones, Suceso, TensorWidget};
use rustgraph_render::{Capa, Estilo, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Alto de la franja de botones.
pub const ALTO_BOTONES: u32 = 70;
/// Alto de la fila de pestañas (debajo de los botones).
pub const ALTO_PESTANAS: u32 = 24;
/// Alto total de la cinta.
pub const ALTO_CINTA: u32 = ALTO_BOTONES + ALTO_PESTANAS;


/// Lo que hace un botón: una acción del diseño o un comando de la app.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Comando {
    Diseno(Accion),
    App(u16),
    /// Quitar esa restricción del sketch (desde su panel).
    QuitarRestriccion(u16),
}

/// Botón de la cinta.
pub struct Boton {
    pub cmd: Comando,
    pub texto: &'static str,
    /// Ayuda que aparece bajo el puntero (con el atajo).
    pub ayuda: &'static str,
    pub icono: Ico,
}

const fn b(cmd: Comando, texto: &'static str, ayuda: &'static str, icono: Ico) -> Boton {
    Boton { cmd, texto, ayuda, icono }
}
const fn h(x: Herramienta) -> Comando {
    Comando::Diseno(Accion::Herr(x))
}
const fn a(x: Accion) -> Comando {
    Comando::Diseno(x)
}
const fn c(x: u16) -> Comando {
    Comando::App(x)
}

/// Grupo: botones grandes (ícono arriba, texto abajo) o chicos (en columnas de tres).
pub struct Grupo {
    pub grande: bool,
    pub botones: &'static [Boton],
}

pub struct Pestana {
    pub titulo: &'static str,
    pub grupos: &'static [Grupo],
}

const MATERIAL: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::NUEVO_DISENO), "Nuevo", "Trabajo nuevo: otro bloque de material", ic::NUEVO),
            b(c(id::MATERIAL), "Material", "Qué material es y sus medidas", ic::CUERPO),
            b(c(id::NUEVO_SKETCH), "Sketch", "Dibujar en una cara: elegí la cara antes o después", ic::CROQUIS_CARA),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::ABRIR_DISENO), "Abrir / DXF", "Abrir un trabajo, o un DXF como trabajo nuevo", ic::ABRIR),
            b(c(id::GUARDAR_DISENO), "Guardar", "Guardar el trabajo (.croquis)", ic::GUARDAR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::VISTA_3D), "Bloque 3D", "Ver el bloque o volver al sketch", ic::PIEZA),
            b(c(id::PROPIEDADES_FISICAS), "Propiedades", "Masa y volumen de lo que queda", ic::MASA),
        ],
    },
];

// Las restricciones no van en la cinta: salen con lo elegido (botón derecho y,
// después, su panel).
const SKETCH: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[b(c(id::TERMINAR_SKETCH), "Terminar", "Salir del sketch al bloque (Esc)", ic::ACEPTAR)],
    },
    Grupo {
        grande: true,
        botones: &[
            b(a(Accion::CortarExtrusion), "Cortar adentro", "Quitar lo de adentro del contorno: agujero, rebaje (N)", ic::CORTAR),
            b(a(Accion::Extruir), "Cortar alrededor", "Quitar lo de alrededor del contorno: recorte, relieve (B)", ic::ALREDEDOR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(h(Herramienta::Seleccionar), "Elegir", "Elegir (S): figuras, áreas o ventana", ic::ELEGIR),
            b(h(Herramienta::Linea), "Línea", "Línea (L)", ic::LINEA),
            b(h(Herramienta::Rectangulo), "Rectángulo", "Rectángulo (R)", ic::RECTANGULO),
            b(h(Herramienta::Circulo), "Círculo", "Círculo (C)", ic::CIRCULO),
            b(h(Herramienta::Arco), "Arco", "Arco por centro (A)", ic::ARCO),
            b(h(Herramienta::Punto), "Punto", "Punto o agujero (P)", ic::PUNTO),
            b(h(Herramienta::Texto), "Texto", "Texto para grabar (Q)", ic::TEXTO),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(h(Herramienta::Recortar), "Recortar", "Recortar entidades (K)", ic::RECORTAR),
            b(a(Accion::Empalme), "Empalme", "Redondear las esquinas elegidas (G)", ic::EMPALME),
            b(a(Accion::Chaflan), "Chaflán", "Chaflán en las esquinas elegidas (J)", ic::CHAFLAN),
            b(a(Accion::Equidistancia), "Equidistancia", "Copia equidistante de lo elegido (U)", ic::EQUIDISTANCIA),
            b(a(Accion::Construccion), "Construcción", "Pasar lo elegido a geometría de construcción (X)", ic::CONSTRUCCION),
            b(a(Accion::Borrar), "Borrar", "Borrar lo elegido (Supr)", ic::BORRAR),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(h(Herramienta::Mover), "Mover", "Mover lo elegido (W)", ic::MOVER),
            b(h(Herramienta::Copiar), "Copiar", "Copiar lo elegido", ic::COPIAR),
            b(h(Herramienta::Rotar), "Rotar", "Rotar lo elegido (Y)", ic::ROTAR),
            b(h(Herramienta::Espejo), "Simetría", "Copia reflejada de lo elegido (I)", ic::ESPEJO),
            b(a(Accion::MatrizRectangular), "Matriz lineal", "Matriz rectangular de lo elegido", ic::MATRIZ_RECT),
            b(h(Herramienta::MatrizCircular), "Matriz circular", "Matriz circular de lo elegido", ic::MATRIZ_CIRC),
        ],
    },
    Grupo {
        grande: false,
        botones: &[
            b(a(Accion::Cota), "Cota", "Cota inteligente (D)", ic::COTA),
            b(a(Accion::CotaH), "Cota horiz.", "Cota horizontal", ic::COTA_H),
            b(a(Accion::CotaV), "Cota vert.", "Cota vertical", ic::COTA_V),
        ],
    },
];

const MAQUINADO: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(a(Accion::CortarExtrusion), "Cortar adentro", "Quitar lo de adentro del contorno: agujero, rebaje (N)", ic::CORTAR),
            b(a(Accion::Extruir), "Cortar alrededor", "Quitar lo de alrededor del contorno: recorte, relieve (B)", ic::ALREDEDOR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::REDONDEO), "Redondeo", "Redondear las aristas elegidas en el bloque", ic::EMPALME),
            b(c(id::CHAFLAN_3D), "Chaflán", "Chaflán en las aristas elegidas en el bloque", ic::CHAFLAN),
        ],
    },
    Grupo {
        grande: true,
        botones: &[b(c(id::NUEVO_SKETCH), "Sketch", "Dibujar en una cara: elegí la cara antes o después", ic::CROQUIS_CARA)],
    },
];

const MAQUINA: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::MAQUINA_FRESADORA), "Fresadora", "Máquina: fresadora (crea el grupo de máquina)", ic::MAQUINA),
            b(c(id::MAQUINA_ROUTER), "Router", "Máquina: router", ic::MAQUINA),
        ],
    },
    Grupo {
        grande: true,
        botones: &[b(c(id::PLANEADO), "Planeado", "Operación nueva: planear la cara de arriba del material", ic::CUERPO)],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::GESTOR_TRAYECTORIAS), "Trayectorias", "Gestor de trayectorias (Alt+O)", ic::TRAYECTORIAS),
            b(c(id::REPRODUCIR), "Backplot", "Ver el recorrido", ic::BACKPLOT),
            b(c(id::VERIFICAR), "Verify", "Simular con material y verificar", ic::VERIFICAR),
            b(c(id::POST), "Post", "Generar el G-code y guardarlo", ic::POST),
        ],
    },
];

const PROCESO: &[Grupo] = &[
    Grupo {
        grande: true,
        botones: &[
            b(c(id::PROCESO), "Proceso", "Operaciones, material y setup (Ctrl+P)", ic::PROCESO),
            b(c(id::HERRAMIENTAS), "Herramientas", "Biblioteca de herramientas", ic::HERRAMIENTAS),
            b(c(id::GENERAR), "G-code", "Generar el G-code", ic::GENERAR),
        ],
    },
    Grupo {
        grande: true,
        botones: &[
            b(c(id::IMPORTAR_DXF), "Importar DXF", "Importar un dibujo DXF (Ctrl+I)", ic::IMPORTAR),
            b(c(id::EXPORTAR_USB), "A USB", "Exportar el programa a un USB", ic::USB),
            b(c(id::ENVIAR_RED), "A la CNC", "Enviar el programa a la CNC por red", ic::RED),
        ],
    },
];

const SIMULACION: &[Grupo] = &[Grupo {
    grande: true,
    botones: &[
        b(c(id::REPRODUCIR), "Simular", "Reproducir o pausar", ic::REPRODUCIR),
        b(c(id::PASO), "Paso", "Avanzar un movimiento", ic::PASO),
        b(c(id::DETENER), "Detener", "Detener y volver al inicio", ic::DETENER),
        b(c(id::AL_INICIO), "Al inicio", "Volver al inicio sin detener", ic::AL_INICIO),
        b(c(id::VER_MATERIAL), "Material", "Ver el material que se va cortando, o el recorrido en líneas", ic::VISTA_SOLIDO),
        b(c(id::VERIFICAR), "Verificar", "Correr el programa entero y marcar los choques en rojo", ic::ACEPTAR),
    ],
}];

pub const PESTANAS: &[Pestana] = &[
    Pestana { titulo: "Material", grupos: MATERIAL },
    Pestana { titulo: "Sketch", grupos: SKETCH },
    Pestana { titulo: "Maquinado", grupos: MAQUINADO },
    Pestana { titulo: "Máquina", grupos: MAQUINA },
    Pestana { titulo: "Simulación", grupos: SIMULACION },
    Pestana { titulo: "G-code", grupos: PROCESO },
];

pub const PESTANA_MATERIAL: usize = 0;
pub const PESTANA_SKETCH: usize = 1;
pub const PESTANA_MAQUINADO: usize = 2;
pub const PESTANA_MAQUINA: usize = 3;
/// Índice de la pestaña Simulación (la app la elige al pasar al programa).
pub const PESTANA_SIMULACION: usize = 4;

/// Rectángulo con sombra suave para ayudas y barras flotantes.
pub(crate) fn caja_flotante(s: &Surface, r: Rect, radio: u32, p: &Paleta) {
    let fondo = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 14) } else { p.vista };
    let e = Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 3, blur: 10, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 150 } else { 60 } }, NORMAL)
        .con(Capa::Relleno(Pintura::Solido(fondo)), NORMAL)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: rustgraph_render::Lado::Dentro }, NORMAL);
    s.pintar_estilo(r, radio, &e, NORMAL);
}

/// Ayuda bajo un rectángulo, sin salirse de la pantalla.
pub fn dibujar_ayuda_en(s: &Surface, p: &Paleta, debajo_de: Rect, texto: &str) {
    if texto.is_empty() {
        return;
    }
    let w = ancho_texto_con(texto, &Fuente::PEQUENA) + 16;
    let sb = s.bounds();
    let x = debajo_de.x.min(sb.right() as i32 - w as i32 - 4).max(4);
    let r = Rect::new(x, debajo_de.bottom() as i32 + 6, w, 24);
    caja_flotante(s, r, 6, p);
    dibujar_texto_con(s, r.x + 8, r.y + 4, texto, &Fuente::PEQUENA, p.texto);
}

// ── La cinta, del catálogo ───────────────────────────────────────────

/// Cuántas pestañas tiene la cinta.
const NP: usize = PESTANAS.len();

/// Las filas de la tabla y los botones: la fila de las pestañas y cada pestaña; por pestaña,
/// su franja, una raya entre grupos y sus botones (los chicos, de a tres en una columna).
const fn contar() -> (usize, usize) {
    let (mut n, mut nb) = (1 + NP, 0);
    let mut k = 0;
    while k < NP {
        let gs = PESTANAS[k].grupos;
        n += 1;
        let mut g = 0;
        while g < gs.len() {
            if g > 0 {
                n += 1;
            }
            let l = gs[g].botones.len();
            nb += l;
            n += l;
            if !gs[g].grande {
                n += l.div_ceil(3);
            }
            g += 1;
        }
        k += 1;
    }
    (n, nb)
}

/// Las filas de la tabla: los tensores que toma la cinta de la reserva de `main`.
pub const TENSORES: usize = contar().0;
const N: usize = TENSORES;
/// Los botones de todas las pestañas.
const NB: usize = contar().1;
/// Sin botón.
const NINGUNO: u8 = u8::MAX;

/// La función y la condición de cada pestaña.
const NOMBRES: [&str; NP] = ["pestana_0", "pestana_1", "pestana_2", "pestana_3", "pestana_4", "pestana_5"];

/// Donde se declara la cinta (la pantalla más ancha que se espera); en marcha, la de verdad.
const ANCHO: i64 = 1920;
const LUGAR_PESTANAS: [Q64; 4] = [Q64(0), Q64((ALTO_BOTONES as i128) << 64), Q64((ANCHO as i128) << 64), Q64((ALTO_PESTANAS as i128) << 64)];
const LUGAR_BOTONES: [Q64; 4] = [Q64(0), Q64(0), Q64((ANCHO as i128) << 64), Q64((ALTO_BOTONES as i128) << 64)];

const fn dentro(de: u8) -> Lugar {
    Lugar::Dentro { de, ancho: Q64(0), alto: Q64(0) }
}

const RELLENO: Boton = b(c(0), "", "", ic::ELEGIR);

/// La tabla de la cinta y de dónde sale cada fila.
struct Armado {
    rel: Relaciones<N, 0>,
    /// El botón (de [`BOTONES`]) de cada fila, o [`NINGUNO`].
    boton_de: [u8; N],
    /// La fila de cada botón y su pestaña.
    fila_de: [u8; NB],
    pestana_de: [u8; NB],
    /// Las franjas de botones, una por pestaña.
    franja: [u8; NP],
    botones: [&'static Boton; NB],
}

const ARMADO: Armado = {
    let mut r = Relaciones::nueva();
    let mut boton_de = [NINGUNO; N];
    let mut fila_de = [0u8; NB];
    let mut pestana_de = [0u8; NB];
    let mut franja = [0u8; NP];
    let mut botones = [&RELLENO; NB];
    let fila = declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En(LUGAR_PESTANAS), ""));
    declarar(r.variante(variante::PESTANA));
    let mut k = 0;
    while k < NP {
        declarar(r.agregar(widget::HERRAMIENTA, PESTANAS[k].titulo, dentro(fila), NOMBRES[k]));
        declarar(r.variante(variante::PESTANA));
        declarar(r.activo_si(NOMBRES[k]));
        k += 1;
    }
    let mut nb = 0;
    k = 0;
    while k < NP {
        let f = declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En(LUGAR_BOTONES), ""));
        declarar(r.ver(NOMBRES[k]));
        franja[k] = f;
        let gs = PESTANAS[k].grupos;
        let mut g = 0;
        while g < gs.len() {
            if g > 0 {
                declarar(r.agregar(widget::SEPARADOR, "", dentro(f), ""));
            }
            let bs = gs[g].botones;
            let mut i = 0;
            let mut columna = f;
            while i < bs.len() {
                if !gs[g].grande && i % 3 == 0 {
                    columna = declarar(r.agregar(widget::COLUMNA, "", dentro(f), ""));
                }
                let bt = &bs[i];
                let e = declarar(r.agregar(widget::HERRAMIENTA, bt.texto, dentro(columna), bt.ayuda));
                declarar(r.variante(if gs[g].grande { variante::GRANDE } else { variante::CHICA }));
                declarar(r.ayuda(bt.ayuda));
                declarar(r.activo_si(bt.ayuda));
                boton_de[e as usize] = nb as u8;
                fila_de[nb] = e;
                pestana_de[nb] = k as u8;
                botones[nb] = bt;
                nb += 1;
                i += 1;
            }
            g += 1;
        }
        k += 1;
    }
    Armado { rel: r, boton_de, fila_de, pestana_de, franja, botones }
};

/// La tabla de la cinta del CAM.
pub static TABLA: Relaciones<N, 0> = ARMADO.rel;
static BOTON_DE: [u8; N] = ARMADO.boton_de;
static FILA_DE: [u8; NB] = ARMADO.fila_de;
static PESTANA_DE: [u8; NB] = ARMADO.pestana_de;
static FRANJA: [u8; NP] = ARMADO.franja;
/// Todos los botones, en el orden de la tabla.
static BOTONES: [&Boton; NB] = ARMADO.botones;

/// Las funciones y las condiciones (la misma lista): las de las pestañas y, después, la de cada
/// botón (su ayuda). El mismo nombre lleva siempre al mismo comando: lo dice la prueba
/// `cada_nombre_lleva_a_un_solo_comando`.
const NOMBRES_TODOS: [&str; NP + NB] = {
    let mut t = [""; NP + NB];
    let mut i = 0;
    while i < NP {
        t[i] = NOMBRES[i];
        i += 1;
    }
    while i < NP + NB {
        t[i] = ARMADO.botones[i - NP].ayuda;
        i += 1;
    }
    t
};

/// Las condiciones de la vuelta: la pestaña elegida y los botones que `activo` dice
/// encendidos (la herramienta en uso, la vista 3D…).
pub fn activos(activo: impl Fn(Comando) -> bool) -> u128 {
    BOTONES.iter().enumerate().filter(|(_, bt)| activo(bt.cmd)).fold(0, |m, (i, _)| m | 1 << (NP + i))
}

/// Los dibujos de los botones, para el dibujo del catálogo.
struct Dibujos;

impl Renglones for Dibujos {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_icono(&self, e: u8, _k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        if let Some(&i) = BOTON_DE.get(e as usize).filter(|&&i| i != NINGUNO) {
            BOTONES[i as usize].icono.dibujar(s, cx, cy, lado, base, acento);
        }
    }
}

fn lugar(r: Rect) -> [Q64; 4] {
    [Q64::de_entero(r.x as i64), Q64::de_entero(r.y as i64), Q64::de_entero(r.w as i64), Q64::de_entero(r.h as i64)]
}

/// La cinta de comandos: las pestañas y la franja de botones de la elegida, del catálogo.
pub struct Cinta<'a> {
    /// La pestaña elegida (la app la cambia para acompañar lo que se hace).
    pub pestana: usize,
    d: Director<'static, &'a mut [TensorWidget], N, 0>,
    /// Dónde están ahora los botones y las pestañas.
    area: Rect,
    area_pestanas: Rect,
    /// Lo de la pestaña elegida no entra a lo ancho: se ve cortado a la derecha.
    recortada: bool,
    /// Ya se dijo que no entra.
    avisada: bool,
    puntero: Point2D,
}

impl<'a> Cinta<'a> {
    /// Carga la tabla en `tensores` (al menos [`TENSORES`]). Si no carga es una falla del
    /// programa (la tabla es fija y la prueban las pruebas): lo dice y para.
    pub fn nueva(tensores: &'a mut [TensorWidget]) -> Self {
        let app = Aplicacion { funciones: &NOMBRES_TODOS, condiciones: &NOMBRES_TODOS, textos: &[], paneles: &[], pantalla: [Q64::de_entero(ANCHO), Q64::de_entero(800)] };
        let d = match Director::cargar(&TABLA, &app, tensores) {
            Ok(d) => d,
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la cinta del CAM no se pudo cargar: {t}")
            }
        };
        let cero = Rect::new(0, 0, 0, 0);
        Self { pestana: PESTANA_MATERIAL, d, area: cero, area_pestanas: cero, recortada: false, avisada: false, puntero: Point2D::new(-1, -1) }
    }

    /// Pone la cinta en su lugar. Si los botones de una pestaña no entran a lo ancho, esa
    /// franja queda del ancho con que se declaró (se ve cortada, como en una pantalla chica)
    /// y [`Cinta::recortada`] lo dice.
    fn ubicar(&mut self, area: Rect, pestanas: Rect) {
        if area == self.area && pestanas == self.area_pestanas {
            return;
        }
        self.area = area;
        self.area_pestanas = pestanas;
        let mut recortada = self.d.poner_lugar(0, lugar(pestanas)).is_err();
        if recortada {
            let _ = self.d.poner_lugar(0, lugar(Rect::new(pestanas.x, pestanas.y, ANCHO as u32, pestanas.h)));
        }
        let franja = Rect::new(area.x, area.y, area.w, ALTO_BOTONES);
        for &f in FRANJA.iter() {
            if self.d.poner_lugar(f, lugar(franja)).is_err() {
                recortada = true;
                let _ = self.d.poner_lugar(f, lugar(Rect::new(franja.x, franja.y, (ANCHO as u32).max(franja.w), franja.h)));
            }
        }
        self.recortada = recortada;
    }

    /// ¿Hay botones que no entran a lo ancho de la pantalla?
    pub fn recortada(&self) -> bool {
        self.recortada
    }

    /// `true` la primera vez que hay botones que no entran (para decirlo una sola vez).
    pub fn recien_recortada(&mut self) -> bool {
        let nueva = self.recortada && !self.avisada;
        self.avisada |= self.recortada;
        nueva
    }

    fn condiciones(&self, activos: u128) -> u128 {
        activos | 1 << self.pestana.min(NP - 1)
    }

    /// Lo que se ve de cada fila: su estado y si está a la vista.
    fn foto(&self) -> [u128; N] {
        core::array::from_fn(|e| self.d.tensor(e as u8).map_or(0, |t| t.bits(c0::ESTADO) as u128 | (t.visible() as u128) << 127))
    }

    /// `(redibujar, comando)`. `area`: los botones; `pestanas`: su fila; `activos`: lo de
    /// [`activos`]. Un clic en una pestaña la elige.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, pestanas: Rect, activos: u128) -> (bool, Option<Comando>) {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return (false, None),
        };
        self.puntero = p;
        self.ubicar(area, pestanas);
        let antes = self.foto();
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), self.condiciones(activos));
        let mut cmd = None;
        for &f in s.funciones() {
            let f = f as usize;
            if f < NP {
                self.pestana = f;
            } else if let Some(bt) = BOTONES.get(f - NP) {
                cmd = Some(bt.cmd);
            }
        }
        if !s.funciones().is_empty() {
            // La pestaña nueva se ve ya.
            self.d.vuelta(&Entrada::en(p.x as i64, p.y as i64, Suceso::Nada), self.condiciones(activos));
        }
        (antes != self.foto() || cmd.is_some(), cmd)
    }

    /// Dibuja las pestañas y la franja de la elegida; `activos`: lo de [`activos`].
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, pestanas: Rect, activos: u128) {
        self.ubicar(area, pestanas);
        let q = self.puntero;
        self.d.vuelta(&Entrada::en(q.x as i64, q.y as i64, Suceso::Nada), self.condiciones(activos));
        s.fill_rect(area, p.fondo);
        let sv = s.con_recorte(Rect::new(area.x, area.y, area.w, ALTO_BOTONES));
        rustgraph_interfaz::capas::dibujar_widgets_con(&sv, p, &self.d, &[], &Dibujos);
        let sp = s.con_recorte(pestanas);
        rustgraph_interfaz::capas::dibujar_widgets_con(&sp, p, &self.d, &[], &Dibujos);
    }

    /// Ayuda del botón bajo el puntero (llamar al final, queda encima).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &[]);
    }

    fn rect_fila(&self, e: u8) -> Option<Rect> {
        let t = self.d.tensor(e)?;
        let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        Some(Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32))
    }

    /// Dónde está el botón de `cmd` en la pestaña elegida.
    pub fn rect_comando(&self, cmd: Comando) -> Option<Rect> {
        let i = (0..NB).find(|&i| PESTANA_DE[i] as usize == self.pestana && BOTONES[i].cmd == cmd)?;
        self.rect_fila(FILA_DE[i])
    }

    /// Dónde está la pestaña `i`.
    pub fn rect_pestana(&self, i: usize) -> Rect {
        if i >= NP {
            return Rect::new(0, 0, 0, 0);
        }
        self.rect_fila(1 + i as u8).unwrap_or(Rect::new(0, 0, 0, 0))
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, &'a mut [TensorWidget], N, 0> {
        &self.d
    }
}

// ── Barras chicas de íconos ──────────────────────────────────────────

/// Botón de una barra chica: ícono, comando de la app y ayuda. `id` 0 = separador.
pub struct BotonChico {
    pub icono: Ico,
    pub id: u16,
    pub ayuda: &'static str,
}

pub const fn bc(icono: Ico, id: u16, ayuda: &'static str) -> BotonChico {
    BotonChico { icono, id, ayuda }
}
pub const SEPARADOR: BotonChico = BotonChico { icono: ic::BORRAR, id: 0, ayuda: "" };

/// Barra de íconos chicos: la de acceso rápido o la flotante de la vista.
pub struct BarraChica {
    botones: &'static [BotonChico],
    /// Esquina de la barra (la fija quien la dibuja).
    origen: Point2D,
    lado: i32,
    flotante: bool,
    hover: Option<usize>,
    presionado: Option<usize>,
}

impl BarraChica {
    pub const fn nueva(botones: &'static [BotonChico], lado: i32, flotante: bool) -> Self {
        Self { botones, origen: Point2D { x: 0, y: 0 }, lado, flotante, hover: None, presionado: None }
    }

    /// Ancho total de la barra.
    pub fn ancho(&self) -> u32 {
        let pad = if self.flotante { 8 } else { 0 };
        (self.botones.iter().map(|b| if b.id == 0 { 9 } else { self.lado + 2 }).sum::<i32>() + pad) as u32
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.origen.x, self.origen.y, self.ancho(), self.lado as u32 + if self.flotante { 8 } else { 0 })
    }

    /// Ubica la barra con su esquina en `p`.
    pub fn ubicar(&mut self, p: Point2D) {
        self.origen = p;
    }

    fn rect_boton(&self, i: usize) -> Rect {
        let pad = if self.flotante { 4 } else { 0 };
        let mut x = self.origen.x + pad;
        for (k, b) in self.botones.iter().enumerate() {
            let w = if b.id == 0 { 9 } else { self.lado + 2 };
            if k == i {
                return Rect::new(x, self.origen.y + pad, if b.id == 0 { 1 } else { self.lado as u32 }, self.lado as u32);
            }
            x += w;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn boton_en(&self, p: Point2D) -> Option<usize> {
        (0..self.botones.len()).find(|&i| self.botones[i].id != 0 && self.rect_boton(i).contains(p))
    }

    /// `(redibujar, id)`. Un clic sobre la barra (aunque no en un botón) la usa igual.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<u16>, bool) {
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None, false)
            }
            Evento::MouseClick(p) => {
                self.presionado = self.boton_en(p);
                (self.presionado.is_some(), None, self.rect().contains(p))
            }
            Evento::MouseSuelto(p) => {
                let antes = self.presionado.take();
                let id = antes.filter(|&i| self.boton_en(p) == Some(i)).map(|i| self.botones[i].id);
                (antes.is_some(), id, antes.is_some())
            }
            _ => (false, None, false),
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, activo: impl Fn(u16) -> bool) {
        if self.flotante {
            caja_flotante(s, self.rect(), 8, p);
        }
        for (i, b) in self.botones.iter().enumerate() {
            let r = self.rect_boton(i);
            if b.id == 0 {
                s.fill_rect(Rect::new(r.x + 4, r.y + 4, 1, r.h.saturating_sub(8)), p.borde());
                continue;
            }
            let encendido = activo(b.id);
            let fondo = if self.presionado == Some(i) {
                Some(p.control_presionado())
            } else if encendido {
                Some(mezclar(p.acento, p.fondo, 90))
            } else if self.hover == Some(i) {
                Some(p.control_hover())
            } else {
                None
            };
            if let Some(f) = fondo {
                s.fill_rounded_rect(r, 6, f);
            }
            let lado = (self.lado as u32).saturating_sub(8).max(12);
            b.icono.dibujar(s, r.centro().x, r.centro().y, lado, p.texto, p.acento);
        }
    }

    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        if let (Some(i), None) = (self.hover, self.presionado) {
            dibujar_ayuda_en(s, p, self.rect_boton(i), self.botones[i].ayuda);
        }
    }
}

/// Acceso rápido, en la barra de menú.
pub const RAPIDA: &[BotonChico] = &[
    bc(ic::NUEVO, id::NUEVO, "Nuevo (Ctrl+N)"),
    bc(ic::ABRIR, id::ABRIR, "Abrir (Ctrl+O)"),
    bc(ic::GUARDAR, id::GUARDAR, "Guardar (Ctrl+S)"),
    SEPARADOR,
    bc(ic::DESHACER, id::DESHACER, "Deshacer (Ctrl+Z)"),
    bc(ic::REHACER, id::REHACER, "Rehacer (Ctrl+Y)"),
];

/// Barra flotante de la vista del modelo.
pub const VISTA_MODELO: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frontal"),
    bc(ic::LATERAL, id::LATERAL, "Lateral"),
    SEPARADOR,
    bc(ic::VISTA_SOLIDO, id::ESTILO_SOLIDO, "Sólido (sombreado con aristas)"),
    bc(ic::VISTA_TRANSPARENTE, id::ESTILO_TRANSPARENTE, "Transparente (se ve lo de atrás)"),
    bc(ic::VISTA_ALAMBRE, id::ESTILO_ALAMBRE, "Alambre (solo aristas)"),
    SEPARADOR,
    bc(ic::CROQUIS, id::VER_CROQUIS, "Volver al croquis"),
];

/// Barra flotante de la vista del programa.
pub const VISTA_PROGRAMA: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frontal"),
    bc(ic::LATERAL, id::LATERAL, "Lateral"),
];

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    fn tensores() -> &'static mut [TensorWidget] {
        Vec::leak(vec![TensorWidget::nuevo(); TENSORES])
    }

    const AREA: Rect = Rect::new(0, 30, 1280, ALTO_BOTONES);
    const PESTANAS_R: Rect = Rect::new(0, 130, 1280, ALTO_PESTANAS);

    fn clic(c: &mut Cinta, p: Point2D, activos: u128) -> Option<Comando> {
        c.procesar(&Evento::MouseClick(p), AREA, PESTANAS_R, activos);
        c.procesar(&Evento::MouseSuelto(p), AREA, PESTANAS_R, activos).1
    }

    #[test]
    fn cada_nombre_lleva_a_un_solo_comando() {
        for (i, a) in BOTONES.iter().enumerate() {
            assert!(!a.ayuda.is_empty(), "«{}» sin ayuda", a.texto);
            for b in &BOTONES[..i] {
                if a.ayuda == b.ayuda {
                    assert!(a.cmd == b.cmd, "«{}» lleva a dos comandos", a.ayuda);
                }
            }
            assert!(!NOMBRES.contains(&a.ayuda));
        }
        assert!(NP + NB <= 128, "las condiciones entran en la vuelta");
    }

    /// Las pestañas en su fila y los botones de la elegida en su franja, de izquierda a
    /// derecha y en el orden de la tabla; un clic en una pestaña la elige y uno en un botón da
    /// su comando; el puntero encima pide dibujar una vez; lo de otra pestaña no está.
    #[test]
    fn acomoda_elige_y_da_su_comando() {
        let mut c = Cinta::nueva(tensores());
        c.procesar(&Evento::MouseMove(Point2D::new(1000, 400)), AREA, PESTANAS_R, 0);
        assert!(!c.recortada(), "en 1280 entra todo");
        let mut x = 0;
        for i in 0..NP {
            let r = c.rect_pestana(i);
            assert!(r.x >= x && r.y == PESTANAS_R.y && r.h == ALTO_PESTANAS - 1, "pestaña {i}: {r:?}");
            x = r.right() as i32;
        }
        for k in 0..NP {
            c.pestana = k;
            let mut fin = 0;
            for (i, bt) in BOTONES.iter().enumerate().filter(|(i, _)| PESTANA_DE[*i] as usize == k) {
                let r = c.rect_comando(bt.cmd).expect("a la vista");
                assert!(AREA.contains(Point2D::new(r.x, r.y)) && r.bottom() <= AREA.bottom(), "«{}»: {r:?}", bt.texto);
                // Un botón repetido en la pestaña se encuentra en su primer lugar.
                if (0..i).all(|j| PESTANA_DE[j] as usize != k || BOTONES[j].cmd != bt.cmd) {
                    assert!(r.x >= fin || r.y > AREA.y + 10, "«{}» en orden", bt.texto);
                    fin = fin.max(r.x);
                }
            }
        }
        // La línea es del sketch: en el material no está.
        c.pestana = PESTANA_MATERIAL;
        let linea = Comando::Diseno(Accion::Herr(Herramienta::Linea));
        assert!(c.rect_comando(linea).is_none());
        // Un clic en «Sketch» la elige; y en «Línea», su comando.
        let sk = c.rect_pestana(PESTANA_SKETCH).centro();
        assert_eq!(clic(&mut c, sk, 0), None);
        assert_eq!(c.pestana, PESTANA_SKETCH);
        let r = c.rect_comando(linea).unwrap();
        assert_eq!(clic(&mut c, r.centro(), 0), Some(linea));
        // Encima: dibujar una vez; quieto, no.
        let p = Point2D::new(r.x + 2, r.y + 2);
        c.procesar(&Evento::MouseMove(Point2D::new(1200, 400)), AREA, PESTANAS_R, 0);
        assert!(c.procesar(&Evento::MouseMove(p), AREA, PESTANAS_R, 0).0);
        assert!(!c.procesar(&Evento::MouseMove(Point2D::new(p.x + 1, p.y)), AREA, PESTANAS_R, 0).0);
        // Lo del material, escondido, no se toca.
        let material = c.rect_pestana(PESTANA_MATERIAL);
        c.pestana = PESTANA_MATERIAL;
        let nuevo = c.rect_comando(Comando::App(id::NUEVO_DISENO)).unwrap();
        c.pestana = PESTANA_SKETCH;
        let en_sketch = clic(&mut c, nuevo.centro(), 0);
        assert_ne!(en_sketch, Some(Comando::App(id::NUEVO_DISENO)));
        assert_eq!(clic(&mut c, material.centro(), 0), None);
        assert_eq!(clic(&mut c, nuevo.centro(), 0), Some(Comando::App(id::NUEVO_DISENO)));
    }

    /// Encendido lo que dice la app; los dibujos son los de cada botón (28 de lado el grande,
    /// 16 el chico) en los dos temas; la ayuda aparece bajo el puntero.
    #[test]
    fn se_enciende_y_se_dibuja() {
        use rustgraph_logica::tensor::estado;
        let mut c = Cinta::nueva(tensores());
        c.pestana = PESTANA_SKETCH;
        let linea = Comando::Diseno(Accion::Herr(Herramienta::Linea));
        let act = activos(|x| x == linea);
        let (w, h) = (1280usize, 300usize);
        let mut px = vec![0u32; w * h];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w as u32, h as u32, w as u32, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            c.dibujar(&s, &pa, AREA, PESTANAS_R, act);
        }
        let i = (0..NB).find(|&i| PESTANA_DE[i] as usize == PESTANA_SKETCH && BOTONES[i].cmd == linea).unwrap();
        let t = c.director().tensor(FILA_DE[i]).unwrap();
        assert!(t.bits(c0::ESTADO) & estado::ACTIVO != 0, "la línea en uso, encendida");
        let r = c.rect_comando(linea).unwrap();
        let fondo = px[(AREA.y as usize + 2) * w + 1275];
        assert!((r.y..r.bottom() as i32).any(|y| (r.x..r.right() as i32).any(|x| px[y as usize * w + x as usize] != fondo)), "con su dibujo");
        // La ayuda, bajo el puntero.
        c.procesar(&Evento::MouseMove(r.centro()), AREA, PESTANAS_R, act);
        let antes = px.clone();
        c.dibujar_ayuda(&s, &Paleta::clara());
        assert!((r.bottom() as usize..h).any(|y| (0..w).any(|x| px[y * w + x] != antes[y * w + x])), "la ayuda se ve");
    }

    /// En una pantalla angosta los botones del sketch no entran: se ven cortados y se dice una
    /// sola vez; los que entran siguen andando.
    #[test]
    fn en_una_pantalla_angosta_se_corta_y_lo_dice() {
        let mut c = Cinta::nueva(tensores());
        let area = Rect::new(0, 30, 500, ALTO_BOTONES);
        let pest = Rect::new(0, 130, 500, ALTO_PESTANAS);
        c.procesar(&Evento::MouseMove(Point2D::new(0, 0)), area, pest, 0);
        assert!(c.recortada());
        assert!(c.recien_recortada() && !c.recien_recortada(), "una sola vez");
        c.pestana = PESTANA_SKETCH;
        let r = c.rect_comando(Comando::App(id::TERMINAR_SKETCH)).unwrap();
        assert_eq!(r.y, area.y + 4);
        c.procesar(&Evento::MouseClick(r.centro()), area, pest, 0);
        assert_eq!(c.procesar(&Evento::MouseSuelto(r.centro()), area, pest, 0).1, Some(Comando::App(id::TERMINAR_SKETCH)));
    }
}
