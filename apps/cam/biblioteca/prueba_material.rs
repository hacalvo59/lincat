//! Simulador de material para las pruebas: corre el G-code de cada operación
//! sobre un bloque y lo compara con la pieza exacta.
extern crate std;
use crate::biblioteca::Biblioteca;
use crate::contorno::{Contorno, Elemento, Figura};
use crate::herramienta::TipoPunta;
use crate::nombre::Nombre;
use crate::proceso::{generar_proceso, Operacion, Proceso, Profundidad, PuntoCapa, TipoOperacion};
use crate::trayectoria::{recorrer, TipoMovimiento};
use motor::q64::{Punto2, Punto3, Q64};
use std::{format, string::String, vec, vec::Vec};

const CELDA: f64 = 0.4;
/// Lo que se perdona: redondeo a tres decimales y tramos de los arcos.
const TOL: f64 = 0.03;

fn f(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}
fn q(v: f64) -> Q64 {
    Q64((v * 18_446_744_073_709_551_616.0) as i128)
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Informe {
    /// Rápidos que tocan material, el peor y el primero.
    rapidos: u32,
    peor_rapido: f64,
    /// Cortes dentro de la pieza.
    mordidas: u32,
    peor_mordida: f64,
    /// Lo más que se corta de una vez yendo de costado.
    carga: f64,
    carga_pedida: bool,
    /// Bajadas verticales en material con una fresa.
    verticales: u32,
    peor_vertical: f64,
    primera: String,
    stock: Vec<f64>,
}

struct Escena<'a> {
    caja: [f64; 4],
    espesor: f64,
    /// Al medir la carga, la astilla del borde que no cuenta (la grilla del 3D).
    astilla: f64,
    /// Altura final de la pieza (−∞ = se puede cortar).
    pieza: &'a dyn Fn(f64, f64) -> f64,
}

fn simular(g: &str, e: &Escena, b: &Biblioteca) -> Informe {
    let nx = ((e.caja[2] - e.caja[0]) / CELDA) as usize;
    let ny = ((e.caja[3] - e.caja[1]) / CELDA) as usize;
    let centro = |i: usize, j: usize| (e.caja[0] + (i as f64 + 0.5) * CELDA, e.caja[1] + (j as f64 + 0.5) * CELDA);
    let final_: Vec<f64> = (0..nx * ny).map(|k| { let (x, y) = centro(k % nx, k / nx); (e.pieza)(x, y) }).collect();
    let mut stock = vec![0.0f64; nx * ny];
    let mut t_de = vec![1u32];
    let mut t = 1;
    for l in g.lines() {
        if l.starts_with('T') && l.ends_with(" M6") {
            t = l[1..l.len() - 3].parse().unwrap();
        }
        t_de.push(t);
    }
    let mut r = Informe::default();
    recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::de_fraccion(1, 100), |m| {
        let h = b.buscar(t_de[m.linea as usize]).unwrap();
        let radio = f(h.herramienta.diametro) * 0.5;
        let bola = matches!(h.herramienta.tipo_punta, TipoPunta::Esferica { .. });
        let rapido = m.tipo == TipoMovimiento::Rapido;
        let (a, z) = (m.tramo.inicio(), m.tramo.fin());
        let vertical = a.x == z.x && a.y == z.y && m.longitud == (a.z - z.z).abs();
        let pasos = (f(m.longitud) / 0.15) as usize + 1;
        let (mut e_r, mut e_m, mut carga, mut saca) = (0f64, 0f64, 0f64, 0f64);
        for k in 0..=pasos {
            let p = m.tramo.evaluar(q(k as f64 / pasos as f64));
            let (px, py, pz) = (f(p.x), f(p.y), f(p.z));
            if pz > 0.0 {
                continue;
            }
            let i0 = ((px - radio - e.caja[0]) / CELDA).max(0.0) as usize;
            let j0 = ((py - radio - e.caja[1]) / CELDA).max(0.0) as usize;
            let i1 = ((((px + radio - e.caja[0]) / CELDA) + 1.0).max(0.0) as usize).min(nx);
            let j1 = ((((py + radio - e.caja[1]) / CELDA) + 1.0).max(0.0) as usize).min(ny);
            for j in j0..j1 {
                for i in i0..i1 {
                    let (cx, cy) = centro(i, j);
                    let d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
                    if d2 > radio * radio {
                        continue;
                    }
                    let punta = pz + if bola { radio - (radio * radio - d2).sqrt() } else { 0.0 };
                    let adentro = d2 < (radio - TOL) * (radio - TOL);
                    let c = j * nx + i;
                    if rapido {
                        if adentro {
                            e_r = e_r.max(stock[c] - punta);
                        }
                        continue;
                    }
                    if adentro {
                        // Donde hay pieza, atravesarla también es morderla.
                        if final_[c].is_finite() {
                            e_m = e_m.max(final_[c] - punta);
                        }
                    }
                    let hondo = radio - TOL - e.astilla;
                    if hondo > 0.0 && d2 < hondo * hondo {
                        let alto = if stock[c] <= -e.espesor { f64::NEG_INFINITY } else { stock[c] };
                        if vertical {
                            saca = saca.max(alto - punta);
                        } else {
                            carga = carga.max(alto - punta);
                        }
                    }
                    stock[c] = stock[c].min(punta);
                }
            }
        }
        let anotar = |r: &mut Informe, que: &str, mm: f64| {
            if r.primera.is_empty() {
                r.primera = format!("{que} {mm:.2} mm, línea {}: {}", m.linea, g.lines().nth(m.linea as usize - 1).unwrap_or(""));
            }
        };
        if e_r > TOL {
            anotar(&mut r, "rápido en material", e_r);
            r.rapidos += 1;
            r.peor_rapido = r.peor_rapido.max(e_r);
        }
        if e_m > TOL {
            anotar(&mut r, "muerde la pieza", e_m);
            r.mordidas += 1;
            r.peor_mordida = r.peor_mordida.max(e_m);
        }
        if carga > f(h.corte.paso_z) + 0.05 {
            anotar(&mut r, "carga", carga);
            r.carga_pedida = true;
        }
        r.carga = r.carga.max(carga);
        if vertical && z.z < a.z && saca > 0.05 && !matches!(h.herramienta.tipo, crate::herramienta::TipoHerramienta::Broca) {
            r.verticales += 1;
            r.peor_vertical = r.peor_vertical.max(saca);
        }
    })
    .unwrap();
    r.stock = stock;
    r
}

// ── Figuras ──

fn p(x: f64, y: f64) -> Punto2 {
    Punto2::new(q(x), q(y))
}
fn poligono(v: &mut Vec<Elemento>, capa: &str, pts: &[(f64, f64)]) {
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        v.push(Elemento { figura: Figura::Linea { a: p(a.0, a.1), b: p(b.0, b.1) }, capa: Nombre::nuevo(capa), entidad: v.len() as u32 });
    }
}
fn circulo(v: &mut Vec<Elemento>, capa: &str, x: f64, y: f64, r: f64) {
    v.push(Elemento { figura: Figura::Arco { c: p(x, y), r: q(r), ang: Q64::CERO, barrido: Q64::TAU }, capa: Nombre::nuevo(capa), entidad: v.len() as u32 });
}
fn en_poligono(pts: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut d = false;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        if (a.1 > y) != (b.1 > y) && x < a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1) {
            d = !d;
        }
    }
    d
}
fn en_circulo(cx: f64, cy: f64, r: f64, x: f64, y: f64) -> bool {
    (x - cx) * (x - cx) + (y - cy) * (y - cy) < r * r
}

const NADA: f64 = f64::NEG_INFINITY;

struct Caso {
    nombre: &'static str,
    elementos: Vec<Elemento>,
    ops: Vec<(TipoOperacion, &'static str, u32, Option<f64>)>,
    caja: [f64; 4],
    pieza: std::boxed::Box<dyn Fn(f64, f64) -> f64>,
}

fn casos() -> Vec<Caso> {
    use std::boxed::Box;
    use TipoOperacion as T;
    let mut v = Vec::new();

    let marco = [(10., 10.), (90., 10.), (90., 60.), (10., 60.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &marco);
    circulo(&mut e, "A", 50., 35., 10.);
    v.push(Caso { nombre: "exterior con agujero", elementos: e.clone(), ops: vec![(T::ContornoExterior, "A", 1, None)], caja: [0., 0., 100., 70.],
        pieza: Box::new(move |x, y| if en_poligono(&marco, x, y) && !en_circulo(50., 35., 10., x, y) { 0. } else { NADA }) });
    v.push(Caso { nombre: "vaciado con isla", elementos: e, ops: vec![(T::Vaciado, "A", 1, Some(5.))], caja: [0., 0., 100., 70.],
        pieza: Box::new(move |x, y| if en_poligono(&marco, x, y) && !en_circulo(50., 35., 10., x, y) { -5. } else { 0. }) });

    let l = [(10., 10.), (70., 10.), (70., 25.), (25., 25.), (25., 70.), (10., 70.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &l);
    v.push(Caso { nombre: "vaciado en L", elementos: e.clone(), ops: vec![(T::Vaciado, "A", 1, Some(4.))], caja: [0., 0., 80., 80.],
        pieza: Box::new(move |x, y| if en_poligono(&l, x, y) { -4. } else { 0. }) });
    v.push(Caso { nombre: "exterior en L", elementos: e, ops: vec![(T::ContornoExterior, "A", 1, None)], caja: [0., 0., 80., 80.],
        pieza: Box::new(move |x, y| if en_poligono(&l, x, y) { 0. } else { NADA }) });

    let muesca = [(10., 10.), (70., 10.), (70., 50.), (42., 50.), (42., 30.), (38., 30.), (38., 50.), (10., 50.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &muesca);
    v.push(Caso { nombre: "exterior con muesca de 4", elementos: e, ops: vec![(T::ContornoExterior, "A", 1, None)], caja: [0., 0., 80., 60.],
        pieza: Box::new(move |x, y| if en_poligono(&muesca, x, y) { 0. } else { NADA }) });

    let ranura = [(10., 10.), (50., 10.), (50., 14.), (10., 14.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &ranura);
    v.push(Caso { nombre: "vaciado de 4 de ancho", elementos: e.clone(), ops: vec![(T::Vaciado, "A", 1, Some(3.))], caja: [0., 0., 60., 24.],
        pieza: Box::new(move |x, y| if en_poligono(&ranura, x, y) { -3. } else { 0. }) });
    v.push(Caso { nombre: "interior de 4 de ancho", elementos: e, ops: vec![(T::ContornoInterior, "A", 1, None)], caja: [0., 0., 60., 24.],
        pieza: Box::new(move |x, y| if en_poligono(&ranura, x, y) { NADA } else { 0. }) });

    let cuello = [(10., 10.), (35., 10.), (35., 27.5), (55., 27.5), (55., 10.), (80., 10.), (80., 50.), (55., 50.), (55., 32.5), (35., 32.5), (35., 50.), (10., 50.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &cuello);
    v.push(Caso { nombre: "vaciado con cuello de 5", elementos: e, ops: vec![(T::Vaciado, "A", 1, Some(3.))], caja: [0., 0., 90., 60.],
        pieza: Box::new(move |x, y| if en_poligono(&cuello, x, y) { -3. } else { 0. }) });

    let chaflan = [(10., 10.), (49., 10.), (50., 11.), (50., 40.), (10., 40.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &chaflan);
    v.push(Caso { nombre: "interior con lado corto", elementos: e, ops: vec![(T::ContornoInterior, "A", 1, None)], caja: [0., 0., 60., 50.],
        pieza: Box::new(move |x, y| if en_poligono(&chaflan, x, y) { NADA } else { 0. }) });

    let mut e = Vec::new();
    poligono(&mut e, "A", &marco);
    circulo(&mut e, "A", 50., 16., 4.);
    v.push(Caso { nombre: "isla pegada al borde", elementos: e, ops: vec![(T::Vaciado, "A", 1, Some(3.))], caja: [0., 0., 100., 70.],
        pieza: Box::new(move |x, y| if en_poligono(&marco, x, y) && !en_circulo(50., 16., 4., x, y) { -3. } else { 0. }) });

    let bolsillo = [(5., 5.), (95., 5.), (95., 75.), (5., 75.)];
    let mut e = Vec::new();
    poligono(&mut e, "A", &bolsillo);
    let centros: Vec<(f64, f64)> = (0..40).map(|i| (14. + (i % 8) as f64 * 10., 14. + (i / 8) as f64 * 12.)).collect();
    for c in &centros {
        circulo(&mut e, "A", c.0, c.1, 2.);
    }
    v.push(Caso { nombre: "cuarenta islas", elementos: e, ops: vec![(T::Vaciado, "A", 2, Some(1.5))], caja: [0., 0., 100., 80.],
        pieza: Box::new(move |x, y| if en_poligono(&bolsillo, x, y) && !centros.iter().any(|c| en_circulo(c.0, c.1, 2., x, y)) { -1.5 } else { 0. }) });

    let mut e = Vec::new();
    circulo(&mut e, "H", 20., 20., 2.5);
    circulo(&mut e, "H", 50., 20., 2.5);
    e.push(Elemento { figura: Figura::Linea { a: p(15., 35.), b: p(55., 35.) }, capa: Nombre::nuevo("G"), entidad: 2 });
    v.push(Caso { nombre: "perforado y grabado", elementos: e, ops: vec![(T::Perforado, "H", 4, None), (T::Grabado, "G", 5, Some(1.))], caja: [0., 0., 70., 45.],
        pieza: Box::new(|x, y| if en_circulo(20., 20., 2.5, x, y) || en_circulo(50., 20., 2.5, x, y) { NADA } else if y > 31.9 && y < 38.1 { -1. } else { 0. }) });

    let mut e = Vec::new();
    poligono(&mut e, "P", &marco);
    circulo(&mut e, "B", 35., 35., 12.);
    circulo(&mut e, "C", 70., 35., 6.);
    v.push(Caso { nombre: "pieza completa", elementos: e, ops: vec![(T::Vaciado, "B", 1, Some(6.)), (T::ContornoInterior, "C", 2, None), (T::ContornoExterior, "P", 1, None)], caja: [0., 0., 100., 70.],
        pieza: Box::new(move |x, y| if !en_poligono(&marco, x, y) || en_circulo(70., 35., 6., x, y) { NADA } else if en_circulo(35., 35., 12., x, y) { -6. } else { 0. }) });
    v
}

#[test]
fn las_operaciones_25d_no_chocan() {
    let b = Biblioteca::de_fabrica();
    let mut fallas = String::new();
    for mut c in casos() {
        let mut pr = Proceso::default();
        pr.material.largo = q(c.caja[2]);
        pr.material.ancho = q(c.caja[3]);
        pr.material.espesor = Q64::de_entero(10);
        for &(tipo, capa, t, prof) in &c.ops {
            let mut o = Operacion::nueva(tipo, Nombre::nuevo(capa), t);
            o.profundidad = prof.map_or(Profundidad::Pasante, |d| Profundidad::Fija(q(d)));
            let _ = pr.operaciones.agregar(o);
        }
        let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 64];
        let mut puntos: [PuntoCapa; 0] = [];
        let mut g = String::new();
        match generar_proceso(&mut c.elementos, &mut cs, &mut puntos, &pr, &b, 3, |l| g.push_str(core::str::from_utf8(l).unwrap())) {
            Err(e) => std::println!("{}: no genera: {e}", c.nombre),
            Ok(_) => {
                let r = simular(&g, &Escena { caja: c.caja, espesor: 10., astilla: 0., pieza: &*c.pieza }, &b);
                std::println!("{}: rápidos {} ({:.2}), mordidas {} ({:.2}), carga {:.2} pasada={}, verticales {} (peor {:.2}) {}", c.nombre, r.rapidos, r.peor_rapido, r.mordidas, r.peor_mordida, r.carga, r.carga_pedida, r.verticales, r.peor_vertical, r.primera);
                if r.rapidos + r.mordidas > 0 || r.carga_pedida || r.peor_vertical > 0.6 {
                    fallas.push_str(&format!("{}: {}\n", c.nombre, r.primera));
                }
            }
        }
    }
    assert!(fallas.is_empty(), "{fallas}");
}

struct Azar(u64);
impl Azar {
    fn entre(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * (self.0 % 1_000_000) as f64 / 1e6
    }
}

fn sin_vaciar(r: &Informe, caja: [f64; 4], pieza: &dyn Fn(f64, f64) -> f64, fondo: f64, radio: f64) -> usize {
    let (nx, ny) = (((caja[2] - caja[0]) / CELDA) as usize, ((caja[3] - caja[1]) / CELDA) as usize);
    let baja: Vec<bool> = (0..nx * ny)
        .map(|k| pieza(caja[0] + ((k % nx) as f64 + 0.5) * CELDA, caja[1] + ((k / nx) as f64 + 0.5) * CELDA) <= fondo + 1e-6)
        .collect();
    let disco = |rad: f64| -> Vec<(isize, isize)> {
        let n = (rad / CELDA) as isize + 1;
        (-n..=n).flat_map(|j| (-n..=n).map(move |i| (i, j))).filter(|&(i, j)| ((i * i + j * j) as f64) * CELDA * CELDA <= rad * rad).collect()
    };
    let (ancho, angosto) = (disco(radio + CELDA), disco(radio - CELDA));
    let en = |k: usize, d: &(isize, isize)| {
        let (i, j) = ((k % nx) as isize + d.0, (k / nx) as isize + d.1);
        (i >= 0 && j >= 0 && i < nx as isize && j < ny as isize).then(|| j as usize * nx + i as usize)
    };
    let mut alcanza = vec![false; nx * ny];
    for k in 0..nx * ny {
        if baja[k] && ancho.iter().all(|d| en(k, d).is_some_and(|q| baja[q])) {
            for d in &angosto {
                if let Some(q) = en(k, d) {
                    alcanza[q] = true;
                }
            }
        }
    }
    (0..nx * ny).filter(|&k| alcanza[k] && r.stock[k] > fondo + 0.05).count()
}

#[test]
fn formas_al_azar_sin_mordidas_y_vaciados_limpios() {
    let b = Biblioteca::de_fabrica();
    let mut azar = Azar(0x9D18_EBAA_8BC4_5630);
    let mut fallas = String::new();
    let mut hechos = 0;
    for caso in 0..240 {
        let nv = azar.entre(4., 13.) as usize;
        let borde: Vec<(f64, f64)> = (0..nv)
            .map(|i| {
                let a = (i as f64 + azar.entre(0., 0.8)) * core::f64::consts::TAU / nv as f64;
                let r = azar.entre(7., 28.);
                (30. + r * a.cos(), 30. + r * a.sin())
            })
            .collect();
        let isla = (30. + azar.entre(-3., 3.), 30. + azar.entre(-3., 3.), azar.entre(1., 2.5));
        // La isla, solo si entra en el borde (dos contornos que se cruzan no son una pieza).
        let con_isla = caso % 3 == 0
            && (0..48).all(|k| {
                let a = k as f64 * core::f64::consts::TAU / 48.;
                en_poligono(&borde, isla.0 + (isla.2 + 0.5) * a.cos(), isla.1 + (isla.2 + 0.5) * a.sin())
            });
        let mut e = Vec::new();
        poligono(&mut e, "A", &borde);
        if con_isla {
            circulo(&mut e, "A", isla.0, isla.1, isla.2);
        }
        let tipo = [TipoOperacion::Vaciado, TipoOperacion::ContornoExterior, TipoOperacion::ContornoInterior][caso % 4 % 3];
        let t = if caso % 5 < 2 { 1 } else { 2 };
        let mut pr = Proceso::default();
        pr.material.largo = q(60.);
        pr.material.ancho = q(60.);
        pr.material.espesor = Q64::de_entero(3);
        let mut o = Operacion::nueva(tipo, Nombre::nuevo("A"), t);
        let fondo = if tipo == TipoOperacion::Vaciado { -2. } else { NADA };
        if tipo == TipoOperacion::Vaciado {
            o.profundidad = Profundidad::Fija(q(2.));
        }
        if caso % 2 == 1 {
            o.sentido = crate::generador::Sentido::Convencional;
        }
        let _ = pr.operaciones.agregar(o);
        let pieza = |x: f64, y: f64| {
            let material = en_poligono(&borde, x, y) && !(con_isla && en_circulo(isla.0, isla.1, isla.2, x, y));
            match tipo {
                TipoOperacion::Vaciado => if material { -2. } else { 0. },
                TipoOperacion::ContornoExterior => if material { 0. } else { NADA },
                _ => if material { NADA } else { 0. },
            }
        };
        let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 8];
        let mut g = String::new();
        // Si la fresa no cabe se rechaza: eso está bien.
        if generar_proceso(&mut e, &mut cs, &mut [], &pr, &b, 3, |l| g.push_str(core::str::from_utf8(l).unwrap())).is_err() {
            continue;
        }
        hechos += 1;
        // Con cualquier cantidad de decimales, el programa se tiene que poder leer.
        for decimales in 0..5 {
            let mut g = String::new();
            generar_proceso(&mut e, &mut cs, &mut [], &pr, &b, decimales, |l| g.push_str(core::str::from_utf8(l).unwrap())).unwrap();
            if let Err(error) = crate::simulacion::resumir(g.as_bytes(), Default::default(), Punto3::ORIGEN, Q64::CERO) {
                fallas.push_str(&format!("caso {caso} con {decimales} decimales: {error}\n"));
            }
        }
        let caja = [-6., -6., 66., 66.];
        let r = simular(&g, &Escena { caja, espesor: 3., astilla: 0., pieza: &pieza }, &b);
        if r.rapidos + r.mordidas > 0 || r.carga_pedida || r.peor_vertical > 0.6 {
            fallas.push_str(&format!("caso {caso} {tipo:?} T{t}: {} mordidas ({:.2}), carga {:.2}, vertical {:.2}; {}\n", r.mordidas, r.peor_mordida, r.carga, r.peor_vertical, r.primera));
        }
        if tipo == TipoOperacion::Vaciado {
            let quedan = sin_vaciar(&r, caja, &pieza, fondo, if t == 1 { 3. } else { 1.5 });
            if quedan > 0 {
                fallas.push_str(&format!("caso {caso}: quedaron {quedan} celdas sin vaciar\n"));
            }
        }
    }
    std::println!("formas al azar simuladas: {hechos}");
    assert!(hechos > 120 && fallas.is_empty(), "{hechos} hechos\n{fallas}");
}

#[test]
fn los_puentes_sujetan_y_el_resto_queda_cortado() {
    let b = Biblioteca::de_fabrica();
    let marco = [(10., 10.), (90., 10.), (90., 60.), (10., 60.)];
    for (pedidos, espera) in [(0u8, 0usize), (1, 1), (4, 4), (7, 7)] {
        for sentido in [crate::generador::Sentido::Concordante, crate::generador::Sentido::Convencional] {
            let mut e = Vec::new();
            poligono(&mut e, "A", &marco);
            let mut pr = Proceso::default();
            pr.material.largo = q(100.);
            pr.material.ancho = q(70.);
            pr.material.espesor = Q64::de_entero(10);
            let mut o = Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("A"), 1);
            o.puentes = pedidos;
            o.sentido = sentido;
            let _ = pr.operaciones.agregar(o);
            let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
            let mut g = String::new();
            let res = generar_proceso(&mut e, &mut cs, &mut [], &pr, &b, 3, |l| g.push_str(core::str::from_utf8(l).unwrap())).unwrap();
            assert_eq!(res.sin_puentes, 0);
            let caja = [0., 0., 100., 70.];
            let pieza = |x: f64, y: f64| if en_poligono(&marco, x, y) { 0. } else { NADA };
            let r = simular(&g, &Escena { caja, espesor: 10., astilla: 0., pieza: &pieza }, &b);
            assert!(r.rapidos + r.mordidas == 0 && !r.carga_pedida && r.peor_vertical <= 0.6, "{pedidos}: {}", r.primera);
            // El medio de la ranura, dando la vuelta.
            let esquinas = [(7., 7.), (93., 7.), (93., 63.), (7., 63.)];
            let mut alturas = Vec::new();
            for i in 0..4 {
                let (a, b): ((f64, f64), (f64, f64)) = (esquinas[i], esquinas[(i + 1) % 4]);
                for k in 0..400 {
                    let t = k as f64 / 400.;
                    let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    alturas.push(r.stock[(y / CELDA) as usize * 250 + (x / CELDA) as usize]);
                }
            }
            let queda = |k: usize| alturas[k % alturas.len()] > -10.;
            let n = (0..alturas.len()).filter(|&k| queda(k + 1) && !queda(k)).count();
            assert_eq!(n, espera, "puentes con {pedidos} pedidos, {sentido:?}");
            if espera > 0 {
                let alto = alturas.iter().cloned().fold(NADA, f64::max);
                assert!((alto + 8.).abs() < 0.05, "arriba del puente {alto}");
            }
        }
    }
}

#[test]
fn los_dibujos_grandes_generan_y_no_muerden() {
    use std::boxed::Box;
    let b = Biblioteca::de_fabrica();
    let redondo = |n: usize, onda: f64| -> Vec<(f64, f64)> {
        (0..n)
            .map(|k| {
                let a = k as f64 * core::f64::consts::TAU / n as f64;
                let r = 30. + onda * (a * 13.).sin();
                (40. + r * a.cos(), 40. + r * a.sin())
            })
            .collect()
    };
    let mut peine = vec![(5., 5.), (705., 5.), (705., 30.)];
    for k in (0..140).rev() {
        let x = 5. + k as f64 * 5.;
        peine.extend([(x + 4., 30.), (x + 4., 12.), (x + 1., 12.), (x + 1., 30.)]);
    }
    peine.push((5., 30.));
    let mut fallas = String::new();
    // (puntos, operación, profundidad, caja): pasan los topes de tramos, cadenas y cruces por fila.
    let casos: [(&str, Vec<(f64, f64)>, TipoOperacion, u32, [f64; 4]); 5] = [
        ("6000 lados por fuera", redondo(6000, 0.), TipoOperacion::ContornoExterior, 1, [0., 0., 80., 80.]),
        ("6000 lados por dentro", redondo(6000, 0.), TipoOperacion::ContornoInterior, 1, [0., 0., 80., 80.]),
        ("ondulado por fuera", redondo(1500, 2.), TipoOperacion::ContornoExterior, 1, [0., 0., 80., 80.]),
        ("ondulado por dentro", redondo(1500, 2.), TipoOperacion::ContornoInterior, 1, [0., 0., 80., 80.]),
        ("peine de 140 dientes", peine, TipoOperacion::Vaciado, 2, [0., 0., 712., 36.]),
    ];
    for (nombre, pts, tipo, t, caja) in casos {
        let mut e = Vec::new();
        poligono(&mut e, "A", &pts);
        let mut pr = Proceso::default();
        pr.material.espesor = Q64::de_entero(3);
        let mut o = Operacion::nueva(tipo, Nombre::nuevo("A"), t);
        if tipo == TipoOperacion::Vaciado {
            o.profundidad = Profundidad::Fija(q(1.));
        }
        let _ = pr.operaciones.agregar(o);
        // La pieza por fórmula: con miles de lados, punto por punto tardaría mucho.
        let pieza: Box<dyn Fn(f64, f64) -> f64> = match tipo {
            TipoOperacion::Vaciado => Box::new(|x, y| {
                let en_diente = y >= 12. && (x - 5.).rem_euclid(5.) >= 1. && (x - 5.).rem_euclid(5.) <= 4.;
                if x > 5. && x < 705. && y > 5. && y < 30. && !en_diente { -1. } else { 0. }
            }),
            _ => {
                let onda = if pts.len() == 1500 { 2. } else { 0. };
                let afuera = tipo == TipoOperacion::ContornoExterior;
                Box::new(move |x: f64, y: f64| {
                    let (dx, dy) = (x - 40., y - 40.);
                    let dentro = (dx * dx + dy * dy).sqrt() < 30. + onda * (dy.atan2(dx) * 13.).sin();
                    if dentro == afuera { 0. } else { NADA }
                })
            }
        };
        let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 8];
        let mut g = String::new();
        match generar_proceso(&mut e, &mut cs, &mut [], &pr, &b, 3, |l| g.push_str(core::str::from_utf8(l).unwrap())) {
            Err(error) => fallas.push_str(&format!("{nombre}: no genera: {error}\n")),
            Ok(_) => {
                let r = simular(&g, &Escena { caja, espesor: 3., astilla: 0., pieza: &*pieza }, &b);
                if r.rapidos + r.mordidas > 0 || r.carga_pedida {
                    fallas.push_str(&format!("{nombre}: {} rápidos, {} mordidas ({:.3}), carga {:.2}; {}\n", r.rapidos, r.mordidas, r.peor_mordida, r.carga, r.primera));
                }
            }
        }
    }
    assert!(fallas.is_empty(), "{fallas}");
}

#[test]
fn treinta_y_dos_puentes_en_un_solo_circulo() {
    let b = Biblioteca::de_fabrica();
    let mut e = Vec::new();
    circulo(&mut e, "A", 195., 195., 180.);
    let mut pr = Proceso::default();
    pr.material.espesor = Q64::de_entero(3);
    let mut o = Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("A"), 1);
    o.puentes = crate::proceso::MAX_PUENTES;
    let _ = pr.operaciones.agregar(o);
    let mut cs = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
    let mut g = String::new();
    generar_proceso(&mut e, &mut cs, &mut [], &pr, &b, 3, |l| g.push_str(core::str::from_utf8(l).unwrap())).unwrap();
    let pieza = |x: f64, y: f64| if en_circulo(195., 195., 180., x, y) { 0. } else { NADA };
    let r = simular(&g, &Escena { caja: [0., 0., 390., 390.], espesor: 3., astilla: 0., pieza: &pieza }, &b);
    assert!(r.rapidos + r.mordidas == 0, "{}", r.primera);
    let queda = |k: usize| {
        let a = k as f64 * core::f64::consts::TAU / 6000.;
        let (x, y) = (195. + 183. * a.cos(), 195. + 183. * a.sin());
        r.stock[(y / CELDA) as usize * 975 + (x / CELDA) as usize] > -3.
    };
    let n = (0..6000).filter(|&k| queda((k + 1) % 6000) && !queda(k)).count();
    assert_eq!(n, crate::proceso::MAX_PUENTES as usize);
}
