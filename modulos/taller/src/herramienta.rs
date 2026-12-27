//! Herramientas de corte (registro fijo, Q64.64, sin alloc).

use fijos::nombre::Nombre;
use core::fmt;
use motor::q64::Q64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoHerramienta {
    Fresa,
    Broca,
    Sierra,
    Agregado,
    Macho,
    Mandrinador,
    Avellanador,
    Grabador,
    /// Deja el agujero a la medida justa (H7): entra y sale al avance, sin cortar de costado.
    /// El diámetro es el del agujero que deja; el agujero va abierto antes con una broca un
    /// poco más chica.
    Escariador,
    /// De torno, para cilindrar, refrentar y perfilar: una plaquita. El diámetro es el de su
    /// círculo inscripto; el radio de la punta va como punta esférica.
    Torno,
    /// De torno, para ranurar y tronzar: el diámetro es el ancho de la cuchilla y el largo de
    /// corte, lo más hondo que entra.
    Cuchilla,
    /// De torno, la barra de interiores: el diámetro es el de la barra y el largo de corte, lo
    /// que entra en el agujero; la plaquita, como la de afuera (radio de punta y sus ángulos).
    Interior,
    /// De torno, la plaquita de roscar: la punta cónica es el ángulo del filete (60 la métrica).
    Roscar,
}

impl TipoHerramienta {
    /// ¿Es de torno? En las de torno la velocidad de corte la mantiene el control (G96) y las
    /// rpm son el tope; el avance (fz) es por vuelta.
    pub const fn es_de_torno(self) -> bool {
        matches!(self, TipoHerramienta::Torno | TipoHerramienta::Cuchilla | TipoHerramienta::Interior | TipoHerramienta::Roscar)
    }
}

/// La plaquita de torno (de afuera o de la barra de interiores): el ángulo entre sus dos filos
/// (80 la «C», 55 la «D», 35 la «V») y el de posición (entre el filo de adelante y el avance
/// hacia el plato: con 93 o 95 llega a una cara a escuadra). El filo de atrás queda a
/// 180 − posición − ángulo del avance: lo más que la plaquita puede bajar yendo hacia el plato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaquitaTorno {
    pub angulo: Q64,
    pub posicion: Q64,
}

impl PlaquitaTorno {
    /// La «D» de 55° a 93°: copia perfiles y llega a las caras.
    pub const DE_FABRICA: PlaquitaTorno = PlaquitaTorno { angulo: Q64::de_entero(55), posicion: Q64::de_entero(93) };

    /// ¿Los dos ángulos tienen sentido (el filo de atrás sube hacia el frente)?
    pub fn valida(&self) -> bool {
        self.angulo > Q64::CERO && self.posicion > Q64::CERO && self.angulo + self.posicion < Q64::de_entero(180)
    }

    /// Lo más que baja yendo hacia el plato sin que el filo de atrás toque (grados).
    pub fn bajada(&self) -> Q64 {
        Q64::de_entero(180) - self.posicion - self.angulo
    }
}

/// Forma de la punta. Ángulos en grados, longitudes en mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoPunta {
    Plana,
    Pasante { angulo: Q64, longitud: Q64 },
    Esferica { radio: Q64 },
}

/// Grados → radianes.
fn radianes(grados: Q64) -> Q64 {
    grados.mul_div(Q64::PI, Q64::de_entero(180))
}

/// tan(ángulo/2) de una punta cónica de `angulo` grados.
fn tan_medio_angulo(angulo: Q64) -> Q64 {
    let medio = radianes(angulo).mul(Q64::MEDIO);
    medio.sin() / medio.cos()
}

impl TipoPunta {
    pub fn longitud(self) -> Q64 {
        match self {
            TipoPunta::Plana => Q64::CERO,
            TipoPunta::Pasante { longitud, .. } => longitud,
            TipoPunta::Esferica { radio } => radio,
        }
    }

    pub fn es_plana(self) -> bool {
        matches!(self, TipoPunta::Plana)
    }

    pub fn validar(self) -> Result<(), ErrorHerramienta> {
        match self {
            TipoPunta::Plana => {}
            TipoPunta::Pasante { angulo, longitud } => {
                if angulo <= Q64::CERO || angulo >= Q64::de_entero(180) {
                    return Err(ErrorHerramienta::AnguloPunta);
                }
                if longitud <= Q64::CERO {
                    return Err(ErrorHerramienta::LongitudPunta);
                }
            }
            TipoPunta::Esferica { radio } => {
                if radio <= Q64::CERO {
                    return Err(ErrorHerramienta::RadioEsferica);
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorteLateral {
    No,
    Si,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrada {
    Directa,
    Rampa,
    Helicoidal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Herramienta {
    pub nombre: Nombre,
    pub tipo: TipoHerramienta,
    pub diametro: Q64,
    pub longitud_corte: Q64,
    pub tipo_punta: TipoPunta,
    pub corte_lateral: CorteLateral,
    pub entrada: Entrada,
}

impl Herramienta {
    pub fn nueva(
        nombre: &str,
        tipo: TipoHerramienta,
        diametro: Q64,
        longitud_corte: Q64,
        tipo_punta: TipoPunta,
        corte_lateral: CorteLateral,
        entrada: Entrada,
    ) -> Self {
        Self { nombre: Nombre::nuevo(nombre), tipo, diametro, longitud_corte, tipo_punta, corte_lateral, entrada }
    }

    pub fn validar(&self) -> Result<(), ErrorHerramienta> {
        if self.nombre.esta_en_blanco() {
            return Err(ErrorHerramienta::NombreVacio);
        }
        if self.diametro <= Q64::CERO {
            return Err(ErrorHerramienta::Diametro);
        }
        if self.longitud_corte <= Q64::CERO {
            return Err(ErrorHerramienta::LongitudCorte);
        }
        self.tipo_punta.validar()?;
        if self.longitud_punta() > self.longitud_corte {
            return Err(ErrorHerramienta::PuntaSuperaLongitudCorte);
        }
        if let TipoPunta::Esferica { radio } = self.tipo_punta {
            if radio > self.radio() {
                return Err(ErrorHerramienta::EsfericaSuperaRadio);
            }
        }
        if let TipoPunta::Pasante { angulo, longitud } = self.tipo_punta {
            // Tolerancia de 1 µm por el redondeo de la tangente.
            let radio_punta = longitud * tan_medio_angulo(angulo);
            if radio_punta > self.radio() + Q64::de_fraccion(1, 1000) {
                return Err(ErrorHerramienta::ConicaExcedeRadio);
            }
        }
        if self.corte_lateral == CorteLateral::No && self.entrada != Entrada::Directa {
            return Err(ErrorHerramienta::EntradaSinCorteLateral);
        }
        Ok(())
    }

    pub fn radio(&self) -> Q64 {
        self.diametro.mul(Q64::MEDIO)
    }

    pub fn longitud_punta(&self) -> Q64 {
        self.tipo_punta.longitud()
    }

    /// Radio de corte a una distancia de la punta (perfil de la herramienta).
    pub fn radio_corte_a(&self, desde_punta: Q64) -> Option<Q64> {
        if desde_punta < Q64::CERO || desde_punta > self.longitud_corte {
            return None;
        }
        let r = match self.tipo_punta {
            TipoPunta::Plana => self.radio(),
            TipoPunta::Pasante { angulo, longitud } if desde_punta < longitud => {
                (desde_punta * tan_medio_angulo(angulo)).min(self.radio())
            }
            TipoPunta::Esferica { radio } if desde_punta < radio => {
                let axial = radio - desde_punta;
                (radio * radio - axial * axial).max(Q64::CERO).raiz()
            }
            TipoPunta::Pasante { .. } | TipoPunta::Esferica { .. } => self.radio(),
        };
        Some(r)
    }

    /// tan(θ/2) de la punta cónica (fresas en V, avellanadores, brocas), si la tiene.
    pub fn tan_medio_angulo_punta(&self) -> Option<Q64> {
        match self.tipo_punta {
            TipoPunta::Pasante { angulo, .. } => Some(tan_medio_angulo(angulo)),
            _ => None,
        }
    }

    pub fn corta_lateralmente(&self) -> bool {
        self.corte_lateral == CorteLateral::Si
    }

    pub fn puede_perforar(&self) -> bool {
        matches!(self.tipo, TipoHerramienta::Fresa | TipoHerramienta::Broca) && self.entrada == Entrada::Directa
    }

    pub fn puede_roscar(&self) -> bool {
        self.tipo == TipoHerramienta::Macho && self.entrada == Entrada::Directa
    }

    pub fn puede_fresar_rosca(&self) -> bool {
        self.tipo == TipoHerramienta::Fresa && self.corta_lateralmente()
    }

    pub fn puede_mandrinar(&self) -> bool {
        self.tipo == TipoHerramienta::Mandrinador && self.corta_lateralmente() && self.entrada == Entrada::Directa
    }

    pub fn puede_escariar(&self) -> bool {
        self.tipo == TipoHerramienta::Escariador && self.entrada == Entrada::Directa
    }

    /// ¿Perfora (entra derecho en el agujero)? La broca, el escariador, el mandrinador, el
    /// avellanador y el macho: van en una operación de perforado.
    pub const fn perfora(&self) -> bool {
        matches!(self.tipo, TipoHerramienta::Broca | TipoHerramienta::Escariador | TipoHerramienta::Mandrinador | TipoHerramienta::Avellanador | TipoHerramienta::Macho)
    }

    pub fn puede_avellanar(&self) -> bool {
        self.tipo == TipoHerramienta::Avellanador && self.entrada == Entrada::Directa
    }

    pub fn puede_grabar(&self) -> bool {
        self.tipo == TipoHerramienta::Grabador && self.angulo_punta().is_some() && self.entrada == Entrada::Directa
    }

    pub fn angulo_punta(&self) -> Option<Q64> {
        match self.tipo_punta {
            TipoPunta::Pasante { angulo, .. } => Some(angulo),
            TipoPunta::Plana | TipoPunta::Esferica { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorHerramienta {
    NombreVacio,
    Diametro,
    LongitudCorte,
    AnguloPunta,
    LongitudPunta,
    RadioEsferica,
    PuntaSuperaLongitudCorte,
    EsfericaSuperaRadio,
    ConicaExcedeRadio,
    EntradaSinCorteLateral,
}

impl fmt::Display for ErrorHerramienta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("herramienta: ")?;
        f.write_str(match self {
            ErrorHerramienta::NombreVacio => "el nombre de la herramienta no puede estar vacío",
            ErrorHerramienta::Diametro => "el diámetro de la herramienta debe ser mayor que cero",
            ErrorHerramienta::LongitudCorte => "la longitud de corte debe ser mayor que cero",
            ErrorHerramienta::AnguloPunta => "el ángulo de la punta debe estar entre 0 y 180 grados",
            ErrorHerramienta::LongitudPunta => "la longitud de la punta debe ser mayor que cero",
            ErrorHerramienta::RadioEsferica => "el radio de la punta esférica debe ser mayor que cero",
            ErrorHerramienta::PuntaSuperaLongitudCorte => "la punta no puede superar la longitud de corte",
            ErrorHerramienta::EsfericaSuperaRadio => {
                "el radio de la punta esférica no puede superar el radio de la herramienta"
            }
            ErrorHerramienta::ConicaExcedeRadio => "la geometría de la punta cónica excede el radio de la herramienta",
            ErrorHerramienta::EntradaSinCorteLateral => "una herramienta sin corte lateral solo puede entrar directo",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn d(t: &str) -> Q64 {
        Q64::leer(t.as_bytes()).unwrap()
    }
    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() < Q64::de_fraccion(1, 1_000_000)
    }

    fn fresa_plana() -> Herramienta {
        Herramienta::nueva("Fresa plana 8", TipoHerramienta::Fresa, n(8), n(20), TipoPunta::Plana, CorteLateral::Si, Entrada::Helicoidal)
    }

    #[test]
    fn valida_herramienta_plana() {
        let h = fresa_plana();
        assert!(h.validar().is_ok());
        assert_eq!(h.radio(), n(4));
        assert_eq!(h.longitud_punta(), Q64::CERO);
        assert!(h.corta_lateralmente());
    }

    #[test]
    fn valida_punta_pasante_y_longitud() {
        let h = Herramienta::nueva(
            "Broca pasante 8",
            TipoHerramienta::Broca,
            n(8),
            n(40),
            TipoPunta::Pasante { angulo: n(118), longitud: d("2.4") },
            CorteLateral::No,
            Entrada::Directa,
        );
        assert_eq!(h.validar(), Ok(()));
        assert_eq!(h.longitud_punta(), d("2.4"));
        assert!(h.puede_perforar());
    }

    #[test]
    fn calcula_perfil_de_punta_esferica() {
        let h = Herramienta::nueva("Fresa esférica 6", TipoHerramienta::Fresa, n(6), n(20), TipoPunta::Esferica { radio: n(3) }, CorteLateral::Si, Entrada::Directa);
        assert!(h.validar().is_ok());
        assert_eq!(h.radio_corte_a(Q64::CERO), Some(Q64::CERO));
        assert!(cerca(h.radio_corte_a(n(1)).unwrap(), n(5).raiz()));
        assert_eq!(h.radio_corte_a(n(3)), Some(n(3)));
        assert_eq!(h.radio_corte_a(n(4)), Some(n(3)));
        assert_eq!(h.radio_corte_a(n(21)), None);
    }

    #[test]
    fn calcula_perfil_de_punta_conica() {
        let h = Herramienta::nueva(
            "Broca cónica",
            TipoHerramienta::Broca,
            n(8),
            n(20),
            TipoPunta::Pasante { angulo: n(90), longitud: n(4) },
            CorteLateral::No,
            Entrada::Directa,
        );
        assert!(h.validar().is_ok());
        assert_eq!(h.radio_corte_a(Q64::CERO), Some(Q64::CERO));
        assert!(cerca(h.radio_corte_a(n(2)).unwrap(), n(2)));
        assert_eq!(h.radio_corte_a(n(4)), Some(n(4)));
        assert_eq!(h.radio_corte_a(n(5)), Some(n(4)));
    }

    #[test]
    fn rechaza_punta_mayor_que_longitud_de_corte_o_diametro() {
        let punta_larga = Herramienta::nueva(
            "Broca",
            TipoHerramienta::Broca,
            n(8),
            n(1),
            TipoPunta::Pasante { angulo: n(90), longitud: n(2) },
            CorteLateral::No,
            Entrada::Directa,
        );
        let bola_ancha = Herramienta::nueva("Fresa esférica", TipoHerramienta::Fresa, n(6), n(20), TipoPunta::Esferica { radio: n(4) }, CorteLateral::Si, Entrada::Directa);
        assert_eq!(punta_larga.validar(), Err(ErrorHerramienta::PuntaSuperaLongitudCorte));
        assert_eq!(bola_ancha.validar(), Err(ErrorHerramienta::EsfericaSuperaRadio));
    }

    #[test]
    fn rechaza_valores_invalidos() {
        assert_eq!(Herramienta { diametro: Q64::CERO, ..fresa_plana() }.validar(), Err(ErrorHerramienta::Diametro));
        assert_eq!(
            Herramienta { tipo_punta: TipoPunta::Pasante { angulo: n(200), longitud: n(2) }, ..fresa_plana() }.validar(),
            Err(ErrorHerramienta::AnguloPunta)
        );
        assert_eq!(
            Herramienta { corte_lateral: CorteLateral::No, entrada: Entrada::Helicoidal, ..fresa_plana() }.validar(),
            Err(ErrorHerramienta::EntradaSinCorteLateral)
        );
        assert_eq!(Herramienta { nombre: Nombre::nuevo("  "), ..fresa_plana() }.validar(), Err(ErrorHerramienta::NombreVacio));
        // Cónica de 90° con 5 mm de punta en una herramienta de radio 4: no entra.
        let conica = Herramienta {
            tipo_punta: TipoPunta::Pasante { angulo: n(90), longitud: n(5) },
            corte_lateral: CorteLateral::No,
            entrada: Entrada::Directa,
            ..fresa_plana()
        };
        assert_eq!(conica.validar(), Err(ErrorHerramienta::ConicaExcedeRadio));
    }
}
