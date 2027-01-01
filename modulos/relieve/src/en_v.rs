//! El tallado en V: la fresa en V sigue la **línea del medio** de la figura (las letras, los
//! filetes, una flor) y baja más donde la figura es más ancha. En cada punto la profundidad es
//! la distancia al borde dividida por la tangente de medio ángulo de la fresa: el filo toca el
//! borde justo, sin pasarse. Así una sola pasada deja las paredes en V de toda la figura.
//!
//! Con un tope de profundidad, lo que es más ancho que la fresa a ese tope queda con fondo
//! plano: ahí la fresa da vueltas a esa profundidad, desde la pared hacia adentro
//! ([`LineaMedia::recorrer_nivel`]).
//!
//! Cómo se busca la línea del medio, en la rejilla:
//! 1. Las celdas de adentro de la figura (par-impar: una letra con su hueco, como la «O»).
//! 2. La distancia exacta de cada celda a la de afuera más cercana, **y cuál es esa celda**
//!    (dos pasadas de parábolas en enteros, como la tabla del relieve).
//! 3. Una celda es del medio si con la vecina (a la derecha o arriba) tienen la celda de afuera
//!    más cercana lejos una de la otra (más de [`PODA`] celdas y más que su distancia al borde:
//!    así el serrucho de un borde inclinado o curvo no cuenta, y las esquinas de más de 120°
//!    no echan rama) y es la de las dos que queda más cerca de la bisectriz.
//! 4. Se adelgaza a una celda de ancho y se recorre: de las puntas a los cruces y, al final,
//!    las vueltas cerradas (la «O»). Los puntos en recta no se escriben.
//!
//! La profundidad de cada punto la da quien llama ([`Profundidad`]), con la distancia exacta al
//! dibujo: la rejilla solo dice por dónde pasar.
//!
//! Memoria: toda la da quien llama ([`bytes_memoria`]); nada de alloc.

use crate::pasadas::Mov;
use crate::{filas_adentro, parabolas, ErrorRelieve, Rejilla, MAX_LADO};
use motor::q64::{Punto2, Q64};

/// La distancia² (en celdas²) que tienen que estar separadas las celdas de afuera más cercanas
/// de dos vecinas para que la línea del medio pase entre ellas (≈ 2,8 celdas).
pub const PODA: i64 = 8;
/// Puntos que se miran juntos para no escribir los que quedan en recta.
const VENTANA: usize = 128;
/// Un camino de menos celdas no se corta (lo deja el adelgazado en los cruces; la fresa de al
/// lado ya pasó por ahí).
const CAMINO_MIN: usize = 3;

/// «Lejos»: la distancia² de una celda de adentro antes de medir.
const LEJOS: i64 = 1 << 40;

// Las marcas de cada celda.
const MEDIO: u8 = 1;
const VISTA: u8 = 2;
const BORRAR: u8 = 4;
/// La isolínea ya pasó por la arista de la celda hacia (i + 1, j).
const CRUCE_H: u8 = 8;
/// … y hacia (i, j + 1).
const CRUCE_V: u8 = 16;
/// La celda quedó en un camino que se escribió (la fresa pasó por ella).
const CORTADO: u8 = 32;
/// Una cumbre de la distancia con algo cortado a estas celdas o menos ya quedó tallada.
const CERCA_CUMBRE: isize = 2;

/// La memoria de una rejilla de `nx` × `ny`: la distancia (i64), la celda de afuera más cercana
/// (u32), las marcas (u8) y el trabajo de una fila o columna (i64).
pub const fn bytes_memoria(nx: usize, ny: usize) -> usize {
    let n = if nx > ny { nx } else { ny };
    nx * ny * (8 + 4 + 1) + largo_trabajo(n) * 8
}

/// El trabajo de una pasada de `n` celdas: el de la tabla y la columna de las celdas de afuera.
pub const fn largo_trabajo(n: usize) -> usize {
    crate::largo_trabajo(n) + n
}

/// Cómo baja la fresa: profundidad = distancia al borde × `pendiente` (1 / tan(½ ángulo)),
/// como mucho `tope`; la distancia exacta al dibujo la da `distancia(p, cota)` (mm), con una
/// cota que seguro no es menos que ella (sirve para no mirar lo que queda lejos).
pub struct Profundidad<D: Fn(Punto2, Q64) -> Q64> {
    pub pendiente: Q64,
    pub tope: Q64,
    pub distancia: D,
}

impl<D: Fn(Punto2, Q64) -> Q64> Profundidad<D> {
    /// La altura (≤ 0) con la distancia `d`.
    fn alto(&self, d: Q64) -> Q64 {
        -d.max(Q64::CERO).mul(self.pendiente).min(self.tope)
    }
}

/// Las celdas de la figura y su línea del medio.
pub struct LineaMedia<'a> {
    pub rejilla: Rejilla,
    dist: &'a mut [i64],
    rasgo: &'a mut [u32],
    marca: &'a mut [u8],
    trabajo: &'a mut [i64],
    medida: bool,
}

/// Los ocho vecinos, en vuelta (los pares son los de lado).
const VECINOS: [(isize, isize); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

impl<'a> LineaMedia<'a> {
    /// La figura vacía sobre `rejilla`, con la memoria de quien llama.
    pub fn nueva(rejilla: Rejilla, dist: &'a mut [i64], rasgo: &'a mut [u32], marca: &'a mut [u8], trabajo: &'a mut [i64]) -> Result<LineaMedia<'a>, ErrorRelieve> {
        let n = rejilla.celdas();
        if rejilla.nx == 0 || rejilla.ny == 0 || rejilla.nx > MAX_LADO || rejilla.ny > MAX_LADO || rejilla.paso <= Q64::CERO {
            return Err(ErrorRelieve::Rejilla);
        }
        if dist.len() < n || rasgo.len() < n || marca.len() < n || trabajo.len() < largo_trabajo(rejilla.nx.max(rejilla.ny)) {
            return Err(ErrorRelieve::Memoria);
        }
        let (dist, marca) = (&mut dist[..n], &mut marca[..n]);
        dist.fill(0);
        marca.fill(0);
        Ok(LineaMedia { rejilla, dist, rasgo: &mut rasgo[..n], marca, trabajo, medida: false })
    }

    /// Suma el contorno cerrado `poligono` a la figura por par-impar: lo que ya estaba adentro
    /// queda afuera (el hueco de una letra). Devuelve cuántas celdas cambiaron.
    pub fn sumar(&mut self, poligono: &[Punto2]) -> Result<usize, ErrorRelieve> {
        let r = self.rejilla;
        let dist = &mut *self.dist;
        self.medida = false;
        filas_adentro(&r, poligono, |j, i0, i1| {
            for d in &mut dist[j * r.nx + i0..j * r.nx + i1] {
                *d = if *d == 0 { LEJOS } else { 0 };
            }
        })
    }

    /// ¿La celda (i, j) está dentro de la figura?
    pub fn adentro(&self, i: usize, j: usize) -> bool {
        self.dist[j * self.rejilla.nx + i] > 0
    }

    /// ¿La celda (i, j) es de la línea del medio? (después de [`medir`](Self::medir))
    pub fn es_medio(&self, i: usize, j: usize) -> bool {
        self.marca[j * self.rejilla.nx + i] & MEDIO != 0
    }

    /// La distancia de la celda (i, j) al borde según la rejilla (mm; 0 afuera): la de su
    /// centro al de afuera más cercano, menos media celda.
    pub fn distancia(&self, i: usize, j: usize) -> Q64 {
        self.distancia_k(j * self.rejilla.nx + i)
    }

    fn distancia_k(&self, k: usize) -> Q64 {
        let d2 = self.dist[k];
        if d2 == 0 {
            return Q64::CERO;
        }
        (Q64::de_entero(d2).raiz() - Q64::MEDIO).max(Q64::CERO).mul(self.rejilla.paso)
    }

    /// La mayor distancia al borde de la figura (mm).
    pub fn mayor_distancia(&self) -> Q64 {
        self.dist.iter().copied().max().map_or(Q64::CERO, |d2| if d2 == 0 { Q64::CERO } else { (Q64::de_entero(d2).raiz() - Q64::MEDIO).max(Q64::CERO).mul(self.rejilla.paso) })
    }

    /// Mide las distancias y busca la línea del medio. Devuelve cuántas celdas tiene.
    pub fn medir(&mut self) -> usize {
        self.distancias();
        self.marca.fill(0);
        self.esqueleto();
        self.adelgazar();
        self.medida = true;
        self.marca.iter().filter(|&&m| m & MEDIO != 0).count()
    }

    /// La distancia² de cada celda a la de afuera más cercana y cuál es (por filas y después
    /// por columnas). Lo de fuera de la rejilla cuenta como afuera.
    fn distancias(&mut self) {
        let r = self.rejilla;
        let n = r.nx.max(r.ny);
        let (f, resto) = self.trabajo.split_at_mut(n);
        let (d, resto) = resto.split_at_mut(n);
        let (v, resto) = resto.split_at_mut(n);
        let (zn, resto) = resto.split_at_mut(n + 1);
        let (zd, resto) = resto.split_at_mut(n + 1);
        let (arg, resto) = resto.split_at_mut(n);
        let col = &mut resto[..n];
        for j in 0..r.ny {
            let fila = &mut self.dist[j * r.nx..(j + 1) * r.nx];
            f[..r.nx].copy_from_slice(fila);
            parabolas(&f[..r.nx], &mut d[..r.nx], v, zn, zd, arg);
            fila.copy_from_slice(&d[..r.nx]);
            for i in 0..r.nx {
                self.rasgo[j * r.nx + i] = arg[i] as u32;
            }
        }
        for i in 0..r.nx {
            for j in 0..r.ny {
                f[j] = self.dist[j * r.nx + i];
                col[j] = self.rasgo[j * r.nx + i] as i64;
            }
            parabolas(&f[..r.ny], &mut d[..r.ny], v, zn, zd, arg);
            for j in 0..r.ny {
                let k = j * r.nx + i;
                self.dist[k] = d[j];
                let jj = arg[j];
                self.rasgo[k] = rasgo(col[jj as usize] as isize, jj as isize);
            }
        }
        for j in 0..r.ny {
            for i in 0..r.nx {
                let b = (i + 1).min(r.nx - i).min(j + 1).min(r.ny - j);
                let k = j * r.nx + i;
                if self.dist[k] > (b * b) as i64 {
                    self.dist[k] = (b * b) as i64;
                    let (ii, jj) = (i as isize, j as isize);
                    self.rasgo[k] = if b == i + 1 {
                        rasgo(-1, jj)
                    } else if b == r.nx - i {
                        rasgo(r.nx as isize, jj)
                    } else if b == j + 1 {
                        rasgo(ii, -1)
                    } else {
                        rasgo(ii, r.ny as isize)
                    };
                }
            }
        }
    }

    /// Marca la línea del medio: entre dos vecinas de adentro cuyas celdas de afuera más
    /// cercanas quedan lejos, la que está más cerca de la bisectriz (o las dos si empatan).
    fn esqueleto(&mut self) {
        let r = self.rejilla;
        for j in 0..r.ny {
            for i in 0..r.nx {
                let k = j * r.nx + i;
                if self.dist[k] == 0 {
                    continue;
                }
                for (q, qi, qj) in [(k + 1, i + 1, j), (k + r.nx, i, j + 1)] {
                    if qi >= r.nx || qj >= r.ny || self.dist[q] == 0 {
                        continue;
                    }
                    let (fp, fq) = (de_rasgo(self.rasgo[k]), de_rasgo(self.rasgo[q]));
                    let (dx, dy) = ((fp.0 - fq.0) as i64, (fp.1 - fq.1) as i64);
                    // Separadas más que la poda y que la distancia al borde (el serrucho de una
                    // curva da celdas de afuera casi a la misma distancia y lejos entre sí; una
                    // esquina de menos de 120° o dos lados enfrentados, no).
                    if dx * dx + dy * dy <= PODA.max(self.dist[k].min(self.dist[q])) {
                        continue;
                    }
                    // (fp − fq) · (fp + fq − p − q): ≥ 0 la p, ≤ 0 la q.
                    let sx = (fp.0 + fq.0) as i64 - (i + qi) as i64;
                    let sy = (fp.1 + fq.1) as i64 - (j + qj) as i64;
                    let c = dx * sx + dy * sy;
                    if c >= 0 {
                        self.marca[k] |= MEDIO;
                    }
                    if c <= 0 {
                        self.marca[q] |= MEDIO;
                    }
                }
            }
        }
    }

    fn medio_en(&self, i: isize, j: isize) -> bool {
        let r = self.rejilla;
        i >= 0 && j >= 0 && (i as usize) < r.nx && (j as usize) < r.ny && self.marca[j as usize * r.nx + i as usize] & MEDIO != 0
    }

    /// Adelgaza la línea del medio a una celda de ancho sin cortarla ni acortar sus puntas
    /// (dos medias vueltas por pasada hasta que nada cambia).
    fn adelgazar(&mut self) {
        let r = self.rejilla;
        loop {
            let mut cambio = false;
            for paso in 0..2 {
                for j in 0..r.ny {
                    for i in 0..r.nx {
                        let k = j * r.nx + i;
                        if self.marca[k] & MEDIO == 0 {
                            continue;
                        }
                        let (ii, jj) = (i as isize, j as isize);
                        // p2…p9: arriba, arriba-derecha, derecha, … en vuelta.
                        let p = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)].map(|(di, dj)| self.medio_en(ii + di, jj + dj));
                        let b = p.iter().filter(|&&x| x).count();
                        let a = (0..8).filter(|&m| !p[m] && p[(m + 1) % 8]).count();
                        let (p2, p4, p6, p8) = (p[0], p[2], p[4], p[6]);
                        let borra = (2..=6).contains(&b)
                            && a == 1
                            && if paso == 0 { !(p2 && p4 && p6) && !(p4 && p6 && p8) } else { !(p2 && p4 && p8) && !(p2 && p6 && p8) };
                        if borra {
                            self.marca[k] |= BORRAR;
                        }
                    }
                }
                for m in self.marca.iter_mut() {
                    if *m & BORRAR != 0 {
                        *m &= !(BORRAR | MEDIO);
                        cambio = true;
                    }
                }
            }
            if !cambio {
                break;
            }
        }
    }

    fn sin_ver(&self, i: isize, j: isize) -> bool {
        let r = self.rejilla;
        self.medio_en(i, j) && self.marca[j as usize * r.nx + i as usize] & VISTA == 0
    }

    /// Cuántas vecinas del medio sin recorrer tiene (i, j).
    fn libres(&self, i: isize, j: isize) -> usize {
        VECINOS.iter().filter(|&&(di, dj)| self.sin_ver(i + di, j + dj)).count()
    }

    /// Recorre la línea del medio: de las puntas a los cruces y después las vueltas cerradas.
    /// Cada camino empieza en el retiro, baja y corta; al terminar, sube. Devuelve cuántos
    /// caminos hubo.
    pub fn recorrer_medio<D: Fn(Punto2, Q64) -> Q64>(&mut self, prof: &Profundidad<D>, mut mov: impl FnMut(Mov)) -> Result<u32, ErrorRelieve> {
        if !self.medida {
            return Err(ErrorRelieve::Forma);
        }
        let r = self.rejilla;
        for m in self.marca.iter_mut() {
            *m &= !(VISTA | CORTADO);
        }
        let mut caminos = 0;
        loop {
            let mut hubo = false;
            // Las puntas (o las celdas sueltas).
            for k in 0..r.celdas() {
                let (i, j) = ((k % r.nx) as isize, (k / r.nx) as isize);
                if self.sin_ver(i, j) && self.libres(i, j) <= 1 {
                    caminos += u32::from(self.camino(i, j, prof, &mut mov));
                    hubo = true;
                }
            }
            if hubo {
                continue;
            }
            // Solo quedan vueltas cerradas: una cualquiera, y se vuelve a buscar puntas.
            let Some(k) = (0..r.celdas()).find(|&k| self.marca[k] & (MEDIO | VISTA) == MEDIO) else { break };
            caminos += u32::from(self.camino((k % r.nx) as isize, (k / r.nx) as isize, prof, &mut mov));
        }
        Ok(caminos)
    }

    /// Un camino desde (i, j): si toca una celda ya recorrida (un cruce), empieza en ella para
    /// no dejar el hueco. Sigue la vecina de lado que menos gira (si no hay, la diagonal).
    /// `false` si era muy corto.
    fn camino<D: Fn(Punto2, Q64) -> Q64>(&mut self, i: isize, j: isize, prof: &Profundidad<D>, mov: &mut impl FnMut(Mov)) -> bool {
        let r = self.rejilla;
        let centro = |i: isize, j: isize| r.centro(i as usize, j as usize);
        let mut e = Emisor::nuevo(r.paso, prof.pendiente);
        let dist = &*self.dist;
        let exacta = |p: Punto2| prof.alto((prof.distancia)(p, cota(&r, dist, p)));
        let antes = VECINOS.iter().map(|&(di, dj)| (i + di, j + dj)).find(|&(a, b)| self.medio_en(a, b) && !self.sin_ver(a, b));
        if let Some((a, b)) = antes {
            e.punto(centro(a, b), exacta(centro(a, b)), &exacta, mov);
        }
        let (mut ci, mut cj) = (i, j);
        let mut dir: Option<usize> = None;
        let mut vuelta = None;
        loop {
            self.marca[cj as usize * r.nx + ci as usize] |= VISTA | CORTADO;
            e.punto(centro(ci, cj), exacta(centro(ci, cj)), &exacta, mov);
            // Primero las de lado (en una escalera, la diagonal saltearía la celda del rincón y
            // quedaría suelta); entre ellas, la que menos gira.
            let giro = |m: usize| dir.map_or(m % 2, |d| {
                let g = (m + 8 - d) % 8;
                16 * (m % 2) + g.min(8 - g)
            });
            let sig = (0..8).filter(|&m| self.sin_ver(ci + VECINOS[m].0, cj + VECINOS[m].1)).min_by_key(|&m| giro(m));
            match sig {
                Some(m) => {
                    if vuelta.is_none() {
                        vuelta = Some((ci, cj));
                    }
                    dir = Some(m);
                    ci += VECINOS[m].0;
                    cj += VECINOS[m].1;
                }
                None => {
                    // Una vuelta cerrada termina donde empezó.
                    if let Some((a, b)) = vuelta.filter(|_| antes.is_none() && e.n > 2) {
                        let (di, dj) = (a - ci, b - cj);
                        if di.abs() <= 1 && dj.abs() <= 1 && (a, b) == (i, j) {
                            e.punto(centro(a, b), exacta(centro(a, b)), &exacta, mov);
                        }
                    }
                    break;
                }
            }
        }
        // Un camino corto no se escribe: sus celdas (a lo sumo dos, la primera y la última) no quedan
        // cortadas.
        let hecho = e.terminar(mov);
        if !hecho {
            for (a, b) in [(i, j), (ci, cj)] {
                self.marca[b as usize * r.nx + a as usize] &= !CORTADO;
            }
        }
        hecho
    }

    /// Las cumbres de la distancia que la línea del medio no tocó: el centro de una figura redonda
    /// (la regla del medio puede no marcarlo, o dejarlo en un camino de menos de tres celdas que no
    /// se escribe). Sin esto, en el fondo plano quedaba un pico en el medio, más alto que la loma
    /// entre vueltas, y una figura chica en V pura podía quedar sin tallar. Una cumbre es una celda
    /// de adentro sin ninguna más lejos del borde ni nada cortado a [`CERCA_CUMBRE`] celdas: la fresa
    /// baja ahí a su profundidad y sube, y la celda queda cortada (en un empate, la primera en el
    /// orden de las filas; las otras ya la tienen cerca). Se llama después de [`LineaMedia::recorrer_medio`]. Devuelve cuántas.
    pub fn recorrer_cumbres<D: Fn(Punto2, Q64) -> Q64>(&mut self, prof: &Profundidad<D>, mut mov: impl FnMut(Mov)) -> Result<u32, ErrorRelieve> {
        if !self.medida {
            return Err(ErrorRelieve::Forma);
        }
        let r = self.rejilla;
        let (nx, ny) = (r.nx as isize, r.ny as isize);
        let mut cumbres = 0;
        for k in 0..r.celdas() {
            let d = self.dist[k];
            if d <= 0 {
                continue;
            }
            let (i, j) = ((k % r.nx) as isize, (k / r.nx) as isize);
            let mut es = true;
            'mira: for dj in -CERCA_CUMBRE..=CERCA_CUMBRE {
                for di in -CERCA_CUMBRE..=CERCA_CUMBRE {
                    let (a, b) = (i + di, j + dj);
                    if a < 0 || b < 0 || a >= nx || b >= ny {
                        continue;
                    }
                    let m = b as usize * r.nx + a as usize;
                    if self.marca[m] & CORTADO != 0 || self.dist[m] > d {
                        es = false;
                        break 'mira;
                    }
                }
            }
            if es {
                let p = r.centro(i as usize, j as usize);
                let z = prof.alto((prof.distancia)(p, cota(&r, self.dist, p)));
                mov(Mov::Ir(p));
                mov(Mov::Bajar(z));
                mov(Mov::Retirar);
                self.marca[k] |= CORTADO;
                cumbres += 1;
            }
        }
        Ok(cumbres)
    }


    /// Da vueltas a la distancia `nivel` (mm) del borde, a la altura de `prof` (con el tope
    /// es el fondo plano). Devuelve cuántas vueltas hubo. Las celdas del borde de la rejilla
    /// cuentan como afuera.
    pub fn recorrer_nivel<D: Fn(Punto2, Q64) -> Q64>(&mut self, nivel: Q64, prof: &Profundidad<D>, mut mov: impl FnMut(Mov)) -> Result<u32, ErrorRelieve> {
        if !self.medida {
            return Err(ErrorRelieve::Forma);
        }
        let r = self.rejilla;
        if r.nx < 3 || r.ny < 3 {
            return Ok(0);
        }
        for m in self.marca.iter_mut() {
            *m &= !(CRUCE_H | CRUCE_V);
        }
        let mut vueltas = 0;
        for j in 1..r.ny - 1 {
            for i in 1..r.nx - 1 {
                for horizontal in [true, false] {
                    let (qi, qj) = if horizontal { (i + 1, j) } else { (i, j + 1) };
                    let bit = if horizontal { CRUCE_H } else { CRUCE_V };
                    if self.marca[j * r.nx + i] & bit != 0 {
                        continue;
                    }
                    if self.arriba(i, j, nivel) != self.arriba(qi, qj, nivel) {
                        vueltas += u32::from(self.vuelta(i, j, horizontal, nivel, prof, &mut mov));
                    }
                }
            }
        }
        Ok(vueltas)
    }

    /// La distancia de la celda menos el nivel (las del borde de la rejilla, afuera).
    fn fi(&self, i: usize, j: usize, nivel: Q64) -> Q64 {
        let r = self.rejilla;
        if i == 0 || j == 0 || i + 1 >= r.nx || j + 1 >= r.ny || self.dist[j * r.nx + i] == 0 {
            return -Q64::UNO - nivel;
        }
        self.distancia(i, j) - nivel
    }

    fn arriba(&self, i: usize, j: usize, nivel: Q64) -> bool {
        self.fi(i, j, nivel) >= Q64::CERO
    }

    /// Dónde cruza el nivel la arista de (i, j) hacia la derecha o hacia arriba.
    fn cruce(&self, i: usize, j: usize, horizontal: bool, nivel: Q64) -> Punto2 {
        let (qi, qj) = if horizontal { (i + 1, j) } else { (i, j + 1) };
        let (a, b) = (self.fi(i, j, nivel), self.fi(qi, qj, nivel));
        let (pa, pb) = (self.rejilla.centro(i, j), self.rejilla.centro(qi, qj));
        let t = a / (a - b);
        Punto2::new(pa.x + (pb.x - pa.x).mul(t), pa.y + (pb.y - pa.y).mul(t))
    }

    /// Una vuelta de la isolínea desde la arista (i, j, horizontal), cuadrado por cuadrado.
    fn vuelta<D: Fn(Punto2, Q64) -> Q64>(&mut self, i: usize, j: usize, horizontal: bool, nivel: Q64, prof: &Profundidad<D>, mov: &mut impl FnMut(Mov)) -> bool {
        let r = self.rejilla;
        let mut e = Emisor::nuevo(r.paso, prof.pendiente);
        let dist = &*self.dist;
        let exacta = |p: Punto2| prof.alto((prof.distancia)(p, cota(&r, dist, p)));
        // El cuadrado (esquina de abajo a la izquierda) por el que se entra.
        let (mut si, mut sj) = if horizontal { (i, j) } else { (i - 1, j) };
        let (mut ai, mut aj, mut ah) = (i, j, horizontal);
        let inicio = (i, j, horizontal);
        let mut primero = None;
        let mut pasos = 0usize;
        loop {
            let bit = if ah { CRUCE_H } else { CRUCE_V };
            self.marca[aj * r.nx + ai] |= bit;
            let p = self.cruce(ai, aj, ah, nivel);
            if primero.is_none() {
                primero = Some(p);
            }
            e.punto(p, exacta(p), &exacta, mov);
            // Las cuatro aristas del cuadrado: abajo, derecha, arriba, izquierda.
            let aristas = [(si, sj, true), (si + 1, sj, false), (si, sj + 1, true), (si, sj, false)];
            let entra = aristas.iter().position(|&x| x == (ai, aj, ah)).unwrap_or(0);
            let corta = |x: &(usize, usize, bool)| {
                let (qi, qj) = if x.2 { (x.0 + 1, x.1) } else { (x.0, x.1 + 1) };
                self.arriba(x.0, x.1, nivel) != self.arriba(qi, qj, nivel)
            };
            let cortan = aristas.iter().filter(|x| corta(x)).count();
            let sale = if cortan == 4 {
                // Silla: con el centro arriba se unen las esquinas de arriba (se corta cada
                // esquina de abajo); si no, al revés. Esquinas: a(abajo,izq) b(abajo,der) c d.
                let centro = self.fi(si, sj, nivel) + self.fi(si + 1, sj, nivel) + self.fi(si + 1, sj + 1, nivel) + self.fi(si, sj + 1, nivel);
                let separa_arriba = centro < Q64::CERO;
                // Cada esquina con sus dos aristas.
                let esquinas = [((si, sj), [0, 3]), ((si + 1, sj), [0, 1]), ((si + 1, sj + 1), [1, 2]), ((si, sj + 1), [2, 3])];
                esquinas
                    .iter()
                    .find(|(c, ar)| ar.contains(&entra) && self.arriba(c.0, c.1, nivel) == separa_arriba)
                    .map(|(_, ar)| if ar[0] == entra { ar[1] } else { ar[0] })
                    .unwrap_or((entra + 2) % 4)
            } else {
                (0..4).find(|&m| m != entra && corta(&aristas[m])).unwrap_or(entra)
            };
            (ai, aj, ah) = aristas[sale];
            if (ai, aj, ah) == inicio {
                break;
            }
            let bit = if ah { CRUCE_H } else { CRUCE_V };
            pasos += 1;
            if self.marca[aj * r.nx + ai] & bit != 0 || pasos > 4 * r.celdas() {
                break;
            }
            // El cuadrado del otro lado de la arista de salida.
            (si, sj) = match sale {
                0 => (si, sj - 1),
                1 => (si + 1, sj),
                2 => (si, sj + 1),
                _ => (si - 1, sj),
            };
        }
        if let Some(p) = primero {
            e.punto(p, exacta(p), &exacta, mov);
        }
        e.terminar(mov)
    }
}

/// Una distancia al borde que seguro no es menos que la de `p`: la del centro de su celda a la
/// de afuera más cercana, más una celda y media.
fn cota(r: &Rejilla, dist: &[i64], p: Punto2) -> Q64 {
    let d2 = r.celda_de(p).map_or(0, |(i, j)| dist[j * r.nx + i]);
    (Q64::de_entero(d2).raiz() + Q64::de_fraccion(3, 2)).mul(r.paso)
}

/// La celda de afuera más cercana, guardada en 32 bits (puede estar una afuera de la rejilla).
fn rasgo(i: isize, j: isize) -> u32 {
    (i + 1) as u32 | (((j + 1) as u32) << 16)
}

fn de_rasgo(f: u32) -> (isize, isize) {
    ((f & 0xffff) as isize - 1, (f >> 16) as isize - 1)
}

/// Escribe un camino sin los puntos que quedan en recta (en el plano y en la altura, a menos de
/// ¾ de celda). Cada punto llega con su altura exacta.
struct Emisor {
    tol: Q64,
    tol_z: Q64,
    /// El último punto escrito.
    ancla: Option<(Punto2, Q64)>,
    ventana: [(Punto2, Q64); VENTANA],
    nv: usize,
    /// Los primeros puntos, hasta saber que el camino es largo.
    n: usize,
    previos: [(Punto2, Q64); CAMINO_MIN],
}

impl Emisor {
    fn nuevo(paso: Q64, pendiente: Q64) -> Emisor {
        let tol = paso.mul(Q64::de_fraccion(3, 4));
        Emisor { tol, tol_z: tol.mul(pendiente.max(Q64::UNO)), ancla: None, ventana: [(Punto2::ORIGEN, Q64::CERO); VENTANA], nv: 0, n: 0, previos: [(Punto2::ORIGEN, Q64::CERO); CAMINO_MIN] }
    }

    fn punto(&mut self, p: Punto2, z: Q64, exacta: &impl Fn(Punto2) -> Q64, mov: &mut impl FnMut(Mov)) {
        self.n += 1;
        if self.n < CAMINO_MIN {
            self.previos[self.n - 1] = (p, z);
            return;
        }
        if self.n == CAMINO_MIN {
            self.previos[CAMINO_MIN - 1] = (p, z);
            let (p0, z0) = self.previos[0];
            mov(Mov::Ir(p0));
            mov(Mov::Bajar(z0));
            self.ancla = Some((p0, z0));
            for m in 1..CAMINO_MIN {
                let (q, zq) = self.previos[m];
                self.seguir(q, zq, exacta, mov);
            }
            return;
        }
        self.seguir(p, z, exacta, mov);
    }

    /// Suma `p` a la ventana; si ya no quedan en recta, escribe el último de antes.
    fn seguir(&mut self, p: Punto2, z: Q64, exacta: &impl Fn(Punto2) -> Q64, mov: &mut impl FnMut(Mov)) {
        let Some((a, za)) = self.ancla else { return };
        let recta = self.nv < VENTANA && self.ventana[..self.nv].iter().all(|&(b, zb)| en_recta(a, za, p, z, b, zb, self.tol, self.tol_z, exacta));
        if !recta && self.nv > 0 {
            let (l, zl) = self.ventana[self.nv - 1];
            mov(Mov::Cortar(l, zl));
            self.ancla = Some((l, zl));
            self.nv = 0;
        }
        self.ventana[self.nv] = (p, z);
        self.nv += 1;
    }

    /// Escribe lo que queda y sube. `false` si el camino era muy corto (no se escribió nada).
    fn terminar(&mut self, mov: &mut impl FnMut(Mov)) -> bool {
        if self.n < CAMINO_MIN {
            return false;
        }
        if self.nv > 0 {
            let (l, zl) = self.ventana[self.nv - 1];
            mov(Mov::Cortar(l, zl));
        }
        mov(Mov::Retirar);
        true
    }
}

/// ¿`b` queda a menos de `tol` de la recta a → p, y la recta pasa por donde está b sin pasarse
/// del borde? Se mira el punto de la recta que está frente a b: su altura tiene que quedar arriba
/// de la exacta de ese punto (`exacta`, la distancia al dibujo) y como mucho `tol_z` arriba de b
/// (más, quedaría sin tallar). Sin divisiones en lo que se descarta.
#[allow(clippy::too_many_arguments)]
fn en_recta(a: Punto2, za: Q64, p: Punto2, zp: Q64, b: Punto2, zb: Q64, tol: Q64, tol_z: Q64, exacta: &impl Fn(Punto2) -> Q64) -> bool {
    let (ux, uy) = (p.x - a.x, p.y - a.y);
    let (vx, vy) = (b.x - a.x, b.y - a.y);
    let l2 = ux.mul(ux) + uy.mul(uy);
    if l2 <= Q64::CERO {
        return vx.mul(vx) + vy.mul(vy) <= tol.mul(tol) && za >= exacta(a) && za - zb <= tol_z;
    }
    let t = vx.mul(ux) + vy.mul(uy);
    if t < Q64::CERO || t > l2 {
        return false;
    }
    let cruz = ux.mul(vy) - uy.mul(vx);
    // |cruz| / |u| ≤ tol  ⇔  cruz² ≤ tol² · l2
    if cruz.mul(cruz) > tol.mul(tol).mul(l2) {
        return false;
    }
    // La altura de la recta frente a b: za + (zp − za) · t / l2; lo que queda arriba de b, por el
    // largo²: sobra.
    let sobra = (za - zb).mul(l2) + (zp - za).mul(t);
    if sobra > tol_z.mul(l2) {
        return false;
    }
    let f = t / l2;
    let c = Punto2::new(a.x + ux.mul(f), a.y + uy.mul(f));
    za + (zp - za).mul(f) >= exacta(c)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18446744073709551616.0
    }

    fn q(x: f64) -> Q64 {
        Q64((x * 18446744073709551616.0) as i128)
    }

    fn p(x: f64, y: f64) -> Punto2 {
        Punto2::new(q(x), q(y))
    }

    /// La distancia de `x` al polígono (el borde), en f64: la referencia.
    fn dist_pol(pol: &[Punto2], x: Punto2) -> f64 {
        let (px, py) = (num(x.x), num(x.y));
        let mut m = f64::MAX;
        for k in 0..pol.len() {
            let (a, b) = (pol[k], pol[(k + 1) % pol.len()]);
            let (ax, ay, bx, by) = (num(a.x), num(a.y), num(b.x), num(b.y));
            let (ux, uy) = (bx - ax, by - ay);
            let t = (((px - ax) * ux + (py - ay) * uy) / (ux * ux + uy * uy)).clamp(0.0, 1.0);
            m = m.min(((px - ax - t * ux).powi(2) + (py - ay - t * uy).powi(2)).sqrt());
        }
        m
    }

    fn con_linea<R>(r: Rejilla, f: impl FnOnce(&mut LineaMedia) -> R) -> R {
        let n = r.celdas();
        let (mut d, mut g, mut m, mut t) = (vec![0i64; n], vec![0u32; n], vec![0u8; n], vec![0i64; largo_trabajo(r.nx.max(r.ny))]);
        let mut l = LineaMedia::nueva(r, &mut d, &mut g, &mut m, &mut t).unwrap();
        f(&mut l)
    }

    /// Los movimientos en caminos: (puntos, alturas).
    fn caminos(m: &[Mov]) -> Vec<Vec<(Punto2, Q64)>> {
        let mut c: Vec<Vec<(Punto2, Q64)>> = Vec::new();
        let mut ir = Punto2::ORIGEN;
        for x in m {
            match *x {
                Mov::Ir(p) => ir = p,
                Mov::Bajar(z) => c.push(vec![(ir, z)]),
                Mov::Cortar(p, z) => c.last_mut().unwrap().push((p, z)),
                Mov::Retirar => {}
            }
        }
        c
    }

    #[test]
    fn rectangulo_una_linea_por_el_medio() {
        // Una tira de 40 × 6 mm, celdas de 0,1; fresa de 90° (pendiente 1): baja 3 en el medio.
        let r = Rejilla::cubrir(p(-1.0, -1.0), p(41.0, 7.0), Q64::de_fraccion(1, 10)).unwrap();
        let pol = [p(0.0, 0.0), p(40.0, 0.0), p(40.0, 6.0), p(0.0, 6.0)];
        con_linea(r, |l| {
            assert!(l.sumar(&pol).unwrap() > 0);
            assert!(l.medir() > 0);
            let prof = Profundidad { pendiente: Q64::UNO, tope: Q64::de_entero(100), distancia: |x: Punto2, _| q(dist_pol(&pol, x)) };
            let mut m = Vec::new();
            l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
            let c = caminos(&m);
            // Ninguna altura pasa la distancia exacta al borde (el filo no se pasa).
            for (x, z) in c.iter().flatten() {
                assert!(num(-*z) <= dist_pol(&pol, *x) + 1e-9);
            }
            // El camino más largo va por el medio, a 3 mm de hondo, de punta a punta.
            let largo = c.iter().max_by_key(|v| v.len()).unwrap();
            let tramo_medio: Vec<_> = largo.iter().filter(|(x, _)| (num(x.x) - 20.0).abs() < 15.0).collect();
            assert!(!tramo_medio.is_empty());
            for (x, z) in &tramo_medio {
                assert!((num(x.y) - 3.0).abs() < 0.1, "fuera del medio: {}", num(x.y));
                assert!((num(*z) + 3.0).abs() < 0.1, "hondo: {}", num(*z));
            }
            // Las ramas a las esquinas llegan cerca de ellas (a menos de 1 mm).
            let todos: Vec<Punto2> = c.iter().flatten().map(|(x, _)| *x).collect();
            for esquina in pol {
                let cerca = todos.iter().map(|x| ((num(x.x) - num(esquina.x)).powi(2) + (num(x.y) - num(esquina.y)).powi(2)).sqrt()).fold(f64::MAX, f64::min);
                assert!(cerca < 1.0, "la esquina queda lejos: {cerca}");
            }
            // Pocos caminos (el medio y sus cuatro ramas) y pocos puntos (los de la recta no).
            assert!(c.len() <= 6, "{} caminos", c.len());
            assert!(c.iter().map(|v| v.len()).sum::<usize>() < 60, "demasiados puntos");
        });
    }

    /// Un redondo chico con el centro justo en la esquina de cuatro celdas, simétrico exacto (un
    /// octavo del círculo, copiado espejado; celdas de 1/8): las cuatro están a la misma distancia
    /// del borde. La fresa baja una sola vez, junto al centro: la primera queda cortada y las otras
    /// la tienen cerca.
    #[test]
    fn un_redondo_en_la_esquina_tiene_una_cumbre() {
        // El octavo de 0° a 45° (sin las puntas), y sus espejos, en vuelta.
        let octavo: Vec<(Q64, Q64)> = (1..12).map(|k| { let a = k as f64 * std::f64::consts::FRAC_PI_4 / 12.0; (q(3.0 * a.cos()), q(3.0 * a.sin())) }).collect();
        let mut v: Vec<(Q64, Q64)> = vec![(q(3.0), Q64::CERO)];
        v.extend(octavo.iter().copied());
        v.push((q(3.0 * std::f64::consts::FRAC_1_SQRT_2), q(3.0 * std::f64::consts::FRAC_1_SQRT_2)));
        v.extend(octavo.iter().rev().map(|&(x, y)| (y, x)));
        let cuarto = v.clone();
        v.extend(cuarto.iter().map(|&(x, y)| (Q64::CERO - y, x)));
        v.extend(cuarto.iter().map(|&(x, y)| (Q64::CERO - x, Q64::CERO - y)));
        v.extend(cuarto.iter().map(|&(x, y)| (y, Q64::CERO - x)));
        let pol: Vec<Punto2> = v.iter().map(|&(x, y)| Punto2::new(q(20.0) + x, q(20.0) + y)).collect();
        let r = Rejilla::cubrir(p(15.0, 15.0), p(25.0, 25.0), Q64::de_fraccion(1, 8)).unwrap();
        con_linea(r, |l| {
            l.sumar(&pol).unwrap();
            l.medir();
            let dist = |x: Punto2, _: Q64| q(dist_pol(&pol, x));
            let prof = Profundidad { pendiente: Q64::UNO, tope: Q64::de_entero(100), distancia: dist };
            let mut m = Vec::new();
            l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
            assert_eq!(caminos(&m).len(), 0, "sin línea del medio");
            let mut bajadas = Vec::new();
            let n = l.recorrer_cumbres(&prof, |x| if let Mov::Ir(q) = x { bajadas.push(q) }).unwrap();
            assert_eq!(n, 1, "una sola bajada: {bajadas:?}");
            assert!((num(bajadas[0].x) - 20.0).abs() == 1.0 / 16.0 && (num(bajadas[0].y) - 20.0).abs() == 1.0 / 16.0, "junto al centro: {:?}", bajadas[0]);
        });
    }

    #[test]
    fn la_o_es_una_vuelta_cerrada() {
        // Un aro: de radio 10 a 16 (un hueco adentro); la línea del medio es el círculo de 13.
        let circulo = |r: f64, n: usize| -> Vec<Punto2> { (0..n).map(|k| { let a = k as f64 * std::f64::consts::TAU / n as f64; p(20.0 + r * a.cos(), 20.0 + r * a.sin()) }).collect() };
        let (afuera, hueco) = (circulo(16.0, 180), circulo(10.0, 180));
        let r = Rejilla::cubrir(p(2.0, 2.0), p(38.0, 38.0), Q64::de_fraccion(1, 10)).unwrap();
        con_linea(r, |l| {
            l.sumar(&afuera).unwrap();
            l.sumar(&hueco).unwrap();
            assert!(!l.adentro(200, 200), "el hueco queda afuera");
            assert!(l.adentro(200, 70));
            l.medir();
            let dist = |x: Punto2, _: Q64| q(dist_pol(&afuera, x).min(dist_pol(&hueco, x)));
            let prof = Profundidad { pendiente: Q64::UNO, tope: Q64::de_entero(100), distancia: dist };
            let mut m = Vec::new();
            let n = l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
            assert_eq!(n, 1, "una sola vuelta");
            let c = caminos(&m);
            let v = &c[0];
            assert!(v.len() > 20);
            for (x, z) in v {
                let rr = ((num(x.x) - 20.0).powi(2) + (num(x.y) - 20.0).powi(2)).sqrt();
                assert!((rr - 13.0).abs() < 0.15, "radio {rr}");
                assert!((num(*z) + 3.0).abs() < 0.15);
            }
            // Cierra: el último punto es el primero.
            assert_eq!(v.first().unwrap().0, v.last().unwrap().0);
        });
    }

    #[test]
    fn tope_y_vueltas_del_fondo() {
        // Un cuadrado de 20: con tope 2 y fresa de 90°, el fondo plano empieza a 2 mm del borde.
        let r = Rejilla::cubrir(p(-1.0, -1.0), p(21.0, 21.0), Q64::de_fraccion(1, 10)).unwrap();
        let pol = [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)];
        con_linea(r, |l| {
            l.sumar(&pol).unwrap();
            l.medir();
            assert!((num(l.mayor_distancia()) - 10.0).abs() < 0.1);
            let prof = Profundidad { pendiente: Q64::UNO, tope: Q64::de_entero(2), distancia: |x: Punto2, _| q(dist_pol(&pol, x)) };
            let mut m = Vec::new();
            let n = l.recorrer_nivel(Q64::de_entero(2), &prof, |x| m.push(x)).unwrap();
            assert_eq!(n, 1);
            let c = caminos(&m);
            for (x, z) in &c[0] {
                let d = dist_pol(&pol, *x);
                assert!((d - 2.0).abs() < 0.1, "a {d} del borde");
                assert!(num(-*z) <= d + 1e-9 && num(*z) >= -2.0);
            }
            // Un cuadrado: pocas rectas.
            assert!(c[0].len() <= 12, "{} puntos", c[0].len());
            assert_eq!(c[0].first().unwrap().0, c[0].last().unwrap().0);
            // Más adentro que el medio, nada.
            assert_eq!(l.recorrer_nivel(Q64::de_entero(11), &prof, |_| ()).unwrap(), 0);
            // El medio con el tope: nada pasa de 2.
            let mut m = Vec::new();
            l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
            assert!(caminos(&m).iter().flatten().all(|(_, z)| *z >= -Q64::de_entero(2)));
        });
    }

    /// Lo que talla la fresa en `x`: la más honda de las puntas sobre los caminos, menos lo que
    /// sube el cono hasta `x` (los tramos se miran cada 0,05 mm).
    fn tallado_en(c: &[Vec<(Punto2, Q64)>], x: (f64, f64), pendiente: f64) -> f64 {
        let mut hondo = 0.0f64;
        for v in c {
            for w in v.windows(2) {
                let (a, b) = ((num(w[0].0.x), num(w[0].0.y), -num(w[0].1)), (num(w[1].0.x), num(w[1].0.y), -num(w[1].1)));
                let largo = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                let n = (largo / 0.05).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let (sx, sy, sz) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t);
                    hondo = hondo.max(sz - ((x.0 - sx).powi(2) + (x.1 - sy).powi(2)).sqrt() * pendiente);
                }
            }
        }
        hondo
    }

    #[test]
    fn una_ele_queda_tallada_entera() {
        // Una «L» de trazo 6 (esquinas de 90°, una entrante); fresa de 60° (pendiente √3).
        let pol = [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 6.0), p(6.0, 6.0), p(6.0, 25.0), p(0.0, 25.0)];
        let pendiente = 3f64.sqrt();
        let r = Rejilla::cubrir(p(-1.0, -1.0), p(21.0, 26.0), Q64::de_fraccion(1, 10)).unwrap();
        con_linea(r, |l| {
            l.sumar(&pol).unwrap();
            l.medir();
            // La cota que da la rejilla nunca es menos que la distancia exacta.
            let prof = Profundidad {
                pendiente: q(pendiente),
                tope: Q64::de_entero(100),
                distancia: |x: Punto2, c: Q64| {
                    let d = dist_pol(&pol, x);
                    assert!(num(c) >= d - 1e-9, "la cota {} es menos que {d}", num(c));
                    q(d)
                },
            };
            let mut m = Vec::new();
            l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
            let c = caminos(&m);
            assert!(c.len() <= 8, "{} caminos", c.len());
            // En cada punto de adentro (cada 0,5 mm), lo tallado llega a la V de la figura: a
            // menos de 0,25 mm (lo que no llega es la punta de cada esquina) y no se pasa más de
            // 5 centésimas de hondo (3 de costado: los tramos rectos sobre la rejilla).
            let (mut peor, mut medidos) = (0.0f64, 0);
            for a in 0..40 {
                for b in 0..50 {
                    let x = (0.25 + a as f64 * 0.5, 0.25 + b as f64 * 0.5);
                    let d = dist_pol(&pol, p(x.0, x.1));
                    let dentro = x.0 < 6.0 || x.1 < 6.0;
                    if !dentro || x.0 > 20.0 || x.1 > 25.0 {
                        continue;
                    }
                    let falta = d * pendiente - tallado_en(&c, x, pendiente);
                    assert!(falta > -0.05, "se pasa {falta} en {x:?}");
                    peor = peor.max(falta);
                    medidos += 1;
                }
            }
            assert!(medidos > 300);
            assert!(peor < 0.25, "queda sin tallar {peor}");
        });
    }

    #[test]
    fn memoria_y_orden() {
        let r = Rejilla::cubrir(p(0.0, 0.0), p(10.0, 10.0), Q64::UNO).unwrap();
        let (mut d, mut g, mut m, mut t) = (vec![0i64; 100], vec![0u32; 100], vec![0u8; 99], vec![0i64; largo_trabajo(10)]);
        assert_eq!(LineaMedia::nueva(r, &mut d, &mut g, &mut m, &mut t).err(), Some(ErrorRelieve::Memoria));
        let mut m = vec![0u8; 100];
        let mut l = LineaMedia::nueva(r, &mut d, &mut g, &mut m, &mut t).unwrap();
        let prof = Profundidad { pendiente: Q64::UNO, tope: Q64::UNO, distancia: |_: Punto2, _: Q64| Q64::UNO };
        assert_eq!(l.recorrer_medio(&prof, |_| ()), Err(ErrorRelieve::Forma), "antes de medir");
        assert!(bytes_memoria(10, 10) >= 100 * 13);
    }

    #[test]
    fn mismo_resultado_siempre() {
        let pol = [p(1.0, 1.0), p(9.0, 2.0), p(7.0, 8.0), p(2.0, 6.5)];
        let r = Rejilla::cubrir(p(0.0, 0.0), p(10.0, 10.0), Q64::de_fraccion(1, 20)).unwrap();
        let correr = || {
            con_linea(r, |l| {
                l.sumar(&pol).unwrap();
                l.medir();
                let prof = Profundidad { pendiente: Q64::de_entero(2), tope: Q64::de_entero(9), distancia: |x: Punto2, _| q(dist_pol(&pol, x)) };
                let mut m = Vec::new();
                l.recorrer_medio(&prof, |x| m.push(x)).unwrap();
                m
            })
        };
        assert_eq!(correr(), correr());
    }
}
