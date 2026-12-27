//! Biblioteca de herramientas: las herramientas del taller con sus datos de
//! corte, la herramienta activa, y su archivo de texto (`herramientas.conf`).
//!
//! Formato (se lee y se escribe; `#` comenta):
//!
//! ```text
//! activa = 1
//!
//! [T1]
//! nombre = Fresa plana 6
//! tipo = fresa
//! diametro = 6
//! largo_corte = 20
//! punta = plana            # plana | esferica | conica
//! corte_lateral = si
//! entrada = helicoidal     # directa | rampa | helicoidal
//! avance = 800
//! avance_z = 200
//! rpm = 12000
//! paso_z = 1
//! filos = 2
//! vc = 226                 # opcional, m/min: las rpm salen de acá
//! fz = 0,033               # opcional, mm por filo: el avance sale de acá
//! comentario = de metal duro
//! material = metal_duro    # opcional: metal_duro | hss | cobalto | diamante | ceramica
//! porta.diametro = 25      # opcional, el portaherramientas: los tres juntos
//! porta.largo = 40
//! porta.voladizo = 30      # lo que la herramienta sale del porta
//! largo_total = 60         # opcional, el cuerpo: de la punta al final del vástago…
//! vastago = 6              # …y el Ø del vástago (los dos juntos)
//! helice = arriba 30       # opcional: arriba | abajo | compresion | recta, y su ángulo
//! recubrimiento = tialn    # opcional: ninguno | tin | ticn | tialn | altin | dlc | diamante
//! plaquitas = 4 redonda 45 # opcional: cuántas, redonda | cuadrada | triangular | rombica, ataque
//! brida = 40               # opcional, la sierra: Ø de la brida que aprieta el disco
//! plaquita_torno = 55 93   # opcional, las de torno: ángulo de la plaquita y de posición
//! corte.acero = 100 0,025 1,5   # opcional, por material: vc, fz y paso (- = el de siempre)
//! ```
//!
//! Los datos de siempre (avance, rpm, paso, vc, fz) son los de la madera. Para los otros
//! materiales de la pieza ([`crate::material::GrupoMaterial`]) cada herramienta puede llevar
//! una línea `corte.<grupo>` con su vc, su fz y su paso; viven en la tabla de cortes de la
//! biblioteca ([`CorteMaterial`]) y [`Biblioteca::buscar_para`] da la ficha con ellos.
//!
//! Las herramientas especiales (moldureras, cola de milano, de perfil) llevan su perfil
//! escrito, tramo por tramo desde la punta (ver [`crate::perfil`]); el diámetro y el largo de
//! corte salen de él:
//!
//! ```text
//! perfil.punta = 6,35                     # el radio en la punta
//! tramo = rodamiento 5 6,35               # parte, largo en el eje, radio al final
//! tramo = cuerpo 0 16                     # largo 0: un escalón
//! tramo = filo 6 10 arco 6 concavo        # un arco: su radio, convexo | concavo
//! tramo = vastago 32 4
//! ```
//!
//! Con `vc` las rpm se calculan (rpm = vc · 1000 / (π · Ø)); con `fz`, el avance (avance =
//! fz · filos · rpm). Sin ellos, rpm y avance son los escritos. No hay topes ni avisos: son
//! datos del taller y los usa quien maquina. El portaherramientas sirve para ver choques en el
//! simulador; el material de la herramienta y el [`Filtro`], para buscarla en la lista.
//!
//! Registros fijos, Q64.64, sin alloc. Los decimales aceptan coma o punto.

use crate::material::{GrupoMaterial, GRUPOS};
use crate::herramienta::{CorteLateral, Entrada, ErrorHerramienta, Herramienta, PlaquitaTorno, TipoHerramienta, TipoPunta};
use crate::perfil::{
    Cuerpo, ErrorPerfil, Forma, Helice, Perfil, Plaquitas, Recubrimiento, SentidoHelice, Tramo, FORMAS_PLAQUITA, PARTES, RECUBRIMIENTOS, SENTIDOS_HELICE,
};
use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::Q64;

pub const MAX_HERRAMIENTAS: usize = 64;
/// Los perfiles escritos a mano (las herramientas especiales), como mucho. Viven en la
/// biblioteca y cada ficha nombra el suyo por número: casi ninguna lo tiene.
pub const MAX_PERFILES: usize = 16;
/// Los datos de corte por material (una herramienta en un grupo), como mucho: alcanza para
/// todas las de fábrica en todos los metales y sobra.
pub const MAX_CORTES: usize = 192;

/// Los datos de corte de una herramienta para un material que no es la madera. Lo que no está
/// queda como en su ficha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorteMaterial {
    pub t: u32,
    pub grupo: GrupoMaterial,
    /// Velocidad de corte (m/min).
    pub vc: Option<Q64>,
    /// Avance por filo (mm).
    pub fz: Option<Q64>,
    /// Profundidad por pasada (mm).
    pub paso_z: Option<Q64>,
}

impl CorteMaterial {
    pub fn nuevo(t: u32, grupo: GrupoMaterial, vc: Option<Q64>, fz: Option<Q64>, paso_z: Option<Q64>) -> CorteMaterial {
        CorteMaterial { t, grupo, vc, fz, paso_z }
    }

    /// La ficha con estos datos: las rpm salen de vc, el avance de fz y la bajada guarda su
    /// proporción con el avance (si la bajada era un cuarto del avance, sigue siéndolo).
    pub fn aplicada(&self, mut f: Ficha) -> Ficha {
        let (avance, bajada) = (f.corte.avance, f.corte.avance_z);
        if self.vc.is_some() {
            f.corte.vc = self.vc;
        }
        if self.fz.is_some() {
            f.corte.fz = self.fz;
        }
        if let Some(p) = self.paso_z {
            f.corte.paso_z = p;
        }
        let mut f = f.calculada();
        if f.corte.avance != avance && avance > Q64::CERO {
            if let Some(z) = bajada.mul(f.corte.avance).dividir(avance) {
                if z > Q64::CERO {
                    f.corte.avance_z = z;
                }
            }
        }
        f
    }
}

/// Datos de corte recomendados para la herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatosCorte {
    /// Avance de corte (mm/min).
    pub avance: Q64,
    /// Avance de bajada (mm/min).
    pub avance_z: Q64,
    pub rpm: u32,
    /// Profundidad por pasada (mm).
    pub paso_z: Q64,
    /// Cantidad de filos (dientes) de la herramienta.
    pub filos: u32,
    /// Velocidad de corte (m/min). Si está, las rpm salen de ella.
    pub vc: Option<Q64>,
    /// Avance por filo (mm). Si está, el avance sale de él.
    pub fz: Option<Q64>,
}

impl Default for DatosCorte {
    fn default() -> Self {
        Self { avance: Q64::de_entero(800), avance_z: Q64::de_entero(200), rpm: 12_000, paso_z: Q64::UNO, filos: 2, vc: None, fz: None }
    }
}

impl DatosCorte {
    /// Pone las rpm (si hay `vc`) y el avance (si hay `fz`) para el diámetro `diametro`. Las
    /// rpm van redondeadas al entero; si el diámetro no sirve, quedan como estaban.
    pub fn calcular(&mut self, diametro: Q64) {
        if let Some(vc) = self.vc {
            let vuelta = Q64::PI.mul(diametro);
            if let Some(rpm) = vc.mul(Q64::de_entero(1000)).dividir(vuelta) {
                let r = rpm.redondear();
                if r > 0 && r <= u32::MAX as i64 {
                    self.rpm = r as u32;
                }
            }
        }
        if let Some(fz) = self.fz {
            self.avance = fz.mul(Q64::de_entero(self.filos as i64)).mul(Q64::de_entero(self.rpm as i64));
        }
    }
}

/// De qué está hecha la herramienta (para buscarla; no cambia ninguna cuenta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialHerramienta {
    /// No se dijo.
    #[default]
    SinDato,
    MetalDuro,
    Hss,
    Cobalto,
    Diamante,
    Ceramica,
}

/// Los materiales con su nombre en el archivo, en el orden del enum (sin `SinDato`).
pub const MATERIALES: [(MaterialHerramienta, &str); 5] = [
    (MaterialHerramienta::MetalDuro, "metal_duro"),
    (MaterialHerramienta::Hss, "hss"),
    (MaterialHerramienta::Cobalto, "cobalto"),
    (MaterialHerramienta::Diamante, "diamante"),
    (MaterialHerramienta::Ceramica, "ceramica"),
];

/// El portaherramientas: un cilindro de `diametro` × `largo` que empieza a `voladizo` de la
/// punta (lo que la herramienta sale de él). Con él el simulador muestra si toca el material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Porta {
    pub diametro: Q64,
    pub largo: Q64,
    pub voladizo: Q64,
}

/// Una herramienta de la biblioteca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ficha {
    pub numero_t: u32,
    pub herramienta: Herramienta,
    pub corte: DatosCorte,
    pub corrector_h: u32,
    pub corrector_d: u32,
    /// Lo que el taller anota de la herramienta; va en el programa junto a su nombre.
    pub comentario: Nombre,
    pub material: MaterialHerramienta,
    pub porta: Option<Porta>,
    /// El largo total y el vástago (sin él, la herramienta es su filo nomás).
    pub cuerpo: Option<Cuerpo>,
    pub helice: Option<Helice>,
    pub recubrimiento: Recubrimiento,
    pub plaquitas: Option<Plaquitas>,
    /// La sierra: el Ø de la brida que aprieta el disco (no puede bajar más que el disco menos
    /// la brida).
    pub brida: Option<Q64>,
    /// La plaquita de las de torno y de la barra de interiores: sus dos ángulos.
    pub plaquita_torno: Option<PlaquitaTorno>,
    /// El número de su perfil escrito en la biblioteca (las especiales, ver
    /// [`Biblioteca::perfil_de`]). Sin él, el perfil sale de la ficha.
    pub perfil_escrito: Option<u8>,
}

impl Ficha {
    pub fn nueva(numero_t: u32, herramienta: Herramienta) -> Self {
        Self {
            numero_t,
            herramienta,
            corte: DatosCorte::default(),
            corrector_h: numero_t,
            corrector_d: numero_t,
            comentario: Nombre::nuevo(""),
            material: MaterialHerramienta::SinDato,
            porta: None,
            cuerpo: None,
            helice: None,
            recubrimiento: Recubrimiento::Ninguno,
            plaquitas: None,
            brida: None,
            plaquita_torno: None,
            perfil_escrito: None,
        }
    }

    /// La ficha con sus rpm y su avance puestos desde Vc y fz (si los tiene).
    /// En las de torno no: la velocidad de corte la mantiene el control.
    pub fn calculada(mut self) -> Self {
        if !self.herramienta.tipo.es_de_torno() {
            self.corte.calcular(self.herramienta.diametro);
        }
        self
    }

    pub fn validar(&self) -> Result<(), ErrorFicha> {
        if self.numero_t == 0 {
            return Err(ErrorFicha::NumeroT);
        }
        self.herramienta.validar().map_err(ErrorFicha::Herramienta)?;
        // Primero Vc y fz: de ellos salen las rpm y el avance.
        if self.corte.filos == 0 {
            return Err(ErrorFicha::Filos);
        }
        if self.corte.vc.is_some_and(|v| v <= Q64::CERO) {
            return Err(ErrorFicha::Vc);
        }
        if self.corte.fz.is_some_and(|v| v <= Q64::CERO) {
            return Err(ErrorFicha::Fz);
        }
        if self.corte.avance <= Q64::CERO || self.corte.avance_z <= Q64::CERO {
            return Err(ErrorFicha::Avance);
        }
        if self.corte.rpm == 0 {
            return Err(ErrorFicha::Rpm);
        }
        if self.corte.paso_z < Q64::CERO {
            return Err(ErrorFicha::PasoZ);
        }
        if self.porta.is_some_and(|p| p.diametro <= Q64::CERO || p.largo <= Q64::CERO || p.voladizo <= Q64::CERO) {
            return Err(ErrorFicha::Porta);
        }
        let h = &self.herramienta;
        if self.cuerpo.is_some_and(|c| c.diametro_vastago <= Q64::CERO || c.largo_total <= h.longitud_corte) {
            return Err(ErrorFicha::Cuerpo);
        }
        if self.helice.is_some_and(|x| x.angulo < Q64::CERO || x.angulo >= Q64::de_entero(90) || (x.sentido == SentidoHelice::Recta) != (x.angulo == Q64::CERO)) {
            return Err(ErrorFicha::Helice);
        }
        if self.plaquitas.is_some_and(|x| x.cantidad == 0 || x.angulo_ataque <= Q64::CERO || x.angulo_ataque > Q64::de_entero(90)) {
            return Err(ErrorFicha::Plaquitas);
        }
        if self.brida.is_some_and(|b| b <= Q64::CERO || b >= h.diametro) {
            return Err(ErrorFicha::Brida);
        }
        if self.plaquita_torno.is_some_and(|p| !p.valida()) {
            return Err(ErrorFicha::PlaquitaTorno);
        }
        Ok(())
    }

    /// ¿El perfil escrito `p` es el de esta herramienta (su diámetro y su largo de corte)?
    pub fn validar_perfil(&self, p: &Perfil) -> Result<(), ErrorFicha> {
        p.validar().map_err(ErrorFicha::Perfil)?;
        let tol = Q64::de_fraccion(1, 1000);
        let h = &self.herramienta;
        let d = p.radio_mayor(crate::perfil::Parte::Filo).mul(Q64::de_entero(2));
        if (d - h.diametro).abs() > tol || (p.largo_filo() - h.longitud_corte).abs() > tol {
            return Err(ErrorFicha::PerfilDistinto);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorFicha {
    NumeroT,
    Herramienta(ErrorHerramienta),
    Avance,
    Rpm,
    PasoZ,
    Filos,
    Vc,
    Fz,
    Porta,
    Cuerpo,
    Helice,
    Plaquitas,
    Brida,
    PlaquitaTorno,
    Perfil(ErrorPerfil),
    /// El diámetro o el largo de corte no son los del perfil escrito.
    PerfilDistinto,
}

impl fmt::Display for ErrorFicha {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorFicha::NumeroT => write!(f, "el número T debe ser mayor que cero"),
            ErrorFicha::Herramienta(e) => write!(f, "{e}"),
            ErrorFicha::Avance => write!(f, "los avances deben ser mayores que cero"),
            ErrorFicha::Rpm => write!(f, "las RPM deben ser mayores que cero"),
            ErrorFicha::PasoZ => write!(f, "el paso en Z no puede ser negativo"),
            ErrorFicha::Filos => write!(f, "la herramienta tiene que tener al menos un filo"),
            ErrorFicha::Vc => write!(f, "la velocidad de corte debe ser mayor que cero"),
            ErrorFicha::Fz => write!(f, "el avance por filo debe ser mayor que cero"),
            ErrorFicha::Porta => write!(f, "el portaherramientas lleva diámetro, largo y voladizo, mayores que cero"),
            ErrorFicha::Cuerpo => write!(f, "el cuerpo lleva el Ø del vástago y un largo total mayor que el largo de corte"),
            ErrorFicha::Helice => write!(f, "la hélice va de 0 a menos de 90°, y solo la recta lleva 0°"),
            ErrorFicha::Plaquitas => write!(f, "las plaquitas: al menos una, con un ángulo de ataque de más de 0 hasta 90°"),
            ErrorFicha::Brida => write!(f, "la brida de la sierra es mayor que cero y menor que el disco"),
            ErrorFicha::PlaquitaTorno => write!(f, "la plaquita de torno: sus dos ángulos mayores que cero y que sumen menos de 180°"),
            ErrorFicha::Perfil(e) => write!(f, "{e}"),
            ErrorFicha::PerfilDistinto => write!(f, "el diámetro y el largo de corte tienen que ser los del perfil"),
        }
    }
}

/// Error al leer el archivo: línea y causa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoErrorBiblioteca {
    /// Línea sin "=" ni "[T…]".
    Sintaxis,
    ClaveDesconocida,
    ValorInvalido,
    /// Dato antes del primer "[T…]".
    FueraDeHerramienta,
    TRepetido(u32),
    Llena,
    /// Más tramos de perfil de los que entran en una herramienta.
    TramosDeMas,
    /// Más perfiles escritos de los que entran en la biblioteca.
    PerfilesLlenos,
    /// Más datos de corte por material de los que entran en la biblioteca.
    CortesLlenos,
    /// La herramienta quedó con datos inconsistentes.
    Ficha { t: u32, error: ErrorFicha },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorBiblioteca {
    pub linea: u32,
    pub tipo: TipoErrorBiblioteca,
}

impl fmt::Display for ErrorBiblioteca {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "herramientas, línea {}: ", self.linea)?;
        match self.tipo {
            TipoErrorBiblioteca::Sintaxis => write!(f, "se esperaba \"clave = valor\" o \"[T1]\""),
            TipoErrorBiblioteca::ClaveDesconocida => write!(f, "clave desconocida"),
            TipoErrorBiblioteca::ValorInvalido => write!(f, "valor inválido"),
            TipoErrorBiblioteca::FueraDeHerramienta => write!(f, "falta \"[T…]\" antes de los datos"),
            TipoErrorBiblioteca::TRepetido(t) => write!(f, "T{t} está repetida"),
            TipoErrorBiblioteca::Llena => write!(f, "más de {MAX_HERRAMIENTAS} herramientas"),
            TipoErrorBiblioteca::PerfilesLlenos => write!(f, "la biblioteca admite hasta {MAX_PERFILES} perfiles escritos"),
            TipoErrorBiblioteca::CortesLlenos => write!(f, "la biblioteca admite hasta {MAX_CORTES} datos de corte por material"),
            TipoErrorBiblioteca::TramosDeMas => write!(f, "el perfil admite hasta {} tramos", crate::perfil::MAX_TRAMOS),
            TipoErrorBiblioteca::Ficha { t, error } => write!(f, "T{t}: {error}"),
        }
    }
}

/// Las herramientas del taller y cuál está montada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Biblioteca {
    fichas: [Option<Ficha>; MAX_HERRAMIENTAS],
    n: usize,
    /// Los perfiles escritos; cada ficha nombra el suyo por su lugar acá.
    perfiles: [Option<Perfil>; MAX_PERFILES],
    /// Los datos de corte por material (los que no son la madera).
    cortes: [Option<CorteMaterial>; MAX_CORTES],
    /// Número T de la herramienta activa.
    pub activa: Option<u32>,
}

impl Default for Biblioteca {
    fn default() -> Self {
        Self::vacia()
    }
}

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

impl Biblioteca {
    pub const fn vacia() -> Self {
        Self { fichas: [None; MAX_HERRAMIENTAS], n: 0, perfiles: [None; MAX_PERFILES], cortes: [None; MAX_CORTES], activa: None }
    }

    /// Biblioteca inicial con herramientas típicas de router/fresadora.
    pub fn de_fabrica() -> Self {
        let mut b = Self::vacia();
        let fresa = Herramienta::nueva("Fresa plana 6", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Helicoidal);
        let fresa3 = Herramienta::nueva("Fresa plana 3", TipoHerramienta::Fresa, q(3), q(12), TipoPunta::Plana, CorteLateral::Si, Entrada::Rampa);
        let bola = Herramienta::nueva("Fresa esférica 6", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Esferica { radio: q(3) }, CorteLateral::Si, Entrada::Rampa);
        let broca = Herramienta::nueva("Broca 5", TipoHerramienta::Broca, q(5), q(40), TipoPunta::Pasante { angulo: q(118), longitud: Q64::de_fraccion(3, 2) }, CorteLateral::No, Entrada::Directa);
        let v = Herramienta::nueva("Grabador V 90°", TipoHerramienta::Grabador, q(6), q(6), TipoPunta::Pasante { angulo: q(90), longitud: q(3) }, CorteLateral::Si, Entrada::Directa);
        let plaquita = Herramienta::nueva("Buril de cilindrar R0,4", TipoHerramienta::Torno, Q64::de_fraccion(127, 10), q(12), TipoPunta::Esferica { radio: Q64::de_fraccion(4, 10) }, CorteLateral::Si, Entrada::Directa);
        let cuchilla = Herramienta::nueva("Buril de tronzar 3", TipoHerramienta::Cuchilla, q(3), q(20), TipoPunta::Plana, CorteLateral::No, Entrada::Directa);
        let interior = Herramienta::nueva("Buril interior R0,4 barra 8", TipoHerramienta::Interior, q(8), q(40), TipoPunta::Esferica { radio: Q64::de_fraccion(4, 10) }, CorteLateral::Si, Entrada::Directa);
        // La mecha del torno: abre el agujero para la barra de interiores (la de 8 entra en Ø12).
        let mecha = Herramienta::nueva("Mecha 12 torno", TipoHerramienta::Broca, q(12), q(60), TipoPunta::Pasante { angulo: q(118), longitud: Q64::de_fraccion(36, 10) }, CorteLateral::No, Entrada::Directa);
        let roscar = Herramienta::nueva("Buril de roscar 60°", TipoHerramienta::Roscar, q(6), q(5), TipoPunta::Pasante { angulo: q(60), longitud: q(2) }, CorteLateral::No, Entrada::Directa);
        for (t, h, corte) in [
            (1, fresa, DatosCorte::default()),
            (2, fresa3, DatosCorte { avance: q(600), avance_z: q(150), rpm: 18_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
            (3, bola, DatosCorte { avance: q(700), avance_z: q(150), rpm: 15_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
            (4, broca, DatosCorte { avance: q(300), avance_z: q(120), rpm: 3_000, paso_z: q(2), ..DatosCorte::default() }),
            (5, v, DatosCorte { avance: q(500), avance_z: q(100), rpm: 18_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
            // Las de torno: Vc la mantiene el control, las rpm son el tope, fz es por vuelta y el
            // paso, la profundidad de cada pasada.
            (31, plaquita, DatosCorte { rpm: 3_000, paso_z: Q64::de_fraccion(3, 2), filos: 1, vc: Some(q(180)), fz: Some(Q64::de_fraccion(2, 10)), ..DatosCorte::default() }),
            (32, cuchilla, DatosCorte { rpm: 1_500, paso_z: q(2), filos: 1, vc: Some(q(90)), fz: Some(Q64::de_fraccion(5, 100)), ..DatosCorte::default() }),
            (33, interior, DatosCorte { rpm: 2_500, paso_z: q(1), filos: 1, vc: Some(q(150)), fz: Some(Q64::de_fraccion(1, 10)), ..DatosCorte::default() }),
            // La de roscar gira a vueltas fijas (el avance es el paso de la rosca).
            (34, roscar, DatosCorte { rpm: 800, paso_z: Q64::de_fraccion(3, 10), filos: 1, ..DatosCorte::default() }),
            // La mecha, a vueltas fijas: fz por vuelta y el paso es el picoteo.
            (35, mecha, DatosCorte { rpm: 800, paso_z: q(15), filos: 2, fz: Some(Q64::de_fraccion(15, 100)), ..DatosCorte::default() }),
        ] {
            let plaquita_torno = matches!(h.tipo, TipoHerramienta::Torno | TipoHerramienta::Interior).then_some(PlaquitaTorno::DE_FABRICA);
            let _ = b.agregar(Ficha { corte, plaquita_torno, ..Ficha::nueva(t, h) });
        }
        // Los datos para los otros materiales (los de siempre son los de la madera): vc (m/min),
        // fz (mm por filo) y paso (mm), los de catálogo de metal duro para las fresas y de HSS
        // para la broca. Las rpm se quedan debajo de 24 000.
        let d = |a: i64, b: i64| Q64::de_fraccion(a, b);
        use GrupoMaterial::{Acero, Aluminio, Cobre, Fundicion, Inoxidable, Plastico};
        let tabla: [(u32, GrupoMaterial, i64, Q64, Q64); 30] = [
            (1, Plastico, 250, d(8, 100), q(3)),
            (1, Aluminio, 300, d(4, 100), q(3)),
            (1, Cobre, 200, d(3, 100), q(2)),
            (1, Fundicion, 120, d(3, 100), d(3, 2)),
            (1, Acero, 100, d(25, 1000), d(3, 2)),
            (1, Inoxidable, 60, d(2, 100), q(1)),
            (2, Plastico, 180, d(4, 100), d(3, 2)),
            (2, Aluminio, 200, d(2, 100), d(3, 2)),
            (2, Cobre, 150, d(15, 1000), q(1)),
            (2, Fundicion, 100, d(15, 1000), d(3, 4)),
            (2, Acero, 80, d(12, 1000), d(3, 4)),
            (2, Inoxidable, 50, d(1, 100), d(1, 2)),
            (3, Plastico, 250, d(6, 100), q(1)),
            (3, Aluminio, 300, d(4, 100), q(1)),
            (3, Cobre, 200, d(3, 100), d(3, 4)),
            (3, Fundicion, 120, d(25, 1000), d(1, 2)),
            (3, Acero, 100, d(2, 100), d(1, 2)),
            (3, Inoxidable, 60, d(15, 1000), d(3, 10)),
            // La broca: fz por filo (dos filos) y el paso es el picoteo.
            (4, Plastico, 40, d(5, 100), q(10)),
            (4, Aluminio, 60, d(6, 100), q(10)),
            (4, Cobre, 40, d(5, 100), q(8)),
            (4, Fundicion, 30, d(5, 100), q(8)),
            (4, Acero, 25, d(4, 100), q(5)),
            (4, Inoxidable, 12, d(3, 100), q(3)),
            // La V de grabar: pasadas finas.
            (5, Plastico, 200, d(3, 100), d(1, 2)),
            (5, Aluminio, 150, d(2, 100), d(3, 10)),
            (5, Cobre, 120, d(15, 1000), d(2, 10)),
            (5, Fundicion, 80, d(15, 1000), d(2, 10)),
            (5, Acero, 60, d(1, 100), d(1, 10)),
            (5, Inoxidable, 40, d(8, 1000), d(1, 10)),
        ];
        for (t, g, vc, fz, paso) in tabla {
            let _ = b.poner_corte(CorteMaterial::nuevo(t, g, Some(q(vc)), Some(fz), Some(paso)));
        }
        b.activa = Some(1);
        b
    }

    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn esta_vacia(&self) -> bool {
        self.n == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = &Ficha> + '_ {
        self.fichas[..self.n].iter().flatten()
    }

    /// Ficha por posición en la lista (ordenada por número T).
    pub fn en(&self, i: usize) -> Option<&Ficha> {
        self.fichas[..self.n].get(i).and_then(|f| f.as_ref())
    }

    pub fn buscar(&self, t: u32) -> Option<&Ficha> {
        self.iter().find(|f| f.numero_t == t)
    }

    pub fn posicion(&self, t: u32) -> Option<usize> {
        self.iter().position(|f| f.numero_t == t)
    }

    pub fn ficha_activa(&self) -> Option<&Ficha> {
        self.activa.and_then(|t| self.buscar(t))
    }

    /// Número T libre más chico.
    pub fn t_libre(&self) -> u32 {
        (1..).find(|t| self.buscar(*t).is_none()).unwrap_or(1)
    }

    fn ordenar(&mut self) {
        let lista = &mut self.fichas[..self.n];
        for i in 1..lista.len() {
            let mut j = i;
            while j > 0 && lista[j].map(|f| f.numero_t) < lista[j - 1].map(|f| f.numero_t) {
                lista.swap(j, j - 1);
                j -= 1;
            }
        }
    }

    /// Agrega una ficha válida con T no repetido (con sus rpm y avance desde Vc y fz). Queda
    /// ordenada por T.
    pub fn agregar(&mut self, f: Ficha) -> Result<(), TipoErrorBiblioteca> {
        let f = f.calculada();
        f.validar().map_err(|error| TipoErrorBiblioteca::Ficha { t: f.numero_t, error })?;
        self.validar_su_perfil(&f)?;
        if self.buscar(f.numero_t).is_some() {
            return Err(TipoErrorBiblioteca::TRepetido(f.numero_t));
        }
        if self.n == MAX_HERRAMIENTAS {
            return Err(TipoErrorBiblioteca::Llena);
        }
        self.fichas[self.n] = Some(f);
        self.n += 1;
        self.ordenar();
        Ok(())
    }

    /// Reemplaza la ficha de número `t` (puede cambiar su número si no choca).
    pub fn reemplazar(&mut self, t: u32, f: Ficha) -> Result<(), TipoErrorBiblioteca> {
        let f = f.calculada();
        f.validar().map_err(|error| TipoErrorBiblioteca::Ficha { t: f.numero_t, error })?;
        self.validar_su_perfil(&f)?;
        if f.numero_t != t && self.buscar(f.numero_t).is_some() {
            return Err(TipoErrorBiblioteca::TRepetido(f.numero_t));
        }
        let Some(i) = self.posicion(t) else { return self.agregar(f) };
        self.fichas[i] = Some(f);
        if self.activa == Some(t) {
            self.activa = Some(f.numero_t);
        }
        // Sus datos por material siguen con ella si cambió de número.
        for c in self.cortes.iter_mut().flatten() {
            if c.t == t {
                c.t = f.numero_t;
            }
        }
        self.ordenar();
        Ok(())
    }

    pub fn quitar(&mut self, t: u32) -> bool {
        let Some(i) = self.posicion(t) else { return false };
        let perfil = self.en(i).and_then(|f| f.perfil_escrito);
        self.fichas.copy_within(i + 1..self.n, i);
        self.n -= 1;
        self.fichas[self.n] = None;
        if self.activa == Some(t) {
            self.activa = None;
        }
        self.soltar_si_nadie(perfil);
        for c in self.cortes.iter_mut() {
            if c.is_some_and(|c| c.t == t) {
                *c = None;
            }
        }
        true
    }

    // ── Datos de corte por material ──────────────────────────────────

    /// Los datos de la herramienta `t` para el grupo `g` (la madera no tiene: son los de su
    /// ficha).
    pub fn corte_de(&self, t: u32, g: GrupoMaterial) -> Option<&CorteMaterial> {
        self.cortes.iter().flatten().find(|c| c.t == t && c.grupo == g)
    }

    /// Los datos por material de la herramienta `t`, en el orden de los grupos.
    pub fn cortes_de(&self, t: u32) -> impl Iterator<Item = &CorteMaterial> + '_ {
        GRUPOS.iter().filter_map(move |(g, _, _)| self.corte_de(t, *g))
    }

    /// ¿Tiene la herramienta `t` sus datos para el grupo `g`? La madera siempre.
    pub fn tiene_datos_para(&self, t: u32, g: GrupoMaterial) -> bool {
        g == GrupoMaterial::Madera || self.corte_de(t, g).is_some()
    }

    /// Pone (o cambia) los datos de una herramienta para un material. La herramienta tiene que
    /// estar, el grupo no puede ser la madera (sus datos son los de la ficha) y la ficha con
    /// ellos tiene que valer. Sin ningún dato, los quita.
    pub fn poner_corte(&mut self, c: CorteMaterial) -> Result<(), TipoErrorBiblioteca> {
        let f = *self.buscar(c.t).ok_or(TipoErrorBiblioteca::ValorInvalido)?;
        if c.grupo == GrupoMaterial::Madera {
            return Err(TipoErrorBiblioteca::ValorInvalido);
        }
        if c.vc.is_none() && c.fz.is_none() && c.paso_z.is_none() {
            self.quitar_corte(c.t, c.grupo);
            return Ok(());
        }
        let positivo = |v: Option<Q64>| v.is_none_or(|v| v > Q64::CERO);
        if !positivo(c.vc) || !positivo(c.fz) || !positivo(c.paso_z) {
            return Err(TipoErrorBiblioteca::ValorInvalido);
        }
        c.aplicada(f).validar().map_err(|error| TipoErrorBiblioteca::Ficha { t: c.t, error })?;
        let lugar = self.cortes.iter().position(|x| x.is_some_and(|x| x.t == c.t && x.grupo == c.grupo));
        let k = match lugar {
            Some(k) => k,
            None => self.cortes.iter().position(|x| x.is_none()).ok_or(TipoErrorBiblioteca::CortesLlenos)?,
        };
        self.cortes[k] = Some(c);
        Ok(())
    }

    pub fn quitar_corte(&mut self, t: u32, g: GrupoMaterial) {
        for c in self.cortes.iter_mut() {
            if c.is_some_and(|c| c.t == t && c.grupo == g) {
                *c = None;
            }
        }
    }

    /// La ficha de la herramienta `t` para cortar el grupo `g`: con sus datos de ese material
    /// si los tiene; si no, la de siempre.
    pub fn buscar_para(&self, t: u32, g: GrupoMaterial) -> Option<Ficha> {
        let f = *self.buscar(t)?;
        Some(match self.corte_de(t, g) {
            Some(c) => c.aplicada(f),
            None => f,
        })
    }

    // ── Perfiles escritos ────────────────────────────────────────────

    /// La media silueta de la herramienta de la ficha: la escrita, o la que sale de su punta,
    /// su filo y su cuerpo.
    pub fn perfil_de(&self, f: &Ficha) -> Perfil {
        f.perfil_escrito
            .and_then(|i| self.perfiles.get(i as usize).copied().flatten())
            .unwrap_or_else(|| Perfil::de_herramienta(&f.herramienta, f.cuerpo))
    }

    /// Le escribe el perfil `p` a la herramienta `t`: su diámetro y su largo de corte pasan a
    /// ser los del perfil. Si ya tenía uno, lo reemplaza; si no, toma un lugar libre.
    pub fn poner_perfil(&mut self, t: u32, p: Perfil) -> Result<(), TipoErrorBiblioteca> {
        let i = self.posicion(t).ok_or(TipoErrorBiblioteca::ValorInvalido)?;
        let Some(mut f) = self.en(i).copied() else { return Err(TipoErrorBiblioteca::ValorInvalido) };
        p.validar().map_err(|e| TipoErrorBiblioteca::Ficha { t, error: ErrorFicha::Perfil(e) })?;
        f.herramienta.diametro = p.radio_mayor(crate::perfil::Parte::Filo).mul(Q64::de_entero(2));
        f.herramienta.longitud_corte = p.largo_filo();
        f.validar().map_err(|error| TipoErrorBiblioteca::Ficha { t, error })?;
        // Su lugar, si no lo comparte con otra; si no, uno libre.
        let propio = f.perfil_escrito.filter(|&k| self.iter().filter(|o| o.perfil_escrito == Some(k)).count() == 1);
        let k = match propio {
            Some(k) => k as usize,
            None => self.perfiles.iter().position(|x| x.is_none()).ok_or(TipoErrorBiblioteca::PerfilesLlenos)?,
        };
        let antes = f.perfil_escrito;
        self.perfiles[k] = Some(p);
        f.perfil_escrito = Some(k as u8);
        self.fichas[i] = Some(f.calculada());
        if antes != Some(k as u8) {
            self.soltar_si_nadie(antes);
        }
        Ok(())
    }

    /// Le saca el perfil escrito a la herramienta `t` (vuelve al que sale de su ficha).
    pub fn quitar_perfil(&mut self, t: u32) {
        let Some(i) = self.posicion(t) else { return };
        let Some(mut f) = self.en(i).copied() else { return };
        let antes = f.perfil_escrito.take();
        self.fichas[i] = Some(f);
        self.soltar_si_nadie(antes);
    }

    /// Libera el lugar del perfil `k` si ninguna ficha lo nombra.
    fn soltar_si_nadie(&mut self, k: Option<u8>) {
        if let Some(k) = k {
            if !self.iter().any(|f| f.perfil_escrito == Some(k)) {
                self.perfiles[k as usize] = None;
            }
        }
    }

    /// El perfil que nombra la ficha tiene que existir y ser el suyo.
    fn validar_su_perfil(&self, f: &Ficha) -> Result<(), TipoErrorBiblioteca> {
        let Some(k) = f.perfil_escrito else { return Ok(()) };
        let p = self.perfiles.get(k as usize).copied().flatten().ok_or(TipoErrorBiblioteca::ValorInvalido)?;
        f.validar_perfil(&p).map_err(|error| TipoErrorBiblioteca::Ficha { t: f.numero_t, error })
    }

    // ── Archivo ──────────────────────────────────────────────────────

    /// Lee el archivo de texto.
    pub fn leer(texto: &[u8]) -> Result<Biblioteca, ErrorBiblioteca> {
        let mut b = Biblioteca::vacia();
        let texto = core::str::from_utf8(texto).map_err(|_| ErrorBiblioteca { linea: 1, tipo: TipoErrorBiblioteca::Sintaxis })?;
        // La ficha en armado, la línea de su encabezado, su perfil escrito (si lo trae) y sus
        // datos por material (con la línea de cada uno).
        let mut actual: Option<(Ficha, u32, Option<Perfil>)> = None;
        let mut cortes: [Option<(CorteMaterial, u32)>; GRUPOS.len()] = [None; GRUPOS.len()];
        let mut activa: Option<u32> = None;
        let cerrar = |b: &mut Biblioteca, actual: &mut Option<(Ficha, u32, Option<Perfil>)>, cortes: &mut [Option<(CorteMaterial, u32)>; GRUPOS.len()]| -> Result<(), ErrorBiblioteca> {
            if let Some((mut f, linea, perfil)) = actual.take() {
                if let Some(p) = perfil {
                    // Las medidas salen del perfil: primero se ponen, para que la ficha valga.
                    f.herramienta.diametro = p.radio_mayor(crate::perfil::Parte::Filo).mul(Q64::de_entero(2));
                    f.herramienta.longitud_corte = p.largo_filo();
                    f.validar_perfil(&p).map_err(|error| ErrorBiblioteca { linea, tipo: TipoErrorBiblioteca::Ficha { t: f.numero_t, error } })?;
                }
                let t = f.numero_t;
                b.agregar(f).map_err(|tipo| ErrorBiblioteca { linea, tipo })?;
                if let Some(p) = perfil {
                    b.poner_perfil(t, p).map_err(|tipo| ErrorBiblioteca { linea, tipo })?;
                }
                for (c, linea) in cortes.iter_mut().filter_map(|c| c.take()) {
                    b.poner_corte(CorteMaterial { t, ..c }).map_err(|tipo| ErrorBiblioteca { linea, tipo })?;
                }
            }
            Ok(())
        };
        for (i, linea) in texto.lines().enumerate() {
            let n = i as u32 + 1;
            let error = |tipo| ErrorBiblioteca { linea: n, tipo };
            let linea = linea.split('#').next().unwrap_or("").trim();
            if linea.is_empty() {
                continue;
            }
            if let Some(t) = linea.strip_prefix("[T").and_then(|r| r.strip_suffix(']')) {
                cerrar(&mut b, &mut actual, &mut cortes)?;
                let t: u32 = t.trim().parse().map_err(|_| error(TipoErrorBiblioteca::ValorInvalido))?;
                let base = Herramienta::nueva("", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
                actual = Some((Ficha::nueva(t, base), n, None));
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { return Err(error(TipoErrorBiblioteca::Sintaxis)) };
            let (clave, valor) = (clave.trim(), valor.trim());
            if clave == "activa" {
                activa = Some(valor.parse().map_err(|_| error(TipoErrorBiblioteca::ValorInvalido))?);
                continue;
            }
            let Some((f, _, perfil)) = actual.as_mut() else { return Err(error(TipoErrorBiblioteca::FueraDeHerramienta)) };
            if let Some(g) = clave.strip_prefix("corte.") {
                let c = leer_corte(g, valor).map_err(error)?;
                cortes[c.grupo.indice()] = Some((c, n));
                continue;
            }
            aplicar(f, perfil, clave, valor).map_err(error)?;
        }
        cerrar(&mut b, &mut actual, &mut cortes)?;
        b.activa = activa.filter(|t| b.buscar(*t).is_some());
        Ok(b)
    }

    /// Escribe el archivo de texto (línea por línea a `salida`).
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        let mut l = Linea::new();
        let mut emitir = |l: &mut Linea| {
            l.push("\n");
            salida(l.bytes());
            l.n = 0;
        };
        l.push("# Biblioteca de herramientas de CAM (se guarda desde Herramientas → Biblioteca).");
        emitir(&mut l);
        if let Some(t) = self.activa {
            l.push("activa = ");
            l.num(t);
            emitir(&mut l);
        }
        for f in self.iter() {
            emitir(&mut l);
            l.push("[T");
            l.num(f.numero_t);
            l.push("]");
            emitir(&mut l);
            let h = &f.herramienta;
            l.par("nombre", h.nombre.como_str());
            emitir(&mut l);
            l.par("tipo", texto_tipo(h.tipo));
            emitir(&mut l);
            l.par_q("diametro", h.diametro);
            emitir(&mut l);
            l.par_q("largo_corte", h.longitud_corte);
            emitir(&mut l);
            match h.tipo_punta {
                TipoPunta::Plana => l.par("punta", "plana"),
                TipoPunta::Esferica { radio } => {
                    l.par("punta", "esferica");
                    emitir(&mut l);
                    l.par_q("punta_radio", radio);
                }
                TipoPunta::Pasante { angulo, longitud } => {
                    l.par("punta", "conica");
                    emitir(&mut l);
                    l.par_q("punta_angulo", angulo);
                    emitir(&mut l);
                    l.par_q("punta_largo", longitud);
                }
            }
            emitir(&mut l);
            l.par("corte_lateral", if h.corte_lateral == CorteLateral::Si { "si" } else { "no" });
            emitir(&mut l);
            l.par("entrada", match h.entrada {
                Entrada::Directa => "directa",
                Entrada::Rampa => "rampa",
                Entrada::Helicoidal => "helicoidal",
            });
            emitir(&mut l);
            l.par_q("avance", f.corte.avance);
            emitir(&mut l);
            l.par_q("avance_z", f.corte.avance_z);
            emitir(&mut l);
            l.push("rpm = ");
            l.num(f.corte.rpm);
            emitir(&mut l);
            l.par_q("paso_z", f.corte.paso_z);
            emitir(&mut l);
            l.push("corrector_h = ");
            l.num(f.corrector_h);
            emitir(&mut l);
            l.push("corrector_d = ");
            l.num(f.corrector_d);
            emitir(&mut l);
            l.push("filos = ");
            l.num(f.corte.filos);
            emitir(&mut l);
            if let Some(vc) = f.corte.vc {
                l.par_q("vc", vc);
                emitir(&mut l);
            }
            if let Some(fz) = f.corte.fz {
                l.par_q("fz", fz);
                emitir(&mut l);
            }
            if !f.comentario.esta_en_blanco() {
                l.par("comentario", f.comentario.como_str());
                emitir(&mut l);
            }
            if let Some((_, m)) = MATERIALES.iter().find(|(m, _)| *m == f.material) {
                l.par("material", m);
                emitir(&mut l);
            }
            if let Some(p) = f.porta {
                l.par_q("porta.diametro", p.diametro);
                emitir(&mut l);
                l.par_q("porta.largo", p.largo);
                emitir(&mut l);
                l.par_q("porta.voladizo", p.voladizo);
                emitir(&mut l);
            }
            if let Some(c) = f.cuerpo {
                l.par_q("largo_total", c.largo_total);
                emitir(&mut l);
                l.par_q("vastago", c.diametro_vastago);
                emitir(&mut l);
            }
            if let Some(x) = f.helice {
                l.push("helice = ");
                l.push(SENTIDOS_HELICE.iter().find(|(s, _)| *s == x.sentido).map_or("recta", |(_, c)| c));
                if x.sentido != SentidoHelice::Recta {
                    l.push(" ");
                    l.q(x.angulo);
                }
                emitir(&mut l);
            }
            if f.recubrimiento != Recubrimiento::Ninguno {
                l.par("recubrimiento", f.recubrimiento.clave());
                emitir(&mut l);
            }
            if let Some(x) = f.plaquitas {
                l.push("plaquitas = ");
                l.num(x.cantidad);
                l.push(" ");
                l.push(FORMAS_PLAQUITA.iter().find(|(s, _)| *s == x.forma).map_or("redonda", |(_, c)| c));
                l.push(" ");
                l.q(x.angulo_ataque);
                emitir(&mut l);
            }
            if let Some(b) = f.brida {
                l.par_q("brida", b);
                emitir(&mut l);
            }
            if let Some(x) = f.plaquita_torno {
                l.push("plaquita_torno = ");
                l.q(x.angulo);
                l.push(" ");
                l.q(x.posicion);
                emitir(&mut l);
            }
            for c in self.cortes_de(f.numero_t) {
                l.push("corte.");
                l.push(c.grupo.clave());
                l.push(" =");
                for v in [c.vc, c.fz, c.paso_z] {
                    l.push(" ");
                    match v {
                        Some(v) => l.q(v),
                        None => l.push("-"),
                    }
                }
                emitir(&mut l);
            }
            if f.perfil_escrito.is_some() {
                let p = self.perfil_de(f);
                l.par_q("perfil.punta", p.radio_punta);
                emitir(&mut l);
                for t in p.tramos() {
                    l.push("tramo = ");
                    l.push(t.parte.clave());
                    l.push(" ");
                    l.q(t.largo);
                    l.push(" ");
                    l.q(t.radio);
                    if let Forma::Arco { radio, convexo } = t.forma {
                        l.push(" arco ");
                        l.q(radio);
                        l.push(if convexo { " convexo" } else { " concavo" });
                    }
                    emitir(&mut l);
                }
            }
        }
    }
}

/// La clase de punta, para el filtro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClasePunta {
    Plana,
    Esferica,
    Conica,
}

impl ClasePunta {
    pub fn de(p: TipoPunta) -> ClasePunta {
        match p {
            TipoPunta::Plana => ClasePunta::Plana,
            TipoPunta::Esferica { .. } => ClasePunta::Esferica,
            TipoPunta::Pasante { .. } => ClasePunta::Conica,
        }
    }
}

/// Para buscar en la lista: lo que no está puesto deja pasar todo. El diámetro va de `desde`
/// a `hasta`, los dos incluidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Filtro {
    pub tipo: Option<TipoHerramienta>,
    pub punta: Option<ClasePunta>,
    pub material: Option<MaterialHerramienta>,
    pub desde: Option<Q64>,
    pub hasta: Option<Q64>,
}

impl Filtro {
    /// ¿Deja pasar la ficha?
    pub fn deja(&self, f: &Ficha) -> bool {
        let h = &f.herramienta;
        self.tipo.is_none_or(|t| t == h.tipo)
            && self.punta.is_none_or(|p| p == ClasePunta::de(h.tipo_punta))
            && self.material.is_none_or(|m| m == f.material)
            && self.desde.is_none_or(|d| h.diametro >= d)
            && self.hasta.is_none_or(|d| h.diametro <= d)
    }

    /// ¿No filtra nada?
    pub fn vacio(&self) -> bool {
        *self == Filtro::default()
    }
}

/// Nombres de los tipos, en el orden del enum (para selectores en la UI).
pub const TIPOS: [(TipoHerramienta, &str); 13] = [
    (TipoHerramienta::Fresa, "fresa"),
    (TipoHerramienta::Broca, "broca"),
    (TipoHerramienta::Sierra, "sierra"),
    (TipoHerramienta::Agregado, "agregado"),
    (TipoHerramienta::Macho, "macho"),
    (TipoHerramienta::Mandrinador, "mandrinador"),
    (TipoHerramienta::Avellanador, "avellanador"),
    (TipoHerramienta::Grabador, "grabador"),
    (TipoHerramienta::Escariador, "escariador"),
    (TipoHerramienta::Torno, "torno"),
    (TipoHerramienta::Cuchilla, "cuchilla"),
    (TipoHerramienta::Interior, "interior"),
    (TipoHerramienta::Roscar, "roscar"),
];

fn texto_tipo(t: TipoHerramienta) -> &'static str {
    TIPOS.iter().find(|(x, _)| *x == t).map_or("fresa", |(_, s)| s)
}

/// Lee un decimal aceptando coma ("6,5") o punto.
pub fn leer_decimal(v: &str) -> Option<Q64> {
    let mut b = [0u8; 40];
    if v.len() > b.len() {
        return None;
    }
    for (i, c) in v.bytes().enumerate() {
        b[i] = if c == b',' { b'.' } else { c };
    }
    Q64::leer(&b[..v.len()])
}

/// `corte.<grupo> = vc fz paso` (cada uno un número o `-`). El número T lo pone quien lee.
fn leer_corte(grupo: &str, v: &str) -> Result<CorteMaterial, TipoErrorBiblioteca> {
    let inval = TipoErrorBiblioteca::ValorInvalido;
    let g = GrupoMaterial::de_clave(grupo).filter(|g| *g != GrupoMaterial::Madera).ok_or(TipoErrorBiblioteca::ClaveDesconocida)?;
    let mut p = v.split_whitespace();
    let mut uno = || -> Result<Option<Q64>, TipoErrorBiblioteca> {
        match p.next() {
            Some("-") => Ok(None),
            Some(x) => leer_decimal(x).map(Some).ok_or(inval),
            None => Err(inval),
        }
    };
    let (vc, fz, paso_z) = (uno()?, uno()?, uno()?);
    if p.next().is_some() {
        return Err(inval);
    }
    Ok(CorteMaterial::nuevo(0, g, vc, fz, paso_z))
}

fn aplicar(f: &mut Ficha, perfil: &mut Option<Perfil>, clave: &str, v: &str) -> Result<(), TipoErrorBiblioteca> {
    let inval = TipoErrorBiblioteca::ValorInvalido;
    let dec = || leer_decimal(v).ok_or(inval);
    let entero = || v.parse::<u32>().map_err(|_| inval);
    let h = &mut f.herramienta;
    match clave {
        "nombre" => h.nombre = Nombre::nuevo(v),
        "tipo" => h.tipo = TIPOS.iter().find(|(_, s)| *s == v).map(|(t, _)| *t).ok_or(inval)?,
        "diametro" => h.diametro = dec()?,
        "largo_corte" => h.longitud_corte = dec()?,
        "punta" => {
            h.tipo_punta = match v {
                "plana" => TipoPunta::Plana,
                "esferica" | "esférica" => TipoPunta::Esferica { radio: h.diametro.mul(Q64::MEDIO) },
                "conica" | "cónica" => TipoPunta::Pasante { angulo: q(90), longitud: Q64::UNO },
                _ => return Err(inval),
            }
        }
        "punta_radio" => match &mut h.tipo_punta {
            TipoPunta::Esferica { radio } => *radio = dec()?,
            _ => return Err(inval),
        },
        "punta_angulo" => match &mut h.tipo_punta {
            TipoPunta::Pasante { angulo, .. } => *angulo = dec()?,
            _ => return Err(inval),
        },
        "punta_largo" => match &mut h.tipo_punta {
            TipoPunta::Pasante { longitud, .. } => *longitud = dec()?,
            _ => return Err(inval),
        },
        "corte_lateral" => {
            h.corte_lateral = match v {
                "si" | "sí" => CorteLateral::Si,
                "no" => CorteLateral::No,
                _ => return Err(inval),
            }
        }
        "entrada" => {
            h.entrada = match v {
                "directa" => Entrada::Directa,
                "rampa" => Entrada::Rampa,
                "helicoidal" => Entrada::Helicoidal,
                _ => return Err(inval),
            }
        }
        "avance" => f.corte.avance = dec()?,
        "avance_z" => f.corte.avance_z = dec()?,
        "rpm" => f.corte.rpm = entero()?,
        "paso_z" => f.corte.paso_z = dec()?,
        "corrector_h" => f.corrector_h = entero()?,
        "corrector_d" => f.corrector_d = entero()?,
        "filos" => f.corte.filos = entero()?,
        "vc" => f.corte.vc = Some(dec()?),
        "fz" => f.corte.fz = Some(dec()?),
        "comentario" => f.comentario = Nombre::nuevo(v),
        "material" => f.material = MATERIALES.iter().find(|(_, s)| *s == v).map(|(m, _)| *m).ok_or(inval)?,
        // Un porta a medias queda con ceros: la ficha no valida y se dice.
        "porta.diametro" | "porta.largo" | "porta.voladizo" => {
            let p = f.porta.get_or_insert(Porta { diametro: Q64::CERO, largo: Q64::CERO, voladizo: Q64::CERO });
            let x = dec()?;
            match clave {
                "porta.diametro" => p.diametro = x,
                "porta.largo" => p.largo = x,
                _ => p.voladizo = x,
            }
        }
        "largo_total" | "vastago" => {
            let x = dec()?;
            let c = f.cuerpo.get_or_insert(Cuerpo { largo_total: Q64::CERO, diametro_vastago: Q64::CERO });
            if clave == "largo_total" {
                c.largo_total = x;
            } else {
                c.diametro_vastago = x;
            }
        }
        "helice" => {
            let mut p = v.split_whitespace();
            let sentido = p.next().and_then(|s| SENTIDOS_HELICE.iter().find(|(_, c)| *c == s)).map(|(x, _)| *x).ok_or(inval)?;
            let angulo = match p.next() {
                Some(a) => leer_decimal(a).ok_or(inval)?,
                None => Q64::CERO,
            };
            if p.next().is_some() {
                return Err(inval);
            }
            f.helice = Some(Helice { sentido, angulo });
        }
        "recubrimiento" => f.recubrimiento = RECUBRIMIENTOS.iter().find(|(_, c)| *c == v).map(|(x, _)| *x).ok_or(inval)?,
        "plaquitas" => {
            let mut p = v.split_whitespace();
            let cantidad = p.next().and_then(|x| x.parse::<u32>().ok()).ok_or(inval)?;
            let forma = p.next().and_then(|s| FORMAS_PLAQUITA.iter().find(|(_, c)| *c == s)).map(|(x, _)| *x).ok_or(inval)?;
            let angulo_ataque = p.next().and_then(leer_decimal).ok_or(inval)?;
            if p.next().is_some() {
                return Err(inval);
            }
            f.plaquitas = Some(Plaquitas { cantidad, forma, angulo_ataque });
        }
        "brida" => f.brida = Some(dec()?),
        "plaquita_torno" => {
            let mut p = v.split_whitespace();
            let angulo = p.next().and_then(leer_decimal).ok_or(inval)?;
            let posicion = p.next().and_then(leer_decimal).ok_or(inval)?;
            if p.next().is_some() {
                return Err(inval);
            }
            f.plaquita_torno = Some(PlaquitaTorno { angulo, posicion });
        }
        "perfil.punta" => perfil.get_or_insert(Perfil::vacio(Q64::CERO)).radio_punta = dec()?,
        "tramo" => {
            let mut p = v.split_whitespace();
            let parte = p.next().and_then(|s| PARTES.iter().find(|(_, c)| *c == s)).map(|(x, _)| *x).ok_or(inval)?;
            let largo = p.next().and_then(leer_decimal).ok_or(inval)?;
            let radio = p.next().and_then(leer_decimal).ok_or(inval)?;
            let forma = match p.next() {
                None => Forma::Recta,
                Some("arco") => {
                    let r = p.next().and_then(leer_decimal).ok_or(inval)?;
                    let convexo = match p.next() {
                        Some("convexo") => true,
                        Some("concavo" | "cóncavo") => false,
                        _ => return Err(inval),
                    };
                    Forma::Arco { radio: r, convexo }
                }
                Some(_) => return Err(inval),
            };
            if p.next().is_some() {
                return Err(inval);
            }
            perfil.get_or_insert(Perfil::vacio(Q64::CERO)).agregar(Tramo { parte, largo, radio, forma }).map_err(|_| TipoErrorBiblioteca::TramosDeMas)?;
        }
        _ => return Err(TipoErrorBiblioteca::ClaveDesconocida),
    }
    Ok(())
}

/// Línea de salida en un buffer fijo.
/// Un renglón de un archivo del taller, armado sin asignación dinámica.
pub(crate) struct Linea {
    b: [u8; 160],
    pub(crate) n: usize,
}

impl Linea {
    pub(crate) const fn new() -> Self {
        Self { b: [0; 160], n: 0 }
    }
    pub(crate) fn push(&mut self, t: &str) {
        let k = t.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&t.as_bytes()[..k]);
        self.n += k;
    }
    pub(crate) fn letra(&mut self, c: char) {
        let mut b = [0u8; 4];
        self.push(c.encode_utf8(&mut b));
    }
    /// Un número corto (hasta 4 decimales, sin ceros de más).
    pub(crate) fn q(&mut self, v: Q64) {
        let mut b = [0u8; 48];
        let t = v.escribir_corto(4, &mut b);
        let mut tmp = [0u8; 48];
        let n = t.len();
        tmp[..n].copy_from_slice(t.as_bytes());
        self.push(core::str::from_utf8(&tmp[..n]).unwrap_or("0"));
    }
    pub(crate) fn num(&mut self, v: u32) {
        let mut b = [0u8; 12];
        let n = codigo_g::trayectoria::escribir_entero(v, &mut b);
        self.push(core::str::from_utf8(&b[..n]).unwrap_or("0"));
    }
    pub(crate) fn par(&mut self, clave: &str, valor: &str) {
        self.push(clave);
        self.push(" = ");
        self.push(valor);
    }
    fn par_q(&mut self, clave: &str, v: Q64) {
        let mut b = [0u8; 48];
        let t = v.escribir_corto(4, &mut b);
        let mut tmp = [0u8; 48];
        let n = t.len();
        tmp[..n].copy_from_slice(t.as_bytes());
        self.par(clave, core::str::from_utf8(&tmp[..n]).unwrap_or("0"));
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;

    fn texto(b: &Biblioteca) -> String {
        let mut s = String::new();
        b.escribir(|l| s.push_str(core::str::from_utf8(l).unwrap()));
        s
    }

    #[test]
    fn de_fabrica_ida_y_vuelta() {
        let b = Biblioteca::de_fabrica();
        assert_eq!(b.len(), 10, "cinco de fresar y cinco de torno");
        assert!(texto(&b).contains("[T31]\nnombre = Buril de cilindrar R0,4\ntipo = torno\n"));
        assert!(texto(&b).contains("plaquita_torno = 55 93\n"), "{}", texto(&b));
        assert_eq!(b.ficha_activa().unwrap().herramienta.nombre.como_str(), "Fresa plana 6");
        let t = texto(&b);
        assert!(t.contains("[T4]\nnombre = Broca 5\ntipo = broca\ndiametro = 5\n"), "{t}");
        assert!(t.contains("punta = conica\npunta_angulo = 118\npunta_largo = 1.5\n"), "{t}");
        let leida = Biblioteca::leer(t.as_bytes()).unwrap();
        assert_eq!(leida, b, "escribir y leer da lo mismo");
    }

    #[test]
    fn los_datos_por_material() {
        let mut b = Biblioteca::de_fabrica();
        // La madera: la ficha de siempre (12 000 rpm, 800 de avance).
        let madera = b.buscar_para(1, GrupoMaterial::Madera).unwrap();
        assert_eq!((madera.corte.rpm, madera.corte.avance), (12_000, Q64::de_entero(800)));
        assert!(b.tiene_datos_para(1, GrupoMaterial::Madera) && b.tiene_datos_para(1, GrupoMaterial::Acero));
        // El acero: vc 100 en Ø6 = 5305 rpm; fz 0,025 × 2 filos = 265,25 de avance; paso 1,5; la
        // bajada sigue siendo un cuarto del avance.
        let acero = b.buscar_para(1, GrupoMaterial::Acero).unwrap();
        assert_eq!(acero.corte.rpm, 5305);
        let avance = Q64::de_fraccion(25, 1000).mul(q(2)).mul(q(5305));
        assert_eq!(acero.corte.avance, avance);
        assert!((avance - Q64::de_fraccion(26525, 100)).abs() < Q64::de_fraccion(1, 1_000_000));
        assert_eq!(acero.corte.paso_z, Q64::de_fraccion(3, 2));
        assert_eq!(acero.corte.avance_z, q(200).mul(avance).dividir(q(800)).unwrap());
        // El aluminio va mucho más rápido.
        assert!(b.buscar_para(1, GrupoMaterial::Aluminio).unwrap().corte.rpm > 15_000);
        // La de roscar del torno no tiene datos de metal: va la de siempre.
        assert!(!b.tiene_datos_para(34, GrupoMaterial::Acero));
        assert_eq!(b.buscar_para(34, GrupoMaterial::Acero), b.buscar(34).copied());
        // Las rpm de fábrica no pasan de 24 000.
        for f in b.iter() {
            for (g, _, _) in GRUPOS {
                assert!(b.buscar_para(f.numero_t, g).unwrap().corte.rpm <= 24_000, "T{} {}", f.numero_t, g.clave());
            }
        }
        // Al archivo y de vuelta.
        let t = texto(&b);
        assert!(t.contains("corte.acero = 100 0.025 1.5
"), "{t}");
        assert_eq!(Biblioteca::leer(t.as_bytes()).unwrap(), b);
        // Con «-»: solo el paso, el resto como en la ficha.
        let l = Biblioteca::leer(b"[T1]\nnombre = F\ncorte.aluminio = - - 2,5\n").unwrap();
        let c = l.corte_de(1, GrupoMaterial::Aluminio).unwrap();
        assert_eq!((c.vc, c.fz, c.paso_z), (None, None, Some(Q64::de_fraccion(5, 2))));
        assert_eq!(l.buscar_para(1, GrupoMaterial::Aluminio).unwrap().corte.avance, l.buscar(1).unwrap().corte.avance);
        // Errores: la madera no va (es la ficha), un grupo que no existe, valores de menos o de más.
        let e = |t: &[u8]| Biblioteca::leer(t).unwrap_err().tipo;
        assert_eq!(e(b"[T1]\nnombre = F\ncorte.madera = 1 1 1\n"), TipoErrorBiblioteca::ClaveDesconocida);
        assert_eq!(e(b"[T1]\nnombre = F\ncorte.vidrio = 1 1 1\n"), TipoErrorBiblioteca::ClaveDesconocida);
        assert_eq!(e(b"[T1]\nnombre = F\ncorte.acero = 1 1\n"), TipoErrorBiblioteca::ValorInvalido);
        assert_eq!(e(b"[T1]\nnombre = F\ncorte.acero = 1 1 1 1\n"), TipoErrorBiblioteca::ValorInvalido);
        assert_eq!(e(b"[T1]\nnombre = F\ncorte.acero = 0 1 1\n"), TipoErrorBiblioteca::ValorInvalido);
        // Siguen a la herramienta si cambia de número; se van con ella.
        let f = Ficha { numero_t: 9, ..*b.buscar(1).unwrap() };
        b.reemplazar(1, f).unwrap();
        assert!(b.corte_de(9, GrupoMaterial::Acero).is_some() && b.corte_de(1, GrupoMaterial::Acero).is_none());
        assert!(b.quitar(9));
        assert_eq!(b.cortes_de(9).count(), 0);
        // Sin ningún dato, se quita; de una que no está, error.
        b.poner_corte(CorteMaterial::nuevo(2, GrupoMaterial::Acero, None, None, None)).unwrap();
        assert!(b.corte_de(2, GrupoMaterial::Acero).is_none());
        assert_eq!(b.poner_corte(CorteMaterial::nuevo(77, GrupoMaterial::Acero, Some(q(1)), None, None)), Err(TipoErrorBiblioteca::ValorInvalido));
    }

    #[test]
    fn lee_con_comentarios_coma_decimal_y_orden() {
        let t = "# taller\nactiva = 7\n\n[T7]\nnombre = Fresa (larga) 4\ndiametro = 4,5 # coma\nlargo_corte = 30\n\n[T2]\nnombre = Broca\ntipo = broca\ndiametro = 3\npunta = conica\npunta_angulo = 118\npunta_largo = 0,8\ncorte_lateral = no\n";
        let b = Biblioteca::leer(t.as_bytes()).unwrap();
        assert_eq!(b.len(), 2);
        assert_eq!(b.en(0).unwrap().numero_t, 2, "ordenada por T");
        assert_eq!(b.buscar(7).unwrap().herramienta.diametro, Q64::de_fraccion(9, 2));
        assert_eq!(b.ficha_activa().unwrap().numero_t, 7);
    }

    #[test]
    fn errores_con_linea() {
        let e = Biblioteca::leer(b"[T1]\nnombre = A\nnombre_raro = 3\n").unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 3, tipo: TipoErrorBiblioteca::ClaveDesconocida });
        let e = Biblioteca::leer(b"diametro = 3\n").unwrap_err();
        assert_eq!(e.tipo, TipoErrorBiblioteca::FueraDeHerramienta);
        let e = Biblioteca::leer(b"[T1]\nnombre = A\n[T1]\nnombre = B\n").unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 3, tipo: TipoErrorBiblioteca::TRepetido(1) });
        // Ficha inconsistente: se avisa en la línea del encabezado.
        let e = Biblioteca::leer(b"[T5]\nnombre = Bola\npunta = esferica\npunta_radio = 9\n").unwrap_err();
        assert_eq!(e.linea, 1);
        assert!(matches!(e.tipo, TipoErrorBiblioteca::Ficha { t: 5, .. }));
        extern crate std;
        assert_eq!(std::format!("{e}"), "herramientas, línea 1: T5: herramienta: el radio de la punta esférica no puede superar el radio de la herramienta");
    }

    #[test]
    fn vc_y_fz_dan_las_rpm_y_el_avance() {
        // Ø6, Vc 226 m/min: 226000 / (π · 6) = 11989,6 → 11990 rpm; fz 0,033 · 2 filos.
        let t = "[T1]\nnombre = Fresa 6\ndiametro = 6\nrpm = 1\navance = 1\nfilos = 2\nvc = 226\nfz = 0,033\ncomentario = metal duro, 2 filos\n";
        let b = Biblioteca::leer(t.as_bytes()).unwrap();
        let f = b.buscar(1).unwrap();
        assert_eq!(f.corte.rpm, 11_990);
        assert_eq!(f.corte.avance, Q64::de_fraccion(33, 1000).mul(Q64::de_entero(2 * 11_990)));
        assert_eq!(f.comentario.como_str(), "metal duro, 2 filos");
        // Ida y vuelta: se escriben Vc, fz y el comentario (y las rpm ya calculadas).
        let escrito = texto(&b);
        assert!(escrito.contains("rpm = 11990\n") && escrito.contains("filos = 2\nvc = 226\nfz = 0.033\ncomentario = metal duro, 2 filos\n"), "{escrito}");
        assert_eq!(Biblioteca::leer(escrito.as_bytes()).unwrap(), b);
        // Sin Vc ni fz, quedan los escritos; con el diámetro cambiado, las rpm se recalculan.
        let mut b2 = Biblioteca::de_fabrica();
        assert_eq!(b2.buscar(1).unwrap().corte.rpm, 12_000);
        let mut g = *f;
        g.herramienta.diametro = Q64::de_entero(12);
        b2.reemplazar(1, g).unwrap();
        assert_eq!(b2.buscar(1).unwrap().corte.rpm, 5_995);
        // Lo que no sirve se dice.
        for (malo, error) in [("filos = 0", ErrorFicha::Filos), ("vc = 0", ErrorFicha::Vc), ("fz = -1", ErrorFicha::Fz)] {
            let t = std::format!("[T1]\nnombre = A\n{malo}\n");
            let e = Biblioteca::leer(t.as_bytes()).unwrap_err();
            assert_eq!(e.tipo, TipoErrorBiblioteca::Ficha { t: 1, error }, "{malo}");
        }
    }

    #[test]
    fn material_y_portaherramientas() {
        let t = "[T1]\nnombre = Fresa 6\ndiametro = 6\nmaterial = hss\nporta.diametro = 25\nporta.largo = 40\nporta.voladizo = 30,5\n";
        let b = Biblioteca::leer(t.as_bytes()).unwrap();
        let f = b.buscar(1).unwrap();
        assert_eq!(f.material, MaterialHerramienta::Hss);
        assert_eq!(f.porta, Some(Porta { diametro: q(25), largo: q(40), voladizo: Q64::de_fraccion(61, 2) }));
        let escrito = texto(&b);
        assert!(escrito.contains("material = hss\nporta.diametro = 25\nporta.largo = 40\nporta.voladizo = 30.5\n"), "{escrito}");
        assert_eq!(Biblioteca::leer(escrito.as_bytes()).unwrap(), b, "ida y vuelta");
        // Sin ellos (los archivos de antes), no se escriben y valen lo de siempre.
        let fabrica = texto(&Biblioteca::de_fabrica());
        assert!(!fabrica.contains("material") && !fabrica.contains("porta"), "{fabrica}");
        assert_eq!(Biblioteca::de_fabrica().buscar(1).unwrap().material, MaterialHerramienta::SinDato);
        // Un porta a medias o un material que no existe se dicen.
        let e = Biblioteca::leer(b"[T1]\nnombre = A\nporta.diametro = 25\n").unwrap_err();
        assert_eq!(e.tipo, TipoErrorBiblioteca::Ficha { t: 1, error: ErrorFicha::Porta });
        let e = Biblioteca::leer(b"[T1]\nnombre = A\nporta.diametro = 25\nporta.largo = 0\nporta.voladizo = 3\n").unwrap_err();
        assert_eq!(e.tipo, TipoErrorBiblioteca::Ficha { t: 1, error: ErrorFicha::Porta });
        let e = Biblioteca::leer(b"[T1]\nnombre = A\nmaterial = madera\n").unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 3, tipo: TipoErrorBiblioteca::ValorInvalido });
    }

    #[test]
    fn el_cuerpo_la_helice_el_recubrimiento_y_las_plaquitas() {
        let t = "[T1]\nnombre = Fresa 8\ndiametro = 8\nlargo_corte = 20\nlargo_total = 60\nvastago = 8\nhelice = compresion 30\nrecubrimiento = tialn\n\
                 [T2]\nnombre = Planeadora 50\ndiametro = 50\nlargo_corte = 6\nplaquitas = 5 redonda 45\n\
                 [T3]\nnombre = Sierra 200\ntipo = sierra\ndiametro = 200\nlargo_corte = 3,2\nfilos = 48\nbrida = 60\nhelice = recta\n";
        let b = Biblioteca::leer(t.as_bytes()).unwrap();
        let f = b.buscar(1).unwrap();
        assert_eq!(f.cuerpo, Some(Cuerpo { largo_total: q(60), diametro_vastago: q(8) }));
        assert_eq!(f.helice, Some(Helice { sentido: SentidoHelice::Compresion, angulo: q(30) }));
        assert_eq!(f.recubrimiento, Recubrimiento::TiAlN);
        assert_eq!(b.perfil_de(f).largo(), q(60), "el perfil sale de la ficha, con su cuerpo");
        assert_eq!(b.buscar(2).unwrap().plaquitas, Some(Plaquitas { cantidad: 5, forma: crate::perfil::FormaPlaquita::Redonda, angulo_ataque: q(45) }));
        let sierra = b.buscar(3).unwrap();
        assert_eq!((sierra.brida, sierra.corte.filos, sierra.helice.unwrap().sentido), (Some(q(60)), 48, SentidoHelice::Recta));
        let escrito = texto(&b);
        assert!(escrito.contains("largo_total = 60\nvastago = 8\nhelice = compresion 30\nrecubrimiento = tialn\n"), "{escrito}");
        assert_eq!(Biblioteca::leer(escrito.as_bytes()).unwrap(), b, "ida y vuelta");
        let fabrica = texto(&Biblioteca::de_fabrica());
        assert!(!fabrica.contains("helice") && !fabrica.contains("tramo"), "lo de antes no cambia: {fabrica}");
        // Lo que no se puede, con su motivo.
        for (malo, error) in [
            ("largo_total = 10\nvastago = 6\n", ErrorFicha::Cuerpo),
            ("largo_total = 60\n", ErrorFicha::Cuerpo),
            ("helice = arriba 95\n", ErrorFicha::Helice),
            ("helice = arriba\n", ErrorFicha::Helice),
            ("plaquitas = 0 redonda 45\n", ErrorFicha::Plaquitas),
            ("brida = 9\n", ErrorFicha::Brida),
            ("plaquita_torno = 100 90\n", ErrorFicha::PlaquitaTorno),
        ] {
            let t = std::format!("[T1]\nnombre = A\ndiametro = 8\nlargo_corte = 20\n{malo}");
            let e = Biblioteca::leer(t.as_bytes()).unwrap_err();
            assert_eq!(e.tipo, TipoErrorBiblioteca::Ficha { t: 1, error }, "{malo}");
        }
        let e = Biblioteca::leer(b"[T1]\nnombre = A\nrecubrimiento = oro\n").unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 3, tipo: TipoErrorBiblioteca::ValorInvalido });
    }

    #[test]
    fn lo_que_ocupa() {
        std::eprintln!("una ficha ocupa {} bytes; la biblioteca, {}", core::mem::size_of::<Ficha>(), core::mem::size_of::<Biblioteca>());
    }

    #[test]
    fn la_moldurera_con_su_perfil_escrito() {
        let t = "[T7]\nnombre = Media caña R6\ntipo = fresa\nperfil.punta = 6,35\n\
                 tramo = rodamiento 5 6,35\ntramo = cuerpo 0 16\ntramo = filo 6 10 arco 6 concavo\ntramo = filo 2 10\n\
                 tramo = cuerpo 0 4\ntramo = vastago 32 4\n";
        let b = Biblioteca::leer(t.as_bytes()).unwrap();
        let f = b.buscar(7).unwrap();
        // El diámetro y el largo de corte salen del perfil.
        assert_eq!((f.herramienta.diametro, f.herramienta.longitud_corte), (q(32), q(13)));
        let p = b.perfil_de(f);
        assert_eq!(p.tramos().len(), 6);
        assert_eq!(p.largo(), q(45));
        let escrito = texto(&b);
        assert!(escrito.contains("perfil.punta = 6.35\ntramo = rodamiento 5 6.35\ntramo = cuerpo 0 16\ntramo = filo 6 10 arco 6 concavo\n"), "{escrito}");
        assert_eq!(Biblioteca::leer(escrito.as_bytes()).unwrap(), b, "ida y vuelta");
        // Editada a mano con otro diámetro: no es la del perfil, y no se acepta.
        let mut otra = *f;
        otra.herramienta.diametro = q(30);
        let mut b2 = b.clone();
        assert_eq!(b2.reemplazar(7, otra), Err(TipoErrorBiblioteca::Ficha { t: 7, error: ErrorFicha::PerfilDistinto }));
        // Duplicada, las dos nombran el mismo perfil; borrar una no se lo saca a la otra.
        let mut copia = *f;
        copia.numero_t = 8;
        b2.agregar(copia).unwrap();
        assert!(b2.quitar(7));
        assert_eq!(b2.perfil_de(b2.buscar(8).unwrap()).tramos().len(), 6, "sigue el de la otra");
        // Sacarle el perfil: vuelve al que sale de la ficha, y el lugar queda libre.
        b2.quitar_perfil(8);
        assert_eq!(b2.perfil_de(b2.buscar(8).unwrap()).tramos().len(), 1, "una plana de su diámetro");
        assert_eq!(b2.perfiles.iter().flatten().count(), 0);
        // Los lugares se acaban.
        let mut b3 = Biblioteca::vacia();
        for t in 1..=MAX_PERFILES as u32 + 1 {
            b3.agregar(Ficha::nueva(t, b.buscar(7).unwrap().herramienta)).unwrap();
            let r = b3.poner_perfil(t, p);
            assert_eq!(r.is_ok(), t as usize <= MAX_PERFILES, "T{t}");
        }
        // Un arco imposible, una parte que no existe, demasiados tramos.
        let e = Biblioteca::leer(b"[T1]\nnombre = A\ntramo = filo 1 10 arco 2 convexo\n").unwrap_err();
        assert_eq!(e.tipo, TipoErrorBiblioteca::Ficha { t: 1, error: ErrorFicha::Perfil(ErrorPerfil::ArcoImposible) });
        let e = Biblioteca::leer(b"[T1]\nnombre = A\ntramo = mango 1 1\n").unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 3, tipo: TipoErrorBiblioteca::ValorInvalido });
        let mut t = std::string::String::from("[T1]\nnombre = A\n");
        for _ in 0..13 {
            t.push_str("tramo = filo 1 1\n");
        }
        let e = Biblioteca::leer(t.as_bytes()).unwrap_err();
        assert_eq!(e, ErrorBiblioteca { linea: 15, tipo: TipoErrorBiblioteca::TramosDeMas });
    }

    #[test]
    fn el_filtro_deja_pasar_lo_pedido() {
        let mut b = Biblioteca::de_fabrica();
        let mut f = *b.buscar(2).unwrap();
        f.material = MaterialHerramienta::MetalDuro;
        b.reemplazar(2, f).unwrap();
        let pasan = |filtro: Filtro| b.iter().filter(|f| filtro.deja(f)).map(|f| f.numero_t).collect::<std::vec::Vec<_>>();
        assert!(Filtro::default().vacio());
        assert_eq!(pasan(Filtro::default()), [1, 2, 3, 4, 5, 31, 32, 33, 34, 35], "sin nada puesto, todas");
        assert_eq!(pasan(Filtro { tipo: Some(TipoHerramienta::Fresa), ..Filtro::default() }), [1, 2, 3]);
        assert_eq!(pasan(Filtro { punta: Some(ClasePunta::Esferica), ..Filtro::default() }), [3, 31, 33], "la bola y las plaquitas con su radio de punta");
        assert_eq!(pasan(Filtro { punta: Some(ClasePunta::Conica), ..Filtro::default() }), [4, 5, 34, 35], "las brocas, el grabador y la de roscar");
        assert_eq!(pasan(Filtro { material: Some(MaterialHerramienta::MetalDuro), ..Filtro::default() }), [2]);
        // El diámetro, con los bordes incluidos: de 5 a 6 entran la broca de 5 y las de 6.
        assert_eq!(pasan(Filtro { desde: Some(q(5)), hasta: Some(q(6)), ..Filtro::default() }), [1, 3, 4, 5, 34]);
        assert_eq!(pasan(Filtro { hasta: Some(q(3)), ..Filtro::default() }), [2, 32], "la fresa de 3 y la cuchilla de 3");
        // Juntos: fresas de 6 o más.
        assert_eq!(pasan(Filtro { tipo: Some(TipoHerramienta::Fresa), desde: Some(q(6)), ..Filtro::default() }), [1, 3]);
        assert_eq!(pasan(Filtro { desde: Some(q(7)), ..Filtro::default() }), [31, 33, 35], "la plaquita (su círculo de 12,7), la barra de 8 y la mecha de 12");
        assert_eq!(pasan(Filtro { desde: Some(q(13)), ..Filtro::default() }), [] as [u32; 0]);
    }

    #[test]
    fn editar_la_biblioteca() {
        let mut b = Biblioteca::de_fabrica();
        assert_eq!(b.t_libre(), 6);
        let mut f = *b.buscar(1).unwrap();
        f.numero_t = 10;
        b.reemplazar(1, f).unwrap();
        assert_eq!(b.activa, Some(10), "la activa sigue a su herramienta");
        assert_eq!(b.en(4).unwrap().numero_t, 10, "en su lugar por número, antes de las de torno");
        assert_eq!(b.reemplazar(10, Ficha { numero_t: 2, ..f }), Err(TipoErrorBiblioteca::TRepetido(2)));
        assert!(b.quitar(10));
        assert_eq!(b.activa, None);
        let mala = Ficha { corte: DatosCorte { rpm: 0, ..DatosCorte::default() }, ..f };
        assert!(matches!(b.agregar(mala), Err(TipoErrorBiblioteca::Ficha { error: ErrorFicha::Rpm, .. })));
    }
}
