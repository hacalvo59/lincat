//! Proceso de mecanizado: material, setup y operaciones ordenadas, cada una
//! con su tipo, capa del dibujo, herramienta y profundidad. Genera el programa
//! completo (con cambio de herramienta solo cuando cambia) y se guarda en un
//! archivo de texto (`pieza.proceso`, junto al dibujo).
//!
//! ```text
//! material.nombre = MDF
//! material.largo = 600          # X
//! material.ancho = 400          # Y
//! material.espesor = 18         # Z
//! material.grupo = acero        # opcional: madera (si no está) | plastico | aluminio | cobre
//!                               #   | fundicion | acero | inoxidable — manda en los datos de corte
//! setup.origen = esquina        # esquina | centro
//! setup.z_seguro = 5
//! setup.sobrepasada = 0.5       # cuánto pasa por debajo en los cortes pasantes
//! setup.sujecion = bridas       # opcional: ninguna (si no está) | morsa | bridas
//! setup.sujecion.alto = 15      # morsa: lo que asoma el bloque; bridas: su alto sobre la cara
//! setup.sujecion.largo = 60     # morsa: largo de las mordazas; bridas: largo de cada una
//! setup.sujecion.ancho = 20     # morsa: grueso de las mordazas; bridas: ancho de cada una
//! setup.sujecion.entra = 15     # bridas: cuánto entran sobre el bloque
//! setup.sujecion.cantidad = 2   # bridas: 2 o 4
//!
//! [operacion]
//! nombre = Agujeros
//! tipo = perforado              # perforado | grabado | interior | exterior
//! capa = AGUJEROS               # vacío = todas las capas
//! herramienta = 4
//! profundidad = pasante         # pasante | 3.5
//! sentido = concordante
//! activa = si
//! puentes = 4                  # solo contornos; 0 = ninguno
//! ```

use crate::biblioteca::{leer_decimal, Biblioteca};
use crate::material::{Enfriado, GrupoMaterial};
use crate::contorno::{Contorno, Elemento, Figura};
use crate::vuelta::cortar;
use crate::generador::{escritor, validar, ErrorGenerar, Lado, ParametrosCorte, Sentido};
use crate::herramienta::{CorteLateral, Herramienta, TipoHerramienta};
use crate::lista::ListaFija;
use crate::nombre::Nombre;
use crate::sujecion::{ErrorSujecion, Sujecion, TipoSujecion};
use core::fmt;
use motor::q64::{Caja3, Punto2, Punto3, Q64};

pub const MAX_OPERACIONES: usize = 32;
/// Agujeros que se ordenan juntos (de a tantos se perfora).
pub const TANDA_AGUJEROS: usize = 1024;
pub const MAX_CAPAS: usize = 32;

/// Punto suelto del dibujo con su capa (agujeros a perforar).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PuntoCapa {
    pub p: Punto2,
    pub capa: Nombre,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Material {
    pub nombre: Nombre,
    pub largo: Q64,
    pub ancho: Q64,
    pub espesor: Q64,
    /// El grupo: cada herramienta toma sus datos de corte para él y el refrigerante sale de
    /// él (si la operación no dice otro).
    pub grupo: GrupoMaterial,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Origen {
    /// El cero de pieza en la esquina inferior izquierda del material (sobre la cara de arriba).
    Esquina,
    /// En el centro del material (sobre la cara de arriba).
    Centro,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub origen: Origen,
    /// Cara de la pieza que se mecaniza (su croquis se recorre en su trama uv).
    pub cara: CaraMecanizado,
    /// Un canto (frente, atrás, izquierda, derecha) de costado desde arriba, con cabezal
    /// lateral: el mismo recorrido, escrito en la trama de la cara de arriba. Sin esto, se da
    /// vuelta la pieza.
    pub lateral: bool,
    pub z_seguro: Q64,
    /// Cuánto pasa por debajo del material en los cortes pasantes.
    pub sobrepasada: Q64,
    /// El origen de trabajo del control: 1 = G54 … 6 = G59. Cada cara (cada vez que se da
    /// vuelta la pieza) puede ir con el suyo; el CAM lo escribe y no lo mueve.
    pub origen_trabajo: u8,
    /// Lo que el material sobra arriba de la pieza (mm; 0 = la cara de arriba ya es la de
    /// la pieza). El bloque sube eso sobre z = 0 y el planeado lo saca.
    pub sobreespesor: Q64,
    /// Cómo llega la máquina a la cara (lo pone [`Proceso::segun_maquina`] al generar, con la
    /// ficha de la máquina; no se guarda con el proceso).
    pub llegada: Llegada,
    /// Con qué se agarra el bloque a la mesa (la morsa o las bridas): los retiros pasan por
    /// arriba y la verificación marca la herramienta que la toca.
    pub sujecion: Sujecion,
}

/// Cómo llega la máquina a la cara que se mecaniza ([`crate::maquina::Maquina::alcanza`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Llegada {
    /// Se da vuelta la pieza (o el cabezal lateral que se marca a mano, con `lateral`).
    #[default]
    DadaVuelta,
    /// El cabezal se inclina hasta apuntar a la cara.
    Cabezal,
    /// La mecha horizontal de ese T (del bloque de perforado) apunta a la cara: solo perfora.
    Puesto(u32),
    /// La mesa se inclina hasta poner la cara arriba.
    Mesa,
}

/// El origen de trabajo escrito («G55» o «55»): 1 = G54 … 6 = G59.
pub fn origen_de(v: &str) -> Option<u8> {
    let v = v.trim();
    let v = v.strip_prefix('G').or_else(|| v.strip_prefix('g')).unwrap_or(v);
    let n: u8 = v.parse().ok()?;
    (54..=59).contains(&n).then(|| n - 53)
}

/// Cara de la pieza que se mecaniza (la que queda arriba en la máquina).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CaraMecanizado {
    Arriba,
    Abajo,
    Frente,
    Atras,
    Izquierda,
    Derecha,
}

pub const CARAS_MECANIZADO: [CaraMecanizado; 6] =
    [CaraMecanizado::Arriba, CaraMecanizado::Abajo, CaraMecanizado::Frente, CaraMecanizado::Atras, CaraMecanizado::Izquierda, CaraMecanizado::Derecha];

impl CaraMecanizado {
    /// Ejes de la máquina (U, V, W) en el mundo para esta cara: W apunta a la herramienta;
    /// (U, V, W) es derecho (la pieza se da vuelta, no se espeja).
    pub const fn ejes(self) -> [[i8; 3]; 3] {
        match self {
            CaraMecanizado::Arriba => [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
            CaraMecanizado::Abajo => [[1, 0, 0], [0, -1, 0], [0, 0, -1]],
            CaraMecanizado::Frente => [[1, 0, 0], [0, 0, 1], [0, -1, 0]],
            CaraMecanizado::Atras => [[-1, 0, 0], [0, 0, 1], [0, 1, 0]],
            CaraMecanizado::Izquierda => [[0, -1, 0], [0, 0, 1], [-1, 0, 0]],
            CaraMecanizado::Derecha => [[0, 1, 0], [0, 0, 1], [1, 0, 0]],
        }
    }

    /// ¿Es un canto (mira de costado)?
    pub const fn es_canto(self) -> bool {
        !matches!(self, CaraMecanizado::Arriba | CaraMecanizado::Abajo)
    }

    /// La trama para escribir desde arriba lo recorrido en esta cara: el bloque mide `m`
    /// (largo X, ancho Y, espesor Z del mundo); el cero de la cara es su esquina y el de arriba,
    /// la esquina de abajo a la izquierda a la altura de la cara de arriba.
    pub fn trama_desde_arriba(self, m: [Q64; 3]) -> crate::generador::Trama {
        let e = self.ejes();
        // El origen de la cara en el mundo (su esquina).
        let o = |i: usize| if e[0][i] < 0 || e[1][i] < 0 || e[2][i] > 0 { m[i] } else { Q64::CERO };
        let eje = |k: usize| {
            let j = (0..3).find(|&j| e[k][j] != 0).unwrap_or(k);
            (j as u8, e[k][j], o(j) - if j == 2 { m[2] } else { Q64::CERO })
        };
        crate::generador::Trama { ejes: [eje(0), eje(1), eje(2)] }
    }

    /// Las medidas del bloque en el mundo (largo X, ancho Y, espesor Z) desde las que se ven
    /// desde esta cara (largo U, ancho V, alto W).
    pub fn medidas_mundo(self, en_cara: [Q64; 3]) -> [Q64; 3] {
        let e = self.ejes();
        core::array::from_fn(|j| (0..3).find(|&k| e[k][j] != 0).map_or(Q64::CERO, |k| en_cara[k]))
    }

    pub fn nombre(self) -> &'static str {
        match self {
            CaraMecanizado::Arriba => "Arriba",
            CaraMecanizado::Abajo => "Abajo",
            CaraMecanizado::Frente => "Frente",
            CaraMecanizado::Atras => "Atrás",
            CaraMecanizado::Izquierda => "Izquierda",
            CaraMecanizado::Derecha => "Derecha",
        }
    }
    fn clave(self) -> &'static str {
        match self {
            CaraMecanizado::Arriba => "arriba",
            CaraMecanizado::Abajo => "abajo",
            CaraMecanizado::Frente => "frente",
            CaraMecanizado::Atras => "atras",
            CaraMecanizado::Izquierda => "izquierda",
            CaraMecanizado::Derecha => "derecha",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoOperacion {
    /// Puntos y círculos de la capa: se perforan en su centro.
    Perforado,
    /// Sobre la línea.
    Grabado,
    /// Rebaja todo el interior de los contornos (respetando las islas).
    Vaciado,
    /// Se recortan los huecos (contornos por dentro).
    ContornoInterior,
    /// Se recorta la pieza (por fuera; sus agujeros por dentro).
    ContornoExterior,
    /// Deja plana la cara de arriba del material.
    Planeado,
    /// Fresado circular de los agujeros (Circle Mill).
    FresadoCircular,
    /// Mandrinado helicoidal de los agujeros (Helix Bore).
    MandrinadoHelicoidal,
    /// Fresado de rosca, interior o exterior (Thread Mill).
    FresadoRosca,
    /// Ranuras: óvalos de dos rectas y dos semicírculos (Slot Mill).
    Ranura,
    /// Tallado de superficies: el relieve de la cara (del diseño), en desbaste por niveles o
    /// acabado en filas.
    Relieve,
    /// Tallado en V: la fresa en V sigue la línea del medio de los contornos cerrados de la capa
    /// (letras, filetes) y baja según su ancho; la profundidad es el tope (más ancho, fondo
    /// plano).
    TalladoV,
    /// Sierra: el disco corta cada recta de la capa en una pasada. Pasante corta de borde a
    /// borde (entra y sale por afuera); con profundidad, ranura sin pasarse de la línea (ver
    /// `trayectorias::sierra`). Solo rectas.
    Sierra,
}

/// Cómo se talla el relieve (el paso lateral y el sobremetal son los de la operación).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RelieveOp {
    /// Acabado en filas (si no, desbaste por niveles).
    pub acabado: bool,
    /// Filas a lo largo de Y (si no, de X).
    pub en_y: bool,
    /// El desbaste por el tensor: cada nivel es un vaciado de hojas de bits, del centro hacia
    /// afuera (solo con `acabado` en falso).
    pub tensor: bool,
}

impl RelieveOp {
    pub const DE_FABRICA: RelieveOp = RelieveOp { acabado: true, en_y: false, tensor: false };

    /// La clave de la estrategia en el archivo.
    pub fn clave(&self) -> &'static str {
        match (self.acabado, self.tensor) {
            (true, _) => "acabado",
            (false, false) => "desbaste",
            (false, true) => "tensor",
        }
    }

    /// La estrategia de su clave (y la dirección como estaba).
    pub fn con_clave(self, clave: &str) -> Option<RelieveOp> {
        let (acabado, tensor) = match clave {
            "acabado" => (true, false),
            "desbaste" => (false, false),
            "tensor" => (false, true),
            _ => return None,
        };
        Some(RelieveOp { acabado, tensor, ..self })
    }
}

/// Refrigerante de una operación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refrigerante {
    /// El que pide el material de la pieza (ver [`GrupoMaterial::enfriado`]): la madera, seco.
    DelMaterial,
    Ninguno,
    /// M8.
    Inundacion,
    /// M7.
    Niebla,
}

impl Refrigerante {
    /// El que va de verdad con el material `g`.
    pub fn para(self, g: GrupoMaterial) -> Refrigerante {
        match self {
            Refrigerante::DelMaterial => match g.enfriado() {
                Enfriado::Seco => Refrigerante::Ninguno,
                Enfriado::Niebla => Refrigerante::Niebla,
                Enfriado::Inundacion => Refrigerante::Inundacion,
            },
            r => r,
        }
    }
}

/// Alturas de enlace de una operación, absolutas (mm, Z del cero de pieza).
/// `None` = la del setup (retiro = Z seguro) o ninguna (despeje, plano de avance).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EnlaceOp {
    /// Solo al principio y al final de la operación.
    pub despeje: Option<Q64>,
    /// Adonde sube entre contornos y pasadas.
    pub retiro: Option<Q64>,
    /// Hasta ahí baja en rápido; desde ahí, al avance de bajada.
    pub plano_avance: Option<Q64>,
    /// La superficie desde donde se mide la profundidad.
    pub tope: Q64,
}

impl EnlaceOp {
    /// Las alturas de siempre: retiro = Z seguro, sin despeje ni plano de avance, tope 0.
    pub const DEL_SETUP: EnlaceOp = EnlaceOp { despeje: None, retiro: None, plano_avance: None, tope: Q64::CERO };
}

// El pedido del generador (cómo perforar, cómo planear) vive con el generador; el proceso lo usa
// y lo re-exporta (2026-12-06).
pub use trayectorias::pedido::{CicloPerforado, OrdenPuntos, ParamPlaneado, Perforado, CICLOS, ORDENES};

/// Parámetros de una cajera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParamCajera {
    pub sobremetal_pared: Q64,
    pub sobremetal_piso: Q64,
    /// Bajada por nivel (0 = el paso Z de la herramienta).
    pub paso_z: Q64,
    pub pasadas_z_acabado: u8,
    pub paso_z_acabado: Q64,
    /// Estrategia, paso entre filas, vueltas de acabado y hélice de entrada.
    pub opciones: crate::generador::OpcionesVaciado,
}

impl ParamCajera {
    pub const DE_FABRICA: ParamCajera = ParamCajera {
        sobremetal_pared: Q64::CERO,
        sobremetal_piso: Q64::CERO,
        paso_z: Q64::CERO,
        pasadas_z_acabado: 0,
        paso_z_acabado: Q64::CERO,
        opciones: crate::generador::OpcionesVaciado::DE_FABRICA,
    };
}

/// Chaflán 2D, con una fresa de punta cónica.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Chaflan {
    /// Ancho del chaflán sobre la cara de arriba (mm).
    pub ancho: Q64,
    /// Cuánto más baja la punta que el fondo del chaflán (mm): así no corta con la
    /// punta, que es frágil.
    pub punta: Q64,
}

/// Redondeo o chaflán de la boca de un contorno (de un maquinado del diseño). La forma la da
/// la fresa (en V, de redondear, esférica): una sola vuelta por la figura, del lado que
/// corresponde y a la profundidad de la medida. El chaflán con fresa en V es el chaflán 2D.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Perfil {
    /// Radio del redondeo, o ancho (= alto) del chaflán (mm).
    pub medida: Q64,
    pub chaflan: bool,
    /// A qué profundidad está la boca, desde la cara (mm; 0 = en la cara).
    pub desde: Q64,
}

/// La fresa en un chaflán: distancia del centro a la arista y profundidad de la punta.
/// Con un cono de semiángulo θ (punta aguda): o = t·tan θ, D = w/tan θ + t, y el cono
/// tiene que alcanzar: w + t·tan θ ≤ radio.
pub fn geometria_chaflan(c: &Chaflan, h: &Herramienta) -> Result<(Q64, Q64), &'static str> {
    let tan = h.tan_medio_angulo_punta().ok_or("el chaflán necesita una fresa con punta cónica (en V o avellanador)")?;
    if c.ancho <= Q64::CERO || c.punta < Q64::CERO {
        return Err("el chaflán necesita un ancho mayor que cero y la punta no puede ser negativa");
    }
    if tan <= Q64::CERO {
        return Err("el ángulo de la punta de la fresa no sirve para un chaflán");
    }
    let o = c.punta * tan;
    if c.ancho + o > h.radio() {
        return Err("el chaflán (ancho más punta) no entra en el cono de la fresa: achicalo o usá una fresa más grande");
    }
    Ok((o, c.ancho / tan + c.punta))
}

/// Parámetros de un contorno: sobremetales, pasadas
/// laterales y pasadas en Z.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParamContorno {
    /// Lo que queda en la pared y en el piso (mm).
    pub sobremetal_pared: Q64,
    pub sobremetal_piso: Q64,
    /// Pasadas laterales de desbaste (1 = una sola) y su separación.
    pub pasadas_desbaste: u8,
    pub separacion_desbaste: Q64,
    /// Pasadas laterales de acabado (después del desbaste) y su separación.
    pub pasadas_acabado: u8,
    pub separacion_acabado: Q64,
    /// Las de acabado, de una vez a toda la profundidad.
    pub acabado_solo_al_fondo: bool,
    /// Bajada por nivel (0 = el paso Z de la herramienta).
    pub paso_z: Q64,
    /// Pasadas de acabado en Z al final de la profundidad y su paso.
    pub pasadas_z_acabado: u8,
    pub paso_z_acabado: Q64,
    /// Entrada, salida y solape.
    pub entrada_salida: crate::generador::EntradaSalida,
    /// Quién compensa el radio.
    pub compensacion: crate::generador::TipoCompensacion,
    /// Las esquinas de afuera: con arco (todas o las agudas) o vivas.
    pub esquinas: crate::generador::Esquinas,
    /// Chaflán 2D (en vez de un contorno común).
    pub chaflan: Option<Chaflan>,
    /// Redondeo o chaflán en escalones (de un maquinado del diseño).
    pub perfil: Option<Perfil>,
}

impl ParamContorno {
    pub const DE_FABRICA: ParamContorno = ParamContorno {
        sobremetal_pared: Q64::CERO,
        sobremetal_piso: Q64::CERO,
        pasadas_desbaste: 1,
        separacion_desbaste: Q64::CERO,
        pasadas_acabado: 0,
        separacion_acabado: Q64::CERO,
        acabado_solo_al_fondo: false,
        paso_z: Q64::CERO,
        pasadas_z_acabado: 0,
        paso_z_acabado: Q64::CERO,
        entrada_salida: crate::generador::EntradaSalida::NINGUNA,
        compensacion: crate::generador::TipoCompensacion::Computadora,
        esquinas: crate::generador::Esquinas::Todas,
        chaflan: None,
        perfil: None,
    };
}

/// «largo perpendicular(si|no) radio barrido» de una guía en el archivo.
fn leer_guia(v: &str) -> Option<crate::generador::Guia> {
    let mut p = v.split_whitespace();
    let largo = leer_decimal(p.next()?)?;
    let perpendicular = match p.next()? {
        "si" | "sí" => true,
        "no" => false,
        _ => return None,
    };
    let radio = leer_decimal(p.next()?)?;
    let barrido = leer_decimal(p.next()?)?;
    p.next().is_none().then_some(crate::generador::Guia { largo_recta: largo, perpendicular, radio_arco: radio, barrido_arco: barrido })
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Profundidad {
    /// Espesor del material + sobrepasada.
    Pasante,
    Fija(Q64),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Operacion {
    pub nombre: Nombre,
    pub tipo: TipoOperacion,
    /// Capa del dibujo (vacío = todas).
    pub capa: Nombre,
    /// Número T de la herramienta.
    pub herramienta: u32,
    pub profundidad: Profundidad,
    pub sentido: Sentido,
    /// Si se incluye en el programa.
    pub activa: bool,
    /// Operaciones 3D: distancia entre pasadas (mm; 0 = automática).
    pub paso_lateral: Q64,
    /// Desbaste 3D: material que deja para el acabado (mm; solo si hay acabado 3D).
    pub sobremetal: Q64,
    /// Contornos pasantes: puentes por pieza que la dejan sujeta (0 = ninguno).
    pub puentes: u8,
    /// Alturas de enlace (Linking Parameters).
    pub enlace: EnlaceOp,
    pub refrigerante: Refrigerante,
    /// Perforado: ciclo, picoteo, espera, retorno, orden.
    pub perforado: Perforado,
    /// Contornos: sobremetales, pasadas laterales y en Z.
    pub contorno: ParamContorno,
    /// Cajeras (vaciado): estrategia, paso, acabado, hélice, sobremetales y Z.
    pub cajera: ParamCajera,
    /// Planeado: paso, sobrepaso, extensión y sentido.
    pub planeado: ParamPlaneado,
    /// Fresado circular, helicoidal, rosca y ranura.
    pub agujeros: crate::agujeros::ParamAgujeros,
    /// Grabado: ancho de línea con fresa en V (0 = la profundidad tal cual).
    pub grabado_ancho: Q64,
    /// Relieve: desbaste o acabado y la dirección de las filas.
    pub relieve: RelieveOp,
    /// Un maquinado en una pared: su figura va en la trama de la pared y se escribe en la de
    /// la cara (de costado). `None`: en la de la cara.
    pub trama: Option<crate::generador::Trama>,
    /// Texto en el programa: una línea de G-code que va antes de la operación (tras su
    /// comentario) y otra después (vacías, nada). Se escriben tal cual.
    pub texto_antes: TextoPrograma,
    pub texto_despues: TextoPrograma,
    /// Puntos de referencia: adonde va la herramienta antes de empezar y al terminar.
    pub referencia: Referencia,
}

/// Puntos de referencia de una operación (en el plano del dibujo, desde el cero de pieza): la
/// herramienta sube al retiro y va en rápido a la entrada antes de empezar, y a la salida al
/// terminar. `None`: no va.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Referencia {
    pub entrada: Option<Punto2>,
    pub salida: Option<Punto2>,
}

impl Referencia {
    pub const NINGUNA: Referencia = Referencia { entrada: None, salida: None };
}

/// Una línea de G-code del usuario (64 bytes).
pub type TextoPrograma = fijos::nombre::Texto<64>;

/// ¿La línea sirve como G-code? (Vacía sirve: no se escribe.) Si no, el motivo.
pub fn validar_texto_programa(t: &str) -> Result<(), &'static str> {
    let t = t.trim();
    if t.is_empty() {
        return Ok(());
    }
    if t.contains('\n') || t.contains('\r') {
        return Err("una sola línea");
    }
    crate::gcode::parsear_linea(t.as_bytes(), 1).map(|_| ()).map_err(|_| "no es una línea de G-code válida")
}

impl Operacion {
    pub fn nueva(tipo: TipoOperacion, capa: Nombre, herramienta: u32) -> Self {
        Self {
            nombre: Nombre::nuevo(nombre_tipo(tipo)),
            tipo,
            capa,
            herramienta,
            profundidad: Profundidad::Pasante,
            sentido: Sentido::Concordante,
            activa: true,
            paso_lateral: Q64::CERO,
            sobremetal: Q64::de_fraccion(3, 10),
            puentes: puentes_de(tipo),
            enlace: EnlaceOp::DEL_SETUP,
            refrigerante: Refrigerante::DelMaterial,
            perforado: Perforado::DE_FABRICA,
            contorno: ParamContorno::DE_FABRICA,
            cajera: ParamCajera::DE_FABRICA,
            planeado: ParamPlaneado::DE_FABRICA,
            agujeros: crate::agujeros::ParamAgujeros::DE_FABRICA,
            grabado_ancho: Q64::CERO,
            relieve: RelieveOp::DE_FABRICA,
            texto_antes: TextoPrograma::VACIO,
            texto_despues: TextoPrograma::VACIO,
            referencia: Referencia::NINGUNA,
            trama: None,
        }
    }
}

/// Puentes de fábrica: los contornos exteriores sueltan la pieza.
pub const fn puentes_de(t: TipoOperacion) -> u8 {
    if matches!(t, TipoOperacion::ContornoExterior) { 4 } else { 0 }
}

/// Lo más que se aceptan por contorno.
pub const MAX_PUENTES: u8 = 32;

/// La profundidad (el tope) que se propone para el tallado en V (mm).
pub const PROFUNDIDAD_EN_V: i64 = 3;

/// Nombres de los tipos (para la UI y el archivo).
pub const fn nombre_tipo(t: TipoOperacion) -> &'static str {
    match t {
        TipoOperacion::Perforado => "Perforado",
        TipoOperacion::Grabado => "Grabado",
        TipoOperacion::Vaciado => "Vaciado",
        TipoOperacion::ContornoInterior => "Contorno interior",
        TipoOperacion::ContornoExterior => "Contorno exterior",
        TipoOperacion::Planeado => "Planeado",
        TipoOperacion::FresadoCircular => "Fresado circular",
        TipoOperacion::MandrinadoHelicoidal => "Mandrinado helicoidal",
        TipoOperacion::FresadoRosca => "Fresado de rosca",
        TipoOperacion::Ranura => "Ranura",
        TipoOperacion::Relieve => "Relieve",
        TipoOperacion::TalladoV => "Tallado en V",
        TipoOperacion::Sierra => "Sierra",
    }
}

/// Los tipos. El orden es el de la huella de las operaciones del gestor: lo nuevo
/// va al final para que las huellas de siempre no cambien.
pub const TIPOS_OPERACION: [TipoOperacion; 13] = [
    TipoOperacion::Perforado,
    TipoOperacion::Grabado,
    TipoOperacion::Vaciado,
    TipoOperacion::ContornoInterior,
    TipoOperacion::ContornoExterior,
    TipoOperacion::Planeado,
    TipoOperacion::FresadoCircular,
    TipoOperacion::MandrinadoHelicoidal,
    TipoOperacion::FresadoRosca,
    TipoOperacion::Ranura,
    TipoOperacion::Relieve,
    TipoOperacion::TalladoV,
    TipoOperacion::Sierra,
];

/// El lugar de un tipo en el orden recomendado de las operaciones: el de [`TIPOS_OPERACION`],
/// salvo el relieve, que va con los vaciados (antes de los contornos que sueltan la pieza), y el
/// tallado en V, que va con los grabados.
pub fn orden_recomendado(t: TipoOperacion) -> usize {
    let t = match t {
        TipoOperacion::Relieve => TipoOperacion::Vaciado,
        TipoOperacion::TalladoV => TipoOperacion::Grabado,
        t => t,
    };
    TIPOS_OPERACION.iter().position(|x| *x == t).unwrap_or(0)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Proceso {
    pub material: Material,
    pub setup: Setup,
    pub operaciones: ListaFija<Operacion, MAX_OPERACIONES>,
    /// La máquina acepta ciclos fijos de perforado (G81…); si no, se expanden en G0/G1.
    pub ciclos_fijos: bool,
    /// Lugares del almacén de la máquina (un centro de mecanizado; 0 = sin almacén). Con
    /// almacén, cada cambio deja preparada la herramienta siguiente y pide el largo (G43, y G49
    /// al terminar); un T que no entra en el almacén no se genera. No va al archivo: lo
    /// da la máquina del taller al generar.
    pub almacen: u32,
}

impl Default for Proceso {
    fn default() -> Self {
        Self {
            material: Material { nombre: Nombre::nuevo("MDF"), largo: Q64::de_entero(600), ancho: Q64::de_entero(400), espesor: Q64::de_entero(18), grupo: GrupoMaterial::Madera },
            setup: Setup { origen: Origen::Esquina, cara: CaraMecanizado::Arriba, lateral: false, z_seguro: Q64::de_entero(5), sobrepasada: Q64::de_fraccion(1, 2), origen_trabajo: 1, sobreespesor: Q64::CERO, llegada: Llegada::DadaVuelta, sujecion: Sujecion::NINGUNA },
            operaciones: ListaFija::nueva(),
            ciclos_fijos: false,
            almacen: 0,
        }
    }
}

/// Resumen de una capa del dibujo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct InfoCapa {
    pub nombre: Nombre,
    pub figuras: u32,
    pub circulos: u32,
    pub puntos: u32,
}

fn misma_capa(a: &Nombre, b: &Nombre) -> bool {
    let (a, b) = (a.como_str(), b.como_str());
    a.len() == b.len() && a.chars().zip(b.chars()).all(|(x, y)| x.to_lowercase().eq(y.to_lowercase()))
}

fn contiene_palabra(nombre: &Nombre, palabras: &[&str]) -> bool {
    let mut b = [0u8; 32];
    let s = nombre.como_str().as_bytes();
    let n = s.len().min(32);
    for i in 0..n {
        b[i] = s[i].to_ascii_uppercase();
    }
    let s = &b[..n];
    palabras.iter().any(|p| s.windows(p.len()).any(|w| w == p.as_bytes()))
}

/// Capas del dibujo (en orden de aparición) con sus cantidades.
pub fn capas_del_dibujo(elementos: &[Elemento], puntos: &[PuntoCapa]) -> ListaFija<InfoCapa, MAX_CAPAS> {
    let mut capas: ListaFija<InfoCapa, MAX_CAPAS> = ListaFija::nueva();
    let mut anotar = |nombre: &Nombre, circulo: bool, punto: bool| {
        let posicion = capas.iter().position(|c| misma_capa(&c.nombre, nombre));
        if let Some(i) = posicion {
            let Some(c) = capas.iter_mut().nth(i) else { return };
            c.figuras += (!punto) as u32;
            c.circulos += circulo as u32;
            c.puntos += punto as u32;
        } else {
            let _ = capas.agregar(InfoCapa { nombre: *nombre, figuras: (!punto) as u32, circulos: circulo as u32, puntos: punto as u32 });
        }
    };
    for e in elementos {
        anotar(&e.capa, e.figura.es_circulo(), false);
    }
    for p in puntos {
        anotar(&p.capa, false, true);
    }
    capas
}

/// Caja del dibujo (min, max). `None` si está vacío.
pub fn caja_dibujo(elementos: &[Elemento], puntos: &[PuntoCapa]) -> Option<(Punto2, Punto2)> {
    let mut c: Option<(Punto2, Punto2)> = None;
    let mut incluir = |p: Punto2| {
        c = Some(match c {
            None => (p, p),
            Some((a, b)) => (Punto2::new(a.x.min(p.x), a.y.min(p.y)), Punto2::new(b.x.max(p.x), b.y.max(p.y))),
        });
    };
    for e in elementos {
        match e.figura {
            Figura::Linea { a, b } => {
                incluir(a);
                incluir(b);
            }
            // Arcos: extremos y los cuadrantes que cruza el barrido (caja exacta).
            Figura::Arco { c, r, ang, barrido } => {
                incluir(e.figura.inicio());
                incluir(e.figura.fin());
                let (lo, hi) = if barrido >= Q64::CERO { (ang, ang + barrido) } else { (ang + barrido, ang) };
                let mut k = (lo / Q64::PI_2).piso();
                loop {
                    let a = Q64::PI_2 * Q64::de_entero(k);
                    if a > hi {
                        break;
                    }
                    if a >= lo {
                        incluir(c.polar(r, a));
                    }
                    k += 1;
                }
            }
        }
    }
    for p in puntos {
        incluir(p.p);
    }
    c
}

impl Proceso {
    /// Propone un proceso para un dibujo: material que lo contiene (desde el
    /// origen del dibujo, con 10 mm de margen) y una operación por capa, según
    /// el nombre (AGUJEROS → perforado con broca, GRABADO → grabado, INTERIOR →
    /// contorno interior, el resto → contorno exterior). Ordena perforados,
    /// grabados, interiores y por último los exteriores.
    pub fn proponer(elementos: &[Elemento], puntos: &[PuntoCapa], biblioteca: &Biblioteca) -> Proceso {
        let mut p = Proceso::default();
        if let Some((_, max)) = caja_dibujo(elementos, puntos) {
            let margen = Q64::de_entero(10);
            p.material.largo = (max.x + margen).max(Q64::de_entero(10));
            p.material.ancho = (max.y + margen).max(Q64::de_entero(10));
        }
        let activa = biblioteca.activa.or(biblioteca.en(0).map(|f| f.numero_t)).unwrap_or(1);
        let de_tipo = |t: TipoHerramienta| biblioteca.iter().find(|f| f.herramienta.tipo == t).map(|f| f.numero_t);
        // La fresa en V: corta de costado y tiene punta cónica.
        let en_v = biblioteca.iter().find(|f| f.herramienta.corte_lateral == CorteLateral::Si && f.herramienta.tan_medio_angulo_punta().is_some_and(|t| t > Q64::CERO)).map(|f| f.numero_t);
        let capas = capas_del_dibujo(elementos, puntos);
        // Caja de cada capa.
        let caja_capa = |c: &InfoCapa| -> Option<(Punto2, Punto2)> {
            let mut caja: Option<(Punto2, Punto2)> = None;
            for e in elementos.iter().filter(|e| misma_capa(&e.capa, &c.nombre)) {
                if let Some((a, b)) = caja_dibujo(core::slice::from_ref(e), &[]) {
                    caja = Some(match caja {
                        None => (a, b),
                        Some((x, y)) => (Punto2::new(x.x.min(a.x), x.y.min(a.y)), Punto2::new(y.x.max(b.x), y.y.max(b.y))),
                    });
                }
            }
            caja
        };
        let area = |c: &InfoCapa| caja_capa(c).map_or(Q64::MAX, |(a, b)| (b.x - a.x) * (b.y - a.y));
        // ¿La caja de `c` queda dentro de la de otra capa? Entonces es un hueco.
        let dentro_de_otra = |c: &InfoCapa| -> bool {
            let Some((a, b)) = caja_capa(c) else { return false };
            capas.iter().any(|o| {
                !misma_capa(&o.nombre, &c.nombre)
                    && caja_capa(o).is_some_and(|(oa, ob)| oa.x < a.x && oa.y < a.y && ob.x > b.x && ob.y > b.y)
            })
        };
        let tipo_de = |c: &InfoCapa| -> TipoOperacion {
            let solo_agujeros = c.figuras == c.circulos && c.figuras + c.puntos > 0;
            if contiene_palabra(&c.nombre, &["AGUJ", "PERF", "TALAD", "DRILL", "HOLE"]) || solo_agujeros {
                TipoOperacion::Perforado
            } else if contiene_palabra(&c.nombre, &["SIERRA", "SAW", "DISCO"]) {
                TipoOperacion::Sierra
            } else if contiene_palabra(&c.nombre, &["TALLA", "EN V", "EN_V", "VCARV", "V-CARV", "V CARV"]) {
                TipoOperacion::TalladoV
            } else if contiene_palabra(&c.nombre, &["GRAB", "ENGRAV", "TEXT", "MARC"]) {
                TipoOperacion::Grabado
            } else if contiene_palabra(&c.nombre, &["VACI", "BOLS", "CAJA", "POCKET", "REBAJ"]) {
                TipoOperacion::Vaciado
            } else if contiene_palabra(&c.nombre, &["INT", "HUECO", "CALAD"]) || dentro_de_otra(c) {
                TipoOperacion::ContornoInterior
            } else {
                TipoOperacion::ContornoExterior
            }
        };
        // Orden: por tipo y, dentro del tipo, de la capa más chica a la más grande
        // (lo de adentro antes que lo que lo contiene).
        let mut orden: [usize; MAX_CAPAS] = [0; MAX_CAPAS];
        let n = capas.len();
        for (i, o) in orden.iter_mut().enumerate().take(n) {
            *o = i;
        }
        let clave = |i: usize| {
            let c = capas.iter().nth(i).copied();
            c.map_or((4, Q64::MAX), |c| (orden_recomendado(tipo_de(&c)), area(&c)))
        };
        for i in 1..n {
            let mut j = i;
            while j > 0 && clave(orden[j]) < clave(orden[j - 1]) {
                orden.swap(j, j - 1);
                j -= 1;
            }
        }
        for &i in &orden[..n] {
            let Some(c) = capas.iter().nth(i) else { continue };
            let tipo = tipo_de(c);
            let herramienta = match tipo {
                TipoOperacion::Perforado => de_tipo(TipoHerramienta::Broca).unwrap_or(activa),
                TipoOperacion::Grabado => de_tipo(TipoHerramienta::Grabador).unwrap_or(activa),
                TipoOperacion::TalladoV => en_v.or(de_tipo(TipoHerramienta::Grabador)).unwrap_or(activa),
                TipoOperacion::Sierra => de_tipo(TipoHerramienta::Sierra).unwrap_or(activa),
                _ => activa,
            };
            let mut op = Operacion::nueva(tipo, c.nombre, herramienta);
            if tipo == TipoOperacion::Grabado {
                op.profundidad = Profundidad::Fija(Q64::UNO);
            }
            if tipo == TipoOperacion::TalladoV {
                op.profundidad = Profundidad::Fija(Q64::de_entero(PROFUNDIDAD_EN_V));
            }
            if !c.nombre.esta_en_blanco() {
                // "Perforado · AGUJEROS"
                let mut b = [0u8; 64];
                let mut k = 0;
                for parte in [nombre_tipo(tipo), " · ", c.nombre.como_str()] {
                    let m = parte.len().min(64 - k);
                    b[k..k + m].copy_from_slice(&parte.as_bytes()[..m]);
                    k += m;
                }
                while core::str::from_utf8(&b[..k]).is_err() {
                    k -= 1;
                }
                op.nombre = Nombre::nuevo(core::str::from_utf8(&b[..k]).unwrap_or(""));
            }
            let _ = p.operaciones.agregar(op);
        }
        p
    }

    pub fn profundidad(&self, op: &Operacion) -> Q64 {
        match op.profundidad {
            Profundidad::Pasante => self.material.espesor + self.setup.sobrepasada,
            Profundidad::Fija(d) => d,
        }
    }

    /// Hasta dónde baja la punta: un perforado pasante suma el largo de la punta,
    /// así el agujero sale con todo el diámetro.
    pub fn profundidad_punta(&self, op: &Operacion, herramienta: &Herramienta) -> Q64 {
        let punta = if op.tipo == TipoOperacion::Perforado && (op.profundidad == Profundidad::Pasante || op.perforado.comp_punta) { herramienta.longitud_punta() } else { Q64::CERO };
        self.profundidad(op) + punta
    }

    /// El proceso como lo hace una máquina que llega a la cara con `alcance` (la ficha de la
    /// máquina lo dice: [`crate::maquina::Maquina::alcanza`]). Solo cambia un canto:
    ///
    /// - el cabezal que se inclina: de costado desde arriba (`lateral`), cualquier maquinado;
    /// - la mecha horizontal de un puesto: de costado y con su T, si todo lo de la cara es
    ///   perforado (si hay otra cosa, la mecha no sirve y queda como estaba: se da vuelta);
    /// - la mesa que se inclina: escrito en la cara, como dada vuelta (la mesa la pone arriba);
    /// - sin alcance: como estaba (se da vuelta, o el cabezal lateral marcado a mano).
    pub fn segun_maquina(&self, alcance: Option<crate::maquina::Alcance>) -> Proceso {
        use crate::maquina::Alcance;
        let mut p = *self;
        p.setup.llegada = Llegada::DadaVuelta;
        if !self.setup.cara.es_canto() {
            return p;
        }
        match alcance {
            Some(Alcance::Cabezal) => {
                p.setup.lateral = true;
                p.setup.llegada = Llegada::Cabezal;
            }
            Some(Alcance::Puesto(t)) if self.operaciones.iter().filter(|o| o.activa).all(|o| o.tipo == TipoOperacion::Perforado) => {
                p.setup.lateral = true;
                p.setup.llegada = Llegada::Puesto(t);
                for o in p.operaciones.iter_mut().filter(|o| o.activa) {
                    o.herramienta = t;
                }
            }
            Some(Alcance::Mesa) => {
                p.setup.lateral = false;
                p.setup.llegada = Llegada::Mesa;
            }
            _ => {}
        }
        p
    }

    /// La vuelta de ejes para leer el programa como si la cara estuviera arriba (la vista y el
    /// simulador miran desde arriba): solo para un canto escrito de costado.
    pub fn ejes_de_vuelta(&self) -> Option<crate::gcode::Ejes> {
        if !(self.setup.lateral && self.setup.cara.es_canto()) {
            return None;
        }
        let m = &self.material;
        let t = self.setup.cara.trama_desde_arriba(self.setup.cara.medidas_mundo([m.largo, m.ancho, m.espesor]));
        // máquina = s · cara + c  →  cara = s · máquina − s · c.
        crate::gcode::Ejes::nueva(t.ejes.map(|(j, s, c)| (j, s, if s < 0 { c } else { -c })))
    }

    /// Desplazamiento del dibujo al cero de pieza.
    pub fn desplazamiento(&self) -> Punto2 {
        match self.setup.origen {
            Origen::Esquina => Punto2::ORIGEN,
            Origen::Centro => Punto2::new(-self.material.largo.mul(Q64::MEDIO), -self.material.ancho.mul(Q64::MEDIO)),
        }
    }

    /// El bloque en las coordenadas del programa: la pieza llega a z = 0 y el sobreespesor
    /// queda arriba (lo saca el planeado).
    pub fn caja_bloque(&self) -> Caja3 {
        let (d, m) = (self.desplazamiento(), &self.material);
        Caja3::new(Punto3::new(d.x, d.y, -m.espesor), Punto3::new(d.x + m.largo, d.y + m.ancho, self.setup.sobreespesor.max(Q64::CERO)))
    }

    /// Las piezas de la sujeción (las mordazas o las bridas), en las coordenadas del programa.
    pub fn piezas_sujecion(&self) -> ListaFija<Caja3, { crate::sujecion::MAX_PIEZAS }> {
        self.setup.sujecion.piezas(self.caja_bloque())
    }

    /// Mueve la operación `i` una posición arriba (−1) o abajo (+1).
    pub fn mover_operacion(&mut self, i: usize, d: isize) -> Option<usize> {
        let j = (i as isize + d).clamp(0, self.operaciones.len() as isize - 1) as usize;
        if i == j || i >= self.operaciones.len() {
            return None;
        }
        let mut ops: [Option<Operacion>; MAX_OPERACIONES] = [None; MAX_OPERACIONES];
        for (k, o) in self.operaciones.iter().enumerate() {
            ops[k] = Some(*o);
        }
        ops.swap(i, j);
        self.operaciones = ListaFija::nueva();
        for o in ops.iter().flatten() {
            let _ = self.operaciones.agregar(*o);
        }
        Some(j)
    }

    pub fn quitar_operacion(&mut self, i: usize) {
        let mut nueva: ListaFija<Operacion, MAX_OPERACIONES> = ListaFija::nueva();
        for (k, o) in self.operaciones.iter().enumerate() {
            if k != i {
                let _ = nueva.agregar(*o);
            }
        }
        self.operaciones = nueva;
    }

    pub fn operacion_mut(&mut self, i: usize) -> Option<&mut Operacion> {
        self.operaciones.iter_mut().nth(i)
    }

    pub fn operacion(&self, i: usize) -> Option<&Operacion> {
        self.operaciones.iter().nth(i)
    }
}

// ── Generación ───────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorProceso {
    SinOperaciones,
    Material,
    HerramientaInexistente { operacion: usize, t: u32 },
    /// Una broca (o lo que no corte de costado) en una operación que fresa.
    NoCortaDeCostado { operacion: usize, t: u32 },
    Operacion { operacion: usize, error: ErrorGenerar },
    /// La sujeción no agarra el bloque (sus medidas no van).
    Sujecion(ErrorSujecion),
    /// La herramienta no tiene lugar en el almacén de la máquina (su T pasa los lugares).
    FueraDelAlmacen { operacion: usize, t: u32, almacen: u32 },
}

impl fmt::Display for ErrorProceso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorProceso::SinOperaciones => write!(f, "no hay operaciones activas"),
            ErrorProceso::Material => write!(f, "las medidas del material deben ser mayores que cero"),
            ErrorProceso::HerramientaInexistente { operacion, t } => write!(f, "operación {}: la herramienta T{t} no está en la biblioteca", operacion + 1),
            ErrorProceso::NoCortaDeCostado { operacion, t } => write!(f, "operación {}: la T{t} no corta de costado (elegí una fresa)", operacion + 1),
            ErrorProceso::Operacion { operacion, error } => write!(f, "operación {}: {error}", operacion + 1),
            ErrorProceso::Sujecion(e) => write!(f, "sujeción: {}", e.mensaje()),
            ErrorProceso::FueraDelAlmacen { operacion, t, almacen } => write!(f, "operación {}: la T{t} no entra en el almacén de la máquina, que tiene {almacen} lugares (cambiale el número a la herramienta)", operacion + 1),
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumenProceso {
    pub operaciones: u32,
    pub contornos: u32,
    pub agujeros: u32,
    pub cambios_herramienta: u32,
    /// Figuras donde la fresa no entra entera (quedó material).
    pub sin_alcanzar: u32,
    /// Contornos que se sueltan porque no les entró ningún puente.
    pub sin_puentes: u32,
    /// Círculos perforados cuyo diámetro no es el de la broca (sale del tamaño de la broca).
    pub diametro_distinto: u32,
    pub lineas: u32,
    /// Contornos donde la entrada o la salida chocaban con la pieza: van sin ellas.
    pub sin_entrada: u32,
    /// La primera herramienta que no tiene datos para el material de la pieza (va con los de
    /// siempre) y cuántas son.
    pub sin_datos_material: Option<u32>,
    pub n_sin_datos_material: u32,
    /// La altura a la que se subieron los retiros (o el Z seguro, o el despeje) que estaban
    /// abajo de la sujeción.
    pub retiro_subido: Option<Q64>,
    /// En el metal: operaciones cuya herramienta dice «entrada directa» que van en rampa igual.
    pub rampas_en_metal: u32,
    /// En el metal: cajeras «según el material» que van por vueltas de la figura (dinámico).
    pub cajeras_por_vueltas: u32,
    /// Círculos que abre una broca igual o más grande que el escariador (o el mandrinador) que
    /// los termina después: no le deja nada que cortar.
    pub broca_grande: u32,
    /// Medidas de agujero que llevan chaflán en la boca (una por diámetro distinto).
    pub chaflanes: u32,
}

/// El ciclo de perforado según la herramienta: los de taladrar (G81, G83, G73) cambian para el
/// escariador (G85: entra y sale al avance, deja la pared lisa), el mandrinador (G86: para el
/// husillo y sale en rápido) y el avellanador (G81: una bajada, sin picoteo). El macho, el
/// roscado. Lo que se eligió que no es de taladrar (G82, G84, G85, G86) queda.
pub fn ciclo_para(ciclo: CicloPerforado, tipo: TipoHerramienta) -> CicloPerforado {
    let de_taladrar = matches!(ciclo, CicloPerforado::Taladrado | CicloPerforado::Picoteo | CicloPerforado::Rompevirutas);
    match tipo {
        TipoHerramienta::Escariador if de_taladrar => CicloPerforado::Mandrinado,
        TipoHerramienta::Mandrinador if de_taladrar => CicloPerforado::MandrinadoParada,
        TipoHerramienta::Avellanador if de_taladrar => CicloPerforado::Taladrado,
        TipoHerramienta::Macho if de_taladrar => CicloPerforado::Roscado,
        _ => ciclo,
    }
}

/// Las operaciones que bajan al material fresando (y en el metal, en rampa): los contornos, las
/// cajeras y el grabado. Las demás tienen su manera (la broca perfora; los agujeros fresados
/// bajan en hélice; la sierra entra de costado).
fn entra_en_rampa(t: TipoOperacion) -> bool {
    matches!(t, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior | TipoOperacion::Vaciado | TipoOperacion::Grabado)
}

/// La altura `z` de un retiro, o la que pasa por arriba de la sujeción (`libre`) si es más;
/// anota en `subido` si la subió.
fn esquivar(z: Q64, libre: Option<Q64>, subido: &mut Option<Q64>) -> Q64 {
    match libre {
        Some(l) if z < l => {
            *subido = Some(l);
            l
        }
        _ => z,
    }
}

fn trasladar(elementos: &mut [Elemento], puntos: &mut [PuntoCapa], d: Punto2) {
    if d == Punto2::ORIGEN {
        return;
    }
    for e in elementos.iter_mut() {
        e.figura = match e.figura {
            Figura::Linea { a, b } => Figura::Linea { a: a + d, b: b + d },
            Figura::Arco { c, r, ang, barrido } => Figura::Arco { c: c + d, r, ang, barrido },
        };
    }
    for p in puntos.iter_mut() {
        p.p = p.p + d;
    }
}

/// Genera el programa del proceso. `elementos` y `puntos` se reordenan (y se
/// devuelven a su posición original de coordenadas al terminar).
pub fn generar_proceso(
    elementos: &mut [Elemento],
    contornos: &mut [Contorno],
    puntos: &mut [PuntoCapa],
    proceso: &Proceso,
    biblioteca: &Biblioteca,
    decimales: u32,
    salida: impl FnMut(&[u8]),
) -> Result<ResumenProceso, ErrorProceso> {
    generar_proceso_con(elementos, contornos, puntos, proceso, biblioteca, decimales, None, None, None, salida)
}

/// El relieve de la cara para las operaciones de relieve: la tabla de alturas (en el plano del
/// dibujo) y el lugar de trabajo de la fresa (su huella y adónde baja, una altura por celda).
pub struct RelieveCara<'a, 'b> {
    pub tabla: &'b relieve::Tabla<'a>,
    pub huella: &'b mut [Q64],
    pub z: &'b mut [Q64],
}

/// La fresa del relieve, de la herramienta: su radio y su punta.
pub fn fresa_relieve(h: &crate::herramienta::Herramienta) -> relieve::fresa::Fresa {
    use crate::herramienta::TipoPunta;
    use relieve::fresa::Punta;
    let radio = h.diametro.mul(Q64::MEDIO);
    let punta = match h.tipo_punta {
        TipoPunta::Plana => Punta::Plana,
        TipoPunta::Esferica { radio: rc } if rc >= radio => Punta::Bola,
        TipoPunta::Esferica { radio: rc } => Punta::Toro(rc),
        TipoPunta::Pasante { angulo, .. } => Punta::V(angulo),
    };
    relieve::fresa::Fresa { punta, radio }
}

/// Como [`generar_proceso`], con el relieve de la cara (si el proceso tiene operaciones de
/// relieve, sin él no se puede) y la memoria del tallado en V (lo mismo).
#[allow(clippy::too_many_arguments)]
pub fn generar_proceso_con(
    elementos: &mut [Elemento],
    contornos: &mut [Contorno],
    puntos: &mut [PuntoCapa],
    proceso: &Proceso,
    biblioteca: &Biblioteca,
    decimales: u32,
    mut relieve: Option<&mut RelieveCara>,
    mut en_v: Option<&mut crate::generador_en_v::MemoriaV>,
    mut tensor: Option<&mut [u64]>,
    salida: impl FnMut(&[u8]),
) -> Result<ResumenProceso, ErrorProceso> {
    let m = &proceso.material;
    if m.largo <= Q64::CERO || m.ancho <= Q64::CERO || m.espesor <= Q64::CERO {
        return Err(ErrorProceso::Material);
    }
    if !proceso.operaciones.iter().any(|o| o.activa) {
        return Err(ErrorProceso::SinOperaciones);
    }
    for (i, op) in proceso.operaciones.iter().enumerate() {
        if !op.activa {
            continue;
        }
        let Some(f) = biblioteca.buscar(op.herramienta) else { return Err(ErrorProceso::HerramientaInexistente { operacion: i, t: op.herramienta }) };
        if op.tipo != TipoOperacion::Perforado && f.herramienta.corte_lateral == CorteLateral::No {
            return Err(ErrorProceso::NoCortaDeCostado { operacion: i, t: op.herramienta });
        }
    }
    proceso.setup.sujecion.validar(proceso.caja_bloque()).map_err(ErrorProceso::Sujecion)?;
    let d = proceso.desplazamiento();
    trasladar(elementos, puntos, d);
    let r = generar_trasladado(elementos, contornos, puntos, proceso, biblioteca, decimales, relieve.as_deref_mut(), en_v.as_deref_mut(), tensor.as_deref_mut(), salida);
    trasladar(elementos, puntos, -d);
    r
}

/// Los vaciados en bloque de un programa (cada figura, su bloque).
pub const MAX_BLOQUES: usize = 64;
/// El número del primer bloque (`O1000`).
const PRIMER_BLOQUE: u32 = 1000;

fn generar_trasladado(
    elementos: &mut [Elemento],
    contornos: &mut [Contorno],
    puntos: &[PuntoCapa],
    proceso: &Proceso,
    biblioteca: &Biblioteca,
    decimales: u32,
    mut relieve: Option<&mut RelieveCara>,
    mut en_v: Option<&mut crate::generador_en_v::MemoriaV>,
    mut tensor: Option<&mut [u64]>,
    salida: impl FnMut(&[u8]),
) -> Result<ResumenProceso, ErrorProceso> {
    let mut w = escritor(salida, decimales);
    // Un canto de costado desde arriba: el mismo recorrido, escrito en la trama de arriba.
    if proceso.setup.lateral && proceso.setup.cara.es_canto() {
        let m = &proceso.material;
        w.con_trama(proceso.setup.cara.trama_desde_arriba(proceso.setup.cara.medidas_mundo([m.largo, m.ancho, m.espesor])));
    }
    let mut r = ResumenProceso::default();
    // Lo que pasa por arriba de la sujeción: ningún retiro queda abajo.
    let libre = proceso.setup.sujecion.altura_libre(proceso.caja_bloque());
    let z_seguro = esquivar(proceso.setup.z_seguro, libre, &mut r.retiro_subido);
    w.encabezado(z_seguro, proceso.setup.origen_trabajo);
    {
        // "(MATERIAL MDF 600 x 400 x 18)"
        let m = &proceso.material;
        let mut t = [0u8; 120];
        let mut k = 0;
        let poner = |s: &str, t: &mut [u8; 120], k: &mut usize| {
            let n = s.len().min(120 - *k);
            t[*k..*k + n].copy_from_slice(&s.as_bytes()[..n]);
            *k += n;
        };
        let (mut a, mut b, mut c) = ([0u8; 48], [0u8; 48], [0u8; 48]);
        poner("MATERIAL ", &mut t, &mut k);
        poner(m.nombre.como_str(), &mut t, &mut k);
        poner(" ", &mut t, &mut k);
        poner(m.largo.escribir_corto(2, &mut a), &mut t, &mut k);
        poner(" x ", &mut t, &mut k);
        poner(m.ancho.escribir_corto(2, &mut b), &mut t, &mut k);
        poner(" x ", &mut t, &mut k);
        poner(m.espesor.escribir_corto(2, &mut c), &mut t, &mut k);
        while k > 0 && core::str::from_utf8(&t[..k]).is_err() {
            k -= 1;
        }
        w.comentario(core::str::from_utf8(&t[..k]).unwrap_or(""));
        if proceso.setup.cara != CaraMecanizado::Arriba {
            // Cómo llega la máquina a la cara (antes decía «dada vuelta» también de costado).
            let mut numero = [0u8; 48];
            let como: [&str; 2] = match (proceso.setup.llegada, proceso.setup.lateral) {
                (Llegada::Puesto(t), _) => [" - MECHA HORIZONTAL T", Q64::de_entero(t as i64).escribir_corto(0, &mut numero)],
                (Llegada::Cabezal, _) => [" - EL CABEZAL SE INCLINA", ""],
                (Llegada::Mesa, _) => [" - LA MESA LA PONE ARRIBA", ""],
                (Llegada::DadaVuelta, true) => [" DE COSTADO DESDE ARRIBA", ""],
                (Llegada::DadaVuelta, false) => [" ARRIBA - PIEZA DADA VUELTA", ""],
            };
            let mut c = [0u8; 64];
            let mut k = 0;
            for parte in ["CARA ", proceso.setup.cara.clave(), como[0], como[1]] {
                let n = parte.len().min(64 - k);
                c[k..k + n].copy_from_slice(&parte.as_bytes()[..n]);
                k += n;
            }
            w.comentario(core::str::from_utf8(&c[..k]).unwrap_or(""));
        }
    }
    let mut t_actual: Option<u32> = None;
    let mut refrigerante = Refrigerante::Ninguno;
    // Los bloques de los vaciados en bloque: se llaman en la operación y se escriben al final,
    // después de M30 (O1000, O1001…).
    let mut bloques: [Option<(trayectorias::bloque::FiguraBloque, trayectorias::bloque::Pasada, usize)>; MAX_BLOQUES] = [None; MAX_BLOQUES];
    let mut n_bloques = 0usize;
    let n = elementos.len();
    for (i, op) in proceso.operaciones.iter().enumerate() {
        if !op.activa {
            continue;
        }
        // La ficha con los datos de corte del material de la pieza (si los tiene).
        let grupo = proceso.material.grupo;
        let Some(f) = biblioteca.buscar_para(op.herramienta, grupo) else { continue };
        let f = &f;
        let primera_vez = !proceso.operaciones.iter().take(i).any(|o| o.activa && o.herramienta == op.herramienta);
        if !biblioteca.tiene_datos_para(f.numero_t, grupo) && primera_vez {
            r.sin_datos_material.get_or_insert(f.numero_t);
            r.n_sin_datos_material += 1;
        }
        // Sin capa = todas las del dibujo; las que empiezan con «#» las arma la app (los
        // agujeros elegidos de cada operación) y solo las toma la suya.
        let capa_ok = |c: &Nombre| if op.capa.esta_en_blanco() { !c.como_str().starts_with('#') } else { misma_capa(c, &op.capa) };
        let p = ParametrosCorte {
            diametro: f.herramienta.diametro,
            lado: match op.tipo {
                TipoOperacion::ContornoExterior => Lado::Exterior,
                TipoOperacion::ContornoInterior => Lado::Interior,
                TipoOperacion::Grabado
                | TipoOperacion::Perforado
                | TipoOperacion::Planeado
                | TipoOperacion::FresadoCircular
                | TipoOperacion::MandrinadoHelicoidal
                | TipoOperacion::FresadoRosca
                | TipoOperacion::Ranura
                | TipoOperacion::Relieve
                | TipoOperacion::TalladoV
                | TipoOperacion::Sierra => Lado::Centro,
                TipoOperacion::Vaciado => Lado::Interior,
            },
            sentido: op.sentido,
            profundidad: proceso.profundidad_punta(op, &f.herramienta),
            paso_z: f.corte.paso_z,
            z_superficie: op.enlace.tope,
            z_seguro: op.enlace.retiro.unwrap_or(proceso.setup.z_seguro),
            z_avance: op.enlace.plano_avance,
            avance: f.corte.avance,
            avance_z: f.corte.avance_z,
            rpm: f.corte.rpm,
            decimales,
            herramienta: Some((f.numero_t, f.herramienta.nombre)),
            comentario_herramienta: f.comentario,
            // En el metal, ninguna fresa entra a pique: en rampa (o en la hélice de la cajera).
            rampa: f.herramienta.entrada != crate::herramienta::Entrada::Directa || (grupo.es_metal() && entra_en_rampa(op.tipo)),
            puentes: if matches!(op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) { op.puentes.min(MAX_PUENTES) } else { 0 },
            espesor: proceso.material.espesor,
            sobremetal_pared: Q64::CERO,
            pasadas: crate::generador::PasadasXY::UNA,
            pasadas_z_acabado: 0,
            paso_z_acabado: Q64::CERO,
            entrada_salida: crate::generador::EntradaSalida::NINGUNA,
            compensacion: crate::generador::TipoCompensacion::Computadora,
            esquinas: crate::generador::Esquinas::Todas,
            vaciado: crate::generador::OpcionesVaciado::DE_FABRICA,
        };
        let mut p = p;
        if matches!(op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) {
            let c = &op.contorno;
            let mal = |m: &'static str| ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro(m) };
            p.profundidad = p.profundidad - c.sobremetal_piso;
            if p.profundidad <= Q64::CERO {
                return Err(mal("el sobremetal del piso es más que la profundidad"));
            }
            if c.paso_z > Q64::CERO {
                p.paso_z = c.paso_z;
            }
            p.sobremetal_pared = c.sobremetal_pared;
            p.pasadas = crate::generador::PasadasXY::nuevas(c.pasadas_desbaste, c.separacion_desbaste, c.pasadas_acabado, c.separacion_acabado, c.acabado_solo_al_fondo).ok_or(mal("demasiadas pasadas laterales"))?;
            p.pasadas_z_acabado = c.pasadas_z_acabado;
            p.paso_z_acabado = c.paso_z_acabado;
            p.entrada_salida = c.entrada_salida;
            p.compensacion = c.compensacion;
            p.esquinas = c.esquinas;
            if let Some(ch) = c.chaflan {
                // Una sola pasada, a la profundidad de la punta, corrida o del borde.
                if c.compensacion.en_el_control() {
                    return Err(mal("el chaflán compensa en la computadora (o por desgaste): en el control el registro D tendría que tener otra cosa que el radio"));
                }
                let (o, prof) = geometria_chaflan(&ch, &f.herramienta).map_err(mal)?;
                p.diametro = o + o;
                p.profundidad = prof;
                p.paso_z = Q64::CERO;
                p.sobremetal_pared = Q64::CERO;
                p.pasadas = crate::generador::PasadasXY::UNA;
                p.pasadas_z_acabado = 0;
                p.puentes = 0;
            }
        }
        if op.tipo == TipoOperacion::Grabado && op.grabado_ancho > Q64::CERO {
            // Ancho de línea con fresa en V: la profundidad es (ancho/2)/tan(θ/2).
            let tan = f.herramienta.tan_medio_angulo_punta().filter(|t| *t > Q64::CERO).ok_or(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("grabar por ancho necesita una fresa con punta cónica (en V)") })?;
            p.profundidad = op.grabado_ancho.mul(Q64::MEDIO) / tan;
            if op.grabado_ancho > f.herramienta.diametro {
                return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("el ancho del grabado no puede pasar el diámetro de la fresa") });
            }
        }
        if op.tipo == TipoOperacion::Vaciado {
            let c = &op.cajera;
            p.profundidad = p.profundidad - c.sobremetal_piso;
            if p.profundidad <= Q64::CERO {
                return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("el sobremetal del piso es más que la profundidad") });
            }
            if c.paso_z > Q64::CERO {
                p.paso_z = c.paso_z;
            }
            p.sobremetal_pared = c.sobremetal_pared;
            p.pasadas_z_acabado = c.pasadas_z_acabado;
            p.paso_z_acabado = c.paso_z_acabado;
            p.vaciado = c.opciones;
            p.vaciado.estrategia = c.opciones.estrategia.para(grupo.es_metal());
            if p.vaciado.estrategia != c.opciones.estrategia && grupo.es_metal() {
                r.cajeras_por_vueltas += 1;
            }
        }
        if grupo.es_metal() && entra_en_rampa(op.tipo) && f.herramienta.entrada == crate::herramienta::Entrada::Directa {
            r.rampas_en_metal += 1;
        }
        validar(&p).map_err(|error| ErrorProceso::Operacion { operacion: i, error })?;
        if op.enlace.despeje.is_some_and(|d| d < p.z_seguro) {
            return Err(ErrorProceso::Operacion { operacion: i, error: crate::generador::ErrorGenerar::Parametro("el despeje debe estar a la altura del retiro o más arriba") });
        }
        p.z_seguro = esquivar(p.z_seguro, libre, &mut r.retiro_subido);
        let despeje = op.enlace.despeje.map(|d| esquivar(d, libre, &mut r.retiro_subido));
        w.comentario(op.nombre.como_str());
        for t in [&op.texto_antes, &op.texto_despues] {
            validar_texto_programa(t.como_str()).map_err(|m| ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro(if m == "una sola línea" { "el texto en el programa tiene que ser una sola línea" } else { "el texto en el programa no es una línea de G-code válida" }) })?;
        }
        w.linea_del_usuario(op.texto_antes.como_str());
        if t_actual != Some(f.numero_t) {
            if t_actual.is_some() {
                if refrigerante != Refrigerante::Ninguno {
                    w.texto("M9").fin();
                    refrigerante = Refrigerante::Ninguno;
                }
                w.texto("M5").fin();
            }
            if proceso.almacen > 0 {
                if f.numero_t == 0 || f.numero_t > proceso.almacen {
                    return Err(ErrorProceso::FueraDelAlmacen { operacion: i, t: f.numero_t, almacen: proceso.almacen });
                }
                // La siguiente que va a entrar: el almacén la prepara mientras esta trabaja.
                let siguiente = proceso.operaciones.iter().skip(i + 1).filter(|o| o.activa).map(|o| o.herramienta).find(|t| *t != f.numero_t);
                w.herramienta_con_almacen(&p, siguiente);
            } else {
                w.herramienta(&p);
            }
            t_actual = Some(f.numero_t);
            r.cambios_herramienta += 1;
        }
        let pedido = op.refrigerante.para(grupo);
        if pedido != refrigerante {
            match pedido {
                Refrigerante::Ninguno | Refrigerante::DelMaterial => w.texto("M9").fin(),
                Refrigerante::Inundacion => w.texto("M8").fin(),
                Refrigerante::Niebla => w.texto("M7").fin(),
            }
            refrigerante = pedido;
        }
        if let Some(d) = despeje {
            w.texto("G0").palabra('Z', d).fin();
        }
        // Un maquinado en una pared: arriba en Z segura, y desde ahí en la trama de la pared.
        let de_costado = op.trama.is_some();
        if let Some(t) = op.trama {
            if proceso.setup.lateral && proceso.setup.cara.es_canto() {
                return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("un maquinado en una pared no va con la pieza de costado: mecanizá esa cara dando vuelta la pieza") });
            }
            w.texto("G0").palabra('Z', z_seguro).fin();
            w.con_trama(t);
            w.texto(t.plano()).fin();
        }
        // El punto de referencia de entrada: arriba, al retiro, y en rápido hasta él.
        let corrido = |q: Punto2| Punto2::new(q.x + proceso.desplazamiento().x, q.y + proceso.desplazamiento().y);
        if let Some(q) = op.referencia.entrada.map(corrido) {
            w.texto("G0").palabra('Z', p.z_seguro).fin();
            w.texto("G0").palabra('X', q.x).palabra('Y', q.y).fin();
        }
        // Las figuras de la capa al principio del buffer.
        let mut k = 0;
        for j in 0..n {
            let entra = capa_ok(&elementos[j].capa) && (op.tipo != TipoOperacion::Perforado || elementos[j].figura.es_circulo());
            if entra {
                elementos.swap(k, j);
                k += 1;
            }
        }
        let err = |error| ErrorProceso::Operacion { operacion: i, error };
        // En bloque y por el tensor se entra a pique y la pared la compensa el control: lo que pide.
        let a_pique = || -> Result<(), ErrorProceso> {
            let no = |m| Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro(m) });
            if grupo.es_metal() {
                return no("en bloque y por el tensor se entra a pique: en el metal, el vaciado por vueltas (dinámico)");
            }
            if de_costado || (proceso.setup.lateral && proceso.setup.cara.es_canto()) {
                return no("en bloque y por el tensor la pared la compensa el control en el plano XY: no va en una pared ni de costado");
            }
            if f.herramienta.entrada != crate::herramienta::Entrada::Directa {
                return no("en bloque y por el tensor se entra a pique: la herramienta tiene que entrar directa");
            }
            if p.sobremetal_pared != Q64::CERO {
                return no("en bloque y por el tensor lo que queda en la pared lo da el registro D del control, no el sobremetal");
            }
            Ok(())
        };
        if matches!(op.tipo, TipoOperacion::FresadoCircular | TipoOperacion::MandrinadoHelicoidal | TipoOperacion::FresadoRosca) {
            // Los agujeros de la capa: centros de los círculos (con su radio) y puntos sueltos.
            let o = &op.agujeros;
            let antihorario = op.sentido == Sentido::Concordante;
            let mut hechos = 0u32;
            let puntos_capa = puntos.iter().filter(|q| capa_ok(&q.capa)).map(|q| (q.p, Q64::CERO));
            let circulos = elementos[..k].iter().filter(|e| e.figura.es_circulo()).filter_map(|e| if let Figura::Arco { c, r, .. } = e.figura { Some((c, r)) } else { None });
            for (c, r_dib) in circulos.chain(puntos_capa) {
                let radio = if o.diametro > Q64::CERO { o.diametro.mul(Q64::MEDIO) } else { r_dib };
                if radio <= Q64::CERO {
                    return Err(err(ErrorGenerar::Parametro("para los puntos sueltos hace falta el diámetro del agujero")));
                }
                match op.tipo {
                    TipoOperacion::FresadoCircular => crate::agujeros::circular(c, radio, &p, o, antihorario, &mut w),
                    TipoOperacion::MandrinadoHelicoidal => crate::agujeros::helicoidal(c, radio, &p, o, antihorario, &mut w),
                    _ => crate::agujeros::rosca(c, radio + radio, &p, o, &mut w),
                }
                .map_err(err)?;
                hechos += 1;
            }
            r.agujeros += hechos;
        } else if op.tipo == TipoOperacion::Sierra {
            // Cada recta de la capa, un corte del disco; un arco no se puede.
            if elementos[..k].iter().any(|e| !matches!(e.figura, Figura::Linea { .. })) {
                return Err(err(ErrorGenerar::Parametro("la sierra corta solo rectas: la capa tiene arcos o círculos")));
            }
            let pasante = op.profundidad == Profundidad::Pasante;
            for e in &elementos[..k] {
                if let Figura::Linea { a, b } = e.figura {
                    crate::sierra::cortar_recta(a, b, f.brida, pasante, &p, &mut w).map_err(err)?;
                    r.contornos += 1;
                }
            }
        } else if op.tipo == TipoOperacion::Ranura && op.agujeros.tensor {
            // Por el tensor: del ancho de la fresa, por la línea de centros; más ancha, como cajera.
            a_pique()?;
            let Some(memoria) = tensor.as_deref_mut() else { return Err(err(ErrorGenerar::DemasiadoComplejo("por el tensor: falta la memoria de las hojas"))) };
            let t = u8::try_from(f.numero_t).map_err(|_| err(ErrorGenerar::Parametro("por el tensor: el número de la herramienta pasa de 255")))?;
            r.contornos += crate::tensor::ranurar_por_el_tensor(&mut elementos[..k], contornos, &p, t, memoria, &mut w).map_err(err)?.contornos;
        } else if op.tipo == TipoOperacion::Ranura {
            // Cada contorno cerrado de la capa tiene que ser un óvalo.
            let nc = crate::contorno::encadenar(&mut elementos[..k], contornos, crate::contorno::TOLERANCIA_UNION);
            if nc > contornos.len() {
                return Err(err(ErrorGenerar::DemasiadosContornos { necesarios: nc }));
            }
            for c in contornos[..nc].iter().copied() {
                let tramo = &elementos[c.ini as usize..(c.ini + c.n) as usize];
                let (c1, c2, radio) = crate::agujeros::ovalo(tramo).filter(|_| c.cerrado).ok_or(err(ErrorGenerar::Parametro("una figura de la capa no es una ranura (dos rectas y dos semicírculos iguales)")))?;
                crate::agujeros::ranura(c1, c2, radio, &p, &op.agujeros, &mut w).map_err(err)?;
                r.contornos += 1;
            }
        } else if op.tipo == TipoOperacion::Relieve {
            // La fresa de la herramienta sobre la tabla de la cara; el dibujo va corrido al cero.
            let rc = relieve.as_deref_mut().ok_or(err(ErrorGenerar::Parametro("la operación de relieve necesita el relieve del diseño (los contornos con relieve de la cara)")))?;
            let fresa = fresa_relieve(&f.herramienta);
            // Las filas y la tabla de la fresa van en la misma dirección (la prudencia de la tabla
            // es a lo largo de la fila).
            let direccion = if op.relieve.en_y { relieve::pasadas::Direccion::Y } else { relieve::pasadas::Direccion::X };
            let o = crate::generador_relieve::ParamRelieve {
                acabado: op.relieve.acabado,
                direccion,
                paso_lateral: op.paso_lateral,
                sobremetal: if op.relieve.acabado { Q64::CERO } else { op.sobremetal },
            };
            // «Pasante» es a la medida del relieve: el punto más alto toca la superficie (si todo
            // se talla hacia abajo, el fondo es la superficie).
            let mut p = p;
            if op.profundidad == Profundidad::Pasante {
                p.profundidad = rc.tabla.extremos().0.max(Q64::CERO);
            }
            if op.relieve.tensor && !op.relieve.acabado {
                // Por el tensor: la tabla de la fresa no hace falta (las hojas ponen la fresa).
                let Some(memoria) = tensor.as_deref_mut() else { return Err(err(ErrorGenerar::DemasiadoComplejo("por el tensor: falta la memoria de las hojas"))) };
                let t = u8::try_from(f.numero_t).map_err(|_| err(ErrorGenerar::Parametro("por el tensor: el número de la herramienta pasa de 255")))?;
                r.contornos += crate::tensor::desbastar_relieve_por_el_tensor(&rc.tabla.rejilla, rc.tabla.alturas(), proceso.desplazamiento(), op.sobremetal, &p, t, op.paso_lateral, memoria, &mut w).map_err(err)?;
            } else {
                relieve::fresa::adonde_baja(rc.tabla, &fresa, direccion, rc.huella, rc.z).map_err(|_| err(ErrorGenerar::Parametro("la fresa es demasiado grande para la tabla del relieve (o su punta no vale)")))?;
                let t = crate::generador_relieve::tallar(&rc.tabla.rejilla, rc.z, proceso.desplazamiento(), &o, &p, &mut w).map_err(err)?;
                r.contornos += t.niveles;
            }
        } else if op.tipo == TipoOperacion::TalladoV {
            // Los contornos cerrados de la capa, por la línea del medio con la fresa en V.
            let mem = en_v.as_deref_mut().ok_or(err(ErrorGenerar::Parametro("el tallado en V necesita su memoria de trabajo")))?;
            let tan = f.herramienta.tan_medio_angulo_punta().filter(|t| *t > Q64::CERO).ok_or(err(ErrorGenerar::Parametro("el tallado en V necesita una fresa con punta cónica (en V)")))?;
            let nc = crate::contorno::encadenar(&mut elementos[..k], contornos, crate::contorno::TOLERANCIA_UNION);
            if nc > contornos.len() {
                return Err(err(ErrorGenerar::DemasiadosContornos { necesarios: nc }));
            }
            // «Pasante» es lo que dé la fresa, sin pasar el espesor del material.
            let mut p = p;
            if op.profundidad == Profundidad::Pasante {
                p.profundidad = proceso.material.espesor;
            }
            let t = crate::generador_en_v::tallar_v(&elementos[..k], &contornos[..nc], tan, op.paso_lateral, &p, mem, &mut w).map_err(err)?;
            r.contornos += t.caminos + t.vueltas;
        } else if op.tipo == TipoOperacion::Planeado {
            // El rectángulo del material, en coordenadas de máquina (con el corrimiento del cero).
            let d = proceso.desplazamiento();
            let m = &proceso.material;
            let (a, b) = (d, Punto2::new(d.x + m.largo, d.y + m.ancho));
            r.contornos += crate::generador::planear(a, b, &p, &op.planeado, &mut w).map_err(err)?;
        } else if op.tipo == TipoOperacion::Perforado {
            let h = &f.herramienta;
            // El ciclo según la herramienta: los de taladrar (G81, G83, G73) no son para el
            // escariador (G85: entra y sale al avance), el mandrinador (G86) ni el avellanador
            // (G81, sin picoteo). Los otros, como se eligieron.
            let perforado = Perforado { ciclo: ciclo_para(op.perforado.ciclo, h.tipo), ..op.perforado };
            // El chaflán de la boca: con el avellanador, la profundidad de cada círculo sale de su
            // radio (la boca queda del diámetro del agujero más dos chaflanes).
            let chaflan = if op.perforado.chaflan > Q64::CERO {
                if h.tipo != TipoHerramienta::Avellanador {
                    return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("el chaflán de la boca va con un avellanador") });
                }
                let Some(tan) = h.tan_medio_angulo_punta().filter(|t| *t > Q64::CERO) else {
                    return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("el avellanador necesita el ángulo de su punta") });
                };
                Some((op.perforado.chaflan, tan))
            } else {
                None
            };
            // El aviso del diámetro: la broca, el escariador y el mandrinador dejan su diámetro;
            // una broca que abre un agujero que después termina el escariador (o el mandrinador)
            // en la misma capa deja chico a propósito (se avisa solo si no deja nada que cortar).
            let termina_despues = proceso.operaciones.iter().skip(i + 1).filter(|o| o.activa && o.tipo == TipoOperacion::Perforado && misma_capa(&o.capa, &op.capa)).filter_map(|o| biblioteca.buscar(o.herramienta)).find(|o| matches!(o.herramienta.tipo, TipoHerramienta::Escariador | TipoHerramienta::Mandrinador)).map(|o| o.herramienta.diametro);
            let tolerancia = Q64::de_fraccion(1, 100);
            for e in elementos[..k].iter() {
                let Figura::Arco { r: radio, .. } = e.figura else { continue };
                let agujero = radio + radio;
                match (h.tipo, termina_despues) {
                    (TipoHerramienta::Broca, Some(_)) => r.broca_grande += (p.diametro >= agujero - tolerancia) as u32,
                    (TipoHerramienta::Broca | TipoHerramienta::Escariador | TipoHerramienta::Mandrinador, _) => r.diametro_distinto += ((agujero - p.diametro).abs() > tolerancia) as u32,
                    _ => {}
                }
            }
            // Centros de los círculos y puntos de la capa, de a tandas (el orden pedido se aplica
            // dentro de cada tanda). Con chaflán, cada radio va con su profundidad.
            let mut tanda = [Punto2::ORIGEN; TANDA_AGUJEROS];
            let tirar = |puntos: &mut [Punto2], p: &ParametrosCorte, w: &mut _| -> Result<u32, ErrorProceso> {
                crate::perforado::ordenar(puntos, perforado.orden, p.diametro.max(Q64::de_fraccion(1, 10))).map_err(err)?;
                crate::perforado::perforar(puntos, p, &perforado, proceso.ciclos_fijos, w).map_err(err)
            };
            let circulos = || elementos[..k].iter().filter_map(|e| if let Figura::Arco { c, r: radio, .. } = e.figura { Some((c, radio)) } else { None });
            let sueltos = puntos.iter().filter(|q| capa_ok(&q.capa)).map(|q| q.p);
            match chaflan {
                None => {
                    let mut nt = 0;
                    for q in circulos().map(|(c, _)| c).chain(sueltos) {
                        tanda[nt] = q;
                        nt += 1;
                        if nt == tanda.len() {
                            r.agujeros += tirar(&mut tanda[..nt], &p, &mut w)?;
                            nt = 0;
                        }
                    }
                    if nt > 0 {
                        r.agujeros += tirar(&mut tanda[..nt], &p, &mut w)?;
                    }
                }
                Some((ancho, tan)) => {
                    // Cada radio distinto (en el orden en que aparece), con su profundidad.
                    for (j, (_, radio)) in circulos().enumerate() {
                        if circulos().take(j).any(|(_, otro)| (otro - radio).abs() <= tolerancia) {
                            continue;
                        }
                        if radio + ancho > h.diametro.mul(Q64::MEDIO) {
                            return Err(ErrorProceso::Operacion { operacion: i, error: ErrorGenerar::Parametro("el avellanador es chico para ese chaflán: la boca queda más ancha que él") });
                        }
                        let con_chaflan = ParametrosCorte { profundidad: (radio + ancho) / tan, ..p };
                        let mut nt = 0;
                        for (c, _) in circulos().filter(|(_, otro)| (*otro - radio).abs() <= tolerancia) {
                            tanda[nt] = c;
                            nt += 1;
                            if nt == tanda.len() {
                                r.agujeros += tirar(&mut tanda[..nt], &con_chaflan, &mut w)?;
                                nt = 0;
                            }
                        }
                        if nt > 0 {
                            r.agujeros += tirar(&mut tanda[..nt], &con_chaflan, &mut w)?;
                        }
                        r.chaflanes += 1;
                    }
                    // Los puntos sueltos no tienen diámetro: van a la profundidad de la operación.
                    let mut nt = 0;
                    for q in sueltos {
                        tanda[nt] = q;
                        nt += 1;
                        if nt == tanda.len() {
                            r.agujeros += tirar(&mut tanda[..nt], &p, &mut w)?;
                            nt = 0;
                        }
                    }
                    if nt > 0 {
                        r.agujeros += tirar(&mut tanda[..nt], &p, &mut w)?;
                    }
                }
            }
        } else if let (Some(pf), true) = (op.contorno.perfil, matches!(op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior)) {
            // Redondeo o chaflán: una vuelta por la figura; la forma es la de la fresa. Con
            // punta cónica, el chaflán 2D (el cono da el ancho con el centro sobre la línea).
            let mut pk = p;
            pk.paso_z = Q64::CERO;
            pk.sobremetal_pared = Q64::CERO;
            pk.pasadas = crate::generador::PasadasXY::UNA;
            pk.pasadas_z_acabado = 0;
            pk.puentes = 0;
            pk.profundidad = pf.desde + pf.medida;
            if pf.chaflan && f.herramienta.tan_medio_angulo_punta().is_some_and(|t| t > Q64::CERO) {
                let (o, prof) = geometria_chaflan(&Chaflan { ancho: pf.medida, punta: Q64::CERO }, &f.herramienta).map_err(|m| err(ErrorGenerar::Parametro(m)))?;
                pk.diametro = o + o;
                pk.profundidad = pf.desde + prof;
            }
            let c = cortar(&mut elementos[..k], contornos, &[], &pk, &mut w).map_err(err)?;
            r.contornos += c.contornos;
            r.sin_alcanzar += c.sin_alcanzar;
            r.sin_entrada += c.sin_entrada;
        } else if (op.tipo == TipoOperacion::Vaciado && op.cajera.opciones.estrategia.pared_en_el_control())
            || (matches!(op.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) && p.compensacion == crate::generador::TipoCompensacion::Tensor)
        {
            // En bloque y por el tensor: se entra a pique y la pared la compensa el control.
            a_pique()?;
            if op.tipo != TipoOperacion::Vaciado || op.cajera.opciones.estrategia == crate::generador::EstrategiaCajera::Tensor {
                let Some(memoria) = tensor.as_deref_mut() else { return Err(err(ErrorGenerar::DemasiadoComplejo("por el tensor: falta la memoria de las hojas"))) };
                let t = u8::try_from(f.numero_t).map_err(|_| err(ErrorGenerar::Parametro("por el tensor: el número de la herramienta pasa de 255")))?;
                let c = if op.tipo == TipoOperacion::Vaciado {
                    crate::tensor::vaciar_por_el_tensor(&mut elementos[..k], contornos, &p, t, memoria, &mut w)
                } else {
                    crate::tensor::recortar_por_el_tensor(&mut elementos[..k], contornos, &p, t, op.tipo == TipoOperacion::ContornoInterior, memoria, &mut w)
                }
                .map_err(err)?;
                r.contornos += c.contornos;
            } else {
                // El bloque solo recorre en XY; aquí van las bajadas, en ciclos iguales hasta el fondo.
                use trayectorias::bloque::{ciclos, FiguraBloque, Pasada};
                let h = Pasada { t: f.numero_t, diametro: p.diametro, d: f.numero_t, bajada: if p.paso_z > Q64::CERO { p.paso_z } else { p.profundidad }, avance: p.avance, avance_z: p.avance_z, paso: p.vaciado.paso };
                let mut figuras = [None; MAX_BLOQUES];
                let mut nf = 0usize;
                let hay = FiguraBloque::de(&elementos[..k], |fig| {
                    if nf < MAX_BLOQUES {
                        figuras[nf] = Some(fig);
                    }
                    nf += 1;
                });
                if hay.is_none() {
                    return Err(err(ErrorGenerar::Parametro("en bloque: la capa tiene que tener solo círculos o un rectángulo derecho")));
                }
                if n_bloques + nf > MAX_BLOQUES {
                    return Err(err(ErrorGenerar::Parametro("en bloque: demasiadas figuras en el programa (hasta 64)")));
                }
                for fig in figuras[..nf].iter().flatten() {
                    fig.probar(&h).map_err(err)?;
                    ciclos(&mut w, fig.centro(), p.z_superficie, p.profundidad, p.z_seguro, &h, PRIMER_BLOQUE + n_bloques as u32);
                    bloques[n_bloques] = Some((*fig, h, i));
                    n_bloques += 1;
                    r.contornos += 1;
                }
            }
        } else {
            let c = if op.tipo == TipoOperacion::Vaciado {
                crate::generador::vaciar(&mut elementos[..k], contornos, &p, &mut w).map_err(err)?
            } else {
                cortar(&mut elementos[..k], contornos, &[], &p, &mut w).map_err(err)?
            };
            r.contornos += c.contornos;
            r.sin_alcanzar += c.sin_alcanzar;
            r.sin_puentes += c.sin_puentes;
            r.sin_entrada += c.sin_entrada;
        }
        if let Some(q) = op.referencia.salida.map(corrido) {
            w.texto("G0").palabra('Z', p.z_seguro).fin();
            w.texto("G0").palabra('X', q.x).palabra('Y', q.y).fin();
        }
        if de_costado {
            // De vuelta a la trama de la cara: el plano y arriba.
            w.sin_trama();
            w.texto("G17").fin();
            w.texto("G0").palabra('Z', z_seguro).fin();
        }
        if let Some(d) = despeje {
            w.texto("G0").palabra('Z', d).fin();
        }
        w.linea_del_usuario(op.texto_despues.como_str());
        r.operaciones += 1;
    }
    if refrigerante != Refrigerante::Ninguno {
        w.texto("M9").fin();
    }
    if proceso.almacen > 0 {
        w.fin_con_almacen();
    }
    if n_bloques == 0 {
        w.pie();
    } else {
        // Los bloques van después del fin del programa: solo se corren cuando se los llama.
        w.texto("M5").fin();
        w.texto("M30").fin();
        for (j, b) in bloques[..n_bloques].iter().enumerate() {
            if let Some((fig, h, i)) = b {
                fig.bloque(&mut w, h, PRIMER_BLOQUE + j as u32).map_err(|error| ErrorProceso::Operacion { operacion: *i, error })?;
            }
        }
        w.texto("%").fin();
    }
    r.lineas = w.lineas();
    Ok(r)
}

// ── Archivo ──────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoErrorArchivoProceso {
    Sintaxis,
    ClaveDesconocida,
    ValorInvalido,
    FueraDeOperacion,
    DemasiadasOperaciones,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorArchivoProceso {
    pub linea: u32,
    pub tipo: TipoErrorArchivoProceso,
}

impl fmt::Display for ErrorArchivoProceso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "proceso, línea {}: ", self.linea)?;
        f.write_str(match self.tipo {
            TipoErrorArchivoProceso::Sintaxis => "se esperaba \"clave = valor\" o \"[operacion]\"",
            TipoErrorArchivoProceso::ClaveDesconocida => "clave desconocida",
            TipoErrorArchivoProceso::ValorInvalido => "valor inválido",
            TipoErrorArchivoProceso::FueraDeOperacion => "falta \"[operacion]\" antes de este dato",
            TipoErrorArchivoProceso::DemasiadasOperaciones => "demasiadas operaciones",
        })
    }
}

fn texto_tipo(t: TipoOperacion) -> &'static str {
    match t {
        TipoOperacion::Perforado => "perforado",
        TipoOperacion::Grabado => "grabado",
        TipoOperacion::Vaciado => "vaciado",
        TipoOperacion::ContornoInterior => "interior",
        TipoOperacion::ContornoExterior => "exterior",
        TipoOperacion::Planeado => "planeado",
        TipoOperacion::FresadoCircular => "circular",
        TipoOperacion::MandrinadoHelicoidal => "helicoidal",
        TipoOperacion::FresadoRosca => "rosca",
        TipoOperacion::Ranura => "ranura",
        TipoOperacion::Relieve => "relieve",
        TipoOperacion::TalladoV => "en_v",
        TipoOperacion::Sierra => "sierra",
    }
}

impl Proceso {
    pub fn leer(texto: &[u8]) -> Result<Proceso, ErrorArchivoProceso> {
        let mut p = Proceso::default();
        let texto = core::str::from_utf8(texto).map_err(|_| ErrorArchivoProceso { linea: 1, tipo: TipoErrorArchivoProceso::Sintaxis })?;
        let mut actual: Option<Operacion> = None;
        let cerrar = |p: &mut Proceso, actual: &mut Option<Operacion>, linea: u32| -> Result<(), ErrorArchivoProceso> {
            if let Some(o) = actual.take() {
                p.operaciones.agregar(o).map_err(|_| ErrorArchivoProceso { linea, tipo: TipoErrorArchivoProceso::DemasiadasOperaciones })?;
            }
            Ok(())
        };
        for (i, l) in texto.lines().enumerate() {
            let n = i as u32 + 1;
            let error = |tipo| ErrorArchivoProceso { linea: n, tipo };
            // Comentario es la línea que empieza con «#» (las capas propias del CAM, como la del
            // relieve, empiezan con «#» y van enteras).
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if l == "[operacion]" || l == "[operación]" {
                cerrar(&mut p, &mut actual, n)?;
                actual = Some(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::VACIO, 1));
                continue;
            }
            let (clave, v) = l.split_once('=').ok_or(error(TipoErrorArchivoProceso::Sintaxis))?;
            let (clave, v) = (clave.trim(), v.trim());
            let inval = error(TipoErrorArchivoProceso::ValorInvalido);
            let dec = || leer_decimal(v).ok_or(inval);
            match clave {
                "material.nombre" => p.material.nombre = Nombre::nuevo(v),
                "material.largo" => p.material.largo = dec()?,
                "material.ancho" => p.material.ancho = dec()?,
                "material.espesor" => p.material.espesor = dec()?,
                "material.grupo" => p.material.grupo = GrupoMaterial::de_clave(v).ok_or(inval)?,
                "setup.origen" => {
                    p.setup.origen = match v {
                        "esquina" => Origen::Esquina,
                        "centro" => Origen::Centro,
                        _ => return Err(inval),
                    }
                }
                "setup.cara" => p.setup.cara = CARAS_MECANIZADO.iter().copied().find(|c| c.clave() == v).ok_or(inval)?,
                "setup.lateral" => p.setup.lateral = matches!(v, "si" | "sí"),
                "setup.z_seguro" => p.setup.z_seguro = dec()?,
                "setup.sobrepasada" => p.setup.sobrepasada = dec()?,
                "setup.origen_trabajo" => p.setup.origen_trabajo = origen_de(v).ok_or(inval)?,
                "setup.sobreespesor" => p.setup.sobreespesor = dec()?,
                "setup.sujecion" => p.setup.sujecion = Sujecion::de_tipo(TipoSujecion::de_clave(v).ok_or(inval)?),
                "setup.sujecion.alto" => p.setup.sujecion.alto = dec()?,
                "setup.sujecion.largo" => p.setup.sujecion.largo = dec()?,
                "setup.sujecion.ancho" => p.setup.sujecion.ancho = dec()?,
                "setup.sujecion.entra" => p.setup.sujecion.entra = dec()?,
                "setup.sujecion.cantidad" => p.setup.sujecion.cantidad = v.parse().map_err(|_| inval)?,
                "ciclos_fijos" => {
                    p.ciclos_fijos = match v {
                        "si" | "sí" => true,
                        "no" => false,
                        _ => return Err(inval),
                    }
                }
                _ => {
                    let o = actual.as_mut().ok_or(if matches!(clave, "nombre" | "tipo" | "capa" | "herramienta" | "profundidad" | "sentido" | "activa") {
                        error(TipoErrorArchivoProceso::FueraDeOperacion)
                    } else {
                        error(TipoErrorArchivoProceso::ClaveDesconocida)
                    })?;
                    match clave {
                        "nombre" => o.nombre = Nombre::nuevo(v),
                        "tipo" => {
                            o.tipo = TIPOS_OPERACION.iter().copied().find(|t| texto_tipo(*t) == v).ok_or(inval)?;
                            o.puentes = puentes_de(o.tipo);
                        }
                        "puentes" => o.puentes = v.parse().ok().filter(|n| *n <= MAX_PUENTES).ok_or(inval)?,
                        "capa" => o.capa = Nombre::nuevo(if v == "*" { "" } else { v }),
                        "herramienta" => o.herramienta = v.trim_start_matches('T').parse().map_err(|_| inval)?,
                        "profundidad" => o.profundidad = if v == "pasante" { Profundidad::Pasante } else { Profundidad::Fija(dec()?) },
                        "paso_lateral" => o.paso_lateral = dec()?,
                        "sobremetal" => o.sobremetal = dec()?,
                        "relieve.estrategia" => o.relieve = o.relieve.con_clave(v).ok_or(inval)?,
                        "relieve.direccion" => o.relieve.en_y = match v { "y" => true, "x" => false, _ => return Err(inval) },
                        "despeje" => o.enlace.despeje = Some(dec()?),
                        "retiro" => o.enlace.retiro = Some(dec()?),
                        "plano_avance" => o.enlace.plano_avance = Some(dec()?),
                        "tope" => o.enlace.tope = dec()?,
                        "ciclo" => o.perforado.ciclo = CICLOS.iter().copied().find(|c| c.clave() == v).ok_or(inval)?,
                        "picoteo" => o.perforado.picoteo = dec().ok().filter(|d| *d >= Q64::CERO).ok_or(inval)?,
                        "espera" => o.perforado.espera = dec().ok().filter(|d| *d >= Q64::CERO).ok_or(inval)?,
                        "retorno" => {
                            o.perforado.retorno_r = match v {
                                "r" | "R" => true,
                                "inicial" => false,
                                _ => return Err(inval),
                            }
                        }
                        "contorno.sobremetal_pared" => o.contorno.sobremetal_pared = dec()?,
                        "contorno.sobremetal_piso" => o.contorno.sobremetal_piso = dec()?,
                        "contorno.pasadas_desbaste" => o.contorno.pasadas_desbaste = v.parse().map_err(|_| inval)?,
                        "contorno.separacion_desbaste" => o.contorno.separacion_desbaste = dec()?,
                        "contorno.pasadas_acabado" => o.contorno.pasadas_acabado = v.parse().map_err(|_| inval)?,
                        "contorno.separacion_acabado" => o.contorno.separacion_acabado = dec()?,
                        "contorno.acabado_solo_al_fondo" => {
                            o.contorno.acabado_solo_al_fondo = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        "contorno.paso_z" => o.contorno.paso_z = dec()?,
                        "contorno.pasadas_z_acabado" => o.contorno.pasadas_z_acabado = v.parse().map_err(|_| inval)?,
                        "contorno.paso_z_acabado" => o.contorno.paso_z_acabado = dec()?,
                        "contorno.entrada" => o.contorno.entrada_salida.entrada = leer_guia(v).ok_or(inval)?,
                        "contorno.salida" => o.contorno.entrada_salida.salida = leer_guia(v).ok_or(inval)?,
                        "contorno.solape" => o.contorno.entrada_salida.solape = dec()?,
                        "cajera.sobremetal_pared" => o.cajera.sobremetal_pared = dec()?,
                        "cajera.sobremetal_piso" => o.cajera.sobremetal_piso = dec()?,
                        "cajera.paso_z" => o.cajera.paso_z = dec()?,
                        "cajera.pasadas_z_acabado" => o.cajera.pasadas_z_acabado = v.parse().map_err(|_| inval)?,
                        "cajera.paso_z_acabado" => o.cajera.paso_z_acabado = dec()?,
                        "agujeros.diametro" => o.agujeros.diametro = dec()?,
                        "agujeros.paso_radial" => o.agujeros.paso_radial = dec()?,
                        "agujeros.paso_helice" => o.agujeros.paso_helice = dec()?,
                        "agujeros.pasadas_rosca" => o.agujeros.pasadas_rosca = v.parse().map_err(|_| inval)?,
                        "agujeros.rosca_exterior" | "agujeros.rosca_izquierda" | "ranura.tensor" => {
                            let b = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            };
                            match clave {
                                "agujeros.rosca_exterior" => o.agujeros.rosca_exterior = b,
                                "agujeros.rosca_izquierda" => o.agujeros.rosca_izquierda = b,
                                _ => o.agujeros.tensor = b,
                            }
                        }
                        "grabado.ancho" => o.grabado_ancho = dec()?,
                        "texto.antes" => o.texto_antes = TextoPrograma::nuevo(v),
                        "referencia.entrada" | "referencia.salida" => {
                            let mut it = v.split_whitespace();
                            let x = it.next().and_then(leer_decimal).ok_or(inval)?;
                            let y = it.next().and_then(leer_decimal).ok_or(inval)?;
                            if it.next().is_some() {
                                return Err(inval);
                            }
                            let q = Some(Punto2::new(x, y));
                            if clave == "referencia.entrada" {
                                o.referencia.entrada = q;
                            } else {
                                o.referencia.salida = q;
                            }
                        }
                        "texto.despues" => o.texto_despues = TextoPrograma::nuevo(v),
                        "trama" => {
                            // «eje signo corrimiento» para x, y, z de la figura: «0 1 0 2 1 10 1 -1 60».
                            let mut it = v.split_whitespace();
                            let mut uno = || -> Option<(u8, i8, Q64)> {
                                let j: u8 = it.next()?.parse().ok().filter(|j| *j < 3)?;
                                let s: i8 = it.next()?.parse().ok().filter(|s: &i8| s.abs() == 1)?;
                                Some((j, s, leer_decimal(it.next()?)?))
                            };
                            let ejes = [uno().ok_or(inval)?, uno().ok_or(inval)?, uno().ok_or(inval)?];
                            o.trama = Some(crate::generador::Trama { ejes });
                        }
                        "planeado.paso" => o.planeado.paso = dec()?,
                        "planeado.sobrepaso" => o.planeado.sobrepaso = dec()?,
                        "planeado.extension" => o.planeado.extension = dec()?,
                        "planeado.un_sentido" => {
                            o.planeado.un_sentido = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        "cajera.estrategia" => o.cajera.opciones.estrategia = crate::generador::ESTRATEGIAS_CAJERA.iter().copied().find(|e| e.clave() == v).ok_or(inval)?,
                        "cajera.de_adentro" => {
                            o.cajera.opciones.de_adentro = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        "cajera.paso" => o.cajera.opciones.paso = dec()?,
                        "cajera.acabados" => o.cajera.opciones.acabados = v.parse().map_err(|_| inval)?,
                        "cajera.separacion_acabado" => o.cajera.opciones.separacion_acabado = dec()?,
                        "cajera.acabado_solo_al_fondo" => {
                            o.cajera.opciones.acabado_solo_al_fondo = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        "cajera.helice" => o.cajera.opciones.helice = dec()?,
                        "cajera.remecanizar" => o.cajera.opciones.remecanizar = dec()?,
                        "cajera.solape_abierta" => o.cajera.opciones.solape_abierta = dec()?,
                        "cajera.angulo" => o.cajera.opciones.angulo = dec()?,
                        "contorno.perfil" => {
                            // «redondeo 3 0» o «chaflan 2 6»: medida y profundidad de la boca.
                            let mut it = v.split_whitespace();
                            let chaflan = match it.next() {
                                Some("redondeo") => false,
                                Some("chaflan") => true,
                                _ => return Err(inval),
                            };
                            let medida = it.next().and_then(leer_decimal).ok_or(inval)?;
                            let desde = it.next().and_then(leer_decimal).ok_or(inval)?;
                            o.contorno.perfil = Some(Perfil { medida, chaflan, desde });
                        }
                        "contorno.chaflan" => {
                            let (a, b) = v.split_once(' ').ok_or(inval)?;
                            o.contorno.chaflan = Some(Chaflan { ancho: leer_decimal(a.trim()).ok_or(inval)?, punta: leer_decimal(b.trim()).ok_or(inval)? });
                        }
                        "contorno.esquinas" => o.contorno.esquinas = crate::generador::ESQUINAS.iter().copied().find(|e| e.clave() == v).ok_or(inval)?,
                        "contorno.compensacion" => o.contorno.compensacion = crate::generador::TIPOS_COMPENSACION.iter().copied().find(|c| c.clave() == v).ok_or(inval)?,
                        "orden" => o.perforado.orden = ORDENES.iter().copied().find(|c| c.clave() == v).ok_or(inval)?,
                        "chaflan_boca" => o.perforado.chaflan = dec()?.max(Q64::CERO),
                        "comp_punta" => {
                            o.perforado.comp_punta = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        "refrigerante" => {
                            o.refrigerante = match v {
                                "material" => Refrigerante::DelMaterial,
                                "no" | "ninguno" => Refrigerante::Ninguno,
                                "inundacion" => Refrigerante::Inundacion,
                                "niebla" => Refrigerante::Niebla,
                                _ => return Err(inval),
                            }
                        }
                        "sentido" => {
                            o.sentido = match v {
                                "concordante" => Sentido::Concordante,
                                "convencional" => Sentido::Convencional,
                                _ => return Err(inval),
                            }
                        }
                        "activa" => {
                            o.activa = match v {
                                "si" | "sí" => true,
                                "no" => false,
                                _ => return Err(inval),
                            }
                        }
                        _ => return Err(error(TipoErrorArchivoProceso::ClaveDesconocida)),
                    }
                }
            }
        }
        let fin = texto.lines().count() as u32;
        cerrar(&mut p, &mut actual, fin)?;
        Ok(p)
    }

    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        let mut b = [0u8; 160];
        let mut linea = |partes: &[&str]| {
            let mut k = 0;
            for p in partes {
                let n = p.len().min(159 - k);
                b[k..k + n].copy_from_slice(&p.as_bytes()[..n]);
                k += n;
            }
            b[k] = b'\n';
            salida(&b[..k + 1]);
        };
        let q = |v: Q64, buf: &mut [u8; 48]| -> usize { v.escribir_corto(4, buf).len() };
        let mut t = [0u8; 48];
        linea(&["# Proceso de mecanizado de CAM (se guarda al generar el G-code)."]);
        linea(&["material.nombre = ", self.material.nombre.como_str()]);
        for (clave, v) in [("material.largo = ", self.material.largo), ("material.ancho = ", self.material.ancho), ("material.espesor = ", self.material.espesor)] {
            let n = q(v, &mut t);
            linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
        }
        if self.material.grupo != GrupoMaterial::Madera {
            linea(&["material.grupo = ", self.material.grupo.clave()]);
        }
        linea(&["setup.origen = ", if self.setup.origen == Origen::Centro { "centro" } else { "esquina" }]);
        if self.setup.cara != CaraMecanizado::Arriba {
            linea(&["setup.cara = ", self.setup.cara.clave()]);
            if self.setup.lateral {
                linea(&["setup.lateral = si"]);
            }
        }
        for (clave, v) in [("setup.z_seguro = ", self.setup.z_seguro), ("setup.sobrepasada = ", self.setup.sobrepasada)] {
            let n = q(v, &mut t);
            linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
        }
        if self.setup.origen_trabajo != 1 {
            linea(&["setup.origen_trabajo = ", crate::generador::codigo_origen(self.setup.origen_trabajo)]);
        }
        if self.setup.sobreespesor != Q64::CERO {
            let n = q(self.setup.sobreespesor, &mut t);
            linea(&["setup.sobreespesor = ", core::str::from_utf8(&t[..n]).unwrap_or("0")]);
        }
        let s = self.setup.sujecion;
        if s.tipo != TipoSujecion::Ninguna {
            linea(&["setup.sujecion = ", s.tipo.clave()]);
            let bridas = s.tipo == TipoSujecion::Bridas;
            for (clave, v, va) in [("setup.sujecion.alto = ", s.alto, true), ("setup.sujecion.largo = ", s.largo, true), ("setup.sujecion.ancho = ", s.ancho, true), ("setup.sujecion.entra = ", s.entra, bridas)] {
                if va {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            if bridas {
                linea(&["setup.sujecion.cantidad = ", if s.cantidad == 4 { "4" } else { "2" }]);
            }
        }
        if self.ciclos_fijos {
            linea(&["ciclos_fijos = si"]);
        }
        for o in self.operaciones.iter() {
            linea(&[""]);
            linea(&["[operacion]"]);
            linea(&["nombre = ", o.nombre.como_str()]);
            linea(&["tipo = ", texto_tipo(o.tipo)]);
            linea(&["capa = ", if o.capa.esta_en_blanco() { "*" } else { o.capa.como_str() }]);
            let mut nb = [0u8; 12];
            let n = crate::trayectoria::escribir_entero(o.herramienta, &mut nb);
            linea(&["herramienta = ", core::str::from_utf8(&nb[..n]).unwrap_or("1")]);
            match o.profundidad {
                Profundidad::Pasante => linea(&["profundidad = pasante"]),
                Profundidad::Fija(d) => {
                    let n = q(d, &mut t);
                    linea(&["profundidad = ", core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            linea(&["sentido = ", if o.sentido == Sentido::Concordante { "concordante" } else { "convencional" }]);
            linea(&["activa = ", if o.activa { "si" } else { "no" }]);
            if o.tipo == TipoOperacion::Relieve {
                linea(&["relieve.estrategia = ", o.relieve.clave()]);
                linea(&["relieve.direccion = ", if o.relieve.en_y { "y" } else { "x" }]);
                for (clave, v) in [("paso_lateral = ", o.paso_lateral), ("sobremetal = ", o.sobremetal)] {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            if o.tipo == TipoOperacion::TalladoV {
                let n = q(o.paso_lateral, &mut t);
                linea(&["paso_lateral = ", core::str::from_utf8(&t[..n]).unwrap_or("0")]);
            }
            if matches!(o.tipo, TipoOperacion::ContornoExterior | TipoOperacion::ContornoInterior) {
                let n = crate::trayectoria::escribir_entero(o.puentes as u32, &mut nb);
                linea(&["puentes = ", core::str::from_utf8(&nb[..n]).unwrap_or("0")]);
            }
            // Enlace y refrigerante, solo si no son los de siempre (los archivos viejos no cambian).
            for (clave, v) in [("despeje = ", o.enlace.despeje), ("retiro = ", o.enlace.retiro), ("plano_avance = ", o.enlace.plano_avance), ("tope = ", (o.enlace.tope != Q64::CERO).then_some(o.enlace.tope))] {
                if let Some(v) = v {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            match o.refrigerante {
                Refrigerante::DelMaterial => {}
                Refrigerante::Ninguno => linea(&["refrigerante = ninguno"]),
                Refrigerante::Inundacion => linea(&["refrigerante = inundacion"]),
                Refrigerante::Niebla => linea(&["refrigerante = niebla"]),
            }
            // Contorno: solo lo que no es de fábrica.
            let c = &o.contorno;
            let dc = ParamContorno::DE_FABRICA;
            for (clave, v, dv) in [
                ("contorno.sobremetal_pared = ", c.sobremetal_pared, dc.sobremetal_pared),
                ("contorno.sobremetal_piso = ", c.sobremetal_piso, dc.sobremetal_piso),
                ("contorno.separacion_desbaste = ", c.separacion_desbaste, dc.separacion_desbaste),
                ("contorno.separacion_acabado = ", c.separacion_acabado, dc.separacion_acabado),
                ("contorno.paso_z = ", c.paso_z, dc.paso_z),
                ("contorno.paso_z_acabado = ", c.paso_z_acabado, dc.paso_z_acabado),
            ] {
                if v != dv {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            for (clave, v, dv) in [("contorno.pasadas_desbaste = ", c.pasadas_desbaste, dc.pasadas_desbaste), ("contorno.pasadas_acabado = ", c.pasadas_acabado, dc.pasadas_acabado), ("contorno.pasadas_z_acabado = ", c.pasadas_z_acabado, dc.pasadas_z_acabado)] {
                if v != dv {
                    let n = crate::trayectoria::escribir_entero(v as u32, &mut nb);
                    linea(&[clave, core::str::from_utf8(&nb[..n]).unwrap_or("0")]);
                }
            }
            if c.acabado_solo_al_fondo {
                linea(&["contorno.acabado_solo_al_fondo = si"]);
            }
            for (clave, g) in [("contorno.entrada = ", c.entrada_salida.entrada), ("contorno.salida = ", c.entrada_salida.salida)] {
                if g != crate::generador::Guia::NINGUNA {
                    let (mut a, mut b2, mut c2) = ([0u8; 48], [0u8; 48], [0u8; 48]);
                    let (la, lb, lc) = (g.largo_recta.escribir_corto(4, &mut a).len(), g.radio_arco.escribir_corto(4, &mut b2).len(), g.barrido_arco.escribir_corto(4, &mut c2).len());
                    fn txt(b: &[u8], n: usize) -> &str {
                        core::str::from_utf8(&b[..n]).unwrap_or("0")
                    }
                    linea(&[clave, txt(&a, la), if g.perpendicular { " si " } else { " no " }, txt(&b2, lb), " ", txt(&c2, lc)]);
                }
            }
            if let Some(ch) = c.chaflan {
                let (mut a, mut b2) = ([0u8; 48], [0u8; 48]);
                let (la, lb) = (ch.ancho.escribir_corto(4, &mut a).len(), ch.punta.escribir_corto(4, &mut b2).len());
                linea(&["contorno.chaflan = ", core::str::from_utf8(&a[..la]).unwrap_or("0"), " ", core::str::from_utf8(&b2[..lb]).unwrap_or("0")]);
            }
            if let Some(pf) = c.perfil {
                let (mut a, mut b2) = ([0u8; 48], [0u8; 48]);
                let (la, lb) = (pf.medida.escribir_corto(4, &mut a).len(), pf.desde.escribir_corto(4, &mut b2).len());
                let tipo = if pf.chaflan { "contorno.perfil = chaflan " } else { "contorno.perfil = redondeo " };
                linea(&[tipo, core::str::from_utf8(&a[..la]).unwrap_or("0"), " ", core::str::from_utf8(&b2[..lb]).unwrap_or("0")]);
            }
            if c.compensacion != dc.compensacion {
                linea(&["contorno.compensacion = ", c.compensacion.clave()]);
            }
            if c.esquinas != dc.esquinas {
                linea(&["contorno.esquinas = ", c.esquinas.clave()]);
            }
            if c.entrada_salida.solape != Q64::CERO {
                let n = q(c.entrada_salida.solape, &mut t);
                linea(&["contorno.solape = ", core::str::from_utf8(&t[..n]).unwrap_or("0")]);
            }
            // Agujeros y grabado: solo lo que no es de fábrica.
            let ag = &o.agujeros;
            let da = crate::agujeros::ParamAgujeros::DE_FABRICA;
            if let Some(t) = o.trama {
                let mut txt: [[u8; 48]; 3] = [[0; 48]; 3];
                let mut l = [0usize; 3];
                for k in 0..3 {
                    l[k] = t.ejes[k].2.escribir_corto(6, &mut txt[k]).len();
                }
                let d = |j: u8| ["0", "1", "2"][j as usize];
                let sg = |s: i8| if s < 0 { "-1" } else { "1" };
                let c = |k: usize| core::str::from_utf8(&txt[k][..l[k]]).unwrap_or("0");
                linea(&["trama = ", d(t.ejes[0].0), " ", sg(t.ejes[0].1), " ", c(0), " ", d(t.ejes[1].0), " ", sg(t.ejes[1].1), " ", c(1), " ", d(t.ejes[2].0), " ", sg(t.ejes[2].1), " ", c(2)]);
            }
            for (clave, v, dv) in [("agujeros.diametro = ", ag.diametro, da.diametro), ("agujeros.paso_radial = ", ag.paso_radial, da.paso_radial), ("agujeros.paso_helice = ", ag.paso_helice, da.paso_helice), ("grabado.ancho = ", o.grabado_ancho, Q64::CERO)] {
                if v != dv {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            if ag.pasadas_rosca != da.pasadas_rosca {
                let n = crate::trayectoria::escribir_entero(ag.pasadas_rosca as u32, &mut nb);
                linea(&["agujeros.pasadas_rosca = ", core::str::from_utf8(&nb[..n]).unwrap_or("1")]);
            }
            if ag.rosca_exterior {
                linea(&["agujeros.rosca_exterior = si"]);
            }
            if ag.rosca_izquierda {
                linea(&["agujeros.rosca_izquierda = si"]);
            }
            if ag.tensor {
                linea(&["ranura.tensor = si"]);
            }
            for (clave, r) in [("referencia.entrada = ", o.referencia.entrada), ("referencia.salida = ", o.referencia.salida)] {
                if let Some(r) = r {
                    let mut ty = [0u8; 48];
                    let nx = q(r.x, &mut t);
                    let ny = q(r.y, &mut ty);
                    linea(&[clave, core::str::from_utf8(&t[..nx]).unwrap_or("0"), " ", core::str::from_utf8(&ty[..ny]).unwrap_or("0")]);
                }
            }
            for (clave, t) in [("texto.antes = ", &o.texto_antes), ("texto.despues = ", &o.texto_despues)] {
                if !t.esta_en_blanco() {
                    linea(&[clave, t.como_str().trim()]);
                }
            }
            // Planeado: solo lo que no es de fábrica.
            let pl = &o.planeado;
            for (clave, v) in [("planeado.paso = ", pl.paso), ("planeado.sobrepaso = ", pl.sobrepaso), ("planeado.extension = ", pl.extension)] {
                if v != Q64::CERO {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            if pl.un_sentido {
                linea(&["planeado.un_sentido = si"]);
            }
            // Cajera: solo lo que no es de fábrica.
            let cj = &o.cajera;
            let dj = ParamCajera::DE_FABRICA;
            for (clave, v, dv) in [
                ("cajera.sobremetal_pared = ", cj.sobremetal_pared, dj.sobremetal_pared),
                ("cajera.sobremetal_piso = ", cj.sobremetal_piso, dj.sobremetal_piso),
                ("cajera.paso_z = ", cj.paso_z, dj.paso_z),
                ("cajera.paso_z_acabado = ", cj.paso_z_acabado, dj.paso_z_acabado),
                ("cajera.paso = ", cj.opciones.paso, dj.opciones.paso),
                ("cajera.separacion_acabado = ", cj.opciones.separacion_acabado, dj.opciones.separacion_acabado),
                ("cajera.helice = ", cj.opciones.helice, dj.opciones.helice),
                ("cajera.remecanizar = ", cj.opciones.remecanizar, dj.opciones.remecanizar),
                ("cajera.solape_abierta = ", cj.opciones.solape_abierta, dj.opciones.solape_abierta),
                ("cajera.angulo = ", cj.opciones.angulo, dj.opciones.angulo),
            ] {
                if v != dv {
                    let n = q(v, &mut t);
                    linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
            for (clave, v, dv) in [("cajera.pasadas_z_acabado = ", cj.pasadas_z_acabado, dj.pasadas_z_acabado), ("cajera.acabados = ", cj.opciones.acabados, dj.opciones.acabados)] {
                if v != dv {
                    let n = crate::trayectoria::escribir_entero(v as u32, &mut nb);
                    linea(&[clave, core::str::from_utf8(&nb[..n]).unwrap_or("0")]);
                }
            }
            if cj.opciones.estrategia != dj.opciones.estrategia {
                linea(&["cajera.estrategia = ", cj.opciones.estrategia.clave()]);
            }
            if cj.opciones.de_adentro != dj.opciones.de_adentro {
                linea(&["cajera.de_adentro = ", if cj.opciones.de_adentro { "si" } else { "no" }]);
            }
            if cj.opciones.acabado_solo_al_fondo {
                linea(&["cajera.acabado_solo_al_fondo = si"]);
            }
            // Perforado: solo lo que no es de fábrica.
            let f = &o.perforado;
            let d = Perforado::DE_FABRICA;
            if o.tipo == TipoOperacion::Perforado {
                if f.ciclo != d.ciclo {
                    linea(&["ciclo = ", f.ciclo.clave()]);
                }
                for (clave, v, dv) in [("picoteo = ", f.picoteo, d.picoteo), ("espera = ", f.espera, d.espera)] {
                    if v != dv {
                        let n = q(v, &mut t);
                        linea(&[clave, core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                    }
                }
                if f.retorno_r {
                    linea(&["retorno = r"]);
                }
                if f.orden != d.orden {
                    linea(&["orden = ", f.orden.clave()]);
                }
                if f.comp_punta {
                    linea(&["comp_punta = si"]);
                }
                if f.chaflan != d.chaflan {
                    let n = q(f.chaflan, &mut t);
                    linea(&["chaflan_boca = ", core::str::from_utf8(&t[..n]).unwrap_or("0")]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::dxf::{leer, ItemDxf};
    use crate::simulacion::{resumir, ConfiguracionSimulacion};
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    /// Pieza 100×60 (capa CORTE), agujeros (AGUJEROS: un círculo y un punto) y
    /// un grabado (GRABADO).
    const DXF: &str = "  0\nSECTION\n  2\nENTITIES\n\
          0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n100\n 20\n0\n 10\n100\n 20\n60\n 10\n0\n 20\n60\n\
          0\nCIRCLE\n  8\nAGUJEROS\n 10\n20\n 20\n30\n 40\n4\n\
          0\nPOINT\n  8\nagujeros\n 10\n80\n 20\n30\n\
          0\nLINE\n  8\nGRABADO\n 10\n40\n 20\n30\n 11\n60\n 21\n30\n\
          0\nENDSEC\n  0\nEOF\n";

    fn dibujo() -> (Vec<Elemento>, Vec<PuntoCapa>) {
        let (mut e, mut p) = (Vec::new(), Vec::new());
        leer(DXF.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, capa, .. } => p.push(PuntoCapa { p: q, capa }),
        })
        .unwrap();
        (e, p)
    }

    /// Genera con un dibujo dado (puede ser vacío).
    fn generar_con(proc_: &Proceso, b: &Biblioteca, e: &[Elemento], p: &mut [PuntoCapa]) -> Result<(String, ResumenProceso), ErrorProceso> {
        let mut e = e.to_vec();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
        let mut s = String::new();
        let r = generar_proceso(&mut e, &mut c, p, proc_, b, 3, |l| s.push_str(core::str::from_utf8(l).unwrap()))?;
        Ok((s, r))
    }

    fn generar(proc_: &Proceso, b: &Biblioteca) -> Result<(String, ResumenProceso), ErrorProceso> {
        let (mut e, mut p) = dibujo();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
        let mut s = String::new();
        let r = generar_proceso(&mut e, &mut c, &mut p, proc_, b, 3, |l| s.push_str(core::str::from_utf8(l).unwrap()))?;
        Ok((s, r))
    }

    #[test]
    fn propone_operaciones_por_capa() {
        let (e, p) = dibujo();
        let capas = capas_del_dibujo(&e, &p);
        assert_eq!(capas.len(), 3, "AGUJEROS y agujeros son la misma capa");
        let b = Biblioteca::de_fabrica();
        let pr = Proceso::proponer(&e, &p, &b);
        let ops: Vec<(TipoOperacion, &str, u32)> = pr.operaciones.iter().map(|o| (o.tipo, o.capa.como_str(), o.herramienta)).collect();
        assert_eq!(ops, [(TipoOperacion::Perforado, "AGUJEROS", 4), (TipoOperacion::Grabado, "GRABADO", 5), (TipoOperacion::ContornoExterior, "CORTE", 1)]);
        assert_eq!(pr.operaciones.iter().next().unwrap().nombre.como_str(), "Perforado · AGUJEROS");
        assert_eq!((pr.material.largo, pr.material.ancho), (Q64::de_entero(110), Q64::de_entero(70)));
    }

    #[test]
    fn capa_calado_son_huecos_pasantes() {
        // Los huecos de un calado en su capa, aunque el archivo no traiga la pieza que los rodea.
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nCIRCLE\n  8\nCALADO\n 10\n20\n 20\n20\n 40\n6\n\
              0\nLWPOLYLINE\n  8\nCALADO\n 70\n1\n 10\n40\n 20\n10\n 10\n60\n 20\n10\n 10\n50\n 20\n30\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| if let ItemDxf::Figura(f) = i { e.push(f) }).unwrap();
        let pr = Proceso::proponer(&e, &[], &Biblioteca::de_fabrica());
        let ops: Vec<(TipoOperacion, &str, Profundidad)> = pr.operaciones.iter().map(|o| (o.tipo, o.capa.como_str(), o.profundidad)).collect();
        assert_eq!(ops, [(TipoOperacion::ContornoInterior, "CALADO", Profundidad::Pasante)]);
    }

    #[test]
    fn tallado_en_v_de_una_capa() {
        // Una «L» (trazo 6) y una «O» (radios 8 y 4) en la capa «TALLADO V», sobre una pieza.
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n80\n 20\n0\n 10\n80\n 20\n50\n 10\n0\n 20\n50\n\
              0\nLWPOLYLINE\n  8\nTALLADO V\n 70\n1\n 10\n10\n 20\n10\n 10\n30\n 20\n10\n 10\n30\n 20\n16\n 10\n16\n 20\n16\n 10\n16\n 20\n40\n 10\n10\n 20\n40\n\
              0\nCIRCLE\n  8\nTALLADO V\n 10\n55\n 20\n25\n 40\n8\n\
              0\nCIRCLE\n  8\nTALLADO V\n 10\n55\n 20\n25\n 40\n4\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| if let ItemDxf::Figura(f) = i { e.push(f) }).unwrap();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &[], &b);
        let ops: Vec<(TipoOperacion, &str, u32, Profundidad)> = pr.operaciones.iter().map(|o| (o.tipo, o.capa.como_str(), o.herramienta, o.profundidad)).collect();
        assert_eq!(ops[0], (TipoOperacion::TalladoV, "TALLADO V", 5, Profundidad::Fija(Q64::de_entero(PROFUNDIDAD_EN_V))), "con el grabador en V, antes del corte");
        assert_eq!(nombre_tipo(TipoOperacion::TalladoV), "Tallado en V");
        // El archivo lo guarda con su paso lateral y lo devuelve igual.
        pr.operacion_mut(0).unwrap().paso_lateral = Q64::de_fraccion(1, 2);
        let mut a = String::new();
        pr.escribir(|l| a.push_str(core::str::from_utf8(l).unwrap()));
        assert!(a.contains("tipo = en_v\n") && a.contains("paso_lateral = 0.5\n"), "{a}");
        assert_eq!(Proceso::leer(a.as_bytes()).unwrap(), pr);
        // Sin la memoria del tallado en V no se puede.
        let mut sin = pr;
        sin.operacion_mut(1).unwrap().activa = false;
        assert!(matches!(generar_con(&sin, &b, &e, &mut []), Err(ErrorProceso::Operacion { operacion: 0, .. })));
        // Con la memoria: la fresa de 90° y Ø6 baja como mucho 3 (su cono), por el medio de la
        // «L» (3 de hondo) y de la «O» (2 de hondo).
        let celdas = 1 << 18;
        let (mut d, mut g, mut m, mut w) = (std::vec![0i64; celdas], std::vec![0u32; celdas], std::vec![0u8; celdas], std::vec![0i64; relieve::en_v::largo_trabajo(relieve::MAX_LADO)]);
        let mut mem = crate::generador_en_v::MemoriaV { dist: &mut d, rasgo: &mut g, marca: &mut m, trabajo: &mut w };
        let mut e2 = e.clone();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
        let mut s = String::new();
        let r = generar_proceso_con(&mut e2, &mut c, &mut [], &pr, &b, 3, None, Some(&mut mem), None, |l| s.push_str(core::str::from_utf8(l).unwrap())).unwrap();
        assert!(r.contornos >= 2, "{r:?}");
        let corte = &s[..s.find("(Contorno exterior").unwrap_or(s.len())];
        let zs: Vec<f64> = corte.lines().filter(|l| l.starts_with("G1")).filter_map(|l| l.split(' ').find(|w| w.starts_with('Z'))).map(|w| w[1..].parse().unwrap()).collect();
        assert!(zs.iter().all(|&z| z >= -3.0 - 1e-9), "nada debajo del cono");
        assert!(zs.iter().any(|&z| z < -2.9), "el medio de la L");
        assert!(zs.iter().any(|&z| (z + 2.0).abs() < 0.05), "el medio de la O");
        // Corrido al cero de pieza (la esquina): la «O» está en (55, 25).
        resumir(s.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
    }

    #[test]
    fn capa_adentro_de_otra_es_interior_y_va_antes() {
        // Pieza 100×60 (CORTE) con una ventana 40×20 en otra capa (VENTANA) y un
        // arco de radio grande en el borde de arriba (bulge 0,3).
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n100\n 20\n0\n 10\n100\n 20\n60\n 42\n0.3\n 10\n0\n 20\n60\n\
              0\nLWPOLYLINE\n  8\nVENTANA\n 70\n1\n 10\n30\n 20\n20\n 10\n70\n 20\n20\n 10\n70\n 20\n40\n 10\n30\n 20\n40\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| if let ItemDxf::Figura(f) = i { e.push(f) }).unwrap();
        let b = Biblioteca::de_fabrica();
        let pr = Proceso::proponer(&e, &[], &b);
        let ops: Vec<(TipoOperacion, &str)> = pr.operaciones.iter().map(|o| (o.tipo, o.capa.como_str())).collect();
        assert_eq!(ops, [(TipoOperacion::ContornoInterior, "VENTANA"), (TipoOperacion::ContornoExterior, "CORTE")]);
        // Caja exacta del arco: flecha = 50·0,3 = 15 → material 110 × 85.
        assert!((pr.material.largo - Q64::de_entero(110)).abs() < Q64::de_fraccion(1, 1000), "{:?}", pr.material.largo);
        assert!((pr.material.ancho - Q64::de_entero(85)).abs() < Q64::de_fraccion(1, 1000), "{:?}", pr.material.ancho);
        // La ventana queda del tamaño del dibujo (fresa de 6 por dentro: 33…67).
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 8];
        let mut s = String::new();
        generar_proceso(&mut e, &mut c, &mut [], &pr, &b, 3, |l| s.push_str(core::str::from_utf8(l).unwrap())).unwrap();
        let ventana = s.find("(Contorno interior · VENTANA)").unwrap();
        let corte = s.find("(Contorno exterior · CORTE)").unwrap();
        assert!(ventana < corte);
        assert!(s[ventana..corte].contains("X67 Y23") || s[ventana..corte].contains("X33 Y23"), "{}", &s[ventana..corte]);
    }

    #[test]
    fn perforado_avisa_si_el_circulo_no_es_de_la_broca() {
        // Ø5 justo, Ø5,004 (dentro de la tolerancia), Ø6 y un punto suelto (sin diámetro).
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nCIRCLE\n  8\nAGUJEROS\n 10\n10\n 20\n10\n 40\n2.5\n\
              0\nCIRCLE\n  8\nAGUJEROS\n 10\n30\n 20\n10\n 40\n2.502\n\
              0\nCIRCLE\n  8\nAGUJEROS\n 10\n50\n 20\n10\n 40\n3\n\
              0\nPOINT\n  8\nAGUJEROS\n 10\n70\n 20\n10\n\
              0\nENDSEC\n  0\nEOF\n";
        let (mut e, mut p) = (Vec::new(), Vec::new());
        leer(t.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, capa, .. } => p.push(PuntoCapa { p: q, capa }),
        })
        .unwrap();
        let b = Biblioteca::de_fabrica();
        let pr = Proceso::proponer(&e, &p, &b);
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 8];
        let r = generar_proceso(&mut e, &mut c, &mut p, &pr, &b, 3, |_| {}).unwrap();
        assert_eq!((r.agujeros, r.diametro_distinto), (4, 1));
    }

    #[test]
    fn perforado_saca_la_viruta_entre_pasos() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.material.espesor = Q64::de_entero(5);
        pr.setup.sobrepasada = Q64::CERO;
        let (g, _) = generar(&pr, &b).unwrap();
        let ini = g.find("(Perforado").unwrap();
        let fin = ini + g[ini..].find("(Grabado").unwrap();
        let primero: Vec<&str> = g[ini..fin].lines().skip_while(|l| !l.starts_with("G0 X")).skip(1).take_while(|l| !l.starts_with("G0 X")).collect();
        // Broca de paso 2 y punta 1,5: 5 + 1,5 = 6,5 en tres pasos y medio.
        assert_eq!(primero, ["G1 Z-2 F120", "G0 Z1", "G0 Z-1.5", "G1 Z-4", "G0 Z1", "G0 Z-3.5", "G1 Z-6", "G0 Z1", "G0 Z-5.5", "G1 Z-6.5", "G0 Z5"], "{}", &g[ini..fin]);
    }

    #[test]
    fn el_comentario_y_los_datos_del_taller_van_al_programa() {
        let (e, p) = dibujo();
        let mut b = Biblioteca::de_fabrica();
        let mut f = *b.buscar(4).unwrap();
        f.comentario = Nombre::nuevo("metal duro");
        f.corte.vc = Some(Q64::de_entero(47));
        b.reemplazar(4, f).unwrap();
        let pr = Proceso::proponer(&e, &p, &b);
        let (g, _) = generar(&pr, &b).unwrap();
        // Vc 47 con la broca de 5: 47000 / (π · 5) = 2992 rpm.
        assert!(g.contains("(T4 Broca 5 - metal duro)\nT4 M6\nM3 S2992\n"), "{g}");
    }

    #[test]
    fn el_texto_en_el_programa_se_valida_al_generar() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.operacion_mut(0).unwrap().texto_antes = TextoPrograma::nuevo("G4 P1");
        let (g, _) = generar(&pr, &b).unwrap();
        assert!(g.contains("\nG4 P1\n"), "{g}");
        // Lo que no es G-code (un archivo tocado a mano) no se escribe: se dice.
        pr.operacion_mut(0).unwrap().texto_despues = TextoPrograma::nuevo("hola mundo");
        let e2 = generar(&pr, &b).unwrap_err();
        assert!(std::format!("{e2}").contains("texto en el programa"), "{e2}");
        assert_eq!(validar_texto_programa("  "), Ok(()));
        assert!(validar_texto_programa("M0\nM1").is_err());
    }

    #[test]
    fn ciclos_de_perforado_y_su_archivo() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.material.espesor = Q64::de_entero(5);
        pr.setup.sobrepasada = Q64::CERO;
        pr.ciclos_fijos = true;
        let i = pr.operaciones.iter().position(|o| o.tipo == TipoOperacion::Perforado).unwrap();
        let op = pr.operacion_mut(i).unwrap();
        op.perforado = Perforado { ciclo: CicloPerforado::Espera, picoteo: Q64::UNO, espera: Q64::MEDIO, retorno_r: true, orden: OrdenPuntos::ZigzagX, comp_punta: true, chaflan: Q64::CERO };
        op.profundidad = Profundidad::Fija(Q64::de_entero(3));
        // El archivo guarda todo y lo devuelve igual.
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("ciclos_fijos = si\n") && t.contains("ciclo = espera\n") && t.contains("retorno = r\n") && t.contains("orden = zigzag_x\n") && t.contains("comp_punta = si\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
        // G82 con espera, retorno a R, y la punta sumada a la profundidad fija: 3 + 1,5.
        let (g, r) = generar(&pr, &b).unwrap();
        assert!(g.contains("G99 G82 Z-4.5 R1 P0.5 F120\n"), "{g}");
        assert_eq!(r.agujeros, 2);
        // El simulador entiende el ciclo: baja hasta −4,5.
        resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        let mut fondos = 0;
        crate::trayectoria::recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| fondos += (m.tramo.fin().z == Q64::de_fraccion(-9, 2)) as u32).unwrap();
        assert_eq!(fondos, 2, "un fondo por agujero");
        // Valores inválidos en el archivo.
        for mal in ["ciclo = taladrar", "picoteo = -1", "retorno = medio", "orden = azar"] {
            let t = std::format!("[operacion]\ntipo = perforado\n{mal}\n");
            assert!(Proceso::leer(t.as_bytes()).is_err(), "{mal}");
        }
    }

    #[test]
    fn contorno_con_sobremetal_y_pasadas_y_su_archivo() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        let i = pr.operaciones.iter().position(|o| o.tipo == TipoOperacion::ContornoExterior).unwrap();
        let op = pr.operacion_mut(i).unwrap();
        op.profundidad = Profundidad::Fija(Q64::de_entero(4));
        op.contorno = ParamContorno { sobremetal_piso: Q64::UNO, sobremetal_pared: Q64::de_fraccion(1, 2), pasadas_desbaste: 2, separacion_desbaste: Q64::de_entero(2), pasadas_acabado: 1, separacion_acabado: Q64::de_fraccion(1, 4), acabado_solo_al_fondo: true, paso_z: Q64::de_fraccion(3, 2), pasadas_z_acabado: 1, paso_z_acabado: Q64::de_fraccion(1, 2), entrada_salida: crate::generador::EntradaSalida { entrada: crate::generador::Guia { largo_recta: Q64::de_entero(3), perpendicular: true, radio_arco: Q64::de_entero(4), barrido_arco: Q64::de_entero(90) }, salida: crate::generador::Guia { largo_recta: Q64::de_entero(3), perpendicular: false, radio_arco: Q64::CERO, barrido_arco: Q64::CERO }, solape: Q64::UNO }, compensacion: crate::generador::TipoCompensacion::Desgaste, esquinas: crate::generador::Esquinas::Agudas, chaflan: None, perfil: None };
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("contorno.sobremetal_piso = 1\n") && t.contains("contorno.pasadas_desbaste = 2\n") && t.contains("contorno.acabado_solo_al_fondo = si\n") && t.contains("contorno.compensacion = desgaste\n") && t.contains("contorno.esquinas = agudas\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
        // El piso queda a 4 − 1 = 3: nada baja de −3 en el contorno.
        let (g, _) = generar(&pr, &b).unwrap();
        let ini = g.find("(Contorno exterior").unwrap();
        let seccion = &g[ini..];
        assert!(seccion.contains("Z-3") && !seccion.contains("Z-3.5") && !seccion.contains("Z-4"), "{seccion}");
        // Pasos de 1,5 hasta −2,5 y uno de acabado de 0,5.
        assert!(seccion.contains("Z-1.5") && seccion.contains("Z-2.5"), "{seccion}");
        assert!(seccion.contains("G41 D") && seccion.contains("G40 G1"), "desgaste: G41/G42 en las rectas: {seccion}");
        // Por dentro del rectángulo, una entrada enorme no entra: se avisa en el resumen.
        let mut pr2 = pr;
        let ii = pr2.operaciones.iter().position(|o| o.tipo == TipoOperacion::ContornoInterior || o.tipo == TipoOperacion::ContornoExterior).unwrap();
        let grande = crate::generador::Guia { largo_recta: Q64::de_entero(200), perpendicular: true, radio_arco: Q64::de_entero(100), barrido_arco: Q64::de_entero(90) };
        let o2 = pr2.operacion_mut(ii).unwrap();
        o2.tipo = TipoOperacion::ContornoInterior;
        o2.contorno.entrada_salida.entrada = grande;
        o2.contorno.compensacion = crate::generador::TipoCompensacion::Computadora;
        let (_, r2) = generar(&pr2, &b).unwrap();
        assert!(r2.sin_entrada > 0, "{r2:?}");
        // Con G41/G42 no se puede ir sin entrada: es un error que pide achicarla.
        pr2.operacion_mut(ii).unwrap().contorno.compensacion = crate::generador::TipoCompensacion::Desgaste;
        assert!(matches!(generar(&pr2, &b), Err(ErrorProceso::Operacion { error: ErrorGenerar::Parametro(m), .. }) if m.contains("achicalas")));
        // Sobremetal del piso mayor que la profundidad: error.
        pr.operacion_mut(i).unwrap().contorno.sobremetal_piso = Q64::de_entero(5);
        assert!(generar(&pr, &b).is_err());
    }

    #[test]
    fn trama_de_una_pared_en_el_archivo() {
        let t = crate::generador::Trama { ejes: [(0, -1, Q64::de_entero(70)), (2, 1, Q64::de_entero(-20)), (1, -1, Q64::de_fraccion(121, 2))] };
        let mut pr = Proceso::default();
        let mut op = Operacion::nueva(TipoOperacion::Vaciado, Nombre::nuevo("CORTE 5 H4"), 1);
        op.trama = Some(t);
        let _ = pr.operaciones.agregar(op);
        let mut s = Vec::new();
        pr.escribir(|l| s.extend_from_slice(l));
        assert!(String::from_utf8(s.clone()).unwrap().contains("trama = 0 -1 70 2 1 -20 1 -1 60.5\n"), "{}", String::from_utf8_lossy(&s));
        assert_eq!(Proceso::leer(&s).unwrap().operaciones.iter().next().unwrap().trama, Some(t));
        assert_eq!(t.plano(), "G18");
        assert!(t.espejo());
    }

    #[test]
    fn perfil_en_el_archivo() {
        let r = Perfil { medida: Q64::de_entero(3), chaflan: false, desde: Q64::de_entero(6) };
        let mut pr = Proceso::default();
        let mut op = Operacion::nueva(TipoOperacion::ContornoInterior, Nombre::nuevo("REDONDEO 3 P6"), 1);
        op.contorno.perfil = Some(r);
        let _ = pr.operaciones.agregar(op);
        let mut t = Vec::new();
        pr.escribir(|l| t.extend_from_slice(l));
        assert!(String::from_utf8(t.clone()).unwrap().contains("contorno.perfil = redondeo 3 6\n"));
        assert_eq!(Proceso::leer(&t).unwrap().operaciones.iter().next().unwrap().contorno.perfil, Some(r));
    }

    #[test]
    fn chaflan_2d_con_la_fresa_en_v() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        let i = pr.operaciones.iter().position(|o| o.tipo == TipoOperacion::ContornoExterior).unwrap();
        let v = b.iter().find(|f| f.herramienta.tipo == TipoHerramienta::Grabador).unwrap().numero_t;
        let op = pr.operacion_mut(i).unwrap();
        op.herramienta = v;
        op.contorno.chaflan = Some(Chaflan { ancho: Q64::UNO, punta: Q64::de_fraccion(1, 2) });
        // V de 90° (tan 45° = 1): la punta a 0,5 de la arista y a 1 + 0,5 de hondo.
        let h = &b.buscar(v).unwrap().herramienta;
        // tan 45° sale de seno y coseno en Q64: 1 ± ~10⁻⁹, así que se compara al micrón.
        let (o, d) = geometria_chaflan(&op.contorno.chaflan.unwrap(), h).unwrap();
        let micron = Q64::de_fraccion(1, 1000);
        assert!((o - Q64::de_fraccion(1, 2)).abs() < micron && (d - Q64::de_fraccion(3, 2)).abs() < micron, "{o:?} {d:?}");
        let (g, _) = generar(&pr, &b).unwrap();
        let seccion = &g[g.find("(Contorno exterior").unwrap()..];
        assert!(seccion.contains("Z-1.5") && !seccion.contains("Z-1.6") && !seccion.contains("Z-2"), "una sola pasada a −1,5: {seccion}");
        // El centro va a 0,5 de la pieza 0…100 × 0…60: pasa por X−0.5 y por X100.5.
        assert!(seccion.contains("X-0.5") && seccion.contains("X100.5"), "{seccion}");
        // El archivo lo guarda.
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("contorno.chaflan = 1 0.5\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
        // Errores: fresa plana, chaflán que no entra en el cono, compensación en el control.
        let error = |pr: &Proceso| match generar(pr, &b) {
            Err(ErrorProceso::Operacion { error: ErrorGenerar::Parametro(m), .. }) => m,
            otro => panic!("{otro:?}"),
        };
        let mut plana = pr;
        plana.operacion_mut(i).unwrap().herramienta = 1;
        assert!(error(&plana).contains("punta cónica"));
        let mut grande = pr;
        grande.operacion_mut(i).unwrap().contorno.chaflan = Some(Chaflan { ancho: Q64::de_entero(3), punta: Q64::UNO });
        assert!(error(&grande).contains("no entra en el cono"));
        let mut control = pr;
        let c = &mut control.operacion_mut(i).unwrap().contorno;
        c.compensacion = crate::generador::TipoCompensacion::Control;
        let g = crate::generador::Guia { largo_recta: Q64::de_entero(5), perpendicular: false, radio_arco: Q64::CERO, barrido_arco: Q64::CERO };
        c.entrada_salida = crate::generador::EntradaSalida { entrada: g, salida: g, solape: Q64::CERO };
        assert!(error(&control).contains("compensa en la computadora"));
    }

    #[test]
    fn cajera_con_sus_opciones_y_su_archivo() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        // El rectángulo como cajera, 4 mm, con todas las opciones.
        let i = pr.operaciones.iter().position(|o| o.tipo == TipoOperacion::ContornoExterior).unwrap();
        let op = pr.operacion_mut(i).unwrap();
        op.tipo = TipoOperacion::Vaciado;
        // Al cambiar de tipo, los puentes de fábrica del tipo nuevo (en una cajera no hay).
        op.puentes = puentes_de(TipoOperacion::Vaciado);
        op.profundidad = Profundidad::Fija(Q64::de_entero(4));
        op.cajera = ParamCajera {
            sobremetal_pared: Q64::de_fraccion(3, 10),
            sobremetal_piso: Q64::de_fraccion(1, 2),
            paso_z: Q64::de_fraccion(7, 4),
            pasadas_z_acabado: 1,
            paso_z_acabado: Q64::de_fraccion(1, 4),
            opciones: crate::generador::OpcionesVaciado { estrategia: crate::generador::EstrategiaCajera::UnSentido, de_adentro: false, paso: Q64::de_entero(2), acabados: 2, separacion_acabado: Q64::de_fraccion(1, 2), acabado_solo_al_fondo: true, helice: Q64::de_entero(2), remecanizar: Q64::de_entero(10), solape_abierta: Q64::de_fraccion(3, 2), angulo: Q64::de_entero(30) },
        };
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("cajera.estrategia = un_sentido\n") && t.contains("cajera.de_adentro = no\n") && t.contains("cajera.helice = 2\n") && t.contains("cajera.acabados = 2\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
        let (g, _) = generar(&pr, &b).unwrap();
        let seccion = &g[g.find("(Contorno exterior").unwrap()..];
        // Piso a 4 − 0,5 = 3,5: de a 1,75 hasta −3,25 y uno de acabado de 0,25.
        assert!(seccion.contains("Z-3.25") && seccion.contains("Z-3.5") && !seccion.contains("Z-4"), "{seccion}");
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        assert!(res.movimientos > 0);
        // Sobremetal del piso de más: error.
        pr.operacion_mut(i).unwrap().cajera.sobremetal_piso = Q64::de_entero(5);
        assert!(generar(&pr, &b).is_err());
    }

    /// El vaciado en bloque desde el CAM: un rectángulo de 200 × 100 y una cazoleta de Ø35 sin su
    /// herramienta, los dos a 13 con la fresa de 12 de a 5. Cada figura, su bloque al final del
    /// programa; las bajadas en la operación; la pared, la compensa el control con D = T.
    #[test]
    fn el_vaciado_en_bloque_desde_el_cam() {
        use crate::biblioteca::{DatosCorte, Ficha};
        use crate::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
        use crate::trayectoria::{Interprete, TipoMovimiento, Tramo};
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nLWPOLYLINE\n  8\nCAJERA\n 70\n1\n 10\n0\n 20\n0\n 10\n200\n 20\n0\n 10\n200\n 20\n100\n 10\n0\n 20\n100\n\
              0\nCIRCLE\n  8\nCAZOLETA\n 10\n250\n 20\n50\n 40\n17.5\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| {
            if let ItemDxf::Figura(f) = i {
                e.push(f)
            }
        })
        .unwrap();
        let q = Q64::de_entero;
        let mut b = Biblioteca::de_fabrica();
        let fresa = Herramienta::nueva("Fresa plana 12", TipoHerramienta::Fresa, q(12), q(30), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
        b.agregar(Ficha { corte: DatosCorte { avance: q(3000), avance_z: q(1000), paso_z: q(5), ..DatosCorte::default() }, ..Ficha::nueva(6, fresa) }).unwrap();
        let mut pr = Proceso::default();
        pr.material.largo = q(300);
        pr.material.ancho = q(120);
        for capa in ["CAJERA", "CAZOLETA"] {
            let mut op = Operacion::nueva(TipoOperacion::Vaciado, Nombre::nuevo(capa), 6);
            op.profundidad = Profundidad::Fija(q(13));
            op.cajera.opciones.estrategia = crate::generador::EstrategiaCajera::EnBloque;
            let _ = pr.operaciones.agregar(op);
        }
        // El archivo guarda la estrategia.
        let mut a = String::new();
        pr.escribir(|l| a.push_str(core::str::from_utf8(l).unwrap()));
        assert!(a.contains("cajera.estrategia = en_bloque\n"), "{a}");
        assert_eq!(Proceso::leer(a.as_bytes()).unwrap(), pr);
        let (g, r) = generar_con(&pr, &b, &e, &mut []).unwrap();
        assert_eq!(r.contornos, 2);
        // Tres ciclos iguales por figura (13 de a 5: 4,333…), y los dos bloques después de M30.
        assert_eq!(g.matches("M98 P1000\n").count(), 3, "{g}");
        assert_eq!(g.matches("M98 P1001\n").count(), 3, "{g}");
        let fin = g.find("M30\n").unwrap();
        assert!(fin < g.find("O1000\n").unwrap() && g.find("O1000\n").unwrap() < g.find("O1001\n").unwrap() && g.ends_with("M99\n%\n"), "{g}");
        assert_eq!(g.matches("G41 D6").count(), 2, "{g}");
        // Cada bajada lleva su F (vuelve del bloque con la del corte) y el bloque, la suya.
        for l in g.lines().filter(|l| l.starts_with("G1 Z")) {
            assert!(l.ends_with(" F1000"), "{l}");
        }
        assert_eq!(g.matches("F3000").count(), 2, "{g}");
        // Con el radio de la de 12 en D6: la pared al dibujo y el fondo a −13, nada más abajo.
        let mut radios = [Q64::CERO; 8];
        radios[6] = q(6);
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        let (mut caja, mut redondo, mut z_min) = ((f64::MAX, f64::MAX, f64::MIN, f64::MIN), 0f64, 0f64);
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            for k in 0..=16 {
                let p = if matches!(m.tramo, Tramo::Arco(_)) { m.tramo.evaluar(Q64::de_fraccion(k, 16)) } else if k == 0 { m.tramo.inicio() } else { m.tramo.fin() };
                z_min = z_min.min(num(p.z));
                if (num(p.z) + 13.0).abs() < 1e-6 {
                    let (x, y) = (num(p.x), num(p.y));
                    if x < 220.0 {
                        caja = (caja.0.min(x - 6.0), caja.1.min(y - 6.0), caja.2.max(x + 6.0), caja.3.max(y + 6.0));
                    } else {
                        redondo = redondo.max(((x - 250.0).powi(2) + (y - 50.0).powi(2)).sqrt() + 6.0);
                    }
                }
            }
        };
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        let cerca = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(cerca(caja.0, 0.0) && cerca(caja.1, 0.0) && cerca(caja.2, 200.0) && cerca(caja.3, 100.0), "{caja:?}");
        assert!(cerca(redondo, 17.5), "{redondo}");
        assert!(cerca(z_min, -13.0), "{z_min}");
        // Lo que no se hace en bloque: el metal, otra figura y la fresa que no entra a pique.
        let mut metal = pr.clone();
        metal.material.grupo = GrupoMaterial::Aluminio;
        assert!(generar_con(&metal, &b, &e, &mut []).is_err());
        let mut otra = pr.clone();
        otra.operacion_mut(0).unwrap().herramienta = 1;
        assert!(std::format!("{}", generar_con(&otra, &b, &e, &mut []).unwrap_err()).contains("directa"));
        let triangulo: Vec<Elemento> = e.iter().copied().take(3).collect();
        assert!(std::format!("{}", generar_con(&pr, &b, &triangulo, &mut []).unwrap_err()).contains("solo círculos"));
    }

    /// El vaciado por el tensor desde el CAM: una figura libre del DXF (una polilínea con un lado
    /// inclinado y una media vuelta en arco) con una isla redonda, a 13 con la fresa de 12 de a 5.
    /// El lector compensa como el control (D6 = 6 mm) y se mira la fresa en su lugar: nunca pasa la
    /// pared ni pisa la isla, la pared se toca justo, el fondo es −13 y del piso no queda nada (salvo
    /// los rincones, donde la fresa redonda no entra).
    #[test]
    fn el_vaciado_por_el_tensor_desde_el_cam() {
        use crate::biblioteca::{DatosCorte, Ficha};
        use crate::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
        use crate::trayectoria::{Interprete, TipoMovimiento};
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nLWPOLYLINE\n  8\nCAJERA\n 70\n1\n 10\n60\n 20\n0\n 10\n260\n 20\n0\n 10\n260\n 20\n60\n 10\n210\n 20\n100\n 10\n60\n 20\n100\n 42\n1\n\
              0\nCIRCLE\n  8\nCAJERA\n 10\n120\n 20\n50\n 40\n15\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| {
            if let ItemDxf::Figura(f) = i {
                e.push(f)
            }
        })
        .unwrap();
        let q = Q64::de_entero;
        let mut b = Biblioteca::de_fabrica();
        let fresa = Herramienta::nueva("Fresa plana 12", TipoHerramienta::Fresa, q(12), q(30), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
        b.agregar(Ficha { corte: DatosCorte { avance: q(3000), avance_z: q(1000), paso_z: q(5), ..DatosCorte::default() }, ..Ficha::nueva(6, fresa) }).unwrap();
        let mut pr = Proceso::default();
        pr.material.largo = q(300);
        pr.material.ancho = q(120);
        let mut op = Operacion::nueva(TipoOperacion::Vaciado, Nombre::nuevo("CAJERA"), 6);
        op.profundidad = Profundidad::Fija(q(13));
        op.cajera.opciones.estrategia = crate::generador::EstrategiaCajera::Tensor;
        let _ = pr.operaciones.agregar(op);
        // El archivo guarda la estrategia.
        let mut a = String::new();
        pr.escribir(|l| a.push_str(core::str::from_utf8(l).unwrap()));
        assert!(a.contains("cajera.estrategia = tensor\n"), "{a}");
        assert_eq!(Proceso::leer(a.as_bytes()).unwrap(), pr);
        let generar = |pr: &Proceso, b: &Biblioteca, con_memoria: bool| {
            let mut e2 = e.clone();
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
            let mut mem = std::vec![0u64; crate::tensor::PALABRAS];
            let mut s = String::new();
            let t0 = std::time::Instant::now();
            let r = generar_proceso_con(&mut e2, &mut c, &mut [], pr, b, 3, None, None, con_memoria.then_some(&mut mem[..]), |l| s.push_str(core::str::from_utf8(l).unwrap()));
            r.map(|r| (s, r, t0.elapsed().as_secs_f64()))
        };
        let (g, r, t_gen) = generar(&pr, &b, true).unwrap();
        assert_eq!(r.contornos, 2);
        // Tres niveles (13 de a 5), cada uno con su vuelta por la figura y por la isla, con D6.
        assert_eq!(g.matches("G41 D6").count(), 6, "{g}");
        assert!(g.contains("G3 ") || g.contains("G2 "), "la media vuelta va en arco: {g}");
        // La fresa simulada en una rejilla de 0,25 mm.
        let mut radios = [Q64::CERO; 8];
        radios[6] = q(6);
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        // Cuánto le falta al centro para tocar la figura (negativo: la fresa pasa la pared o pisa
        // la isla): la menor distancia del centro a las rectas, al arco y a la isla, menos el radio.
        // Del lado de la media vuelta (x < 60), la del arco.
        let lados: [((f64, f64), (f64, f64)); 4] = [((60.0, 0.0), (260.0, 0.0)), ((260.0, 0.0), (260.0, 60.0)), ((260.0, 60.0), (210.0, 100.0)), ((210.0, 100.0), (60.0, 100.0))];
        let holgura = |x: f64, y: f64| {
            let mut h = f64::MAX;
            for ((ax, ay), (bx, by)) in lados {
                let (dx, dy) = (bx - ax, by - ay);
                let l = (dx * dx + dy * dy).sqrt();
                // Del lado de adentro (la figura va en sentido antihorario: adentro, a la izquierda).
                // La figura es convexa: la distancia a la pared es la menor a sus rectas enteras.
                h = h.min(((x - ax) * -dy + (y - ay) * dx) / l);
            }
            if x < 60.0 {
                h = h.min(50.0 - ((x - 60.0).powi(2) + (y - 50.0).powi(2)).sqrt());
            }
            h = h.min(((x - 120.0).powi(2) + (y - 50.0).powi(2)).sqrt() - 15.0);
            h - 6.0
        };
        let (nx, ny) = (1200usize, 480usize);
        let mut comido = std::vec![false; nx * ny];
        let (mut menor, mut z_min, mut z_mal) = (f64::MAX, 0f64, 0usize);
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            let (zi, zf) = (num(m.tramo.inicio().z), num(m.tramo.fin().z));
            z_min = z_min.min(zf);
            if zi.max(zf) >= 0.0 {
                return;
            }
            let pasos = (num(m.longitud) * 8.0).ceil().max(1.0) as i64;
            for k in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(k, pasos));
                let (x, y) = (num(p.x), num(p.y));
                menor = menor.min(holgura(x, y));
                if (num(p.z) + 13.0).abs() > 1e-6 && (num(p.z) + 10.0).abs() > 1e-6 && (num(p.z) + 5.0).abs() > 1e-6 {
                    z_mal += 1;
                }
                if (num(p.z) + 13.0).abs() < 1e-6 {
                    let (cx, cy) = (x * 4.0, y * 4.0);
                    for j in ((cy - 24.0).floor().max(0.0) as usize)..=((cy + 24.0).ceil() as usize).min(ny - 1) {
                        for i in ((cx - 24.0).floor().max(0.0) as usize)..=((cx + 24.0).ceil() as usize).min(nx - 1) {
                            if (i as f64 - cx).powi(2) + (j as f64 - cy).powi(2) <= 24.0 * 24.0 + 1e-9 {
                                comido[j * nx + i] = true;
                            }
                        }
                    }
                }
            }
        };
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        // Lo que queda en el piso: los puntos de adentro a más de 0,5 mm de la pared y de la isla,
        // lejos de los rincones (la fresa redonda no entra en un rincón).
        let rincones = [(260.0, 0.0), (260.0, 60.0), (210.0, 100.0)];
        let mut queda = 0;
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (i as f64 / 4.0, j as f64 / 4.0);
                let adentro = holgura(x, y) + 6.0;
                if adentro > 0.5 && rincones.iter().all(|&(rx, ry): &(f64, f64)| (x - rx).hypot(y - ry) > 12.0) && !comido[j * nx + i] {
                    queda += 1;
                    if std::env::var_os("CAM_PUNTOS").is_some() {
                        std::eprint!("({x},{y}) ");
                    }
                }
            }
        }
        std::eprintln!(
            "por el tensor desde el CAM: {} líneas en {t_gen:.3} s; la fresa queda a {menor:.6} mm de la pared (lo más cerca); fondo {z_min}; Z fuera de los niveles {z_mal}; quedan {queda} puntos del piso",
            g.lines().count()
        );
        if std::env::var_os("CAM_DIBUJO").is_some() {
            std::eprintln!("{g}");
        }
        assert!(menor > -1e-6 && menor < 1e-6, "la fresa toca la pared justo y no la pasa: {menor}");
        assert!((z_min + 13.0).abs() < 1e-6 && z_mal == 0);
        assert_eq!(queda, 0);
        // Sin la memoria de las hojas lo dice; y en el metal no va (se entra a pique).
        assert!(std::format!("{}", generar(&pr, &b, false).unwrap_err()).contains("memoria"));
        let mut metal = pr.clone();
        metal.material.grupo = GrupoMaterial::Aluminio;
        assert!(generar(&metal, &b, true).is_err());
    }

    /// La ranura por el tensor desde el CAM: dos óvalos en el DXF, uno del ancho de la fresa de 6
    /// (va por la línea de centros, sin compensar) y otro de 20 (se vacía, con la pared en G41), a
    /// 12 de a 5. El lector compensa como el control (D6 = 3 mm) y se mira la fresa en su lugar:
    /// nunca pasa la pared de ningún óvalo y del fondo no queda nada.
    #[test]
    fn la_ranura_por_el_tensor_desde_el_cam() {
        use crate::biblioteca::{DatosCorte, Ficha};
        use crate::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
        use crate::trayectoria::{Interprete, TipoMovimiento};
        // Cada óvalo: abajo de c1 a c2, medio círculo, arriba de c2 a c1, medio círculo.
        let ovalo = |x1: i64, x2: i64, y: i64, r: i64| {
            std::format!(
                "  0\nLWPOLYLINE\n  8\nRANURA\n 70\n1\n 10\n{x1}\n 20\n{}\n 10\n{x2}\n 20\n{}\n 42\n1\n 10\n{x2}\n 20\n{}\n 10\n{x1}\n 20\n{}\n 42\n1\n",
                y - r,
                y - r,
                y + r,
                y + r
            )
        };
        let t = std::format!("  0\nSECTION\n  2\nENTITIES\n{}{}  0\nENDSEC\n  0\nEOF\n", ovalo(20, 80, 20, 3), ovalo(20, 80, 60, 10));
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| {
            if let ItemDxf::Figura(f) = i {
                e.push(f)
            }
        })
        .unwrap();
        let q = Q64::de_entero;
        let mut b = Biblioteca::de_fabrica();
        let fresa = Herramienta::nueva("Fresa plana 6", TipoHerramienta::Fresa, q(6), q(30), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
        b.agregar(Ficha { corte: DatosCorte { avance: q(2000), avance_z: q(600), paso_z: q(5), ..DatosCorte::default() }, ..Ficha::nueva(6, fresa) }).unwrap();
        let mut pr = Proceso::default();
        pr.material.largo = q(100);
        pr.material.ancho = q(80);
        let mut op = Operacion::nueva(TipoOperacion::Ranura, Nombre::nuevo("RANURA"), 6);
        op.profundidad = Profundidad::Fija(q(12));
        op.agujeros.tensor = true;
        let _ = pr.operaciones.agregar(op);
        // El archivo guarda la opción.
        let mut a = String::new();
        pr.escribir(|l| a.push_str(core::str::from_utf8(l).unwrap()));
        assert!(a.contains("ranura.tensor = si\n"), "{a}");
        assert_eq!(Proceso::leer(a.as_bytes()).unwrap(), pr);
        let generar = |pr: &Proceso| {
            let mut e2 = e.clone();
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
            let mut mem = std::vec![0u64; crate::tensor::PALABRAS];
            let mut s = String::new();
            generar_proceso_con(&mut e2, &mut c, &mut [], pr, &b, 3, None, None, Some(&mut mem[..]), |l| s.push_str(core::str::from_utf8(l).unwrap())).map(|r| (s, r))
        };
        let (g, r) = generar(&pr).unwrap();
        assert_eq!(r.contornos, 2);
        // La ancha: una vuelta con D6 por nivel (12 de a 5: 3 niveles); la angosta, sin compensar.
        assert_eq!(g.matches("G41 D6").count(), 3, "{g}");
        // La fresa simulada en una rejilla de 0,25 mm.
        let mut radios = [Q64::CERO; 8];
        radios[6] = q(3);
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        // La distancia al segmento de centros de cada óvalo: adentro si es ≤ su radio.
        let al_medio = |x: f64, y: f64, yc: f64| {
            let xc = x.clamp(20.0, 80.0);
            ((x - xc).powi(2) + (y - yc).powi(2)).sqrt()
        };
        // Lo que le falta al filo para tocar la pared del óvalo más cercano (negativo: se pasa).
        let holgura = |x: f64, y: f64| (3.0 - al_medio(x, y, 20.0)).max(10.0 - al_medio(x, y, 60.0)) - 3.0;
        let (nx, ny) = (400usize, 320usize);
        let mut fondo = std::vec![false; nx * ny];
        let (mut menor, mut z_min) = (f64::MAX, 0f64);
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            let (zi, zf) = (num(m.tramo.inicio().z), num(m.tramo.fin().z));
            z_min = z_min.min(zf);
            if zi.max(zf) >= 0.0 {
                return;
            }
            let pasos = (num(m.longitud) * 8.0).ceil().max(1.0) as i64;
            for k in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(k, pasos));
                let (x, y) = (num(p.x), num(p.y));
                menor = menor.min(holgura(x, y));
                if (num(p.z) + 12.0).abs() < 1e-6 {
                    let (cx, cy) = (x * 4.0, y * 4.0);
                    for j in ((cy - 12.0).floor().max(0.0) as usize)..=((cy + 12.0).ceil() as usize).min(ny - 1) {
                        for i in ((cx - 12.0).floor().max(0.0) as usize)..=((cx + 12.0).ceil() as usize).min(nx - 1) {
                            if (i as f64 - cx).powi(2) + (j as f64 - cy).powi(2) <= 144.0 + 1e-9 {
                                fondo[j * nx + i] = true;
                            }
                        }
                    }
                }
            }
        };
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        // Del fondo: los puntos de adentro de cada óvalo a más de 0,05 mm de su pared.
        let mut queda = 0;
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (i as f64 / 4.0, j as f64 / 4.0);
                let adentro = al_medio(x, y, 20.0) < 3.0 - 0.05 || al_medio(x, y, 60.0) < 10.0 - 0.05;
                queda += usize::from(adentro && !fondo[j * nx + i]);
            }
        }
        std::eprintln!("ranura por el tensor desde el CAM: {} líneas; la fresa queda a {menor:.6} mm de la pared (lo más cerca); fondo {z_min}; quedan {queda} puntos del fondo", g.lines().count());
        if std::env::var_os("CAM_DIBUJO").is_some() {
            std::eprintln!("{g}");
        }
        assert!(menor >= -0.0005 * 2f64.sqrt(), "la fresa pasa la pared: {menor}");
        assert!((z_min + 12.0).abs() < 1e-6, "fondo {z_min}");
        assert_eq!(queda, 0, "queda fondo sin comer");
        // La de siempre sigue igual sin la opción; más angosta que la fresa, lo dice.
        let mut viejo = pr.clone();
        viejo.operacion_mut(0).unwrap().agujeros.tensor = false;
        let (gv, _) = generar(&viejo).unwrap();
        assert!(!gv.contains("G41"), "la de siempre no compensa en el control");
        let mut ancha = b.clone();
        ancha.agregar(Ficha { corte: DatosCorte { avance: q(2000), avance_z: q(600), paso_z: q(5), ..DatosCorte::default() }, ..Ficha::nueva(7, Herramienta::nueva("Fresa plana 8", TipoHerramienta::Fresa, q(8), q(30), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa)) }).unwrap();
        let mut con_8 = pr.clone();
        con_8.operacion_mut(0).unwrap().herramienta = 7;
        let mut e2 = e.clone();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
        let mut mem = std::vec![0u64; crate::tensor::PALABRAS];
        let mal = generar_proceso_con(&mut e2, &mut c, &mut [], &con_8, &ancha, 3, None, None, Some(&mut mem[..]), |_| {}).unwrap_err();
        assert!(std::format!("{mal}").contains("más ancha que la ranura"), "{mal}");
    }

    /// El recorte por el tensor desde el CAM: la misma figura libre del DXF, por fuera y pasante
    /// (18 mm de a 6 con la de 12), con 4 puentes. El lector compensa como el control (D6 = 6 mm) y
    /// se mira la fresa cada 1/8 mm: nunca entra en la pieza y la toca justo; en la última vuelta
    /// sube cuatro veces al alto del puente (2 mm) y baja.
    #[test]
    fn el_recorte_por_el_tensor_desde_el_cam() {
        use crate::biblioteca::{DatosCorte, Ficha};
        use crate::herramienta::{CorteLateral, Entrada, Herramienta, TipoHerramienta, TipoPunta};
        use crate::trayectoria::{Interprete, TipoMovimiento};
        let t = "  0\nSECTION\n  2\nENTITIES\n\
              0\nLWPOLYLINE\n  8\nPIEZA\n 70\n1\n 10\n60\n 20\n10\n 10\n260\n 20\n10\n 10\n260\n 20\n70\n 10\n210\n 20\n110\n 10\n60\n 20\n110\n 42\n1\n\
              0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(t.as_bytes(), |i| {
            if let ItemDxf::Figura(f) = i {
                e.push(f)
            }
        })
        .unwrap();
        let q = Q64::de_entero;
        let mut b = Biblioteca::de_fabrica();
        let fresa = Herramienta::nueva("Fresa plana 12", TipoHerramienta::Fresa, q(12), q(30), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
        b.agregar(Ficha { corte: DatosCorte { avance: q(3000), avance_z: q(1000), paso_z: q(6), ..DatosCorte::default() }, ..Ficha::nueva(6, fresa) }).unwrap();
        let mut pr = Proceso::default();
        pr.material.largo = q(320);
        pr.material.ancho = q(140);
        pr.material.espesor = q(18);
        let mut op = Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("PIEZA"), 6);
        op.profundidad = Profundidad::Fija(q(18));
        op.puentes = 4;
        op.contorno.compensacion = crate::generador::TipoCompensacion::Tensor;
        let _ = pr.operaciones.agregar(op);
        let mut a = String::new();
        pr.escribir(|l| a.push_str(core::str::from_utf8(l).unwrap()));
        assert!(a.contains("contorno.compensacion = tensor\n"), "{a}");
        assert_eq!(Proceso::leer(a.as_bytes()).unwrap(), pr);
        let mut e2 = e.clone();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 32];
        let mut mem = std::vec![0u64; crate::tensor::PALABRAS];
        let mut g = String::new();
        let r = generar_proceso_con(&mut e2, &mut c, &mut [], &pr, &b, 3, None, None, Some(&mut mem[..]), |l| g.push_str(core::str::from_utf8(l).unwrap())).unwrap();
        assert_eq!(r.contornos, 1);
        if std::env::var_os("CAM_DIBUJO").is_some() {
            std::eprintln!("{g}");
        }
        // Tres vueltas enteras (−6, −12, −16: hasta el alto de los puentes) y la última, a −18, con
        // los cuatro puentes: sube a −16 y baja a −18.
        assert_eq!(g.matches("G41 D6").count(), 4, "{g}");
        assert_eq!(g.lines().filter(|l| l.starts_with("G1 Z-16")).count(), 1 + 4, "{g}");
        let mut radios = [Q64::CERO; 8];
        radios[6] = q(6);
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        // La distancia del centro a la pieza (la figura es convexa: afuera, a sus lados y a la
        // media vuelta; adentro, negativa).
        let lados: [((f64, f64), (f64, f64)); 4] = [((60.0, 10.0), (260.0, 10.0)), ((260.0, 10.0), (260.0, 70.0)), ((260.0, 70.0), (210.0, 110.0)), ((210.0, 110.0), (60.0, 110.0))];
        let distancia = |x: f64, y: f64| {
            let mut adentro = f64::MAX;
            let mut d = f64::MAX;
            for ((ax, ay), (bx, by)) in lados {
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = dx * dx + dy * dy;
                adentro = adentro.min(((x - ax) * -dy + (y - ay) * dx) / l2.sqrt());
                let k = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
                d = d.min((x - ax - k * dx).hypot(y - ay - k * dy));
            }
            let al_centro = (x - 60.0).hypot(y - 60.0);
            if x < 60.0 {
                adentro = adentro.min(50.0 - al_centro);
                d = d.min((al_centro - 50.0).abs());
            }
            if adentro > 0.0 { -adentro } else { d }
        };
        let (mut menor, mut z_min) = (f64::MAX, 0f64);
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            z_min = z_min.min(num(m.tramo.fin().z));
            if num(m.tramo.inicio().z).max(num(m.tramo.fin().z)) >= 0.0 {
                return;
            }
            let pasos = (num(m.longitud) * 8.0).ceil().max(1.0) as i64;
            for k in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(k, pasos));
                menor = menor.min(distancia(num(p.x), num(p.y)) - 6.0);
            }
        };
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        std::eprintln!("recorte por el tensor desde el CAM: {} líneas; la fresa queda a {menor:.6} mm de la pieza (lo más cerca); fondo {z_min}", g.lines().count());
        // Lo que puede mover el redondeo del programa (3 decimales) donde un arco se parte en un
        // puente: el punto escrito cae a lo sumo medio milésimo de cada eje fuera del arco.
        let redondeo = 0.0005 * 2f64.sqrt();
        assert!(menor > -redondeo && menor < redondeo, "la fresa toca la pieza justo y no entra: {menor}");
        assert!((z_min + 18.0).abs() < 1e-6, "{z_min}");
        // Por dentro (el agujero): la fresa va adentro de la figura y la toca justo; los puentes
        // sujetan la tapa.
        let mut adentro = pr.clone();
        adentro.operacion_mut(0).unwrap().tipo = TipoOperacion::ContornoInterior;
        let mut g = String::new();
        generar_proceso_con(&mut e.clone(), &mut c, &mut [], &adentro, &b, 3, None, None, Some(&mut mem[..]), |l| g.push_str(core::str::from_utf8(l).unwrap())).unwrap();
        assert_eq!(g.lines().filter(|l| l.starts_with("G1 Z-16")).count(), 1 + 4, "{g}");
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let (mut menor, mut donde) = (f64::MAX, (0.0, 0.0, 0u32));
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido || num(m.tramo.inicio().z).max(num(m.tramo.fin().z)) >= 0.0 {
                return;
            }
            let pasos = (num(m.longitud) * 8.0).ceil().max(1.0) as i64;
            for k in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(k, pasos));
                // Adentro, lo que le falta al filo para la pared (negativo: la pasó).
                let h = -distancia(num(p.x), num(p.y)) - 6.0;
                if h < menor {
                    menor = h;
                    donde = (num(p.x), num(p.y), m.linea);
                }
            }
        };
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        std::eprintln!("recorte por dentro por el tensor desde el CAM: {} líneas; la fresa queda a {menor:.6} mm de la pared (en {donde:?})", g.lines().count());
        if std::env::var_os("CAM_DIBUJO").is_some() {
            std::eprintln!("{g}");
        }
        assert!(menor > -redondeo && menor < redondeo, "por dentro, la fresa toca la pared justo y no la pasa: {menor}");
    }

    #[test]
    fn planeado_del_material() {
        let b = Biblioteca::de_fabrica();
        let num = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
        for (origen, un_sentido) in [(Origen::Esquina, false), (Origen::Centro, true)] {
            let mut pr = Proceso::default();
            pr.material.largo = Q64::de_entero(100);
            pr.material.ancho = Q64::de_entero(37);
            pr.setup.origen = origen;
            let mut op = Operacion::nueva(TipoOperacion::Planeado, Nombre::VACIO, 1);
            op.profundidad = Profundidad::Fija(Q64::de_fraccion(1, 2));
            op.planeado.un_sentido = un_sentido;
            let _ = pr.operaciones.agregar(op);
            let (g, r) = generar_con(&pr, &b, &[], &mut []).unwrap();
            assert!(r.contornos >= 2, "filas: {}", r.contornos);
            // El rectángulo del material, en coordenadas de máquina.
            let (x0, y0) = if origen == Origen::Centro { (-50.0, -18.5) } else { (0.0, 0.0) };
            let mut pts = Vec::new();
            let mut bajadas = Vec::new();
            crate::trayectoria::recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
                let (i, f) = (m.tramo.inicio(), m.tramo.fin());
                if m.tipo != crate::trayectoria::TipoMovimiento::Rapido && f.z < i.z {
                    bajadas.push((num(f.x), num(f.y)));
                }
                if m.tipo != crate::trayectoria::TipoMovimiento::Rapido && f.z == Q64::de_fraccion(-1, 2) && i.z == f.z {
                    let k = (num(m.longitud) / 0.5) as i64 + 1;
                    for j in 0..=k {
                        let q = m.tramo.evaluar(Q64::de_fraccion(j, k));
                        pts.push((num(q.x), num(q.y)));
                    }
                }
            })
            .unwrap();
            // Baja siempre afuera del material.
            assert!(bajadas.iter().all(|&(x, _)| x < x0 - 3.0 || x > x0 + 103.0), "{bajadas:?}");
            // Toda la cara de arriba barrida: cada punto a menos de un radio (3) de una fila.
            let mut sin = 0;
            let mut y = y0 + 0.25;
            while y < y0 + 37.0 {
                let mut x = x0 + 0.25;
                while x < x0 + 100.0 {
                    sin += !pts.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 9.0) as u32;
                    x += 1.0;
                }
                y += 0.5;
            }
            assert_eq!(sin, 0, "puntos sin planear [{origen:?}]");
        }
        // El archivo y el paso de más.
        let mut pr = Proceso::default();
        let mut op = Operacion::nueva(TipoOperacion::Planeado, Nombre::VACIO, 1);
        op.planeado = ParamPlaneado { paso: Q64::de_entero(4), sobrepaso: Q64::de_entero(2), extension: Q64::de_entero(5), un_sentido: true };
        let _ = pr.operaciones.agregar(op);
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("tipo = planeado\n") && t.contains("planeado.extension = 5\n") && t.contains("planeado.un_sentido = si\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
        pr.operacion_mut(0).unwrap().planeado.paso = Q64::de_entero(7);
        assert!(matches!(generar_con(&pr, &b, &[], &mut []), Err(ErrorProceso::Operacion { error: ErrorGenerar::Parametro(m), .. }) if m.contains("diámetro")));
    }

    #[test]
    fn el_agujero_de_precision_broca_chaflan_y_escariador() {
        use crate::biblioteca::{DatosCorte, Ficha};
        use crate::herramienta::{Entrada, TipoPunta};
        // Dos agujeros Ø10 H7 y uno Ø6, en la capa H7.
        let dxf = "  0\nSECTION\n  2\nENTITIES\n\
              0\nCIRCLE\n  8\nH7\n 10\n20\n 20\n20\n 40\n5\n\
              0\nCIRCLE\n  8\nH7\n 10\n60\n 20\n20\n 40\n5\n\
              0\nCIRCLE\n  8\nH7\n 10\n40\n 20\n40\n 40\n3\n\
              0\nENDSEC\n  0\nEOF\n";
        let (mut e, mut pts) = (Vec::new(), Vec::new());
        leer(dxf.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, capa, .. } => pts.push(PuntoCapa { p: q, capa }),
        })
        .unwrap();
        // Las herramientas del agujero: no son de fábrica, las pone el taller.
        let mut b = Biblioteca::de_fabrica();
        let q = Q64::de_entero;
        let broca = Herramienta::nueva("Broca 9,8", TipoHerramienta::Broca, Q64::de_fraccion(98, 10), q(60), TipoPunta::Pasante { angulo: q(118), longitud: Q64::de_fraccion(29, 10) }, CorteLateral::No, Entrada::Directa);
        let avellanador = Herramienta::nueva("Avellanador 90° 16", TipoHerramienta::Avellanador, q(16), q(10), TipoPunta::Pasante { angulo: q(90), longitud: q(8) }, CorteLateral::No, Entrada::Directa);
        let escariador = Herramienta::nueva("Escariador 10 H7", TipoHerramienta::Escariador, q(10), q(40), TipoPunta::Plana, CorteLateral::No, Entrada::Directa);
        assert!(escariador.puede_escariar() && escariador.perfora() && avellanador.perfora());
        for (t, h, rpm) in [(10, broca, 800), (11, avellanador, 600), (12, escariador, 200)] {
            b.agregar(Ficha { corte: DatosCorte { avance_z: q(60), rpm, ..DatosCorte::default() }, ..Ficha::nueva(t, h) }).unwrap();
        }
        let op = |t: u32, prof: i64| {
            let mut o = Operacion::nueva(TipoOperacion::Perforado, Nombre::nuevo("H7"), t);
            o.profundidad = Profundidad::Fija(q(prof));
            o
        };
        let mut pr = Proceso::default();
        pr.ciclos_fijos = true;
        pr.operaciones.agregar(op(10, 15)).unwrap();
        let mut chaflan = op(11, 1);
        chaflan.perforado.chaflan = Q64::de_fraccion(1, 2);
        pr.operaciones.agregar(chaflan).unwrap();
        pr.operaciones.agregar(op(12, 12)).unwrap();
        let (g, r) = generar_con(&pr, &b, &e, &mut pts).unwrap();
        // La broca de 9,8 no avisa: después el escariador deja el Ø10. Sí avisa el Ø6, que el
        // escariador de 10 no termina bien (no es su medida).
        assert_eq!((r.broca_grande, r.diametro_distinto), (1, 1), "{r:?}\n{g}");
        // El avellanador: sin picoteo (G81) y cada medida a su hondura, 45°: Ø10 → 5 + 0,5;
        // Ø6 → 3 + 0,5.
        let desde = g.find("(T11").unwrap();
        let hasta = g.find("(T12").unwrap();
        let av = &g[desde..hasta];
        assert!(av.contains("G81 Z-5.5 ") && av.contains("G81 Z-3.5 ") && !av.contains("G83"), "{av}");
        assert_eq!(r.chaflanes, 2);
        // El escariador: G85 (entra y sale al avance), aunque el ciclo de la operación sea el de
        // fábrica (el picoteo).
        let esc = &g[hasta..];
        assert!(esc.contains("G85 Z-12 ") && !esc.contains("G83"), "{esc}");
        // La broca, con su picoteo de siempre.
        assert!(g[..desde].contains("G83 "), "{}", &g[..desde]);
        // Sin el escariador, la broca de 9,8 en el Ø10 avisa (el agujero sale del tamaño de la broca).
        let mut solo = pr;
        solo.quitar_operacion(2);
        let (_, r) = generar_con(&solo, &b, &e, &mut pts).unwrap();
        assert_eq!((r.broca_grande, r.diametro_distinto), (0, 3), "{r:?}");
        // Una broca de 10 antes del escariador de 10: no le deja nada que cortar.
        let mut grande = pr;
        grande.operacion_mut(0).unwrap().herramienta = 10;
        let mut b10 = b.clone();
        let mut f = *b10.buscar(10).unwrap();
        f.herramienta.diametro = q(10);
        b10.reemplazar(10, f).unwrap();
        let (_, r) = generar_con(&grande, &b10, &e, &mut pts).unwrap();
        assert_eq!(r.broca_grande, 3, "los dos Ø10 y el Ø6: {r:?}");
        // El chaflán va con el avellanador, y el avellanador tiene que ser más ancho que la boca.
        let mut mal = pr;
        mal.operacion_mut(0).unwrap().perforado.chaflan = Q64::UNO;
        assert!(matches!(generar_con(&mal, &b, &e, &mut pts), Err(ErrorProceso::Operacion { error: ErrorGenerar::Parametro(m), .. }) if m.contains("avellanador")));
        let mut ancho = pr;
        ancho.operacion_mut(1).unwrap().perforado.chaflan = q(4);
        assert!(matches!(generar_con(&ancho, &b, &e, &mut pts), Err(ErrorProceso::Operacion { error: ErrorGenerar::Parametro(m), .. }) if m.contains("chico")));
        // El archivo guarda el chaflán de la boca.
        let mut s = Vec::new();
        pr.escribir(|l| s.extend_from_slice(l));
        assert!(String::from_utf8(s.clone()).unwrap().contains("chaflan_boca = 0.5\n"));
        assert_eq!(Proceso::leer(&s).unwrap(), pr);
        // El ciclo según la herramienta: lo elegido que no es de taladrar queda.
        assert_eq!(ciclo_para(CicloPerforado::Espera, TipoHerramienta::Escariador), CicloPerforado::Espera);
        assert_eq!(ciclo_para(CicloPerforado::Picoteo, TipoHerramienta::Mandrinador), CicloPerforado::MandrinadoParada);
        assert_eq!(ciclo_para(CicloPerforado::Picoteo, TipoHerramienta::Macho), CicloPerforado::Roscado);
        assert_eq!(ciclo_para(CicloPerforado::Picoteo, TipoHerramienta::Broca), CicloPerforado::Picoteo);
    }

    #[test]
    fn agujeros_ranuras_y_grabado_por_ancho() {
        use crate::agujeros::ParamAgujeros;
        let b = Biblioteca::de_fabrica();
        let chica = b.iter().find(|f| f.herramienta.diametro == Q64::de_entero(3)).unwrap().numero_t;
        // Dos agujeros Ø16 (capa AG) y un óvalo de ranura (capa RAN): centros (10,40) y (40,40), radio 5.
        let dxf = "  0\nSECTION\n  2\nENTITIES\n\
              0\nCIRCLE\n  8\nAG\n 10\n20\n 20\n15\n 40\n8\n\
              0\nCIRCLE\n  8\nAG\n 10\n60\n 20\n15\n 40\n8\n\
              0\nLWPOLYLINE\n  8\nRAN\n 90\n4\n 70\n1\n 10\n10\n 20\n35\n 42\n0\n 10\n40\n 20\n35\n 42\n1\n 10\n40\n 20\n45\n 42\n0\n 10\n10\n 20\n45\n 42\n1\n\
              0\nENDSEC\n  0\nEOF\n";
        let (mut e, mut pts) = (Vec::new(), Vec::new());
        leer(dxf.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, capa, .. } => pts.push(PuntoCapa { p: q, capa }),
        })
        .unwrap();
        let con = |tipo: TipoOperacion, capa: &str, t: u32, ag: ParamAgujeros| {
            let mut pr = Proceso::default();
            let mut op = Operacion::nueva(tipo, Nombre::nuevo(capa), t);
            op.profundidad = Profundidad::Fija(Q64::de_entero(5));
            op.agujeros = ag;
            let _ = pr.operaciones.agregar(op);
            pr
        };
        let base = ParamAgujeros::DE_FABRICA;
        for tipo in [TipoOperacion::FresadoCircular, TipoOperacion::MandrinadoHelicoidal] {
            let (g, r) = generar_con(&con(tipo, "AG", chica, base), &b, &e, &mut pts).unwrap();
            assert_eq!(r.agujeros, 2, "{tipo:?}");
            assert!(g.contains("G3 "), "{tipo:?}: {g}");
            resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        }
        // Rosca M16 × 2 en los dos agujeros (el círculo dibujado es el diámetro mayor).
        let (g, r) = generar_con(&con(TipoOperacion::FresadoRosca, "AG", chica, ParamAgujeros { paso_helice: Q64::de_entero(2), ..base }), &b, &e, &mut pts).unwrap();
        assert_eq!(r.agujeros, 2);
        assert!(g.contains(" Z-3 ") || g.contains("Z-3 I"), "sube de a 2 desde −5: {g}");
        // Ranura: una.
        let (g, r) = generar_con(&con(TipoOperacion::Ranura, "RAN", chica, base), &b, &e, &mut pts).unwrap();
        assert_eq!(r.contornos, 1);
        resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        // Un círculo no es una ranura.
        let err = generar_con(&con(TipoOperacion::Ranura, "AG", chica, base), &b, &e, &mut pts).unwrap_err();
        assert!(std::format!("{err}").contains("no es una ranura"), "{err}");
        // Un punto suelto sin diámetro: error claro; con diámetro, anda.
        let mut p2 = pts.clone();
        p2.push(PuntoCapa { p: Punto2::de_enteros(90, 90), capa: Nombre::nuevo("AG") });
        let err = generar_con(&con(TipoOperacion::FresadoCircular, "AG", chica, base), &b, &e, &mut p2).unwrap_err();
        assert!(std::format!("{err}").contains("diámetro del agujero"), "{err}");
        let (_, r) = generar_con(&con(TipoOperacion::FresadoCircular, "AG", chica, ParamAgujeros { diametro: Q64::de_entero(10), ..base }), &b, &e, &mut p2).unwrap();
        assert_eq!(r.agujeros, 3);
        // Grabado por ancho con la V de 90°: ancho 1 → 0,5 de hondo.
        let v = b.iter().find(|f| f.herramienta.tipo == TipoHerramienta::Grabador).unwrap().numero_t;
        let mut pr = con(TipoOperacion::Grabado, "RAN", v, base);
        pr.operacion_mut(0).unwrap().grabado_ancho = Q64::UNO;
        let (g, _) = generar_con(&pr, &b, &e, &mut pts).unwrap();
        assert!(g.contains("Z-0.5") && !g.contains("Z-5"), "{g}");
        pr.operacion_mut(0).unwrap().herramienta = 1;
        assert!(std::format!("{}", generar_con(&pr, &b, &e, &mut pts).unwrap_err()).contains("punta cónica"));
        // El archivo.
        let mut pr = con(TipoOperacion::FresadoRosca, "AG", chica, ParamAgujeros { diametro: Q64::de_entero(12), paso_radial: Q64::UNO, paso_helice: Q64::de_fraccion(7, 4), pasadas_rosca: 3, rosca_exterior: true, rosca_izquierda: true, tensor: false });
        pr.operacion_mut(0).unwrap().grabado_ancho = Q64::de_fraccion(1, 2);
        let mut t = String::new();
        pr.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert!(t.contains("tipo = rosca\n") && t.contains("agujeros.pasadas_rosca = 3\n") && t.contains("agujeros.rosca_izquierda = si\n"), "{t}");
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap(), pr);
    }

    #[test]
    fn genera_el_programa_completo() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let pr = Proceso::proponer(&e, &p, &b);
        let (g, r) = generar(&pr, &b).unwrap();
        assert_eq!((r.operaciones, r.agujeros, r.contornos, r.cambios_herramienta), (3, 2, 2, 3), "{g}");
        assert_eq!(r.diametro_distinto, 1, "el círculo Ø8 con la broca de 5");
        // Orden y cambios de herramienta.
        let t4 = g.find("T4 M6").unwrap();
        let t5 = g.find("T5 M6").unwrap();
        let t1 = g.find("T1 M6").unwrap();
        assert!(t4 < t5 && t5 < t1, "{g}");
        assert!(g.contains("(MATERIAL MDF 110 x 70 x 18)"));
        assert!(g.contains("(Perforado · AGUJEROS)"));
        // Perfora el centro del círculo y el punto, pasante: 18 + 0,5 + 1,5 de punta.
        assert!(g.contains("G0 X20 Y30") && g.contains("G0 X80 Y30"), "{g}");
        assert!(g.contains("Z-20\n") && g.contains("Z-18.5"), "la broca y el contorno:\n{g}");
        // Grabado a 1 mm, sobre la línea; el contorno exterior con fresa de 6.
        assert!(g.contains("G1 Z-1 F100"), "{g}");
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        assert_eq!(res.caja_corte.max.x, Q64::de_entero(103));
        assert_eq!(res.caja_corte.min.z, Q64::de_entero(-20));
    }

    #[test]
    fn el_centro_de_mecanizado_cambia_desde_el_almacen() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let pr = Proceso::proponer(&e, &p, &b);
        let (sin, _) = generar(&pr, &b).unwrap();
        // Con almacén: el cambio, la siguiente preparada y el largo de la que entró. Sin G53: el
        // M6 del control lleva la herramienta a donde se cambia.
        let mut centro = pr;
        centro.almacen = 24;
        let (g, r) = generar(&centro, &b).unwrap();
        assert_eq!(r.cambios_herramienta, 3);
        assert!(g.contains("(T4 Broca 5)\nT4 M6\nT5\nG43 H4\nM3 S"), "{g}");
        assert!(!g.contains("G53"), "{g}");
        assert!(g.contains("T5 M6\nT1\nG43 H5\n"), "{g}");
        // La última no prepara ninguna.
        let t1 = g.find("T1 M6\n").unwrap();
        assert!(g[t1..].starts_with("T1 M6\nG43 H1\nM3 S"), "{}", &g[t1..]);
        // Al terminar: sin largo.
        assert!(g.contains("\nG49\nM5\nM30\n"), "{g}");
        // Lo que corta es lo mismo que sin almacén.
        let quitar = |t: &str| -> String { t.lines().filter(|l| !(l.starts_with("G43") || *l == "G49" || (l.starts_with('T') && !l.contains("M6")))).map(|l| std::format!("{l}\n")).collect() };
        assert_eq!(quitar(&g), quitar(&sin));
        let res = resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap();
        assert_eq!(res.caja_corte.min.z, Q64::de_entero(-20));
        // Un T que no entra en el almacén: no se genera y dice cuál.
        centro.almacen = 4;
        let err = generar(&centro, &b).unwrap_err();
        assert!(matches!(err, ErrorProceso::FueraDelAlmacen { t: 5, almacen: 4, .. }), "{err:?}");
        assert!(std::format!("{err}").contains("la T5 no entra en el almacén de la máquina, que tiene 4 lugares"), "{err}");
        // El almacén no va al archivo: lo da la máquina.
        let mut t = String::new();
        centro.escribir(|l| t.push_str(core::str::from_utf8(l).unwrap()));
        assert_eq!(Proceso::leer(t.as_bytes()).unwrap().almacen, 0);
    }

    #[test]
    fn origen_en_el_centro_y_herramienta_repetida() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.setup.origen = Origen::Centro;
        // Todo con la T1: un solo cambio de herramienta.
        for o in pr.operaciones.iter_mut() {
            o.herramienta = 1;
        }
        let (g, r) = generar(&pr, &b).unwrap();
        assert_eq!(r.cambios_herramienta, 1);
        // Material 110×70: el centro (55,35) es el cero → el punto (80,30) va a (25,−5).
        assert!(g.contains("G0 X25 Y-5"), "{g}");
        // El dibujo vuelve a sus coordenadas: generar otra vez da lo mismo.
        assert_eq!(generar(&pr, &b).unwrap().0, g);
    }

    #[test]
    fn errores_y_operaciones_inactivas() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.operaciones.iter_mut().next().unwrap().herramienta = 99;
        assert_eq!(generar(&pr, &b).unwrap_err(), ErrorProceso::HerramientaInexistente { operacion: 0, t: 99 });
        pr.operaciones.iter_mut().next().unwrap().activa = false;
        let (g, r) = generar(&pr, &b).unwrap();
        assert_eq!(r.operaciones, 2);
        assert!(!g.contains("T4 M6"));
        for o in pr.operaciones.iter_mut() {
            o.activa = false;
        }
        assert_eq!(generar(&pr, &b).unwrap_err(), ErrorProceso::SinOperaciones);
        pr.material.espesor = Q64::CERO;
        assert_eq!(generar(&pr, &b).unwrap_err(), ErrorProceso::Material);
    }

    #[test]
    fn archivo_ida_y_vuelta_y_errores() {
        let (e, p) = dibujo();
        let mut pr = Proceso::proponer(&e, &p, &Biblioteca::de_fabrica());
        pr.material.nombre = Nombre::nuevo("Aluminio 6061");
        pr.setup.origen = Origen::Centro;
        pr.operaciones.iter_mut().nth(1).unwrap().activa = false;
        let mut s = String::new();
        pr.escribir(|l| s.push_str(core::str::from_utf8(l).unwrap()));
        assert!(s.contains("[operacion]\nnombre = Grabado · GRABADO\ntipo = grabado\ncapa = GRABADO\nherramienta = 5\nprofundidad = 1\n"), "{s}");
        assert_eq!(Proceso::leer(s.as_bytes()).unwrap(), pr);
        let e = Proceso::leer(b"material.largo = 10\nnombre = x\n").unwrap_err();
        assert_eq!(e, ErrorArchivoProceso { linea: 2, tipo: TipoErrorArchivoProceso::FueraDeOperacion });
        let e = Proceso::leer(b"[operacion]\ntipo = fresado\n").unwrap_err();
        assert_eq!(e.tipo, TipoErrorArchivoProceso::ValorInvalido);
    }

    #[test]
    fn la_broca_pasante_sale_con_todo_su_diametro() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        let solo = *pr.operacion(0).unwrap();
        pr.operaciones = ListaFija::de(&[solo]);
        let broca = b.buscar(solo.herramienta).unwrap().herramienta;
        let (g, _) = generar(&pr, &b).unwrap();
        let fondo = -resumir(g.as_bytes(), ConfiguracionSimulacion::default(), Punto3::ORIGEN, Q64::CERO).unwrap().caja_corte.min.z;
        // Donde termina el material, la broca ya corta con el diámetro entero.
        assert_eq!(broca.radio_corte_a(fondo - pr.material.espesor), Some(broca.radio()), "baja a {fondo:?}");
        // A profundidad fija se respeta lo pedido.
        pr.operacion_mut(0).unwrap().profundidad = Profundidad::Fija(Q64::de_entero(4));
        assert!(generar(&pr, &b).unwrap().0.contains("G1 Z-4"));
    }

    #[test]
    fn una_broca_no_fresa() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let mut pr = Proceso::proponer(&e, &p, &b);
        pr.operaciones.iter_mut().nth(2).unwrap().herramienta = 4;
        assert_eq!(generar(&pr, &b).unwrap_err(), ErrorProceso::NoCortaDeCostado { operacion: 2, t: 4 });
    }

    #[test]
    fn mover_y_quitar_operaciones() {
        let (e, p) = dibujo();
        let mut pr = Proceso::proponer(&e, &p, &Biblioteca::de_fabrica());
        assert_eq!(pr.mover_operacion(2, -1), Some(1));
        assert_eq!(pr.operacion(1).unwrap().tipo, TipoOperacion::ContornoExterior);
        assert_eq!(pr.mover_operacion(0, -1), None);
        pr.quitar_operacion(0);
        assert_eq!(pr.operaciones.len(), 2);
    }

    #[test]
    fn enlace_y_refrigerante_por_operacion() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let base = Proceso::proponer(&e, &p, &b);
        let (sin, _) = generar(&base, &b).unwrap();
        let mut pr = base;
        // El contorno (la última): retiro 10, plano de avance 2, despeje 50, tope −1, refrigerante.
        let ultima = pr.operaciones.len() - 1;
        let o = pr.operacion_mut(ultima).unwrap();
        o.enlace = EnlaceOp { despeje: Some(Q64::de_entero(50)), retiro: Some(Q64::de_entero(10)), plano_avance: Some(Q64::de_entero(2)), tope: -Q64::UNO };
        o.refrigerante = Refrigerante::Inundacion;
        let (g, _) = generar(&pr, &b).unwrap();
        let desde = g.find("T1 M6").unwrap();
        let contorno = &g[desde..];
        assert!(contorno.contains("M8\nG0 Z50\n"), "refrigerante y despeje al empezar:\n{contorno}");
        assert!(contorno.contains("G0 Z10\n") && !contorno.contains("G0 Z5\n"), "retiro 10, no el Z seguro:\n{contorno}");
        assert!(contorno.contains("G0 Z2\nG1 Z"), "en rápido hasta el plano de avance:\n{contorno}");
        assert!(contorno.contains("Z-19.5"), "desde el tope −1: 18 + 0,5 más abajo:\n{contorno}");
        assert!(contorno.trim_end().ends_with("G0 Z50\nM9\nM5\nM30\n%"), "despeje y M9 al terminar:\n{contorno}");
        // Lo de antes de esa operación no cambió.
        assert_eq!(&g[..desde], &sin[..sin.find("T1 M6").unwrap()]);
        // Inválidos: plano de avance arriba del retiro; despeje abajo del retiro.
        let o = pr.operacion_mut(ultima).unwrap();
        o.enlace.plano_avance = Some(Q64::de_entero(20));
        assert!(generar(&pr, &b).is_err());
        let o = pr.operacion_mut(ultima).unwrap();
        o.enlace.plano_avance = None;
        o.enlace.despeje = Some(Q64::de_entero(3));
        assert!(generar(&pr, &b).is_err());
        // El archivo los guarda; sin enlace ni refrigerante no escribe nada nuevo.
        let o = pr.operacion_mut(ultima).unwrap();
        o.enlace.despeje = Some(Q64::de_entero(50));
        let mut s = Vec::new();
        pr.escribir(|l| s.extend_from_slice(l));
        let texto = String::from_utf8(s.clone()).unwrap();
        assert!(texto.contains("despeje = 50\nretiro = 10\ntope = -1\nrefrigerante = inundacion\n"), "{texto}");
        assert_eq!(Proceso::leer(&s).unwrap(), pr);
        let mut v = Vec::new();
        base.escribir(|l| v.extend_from_slice(l));
        let viejo = String::from_utf8(v).unwrap();
        assert!(!viejo.contains("retiro") && !viejo.contains("refrigerante"), "{viejo}");
    }

    #[test]
    fn el_material_manda_en_el_corte_y_el_refrigerante() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let madera = Proceso::proponer(&e, &p, &b);
        let (g_madera, r) = generar(&madera, &b).unwrap();
        // La madera: los datos de siempre y seco (sin M7 ni M8), y nada que avisar.
        assert!(g_madera.contains("S12000") && !g_madera.contains("M8") && !g_madera.contains("M7"), "{g_madera}");
        assert_eq!((r.sin_datos_material, r.n_sin_datos_material), (None, 0));
        // El acero: la fresa de 6 a 5305 rpm, con inundación.
        let mut acero = madera;
        acero.material.grupo = GrupoMaterial::Acero;
        let (g, r) = generar(&acero, &b).unwrap();
        let desde = g.find("T1 M6").unwrap();
        assert!(g[desde..].contains("M3 S5305") && g[desde..].contains("M8\n"), "{}", &g[desde..]);
        assert!(!g.contains("S12000"), "{g}");
        assert_eq!(r.sin_datos_material, None, "las de fábrica de este dibujo tienen datos de acero");
        // El aluminio: niebla.
        acero.material.grupo = GrupoMaterial::Aluminio;
        assert!(generar(&acero, &b).unwrap().0.contains("M7\n"));
        // Una operación que pide su refrigerante a mano gana sobre el del material.
        acero.material.grupo = GrupoMaterial::Acero;
        let ultima = acero.operaciones.len() - 1;
        acero.operacion_mut(ultima).unwrap().refrigerante = Refrigerante::Ninguno;
        let (g, _) = generar(&acero, &b).unwrap();
        assert!(!g[g.find("T1 M6").unwrap()..].contains("M8"), "{g}");
        // Sin datos de acero en la herramienta: va con los de siempre y lo dice.
        let mut sin = b.clone();
        for t in 1..=5 {
            sin.quitar_corte(t, GrupoMaterial::Acero);
        }
        let (g, r) = generar(&acero, &sin).unwrap();
        assert!(g.contains("S12000"), "{g}");
        assert!(r.sin_datos_material.is_some() && r.n_sin_datos_material >= 1, "{r:?}");
        // El archivo guarda el grupo (y la madera no escribe nada nuevo) y el «ninguno» a mano.
        let mut s = Vec::new();
        acero.escribir(|l| s.extend_from_slice(l));
        let texto = String::from_utf8(s.clone()).unwrap();
        assert!(texto.contains("material.grupo = acero\n") && texto.contains("refrigerante = ninguno\n"), "{texto}");
        assert_eq!(Proceso::leer(&s).unwrap(), acero);
        let mut v = Vec::new();
        madera.escribir(|l| v.extend_from_slice(l));
        assert!(!String::from_utf8(v).unwrap().contains("grupo"));
        assert!(Proceso::leer(b"material.grupo = vidrio\n").is_err());
    }

    #[test]
    fn en_el_metal_se_entra_en_rampa_y_la_cajera_va_por_vueltas() {
        use crate::generador::EstrategiaCajera;
        use crate::herramienta::Entrada;
        // Una cajera de 3 y un contorno de 3 en el rectángulo de 100 × 60, con la fresa de 6.
        let mut base = Proceso::default();
        let mut cajera = Operacion::nueva(TipoOperacion::Vaciado, Nombre::nuevo("CORTE"), 1);
        cajera.profundidad = Profundidad::Fija(Q64::de_entero(3));
        let mut contorno = Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("CORTE"), 1);
        contorno.profundidad = Profundidad::Fija(Q64::de_entero(3));
        base.operaciones.agregar(cajera).unwrap();
        base.operaciones.agregar(contorno).unwrap();
        assert_eq!(base.operacion(0).unwrap().cajera.opciones.estrategia, EstrategiaCajera::DelMaterial, "la de fábrica es según el material");
        let b = Biblioteca::de_fabrica();
        let con = |grupo: GrupoMaterial, estrategia: EstrategiaCajera, b: &Biblioteca| {
            let mut p = base;
            p.material.grupo = grupo;
            p.operacion_mut(0).unwrap().cajera.opciones.estrategia = estrategia;
            generar(&p, b).unwrap()
        };
        // La madera: según el material es zigzag, y nada que contar.
        let (madera, r) = con(GrupoMaterial::Madera, EstrategiaCajera::DelMaterial, &b);
        assert_eq!(madera, con(GrupoMaterial::Madera, EstrategiaCajera::Zigzag, &b).0);
        assert_eq!((r.cajeras_por_vueltas, r.rampas_en_metal), (0, 0));
        // El acero: según el material son las vueltas de la figura (el dinámico).
        let (acero, r) = con(GrupoMaterial::Acero, EstrategiaCajera::DelMaterial, &b);
        assert_eq!(acero, con(GrupoMaterial::Acero, EstrategiaCajera::Dinamico, &b).0);
        assert_ne!(acero, con(GrupoMaterial::Acero, EstrategiaCajera::Zigzag, &b).0);
        assert_eq!(r.cajeras_por_vueltas, 1);
        // Elegida a mano, la estrategia manda también en el acero.
        assert_eq!(con(GrupoMaterial::Acero, EstrategiaCajera::Zigzag, &b).1.cajeras_por_vueltas, 0);
        // Una fresa que dice «entrada directa»: en la madera baja a pique; en el acero va en
        // rampa igual (el mismo programa que con la fresa de rampa) y se cuenta.
        let mut directa = b.clone();
        let mut f = *directa.buscar(1).unwrap();
        assert_ne!(f.herramienta.entrada, Entrada::Directa, "la de fábrica entra en rampa");
        f.herramienta.entrada = Entrada::Directa;
        directa.reemplazar(1, f).unwrap();
        let (a_pique, r) = con(GrupoMaterial::Madera, EstrategiaCajera::Zigzag, &directa);
        assert_ne!(a_pique, madera, "en la madera la entrada directa cambia el programa");
        assert_eq!(r.rampas_en_metal, 0);
        let (acero_directa, r) = con(GrupoMaterial::Acero, EstrategiaCajera::DelMaterial, &directa);
        assert_eq!(acero_directa, acero, "en el acero, en rampa igual");
        assert_eq!(r.rampas_en_metal, 2, "la cajera y el contorno");
        // Ninguna bajada derecha a material nuevo en el acero: un G1 que solo baja llega a lo sumo
        // al piso de lo ya cortado (el nivel de antes); más abajo, se baja moviéndose (rampa).
        let mut cortado = 0.0f64;
        for l in acero.lines() {
            let palabra = |c: char| l.split_whitespace().find(|w| w.starts_with(c)).map(|w| &w[1..]);
            let (x, y, z) = (palabra('X'), palabra('Y'), palabra('Z').and_then(|z: &str| z.parse::<f64>().ok()));
            if let (true, Some(z)) = (l.starts_with("G1"), z) {
                if x.is_none() && y.is_none() {
                    assert!(z >= cortado - 1e-9, "baja a pique en el acero: {l}\n{acero}");
                } else {
                    cortado = cortado.min(z);
                }
            }
        }
        // El archivo: la de fábrica no se escribe; una elegida, sí; y se lee «material».
        let mut s = Vec::new();
        base.escribir(|l| s.extend_from_slice(l));
        assert!(!String::from_utf8(s).unwrap().contains("cajera.estrategia"));
        let leido = Proceso::leer(b"[operacion]\ntipo = vaciado\ncajera.estrategia = material\n").unwrap();
        assert_eq!(leido.operacion(0).unwrap().cajera.opciones.estrategia, EstrategiaCajera::DelMaterial);
    }

    #[test]
    fn los_retiros_pasan_por_arriba_de_las_bridas() {
        let (e, p) = dibujo();
        let b = Biblioteca::de_fabrica();
        let sin = Proceso::proponer(&e, &p, &b);
        let (g_sin, r) = generar(&sin, &b).unwrap();
        assert_eq!(r.retiro_subido, None);
        assert!(!g_sin.contains("Z17"), "{g_sin}");
        // Con bridas de 15 de alto: nada de retiro abajo de 17 (15 + el margen de 2).
        let mut con = sin;
        con.setup.sujecion = Sujecion::BRIDAS;
        let (g, r) = generar(&con, &b).unwrap();
        assert_eq!(r.retiro_subido, Some(Q64::de_entero(17)), "{g}");
        assert!(g.contains("G0 Z17"), "{g}");
        assert!(!g.lines().any(|l| l.starts_with("G0 Z5")), "ningún retiro al Z seguro de 5:\n{g}");
        // La morsa queda abajo de la cara: el Z seguro de siempre ya pasa, y el programa es el mismo.
        con.setup.sujecion = Sujecion::MORSA;
        let (g, r) = generar(&con, &b).unwrap();
        assert_eq!((r.retiro_subido, g == g_sin), (None, true));
        // Una sujeción que no agarra no genera.
        con.setup.sujecion = Sujecion { cantidad: 3, ..Sujecion::BRIDAS };
        assert!(matches!(generar(&con, &b), Err(ErrorProceso::Sujecion(crate::sujecion::ErrorSujecion::Cantidad))));
        // El archivo: la sujeción con sus medidas, y sin ella no se escribe nada.
        con.setup.sujecion = Sujecion { cantidad: 4, alto: Q64::de_fraccion(25, 2), ..Sujecion::BRIDAS };
        let mut s = Vec::new();
        con.escribir(|l| s.extend_from_slice(l));
        let texto = String::from_utf8(s.clone()).unwrap();
        assert!(texto.contains("setup.sujecion = bridas\nsetup.sujecion.alto = 12.5\nsetup.sujecion.largo = 60\nsetup.sujecion.ancho = 20\nsetup.sujecion.entra = 15\nsetup.sujecion.cantidad = 4\n"), "{texto}");
        assert_eq!(Proceso::leer(&s).unwrap(), con);
        con.setup.sujecion = Sujecion::MORSA;
        let mut s = Vec::new();
        con.escribir(|l| s.extend_from_slice(l));
        let texto = String::from_utf8(s.clone()).unwrap();
        assert!(texto.contains("setup.sujecion = morsa\n") && !texto.contains("entra") && !texto.contains("cantidad"), "{texto}");
        assert_eq!(Proceso::leer(&s).unwrap(), con);
        let mut v = Vec::new();
        sin.escribir(|l| v.extend_from_slice(l));
        assert!(!String::from_utf8(v).unwrap().contains("sujecion"));
        assert!(Proceso::leer(b"setup.sujecion = clavos\n").is_err());
        // Las piezas siguen al cero de pieza: con el origen en el centro, la brida izquierda
        // arranca 45 afuera del borde (−ancho/2 − 45).
        con.setup.sujecion = Sujecion::BRIDAS;
        con.setup.origen = Origen::Centro;
        let izq = *con.piezas_sujecion().iter().next().unwrap();
        assert_eq!(izq.min.x, -con.material.largo * Q64::MEDIO - Q64::de_entero(45));
    }

    #[test]
    fn cara_de_mecanizado_en_el_archivo_y_2d_dada_vuelta() {
        let mut pr = Proceso::default();
        pr.setup.cara = CaraMecanizado::Abajo;
        let mut s = Vec::new();
        pr.escribir(|l| s.extend_from_slice(l));
        assert!(String::from_utf8(s.clone()).unwrap().contains("setup.cara = abajo\n"));
        assert_eq!(Proceso::leer(&s).unwrap().setup.cara, CaraMecanizado::Abajo);
        // Una operación 2,5D con la pieza dada vuelta se genera igual: el dibujo ya viene en
        // los ejes de esa cara (cada cara es un recorrido de su croquis).
        pr.material.largo = Q64::de_entero(10);
        pr.material.ancho = Q64::de_entero(10);
        pr.material.espesor = Q64::de_entero(5);
        let b = Biblioteca::de_fabrica();
        let _ = pr.operaciones.agregar(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::VACIO, b.en(0).unwrap().numero_t));
        let r = generar_proceso(&mut [], &mut [], &mut [], &pr, &b, 3, |_| {});
        assert!(r.is_ok(), "{r:?}");
    }
}
