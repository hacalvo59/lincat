//! Intérprete de G-code → movimientos (Q64.64, sin alloc, en streaming).
//!
//! `Interprete` es una máquina de estados: recibe una `LineaGcode` y devuelve
//! su primer `Movimiento` (registro fijo); un ciclo fijo da varios, y los que
//! siguen salen de `siguiente()`. No guarda el programa: sirve para archivos de
//! cualquier tamaño. Cada movimiento recuerda la línea del texto que lo generó
//! (para resaltarla al simular).
//!
//! Soporta G0/G1/G2/G3 (arcos por R o por IJK, círculos completos y hélices),
//! planos G17/G18/G19, G90/G91, G90.1/G91.1, G20/G21, ejes A/B/C/U/V/W y los
//! G53 (un movimiento en coordenadas de máquina, sin el origen de la pieza, solo en su bloque:
//! para ir al cero de máquina a cambiar la herramienta), los
//! ciclos fijos de perforado G73, G81–G86 con G98/G99 y G80 (R
//! plano de retorno, Z fondo, Q picoteo). Lo que todavía no implementa
//! (compensación de radio, G87–G89, tiempo inverso) da un error claro en vez de
//! ignorarse.

use crate::gcode::{Ejes, ErrorGcode, LineaGcode, Lineas, TipoErrorGcode};
use core::fmt;
use motor::q64::{Ancho, Caja3, Punto3, Vector3, Q64};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoMovimiento {
    Rapido,
    Lineal,
    ArcoHorario,
    ArcoAntihorario,
    Sonda,
}

/// Plano de los arcos: (eje 1, eje 2, eje normal), índices 0=X 1=Y 2=Z. La
/// normal es eje1 × eje2: G2/G3 son horario/antihorario mirando desde ella.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plano {
    /// G17
    XY,
    /// G18
    ZX,
    /// G19
    YZ,
}

impl Plano {
    pub const fn ejes(self) -> (usize, usize, usize) {
        match self {
            Plano::XY => (0, 1, 2),
            Plano::ZX => (2, 0, 1),
            Plano::YZ => (1, 2, 0),
        }
    }
}

/// Arco (o hélice si `axial` ≠ 0) en un plano principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arco {
    /// Centro, a la altura (cota normal al plano) del punto inicial.
    pub centro: Punto3,
    pub radio: Q64,
    pub plano: Plano,
    /// Ángulo inicial en el plano (radianes, desde el eje 1 hacia el eje 2).
    pub angulo_inicio: Q64,
    /// Barrido con signo: positivo = antihorario (G3), negativo = horario (G2).
    pub barrido: Q64,
    /// Avance a lo largo de la normal (hélice).
    pub axial: Q64,
}

impl Arco {
    /// Punto en el ángulo `ang`, con la cota axial `ax` sobre la del centro.
    fn punto_en(&self, ang: Q64, ax: Q64) -> Punto3 {
        let (a, b, c) = self.plano.ejes();
        let (s, co) = ang.sin_cos();
        let p = self.centro;
        p.con(a, p.comp(a) + self.radio * co).con(b, p.comp(b) + self.radio * s).con(c, p.comp(c) + ax)
    }

    /// Punto en `t` ∈ [0, 1].
    pub fn evaluar(&self, t: Q64) -> Punto3 {
        self.punto_en(self.angulo_inicio + self.barrido * t, self.axial * t)
    }

    pub fn inicio(&self) -> Punto3 {
        self.punto_en(self.angulo_inicio, Q64::CERO)
    }

    pub fn fin(&self) -> Punto3 {
        self.punto_en(self.angulo_inicio + self.barrido, self.axial)
    }

    pub fn es_helice(&self) -> bool {
        self.axial != Q64::CERO
    }

    /// Longitud (de hélice si hay avance axial), con raíz exacta en Q64.
    pub fn longitud(&self) -> Q64 {
        let planar = self.radio * self.barrido.abs();
        // La raíz de la suma de los cuadrados, exacta en 256 bits y un redondeo.
        Q64::raiz_ancho(Ancho::mul(planar.0, planar.0).sumar(Ancho::mul(self.axial.0, self.axial.0)))
    }

    /// Caja envolvente exacta: extremos más los cuadrantes que cruza el barrido.
    pub fn caja(&self) -> Caja3 {
        let mut caja = Caja3::VACIA.incluir(self.inicio()).incluir(self.fin());
        let (lo, hi) = if self.barrido >= Q64::CERO {
            (self.angulo_inicio, self.angulo_inicio + self.barrido)
        } else {
            (self.angulo_inicio + self.barrido, self.angulo_inicio)
        };
        // Múltiplos de π/2 dentro de [lo, hi].
        let mut k = (lo / Q64::PI_2).piso();
        loop {
            let ang = Q64::PI_2 * Q64::de_entero(k);
            if ang > hi {
                break;
            }
            if ang >= lo && self.barrido != Q64::CERO {
                let t = (ang - self.angulo_inicio) / self.barrido;
                caja = caja.incluir(self.punto_en(ang, self.axial * t));
            }
            k += 1;
        }
        caja
    }
}

/// Recorrido geométrico de un movimiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tramo {
    Linea { inicio: Punto3, fin: Punto3 },
    Arco(Arco),
}

impl Tramo {
    pub fn evaluar(&self, t: Q64) -> Punto3 {
        match self {
            Tramo::Linea { inicio, fin } => inicio.lerp(fin, t),
            Tramo::Arco(a) => a.evaluar(t),
        }
    }

    pub fn inicio(&self) -> Punto3 {
        match self {
            Tramo::Linea { inicio, .. } => *inicio,
            Tramo::Arco(a) => a.inicio(),
        }
    }

    pub fn fin(&self) -> Punto3 {
        match self {
            Tramo::Linea { fin, .. } => *fin,
            Tramo::Arco(a) => a.fin(),
        }
    }

    pub fn longitud(&self) -> Q64 {
        match self {
            Tramo::Linea { inicio, fin } => inicio.distancia(fin),
            Tramo::Arco(a) => a.longitud(),
        }
    }

    pub fn caja(&self) -> Caja3 {
        match self {
            Tramo::Linea { inicio, fin } => Caja3::VACIA.incluir(*inicio).incluir(*fin),
            Tramo::Arco(a) => a.caja(),
        }
    }
}

/// Ciclo fijo de perforado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CicloFijo {
    /// Picoteo con rompevirutas: sube un poco entre picotazos.
    G73,
    /// Taladrado: baja al avance y sale en rápido.
    G81,
    /// Como G81 con espera en el fondo (P).
    G82,
    /// Picoteo profundo: sale hasta R entre picotazos.
    G83,
    /// Roscado con macho: baja y sale al avance (el husillo invierte en el fondo).
    G84,
    /// Mandrinado: baja y sale al avance.
    G85,
    /// Mandrinado: baja al avance, para el husillo y sale en rápido.
    G86,
}

/// Lo que sube la herramienta en G73 y lo que se arrima al fondo ya hecho en G83
/// antes de seguir al avance (mm; el parámetro de máquina habitual).
pub const DESPEJE_CICLO: Q64 = Q64::MEDIO;

/// Fases de un ciclo en curso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fase {
    Xy,
    BajarR,
    Cuerpo,
    SubirR,
    Arrimar,
    Salida,
    Retorno,
}

/// Un ciclo que todavía tiene movimientos por dar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EnCurso {
    ciclo: CicloFijo,
    x: Q64,
    y: Q64,
    r: Q64,
    z: Q64,
    q: Q64,
    /// Lo más hondo que llegó.
    hecho: Q64,
    /// Altura de retorno (G98: nivel inicial; G99: R).
    retorno: Q64,
    fase: Fase,
    linea: u32,
}

/// Principio de un tramo.
fn mo_inicio(t: &Tramo) -> Punto3 {
    t.inicio()
}

/// Registros D (radios de compensación) que tiene la tabla del intérprete.
pub const MAX_REGISTROS_D: usize = 128;

/// Un movimiento programado que espera el siguiente para saber cómo se une
/// (la compensación de radio mira un bloque adelante, como el control).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pendiente {
    mov: Movimiento,
    /// Es el bloque que arranca la compensación (G41/G42).
    arranque: bool,
    /// Principio ya corrido (y recortado por la esquina anterior).
    inicio: Option<Punto3>,
}

/// Movimientos ya calculados que esperan salir (`siguiente()`).
const MAX_COLA: usize = 4;

/// Ejes auxiliares que se registran en cada movimiento.
pub const EJES_AUX: [u8; 6] = [b'A', b'B', b'C', b'U', b'V', b'W'];

/// Un movimiento interpretado. Registro de tamaño fijo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Movimiento {
    /// Línea del texto G-code que lo generó (1 = primera).
    pub linea: u32,
    pub tipo: TipoMovimiento,
    pub tramo: Tramo,
    pub longitud: Q64,
    /// Avance programado (mm/min); `None` en rápidos o si nunca hubo F.
    pub avance: Option<Q64>,
    /// Posición de los ejes auxiliares (índices de `EJES_AUX`), si se programaron.
    pub ejes_aux: [Option<Q64>; 6],
}

impl Movimiento {
    /// Uno vacío (para llenar colas fijas).
    pub const VACIO: Movimiento = Movimiento { linea: 0, tipo: TipoMovimiento::Rapido, tramo: Tramo::Linea { inicio: Punto3::ORIGEN, fin: Punto3::ORIGEN }, longitud: Q64::CERO, avance: None, ejes_aux: [None; 6] };
}

/// Qué salió mal al interpretar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoErrorTrayectoria {
    Lectura(TipoErrorGcode),
    CodigoG(Q64),
    CompensacionRadio(Q64),
    CicloFijo(Q64),
    TiempoInverso,
    AvanceInvalido(Q64),
    SinModo,
    SinCentro,
    RCirculoCompleto,
    RMenorQueCuerda,
    RadioCero,
    RadiosDistintos { inicio: Q64, fin: Q64 },
    /// Ciclo fijo sin R o sin Z.
    CicloSinAlturas,
    /// Ciclo fijo con el fondo Z por encima del plano R.
    CicloFondoArriba,
    /// G41/G42 fuera del plano XY (G17).
    CompensacionFueraDeXY,
    /// La compensación arranca o se anula en un arco (tiene que ser en una recta).
    CompensacionEnArco,
    /// La fresa no entra: un arco más chico que el radio o dos tramos que no se cruzan.
    CompensacionNoEntra,
    /// Un ciclo fijo con la compensación de radio activa.
    CicloConCompensacion,
    /// Número D fuera de la tabla de radios.
    RegistroD(Q64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorTrayectoria {
    pub linea: u32,
    pub tipo: TipoErrorTrayectoria,
}

impl From<ErrorGcode> for ErrorTrayectoria {
    fn from(e: ErrorGcode) -> Self {
        Self { linea: e.linea, tipo: TipoErrorTrayectoria::Lectura(e.tipo) }
    }
}

impl fmt::Display for ErrorTrayectoria {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TipoErrorTrayectoria::*;
        let mut b = [0u8; 48];
        let mut b2 = [0u8; 48];
        if let Lectura(t) = self.tipo {
            return write!(f, "{}", ErrorGcode { linea: self.linea, tipo: t });
        }
        write!(f, "línea {}: ", self.linea)?;
        match self.tipo {
            Lectura(_) => Ok(()),
            CodigoG(g) => write!(f, "código G{} no soportado", g.escribir_corto(4, &mut b)),
            CompensacionRadio(g) => write!(f, "G{} (compensación de radio) no soportado todavía", g.escribir_corto(4, &mut b)),
            CicloFijo(g) => write!(f, "G{} (ciclo fijo) no soportado todavía", g.escribir_corto(4, &mut b)),
            TiempoInverso => write!(f, "G93 (avance en tiempo inverso) no soportado todavía"),
            AvanceInvalido(v) => write!(f, "avance F{} inválido", v.escribir_corto(4, &mut b)),
            SinModo => write!(f, "cotas sin modo de movimiento (falta G0/G1/G2/G3)"),
            SinCentro => write!(f, "arco sin centro (faltan I/J/K o R)"),
            RCirculoCompleto => write!(f, "un arco por R no puede ser un círculo completo (usá I/J/K)"),
            RMenorQueCuerda => write!(f, "el radio R es menor que media cuerda"),
            RadioCero => write!(f, "arco de radio cero"),
            CicloSinAlturas => write!(f, "ciclo fijo sin R o sin Z"),
            CicloFondoArriba => write!(f, "ciclo fijo con el fondo Z por encima del plano R"),
            CompensacionFueraDeXY => write!(f, "compensación de radio fuera del plano XY (G17)"),
            CompensacionEnArco => write!(f, "la compensación de radio arranca o se anula en un arco: tiene que ser en una recta"),
            CompensacionNoEntra => write!(f, "con la compensación de radio la fresa no entra (arco más chico que el radio o tramos que no se cruzan)"),
            CicloConCompensacion => write!(f, "ciclo fijo con la compensación de radio activa (G40 antes del ciclo)"),
            RegistroD(d) => write!(f, "registro D{} fuera de la tabla de radios (0 a {})", d.escribir_corto(0, &mut b), MAX_REGISTROS_D - 1),
            RadiosDistintos { inicio, fin } => write!(
                f,
                "el radio al inicio ({}) y al final ({}) del arco no coinciden",
                inicio.escribir(4, &mut b),
                fin.escribir(4, &mut b2)
            ),
        }
    }
}

/// Tolerancia mínima entre radio inicial y final de un arco IJK (los programas
/// reales vienen redondeados a 3 decimales): 0,002 mm.
const TOLERANCIA_RADIO_MIN: Q64 = Q64::de_fraccion(2, 1000);

/// Estado modal del intérprete.
#[derive(Debug, Clone, Copy)]
pub struct Interprete {
    origen: Punto3,
    pos: Punto3,
    aux: [Option<Q64>; 6],
    movimiento: Option<TipoMovimiento>,
    plano: Plano,
    absoluto: bool,
    /// Centro IJK absoluto (G90.1) o relativo al inicio (G91.1, por defecto).
    ijk_absoluto: bool,
    /// Cotas en pulgadas (G20) en vez de mm (G21).
    pulgadas: bool,
    avance: Option<Q64>,
    tol_radio: Q64,
    /// Ciclo fijo activo (modal hasta G80 o un G0–G3).
    ciclo: Option<CicloFijo>,
    /// Parámetros modales del ciclo (Z absolutas en mm).
    ciclo_r: Option<Q64>,
    ciclo_z: Option<Q64>,
    ciclo_q: Q64,
    /// Nivel inicial (la Z al entrar en el ciclo) y G98 (true) / G99.
    nivel_inicial: Q64,
    retorno_inicial: bool,
    en_curso: Option<EnCurso>,
    /// Compensación de radio activa: lado (+1 G41 izquierda, −1 G42 derecha) y radio.
    comp: Option<(i8, Q64)>,
    /// Radio de cada registro D (lo que tendría la tabla del control).
    radios: [Q64; MAX_REGISTROS_D],
    pendiente: Option<Pendiente>,
    /// G40 sin movimiento: la anulación se hace con el próximo movimiento.
    anular: bool,
    cola: [Movimiento; MAX_COLA],
    /// La vuelta de ejes con que se lee el programa (ver [`Interprete::con_ejes`]).
    ejes: Option<Ejes>,
    /// Programa de torno (ver [`Interprete::con_torno`]): X en diámetro, avance por vuelta
    /// (G95) y las vueltas del plato: velocidad de corte constante (G96, m/min) con su tope
    /// (G50), o fijas (G97).
    torno: bool,
    /// En el torno, G32 (rosca): una recta con el avance por vuelta siempre (F es el paso).
    roscando: bool,
    por_vuelta: bool,
    vc: Option<Q64>,
    rpm: Option<Q64>,
    tope: Option<Q64>,
    n_cola: usize,
    /// Dónde está de verdad el centro de la herramienta (con la compensación, no es la cota programada).
    herr: Punto3,
}

impl Interprete {
    /// `origen`: decalaje de pieza sumado a las cotas absolutas.
    /// `tolerancia`: diferencia admitida entre radios de un arco (mín. 0,002).
    pub fn nuevo(origen: Punto3, tolerancia: Q64) -> Self {
        Self {
            origen,
            pos: Punto3::ORIGEN,
            aux: [None; 6],
            movimiento: None,
            plano: Plano::XY,
            absoluto: true,
            ijk_absoluto: false,
            pulgadas: false,
            avance: None,
            tol_radio: tolerancia.max(TOLERANCIA_RADIO_MIN),
            ciclo: None,
            ciclo_r: None,
            ciclo_z: None,
            ciclo_q: Q64::CERO,
            nivel_inicial: Q64::CERO,
            retorno_inicial: true,
            en_curso: None,
            comp: None,
            radios: [Q64::CERO; MAX_REGISTROS_D],
            pendiente: None,
            anular: false,
            cola: [Movimiento::VACIO; MAX_COLA],
            n_cola: 0,
            herr: Punto3::ORIGEN,
            ejes: None,
            torno: false,
            roscando: false,
            por_vuelta: false,
            vc: None,
            rpm: None,
            tope: None,
        }
    }

    /// Lee un programa de torno: la X es el diámetro (la trayectoria sale en el radio, en el
    /// plano ZX), el avance puede ser por vuelta (G95) y las vueltas del plato salen de G96 (la
    /// velocidad de corte, con el tope de G50) o de G97. El avance por vuelta se pasa a mm/min
    /// con las vueltas al empezar cada movimiento.
    pub fn con_torno(mut self, torno: bool) -> Self {
        self.torno = torno;
        self
    }

    /// El avance de un movimiento que arranca a `radio` del eje (mm/min).
    fn avance_en(&self, radio: Q64) -> Option<Q64> {
        let f = self.avance?;
        if !(self.torno && (self.por_vuelta || self.roscando)) {
            return Some(f);
        }
        let rpm = match self.vc {
            Some(vc) => {
                let vuelta = Q64::TAU.mul(radio.abs());
                let rpm = vc.mul(Q64::de_entero(1000)).dividir(vuelta);
                match (rpm, self.tope) {
                    (Some(r), Some(t)) => Some(r.min(t)),
                    (Some(r), None) => Some(r),
                    (None, t) => t,
                }
            }
            None => self.rpm,
        };
        Some(rpm.map_or(f, |r| f.mul(r)))
    }

    /// Lee el programa en otros ejes: uno escrito de costado (un canto con cabezal o con una
    /// mecha horizontal) sale como si la cara estuviera arriba (ver [`Ejes`]). `None`: tal cual.
    pub fn con_ejes(mut self, ejes: Option<Ejes>) -> Self {
        self.ejes = ejes;
        self
    }

    /// Con toda la tabla de radios (D0, D1, …).
    pub fn con_radios(mut self, radios: &[Q64]) -> Self {
        for (d, &r) in radios.iter().enumerate().take(MAX_REGISTROS_D) {
            self.radios[d] = r;
        }
        self
    }

    /// Radio del registro D `d` (lo que el operario cargó en la tabla del control).
    /// De fábrica, 0: G41/G42 no corren nada (compensación por desgaste sin desgaste).
    pub fn fijar_radio(&mut self, d: usize, radio: Q64) {
        if d < MAX_REGISTROS_D {
            self.radios[d] = radio;
        }
    }

    /// Valor del programa → mm. Pulgadas: v·254/10 en un solo redondeo (exacto
    /// cuando el resultado es representable, p. ej. 10" = 254 mm).
    fn a_mm(&self, v: Q64) -> Q64 {
        if self.pulgadas { v.mul_div(Q64::de_entero(254), Q64::de_entero(10)) } else { v }
    }

    /// Posición actual de la herramienta.
    pub const fn posicion(&self) -> Punto3 {
        self.pos
    }

    /// Procesa una línea. Devuelve el movimiento que produce, si produce uno.
    pub fn procesar(&mut self, linea: &LineaGcode) -> Result<Option<Movimiento>, ErrorTrayectoria> {
        let traducida;
        let linea = match self.ejes {
            Some(e) => {
                let g = |v: i64| linea.codigos(b'G').any(|c| c == Q64::de_entero(v));
                let absoluto = if g(90) { true } else if g(91) { false } else { self.absoluto };
                // La R es del ciclo fijo si la línea lo arranca, o si sigue uno sin cortarlo.
                let arranca = [73, 74, 76, 81, 82, 83, 84, 85, 86, 87, 88, 89].into_iter().any(g);
                let corta = [0, 1, 2, 3, 80].into_iter().any(g);
                traducida = linea.en_ejes(&e, absoluto, arranca || (self.ciclo.is_some() && !corta));
                &traducida
            }
            None => linea,
        };
        let n = linea.numero_linea;
        let error = |tipo| ErrorTrayectoria { linea: n, tipo };
        use TipoErrorTrayectoria as E;

        // Lo que quedaba de un ciclo anterior se descarta (quien llama debe vaciar
        // `siguiente()` antes de pasar otra línea).
        self.en_curso = None;
        self.n_cola = 0;
        let mut ciclo_en_linea = false;
        let mut arranca = false;
        // G53: este bloque va en coordenadas de máquina (sin el origen de la pieza).
        let mut maquina = false;
        // 0. Torno: las vueltas del plato (G50 tope, G96 velocidad de corte, G97 vueltas fijas)
        // y el avance por vuelta (G95) o por minuto (G94).
        if self.torno {
            let g = |v: i64| linea.codigos(b'G').any(|c| c == Q64::de_entero(v));
            let s = linea.valor(b'S');
            if g(50) {
                self.tope = s.or(self.tope);
            } else if g(96) {
                self.vc = s.or(self.vc);
            } else if g(97) {
                self.vc = None;
                self.rpm = s.or(self.rpm);
            } else if let Some(s) = s {
                if self.vc.is_some() {
                    self.vc = Some(s);
                } else {
                    self.rpm = Some(s);
                }
            }
            if g(95) {
                self.por_vuelta = true;
            }
            if g(94) {
                self.por_vuelta = false;
            }
        }
        // 1. Códigos G modales (pueden venir varios en un bloque).
        for g in linea.codigos(b'G') {
            let decimas = (g * Q64::de_entero(10)).redondear();
            let ciclo = match decimas {
                730 => Some(CicloFijo::G73),
                810 => Some(CicloFijo::G81),
                820 => Some(CicloFijo::G82),
                830 => Some(CicloFijo::G83),
                840 => Some(CicloFijo::G84),
                850 => Some(CicloFijo::G85),
                860 => Some(CicloFijo::G86),
                _ => None,
            };
            if let Some(c) = ciclo {
                if self.ciclo.is_none() {
                    self.nivel_inicial = self.pos.z;
                }
                self.ciclo = Some(c);
                ciclo_en_linea = true;
                continue;
            }
            match decimas {
                0 | 10 | 20 | 30 => {
                    self.ciclo = None;
                    self.roscando = false;
                }
                320 if self.torno => {
                    self.ciclo = None;
                    self.roscando = true;
                }
                800 => self.ciclo = None,
                400 => {
                    if self.comp.is_some() {
                        self.anular = true;
                    }
                }
                // En el torno, G41/G42 es el radio de la punta: lo corre el control y el
                // programa lleva el perfil (se lee tal cual).
                410 | 420 if self.torno => {}
                410 | 420 => {
                    if self.plano != Plano::XY {
                        return Err(error(E::CompensacionFueraDeXY));
                    }
                    let d = linea.valor(b'D').unwrap_or(Q64::CERO);
                    let k = d.redondear();
                    if !(0..MAX_REGISTROS_D as i64).contains(&k) {
                        return Err(error(E::RegistroD(d)));
                    }
                    let lado = if decimas == 410 { 1 } else { -1 };
                    if self.comp.is_none() {
                        arranca = true;
                    }
                    self.comp = Some((lado, self.radios[k as usize]));
                    self.anular = false;
                }
                980 => self.retorno_inicial = true,
                990 => self.retorno_inicial = false,
                _ => {}
            }
            match decimas {
                0 => self.movimiento = Some(TipoMovimiento::Rapido),
                10 => self.movimiento = Some(TipoMovimiento::Lineal),
                20 => self.movimiento = Some(TipoMovimiento::ArcoHorario),
                30 => self.movimiento = Some(TipoMovimiento::ArcoAntihorario),
                // La rosca del torno: una recta sincronizada con el plato.
                320 if self.torno => self.movimiento = Some(TipoMovimiento::Lineal),
                170 => self.plano = Plano::XY,
                180 => self.plano = Plano::ZX,
                190 => self.plano = Plano::YZ,
                200 => self.pulgadas = true,
                210 => self.pulgadas = false,
                900 => self.absoluto = true,
                910 => self.absoluto = false,
                901 => self.ijk_absoluto = true,
                911 => self.ijk_absoluto = false,
                // Sin efecto sobre la trayectoria: pausa, cancelar compensación,
                // largo de herramienta, decalajes, cancelar ciclo, modos de avance/trayecto.
                530 => maquina = true,
                40 | 400 | 410 | 420 | 430 | 490 | 540 | 550 | 560 | 570 | 580 | 590 | 610 | 640 | 800 | 940 | 980 | 990 => {}
                // Del torno (ya leídos arriba).
                500 | 950 | 960 | 970 if self.torno => {}
                870..=890 => return Err(error(E::CicloFijo(g))),
                930 => return Err(error(E::TiempoInverso)),
                _ => return Err(error(E::CodigoG(g))),
            }
        }

        // 2. Avance modal.
        if let Some(f) = linea.valor(b'F') {
            if f <= Q64::CERO {
                return Err(error(E::AvanceInvalido(f)));
            }
            self.avance = Some(self.a_mm(f));
        }

        // 3. Ciclo fijo: parámetros modales y, si hay posición, un agujero.
        if self.ciclo.is_some() {
            if self.comp.is_some() || self.pendiente.is_some() {
                return Err(error(E::CicloConCompensacion));
            }
            return self.ciclo_en(linea, ciclo_en_linea).map_err(error);
        }

        // 4. Movimiento, si el bloque trae cotas.
        if !linea.tiene_coordenadas() {
            return Ok(None);
        }
        let Some(tipo) = self.movimiento else {
            return Err(error(E::SinModo));
        };
        let inicio = self.pos;
        let mut fin = self.pos;
        for (i, letra) in [b'X', b'Y', b'Z'].into_iter().enumerate() {
            if let Some(v) = linea.valor(letra) {
                // En el torno la X es el diámetro.
                let v = if self.torno && letra == b'X' { self.a_mm(v).mul(Q64::MEDIO) } else { self.a_mm(v) };
                let nuevo = if maquina { v } else if self.absoluto { v + self.origen.comp(i) } else { fin.comp(i) + v };
                fin = fin.con(i, nuevo);
            }
        }
        for (i, letra) in EJES_AUX.into_iter().enumerate() {
            if let Some(v) = linea.valor(letra) {
                let base = self.aux[i].unwrap_or(Q64::CERO);
                self.aux[i] = Some(if self.absoluto { v } else { base + v });
            }
        }

        let tramo = match tipo {
            TipoMovimiento::Rapido | TipoMovimiento::Lineal | TipoMovimiento::Sonda => Tramo::Linea { inicio, fin },
            TipoMovimiento::ArcoHorario | TipoMovimiento::ArcoAntihorario => {
                Tramo::Arco(self.arco(linea, inicio, fin, tipo == TipoMovimiento::ArcoAntihorario).map_err(error)?)
            }
        };
        self.pos = fin;
        let mov = Movimiento { linea: n, tipo, tramo, longitud: tramo.longitud(), avance: if tipo == TipoMovimiento::Rapido { None } else { self.avance_en(inicio.x) }, ejes_aux: self.aux };
        if self.comp.is_none() && self.pendiente.is_none() {
            self.herr = fin;
            return Ok(Some(mov));
        }
        self.compensar(mov, arranca).map_err(error)?;
        Ok(self.siguiente())
    }

    /// Mete un movimiento programado en la compensación de radio: sale (a la cola)
    /// el anterior, ya corrido y unido con este.
    fn compensar(&mut self, mov: Movimiento, arranca: bool) -> Result<(), TipoErrorTrayectoria> {
        use crate::compensacion::{arco_de_esquina, correr, cruce, esquina, mueve_xy, recortar, Esquina};
        use TipoErrorTrayectoria as E;
        let (lado, r) = self.comp.unwrap_or((1, Q64::CERO));
        let es_arco = matches!(mov.tramo, Tramo::Arco(_));
        if arranca {
            if es_arco {
                return Err(E::CompensacionEnArco);
            }
            self.pendiente = Some(Pendiente { mov, arranque: true, inicio: None });
            return Ok(());
        }
        if self.anular {
            // Sale el anterior hasta su final corrido y este va al punto programado.
            if es_arco {
                return Err(E::CompensacionEnArco);
            }
            self.vaciar_pendiente()?;
            let fin = mov.tramo.fin();
            self.emitir(Tramo::Linea { inicio: self.herr, fin }, &mov);
            self.comp = None;
            self.anular = false;
            return Ok(());
        }
        if !mueve_xy(&mov.tramo) {
            // Solo Z: sale el anterior y se sube o baja donde está la herramienta.
            self.vaciar_pendiente()?;
            let fin = Punto3::new(self.herr.x, self.herr.y, mov.tramo.fin().z);
            self.emitir(Tramo::Linea { inicio: self.herr, fin }, &mov);
            return Ok(());
        }
        let mo = correr(&mov.tramo, lado, r).ok_or(E::CompensacionNoEntra)?;
        match self.pendiente.take() {
            None => {
                // Después de un movimiento en Z: se une derecho al principio corrido.
                let ini = mo_inicio(&mo);
                if (ini.x - self.herr.x).abs() > crate::compensacion::TOL || (ini.y - self.herr.y).abs() > crate::compensacion::TOL {
                    self.emitir(Tramo::Linea { inicio: self.herr, fin: Punto3::new(ini.x, ini.y, self.herr.z) }, &mov);
                }
                self.pendiente = Some(Pendiente { mov, arranque: false, inicio: Some(ini) });
            }
            Some(p) if p.arranque => {
                // El bloque de arranque termina corrido hacia el principio del siguiente.
                let ini = mo_inicio(&mo);
                self.emitir(Tramo::Linea { inicio: self.herr, fin: Punto3::new(ini.x, ini.y, p.mov.tramo.fin().z) }, &p.mov);
                self.pendiente = Some(Pendiente { mov, arranque: false, inicio: Some(ini) });
            }
            Some(p) => {
                let po = correr(&p.mov.tramo, lado, r).ok_or(E::CompensacionNoEntra)?;
                let po = recortar(&po, p.inicio.map(|q| (q.x, q.y)), None);
                let k = p.mov.tramo.fin();
                // Corridos, ya se tocan (o casi): es una unión, no una esquina.
                let unidos = crate::compensacion::juntos(po.fin(), mo.inicio());
                match if unidos { Esquina::Tangente } else { esquina(&p.mov.tramo, &mov.tramo, lado) } {
                    Esquina::Tangente => {
                        self.emitir(po, &p.mov);
                        self.pendiente = Some(Pendiente { mov, arranque: false, inicio: Some(self.herr) });
                    }
                    Esquina::Afuera => {
                        self.emitir(po, &p.mov);
                        let hasta = mo_inicio(&mo);
                        // Con radio 0 (o casi) los dos puntos coinciden: no hay arco que hacer.
                        let separados = !crate::compensacion::juntos(hasta, self.herr);
                        if separados {
                            let arco = arco_de_esquina(k, self.herr, Punto3::new(hasta.x, hasta.y, self.herr.z), lado > 0);
                            self.emitir(arco, &p.mov);
                        }
                        self.pendiente = Some(Pendiente { mov, arranque: false, inicio: Some(hasta) });
                    }
                    Esquina::Adentro => {
                        let x = cruce(&po, &mo, (k.x, k.y)).ok_or(E::CompensacionNoEntra)?;
                        let po = recortar(&po, None, Some(x));
                        self.emitir(po, &p.mov);
                        self.pendiente = Some(Pendiente { mov, arranque: false, inicio: Some(self.herr) });
                    }
                }
            }
        }
        Ok(())
    }

    /// Sale el movimiento pendiente hasta su final corrido (sin esquina).
    fn vaciar_pendiente(&mut self) -> Result<(), TipoErrorTrayectoria> {
        let Some(p) = self.pendiente.take() else { return Ok(()) };
        if p.arranque {
            // Arranque seguido de nada: va sin correr.
            let fin = p.mov.tramo.fin();
            self.emitir(Tramo::Linea { inicio: self.herr, fin }, &p.mov);
            return Ok(());
        }
        let (lado, r) = self.comp.unwrap_or((1, Q64::CERO));
        let po = crate::compensacion::correr(&p.mov.tramo, lado, r).ok_or(TipoErrorTrayectoria::CompensacionNoEntra)?;
        let po = crate::compensacion::recortar(&po, p.inicio.map(|q| (q.x, q.y)), None);
        self.emitir(po, &p.mov);
        Ok(())
    }

    /// Pone en la cola un movimiento con el recorrido `tramo` y los datos de `de`.
    fn emitir(&mut self, tramo: Tramo, de: &Movimiento) {
        if self.n_cola == MAX_COLA {
            return;
        }
        let tipo = match tramo {
            Tramo::Arco(a) if a.barrido >= Q64::CERO => TipoMovimiento::ArcoAntihorario,
            Tramo::Arco(_) => TipoMovimiento::ArcoHorario,
            Tramo::Linea { .. } if de.tipo == TipoMovimiento::Rapido => TipoMovimiento::Rapido,
            Tramo::Linea { .. } => TipoMovimiento::Lineal,
        };
        self.herr = tramo.fin();
        self.cola[self.n_cola] = Movimiento { tipo, tramo, longitud: tramo.longitud(), ..*de };
        self.n_cola += 1;
    }

    /// Al terminar el programa: lo que quedó esperando en la compensación.
    /// Después hay que vaciar `siguiente()`.
    pub fn fin(&mut self) -> Result<(), ErrorTrayectoria> {
        self.n_cola = 0;
        let linea = self.pendiente.map_or(0, |p| p.mov.linea);
        self.vaciar_pendiente().map_err(|tipo| ErrorTrayectoria { linea, tipo })
    }

    /// Una línea con un ciclo fijo activo.
    fn ciclo_en(&mut self, linea: &LineaGcode, ciclo_en_linea: bool) -> Result<Option<Movimiento>, TipoErrorTrayectoria> {
        let Some(ciclo) = self.ciclo else { return Ok(None) };
        // R y Z: absolutas (más el origen) o, en G91, R desde el nivel inicial y Z desde R.
        if let Some(r) = linea.valor(b'R') {
            let r = self.a_mm(r);
            self.ciclo_r = Some(if self.absoluto { r + self.origen.z } else { self.nivel_inicial + r });
        }
        if let Some(z) = linea.valor(b'Z') {
            let z = self.a_mm(z);
            self.ciclo_z = Some(if self.absoluto { z + self.origen.z } else { self.ciclo_r.unwrap_or(self.nivel_inicial) + z });
        }
        if let Some(q) = linea.valor(b'Q') {
            self.ciclo_q = self.a_mm(q).abs();
        }
        let (vx, vy) = (linea.valor(b'X'), linea.valor(b'Y'));
        if vx.is_none() && vy.is_none() && !ciclo_en_linea {
            return Ok(None);
        }
        let (Some(r), Some(z)) = (self.ciclo_r, self.ciclo_z) else { return Err(TipoErrorTrayectoria::CicloSinAlturas) };
        if z >= r {
            return Err(TipoErrorTrayectoria::CicloFondoArriba);
        }
        let destino = |v: Option<Q64>, actual: Q64, origen: Q64| match v {
            Some(v) => {
                let v = self.a_mm(v);
                if self.absoluto { v + origen } else { actual + v }
            }
            None => actual,
        };
        let x = destino(vx, self.pos.x, self.origen.x);
        let y = destino(vy, self.pos.y, self.origen.y);
        let retorno = if self.retorno_inicial { self.nivel_inicial.max(r) } else { r };
        self.en_curso = Some(EnCurso { ciclo, x, y, r, z, q: self.ciclo_q, hecho: r, retorno, fase: Fase::Xy, linea: linea.numero_linea });
        Ok(self.siguiente())
    }

    /// El movimiento siguiente del ciclo fijo en curso, si queda alguno.
    pub fn siguiente(&mut self) -> Option<Movimiento> {
        if self.n_cola > 0 {
            let m = self.cola[0];
            self.cola.copy_within(1..self.n_cola, 0);
            self.n_cola -= 1;
            return Some(m);
        }
        loop {
            let mut e = self.en_curso?;
            let p = self.pos;
            let rapido = TipoMovimiento::Rapido;
            let lineal = TipoMovimiento::Lineal;
            // (tipo, destino) del paso, o None si no hace falta moverse.
            let paso: Option<(TipoMovimiento, Punto3)> = match e.fase {
                Fase::Xy => {
                    e.fase = Fase::BajarR;
                    Some((rapido, Punto3::new(e.x, e.y, p.z)))
                }
                Fase::BajarR => {
                    e.fase = Fase::Cuerpo;
                    Some((rapido, p.con(2, e.r)))
                }
                Fase::Cuerpo => match e.ciclo {
                    CicloFijo::G73 | CicloFijo::G83 if e.q > Q64::CERO => {
                        let hasta = (e.hecho - e.q).max(e.z);
                        e.hecho = hasta;
                        e.fase = if hasta <= e.z {
                            Fase::Salida
                        } else if e.ciclo == CicloFijo::G83 {
                            Fase::SubirR
                        } else {
                            Fase::Arrimar
                        };
                        Some((lineal, p.con(2, hasta)))
                    }
                    _ => {
                        e.hecho = e.z;
                        e.fase = Fase::Salida;
                        Some((lineal, p.con(2, e.z)))
                    }
                },
                Fase::SubirR => {
                    e.fase = Fase::Arrimar;
                    Some((rapido, p.con(2, e.r)))
                }
                Fase::Arrimar => {
                    e.fase = Fase::Cuerpo;
                    Some((rapido, p.con(2, (e.hecho + DESPEJE_CICLO).min(e.r))))
                }
                Fase::Salida => match e.ciclo {
                    CicloFijo::G84 | CicloFijo::G85 => {
                        e.fase = Fase::Retorno;
                        Some((lineal, p.con(2, e.r)))
                    }
                    _ => {
                        self.en_curso = None;
                        Some((rapido, p.con(2, e.retorno)))
                    }
                },
                Fase::Retorno => {
                    self.en_curso = None;
                    Some((rapido, p.con(2, e.retorno)))
                }
            };
            if self.en_curso.is_some() {
                self.en_curso = Some(e);
            }
            let Some((tipo, fin)) = paso else { continue };
            if fin == p {
                continue;
            }
            self.pos = fin;
            let tramo = Tramo::Linea { inicio: p, fin };
            return Some(Movimiento {
                linea: e.linea,
                tipo,
                tramo,
                longitud: tramo.longitud(),
                avance: if tipo == TipoMovimiento::Rapido { None } else { self.avance },
                ejes_aux: self.aux,
            });
        }
    }

    /// Arco (o hélice, si cambia la cota normal al plano) de G2/G3.
    fn arco(&self, linea: &LineaGcode, inicio: Punto3, fin: Punto3, antihorario: bool) -> Result<Arco, TipoErrorTrayectoria> {
        use TipoErrorTrayectoria as E;
        let (a, b, c) = self.plano.ejes();
        let (da, db) = (fin.comp(a) - inicio.comp(a), fin.comp(b) - inicio.comp(b));
        let cuerda = Vector3::new(da, db, Q64::CERO).longitud();

        // Centro en el plano (coordenadas a, b).
        let (ca, cb) = if let Some(r) = linea.valor(b'R') {
            let r = self.a_mm(r);
            if cuerda == Q64::CERO {
                return Err(E::RCirculoCompleto);
            }
            let radio = r.abs();
            let media = cuerda.mul(Q64::MEDIO);
            if media > radio + self.tol_radio {
                return Err(E::RMenorQueCuerda);
            }
            // Distancia del punto medio de la cuerda al centro.
            let h = (radio * radio - media * media).max(Q64::CERO).raiz();
            let (ma, mb) = (inicio.comp(a) + da.mul(Q64::MEDIO), inicio.comp(b) + db.mul(Q64::MEDIO));
            // Perpendicular unitaria a la cuerda, a la izquierda del avance.
            let (pa, pb) = (-(db / cuerda), da / cuerda);
            // R > 0: arco menor de 180°; R < 0: el mayor.
            let izquierda = antihorario != r.es_negativo();
            let h = if izquierda { h } else { -h };
            (ma + pa * h, mb + pb * h)
        } else {
            let letra = |eje: usize| [b'I', b'J', b'K'][eje];
            let (oa, ob) = (linea.valor(letra(a)), linea.valor(letra(b)));
            if oa.is_none() && ob.is_none() {
                return Err(E::SinCentro);
            }
            let oa = self.a_mm(oa.unwrap_or(Q64::CERO));
            let ob = self.a_mm(ob.unwrap_or(Q64::CERO));
            if self.ijk_absoluto {
                (oa + self.origen.comp(a), ob + self.origen.comp(b))
            } else {
                (inicio.comp(a) + oa, inicio.comp(b) + ob)
            }
        };

        let radio = Vector3::new(inicio.comp(a) - ca, inicio.comp(b) - cb, Q64::CERO).longitud();
        let radio_fin = Vector3::new(fin.comp(a) - ca, fin.comp(b) - cb, Q64::CERO).longitud();
        if radio == Q64::CERO {
            return Err(E::RadioCero);
        }
        if (radio - radio_fin).abs() > self.tol_radio {
            return Err(E::RadiosDistintos { inicio: radio, fin: radio_fin });
        }

        let ang = |p: Punto3| Q64::atan2(p.comp(b) - cb, p.comp(a) - ca);
        let angulo_inicio = ang(inicio);
        let barrido = if cuerda == Q64::CERO {
            // Círculo completo.
            if antihorario { Q64::TAU } else { -Q64::TAU }
        } else {
            let mut d = ang(fin) - angulo_inicio;
            if antihorario && d <= Q64::CERO {
                d += Q64::TAU;
            } else if !antihorario && d >= Q64::CERO {
                d -= Q64::TAU;
            }
            d
        };

        let centro = inicio.con(a, ca).con(b, cb);
        Ok(Arco { centro, radio, plano: self.plano, angulo_inicio, barrido, axial: fin.comp(c) - inicio.comp(c) })
    }
}

/// Escribe un entero sin signo en decimal; devuelve cuántos bytes usó.
pub fn escribir_entero(mut v: u32, b: &mut [u8; 12]) -> usize {
    let mut tmp = [0u8; 12];
    let mut n = 0;
    loop {
        tmp[n] = b'0' + (v % 10) as u8;
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for i in 0..n {
        b[i] = tmp[n - 1 - i];
    }
    n
}

/// Interpreta un texto G-code entero en streaming, llamando a `f` con cada
/// movimiento. Devuelve cuántos movimientos hubo.
pub fn recorrer(
    texto: &[u8],
    origen: Punto3,
    tolerancia: Q64,
    mut f: impl FnMut(&Movimiento),
) -> Result<u32, ErrorTrayectoria> {
    let mut interprete = Interprete::nuevo(origen, tolerancia);
    let mut cuenta = 0;
    for linea in Lineas::nuevo(texto) {
        if let Some(m) = interprete.procesar(&linea?)? {
            f(&m);
            cuenta += 1;
            while let Some(m) = interprete.siguiente() {
                f(&m);
                cuenta += 1;
            }
        }
    }
    interprete.fin()?;
    while let Some(m) = interprete.siguiente() {
        f(&m);
        cuenta += 1;
    }
    Ok(cuenta)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn movimientos(texto: &str) -> Result<Vec<Movimiento>, ErrorTrayectoria> {
        let mut v = Vec::new();
        recorrer(texto.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| v.push(*m))?;
        Ok(v)
    }
    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() <= Q64::de_fraccion(1, 10_000_000)
    }
    fn cerca_p(p: Punto3, x: i64, y: i64, z: i64) -> bool {
        cerca(p.x, n(x)) && cerca(p.y, n(y)) && cerca(p.z, n(z))
    }
    fn mitad(m: &Movimiento) -> Punto3 {
        m.tramo.evaluar(Q64::MEDIO)
    }
    fn texto_error(e: ErrorTrayectoria) -> std::string::String {
        std::format!("{e}")
    }

    /// Los movimientos de `texto` leídos con la vuelta de ejes `e`.
    fn movimientos_en(texto: &str, e: Option<Ejes>) -> Vec<Movimiento> {
        let mut v = Vec::new();
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_ejes(e);
        for l in Lineas::nuevo(texto.as_bytes()) {
            let l = l.unwrap();
            if let Some(m) = it.procesar(&l).unwrap() {
                v.push(m);
            }
            while let Some(m) = it.siguiente() {
                v.push(m);
            }
        }
        v
    }

    /// Un canto del frente escrito de costado (u → X, v → Z − 18, hondo → −Y, plano G18) se lee
    /// con la vuelta como la cara arriba: los mismos movimientos, el arco y el ciclo fijo incluidos.
    #[test]
    fn de_costado_se_lee_como_la_cara_arriba() {
        let arriba = "G21 G90 G17\nG0 X10 Y5 Z5\nG1 Z-2 F100\nG2 X20 Y5 I5 J0\nG98 G81 X30 Y5 Z-6 R1 F50\nX40 Y5\nG80\n";
        let costado = "G21 G90 G18\nG0 X10 Z-13 Y-5\nG1 Y2 F100\nG3 X20 Z-13 I5 K0\nG98 G81 X30 Z-13 Y6 R-1 F50\nX40 Z-13\nG80\n";
        let vuelta = Ejes::nueva([(0, 1, Q64::CERO), (2, 1, n(18)), (1, -1, Q64::CERO)]).unwrap();
        assert!(vuelta.espejo());
        let a = movimientos_en(arriba, None);
        let c = movimientos_en(costado, Some(vuelta));
        assert!(a.len() > 6, "{a:?}");
        assert_eq!(a, c);
        // Sin la vuelta, el costado se lee mal sin quejarse: el ciclo perfora a lo largo de Z
        // (hasta Z-13) en vez de Y. Por eso la vista y el simulador la necesitan.
        let sin = movimientos_en(costado, None);
        assert_ne!(sin, a);
        assert!(sin.iter().any(|m| m.tipo == TipoMovimiento::Lineal && cerca(m.tramo.fin().z, n(-13)) && cerca(m.tramo.fin().x, n(30))), "{sin:?}");
        // Ejes repetidos o un signo raro: no hay vuelta.
        assert_eq!(Ejes::nueva([(0, 1, Q64::CERO), (0, 1, Q64::CERO), (1, 1, Q64::CERO)]), None);
        assert_eq!(Ejes::nueva([(0, 2, Q64::CERO), (2, 1, Q64::CERO), (1, 1, Q64::CERO)]), None);
    }

    #[test]
    fn lineas_y_longitudes() {
        let t = movimientos("G0 X0 Y0 Z5\nG1 Z0 F600\nG1 X3 Y4\n").unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].longitud, n(5));
        assert_eq!(t[0].avance, None);
        assert_eq!(t[1].avance, Some(n(600)));
        assert_eq!(t[2].longitud, n(5));
        assert!(cerca_p(t[2].tramo.fin(), 3, 4, 0));
    }

    #[test]
    fn g2_es_horario_y_g3_antihorario() {
        let t = movimientos("G0 X0 Y0\nG2 X10 Y0 R5\nG3 X0 Y0 R5\n").unwrap();
        // Horario de (0,0) a (10,0) alrededor de (5,0): pasa por arriba.
        assert!(cerca_p(mitad(&t[1]), 5, 5, 0), "{:?}", mitad(&t[1]));
        // Antihorario de (10,0) a (0,0): también por arriba.
        assert!(cerca_p(mitad(&t[2]), 5, 5, 0), "{:?}", mitad(&t[2]));
        assert!(cerca(t[1].longitud, n(5) * Q64::PI));
    }

    #[test]
    fn r_negativo_toma_el_arco_mayor() {
        let menor = movimientos("G2 X10 Y10 R10\n").unwrap();
        let mayor = movimientos("G2 X10 Y10 R-10\n").unwrap();
        assert!(cerca(menor[0].longitud, n(10) * Q64::PI_2));
        assert!(cerca(mayor[0].longitud, n(10) * Q64::PI_2 * n(3)));
    }

    #[test]
    fn circulo_completo_ijk_horario() {
        let t = movimientos("G0 X10 Y0\nG2 X10 Y0 I-10 J0 F100\n").unwrap();
        assert!(cerca(t[1].longitud, n(10) * Q64::TAU));
        // Horario desde (10,0) alrededor del origen: al cuarto está en (0,−10).
        let q = t[1].tramo.evaluar(Q64::de_fraccion(1, 4));
        assert!(cerca_p(q, 0, -10, 0), "{q:?}");
        // Caja exacta del círculo.
        let c = t[1].tramo.caja();
        assert!(cerca_p(c.min, -10, -10, 0) && cerca_p(c.max, 10, 10, 0), "{c:?}");
    }

    #[test]
    fn helice() {
        let t = movimientos("G0 X5 Y0 Z0\nG17\nG3 X5 Y0 Z5 I-5 J0 F600\n").unwrap();
        let Tramo::Arco(a) = t[1].tramo else { panic!() };
        assert!(a.es_helice());
        // √((2π·5)² + 5²)
        let esperado = (n(10) * Q64::PI * n(10) * Q64::PI + n(25)).raiz();
        assert!(cerca(t[1].longitud, esperado));
        assert!(cerca(mitad(&t[1]).z, Q64::de_fraccion(5, 2)));
    }

    #[test]
    fn planos_g18_y_g19() {
        let t = movimientos("G18 G2 X10 Z0 I5 K0\n").unwrap();
        let Tramo::Arco(a) = t[0].tramo else { panic!() };
        assert_eq!(a.plano, Plano::ZX);
        let m = mitad(&t[0]);
        assert!(cerca(m.x, n(5)) && cerca(m.z.abs(), n(5)) && cerca(m.y, Q64::CERO), "{m:?}");
        let t = movimientos("G19 G3 Y10 Z0 J5 K0\n").unwrap();
        let Tramo::Arco(a) = t[0].tramo else { panic!() };
        assert_eq!(a.plano, Plano::YZ);
    }

    #[test]
    fn incremental_pulgadas_y_origen() {
        let t = movimientos("G20 G91 G1 X1 F10\nX1\nG21 G90 X0\n").unwrap();
        let pulgada = Q64::de_fraccion(254, 10);
        assert_eq!(t[0].longitud, pulgada);
        assert_eq!(t[1].longitud, pulgada);
        assert_eq!(t[0].avance, Some(n(254)));
        assert_eq!(t[2].longitud, pulgada * n(2));

        let mut fin = Punto3::ORIGEN;
        recorrer(b"G0 X1 Y2 Z3\n", Punto3::de_enteros(100, 0, -50), Q64::CERO, |m| fin = m.tramo.fin()).unwrap();
        assert_eq!(fin, Punto3::de_enteros(101, 2, -47));
    }

    #[test]
    fn guarda_la_linea_del_programa() {
        let t = movimientos("(cabecera)\n%\nG21\nG0 X1\n\nG1 X2 F100\n").unwrap();
        let lineas: Vec<u32> = t.iter().map(|m| m.linea).collect();
        assert_eq!(lineas, [4, 6]);
    }

    #[test]
    fn errores_claros_con_su_linea() {
        let e = movimientos("G1 X1\nG2 X5 Y0 I1 J0\n").unwrap_err();
        assert_eq!(e.linea, 2);
        assert!(matches!(e.tipo, TipoErrorTrayectoria::RadiosDistintos { .. }));
        assert_eq!(texto_error(e), "línea 2: el radio al inicio (1.0000) y al final (3.0000) del arco no coinciden");
        assert_eq!(texto_error(movimientos("G87 Z-5 R1\n").unwrap_err()), "línea 1: G87 (ciclo fijo) no soportado todavía");
        assert_eq!(texto_error(movimientos("G81 X1\n").unwrap_err()), "línea 1: ciclo fijo sin R o sin Z");
        assert_eq!(texto_error(movimientos("G81 X1 Z2 R1\n").unwrap_err()), "línea 1: ciclo fijo con el fondo Z por encima del plano R");
        assert_eq!(texto_error(movimientos("G123\n").unwrap_err()), "línea 1: código G123 no soportado");
        assert_eq!(movimientos("X5\n").unwrap_err().tipo, TipoErrorTrayectoria::SinModo);
        assert_eq!(movimientos("G2 X1 Y1\n").unwrap_err().tipo, TipoErrorTrayectoria::SinCentro);
        assert_eq!(movimientos("G2 X0 Y0 R5\n").unwrap_err().tipo, TipoErrorTrayectoria::RCirculoCompleto);
        assert_eq!(movimientos("G2 X10 Y0 R2\n").unwrap_err().tipo, TipoErrorTrayectoria::RMenorQueCuerda);
        assert_eq!(movimientos("G1 X1 F0\n").unwrap_err().tipo, TipoErrorTrayectoria::AvanceInvalido(Q64::CERO));
        assert_eq!(texto_error(movimientos("G1 X\n").unwrap_err()), "línea 1: falta número después de 'X'");
    }

    #[test]
    fn redondeo_de_tres_decimales_se_tolera() {
        // Arco de radio 10 con el final redondeado a 3 decimales.
        assert!(movimientos("G0 X10 Y0\nG3 X7.071 Y7.071 I-10 J0\n").is_ok());
    }

    #[test]
    fn ejes_auxiliares_modales() {
        let t = movimientos("G1 X1 A10 F100\nX2\nG91 A5\n").unwrap();
        assert_eq!(t[1].ejes_aux[0], Some(n(10)));
        assert_eq!(t[2].ejes_aux[0], Some(n(15)));
        assert_eq!(t[2].ejes_aux[1], None);
    }

    /// (tipo rápido?, z final) de cada movimiento.
    fn zs(t: &[Movimiento]) -> Vec<(bool, Q64)> {
        t.iter().map(|m| (m.tipo == TipoMovimiento::Rapido, m.tramo.fin().z)).collect()
    }

    #[test]
    fn ciclo_g81_g98_y_g99() {
        let t = movimientos("G0 X0 Y0 Z10\nG98 G81 X5 Y5 Z-4 R1 F100\nX15\nG99 X25\nG80\nG0 Z20\n").unwrap();
        let f = |v: i64| (false, n(v));
        let r = |v: i64| (true, n(v));
        assert_eq!(zs(&t), [r(10), r(10), r(1), f(-4), r(10), r(10), r(1), f(-4), r(10), r(10), r(1), f(-4), r(1), r(20)]);
        assert!(cerca_p(t[1].tramo.fin(), 5, 5, 10) && cerca_p(t[5].tramo.fin(), 15, 5, 10));
        assert_eq!(t[3].avance, Some(n(100)));
        assert!(t.iter().take(13).all(|m| m.linea <= 4));
        // G80 cancela: «X1» solo ya no perfora (vuelve el G0 de antes).
        let t = movimientos("G0 Z10\nG81 X0 Y0 Z-1 R1\nG80\nX1\n").unwrap();
        assert_eq!(t.last().unwrap().tramo.fin().z, n(10));
    }

    /// El programa de torno: X en diámetro, el arco en ZX con I en el radio y el avance por
    /// vuelta pasado a mm/min con las vueltas del plato.
    #[test]
    fn un_programa_de_torno() {
        let texto = "G21 G18 G90 G40 G95 G54\nG50 S3000\nG96 S180 M3\nG0 X40 Z2\nG1 Z-20 F0.2\nG2 X40 Z-30 I0 K-5\nG1 X2\nG97 S1000\nG1 Z-35\n";
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_torno(true);
        let mut v = Vec::new();
        for l in crate::gcode::Lineas::nuevo(texto.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                v.push(m);
            }
        }
        assert!(cerca_p(v[0].tramo.fin(), 20, 0, 2), "{:?}", v[0].tramo.fin());
        // 0,2 por vuelta a 180 m/min en Ø40: 180000 / (π·40) = 1432,39 vueltas.
        let f = v[1].avance.unwrap();
        assert!((f - Q64::de_fraccion(28648, 100)).abs() < Q64::de_fraccion(1, 100), "{f:?}");
        // El arco: de (20, -20) a (20, -30) con centro en (20, -25), horario en ZX.
        assert!(cerca_p(v[2].tramo.fin(), 20, 0, -30));
        assert!(cerca(mitad(&v[2]).x, n(15)) || cerca(mitad(&v[2]).x, n(25)), "{:?}", mitad(&v[2]));
        // A Ø2 la velocidad constante pide 28648 vueltas: el tope de G50 deja 3000.
        assert_eq!(v[4].avance, Some(Q64::de_fraccion(2, 10).mul(n(1000))), "G97: vueltas fijas");
        assert!(v[3].avance.unwrap() <= Q64::de_fraccion(2, 10).mul(n(3000)) + Q64::de_fraccion(1, 100));
        // Sin el modo torno, G95 no se conoce.
        assert!(movimientos(texto).is_err());
        // G42 en el torno: el perfil tal cual (el radio de la punta lo corre el control).
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_torno(true);
        let mut fin = Punto3::ORIGEN;
        for l in crate::gcode::Lineas::nuevo(b"G18 G95\nG0 X0 Z1\nG42 G1 Z0 F0.2\nG1 X20\nG40\nG0 X30\n") {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                fin = m.tramo.fin();
            }
        }
        assert!(it.fin().is_ok());
        assert!(cerca_p(fin, 15, 0, 0), "{fin:?}");
        // G32, la rosca: una recta con F por vuelta aunque esté en G94 (F es el paso); G1 la
        // termina.
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_torno(true);
        let mut v = Vec::new();
        for l in crate::gcode::Lineas::nuevo(b"G18 G94
G97 S800
G0 X19 Z3
G32 Z-25 F1.5
G0 X22
G1 Z3 F100
") {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                v.push(m);
            }
        }
        let fin = v[1].tramo.fin();
        assert!(fin.z == n(-25) && (fin.x - Q64::de_fraccion(19, 2)).abs() < Q64::de_fraccion(1, 1000), "en el radio: {fin:?}");
        assert_eq!(v[1].avance, Some(Q64::de_fraccion(3, 2).mul(n(800))), "1,5 por vuelta a 800");
        assert_eq!(v[3].avance, Some(n(100)), "G1 en G94: por minuto");
        assert!(movimientos("G32 Z-10 F1\n").is_err(), "sin el modo torno, G32 no se conoce");
    }

    #[test]
    fn ciclos_de_picoteo_g83_y_g73() {
        // G83: Q2 hasta −5 desde R1: −1, −3, −5 saliendo a R entre medio.
        let t = movimientos("G0 X0 Y0 Z10\nG83 Z-5 R1 Q2 F50\n").unwrap();
        let f = |v: Q64| (false, v);
        let r = |v: Q64| (true, v);
        let m = Q64::MEDIO;
        assert_eq!(zs(&t)[1..], [r(n(1)), f(n(-1)), r(n(1)), r(n(-1) + m), f(n(-3)), r(n(1)), r(n(-3) + m), f(n(-5)), r(n(10))]);
        // G73: sube 0,5 entre picotazos.
        let t = movimientos("G0 X0 Y0 Z10\nG99 G73 Z-5 R1 Q2 F50\n").unwrap();
        assert_eq!(zs(&t)[1..], [r(n(1)), f(n(-1)), r(n(-1) + m), f(n(-3)), r(n(-3) + m), f(n(-5)), r(n(1))]);
    }

    #[test]
    fn ciclos_g84_g85_g86_e_incremental() {
        let f = |v: i64| (false, n(v));
        let r = |v: i64| (true, n(v));
        // G84/G85: salen al avance hasta R; G86 sale en rápido.
        for (g, salida) in [("G84", f(1)), ("G85", f(1)), ("G86", r(10))] {
            let t = movimientos(&std::format!("G0 X0 Y0 Z10\n{g} Z-3 R1 F100\n")).unwrap();
            assert_eq!(zs(&t)[2], f(-3), "{g}");
            assert_eq!(zs(&t)[3], salida, "{g}");
            assert_eq!(t.last().unwrap().tramo.fin().z, n(10), "{g}: G98 vuelve al nivel inicial");
        }
        // G91: R desde el nivel inicial, Z desde R; X incremental.
        let t = movimientos("G0 X0 Y0 Z10\nG91 G81 X5 R-9 Z-4 F100\nX5\n").unwrap();
        assert!(cerca_p(t[3].tramo.fin(), 5, 0, -3), "{:?}", t[3].tramo.fin());
        assert!(cerca_p(t[5].tramo.fin(), 10, 0, 10), "{:?}", t[5].tramo.fin());
    }

    /// Movimientos con la tabla de radios: D1 = `r`.
    fn compensados(texto: &str, r: Q64) -> Result<Vec<Movimiento>, ErrorTrayectoria> {
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
        it.fijar_radio(1, r);
        let mut v = Vec::new();
        for l in Lineas::nuevo(texto.as_bytes()) {
            if let Some(m) = it.procesar(&l?)? {
                v.push(m);
                while let Some(m) = it.siguiente() {
                    v.push(m);
                }
            }
        }
        it.fin()?;
        while let Some(m) = it.siguiente() {
            v.push(m);
        }
        Ok(v)
    }
    fn fines(t: &[Movimiento]) -> Vec<(i64, i64)> {
        let r = |v: Q64| (v * n(1000)).redondear();
        t.iter().map(|m| (r(m.tramo.fin().x), r(m.tramo.fin().y))).collect()
    }

    #[test]
    fn compensacion_por_fuera_con_arcos_en_las_esquinas() {
        // Cuadrado 0…10 en sentido horario, fresa a la izquierda (afuera), radio 2.
        let t = compensados("G0 X-5 Y-5\nG41 D1 G1 X0 Y0 F100\nX0 Y10\nX10 Y10\nX10 Y0\nX0 Y0\nG40 G1 X-5 Y-5\n", n(2)).unwrap();
        let k = 1000;
        assert_eq!(
            fines(&t),
            [(-5 * k, -5 * k), (-2 * k, 0), (-2 * k, 10 * k), (0, 12 * k), (10 * k, 12 * k), (12 * k, 10 * k), (12 * k, 0), (10 * k, -2 * k), (0, -2 * k), (-5 * k, -5 * k)],
            "{t:#?}"
        );
        // Las esquinas de afuera son arcos horarios de radio 2 alrededor del vértice.
        let arcos: Vec<&Arco> = t.iter().filter_map(|m| if let Tramo::Arco(a) = &m.tramo { Some(a) } else { None }).collect();
        assert_eq!(arcos.len(), 3);
        assert!(arcos.iter().all(|a| a.radio == n(2) && a.barrido < Q64::CERO));
        assert!(t.iter().all(|m| m.linea >= 1), "cada uno recuerda su línea");
    }

    #[test]
    fn compensacion_por_dentro_recorta_en_el_cruce() {
        // Cuadrado 0…10 antihorario, fresa a la izquierda (adentro), radio 2.
        let t = compensados("G0 X5 Y5\nG41 D1 G1 X0 Y0 F100\nX10 Y0\nX10 Y10\nX0 Y10\nX0 Y2\nG40 G1 X5 Y5\n", n(2)).unwrap();
        let f = fines(&t);
        for esquina in [(8000, 2000), (8000, 8000), (2000, 8000)] {
            assert!(f.contains(&esquina), "falta la esquina recortada {esquina:?}: {f:?}");
        }
        assert!(t.iter().all(|m| matches!(m.tramo, Tramo::Linea { .. })), "adentro no hay arcos");
    }

    #[test]
    fn compensacion_en_un_circulo_y_con_radio_cero() {
        // Círculo antihorario de radio 10 por dentro: la fresa de radio 2 va por radio 8.
        let t = compensados("G0 X0 Y0\nG41 D1 G1 X10 Y0 F100\nG3 X10 Y0 I-10 J0\nG40 G1 X0 Y0\n", n(2)).unwrap();
        let Tramo::Arco(a) = t[2].tramo else { panic!("{t:#?}") };
        assert_eq!(a.radio, n(8));
        assert!((a.barrido - Q64::TAU).abs() < Q64::de_fraccion(1, 10_000));
        assert_eq!(fines(&t)[1], (8000, 0), "el arranque termina en el principio corrido");
        // Radio 0 (desgaste sin desgaste): lo mismo que sin G41.
        let con = compensados("G0 X-5 Y-5\nG41 D1 G1 X0 Y0 F100\nX0 Y10\nX10 Y10\nG40 G1 X10 Y15\n", Q64::CERO).unwrap();
        let sin = movimientos("G0 X-5 Y-5\nG1 X0 Y0 F100\nX0 Y10\nX10 Y10\nG1 X10 Y15\n").unwrap();
        assert_eq!(fines(&con), fines(&sin));
    }

    #[test]
    fn compensacion_errores() {
        let error = |t: &str| texto_error(compensados(t, n(2)).unwrap_err());
        assert!(error("G41 D1 G2 X10 Y0 R5\n").contains("arranca o se anula en un arco"));
        assert!(error("G18 G41 D1 G1 X1\n").contains("fuera del plano XY"));
        assert!(error("G41 D1 G1 X1 F100\nG81 X2 Z-1 R1\n").contains("ciclo fijo con la compensación"));
        // Arco de radio 1 por dentro con fresa de radio 2.
        assert!(error("G0 X0 Y0\nG41 D1 G1 X1 Y0 F100\nG3 X1 Y0 I-1 J0\nG40 G1 X0 Y0\n").contains("no entra"));
        assert!(error("G41 D500 G1 X1\n").contains("registro D500"));
    }

    #[test]
    fn g53_va_al_cero_de_maquina_y_el_cambio_de_herramienta_no_traba() {
        // El origen de la pieza está en (100, 50, 20) de la máquina.
        let o = Punto3::new(n(100), n(50), n(20));
        let mut v = std::vec::Vec::new();
        let prog = "G0 X10 Y10 Z5\nG53 G0 Z0\nG53 G0 X0 Y0\nM5\nT5 M6\nM0 (cambiar a mano)\nG43 H5\nS18000 M3\nG0 X1 Y2\n";
        recorrer(prog.as_bytes(), o, Q64::CERO, |m| v.push(m.tramo.fin())).unwrap();
        assert_eq!(v[0], Punto3::new(n(110), n(60), n(25)), "en la pieza");
        assert_eq!(v[1], Punto3::new(n(110), n(60), n(0)), "Z al cero de máquina");
        assert_eq!(v[2], Punto3::new(n(0), n(0), n(0)), "X e Y al cero de máquina");
        assert_eq!(v[3], Punto3::new(n(101), n(52), n(0)), "de vuelta en la pieza (G53 era solo de su bloque)");
    }
}
