//! tensor: el tensor, un maquinado (uno de los tres actores: dato, tensor y lectura).
//!
//! Todo tensor es exactamente igual al anterior: **7 matrices de 8 × 4** (32 casillas Q64
//! cada una), con **posición fija** (`tabla::pos`). Lo que cambia de un maquinado
//! a otro es la estructura interna: qué id lleva cada posición, cuáles están encendidas y
//! qué flags están puestos.
//!
//! - **La matriz 0 es de control (dirección):** no tiene medidas. Guarda el id de cada
//!   posición, la activación (7 + 1), los flags (7 + 1) y qué tabla lee cada posición; el
//!   resto de sus casillas queda para seguir direccionando.
//! - **Las matrices 1 a 6** (rota, eleva, paso, ángulo, profundidad, trayectoria) guardan
//!   los datos de su operación, que les carga su función una sola vez, y el estado de la
//!   suma de bits (offsets, acumulados). Desde ahí solo se corren bits.
//! - **El id elige la variante** dentro de la posición; su función se escribe una vez y la
//!   encuentran todos por su id.
//! - **Lo que es sí o no es un flag** (`tabla::flag`).
//!
//! Las tablas grandes (la vuelta de 2ⁿ puntos) las da quien llama, por número. El tensor
//! recorre la pieza: no se agranda con ella.
#![no_std]

pub mod canales;
pub mod glifos;
pub mod maya;
pub mod secuencia;
pub mod valencia;
pub mod cubos;
pub mod ejecucion;
pub mod recetas;

use funcion_mat::bits::{Lectura, Suma};
use funcion_mat::{fuera, FueraDeDominio};
use motor::q64::{Punto2, Punto3, Q64};
use tabla::{flag, id, pos, posicion};

/// Matrices del tensor.
pub const MATRICES: usize = 7;
/// Casillas de cada matriz (8 × 4).
pub const CASILLAS: usize = 32;
/// Una matriz de 8 × 4: la casilla k está en la fila k ≫ 2, columna k & 3.
pub type Matriz = [Q64; CASILLAS];

/// Las casillas de la matriz de control (posición 0).
pub mod control {
    /// Casillas 0 a 6: el id de cada posición.
    pub const ID: usize = 0;
    /// Casilla 7: la activación (bit n = la posición n encendida; bit 7 = vivo).
    pub const ACTIVAS: usize = 7;
    /// Casilla 8: los flags (16 bits).
    pub const FLAGS: usize = 8;
    /// Casillas 9 a 15: el número de tabla que lee cada posición.
    pub const TABLA: usize = 9;
    /// Casilla 16: el avance del maquinado (mm/min). Dice cuánto camino recorre la ejecución
    /// por unidad de tiempo; el ciclo lo pone quien ejecuta.
    pub const AVANCE: usize = 16;
    /// Casillas 17 a 31: libres, para seguir direccionando.
    pub const LIBRE: usize = 17;
}

/// Las casillas de cada variante (los datos que carga su función y el estado de los bits).
pub mod casilla {
    /// Vuelta (rota): pivote X, pivote Y, bits de la vuelta, inicio; estado: el offset.
    pub const PIVOTE_X: usize = 0;
    pub const PIVOTE_Y: usize = 1;
    pub const BITS: usize = 2;
    pub const INICIO: usize = 3;
    pub const OFFSET: usize = 8;
    /// Suma (eleva): Z de partida, cantidad, ticks; estado: lo sumado y el acumulador.
    pub const Z0: usize = 0;
    pub const CANTIDAD: usize = 1;
    pub const TICKS: usize = 2;
    pub const SUMADO: usize = 8;
    pub const ACUM: usize = 9;
    /// Paso en XY (paso): el desplazamiento X, Y y los ticks (en la 2, como la suma);
    /// estado: lo sumado en X e Y y sus acumuladores.
    pub const DX: usize = 0;
    pub const DY: usize = 1;
    pub const SUMADO_X: usize = 8;
    pub const SUMADO_Y: usize = 9;
    pub const ACUM_X: usize = 10;
    pub const ACUM_Y: usize = 11;
    /// Cónica (ángulo): bits, inicio; estado: el offset y las vueltas.
    pub const VUELTAS: usize = 9;
    /// Tope (profundidad): mínimo y máximo de la Z.
    pub const MIN: usize = 0;
    pub const MAX: usize = 1;
    /// Ciclos (trayectoria): plano R, fondo, retorno, picoteo, espera y el punto.
    pub const R: usize = 0;
    pub const FONDO: usize = 1;
    pub const RETORNO: usize = 2;
    pub const PICOTEO: usize = 3;
    pub const ESPERA: usize = 4;
    pub const PUNTO_X: usize = 5;
    pub const PUNTO_Y: usize = 6;
    /// Cadena (trayectoria): el largo del camino y la S de partida, en ticks (µm);
    /// estado: la S de ahora (el índice que avanza: un entero).
    pub const LARGO: usize = 0;
    pub const S0: usize = 1;
    pub const S: usize = 8;
    /// Tope con puentes (profundidad): mínimo y máximo (0 y 1, como el tope), cuántos
    /// puentes, el largo del camino en ticks (los puentes van en el medio de cada n-ésimo
    /// del camino), el medio ancho en ticks, la Z de arriba del puente y lo que baja por mm
    /// (1000 ticks) al salir.
    pub const N_PUENTES: usize = 2;
    pub const LARGO_PUENTES: usize = 3;
    pub const MEDIO: usize = 4;
    pub const ARRIBA: usize = 5;
    pub const BAJADA: usize = 6;
}

/// Ticks de la cadena por mm de camino: un tick es 1 µm.
pub const TICKS_POR_MM: u64 = 1000;

/// El bit de la activación que dice que el tensor está vivo (7 posiciones + 1).
const VIVO: u8 = 1 << 7;

/// Un entero guardado en una casilla (cuentas, ticks, bits: crudo, sin escala).
const fn entero(v: i64) -> Q64 {
    Q64(v as i128)
}

/// El entero que guarda una casilla.
const fn de_casilla(q: Q64) -> i64 {
    q.0 as i64
}

/// El tensor: 7 matrices de 8 × 4. Tamaño fijo: 7 × 32 × 16 = 3584 bytes (casillas Q64).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Tensor {
    m: [Matriz; MATRICES],
}

// El tamaño anotado arriba, comprobado al compilar.
const _: () = assert!(core::mem::size_of::<Tensor>() == MATRICES * CASILLAS * 16);

impl Default for Tensor {
    fn default() -> Self {
        Tensor::VACIO
    }
}

impl Tensor {
    /// Vivo, con el control encendido y nada más.
    pub const VACIO: Tensor = {
        let mut m = [[Q64::CERO; CASILLAS]; MATRICES];
        m[0][control::ACTIVAS] = entero((VIVO | 1) as i64);
        m[0][control::FLAGS] = entero(flag::CONTROL as i64);
        Tensor { m }
    };

    /// El id de la posición `p`.
    pub const fn id(&self, p: u8) -> u8 {
        self.m[0][control::ID + p as usize].0 as u8
    }

    pub const fn activas(&self) -> u8 {
        self.m[0][control::ACTIVAS].0 as u8
    }

    pub const fn encendida(&self, p: u8) -> bool {
        (p as usize) < MATRICES && self.activas() & (1 << p) != 0
    }

    pub const fn flags(&self) -> u16 {
        self.m[0][control::FLAGS].0 as u16
    }

    pub const fn flag(&self, f: u16) -> bool {
        self.flags() & f != 0
    }

    /// Pone o saca un flag (el de control no se toca).
    pub fn poner_flag(&mut self, f: u16, si: bool) {
        let f = f & !flag::CONTROL;
        let v = if si { self.flags() | f } else { self.flags() & !f };
        self.m[0][control::FLAGS] = entero(v as i64);
    }

    /// Enciende o apaga la posición `p` sin tocar sus datos (el control siempre queda).
    pub fn encender(&mut self, p: u8, si: bool) {
        if p == pos::CONTROL || p as usize >= MATRICES {
            return;
        }
        let a = if si { self.activas() | (1 << p) } else { self.activas() & !(1 << p) };
        self.m[0][control::ACTIVAS] = entero(a as i64);
    }

    /// La matriz de la posición `p` (para leer sus datos, nunca para cambiarlos).
    pub const fn matriz(&self, p: u8) -> &Matriz {
        &self.m[p as usize]
    }

    /// El avance del maquinado (mm/min).
    pub const fn avance(&self) -> Q64 {
        self.m[0][control::AVANCE]
    }

    /// Pone el avance del maquinado (mm/min).
    pub fn poner_avance(&mut self, mm_min: Q64) {
        self.m[0][control::AVANCE] = mm_min;
    }

    /// El número de tabla que lee la posición `p`.
    pub const fn tabla(&self, p: u8) -> usize {
        self.m[0][control::TABLA + p as usize].0 as usize
    }

    /// Pone la variante `i` con sus datos en su posición y la enciende.
    fn poner(&mut self, i: u8, datos: Matriz, tabla: u8) {
        let p = posicion(i);
        self.m[p as usize] = datos;
        self.m[0][control::ID + p as usize] = entero(i as i64);
        self.m[0][control::TABLA + p as usize] = entero(tabla as i64);
        self.encender(p, true);
    }

    // ── Las funciones de carga de cada variante ───────────────────────────

    /// **Vuelta (0x10, rota):** lee la tabla `tabla` (una vuelta de 2^`bits` puntos, de 2 en
    /// adelante: dos son un vaivén) desde `inicio`, alrededor de `pivote`. El sentido es el
    /// flag `HORARIO`.
    pub fn vuelta(&mut self, pivote: Punto2, bits: u8, inicio: u32, tabla: u8) -> Result<(), FueraDeDominio> {
        if bits == 0 || bits > 20 {
            return Err(fuera(id::VUELTA, "la vuelta tiene de 2 a 2^20 puntos"));
        }
        if inicio as u64 >= 1u64 << bits {
            return Err(fuera(id::VUELTA, "el inicio está fuera de la vuelta"));
        }
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::PIVOTE_X] = pivote.x;
        d[casilla::PIVOTE_Y] = pivote.y;
        d[casilla::BITS] = entero(bits as i64);
        d[casilla::INICIO] = entero(inicio as i64);
        self.poner(id::VUELTA, d, tabla);
        Ok(())
    }

    /// **Suma (0x20, eleva):** la Z parte de `z0` y suma `cantidad` repartida en `ticks`
    /// ticks (cada `ticks` ticks suma exacto; entre medio, redondeado al más cercano).
    pub fn suma(&mut self, z0: Q64, cantidad: Q64, ticks: u64) -> Result<(), FueraDeDominio> {
        let s = Suma::repartida(cantidad.0, ticks).map_err(|e| FueraDeDominio { id: id::SUMA, motivo: e.motivo })?;
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::Z0] = z0;
        d[casilla::CANTIDAD] = cantidad;
        d[casilla::TICKS] = entero(ticks as i64);
        d[casilla::ACUM] = entero(s.acum() as i64);
        self.poner(id::SUMA, d, 0);
        Ok(())
    }

    /// **Paso en XY (0x30, paso):** el punto se corre `d` repartido en `ticks` ticks (cada
    /// `ticks` ticks corre exacto; entre medio, redondeado al más cercano). Pasados los
    /// `ticks`, sigue corriendo al mismo ritmo.
    pub fn paso(&mut self, d: Punto2, ticks: u64) -> Result<(), FueraDeDominio> {
        let err = |e: FueraDeDominio| FueraDeDominio { id: id::PASO_XY, motivo: e.motivo };
        let (sx, sy) = (Suma::repartida(d.x.0, ticks).map_err(err)?, Suma::repartida(d.y.0, ticks).map_err(err)?);
        let mut m = [Q64::CERO; CASILLAS];
        m[casilla::DX] = d.x;
        m[casilla::DY] = d.y;
        m[casilla::TICKS] = entero(ticks as i64);
        m[casilla::ACUM_X] = entero(sx.acum() as i64);
        m[casilla::ACUM_Y] = entero(sy.acum() as i64);
        self.poner(id::PASO_XY, m, 0);
        Ok(())
    }

    /// **Cónica (0x40, ángulo):** en la vuelta t resta t·b[k] (la tabla `tabla`, la `b` de
    /// `tornillo::angulo`). Mismos bits, sentido e inicio que la vuelta a la que acompaña.
    pub fn conica(&mut self, bits: u8, inicio: u32, tabla: u8) -> Result<(), FueraDeDominio> {
        if bits == 0 || bits > 20 || inicio as u64 >= 1u64 << bits {
            return Err(fuera(id::CONICA, "la cónica tiene de 2 a 2^20 puntos y el inicio dentro"));
        }
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::BITS] = entero(bits as i64);
        d[casilla::INICIO] = entero(inicio as i64);
        self.poner(id::CONICA, d, tabla);
        Ok(())
    }

    /// **Tope (0x50, profundidad):** la Z queda entre `min` y `max`.
    pub fn tope(&mut self, min: Q64, max: Q64) -> Result<(), FueraDeDominio> {
        if min > max {
            return Err(fuera(id::TOPE, "el mínimo del tope es mayor que el máximo"));
        }
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::MIN] = min;
        d[casilla::MAX] = max;
        self.poner(id::TOPE, d, 0);
        Ok(())
    }

    /// **Tope con puentes (0x51, profundidad):** la Z queda entre `min` y `max` y, encima,
    /// no baja del piso de los puentes: `n` puentes en un camino de `largo` ticks, uno en el
    /// medio de cada n-ésimo, de `medio` ticks a cada lado, con la punta en `arriba`; al
    /// salir de cada uno baja `bajada` por mm de camino (1000 ticks). Lee la S de la cadena.
    #[allow(clippy::too_many_arguments)]
    pub fn puentes(&mut self, min: Q64, max: Q64, n: u32, largo: u64, medio: u64, arriba: Q64, bajada: Q64) -> Result<(), FueraDeDominio> {
        if min > max {
            return Err(fuera(id::PUENTES, "el mínimo del tope es mayor que el máximo"));
        }
        if n == 0 || largo == 0 || largo > 1u64 << 40 || bajada <= Q64::CERO {
            return Err(fuera(id::PUENTES, "hace falta al menos un puente, un camino y bajada positiva"));
        }
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::MIN] = min;
        d[casilla::MAX] = max;
        d[casilla::N_PUENTES] = entero(n as i64);
        d[casilla::LARGO_PUENTES] = entero(largo as i64);
        d[casilla::MEDIO] = entero(medio as i64);
        d[casilla::ARRIBA] = arriba;
        d[casilla::BAJADA] = bajada;
        self.poner(id::PUENTES, d, 0);
        Ok(())
    }

    /// **Cadena (0x68, trayectoria):** recorre un camino de la pieza de `largo` ticks desde
    /// el tick `s0`; cada tick es 1 µm (hacia atrás con el flag `ATRAS`). El tensor lleva la
    /// S (el índice); el punto en el plano es la lectura de la pieza en ese tick.
    pub fn cadena(&mut self, largo: u64, s0: u64) -> Result<(), FueraDeDominio> {
        if largo == 0 || largo > 1u64 << 40 || s0 > largo {
            return Err(fuera(id::CADENA, "la cadena mide de 1 a 2^40 ticks y empieza dentro"));
        }
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::LARGO] = entero(largo as i64);
        d[casilla::S0] = entero(s0 as i64);
        d[casilla::S] = entero(s0 as i64);
        self.poner(id::CADENA, d, 0);
        Ok(())
    }

    /// **Ciclo de agujeros (0x60–0x67, trayectoria):** el plano `r`, el `fondo`, la Z de
    /// `retorno`, el `picoteo` y la `espera` (el retorno a R, G99, es el flag `RETORNO_R`).
    /// Picoteo y rompevirutas sin picoteo son un taladrado (G81).
    ///
    /// Dominio: un id de ciclo; picoteo y espera ≥ 0; el fondo debajo de R.
    pub fn ciclo(&mut self, ciclo: u8, r: Q64, fondo: Q64, retorno: Q64, picoteo: Q64, espera: Q64) -> Result<(), FueraDeDominio> {
        if posicion(ciclo) != pos::TRAYECTORIA || ciclo > id::PICOTEO_RETIRO {
            return Err(fuera(ciclo, "ese id no es un ciclo de agujeros"));
        }
        if picoteo < Q64::CERO || espera < Q64::CERO {
            return Err(fuera(ciclo, "la espera y el picoteo no pueden ser negativos"));
        }
        if fondo >= r {
            return Err(fuera(ciclo, "el fondo del agujero queda arriba del plano R"));
        }
        let i = match ciclo {
            id::PICOTEO | id::ROMPEVIRUTAS if picoteo == Q64::CERO => id::TALADRADO,
            i => i,
        };
        let mut d = [Q64::CERO; CASILLAS];
        d[casilla::R] = r;
        d[casilla::FONDO] = fondo;
        d[casilla::RETORNO] = retorno;
        d[casilla::PICOTEO] = picoteo;
        d[casilla::ESPERA] = espera;
        self.poner(i, d, 0);
        Ok(())
    }

    /// El punto de la pieza donde trabaja el ciclo (cambia de agujero en agujero; el resto
    /// del tensor queda igual).
    pub fn punto(&mut self, p: Punto2) {
        self.m[pos::TRAYECTORIA as usize][casilla::PUNTO_X] = p.x;
        self.m[pos::TRAYECTORIA as usize][casilla::PUNTO_Y] = p.y;
    }

    /// Comprueba una vez que cada posición encendida tiene su tabla, y deja el tensor listo
    /// para correr. Desde ahí, cada tick no puede fallar.
    pub fn correr<'a>(self, tablas: &'a [&'a [Punto2]]) -> Result<Corrida<'a>, FueraDeDominio> {
        for p in [pos::ROTA, pos::ANGULO] {
            if !self.encendida(p) {
                continue;
            }
            let n = 1usize << self.m[p as usize][casilla::BITS].0;
            if tablas.get(self.tabla(p)).map(|t| t.len()) != Some(n) {
                return Err(fuera(self.id(p), "falta la tabla de la posición o no mide 2^bits"));
            }
        }
        Ok(Corrida { t: self, tablas })
    }
}

/// Un tensor con sus tablas comprobadas.
#[derive(Copy, Clone)]
pub struct Corrida<'a> {
    t: Tensor,
    tablas: &'a [&'a [Punto2]],
}

/// La lectura de una posición con vuelta (rota o ángulo), según el flag de sentido.
fn lectura(t: &Tensor, p: u8) -> Lectura {
    let m = &t.m[p as usize];
    match Lectura::fila(m[casilla::BITS].0 as u8, t.flag(flag::HORARIO)) {
        Ok(l) => l.con_offset(m[casilla::OFFSET].0 as u32),
        Err(_) => unreachable_lectura(),
    }
}

/// El centro del puente `k` de `n` en un camino de `largo` ticks: el medio de su n-ésimo,
/// al tick más cercano.
pub const fn centro_puente(largo: i64, n: i64, k: i64) -> i64 {
    (largo * (2 * k + 1) + n) / (2 * n)
}

/// El piso de los puentes en el tick `s`: `None` antes del puente de su tramo.
fn piso_puentes(m: &Matriz, s: i64) -> Option<Q64> {
    let (n, largo, medio) = (de_casilla(m[casilla::N_PUENTES]), de_casilla(m[casilla::LARGO_PUENTES]), de_casilla(m[casilla::MEDIO]));
    let k = (s * n / largo).clamp(0, n - 1);
    let centro = centro_puente(largo, n, k);
    if s < centro - medio {
        None
    } else if s <= centro + medio {
        Some(m[casilla::ARRIBA])
    } else {
        // Una sola multiplicación y división por lectura: no se acumula nada.
        let baja = ((s - centro - medio) as i128 * m[casilla::BAJADA].0 + TICKS_POR_MM as i128 / 2) / TICKS_POR_MM as i128;
        Some(Q64(m[casilla::ARRIBA].0 - baja))
    }
}

/// Los bits de la vuelta se comprobaron al cargarla (1 a 20): no se llega acá.
fn unreachable_lectura() -> Lectura {
    match Lectura::fila(1, false) {
        Ok(l) => l,
        Err(_) => panic!("la lectura de 2 puntos siempre existe"),
    }
}

impl Corrida<'_> {
    /// El tensor con el que corre (para leer sus matrices).
    pub const fn tensor(&self) -> &Tensor {
        &self.t
    }

    /// La S de la cadena (el tick); 0 si la trayectoria no es una cadena.
    pub const fn s(&self) -> i64 {
        if self.t.encendida(pos::TRAYECTORIA) && self.t.id(pos::TRAYECTORIA) == id::CADENA {
            de_casilla(self.t.m[pos::TRAYECTORIA as usize][casilla::S])
        } else {
            0
        }
    }

    fn indice(&self, p: u8) -> usize {
        lectura(&self.t, p).indice(0, self.t.m[p as usize][casilla::INICIO].0 as u32)
    }

    /// El punto de ahora: cada posición encendida aporta su operación, en orden. No mueve
    /// nada.
    pub fn punto(&self) -> Punto3 {
        let mut q = Punto3::ORIGEN;
        let t = &self.t;
        if t.encendida(pos::ROTA) {
            let m = &t.m[pos::ROTA as usize];
            let v = self.tablas[t.tabla(pos::ROTA)][self.indice(pos::ROTA)];
            q.x += m[casilla::PIVOTE_X] + v.x;
            q.y += m[casilla::PIVOTE_Y] + v.y;
        }
        if t.encendida(pos::ELEVA) {
            let m = &t.m[pos::ELEVA as usize];
            q.z += m[casilla::Z0] + m[casilla::SUMADO];
        }
        if t.encendida(pos::PASO) {
            let m = &t.m[pos::PASO as usize];
            q.x += m[casilla::SUMADO_X];
            q.y += m[casilla::SUMADO_Y];
        }
        if t.encendida(pos::ANGULO) {
            let m = &t.m[pos::ANGULO as usize];
            let b = self.tablas[t.tabla(pos::ANGULO)][self.indice(pos::ANGULO)];
            let vueltas = m[casilla::VUELTAS].0;
            q.x.0 -= b.x.0 * vueltas;
            q.y.0 -= b.y.0 * vueltas;
        }
        if t.encendida(pos::PROFUNDIDAD) {
            let m = &t.m[pos::PROFUNDIDAD as usize];
            q.z = q.z.clamp(m[casilla::MIN], m[casilla::MAX]);
            if t.id(pos::PROFUNDIDAD) == id::PUENTES {
                if let Some(piso) = piso_puentes(m, self.s()) {
                    q.z = q.z.max(piso);
                }
            }
        }
        if t.encendida(pos::TRAYECTORIA) {
            let m = &t.m[pos::TRAYECTORIA as usize];
            q.x += m[casilla::PUNTO_X];
            q.y += m[casilla::PUNTO_Y];
        }
        q
    }

    /// Salta `k` ticks de una vez: cada posición corre su lectura o su suma (lo mismo, bit a
    /// bit, que `k` ticks), y el estado queda en sus casillas.
    pub fn saltar(&mut self, k: u64) {
        if self.t.encendida(pos::ROTA) {
            let mut l = lectura(&self.t, pos::ROTA);
            l.saltar(k);
            self.t.m[pos::ROTA as usize][casilla::OFFSET] = entero(l.offset() as i64);
        }
        if self.t.encendida(pos::ELEVA) {
            let m = &mut self.t.m[pos::ELEVA as usize];
            if let Ok(s) = Suma::repartida(m[casilla::CANTIDAD].0, m[casilla::TICKS].0 as u64) {
                let mut s = s.con_acum(m[casilla::ACUM].0 as u64);
                m[casilla::SUMADO].0 += s.saltar(k);
                m[casilla::ACUM] = entero(s.acum() as i64);
            }
        }
        if self.t.encendida(pos::PASO) {
            let m = &mut self.t.m[pos::PASO as usize];
            let ticks = m[casilla::TICKS].0 as u64;
            for (d, sumado, acum) in [(casilla::DX, casilla::SUMADO_X, casilla::ACUM_X), (casilla::DY, casilla::SUMADO_Y, casilla::ACUM_Y)] {
                if let Ok(s) = Suma::repartida(m[d].0, ticks) {
                    let mut s = s.con_acum(m[acum].0 as u64);
                    m[sumado].0 += s.saltar(k);
                    m[acum] = entero(s.acum() as i64);
                }
            }
        }
        if self.t.encendida(pos::TRAYECTORIA) && self.t.id(pos::TRAYECTORIA) == id::CADENA {
            let atras = self.t.flag(flag::ATRAS);
            let m = &mut self.t.m[pos::TRAYECTORIA as usize];
            let k = k.min(1u64 << 41) as i64;
            let s = de_casilla(m[casilla::S]) + if atras { -k } else { k };
            m[casilla::S] = entero(s.clamp(0, de_casilla(m[casilla::LARGO])));
        }
        if self.t.encendida(pos::ANGULO) {
            // Cuántas veces la lectura llega al índice 0 en estos k ticks.
            let mut l = lectura(&self.t, pos::ANGULO);
            let n = 1u64 << self.t.m[pos::ANGULO as usize][casilla::BITS].0;
            let i = self.indice(pos::ANGULO) as u64;
            let hasta_cero = match (i, l.atras()) {
                (0, _) => n,
                (i, true) => i,
                (i, false) => n - i,
            };
            let m = &mut self.t.m[pos::ANGULO as usize];
            if k >= hasta_cero {
                m[casilla::VUELTAS].0 += (1 + (k - hasta_cero) / n) as i128;
            }
            l.saltar(k);
            m[casilla::OFFSET] = entero(l.offset() as i64);
        }
    }

    /// Un tick: el punto de ahora, y el tensor queda en el siguiente.
    pub fn tick(&mut self) -> Punto3 {
        let q = self.punto();
        self.saltar(1);
        q
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use funcion_mat::tornillo::{puntos_tabla, tamano};
    use std::vec;

    #[test]
    fn mide_lo_mismo_siempre() {
        // 7 matrices de 32 casillas de 16 bytes (Q64): el doble que con Q32.
        assert_eq!(core::mem::size_of::<Tensor>(), 7 * 32 * 16);
        let t = Tensor::VACIO;
        assert_eq!(t.activas(), VIVO | 1, "vivo y el control encendido");
        assert_eq!((t.id(pos::ROTA), t.flags()), (0, flag::CONTROL));
    }

    #[test]
    fn el_control_dirige_y_no_tiene_medidas() {
        let mut t = Tensor::VACIO;
        t.vuelta(Punto2::de_enteros(10, 20), 8, 5, 3).unwrap();
        t.suma(Q64::UNO, Q64::de_entero(-4), 256).unwrap();
        t.poner_flag(flag::HORARIO, true);
        let c = t.matriz(pos::CONTROL);
        assert_eq!(c[control::ID + pos::ROTA as usize].0, id::VUELTA as i128);
        assert_eq!(c[control::ID + pos::ELEVA as usize].0, id::SUMA as i128);
        assert_eq!(c[control::TABLA + pos::ROTA as usize].0, 3);
        assert_eq!(t.activas(), VIVO | 1 | (1 << pos::ROTA) | (1 << pos::ELEVA));
        assert!(t.flag(flag::HORARIO));
        assert!(c[control::LIBRE..].iter().all(|v| *v == Q64::CERO), "lo libre queda para direccionar");
        // Las medidas están en la matriz de su posición.
        assert_eq!(t.matriz(pos::ROTA)[casilla::PIVOTE_Y], Q64::de_entero(20));
    }

    #[test]
    fn apagar_una_posicion_no_toca_las_demas() {
        let bits = 8;
        let mut v = vec![Punto2::ORIGEN; 256];
        tamano(Q64::de_entero(5), bits, &mut v).unwrap();
        let mut t = Tensor::VACIO;
        t.vuelta(Punto2::de_enteros(100, 0), bits, 0, 0).unwrap();
        t.suma(Q64::de_entero(3), Q64::CERO, 1).unwrap();
        let tablas: [&[Punto2]; 1] = [&v];
        assert_eq!(t.correr(&tablas).unwrap().tick(), Punto3::de_enteros(105, 0, 3));
        t.encender(pos::ROTA, false);
        assert_eq!(t.correr(&tablas).unwrap().tick(), Punto3::de_enteros(0, 0, 3), "solo la Z");
        t.encender(pos::CONTROL, false);
        assert!(t.encendida(pos::CONTROL), "el control no se apaga");
    }

    #[test]
    fn saltar_da_lo_mismo_que_tick_a_tick() {
        use crate::recetas::rosca_conica;
        use funcion_mat::tornillo::angulo;
        let bits = 8;
        let (mut a, mut b) = (vec![Punto2::ORIGEN; 256], vec![Punto2::ORIGEN; 256]);
        for horario in [false, true] {
            let fl = if horario { flag::HORARIO } else { 0 };
            angulo(Q64::de_entero(10), Q64::de_fraccion(3, 64), bits, fl, &mut a, &mut b).unwrap();
            let mut t = rosca_conica(Punto2::de_enteros(1, 2), Q64::de_entero(3), bits, horario, 77, Q64::de_fraccion(3, 2)).unwrap();
            t.tope(Q64::de_entero(3), Q64::de_entero(7)).unwrap();
            let tablas: [&[Punto2]; 2] = [&a, &b];
            let (mut uno, mut salto) = (t.correr(&tablas).unwrap(), t.correr(&tablas).unwrap());
            for k in [1u64, 5, 178, 179, 256, 700, 1] {
                for _ in 0..k {
                    uno.tick();
                }
                salto.saltar(k);
                assert_eq!(uno.punto(), salto.punto(), "salto {k}");
            }
            // El tope dejó la Z en 7 (empezó en 3 y sube 1,5 por vuelta).
            assert_eq!(salto.punto().z, Q64::de_entero(7));
        }
    }

    #[test]
    fn la_suma_termina_exacta() {
        let mut t = Tensor::VACIO;
        let prof = Q64::de_fraccion(37, 10);
        t.suma(Q64::CERO, -prof, 3 * 256).unwrap();
        let mut c = t.correr(&[]).unwrap();
        c.saltar(3 * 256);
        assert_eq!(c.punto().z, -prof);
    }

    #[test]
    fn el_paso_corre_exacto_y_sigue() {
        let mut t = Tensor::VACIO;
        let d = Punto2::new(Q64::de_fraccion(-7, 3), Q64::de_fraccion(100, 7));
        assert!(t.paso(d, 0).is_err());
        t.paso(d, 7).unwrap();
        assert_eq!(t.id(pos::PASO), id::PASO_XY);
        let mut c = t.correr(&[]).unwrap();
        let mut ant = c.punto();
        for _ in 0..7 {
            let q = c.tick();
            assert!(q.y >= ant.y && q.x <= ant.x, "monótono");
            ant = q;
        }
        assert_eq!(c.punto(), Punto3::new(d.x, d.y, Q64::CERO), "a los 7 ticks, exacto");
        let mut s = t.correr(&[]).unwrap();
        s.saltar(21);
        c.saltar(14);
        assert_eq!(c.punto(), s.punto(), "saltar da lo mismo");
        assert_eq!(s.punto(), Punto3::new(d.x * Q64::de_entero(3), d.y * Q64::de_entero(3), Q64::CERO), "sigue al mismo ritmo");
    }

    #[test]
    fn la_cadena_lleva_la_s_y_la_rampa_con_tope() {
        // 10 mm de camino (10 000 ticks); la rampa baja 0,5 en los primeros 4000 y el tope la
        // deja ahí.
        let mut t = Tensor::VACIO;
        assert!(t.cadena(0, 0).is_err());
        assert!(t.cadena(10, 11).is_err());
        t.cadena(10_000, 0).unwrap();
        t.suma(Q64::CERO, -Q64::MEDIO, 4000).unwrap();
        t.tope(-Q64::MEDIO, Q64::CERO).unwrap();
        let mut c = t.correr(&[]).unwrap();
        c.saltar(2000);
        assert_eq!((c.s(), c.punto().z), (2000, Q64::de_fraccion(-1, 4)));
        c.saltar(5000);
        assert_eq!((c.s(), c.punto().z), (7000, -Q64::MEDIO), "pasada la rampa, el tope");
        c.saltar(9000);
        assert_eq!(c.s(), 10_000, "no pasa el largo");
        // Hacia atrás: la S baja y la Z sigue con lo recorrido.
        t.poner_flag(flag::ATRAS, true);
        t.cadena(10_000, 10_000).unwrap();
        let mut c = t.correr(&[]).unwrap();
        c.saltar(1000);
        assert_eq!((c.s(), c.punto().z), (9000, Q64::de_fraccion(-1, 8)));
        c.saltar(20_000);
        assert_eq!(c.s(), 0, "no baja de 0");
    }

    #[test]
    fn los_puentes_levantan_la_z() {
        // Camino de 100 000 ticks con 2 puentes (en 25 000 y 75 000), de 5000 a cada lado,
        // arriba en −1; el corte va a −6 y al salir baja 0,5 por mm.
        let mut t = Tensor::VACIO;
        let bajada = Q64::MEDIO;
        assert!(t.puentes(Q64::CERO, Q64::CERO, 0, 100_000, 5000, Q64::CERO, bajada).is_err());
        assert_eq!(centro_puente(100_000, 2, 1), 75_000);
        t.cadena(100_000, 0).unwrap();
        t.suma(Q64::de_entero(-6), Q64::CERO, 1).unwrap();
        t.puentes(Q64::de_entero(-6), Q64::CERO, 2, 100_000, 5000, -Q64::UNO, bajada).unwrap();
        let c0 = t.correr(&[]).unwrap();
        let z = |s: u64| {
            let mut c = c0;
            c.saltar(s);
            c.punto().z
        };
        assert_eq!(z(19_999), Q64::de_entero(-6), "antes del puente");
        assert_eq!(z(20_000), -Q64::UNO, "empieza el puente (su primer tick es del puente)");
        assert_eq!(z(30_000), -Q64::UNO, "termina el puente");
        assert_eq!(z(34_000), Q64::de_entero(-3), "bajando");
        assert_eq!(z(45_000), Q64::de_entero(-6), "abajo otra vez");
        assert_eq!(z(75_000), -Q64::UNO, "el segundo");
    }

    #[test]
    fn el_ciclo_y_el_punto_de_la_pieza() {
        let (r, fondo) = (Q64::UNO, Q64::de_entero(-6));
        let mut t = Tensor::VACIO;
        assert!(t.ciclo(id::VUELTA, r, fondo, r, Q64::UNO, Q64::CERO).is_err());
        assert!(t.ciclo(id::PICOTEO, r, fondo, r, -Q64::UNO, Q64::CERO).is_err());
        assert_eq!(t.ciclo(id::PICOTEO, fondo, r, r, Q64::UNO, Q64::CERO).unwrap_err().motivo, "el fondo del agujero queda arriba del plano R");
        t.ciclo(id::PICOTEO, r, fondo, r, Q64::CERO, Q64::CERO).unwrap();
        assert_eq!(t.id(pos::TRAYECTORIA), id::TALADRADO, "picoteo 0 es taladrado");
        t.ciclo(id::ESPERA, r, fondo, Q64::de_entero(10), Q64::CERO, Q64::MEDIO).unwrap();
        t.punto(Punto2::de_enteros(30, 40));
        assert_eq!(t.correr(&[]).unwrap().punto(), Punto3::de_enteros(30, 40, 0));
        assert_eq!(t.matriz(pos::TRAYECTORIA)[casilla::ESPERA], Q64::MEDIO);
    }

    #[test]
    fn rechaza_lo_que_no_cierra() {
        let mut t = Tensor::VACIO;
        assert!(t.vuelta(Punto2::ORIGEN, 0, 0, 0).is_err());
        assert!(t.vuelta(Punto2::ORIGEN, 8, 256, 0).is_err());
        assert!(t.tope(Q64::UNO, Q64::CERO).is_err());
        assert!(t.suma(Q64::CERO, Q64::UNO, 0).is_err());
        t.vuelta(Punto2::ORIGEN, 8, 0, 2).unwrap();
        let v = vec![Punto2::ORIGEN; puntos_tabla(8)];
        let una: [&[Punto2]; 1] = [&v];
        assert!(t.correr(&una).is_err(), "pide la tabla 2 y hay una sola");
        let mut t = Tensor::VACIO;
        t.vuelta(Punto2::ORIGEN, 9, 0, 0).unwrap();
        assert!(t.correr(&una).is_err(), "la tabla no mide 2^9");
    }
}
