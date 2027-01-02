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
use crate::generador::{Cortado, ErrorGenerar, Escritor, Guia, Lado, ParametrosCorte, Sentido, TipoCompensacion};
use crate::pasos::{self, ANTIHORARIO, CODIGO, HORARIO, LINEA, RAPIDO, RETIRA, SUBE, ZETA};
use tabla::flag;
use tensor::{Tensor, TICKS_POR_MM};
use dibujo::contorno::{anidar, area, encadenar, invertir, Contorno, Elemento, ErrorOffset, Figura, TOLERANCIA_UNION};
use recorte::camino::{Camino, Recorrido};
use recorte::{Bordes, Indice};
use motor::q64::{Ancho, Punto2, Q64};
use trayectorias::pedido::Perforado;

/// Diferencia de Z que ya es un movimiento (mm).
pub(crate) const DZ: Q64 = Q64::de_fraccion(1, 10_000);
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
pub(crate) fn ticks(v: Q64) -> i64 {
    ((v.0.saturating_mul(1000) + (1 << 63)) >> 64) as i64
}

/// El largo de un camino: la suma de sus figuras.
pub(crate) fn largo_camino(figs: &[Elemento]) -> Q64 {
    figs.iter().fold(Q64::CERO, |s, e| s + largo_figura(&e.figura))
}

pub(crate) fn largo_figura(f: &Figura) -> Q64 {
    match *f {
        Figura::Linea { a, b } => (b - a).longitud(),
        Figura::Arco { r, barrido, .. } => r.mul(barrido.abs()),
    }
}

/// ¿Más lejos que `d`? Justo `d` no es más lejos.
pub(crate) fn lejos(a: Punto2, b: Punto2, d: Q64) -> bool {
    let (dx, dy) = ((a.x - b.x).0, (a.y - b.y).0);
    let d = d + JUSTO;
    Ancho::mul(dx, dx) + Ancho::mul(dy, dy) > Ancho::mul(d.0, d.0)
}

/// ¿Más cerca que `d`? Justo `d` no es más cerca.
pub(crate) fn menos_que(a: Punto2, b: Punto2, d: Q64) -> bool {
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

pub(crate) fn niveles(p: &ParametrosCorte) -> funcion_mat::niveles::Niveles {
    funcion_mat::niveles::niveles(p.z_superficie, p.profundidad, p.paso_z, p.pasadas_z_acabado, p.paso_z_acabado)
}

/// Pendiente de la rampa: tangente de 3°.
pub(crate) const PENDIENTE: Q64 = Q64::de_fraccion(524, 10_000);
/// Diferencia de pendiente (en crudo, entre dos ticks) que ya es un quiebre del recorrido.
const QUIEBRE: i128 = 64 << 32;
/// Niveles de un contorno, como mucho (cada uno dice qué secuencia lleva).
pub(crate) const MAX_NIVELES: usize = 4096;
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
pub(crate) fn ya_paso(p: &ParametrosCorte) -> bool {
    niveles(p).count() < MAX_NIVELES
}

/// Dónde está la punta: el lugar y la z (en la carga, medida desde el nivel).
#[derive(Clone, Copy)]
pub(crate) struct Punta {
    pub(crate) p: Punto2,
    pub(crate) z: Q64,
}

/// La cadena de figuras que recorre la vuelta: su largo y sus ticks (1 µm de camino).
pub(crate) struct Cadena<'a> {
    pub(crate) figs: Figuras<'a>,
    pub(crate) largo: Q64,
    pub(crate) ticks: i64,
    pub(crate) cerrado: bool,
    pub(crate) puentes: Option<Puentes>,
}

impl<'a> Cadena<'a> {
    /// La cadena de esas figuras, sin puentes (`None` si no llega a un tick).
    pub(crate) fn nueva(figs: Figuras<'a>, cerrado: bool) -> Option<Cadena<'a>> {
        let largo = figs.largo();
        let n = ticks(largo);
        (n >= 1).then_some(Cadena { figs, largo, ticks: n, cerrado, puentes: None })
    }
}

/// De dónde salen las figuras de una vuelta: las de la pieza tal cual, o un recorrido del
/// camino compensado (el offset del recorte).
#[derive(Clone, Copy)]
pub(crate) enum Figuras<'a> {
    Pieza(&'a [Elemento]),
    Camino(Recorrido<'a>),
    /// Figuras sueltas (la fila de un vaciado).
    Lista(&'a [Figura]),
}

impl Figuras<'_> {
    pub(crate) fn n(&self) -> usize {
        match self {
            Figuras::Pieza(e) => e.len(),
            Figuras::Camino(r) => r.n(),
            Figuras::Lista(f) => f.len(),
        }
    }

    pub(crate) fn figura(&self, i: usize) -> Figura {
        match self {
            Figuras::Pieza(e) => e[i].figura,
            Figuras::Camino(r) => r.figura(i),
            Figuras::Lista(f) => f[i],
        }
    }

    pub(crate) fn largo(&self) -> Q64 {
        (0..self.n()).fold(Q64::CERO, |s, i| s + largo_figura(&self.figura(i)))
    }
}

/// Los puentes de un camino (lo que carga el tope con puentes, en ticks): cuántos, su medio
/// ancho (puente + radio) y su punta.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Puentes {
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
pub(crate) fn lectura(f: &Figura, s0: i64, s1: i64, t: i64) -> Punto2 {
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
pub(crate) fn angulo_en(f: &Figura, s0: i64, s1: i64, t: i64) -> Q64 {
    match *f {
        Figura::Arco { ang, barrido, .. } => ang + barrido.mul_div(Q64((t.clamp(s0, s1) - s0) as i128), Q64((s1 - s0).max(1) as i128)),
        Figura::Linea { .. } => Q64::CERO,
    }
}

/// Un pedazo de figura, del punto `a` al `b`; si es arco, su centro, radio, ángulo de partida y
/// barrido (con signo).
pub(crate) struct Pedazo {
    pub(crate) a: Punto2,
    pub(crate) b: Punto2,
    pub(crate) arco: Option<(Punto2, Q64, Q64, Q64)>,
}

/// Una entrada o una salida ya ubicadas: recta y arco tangentes al contorno.
#[derive(Clone, Copy)]
pub(crate) struct Guias {
    recta: Option<Figura>,
    arco: Option<Figura>,
    entrada: bool,
}

impl Guias {
    /// Entrada que llega a `p` con dirección `dir` (unitaria), o salida que parte de `p`, del
    /// lado `lado` (+1 izquierda, −1 derecha). `escala` la achica.
    fn nueva(p: Punto2, dir: Punto2, lado: Q64, g: &Guia, entrada: bool, escala: Q64) -> Guias {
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
    fn inicio(&self, p: Punto2) -> Punto2 {
        match (self.recta, self.arco) {
            (Some(f), _) | (None, Some(f)) => f.inicio(),
            _ => p,
        }
    }

    /// ¿La fresa de radio `radio` pasa sin tocar la pieza?
    fn libre(&self, bordes: &Bordes, radio: Q64) -> bool {
        let mut ok = true;
        for f in [self.recta, self.arco].into_iter().flatten() {
            recorte::cuerdas(&f, &mut |a, b| ok &= bordes.libre(a, b, radio));
        }
        ok
    }
}

/// La entrada y la salida de una vuelta, y el código de compensación de la entrada (41 o 42 con
/// su D; 0 sin código).
pub(crate) struct Entrada {
    ge: Guias,
    gs: Guias,
    pa: Punto2,
    s_fin: Q64,
    codigo: (i128, i128),
}

/// Una figura entera como pedazo.
pub(crate) fn pedazo_de(f: &Figura) -> Pedazo {
    let arco = match *f {
        Figura::Arco { c, r, ang, barrido } => Some((c, r, ang, barrido)),
        Figura::Linea { .. } => None,
    };
    Pedazo { a: f.inicio(), b: f.fin(), arco }
}

/// Punto y dirección (unitaria) a `s` mm del principio de las figuras (su tick).
pub(crate) fn punto_y_direccion(figs: Figuras, s: Q64) -> (Punto2, Punto2) {
    let t = ticks(s).clamp(0, ticks(figs.largo()));
    let mut res = (figs.figura(0).inicio(), Punto2::new(Q64::UNO, Q64::CERO));
    let mut acum = Q64::CERO;
    for i in 0..figs.n() {
        let f = figs.figura(i);
        let s0 = ticks(acum);
        acum += largo_figura(&f);
        let s1 = ticks(acum);
        let p = lectura(&f, s0, s1, t);
        let dir = match f {
            Figura::Linea { a, b } => (b - a).normalizar(),
            Figura::Arco { barrido, .. } => {
                let radial = Punto2::ORIGEN.polar(Q64::UNO, angulo_en(&f, s0, s1, t));
                if barrido < Q64::CERO { -radial.izquierda() } else { radial.izquierda() }
            }
        };
        res = (p, dir);
        if t <= s1 {
            break;
        }
    }
    res
}

/// Entrada en hélice de una cajera: vueltas alrededor de un centro, bajando, que empiezan y
/// terminan en el punto donde arranca la fila (pendiente de la rampa, 3°).
#[derive(Clone, Copy)]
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
    pub(crate) fn nueva(a: Punto2, u: Punto2, radio: Q64, antihorario: bool) -> Helice {
        let centro = a + u.escalar(radio);
        Helice { centro, radio, ang: (a - centro).angulo(), antihorario }
    }

    fn vuelta(&self) -> Figura {
        Figura::Arco { c: self.centro, r: self.radio, ang: self.ang, barrido: if self.antihorario { Q64::TAU } else { -Q64::TAU } }
    }

    /// ¿Entra la fresa (radio `radio`) en toda la vuelta, sin tocar el borde ni las islas?
    pub(crate) fn libre(&self, bordes: &Bordes, radio: Q64) -> bool {
        let mut ok = true;
        recorte::cuerdas(&self.vuelta(), &mut |a, b| ok &= bordes.libre(a, b, radio));
        ok
    }
}

/// La carga de la vuelta: escribe los pasos de la vuelta en la hoja.
pub(crate) struct Carga<'h, 'l> {
    pub(crate) h: &'h mut Hoja<'l>,
    pub(crate) p: &'h ParametrosCorte,
    pub(crate) dec: u32,
    pub(crate) resolucion: Q64,
    /// La z del nivel que se carga (las z de la carga se miden desde ahí).
    pub(crate) base: Q64,
}

impl Carga<'_, '_> {
    /// Sube, va arriba de `q` y baja hasta `z` (en rápido al plano de avance, y despacio).
    pub(crate) fn ir(&mut self, q: Punto2, z: Q64) -> Punta {
        let _ = self.h.paso(RETIRA, 0, 0, 0, 0, 0);
        let _ = self.h.paso(RAPIDO, q.x.0, q.y.0, 0, 0, 0);
        // Plano de avance: en rápido hasta ahí, si queda por encima de donde baja (medido con la z
        // de verdad: la del nivel más lo que se baja desde él).
        if let Some(za) = self.p.z_avance.filter(|za| *za > z + self.base) {
            let _ = self.h.paso(SUBE, 0, 0, 0, za.0, 0);
        }
        let _ = self.h.paso_con(ZETA, 0, 0, z.0, 0, 0, self.p.avance_z.0, false);
        Punta { p: q, z }
    }

    /// Una entrada o una salida, a la altura del nivel: la entrada recta y arco; la salida al
    /// revés. El código (G41/G42 D…, G40) va delante de la recta.
    pub(crate) fn guia(&mut self, g: &Guias, punta: &mut Punta, codigo: (i128, i128)) -> Result<(), ErrorGenerar> {
        let orden = if g.entrada { [g.recta, g.arco] } else { [g.arco, g.recta] };
        for f in orden.into_iter().flatten() {
            if codigo.0 != 0 && matches!(f, Figura::Linea { .. }) {
                self.h.paso(CODIGO, 0, 0, 0, codigo.0, codigo.1)?;
            }
            self.pedazo(&pedazo_de(&f), Q64::CERO, Q64::CERO, punta)?;
        }
        Ok(())
    }

    /// Un pedazo con la z de `za` a `zb`: recto, arco o, si con estos decimales el arco no
    /// cerraría, en cuerdas (como lo escribe hoy `trayectorias`).
    pub(crate) fn pedazo(&mut self, t: &Pedazo, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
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
    pub(crate) fn tramo(&mut self, c: &Cadena, desde: i64, hasta: i64, z0: Q64, z1: Q64, rampa: i64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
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

    /// Corta en recto hasta `q` a la altura de ahora.
    pub(crate) fn recta(&mut self, q: Punto2, punta: &mut Punta) {
        let _ = self.h.paso_con(LINEA, q.x.0, q.y.0, 0, 0, 0, self.p.avance.0, false);
        punta.p = q;
    }

    /// De `s0` a `s1` mm de una vuelta (cerrada, `s1` puede pasar del largo y cruzar la costura):
    /// la rampa en la parte más larga y después todo plano.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tramo_cerrado(&mut self, c: &Cadena, s0: Q64, s1: Q64, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        let (l, s0, s1) = (c.ticks, ticks(s0), ticks(s1));
        if s1 <= l {
            return self.abierto(c, s0, s1, za, zb, punta);
        }
        let (antes, despues) = (l - s0, s1 - l);
        if za > zb {
            if antes >= despues {
                self.abierto(c, s0, l, za, zb, punta)?;
                self.tramo(c, l, s0, zb, zb, 0, punta)?;
            } else {
                // Llegar al principio y bajar en rampa ahí; el principio es el final: volver por
                // el final hasta el inicio del tramo, ya abajo.
                self.tramo(c, s0, l, za, za, 0, punta)?;
                self.abierto(c, 0, despues, za, zb, punta)?;
                self.tramo(c, despues, 0, zb, zb, 0, punta)?;
                self.tramo(c, l, s0, zb, zb, 0, punta)?;
            }
        }
        self.tramo(c, s0, l, zb, zb, 0, punta)?;
        self.tramo(c, 0, despues, zb, zb, 0, punta)
    }

    /// Quita la cuña que dejó la última rampa de un recorrido cerrado.
    pub(crate) fn rematar(&mut self, c: &Cadena, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
        if c.cerrado && self.p.rampa {
            self.tramo(c, 0, ticks((za - zb) / PENDIENTE).min(c.ticks), zb, zb, 0, punta)?;
        }
        Ok(())
    }

    /// Baja por la hélice `h` de `za` a `zb` dando vueltas y da una vuelta más, plana, en el
    /// fondo.
    pub(crate) fn helice(&mut self, h: &Helice, za: Q64, zb: Q64) -> Punta {
        let t = h.vuelta();
        let mut punta = self.ir(t.inicio(), za);
        let largo = largo_figura(&t).max(Q64::de_fraccion(1, 1_000_000));
        let vueltas = (-(-((za - zb) / largo.mul(PENDIENTE))).piso()).clamp(1, 64);
        let pz = pedazo_de(&t);
        let mut z = za;
        for k in 1..=vueltas {
            let sig = za + Q64((zb.0 - za.0) * k as i128 / vueltas as i128);
            let _ = self.pedazo(&pz, z, sig, &mut punta);
            z = sig;
        }
        let _ = self.pedazo(&pz, zb, zb, &mut punta);
        punta
    }

    /// Los ticks de rampa que hacen falta para bajar de `za` a `zb`.
    pub(crate) fn rampa(&self, za: Q64, zb: Q64) -> i64 {
        if self.p.rampa { ticks((za - zb) / PENDIENTE).max(0) } else { 0 }
    }

    /// Un camino abierto de `s0` a `s1`: entra en rampa (ida y vuelta) si la pide y termina con
    /// una pasada plana a `zb`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn abierto(&mut self, c: &Cadena, s0: i64, s1: i64, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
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
    pub(crate) fn pasada(&mut self, c: &Cadena, za: Q64, zb: Q64, punta: &mut Punta) -> Result<(), ErrorGenerar> {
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
pub(crate) fn parte_de(za: Q64, zb: Q64, k: i64, de: i64) -> Q64 {
    za + Q64((zb.0 - za.0) * k as i128 / de as i128)
}

/// Un contorno por niveles. Cada nivel es una secuencia, medida desde su z; los niveles con la
/// misma forma (la misma bajada, desde el mismo lugar) son la misma secuencia, guardada una vez, y
/// el W pone cada una en su nivel. Al final, el remate de la cuña y el retiro. Sin escritor, solo
/// mira si entra.
fn contorno<F: FnMut(&[u8])>(figs: Figuras, cerrado: bool, puentes: Option<Puentes>, entrada: Option<&Entrada>, p: &ParametrosCorte, escribir: Option<&mut Escritor<F>>) -> Result<(), ErrorGenerar> {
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
        if let Some(e) = entrada {
            // Con entrada y salida, cada nivel llega por la entrada, da la vuelta entera (y el
            // solape, si es cerrada) y sale por la salida.
            let mut q = carga.ir(e.ge.inicio(e.pa), Q64::CERO);
            carga.guia(&e.ge, &mut q, e.codigo)?;
            carga.tramo(&c, 0, c.ticks, Q64::CERO, Q64::CERO, 0, &mut q)?;
            let t = ticks(e.s_fin).min(c.ticks);
            if cerrado && t > 0 {
                carga.tramo(&c, 0, t, Q64::CERO, Q64::CERO, 0, &mut q)?;
            }
            carga.guia(&e.gs, &mut q, if e.codigo.0 != 0 { (40, 0) } else { (0, 0) })?;
            sim[k] = carga.h.secuencia(desde)? as u8;
            ultima = (za, zb);
            n = k + 1;
            continue;
        }
        let mut q = match punta {
            Some(q) if cerrado => Punta { p: q.p, z: q.z - zb },
            _ => carga.ir(inicio, if p.rampa { za - zb } else { Q64::CERO }),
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

pub(crate) const CAMINO_LLENO: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("un contorno tiene demasiados tramos");

/// La fresa no entra en ningún lado de este contorno.
pub(crate) fn no_cabe(tramo: &[Elemento]) -> ErrorGenerar {
    ErrorGenerar::Offset(ErrorOffset::HerramientaNoCabe { entidad: tramo.first().map_or(0, |e| e.entidad) })
}

/// Recorre los contornos, de los más anidados al exterior. Los cerrados por fuera o por dentro
/// van por pasadas laterales, de la más lejana a la del borde: las compensadas por el recorte (el
/// offset, una vez por pasada) y cada recorrido que sale es una vuelta; los demás, sobre la línea.
/// Con entrada y salida, se prueban achicándolas hasta que no choquen. Sin escritor, solo mira si
/// entra.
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
            let (mut sin_puentes, mut sin_entrada, mut guia_imposible) = (0, 0, false);
            let guias = p.entrada_salida.activa() && p.lado != Lado::Centro && c.cerrado && radio > Q64::CERO;
            // Una vuelta: sus puentes (en la última pasada; un recorrido abierto se los reparte
            // según su largo), su entrada y salida, y su carga.
            let mut hacer = |figs: Figuras, cerrada: bool, pk: &ParametrosCorte, ultima: bool| -> Result<(), ErrorGenerar> {
                let largo = figs.largo();
                if ticks(largo) < 1 {
                    return Ok(());
                }
                let mut puentes = None;
                if ultima && suelta && c.cerrado && c.profundidad % 2 == 0 {
                    let parte = if cerrada { Q64::UNO } else { (largo / perimetro.max(Q64::de_fraccion(1, 1_000_000))).min(Q64::UNO) };
                    let v = Q64::de_entero(p.puentes as i64).mul(parte) - Q64::de_fraccion(1, 100);
                    let cuantos = (-(-v).piso()).max(1).min(p.puentes as i64) as u8;
                    puentes = Puentes::repartir(cuantos, largo, radio, p.espesor - p.z_superficie);
                    if puentes.is_none() {
                        sin_puentes += 1;
                    }
                }
                if guias {
                    // Del lado de lo que se descarta, achicándolas si chocan; si ni así entran,
                    // esta vuelta va sin ellas (y se avisa), salvo con G41/G42.
                    let es = &p.entrada_salida;
                    let lado = if d > Q64::CERO { Q64::UNO } else { -Q64::UNO };
                    let s_fin = if cerrada { es.solape.min(largo) } else { largo };
                    let ((pa, da), (pb, db)) = (punto_y_direccion(figs, Q64::CERO), punto_y_direccion(figs, s_fin));
                    let codigo = if p.compensacion.con_codigos() {
                        let izquierda = (lado > Q64::CERO) != (p.compensacion == TipoCompensacion::DesgasteInverso);
                        (if izquierda { 41 } else { 42 }, p.herramienta.map_or(1, |h| h.0) as i128)
                    } else {
                        (0, 0)
                    };
                    // Se revisa lo que de verdad recorre la fresa: en la computadora, la guía tal
                    // cual; en el control, la que el control corre el radio (recta desplazada,
                    // arco de radio R·e − r con el mismo centro); sin compensar, nada.
                    let probar = |e: Q64| -> Option<(Guias, Guias)> {
                        let (ge, gs) = (Guias::nueva(pa, da, lado, &es.entrada, true, e), Guias::nueva(pb, db, lado, &es.salida, false, e));
                        let ok = match p.compensacion {
                            TipoCompensacion::Sin => true,
                            TipoCompensacion::Control => {
                                let corrida = |g: &Guia| -> Option<Guia> {
                                    let (l, r_arco) = (g.largo_recta.mul(e), g.radio_arco.mul(e));
                                    let hay_arco = g.radio_arco > Q64::CERO && g.barrido_arco > Q64::CERO;
                                    (l >= radio && (!hay_arco || r_arco > radio)).then(|| Guia { largo_recta: l, radio_arco: if hay_arco { r_arco - radio } else { Q64::CERO }, ..*g })
                                };
                                let afuera = |q: Punto2, dir: Punto2| q + dir.izquierda().escalar(lado.mul(radio));
                                match (corrida(&es.entrada), corrida(&es.salida)) {
                                    (Some(ce), Some(cs)) => Guias::nueva(afuera(pa, da), da, lado, &ce, true, Q64::UNO).libre(&bordes, radio) && Guias::nueva(afuera(pb, db), db, lado, &cs, false, Q64::UNO).libre(&bordes, radio),
                                    _ => false,
                                }
                            }
                            _ => ge.libre(&bordes, radio) && gs.libre(&bordes, radio),
                        };
                        ok.then_some((ge, gs))
                    };
                    let escalas = [Q64::UNO, Q64::MEDIO, Q64::de_fraccion(1, 4), Q64::de_fraccion(1, 8)];
                    match escalas.into_iter().find_map(probar) {
                        Some((ge, gs)) => return contorno(figs, cerrada, puentes, Some(&Entrada { ge, gs, pa, s_fin, codigo }), pk, w.as_deref_mut()),
                        None if p.compensacion.con_codigos() => {
                            guia_imposible = true;
                            return Ok(());
                        }
                        None => sin_entrada += 1,
                    }
                }
                contorno(figs, cerrada, puentes, None, pk, w.as_deref_mut())
            };
            if c.cerrado && p.lado != Lado::Centro && radio > Q64::CERO {
                // Pasadas laterales, de la más lejana a la del borde. Las que no entran (agujeros
                // chicos) se saltean; la última tiene que entrar.
                let n = p.pasadas.n as usize;
                let geometria = p.compensacion.sobre_geometria();
                for k in 0..n {
                    let extra = p.pasadas.extra[k] + p.sobremetal_pared;
                    let ultima = k == n - 1;
                    if geometria && extra == Q64::CERO {
                        // Sobre la línea del dibujo (el control corre el radio, o va sin compensar).
                        hacer(Figuras::Pieza(tramo), true, p, ultima)?;
                        continue;
                    }
                    let base = if geometria { Q64::CERO } else { radio };
                    let dk = if extra == Q64::CERO { d } else if d > Q64::CERO { base + extra } else { -(base + extra) };
                    let mut pk = *p;
                    if p.pasadas.acabado >> k & 1 == 1 && p.pasadas.acabado_solo_al_fondo {
                        pk.paso_z = Q64::CERO;
                        pk.pasadas_z_acabado = 0;
                    }
                    let mut error = None;
                    let (faltan, hubo) = camino
                        .compensado_con(tramo, &bordes, dk, p.esquinas, &mut |cm: &Camino| {
                            for kk in 0..cm.n_cadenas {
                                let rec = cm.cadena(kk);
                                if error.is_none() {
                                    error = hacer(Figuras::Camino(rec), rec.cerrado, &pk, ultima).err();
                                }
                            }
                        })
                        .map_err(|_| CAMINO_LLENO)?;
                    if let Some(e) = error {
                        return Err(e);
                    }
                    if ultima {
                        if !hubo {
                            return Err(no_cabe(tramo));
                        }
                        r.sin_alcanzar += faltan;
                    }
                }
            } else {
                hacer(Figuras::Pieza(tramo), c.cerrado, p, true)?;
            }
            r.sin_puentes += sin_puentes;
            r.sin_entrada += sin_entrada;
            if guia_imposible {
                return Err(ErrorGenerar::Parametro("la entrada o la salida chocan con la pieza y con G41/G42 no se puede ir sin ellas: achicalas"));
            }
            r.contornos += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
