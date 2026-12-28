//! **Ensayo: el vaciado en bloque**, como se escribe en el taller. El vaciado de un rectángulo es
//! un subprograma que solo recorre en XY; las bajadas van afuera, en el programa que lo llama.
//!
//! - **El desbaste (T1):** el bloque `O100` da vueltas del centro hacia afuera (cada una, el
//!   rectángulo con los lados restados; la de más adentro es una línea por el medio). La última
//!   vuelta es **la línea del dibujo con `G41 D1`**: la corre el control, con el radio que el
//!   operador cargó en D1 (con 6,5 en la fresa de 12 deja medio milímetro en la pared).
//! - **La pasada final (T2):** el bloque `O200` es solo la línea del dibujo con `G41 D2`, más
//!   lento: con la fresa chica termina la pared y se come lo que la grande dejó en las esquinas.
//! - **Las bajadas:** ciclos iguales hasta el fondo (el tope), afuera de los bloques. El operador
//!   las edita en el CNC si quiere otra cosa.
//!
//! El dibujo no se corre por ninguna cuenta: las vueltas de adentro son restas, y la pared la
//! compensa el control.

use crate::generador::{ErrorGenerar, Escritor, PASO_LATERAL};
use motor::q64::{Punto2, Q64};

/// Una herramienta del vaciado en bloque: su número, su diámetro (del setup de herramientas),
/// su registro D, cuánto baja cada vez y sus avances (decisiones del operador).
#[derive(Copy, Clone, Debug)]
pub struct Pasada {
    pub t: u32,
    pub diametro: Q64,
    pub d: u32,
    pub bajada: Q64,
    pub avance: Q64,
    pub avance_z: Q64,
}

/// El vaciado en bloque del rectángulo de esquinas `a` (abajo a la izquierda) y `b` (arriba a la
/// derecha), hasta `fondo` (mm debajo de la cara), con el desbaste y la pasada final. Devuelve
/// las vueltas del desbaste (la pared incluida).
pub fn vaciado_en_bloque<F: FnMut(&[u8])>(a: Punto2, b: Punto2, fondo: Q64, z_seguro: Q64, desbaste: &Pasada, final_: &Pasada, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    if fondo <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el vaciado necesita una profundidad"));
    }
    if b.x <= a.x || b.y <= a.y {
        return Err(ErrorGenerar::Parametro("el rectángulo no tiene ancho o alto"));
    }
    for h in [desbaste, final_] {
        if h.diametro <= Q64::CERO || h.bajada <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("cada herramienta necesita su diámetro y su bajada"));
        }
    }
    let centro = Punto2::new((a.x + b.x).mul(Q64::MEDIO), (a.y + b.y).mul(Q64::MEDIO));
    let (hx, hy) = ((b.x - a.x).mul(Q64::MEDIO), (b.y - a.y).mul(Q64::MEDIO));
    let r = desbaste.diametro.mul(Q64::MEDIO);
    if r >= hy {
        return Err(ErrorGenerar::Parametro("la fresa del desbaste no entra en el rectángulo"));
    }
    // Las vueltas de adentro: de la línea del medio (corrida hy) hasta la última antes de la
    // pared (la pared la corre el control); ninguna se separa de la otra más que el paso.
    let paso = desbaste.diametro.mul(PASO_LATERAL);
    let tramo = hy - r;
    let vueltas = ((tramo.0 + paso.0 - 1) / paso.0).max(1) as u32;

    w.comentario("VACIADO EN BLOQUE");
    for (h, o) in [(desbaste, 100), (final_, 200)] {
        let mut l = [0u8; 16];
        w.texto(texto_n(&mut l, "T", h.t, " M6")).fin();
        w.texto("G0").palabra('Z', z_seguro).fin();
        w.texto("G0").palabra('X', centro.x).palabra('Y', centro.y).fin();
        // Ciclos iguales hasta el tope: tantos como hagan falta con esa bajada.
        let ciclos = ((fondo.0 + h.bajada.0 - 1) / h.bajada.0).max(1);
        for k in 1..=ciclos {
            let z = -fondo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(ciclos as i64));
            w.texto("G1").palabra('Z', z).avance(h.avance_z).fin();
            w.texto("M98").palabra('P', Q64::de_entero(o)).fin();
        }
        w.texto("G0").palabra('Z', z_seguro).fin();
    }
    w.texto("M30").fin();

    // El desbaste: del centro hacia afuera, y la pared por la línea del dibujo.
    w.texto("O100").fin();
    for k in (1..=vueltas).rev() {
        let corrida = r + tramo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(vueltas as i64));
        let (ax, ay) = (hx - corrida, (hy - corrida).max(Q64::CERO));
        vuelta(w, centro, ax, ay, desbaste.avance);
    }
    pared(w, a, b, centro, desbaste);
    w.texto("M99").fin();
    // La pasada final: solo la pared, con la fresa chica.
    w.texto("O200").fin();
    pared(w, a, b, centro, final_);
    w.texto("M99").fin();
    Ok(vueltas + 1)
}

/// Una vuelta de adentro: el rectángulo de medio ancho `ax` y medio alto `ay` alrededor del
/// centro, antihorario (de costado concordante), desde la esquina de abajo a la izquierda.
fn vuelta<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: Punto2, ax: Q64, ay: Q64, avance: Q64) {
    let (x0, x1, y0, y1) = (c.x - ax, c.x + ax, c.y - ay, c.y + ay);
    w.texto("G1").palabra('X', x0).palabra('Y', y0).avance(avance).fin();
    for (x, y) in [(x1, y0), (x1, y1), (x0, y1), (x0, y0)] {
        w.texto("G1").palabra('X', x).palabra('Y', y).fin();
    }
}

/// La pared: la línea del dibujo, antihoraria, con la compensación del registro D de la
/// herramienta (a la izquierda: hacia adentro). Entra y sale **por el medio del lado de abajo**,
/// nunca por una esquina: al arrancar y al terminar, el control corre la fresa solo de costado
/// al lado que sigue, y en una esquina quedaría sobre la línea del otro lado (marcaría la
/// pared). Termina en el centro.
fn pared<F: FnMut(&[u8])>(w: &mut Escritor<F>, a: Punto2, b: Punto2, c: Punto2, h: &Pasada) {
    w.texto("G41").palabra('D', Q64::de_entero(h.d as i64)).texto(" G1").palabra('X', c.x).palabra('Y', a.y).avance(h.avance).fin();
    for (x, y) in [(b.x, a.y), (b.x, b.y), (a.x, b.y), (a.x, a.y), (c.x, a.y)] {
        w.texto("G1").palabra('X', x).palabra('Y', y).fin();
    }
    w.texto("G40 G1").palabra('X', c.x).palabra('Y', c.y).fin();
}

/// «T» + número + resto, sin alloc.
fn texto_n<'a>(b: &'a mut [u8; 16], antes: &str, n: u32, despues: &str) -> &'a str {
    let mut k = 0;
    for &c in antes.as_bytes() {
        b[k] = c;
        k += 1;
    }
    let mut dig = [0u8; 10];
    let (mut m, mut d) = (n, 0);
    loop {
        dig[d] = b'0' + (m % 10) as u8;
        d += 1;
        m /= 10;
        if m == 0 {
            break;
        }
    }
    for i in (0..d).rev() {
        b[k] = dig[i];
        k += 1;
    }
    for &c in despues.as_bytes() {
        b[k] = c;
        k += 1;
    }
    core::str::from_utf8(&b[..k]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::{escritor, vaciar, ParametrosCorte};
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, Movimiento, TipoMovimiento, Tramo};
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

    /// Un rectángulo de 200 × 100 × 13: desbaste con la de 12 de a 5, la pasada final con la de 3
    /// de a 5, más lenta.
    fn pasadas() -> (Pasada, Pasada) {
        let desbaste = Pasada { t: 1, diametro: q(12), d: 1, bajada: q(5), avance: q(3000), avance_z: q(1000) };
        let final_ = Pasada { t: 2, diametro: q(3), d: 2, bajada: q(5), avance: q(1200), avance_z: q(500) };
        (desbaste, final_)
    }

    /// Los movimientos con la tabla de radios del control (D1, D2).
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

    /// Lo que pasa a la Z del fondo, con el radio de la fresa: tramos (a, b) en el plano.
    fn al_fondo(v: &[&Movimiento], fondo: f64) -> Vec<((f64, f64), (f64, f64))> {
        let mut t = Vec::new();
        for m in v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido) {
            match m.tramo {
                Tramo::Linea { inicio, fin } if (f(inicio.z) - fondo).abs() < 1e-6 && (f(fin.z) - fondo).abs() < 1e-6 => t.push(((f(inicio.x), f(inicio.y)), (f(fin.x), f(fin.y)))),
                Tramo::Arco(_) => {
                    for i in 0..64 {
                        let (p, r) = (m.tramo.evaluar(Q64::de_fraccion(i, 64)), m.tramo.evaluar(Q64::de_fraccion(i + 1, 64)));
                        if (f(p.z) - fondo).abs() < 1e-6 {
                            t.push(((f(p.x), f(p.y)), (f(r.x), f(r.y))));
                        }
                    }
                }
                _ => {}
            }
        }
        t
    }

    fn distancia(p: (f64, f64), s: ((f64, f64), (f64, f64))) -> f64 {
        let ((ax, ay), (bx, by)) = s;
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = dx * dx + dy * dy;
        let u = if l2 == 0.0 { 0.0 } else { (((p.0 - ax) * dx + (p.1 - ay) * dy) / l2).clamp(0.0, 1.0) };
        ((p.0 - ax - u * dx).powi(2) + (p.1 - ay - u * dy).powi(2)).sqrt()
    }

    /// Puntos del fondo (grilla de 0,5) que ninguna fresa tocó, sin contar lo que una fresa de
    /// radio `queda` deja por fuerza en las esquinas; y hasta dónde llega lo cortado (x, y).
    fn sin_pasar(cortes: &[(Vec<((f64, f64), (f64, f64))>, f64)], queda: f64) -> (usize, (f64, f64, f64, f64)) {
        let mut n = 0;
        let mut caja = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (t, r) in cortes {
            for &((ax, ay), (bx, by)) in t {
                caja = (caja.0.min(ax.min(bx) - r), caja.1.min(ay.min(by) - r), caja.2.max(ax.max(bx) + r), caja.3.max(ay.max(by) + r));
            }
        }
        for i in 0..=400 {
            for j in 0..=200 {
                let p = (i as f64 * 0.5, j as f64 * 0.5);
                // En la esquina, afuera del arco de radio `queda`: no hay fresa redonda que llegue.
                let (u, v) = (p.0.min(200.0 - p.0), p.1.min(100.0 - p.1));
                if u < queda && v < queda && ((queda - u).powi(2) + (queda - v).powi(2)).sqrt() > queda - 1e-9 {
                    continue;
                }
                if !cortes.iter().any(|(t, r)| t.iter().any(|&s| distancia(p, s) <= r + 1e-6)) {
                    n += 1;
                }
            }
        }
        (n, caja)
    }

    /// El ensayo: el vaciado en bloque contra el vaciado de hoy (zigzag con la de 12).
    #[test]
    fn el_rectangulo_en_bloque_contra_el_zigzag_de_hoy() {
        let (desbaste, final_) = pasadas();
        let mut g = String::new();
        let vueltas = {
            let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciado_en_bloque(Punto2::de_enteros(0, 0), Punto2::de_enteros(200, 100), q(13), q(5), &desbaste, &final_, &mut w).unwrap()
        };
        // El operador carga D1 = 6,5 (deja medio milímetro) y D2 = 1,5.
        let v = movimientos(&g, &[Q64::CERO, Q64::de_fraccion(13, 2), Q64::de_fraccion(3, 2)]);
        let linea = |t: &str| g.lines().position(|l| l == t).unwrap() as u32 + 1;
        let (o100, o200) = (linea("O100"), linea("O200"));
        let t1: Vec<&Movimiento> = v.iter().filter(|m| m.linea > o100 && m.linea < o200).collect();
        let t2: Vec<&Movimiento> = v.iter().filter(|m| m.linea > o200).collect();
        let (c1, c2) = (al_fondo(&t1, -13.0), al_fondo(&t2, -13.0));
        let (sin_1, caja_1) = sin_pasar(&[(c1.clone(), 6.0)], 6.0);
        let (sin_12, caja_12) = sin_pasar(&[(c1, 6.0), (c2, 1.5)], 1.5);
        let camino = |v: &[&Movimiento]| v.iter().filter(|m| m.tipo != TipoMovimiento::Rapido).map(|m| f(m.longitud)).sum::<f64>();
        let todos: Vec<&Movimiento> = v.iter().collect();
        std::eprintln!("en bloque: {} líneas, {} vueltas, {:.0} mm de corte (T1 {:.0}, T2 {:.0})", g.lines().count(), vueltas, camino(&todos), camino(&t1), camino(&t2));
        std::eprintln!("  T1 solo: sin pasar {sin_1}, caja {caja_1:?}; con T2: sin pasar {sin_12}, caja {caja_12:?}");

        // El de hoy: zigzag con la de 12 a la misma profundidad.
        let dxf = "  0\nSECTION\n  2\nENTITIES\n  0\nLWPOLYLINE\n 90\n4\n 70\n1\n 10\n0\n 20\n0\n 10\n200\n 20\n0\n 10\n200\n 20\n100\n 10\n0\n 20\n100\n  0\nENDSEC\n  0\nEOF\n";
        let mut e = Vec::new();
        leer(dxf.as_bytes(), |i| {
            if let ItemDxf::Figura(x) = i {
                e.push(x)
            }
        })
        .unwrap();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 16];
        let mut h = String::new();
        {
            let p = ParametrosCorte { diametro: q(12), profundidad: q(13), paso_z: q(5), z_seguro: q(5), avance: q(3000), avance_z: q(1000), ..ParametrosCorte::default() };
            let mut w = escritor(|l: &[u8]| h.push_str(core::str::from_utf8(l).unwrap()), 4);
            vaciar(&mut e, &mut c, &p, &mut w).unwrap();
        }
        let vh = movimientos(&h, &[]);
        let th: Vec<&Movimiento> = vh.iter().collect();
        let (sin_h, caja_h) = sin_pasar(&[(al_fondo(&th, -13.0), 6.0)], 6.0);
        std::eprintln!("zigzag de hoy: {} líneas, {:.0} mm de corte, sin pasar {sin_h}, caja {caja_h:?}", h.lines().count(), camino(&th));

        // El desbaste deja medio milímetro en la pared y R6 en las esquinas; la final llega a la
        // línea del dibujo y deja R1,5.
        let cerca = |a: f64, b: f64| (a - b).abs() < 1e-3;
        assert!(cerca(caja_1.0, 0.5) && cerca(caja_1.2, 199.5) && cerca(caja_1.1, 0.5) && cerca(caja_1.3, 99.5), "{caja_1:?}");
        assert!(cerca(caja_12.0, 0.0) && cerca(caja_12.2, 200.0) && cerca(caja_12.1, 0.0) && cerca(caja_12.3, 100.0), "{caja_12:?}");
        assert_eq!(sin_12, 0, "con la pasada final no queda nada (salvo el R1,5 de las esquinas)");
        assert_eq!(sin_h, 0, "el de hoy también limpia (con R6 en las esquinas)");
    }

    /// Lo que no se puede, con su motivo.
    #[test]
    fn lo_que_el_vaciado_en_bloque_no_puede() {
        let (desbaste, final_) = pasadas();
        let mut w = escritor(|_: &[u8]| {}, 4);
        let (a, b) = (Punto2::de_enteros(0, 0), Punto2::de_enteros(200, 10));
        assert!(std::format!("{}", vaciado_en_bloque(a, b, q(13), q(5), &desbaste, &final_, &mut w).unwrap_err()).contains("no entra"));
        assert!(vaciado_en_bloque(a, Punto2::de_enteros(200, 100), Q64::CERO, q(5), &desbaste, &final_, &mut w).is_err());
        assert!(vaciado_en_bloque(b, a, q(13), q(5), &desbaste, &final_, &mut w).is_err());
    }
}
