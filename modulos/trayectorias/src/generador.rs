//! Generación de G-code a partir de contornos 2D (por ejemplo, de un DXF).
//!
//! - Encadena las figuras en contornos, calcula el anidamiento y corta primero
//!   los interiores (los agujeros antes que el contorno exterior: la pieza no
//!   se suelta antes de tiempo).
//! - Compensa el radio de la herramienta (exterior, interior o sobre la línea)
//!   sin morder ningún borde (`recorte`) y orienta el recorrido para fresado
//!   concordante o convencional.
//! - Profundidad por pasadas, entrando en rampa, con puentes si se piden
//!   (`pasadas`); perfora los puntos.
//! - Escribe en streaming a una función (a un archivo, a la red…), sin alloc.

use dibujo::contorno::{anidar, area, contiene, encadenar, invertir, Contorno, Elemento, ErrorOffset, Figura, TOLERANCIA_UNION};
use crate::cadena::{ir, recta, Cadena, Figuras, Guias, Helice, Punta};
use crate::pasadas::{niveles, Camino};
use crate::recorte::{cuerdas, fila, Bordes, Giro, Indice};
use core::fmt;
use motor::q64::{Ancho, Punto2, Q64};
use tensor::Tensor;

/// De qué lado de la línea va la herramienta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lado {
    /// Por fuera del material: la pieza queda con la medida del dibujo. Los
    /// contornos exteriores se cortan por fuera y sus agujeros por dentro.
    Exterior,
    /// Lo contrario: se recortan los huecos (contornos exteriores por dentro,
    /// islas anidadas por fuera).
    Interior,
    /// Sobre la línea (grabado, ranuras).
    Centro,
}

/// Sentido de corte (con husillo horario).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sentido {
    Concordante,
    Convencional,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParametrosCorte {
    pub diametro: Q64,
    pub lado: Lado,
    pub sentido: Sentido,
    /// Profundidad total (positiva, desde la superficie).
    pub profundidad: Q64,
    /// Profundidad por pasada (0 = una sola pasada).
    pub paso_z: Q64,
    pub z_superficie: Q64,
    /// Retiro: adonde sube entre contornos y pasadas.
    pub z_seguro: Q64,
    /// Plano de avance: hasta ahí baja en rápido (`None` = baja despacio desde el retiro).
    pub z_avance: Option<Q64>,
    /// Avance de corte (mm/min).
    pub avance: Q64,
    /// Avance de bajada (mm/min).
    pub avance_z: Q64,
    pub rpm: u32,
    pub decimales: u32,
    /// Herramienta (número T y nombre): emite el cambio "T… M6" y un comentario.
    pub herramienta: Option<(u32, fijos::nombre::Nombre)>,
    /// Lo que el taller anota de la herramienta: va en el comentario del cambio, tras el nombre.
    pub comentario_herramienta: fijos::nombre::Nombre,
    /// Bajar en rampa a lo largo del camino (no en vertical).
    pub rampa: bool,
    /// Puentes por contorno de pieza en los cortes que la sueltan (0 = ninguno).
    pub puentes: u8,
    /// Espesor del material (de ahí se mide el alto de los puentes).
    pub espesor: Q64,
    /// Material que queda en las paredes (mm) en los contornos compensados.
    pub sobremetal_pared: Q64,
    /// Pasadas laterales de los contornos compensados (de fábrica, una).
    pub pasadas: PasadasXY,
    /// Pasadas de acabado en Z al final de la profundidad (0 = ninguna) y su paso.
    pub pasadas_z_acabado: u8,
    pub paso_z_acabado: Q64,
    /// Entrada y salida de los contornos compensados (de fábrica, ninguna).
    pub entrada_salida: EntradaSalida,
    /// Quién compensa el radio en los contornos (de fábrica, el CAM).
    pub compensacion: TipoCompensacion,
    /// Las esquinas de afuera del contorno compensado: con arco o vivas.
    pub esquinas: Esquinas,
    /// Opciones del vaciado (cajera).
    pub vaciado: OpcionesVaciado,
}

/// Cómo se recorre el interior de la cajera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EstrategiaCajera {
    /// Filas que van y vuelven sin levantar.
    Zigzag,
    /// Todas las filas para el mismo lado (sube y vuelve en cada una).
    UnSentido,
    /// Vueltas paralelas al borde y a las islas (offsets), cada vez más adentro.
    Espiral,
    /// Fresado dinámico: las vueltas de la figura con paso fino, de adentro hacia afuera.
    Dinamico,
    /// Según el material de la pieza ([`EstrategiaCajera::para`]): en la madera y el plástico,
    /// zigzag; en el metal, dinámico. Lo resuelve quien conoce el material (el proceso); si
    /// llega así al generador, va en zigzag.
    DelMaterial,
    /// En bloque: un subprograma que solo recorre en XY (del centro afuera y la pared con la
    /// compensación del control, `G41 D`) y las bajadas afuera, en ciclos iguales que llaman al
    /// bloque (`M98`). Para círculos enteros y rectángulos derechos (`bloque::FiguraBloque`); lo
    /// arma el proceso. Si llega así al generador, va en zigzag.
    EnBloque,
    /// Por el tensor: hojas de bits deciden dónde (filas del medio afuera, en pedazos) y la pared
    /// va exacta por la figura del sketch, con la compensación del control (`G41 D`). Cualquier
    /// figura cerrada con sus islas. Lo arma el proceso; si llega así al generador, va en zigzag.
    Tensor,
}

/// En el orden de la lista de la ventana: primero, según el material (la de fábrica).
pub const ESTRATEGIAS_CAJERA: [EstrategiaCajera; 7] = [EstrategiaCajera::DelMaterial, EstrategiaCajera::Zigzag, EstrategiaCajera::UnSentido, EstrategiaCajera::Espiral, EstrategiaCajera::Dinamico, EstrategiaCajera::EnBloque, EstrategiaCajera::Tensor];

impl EstrategiaCajera {
    pub const fn nombre(self) -> &'static str {
        match self {
            EstrategiaCajera::Zigzag => "Zigzag",
            EstrategiaCajera::UnSentido => "Un sentido",
            EstrategiaCajera::Espiral => "Espiral (paralela al borde)",
            EstrategiaCajera::Dinamico => "Dinámico (vueltas de la figura, paso fino)",
            EstrategiaCajera::DelMaterial => "Según el material (metal: dinámico)",
            EstrategiaCajera::EnBloque => "En bloque (del centro afuera, la pared con G41)",
            EstrategiaCajera::Tensor => "Por el tensor (cualquier figura, la pared con G41)",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            EstrategiaCajera::Zigzag => "zigzag",
            EstrategiaCajera::UnSentido => "un_sentido",
            EstrategiaCajera::Espiral => "espiral",
            EstrategiaCajera::Dinamico => "dinamico",
            EstrategiaCajera::DelMaterial => "material",
            EstrategiaCajera::EnBloque => "en_bloque",
            EstrategiaCajera::Tensor => "tensor",
        }
    }
    /// La pared la compensa el control (`G41 D`, el registro D = el número T).
    pub const fn pared_en_el_control(self) -> bool {
        matches!(self, EstrategiaCajera::EnBloque | EstrategiaCajera::Tensor)
    }
    /// La que va para la pieza: la elegida o, si es según el material, zigzag en la madera y el
    /// plástico y dinámico en el metal (vueltas de la figura con paso fino: nunca una fila
    /// entera de lado a lado en el metal).
    pub const fn para(self, metal: bool) -> EstrategiaCajera {
        match self {
            EstrategiaCajera::DelMaterial if metal => EstrategiaCajera::Dinamico,
            EstrategiaCajera::DelMaterial => EstrategiaCajera::Zigzag,
            e => e,
        }
    }
}

/// Opciones de una cajera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct OpcionesVaciado {
    pub estrategia: EstrategiaCajera,
    /// En espiral: de adentro hacia afuera (entra en el centro) o al revés.
    pub de_adentro: bool,
    /// Distancia entre filas (mm; 0 = el 45 % del diámetro).
    pub paso: Q64,
    /// Vueltas de acabado alrededor del borde y las islas (0 = ninguna) y su separación.
    pub acabados: u8,
    pub separacion_acabado: Q64,
    /// Las vueltas de acabado, solo al final y de una vez a toda la profundidad.
    pub acabado_solo_al_fondo: bool,
    /// Radio de la hélice de entrada (mm; 0 = sin hélice, entra en rampa por la fila).
    pub helice: Q64,
    /// Remecanizado: diámetro de la herramienta anterior (0 = cajera común). Corta solo lo
    /// que aquella no alcanzó (rincones), suponiendo que hizo su vuelta de acabado.
    pub remecanizar: Q64,
    /// Cajera abierta (cadena abierta): cuánto pasa el filo del lado abierto (mm; 0 = el radio).
    pub solape_abierta: Q64,
    /// Zigzag y un sentido: ángulo de las filas (grados desde +X, hacia la izquierda; 0 = a lo largo de X).
    pub angulo: Q64,
}

impl OpcionesVaciado {
    pub const DE_FABRICA: OpcionesVaciado = OpcionesVaciado { estrategia: EstrategiaCajera::DelMaterial, de_adentro: true, paso: Q64::CERO, acabados: 1, separacion_acabado: Q64::CERO, acabado_solo_al_fondo: false, helice: Q64::CERO, remecanizar: Q64::CERO, solape_abierta: Q64::CERO, angulo: Q64::CERO };
}

/// Las esquinas de afuera de un contorno compensado (donde el camino abre).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Esquinas {
    /// La fresa da la vuelta con un arco en todas (de fábrica).
    Todas,
    /// Solo en las agudas (las de 135° o menos: giran 45° o más); las otras, vivas.
    Agudas,
    /// Vivas: las rectas siguen hasta cruzarse. Las que giran más de 150° van con
    /// arco igual (la punta se iría a casi 4 radios de la esquina).
    Ninguna,
}

pub const ESQUINAS: [Esquinas; 3] = [Esquinas::Todas, Esquinas::Agudas, Esquinas::Ninguna];

impl Esquinas {
    pub const fn nombre(self) -> &'static str {
        match self {
            Esquinas::Todas => "Redondear todas",
            Esquinas::Agudas => "Redondear las agudas",
            Esquinas::Ninguna => "Vivas (sin redondear)",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            Esquinas::Todas => "todas",
            Esquinas::Agudas => "agudas",
            Esquinas::Ninguna => "ninguna",
        }
    }
    /// ¿Va con arco la esquina que gira `giro` (radianes)?
    pub fn redondea(self, giro: Q64) -> bool {
        match self {
            Esquinas::Todas => true,
            Esquinas::Agudas => giro.abs() >= Q64::PI_4,
            Esquinas::Ninguna => giro.abs() > Q64::PI.mul(Q64::de_fraccion(5, 6)),
        }
    }
}

/// Tipo de compensación de radio de un contorno.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoCompensacion {
    /// El CAM corre la trayectoria el radio; el programa no lleva G41/G42.
    Computadora,
    /// El programa va sobre la geometría y el control corre el radio (G41/G42 D = radio).
    Control,
    /// El CAM corre el radio y además pone G41/G42: en el control, D = desgaste (0 de fábrica).
    Desgaste,
    /// Como Desgaste, con el código del otro lado (para cargar desgastes positivos).
    DesgasteInverso,
    /// El centro de la fresa sobre la geometría, sin compensar.
    Sin,
    /// Por el tensor: la vuelta exacta por la figura del sketch y el control corre el radio (`G41
    /// D` = radio); las hojas de bits deciden los niveles y los puentes. Lo arma el proceso.
    Tensor,
}

pub const TIPOS_COMPENSACION: [TipoCompensacion; 6] = [TipoCompensacion::Computadora, TipoCompensacion::Control, TipoCompensacion::Desgaste, TipoCompensacion::DesgasteInverso, TipoCompensacion::Sin, TipoCompensacion::Tensor];

impl TipoCompensacion {
    pub const fn nombre(self) -> &'static str {
        match self {
            TipoCompensacion::Computadora => "Computadora",
            TipoCompensacion::Control => "Control (G41/G42)",
            TipoCompensacion::Desgaste => "Desgaste",
            TipoCompensacion::DesgasteInverso => "Desgaste inverso",
            TipoCompensacion::Sin => "Sin compensar",
            TipoCompensacion::Tensor => "Por el tensor (control, G41)",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            TipoCompensacion::Computadora => "computadora",
            TipoCompensacion::Control => "control",
            TipoCompensacion::Desgaste => "desgaste",
            TipoCompensacion::DesgasteInverso => "desgaste_inverso",
            TipoCompensacion::Sin => "sin",
            TipoCompensacion::Tensor => "tensor",
        }
    }
    /// ¿El radio lo corre el control (el registro D tiene el radio de la fresa)?
    pub const fn en_el_control(self) -> bool {
        matches!(self, TipoCompensacion::Control | TipoCompensacion::Tensor)
    }
    /// ¿El programa lleva G41/G42?
    pub const fn con_codigos(self) -> bool {
        matches!(self, TipoCompensacion::Control | TipoCompensacion::Desgaste | TipoCompensacion::DesgasteInverso)
    }
    /// ¿La trayectoria va sobre la geometría (no corrida el radio)?
    pub const fn sobre_geometria(self) -> bool {
        matches!(self, TipoCompensacion::Control | TipoCompensacion::Sin)
    }
}

/// Una recta y un arco tangentes, para entrar al contorno o salir de él.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Guia {
    /// Largo de la recta (mm; 0 = sin recta).
    pub largo_recta: Q64,
    /// La recta va perpendicular al contorno (si no, tangente al arco).
    pub perpendicular: bool,
    /// Radio del arco (mm; 0 = sin arco) y cuánto gira (grados).
    pub radio_arco: Q64,
    pub barrido_arco: Q64,
}

impl Guia {
    pub const NINGUNA: Guia = Guia { largo_recta: Q64::CERO, perpendicular: false, radio_arco: Q64::CERO, barrido_arco: Q64::CERO };

    pub fn hay(&self) -> bool {
        self.largo_recta > Q64::CERO || (self.radio_arco > Q64::CERO && self.barrido_arco > Q64::CERO)
    }
}

/// Entrada, salida y solape de un contorno.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EntradaSalida {
    pub entrada: Guia,
    pub salida: Guia,
    /// En los cerrados, cuánto repasa del principio antes de salir (mm).
    pub solape: Q64,
}

impl EntradaSalida {
    pub const NINGUNA: EntradaSalida = EntradaSalida { entrada: Guia::NINGUNA, salida: Guia::NINGUNA, solape: Q64::CERO };

    pub fn activa(&self) -> bool {
        self.entrada.hay() || self.salida.hay() || self.solape > Q64::CERO
    }
}

/// Un texto corto fijo (los códigos de compensación).
#[derive(Copy, Clone)]
pub(crate) struct TextoCorto {
    b: [u8; 24],
    n: usize,
}

impl TextoCorto {
    pub(crate) const fn nuevo() -> Self {
        Self { b: [0; 24], n: 0 }
    }
    pub(crate) fn poner(&mut self, t: &str) {
        for &c in t.as_bytes() {
            if self.n < self.b.len() {
                self.b[self.n] = c;
                self.n += 1;
            }
        }
    }
    pub(crate) fn numero(&mut self, v: u32) {
        let mut d = [0u8; 12];
        let n = codigo_g::trayectoria::escribir_entero(v, &mut d);
        self.poner(core::str::from_utf8(&d[..n]).unwrap_or("0"));
    }
    pub(crate) fn como_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

/// Pasadas laterales que entran en un contorno.
pub const MAX_PASADAS_XY: usize = 16;

/// Las pasadas laterales de un contorno: cuánto más lejos del borde va cada
/// una (además del radio y del sobremetal), de la más lejana a la última.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PasadasXY {
    pub extra: [Q64; MAX_PASADAS_XY],
    /// Bit k: la pasada k es de acabado.
    pub acabado: u16,
    pub n: u8,
    /// Las de acabado van de una sola vez, al fondo (no por niveles).
    pub acabado_solo_al_fondo: bool,
}

impl PasadasXY {
    /// Una sola pasada, en el borde.
    pub const UNA: PasadasXY = PasadasXY { extra: [Q64::CERO; MAX_PASADAS_XY], acabado: 0, n: 1, acabado_solo_al_fondo: false };

    /// `desbaste` pasadas separadas `sep_desbaste` y después `acabado` separadas
    /// `sep_acabado` («pasadas múltiples»). `None` si son demasiadas.
    pub fn nuevas(desbaste: u8, sep_desbaste: Q64, acabado: u8, sep_acabado: Q64, solo_al_fondo: bool) -> Option<PasadasXY> {
        let n = desbaste.max(1) as usize + acabado as usize;
        if n > MAX_PASADAS_XY {
            return None;
        }
        let mut p = PasadasXY { n: n as u8, acabado_solo_al_fondo: solo_al_fondo, ..PasadasXY::UNA };
        // La última está en el borde; cada acabado suma su separación, y cada desbaste la suya.
        for k in 0..n {
            let detras = n - 1 - k; // cuántas pasadas vienen después
            let acabados_detras = detras.min(acabado as usize);
            let desbastes_detras = detras - acabados_detras;
            p.extra[k] = sep_acabado * Q64::de_entero(acabados_detras as i64) + sep_desbaste * Q64::de_entero(desbastes_detras as i64);
            if k >= n - acabado as usize {
                p.acabado |= 1 << k;
            }
        }
        Some(p)
    }
}

impl Default for ParametrosCorte {
    fn default() -> Self {
        Self {
            diametro: Q64::de_entero(6),
            lado: Lado::Exterior,
            sentido: Sentido::Concordante,
            profundidad: Q64::de_entero(3),
            paso_z: Q64::de_entero(1),
            z_superficie: Q64::CERO,
            z_seguro: Q64::de_entero(5),
            z_avance: None,
            avance: Q64::de_entero(800),
            avance_z: Q64::de_entero(200),
            rpm: 12_000,
            decimales: 3,
            herramienta: None,
            comentario_herramienta: fijos::nombre::Nombre::nuevo(""),
            rampa: true,
            puentes: 0,
            espesor: Q64::CERO,
            sobremetal_pared: Q64::CERO,
            pasadas: PasadasXY::UNA,
            pasadas_z_acabado: 0,
            paso_z_acabado: Q64::CERO,
            entrada_salida: EntradaSalida::NINGUNA,
            compensacion: TipoCompensacion::Computadora,
            esquinas: Esquinas::Todas,
            vaciado: OpcionesVaciado::DE_FABRICA,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorGenerar {
    Offset(ErrorOffset),
    /// Hay más contornos que lugar en el buffer de contornos.
    DemasiadosContornos { necesarios: usize },
    Parametro(&'static str),
    /// No entra en la memoria de trabajo (qué cosa).
    DemasiadoComplejo(&'static str),
}

impl fmt::Display for ErrorGenerar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorGenerar::Offset(ErrorOffset::HerramientaNoCabe { entidad }) => {
                write!(f, "la herramienta no cabe en el contorno de la entidad {entidad} del dibujo")
            }
            ErrorGenerar::DemasiadosContornos { necesarios } => write!(f, "el dibujo tiene {necesarios} contornos: no entran en el buffer"),
            ErrorGenerar::DemasiadoComplejo(m) => write!(f, "el dibujo es demasiado complejo: {m}"),
            ErrorGenerar::Parametro(m) => write!(f, "parámetro inválido: {m}"),
        }
    }
}

/// Totales de lo generado.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumenGenerado {
    pub contornos: u32,
    pub agujeros: u32,
    /// Figuras donde la fresa no entra entera (quedó material).
    pub sin_alcanzar: u32,
    /// Contornos que se sueltan porque no les entra ningún puente.
    pub sin_puentes: u32,
    pub lineas: u32,
    /// Contornos donde la entrada o la salida chocaban con la pieza: van sin ellas.
    pub sin_entrada: u32,
}

/// Una función finita fuera de su dominio es un parámetro inválido de la operación.
impl From<funcion_mat::FueraDeDominio> for ErrorGenerar {
    fn from(e: funcion_mat::FueraDeDominio) -> Self {
        ErrorGenerar::Parametro(e.motivo)
    }
}

/// Escribe líneas de G-code (palabra por palabra) a la salida.
/// La trama de la máquina para un recorrido hecho en otra trama (la uv de una cara del
/// bloque): la figura no se toca; al escribir, cada eje de la figura (x, y, z) va a un eje de
/// la máquina con su signo y su corrimiento. Así lo de un canto se hace de costado desde
/// arriba (cabezal lateral): la v de la figura va a Z y la profundidad, a Y o X.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Trama {
    /// Para x, y, z de la figura: eje de la máquina (0 X, 1 Y, 2 Z), signo (±1), corrimiento.
    pub ejes: [(u8, i8, Q64); 3],
}

impl Trama {
    /// El plano de los arcos: el de los ejes de x e y de la figura (G17 XY, G18 XZ, G19 YZ).
    pub const fn plano(&self) -> &'static str {
        match self.ejes[2].0 {
            2 => "G17",
            1 => "G18",
            _ => "G19",
        }
    }
    /// ¿La normal de la figura mira al lado negativo del eje? Un arco horario visto desde la
    /// figura es antihorario visto desde la máquina (G2 ↔ G3, G41 ↔ G42).
    pub const fn espejo(&self) -> bool {
        self.ejes[2].1 < 0
    }
}

/// Los orígenes de trabajo: 1 = G54 … 6 = G59.
pub const ORIGENES: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];

/// El código del origen de trabajo `n` (1 = G54 … 6 = G59; fuera de eso, G54).
pub const fn codigo_origen(n: u8) -> &'static str {
    if n >= 1 && n <= 6 { ORIGENES[n as usize - 1] } else { ORIGENES[0] }
}

pub struct Escritor<F: FnMut(&[u8])> {
    trama: Option<Trama>,
    salida: F,
    decimales: u32,
    buf: [u8; 160],
    n: usize,
    lineas: u32,
    avance: Option<Q64>,
    /// Lo que va al principio de la próxima línea (G41 D3, G40).
    antes: [u8; 24],
    n_antes: usize,
}

impl<F: FnMut(&[u8])> Escritor<F> {
    /// Pone `t` al principio de la próxima línea que se escriba.
    pub(crate) fn antes(&mut self, t: &str) {
        let mut cambiado = [0u8; 24];
        let t = self.cambiar_lado(t, &mut cambiado);
        let n = t.len().min(self.antes.len());
        self.antes[..n].copy_from_slice(&t.as_bytes()[..n]);
        self.n_antes = n;
    }

    /// Escribe en la trama de la máquina lo que se recorre en otra (ver [`Trama`]).
    pub fn con_trama(&mut self, t: Trama) {
        self.trama = Some(t);
    }

    /// De vuelta a escribir en la trama de la figura.
    pub fn sin_trama(&mut self) {
        self.trama = None;
    }

    /// Con la trama en espejo: G2 ↔ G3 y G41 ↔ G42.
    fn cambiar_lado<'b>(&self, t: &'b str, buf: &'b mut [u8; 24]) -> &'b str {
        if !self.trama.is_some_and(|tr| tr.espejo()) {
            return t;
        }
        match t {
            "G2" => "G3",
            "G3" => "G2",
            _ if (t.starts_with("G41") || t.starts_with("G42")) && t.len() <= buf.len() => {
                buf[..t.len()].copy_from_slice(t.as_bytes());
                buf[2] = if t.as_bytes()[2] == b'1' { b'2' } else { b'1' };
                core::str::from_utf8(&buf[..t.len()]).unwrap_or(t)
            }
            _ => t,
        }
    }

    pub fn texto(&mut self, t: &str) -> &mut Self {
        let mut cambiado = [0u8; 24];
        let t = self.cambiar_lado(t, &mut cambiado);
        for &b in t.as_bytes() {
            if self.n < self.buf.len() {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
        self
    }

    pub fn palabra(&mut self, letra: char, v: Q64) -> &mut Self {
        // En otra trama: X/Y/Z (con corrimiento) e I/J/K (relativos) van a su eje de la máquina.
        let (letra, v) = match (self.trama, letra) {
            (Some(t), 'X' | 'Y' | 'Z') => {
                let (j, s, c) = t.ejes[(letra as u8 - b'X') as usize];
                ((b'X' + j) as char, if s < 0 { -v } else { v } + c)
            }
            (Some(t), 'I' | 'J' | 'K') => {
                let (j, s, _) = t.ejes[(letra as u8 - b'I') as usize];
                ((b'I' + j) as char, if s < 0 { -v } else { v })
            }
            // La R solo la escriben los ciclos de perforado: el nivel de retorno, una cota sobre
            // el eje de la herramienta (la Z de la figura).
            (Some(t), 'R') => {
                let (_, s, c) = t.ejes[2];
                ('R', if s < 0 { -v } else { v } + c)
            }
            _ => (letra, v),
        };
        let mut b = [0u8; 48];
        let mut l = [0u8; 4];
        if self.n > 0 {
            self.texto(" ");
        }
        self.texto(letra.encode_utf8(&mut l));
        let dec = self.decimales;
        let t = v.escribir_corto(dec, &mut b);
        let mut tmp = [0u8; 48];
        let n = t.len();
        tmp[..n].copy_from_slice(t.as_bytes());
        self.texto(core::str::from_utf8(&tmp[..n]).unwrap_or("0"))
    }

    /// Un número entero pegado a lo anterior, sin espacio: «O» + 1000 → «O1000», «T» + 4 → «T4».
    pub fn palabra_sin_espacio(&mut self, mut n: u32) -> &mut Self {
        let mut b = [0u8; 10];
        let mut d = b.len();
        loop {
            d -= 1;
            b[d] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        self.texto(core::str::from_utf8(&b[d..]).unwrap_or("0"))
    }

    /// Olvida la F que escribió: la próxima se escribe aunque sea la misma. Va donde el orden en
    /// que corre el programa no es el del texto (al entrar a un subprograma y al volver de él).
    pub fn olvidar_avance(&mut self) {
        self.avance = None;
    }

    /// El avance (F), solo si cambió desde el último escrito.
    pub fn avance(&mut self, f: Q64) -> &mut Self {
        if self.avance != Some(f) {
            self.avance = Some(f);
            self.palabra('F', f);
        }
        self
    }

    pub fn fin(&mut self) {
        self.texto("\n");
        if self.n_antes > 0 {
            let n = self.n_antes;
            self.n_antes = 0;
            (self.salida)(&self.antes[..n]);
            (self.salida)(b" ");
        }
        (self.salida)(&self.buf[..self.n]);
        self.n = 0;
        self.lineas += 1;
    }
}

pub fn validar(p: &ParametrosCorte) -> Result<(), ErrorGenerar> {
    if p.diametro < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el diámetro no puede ser negativo"));
    }
    if p.profundidad <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la profundidad debe ser mayor que cero"));
    }
    if p.avance <= Q64::CERO || p.avance_z <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("los avances deben ser mayores que cero"));
    }
    if p.z_seguro <= p.z_superficie {
        return Err(ErrorGenerar::Parametro("la altura segura debe estar por encima de la superficie"));
    }
    if p.z_avance.is_some_and(|z| z <= p.z_superficie || z > p.z_seguro) {
        return Err(ErrorGenerar::Parametro("el plano de avance debe estar entre el tope y el retiro"));
    }
    if p.sobremetal_pared < Q64::CERO || p.paso_z_acabado < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el sobremetal y el paso de acabado no pueden ser negativos"));
    }
    if p.pasadas.n == 0 || p.pasadas.n as usize > MAX_PASADAS_XY || p.pasadas.extra[..p.pasadas.n as usize].iter().any(|e| *e < Q64::CERO) {
        return Err(ErrorGenerar::Parametro("pasadas laterales inválidas"));
    }
    if p.pasadas_z_acabado > 0 && p.paso_z_acabado <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("las pasadas de acabado en Z necesitan un paso"));
    }
    let es = &p.entrada_salida;
    for g in [es.entrada, es.salida] {
        if g.largo_recta < Q64::CERO || g.radio_arco < Q64::CERO || g.barrido_arco < Q64::CERO || g.barrido_arco > Q64::de_entero(180) {
            return Err(ErrorGenerar::Parametro("entrada o salida inválida (el arco gira de 0 a 180°)"));
        }
    }
    if es.solape < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el solape no puede ser negativo"));
    }
    let v = &p.vaciado;
    if v.paso < Q64::CERO || v.separacion_acabado < Q64::CERO || v.helice < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el paso, la separación del acabado y la hélice no pueden ser negativos"));
    }
    if v.remecanizar < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el diámetro de la herramienta anterior no puede ser negativo"));
    }
    if v.estrategia == EstrategiaCajera::Dinamico && v.paso >= p.diametro {
        return Err(ErrorGenerar::Parametro("en el dinámico, el paso lateral tiene que ser menor que el diámetro (si no, ranura)"));
    }
    if v.remecanizar > Q64::CERO && v.remecanizar <= p.diametro {
        return Err(ErrorGenerar::Parametro("para remecanizar, la herramienta anterior tiene que ser más grande que esta"));
    }
    if v.acabados > 1 && v.separacion_acabado <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("con varias vueltas de acabado, la separación tiene que ser mayor que cero"));
    }
    if p.compensacion.con_codigos() {
        // G41/G42 arrancan en la recta de entrada y G40 anula en la de salida.
        if es.entrada.largo_recta <= Q64::CERO || es.salida.largo_recta <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("con G41/G42 la entrada y la salida necesitan una recta (ahí arranca y se anula la compensación)"));
        }
        let radio = p.diametro.mul(Q64::MEDIO);
        if p.compensacion == TipoCompensacion::Control {
            if es.entrada.largo_recta < radio || es.salida.largo_recta < radio {
                return Err(ErrorGenerar::Parametro("con compensación en el control, las rectas de entrada y salida tienen que medir al menos el radio de la fresa"));
            }
            if [es.entrada, es.salida].iter().any(|g| g.radio_arco > Q64::CERO && g.radio_arco <= radio) {
                return Err(ErrorGenerar::Parametro("con compensación en el control, los arcos de entrada y salida tienen que ser más grandes que el radio de la fresa"));
            }
        }
    }
    Ok(())
}

pub fn escritor<F: FnMut(&[u8])>(salida: F, decimales: u32) -> Escritor<F> {
    Escritor { trama: None, salida, decimales: decimales.min(6), buf: [0; 160], n: 0, lineas: 0, avance: None, antes: [0; 24], n_antes: 0 }
}

impl<F: FnMut(&[u8])> Escritor<F> {
    /// `origen`: el origen de trabajo, 1 = G54 … 6 = G59 (fuera de eso, G54).
    pub fn encabezado(&mut self, z_seguro: Q64, origen: u8) {
        self.texto("%").fin();
        self.texto("(generado por RustGraph CAM)").fin();
        let plano = self.trama.map_or("G17", |t| t.plano());
        self.texto("G21 G90 ").texto(plano).texto(" ").texto(codigo_origen(origen)).fin();
        self.texto("G0").palabra('Z', z_seguro).fin();
    }

    /// Una línea que escribió el usuario (el texto en el programa de una operación), tal cual.
    /// Puede cambiar el avance: después se vuelve a escribir el F.
    pub fn linea_del_usuario(&mut self, t: &str) {
        let t = t.trim();
        if t.is_empty() {
            return;
        }
        for &b in t.as_bytes() {
            if self.n < self.buf.len() {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
        self.fin();
        self.avance = None;
    }

    /// Comentario libre (los paréntesis internos se cambian por guiones).
    pub fn comentario(&mut self, t: &str) {
        self.texto("(");
        for c in t.chars() {
            let mut b = [0u8; 4];
            self.texto(if c == '(' || c == ')' { "-" } else { c.encode_utf8(&mut b) });
        }
        self.texto(")").fin();
    }

    /// Cambio de herramienta (si hay) y husillo.
    pub fn herramienta(&mut self, p: &ParametrosCorte) {
        self.cambio(p);
        self.husillo(p);
    }

    /// Cambio de herramienta en un centro de mecanizado: el cambio (el M6 del control lleva la
    /// herramienta a donde se cambia: las coordenadas de la máquina son del CNC), la herramienta
    /// `siguiente` preparada en el almacén (si hay), el largo de la que entró (G43 H = su T: el
    /// largo lo mide el taller y lo guarda el control) y el husillo.
    pub fn herramienta_con_almacen(&mut self, p: &ParametrosCorte, siguiente: Option<u32>) {
        self.cambio(p);
        if let Some(s) = siguiente {
            self.palabra_t(s);
        }
        if let Some((t, _)) = p.herramienta {
            self.texto("G43");
            let mut b = [0u8; 12];
            let n = codigo_g::trayectoria::escribir_entero(t, &mut b);
            self.texto(" H").texto(core::str::from_utf8(&b[..n]).unwrap_or("0")).fin();
        }
        self.husillo(p);
    }

    /// Una línea con solo la T: el almacén la prepara mientras trabaja la otra.
    fn palabra_t(&mut self, t: u32) {
        let mut b = [0u8; 12];
        let n = codigo_g::trayectoria::escribir_entero(t, &mut b);
        self.texto("T").texto(core::str::from_utf8(&b[..n]).unwrap_or("0")).fin();
    }

    /// El final de un programa con largos (G43): sin largo.
    pub fn fin_con_almacen(&mut self) {
        self.texto("G49").fin();
    }

    /// El comentario con la herramienta y el cambio (T M6), si hay herramienta.
    fn cambio(&mut self, p: &ParametrosCorte) {
        if let Some((t, nombre)) = p.herramienta {
            let mut b = [0u8; 12];
            let n = codigo_g::trayectoria::escribir_entero(t, &mut b);
            let num = core::str::from_utf8(&b[..n]).unwrap_or("0");
            let mut linea = [0u8; 96];
            let mut k = 0;
            let (guion, comentario) = if p.comentario_herramienta.esta_en_blanco() { ("", "") } else { (" - ", p.comentario_herramienta.como_str()) };
            for parte in ["T", num, " ", nombre.como_str(), guion, comentario] {
                let bytes = parte.as_bytes();
                let m = bytes.len().min(linea.len() - k);
                linea[k..k + m].copy_from_slice(&bytes[..m]);
                k += m;
            }
            // Corte en límite de carácter.
            while k > 0 && core::str::from_utf8(&linea[..k]).is_err() {
                k -= 1;
            }
            self.comentario(core::str::from_utf8(&linea[..k]).unwrap_or(""));
            self.texto("T").texto(num).texto(" M6").fin();
        }
    }

    fn husillo(&mut self, p: &ParametrosCorte) {
        self.texto("M3").palabra('S', Q64::de_entero(p.rpm as i64)).fin();
    }

    pub fn pie(&mut self) {
        self.texto("M5").fin();
        self.texto("M30").fin();
        self.texto("%").fin();
    }

    pub fn lineas(&self) -> u32 {
        self.lineas
    }
}

/// Lo que hizo una operación 2,5D.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Cortado {
    pub contornos: u32,
    pub agujeros: u32,
    /// Figuras donde la fresa no entra entera (quedó material).
    pub sin_alcanzar: u32,
    /// Contornos que se sueltan porque no les entra ningún puente.
    pub sin_puentes: u32,
    /// Contornos donde la entrada o la salida chocaban con la pieza: van sin ellas.
    pub sin_entrada: u32,
}

const CAMINO_LLENO: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("un contorno tiene demasiados tramos");
const FILA_LLENA: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("el vaciado tiene demasiados tramos por fila");

/// Retiro de viruta al perforar: a cuánto sobre la superficie sube la broca
/// entre pasos, y a cuánto del fondo ya hecho vuelve en rápido (mm).

/// Hasta dónde se baja derecho: con rampa, hasta donde ya no hay material.
fn bajar_hasta(za: Q64, zb: Q64, p: &ParametrosCorte) -> Q64 {
    if p.rampa { za } else { zb }
}

fn no_cabe(tramo: &[Elemento]) -> ErrorGenerar {
    ErrorGenerar::Offset(ErrorOffset::HerramientaNoCabe { entidad: tramo.first().map_or(0, |e| e.entidad) })
}

/// Corta: perfora los puntos y recorre los contornos (sin encabezado ni pie).
#[inline(never)]
pub fn cortar<F: FnMut(&[u8])>(
    elementos: &mut [Elemento],
    contornos: &mut [Contorno],
    puntos: &[Punto2],
    p: &ParametrosCorte,
    w: &mut Escritor<F>,
) -> Result<Cortado, ErrorGenerar> {
    let mut r = Cortado::default();
    // Agujeros primero (puntos sueltos), en vertical: picoteo con retiro de viruta.
    r.agujeros += crate::perforado::picoteo_con_retiro(puntos, p, w)?;
    if elementos.is_empty() {
        return Ok(r);
    }
    let nc = encadenar(elementos, contornos, TOLERANCIA_UNION);
    if nc > contornos.len() {
        return Err(ErrorGenerar::DemasiadosContornos { necesarios: nc });
    }
    let contornos = &mut contornos[..nc];
    anidar(elementos, contornos);
    let lado_de = |c: &Contorno| match (p.lado, c.profundidad % 2 == 1) {
        // Un contorno anidado un número impar de veces es un agujero del
        // material: se corta del otro lado.
        (Lado::Exterior, true) => Lado::Interior,
        (Lado::Interior, true) => Lado::Exterior,
        (l, _) => l,
    };
    if p.lado != Lado::Centro {
        for c in contornos.iter().filter(|c| c.cerrado) {
            let tramo = &mut elementos[c.ini as usize..(c.ini + c.n) as usize];
            // Concordante: por fuera en sentido horario, por dentro antihorario.
            let quiero_antihorario = (lado_de(c) == Lado::Interior) == (p.sentido == Sentido::Concordante);
            if (area(tramo) > Q64::CERO) != quiero_antihorario {
                invertir(tramo);
            }
        }
    }
    let (elementos, contornos): (&[Elemento], &[Contorno]) = (elementos, contornos);
    let indice = Indice::nuevo(elementos);
    let bordes = Bordes { elementos, contornos, elegidos: None, indice: &indice };
    // Con esa orientación el lado a cortar queda siempre a la izquierda
    // (concordante) o a la derecha (convencional).
    let radio = p.diametro.mul(Q64::MEDIO);
    let d = if p.sentido == Sentido::Concordante { radio } else { -radio };
    let suelta = p.puentes > 0 && p.espesor > Q64::CERO && p.profundidad >= p.espesor - Q64::de_fraccion(1, 10_000);
    let mut camino = Camino::nuevo();

    // Contornos: de los más anidados al exterior.
    let max_prof = contornos.iter().map(|c| c.profundidad).max().unwrap_or(0);
    for prof in (0..=max_prof).rev() {
        for c in contornos.iter().filter(|c| c.profundidad == prof) {
            let tramo = &elementos[c.ini as usize..(c.ini + c.n) as usize];
            let perimetro = crate::cadena::largo_camino(tramo);
            let mut sin_puentes = 0;
            let mut sin_entrada = 0;
            let mut guia_imposible = false;
            let guias = p.entrada_salida.activa() && p.lado != Lado::Centro && c.cerrado && radio > Q64::CERO;
            // Cada cadena la recorre el tensor (cadena.rs): las de la pieza tal cual y las
            // compensadas (el offset de `recorte`). Todo en Q64.
            let mut hacer = |cad: Cadena, p: &ParametrosCorte, ultima: bool| -> Result<(), ErrorGenerar> {
                let largo = cad.largo();
                // Los puentes van en lo que se suelta, no alrededor de las islas;
                // un contorno en varios bloques se los reparte según el largo.
                let mut puentes = None;
                if ultima && suelta && c.cerrado && c.profundidad % 2 == 0 {
                    let parte = if cad.cerrada() { Q64::UNO } else { (largo / perimetro.max(Q64::de_fraccion(1, 1_000_000))).min(Q64::UNO) };
                    let v = Q64::de_entero(p.puentes as i64).mul(parte) - Q64::de_fraccion(1, 100);
                    let cuantos = (-(-v).piso()).max(1).min(p.puentes as i64) as u8;
                    puentes = crate::cadena::Puentes::repartir(cuantos, largo, p.diametro.mul(Q64::MEDIO), p.espesor - p.z_superficie);
                    if puentes.is_none() {
                        sin_puentes += 1;
                    }
                }
                let cad = cad.con_puentes(puentes);
                // Entrada y salida: del lado de lo que se descarta, achicándolas si
                // chocan; si ni así entran, ese contorno va sin ellas (y se avisa).
                if guias {
                    let es = &p.entrada_salida;
                    let lado = if d > Q64::CERO { Q64::UNO } else { -Q64::UNO };
                    let r = p.diametro.mul(Q64::MEDIO);
                    let s_fin = if cad.cerrada() { es.solape.min(largo) } else { largo };
                    let ((pa, da), (pb, db)) = (cad.punto_y_direccion(Q64::CERO), cad.punto_y_direccion(s_fin));

                    // Con códigos: G41/G42 en la recta de entrada, G40 en la de salida.
                    let mut codigo: TextoCorto = TextoCorto::nuevo();
                    if p.compensacion.con_codigos() {
                        let izquierda = (lado > Q64::CERO) != (p.compensacion == TipoCompensacion::DesgasteInverso);
                        codigo.poner(if izquierda { "G41 D" } else { "G42 D" });
                        codigo.numero(p.herramienta.map_or(1, |h| h.0));
                    }
                    // Se revisa lo que de verdad recorre la fresa: en la computadora, la
                    // guía tal cual; en el control, la guía que el control corre el radio
                    // (recta desplazada, arco de radio R·e − r con el mismo centro); sin
                    // compensar no hay nada que revisar (el centro va sobre la línea).
                    let probar = |e: Q64| -> Option<(Guias, Guias)> {
                        let (ge, gs) = (Guias::nueva(pa, da, lado, &es.entrada, true, e), Guias::nueva(pb, db, lado, &es.salida, false, e));
                        let ok = match p.compensacion {
                            TipoCompensacion::Sin => true,
                            TipoCompensacion::Control => {
                                let corrida = |g: &Guia| -> Option<Guia> {
                                    let (l, r_arco) = (g.largo_recta.mul(e), g.radio_arco.mul(e));
                                    let hay_arco = g.radio_arco > Q64::CERO && g.barrido_arco > Q64::CERO;
                                    (l >= r && (!hay_arco || r_arco > r)).then(|| Guia { largo_recta: l, radio_arco: if hay_arco { r_arco - r } else { Q64::CERO }, ..*g })
                                };
                                let afuera = |q: Punto2, dir: Punto2| q + dir.izquierda().escalar(lado.mul(r));
                                match (corrida(&es.entrada), corrida(&es.salida)) {
                                    (Some(ce), Some(cs)) => Guias::nueva(afuera(pa, da), da, lado, &ce, true, Q64::UNO).libre(&bordes, r) && Guias::nueva(afuera(pb, db), db, lado, &cs, false, Q64::UNO).libre(&bordes, r),
                                    _ => false,
                                }
                            }
                            _ => ge.libre(&bordes, r) && gs.libre(&bordes, r),
                        };
                        ok.then_some((ge, gs))
                    };
                    let escalas = [Q64::UNO, Q64::MEDIO, Q64::de_fraccion(1, 4), Q64::de_fraccion(1, 8)];
                    match escalas.into_iter().find_map(probar) {
                        Some((ge, gs)) => {
                            for (_, zb) in niveles(p) {
                                let mut q = crate::cadena::ir(ge.inicio(pa), zb, p, w);
                                ge.escribir(zb, &mut q, p, w, codigo.como_str());
                                cad.vuelta(zb, &mut q, p, w)?;
                                if cad.cerrada() {
                                    cad.hasta(s_fin, zb, &mut q, p, w)?;
                                }
                                gs.escribir(zb, &mut q, p, w, if codigo.como_str().is_empty() { "" } else { "G40" });
                            }
                            w.texto("G0").palabra('Z', p.z_seguro).fin();
                            return Ok(());
                        }
                        None if p.compensacion.con_codigos() => {
                            // Con G41/G42 no se puede ir sin entrada: es un error (se avisa al salir).
                            guia_imposible = true;
                            return Ok(());
                        }
                        None => sin_entrada += 1,
                    }
                }
                cad.cortar(p, w)
            };
            if c.cerrado && p.lado != Lado::Centro && radio > Q64::CERO {
                // Pasadas laterales, de la más lejana a la del borde. Las que no
                // entran (agujeros chicos) se saltean; la última tiene que entrar.
                let n = p.pasadas.n as usize;
                let geometria = p.compensacion.sobre_geometria();
                for k in 0..n {
                    let extra = p.pasadas.extra[k] + p.sobremetal_pared;
                    let ultima = k == n - 1;
                    if geometria && extra == Q64::CERO {
                        // Sobre la línea del dibujo (el control corre el radio, o va sin compensar).
                        if let Some(cad) = Cadena::nueva(Figuras::Pieza(tramo), true, None) {
                            hacer(cad, p, ultima)?;
                        }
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
                                if let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado, None) {
                                    if error.is_none() {
                                        error = hacer(cad, &pk, ultima).err();
                                    }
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
                // Sobre la línea: el tensor recorre la cadena de la pieza (cadena.rs).
                let mut puentes = None;
                if suelta && c.cerrado && c.profundidad % 2 == 0 {
                    puentes = crate::cadena::Puentes::repartir(p.puentes, perimetro, p.diametro.mul(Q64::MEDIO), p.espesor - p.z_superficie);
                    if puentes.is_none() {
                        sin_puentes += 1;
                    }
                }
                crate::cadena::sobre_linea(tramo, c.cerrado, puentes, p, w)?;
            }
            r.sin_puentes += sin_puentes;
            r.sin_entrada += sin_entrada;
            if guia_imposible {
                return Err(ErrorGenerar::Parametro("la entrada o la salida chocan con la pieza y con G41/G42 no se puede ir sin ellas: achicalas"));
            }
            r.contornos += 1;
        }
    }
    Ok(r)
}

// ── Vaciado ──────────────────────────────────────────────────────────

/// Paso lateral del vaciado, como fracción del diámetro de la fresa (0,45).
/// (En Q32 era 1_932_735_283 · 2⁻³² = 0,44999999995: las filas quedaban 3·10⁻¹¹ cortas cada una
/// y los empates de la escritura caían del lado equivocado.)
pub const PASO_LATERAL: Q64 = Q64::de_fraccion(45, 100);
/// Tramos que faltan en un remecanizado, como mucho (por región).
const MAX_TRAMOS_RESTO: usize = 512;
/// Vueltas de una espiral, como mucho (una cajera de 2 m con fresa de 1 mm entra).
const MAX_VUELTAS_ESPIRAL: usize = 4096;
/// Palabras del conjunto de anillos de una región: un bit por cada contorno posible.
const PALABRAS_REGION: usize = (1 << 16) / 64;

/// Vacía (rebaja) el interior de los contornos cerrados hasta la profundidad:
/// en cada pasada de Z, barrido en zigzag por donde la fresa no muerde y
/// después una vuelta por el borde y alrededor de las islas (los contornos
/// que quedan adentro, que se respetan).
#[inline(never)]
pub fn vaciar<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    let nc = encadenar(elementos, contornos, TOLERANCIA_UNION);
    if nc > contornos.len() {
        return Err(ErrorGenerar::DemasiadosContornos { necesarios: nc });
    }
    if nc > PALABRAS_REGION * 64 {
        return Err(ErrorGenerar::DemasiadoComplejo("el vaciado tiene demasiados contornos"));
    }
    let contornos = &mut contornos[..nc];
    anidar(elementos, contornos);
    // Orientación de cada anillo según el lado y el sentido (como en `cortar`):
    // el borde es un corte por dentro, las islas por fuera.
    let concordante = p.sentido == Sentido::Concordante;
    for c in contornos.iter().filter(|c| c.cerrado) {
        let tramo = &mut elementos[c.ini as usize..(c.ini + c.n) as usize];
        let interior = c.profundidad % 2 == 0;
        let quiero_antihorario = interior == concordante;
        if (area(tramo) > Q64::CERO) != quiero_antihorario {
            invertir(tramo);
        }
    }
    let (elementos, contornos): (&[Elemento], &[Contorno]) = (elementos, contornos);
    let radio = p.diametro.mul(Q64::MEDIO);
    let d = if concordante { radio } else { -radio };
    // Sin material que mande, la de fábrica va en zigzag.
    let ov = &OpcionesVaciado { estrategia: p.vaciado.estrategia.para(false), ..p.vaciado };
    let minimo = Q64::de_fraccion(1, 100);
    // Dinámico: las mismas vueltas de la figura que la espiral, con el paso chico que da el
    // enganche controlado (ae; 15 % del diámetro si no se pide otro), de adentro hacia afuera.
    let dinamico = ov.estrategia == EstrategiaCajera::Dinamico && ov.remecanizar <= Q64::CERO;
    let paso_de_fabrica = if dinamico { p.diametro.mul(Q64::de_fraccion(15, 100)) } else { p.diametro.mul(PASO_LATERAL) };
    let paso = if ov.paso > Q64::CERO { ov.paso } else { paso_de_fabrica }.max(minimo);
    let espiral = ov.estrategia == EstrategiaCajera::Espiral || dinamico;
    let de_adentro = ov.de_adentro || dinamico;
    // Lo que deja el zigzag contra el borde: el sobremetal y lugar para las vueltas de acabado.
    let sobremetal = p.sobremetal_pared;
    let extra_acabado = ov.separacion_acabado * Q64::de_entero(ov.acabados.saturating_sub(1) as i64);
    let despeje = if sobremetal == Q64::CERO && extra_acabado == Q64::CERO { radio } else { radio + sobremetal + extra_acabado };
    let mut r = Cortado::default();
    let mut camino = Camino::nuevo();
    let indice = Indice::nuevo(elementos);
    let mut anillos = [0u64; PALABRAS_REGION];
    let palabras = nc.div_ceil(64);
    // Los cerrados que quedan adentro de una cajera abierta son sus islas (y lo que haya
    // adentro de ellas): van con ella, no como cajeras propias. Cada uno, de la primera
    // abierta que lo encierra.
    let mut de_abierta = [0u64; PALABRAS_REGION];
    let mut cierres = 0usize;
    for ci in contornos.iter().filter(|c| !c.cerrado) {
        let cadena = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
        let cierre = cierre_abierta(cadena, p)?;
        cierres += 1;
        for (j, cj) in contornos.iter().enumerate() {
            if cj.cerrado && de_abierta[j / 64] >> (j % 64) & 1 == 0 && dentro_de_abierta(cadena, &cierre, elementos[cj.ini as usize].figura.inicio()) {
                de_abierta[j / 64] |= 1 << (j % 64);
            }
        }
    }
    for i in 0..nc {
        let ci = contornos[i];
        if !ci.cerrado {
            // Cajera abierta: se cierra del lado abierto, corrido hacia afuera, y se vacía con
            // sus islas.
            let c = cajera_abierta(i, elementos, contornos, &de_abierta, p, w)?;
            r.contornos += c.contornos;
            r.sin_alcanzar += c.sin_alcanzar;
            continue;
        }
        if cierres > 0 && de_abierta[i / 64] >> (i % 64) & 1 == 1 {
            continue;
        }
        if ci.profundidad % 2 == 1 {
            continue;
        }
        let borde = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
        // El borde y sus islas: los cerrados del nivel siguiente que están adentro.
        anillos[..palabras].fill(0);
        anillos[i / 64] |= 1 << (i % 64);
        for (j, cj) in contornos.iter().enumerate() {
            if cj.cerrado && cj.profundidad == ci.profundidad + 1 && contiene(borde, elementos[cj.ini as usize].figura.inicio()) {
                anillos[j / 64] |= 1 << (j % 64);
            }
        }
        let anillos = &anillos[..palabras];
        let anillo = |j: usize| anillos[j / 64] >> (j % 64) & 1 == 1;
        let tramo_de = |j: usize| {
            let cj = contornos[j];
            &elementos[cj.ini as usize..(cj.ini + cj.n) as usize]
        };
        let bordes = Bordes { elementos, contornos, elegidos: Some(anillos), indice: &indice };
        // Las filas van en el marco girado por el ángulo; el dibujo no se toca.
        let giro = if espiral { Giro::NINGUNO } else { Giro::de_grados(ov.angulo) };
        let (mut xmin, mut xmax) = (Q64::MAX, Q64::MIN);
        let (mut ymin, mut ymax) = (Q64::MAX, Q64::MIN);
        for e in borde {
            cuerdas(&e.figura, &mut |a: Punto2, b: Punto2| {
                let (a, b) = (giro.al_marco(a), giro.al_marco(b));
                xmin = xmin.min(a.x).min(b.x);
                xmax = xmax.max(a.x).max(b.x);
                ymin = ymin.min(a.y).min(b.y);
                ymax = ymax.max(a.y).max(b.y);
            });
        }
        let (ymin, ymax) = (ymin + despeje, ymax - despeje);
        // Espiral: el paso no pasa de 0,95·r (así ninguna franja queda sin barrer) y, si
        // hay vueltas de acabado, la primera va un paso más adentro (no repite la del borde).
        let paso_espiral = paso.min(radio.mul(Q64::de_fraccion(95, 100))).max(minimo);
        let d0_espiral = despeje + if ov.acabados > 0 { paso_espiral } else { Q64::CERO };
        let lado = if d > Q64::CERO { Q64::UNO } else { -Q64::UNO };
        let mut n_vueltas = 0usize;
        if espiral {
            loop {
                let dist = d0_espiral + paso_espiral * Q64::de_entero(n_vueltas as i64);
                let mut hay = false;
                for j in (0..nc).filter(|&j| anillo(j)) {
                    camino
                        .compensado(tramo_de(j), &bordes, lado.mul(dist), &mut |cm: &Camino| hay |= (0..cm.n_cadenas).any(|k| Cadena::nueva(Figuras::Camino(cm.cadena(k)), false, None).is_some()))
                        .map_err(|_| CAMINO_LLENO)?;
                }
                if !hay || n_vueltas >= MAX_VUELTAS_ESPIRAL {
                    break;
                }
                n_vueltas += 1;
            }
        }
        // Remecanizado: solo lo que la herramienta anterior no alcanzó. En cada nivel se
        // juntan los tramos que faltan de todas las vueltas y se recorren del más cercano
        // al más cercano, enlazando sin levantar cuando se puede.
        if ov.remecanizar > Q64::CERO {
            let r1 = ov.remecanizar.mul(Q64::MEDIO);
            let paso_r = paso.min(radio.mul(Q64::de_fraccion(95, 100))).max(minimo);
            // Los tramos que faltan: (vuelta k, anillo j, bloque, cadena, desde, hasta, punto de entrada).
            let mut faltan = [(0usize, 0usize, 0usize, 0usize, Q64::CERO, Q64::CERO, Punto2::ORIGEN); MAX_TRAMOS_RESTO];
            let mut nf = 0usize;
            let mut k = 0usize;
            loop {
                let dist = radio + sobremetal + paso_r * Q64::de_entero(k as i64);
                if dist >= r1 || k >= MAX_VUELTAS_ESPIRAL {
                    break;
                }
                let mut hubo = false;
                for j in (0..nc).filter(|&j| anillo(j)) {
                    let mut bloque = 0usize;
                    let mut hacer = |camino: &Camino| {
                        for kk in 0..camino.n_cadenas {
                            let rec = camino.cadena(kk);
                            let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado, None) else { continue };
                            let largo = cad.largo();
                            hubo = true;
                            // ¿Ya lo limpió la anterior? Sí, si el punto corrido hacia adentro
                            // R₁ − d es un lugar libre para ella.
                            let falta = |s: Q64| {
                                let (q, u) = cad.punto_y_direccion(s);
                                let c = q + u.izquierda().escalar(lado.mul(r1 - dist));
                                !bordes.libre(c, c, r1 - Q64::de_fraccion(2, 100))
                            };
                            let h = radio.mul(Q64::MEDIO).clamp(Q64::de_fraccion(5, 100), Q64::MEDIO);
                            let ns = (-(-(largo / h)).piso()).max(1);
                            let mut tramos = [(Q64::CERO, Q64::CERO); 64];
                            let mut nt = 0;
                            let mut desde: Option<Q64> = None;
                            for i in 0..=ns {
                                let s = (h * Q64::de_entero(i)).min(largo);
                                match (falta(s), desde) {
                                    (true, None) => desde = Some(s),
                                    (false, Some(s0)) => {
                                        if nt < tramos.len() {
                                            tramos[nt] = (s0, s);
                                            nt += 1;
                                        }
                                        desde = None;
                                    }
                                    _ => {}
                                }
                            }
                            if let (Some(s0), true) = (desde, nt < tramos.len()) {
                                tramos[nt] = (s0, largo);
                                nt += 1;
                            }
                            // En una vuelta cerrada, el tramo que termina en el final y el que
                            // empieza en el principio son uno solo (cruza la costura).
                            let cerrada = cad.cerrada();
                            if cerrada && nt > 1 && tramos[0].0 <= Q64(4 << 32) && tramos[nt - 1].1 >= largo - Q64(4 << 32) {
                                tramos[0] = (tramos[nt - 1].0, tramos[0].1 + largo);
                                nt -= 1;
                            }
                            for &(s0, s1) in &tramos[..nt] {
                                // Un radio más de cada lado, para entrar y salir prolijo.
                                let (a, b) = if cerrada { (s0 - radio, s1 + radio) } else { ((s0 - radio).max(Q64::CERO), (s1 + radio).min(largo)) };
                                let (a, b) = if cerrada && b - a >= largo { (Q64::CERO, largo) } else { (a, b) };
                                let a = if a < Q64::CERO { a + largo } else { a };
                                let b = if b < a { b + largo } else { b };
                                if b - a < Q64::de_fraccion(1, 1000) || nf == faltan.len() {
                                    continue;
                                }
                                let (q0, _) = cad.punto_y_direccion(a);
                                faltan[nf] = (k, j, bloque, kk, a, b, q0);
                                nf += 1;
                            }
                        }
                        bloque += 1;
                    };
                    camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                }
                if !hubo {
                    break;
                }
                k += 1;
            }
            if nf == faltan.len() {
                return Err(ErrorGenerar::DemasiadoComplejo("el remecanizado tiene demasiados tramos"));
            }
            // La distancia al cuadrado en 256 bits (la de crudos Q64 no entra en i128).
            let lejos2 = |a: Punto2, b: Punto2| {
                let (dx, dy) = ((a.x - b.x).0, (a.y - b.y).0);
                Ancho::mul(dx, dx) + Ancho::mul(dy, dy)
            };
            for (za, zb) in niveles(p) {
                let mut hecho = [false; MAX_TRAMOS_RESTO];
                let mut punta: Option<Punta> = None;
                for _ in 0..nf {
                    // El más cercano a donde quedó la fresa (al principio, el primero).
                    let desde = punta.map_or(faltan[0].6, |q| q.p);
                    let Some(e) = (0..nf).filter(|&e| !hecho[e]).min_by_key(|&x| lejos2(faltan[x].6, desde)) else { break };
                    hecho[e] = true;
                    let (k, j, bloque, kk, a, b, q0) = faltan[e];
                    let dist = radio + sobremetal + paso_r * Q64::de_entero(k as i64);
                    let mut n_bloque = 0usize;
                    let mut error = None;
                    let mut hacer = |camino: &Camino| {
                        if n_bloque == bloque && kk < camino.n_cadenas {
                            let rec = camino.cadena(kk);
                            if let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado, None) {
                                let enlace = ((r1 + radio) * Q64::de_entero(2) + paso_r).max(Q64::CERO);
                                let hecho_tramo = match punta.as_mut() {
                                    // Dentro del mismo rincón (a lo sumo 2·(R₁ + r) + p) y libre de la
                                    // pieza: se enlaza sin levantar y el tramo va plano.
                                    Some(q) if lejos2(q0, q.p) <= Ancho::mul(enlace.0, enlace.0) && bordes.libre(q.p, q0, radio) => {
                                        recta(q0, q, p, w);
                                        cad.tramo_cerrado(a, b, zb, zb, q, p, w)
                                    }
                                    _ => {
                                        let mut q = ir(q0, bajar_hasta(za, zb, p), p, w);
                                        let hecho_tramo = cad.tramo_cerrado(a, b, za, zb, &mut q, p, w);
                                        punta = Some(q);
                                        hecho_tramo
                                    }
                                };
                                if error.is_none() {
                                    error = hecho_tramo.err();
                                }
                            }
                        }
                        n_bloque += 1;
                    };
                    camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                    if let Some(e) = error {
                        return Err(e);
                    }
                }
                w.texto("G0").palabra('Z', p.z_seguro).fin();
            }
            r.contornos += 1;
            continue;
        }
        let mut primer_nivel = true;
        let mut niveles_cajera = niveles(p).peekable();
        while let Some((za, zb)) = niveles_cajera.next() {
            let ultimo_nivel = niveles_cajera.peek().is_none();
            let mut cortado = false;
            // Entrada en hélice si entra (se achica); si no, en rampa.
            let helice_en = |a: Punto2, u: Punto2| -> Option<Helice> {
                if ov.helice <= Q64::CERO || za - zb <= Q64::de_fraccion(1, 1_000_000) {
                    return None;
                }
                [Q64::UNO, Q64::MEDIO, Q64::de_fraccion(1, 4)]
                    .into_iter()
                    .map(|e| ov.helice.mul(e))
                    .find(|&rh| Helice::nueva(a, u, rh, concordante).libre(&bordes, radio + sobremetal))
                    .map(|rh| Helice::nueva(a, u, rh, concordante))
            };
            if espiral {
                // Vueltas paralelas al borde y a las islas, de adentro hacia afuera (o al revés).
                let mut punta: Option<Punta> = None;
                let orden: &mut dyn Iterator<Item = usize> = if de_adentro { &mut (0..n_vueltas).rev() } else { &mut (0..n_vueltas) };
                let cerca = paso_espiral * Q64::de_entero(2) + minimo;
                for k in orden {
                    let dist = d0_espiral + paso_espiral * Q64::de_entero(k as i64);
                    for j in (0..nc).filter(|&j| anillo(j)) {
                        let mut error = None;
                        let mut hacer = |camino: &Camino| {
                            for kk in 0..camino.n_cadenas {
                                let rec = camino.cadena(kk);
                                let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado, None) else { continue };
                                let a = cad.inicio();
                                let hecha = match punta.as_mut() {
                                    // Cerca y libre: se enlaza sin levantar y la vuelta va plana.
                                    Some(q) if (a - q.p).longitud() <= cerca && bordes.libre(q.p, a, radio) => {
                                        recta(a, q, p, w);
                                        cad.pasada(zb, zb, q, p, w)
                                    }
                                    _ => {
                                        let (_, u) = cad.punto_y_direccion(Q64::CERO);
                                        let helice = helice_en(a, u);
                                        let mut q = match helice {
                                            Some(h) => h.bajar(za, zb, p, w),
                                            None => ir(a, bajar_hasta(za, zb, p), p, w),
                                        };
                                        let za_v = if helice.is_some() { zb } else { za };
                                        let hecha = cad.pasada(za_v, zb, &mut q, p, w).and_then(|_| cad.rematar(za_v, zb, &mut q, p, w));
                                        punta = Some(q);
                                        hecha
                                    }
                                };
                                if error.is_none() {
                                    error = hecha.err();
                                }
                                cortado = true;
                            }
                        };
                        camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                        if let Some(e) = error {
                            return Err(e);
                        }
                    }
                }
            } else {
                // Zigzag.
                let mut punta: Option<Punta> = None;
                let mut y = ymin + paso.mul(Q64::MEDIO).min((ymax - ymin).mul(Q64::MEDIO).max(Q64::CERO));
                // Un sentido: todas las filas para el mismo lado (concordante hacia +X).
                let un_sentido = ov.estrategia == EstrategiaCajera::UnSentido;
                let mut adelante = !un_sentido || concordante;
                let mut error = None;
                while y < ymax {
                    fila(&bordes, giro, y, despeje, (xmin - Q64::UNO, xmax + Q64::UNO), adelante, &mut |x0, x1| {
                        if (x1 - x0).abs() < Q64::de_fraccion(2, 1000) {
                            return;
                        }
                        let (a, b) = (giro.al_dibujo(Punto2::new(x0, y)), giro.al_dibujo(Punto2::new(x1, y)));
                        match punta.as_mut() {
                            Some(q) if !un_sentido && y - giro.al_marco(q.p).y <= paso + Q64::de_fraccion(1, 1000) && bordes.libre(q.p, a, radio) => {
                                recta(a, q, p, w);
                                recta(b, q, p, w);
                            }
                            _ => {
                                let una = [Figura::Linea { a, b }];
                                let helice = helice_en(a, (b - a).normalizar());
                                let mut q = match helice {
                                    Some(h) => h.bajar(za, zb, p, w),
                                    None => ir(a, bajar_hasta(za, zb, p), p, w),
                                };
                                let za_fila = if helice.is_some() { zb } else { za };
                                if let Some(cad) = Cadena::nueva(Figuras::Lista(&una), false, None) {
                                    let hecha = cad.pasada(za_fila, zb, &mut q, p, w);
                                    if error.is_none() {
                                        error = hecha.err();
                                    }
                                }
                                punta = Some(q);
                            }
                        }
                        cortado = true;
                    })
                    .map_err(|_| FILA_LLENA)?;
                    if let Some(e) = error.take() {
                        return Err(e);
                    }
                    y += paso;
                    if !un_sentido {
                        adelante = !adelante;
                    }
                }
            }
            // Terminación: el borde y las islas, de la vuelta más lejana a la del borde.
            // «Solo al fondo»: una vez, al final, de arriba a toda la profundidad.
            let n_acabados = ov.acabados as usize;
            let hay_acabado = ov.acabados > 0 && (!ov.acabado_solo_al_fondo || ultimo_nivel);
            let (za_ac, zb_ac) = if ov.acabado_solo_al_fondo { (p.z_superficie, zb) } else { (za, zb) };
            for k in (0..n_acabados).rev().filter(|_| hay_acabado) {
                let extra = sobremetal + ov.separacion_acabado * Q64::de_entero(k as i64);
                let dk = if extra == Q64::CERO { d } else if d > Q64::CERO { d + extra } else { d - extra };
                for j in (0..nc).filter(|&j| anillo(j)) {
                    let mut error = None;
                    let mut hacer = |camino: &Camino| {
                        for kk in 0..camino.n_cadenas {
                            let rec = camino.cadena(kk);
                            let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado, None) else { continue };
                            let mut q = ir(cad.inicio(), bajar_hasta(za_ac, zb_ac, p), p, w);
                            let hecha = cad.pasada(za_ac, zb_ac, &mut q, p, w).and_then(|_| cad.rematar(za_ac, zb_ac, &mut q, p, w));
                            if error.is_none() {
                                error = hecha.err();
                            }
                            cortado = true;
                        }
                    };
                    let (faltan, _) = camino.compensado(tramo_de(j), &bordes, dk, &mut hacer).map_err(|_| CAMINO_LLENO)?;
                    if let Some(e) = error {
                        return Err(e);
                    }
                    if primer_nivel && k == 0 {
                        r.sin_alcanzar += faltan;
                    }
                }
            }
            if !cortado {
                return Err(no_cabe(borde));
            }
            w.texto("G0").palabra('Z', p.z_seguro).fin();
            primer_nivel = false;
        }
        r.contornos += 1;
    }
    Ok(r)
}

/// Elementos que entran en una cajera abierta (la cadena más el cierre).
const MAX_CAJERA_ABIERTA: usize = 1024;

/// Cajera abierta: la cadena va de A a B y el lado abierto es AB. Se cierra con
/// B → B′ → A′ → A, corridos e = r + solape hacia el lado contrario a la cadena, así la
/// fresa pasa el borde abierto. Devuelve esos tres tramos.
fn cierre_abierta(cadena: &[Elemento], p: &ParametrosCorte) -> Result<[Elemento; 3], ErrorGenerar> {
    let (a, b) = (cadena[0].figura.inicio(), cadena[cadena.len() - 1].figura.fin());
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let largo = (dx * dx + dy * dy).raiz();
    if largo <= Q64::de_fraccion(1, 1000) {
        return Err(ErrorGenerar::Parametro("una cadena abierta en una cajera tiene que tener los extremos separados (el lado abierto)"));
    }
    // Normal de AB hacia afuera: del lado contrario al promedio de los puntos de la cadena.
    let mut n = (-dy / largo, dx / largo);
    let (mut sx, mut sy) = (Q64::CERO, Q64::CERO);
    for e in cadena {
        let q = e.figura.fin();
        sx += q.x - a.x;
        sy += q.y - a.y;
    }
    if sx * n.0 + sy * n.1 > Q64::CERO {
        n = (-n.0, -n.1);
    }
    let r = p.diametro.mul(Q64::MEDIO);
    let e = r + if p.vaciado.solape_abierta > Q64::CERO { p.vaciado.solape_abierta } else { r };
    let corrido = |q: Punto2| Punto2::new(q.x + n.0 * e, q.y + n.1 * e);
    let (a2, b2) = (corrido(a), corrido(b));
    let tramo = |desde: Punto2, hasta: Punto2| Elemento { figura: Figura::Linea { a: desde, b: hasta }, ..cadena[0] };
    Ok([tramo(b, b2), tramo(b2, a2), tramo(a2, a)])
}

/// ¿`q` queda adentro de la cajera abierta cerrada (la cadena más su cierre, que juntas dan
/// una vuelta)? Rayo hacia +X por las cuerdas de las dos, regla par-impar.
fn dentro_de_abierta(cadena: &[Elemento], cierre: &[Elemento; 3], q: Punto2) -> bool {
    let mut dentro = false;
    for e in cadena.iter().chain(cierre.iter()) {
        cuerdas(&e.figura, &mut |a: Punto2, b: Punto2| {
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (b.x - a.x).mul_div(q.y - a.y, b.y - a.y) {
                dentro = !dentro;
            }
        });
    }
    dentro
}

/// Contornos de una cajera abierta con sus islas, como mucho.
const MAX_CONTORNOS_ABIERTA: usize = 256;

/// Vacía la cajera abierta `i` de `contornos`: la cadena más su cierre, con los cerrados que
/// marca `islas` (un bit por contorno) que quedan adentro, como una cajera común.
fn cajera_abierta<F: FnMut(&[u8])>(i: usize, elementos: &[Elemento], contornos: &[Contorno], islas: &[u64], p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    let ci = contornos[i];
    let cadena = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
    let cierre = cierre_abierta(cadena, p)?;
    let mut buf = [cadena[0]; MAX_CAJERA_ABIERTA];
    let mut k = 0usize;
    let mut poner = |tramo: &[Elemento]| {
        if k + tramo.len() > MAX_CAJERA_ABIERTA {
            return Err(ErrorGenerar::DemasiadoComplejo("la cajera abierta tiene demasiados tramos (con sus islas)"));
        }
        buf[k..k + tramo.len()].copy_from_slice(tramo);
        k += tramo.len();
        Ok(())
    };
    poner(cadena)?;
    poner(&cierre)?;
    // Las islas: las marcadas que quedan adentro, salvo las que ya tomó una abierta anterior.
    let de_antes = |q: Punto2| -> Result<bool, ErrorGenerar> {
        for cx in contornos[..i].iter().filter(|c| !c.cerrado) {
            let otra = &elementos[cx.ini as usize..(cx.ini + cx.n) as usize];
            if dentro_de_abierta(otra, &cierre_abierta(otra, p)?, q) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    for (j, cj) in contornos.iter().enumerate() {
        let q = elementos[cj.ini as usize].figura.inicio();
        if cj.cerrado && islas[j / 64] >> (j % 64) & 1 == 1 && dentro_de_abierta(cadena, &cierre, q) && !de_antes(q)? {
            poner(&elementos[cj.ini as usize..(cj.ini + cj.n) as usize])?;
        }
    }
    let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; MAX_CONTORNOS_ABIERTA];
    vaciar(&mut buf[..k], &mut c, p, w)
}

/// Planea el rectángulo `a`…`b` (el material): filas a lo largo de X que entran y
/// salen con la fresa fuera del material, repartidas parejas en Y para que el filo
/// pase `sobrepaso` más allá de cada borde. Por niveles de Z. Devuelve las filas.
pub fn planear<F: FnMut(&[u8])>(a: Punto2, b: Punto2, p: &ParametrosCorte, o: &crate::pedido::ParamPlaneado, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    let d = p.diametro;
    let r = d.mul(Q64::MEDIO);
    if r <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el planeado necesita una fresa con diámetro"));
    }
    if o.paso < Q64::CERO || o.sobrepaso < Q64::CERO || o.extension < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el paso, el sobrepaso y la extensión del planeado no pueden ser negativos"));
    }
    let paso = if o.paso > Q64::CERO { o.paso } else { d * Q64::de_fraccion(3, 4) };
    if paso > d {
        return Err(ErrorGenerar::Parametro("el paso del planeado no puede pasar el diámetro: quedarían crestas sin planear"));
    }
    let sobrepaso = if o.sobrepaso > Q64::CERO { o.sobrepaso } else { r };
    let ext = if o.extension > Q64::CERO { o.extension } else { Q64::de_entero(2) };
    // X: la fresa entera afuera al empezar y al terminar cada fila.
    let (x_ini, x_fin) = (a.x - r - ext, b.x + r + ext);
    // Y: filas parejas; el filo pasa `sobrepaso` más allá de cada borde.
    let (y0, y1) = (a.y + r - sobrepaso, b.y - r + sobrepaso);
    let n = if y1 <= y0 {
        1usize
    } else {
        // techo(x) = −piso(−x)
        (-(-((y1 - y0) / paso)).piso()).max(0) as usize + 1
    };
    // El tensor: rota hace el vaivén en X (2 puntos) y paso corre la fila en Y. En zigzag
    // cada tick es una fila; en un sentido, dos (ida y vuelta al mismo lado).
    let por_fila = if o.un_sentido { 2 } else { 1 };
    let (y_ini, dy, ticks) = if n == 1 { ((y0 + y1).mul(Q64::MEDIO), Q64::CERO, por_fila) } else { (y0, y1 - y0, (n as u64 - 1) * por_fila) };
            let vaiven = [Punto2::new(x_ini, Q64::CERO), Punto2::new(x_fin, Q64::CERO)];
    let tablas: [&[Punto2]; 1] = [&vaiven];
    let mut t = Tensor::VACIO;
    t.vuelta(Punto2::new(Q64::CERO, y_ini), 1, 0, 0)?;
    t.paso(Punto2::new(Q64::CERO, dy), ticks)?;
    for (_, zb) in niveles(p) {
        let entrar = |w: &mut Escritor<F>, x: Q64, y: Q64| {
            w.texto("G0").palabra('Z', p.z_seguro).fin();
            w.texto("G0").palabra('X', x).palabra('Y', y).fin();
            if let Some(za) = p.z_avance {
                w.texto("G0").palabra('Z', za).fin();
            }
            // Afuera del material: baja derecho.
            w.texto("G1").palabra('Z', zb).avance(p.avance_z).fin();
        };
        let mut c = t.correr(&tablas)?;
        for k in 0..n {
            let q = c.punto();
            if k == 0 || o.un_sentido {
                entrar(w, q.x, q.y);
            } else {
                // Zigzag: pasa a la fila siguiente afuera del material.
                w.texto("G1").palabra('Y', q.y).avance(p.avance).fin();
            }
            // El fin de la fila es el otro punto del vaivén.
            c.saltar(1);
            w.texto("G1").palabra('X', c.punto().x).avance(p.avance).fin();
            c.saltar(por_fila - 1);
        }
        w.texto("G0").palabra('Z', p.z_seguro).fin();
    }
    Ok(n as u32)
}

/// Genera el G-code. `elementos` se reordena en el lugar (encadenado);
/// `contornos` es el lugar para la tabla de contornos.
pub fn generar(
    elementos: &mut [Elemento],
    contornos: &mut [Contorno],
    puntos: &[Punto2],
    p: &ParametrosCorte,
    salida: impl FnMut(&[u8]),
) -> Result<ResumenGenerado, ErrorGenerar> {
    validar(p)?;
    let mut w = escritor(salida, p.decimales);
    w.encabezado(p.z_seguro, 1);
    w.herramienta(p);
    let c = cortar(elementos, contornos, puntos, p, &mut w)?;
    w.pie();
    Ok(ResumenGenerado { contornos: c.contornos, agujeros: c.agujeros, sin_alcanzar: c.sin_alcanzar, sin_puentes: c.sin_puentes, lineas: w.lineas(), sin_entrada: c.sin_entrada })
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use dibujo::dxf::{leer, ItemDxf};
    use codigo_g::simulacion::{resumir, ConfiguracionSimulacion};
    use codigo_g::trayectoria::recorrer;
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    /// DXF → elementos y puntos.
    pub(super) fn desde_dxf(entidades: &str) -> (Vec<Elemento>, Vec<Punto2>) {
        let t = std::format!("  0\nSECTION\n  2\nENTITIES\n{entidades}  0\nENDSEC\n  0\nEOF\n");
        let (mut e, mut p) = (Vec::new(), Vec::new());
        leer(t.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, .. } => p.push(q),
        })
        .unwrap();
        (e, p)
    }

    fn generar_texto(e: &mut [Elemento], puntos: &[Punto2], p: &ParametrosCorte) -> Result<(String, ResumenGenerado), ErrorGenerar> {
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut s = String::new();
        let r = generar(e, &mut c, puntos, p, |l| s.push_str(core::str::from_utf8(l).unwrap()))?;
        Ok((s, r))
    }

    const PIEZA: &str = "  0\nLWPOLYLINE\n  8\nPIEZA\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n100\n 20\n0\n 10\n100\n 20\n50\n 10\n0\n 20\n50\n\
                         \x20 0\nCIRCLE\n  8\nAGUJERO\n 10\n50\n 20\n25\n 40\n10\n\
                         \x20 0\nPOINT\n 10\n90\n 20\n40\n";

    /// De punta a punta: DXF → G-code → nuestro intérprete → medidas.
    #[test]
    fn dxf_a_gcode_exterior_con_agujero() {
        let (mut e, puntos) = desde_dxf(PIEZA);
        let p = ParametrosCorte { lado: Lado::Exterior, profundidad: n(3), paso_z: Q64::de_fraccion(3, 2), ..ParametrosCorte::default() };
        let (g, r) = generar_texto(&mut e, &puntos, &p).unwrap();
        assert_eq!((r.contornos, r.agujeros), (2, 1));
        // El intérprete propio acepta el programa sin errores.
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let cc = res.caja_corte;
        let tol = Q64::de_fraccion(1, 1000);
        // La pieza exterior compensada 3 mm por fuera: −3…103 × −3…53, hasta Z −3.
        assert!((cc.min.x - n(-3)).abs() <= tol && (cc.max.x - n(103)).abs() <= tol, "{cc:?}");
        assert!((cc.min.y - n(-3)).abs() <= tol && (cc.max.y - n(53)).abs() <= tol, "{cc:?}");
        assert_eq!(cc.min.z, n(-3));
        // Orden: perforación, luego el agujero (anidado), luego el exterior.
        let mut cortes = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| cortes.push(*m)).unwrap();
        let primer_arco = cortes.iter().position(|m| matches!(m.tramo, codigo_g::trayectoria::Tramo::Arco(_))).unwrap();
        let primer_borde = cortes.iter().position(|m| m.tramo.fin().y == n(-3) || m.tramo.fin().x == n(-3)).unwrap();
        assert!(primer_arco < primer_borde, "el agujero se corta antes que el exterior:\n{g}");
        // El agujero (anidado) se corta por dentro: queda de Ø20 como en el dibujo.
        let codigo_g::trayectoria::Tramo::Arco(a) = cortes[primer_arco].tramo else { panic!() };
        assert_eq!(a.radio, n(7), "agujero R10 con fresa de 6: la herramienta va por R7");
        assert!(a.barrido > Q64::CERO, "por dentro y concordante: antihorario");
        let baja = cortes[primer_arco].tramo;
        assert!(baja.fin().z < baja.inicio().z, "entra en rampa, no en vertical:\n{g}");
        assert!(g.contains("G0 X90 Y40"), "perforación del punto");
        assert!(g.starts_with("%\n(generado por RustGraph CAM)\nG21 G90 G17 G54\n"));
        assert!(g.ends_with("M5\nM30\n%\n"));
    }

    #[test]
    fn interior_y_sentidos() {
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { lado: Lado::Interior, profundidad: n(2), paso_z: Q64::CERO, ..ParametrosCorte::default() };
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let cc = res.caja_corte;
        let tol = Q64::de_fraccion(1, 1000);
        assert!((cc.min.x - n(3)).abs() <= tol && (cc.max.y - n(47)).abs() <= tol, "por dentro: {cc:?}");
        // Un círculo solo, por dentro: concordante = antihorario (G3), convencional = G2.
        let circulo = "  0\nCIRCLE\n 10\n0\n 20\n0\n 40\n20\n";
        let (mut e, _) = desde_dxf(circulo);
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        assert!(g.contains("G3 ") && !g.contains("G2 "), "{g}");
        let (mut e, _) = desde_dxf(circulo);
        let p = ParametrosCorte { sentido: Sentido::Convencional, ..p };
        let (g2, _) = generar_texto(&mut e, &[], &p).unwrap();
        assert!(g2.contains("G2 ") && !g2.contains("G3 "), "{g2}");
    }

    #[test]
    fn cambio_de_herramienta() {
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { herramienta: Some((3, fijos::nombre::Nombre::nuevo("Fresa (plana) 6"))), ..ParametrosCorte::default() };
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        assert!(g.contains("\n(T3 Fresa -plana- 6)\nT3 M6\nM3 S12000\n"), "{g}");
        // El intérprete lo acepta (T y M no mueven nada).
        resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        // El comentario del taller va tras el nombre.
        let p = ParametrosCorte { comentario_herramienta: fijos::nombre::Nombre::nuevo("metal duro"), ..p };
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        assert!(g.contains("\n(T3 Fresa -plana- 6 - metal duro)\nT3 M6\n"), "{g}");
    }

    #[test]
    fn vaciado_con_isla() {
        // Bolsillo 60×40 con una isla Ø10 en el medio, 4 mm en dos pasadas.
        let (mut e, _) = desde_dxf(
            "  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n\
             \x20 0\nCIRCLE\n 10\n30\n 20\n20\n 40\n5\n",
        );
        let p = ParametrosCorte { profundidad: n(4), paso_z: n(2), ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), p.decimales);
        w.encabezado(p.z_seguro, 1);
        w.herramienta(&p);
        let regiones = vaciar(&mut e, &mut c, &p, &mut w).unwrap().contornos;
        w.pie();
        drop(w);
        assert_eq!(regiones, 1);
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let cc = res.caja_corte;
        let tol = Q64::de_fraccion(1, 1000);
        // El centro de la fresa (Ø6) no sale del bolsillo compensado: 3…57 × 3…37.
        assert!(cc.min.x >= n(3) - tol && cc.max.x <= n(57) + tol && cc.min.y >= n(3) - tol && cc.max.y <= n(37) + tol, "{cc:?}");
        assert_eq!(cc.min.z, n(-4));
        assert!(g.contains("Z-2 ") && g.contains("Z-4 "), "dos pasadas:\n{g}");
        // Ningún punto de corte entra en la isla compensada (R5 + 3 = 8 alrededor de 30,20).
        let mut dentro = 0;
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            if m.tramo.fin().z < Q64::CERO {
                let f = m.tramo.fin();
                let d = Punto2::new(f.x, f.y).distancia(&Punto2::de_enteros(30, 20));
                if d < n(8) - Q64::de_fraccion(5, 1000) {
                    dentro += 1;
                }
            }
        })
        .unwrap();
        assert_eq!(dentro, 0, "la fresa no toca la isla:\n{g}");
        // Zigzag: muchas filas (paso 2,7 en 34 mm de alto).
        assert!(g.matches("G1 X").count() > 20, "{g}");
    }

    #[test]
    fn vaciado_en_forma_de_l() {
        // Una L cóncava: el zigzag la cubre igual (un offset ingenuo no).
        let (mut e, _) = desde_dxf("  0\nLWPOLYLINE\n 90\n6\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n15\n 10\n15\n 20\n15\n 10\n15\n 20\n60\n 10\n0\n 20\n60\n");
        let p = ParametrosCorte { profundidad: n(2), paso_z: Q64::CERO, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), p.decimales);
        assert_eq!(vaciar(&mut e, &mut c, &p, &mut w).unwrap().contornos, 1);
        drop(w);
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let cc = res.caja_corte;
        assert!(cc.max.x > n(50) && cc.max.y > n(50), "llega a las dos puntas de la L: {cc:?}");
        // Nunca pasa por el rincón vacío de la L (x > 15+3 e y > 15+3 a la vez).
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            let f = m.tramo.fin();
            if f.z < Q64::CERO {
                assert!(!(f.x > n(18) + Q64::de_fraccion(1, 100) && f.y > n(18) + Q64::de_fraccion(1, 100)), "fuera de la L: {f:?}");
            }
        })
        .unwrap();
    }

    #[test]
    fn pasadas_en_z_y_errores() {
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { lado: Lado::Centro, profundidad: Q64::de_fraccion(5, 2), paso_z: n(1), ..ParametrosCorte::default() };
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        for z in ["Z-1 ", "Z-2 ", "Z-2.5 "] {
            assert!(g.contains(z), "falta la pasada {z}:\n{g}");
        }
        let (mut e, _) = desde_dxf("  0\nCIRCLE\n 10\n0\n 20\n0\n 40\n2\n");
        let p = ParametrosCorte { lado: Lado::Interior, diametro: n(6), ..ParametrosCorte::default() };
        let err = generar_texto(&mut e, &[], &p).unwrap_err();
        assert!(matches!(err, ErrorGenerar::Offset(_)), "fresa de 6 en un agujero de 4");
        let p = ParametrosCorte { profundidad: Q64::CERO, ..ParametrosCorte::default() };
        assert!(matches!(generar_texto(&mut e, &[], &p).unwrap_err(), ErrorGenerar::Parametro(_)));
    }

    /// Las filas del planeado salen del tensor (vaivén + paso): exactas, sin arrastrar el
    /// error de dividir. 400 × 300 desde el centro, fresa 6, paso 0,3 → 1001 filas de −150 a
    /// 150; la fila 5 es −148,5 justo (con 0 decimales, −149) y la última llega a 150.
    #[test]
    fn planeado_filas_exactas() {
        let o = crate::pedido::ParamPlaneado { paso: Q64::de_fraccion(3, 10), ..crate::pedido::ParamPlaneado::DE_FABRICA };
        for (un_sentido, decimales) in [(false, 0), (true, 4)] {
            let o = crate::pedido::ParamPlaneado { un_sentido, ..o };
            let p = ParametrosCorte { diametro: n(6), profundidad: n(1), paso_z: Q64::CERO, decimales, ..ParametrosCorte::default() };
            let mut s = String::new();
            let mut w = escritor(|l: &[u8]| s.push_str(core::str::from_utf8(l).unwrap()), decimales);
            let filas = planear(Punto2::de_enteros(-200, -150), Punto2::de_enteros(200, 150), &p, &o, &mut w).unwrap();
            drop(w);
            assert_eq!(filas, 1001);
            let ys: Vec<&str> = s.lines().filter_map(|l| l.split(' ').find(|w| w.starts_with('Y'))).collect();
            assert_eq!(ys.len(), 1001, "una Y por fila");
            if decimales == 0 {
                assert_eq!(ys[5], "Y-149");
            } else {
                assert_eq!((ys[5], ys[1000]), ("Y-148.5", "Y150"));
            }
            assert_eq!(s.lines().filter(|l| l.starts_with("G1 X")).count(), 1001);
        }
    }

    #[test]
    fn pasadas_laterales_y_acabado_en_z() {
        // Exterior 100×50: dos de desbaste a 2 mm y una de acabado a 0,5, con 0,2 de sobremetal.
        let pasadas = PasadasXY::nuevas(2, n(2), 1, Q64::de_fraccion(1, 2), true).unwrap();
        assert_eq!(pasadas.n, 3);
        assert_eq!(pasadas.extra[..3], [Q64::de_fraccion(5, 2), Q64::de_fraccion(1, 2), Q64::CERO]);
        assert_eq!(pasadas.acabado, 0b100);
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { profundidad: n(3), paso_z: n(1), sobremetal_pared: Q64::de_fraccion(1, 5), pasadas, ..ParametrosCorte::default() };
        let (g, r) = generar_texto(&mut e, &[], &p).unwrap();
        assert_eq!(r.contornos, 2);
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let tol = Q64::de_fraccion(1, 1000);
        // La más lejana: radio 3 + sobremetal 0,2 + 2,5.
        assert!((res.caja_corte.min.x - Q64::de_fraccion(-57, 10)).abs() <= tol, "{:?}", res.caja_corte);
        // La última queda a radio + sobremetal del borde.
        let mut min_ultima = Q64::de_entero(1000);
        let mut cortes = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| cortes.push(*m)).unwrap();
        for m in &cortes {
            if m.tipo != codigo_g::trayectoria::TipoMovimiento::Rapido {
                let f = m.tramo.fin();
                if f.x < Q64::CERO && f.x > Q64::de_fraccion(-34, 10) {
                    min_ultima = min_ultima.min(f.x);
                }
            }
        }
        assert!((min_ultima - Q64::de_fraccion(-32, 10)).abs() <= tol, "{min_ultima:?}");
        // Acabado solo al fondo: el acabado baja de una vez a −3 (sin pasar por −1 y −2).
        let ultima = g.rfind("G0 Z5\nG0 X").map(|k| &g[k..]).unwrap();
        assert!(!ultima.contains("Z-1 ") && ultima.contains("Z-3"), "{ultima}");
        // Acabado en Z: hasta −4,5 de a 2 y después dos de 0,25.
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { lado: Lado::Centro, profundidad: n(5), paso_z: n(2), pasadas_z_acabado: 2, paso_z_acabado: Q64::de_fraccion(1, 4), ..ParametrosCorte::default() };
        let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
        for z in ["Z-2 ", "Z-4 ", "Z-4.5 ", "Z-4.75 ", "Z-5 "] {
            assert!(g.contains(z), "falta {z}:\n{g}");
        }
        assert!(!g.contains("Z-6"));
        // Inválidos.
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { pasadas_z_acabado: 1, ..ParametrosCorte::default() };
        assert!(matches!(generar_texto(&mut e, &[], &p).unwrap_err(), ErrorGenerar::Parametro(_)));
        assert!(PasadasXY::nuevas(10, n(1), 7, n(1), false).is_none());
    }

    #[test]
    fn entrada_y_salida_del_contorno() {
        let guia = Guia { largo_recta: n(5), perpendicular: false, radio_arco: n(5), barrido_arco: n(90) };
        let es = EntradaSalida { entrada: guia, salida: guia, solape: n(2) };
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { profundidad: n(3), paso_z: Q64::CERO, entrada_salida: es, ..ParametrosCorte::default() };
        let (g, r) = generar_texto(&mut e, &[], &p).unwrap();
        assert_eq!(r.sin_entrada, 0, "{g}");
        // Ningún corte toca la pieza: el centro de la fresa nunca entra a menos del
        // radio del rectángulo 0…100 × 0…50 ni del agujero (que se corta por dentro).
        let mut bajadas = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            let (i, f) = (m.tramo.inicio(), m.tramo.fin());
            if m.tipo != codigo_g::trayectoria::TipoMovimiento::Rapido && f.z < i.z && (i.x, i.y) == (f.x, f.y) {
                bajadas.push(f);
            }
        })
        .unwrap();
        // Baja en vertical dos veces (una por contorno) y lejos de la pared exterior.
        assert_eq!(bajadas.len(), 2, "{g}");
        let afuera = bajadas.iter().find(|b| b.x < Q64::CERO || b.x > n(100) || b.y < Q64::CERO || b.y > n(50)).expect("la del exterior baja afuera");
        let dist = |v: Q64| v.abs();
        let lejos = [dist(afuera.x), dist(afuera.x - n(100)), dist(afuera.y), dist(afuera.y - n(50))].into_iter().fold(n(1000), |a, b| a.min(b));
        assert!(lejos > n(4), "baja lejos de la pared: {afuera:?}");
        // El contorno queda igual que sin entrada: la misma caja de corte.
        let (mut e2, _) = desde_dxf(PIEZA);
        let p2 = ParametrosCorte { entrada_salida: EntradaSalida::NINGUNA, ..p };
        let (g2, _) = generar_texto(&mut e2, &[], &p2).unwrap();
        let caja = |g: &str| resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap().caja_corte;
        let (c1, c2) = (caja(&g), caja(&g2));
        assert!(c1.min.x < c2.min.x, "la entrada sale más allá del contorno");
        assert_eq!(c1.min.z, c2.min.z);
        // Un agujero chico (R5, fresa de 6): una entrada de radio 20 no entra ni achicada.
        let (mut e, _) = desde_dxf("  0\nCIRCLE\n 10\n0\n 20\n0\n 40\n5\n");
        let grande = Guia { largo_recta: n(30), perpendicular: true, radio_arco: n(20), barrido_arco: n(90) };
        let p = ParametrosCorte { lado: Lado::Interior, entrada_salida: EntradaSalida { entrada: grande, salida: grande, solape: Q64::CERO }, ..p };
        let (_, r) = generar_texto(&mut e, &[], &p).unwrap();
        assert_eq!(r.sin_entrada, 1);
        // Inválida.
        let (mut e, _) = desde_dxf(PIEZA);
        let p = ParametrosCorte { entrada_salida: EntradaSalida { entrada: Guia { barrido_arco: n(200), ..guia }, ..es }, ..ParametrosCorte::default() };
        assert!(generar_texto(&mut e, &[], &p).is_err());
    }

    /// Movimientos de corte interpretados con D1 = `r` (la tabla del control).
    fn interpretar_con_radio(g: &str, r: Q64) -> Vec<codigo_g::trayectoria::Movimiento> {
        let mut it = codigo_g::trayectoria::Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
        it.fijar_radio(1, r);
        let mut v = Vec::new();
        for l in codigo_g::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                v.push(m);
                while let Some(m) = it.siguiente() {
                    v.push(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            v.push(m);
        }
        v
    }

    #[test]
    fn compensacion_en_el_control_llega_a_la_misma_pieza() {
        let guia = Guia { largo_recta: n(5), perpendicular: false, radio_arco: n(5), barrido_arco: n(90) };
        let es = EntradaSalida { entrada: guia, salida: guia, solape: n(1) };
        let base = ParametrosCorte { profundidad: n(3), paso_z: Q64::CERO, entrada_salida: es, ..ParametrosCorte::default() };
        let gen = |c: TipoCompensacion| {
            let (mut e, _) = desde_dxf(PIEZA);
            generar_texto(&mut e, &[], &ParametrosCorte { compensacion: c, ..base }).unwrap().0
        };
        let (computadora, desgaste, inverso, control) = (gen(TipoCompensacion::Computadora), gen(TipoCompensacion::Desgaste), gen(TipoCompensacion::DesgasteInverso), gen(TipoCompensacion::Control));
        // Desgaste: G41 en la recta de entrada y G40 en la de salida; inverso, G42.
        assert!(desgaste.contains("\nG41 D1 G1 X") && desgaste.contains("\nG40 G1 X") && !desgaste.contains("G42"), "{desgaste}");
        assert!(inverso.contains("\nG42 D1 G1 X") && !inverso.contains("G41"), "{inverso}");
        assert!(!computadora.contains("G41") && !computadora.contains("G40"));
        // Desgaste con D = 0: exactamente los mismos movimientos que la computadora.
        let fines = |v: &[codigo_g::trayectoria::Movimiento]| v.iter().map(|m| (m.tipo, m.tramo.fin())).collect::<Vec<_>>();
        assert_eq!(fines(&interpretar_con_radio(&desgaste, Q64::CERO)), fines(&interpretar_con_radio(&computadora, Q64::CERO)));
        // Control: el programa va sobre la geometría (pasa por la esquina 0,0 del dibujo)…
        assert!(control.contains("G41 D1") && control.contains("X0 Y50") || control.contains("X100 Y50"), "{control}");
        // …y con D = 3 el centro de la fresa nunca entra a menos de 3 de la pieza ni del agujero.
        let dist = |x: f64, y: f64| -> f64 {
            let dentro_rect = (0.0..=100.0).contains(&x) && (0.0..=50.0).contains(&y);
            let al_agujero = ((x - 50.0).powi(2) + (y - 25.0).powi(2)).sqrt();
            if dentro_rect {
                if al_agujero < 10.0 { 10.0 - al_agujero } else { -1.0 }
            } else {
                let dx = (0.0 - x).max(x - 100.0).max(0.0);
                let dy = (0.0 - y).max(y - 50.0).max(0.0);
                (dx * dx + dy * dy).sqrt()
            }
        };
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let mut minimo = f64::MAX;
        let mut tocan = 0;
        for m in interpretar_con_radio(&control, n(3)) {
            if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z > Q64::CERO {
                continue;
            }
            for k in 0..=8 {
                let q = m.tramo.evaluar(Q64::de_fraccion(k, 8));
                let d = dist(num(q.x), num(q.y));
                minimo = minimo.min(d);
                tocan += ((d - 3.0).abs() < 0.002) as u32;
            }
        }
        assert!((minimo - 3.0).abs() < 0.002, "el control deja la fresa a exactamente el radio: mínimo {minimo}");
        assert!(tocan > 20, "y recorre la pieza a esa distancia ({tocan} puntos)");
        // Las condiciones de G41/G42.
        let (mut e, _) = desde_dxf(PIEZA);
        let sin_recta = ParametrosCorte { compensacion: TipoCompensacion::Desgaste, entrada_salida: EntradaSalida { entrada: Guia { largo_recta: Q64::CERO, ..guia }, ..es }, ..base };
        assert!(matches!(generar_texto(&mut e, &[], &sin_recta).unwrap_err(), ErrorGenerar::Parametro(m) if m.contains("recta")));
        let (mut e, _) = desde_dxf(PIEZA);
        let arco_chico = ParametrosCorte { compensacion: TipoCompensacion::Control, entrada_salida: EntradaSalida { entrada: Guia { radio_arco: n(2), ..guia }, ..es }, ..base };
        assert!(matches!(generar_texto(&mut e, &[], &arco_chico).unwrap_err(), ErrorGenerar::Parametro(m) if m.contains("más grandes")));
        // Sin compensar: el centro va sobre la línea del dibujo.
        let (mut e, _) = desde_dxf(PIEZA);
        let (sin, _) = generar_texto(&mut e, &[], &ParametrosCorte { compensacion: TipoCompensacion::Sin, ..base }).unwrap();
        assert!(!sin.contains("G41") && (sin.contains("X100 Y50") || sin.contains("X0 Y50")), "{sin}");
    }

    /// Vacía el bolsillo 60×40 (fresa de 6) con las opciones dadas; devuelve el programa y sus movimientos.
    fn vaciado(o: OpcionesVaciado, profundidad: Q64, paso_z: Q64, sobremetal: Q64) -> (String, Vec<codigo_g::trayectoria::Movimiento>) {
        let (mut e, _) = desde_dxf("  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n");
        let p = ParametrosCorte { profundidad, paso_z, sobremetal_pared: sobremetal, vaciado: o, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), p.decimales);
        w.encabezado(p.z_seguro, 1);
        vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        w.pie();
        drop(w);
        let mut v = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| v.push(*m)).unwrap();
        (g, v)
    }

    #[test]
    fn opciones_de_la_cajera() {
        let base = OpcionesVaciado::DE_FABRICA;
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let corte = |v: &[codigo_g::trayectoria::Movimiento]| v.iter().filter(|m| m.tipo != codigo_g::trayectoria::TipoMovimiento::Rapido && m.tramo.fin().z < Q64::CERO).copied().collect::<Vec<_>>();
        // Filas: movimientos horizontales lejos de las paredes (las de acabado van a y = 3 o 37).
        let filas = |v: &[codigo_g::trayectoria::Movimiento]| corte(v).into_iter().filter(|m| m.tramo.inicio().y == m.tramo.fin().y && num(m.tramo.fin().y) > 3.5 && num(m.tramo.fin().y) < 36.5 && m.tramo.inicio().x != m.tramo.fin().x).collect::<Vec<_>>();
        // Un sentido (concordante): todas las filas hacia +X.
        let (_, v) = vaciado(OpcionesVaciado { estrategia: EstrategiaCajera::UnSentido, ..base }, n(2), Q64::CERO, Q64::CERO);
        // El sentido de cada fila es el de su pasada más larga (la rampa de entrada va y vuelve).
        let sentidos = |v: &[codigo_g::trayectoria::Movimiento]| {
            let mut por_y: Vec<(i128, i128)> = Vec::new(); // (y, dx de la más larga)
            for m in filas(v) {
                let (y, dx) = (m.tramo.fin().y.0, (m.tramo.fin().x - m.tramo.inicio().x).0);
                match por_y.iter_mut().find(|e| e.0 == y) {
                    Some(e) if dx.abs() > e.1.abs() => e.1 = dx,
                    Some(_) => {}
                    None => por_y.push((y, dx)),
                }
            }
            por_y
        };
        let s1 = sentidos(&v);
        assert!(s1.len() > 5 && s1.iter().all(|e| e.1 > 0), "todas hacia +X: {s1:?}");
        let (_, v) = vaciado(base, n(2), Q64::CERO, Q64::CERO);
        assert!(sentidos(&v).iter().any(|e| e.1 < 0), "en zigzag van y vuelven");
        // Paso: con 2 mm hay más filas que con el de fábrica (2,7).
        let (_, v2) = vaciado(OpcionesVaciado { paso: n(2), ..base }, n(2), Q64::CERO, Q64::CERO);
        let ys = |v: &[codigo_g::trayectoria::Movimiento]| {
            let mut y: Vec<i128> = filas(v).iter().map(|m| m.tramo.fin().y.0).collect();
            y.sort();
            y.dedup();
            y.len()
        };
        assert!(ys(&v2) > ys(&v), "{} filas contra {}", ys(&v2), ys(&v));
        // Dos vueltas de acabado a 1 mm: hay una a 1 mm del borde compensado (x = 4) y la última en x = 3.
        let (_, v) = vaciado(OpcionesVaciado { acabados: 2, separacion_acabado: n(1), ..base }, n(2), Q64::CERO, Q64::CERO);
        let en_x = |v: &[codigo_g::trayectoria::Movimiento], x: f64| corte(v).iter().any(|m| (num(m.tramo.inicio().x) - x).abs() < 1e-6 && (num(m.tramo.fin().x) - x).abs() < 1e-6 && m.tramo.inicio().y != m.tramo.fin().y);
        assert!(en_x(&v, 4.0) && en_x(&v, 3.0), "vueltas a 4 y a 3");
        // Sobremetal 0,5: la última vuelta en x = 3,5 y nada más cerca de la pared.
        let (_, v) = vaciado(base, n(2), Q64::CERO, Q64::de_fraccion(1, 2));
        let minx = corte(&v).iter().map(|m| num(m.tramo.fin().x)).fold(f64::MAX, f64::min);
        assert!((minx - 3.5).abs() < 1e-6, "{minx}");
        // Acabado solo al fondo: 4 mm en pasadas de 2; ninguna vuelta por la pared a −2.
        let (_, v) = vaciado(OpcionesVaciado { acabado_solo_al_fondo: true, ..base }, n(4), n(2), Q64::CERO);
        // La vuelta de acabado recorre la pared entera (más de 20 mm); los enlaces del zigzag, un paso.
        let pared_a = |v: &[codigo_g::trayectoria::Movimiento], z: i64| corte(v).iter().any(|m| m.tramo.fin().z == n(z) && m.tramo.inicio().z == n(z) && (num(m.tramo.fin().x) - 3.0).abs() < 1e-6 && (num(m.tramo.fin().y) - num(m.tramo.inicio().y)).abs() > 20.0);
        assert!(!pared_a(&v, -2), "sin vuelta de acabado en el nivel intermedio");
        let (_, vn) = vaciado(base, n(4), n(2), Q64::CERO);
        assert!(pared_a(&vn, -2), "de fábrica, la vuelta va en cada nivel");
        // Hélice de radio 2: arcos con bajada; y nada sale del bolsillo compensado.
        let (g, v) = vaciado(OpcionesVaciado { helice: n(2), ..base }, n(2), Q64::CERO, Q64::CERO);
        let helices = v.iter().filter(|m| matches!(m.tramo, codigo_g::trayectoria::Tramo::Arco(a) if a.axial < Q64::CERO)).count();
        assert!(helices >= 1, "{g}");
        let tol = 1e-6;
        assert!(corte(&v).iter().all(|m| { let c = m.tramo.caja(); num(c.min.x) >= 3.0 - tol && num(c.max.x) <= 57.0 + tol && num(c.min.y) >= 3.0 - tol && num(c.max.y) <= 37.0 + tol }), "la hélice queda adentro");
        // Una hélice que no entra (radio 30): se achica y, si ni así, entra en rampa.
        let (_, v) = vaciado(OpcionesVaciado { helice: n(30), ..base }, n(2), Q64::CERO, Q64::CERO);
        assert!(corte(&v).iter().all(|m| { let c = m.tramo.caja(); num(c.min.x) >= 3.0 - tol && num(c.max.y) <= 37.0 + tol }));
    }

    #[test]
    fn esquinas_redondeadas_o_vivas() {
        // Por fuera, fresa de 6 (radio 3): una esquina suave en (50, 0) que gira 11,3° y
        // cuatro que giran 78,7° o 90°.
        let dxf = "  0\nLWPOLYLINE\n 90\n5\n 70\n1\n 10\n0\n 20\n0\n 10\n50\n 20\n0\n 10\n100\n 20\n10\n 10\n100\n 20\n60\n 10\n0\n 20\n60\n";
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let correr = |esquinas: Esquinas| {
            let (mut e, _) = desde_dxf(dxf);
            let p = ParametrosCorte { lado: Lado::Exterior, profundidad: n(2), paso_z: Q64::CERO, esquinas, ..ParametrosCorte::default() };
            let (g, _) = generar_texto(&mut e, &[], &p).unwrap();
            let mut v = Vec::new();
            recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| v.push(*m)).unwrap();
            // Los centros de los arcos a la profundidad final (las esquinas redondeadas).
            let mut centros: Vec<(i64, i64)> = v
                .iter()
                .filter_map(|m| match m.tramo {
                    codigo_g::trayectoria::Tramo::Arco(a) if a.centro.z == n(-2) && a.axial == Q64::CERO => Some(((num(a.centro.x) * 1000.0).round() as i64, (num(a.centro.y) * 1000.0).round() as i64)),
                    _ => None,
                })
                .collect();
            centros.sort();
            centros.dedup();
            (g, v, centros)
        };
        let (g, _, c) = correr(Esquinas::Todas);
        assert_eq!(c, [(0, 0), (0, 60000), (50000, 0), (100000, 10000), (100000, 60000)], "todas con arco, centradas en la esquina:\n{g}");
        let (g, _, c) = correr(Esquinas::Agudas);
        assert_eq!(c, [(0, 0), (0, 60000), (100000, 10000), (100000, 60000)], "la suave (11,3°) va viva:\n{g}");
        let (g, v, c) = correr(Esquinas::Ninguna);
        assert!(c.is_empty(), "sin arcos:\n{g}");
        // Vivas: el centro de la fresa pasa por las puntas corridas 3 mm (las rectas se cruzan).
        let pasa = |x: f64, y: f64| v.iter().any(|m| m.tramo.fin().z == n(-2) && (num(m.tramo.fin().x) - x).abs() < 2e-3 && (num(m.tramo.fin().y) - y).abs() < 2e-3);
        assert!(pasa(-3.0, -3.0) && pasa(103.0, 63.0) && pasa(-3.0, 63.0), "las rectas van hasta cruzarse:\n{g}");
        // La suave: la punta queda a 3 / cos(5,65°) de la esquina, sobre la bisectriz.
        let t = (10.0f64 / 50.0).atan();
        let (px, py) = (50.0 + 3.0 * (t / 2.0).sin() / (t / 2.0).cos(), -3.0);
        assert!(pasa(px, py), "punta de la suave en ({px}, {py}):\n{g}");
        // Ningún punto del corte queda a menos de un radio de la pieza (no muerde).
        let pieza = [(0.0, 0.0), (50.0, 0.0), (100.0, 10.0), (100.0, 60.0), (0.0, 60.0)];
        let dist = |x: f64, y: f64| {
            (0..5)
                .map(|k| {
                    let ((ax, ay), (bx, by)) = (pieza[k], pieza[(k + 1) % 5]);
                    let (vx, vy) = (bx - ax, by - ay);
                    let u = (((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                    ((x - ax - u * vx).powi(2) + (y - ay - u * vy).powi(2)).sqrt()
                })
                .fold(f64::MAX, f64::min)
        };
        for m in v.iter().filter(|m| m.tramo.fin().z == n(-2)) {
            let (a, b) = (m.tramo.inicio(), m.tramo.fin());
            for k in 0..=20 {
                let u = k as f64 / 20.0;
                let (x, y) = (num(a.x) + u * (num(b.x) - num(a.x)), num(a.y) + u * (num(b.y) - num(a.y)));
                assert!(dist(x, y) >= 3.0 - 2e-3, "muerde la pieza en ({x}, {y}):\n{g}");
            }
        }
    }

    #[test]
    fn zigzag_con_angulo() {
        let base = OpcionesVaciado::DE_FABRICA;
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let corte = |v: &[codigo_g::trayectoria::Movimiento]| v.iter().filter(|m| m.tipo != codigo_g::trayectoria::TipoMovimiento::Rapido && m.tramo.fin().z < Q64::CERO).copied().collect::<Vec<_>>();
        // Sin giro y con una vuelta entera, el mismo programa bit a bit.
        let (g0, _) = vaciado(base, n(2), Q64::CERO, Q64::CERO);
        let (g360, _) = vaciado(OpcionesVaciado { angulo: n(360), ..base }, n(2), Q64::CERO, Q64::CERO);
        assert_eq!(g0, g360);
        // Las filas largas (más de 5 mm, con el medio lejos de las paredes).
        let largas = |v: &[codigo_g::trayectoria::Movimiento]| {
            corte(v)
                .into_iter()
                .filter(|m| {
                    let (a, b) = (m.tramo.inicio(), m.tramo.fin());
                    let largo = ((num(b.x) - num(a.x)).powi(2) + (num(b.y) - num(a.y)).powi(2)).sqrt();
                    let adentro = |x: f64, y: f64| x > 3.5 && x < 56.5 && y > 3.5 && y < 36.5;
                    matches!(m.tramo, codigo_g::trayectoria::Tramo::Linea { .. }) && largo > 5.0 && adentro((num(a.x) + num(b.x)) / 2.0, (num(a.y) + num(b.y)) / 2.0)
                })
                .collect::<Vec<_>>()
        };
        // A 90°: las filas van a lo largo de Y, exactas (sin redondeo).
        let (g, v) = vaciado(OpcionesVaciado { angulo: n(90), ..base }, n(2), Q64::CERO, Q64::CERO);
        let l = largas(&v);
        assert!(l.len() > 10 && l.iter().all(|m| m.tramo.inicio().x == m.tramo.fin().x), "filas verticales:\n{g}");
        // A 30°: todas con esa pendiente; nada sale del bolsillo compensado y no queda nada sin barrer.
        for grados in [30, 45, 120] {
            let (g, v) = vaciado(OpcionesVaciado { angulo: n(grados), ..base }, n(2), Q64::CERO, Q64::CERO);
            let l = largas(&v);
            let t = (grados as f64).to_radians();
            assert!(l.len() > 10, "{grados}°:\n{g}");
            for m in &l {
                let (a, b) = (m.tramo.inicio(), m.tramo.fin());
                let (dx, dy) = (num(b.x) - num(a.x), num(b.y) - num(a.y));
                let cruz = (dx * t.sin() - dy * t.cos()) / (dx * dx + dy * dy).sqrt();
                // El programa va con milésimas: en 5 mm o más, a lo sumo 3·10⁻⁴ de desvío.
                assert!(cruz.abs() < 5e-4, "{grados}°: fila fuera de pendiente {a:?} → {b:?}");
            }
            let tol = 1e-6;
            let cv = corte(&v);
            assert!(cv.iter().all(|m| { let c = m.tramo.caja(); num(c.min.x) >= 3.0 - tol && num(c.max.x) <= 57.0 + tol && num(c.min.y) >= 3.0 - tol && num(c.max.y) <= 37.0 + tol }), "{grados}°: adentro");
            // Cada punto del bolsillo que la fresa alcanza (a un radio o menos del bolsillo
            // compensado: las esquinas vivas no) queda a un radio o menos de alguna recta cortada.
            let rectas: Vec<(f64, f64, f64, f64)> = cv.iter().map(|m| (num(m.tramo.inicio().x), num(m.tramo.inicio().y), num(m.tramo.fin().x), num(m.tramo.fin().y))).collect();
            let mut y: f64 = 0.25;
            while y < 40.0 {
                let mut x: f64 = 0.25;
                while x < 60.0 {
                    let (fx, fy) = ((3.0 - x).max(x - 57.0).max(0.0), (3.0 - y).max(y - 37.0).max(0.0));
                    if fx * fx + fy * fy > 9.0 - 1e-3 {
                        x += 0.5;
                        continue;
                    }
                    let d = rectas.iter().map(|&(ax, ay, bx, by)| {
                        let (vx, vy) = (bx - ax, by - ay);
                        let l2 = vx * vx + vy * vy;
                        let u = if l2 > 0.0 { (((x - ax) * vx + (y - ay) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                        ((x - ax - u * vx).powi(2) + (y - ay - u * vy).powi(2)).sqrt()
                    }).fold(f64::MAX, f64::min);
                    assert!(d <= 3.0 + 1e-3, "{grados}°: queda sin barrer ({x}, {y}): {d}");
                    x += 0.5;
                }
                y += 0.5;
            }
        }
        // Con una isla y a 45°: ningún punto de corte entra en la isla compensada.
        let (mut e, _) = desde_dxf(
            "  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n\
             \x20 0\nCIRCLE\n 10\n30\n 20\n20\n 40\n5\n",
        );
        let p = ParametrosCorte { profundidad: n(2), paso_z: Q64::CERO, vaciado: OpcionesVaciado { angulo: n(45), ..base }, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), p.decimales);
        vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        drop(w);
        let mut v = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| v.push(*m)).unwrap();
        for m in corte(&v) {
            for f in [m.tramo.inicio(), m.tramo.fin()] {
                let d = ((num(f.x) - 30.0).powi(2) + (num(f.y) - 20.0).powi(2)).sqrt();
                assert!(d >= 8.0 - 5e-3, "toca la isla: {f:?}\n{g}");
            }
        }
    }

    #[test]
    fn cajera_en_espiral_cubre_todo_sin_morder() {
        // Bolsillo 60×40 con una isla Ø10 en (30, 20); fresa de 6, 2 mm de una pasada.
        let dxf = "  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n  0\nCIRCLE\n 10\n30\n 20\n20\n 40\n5\n";
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        for (de_adentro, paso, acabados) in [(true, Q64::CERO, 1u8), (false, Q64::CERO, 1), (true, n(5), 0)] {
            let (mut e, _) = desde_dxf(dxf);
            let o = OpcionesVaciado { estrategia: EstrategiaCajera::Espiral, de_adentro, paso, acabados, ..OpcionesVaciado::DE_FABRICA };
            let p = ParametrosCorte { profundidad: n(2), paso_z: Q64::CERO, vaciado: o, ..ParametrosCorte::default() };
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
            let mut g = String::new();
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), p.decimales);
            vaciar(&mut e, &mut c, &p, &mut w).unwrap();
            drop(w);
            // Puntos de corte en el fondo, cada 0,25 mm.
            let mut pts: Vec<(f64, f64)> = Vec::new();
            let mut primero: Option<(f64, f64)> = None;
            recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
                if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z != n(-2) {
                    return;
                }
                let k = (num(m.longitud) / 0.25) as i64 + 1;
                for i in 0..=k {
                    let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                    pts.push((num(q.x), num(q.y)));
                }
                primero.get_or_insert((num(m.tramo.fin().x), num(m.tramo.fin().y)));
            })
            .unwrap();
            // Nada muerde: a más de 3 de la pared y de la isla.
            let isla = |x: f64, y: f64| ((x - 30.0).powi(2) + (y - 20.0).powi(2)).sqrt() - 5.0;
            for &(x, y) in &pts {
                let pared = x.min(60.0 - x).min(y).min(40.0 - y);
                assert!(pared >= 3.0 - 1e-3 && isla(x, y) >= 3.0 - 1e-3, "muerde en ({x}, {y}) [adentro {de_adentro}, paso {paso:?}]");
            }
            // Todo el bolsillo barrido: cada punto de la grilla queda a menos de 3 de algún corte.
            let mut sin_cortar = 0;
            let mut y: f64 = 0.25;
            while y < 40.0 {
                let mut x: f64 = 0.25;
                while x < 60.0 {
                    if isla(x, y) > 0.05 {
                        let cerca = pts.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 9.0 + 1e-6);
                        sin_cortar += !cerca as u32;
                    }
                    x += 0.5;
                }
                y += 0.5;
            }
            // Las cuatro esquinas del bolsillo nunca se alcanzan con una fresa redonda
            // (radio 3): cada una deja (3² − π·3²/4) ≈ 1,93 mm², 8 puntos de grilla.
            // Medido: 32 en los tres casos. Sin el tope del paso a 0,95·r quedan 240.
            assert!(sin_cortar <= 34, "{sin_cortar} puntos sin barrer [adentro {de_adentro}, paso {paso:?}]");
            // De adentro hacia afuera: el primer corte está lejos de la pared; al revés, junto a ella.
            let (x0, y0) = primero.unwrap();
            let pared0 = x0.min(60.0 - x0).min(y0).min(40.0 - y0);
            if de_adentro {
                assert!(pared0 > 6.0, "empieza adentro: ({x0}, {y0})");
            } else {
                assert!(pared0 < 6.5, "empieza junto a la pared: ({x0}, {y0})");
            }
        }
    }

    #[test]
    fn remecanizado_limpia_solo_los_rincones() {
        // Bolsillo 60×40: la anterior fue de Ø10 (R₁ = 5); esta es de Ø3 (r = 1,5).
        let (mut e, _) = desde_dxf("  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n");
        let o = OpcionesVaciado { remecanizar: n(10), ..OpcionesVaciado::DE_FABRICA };
        let p = ParametrosCorte { diametro: n(3), profundidad: n(2), paso_z: Q64::CERO, vaciado: o, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
        vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        drop(w);
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let mut pts: Vec<(f64, f64)> = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z != n(-2) {
                return;
            }
            let k = (num(m.longitud) / 0.1) as i64 + 1;
            for i in 0..=k {
                let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                pts.push((num(q.x), num(q.y)));
            }
        })
        .unwrap();
        assert!(!pts.is_empty(), "{g}");
        // Distancia a una caja (la zona por donde pudo pasar el centro de una fresa de radio rr).
        let a_caja = |x: f64, y: f64, rr: f64| {
            let dx = (rr - x).max(x - (60.0 - rr)).max(0.0);
            let dy = (rr - y).max(y - (40.0 - rr)).max(0.0);
            (dx * dx + dy * dy).sqrt()
        };
        // No muerde, y solo corta cerca de los rincones (a menos de R₁ + r de dos paredes).
        for &(x, y) in &pts {
            let pared = x.min(60.0 - x).min(y).min(40.0 - y);
            assert!(pared >= 1.5 - 1e-3, "muerde en ({x}, {y})");
            let (dx, dy) = (x.min(60.0 - x), y.min(40.0 - y));
            assert!(dx <= 5.0 + 1.5 + 1.6 && dy <= 5.0 + 1.5 + 1.6, "corta lejos de un rincón: ({x}, {y})");
        }
        // Todo lo que dejó la de Ø10 y la de Ø3 alcanza, barrido.
        let (mut resto, mut sin) = (0, 0);
        let mut y = 0.05;
        while y < 40.0 {
            let mut x = 0.05;
            while x < 60.0 {
                let dejo = a_caja(x, y, 5.0) > 5.0 + 0.01;
                let alcanza = a_caja(x, y, 1.5) <= 1.5 - 0.05;
                if dejo && alcanza {
                    resto += 1;
                    sin += !pts.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 1.5 * 1.5 + 1e-6) as u32;
                }
                x += 0.1;
            }
            y += 0.1;
        }
        assert!(resto > 100, "hay resto en los rincones: {resto}");
        assert_eq!(sin, 0, "de {resto} puntos de resto, {sin} sin barrer");
        // La anterior tiene que ser más grande.
        let (mut e, _) = desde_dxf("  0\nCIRCLE\n 10\n0\n 20\n0\n 40\n20\n");
        let p2 = ParametrosCorte { diametro: n(6), vaciado: OpcionesVaciado { remecanizar: n(6), ..OpcionesVaciado::DE_FABRICA }, ..p };
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(matches!(vaciar(&mut e, &mut c, &p2, &mut w), Err(ErrorGenerar::Parametro(m)) if m.contains("más grande")) || validar(&p2).is_err());
    }

    #[test]
    fn cajera_abierta_con_isla() {
        // La U abierta arriba (0,40) → (0,0) → (60,0) → (60,40), una isla Ø10 en (30, 20) y, aparte,
        // una cajera cerrada común (80…100 × 0…20). Fresa de 6.
        let dxf = "  0\nLWPOLYLINE\n 90\n4\n 70\n0\n 10\n0\n 20\n40\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n\
                   \x20 0\nCIRCLE\n 10\n30\n 20\n20\n 40\n5\n\
                   \x20 0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n80\n 20\n0\n 10\n100\n 20\n0\n 10\n100\n 20\n20\n 10\n80\n 20\n20\n";
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        for estrategia in [EstrategiaCajera::Zigzag, EstrategiaCajera::Espiral] {
            let (mut e, _) = desde_dxf(dxf);
            let p = ParametrosCorte { profundidad: n(2), paso_z: Q64::CERO, vaciado: OpcionesVaciado { estrategia, ..OpcionesVaciado::DE_FABRICA }, ..ParametrosCorte::default() };
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
            let mut g = String::new();
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
            let r = vaciar(&mut e, &mut c, &p, &mut w).unwrap();
            drop(w);
            assert_eq!(r.contornos, 2, "la U (con su isla) y la cerrada; la isla no es una cajera [{estrategia:?}]");
            let mut pts: Vec<(f64, f64)> = Vec::new();
            recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
                if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z != n(-2) {
                    return;
                }
                let k = (num(m.longitud) / 0.25) as i64 + 1;
                for i in 0..=k {
                    let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                    pts.push((num(q.x), num(q.y)));
                }
            })
            .unwrap();
            let isla = |x: f64, y: f64| ((x - 30.0).powi(2) + (y - 20.0).powi(2)).sqrt();
            // Ningún punto de corte entra en la isla compensada (R5 + 3).
            for &(x, y) in &pts {
                assert!(isla(x, y) >= 8.0 - 5e-3, "toca la isla en ({x}, {y}) [{estrategia:?}]\n{g}");
            }
            // La fresa le da la vuelta (pasa a un radio de ella) y la U se barre alrededor.
            assert!(pts.iter().any(|&(x, y)| isla(x, y) < 8.2), "rodea la isla [{estrategia:?}]");
            let mut y = 4.0;
            while y < 45.0 {
                let mut x = 4.0;
                while x < 56.0 {
                    if isla(x, y) > 9.5 {
                        let cerca = pts.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 9.0);
                        assert!(cerca, "queda sin barrer ({x}, {y}) [{estrategia:?}]");
                    }
                    x += 1.0;
                }
                y += 1.0;
            }
            // La cerrada de aparte se vacía sola.
            assert!(pts.iter().any(|&(x, y)| x > 83.0 - 1e-3 && x < 97.0 + 1e-3 && y > 3.0 - 1e-3 && y < 17.0 + 1e-3), "la cerrada de aparte [{estrategia:?}]");
        }
    }

    #[test]
    fn cajera_abierta_pasa_el_lado_abierto() {
        // Una U abierta arriba: (0,40) → (0,0) → (60,0) → (60,40). Fresa de 6.
        let u = "  0\nLWPOLYLINE\n 90\n4\n 70\n0\n 10\n0\n 20\n40\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n";
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        for estrategia in [EstrategiaCajera::Zigzag, EstrategiaCajera::Espiral] {
            let (mut e, _) = desde_dxf(u);
            let p = ParametrosCorte { profundidad: n(2), paso_z: Q64::CERO, vaciado: OpcionesVaciado { estrategia, ..OpcionesVaciado::DE_FABRICA }, ..ParametrosCorte::default() };
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
            let mut g = String::new();
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
            let r = vaciar(&mut e, &mut c, &p, &mut w).unwrap();
            drop(w);
            assert_eq!(r.contornos, 1, "la U se vacía (antes se salteaba en silencio)");
            let mut pts: Vec<(f64, f64)> = Vec::new();
            recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
                if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z != n(-2) {
                    return;
                }
                let k = (num(m.longitud) / 0.25) as i64 + 1;
                for i in 0..=k {
                    let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                    pts.push((num(q.x), num(q.y)));
                }
            })
            .unwrap();
            // No muerde las tres paredes; pasa el lado abierto (y = 40) con el filo.
            for &(x, y) in &pts {
                assert!(x >= 3.0 - 1e-3 && x <= 57.0 + 1e-3 && y >= 3.0 - 1e-3, "muerde en ({x}, {y}) [{estrategia:?}]");
            }
            let ymax = pts.iter().map(|q| q.1).fold(f64::MIN, f64::max);
            assert!(ymax + 3.0 >= 43.0 - 1e-3, "el filo pasa el borde abierto: centro hasta y = {ymax}");
            // Todo el interior barrido (salvo los dos rincones de abajo, que una fresa redonda no alcanza).
            let mut sin = 0;
            let mut y: f64 = 0.25;
            while y < 40.0 {
                let mut x: f64 = 0.25;
                while x < 60.0 {
                    sin += !pts.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 9.0 + 1e-6) as u32;
                    x += 0.5;
                }
                y += 0.5;
            }
            // Medido: 16 (2 rincones × 8 puntos, lo que deja una fresa redonda de radio 3).
            assert!(sin <= 16, "{sin} puntos sin barrer [{estrategia:?}]");
        }
        // Una cadena abierta con los extremos juntos no tiene lado abierto: error claro.
        let ida = Elemento { figura: Figura::Linea { a: Punto2::de_enteros(0, 0), b: Punto2::de_enteros(10, 0) }, capa: fijos::nombre::Nombre::VACIO, entidad: 0 };
        let vuelta = Elemento { figura: Figura::Linea { a: Punto2::de_enteros(10, 0), b: Punto2::de_enteros(0, 0) }, ..ida };
        assert!(matches!(cierre_abierta(&[ida, vuelta], &ParametrosCorte::default()), Err(ErrorGenerar::Parametro(m)) if m.contains("extremos separados")));
    }

    /// Lo que barre la fresa (radio r) a la profundidad z, sobre una grilla de 0,1 mm: los
    /// puntos de corte y las celdas que quedan sin cortar fuera de las esquinas.
    fn barrido(g: &str, z: Q64, r: f64) -> (Vec<(f64, f64)>, u32) {
        let h = 0.1;
        let (nx, ny) = ((60.0 / h) as usize, (40.0 / h) as usize);
        let isla = |x: f64, y: f64| (x - 30.0) * (x - 30.0) + (y - 20.0) * (y - 20.0) <= 25.0;
        let mut mat: Vec<bool> = (0..nx * ny).map(|k| !isla((k % nx) as f64 * h + h / 2.0, (k / nx) as f64 * h + h / 2.0)).collect();
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let mut pts: Vec<(f64, f64)> = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z != z || m.tramo.inicio().z != z {
                return;
            }
            let k = (num(m.longitud) / 0.1) as i64 + 1;
            for i in 1..=k {
                let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                let (px, py) = (num(q.x), num(q.y));
                pts.push((px, py));
                let (i0, i1) = (((px - r) / h).max(0.0) as usize, (((px + r) / h) as usize + 1).min(nx));
                let (j0, j1) = (((py - r) / h).max(0.0) as usize, (((py + r) / h) as usize + 1).min(ny));
                for j in j0..j1 {
                    for ii in i0..i1 {
                        let (cx, cy) = (ii as f64 * h + h / 2.0 - px, j as f64 * h + h / 2.0 - py);
                        if cx * cx + cy * cy <= r * r {
                            mat[j * nx + ii] = false;
                        }
                    }
                }
            }
        })
        .unwrap();
        let restos = (0..nx * ny)
            .filter(|&k| mat[k])
            .filter(|&k| {
                let (x, y) = ((k % nx) as f64 * h + h / 2.0, (k / nx) as f64 * h + h / 2.0);
                let (ex, ey) = (x.min(60.0 - x), y.min(40.0 - y));
                !(ex < r && ey < r && (ex - r) * (ex - r) + (ey - r) * (ey - r) > (r - 0.15) * (r - 0.15))
            })
            .count() as u32;
        (pts, restos)
    }

    /// Puntos de la región (grilla de 0,4) a más de r de todo punto de corte, sin las esquinas.
    fn sin_barrer_region(pts: &[(f64, f64)], r: f64) -> u32 {
        let mut sin = 0;
        let mut y: f64 = 0.2;
        while y < 40.0 {
            let mut x: f64 = 0.2;
            while x < 60.0 {
                let isla = (x - 30.0) * (x - 30.0) + (y - 20.0) * (y - 20.0) <= 25.0 - 0.05;
                let (ex, ey) = (x.min(60.0 - x), y.min(40.0 - y));
                let esquina = ex < r && ey < r && (ex - r) * (ex - r) + (ey - r) * (ey - r) > r * r - 0.3;
                if !isla && !esquina {
                    sin += !pts.iter().any(|&(px, py)| (px - x) * (px - x) + (py - y) * (py - y) <= r * r + 1e-6) as u32;
                }
                x += 0.4;
            }
            y += 0.4;
        }
        sin
    }

    #[test]
    fn dinamico_recorre_las_vueltas_y_baja_en_z() {
        // El dinámico: se posiciona en el offset, baja un nivel, recorre la figura entera
        // (vueltas del borde y de la isla), y así hasta el límite. Nada se recalcula.
        let dxf = "  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n60\n 20\n0\n 10\n60\n 20\n40\n 10\n0\n 20\n40\n  0\nCIRCLE\n 10\n30\n 20\n20\n 40\n5\n";
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let (mut e, _) = desde_dxf(dxf);
        let o = OpcionesVaciado { estrategia: EstrategiaCajera::Dinamico, acabados: 0, ..OpcionesVaciado::DE_FABRICA };
        let p = ParametrosCorte { profundidad: n(6), paso_z: n(2), vaciado: o, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut din = String::new();
        let mut w = escritor(|l: &[u8]| din.push_str(core::str::from_utf8(l).unwrap()), 3);
        vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        drop(w);
        // Nada muerde (el centro a 3 o más de las paredes y de la isla) y lo que va plano va en
        // un nivel: -2, -4 o -6, hasta el límite.
        let mut niveles = std::collections::BTreeSet::new();
        recorrer(din.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            if m.tipo == codigo_g::trayectoria::TipoMovimiento::Rapido || m.tramo.fin().z >= Q64::CERO {
                return;
            }
            for i in 0..=8 {
                let q = m.tramo.evaluar(Q64::de_fraccion(i, 8));
                let (x, y) = (num(q.x), num(q.y));
                let pared = x.min(60.0 - x).min(y).min(40.0 - y);
                let isla = ((x - 30.0) * (x - 30.0) + (y - 20.0) * (y - 20.0)).sqrt() - 5.0;
                assert!(pared >= 3.0 - 2e-3 && isla >= 3.0 - 2e-3, "muerde en ({x}, {y})");
            }
            if m.tramo.inicio().z == m.tramo.fin().z {
                niveles.insert((num(m.tramo.fin().z) * 1000.0).round() as i64);
            }
        })
        .unwrap();
        assert_eq!(niveles.into_iter().collect::<Vec<_>>(), [-6000, -4000, -2000], "cada vuelta plana en su nivel");
        // En el fondo no queda nada sin cortar (fuera de las esquinas, donde la fresa no llega).
        let (pts, restos) = barrido(&din, n(-6), 3.0);
        assert_eq!((sin_barrer_region(&pts, 3.0), restos), (0, 0), "el dinámico deja material");
        // Recorrer lo cargado es corto (el viejo, que recalculaba paso a paso, daba 4533 líneas
        // en un solo nivel).
        assert!(din.lines().count() < 3_000, "demasiadas líneas: {}", din.lines().count());
    }

    #[test]
    fn dinamico_pide_paso_menor_que_el_diametro() {
        let (mut e, _) = desde_dxf("  0\nCIRCLE\n 10\n0\n 20\n0\n 40\n20\n");
        let o = OpcionesVaciado { estrategia: EstrategiaCajera::Dinamico, paso: n(6), ..OpcionesVaciado::DE_FABRICA };
        let p = ParametrosCorte { profundidad: n(2), vaciado: o, ..ParametrosCorte::default() };
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        assert!(matches!(validar(&p), Err(ErrorGenerar::Parametro(m)) if m.contains("menor que el diámetro")));
        // Un poco menos sí.
        let p = ParametrosCorte { vaciado: OpcionesVaciado { paso: n(5), ..o }, ..p };
        validar(&p).unwrap();
        let mut w = escritor(|_: &[u8]| {}, 3);
        vaciar(&mut e, &mut c, &p, &mut w).unwrap();
    }
}
