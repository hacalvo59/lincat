//! Un brazo robot de ejemplo hecho con RustGraph: el brazo visto de costado, con el ángulo de
//! cada articulación en un anillo que flota encima, un jog por articulación y el modo
//! automático, que recorre unas poses moviéndose a velocidad pareja.
//!
//! ```text
//!  ┌ LINCAT · BRAZO ROBOT ──────────────────────────────────── [ MANUAL ] ┐
//!  │ ┌ BRAZO ───────────────────────────┐ ┌ ARTICULACIONES ─────────────┐ │
//!  │ │          ╭─╮                     │ │ J1 Hombro  [+60] −150 ━━┃━━ │ │
//!  │ │   ╭─╮━━━━╰─╯━━━━┓                │ │ J2 Codo    [+70] −150 ━━━┃━ │ │
//!  │ │   ┃              ▼               │ │ J3 Muñeca  …                │ │
//!  │ │  ╭─╮                             │ └─────────────────────────────┘ │
//!  │ │ ▄█▄▄                             │ ┌ MODO ───────────────────────┐ │
//!  │ └──────────────────────────────────┘ │  (⏻) AUTO   [A cero] [Salir]│ │
//!  └──────────────────────────────────────┴─────────────────────────────┘─┘
//! ```
//!
//! Los ángulos son números de la app («j1» … «j4»): el brazo los muestra (`Opcion::parte`) y
//! cada jog los muestra y los cambia (`valor_de` va en los dos sentidos). Todo en enteros: los
//! ángulos en milésimas de grado.

#![no_std]

use rustgraph_arranque::declarar;
use rustgraph_arranque::q;
use rustgraph_arranque::Acomodo;
use rustgraph_arranque::Alinear;
use rustgraph_arranque::Direccion;
use rustgraph_arranque::Reparto;
use rustgraph_arranque::variante;
use rustgraph_arranque::widget;
use rustgraph_arranque::App;
use rustgraph_arranque::Esquina;
use rustgraph_arranque::Lugar;
use rustgraph_arranque::Luz;
use rustgraph_arranque::Opcion;
use rustgraph_arranque::Relaciones;
use rustgraph_arranque::Seguir;
use rustgraph_arranque::Sombra;
use rustgraph_arranque::Textos;
use rustgraph_arranque::Valores;
use rustgraph_arranque::Q64;

#[cfg(test)]
mod tests;

// ── Cómo se ve ──────────────────────────────────────────────────────────

/// La sombra de los paneles, la misma del tablero: magenta, abajo a la derecha.
pub const SOMBRA_MAGENTA: Sombra = Sombra { color: 0xE0_40_FB, opacidad: 255, dx: 8, dy: 8, blur: 2 };

/// La luz del fondo, arriba a la izquierda, y la de cada panel, al revés.
pub const LUZ: Luz = Luz { color: 0xFF_FF_FF, fuerza: 40, alcance: 1_500, desde: Esquina::ArribaIzquierda };
pub const LUZ_PANEL: Luz = Luz { color: 0xFF_FF_FF, fuerza: 22, alcance: 420, desde: Esquina::AbajoDerecha };

/// Adentro del widget `de`, que reparte su espacio.
const fn en(de: u8) -> Lugar {
    Lugar::Dentro { de, ancho: Q64::CERO, alto: Q64::CERO }
}

/// Un panel que reparte en fila o en columna.
const fn reparto(direccion: Direccion, separacion: u16, margen: u16) -> Reparto {
    Reparto { direccion, pareja: false, separacion, margen }
}

/// Lo que se estira para los dos lados.
const LLENA: Acomodo = Acomodo { estirar_ancho: true, estirar_alto: true, ..Acomodo::QUIETO };

/// Quieto, con su mínimo.
const fn quieto(ancho: u16, alto: u16) -> Acomodo {
    Acomodo { minimo: (ancho, alto), ..Acomodo::QUIETO }
}

/// Cuántas articulaciones tiene el brazo.
pub const JUNTAS: usize = 4;

/// El nombre, el número de la app y el rango (en grados) de cada articulación.
pub const ARTICULACIONES: [(&str, &str, i64, i64); JUNTAS] = [
    ("J1 · Hombro", "j1", -120, 120),
    ("J2 · Codo", "j2", -150, 150),
    ("J3 · Muñeca", "j3", -150, 150),
    ("J4 · Mano", "j4", -180, 180),
];

/// Cuántos widgets tiene el robot.
pub const WIDGETS: usize = 29;
/// Cuántas opciones: las articulaciones del brazo.
pub const OPCIONES: usize = JUNTAS;

/// Los widgets del robot. Todo va en filas y columnas que reparten su espacio: la ventana se
/// puede estirar, achicar o maximizar, y en la pantalla entera llena la que haya.
///
/// ```text
///  columna (todo)
///  ├─ fila: título (se estira) · cartel del modo
///  └─ fila (se estira)
///     ├─ panel del brazo (se estira): el brazo
///     └─ columna de 400 (se estira a lo alto)
///        ├─ panel de las articulaciones (se estira): título, y una columna por cada una
///        │  (nombre y jog), repartidas parejas a lo alto
///        └─ panel del modo: título, y en fila el encendido y la columna de botones
/// ```
pub static ROBOT: Relaciones<WIDGETS, OPCIONES> = {
    let mut r = Relaciones::nueva();

    // Todo: llena la ventana, sin dibujo propio (el fondo con luz es de la app).
    let todo = declarar(r.agregar(widget::PANEL, "", Lugar::En([q(0), q(0), q(1280), q(800)]), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(reparto(Direccion::Columna, 16, 24)));

    // El título y el modo.
    let cabecera = declarar(r.agregar(widget::PANEL, "", en(todo), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(reparto(Direccion::Fila, 16, 0)));
    declarar(r.agregar(widget::ETIQUETA, "LINCAT · BRAZO ROBOT", en(cabecera), ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.acomodo(Acomodo { estirar_ancho: true, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO }));
    declarar(r.agregar(widget::ETIQUETA, "", en(cabecera), ""));
    declarar(r.titulo_de("modo"));
    declarar(r.variante(variante::CARTEL));
    declarar(r.acomodo(quieto(180, 34)));

    let cuerpo = declarar(r.agregar(widget::PANEL, "", en(todo), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(reparto(Direccion::Fila, 30, 0)));
    declarar(r.acomodo(LLENA));

    // ── El brazo ──
    let panel_brazo = declarar(r.agregar(widget::PANEL, "", en(cuerpo), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.reparto(reparto(Direccion::Columna, 0, 16)));
    declarar(r.acomodo(LLENA));
    declarar(r.agregar(widget::BRAZO, "BRAZO", en(panel_brazo), ""));
    declarar(r.acomodo(LLENA));
    let mut k = 0;
    while k < JUNTAS {
        declarar(r.opcion(Opcion::parte(ARTICULACIONES[k].0, ARTICULACIONES[k].1)));
        k += 1;
    }

    let derecha = declarar(r.agregar(widget::PANEL, "", en(cuerpo), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(reparto(Direccion::Columna, 24, 0)));
    declarar(r.acomodo(Acomodo { estirar_alto: true, minimo: (400, 0), ..Acomodo::QUIETO }));

    // ── Las articulaciones: un jog por cada una ──
    let panel_juntas = declarar(r.agregar(widget::PANEL, "", en(derecha), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.reparto(reparto(Direccion::Columna, 6, 18)));
    declarar(r.acomodo(LLENA));
    declarar(r.agregar(widget::ETIQUETA, "ARTICULACIONES", en(panel_juntas), ""));
    declarar(r.variante(variante::TENUE));
    let mut k = 0;
    while k < JUNTAS {
        let (nombre, valor, min, max) = ARTICULACIONES[k];
        // Cada una en su columna, que se queda con su parte del alto y va al medio de ella.
        let junta = declarar(r.agregar(widget::PANEL, "", en(panel_juntas), ""));
        declarar(r.variante(variante::VACIO));
        declarar(r.reparto(reparto(Direccion::Columna, 6, 0)));
        declarar(r.acomodo(Acomodo { estirar_ancho: true, estirar_alto: true, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO }));
        declarar(r.agregar(widget::ETIQUETA, nombre, en(junta), ""));
        declarar(r.agregar(widget::DESLIZADOR, "", en(junta), "jog"));
        declarar(r.variante(variante::JOG));
        declarar(r.rango(q(min), q(max)));
        declarar(r.valor(q(0)));
        declarar(r.valor_de(valor));
        declarar(r.acomodo(Acomodo { estirar_ancho: true, minimo: (300, 40), ..Acomodo::QUIETO }));
        k += 1;
    }

    // ── El modo ──
    let panel_modo = declarar(r.agregar(widget::PANEL, "", en(derecha), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.reparto(reparto(Direccion::Columna, 6, 18)));
    declarar(r.agregar(widget::ETIQUETA, "MODO", en(panel_modo), ""));
    declarar(r.variante(variante::TENUE));
    let mandos = declarar(r.agregar(widget::PANEL, "", en(panel_modo), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(reparto(Direccion::Fila, 24, 0)));
    declarar(r.agregar(widget::CASILLA, "Automático", en(mandos), "auto"));
    declarar(r.variante(variante::ENCENDIDO));
    declarar(r.valor_de("auto"));
    declarar(r.acomodo(quieto(120, 150)));
    let botones = declarar(r.agregar(widget::PANEL, "", en(mandos), ""));
    declarar(r.variante(variante::VACIO));
    declarar(r.reparto(Reparto { direccion: Direccion::Columna, pareja: false, separacion: 16, margen: 0 }));
    declarar(r.acomodo(Acomodo { estirar_ancho: true, alinear_alto: Alinear::Centro, ..Acomodo::QUIETO }));
    declarar(r.agregar(widget::BOTON, "A cero", en(botones), "a_cero"));
    declarar(r.pildora());
    declarar(r.acomodo(quieto(180, 44)));
    declarar(r.agregar(widget::BOTON, "Salir", en(botones), "salir"));
    declarar(r.pildora());
    declarar(r.acomodo(quieto(180, 44)));

    r
};

/// Los números de la app: los ángulos (en grados) y si está en automático.
pub const VALORES: &[&str] = &["j1", "j2", "j3", "j4", "auto"];

/// Las funciones: los destinos de los mandos.
pub const FUNCIONES: &[&str] = &["jog", "auto", "a_cero", "salir"];

/// Los textos que cambian.
pub const TEXTOS: &[&str] = &["modo"];

// ── El movimiento ───────────────────────────────────────────────────────

/// La velocidad de cada articulación, en milésimas de grado por segundo: 60°/s.
pub const VELOCIDAD: i64 = 60_000;

/// Lo que espera en cada pose del automático, en nanosegundos.
pub const ESPERA_NS: u64 = 600_000_000;

/// Las poses del automático, en grados: tomar de la mesa, levantar, girar, dejar, volver.
/// La suma de los cuatro da 180: la mano siempre mira para abajo, como cuando toma una pieza.
pub const POSES: [[i64; JUNTAS]; 5] = [
    [50, 75, 55, 0],
    [20, 60, 70, 30],
    [-25, 95, 80, 30],
    [70, 40, 50, 20],
    [10, 100, 40, 30],
];

/// El robot: dónde está cada articulación, a dónde va y en qué modo.
pub struct Robot {
    /// Los ángulos de ahora y los de destino, en milésimas de grado.
    pub ahora: [i64; JUNTAS],
    pub destino: [i64; JUNTAS],
    /// En automático (si no, manual: lo mueven los jog).
    pub automatico: bool,
    /// La pose del automático que se busca.
    pub pose: usize,
    /// Desde cuándo está quieto en la pose (en automático), en nanosegundos.
    quieto_desde: Option<u64>,
    /// El último momento que se miró el reloj.
    ultimo_ns: u64,
    /// Ya se mostraron los textos y los números (en la primera vuelta, sea la hora que sea).
    mostrado: bool,
}

impl Default for Robot {
    fn default() -> Self {
        Robot::nuevo()
    }
}

/// Acerca `ahora` a `destino` lo que se mueve en `paso` a velocidad `v` (lo mismo en todas las
/// máquinas: enteros).
pub const fn acercar(ahora: i64, destino: i64, paso_ns: u64, v: i64) -> i64 {
    let mueve = (v as i128 * paso_ns as i128 / 1_000_000_000) as i64;
    if ahora < destino {
        if destino - ahora < mueve { destino } else { ahora + mueve }
    } else if ahora - destino < mueve {
        destino
    } else {
        ahora - mueve
    }
}

impl Robot {
    /// El robot parado derecho, en manual.
    pub const fn nuevo() -> Robot {
        Robot { ahora: [0; JUNTAS], destino: [0; JUNTAS], automatico: false, pose: 0, quieto_desde: None, ultimo_ns: 0, mostrado: false }
    }

    /// ¿Llegó a su destino?
    pub fn llego(&self) -> bool {
        self.ahora == self.destino
    }

    /// Pone los ángulos y el modo en los números y el texto de la app.
    fn mostrar(&self, textos: &mut Textos, valores: &mut Valores) {
        for (k, &(_, nombre, _, _)) in ARTICULACIONES.iter().enumerate() {
            valores.poner(nombre, Q64::de_fraccion(self.ahora[k], 1000));
        }
        valores.poner("auto", q(self.automatico as i64));
        let modo = if self.automatico { "AUTOMÁTICO" } else if self.llego() { "MANUAL" } else { "MOVIENDO" };
        textos.poner("modo", format_args!("{modo}"));
    }
}

impl App for Robot {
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
            // Un jog se movió: su número ya está al día. En manual el brazo va justo ahí; en
            // automático, mover un jog lo pasa a manual.
            "jog" => {
                self.automatico = false;
                for (k, &(_, nombre, _, _)) in ARTICULACIONES.iter().enumerate() {
                    if let Some(v) = valores.valor(nombre) {
                        let mili = (v.0 * 1000 >> 64) as i64;
                        // Solo el que cambió: los demás pueden estar yendo a su destino.
                        if (mili - self.ahora[k]).abs() >= 1000 {
                            self.ahora[k] = mili;
                            self.destino[k] = mili;
                        }
                    }
                }
            }
            "auto" => {
                self.automatico = !self.automatico;
                self.quieto_desde = None;
                if self.automatico {
                    self.destino = POSES[self.pose].map(|g| g * 1000);
                }
            }
            "a_cero" => {
                self.automatico = false;
                self.destino = [0; JUNTAS];
            }
            "salir" => return Seguir::Salir,
            _ => {}
        }
        self.mostrar(textos, valores);
        Seguir::Si
    }

    fn al_pasar(&mut self, ns: u64, textos: &mut Textos, valores: &mut Valores) {
        let paso = ns.saturating_sub(self.ultimo_ns);
        self.ultimo_ns = ns;
        let antes = self.ahora;
        for k in 0..JUNTAS {
            self.ahora[k] = acercar(self.ahora[k], self.destino[k], paso, VELOCIDAD);
        }
        // En automático: al llegar espera un poco y va a la pose que sigue.
        if self.automatico && self.llego() {
            match self.quieto_desde {
                None => self.quieto_desde = Some(ns),
                Some(desde) if ns.saturating_sub(desde) >= ESPERA_NS => {
                    self.pose = (self.pose + 1) % POSES.len();
                    self.destino = POSES[self.pose].map(|g| g * 1000);
                    self.quieto_desde = None;
                }
                Some(_) => {}
            }
        }
        // La primera vuelta no llega en cero (el reloj ya corrió al arrancar): se muestra igual.
        if self.ahora != antes || !self.mostrado {
            self.mostrado = true;
            self.mostrar(textos, valores);
        }
    }
}
