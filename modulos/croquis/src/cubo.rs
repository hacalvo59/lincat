//! **El croquis en el cubo** (la carga): de un croquis resuelto a los carriles de cubos, sin
//! copiar la geometría (LA-NORMA, 2 quater). Sin asignación dinámica: quien carga da los búferes.
//!
//! - **Acondicionar** ([`acondicionar`]): las puntas de cada arco a su casilla exacta de la
//!   vuelta, con el radio de su cota.
//! - **Cargar** ([`cargar`]): un carril por cadena de rectas y arcos (encadenadas por sus puntos),
//!   por círculo, por agujero (un punto suelto: la bajada la pone el perfil) y por trazo de texto
//!   (las letras ancladas a su punto). Las rectas y los centros van por número de punto, los
//!   radios por número de entidad (la tabla de radios), los vértices de las letras relativos a
//!   su punto.
//! - **La casilla de una dirección** ([`casilla`]): en enteros, sin decimales (el octavo por
//!   signos; dentro del octavo, la tabla por productos cruzados).
//!
//! Las tablas que leen los carriles: 0 los puntos del croquis, 1 el octavo de la vuelta, 2 los
//! radios, 3 los vértices de las letras.

use crate::{Croquis, Forma, MAX_ENTIDADES};
// El croquis y las tablas que lee el tensor (el octavo, los radios, las letras) son Q64.
use motor::q64::{Ancho, Punto2, Q64};
use tensor::canales::{en_vuelta, Tramo, OCTAVO, VUELTA};
use tensor::glifos::{CargaGlifos, Trazo};
use tensor::secuencia::{punta_final, Pedazo};
use fuente::comandos_caracter;

pub const PUNTOS: u8 = 0;
pub const OCT: u8 = 1;
pub const RADIOS: u8 = 2;
pub const TEXTO: u8 = 3;
/// Espacio entre letras al grabar (1/16 de unidad de la fuente).
pub const ESPACIADO: i64 = 13;

/// Qué recorre un carril.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Tipo {
    #[default]
    Cadena,
    Circulo,
    /// Un punto suelto: el agujero (quieto en el plano; la bajada la pone el perfil).
    Agujero,
    Texto,
}

/// Un carril: sus pedazos `ini .. ini + n` (con la punta final), qué es, su capa (la
/// profundidad) y la entidad de la que sale.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Carril {
    pub ini: usize,
    pub n: usize,
    pub tipo: Tipo,
    pub capa: u8,
    pub entidad: u16,
}

/// Los búferes de la carga.
pub struct Buferes<'a> {
    pub pedazos: &'a mut [Pedazo],
    pub carriles: &'a mut [Carril],
    /// Uno por entidad (el radio de los arcos y círculos).
    pub radios: &'a mut [Punto2],
    pub texto: &'a mut [Punto2],
    /// Para la carga de las letras.
    pub tramos: &'a mut [Tramo],
    pub trazos: &'a mut [Trazo],
}

/// Cuánto se usó de cada búfer.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Cargado {
    pub pedazos: usize,
    pub carriles: usize,
    pub radios: usize,
    pub texto: usize,
}

/// Lo que no se pudo cargar.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorCarga {
    SinLugar,
    /// Una altura de texto que no es 10·2ᵏ mm (la escala es correr bits).
    Altura,
}

/// **La casilla de la vuelta** (1/16 de grado) de la dirección (x, y), en enteros: el octavo por
/// signos y por cuál es mayor; dentro del octavo, la última casilla de la tabla que no pasa la
/// dirección (producto cruzado) y, de ella y la siguiente, la más cercana.
pub fn casilla(octavo: &[Punto2], x: i128, y: i128) -> i64 {
    let (ax, ay) = (x.saturating_abs(), y.saturating_abs());
    let (a, b) = if ax >= ay { (ax, ay) } else { (ay, ax) };
    // cruz(r) = T[r] × (a, b): ≥ 0 si la casilla r no pasó la dirección. La tabla es Q64: el
    // producto, exacto en 256 bits.
    let cruz = |r: usize| Ancho::mul(octavo[r].x.0, b).restar(Ancho::mul(octavo[r].y.0, a));
    let (mut lo, mut hi) = (0usize, OCTAVO as usize);
    while hi - lo > 1 {
        let m = (lo + hi) / 2;
        if !cruz(m).es_negativo() { lo = m } else { hi = m }
    }
    // La de arriba si no pasó la dirección; si no, la más cercana (en empate, la de abajo).
    let (cl, ch) = (cruz(lo), cruz(hi));
    let r = if !ch.es_negativo() { hi } else if !ch.magnitud().menor(cl.magnitud()) { lo } else { hi } as i64;
    let base = if ax >= ay { r } else { 2 * OCTAVO - r };
    let k = match (x >= 0, y >= 0) {
        (true, true) => base,
        (false, true) => 4 * OCTAVO - base,
        (false, false) => 4 * OCTAVO + base,
        (true, false) => 8 * OCTAVO - base,
    };
    k.rem_euclid(VUELTA)
}

/// El punto de la vuelta en la casilla `k` con centro y radio.
fn en_casilla(octavo: &[Punto2], ce: Punto2, r: Q64, k: i64) -> Punto2 {
    let (co, s) = en_vuelta(octavo, k.rem_euclid(VUELTA));
    Punto2::new(ce.x + r * Q64(co), ce.y + r * Q64(s))
}

/// **Acondicionar el croquis al cubo:** las puntas de cada arco, a su casilla exacta de la vuelta
/// con el radio de su cota. Devuelve lo que más se movió una punta.
pub fn acondicionar(c: &mut Croquis, octavo: &[Punto2]) -> Q64 {
    c.acondicionar(|ce, r, p| en_casilla(octavo, ce, r, casilla(octavo, p.x.0 - ce.x.0, p.y.0 - ce.y.0)))
}

/// **Cargar** el croquis en carriles (ver el módulo). Primero las cadenas (en el orden en que se
/// dibujaron), después los círculos, los agujeros y los textos.
pub fn cargar(c: &Croquis, octavo: &[Punto2], b: &mut Buferes) -> Result<Cargado, ErrorCarga> {
    let mut h = Cargado::default();
    let ne = c.n_entidades;
    if b.radios.len() < ne {
        return Err(ErrorCarga::SinLugar);
    }
    for e in 0..ne {
        b.radios[e] = match c.entidades[e].forma {
            Forma::Arco { .. } | Forma::Circulo { .. } => {
                let r = c.radio_cota(e as u16).unwrap_or_else(|| c.radio(e as u16));
                Punto2::new(r, r)
            }
            _ => Punto2::ORIGEN,
        };
    }
    h.radios = ne;
    let empujar = |b: &mut Buferes, h: &mut Cargado, p: Pedazo| {
        if h.pedazos == b.pedazos.len() {
            return Err(ErrorCarga::SinLugar);
        }
        b.pedazos[h.pedazos] = p;
        h.pedazos += 1;
        Ok(())
    };
    let cerrar = |b: &mut Buferes, h: &mut Cargado, ini: usize, tipo: Tipo, capa: u8, entidad: u16| {
        if h.carriles == b.carriles.len() {
            return Err(ErrorCarga::SinLugar);
        }
        b.carriles[h.carriles] = Carril { ini, n: h.pedazos - ini, tipo, capa, entidad };
        h.carriles += 1;
        Ok(())
    };
    // Las cadenas: rectas y arcos de una misma capa, encadenados por sus puntos.
    let es_tramo = |e: usize| matches!(c.entidades[e].forma, Forma::Linea { .. } | Forma::Arco { .. }) && !c.entidades[e].construccion;
    let puntas = |e: usize| match c.entidades[e].forma {
        Forma::Linea { a, b } | Forma::Arco { a, b, .. } => (a, b),
        _ => (0, 0),
    };
    let mut usada = [false; MAX_ENTIDADES];
    for e0 in 0..ne {
        if usada[e0] || !es_tramo(e0) {
            continue;
        }
        let ini = h.pedazos;
        let mut e = e0;
        loop {
            usada[e] = true;
            let p = match c.entidades[e].forma {
                Forma::Linea { a, b } => Pedazo::recta(PUNTOS, a as i64, b as i64, 0, 0),
                Forma::Arco { c: ce, a, b: bb } => {
                    let (pc, pa, pb) = (c.p(ce), c.p(a), c.p(bb));
                    let ka = casilla(octavo, pa.x.0 - pc.x.0, pa.y.0 - pc.y.0);
                    let kb = casilla(octavo, pb.x.0 - pc.x.0, pb.y.0 - pc.y.0);
                    Pedazo::vuelta_ref(OCT, PUNTOS, ce as usize, RADIOS, e, ka, (kb - ka).rem_euclid(VUELTA), 0, 0)
                }
                _ => unreachable!(),
            };
            empujar(b, &mut h, p)?;
            let fin = puntas(e).1;
            // La siguiente: la que empieza donde termina esta, **de la misma capa** (las mismas
            // figuras pueden estar en dos capas: vaciar y después recortar).
            match (0..ne).find(|&k| !usada[k] && es_tramo(k) && puntas(k).0 == fin && c.entidades[k].capa == c.entidades[e0].capa) {
                Some(k) => e = k,
                None => break,
            }
        }
        let ultimo = b.pedazos[h.pedazos - 1];
        empujar(b, &mut h, punta_final(&ultimo))?;
        cerrar(b, &mut h, ini, Tipo::Cadena, c.entidades[e0].capa, e0 as u16)?;
    }
    // Los círculos (la vuelta entera desde la casilla 0) y los agujeros (un punto quieto).
    for e in 0..ne {
        let ent = c.entidades[e];
        if ent.construccion {
            continue;
        }
        let (p, tipo) = match ent.forma {
            Forma::Circulo { c: ce, .. } => (Pedazo::vuelta_ref(OCT, PUNTOS, ce as usize, RADIOS, e, 0, VUELTA, 0, 0), Tipo::Circulo),
            Forma::Punto { p } => (Pedazo::recta(PUNTOS, p as i64, p as i64, 0, 0), Tipo::Agujero),
            _ => continue,
        };
        let ini = h.pedazos;
        empujar(b, &mut h, p)?;
        empujar(b, &mut h, punta_final(&p))?;
        cerrar(b, &mut h, ini, tipo, ent.capa, e as u16)?;
    }
    // Los textos.
    for e in 0..ne {
        if let Forma::Texto { p, .. } = c.entidades[e].forma {
            let t = c.texto(e as u16).unwrap();
            let ini_carriles = h.carriles;
            texto(p, t.como_str(), t.altura, octavo, b, &mut h)?;
            for k in ini_carriles..h.carriles {
                b.carriles[k].capa = c.entidades[e].capa;
                b.carriles[k].entidad = e as u16;
            }
        }
    }
    Ok(h)
}

/// La carga de un texto (la carga Glifo, 0x74): sus letras de `altura` (10·2ᵏ mm), un carril por
/// trazo, ancladas al punto `p`; los vértices, relativos al punto, a `b.texto`.
pub fn texto(p: u16, contenido: &str, altura: Q64, octavo: &[Punto2], b: &mut Buferes, h: &mut Cargado) -> Result<(), ErrorCarga> {
    let diez = 10i128 << 64;
    let k = (altura.0 / diez).max(1).trailing_zeros();
    if altura.0 != diez << k {
        return Err(ErrorCarga::Altura);
    }
    let mut cg = CargaGlifos::nueva(b.tramos, b.trazos, octavo, OCT, 27 + k, 400);
    let mut pluma = 0i64;
    for ch in contenido.chars() {
        cg.letra(pluma);
        pluma += comandos_caracter(ch, |cmd, v| cg.comando(cmd, v)) as i64 + ESPACIADO;
    }
    let (tramos, trazos) = cg.hecho().map_err(|_| ErrorCarga::SinLugar)?;
    for z in trazos {
        let ini = h.pedazos;
        for t in &tramos[z.ini..z.ini + z.n] {
            let pz = match *t {
                Tramo::Recta { a, b: bb, .. } => {
                    if h.texto + 2 > b.texto.len() {
                        return Err(ErrorCarga::SinLugar);
                    }
                    let i = h.texto as i64;
                    b.texto[h.texto] = a;
                    b.texto[h.texto + 1] = bb;
                    h.texto += 2;
                    Pedazo::recta(TEXTO, i, if a == bb { i } else { i + 1 }, 0, 0).anclar(PUNTOS, p as usize)
                }
                Tramo::ElipseTabla { c, rx, ry, a0, barrido, .. } => Pedazo::vuelta(OCT, c, rx, ry, a0, barrido, 0, 0).anclar(PUNTOS, p as usize),
                _ => return Err(ErrorCarga::SinLugar),
            };
            if h.pedazos == b.pedazos.len() {
                return Err(ErrorCarga::SinLugar);
            }
            b.pedazos[h.pedazos] = pz;
            h.pedazos += 1;
        }
        if h.pedazos == b.pedazos.len() || h.carriles == b.carriles.len() {
            return Err(ErrorCarga::SinLugar);
        }
        b.pedazos[h.pedazos] = punta_final(&b.pedazos[h.pedazos - 1]);
        h.pedazos += 1;
        b.carriles[h.carriles] = Carril { ini, n: h.pedazos - ini, tipo: Tipo::Texto, capa: 0, entidad: p };
        h.carriles += 1;
    }
    Ok(())
}

/// El ancho de un texto (mm, crudo Q64), para centrarlo: las subunidades de la fuente valen
/// 2^(27 + k − 32) mm.
pub fn ancho_texto(contenido: &str, altura: Q64) -> i128 {
    let k = (altura.0 / (10i128 << 64)).max(1).trailing_zeros();
    let sub: i64 = contenido.chars().map(|ch| comandos_caracter(ch, |_, _| {}) as i64 + ESPACIADO).sum::<i64>() - ESPACIADO;
    (sub as i128) << (27 + k + 32)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use tensor::canales::cargar_octavo;

    #[test]
    fn la_casilla_en_enteros_es_la_mas_cercana() {
        let mut oct = [Punto2::ORIGEN; OCTAVO as usize + 1];
        cargar_octavo(&mut oct).unwrap();
        // Las casillas exactas vuelven a sí mismas.
        for k in (0..VUELTA).step_by(7) {
            let (co, s) = en_vuelta(&oct, k);
            // El punto de la casilla a radio 13, en crudos Q64.
            let (x, y) = (co * 13, s * 13);
            assert_eq!(casilla(&oct, x, y), k, "casilla {k}");
        }
        // Direcciones cualquiera: la casilla más cercana al ángulo (a la mitad de casilla).
        let mut semilla = 12345u64;
        for _ in 0..20_000 {
            semilla = semilla.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let (x, y) = (((semilla >> 16) as i32) as i128 * 1000 << 32, ((semilla >> 40) as i32 as i128) * 997 << 32);
            if x == 0 && y == 0 {
                continue;
            }
            let k = casilla(&oct, x, y);
            let a = (y as f64).atan2(x as f64).to_degrees().rem_euclid(360.0) * 16.0;
            let d = ((k as f64 - a + 2880.0).rem_euclid(5760.0) - 2880.0).abs();
            assert!(d <= 0.5 + 1e-6, "({x}, {y}): casilla {k}, ángulo {a}");
        }
    }
}
