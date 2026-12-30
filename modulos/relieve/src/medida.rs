//! La medida del acabado contra la pieza: la fresa se simula en continuo por cada movimiento de
//! corte (también entre celda y celda) y en cada celda se mira si su filo bajó de la altura de
//! la tabla. La tabla dice adónde baja la fresa con el eje en el centro de cada celda; entre dos
//! centros la máquina va en línea recta, y ahí puede meterse.

extern crate std;
use crate::fresa::{adonde_baja, largo_huella, Fresa, Punta, MAX_RADIO_CELDAS};
use crate::pasadas::{acabado, desbaste, Direccion, Filas, Mov};
use crate::texturas::Textura;
use crate::{largo_trabajo, Forma, FormaRelieve, Mezcla, Rejilla, Tabla, LIMITE_RELIEVE};
use motor::q64::{Punto2, Q64};
use std::vec;

fn f(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

/// Un relieve con cerros redondos, crestas en ángulo y una textura, en la memoria que se da.
fn relieve<'a>(r: Rejilla, a: &'a mut [Q64], d: &'a mut [i64], t: &'a mut [i64]) -> Tabla<'a> {
    let mut tabla = Tabla::nueva(r, a, d, t).unwrap();
    let caja = |x0: i64, y0: i64, x1: i64, y1: i64| [Punto2::de_enteros(x0, y0), Punto2::de_enteros(x1, y0), Punto2::de_enteros(x1, y1), Punto2::de_enteros(x0, y1)];
    let forma = |forma, altura, mezcla| FormaRelieve { forma, altura: Q64::de_entero(altura), base: Q64::CERO, mezcla };
    tabla.aplicar(&caja(-1, -1, 41, 41), &forma(Forma::Plano, 0, Mezcla::Sumar)).unwrap();
    tabla.aplicar(&caja(3, 3, 19, 19), &forma(Forma::Domo, 4, Mezcla::Mayor)).unwrap();
    tabla.aplicar(&caja(22, 4, 37, 18), &forma(Forma::Angulo(Q64::de_entero(40)), 5, Mezcla::Mayor)).unwrap();
    let rombo = [Punto2::de_enteros(10, 22), Punto2::de_enteros(19, 30), Punto2::de_enteros(10, 38), Punto2::de_enteros(2, 30)];
    tabla.aplicar(&rombo, &forma(Forma::Angulo(Q64::de_entero(60)), 6, Mezcla::Mayor)).unwrap();
    let textura = Forma::Textura(Textura::Martelado, Q64::de_entero(3), Q64::de_entero(30));
    tabla.aplicar(&caja(22, 22, 38, 38), &forma(textura, 2, Mezcla::Mayor)).unwrap();
    tabla
}

/// Cuánto se mete la fresa (mm, lo más hondo), en cuántas celdas de cuántas tocadas, y cuánto
/// material deja en promedio sobre la pieza (mm), recorriendo el acabado (o el desbaste sin
/// sobremetal, en niveles de 2 mm).
fn meterse(tabla: &Tabla, fresa: &Fresa, tan_medio: f64, direccion: Direccion, cada: usize, desbastar: bool) -> (f64, usize, usize, f64) {
    let r = &tabla.rejilla;
    let h = tabla.alturas();
    let mut z = vec![Q64::CERO; r.celdas()];
    let mut huella = vec![Q64::CERO; largo_huella(MAX_RADIO_CELDAS)];
    adonde_baja(tabla, fresa, direccion, &mut huella, &mut z).unwrap();
    let paso = f(r.paso);
    let radio = f(fresa.radio);
    let perfil = |dd: f64| -> Option<f64> {
        if dd > radio + 1e-12 {
            return None;
        }
        Some(match fresa.punta {
            Punta::Plana => 0.0,
            Punta::Bola => radio - (radio * radio - dd * dd).max(0.0).sqrt(),
            Punta::Toro(rc) => {
                let rc = f(rc);
                let plano = radio - rc;
                if dd <= plano { 0.0 } else { rc - (rc * rc - (dd - plano).powi(2)).max(0.0).sqrt() }
            }
            Punta::V(_) => dd / tan_medio,
        })
    };
    // Lo más bajo que llegó el filo sobre cada celda.
    let mut comido = vec![f64::INFINITY; r.celdas()];
    let k = (radio / paso) as isize + 1;
    let ox = f(r.origen.x);
    let oy = f(r.origen.y);
    let mut marcar = |ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64| {
        let largo = ((bx - ax).abs().max((by - ay).abs()) / paso * 16.0).ceil().max(1.0) as usize;
        for s in 0..=largo {
            let u = s as f64 / largo as f64;
            let (px, py, pz) = (ax + (bx - ax) * u, ay + (by - ay) * u, az + (bz - az) * u);
            let (ci, cj) = (((px - ox) / paso - 0.5).round() as isize, ((py - oy) / paso - 0.5).round() as isize);
            for dj in -k..=k {
                for di in -k..=k {
                    let (i, j) = (ci + di, cj + dj);
                    if i < 0 || j < 0 || i as usize >= r.nx || j as usize >= r.ny {
                        continue;
                    }
                    let (cx, cy) = (ox + (i as f64 + 0.5) * paso, oy + (j as f64 + 0.5) * paso);
                    if let Some(p) = perfil(((cx - px).powi(2) + (cy - py).powi(2)).sqrt()) {
                        let c = j as usize * r.nx + i as usize;
                        comido[c] = comido[c].min(pz + p);
                    }
                }
            }
        }
    };
    let mut en = (0.0, 0.0, 0.0);
    let mut cortando = false;
    let mut cada_mov = |m| match m {
        Mov::Retirar => cortando = false,
        Mov::Ir(p) => en = (f(p.x), f(p.y), f64::INFINITY),
        Mov::Bajar(zz) => {
            en.2 = f(zz);
            cortando = true;
            marcar(en.0, en.1, en.2, en.0, en.1, en.2);
        }
        Mov::Cortar(p, zz) => {
            assert!(cortando);
            let b = (f(p.x), f(p.y), f(zz));
            marcar(en.0, en.1, en.2, b.0, b.1, b.2);
            en = b;
        }
    };
    let filas = Filas { direccion, cada };
    if desbastar {
        desbaste(r, &z, &filas, Q64::de_entero(7), Q64::de_entero(2), Q64::CERO, &mut cada_mov).unwrap();
    } else {
        acabado(r, &z, &filas, &mut cada_mov).unwrap();
    }
    let (mut hondo, mut celdas, mut tocadas, mut deja) = (0.0f64, 0usize, 0usize, 0.0f64);
    for c in 0..r.celdas() {
        if h[c] >= LIMITE_RELIEVE || !comido[c].is_finite() {
            continue;
        }
        tocadas += 1;
        let m = f(h[c]) - comido[c];
        deja += (-m).max(0.0);
        if m > 1e-9 {
            celdas += 1;
            hondo = hondo.max(m);
        }
    }
    (hondo, celdas, tocadas, deja / tocadas.max(1) as f64)
}

#[test]
fn las_pasadas_no_se_meten_en_la_pieza() {
    let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(40, 40), Q64::de_fraccion(1, 4)).unwrap();
    let (mut a, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx.max(r.ny))]);
    let tabla = relieve(r, &mut a, &mut d, &mut t);
    let v20 = Fresa { punta: Punta::V(Q64::de_entero(20)), radio: Q64::de_fraccion(5, 2) };
    let tan10 = (10.0f64).to_radians().tan();
    let bola = Fresa { punta: Punta::Bola, radio: Q64::de_fraccion(3, 2) };
    let plana = Fresa { punta: Punta::Plana, radio: Q64::de_entero(1) };
    for (nombre, fresa, tan) in [("V 20°", v20, tan10), ("bola 3", bola, 1.0), ("plana 2", plana, 1.0)] {
        for (dir, cada, desbastar) in [(Direccion::X, 1, false), (Direccion::Y, 1, false), (Direccion::X, 4, false), (Direccion::Y, 4, true)] {
            let (hondo, celdas, tocadas, deja) = meterse(&tabla, &fresa, tan, dir, cada, desbastar);
            let que = if desbastar { "desbaste" } else { "acabado" };
            std::eprintln!("{que} {nombre}, filas en {dir:?} cada {cada}: se mete {hondo:.4} mm en {celdas} de {tocadas} celdas; deja {deja:.4} mm en promedio");
            assert_eq!(celdas, 0, "{que} {nombre} en {dir:?}: la fresa se mete en la pieza");
        }
    }
}
