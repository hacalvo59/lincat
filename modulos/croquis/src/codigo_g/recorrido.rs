//! Escribir un carril: la bajada, los tramos (recta G1; arco de círculo G2/G3, el círculo entero en
//! dos medias vueltas; elipse en cuerdas de flecha ≤ 1 µm), el agujero (G81) y, con herramienta y
//! compensación asignadas, **la entrada de la compensación sobre una recta** (los controles no la
//! arrancan ni la anulan en un arco): en un contorno cerrado, desde el medio de su recta más
//! larga; en un círculo, desde el centro.

use super::numeros::{casillas_por_cuerda, corto, mm4};
use super::{linea, Resumen, PLANO_R, SEGURO};
use crate::codigo_w::{Ajuste, Compensa};
use crate::cubo::{Carril, Tipo};
use core::fmt::Write;
use motor::q64::{Ancho, Punto2 as P64};
use tensor::canales::VUELTA;
use tensor::secuencia::Pedazo;

/// Dónde se escribe: las tablas de lectura y el origen de la cara en el lienzo (Q64: lo que
/// se lee del cubo se escribe con un solo redondeo).
pub(super) struct Lugar<'a> {
    pub tablas: &'a [&'a [P64]],
    pub origen: [i128; 2],
}

impl Lugar<'_> {
    fn l(&self, p: P64) -> (i128, i128) {
        (p.x.0 - self.origen[0], p.y.0 - self.origen[1])
    }
}

/// Un movimiento en el plano: «{antes}{cmd} X… Y… [I… J…]».
fn mov<W: Write>(out: &mut W, h: &mut Resumen, antes: &str, cmd: &str, p: (i128, i128), ij: Option<(i128, i128)>) -> core::fmt::Result {
    h.lineas += 1;
    write!(out, "{antes}{cmd} X")?;
    mm4(out, p.0)?;
    out.write_str(" Y")?;
    mm4(out, p.1)?;
    if let Some((i, j)) = ij {
        out.write_str(" I")?;
        mm4(out, i)?;
        out.write_str(" J")?;
        mm4(out, j)?;
    }
    out.write_char('\n')
}

/// Un pedazo entero (o una recta hasta `hasta`, en casillas Q64), con `antes` en su primera línea.
fn pedazo<W: Write>(p: &Pedazo, hasta: Option<i64>, antes: &str, lugar: &Lugar, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    let t = lugar.tablas;
    let n = p.cuantos.abs();
    let (rx, ry) = p.radios_en(t);
    if p.es_arco() && rx == ry {
        let ce = lugar.l(p.centro_en(t));
        let partes = if n == VUELTA { 2 } else { 1 };
        for m in 0..partes {
            let ini = lugar.l(p.en(t, (m * n << 32) / partes));
            let f = lugar.l(p.en(t, ((m + 1) * n << 32) / partes));
            mov(out, h, if m == 0 { antes } else { "" }, if p.cuantos > 0 { "G3" } else { "G2" }, f, Some((ce.0 - ini.0, ce.1 - ini.1)))?;
        }
    } else if p.es_arco() {
        // Las cuerdas se cuentan con el radio en Q64 (es una cantidad, no una medida).
        let por = casillas_por_cuerda(rx.0.max(ry.0));
        let cuerdas = (n + por - 1) / por;
        for j in 1..=cuerdas {
            mov(out, h, if j == 1 { antes } else { "" }, "G1", lugar.l(p.en(t, ((j * n) << 32) / cuerdas)), None)?;
        }
    } else {
        mov(out, h, antes, "G1", lugar.l(p.en(t, hasta.unwrap_or(n << 32))), None)?;
    }
    Ok(())
}

/// La bajada a la profundidad, con el avance si el setup lo da.
fn bajar<W: Write>(a: &Ajuste, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    h.lineas += 1;
    out.write_str("G1 Z")?;
    mm4(out, a.prof.0)?;
    if a.avance.0 != 0 {
        out.write_str(" F")?;
        corto(out, a.avance.0)?;
    }
    out.write_char('\n')
}

/// **El agujero**: G81 X Y Z R (el fondo y el plano desde donde avanza), con el avance si lo hay.
pub(super) fn agujero<W: Write>(v: &[Pedazo], a: &Ajuste, lugar: &Lugar, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    let p = lugar.l(v[0].en(lugar.tablas, 0));
    h.lineas += 1;
    out.write_str("G81 X")?;
    mm4(out, p.0)?;
    out.write_str(" Y")?;
    mm4(out, p.1)?;
    out.write_str(" Z")?;
    mm4(out, a.prof.0)?;
    write!(out, " R{PLANO_R}")?;
    if a.avance.0 != 0 {
        out.write_str(" F")?;
        corto(out, a.avance.0)?;
    }
    out.write_char('\n')?;
    h.agujeros += 1;
    linea(out, h, format_args!("G80"))
}

/// **Un carril** (contorno, vaciado o grabado), con la entrada de la compensación si la capa la
/// pide y tiene herramienta.
pub(super) fn carril<W: Write>(ca: &Carril, v: &[Pedazo], a: &Ajuste, lugar: &Lugar, out: &mut W, h: &mut Resumen) -> core::fmt::Result {
    let t = lugar.tablas;
    let n = v.len() - 1;
    let pide = a.compensa != Compensa::No && a.herramienta != 0;
    let mut letra = [0u8; 16];
    let antes = {
        let mut f = super::numeros::Fijo { b: &mut letra, n: 0 };
        let _ = write!(f, "{} D{} ", if a.compensa == Compensa::Izquierda { "G41" } else { "G42" }, a.herramienta);
        f.n
    };
    let antes = core::str::from_utf8(&letra[..antes]).unwrap_or("");
    let es_recta = |p: &Pedazo| !p.es_arco() && p.cuantos != 0;
    let cerrado = n > 0 && v[0].en(t, 0) == v[n - 1].en(t, v[n - 1].cuantos.abs() << 32);
    // La recta más larga, para entrar la compensación desde su medio.
    let larga = (0..n).filter(|&k| es_recta(&v[k])).max_by_key(|&k| {
        // El cuadrado del largo, exacto en 256 bits (los cuadrados de un Q64 no entran en 128).
        let (p, q) = (v[k].en(t, 0), v[k].en(t, 1 << 32));
        let (dx, dy) = (q.x.0 - p.x.0, q.y.0 - p.y.0);
        let m = Ancho::mul(dx, dx).sumar(Ancho::mul(dy, dy)).magnitud();
        (m.alto, m.bajo)
    });
    linea(out, h, format_args!("G0 Z{SEGURO}"))?;
    if pide && ca.tipo == Tipo::Circulo {
        // El círculo: desde el centro, una recta hasta el borde con la compensación, la vuelta,
        // y de vuelta al centro anulándola.
        let ce = lugar.l(v[0].centro_en(t));
        mov(out, h, "", "G0", ce, None)?;
        bajar(a, out, h)?;
        mov(out, h, antes, "G1", lugar.l(v[0].en(t, 0)), None)?;
        pedazo(&v[0], None, "", lugar, out, h)?;
        mov(out, h, "G40 ", "G1", ce, None)?;
    } else if let (true, true, Some(j)) = (pide, cerrado, larga) {
        // El contorno cerrado: desde el medio de su recta más larga hasta su fin con la
        // compensación, la vuelta entera, y la primera mitad de esa recta.
        mov(out, h, "", "G0", lugar.l(v[j].en(t, 1 << 31)), None)?;
        bajar(a, out, h)?;
        pedazo(&v[j], None, antes, lugar, out, h)?;
        for k in (j + 1..n).chain(0..j) {
            pedazo(&v[k], None, "", lugar, out, h)?;
        }
        pedazo(&v[j], Some(1 << 31), "", lugar, out, h)?;
        linea(out, h, format_args!("G40"))?;
    } else {
        let entra = pide && es_recta(&v[0]);
        if pide && !entra {
            linea(out, h, format_args!("(sin una recta para entrar la compensación: el operador la revisa)"))?;
        }
        mov(out, h, "", "G0", lugar.l(v[0].en(t, 0)), None)?;
        bajar(a, out, h)?;
        for (k, p) in v[..n].iter().enumerate() {
            if p.cuantos != 0 {
                pedazo(p, None, if k == 0 && entra { antes } else { "" }, lugar, out, h)?;
            }
        }
        if entra {
            linea(out, h, format_args!("G40"))?;
        }
    }
    linea(out, h, format_args!("G0 Z{SEGURO}"))
}
