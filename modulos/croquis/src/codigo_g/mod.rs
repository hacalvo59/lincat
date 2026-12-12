//! **El código G desde el cubo** (2026-12-06): el tensor de texto lee los carriles cargados y
//! escribe el maquinado **cara por cara y, en cada cara, en el orden del proceso** (el de las
//! capas). Escribir decimales es la acción de este tensor (LA-NORMA).
//!
//! - **Sin herramienta asignada:** la geometría a su profundidad y un comentario por capa que dice
//!   qué pone el operador (la herramienta, el offset, el lado, el avance).
//! - **Con la herramienta del setup del taller** (el código W: HERRAMIENTA, COMPENSA, GIRO,
//!   AVANCE, CAMBIO): el encabezado con las herramientas; el cambio cada vez que el proceso pide
//!   otra (subir, cero de máquina, parar, cambiar a mano o automático, largo); el giro; el avance;
//!   y la compensación entrando sobre una recta. El operador lo deja o lo cambia.
//!
//! Un módulo por responsabilidad: `numeros` (los decimales), `herramienta` (el encabezado y los
//! cambios), `recorrido` (un carril: la bajada, los tramos, la compensación, el agujero),
//! `vaciado` (el enchufe de las pasadas de un vaciado con herramienta: las figuras leídas del cubo).
//! Sin asignación dinámica: escribe en cualquier `core::fmt::Write`.

mod herramienta;
mod numeros;
mod recorrido;
mod vaciado;
#[cfg(test)]
mod pruebas;

pub use vaciado::Pasadas;

use crate::codigo_w::{Operacion, Programa};
use crate::cubo::{Carril, Tipo};
use crate::MAX_CAPAS;
use core::fmt::Write;
use motor::q64::Punto2;
use tensor::maya::cara;
use tensor::secuencia::Pedazo;

/// La altura segura de los rápidos (mm sobre la cara).
const SEGURO: i64 = 5;
/// El plano R de los ciclos de perforado: desde dónde empieza a avanzar (mm sobre la cara).
const PLANO_R: i64 = 1;

/// Lo escrito.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Resumen {
    pub caras: usize,
    pub lineas: usize,
    pub agujeros: usize,
    /// Cambios de herramienta (con la máquina al cero).
    pub cambios: usize,
}

/// Una línea entera.
fn linea<W: Write>(out: &mut W, h: &mut Resumen, args: core::fmt::Arguments) -> core::fmt::Result {
    h.lineas += 1;
    out.write_fmt(args)?;
    out.write_char('\n')
}

/// **Escribir el código G** de los carriles cargados (`croquis::cubo::cargar`): `pedazos[k]` son
/// los pedazos del carril `carriles[k]` (con su punta final), `tablas` las tablas de lectura. Los
/// vaciados salen con su borde (sin pasadas: ver [`escribir_con`]).
pub fn escribir<W: Write>(prog: &Programa, carriles: &[Carril], pedazos: &[&[Pedazo]], tablas: &[&[Punto2]], out: &mut W) -> Result<Resumen, core::fmt::Error> {
    escribir_con(prog, carriles, pedazos, tablas, None, out)
}

/// Cuántos carriles de una capa, en una cara, se juntan para un vaciado.
const MAX_CARRILES_VACIADO: usize = 512;

/// **Escribir el código G** con el enchufe de las pasadas de los vaciados con herramienta
/// (`pasadas`; `None` = el borde).
pub fn escribir_con<W: Write>(prog: &Programa, carriles: &[Carril], pedazos: &[&[Pedazo]], tablas: &[&[Punto2]], mut pasadas: Option<&mut dyn Pasadas>, out: &mut W) -> Result<Resumen, core::fmt::Error> {
    let mut h = Resumen::default();
    let k = 64 + prog.maya.celda_bits();
    let casilla_de = |v: &[Pedazo]| {
        let p = v[0].en(tablas, 0);
        prog.maya.casilla((p.x.0 >> k) as i64, (p.y.0 >> k) as i64)
    };
    herramienta::encabezado(prog, carriles, out, &mut h)?;
    let mut puesto = herramienta::Puesto::default();
    for cas in 0..6u8 {
        if !(0..carriles.len()).any(|i| casilla_de(pedazos[i]) == cas) {
            continue;
        }
        h.caras += 1;
        linea(out, &mut h, format_args!("(cara {}: el operador pone el origen de esta cara)", cara::NOMBRES[cas as usize]))?;
        let lugar = recorrido::Lugar { tablas, origen: prog.maya.origen(cas).unwrap_or([0, 0]) };
        // El orden del proceso: las capas en su orden; en cada capa, sus carriles.
        for capa in 0..MAX_CAPAS as u8 {
            let de_la_capa = |i: &usize| carriles[*i].capa == capa && casilla_de(pedazos[*i]) == cas;
            if !(0..carriles.len()).any(|i| de_la_capa(&i)) {
                continue;
            }
            let a = prog.ajuste(capa);
            // El vaciado con herramienta y enchufe: las pasadas, con todas las figuras de la capa
            // juntas (el borde y sus islas).
            let mut hechas = false;
            if let (Operacion::Vaciado, true, Some(enchufe)) = (a.operacion, a.herramienta != 0, pasadas.as_deref_mut()) {
                let mut juntos: [(&Carril, &[Pedazo]); MAX_CARRILES_VACIADO] = [(&carriles[0], &[]); MAX_CARRILES_VACIADO];
                let mut nj = 0;
                for i in (0..carriles.len()).filter(de_la_capa) {
                    if nj < MAX_CARRILES_VACIADO {
                        juntos[nj] = (&carriles[i], pedazos[i]);
                    }
                    nj += 1;
                }
                let n = if nj <= MAX_CARRILES_VACIADO { vaciado::figuras(&juntos[..nj], &lugar, enchufe.figuras()) } else { None };
                herramienta::comentario(&a, n.is_some(), out, &mut h)?;
                herramienta::preparar(prog, &a, &mut puesto, out, &mut h)?;
                match n {
                    Some(n) if n > 0 => hechas = enchufe.vaciar(&a, n, out, &mut h.lineas)?,
                    Some(_) => hechas = true,
                    None => linea(out, &mut h, format_args!("(el vaciado tiene más figuras de las que caben: solo el borde)"))?,
                }
                if hechas {
                    continue;
                }
            } else {
                herramienta::comentario(&a, false, out, &mut h)?;
                herramienta::preparar(prog, &a, &mut puesto, out, &mut h)?;
            }
            for i in (0..carriles.len()).filter(de_la_capa) {
                if carriles[i].tipo == Tipo::Agujero {
                    recorrido::agujero(pedazos[i], &a, &lugar, out, &mut h)?;
                } else {
                    recorrido::carril(&carriles[i], pedazos[i], &a, &lugar, out, &mut h)?;
                }
            }
        }
    }
    // El pie: arriba, el husillo parado, fin del programa.
    linea(out, &mut h, format_args!("G0 Z{SEGURO}"))?;
    linea(out, &mut h, format_args!("M5"))?;
    linea(out, &mut h, format_args!("M30"))?;
    Ok(h)
}
