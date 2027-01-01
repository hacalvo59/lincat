//! **El código W del maquinado:** el enlace entre el tensor y la máquina. No imita al código G:
//! dice lo que el tensor decidió, con sus palabras (pedazo, fila, vuelta, nivel, saltito, tallar,
//! orientar), en puntos enteros de la cara (exacto: sin decimales). El código G de cada máquina sale
//! al final, traduciendo; la medida del punto, la altura de viaje y los avances son de esa traducción.
//! Una orden por línea; `#` empieza un comentario. Sin memoria propia: escribe en lo que da quien
//! llama y lee del texto tal cual.
//!
//! ```text
//! W 1
//! HERRAMIENTA 7 RADIO 24 FONDO 52      # número (también su registro D), radio y hondo, en puntos
//! PEDAZO
//! FILA 700 125 1275 R E                # en y, de x0 a x1; R: al revés; E: enlazada con la anterior
//! VUELTA QUEDA CIRCULO 1800 600 120    # COME o QUEDA; CIRCULO cx cy r / RECT x0 y0 x1 y1 / LINEA …
//! BAJAR 1800 1300                      # perforado
//! TRAZO LINEA 0 1520 2399 1520         # ranura
//! NIVEL 24                             # lo que sigue, a este hondo
//! EMPIEZA QUEDA CIRCULO 905 905 800    # una vuelta en partes…
//! SALTITO 1325 222 68                  # …hasta acá y cambia a este hondo…
//! TERMINA                              # …y cierra
//! ORIENTAR 10 90                       # 5 ejes: cuánto se inclina y hacia dónde va el mango (grados)
//! TALLAR 0 3 1250 N                    # la punta a (x, y), tantas micras de hondo; N: fila nueva
//! TRAMO RECTA 0 0 120.5 0               # los tramos de las figuras libres (los del sketch, en
//! TRAMO ARCO 120.5 30 30 120.5 0 150.5 30 A  # puntos con sus decimales exactos; A/H: el sentido)
//! VUELTA COME CONTORNO 0 2              # una figura libre: desde qué tramo y cuántos
//! ```
//!
//! Los tramos van antes que las órdenes que los usan; el traductor los junta todos primero.

use crate::capa::{Figura, Paso, Signo};
use crate::figura::Tramo;
use motor::q64::Q64;

/// Una orden del código W: el cambio de herramienta o un paso del tensor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orden {
    Herramienta { numero: u8, radio: usize, fondo: usize },
    Tramo(Tramo),
    Paso(Paso),
}

/// No entró en lo que dio quien llama.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lleno;

/// Una línea que no se entiende (su número, desde 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoSeEntiende(pub usize);

pub struct EscritorW<'a> {
    buf: &'a mut [u8],
    pub largo: usize,
}

impl<'a> EscritorW<'a> {
    /// Empieza el texto con su versión.
    pub fn nuevo(buf: &'a mut [u8]) -> Result<Self, Lleno> {
        let mut e = Self { buf, largo: 0 };
        e.poner("W 1\n")?;
        Ok(e)
    }

    pub fn texto(&self) -> &[u8] {
        &self.buf[..self.largo]
    }

    fn poner(&mut self, s: &str) -> Result<(), Lleno> {
        let b = s.as_bytes();
        let fin = self.largo + b.len();
        if fin > self.buf.len() {
            return Err(Lleno);
        }
        self.buf[self.largo..fin].copy_from_slice(b);
        self.largo = fin;
        Ok(())
    }

    /// « 123» (con signo si hace falta).
    fn num(&mut self, v: i64) -> Result<(), Lleno> {
        let mut t = [0u8; 21];
        let mut i = t.len();
        let mut m = v.unsigned_abs();
        loop {
            i -= 1;
            t[i] = b'0' + (m % 10) as u8;
            m /= 10;
            if m == 0 {
                break;
            }
        }
        if v < 0 {
            i -= 1;
            t[i] = b'-';
        }
        self.poner(" ")?;
        self.poner(core::str::from_utf8(&t[i..]).unwrap_or("0"))
    }

    fn nums(&mut self, v: &[usize]) -> Result<(), Lleno> {
        for &n in v {
            self.num(n as i64)?;
        }
        Ok(())
    }

    fn figura(&mut self, f: Figura) -> Result<(), Lleno> {
        match f {
            Figura::Circulo { cx, cy, r } => {
                self.poner(" CIRCULO")?;
                self.nums(&[cx, cy, r])
            }
            Figura::Rect { x0, y0, x1, y1 } => {
                self.poner(" RECT")?;
                self.nums(&[x0, y0, x1, y1])
            }
            Figura::Linea { x0, y0, x1, y1 } => {
                self.poner(" LINEA")?;
                self.nums(&[x0, y0, x1, y1])
            }
            Figura::Contorno { ini, n } => {
                self.poner(" CONTORNO")?;
                self.nums(&[ini as usize, n as usize])
            }
        }
    }

    /// « 12.5» (el decimal exacto, que vuelve al mismo número al leerlo).
    fn exacto(&mut self, v: &[Q64]) -> Result<(), Lleno> {
        for &x in v {
            let mut b = [0u8; 48];
            self.poner(" ")?;
            self.poner(x.escribir_justo(&mut b))?;
        }
        Ok(())
    }

    /// Los tramos de las figuras libres, uno por línea (antes de las órdenes que los usan).
    pub fn tramos(&mut self, t: &[Tramo]) -> Result<(), Lleno> {
        for &t in t {
            self.orden(Orden::Tramo(t))?;
        }
        Ok(())
    }

    fn signo(&mut self, s: Signo) -> Result<(), Lleno> {
        self.poner(if s == Signo::Come { " COME" } else { " QUEDA" })
    }

    pub fn orden(&mut self, o: Orden) -> Result<(), Lleno> {
        match o {
            Orden::Herramienta { numero, radio, fondo } => {
                self.poner("HERRAMIENTA")?;
                self.num(numero as i64)?;
                self.poner(" RADIO")?;
                self.num(radio as i64)?;
                self.poner(" FONDO")?;
                self.num(fondo as i64)?;
            }
            Orden::Tramo(Tramo::Recta { a, b }) => {
                self.poner("TRAMO RECTA")?;
                self.exacto(&[a.0, a.1, b.0, b.1])?;
            }
            Orden::Tramo(Tramo::Arco { c, r, a, b, antihorario }) => {
                self.poner("TRAMO ARCO")?;
                self.exacto(&[c.0, c.1, r, a.0, a.1, b.0, b.1])?;
                self.poner(if antihorario { " A" } else { " H" })?;
            }
            Orden::Paso(p) => match p {
                Paso::Pedazo => self.poner("PEDAZO")?,
                Paso::Bajar { x, y } => {
                    self.poner("BAJAR")?;
                    self.nums(&[x, y])?;
                }
                Paso::Fila { y, x0, x1, al_reves, enlazada } => {
                    self.poner("FILA")?;
                    self.nums(&[y, x0, x1])?;
                    if al_reves {
                        self.poner(" R")?;
                    }
                    if enlazada {
                        self.poner(" E")?;
                    }
                }
                Paso::Vuelta(f, s) => {
                    self.poner("VUELTA")?;
                    self.signo(s)?;
                    self.figura(f)?;
                }
                Paso::Trazo(f) => {
                    self.poner("TRAZO")?;
                    self.figura(f)?;
                }
                Paso::Nivel(z) => {
                    self.poner("NIVEL")?;
                    self.num(z as i64)?;
                }
                Paso::Empieza(f, s) => {
                    self.poner("EMPIEZA")?;
                    self.signo(s)?;
                    self.figura(f)?;
                }
                Paso::Saltito { x, y, z } => {
                    self.poner("SALTITO")?;
                    self.nums(&[x, y, z])?;
                }
                Paso::Termina => self.poner("TERMINA")?,
                Paso::Entrada { x, y } => {
                    self.poner("ENTRADA")?;
                    self.exacto(&[x, y])?;
                }
                Paso::Tallar { x, y, z_um, fila_nueva } => {
                    self.poner("TALLAR")?;
                    self.nums(&[x, y, z_um])?;
                    if fila_nueva {
                        self.poner(" N")?;
                    }
                }
                Paso::Orientar { a, c } => {
                    self.poner("ORIENTAR")?;
                    self.num(a as i64)?;
                    self.num(c as i64)?;
                }
            },
        }
        self.poner("\n")
    }
}

/// Lee el texto W orden por orden.
pub struct LectorW<'a> {
    texto: &'a [u8],
    pos: usize,
    linea: usize,
}

/// Las palabras de una línea, de a una.
struct Palabras<'a> {
    l: &'a [u8],
    i: usize,
}

impl<'a> Palabras<'a> {
    fn sig(&mut self) -> Option<&'a [u8]> {
        while self.i < self.l.len() && self.l[self.i] == b' ' {
            self.i += 1;
        }
        let ini = self.i;
        while self.i < self.l.len() && self.l[self.i] != b' ' {
            self.i += 1;
        }
        (self.i > ini).then(|| &self.l[ini..self.i])
    }

    fn num(&mut self) -> Option<i64> {
        let p = self.sig()?;
        let (neg, d) = if p.first() == Some(&b'-') { (true, &p[1..]) } else { (false, p) };
        if d.is_empty() {
            return None;
        }
        let mut v: i64 = 0;
        for &c in d {
            if !c.is_ascii_digit() {
                return None;
            }
            v = v.checked_mul(10)?.checked_add((c - b'0') as i64)?;
        }
        Some(if neg { -v } else { v })
    }

    fn n(&mut self) -> Option<usize> {
        usize::try_from(self.num()?).ok()
    }

    fn q(&mut self) -> Option<Q64> {
        Q64::leer(self.sig()?)
    }

    fn p(&mut self) -> Option<(Q64, Q64)> {
        Some((self.q()?, self.q()?))
    }

    fn tramo(&mut self) -> Option<Tramo> {
        match self.sig()? {
            b"RECTA" => Some(Tramo::Recta { a: self.p()?, b: self.p()? }),
            b"ARCO" => {
                let (c, r, a, b) = (self.p()?, self.q()?, self.p()?, self.p()?);
                let antihorario = match self.sig()? {
                    b"A" => true,
                    b"H" => false,
                    _ => return None,
                };
                Some(Tramo::Arco { c, r, a, b, antihorario })
            }
            _ => None,
        }
    }

    fn signo(&mut self) -> Option<Signo> {
        match self.sig()? {
            b"COME" => Some(Signo::Come),
            b"QUEDA" => Some(Signo::Queda),
            _ => None,
        }
    }

    fn figura(&mut self) -> Option<Figura> {
        match self.sig()? {
            b"CIRCULO" => Some(Figura::Circulo { cx: self.n()?, cy: self.n()?, r: self.n()? }),
            b"RECT" => Some(Figura::Rect { x0: self.n()?, y0: self.n()?, x1: self.n()?, y1: self.n()? }),
            b"LINEA" => Some(Figura::Linea { x0: self.n()?, y0: self.n()?, x1: self.n()?, y1: self.n()? }),
            b"CONTORNO" => Some(Figura::Contorno {
                ini: u16::try_from(self.n()?).ok()?,
                n: u16::try_from(self.n()?).ok()?,
            }),
            _ => None,
        }
    }

    /// Las marcas del final (R, E, N): cuáles están.
    fn marcas(&mut self) -> Option<[bool; 3]> {
        let mut m = [false; 3];
        while let Some(p) = self.sig() {
            match p {
                b"R" => m[0] = true,
                b"E" => m[1] = true,
                b"N" => m[2] = true,
                _ => return None,
            }
        }
        Some(m)
    }

    fn fin(&mut self) -> Option<()> {
        self.sig().is_none().then_some(())
    }
}

impl<'a> LectorW<'a> {
    pub fn nuevo(texto: &'a [u8]) -> Self {
        Self { texto, pos: 0, linea: 0 }
    }

    fn orden(l: &[u8]) -> Option<Option<Orden>> {
        let mut p = Palabras { l, i: 0 };
        let Some(palabra) = p.sig() else { return Some(None) };
        let o = match palabra {
            b"W" => {
                (p.num()? == 1).then_some(())?;
                p.fin()?;
                return Some(None);
            }
            b"HERRAMIENTA" => {
                let numero = u8::try_from(p.num()?).ok()?;
                (p.sig()? == b"RADIO").then_some(())?;
                let radio = p.n()?;
                (p.sig()? == b"FONDO").then_some(())?;
                Orden::Herramienta { numero, radio, fondo: p.n()? }
            }
            b"TRAMO" => Orden::Tramo(p.tramo()?),
            b"PEDAZO" => Orden::Paso(Paso::Pedazo),
            b"BAJAR" => Orden::Paso(Paso::Bajar { x: p.n()?, y: p.n()? }),
            b"FILA" => {
                let (y, x0, x1) = (p.n()?, p.n()?, p.n()?);
                let [r, e, n] = p.marcas()?;
                (!n).then_some(())?;
                Orden::Paso(Paso::Fila { y, x0, x1, al_reves: r, enlazada: e })
            }
            b"VUELTA" => {
                let s = p.signo()?;
                Orden::Paso(Paso::Vuelta(p.figura()?, s))
            }
            b"TRAZO" => Orden::Paso(Paso::Trazo(p.figura()?)),
            b"NIVEL" => Orden::Paso(Paso::Nivel(p.n()?)),
            b"EMPIEZA" => {
                let s = p.signo()?;
                Orden::Paso(Paso::Empieza(p.figura()?, s))
            }
            b"SALTITO" => Orden::Paso(Paso::Saltito { x: p.n()?, y: p.n()?, z: p.n()? }),
            b"TERMINA" => Orden::Paso(Paso::Termina),
            b"ENTRADA" => Orden::Paso(Paso::Entrada { x: p.q()?, y: p.q()? }),
            b"TALLAR" => {
                let (x, y, z_um) = (p.n()?, p.n()?, p.n()?);
                let [r, e, n] = p.marcas()?;
                (!r && !e).then_some(())?;
                Orden::Paso(Paso::Tallar { x, y, z_um, fila_nueva: n })
            }
            b"ORIENTAR" => {
                let a = i32::try_from(p.num()?).ok()?;
                Orden::Paso(Paso::Orientar { a, c: i32::try_from(p.num()?).ok()? })
            }
            _ => return None,
        };
        // Lo que sobre en la línea es un error (salvo las marcas, que ya se leyeron).
        p.fin()?;
        Some(Some(o))
    }
}

impl Iterator for LectorW<'_> {
    type Item = Result<Orden, NoSeEntiende>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.pos < self.texto.len() {
            let ini = self.pos;
            while self.pos < self.texto.len() && self.texto[self.pos] != b'\n' {
                self.pos += 1;
            }
            let mut l = &self.texto[ini..self.pos];
            self.pos += 1;
            self.linea += 1;
            if let Some(k) = l.iter().position(|&c| c == b'#') {
                l = &l[..k];
            }
            match Self::orden(l) {
                Some(Some(o)) => return Some(Ok(o)),
                Some(None) => continue,
                None => return Some(Err(NoSeEntiende(self.linea))),
            }
        }
        None
    }
}

/// Qué salió mal al traducir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorTraducir {
    NoSeEntiende(usize),
    Lleno,
    /// Hay más tramos que lugar en lo que dio quien llama.
    MuchosTramos,
}

/// La traducción a código G: lee el W y lo escribe con el escritor de la máquina (que pone la
/// medida del punto, la altura de viaje y los avances). Primero junta los tramos de las figuras
/// libres en `tramos` (lo da quien llama) y se los pasa al escritor; después traduce las órdenes.
pub fn a_codigo_g<'a>(w: &[u8], e: &mut crate::salida::Escritor<'a>, tramos: &'a mut [Tramo]) -> Result<(), ErrorTraducir> {
    let mut n = 0;
    for o in LectorW::nuevo(w) {
        if let Orden::Tramo(t) = o.map_err(|NoSeEntiende(l)| ErrorTraducir::NoSeEntiende(l))? {
            *tramos.get_mut(n).ok_or(ErrorTraducir::MuchosTramos)? = t;
            n += 1;
        }
    }
    let tramos: &'a [Tramo] = tramos;
    e.tramos(&tramos[..n]);
    let lleno = |_| ErrorTraducir::Lleno;
    e.cabecera().map_err(lleno)?;
    for o in LectorW::nuevo(w) {
        match o.map_err(|NoSeEntiende(l)| ErrorTraducir::NoSeEntiende(l))? {
            Orden::Herramienta { numero, radio, fondo } => e.herramienta(numero, radio, fondo).map_err(lleno)?,
            Orden::Tramo(_) => {}
            Orden::Paso(p) => e.paso(p).map_err(lleno)?,
        }
    }
    e.fin().map_err(lleno)
}
