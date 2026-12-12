//! **La reserva de contenido:** de donde salen las matrices de contenido de los objetos.
//!
//! Como pide la norma, las matrices grandes se arman con bloques iguales (64 × 64 celdas)
//! repartidos desde la reserva que da `main`: tamaño fijo, sin desperdicio, y una capa que no
//! existe no ocupa bloques. Cada matriz es una [`Lamina`] (ancho × alto celdas, de cualquier
//! tamaño hasta lo que entre) que toma bloques seguidos y se anota por número, no por puntero.
//! Una celda es un color `0x00RRGGBB`; 0 es transparente.

/// Celdas por lado de un bloque.
pub const LADO_BLOQUE: u32 = 64;
/// Celdas de un bloque.
pub const CELDAS_BLOQUE: usize = (LADO_BLOQUE * LADO_BLOQUE) as usize;
/// Tope de bloques que se administran (4 M celdas, 16 MB).
pub const MAX_BLOQUES: usize = 1024;

/// Bytes de una reserva de `n` bloques (para que `main` la pida).
pub const fn bytes_reserva(n: usize) -> usize {
    n * CELDAS_BLOQUE * 4
}

/// Lo que puede salir mal (nunca callado).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorContenido {
    /// No quedan bloques seguidos para la lámina.
    SinBloques,
    /// Ancho o alto en cero o de más de 65535 celdas.
    Tamano,
    /// La capa no es de contenido (1..=CAPAS_CONTENIDO).
    Capa,
}

/// Una matriz de contenido: dónde están sus celdas en la reserva y su tamaño.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lamina {
    ini: u16,
    n: u16,
    pub ancho: u16,
    pub alto: u16,
}

impl Lamina {
    pub const fn celdas(&self) -> usize {
        self.ancho as usize * self.alto as usize
    }
}

/// La reserva: las celdas que dio `main` y qué bloques están libres.
pub struct Contenido<'a> {
    celdas: &'a mut [u32],
    n_bloques: usize,
    libres: [u64; MAX_BLOQUES / 64],
}

impl<'a> Contenido<'a> {
    /// Sobre `celdas` (un múltiplo de [`CELDAS_BLOQUE`]; lo que sobra no se usa).
    pub fn nuevo(celdas: &'a mut [u32]) -> Self {
        let n_bloques = (celdas.len() / CELDAS_BLOQUE).min(MAX_BLOQUES);
        let mut libres = [0u64; MAX_BLOQUES / 64];
        for (i, l) in libres.iter_mut().enumerate() {
            let desde = i * 64;
            *l = if desde + 64 <= n_bloques {
                u64::MAX
            } else if desde < n_bloques {
                (1u64 << (n_bloques - desde)) - 1
            } else {
                0
            };
        }
        Contenido { celdas, n_bloques, libres }
    }

    /// Una reserva sin bloques (para objetos que no tienen contenido).
    pub fn vacio() -> Contenido<'static> {
        Contenido { celdas: &mut [], n_bloques: 0, libres: [0; MAX_BLOQUES / 64] }
    }

    pub fn bloques_libres(&self) -> usize {
        self.libres.iter().map(|l| l.count_ones() as usize).sum()
    }

    pub const fn bloques_totales(&self) -> usize {
        self.n_bloques
    }

    fn libre(&self, b: usize) -> bool {
        self.libres[b / 64] & (1 << (b % 64)) != 0
    }

    fn marcar(&mut self, ini: usize, n: usize, libre: bool) {
        for b in ini..ini + n {
            if libre {
                self.libres[b / 64] |= 1 << (b % 64);
            } else {
                self.libres[b / 64] &= !(1 << (b % 64));
            }
        }
    }

    /// Una lámina nueva de `ancho` × `alto` celdas, toda transparente.
    pub fn tomar(&mut self, ancho: u32, alto: u32) -> Result<Lamina, ErrorContenido> {
        if ancho == 0 || alto == 0 || ancho > u16::MAX as u32 || alto > u16::MAX as u32 {
            return Err(ErrorContenido::Tamano);
        }
        let n = (ancho as usize * alto as usize).div_ceil(CELDAS_BLOQUE);
        let mut ini = 0;
        while ini + n <= self.n_bloques {
            match (ini..ini + n).find(|&b| !self.libre(b)) {
                None => {
                    self.marcar(ini, n, false);
                    let l = Lamina { ini: ini as u16, n: n as u16, ancho: ancho as u16, alto: alto as u16 };
                    self.celdas_mut(&l).fill(0);
                    return Ok(l);
                }
                Some(ocupado) => ini = ocupado + 1,
            }
        }
        Err(ErrorContenido::SinBloques)
    }

    /// Devuelve los bloques de la lámina.
    pub fn soltar(&mut self, l: Lamina) {
        self.marcar(l.ini as usize, l.n as usize, true);
    }

    /// Las celdas de la lámina, por filas.
    pub fn celdas(&self, l: &Lamina) -> &[u32] {
        let a = l.ini as usize * CELDAS_BLOQUE;
        &self.celdas[a..a + l.celdas()]
    }

    pub fn celdas_mut(&mut self, l: &Lamina) -> &mut [u32] {
        let a = l.ini as usize * CELDAS_BLOQUE;
        &mut self.celdas[a..a + l.celdas()]
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn las_laminas_toman_bloques_seguidos_y_los_devuelven() {
        let mut mem = std::vec![7u32; 6 * CELDAS_BLOQUE];
        let mut c = Contenido::nuevo(&mut mem);
        assert_eq!(c.bloques_totales(), 6);
        // 16 × 16 ocupa un bloque; 200 × 100 = 20 000 celdas, cinco.
        let chica = c.tomar(16, 16).unwrap();
        let grande = c.tomar(200, 100).unwrap();
        assert_eq!(c.bloques_libres(), 0);
        assert!(c.celdas(&grande).iter().all(|&x| x == 0), "nace transparente");
        assert_eq!(c.celdas(&grande).len(), 20_000);
        assert_eq!(c.tomar(1, 1), Err(ErrorContenido::SinBloques), "se dice cuando no entra");
        assert_eq!(c.tomar(0, 5), Err(ErrorContenido::Tamano));
        c.celdas_mut(&chica)[3] = 0xFF0000;
        c.soltar(grande);
        assert_eq!(c.bloques_libres(), 5);
        assert_eq!(c.celdas(&chica)[3], 0xFF0000, "soltar una no toca la otra");
        let otra = c.tomar(64, 64 * 5).unwrap();
        assert_eq!(c.celdas(&otra).len(), 64 * 64 * 5, "reusa el hueco");
    }
}
