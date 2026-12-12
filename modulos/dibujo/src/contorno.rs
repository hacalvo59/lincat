//! Geometría 2D de contornos (Q64.32, sin alloc): figuras (recta, arco),
//! encadenado de piezas sueltas en contornos, orientación y offset
//! (compensación del radio de herramienta).

use fijos::nombre::Nombre;
use motor::q64::{Punto2, Q64};

/// Tolerancia de unión entre extremos: 0,001 mm.
pub const TOLERANCIA_UNION: Q64 = Q64::de_fraccion(1, 1000);

/// Recta o arco 2D.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Figura {
    Linea { a: Punto2, b: Punto2 },
    /// Arco de centro `c` y radio `r`, desde el ángulo `ang` con barrido con
    /// signo (positivo = antihorario). Un círculo completo tiene barrido ±2π.
    Arco { c: Punto2, r: Q64, ang: Q64, barrido: Q64 },
}

impl Figura {
    pub fn inicio(&self) -> Punto2 {
        match *self {
            Figura::Linea { a, .. } => a,
            Figura::Arco { c, r, ang, .. } => c.polar(r, ang),
        }
    }

    pub fn fin(&self) -> Punto2 {
        match *self {
            Figura::Linea { b, .. } => b,
            Figura::Arco { c, r, ang, barrido } => c.polar(r, ang + barrido),
        }
    }

    pub fn es_circulo(&self) -> bool {
        matches!(*self, Figura::Arco { barrido, .. } if barrido.abs() >= Q64::TAU - Q64::de_fraccion(1, 1_000_000))
    }

    /// La misma figura recorrida al revés.
    pub fn invertida(&self) -> Figura {
        match *self {
            Figura::Linea { a, b } => Figura::Linea { a: b, b: a },
            Figura::Arco { c, r, ang, barrido } => Figura::Arco { c, r, ang: ang + barrido, barrido: -barrido },
        }
    }

    pub fn longitud(&self) -> Q64 {
        match *self {
            Figura::Linea { a, b } => a.distancia(&b),
            Figura::Arco { r, barrido, .. } => r * barrido.abs(),
        }
    }

    /// Dirección de avance (unitaria) al inicio.
    pub fn tangente_inicio(&self) -> Punto2 {
        match *self {
            Figura::Linea { a, b } => (b - a).normalizar(),
            Figura::Arco { ang, barrido, .. } => {
                let (s, c) = ang.sin_cos();
                let t = Punto2::new(-s, c);
                if barrido.es_negativo() { -t } else { t }
            }
        }
    }

    /// Dirección de avance (unitaria) al final.
    pub fn tangente_fin(&self) -> Punto2 {
        match *self {
            Figura::Linea { .. } => self.tangente_inicio(),
            Figura::Arco { ang, barrido, .. } => {
                let (s, c) = (ang + barrido).sin_cos();
                let t = Punto2::new(-s, c);
                if barrido.es_negativo() { -t } else { t }
            }
        }
    }

    /// Aporte al área con signo (fórmula del cordón + segmento circular).
    /// La suma sobre un contorno cerrado da su área (positiva = antihorario).
    pub fn area_firmada(&self) -> Q64 {
        let (p0, p1) = (self.inicio(), self.fin());
        let cordon = p0.cruz(&p1).mul(Q64::MEDIO);
        match *self {
            Figura::Linea { .. } => cordon,
            Figura::Arco { r, barrido, .. } => {
                // r²/2 · (θ − sen θ)
                cordon + (r * r).mul(Q64::MEDIO) * (barrido - barrido.sin())
            }
        }
    }
}

/// Figura con su capa y la entidad DXF de la que vino.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Elemento {
    pub figura: Figura,
    pub capa: Nombre,
    pub entidad: u32,
}

/// Contorno: tramo `ini..ini+n` del buffer de elementos ya encadenados.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Contorno {
    pub ini: u32,
    pub n: u32,
    pub cerrado: bool,
    /// Cuántos contornos cerrados lo contienen (0 = exterior). Lo calcula
    /// `anidar`; los de mayor profundidad se cortan primero.
    pub profundidad: u16,
}

/// Encadena los elementos EN EL LUGAR: los reordena (e invierte los que haga
/// falta) para que cada contorno quede contiguo y en orden de recorrido, y
/// anota los contornos en `contornos`. Devuelve cuántos contornos hay (si no
/// entran en `contornos`, los que sobran quedan sin anotar).
pub fn encadenar(elementos: &mut [Elemento], contornos: &mut [Contorno], tol: Q64) -> usize {
    let n = elementos.len();
    let mut k = 0; // [0, k): ya encadenados
    let mut nc = 0;
    while k < n {
        let ini = k;
        k += 1;
        // Un círculo es un contorno por sí solo.
        if !elementos[ini].figura.es_circulo() {
            // Hacia adelante desde el final de la cadena.
            loop {
                let fin = elementos[k - 1].figura.fin();
                if elementos[ini].figura.inicio().cerca(&fin, tol) && k - ini > 1 {
                    break; // cerró
                }
                let Some((j, invertir)) = (k..n).find_map(|j| {
                    let f = &elementos[j].figura;
                    if f.es_circulo() {
                        None
                    } else if f.inicio().cerca(&fin, tol) {
                        Some((j, false))
                    } else if f.fin().cerca(&fin, tol) {
                        Some((j, true))
                    } else {
                        None
                    }
                }) else {
                    break;
                };
                elementos.swap(k, j);
                if invertir {
                    elementos[k].figura = elementos[k].figura.invertida();
                }
                k += 1;
            }
            // Si quedó abierta, hacia atrás desde el principio.
            loop {
                let principio = elementos[ini].figura.inicio();
                if elementos[k - 1].figura.fin().cerca(&principio, tol) && k - ini > 1 {
                    break;
                }
                let Some((j, invertir)) = (k..n).find_map(|j| {
                    let f = &elementos[j].figura;
                    if f.es_circulo() {
                        None
                    } else if f.fin().cerca(&principio, tol) {
                        Some((j, false))
                    } else if f.inicio().cerca(&principio, tol) {
                        Some((j, true))
                    } else {
                        None
                    }
                }) else {
                    break;
                };
                elementos.swap(k, j);
                if invertir {
                    elementos[k].figura = elementos[k].figura.invertida();
                }
                // Llevarlo al principio de la cadena.
                elementos[ini..=k].rotate_right(1);
                k += 1;
            }
        }
        let primero = elementos[ini].figura;
        let cerrado = primero.es_circulo() || (k - ini > 1 && elementos[k - 1].figura.fin().cerca(&primero.inicio(), tol));
        if nc < contornos.len() {
            contornos[nc] = Contorno { ini: ini as u32, n: (k - ini) as u32, cerrado, profundidad: 0 };
        }
        nc += 1;
    }
    nc
}

/// Calcula la profundidad de anidamiento de cada contorno cerrado.
pub fn anidar(elementos: &[Elemento], contornos: &mut [Contorno]) {
    for i in 0..contornos.len() {
        let ci = contornos[i];
        if !ci.cerrado {
            continue;
        }
        let p = elementos[ci.ini as usize].figura.inicio();
        let mut prof = 0u16;
        for (j, cj) in contornos.iter().enumerate() {
            if j != i && cj.cerrado {
                let tramo = &elementos[cj.ini as usize..(cj.ini + cj.n) as usize];
                if contiene(tramo, p) {
                    prof += 1;
                }
            }
        }
        contornos[i].profundidad = prof;
    }
}

/// Área con signo de un contorno cerrado (positiva = antihorario).
pub fn area(figuras: &[Elemento]) -> Q64 {
    figuras.iter().fold(Q64::CERO, |a, e| a + e.figura.area_firmada())
}

/// Invierte el sentido de recorrido de un contorno (en el lugar).
pub fn invertir(figuras: &mut [Elemento]) {
    figuras.reverse();
    for e in figuras.iter_mut() {
        e.figura = e.figura.invertida();
    }
}

/// ¿El punto está dentro del contorno cerrado? (rayo horizontal; los arcos se
/// muestrean cada ~10°).
pub fn contiene(figuras: &[Elemento], p: Punto2) -> bool {
    let mut dentro = false;
    let mut cruza = |a: Punto2, b: Punto2| {
        if (a.y > p.y) != (b.y > p.y) {
            // x del cruce con la horizontal de p
            let x = a.x + (b.x - a.x).mul_div(p.y - a.y, b.y - a.y);
            if p.x < x {
                dentro = !dentro;
            }
        }
    };
    // Una sola poligonal cerrada: cada figura arranca donde terminó la
    // anterior y la última vuelve al primer punto exacto. Con un ulp de
    // diferencia, un rayo justo por la unión (agujeros en fila) contaría mal.
    let Some(primero) = figuras.first().map(|e| e.figura.inicio()) else { return false };
    let mut previo = primero;
    for (k, e) in figuras.iter().enumerate() {
        let ultima = k + 1 == figuras.len();
        match e.figura {
            Figura::Linea { b, .. } => {
                let q = if ultima { primero } else { b };
                cruza(previo, q);
                previo = q;
            }
            Figura::Arco { c, r, ang, barrido } => {
                let pasos = (barrido.abs() / Q64::de_fraccion(1745, 10_000)).redondear().clamp(2, 72);
                for i in 1..=pasos {
                    let q = if ultima && i == pasos { primero } else { c.polar(r, ang + barrido.mul_div(Q64::de_entero(i), Q64::de_entero(pasos))) };
                    cruza(previo, q);
                    previo = q;
                }
            }
        }
    }
    dentro
}

// ── Offset ───────────────────────────────────────────────────────────

/// Por qué no se pudo desplazar un contorno.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorOffset {
    /// Un arco del contorno es más chico que el radio de la herramienta.
    HerramientaNoCabe { entidad: u32 },
}

/// Figura desplazada `d` hacia la izquierda del avance (d < 0: derecha).
fn desplazar_figura(f: &Figura, d: Q64) -> Option<Figura> {
    match *f {
        Figura::Linea { a, b } => {
            let n = (b - a).normalizar().izquierda().escalar(d);
            Some(Figura::Linea { a: a + n, b: b + n })
        }
        Figura::Arco { c, r, ang, barrido } => {
            // En un arco antihorario la izquierda es hacia el centro.
            let r2 = if barrido.es_negativo() { r + d } else { r - d };
            (r2 > Q64::CERO).then_some(Figura::Arco { c, r: r2, ang, barrido })
        }
    }
}

/// Intersección de dos figuras (como rectas/círculos completos) más cercana a `cerca`.
fn interseccion(f1: &Figura, f2: &Figura, cerca: Punto2) -> Option<Punto2> {
    let mejor = |p: Option<Punto2>, q: Option<Punto2>| match (p, q) {
        (Some(p), Some(q)) => Some(if p.distancia(&cerca) <= q.distancia(&cerca) { p } else { q }),
        (p, None) => p,
        (None, q) => q,
    };
    match (*f1, *f2) {
        (Figura::Linea { a: a1, b: b1 }, Figura::Linea { a: a2, b: b2 }) => {
            let (d1, d2) = (b1 - a1, b2 - a2);
            let den = d1.cruz(&d2);
            if den.abs() < Q64::de_fraccion(1, 1_000_000) {
                return None;
            }
            let t = (a2 - a1).cruz(&d2) / den;
            Some(a1 + d1.escalar(t))
        }
        (Figura::Linea { a, b }, Figura::Arco { c, r, .. }) | (Figura::Arco { c, r, .. }, Figura::Linea { a, b }) => {
            // a + t·d con |p − c| = r
            let d = (b - a).normalizar();
            let f = a - c;
            let proy = f.punto(&d);
            let disc = proy * proy - (f.punto(&f) - r * r);
            if disc < Q64::CERO {
                return None;
            }
            let raiz = disc.raiz();
            mejor(Some(a + d.escalar(-proy + raiz)), Some(a + d.escalar(-proy - raiz)))
        }
        (Figura::Arco { c: c1, r: r1, .. }, Figura::Arco { c: c2, r: r2, .. }) => {
            let v = c2 - c1;
            let dist = v.longitud();
            if dist == Q64::CERO || dist > r1 + r2 || dist < (r1 - r2).abs() {
                return None;
            }
            let a = (r1 * r1 - r2 * r2 + dist * dist) / (dist * Q64::de_entero(2));
            let h = (r1 * r1 - a * a).max(Q64::CERO).raiz();
            let u = v.normalizar();
            let m = c1 + u.escalar(a);
            let n = u.izquierda().escalar(h);
            mejor(Some(m + n), Some(m - n))
        }
    }
}

/// Recorta una figura a nuevos extremos (sobre su misma recta/círculo).
fn recortar(f: &Figura, ini: Punto2, fin: Punto2) -> Figura {
    match *f {
        Figura::Linea { .. } => Figura::Linea { a: ini, b: fin },
        Figura::Arco { c, r, barrido, .. } => {
            let a0 = (ini - c).angulo();
            let mut d = (fin - c).angulo() - a0;
            // Mismo sentido que el original y sin dar vueltas de más.
            if barrido.es_negativo() {
                while d > Q64::CERO {
                    d -= Q64::TAU;
                }
                while d < -Q64::TAU {
                    d += Q64::TAU;
                }
                if d == Q64::CERO && barrido.abs() > Q64::PI {
                    d = -Q64::TAU;
                }
            } else {
                while d < Q64::CERO {
                    d += Q64::TAU;
                }
                while d > Q64::TAU {
                    d -= Q64::TAU;
                }
                if d == Q64::CERO && barrido.abs() > Q64::PI {
                    d = Q64::TAU;
                }
            }
            Figura::Arco { c, r, ang: a0, barrido: d }
        }
    }
}

/// Unión entre dos figuras desplazadas consecutivas, en el vértice `v`
/// original: (fin de la primera, inicio de la segunda, arco de esquina).
fn unir(f1: &Figura, f2: &Figura, original1: &Figura, original2: &Figura, d: Q64) -> (Punto2, Punto2, Option<Figura>) {
    let (p1, p2) = (f1.fin(), f2.inicio());
    if p1.cerca(&p2, TOLERANCIA_UNION) {
        return (p1, p1, None);
    }
    let v = original1.fin();
    let giro = original1.tangente_fin().cruz(&original2.tangente_inicio());
    // Esquina "exterior" respecto del lado desplazado: hay un hueco → arco.
    let exterior = if d > Q64::CERO { giro < Q64::CERO } else { giro > Q64::CERO };
    if exterior {
        let a0 = (p1 - v).angulo();
        let mut barrido = (p2 - v).angulo() - a0;
        // El arco va por afuera: sentido del giro del recorrido.
        if giro < Q64::CERO {
            while barrido > Q64::CERO {
                barrido -= Q64::TAU;
            }
        } else {
            while barrido < Q64::CERO {
                barrido += Q64::TAU;
            }
        }
        (p1, p2, Some(Figura::Arco { c: v, r: d.abs(), ang: a0, barrido }))
    } else {
        // Se solapan: recortar en la intersección más cercana al vértice.
        match interseccion(f1, f2, v) {
            Some(x) => (x, x, None),
            None => (p1, p2, Some(Figura::Linea { a: p1, b: p2 })),
        }
    }
}

/// Desplaza un contorno `d` hacia la izquierda del avance (d < 0: derecha) y
/// entrega las figuras resultantes en orden a `salida`. Solo recorta contra la
/// esquina vecina: no sirve como camino de fresa (el generador no lo usa).
pub fn desplazar(contorno: &[Elemento], cerrado: bool, d: Q64, mut salida: impl FnMut(Figura)) -> Result<(), ErrorOffset> {
    let n = contorno.len();
    if n == 0 {
        return Ok(());
    }
    if d == Q64::CERO {
        contorno.iter().for_each(|e| salida(e.figura));
        return Ok(());
    }
    let off = |i: usize| desplazar_figura(&contorno[i].figura, d).ok_or(ErrorOffset::HerramientaNoCabe { entidad: contorno[i].entidad });
    // Círculo completo: un solo arco concéntrico.
    if n == 1 && contorno[0].figura.es_circulo() {
        salida(off(0)?);
        return Ok(());
    }
    // Unión de cada figura con la siguiente (la última con la primera si es cerrado).
    let union = |i: usize| -> Result<Option<(Punto2, Punto2, Option<Figura>)>, ErrorOffset> {
        if i + 1 == n && !cerrado {
            return Ok(None);
        }
        let j = (i + 1) % n;
        Ok(Some(unir(&off(i)?, &off(j)?, &contorno[i].figura, &contorno[j].figura, d)))
    };
    let primera_union = if cerrado { union(n - 1)? } else { None };
    let mut inicio = primera_union.map(|u| u.1);
    for i in 0..n {
        let f = off(i)?;
        let u = union(i)?;
        let desde = inicio.unwrap_or(f.inicio());
        let hasta = u.map_or(f.fin(), |u| u.0);
        salida(recortar(&f, desde, hasta));
        if let Some((_, siguiente, esquina)) = u {
            if let Some(e) = esquina {
                salida(e);
            }
            inicio = Some(siguiente);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn p(x: i64, y: i64) -> Punto2 {
        Punto2::de_enteros(x, y)
    }
    fn linea(a: Punto2, b: Punto2) -> Elemento {
        Elemento { figura: Figura::Linea { a, b }, capa: Nombre::VACIO, entidad: 0 }
    }
    fn cerca(a: Q64, b: Q64) -> bool {
        (a - b).abs() <= Q64::de_fraccion(1, 100_000)
    }
    fn cerca_p(a: Punto2, b: Punto2) -> bool {
        cerca(a.x, b.x) && cerca(a.y, b.y)
    }

    #[test]
    fn circulos_en_fila_no_se_contienen() {
        let mut e: Vec<Elemento> = (0..8)
            .map(|i| Elemento { figura: Figura::Arco { c: p(14 + i * 10, 14), r: n(2), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::VACIO, entidad: i as u32 })
            .collect();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 8];
        assert_eq!(encadenar(&mut e, &mut c, TOLERANCIA_UNION), 8);
        anidar(&e, &mut c);
        assert!(c.iter().all(|c| c.profundidad == 0), "{c:?}");
    }

    /// Rectángulo 100×50 desordenado y con un lado invertido.
    fn rectangulo() -> Vec<Elemento> {
        std::vec![linea(p(100, 50), p(0, 50)), linea(p(0, 0), p(100, 0)), linea(p(0, 0), p(0, 50)), linea(p(100, 0), p(100, 50))]
    }

    #[test]
    fn encadena_y_orienta() {
        let mut e = rectangulo();
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
        assert_eq!(encadenar(&mut e, &mut c, TOLERANCIA_UNION), 1);
        assert_eq!(c[0], Contorno { ini: 0, n: 4, cerrado: true, profundidad: 0 });
        for i in 0..4 {
            assert!(e[i].figura.fin().cerca(&e[(i + 1) % 4].figura.inicio(), TOLERANCIA_UNION), "continuo en {i}");
        }
        let a = area(&e);
        assert!(cerca(a.abs(), n(5000)), "{a:?}");
        let antes = a;
        invertir(&mut e);
        assert_eq!(area(&e), -antes);
        assert!(contiene(&e, p(50, 25)));
        assert!(!contiene(&e, p(150, 25)));
    }

    #[test]
    fn encadena_abierto_empezado_por_el_medio_y_circulos() {
        // Polilínea abierta (0,0)-(10,0)-(10,10)-(20,10) con la del medio primero.
        let circ = Elemento { figura: Figura::Arco { c: p(50, 50), r: n(5), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::VACIO, entidad: 9 };
        let mut e = std::vec![linea(p(10, 0), p(10, 10)), circ, linea(p(20, 10), p(10, 10)), linea(p(0, 0), p(10, 0))];
        let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
        assert_eq!(encadenar(&mut e, &mut c, TOLERANCIA_UNION), 2);
        assert_eq!(c[0], Contorno { ini: 0, n: 3, cerrado: false, profundidad: 0 });
        assert!(cerca_p(e[0].figura.inicio(), p(0, 0)) && cerca_p(e[2].figura.fin(), p(20, 10)));
        assert_eq!(c[1], Contorno { ini: 3, n: 1, cerrado: true, profundidad: 0 });
        assert!(cerca(area(&e[3..4]), Q64::PI * n(25)));
    }

    #[test]
    fn offset_exterior_de_rectangulo() {
        // Antihorario: la derecha es afuera → d = −3 agranda 3 mm con esquinas redondeadas.
        let mut e = std::vec![linea(p(0, 0), p(100, 0)), linea(p(100, 0), p(100, 50)), linea(p(100, 50), p(0, 50)), linea(p(0, 50), p(0, 0))];
        let mut out = Vec::new();
        desplazar(&e, true, n(-3), |f| out.push(f)).unwrap();
        assert_eq!(out.len(), 8, "4 lados + 4 arcos de esquina");
        assert!(cerca_p(out[0].inicio(), p(0, -3)) && cerca_p(out[0].fin(), p(100, -3)));
        let Figura::Arco { c, r, barrido, .. } = out[1] else { panic!("{:?}", out[1]) };
        assert!(cerca_p(c, p(100, 0)) && r == n(3) && cerca(barrido, Q64::PI_2));
        for i in 0..8 {
            assert!(out[i].fin().cerca(&out[(i + 1) % 8].inicio(), Q64::de_fraccion(1, 10_000)), "continuo en {i}");
        }
        // Interior (izquierda): esquinas recortadas, sin arcos.
        out.clear();
        desplazar(&e, true, n(3), |f| out.push(f)).unwrap();
        assert_eq!(out.len(), 4);
        assert!(cerca_p(out[0].inicio(), p(3, 3)) && cerca_p(out[0].fin(), p(97, 3)));
        // Herramienta más grande que un arco del contorno.
        e = std::vec![Elemento { figura: Figura::Arco { c: p(0, 0), r: n(2), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::VACIO, entidad: 4 }];
        assert_eq!(desplazar(&e, true, n(3), |_| {}), Err(ErrorOffset::HerramientaNoCabe { entidad: 4 }));
    }

    #[test]
    fn offset_con_arcos_tangentes_e_intersecciones() {
        // Ranura: recta, semicírculo, recta, semicírculo (antihorario).
        let r = n(10);
        let e = std::vec![
            linea(p(0, 0), p(50, 0)),
            Elemento { figura: Figura::Arco { c: p(50, 10), r, ang: -Q64::PI_2, barrido: Q64::PI }, capa: Nombre::VACIO, entidad: 0 },
            linea(p(50, 20), p(0, 20)),
            Elemento { figura: Figura::Arco { c: p(0, 10), r, ang: Q64::PI_2, barrido: Q64::PI }, capa: Nombre::VACIO, entidad: 0 },
        ];
        let mut out = Vec::new();
        desplazar(&e, true, n(-2), |f| out.push(f)).unwrap();
        assert_eq!(out.len(), 4, "tangentes: sin esquinas");
        let Figura::Arco { r: r2, .. } = out[1] else { panic!() };
        assert_eq!(r2, n(12));
        // Intersección recta-círculo y círculo-círculo.
        let l = Figura::Linea { a: p(-20, 0), b: p(20, 0) };
        let c1 = Figura::Arco { c: p(0, 0), r: n(5), ang: Q64::CERO, barrido: Q64::TAU };
        let c2 = Figura::Arco { c: p(8, 0), r: n(5), ang: Q64::CERO, barrido: Q64::TAU };
        assert!(cerca_p(interseccion(&l, &c1, p(10, 0)).unwrap(), p(5, 0)));
        let x = interseccion(&c1, &c2, p(4, 10)).unwrap();
        assert!(cerca_p(x, p(4, 3)), "{x:?}");
    }
}
