//! El G-code del tallado de superficies: recorre la tabla de adónde baja la fresa (módulo
//! `relieve`) con el desbaste por niveles o el acabado en filas, y lo escribe.
//!
//! Las alturas de la tabla se miden desde el fondo del relieve: Z = fondo + altura, y nunca
//! más arriba de la superficie (ahí la fresa pasa por el aire). El fondo es la superficie
//! menos la profundidad de la operación.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use motor::q64::{Punto2, Q64};
use relieve::pasadas::{acabado, desbaste, Direccion, Filas, Mov};
use relieve::Rejilla;

/// Cómo se talla.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParamRelieve {
    /// Acabado en filas (si no, desbaste por niveles).
    pub acabado: bool,
    pub direccion: Direccion,
    /// Distancia entre filas (mm; 0 = de fábrica: la mitad del diámetro en el desbaste, un
    /// décimo en el acabado).
    pub paso_lateral: Q64,
    /// Lo que deja el desbaste sobre el relieve (mm).
    pub sobremetal: Q64,
}

impl ParamRelieve {
    pub const DE_FABRICA: ParamRelieve = ParamRelieve { acabado: true, direccion: Direccion::X, paso_lateral: Q64::CERO, sobremetal: Q64::CERO };
}

/// Lo que dejó el tallado: filas recorridas y niveles (el acabado tiene uno).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tallado {
    pub niveles: u32,
    pub puntos: u32,
}

/// Escribe el tallado de la tabla `z` (adónde baja la fresa, una altura por celda de `r`),
/// corrida `corrimiento` (el cero de pieza).
pub fn tallar<F: FnMut(&[u8])>(r: &Rejilla, z: &[Q64], corrimiento: Punto2, o: &ParamRelieve, p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<Tallado, ErrorGenerar> {
    if p.diametro <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el relieve necesita una fresa con diámetro"));
    }
    if o.paso_lateral < Q64::CERO || o.sobremetal < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el paso lateral y el sobremetal del relieve no pueden ser negativos"));
    }
    if p.profundidad < Q64::CERO {
        return Err(ErrorGenerar::Parametro("la profundidad del relieve (cuánto baja su fondo desde la superficie) no puede ser negativa"));
    }
    let paso = if o.paso_lateral > Q64::CERO {
        o.paso_lateral
    } else if o.acabado {
        p.diametro.div_entero(10)
    } else {
        p.diametro.mul(Q64::MEDIO)
    };
    if paso > p.diametro {
        return Err(ErrorGenerar::Parametro("el paso lateral del relieve no puede pasar el diámetro: quedarían crestas"));
    }
    let filas = Filas::con_paso(r, o.direccion, paso);
    let superficie = p.z_superficie;
    let fondo = superficie - p.profundidad;
    let maquina = |h: Q64| (fondo + h).min(superficie);
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    let mut mov = |m: Mov| match m {
        Mov::Retirar => {
            w.texto("G0").palabra('Z', p.z_seguro).fin();
        }
        Mov::Ir(q) => {
            w.texto("G0").palabra('X', q.x + corrimiento.x).palabra('Y', q.y + corrimiento.y).fin();
        }
        Mov::Bajar(h) => {
            let zm = maquina(h);
            if let Some(za) = p.z_avance.filter(|&za| za > zm && za < p.z_seguro) {
                w.texto("G0").palabra('Z', za).fin();
            }
            w.texto("G1").palabra('Z', zm).avance(p.avance_z).fin();
        }
        Mov::Cortar(q, h) => {
            w.texto("G1").palabra('X', q.x + corrimiento.x).palabra('Y', q.y + corrimiento.y).palabra('Z', maquina(h)).avance(p.avance).fin();
        }
    };
    let mut t = Tallado::default();
    let r_ = if o.acabado {
        acabado(r, z, &filas, |m| {
            t.puntos += u32::from(matches!(m, Mov::Cortar(..) | Mov::Bajar(_)));
            mov(m)
        })
        .map(|_| 1)
    } else {
        // Por niveles del paso Z de la herramienta (0: de una).
        let paso_z = if p.paso_z > Q64::CERO { p.paso_z } else { p.profundidad };
        desbaste(r, z, &filas, p.profundidad, paso_z, o.sobremetal, |m| {
            t.puntos += u32::from(matches!(m, Mov::Cortar(..) | Mov::Bajar(_)));
            mov(m)
        })
    };
    t.niveles = r_.map_err(|_| ErrorGenerar::Parametro("la tabla del relieve no vale para estas pasadas"))?;
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(t)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use relieve::fresa::{adonde_baja, largo_huella, Fresa, Punta};
    use relieve::{largo_trabajo, Forma, FormaRelieve, Mezcla, Tabla};
    use std::string::String;
    use std::vec;
    use std::vec::Vec;

    fn zs(s: &str) -> Vec<f64> {
        s.lines().filter_map(|l| l.split(' ').find(|w| w.starts_with('Z'))).map(|w| w[1..].parse().unwrap()).collect()
    }

    #[test]
    fn domo_tallado_desbaste_y_acabado() {
        // Un domo cuadrado de 4 mm en 40×40, fresa de bola Ø4; superficie 0, profundidad 4.
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(40, 40), Q64::de_fraccion(1, 4)).unwrap();
        let (mut h, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx)]);
        let mut tabla = Tabla::nueva(r, &mut h, &mut d, &mut t).unwrap();
        // El fondo: un plano de 0 en casi toda la rejilla (afuera de él no se toca).
        let fondo = [Punto2::de_enteros(2, 2), Punto2::de_enteros(38, 2), Punto2::de_enteros(38, 38), Punto2::de_enteros(2, 38)];
        tabla.aplicar(&fondo, &FormaRelieve { forma: Forma::Plano, altura: Q64::CERO, base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
        let cuadro = [Punto2::de_enteros(10, 10), Punto2::de_enteros(30, 10), Punto2::de_enteros(30, 30), Punto2::de_enteros(10, 30)];
        tabla.aplicar(&cuadro, &FormaRelieve { forma: Forma::Domo, altura: Q64::de_entero(4), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
        let fresa = Fresa { punta: Punta::Bola, radio: Q64::de_entero(2) };
        let mut huella = vec![Q64::CERO; largo_huella(fresa.radio_celdas(r.paso))];
        let mut z = vec![Q64::CERO; r.celdas()];
        adonde_baja(&tabla, &fresa, Direccion::X, &mut huella, &mut z).unwrap();
        let p = ParametrosCorte { diametro: Q64::de_entero(4), profundidad: Q64::de_entero(4), paso_z: Q64::de_fraccion(3, 2), decimales: 3, ..ParametrosCorte::default() };
        let corrido = Punto2::de_enteros(-20, -20);
        // Acabado: Z entre el fondo (−4) y la superficie (0); X e Y corridos al cero de pieza.
        let mut s = String::new();
        let mut w = escritor(|l: &[u8]| s.push_str(core::str::from_utf8(l).unwrap()), 3);
        let a = tallar(&r, &z, corrido, &ParamRelieve::DE_FABRICA, &p, &mut w).unwrap();
        drop(w);
        assert_eq!(a.niveles, 1);
        let cortes: Vec<f64> = zs(&s).into_iter().filter(|&v| v < 5.0).collect();
        assert!(cortes.iter().all(|&v| (-4.0..=0.0).contains(&v)), "Z fuera de rango");
        assert!(cortes.iter().any(|&v| v > -0.05), "llega arriba del domo");
        assert!(cortes.iter().any(|&v| v == -4.0), "y al fondo");
        let xs: Vec<f64> = s.lines().filter_map(|l| l.split(' ').find(|w| w.starts_with('X'))).map(|w| w[1..].parse().unwrap()).collect();
        assert!(xs.iter().all(|&x| (-18.0..=18.0).contains(&x)), "corrido al cero de pieza y solo dentro del fondo");
        // Desbaste: niveles de 1,5 hasta 4 menos ½ de sobremetal; nunca debajo de la tabla + ½.
        let mut s = String::new();
        let mut w = escritor(|l: &[u8]| s.push_str(core::str::from_utf8(l).unwrap()), 3);
        let o = ParamRelieve { acabado: false, sobremetal: Q64::MEDIO, ..ParamRelieve::DE_FABRICA };
        let b = tallar(&r, &z, corrido, &o, &p, &mut w).unwrap();
        drop(w);
        assert_eq!(b.niveles, 3, "de 0 a −3,5: −1,5, −3 y −3,5");
        assert!(zs(&s).iter().all(|&v| v >= -3.5 - 1e-9));
        // Lo que no vale.
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(tallar(&r, &z, corrido, &ParamRelieve { paso_lateral: Q64::de_entero(5), ..ParamRelieve::DE_FABRICA }, &p, &mut w).is_err());
        assert!(tallar(&r, &z, corrido, &ParamRelieve::DE_FABRICA, &ParametrosCorte { profundidad: -Q64::UNO, ..p }, &mut w).is_err());
    }
}
