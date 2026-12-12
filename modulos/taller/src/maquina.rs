//! Configuración de la máquina CNC: ejes, cinemática, puestos de herramienta,
//! grupos de cabezales y zonas de seguridad. Registros fijos, Q64.32, sin alloc.
//! Ángulos en grados, cotas en mm.

use crate::herramienta::{ErrorHerramienta, Herramienta};
use fijos::lista::ListaFija;
use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::{Caja3, Punto3, Q64};

// ── Capacidades fijas ────────────────────────────────────────────────

pub const MAX_EJES: usize = 9;
pub const MAX_PUESTOS: usize = 64;
pub const MAX_GRUPOS: usize = 8;
pub const MAX_PUESTOS_GRUPO: usize = 16;
pub const MAX_ZONAS: usize = 16;
pub const MAX_SEGMENTOS_PORTA: usize = 8;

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

    pub fn validar(&self) -> Result<(), ErrorMaquina> {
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
        for eje in [EjeMaquina::X, EjeMaquina::Y, EjeMaquina::Z] {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientacion {
    Vertical,
    HorizontalX,
    HorizontalY,
    Sierra { angulo: Q64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sujecion {
    Pinza,
    Cono,
    Electroiman,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UbicacionPuesto {
    Caliseta { indice: u32, angulo: Q64 },
    Puente(Punto3),
    Fijo(Punto3),
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentoPortaherramienta {
    pub radio: Q64,
    pub desde_punta: Q64,
    pub hasta_punta: Q64,
}

impl SegmentoPortaherramienta {
    pub const fn nuevo(radio: Q64, desde_punta: Q64, hasta_punta: Q64) -> Self {
        Self { radio, desde_punta, hasta_punta }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PuestoHerramienta {
    pub numero_t: u32,
    pub herramienta: Herramienta,
    pub corrector_h: u32,
    pub corrector_d: u32,
    pub orientacion: Orientacion,
    pub sujecion: Sujecion,
    pub ubicacion: UbicacionPuesto,
    pub segmentos_portaherramienta: ListaFija<SegmentoPortaherramienta, MAX_SEGMENTOS_PORTA>,
}

impl PuestoHerramienta {
    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        let t = self.numero_t;
        self.herramienta.validar().map_err(|error| ErrorMaquina::Herramienta { t, error })?;
        let mut anterior = self.herramienta.longitud_corte;
        for (indice, s) in self.segmentos_portaherramienta.iter().enumerate() {
            if s.radio <= Q64::CERO
                || s.desde_punta < self.herramienta.longitud_corte
                || s.desde_punta < anterior
                || s.hasta_punta <= s.desde_punta
            {
                return Err(ErrorMaquina::SegmentoInvalido { t, indice });
            }
            anterior = s.hasta_punta;
        }
        if let Orientacion::Sierra { angulo } = self.orientacion {
            if angulo <= Q64::CERO || angulo >= Q64::de_entero(180) {
                return Err(ErrorMaquina::AnguloSierra(t));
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfiguracionMaquina {
    pub ejes: ConfiguracionEjes,
    pub cambio: CambioHerramienta,
    pub puestos: ListaFija<PuestoHerramienta, MAX_PUESTOS>,
    pub grupos: ListaFija<GrupoCabezales, MAX_GRUPOS>,
    pub zonas_seguridad: ListaFija<ZonaSeguridad, MAX_ZONAS>,
}

impl Default for ConfiguracionMaquina {
    fn default() -> Self {
        Self::tres_ejes(CambioHerramienta::Manual)
    }
}

impl ConfiguracionMaquina {
    pub fn tres_ejes(cambio: CambioHerramienta) -> Self {
        Self {
            ejes: ConfiguracionEjes::tres_ejes(),
            cambio,
            puestos: ListaFija::nueva(),
            grupos: ListaFija::nueva(),
            zonas_seguridad: ListaFija::nueva(),
        }
    }

    pub fn validar(&self) -> Result<(), ErrorMaquina> {
        self.ejes.validar()?;
        for zona in self.zonas_seguridad.iter() {
            zona.validar()?;
        }
        if self.cambio == CambioHerramienta::Automatico && self.puestos.esta_vacia() {
            return Err(ErrorMaquina::AutomaticoSinPuestos);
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

    pub fn puesto(&self, numero_t: u32) -> Option<&PuestoHerramienta> {
        self.puestos.iter().find(|p| p.numero_t == numero_t)
    }

    pub fn herramienta(&self, numero_t: u32) -> Option<&Herramienta> {
        self.puesto(numero_t).map(|p| &p.herramienta)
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
    Herramienta { t: u32, error: ErrorHerramienta },
    SegmentoInvalido { t: u32, indice: usize },
    AnguloSierra(u32),
    ZonaSinNombre,
    ZonaLimites(Nombre),
    AutomaticoSinPuestos,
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
            Herramienta { t, error } => write!(f, "T{t}: {error}"),
            SegmentoInvalido { t, indice } => write!(f, "T{t}: el segmento {indice} del portaherramientas no es válido"),
            AnguloSierra(t) => write!(f, "T{t}: el ángulo de la sierra debe estar entre 0 y 180 grados"),
            ZonaSinNombre => write!(f, "la zona de seguridad debe tener nombre"),
            ZonaLimites(n) => write!(f, "los límites de la zona '{n}' no son válidos"),
            AutomaticoSinPuestos => write!(f, "el cambio automático requiere al menos un puesto"),
            TRepetido(t) => write!(f, "el número T{t} está repetido"),
            GrupoTInexistente(n, t) => write!(f, "el grupo '{n}' usa el T{t} inexistente"),
            TEnVariosGrupos(t) => write!(f, "el T{t} está en más de un grupo"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::herramienta::{CorteLateral, Entrada, TipoHerramienta, TipoPunta};

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn puesto(t: u32) -> PuestoHerramienta {
        PuestoHerramienta {
            numero_t: t,
            herramienta: Herramienta::nueva("Fresa 6", TipoHerramienta::Fresa, n(6), n(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Directa),
            corrector_h: t,
            corrector_d: t,
            orientacion: Orientacion::Vertical,
            sujecion: Sujecion::Pinza,
            ubicacion: UbicacionPuesto::Manual,
            segmentos_portaherramienta: ListaFija::nueva(),
        }
    }

    #[test]
    fn configuraciones_de_fabrica_son_validas() {
        assert_eq!(ConfiguracionEjes::tres_ejes().validar(), Ok(()));
        assert_eq!(ConfiguracionEjes::cinco_ejes_cabezal_ab().validar(), Ok(()));
        assert!(ConfiguracionEjes::cinco_ejes_cabezal_ab().es_multieje());
        assert_eq!(ConfiguracionMaquina::default().validar(), Ok(()));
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
        let mut m = ConfiguracionMaquina::tres_ejes(CambioHerramienta::Automatico);
        assert_eq!(m.validar(), Err(ErrorMaquina::AutomaticoSinPuestos));
        m.puestos.agregar(puesto(1)).unwrap();
        m.puestos.agregar(puesto(2)).unwrap();
        assert_eq!(m.validar(), Ok(()));
        assert_eq!(m.herramienta(2).unwrap().diametro, n(6));

        m.grupos.agregar(GrupoCabezales { nombre: Nombre::nuevo("Doble"), puestos: ListaFija::de(&[1, 2]), modo: ModoGrupo::Simultaneo }).unwrap();
        assert_eq!(m.validar(), Ok(()));
        m.grupos.agregar(GrupoCabezales { nombre: Nombre::nuevo("Otro"), puestos: ListaFija::de(&[2]), modo: ModoGrupo::Individual }).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::TEnVariosGrupos(2)));

        let mut m = ConfiguracionMaquina::default();
        m.puestos.agregar(puesto(5)).unwrap();
        m.puestos.agregar(puesto(5)).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::TRepetido(5)));

        let mut m = ConfiguracionMaquina::default();
        let mal = Caja3::new(Punto3::de_enteros(10, 0, 0), Punto3::de_enteros(0, 10, 10));
        m.zonas_seguridad.agregar(ZonaSeguridad::nueva("Morsa", mal)).unwrap();
        assert_eq!(m.validar(), Err(ErrorMaquina::ZonaLimites(Nombre::nuevo("Morsa"))));
        extern crate std;
        assert_eq!(std::format!("{}", m.validar().unwrap_err()), "máquina: los límites de la zona 'Morsa' no son válidos");
    }

    #[test]
    fn segmentos_del_portaherramientas() {
        let mut p = puesto(3);
        p.segmentos_portaherramienta.agregar(SegmentoPortaherramienta::nuevo(n(5), n(20), n(40))).unwrap();
        assert_eq!(p.validar(), Ok(()));
        p.segmentos_portaherramienta.agregar(SegmentoPortaherramienta::nuevo(n(8), n(30), n(50))).unwrap();
        assert_eq!(p.validar(), Err(ErrorMaquina::SegmentoInvalido { t: 3, indice: 1 }));
    }
}
