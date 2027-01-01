//! **maquinado: el tensor.** Un tensor son varias matrices apiladas. Cada matriz (una
//! hoja) tiene un contenido único: bits, uno por punto de la cara, fila por fila. La superposición
//! de las hojas da los resultados, y las hojas solo se manipulan por sus bits:
//!
//! - **poner:** encender los bits de un rectángulo;
//! - **o** (OR): sumar; **y** (AND): la máscara; **y_no** (AND NOT): restar;
//! - **correr:** mover los bits un punto hacia un lado;
//! - **achicar** y **ensanchar:** restar o sumar un anillo de bits, las veces que se pida.
//!
//! Leer el tensor en un punto es bajar por la columna: un bit por hoja.
//!
//! **La profundidad es la pila:** trasladar una hoja a la siguiente es bajar un paso en Z.
#![no_std]

pub mod capa;
pub mod figura;
pub mod salida;
pub mod w;

/// Una hoja: `ancho × alto` puntos, 64 por palabra, fila por fila. Los bits los da quien llama.
pub struct Hoja<'a> {
    pub ancho: usize,
    pub alto: usize,
    pub bits: &'a mut [u64],
}

/// Las palabras de una fila.
pub const fn palabras(ancho: usize) -> usize {
    ancho.div_ceil(64)
}

/// Los vecinos para achicar y ensanchar: primero los cuatro derechos; con las diagonales, los ocho.
/// Un paso de cada uno, alternados, da un anillo casi redondo (un octógono).
const DERECHOS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const OCHO: [(i8, i8); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)];

impl<'a> Hoja<'a> {
    pub fn nueva(ancho: usize, alto: usize, bits: &'a mut [u64]) -> Result<Self, &'static str> {
        if bits.len() < palabras(ancho) * alto {
            return Err("la hoja necesita más bits");
        }
        bits.fill(0);
        Ok(Self { ancho, alto, bits })
    }

    fn pf(&self) -> usize {
        palabras(self.ancho)
    }

    pub fn bit(&self, x: usize, y: usize) -> bool {
        self.bits[y * self.pf() + x / 64] >> (x % 64) & 1 == 1
    }

    /// Enciende los bits del rectángulo de `(x0, y0)` a `(x1, y1)`, los dos adentro.
    pub fn poner(&mut self, x0: usize, y0: usize, x1: usize, y1: usize) {
        let pf = self.pf();
        for y in y0..=y1.min(self.alto - 1) {
            for x in x0..=x1.min(self.ancho - 1) {
                self.bits[y * pf + x / 64] |= 1 << (x % 64);
            }
        }
    }

    pub fn copiar(&mut self, de: &Hoja) {
        self.bits.copy_from_slice(&de.bits[..self.bits.len()]);
    }
    pub fn o(&mut self, otra: &Hoja) {
        self.bits.iter_mut().zip(otra.bits.iter()).for_each(|(a, b)| *a |= b);
    }
    pub fn y(&mut self, otra: &Hoja) {
        self.bits.iter_mut().zip(otra.bits.iter()).for_each(|(a, b)| *a &= b);
    }
    pub fn y_no(&mut self, otra: &Hoja) {
        self.bits.iter_mut().zip(otra.bits.iter()).for_each(|(a, b)| *a &= !b);
    }

    /// Cuántos bits encendidos.
    pub fn contar(&self) -> u32 {
        self.bits.iter().map(|w| w.count_ones()).sum()
    }

    /// Esta hoja = `de` corrida `dx`, `dy` puntos. Lo que sale de la cara se pierde.
    pub fn correr_desde(&mut self, de: &Hoja, dx: isize, dy: isize) {
        let pf = self.pf();
        let (q, r) = ((dx.unsigned_abs() / 64) as isize, (dx.unsigned_abs() % 64) as u32);
        for y in 0..self.alto {
            let origen = y as isize - dy;
            for k in 0..pf {
                self.bits[y * pf + k] = if origen < 0 || origen >= self.alto as isize {
                    0
                } else {
                    let fila = &de.bits[origen as usize * pf..(origen as usize + 1) * pf];
                    let w = |i: isize| if i < 0 || i >= pf as isize { 0 } else { fila[i as usize] };
                    let k = k as isize;
                    match (dx >= 0, r) {
                        (true, 0) => w(k - q),
                        (true, r) => w(k - q) << r | w(k - q - 1) >> (64 - r),
                        (false, 0) => w(k + q),
                        (false, r) => w(k + q) >> r | w(k + q + 1) << (64 - r),
                    }
                };
            }
            // Lo que pasó del ancho, afuera.
            if self.ancho % 64 != 0 {
                self.bits[y * pf + pf - 1] &= (1u64 << (self.ancho % 64)) - 1;
            }
        }
    }

    /// Enciende un círculo de radio `r` puntos con centro en (`cx`, `cy`) (los puntos con
    /// dx² + dy² ≤ r²): el contorno de un arco, por el mismo camino que cualquier figura.
    pub fn poner_circulo(&mut self, cx: usize, cy: usize, r: usize) {
        let q = |v: usize| motor::q64::Q64::de_entero(v as i64);
        figura::dibujar_contorno(self, &figura::circulo(q(cx), q(cy), q(r)));
    }

    /// Achica o ensancha con el disco de la herramienta (radio `r` puntos): de las filas de afuera
    /// del disco (las más angostas) hacia la del medio, la fila corrida de lado a lado se reusa y solo
    /// suma los dos corrimientos nuevos; cada fila va corrida a su altura (arriba y abajo). Todo con
    /// AND (achicar) u OR (ensanchar). Tres hojas de trabajo del mismo tamaño.
    pub fn disco(&mut self, r: usize, ensanchar: bool, fila: &mut Hoja, corrida: &mut Hoja, junto: &mut Hoja) {
        self.disco_cuadrado(r * r, ensanchar, fila, corrida, junto);
    }

    /// Lo mismo, con el disco dado por su radio al cuadrado (los puntos con dx² + dy² ≤ `r2`): para
    /// radios que no son enteros, sin redondear.
    pub fn disco_cuadrado(&mut self, r2: usize, ensanchar: bool, fila: &mut Hoja, corrida: &mut Hoja, junto: &mut Hoja) {
        junto.bits.fill(0);
        if !ensanchar {
            junto.poner(0, 0, self.ancho - 1, self.alto - 1);
        }
        fila.copiar(self);
        let mut hecho = 0;
        let mut r = 0;
        while (r + 1) * (r + 1) <= r2 {
            r += 1;
        }
        for d in (0..=r).rev() {
            let mut k = r;
            while k * k + d * d > r2 {
                k -= 1;
            }
            let k = k as isize;
            while hecho < k {
                hecho += 1;
                for lado in [hecho, -hecho] {
                    corrida.correr_desde(self, lado, 0);
                    if ensanchar { fila.o(corrida) } else { fila.y(corrida) }
                }
            }
            let alturas = [d as isize, -(d as isize)];
            for &dy in &alturas[..if d == 0 { 1 } else { 2 }] {
                corrida.correr_desde(fila, 0, if ensanchar { dy } else { -dy });
                if ensanchar { junto.o(corrida) } else { junto.y(corrida) }
            }
        }
        self.copiar(junto);
    }

    /// Resta (o suma, con `ensanchar`) un anillo de bits `pasos` veces, alternando los cuatro
    /// vecinos derechos y los ocho. `copia` y `corrida` son dos hojas de trabajo del mismo tamaño.
    pub fn achicar(&mut self, pasos: usize, copia: &mut Hoja, corrida: &mut Hoja) {
        self.anillos(pasos, false, copia, corrida);
    }
    pub fn ensanchar(&mut self, pasos: usize, copia: &mut Hoja, corrida: &mut Hoja) {
        self.anillos(pasos, true, copia, corrida);
    }

    fn anillos(&mut self, pasos: usize, sumar: bool, copia: &mut Hoja, corrida: &mut Hoja) {
        for p in 0..pasos {
            copia.copiar(self);
            let vecinos: &[(i8, i8)] = if p % 2 == 0 { &DERECHOS } else { &OCHO };
            for &(dx, dy) in vecinos {
                corrida.correr_desde(copia, dx as isize, dy as isize);
                if sumar {
                    self.o(corrida);
                } else {
                    self.y(corrida);
                }
            }
        }
    }
}

impl Hoja<'_> {
    /// Sigue los bits encendidos de vecino en vecino desde `(x, y)`, prefiriendo seguir derecho,
    /// sin pasar dos veces (marca en `visto`, del mismo tamaño). Entrega el primer punto, cada punto
    /// donde el camino dobla y el último. Devuelve cuántos bits recorrió.
    pub fn seguir(&self, x: usize, y: usize, visto: &mut Hoja, mut punto: impl FnMut(usize, usize)) -> usize {
        const DIR: [(isize, isize); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
        let marcar = |v: &mut Hoja, x: usize, y: usize| v.bits[y * palabras(v.ancho) + x / 64] |= 1 << (x % 64);
        let (mut x, mut y, mut dir) = (x, y, 0usize);
        marcar(visto, x, y);
        punto(x, y);
        let mut n = 1;
        loop {
            // Primero derecho, después los que menos doblan.
            let siguiente = [0, 1, 7, 2, 6, 3, 5, 4].iter().map(|g| (dir + g) % 8).find_map(|d| {
                let (nx, ny) = (x as isize + DIR[d].0, y as isize + DIR[d].1);
                let dentro = nx >= 0 && ny >= 0 && (nx as usize) < self.ancho && (ny as usize) < self.alto;
                (dentro && self.bit(nx as usize, ny as usize) && !visto.bit(nx as usize, ny as usize)).then_some((d, nx as usize, ny as usize))
            });
            let Some((d, nx, ny)) = siguiente else { break };
            if n > 1 && d != dir {
                punto(x, y);
            }
            marcar(visto, nx, ny);
            (x, y, dir) = (nx, ny, d);
            n += 1;
        }
        if n > 1 {
            punto(x, y);
        }
        n
    }
}


/// Las profundidades de la pila (micras o puntos, lo que use quien llama), de arriba hacia abajo y
/// sin repetir: las de cada figura bajando de a `paso` hasta su fondo (nunca lo pasa: la última,
/// más corta, sale de comparar). Devuelve cuántas.
pub fn niveles(fondos: &[u32], paso: u32, salida: &mut [u32]) -> Result<usize, &'static str> {
    if paso == 0 {
        return Err("el paso tiene que ser más que cero");
    }
    let mut n = 0;
    for &fondo in fondos {
        let mut z = 0;
        while z < fondo {
            z = (z + paso).min(fondo);
            if !salida[..n].contains(&z) {
                if n == salida.len() {
                    return Err("demasiados niveles");
                }
                salida[n] = z;
                n += 1;
            }
        }
    }
    salida[..n].sort_unstable();
    Ok(n)
}

/// El tensor: las hojas apiladas, cada una con su ojo (bit k de `encendidas` = la hoja k entra).
pub struct Tensor<'a, const N: usize> {
    pub hojas: [Hoja<'a>; N],
    pub encendidas: u8,
}

impl<const N: usize> Tensor<'_, N> {
    /// La columna del punto: bit k = la hoja k está encendida y tiene el punto.
    pub fn columna(&self, x: usize, y: usize) -> u8 {
        let mut c = 0;
        for (k, h) in self.hojas.iter().enumerate() {
            c |= (h.bit(x, y) as u8) << k;
        }
        c & self.encendidas
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod no_muerde;
