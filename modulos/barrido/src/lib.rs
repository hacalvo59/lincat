//! **Ensayo: la pieza como imagen.** No hay figuras ni nombres: hay una imagen y sus capas.
//!
//! - **La luz:** cada punto vale 0 (nada) o 1 («pasá por acá»: por ahí pasa el centro de la
//!   herramienta).
//! - **La profundidad:** cada punto, cuánto se entra, en micras. La imagen sola no lo sabe.
//! - **El barrido:** fila por fila, como el televisor. El salto entre filas es del barrido, no de
//!   la imagen. El borde de la luz no se barre: se sigue, de vecino en vecino. Cada paso en Z proyecta la misma imagen otra vez; cada punto se compara con su tope
//!   y, cuando llega, se apaga. La última bajada, más corta, sale sola.
//! - **El decodificador:** pasa lo leído a código G, solo al final, para ver el resultado.
//!
//! Cada fila del barrido es paralela al eje X del CNC. A lo largo de la fila, el gris (la
//! profundidad) es la presión en Z: si cambia, la Z cambia sin levantar.
#![no_std]

use motor::q64::Q64;

/// La imagen y sus capas. Los arreglos los da quien llama: `ancho × alto` puntos, fila por fila.
pub struct Imagen<'a> {
    pub ancho: usize,
    pub alto: usize,
    /// El lado de cada punto, en micras.
    pub grano: u32,
    /// La capa de luz: 0 o 1.
    pub luz: &'a [u8],
    /// La capa de profundidad: micras debajo de la cara.
    pub hondo: &'a [u32],
}

/// Cómo barre: cada cuántas filas lee y cuánto baja cada paso (micras; 0 = de una).
#[derive(Copy, Clone)]
pub struct Barrido {
    pub cada_filas: usize,
    pub paso: u32,
}

/// Lo que lee el barrido. En las filas (paralelas al eje X del CNC): dónde entra la luz, dónde
/// cambia el gris (la presión en Z) y dónde se acaba. En el borde: los puntos donde el camino dobla.
/// `x`, `y` en puntos, `z` en micras.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lectura {
    Entra { y: usize, x: usize, z: u32 },
    Cambia { x: usize, z: u32 },
    Sale { x: usize },
    /// Por el borde: hasta este punto, derecho.
    Sigue { x: usize, y: usize, z: u32 },
    /// Termina el borde: arriba.
    Sube,
}

/// Las ocho direcciones a los vecinos: primero las derechas, después las diagonales.
const VECINOS: [(isize, isize); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];

/// Barre la imagen y entrega lo que lee. Devuelve cuántas veces entró la luz.
///
/// En cada paso en Z: primero **el adentro**, fila por fila cada `cada_filas` (sin los puntos del
/// borde); después **el borde**, los puntos con luz que tocan la sombra, seguido de vecino en
/// vecino (prefiere seguir derecho). `visto` (un lugar por punto, lo da quien llama) marca lo que
/// el borde ya pasó.
pub fn barrer(im: &Imagen, b: Barrido, visto: &mut [u8], mut f: impl FnMut(Lectura)) -> Result<u32, &'static str> {
    let (w, h) = (im.ancho, im.alto);
    let n = w * h;
    if im.luz.len() < n || im.hondo.len() < n || visto.len() < n {
        return Err("las capas son más chicas que la imagen");
    }
    if b.cada_filas == 0 || im.grano == 0 {
        return Err("el barrido necesita su salto de filas y la imagen su grano");
    }
    let mas_hondo = (0..n).filter(|&i| im.luz[i] == 1).map(|i| im.hondo[i]).max().unwrap_or(0);
    let pasos = if b.paso == 0 { 1 } else { mas_hondo.div_ceil(b.paso).max(1) };
    let mut entradas = 0;
    for k in 0..pasos {
        // Lo que este paso ve: lo encendido que todavía no llegó a su tope, a lo que dé el paso o
        // al tope (lo que sea menos).
        let z_de = |x: usize, y: usize| -> Option<u32> {
            let i = y * w + x;
            let hasta = if b.paso == 0 { im.hondo[i] } else { im.hondo[i].min((k + 1) * b.paso) };
            (im.luz[i] == 1 && im.hondo[i] > k * b.paso).then_some(hasta)
        };
        // Un punto del borde: con luz, y en la orilla de la imagen o con un vecino derecho en sombra.
        let borde = |x: usize, y: usize| -> Option<u32> {
            let z = z_de(x, y)?;
            let orilla = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            (orilla || z_de(x - 1, y).is_none() || z_de(x + 1, y).is_none() || z_de(x, y - 1).is_none() || z_de(x, y + 1).is_none()).then_some(z)
        };
        // El adentro.
        for y in (0..h).step_by(b.cada_filas) {
            let mut antes: Option<u32> = None;
            for x in 0..w {
                let ahora = if borde(x, y).is_some() { None } else { z_de(x, y) };
                match (antes, ahora) {
                    (None, Some(z)) => {
                        f(Lectura::Entra { y, x, z });
                        entradas += 1;
                    }
                    (Some(a), Some(z)) if a != z => f(Lectura::Cambia { x, z }),
                    (Some(_), None) => f(Lectura::Sale { x: x - 1 }),
                    _ => {}
                }
                antes = ahora;
            }
            if antes.is_some() {
                f(Lectura::Sale { x: w - 1 });
            }
        }
        // El borde.
        visto[..n].fill(0);
        for y0 in 0..h {
            for x0 in 0..w {
                let Some(z0) = borde(x0, y0).filter(|_| visto[y0 * w + x0] == 0) else { continue };
                visto[y0 * w + x0] = 1;
                f(Lectura::Entra { y: y0, x: x0, z: z0 });
                entradas += 1;
                // Hacia dónde va: el vecino y cuánto cambia la Z en cada punto.
                let (mut x, mut y, mut z, mut dir, mut dz) = (x0, y0, z0, 0usize, 0i64);
                let mut pasos_borde = 0;
                loop {
                    let mut siguiente = None;
                    for d in core::iter::once(dir).chain(0..8) {
                        let (dx, dy) = VECINOS[d];
                        let (nx, ny) = (x as isize + dx, y as isize + dy);
                        if nx < 0 || ny < 0 || nx as usize >= w || ny as usize >= h {
                            continue;
                        }
                        let (nx, ny) = (nx as usize, ny as usize);
                        if visto[ny * w + nx] == 0 {
                            if let Some(nz) = borde(nx, ny) {
                                siguiente = Some((d, nx, ny, nz));
                                break;
                            }
                        }
                    }
                    let Some((d, nx, ny, nz)) = siguiente else { break };
                    // Dobla (en el plano o en Z): hasta acá, derecho. Una rampa pareja es un solo tramo.
                    let ndz = nz as i64 - z as i64;
                    if pasos_borde > 0 && (d != dir || ndz != dz) {
                        f(Lectura::Sigue { x, y, z });
                    }
                    visto[ny * w + nx] = 1;
                    (x, y, z, dir, dz) = (nx, ny, nz, d, ndz);
                    pasos_borde += 1;
                }
                if pasos_borde > 0 {
                    f(Lectura::Sigue { x, y, z });
                    // Si quedó al lado de donde empezó, cierra la vuelta.
                    if x.abs_diff(x0) <= 1 && y.abs_diff(y0) <= 1 {
                        f(Lectura::Sigue { x: x0, y: y0, z: z0 });
                    }
                }
                f(Lectura::Sube);
            }
        }
    }
    Ok(entradas)
}

/// El decodificador: lo leído, en código G (mm). Entra: arriba, al punto, baja. Cambia: sigue
/// hasta el punto de antes a su Z y pasa al nuevo con la Z nueva, sin levantar. Sale: sigue hasta
/// el último y sube.
pub struct Decodificador<F: FnMut(&[u8])> {
    pub salida: F,
    pub grano: u32,
    pub z_seguro: Q64,
    pub avance: Q64,
    pub avance_z: Q64,
    /// Dónde quedó: fila, punto y su Z (micras).
    pub donde: (usize, usize, u32),
}

impl<F: FnMut(&[u8])> Decodificador<F> {
    pub fn nuevo(salida: F, grano: u32, z_seguro: Q64, avance: Q64, avance_z: Q64) -> Self {
        Self { salida, grano, z_seguro, avance, avance_z, donde: (0, 0, 0) }
    }

    pub fn leer(&mut self, l: Lectura) {
        let g = self.grano as i64;
        let mm = move |puntos: usize| Q64::de_fraccion(puntos as i64 * g, 1000);
        let zz = |um: u32| -Q64::de_fraccion(um as i64, 1000);
        let (zs, f, fz) = (self.z_seguro, self.avance, self.avance_z);
        let x_ya = self.donde.1;
        match l {
            Lectura::Entra { y, x, z } => {
                self.linea(&[("G0 Z", zs)]);
                self.linea(&[("G0 X", mm(x)), (" Y", mm(y))]);
                self.linea(&[("G1 Z", zz(z)), (" F", fz)]);
                self.donde = (y, x, z);
            }
            Lectura::Cambia { x, z } => {
                if x - 1 > x_ya {
                    self.linea(&[("G1 X", mm(x - 1)), (" F", f)]);
                }
                self.linea(&[("G1 X", mm(x)), (" Z", zz(z)), (" F", f)]);
                self.donde.1 = x;
                self.donde.2 = z;
            }
            Lectura::Sigue { x, y, z } => {
                self.linea(&[("G1 X", mm(x)), (" Y", mm(y)), (" Z", zz(z)), (" F", f)]);
                self.donde = (y, x, z);
            }
            Lectura::Sube => self.linea(&[("G0 Z", zs)]),
            Lectura::Sale { x } => {
                if x > x_ya {
                    self.linea(&[("G1 X", mm(x)), (" F", f)]);
                }
                self.linea(&[("G0 Z", zs)]);
            }
        }
    }

    fn linea(&mut self, partes: &[(&str, Q64)]) {
        let mut l = [0u8; 128];
        let mut n = 0;
        for (texto, v) in partes {
            let mut b = [0u8; 48];
            for s in [*texto, v.escribir_corto(3, &mut b)] {
                l[n..n + s.len()].copy_from_slice(s.as_bytes());
                n += s.len();
            }
        }
        l[n] = b'\n';
        (self.salida)(&l[..n + 1]);
    }
}

pub mod memoria;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_memoria;
