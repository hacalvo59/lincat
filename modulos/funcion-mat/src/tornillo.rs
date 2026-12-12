//! El movimiento de tornillo: círculo, hélice, rosca y rosca cónica (ids en el módulo `tabla`).
//!
//! Las funciones que cargan los datos del tornillo. Las recetas que las combinan en un
//! tensor están en `tensor` (`recetas`). Lo que se enciende decide qué es:
//!
//! | Perfil | Casillas | En el G-code |
//! |---|---|---|
//! | Círculo | ubicación + tamaño + giro | G2/G3 con I J |
//! | Hélice | + paso | además, Z |
//! | Rosca | + profundidad | una hélice por pasada |
//! | Rosca cónica | + ángulo | el radio cae con la Z |
//!
//! Se calcula una vez, cuando cambia el dato (la tabla de la vuelta, el Δz, los radios);
//! después cada paso es solo sumas y máscaras.

use tabla::{flag, id};
use crate::{fuera, FueraDeDominio};
use motor::q64::{Punto2, Q64};

/// Bits de la vuelta (2ⁿ pasos): mínimo y máximo.
pub const BITS_MIN: u8 = 8;
pub const BITS_MAX: u8 = 20;
/// Radio máximo de la figura (32 m).
pub const RADIO_MAX: Q64 = Q64::de_entero(1 << 15);
/// Pasadas máximas de una rosca.
pub const PASADAS_MAX: usize = 64;

/// Altura de la rosca ISO métrica en la tuerca: 5/8 H = 5√3/16 · P (Machinery's
/// Handbook; ISO 68-1). 0,5412658773652741542… redondeado a Q64 (80 cifras).
pub const ISO_INTERIOR: Q64 = Q64(9_984_593_115_589_071_938);
/// Altura de la rosca ISO métrica en el tornillo: 17/24 H = 17√3/48 · P
/// (ISO 965: d3 = d − 1,226869·P). 0,6134346610139773748… redondeado a Q64.
pub const ISO_EXTERIOR: Q64 = Q64(11_315_872_197_667_614_864);

/// Puntos de la tabla de una vuelta de `bits` bits.
pub const fn puntos_tabla(bits: u8) -> usize {
    1usize << bits
}

/// Bytes que ocupa la tabla de una vuelta (los pide quien llama).
pub const fn bytes_tabla(bits: u8) -> usize {
    puntos_tabla(bits) * core::mem::size_of::<Punto2>()
}

const fn comprobar_bits(f: u8, bits: u8) -> Result<usize, FueraDeDominio> {
    if bits < BITS_MIN || bits > BITS_MAX {
        return Err(fuera(f, "los bits de la vuelta van de 8 a 20"));
    }
    Ok(puntos_tabla(bits))
}

/// El ángulo del paso `k` de una vuelta de 2^`bits` pasos, en radianes (2π·k/2ⁿ), con un
/// solo redondeo.
const fn angulo_paso(k: usize, bits: u8) -> Q64 {
    Q64((Q64::TAU.0 * k as i128 + (1i128 << (bits - 1))) >> bits)
}

/// Los bits de la vuelta más chicos con los que el arco entre dos pasos de radio
/// `radio` no pasa de `cuerda` (2πr/2ⁿ ≤ cuerda), o `BITS_MAX` si no alcanza.
pub fn bits_para(radio: Q64, cuerda: Q64) -> Result<u8, FueraDeDominio> {
    if cuerda <= Q64::CERO {
        return Err(fuera(id::TAMANO, "la cuerda tiene que ser mayor que cero"));
    }
    let largo = Q64::TAU.mul(radio.abs());
    let mut bits = BITS_MIN;
    while bits < BITS_MAX && Q64(largo.0 >> bits) > cuerda {
        bits += 1;
    }
    Ok(bits)
}

// ── Tamaño (0x70, carga) ───────────────────────────────────────────────────────────

/// **Tamaño (0x70, carga).** Llena `tabla` con los 2^`bits` puntos de la circunferencia de
/// radio `radio`, relativos al centro, en sentido antihorario desde +X.
///
/// - Dominio: 0 < radio ≤ `RADIO_MAX`; `bits` entre `BITS_MIN` y `BITS_MAX`; la tabla
///   mide exactamente 2^`bits` puntos.
/// - Se calcula un octavo con seno y coseno; los otros siete salen intercambiando y
///   cambiando signos (exactos).
/// - Precisión medida (Q64): 10⁻¹⁴ por mm de radio como mucho, lo que deja ver la coma flotante
///   de la prueba (`tamano_contra_coma_flotante`; con Q64 era 4·10⁻¹⁰).
pub fn tamano(radio: Q64, bits: u8, tabla: &mut [Punto2]) -> Result<(), FueraDeDominio> {
    tamano_orientado(radio, Punto2::new(Q64::UNO, Q64::CERO), bits, tabla)
}

/// **Tamaño (0x70), orientado:** como [`tamano`], pero la vuelta empieza en la dirección
/// `u` (un vector unitario) en lugar de +X: el punto k es el de [`tamano`] girado por `u`.
/// Se gira una vez, al cargar; después la tabla solo se lee.
///
/// - Dominio: el de [`tamano`]; |u| entre 0,999 y 1,001.
/// - Un cuarto de vuelta se calcula (un octavo con seno y coseno, el otro reflejado) y se
///   gira; los otros tres cuartos salen exactos girando 90° (intercambiar y cambiar signo).
///   Con u = (1, 0) da lo mismo, bit a bit, que sin girar.
pub fn tamano_orientado(radio: Q64, u: Punto2, bits: u8, tabla: &mut [Punto2]) -> Result<(), FueraDeDominio> {
    let n = comprobar_bits(id::TAMANO, bits)?;
    if tabla.len() != n {
        return Err(fuera(id::TAMANO, "la tabla no mide 2^bits puntos"));
    }
    if radio <= Q64::CERO || radio > RADIO_MAX {
        return Err(fuera(id::TAMANO, "el radio va de 0 a 32 m"));
    }
    let largo2 = u.x.mul(u.x) + u.y.mul(u.y);
    if largo2 < Q64::de_fraccion(998, 1000) || largo2 > Q64::de_fraccion(1002, 1000) {
        return Err(fuera(id::TAMANO, "la dirección de la vuelta tiene que ser un vector unitario"));
    }
    let cuarto = n / 4;
    // El primer cuarto sin girar: un octavo calculado y el otro reflejado en la diagonal.
    for k in 0..=n / 8 {
        let (s, c) = angulo_paso(k, bits).sin_cos();
        let (x, y) = (radio.mul(c), radio.mul(s));
        tabla[k] = Punto2::new(x, y);
        tabla[cuarto - k] = Punto2::new(y, x);
    }
    // Girado por u, y los otros tres cuartos a 90°, 180° y 270°.
    for k in 0..cuarto {
        let q = tabla[k];
        let (x, y) = (q.x.mul(u.x) - q.y.mul(u.y), q.x.mul(u.y) + q.y.mul(u.x));
        tabla[k] = Punto2::new(x, y);
        tabla[k + cuarto] = Punto2::new(-y, x);
        tabla[k + 2 * cuarto] = Punto2::new(-x, -y);
        tabla[k + 3 * cuarto] = Punto2::new(y, -x);
    }
    Ok(())
}

// ── Radios de rosca (0x71, carga) ──────────────────────────────────────────────────────

/// Altura radial de la rosca ISO métrica de paso `paso` (interior o exterior).
pub fn altura_rosca(paso: Q64, afuera: bool) -> Q64 {
    paso * if afuera { ISO_EXTERIOR } else { ISO_INTERIOR }
}

/// **Radios de rosca (0x71, carga).** Los radios del centro de la fresa en cada pasada de una rosca
/// ISO métrica de diámetro mayor `mayor` y paso `paso`, de la menos honda a la final.
/// Interior o exterior según el bit `flag::AFUERA`. Devuelve cuántos radios escribió.
///
/// - Dominio: mayor > paso > 0; 1 ≤ pasadas ≤ 64; radio de la fresa ≥ 0. Interior:
///   la fresa tiene que entrar (mayor/2 − r − altura > 0).
/// - Pasada k de n: interior mayor/2 − r − h + h·k/n; exterior mayor/2 + r + h − h·k/n.
pub fn profundidad(mayor: Q64, paso: Q64, pasadas: u8, radio_fresa: Q64, flags: u16, radios: &mut [Q64; PASADAS_MAX]) -> Result<usize, FueraDeDominio> {
    let f = id::RADIOS_ROSCA;
    if paso <= Q64::CERO {
        return Err(fuera(f, "la rosca necesita el paso"));
    }
    if mayor <= paso {
        return Err(fuera(f, "el diámetro mayor tiene que ser más grande que el paso"));
    }
    if pasadas == 0 || pasadas as usize > PASADAS_MAX {
        return Err(fuera(f, "las pasadas van de 1 a 64"));
    }
    if radio_fresa < Q64::CERO {
        return Err(fuera(f, "el radio de la fresa no puede ser negativo"));
    }
    let afuera = flags & flag::AFUERA != 0;
    let h = altura_rosca(paso, afuera);
    let medio_mayor = mayor.mul(Q64::MEDIO);
    let n = pasadas as i64;
    if afuera {
        let final_ = medio_mayor + radio_fresa;
        for k in 1..=n {
            radios[(k - 1) as usize] = final_ + h - h * Q64::de_entero(k) / Q64::de_entero(n);
        }
    } else {
        let final_ = medio_mayor - radio_fresa;
        if final_ - h <= Q64::CERO {
            return Err(fuera(f, "la fresa de roscar no entra en el agujero de la rosca"));
        }
        for k in 1..=n {
            radios[(k - 1) as usize] = final_ - h + h * Q64::de_entero(k) / Q64::de_entero(n);
        }
    }
    Ok(pasadas as usize)
}

// ── Cónica (las tablas de la posición ángulo) ───────────────────────────────────────────────────────────

/// **Cónica (carga para la posición ángulo).** Las dos tablas de la rosca cónica, que después no se tocan más:
/// - `a`: el primer giro, cuyo radio cae de `radio` a `radio − caida` a lo largo de la
///   vuelta, en el sentido en que se va a leer (ya es una espiral: no hay salto al pasar
///   de una vuelta a la otra);
/// - `b`: cuánto se acerca al centro cada punto en cada vuelta.
///
/// En la vuelta t se lee a[k] − t·b[k] (t entero: una multiplicación entera, exacta).
/// La vuelta cambia cada vez que la lectura llega al índice 0. NPT: caída = paso/32
/// (1:16 en el diámetro).
///
/// Dominio: el de Tamaño para `radio`; |caída| < radio. Cuántas vueltas caben sin
/// llegar al centro lo controla quien llama.
pub fn angulo(radio: Q64, caida: Q64, bits: u8, flags: u16, a: &mut [Punto2], b: &mut [Punto2]) -> Result<(), FueraDeDominio> {
    if caida.abs() >= radio {
        return Err(fuera(id::CONICA, "la caída por vuelta tiene que ser menor que el radio"));
    }
    if a.len() != b.len() {
        return Err(fuera(id::CONICA, "las dos tablas tienen que medir lo mismo"));
    }
    tamano(radio, bits, a)?;
    let n = a.len();
    if caida == Q64::CERO {
        b.iter_mut().for_each(|p| *p = Punto2::ORIGEN);
        return Ok(());
    }
    tamano(caida.abs(), bits, b)?;
    if caida < Q64::CERO {
        b.iter_mut().for_each(|p| *p = Punto2::new(-p.x, -p.y));
    }
    let horario = flags & flag::HORARIO != 0;
    for (k, (pa, pb)) in a.iter_mut().zip(b.iter()).enumerate() {
        // Qué parte de la vuelta ya pasó al llegar a k desde el índice 0.
        let hecho = if horario { (n - k) & (n - 1) } else { k };
        let (num, den) = (Q64(hecho as i128), Q64(n as i128));
        pa.x -= pb.x.mul_div(num, den);
        pa.y -= pb.y.mul_div(num, den);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn f(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    fn tabla(radio: Q64, bits: u8) -> Vec<Punto2> {
        let mut t = vec![Punto2::ORIGEN; puntos_tabla(bits)];
        tamano(radio, bits, &mut t).unwrap();
        t
    }

    /// Error máximo (mm) de la tabla contra r·cos, r·sin en f64.
    fn error_tabla(t: &[Punto2], r: f64) -> f64 {
        let n = t.len() as f64;
        t.iter()
            .enumerate()
            .map(|(k, p)| {
                let a = core::f64::consts::TAU * k as f64 / n;
                (f(p.x) - r * a.cos()).abs().max((f(p.y) - r * a.sin()).abs())
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn tamano_contra_coma_flotante() {
        // El seno y el coseno de Q64 están a 1 unidad de 2⁻⁶⁴: lo que se ve es el error de la
        // coma flotante de la prueba. Cota: 10⁻¹⁴ por mm de radio (con Q32 era 4·10⁻¹⁰).
        for (r, bits) in [(10, 16), (500, 16), (3, 8), (30000, 20)] {
            let t = tabla(Q64::de_entero(r), bits);
            let e = error_tabla(&t, r as f64);
            std::println!("Tamaño r = {r} mm, 2^{bits}: error máximo {e:.3e} mm ({:.2e} por mm)", e / r as f64);
            assert!(e < 1e-14 * r as f64, "r {r}: {e}");
        }
    }

    #[test]
    fn tamano_orientado_contra_coma_flotante() {
        // Dirección de 30°: la tabla es la de siempre girada 30°.
        let (bits, r) = (12u8, 7.5);
        let a = core::f64::consts::PI / 6.0;
        let u = Punto2::new(Q64((a.cos() * 18_446_744_073_709_551_616.0).round() as i128), Q64((a.sin() * 18_446_744_073_709_551_616.0).round() as i128));
        let mut t = vec![Punto2::ORIGEN; puntos_tabla(bits)];
        tamano_orientado(Q64::de_fraccion(15, 2), u, bits, &mut t).unwrap();
        let n = t.len() as f64;
        let e = t.iter().enumerate().map(|(k, p)| {
            let b = a + core::f64::consts::TAU * k as f64 / n;
            (f(p.x) - r * b.cos()).abs().max((f(p.y) - r * b.sin()).abs())
        }).fold(0.0, f64::max);
        std::println!("Tamaño orientado 30°, r = 7,5: error máximo {e:.3e} mm");
        assert!(e < 1e-14 * r * 2.0, "{e}");
        // Sin girar da lo mismo que tamano.
        let mut sin = vec![Punto2::ORIGEN; puntos_tabla(bits)];
        tamano_orientado(Q64::de_fraccion(15, 2), Punto2::new(Q64::UNO, Q64::CERO), bits, &mut sin).unwrap();
        assert_eq!(sin, tabla(Q64::de_fraccion(15, 2), bits));
        assert!(tamano_orientado(Q64::UNO, Punto2::new(Q64::MEDIO, Q64::CERO), bits, &mut sin).is_err());
    }

    #[test]
    fn tamano_simetrico_exacto() {
        let t = tabla(Q64::de_entero(10), 12);
        let n = t.len();
        for k in 0..n {
            // Media vuelta más allá: el punto opuesto, bit a bit.
            let o = t[(k + n / 2) % n];
            assert_eq!((o.x, o.y), (-t[k].x, -t[k].y), "k {k}");
        }
        assert_eq!(t[0], Punto2::new(Q64::de_entero(10), Q64::CERO));
        assert_eq!(t[n / 4], Punto2::new(Q64::CERO, Q64::de_entero(10)));
    }

    #[test]
    fn tamano_fuera_de_dominio() {
        let mut t = vec![Punto2::ORIGEN; 256];
        assert_eq!(tamano(Q64::CERO, 8, &mut t).unwrap_err().id, id::TAMANO);
        assert!(tamano(Q64::de_entero(-1), 8, &mut t).is_err());
        assert!(tamano(Q64::de_entero(40_000), 8, &mut t).is_err());
        assert!(tamano(Q64::UNO, 7, &mut t).is_err());
        assert!(tamano(Q64::UNO, 9, &mut t).is_err(), "la tabla no mide 2^9");
        assert!(tamano(Q64::UNO, 8, &mut t).is_ok());
    }

    #[test]
    fn bits_para_el_radio() {
        // 2π·10/2^16 = 0,96 µm; 2π·500/2^19 = 6 µm.
        assert_eq!(bits_para(Q64::de_entero(10), Q64::de_fraccion(1, 1000)).unwrap(), 16);
        assert_eq!(bits_para(Q64::de_entero(500), Q64::de_fraccion(1, 1000)).unwrap(), 20);
        assert_eq!(bits_para(Q64::de_fraccion(1, 10), Q64::de_entero(1)).unwrap(), BITS_MIN);
        assert!(bits_para(Q64::UNO, Q64::CERO).is_err());
    }



    /// ISO 965-1: diámetro menor de la tuerca (D1) y del núcleo del tornillo (d3).
    #[test]
    fn profundidad_contra_iso_965() {
        let filas = [(6.0, 1.0, 4.917, 4.773), (8.0, 1.25, 6.647, 6.466), (10.0, 1.5, 8.376, 8.160), (12.0, 1.75, 10.106, 9.853)];
        for (d, p, d1, d3) in filas {
            let (dq, pq) = (Q64::de_fraccion((d * 1000.0) as i64, 1000), Q64::de_fraccion((p * 1000.0) as i64, 1000));
            let menor_tuerca = d - 2.0 * f(altura_rosca(pq, false));
            let nucleo = d - 2.0 * f(altura_rosca(pq, true));
            assert!((menor_tuerca - d1).abs() < 0.0006, "M{d}: D1 {menor_tuerca}");
            assert!((nucleo - d3).abs() < 0.0006, "M{d}: d3 {nucleo}");
            // Con fresa de radio 2 y 3 pasadas, la última llega a la altura entera.
            let mut rs = [Q64::CERO; PASADAS_MAX];
            let r = Q64::de_entero(2);
            assert_eq!(profundidad(dq, pq, 3, r, 0, &mut rs).unwrap(), 3);
            assert_eq!(rs[2], dq.mul(Q64::MEDIO) - r);
            assert!(rs[0] < rs[1] && rs[1] < rs[2]);
            profundidad(dq, pq, 3, r, flag::AFUERA, &mut rs).unwrap();
            assert_eq!(rs[2], dq.mul(Q64::MEDIO) + r);
            assert!(rs[0] > rs[1] && rs[1] > rs[2]);
        }
    }

    #[test]
    fn profundidad_fuera_de_dominio() {
        let mut rs = [Q64::CERO; PASADAS_MAX];
        let (d, p) = (Q64::de_entero(6), Q64::UNO);
        assert!(profundidad(d, Q64::CERO, 1, Q64::UNO, 0, &mut rs).is_err());
        assert!(profundidad(Q64::UNO, p, 1, Q64::CERO, 0, &mut rs).is_err());
        assert!(profundidad(d, p, 0, Q64::UNO, 0, &mut rs).is_err());
        assert!(profundidad(d, p, 65, Q64::UNO, 0, &mut rs).is_err());
        assert_eq!(profundidad(d, p, 1, Q64::de_entero(3), 0, &mut rs).unwrap_err().motivo, "la fresa de roscar no entra en el agujero de la rosca");
        assert!(profundidad(d, p, 1, Q64::de_entero(3), flag::AFUERA, &mut rs).is_ok(), "afuera la fresa siempre entra");
    }

}
