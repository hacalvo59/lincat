//! Ejemplo del código W: **la construcción** de una rosca cónica. Es la
//! combinación de tres capas (Rota + Eleva + Ángulo) en un solo tensor. El ejemplo muestra:
//!
//! 1. el tensor escrito como código W (qué capas, qué órdenes, qué datos, qué modos);
//! 2. que esa representación da la rosca exacta en cualquier punto;
//! 3. cuánto ocuparía la misma rosca escrita como rectas sueltas (lo que haría falta sin el
//!    código W), para una tolerancia dada.
//!
//! No hay ciclos ni velocidad de máquina: eso es la ejecución en el bus (el control), otra
//! etapa. Las medidas son en f64 (es un instrumento, como las pruebas).
//!
//!   cargo run --release -p tensor --example codigo_w_rosca [bits] [tolerancia_um]

use funcion_mat::tornillo::angulo;
use motor::q64::{Punto2, Q64};
use tabla::{de, flag, pos};
use tensor::recetas::rosca_conica;
use tensor::{casilla, Tensor};

fn mm(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

/// El tensor escrito como código W: una línea por capa encendida, con su orden y sus datos.
fn escribir_w(t: &Tensor) {
    let nombre = |p: u8| de(t.id(p)).map_or("?", |d| d.nombre);
    println!("  Maquinado (un tensor, {} bytes):", core::mem::size_of::<Tensor>());
    let mut modos = Vec::new();
    for (f, n) in [(flag::HORARIO, "horario"), (flag::INCREMENTAL, "incremental"), (flag::AFUERA, "afuera"), (flag::RAPIDO, "rápido")] {
        if t.flag(f) {
            modos.push(n);
        }
    }
    println!("    0 Control      modos [{}]  avance {} mm/min", if modos.is_empty() { "antihorario, absoluto".to_string() } else { modos.join(", ") }, mm(t.avance()));
    for p in [pos::ROTA, pos::ELEVA, pos::PASO, pos::ANGULO, pos::PROFUNDIDAD, pos::TRAYECTORIA] {
        if !t.encendida(p) {
            continue;
        }
        let m = t.matriz(p);
        let datos = match p {
            x if x == pos::ROTA => format!("pivote ({}, {})  vuelta de 2^{} puntos (tabla {})  inicio {}", mm(m[casilla::PIVOTE_X]), mm(m[casilla::PIVOTE_Y]), m[casilla::BITS].0, t.tabla(p), m[casilla::INICIO].0),
            x if x == pos::ELEVA => format!("Z de partida {}  sube {} cada {} ticks", mm(m[casilla::Z0]), mm(m[casilla::CANTIDAD]), m[casilla::TICKS].0),
            x if x == pos::ANGULO => format!("el radio cae por vuelta lo que dice la tabla {}  (2^{} puntos)", t.tabla(p), m[casilla::BITS].0),
            _ => String::new(),
        };
        let capa = ["Control", "Rota", "Eleva", "Paso", "Ángulo", "Profundidad", "Trayectoria"][p as usize];
        println!("    {p} {capa:<12} {:#04x} {:<10} {datos}", t.id(p), nombre(p));
    }
}

fn main() {
    let arg = |i: usize, d: f64| std::env::args().nth(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let bits = arg(1, 16.0) as u8;
    let tol = arg(2, 1.0) / 1000.0;

    // La pieza: rosca cónica de radio 10 al empezar, paso 1,5, conicidad NPT (el radio cae
    // 1/32 del paso por vuelta), 10 vueltas, antihoraria.
    let (r0, paso, vueltas) = (Q64::de_entero(10), Q64::de_fraccion(3, 2), 10u64);
    let caida = Q64(paso.0 >> 5);
    let n = 1u64 << bits;

    // La carga: la función finita arma las tablas una vez, con tres datos (radio, caída,
    // puntos por vuelta). Es la representación; no se toca más.
    let (mut a, mut b) = (vec![Punto2::ORIGEN; n as usize], vec![Punto2::ORIGEN; n as usize]);
    angulo(r0, caida, bits, 0, &mut a, &mut b).expect("tablas");
    let tablas: [&[Punto2]; 2] = [&a, &b];

    // El tensor: el maquinado, con sus capas.
    let mut t = rosca_conica(Punto2::ORIGEN, Q64::CERO, bits, false, 0, paso).expect("tensor");
    t.poner_avance(Q64::de_entero(300));
    println!("Código W — construcción de una rosca cónica NPT (radio 10, paso 1,5, 10 vueltas)\n");
    escribir_w(&t);

    // 2. Exacta en cualquier punto: el tensor salta a cada tick y se compara con la rosca ideal.
    let exacto = |tick: u64| {
        let v = tick as f64 / n as f64;
        let r = mm(r0) - mm(caida) * v;
        let ang = std::f64::consts::TAU * v;
        (r * ang.cos(), r * ang.sin(), mm(paso) * v)
    };
    let total = vueltas * n;
    let mut c = t.correr(&tablas).expect("corrida");
    let mut puntos = Vec::with_capacity(total as usize + 1);
    let mut error = 0f64;
    for k in 0..=total {
        let p = c.punto();
        let (ex, ey, ez) = exacto(k);
        error = error.max((mm(p.x) - ex).abs()).max((mm(p.y) - ey).abs()).max((mm(p.z) - ez).abs());
        puntos.push((mm(p.x), mm(p.y), mm(p.z)));
        c.saltar(1);
    }
    println!("\n  Exactitud: {} puntos leídos del tensor; el que más se aparta de la rosca ideal, {:.1e} mm", total + 1, error);
    println!("  La Z al final: {} mm (exacta: {})", puntos[total as usize].2, mm(paso) * vueltas as f64);

    // 3. La misma rosca como rectas sueltas, cada una a lo sumo `tol` de la rosca.
    let fuera = |i: usize, j: usize| {
        let (a, b) = (puntos[i], puntos[j]);
        let v = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
        let l2 = v.0 * v.0 + v.1 * v.1 + v.2 * v.2;
        (i + 1..j).any(|k| {
            let p = puntos[k];
            let w = (p.0 - a.0, p.1 - a.1, p.2 - a.2);
            let t = ((w.0 * v.0 + w.1 * v.1 + w.2 * v.2) / l2).clamp(0.0, 1.0);
            let d = (w.0 - v.0 * t, w.1 - v.1 * t, w.2 - v.2 * t);
            d.0 * d.0 + d.1 * d.1 + d.2 * d.2 > tol * tol
        })
    };
    let (mut rectas, mut i) = (0u64, 0usize);
    while i < total as usize {
        // La recta más larga que entra en la tolerancia (búsqueda por duplicación y bisección).
        let (mut lo, mut hi) = (i + 1, i + 2);
        while hi <= total as usize && !fuera(i, hi) {
            lo = hi;
            hi = i + (hi - i) * 2;
        }
        let mut hi = hi.min(total as usize + 1);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if fuera(i, m) { hi = m } else { lo = m }
        }
        rectas += 1;
        i = lo;
    }
    println!("\n  Sin código W, como rectas sueltas a {:.1} µm de la rosca: {rectas} rectas (≈ {} kB de texto)", tol * 1000.0, rectas * 30 / 1024);
    println!("  Con código W: un tensor de {} bytes y tres datos para cargar las tablas (radio, caída, puntos por vuelta)", core::mem::size_of::<Tensor>());
}
