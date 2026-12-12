//! **Prototipo (2026-12-05): canales sobre un contador único.** La idea: un solo
//! contador `t` (entero, ticks de 1 µm de camino) y cada acción lo consume. Todo lo demás es
//! dato fijo, cargado una vez.
//!
//! **Maquinado(t) = ( Forma(t mod L), Perfil(t) )**
//!
//! - **La Forma:** los tramos del recorrido (recta, arco), cada uno con su sumador sobre el
//!   contador. Una figura cerrada se recorre en vueltas, como la vuelta de un círculo.
//! - **El Perfil:** la altura, una lista de quiebres (t, Z) con rectas entre ellos. Niveles,
//!   rampas, puentes y cuña son puntos del mismo perfil (los arma una función de carga).
//! - **La lectura** no tiene estado: el punto en `t` sale de los datos y de `t`.
//!
//! Se prueba aparte del tensor para comparar; si se confirma, pasa a la norma.

use funcion_mat::{fuera, FueraDeDominio};
use motor::q64::{Punto2, Punto3, Q64};
use tabla::id;

/// Un tramo de la forma: empieza en el tick `t0` (dentro de la vuelta) y dura `n` ticks.
#[derive(Copy, Clone, Debug)]
pub enum Tramo {
    /// De `a` a `b`.
    Recta { a: Punto2, b: Punto2, t0: i64, n: i64 },
    /// Centro, radio, ángulo de partida y barrido (con signo), evaluado en la lectura.
    Arco { c: Punto2, r: Q64, ang: Q64, barrido: Q64, t0: i64, n: i64 },
    /// El mismo arco leído de una tabla de una vuelta (2^bits puntos, cargada una vez): el
    /// índice avanza `pasos` en `n` ticks desde `inicio` (hacia atrás si `pasos` < 0).
    ArcoTabla { c: Punto2, tabla: u8, bits: u8, inicio: i64, pasos: i64, fin: Punto2, t0: i64, n: i64 },
    /// Arco de elipse: centro, radio en X, radio en Y, ángulo de partida y barrido (con signo).
    /// El punto es `(c.x + rx·cos a, c.y + ry·sen a)`, con `a` repartido en los `n` ticks (el
    /// ángulo avanza parejo; sobre la curva, la velocidad cambia como rx/ry). Con rx = ry es el
    /// arco de siempre.
    /// (De comparación: calcula seno y coseno en la lectura. Para leer, `ElipseTabla`.)
    Elipse { c: Punto2, rx: Q64, ry: Q64, ang: Q64, barrido: Q64, t0: i64, n: i64 },
    /// **El arco de elipse leído de la tabla de un octavo con el dado del plano**: sin seno ni
    /// coseno en la lectura. Los ángulos en casillas de 1/16 de grado (`a0`, `barrido` con
    /// signo; la vuelta tiene `VUELTA` casillas); entre dos casillas, la recta que las une. El
    /// ángulo avanza con el recíproco cargado (`recip` = ⌈|barrido|·2⁶⁴/n⌉): sin división, y en
    /// el último tick cae justo en la casilla final.
    ElipseTabla { c: Punto2, rx: Q64, ry: Q64, tabla: u8, a0: i64, barrido: i64, recip: u128, t0: i64, n: i64 },
}

/// Casillas de un octavo de vuelta: 45° en 1/16 de grado (la unidad de la fuente vectorial).
pub const OCTAVO: i64 = 720;
/// Casillas de la vuelta: 8 octavos (5 760, 1/16 de grado cada una).
pub const VUELTA: i64 = 8 * OCTAVO;

/// La carga de la tabla de un octavo: (coseno, seno) de 0 a 45° en 1/16 de grado (721
/// casillas). El único lugar con seno y coseno; el resto de la vuelta lo da el dado del plano.
pub fn cargar_octavo(t: &mut [Punto2]) -> Result<(), ()> {
    if t.len() <= OCTAVO as usize {
        return Err(());
    }
    for (k, p) in t.iter_mut().take(OCTAVO as usize + 1).enumerate() {
        let (s, c) = Q64::PI.mul_div(Q64(k as i128), Q64(2880)).sin_cos();
        *p = Punto2::new(c, s);
    }
    Ok(())
}

/// (coseno, seno) de la casilla `k` de la vuelta (0 ≤ k < `VUELTA`), leída del octavo con el
/// dado del plano: el octavo `o` dice si se lee al revés (espejo), si se cambian los ejes y qué
/// signos van. Sin decisiones: máscaras de bits.
#[inline]
pub fn en_vuelta(octavo: &[Punto2], k: i64) -> (i128, i128) {
    let o = k / OCTAVO;
    let r = k - o * OCTAVO;
    let espejo = o & 1;
    let p = octavo[(r + espejo * (OCTAVO - 2 * r)) as usize];
    // Las máscaras del octante, en 128 bits (el punto es Q64).
    let cambio = -((((o + 1) >> 1) & 1) as i128);
    let (x, y) = ((p.x.0 & !cambio) | (p.y.0 & cambio), (p.y.0 & !cambio) | (p.x.0 & cambio));
    let (mx, my) = (-((((o + 2) >> 2) & 1) as i128), -(((o >> 2) & 1) as i128));
    ((x ^ mx) - mx, (y ^ my) - my)
}

impl Tramo {
    /// El arco de elipse de tabla, con su recíproco cargado.
    pub fn elipse_tabla(c: Punto2, rx: Q64, ry: Q64, tabla: u8, a0: i64, barrido: i64, t0: i64, n: i64) -> Tramo {
        let n = n.max(1);
        let recip = ((barrido.unsigned_abs() as u128) << 64).div_ceil(n as u128);
        Tramo::ElipseTabla { c, rx, ry, tabla, a0: a0.rem_euclid(VUELTA), barrido, recip, t0, n }
    }
}

impl Tramo {
    pub const fn inicio_t(&self) -> i64 {
        match *self {
            Tramo::Recta { t0, .. } | Tramo::Arco { t0, .. } | Tramo::ArcoTabla { t0, .. } | Tramo::Elipse { t0, .. } | Tramo::ElipseTabla { t0, .. } => t0,
        }
    }

    pub const fn largo_t(&self) -> i64 {
        match *self {
            Tramo::Recta { n, .. } | Tramo::Arco { n, .. } | Tramo::ArcoTabla { n, .. } | Tramo::Elipse { n, .. } | Tramo::ElipseTabla { n, .. } => n,
        }
    }
}

/// La forma: los tramos en orden (cada uno empieza donde termina el anterior) y su largo.
#[derive(Copy, Clone)]
pub struct Forma<'a> {
    pub tramos: &'a [Tramo],
    pub largo: i64,
    pub cerrada: bool,
}

impl Forma<'_> {
    /// El tramo que contiene el tick `u` (búsqueda binaria sobre los inicios).
    fn tramo(&self, u: i64) -> &Tramo {
        let (mut lo, mut hi) = (0usize, self.tramos.len());
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if self.tramos[m].inicio_t() <= u { lo = m } else { hi = m }
        }
        &self.tramos[lo]
    }

    /// El punto en el tick `u` de la vuelta (0 ≤ u ≤ largo).
    pub fn punto(&self, u: i64, tablas: &[&[Punto2]]) -> Punto2 {
        let tr = self.tramo(u);
        let local = (u - tr.inicio_t()).clamp(0, tr.largo_t());
        // La parte del tramo: una razón de enteros sobre un valor Q64 (mul_div, un redondeo).
        let (num, den) = (Q64(local as i128), Q64(tr.largo_t().max(1) as i128));
        match *tr {
            Tramo::Recta { a, b, .. } => Punto2::new(a.x + (b.x - a.x).mul_div(num, den), a.y + (b.y - a.y).mul_div(num, den)),
            Tramo::Arco { c, r, ang, barrido, .. } => c.polar(r, ang + barrido.mul_div(num, den)),
            Tramo::Elipse { c, rx, ry, ang, barrido, .. } => {
                let (sen, cos) = (ang + barrido.mul_div(num, den)).sin_cos();
                Punto2::new(c.x + rx * cos, c.y + ry * sen)
            }
            Tramo::ElipseTabla { c, rx, ry, tabla, a0, barrido, recip, .. } => {
                let mov = ((local as u128 * recip) >> 32) as i64;
                let m = barrido >> 63;
                let pos = (a0 << 32) + ((mov ^ m) - m);
                let k = (pos >> 32).rem_euclid(VUELTA);
                let frac = (pos & 0xFFFF_FFFF) as i128;
                let t = tablas[tabla as usize];
                let (c0, s0) = en_vuelta(t, k);
                let (c1, s1) = en_vuelta(t, if k + 1 == VUELTA { 0 } else { k + 1 });
                let cos = c0 + ((c1 - c0).saturating_mul(frac) >> 32);
                let sen = s0 + ((s1 - s0).saturating_mul(frac) >> 32);
                Punto2::new(c.x + rx * Q64(cos), c.y + ry * Q64(sen))
            }
            Tramo::ArcoTabla { c, tabla, bits, inicio, pasos, fin, n, .. } => {
                if local >= n {
                    return fin;
                }
                // El índice que toca a este tick: una sola división, sin estado.
                let k = (pasos as i128 * local as i128 * 2 + n as i128) / (2 * n as i128);
                let idx = ((inicio as i128 + k) & ((1i128 << bits) - 1)) as usize;
                let v = tablas[tabla as usize][idx];
                Punto2::new(c.x + v.x, c.y + v.y)
            }
        }
    }
}

/// El perfil: quiebres (t, Z) ordenados; entre dos quiebres, recta. Dos quiebres en el mismo
/// t son un salto: en ese t vale el segundo.
#[derive(Copy, Clone)]
pub struct Perfil<'a> {
    pub quiebres: &'a [(i64, Q64)],
}

impl Perfil<'_> {
    /// La Z en el tick `t`.
    pub fn z(&self, t: i64) -> Q64 {
        let q = self.quiebres;
        // El último quiebre con t_i ≤ t.
        let (mut lo, mut hi) = (0usize, q.len());
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if q[m].0 <= t { lo = m } else { hi = m }
        }
        match q.get(lo + 1) {
            Some(&(t1, z1)) if t1 > q[lo].0 => {
                let (t0, z0) = q[lo];
                z0 + (z1 - z0).mul_div(Q64((t - t0) as i128), Q64((t1 - t0) as i128))
            }
            _ => q[lo].1,
        }
    }
}

/// El maquinado: una forma, un perfil y el contador de 0 a `total`.
#[derive(Copy, Clone)]
pub struct Maquinado<'a> {
    pub forma: Forma<'a>,
    pub perfil: Perfil<'a>,
    pub total: i64,
}

impl Maquinado<'_> {
    /// El punto en el tick `t`: la forma en `t` dentro de su vuelta y el perfil en `t`.
    pub fn punto(&self, t: i64, tablas: &[&[Punto2]]) -> Punto3 {
        let l = self.forma.largo;
        let u = if self.forma.cerrada && t > 0 && t % l == 0 { l } else if self.forma.cerrada { t.rem_euclid(l) } else { t.clamp(0, l) };
        let p = self.forma.punto(u, tablas);
        Punto3::new(p.x, p.y, self.perfil.z(t))
    }
}

/// Lo que define los puentes de un camino, en ticks.
#[derive(Copy, Clone, Debug)]
pub struct DatosPuentes {
    pub n: i64,
    pub medio: i64,
    pub arriba: Q64,
    /// Lo que baja por mm de camino al salir.
    pub bajada: Q64,
}

/// **Carga del perfil de un contorno cerrado** (una función finita, una vez): por nivel, la
/// rampa repartida en las vueltas que haga falta (hasta 12), después la cuña; y, encima, el piso
/// de los puentes. Escribe los quiebres en `salida` y devuelve (cuántos, el total de ticks).
#[allow(clippy::too_many_arguments)]
pub fn perfil_contorno(niveles: &[(Q64, Q64)], pendiente: Q64, largo: i64, puentes: Option<DatosPuentes>, salida: &mut [(i64, Q64)]) -> Result<(usize, i64), FueraDeDominio> {
    let mut base = [(0i64, Q64::CERO); 512];
    let mut nb = 0usize;
    let poner = |b: &mut [(i64, Q64); 512], nb: &mut usize, t: i64, z: Q64| -> Result<(), FueraDeDominio> {
        if *nb > 0 && b[*nb - 1] == (t, z) {
            return Ok(());
        }
        if *nb == b.len() {
            return Err(fuera(id::SUMA, "el perfil tiene demasiados quiebres"));
        }
        b[*nb] = (t, z);
        *nb += 1;
        Ok(())
    };
    if largo <= 0 || niveles.is_empty() {
        return Err(fuera(id::SUMA, "el perfil necesita un camino y niveles"));
    }
    // De mm (Q64) a ticks de µm, redondeado.
    let ticks = |v: Q64| ((v.0.saturating_mul(1000) + (1 << 63)) >> 64) as i64;
    let mut t = 0i64;
    poner(&mut base, &mut nb, 0, niveles[0].0)?;
    let mut ultima = niveles[0];
    for &(za, zb) in niveles {
        let rampa = ticks((za - zb) / pendiente).max(0);
        let vueltas = ((rampa + largo - 1) / largo).clamp(1, 12);
        for k in 1..=vueltas {
            let sig = za + Q64((zb.0 - za.0) * k as i128 / vueltas as i128);
            poner(&mut base, &mut nb, t + (rampa / vueltas).min(largo), sig)?;
            poner(&mut base, &mut nb, t + largo, sig)?;
            t += largo;
        }
        ultima = (za, zb);
    }
    // La cuña: lo que dejó la última rampa, plano.
    let cuña = ticks((ultima.0 - ultima.1) / pendiente).min(largo);
    poner(&mut base, &mut nb, t + cuña, ultima.1)?;
    let total = t + cuña;
    let base = &base[..nb];
    let z_base = |t: i64| Perfil { quiebres: base }.z(t);

    let Some(p) = puentes else {
        salida.get_mut(..nb).ok_or(fuera(id::SUMA, "la salida es chica"))?.copy_from_slice(base);
        return Ok((nb, total));
    };
    // El piso de los puentes en t (None fuera de los puentes de su vuelta).
    let por_tick = |v: Q64, d: i64| Q64((d as i128).saturating_mul(v.0) / 1000);
    let piso = |t: i64| -> Option<Q64> {
        let s = t.rem_euclid(largo);
        let k = (s * p.n / largo).clamp(0, p.n - 1);
        let c = crate::centro_puente(largo, p.n, k);
        if s < c - p.medio {
            None
        } else if s <= c + p.medio {
            Some(p.arriba)
        } else {
            Some(p.arriba - por_tick(p.bajada, s - c - p.medio))
        }
    };
    let z = |t: i64| match piso(t) {
        Some(f) => z_base(t).max(f),
        None => z_base(t),
    };
    // Los t donde la combinación puede quebrarse: los de la base, los bordes de cada puente y
    // los cruces del piso con la base (aproximados y ubicados en el tick del quiebre).
    let mut ts = [0i64; 4096];
    let mut nt = 0usize;
    let mut agregar = |t: i64| {
        if t >= 0 && t <= total && nt < ts.len() {
            ts[nt] = t;
            nt += 1;
        }
    };
    for &(tb, _) in base {
        agregar(tb);
    }
    let vueltas = total / largo + 1;
    for v in 0..vueltas {
        for k in 0..p.n {
            let c = v * largo + crate::centro_puente(largo, p.n, k);
            let (ini, fin) = (c - p.medio, c + p.medio);
            agregar(ini - 1);
            agregar(ini);
            agregar(fin);
            // Cruces con la base: lo alto del puente y su bajada contra cada tramo de la base.
            for w in base.windows(2) {
                let ((t0, z0), (t1, z1)) = (w[0], w[1]);
                if t1 <= t0 {
                    continue;
                }
                let pend = (z1 - z0).0 as i128; // por (t1 − t0) ticks
                let dt = (t1 - t0) as i128;
                // Lo alto: z0 + pend·(t − t0)/dt = arriba.
                if pend != 0 {
                    agregar(t0 + ((p.arriba.0 as i128 - z0.0 as i128) * dt / pend) as i64);
                }
                // La bajada: arriba − b·(t − fin)/1000 = z0 + pend·(t − t0)/dt.
                let b = p.bajada.0 as i128;
                let den = pend * 1000 + b * dt;
                if den != 0 {
                    let num = (p.arriba.0 as i128 - z0.0 as i128) * 1000 * dt + b * dt * fin as i128 + pend * 1000 * t0 as i128;
                    agregar((num / den) as i64);
                }
            }
        }
    }
    let ts = &mut ts[..nt];
    ts.sort_unstable();
    // Ubicar cada candidato en el tick exacto del quiebre y escribir el perfil combinado.
    let mut n = 0usize;
    let mut escribir = |t: i64, zz: Q64, n: &mut usize| -> Result<(), FueraDeDominio> {
        if *n > 0 && salida[*n - 1] == (t, zz) {
            return Ok(());
        }
        // Tres seguidos en recta: el del medio sobra.
        if *n >= 2 {
            let ((ta, za_), (tb, zb_)) = (salida[*n - 2], salida[*n - 1]);
            if ta < tb && tb < t && ((zb_ - za_).0 as i128 * (t - tb) as i128 - (zz - zb_).0 as i128 * (tb - ta) as i128).abs() <= (t - ta) as i128 * 4 {
                salida[*n - 1] = (t, zz);
                return Ok(());
            }
        }
        if *n == salida.len() {
            return Err(fuera(id::SUMA, "la salida es chica"));
        }
        salida[*n] = (t, zz);
        *n += 1;
        Ok(())
    };
    let mut previo = i64::MIN;
    for &t in ts.iter() {
        if t == previo {
            continue;
        }
        previo = t;
        // Un salto (el borde de un puente): el valor de antes y el de después.
        let antes = if t > 0 { z(t - 1) } else { z(t) };
        let ahora = z(t);
        let pendiente_antes = if t > 1 { (z(t - 1) - z(t - 2)).abs() } else { Q64::CERO };
        if t > 0 && (ahora - antes).abs() > pendiente_antes + pendiente_antes + Q64(5) {
            // La recta de antes llega a t con su propio valor; el salto es vertical.
            let llega = antes + (antes - if t > 1 { z(t - 2) } else { antes });
            escribir(t, llega, &mut n)?;
        }
        escribir(t, ahora, &mut n)?;
    }
    Ok((n, total))
}

#[cfg(test)]
mod tests_octavo {
    use super::*;

    #[test]
    fn el_octavo_con_el_dado_da_la_vuelta_entera() {
        let mut t = [Punto2::ORIGEN; OCTAVO as usize + 1];
        cargar_octavo(&mut t).unwrap();
        let mut peor = 0i128;
        for k in 0..VUELTA {
            let (c, s) = en_vuelta(&t, k);
            let (s2, c2) = Q64::PI.mul_div(Q64(k as i128), Q64(2880)).sin_cos();
            peor = peor.max((c - c2.0).abs()).max((s - s2.0).abs());
        }
        // El seno y el coseno de cada casilla, a unas pocas unidades de 2⁻⁶⁴.
        assert!(peor <= 8, "lo más lejos: {peor}");
        // Las casillas de los ejes, exactas.
        assert_eq!(en_vuelta(&t, 0), (Q64::UNO.0, 0));
        assert_eq!(en_vuelta(&t, 1440), (0, Q64::UNO.0));
        assert_eq!(en_vuelta(&t, 2880), (-Q64::UNO.0, 0));
        assert_eq!(en_vuelta(&t, 4320), (0, -Q64::UNO.0));
    }

    #[test]
    fn la_elipse_de_tabla_cae_justo_en_sus_casillas() {
        let mut t = [Punto2::ORIGEN; OCTAVO as usize + 1];
        cargar_octavo(&mut t).unwrap();
        let tablas: [&[Punto2]; 1] = [&t];
        let (rx, ry) = (Q64::de_entero(5), Q64::de_entero(3));
        // De 40° a 320° hacia atrás (−280°), en 12 345 ticks.
        let tr = Tramo::elipse_tabla(Punto2::ORIGEN, rx, ry, 0, 640, -4480, 0, 12_345);
        let f = Forma { tramos: core::slice::from_ref(&tr), largo: 12_345, cerrada: false };
        let en = |k: i64| { let (c, s) = en_vuelta(&t, k.rem_euclid(VUELTA)); Punto2::new(rx * Q64(c), ry * Q64(s)) };
        assert_eq!(f.punto(0, &tablas), en(640));
        assert_eq!(f.punto(12_345, &tablas), en(640 - 4480));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_perfil_lee_rectas_y_saltos() {
        let q = [(0, Q64::CERO), (100, -Q64::UNO), (100, Q64::CERO), (200, Q64::CERO)];
        let p = Perfil { quiebres: &q };
        assert_eq!(p.z(50), -Q64::MEDIO);
        assert_eq!(p.z(99), (-Q64::UNO).mul_div(Q64(99), Q64(100)));
        assert_eq!(p.z(100), Q64::CERO, "en el salto vale el segundo");
        assert_eq!(p.z(500), Q64::CERO, "después del último, el último");
    }

    #[test]
    fn la_forma_de_un_cuadrado_cierra() {
        let (a, b, c, d) = (Punto2::de_enteros(0, 0), Punto2::de_enteros(10, 0), Punto2::de_enteros(10, 10), Punto2::de_enteros(0, 10));
        let tramos = [
            Tramo::Recta { a, b, t0: 0, n: 10_000 },
            Tramo::Recta { a: b, b: c, t0: 10_000, n: 10_000 },
            Tramo::Recta { a: c, b: d, t0: 20_000, n: 10_000 },
            Tramo::Recta { a: d, b: a, t0: 30_000, n: 10_000 },
        ];
        let f = Forma { tramos: &tramos, largo: 40_000, cerrada: true };
        let q = [(0, Q64::CERO), (40_000, -Q64::UNO)];
        let m = Maquinado { forma: f, perfil: Perfil { quiebres: &q }, total: 80_000 };
        assert_eq!(m.punto(15_000, &[]), Punto3::new(Q64::de_entero(10), Q64::de_entero(5), -Q64::de_fraccion(3, 8)));
        assert_eq!(m.punto(40_000, &[]).x, Q64::CERO, "la vuelta cierra en su origen");
        assert_eq!(m.punto(55_000, &[]), Punto3::new(Q64::de_entero(10), Q64::de_entero(5), -Q64::UNO), "segunda vuelta, misma forma");
    }
}

#[cfg(test)]
mod medir {
    extern crate std;
    use super::*;
    use crate::Tensor;
    use std::time::Instant;

    /// Lectura de la Z del rectángulo (último nivel, con rampa y puentes): el tensor de antes
    /// (con estado: avanza tick a tick o salta) contra el perfil sobre el contador (sin estado).
    /// `cargo test --release -p tensor medir -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn medir_lectura() {
        let largo = 321_680i64;
        let (za, zb) = (Q64::de_entero(-12), Q64::de_fraccion(-25, 2));
        // El tensor de antes: cadena + suma + tope con puentes.
        let mut t = Tensor::VACIO;
        t.cadena(largo as u64, 0).unwrap();
        t.suma(za, zb - za, 9542).unwrap();
        t.puentes(zb, za, 2, largo as u64, 6000, Q64::de_entero(-10), Q64::MEDIO).unwrap();
        let c0 = t.correr(&[]).unwrap();
        // El perfil equivalente sobre el contador.
        let lista = [(Q64::CERO, Q64::de_entero(-4)), (Q64::de_entero(-4), Q64::de_entero(-8)), (Q64::de_entero(-8), za), (za, zb)];
        let mut q = [(0i64, Q64::CERO); 512];
        let p = DatosPuentes { n: 2, medio: 6000, arriba: Q64::de_entero(-10), bajada: Q64::MEDIO };
        let (nq, total) = perfil_contorno(&lista, Q64::de_fraccion(524, 10_000), largo, Some(p), &mut q).unwrap();
        let perfil = Perfil { quiebres: &q[..nq] };

        let mut acum = 0i128;
        // 1. Tick a tick (como el control, de corrido).
        let ini = Instant::now();
        let mut c = c0;
        for _ in 0..largo {
            acum ^= c.tick().z.0;
        }
        let antes_seguido = ini.elapsed().as_nanos() as f64 / largo as f64;
        let ini = Instant::now();
        for t in 0..total {
            acum ^= perfil.z(t).0;
        }
        let ahora_seguido = ini.elapsed().as_nanos() as f64 / total as f64;
        // 2. Saltando a cualquier punto (como el CAM, que solo lee las puntas).
        let saltos: std::vec::Vec<u64> = (0..200_000u64).map(|i| (i * 7_919) % largo as u64).collect();
        let ini = Instant::now();
        for &k in &saltos {
            let mut c = c0;
            c.saltar(k);
            acum ^= c.punto().z.0;
        }
        let antes_salto = ini.elapsed().as_nanos() as f64 / saltos.len() as f64;
        let ini = Instant::now();
        for &k in &saltos {
            acum ^= perfil.z(k as i64 + 3 * largo).0;
        }
        let ahora_salto = ini.elapsed().as_nanos() as f64 / saltos.len() as f64;
        std::println!("Lectura de la Z (rampa + puentes), ns por punto:");
        std::println!("  de corrido: tensor con estado {antes_seguido:.1}  ·  perfil sin estado {ahora_seguido:.1}");
        std::println!("  saltando:   tensor con estado {antes_salto:.1}  ·  perfil sin estado {ahora_salto:.1}");
        std::println!("  (el perfil: {nq} quiebres para el maquinado entero de {total} ticks)  [{acum}]");
    }
}
