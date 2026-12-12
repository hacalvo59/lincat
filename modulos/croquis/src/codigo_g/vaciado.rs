//! **El vaciado con herramienta**: el código G desde el cubo no sabe de herramientas; para las
//! pasadas de un vaciado ofrece un enchufe ([`Pasadas`]). Quien tiene el setup del taller (el CAM,
//! con la biblioteca de herramientas) se enchufa: recibe las figuras de la capa en esta cara,
//! **leídas del cubo** (rectas y arcos exactos: las puntas, el centro y el radio que leen los
//! pedazos; las elipses, en cuerdas de flecha ≤ 1 µm), y escribe las pasadas. Sin enchufe, o si
//! no las hace, sale el borde.

use super::numeros::casillas_por_cuerda;
use super::recorrido::Lugar;
use crate::codigo_w::Ajuste;
use crate::cubo::{Carril, Tipo};
use core::fmt::Write;
use dibujo::contorno::{Elemento, Figura};
use fijos::nombre::Nombre;
use motor::q64::{Punto2, Q64};
use tensor::canales::VUELTA;
use tensor::secuencia::Pedazo;

/// **El enchufe de las pasadas** de un vaciado con herramienta asignada.
pub trait Pasadas {
    /// Dónde dejar las figuras (el lugar lo da quien se enchufa).
    fn figuras(&mut self) -> &mut [Elemento];
    /// Las pasadas con las primeras `n` figuras (en coordenadas de la cara, la superficie en Z 0),
    /// para la capa de ajuste `a`; la herramienta ya está puesta. Suma a `lineas` las que escribe.
    /// `Ok(false)`: no las hizo (sale el borde); puede haber escrito un comentario que diga por qué.
    fn vaciar(&mut self, a: &Ajuste, n: usize, out: &mut dyn Write, lineas: &mut usize) -> Result<bool, core::fmt::Error>;
}

/// El ángulo de `p` alrededor de `c`.
fn angulo(c: Punto2, p: Punto2) -> Q64 {
    Q64::atan2(p.y - c.y, p.x - c.x)
}

/// **Las figuras de los carriles** (de una capa, en una cara), en coordenadas de la cara, en
/// `buf`; cuántas, o `None` si no entran.
pub(super) fn figuras(carriles: &[(&Carril, &[Pedazo])], lugar: &Lugar, buf: &mut [Elemento]) -> Option<usize> {
    let t = lugar.tablas;
    // Lo leído del cubo (Q64), relativo a la cara: las figuras del dibujo son Q64, sin redondeo.
    let l = |p: Punto2| Punto2::new(Q64(p.x.0 - lugar.origen[0]), Q64(p.y.0 - lugar.origen[1]));
    let mut n = 0;
    let mut poner = |figura: Figura, entidad: u16| -> Option<()> {
        *buf.get_mut(n)? = Elemento { figura, capa: Nombre::VACIO, entidad: entidad as u32 };
        n += 1;
        Some(())
    };
    for (ca, v) in carriles.iter().filter(|(ca, _)| ca.tipo != Tipo::Agujero) {
        // El último pedazo es la punta final (quieta).
        for p in v[..v.len().saturating_sub(1)].iter().filter(|p| p.cuantos != 0) {
            let k = p.cuantos.abs();
            let (rx, ry) = p.radios_en(t);
            let (ini, fin) = (l(p.en(t, 0)), l(p.en(t, k << 32)));
            if p.es_arco() && rx == ry {
                let c = l(p.centro_en(t));
                let a = angulo(c, ini);
                let barrido = if k == VUELTA {
                    // La vuelta entera.
                    if p.cuantos > 0 { Q64::TAU } else { Q64(-Q64::TAU.0) }
                } else {
                    // El barrido, de las puntas leídas: antihorario en (0, 2π), y si el pedazo va
                    // al revés, el mismo arco horario en (−2π, 0).
                    let mut b = angulo(c, fin) - a;
                    while b <= Q64::CERO {
                        b = b + Q64::TAU;
                    }
                    while b >= Q64::TAU {
                        b = b - Q64::TAU;
                    }
                    if p.cuantos > 0 { b } else { b - Q64::TAU }
                };
                poner(Figura::Arco { c, r: rx, ang: a, barrido }, ca.entidad)?;
            } else if p.es_arco() {
                // (la cuenta de cuerdas va en la escala Q64 de los radios: le alcanza)
                let por = casillas_por_cuerda(rx.0.max(ry.0));
                let cuerdas = (k + por - 1) / por;
                let mut a = ini;
                for j in 1..=cuerdas {
                    let b = l(p.en(t, ((j * k) << 32) / cuerdas));
                    poner(Figura::Linea { a, b }, ca.entidad)?;
                    a = b;
                }
            } else {
                poner(Figura::Linea { a: ini, b: fin }, ca.entidad)?;
            }
        }
    }
    Some(n)
}
