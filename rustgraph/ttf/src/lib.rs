//! rustgraph-ttf: fuentes TrueType (`.ttf`), leídas y dibujadas sin floats.
//!
//! - **Leer** (este archivo): las tablas de la fuente (los contornos de cada letra, el mapa de
//!   caracteres, los avances). La fuente es la memoria que da la app (el archivo leído).
//! - **Rasterizar** (`raster.rs`): el contorno a una máscara de cobertura con bordes suaves. Todo
//!   en enteros: las coordenadas en 1/256 de píxel, con un solo redondeo al escalar.
//! - **Dibujar** (`letras.rs`): texto en una superficie, con una caché de letras en la memoria que
//!   da la app.
//!
//! Alcance: contornos `glyf` (simples y compuestos). Las fuentes con contornos CFF (`.otf`) se
//! rechazan con su error. RustGraph tiene su propia letra (`rustgraph-texto`); esto es para
//! quien necesite otra.
#![no_std]

mod letras;
mod raster;

pub use letras::{bytes_cache, Letras, CABECERA};
pub use raster::{Mascara, MAX_ARISTAS, MAX_LADO};

/// Puntos que puede tener una letra (sumando los componentes de una compuesta).
pub const MAX_PUNTOS: usize = 2048;
/// Contornos que puede tener una letra.
pub const MAX_CONTORNOS: usize = 256;
/// Cuántos niveles de letras compuestas se siguen.
const MAX_PROFUNDIDAD: u32 = 4;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorTtf {
    /// No es una fuente TrueType (o está cortada).
    NoEsTtf,
    /// Tiene contornos CFF (`.otf`), que no se leen.
    Cff,
    /// Falta una tabla necesaria.
    FaltaTabla([u8; 4]),
    /// La letra pasa de [`MAX_PUNTOS`] o [`MAX_CONTORNOS`].
    LetraGrande,
    /// La letra rasterizada pasa de la máscara o de [`MAX_ARISTAS`].
    SinLugar,
    /// Datos de una letra que no se entienden.
    LetraRota,
}

// Lecturas big-endian que nunca se salen (fuera, 0).
fn u8_en(d: &[u8], o: usize) -> u8 {
    d.get(o).copied().unwrap_or(0)
}
fn u16_en(d: &[u8], o: usize) -> u16 {
    ((u8_en(d, o) as u16) << 8) | u8_en(d, o + 1) as u16
}
fn i16_en(d: &[u8], o: usize) -> i16 {
    u16_en(d, o) as i16
}
fn u32_en(d: &[u8], o: usize) -> u32 {
    ((u16_en(d, o) as u32) << 16) | u16_en(d, o + 2) as u32
}

/// Los contornos de una letra, en unidades de la fuente (y hacia arriba).
pub struct Contornos {
    pub(crate) x: [i32; MAX_PUNTOS],
    pub(crate) y: [i32; MAX_PUNTOS],
    pub(crate) sobre: [bool; MAX_PUNTOS],
    pub(crate) n: usize,
    /// Índice del último punto de cada contorno.
    pub(crate) fines: [u16; MAX_CONTORNOS],
    pub(crate) nc: usize,
}

impl Contornos {
    pub const fn nuevos() -> Self {
        Self { x: [0; MAX_PUNTOS], y: [0; MAX_PUNTOS], sobre: [false; MAX_PUNTOS], n: 0, fines: [0; MAX_CONTORNOS], nc: 0 }
    }
}

/// Una transformación de componente: (a, b, c, d) en 1/16384 y el corrimiento.
#[derive(Copy, Clone)]
struct Transf {
    a: i64,
    b: i64,
    c: i64,
    d: i64,
    dx: i64,
    dy: i64,
}

const IDENTIDAD: Transf = Transf { a: 16384, b: 0, c: 0, d: 16384, dx: 0, dy: 0 };

impl Transf {
    fn aplicar(&self, x: i32, y: i32) -> (i32, i32) {
        let (x, y) = (x as i64, y as i64);
        let xr = (self.a * x + self.c * y + 8192).div_euclid(16384) + self.dx;
        let yr = (self.b * x + self.d * y + 8192).div_euclid(16384) + self.dy;
        (xr as i32, yr as i32)
    }
    /// Esta transformación después de `o` (la de afuera).
    fn dentro_de(&self, o: &Transf) -> Transf {
        let m = |p: i64, q: i64| (p * q + 8192).div_euclid(16384);
        let (dx, dy) = o.aplicar(self.dx as i32, self.dy as i32);
        Transf {
            a: m(o.a, self.a) + m(o.c, self.b),
            b: m(o.b, self.a) + m(o.d, self.b),
            c: m(o.a, self.c) + m(o.c, self.d),
            d: m(o.b, self.c) + m(o.d, self.d),
            dx: dx as i64,
            dy: dy as i64,
        }
    }
}

/// Una fuente TrueType leída.
#[derive(Copy, Clone, Debug)]
pub struct Ttf<'f> {
    d: &'f [u8],
    glyf: usize,
    loca: usize,
    hmtx: usize,
    cmap: usize,
    cmap_formato: u16,
    loca_largo: bool,
    n_metricas: u16,
    pub n_letras: u16,
    /// Unidades por eme.
    pub unidades: u16,
    pub ascendente: i16,
    pub descendente: i16,
    pub entre_lineas: i16,
}

impl<'f> Ttf<'f> {
    /// Lee las tablas de `datos` (el archivo `.ttf` entero).
    pub fn leer(datos: &'f [u8]) -> Result<Self, ErrorTtf> {
        let d = datos;
        if d.len() < 12 {
            return Err(ErrorTtf::NoEsTtf);
        }
        match u32_en(d, 0) {
            0x0001_0000 | 0x7472_7565 => {}
            0x4F54_544F => return Err(ErrorTtf::Cff),
            _ => return Err(ErrorTtf::NoEsTtf),
        }
        let n = u16_en(d, 4) as usize;
        let tabla = |tag: &[u8; 4]| -> Result<usize, ErrorTtf> {
            (0..n)
                .map(|i| 12 + 16 * i)
                .find(|&r| d.get(r..r + 4) == Some(&tag[..]))
                .map(|r| u32_en(d, r + 8) as usize)
                .filter(|&o| o < d.len())
                .ok_or(ErrorTtf::FaltaTabla(*tag))
        };
        let head = tabla(b"head")?;
        let maxp = tabla(b"maxp")?;
        let hhea = tabla(b"hhea")?;
        let cmap = tabla(b"cmap")?;
        let hmtx = tabla(b"hmtx")?;
        let loca = tabla(b"loca")?;
        let glyf = tabla(b"glyf")?;
        let unidades = u16_en(d, head + 18);
        if unidades == 0 {
            return Err(ErrorTtf::NoEsTtf);
        }
        // El mapa de caracteres: el de Unicode completo (formato 12) o el básico (formato 4).
        let nt = u16_en(d, cmap + 2) as usize;
        let mut mejor: Option<(usize, u16)> = None;
        for i in 0..nt {
            let r = cmap + 4 + 8 * i;
            let (plataforma, codif) = (u16_en(d, r), u16_en(d, r + 2));
            let sub = cmap + u32_en(d, r + 4) as usize;
            let formato = u16_en(d, sub);
            let unicode = plataforma == 0 || (plataforma == 3 && (codif == 1 || codif == 10));
            if unicode && (formato == 12 || (formato == 4 && mejor.is_none_or(|(_, f)| f != 12))) {
                mejor = Some((sub, formato));
            }
        }
        let (cmap, cmap_formato) = mejor.ok_or(ErrorTtf::FaltaTabla(*b"cmap"))?;
        Ok(Ttf {
            d,
            glyf,
            loca,
            hmtx,
            cmap,
            cmap_formato,
            loca_largo: i16_en(d, head + 50) != 0,
            n_metricas: u16_en(d, hhea + 34),
            n_letras: u16_en(d, maxp + 4),
            unidades,
            ascendente: i16_en(d, hhea + 4),
            descendente: i16_en(d, hhea + 6),
            entre_lineas: i16_en(d, hhea + 8),
        })
    }

    /// La letra (su número) del carácter `c`; 0 (la letra «que falta») si no está.
    pub fn letra(&self, c: char) -> u16 {
        let d = self.d;
        let c = c as u32;
        let s = self.cmap;
        if self.cmap_formato == 12 {
            let n = u32_en(d, s + 12) as usize;
            let (mut lo, mut hi) = (0, n);
            while lo < hi {
                let m = (lo + hi) / 2;
                let g = s + 16 + 12 * m;
                let (a, z) = (u32_en(d, g), u32_en(d, g + 4));
                if c < a {
                    hi = m;
                } else if c > z {
                    lo = m + 1;
                } else {
                    return (u32_en(d, g + 8) + (c - a)) as u16;
                }
            }
            return 0;
        }
        if c > 0xFFFF {
            return 0;
        }
        let seg2 = u16_en(d, s + 6) as usize;
        let fin = s + 14;
        let ini = fin + seg2 + 2;
        let delta = ini + seg2;
        let rango = delta + seg2;
        for i in (0..seg2).step_by(2) {
            let z = u16_en(d, fin + i) as u32;
            if c > z {
                continue;
            }
            let a = u16_en(d, ini + i) as u32;
            if c < a {
                return 0;
            }
            let ro = u16_en(d, rango + i) as usize;
            let dl = u16_en(d, delta + i);
            if ro == 0 {
                return (c as u16).wrapping_add(dl);
            }
            let g = u16_en(d, rango + i + ro + 2 * (c - a) as usize);
            return if g == 0 { 0 } else { g.wrapping_add(dl) };
        }
        0
    }

    /// El avance de la letra `g`, en unidades de la fuente.
    pub fn avance(&self, g: u16) -> u16 {
        let i = g.min(self.n_metricas.saturating_sub(1)) as usize;
        u16_en(self.d, self.hmtx + 4 * i)
    }

    /// Dónde están los datos de la letra `g` (vacía si no tiene contorno: el espacio).
    fn datos_letra(&self, g: u16) -> Option<(usize, usize)> {
        if g >= self.n_letras {
            return None;
        }
        let g = g as usize;
        let (a, z) = if self.loca_largo {
            (u32_en(self.d, self.loca + 4 * g) as usize, u32_en(self.d, self.loca + 4 * g + 4) as usize)
        } else {
            (2 * u16_en(self.d, self.loca + 2 * g) as usize, 2 * u16_en(self.d, self.loca + 2 * g + 2) as usize)
        };
        (a < z && self.glyf + z <= self.d.len()).then_some((self.glyf + a, self.glyf + z))
    }

    /// Los contornos de la letra `g`.
    pub fn contornos(&self, g: u16, salida: &mut Contornos) -> Result<(), ErrorTtf> {
        salida.n = 0;
        salida.nc = 0;
        self.sumar_contornos(g, &IDENTIDAD, 0, salida)
    }

    fn sumar_contornos(&self, g: u16, t: &Transf, prof: u32, s: &mut Contornos) -> Result<(), ErrorTtf> {
        let Some((o, fin)) = self.datos_letra(g) else { return Ok(()) };
        let d = &self.d[..fin];
        let nc = i16_en(d, o);
        if nc >= 0 {
            return self.simple(d, o, nc as usize, t, s);
        }
        if prof >= MAX_PROFUNDIDAD {
            return Err(ErrorTtf::LetraRota);
        }
        // Compuesta: cada componente con su transformación.
        let mut p = o + 10;
        loop {
            let banderas = u16_en(d, p);
            let comp = u16_en(d, p + 2);
            p += 4;
            let (dx, dy) = if banderas & 1 != 0 {
                let v = (i16_en(d, p) as i64, i16_en(d, p + 2) as i64);
                p += 4;
                v
            } else {
                let v = (u8_en(d, p) as i8 as i64, u8_en(d, p + 1) as i8 as i64);
                p += 2;
                v
            };
            let mut c = Transf { dx, dy, ..IDENTIDAD };
            if banderas & 0x08 != 0 {
                c.a = i16_en(d, p) as i64;
                c.d = c.a;
                p += 2;
            } else if banderas & 0x40 != 0 {
                c.a = i16_en(d, p) as i64;
                c.d = i16_en(d, p + 2) as i64;
                p += 4;
            } else if banderas & 0x80 != 0 {
                c.a = i16_en(d, p) as i64;
                c.b = i16_en(d, p + 2) as i64;
                c.c = i16_en(d, p + 4) as i64;
                c.d = i16_en(d, p + 6) as i64;
                p += 8;
            }
            if banderas & 2 == 0 {
                // Componentes unidos por puntos (poco usado): sin corrimiento.
                c.dx = 0;
                c.dy = 0;
            }
            self.sumar_contornos(comp, &c.dentro_de(t), prof + 1, s)?;
            if banderas & 0x20 == 0 || p >= fin {
                break;
            }
        }
        Ok(())
    }

    fn simple(&self, d: &[u8], o: usize, nc: usize, t: &Transf, s: &mut Contornos) -> Result<(), ErrorTtf> {
        if nc == 0 {
            return Ok(());
        }
        if s.nc + nc > MAX_CONTORNOS {
            return Err(ErrorTtf::LetraGrande);
        }
        let n = u16_en(d, o + 10 + 2 * (nc - 1)) as usize + 1;
        if s.n + n > MAX_PUNTOS {
            return Err(ErrorTtf::LetraGrande);
        }
        let base = s.n;
        for k in 0..nc {
            let f = u16_en(d, o + 10 + 2 * k) as usize;
            if f >= n {
                return Err(ErrorTtf::LetraRota);
            }
            s.fines[s.nc + k] = (base + f) as u16;
        }
        let instr = u16_en(d, o + 10 + 2 * nc) as usize;
        let mut p = o + 12 + 2 * nc + instr;
        // Las banderas (con repeticiones).
        let mut banderas = [0u8; MAX_PUNTOS];
        let mut i = 0;
        while i < n {
            let b = u8_en(d, p);
            p += 1;
            banderas[i] = b;
            i += 1;
            if b & 8 != 0 {
                let rep = u8_en(d, p) as usize;
                p += 1;
                for _ in 0..rep {
                    if i < n {
                        banderas[i] = b;
                        i += 1;
                    }
                }
            }
        }
        // Las x y las y, como diferencias.
        let mut v = 0i32;
        for (i, &b) in banderas[..n].iter().enumerate() {
            if b & 2 != 0 {
                let dx = u8_en(d, p) as i32;
                p += 1;
                v += if b & 16 != 0 { dx } else { -dx };
            } else if b & 16 == 0 {
                v += i16_en(d, p) as i32;
                p += 2;
            }
            s.x[base + i] = v;
        }
        v = 0;
        for (i, &b) in banderas[..n].iter().enumerate() {
            if b & 4 != 0 {
                let dy = u8_en(d, p) as i32;
                p += 1;
                v += if b & 32 != 0 { dy } else { -dy };
            } else if b & 32 == 0 {
                v += i16_en(d, p) as i32;
                p += 2;
            }
            s.y[base + i] = v;
            s.sobre[base + i] = b & 1 != 0;
        }
        for i in base..base + n {
            let (x, y) = t.aplicar(s.x[i], s.y[i]);
            s.x[i] = x;
            s.y[i] = y;
        }
        s.n += n;
        s.nc += nc;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;

    pub(crate) const OPEN_SANS: &[u8] = include_bytes!("../pruebas/OpenSans-Regular.ttf");

    #[test]
    fn lee_las_tablas() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        assert_eq!(f.unidades, 2048);
        assert!(f.n_letras > 900);
        assert!(f.ascendente > 0 && f.descendente < 0);
        // Cada carácter tiene su letra; uno que no está, la 0.
        let a = f.letra('A');
        assert_ne!(a, 0);
        assert_ne!(f.letra('ñ'), 0);
        assert_ne!(f.letra('€'), 0);
        assert_eq!(f.letra('\u{1F600}'), 0);
        // El espacio no tiene contorno, pero sí avance.
        let mut c = Contornos::nuevos();
        f.contornos(f.letra(' '), &mut c).unwrap();
        assert_eq!(c.n, 0);
        assert!(f.avance(f.letra(' ')) > 0);
        // La «o»: dos contornos (afuera y el hueco).
        f.contornos(f.letra('o'), &mut c).unwrap();
        assert_eq!(c.nc, 2);
    }

    #[test]
    fn errores() {
        assert_eq!(Ttf::leer(b"corto").err(), Some(ErrorTtf::NoEsTtf));
        assert_eq!(Ttf::leer(b"OTTO\0\0\0\0\0\0\0\0").err(), Some(ErrorTtf::Cff));
        assert_eq!(Ttf::leer(b"\0\x01\0\0\0\0\0\0\0\0\0\0").err(), Some(ErrorTtf::FaltaTabla(*b"head")));
        // Una fuente cortada no se lee de afuera (no hay pánico).
        let cortada = &OPEN_SANS[..OPEN_SANS.len() / 3];
        if let Ok(f) = Ttf::leer(cortada) {
            let mut c = Contornos::nuevos();
            for ch in ['a', 'Z', 'ñ'] {
                let _ = f.contornos(f.letra(ch), &mut c);
            }
        }
    }

    #[test]
    fn compuesta() {
        let f = Ttf::leer(OPEN_SANS).unwrap();
        let mut c = Contornos::nuevos();
        let mut a = Contornos::nuevos();
        f.contornos(f.letra('á'), &mut c).unwrap();
        f.contornos(f.letra('a'), &mut a).unwrap();
        // La «á» tiene los contornos de la «a» y el acento, más arriba.
        assert!(c.nc > a.nc);
        let alto = |c: &Contornos| c.y[..c.n].iter().copied().max().unwrap();
        assert!(alto(&c) > alto(&a));
    }
}
