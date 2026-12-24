//! Un tablero de máquina de ejemplo, hecho con RustGraph.
//!
//! ```text
//!  ┌ LINCAT · TABLERO DE MÁQUINA ─────────────────────────── [ EN MARCHA ] ┐
//!  │ ┌ EJES ──────────────┐ ┌ HUSILLO ───┐ ┌ VIBRACIÓN ──────┐             │
//!  │ │ X    123.456  mm   │ │ 18 000 rpm │ │  ╲ │ │ │ ╱▓      │             │
//!  │ │ Y     45.120  mm   │ │   ╭━━━─╮   │ │    ╲  ╱    2,22 │             │
//!  │ │ Z     -2.500  mm   │ │   ┃ 42 %│  │ │     ●           │             │
//!  │ │                    │ │   CARGA    │ │ ● Normal        │             │
//!  │ └────────────────────┘ └────────────┘ └─────────────────┘             │
//!  │ ┌ PROGRAMA ──────────┐ ┌ TEMPERATURA┐ ┌ ● Marcha ● Refrig.┐           │
//!  │ │ N0120  G01 X40 Y20 │ │ Husillo ▬▬─│ │ [   Marcha    ]   │           │
//!  │ │ Avance 2 400 mm/min│ │ Motor X ▬──│ │ [Pausa] [Salir]   │           │
//!  │ └────────────────────┘ └────────────┘ └───────────────────┘           │
//!  │ ┌ VIBRACIÓN · ÚLTIMOS 24 s ────────────────┐ ┌ TIEMPO ─────────┐         │
//!  │ │ ╱╲  ╱╲╱╲      ╱╲    ╱╲   ●              │ │  ◜◝  ■ Cortando │         │
//!  │ └──────────────────────────────────────────┘ └─────────────────┘         │
//! ```
//!
//! Cada recuadro es un **panel** con su lugar, su tamaño y una **sombra magenta**. Los números
//! escritos son **textos que cambian** y los medidores (el arco de la carga, el vúmetro de la
//! vibración, las barras de las temperaturas, las luces) muestran **números que cambian**: la
//! app los pone cada décima de segundo, por su nombre.
//! La máquina es simulada, con cuentas enteras: da siempre lo mismo.

#![no_std]

use core::fmt;

use rustgraph_arranque::declarar;
use rustgraph_arranque::Esquina;
use rustgraph_arranque::Luz;
use rustgraph_arranque::LuzQueCorre;
use rustgraph_arranque::q;
use rustgraph_arranque::variante;
use rustgraph_arranque::widget;
use rustgraph_arranque::App;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Opcion;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::Sombra;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;

#[cfg(test)]
mod tests;

// ── Cómo se ve ──────────────────────────────────────────────────────────

/// La sombra de todos los paneles: la luz viene de arriba a la izquierda, así que la sombra
/// cae abajo a la derecha, corrida 8 px, magenta y casi sin difuminar.
pub const SOMBRA_MAGENTA: Sombra = Sombra {
    color: 0xE0_40_FB,
    opacidad: 255,
    dx: 8,
    dy: 8,
    blur: 2,
};

/// La luz del fondo: entra por arriba a la izquierda, del mismo lado que deja las sombras
/// abajo a la derecha. Así los paneles parecen flotar.
pub const LUZ: Luz = Luz {
    color: 0xFF_FF_FF,
    fuerza: 40,
    alcance: 1_500,
    desde: Esquina::ArribaIzquierda,
};

/// La luz de cada panel: al revés que la del fondo, entra por abajo a la derecha. El panel no
/// queda plano y se despega del fondo.
pub const LUZ_PANEL: Luz = Luz {
    color: 0xFF_FF_FF,
    fuerza: 22,
    alcance: 420,
    desde: Esquina::AbajoDerecha,
};

/// La luz que corre por el borde del botón Marcha: dos cometas blancos enfrentados, uno por
/// arriba y otro por abajo, que dan la vuelta entera en tres segundos.
pub const LUZ_MARCHA: LuzQueCorre = LuzQueCorre {
    color: 0xFF_FF_FF,
    fuerza: 220,
    vuelta_ms: 3_000,
    largo: 18,
    grosor: 2,
};

/// Un rectángulo en píxeles: x, y, ancho, alto.
const fn en(x: i64, y: i64, ancho: i64, alto: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(ancho), q(alto)])
}

/// Cuántos widgets tiene el tablero.
pub const WIDGETS: usize = 49;
/// Cuántas opciones: las porciones de la dona del tiempo.
pub const OPCIONES: usize = 3;

/// Los widgets del tablero: los paneles, sus títulos, sus números y los mandos.
pub static TABLERO: Relaciones<WIDGETS, OPCIONES> = {
    let mut r = Relaciones::nueva();

    // El título y el estado de la máquina.
    declarar(r.agregar(widget::ETIQUETA, "LINCAT · TABLERO DE MÁQUINA", en(40, 26, 500, 24), ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, "", en(1080, 20, 160, 34), ""));
    declarar(r.titulo_de("estado"));
    declarar(r.variante(variante::CARTEL));

    // ── Panel 1: los ejes ──
    declarar(r.agregar(widget::PANEL, "", en(40, 76, 520, 300), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "EJES", en(64, 94, 200, 20), ""));
    declarar(r.variante(variante::TENUE));
    // Cada eje: su letra, su posición y la unidad.
    let mut fila = 0;
    while fila < 3 {
        let y = 136 + fila * 76;
        let (letra, texto) = match fila {
            0 => ("X", "x"),
            1 => ("Y", "y"),
            _ => ("Z", "z"),
        };
        declarar(r.agregar(widget::ETIQUETA, letra, en(72, y, 50, 44), ""));
        declarar(r.variante(variante::GRANDE));
        declarar(r.agregar(widget::ETIQUETA, "", en(140, y, 330, 44), ""));
        declarar(r.titulo_de(texto));
        declarar(r.variante(variante::GRANDE));
        declarar(r.agregar(widget::ETIQUETA, "mm", en(346, y + 20, 40, 20), ""));
        declarar(r.variante(variante::TENUE));
        fila += 1;
    }
    // Los override del avance y del husillo, en dos faders: de 0 a 150 %, arrancan en 100.
    declarar(r.agregar(widget::DESLIZADOR, "AVANCE %", en(400, 92, 70, 270), "override"));
    declarar(r.variante(variante::FADER));
    declarar(r.rango(q(0), q(150)));
    declarar(r.valor(q(100)));
    declarar(r.valor_de("override_avance"));
    declarar(r.agregar(widget::DESLIZADOR, "HUSILLO %", en(476, 92, 70, 270), "override"));
    declarar(r.variante(variante::FADER));
    declarar(r.rango(q(50), q(120)));
    declarar(r.valor(q(100)));
    declarar(r.valor_de("override_husillo"));

    // ── Panel 2: el husillo ──
    declarar(r.agregar(widget::PANEL, "", en(590, 76, 300, 300), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "HUSILLO", en(612, 94, 200, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "", en(612, 116, 200, 44), ""));
    declarar(r.titulo_de("rpm"));
    declarar(r.variante(variante::GRANDE));
    declarar(r.agregar(widget::ETIQUETA, "rpm", en(820, 136, 60, 20), ""));
    declarar(r.variante(variante::TENUE));
    // La carga en un medidor de arco: el número de la app «carga», escrito con su texto.
    declarar(r.agregar(widget::MEDIDOR, "CARGA", en(665, 176, 150, 170), ""));
    declarar(r.valor_de("carga"));
    declarar(r.titulo_de("carga"));

    // ── Panel 3: las vibraciones ──
    declarar(r.agregar(widget::PANEL, "", en(920, 76, 320, 300), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "VIBRACIÓN", en(942, 94, 200, 20), ""));
    declarar(r.variante(variante::TENUE));
    // El vúmetro: de 0 a 4 mm/s (en centésimas); el último cuarto, de 3 a 4, es de peligro.
    declarar(r.agregar(widget::VUMETRO, "mm/s RMS", en(942, 124, 276, 190), ""));
    declarar(r.rango(q(0), q(400)));
    declarar(r.valor_de("vibracion"));
    declarar(r.titulo_de("vibracion"));
    declarar(r.agregar(widget::INDICADOR, "", en(942, 334, 276, 22), ""));
    declarar(r.titulo_de("vib_estado"));
    declarar(r.valor_de("alarma"));

    // ── Panel 4: el programa y el avance ──
    declarar(r.agregar(widget::PANEL, "", en(40, 406, 520, 170), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "PROGRAMA", en(64, 424, 200, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::ETIQUETA, "", en(64, 452, 480, 44), ""));
    declarar(r.titulo_de("linea"));
    declarar(r.variante(variante::GRANDE));
    declarar(r.agregar(widget::ETIQUETA, "", en(64, 510, 480, 20), ""));
    declarar(r.titulo_de("avance"));
    declarar(r.agregar(widget::ETIQUETA, "", en(64, 540, 480, 20), ""));
    declarar(r.titulo_de("tiempo"));
    declarar(r.variante(variante::TENUE));
    // La vibración otra vez, en un vúmetro digital parado: verde, amarillo y rojo cuando pasa
    // del 85 % (2,55 mm/s, justo arriba de la alarma).
    declarar(r.agregar(widget::VUMETRO, "VIB.", en(372, 420, 64, 146), ""));
    declarar(r.variante(variante::DIGITAL));
    declarar(r.rango(q(0), q(300)));
    declarar(r.valor_de("vibracion"));
    declarar(r.titulo_de("vibracion"));
    // El botón redondo de encendido del refrigerante: se da vuelta con un clic.
    declarar(r.agregar(widget::CASILLA, "Refrigerante", en(452, 424, 92, 116), "refrigerante"));
    declarar(r.variante(variante::ENCENDIDO));
    declarar(r.valor_de("llave_refrigerante"));

    // ── Panel 5: las temperaturas, cada una con su barra de 20 a 60 °C ──
    declarar(r.agregar(widget::PANEL, "", en(590, 406, 300, 170), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "TEMPERATURA", en(612, 424, 200, 20), ""));
    declarar(r.variante(variante::TENUE));
    let mut fila = 0;
    while fila < 3 {
        let y = 452 + fila * 40;
        let nombre = match fila {
            0 => "temp_husillo",
            1 => "temp_x",
            _ => "temp_z",
        };
        declarar(r.agregar(widget::ETIQUETA, "", en(612, y, 256, 20), ""));
        declarar(r.titulo_de(nombre));
        declarar(r.agregar(widget::NIVEL, "", en(612, y + 22, 256, 8), ""));
        declarar(r.rango(q(200), q(600)));
        declarar(r.valor_de(nombre));
        fila += 1;
    }

    // ── Panel 6: los mandos ──
    declarar(r.agregar(widget::PANEL, "", en(920, 406, 320, 170), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::INDICADOR, "Marcha", en(942, 424, 130, 22), ""));
    declarar(r.valor_de("marcha"));
    declarar(r.agregar(widget::INDICADOR, "Refrigerante", en(1088, 424, 130, 22), ""));
    declarar(r.valor_de("refrigerante"));
    declarar(r.agregar(widget::BOTON, "Marcha", en(942, 462, 276, 40), "marcha"));
    declarar(r.variante(variante::SUGERIDO));
    declarar(r.pildora());
    declarar(r.luz_que_corre(LUZ_MARCHA));
    declarar(r.agregar(widget::BOTON, "Pausa", en(942, 516, 130, 40), "pausa"));
    declarar(r.agregar(widget::BOTON, "Salir", en(1088, 516, 130, 40), "salir"));

    // ── Panel 7: la vibración en el tiempo ──
    declarar(r.agregar(widget::PANEL, "", en(40, 606, 850, 170), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    // Un punto cada décima de segundo: los 240 que guarda son los últimos 24 segundos.
    declarar(r.agregar(widget::GRAFICO, "VIBRACIÓN · ÚLTIMOS 24 s", en(60, 622, 810, 138), ""));
    declarar(r.rango(q(0), q(400)));
    declarar(r.valor_de("vibracion"));
    declarar(r.titulo_de("vibracion"));

    // ── Panel 8: en qué se fue el tiempo ──
    declarar(r.agregar(widget::PANEL, "", en(920, 606, 320, 170), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::DONA, "TIEMPO", en(940, 626, 280, 130), ""));
    declarar(r.opcion(Opcion::parte("Cortando", "cortando")));
    declarar(r.opcion(Opcion::parte("Moviéndose", "moviendo")));
    declarar(r.opcion(Opcion::parte("Parada", "parada")));

    r
};

/// Los números que cambian: los que muestran los medidores con `valor_de`.
pub const VALORES: &[&str] = &["carga", "vibracion", "alarma", "temp_husillo", "temp_x", "temp_z", "marcha", "refrigerante", "llave_refrigerante", "override_avance", "override_husillo", "cortando", "moviendo", "parada"];

/// Las funciones del tablero: los destinos de los botones.
pub const FUNCIONES: &[&str] = &["marcha", "pausa", "salir", "refrigerante", "override"];

/// Los textos que cambian: los que muestran las etiquetas con `titulo_de`.
pub const TEXTOS: &[&str] = &[
    "estado",
    "x",
    "y",
    "z",
    "rpm",
    "carga",
    "avance",
    "vibracion",
    "vib_estado",
    "temp_husillo",
    "temp_x",
    "temp_z",
    "linea",
    "tiempo",
];

// ── La máquina simulada ─────────────────────────────────────────────────

/// Cada cuánto se ponen al día los números: una décima de segundo.
pub const CADA_NS: u64 = 100_000_000;

/// Las líneas del programa que recorre, en orden, una por segundo.
const PROGRAMA: [&str; 8] = [
    "G00 X0 Y0 Z5",
    "G01 Z-2.5 F600",
    "G01 X150 F2400",
    "G01 Y100",
    "G02 X100 Y50 R50",
    "G01 X0",
    "G01 Y0",
    "G00 Z5",
];

/// Una onda triangular: sube de 0 a `alto` en medio `periodo` y vuelve a 0. Cuenta entera.
pub const fn triangulo(t: u64, periodo: u64, alto: i64) -> i64 {
    let fase = t % periodo;
    let medio = periodo / 2;
    let subida = if fase < medio { fase } else { periodo - fase };
    (subida as i128 * alto as i128 / medio as i128) as i64
}

/// Un número pseudoazaroso fijo de 0 a 999 para el momento `t` (siempre el mismo para el mismo
/// `t`): el ruido de la vibración.
pub const fn ruido(t: u64) -> i64 {
    let mut h = t.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 1000) as i64
}

/// Lo que la máquina muestra en un momento.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lectura {
    /// Las posiciones, en micrómetros.
    pub x_um: i64,
    pub y_um: i64,
    pub z_um: i64,
    /// Las vueltas del husillo por minuto.
    pub rpm: i64,
    /// La carga del husillo, en por ciento.
    pub carga: i64,
    /// El avance, en mm/min.
    pub avance: i64,
    /// La vibración, en centésimas de mm/s.
    pub vibracion_cs: i64,
    /// Las temperaturas, en décimas de grado.
    pub temp_husillo_d: i64,
    pub temp_x_d: i64,
    pub temp_z_d: i64,
    /// La línea del programa (empieza en 0).
    pub linea: usize,
}

/// Lo que muestra la máquina después de `ms` milisegundos en marcha.
pub const fn leer(ms: u64) -> Lectura {
    // Recorre un rectángulo de 150 × 100 mm, bajando y subiendo la herramienta.
    let x_um = triangulo(ms, 8_000, 150_000);
    let y_um = triangulo(ms, 11_000, 100_000);
    let z_um = -2_500 + triangulo(ms, 5_000, 1_000) - 500;
    // El husillo a 18 000 rpm, con un poco de ruido.
    let rpm = 18_000 + (ruido(ms / 100) - 500) / 10;
    let carga = 38 + ruido(ms / 300 + 7) / 100;
    let avance = 2_400 - triangulo(ms, 6_000, 600);
    // La vibración: 1,80 a 2,60 mm/s.
    let vibracion_cs = 180 + ruido(ms / 200 + 3) * 80 / 1000;
    // Las temperaturas suben despacio hasta su valor de trabajo: 22 °C al arrancar, el husillo
    // llega a 42 °C, los motores a 34 °C y 31 °C (se acercan una décima cada tantos segundos).
    let temp_husillo_d = calentar(ms, 220, 420, 1_500);
    let temp_x_d = calentar(ms, 220, 340, 2_500);
    let temp_z_d = calentar(ms, 220, 310, 3_000);
    let linea = ((ms / 1_000) % PROGRAMA.len() as u64) as usize;
    Lectura { x_um, y_um, z_um, rpm, carga, avance, vibracion_cs, temp_husillo_d, temp_x_d, temp_z_d, linea }
}

/// Una temperatura que sube de `desde` a `hasta` (décimas de grado), una décima cada `paso_ms`.
const fn calentar(ms: u64, desde: i64, hasta: i64, paso_ms: u64) -> i64 {
    let subio = (ms / paso_ms) as i64;
    if desde + subio > hasta {
        hasta
    } else {
        desde + subio
    }
}

// ── Cómo se escriben los números ────────────────────────────────────────

/// Micrómetros escritos como milímetros con tres decimales, alineados a la derecha en 9
/// letras (el signo pegado al número): «   -2.500», «  123.456».
pub struct Milimetros(pub i64);

impl fmt::Display for Milimetros {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let negativo = self.0 < 0;
        let um = self.0.unsigned_abs();
        let entero = um / 1_000;
        // Cuántas letras ocupa la parte entera, con el signo.
        let mut ancho = 1 + negativo as usize;
        let mut resto = entero / 10;
        while resto > 0 {
            ancho += 1;
            resto /= 10;
        }
        // Los espacios de adelante: 9 letras en total, contando el punto y los 3 decimales.
        for _ in ancho + 4..9 {
            f.write_str(" ")?;
        }
        if negativo {
            f.write_str("-")?;
        }
        write!(f, "{entero}.{:03}", um % 1_000)
    }
}

/// Décimas escritas con una coma decimal: «38,2».
pub struct Decimas(pub i64);

impl fmt::Display for Decimas {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let signo = if self.0 < 0 { "-" } else { "" };
        let d = self.0.unsigned_abs();
        write!(f, "{signo}{},{}", d / 10, d % 10)
    }
}

/// Centésimas escritas con una coma decimal: «2,35».
pub struct Centesimas(pub i64);

impl fmt::Display for Centesimas {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let c = self.0.unsigned_abs();
        write!(f, "{},{:02}", c / 100, c % 100)
    }
}

/// Un número entero con los miles separados por un espacio: «18 000».
pub struct Miles(pub i64);

impl fmt::Display for Miles {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let n = self.0.unsigned_abs();
        if n >= 1_000 {
            write!(f, "{} {:03}", n / 1_000, n % 1_000)
        } else {
            write!(f, "{n}")
        }
    }
}

/// Segundos escritos como horas, minutos y segundos: «00:12:34».
pub struct Reloj(pub u64);

impl fmt::Display for Reloj {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = self.0;
        write!(f, "{:02}:{:02}:{:02}", s / 3_600, (s / 60) % 60, s % 60)
    }
}

// ── La app ──────────────────────────────────────────────────────────────

/// El tablero: si la máquina está en marcha y cuánto tiempo lleva.
pub struct Tablero {
    /// En marcha (si no, en pausa).
    marcha: bool,
    /// La llave del refrigerante (el botón redondo): el refrigerante sale si está prendida y la
    /// máquina en marcha.
    pub refrigerante: bool,
    /// Los override del avance y del husillo, en por ciento (los dos faders).
    pub override_avance: i64,
    pub override_husillo: i64,
    /// Cuánto lleva en marcha, en nanosegundos (en pausa no corre).
    en_marcha_ns: u64,
    /// El último momento que se miró el reloj.
    ultimo_ns: u64,
    /// El último momento que se pusieron al día los números (`None`: nunca).
    mostrado_ns: Option<u64>,
    /// En qué se fue el tiempo, en nanosegundos: cortando (G01, G02), moviéndose en rápido
    /// (G00) y parada (en pausa).
    cortando_ns: u64,
    moviendo_ns: u64,
    parada_ns: u64,
}

impl Tablero {
    /// El tablero, con la máquina en marcha desde cero.
    pub const fn nuevo() -> Tablero {
        Tablero { marcha: true, refrigerante: true, override_avance: 100, override_husillo: 100, en_marcha_ns: 0, ultimo_ns: 0, mostrado_ns: None, cortando_ns: 0, moviendo_ns: 0, parada_ns: 0 }
    }

    /// ¿Está en marcha?
    pub const fn en_marcha(&self) -> bool {
        self.marcha
    }

    /// Pone al día todos los textos y los números con lo que muestra la máquina ahora.
    fn mostrar(&self, textos: &mut Textos, valores: &mut Valores) {
        let ms = self.en_marcha_ns / 1_000_000;
        let l = leer(ms);
        let estado = if self.marcha { "EN MARCHA" } else { "EN PAUSA" };
        let marcha = self.marcha as i64;
        // Cada `poner` devuelve false si el texto o el número no existe, o si el texto no
        // entra: con estos nombres y estos largos no pasa (lo revisan las pruebas).
        textos.poner("estado", format_args!("{estado}"));
        textos.poner("x", format_args!("{}", Milimetros(l.x_um)));
        textos.poner("y", format_args!("{}", Milimetros(l.y_um)));
        textos.poner("z", format_args!("{}", Milimetros(l.z_um)));
        textos.poner("rpm", format_args!("{}", Miles(l.rpm * marcha * self.override_husillo / 100)));
        textos.poner("carga", format_args!("{} %", l.carga * marcha));
        valores.poner("carga", q(l.carga * marcha));
        let avance = l.avance * marcha * self.override_avance / 100;
        textos.poner("avance", format_args!("Avance {} mm/min · override {} %", Miles(avance), self.override_avance));
        valores.poner("override_avance", q(self.override_avance));
        valores.poner("override_husillo", q(self.override_husillo));
        let vibracion = l.vibracion_cs * marcha;
        textos.poner("vibracion", format_args!("{}", Centesimas(vibracion)));
        valores.poner("vibracion", q(vibracion));
        let alta = vibracion >= VIBRACION_ALTA;
        let vib_estado = if alta { "Alta: revisar la herramienta" } else { "Normal" };
        textos.poner("vib_estado", format_args!("{vib_estado}"));
        valores.poner("alarma", q(if alta { 2 } else { 0 }));
        textos.poner("temp_husillo", format_args!("Husillo   {} °C", Decimas(l.temp_husillo_d)));
        textos.poner("temp_x", format_args!("Motor X   {} °C", Decimas(l.temp_x_d)));
        textos.poner("temp_z", format_args!("Motor Z   {} °C", Decimas(l.temp_z_d)));
        valores.poner("temp_husillo", q(l.temp_husillo_d));
        valores.poner("temp_x", q(l.temp_x_d));
        valores.poner("temp_z", q(l.temp_z_d));
        valores.poner("marcha", q(marcha));
        valores.poner("refrigerante", q(marcha * self.refrigerante as i64));
        valores.poner("llave_refrigerante", q(self.refrigerante as i64));
        // En qué se fue el tiempo, en milisegundos (la dona reparte por lo que pesa cada uno).
        valores.poner("cortando", q((self.cortando_ns / 1_000_000) as i64));
        valores.poner("moviendo", q((self.moviendo_ns / 1_000_000) as i64));
        valores.poner("parada", q((self.parada_ns / 1_000_000) as i64));
        let numero = (l.linea + 1) * 10;
        textos.poner("linea", format_args!("N{numero:04}  {}", PROGRAMA[l.linea]));
        textos.poner("tiempo", format_args!("Tiempo en marcha  {}", Reloj(ms / 1_000)));
    }
}

/// Desde cuánto la vibración es alta (centésimas de mm/s): la luz de la alarma se enciende.
pub const VIBRACION_ALTA: i64 = 250;

impl Default for Tablero {
    fn default() -> Self {
        Tablero::nuevo()
    }
}

impl App for Tablero {
    fn funciones(&self) -> &'static [&'static str] {
        FUNCIONES
    }

    fn textos(&self) -> &'static [&'static str] {
        TEXTOS
    }

    fn valores(&self) -> &'static [&'static str] {
        VALORES
    }

    fn luz(&self) -> Option<Luz> {
        Some(LUZ)
    }

    fn al_tocar(&mut self, funcion: &'static str, textos: &mut Textos, valores: &mut Valores) -> Seguir {
        match funcion {
            "marcha" => self.marcha = true,
            "pausa" => self.marcha = false,
            "refrigerante" => self.refrigerante = !self.refrigerante,
            // Un fader se movió: su número ya está al día en los valores.
            "override" => {
                let leer = |n: &str| valores.valor(n).map(|v| v.piso());
                self.override_avance = leer("override_avance").unwrap_or(self.override_avance);
                self.override_husillo = leer("override_husillo").unwrap_or(self.override_husillo);
            }
            "salir" => return Seguir::Salir,
            _ => {}
        }
        self.mostrar(textos, valores);
        Seguir::Si
    }

    fn al_pasar(&mut self, ns: u64, textos: &mut Textos, valores: &mut Valores) {
        // El tiempo en marcha corre solo en marcha.
        let paso = ns.saturating_sub(self.ultimo_ns);
        self.ultimo_ns = ns;
        if self.marcha {
            // La línea de ahora dice si corta o se mueve en rápido.
            let linea = leer(self.en_marcha_ns / 1_000_000).linea;
            if PROGRAMA[linea].starts_with("G00") {
                self.moviendo_ns += paso;
            } else {
                self.cortando_ns += paso;
            }
            self.en_marcha_ns += paso;
        } else {
            self.parada_ns += paso;
        }
        // Los números, cada décima de segundo.
        let toca = match self.mostrado_ns {
            None => true,
            Some(antes) => ns.saturating_sub(antes) >= CADA_NS,
        };
        if toca {
            self.mostrado_ns = Some(ns);
            self.mostrar(textos, valores);
        }
    }
}
