//! Las reglas de acomodo que comparten los ejemplos de las filas (tres_botones, fila_mezclada):
//! lo que cada widget guarda en la casilla libre de su capa 0 (la 31) y cómo la fila reparte su
//! espacio leyéndolo. El vocabulario es el de acomodo del escritorio (estirar, alinear, mínimo);
//! el reparto es nuestro.
//!
//! ```text
//!  casilla 31 de la capa 0 (128 bits)
//!  bit 0      estirar a lo ancho     (hexpand)
//!  bit 1      estirar a lo alto      (vexpand)
//!  bits 2-4   alinear a lo ancho     (halign: 0 llenar, 1 inicio, 2 fin, 3 centro)
//!  bits 5-7   alinear a lo alto      (valign)
//!  bits 8-23  ancho mínimo           (width-request)
//!  bits 24-39 alto mínimo            (height-request)
//! ```

#![allow(dead_code)]
/// Cómo se alinea un widget en el espacio que le tocó (los mismos números que GTK).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alinear {
    Llenar = 0,
    Inicio = 1,
    Fin = 2,
    Centro = 3,
}

impl Alinear {
    fn de(v: u128) -> Alinear {
        match v & 7 {
            1 => Alinear::Inicio,
            2 => Alinear::Fin,
            3 => Alinear::Centro,
            _ => Alinear::Llenar,
        }
    }
}

/// Las propiedades de acomodo de un widget: lo que va en su casilla 31.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Acomodo {
    pub estirar_ancho: bool,
    pub estirar_alto: bool,
    pub alinear_ancho: Alinear,
    pub alinear_alto: Alinear,
    pub minimo: (u16, u16),
}

impl Acomodo {
    pub fn bits(&self) -> u128 {
        self.estirar_ancho as u128
            | (self.estirar_alto as u128) << 1
            | (self.alinear_ancho as u128) << 2
            | (self.alinear_alto as u128) << 5
            | (self.minimo.0 as u128) << 8
            | (self.minimo.1 as u128) << 24
    }

    pub fn de(b: u128) -> Acomodo {
        Acomodo {
            estirar_ancho: b & 1 != 0,
            estirar_alto: b & 2 != 0,
            alinear_ancho: Alinear::de(b >> 2),
            alinear_alto: Alinear::de(b >> 5),
            minimo: ((b >> 8) as u16, (b >> 24) as u16),
        }
    }
}

/// La fila: lo que decide el contenedor (en GTK, las propiedades de la caja).
#[derive(Copy, Clone)]
pub struct Fila {
    pub pareja: bool,
    pub separacion: u32,
    pub margen: u32,
}

/// Cuántos hijos reparte una fila como mucho.
pub const MAX_HIJOS: usize = 8;

/// Por qué no se pudo repartir.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NoEntra {
    /// La fila necesita al menos este ancho × alto.
    Espacio(u32, u32),
    /// Más hijos que `MAX_HIJOS`, o menos lugares que hijos.
    Hijos,
}

/// Lo mínimo que necesita la fila para que entren todos.
pub fn minimo_fila(f: &Fila, hijos: &[Acomodo]) -> (u32, u32) {
    let n = hijos.len() as u32;
    let anchos = hijos.iter().map(|h| h.minimo.0 as u32);
    let ancho = if f.pareja { anchos.max().unwrap_or(0) * n } else { anchos.sum() };
    let alto = hijos.iter().map(|h| h.minimo.1 as u32).max().unwrap_or(0);
    (ancho + f.separacion * n.saturating_sub(1) + 2 * f.margen, alto + 2 * f.margen)
}

/// Dónde queda un widget en el espacio `(desde, largo)` que le tocó, según cómo se alinea y lo
/// que mide (su mínimo).
pub fn alinear(desde: u32, largo: u32, mide: u32, a: Alinear) -> (u32, u32) {
    let mide = mide.min(largo);
    match a {
        Alinear::Llenar => (desde, largo),
        Alinear::Inicio => (desde, mide),
        Alinear::Fin => (desde + largo - mide, mide),
        Alinear::Centro => (desde + (largo - mide) / 2, mide),
    }
}

/// Reparte una fila de `ancho` × `alto` entre los `hijos`, como la fila de GTK: si es pareja,
/// cada uno recibe la misma parte; si no, cada uno su mínimo y lo que sobra entre los que se
/// estiran. Lo que no se divide justo (un píxel o dos) va a los primeros. Después cada uno se
/// alinea en su parte. Si no entran, o son más de `MAX_HIJOS`, lo dice.
pub fn repartir(f: &Fila, hijos: &[Acomodo], (ancho, alto): (u32, u32), lugares: &mut [[u32; 4]]) -> Result<(), NoEntra> {
    if hijos.len() > MAX_HIJOS || lugares.len() < hijos.len() {
        return Err(NoEntra::Hijos);
    }
    let minimo = minimo_fila(f, hijos);
    if ancho < minimo.0 || alto < minimo.1 {
        return Err(NoEntra::Espacio(minimo.0, minimo.1));
    }
    let n = hijos.len() as u32;
    let espacio = ancho - 2 * f.margen - f.separacion * n.saturating_sub(1);
    let alto_util = alto - 2 * f.margen;
    let mut partes = [0u32; MAX_HIJOS];
    if f.pareja {
        for (k, p) in partes[..hijos.len()].iter_mut().enumerate() {
            *p = espacio / n + ((k as u32) < espacio % n) as u32;
        }
    } else {
        let sobra = espacio - hijos.iter().map(|h| h.minimo.0 as u32).sum::<u32>();
        let estiran = hijos.iter().filter(|h| h.estirar_ancho).count() as u32;
        let mut k_estira = 0;
        for (k, h) in hijos.iter().enumerate() {
            partes[k] = h.minimo.0 as u32;
            if h.estirar_ancho {
                partes[k] += sobra / estiran + (k_estira < sobra % estiran) as u32;
                k_estira += 1;
            }
        }
    }
    let mut x = f.margen;
    for (k, h) in hijos.iter().enumerate() {
        let (lx, lw) = alinear(x, partes[k], h.minimo.0 as u32, h.alinear_ancho);
        // A lo alto la fila es una sola: cada uno tiene todo el alto y se alinea en él (si no se
        // estira, se queda en su mínimo aunque diga llenar).
        let alinear_alto = if h.estirar_alto { h.alinear_alto } else if h.alinear_alto == Alinear::Llenar { Alinear::Inicio } else { h.alinear_alto };
        let (ly, lh) = alinear(f.margen, alto_util, h.minimo.1 as u32, alinear_alto);
        lugares[k] = [lx, ly, lw, lh];
        x += partes[k] + f.separacion;
    }
    Ok(())
}
