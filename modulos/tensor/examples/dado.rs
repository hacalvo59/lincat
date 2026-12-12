//! Experimento (2026-12-05): **el dado.** Un dado es un solo objeto con 6 caras; la pieza (un
//! bloque, como casi todas las piezas de un mueble) también. Un maquinado se escribe una vez,
//! en coordenadas de su cara (u, v en la cara; w hacia afuera, negativo adentro del material),
//! y el dado lo lleva a cualquier cara con una de sus **24 orientaciones**: giros de 90° que son
//! intercambiar ejes y cambiar signos, operaciones exactas, sin seno ni coseno.
//!
//! 1. Las 24 orientaciones, generadas con dos giros básicos; que son 24 y forman un grupo
//!    cerrado (componer o deshacer nunca sale de ellas). Una orientación cabe en 5 bits.
//! 2. Un maquinado (Forma + Perfil + contador): un rectángulo de 40 × 30 con esquinas de radio
//!    5, en 2 pasadas de 3 mm.
//! 3. Llevado a las 6 caras de un bloque de 120 × 80 × 60: todo cae dentro del bloque y sobre
//!    su cara, y la ida y vuelta da el mismo punto bit a bit.
//!
//!   cargo run --release -p tensor --example dado

use motor::q64::{Punto2, Q64};
use tensor::canales::{perfil_contorno, Forma, Maquinado, Perfil, Tramo};

/// Una orientación del dado: el eje local i va al eje `eje[i]` con signo `signo[i]`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
struct Orientacion {
    eje: [u8; 3],
    signo: [i8; 3],
}

impl Orientacion {
    const IDENTIDAD: Orientacion = Orientacion { eje: [0, 1, 2], signo: [1, 1, 1] };

    /// Aplica la orientación: solo mover componentes y cambiar signos (exacto).
    fn aplicar(&self, p: [i128; 3]) -> [i128; 3] {
        let mut q = [0i128; 3];
        for i in 0..3 {
            q[self.eje[i] as usize] = if self.signo[i] > 0 { p[i] } else { -p[i] };
        }
        q
    }

    /// Primero `self`, después `otra`.
    fn y_despues(&self, otra: &Orientacion) -> Orientacion {
        let mut r = Orientacion::IDENTIDAD;
        for i in 0..3 {
            let a = self.eje[i] as usize;
            r.eje[i] = otra.eje[a];
            r.signo[i] = self.signo[i] * otra.signo[a];
        }
        r
    }

    fn inversa(&self) -> Orientacion {
        let mut r = Orientacion::IDENTIDAD;
        for i in 0..3 {
            r.eje[self.eje[i] as usize] = i as u8;
            r.signo[self.eje[i] as usize] = self.signo[i];
        }
        r
    }

    /// El determinante (+1: un giro de verdad; −1 sería un espejo).
    fn det(&self) -> i32 {
        let mut m = [[0i32; 3]; 3];
        for i in 0..3 {
            m[self.eje[i] as usize][i] = self.signo[i] as i32;
        }
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }
}

fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}

fn main() {
    // ── 1. Las 24 orientaciones ──────────────────────────────────────────────
    // Dos giros básicos de 90°: alrededor de X (y → z, z → −y) y alrededor de Z (x → y, y → −x).
    let gx = Orientacion { eje: [0, 2, 1], signo: [1, 1, -1] };
    let gz = Orientacion { eje: [1, 0, 2], signo: [1, -1, 1] };
    let mut grupo = vec![Orientacion::IDENTIDAD];
    let mut i = 0;
    while i < grupo.len() {
        for g in [gx, gz] {
            let n = grupo[i].y_despues(&g);
            if !grupo.contains(&n) {
                grupo.push(n);
            }
        }
        i += 1;
    }
    let cerrado = grupo.iter().all(|a| grupo.iter().all(|b| grupo.contains(&a.y_despues(b))) && grupo.contains(&a.inversa()) && a.y_despues(&a.inversa()) == Orientacion::IDENTIDAD);
    println!("El dado\n");
    println!("  Orientaciones generadas con dos giros de 90°: {} (todas giros de verdad: {}); grupo cerrado: {cerrado}", grupo.len(), grupo.iter().all(|o| o.det() == 1));
    println!("  Una orientación cabe en 5 bits (índice 0 a {})", grupo.len() - 1);

    // ── 2. El maquinado, escrito una vez en coordenadas de cara ─────────────────
    let q = |x: i64, y: i64| Punto2::de_enteros(x, y);
    let arco = ((5.0 * std::f64::consts::FRAC_PI_2) * 1000.0f64).round() as i64;
    let r5 = Q64::de_entero(5);
    let mut tramos = Vec::new();
    let mut t0 = 0;
    for (es_arco, a, b, c, ang) in [
        (false, q(-15, -15), q(15, -15), q(0, 0), Q64::CERO),
        (true, q(15, -15), q(20, -10), q(15, -10), -Q64::PI_2),
        (false, q(20, -10), q(20, 10), q(0, 0), Q64::CERO),
        (true, q(20, 10), q(15, 15), q(15, 10), Q64::CERO),
        (false, q(15, 15), q(-15, 15), q(0, 0), Q64::CERO),
        (true, q(-15, 15), q(-20, 10), q(-15, 10), Q64::PI_2),
        (false, q(-20, 10), q(-20, -10), q(0, 0), Q64::CERO),
        (true, q(-20, -10), q(-15, -15), q(-15, -10), Q64::PI),
    ] {
        let n = if es_arco { arco } else { ((b.x.0 - a.x.0).abs().max((b.y.0 - a.y.0).abs()) as f64 / 18_446_744_073_709_551_616.0 * 1000.0) as i64 };
        tramos.push(if es_arco { Tramo::Arco { c, r: r5, ang, barrido: Q64::PI_2, t0, n } } else { Tramo::Recta { a, b, t0, n } });
        t0 += n;
    }
    let largo = t0;
    let niveles = [(Q64::CERO, Q64::de_entero(-3)), (Q64::de_entero(-3), Q64::de_entero(-6))];
    let mut qs = [(0i64, Q64::CERO); 64];
    let (nq, total) = perfil_contorno(&niveles, Q64::de_fraccion(524, 10_000), largo, None, &mut qs).unwrap();
    let m = Maquinado { forma: Forma { tramos: &tramos, largo, cerrada: true }, perfil: Perfil { quiebres: &qs[..nq] }, total };
    println!("\n  El maquinado (una vez, en coordenadas de cara): 8 tramos, {nq} quiebres de perfil, contador de 0 a {total}");

    // ── 3. Las 6 caras del bloque de 120 × 80 × 60 ─────────────────────────────
    let e = |v: i64| Q64::de_entero(v).0;
    let (ax, ay, az) = (e(120), e(80), e(60));
    // (nombre, u → eje y signo, v → eje y signo, w (afuera) → eje y signo, centro de la cara)
    let caras: [(&str, Orientacion, [i128; 3]); 6] = [
        ("arriba  (+Z)", Orientacion { eje: [0, 1, 2], signo: [1, 1, 1] }, [ax / 2, ay / 2, az]),
        ("abajo   (−Z)", Orientacion { eje: [0, 1, 2], signo: [1, -1, -1] }, [ax / 2, ay / 2, 0]),
        ("derecha (+X)", Orientacion { eje: [1, 2, 0], signo: [1, 1, 1] }, [ax, ay / 2, az / 2]),
        ("izq.    (−X)", Orientacion { eje: [1, 2, 0], signo: [-1, 1, -1] }, [0, ay / 2, az / 2]),
        ("fondo   (+Y)", Orientacion { eje: [0, 2, 1], signo: [-1, 1, 1] }, [ax / 2, ay, az / 2]),
        ("frente  (−Y)", Orientacion { eje: [0, 2, 1], signo: [1, 1, -1] }, [ax / 2, 0, az / 2]),
    ];
    let mut todo_bien = true;
    for (nombre, o, c) in caras {
        let idx = grupo.iter().position(|g| *g == o);
        let (mut dentro, mut ida_vuelta, mut puntos) = (true, true, 0u64);
        let (mut zmin, mut zmax) = (i128::MAX, i128::MIN);
        for t in (0..=total).step_by(97) {
            let p = m.punto(t, &[]);
            let local = [p.x.0, p.y.0, p.z.0];
            let d = o.aplicar(local);
            let bloque = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            dentro &= (0..=ax).contains(&bloque[0]) && (0..=ay).contains(&bloque[1]) && (0..=az).contains(&bloque[2]);
            let vuelta = o.inversa().aplicar([bloque[0] - c[0], bloque[1] - c[1], bloque[2] - c[2]]);
            ida_vuelta &= vuelta == local;
            // La profundidad, medida en el bloque a lo largo de la normal de la cara.
            let normal = o.eje[2] as usize;
            let prof = (bloque[normal] - c[normal]) * o.signo[2] as i128;
            zmin = zmin.min(prof);
            zmax = zmax.max(prof);
            puntos += 1;
        }
        todo_bien &= dentro && ida_vuelta && idx.is_some();
        println!(
            "    {nombre}: orientación {:>2} de 24 · {puntos} puntos dentro del bloque: {dentro} · profundidad de {} a {} mm · ida y vuelta igual bit a bit: {ida_vuelta}",
            idx.map_or("—".to_string(), |i| i.to_string()),
            mm(zmin),
            mm(zmax)
        );
    }
    println!("\n  Un maquinado + 6 orientaciones (5 bits cada una) = las 6 caras de la pieza. Todo exacto: {todo_bien}");
}
