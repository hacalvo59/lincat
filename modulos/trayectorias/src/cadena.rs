//! Sobre la línea con el tensor: el grabado y los contornos que van por la línea del
//! dibujo (abiertos, o sin radio). Todo en Q64.
//!
//! - **Trayectoria, Cadena (0x68):** el tensor recorre las líneas y arcos de la pieza. Un
//!   tick es 1 µm de camino; el tensor lleva la S y la pieza da el punto. Cada G1, G2 o G3
//!   sale con los puntos del dibujo.
//! - **Eleva, Suma en Z (0x20):** la rampa, repartida en los µm que dura.
//! - **Profundidad, Tope (0x50) o Tope con puentes (0x51):** la Z no pasa del nivel; con
//!   puentes, no baja del piso de cada puente.
//!
//! Un tramo (de una S a otra, hacia adelante o hacia atrás) es el mismo tensor con otros
//! datos: la cadena desde donde arranca, la rampa y el tope.

use dibujo::contorno::{Elemento, Figura};
use crate::generador::{ErrorGenerar, Escritor, Guia, ParametrosCorte};
use crate::pasadas::{niveles, Recorrido};
use crate::recorte::{cuerdas, Bordes};
use motor::q64::{Ancho, Punto2, Q64};
use tabla::flag;
use tensor::{Corrida, Tensor, TICKS_POR_MM};

/// Pendiente de la rampa: tangente de 3° (0,0524, la misma de siempre).
const PENDIENTE: Q64 = Q64::de_fraccion(524, 10_000);
/// Bajada al salir de un puente (mm de Z por mm de camino).
const BAJADA_PUENTE: Q64 = Q64::MEDIO;
/// Ancho que queda de cada puente (mm).
pub const ANCHO_PUENTE: Q64 = Q64::de_entero(6);
/// Alto de cada puente (mm), sin pasar de medio espesor.
pub const ALTO_PUENTE: Q64 = Q64::de_entero(2);
/// Lo más que se cuenta de sobrepasada al reservar la bajada de un puente (mm).
const SOBREPASADA_MAX: Q64 = Q64::de_entero(2);
/// Cuánto se aparta una cuerda del arco que reemplaza (mm).
const CUERDA: Q64 = Q64::de_fraccion(4, 1000);
/// Radios de un arco que el intérprete toma por iguales (admite 0,002).
const RADIOS_IGUALES: Q64 = Q64::de_fraccion(19, 10_000);
/// Diferencia de Z que ya es un movimiento (mm).
const DZ: Q64 = Q64::de_fraccion(1, 10_000);
/// Diferencia de pendiente (en crudo, entre dos ticks) que ya es un quiebre del recorrido:
/// 64·2⁻³² mm (≈ 1,5·10⁻⁸), el mismo umbral que en Q32.
const QUIEBRE: i128 = 64 << 32;
/// Un corte tan cerca de una punta que no la parte (mm).
const CERCA: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Saltos de un tramo, como mucho (uno por puente).
const MAX_SALTOS: usize = 256;
/// Cortes de un tramo, como mucho (seis por puente).
const MAX_CORTES: usize = 2048;

/// Mm → ticks (µm), al más cercano: lo único que redondea al cargar una posición.
fn ticks(v: Q64) -> i64 {
    ((v.0.saturating_mul(1000) + (1 << 63)) >> 64) as i64
}

/// Lo que mide una figura.
fn largo_figura(f: &Figura) -> Q64 {
    match *f {
        Figura::Linea { a, b } => (b - a).longitud(),
        Figura::Arco { r, barrido, .. } => r.mul(barrido.abs()),
    }
}

/// Lo que mide un camino de la pieza (mm).
pub(crate) fn largo_camino(figs: &[Elemento]) -> Q64 {
    figs.iter().fold(Q64::CERO, |s, e| s + largo_figura(&e.figura))
}

/// De dónde salen las figuras que recorre la cadena.
#[derive(Copy, Clone)]
pub(crate) enum Figuras<'a> {
    /// Las de la pieza, tal cual.
    Pieza(&'a [Elemento]),
    /// Figuras sueltas (una fila de una cajera).
    Lista(&'a [Figura]),
    /// Un camino compensado (el offset de `recorte`).
    Camino(Recorrido<'a>),
}

impl Figuras<'_> {
    fn n(&self) -> usize {
        match self {
            Figuras::Pieza(e) => e.len(),
            Figuras::Lista(f) => f.len(),
            Figuras::Camino(r) => r.n(),
        }
    }

    fn figura(&self, i: usize) -> Figura {
        match self {
            Figuras::Pieza(e) => e[i].figura,
            Figuras::Lista(f) => f[i],
            Figuras::Camino(r) => r.figura(i),
        }
    }

    fn largo(&self) -> Q64 {
        (0..self.n()).fold(Q64::CERO, |s, i| s + largo_figura(&self.figura(i)))
    }
}

/// Los puentes de un camino (los datos que carga el tope con puentes, en ticks).
#[derive(Copy, Clone)]
pub(crate) struct Puentes {
    n: u32,
    /// Medio ancho en ticks (puente + radio).
    medio: u64,
    arriba: Q64,
}

impl Puentes {
    /// Los que entran en `largo` mm (ninguno = `None`): cada uno con lugar para su bajada y
    /// un resto que se corte del todo. `espesor` es lo que hay debajo de la superficie.
    pub fn repartir(cantidad: u8, largo: Q64, radio: Q64, espesor: Q64) -> Option<Puentes> {
        let alto = ALTO_PUENTE.min(espesor.mul(Q64::MEDIO));
        let medio = ANCHO_PUENTE.mul(Q64::MEDIO) + radio;
        let lugar = (medio + (alto + SOBREPASADA_MAX) / BAJADA_PUENTE + radio) * Q64::de_entero(2);
        // Un camino que mide justo lo que piden n puentes los tiene (sin depender de un crudo).
        let n = (cantidad as i64).min(((largo + JUSTO) / lugar).piso()).max(0) as u32;
        (n > 0).then(|| Puentes { n, medio: ticks(medio).max(0) as u64, arriba: alto - espesor })
    }
}

/// Dónde está la punta.
#[derive(Copy, Clone)]
pub(crate) struct Punta {
    pub p: Punto2,
    pub z: Q64,
}

/// Un pedazo de figura, del punto `a` al `b`; si es arco, su centro, radio, ángulo de
/// partida y barrido (con signo).
#[derive(Copy, Clone)]
struct Pedazo {
    a: Punto2,
    b: Punto2,
    arco: Option<(Punto2, Q64, Q64, Q64)>,
}

impl Pedazo {
    fn largo(&self) -> Q64 {
        match self.arco {
            Some((_, r, _, barrido)) => r.mul(barrido.abs()),
            None => (self.b - self.a).longitud(),
        }
    }
}

/// Lo que se perdona al comparar una distancia con la resolución del programa (mm): una
/// distancia que cae justo en el límite no depende de un crudo de redondeo.
const JUSTO: Q64 = Q64::de_fraccion(1, 1_000_000);

/// ¿Más lejos que `d` (al cuadrado, sin raíz)? Justo `d` no es más lejos.
fn lejos(a: Punto2, b: Punto2, d: Q64) -> bool {
    let (dx, dy) = ((a.x - b.x).0, (a.y - b.y).0);
    let d = d + JUSTO;
    Ancho::mul(dx, dx) + Ancho::mul(dy, dy) > Ancho::mul(d.0, d.0)
}

/// ¿Más cerca que `d`? Justo `d` no es más cerca.
fn menos_que(a: Punto2, b: Punto2, d: Q64) -> bool {
    let (dx, dy) = ((a.x - b.x).0, (a.y - b.y).0);
    let d = (d - JUSTO).max(Q64::CERO);
    Ancho::mul(dx, dx) + Ancho::mul(dy, dy) < Ancho::mul(d.0, d.0)
}

/// Sube, va en rápido hasta `p` y baja despacio hasta `z` (donde no hay material).
pub(crate) fn ir<F: FnMut(&[u8])>(p: Punto2, z: Q64, par: &ParametrosCorte, w: &mut Escritor<F>) -> Punta {
    w.texto("G0").palabra('Z', par.z_seguro).fin();
    w.texto("G0").palabra('X', p.x).palabra('Y', p.y).fin();
    // Plano de avance: en rápido hasta ahí (si queda por encima de donde baja).
    if let Some(za) = par.z_avance.filter(|za| *za > z) {
        w.texto("G0").palabra('Z', za).fin();
    }
    w.texto("G1").palabra('Z', z).avance(par.avance_z).fin();
    Punta { p, z }
}

/// Corta en recto hasta `p` a la altura de ahora.
pub(crate) fn recta<F: FnMut(&[u8])>(p: Punto2, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) {
    w.texto("G1").palabra('X', p.x).palabra('Y', p.y).avance(par.avance).fin();
    punta.p = p;
}

/// La figura como pedazo para escribir.
fn pedazo(f: &Figura) -> Pedazo {
    let arco = match *f {
        Figura::Arco { c, r, ang, barrido } => Some((c, r, ang, barrido)),
        Figura::Linea { .. } => None,
    };
    Pedazo { a: f.inicio(), b: f.fin(), arco }
}

/// Entrada en hélice de una cajera: vueltas alrededor de un centro, bajando, que empiezan
/// y terminan en el punto donde arranca la fila (pendiente de la rampa, 3°).
#[derive(Copy, Clone)]
pub(crate) struct Helice {
    centro: Punto2,
    radio: Q64,
    /// Ángulo del punto de arranque visto desde el centro.
    ang: Q64,
    antihorario: bool,
}

impl Helice {
    /// Hélice que arranca en `a` con el centro corrido `radio` en la dirección `u` (unitaria,
    /// hacia adentro de la fila). Concordante (por dentro): antihoraria.
    pub fn nueva(a: Punto2, u: Punto2, radio: Q64, antihorario: bool) -> Helice {
        let centro = a + u.escalar(radio);
        Helice { centro, radio, ang: (a - centro).angulo(), antihorario }
    }

    fn vuelta(&self) -> Figura {
        Figura::Arco { c: self.centro, r: self.radio, ang: self.ang, barrido: if self.antihorario { Q64::TAU } else { -Q64::TAU } }
    }

    /// ¿Entra la fresa (radio `radio`) en toda la vuelta, sin tocar el borde ni las islas?
    pub fn libre(&self, bordes: &Bordes, radio: Q64) -> bool {
        let mut ok = true;
        cuerdas(&self.vuelta(), &mut |a, b| ok &= bordes.libre(a, b, radio));
        ok
    }

    /// Baja de `za` a `zb` dando vueltas y da una vuelta más, plana, en el fondo.
    pub fn bajar<F: FnMut(&[u8])>(&self, za: Q64, zb: Q64, par: &ParametrosCorte, w: &mut Escritor<F>) -> Punta {
        let t = self.vuelta();
        let mut punta = ir(t.inicio(), za, par, w);
        let largo = largo_figura(&t).max(CERCA);
        let vueltas = (-(-((za - zb) / largo.mul(PENDIENTE))).piso()).clamp(1, 64);
        let pz = pedazo(&t);
        let mut z = za;
        for k in 1..=vueltas {
            let sig = za + Q64((zb.0 - za.0) * k as i128 / vueltas as i128);
            escribir(&pz, z, sig, &mut punta, par, w);
            z = sig;
        }
        escribir(&pz, zb, zb, &mut punta, par, w);
        punta
    }
}

/// El camino que recorre el tensor. Las posiciones son ticks (1 µm de camino): el punto que
/// se escribe es la lectura de la pieza en su tick (el dato no se toca).
pub(crate) struct Cadena<'a> {
    figs: Figuras<'a>,
    /// El largo del camino (mm) y en ticks.
    largo: Q64,
    ticks: i64,
    cerrado: bool,
    puentes: Option<Puentes>,
}

/// El punto de la figura `f` (que ocupa los ticks `s0`..`s1`) en el tick `t`: con una sola
/// multiplicación y división; las puntas, las del dibujo.
fn lectura(f: &Figura, s0: i64, s1: i64, t: i64) -> Punto2 {
    if t <= s0 {
        return f.inicio();
    }
    if t >= s1 {
        return f.fin();
    }
    let (num, den) = (Q64((t - s0) as i128), Q64((s1 - s0) as i128));
    match *f {
        Figura::Linea { a, b } => Punto2::new(a.x + (b.x - a.x).mul_div(num, den), a.y + (b.y - a.y).mul_div(num, den)),
        Figura::Arco { c, r, ang, barrido } => c.polar(r, ang + barrido.mul_div(num, den)),
    }
}

/// El ángulo del arco `f` en el tick `t` (los mismos ticks que `lectura`).
fn angulo_en(f: &Figura, s0: i64, s1: i64, t: i64) -> Q64 {
    match *f {
        Figura::Arco { ang, barrido, .. } => ang + barrido.mul_div(Q64((t.clamp(s0, s1) - s0) as i128), Q64((s1 - s0).max(1) as i128)),
        Figura::Linea { .. } => Q64::CERO,
    }
}

impl<'a> Cadena<'a> {
    /// La cadena de esas figuras (`None` si no llega a un tick).
    pub fn nueva(figs: Figuras<'a>, cerrado: bool, puentes: Option<Puentes>) -> Option<Cadena<'a>> {
        let largo = figs.largo();
        let n = ticks(largo);
        (n >= 1).then_some(Cadena { figs, largo, ticks: n, cerrado, puentes })
    }

    pub fn largo(&self) -> Q64 {
        self.largo
    }

    pub fn cerrada(&self) -> bool {
        self.cerrado
    }

    /// Los puentes (los que entran en esta cadena).
    pub fn con_puentes(self, puentes: Option<Puentes>) -> Cadena<'a> {
        Cadena { puentes, ..self }
    }

    /// Donde empieza.
    pub fn inicio(&self) -> Punto2 {
        self.figs.figura(0).inicio()
    }

    /// Recorre las figuras con los ticks que ocupa cada una (de la suma de sus largos, sin
    /// guardar nada por figura), hacia adelante o hacia atrás.
    fn cada_figura(&self, atras: bool, f: &mut dyn FnMut(&Figura, i64, i64) -> bool) {
        let n = self.figs.n();
        if atras {
            let mut acum = self.largo;
            for i in (0..n).rev() {
                let fig = self.figs.figura(i);
                let s1 = ticks(acum);
                acum -= largo_figura(&fig);
                if !f(&fig, ticks(acum), s1) {
                    return;
                }
            }
        } else {
            let mut acum = Q64::CERO;
            for i in 0..n {
                let fig = self.figs.figura(i);
                let s0 = ticks(acum);
                acum += largo_figura(&fig);
                if !f(&fig, s0, ticks(acum)) {
                    return;
                }
            }
        }
    }

    /// Punto y dirección (unitaria) a `s` mm del principio (su tick).
    pub fn punto_y_direccion(&self, s: Q64) -> (Punto2, Punto2) {
        let t = ticks(s).clamp(0, self.ticks);
        let mut res = (self.inicio(), Punto2::new(Q64::UNO, Q64::CERO));
        self.cada_figura(false, &mut |f, s0, s1| {
            let p = lectura(f, s0, s1, t);
            let dir = match *f {
                Figura::Linea { a, b } => (b - a).normalizar(),
                Figura::Arco { barrido, .. } => {
                    let radial = Punto2::ORIGEN.polar(Q64::UNO, angulo_en(f, s0, s1, t));
                    if barrido < Q64::CERO { -radial.izquierda() } else { radial.izquierda() }
                }
            };
            res = (p, dir);
            t > s1
        });
        res
    }

    /// Una vuelta entera a la altura `z` (sin rampa).
    pub fn vuelta<F: FnMut(&[u8])>(&self, z: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        self.tramo(0, self.ticks, z, z, 0, punta, par, w)
    }

    /// Desde el principio hasta `s` mm (el solape antes de salir).
    pub fn hasta<F: FnMut(&[u8])>(&self, s: Q64, z: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let t = ticks(s).min(self.ticks);
        if t > 0 {
            self.tramo(0, t, z, z, 0, punta, par, w)?;
        }
        Ok(())
    }

    /// La corta por niveles de Z (rampa, cuña y puentes) y sube al final.
    pub fn cortar<F: FnMut(&[u8])>(&self, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let inicio = self.inicio();
        let mut punta: Option<Punta> = None;
        let mut ultima = (par.z_superficie, par.z_superficie);
        for (za, zb) in niveles(par) {
            let mut q = match punta {
                // Cerrado: se sigue bajando sin levantar.
                Some(q) if self.cerrado => q,
                _ => ir(inicio, if par.rampa { za } else { zb }, par, w),
            };
            self.pasada(za, zb, &mut q, par, w)?;
            punta = Some(q);
            ultima = (za, zb);
        }
        if let Some(q) = punta.as_mut() {
            self.rematar(ultima.0, ultima.1, q, par, w)?;
        }
        w.texto("G0").palabra('Z', par.z_seguro).fin();
        Ok(())
    }

    /// Un tramo del tick `desde` al `hasta` (hacia atrás si es menor): la Z va de `z0` a `z1`
    /// en los primeros `rampa` ticks y después queda en `z1` (o sobre los puentes). Cada
    /// punto que se escribe es la lectura del tensor en su tick.
    #[allow(clippy::too_many_arguments)]
    fn tramo<F: FnMut(&[u8])>(&self, desde: i64, hasta: i64, z0: Q64, z1: Q64, rampa: i64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let n = (hasta - desde).abs();
        if n == 0 {
            return Ok(());
        }
        let atras = hasta < desde;
        let rampa = rampa.clamp(0, n);
        // El tensor: la cadena desde donde arranca, la rampa y el tope (o el tope con puentes).
        let mut t = Tensor::VACIO;
        t.poner_flag(flag::ATRAS, atras);
        t.cadena(self.ticks as u64, desde.clamp(0, self.ticks) as u64)?;
        if rampa > 0 {
            t.suma(z0, z1 - z0, rampa as u64)?;
        } else {
            t.suma(z1, Q64::CERO, 1)?;
        }
        let (lo, hi) = (z0.min(z1), z0.max(z1));
        match self.puentes {
            Some(p) => t.puentes(lo, hi, p.n, self.ticks as u64, p.medio, p.arriba, BAJADA_PUENTE)?,
            None => t.tope(lo, hi)?,
        }
        let c0 = t.correr(&[])?;
        // La lectura de la Z a `k` ticks recorridos (el tensor salta; no se mueve nada).
        let z = |k: i64| {
            let mut c: Corrida = c0;
            c.saltar(k.clamp(0, n) as u64);
            c.punto().z
        };
        let s_de = |k: i64| if atras { desde - k } else { desde + k };
        let k_de = |s: i64| if atras { desde - s } else { s - desde };

        // Dónde puede quebrarse la lectura: el fin de la rampa y, con puentes, sus bordes y
        // los cruces de sus bajadas con la rampa y con lo plano. Se calcula aproximado y se
        // busca el tick donde la lectura cambia de pendiente de verdad.
        let mut cortes = [0i64; MAX_CORTES];
        let mut nc = 0;
        // Los saltos no se adivinan: son los bordes de entrada de los puentes, cuyos ticks se
        // cargan. El salto va en el primer tick del valor nuevo (hacia adelante, el primero
        // del puente; hacia atrás, el primero fuera de él), si la Z de verdad cambia ahí.
        let mut saltos = [0i64; MAX_SALTOS];
        let mut nsaltos = 0;
        let mut poner = |k: i64| {
            if k > 0 && k < n && nc < MAX_CORTES {
                cortes[nc] = k;
                nc += 1;
            }
        };
        if rampa > 0 {
            poner(rampa);
        }
        if let Some(p) = self.puentes {
            let (np, l, m) = (p.n as i64, self.ticks, p.medio as i64);
            let (s_lo, s_hi) = (desde.min(hasta), desde.max(hasta));
            let por_mm = Q64::de_entero(TICKS_POR_MM as i64);
            // La rampa por tick, con su signo en el sentido de la S.
            let dz = if rampa > 0 { (z1 - z0) / Q64::de_entero(rampa) } else { Q64::CERO };
            let baja = BAJADA_PUENTE / por_mm;
            for k in (s_lo * np / l).clamp(0, np - 1)..=(s_hi * np / l).clamp(0, np - 1) {
                let c = tensor::centro_puente(l, np, k);
                let fin = c + m;
                // Hay salto si la Z cambia ahí más del doble de lo que venía cambiando por tick
                // (más un nanómetro); si no, el borde es un quiebre más.
                let ks = if atras { k_de(c - m) + 1 } else { k_de(c - m) };
                if ks > 0 && ks < n {
                    let antes = if ks >= 2 { (z(ks - 1) - z(ks - 2)).abs() } else { Q64::CERO };
                    if (z(ks) - z(ks - 1)).abs() > antes + antes + Q64::de_fraccion(1, 1_000_000_000) && nsaltos < MAX_SALTOS {
                        saltos[nsaltos] = ks;
                        nsaltos += 1;
                    } else {
                        poner(ks);
                    }
                }
                poner(k_de(fin));
                for v in [z0, z1] {
                    poner(k_de(fin + ((p.arriba - v) / baja).piso()));
                }
                // Cruces de la rampa con lo alto del puente y con su bajada (en ticks recorridos).
                if dz != Q64::CERO {
                    poner(((p.arriba - z0) / dz).piso());
                    let sentido = if atras { -baja } else { baja };
                    let den = dz + sentido;
                    if den != Q64::CERO {
                        let arr = p.arriba - Q64((desde - fin) as i128 * baja.0);
                        poner(((arr - z0) / den).piso());
                    }
                }
            }
        }
        let saltos = &saltos[..nsaltos];
        // Cada candidato se ubica en el tick exacto del quiebre (a lo sumo unos ticks de lo
        // calculado) y solo quedan los que de verdad quiebran. Junto a un salto no se busca:
        // el salto ya parte ahí.
        let quiebre = |k: i64| ((z(k + 1) - z(k)) - (z(k) - z(k - 1))).abs().0;
        let mut utiles = 0;
        for i in 0..nc {
            let c = cortes[i];
            let cerca_de_salto = |k: i64| saltos.iter().any(|&s| (k - s).abs() <= 1);
            let mejor = (c - 4..=c + 4).filter(|&k| k > 0 && k < n && !cerca_de_salto(k)).max_by_key(|&k| quiebre(k));
            if let Some(k) = mejor.filter(|&k| quiebre(k) > QUIEBRE) {
                cortes[utiles] = k;
                utiles += 1;
            }
        }
        for &k in saltos {
            if utiles < MAX_CORTES {
                cortes[utiles] = k;
                utiles += 1;
            }
        }
        let cortes = &mut cortes[..utiles];
        cortes.sort_unstable();
        let mut distintos = 0;
        for i in 0..cortes.len() {
            if distintos == 0 || cortes[i] != cortes[distintos - 1] {
                cortes[distintos] = cortes[i];
                distintos += 1;
            }
        }
        let cortes = &cortes[..distintos];

        // Recorre las figuras en el orden del tramo, partidas en los cortes. Cada punta es la
        // lectura de su tick; si un pedazo termina en un salto, termina con la lectura de su
        // último tick y el salto queda vertical.
        let (s_lo, s_hi) = (desde.min(hasta), desde.max(hasta));
        self.cada_figura(atras, &mut |f, s0, s1| {
            let (a, b) = (s0.max(s_lo), s1.min(s_hi));
            if b <= a {
                return true;
            }
            let (ka, kb) = if atras { (k_de(b), k_de(a)) } else { (k_de(a), k_de(b)) };
            let mut previo = ka;
            for kv in cortes.iter().copied().filter(|&k| k > ka && k < kb).chain(core::iter::once(kb)) {
                let ku = previo;
                previo = kv;
                let zu = z(ku);
                let zv = if saltos.contains(&kv) { z(kv - 1) } else { z(kv) };
                let (su, sv) = (s_de(ku), s_de(kv));
                let arco = match *f {
                    Figura::Arco { c, r, .. } => {
                        let (au, av) = (angulo_en(f, s0, s1, su), angulo_en(f, s0, s1, sv));
                        Some((c, r, au, av - au))
                    }
                    Figura::Linea { .. } => None,
                };
                escribir(&Pedazo { a: lectura(f, s0, s1, su), b: lectura(f, s0, s1, sv), arco }, zu, zv, punta, par, w);
            }
            true
        });
        Ok(())
    }

    /// De `s0` a `s1` (ticks) como un camino abierto: entra en rampa (ida y vuelta) si la
    /// herramienta lo pide y termina con una pasada plana a `zb` (remecanizado).
    #[allow(clippy::too_many_arguments)]
    fn abierto<F: FnMut(&[u8])>(&self, s0: i64, s1: i64, za: Q64, zb: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let l = s1 - s0;
        let rampa = self.rampa(za, zb, par);
        if rampa > 0 && l > 0 {
            if rampa <= l {
                self.tramo(s0, s0 + rampa, za, zb, rampa, punta, par, w)?;
                self.tramo(s0 + rampa, s0, zb, zb, 0, punta, par, w)?;
            } else {
                let idas = 2 * ((rampa + 2 * l - 1) / (2 * l)).clamp(1, 24);
                let mut z = za;
                for k in 1..=idas {
                    let sig = parte_de(za, zb, k, idas);
                    let (a, b) = if k % 2 == 1 { (s0, s1) } else { (s1, s0) };
                    self.tramo(a, b, z, sig, l, punta, par, w)?;
                    z = sig;
                }
            }
        }
        self.tramo(s0, s1, zb, zb, 0, punta, par, w)
    }

    /// Como `tramo_abierto`, pero en una vuelta cerrada `s1` puede pasar el largo (el tramo
    /// cruza la costura): se sigue desde el principio.
    #[allow(clippy::too_many_arguments)]
    pub fn tramo_cerrado<F: FnMut(&[u8])>(&self, s0: Q64, s1: Q64, za: Q64, zb: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let (l, s0, s1) = (self.ticks, ticks(s0), ticks(s1));
        if s1 <= l {
            return self.abierto(s0, s1, za, zb, punta, par, w);
        }
        // La rampa, en la parte más larga; después, todo plano cruzando la costura.
        let (antes, despues) = (l - s0, s1 - l);
        if za > zb {
            if antes >= despues {
                self.abierto(s0, l, za, zb, punta, par, w)?;
                self.tramo(l, s0, zb, zb, 0, punta, par, w)?;
            } else {
                // Llegar al principio y bajar en rampa ahí.
                self.tramo(s0, l, za, za, 0, punta, par, w)?;
                self.abierto(0, despues, za, zb, punta, par, w)?;
                self.tramo(despues, 0, zb, zb, 0, punta, par, w)?;
                // El principio es el final: volver por el final hasta el inicio del tramo, ya abajo.
                self.tramo(l, s0, zb, zb, 0, punta, par, w)?;
            }
        }
        self.tramo(s0, l, zb, zb, 0, punta, par, w)?;
        self.tramo(0, despues, zb, zb, 0, punta, par, w)
    }

    /// Los ticks de rampa que hacen falta para bajar de `za` a `zb` (se cargan una vez).
    fn rampa(&self, za: Q64, zb: Q64, par: &ParametrosCorte) -> i64 {
        if par.rampa { ticks((za - zb) / PENDIENTE).max(0) } else { 0 }
    }

    /// Baja de `za` a `zb` y deja cortada la vuelta entera. Cerrado: hélice a lo largo del
    /// contorno (la cuña la quita la vuelta siguiente o `rematar`). Abierto: rampa de ida y
    /// vuelta y después el recorrido completo.
    pub fn pasada<F: FnMut(&[u8])>(&self, za: Q64, zb: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        let l = self.ticks;
        let rampa = self.rampa(za, zb, par);
        if self.cerrado {
            let vueltas = ((rampa + l - 1) / l).clamp(1, 12);
            let mut z = za;
            for k in 1..=vueltas {
                let sig = parte_de(za, zb, k, vueltas);
                self.tramo(0, l, z, sig, (rampa / vueltas).min(l), punta, par, w)?;
                z = sig;
            }
            return Ok(());
        }
        self.abierto(0, l, za, zb, punta, par, w)
    }

    /// Quita la cuña que dejó la última rampa de un recorrido cerrado.
    pub fn rematar<F: FnMut(&[u8])>(&self, za: Q64, zb: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
        if self.cerrado && par.rampa {
            self.tramo(0, ticks((za - zb) / PENDIENTE).min(self.ticks), zb, zb, 0, punta, par, w)?;
        }
        Ok(())
    }
}

/// La Z de la vuelta o ida `k` de `de`, entre `za` y `zb` (una sola división).
fn parte_de(za: Q64, zb: Q64, k: i64, de: i64) -> Q64 {
    za + Q64((zb.0 - za.0) * k as i128 / de as i128)
}

/// Corta el camino `figs` de la pieza sobre la línea, por niveles de Z, y sube al final.
pub(crate) fn sobre_linea<F: FnMut(&[u8])>(figs: &[Elemento], cerrado: bool, puentes: Option<Puentes>, par: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    match Cadena::nueva(Figuras::Pieza(figs), cerrado, puentes) {
        Some(c) => c.cortar(par, w),
        None => Ok(()),
    }
}

/// Una entrada o una salida ya ubicadas: recta y arco tangentes al contorno.
#[derive(Copy, Clone)]
pub(crate) struct Guias {
    recta: Option<Figura>,
    arco: Option<Figura>,
    entrada: bool,
}

impl Guias {
    /// Entrada que llega a `p` con dirección `dir` (unitaria), o salida que parte de `p`,
    /// del lado `lado` (+1 izquierda, −1 derecha). `escala` la achica.
    pub fn nueva(p: Punto2, dir: Punto2, lado: Q64, g: &Guia, entrada: bool, escala: Q64) -> Guias {
        let n = dir.izquierda().escalar(lado);
        let r = g.radio_arco.mul(escala);
        let th = g.barrido_arco.mul(Q64::PI) / Q64::de_entero(180);
        let largo = g.largo_recta.mul(escala);
        let casi = Q64::de_fraccion(1, 1_000_000);
        let (mut extremo, mut tangente, mut arco) = (p, dir, None);
        if r > casi && th > casi {
            let c = p + n.escalar(r);
            let barrido = th.mul(lado);
            let a = (p - c).angulo();
            let f = if entrada { Figura::Arco { c, r, ang: a - barrido, barrido } } else { Figura::Arco { c, r, ang: a, barrido } };
            extremo = if entrada { f.inicio() } else { f.fin() };
            tangente = Punto2::new((extremo.x - c.x) / r, (extremo.y - c.y) / r).izquierda().escalar(lado);
            arco = Some(f);
        }
        let recta = (largo > casi).then(|| {
            if entrada {
                let d = if g.perpendicular { -n } else { tangente };
                Figura::Linea { a: extremo - d.escalar(largo), b: extremo }
            } else {
                let d = if g.perpendicular { n } else { tangente };
                Figura::Linea { a: extremo, b: extremo + d.escalar(largo) }
            }
        });
        Guias { recta, arco, entrada }
    }

    /// Donde baja la fresa: el principio de la entrada (o `p` si no hay).
    pub fn inicio(&self, p: Punto2) -> Punto2 {
        match (self.recta, self.arco) {
            (Some(f), _) | (None, Some(f)) => f.inicio(),
            _ => p,
        }
    }

    /// ¿La fresa de radio `radio` pasa sin tocar la pieza?
    pub fn libre(&self, bordes: &Bordes, radio: Q64) -> bool {
        let mut ok = true;
        for f in [self.recta, self.arco].into_iter().flatten() {
            cuerdas(&f, &mut |a, b| ok &= bordes.libre(a, b, radio));
        }
        ok
    }

    /// La escribe a la altura `z`: la entrada recta y arco; la salida al revés. `codigo`
    /// (G41 D…, G40) va al principio de la recta.
    pub fn escribir<F: FnMut(&[u8])>(&self, z: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>, codigo: &str) {
        let orden = if self.entrada { [self.recta, self.arco] } else { [self.arco, self.recta] };
        for f in orden.into_iter().flatten() {
            if !codigo.is_empty() && matches!(f, Figura::Linea { .. }) {
                w.antes(codigo);
            }
            escribir(&pedazo(&f), z, z, punta, par, w);
        }
    }
}

/// Escribe un pedazo con la Z de `za` a `zb`: recto, arco (G2/G3) o, si con estos
/// decimales el arco no cerraría, en cuerdas.
fn escribir<F: FnMut(&[u8])>(t: &Pedazo, za: Q64, zb: Q64, punta: &mut Punta, par: &ParametrosCorte, w: &mut Escritor<F>) {
    let dec = par.decimales.min(6);
    let resolucion = Q64::de_fraccion(1, 10i64.pow(dec));
    let (a, b) = (t.a, t.b);
    if lejos(a, punta.p, resolucion) {
        w.texto("G1").palabra('X', a.x).palabra('Y', a.y).avance(par.avance).fin();
        punta.p = a;
    }
    if (za - punta.z).abs() > DZ {
        w.texto("G1").palabra('Z', za).avance(if za < punta.z { par.avance_z } else { par.avance }).fin();
        punta.z = za;
    }
    let baja = zb < za - DZ;
    let mueve_z = (zb - punta.z).abs() > DZ;
    // En rampa, el avance de corte sin que la parte vertical pase del de bajada.
    let avance = if baja {
        let inclinacion = (t.largo() / (za - zb)).max(Q64::UNO);
        let v = par.avance_z.mul(inclinacion).min(par.avance);
        // Avance entero, truncado: es un máximo (la parte vertical no pasa del de bajada). Un
        // crudo de menos no lo baja una unidad.
        if v >= Q64::UNO { Q64::de_entero((v + Q64::de_fraccion(1, 1000)).piso()) } else { v }
    } else {
        par.avance
    };
    if let Some((c, r, ang, barrido)) = t.arco {
        let largo = r.mul(barrido.abs());
        if barrido.abs() > Q64::de_entero(3) || largo > resolucion * Q64::de_entero(4) {
            let centro = c - a;
            if arco_legible(punta.p, b, centro, barrido.abs(), dec) {
                w.texto(if barrido < Q64::CERO { "G2" } else { "G3" }).palabra('X', b.x).palabra('Y', b.y);
                if mueve_z {
                    w.palabra('Z', zb);
                    punta.z = zb;
                }
                w.palabra('I', centro.x).palabra('J', centro.y).avance(avance).fin();
            } else {
                // Con estos decimales el arco no cerraría: va en cuerdas.
                let cuerda = (CUERDA.mul(r) * Q64::de_entero(8)).raiz().max(Q64::de_fraccion(1, 1_000_000));
                let n = (-(-(largo / cuerda)).piso()).clamp(1, 4096);
                for k in 1..=n {
                    let s = Q64::de_fraccion(k, n);
                    let q = c.polar(r, ang + barrido.mul(s));
                    w.texto("G1").palabra('X', q.x).palabra('Y', q.y);
                    if mueve_z {
                        punta.z = za + (zb - za).mul(s);
                        w.palabra('Z', punta.z);
                    }
                    w.avance(avance).fin();
                }
            }
            punta.p = b;
            return;
        }
    }
    if menos_que(b, punta.p, resolucion) && !mueve_z {
        return;
    }
    w.texto("G1").palabra('X', b.x).palabra('Y', b.y);
    if mueve_z {
        w.palabra('Z', zb);
        punta.z = zb;
    }
    w.avance(avance).fin();
    punta.p = b;
}

/// ¿El arco, ya redondeado a los decimales del programa, lo acepta el intérprete?
fn arco_legible(inicio: Punto2, fin: Punto2, centro: Punto2, barrido: Q64, decimales: u32) -> bool {
    let escrito = |v: Q64| {
        let mut b = [0u8; 48];
        Q64::leer(v.escribir_corto(decimales, &mut b).as_bytes()).unwrap_or(v)
    };
    let (ax, ay, bx, by, i, j) = (escrito(inicio.x), escrito(inicio.y), escrito(fin.x), escrito(fin.y), escrito(centro.x), escrito(centro.y));
    let (r0, r1) = (Punto2::new(i, j).longitud(), Punto2::new(bx - ax - i, by - ay - j).longitud());
    // Si vuelve al punto de partida se lee como círculo entero.
    let vuelve = ax == bx && ay == by;
    r0 > Q64::CERO && (r0 - r1).abs() < RADIOS_IGUALES && (!vuelve || barrido > Q64::TAU - Q64::de_fraccion(1, 100))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use fijos::nombre::Nombre;
    use codigo_g::trayectoria::{recorrer, TipoMovimiento};
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    fn linea(a: (i64, i64), b: (i64, i64)) -> Elemento {
        Elemento { figura: Figura::Linea { a: Punto2::de_enteros(a.0, a.1), b: Punto2::de_enteros(b.0, b.1) }, capa: Nombre::VACIO, entidad: 0 }
    }

    /// Corre `f` con un escritor y devuelve el texto.
    fn texto(decimales: u32, f: impl FnOnce(&mut Escritor<&mut dyn FnMut(&[u8])>)) -> String {
        let mut s = String::new();
        {
            let mut salida = |l: &[u8]| s.push_str(core::str::from_utf8(l).unwrap());
            let mut w = escritor(&mut salida as &mut dyn FnMut(&[u8]), decimales);
            f(&mut w);
        }
        s
    }

    /// El fin de una rampa en medio de una recta es la lectura de su tick
    /// (el dato no se toca): la rampa dura 0,8 / 0,0524 = 15,267 mm =
    /// 15 267 ticks y la recta, 17 804; la lectura del tick 15 267 es x = −139,99495 (con 2
    /// decimales, −139,99). La posición «exacta» en mm daría −139,99514: la diferencia es de
    /// 0,2 µm, la de redondear el largo de la recta a ticks.
    #[test]
    fn el_fin_de_la_rampa_es_la_lectura_de_su_tick() {
        let figs = [linea((-152, -17), (-138, -28))];
        let par = ParametrosCorte { decimales: 2, ..ParametrosCorte::default() };
        let cadena = Cadena::nueva(Figuras::Pieza(&figs), false, None).unwrap();
        let g = texto(2, |w| {
            let mut q = Punta { p: figs[0].figura.inicio(), z: Q64::de_entero(-4) };
            cadena.pasada(Q64::de_entero(-4), Q64::de_fraccion(-48, 10), &mut q, &par, w).unwrap();
        });
        let l: Vec<&str> = g.lines().collect();
        assert_eq!(l[0], "G1 X-139.99 Y-26.43 Z-4.8 F800", "{g}");
        // Vuelve plana al principio y hace la recta entera abajo.
        assert_eq!(&l[1..], ["G1 X-152 Y-17", "G1 X-138 Y-28"], "{g}");
    }

    /// La rampa se carga una vez en ticks: 1 / 0,0524 = 19,08397 mm → 19 084 ticks. Cada Z es
    /// la lectura de su tick: en el vértice de X = 10 (tick 10 000), −10 000 / 19 084 =
    /// −0,523999; y en el tick 19 084 la rampa termina en el nivel exacto.
    #[test]
    fn la_rampa_es_la_lectura_de_sus_ticks() {
        let figs = [linea((0, 0), (10, 0)), linea((10, 0), (100, 0))];
        let par = ParametrosCorte { decimales: 6, ..ParametrosCorte::default() };
        let cadena = Cadena::nueva(Figuras::Pieza(&figs), false, None).unwrap();
        let g = texto(6, |w| {
            let mut q = Punta { p: Punto2::ORIGEN, z: Q64::CERO };
            cadena.pasada(Q64::CERO, -Q64::UNO, &mut q, &par, w).unwrap();
        });
        let l: Vec<&str> = g.lines().collect();
        assert!(l[0].starts_with("G1 X10 Y0 Z-0.523999 "), "{g}");
        assert_eq!(l[1], "G1 X19.084 Y0 Z-1", "{g}");
    }

    /// Más rampa que camino: idas y vueltas que bajan parejo, y la última plana.
    #[test]
    fn rampa_larga_en_idas_y_vueltas() {
        let figs = [linea((0, 0), (5, 0))];
        let par = ParametrosCorte::default();
        let cadena = Cadena::nueva(Figuras::Pieza(&figs), false, None).unwrap();
        let g = texto(4, |w| {
            let mut q = Punta { p: Punto2::ORIGEN, z: Q64::CERO };
            cadena.pasada(Q64::CERO, -Q64::UNO, &mut q, &par, w).unwrap();
        });
        // 1 / 0,0524 = 19,08 mm de rampa en 5 mm: 2·techo(19,08/10) = 4 idas de 0,25.
        let zs: Vec<&str> = g.lines().filter_map(|l| l.split(' ').find(|p| p.starts_with('Z'))).collect();
        assert_eq!(zs, ["Z-0.25", "Z-0.5", "Z-0.75", "Z-1"], "{g}");
        assert!(g.ends_with("G1 X0 Y0 Z-1\nG1 X5 Y0\n"), "{g}");
    }

    /// Un rectángulo cerrado de 100 × 50 que se suelta: dos puentes en el medio de cada
    /// mitad del camino (S = 75 y 225), con la punta en alto − espesor = 2 − 6 = −4.
    #[test]
    fn los_puentes_quedan_donde_van() {
        let figs = [linea((0, 0), (100, 0)), linea((100, 0), (100, 50)), linea((100, 50), (0, 50)), linea((0, 50), (0, 0))];
        let largo = largo_camino(&figs);
        assert_eq!(largo, Q64::de_entero(300));
        let pu = Puentes::repartir(2, largo, Q64::de_entero(3), Q64::de_entero(6)).unwrap();
        assert_eq!((pu.n, pu.medio, pu.arriba), (2, 6000, Q64::de_entero(-4)));
        let par = ParametrosCorte { profundidad: Q64::de_fraccion(13, 2), paso_z: Q64::de_entero(3), diametro: Q64::de_entero(6), espesor: Q64::de_entero(6), ..ParametrosCorte::default() };
        let g = texto(4, |w| sobre_linea(&figs, true, Some(pu), &par, w).unwrap());
        let mut arriba = Vec::new();
        let mut mas_bajo = Q64::MAX;
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            let (i, f) = (m.tramo.inicio(), m.tramo.fin());
            if m.tipo != TipoMovimiento::Rapido {
                mas_bajo = mas_bajo.min(f.z);
                if i.z == Q64::de_entero(-4) && f.z == i.z {
                    arriba.push(((i.x + f.x).mul(Q64::MEDIO), (i.y + f.y).mul(Q64::MEDIO)));
                }
            }
        })
        .unwrap();
        assert_eq!(mas_bajo, Q64::de_fraccion(-13, 2), "llega al fondo");
        // Arriba del puente, centrado en (75, 0) y en (25, 50).
        for c in [(75, 0), (25, 50)] {
            let c = (Q64::de_entero(c.0), Q64::de_entero(c.1));
            assert!(arriba.contains(&c), "puente en {c:?}: {arriba:?}\n{g}");
        }
    }
}

#[cfg(test)]
mod medir {
    extern crate std;
    use dibujo::contorno::{anidar, encadenar, Contorno, TOLERANCIA_UNION};
    use crate::generador::{cortar, escritor, ParametrosCorte};
    use crate::recorte::{compensar, Bordes, Indice};
    use motor::q64::Q64;
    use std::time::Instant;

    /// El rectángulo redondeado: cuánto del armado es el offset (común a los dos enfoques) y
    /// cuánto el recorrido con la Cadena y la escritura.
    /// `cargo test --release -p cam-biblioteca medir_armado -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn medir_armado() {
        let dxf = "  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n  8\nC\n 10\n20\n 20\n10\n 11\n100\n 21\n10\n  0\nARC\n  8\nC\n 10\n100\n 20\n20\n 40\n10\n 50\n270\n 51\n360\n  0\nLINE\n  8\nC\n 10\n110\n 20\n20\n 11\n110\n 21\n60\n  0\nARC\n  8\nC\n 10\n100\n 20\n60\n 40\n10\n 50\n0\n 51\n90\n  0\nLINE\n  8\nC\n 10\n100\n 20\n70\n 11\n20\n 21\n70\n  0\nARC\n  8\nC\n 10\n20\n 20\n60\n 40\n10\n 50\n90\n 51\n180\n  0\nLINE\n  8\nC\n 10\n10\n 20\n60\n 11\n10\n 21\n20\n  0\nARC\n  8\nC\n 10\n20\n 20\n20\n 40\n10\n 50\n180\n 51\n270\n  0\nENDSEC\n  0\nEOF\n";
        let mut e = std::vec::Vec::new();
        dibujo::dxf::leer(dxf.as_bytes(), |i| {
            if let dibujo::dxf::ItemDxf::Figura(f) = i {
                e.push(f)
            }
        })
        .unwrap();
        let par = ParametrosCorte { diametro: Q64::de_entero(6), profundidad: Q64::de_fraccion(25, 2), paso_z: Q64::de_entero(4), espesor: Q64::de_entero(12), puentes: 2, decimales: 4, ..ParametrosCorte::default() };
        let n = 300;
        // El offset solo.
        let ini = Instant::now();
        for _ in 0..n {
            let mut ee = e.clone();
            let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
            let nc = encadenar(&mut ee, &mut cs, TOLERANCIA_UNION);
            anidar(&mut ee, &mut cs[..nc]);
            let indice = Indice::nuevo(&ee);
            let bordes = Bordes { elementos: &ee, contornos: &cs[..nc], elegidos: None, indice: &indice };
            let mut k = 0;
            compensar(&ee[..], &bordes, Q64::de_entero(3), crate::generador::Esquinas::Todas, &mut |_| k += 1).unwrap();
        }
        let offset = ini.elapsed().as_micros() as f64 / n as f64;
        // Todo: offset + Cadena + escritura.
        let ini = Instant::now();
        let mut lineas = 0;
        for _ in 0..n {
            let mut ee = e.clone();
            let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
            let mut w = escritor(|_l: &[u8]| {}, 4);
            cortar(&mut ee, &mut cs, &[], &par, &mut w).unwrap();
            lineas = w.lineas();
        }
        let todo = ini.elapsed().as_micros() as f64 / n as f64;
        std::println!("Armado del rectángulo (µs por maquinado): todo {todo:.1} = offset {offset:.1} + Cadena y escritura {:.1}  ({lineas} líneas)", todo - offset);
    }
}
