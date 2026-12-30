//! **La figura del sketch como contorno:** tramos rectos y arcos, en puntos de la cara (Q64: la cota
//! exacta, aunque no caiga justo en un punto). Un solo camino para todas las figuras: el círculo es un
//! contorno de un arco y el rectángulo uno de cuatro rectas. Lo usa el tensor para dibujar la figura
//! en bits (para decidir) y el escritor para recorrerla (la forma exacta, a la máquina).
//!
//! **Dibujar:** fila por fila, dónde corta la fila a cada tramo, y se llena entre los cortes. Para no
//! contar dos veces una punta, cada arco se parte en mitades que solo suben o solo bajan, y una fila
//! corta a un tramo si cae en su altura de abajo, sin la de arriba; el borde mismo (la fila de arriba,
//! los tramos acostados, los cortes que caen justo en un punto) se enciende aparte. Así un punto
//! justo sobre la figura queda adentro, igual que en el disco de la herramienta.

use crate::Hoja;
use motor::q64::Q64;

/// Un punto de la cara, en puntos (Q64).
pub type P = (Q64, Q64);

/// Un tramo de contorno.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tramo {
    Recta { a: P, b: P },
    /// De `a` a `b` alrededor de `c`, de radio `r`; `antihorario` dice el sentido. Si `a == b`, la
    /// vuelta entera.
    Arco { c: P, r: Q64, a: P, b: P, antihorario: bool },
}

/// Cuántos tramos puede tener un contorno.
pub const MAX_TRAMOS: usize = 64;
/// Cada arco da a lo sumo tres pedazos que solo suben o solo bajan.
const MAX_PIEZAS: usize = 3 * MAX_TRAMOS;

/// Un pedazo que solo sube o solo baja: una recta o medio círculo (el lado derecho o el izquierdo).
#[derive(Clone, Copy)]
enum Pieza {
    Recta { a: P, b: P },
    Media { c: P, r: Q64, derecha: bool, y0: Q64, y1: Q64 },
}

impl Pieza {
    /// La altura de abajo y la de arriba.
    fn alturas(&self) -> (Q64, Q64) {
        match *self {
            Pieza::Recta { a, b } => (a.1.min(b.1), a.1.max(b.1)),
            Pieza::Media { y0, y1, .. } => (y0.min(y1), y0.max(y1)),
        }
    }

    /// Dónde la corta la fila `y` (dentro de sus alturas; no para una recta acostada).
    fn corte(&self, y: Q64) -> Q64 {
        match *self {
            Pieza::Recta { a, b } => a.0 + (y - a.1).mul(b.0 - a.0) / (b.1 - a.1),
            Pieza::Media { c, r, derecha, .. } => {
                let dy = y - c.1;
                let dx = (r.mul(r) - dy.mul(dy)).max(Q64::CERO).raiz();
                if derecha { c.0 + dx } else { c.0 - dx }
            }
        }
    }
}

/// El ángulo de `p` alrededor de `c`, de 0 a una vuelta.
fn angulo(c: P, p: P) -> Q64 {
    let a = Q64::atan2(p.1 - c.1, p.0 - c.0);
    if a < Q64::CERO { a + Q64::TAU } else { a }
}

/// Cuánto hay que girar en sentido antihorario para ir de `a` a `b` (de 0 a una vuelta).
fn giro(a: Q64, b: Q64) -> Q64 {
    let d = b - a;
    if d < Q64::CERO { d + Q64::TAU } else { d }
}

/// Parte los tramos en pedazos que solo suben o solo bajan. Devuelve cuántos.
fn piezas(tramos: &[Tramo], salida: &mut [Pieza; MAX_PIEZAS]) -> usize {
    let mut n = 0;
    let mut poner = |p: Pieza, n: &mut usize| {
        salida[*n] = p;
        *n += 1;
    };
    for &t in tramos.iter().take(MAX_TRAMOS) {
        match t {
            Tramo::Recta { a, b } => poner(Pieza::Recta { a, b }, &mut n),
            Tramo::Arco { c, r, a, b, antihorario } => {
                // Siempre en sentido antihorario (para dibujar el sentido no importa).
                let (a, b) = if antihorario { (a, b) } else { (b, a) };
                let ta = angulo(c, a);
                let todo = giro(ta, angulo(c, b));
                let todo = if todo == Q64::CERO { Q64::TAU } else { todo };
                // Los cortes: la punta de arriba (¼ de vuelta) y la de abajo (¾), si caen en el arco.
                let arriba = (c.0, c.1 + r);
                let abajo = (c.0, c.1 - r);
                let mut cortes = [(Q64::CERO, a), (Q64::TAU, b), (Q64::TAU, b), (Q64::TAU, b)];
                let mut k = 1;
                for (t, p) in [(Q64::PI_2, arriba), (Q64::PI + Q64::PI_2, abajo)] {
                    let g = giro(ta, t);
                    if g > Q64::CERO && g < todo {
                        cortes[k] = (g, p);
                        k += 1;
                    }
                }
                cortes[k] = (todo, b);
                cortes[..=k].sort_unstable_by_key(|e| e.0);
                for i in 0..k {
                    let ((g0, p0), (g1, p1)) = (cortes[i], cortes[i + 1]);
                    // De qué lado está: el del medio del pedazo.
                    let (_, cos) = (ta + (g0 + g1).div_entero(2)).sin_cos();
                    poner(Pieza::Media { c, r, derecha: cos > Q64::CERO, y0: p0.1, y1: p1.1 }, &mut n);
                }
            }
        }
    }
    n
}

/// ¿Es un número entero de puntos?
fn entero(v: Q64) -> bool {
    v.0 & ((1i128 << 64) - 1) == 0
}

/// El primer punto entero que no queda debajo de `v`.
fn techo(v: Q64) -> i64 {
    -(Q64::CERO - v).piso()
}

/// Dibuja el contorno cerrado en la hoja (sumando): lo de adentro y el borde.
pub fn dibujar_contorno(h: &mut Hoja, tramos: &[Tramo]) {
    let mut pz = [Pieza::Recta { a: (Q64::CERO, Q64::CERO), b: (Q64::CERO, Q64::CERO) }; MAX_PIEZAS];
    let n = piezas(tramos, &mut pz);
    let pz = &pz[..n];
    let (mut lo, mut hi) = (Q64::MAX, Q64::MIN);
    for p in pz {
        let (a, b) = p.alturas();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    if n == 0 {
        return;
    }
    let (ancho, alto) = (h.ancho as i64, h.alto as i64);
    let poner = |h: &mut Hoja, x0: i64, x1: i64, y: i64| {
        let (x0, x1) = (x0.max(0), x1.min(ancho - 1));
        if x0 <= x1 {
            h.poner(x0 as usize, y as usize, x1 as usize, y as usize);
        }
    };
    let mut xs = [Q64::CERO; MAX_PIEZAS];
    for y in techo(lo).max(0)..=hi.piso().min(alto - 1) {
        let fy = Q64::de_entero(y);
        // Lo de adentro: los cortes de la fila, de a pares.
        let mut k = 0;
        for p in pz {
            let (a, b) = p.alturas();
            if a < b && a <= fy && fy < b {
                xs[k] = p.corte(fy);
                k += 1;
            }
        }
        xs[..k].sort_unstable();
        for par in xs[..k].chunks_exact(2) {
            poner(h, techo(par[0]), par[1].piso(), y);
        }
        // El borde: los tramos acostados en la fila y los cortes que caen justo en un punto.
        for p in pz {
            let (a, b) = p.alturas();
            if fy < a || fy > b {
                continue;
            }
            match *p {
                Pieza::Recta { a: pa, b: pb } if pa.1 == pb.1 => poner(h, techo(pa.0.min(pb.0)), pa.0.max(pb.0).piso(), y),
                _ => {
                    let x = p.corte(fy);
                    if entero(x) {
                        poner(h, x.piso(), x.piso(), y);
                    }
                }
            }
        }
    }
}

/// El círculo como contorno: la vuelta entera, desde la punta de la derecha.
pub fn circulo(cx: Q64, cy: Q64, r: Q64) -> [Tramo; 1] {
    let a = (cx + r, cy);
    [Tramo::Arco { c: (cx, cy), r, a, b: a, antihorario: true }]
}

/// El rectángulo como contorno: cuatro rectas en sentido antihorario, desde la esquina de abajo a
/// la izquierda.
pub fn rectangulo(x0: Q64, y0: Q64, x1: Q64, y1: Q64) -> [Tramo; 4] {
    [
        Tramo::Recta { a: (x0, y0), b: (x1, y0) },
        Tramo::Recta { a: (x1, y0), b: (x1, y1) },
        Tramo::Recta { a: (x1, y1), b: (x0, y1) },
        Tramo::Recta { a: (x0, y1), b: (x0, y0) },
    ]
}

/// El recorrido de una vuelta, en el orden de la máquina.
pub struct Recorrido {
    /// Cuántos tramos quedaron en la ruta.
    pub n: usize,
    /// Dónde empieza (y termina) y hacia dónde sale.
    pub arranque: P,
    pub direccion: P,
}

/// Arma en `ruta` la vuelta de un contorno en el sentido que se pide (antihorario o no): empieza en
/// el medio de la recta más larga (si no hay rectas, en la punta del primer arco) y vuelve ahí. Lo
/// usan el escritor (la vuelta a la máquina) y el tensor (dónde caen los puentes y en qué orden).
pub fn recorrido(tramos: &[Tramo], pide_antihorario: bool, ruta: &mut [Tramo; MAX_TRAMOS + 1]) -> Option<Recorrido> {
    let n = tramos.len().min(MAX_TRAMOS);
    if n == 0 {
        return None;
    }
    // En el sentido que se pide.
    let al_reves = antihorario(&tramos[..n]) != pide_antihorario;
    let mut seq = [NADA; MAX_TRAMOS];
    for (k, t) in tramos[..n].iter().enumerate() {
        seq[k] = if al_reves { invertir(tramos[n - 1 - k]) } else { *t };
    }
    // Desde dónde: el medio de la recta más larga.
    let larga = (0..n).filter(|&k| matches!(seq[k], Tramo::Recta { .. })).max_by_key(|&k| {
        let Tramo::Recta { a, b } = seq[k] else { return Q64::CERO };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        dx.mul(dx) + dy.mul(dy)
    });
    // La primera la más larga si empatan (max_by_key da la última).
    let larga = larga.and_then(|m| {
        let largo = |k: usize| match seq[k] {
            Tramo::Recta { a, b } => (b.0 - a.0).mul(b.0 - a.0) + (b.1 - a.1).mul(b.1 - a.1),
            _ => Q64::CERO,
        };
        (0..n).find(|&k| matches!(seq[k], Tramo::Recta { .. }) && largo(k) == largo(m))
    });
    let mut m = 0;
    let (arranque, direccion) = match larga {
        Some(k) => {
            let Tramo::Recta { a, b } = seq[k] else { return None };
            let medio = ((a.0 + b.0).div_entero(2), (a.1 + b.1).div_entero(2));
            ruta[m] = Tramo::Recta { a: medio, b };
            m += 1;
            for j in (k + 1..n).chain(0..k) {
                ruta[m] = seq[j];
                m += 1;
            }
            ruta[m] = Tramo::Recta { a, b: medio };
            m += 1;
            (medio, (b.0 - a.0, b.1 - a.1))
        }
        None => {
            ruta[..n].copy_from_slice(&seq[..n]);
            m = n;
            let Tramo::Arco { c, a, antihorario, .. } = seq[0] else { return None };
            let u = (a.0 - c.0, a.1 - c.1);
            (a, if antihorario { (Q64::CERO - u.1, u.0) } else { (u.1, Q64::CERO - u.0) })
        }
    };
    Some(Recorrido { n: m, arranque, direccion })
}

pub(crate) const NADA: Tramo = Tramo::Recta { a: (Q64::CERO, Q64::CERO), b: (Q64::CERO, Q64::CERO) };

/// El mismo tramo recorrido al revés.
pub(crate) fn invertir(t: Tramo) -> Tramo {
    match t {
        Tramo::Recta { a, b } => Tramo::Recta { a: b, b: a },
        Tramo::Arco { c, r, a, b, antihorario } => Tramo::Arco { c, r, a: b, b: a, antihorario: !antihorario },
    }
}

pub(crate) fn dist2(a: P, b: P) -> Q64 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx.mul(dx) + dy.mul(dy)
}

/// Cuánto gira un arco de su punta `a` a `p`, en su sentido (de 0 a una vuelta).
pub(crate) fn avance_en(c: P, a: P, p: P, antihorario: bool) -> Q64 {
    let (ta, tp) = (angulo(c, a), angulo(c, p));
    let d = if antihorario { tp - ta } else { ta - tp };
    if d < Q64::CERO { d + Q64::TAU } else { d }
}

/// Lo que gira el arco entero (una vuelta si empieza y termina en el mismo punto).
pub(crate) fn giro_total(c: P, a: P, b: P, antihorario: bool) -> Q64 {
    let g = avance_en(c, a, b, antihorario);
    if g == Q64::CERO { Q64::TAU } else { g }
}

/// El punto del tramo más cercano a `p`.
pub(crate) fn cercano(t: Tramo, p: P) -> P {
    match t {
        Tramo::Recta { a, b } => {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx.mul(dx) + dy.mul(dy);
            if l2 == Q64::CERO {
                return a;
            }
            let k = ((p.0 - a.0).mul(dx) + (p.1 - a.1).mul(dy)) / l2;
            let k = k.max(Q64::CERO).min(Q64::UNO);
            (a.0 + dx.mul(k), a.1 + dy.mul(k))
        }
        Tramo::Arco { c, r, a, b, antihorario } => {
            let (vx, vy) = (p.0 - c.0, p.1 - c.1);
            let l = (vx.mul(vx) + vy.mul(vy)).raiz();
            if l == Q64::CERO {
                return a;
            }
            let q = (c.0 + vx.mul(r) / l, c.1 + vy.mul(r) / l);
            if avance_en(c, a, q, antihorario) <= giro_total(c, a, b, antihorario) {
                q
            } else if dist2(a, p) <= dist2(b, p) {
                a
            } else {
                b
            }
        }
    }
}

/// Parte el tramo en `c`: el pedazo desde `desde` hasta `c`, y el que sigue de `c` al final.
pub(crate) fn partir(t: Tramo, desde: P, c: P) -> (Tramo, Tramo) {
    match t {
        Tramo::Recta { b, .. } => (Tramo::Recta { a: desde, b: c }, Tramo::Recta { a: c, b }),
        Tramo::Arco { c: m, r, b, antihorario, .. } => {
            (Tramo::Arco { c: m, r, a: desde, b: c, antihorario }, Tramo::Arco { c: m, r, a: c, b, antihorario })
        }
    }
}

/// ¿El contorno va en sentido antihorario? El área con signo de sus puntas y, en cada arco, tres
/// puntos de adentro (así cuenta la panza del arco; un círculo solo también tiene área).
pub(crate) fn antihorario(tramos: &[Tramo]) -> bool {
    let mut area = Q64::CERO;
    let mut primero: Option<P> = None;
    let mut antes: Option<P> = None;
    let mut sumar = |p: P, antes: &mut Option<P>| {
        if let Some(a) = *antes {
            area = area + (a.0.mul(p.1) - p.0.mul(a.1));
        }
        *antes = Some(p);
    };
    for &t in tramos {
        match t {
            Tramo::Recta { a, .. } => {
                primero.get_or_insert(a);
                sumar(a, &mut antes);
            }
            Tramo::Arco { c, r, a, b, antihorario } => {
                primero.get_or_insert(a);
                sumar(a, &mut antes);
                let (ta, g) = (angulo(c, a), giro_total(c, a, b, antihorario));
                for k in 1..4 {
                    let paso = g.mul(Q64::de_fraccion(k, 4));
                    let t = if antihorario { ta + paso } else { ta - paso };
                    let (s, co) = t.sin_cos();
                    sumar((c.0 + r.mul(co), c.1 + r.mul(s)), &mut antes);
                }
            }
        }
    }
    if let Some(p) = primero {
        sumar(p, &mut antes);
    }
    area > Q64::CERO
}

/// Lo que mide un tramo (puntos).
pub(crate) fn largo(t: Tramo) -> Q64 {
    match t {
        Tramo::Recta { a, b } => dist2(a, b).raiz(),
        Tramo::Arco { c, r, a, b, antihorario } => r.mul(giro_total(c, a, b, antihorario)),
    }
}

/// El punto del tramo a `s` de su comienzo (puntos, sin pasar del largo) y hacia dónde va ahí.
pub(crate) fn punto_en(t: Tramo, s: Q64) -> (P, P) {
    match t {
        Tramo::Recta { a, b } => {
            let l = largo(t);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let k = if l == Q64::CERO { Q64::CERO } else { (s / l).min(Q64::UNO) };
            ((a.0 + dx.mul(k), a.1 + dy.mul(k)), (dx, dy))
        }
        Tramo::Arco { c, r, a, antihorario, .. } => {
            let g = if r == Q64::CERO { Q64::CERO } else { s / r };
            let t = if antihorario { angulo(c, a) + g } else { angulo(c, a) - g };
            let (sen, cos) = t.sin_cos();
            let u = (r.mul(cos), r.mul(sen));
            ((c.0 + u.0, c.1 + u.1), if antihorario { (Q64::CERO - u.1, u.0) } else { (u.1, Q64::CERO - u.0) })
        }
    }
}

/// Dónde cae `p` en la ruta: el tramo más cercano y cuánto se anduvo en él hasta el punto más
/// cercano (para ordenar puntos en el sentido de la vuelta).
pub(crate) fn posicion(ruta: &[Tramo], p: P) -> (usize, Q64) {
    let mut mejor = (Q64::MAX, 0, Q64::CERO);
    for (j, &t) in ruta.iter().enumerate() {
        let q = cercano(t, p);
        let d = dist2(q, p);
        if d < mejor.0 {
            let s = match t {
                Tramo::Recta { a, .. } => dist2(a, q).raiz(),
                Tramo::Arco { c, r, a, antihorario, .. } => r.mul(avance_en(c, a, q, antihorario)),
            };
            mejor = (d, j, s);
        }
    }
    (mejor.1, mejor.2)
}
