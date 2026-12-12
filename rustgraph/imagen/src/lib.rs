//! rustgraph-imagen: decodificador PNG propio (sin dependencias, sin alloc) y
//! dibujo de imágenes con transparencia y escalado.
//!
//! - PNG: tipos de color gris, RGB, paleta (con tRNS), gris+alfa y RGBA, de
//!   1 a 16 bits; los cinco filtros; CRC comprobado. DEFLATE propio (bloques
//!   sin comprimir, Huffman fijo y dinámico). No soporta entrelazado (Adam7).
//! - La app da los buffers: `trabajo` (datos descomprimidos) y `salida`
//!   (píxeles 0xAARRGGBB). `Info::tamano_trabajo()` dice cuánto hace falta.
#![no_std]

use motor::Rect;
use rustgraph_render::{Rgb, Surface};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorPng {
    /// No empieza con la firma PNG.
    Firma,
    /// Se corta antes de tiempo.
    Truncado,
    /// Un chunk tiene el CRC mal.
    Crc,
    /// Falta IHDR, PLTE (con paleta) o IDAT.
    Estructura,
    NoSoportado(&'static str),
    /// Datos comprimidos inválidos.
    Deflate,
    /// Los datos no coinciden con el tamaño de la imagen.
    Datos,
    /// Un buffer de la app es chico: hace falta `necesario`.
    BufferChico { necesario: usize },
}

/// Datos de la cabecera.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub ancho: u32,
    pub alto: u32,
    /// 0 gris, 2 RGB, 3 paleta, 4 gris+alfa, 6 RGBA.
    pub tipo_color: u8,
    pub profundidad: u8,
}

impl Info {
    fn canales(&self) -> usize {
        match self.tipo_color {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            _ => 4,
        }
    }

    /// Bytes por fila de datos (sin el byte de filtro).
    fn bytes_fila(&self) -> usize {
        (self.ancho as usize * self.canales() * self.profundidad as usize).div_ceil(8)
    }

    /// Bytes por píxel completo para los filtros (mínimo 1).
    fn bpp(&self) -> usize {
        (self.canales() * self.profundidad as usize).div_ceil(8).max(1)
    }

    /// Tamaño del buffer `trabajo` para `decodificar`.
    pub fn tamano_trabajo(&self) -> usize {
        self.alto as usize * (1 + self.bytes_fila())
    }

    /// Píxeles de la imagen (tamaño de `salida`).
    pub fn pixeles(&self) -> usize {
        self.ancho as usize * self.alto as usize
    }
}

// ── CRC-32 ───────────────────────────────────────────────────────────

const TABLA_CRC: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

fn crc32(partes: &[&[u8]]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for p in partes {
        for &b in *p {
            c = TABLA_CRC[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    c ^ 0xFFFF_FFFF
}

// ── Chunks ───────────────────────────────────────────────────────────

const FIRMA: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Recorre los chunks: (tipo, datos). Comprueba el CRC.
struct Chunks<'a> {
    png: &'a [u8],
    pos: usize,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Result<([u8; 4], &'a [u8]), ErrorPng>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.png.len() {
            return None;
        }
        let p = self.pos;
        if p + 12 > self.png.len() {
            self.pos = self.png.len();
            return Some(Err(ErrorPng::Truncado));
        }
        let largo = u32::from_be_bytes([self.png[p], self.png[p + 1], self.png[p + 2], self.png[p + 3]]) as usize;
        let tipo = [self.png[p + 4], self.png[p + 5], self.png[p + 6], self.png[p + 7]];
        if largo > self.png.len() - p - 12 {
            self.pos = self.png.len();
            return Some(Err(ErrorPng::Truncado));
        }
        let datos = &self.png[p + 8..p + 8 + largo];
        let crc = u32::from_be_bytes([self.png[p + 8 + largo], self.png[p + 9 + largo], self.png[p + 10 + largo], self.png[p + 11 + largo]]);
        self.pos = p + 12 + largo;
        if crc32(&[&tipo, datos]) != crc {
            return Some(Err(ErrorPng::Crc));
        }
        Some(Ok((tipo, datos)))
    }
}

fn chunks(png: &[u8]) -> Result<Chunks<'_>, ErrorPng> {
    if png.len() < 8 || png[..8] != FIRMA {
        return Err(ErrorPng::Firma);
    }
    Ok(Chunks { png, pos: 8 })
}

/// Lee la cabecera.
pub fn info(png: &[u8]) -> Result<Info, ErrorPng> {
    let (tipo, d) = chunks(png)?.next().ok_or(ErrorPng::Estructura)??;
    if &tipo != b"IHDR" || d.len() != 13 {
        return Err(ErrorPng::Estructura);
    }
    let i = Info {
        ancho: u32::from_be_bytes([d[0], d[1], d[2], d[3]]),
        alto: u32::from_be_bytes([d[4], d[5], d[6], d[7]]),
        profundidad: d[8],
        tipo_color: d[9],
    };
    let valida = match i.tipo_color {
        0 => matches!(i.profundidad, 1 | 2 | 4 | 8 | 16),
        3 => matches!(i.profundidad, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(i.profundidad, 8 | 16),
        _ => false,
    };
    if !valida || i.ancho == 0 || i.alto == 0 {
        return Err(ErrorPng::NoSoportado("tipo de color o profundidad"));
    }
    if d[10] != 0 || d[11] != 0 {
        return Err(ErrorPng::NoSoportado("método de compresión o filtro"));
    }
    if d[12] != 0 {
        return Err(ErrorPng::NoSoportado("entrelazado (Adam7)"));
    }
    Ok(i)
}

// ── Lectura de bits a través de los IDAT ─────────────────────────────

struct Bits<'a> {
    chunks: Chunks<'a>,
    actual: &'a [u8],
    pos: usize,
    acumulado: u32,
    n: u32,
}

impl<'a> Bits<'a> {
    fn byte(&mut self) -> Result<u8, ErrorPng> {
        while self.pos >= self.actual.len() {
            match self.chunks.next() {
                Some(Ok((t, d))) if &t == b"IDAT" => {
                    self.actual = d;
                    self.pos = 0;
                }
                Some(Ok(_)) => continue,
                Some(Err(e)) => return Err(e),
                None => return Err(ErrorPng::Truncado),
            }
        }
        self.pos += 1;
        Ok(self.actual[self.pos - 1])
    }

    fn bits(&mut self, cuantos: u32) -> Result<u32, ErrorPng> {
        while self.n < cuantos {
            self.acumulado |= (self.byte()? as u32) << self.n;
            self.n += 8;
        }
        let v = self.acumulado & ((1u64 << cuantos) - 1) as u32;
        self.acumulado >>= cuantos;
        self.n -= cuantos;
        Ok(v)
    }

    fn alinear(&mut self) {
        self.acumulado = 0;
        self.n = 0;
    }
}

// ── DEFLATE (método de puff.c: Huffman canónico por cuentas) ─────────

const MAX_BITS: usize = 15;

struct Huffman {
    cuenta: [u16; MAX_BITS + 1],
    simbolo: [u16; 288],
}

impl Huffman {
    fn de_largos(largos: &[u8]) -> Result<Huffman, ErrorPng> {
        let mut h = Huffman { cuenta: [0; MAX_BITS + 1], simbolo: [0; 288] };
        for &l in largos {
            h.cuenta[l as usize] += 1;
        }
        // Código sobresuscripto = inválido (incompleto se permite, como zlib).
        let mut libres: i32 = 1;
        for l in 1..=MAX_BITS {
            libres = (libres << 1) - h.cuenta[l] as i32;
            if libres < 0 {
                return Err(ErrorPng::Deflate);
            }
        }
        let mut desde = [0u16; MAX_BITS + 2];
        for l in 1..=MAX_BITS {
            desde[l + 1] = desde[l] + h.cuenta[l];
        }
        for (s, &l) in largos.iter().enumerate() {
            if l != 0 {
                h.simbolo[desde[l as usize] as usize] = s as u16;
                desde[l as usize] += 1;
            }
        }
        Ok(h)
    }

    fn decodificar(&self, b: &mut Bits) -> Result<u16, ErrorPng> {
        let (mut codigo, mut primero, mut indice) = (0i32, 0i32, 0i32);
        for l in 1..=MAX_BITS {
            codigo |= b.bits(1)? as i32;
            let c = self.cuenta[l] as i32;
            if codigo - c < primero {
                return Ok(self.simbolo[(indice + (codigo - primero)) as usize]);
            }
            indice += c;
            primero = (primero + c) << 1;
            codigo <<= 1;
        }
        Err(ErrorPng::Deflate)
    }
}

const BASE_LARGO: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const EXTRA_LARGO: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const BASE_DIST: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const EXTRA_DIST: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn bloque(b: &mut Bits, lit: &Huffman, dist: &Huffman, out: &mut [u8], n: &mut usize) -> Result<(), ErrorPng> {
    loop {
        let s = lit.decodificar(b)? as usize;
        if s < 256 {
            if *n >= out.len() {
                return Err(ErrorPng::Datos);
            }
            out[*n] = s as u8;
            *n += 1;
        } else if s == 256 {
            return Ok(());
        } else {
            let i = s - 257;
            if i >= 29 {
                return Err(ErrorPng::Deflate);
            }
            let largo = BASE_LARGO[i] as usize + b.bits(EXTRA_LARGO[i] as u32)? as usize;
            let d = dist.decodificar(b)? as usize;
            if d >= 30 {
                return Err(ErrorPng::Deflate);
            }
            let distancia = BASE_DIST[d] as usize + b.bits(EXTRA_DIST[d] as u32)? as usize;
            if distancia > *n || *n + largo > out.len() {
                return Err(ErrorPng::Datos);
            }
            for k in 0..largo {
                out[*n + k] = out[*n + k - distancia];
            }
            *n += largo;
        }
    }
}

/// Descomprime el flujo zlib de los IDAT en `out`. Devuelve los bytes escritos.
fn inflar(b: &mut Bits, out: &mut [u8]) -> Result<usize, ErrorPng> {
    let cmf = b.bits(8)?;
    let flg = b.bits(8)?;
    if cmf & 0x0F != 8 || (cmf * 256 + flg) % 31 != 0 || flg & 0x20 != 0 {
        return Err(ErrorPng::Deflate);
    }
    let mut n = 0;
    loop {
        let ultimo = b.bits(1)?;
        match b.bits(2)? {
            0 => {
                b.alinear();
                let largo = b.bits(16)? as usize;
                let complemento = b.bits(16)? as usize;
                if largo != !complemento & 0xFFFF {
                    return Err(ErrorPng::Deflate);
                }
                if n + largo > out.len() {
                    return Err(ErrorPng::Datos);
                }
                for _ in 0..largo {
                    out[n] = b.byte()?;
                    n += 1;
                }
            }
            1 => {
                let mut largos = [0u8; 288];
                for (i, l) in largos.iter_mut().enumerate() {
                    *l = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let lit = Huffman::de_largos(&largos)?;
                let dist = Huffman::de_largos(&[5u8; 30])?;
                bloque(b, &lit, &dist, out, &mut n)?;
            }
            2 => {
                let nlit = b.bits(5)? as usize + 257;
                let ndist = b.bits(5)? as usize + 1;
                let ncod = b.bits(4)? as usize + 4;
                if nlit > 286 || ndist > 30 {
                    return Err(ErrorPng::Deflate);
                }
                const ORDEN: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut largos_cod = [0u8; 19];
                for &o in ORDEN.iter().take(ncod) {
                    largos_cod[o] = b.bits(3)? as u8;
                }
                let cod = Huffman::de_largos(&largos_cod)?;
                let mut largos = [0u8; 316];
                let mut i = 0;
                while i < nlit + ndist {
                    let s = cod.decodificar(b)?;
                    let (valor, veces) = match s {
                        0..=15 => (s as u8, 1),
                        16 => {
                            if i == 0 {
                                return Err(ErrorPng::Deflate);
                            }
                            (largos[i - 1], 3 + b.bits(2)? as usize)
                        }
                        17 => (0, 3 + b.bits(3)? as usize),
                        _ => (0, 11 + b.bits(7)? as usize),
                    };
                    if i + veces > nlit + ndist {
                        return Err(ErrorPng::Deflate);
                    }
                    for _ in 0..veces {
                        largos[i] = valor;
                        i += 1;
                    }
                }
                let lit = Huffman::de_largos(&largos[..nlit])?;
                let dist = Huffman::de_largos(&largos[nlit..nlit + ndist])?;
                bloque(b, &lit, &dist, out, &mut n)?;
            }
            _ => return Err(ErrorPng::Deflate),
        }
        if ultimo == 1 {
            return Ok(n);
        }
    }
}

// ── Decodificación ───────────────────────────────────────────────────

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

/// Decodifica el PNG. `trabajo` ≥ `Info::tamano_trabajo()`, `salida` ≥
/// `Info::pixeles()`. Los píxeles salen como 0xAARRGGBB (fila por fila).
pub fn decodificar(png: &[u8], trabajo: &mut [u8], salida: &mut [u32]) -> Result<Info, ErrorPng> {
    let inf = info(png)?;
    if trabajo.len() < inf.tamano_trabajo() {
        return Err(ErrorPng::BufferChico { necesario: inf.tamano_trabajo() });
    }
    if salida.len() < inf.pixeles() {
        return Err(ErrorPng::BufferChico { necesario: inf.pixeles() });
    }
    // Paleta y transparencia.
    let mut paleta = [0xFF00_0000u32; 256];
    let mut hay_paleta = false;
    let mut clave_gris: Option<u16> = None;
    let mut clave_rgb: Option<(u16, u16, u16)> = None;
    for c in chunks(png)? {
        let (t, d) = c?;
        match &t {
            b"PLTE" => {
                for (i, rgb) in d.chunks_exact(3).take(256).enumerate() {
                    paleta[i] = 0xFF00_0000 | (rgb[0] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[2] as u32;
                }
                hay_paleta = true;
            }
            b"tRNS" => match inf.tipo_color {
                3 => {
                    for (i, &a) in d.iter().take(256).enumerate() {
                        paleta[i] = (paleta[i] & 0x00FF_FFFF) | (a as u32) << 24;
                    }
                }
                0 if d.len() >= 2 => clave_gris = Some(u16::from_be_bytes([d[0], d[1]])),
                2 if d.len() >= 6 => {
                    clave_rgb = Some((u16::from_be_bytes([d[0], d[1]]), u16::from_be_bytes([d[2], d[3]]), u16::from_be_bytes([d[4], d[5]])))
                }
                _ => {}
            },
            b"IEND" => break,
            _ => {}
        }
    }
    if inf.tipo_color == 3 && !hay_paleta {
        return Err(ErrorPng::Estructura);
    }

    // Descomprimir.
    let mut c = chunks(png)?;
    let mut b = Bits { chunks: Chunks { png, pos: c.pos }, actual: &[], pos: 0, acumulado: 0, n: 0 };
    let _ = c.next();
    let total = inf.tamano_trabajo();
    let n = inflar(&mut b, &mut trabajo[..total])?;
    if n != total {
        return Err(ErrorPng::Datos);
    }

    // Quitar filtros (en el lugar).
    let fila = inf.bytes_fila();
    let bpp = inf.bpp();
    for y in 0..inf.alto as usize {
        let ini = y * (fila + 1);
        let filtro = trabajo[ini];
        for x in 0..fila {
            let i = ini + 1 + x;
            let a = if x >= bpp { trabajo[i - bpp] } else { 0 };
            let up = if y > 0 { trabajo[i - fila - 1] } else { 0 };
            let c = if y > 0 && x >= bpp { trabajo[i - fila - 1 - bpp] } else { 0 };
            trabajo[i] = trabajo[i].wrapping_add(match filtro {
                0 => 0,
                1 => a,
                2 => up,
                3 => ((a as u16 + up as u16) / 2) as u8,
                4 => paeth(a, up, c),
                _ => return Err(ErrorPng::Datos),
            });
        }
    }

    // A píxeles 0xAARRGGBB.
    let prof = inf.profundidad as usize;
    for y in 0..inf.alto as usize {
        let datos = &trabajo[y * (fila + 1) + 1..(y + 1) * (fila + 1)];
        for x in 0..inf.ancho as usize {
            // Muestra n.º k de la fila (con su profundidad), en 16 bits.
            let muestra = |k: usize| -> u16 {
                match prof {
                    16 => u16::from_be_bytes([datos[2 * k], datos[2 * k + 1]]),
                    8 => datos[k] as u16,
                    _ => {
                        let bit = k * prof;
                        ((datos[bit / 8] >> (8 - prof - bit % 8)) & ((1 << prof) - 1) as u8) as u16
                    }
                }
            };
            let a8 = |v: u16| -> u32 {
                match prof {
                    16 => (v >> 8) as u32,
                    8 => v as u32,
                    _ => (v as u32 * 255) / ((1 << prof) - 1),
                }
            };
            let px = match inf.tipo_color {
                0 => {
                    let v = muestra(x);
                    let g = a8(v);
                    let a = if clave_gris == Some(v) { 0 } else { 255 };
                    a << 24 | g << 16 | g << 8 | g
                }
                2 => {
                    let (r, g, bl) = (muestra(3 * x), muestra(3 * x + 1), muestra(3 * x + 2));
                    let a = if clave_rgb == Some((r, g, bl)) { 0 } else { 255 };
                    a << 24 | a8(r) << 16 | a8(g) << 8 | a8(bl)
                }
                3 => paleta[muestra(x) as usize],
                4 => {
                    let g = a8(muestra(2 * x));
                    a8(muestra(2 * x + 1)) << 24 | g << 16 | g << 8 | g
                }
                _ => a8(muestra(4 * x + 3)) << 24 | a8(muestra(4 * x)) << 16 | a8(muestra(4 * x + 1)) << 8 | a8(muestra(4 * x + 2)),
            };
            salida[y * inf.ancho as usize + x] = px;
        }
    }
    Ok(inf)
}

// ── Dibujo ───────────────────────────────────────────────────────────

/// Dibuja una imagen 0xAARRGGBB de `ancho`×`alto` escalada para entrar en
/// `destino` (conserva la proporción, centrada). Promedia los píxeles que caen
/// en cada píxel de destino (sin escalones al achicar) y mezcla con el fondo
/// según la transparencia. Devuelve el rect donde quedó.
pub fn dibujar_ajustada(s: &Surface, pixeles: &[u32], ancho: u32, alto: u32, destino: Rect) -> Rect {
    if ancho == 0 || alto == 0 || destino.is_empty() || pixeles.len() < (ancho * alto) as usize {
        return Rect::new(destino.x, destino.y, 0, 0);
    }
    // Escala = min(dw/ancho, dh/alto), sin agrandar más de 1:1 si no hace falta.
    let (dw, dh) = (destino.w as u64, destino.h as u64);
    let (w, h) = if dw * alto as u64 <= dh * ancho as u64 {
        (dw, (dw * alto as u64 / ancho as u64).max(1))
    } else {
        ((dh * ancho as u64 / alto as u64).max(1), dh)
    };
    let r = Rect::new(destino.x + ((dw - w) / 2) as i32, destino.y + ((dh - h) / 2) as i32, w as u32, h as u32);
    let visible = match r.intersect(&s.bounds()) {
        Some(v) => v,
        None => return r,
    };
    for dy in (visible.y - r.y) as u64..(visible.bottom() - r.y as i64) as u64 {
        let sy0 = dy * alto as u64 / h;
        let sy1 = ((dy + 1) * alto as u64).div_ceil(h).max(sy0 + 1).min(alto as u64);
        for dx in (visible.x - r.x) as u64..(visible.right() - r.x as i64) as u64 {
            let sx0 = dx * ancho as u64 / w;
            let sx1 = ((dx + 1) * ancho as u64).div_ceil(w).max(sx0 + 1).min(ancho as u64);
            // Promedio con alfa premultiplicado.
            let (mut ra, mut ga, mut ba, mut aa, mut cuenta) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = pixeles[(sy * ancho as u64 + sx) as usize];
                    let a = (p >> 24) as u64;
                    ra += ((p >> 16) & 0xFF) as u64 * a;
                    ga += ((p >> 8) & 0xFF) as u64 * a;
                    ba += (p & 0xFF) as u64 * a;
                    aa += a;
                    cuenta += 1;
                }
            }
            if aa == 0 {
                continue;
            }
            let color = Rgb::new((ra / aa) as u8, (ga / aa) as u8, (ba / aa) as u8);
            let alfa = (aa / cuenta) as u8;
            s.blend_pixel(r.x + dx as i32, r.y + dy as i32, color, alfa);
        }
    }
    r
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn decodificar_todo(png: &[u8]) -> (Info, Vec<u32>) {
        let i = info(png).unwrap();
        let mut t = vec![0u8; i.tamano_trabajo()];
        let mut s = vec![0u32; i.pixeles()];
        decodificar(png, &mut t, &mut s).unwrap();
        (i, s)
    }

    fn referencia(bytes: &[u8]) -> Vec<u32> {
        bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }

    #[test]
    fn tipos_de_color_y_filtros_comprimidos() {
        for (png, refe) in [
            (&include_bytes!("../datos/rgb8.png")[..], &include_bytes!("../datos/rgb8.ref")[..]),
            (include_bytes!("../datos/rgba8.png"), include_bytes!("../datos/rgba8.ref")),
            (include_bytes!("../datos/gris8.png"), include_bytes!("../datos/gris8.ref")),
            (include_bytes!("../datos/paleta2.png"), include_bytes!("../datos/paleta2.ref")),
            (include_bytes!("../datos/sin_comprimir.png"), include_bytes!("../datos/rgb8.ref")),
        ] {
            let (i, px) = decodificar_todo(png);
            assert_eq!((i.ancho, i.alto), (37, 23));
            assert!(px == referencia(refe), "difiere: tipo {} prof {}", i.tipo_color, i.profundidad);
        }
    }

    #[test]
    fn imagen_grande_huffman_dinamico() {
        let (i, px) = decodificar_todo(include_bytes!("../datos/grande.png"));
        assert_eq!((i.ancho, i.alto), (300, 200));
        for y in 0..200u32 {
            for x in 0..300u32 {
                let (r, g, b) = ((x / 10 * 30) % 256, (y / 10 * 40) % 256, ((x + y) / 7 * 20) % 256);
                assert_eq!(px[(y * 300 + x) as usize], 0xFF00_0000 | r << 16 | g << 8 | b, "({x},{y})");
            }
        }
    }

    #[test]
    fn png_del_codificador_del_repo() {
        // Lo que escribe `rustgraph-png` (bloques sin comprimir) se lee igual.
        let dir = std::env::temp_dir().join(std::format!("rg-imagen-{}.png", std::process::id()));
        let pix: Vec<u32> = (0..12 * 7u32).map(|i| i.wrapping_mul(2654435761) & 0xFF_FFFF).collect();
        rustgraph_png::guardar_png(dir.to_str().unwrap(), 12, 7, &pix).unwrap();
        let bytes = std::fs::read(&dir).unwrap();
        let _ = std::fs::remove_file(&dir);
        let (_, px) = decodificar_todo(&bytes);
        assert!(px.iter().zip(&pix).all(|(a, b)| *a == 0xFF00_0000 | b));
    }

    #[test]
    fn errores() {
        let png = include_bytes!("../datos/rgb8.png");
        assert_eq!(info(b"no es png"), Err(ErrorPng::Firma));
        let mut roto = png.to_vec();
        roto[40] ^= 0x55; // dentro del primer IDAT: CRC mal
        let i = info(png).unwrap();
        let mut t = vec![0u8; i.tamano_trabajo()];
        let mut s = vec![0u32; i.pixeles()];
        assert_eq!(decodificar(&roto, &mut t, &mut s), Err(ErrorPng::Crc));
        assert_eq!(decodificar(&png[..png.len() - 30], &mut t, &mut s).unwrap_err(), ErrorPng::Truncado);
        let mut chico = vec![0u8; 10];
        assert_eq!(decodificar(png, &mut chico, &mut s), Err(ErrorPng::BufferChico { necesario: i.tamano_trabajo() }));
    }

    #[test]
    fn dibujo_ajustado_con_transparencia() {
        // 4×2: mitad izquierda roja opaca, derecha transparente.
        let px = [0xFFFF0000u32, 0xFFFF0000, 0x00000000, 0x00000000, 0xFFFF0000, 0xFFFF0000, 0x00000000, 0x00000000];
        let (w, h) = (20u32, 20u32);
        let mut buf = vec![0x000000FFu32; (w * h) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let r = dibujar_ajustada(&s, &px, 4, 2, Rect::new(0, 0, 20, 20));
        assert_eq!(r, Rect::new(0, 5, 20, 10), "conserva la proporción 2:1, centrada");
        assert_eq!(buf[(10 * w + 2) as usize], 0xFF0000, "izquierda roja");
        assert_eq!(buf[(10 * w + 17) as usize], 0x0000FF, "derecha: se ve el fondo");
        assert_eq!(buf[(1 * w + 2) as usize], 0x0000FF, "fuera de la imagen no se toca");
    }
}
