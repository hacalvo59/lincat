//! Diferencial: el mismo dibujo y proceso en el RustGraph viejo y el nuevo → G-code idéntico.
use std::fmt::Write;

struct Azar(u64);
impl Azar {
    fn n(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn r(&mut self, a: i64, b: i64) -> i64 {
        a + (self.n() % ((b - a + 1) as u64)) as i64
    }
}

fn dxf(z: &mut Azar) -> String {
    let mut t = String::from("  0\nSECTION\n  2\nENTITIES\n");
    let (l, a) = (z.r(80, 300), z.r(60, 200));
    let poli = |t: &mut String, capa: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        write!(t, "  0\nLWPOLYLINE\n  8\n{capa}\n 90\n4\n 70\n1\n 10\n{x0}\n 20\n{y0}\n 10\n{x1}\n 20\n{y0}\n 10\n{x1}\n 20\n{y1}\n 10\n{x0}\n 20\n{y1}\n").unwrap();
    };
    poli(&mut t, "CORTE", 0, 0, l, a);
    for _ in 0..z.r(0, 3) {
        let (x, y) = (z.r(10, l - 40), z.r(10, a - 40));
        poli(&mut t, "BOLSILLO", x, y, x + z.r(14, 30), y + z.r(14, 30));
    }
    for _ in 0..z.r(0, 12) {
        let (x, y, r) = (z.r(8, l - 8), z.r(8, a - 8), z.r(2, 5));
        write!(t, "  0\nCIRCLE\n  8\nAGUJEROS\n 10\n{x}.{}\n 20\n{y}\n 40\n{r}\n", z.r(0, 9)).unwrap();
    }
    for _ in 0..z.r(0, 6) {
        write!(t, "  0\nPOINT\n  8\nAGUJEROS\n 10\n{}\n 20\n{}\n", z.r(5, l - 5), z.r(5, a - 5)).unwrap();
    }
    // Agujeros grandes para circular, helicoidal y rosca (con fresas de 3 y 6).
    for _ in 0..z.r(1, 4) {
        let (x, y, r) = (z.r(16, l - 16), z.r(16, a - 16), z.r(8, 14));
        write!(t, "  0\nCIRCLE\n  8\nAGUJEROS_G\n 10\n{x}.{}\n 20\n{y}\n 40\n{r}\n", z.r(0, 9)).unwrap();
    }
    // Ranuras: óvalos (dos rectas y dos semicírculos, con bulge 1).
    for _ in 0..z.r(0, 2) {
        let (x, y, largo, r) = (z.r(10, l - 60), z.r(10, a - 30), z.r(10, 40), z.r(4, 8));
        let (x1, y1) = (x + largo, y + 2 * r);
        write!(t, "  0\nLWPOLYLINE\n  8\nRANURA\n 90\n4\n 70\n1\n 10\n{x}\n 20\n{y}\n 10\n{x1}\n 20\n{y}\n 42\n1\n 10\n{x1}\n 20\n{y1}\n 10\n{x}\n 20\n{y1}\n 42\n1\n").unwrap();
    }
    // Ranuras inclinadas (desde 2026-11-30): direcciones (±3, ±4)/5 o (±4, ±3)/5, con
    // coordenadas decimales exactas.
    for _ in 0..z.r(0, 2) {
        let (ux, uy) = [(3, 4), (4, 3), (-3, 4), (4, -3), (-4, -3)][z.r(0, 4) as usize];
        let (x, y, largo, r) = (l / 2 + z.r(-10, 10), a / 2 + z.r(-10, 10), 5 * z.r(2, 6), z.r(4, 8));
        let (x2, y2) = (x + largo * ux / 5, y + largo * uy / 5);
        // Normal a la izquierda de la línea de centros, por r: (−uy, ux)·r/5, en décimas.
        let (nx, ny) = (-uy * r * 2, ux * r * 2);
        let d = |v: i64| format!("{}{}.{}", if v < 0 { "-" } else { "" }, v.abs() / 10, v.abs() % 10);
        let p = |cx: i64, cy: i64, sx: i64| (d(cx * 10 + sx * nx), d(cy * 10 + sx * ny));
        let ((ax, ay), (bx, by), (cx, cy), (ex, ey)) = (p(x, y, -1), p(x2, y2, -1), p(x2, y2, 1), p(x, y, 1));
        write!(t, "  0\nLWPOLYLINE\n  8\nRANURA\n 90\n4\n 70\n1\n 10\n{ax}\n 20\n{ay}\n 10\n{bx}\n 20\n{by}\n 42\n1\n 10\n{cx}\n 20\n{cy}\n 10\n{ex}\n 20\n{ey}\n 42\n1\n").unwrap();
    }
    for _ in 0..z.r(0, 3) {
        write!(t, "  0\nLINE\n  8\nGRABADO\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", z.r(5, l - 5), z.r(5, a - 5), z.r(5, l - 5), z.r(5, a - 5)).unwrap();
    }
    t.push_str("  0\nENDSEC\n  0\nEOF\n");
    t
}

fn proceso(z: &mut Azar) -> String {
    let mut t = String::new();
    writeln!(t, "material.nombre = MDF\nmaterial.largo = 400\nmaterial.ancho = 300\nmaterial.espesor = {}", z.r(6, 25)).unwrap();
    writeln!(t, "setup.origen = {}\nsetup.z_seguro = {}\nsetup.sobrepasada = 0.5", if z.r(0, 1) == 0 { "esquina" } else { "centro" }, z.r(3, 12)).unwrap();
    // Ciclos fijos sí o no (desde 2026-11-30: el perforado con capas).
    writeln!(t, "ciclos_fijos = {}", if z.r(0, 1) == 0 { "si" } else { "no" }).unwrap();
    let tipos = [
        ("perforado", "AGUJEROS"),
        ("grabado", "GRABADO"),
        ("vaciado", "BOLSILLO"),
        ("interior", "BOLSILLO"),
        ("exterior", "CORTE"),
        // Desde 2026-11-30 (niveles en Q32): las operaciones de agujeros, la ranura y el planeado.
        ("circular", "AGUJEROS_G"),
        ("helicoidal", "AGUJEROS_G"),
        ("rosca", "AGUJEROS_G"),
        ("ranura", "RANURA"),
        ("planeado", "CORTE"),
    ];
    for _ in 0..z.r(1, 5) {
        let (tipo, capa) = tipos[z.r(0, tipos.len() as i64 - 1) as usize];
        writeln!(t, "[operacion]\nnombre = op\ntipo = {tipo}\ncapa = {capa}\nherramienta = {}", if tipo == "perforado" { z.r(3, 4) } else { z.r(1, 2) }).unwrap();
        if z.r(0, 2) == 0 {
            writeln!(t, "profundidad = pasante").unwrap();
        } else {
            writeln!(t, "profundidad = {}.{}", z.r(1, 5), z.r(0, 9)).unwrap();
        }
        writeln!(t, "sentido = {}", if z.r(0, 1) == 0 { "concordante" } else { "convencional" }).unwrap();
        if z.r(0, 3) == 0 {
            writeln!(t, "plano_avance = 1").unwrap();
        }
        if z.r(0, 3) == 0 {
            writeln!(t, "despeje = 30").unwrap();
        }
        if z.r(0, 3) == 0 {
            writeln!(t, "refrigerante = inundacion").unwrap();
        }
        // Desde 2026-12-05 (contornos con la cadena): puentes en lo que se suelta.
        if matches!(tipo, "exterior" | "interior" | "grabado") && z.r(0, 2) == 0 {
            writeln!(t, "puentes = {}", z.r(1, 6)).unwrap();
        }
        // Niveles en Z: paso propio y pasadas de acabado al fondo.
        let grupo = match tipo {
            "interior" | "exterior" => Some("contorno"),
            "vaciado" => Some("cajera"),
            _ => None,
        };
        if let Some(g) = grupo.filter(|_| z.r(0, 1) == 0) {
            writeln!(t, "{g}.paso_z = {}.{}", z.r(0, 2), z.r(1, 9)).unwrap();
            writeln!(t, "{g}.pasadas_z_acabado = {}", z.r(0, 3)).unwrap();
            writeln!(t, "{g}.paso_z_acabado = 0.{}", z.r(1, 9)).unwrap();
        }
        if tipo == "perforado" && z.r(0, 3) != 0 {
            let ciclos = ["taladrado", "espera", "picoteo", "rompevirutas", "roscado", "mandrinado", "mandrinado_parada"];
            writeln!(t, "ciclo = {}", ciclos[z.r(0, 6) as usize]).unwrap();
            writeln!(t, "retorno = {}", if z.r(0, 1) == 0 { "r" } else { "inicial" }).unwrap();
            writeln!(t, "picoteo = {}.{}", z.r(0, 3), z.r(0, 9)).unwrap();
            writeln!(t, "espera = 0.{}", z.r(0, 9)).unwrap();
            writeln!(t, "orden = {}", ["dibujo", "cercano", "zigzag_x", "zigzag_y"][z.r(0, 3) as usize]).unwrap();
        }
        // Desde 2026-12-01 (planeado con el tensor): sentido, paso, sobrepaso y extensión.
        if tipo == "planeado" {
            if z.r(0, 1) == 0 {
                writeln!(t, "planeado.un_sentido = si").unwrap();
            }
            if z.r(0, 1) == 0 {
                writeln!(t, "planeado.paso = {}.{}", z.r(0, 4), z.r(1, 9)).unwrap();
            }
            if z.r(0, 1) == 0 {
                writeln!(t, "planeado.sobrepaso = {}.{}", z.r(0, 3), z.r(0, 9)).unwrap();
            }
            if z.r(0, 2) == 0 {
                writeln!(t, "planeado.extension = {}", z.r(1, 9)).unwrap();
            }
        }
        if tipo == "rosca" {
            writeln!(t, "agujeros.paso_helice = {}", ["1", "1.25", "1.5", "0.8"][z.r(0, 3) as usize]).unwrap();
        }
    }
    t
}

macro_rules! correr {
    ($c:ident, $dxf:expr, $proc:expr, $dec:expr) => {{
        use $c::contorno::Contorno;
        use $c::dxf::{leer, ItemDxf};
        use $c::proceso::{generar_proceso, Proceso, PuntoCapa};
        let (mut e, mut p) = (Vec::new(), Vec::new());
        leer($dxf.as_bytes(), |i| match i {
            ItemDxf::Figura(f) => e.push(f),
            ItemDxf::Punto { p: q, capa, .. } => p.push(PuntoCapa { p: q, capa }),
        })
        .unwrap();
        let pr = Proceso::leer($proc.as_bytes()).unwrap();
        let b = $c::biblioteca::Biblioteca::de_fabrica();
        let mut c = vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 64];
        let mut s = String::new();
        match generar_proceso(&mut e, &mut c, &mut p, &pr, &b, $dec, |l| s.push_str(std::str::from_utf8(l).unwrap())) {
            Ok(_) => s,
            Err(err) => format!("ERROR {err}"),
        }
    }};
}

/// El programa con el avance efectivo al final de cada G1, G2 y G3.
fn con_avance(g: &str) -> String {
    let mut out = String::with_capacity(g.len() + g.len() / 4);
    let mut f = String::new();
    for l in g.lines() {
        let mut palabras: Vec<&str> = Vec::new();
        for w in l.split_whitespace() {
            if let Some(v) = w.strip_prefix('F') {
                f = v.to_string();
            } else {
                palabras.push(w);
            }
        }
        out.push_str(&palabras.join(" "));
        if matches!(palabras.first(), Some(&"G1") | Some(&"G2") | Some(&"G3")) && !f.is_empty() {
            out.push_str(" F");
            out.push_str(&f);
        }
        out.push('\n');
    }
    out
}

/// Saca los `G1 X Y` intermedios que caen sobre la recta entre el punto anterior y el
/// siguiente `G1 X Y` (sin Z ni avance: un punto de más en una recta, no un movimiento
/// distinto). Devuelve las líneas que quedan y cuántas sacó.
fn sin_redundantes<'a>(l: &[&'a str]) -> (Vec<&'a str>, usize) {
    let xy = |t: &str| -> Option<(f64, f64)> {
        let p: Vec<&str> = t.split_whitespace().collect();
        let solo_avance = p.len() == 4 && p[3].starts_with('F');
        if !(p.len() == 3 || solo_avance) || p[0] != "G1" || !p[1].starts_with('X') || !p[2].starts_with('Y') {
            return None;
        }
        Some((p[1][1..].parse().ok()?, p[2][1..].parse().ok()?))
    };
    // La posición en el plano antes de cada línea (de X e Y sueltos también).
    let mut pos = Vec::with_capacity(l.len());
    let (mut x, mut y) = (0.0f64, 0.0f64);
    for t in l {
        pos.push((x, y));
        for w in t.split_whitespace() {
            if let Some(v) = w.strip_prefix('X').and_then(|v| v.parse().ok()) {
                x = v;
            }
            if let Some(v) = w.strip_prefix('Y').and_then(|v| v.parse().ok()) {
                y = v;
            }
        }
    }
    let mut out = Vec::with_capacity(l.len());
    let mut sacadas = 0;
    for i in 0..l.len() {
        if let (Some(b), Some(c)) = (xy(l[i]), l.get(i + 1).and_then(|t| xy(t))) {
            let a = pos[i];
            let (abx, aby, acx, acy) = (b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1);
            let largo = (acx * acx + acy * acy).sqrt();
            let entre = abx * acx + aby * acy >= 0.0 && abx * abx + aby * aby <= acx * acx + acy * acy;
            if largo > 0.0 && (abx * acy - aby * acx).abs() / largo < 1e-3 && entre {
                sacadas += 1;
                continue;
            }
        }
        out.push(l[i]);
    }
    (out, sacadas)
}

/// ¿Las dos líneas tienen las mismas palabras y números que difieren a lo sumo `tol`
/// unidades del último decimal (con `dec` decimales)? Devuelve la diferencia máxima, en
/// esas unidades.
fn parecidas(a: &str, b: &str, tol: f64, dec: u32) -> Option<f64> {
    let unidad = 10f64.powi(-(dec as i32));
    // TOL_MM=0.001: además acepta coordenadas (X Y Z I J) que difieren a lo sumo eso en mm
    // (más la unidad que agrega el redondeo al escribir). Para una regla que puede mover los
    // puntos menos de 1 µm (la lectura en ticks).
    let tol_mm: f64 = std::env::var("TOL_MM").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let (pa, pb): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
    if pa.len() != pb.len() {
        return None;
    }
    let mut max = 0.0f64;
    for (x, y) in pa.iter().zip(&pb) {
        if x == y {
            continue;
        }
        let (lx, ly) = (x.chars().next()?, y.chars().next()?);
        let (nx, ny): (f64, f64) = (x[lx.len_utf8()..].parse().ok()?, y[ly.len_utf8()..].parse().ok()?);
        let d = (nx - ny).abs() / unidad;
        let en_mm = tol_mm > 0.0 && "XYZIJ".contains(lx) && (nx - ny).abs() <= tol_mm + unidad + 1e-9;
        // En ese modo, un avance truncado que cambia 1 mm/min por una geometría de menos de
        // 1 µm también se acepta.
        let en_mm = en_mm || (tol_mm > 0.0 && lx == 'F' && (nx - ny).abs() <= 1.0 + 1e-9);
        if lx != ly || !lx.is_ascii_alphabetic() || (d > tol + 1e-6 && !en_mm) {
            return None;
        }
        max = max.max(d);
        // Lo que no explica el redondeo al escribir (una unidad del último decimal); solo
        // coordenadas.
        if "XYZIJ".contains(lx) {
            MAX_MM.with(|m| m.set(m.get().max((nx - ny).abs() - unidad)));
        }
    }
    Some(max)
}

std::thread_local! {
    /// La mayor diferencia en mm entre dos números aceptados, sin la unidad del redondeo.
    static MAX_MM: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

fn main() {
    let casos: u64 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(400);
    let tol: f64 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let (mut equivalentes, mut dif_max, mut lineas_distintas) = (0u32, 0.0f64, 0usize);
    let mut ejemplo: Option<String> = None;
    let mut por_palabra: std::collections::BTreeMap<String, u32> = Default::default();
    // Líneas distintas según los decimales del programa: con 0 o 1 decimal los empates
    // exactos son comunes; con 3 o 4, una diferencia es casi siempre un error de verdad.
    let mut por_decimales = [0usize; 5];
    let (mut redundantes, mut casos_redundantes) = (0usize, 0u32);
    let mut distintos = 0u32;
    let mut z = Azar(0x9E37_79B9_7F4A_7C15);
    let (mut iguales, mut errores) = (0, 0);
    let mut motivos: std::collections::BTreeMap<String, u32> = Default::default();
    for k in 0..casos {
        let (d, p, dec) = (dxf(&mut z), proceso(&mut z), z.r(0, 4) as u32);
        let a = correr!(viejo, d, p, dec);
        let b = correr!(nuevo, d, p, dec);
        // VOLCAR_CASO=n (con VOLCAR=carpeta): ese caso, también con 6 decimales.
        if std::env::var("VOLCAR_CASO").ok().and_then(|v| v.parse::<u64>().ok()) == Some(k) {
            if let Some(dir) = std::env::var_os("VOLCAR") {
                let dir = std::path::PathBuf::from(dir);
                let _ = std::fs::write(dir.join("caso-viejo.nc"), &a);
                let _ = std::fs::write(dir.join("caso-nuevo.nc"), &b);
                let _ = std::fs::write(dir.join("caso-viejo-6.nc"), correr!(viejo, d, p, 6));
                let _ = std::fs::write(dir.join("caso-nuevo-6.nc"), correr!(nuevo, d, p, 6));
                // Con 16 decimales (solo el nuevo: el Q64 los tiene), para ver a qué distancia de la
                // mitad queda una palabra.
                let _ = std::fs::write(dir.join("caso-nuevo-16.nc"), correr!(nuevo, d, p, 16));
                let _ = std::fs::write(dir.join("caso-proceso.txt"), &p);
                let _ = std::fs::write(dir.join("caso-dibujo.dxf"), &d);
            }
        }
        if a.starts_with("ERROR") {
            errores += 1;
            *motivos.entry(a.clone()).or_default() += 1;
        }
        // Con TOL_MM, cada movimiento lleva su avance efectivo escrito (no solo cuando cambia):
        // así un avance de 1 mm/min distinto no cambia la estructura del programa.
        let (na, nb) = if std::env::var_os("TOL_MM").is_some() && tol > 0.0 { (con_avance(&a), con_avance(&b)) } else { (a.clone(), b.clone()) };
        let (mut la, mut lb): (Vec<&str>, Vec<&str>) = (na.lines().collect(), nb.lines().collect());
        if a != b && tol > 0.0 && la.len() != lb.len() {
            let ((ra, na), (rb, nb)) = (sin_redundantes(&la), sin_redundantes(&lb));
            if ra.len() == rb.len() {
                redundantes += na + nb;
                casos_redundantes += 1;
                la = ra;
                lb = rb;
            }
        }
        if a != b && tol > 0.0 && la.len() == lb.len() {
            let difs: Option<Vec<f64>> = la.iter().zip(&lb).map(|(x, y)| parecidas(x, y, tol, dec)).collect();
            if let Some(d) = difs {
                equivalentes += 1;
                let n = la.iter().zip(&lb).filter(|(x, y)| x != y).count();
                lineas_distintas += n;
                por_decimales[dec as usize] += n;
                if std::env::var("VER_DECIMALES").ok().and_then(|v| v.parse::<u32>().ok()).is_some_and(|desde| dec >= desde) {
                    for (x, y) in la.iter().zip(&lb).filter(|(x, y)| x != y) {
                        println!("  ({dec} dec, caso {k}) {x}  →  {y}");
                    }
                }
                for (x, y) in la.iter().zip(&lb).filter(|(x, y)| x != y) {
                    let orden = x.split_whitespace().next().unwrap_or("");
                    for (px, py) in x.split_whitespace().zip(y.split_whitespace()).filter(|(px, py)| px != py) {
                        let _ = py;
                        let clave = format!("{orden} {}", &px[..1]);
                        if !por_palabra.contains_key(&clave) {
                            println!("  primera {clave}: {x}  →  {y}  ({dec} decimales)");
                        }
                        *por_palabra.entry(clave).or_default() += 1;
                    }
                }
                if ejemplo.is_none() {
                    ejemplo = la.iter().zip(&lb).find(|(x, y)| x != y).map(|(x, y)| format!("{x}  →  {y}  ({dec} decimales)"));
                }
                dif_max = d.into_iter().fold(dif_max, f64::max);
                iguales += 1;
                continue;
            }
        }
        if a != b {
            // VOLCAR=carpeta: deja los dos programas y el dibujo para compararlos.
            if let Some(dir) = std::env::var_os("VOLCAR") {
                let dir = std::path::PathBuf::from(dir);
                let _ = std::fs::write(dir.join("viejo.nc"), &a);
                let _ = std::fs::write(dir.join("nuevo.nc"), &b);
                let _ = std::fs::write(dir.join("dibujo.dxf"), &d);
                let _ = std::fs::write(dir.join("proceso.txt"), &p);
            }
            // SEGUIR=1: anota el caso (la primera línea distinta) y sigue con los demás.
            if std::env::var_os("SEGUIR").is_some() {
                // La primera línea que no entra en la tolerancia (o la primera distinta si las
                // cantidades de líneas no coinciden).
                let i = if la.len() == lb.len() {
                    (0..la.len()).find(|&i| la[i] != lb[i] && parecidas(la[i], lb[i], tol, dec).is_none()).unwrap_or(0)
                } else {
                    (0..la.len().max(lb.len())).find(|&i| la.get(i) != lb.get(i)).unwrap_or(0)
                };
                println!("CASO {k} DISTINTO ({dec} decimales), línea {i}: viejo {:?} nuevo {:?}", la.get(i), lb.get(i));
                distintos += 1;
                continue;
            }
            println!("CASO {k} DISTINTO\n--- proceso\n{p}");
            for i in 0..la.len().max(lb.len()) {
                if la.get(i) != lb.get(i) {
                    println!("línea {i} ({dec} decimales): viejo {:?} nuevo {:?}", la.get(i), lb.get(i));
                    for j in i.saturating_sub(8)..(i + 3).min(la.len()) {
                        println!("  {j:5} viejo {:<44} nuevo {}", la[j], lb.get(j).unwrap_or(&""));
                    }
                    break;
                }
            }
            std::process::exit(1);
        }
        iguales += 1;
    }
    if equivalentes > 0 {
        println!("{equivalentes} de esos casos no son idénticos: {lineas_distintas} líneas difieren a lo sumo {dif_max:.3} unidades del último decimal (tolerancia {tol}); la mayor diferencia en mm (sin la unidad del redondeo): {:.6}", MAX_MM.with(|m| m.get()));
        if let Some(e) = &ejemplo {
            println!("  ejemplo: {e}");
        }
        for (k, n) in &por_palabra {
            println!("  {n:6} × palabra {k}");
        }
        for (d, n) in por_decimales.iter().enumerate().filter(|(_, n)| **n > 0) {
            println!("  {n:6} líneas con {d} decimales");
        }
    }
    if redundantes > 0 {
        println!("  {casos_redundantes} casos con puntos de más en una recta: {redundantes} líneas G1 X Y sacadas antes de comparar");
    }
    if distintos > 0 {
        println!("{distintos} casos con otra estructura (SEGUIR)");
    }
    println!("{iguales} casos idénticos ({errores} terminan en el mismo error)");
    for (m, n) in &motivos {
        println!("  {n:4} × {m}");
    }
}
