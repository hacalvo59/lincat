//! **Las marcas en el texto:** tramos con estilo que pone la app (un error subrayado dentro de
//! la línea, un aviso, un resaltado). Arreglo fijo de [`MAX_ETIQUETAS`]; al tope, `etiquetar`
//! devuelve `false`.
//!
//! Siguen a su texto al editar: lo que se escribe antes las corre, lo que se escribe dentro las
//! agranda, y si se borra todo su texto desaparecen.

use super::Editor;

/// Cuántas etiquetas puede tener un editor.
pub const MAX_ETIQUETAS: usize = 128;

/// Cómo se ve una etiqueta.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoEtiqueta {
    /// Subrayado ondulado en el color de error.
    Error,
    /// Subrayado ondulado en el color de aviso.
    Aviso,
    /// Fondo suave en el color de acento.
    Resaltado,
}

/// Un tramo [de, hasta) en bytes del texto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Etiqueta {
    pub de: usize,
    pub hasta: usize,
    pub tipo: TipoEtiqueta,
}

pub(crate) struct Etiquetas {
    e: [Etiqueta; MAX_ETIQUETAS],
    n: usize,
}

impl Etiquetas {
    pub(crate) const fn nuevas() -> Self {
        Self { e: [Etiqueta { de: 0, hasta: 0, tipo: TipoEtiqueta::Resaltado }; MAX_ETIQUETAS], n: 0 }
    }

    pub(crate) fn todas(&self) -> &[Etiqueta] {
        &self.e[..self.n]
    }

    fn poner(&mut self, x: Etiqueta) -> bool {
        if self.todas().contains(&x) {
            return true;
        }
        if self.n == MAX_ETIQUETAS {
            return false;
        }
        self.e[self.n] = x;
        self.n += 1;
        true
    }

    pub(crate) fn limpiar(&mut self, tipo: Option<TipoEtiqueta>) {
        self.quedarse(|x| tipo.is_some_and(|t| t != x.tipo));
    }

    fn quedarse(&mut self, f: impl Fn(&Etiqueta) -> bool) {
        let mut k = 0;
        for i in 0..self.n {
            if f(&self.e[i]) {
                self.e[k] = self.e[i];
                k += 1;
            }
        }
        self.n = k;
    }

    /// Se insertaron `largo` bytes en `pos`.
    pub(crate) fn insertados(&mut self, pos: usize, largo: usize) {
        for x in &mut self.e[..self.n] {
            if pos <= x.de {
                x.de += largo;
                x.hasta += largo;
            } else if pos < x.hasta {
                x.hasta += largo;
            }
        }
    }

    /// Se borró [a, b).
    pub(crate) fn borrados(&mut self, a: usize, b: usize) {
        let mover = |p: usize| if p <= a { p } else if p >= b { p - (b - a) } else { a };
        for x in &mut self.e[..self.n] {
            x.de = mover(x.de);
            x.hasta = mover(x.hasta);
        }
        self.quedarse(|x| x.de < x.hasta);
    }
}

impl Editor<'_> {
    /// Marca el tramo [de, hasta) del texto. `false` si está vacío, se sale del texto o ya hay
    /// [`MAX_ETIQUETAS`].
    pub fn etiquetar(&mut self, de: usize, hasta: usize, tipo: TipoEtiqueta) -> bool {
        de < hasta && hasta <= self.n && self.etiquetas.poner(Etiqueta { de, hasta, tipo })
    }

    /// Marca la columna `col` de la línea `linea` (las dos desde 1) hasta el final de la
    /// palabra; cómodo para los errores de un lector que da línea y columna.
    pub fn etiquetar_en(&mut self, linea: u32, col: u32, tipo: TipoEtiqueta) -> bool {
        if linea == 0 || linea > self.total_lineas || col == 0 {
            return false;
        }
        let ini = self.offset_de_linea(linea - 1);
        let de = self.pos_de_columna(ini, col - 1);
        let fin = self.fin_linea(ini);
        let mut hasta = de;
        while hasta < fin && !self.buf[hasta].is_ascii_whitespace() {
            hasta += 1;
        }
        // Si cae en un blanco o al final, al menos un carácter (o el anterior).
        if hasta == de {
            if de < fin {
                hasta = self.siguiente(de);
            } else if de > ini {
                return self.etiquetar(self.anterior(de), de, tipo);
            }
        }
        self.etiquetar(de, hasta, tipo)
    }

    /// Quita las etiquetas de un tipo, o todas.
    pub fn limpiar_etiquetas(&mut self, tipo: Option<TipoEtiqueta>) {
        self.etiquetas.limpiar(tipo);
    }

    pub fn etiquetas(&self) -> &[Etiqueta] {
        self.etiquetas.todas()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{editor, txt};
    use std::vec;
    extern crate std;

    #[test]
    fn siguen_a_su_texto() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10 Q5");
        // «Q5» es un error.
        assert!(e.etiquetar(7, 9, TipoEtiqueta::Error));
        assert!(!e.etiquetar(5, 5, TipoEtiqueta::Error));
        assert!(!e.etiquetar(5, 100, TipoEtiqueta::Error));
        // Escribir antes la corre.
        e.ir_a(0, false);
        assert!(e.insertar(b"N1 "));
        assert_eq!(e.etiquetas()[0], Etiqueta { de: 10, hasta: 12, tipo: TipoEtiqueta::Error });
        // Escribir dentro la agranda; justo al final, no.
        e.ir_a(11, false);
        assert!(e.insertar(b"9"));
        assert_eq!((e.etiquetas()[0].de, e.etiquetas()[0].hasta), (10, 13));
        e.ir_a(13, false);
        assert!(e.insertar(b" "));
        assert_eq!(e.etiquetas()[0].hasta, 13);
        assert_eq!(txt(&e), "N1 G1 X10 Q95 ");
        // Deshacer también la mueve.
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert_eq!((e.etiquetas()[0].de, e.etiquetas()[0].hasta), (10, 12));
        // Borrar todo su texto la saca.
        e.ir_a(9, false);
        e.ir_a(12, true);
        assert!(e.retroceso());
        assert!(e.etiquetas().is_empty());
    }

    #[test]
    fn por_linea_y_columna_y_tope() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G0 X0\nG1 Q7 F100\n");
        assert!(e.etiquetar_en(2, 4, TipoEtiqueta::Aviso));
        assert_eq!(&e.texto()[e.etiquetas()[0].de..e.etiquetas()[0].hasta], b"Q7");
        // Al final de la línea: el último carácter.
        assert!(e.etiquetar_en(1, 6, TipoEtiqueta::Error));
        assert_eq!(&e.texto()[e.etiquetas()[1].de..e.etiquetas()[1].hasta], b"0");
        assert!(!e.etiquetar_en(9, 1, TipoEtiqueta::Error));
        e.limpiar_etiquetas(Some(TipoEtiqueta::Aviso));
        assert_eq!(e.etiquetas().len(), 1);
        e.limpiar_etiquetas(None);
        let mut puestas = 0;
        for i in 0..MAX_ETIQUETAS + 1 {
            if e.etiquetar(i % 17, 17, TipoEtiqueta::Error) {
                puestas += 1;
            }
        }
        // Las repetidas no ocupan lugar: entran las 17 distintas.
        assert_eq!(puestas, MAX_ETIQUETAS + 1);
        assert_eq!(e.etiquetas().len(), 17);
    }

    #[test]
    fn al_tope_lo_dice() {
        let mut b = vec![0u8; crate::bytes_memoria(4096)];
        let texto = "x".repeat(MAX_ETIQUETAS + 1);
        let mut e = editor(&mut b, &texto);
        for i in 0..MAX_ETIQUETAS {
            assert!(e.etiquetar(i, i + 1, TipoEtiqueta::Error));
        }
        assert!(!e.etiquetar(MAX_ETIQUETAS, MAX_ETIQUETAS + 1, TipoEtiqueta::Error));
    }
}
