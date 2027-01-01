//! Las pruebas del procedimiento: cada orden contra lo que da a mano, y cada falla con su renglón.

extern crate std;
use super::*;
use std::vec::Vec;

// ── RECORRE: la suma, como la tabla de Pitágoras ─────────────────────────────────────────────

/// Lo que llevo (0 o 1) × cifra × cifra. En el cruce: la cifra que se escribe y lo que me llevo.
const SUMA: [u16; 200] = {
    let mut t = [0u16; 200];
    let mut i = 0;
    while i < 200 {
        let (llevo, a, b) = (i / 100, (i / 10) % 10, i % 10);
        let s = llevo + a + b;
        t[i] = casilla((s % 10) as u16, (s / 10) as u16);
        i += 1;
    }
    t
};

/// A en 0..17, B en 18..35 (la cifra más chica a la derecha); el resultado en 36..53 y lo que
/// me llevo al final, en 54.
const W_SUMA: &str = "
# de derecha a izquierda, cifra por cifra, llevando
RECORRE suma 17 0 -1 LEE 0 18 ESCRIBE 36 LLEVA 0 54
";

fn sumar(a: u64, b: u64) -> u128 {
    let mut l = [0i128; 64];
    let (mut x, mut y) = (a, b);
    for i in (0..18).rev() {
        l[i] = (x % 10) as i128;
        l[18 + i] = (y % 10) as i128;
        x /= 10;
        y /= 10;
    }
    correr(W_SUMA, &[("suma", 10, &SUMA)], &mut l).unwrap();
    l[36..54].iter().fold(l[54] as u128, |n, &c| n * 10 + c as u128)
}

#[test]
fn la_suma_da_exacto() {
    for (a, b) in [(0, 0), (1, 1), (999_999_999_999_999_999, 1), (123_456_789_012_345_678, 876_543_210_987_654_321), (42, 999_999_999_999_999_958)] {
        assert_eq!(sumar(a, b), a as u128 + b as u128, "{a} + {b}");
    }
    // Mil casos que salen de una cuenta fija (siempre los mismos).
    let mut s: u64 = 0x2545_F491_4F6C_DD1D;
    for _ in 0..1000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let (a, b) = (s % 1_000_000_000_000_000_000, (s >> 3) % 1_000_000_000_000_000_000);
        assert_eq!(sumar(a, b), a as u128 + b as u128);
    }
}

#[test]
fn lo_que_esta_mal_se_dice_con_su_renglon() {
    let mut l = [0i128; 64];
    let t: &[Tabla] = &[("suma", 10, &SUMA)];
    assert_eq!(correr("\nSUMAR 1 2", t, &mut l), Err(Falla::OrdenDesconocida(2)));
    assert_eq!(correr("RECORRE resta 17 0 -1 LEE 0 18 ESCRIBE 36 LLEVA 0 54", t, &mut l), Err(Falla::TablaDesconocida(1)));
    assert_eq!(correr("RECORRE suma 17 0 -1 LEE 0 18 ESCRIBE 60 LLEVA 0 54", t, &mut l), Err(Falla::FueraDeLugares(1)));
    assert_eq!(correr("RECORRE suma 17 0 -1 LEE 0 18", t, &mut l), Err(Falla::Falta(1)));
    assert_eq!(correr("RECORRE suma 17 0 x LEE 0 18 ESCRIBE 36 LLEVA 0 54", t, &mut l), Err(Falla::NumeroMalo(1)));
    assert_eq!(correr("RECORRE suma 0 0 1 LEE 0 1 2 3 4 5 6 7 8 ESCRIBE 36 LLEVA 0 54", t, &mut l), Err(Falla::DemasiadasLecturas(1)));
    // Una cifra que no está en la base de la tabla (10): se dice, no se lee otra casilla.
    l[17] = 10;
    assert_eq!(correr(W_SUMA, t, &mut l), Err(Falla::FueraDeTabla(3)));
    l[17] = -1;
    assert_eq!(correr(W_SUMA, t, &mut l), Err(Falla::FueraDeTabla(3)));
    // Lo que se lleva al empezar se sale de la tabla.
    l[17] = 0;
    assert_eq!(correr("RECORRE suma 17 0 -1 LEE 0 18 ESCRIBE 36 LLEVA 2 54", t, &mut l), Err(Falla::FueraDeTabla(1)));
}

// ── UBICA: resolver es ubicar ───────────────────────────────────────────────────────────────

#[test]
fn ubicar_mira_la_hoja() {
    // Una hoja de 4 × 3 en 0..12 con su número en cada lugar; dos preguntas (fila, columna) desde 20.
    let mut l = [0i128; 40];
    for i in 0..12 {
        l[i] = 100 + i as i128;
    }
    l[20..23].copy_from_slice(&[2, 1, 0]);
    l[23..26].copy_from_slice(&[0, 3, 0]);
    correr("UBICA 20 23 3 FILA 0 COLUMNA 1 EN 0 4 ESCRIBE 2", &[], &mut l).unwrap();
    assert_eq!((l[22], l[25]), (109, 103));
    // Una columna fuera del ancho, o negativa: se dice.
    l[24] = 4;
    assert_eq!(correr("UBICA 20 23 3 FILA 0 COLUMNA 1 EN 0 4 ESCRIBE 2", &[], &mut l), Err(Falla::FueraDeLugares(1)));
    l[24] = -1;
    assert_eq!(correr("UBICA 20 23 3 FILA 0 COLUMNA 1 EN 0 4 ESCRIBE 2", &[], &mut l), Err(Falla::FueraDeLugares(1)));
}

// ── DESPLIEGA: la secuencia puesta en cada lugar de la lista ────────────────────────────────

/// El índice en 10 (3 lugares por símbolo), la hoja en 20 (pasos de 3 lugares), la lista de
/// símbolos en 0, la lista DONDE en 60 y la salida desde 100.
#[test]
fn desplegar_corre_la_secuencia() {
    // Un tercio y dos tercios de milímetro en Q64: no caen en ningún decimal, y salen exactos.
    let tercio = (1i128 << 64) / 3;
    let mut l = std::vec![0i128; 200];
    l[10 + 3..10 + 9].copy_from_slice(&[0, 2, 0, 2, 1, 7]);
    l[20..29].copy_from_slice(&[5, 0, 0, 6, 0, -tercio, 8, 1, 1]);
    l[0..3].copy_from_slice(&[1, 2, 2]);
    l[60..66].copy_from_slice(&[tercio, 2 * tercio, -tercio, 0, 1 << 100, -(1 << 100)]);
    correr("DESPLIEGA 0 2 1 EN 10 20 3 CORRE 1 2 ESCRIBE 100 LLEVA 4 99 CUENTA 98 DONDE 60", &[], &mut l).unwrap();
    // El símbolo 1: sus dos pasos corridos por lo que llevo (4) y por su lugar (tercio, dos tercios).
    assert_eq!(&l[100..106], &[5, 4 + tercio, 4 + 2 * tercio, 6, 4 + tercio, 4 + tercio]);
    // El símbolo 2 (un paso; avanza 7): corrido por lo que llevo y por su lugar.
    assert_eq!(&l[106..109], &[8, 1 + 4 - tercio, 1 + 4]);
    assert_eq!(&l[109..112], &[8, 1 + 4 + 7 + (1 << 100), 1 + 4 + 7 - (1 << 100)]);
    assert_eq!((l[98], l[99]), (4, 4 + 14));
    // Sin DONDE, solo lo que llevo.
    let mut m = l.clone();
    correr("DESPLIEGA 0 0 1 EN 10 20 3 CORRE 2 ESCRIBE 100 LLEVA 0 99 CUENTA 98", &[], &mut m).unwrap();
    assert_eq!(&m[100..106], &[5, 0, 0, 6, 0, -tercio]);
}

#[test]
fn desplegar_mal_puesto_se_dice() {
    let mut l = std::vec![0i128; 100];
    l[10 + 3..10 + 6].copy_from_slice(&[0, 1, 0]);
    l[0] = 1;
    l[20..26].copy_from_slice(&[5, 1, 2, 3, 0, 0]);
    // La lista se sale de los lugares.
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 40 LLEVA 0 99 CUENTA 98 DONDE 99", &[], &mut l), Err(Falla::FueraDeLugares(1)));
    // Otra palabra en lugar de DONDE, o DONDE sin lista.
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 40 LLEVA 0 99 CUENTA 98 DONDE", &[], &mut l), Err(Falla::Falta(1)));
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 40 LLEVA 0 99 CUENTA 98 ADONDE 60", &[], &mut l), Err(Falla::Falta(1)));
    // La salida no entra.
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 96 LLEVA 0 99 CUENTA 98", &[], &mut l), Err(Falla::FueraDeLugares(1)));
    // Un símbolo que no está en el índice.
    l[0] = 1000;
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 40 LLEVA 0 99 CUENTA 98", &[], &mut l), Err(Falla::FueraDeLugares(1)));
    // Una suma que no entra en la casilla.
    l[0] = 1;
    l[21] = i128::MAX;
    assert_eq!(correr("DESPLIEGA 0 0 1 EN 10 20 6 CORRE 1 2 ESCRIBE 40 LLEVA 1 99 CUENTA 98", &[], &mut l), Err(Falla::FueraDeLugares(1)));
}

// ── CAMINA: el camino lo da la forma ────────────────────────────────────────────────────────

/// Por el borde, con la mano izquierda en la pared: la dirección que llevo × los cuatro vecinos.
const BORDE: [u16; 80] = {
    let mut t = [0u16; 80];
    let mut i = 0;
    while i < 80 {
        let (dir, vecinos) = (i / 16, i % 16);
        let mut nueva = QUIETO;
        let mut intento = 0;
        while intento < 4 {
            if dir == ARRANQUE as usize {
                let d = intento;
                if vecinos & (1 << d) != 0 && vecinos & (1 << ((d + 3) % 4)) == 0 {
                    nueva = d as u16;
                    break;
                }
            } else {
                let d = (dir + 3 + intento) % 4; // izquierda, derecho, derecha, atrás
                if vecinos & (1 << d) != 0 {
                    nueva = d as u16;
                    break;
                }
            }
            intento += 1;
        }
        t[i] = casilla(0, nueva);
        i += 1;
    }
    t
};

const W: i64 = 12;
const H: i64 = 9;

#[test]
fn caminar_da_la_vuelta_al_borde() {
    // Un rectángulo lleno de 6 × 4 en una hoja de 12 × 9 (en 0..108); el camino desde 200, la hoja
    // de lo pisado desde 400, la lista de caminos en 150.
    let mut l = std::vec![0i128; 600];
    for y in 2..6 {
        for x in 3..9 {
            l[(y * W + x) as usize] = 1;
        }
    }
    let w = std::format!("CAMINA borde 0 {W} {H} DESDE 0 ESCRIBE 200 CUENTA 199 PISA 400 AGREGA 150");
    correr(&w, &[("borde", 4, &BORDE)], &mut l).unwrap();
    let n = l[199] as usize;
    assert_eq!(n, 2 * (6 + 4) - 4);
    assert_eq!((l[150], l[151]), (1, n as i128));
    let pasos: Vec<i64> = l[200..200 + n].iter().map(|&p| p as i64).collect();
    for (i, &p) in pasos.iter().enumerate() {
        let q = pasos[(i + 1) % n];
        assert_eq!((p % W).abs_diff(q % W) + (p / W).abs_diff(q / W), 1, "salto de {p} a {q}");
        let (x, y) = (p % W, p / W);
        assert!(x == 3 || x == 8 || y == 2 || y == 5, "{p} no es del borde");
        assert_eq!(l[400 + p as usize], 1);
    }
    // Otra vez con AGREGA: va detrás del primero.
    correr(&w, &[("borde", 4, &BORDE)], &mut l).unwrap();
    assert_eq!((l[150], l[152]), (2, n as i128));
    assert_eq!(&l[200 + n..200 + 2 * n], &l[200..200 + n].to_vec()[..]);
    // Una hoja vacía: cero pasos.
    let mut v = std::vec![0i128; 600];
    correr(&w, &[("borde", 4, &BORDE)], &mut v).unwrap();
    assert_eq!((v[199], v[150], v[151]), (0, 1, 0));
}

#[test]
fn caminar_mal_puesto_se_dice() {
    let t: &[Tabla] = &[("borde", 4, &BORDE)];
    let w = std::format!("CAMINA borde 0 {W} {H} DESDE 0 ESCRIBE 200 CUENTA 199 PISA 400");
    // Pegado al marco.
    let mut l = std::vec![0i128; 600];
    l[(W + 0) as usize] = 1;
    assert_eq!(correr(&w, t, &mut l), Err(Falla::TocaElMarco(1)));
    // Un lugar de la figura que no es 0 ni 1.
    let mut l = std::vec![0i128; 600];
    l[(3 * W + 3) as usize] = 2;
    assert_eq!(correr(&w, t, &mut l), Err(Falla::NoEsFigura(1)));
    // Una tabla de caminar que no es de 4 ni de 8 vecinos.
    assert_eq!(correr(&w, &[("borde", 3, &BORDE)], &mut std::vec![0i128; 600]), Err(Falla::FueraDeTabla(1)));
    // Una tabla que da una dirección que no existe.
    let mala = [casilla(0, 6); 80];
    let mut l = std::vec![0i128; 600];
    l[(3 * W + 3) as usize] = 1;
    l[(3 * W + 4) as usize] = 1;
    assert_eq!(correr(&w, &[("borde", 4, &mala)], &mut l), Err(Falla::FueraDeTabla(1)));
    // Otra palabra en lugar de AGREGA.
    assert_eq!(correr(&std::format!("{w} SUMA 150"), t, &mut std::vec![0i128; 600]), Err(Falla::Falta(1)));
}

// ── REPITE, BLOQUE y los lugares con nombre ─────────────────────────────────────────────────

const COPIA: [u16; 2] = [casilla(0, 0), casilla(1, 0)];
/// Resta uno a lo que lee (de 0 a 9; el 0 queda en 0).
const MENOS_UNO: [u16; 10] = {
    let mut t = [0u16; 10];
    let mut i = 1;
    while i < 10 {
        t[i] = casilla(i as u16 - 1, 0);
        i += 1;
    }
    t
};

#[test]
fn repetir_hasta_cero() {
    let mut l = [0i128; 64];
    l[10] = 7;
    correr("REPITE 9\nRECORRE menos 10 10 1 LEE 0 ESCRIBE 0 LLEVA 0 20\nHASTA CERO 10\n", &[("menos", 10, &MENOS_UNO)], &mut l).unwrap();
    assert_eq!(l[10], 0);
    // El lugar 10 nunca baja a cero: después de 5 vueltas, lo dice.
    let mut l = [0i128; 64];
    l[10] = 1;
    let w = "REPITE 5\nRECORRE copia 0 0 1 LEE 0 ESCRIBE 1 LLEVA 0 20\nHASTA CERO 10\n";
    assert_eq!(correr(w, &[("copia", 2, &COPIA)], &mut l), Err(Falla::NoTermina(1)));
    // Sin su HASTA, también.
    assert_eq!(correr("REPITE 5\nRECORRE copia 0 0 1 LEE 0 ESCRIBE 1 LLEVA 0 20\n", &[("copia", 2, &COPIA)], &mut l), Err(Falla::Falta(1)));
    // Uno dentro de otro: 3 × 2 vueltas corren la copia un lugar más cada vez.
    let mut l = [0i128; 64];
    l[0] = 1;
    l[30] = 3;
    let w = "LUGAR N 31\nREPITE 5 VECES 30\nN 2\nREPITE 5 VECES N\nRECORRE copia 0 8 1 LEE 0 ESCRIBE 1 LLEVA 0 20\nHASTA\nHASTA\n";
    correr(w, &[("copia", 2, &COPIA)], &mut l).unwrap();
    assert_eq!(&l[0..10], &[1; 10]);
}

#[test]
fn el_bloque_con_nombre_y_sus_errores() {
    let t: &[Tabla] = &[("copia", 2, &COPIA)];
    let mut l = [0i128; 64];
    // El bloque no se corre al pasar: solo donde dice HACE.
    l[0] = 1;
    let w = "BLOQUE correr_uno\nRECORRE copia 0 1 1 LEE 0 ESCRIBE 1 LLEVA 0 60\nFIN\nHACE correr_uno\n";
    correr(w, t, &mut l).unwrap();
    assert_eq!(&l[0..3], &[1, 1, 1]);
    let mut l = [0i128; 64];
    l[0] = 1;
    correr("BLOQUE correr_uno\nRECORRE copia 0 1 1 LEE 0 ESCRIBE 1 LLEVA 0 60\nFIN\n", t, &mut l).unwrap();
    assert_eq!(&l[0..3], &[1, 0, 0], "sin HACE no pasa nada");
    assert_eq!(correr("HACE nada\n", t, &mut l), Err(Falla::BloqueDesconocido(1)));
    assert_eq!(correr("BLOQUE a\nHACE a\nFIN\nHACE a\n", t, &mut l), Err(Falla::DemasiadoHondo(2)));
    assert_eq!(correr("BLOQUE a\nRECORRE copia 0 1 1 LEE 0 ESCRIBE 1 LLEVA 0 60\n", t, &mut l), Err(Falla::Falta(1)));
}

#[test]
fn el_valor_puesto_y_sus_errores() {
    let t: &[Tabla] = &[("copia", 2, &COPIA)];
    let mut l = [0i128; 64];
    // Un valor de la casilla entera: una medida en Q64 entra tal cual.
    let grande = (123i128 << 64) + 7;
    correr(&std::format!("LUGAR ALTO 5\nALTO {grande}\n"), t, &mut l).unwrap();
    assert_eq!(l[5], grande);
    assert_eq!(correr("LUGAR ALTO 5\nALTO medio\n", t, &mut l), Err(Falla::NumeroMalo(2)));
    assert_eq!(correr("LUGAR ALTO 500\nALTO 1\n", t, &mut l), Err(Falla::FueraDeLugares(2)));
    // Un nombre sin LUGAR es una orden desconocida; VECES con un nombre que no existe, también se dice.
    assert_eq!(correr("RADIO 3\n", t, &mut l), Err(Falla::OrdenDesconocida(1)));
    assert_eq!(correr("REPITE 5 VECES NADA\nHASTA\n", t, &mut l), Err(Falla::LugarDesconocido(1)));
    // Más vueltas que el tope.
    assert_eq!(correr("LUGAR V 10\nV 9\nREPITE 5 VECES V\nHASTA\n", t, &mut l), Err(Falla::MasQueElTope(3)));
    // Cero vueltas: no corre nada.
    l[0] = 1;
    correr("LUGAR V 10\nV 0\nREPITE 5 VECES V\nRECORRE copia 0 0 1 LEE 0 ESCRIBE 1 LLEVA 0 60\nHASTA\n", t, &mut l).unwrap();
    assert_eq!(l[1], 0);
}

#[test]
fn la_memoria_la_da_quien_llama() {
    assert_eq!(bytes_memoria(1000), 16_000);
}
