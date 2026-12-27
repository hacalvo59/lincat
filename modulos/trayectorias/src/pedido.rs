//! **El pedido del generador**: cómo perforar y cómo planear. Lo arma quien pide las trayectorias
//! (el CAM con la herramienta asignada, o el CNC con la que eligió el operador) y lo usa el
//! generador. Vino del proceso del CAM el 2026-12-06, para que el generador no dependa del CAM.

use motor::q64::Q64;

/// Ciclo de perforado (entre paréntesis, el ciclo fijo).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CicloPerforado {
    /// Taladrado o avellanado (G81).
    Taladrado,
    /// Con espera en el fondo (G82): avellanados y cajeados prolijos.
    Espera,
    /// Picoteo profundo (G83): sale hasta R entre picotazos.
    Picoteo,
    /// Rompevirutas (G73): sube un poco entre picotazos.
    Rompevirutas,
    /// Roscado con macho (G84). El avance de bajada de la herramienta tiene que
    /// ser paso de la rosca × rpm.
    Roscado,
    /// Mandrinado, sale al avance (G85).
    Mandrinado,
    /// Mandrinado, para el husillo y sale en rápido (G86).
    MandrinadoParada,
}

pub const CICLOS: [CicloPerforado; 7] = [
    CicloPerforado::Taladrado,
    CicloPerforado::Espera,
    CicloPerforado::Picoteo,
    CicloPerforado::Rompevirutas,
    CicloPerforado::Roscado,
    CicloPerforado::Mandrinado,
    CicloPerforado::MandrinadoParada,
];

impl CicloPerforado {
    pub const fn nombre(self) -> &'static str {
        match self {
            CicloPerforado::Taladrado => "Taladrado (G81)",
            CicloPerforado::Espera => "Con espera (G82)",
            CicloPerforado::Picoteo => "Picoteo profundo (G83)",
            CicloPerforado::Rompevirutas => "Rompevirutas (G73)",
            CicloPerforado::Roscado => "Roscado con macho (G84)",
            CicloPerforado::Mandrinado => "Mandrinado (G85)",
            CicloPerforado::MandrinadoParada => "Mandrinado con parada (G86)",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            CicloPerforado::Taladrado => "taladrado",
            CicloPerforado::Espera => "espera",
            CicloPerforado::Picoteo => "picoteo",
            CicloPerforado::Rompevirutas => "rompevirutas",
            CicloPerforado::Roscado => "roscado",
            CicloPerforado::Mandrinado => "mandrinado",
            CicloPerforado::MandrinadoParada => "mandrinado_parada",
        }
    }
}

/// En qué orden se recorren los agujeros.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OrdenPuntos {
    /// Como vienen en el dibujo.
    Dibujo,
    /// Siempre al más cercano.
    Cercano,
    /// Por filas en X, ida y vuelta.
    ZigzagX,
    /// Por columnas en Y, ida y vuelta.
    ZigzagY,
}

pub const ORDENES: [OrdenPuntos; 4] = [OrdenPuntos::Dibujo, OrdenPuntos::Cercano, OrdenPuntos::ZigzagX, OrdenPuntos::ZigzagY];

impl OrdenPuntos {
    pub const fn nombre(self) -> &'static str {
        match self {
            OrdenPuntos::Dibujo => "Como en el dibujo",
            OrdenPuntos::Cercano => "Al más cercano",
            OrdenPuntos::ZigzagX => "Zigzag en X",
            OrdenPuntos::ZigzagY => "Zigzag en Y",
        }
    }
    pub const fn clave(self) -> &'static str {
        match self {
            OrdenPuntos::Dibujo => "dibujo",
            OrdenPuntos::Cercano => "cercano",
            OrdenPuntos::ZigzagX => "zigzag_x",
            OrdenPuntos::ZigzagY => "zigzag_y",
        }
    }
}

/// Parámetros de un perforado.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Perforado {
    pub ciclo: CicloPerforado,
    /// mm por picotazo (0 = el paso Z de la herramienta).
    pub picoteo: Q64,
    /// Espera en el fondo (segundos, G82).
    pub espera: Q64,
    /// Entre agujeros vuelve al plano R (G99) en vez de al retiro (G98).
    pub retorno_r: bool,
    pub orden: OrdenPuntos,
    /// Suma el largo de la punta también en las profundidades fijas (en los
    /// pasantes se suma siempre).
    pub comp_punta: bool,
    /// Con el avellanador: el chaflán de la boca de cada agujero (mm; 0 = sin chaflán, a la
    /// profundidad de la operación). La profundidad sale del diámetro de cada círculo.
    pub chaflan: Q64,
}

impl Perforado {
    pub const DE_FABRICA: Perforado = Perforado { ciclo: CicloPerforado::Picoteo, picoteo: Q64::CERO, espera: Q64::CERO, retorno_r: false, orden: OrdenPuntos::Dibujo, comp_punta: false, chaflan: Q64::CERO };
}

/// Parámetros de un planeado.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParamPlaneado {
    /// Distancia entre filas (mm; 0 = el 75 % del diámetro). No puede pasar el diámetro.
    pub paso: Q64,
    /// Cuánto pasa el filo más allá de los bordes del material, a los costados (mm;
    /// 0 = el 50 % del diámetro).
    pub sobrepaso: Q64,
    /// Cuánto más afuera empieza y termina cada fila, con la fresa ya fuera (mm; 0 = 2).
    pub extension: Q64,
    /// Todas las filas para el mismo lado (si no, zigzag).
    pub un_sentido: bool,
}

impl ParamPlaneado {
    pub const DE_FABRICA: ParamPlaneado = ParamPlaneado { paso: Q64::CERO, sobrepaso: Q64::CERO, extension: Q64::CERO, un_sentido: false };
}
