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
use dibujo::contorno::{Elemento, Figura};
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
    /// Lo más que se separa una vuelta de la anterior (0: el 45 % del diámetro).
    pub paso: Q64,
}

/// El vaciado en bloque del rectángulo de esquinas `a` (abajo a la izquierda) y `b` (arriba a la
/// derecha), hasta `fondo` (mm debajo de la cara), con el desbaste y, si hay, la pasada final.
/// Devuelve las vueltas del desbaste (la pared incluida).
pub fn vaciado_en_bloque<F: FnMut(&[u8])>(a: Punto2, b: Punto2, fondo: Q64, z_seguro: Q64, desbaste: &Pasada, final_: Option<&Pasada>, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    validar(fondo, desbaste, final_)?;
    if b.x <= a.x || b.y <= a.y {
        return Err(ErrorGenerar::Parametro("el rectángulo no tiene ancho o alto"));
    }
    let centro = Punto2::new((a.x + b.x).mul(Q64::MEDIO), (a.y + b.y).mul(Q64::MEDIO));
    medir_rectangulo(a, b, desbaste)?;
    principal(w, "VACIADO EN BLOQUE", centro, fondo, z_seguro, desbaste, final_);
    let vueltas = bloque_rectangulo(w, a, b, desbaste, 100)?;
    // La pasada final: solo la pared, con la fresa chica.
    if let Some(h) = final_ {
        w.texto("O200").fin();
        w.olvidar_avance();
        pared(w, a, b, centro, h);
        w.texto("M99").fin();
    }
    Ok(vueltas)
}

/// ¿Entra la fresa del desbaste en el rectángulo? Da las vueltas de adentro y lo que recorren.
fn medir_rectangulo(a: Punto2, b: Punto2, h: &Pasada) -> Result<(u32, Q64), ErrorGenerar> {
    if b.x <= a.x || b.y <= a.y {
        return Err(ErrorGenerar::Parametro("el rectángulo no tiene ancho o alto"));
    }
    let hy = (b.y - a.y).mul(Q64::MEDIO);
    let r = h.diametro.mul(Q64::MEDIO);
    if r >= hy {
        return Err(ErrorGenerar::Parametro("la fresa del desbaste no entra en el rectángulo"));
    }
    // De la línea del medio (corrida hy) hasta la última antes de la pared (la pared la corre el
    // control); ninguna se separa de la otra más que el paso.
    let tramo = hy - r;
    Ok((vueltas_para(tramo, h), tramo))
}

/// El bloque `O<o>` del rectángulo: vueltas del centro hacia afuera (cada una, el rectángulo con
/// los lados restados; la de más adentro es una línea por el medio) y la pared por la línea del
/// dibujo con `G41 D`, y `M99`. Devuelve las vueltas (la pared incluida).
pub fn bloque_rectangulo<F: FnMut(&[u8])>(w: &mut Escritor<F>, a: Punto2, b: Punto2, h: &Pasada, o: u32) -> Result<u32, ErrorGenerar> {
    let (vueltas, tramo) = medir_rectangulo(a, b, h)?;
    let centro = Punto2::new((a.x + b.x).mul(Q64::MEDIO), (a.y + b.y).mul(Q64::MEDIO));
    let (hx, hy) = ((b.x - a.x).mul(Q64::MEDIO), (b.y - a.y).mul(Q64::MEDIO));
    let r = h.diametro.mul(Q64::MEDIO);
    w.texto("O").palabra_sin_espacio(o).fin();
    // Se entra con la F de la bajada: el bloque escribe la suya.
    w.olvidar_avance();
    for k in (1..=vueltas).rev() {
        let corrida = r + tramo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(vueltas as i64));
        let (ax, ay) = (hx - corrida, (hy - corrida).max(Q64::CERO));
        vuelta(w, centro, ax, ay, h.avance);
    }
    pared(w, a, b, centro, h);
    w.texto("M99").fin();
    Ok(vueltas + 1)
}

/// Una figura que se vacía en bloque: un rectángulo derecho o un círculo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FiguraBloque {
    Rectangulo { a: Punto2, b: Punto2 },
    Circulo { c: Punto2, diametro: Q64 },
}

impl FiguraBloque {
    /// Las figuras de una capa: círculos enteros (cada uno la suya) o cuatro rectas que forman un
    /// rectángulo derecho. Lo demás no se vacía en bloque (todavía): `None`.
    pub fn de(elementos: &[Elemento], mut f: impl FnMut(FiguraBloque)) -> Option<usize> {
        let vuelta = Q64::PI.0 * 2;
        let entero = |b: Q64| b.0.abs() >= vuelta - 64;
        if !elementos.is_empty() && elementos.iter().all(|e| matches!(e.figura, Figura::Arco { barrido, .. } if entero(barrido))) {
            for e in elementos {
                if let Figura::Arco { c, r, .. } = e.figura {
                    f(FiguraBloque::Circulo { c, diametro: r + r });
                }
            }
            return Some(elementos.len());
        }
        if elementos.len() != 4 {
            return None;
        }
        let (mut a, mut b) = (Punto2::new(Q64::MAX, Q64::MAX), Punto2::new(Q64::MIN, Q64::MIN));
        for e in elementos {
            let Figura::Linea { a: p, b: q } = e.figura else { return None };
            for x in [p, q] {
                a = Punto2::new(a.x.min(x.x), a.y.min(x.y));
                b = Punto2::new(b.x.max(x.x), b.y.max(x.y));
            }
        }
        // Cada recta, un lado entero: horizontal arriba o abajo, o vertical a un costado.
        let lado = |p: Punto2, q: Punto2| {
            let (lo, hi) = (Punto2::new(p.x.min(q.x), p.y.min(q.y)), Punto2::new(p.x.max(q.x), p.y.max(q.y)));
            (p.y == q.y && (p.y == a.y || p.y == b.y) && lo.x == a.x && hi.x == b.x) as u8 | ((p.x == q.x && (p.x == a.x || p.x == b.x) && lo.y == a.y && hi.y == b.y) as u8) << 1
        };
        let mut h = [0u8; 4];
        for (k, e) in elementos.iter().enumerate() {
            let Figura::Linea { a: p, b: q } = e.figura else { return None };
            h[k] = lado(p, q);
        }
        let horizontales = h.iter().filter(|&&x| x == 1).count();
        let verticales = h.iter().filter(|&&x| x == 2).count();
        if horizontales != 2 || verticales != 2 || b.x <= a.x || b.y <= a.y {
            return None;
        }
        f(FiguraBloque::Rectangulo { a, b });
        Some(1)
    }

    pub fn centro(&self) -> Punto2 {
        match *self {
            FiguraBloque::Rectangulo { a, b } => Punto2::new((a.x + b.x).mul(Q64::MEDIO), (a.y + b.y).mul(Q64::MEDIO)),
            FiguraBloque::Circulo { c, .. } => c,
        }
    }

    /// Su bloque `O<o>` con la herramienta `h`.
    pub fn bloque<F: FnMut(&[u8])>(&self, w: &mut Escritor<F>, h: &Pasada, o: u32) -> Result<u32, ErrorGenerar> {
        match *self {
            FiguraBloque::Rectangulo { a, b } => bloque_rectangulo(w, a, b, h, o),
            FiguraBloque::Circulo { c, diametro } => crate::redonda::bloque_redondo(w, c, diametro, h, o),
        }
    }

    /// ¿Se puede? (la fresa entra; un agujero con herramienta de su diámetro es un perforado).
    pub fn probar(&self, h: &Pasada) -> Result<(), ErrorGenerar> {
        match *self {
            FiguraBloque::Rectangulo { a, b } => medir_rectangulo(a, b, h).map(|_| ()),
            FiguraBloque::Circulo { diametro, .. } => crate::redonda::medir_redondo(diametro, h).map(|_| ()),
        }
    }
}

/// Lo que todo vaciado en bloque necesita: profundidad, y cada herramienta con su diámetro y su
/// bajada.
pub(crate) fn validar(fondo: Q64, desbaste: &Pasada, final_: Option<&Pasada>) -> Result<(), ErrorGenerar> {
    if fondo <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el vaciado necesita una profundidad"));
    }
    for h in core::iter::once(desbaste).chain(final_) {
        if h.diametro <= Q64::CERO || h.bajada <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("cada herramienta necesita su diámetro y su bajada"));
        }
    }
    Ok(())
}

/// Las vueltas de adentro para recorrer `tramo` (de la de más adentro a la pared) sin que
/// ninguna se separe de la anterior más que el paso de la fresa.
pub(crate) fn vueltas_para(tramo: Q64, h: &Pasada) -> u32 {
    let paso = if h.paso > Q64::CERO { h.paso } else { h.diametro.mul(PASO_LATERAL) };
    ((tramo.0 + paso.0 - 1) / paso.0).max(1) as u32
}

/// El programa principal de los ensayos: por cada herramienta, su cambio y sus ciclos (`O100` el
/// desbaste, `O200` la pasada final), y `M30`.
pub(crate) fn principal<F: FnMut(&[u8])>(w: &mut Escritor<F>, titulo: &str, centro: Punto2, fondo: Q64, z_seguro: Q64, desbaste: &Pasada, final_: Option<&Pasada>) {
    w.comentario(titulo);
    for (h, o) in core::iter::once((desbaste, 100)).chain(final_.map(|h| (h, 200))) {
        w.texto("T").palabra_sin_espacio(h.t).texto(" M6").fin();
        ciclos(w, centro, Q64::CERO, fondo, z_seguro, h, o);
    }
    w.texto("M30").fin();
}

/// Los ciclos de un bloque, en el programa principal: arriba del centro, y ciclos iguales hasta
/// el tope (`superficie − fondo`), cada uno una bajada y `M98 P<o>`. Las bajadas van afuera del
/// bloque; el operador las edita en el CNC si quiere otra cosa.
pub fn ciclos<F: FnMut(&[u8])>(w: &mut Escritor<F>, centro: Punto2, superficie: Q64, fondo: Q64, z_seguro: Q64, h: &Pasada, o: u32) {
    w.texto("G0").palabra('Z', z_seguro).fin();
    w.texto("G0").palabra('X', centro.x).palabra('Y', centro.y).fin();
    let ciclos = ((fondo.0 + h.bajada.0 - 1) / h.bajada.0).max(1);
    for k in 1..=ciclos {
        let z = superficie - fondo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(ciclos as i64));
        w.texto("G1").palabra('Z', z).avance(h.avance_z).fin();
        w.texto("M98").palabra('P', Q64::de_entero(o as i64)).fin();
        // Del bloque vuelve con su F: la bajada que sigue escribe la suya.
        w.olvidar_avance();
    }
    w.texto("G0").palabra('Z', z_seguro).fin();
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
        let desbaste = Pasada { t: 1, diametro: q(12), d: 1, bajada: q(5), avance: q(3000), avance_z: q(1000), paso: Q64::CERO };
        let final_ = Pasada { t: 2, diametro: q(3), d: 2, bajada: q(5), avance: q(1200), avance_z: q(500), paso: Q64::CERO };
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
            vaciado_en_bloque(Punto2::de_enteros(0, 0), Punto2::de_enteros(200, 100), q(13), q(5), &desbaste, Some(&final_), &mut w).unwrap()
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
        assert!(std::format!("{}", vaciado_en_bloque(a, b, q(13), q(5), &desbaste, Some(&final_), &mut w).unwrap_err()).contains("no entra"));
        assert!(vaciado_en_bloque(a, Punto2::de_enteros(200, 100), Q64::CERO, q(5), &desbaste, Some(&final_), &mut w).is_err());
        assert!(vaciado_en_bloque(b, a, q(13), q(5), &desbaste, Some(&final_), &mut w).is_err());
    }
}
