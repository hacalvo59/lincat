//! **Ensayo: el agujero sin herramienta de su diámetro, vaciado en bloque.** Un perforado va de
//! una, de principio a fin, con la herramienta de su diámetro. La única excepción es cuando no la
//! hay (un Ø35 × 13 con una fresa de 12): entonces se vacía, como el rectángulo
//! ([`crate::bloque`]):
//!
//! - el programa principal: el cambio de herramienta, arriba del centro, y los ciclos iguales
//!   hasta el tope, cada uno una bajada y la llamada al bloque (las bajadas van afuera);
//! - el bloque `O100`: vueltas enteras (`G3`) del centro hacia afuera, y la última es **el círculo
//!   del dibujo con `G41 D1`**: lo corre el control. Entra por una recta desde adentro hasta el
//!   círculo (el control no deja arrancar la compensación en un arco) y vuelve al centro;
//! - si hay pasada final, el bloque `O200`: solo el círculo del dibujo con `G41 D2`.
//!
//! No hay corrimientos de la figura: las vueltas de adentro son radios contados.

use crate::bloque::{principal, validar, vueltas_para, Pasada};
use crate::generador::{ErrorGenerar, Escritor};
use motor::q64::{Punto2, Q64};

/// El agujero de centro `centro` y diámetro `diametro`, hasta `fondo`, vaciado con el desbaste y,
/// si hay, la pasada final. Devuelve las vueltas del desbaste (la pared incluida).
pub fn vaciado_redondo<F: FnMut(&[u8])>(centro: Punto2, diametro: Q64, fondo: Q64, z_seguro: Q64, desbaste: &Pasada, final_: Option<&Pasada>, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    validar(fondo, desbaste, final_)?;
    medir_redondo(diametro, desbaste)?;
    if final_.is_some_and(|h| h.diametro >= diametro) {
        return Err(ErrorGenerar::Parametro("la herramienta de la pasada final no entra en el agujero"));
    }
    principal(w, "VACIADO REDONDO EN BLOQUE", centro, fondo, z_seguro, desbaste, final_);
    let vueltas = bloque_redondo(w, centro, diametro, desbaste, 100)?;
    if let Some(h) = final_ {
        w.texto("O200").fin();
        pared(w, centro, diametro.mul(Q64::MEDIO), h);
        w.texto("M99").fin();
    }
    Ok(vueltas)
}

/// ¿Entra la fresa? Da las vueltas y lo que recorren (del centro a la última vuelta).
pub(crate) fn medir_redondo(diametro: Q64, h: &Pasada) -> Result<(u32, Q64), ErrorGenerar> {
    let radio = diametro.mul(Q64::MEDIO);
    let r = h.diametro.mul(Q64::MEDIO);
    if r > radio {
        return Err(ErrorGenerar::Parametro("la fresa es más grande que el agujero"));
    }
    if r == radio {
        return Err(ErrorGenerar::Parametro("la herramienta es del diámetro del agujero: es un perforado, va de una"));
    }
    let tramo = radio - r;
    Ok((vueltas_para(tramo, h), tramo))
}

/// El bloque `O<o>` del agujero: vueltas enteras del centro hacia afuera y la pared por el círculo
/// del dibujo con `G41 D`, y `M99`. Devuelve las vueltas (la pared incluida).
pub(crate) fn bloque_redondo<F: FnMut(&[u8])>(w: &mut Escritor<F>, centro: Punto2, diametro: Q64, h: &Pasada, o: u32) -> Result<u32, ErrorGenerar> {
    let (vueltas, tramo) = medir_redondo(diametro, h)?;
    w.texto("O").palabra_sin_espacio(o).fin();
    // Se entra con la F de la bajada: el bloque escribe la suya.
    w.olvidar_avance();
    for k in 1..vueltas {
        let rk = tramo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(vueltas as i64));
        w.texto("G1").palabra('X', centro.x + rk).palabra('Y', centro.y).avance(h.avance).fin();
        w.texto("G3").palabra('X', centro.x + rk).palabra('Y', centro.y).palabra('I', -rk).palabra('J', Q64::CERO).fin();
    }
    pared(w, centro, diametro.mul(Q64::MEDIO), h);
    w.texto("M99").fin();
    Ok(vueltas)
}

/// La pared: el círculo del dibujo, antihorario, con la compensación del registro D de la
/// herramienta (a la izquierda: hacia adentro). Entra por la recta desde adentro, en la misma
/// dirección del radio (así arranca justo sobre el círculo corrido), y termina en el centro.
fn pared<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: Punto2, radio: Q64, h: &Pasada) {
    w.texto("G41").palabra('D', Q64::de_entero(h.d as i64)).texto(" G1").palabra('X', c.x + radio).palabra('Y', c.y).avance(h.avance).fin();
    w.texto("G3").palabra('X', c.x + radio).palabra('Y', c.y).palabra('I', -radio).palabra('J', Q64::CERO).fin();
    w.texto("G40 G1").palabra('X', c.x).palabra('Y', c.y).fin();
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::{escritor, vaciar, ParametrosCorte};
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, Movimiento, TipoMovimiento};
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

    /// El Ø35 × 13 sin herramienta de 35: la fresa de 12, de a 5.
    fn desbaste() -> Pasada {
        Pasada { t: 1, diametro: q(12), d: 1, bajada: q(5), avance: q(3000), avance_z: q(1000), paso: Q64::CERO }
    }

    fn movimientos(g: &str, radios: &[Q64]) -> Vec<Movimiento> {
        let mut v = Vec::new();
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(radios);
        for l in Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                v.push(m);
                while let Some(m) = it.siguiente() {
                    v.push(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            v.push(m);
        }
        v
    }

    /// Qué deja en el fondo: puntos del círculo (grilla de 0,43, a 0,05 de la pared) donde no pasó
    /// la fresa, y hasta dónde llega la pared (lo más lejos del centro que corta).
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

    /// El ensayo: el Ø35 × 13 con la fresa de 12, en bloque y como hoy. Las dos dejan el fondo
    /// limpio y la pared en Ø35 a 13; se cuentan las líneas y el camino.
    #[test]
    fn el_agujero_sin_su_herramienta_en_bloque_contra_el_vaciado_de_hoy() {
        let mut g = String::new();
        let vueltas = {
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciado_redondo(Punto2::de_enteros(64, 32), q(35), q(13), q(5), &desbaste(), None, &mut w).unwrap()
        };
        let v = movimientos(&g, &[Q64::CERO, q(6)]);
        let mut h = String::new();
        {
            let dxf = "  0\nSECTION\n  2\nENTITIES\n  0\nCIRCLE\n  8\nAGUJERO\n 10\n64\n 20\n32\n 40\n17.5\n  0\nENDSEC\n  0\nEOF\n";
            let mut e = Vec::new();
            leer(dxf.as_bytes(), |i| {
                if let ItemDxf::Figura(x) = i {
                    e.push(x)
                }
            })
            .unwrap();
            let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
            let p = ParametrosCorte { diametro: q(12), profundidad: q(13), paso_z: q(5), z_seguro: q(5), avance: q(3000), avance_z: q(1000), ..ParametrosCorte::default() };
            let mut w = escritor(|l: &[u8]| h.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        }
        let vh = movimientos(&h, &[]);
        let camino = |v: &[Movimiento]| v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido).map(|m| f(m.longitud)).sum::<f64>();
        let (sin_n, pared_n, fondo_n) = fondo_y_pared(&v, 6.0);
        let (sin_h, pared_h, fondo_h) = fondo_y_pared(&vh, 6.0);
        std::eprintln!("en bloque: {} líneas, {vueltas} vueltas, {:.1} mm de corte, pared Ø{:.4}, fondo {fondo_n}, sin pasar {sin_n}", g.lines().count(), camino(&v), 2.0 * pared_n);
        std::eprintln!("hoy:       {} líneas, {:.1} mm de corte, pared Ø{:.4}, fondo {fondo_h}, sin pasar {sin_h}", h.lines().count(), camino(&vh), 2.0 * pared_h);
        assert_eq!(vueltas, 3, "11,5 de radio hasta la pared, de a 5,4 como mucho");
        assert_eq!((sin_n, fondo_n), (0, -13.0), "fondo limpio a 13");
        assert!((pared_n - 17.5).abs() < 1e-3, "la pared en Ø35 (la corre el control con D1 = 6): {pared_n}");
        assert_eq!((sin_h, fondo_h), (0, -13.0), "el de hoy también");
        assert!(g.contains("O100") && g.contains("G41 D1 G1 X81.5 Y32") && g.contains("M98 P100"), "{g}");
    }

    /// Con la pasada final: la pared, con la fresa de 3 (D2 = 1,5), más lenta.
    #[test]
    fn el_agujero_con_pasada_final() {
        let final_ = Pasada { t: 2, diametro: q(3), d: 2, bajada: q(5), avance: q(1200), avance_z: q(500), paso: Q64::CERO };
        let mut g = String::new();
        {
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciado_redondo(Punto2::de_enteros(64, 32), q(35), q(13), q(5), &desbaste(), Some(&final_), &mut w).unwrap();
        }
        assert!(g.contains("T2 M6") && g.contains("O200") && g.contains("M98 P200") && g.contains("G41 D2"), "{g}");
        // El desbaste con D1 = 6,5 deja medio milímetro; la final lo lleva a Ø35.
        let v = movimientos(&g, &[Q64::CERO, Q64::de_fraccion(13, 2), Q64::de_fraccion(3, 2)]);
        let linea = g.lines().position(|l| l == "O200").unwrap() as u32 + 1;
        let lejos = |v: &[&Movimiento], r: f64| v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido).map(|m| {
            let p = m.tramo.evaluar(Q64::MEDIO);
            ((f(p.x) - 64.0).powi(2) + (f(p.y) - 32.0).powi(2)).sqrt() + r
        }).fold(0.0, f64::max);
        let t1: Vec<&Movimiento> = v.iter().filter(|m| m.linea < linea).collect();
        let t2: Vec<&Movimiento> = v.iter().filter(|m| m.linea > linea).collect();
        assert!((lejos(&t1, 6.0) - 17.0).abs() < 1e-3 && (lejos(&t2, 1.5) - 17.5).abs() < 1e-3, "{} {}", lejos(&t1, 6.0), lejos(&t2, 1.5));
    }

    /// Lo que no se puede, con su motivo.
    #[test]
    fn lo_que_el_vaciado_redondo_no_puede() {
        let mut w = escritor(|_: &[u8]| {}, 4);
        let c = Punto2::de_enteros(0, 0);
        let con = |d: i64| Pasada { diametro: q(d), ..desbaste() };
        let error = |r: Result<u32, ErrorGenerar>| std::format!("{}", r.unwrap_err());
        assert!(error(vaciado_redondo(c, q(35), q(13), q(5), &con(40), None, &mut w)).contains("más grande"));
        assert!(error(vaciado_redondo(c, q(35), q(13), q(5), &con(35), None, &mut w)).contains("es un perforado"));
        assert!(vaciado_redondo(c, q(35), Q64::CERO, q(5), &desbaste(), None, &mut w).is_err());
        assert!(error(vaciado_redondo(c, q(35), q(13), q(5), &desbaste(), Some(&con(35)), &mut w)).contains("pasada final"));
    }
}
