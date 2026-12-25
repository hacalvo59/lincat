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
//! ```
//!
//! Con `vc` las rpm se calculan (rpm = vc · 1000 / (π · Ø)); con `fz`, el avance (avance =
//! fz · filos · rpm). Sin ellos, rpm y avance son los escritos. No hay topes ni avisos: son
//! datos del taller y los usa quien maquina. El portaherramientas sirve para ver choques en el
//! simulador; el material de la herramienta y el [`Filtro`], para buscarla en la lista.
//!
//! Registros fijos, Q64.64, sin alloc. Los decimales aceptan coma o punto.

use crate::herramienta::{CorteLateral, Entrada, ErrorHerramienta, Herramienta, TipoHerramienta, TipoPunta};
use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::Q64;

pub const MAX_HERRAMIENTAS: usize = 64;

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
}

impl Ficha {
    pub fn nueva(numero_t: u32, herramienta: Herramienta) -> Self {
        Self { numero_t, herramienta, corte: DatosCorte::default(), corrector_h: numero_t, corrector_d: numero_t, comentario: Nombre::nuevo(""), material: MaterialHerramienta::SinDato, porta: None }
    }

    /// La ficha con sus rpm y su avance puestos desde Vc y fz (si los tiene).
    pub fn calculada(mut self) -> Self {
        self.corte.calcular(self.herramienta.diametro);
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
            TipoErrorBiblioteca::Ficha { t, error } => write!(f, "T{t}: {error}"),
        }
    }
}

/// Las herramientas del taller y cuál está montada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Biblioteca {
    fichas: [Option<Ficha>; MAX_HERRAMIENTAS],
    n: usize,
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
        Self { fichas: [None; MAX_HERRAMIENTAS], n: 0, activa: None }
    }

    /// Biblioteca inicial con herramientas típicas de router/fresadora.
    pub fn de_fabrica() -> Self {
        let mut b = Self::vacia();
        let fresa = Herramienta::nueva("Fresa plana 6", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Helicoidal);
        let fresa3 = Herramienta::nueva("Fresa plana 3", TipoHerramienta::Fresa, q(3), q(12), TipoPunta::Plana, CorteLateral::Si, Entrada::Rampa);
        let bola = Herramienta::nueva("Fresa esférica 6", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Esferica { radio: q(3) }, CorteLateral::Si, Entrada::Rampa);
        let broca = Herramienta::nueva("Broca 5", TipoHerramienta::Broca, q(5), q(40), TipoPunta::Pasante { angulo: q(118), longitud: Q64::de_fraccion(3, 2) }, CorteLateral::No, Entrada::Directa);
        let v = Herramienta::nueva("Grabador V 90°", TipoHerramienta::Grabador, q(6), q(6), TipoPunta::Pasante { angulo: q(90), longitud: q(3) }, CorteLateral::Si, Entrada::Directa);
        for (t, h, corte) in [
            (1, fresa, DatosCorte::default()),
            (2, fresa3, DatosCorte { avance: q(600), avance_z: q(150), rpm: 18_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
            (3, bola, DatosCorte { avance: q(700), avance_z: q(150), rpm: 15_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
            (4, broca, DatosCorte { avance: q(300), avance_z: q(120), rpm: 3_000, paso_z: q(2), ..DatosCorte::default() }),
            (5, v, DatosCorte { avance: q(500), avance_z: q(100), rpm: 18_000, paso_z: Q64::de_fraccion(1, 2), ..DatosCorte::default() }),
        ] {
            let _ = b.agregar(Ficha { corte, ..Ficha::nueva(t, h) });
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
        if f.numero_t != t && self.buscar(f.numero_t).is_some() {
            return Err(TipoErrorBiblioteca::TRepetido(f.numero_t));
        }
        let Some(i) = self.posicion(t) else { return self.agregar(f) };
        self.fichas[i] = Some(f);
        if self.activa == Some(t) {
            self.activa = Some(f.numero_t);
        }
        self.ordenar();
        Ok(())
    }

    pub fn quitar(&mut self, t: u32) -> bool {
        let Some(i) = self.posicion(t) else { return false };
        self.fichas.copy_within(i + 1..self.n, i);
        self.n -= 1;
        self.fichas[self.n] = None;
        if self.activa == Some(t) {
            self.activa = None;
        }
        true
    }

    // ── Archivo ──────────────────────────────────────────────────────

    /// Lee el archivo de texto.
    pub fn leer(texto: &[u8]) -> Result<Biblioteca, ErrorBiblioteca> {
        let mut b = Biblioteca::vacia();
        let texto = core::str::from_utf8(texto).map_err(|_| ErrorBiblioteca { linea: 1, tipo: TipoErrorBiblioteca::Sintaxis })?;
        let mut actual: Option<(Ficha, u32)> = None; // (ficha en armado, línea del encabezado)
        let mut activa: Option<u32> = None;
        let cerrar = |b: &mut Biblioteca, actual: &mut Option<(Ficha, u32)>| -> Result<(), ErrorBiblioteca> {
            if let Some((f, linea)) = actual.take() {
                b.agregar(f).map_err(|tipo| ErrorBiblioteca { linea, tipo })?;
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
                cerrar(&mut b, &mut actual)?;
                let t: u32 = t.trim().parse().map_err(|_| error(TipoErrorBiblioteca::ValorInvalido))?;
                let base = Herramienta::nueva("", TipoHerramienta::Fresa, q(6), q(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa);
                actual = Some((Ficha::nueva(t, base), n));
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else { return Err(error(TipoErrorBiblioteca::Sintaxis)) };
            let (clave, valor) = (clave.trim(), valor.trim());
            if clave == "activa" {
                activa = Some(valor.parse().map_err(|_| error(TipoErrorBiblioteca::ValorInvalido))?);
                continue;
            }
            let Some((f, _)) = actual.as_mut() else { return Err(error(TipoErrorBiblioteca::FueraDeHerramienta)) };
            aplicar(f, clave, valor).map_err(error)?;
        }
        cerrar(&mut b, &mut actual)?;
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
pub const TIPOS: [(TipoHerramienta, &str); 8] = [
    (TipoHerramienta::Fresa, "fresa"),
    (TipoHerramienta::Broca, "broca"),
    (TipoHerramienta::Sierra, "sierra"),
    (TipoHerramienta::Agregado, "agregado"),
    (TipoHerramienta::Macho, "macho"),
    (TipoHerramienta::Mandrinador, "mandrinador"),
    (TipoHerramienta::Avellanador, "avellanador"),
    (TipoHerramienta::Grabador, "grabador"),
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

fn aplicar(f: &mut Ficha, clave: &str, v: &str) -> Result<(), TipoErrorBiblioteca> {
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
        assert_eq!(b.len(), 5);
        assert_eq!(b.ficha_activa().unwrap().herramienta.nombre.como_str(), "Fresa plana 6");
        let t = texto(&b);
        assert!(t.contains("[T4]\nnombre = Broca 5\ntipo = broca\ndiametro = 5\n"), "{t}");
        assert!(t.contains("punta = conica\npunta_angulo = 118\npunta_largo = 1.5\n"), "{t}");
        let leida = Biblioteca::leer(t.as_bytes()).unwrap();
        assert_eq!(leida, b, "escribir y leer da lo mismo");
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
    fn el_filtro_deja_pasar_lo_pedido() {
        let mut b = Biblioteca::de_fabrica();
        let mut f = *b.buscar(2).unwrap();
        f.material = MaterialHerramienta::MetalDuro;
        b.reemplazar(2, f).unwrap();
        let pasan = |filtro: Filtro| b.iter().filter(|f| filtro.deja(f)).map(|f| f.numero_t).collect::<std::vec::Vec<_>>();
        assert!(Filtro::default().vacio());
        assert_eq!(pasan(Filtro::default()), [1, 2, 3, 4, 5], "sin nada puesto, todas");
        assert_eq!(pasan(Filtro { tipo: Some(TipoHerramienta::Fresa), ..Filtro::default() }), [1, 2, 3]);
        assert_eq!(pasan(Filtro { punta: Some(ClasePunta::Esferica), ..Filtro::default() }), [3]);
        assert_eq!(pasan(Filtro { punta: Some(ClasePunta::Conica), ..Filtro::default() }), [4, 5]);
        assert_eq!(pasan(Filtro { material: Some(MaterialHerramienta::MetalDuro), ..Filtro::default() }), [2]);
        // El diámetro, con los bordes incluidos: de 5 a 6 entran la broca de 5 y las de 6.
        assert_eq!(pasan(Filtro { desde: Some(q(5)), hasta: Some(q(6)), ..Filtro::default() }), [1, 3, 4, 5]);
        assert_eq!(pasan(Filtro { hasta: Some(q(3)), ..Filtro::default() }), [2]);
        // Juntos: fresas de 6 o más.
        assert_eq!(pasan(Filtro { tipo: Some(TipoHerramienta::Fresa), desde: Some(q(6)), ..Filtro::default() }), [1, 3]);
        assert_eq!(pasan(Filtro { desde: Some(q(7)), ..Filtro::default() }), [] as [u32; 0]);
    }

    #[test]
    fn editar_la_biblioteca() {
        let mut b = Biblioteca::de_fabrica();
        assert_eq!(b.t_libre(), 6);
        let mut f = *b.buscar(1).unwrap();
        f.numero_t = 10;
        b.reemplazar(1, f).unwrap();
        assert_eq!(b.activa, Some(10), "la activa sigue a su herramienta");
        assert_eq!(b.en(b.len() - 1).unwrap().numero_t, 10);
        assert_eq!(b.reemplazar(10, Ficha { numero_t: 2, ..f }), Err(TipoErrorBiblioteca::TRepetido(2)));
        assert!(b.quitar(10));
        assert_eq!(b.activa, None);
        let mala = Ficha { corte: DatosCorte { rpm: 0, ..DatosCorte::default() }, ..f };
        assert!(matches!(b.agregar(mala), Err(TipoErrorBiblioteca::Ficha { error: ErrorFicha::Rpm, .. })));
    }
}
