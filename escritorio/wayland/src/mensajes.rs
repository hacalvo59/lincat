//! Los mensajes del protocolo Wayland: una cabecera de 8 bytes (el objeto; el largo y el
//! número de pedido o de evento) y los argumentos, cada uno de 4 bytes o un texto con su largo
//! y relleno hasta 4. Los fd no van en los bytes: viajan al costado (SCM_RIGHTS).
//!
//! ```text
//!  ┌──────────┬───────────┬─────────┬───────────────┐
//!  │ objeto   │ largo│op  │ arg u32 │ texto: largo, │
//!  │ u32      │ u16  │u16 │ …       │ bytes, 0, pad │
//!  └──────────┴───────────┴─────────┴───────────────┘
//! ```

/// Lo más largo que se arma (un título, un nombre de interfaz).
pub const MAX_PEDIDO: usize = 256;

/// Un pedido a armar.
pub struct Pedido {
    buf: [u8; MAX_PEDIDO],
    n: usize,
    /// Algo no entró.
    pub roto: bool,
}

impl Pedido {
    /// Un pedido al objeto `objeto` con el número `op`.
    pub fn nuevo(objeto: u32, op: u16) -> Pedido {
        let mut p = Pedido { buf: [0; MAX_PEDIDO], n: 8, roto: false };
        p.buf[..4].copy_from_slice(&objeto.to_ne_bytes());
        p.buf[4..8].copy_from_slice(&(op as u32).to_ne_bytes());
        p
    }

    /// Un argumento sin signo (también los objetos y los nuevos ids).
    pub fn uint(mut self, v: u32) -> Pedido {
        if self.n + 4 > MAX_PEDIDO {
            self.roto = true;
            return self;
        }
        self.buf[self.n..self.n + 4].copy_from_slice(&v.to_ne_bytes());
        self.n += 4;
        self
    }

    /// Un argumento con signo.
    pub fn int(self, v: i32) -> Pedido {
        self.uint(v as u32)
    }

    /// Un texto: su largo con el cero del final, los bytes, el cero y el relleno hasta 4.
    pub fn texto(mut self, t: &[u8]) -> Pedido {
        let largo = t.len() + 1;
        let ocupa = largo.div_ceil(4) * 4;
        if self.n + 4 + ocupa > MAX_PEDIDO {
            self.roto = true;
            return self;
        }
        self.buf[self.n..self.n + 4].copy_from_slice(&(largo as u32).to_ne_bytes());
        self.n += 4;
        self.buf[self.n..self.n + t.len()].copy_from_slice(t);
        self.buf[self.n + t.len()..self.n + ocupa].fill(0);
        self.n += ocupa;
        self
    }

    /// Los bytes del pedido, con su largo en la cabecera.
    pub fn bytes(&mut self) -> &[u8] {
        let op = u32::from_ne_bytes([self.buf[4], self.buf[5], self.buf[6], self.buf[7]]) & 0xFFFF;
        self.buf[4..8].copy_from_slice(&((self.n as u32) << 16 | op).to_ne_bytes());
        &self.buf[..self.n]
    }
}

/// Un evento recibido: su objeto, su número y los argumentos, que se leen en orden.
pub struct Evento<'a> {
    pub objeto: u32,
    pub op: u16,
    args: &'a [u8],
    i: usize,
}

/// La cabecera de lo que hay al principio de `bytes`: (objeto, op, largo). `None` si todavía
/// no llegó entero.
pub fn cabecera(bytes: &[u8]) -> Option<(u32, u16, usize)> {
    if bytes.len() < 8 {
        return None;
    }
    let objeto = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let palabra = u32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let largo = (palabra >> 16) as usize;
    if largo < 8 || bytes.len() < largo {
        return None;
    }
    Some((objeto, (palabra & 0xFFFF) as u16, largo))
}

impl<'a> Evento<'a> {
    /// El evento al principio de `bytes`, si llegó entero; también su largo.
    pub fn leer(bytes: &'a [u8]) -> Option<(Evento<'a>, usize)> {
        let (objeto, op, largo) = cabecera(bytes)?;
        Some((Evento { objeto, op, args: &bytes[8..largo], i: 0 }, largo))
    }

    /// El siguiente argumento sin signo (0 si no hay).
    pub fn uint(&mut self) -> u32 {
        if self.i + 4 > self.args.len() {
            return 0;
        }
        let a = &self.args[self.i..self.i + 4];
        self.i += 4;
        u32::from_ne_bytes([a[0], a[1], a[2], a[3]])
    }

    /// El siguiente argumento con signo.
    pub fn int(&mut self) -> i32 {
        self.uint() as i32
    }

    /// Un número de coma fija (24.8), en píxeles enteros (para abajo).
    pub fn fijo(&mut self) -> i32 {
        self.int() >> 8
    }

    /// Un texto (sin el cero del final) o un arreglo de bytes.
    pub fn texto(&mut self) -> &'a [u8] {
        let largo = self.uint() as usize;
        let ocupa = largo.div_ceil(4) * 4;
        if self.i + ocupa > self.args.len() {
            self.i = self.args.len();
            return &[];
        }
        let t = &self.args[self.i..self.i + largo];
        self.i += ocupa;
        // El texto lleva un cero al final; un arreglo no.
        t.strip_suffix(&[0]).unwrap_or(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::borrow::ToOwned;

    #[test]
    fn un_pedido_lleva_su_largo_y_el_texto_su_relleno() {
        let mut p = Pedido::nuevo(7, 2).texto(b"hola").uint(9);
        let b = p.bytes();
        // 8 de cabecera, 4 del largo, «hola\0» con relleno hasta 8, y el 9.
        assert_eq!(b.len(), 8 + 4 + 8 + 4);
        assert_eq!(u32::from_ne_bytes([b[0], b[1], b[2], b[3]]), 7);
        assert_eq!(u32::from_ne_bytes([b[4], b[5], b[6], b[7]]), (24 << 16) | 2);
        assert_eq!(u32::from_ne_bytes([b[8], b[9], b[10], b[11]]), 5, "el largo cuenta el cero");
        assert_eq!(&b[12..20], b"hola\0\0\0\0");
        assert_eq!(u32::from_ne_bytes([b[20], b[21], b[22], b[23]]), 9);
    }

    #[test]
    fn un_evento_se_lee_en_orden() {
        let mut p = Pedido::nuevo(3, 0).uint(42).texto(b"wl_shm").int(-5);
        let b = p.bytes().to_owned();
        let (mut e, largo) = Evento::leer(&b).unwrap();
        assert_eq!((e.objeto, e.op, largo), (3, 0, b.len()));
        assert_eq!(e.uint(), 42);
        assert_eq!(e.texto(), b"wl_shm");
        assert_eq!(e.int(), -5);
        assert_eq!(e.uint(), 0, "después no hay nada");
        assert!(Evento::leer(&b[..b.len() - 1]).is_none(), "a medias: todavía no");
    }

    #[test]
    fn lo_que_no_entra_lo_dice() {
        let largo = [b'x'; 300];
        let p = Pedido::nuevo(1, 0).texto(&largo);
        assert!(p.roto);
    }

    #[test]
    fn la_coma_fija_va_a_pixeles() {
        let mut p = Pedido::nuevo(1, 0).int(100 << 8 | 0x80).int(-(3 << 8));
        let b = p.bytes().to_owned();
        let (mut e, _) = Evento::leer(&b).unwrap();
        assert_eq!(e.fijo(), 100);
        assert_eq!(e.fijo(), -3);
    }
}
