//! Las máquinas del taller: su clase (fresadora, router o pantógrafo, torno), sus ejes y su
//! cinemática, sus puestos de herramienta (el T de la biblioteca, hacia dónde apunta y su
//! distancia al husillo), sus grupos de cabezales y sus zonas de seguridad. Registros fijos,
//! Q64.64, sin alloc. Ángulos en grados, cotas en mm.
//!
//! **La máquina no guarda herramientas:** un puesto nombra un T de la biblioteca del taller
//! (`herramientas.conf`); los datos de la herramienta viven ahí una sola vez.
//!
//! **Qué caras alcanza** ([`Maquina::alcanza`]): el CAM entrega la intención por caras y le
//! pregunta a la máquina si puede maquinar una cara sin dar vuelta la pieza, y con qué: el
//! husillo de arriba, un puesto horizontal (las mechas del bloque de perforado) o el cabezal
//! (o la mesa) que se inclina. Cómo se mueven los ejes para lograrlo lo resuelve el CNC.
//!
//! El archivo `maquinas.conf` (se lee y se escribe; `#` comenta):
//!
//! ```text
//! [Router del taller]
//! clase = router                 # fresadora | router (o pantografo) | torno
//! cinematica = tres_ejes         # tres_ejes | cabezal_ab | mesa_ab | mixta
//! cambio = automatico            # ninguno | manual | automatico | cabezal_fijo
//! eje = X 0 2800                 # eje lineal y su recorrido (optativo)
//! eje = Y 0 1300
//! eje = Z -150 0
//! eje = A Z 0 360 cabezal continuo   # rotativo: eje, gira alrededor de, recorrido, cabezal | mesa
//! eje = B X -90 90 cabezal
//! puesto = 21 +x 0 -32 -50       # T, hacia dónde apunta (vertical | +x | -x | +y | -y | sierra Á),
//!                                # y su distancia al husillo en X Y Z
//! grupo = Perforado simultaneo 1 2 3     # nombre, simultaneo | individual, los T
//! zona = Grampas 0 0 -20 100 1300 0      # nombre, esquina mínima y máxima
//! ```

use fijos::lista::ListaFija;
use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::{Caja3, Punto3, Q64};

// ── Capacidades fijas ────────────────────────────────────────────────

pub const MAX_EJES: usize = 9;
pub const MAX_PUESTOS: usize = 64;
/// Lugares del almacén de herramientas, como mucho (el T más alto que entra).
pub const MAX_ALMACEN: u32 = 200;
pub const MAX_GRUPOS: usize = 8;
pub const MAX_PUESTOS_GRUPO: usize = 16;
pub const MAX_ZONAS: usize = 16;
/// Las máquinas de un taller.
pub const MAX_MAQUINAS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CambioHerramienta {
    Ninguno,
    Manual,
    Automatico,
    CabezalFijo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EjeMaquina {
    X,
    Y,
    Z,
    A,
    B,
    C,
    U,
    V,
    W,
}

impl EjeMaquina {
    pub const fn letra(self) -> char {
        match self {
            EjeMaquina::X => 'X',
            EjeMaquina::Y => 'Y',
            EjeMaquina::Z => 'Z',
            EjeMaquina::A => 'A',
            EjeMaquina::B => 'B',
            EjeMaquina::C => 'C',
            EjeMaquina::U => 'U',
            EjeMaquina::V => 'V',
            EjeMaquina::W => 'W',
        }
    }

    pub const fn es_rotativo(self) -> bool {
        matches!(self, EjeMaquina::A | EjeMaquina::B | EjeMaquina::C)
    }

    pub const fn es_cartesiano(self) -> bool {
        matches!(self, EjeMaquina::X | EjeMaquina::Y | EjeMaquina::Z)
    }

    const fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoCinematica {
    TresEjes,
    CabezalAB,
    MesaAB,
    Mixta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MontajeRotativo {
    Cabezal,
    Mesa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangoEje {
    pub minimo: Q64,
    pub maximo: Q64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EjeConfigurado {
    pub eje: EjeMaquina,
    pub rango: Option<RangoEje>,
    pub eje_rotacion: Option<EjeMaquina>,
    pub montaje: Option<MontajeRotativo>,
    pub pivote_en_marco_anterior: Punto3,
    pub continua: bool,
}

impl EjeConfigurado {
    pub const fn nuevo(eje: EjeMaquina) -> Self {
        Self { eje, rango: None, eje_rotacion: None, montaje: None, pivote_en_marco_anterior: Punto3::ORIGEN, continua: false }
    }

    pub const fn con_rango(eje: EjeMaquina, minimo: Q64, maximo: Q64) -> Self {
        Self { rango: Some(RangoEje { minimo, maximo }), ..Self::nuevo(eje) }
    }

    pub const fn rotativo(eje: EjeMaquina, eje_rotacion: EjeMaquina) -> Self {
        Self { eje_rotacion: Some(eje_rotacion), ..Self::nuevo(eje) }
    }

    pub const fn rotativo_con_rango(eje: EjeMaquina, eje_rotacion: EjeMaquina, minimo: Q64, maximo: Q64) -> Self {
        Self { rango: Some(RangoEje { minimo, maximo }), eje_rotacion: Some(eje_rotacion), ..Self::nuevo(eje) }
    }

    pub const fn rotativo_continuo(eje: EjeMaquina, eje_rotacion: EjeMaquina, minimo: Q64, maximo: Q64) -> Self {
        Self { continua: true, ..Self::rotativo_con_rango(eje, eje_rotacion, minimo, maximo) }
    }

    pub const fn con_montaje_y_pivote(mut self, montaje: MontajeRotativo, pivote: Punto3) -> Self {
        self.montaje = Some(montaje);
        self.pivote_en_marco_anterior = pivote;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfiguracionEjes {
    pub ejes: ListaFija<EjeConfigurado, MAX_EJES>,
    pub cinematica: TipoCinematica,
}

impl Default for ConfiguracionEjes {
    fn default() -> Self {
        Self::tres_ejes()
    }
}

impl ConfiguracionEjes {
    pub fn tres_ejes() -> Self {
        Self {
            ejes: ListaFija::de(&[
                EjeConfigurado::nuevo(EjeMaquina::X),
                EjeConfigurado::nuevo(EjeMaquina::Y),
                EjeConfigurado::nuevo(EjeMaquina::Z),
            ]),
            cinematica: TipoCinematica::TresEjes,
        }
    }

    pub fn cinco_ejes_cabezal_ab() -> Self {
        let n = Q64::de_entero;
        Self {
            ejes: ListaFija::de(&[
                EjeConfigurado::nuevo(EjeMaquina::X),
                EjeConfigurado::nuevo(EjeMaquina::Y),
                EjeConfigurado::nuevo(EjeMaquina::Z),
                EjeConfigurado::rotativo_continuo(EjeMaquina::A, EjeMaquina::Z, n(0), n(360))
                    .con_montaje_y_pivote(MontajeRotativo::Cabezal, Punto3::ORIGEN),
                EjeConfigurado::rotativo_con_rango(EjeMaquina::B, EjeMaquina::X, n(-180), n(180))
                    .con_montaje_y_pivote(MontajeRotativo::Cabezal, Punto3::ORIGEN),
            ]),
            cinematica: TipoCinematica::CabezalAB,
        }
    }

    /// Un torno: el eje X (hacia el centro de la pieza) y el Z (a lo largo).
    pub fn torno() -> Self {
        Self {
            ejes: ListaFija::de(&[EjeConfigurado::nuevo(EjeMaquina::X), EjeConfigurado::nuevo(EjeMaquina::Z)]),
            cinematica: TipoCinematica::TresEjes,
        }
    }

    /// Valida con X, Y y Z obligatorios.
    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        self.validar_con(&[EjeMaquina::X, EjeMaquina::Y, EjeMaquina::Z])
    }

    /// Valida con los ejes lineales `requeridos` (un torno pide X y Z).
    pub fn validar_con(&self, requeridos: &[EjeMaquina]) -> Result<(), ErrorMaquina> {
        if self.ejes.esta_vacia() {
            return Err(ErrorMaquina::SinEjes);
        }
        let mut vistos: u16 = 0;
        for c in self.ejes.iter() {
            if vistos & c.eje.bit() != 0 {
                return Err(ErrorMaquina::EjeRepetido(c.eje));
            }
            vistos |= c.eje.bit();
            if let Some(r) = c.rango {
                if r.minimo >= r.maximo {
                    return Err(ErrorMaquina::RangoInvalido(c.eje));
                }
            }
            if let Some(giro) = c.eje_rotacion {
                if !c.eje.es_rotativo() {
                    return Err(ErrorMaquina::NoRotativo(c.eje));
                }
                if !giro.es_cartesiano() {
                    return Err(ErrorMaquina::GiroNoCartesiano(c.eje));
                }
                if c.montaje.is_none() {
                    return Err(ErrorMaquina::SinMontaje(c.eje));
                }
            } else if c.eje.es_rotativo() {
                return Err(ErrorMaquina::RotativoSinGiro(c.eje));
            }
            if c.continua {
                if c.eje_rotacion.is_none() {
                    return Err(ErrorMaquina::ContinuoNoRotativo(c.eje));
                }
                let Some(r) = c.rango else {
                    return Err(ErrorMaquina::ContinuoSinRango(c.eje));
                };
                if r.maximo - r.minimo < Q64::de_entero(360) {
                    return Err(ErrorMaquina::ContinuoMenos360(c.eje));
                }
            }
        }
        for &eje in requeridos {
            if !self.tiene(eje) {
                return Err(ErrorMaquina::FaltaEje(eje));
            }
        }
        let requerido = match self.cinematica {
            TipoCinematica::CabezalAB => Some(MontajeRotativo::Cabezal),
            TipoCinematica::MesaAB => Some(MontajeRotativo::Mesa),
            TipoCinematica::TresEjes | TipoCinematica::Mixta => None,
        };
        if let Some(montaje) = requerido {
            for eje in [EjeMaquina::A, EjeMaquina::B] {
                let Some(c) = self.ejes.iter().find(|c| c.eje == eje) else {
                    return Err(ErrorMaquina::CinematicaRequiereEje(self.cinematica, eje));
                };
                if c.montaje != Some(montaje) {
                    return Err(ErrorMaquina::MontajeIncorrecto(eje, montaje));
                }
            }
        }
        Ok(())
    }

    pub fn tiene(&self, eje: EjeMaquina) -> bool {
        self.ejes.iter().any(|c| c.eje == eje)
    }

    pub fn cantidad(&self) -> usize {
        self.ejes.len()
    }

    pub fn es_multieje(&self) -> bool {
        self.cantidad() > 3
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoGrupo {
    Simultaneo,
    Individual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrupoCabezales {
    pub nombre: Nombre,
    pub puestos: ListaFija<u32, MAX_PUESTOS_GRUPO>,
    pub modo: ModoGrupo,
}

impl GrupoCabezales {
    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        if self.nombre.esta_en_blanco() {
            return Err(ErrorMaquina::GrupoSinNombre);
        }
        if self.puestos.esta_vacia() {
            return Err(ErrorMaquina::GrupoSinPuestos(self.nombre));
        }
        if self.modo == ModoGrupo::Simultaneo && self.puestos.len() < 2 {
            return Err(ErrorMaquina::GrupoSimultaneoUnPuesto(self.nombre));
        }
        for (i, t) in self.puestos.iter().enumerate() {
            if self.puestos.iter().take(i).any(|o| o == t) {
                return Err(ErrorMaquina::GrupoRepiteT(self.nombre, *t));
            }
        }
        Ok(())
    }
}

/// Hacia dónde apunta un sentido horizontal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentido {
    MasX,
    MenosX,
    MasY,
    MenosY,
}

impl Sentido {
    /// La dirección en que apunta la herramienta, en enteros.
    pub const fn vector(self) -> [i8; 3] {
        match self {
            Sentido::MasX => [1, 0, 0],
            Sentido::MenosX => [-1, 0, 0],
            Sentido::MasY => [0, 1, 0],
            Sentido::MenosY => [0, -1, 0],
        }
    }
}

/// Hacia dónde apunta la herramienta de un puesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientacion {
    /// Para abajo, como el husillo.
    Vertical,
    /// Acostada, hacia un lado: una mecha horizontal del bloque de perforado.
    Horizontal(Sentido),
    /// Un disco de sierra en un agregado, girado `angulo` grados alrededor de Z.
    Sierra { angulo: Q64 },
}

/// Un puesto de herramienta de la máquina: qué T de la biblioteca lleva, hacia dónde apunta y
/// dónde está su punta respecto del husillo principal (el CNC le suma esa distancia).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PuestoHerramienta {
    pub numero_t: u32,
    pub orientacion: Orientacion,
    pub desplazamiento: Punto3,
    pub corrector_h: u32,
    pub corrector_d: u32,
}

impl PuestoHerramienta {
    /// Un puesto con sus correctores en el mismo número que el T.
    pub const fn nuevo(numero_t: u32, orientacion: Orientacion, desplazamiento: Punto3) -> Self {
        Self { numero_t, orientacion, desplazamiento, corrector_h: numero_t, corrector_d: numero_t }
    }

    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        if let Orientacion::Sierra { angulo } = self.orientacion {
            if angulo < Q64::CERO || angulo >= Q64::de_entero(180) {
                return Err(ErrorMaquina::AnguloSierra(self.numero_t));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZonaSeguridad {
    pub nombre: Nombre,
    pub limites: Caja3,
}

impl ZonaSeguridad {
    pub const fn nueva(nombre: &str, limites: Caja3) -> Self {
        Self { nombre: Nombre::nuevo(nombre), limites }
    }

    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        if self.nombre.esta_en_blanco() {
            return Err(ErrorMaquina::ZonaSinNombre);
        }
        if !self.limites.es_valida() {
            return Err(ErrorMaquina::ZonaLimites(self.nombre));
        }
        Ok(())
    }
}

/// La clase de máquina. Router y pantógrafo son la misma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    Fresadora,
    Router,
    /// La pieza gira; las herramientas van en la torreta y se mueven solo en X y Z.
    Torno,
}

impl Clase {
    pub const fn nombre(self) -> &'static str {
        match self {
            Clase::Fresadora => "fresadora",
            Clase::Router => "router",
            Clase::Torno => "torno",
        }
    }
}

/// Con qué alcanza la máquina una cara (ver [`Maquina::alcanza`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alcance {
    /// El husillo, para abajo: la cara de arriba.
    Husillo,
    /// Un puesto acostado (su T) que apunta a la cara.
    Puesto(u32),
    /// El cabezal se inclina (y gira, si hace falta) hasta apuntar a la cara.
    Cabezal,
    /// La mesa se inclina hasta poner la cara arriba.
    Mesa,
}

/// Una máquina del taller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maquina {
    pub nombre: Nombre,
    pub clase: Clase,
    pub ejes: ConfiguracionEjes,
    pub cambio: CambioHerramienta,
    /// Lugares del almacén (el carrusel o la cadena del cambio automático): el T es el lugar, del 1
    /// al `almacen`. 0 = sin almacén.
    pub almacen: u32,
    pub puestos: ListaFija<PuestoHerramienta, MAX_PUESTOS>,
    pub grupos: ListaFija<GrupoCabezales, MAX_GRUPOS>,
    pub zonas_seguridad: ListaFija<ZonaSeguridad, MAX_ZONAS>,
}

impl Default for Maquina {
    fn default() -> Self {
        Self::tres_ejes("Fresadora", Clase::Fresadora, CambioHerramienta::Manual)
    }
}

impl Maquina {
    /// Una máquina de tres ejes sin puestos (el husillo solo).
    pub fn tres_ejes(nombre: &str, clase: Clase, cambio: CambioHerramienta) -> Self {
        Self {
            nombre: Nombre::nuevo(nombre),
            clase,
            ejes: if clase == Clase::Torno { ConfiguracionEjes::torno() } else { ConfiguracionEjes::tres_ejes() },
            cambio,
            almacen: 0,
            puestos: ListaFija::nueva(),
            grupos: ListaFija::nueva(),
            zonas_seguridad: ListaFija::nueva(),
        }
    }

    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        if self.nombre.esta_en_blanco() {
            return Err(ErrorMaquina::SinNombre);
        }
        let requeridos: &[EjeMaquina] = if self.clase == Clase::Torno { &[EjeMaquina::X, EjeMaquina::Z] } else { &[EjeMaquina::X, EjeMaquina::Y, EjeMaquina::Z] };
        self.ejes.validar_con(requeridos)?;
        for zona in self.zonas_seguridad.iter() {
            zona.validar()?;
        }
        if self.cambio == CambioHerramienta::Automatico && self.puestos.esta_vacia() && self.almacen == 0 {
            return Err(ErrorMaquina::AutomaticoSinPuestos);
        }
        if self.almacen > MAX_ALMACEN {
            return Err(ErrorMaquina::AlmacenGrande(self.almacen));
        }
        if self.almacen > 0 && self.cambio != CambioHerramienta::Automatico {
            return Err(ErrorMaquina::AlmacenSinCambio);
        }
        for (i, p) in self.puestos.iter().enumerate() {
            p.validar()?;
            if self.puestos.iter().take(i).any(|o| o.numero_t == p.numero_t) {
                return Err(ErrorMaquina::TRepetido(p.numero_t));
            }
        }
        for (gi, g) in self.grupos.iter().enumerate() {
            g.validar()?;
            for t in g.puestos.iter() {
                if self.puesto(*t).is_none() {
                    return Err(ErrorMaquina::GrupoTInexistente(g.nombre, *t));
                }
                if self.grupos.iter().take(gi).any(|o| o.puestos.iter().any(|x| x == t)) {
                    return Err(ErrorMaquina::TEnVariosGrupos(*t));
                }
            }
        }
        Ok(())
    }

    /// Un centro de mecanizado: cambia solo, desde su almacén. Su programa deja preparada la
    /// herramienta siguiente y le pide al control el largo de cada una (G43).
    pub const fn con_almacen(&self) -> bool {
        self.almacen > 0 && matches!(self.cambio, CambioHerramienta::Automatico)
    }

    pub fn puesto(&self, numero_t: u32) -> Option<&PuestoHerramienta> {
        self.puestos.iter().find(|p| p.numero_t == numero_t)
    }

    /// ¿Puede maquinar, sin dar vuelta la pieza, la cara cuya normal hacia afuera es `normal`
    /// (en los ejes de la máquina, con la pieza apoyada en la mesa: arriba es `[0, 0, 1]`)? Dice
    /// con qué, en este orden: el husillo, un puesto acostado, el cabezal o la mesa. La cara de
    /// abajo (apoyada) no se alcanza nunca. Un torno no trabaja por caras: `None`.
    pub fn alcanza(&self, normal: [i8; 3]) -> Option<Alcance> {
        if self.clase == Clase::Torno || normal[2] < 0 {
            return None;
        }
        if normal == [0, 0, 1] {
            return Some(Alcance::Husillo);
        }
        // La herramienta tiene que apuntar contra la cara.
        let contra = [-normal[0], -normal[1], -normal[2]];
        if let Some(p) = self.puestos.iter().find(|p| matches!(p.orientacion, Orientacion::Horizontal(s) if s.vector() == contra)) {
            return Some(Alcance::Puesto(p.numero_t));
        }
        if self.inclina_hasta(MontajeRotativo::Cabezal, contra, 1) {
            return Some(Alcance::Cabezal);
        }
        // La mesa lleva la cara hasta arriba: girar la pieza θ para que la normal llegue a +Z es
        // lo mismo que girar −θ la herramienta hasta apuntar contra la cara.
        if self.inclina_hasta(MontajeRotativo::Mesa, contra, -1) {
            return Some(Alcance::Mesa);
        }
        None
    }

    /// ¿Los ejes rotativos montados en `montaje` llevan la dirección (0, 0, −1) hasta `destino`
    /// (una dirección horizontal)? Se prueban los giros de 90° en 90° dentro de cada recorrido: un
    /// eje que gira alrededor de Z orienta, uno que gira alrededor de X o de Y inclina. `signo` −1:
    /// el eje gira la pieza, no la herramienta (la mesa), y el giro que se le pide es el opuesto.
    fn inclina_hasta(&self, montaje: MontajeRotativo, destino: [i8; 3], signo: i64) -> bool {
        let mut inclina: [Option<&EjeConfigurado>; 2] = [None, None];
        let mut orienta: Option<&EjeConfigurado> = None;
        for c in self.ejes.ejes.iter().filter(|c| c.montaje == Some(montaje)) {
            match c.eje_rotacion {
                Some(EjeMaquina::Z) => orienta = Some(c),
                Some(_) if inclina[0].is_none() => inclina[0] = Some(c),
                Some(_) => inclina[1] = Some(c),
                None => {}
            }
        }
        let cuartos = [0i64, 90, 180, 270, -90, -180, -270];
        for t in inclina.iter().flatten() {
            for &a in &cuartos {
                if a == 0 || !permite(t, signo * a) {
                    continue;
                }
                let d = girar([0, 0, -1], t.eje_rotacion.unwrap_or(EjeMaquina::X), a);
                if d == destino {
                    return true;
                }
                if let Some(o) = orienta {
                    for &b in &cuartos {
                        if permite(o, signo * b) && girar(d, EjeMaquina::Z, b) == destino {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// ¿El recorrido del eje deja girar `grados`? Un eje continuo, o sin recorrido dicho, siempre.
fn permite(c: &EjeConfigurado, grados: i64) -> bool {
    if c.continua {
        return true;
    }
    match c.rango {
        None => true,
        Some(r) => {
            let g = Q64::de_entero(grados);
            r.minimo <= g && g <= r.maximo
        }
    }
}

/// Gira el vector `v` `grados` (múltiplo de 90) alrededor del eje cartesiano `eje`, en enteros.
fn girar(v: [i8; 3], eje: EjeMaquina, grados: i64) -> [i8; 3] {
    let k = grados.rem_euclid(360) / 90;
    let (s, c): (i8, i8) = match k {
        0 => (0, 1),
        1 => (1, 0),
        2 => (0, -1),
        _ => (-1, 0),
    };
    let [x, y, z] = v;
    match eje {
        EjeMaquina::X => [x, c * y - s * z, s * y + c * z],
        EjeMaquina::Y => [c * x + s * z, y, -s * x + c * z],
        _ => [c * x - s * y, s * x + c * y, z],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorMaquina {
    SinEjes,
    EjeRepetido(EjeMaquina),
    RangoInvalido(EjeMaquina),
    NoRotativo(EjeMaquina),
    GiroNoCartesiano(EjeMaquina),
    SinMontaje(EjeMaquina),
    RotativoSinGiro(EjeMaquina),
    ContinuoNoRotativo(EjeMaquina),
    ContinuoSinRango(EjeMaquina),
    ContinuoMenos360(EjeMaquina),
    FaltaEje(EjeMaquina),
    CinematicaRequiereEje(TipoCinematica, EjeMaquina),
    MontajeIncorrecto(EjeMaquina, MontajeRotativo),
    GrupoSinNombre,
    GrupoSinPuestos(Nombre),
    GrupoSimultaneoUnPuesto(Nombre),
    GrupoRepiteT(Nombre, u32),
    AnguloSierra(u32),
    SinNombre,
    ZonaSinNombre,
    ZonaLimites(Nombre),
    AutomaticoSinPuestos,
    /// Más lugares en el almacén que `MAX_ALMACEN`.
    AlmacenGrande(u32),
    /// Un almacén sin el cambio automático.
    AlmacenSinCambio,
    TRepetido(u32),
    GrupoTInexistente(Nombre, u32),
    TEnVariosGrupos(u32),
}

impl fmt::Display for ErrorMaquina {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ErrorMaquina::*;
        f.write_str("máquina: ")?;
        match *self {
            SinEjes => write!(f, "la máquina debe tener al menos un eje"),
            EjeRepetido(e) => write!(f, "el eje {} está repetido", e.letra()),
            RangoInvalido(e) => write!(f, "el rango del eje {} no es válido", e.letra()),
            NoRotativo(e) => write!(f, "el eje {} no es rotativo", e.letra()),
            GiroNoCartesiano(e) => write!(f, "el eje {} debe girar alrededor de X, Y o Z", e.letra()),
            SinMontaje(e) => write!(f, "el eje rotativo {} debe indicar si mueve el cabezal o la mesa", e.letra()),
            RotativoSinGiro(e) => write!(f, "el eje rotativo {} debe indicar su dirección de giro", e.letra()),
            ContinuoNoRotativo(e) => write!(f, "el eje continuo {} debe ser rotativo", e.letra()),
            ContinuoSinRango(e) => write!(f, "el eje continuo {} requiere un rango", e.letra()),
            ContinuoMenos360(e) => write!(f, "el eje continuo {} debe cubrir 360 grados", e.letra()),
            FaltaEje(e) => write!(f, "falta el eje {}", e.letra()),
            CinematicaRequiereEje(c, e) => write!(f, "la cinemática {c:?} requiere el eje {}", e.letra()),
            MontajeIncorrecto(e, m) => write!(f, "el eje {} debe estar montado en {m:?}", e.letra()),
            GrupoSinNombre => write!(f, "el grupo de cabezales debe tener nombre"),
            GrupoSinPuestos(n) => write!(f, "el grupo '{n}' no tiene puestos"),
            GrupoSimultaneoUnPuesto(n) => write!(f, "el grupo simultáneo '{n}' requiere al menos dos puestos"),
            GrupoRepiteT(n, t) => write!(f, "el grupo '{n}' repite el número T{t}"),
            AnguloSierra(t) => write!(f, "T{t}: el ángulo de la sierra debe estar entre 0 y 180 grados"),
            SinNombre => write!(f, "la máquina debe tener nombre"),
            ZonaSinNombre => write!(f, "la zona de seguridad debe tener nombre"),
            ZonaLimites(n) => write!(f, "los límites de la zona '{n}' no son válidos"),
            AutomaticoSinPuestos => write!(f, "el cambio automático requiere al menos un puesto o un almacén"),
            AlmacenGrande(n) => write!(f, "el almacén admite hasta {MAX_ALMACEN} lugares (dice {n})"),
            AlmacenSinCambio => write!(f, "el almacén va con el cambio automático"),
            TRepetido(t) => write!(f, "el número T{t} está repetido"),
            GrupoTInexistente(n, t) => write!(f, "el grupo '{n}' usa el T{t} inexistente"),
            TEnVariosGrupos(t) => write!(f, "el T{t} está en más de un grupo"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn puesto(t: u32) -> PuestoHerramienta {
        PuestoHerramienta::nuevo(t, Orientacion::Vertical, Punto3::ORIGEN)
    }

    #[test]
    fn configuraciones_de_fabrica_son_validas() {
        assert_eq!(ConfiguracionEjes::tres_ejes().validar(), Ok(()));
        assert_eq!(ConfiguracionEjes::cinco_ejes_cabezal_ab().validar(), Ok(()));
        assert!(ConfiguracionEjes::cinco_ejes_cabezal_ab().es_multieje());
        assert_eq!(Maquina::default().validar(), Ok(()));
        assert_eq!(Maquina::tres_ejes("T", Clase::Torno, CambioHerramienta::Manual).validar(), Ok(()), "el torno no pide Y");
    }

    #[test]
    fn detecta_errores_de_ejes() {
        let mut c = ConfiguracionEjes::tres_ejes();
        c.ejes.agregar(EjeConfigurado::nuevo(EjeMaquina::X)).unwrap();
        assert_eq!(c.validar(), Err(ErrorMaquina::EjeRepetido(EjeMaquina::X)));

        let mut c = ConfiguracionEjes::tres_ejes();
        c.ejes.agregar(EjeConfigurado::nuevo(EjeMaquina::A)).unwrap();
        assert_eq!(c.validar(), Err(ErrorMaquina::RotativoSinGiro(EjeMaquina::A)));

        let c = ConfiguracionEjes { ejes: ListaFija::de(&[EjeConfigurado::nuevo(EjeMaquina::X)]), cinematica: TipoCinematica::TresEjes };
        assert_eq!(c.validar(), Err(ErrorMaquina::FaltaEje(EjeMaquina::Y)));

        let mut c = ConfiguracionEjes::cinco_ejes_cabezal_ab();
        c.cinematica = TipoCinematica::MesaAB;
        assert_eq!(c.validar(), Err(ErrorMaquina::MontajeIncorrecto(EjeMaquina::A, MontajeRotativo::Mesa)));

        let mut c = ConfiguracionEjes::tres_ejes();
        c.ejes.agregar(EjeConfigurado::rotativo_continuo(EjeMaquina::C, EjeMaquina::Z, n(0), n(180)).con_montaje_y_pivote(MontajeRotativo::Mesa, Punto3::ORIGEN)).unwrap();
        assert_eq!(c.validar(), Err(ErrorMaquina::ContinuoMenos360(EjeMaquina::C)));
    }

    #[test]
    fn puestos_grupos_y_zonas() {
        let mut m = Maquina::tres_ejes("R", Clase::Router, CambioHerramienta::Automatico);
        assert_eq!(m.validar(), Err(ErrorMaquina::AutomaticoSinPuestos));
        // Con almacén, sin puestos: un centro de mecanizado.
        m.almacen = 24;
        assert!(m.validar().is_ok() && m.con_almacen());
        m.almacen = MAX_ALMACEN + 1;
        assert_eq!(m.validar(), Err(ErrorMaquina::AlmacenGrande(MAX_ALMACEN + 1)));
        m.almacen = 0;
        let mut a_mano = Maquina::tres_ejes("F", Clase::Fresadora, CambioHerramienta::Manual);
        a_mano.almacen = 10;
        assert_eq!(a_mano.validar(), Err(ErrorMaquina::AlmacenSinCambio));
        assert!(!a_mano.con_almacen());
        m.puestos.agregar(puesto(1)).unwrap();
        m.puestos.agregar(puesto(2)).unwrap();
        assert_eq!(m.validar(), Ok(()));

        m.grupos.agregar(GrupoCabezales { nombre: Nombre::nuevo("Doble"), puestos: ListaFija::de(&[1, 2]), modo: ModoGrupo::Simultaneo }).unwrap();
        assert_eq!(m.validar(), Ok(()));
        m.grupos.agregar(GrupoCabezales { nombre: Nombre::nuevo("Otro"), puestos: ListaFija::de(&[2]), modo: ModoGrupo::Individual }).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::TEnVariosGrupos(2)));

        let mut m = Maquina::default();
        m.puestos.agregar(puesto(5)).unwrap();
        m.puestos.agregar(puesto(5)).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::TRepetido(5)));

        let mut m = Maquina::default();
        m.puestos.agregar(PuestoHerramienta::nuevo(7, Orientacion::Sierra { angulo: n(180) }, Punto3::ORIGEN)).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::AnguloSierra(7)));

        let mut m = Maquina::default();
        let mal = Caja3::new(Punto3::de_enteros(10, 0, 0), Punto3::de_enteros(0, 10, 10));
        m.zonas_seguridad.agregar(ZonaSeguridad::nueva("Morsa", mal)).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::ZonaLimites(Nombre::nuevo("Morsa"))));
        extern crate std;
        assert_eq!(std::format!("{}", m.validar().unwrap_err()), "máquina: los límites de la zona 'Morsa' no son válidos");
        std::eprintln!("una máquina ocupa {} bytes", core::mem::size_of::<Maquina>());
    }

    #[test]
    fn girar_de_a_cuartos() {
        assert_eq!(girar([0, 0, -1], EjeMaquina::X, 90), [0, 1, 0]);
        assert_eq!(girar([0, 0, -1], EjeMaquina::Y, 90), [-1, 0, 0]);
        assert_eq!(girar([1, 0, 0], EjeMaquina::Z, 90), [0, 1, 0]);
        assert_eq!(girar([1, 0, 0], EjeMaquina::Z, -90), [0, -1, 0]);
        assert_eq!(girar([0, 1, 0], EjeMaquina::Z, 360), [0, 1, 0]);
    }
}
