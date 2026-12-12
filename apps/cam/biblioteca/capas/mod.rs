//! **El proceso del CAM por capas** (paso 4, 2026-12-06; LA-NORMA: el CAM dibuja y entrega el
//! maquinado por capas). Cada capa del dibujo tiene su **ajuste** (`codigo_w::Ajuste`): la
//! operación (contorno, vaciado, perforado, grabado), la profundidad y, si el taller la asigna, la
//! herramienta del setup con su compensación, su giro y su avance (el operador la deja o la cambia
//! en el CNC). **El orden de las capas es el orden del proceso.**
//!
//! - `lista`: la lista de capas que edita el diálogo (proponer, guardar junto al dibujo, el proceso).
//! - `operacion`: del proceso de operaciones de siempre a la lista de capas.
//! - `leer`: del DXF y sus capas (o de las figuras ya leídas) al croquis sobre la maya, en la
//!   cara elegida, acondicionado.
//! - `salida`: el código W y el código G desde el cubo.
//! - `vaciado`: las pasadas de los vaciados con la herramienta del setup (el generador de
//!   trayectorias), enchufadas al código G desde el cubo.
//! - `vista`: el cubo en la interfaz: leer el código W, las caras de la maya y lo que leen los
//!   cubos, para dibujar.
//! - `espacio`: el croquis y los búferes, repartidos en un bloque de bytes que se reserva una vez.
//! - [`generar`]: todo de una vez, desde el proceso por capas y las figuras ya leídas.
//!
//! Sin asignación dinámica: registros fijos y búferes que da quien usa el proceso.

mod espacio;
mod leer;
mod lista;
mod operacion;
mod salida;
mod vaciado;
mod vista;
#[cfg(test)]
mod pruebas;

pub use leer::{dxf_a_croquis, figuras_a_croquis, ErrorCapas, Leido};
pub use lista::{ErrorLista, FilaCapa, ListaCapas};
pub use operacion::{desde_proceso, lista_desde_proceso, Traducido};
pub use espacio::{bytes_memoria, Espacio};
pub use salida::{escribir_g, escribir_w, EnBytes, ErrorSalida};
pub use vaciado::PasadasTaller;
pub use vista::{caras, leer_w, trazos, CaraVista, TrazoVista};
pub use croquis::codigo_w::ErrorW;

use crate::proceso::PuntoCapa;
use croquis::codigo_g::Resumen;
pub use croquis::codigo_w::{Ajuste, Cambio, Compensa, Operacion, Programa};
use dibujo::contorno::Elemento;
use taller::biblioteca::Biblioteca;
use fijos::nombre::Nombre;
use motor::q64::Q64;
use tensor::maya::Maya;

/// Cuántas capas puede tener un proceso.
pub const MAX_CAPAS: usize = 16;

/// Una capa del dibujo y su ajuste.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CapaDibujo {
    pub nombre: Nombre,
    pub ajuste: Ajuste,
}

/// **El proceso por capas**: la pieza, dónde va el dibujo (la cara de la maya), cómo se cambia la
/// herramienta y las capas en el orden del proceso.
#[derive(Copy, Clone, Debug)]
pub struct ProcesoCapas {
    pub lados: [Q64; 3],
    pub maya: Maya,
    /// La cara de la maya donde va el dibujo (`maya::cara`).
    pub cara: u8,
    pub cambio: Cambio,
    capas: [CapaDibujo; MAX_CAPAS],
    n: usize,
}

impl ProcesoCapas {
    /// Un proceso vacío para un bloque de `lados`, con el dibujo en la cara `cara` (la cruz, con
    /// celdas de 2^k mm que alcancen para el lado más grande).
    pub fn nuevo(lados: [Q64; 3], cara: u8) -> ProcesoCapas {
        let mayor = lados.iter().map(|l| (l.0 >> 64) as i64).max().unwrap_or(0).max(1) as u64;
        let celda = (64 - (mayor - 1).leading_zeros()).max(1) as u8;
        ProcesoCapas {
            lados,
            maya: Maya::estandar(celda),
            cara,
            cambio: Cambio::Automatico,
            capas: [CapaDibujo { nombre: Nombre::VACIO, ajuste: Ajuste::INICIAL }; MAX_CAPAS],
            n: 0,
        }
    }

    /// Agrega una capa al final del proceso. Una capa del dibujo puede estar varias veces (por
    /// ejemplo, vaciar a 3 mm y después recortar pasante): sus figuras van a cada una.
    pub fn agregar(&mut self, nombre: &str, ajuste: Ajuste) -> Result<(), ErrorCapas> {
        if self.n == MAX_CAPAS {
            return Err(ErrorCapas::DemasiadasCapas);
        }
        self.capas[self.n] = CapaDibujo { nombre: Nombre::nuevo(nombre), ajuste };
        self.n += 1;
        Ok(())
    }

    /// Las capas, en el orden del proceso.
    pub fn capas(&self) -> &[CapaDibujo] {
        &self.capas[..self.n]
    }

    /// Los lugares en el proceso de una capa del dibujo.
    pub fn buscar<'b>(&'b self, nombre: &'b Nombre) -> impl Iterator<Item = usize> + 'b {
        self.capas().iter().enumerate().filter(move |(_, c)| c.nombre == *nombre).map(|(i, _)| i)
    }
}

/// Lo que dio [`generar`].
#[derive(Copy, Clone, Debug)]
pub struct Generado {
    pub leido: Leido,
    pub resumen: Resumen,
    /// Vaciados con sus pasadas, y los que salieron con el borde (sin ficha o sin lugar).
    pub vaciados: usize,
    pub vaciados_con_borde: usize,
    /// El programa del croquis (queda en `Espacio::croquis`), para escribir su código W.
    pub programa: Programa,
}

/// **Generar desde los cubos**: arma el croquis del proceso `p` con las figuras ya leídas y escribe
/// el código G en `g`; los vaciados con herramienta van con sus pasadas (el setup del taller).
pub fn generar<W: core::fmt::Write>(esp: &mut Espacio, p: &ProcesoCapas, biblioteca: &Biblioteca, elementos: &[Elemento], puntos: &[PuntoCapa], g: &mut W) -> Result<Generado, ErrorCapas> {
    let (programa, leido) = figuras_a_croquis(elementos, puntos, p, esp.octavo, esp.croquis)?;
    let mut r = escribir_desde_croquis(esp, &programa, biblioteca, g)?;
    r.leido = leido;
    Ok(r)
}

/// **El código G del croquis que ya está en el espacio** (armado o leído del código W), con las
/// pasadas de los vaciados con herramienta.
pub fn escribir_desde_croquis<W: core::fmt::Write>(esp: &mut Espacio, programa: &Programa, biblioteca: &Biblioteca, g: &mut W) -> Result<Generado, ErrorCapas> {
    let (c, octavo, mut b, tabla, figuras, contornos) = esp.partes();
    let mut enchufe = PasadasTaller::nuevo(biblioteca, figuras, contornos);
    let resumen = escribir_g(c, programa, octavo, &mut b, tabla, Some(&mut enchufe), g).map_err(ErrorCapas::Salida)?;
    Ok(Generado { leido: Leido::default(), resumen, vaciados: enchufe.hechos, vaciados_con_borde: enchufe.con_borde, programa: *programa })
}
