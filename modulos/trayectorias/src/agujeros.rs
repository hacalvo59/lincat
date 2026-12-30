//! Operaciones sobre agujeros y ranuras (fresado circular, alesado en hélice, roscado con
//! fresa y ranura). Todo en Q64, escribiendo directo los G1/G2/G3.
//!
//! - Fresado circular: pasadas concéntricas desde el centro; cada una entra con
//!   medio círculo tangente, da la vuelta y sale con otro medio círculo.
//! - Mandrinado helicoidal: por cada radio (de adentro hacia afuera) baja en hélice
//!   hasta el fondo, da una vuelta plana y vuelve al centro.
//! - Fresado de rosca: hélice con el paso de la rosca. Interior: baja por el centro,
//!   entra y sube (a derecha, antihorario). Exterior: entra desde afuera y baja (a
//!   derecha, horario). Pasadas radiales de profundidad creciente.
//! - Ranura: dos rectas y dos semicírculos iguales; desbaste por la línea de centros
//!   en rampa y óvalos concéntricos hasta el borde.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use crate::pasadas::niveles;
use funcion_mat::tornillo;
use tabla::{flag, pos};
use tensor::{casilla, recetas, Corrida, Tensor};
use motor::q64::{Punto2, Q64};

/// Parámetros de las operaciones sobre agujeros.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ParamAgujeros {
    /// Diámetro del agujero (o el mayor de la rosca); 0 = el del círculo dibujado.
    pub diametro: Q64,
    /// Distancia entre pasadas radiales (0 = el 45 % del diámetro de la fresa).
    pub paso_radial: Q64,
    /// Helicoidal: bajada por vuelta (0 = la de una rampa de 3°). Rosca: el paso.
    pub paso_helice: Q64,
    /// Rosca: pasadas radiales (de la menos honda a la final).
    pub pasadas_rosca: u8,
    pub rosca_exterior: bool,
    pub rosca_izquierda: bool,
    /// Ranura: por el tensor (lo escribe el CAM: entra a pique y, si es más ancha que la fresa, la
    /// pared la compensa el control).
    pub tensor: bool,
}

impl ParamAgujeros {
    pub const DE_FABRICA: ParamAgujeros = ParamAgujeros { diametro: Q64::CERO, paso_radial: Q64::CERO, paso_helice: Q64::CERO, pasadas_rosca: 1, rosca_exterior: false, rosca_izquierda: false, tensor: false };
}

/// Tangente de 3° (la pendiente de las rampas).
/// tan 3° = 0,05240777928304120403…, al Q64 más cercano (calculada con 80 cifras). En Q32 valía
/// 0,0524139 (corrida 6·10⁻⁶ desde antes de la migración).
const TAN3: Q64 = Q64(966_752_891_905_718_544);

/// Radios de las pasadas radiales hasta `final_`: la primera a lo sumo `r` (barre el
/// centro), separadas a lo sumo `paso`. De adentro hacia afuera.
fn radios(final_: Q64, r: Q64, paso: Q64, out: &mut [Q64; 64]) -> usize {
    if final_ <= Q64::CERO {
        return 0;
    }
    let mut n = 1usize;
    while n < out.len() && final_ - paso * Q64::de_entero(n as i64 - 1) > r {
        n += 1;
    }
    for k in 0..n {
        let rho = final_ - paso * Q64::de_entero((n - 1 - k) as i64);
        out[k] = rho.max(Q64::CERO);
    }
    n
}

fn ir_a<F: FnMut(&[u8])>(w: &mut Escritor<F>, p: &ParametrosCorte, q: Punto2, z: Q64) {
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    w.texto("G0").palabra('X', q.x).palabra('Y', q.y).fin();
    if let Some(za) = p.z_avance.filter(|za| *za > z) {
        w.texto("G0").palabra('Z', za).fin();
    }
    w.texto("G1").palabra('Z', z).avance(p.avance_z).fin();
}

fn paso_radial(p: &ParametrosCorte, o: &ParamAgujeros) -> Q64 {
    let d = p.diametro;
    let paso = if o.paso_radial > Q64::CERO { o.paso_radial } else { d * Q64::de_fraccion(9, 20) };
    // Entre vueltas concéntricas, a lo sumo 0,95·D: no quedan crestas.
    paso.min(d * Q64::de_fraccion(19, 20))
}

/// Fresado circular de un agujero de radio `radio` con centro `c`.
/// Cada pasada: medio círculo de entrada, la vuelta y medio círculo de salida, todo con
/// la máquina de capas (círculo).
pub fn circular<F: FnMut(&[u8])>(c: Punto2, radio: Q64, p: &ParametrosCorte, o: &ParamAgujeros, antihorario: bool, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let r = p.diametro.mul(Q64::MEDIO);
    let rc = radio - r - p.sobremetal_pared;
    if rc < Q64::CERO {
        return Err(ErrorGenerar::Parametro("la fresa es más grande que el agujero"));
    }
    let mut rs = [Q64::CERO; 64];
    let n = radios(rc, r, paso_radial(p, o), &mut rs);
    for (_, zb) in niveles(p) {
        // Baja en el centro (agujero previo o fresa que corte al centro).
        ir_a(w, p, c, zb);
        for &rho in rs[..n].iter().filter(|r| **r > Q64::de_fraccion(1, 1000)) {
            vuelta_tangente(w, c, rho, antihorario, p.avance)?;
        }
    }
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(())
}

/// Mandrinado helicoidal de un agujero de radio `radio` con centro `c`: por cada radio,
/// una hélice (círculo + paso repartido hasta el fondo) y una vuelta plana.
pub fn helicoidal<F: FnMut(&[u8])>(c: Punto2, radio: Q64, p: &ParametrosCorte, o: &ParamAgujeros, antihorario: bool, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let r = p.diametro.mul(Q64::MEDIO);
    let rc = radio - r - p.sobremetal_pared;
    if rc <= Q64::de_fraccion(1, 100) {
        return Err(ErrorGenerar::Parametro("para el mandrinado helicoidal el agujero tiene que ser más grande que la fresa"));
    }
    let mut rs = [Q64::CERO; 64];
    let n = radios(rc, r, paso_radial(p, o), &mut rs);
    let arriba = p.z_superficie;
    let horario = !antihorario;
    for &rho in rs[..n].iter().filter(|r| **r > Q64::de_fraccion(1, 1000)) {
        let paso = if o.paso_helice > Q64::CERO { o.paso_helice } else { (Q64::TAU * rho * TAN3).max(Q64::de_fraccion(1, 20)) };
        // Vueltas iguales que no bajan más que el paso.
        let vueltas = (-(-(p.profundidad / paso)).piso()).max(1) as u64;
        let tabla = vuelta(rho)?;
        let tablas: [&[Punto2]; 1] = [&tabla];
        ir_a(w, p, Punto2::new(c.x + rho, c.y), arriba);
        let mut t = recetas::circulo(c, BITS, horario, 0)?;
        t.suma(arriba, -p.profundidad, vueltas * N)?;
        let mut helice = t.correr(&tablas)?;
        for _ in 0..vueltas {
            arco_de(w, &mut helice, N, p.avance);
        }
        // Una vuelta plana en el fondo y al centro.
        let plano = recetas::circulo(c, BITS, horario, 0)?;
        arco_de(w, &mut plano.correr(&tablas)?, N, p.avance);
        w.texto("G1").palabra('X', c.x).palabra('Y', c.y).avance(p.avance).fin();
        w.texto("G0").palabra('Z', p.z_seguro).fin();
    }
    Ok(())
}

/// Fresado de rosca de diámetro mayor `mayor` con centro `c`. El largo es la profundidad.
/// Los radios de las pasadas los da Profundidad (ISO exacta); cada pasada es una hélice
/// con el paso de la rosca y un tope en Z entre el fondo y la superficie.
pub fn rosca<F: FnMut(&[u8])>(c: Punto2, mayor: Q64, p: &ParametrosCorte, o: &ParamAgujeros, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let r = p.diametro.mul(Q64::MEDIO);
    let paso = o.paso_helice;
    if paso <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la rosca necesita el paso"));
    }
    if mayor <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la rosca necesita el diámetro mayor"));
    }
    let afuera = if o.rosca_exterior { flag::AFUERA } else { 0 };
    let mut rs64 = [Q64::CERO; tornillo::PASADAS_MAX];
    let n = tornillo::profundidad(mayor, paso, o.pasadas_rosca.max(1), r, afuera, &mut rs64)?;
    let rs: [Q64; tornillo::PASADAS_MAX] = rs64.map(|v| v);
    let (arriba, fondo) = (p.z_superficie, p.z_superficie - p.profundidad);
    let vueltas = (-(-(p.profundidad / paso)).piso()).max(1) as u64;
    // Concordante: interior sube (a derecha antihorario), exterior baja (a derecha horario).
    let horario = o.rosca_exterior != o.rosca_izquierda;
    let (desde, sube) = if o.rosca_exterior { (arriba, -paso) } else { (fondo, paso) };
    // Afuera: más allá de la cresta de la rosca, con 1 mm de aire.
    let afuera_x = c.x + mayor.mul(Q64::MEDIO) + r + tornillo::altura_rosca(paso, true) + Q64::UNO;
    for &rho in &rs[..n] {
        let tabla = vuelta(rho)?;
        let tablas: [&[Punto2]; 1] = [&tabla];
        let mut t = recetas::helice(c, desde, BITS, horario, 0, sube)?;
        t.tope(fondo, arriba)?;
        let mut helice = t.correr(&tablas)?;
        if o.rosca_exterior {
            // Entra desde afuera, baja en hélice y sale.
            ir_a(w, p, Punto2::new(afuera_x, c.y), arriba);
            w.texto("G1").palabra('X', c.x + rho).avance(p.avance).fin();
        } else {
            // Baja por el centro hasta el fondo, entra, sube en hélice y sale.
            ir_a(w, p, c, fondo);
            medio_circulo(w, c, rho, horario, true, p.avance)?;
        }
        for _ in 0..vueltas {
            arco_de(w, &mut helice, N, p.avance);
        }
        if o.rosca_exterior {
            w.texto("G1").palabra('X', afuera_x).avance(p.avance).fin();
        } else {
            medio_circulo(w, c, rho, horario, false, p.avance)?;
        }
        w.texto("G0").palabra('Z', p.z_seguro).fin();
    }
    Ok(())
}

// ── La máquina de capas y su post ─────────────────────────────────────────

/// Bits de la vuelta para el programa: el G-code solo lee vueltas y medias vueltas,
/// exactas con cualquier cantidad de pasos (la regla de 1 µm es para interpolar).
const BITS: u8 = tornillo::BITS_MIN;
const N: u64 = 1 << BITS;


/// La tabla de una vuelta de radio `radio` (Tamaño).
fn vuelta(radio: Q64) -> Result<[Punto2; N as usize], ErrorGenerar> {
    let mut t = [Punto2::ORIGEN; N as usize];
    tornillo::tamano(radio, BITS, &mut t)?;
    Ok(t)
}

/// El post: escribe el arco que recorre el tensor en `ticks` ticks. El flag de sentido da
/// G2 o G3, el pivote de la vuelta da I J y, si eleva está encendida, la Z.
fn arco_de<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: &mut Corrida, ticks: u64, avance: Q64) {
    let desde = m.punto();
    m.saltar(ticks);
    let hasta = m.punto();
    let t = m.tensor();
    let horario = t.flag(flag::HORARIO);
    let rota = t.matriz(pos::ROTA);
    let c = Punto2::new(rota[casilla::PIVOTE_X], rota[casilla::PIVOTE_Y]);
    w.texto(if horario { "G2" } else { "G3" }).palabra('X', hasta.x).palabra('Y', hasta.y);
    if t.encendida(pos::ELEVA) {
        w.palabra('Z', hasta.z);
    }
    w.palabra('I', c.x - desde.x).palabra('J', c.y - desde.y).avance(avance).fin();
}

/// El post de una recta: salta `ticks` y escribe G1 hasta el punto (con Z si hay paso).
fn recta_de<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: &mut Corrida, ticks: u64, avance: Q64) {
    m.saltar(ticks);
    let q = m.punto();
    w.texto("G1").palabra('X', q.x).palabra('Y', q.y);
    if m.tensor().encendida(pos::ELEVA) {
        w.palabra('Z', q.z);
    }
    w.avance(avance).fin();
}

/// Medio círculo tangente entre el centro `c` y la pared a `rho` (+X): de entrada (del
/// centro a la pared) o de salida. Es un círculo de radio rho/2 centrado entre los dos.
fn medio_circulo<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: Punto2, rho: Q64, horario: bool, entrada: bool, avance: Q64) -> Result<(), ErrorGenerar> {
    let h = rho.mul(Q64::MEDIO);
    let tabla = vuelta(h)?;
    let tablas: [&[Punto2]; 1] = [&tabla];
    let inicio = if entrada { (N / 2) as u32 } else { 0 };
    let m = recetas::circulo(Punto2::new(c.x + h, c.y), BITS, horario, inicio)?;
    arco_de(w, &mut m.correr(&tablas)?, N / 2, avance);
    Ok(())
}

/// Medio círculo de entrada, la vuelta a radio `rho` y medio círculo de salida.
fn vuelta_tangente<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: Punto2, rho: Q64, antihorario: bool, avance: Q64) -> Result<(), ErrorGenerar> {
    let horario = !antihorario;
    medio_circulo(w, c, rho, horario, true, avance)?;
    let tabla = vuelta(rho)?;
    let tablas: [&[Punto2]; 1] = [&tabla];
    let m = recetas::circulo(c, BITS, horario, 0)?;
    arco_de(w, &mut m.correr(&tablas)?, N, avance);
    medio_circulo(w, c, rho, horario, false, avance)
}

/// Ranura: un óvalo (dos rectas paralelas y dos semicírculos de radio `radio` con
/// centros `c1` y `c2`). Por nivel: rampa de ida y vuelta por la línea de centros (giro
/// sobre los dos centros + Z repartida) y óvalos concéntricos (la vuelta orientada
/// perpendicular a la línea de centros).
pub fn ranura<F: FnMut(&[u8])>(c1: Punto2, c2: Punto2, radio: Q64, p: &ParametrosCorte, o: &ParamAgujeros, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let r = p.diametro.mul(Q64::MEDIO);
    let rc = radio - r - p.sobremetal_pared;
    if rc < -Q64::de_fraccion(1, 1000) {
        return Err(ErrorGenerar::Parametro("la fresa es más ancha que la ranura"));
    }
    let rc = rc.max(Q64::CERO);
    let (dx, dy) = (c2.x - c1.x, c2.y - c1.y);
    let largo = (dx * dx + dy * dy).raiz();
    if largo <= Q64::de_fraccion(1, 1000) {
        return Err(ErrorGenerar::Parametro("la ranura no tiene largo"));
    }
    let u = Punto2::new(dx / largo, dy / largo);
    let mut rs = [Q64::CERO; 64];
    let nr = radios(rc, r, paso_radial(p, o), &mut rs);
    let vaiven = [c2, c1];
    let mut z_ant = p.z_superficie;
    for (_, zb) in niveles(p) {
        // Rampa de ida y vuelta por la línea de centros hasta el nivel, desde c1.
        ir_a(w, p, c1, z_ant);
        let idas = ((-(-((z_ant - zb) / (largo * TAN3))).piso()).max(1) as u64).min(64);
        let mut m = Tensor::VACIO;
        m.vuelta(Punto2::ORIGEN, 1, 1, 0)?;
        m.suma(z_ant, zb - z_ant, idas)?;
        let tablas: [&[Punto2]; 1] = [&vaiven];
        let mut rampa = m.correr(&tablas)?;
        for _ in 0..idas {
            recta_de(w, &mut rampa, 1, p.avance);
        }
        // Termina la línea de centros plana y queda en c2.
        if idas % 2 == 1 {
            w.texto("G1").palabra('X', c1.x).palabra('Y', c1.y).avance(p.avance).fin();
        }
        w.texto("G1").palabra('X', c2.x).palabra('Y', c2.y).avance(p.avance).fin();
        // Óvalos concéntricos (antihorarios: concordante por dentro), desde c2.
        for &rho in rs[..nr].iter().filter(|r| **r > Q64::de_fraccion(1, 1000)) {
            let mut vuelta = [Punto2::ORIGEN; N as usize];
            tornillo::tamano_orientado(rho, u, BITS, &mut vuelta)?;
            let tablas: [&[Punto2]; 1] = [&vuelta];
            // A la derecha de la línea de centros (3/4 de vuelta) y a la izquierda (1/4).
            let (der, izq) = ((3 * N / 4) as u32, (N / 4) as u32);
            let a = c2 + vuelta[der as usize];
            w.texto("G1").palabra('X', a.x).palabra('Y', a.y).avance(p.avance).fin();
            arco_de(w, &mut recetas::circulo(c2, BITS, false, der)?.correr(&tablas)?, N / 2, p.avance);
            let mut lado = recetas::circulo(c1, BITS, false, izq)?.correr(&tablas)?;
            recta_de(w, &mut lado, 0, p.avance);
            arco_de(w, &mut lado, N / 2, p.avance);
            w.texto("G1").palabra('X', a.x).palabra('Y', a.y).fin();
            w.texto("G1").palabra('X', c2.x).palabra('Y', c2.y).fin();
        }
        z_ant = zb;
    }
    w.texto("G0").palabra('Z', p.z_seguro).fin();
    Ok(())
}

/// Si el contorno es un óvalo de ranura (dos rectas y dos semicírculos del mismo
/// radio), sus dos centros y el radio.
pub fn ovalo(tramo: &[dibujo::contorno::Elemento]) -> Option<(Punto2, Punto2, Q64)> {
    use dibujo::contorno::Figura;
    if tramo.len() != 4 {
        return None;
    }
    let tol = Q64::de_fraccion(1, 1000);
    let mut arcos = [(Punto2::ORIGEN, Q64::CERO); 2];
    let (mut na, mut nl) = (0, 0);
    for e in tramo {
        match e.figura {
            Figura::Arco { c, r, barrido, .. } if (barrido.abs() - Q64::PI).abs() < Q64::de_fraccion(1, 100) && na < 2 => {
                arcos[na] = (c, r);
                na += 1;
            }
            Figura::Linea { .. } => nl += 1,
            _ => return None,
        }
    }
    let ((c1, r1), (c2, r2)) = (arcos[0], arcos[1]);
    (na == 2 && nl == 2 && (r1 - r2).abs() < tol && c1.distancia(&c2) > tol).then_some((c1, c2, r1))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use codigo_g::trayectoria::{recorrer, TipoMovimiento, Tramo};
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }
    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    /// Corre `f` y devuelve el programa y los puntos de corte (x, y, z), cada 0,2 mm.
    fn correr(f: impl FnOnce(&mut Escritor<&mut dyn FnMut(&[u8])>)) -> (String, Vec<(f64, f64, f64)>, Vec<codigo_g::trayectoria::Movimiento>) {
        let mut g = String::new();
        {
            let mut salida = |l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap());
            let mut w = escritor(&mut salida as &mut dyn FnMut(&[u8]), 3);
            w.texto("G0").palabra('Z', n(5)).fin();
            f(&mut w);
        }
        let (mut pts, mut movs) = (Vec::new(), Vec::new());
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            movs.push(*m);
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            let k = (num(m.longitud) / 0.2) as i64 + 1;
            for i in 0..=k {
                let q = m.tramo.evaluar(Q64::de_fraccion(i, k));
                pts.push((num(q.x), num(q.y), num(q.z)));
            }
        })
        .unwrap();
        (g, pts, movs)
    }

    /// ¿Cuántos puntos de la grilla de un disco (radio `rr`, centro `c`) no quedan a menos
    /// de `r` de un punto de corte a la altura `z`?
    fn sin_barrer(pts: &[(f64, f64, f64)], c: (f64, f64), rr: f64, r: f64, z: f64) -> u32 {
        let fondo: Vec<(f64, f64)> = pts.iter().filter(|q| (q.2 - z).abs() < 1e-6).map(|q| (q.0, q.1)).collect();
        let mut sin = 0;
        let mut y = c.1 - rr;
        while y <= c.1 + rr {
            let mut x = c.0 - rr;
            while x <= c.0 + rr {
                if (x - c.0).powi(2) + (y - c.1).powi(2) <= (rr - 0.05).powi(2) {
                    sin += !fondo.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= r * r + 1e-6) as u32;
                }
                x += 0.4;
            }
            y += 0.4;
        }
        sin
    }

    #[test]
    fn fresado_circular_barre_el_agujero_sin_pasarse() {
        // Agujero Ø30 con fresa de 6, 3 mm de una pasada.
        let p = ParametrosCorte { profundidad: n(3), paso_z: Q64::CERO, ..ParametrosCorte::default() };
        let (g, pts, _) = correr(|w| circular(Punto2::de_enteros(50, 50), n(15), &p, &ParamAgujeros::DE_FABRICA, true, w).unwrap());
        let maxr = pts.iter().filter(|q| q.2 < 0.0).map(|q| ((q.0 - 50.0).powi(2) + (q.1 - 50.0).powi(2)).sqrt()).fold(0.0, f64::max);
        assert!((maxr - 12.0).abs() < 1e-3, "el centro llega a R − r = 12 y no más: {maxr}");
        assert_eq!(sin_barrer(&pts, (50.0, 50.0), 15.0, 3.0, -3.0), 0, "{g}");
        // Un paso pedido de 10 (más que el diámetro) se topea a 0,95·D: sigue barriendo todo.
        let o = ParamAgujeros { paso_radial: n(10), ..ParamAgujeros::DE_FABRICA };
        let (_, pts, _) = correr(|w| circular(Punto2::de_enteros(50, 50), n(15), &p, &o, true, w).unwrap());
        assert_eq!(sin_barrer(&pts, (50.0, 50.0), 15.0, 3.0, -3.0), 0, "con el paso topeado");
        // Entradas y salidas tangentes: arcos de medio círculo.
        assert!(g.contains("G3 X62 Y50 I6 J0") && g.contains("G3 X50 Y50 I-6 J0"), "{g}");
        // Fresa más grande que el agujero.
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(circular(Punto2::ORIGEN, n(2), &p, &ParamAgujeros::DE_FABRICA, true, &mut w).is_err());
    }

    #[test]
    fn mandrinado_helicoidal_baja_en_helice_y_barre() {
        let p = ParametrosCorte { profundidad: n(10), ..ParametrosCorte::default() };
        let o = ParamAgujeros { paso_helice: n(1), ..ParamAgujeros::DE_FABRICA };
        let (g, pts, movs) = correr(|w| helicoidal(Punto2::de_enteros(0, 0), n(10), &p, &o, true, w).unwrap());
        // Cada vuelta baja 1 mm (hélices completas de G3 con Z).
        let helices: Vec<&codigo_g::trayectoria::Arco> = movs.iter().filter_map(|m| if let Tramo::Arco(a) = &m.tramo { Some(a) } else { None }).filter(|a| a.axial != Q64::CERO).collect();
        assert!(!helices.is_empty() && helices.iter().all(|a| (a.axial + Q64::UNO).abs() < Q64::de_fraccion(1, 1000) && (a.barrido - Q64::TAU).abs() < Q64::de_fraccion(1, 1000)), "{g}");
        let maxr = pts.iter().filter(|q| q.2 < 0.0).map(|q| (q.0 * q.0 + q.1 * q.1).sqrt()).fold(0.0, f64::max);
        assert!((maxr - 7.0).abs() < 1e-3, "{maxr}");
        assert_eq!(sin_barrer(&pts, (0.0, 0.0), 10.0, 3.0, -10.0), 0);
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(helicoidal(Punto2::ORIGEN, n(3), &p, &o, true, &mut w).is_err(), "agujero del tamaño de la fresa");
    }

    #[test]
    fn fresado_de_rosca_interior_y_exterior() {
        // M12 × 1,75 con fresa de roscar de 8, 10 mm de largo, a derecha.
        let p = ParametrosCorte { diametro: n(8), profundidad: n(10), ..ParametrosCorte::default() };
        let o = ParamAgujeros { paso_helice: Q64::de_fraccion(7, 4), pasadas_rosca: 2, ..ParamAgujeros::DE_FABRICA };
        let (g, _, movs) = correr(|w| rosca(Punto2::ORIGEN, n(12), &p, &o, w).unwrap());
        let helices: Vec<&codigo_g::trayectoria::Arco> = movs.iter().filter_map(|m| if let Tramo::Arco(a) = &m.tramo { Some(a) } else { None }).filter(|a| a.axial != Q64::CERO).collect();
        // Interior a derecha: sube antihorario, 1,75 por vuelta, y la pasada final a R = 6 − 4 = 2.
        assert!(helices.iter().all(|a| a.barrido > Q64::CERO && a.axial > Q64::CERO), "{g}");
        assert!(helices.iter().any(|a| (a.axial - Q64::de_fraccion(7, 4)).abs() < Q64::de_fraccion(1, 1000)));
        assert!(helices.iter().any(|a| (a.radio - n(2)).abs() < Q64::de_fraccion(1, 1000)), "pasada final");
        let primera = helices.iter().map(|a| a.radio).fold(n(100), |m, r| m.min(r));
        assert!(primera < n(2), "la primera pasada es menos honda: {primera:?}");
        // Arranca abajo (−10) y llega hasta arriba.
        assert!(g.contains("G1 Z-10"), "{g}");
        // A izquierda: sube horario.
        let (_, _, movs) = correr(|w| rosca(Punto2::ORIGEN, n(12), &p, &ParamAgujeros { rosca_izquierda: true, ..o }, w).unwrap());
        assert!(movs.iter().filter_map(|m| if let Tramo::Arco(a) = &m.tramo { Some(a) } else { None }).filter(|a| a.axial != Q64::CERO).all(|a| a.barrido < Q64::CERO && a.axial > Q64::CERO));
        // Exterior a derecha: baja horario, final a R = 6 + 4 = 10.
        let (_, _, movs) = correr(|w| rosca(Punto2::ORIGEN, n(12), &p, &ParamAgujeros { rosca_exterior: true, ..o }, w).unwrap());
        let he: Vec<&codigo_g::trayectoria::Arco> = movs.iter().filter_map(|m| if let Tramo::Arco(a) = &m.tramo { Some(a) } else { None }).filter(|a| a.axial != Q64::CERO).collect();
        assert!(he.iter().all(|a| a.barrido < Q64::CERO && a.axial < Q64::CERO));
        assert!(he.iter().any(|a| (a.radio - n(10)).abs() < Q64::de_fraccion(1, 1000)));
        // Sin paso: error.
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(rosca(Punto2::ORIGEN, n(12), &p, &ParamAgujeros::DE_FABRICA, &mut w).is_err());
    }

    #[test]
    fn ranura_barre_el_ovalo_sin_pasarse() {
        // Ranura de 40 entre centros, ancho 14 (radio 7), fresa de 6, 4 mm en pasadas de 2.
        let p = ParametrosCorte { profundidad: n(4), paso_z: n(2), ..ParametrosCorte::default() };
        let (c1, c2) = (Punto2::de_enteros(10, 10), Punto2::de_enteros(50, 10));
        let (g, pts, _) = correr(|w| ranura(c1, c2, n(7), &p, &ParamAgujeros::DE_FABRICA, w).unwrap());
        // Nada se aleja más de R − r = 4 de la línea de centros.
        let a_linea = |x: f64, y: f64| {
            let t = ((x - 10.0) / 40.0).clamp(0.0, 1.0);
            ((x - (10.0 + 40.0 * t)).powi(2) + (y - 10.0).powi(2)).sqrt()
        };
        let maxd = pts.iter().filter(|q| q.2 < 0.0).map(|q| a_linea(q.0, q.1)).fold(0.0, f64::max);
        assert!((maxd - 4.0).abs() < 1e-3, "{maxd}");
        // Todo el óvalo barrido en el fondo.
        let fondo: Vec<(f64, f64)> = pts.iter().filter(|q| (q.2 + 4.0).abs() < 1e-6).map(|q| (q.0, q.1)).collect();
        let mut sin = 0;
        let mut y = 3.2;
        while y < 16.8 {
            let mut x = 3.2;
            while x < 56.8 {
                if a_linea(x, y) <= 6.95 {
                    sin += !fondo.iter().any(|&(px, py)| (px - x).powi(2) + (py - y).powi(2) <= 9.0 + 1e-6) as u32;
                }
                x += 0.4;
            }
            y += 0.4;
        }
        assert_eq!(sin, 0, "{g}");
        // Fresa más ancha que la ranura.
        let mut w = escritor(|_: &[u8]| {}, 3);
        assert!(ranura(c1, c2, n(2), &p, &ParamAgujeros::DE_FABRICA, &mut w).is_err());
    }
}
