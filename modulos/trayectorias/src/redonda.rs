//! **Ensayo: la cajera redonda escrita como la sierra.** El dibujo da la instrucción y nada más:
//! el centro, el diámetro y la profundidad. La fresa la pone el setup (`ParametrosCorte`), y con
//! ella se arma el recorrido:
//!
//! - se baja por los niveles de la biblioteca (`funcion_mat::niveles`), en el centro;
//! - en cada nivel, vueltas enteras de adentro hacia afuera (cada una un círculo, `G3`), con los
//!   radios repartidos en partes iguales hasta el último, que deja la pared en el diámetro;
//! - al terminar, sube.
//!
//! No hay corrimientos de la figura, ni recortes, ni unión de tramos: solo radios contados.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte, PASO_LATERAL};
use crate::pasadas::niveles;
use motor::q64::{Punto2, Q64};

/// La cajera redonda de centro `centro` y diámetro `diametro`, hasta `p.profundidad`, con la
/// fresa de `p.diametro`. Devuelve las vueltas de cada nivel (0: la fresa es del diámetro del
/// círculo y solo baja).
pub fn cajera_redonda<F: FnMut(&[u8])>(centro: Punto2, diametro: Q64, p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    if p.profundidad <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la cajera necesita una profundidad"));
    }
    if p.diametro <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la cajera necesita la fresa del setup"));
    }
    let r_fresa = p.diametro.mul(Q64::MEDIO);
    let r_figura = diametro.mul(Q64::MEDIO);
    if r_fresa > r_figura {
        return Err(ErrorGenerar::Parametro("la fresa del setup es más grande que el círculo"));
    }
    // El radio de la última vuelta (el centro de la fresa) y cuántas vueltas: las justas para que
    // ninguna se separe de la anterior más que el paso.
    let ultimo = r_figura - r_fresa;
    let paso = p.diametro.mul(PASO_LATERAL);
    let vueltas = if ultimo.0 <= 0 { 0 } else { ((ultimo.0 + paso.0 - 1) / paso.0) as u32 };
    w.comentario("CAJERA REDONDA");
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    w.texto("G0").palabra('X', centro.x).palabra('Y', centro.y).fin();
    if let Some(za) = p.z_avance.filter(|za| *za < p.z_seguro) {
        w.texto("G0").palabra('Z', za).fin();
    }
    for (_, z) in niveles(p) {
        w.texto("G1").palabra('Z', z).avance(p.avance_z).fin();
        for k in 1..=vueltas {
            let r = ultimo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(vueltas as i64));
            w.texto("G1").palabra('X', centro.x + r).palabra('Y', centro.y).avance(p.avance).fin();
            w.texto("G3").palabra('X', centro.x + r).palabra('Y', centro.y).palabra('I', -r).palabra('J', Q64::CERO).fin();
        }
        if vueltas > 0 {
            w.texto("G1").palabra('X', centro.x).palabra('Y', centro.y).fin();
        }
    }
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(vueltas)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::{escritor, vaciar};
    use codigo_g::trayectoria::{recorrer, Movimiento, TipoMovimiento};
    use dibujo::contorno::Contorno;
    use dibujo::dxf::{leer, ItemDxf};
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn f(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    /// La cazoleta del minifix: Ø35 × 13, con la fresa de 8 del setup, de a 5 en Z.
    fn setup() -> ParametrosCorte {
        ParametrosCorte { diametro: q(8), profundidad: q(13), paso_z: q(5), z_seguro: q(5), avance: q(3000), avance_z: q(1000), ..ParametrosCorte::default() }
    }

    fn movimientos(g: &str) -> Vec<Movimiento> {
        let mut v = Vec::new();
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| v.push(*m)).unwrap();
        v
    }

    /// El programa de la cajera redonda (instrucción + setup).
    fn redonda(p: &ParametrosCorte) -> (String, u32) {
        let mut g = String::new();
        let n = {
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 4);
            cajera_redonda(Punto2::de_enteros(64, 32), q(35), p, &mut w).unwrap()
        };
        (g, n)
    }

    /// El programa del vaciado de hoy, con la misma fresa, sobre el mismo círculo.
    fn de_hoy(p: &ParametrosCorte) -> String {
        let dxf = "  0\nSECTION\n  2\nENTITIES\n  0\nCIRCLE\n  8\nCAZOLETA\n 10\n64\n 20\n32\n 40\n17.5\n  0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(dxf.as_bytes(), |i| {
            if let ItemDxf::Figura(x) = i {
                e.push(x)
            }
        })
        .unwrap();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut g = String::new();
        {
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciar(&mut e, &mut c, p, &mut w).unwrap();
        }
        g
    }

    /// Qué deja el programa en el fondo: ¿algún punto del círculo (Ø35, a 0,05 de la pared) quedó
    /// sin pasar la fresa? y ¿hasta dónde llega la pared? (lo más lejos del centro que corta).
    fn fondo_y_pared(v: &[Movimiento], r_fresa: f64) -> (usize, f64, f64) {
        let fondo = v.iter().map(|m| f(m.tramo.fin().z)).fold(0.0, f64::min);
        let mut centros = Vec::new();
        for m in v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido) {
            for i in 0..=200 {
                let p = m.tramo.evaluar(Q64::de_fraccion(i, 200));
                if (f(p.z) - fondo).abs() < 1e-6 {
                    centros.push((f(p.x), f(p.y)));
                }
            }
        }
        let pared = centros.iter().map(|&(x, y)| ((x - 64.0).powi(2) + (y - 32.0).powi(2)).sqrt() + r_fresa).fold(0.0, f64::max);
        let mut sin_pasar = 0;
        for i in -40..=40 {
            for j in -40..=40 {
                let (x, y) = (64.0 + i as f64 * 0.43, 32.0 + j as f64 * 0.43);
                if ((x - 64.0).powi(2) + (y - 32.0).powi(2)).sqrt() > 17.45 {
                    continue;
                }
                if !centros.iter().any(|&(cx, cy)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() <= r_fresa + 1e-6) {
                    sin_pasar += 1;
                }
            }
        }
        (sin_pasar, pared, fondo)
    }

    /// El ensayo: la misma cazoleta de las dos maneras. Las dos dejan el fondo limpio y la pared
    /// en Ø35 a 13; se cuentan las líneas del programa y el camino que corta.
    #[test]
    fn la_cazoleta_como_la_sierra_contra_el_vaciado_de_hoy() {
        let p = setup();
        let (nueva, vueltas) = redonda(&p);
        let hoy = de_hoy(&p);
        let (vn, vh) = (movimientos(&nueva), movimientos(&hoy));
        let camino = |v: &[Movimiento]| v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido).map(|m| f(m.longitud)).sum::<f64>();
        let (sin_n, pared_n, fondo_n) = fondo_y_pared(&vn, 4.0);
        let (sin_h, pared_h, fondo_h) = fondo_y_pared(&vh, 4.0);
        std::eprintln!("nueva: {} líneas, {} vueltas por nivel, {:.1} mm de corte, pared Ø{:.4}, fondo {fondo_n}, sin pasar {sin_n}", nueva.lines().count(), vueltas, camino(&vn), 2.0 * pared_n);
        std::eprintln!("hoy:   {} líneas, {:.1} mm de corte, pared Ø{:.4}, fondo {fondo_h}, sin pasar {sin_h}", hoy.lines().count(), camino(&vh), 2.0 * pared_h);
        std::eprintln!("--- nueva ---\n{nueva}");
        assert_eq!(vueltas, 4, "13,5 de radio hasta la última vuelta, de a 3,6 como mucho");
        assert_eq!((sin_n, fondo_n), (0, -13.0), "la nueva deja el fondo limpio a 13");
        assert!((pared_n - 17.5).abs() < 1e-3, "la pared en Ø35: {pared_n}");
        assert_eq!((sin_h, fondo_h), (0, -13.0), "la de hoy también");
    }

    /// Lo que no se puede, con su motivo; y la fresa del diámetro del círculo solo baja.
    #[test]
    fn lo_que_la_cajera_redonda_no_puede() {
        let mut w = escritor(|_: &[u8]| {}, 4);
        let c = Punto2::de_enteros(0, 0);
        let grande = ParametrosCorte { diametro: q(40), ..setup() };
        assert!(std::format!("{}", cajera_redonda(c, q(35), &grande, &mut w).unwrap_err()).contains("más grande"));
        let sin = ParametrosCorte { profundidad: Q64::CERO, ..setup() };
        assert!(cajera_redonda(c, q(35), &sin, &mut w).is_err());
        let justa = ParametrosCorte { diametro: q(35), ..setup() };
        assert_eq!(cajera_redonda(c, q(35), &justa, &mut w).unwrap(), 0);
    }
}
