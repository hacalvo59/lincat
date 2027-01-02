//! **El contorno por el procedimiento** (la vuelta de la figura). La carga arma una vez la vuelta de cada contorno como
//! pasos (el primer nivel, con su llegada; los demás, bajando sin levantar si es cerrado) y el W la
//! despliega en cada nivel (`DESPLIEGA … DONDE` la lista de las z). Cada punto es el del dibujo;
//! la vuelta se escribe como la escribe hoy `trayectorias` (los arcos que el control no leería con
//! estos decimales van en cuerdas, y lo que no llega a la resolución no se escribe).
//!
//! Con rampa, cada nivel baja a lo largo de la figura (hélice si es cerrada, idas y vueltas si es
//! abierta): la z es la lectura del tensor en cada tick, medida desde el nivel, así que los
//! niveles con la misma bajada son la misma secuencia. Antes de escribir, una corrida en seco
//! mira si cada vuelta entra en sus lugares; si alguna no, el corte entero va por `trayectorias`.
//! Los puentes son un piso de la misma lectura (el tope con puentes del tensor), con su punta
//! medida también desde el nivel.
//!
//! Va por acá lo que ya pasó, comparado renglón por renglón: la vuelta sobre la línea (lado
//! centro, o sin compensar con una sola pasada y sin sobremetal), con o sin rampa y con o sin
//! puentes, sin entradas ni salidas. Lo demás sigue por `trayectorias` hasta que pase.

use crate::carga::{self, Hoja};
use crate::generador::{Cortado, ErrorGenerar, Escritor, Lado, ParametrosCorte, Sentido};
use crate::pasos::{self, ANTIHORARIO, HORARIO, LINEA, RAPIDO, RETIRA, SUBE, ZETA};
use tabla::flag;
use tensor::{Tensor, TICKS_POR_MM};
use dibujo::contorno::{anidar, area, encadenar, invertir, Contorno, Elemento, ErrorOffset, Figura, TOLERANCIA_UNION};
use recorte::camino::{Camino, Recorrido};
use recorte::{Bordes, Indice};
use motor::q64::{Ancho, Punto2, Q64};
use trayectorias::pedido::Perforado;

/// Diferencia de Z que ya es un movimiento (mm).
const DZ: Q64 = Q64::de_fraccion(1, 10_000);
/// Lo que se perdona al comparar una distancia con la resolución del programa (mm).
const JUSTO: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Cuánto se aparta una cuerda del arco que reemplaza (mm).
const CUERDA: Q64 = Q64::de_fraccion(4, 1000);
/// Radios de un arco que el intérprete toma por iguales (admite 0,002).
const RADIOS_IGUALES: Q64 = Q64::de_fraccion(19, 10_000);
/// Cuerdas de un arco, como mucho.
const MAX_CUERDAS: i64 = 4096;

const NO_ENTRA: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("la vuelta del contorno no entra en los lugares del contorno");

/// Mm → ticks (µm) del camino, al más cercano.
fn ticks(v: Q64) -> i64 {
    ((v.0.saturating_mul(1000) + (1 << 63)) >> 64) as i64
}

/// El largo de un camino: la suma de sus figuras.
fn largo_camino(figs: &[Elemento]) -> Q64 {
    figs.iter().fold(Q64::CERO, |s, e| s + largo_figura(&e.figura))
}

fn largo_figura(f: &Figura) -> Q64 {
    match *f {
        Figura::Linea { a, b } => (b - a).longitud(),
        Figura::Arco { r, barrido, .. } => r.mul(barrido.abs()),
    }
}

/// ¿Más lejos que `d`? Justo `d` no es más lejos.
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

/// ¿El arco, ya redondeado a los decimales del programa, lo acepta el intérprete?
fn arco_legible(inicio: Punto2, fin: Punto2, centro: Punto2, barrido: Q64, decimales: u32) -> bool {
    let escrito = |v: Q64| {
        let mut b = [0u8; 48];
        Q64::leer(v.escribir_corto(decimales, &mut b).as_bytes()).unwrap_or(v)
    };
    let (ax, ay, bx, by, i, j) = (escrito(inicio.x), escrito(inicio.y), escrito(fin.x), escrito(fin.y), escrito(centro.x), escrito(centro.y));
    let (r0, r1) = (Punto2::new(i, j).longitud(), Punto2::new(bx - ax - i, by - ay - j).longitud());
    let vuelve = ax == bx && ay == by;
    r0 > Q64::CERO && (r0 - r1).abs() < RADIOS_IGUALES && (!vuelve || barrido > Q64::TAU - Q64::de_fraccion(1, 100))
}

/// Las cuerdas de un arco que no se lee.
fn cuerdas(r: Q64, largo: Q64) -> i64 {
    let cuerda = (CUERDA.mul(r) * Q64::de_entero(8)).raiz().max(Q64::de_fraccion(1, 1_000_000));
    (-(-(largo / cuerda)).piso()).clamp(1, MAX_CUERDAS)
}

fn niveles(p: &ParametrosCorte) -> funcion_mat::niveles::Niveles {
    funcion_mat::niveles::niveles(p.z_superficie, p.profundidad, p.paso_z, p.pasadas_z_acabado, p.paso_z_acabado)
}

/// Pendiente de la rampa: tangente de 3°.
const PENDIENTE: Q64 = Q64::de_fraccion(524, 10_000);
/// Diferencia de pendiente (en crudo, entre dos ticks) que ya es un quiebre del recorrido.
const QUIEBRE: i128 = 64 << 32;
/// Niveles de un contorno, como mucho (cada uno dice qué secuencia lleva).
const MAX_NIVELES: usize = 4096;
/// Bajada al salir de un puente (mm de z por mm de camino).
const BAJADA_PUENTE: Q64 = Q64::MEDIO;
/// Ancho que queda de cada puente (mm).
const ANCHO_PUENTE: Q64 = Q64::de_entero(6);
/// Alto de cada puente (mm), sin pasar de medio espesor.
const ALTO_PUENTE: Q64 = Q64::de_entero(2);
/// Lo más que se cuenta de sobrepasada al reservar la bajada de un puente (mm).
const SOBREPASADA_MAX: Q64 = Q64::de_entero(2);
/// Saltos de un tramo, como mucho (uno por puente).
const MAX_SALTOS: usize = 256;
/// Cortes de un tramo, como mucho (seis por puente).
const MAX_CORTES: usize = 2048;

/// ¿Esta vuelta ya va por el procedimiento (por sus parámetros)? Lo que no, va por `trayectorias`.
fn ya_paso(p: &ParametrosCorte) -> bool {
    let radio = p.diametro.mul(Q64::MEDIO);
    // Una sola pasada, en el borde (las pasadas laterales y el sobremetal todavía no pasaron);
    // por el centro las pasadas no cuentan.
    let una_pasada = p.lado == Lado::Centro || radio <= Q64::CERO || (p.pasadas.n == 1 && p.pasadas.extra[0] + p.sobremetal_pared == Q64::CERO);
    // Los niveles bien separados (si no, el de hoy no escribe la bajada).
    let mut antes: Option<Q64> = None;
    let separados = niveles(p).all(|(_, z)| {
        let ok = antes.is_none_or(|a| (z - a).abs() > DZ);
        antes = Some(z);
        ok
    });
    !p.entrada_salida.activa() && una_pasada && p.z_avance.is_none_or(|z| z > p.z_superficie) && separados && niveles(p).count() < MAX_NIVELES
}

/// Dónde está la punta: el lugar y la z (en la carga, medida desde el nivel).
#[derive(Clone, Copy)]
struct Punta {
    p: Punto2,
    z: Q64,
}

/// La cadena de figuras que recorre la vuelta: su largo y sus ticks (1 µm de camino).
struct Cadena<'a> {
    figs: Figuras<'a>,
    largo: Q64,
    ticks: i64,
    cerrado: bool,
    puentes: Option<Puentes>,
}

/// De dónde salen las figuras de una vuelta: las de la pieza tal cual, o un recorrido del
/// camino compensado (el offset del recorte).
#[derive(Clone, Copy)]
enum Figuras<'a> {
    Pieza(&'a [Elemento]),
    Camino(Recorrido<'a>),
}

impl Figuras<'_> {
    fn n(&self) -> usize {
        match self {
            Figuras::Pieza(e) => e.len(),
            Figuras::Camino(r) => r.n(),
        }
    }

    fn figura(&self, i: usize) -> Figura {
        match self {
            Figuras::Pieza(e) => e[i].figura,
            Figuras::Camino(r) => r.figura(i),
        }
    }

    fn largo(&self) -> Q64 {
        (0..self.n()).fold(Q64::CERO, |s, i| s + largo_figura(&self.figura(i)))
    }
}

/// Los puentes de un camino (lo que carga el tope con puentes, en ticks): cuántos, su medio
/// ancho (puente + radio) y su punta.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Puentes {
    n: u32,
    medio: u64,
    arriba: Q64,
}

impl Puentes {
    /// Los que entran en `largo` mm (ninguno = `None`): cada uno con lugar para su bajada y un
    /// resto que se corte del todo. `espesor` es lo que hay debajo de la superficie.
    fn repartir(cantidad: u8, largo: Q64, radio: Q64, espesor: Q64) -> Option<Puentes> {
        let alto = ALTO_PUENTE.min(espesor.mul(Q64::MEDIO));
        let medio = ANCHO_PUENTE.mul(Q64::MEDIO) + radio;
        let lugar = (medio + (alto + SOBREPASADA_MAX) / BAJADA_PUENTE + radio) * Q64::de_entero(2);
        // Un camino que mide justo lo que piden n puentes los tiene (sin depender de un crudo).
        let n = (cantidad as i64).min(((largo + JUSTO) / lugar).piso()).max(0) as u32;
        (n > 0).then(|| Puentes { n, medio: ticks(medio).max(0) as u64, arriba: alto - espesor })
    }
}

/// El punto de la figura `f` (que ocupa los ticks `s0`..`s1`) en el tick `t`; las puntas, las
/// del dibujo.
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

/// Un pedazo de figura, del punto `a` al `b`; si es arco, su centro, radio, ángulo de partida y
/// barrido (con signo).
struct Pedazo {
    a: Punto2,
    b: Punto2,
    arco: Option<(Punto2, Q64, Q64, Q64)>,
}

/// La carga de la vuelta: escribe los pasos de la vuelta en la hoja.
struct Carga<'h, 'l> {
    h: &'h mut Hoja<'l>,
    p: &'h ParametrosCorte,
    dec: u32,
    resolucion: Q64,
    /// La z del nivel que se carga (las z de la carga se miden desde ahí).
    base: Q64,
}

impl Carga<'_, '_> {
    /// Sube, va arriba de `q` y baja hasta `z` (en rápido al plano de avance, y despacio).
    fn ir(&mut self, q: Punto2, z: Q64) -> Result<Punta, ErrorGenerar> {
        self.h.paso(RETIRA, 0, 0, 0, 0, 0)?;
        self.h.paso(RAPIDO, q.x.0, q.y.0, 0, 0, 0)?;
        if let Some(za) = self.p.z_avance {
            self.h.paso(SUBE, 0, 0, 0, za.0, 0)?;
        }
        self.h.paso_con(ZETA, 0, 0, z.0, 0, 0, self.p.avance_z.0, false)?;
        Ok(Punta { p: q, z })
    }

    /// Un pedazo con la z de `za` a `zb`: recto, arco o, si con estos decimales el arco no
    /// cerraría, en cuerdas (como lo escribe hoy `trayectorias`).
    fn pedazo(&mut self, t: &Pedazo, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        let (p, res) = (self.p, self.resolucion);
        let (a, b) = (t.a, t.b);
        if lejos(a, punta.p, res) {
            self.h.paso_con(LINEA, a.x.0, a.y.0, 0, 0, 0, p.avance.0, false)?;
            punta.p = a;
        }
        if (za - punta.z).abs() > DZ {
            self.h.paso_con(ZETA, 0, 0, za.0, 0, 0, if za < punta.z { p.avance_z.0 } else { p.avance.0 }, false)?;
            punta.z = za;
        }
        let baja = zb < za - DZ;
        let mueve_z = (zb - punta.z).abs() > DZ;
        let largo_t = match t.arco {
            Some((_, r, _, barrido)) => r.mul(barrido.abs()),
            None => (b - a).longitud(),
        };
        // En rampa, el avance de corte sin que la parte vertical pase del de bajada.
        let avance = if baja {
            let inclinacion = (largo_t / (za - zb)).max(Q64::UNO);
            let v = p.avance_z.mul(inclinacion).min(p.avance);
            if v >= Q64::UNO { Q64::de_entero((v + Q64::de_fraccion(1, 1000)).piso()) } else { v }
        } else {
            p.avance
        };
        if let Some((c, r, ang, barrido)) = t.arco {
            let largo = r.mul(barrido.abs());
            if barrido.abs() > Q64::de_entero(3) || largo > res * Q64::de_entero(4) {
                let centro = c - a;
                if arco_legible(punta.p, b, centro, barrido.abs(), self.dec) {
                    if mueve_z {
                        punta.z = zb;
                    }
                    self.h.paso_con(if barrido < Q64::CERO { HORARIO } else { ANTIHORARIO }, b.x.0, b.y.0, zb.0, centro.x.0, centro.y.0, avance.0, mueve_z)?;
                } else {
                    let n = cuerdas(r, largo);
                    for k in 1..=n {
                        let s = Q64::de_fraccion(k, n);
                        let q = c.polar(r, ang + barrido.mul(s));
                        if mueve_z {
                            punta.z = za + (zb - za).mul(s);
                        }
                        self.h.paso_con(LINEA, q.x.0, q.y.0, punta.z.0, 0, 0, avance.0, mueve_z)?;
                    }
                }
                punta.p = b;
                return Ok(());
            }
        }
        if menos_que(b, punta.p, res) && !mueve_z {
            return Ok(());
        }
        if mueve_z {
            punta.z = zb;
        }
        self.h.paso_con(LINEA, b.x.0, b.y.0, zb.0, 0, 0, avance.0, mueve_z)?;
        punta.p = b;
        Ok(())
    }

    /// Del tick `desde` al `hasta` (hacia atrás si es menor): la z va de `z0` a `z1` en los
    /// primeros `rampa` ticks y después queda en `z1` (o sobre los puentes). Cada z es la lectura
    /// del tensor en su tick; las figuras se parten donde la lectura se quiebra. Las z van medidas
    /// desde el nivel (`self.base`): lo alto de los puentes también.
    #[allow(clippy::too_many_arguments)]
    fn tramo(&mut self, c: &Cadena, desde: i64, hasta: i64, z0: Q64, z1: Q64, rampa: i64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        let n = (hasta - desde).abs();
        if n == 0 {
            return Ok(());
        }
        let atras = hasta < desde;
        let rampa = rampa.clamp(0, n);
        // El tensor: la cadena desde donde arranca, la rampa y el tope (o el tope con puentes).
        let mut t = Tensor::VACIO;
        t.poner_flag(flag::ATRAS, atras);
        t.cadena(c.ticks as u64, desde.clamp(0, c.ticks) as u64)?;
        if rampa > 0 {
            t.suma(z0, z1 - z0, rampa as u64)?;
        } else {
            t.suma(z1, Q64::CERO, 1)?;
        }
        let (lo, hi) = (z0.min(z1), z0.max(z1));
        let arriba = c.puentes.map(|p| p.arriba - self.base);
        match c.puentes {
            Some(p) => t.puentes(lo, hi, p.n, c.ticks as u64, p.medio, p.arriba - self.base, BAJADA_PUENTE)?,
            None => t.tope(lo, hi)?,
        }
        let c0 = t.correr(&[])?;
        let z = |k: i64| {
            let mut c = c0;
            c.saltar(k.clamp(0, n) as u64);
            c.punto().z
        };
        let s_de = |k: i64| if atras { desde - k } else { desde + k };
        let k_de = |s: i64| if atras { desde - s } else { s - desde };

        // Dónde puede quebrarse la lectura: el fin de la rampa y, con puentes, sus bordes y los
        // cruces de sus bajadas con la rampa y con lo plano. Se calcula aproximado y se busca el
        // tick donde la lectura cambia de pendiente de verdad.
        let mut cortes = [0i64; MAX_CORTES];
        let mut nc = 0;
        // Los saltos son los bordes de entrada de los puentes: el salto va en el primer tick del
        // valor nuevo (hacia adelante, el primero del puente; hacia atrás, el primero fuera de
        // él), si la z de verdad cambia ahí.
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
        if let (Some(p), Some(arriba)) = (c.puentes, arriba) {
            let (np, l, m) = (p.n as i64, c.ticks, p.medio as i64);
            let (s_lo, s_hi) = (desde.min(hasta), desde.max(hasta));
            let por_mm = Q64::de_entero(TICKS_POR_MM as i64);
            // La rampa por tick, con su signo en el sentido de la S.
            let dz = if rampa > 0 { (z1 - z0) / Q64::de_entero(rampa) } else { Q64::CERO };
            let baja = BAJADA_PUENTE / por_mm;
            for k in (s_lo * np / l).clamp(0, np - 1)..=(s_hi * np / l).clamp(0, np - 1) {
                let centro = tensor::centro_puente(l, np, k);
                let fin = centro + m;
                // Hay salto si la z cambia ahí más del doble de lo que venía cambiando por tick
                // (más un nanómetro); si no, el borde es un quiebre más.
                let ks = if atras { k_de(centro - m) + 1 } else { k_de(centro - m) };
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
                    poner(k_de(fin + ((arriba - v) / baja).piso()));
                }
                // Cruces de la rampa con lo alto del puente y con su bajada (en ticks recorridos).
                if dz != Q64::CERO {
                    poner(((arriba - z0) / dz).piso());
                    let sentido = if atras { -baja } else { baja };
                    let den = dz + sentido;
                    if den != Q64::CERO {
                        let arr = arriba - Q64((desde - fin) as i128 * baja.0);
                        poner(((arr - z0) / den).piso());
                    }
                }
            }
        }
        let saltos = &saltos[..nsaltos];
        // Cada candidato se ubica en el tick exacto del quiebre (a lo sumo unos ticks de lo
        // calculado) y solo quedan los que de verdad quiebran. Junto a un salto no se busca: el
        // salto ya parte ahí.
        let quiebre = |k: i64| ((z(k + 1) - z(k)) - (z(k) - z(k - 1))).abs().0;
        let mut utiles = 0;
        for i in 0..nc {
            let cerca_de_salto = |k: i64| saltos.iter().any(|&s| (k - s).abs() <= 1);
            let mejor = (cortes[i] - 4..=cortes[i] + 4).filter(|&k| k > 0 && k < n && !cerca_de_salto(k)).max_by_key(|&k| quiebre(k));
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

        // Las figuras en el orden del tramo, partidas en los cortes. Cada punta es la lectura de
        // su tick; si un pedazo termina en un salto, termina con la lectura de su último tick y el
        // salto queda vertical.
        let (s_lo, s_hi) = (desde.min(hasta), desde.max(hasta));
        let figura = |f: &Figura, s0: i64, s1: i64, carga: &mut Self, punta: &mut Punta| -> Result<(), ErrorGenerar> {
            let (a, b) = (s0.max(s_lo), s1.min(s_hi));
            if b <= a {
                return Ok(());
            }
            let (ka, kb) = if atras { (k_de(b), k_de(a)) } else { (k_de(a), k_de(b)) };
            let mut previo = ka;
            for kv in cortes.iter().copied().filter(|&k| k > ka && k < kb).chain(core::iter::once(kb)) {
                let ku = previo;
                previo = kv;
                let zv = if saltos.contains(&kv) { z(kv - 1) } else { z(kv) };
                let (su, sv) = (s_de(ku), s_de(kv));
                let arco = match *f {
                    Figura::Arco { c, r, .. } => {
                        let (au, av) = (angulo_en(f, s0, s1, su), angulo_en(f, s0, s1, sv));
                        Some((c, r, au, av - au))
                    }
                    Figura::Linea { .. } => None,
                };
                carga.pedazo(&Pedazo { a: lectura(f, s0, s1, su), b: lectura(f, s0, s1, sv), arco }, z(ku), zv, punta)?;
            }
            Ok(())
        };
        if atras {
            let mut acum = c.largo;
            for i in (0..c.figs.n()).rev() {
                let f = c.figs.figura(i);
                let s1 = ticks(acum);
                acum -= largo_figura(&f);
                figura(&f, ticks(acum), s1, self, punta)?;
            }
        } else {
            let mut acum = Q64::CERO;
            for i in 0..c.figs.n() {
                let f = c.figs.figura(i);
                let s0 = ticks(acum);
                acum += largo_figura(&f);
                figura(&f, s0, ticks(acum), self, punta)?;
            }
        }
        Ok(())
    }

    /// Los ticks de rampa que hacen falta para bajar de `za` a `zb`.
    fn rampa(&self, za: Q64, zb: Q64) -> i64 {
        if self.p.rampa { ticks((za - zb) / PENDIENTE).max(0) } else { 0 }
    }

    /// Un camino abierto de `s0` a `s1`: entra en rampa (ida y vuelta) si la pide y termina con
    /// una pasada plana a `zb`.
    #[allow(clippy::too_many_arguments)]
    fn abierto(&mut self, c: &Cadena, s0: i64, s1: i64, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        let l = s1 - s0;
        let rampa = self.rampa(za, zb);
        if rampa > 0 && l > 0 {
            if rampa <= l {
                self.tramo(c, s0, s0 + rampa, za, zb, rampa, punta)?;
                self.tramo(c, s0 + rampa, s0, zb, zb, 0, punta)?;
            } else {
                let idas = 2 * ((rampa + 2 * l - 1) / (2 * l)).clamp(1, 24);
                let mut z = za;
                for k in 1..=idas {
                    let sig = parte_de(za, zb, k, idas);
                    let (a, b) = if k % 2 == 1 { (s0, s1) } else { (s1, s0) };
                    self.tramo(c, a, b, z, sig, l, punta)?;
                    z = sig;
                }
            }
        }
        self.tramo(c, s0, s1, zb, zb, 0, punta)
    }

    /// Baja de `za` a `zb` y deja cortada la vuelta entera. Cerrado: hélice a lo largo del
    /// contorno (la cuña la quita la vuelta siguiente o el remate). Abierto: rampa de ida y vuelta.
    fn pasada(&mut self, c: &Cadena, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        let l = c.ticks;
        let rampa = self.rampa(za, zb);
        if c.cerrado {
            let vueltas = ((rampa + l - 1) / l).clamp(1, 12);
            let mut z = za;
            for k in 1..=vueltas {
                let sig = parte_de(za, zb, k, vueltas);
                self.tramo(c, 0, l, z, sig, (rampa / vueltas).min(l), punta)?;
                z = sig;
            }
            return Ok(());
        }
        self.abierto(c, 0, l, za, zb, punta)
    }
}

/// La z de la vuelta o ida `k` de `de`, entre `za` y `zb` (una sola división).
fn parte_de(za: Q64, zb: Q64, k: i64, de: i64) -> Q64 {
    za + Q64((zb.0 - za.0) * k as i128 / de as i128)
}

/// Un contorno por niveles. Cada nivel es una secuencia, medida desde su z; los niveles con la
/// misma forma (la misma bajada, desde el mismo lugar) son la misma secuencia, guardada una vez, y
/// el W pone cada una en su nivel. Al final, el remate de la cuña y el retiro. Sin escritor, solo
/// mira si entra.
fn contorno<F: FnMut(&[u8])>(figs: Figuras, cerrado: bool, puentes: Option<Puentes>, p: &ParametrosCorte, escribir: Option<&mut Escritor<F>>) -> Result<(), ErrorGenerar> {
    let largo = figs.largo();
    let c = Cadena { figs, largo, ticks: ticks(largo), cerrado, puentes };
    if c.ticks < 1 {
        return Ok(());
    }
    let dec = p.decimales.min(6);
    let inicio = figs.figura(0).inicio();
    let mut lugares = [0i128; carga::LUGARES];
    let mut h = Hoja::nueva(&mut lugares, NO_ENTRA);
    let mut carga = Carga { h: &mut h, p, dec, resolucion: Q64::de_fraccion(1, 10i64.pow(dec)), base: Q64::CERO };
    let mut sim = [0u8; MAX_NIVELES + 1];
    let (mut punta, mut ultima, mut n) = (None::<Punta>, (Q64::CERO, Q64::CERO), 0);
    for (k, (za, zb)) in niveles(p).enumerate() {
        let desde = carga.h.pasos();
        // Todo medido desde el nivel: la z que sigue es 0.
        carga.base = zb;
        let mut q = match punta {
            Some(q) if cerrado => Punta { p: q.p, z: q.z - zb },
            _ => carga.ir(inicio, if p.rampa { za - zb } else { Q64::CERO })?,
        };
        carga.pasada(&c, za - zb, Q64::CERO, &mut q)?;
        punta = Some(Punta { p: q.p, z: q.z + zb });
        sim[k] = carga.h.secuencia(desde)? as u8;
        ultima = (za, zb);
        n = k + 1;
    }
    let desde = carga.h.pasos();
    if let Some(q) = punta {
        // Quita la cuña que dejó la última rampa de un recorrido cerrado.
        let (za, zb) = ultima;
        if cerrado && p.rampa {
            let mut q = Punta { p: q.p, z: q.z - zb };
            carga.tramo(&c, 0, ticks((za - zb) / PENDIENTE).min(c.ticks), Q64::CERO, Q64::CERO, 0, &mut q)?;
        }
    }
    carga.h.paso(RETIRA, 0, 0, 0, 0, 0)?;
    sim[n] = carga.h.secuencia(desde)? as u8;
    let Some(w) = escribir else { return if h.entra(1) { Ok(()) } else { Err(NO_ENTRA) } };
    let corte = pasos::Corte { seguro: p.z_seguro, avance: p.avance, avance_z: p.avance_z };
    let ultimo = ultima.1;
    let donde = |k: usize, _: usize| if k >= n { ultimo.0 } else { niveles(p).nth(k).map_or(0, |(_, z)| z.0) };
    carga::desplegar(h, &[3], n + 1, |k| sim[k] as usize, donde, &corte, w)
}

/// Corta: perfora los puntos y recorre los contornos (sin encabezado ni pie), como
/// `trayectorias::generador::cortar`. Lo que todavía no pasó va por allá.
pub fn cortar<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], puntos: &[Punto2], p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    if !ya_paso(p) {
        return crate::generador::cortar(elementos, contornos, puntos, p, w);
    }
    let mut r = Cortado::default();
    if elementos.is_empty() {
        r.agujeros += crate::perforado::perforar(puntos, p, &Perforado::DE_FABRICA, false, w)?;
        return Ok(r);
    }
    let nc = encadenar(elementos, contornos, TOLERANCIA_UNION);
    if nc > contornos.len() {
        return Err(ErrorGenerar::DemasiadosContornos { necesarios: nc });
    }
    anidar(elementos, &mut contornos[..nc]);
    let lado_de = |c: &Contorno| match (p.lado, c.profundidad % 2 == 1) {
        // Un contorno anidado un número impar de veces es un agujero del material: se corta del
        // otro lado.
        (Lado::Exterior, true) => Lado::Interior,
        (Lado::Interior, true) => Lado::Exterior,
        (l, _) => l,
    };
    if p.lado != Lado::Centro {
        for c in contornos[..nc].iter().filter(|c| c.cerrado) {
            let tramo = &mut elementos[c.ini as usize..(c.ini + c.n) as usize];
            // Concordante: por fuera en sentido horario, por dentro antihorario.
            let quiero_antihorario = (lado_de(c) == Lado::Interior) == (p.sentido == Sentido::Concordante);
            if (area(tramo) > Q64::CERO) != quiero_antihorario {
                invertir(tramo);
            }
        }
    }
    // Antes de escribir nada, si cada vuelta entra en sus lugares; si alguna no, todo el corte va
    // por `trayectorias` (encadena y orienta igual: con las figuras ya en orden no cambia nada).
    // Otra falla la repite la corrida de verdad, en el mismo lugar.
    if recorrer::<F>(elementos, &contornos[..nc], p, None, &mut Cortado::default()) == Err(NO_ENTRA) {
        return crate::generador::cortar(elementos, contornos, puntos, p, w);
    }
    // Los puntos sueltos, en vertical: el picoteo de siempre.
    r.agujeros += crate::perforado::perforar(puntos, p, &Perforado::DE_FABRICA, false, w)?;
    recorrer(elementos, &contornos[..nc], p, Some(w), &mut r)?;
    Ok(r)
}

const CAMINO_LLENO: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("un contorno tiene demasiados tramos");

/// La fresa no entra en ningún lado de este contorno.
fn no_cabe(tramo: &[Elemento]) -> ErrorGenerar {
    ErrorGenerar::Offset(ErrorOffset::HerramientaNoCabe { entidad: tramo.first().map_or(0, |e| e.entidad) })
}

/// Recorre los contornos, de los más anidados al exterior. Los cerrados por fuera o por dentro,
/// compensados en la computadora, van por el recorte (el offset, una vez por contorno) y cada
/// recorrido que sale es una vuelta; los demás, sobre la línea. Sin escritor, solo mira si entra.
fn recorrer<F: FnMut(&[u8])>(elementos: &[Elemento], contornos: &[Contorno], p: &ParametrosCorte, mut w: Option<&mut Escritor<F>>, r: &mut Cortado) -> Result<(), ErrorGenerar> {
    let indice = Indice::nuevo(elementos);
    let bordes = Bordes { elementos, contornos, elegidos: None, indice: &indice };
    // Con esa orientación el lado a cortar queda siempre a la izquierda (concordante) o a la
    // derecha (convencional).
    let radio = p.diametro.mul(Q64::MEDIO);
    let d = if p.sentido == Sentido::Concordante { radio } else { -radio };
    // Los puentes van en lo que se suelta, no alrededor de las islas.
    let suelta = p.puentes > 0 && p.espesor > Q64::CERO && p.profundidad >= p.espesor - Q64::de_fraccion(1, 10_000);
    let mut camino = Camino::nuevo();
    let max_prof = contornos.iter().map(|c| c.profundidad).max().unwrap_or(0);
    for prof in (0..=max_prof).rev() {
        for c in contornos.iter().filter(|c| c.profundidad == prof) {
            let tramo = &elementos[c.ini as usize..(c.ini + c.n) as usize];
            let perimetro = largo_camino(tramo);
            let mut sin_puentes = 0;
            // Una vuelta: sus puentes (un recorrido abierto se los reparte según su largo) y su
            // carga.
            let mut hacer = |figs: Figuras, cerrada: bool, pk: &ParametrosCorte| -> Result<(), ErrorGenerar> {
                let largo = figs.largo();
                if ticks(largo) < 1 {
                    return Ok(());
                }
                let mut puentes = None;
                if suelta && c.cerrado && c.profundidad % 2 == 0 {
                    let parte = if cerrada { Q64::UNO } else { (largo / perimetro.max(Q64::de_fraccion(1, 1_000_000))).min(Q64::UNO) };
                    let v = Q64::de_entero(p.puentes as i64).mul(parte) - Q64::de_fraccion(1, 100);
                    let cuantos = (-(-v).piso()).max(1).min(p.puentes as i64) as u8;
                    puentes = Puentes::repartir(cuantos, largo, radio, p.espesor - p.z_superficie);
                    if puentes.is_none() {
                        sin_puentes += 1;
                    }
                }
                contorno(figs, cerrada, puentes, pk, w.as_deref_mut())
            };
            if c.cerrado && p.lado != Lado::Centro && radio > Q64::CERO && !p.compensacion.sobre_geometria() {
                let mut pk = *p;
                if p.pasadas.acabado & 1 == 1 && p.pasadas.acabado_solo_al_fondo {
                    pk.paso_z = Q64::CERO;
                    pk.pasadas_z_acabado = 0;
                }
                let mut error = None;
                let (faltan, hubo) = camino
                    .compensado_con(tramo, &bordes, d, p.esquinas, &mut |cm: &Camino| {
                        for k in 0..cm.n_cadenas {
                            let rec = cm.cadena(k);
                            if error.is_none() {
                                error = hacer(Figuras::Camino(rec), rec.cerrado, &pk).err();
                            }
                        }
                    })
                    .map_err(|_| CAMINO_LLENO)?;
                if let Some(e) = error {
                    return Err(e);
                }
                if !hubo {
                    return Err(no_cabe(tramo));
                }
                r.sin_alcanzar += faltan;
            } else {
                hacer(Figuras::Pieza(tramo), c.cerrado, p)?;
            }
            r.sin_puentes += sin_puentes;
            r.contornos += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
