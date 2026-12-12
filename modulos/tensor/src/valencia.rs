//! **La valencia** (2026-12-05: el tensor como ADN): cada cubo declara qué
//! necesita encontrar en el paquete, qué deja y con qué choca, como máscaras de bits. Verificar una
//! palabra (un carril) son dos operaciones por cubo, y el bit prendido dice qué falta o con qué
//! choca:
//!
//! ```text
//! falta = necesita & !hay      choca = excluye & hay      hay = hay | deja
//! ```
//!
//! El Seguir, además, **reemplaza**: lo que había en su carril antes de él no llega a ningún lado
//! (el simplificador lo saca en la carga).

use crate::cubos::{accion, Cubo};
use tabla::id;

/// Lo que puede haber en el paquete.
pub mod prop {
    /// Una posición en el plano (X, Y).
    pub const PLANO: u16 = 1 << 0;
    /// Una vuelta de tabla (lo que la Cónica necesita).
    pub const VUELTA: u16 = 1 << 1;
    /// Una altura (Z).
    pub const ALTURA: u16 = 1 << 2;
    /// Ya llevado al bloque (un dado o la maya).
    pub const ORIENTADO: u16 = 1 << 3;
    /// Un vecino a la izquierda (lo da el lugar del carril, no un cubo).
    pub const VECINO: u16 = 1 << 4;
    pub const NOMBRES: [&str; 5] = ["PLANO", "VUELTA", "ALTURA", "ORIENTADO", "VECINO"];
}

/// Las máscaras de un cubo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Valencia {
    pub necesita: u16,
    pub deja: u16,
    pub excluye: u16,
    pub reemplaza: bool,
}

const fn v(necesita: u16, deja: u16, excluye: u16) -> Valencia {
    Valencia { necesita, deja, excluye, reemplaza: false }
}

/// La valencia de un cubo (por su id y, en la Secuencia, por si da altura).
pub const fn de(c: &Cubo) -> Valencia {
    use prop::*;
    match c.accion {
        a if a == id::VUELTA => v(0, PLANO | VUELTA, 0),
        a if a == id::SUMA => v(0, ALTURA, 0),
        a if a == id::CONICA => v(VUELTA, 0, 0),
        a if a == accion::DADO || a == accion::MAYA => v(PLANO, ORIENTADO, ORIENTADO),
        a if a == accion::SEGUIR => Valencia { necesita: VECINO, deja: PLANO | ALTURA | ORIENTADO, excluye: 0, reemplaza: true },
        a if a == accion::FORMA || a == accion::DIRECCION => v(0, PLANO, 0),
        a if a == accion::PERFIL || a == accion::ESCALON => v(0, ALTURA, ALTURA),
        a if a == accion::SECUENCIA => {
            if c.carga[1] == 1 { v(0, ALTURA, ALTURA) } else { v(0, PLANO, 0) }
        }
        _ => v(0, 0, 0),
    }
}

/// Por qué no vale una palabra: en qué etapa, qué faltaba y con qué chocaba.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Falla {
    pub etapa: usize,
    pub falta: u16,
    pub choca: u16,
}

/// **Verificar** una palabra de cubos (en el orden de sus etapas), con lo que da el lugar
/// (`contexto`: VECINO si tiene un carril a la izquierda). Devuelve lo que hay al final.
pub fn verificar(cubos: &[Cubo], contexto: u16) -> Result<u16, Falla> {
    let mut hay = contexto;
    for (etapa, c) in cubos.iter().enumerate().filter(|(_, c)| c.accion != 0) {
        let val = de(c);
        let (falta, choca) = (val.necesita & !hay, val.excluye & hay);
        if falta != 0 || choca != 0 {
            return Err(Falla { etapa, falta, choca });
        }
        hay = if val.reemplaza { val.deja | (hay & prop::VECINO) } else { hay | val.deja };
    }
    Ok(hay)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use motor::q64::{Punto2, Q64};
    use std::vec::Vec;

    fn alfabeto() -> Vec<(&'static str, Cubo)> {
        std::vec![
            ("Vuelta", Cubo::vuelta(Punto2::ORIGEN, 8, 0, 0, false)),
            ("Suma", Cubo::suma(Q64::CERO, Q64::UNO, 10)),
            ("Cónica", Cubo::conica(8, 0, 1, false)),
            ("Dado", Cubo::dado([0, 1, 2], [1, 1, 1], [0; 3])),
            ("Maya", Cubo::maya(crate::maya::Maya::estandar(8), [0; 3])),
            ("Seguir", Cubo::seguir([0; 3])),
            ("Forma", Cubo::forma(0)),
            ("Perfil", Cubo::perfil(0)),
            ("Secuencia", Cubo::secuencia_bits(0, false)),
            ("Secuencia-Z", Cubo::secuencia_bits(0, true)),
            ("Dirección", Cubo::direccion(0, 17, 1, 0, 1)),
            ("Escalón", Cubo::escalon(0, 17, 1, 18, 1, 1)),
        ]
    }

    fn palabra(nombres: &[&str]) -> Vec<Cubo> {
        let a = alfabeto();
        nombres.iter().map(|n| a.iter().find(|x| x.0 == *n).unwrap().1).collect()
    }

    #[test]
    fn las_palabras_que_usamos_valen() {
        for (nombre, p, ctx) in [
            ("la rosca", palabra(&["Vuelta", "Cónica", "Suma"]), 0),
            ("el rectángulo", palabra(&["Forma", "Perfil"]), 0),
            ("las 6 caras y las letras", palabra(&["Forma", "Perfil", "Dado"]), 0),
            ("el croquis en la maya", palabra(&["Secuencia", "Suma", "Maya"]), 0),
            ("la secuencia con su perfil", palabra(&["Secuencia", "Secuencia-Z"]), 0),
            ("el contador", palabra(&["Dirección", "Escalón", "Maya"]), 0),
            ("el seguidor", palabra(&["Seguir"]), prop::VECINO),
        ] {
            assert!(verificar(&p, ctx).is_ok(), "{nombre}: {:?}", verificar(&p, ctx));
        }
    }

    #[test]
    fn las_que_no_tienen_sentido_no_valen_y_dicen_por_que() {
        use prop::*;
        for (p, ctx, etapa, falta, choca) in [
            (palabra(&["Cónica", "Vuelta"]), 0, 0, VUELTA, 0),
            (palabra(&["Forma", "Perfil", "Perfil"]), 0, 2, 0, ALTURA),
            (palabra(&["Dado"]), 0, 0, PLANO, 0),
            (palabra(&["Seguir"]), 0, 0, VECINO, 0),
            (palabra(&["Forma", "Dado", "Maya"]), 0, 2, 0, ORIENTADO),
            (palabra(&["Perfil", "Escalón"]), 0, 1, 0, ALTURA),
        ] {
            assert_eq!(verificar(&p, ctx), Err(Falla { etapa, falta, choca }));
        }
    }

    /// Todas las palabras de hasta 4 cubos del alfabeto (con y sin vecino): cuántas valen, y que
    /// la verificación es coherente (si una palabra vale, todos sus principios valen).
    #[test]
    fn todas_las_palabras() {
        let a = alfabeto();
        let n = a.len();
        let mut validas = [0usize; 5];
        let mut total = [0usize; 5];
        for largo in 1..=4usize {
            for codigo in 0..n.pow(largo as u32) {
                let mut x = codigo;
                let p: Vec<Cubo> = (0..largo).map(|_| {
                    let c = a[x % n].1;
                    x /= n;
                    c
                }).collect();
                for ctx in [0, prop::VECINO] {
                    total[largo] += 1;
                    if verificar(&p, ctx).is_ok() {
                        validas[largo] += 1;
                        for k in 1..largo {
                            assert!(verificar(&p[..k], ctx).is_ok(), "un principio de una palabra válida no vale");
                        }
                    }
                }
            }
        }
        std::println!("palabras válidas por largo (de las posibles): {:?} de {:?}", &validas[1..], &total[1..]);
        assert!(validas[4] > 0 && validas[4] < total[4]);
    }
}
