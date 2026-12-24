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

/// Un rectángulo en píxeles: x, y, ancho, alto.
const fn en(x: i64, y: i64, ancho: i64, alto: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(ancho), q(alto)])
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
pub const WIDGETS: usize = 19;
/// Cuántas opciones: las articulaciones del brazo.
pub const OPCIONES: usize = JUNTAS;

/// Los widgets del robot.
pub static ROBOT: Relaciones<WIDGETS, OPCIONES> = {
    let mut r = Relaciones::nueva();

    // El título y el modo.
    declarar(r.agregar(widget::ETIQUETA, "LINCAT · BRAZO ROBOT", en(40, 26, 500, 24), ""));
    declarar(r.variante(variante::NEGRITA));
    declarar(r.agregar(widget::ETIQUETA, "", en(1060, 20, 180, 34), ""));
    declarar(r.titulo_de("modo"));
    declarar(r.variante(variante::CARTEL));

    // ── El brazo ──
    declarar(r.agregar(widget::PANEL, "", en(40, 76, 760, 700), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::BRAZO, "BRAZO", en(56, 92, 728, 668), ""));
    let mut k = 0;
    while k < JUNTAS {
        declarar(r.opcion(Opcion::parte(ARTICULACIONES[k].0, ARTICULACIONES[k].1)));
        k += 1;
    }

    // ── Las articulaciones: un jog por cada una ──
    declarar(r.agregar(widget::PANEL, "", en(830, 76, 410, 440), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "ARTICULACIONES", en(852, 94, 300, 20), ""));
    declarar(r.variante(variante::TENUE));
    let mut k = 0;
    while k < JUNTAS {
        let (nombre, valor, min, max) = ARTICULACIONES[k];
        let y = 130 + k as i64 * 94;
        declarar(r.agregar(widget::ETIQUETA, nombre, en(852, y, 300, 20), ""));
        declarar(r.agregar(widget::DESLIZADOR, "", en(852, y + 28, 368, 40), "jog"));
        declarar(r.variante(variante::JOG));
        declarar(r.rango(q(min), q(max)));
        declarar(r.valor(q(0)));
        declarar(r.valor_de(valor));
        k += 1;
    }

    // ── El modo ──
    declarar(r.agregar(widget::PANEL, "", en(830, 546, 410, 230), ""));
    declarar(r.sombra(SOMBRA_MAGENTA));
    declarar(r.luz(LUZ_PANEL));
    declarar(r.agregar(widget::ETIQUETA, "MODO", en(852, 564, 300, 20), ""));
    declarar(r.variante(variante::TENUE));
    declarar(r.agregar(widget::CASILLA, "Automático", en(860, 600, 120, 150), "auto"));
    declarar(r.variante(variante::ENCENDIDO));
    declarar(r.valor_de("auto"));
    declarar(r.agregar(widget::BOTON, "A cero", en(1010, 618, 210, 44), "a_cero"));
    declarar(r.pildora());
    declarar(r.agregar(widget::BOTON, "Salir", en(1010, 682, 210, 44), "salir"));
    declarar(r.pildora());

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
