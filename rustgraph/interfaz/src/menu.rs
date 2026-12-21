//! Los menús de una app como tablas estáticas (`&'static [ItemMenu]`, sin memoria dinámica):
//! cada orden con su número, su atajo y su raya. La barra del catálogo
//! ([`crate::barra_menus`]) y el lanzador ([`crate::lanzador`]) se arman con ellas.
//!
//! Acá está también la caja flotante de los menús, que dibuja `capas` para las cajas que se abren
//! encima (la desplegable, el contextual, la caja del borde…), para que todo se vea igual.

use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};

/// La caja flotante de los menús, capa por capa: la sombra, el fondo y el borde solo si su capa
/// está encendida (así un widget con la capa Sombra apagada, como en el tema de CNC, no la
/// pinta).
pub fn pintar_caja_por_capas(s: &Surface, p: &Paleta, d: Rect, sombra: bool, fondo: bool, borde: bool) {
    let negro = Rgb::new(0, 0, 0);
    let color_fondo = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 14) } else { p.vista };
    let mut caja = Estilo::vacio();
    if sombra {
        caja = caja.con(Capa::Sombra { dx: 0, dy: 3, blur: 12, spread: 0, color: negro, alpha: if p.oscura { 150 } else { 70 } }, NORMAL);
    }
    if fondo {
        caja = caja.con(Capa::Relleno(Pintura::Solido(color_fondo)), NORMAL);
    }
    if borde {
        caja = caja.con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
    }
    s.pintar_estilo(d, 10, &caja, NORMAL);
}

/// El margen de cada opción de una caja (menú o caja del borde).
pub const MARGEN_OPCION: i32 = 12;

/// Alto de la barra de menús.
pub const ALTO_BARRA: u32 = 44;
/// Ids de ítem válidos: 0..MAX_ID.
pub const MAX_ID: u16 = 256;

/// Un ítem del menú.
#[derive(Copy, Clone, Debug)]
pub struct ItemMenu {
    pub texto: &'static str,
    /// Atajo que se muestra a la derecha ("Ctrl+S"). Solo informativo.
    pub atajo: &'static str,
    pub id: u16,
    /// Línea divisoria antes de este ítem.
    pub separador: bool,
}

impl ItemMenu {
    /// Un ítem con su número. El número va de 0 a [`MAX_ID`] − 1: en una constante, otro no
    /// compila.
    pub const fn nuevo(texto: &'static str, atajo: &'static str, id: u16) -> Self {
        assert!(id < MAX_ID, "el número de un ítem de menú va de 0 a 255 (MAX_ID)");
        Self { texto, atajo, id, separador: false }
    }
    pub const fn con_separador(mut self) -> Self {
        self.separador = true;
        self
    }
}

/// Un menú de la barra.
#[derive(Copy, Clone, Debug)]
pub struct Menu {
    pub titulo: &'static str,
    pub items: &'static [ItemMenu],
}
