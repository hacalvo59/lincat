//! De dónde salen las operaciones del gestor de trayectorias: cada clase de
//! maquinados del sketch de arriba (mismo tipo y profundidad) es una operación
//! 2,5D. El trabajo dice cuáles hay; el gestor (`crate::maquina`) las crea, las
//! sigue y sabe cuándo quedan sucias.

use super::*;

/// Lo más que se informan (el proceso admite tantas operaciones).
pub const MAX_FUENTES: usize = cam_biblioteca::proceso::MAX_OPERACIONES;

/// Una clase de maquinados que da origen a una operación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FuenteMaquinado {
    /// Sketch y primer maquinado de la clase (lo que identifica a la operación).
    pub hoja: u8,
    pub k: u16,
    /// Capa con que salen sus trazos («CORTE 12», «PIEZA»…).
    pub capa: TextoFijo<24>,
    pub mecanizado: Mecanizado,
    /// Número T elegido en el maquinado (0 = el que proponga el gestor).
    pub herr: u32,
    /// Cómo se llama en el árbol («Agujero Ø8 pasante»).
    pub nombre: TextoFijo<32>,
    /// Un maquinado en una pared: su figura va en la trama de la pared y se escribe en la de
    /// la cara (de costado).
    pub trama: Option<cam_biblioteca::generador::Trama>,
}

impl Diseno<'_> {
    /// Las clases de maquinados que se hacen en 2,5D, en el orden del árbol.
    /// `None` si no es un trabajo (con material). Lo que no sale desde ninguna cara no entra.
    /// `Some(n)` con las primeras `n` en `out`; si hay más de las que entran,
    /// devuelve `Err(())` (nunca a medias).
    pub fn maquinados_2d(&self, out: &mut [FuenteMaquinado; MAX_FUENTES]) -> Option<Result<usize, ()>> {
        self.bloque?;
        let mut n = 0;
        for (h, hondo) in self.hojas_de_cara(self.cara_mec) {
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if !c.extrusion_valida(k) || self.primero_de_clase(h, k) != k {
                    continue;
                }
                let Some((m, rebaje)) = self.mecanizado_en(h, k, hondo) else { continue };
                let capa = Self::nombre_mecanizado(m, rebaje);
                if out[..n].iter().any(|f| f.capa == capa) {
                    continue;
                }
                if n == out.len() {
                    return Some(Err(()));
                }
                out[n] = FuenteMaquinado { trama: None, hoja: h as u8, k: k as u16, capa, mecanizado: m, herr: self.herr_para_proceso(h, k), nombre: self.nombre_maquinado(h, k) };
                n += 1;
            }
        }
        // Los maquinados en las paredes de los de esta cara: de costado, con su trama.
        for (h, trama) in self.paredes_de_cara(self.cara_mec) {
            let c = self.croquis_de_hoja(h);
            for k in 0..c.n_extrusiones {
                if !c.extrusion_valida(k) || self.primero_de_clase(h, k) != k {
                    continue;
                }
                let m = self.mecanizado_pared(h, k);
                let capa = Self::nombre_pared(m, h);
                if out[..n].iter().any(|f| f.capa == capa) {
                    continue;
                }
                if n == out.len() {
                    return Some(Err(()));
                }
                out[n] = FuenteMaquinado { trama: Some(trama), hoja: h as u8, k: k as u16, capa, mecanizado: m, herr: self.herr_para_proceso(h, k), nombre: self.nombre_maquinado(h, k) };
                n += 1;
            }
        }
        // Redondeos y chaflanes: su número con el bit alto (no chocan con los maquinados).
        for i in 0..self.n_biseles {
            let Some(m) = self.borde_en_cara(i, self.cara_mec) else { continue };
            let capa = Self::nombre_mecanizado(m, false);
            if out[..n].iter().any(|f| f.capa == capa) {
                continue;
            }
            if n == out.len() {
                return Some(Err(()));
            }
            let (nombre, _) = self.nombre_bisel(i);
            out[n] = FuenteMaquinado { trama: None, hoja: self.biseles[i].hoja, k: 0x8000 | i as u16, capa, mecanizado: m, herr: 0, nombre: TextoFijo::de(nombre.como_str()) };
            n += 1;
        }
        Some(Ok(n))
    }
}
