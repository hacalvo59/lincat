//! Primer obstáculo: un vaciado rectangular con una fresa de 6 mm, en una cara de 40 × 20 mm, un
//! punto por milímetro. Todo con bits.
extern crate std;
use super::*;
use std::string::String;
use std::vec::Vec;

const ANCHO: usize = 40;
const ALTO: usize = 20;
/// La fresa de 6: radio de 3 puntos.
const RADIO: usize = 3;

fn bits() -> Vec<u64> {
    std::vec![0u64; palabras(ANCHO) * ALTO]
}

/// La cara como letras, de arriba hacia abajo: lo que diga `letra` en cada punto.
fn dibujo(letra: impl Fn(usize, usize) -> char) -> String {
    let mut s = String::new();
    for y in (0..ALTO).rev() {
        for x in 0..ANCHO {
            s.push(letra(x, y));
        }
        s.push('\n');
    }
    s
}

#[test]
fn el_vaciado_rectangular_con_bits() {
    let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5) = (bits(), bits(), bits(), bits(), bits(), bits());
    let (mut t1, mut t2) = (bits(), bits());
    let mut copia = Hoja::nueva(ANCHO, ALTO, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ANCHO, ALTO, &mut t2).unwrap();

    // Hoja 0, el material: toda la cara.
    let mut material = Hoja::nueva(ANCHO, ALTO, &mut b0).unwrap();
    material.poner(0, 0, ANCHO - 1, ALTO - 1);
    // Hoja 1, el vaciado: un rectángulo de 30 × 12.
    let mut vaciado = Hoja::nueva(ANCHO, ALTO, &mut b1).unwrap();
    vaciado.poner(5, 4, 34, 15);
    // Hoja 2, por dónde puede ir el centro de la fresa: el vaciado achicado el radio.
    let mut centro = Hoja::nueva(ANCHO, ALTO, &mut b2).unwrap();
    centro.copiar(&vaciado);
    centro.achicar(RADIO, &mut copia, &mut corrida);
    // Hoja 3, lo que corta la fresa: el centro ensanchado el radio.
    let mut corte = Hoja::nueva(ANCHO, ALTO, &mut b3).unwrap();
    corte.copiar(&centro);
    corte.ensanchar(RADIO, &mut copia, &mut corrida);
    // Hoja 4, lo que queda: el vaciado menos lo cortado.
    let mut queda = Hoja::nueva(ANCHO, ALTO, &mut b4).unwrap();
    queda.copiar(&vaciado);
    queda.y_no(&corte);
    // Hoja 5, la pieza: el material menos lo cortado.
    let mut pieza = Hoja::nueva(ANCHO, ALTO, &mut b5).unwrap();
    pieza.copiar(&material);
    pieza.y_no(&corte);

    let t = Tensor { hojas: [material, vaciado, centro, corte, queda, pieza], encendidas: 0b11_1111 };
    let antes = dibujo(|x, y| match t.columna(x, y) {
        c if c & 0b100 != 0 => 'o',
        c if c & 0b10 != 0 => '.',
        _ => '#',
    });
    let despues = dibujo(|x, y| match t.columna(x, y) {
        c if c & 0b1_0000 != 0 => 'x',
        c if c & 0b10_0000 != 0 => '#',
        _ => ' ',
    });
    std::eprintln!("el vaciado (.) y por dónde va el centro (o):\n{antes}\nla pieza (#) y lo que queda (x):\n{despues}");
    std::eprintln!("vaciado {} puntos, centro {}, cortado {}, queda {}", t.hojas[1].contar(), t.hojas[2].contar(), t.hojas[3].contar(), t.hojas[4].contar());

    // El centro va de 8 a 31 y de 7 a 12: el vaciado achicado 3 de cada lado.
    assert_eq!(t.hojas[2].contar(), 24 * 6);
    assert!(t.columna(8, 7) & 0b100 != 0 && t.columna(7, 7) & 0b100 == 0);
    // La fresa no corta fuera del vaciado.
    let mut afuera = bits();
    let mut f = Hoja::nueva(ANCHO, ALTO, &mut afuera).unwrap();
    f.copiar(&t.hojas[3]);
    f.y_no(&t.hojas[1]);
    assert_eq!(f.contar(), 0, "la fresa cortó fuera del vaciado");
    // Lo que queda está solo en las cuatro esquinas.
    for y in 0..ALTO {
        for x in 0..ANCHO {
            if t.columna(x, y) & 0b1_0000 != 0 {
                let (u, v) = ((x - 5).min(34 - x), (y - 4).min(15 - y));
                assert!(u < RADIO && v < RADIO, "quedó material fuera de una esquina en ({x}, {y})");
            }
        }
    }
    // Apagar la hoja del vaciado: la columna ya no la ve.
    let t = Tensor { encendidas: 0b11_1101, ..t };
    assert_eq!(t.columna(20, 10) & 0b10, 0);
}

/// Bajar en Z es trasladar la hoja a la siguiente de la pila. Un rectángulo (fill) a 6 y, adentro,
/// una ranura del ancho de la fresa a 13, de a 5. La ranura no es un rectángulo: es un trazo, la
/// trayectoria de 16 bits que recorre el centro de la fresa de 6. El fill se achica para saber por
/// dónde va el centro; el trazo ya es el centro.
#[test]
fn bajar_es_pasar_a_la_hoja_siguiente() {
    let (mut bg, mut bc, mut t1, mut t2) = (bits(), bits(), bits(), bits());
    let mut copia = Hoja::nueva(ANCHO, ALTO, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ANCHO, ALTO, &mut t2).unwrap();
    let mut grande = Hoja::nueva(ANCHO, ALTO, &mut bg).unwrap();
    grande.poner(5, 4, 34, 15);
    let mut ranura = Hoja::nueva(ANCHO, ALTO, &mut bc).unwrap();
    ranura.poner(12, 9, 27, 9);
    // (hoja, fondo, es trazo)
    let figuras = [(&grande, 6u32, false), (&ranura, 13u32, true)];

    let mut z = [0u32; 16];
    let n = niveles(&[6, 13], 5, &mut z).unwrap();
    assert_eq!(&z[..n], &[5, 6, 10, 13], "la última de cada una, más corta, sale de comparar con su fondo");

    // Dos pilas, una hoja por nivel: la de los fill y la de los trazos.
    let mut bf: Vec<Vec<u64>> = (0..n).map(|_| bits()).collect();
    let mut bt: Vec<Vec<u64>> = (0..n).map(|_| bits()).collect();
    let mut fill: Vec<Hoja> = bf.iter_mut().map(|v| Hoja::nueva(ANCHO, ALTO, v).unwrap()).collect();
    let mut trazo: Vec<Hoja> = bt.iter_mut().map(|v| Hoja::nueva(ANCHO, ALTO, v).unwrap()).collect();
    for (k, &zk) in z[..n].iter().enumerate() {
        for (pila, de_trazos) in [(&mut fill, false), (&mut trazo, true)] {
            if k == 0 {
                // El primer nivel: todas las figuras de su clase.
                for (f, _, t) in &figuras {
                    if *t == de_trazos {
                        pila[0].o(f);
                    }
                }
            } else {
                // Bajar: trasladar la hoja de arriba y dejar pasar solo lo que sigue vivo (AND con
                // las figuras que no llegaron a su fondo). Restar lo que terminó (AND NOT) no sirve:
                // si una figura está adentro de otra, se la lleva con ella.
                copia.bits.fill(0);
                for (f, fondo, t) in &figuras {
                    if *t == de_trazos && *fondo >= zk {
                        copia.o(f);
                    }
                }
                let (arriba, abajo) = pila.split_at_mut(k);
                abajo[0].copiar(&arriba[k - 1]);
                abajo[0].y(&copia);
            }
        }
    }
    // En cada nivel, por dónde va el centro de la fresa de 6: el fill achicado, más el trazo tal cual.
    let mut dibujos = String::new();
    let mut puntos = Vec::new();
    for k in 0..n {
        fill[k].achicar(RADIO, &mut copia, &mut corrida);
        fill[k].o(&trazo[k]);
        let h = &fill[k];
        puntos.push(h.contar());
        dibujos += &std::format!("nivel {} (Z −{}): {} puntos de centro\n", k + 1, z[k], h.contar());
        dibujos += &dibujo(|x, y| if h.bit(x, y) { 'o' } else if grande.bit(x, y) { '.' } else { '#' });
    }
    std::eprintln!("{dibujos}");
    // A 5 y a 6, el rectángulo (24 × 6 puntos de centro; la ranura va adentro). A 10 y a 13, solo
    // la ranura: sus 16 bits.
    assert_eq!(puntos, [144, 144, 16, 16]);
}

/// Salida 1 al obstáculo del grano: puntos de 0,1 mm. La misma cara de 40 × 20 mm (400 × 200 puntos),
/// la fresa de 6 (radio de 30 puntos) y el rectángulo chico de 16 mm de ancho, con 6 mm de alto o con 6,1.
#[test]
fn con_puntos_de_un_decimo() {
    let (ancho, alto, radio) = (400, 200, 30);
    let n = palabras(ancho) * alto;
    let (mut t1, mut t2) = (std::vec![0u64; n], std::vec![0u64; n]);
    let mut copia = Hoja::nueva(ancho, alto, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut t2).unwrap();
    let mut resultado = Vec::new();
    for alto_mm_x10 in [60, 61] {
        let mut b = std::vec![0u64; n];
        let mut chico = Hoja::nueva(ancho, alto, &mut b).unwrap();
        // De y = 7 mm, tantos puntos de alto como décimos tenga.
        chico.poner(120, 70, 279, 70 + alto_mm_x10 - 1);
        chico.achicar(radio, &mut copia, &mut corrida);
        resultado.push((alto_mm_x10, chico.contar()));
    }
    std::eprintln!("puntos de 0,1 mm, fresa de 6: alto del rectángulo (décimos de mm) → puntos de centro: {resultado:?}");
    assert_eq!(resultado, [(60, 0), (61, 160 - 60)]);
}


/// Dos capas sobre una tabla de 18 mm, puntos de 0,1 mm (cara de 80 × 60 mm). Cada capa dice qué
/// se hace y con qué herramienta; el dibujo es siempre un círculo:
/// - **perforado, mecha de 15:** tres círculos de Ø15 a 13 y uno pasante (18). Baja Z de una;
/// - **vaciado, fresa de 12, de a 5:** el Ø35 a 13, porque no está la mecha de 35.
#[test]
fn una_capa_de_perforado_y_una_de_vaciado() {
    let (ancho, alto) = (800, 600);
    let n = palabras(ancho) * alto;
    let mut t: Vec<Vec<u64>> = (0..3).map(|_| std::vec![0u64; n]).collect();
    let [t1, t2, t3] = &mut t[..] else { unreachable!() };
    let mut fila = Hoja::nueva(ancho, alto, t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, t2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, t3).unwrap();
    let hoja = || std::vec![0u64; n];
    let mm = |v: usize| v * 10;

    // La capa de perforado: un círculo por agujero, cada uno con su fondo.
    let mecha = mm(15) / 2;
    let agujeros = [((15, 15), 13), ((15, 45), 13), ((40, 15), 13), ((40, 45), 18)];
    let mut b_perf = hoja();
    let mut perforado = Hoja::nueva(ancho, alto, &mut b_perf).unwrap();
    for ((x, y), _) in agujeros {
        perforado.poner_circulo(mm(x), mm(y), mecha);
    }
    // Por dónde va el centro de la mecha: el círculo achicado su radio.
    let mut b_c = hoja();
    let mut centros = Hoja::nueva(ancho, alto, &mut b_c).unwrap();
    centros.copiar(&perforado);
    centros.disco(mecha, false, &mut fila, &mut corrida, &mut junto);
    let mut bajadas = Vec::new();
    for y in 0..alto {
        for x in 0..ancho {
            if centros.bit(x, y) {
                let fondo = agujeros.iter().find(|((ax, ay), _)| mm(*ax) == x && mm(*ay) == y).map(|a| a.1);
                bajadas.push((x as f64 / 10.0, y as f64 / 10.0, fondo));
            }
        }
    }
    // Lo que hace la mecha: el centro ensanchado su radio. Tiene que ser el dibujo, ni más ni menos.
    let mut b_k = hoja();
    let mut hecho = Hoja::nueva(ancho, alto, &mut b_k).unwrap();
    hecho.copiar(&centros);
    hecho.disco(mecha, true, &mut fila, &mut corrida, &mut junto);
    let (mut de_mas, mut de_menos) = (hoja(), hoja());
    let mut m = Hoja::nueva(ancho, alto, &mut de_mas).unwrap();
    m.copiar(&hecho);
    m.y_no(&perforado);
    let mut f = Hoja::nueva(ancho, alto, &mut de_menos).unwrap();
    f.copiar(&perforado);
    f.y_no(&hecho);
    std::eprintln!("perforado: bajadas {bajadas:?}; la mecha hace {} puntos de más y {} de menos", m.contar(), f.contar());
    assert_eq!(bajadas.len(), 4, "un solo centro por agujero");
    assert!(bajadas.iter().all(|b| b.2.is_some()), "cada centro es el de su agujero");
    assert_eq!((m.contar(), f.contar()), (0, 0));

    // La capa de vaciado: el Ø35, con la fresa de 12, bajando de a 5 hasta 13.
    let fresa = mm(12) / 2;
    let mut b_v = hoja();
    let mut vaciado = Hoja::nueva(ancho, alto, &mut b_v).unwrap();
    vaciado.poner_circulo(mm(60), mm(30), mm(35) / 2);
    let mut z = [0u32; 8];
    let nz = niveles(&[13], 5, &mut z).unwrap();
    let mut b_cv = hoja();
    let mut centro = Hoja::nueva(ancho, alto, &mut b_cv).unwrap();
    centro.copiar(&vaciado);
    centro.disco(fresa, false, &mut fila, &mut corrida, &mut junto);
    let mut b_kv = hoja();
    let mut corte = Hoja::nueva(ancho, alto, &mut b_kv).unwrap();
    corte.copiar(&centro);
    corte.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
    let (mut b_q, mut b_d) = (hoja(), hoja());
    let mut queda = Hoja::nueva(ancho, alto, &mut b_q).unwrap();
    queda.copiar(&vaciado);
    queda.y_no(&corte);
    let mut de_mas = Hoja::nueva(ancho, alto, &mut b_d).unwrap();
    de_mas.copiar(&corte);
    de_mas.y_no(&vaciado);
    // El disco del centro: su radio, contando de su punto del medio hacia la derecha.
    let radio_centro = (mm(60)..ancho).take_while(|&x| centro.bit(x, mm(30))).count() - 1;
    std::eprintln!("vaciado: niveles {:?}; el centro de la fresa va en un disco de radio {:.1} mm; quedan {} puntos sin sacar, {} de más", &z[..nz], radio_centro as f64 / 10.0, queda.contar(), de_mas.contar());
    // La imagen, de a 1 mm: perforado (+ el centro, = el agujero), vaciado (o el centro, . lo demás).
    let mut s = String::new();
    for y in (0..60).rev() {
        for x in 0..80 {
            let (px, py) = (mm(x), mm(y));
            s.push(if centros.bit(px, py) { '+' } else if perforado.bit(px, py) { '=' } else if centro.bit(px, py) { 'o' } else if vaciado.bit(px, py) { '.' } else { '#' });
        }
        s.push('\n');
    }
    std::eprintln!("{s}");
    assert_eq!(&z[..nz], &[5, 10, 13]);
    assert_eq!(de_mas.contar(), 0, "la fresa no pasa del dibujo");
    assert_eq!(radio_centro, mm(35) / 2 - fresa);
}

/// El recorrido del vaciado con la idea del acomodo de los widgets: la hoja del centro es el
/// contenedor; las filas de la pasada se reparten parejo de borde a borde (la primera y la última en
/// el borde) sin pasar el paso; el orden va del centro hacia afuera. La última vuelta es el
/// perímetro de la hoja del centro (ella menos ella achicada un punto). El Ø35 con la fresa de 12.
#[test]
fn el_recorrido_del_centro_hacia_afuera() {
    let (ancho, alto) = (500, 500);
    let n = palabras(ancho) * alto;
    let hoja = || std::vec![0u64; n];
    let (mut t1, mut t2, mut t3) = (hoja(), hoja(), hoja());
    let mut fila = Hoja::nueva(ancho, alto, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut t2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, &mut t3).unwrap();
    let (c, fresa, paso) = (250, 60, 54);

    let mut b_v = hoja();
    let mut vaciado = Hoja::nueva(ancho, alto, &mut b_v).unwrap();
    vaciado.poner_circulo(c, c, 175);
    let mut b_c = hoja();
    let mut centro = Hoja::nueva(ancho, alto, &mut b_c).unwrap();
    centro.copiar(&vaciado);
    centro.disco(fresa, false, &mut fila, &mut corrida, &mut junto);

    // El contenedor: de la primera a la última fila con centro.
    let filas_con: Vec<usize> = (0..alto).filter(|&y| (0..ancho).any(|x| centro.bit(x, y))).collect();
    let (y0, y1) = (filas_con[0], *filas_con.last().unwrap());
    // Reparto parejo de borde a borde: tantos tramos como hagan falta para no pasar el paso.
    // Alineado al centro: los tramos, pares, para que una fila pase por el medio.
    let tramos = (y1 - y0).div_ceil(paso).next_multiple_of(2);
    let pos: Vec<usize> = (0..=tramos).map(|i| y0 + (y1 - y0) * i / tramos).collect();
    // Del centro hacia afuera: la del medio, y después una de cada lado.
    let medio = tramos / 2;
    let mut orden = std::vec![medio];
    for d in 1..=tramos {
        if medio + d <= tramos {
            orden.push(medio + d);
        }
        if d <= medio {
            orden.push(medio - d);
        }
    }
    // Cada fila: el tramo de bits del centro en esa altura (se lee, no se calcula).
    let mut recorrido = Vec::new();
    for &i in &orden {
        let y = pos[i];
        let xs: Vec<usize> = (0..ancho).filter(|&x| centro.bit(x, y)).collect();
        recorrido.push((y, xs[0], *xs.last().unwrap()));
    }
    // El perímetro de la hoja del centro: ella menos ella achicada un punto.
    let mut b_p = hoja();
    let mut perimetro = Hoja::nueva(ancho, alto, &mut b_p).unwrap();
    perimetro.copiar(&centro);
    perimetro.achicar(1, &mut fila, &mut corrida);
    let mut b_borde = hoja();
    let mut borde = Hoja::nueva(ancho, alto, &mut b_borde).unwrap();
    borde.copiar(&centro);
    borde.y_no(&perimetro);

    // Lo que corta: las filas (y el perímetro) ensanchados el radio de la fresa; lo que queda.
    let mut medir = |con_borde: bool| -> u32 {
        let mut b_k = hoja();
        let mut corte = Hoja::nueva(ancho, alto, &mut b_k).unwrap();
        for &(y, x0, x1) in &recorrido {
            corte.poner(x0, y, x1, y);
        }
        if con_borde {
            corte.o(&borde);
        }
        corte.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
        let mut b_q = hoja();
        let mut queda = Hoja::nueva(ancho, alto, &mut b_q).unwrap();
        queda.copiar(&vaciado);
        queda.y_no(&corte);
        queda.contar()
    };
    let (sin, con) = (medir(false), medir(true));
    let mm = |p: usize| (p as f64 - c as f64) / 10.0;
    std::eprintln!("filas (del centro afuera, en mm desde el centro):");
    for (y, x0, x1) in &recorrido {
        std::eprintln!("  y {:+6.2}: de x {:+6.2} a {:+6.2}", mm(*y), mm(*x0), mm(*x1));
    }
    std::eprintln!("perímetro: {} puntos; queda sin sacar: solo filas {} puntos ({:.2} mm²), con el perímetro {} ({:.2} mm²)", borde.contar(), sin, sin as f64 / 100.0, con, con as f64 / 100.0);
    assert_eq!(recorrido[0].0, c, "la primera fila pasa por el centro");
    assert!(con < sin);
}

/// Todo junto: el Ø35 a 13 con la fresa de 12, de a 5. En cada nivel de la pila: las filas del
/// centro hacia afuera (sin las de un solo punto: el perímetro ya pasa por ahí) y la última vuelta,
/// el perímetro seguido de vecino en vecino desde donde terminó la última fila.
#[test]
fn el_vaciado_completo_por_niveles() {
    let (ancho, alto) = (500, 500);
    let n = palabras(ancho) * alto;
    let hoja = || std::vec![0u64; n];
    let (mut t1, mut t2, mut t3) = (hoja(), hoja(), hoja());
    let mut fila = Hoja::nueva(ancho, alto, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut t2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, &mut t3).unwrap();
    let (c, fresa, paso) = (250usize, 60, 54);

    let mut b_v = hoja();
    let mut vaciado = Hoja::nueva(ancho, alto, &mut b_v).unwrap();
    vaciado.poner_circulo(c, c, 175);
    let mut b_c = hoja();
    let mut centro = Hoja::nueva(ancho, alto, &mut b_c).unwrap();
    centro.copiar(&vaciado);
    centro.disco(fresa, false, &mut fila, &mut corrida, &mut junto);
    let mut b_borde = hoja();
    let mut borde = Hoja::nueva(ancho, alto, &mut b_borde).unwrap();
    borde.copiar(&centro);
    borde.achicar(1, &mut fila, &mut corrida);
    let mut b_p = hoja();
    let mut perimetro = Hoja::nueva(ancho, alto, &mut b_p).unwrap();
    perimetro.copiar(&centro);
    perimetro.y_no(&borde);

    // Las filas, repartidas parejo y alineadas al centro; del centro hacia afuera.
    let filas_con: Vec<usize> = (0..alto).filter(|&y| (0..ancho).any(|x| centro.bit(x, y))).collect();
    let (y0, y1) = (filas_con[0], *filas_con.last().unwrap());
    let tramos = (y1 - y0).div_ceil(paso).next_multiple_of(2);
    let medio = tramos / 2;
    let mut orden = std::vec![medio];
    for d in 1..=medio {
        orden.push(medio + d);
        orden.push(medio - d);
    }
    let filas: Vec<(usize, usize, usize)> = orden
        .iter()
        .map(|&i| y0 + (y1 - y0) * i / tramos)
        .map(|y| {
            let xs: Vec<usize> = (0..ancho).filter(|&x| centro.bit(x, y)).collect();
            (y, xs[0], *xs.last().unwrap())
        })
        .filter(|&(_, x0, x1)| x1 > x0)
        .collect();
    // La última vuelta: desde el punto del perímetro más cerca de donde terminó la última fila.
    let &(yu, _, xu) = filas.last().unwrap();
    let mut arranque = (0, 0, usize::MAX);
    for y in 0..alto {
        for x in 0..ancho {
            let d = x.abs_diff(xu).pow(2) + y.abs_diff(yu).pow(2);
            if perimetro.bit(x, y) && d < arranque.2 {
                arranque = (x, y, d);
            }
        }
    }
    let mut b_visto = hoja();
    let mut visto = Hoja::nueva(ancho, alto, &mut b_visto).unwrap();
    let mut vuelta = Vec::new();
    let recorridos = perimetro.seguir(arranque.0, arranque.1, &mut visto, |x, y| vuelta.push((x, y)));

    // Los niveles: cada uno hace lo mismo a su Z.
    let mut z = [0u32; 8];
    let nz = niveles(&[13], 5, &mut z).unwrap();
    let mut movimientos = 0;
    for &zk in &z[..nz] {
        movimientos += 1 + filas.len() * 2 + vuelta.len();
        let _ = zk;
    }
    // Lo que corta todo junto.
    let mut b_k = hoja();
    let mut corte = Hoja::nueva(ancho, alto, &mut b_k).unwrap();
    for &(y, x0, x1) in &filas {
        corte.poner(x0, y, x1, y);
    }
    corte.o(&visto);
    corte.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
    let mut b_q = hoja();
    let mut queda = Hoja::nueva(ancho, alto, &mut b_q).unwrap();
    queda.copiar(&vaciado);
    queda.y_no(&corte);
    let cierra = vuelta.last().is_some_and(|&(x, y)| x.abs_diff(arranque.0) <= 1 && y.abs_diff(arranque.1) <= 1);
    std::eprintln!(
        "niveles {:?}; por nivel: {} filas y la vuelta ({} de {} bits del perímetro, {} puntos donde dobla, cierra: {cierra}); en total {movimientos} movimientos; queda sin sacar {} puntos ({:.2} mm²)",
        &z[..nz], filas.len(), recorridos, perimetro.contar(), vuelta.len(), queda.contar(), queda.contar() as f64 / 100.0
    );
    assert_eq!(filas[0].0, c, "la primera fila pasa por el centro");
    assert_eq!(recorridos as u32, perimetro.contar(), "la vuelta pasa por todo el perímetro");
    assert!(cierra, "la vuelta termina al lado de donde empezó");
}

/// En tres dimensiones: la pila de hojas es el volumen (un punto = 0,1 mm en X, Y y Z). Vaciado Ø35
/// de 4 mm con un bisel de 45° de 2 mm arriba. La fresa plana de 12 es el mismo disco en cada hoja;
/// la V de 90° es una pila de discos que se achican hasta la punta: el bisel es el trazo ensanchado
/// con el disco de cada hoja. Se mide lo cortado de más, lo que queda y que bajar no muerda arriba.
#[test]
fn el_bisel_en_tres_dimensiones() {
    let (ancho, alto, c) = (500, 500, 250usize);
    let (fondo, bisel, r, fresa) = (40usize, 20usize, 175usize, 60usize);
    let n = palabras(ancho) * alto;
    let hoja = || std::vec![0u64; n];
    let (mut t1, mut t2, mut t3) = (hoja(), hoja(), hoja());
    let mut fila = Hoja::nueva(ancho, alto, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut t2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, &mut t3).unwrap();
    let inicio = std::time::Instant::now();

    // El trazo de la V: el borde del círculo de abajo del bisel.
    let mut b_t = hoja();
    let mut trazo = Hoja::nueva(ancho, alto, &mut b_t).unwrap();
    trazo.poner_circulo(c, c, r);
    let mut b_a = hoja();
    let mut adentro = Hoja::nueva(ancho, alto, &mut b_a).unwrap();
    adentro.copiar(&trazo);
    adentro.achicar(1, &mut fila, &mut corrida);
    trazo.y_no(&adentro);

    let (mut de_mas, mut queda, mut muerde, mut total) = (0u32, 0u32, 0u32, 0u32);
    let mut b_ant = hoja();
    let mut centro_arriba = Hoja::nueva(ancho, alto, &mut b_ant).unwrap();
    for z in 0..fondo {
        let (mut b_z, mut b_c, mut b_k) = (hoja(), hoja(), hoja());
        // La pieza en esta hoja: el círculo, más ancho arriba por el bisel.
        let mut zona = Hoja::nueva(ancho, alto, &mut b_z).unwrap();
        zona.poner_circulo(c, c, r + bisel.saturating_sub(z));
        // La plana: su centro en esta hoja; al bajar, no puede salirse del centro de arriba.
        let mut centro = Hoja::nueva(ancho, alto, &mut b_c).unwrap();
        centro.copiar(&zona);
        centro.disco(fresa, false, &mut fila, &mut corrida, &mut junto);
        if z > 0 {
            let mut b_m = hoja();
            let mut m = Hoja::nueva(ancho, alto, &mut b_m).unwrap();
            m.copiar(&centro);
            m.y_no(&centro_arriba);
            muerde += m.contar();
        }
        centro_arriba.copiar(&centro);
        let mut corte = Hoja::nueva(ancho, alto, &mut b_k).unwrap();
        corte.copiar(&centro);
        corte.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
        // La V: en esta hoja su disco mide lo que falta hasta la punta.
        if z <= bisel {
            let mut b_v = hoja();
            let mut v = Hoja::nueva(ancho, alto, &mut b_v).unwrap();
            v.copiar(&trazo);
            v.disco(bisel - z, true, &mut fila, &mut corrida, &mut junto);
            corte.o(&v);
        }
        let mut b_d = hoja();
        let mut d = Hoja::nueva(ancho, alto, &mut b_d).unwrap();
        d.copiar(&corte);
        d.y_no(&zona);
        de_mas += d.contar();
        d.copiar(&zona);
        d.y_no(&corte);
        queda += d.contar();
        total += zona.contar();
        if z % 5 == 0 {
            std::eprintln!("hoja {z:2} (-{:.1} mm): radio {:.1} mm, queda {} puntos", z as f64 / 10.0, (r + bisel.saturating_sub(z)) as f64 / 10.0, d.contar());
        }
    }
    std::eprintln!(
        "volumen {:.1} mm³; cortado de más {de_mas} puntos; queda {queda} puntos ({:.3} mm³); la plana al bajar muerde arriba: {muerde}; {} hojas en {:.2} s",
        total as f64 / 1000.0, queda as f64 / 1000.0, fondo, inicio.elapsed().as_secs_f64()
    );
    assert_eq!(muerde, 0, "bajar no muerde las hojas de arriba");
}

/// El cubo dado vuelta (la columna Z de cada punto es una palabra; bit z = la hoja z, 0,1 mm) y dos
/// mecanizados en orden: la capa de vaciado (plana de 12, de costado un rectángulo: corta abajo y por
/// los costados) y, después del cambio de herramienta, la capa de trazo por el borde (acabado liviano):
/// la V del bisel (de costado un triángulo) o la de redondear (de costado un cuarto de círculo).
/// Cada perfil de costado es la columna que toma cada punto según su distancia al trazo.
#[test]
fn vaciado_y_acabado_del_borde() {
    let (ancho, alto, c) = (500, 500, 250usize);
    let (fondo, borde, r, fresa) = (40usize, 20usize, 175usize, 60usize);
    let n = palabras(ancho) * alto;
    let hoja = || std::vec![0u64; n];
    let (mut t1, mut t2, mut t3) = (hoja(), hoja(), hoja());
    let mut fila = Hoja::nueva(ancho, alto, &mut t1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut t2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, &mut t3).unwrap();
    // La columna de la hoja 0 hasta la hoja z inclusive (z < 0: nada).
    let hasta = |z: isize| if z < 0 { 0 } else if z >= 63 { u64::MAX } else { (1u64 << (z + 1)) - 1 };
    let aplicar = |cubo: &mut [u64], h: &Hoja, m: u64| {
        for y in 0..alto {
            for x in 0..ancho {
                if h.bit(x, y) {
                    cubo[y * ancho + x] |= m;
                }
            }
        }
    };
    let contar = |cubo: &[u64]| cubo.iter().map(|m| m.count_ones()).sum::<u32>();

    let mut b_f = hoja();
    let mut figura = Hoja::nueva(ancho, alto, &mut b_f).unwrap();
    figura.poner_circulo(c, c, r);
    let (mut b_t, mut b_a) = (hoja(), hoja());
    let mut trazo = Hoja::nueva(ancho, alto, &mut b_t).unwrap();
    let mut adentro = Hoja::nueva(ancho, alto, &mut b_a).unwrap();
    trazo.copiar(&figura);
    adentro.copiar(&figura);
    adentro.achicar(1, &mut fila, &mut corrida);
    trazo.y_no(&adentro);

    // 1. La capa de vaciado.
    let inicio = std::time::Instant::now();
    let mut vaciado = std::vec![0u64; ancho * alto];
    let mut b_p = hoja();
    let mut plana = Hoja::nueva(ancho, alto, &mut b_p).unwrap();
    plana.copiar(&figura);
    plana.disco(fresa, false, &mut fila, &mut corrida, &mut junto);
    plana.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
    aplicar(&mut vaciado, &plana, hasta(fondo as isize - 1));
    let t_vaciado = inicio.elapsed().as_secs_f64();

    // 2. Cambio de herramienta: la capa de trazo. La cara del costado se dibuja una vez: cuánto entra
    //    el borde en cada hoja (la V: borde − z; la de redondear: lo que el cuarto de círculo deja
    //    afuera). La herramienta la lee: a la distancia j del trazo corta hasta la última hoja donde
    //    el borde entra j o más.
    let ancho_v = |z: usize| borde.saturating_sub(z);
    let ancho_redondo = |z: usize| if z >= borde { 0 } else { borde - cuerda(borde, borde - z) };
    let (mut b_r, mut b_z) = (hoja(), hoja());
    let mut anillo = Hoja::nueva(ancho, alto, &mut b_r).unwrap();
    let mut zona = Hoja::nueva(ancho, alto, &mut b_z).unwrap();
    let mut caras = std::vec::Vec::new();
    for (nombre, ancho_z) in
        [("bisel con la V", &ancho_v as &dyn Fn(usize) -> usize), ("redondeado", &ancho_redondo)]
    {
        let perfil = |j: usize| (0..=borde).filter(|&z| ancho_z(z) >= j).max().map_or(-1, |z| z as isize);
        let inicio_t = std::time::Instant::now();
        let mut pasada = std::vec![0u64; ancho * alto];
        for j in 0..=borde {
            anillo.copiar(&trazo);
            anillo.disco(j, true, &mut fila, &mut corrida, &mut junto);
            aplicar(&mut pasada, &anillo, hasta(perfil(j)));
        }
        let t_trazo = inicio_t.elapsed().as_secs_f64();
        // Lo que saca de verdad (material) y lo que recorre en el aire ya vaciado.
        let saca: u32 = pasada.iter().zip(&vaciado).map(|(p, v)| (p & !v).count_ones()).sum();
        let aire: u32 = pasada.iter().zip(&vaciado).map(|(p, v)| (p & v).count_ones()).sum();
        let pieza: std::vec::Vec<u64> = pasada.iter().zip(&vaciado).map(|(p, v)| p | v).collect();
        // Contra la pieza exacta, hoja por hoja.
        let (mut de_mas, mut queda) = (0u32, 0u32);
        for z in 0..fondo {
            zona.bits.fill(0);
            zona.poner_circulo(c, c, r + ancho_z(z));
            for y in 0..alto {
                for x in 0..ancho {
                    match (pieza[y * ancho + x] >> z & 1 == 1, zona.bit(x, y)) {
                        (true, false) => de_mas += 1,
                        (false, true) => queda += 1,
                        _ => {}
                    }
                }
            }
        }
        std::eprintln!(
            "{nombre}: {t_trazo:.3} s; saca {:.3} mm³ de material ({:.1} % de lo que saca el vaciado), pasa por aire {:.3} mm³; de más {de_mas}; queda {queda} ({:.3} mm³)",
            saca as f64 / 1000.0, 100.0 * saca as f64 / contar(&vaciado) as f64, aire as f64 / 1000.0, queda as f64 / 1000.0
        );
        assert_eq!(de_mas, 0, "{nombre}: no corta de más");
        caras.push((nombre, pieza));
    }
    std::eprintln!("vaciado: {t_vaciado:.3} s, {:.3} mm³", contar(&vaciado) as f64 / 1000.0);
    // La cara del costado de cada pieza: el borde izquierdo, de x = 50 a 99, hoja por hoja.
    for (nombre, pieza) in &caras {
        std::eprintln!("{nombre}, la cara del costado (█ material):");
        for z in 0..fondo / 2 + 4 {
            let linea: std::string::String =
                (50..100).map(|x| if pieza[c * ancho + x] >> z & 1 == 1 { ' ' } else { '█' }).collect();
            std::eprintln!("  {linea}  -{:.1}", z as f64 / 10.0);
        }
    }
}

/// Una placa entera (2440 × 1220 mm a 0,1 mm: 298 millones de puntos). La placa es la ventana: no se
/// guarda en bits. Cada figura es un objeto con su posición en la placa y se trabaja en una hoja de
/// su propio tamaño; las hojas de trabajo se piden una vez, del tamaño de la figura más grande.
/// Por figura: el centro de la plana, lo que corta (sin nada de más), los niveles, las filas y la
/// vuelta del perímetro. Se mide el tiempo y la memoria del proceso.
#[test]
fn una_placa_entera() {
    let (placa_x, placa_y) = (24_400usize, 12_200usize);
    let fresa = 60; // la plana de 12
    // (x, y en la placa, ancho, alto, Ø o 0 si es rectángulo, fondo en mm)
    let mut objetos = std::vec::Vec::new();
    for i in 0..32 {
        objetos.push((500 + (i % 16) * 1400, 1000 + (i / 16) * 10_000, 352, 352, 350usize, 13u32));
    }
    for i in 0..6 {
        objetos.push((1000 + (i % 3) * 7800, 3000 + (i / 3) * 3500, 4002, 2502, 0usize, 8u32));
    }
    let (mx, my) = objetos.iter().fold((0, 0), |(a, b), o| (a.max(o.2), b.max(o.3)));
    let n = palabras(mx) * my;
    let mut reserva = std::vec![0u64; n * 8];
    let memoria_hojas = reserva.len() * 8;
    let inicio = std::time::Instant::now();
    let (mut total_filas, mut total_vuelta, mut total_niveles, mut de_mas) = (0usize, 0usize, 0usize, 0u32);
    for &(px, py, ancho, alto, diametro, fondo) in &objetos {
        assert!(px + ancho <= placa_x && py + alto <= placa_y);
        let w = palabras(ancho) * alto;
        let mut trozos = reserva.chunks_mut(n);
        let mut tomar = || Hoja::nueva(ancho, alto, &mut trozos.next().unwrap()[..w]).unwrap();
        let (mut figura, mut centro, mut corte, mut borde) = (tomar(), tomar(), tomar(), tomar());
        let (mut fila, mut corrida, mut junto, mut visto) = (tomar(), tomar(), tomar(), tomar());
        if diametro > 0 {
            figura.poner_circulo(ancho / 2, alto / 2, diametro / 2);
        } else {
            figura.poner(1, 1, ancho - 2, alto - 2);
        }
        centro.copiar(&figura);
        centro.disco(fresa, false, &mut fila, &mut corrida, &mut junto);
        corte.copiar(&centro);
        corte.disco(fresa, true, &mut fila, &mut corrida, &mut junto);
        corte.y_no(&figura);
        de_mas += corte.contar();
        // Los niveles de a 5 mm.
        let mut z = [0u32; 8];
        total_niveles += niveles(&[fondo], 5, &mut z).unwrap();
        // Las filas: repartidas parejo con paso 54 (0,9 del diámetro).
        let filas: std::vec::Vec<usize> = (0..alto).filter(|&y| (0..palabras(ancho)).any(|k| centro.bits[y * palabras(ancho) + k] != 0)).collect();
        let (y0, y1) = (filas[0], *filas.last().unwrap());
        total_filas += (y1 - y0).div_ceil(54).next_multiple_of(2) + 1;
        // La vuelta: el perímetro del centro, seguido.
        borde.copiar(&centro);
        borde.achicar(1, &mut fila, &mut corrida);
        let mut perimetro = fila;
        perimetro.copiar(&centro);
        perimetro.y_no(&borde);
        let arranque = (0..ancho).find(|&x| perimetro.bit(x, y0)).unwrap();
        let mut puntos = 0;
        perimetro.seguir(arranque, y0, &mut visto, |_, _| puntos += 1);
        total_vuelta += puntos;
    }
    let t = inicio.elapsed().as_secs_f64();
    let pico = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .map(|l| l.split_whitespace().nth(1).unwrap().parse::<usize>().unwrap() / 1024)
        .unwrap();
    std::eprintln!(
        "placa {}×{} puntos ({:.0} M); {} objetos; hojas de trabajo {:.1} MB (8 hojas de {}×{}); pico del proceso {pico} MB; {t:.2} s; niveles {total_niveles}, filas {total_filas}, puntos donde dobla la vuelta {total_vuelta}; de más {de_mas}",
        placa_x, placa_y, (placa_x * placa_y) as f64 / 1e6, objetos.len(), memoria_hojas as f64 / 1e6, mx, my
    );
    assert_eq!(de_mas, 0);
}

/// Cada capa le dice al tensor cómo verlo (la cara: arriba o uno de los cuatro cantos; la placa nunca
/// se da vuelta y la base no se usa), qué hacer (perforado, vaciado o ranura) y con qué
/// (el número de herramienta del setup de la máquina); trae su figura con sus cotas desde esa cara y
/// su profundidad. El tensor no elige herramientas: solo rechaza lo que no puede ser. Las capas
/// se hacen de a una (nunca dos herramientas a la vez): que dos se junten no es un choque, es del
/// oficio (el perno del canto entra en la cazoleta que lo aprieta) y solo se informa.
/// Pieza: un lateral de 600 × 400 × 18 mm, un punto = 0,25 mm (X largo, Y ancho, Z espesor); la
/// columna de profundidad de cada punto en una palabra de 128 bits (32 mm).
#[test]
fn las_capas_dicen_como_ver_y_que_hacer() {
    let (lx, ly, lz) = (2400isize, 1600isize, 72isize);
    #[derive(Clone, Copy, PartialEq, Debug)]
    // La placa nunca se da vuelta: la base no se usa. Cinco caras, cada una un eje y un sentido.
    // El canto de atrás lleva la ranura del fondo sobre su borde: ese canto no recibe perforados.
    #[allow(dead_code)]
    enum Cara {
        Arriba,     // la herramienta baja (−Z) desde z = 18: u = x, v = y
        CantoX0,    // entra en +X desde x = 0: u = y, v = z
        CantoX600,  // entra en −X desde x = 600: u = y, v = z
        CantoY0,    // entra en +Y desde y = 0: u = x, v = z
        CantoY400,  // entra en −Y desde y = 400: u = x, v = z
    }
    let a_pieza = |c: Cara, u: isize, v: isize, w: isize| match c {
        Cara::Arriba => (u, v, lz - 1 - w),
        Cara::CantoX0 => (w, u, v),
        Cara::CantoX600 => (lx - 1 - w, u, v),
        Cara::CantoY0 => (u, w, v),
        Cara::CantoY400 => (u, ly - 1 - w, v),
    };
    let de_pieza = |c: Cara, x: isize, y: isize, z: isize| match c {
        Cara::Arriba => (x, y, lz - 1 - z),
        Cara::CantoX0 => (y, z, x),
        Cara::CantoX600 => (y, z, lx - 1 - x),
        Cara::CantoY0 => (x, z, y),
        Cara::CantoY400 => (x, z, ly - 1 - y),
    };
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Tipo {
        Mecha,
        Plana,
    }
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Hacer {
        Perforado,
        Vaciado,
        Ranura,
    }
    #[derive(Clone, Copy)]
    enum Figura {
        Circulo { cx: isize, cy: isize, r: isize },
        Linea { x0: isize, y0: isize, x1: isize, y1: isize },
    }
    // El setup de la máquina: (número, tipo, diámetro, largo útil), en puntos de 0,25 mm.
    let setup = [(1u8, Tipo::Mecha, 32isize, 140isize), (2, Tipo::Mecha, 140, 60), (3, Tipo::Plana, 40, 100), (4, Tipo::Plana, 48, 120)];
    struct Capa {
        nombre: &'static str,
        cara: Cara,
        hacer: Hacer,
        herramienta: u8,
        figura: Figura,
        fondo: isize,
    }
    let capas = [
        Capa { nombre: "cazoleta con la mecha de 35", cara: Cara::Arriba, hacer: Hacer::Perforado, herramienta: 2, figura: Figura::Circulo { cx: 400, cy: 90, r: 70 }, fondo: 52 },
        Capa { nombre: "cazoleta con la plana de 12", cara: Cara::Arriba, hacer: Hacer::Vaciado, herramienta: 4, figura: Figura::Circulo { cx: 80, cy: 200, r: 70 }, fondo: 52 },
        Capa { nombre: "tarugo a 50 mm", cara: Cara::CantoX0, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 200, cy: 36, r: 16 }, fondo: 120 },
        Capa { nombre: "tarugo a 350 mm", cara: Cara::CantoX0, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 1400, cy: 36, r: 16 }, fondo: 120 },
        Capa { nombre: "tarugo en el canto de enfrente", cara: Cara::CantoX600, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 800, cy: 36, r: 16 }, fondo: 120 },
        Capa { nombre: "tarugo en el canto de adelante", cara: Cara::CantoY0, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 1200, cy: 36, r: 16 }, fondo: 120 },
        Capa { nombre: "ranura del fondo", cara: Cara::Arriba, hacer: Hacer::Ranura, herramienta: 3, figura: Figura::Linea { x0: 0, y0: 1580, x1: 2400, y1: 1580 }, fondo: 32 },
        // Mal hechas a propósito.
        Capa { nombre: "tarugo de 40 mm", cara: Cara::CantoX0, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 800, cy: 36, r: 16 }, fondo: 160 },
        Capa { nombre: "agujero de 10 con la mecha de 8", cara: Cara::Arriba, hacer: Hacer::Perforado, herramienta: 1, figura: Figura::Circulo { cx: 1200, cy: 800, r: 20 }, fondo: 40 },
    ];

    struct Volumen {
        nombre: &'static str,
        cara: Cara,
        u0: isize,
        v0: isize,
        ancho: usize,
        alto: usize,
        columnas: std::vec::Vec<u128>,
    }
    let hasta = |w: isize| if w >= 128 { u128::MAX } else { (1u128 << w) - 1 };
    let inicio = std::time::Instant::now();
    let (mut volumenes, mut rechazos) = (std::vec::Vec::new(), std::vec::Vec::new());
    for capa in &capas {
        let Some(&(_, tipo, diametro, largo)) = setup.iter().find(|h| h.0 == capa.herramienta) else {
            rechazos.push((capa.nombre, "la herramienta no está en el setup"));
            continue;
        };
        let radio = diametro / 2;
        // Lo que no puede ser.
        let falla = match (capa.hacer, tipo, capa.figura) {
            _ if capa.fondo > largo => Some("el largo útil de la herramienta no llega al fondo"),
            (Hacer::Perforado, Tipo::Mecha, Figura::Circulo { r, .. }) if r != radio => Some("la mecha no es del diámetro del agujero"),
            (Hacer::Perforado, Tipo::Mecha, Figura::Circulo { .. }) => None,
            (Hacer::Perforado, ..) => Some("un perforado es con mecha y en un círculo"),
            (Hacer::Vaciado, Tipo::Plana, Figura::Circulo { r, .. }) if r < radio => Some("la plana no entra en la figura"),
            (Hacer::Vaciado, Tipo::Plana, Figura::Circulo { .. }) => None,
            (Hacer::Ranura, Tipo::Plana, Figura::Linea { .. }) => None,
            _ => Some("la operación no va con esa herramienta o esa figura"),
        };
        if let Some(f) = falla {
            rechazos.push((capa.nombre, f));
            continue;
        }
        // La hoja de la capa: la caja de la figura, más el radio de la herramienta si es un trazo.
        let (a0, b0, a1, b1, margen) = match capa.figura {
            Figura::Circulo { cx, cy, r } => (cx - r, cy - r, cx + r, cy + r, 1),
            Figura::Linea { x0, y0, x1, y1 } => (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1), radio + 1),
        };
        let (u0, v0) = (a0 - margen, b0 - margen);
        let (ancho, alto) = ((a1 - a0 + 2 * margen + 1) as usize, (b1 - b0 + 2 * margen + 1) as usize);
        let n = palabras(ancho) * alto;
        let (mut b1_, mut b2, mut b3, mut b4) = (std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n]);
        let mut hoja = Hoja::nueva(ancho, alto, &mut b1_).unwrap();
        let mut fila = Hoja::nueva(ancho, alto, &mut b2).unwrap();
        let mut corrida = Hoja::nueva(ancho, alto, &mut b3).unwrap();
        let mut junto = Hoja::nueva(ancho, alto, &mut b4).unwrap();
        // Qué hacer, sólo con bits.
        match capa.figura {
            Figura::Circulo { cx, cy, r } => hoja.poner_circulo((cx - u0) as usize, (cy - v0) as usize, r as usize),
            Figura::Linea { x0, y0, x1, y1 } => hoja.poner((x0 - u0) as usize, (y0 - v0) as usize, (x1 - u0) as usize, (y1 - v0) as usize),
        }
        match capa.hacer {
            Hacer::Perforado => {}
            Hacer::Vaciado => {
                hoja.disco(radio as usize, false, &mut fila, &mut corrida, &mut junto);
                hoja.disco(radio as usize, true, &mut fila, &mut corrida, &mut junto);
            }
            Hacer::Ranura => hoja.disco(radio as usize, true, &mut fila, &mut corrida, &mut junto),
        }
        let mut columnas = std::vec![0u128; ancho * alto];
        for v in 0..alto {
            for u in 0..ancho {
                if hoja.bit(u, v) {
                    columnas[v * ancho + u] = hasta(capa.fondo);
                }
            }
        }
        volumenes.push(Volumen { nombre: capa.nombre, cara: capa.cara, u0, v0, ancho, alto, columnas });
    }
    let t_maquinar = inicio.elapsed().as_secs_f64();

    let dentro = |x: isize, y: isize, z: isize| (0..lx).contains(&x) && (0..ly).contains(&y) && (0..lz).contains(&z);
    let puntos = |m: &Volumen, f: &mut dyn FnMut(isize, isize, isize)| {
        for v in 0..m.alto {
            for u in 0..m.ancho {
                let col = m.columnas[v * m.ancho + u];
                for w in 0..128 {
                    if col >> w & 1 == 1 {
                        let (x, y, z) = a_pieza(m.cara, m.u0 + u as isize, m.v0 + v as isize, w as isize);
                        f(x, y, z);
                    }
                }
            }
        }
    };
    let tiene = |m: &Volumen, x: isize, y: isize, z: isize| {
        let (u, v, w) = de_pieza(m.cara, x, y, z);
        let (u, v) = (u - m.u0, v - m.v0);
        (0..m.ancho as isize).contains(&u) && (0..m.alto as isize).contains(&v) && (0..128).contains(&w)
            && m.columnas[v as usize * m.ancho + u as usize] >> w & 1 == 1
    };
    let mm3 = |n: u64| n as f64 / 64.0;
    for m in &volumenes {
        let (mut adentro, mut afuera) = (0u64, 0u64);
        puntos(m, &mut |x, y, z| if dentro(x, y, z) { adentro += 1 } else { afuera += 1 });
        std::eprintln!("{:30} cara {:?}: saca {:9.1} mm³, pasa afuera {:6.1} mm³", m.nombre, m.cara, mm3(adentro), mm3(afuera));
    }
    for (nombre, por) in &rechazos {
        std::eprintln!("RECHAZADA {nombre}: {por}");
    }
    let mut cruces = std::vec::Vec::new();
    for i in 0..volumenes.len() {
        for j in i + 1..volumenes.len() {
            let (a, b) = (&volumenes[i], &volumenes[j]);
            let mut n = 0u64;
            puntos(a, &mut |x, y, z| if dentro(x, y, z) && tiene(b, x, y, z) { n += 1 });
            if n > 0 {
                std::eprintln!("se juntan {} y {}: {:.1} mm³ en común (el segundo pasa por ese aire)", a.nombre, b.nombre, mm3(n));
                cruces.push((a.nombre, b.nombre));
            }
        }
    }
    std::eprintln!("maquinar: {t_maquinar:.3} s");
    assert_eq!(cruces, [("cazoleta con la plana de 12", "tarugo a 50 mm")], "el perno del canto entra en la cazoleta: es del oficio, se informa");
    assert_eq!(rechazos.len(), 2, "las dos mal hechas se rechazan");
}

/// Los tramos de una fila: cada corrida de bits seguidos (un cero corta la fila).
fn tramos(h: &Hoja, y: usize) -> std::vec::Vec<(usize, usize)> {
    let mut v = std::vec::Vec::new();
    let mut desde = None;
    for x in 0..=h.ancho {
        match (x < h.ancho && h.bit(x, y), desde) {
            (true, None) => desde = Some(x),
            (false, Some(d)) => {
                v.push((d, x - 1));
                desde = None;
            }
            _ => {}
        }
    }
    v
}

/// Los pedazos de una hoja: una semilla ensanchada de a un anillo dentro de la hoja hasta que no
/// crece; lo que no tocó es otro pedazo. Devuelve cuántos puntos tiene cada uno.
fn pedazos(h: &Hoja) -> std::vec::Vec<u32> {
    let n = h.bits.len();
    let (mut b_r, mut b_p, mut b_a, mut b_c, mut b_k) = (std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n]);
    let mut resto = Hoja::nueva(h.ancho, h.alto, &mut b_r).unwrap();
    let mut pedazo = Hoja::nueva(h.ancho, h.alto, &mut b_p).unwrap();
    let mut antes = Hoja::nueva(h.ancho, h.alto, &mut b_a).unwrap();
    let mut copia = Hoja::nueva(h.ancho, h.alto, &mut b_c).unwrap();
    let mut corrida = Hoja::nueva(h.ancho, h.alto, &mut b_k).unwrap();
    resto.copiar(h);
    let mut v = std::vec::Vec::new();
    while let Some(i) = resto.bits.iter().position(|&w| w != 0) {
        let (y, x) = (i / palabras(h.ancho), i % palabras(h.ancho) * 64 + resto.bits[i].trailing_zeros() as usize);
        pedazo.bits.fill(0);
        pedazo.poner(x, y, x, y);
        loop {
            antes.copiar(&pedazo);
            pedazo.ensanchar(1, &mut copia, &mut corrida);
            pedazo.y(&resto);
            if pedazo.bits == antes.bits {
                break;
            }
        }
        v.push(pedazo.contar());
        resto.y_no(&pedazo);
    }
    v
}

/// Todas las vueltas de un perímetro: se sigue desde un bit sin visitar hasta que no queda ninguno.
/// Devuelve, por vuelta, cuántos bits recorrió.
fn vueltas(perimetro: &Hoja) -> std::vec::Vec<usize> {
    let n = perimetro.bits.len();
    let (mut b_v, mut b_q) = (std::vec![0u64; n], std::vec![0u64; n]);
    let mut visto = Hoja::nueva(perimetro.ancho, perimetro.alto, &mut b_v).unwrap();
    let mut falta = Hoja::nueva(perimetro.ancho, perimetro.alto, &mut b_q).unwrap();
    let mut v = std::vec::Vec::new();
    loop {
        falta.copiar(perimetro);
        falta.y_no(&visto);
        let Some(i) = falta.bits.iter().position(|&w| w != 0) else { break };
        let (y, x) = (i / palabras(falta.ancho), i % palabras(falta.ancho) * 64 + falta.bits[i].trailing_zeros() as usize);
        v.push(perimetro.seguir(x, y, &mut visto, |_, _| {}));
        // Las puntitas de la escalera pegadas al camino (a un paso, también en diagonal) quedan
        // vistas: la herramienta, al pasar al lado, las cubre.
        let (mut c1, mut c2) = (std::vec![0u64; n], std::vec![0u64; n]);
        let mut copia = Hoja::nueva(perimetro.ancho, perimetro.alto, &mut c1).unwrap();
        let mut corrida = Hoja::nueva(perimetro.ancho, perimetro.alto, &mut c2).unwrap();
        visto.ensanchar(2, &mut copia, &mut corrida);
    }
    v
}

/// Una capa de vaciado sobre lo que queda (`material`), con la plana de radio `r` y paso `paso`:
/// el centro es la figura achicada; las filas, repartidas parejo, en tramos (un cero corta); las
/// vueltas, todas las del perímetro del centro. Solo se usan los lugares del centro que tocan material.
/// Devuelve lo que corta y lo cuenta.
fn vaciar(figura: &Hoja, material: &Hoja, r: usize, paso: usize, corte: &mut Hoja) -> (std::vec::Vec<u32>, usize, std::vec::Vec<usize>) {
    let (ancho, alto, n) = (figura.ancho, figura.alto, figura.bits.len());
    let (mut b1, mut b2, mut b3, mut b4, mut b5) = (std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n]);
    let mut fila = Hoja::nueva(ancho, alto, &mut b1).unwrap();
    let mut corrida = Hoja::nueva(ancho, alto, &mut b2).unwrap();
    let mut junto = Hoja::nueva(ancho, alto, &mut b3).unwrap();
    let mut centro = Hoja::nueva(ancho, alto, &mut b4).unwrap();
    let mut util = Hoja::nueva(ancho, alto, &mut b5).unwrap();
    centro.copiar(figura);
    centro.disco(r, false, &mut fila, &mut corrida, &mut junto);
    // Donde la herramienta muerde material (al menos dos puntos, no solo lo roza): el material
    // ensanchado con un disco un punto más chico que el suyo.
    util.copiar(material);
    util.disco(r - 1, true, &mut fila, &mut corrida, &mut junto);
    centro.y(&util);
    let lista = pedazos(&centro);
    // Las filas en tramos.
    corte.bits.fill(0);
    let ys: std::vec::Vec<usize> = (0..alto).filter(|&y| centro.bits[y * palabras(ancho)..(y + 1) * palabras(ancho)].iter().any(|&w| w != 0)).collect();
    let mut n_tramos = 0;
    if let (Some(&y0), Some(&y1)) = (ys.first(), ys.last()) {
        let partes = (y1 - y0).div_ceil(paso).max(1);
        for i in 0..=partes {
            let y = y0 + (y1 - y0) * i / partes;
            for (x0, x1) in tramos(&centro, y) {
                corte.poner(x0, y, x1, y);
                n_tramos += 1;
            }
        }
    }
    // Las vueltas: el perímetro del centro.
    let mut borde = fila;
    borde.copiar(&centro);
    borde.achicar(1, &mut junto, &mut corrida);
    let mut perimetro = util;
    perimetro.copiar(&centro);
    perimetro.y_no(&borde);
    let lista_vueltas = vueltas(&perimetro);
    corte.o(&perimetro);
    corte.disco(r, true, &mut borde, &mut corrida, &mut junto);
    (lista, n_tramos, lista_vueltas)
}

/// Islas, figuras que se parten y la pasada final. Puntos de 0,1 mm.
/// 1) Un vaciado de 80 × 50 con una isla de Ø20 en el medio (queda material), plana de 10.
/// 2) Un ocho: dos círculos de Ø30 unidos por un cuello de 4 mm, plana de 10: el cuello no deja pasar
///    la herramienta y el centro se parte en dos. 3) La pasada final con la plana de 3 sobre lo que
///    quedó (el resto es una hoja más: material y_no corte).
#[test]
fn islas_figuras_que_se_parten_y_pasada_final() {
    let (ancho, alto) = (1000, 700);
    let n = palabras(ancho) * alto;
    let hoja = || std::vec![0u64; n];
    let (mut b_f, mut b_i, mut b_k, mut b_q, mut b_k2) = (hoja(), hoja(), hoja(), hoja(), hoja());
    let mut figura = Hoja::nueva(ancho, alto, &mut b_f).unwrap();
    let mut isla = Hoja::nueva(ancho, alto, &mut b_i).unwrap();
    let mut corte = Hoja::nueva(ancho, alto, &mut b_k).unwrap();
    let mut queda = Hoja::nueva(ancho, alto, &mut b_q).unwrap();
    let mut corte2 = Hoja::nueva(ancho, alto, &mut b_k2).unwrap();
    let informe = |nombre: &str, figura: &Hoja, corte: &Hoja, queda: &mut Hoja| {
        let mut de_mas = std::vec![0u64; n];
        let mut dm = Hoja::nueva(ancho, alto, &mut de_mas).unwrap();
        dm.copiar(corte);
        dm.y_no(figura);
        queda.copiar(figura);
        queda.y_no(corte);
        std::eprintln!("  {nombre}: de más {}, queda {:.2} mm²", dm.contar(), queda.contar() as f64 / 100.0);
        dm.contar()
    };

    // 1) La isla.
    figura.poner(100, 100, 899, 599);
    isla.poner_circulo(500, 350, 100);
    figura.y_no(&isla);
    let (p, t, v) = vaciar(&figura, &figura, 50, 90, &mut corte);
    std::eprintln!("isla: pedazos del centro {p:?}, tramos {t}, vueltas {v:?}");
    let mut b_pisa = hoja();
    let mut pisa = Hoja::nueva(ancho, alto, &mut b_pisa).unwrap();
    pisa.copiar(&corte);
    pisa.y(&isla);
    std::eprintln!("  la fresa pisa la isla: {} puntos", pisa.contar());
    assert_eq!(pisa.contar(), 0, "no toca la isla");
    assert_eq!(v.len(), 2, "una vuelta afuera y otra alrededor de la isla");
    assert_eq!(informe("con la de 10", &figura, &corte, &mut queda), 0);

    // 2) El ocho.
    figura.bits.fill(0);
    figura.poner_circulo(330, 350, 150);
    figura.poner_circulo(670, 350, 150);
    figura.poner(330, 330, 670, 369);
    let (p, t, v) = vaciar(&figura, &figura, 50, 90, &mut corte);
    std::eprintln!("ocho: pedazos del centro {p:?}, tramos {t}, vueltas {v:?}");
    assert_eq!(p.len(), 2, "el cuello parte el centro en dos");
    assert_eq!(informe("con la de 10", &figura, &corte, &mut queda), 0);
    std::eprintln!("  lo que queda, en pedazos: {:?}", pedazos(&queda));
    // Para ver el dibujo: un byte por punto (0 material de afuera, 1 cortado, 2 queda adentro).
    if let Ok(archivo) = std::env::var("LAB_DIBUJO") {
        let mut b: std::vec::Vec<u8> = std::vec::Vec::with_capacity(ancho * alto);
        for y in 0..alto {
            for x in 0..ancho {
                b.push(if corte.bit(x, y) { 1 } else if figura.bit(x, y) { 2 } else { 0 });
            }
        }
        std::fs::write(archivo, b).unwrap();
    }

    // 3) La pasada final con la de 3 sobre lo que quedó.
    let mut b_m = hoja();
    let mut material = Hoja::nueva(ancho, alto, &mut b_m).unwrap();
    material.copiar(&queda);
    // Limpiar el resto: achicar un punto y volver a ensanchar uno; el polvo del borde (motas de uno o
    // dos puntos, la escalera de los bits) no sobrevive; lo que tiene cuerpo vuelve igual.
    {
        let (mut c1, mut c2) = (hoja(), hoja());
        let mut copia = Hoja::nueva(ancho, alto, &mut c1).unwrap();
        let mut corrida = Hoja::nueva(ancho, alto, &mut c2).unwrap();
        material.achicar(1, &mut copia, &mut corrida);
        material.ensanchar(1, &mut copia, &mut corrida);
    }
    std::eprintln!("  el resto limpio, en pedazos: {:?} ({:.2} mm²)", pedazos(&material), material.contar() as f64 / 100.0);
    let (p, t, v) = vaciar(&figura, &material, 15, 27, &mut corte2);
    std::eprintln!("pasada final con la de 3: pedazos {p:?}, tramos {t}, vueltas {v:?}");
    corte2.o(&corte);
    assert_eq!(informe("con la de 10 y la de 3", &figura, &corte2, &mut queda), 0);
    std::eprintln!("  lo que queda al final, en pedazos: {:?}", pedazos(&queda));
    assert_eq!(v.len(), 1, "el cuello es un pedazo: una vuelta");
}

/// La vuelta de la pared: ¿por los cuadritos del tensor o con la figura del sketch? Vaciado de Ø300
/// con la plana de 12, un punto = 0,1 mm. A: el perímetro del centro seguido de punto en punto.
/// B: el círculo del sketch que recorre el centro de la fresa (radio 150 − 6). Se mide lo cortado de
/// más, lo que deja en la pared, cuánto se aparta del camino verdadero y qué le llega a la máquina.
#[test]
fn la_vuelta_por_cuadritos_o_por_el_sketch() {
    let (r, rt) = (1500usize, 60usize);
    let lado = 2 * r + 9;
    let c = lado / 2;
    let n = palabras(lado) * lado;
    let hoja = || std::vec![0u64; n];
    let (mut b1, mut b2, mut b3, mut b4, mut b5, mut b6, mut b7) = (hoja(), hoja(), hoja(), hoja(), hoja(), hoja(), hoja());
    let mut figura = Hoja::nueva(lado, lado, &mut b1).unwrap();
    let mut centro = Hoja::nueva(lado, lado, &mut b2).unwrap();
    let mut fila = Hoja::nueva(lado, lado, &mut b3).unwrap();
    let mut corrida = Hoja::nueva(lado, lado, &mut b4).unwrap();
    let mut junto = Hoja::nueva(lado, lado, &mut b5).unwrap();
    let mut corte = Hoja::nueva(lado, lado, &mut b6).unwrap();
    let mut aux = Hoja::nueva(lado, lado, &mut b7).unwrap();
    figura.poner_circulo(c, c, r);
    centro.copiar(&figura);
    centro.disco(rt, false, &mut fila, &mut corrida, &mut junto);
    // Lo que la vuelta tiene que limpiar: el anillo de la pared (de r − 2·rt a r); adentro lo hacen las filas.
    let mut pared = hoja();
    let mut pared = Hoja::nueva(lado, lado, &mut pared).unwrap();
    pared.copiar(&figura);
    aux.poner_circulo(c, c, r - 2 * rt);
    pared.y_no(&aux);
    let medir = |corte: &Hoja, figura: &Hoja, pared: &Hoja, aux: &mut Hoja| {
        aux.copiar(corte);
        aux.y_no(figura);
        let de_mas = aux.contar();
        aux.copiar(pared);
        aux.y_no(corte);
        (de_mas, aux.contar())
    };

    // A: por los cuadritos.
    aux.copiar(&centro);
    aux.achicar(1, &mut fila, &mut corrida);
    let mut perimetro = fila;
    perimetro.copiar(&centro);
    perimetro.y_no(&aux);
    let y0 = (0..lado).find(|&y| (0..lado).any(|x| perimetro.bit(x, y))).unwrap();
    let x0 = (0..lado).find(|&x| perimetro.bit(x, y0)).unwrap();
    let mut b_v = hoja();
    let mut visto = Hoja::nueva(lado, lado, &mut b_v).unwrap();
    let mut vertices = std::vec::Vec::new();
    let recorridos = perimetro.seguir(x0, y0, &mut visto, |x, y| vertices.push((x, y)));
    let rc = (r - rt) as f64;
    let dist = |x: f64, y: f64| (((x - c as f64).powi(2) + (y - c as f64).powi(2)).sqrt() - rc).abs();
    let (mut desvio, mut largo_min, mut giros45) = (0f64, f64::MAX, 0);
    for w in vertices.windows(3) {
        let (a, b, d) = (w[0], w[1], w[2]);
        let (ux, uy, vx, vy) = (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64, d.0 as f64 - b.0 as f64, d.1 as f64 - b.1 as f64);
        let giro = (ux * vy - uy * vx).atan2(ux * vx + uy * vy).abs().to_degrees();
        if giro > 40.0 {
            giros45 += 1;
        }
        largo_min = largo_min.min((ux * ux + uy * uy).sqrt());
    }
    for &(x, y) in &vertices {
        desvio = desvio.max(dist(x as f64, y as f64));
    }
    corte.bits.fill(0);
    corte.o(&visto);
    corte.disco(rt, true, &mut junto, &mut corrida, &mut aux);
    let (dm_a, q_a) = medir(&corte, &figura, &pared, &mut aux);

    // B: el círculo del sketch (radio r − rt). Lo que corta: los puntos a rt o menos del camino,
    // o sea el anillo de r − 2·rt a r, con la misma cuenta entera que el dibujo del círculo.
    corte.bits.fill(0);
    corte.poner_circulo(c, c, r);
    aux.bits.fill(0);
    aux.poner_circulo(c, c, r - 2 * rt - 1);
    corte.y_no(&aux);
    let (dm_b, q_b) = medir(&corte, &figura, &pared, &mut aux);
    // Si la máquina no hace arcos: tramos rectos con un error de cuerda de 0,001 mm (0,01 puntos).
    let tramos_b = (core::f64::consts::PI / (1.0 - 0.01 / rc).acos()).ceil();

    std::eprintln!(
        "A, por cuadritos: {recorridos} puntos, {} tramos (el más corto {:.2} mm), {giros45} golpes de 45° o más, se aparta hasta {:.3} mm; de más {dm_a}, deja en la pared {q_a} puntos ({:.2} mm²)",
        vertices.len() - 1, largo_min / 10.0, desvio / 10.0, q_a as f64 / 100.0
    );
    std::eprintln!(
        "B, el sketch: 1 arco (o {tramos_b} tramos con 0,001 mm de cuerda), 0 golpes, se aparta 0; de más {dm_b}, deja en la pared {q_b} puntos ({:.2} mm²)",
        q_b as f64 / 100.0
    );
    assert_eq!(dm_b, 0);
    assert_eq!(q_b, 0);
}

/// La finura: los cuadritos solo deciden (la forma del camino la da el sketch). Vaciado de 400 × 250
/// con una isla de Ø60 en el medio, plana de 12, paso 10,8; con cuadritos de 0,1, 0,25, 0,5, 1 y 2 mm.
/// El tensor da las filas (y dónde empieza y termina cada tramo); la vuelta de la pared y la de la
/// isla son las del sketch. El control es contra la geometría verdadera (en µm), no contra los
/// cuadritos: cuánto se mete la fresa donde no debe y cuánto queda (contado a 0,1 mm).
/// Además: dos vaciados de 100 × 100 separados por una pared de 2 mm, ¿son dos pedazos?
#[test]
fn la_finura_de_los_cuadritos() {
    // Geometría verdadera en µm.
    let (lx, ly, ri) = (400_000i64, 250_000i64, 30_000i64);
    let (icx, icy) = (lx / 2, ly / 2);
    for (rt, h) in [6000i64, 1500].into_iter().flat_map(|rt| [100i64, 250, 500, 1000, 2000].map(move |h| (rt, h))) {
        if rt % h != 0 {
            continue;
        }
        let paso = rt * 2 * 9 / 10;
        let inicio = std::time::Instant::now();
        let (ancho, alto) = ((lx / h) as usize, (ly / h) as usize);
        let n = palabras(ancho) * alto;
        let (mut b1, mut b2, mut b3, mut b4) = (std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n], std::vec![0u64; n]);
        let mut centro = Hoja::nueva(ancho, alto, &mut b1).unwrap();
        let mut fila = Hoja::nueva(ancho, alto, &mut b2).unwrap();
        let mut corrida = Hoja::nueva(ancho, alto, &mut b3).unwrap();
        let mut junto = Hoja::nueva(ancho, alto, &mut b4).unwrap();
        // La figura en cuadritos (el centro de cada cuadrito dentro de la figura).
        let centro_de = |i: usize| i as i64 * h + h / 2;
        for j in 0..alto {
            for i in 0..ancho {
                let (x, y) = (centro_de(i), centro_de(j));
                if (x - icx).pow(2) + (y - icy).pow(2) > ri * ri {
                    centro.poner(i, j, i, j);
                }
            }
        }
        // Prudente: un cuadrito más que el radio, para que ninguna fila llegue al límite dudoso (la
        // vuelta exacta del sketch limpia esa franja igual).
        centro.disco((rt / h) as usize + 1, false, &mut fila, &mut corrida, &mut junto);
        // Las filas, repartidas parejo y en tramos.
        let ys: std::vec::Vec<usize> = (0..alto).filter(|&j| (0..ancho).any(|i| centro.bit(i, j))).collect();
        let (y0, y1) = (ys[0], *ys.last().unwrap());
        let partes = ((centro_de(y1) - centro_de(y0)) as f64 / paso as f64).ceil() as usize;
        let mut segmentos = std::vec::Vec::new();
        for k in 0..=partes {
            let j = y0 + (y1 - y0) * k / partes;
            for (a, b) in tramos(&centro, j) {
                segmentos.push((centro_de(a), centro_de(b), centro_de(j)));
            }
        }
        let t = inicio.elapsed().as_secs_f64();
        // Cuánto se mete la fresa: el extremo de cada tramo contra el centro verdadero (la pared a rt,
        // la isla a ri + rt). Basta mirar los extremos y la fila entera contra la pared de arriba y abajo.
        let mut mete = 0i64;
        for &(xa, xb, y) in &segmentos {
            for x in [xa, xb] {
                mete = mete.max(rt - x).max(x - (lx - rt));
                let d = (((x - icx).pow(2) + (y - icy).pow(2)) as f64).sqrt() as i64;
                if (y - icy).abs() < ri + rt {
                    mete = mete.max(ri + rt - d);
                }
            }
            mete = mete.max(rt - y).max(y - (ly - rt));
        }
        // Lo que queda, contado a 0,1 mm: un punto se corta si está a rt o menos de un tramo, o de la
        // vuelta de la pared (el rectángulo a rt hacia adentro) o de la vuelta de la isla (círculo ri + rt).
        let mut queda = 0u64;
        let mut x = 50;
        while x < lx {
            let mut y = 50;
            while y < ly {
                let di = (((x - icx).pow(2) + (y - icy).pow(2)) as f64).sqrt();
                if di > ri as f64 {
                    let pared = {
                        let (dx, dy) = ((x - rt).min(lx - rt - x), (y - rt).min(ly - rt - y));
                        dx.min(dy) <= rt // dentro del anillo de la pared
                    };
                    let isla = (di - (ri + rt) as f64).abs() <= rt as f64;
                    let fila = segmentos.iter().any(|&(xa, xb, yf)| {
                        let dy = (y - yf).abs();
                        dy <= rt && {
                            let k = (((rt * rt - dy * dy) as f64).sqrt()) as i64;
                            x >= xa - k && x <= xb + k
                        }
                    });
                    if !(pared || isla || fila) {
                        queda += 1;
                    }
                }
                y += 100;
            }
            x += 100;
        }
        // La pared de 2 mm entre dos vaciados de 100 × 100.
        let (aw, ah) = ((202_000 / h) as usize + 2, (100_000 / h) as usize + 2);
        let mut bp = std::vec![0u64; palabras(aw) * ah];
        let mut dos = Hoja::nueva(aw, ah, &mut bp).unwrap();
        for j in 0..ah {
            for i in 0..aw {
                let (x, y) = (centro_de(i) - h, centro_de(j) - h);
                if (0..100_000).contains(&y) && ((0..100_000).contains(&x) || (102_000..202_000).contains(&x)) {
                    dos.poner(i, j, i, j);
                }
            }
        }
        std::eprintln!(
            "fresa {:2}: cuadrito {:.2} mm: hoja {:7.1} KB, {t:.3} s; {} filas en {} tramos; la fresa se mete {:.3} mm; queda {:.2} mm²; pared de 2 mm: {} pedazos",
            rt / 500, h as f64 / 1000.0, (n * 8) as f64 / 1024.0, partes + 1, segmentos.len(), mete.max(0) as f64 / 1000.0, queda as f64 / 100.0, pedazos(&dos).len()
        );
        assert!(mete <= 0, "la fresa no se mete donde no debe");
        assert_eq!(pedazos(&dos).len(), 2);
        if h * 6 <= rt {
            assert_eq!(queda, 0, "con un cuadrito de hasta un sexto del radio no queda nada");
        }
    }
}

/// Todo junto en el tensor, sin listas (`capa.rs`, no_std): un lateral de 600 × 400 a 0,25 mm, el set
/// del taller, capas de arriba (vaciado rectangular, vaciado redondo grande, cazoletas, ranura) y dos
/// mal hechas. Se revisa cada capa, se hacen las buenas y se controla: las filas con su disco no
/// salen de la figura, y filas + la franja de la pared (la vuelta del sketch) la cubren entera.
#[test]
fn el_tensor_junta_todo() {
    use crate::capa::*;
    let (ancho, alto) = (2400usize, 1600usize);
    let mecha = |numero, d: usize, largo: usize| Herramienta { numero, tipo: Tipo::Mecha, diametro: d * 4, largo_util: largo * 4 };
    let plana = |numero, d: usize, largo: usize| Herramienta { numero, tipo: Tipo::Plana, diametro: d * 4, largo_util: largo * 4 };
    let setup = [
        mecha(1, 8, 35), mecha(2, 35, 15), plana(3, 3, 12), plana(4, 5, 15), plana(5, 8, 20),
        plana(6, 10, 25), plana(7, 12, 30), plana(8, 15, 30), plana(9, 20, 35), plana(10, 22, 35),
    ];
    let capas = [
        Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Rect { x0: 400, y0: 400, x1: 1199, y1: 1199 }, 40),
        Capa::una(Cara::Arriba, Hacer::Vaciado, 9, Figura::Circulo { cx: 1800, cy: 800, r: 600 }, 32),
        Capa::una(Cara::Arriba, Hacer::Perforado, 2, Figura::Circulo { cx: 200, cy: 90, r: 70 }, 52),
        Capa::una(Cara::Arriba, Hacer::Perforado, 2, Figura::Circulo { cx: 2200, cy: 90, r: 70 }, 52),
        Capa::una(Cara::Arriba, Hacer::Ranura, 6, Figura::Linea { x0: 0, y0: 1520, x1: 2399, y1: 1520 }, 32),
        Capa::una(Cara::CantoX0, Hacer::Perforado, 1, Figura::Circulo { cx: 200, cy: 36, r: 16 }, 120),
        // Mal hechas.
        Capa::una(Cara::Arriba, Hacer::Vaciado, 10, Figura::Rect { x0: 100, y0: 300, x1: 159, y1: 700 }, 20),
        Capa::una(Cara::CantoX0, Hacer::Perforado, 1, Figura::Circulo { cx: 600, cy: 36, r: 16 }, 160),
    ];
    let n = palabras(ancho) * alto;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..10).map(|_| std::vec![0u64; n]).collect();
    let mut it = b.iter_mut();
    let mut tomar = || Hoja::nueva(ancho, alto, it.next().unwrap()).unwrap();
    let mut figura = tomar();
    let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
    let (mut corte, mut aux, mut w) = (tomar(), tomar(), tomar());
    let inicio = std::time::Instant::now();
    let mut t_hacer = 0.0;
    for capa in &capas {
        let h = match capa.revisar(&setup) {
            Ok(h) => h,
            Err(r) => {
                std::eprintln!("rechazada {:?} {:?}: {r:?}", capa.hacer, capa.figura());
                continue;
            }
        };
        let (mut bajar, mut filas, mut vueltas, mut trazos) = (0, 0, 0, 0);
        corte.bits.fill(0);
        let t0 = std::time::Instant::now();
        let rt = h.diametro / 2;
        capa.hacer(h, &mut figura, &mut mesa, rt * 2 * 9 / 10, |p| match p {
            Paso::Bajar { .. } => bajar += 1,
            Paso::Fila { y, x0, x1, .. } => {
                filas += 1;
                corte.poner(x0, y, x1, y);
            }
            Paso::Vuelta(..) => vueltas += 1,
            Paso::Pedazo | Paso::Entrada { .. } | Paso::Nivel(_) | Paso::Empieza(..) | Paso::Saltito { .. } | Paso::Termina | Paso::Tallar { .. } | Paso::Orientar { .. } => {}
            Paso::Trazo(_) => trazos += 1,
        });
        t_hacer += t0.elapsed().as_secs_f64();
        if capa.hacer == Hacer::Vaciado {
            // Control: las filas con su disco no salen de la figura; filas + la franja de la pared cubren.
            let [a, bb, c, ..] = &mut mesa.h;
            corte.disco(rt, true, a, bb, c);
            aux.copiar(&corte);
            aux.y_no(&figura);
            let de_mas = aux.contar();
            w.copiar(&figura);
            w.disco(2 * rt, false, a, bb, c); // lo que la vuelta no alcanza
            aux.copiar(&w);
            aux.y_no(&corte);
            std::eprintln!(
                "vaciado {:?} con la de {} mm: {filas} filas, {vueltas} vuelta; de más {de_mas}; queda {:.2} mm²",
                capa.figura(), h.diametro / 4, aux.contar() as f64 / 16.0
            );
            assert_eq!(de_mas, 0);
        } else {
            std::eprintln!("{:?} {:?} con la herramienta {}: {bajar} bajadas, {trazos} trazos", capa.hacer, capa.cara, h.numero);
        }
    }
    std::eprintln!("todas las capas: {:.3} s (hacer: {t_hacer:.3} s)", inicio.elapsed().as_secs_f64());

    // La isla: un vaciado de 200 × 150 (se come) con un círculo de Ø60 que queda, con la de 12.
    let mut capa = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Rect { x0: 400, y0: 400, x1: 1199, y1: 999 }, 40);
    capa.figuras[1] = Some((Figura::Circulo { cx: 800, cy: 700, r: 120 }, Signo::Queda));
    let h = capa.revisar(&setup).unwrap();
    corte.bits.fill(0);
    let (mut filas, mut pedazos_, mut vueltas, mut fills_) = (0, 0, 0, 0);
    capa.hacer(h, &mut figura, &mut mesa, 43, |p| match p {
        Paso::Fila { y, x0, x1, .. } => {
            filas += 1;
            corte.poner(x0, y, x1, y);
        }
        Paso::Pedazo => pedazos_ += 1,
        Paso::Vuelta(_, Signo::Come) => vueltas += 1,
        Paso::Vuelta(_, Signo::Queda) => fills_ += 1,
        _ => {}
    });
    let [a, bb, c, ..] = &mut mesa.h;
    corte.disco(24, true, a, bb, c);
    w.bits.fill(0);
    w.poner_circulo(800, 700, 120);
    w.y(&corte);
    let pisa = w.contar();
    aux.copiar(&corte);
    aux.y_no(&figura);
    // Lo que queda sin comer: lo que ni las filas ni las vueltas (franja de 2 radios de la pared y
    // del fill, sacadas de la geometría) alcanzan.
    let mut queda = 0u64;
    for y in 400..=999usize {
        for x in 400..=1199usize {
            let d = (((x as f64 - 800.0).powi(2) + (y as f64 - 700.0).powi(2)).sqrt()) as f64;
            let en_fill = d <= 120.0;
            let franja_pared = x < 400 + 48 || x > 1199 - 48 || y < 400 + 48 || y > 999 - 48;
            let franja_fill = d <= 120.0 + 48.0;
            if !en_fill && !franja_pared && !franja_fill && !corte.bit(x, y) {
                queda += 1;
            }
        }
    }
    std::eprintln!("isla (el círculo queda): {pedazos_} pedazo, {filas} filas, {vueltas} vuelta de la pared, {fills_} vuelta del que queda; de más {}, pisa lo que queda {pisa}, queda {:.2} mm²", aux.contar(), queda as f64 / 16.0);
    assert_eq!((pedazos_, vueltas, fills_, aux.contar(), pisa, queda), (1, 1, 1, 0, 0, 0));

    // El ocho: dos pedazos.
    figura.bits.fill(0);
    figura.poner_circulo(600, 700, 200);
    figura.poner_circulo(1100, 700, 200);
    figura.poner(600, 690, 1100, 709);
    let mut pedazos_ = 0;
    vaciar(&figura, 24, 43, &mut mesa, |p| if p == Paso::Pedazo { pedazos_ += 1 });
    std::eprintln!("ocho: {pedazos_} pedazos");
    assert_eq!(pedazos_, 2);
}

/// Extrusión − o +: la misma figura, del mismo tamaño, se come (desbaste) o queda (relieve). Las
/// figuras se aplican en orden. Un punto = 0,25 mm; plana de 12 (radio 24 puntos).
/// 1) Desbaste: un círculo − de Ø60. 2) Relieve: un rectángulo − y el mismo círculo +.
/// 3) Anillo: rectángulo −, círculo + de Ø100, círculo − de Ø40. En los tres, el círculo de Ø60 (o
/// los del anillo) queda del tamaño del dibujo: lo cortado y lo que queda se comparan con el dibujo.
#[test]
fn la_misma_figura_se_come_o_queda() {
    use crate::capa::*;
    let (ancho, alto) = (1200usize, 1000usize);
    let setup = [Herramienta { numero: 7, tipo: Tipo::Plana, diametro: 48, largo_util: 120 }];
    let n = palabras(ancho) * alto;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..9).map(|_| std::vec![0u64; n]).collect();
    let mut it = b.iter_mut();
    let mut tomar = || Hoja::nueva(ancho, alto, it.next().unwrap()).unwrap();
    let mut figura = tomar();
    let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
    let (mut corte, mut dibujo, mut aux) = (tomar(), tomar(), tomar());
    let rect = Figura::Rect { x0: 100, y0: 100, x1: 1099, y1: 899 };
    let c60 = Figura::Circulo { cx: 600, cy: 500, r: 120 };
    let c100 = Figura::Circulo { cx: 600, cy: 500, r: 200 };
    let c40 = Figura::Circulo { cx: 600, cy: 500, r: 80 };
    let casos: [(&str, &[(Figura, Signo)]); 3] = [
        ("desbaste (círculo −)", &[(c60, Signo::Come)]),
        ("relieve (rectángulo −, círculo +)", &[(rect, Signo::Come), (c60, Signo::Queda)]),
        ("anillo (rectángulo −, Ø100 +, Ø40 −)", &[(rect, Signo::Come), (c100, Signo::Queda), (c40, Signo::Come)]),
    ];
    for (nombre, figs) in casos {
        let mut capa = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, figs[0].0, 40);
        for (k, &f) in figs.iter().enumerate() {
            capa.figuras[k] = Some(f);
        }
        let h = capa.revisar(&setup).unwrap();
        corte.bits.fill(0);
        let (mut filas, mut vueltas) = (0, std::vec::Vec::new());
        capa.hacer(h, &mut figura, &mut mesa, 43, |p| match p {
            Paso::Fila { y, x0, x1, .. } => {
                filas += 1;
                corte.poner(x0, y, x1, y);
            }
            Paso::Vuelta(f, s) => vueltas.push((f, s)),
            _ => {}
        });
        // Lo que corta: las filas con su disco, más cada vuelta exacta (la franja de un diámetro del
        // lado que corresponde: por dentro si se come, por fuera si queda), dentro de lo que se come.
        {
            let [a, bb, c, ..] = &mut mesa.h;
            corte.disco(24, true, a, bb, c);
        }
        for &(f, s) in &vueltas {
            aux.bits.fill(0);
            dibujar(&mut aux, f, &[]);
            let [a, bb, c, d, _] = &mut mesa.h;
            d.copiar(&aux);
            if s == Signo::Come {
                d.disco(48, false, a, bb, c);
                aux.y_no(d); // la franja por dentro
            } else {
                d.disco(48, true, a, bb, c);
                d.y_no(&aux);
                aux.copiar(d); // la franja por fuera
            }
            aux.y(&figura);
            corte.o(&aux);
        }
        // El dibujo: lo que se come según las figuras, a mano.
        dibujo.bits.fill(0);
        for &(f, s) in figs {
            aux.bits.fill(0);
            dibujar(&mut aux, f, &[]);
            if s == Signo::Come { dibujo.o(&aux) } else { dibujo.y_no(&aux) }
        }
        aux.copiar(&corte);
        aux.y_no(&dibujo);
        let de_mas = aux.contar();
        aux.copiar(&dibujo);
        aux.y_no(&corte);
        let queda = aux.contar();
        std::eprintln!("{nombre}: {filas} filas, vueltas {:?}; corta de más {de_mas}, deja sin comer {queda} puntos", vueltas.iter().map(|v| v.1).collect::<std::vec::Vec<_>>());
        assert_eq!((de_mas, queda), (0, 0), "{nombre}");
    }
}

/// El relieve en grises: la imagen dice cuánto se come en cada punto (0 a 10 mm). Un punto = 0,25 mm
/// (100 × 100 mm); cada hoja mide `hz` µm en Z. La columna de cada punto es su gris; la hoja z es «lo
/// que se come a z o más». Tallado con una fresa cónica fina (punta de 0,5 mm, 10° por lado), en
/// filas cada 0,25 mm. Hasta dónde baja la punta sin comerse los costados: la cónica de costado es un
/// triángulo de punta chata (se dibuja una vez): los puntos a los que la herramienta queda menos de
/// m + 1 hojas más arriba que su punta tienen que comerse a z − m o más; en la hoja z la punta va
/// donde la hoja z − m, achicada con ese disco (radio al cuadrado, sin redondear), lo deja, para cada
/// m donde el disco cambia (si no cambia, manda el m más chico).
fn relieve(hz: i64) -> (f64, f64, f64, f64, usize, f64, std::vec::Vec<usize>, std::vec::Vec<usize>, std::vec::Vec<i64>) {
    use crate::capa::*;
    // La cónica: punta de 0,5 mm (radio 250 µm), 10° por lado (tan 10° ≈ 0,1763).
    let (lado, hxy, rpunta, tan) = (400usize, 250i64, 250i64, 0.1763f64);
    let rb = rpunta + (10_000.0 * tan) as i64; // el radio a 10 mm de altura
    let fondo = (10_000 / hz) as usize;
    let mut gris = std::vec![0usize; lado * lado];
    for y in 0..lado {
        for x in 0..lado {
            let (dx, dy) = (x as f64 - 200.0, y as f64 - 200.0);
            let r = (dx * dx + dy * dy).sqrt();
            let mut d = if r < 160.0 { 10_000.0 * (1.0 - (r / 160.0).powi(2)) } else { 0.0 };
            if (70.0..=90.0).contains(&r) {
                d -= 4_000.0;
            }
            if (300..360).contains(&x) && (40..120).contains(&y) {
                d = 3_000.0;
            }
            gris[y * lado + x] = (d.max(0.0) / hz as f64).round() as usize;
        }
    }
    let n = palabras(lado) * lado;
    let hoja = || std::vec![0u64; n];
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..fondo + 1 + 8).map(|_| hoja()).collect();
    let (pila, resto) = b.split_at_mut(fondo + 1);
    let mut hojas: std::vec::Vec<Hoja> = pila.iter_mut().map(|v| Hoja::nueva(lado, lado, v).unwrap()).collect();
    for z in 0..=fondo {
        for y in 0..lado {
            for x in 0..lado {
                if gris[y * lado + x] >= z {
                    hojas[z].poner(x, y, x, y);
                }
            }
        }
    }
    let mut it = resto.iter_mut();
    let mut tomar = || Hoja::nueva(lado, lado, it.next().unwrap()).unwrap();
    let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
    let (mut permitido, mut aux, mut puede) = (tomar(), tomar(), tomar());

    // La cónica de costado, una vez: qué tan arriba de la punta queda (µm) a s puntos² del centro.
    let altura = |s: i64| -> Option<i64> {
        let d = (s as f64).sqrt() * hxy as f64;
        (d <= rb as f64).then(|| if d <= rpunta as f64 { 0 } else { ((d - rpunta as f64) / tan).ceil() as i64 })
    };
    // Prudente por un punto: entre dos puntos de la fila la punta pasa por el medio, a menos de un
    // punto de los dos; la cónica se mira como si cada punto estuviera uno más cerca.
    let altura_prudente = |s: i64| -> Option<i64> {
        let d = ((s as f64).sqrt() - 1.0).max(0.0) * hxy as f64;
        (d <= rb as f64).then(|| if d <= rpunta as f64 { 0 } else { ((d - rpunta as f64) / tan).ceil() as i64 })
    };
    // Para cada m: el mayor s con altura < (m + 1)·hz (el disco de los puntos que exigen z − m).
    let mmax = fondo;
    let discos: std::vec::Vec<usize> = (0..=mmax)
        .map(|m| (0i64..).take_while(|&s| altura_prudente(s).is_some_and(|h| h < (m as i64 + 1) * hz)).last().unwrap_or(0) as usize)
        .collect();
    let t1 = std::time::Instant::now();
    let mut punta = std::vec![0usize; lado * lado];
    for z in 1..=fondo {
        permitido.copiar(&hojas[z]);
        let [a, bb, c, ..] = &mut mesa.h;
        permitido.disco_cuadrado(discos[0], false, a, bb, c);
        for m in 1..=mmax.min(z) {
            if discos[m] == discos[m - 1] {
                continue;
            }
            aux.copiar(&hojas[z - m]);
            aux.disco_cuadrado(discos[m], false, a, bb, c);
            permitido.y(&aux);
        }
        if z > 1 {
            permitido.y(&puede);
        }
        puede.copiar(&permitido);
        for y in 0..lado {
            for x in 0..lado {
                if permitido.bit(x, y) {
                    punta[y * lado + x] = z;
                }
            }
        }
    }
    let t_acabado = t1.elapsed().as_secs_f64();
    let mut puntos_fila = 0;
    for y in 0..lado {
        let mut antes: Option<(usize, isize)> = None;
        for x in 0..lado {
            let t = punta[y * lado + x];
            let pendiente = antes.map(|(t0, _)| t as isize - t0 as isize).unwrap_or(0);
            if antes.is_none_or(|(_, p)| p != pendiente) {
                puntos_fila += 1;
            }
            antes = Some((t, pendiente));
        }
    }
    // Control contra la imagen, en µm: lo que come la bola desde cada punto de las filas.
    let r = (rb / hxy) as isize + 1;
    let mut comido = std::vec![0i64; lado * lado];
    for y in 0..lado {
        for x in 0..lado {
            let t = punta[y * lado + x] as i64 * hz;
            for dy in -r..=r {
                for dx in -r..=r {
                    let (qx, qy) = (x as isize + dx, y as isize + dy);
                    if let (Some(h), true) = (altura((dx * dx + dy * dy) as i64), qx >= 0 && qy >= 0 && (qx as usize) < lado && (qy as usize) < lado) {
                        let i = qy as usize * lado + qx as usize;
                        comido[i] = comido[i].max(t - h);
                    }
                }
            }
        }
    }
    let mut pared = std::vec![false; lado * lado];
    let salto = 250 / hz as isize; // más de 0,25 mm entre vecinos
    for y in 1..lado {
        for x in 1..lado {
            let g = gris[y * lado + x] as isize;
            if (g - gris[y * lado + x - 1] as isize).abs() > salto || (g - gris[(y - 1) * lado + x] as isize).abs() > salto {
                for yy in y.saturating_sub(16)..(y + 16).min(lado) {
                    for xx in x.saturating_sub(16)..(x + 16).min(lado) {
                        pared[yy * lado + xx] = true;
                    }
                }
            }
        }
    }
    let (mut de_mas, mut deja_max, mut liso_max, mut cuña) = (i64::MIN, 0i64, 0i64, 0usize);
    for i in 0..lado * lado {
        let d = gris[i] as i64 * hz;
        de_mas = de_mas.max(comido[i] - d);
        let deja = d - comido[i].max(0);
        deja_max = deja_max.max(deja);
        cuña += (deja > 500) as usize;
        if !pared[i] {
            liso_max = liso_max.max(deja);
        }
    }
    let mb = (fondo + 1 + 8) * n * 8;
    std::eprintln!(
        "hojas de {:.2} mm ({fondo}): acabado {t_acabado:.3} s, {:.1} MB; {puntos_fila} puntos donde cambia la pendiente; la cónica se mete de más {:.3} mm; deja en lo liso hasta {:.3} mm; al pie de las paredes hasta {:.2} mm, en {:.1} mm² (más de 0,5 mm)",
        hz as f64 / 1000.0, mb as f64 / 1e6, de_mas.max(0) as f64 / 1000.0, liso_max as f64 / 1000.0, deja_max as f64 / 1000.0, cuña as f64 / 16.0
    );
    (de_mas as f64 / 1000.0, liso_max as f64 / 1000.0, deja_max as f64 / 1000.0, t_acabado, puntos_fila, mb as f64 / 1e6, punta, gris, comido)
}

#[test]
fn el_relieve_en_grises() {
    for hz in [250, 50] {
        let (de_mas, liso, ..) = relieve(hz);
        assert!(de_mas <= 0.0, "la cónica no se mete de más");
        // A lo sumo una hoja, o el punto de prudencia de la cónica (0,25 mm), lo que sea más.
        assert!(liso <= hz.max(250) as f64 / 1000.0 + 0.0005, "en lo liso deja a lo sumo una hoja o un punto");
    }
}

/// El tallado con la cónica inclinada (5 ejes). La cónica inclinada es una pila de discos corridos:
/// a la altura h sobre la punta, el disco está corrido h·tan θ hacia la inclinación. En la hoja z, la
/// punta va donde, para cada franja m de alturas, la hoja z − m achicada con el disco de esa franja
/// (prudente: el círculo que contiene al óvalo del corte, más medio corrimiento de la franja) y corrida
/// hacia atrás lo deja. Mismo relieve que `el_relieve_en_grises` (hojas de 0,25 mm). Se compara la
/// cónica derecha con cuatro pasadas inclinadas 10° (+x, −x, +y, −y). El control es contra la forma
/// verdadera de la herramienta: para «se mete de más», el círculo que contiene al corte; para «deja»,
/// el que queda adentro (así el control no se engaña a favor).
#[test]
fn el_tallado_inclinado() {
    let (lado, hxy, hz, rp, tan_a) = (400usize, 250i64, 250i64, 250f64, 0.1763f64);
    let fondo = (10_000 / hz) as usize;
    let mut gris = std::vec![0usize; lado * lado];
    for y in 0..lado {
        for x in 0..lado {
            let (dx, dy) = (x as f64 - 200.0, y as f64 - 200.0);
            let r = (dx * dx + dy * dy).sqrt();
            let mut d = if r < 160.0 { 10_000.0 * (1.0 - (r / 160.0).powi(2)) } else { 0.0 };
            if (70.0..=90.0).contains(&r) {
                d -= 4_000.0;
            }
            if (300..360).contains(&x) && (40..120).contains(&y) {
                d = 3_000.0;
            }
            gris[y * lado + x] = (d.max(0.0) / hz as f64).round() as usize;
        }
    }
    let n = palabras(lado) * lado;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..fondo + 1 + 8).map(|_| std::vec![0u64; n]).collect();
    let (pila, resto) = b.split_at_mut(fondo + 1);
    let mut hojas: std::vec::Vec<Hoja> = pila.iter_mut().map(|v| Hoja::nueva(lado, lado, v).unwrap()).collect();
    for z in 0..=fondo {
        for y in 0..lado {
            for x in 0..lado {
                if gris[y * lado + x] >= z {
                    hojas[z].poner(x, y, x, y);
                }
            }
        }
    }
    let mut it = resto.iter_mut();
    let mut tomar = || Hoja::nueva(lado, lado, it.next().unwrap()).unwrap();
    let (mut a, mut bb, mut c) = (tomar(), tomar(), tomar());
    let (mut permitido, mut aux, mut puede, mut corrida) = (tomar(), tomar(), tomar(), tomar());

    // Una pasada con la inclinación (ux, uy) y θ: hasta dónde baja la punta en cada punto, y lo que
    // come (con el círculo grande y con el chico).
    let mut pasada = |ux: f64, uy: f64, tan_t: f64| -> (std::vec::Vec<i64>, std::vec::Vec<i64>, f64, std::vec::Vec<usize>) {
        let cos_t = 1.0 / (1.0 + tan_t * tan_t).sqrt();
        let t0 = std::time::Instant::now();
        let mut punta = std::vec![0usize; lado * lado];
        // Las franjas, dibujadas una vez: radio al cuadrado (en puntos²) y corrimiento (en puntos).
        // Prudente lo justo: al radio se le suma medio corrimiento de la franja y lo que el redondeo del
        // corrimiento a cuadritos enteros movió de verdad.
        let franja = |m: usize| -> (usize, isize, isize) {
            let h = (m + 1) as f64 * hz as f64;
            let corre = (m as f64 + 0.5) * hz as f64 * tan_t / hxy as f64;
            let (cx, cy) = (corre * ux, corre * uy);
            let (sx, sy) = (cx.round(), cy.round());
            let redondeo = ((cx - sx).powi(2) + (cy - sy).powi(2)).sqrt() * hxy as f64;
            // Y un punto más: entre dos puntos de la fila la punta pasa a menos de un punto del más hondo.
            let radio = (rp + h / cos_t * tan_a) / cos_t + 0.5 * hz as f64 * tan_t + redondeo + hxy as f64;
            (((radio / hxy as f64).powi(2)) as usize, sx as isize, sy as isize)
        };
        for z in 1..=fondo {
            permitido.copiar(&hojas[z]);
            permitido.disco_cuadrado(((rp / hxy as f64 + 1.0).powi(2)) as usize, false, &mut a, &mut bb, &mut c);
            for m in 0..fondo.min(z) {
                let (r2, sx, sy) = franja(m);
                aux.copiar(&hojas[z - m]);
                aux.disco_cuadrado(r2, false, &mut a, &mut bb, &mut c);
                corrida.correr_desde(&aux, -sx, -sy);
                permitido.y(&corrida);
            }
            if z > 1 {
                permitido.y(&puede);
            }
            puede.copiar(&permitido);
            for y in 0..lado {
                for x in 0..lado {
                    if permitido.bit(x, y) {
                        punta[y * lado + x] = z;
                    }
                }
            }
        }
        let t = t0.elapsed().as_secs_f64();
        // La herramienta verdadera, de costado: a la altura h, el centro corrido u·h·tan θ; radio
        // a + b·h (grande: el círculo que contiene al óvalo; chico: el que queda adentro).
        let menor_h = |vx: f64, vy: f64, a: f64, b: f64| menor_h_inclinada(vx, vy, a, b, tan_t, ux, uy);
        let alcance = 10 + (10_000.0 * tan_t / hxy as f64) as isize;
        let (mut grande, mut chico) = (std::vec![i64::MIN; lado * lado], std::vec![i64::MIN; lado * lado]);
        for y in 0..lado {
            for x in 0..lado {
                let t = (punta[y * lado + x] as i64 * hz) as f64;
                for dy in -alcance..=alcance {
                    for dx in -alcance..=alcance {
                        let (qx, qy) = (x as isize + dx, y as isize + dy);
                        if qx < 0 || qy < 0 || qx as usize >= lado || qy as usize >= lado {
                            continue;
                        }
                        let (vx, vy) = (dx as f64 * hxy as f64, dy as f64 * hxy as f64);
                        let i = qy as usize * lado + qx as usize;
                        if let Some(h) = menor_h(vx, vy, rp / cos_t, tan_a / (cos_t * cos_t)) {
                            grande[i] = grande[i].max((t - h) as i64);
                        }
                        if let Some(h) = menor_h(vx, vy, rp, tan_a / cos_t) {
                            chico[i] = chico[i].max((t - h) as i64);
                        }
                    }
                }
            }
        }
        (grande, chico, t, punta)
    };
    let medir = |grande: &[i64], chico: &[i64]| {
        let (mut de_mas, mut deja_max, mut cuña) = (i64::MIN, 0i64, 0usize);
        for i in 0..lado * lado {
            let d = gris[i] as i64 * hz;
            de_mas = de_mas.max(grande[i] - d);
            let deja = d - chico[i].max(0);
            deja_max = deja_max.max(deja);
            cuña += (deja > 500) as usize;
        }
        (de_mas.max(0), deja_max, cuña)
    };
    let donde = |nombre: &str, ch: &[i64]| {
    // ¿Dónde queda? Por distancia a la pared (puntos pegados a un salto de más de una hoja) y por
    // hacia dónde mira la pared.
    let mut por_distancia = [0usize; 6];
    let mut por_lado = [0usize; 8];
    for y in 1..lado - 1 {
        for x in 1..lado - 1 {
            let i = y * lado + x;
            if gris[i] as i64 * hz - ch[i].max(0) <= 500 {
                continue;
            }
            let mut dist = 5;
            'busca: for d in 1..=4isize {
                for (ddx, ddy) in [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, d), (d, -d), (-d, -d)] {
                    let (qx, qy) = (x as isize + ddx, y as isize + ddy);
                    if qx >= 0 && qy >= 0 && (qx as usize) < lado && (qy as usize) < lado && (gris[qy as usize * lado + qx as usize] as isize) < gris[i] as isize - 1 {
                        dist = d as usize;
                        break 'busca;
                    }
                }
            }
            por_distancia[dist] += 1;
            // Hacia dónde está la pared más alta (el vecino más alto a 2 puntos).
            let mut mejor = (0isize, 0usize);
            for (k, (ddx, ddy)) in [(2, 0), (2, 2), (0, 2), (-2, 2), (-2, 0), (-2, -2), (0, -2), (2, -2)].iter().enumerate() {
                let (qx, qy) = (x as isize + ddx, y as isize + ddy);
                if qx >= 0 && qy >= 0 && (qx as usize) < lado && (qy as usize) < lado {
                    let alto = gris[i] as isize - gris[qy as usize * lado + qx as usize] as isize;
                    if alto > mejor.0 {
                        mejor = (alto, k);
                    }
                }
            }
            por_lado[mejor.1] += 1;
        }
    }
    std::eprintln!("{nombre}: lo que queda (más de 0,5 mm), por distancia a la pared en puntos [-, 1, 2, 3, 4, más]: {por_distancia:?}");
    std::eprintln!("{nombre}: por hacia dónde está la pared [+x, +x+y, +y, −x+y, −x, −x−y, −y, +x−y]: {por_lado:?}");
    };
    let (g, ch, t, _) = pasada(0.0, 0.0, 0.0);
    let (dm, deja, cuña) = medir(&g, &ch);
    std::eprintln!("cónica derecha: {t:.2} s; se mete de más {:.3} mm; al pie de las paredes deja hasta {:.2} mm, en {:.1} mm² (más de 0,5 mm)", dm as f64 / 1000.0, deja as f64 / 1000.0, cuña as f64 / 16.0);
    assert_eq!(dm, 0);
    donde("derecha", &ch);
    let (mut g4, mut ch4) = (std::vec![i64::MIN; lado * lado], std::vec![i64::MIN; lado * lado]);
    let tan_t = 0.1763;
    let mut puntas = std::vec::Vec::new();
    for (ux, uy, nombre) in [(0.0, 1.0, "+y"), (-1.0, 0.0, "−x"), (1.0, 0.0, "+x"), (0.0, -1.0, "−y")] {
        let (g, ch, t, punta) = pasada(ux, uy, tan_t);
        puntas.push((ux, uy, punta, g.clone()));
        let (dm, deja, cuña) = medir(&g, &ch);
        std::eprintln!("inclinada 10° hacia {nombre}: {t:.2} s; se mete de más {:.3} mm; deja hasta {:.2} mm, en {:.1} mm²", dm as f64 / 1000.0, deja as f64 / 1000.0, cuña as f64 / 16.0);
        assert_eq!(dm, 0, "inclinada hacia {nombre}: no se mete de más");
        for i in 0..lado * lado {
            g4[i] = g4[i].max(g[i]);
            ch4[i] = ch4[i].max(ch[i]);
        }
    }
    let (dm, deja, cuña) = medir(&g4, &ch4);
    std::eprintln!("las cuatro inclinadas juntas: se mete de más {:.3} mm; deja hasta {:.2} mm, en {:.1} mm²", dm as f64 / 1000.0, deja as f64 / 1000.0, cuña as f64 / 16.0);
    donde("las cuatro", &ch4);
    assert_eq!(dm, 0);

    // En código G, 5 ejes: la punta (X Y Z) y hacia dónde se inclina la herramienta (A cuánto, C hacia
    // dónde se va el mango); el control resuelve sus ejes. Una pasada por inclinación, filas en
    // zigzag con una línea donde cambia la pendiente. El lector de LINCAT lo lee (A y C quedan en
    // cada movimiento) y la cónica inclinada se simula sobre el programa, en su lugar exacto, cada
    // medio punto (también entre dos puntos de la hoja), con el círculo que contiene al corte.
    use crate::capa::Paso;
    use crate::salida::Escritor;
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, TipoMovimiento};
    use motor::q64::{Punto3, Q64};
    let q = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
    let mut texto = std::vec![0u8; 16 << 20];
    let mut e = Escritor::nuevo(&mut texto, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(1500), Q64::de_entero(300));
    e.cabecera().unwrap();
    e.herramienta(3, 0, 0).unwrap();
    let mut lleno = false;
    for (ux, uy, punta, _) in &puntas {
        let c = (uy.atan2(*ux).to_degrees().round() as i32).rem_euclid(360);
        lleno |= e.paso(Paso::Orientar { a: 10, c }).is_err();
        for y in 0..lado {
            let xs: std::vec::Vec<usize> = if y % 2 == 0 { (0..lado).collect() } else { (0..lado).rev().collect() };
            let z = |x: usize| punta[y * lado + x] as isize;
            for (i, &x) in xs.iter().enumerate() {
                if i == 0 || i + 1 == xs.len() || z(xs[i + 1]) - z(x) != z(x) - z(xs[i - 1]) {
                    lleno |= e.paso(Paso::Tallar { x, y, z_um: punta[y * lado + x] * hz as usize, fila_nueva: i == 0 }).is_err();
                }
            }
        }
    }
    e.fin().unwrap();
    assert!(!lleno);
    let programa = e.texto().to_vec();
    let lineas = programa.iter().filter(|&&b| b == b'\n').count();
    let t1 = std::time::Instant::now();
    let mut comido = std::vec![i64::MIN; lado * lado];
    let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
    let mut sin_giro = 0;
    let mut marcar = |m: &codigo_g::trayectoria::Movimiento| {
        if m.tipo == TipoMovimiento::Rapido || q(m.tramo.inicio().z).min(q(m.tramo.fin().z)) > 0.0 {
            return;
        }
        let (Some(ga), Some(gc)) = (m.ejes_aux[0], m.ejes_aux[2]) else {
            sin_giro += 1;
            return;
        };
        let (tan_t, cr) = (q(ga).to_radians().tan(), q(gc).to_radians());
        let (ux, uy) = (cr.cos(), cr.sin());
        let cos_t = 1.0 / (1.0 + tan_t * tan_t).sqrt();
        let alcance = 10 + (10_000.0 * tan_t / hxy as f64) as isize;
        let (i0, f0) = (m.tramo.inicio(), m.tramo.fin());
        let plano = (q(f0.x) - q(i0.x)).abs().max((q(f0.y) - q(i0.y)).abs()) * 4.0;
        let pasos = ((plano.round() as usize) * 2).max(1);
        for k in 0..=pasos {
            let p = m.tramo.evaluar(Q64::de_fraccion(k as i64, pasos as i64));
            let (fx, fy, t) = (q(p.x) * 4.0, q(p.y) * 4.0, -q(p.z) * 1000.0);
            let (x, y) = (fx.round() as isize, fy.round() as isize);
            for dy in -alcance..=alcance {
                for dx in -alcance..=alcance {
                    let (qx, qy) = (x + dx, y + dy);
                    if qx < 0 || qy < 0 || qx as usize >= lado || qy as usize >= lado {
                        continue;
                    }
                    let (vx, vy) = ((qx as f64 - fx) * hxy as f64, (qy as f64 - fy) * hxy as f64);
                    if let Some(h) = menor_h_inclinada(vx, vy, rp / cos_t, tan_a / (cos_t * cos_t), tan_t, ux, uy) {
                        let i = qy as usize * lado + qx as usize;
                        comido[i] = comido[i].max((t - h) as i64);
                    }
                }
            }
        }
    };
    for linea in Lineas::nuevo(&programa) {
        if let Some(m) = interprete.procesar(&linea.unwrap()).unwrap() {
            marcar(&m);
            while let Some(m) = interprete.siguiente() {
                marcar(&m);
            }
        }
    }
    interprete.fin().unwrap();
    while let Some(m) = interprete.siguiente() {
        marcar(&m);
    }
    let t_sim = t1.elapsed().as_secs_f64();
    let (mut de_mas, mut menos) = (i64::MIN, 0usize);
    for i in 0..lado * lado {
        de_mas = de_mas.max(comido[i] - gris[i] as i64 * hz);
        menos += (comido[i] < g4[i] - 1) as usize;
    }
    std::eprintln!(
        "las cuatro inclinadas en código G (5 ejes): {lineas} líneas ({:.0} kB); movimientos sin A y C {sin_giro}; se mete de más {:.3} mm; come menos que los bits en {menos} puntos; simulación {t_sim:.1} s",
        programa.len() as f64 / 1000.0,
        de_mas.max(0) as f64 / 1000.0
    );
    if std::env::var_os("LAB_DIBUJO").is_some() {
        std::eprintln!("{}", std::string::String::from_utf8_lossy(&programa[..1200]));
    }
    assert_eq!((sin_giro, menos), (0, 0));
    assert!(de_mas <= 0);
}

/// La cónica inclinada de costado: a la altura h sobre la punta, el centro corrido u·h·k (k = tan θ)
/// y radio a + b·h. La menor h a la que la herramienta alcanza el punto a (vx, vy) de la punta (µm).
fn menor_h_inclinada(vx: f64, vy: f64, a: f64, b: f64, k: f64, ux: f64, uy: f64) -> Option<f64> {
    let (uv, vv) = (ux * vx + uy * vy, vx * vx + vy * vy);
    let cc = vv - a * a;
    if cc <= 0.0 {
        return Some(0.0);
    }
    let (aa, b2) = (k * k - b * b, -2.0 * (k * uv + a * b));
    let h = if aa.abs() < 1e-12 {
        (b2 < 0.0).then(|| -cc / b2)?
    } else {
        let disc = b2 * b2 - 4.0 * aa * cc;
        if disc < 0.0 {
            return None;
        }
        let (r1, r2) = ((-b2 - disc.sqrt()) / (2.0 * aa), (-b2 + disc.sqrt()) / (2.0 * aa));
        let (lo, hi) = (r1.min(r2), r1.max(r2));
        if aa > 0.0 { lo } else { hi }
    };
    (h >= 0.0 && h <= 10_000.0).then_some(h)
}

/// El recorte por fuera con puentes (pestañas): un círculo de Ø400 en placa de 18, fresa de 10, tres
/// puentes de 1 mm de alto y 5 mm de largo a 120°. Un punto = 0,25 mm. Solo dos hojas distintas: la de
/// arriba (hasta 17 mm, el anillo completo) y la del último milímetro (el anillo menos los puentes: lo
/// que queda, +). El camino: la figura del sketch con la herramienta por fuera; en la última pasada,
/// tres arcos y tres saltitos. Se controla que la pieza no se suelte, el tamaño de los puentes y que
/// la fresa no toque la pieza.
#[test]
fn el_recorte_con_puentes() {
    let (r, rt, largo) = (800usize, 20usize, 20usize); // Ø400, fresa de 10, puentes de 5 mm
    let lado = 2 * (r + 2 * rt) + 41;
    let c = lado / 2;
    let n = palabras(lado) * lado;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..12).map(|_| std::vec![0u64; n]).collect();
    let mut it = b.iter_mut();
    let mut tomar = || Hoja::nueva(lado, lado, it.next().unwrap()).unwrap();
    let (mut pieza, mut camino, mut corte_arriba, mut corte_abajo) = (tomar(), tomar(), tomar(), tomar());
    let (mut fila, mut corrida, mut junto, mut aux, mut material, mut uno) = (tomar(), tomar(), tomar(), tomar(), tomar(), tomar());
    let mut visto = tomar();
    pieza.poner_circulo(c, c, r);
    // El camino del centro de la fresa: la figura con la herramienta por fuera, del lado de afuera
    // (los puntos a más de r + rt y hasta r + rt + 1: así el disco de la fresa no llega a la pieza).
    camino.poner_circulo(c, c, r + rt + 1);
    aux.poner_circulo(c, c, r + rt);
    camino.y_no(&aux);
    // Arriba: el anillo completo.
    corte_arriba.copiar(&camino);
    corte_arriba.disco(rt, true, &mut fila, &mut corrida, &mut junto);
    // Abajo: el camino sin los tramos de los puentes (la fresa salta donde su disco tocaría el puente).
    corte_abajo.copiar(&camino);
    let puentes: std::vec::Vec<(usize, usize)> = (0..3)
        .map(|k| {
            let a = k as f64 * core::f64::consts::TAU / 3.0;
            ((c as f64 + (r + rt) as f64 * a.cos()).round() as usize, (c as f64 + (r + rt) as f64 * a.sin()).round() as usize)
        })
        .collect();
    for &(px, py) in &puentes {
        aux.bits.fill(0);
        aux.poner_circulo(px, py, largo / 2 + rt);
        corte_abajo.y_no(&aux);
    }
    // Los arcos del camino de abajo (cada pedazo es un arco entre dos saltitos).
    let mut arcos = 0;
    aux.copiar(&corte_abajo);
    while let Some((x, y)) = aux.primero() {
        aux.pedazo_desde(x, y, &mut uno);
        aux.y_no(&uno);
        arcos += 1;
    }
    corte_abajo.disco(rt, true, &mut fila, &mut corrida, &mut junto);
    // ¿La fresa toca la pieza?
    aux.copiar(&corte_arriba);
    aux.o(&corte_abajo);
    aux.y(&pieza);
    let toca = aux.contar();
    // Lo que queda en la hoja de abajo: toda la cara menos lo cortado.
    material.poner(0, 0, lado - 1, lado - 1);
    material.y_no(&corte_abajo);
    material.pedazo_desde(c, c, &mut uno);
    let junto_con_placa = uno.bit(0, 0);
    // Los puentes: lo que queda abajo dentro del anillo de arriba, limpio de polvo de cuadritos
    // (achicar y ensanchar uno).
    aux.copiar(&corte_arriba);
    aux.y_no(&corte_abajo);
    aux.achicar(1, &mut fila, &mut corrida);
    aux.ensanchar(1, &mut fila, &mut corrida);
    let mut tamaños = std::vec::Vec::new();
    while let Some((x, y)) = aux.primero() {
        aux.pedazo_desde(x, y, &mut visto);
        // El largo del puente sobre el camino: los puntos del camino que caen adentro.
        let mut sobre = 0;
        for yy in 0..lado {
            for xx in 0..lado {
                if visto.bit(xx, yy) && camino.bit(xx, yy) {
                    sobre += 1;
                }
            }
        }
        tamaños.push((visto.contar(), sobre));
        aux.y_no(&visto);
    }
    // Sin puentes: ¿se suelta?
    material.poner(0, 0, lado - 1, lado - 1);
    material.y_no(&corte_arriba);
    material.pedazo_desde(c, c, &mut uno);
    let sin_puentes_junto = uno.bit(0, 0);
    std::eprintln!(
        "última pasada: {arcos} arcos y {arcos} saltitos; la fresa toca la pieza {toca}; con puentes la pieza sigue unida a la placa: {junto_con_placa}; sin puentes: {sin_puentes_junto}"
    );
    for (k, (area, sobre)) in tamaños.iter().enumerate() {
        std::eprintln!("  puente {}: {:.1} mm² de planta (1 mm de alto), {:.2} mm de largo sobre el camino", k + 1, *area as f64 / 16.0, *sobre as f64 / 4.0);
    }
    assert_eq!((arcos, toca, junto_con_placa, sin_puentes_junto, tamaños.len()), (3, 0, true, false, 3));
}

/// La salida a la máquina, de punta a punta: el tensor decide, se escribe el código G (la vuelta
/// exacta con G41 y el registro D, la F a la vista), el lector de código G de LINCAT lo lee y compensa
/// como el control, se simula la fresa y lo cortado se compara con el dibujo. Un punto = 0,25 mm.
#[test]
fn la_salida_a_la_maquina() {
    use crate::capa::*;
    let (ancho, alto) = (2400usize, 1600usize);
    let setup = [
        Herramienta { numero: 2, tipo: Tipo::Mecha, diametro: 140, largo_util: 60 },
        Herramienta { numero: 6, tipo: Tipo::Plana, diametro: 40, largo_util: 100 },
        Herramienta { numero: 7, tipo: Tipo::Plana, diametro: 48, largo_util: 120 },
    ];
    let mut relieve = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Rect { x0: 1400, y0: 300, x1: 2199, y1: 899 }, 32);
    relieve.figuras[1] = Some((Figura::Circulo { cx: 1800, cy: 600, r: 120 }, Signo::Queda));
    let capas = [
        ("vaciado Ø300 con la de 12", Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Circulo { cx: 700, cy: 700, r: 600 }, 52)),
        ("vaciado 200 × 150 con un Ø60 que queda", relieve),
        ("cazoleta con la mecha de 35", Capa::una(Cara::Arriba, Hacer::Perforado, 2, Figura::Circulo { cx: 1800, cy: 1300, r: 70 }, 52)),
        ("ranura de 10", Capa::una(Cara::Arriba, Hacer::Ranura, 6, Figura::Linea { x0: 0, y0: 1520, x1: 2399, y1: 1520 }, 32)),
    ];
    probar_salida(ancho, alto, &setup, &capas);
}

/// Una figura libre del sketch: rectas (una inclinada) y arcos que las empalman, con dos islas: un
/// triángulo (también figura libre) y un círculo. El vaciado recorre la vuelta por sus tramos, en su
/// forma exacta, y pasa por el código W.
#[test]
fn una_figura_libre() {
    use crate::capa::*;
    use crate::figura::Tramo;
    use motor::q64::Q64;
    let p = |x: i64, y: i64| (Q64::de_entero(x), Q64::de_entero(y));
    let r = Q64::de_entero(100);
    let arco = |c, a, b| Tramo::Arco { c, r, a, b, antihorario: true };
    // En puntos de 0,25 mm. La recta inclinada va en (-3, 4): toca los arcos en el centro + (80, 60).
    let tramos = [
        Tramo::Recta { a: p(400, 300), b: p(1700, 300) },
        arco(p(1700, 400), p(1700, 300), p(1780, 460)),
        Tramo::Recta { a: p(1780, 460), b: p(1255, 1160) },
        arco(p(1175, 1100), p(1255, 1160), p(1175, 1200)),
        Tramo::Recta { a: p(1175, 1200), b: p(400, 1200) },
        arco(p(400, 1100), p(400, 1200), p(300, 1100)),
        Tramo::Recta { a: p(300, 1100), b: p(300, 400) },
        arco(p(400, 400), p(300, 400), p(400, 300)),
        // La isla triangular, en sentido horario (el escritor da vuelta lo que haga falta).
        Tramo::Recta { a: p(1300, 600), b: p(1300, 800) },
        Tramo::Recta { a: p(1300, 800), b: p(1500, 600) },
        Tramo::Recta { a: p(1500, 600), b: p(1300, 600) },
    ];
    let mut capa = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Contorno { ini: 0, n: 8 }, 32);
    capa.figuras[1] = Some((Figura::Contorno { ini: 8, n: 3 }, Signo::Queda));
    capa.figuras[2] = Some((Figura::Circulo { cx: 800, cy: 750, r: 120 }, Signo::Queda));
    capa.tramos = &tramos;
    let setup = [Herramienta { numero: 7, tipo: Tipo::Plana, diametro: 48, largo_util: 120 }];
    probar_salida(2400, 1600, &setup, &[("figura libre con dos islas", capa)]);
}

/// Para cada capa: el tensor decide, el escritor escribe el código G, el lector de LINCAT lo lee y
/// compensa como el control, y la fresa simulada se compara con el dibujo.
fn probar_salida(ancho: usize, alto: usize, setup: &[crate::capa::Herramienta], capas: &[(&str, crate::capa::Capa)]) {
    use crate::capa::*;
    use crate::salida::Escritor;
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, TipoMovimiento};
    use motor::q64::{Punto3, Q64};
    let q = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
    let n = palabras(ancho) * alto;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..9).map(|_| std::vec![0u64; n]).collect();
    let mut it = b.iter_mut();
    let mut tomar = || Hoja::nueva(ancho, alto, it.next().unwrap()).unwrap();
    let mut figura = tomar();
    let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
    let (mut cortado, mut dibujo, mut aux) = (tomar(), tomar(), tomar());
    std::eprintln!("hojas: 9 de {ancho}×{alto} puntos, {:.1} MB", (9 * n * 8) as f64 / 1e6);
    let mut texto = std::vec![0u8; 1 << 20];
    let radios: std::vec::Vec<Q64> = (0..10)
        .map(|d| setup.iter().find(|h| h.numero == d).map_or(Q64::CERO, |h| Q64::de_fraccion(h.diametro as i64, 8)))
        .collect();
    for (nombre, capa) in capas {
        let h = capa.revisar(setup).unwrap();
        // El tensor decide y el escritor escribe, paso a paso.
        let mut e = Escritor::nuevo(&mut texto, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(400), Q64::de_entero(150))
            .con_tramos(capa.tramos);
        e.cabecera().unwrap();
        e.herramienta(h.numero, h.diametro / 2, capa.fondo).unwrap();
        let mut lleno = false;
        let t0 = std::time::Instant::now();
        capa.hacer(h, &mut figura, &mut mesa, h.diametro * 9 / 20, |p| lleno |= e.paso(p).is_err());
        e.fin().unwrap();
        let t_tensor = t0.elapsed().as_secs_f64();
        assert!(!lleno);
        let programa = e.texto().to_vec();
        // Lo mismo por el código W (los tramos viajan con sus decimales exactos): el mismo código G.
        {
            use crate::w::{a_codigo_g, EscritorW, Orden};
            let mut wb = std::vec![0u8; 1 << 20];
            let mut w = EscritorW::nuevo(&mut wb).unwrap();
            w.tramos(capa.tramos).unwrap();
            w.orden(Orden::Herramienta { numero: h.numero, radio: h.diametro / 2, fondo: capa.fondo }).unwrap();
            let mut lleno_w = false;
            capa.hacer(h, &mut figura, &mut mesa, h.diametro * 9 / 20, |p| lleno_w |= w.orden(Orden::Paso(p)).is_err());
            assert!(!lleno_w);
            let texto_w = w.texto().to_vec();
            let mut g2 = std::vec![0u8; 1 << 20];
            let mut t2 = std::vec![crate::figura::Tramo::Recta { a: (Q64::CERO, Q64::CERO), b: (Q64::CERO, Q64::CERO) }; capa.tramos.len()];
            let mut e2 = Escritor::nuevo(&mut g2, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(400), Q64::de_entero(150));
            a_codigo_g(&texto_w, &mut e2, &mut t2).unwrap();
            assert!(e2.texto() == &programa[..], "{nombre}: por el W sale otro código G");
            if std::env::var_os("LAB_W").is_some() {
                std::eprintln!("--- el W:\n{}", std::string::String::from_utf8_lossy(&texto_w));
            }
        }
        let lineas = programa.iter().filter(|&&c| c == b'\n').count();
        // El lector de LINCAT lo lee y compensa como el control; la fresa se simula en dos hojas: lo
        // que toca (también de canto, con el borde del filo: para ver lo que deja sin comer) y lo que
        // queda adentro de la fresa (para ver lo que corta de más: rozar de canto el borde de una isla
        // no la corta). La hoja de la figura ya no hace falta y lleva lo de adentro.
        cortado.bits.fill(0);
        figura.bits.fill(0);
        let adentro = &mut figura;
        let rt = h.diametro as f64 / 2.0;
        let fondo_mm = capa.fondo as f64 / 4.0;
        let (mut cortes, mut levantadas, mut profundidad_mal) = (0, 0, 0);
        let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
        let mut marcar = |m: &codigo_g::trayectoria::Movimiento, cortado: &mut Hoja, adentro: &mut Hoja| {
            if m.tipo == TipoMovimiento::Rapido {
                if q(m.tramo.fin().z) > 0.0 {
                    levantadas += 1;
                }
                return;
            }
            let (zi, zf) = (q(m.tramo.inicio().z), q(m.tramo.fin().z));
            if zi.min(zf) >= 0.0 {
                return;
            }
            if (zf + fondo_mm).abs() > 1e-6 {
                profundidad_mal += 1;
            }
            cortes += 1;
            let largo = q(m.longitud) * 4.0;
            let pasos = (largo.ceil() as usize).max(1);
            // En una recta, la fresa barre de una muestra a la siguiente: en cada fila que toca en
            // las dos, también todo lo de en medio (la fila que la fresa roza de canto se toca entera,
            // aunque las muestras caigan entre dos puntos).
            let recta = matches!(m.tramo, codigo_g::trayectoria::Tramo::Linea { .. });
            // La cuerda de la fresa en la fila y: con el borde del filo (como el disco del tensor: el
            // punto justo en el borde también se toca) o solo lo de adentro.
            let cuerda = |cx: f64, cy: f64, y: usize, borde: bool| {
                let dy = y as f64 - cy;
                let k2 = rt * rt - dy * dy;
                let e = if borde { 1e-9 } else { -1e-9 };
                (k2 >= -e).then(|| {
                    let kx = k2.max(0.0).sqrt() + e;
                    (cx - kx, cx + kx)
                })
            };
            let mut antes: Option<(f64, f64)> = None;
            for k in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(k as i64, pasos as i64));
                let (cx, cy) = (q(p.x) * 4.0, q(p.y) * 4.0);
                let (ya, yb) = (cy.min(antes.map_or(cy, |a| a.1)), cy.max(antes.map_or(cy, |a| a.1)));
                for y in (ya - rt).floor().max(0.0) as usize..=((yb + rt).ceil() as usize).min(alto - 1) {
                    for borde in [true, false] {
                        let c = cuerda(cx, cy, y, borde);
                        let c = match (recta, c, antes.and_then(|(ax, ay)| cuerda(ax, ay, y, borde))) {
                            (true, Some(c), Some(a)) => Some((c.0.min(a.0), c.1.max(a.1))),
                            (_, c, _) => c,
                        };
                        let Some((a, b)) = c else { continue };
                        let (x0, x1) = (a.ceil().max(0.0) as usize, (b.floor() as usize).min(ancho - 1));
                        if x0 <= x1 && b >= 0.0 {
                            if borde { cortado.poner(x0, y, x1, y) } else { adentro.poner(x0, y, x1, y) }
                        }
                    }
                }
                antes = Some((cx, cy));
            }
        };
        for linea in Lineas::nuevo(&programa) {
            if let Some(m) = interprete.procesar(&linea.unwrap()).unwrap() {
                marcar(&m, &mut cortado, adentro);
                while let Some(m) = interprete.siguiente() {
                    marcar(&m, &mut cortado, adentro);
                }
            }
        }
        interprete.fin().unwrap();
        while let Some(m) = interprete.siguiente() {
            marcar(&m, &mut cortado, adentro);
        }
        // El dibujo: lo que se come según la capa (el perforado: el círculo de la mecha).
        dibujo.bits.fill(0);
        for &(f, s) in capa.figuras.iter().flatten() {
            aux.bits.fill(0);
            match (capa.hacer, f) {
                (Hacer::Ranura, Figura::Linea { x0, y0, x1, y1 }) => {
                    aux.poner(x0, y0, x1, y1);
                    let [a, bb, c, ..] = &mut mesa.h;
                    aux.disco(h.diametro / 2, true, a, bb, c);
                }
                _ => dibujar(&mut aux, f, capa.tramos),
            }
            if s == Signo::Come { dibujo.o(&aux) } else { dibujo.y_no(&aux) }
        }
        aux.copiar(adentro);
        aux.y_no(&dibujo);
        let de_mas = aux.contar();
        if std::env::var_os("LAB_DE_MAS").is_some() {
            for y in 0..alto { for x in 0..ancho { if aux.bit(x, y) { std::eprint!("({x},{y}) "); } } }
            std::eprintln!();
        }
        aux.copiar(&dibujo);
        aux.y_no(&cortado);
        let queda = aux.contar();
        std::eprintln!(
            "{nombre}: tensor y escritura {t_tensor:.3} s; {lineas} líneas de código G, {cortes} movimientos de corte, {levantadas} viajes arriba, profundidad equivocada {profundidad_mal}; corta de más {de_mas} puntos, deja sin comer {queda} ({:.2} mm²)",
            queda as f64 / 16.0
        );
        // Lo que queda sin comer: en el rectángulo, solo las cuatro esquinas (la fresa es redonda).
        let mut afuera_de_esquinas = 0u32;
        if let Figura::Rect { x0, y0, x1, y1 } = capa.figuras[0].unwrap().0 {
            let rr = h.diametro / 2;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let esquina = (x < x0 + rr || x > x1 - rr) && (y < y0 + rr || y > y1 - rr);
                    afuera_de_esquinas += (aux.bit(x, y) && !esquina) as u32;
                }
            }
        } else {
            afuera_de_esquinas = queda;
        }
        std::eprintln!("  sin comer fuera de las esquinas: {afuera_de_esquinas} puntos");
        if std::env::var_os("LAB_PUNTOS").is_some() {
            for y in 0..alto { for x in 0..ancho { if aux.bit(x, y) { std::eprint!("({x},{y}) "); } } }
            std::eprintln!();
        }
        if std::env::var_os("LAB_DIBUJO").is_some() {
            std::eprintln!("--- el programa:\n{}", std::string::String::from_utf8_lossy(&programa));
        }
        assert_eq!(profundidad_mal, 0, "{nombre}");
        // El roce de canto con lo que queda: hasta 2 puntos por figura.
        assert!(de_mas <= 8 + 2 * capa.figuras.iter().flatten().count() as u32, "{nombre}: corta de más");
        assert!(afuera_de_esquinas <= 16, "{nombre}: deja sin comer");
    }
}

/// La medida de la placa no cuenta: la pieza ya está en la máquina y lo que el tensor necesita es
/// solo el maquinado. La hoja es del tamaño del maquinado (más 25 mm de margen para ver que la fresa
/// no sale). Prueba con el maquinado más grande que puede haber: el que ocupa toda la placa (un
/// planeado, o un panel con figuras que quedan), de 2750 × 1830, 2600 × 1830 y 2440 × 1220 mm.
#[test]
fn un_maquinado_de_placa_entera() {
    use crate::capa::*;
    let setup = [Herramienta { numero: 9, tipo: Tipo::Plana, diametro: 88, largo_util: 120 }];
    let m = 100; // 25 mm de margen
    for (lx, ly) in [(2750usize, 1830usize), (2600, 1830), (2440, 1220)] {
        let (px, py) = (lx * 4, ly * 4);
        let placa = Figura::Rect { x0: m, y0: m, x1: m + px - 1, y1: m + py - 1 };
        let planeado = Capa::una(Cara::Arriba, Hacer::Vaciado, 9, placa, 4);
        let mut panel = Capa::una(Cara::Arriba, Hacer::Vaciado, 9, placa, 12);
        for i in 1..8 {
            let cx = m + px * i / 8;
            panel.figuras[i] = Some((Figura::Circulo { cx, cy: m + py / 2, r: px / 40 }, Signo::Queda));
        }
        std::eprintln!("--- placa {lx} × {ly} mm, fresa plana de 22");
        probar_salida(px + 2 * m, py + 2 * m, &setup, &[("planeado de 1 mm", planeado), ("panel con 7 círculos que quedan", panel)]);
    }
    let pico = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .map(|l| l.split_whitespace().nth(1).unwrap().parse::<usize>().unwrap() / 1024)
        .unwrap();
    std::eprintln!("pico del proceso {pico} MB");
}

/// El recorte con puentes, de punta a punta en código G: Ø400 por fuera en placa de 18 con la fresa
/// de 10, bajando de a 6 mm con la misma vuelta; en el último milímetro, tres puentes de 5 mm. El
/// lector de LINCAT lo lee y compensa; la fresa simulada marca dos hojas: todo lo que corta, y lo
/// que corta en el fondo. Se controla que no toque la pieza, que la pieza siga unida por los puentes
/// y que sin el último milímetro se soltaría.
#[test]
fn el_recorte_con_puentes_en_codigo_g() {
    use crate::capa::*;
    let (r, rt) = (800usize, 20usize);
    let lado = 2 * (r + 4 * rt) + 41;
    let c = lado / 2;
    let mut capa = Capa::una(Cara::Arriba, Hacer::Recorte { puentes: 3, largo: 20, alto: 4, paso_z: 24 }, 5, Figura::Circulo { cx: c, cy: c, r }, 72);
    capa.figuras[0] = Some((Figura::Circulo { cx: c, cy: c, r }, Signo::Queda));
    let (saltitos, toca, mas_hondo, unida, sin_puentes, puentes) = probar_recorte("recorte Ø400 con 3 puentes", lado, &capa, rt);
    assert_eq!((saltitos, toca, mas_hondo, unida, sin_puentes, puentes), (6, 0, 0, true, false, 3));
}

/// El mismo recorte por dentro (la figura se come: el agujero de una tapa que queda sujeta por sus
/// puentes).
#[test]
fn el_recorte_por_dentro_de_una_figura_libre() {
    use crate::capa::*;
    let tramos = figura_libre();
    let mut capa = Capa::una(Cara::Arriba, Hacer::Recorte { puentes: 4, largo: 20, alto: 4, paso_z: 24 }, 5, Figura::Contorno { ini: 0, n: 8 }, 72);
    capa.tramos = &tramos;
    let (saltitos, toca, mas_hondo, unida, sin_puentes, puentes) = probar_recorte("recorte por dentro de una figura libre con 4 puentes", 2100, &capa, 20);
    assert_eq!((saltitos, toca, mas_hondo, unida, sin_puentes, puentes), (8, 0, 0, true, false, 4));
}

/// La figura libre de las pruebas del recorte: rectas (una inclinada en 3:4) y cuatro arcos de
/// radio 25 mm que las empalman, en puntos de 0,25 mm.
fn figura_libre() -> [crate::figura::Tramo; 8] {
    use crate::figura::Tramo;
    use motor::q64::Q64;
    let p = |x: i64, y: i64| (Q64::de_entero(x), Q64::de_entero(y));
    let r = Q64::de_entero(100);
    let arco = |c, a, b| Tramo::Arco { c, r, a, b, antihorario: true };
    [
        Tramo::Recta { a: p(400, 300), b: p(1700, 300) },
        arco(p(1700, 400), p(1700, 300), p(1780, 460)),
        Tramo::Recta { a: p(1780, 460), b: p(1255, 1160) },
        arco(p(1175, 1100), p(1255, 1160), p(1175, 1200)),
        Tramo::Recta { a: p(1175, 1200), b: p(400, 1200) },
        arco(p(400, 1100), p(400, 1200), p(300, 1100)),
        Tramo::Recta { a: p(300, 1100), b: p(300, 400) },
        arco(p(400, 400), p(300, 400), p(400, 300)),
    ]
}

/// El recorte de una figura libre con puentes, en código G: rectas (una inclinada en 3:4) y cuatro
/// arcos que las empalman, con cuatro puentes repartidos a lo largo de la vuelta. El mismo juez que
/// el del círculo.
#[test]
fn el_recorte_de_una_figura_libre() {
    use crate::capa::*;
    let tramos = figura_libre();
    let mut capa = Capa::una(Cara::Arriba, Hacer::Recorte { puentes: 4, largo: 20, alto: 4, paso_z: 24 }, 5, Figura::Contorno { ini: 0, n: 8 }, 72);
    capa.figuras[0] = Some((Figura::Contorno { ini: 0, n: 8 }, Signo::Queda));
    capa.tramos = &tramos;
    let (saltitos, toca, mas_hondo, unida, sin_puentes, puentes) = probar_recorte("recorte de una figura libre con 4 puentes", 2100, &capa, 20);
    assert_eq!((saltitos, toca, mas_hondo, unida, sin_puentes, puentes), (8, 0, 0, true, false, 4));
}

/// El tensor decide el recorte, el escritor lo escribe, el lector de LINCAT lo lee y compensa como
/// el control, y la fresa simulada marca dos hojas: todo lo que corta y lo que corta en el fondo.
/// Devuelve los saltitos, cuánto se mete en la pieza, cuánto pasa del fondo, si la pieza sigue unida
/// a la placa con los puentes y sin ellos, y cuántos puentes quedaron.
fn probar_recorte(nombre: &str, lado: usize, capa: &crate::capa::Capa, rt: usize) -> (usize, u32, usize, bool, bool, usize) {
    use crate::capa::*;
    use crate::salida::Escritor;
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, TipoMovimiento};
    use motor::q64::{Punto3, Q64};
    let q = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
    let setup = [Herramienta { numero: 5, tipo: Tipo::Plana, diametro: 2 * rt, largo_util: 100 }];
    let h = capa.revisar(&setup).unwrap();
    let n = palabras(lado) * lado;
    let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..11).map(|_| std::vec![0u64; n]).collect();
    let mut it = b.iter_mut();
    let mut tomar = || Hoja::nueva(lado, lado, it.next().unwrap()).unwrap();
    let mut figura = tomar();
    let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
    let (mut todo, mut fondo, mut pieza, mut aux, mut uno) = (tomar(), tomar(), tomar(), tomar(), tomar());
    let mut texto = std::vec![0u8; 1 << 16];
    let mut e = Escritor::nuevo(&mut texto, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(400), Q64::de_entero(150)).con_tramos(capa.tramos);
    e.cabecera().unwrap();
    e.herramienta(h.numero, rt, capa.fondo).unwrap();
    let mut lleno = false;
    let mut saltitos = 0;
    let t0 = std::time::Instant::now();
    capa.hacer(h, &mut figura, &mut mesa, 0, |p| {
        saltitos += matches!(p, Paso::Saltito { .. }) as usize;
        lleno |= e.paso(p).is_err();
    });
    e.fin().unwrap();
    let t = t0.elapsed().as_secs_f64();
    assert!(!lleno);
    let programa = e.texto().to_vec();
    // La simulación.
    let radios: std::vec::Vec<Q64> = (0..10).map(|d| if d == 5 { Q64::de_fraccion(rt as i64, 4) } else { Q64::CERO }).collect();
    let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&radios);
    let (fondo_mm, rtf) = (capa.fondo as f64 / 4.0, rt as f64);
    let mut profundidades: std::vec::Vec<i64> = std::vec::Vec::new();
    let (mut levantadas, mut mas_hondo) = (0, 0);
    let mut marcar = |m: &codigo_g::trayectoria::Movimiento, todo: &mut Hoja, fondo: &mut Hoja| {
        if m.tipo == TipoMovimiento::Rapido {
            levantadas += (q(m.tramo.fin().z) > 0.0) as usize;
            return;
        }
        let largo = q(m.longitud) * 4.0;
        let pasos = (largo.ceil() as usize).max(1);
        for k in 0..=pasos {
            let p = m.tramo.evaluar(Q64::de_fraccion(k as i64, pasos as i64));
            let z = q(p.z);
            if z >= 0.0 {
                continue;
            }
            let zc = (z * 100.0).round() as i64;
            let a_nivel = (q(m.tramo.inicio().z) - q(m.tramo.fin().z)).abs() < 1e-9;
            if a_nivel && !profundidades.contains(&zc) {
                profundidades.push(zc);
            }
            mas_hondo += (z < -fondo_mm - 1e-6) as usize;
            let (cx, cy) = (q(p.x) * 4.0, q(p.y) * 4.0);
            for y in (cy - rtf).floor().max(0.0) as usize..=((cy + rtf).ceil() as usize).min(lado - 1) {
                let dy = y as f64 - cy;
                let k2 = rtf * rtf - dy * dy;
                if k2 < -1e-9 {
                    continue;
                }
                let kx = k2.max(0.0).sqrt() + 1e-9;
                let (x0, x1) = ((cx - kx).ceil().max(0.0) as usize, ((cx + kx).floor() as usize).min(lado - 1));
                if x0 <= x1 {
                    todo.poner(x0, y, x1, y);
                    if z <= -fondo_mm + 1e-6 {
                        fondo.poner(x0, y, x1, y);
                    }
                }
            }
        }
    };
    for linea in Lineas::nuevo(&programa) {
        if let Some(m) = interprete.procesar(&linea.unwrap()).unwrap() {
            marcar(&m, &mut todo, &mut fondo);
            while let Some(m) = interprete.siguiente() {
                marcar(&m, &mut todo, &mut fondo);
            }
        }
    }
    interprete.fin().unwrap();
    while let Some(m) = interprete.siguiente() {
        marcar(&m, &mut todo, &mut fondo);
    }
    profundidades.sort_unstable();
    // ¿Toca la pieza? (la pieza achicada un punto: el roce de canto no cuenta). Por fuera, la pieza
    // es la figura; por dentro, lo de afuera de la figura.
    let por_dentro = capa.figuras[0].is_some_and(|(_, s)| s == Signo::Come);
    dibujar(&mut pieza, capa.figura().unwrap(), capa.tramos);
    // Un punto de adentro de la figura, lejos de donde corta la fresa, para ver con qué sigue unido.
    aux.copiar(&pieza);
    let [f1, f2, ..] = &mut mesa.h;
    aux.achicar(2 * rt + 2, f1, f2);
    let (px, py) = aux.primero().unwrap();
    if por_dentro {
        aux.poner(0, 0, lado - 1, lado - 1);
        aux.y_no(&pieza);
        pieza.copiar(&aux);
    }
    aux.copiar(&todo);
    aux.y(&pieza);
    let roza = aux.contar();
    let [f1, f2, ..] = &mut mesa.h;
    pieza.achicar(1, f1, f2);
    aux.copiar(&todo);
    aux.y(&pieza);
    let toca = aux.contar();
    // En el fondo: ¿la pieza sigue unida a la placa?
    aux.poner(0, 0, lado - 1, lado - 1);
    aux.y_no(&fondo);
    aux.pedazo_desde(px, py, &mut uno);
    let unida = uno.bit(0, 0);
    // Si todo bajara hasta el fondo: ¿se suelta?
    aux.poner(0, 0, lado - 1, lado - 1);
    aux.y_no(&todo);
    aux.pedazo_desde(px, py, &mut uno);
    let sin_puentes = uno.bit(0, 0);
    // Los puentes: lo cortado arriba que no se cortó en el fondo, limpio de polvo.
    aux.copiar(&todo);
    aux.y_no(&fondo);
    let [f1, f2, ..] = &mut mesa.h;
    aux.achicar(1, f1, f2);
    aux.ensanchar(1, f1, f2);
    let mut puentes = std::vec::Vec::new();
    while let Some((x, y)) = aux.primero() {
        aux.pedazo_desde(x, y, &mut uno);
        aux.y_no(&uno);
        puentes.push(uno.contar() as f64 / 16.0);
    }
    let lineas = programa.iter().filter(|&&b| b == b'\n').count();
    std::eprintln!(
        "{nombre}: tensor y escritura {t:.3} s; {lineas} líneas; {saltitos} saltitos; levanta {levantadas}; profundidades {:?} mm; más hondo que el fondo {mas_hondo}; roza la pieza de canto {roza} puntos, se mete {toca}; con puentes unida {unida}, sin puentes unida {sin_puentes}; puentes (mm² de planta) {puentes:.1?}",
        profundidades.iter().map(|&z| z as f64 / 100.0).collect::<std::vec::Vec<_>>()
    );
    if std::env::var_os("LAB_DIBUJO").is_some() {
        std::eprintln!("{}", std::string::String::from_utf8_lossy(&programa));
    }
    (saltitos, toca, mas_hondo, unida, sin_puentes, puentes.len())
}

/// El relieve en grises, en código G: lo que el tensor decidió (a qué hondo va la punta de la cónica
/// en cada punto) se escribe fila por fila, en zigzag, con una línea solo donde cambia la pendiente.
/// El lector de LINCAT lo lee y la cónica se simula sobre el programa, no sobre los bits: tiene que
/// comer lo mismo que el control del tensor.
#[test]
fn el_relieve_en_codigo_g() {
    use crate::capa::Paso;
    use crate::salida::Escritor;
    use codigo_g::gcode::Lineas;
    use codigo_g::trayectoria::{Interprete, TipoMovimiento};
    use motor::q64::{Punto3, Q64};
    let q = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
    let hz = 250i64;
    let (.., punta, gris, comido_bits) = relieve(hz);
    let (lado, hxy, rpunta, tan) = (400usize, 250i64, 250i64, 0.1763f64);
    let rb = rpunta + (10_000.0 * tan) as i64;
    // El tensor entrega los pasos; el escritor los escribe.
    let mut texto = std::vec![0u8; 8 << 20];
    let mut e = Escritor::nuevo(&mut texto, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(1500), Q64::de_entero(300));
    e.cabecera().unwrap();
    e.herramienta(3, 0, 0).unwrap();
    let t0 = std::time::Instant::now();
    let mut lleno = false;
    for y in 0..lado {
        let xs: std::vec::Vec<usize> = if y % 2 == 0 { (0..lado).collect() } else { (0..lado).rev().collect() };
        let z = |x: usize| punta[y * lado + x] as isize;
        for (i, &x) in xs.iter().enumerate() {
            // Solo las puntas de la fila y donde cambia la pendiente.
            let quiebre = i == 0 || i + 1 == xs.len() || z(xs[i + 1]) - z(x) != z(x) - z(xs[i - 1]);
            if quiebre {
                let p = Paso::Tallar { x, y, z_um: punta[y * lado + x] * hz as usize, fila_nueva: i == 0 };
                lleno |= e.paso(p).is_err();
            }
        }
    }
    e.fin().unwrap();
    let t_escribir = t0.elapsed().as_secs_f64();
    assert!(!lleno);
    let programa = e.texto().to_vec();
    let lineas = programa.iter().filter(|&&b| b == b'\n').count();
    // La simulación: la cónica en cada punto (de a 0,25 mm) de cada movimiento de corte.
    let t1 = std::time::Instant::now();
    let r = (rb / hxy) as isize + 1;
    let mut comido = std::vec![i64::MIN; lado * lado];
    let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
    let mut cortes = 0;
    let mut marcar = |m: &codigo_g::trayectoria::Movimiento| {
        if m.tipo == TipoMovimiento::Rapido || q(m.tramo.inicio().z).min(q(m.tramo.fin().z)) > 0.0 {
            return;
        }
        cortes += 1;
        // De a un cuarto de punto en el plano: pasa justo por cada punto de la hoja y entre ellos.
        let (i0, f0) = (m.tramo.inicio(), m.tramo.fin());
        let plano = (q(f0.x) - q(i0.x)).abs().max((q(f0.y) - q(i0.y)).abs()) * 4.0;
        let pasos = ((plano.round() as usize) * 4).max(1);
        for k in 0..=pasos {
            let p = m.tramo.evaluar(Q64::de_fraccion(k as i64, pasos as i64));
            // La punta donde está de verdad (también entre dos puntos de la hoja).
            let (fx, fy, t) = (q(p.x) * 4.0, q(p.y) * 4.0, -q(p.z) * 1000.0);
            let (x, y) = (fx.round() as isize, fy.round() as isize);
            for dy in -r..=r {
                for dx in -r..=r {
                    let (qx, qy) = (x + dx, y + dy);
                    if qx < 0 || qy < 0 || qx as usize >= lado || qy as usize >= lado {
                        continue;
                    }
                    let d = ((qx as f64 - fx).powi(2) + (qy as f64 - fy).powi(2)).sqrt() * hxy as f64;
                    if d > rb as f64 {
                        continue;
                    }
                    let h = if d <= rpunta as f64 { 0.0 } else { (d - rpunta as f64) / tan };
                    let i = qy as usize * lado + qx as usize;
                    comido[i] = comido[i].max((t - h).floor() as i64);
                }
            }
        }
    };
    for linea in Lineas::nuevo(&programa) {
        if let Some(m) = interprete.procesar(&linea.unwrap()).unwrap() {
            marcar(&m);
            while let Some(m) = interprete.siguiente() {
                marcar(&m);
            }
        }
    }
    interprete.fin().unwrap();
    while let Some(m) = interprete.siguiente() {
        marcar(&m);
    }
    let t_sim = t1.elapsed().as_secs_f64();
    // Contra la imagen y contra el control de los bits.
    // El programa come lo que decidieron los bits (al µm), y entre punto y punto puede comer algo
    // más, nunca más allá de la imagen.
    let (mut de_mas, mut menos, mut mas) = (i64::MIN, 0usize, 0usize);
    for i in 0..lado * lado {
        de_mas = de_mas.max(comido[i] - gris[i] as i64 * hz);
        menos += (comido[i] < comido_bits[i] - 1) as usize;
        mas += (comido[i] > comido_bits[i] + 1) as usize;
    }
    std::eprintln!(
        "relieve 100 × 100 mm en código G: escribir {t_escribir:.3} s; {lineas} líneas ({:.0} kB), {cortes} movimientos de corte; la cónica se mete de más {:.3} mm; come menos que los bits en {menos} puntos y más (entre punto y punto) en {mas}; simulación {t_sim:.2} s",
        programa.len() as f64 / 1000.0,
        de_mas.max(0) as f64 / 1000.0
    );
    if std::env::var_os("LAB_DIBUJO").is_some() {
        std::eprintln!("{}", std::string::String::from_utf8_lossy(&programa[..2000]));
    }
    assert!(de_mas <= 0);
    assert_eq!(menos, 0);
}

/// Una tanda de órdenes por los dos caminos: directo a código G, y por el código W (escribir, volver
/// a leer, traducir). Lo leído tiene que ser lo mismo orden por orden, y el código G, el mismo byte
/// por byte. Devuelve (bytes del W, líneas del W, bytes del G, líneas del G).
fn por_el_codigo_w(nombre: &str, ordenes: &[crate::w::Orden]) -> (usize, usize, usize, usize) {
    use crate::salida::Escritor;
    use crate::w::{a_codigo_g, EscritorW, LectorW, Orden};
    use motor::q64::Q64;
    // La traducción de una máquina: punto de 0,25 mm, viaje a 5, F400 y F150 de bajada.
    fn nuevo(b: &mut [u8]) -> Escritor<'_> {
        Escritor::nuevo(b, Q64::de_fraccion(1, 4), Q64::de_entero(5), Q64::de_entero(400), Q64::de_entero(150))
    }
    // Directo.
    let mut g1 = std::vec![0u8; 16 << 20];
    let mut e = nuevo(&mut g1);
    e.cabecera().unwrap();
    for &o in ordenes {
        match o {
            Orden::Herramienta { numero, radio, fondo } => e.herramienta(numero, radio, fondo).unwrap(),
            Orden::Paso(p) => e.paso(p).unwrap(),
            Orden::Tramo(_) => {}
        }
    }
    e.fin().unwrap();
    let directo = e.texto().to_vec();
    // Por el W.
    let mut wb = std::vec![0u8; 16 << 20];
    let mut w = EscritorW::nuevo(&mut wb).unwrap();
    let t0 = std::time::Instant::now();
    for &o in ordenes {
        w.orden(o).unwrap();
    }
    let t_escribir = t0.elapsed().as_secs_f64();
    let texto_w = w.texto().to_vec();
    let t1 = std::time::Instant::now();
    let leidas: std::vec::Vec<Orden> = LectorW::nuevo(&texto_w).map(|o| o.unwrap()).collect();
    let t_leer = t1.elapsed().as_secs_f64();
    let distintas = leidas.iter().zip(ordenes).filter(|(a, b)| a != b).count() + leidas.len().abs_diff(ordenes.len());
    let mut g2 = std::vec![0u8; 16 << 20];
    let mut e2 = nuevo(&mut g2);
    a_codigo_g(&texto_w, &mut e2, &mut []).unwrap();
    let por_w = e2.texto().to_vec();
    let lineas = |t: &[u8]| t.iter().filter(|&&c| c == b'\n').count();
    let (lw, lg) = (lineas(&texto_w), lineas(&directo));
    std::eprintln!(
        "{nombre}: {} órdenes; W {} bytes en {lw} líneas (escribir {t_escribir:.4} s, leer {t_leer:.4} s); leídas distintas {distintas}; G {} bytes en {lg} líneas; el G por el W es igual byte por byte: {}",
        ordenes.len(),
        texto_w.len(),
        directo.len(),
        directo == por_w
    );
    if std::env::var_os("LAB_DIBUJO").is_some() {
        std::eprintln!("{}", std::string::String::from_utf8_lossy(&texto_w[..texto_w.len().min(900)]));
    }
    assert_eq!(distintas, 0, "{nombre}: lo leído es lo escrito");
    assert!(directo == por_w, "{nombre}: el G por el W es el mismo");
    (texto_w.len(), lw, directo.len(), lg)
}

/// El código W como enlace: todo lo que el tensor decidió en las pruebas de la salida (vaciados,
/// vaciado con isla, cazoleta, ranura), el recorte con puentes y el relieve (y una pasada inclinada,
/// para ORIENTAR) va al texto W, se vuelve a leer y se traduce a código G; tiene que dar lo mismo que
/// el camino directo, bit a bit.
#[test]
fn el_codigo_w_como_enlace() {
    use crate::capa::*;
    use crate::w::Orden;
    let mut todas: std::vec::Vec<(std::string::String, std::vec::Vec<Orden>)> = std::vec::Vec::new();
    // Las capas de la salida.
    let (ancho, alto) = (2400usize, 1600usize);
    let setup = [
        Herramienta { numero: 2, tipo: Tipo::Mecha, diametro: 140, largo_util: 60 },
        Herramienta { numero: 6, tipo: Tipo::Plana, diametro: 40, largo_util: 100 },
        Herramienta { numero: 7, tipo: Tipo::Plana, diametro: 48, largo_util: 120 },
    ];
    let mut con_isla = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Rect { x0: 1400, y0: 300, x1: 2199, y1: 899 }, 32);
    con_isla.figuras[1] = Some((Figura::Circulo { cx: 1800, cy: 600, r: 120 }, Signo::Queda));
    // Tres islas a un pasillo de la fresa más dos puntos: la vuelta de la del medio entra corrida.
    let mut juntas = Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Rect { x0: 100, y0: 1000, x1: 1300, y1: 1500 }, 32);
    juntas.figuras[1] = Some((Figura::Rect { x0: 650, y0: 1050, x1: 690, y1: 1450 }, Signo::Queda));
    juntas.figuras[2] = Some((Figura::Rect { x0: 550, y0: 1050, x1: 600, y1: 1450 }, Signo::Queda));
    juntas.figuras[3] = Some((Figura::Rect { x0: 740, y0: 1050, x1: 790, y1: 1450 }, Signo::Queda));
    let capas = [
        ("vaciado Ø300", Capa::una(Cara::Arriba, Hacer::Vaciado, 7, Figura::Circulo { cx: 700, cy: 700, r: 600 }, 52)),
        ("vaciado con isla", con_isla),
        ("islas juntas", juntas),
        ("cazoleta", Capa::una(Cara::Arriba, Hacer::Perforado, 2, Figura::Circulo { cx: 1800, cy: 1300, r: 70 }, 52)),
        ("ranura de 10", Capa::una(Cara::Arriba, Hacer::Ranura, 6, Figura::Linea { x0: 0, y0: 1520, x1: 2399, y1: 1520 }, 32)),
    ];
    {
        let n = palabras(ancho) * alto;
        let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..6).map(|_| std::vec![0u64; n]).collect();
        let mut it = b.iter_mut();
        let mut tomar = || Hoja::nueva(ancho, alto, it.next().unwrap()).unwrap();
        let mut figura = tomar();
        let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
        let mut placa = std::vec::Vec::new();
        for (nombre, capa) in &capas {
            let h = capa.revisar(&setup).unwrap();
            let mut o = std::vec![Orden::Herramienta { numero: h.numero, radio: h.diametro / 2, fondo: capa.fondo }];
            capa.hacer(h, &mut figura, &mut mesa, h.diametro * 9 / 20, |p| o.push(Orden::Paso(p)));
            if *nombre == "islas juntas" {
                assert!(o.iter().any(|x| matches!(x, Orden::Paso(Paso::Entrada { .. }))), "las islas juntas llevan una entrada corrida");
            }
            placa.extend_from_slice(&o);
            todas.push((std::string::String::from(*nombre), o));
        }
        todas.push((std::string::String::from("las cinco en un programa"), placa));
    }
    // El recorte con puentes.
    {
        let (r, rt) = (800usize, 20usize);
        let lado = 2 * (r + 4 * rt) + 41;
        let c = lado / 2;
        let setup = [Herramienta { numero: 5, tipo: Tipo::Plana, diametro: 2 * rt, largo_util: 100 }];
        let mut capa = Capa::una(Cara::Arriba, Hacer::Recorte { puentes: 3, largo: 20, alto: 4, paso_z: 24 }, 5, Figura::Circulo { cx: c, cy: c, r }, 72);
        capa.figuras[0] = Some((Figura::Circulo { cx: c, cy: c, r }, Signo::Queda));
        let h = capa.revisar(&setup).unwrap();
        let n = palabras(lado) * lado;
        let mut b: std::vec::Vec<std::vec::Vec<u64>> = (0..6).map(|_| std::vec![0u64; n]).collect();
        let mut it = b.iter_mut();
        let mut tomar = || Hoja::nueva(lado, lado, it.next().unwrap()).unwrap();
        let mut figura = tomar();
        let mut mesa = Mesa { h: [tomar(), tomar(), tomar(), tomar(), tomar()] };
        let mut o = std::vec![Orden::Herramienta { numero: 5, radio: rt, fondo: 72 }];
        capa.hacer(h, &mut figura, &mut mesa, 0, |p| o.push(Orden::Paso(p)));
        todas.push((std::string::String::from("recorte con 3 puentes"), o));
    }
    // El relieve, derecho y una pasada inclinada 10° hacia +y (la misma punta: aquí importa el texto).
    {
        let hz = 250usize;
        let (.., punta, _, _) = relieve(hz as i64);
        let lado = 400usize;
        let mut o = std::vec![Orden::Herramienta { numero: 3, radio: 0, fondo: 0 }];
        for inclinada in [false, true] {
            if inclinada {
                o.push(Orden::Paso(Paso::Orientar { a: 10, c: 90 }));
            }
            for y in 0..lado {
                let xs: std::vec::Vec<usize> = if y % 2 == 0 { (0..lado).collect() } else { (0..lado).rev().collect() };
                let z = |x: usize| punta[y * lado + x] as isize;
                for (i, &x) in xs.iter().enumerate() {
                    if i == 0 || i + 1 == xs.len() || z(xs[i + 1]) - z(x) != z(x) - z(xs[i - 1]) {
                        o.push(Orden::Paso(Paso::Tallar { x, y, z_um: punta[y * lado + x] * hz, fila_nueva: i == 0 }));
                    }
                }
            }
        }
        todas.push((std::string::String::from("relieve derecho e inclinado"), o));
    }
    let (mut tw, mut tg) = (0, 0);
    for (nombre, o) in &todas {
        let (bw, _, bg, _) = por_el_codigo_w(nombre, o);
        tw += bw;
        tg += bg;
    }
    std::eprintln!("en total: W {tw} bytes, G {tg} bytes");
    // Lo que no se entiende se dice, con su línea; los comentarios y las líneas vacías no cuentan.
    use crate::w::{LectorW, NoSeEntiende};
    let malo = b"W 1\n# un comentario\n\nBAJAR 10 20   # la cazoleta\nFILA 1 2\n";
    let leido: std::vec::Vec<_> = LectorW::nuevo(malo).collect();
    assert_eq!(leido, [Ok(Orden::Paso(Paso::Bajar { x: 10, y: 20 })), Err(NoSeEntiende(5))]);
    assert_eq!(LectorW::nuevo(b"W 1\nVUELTA COME CIRCULO 1 2 3 4\n").next(), Some(Err(NoSeEntiende(2))));
    assert_eq!(LectorW::nuevo(b"W 2\n").next(), Some(Err(NoSeEntiende(1))));
}

/// El dibujo de siempre, contando (queda como referencia de las pruebas): hasta dónde llega un
/// círculo de radio `r` en la fila a `dy` del centro, el mayor k con k² + dy² ≤ r².
const fn cuerda(r: usize, dy: usize) -> usize {
    if dy > r {
        return 0;
    }
    let mut k = r;
    while k * k + dy * dy > r * r {
        k -= 1;
    }
    k
}

fn circulo_de_siempre(h: &mut Hoja, cx: usize, cy: usize, r: usize) {
    for dy in -(r as isize)..=r as isize {
        let k = cuerda(r, dy.unsigned_abs());
        let y = cy as isize + dy;
        if y >= 0 && (y as usize) < h.alto {
            h.poner(cx.saturating_sub(k), y as usize, cx + k, y as usize);
        }
    }
}

/// El contorno de tramos da los mismos bits que el dibujo de siempre: círculos de todos los radios
/// (también cortados por el borde de la hoja) y rectángulos.
#[test]
fn el_contorno_dibuja_igual_que_antes() {
    use crate::figura::{circulo, dibujar_contorno, rectangulo};
    use motor::q64::Q64;
    let q = |v: usize| Q64::de_entero(v as i64);
    let (ancho, alto) = (300usize, 260usize);
    let n = palabras(ancho) * alto;
    let (mut a, mut b) = (std::vec![0u64; n], std::vec![0u64; n]);
    let (mut viejo, mut nuevo) = (Hoja::nueva(ancho, alto, &mut a).unwrap(), Hoja::nueva(ancho, alto, &mut b).unwrap());
    let mut distintos = 0;
    let mut casos = 0;
    for r in 1..=140 {
        for (cx, cy) in [(150, 130), (151, 129), (r, r), (10, 250)] {
            viejo.bits.fill(0);
            nuevo.bits.fill(0);
            circulo_de_siempre(&mut viejo, cx, cy, r);
            dibujar_contorno(&mut nuevo, &circulo(q(cx), q(cy), q(r)));
            nuevo.y_no(&viejo);
            distintos += nuevo.contar();
            nuevo.bits.fill(0);
            dibujar_contorno(&mut nuevo, &circulo(q(cx), q(cy), q(r)));
            viejo.y_no(&nuevo);
            distintos += viejo.contar();
            casos += 1;
        }
    }
    for (x0, y0, x1, y1) in [(0, 0, 299, 259), (10, 20, 11, 21), (5, 5, 5, 200), (40, 30, 260, 31), (100, 100, 100, 100), (3, 7, 250, 199)] {
        viejo.bits.fill(0);
        nuevo.bits.fill(0);
        viejo.poner(x0, y0, x1, y1);
        dibujar_contorno(&mut nuevo, &rectangulo(q(x0), q(y0), q(x1), q(y1)));
        let mut c = std::vec![0u64; n];
        let mut copia = Hoja::nueva(ancho, alto, &mut c).unwrap();
        copia.copiar(&nuevo);
        copia.y_no(&viejo);
        distintos += copia.contar();
        viejo.y_no(&nuevo);
        distintos += viejo.contar();
        casos += 1;
    }
    std::eprintln!("{casos} figuras: puntos distintos entre el dibujo de siempre y el contorno {distintos}");
    assert_eq!(distintos, 0);
}
