//! La luz: entra por una esquina y se apaga hacia la de enfrente. La usa el fondo de la app y
//! el relleno de un panel (`r.luz`; desde la versión 23).
//!
//! ```text
//!  luz ●  ░░░░▒▒▒▒▓▓▓▓████
//!      ░░░░▒▒▒▒▓▓▓▓███████    el fondo, más claro cerca de la luz
//!      ▒▒▒▒▓▓▓▓███████████
//! ```
//!
//! Si la sombra de los paneles cae para el lado contrario (la luz arriba a la izquierda, la
//! sombra abajo a la derecha), los paneles parecen flotar sobre el fondo.

/// La esquina por donde entra la luz.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Esquina {
    ArribaIzquierda,
    ArribaDerecha,
    AbajoIzquierda,
    AbajoDerecha,
}

/// Una luz: la del fondo de la app, o la propia de un panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Luz {
    /// El color de la luz, como 0xRRGGBB.
    pub color: u32,
    /// Cuánto aclara en la esquina: de 0 (nada) a 255 (todo el color de la luz).
    pub fuerza: u8,
    /// Hasta cuántos píxeles llega.
    pub alcance: u32,
    /// Por dónde entra.
    pub desde: Esquina,
}

impl Luz {
    /// El punto de la luz en una zona de `ancho` × `alto` que empieza en (`x`, `y`).
    pub const fn punto(&self, x: i32, y: i32, ancho: u32, alto: u32) -> (i32, i32) {
        let derecha = x + ancho as i32 - 1;
        let abajo = y + alto as i32 - 1;
        match self.desde {
            Esquina::ArribaIzquierda => (x, y),
            Esquina::ArribaDerecha => (derecha, y),
            Esquina::AbajoIzquierda => (x, abajo),
            Esquina::AbajoDerecha => (derecha, abajo),
        }
    }

    /// La esquina como número, para guardarla en una casilla (0 a 3).
    pub const fn numero_esquina(&self) -> u8 {
        match self.desde {
            Esquina::ArribaIzquierda => 0,
            Esquina::ArribaDerecha => 1,
            Esquina::AbajoIzquierda => 2,
            Esquina::AbajoDerecha => 3,
        }
    }

    /// La esquina de un número guardado (lo que no es 1 a 3 es arriba a la izquierda).
    pub const fn esquina_de(n: u8) -> Esquina {
        match n {
            1 => Esquina::ArribaDerecha,
            2 => Esquina::AbajoIzquierda,
            3 => Esquina::AbajoDerecha,
            _ => Esquina::ArribaIzquierda,
        }
    }
}
