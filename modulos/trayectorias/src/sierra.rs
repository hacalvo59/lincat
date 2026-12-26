//! La sierra: un disco que corta rectas. Cada recta de la capa es un corte de una pasada, a la
//! profundidad de la operación, con el disco parado sobre la línea (el ancho del corte es el
//! espesor del disco, centrado en la línea).
//!
//! El disco no corta como una fresa: a una profundidad `d` su borde deja un arco, y en la
//! superficie el corte se pasa del centro del disco `√(d·(D − d))` hacia cada lado (la media
//! cuerda del disco a esa altura). Por eso:
//!
//! - **ranurar** (profundidad fija): el centro va de `a + s` a `b − s`, y el corte en la
//!   superficie llega justo a los extremos de la línea, sin pasarse (el fondo queda en arco);
//! - **cortar** (pasante): el centro va de `a − s` a `b + s`, y el corte atraviesa la pieza en
//!   toda la línea (entra y sale por afuera: es de borde a borde).
//!
//! La brida que aprieta el disco no deja bajar más que `(D − brida) / 2`. Hacia dónde mira el
//! disco (el ángulo de la recta) lo dice el comentario: lo orienta el CNC (con el giro del
//! cabezal) o el agregado de la máquina. El recorrido pasa por el tensor, como todo.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use motor::q64::{Punto2, Q64};
use tensor::{Corrida, Tensor};

/// La media cuerda del disco de diámetro `diametro` en la superficie, con el borde a
/// `profundidad` de ella: `√(d·(D − d))` (el disco entero si baja más que su radio).
pub fn media_cuerda(diametro: Q64, profundidad: Q64) -> Q64 {
    let d = profundidad.clamp(Q64::CERO, diametro.mul(Q64::MEDIO));
    (d * (diametro - d)).raiz()
}

/// Lo más hondo que baja el disco: hasta la brida (sin brida, hasta el eje).
pub fn hondo_maximo(diametro: Q64, brida: Option<Q64>) -> Q64 {
    (diametro - brida.unwrap_or(Q64::CERO)).mul(Q64::MEDIO)
}

/// Un corte de sierra sobre la recta de `a` a `b`. `pasante`: corta de borde a borde (si no,
/// ranura sin pasarse de los extremos). `p.diametro` es el del disco y `p.profundidad`, hasta
/// dónde baja su borde.
pub fn cortar_recta<F: FnMut(&[u8])>(a: Punto2, b: Punto2, brida: Option<Q64>, pasante: bool, p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let largo = (dx * dx + dy * dy).raiz();
    if largo <= Q64::de_fraccion(1, 1000) {
        return Err(ErrorGenerar::Parametro("una recta de la sierra no tiene largo"));
    }
    let d = p.profundidad;
    if d <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la sierra necesita una profundidad"));
    }
    if d > hondo_maximo(p.diametro, brida) {
        return Err(ErrorGenerar::Parametro("la sierra no baja tanto: la brida (o el eje) toca la pieza"));
    }
    let s = media_cuerda(p.diametro, d);
    if !pasante && largo <= s + s {
        return Err(ErrorGenerar::Parametro("la ranura es más corta que lo que corta el disco a esa profundidad"));
    }
    let u = Punto2::new(dx / largo, dy / largo);
    let corrido = if pasante { -s } else { s };
    let p0 = Punto2::new(a.x + u.x * corrido, a.y + u.y * corrido);
    let p1 = Punto2::new(b.x - u.x * corrido, b.y - u.y * corrido);
    // El ángulo de la recta (de 0 a 180: el disco corta igual para los dos lados).
    let mut angulo = Q64::atan2(dy, dx).mul_div(Q64::de_entero(180), Q64::PI);
    if angulo < Q64::CERO {
        angulo += Q64::de_entero(180);
    }
    if angulo >= Q64::de_entero(180) {
        angulo -= Q64::de_entero(180);
    }
    let mut b48 = [0u8; 48];
    let mut texto = [0u8; 64];
    let mut k = 0;
    for parte in ["SIERRA A ", angulo.escribir_corto(2, &mut b48), " GRADOS"] {
        texto[k..k + parte.len()].copy_from_slice(parte.as_bytes());
        k += parte.len();
    }
    w.comentario(core::str::from_utf8(&texto[..k]).unwrap_or("SIERRA"));
    // Arriba, al comienzo, baja de una al fondo y recorre la recta (por el tensor).
    let z = p.z_superficie - d;
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    w.texto("G0").palabra('X', p0.x).palabra('Y', p0.y).fin();
    if let Some(za) = p.z_avance.filter(|za| *za > z) {
        w.texto("G0").palabra('Z', za).fin();
    }
    w.texto("G1").palabra('Z', z).avance(p.avance_z).fin();
    let ida = [p1, p0];
    let mut m = Tensor::VACIO;
    m.vuelta(Punto2::ORIGEN, 1, 1, 0)?;
    let tablas: [&[Punto2]; 1] = [&ida];
    let mut c: Corrida = m.correr(&tablas)?;
    c.saltar(1);
    let q = c.punto();
    w.texto("G1").palabra('X', q.x).palabra('Y', q.y).avance(p.avance).fin();
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generador::escritor;
    extern crate std;
    use std::string::String;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn param(diametro: i64, profundidad: i64) -> ParametrosCorte {
        ParametrosCorte { diametro: q(diametro), profundidad: q(profundidad), z_seguro: q(5), avance: q(3000), avance_z: q(1000), z_avance: None, ..ParametrosCorte::default() }
    }

    fn cortar(a: Punto2, b: Punto2, brida: Option<Q64>, pasante: bool, p: &ParametrosCorte) -> Result<String, ErrorGenerar> {
        let mut g = std::vec::Vec::new();
        {
            let mut w = escritor(|l: &[u8]| g.extend_from_slice(l), 3);
            cortar_recta(a, b, brida, pasante, p, &mut w)?;
        }
        Ok(String::from_utf8(g).unwrap())
    }

    /// La media cuerda: con D 200 y 20 de hondo, √(20 · 180) = 60.
    #[test]
    fn la_media_cuerda_del_disco() {
        assert_eq!(media_cuerda(q(200), q(20)), q(60));
        assert_eq!(media_cuerda(q(200), q(100)), q(100), "hasta el eje, el radio");
        assert_eq!(media_cuerda(q(200), q(150)), q(100), "más que el radio no cambia");
        assert_eq!(hondo_maximo(q(200), Some(q(60))), q(70));
    }

    /// Ranurar no se pasa de la línea; cortar sale por afuera.
    #[test]
    fn ranurar_y_cortar() {
        let (a, b) = (Punto2::de_enteros(0, 10), Punto2::de_enteros(300, 10));
        let g = cortar(a, b, Some(q(60)), false, &param(200, 20)).unwrap();
        assert!(g.contains("(SIERRA A 0 GRADOS)"), "{g}");
        assert!(g.contains("G0 X60 Y10") && g.contains("G1 Z-20 F1000") && g.contains("G1 X240 Y10 F3000"), "{g}");
        let g = cortar(a, b, Some(q(60)), true, &param(200, 20)).unwrap();
        assert!(g.contains("G0 X-60 Y10") && g.contains("G1 X360 Y10"), "{g}");
        // En diagonal: dice su ángulo, y el corte sigue la recta.
        let g = cortar(Punto2::de_enteros(0, 0), Punto2::de_enteros(-100, 100), None, true, &param(200, 20)).unwrap();
        assert!(g.contains("(SIERRA A 135 GRADOS)"), "{g}");
    }

    /// Lo que no se puede, con su motivo.
    #[test]
    fn lo_que_la_sierra_no_puede() {
        let (a, b) = (Punto2::de_enteros(0, 0), Punto2::de_enteros(100, 0));
        let e = cortar(a, b, Some(q(60)), false, &param(200, 80)).unwrap_err();
        assert!(std::format!("{e}").contains("brida"), "{e}");
        let e = cortar(a, b, None, false, &param(200, 20)).unwrap_err();
        assert!(std::format!("{e}").contains("más corta"), "{e}");
        assert!(cortar(a, a, None, true, &param(200, 20)).is_err());
        assert!(cortar(a, b, None, true, &param(200, 0)).is_err());
    }
}
