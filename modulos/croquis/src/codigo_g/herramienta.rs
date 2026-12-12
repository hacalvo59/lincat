//! El encabezado del programa y los cambios de herramienta (LA-NORMA y CODIGO-W, «a prever el
//! encabezado»): con la herramienta asignada (el setup del taller, compartido por el CAM y el
//! CNC), todo va al comienzo; el operador lo deja o lo cambia. **Cambiar** una herramienta (sacarla
//! y poner otra) lleva la máquina al cero; **seleccionar** una montada es solo la orden T.

use super::numeros::corto;
use super::{linea, Resumen, SEGURO};
use crate::codigo_w::{Ajuste, Cambio, Compensa, Operacion, Programa};
use crate::cubo::Carril;
use core::fmt::Write;
use crate::MAX_CAPAS;

/// Lo que está puesto en la máquina mientras se escribe.
#[derive(Copy, Clone, Debug, Default)]
pub(super) struct Puesto {
    pub herramienta: u16,
    pub giro: u32,
}

/// **El encabezado**: la pieza, las herramientas del setup que usa el programa (en el orden del
/// proceso) y el estado inicial (mm, absolutas, plano XY, sin compensación, sin largo, sin ciclo).
pub(super) fn encabezado<W: Write>(prog: &Programa, carriles: &[Carril], out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    h.lineas += 1;
    out.write_str("(LINCAT · bloque ")?;
    for (i, l) in prog.lados.iter().enumerate() {
        if i > 0 {
            out.write_str(" x ")?;
        }
        corto(out, l.0)?;
    }
    out.write_str(")\n")?;
    // Las herramientas que usa, una vez cada una, en el orden del proceso (de las capas).
    let mut vistas = [0u16; MAX_CAPAS];
    let mut n = 0;
    for capa in 0..MAX_CAPAS as u8 {
        let t = prog.herramienta[capa as usize];
        if t != 0 && carriles.iter().any(|k| k.capa == capa) && !vistas[..n].contains(&t) {
            vistas[n] = t;
            n += 1;
        }
    }
    h.lineas += 1;
    if n == 0 {
        out.write_str("(sin herramientas asignadas: el operador las pone en el CNC)\n")?;
    } else {
        out.write_str("(herramientas del setup:")?;
        for (i, t) in vistas[..n].iter().enumerate() {
            write!(out, "{}T{t}", if i == 0 { " " } else { " · " })?;
        }
        out.write_str(")\n")?;
        linea(out, h, format_args!("(el operador las deja o las cambia; cambio {})", if prog.cambio == Cambio::Manual { "a mano" } else { "automático" }))?;
    }
    linea(out, h, format_args!("G21 G90 G17 G40 G49 G80"))
}

/// El comentario de una capa: qué se hace, a qué profundidad, y con qué (o que lo pone el operador).
/// `pasadas`: el vaciado va con las pasadas del generador de trayectorias (si no, el borde).
pub(super) fn comentario<W: Write>(a: &Ajuste, pasadas: bool, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    h.lineas += 1;
    write!(out, "({} a ", a.operacion.nombre())?;
    corto(out, -a.prof.0)?;
    out.write_str(" mm")?;
    if a.herramienta != 0 {
        write!(out, " con la T{} del setup", a.herramienta)?;
        if a.compensa != Compensa::No {
            write!(out, ", compensación {}", a.compensa.nombre())?;
        }
        if a.operacion == Operacion::Vaciado {
            out.write_str(if pasadas { "; las pasadas del generador de trayectorias" } else { "; solo el borde, las pasadas las arma el CNC" })?;
        }
        out.write_str(": el operador la deja o la cambia)\n")
    } else {
        out.write_str(match a.operacion {
            Operacion::Contorno => ": el operador pone la herramienta, el offset, el lado y el avance)\n",
            Operacion::Vaciado => ": el borde; las pasadas las arma el CNC con la herramienta que elija el operador)\n",
            Operacion::Grabado => ", sobre la línea: el operador pone la herramienta y el avance)\n",
            Operacion::Perforado => ": el operador pone la broca y el avance)\n",
        })
    }
}

/// **Preparar la máquina** para una capa: si pide otra herramienta, el cambio (subir, cero de
/// máquina, parar, cambiar, largo); si pide otro giro, el husillo.
pub(super) fn preparar<W: Write>(prog: &Programa, a: &Ajuste, puesto: &mut Puesto, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    if a.herramienta != 0 && a.herramienta != puesto.herramienta {
        let t = a.herramienta;
        linea(out, h, format_args!("G0 Z{SEGURO}"))?;
        linea(out, h, format_args!("G53 G0 Z0"))?;
        linea(out, h, format_args!("G53 G0 X0 Y0"))?;
        linea(out, h, format_args!("M5"))?;
        match prog.cambio {
            Cambio::Automatico => linea(out, h, format_args!("T{t} M6"))?,
            Cambio::Manual => linea(out, h, format_args!("M0 (cambiar a mano a la herramienta T{t} y seguir)"))?,
        }
        linea(out, h, format_args!("G43 H{t}"))?;
        h.cambios += 1;
        *puesto = Puesto { herramienta: t, giro: 0 };
    }
    if a.giro != 0 && a.giro != puesto.giro {
        linea(out, h, format_args!("S{} M3", a.giro))?;
        puesto.giro = a.giro;
    }
    Ok(())
}
