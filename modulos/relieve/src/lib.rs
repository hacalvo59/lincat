//! relieve: el tallado de superficies sobre la uv de una cara.
//!
//! La cara de la pieza tiene su plano uv (donde vive su croquis). El relieve es una **tabla
//! de alturas** sobre ese plano: una rejilla de celdas cuadradas, cada una con su altura en
//! Q64. Las formas del dibujo (contornos cerrados) se levantan sobre la tabla: domo, plano o
//! en ángulo, y se mezclan sumando, restando o quedando la más alta. El tallado en V es restar
//! una forma en ángulo.
//!
//! No hay «3D»: la tabla es un dato de la cara que se calcula una vez cuando cambia el dibujo;
//! la fresa recorre figuras planas en uv y lee la altura.
//!
//! Para cada forma, la distancia de cada celda al borde sale de una transformada de distancia
//! exacta en enteros (dos pasadas de parábolas, por filas y por columnas): el mismo resultado
//! bit a bit en cualquier máquina.
//!
//! Memoria: toda la da quien llama ([`bytes_memoria`]); nada de alloc.
#![no_std]

use motor::q64::{Punto2, Q64};

pub mod en_v;
pub mod fresa;
pub mod imagen;
pub mod pasadas;
pub mod texturas;
pub mod vectorizar;

/// Celdas por lado, como mucho (a 0,1 mm, 819 mm).
pub const MAX_LADO: usize = 8192;
/// Cruces de una fila con el contorno, como mucho (un polígono de 4096 vértices).
pub const MAX_CRUCES: usize = 4096;
/// La altura de lo que no está dentro de ningún contorno: «no se toca» (la fresa queda en la
/// superficie). Es un número alto pero finito: restarle el perfil de la fresa no desborda.
pub const SIN_RELIEVE: Q64 = Q64::de_entero(1 << 40);
/// Lo que pasa de esto es [`SIN_RELIEVE`] (o la fresa tocándolo).
pub const LIMITE_RELIEVE: Q64 = Q64::de_entero(1 << 39);

/// «Lejos»: la distancia² (en celdas) de una celda de adentro antes de medir. Más que
/// cualquier distancia posible (8192² · 2 ≈ 1,3·10⁸) y sin desbordar las cuentas.
const LEJOS: i64 = 1 << 40;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorRelieve {
    /// La rejilla pide más celdas por lado que [`MAX_LADO`], ninguna, o un paso ≤ 0.
    Rejilla,
    /// La memoria dada no alcanza para la rejilla.
    Memoria,
    /// El contorno tiene menos de 3 vértices o más cruces por fila que [`MAX_CRUCES`].
    Contorno,
    /// Una medida de la forma no vale (altura negativa, ángulo fuera de 0…90°, una imagen sin
    /// la imagen).
    Forma,
    /// La imagen no vale (vacía, más grande que [`imagen::MAX_LADO_IMAGEN`], sin todos sus
    /// píxeles o puesta en una caja vacía).
    Imagen,
}

impl core::fmt::Display for ErrorRelieve {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            ErrorRelieve::Rejilla => "la rejilla del relieve no vale (paso o tamaño)",
            ErrorRelieve::Memoria => "no alcanza la memoria del relieve",
            ErrorRelieve::Contorno => "el contorno del relieve no vale (pocos vértices o demasiado complejo)",
            ErrorRelieve::Forma => "una medida de la forma no vale",
            ErrorRelieve::Imagen => "la imagen del relieve no vale (vacía, muy grande o incompleta)",
        })
    }
}

/// La rejilla: la celda (i, j) tiene su centro en origen + paso·(i + ½, j + ½).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rejilla {
    pub origen: Punto2,
    pub paso: Q64,
    pub nx: usize,
    pub ny: usize,
}

impl Rejilla {
    /// La rejilla que cubre el rectángulo `a`…`b` con celdas de `paso`.
    pub fn cubrir(a: Punto2, b: Punto2, paso: Q64) -> Result<Rejilla, ErrorRelieve> {
        if paso <= Q64::CERO || b.x <= a.x || b.y <= a.y {
            return Err(ErrorRelieve::Rejilla);
        }
        let techo = |v: Q64| -(-v).piso();
        let (nx, ny) = (techo((b.x - a.x) / paso), techo((b.y - a.y) / paso));
        if nx < 1 || ny < 1 || nx as usize > MAX_LADO || ny as usize > MAX_LADO {
            return Err(ErrorRelieve::Rejilla);
        }
        Ok(Rejilla { origen: a, paso, nx: nx as usize, ny: ny as usize })
    }

    pub fn celdas(&self) -> usize {
        self.nx * self.ny
    }

    /// El centro de la celda (i, j), exacto: origen + paso·(2k + 1) / 2.
    pub fn centro(&self, i: usize, j: usize) -> Punto2 {
        let en = |o: Q64, k: usize| o + Q64(self.paso.0 * (2 * k as i128 + 1) >> 1);
        Punto2::new(en(self.origen.x, i), en(self.origen.y, j))
    }

    /// La celda que contiene `p` (`None` si cae afuera).
    pub fn celda_de(&self, p: Punto2) -> Option<(usize, usize)> {
        let (i, j) = (((p.x - self.origen.x) / self.paso).piso(), ((p.y - self.origen.y) / self.paso).piso());
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny).then_some((i as usize, j as usize))
    }
}

/// La memoria de una rejilla de `nx` × `ny`: las alturas (Q64), la distancia de cada celda
/// (i64) y el trabajo de una fila o columna (i64).
pub const fn bytes_memoria(nx: usize, ny: usize) -> usize {
    let n = if nx > ny { nx } else { ny };
    nx * ny * (core::mem::size_of::<Q64>() + core::mem::size_of::<i64>()) + largo_trabajo(n) * core::mem::size_of::<i64>()
}

/// El trabajo de una pasada de `n` celdas: f, d, v, los bordes z (numerador y denominador) y
/// de qué celda sale cada distancia.
pub const fn largo_trabajo(n: usize) -> usize {
    6 * n + 2
}

/// Cómo se levanta la forma sobre su contorno (d = distancia al borde).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Forma {
    /// Redonda: un cuarto de círculo estirado, de 0 en el borde a la altura en el punto más
    /// adentro (el que está más lejos del borde).
    Domo,
    /// Pareja: la altura en toda la forma.
    Plano,
    /// En ángulo (grados desde la horizontal, 0 < a < 90): sube d·tan(a) hasta la altura y
    /// sigue plana. Restada y con una altura grande, es el tallado en V (la fresa en V de
    /// ángulo total 2·(90° − a)).
    Angulo(Q64),
    /// Desde una imagen en grises: la base más la altura por lo claro de la imagen (ver
    /// [`Tabla::aplicar_imagen`]).
    Imagen,
    /// Una moldura que sigue el borde: el perfil sobre el ancho (mm, > 0) y plana más adentro.
    Perfil(texturas::Perfil, Q64),
    /// Una textura que se repite: el dibujo, su paso (mm, > 0) y su giro (grados).
    Textura(texturas::Textura, Q64, Q64),
}

/// Cómo se junta la forma con lo que ya hay en la tabla.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mezcla {
    /// Se suma a lo que hay.
    Sumar,
    /// Se resta de lo que hay (tallar hacia abajo).
    Restar,
    /// Queda la más alta de las dos.
    Mayor,
    /// Queda la más baja de las dos.
    Menor,
}

/// Una forma del relieve: la forma, su altura (sin contar la base), la base (a qué altura
/// arranca en su borde) y cómo se mezcla.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FormaRelieve {
    pub forma: Forma,
    pub altura: Q64,
    pub base: Q64,
    pub mezcla: Mezcla,
}

/// La tabla de alturas de una cara. Lo que no cae dentro de ningún contorno queda
/// [`SIN_RELIEVE`]: no se maquina. Para un fondo, se dibuja su contorno con una forma plana de
/// altura 0.
pub struct Tabla<'a> {
    pub rejilla: Rejilla,
    alturas: &'a mut [Q64],
    dist: &'a mut [i64],
    trabajo: &'a mut [i64],
    /// La distancia a la línea del medio (las molduras de borde a borde); sin ella no se puede.
    medio: Option<&'a mut [i64]>,
}

impl<'a> Tabla<'a> {
    /// La tabla sobre `rejilla`, toda en 0, con la memoria de quien llama
    /// (al menos [`bytes_memoria`] repartidos así).
    pub fn nueva(rejilla: Rejilla, alturas: &'a mut [Q64], dist: &'a mut [i64], trabajo: &'a mut [i64]) -> Result<Tabla<'a>, ErrorRelieve> {
        let n = rejilla.celdas();
        if rejilla.nx == 0 || rejilla.ny == 0 || rejilla.nx > MAX_LADO || rejilla.ny > MAX_LADO || rejilla.paso <= Q64::CERO {
            return Err(ErrorRelieve::Rejilla);
        }
        if alturas.len() < n || dist.len() < n || trabajo.len() < largo_trabajo(rejilla.nx.max(rejilla.ny)) {
            return Err(ErrorRelieve::Memoria);
        }
        let alturas = &mut alturas[..n];
        alturas.fill(SIN_RELIEVE);
        Ok(Tabla { rejilla, alturas, dist: &mut dist[..n], trabajo, medio: None })
    }

    /// La memoria para las molduras de borde a borde (una distancia más por celda).
    pub fn con_medio(mut self, medio: &'a mut [i64]) -> Result<Tabla<'a>, ErrorRelieve> {
        let n = self.rejilla.celdas();
        if medio.len() < n {
            return Err(ErrorRelieve::Memoria);
        }
        self.medio = Some(&mut medio[..n]);
        Ok(self)
    }

    /// La altura de la celda (i, j).
    pub fn altura(&self, i: usize, j: usize) -> Q64 {
        self.alturas[j * self.rejilla.nx + i]
    }

    /// Las alturas, fila por fila (j = 0 primero).
    pub fn alturas(&self) -> &[Q64] {
        self.alturas
    }

    /// La altura en `p` (la de su celda; `None` afuera de la rejilla).
    pub fn altura_en(&self, p: Punto2) -> Option<Q64> {
        self.rejilla.celda_de(p).map(|(i, j)| self.altura(i, j))
    }

    /// La más alta y la más baja de la tabla, sin contar lo de afuera de los contornos (si no
    /// hay nada adentro, (0, 0)).
    pub fn extremos(&self) -> (Q64, Q64) {
        let (hi, lo) = self.alturas.iter().filter(|&&h| h < LIMITE_RELIEVE).fold((Q64::MIN, Q64::MAX), |(hi, lo), &h| (hi.max(h), lo.min(h)));
        if hi < lo { (Q64::CERO, Q64::CERO) } else { (hi, lo) }
    }

    /// ¿La celda (i, j) está dentro de algún contorno?
    pub fn adentro(&self, i: usize, j: usize) -> bool {
        self.altura(i, j) < LIMITE_RELIEVE
    }

    /// Levanta la forma sobre el contorno cerrado `poligono` (vértices; el último vuelve al
    /// primero) y la mezcla con la tabla. Devuelve cuántas celdas quedaron adentro.
    pub fn aplicar(&mut self, poligono: &[Punto2], f: &FormaRelieve) -> Result<usize, ErrorRelieve> {
        self.aplicar_con(poligono, f, None)
    }

    /// Levanta la imagen sobre el contorno: adentro de él, cada celda sube la base más la altura
    /// por lo claro de la imagen en su centro; `f.forma` tiene que ser [`Forma::Imagen`].
    pub fn aplicar_imagen(&mut self, poligono: &[Punto2], f: &FormaRelieve, img: &imagen::Imagen) -> Result<usize, ErrorRelieve> {
        if f.forma != Forma::Imagen {
            return Err(ErrorRelieve::Forma);
        }
        self.aplicar_con(poligono, f, Some(img))
    }

    fn aplicar_con(&mut self, poligono: &[Punto2], f: &FormaRelieve, img: Option<&imagen::Imagen>) -> Result<usize, ErrorRelieve> {
        if f.altura < Q64::CERO || (f.forma == Forma::Imagen) != img.is_some() {
            return Err(ErrorRelieve::Forma);
        }
        let pendiente = match f.forma {
            Forma::Angulo(a) => {
                if a <= Q64::CERO || a >= Q64::de_entero(90) {
                    return Err(ErrorRelieve::Forma);
                }
                let (s, c) = (a.mul(Q64::PI) / Q64::de_entero(180)).sin_cos();
                Some(s / c)
            }
            Forma::Perfil(_, ancho) if ancho < Q64::CERO => return Err(ErrorRelieve::Forma),
            Forma::Perfil(_, ancho) if ancho == Q64::CERO && self.medio.is_none() => return Err(ErrorRelieve::Memoria),
            _ => None,
        };
        let patron = match f.forma {
            Forma::Textura(t, paso, giro) => Some(texturas::Patron::nuevo(t, paso, giro).ok_or(ErrorRelieve::Forma)?),
            _ => None,
        };
        let inv_ancho = match f.forma {
            Forma::Perfil(_, ancho) => Q64::UNO / ancho,
            _ => Q64::CERO,
        };
        let adentro = self.marcar(poligono)?;
        if adentro == 0 {
            return Ok(0);
        }
        let r = self.rejilla;
        // La imagen y las texturas no miran el borde: no hace falta medir.
        let inv = img.map(|i| Q64::UNO / i.lado);
        let mide = img.is_none() && patron.is_none();
        if mide {
            self.distancias();
        }
        // De borde a borde: la moldura sube hasta la línea del medio, esté donde esté.
        let a_lo_ancho = matches!(f.forma, Forma::Perfil(_, ancho) if ancho == Q64::CERO);
        if a_lo_ancho {
            self.medir_medio();
        }
        // La distancia al borde de una celda de adentro: la de su centro al centro de afuera
        // más cercano, menos media celda (el borde pasa entre los dos).
        let distancia = |d2: i64| (Q64::de_entero(d2).raiz() - Q64::MEDIO).max(Q64::CERO).mul(r.paso);
        let mayor = if f.forma == Forma::Domo { self.dist.iter().copied().filter(|&d| d > 0).max().map_or(Q64::CERO, distancia) } else { Q64::CERO };
        for k in 0..r.celdas() {
            let d2 = self.dist[k];
            if d2 == 0 {
                continue;
            }
            let d = if mide { distancia(d2) } else { Q64::CERO };
            let h = match f.forma {
                Forma::Plano => f.altura,
                Forma::Imagen => match (img, inv) {
                    (Some(i), Some(inv)) => f.altura.mul(i.nivel_con(r.centro(k % r.nx, k / r.nx), inv)),
                    _ => Q64::CERO,
                },
                Forma::Angulo(_) => pendiente.map_or(f.altura, |p| d.mul(p).min(f.altura)),
                Forma::Perfil(p, _) if a_lo_ancho => {
                    // La fracción del camino del borde a la línea del medio.
                    let m = self.medio.as_deref().map_or(0, |m| m[k]);
                    let dm = Q64::de_entero(m).raiz().mul(r.paso);
                    let u = if d + dm > Q64::CERO { d / (d + dm) } else { Q64::UNO };
                    f.altura.mul(p.nivel(u))
                }
                Forma::Perfil(p, _) => f.altura.mul(p.nivel(d.mul(inv_ancho))),
                Forma::Textura(..) => patron.map_or(Q64::CERO, |p| f.altura.mul(p.nivel(r.centro(k % r.nx, k / r.nx)))),
                Forma::Domo => {
                    if mayor <= Q64::CERO {
                        f.altura
                    } else {
                        // Cuarto de círculo: h = H·√(1 − (1 − d/R)²).
                        let u = Q64::UNO - (d / mayor).min(Q64::UNO);
                        f.altura.mul((Q64::UNO - u.mul(u)).max(Q64::CERO).raiz())
                    }
                }
            };
            let v = f.base + h;
            let t = &mut self.alturas[k];
            // La primera forma sobre una celda arranca de 0.
            if *t >= LIMITE_RELIEVE {
                *t = Q64::CERO;
            }
            *t = match f.mezcla {
                Mezcla::Sumar => *t + v,
                Mezcla::Restar => *t - v,
                Mezcla::Mayor => (*t).max(v),
                Mezcla::Menor => (*t).min(v),
            };
        }
        Ok(adentro)
    }

    /// La línea del medio y la distancia² de cada celda a ella, en `medio`. Una celda es del
    /// medio si ninguna vecina (hasta dos celdas) sube más de 0,8 por cada celda de camino: en
    /// una ladera siempre hay una que sube casi 1 (la que va hacia el medio), en la cresta de
    /// una cuña o en la bisectriz de una esquina recta (0,71) no. Lo más hondo siempre es.
    fn medir_medio(&mut self) {
        let r = self.rejilla;
        let Some(medio) = self.medio.as_deref_mut() else { return };
        let dist = &*self.dist;
        let mayor = dist.iter().copied().max().unwrap_or(0);
        let d = |i: isize, j: isize| if i < 0 || j < 0 || i >= r.nx as isize || j >= r.ny as isize { 0 } else { dist[j as usize * r.nx + i as usize] };
        // (di, dj, largo² del paso): los vecinos hasta dos celdas.
        const VECINOS: [(isize, isize, i64); 24] = {
            let mut v = [(0isize, 0isize, 0i64); 24];
            let mut k = 0;
            let mut dj = -2;
            while dj <= 2 {
                let mut di = -2;
                while di <= 2 {
                    if di != 0 || dj != 0 {
                        v[k] = (di, dj, (di * di + dj * dj) as i64);
                        k += 1;
                    }
                    di += 1;
                }
                dj += 1;
            }
            v
        };
        // Sube más de 0,8 por celda: √b − √c > 0,8·√l ⇔ √b > √c + 0,8·√l (en Q64, una raíz por
        // vecino solo si hace falta: primero se descarta lo que no sube).
        let tope = Q64::de_fraccion(4, 5);
        for j in 0..r.ny {
            for i in 0..r.nx {
                let k = j * r.nx + i;
                let c = dist[k];
                let (ii, jj) = (i as isize, j as isize);
                let cresta = c > 0
                    && (c == mayor || {
                        let rc = Q64::de_entero(c).raiz();
                        !VECINOS.iter().any(|&(di, dj, l)| {
                            let b = d(ii + di, jj + dj);
                            b > c && Q64::de_entero(b).raiz() > rc + tope.mul(Q64::de_entero(l).raiz())
                        })
                    });
                medio[k] = if cresta { 0 } else { LEJOS };
            }
        }
        transformar(&r, medio, self.trabajo);
    }

    /// Marca las celdas de adentro del polígono (regla par-impar por los centros): `dist` =
    /// LEJOS adentro, 0 afuera. Devuelve cuántas quedaron adentro.
    fn marcar(&mut self, poligono: &[Punto2]) -> Result<usize, ErrorRelieve> {
        let r = self.rejilla;
        self.dist.fill(0);
        let dist = &mut *self.dist;
        filas_adentro(&r, poligono, |j, i0, i1| dist[j * r.nx + i0..j * r.nx + i1].fill(LEJOS))
    }

    /// La distancia² (en celdas) de cada celda a la de afuera más cercana: por filas y después
    /// por columnas (la transformada exacta de las parábolas, en enteros).
    fn distancias(&mut self) {
        let r = self.rejilla;
        transformar(&r, self.dist, self.trabajo);
        // Lo que queda fuera de la rejilla cuenta como afuera: la celda de afuera más cercana
        // más allá del borde está derecho hacia él.
        for j in 0..r.ny {
            for i in 0..r.nx {
                let b = (i + 1).min(r.nx - i).min(j + 1).min(r.ny - j) as i64;
                let k = j * r.nx + i;
                if self.dist[k] > b * b {
                    self.dist[k] = b * b;
                }
            }
        }
    }
}

/// La transformada de distancia de `buf` en la rejilla: cada celda queda con la distancia² (en
/// celdas) a la celda en 0 más cercana (las semillas van en 0 y el resto en [`LEJOS`]).
fn transformar(r: &Rejilla, buf: &mut [i64], trabajo: &mut [i64]) {
    let n = r.nx.max(r.ny);
    let (f, resto) = trabajo.split_at_mut(n);
    let (d, resto) = resto.split_at_mut(n);
    let (v, resto) = resto.split_at_mut(n);
    let (zn, resto) = resto.split_at_mut(n + 1);
    let (zd, arg) = resto.split_at_mut(n + 1);
    for j in 0..r.ny {
        let fila = &mut buf[j * r.nx..(j + 1) * r.nx];
        f[..r.nx].copy_from_slice(fila);
        parabolas(&f[..r.nx], &mut d[..r.nx], v, zn, zd, arg);
        fila.copy_from_slice(&d[..r.nx]);
    }
    for i in 0..r.nx {
        for j in 0..r.ny {
            f[j] = buf[j * r.nx + i];
        }
        parabolas(&f[..r.ny], &mut d[..r.ny], v, zn, zd, arg);
        for j in 0..r.ny {
            buf[j * r.nx + i] = d[j];
        }
    }
}

/// Las celdas de adentro del polígono, fila por fila (regla par-impar por los centros):
/// `tramo(j, i0, i1)` por cada tramo de celdas `i0..i1` de la fila `j`. Devuelve cuántas son.
pub(crate) fn filas_adentro(r: &Rejilla, poligono: &[Punto2], mut tramo: impl FnMut(usize, usize, usize)) -> Result<usize, ErrorRelieve> {
    let n = poligono.len();
    if n < 3 {
        return Err(ErrorRelieve::Contorno);
    }
    let mut xs = [Q64::CERO; MAX_CRUCES];
    let mut adentro = 0usize;
    for j in 0..r.ny {
        let y = r.centro(0, j).y;
        let mut m = 0usize;
        for k in 0..n {
            let (a, b) = (poligono[k], poligono[(k + 1) % n]);
            if (a.y > y) != (b.y > y) {
                if m == xs.len() {
                    return Err(ErrorRelieve::Contorno);
                }
                let x = a.x + (b.x - a.x).mul_div(y - a.y, b.y - a.y);
                let mut i = m;
                while i > 0 && xs[i - 1] > x {
                    xs[i] = xs[i - 1];
                    i -= 1;
                }
                xs[i] = x;
                m += 1;
            }
        }
        // Las celdas cuyo centro cae en [x0, x1): de techo((x0 − o)/paso − ½) en adelante.
        let celda = |x: Q64| {
            let t = (x - r.origen.x) / r.paso - Q64::MEDIO;
            (-(-t).piso()).clamp(0, r.nx as i64) as usize
        };
        let mut k = 0;
        while k + 1 < m {
            let (i0, i1) = (celda(xs[k]), celda(xs[k + 1]));
            if i1 > i0 {
                tramo(j, i0, i1);
                adentro += i1 - i0;
            }
            k += 2;
        }
    }
    Ok(adentro)
}

/// La envolvente inferior de las parábolas (q − p)² + f(p): d(q) = mín_p, y `arg(q)` = el p
/// que da el mínimo. Los bordes entre parábolas son fracciones (zn / zd, con zd = 0 para ±∞)
/// y se comparan en cruz: exacto.
pub(crate) fn parabolas(f: &[i64], d: &mut [i64], v: &mut [i64], zn: &mut [i64], zd: &mut [i64], arg: &mut [i64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    // a/b ≤ c/e con b, e ≥ 0 (e = 0: ±∞ según el signo de c).
    let menor_igual = |a: i64, b: i64, c: i64, e: i64| (a as i128) * (e as i128) <= (c as i128) * (b as i128);
    let mut k = 0usize;
    v[0] = 0;
    (zn[0], zd[0]) = (-1, 0);
    (zn[1], zd[1]) = (1, 0);
    let corte = |q: i64, p: i64, f: &[i64]| ((f[q as usize] + q * q) - (f[p as usize] + p * p), 2 * (q - p));
    for q in 1..n as i64 {
        let (mut sn, mut sd) = corte(q, v[k], f);
        while menor_igual(sn, sd, zn[k], zd[k]) {
            k -= 1;
            (sn, sd) = corte(q, v[k], f);
        }
        k += 1;
        v[k] = q;
        (zn[k], zd[k]) = (sn, sd);
        (zn[k + 1], zd[k + 1]) = (1, 0);
    }
    k = 0;
    for q in 0..n as i64 {
        // Avanza mientras el borde siguiente quede antes de q (z[k+1] < q).
        while !menor_igual(q, 1, zn[k + 1], zd[k + 1]) {
            k += 1;
        }
        let p = v[k];
        d[q as usize] = (q - p) * (q - p) + f[p as usize];
        arg[q as usize] = p;
    }
}

#[cfg(test)]
mod medida;

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    /// Una tabla de `lado` mm con celdas de `paso` (fracción n/d de mm), desde el origen.
    fn con_tabla<R>(lado: i64, paso: Q64, f: impl FnOnce(&mut Tabla) -> R) -> R {
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(lado, lado), paso).unwrap();
        let mut a = vec![Q64::CERO; r.celdas()];
        let mut d = vec![0i64; r.celdas()];
        let mut t = vec![0i64; largo_trabajo(r.nx.max(r.ny))];
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        f(&mut tabla)
    }

    fn circulo(c: Punto2, radio: f64, n: usize) -> Vec<Punto2> {
        (0..n)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / n as f64;
                let q = |v: f64| Q64((v * 18_446_744_073_709_551_616.0) as i128);
                Punto2::new(c.x + q(radio * a.cos()), c.y + q(radio * a.sin()))
            })
            .collect()
    }

    #[test]
    fn la_distancia_es_la_exacta() {
        // Comparada con la fuerza bruta (la distancia² a la celda de afuera más cercana).
        con_tabla(20, Q64::UNO, |t| {
            let p = [Punto2::de_enteros(2, 3), Punto2::de_enteros(17, 2), Punto2::de_enteros(15, 18), Punto2::de_enteros(8, 11), Punto2::de_enteros(3, 16)];
            let n = t.marcar(&p).unwrap();
            assert!(n > 50);
            let marca: Vec<i64> = t.dist.to_vec();
            t.distancias();
            let r = t.rejilla;
            for j in 0..r.ny {
                for i in 0..r.nx {
                    let esperada = if marca[j * r.nx + i] == 0 {
                        0
                    } else {
                        (0..r.ny).flat_map(|jj| (0..r.nx).map(move |ii| (ii, jj))).filter(|&(ii, jj)| marca[jj * r.nx + ii] == 0).map(|(ii, jj)| (ii as i64 - i as i64).pow(2) + (jj as i64 - j as i64).pow(2)).min().unwrap()
                    };
                    assert_eq!(t.dist[j * r.nx + i], esperada, "celda ({i}, {j})");
                }
            }
        });
    }

    #[test]
    fn plano_domo_y_angulo() {
        let paso = Q64::de_fraccion(1, 4);
        let c = Punto2::de_enteros(20, 20);
        let circ = circulo(c, 10.0, 360);
        // Plano de 3 mm sobre una base de 1: 4 adentro, 0 afuera.
        con_tabla(40, paso, |t| {
            let n = t.aplicar(&circ, &FormaRelieve { forma: Forma::Plano, altura: Q64::de_entero(3), base: Q64::UNO, mezcla: Mezcla::Sumar }).unwrap();
            let area = n as f64 * 0.25 * 0.25;
            assert!((area - std::f64::consts::PI * 100.0).abs() < 3.0, "área {area}");
            assert_eq!(t.altura_en(c), Some(Q64::de_entero(4)));
            assert_eq!(t.altura_en(Punto2::de_enteros(2, 2)), Some(SIN_RELIEVE), "afuera no se toca");
        });
        // Domo de 5 mm: 5 en el centro, sube redondo desde el borde.
        con_tabla(40, paso, |t| {
            t.aplicar(&circ, &FormaRelieve { forma: Forma::Domo, altura: Q64::de_entero(5), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
            let h = |x: f64| num(t.altura_en(Punto2::new(Q64((x * 18_446_744_073_709_551_616.0) as i128), c.y)).unwrap());
            assert!((h(20.1) - 5.0).abs() < 0.02, "centro {}", h(20.1));
            // A 5 mm del borde (d/R = 1/2): 5·√(1 − ¼) ≈ 4,33.
            assert!((h(25.1) - 4.33).abs() < 0.12, "a la mitad {}", h(25.1));
            assert!(h(29.9) < 2.5 && h(29.9) > 0.0, "cerca del borde {}", h(29.9));
            let (hi, lo) = t.extremos();
            assert!(hi <= Q64::de_entero(5) && lo >= Q64::CERO && lo < Q64::UNO, "la celda del borde, a media celda: {lo:?}");
        });
        // En ángulo de 45°: sube d (1 a 1) hasta 2 mm y sigue plano.
        con_tabla(40, paso, |t| {
            t.aplicar(&circ, &FormaRelieve { forma: Forma::Angulo(Q64::de_entero(45)), altura: Q64::de_entero(2), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
            let h = |x: f64| num(t.altura_en(Punto2::new(Q64((x * 18_446_744_073_709_551_616.0) as i128), c.y)).unwrap());
            assert!((h(29.1) - 0.9).abs() < 0.15, "a 0,9 del borde {}", h(29.1));
            assert!((h(20.1) - 2.0).abs() < 1e-9, "meseta {}", h(20.1));
        });
    }

    #[test]
    fn mezclas_y_tallado_en_v() {
        let paso = Q64::de_fraccion(1, 4);
        con_tabla(40, paso, |t| {
            let grande = [Punto2::de_enteros(5, 5), Punto2::de_enteros(35, 5), Punto2::de_enteros(35, 35), Punto2::de_enteros(5, 35)];
            let chico = [Punto2::de_enteros(15, 15), Punto2::de_enteros(25, 15), Punto2::de_enteros(25, 25), Punto2::de_enteros(15, 25)];
            let plano = |h: i64, mezcla| FormaRelieve { forma: Forma::Plano, altura: Q64::de_entero(h), base: Q64::CERO, mezcla };
            t.aplicar(&grande, &plano(4, Mezcla::Sumar)).unwrap();
            t.aplicar(&chico, &plano(6, Mezcla::Mayor)).unwrap();
            assert_eq!(t.altura_en(Punto2::de_enteros(20, 20)), Some(Q64::de_entero(6)), "queda la más alta");
            t.aplicar(&chico, &plano(5, Mezcla::Menor)).unwrap();
            assert_eq!(t.altura_en(Punto2::de_enteros(20, 20)), Some(Q64::de_entero(5)), "queda la más baja");
            assert_eq!(t.altura_en(Punto2::de_enteros(10, 10)), Some(Q64::de_entero(4)), "afuera del chico no cambia");
            // Tallado en V: una ranura de 2 mm de ancho restada en ángulo de 60° (fresa de 60°
            // total): en el eje, 1·tan 60° ≈ 1,73 de hondo; en el borde, 0.
            let ranura = [Punto2::de_enteros(8, 9), Punto2::de_enteros(32, 9), Punto2::de_enteros(32, 11), Punto2::de_enteros(8, 11)];
            t.aplicar(&ranura, &FormaRelieve { forma: Forma::Angulo(Q64::de_entero(60)), altura: Q64::de_entero(100), base: Q64::CERO, mezcla: Mezcla::Restar }).unwrap();
            let eje = num(t.altura_en(Punto2::new(Q64::de_entero(20), Q64::de_fraccion(101, 10))).unwrap());
            assert!((4.0 - eje - 0.75 * 3f64.sqrt()).abs() < 0.3, "hondo en el eje: {}", 4.0 - eje);
            assert!(eje < 4.0);
        });
    }

    #[test]
    fn topes_y_errores() {
        assert_eq!(Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(10, 10), Q64::CERO), Err(ErrorRelieve::Rejilla));
        assert_eq!(Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(1000, 10), Q64::de_fraccion(1, 10)), Err(ErrorRelieve::Rejilla), "más de 8192 por lado");
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(10, 10), Q64::UNO).unwrap();
        let (mut a, mut d, mut t) = (vec![Q64::CERO; 99], vec![0i64; 100], vec![0i64; largo_trabajo(10)]);
        assert!(matches!(Tabla::nueva(r, &mut a, &mut d, &mut t), Err(ErrorRelieve::Memoria)));
        let mut a = vec![Q64::CERO; 100];
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        let tri = [Punto2::de_enteros(1, 1), Punto2::de_enteros(9, 1), Punto2::de_enteros(5, 9)];
        let mala = |forma, altura| FormaRelieve { forma, altura, base: Q64::CERO, mezcla: Mezcla::Sumar };
        assert_eq!(tabla.aplicar(&tri[..2], &mala(Forma::Plano, Q64::UNO)), Err(ErrorRelieve::Contorno));
        assert_eq!(tabla.aplicar(&tri, &mala(Forma::Plano, -Q64::UNO)), Err(ErrorRelieve::Forma));
        assert_eq!(tabla.aplicar(&tri, &mala(Forma::Angulo(Q64::de_entero(90)), Q64::UNO)), Err(ErrorRelieve::Forma));
        assert!(tabla.aplicar(&tri, &mala(Forma::Plano, Q64::UNO)).unwrap() > 20);
        assert_eq!(bytes_memoria(10, 10), 100 * 24 + 62 * 8);
    }

    #[test]
    fn contorno_que_tapa_la_rejilla() {
        // El contorno cubre toda la rejilla: el borde de la rejilla hace de borde.
        con_tabla(10, Q64::UNO, |t| {
            let todo = [Punto2::de_enteros(-1, -1), Punto2::de_enteros(11, -1), Punto2::de_enteros(11, 11), Punto2::de_enteros(-1, 11)];
            assert_eq!(t.aplicar(&todo, &FormaRelieve { forma: Forma::Angulo(Q64::de_entero(45)), altura: Q64::de_entero(50), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap(), 100);
            assert_eq!(t.altura(0, 5), Q64::MEDIO, "la celda del borde: media celda");
            assert_eq!(t.altura(4, 5), Q64::de_fraccion(9, 2));
        });
    }

    #[test]
    fn mismo_resultado_siempre() {
        let paso = Q64::de_fraccion(1, 5);
        let circ = circulo(Punto2::de_enteros(10, 10), 7.3, 97);
        let f = FormaRelieve { forma: Forma::Domo, altura: Q64::de_fraccion(37, 10), base: Q64::de_fraccion(1, 3), mezcla: Mezcla::Mayor };
        let a = con_tabla(20, paso, |t| { t.aplicar(&circ, &f).unwrap(); t.alturas().to_vec() });
        let b = con_tabla(20, paso, |t| { t.aplicar(&circ, &f).unwrap(); t.alturas().to_vec() });
        assert_eq!(a, b);
    }
}

#[cfg(test)]
mod prueba_aplique {
    //! Un aplique entero, como una flor de silla: aro, centro en domo, pétalos en domo y una
    //! ranura en V; la fresa de bola, el desbaste y el acabado.
    extern crate std;
    use super::fresa::{adonde_baja, largo_huella, Fresa, Punta};
    use super::pasadas::{acabado, desbaste, Direccion, Filas, Mov};
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn circulo(c: (f64, f64), radio: f64, n: usize) -> Vec<Punto2> {
        let q = |v: f64| Q64((v * 18_446_744_073_709_551_616.0) as i128);
        (0..n).map(|k| {
            let a = k as f64 * std::f64::consts::TAU / n as f64;
            Punto2::new(q(c.0 + radio * a.cos()), q(c.1 + radio * a.sin()))
        }).collect()
    }

    #[test]
    fn flor_de_punta_a_punta() {
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(100, 100), Q64::de_fraccion(1, 5)).unwrap();
        let mut a = vec![Q64::CERO; r.celdas()];
        let mut d = vec![0i64; r.celdas()];
        let mut t = vec![0i64; largo_trabajo(r.nx.max(r.ny))];
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        let domo = |h: i64, mezcla| FormaRelieve { forma: Forma::Domo, altura: Q64::de_entero(h), base: Q64::CERO, mezcla };
        // El aro: plano de 4 restándole el agujero de adentro.
        tabla.aplicar(&circulo((50.0, 50.0), 45.0, 180), &FormaRelieve { forma: Forma::Plano, altura: Q64::de_entero(4), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
        tabla.aplicar(&circulo((50.0, 50.0), 40.0, 180), &FormaRelieve { forma: Forma::Plano, altura: Q64::de_entero(4), base: Q64::CERO, mezcla: Mezcla::Restar }).unwrap();
        // Seis pétalos (elipses) en domo y el centro más alto.
        for p in 0..6 {
            let ang = p as f64 * std::f64::consts::TAU / 6.0;
            let q = |v: f64| Q64((v * 18_446_744_073_709_551_616.0) as i128);
            let petalo: Vec<Punto2> = (0..72).map(|k| {
                let s = k as f64 * std::f64::consts::TAU / 72.0;
                let (u, v) = (22.0 + 14.0 * s.cos(), 7.0 * s.sin());
                Punto2::new(q(50.0 + u * ang.cos() - v * ang.sin()), q(50.0 + u * ang.sin() + v * ang.cos()))
            }).collect();
            tabla.aplicar(&petalo, &domo(5, Mezcla::Mayor)).unwrap();
        }
        tabla.aplicar(&circulo((50.0, 50.0), 9.0, 90), &domo(7, Mezcla::Mayor)).unwrap();
        let (hi, lo) = tabla.extremos();
        assert!(hi > Q64::de_fraccion(69, 10) && hi <= Q64::de_entero(7) && lo < Q64::de_fraccion(1, 2), "{lo:?}");
        // La fresa de bola de 3 mm y las pasadas.
        let fresa = Fresa { punta: Punta::Bola, radio: Q64::de_fraccion(3, 2) };
        let mut huella = vec![Q64::CERO; largo_huella(fresa.radio_celdas(r.paso))];
        let mut z = vec![Q64::CERO; r.celdas()];
        let reloj = std::time::Instant::now();
        adonde_baja(&tabla, &fresa, Direccion::X, &mut huella, &mut z).unwrap();
        std::eprintln!("adónde baja la fresa, 500×500 con bola de 3: {:?}", reloj.elapsed());
        for k in 0..r.celdas() {
            assert!(z[k] >= tabla.alturas()[k]);
        }
        let filas = Filas::con_paso(&r, Direccion::X, Q64::de_fraccion(3, 10));
        let mut puntos = 0usize;
        let mut cortes = 0usize;
        let n = acabado(&r, &z, &filas, |m| { puntos += 1; cortes += usize::from(matches!(m, Mov::Cortar(..))); }).unwrap();
        assert!(cortes > 0 && (n as usize) < r.celdas() / filas.cada, "los rectos no se escriben: {n}");
        let niveles = desbaste(&r, &z, &Filas::con_paso(&r, Direccion::X, Q64::de_entero(2)), Q64::de_entero(8), Q64::de_entero(2), Q64::MEDIO, |_| ()).unwrap();
        assert_eq!(niveles, 4, "de 8 a ½: 6, 4, 2 y ½");
        std::eprintln!("acabado: {n} puntos en {} filas", r.ny.div_ceil(filas.cada));
    }
}
