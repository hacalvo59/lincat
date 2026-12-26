//! La simulación del torno: la barra como dos radios por cada muestra a lo largo del eje (el de
//! afuera y el del agujero), y el programa que la va rebajando. Lee el G-code de torno (G18:
//! `X` en diámetro, `Z` por el eje, `I` y `K` del centro del arco, `I` en el radio) y dice qué
//! quedó y si algún rápido (G0) cortó material (un choque).
//!
//! **Cada herramienta con su forma** ([`Forma`]): la plaquita con el radio de su punta y sus dos
//! filos (el ángulo de la plaquita y el de posición), la cuchilla con su ancho y sus dos esquinas,
//! la barra de interiores, la plaquita de roscar y la mecha. La forma corta entera: si el filo de
//! atrás de una plaquita pasa por la pieza, la pieza queda cortada (como en la máquina). El punto
//! que se programa es la **punta teórica**: donde se cruzan las rectas que tocan la punta redonda
//! por abajo y por el lado del plato (la que se toca al poner a cero la herramienta).
//!
//! **La compensación del radio de la punta** (G41/G42, la apaga G40): el control lleva el centro
//! de la punta redonda corrido por su radio, a la derecha del camino (G42) o a la izquierda (G41).
//! La simulación hace lo mismo que el control: corre cada tramo; en una esquina de afuera la
//! punta da la vuelta alrededor, en una de adentro los dos tramos se cortan donde se cruzan. Que
//! la punta quede del lado del material es un error del programa ([`ErrorTorno::Compensacion`]).
//!
//! **La rosca** (G32): la barra es un radio por muestra y el filete es una espiral, así que la
//! rosca se ve como lo que deja girando: rebajada hasta el fondo del filete. Además se anota
//! dónde pasó y hasta qué radio llegó ([`Rosca`]).
//!
//! Lo que queda separado del plato se cae: cuando un corte deja una muestra sin material (al
//! refrentar o al tronzar), todo lo que está adelante deja de estar en la barra.
//!
//! La memoria la da quien llama ([`PiezaTorno::muestras`]).

use crate::gcode::{ErrorGcode, Lineas};
use motor::q64::{Punto2, Q64};

/// Lo que se toma por igual al comparar radios (mm).
const TOL: Q64 = Q64::de_fraccion(1, 10_000);
/// Lo que se toma por igual al contar muestras (en muestras: el paso no siempre es exacto en
/// binario, como 0,1).
const CASI: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Lo que se toma por cero en las cuentas de la forma (mm).
const NADA: Q64 = Q64::de_fraccion(1, 1_000_000_000);
/// Cuerdas de un arco, como mucho.
const MAX_CUERDAS: i64 = 4096;
/// Lo más largo que se mira de una herramienta a lo largo del eje (mm): de ahí en más no corta.
pub const LARGO_FORMA: i64 = 120;
/// Puntas de la figura de una herramienta, como mucho.
const MAX_PUNTAS: usize = 48;
/// Cuerdas de la punta redonda de una plaquita.
const CUERDAS_PUNTA: i64 = 32;
/// Al compensar, la punta da la vuelta a una esquina de afuera de a no más de este ángulo
/// (2°, en radianes: la cuerda se aparta del arco menos de 0,0002 del radio).
const VUELTA: Q64 = Q64::de_fraccion(349, 10_000);
/// Lejos: más alto (o más bajo) que cualquier pieza.
const LEJOS: Q64 = Q64::de_entero(1 << 40);

/// La forma de una herramienta, vista en el plano ZX (z por el eje, r para arriba) desde la
/// punta teórica. Ángulos en grados, medidas en mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    /// Un punto: sin la forma (lo de antes).
    Punta,
    /// Plaquita de afuera, que corta hacia el plato: el radio de la punta, el ángulo entre sus
    /// dos filos (80 la «C», 55 la «D», 35 la «V»), el de posición (entre el filo de adelante y el
    /// avance hacia el plato: 93 o 95 llegan a una cara a escuadra) y el largo de los filos.
    /// Arriba de la plaquita está el porta (todo lo de arriba es herramienta).
    Plaquita { radio: Q64, angulo: Q64, posicion: Q64, largo: Q64 },
    /// Barra de interiores: la plaquita dada vuelta (corta hacia arriba, adentro del agujero) y
    /// la barra, del diámetro `barra`, que sale por el frente; `largo` es lo que entra. La
    /// plaquita sobresale de la barra un octavo de su diámetro.
    Interior { radio: Q64, angulo: Q64, posicion: Q64, barra: Q64, largo: Q64 },
    /// Cuchilla de ranurar o de tronzar: su ancho, el radio de sus dos esquinas y lo hondo que
    /// entra. La punta teórica es la esquina del lado del frente (ocupa de `z` a `z − ancho`);
    /// con `atras`, la del lado del plato (ocupa de `z` a `z + ancho`).
    Cuchilla { ancho: Q64, radio: Q64, largo: Q64, atras: bool },
    /// Plaquita de roscar: la punta en V del ángulo del filete (60 la métrica) y su largo.
    Roscar { angulo: Q64, largo: Q64 },
    /// Mecha en el eje (X0): su diámetro, el ángulo de la punta (118) y su largo. La punta
    /// teórica es la punta de la mecha.
    Mecha { diametro: Q64, angulo: Q64, largo: Q64 },
}

/// Grados → radianes.
fn grados(g: Q64) -> Q64 {
    g.mul_div(Q64::PI, Q64::de_entero(180))
}

/// El largo 1 hacia el ángulo `a` (radianes).
fn hacia(a: Q64) -> Punto2 {
    let (s, c) = a.sin_cos();
    Punto2::new(c, s)
}

/// Las puntas de una figura, en orden (es convexa).
struct Figura2 {
    p: [Punto2; MAX_PUNTAS],
    n: usize,
    /// Todo lo de arriba también es herramienta (el porta).
    abierta: bool,
}

impl Figura2 {
    const fn nueva(abierta: bool) -> Self {
        Self { p: [Punto2::ORIGEN; MAX_PUNTAS], n: 0, abierta }
    }

    fn poner(&mut self, q: Punto2) {
        if self.n < MAX_PUNTAS {
            self.p[self.n] = q;
            self.n += 1;
        }
    }

    /// El arco de centro `c` y `radio`, de `desde` a `hasta` (radianes, antihorario).
    fn arco(&mut self, c: Punto2, radio: Q64, desde: Q64, hasta: Q64, cuerdas: i64) {
        for j in 0..=cuerdas {
            let a = desde + (hasta - desde).mul_div(Q64::de_entero(j), Q64::de_entero(cuerdas));
            self.poner(c + hacia(a).escalar(radio));
        }
    }

    /// Dada vuelta en el radio (de arriba a abajo).
    fn espejo(&mut self) {
        for q in self.p[..self.n].iter_mut() {
            q.y = -q.y;
        }
    }

    /// Lo que la figura ocupa en el radio a `dz`: `(abajo, arriba)`, o nada.
    fn columna(&self, dz: Q64) -> Option<(Q64, Q64)> {
        let mut hallado: Option<(Q64, Q64)> = None;
        let mut poner = |r: Q64| hallado = Some(hallado.map_or((r, r), |(a, b)| (a.min(r), b.max(r))));
        for j in 0..self.n {
            let (a, b) = (self.p[j], self.p[(j + 1) % self.n]);
            if dz < a.x.min(b.x) - NADA || dz > a.x.max(b.x) + NADA {
                continue;
            }
            if (b.x - a.x).abs() <= NADA {
                poner(a.y);
                poner(b.y);
            } else {
                poner(a.y + (b.y - a.y).mul_div(dz - a.x, b.x - a.x));
            }
        }
        hallado.map(|(a, b)| (a, if self.abierta { LEJOS } else { b }))
    }

    fn z_extremos(&self) -> (Q64, Q64) {
        self.p[..self.n].iter().fold((LEJOS, -LEJOS), |(a, b), q| (a.min(q.x), b.max(q.x)))
    }
}

/// La plaquita de afuera con la punta teórica en el origen (o la de adentro, dada vuelta).
fn plaquita(radio: Q64, angulo: Q64, posicion: Q64, largo: Q64, adentro: bool) -> Figura2 {
    let mut f = Figura2::nueva(!adentro);
    // El filo de adelante (del lado del plato) sube a 180° − posición; el de atrás, a eso menos
    // el ángulo de la plaquita. La punta redonda los une por abajo.
    let a1 = grados(Q64::de_entero(180) - posicion);
    let a2 = a1 - grados(angulo);
    let c = Punto2::new(radio, radio);
    let t1 = c + hacia(a1 + Q64::PI_2).escalar(radio);
    let t2 = c + hacia(a2 - Q64::PI_2).escalar(radio);
    f.poner(t1 + hacia(a1).escalar(largo));
    f.arco(c, radio, a1 + Q64::PI_2, a2 - Q64::PI_2 + Q64::TAU, CUERDAS_PUNTA);
    f.poner(t2 + hacia(a2).escalar(largo));
    if adentro {
        f.espejo();
    }
    f
}

impl Forma {
    /// El radio que corre el control al compensar (el de la punta o de las esquinas).
    pub fn radio(&self) -> Q64 {
        match *self {
            Forma::Plaquita { radio, .. } | Forma::Interior { radio, .. } | Forma::Cuchilla { radio, .. } => radio,
            Forma::Punta | Forma::Roscar { .. } | Forma::Mecha { .. } => Q64::CERO,
        }
    }

    /// El centro de la punta redonda, visto desde la punta teórica.
    pub fn centro(&self) -> Punto2 {
        match *self {
            Forma::Plaquita { radio, .. } => Punto2::new(radio, radio),
            Forma::Interior { radio, .. } => Punto2::new(radio, -radio),
            Forma::Cuchilla { radio, atras: false, .. } => Punto2::new(-radio, radio),
            Forma::Cuchilla { radio, atras: true, .. } => Punto2::new(radio, radio),
            Forma::Punta | Forma::Roscar { .. } | Forma::Mecha { .. } => Punto2::ORIGEN,
        }
    }

    /// ¿Trabaja adentro del agujero (el material le queda arriba)?
    pub fn adentro(&self) -> bool {
        matches!(self, Forma::Interior { .. } | Forma::Mecha { .. })
    }

    /// Las partes de la figura (cada una convexa).
    fn partes(&self, mut f: impl FnMut(&Figura2)) {
        match *self {
            Forma::Punta => {
                let mut p = Figura2::nueva(true);
                p.poner(Punto2::ORIGEN);
                f(&p);
            }
            Forma::Plaquita { radio, angulo, posicion, largo } => f(&plaquita(radio, angulo, posicion, largo, false)),
            Forma::Interior { radio, angulo, posicion, barra, largo } => {
                f(&plaquita(radio, angulo, posicion, barra.mul(Q64::MEDIO).min(largo), true));
                let mut b = Figura2::nueva(false);
                let cabeza = -barra.mul(Q64::de_fraccion(1, 8));
                for q in [Punto2::new(Q64::CERO, cabeza), Punto2::new(largo, cabeza), Punto2::new(largo, cabeza - barra), Punto2::new(Q64::CERO, cabeza - barra)] {
                    b.poner(q);
                }
                f(&b);
            }
            Forma::Cuchilla { ancho, radio, largo, atras } => {
                let mut p = Figura2::nueva(true);
                let d = if atras { ancho } else { Q64::CERO };
                p.poner(Punto2::new(d - ancho, largo));
                p.arco(Punto2::new(d - ancho + radio, radio), radio, Q64::PI, Q64::PI + Q64::PI_2, CUERDAS_PUNTA / 2);
                p.arco(Punto2::new(d - radio, radio), radio, Q64::PI + Q64::PI_2, Q64::TAU, CUERDAS_PUNTA / 2);
                p.poner(Punto2::new(d, largo));
                f(&p);
            }
            Forma::Roscar { angulo, largo } => {
                let mut p = Figura2::nueva(true);
                let (s, c) = grados(angulo).mul(Q64::MEDIO).sin_cos();
                p.poner(Punto2::new(-largo.mul(s), largo.mul(c)));
                p.poner(Punto2::ORIGEN);
                p.poner(Punto2::new(largo.mul(s), largo.mul(c)));
                f(&p);
            }
            Forma::Mecha { diametro, angulo, largo } => {
                let mut p = Figura2::nueva(false);
                let r = diametro.mul(Q64::MEDIO);
                let (s, c) = grados(angulo).mul(Q64::MEDIO).sin_cos();
                let t = r.mul_div(c, s.max(NADA));
                for q in [Punto2::ORIGEN, Punto2::new(t, r), Punto2::new(largo.max(t), r), Punto2::new(largo.max(t), -r), Punto2::new(t, -r)] {
                    p.poner(q);
                }
                f(&p);
            }
        }
    }
}

/// Una herramienta en la torreta: su lugar, su corrector (sin él, cualquiera) y su forma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Puesto {
    pub lugar: u32,
    pub corrector: Option<u32>,
    pub forma: Forma,
}

/// Dónde anduvo la plaquita de roscar (G32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rosca {
    /// De dónde a dónde por el eje.
    pub frente: Q64,
    pub fondo: Q64,
    /// El radio más hondo (afuera) o más alto (adentro) al que llegó la punta.
    pub radio: Q64,
    pub pasadas: u32,
}

/// Un tramo de la pieza girada, para verla: de `z0` (el lado del frente) a `z1`, el radio de
/// afuera y el del agujero en sus dos puntas (en el medio, en recta). Sin agujero, cero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Anillo {
    pub z0: Q64,
    pub z1: Q64,
    pub afuera: [Q64; 2],
    pub hueco: [Q64; 2],
}

/// Lo que pasó al simular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResumenTorno {
    /// Movimientos de corte y rápidos leídos.
    pub cortes: u32,
    pub rapidos: u32,
    /// Rápidos que sacaron material o herramientas metidas en el material, y la línea del
    /// primero.
    pub choques: u32,
    pub primer_choque: Option<u32>,
    pub rosca: Option<Rosca>,
}

/// Qué impidió simular.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorTorno {
    Lectura(ErrorGcode),
    /// Un arco sin centro (sin I ni K) o de radio cero, en esa línea.
    Arco(u32),
    /// La compensación pone la punta del lado del material, o el camino compensado tiene
    /// demasiados tramos verticales, en esa línea.
    Compensacion(u32),
    /// La memoria que se dio no alcanza para la barra.
    Memoria,
}

impl core::fmt::Display for ErrorTorno {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ErrorTorno::Lectura(e) => write!(f, "{e}"),
            ErrorTorno::Arco(l) => write!(f, "línea {l}: arco sin centro"),
            ErrorTorno::Compensacion(l) => write!(f, "línea {l}: la compensación pone la punta del lado del material"),
            ErrorTorno::Memoria => write!(f, "la memoria de la simulación del torno no alcanza para la barra"),
        }
    }
}

/// La forma de la herramienta puesta, en columnas de a un paso: lo que ocupa en el radio.
struct Cargada {
    /// La primera columna: dz = k0 · paso.
    k0: i64,
    n: usize,
    /// ¿Lo de abajo baja y después sube, y lo de arriba sube y después baja? Entonces lo más
    /// bajo de un tramo de columnas está en la más cercana a `kmin` (y lo más alto, a `kmax`).
    convexa: bool,
    kmin: usize,
    kmax: usize,
    forma: Forma,
}

/// La compensación encendida: de qué lado.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lado {
    Izquierda,
    Derecha,
}

/// La barra en el torno.
pub struct PiezaTorno<'a> {
    /// Por muestra: el radio de afuera y el del agujero (sin material si el de afuera no pasa
    /// del de adentro).
    afuera: &'a mut [Q64],
    hueco: &'a mut [Q64],
    /// Por columna de la forma: lo de abajo y lo de arriba.
    abajo: &'a mut [Q64],
    arriba: &'a mut [Q64],
    /// La z de la primera muestra (el frente del bruto) y la distancia entre muestras.
    z_frente: Q64,
    paso: Q64,
    herramienta: Cargada,
    /// La compensación: el lado, el tramo del centro que espera (su final depende del que
    /// sigue) y por dónde iba el tramo programado anterior.
    comp: Option<Lado>,
    pendiente: Option<(Punto2, Punto2)>,
    direccion: Punto2,
}

/// Lo que hizo una pasada de la herramienta.
#[derive(Default, Clone, Copy)]
struct Efecto {
    saco: bool,
    enterrada: bool,
    /// La última muestra que quedó sin material (lo de adelante se cae).
    vacia: Option<usize>,
}

impl Efecto {
    fn con(mut self, o: Efecto) -> Efecto {
        self.saco |= o.saco;
        self.enterrada |= o.enterrada;
        self.vacia = self.vacia.max(o.vacia);
        self
    }
}

impl<'a> PiezaTorno<'a> {
    fn columnas(z_frente: Q64, z_fondo: Q64, paso: Q64) -> usize {
        if paso <= Q64::CERO || z_frente <= z_fondo {
            return 0;
        }
        ((z_frente - z_fondo) / paso + CASI).piso().max(0) as usize + 1
    }

    fn columnas_forma(paso: Q64) -> usize {
        if paso <= Q64::CERO {
            return 0;
        }
        (Q64::de_entero(LARGO_FORMA) / paso).piso().max(0) as usize + 3
    }

    /// Cuántos números hacen falta para una barra de `z_frente` a `z_fondo`, de a `paso`.
    pub fn muestras(z_frente: Q64, z_fondo: Q64, paso: Q64) -> usize {
        let n = Self::columnas(z_frente, z_fondo, paso);
        if n == 0 {
            return 0;
        }
        2 * n + 2 * Self::columnas_forma(paso)
    }

    /// La barra entera, de `radio`, de `z_frente` a `z_fondo` (cada muestra `paso` más hacia el
    /// plato), en la memoria que da quien llama ([`PiezaTorno::muestras`]).
    pub fn nueva(buf: &'a mut [Q64], radio: Q64, z_frente: Q64, z_fondo: Q64, paso: Q64) -> Result<Self, ErrorTorno> {
        let n = Self::columnas(z_frente, z_fondo, paso);
        let f = Self::columnas_forma(paso);
        if n == 0 || buf.len() < 2 * n + 2 * f {
            return Err(ErrorTorno::Memoria);
        }
        let (afuera, resto) = buf.split_at_mut(n);
        let (hueco, resto) = resto.split_at_mut(n);
        let (abajo, resto) = resto.split_at_mut(f);
        let arriba = &mut resto[..f];
        afuera.fill(radio);
        hueco.fill(Q64::CERO);
        let mut p = Self {
            afuera,
            hueco,
            abajo,
            arriba,
            z_frente,
            paso,
            herramienta: Cargada { k0: 0, n: 0, convexa: true, kmin: 0, kmax: 0, forma: Forma::Punta },
            comp: None,
            pendiente: None,
            direccion: Punto2::ORIGEN,
        };
        p.cargar(Forma::Punta);
        Ok(p)
    }

    /// La pieza que quedó entre `z_alto` y `z_bajo`, resumida para verla girada: tramos donde
    /// los dos radios van en recta (cada muestra a menos de `tol` de la recta), del frente al
    /// plato. Donde no hay material se corta. Devuelve cuántos puso en `out` (si no entran, los
    /// primeros).
    pub fn anillos(&self, z_alto: Q64, z_bajo: Q64, tol: Q64, out: &mut [Anillo]) -> usize {
        /// El tramo que se arma: dónde empieza y lo que admiten las pendientes de los radios.
        struct Armando {
            z0: Q64,
            r0: [Q64; 2],
            lo: [Q64; 2],
            hi: [Q64; 2],
            ultimo: (Q64, [Q64; 2]),
        }
        let nuevo = |z: Q64, r: [Q64; 2]| Armando { z0: z, r0: r, lo: [Q64::MIN; 2], hi: [Q64::MAX; 2], ultimo: (z, r) };
        let mut n = 0;
        let mut cerrar = |a: &Armando, n: &mut usize| {
            if a.ultimo.0 < a.z0 && *n < out.len() {
                out[*n] = Anillo { z0: a.z0, z1: a.ultimo.0, afuera: [a.r0[0], a.ultimo.1[0]], hueco: [a.r0[1], a.ultimo.1[1]] };
                *n += 1;
            }
        };
        let mut actual: Option<Armando> = None;
        for i in 0..self.afuera.len() {
            let z = self.z(i);
            if z > z_alto || z < z_bajo {
                continue;
            }
            let r = [self.afuera[i], self.hueco[i]];
            if r[0] <= r[1] {
                if let Some(a) = actual.take() {
                    cerrar(&a, &mut n);
                }
                continue;
            }
            let Some(a) = actual.as_mut() else {
                actual = Some(nuevo(z, r));
                continue;
            };
            let dz = a.z0 - z;
            let mut entra = true;
            let (mut lo, mut hi) = (a.lo, a.hi);
            for k in 0..2 {
                lo[k] = lo[k].max((r[k] - tol - a.r0[k]) / dz);
                hi[k] = hi[k].min((r[k] + tol - a.r0[k]) / dz);
                entra &= lo[k] <= hi[k];
            }
            if entra {
                (a.lo, a.hi, a.ultimo) = (lo, hi, (z, r));
                continue;
            }
            // No entra en la recta: el tramo termina en la muestra anterior y sigue desde ella.
            let (zu, ru) = a.ultimo;
            cerrar(a, &mut n);
            let mut b = nuevo(zu, ru);
            let dz = zu - z;
            for k in 0..2 {
                b.lo[k] = (r[k] - tol - ru[k]) / dz;
                b.hi[k] = (r[k] + tol - ru[k]) / dz;
            }
            b.ultimo = (z, r);
            actual = Some(b);
        }
        if let Some(a) = actual {
            cerrar(&a, &mut n);
        }
        n
    }

    /// La z de la muestra `i`.
    pub fn z(&self, i: usize) -> Q64 {
        Q64(self.z_frente.0 - self.paso.0 * i as i128)
    }

    /// El radio de afuera que quedó en cada muestra: `(z, radio)` (cero donde no hay material).
    pub fn radios(&self) -> impl Iterator<Item = (Q64, Q64)> + '_ {
        (0..self.afuera.len()).map(|i| (self.z(i), self.afuera[i]))
    }

    /// El radio del agujero en cada muestra: `(z, radio)` (cero si no hay agujero).
    pub fn huecos(&self) -> impl Iterator<Item = (Q64, Q64)> + '_ {
        (0..self.hueco.len()).map(|i| (self.z(i), self.hueco[i]))
    }

    fn indice(&self, z: Q64) -> Option<usize> {
        if z > self.z_frente + TOL {
            return None;
        }
        let i = ((self.z_frente - z) / self.paso + Q64::MEDIO).piso();
        (i >= 0 && (i as usize) < self.afuera.len()).then_some(i as usize)
    }

    /// El radio de afuera en la muestra más cercana a `z` (`None` fuera de la barra).
    pub fn radio_en(&self, z: Q64) -> Option<Q64> {
        self.indice(z).map(|i| self.afuera[i])
    }

    /// El radio del agujero en la muestra más cercana a `z`.
    pub fn hueco_en(&self, z: Q64) -> Option<Q64> {
        self.indice(z).map(|i| self.hueco[i])
    }

    fn de_columna(&self, k: i64) -> Q64 {
        Q64(self.paso.0 * k as i128)
    }

    /// Pone la forma de la herramienta en columnas.
    fn cargar(&mut self, forma: Forma) {
        let (mut zmin, mut zmax) = (LEJOS, -LEJOS);
        forma.partes(|p| {
            let (a, b) = p.z_extremos();
            zmin = zmin.min(a);
            zmax = zmax.max(b);
        });
        let mut k0 = (zmin / self.paso + CASI).piso();
        let k1 = -(-(zmax / self.paso - CASI)).piso();
        let mut n = ((k1 - k0 + 1).max(1) as usize).min(self.abajo.len());
        for k in 0..n {
            let dz = self.de_columna(k0 + k as i64);
            let mut col: Option<(Q64, Q64)> = None;
            forma.partes(|p| {
                if let Some((a, b)) = p.columna(dz) {
                    col = Some(col.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
                }
            });
            let (a, b) = col.unwrap_or((LEJOS, -LEJOS));
            self.abajo[k] = a;
            self.arriba[k] = b;
        }
        // Las columnas de las puntas que la figura no alcanza a tocar (queda entre dos) se quitan.
        let llena = |s: &Self, k: usize| s.abajo[k] <= s.arriba[k];
        let primera = (0..n).find(|&k| llena(self, k)).unwrap_or(0);
        let ultima = (0..n).rev().find(|&k| llena(self, k)).unwrap_or(0);
        if primera > 0 {
            self.abajo.copy_within(primera..=ultima, 0);
            self.arriba.copy_within(primera..=ultima, 0);
        }
        k0 += primera as i64;
        n = ultima.saturating_sub(primera) + 1;
        // ¿Convexa? Lo de abajo baja y sube; lo de arriba sube y baja; sin columnas vacías.
        let kmin = (0..n).min_by_key(|&k| self.abajo[k]).unwrap_or(0);
        let kmax = (0..n).max_by_key(|&k| self.arriba[k]).unwrap_or(0);
        let vacia = (0..n).any(|k| self.abajo[k] > self.arriba[k]);
        // Hasta `m` va en un sentido (baja si `primero_baja`) y después en el otro.
        let de_un_pico = |v: &[Q64], m: usize, primero_baja: bool| {
            (1..n).all(|k| {
                let (a, b) = (v[k - 1], v[k]);
                let baja = b <= a + NADA;
                let sube = b >= a - NADA;
                if (k <= m) == primero_baja {
                    baja
                } else {
                    sube
                }
            })
        };
        let convexa = !vacia && de_un_pico(self.abajo, kmin, true) && de_un_pico(self.arriba, kmax, false);
        self.herramienta = Cargada { k0, n, convexa, kmin, kmax, forma };
    }

    /// Lo que ocupa la forma a `dz` de la punta teórica (entre columnas, a proporción).
    fn forma_en(&self, dz: Q64) -> Option<(Q64, Q64)> {
        let h = &self.herramienta;
        let t = dz / self.paso - Q64::de_entero(h.k0);
        let k = t.piso();
        let f = t - Q64::de_entero(k);
        let col = |k: i64| -> Option<(Q64, Q64)> {
            if k < 0 || k as usize >= h.n {
                return None;
            }
            let (a, b) = (self.abajo[k as usize], self.arriba[k as usize]);
            (a <= b).then_some((a, b))
        };
        if f <= CASI {
            return col(k);
        }
        if f >= Q64::UNO - CASI {
            return col(k + 1);
        }
        let ((a0, b0), (a1, b1)) = (col(k)?, col(k + 1)?);
        Some((a0 + (a1 - a0).mul(f), b0 + (b1 - b0).mul(f)))
    }

    /// Saca de la muestra `i` lo que ocupa la herramienta, de `a` a `b` en el radio (con signo:
    /// lo que pasa del eje gira y ocupa el otro lado).
    fn quitar(&mut self, i: usize, a: Q64, b: Q64) -> Efecto {
        let (a, b) = if a >= Q64::CERO {
            (a, b)
        } else if b <= Q64::CERO {
            (-b, -a)
        } else {
            (Q64::CERO, (-a).max(b))
        };
        let (ri, re) = (self.hueco[i], self.afuera[i]);
        let mut e = Efecto::default();
        if re <= ri || b <= ri || a >= re {
            return e;
        }
        if a <= ri && b >= re {
            e.saco = re - ri > TOL;
            self.afuera[i] = Q64::CERO;
            self.hueco[i] = Q64::CERO;
            e.vacia = Some(i);
        } else if a <= ri {
            e.saco = b - ri > TOL;
            self.hueco[i] = b;
        } else if b >= re {
            e.saco = re - a > TOL;
            self.afuera[i] = a;
        } else {
            e.enterrada = b - a > TOL;
        }
        e
    }

    /// Las muestras (índices) entre `z_alto` y `z_bajo`.
    fn entre(&self, z_alto: Q64, z_bajo: Q64) -> (usize, usize) {
        let n = self.afuera.len() as i64;
        let desde = (-(-((self.z_frente - z_alto) / self.paso - CASI)).piso()).clamp(0, n);
        let hasta = (((self.z_frente - z_bajo) / self.paso + CASI).piso() + 1).clamp(0, n);
        (desde as usize, hasta.max(desde) as usize)
    }

    /// Pasa la herramienta con la punta teórica de `p` a `q` en recto. En cada muestra mira lo
    /// más bajo y lo más alto que ocupa la herramienta en todo el camino: en las puntas y donde
    /// una columna de la forma pasa por la muestra (entre esas, todo va en recto).
    fn barrer(&mut self, p: Punto2, q: Punto2) -> Efecto {
        let (k0, n, convexa, kmin, kmax) = {
            let h = &self.herramienta;
            (h.k0, h.n, h.convexa, h.kmin, h.kmax)
        };
        if n == 0 {
            return Efecto::default();
        }
        let (d0, d1) = (self.de_columna(k0), self.de_columna(k0 + n as i64 - 1));
        let (zlo, zhi) = (p.x.min(q.x), p.x.max(q.x));
        let (desde, hasta) = self.entre(zhi + d1, zlo + d0);
        let vertical = zhi - zlo <= NADA;
        let horizontal = (q.y - p.y).abs() <= NADA;
        let mut e = Efecto::default();
        for i in desde..hasta {
            let zi = self.z(i);
            // Lo que se mira de la forma: dz = zi − z de la punta, entre u y v.
            let (u, v) = ((zi - zhi).max(d0), (zi - zlo).min(d1));
            if u > v + NADA {
                continue;
            }
            let (mut a, mut b) = (LEJOS, -LEJOS);
            if vertical {
                if let Some((lo, hi)) = self.forma_en(zi - p.x) {
                    (a, b) = (p.y.min(q.y) + lo, p.y.max(q.y) + hi);
                }
            } else if horizontal && convexa {
                let lo = self.forma_en(self.de_columna(k0 + kmin as i64).clamp(u, v)).map(|x| x.0);
                let hi = self.forma_en(self.de_columna(k0 + kmax as i64).clamp(u, v)).map(|x| x.1);
                if let (Some(lo), Some(hi)) = (lo, hi) {
                    (a, b) = (p.y + lo, p.y + hi);
                }
            } else {
                let r_en = |dz: Q64| p.y + (q.y - p.y).mul_div(zi - dz - p.x, q.x - p.x);
                let mut mirar = |dz: Q64, col: Option<(Q64, Q64)>| {
                    if let Some((lo, hi)) = col {
                        let r = r_en(dz);
                        a = a.min(r + lo);
                        b = b.max(r + hi);
                    }
                };
                mirar(u, self.forma_en(u));
                mirar(v, self.forma_en(v));
                let ka = (-(-(u / self.paso - CASI)).piso() - k0).max(0);
                let kb = ((v / self.paso + CASI).piso() - k0).min(n as i64 - 1);
                for k in ka..=kb {
                    let (lo, hi) = (self.abajo[k as usize], self.arriba[k as usize]);
                    if lo <= hi {
                        mirar(self.de_columna(k0 + k), Some((lo, hi)));
                    }
                }
            }
            if a <= b {
                e = e.con(self.quitar(i, a, b));
            }
        }
        e
    }

    /// Lo que se cae: todo lo de adelante de la última muestra que quedó sin material.
    fn caer(&mut self, e: Efecto) {
        if let Some(i) = e.vacia {
            self.afuera[..i].fill(Q64::CERO);
            self.hueco[..i].fill(Q64::CERO);
        }
    }

    /// Pasa la herramienta con el centro de la punta de `a` a `b`.
    fn por_el_centro(&mut self, a: Punto2, b: Punto2) -> Efecto {
        let c = self.herramienta.forma.centro();
        let e = self.barrer(a - c, b - c);
        self.caer(e);
        e
    }

    /// Un tramo programado de `a` a `b` con la compensación encendida: el centro de la punta va
    /// corrido por el radio. El tramo del centro queda esperando hasta saber cómo sigue (en
    /// una esquina de adentro se acorta).
    fn compensar(&mut self, a: Punto2, b: Punto2, linea: u32) -> Result<Efecto, ErrorTorno> {
        let Some(lado) = self.comp else { return Ok(Efecto::default()) };
        let d = b - a;
        let largo = d.longitud();
        if largo <= NADA {
            return Ok(Efecto::default());
        }
        let u = d.escalar(Q64::UNO / largo);
        let adentro = self.herramienta.forma.adentro();
        let radio = self.herramienta.forma.radio();
        // G42: a la derecha de por donde va; G41, a la izquierda (z para la derecha, r arriba).
        let n = match lado {
            Lado::Derecha => Punto2::new(u.y, -u.x),
            Lado::Izquierda => Punto2::new(-u.y, u.x),
        };
        if u.x.abs() > NADA && ((!adentro && n.y < -NADA) || (adentro && n.y > NADA)) {
            return Err(ErrorTorno::Compensacion(linea));
        }
        let (a2, b2) = (a + n.escalar(radio), b + n.escalar(radio));
        let mut e = Efecto::default();
        match self.pendiente.take() {
            // El primero: del centro sin compensar al tramo corrido (el control entra en rampa).
            None => self.pendiente = Some((a + self.herramienta.forma.centro(), b2)),
            Some((p0, p1)) => {
                let cruz = self.direccion.cruz(&u);
                let sigue = self.direccion.punto(&u) > Q64::CERO;
                // Con G42 (la punta a la derecha), doblar a la izquierda deja la punta afuera.
                let afuera = match lado {
                    Lado::Derecha => cruz > NADA,
                    Lado::Izquierda => cruz < -NADA,
                } || (cruz.abs() <= NADA && !sigue);
                let w = p1 - p0;
                let v = b2 - a2;
                let den = w.cruz(&v);
                if afuera {
                    e = e.con(self.por_el_centro(p0, p1));
                    // La vuelta alrededor de la esquina, del final de uno al comienzo del otro.
                    if radio > NADA {
                        let a0 = (p1 - a).angulo();
                        let mut barrido = (a2 - a).angulo() - a0;
                        let antihorario = matches!(lado, Lado::Derecha);
                        if antihorario {
                            while barrido < Q64::CERO {
                                barrido += Q64::TAU;
                            }
                        } else {
                            while barrido > Q64::CERO {
                                barrido -= Q64::TAU;
                            }
                        }
                        let partes = (-(-(barrido.abs() / VUELTA)).piso()).max(1);
                        let mut q = p1;
                        for k in 1..=partes {
                            let s = a + hacia(a0 + barrido.mul_div(Q64::de_entero(k), Q64::de_entero(partes))).escalar(radio);
                            e = e.con(self.por_el_centro(q, s));
                            q = s;
                        }
                    }
                    self.pendiente = Some((a2, b2));
                } else if den.abs() > NADA && cruz.abs() > NADA {
                    // Esquina de adentro: los dos tramos corridos se cortan.
                    let t = (a2 - p0).cruz(&v) / den;
                    let s = (a2 - p0).cruz(&w) / den;
                    if t < -CASI {
                        // La esquina se come el tramo que espera: el control no puede.
                        return Err(ErrorTorno::Compensacion(linea));
                    }
                    if s > Q64::UNO + CASI {
                        // La esquina se come este tramo entero (las cuerdas de un arco, cortas):
                        // como el control, mira los que siguen para encontrar el cruce.
                        self.pendiente = Some((p0, p1));
                        return Ok(e);
                    }
                    let x = p0 + w.escalar(t);
                    e = e.con(self.por_el_centro(p0, x));
                    self.pendiente = Some((x, b2));
                } else {
                    e = e.con(self.por_el_centro(p0, p1));
                    self.pendiente = Some((a2, b2));
                }
            }
        }
        self.direccion = u;
        Ok(e)
    }

    /// Termina la compensación (G40): el último tramo del centro, entero.
    fn cerrar(&mut self) -> Efecto {
        self.comp = None;
        match self.pendiente.take() {
            Some((a, b)) => self.por_el_centro(a, b),
            None => Efecto::default(),
        }
    }

    /// Simula el programa con las herramientas de `puestos` (las que no están, como un punto).
    pub fn simular(&mut self, texto: &[u8], puestos: &[Puesto]) -> Result<ResumenTorno, ErrorTorno> {
        let mut res = ResumenTorno::default();
        // Arranca lejos: afuera de la barra y adelante.
        let lejos = self.afuera.iter().fold(Q64::CERO, |a, r| a.max(*r)) + Q64::de_entero(10);
        let (mut z, mut r) = (self.z_frente + Q64::de_entero(10), lejos);
        let mut modo = 0u8;
        let chocar = |res: &mut ResumenTorno, linea: u32| {
            res.choques += 1;
            res.primer_choque.get_or_insert(linea);
        };
        for l in Lineas::nuevo(texto) {
            let l = l.map_err(ErrorTorno::Lectura)?;
            let mut nueva_comp = None;
            let mut apagar = false;
            for g in l.codigos(b'G') {
                match g.piso() {
                    g @ 0..=3 => modo = g as u8,
                    32 => modo = 32,
                    40 => apagar = true,
                    41 => nueva_comp = Some(Lado::Izquierda),
                    42 => nueva_comp = Some(Lado::Derecha),
                    _ => {}
                }
            }
            let t = l.valor(b'T');
            if (apagar || t.is_some()) && self.comp.is_some() && self.cerrar().enterrada {
                chocar(&mut res, l.numero_linea);
            }
            if let Some(t) = t {
                let (lugar, corrector) = ((t.piso() / 100) as u32, (t.piso() % 100) as u32);
                let forma = puestos.iter().find(|p| p.lugar == lugar && p.corrector.is_none_or(|c| c == corrector)).map_or(Forma::Punta, |p| p.forma);
                self.cargar(forma);
            }
            if let Some(lado) = nueva_comp {
                if self.comp != Some(lado) && self.comp.is_some() && self.cerrar().enterrada {
                    chocar(&mut res, l.numero_linea);
                }
                self.comp = Some(lado);
            }
            let (nx, nz) = (l.valor(b'X'), l.valor(b'Z'));
            if nx.is_none() && nz.is_none() {
                continue;
            }
            let (zb, rb) = (nz.unwrap_or(z), nx.map_or(r, |x| x.mul(Q64::MEDIO)));
            let (a, b) = (Punto2::new(z, r), Punto2::new(zb, rb));
            match modo {
                32 => {
                    res.cortes += 1;
                    let e = self.barrer(a, b);
                    self.caer(e);
                    if e.enterrada {
                        chocar(&mut res, l.numero_linea);
                    }
                    let adentro = self.herramienta.forma.adentro();
                    let mut x = res.rosca.unwrap_or(Rosca { frente: z.max(zb), fondo: z.min(zb), radio: rb, pasadas: 0 });
                    x.frente = x.frente.max(z).max(zb);
                    x.fondo = x.fondo.min(z).min(zb);
                    x.radio = if adentro { x.radio.max(r).max(rb) } else { x.radio.min(r).min(rb) };
                    x.pasadas += 1;
                    res.rosca = Some(x);
                }
                0 | 1 if self.comp.is_some() => {
                    if modo == 0 {
                        res.rapidos += 1;
                    } else {
                        res.cortes += 1;
                    }
                    if self.compensar(a, b, l.numero_linea)?.enterrada {
                        chocar(&mut res, l.numero_linea);
                    }
                }
                0 => {
                    res.rapidos += 1;
                    let e = self.barrer(a, b);
                    self.caer(e);
                    if e.saco || e.enterrada {
                        chocar(&mut res, l.numero_linea);
                    }
                }
                1 => {
                    res.cortes += 1;
                    let e = self.barrer(a, b);
                    self.caer(e);
                    if e.enterrada {
                        chocar(&mut res, l.numero_linea);
                    }
                }
                _ => {
                    res.cortes += 1;
                    let (i, k) = (l.valor(b'I'), l.valor(b'K'));
                    if i.is_none() && k.is_none() {
                        return Err(ErrorTorno::Arco(l.numero_linea));
                    }
                    let (cz, cr) = (z + k.unwrap_or(Q64::CERO), r + i.unwrap_or(Q64::CERO));
                    let radio = ((z - cz) * (z - cz) + (r - cr) * (r - cr)).raiz();
                    if radio <= Q64::de_fraccion(1, 1_000_000) {
                        return Err(ErrorTorno::Arco(l.numero_linea));
                    }
                    // En (z, r): G3 antihorario, G2 horario.
                    let a0 = Q64::atan2(r - cr, z - cz);
                    let mut barrido = Q64::atan2(rb - cr, zb - cz) - a0;
                    if modo == 3 {
                        while barrido <= Q64::CERO {
                            barrido += Q64::TAU;
                        }
                    } else {
                        while barrido >= Q64::CERO {
                            barrido -= Q64::TAU;
                        }
                    }
                    let n = (-(-(radio.mul(barrido.abs()) / self.paso)).piso()).clamp(1, MAX_CUERDAS);
                    let mut pa = a;
                    let mut e = Efecto::default();
                    for j in 1..=n {
                        let qa = if j == n {
                            b
                        } else {
                            let (s, c) = (a0 + barrido.mul_div(Q64::de_entero(j), Q64::de_entero(n))).sin_cos();
                            Punto2::new(cz + radio * c, cr + radio * s)
                        };
                        if self.comp.is_some() {
                            e = e.con(self.compensar(pa, qa, l.numero_linea)?);
                        } else {
                            e = e.con(self.barrer(pa, qa));
                        }
                        pa = qa;
                    }
                    self.caer(e);
                    if e.enterrada {
                        chocar(&mut res, l.numero_linea);
                    }
                }
            }
            (z, r) = (zb, rb);
        }
        if self.comp.is_some() && self.cerrar().enterrada {
            chocar(&mut res, 0);
        }
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn mm(a: i64, b: i64) -> Q64 {
        Q64::de_fraccion(a, b)
    }

    fn cerca(a: Option<Q64>, b: Q64, tol: Q64) -> bool {
        a.is_some_and(|a| (a - b).abs() <= tol)
    }

    fn barra(buf: &mut std::vec::Vec<Q64>, radio: i64, frente: i64, fondo: i64) -> PiezaTorno<'_> {
        let paso = mm(1, 20);
        buf.resize(PiezaTorno::muestras(q(frente), q(fondo), paso), Q64::CERO);
        PiezaTorno::nueva(buf, q(radio), q(frente), q(fondo), paso).unwrap()
    }

    const CUCHILLA: Forma = Forma::Cuchilla { ancho: Q64::de_entero(3), radio: Q64::CERO, largo: Q64::de_entero(20), atras: false };

    #[test]
    fn la_barra_rebajada_y_el_choque() {
        let paso = mm(1, 10);
        let n = PiezaTorno::muestras(q(1), q(-30), paso);
        let mut buf = std::vec![Q64::CERO; n];
        assert!(PiezaTorno::nueva(&mut buf[..n - 1], q(10), q(1), q(-30), paso).is_err(), "sin memoria lo dice");
        let mut p = PiezaTorno::nueva(&mut buf, q(10), q(1), q(-30), paso).unwrap();
        assert_eq!(p.radios().count(), 311);
        let prog = b"G0 X22 Z2\nG0 X16\nG1 Z-20 F0.2\nG1 X22\nG0 Z2\nG0 X0\nG1 Z0\nG3 X10 Z-5 I0 K-5\n";
        let res = p.simular(prog, &[]).unwrap();
        assert_eq!((res.choques, res.cortes, res.rapidos), (0, 4, 4));
        assert_eq!(p.radio_en(q(-10)), Some(q(8)));
        assert_eq!(p.radio_en(q(-25)), Some(q(10)));
        assert_eq!(p.radio_en(Q64::MEDIO), Some(q(0)), "adelante de la cara no queda nada");
        // El arco: centro en (-5, 0), radio 5: a z = -1, r = 3.
        assert!(cerca(p.radio_en(q(-1)), q(3), mm(2, 100)));
        // Un rápido que entra en el material.
        let res = p.simular(b"G0 X30\nG0 Z-25\nG0 X10\n", &[]).unwrap();
        assert_eq!((res.choques, res.primer_choque), (1, Some(3)));
    }

    #[test]
    fn la_cuchilla_con_ancho() {
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -40);
        let puestos = [Puesto { lugar: 2, corrector: None, forma: CUCHILLA }];
        p.simular(b"T0202\nG0 X22 Z-10\nG1 X12 F0.1\nG0 X22\n", &puestos).unwrap();
        assert_eq!(p.radio_en(q(-10)), Some(q(6)));
        assert_eq!(p.radio_en(q(-13)), Some(q(6)));
        assert_eq!(p.radio_en(mm(-133, 10)), Some(q(10)), "pasado el ancho, entero");
        assert_eq!(p.radio_en(mm(-97, 10)), Some(q(10)));
        // Tronzar: lo de adelante se cae, lo de atrás sigue en el plato.
        p.simular(b"G0 X22 Z-30\nG1 X0 F0.1\nG0 X22\n", &puestos).unwrap();
        assert_eq!(p.radio_en(q(-20)), Some(q(0)));
        assert_eq!(p.radio_en(q(-35)), Some(q(10)));
        // Con la esquina de atrás como punta teórica, ocupa hacia el frente.
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -40);
        let atras = Forma::Cuchilla { ancho: q(3), radio: Q64::CERO, largo: q(20), atras: true };
        p.simular(b"T0282\nG0 X22 Z-10\nG1 X12 F0.1\nG0 X22\n", &[Puesto { lugar: 2, corrector: Some(82), forma: atras }, Puesto { lugar: 2, corrector: None, forma: CUCHILLA }]).unwrap();
        assert_eq!(p.radio_en(q(-8)), Some(q(6)));
        assert_eq!(p.radio_en(q(-11)), Some(q(10)));
    }

    /// La plaquita «D» (55°, posición 93°): el filo de atrás sube a 32° hacia el frente. Al bajar
    /// en picada hacia el plato, el filo de atrás se come la pieza que una punta dejaría.
    #[test]
    fn el_filo_de_atras_de_la_plaquita() {
        let d = Forma::Plaquita { radio: Q64::CERO, angulo: q(55), posicion: q(93), largo: q(10) };
        let prog = b"T0101\nG0 X22 Z1\nG0 X16\nG1 Z-10 F0.2\nG1 X8 Z-12\nG0 X30\n";
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        p.simular(prog, &[]).unwrap();
        assert!(cerca(p.radio_en(q(-10)), q(8), mm(1, 1_000_000)), "con una punta, en -10 queda el radio 8");
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        p.simular(prog, &[Puesto { lugar: 1, corrector: None, forma: d }]).unwrap();
        // En el fondo (z -12, r 4) el filo de atrás pasa por z -10 a 4 + 2·tan 32°.
        let alto = q(4) + q(2).mul(grados(q(32)).sin() / grados(q(32)).cos());
        assert!(cerca(p.radio_en(q(-10)), alto, mm(1, 100)), "{:?} {alto:?}", p.radio_en(q(-10)));
        // El filo de adelante (a 87°) deja la pared del plato casi derecha.
        assert!(cerca(p.radio_en(mm(-121, 10)), q(10), mm(1, 100)), "{:?}", p.radio_en(mm(-121, 10)));
    }

    /// Con G42 la punta redonda va tocando el camino: el escalón queda con el radio de la punta
    /// en la esquina de adentro y vivo en la de afuera.
    #[test]
    fn la_compensacion_del_radio_de_la_punta() {
        let c = Forma::Plaquita { radio: mm(8, 10), angulo: q(80), posicion: q(95), largo: q(12) };
        let prog = b"T0101\nG0 X24 Z2\nG42 G1 X12 Z1 F0.2\nG1 Z-10\nG1 X18\nG1 Z-20\nG1 X24\nG40\nG0 X30\n";
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        let res = p.simular(prog, &[Puesto { lugar: 1, corrector: None, forma: c }]).unwrap();
        assert_eq!(res.choques, 0);
        let t = mm(1, 1000);
        assert!(cerca(p.radio_en(q(-5)), q(6), t), "{:?}", p.radio_en(q(-5)));
        assert!(cerca(p.radio_en(q(-15)), q(9), t), "{:?}", p.radio_en(q(-15)));
        assert!(cerca(p.radio_en(mm(-1005, 100)), q(9), t), "la esquina de afuera, viva: {:?}", p.radio_en(mm(-1005, 100)));
        // La de adentro: el centro en (-9,2; 6,8) con radio 0,8; a z -9,5, 6,8 − √(0,64 − 0,09).
        let r = mm(68, 10) - mm(55, 100).raiz();
        assert!(cerca(p.radio_en(mm(-95, 10)), r, mm(1, 100)), "{:?} {r:?}", p.radio_en(mm(-95, 10)));
        assert_eq!(p.radio_en(q(-25)), Some(q(10)), "detrás de la salida, la barra entera");
        // La compensación del lado del material no se simula: lo dice.
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        let malo = b"T0101\nG0 X24 Z2\nG41 G1 X12 Z1 F0.2\nG1 Z-10\nG40\n";
        assert_eq!(p.simular(malo, &[Puesto { lugar: 1, corrector: None, forma: c }]), Err(ErrorTorno::Compensacion(3)));
    }

    /// La pieza resumida en anillos: un cilindro es uno solo; un cono también; un escalón
    /// queda como un anillo de una muestra de largo (la cara); donde no hay material no hay.
    #[test]
    fn la_pieza_en_anillos() {
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        let prog = b"T0101\nG0 X12 Z1\nG1 X0 Z1 F0.2\nG0 X12\nG0 X10 Z1\nG1 X10 Z0\nG1 X16 Z-6\nG1 Z-15\nG0 X30\n";
        p.simular(prog, &[]).unwrap();
        let mut out = [Anillo::default(); 8];
        let n = p.anillos(Q64::CERO, q(-20), mm(1, 100), &mut out);
        let t = mm(1, 100);
        assert_eq!(n, 4, "el cono, el cilindro de 8, la cara del escalón y la barra entera: {:?}", &out[..n]);
        assert!((out[0].z0 - Q64::CERO).abs() <= t && (out[0].afuera[0] - q(5)).abs() <= t && (out[0].afuera[1] - q(8)).abs() <= mm(6, 100), "{:?}", out[0]);
        assert!((out[1].afuera[0] - q(8)).abs() <= t && (out[1].afuera[1] - q(8)).abs() <= t && out[1].z1 <= mm(-1495, 100), "{:?}", out[1]);
        assert_eq!((out[2].afuera, out[2].z0 - out[2].z1), ([q(8), q(10)], mm(1, 20)), "la cara");
        assert!(out[3].afuera == [q(10), q(10)] && out[3].z1 <= mm(-199, 10), "hasta la última muestra antes de -20: {:?}", out[3]);
        assert!(out.iter().take(n).all(|a| a.hueco == [Q64::CERO; 2]));
        // Si no entran, los primeros.
        assert_eq!(p.anillos(Q64::CERO, q(-20), mm(1, 100), &mut out[..1]), 1);
    }

    /// La mecha hace el agujero y la barra de interiores lo agranda; la barra metida en la
    /// pared es un choque.
    #[test]
    fn el_agujero_y_la_barra_de_interiores() {
        let puestos = [
            Puesto { lugar: 1, corrector: None, forma: Forma::Mecha { diametro: q(10), angulo: q(118), largo: q(50) } },
            Puesto { lugar: 2, corrector: None, forma: Forma::Interior { radio: mm(4, 10), angulo: q(55), posicion: q(93), barra: q(8), largo: q(40) } },
        ];
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 15, 0, -50);
        let res = p.simular(b"T0101\nG0 X0 Z5\nG1 Z-30 F0.1\nG0 Z5\nT0202\nG0 X12 Z2\nG1 Z-20 F0.1\nG1 X10\nG0 Z2\n", &puestos).unwrap();
        assert_eq!(res.choques, 0, "{res:?}");
        assert!(cerca(p.hueco_en(q(-25)), q(5), mm(1, 1000)), "{:?}", p.hueco_en(q(-25)));
        assert!(cerca(p.hueco_en(q(-10)), q(6), mm(1, 1000)), "{:?}", p.hueco_en(q(-10)));
        assert_eq!(p.radio_en(q(-10)), Some(q(15)), "afuera, entera");
        // La punta de la mecha: a 1 mm de la punta, el radio es tan 59°.
        let r = grados(q(59)).sin() / grados(q(59)).cos();
        assert!(cerca(p.hueco_en(q(-29)), r, mm(1, 100)), "{:?}", p.hueco_en(q(-29)));
        assert_eq!(p.hueco_en(q(-35)), Some(q(0)));
        // Un rápido con la barra contra la pared.
        let res = p.simular(b"G0 Z-10\nG0 X20\n", &puestos).unwrap();
        assert_eq!((res.choques, res.primer_choque), (1, Some(2)));
    }

    #[test]
    fn la_rosca_se_anota() {
        let puestos = [Puesto { lugar: 3, corrector: None, forma: Forma::Roscar { angulo: q(60), largo: q(5) } }];
        let mut buf = std::vec::Vec::new();
        let mut p = barra(&mut buf, 10, 0, -30);
        let res = p.simular(b"T0303\nG97 S500 M3\nG0 X22 Z3\nG0 X19\nG32 Z-20 F1.5\nG0 X22\nG0 Z3\nG0 X18.2\nG32 Z-20\nG0 X22\n", &puestos).unwrap();
        assert_eq!(res.choques, 0);
        assert_eq!(res.rosca, Some(Rosca { frente: q(3), fondo: q(-20), radio: mm(91, 10), pasadas: 2 }));
        assert_eq!(p.radio_en(q(-10)), Some(mm(91, 10)), "girando, la rosca deja el fondo del filete");
        assert_eq!(p.radio_en(q(-25)), Some(q(10)));
    }
}
