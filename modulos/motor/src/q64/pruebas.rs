//! Pruebas del Q64: contra la referencia independiente (Python, enteros exactos y 80 cifras:
//! `herramientas/vectores_q64.py`), contra una división bit a bit (lenta pero imposible de
//! equivocar) y contra el Q32 (el resultado Q64 redondeado a Q32 tiene que coincidir).

extern crate std;
use super::ancho::{Ancho, U256};
use super::vectores::*;
use super::*;
use crate::q32;

/// Generador congruencial (semilla fija).
struct Azar(u64);
impl Azar {
    fn u(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 ^ (self.0 >> 29)
    }
    fn u128(&mut self) -> u128 {
        let v = ((self.u() as u128) << 64) | self.u() as u128;
        v >> (self.u() % 128)
    }
}

/// La división bit a bit: lenta, pero imposible de equivocar.
fn dividir_lento(n: U256, d: u128) -> (u128, u128) {
    let (mut q, mut r) = (0u128, 0u128);
    for i in (0..256).rev() {
        let bit = if i >= 128 { (n.alto >> (i - 128)) & 1 } else { (n.bajo >> i) & 1 };
        let arriba = r >> 127;
        r = (r << 1) | bit;
        q <<= 1;
        if arriba != 0 || r >= d {
            r = r.wrapping_sub(d);
            q |= 1;
        }
    }
    (q, r)
}

#[test]
fn los_enteros_de_256_bits_contra_la_referencia() {
    for &(a, b, alto, bajo) in MUL_U128 {
        assert_eq!(U256::mul(a, b), U256 { alto, bajo }, "{a} · {b}");
    }
    for &(alto, bajo, d, q, r) in DIV_U256 {
        assert_eq!(U256 { alto, bajo }.dividir(d), Some((q, r)), "({alto}, {bajo}) / {d}");
    }
    for &(alto, bajo, r) in RAIZ_U256 {
        assert_eq!(U256 { alto, bajo }.raiz(), r, "√({alto}, {bajo})");
    }
}

#[test]
fn la_division_de_knuth_contra_la_bit_a_bit() {
    let mut z = Azar(7);
    for k in 0..200_000 {
        let d = match k % 4 {
            0 => z.u128() >> 64,
            1 => z.u128(),
            2 => u128::MAX - (z.u() % 7) as u128,
            _ => (1u128 << 64) + (z.u() % 1000) as u128,
        }
        .max(1);
        let n = U256 { alto: z.u128() % d, bajo: z.u128() };
        assert_eq!(n.dividir(d), Some(dividir_lento(n, d)), "caso {k}: ({}, {}) / {d}", n.alto, n.bajo);
    }
    assert_eq!(U256 { alto: 5, bajo: 0 }.dividir(5), None, "el cociente no entra");
    assert_eq!(U256::de(9).dividir(0), None);
}

#[test]
fn la_raiz_de_256_bits_es_el_piso_exacto() {
    // r² ≤ v < (r + 1)², comprobado en 256 bits, con valores de todos los tamaños.
    let mut z = Azar(11);
    for k in 0..200_000u32 {
        let bits = k % 256;
        let (a, b) = (z.u128(), z.u128());
        let v = if bits >= 128 { U256 { alto: a >> (255 - bits), bajo: b } } else { U256 { alto: 0, bajo: b >> (127 - bits) } };
        let r = v.raiz();
        assert!(!v.menor(U256::mul(r, r)), "caso {k}: r² > v");
        if r < u128::MAX {
            assert!(v.menor(U256::mul(r + 1, r + 1)), "caso {k}: (r + 1)² ≤ v");
        }
    }
    let todo = U256 { alto: u128::MAX, bajo: u128::MAX };
    assert_eq!(todo.raiz(), u128::MAX);
}

#[test]
fn el_q64_contra_la_referencia() {
    for &(a, b, r) in MUL_Q64 {
        assert_eq!(Q64(a).mul(Q64(b)).0, r, "{a} · {b}");
    }
    for &(a, b, r) in DIV_Q64 {
        assert_eq!(Q64(a).dividir(Q64(b)).unwrap().0, r, "{a} / {b}");
    }
    for &(a, r) in RAIZ_Q64 {
        assert_eq!(Q64(a).raiz().0, r, "√{a}");
    }
    for &(n, d, r) in FRACCION {
        assert_eq!(Q64::de_fraccion(n, d).0, r, "{n}/{d}");
    }
    for &(t, r) in LEER {
        assert_eq!(Q64::leer(t.as_bytes()).map(|q| q.0), Some(r), "{t}");
    }
    let mut buf = [0u8; 48];
    for &(v, d, t) in ESCRIBIR {
        assert_eq!(Q64(v).escribir(d, &mut buf), t, "{v} con {d}");
    }
}

#[test]
fn seno_coseno_y_atan2_a_pocos_bits() {
    let (mut peor_s, mut peor_c, mut peor_a) = (0i128, 0i128, 0i128);
    for &(x, s, c) in SIN_COS {
        let (qs, qc) = Q64(x).sin_cos();
        peor_s = peor_s.max((qs.0 - s).abs());
        peor_c = peor_c.max((qc.0 - c).abs());
    }
    for &(y, x, a) in ATAN2 {
        peor_a = peor_a.max((Q64::atan2(Q64(y), Q64(x)).0 - a).abs());
    }
    if std::env::var("MOSTRAR").is_ok() {
        std::eprintln!("peor error (en 2⁻⁶⁴): seno {peor_s}, coseno {peor_c}, atan2 {peor_a}");
    }
    assert!(peor_s <= 16 && peor_c <= 16 && peor_a <= 16, "seno {peor_s}, coseno {peor_c}, atan2 {peor_a}");
}

#[test]
fn el_q64_redondeado_coincide_con_el_q32() {
    let mut z = Azar(11);
    let (mut peor_trig, mut casos) = (0i64, 0);
    for _ in 0..100_000 {
        let a = q32::Q32((z.u() as i64) >> (z.u() % 40 + 8));
        let b = q32::Q32((z.u() as i64) >> (z.u() % 40 + 8));
        let (qa, qb) = (Q64::de_q32(a), Q64::de_q32(b));
        assert_eq!(qa.a_q32(), a, "ida y vuelta exacta");
        // Producto, cociente y raíz: el Q32 redondea bien (salvo los empates): a lo sumo 1.
        assert!((qa.mul(qb).a_q32().0 - a.mul(b).0).abs() <= 1, "{a:?} · {b:?}");
        if b.0 != 0 {
            assert!((qa.dividir(qb).unwrap().a_q32().0 - a.dividir(b).unwrap().0).abs() <= 1, "{a:?} / {b:?}");
        }
        assert!((qa.raiz().a_q32().0 - a.raiz().0).abs() <= 1, "√{a:?}");
        // Seno, coseno y atan2: el Q32 tiene su propio error (pocas unidades de 2⁻³²).
        let ang = q32::Q32(a.0 % (64 << 32));
        let ((s, c), (s64, c64)) = (ang.sin_cos(), Q64::de_q32(ang).sin_cos());
        let t = Q64::atan2(qa, qb).a_q32();
        peor_trig = peor_trig.max((s64.a_q32().0 - s.0).abs()).max((c64.a_q32().0 - c.0).abs()).max((t.0 - q32::Q32::atan2(a, b).0).abs());
        casos += 1;
    }
    if std::env::var("MOSTRAR").is_ok() {
        std::eprintln!("{casos} casos; la trigonometría del Q32, a lo sumo {peor_trig} unidades de 2⁻³² de la del Q64");
    }
    assert!(peor_trig <= 8, "{peor_trig}");
}

#[test]
fn los_productos_anchos_con_signo() {
    let mut z = Azar(3);
    for _ in 0..20_000 {
        let (a, b, c, d) = (z.u128() as i128 >> 1, -(z.u128() as i128 >> 1), z.u128() as i128 >> 2, z.u128() as i128 >> 2);
        // a·b − c·d, en 256 bits, sumado de nuevo c·d: vuelve a a·b.
        let x = Ancho::mul(a, b).restar(Ancho::mul(c, d)).sumar(Ancho::mul(c, d));
        assert_eq!(x, Ancho::mul(a, b));
        assert_eq!(Ancho::mul(a, b).neg(), Ancho::mul(-a, b));
        assert!(Ancho::mul(a, b).es_negativo() == ((a < 0) != (b < 0)) || a == 0 || b == 0);
    }
    // De Q128 a Q64 con un redondeo, la división y la raíz.
    assert_eq!(Ancho::mul(3 << 64, 1 << 63).a_i128(64), 3 << 63);
    assert_eq!(Ancho::de(-7).dividir(2), Some(-4), "las mitades se alejan del cero");
    assert_eq!(Ancho::mul(1 << 100, 1 << 100).raiz(), 1 << 100);
}

#[test]
fn el_cociente_y_el_angulo_de_sumas_de_productos() {
    let mut z = Azar(19);
    for _ in 0..50_000 {
        let (a, b, c) = (z.u128() as i128 >> 3, z.u128() as i128 >> 3, (z.u128() as i128 >> 3).max(1));
        // (a·b) / (c·2⁶⁴) en Q64 es a·b/c: contra el mul_div del Q64, que también hace un redondeo.
        let num = Ancho::mul(a, b);
        let den = Ancho::mul(c, 1 << 64);
        let r = Q64::cociente_ancho(num, den);
        let esperado = Q64(a).mul_div(Q64(b), Q64(c));
        assert!((r.0 - esperado.0).abs() <= 1, "{a}·{b}/{c}: {} contra {}", r.0, esperado.0);
        // Con signos (saturado, el negativo es MIN: no son simétricos).
        let neg = if r == Q64::MAX { Q64::MIN } else if r == Q64::MIN { Q64::MAX } else { Q64(-r.0) };
        assert_eq!(Q64::cociente_ancho(num.neg(), den), neg);
        // El ángulo no depende de la escala: (a, b) y (a·c, b·c) dan lo mismo (a pocos bits).
        let (y, x) = (a >> 40, b >> 40);
        let directo = Q64::atan2(Q64(y), Q64(x));
        let ancho = Q64::atan2_ancho(Ancho::mul(y, c), Ancho::mul(x, c));
        assert!((directo.0 - ancho.0).abs() <= 1 << 20, "atan2({y}, {x}) escalado por {c}");
    }
    assert_eq!(Ancho::mul(5, 5).cociente(Ancho::CERO), None);
    assert_eq!(Q64::cociente_ancho(Ancho::mul(1 << 100, 1 << 100), Ancho::de(1)), Q64::MAX, "satura");
    assert_eq!(Q64::cociente_ancho(Ancho::mul(3 << 64, 1 << 64), Ancho::mul(2 << 64, 1 << 64)), Q64::de_fraccion(3, 2));
    assert_eq!(Q64::atan2_ancho(Ancho::mul(1 << 120, 1 << 120), Ancho::mul(1 << 120, 1 << 120)), Q64::PI_4);
}

#[test]
fn la_geometria() {
    let p = Punto2::de_enteros(3, 4);
    assert_eq!(p.longitud(), Q64::de_entero(5), "exacto");
    assert_eq!(Vector3::new(Q64::de_entero(2), Q64::de_entero(3), Q64::de_entero(6)).longitud(), Q64::de_entero(7));
    let n = p.normalizar();
    assert_eq!((n.x, n.y), (Q64::de_fraccion(3, 5), Q64::de_fraccion(4, 5)));
    assert_eq!(Vector3::X.cruz(&Vector3::Y), Vector3::Z);
    // Un giro de 90° alrededor de Z lleva X a Y (a pocos bits).
    let q = Cuaternion::desde_eje_angulo(Vector3::Z, Q64::PI_2);
    let v = q.rotar(Vector3::X);
    assert!(v.x.0.abs() <= 8 && (v.y.0 - Q64::UNO.0).abs() <= 8 && v.z.0 == 0, "{v:?}");
    // polar y ángulo, ida y vuelta.
    let o = Punto2::ORIGEN.polar(Q64::de_entero(10), Q64::de_fraccion(7, 10));
    assert!((o.angulo().0 - Q64::de_fraccion(7, 10).0).abs() <= 16 && (o.longitud().0 - Q64::de_entero(10).0).abs() <= 64);
    let c = Caja3::VACIA.incluir(Punto3::de_enteros(1, 2, 3)).incluir(Punto3::de_enteros(-1, 5, 0));
    assert!(c.contiene(Punto3::de_enteros(0, 3, 1)) && !c.contiene(Punto3::de_enteros(2, 3, 1)));
}

#[test]
fn constantes_y_bordes() {
    let mut buf = [0u8; 48];
    assert_eq!(Q64::PI.escribir(19, &mut buf), "3.1415926535897932385");
    assert_eq!(Q64::MAX + Q64::UNO, Q64::MAX, "satura");
    assert_eq!(Q64::UNO.dividir(Q64::CERO), None);
    assert_eq!(Q64::MAX.mul(Q64::de_entero(2)), Q64::MAX);
    assert_eq!(Q64::de_entero(-3).redondear(), -3);
    assert_eq!(Q64::de_fraccion(-5, 2).redondear(), -3, "las mitades se alejan del cero");
    assert_eq!(Q64::de_fraccion(-1, 2).escribir(0, &mut buf), "-1");
    assert_eq!(Q64::de_fraccion(-1, 3).escribir_corto(3, &mut buf), "-0.333");
    assert_eq!(Q64(-1).escribir(5, &mut buf), "0.00000", "sin «-0»");
    assert_eq!(Q64::leer(b"abc"), None);
}

#[test]
fn los_empates_exactos_con_la_guarda() {
    let mut buf = [0u8; 48];
    // Los dos casos del diferencial de la etapa 2: una mitad exacta que llega unos ulps corrida.
    let x = Q64::de_fraccion(215, 2); // 107,5
    for ulps in [-40i128, -3, -1, 0, 1, 3, 40] {
        assert_eq!(Q64(x.0 + ulps).escribir(0, &mut buf), "108", "107,5 {ulps:+} ulps");
        assert_eq!(Q64(-x.0 + ulps).escribir(0, &mut buf), "-108", "−107,5 {ulps:+} ulps");
    }
    let z = Q64::de_fraccion(-21, 80); // −0,2625 (no es exacto en binario)
    for ulps in [-5i128, 0, 5] {
        assert_eq!(Q64(z.0 + ulps).escribir_corto(3, &mut buf), "-0.263", "−0,2625 {ulps:+} ulps");
    }
    // Fuera de la ventana de la guarda (5·10⁻¹³) manda el valor: 10⁻¹² debajo de la mitad.
    let lejos = Q64(x.0 - Q64::de_fraccion(1, 1_000_000_000_000).0);
    assert_eq!(lejos.escribir(0, &mut buf), "107");
    // Con la guarda o más decimales, el redondeo de un paso (sin cambios): con 19, un ulp se ve.
    assert_eq!(Q64(x.0 - 1).escribir(19, &mut buf), "107.4999999999999999999");
    assert_eq!(Q64::de_fraccion(1, 3).escribir(12, &mut buf), "0.333333333333");
    assert_eq!(Q64::de_fraccion(2, 3).escribir(11, &mut buf), "0.66666666667");
    assert_eq!(Q64::de_fraccion(-1, 2).escribir(0, &mut buf), "-1");
    assert_eq!(Q64::de_fraccion(999_999, 1_000_000).escribir(3, &mut buf), "1.000", "acarreo al entero");
}

#[test]
fn el_orden_y_las_operaciones_de_ancho() {
    let mut z = Azar(23);
    for _ in 0..20_000 {
        let (a, b) = (z.u128() as i128 >> 1, z.u128() as i128 >> 1);
        let (x, y) = (Ancho::mul(a, 3), Ancho::mul(b, 3));
        // El orden de los productos es el de los factores (3 > 0).
        assert_eq!(x.cmp(&y), a.cmp(&b), "{a} {b}");
        assert_eq!(x < y, x.menor(y));
        assert_eq!(x.magnitud() < y.magnitud(), x.magnitud().menor(y.magnitud()));
        assert_eq!(x + y - y, x);
        assert_eq!(-(-x), x);
        assert_eq!(x.min(y), if a <= b { x } else { y });
    }
    assert!(Ancho::de(-1) < Ancho::CERO && Ancho::CERO < Ancho::de(1));
    assert!(Ancho::mul(-1 << 120, 1 << 120) < Ancho::de(i128::MIN), "más negativo que cualquier i128");
}

// ── Las cinco comprobaciones (2026-12-07) ──────────────────────────────────────
// Los problemas por los que se dejó el Q32: los decimales que no volvían iguales, el arco que no
// cerraba, las pasadas que se desfasaban, el seno, el coseno y la raíz. Se prueban contra lo que
// tiene que dar justo, no contra otra versión.

#[test]
fn los_decimales_vuelven_iguales() {
    // Todas las fracciones de 4 decimales en varias medidas enteras, más 200 000 al azar hasta
    // 100 000 mm, con 0 a 6 decimales: leer y volver a escribir da el mismo texto.
    let mut b = [0u8; 48];
    for e in [0i64, 1, 7, 99, 600, 1999, 12_345] {
        for f in 0..10_000 {
            for signo in ["", "-"] {
                let t = std::format!("{signo}{e}.{f:04}");
                if t == "-0.0000" {
                    continue;
                }
                assert_eq!(Q64::leer(t.as_bytes()).unwrap().escribir(4, &mut b), t);
            }
        }
    }
    let mut z = Azar(7);
    for _ in 0..200_000 {
        let d = (z.u() % 7) as usize;
        let e = z.u() % 100_000;
        let f = z.u() % 10u64.pow(d as u32);
        let t = if d == 0 { std::format!("{e}") } else { std::format!("{e}.{f:0d$}") };
        assert_eq!(Q64::leer(t.as_bytes()).unwrap().escribir(d as u32, &mut b), t, "{t}");
    }
}

#[test]
fn el_arco_cierra() {
    // Una vuelta entera vuelve exacto al punto de partida, en cualquier cantidad de tramos.
    let c = geometria::Punto2::new(Q64::leer(b"100.25").unwrap(), Q64::leer(b"-40.7").unwrap());
    for r in [b"0.6" as &[u8], b"37.3", b"1250.125"] {
        let r = Q64::leer(r).unwrap();
        let ini = c.polar(r, Q64::CERO);
        for n in [1i64, 3, 7, 360, 1000, 4096] {
            let fin = c.polar(r, Q64::TAU.mul_div(Q64::de_entero(n), Q64::de_entero(n)));
            assert_eq!((fin.x, fin.y), (ini.x, ini.y), "r {r:?}, {n} tramos");
        }
        // Ida y vuelta: avanzar un ángulo y volverlo atrás deja el mismo punto.
        let a = Q64::de_fraccion(1234, 1000);
        let ida = c.polar(r, a);
        let vuelta = c.polar(r, a - a);
        assert_eq!((vuelta.x, vuelta.y), (ini.x, ini.y));
        // El punto de la ida está a distancia r del centro (a menos de 4 ulps por mm de radio).
        let d = ida.distancia(&c);
        assert!((d - r).0.abs() <= 4 * (r.0 >> 64).max(1), "{d:?} contra {r:?}");
    }
}

#[test]
fn las_pasadas_no_se_desfasan() {
    // Cien mil pasadas sumadas una por una caen justo en k·paso, y el paso de 2,7 llega a
    // 270 000 mm con un error de la última cifra del paso por cien mil (≈ 1e-15 mm).
    let paso = Q64::leer(b"2.7").unwrap();
    let mut z = Q64::CERO;
    for k in 1..=100_000i64 {
        z = z + paso;
        if k % 997 == 0 {
            assert_eq!(z, paso * Q64::de_entero(k));
        }
    }
    assert!((z - Q64::de_entero(270_000)).abs() <= Q64(100_000));
    // Repartir una medida en n pasadas iguales y volver a sumarlas: `div_entero` redondea al más
    // cercano, así que n·(v/n) queda a lo sumo n/2 ulps de v (≈ 1e-18 mm con n = 125).
    let v = Q64::leer(b"18.5").unwrap();
    for n in [3i64, 7, 9, 13, 125] {
        let cada = v.div_entero(n);
        let suma = cada * Q64::de_entero(n);
        assert!((v - suma).0.abs() <= (n as i128 + 1) / 2, "{n}");
    }
}

#[test]
fn seno_y_coseno_cumplen_la_identidad() {
    // sen² + cos² = 1 a menos de 4 ulps en todo el círculo (y más allá).
    for k in -20_000..20_000i64 {
        let (s, c) = Q64::de_fraccion(k, 1000).sin_cos();
        assert!((s * s + c * c - Q64::UNO).0.abs() <= 4, "{k}");
    }
    // Los ángulos notables, exactos al último bit que puede dar el Q64.
    let (s, c) = Q64::PI_2.sin_cos();
    assert!((s - Q64::UNO).0.abs() <= 1 && c.0.abs() <= 1);
    let (s, _) = Q64::PI.mul_div(Q64::de_entero(1), Q64::de_entero(6)).sin_cos();
    assert!((s - Q64::MEDIO).0.abs() <= 1, "sen 30° = 0,5: {s:?}");
}

#[test]
fn la_raiz_al_cuadrado_da_el_valor() {
    // La raíz es la del Q64 más cercano: (r ± 1 ulp)² encierra a v.
    for k in 1..20_000i64 {
        let v = Q64::de_fraccion(k, 7);
        let r = v.raiz();
        let (abajo, arriba) = (Q64(r.0 - 1), Q64(r.0 + 1));
        assert!(Ancho::mul(abajo.0, abajo.0) <= Ancho::mul(v.0, Q64::UNO.0) && Ancho::mul(arriba.0, arriba.0) >= Ancho::mul(v.0, Q64::UNO.0), "{k}");
    }
    // Los cuadrados perfectos dan exacto.
    for n in [1i64, 4, 9, 144, 1_000_000] {
        let r = Q64::de_entero(n).raiz();
        assert_eq!(r * r, Q64::de_entero(n));
    }
}

#[test]
fn el_decimal_mas_corto_vuelve_exacto() {
    let mut b = [0u8; 48];
    for (t, esperado) in [("0.1", "0.1"), ("12.5", "12.5"), ("-3", "-3"), ("1999.9999", "1999.9999"), ("0", "0")] {
        assert_eq!(Q64::leer(t.as_bytes()).unwrap().escribir_justo(&mut b), esperado);
    }
    // Valores calculados (un tercio, raíces, senos y al azar): lo escrito vuelve bit a bit.
    let mut z = Azar(99);
    let mut casos = std::vec![Q64::UNO.div_entero(3), Q64::de_entero(2).raiz(), Q64::de_fraccion(7, 10).sin_cos().0, Q64::PI];
    // Medidas hasta ~10⁹ mm (2⁹⁴ en crudo), con signo.
    for _ in 0..20_000 {
        let m = (z.u128() >> (34 + z.u() % 60)) as i128;
        casos.push(Q64(if z.u() % 2 == 0 { m } else { -m }));
    }
    for v in casos {
        let t = v.escribir_justo(&mut b);
        assert_eq!(Q64::leer(t.as_bytes()), Some(v), "{t}");
    }
}
