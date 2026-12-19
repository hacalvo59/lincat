//! Las marcas del margen: marcadores que pone el usuario y errores o avisos que pone la app
//! (por ejemplo, una línea de G-code que no se entiende).
//!
//! - Se guardan por línea en un arreglo fijo de [`MAX_MARCAS`]; al llegar al tope, `poner`
//!   devuelve `false`.
//! - Siguen a su línea al editar: si se insertan saltos antes, bajan; si se borran líneas, las
//!   marcas de las líneas que se juntan pasan a la línea que queda; al mover líneas, van con
//!   ellas (también al deshacer y rehacer).

use super::Editor;

/// Cuántas marcas puede tener un editor.
pub const MAX_MARCAS: usize = 64;

/// Qué marca. El orden es la importancia al dibujar (si una línea tiene varias, se ve la mayor).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TipoMarca {
    Marcador,
    Aviso,
    Error,
}

/// Una marca: la línea (0 = primera) y su tipo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Marca {
    pub linea: u32,
    pub tipo: TipoMarca,
}

/// Las marcas de un editor.
pub(crate) struct Marcas {
    m: [Marca; MAX_MARCAS],
    n: usize,
}

impl Marcas {
    pub(crate) const fn nuevas() -> Self {
        Self { m: [Marca { linea: 0, tipo: TipoMarca::Marcador }; MAX_MARCAS], n: 0 }
    }

    pub(crate) fn todas(&self) -> &[Marca] {
        &self.m[..self.n]
    }

    pub(crate) fn hay(&self, linea: u32, tipo: TipoMarca) -> bool {
        self.todas().iter().any(|x| x.linea == linea && x.tipo == tipo)
    }

    /// Pone una marca. `true` si quedó puesta (o ya estaba); `false` si no hay lugar.
    pub(crate) fn poner(&mut self, linea: u32, tipo: TipoMarca) -> bool {
        if self.hay(linea, tipo) {
            return true;
        }
        if self.n == MAX_MARCAS {
            return false;
        }
        self.m[self.n] = Marca { linea, tipo };
        self.n += 1;
        true
    }

    /// Quita una marca. `false` si no estaba.
    pub(crate) fn quitar(&mut self, linea: u32, tipo: TipoMarca) -> bool {
        match self.todas().iter().position(|x| x.linea == linea && x.tipo == tipo) {
            Some(i) => {
                self.m.copy_within(i + 1..self.n, i);
                self.n -= 1;
                true
            }
            None => false,
        }
    }

    /// Quita todas las de un tipo, o todas (`None`).
    pub(crate) fn limpiar(&mut self, tipo: Option<TipoMarca>) {
        let mut k = 0;
        for i in 0..self.n {
            if tipo.is_some_and(|t| t != self.m[i].tipo) {
                self.m[k] = self.m[i];
                k += 1;
            }
        }
        self.n = k;
    }

    /// La marca más importante de la línea.
    pub(crate) fn principal(&self, linea: u32) -> Option<TipoMarca> {
        self.todas().iter().filter(|x| x.linea == linea).map(|x| x.tipo).max()
    }

    /// La línea marcada más cercana después de `linea` (o antes, con `atras`); da la vuelta.
    pub(crate) fn siguiente(&self, linea: u32, tipo: Option<TipoMarca>, atras: bool) -> Option<u32> {
        let sirve = |x: &&Marca| tipo.is_none_or(|t| t == x.tipo);
        let lineas = self.todas().iter().filter(sirve).map(|x| x.linea);
        if atras {
            lineas.clone().filter(|&l| l < linea).max().or_else(|| lineas.max())
        } else {
            lineas.clone().filter(|&l| l > linea).min().or_else(|| lineas.min())
        }
    }

    /// Se insertaron `saltos` saltos en la línea `linea`. Bajan las de después; la de esa línea
    /// también, si se insertó en su comienzo (su texto bajó entero).
    pub(crate) fn insertadas(&mut self, linea: u32, saltos: u32, al_inicio: bool) {
        for x in &mut self.m[..self.n] {
            if x.linea > linea || (al_inicio && x.linea == linea) {
                x.linea += saltos;
            }
        }
    }

    /// Se borraron `saltos` saltos desde la línea `linea`: las líneas `linea + 1 ..= linea +
    /// saltos` se juntaron con `linea`. Sus marcas pasan a `linea` (sin repetirse); las de
    /// después suben.
    pub(crate) fn borradas(&mut self, linea: u32, saltos: u32) {
        for x in &mut self.m[..self.n] {
            if x.linea > linea + saltos {
                x.linea -= saltos;
            } else if x.linea > linea {
                x.linea = linea;
            }
        }
        // Sin repetidas: la primera de cada (línea, tipo) se queda.
        let mut k = 0;
        for i in 0..self.n {
            let x = self.m[i];
            if !self.m[..k].iter().any(|y| *y == x) {
                self.m[k] = x;
                k += 1;
            }
        }
        self.n = k;
    }

    /// Las `k1` líneas desde `linea` cambiaron de lugar con las `k2` que les seguían.
    pub(crate) fn movidas(&mut self, linea: u32, k1: u32, k2: u32) {
        for x in &mut self.m[..self.n] {
            if x.linea >= linea && x.linea < linea + k1 {
                x.linea += k2;
            } else if x.linea >= linea + k1 && x.linea < linea + k1 + k2 {
                x.linea -= k1;
            }
        }
    }
}

/// Las marcas, vistas desde el editor. Las líneas van de 1 en adelante, como el G-code.
impl Editor<'_> {
    /// Pone una marca en la línea `linea` (1 = primera). `false` si la línea no existe o si ya
    /// hay [`MAX_MARCAS`].
    pub fn marcar(&mut self, linea: u32, tipo: TipoMarca) -> bool {
        if linea == 0 || linea > self.total_lineas {
            return false;
        }
        self.marcas.poner(linea - 1, tipo)
    }

    /// Quita una marca. `false` si no estaba.
    pub fn desmarcar(&mut self, linea: u32, tipo: TipoMarca) -> bool {
        linea > 0 && self.marcas.quitar(linea - 1, tipo)
    }

    /// ¿Tiene la línea `linea` (1 = primera) esa marca?
    pub fn tiene_marca(&self, linea: u32, tipo: TipoMarca) -> bool {
        linea > 0 && self.marcas.hay(linea - 1, tipo)
    }

    /// Quita las marcas de un tipo (p. ej. los errores, antes de volver a revisar), o todas.
    pub fn limpiar_marcas(&mut self, tipo: Option<TipoMarca>) {
        self.marcas.limpiar(tipo);
    }

    /// Las marcas puestas (líneas desde 0).
    pub fn marcas(&self) -> &[Marca] {
        self.marcas.todas()
    }

    /// Pone o saca el marcador de la línea del cursor (Ctrl+F2). `false` si no hay lugar.
    pub fn alternar_marcador(&mut self) -> bool {
        let l = self.cur_linea;
        if self.marcas.quitar(l, TipoMarca::Marcador) {
            true
        } else {
            self.marcas.poner(l, TipoMarca::Marcador)
        }
    }

    /// Lleva el cursor a la próxima línea marcada (F2), o a la anterior (`atras`); da la
    /// vuelta. `false` si no hay marcas de ese tipo.
    pub fn ir_a_siguiente_marca(&mut self, tipo: Option<TipoMarca>, atras: bool) -> bool {
        match self.marcas.siguiente(self.cur_linea, tipo, atras) {
            Some(l) => {
                self.ir_a_linea(l + 1);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{editor, tecla, txt};
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    #[test]
    fn poner_quitar_y_tope() {
        let mut m = Marcas::nuevas();
        assert!(m.poner(3, TipoMarca::Error));
        assert!(m.poner(3, TipoMarca::Error)); // ya estaba: no se repite
        assert!(m.poner(3, TipoMarca::Marcador));
        assert_eq!(m.todas().len(), 2);
        assert_eq!(m.principal(3), Some(TipoMarca::Error));
        assert!(m.quitar(3, TipoMarca::Error));
        assert!(!m.quitar(3, TipoMarca::Error));
        assert_eq!(m.principal(3), Some(TipoMarca::Marcador));
        m.limpiar(None);
        for l in 0..MAX_MARCAS as u32 {
            assert!(m.poner(l, TipoMarca::Aviso));
        }
        // Al tope lo dice.
        assert!(!m.poner(1000, TipoMarca::Aviso));
        m.limpiar(Some(TipoMarca::Aviso));
        assert!(m.todas().is_empty());
    }

    #[test]
    fn siguen_a_su_linea_al_editar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "a\nb\nc\nd");
        assert!(e.marcar(2, TipoMarca::Marcador)); // «b»
        assert!(e.marcar(4, TipoMarca::Error)); // «d»
        assert!(!e.marcar(5, TipoMarca::Error)); // no existe
        // Enter al final de «a»: todo baja una.
        e.ir_a(1, false);
        tecla(&mut e, codigo::ENTER);
        assert_eq!(txt(&e), "a\n\nb\nc\nd");
        assert!(e.tiene_marca(3, TipoMarca::Marcador) && e.tiene_marca(5, TipoMarca::Error));
        // Enter al comienzo de «b»: la marca baja con su texto.
        e.ir_a(3, false);
        tecla(&mut e, codigo::ENTER);
        assert!(e.tiene_marca(4, TipoMarca::Marcador));
        // Deshacer las dos: vuelven a su lugar.
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "a\nb\nc\nd");
        assert!(e.tiene_marca(2, TipoMarca::Marcador) && e.tiene_marca(4, TipoMarca::Error));
        // Borrar de «b» a «c» (junta las líneas 2 a 4): las marcas pasan a la 2.
        e.ir_a(2, false);
        e.ir_a(7, true);
        assert!(e.retroceso());
        assert_eq!(txt(&e), "a\n");
        assert_eq!(e.total_lineas(), 2);
        assert!(e.tiene_marca(2, TipoMarca::Marcador) && e.tiene_marca(2, TipoMarca::Error));
        assert_eq!(e.marcas().len(), 2);
    }

    #[test]
    fn alternar_e_ir_a_la_siguiente() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "a\nb\nc\nd\ne");
        e.ir_a_linea(2);
        assert!(e.alternar_marcador());
        e.ir_a_linea(4);
        assert!(e.alternar_marcador());
        e.ir_a_linea(1);
        tecla(&mut e, codigo::F2);
        assert_eq!(e.linea_cursor(), 2);
        tecla(&mut e, codigo::F2);
        assert_eq!(e.linea_cursor(), 4);
        tecla(&mut e, codigo::F2); // da la vuelta
        assert_eq!(e.linea_cursor(), 2);
        assert!(e.ir_a_siguiente_marca(None, true));
        assert_eq!(e.linea_cursor(), 4);
        assert!(e.alternar_marcador()); // la saca
        assert!(!e.tiene_marca(4, TipoMarca::Marcador));
        assert!(!e.ir_a_siguiente_marca(Some(TipoMarca::Error), false));
        // Cargar otro texto las borra.
        e.cargar(b"x").unwrap();
        assert!(e.marcas().is_empty());
    }
}
