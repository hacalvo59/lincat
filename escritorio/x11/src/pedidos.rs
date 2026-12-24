//! Los pedidos del protocolo X11, armados en bytes: el orden de bytes es el de esta máquina
//! (se anuncia «l», poco a poco, al conectar) y cada pedido mide un múltiplo de 4 bytes.
//!
//! ```text
//!  byte 0      byte 1     bytes 2-3            el resto
//!  ┌─────────┬──────────┬───────────────────┬──────────────────────────┐
//!  │ pedido  │ un dato  │ largo (de a 4 B)  │ los datos, rellenos a 4  │
//!  └─────────┴──────────┴───────────────────┴──────────────────────────┘
//! ```

/// Lo más largo que puede ser un pedido acá (un título largo entra holgado).
pub const MAX_PEDIDO: usize = 512;

/// Un pedido en armado. Si algo no entra queda `roto` y no se manda.
pub struct Pedido {
    datos: [u8; MAX_PEDIDO],
    largo: usize,
    /// Algo no entró: el pedido no se manda.
    pub roto: bool,
}

impl Pedido {
    /// Un pedido nuevo: su número y el dato del segundo byte.
    pub fn nuevo(codigo: u8, dato: u8) -> Self {
        let mut p = Pedido { datos: [0; MAX_PEDIDO], largo: 4, roto: false };
        p.datos[0] = codigo;
        p.datos[1] = dato;
        p
    }

    fn poner(mut self, b: &[u8]) -> Self {
        if self.largo + b.len() > MAX_PEDIDO {
            self.roto = true;
            return self;
        }
        self.datos[self.largo..self.largo + b.len()].copy_from_slice(b);
        self.largo += b.len();
        self
    }

    /// Un número de 32 bits.
    pub fn u32(self, v: u32) -> Self {
        self.poner(&v.to_le_bytes())
    }

    /// Un número de 16 bits.
    pub fn u16(self, v: u16) -> Self {
        self.poner(&v.to_le_bytes())
    }

    /// Un número de 16 bits con signo (una posición).
    pub fn i16(self, v: i16) -> Self {
        self.poner(&v.to_le_bytes())
    }

    /// Un byte.
    pub fn u8(self, v: u8) -> Self {
        self.poner(&[v])
    }

    /// Bytes sueltos, rellenos con ceros hasta múltiplo de 4.
    pub fn bytes(self, b: &[u8]) -> Self {
        let relleno = (4 - b.len() % 4) % 4;
        self.poner(b).poner(&[0; 3][..relleno])
    }

    /// El pedido listo, con su largo puesto (en unidades de 4 bytes).
    pub fn listo(&mut self) -> &[u8] {
        let relleno = (4 - self.largo % 4) % 4;
        if self.largo + relleno > MAX_PEDIDO {
            self.roto = true;
        } else {
            self.largo += relleno;
        }
        let unidades = (self.largo / 4) as u16;
        self.datos[2..4].copy_from_slice(&unidades.to_le_bytes());
        &self.datos[..self.largo]
    }
}

/// El saludo al conectar: el orden de bytes, la versión 11.0 y la llave (si hay).
pub fn saludo(nombre_llave: &[u8], llave: &[u8]) -> Pedido {
    // El saludo no lleva largo: se arma igual y se le borran los bytes 2-3 al mandar (ver
    // `bytes_saludo`).
    Pedido::nuevo(b'l', 0)
        .u16(0)
        .u16(nombre_llave.len() as u16)
        .u16(llave.len() as u16)
        .u16(0)
        .bytes(nombre_llave)
        .bytes(llave)
}

/// Los bytes del saludo: como un pedido, pero los bytes 2-3 son la versión mayor (11).
pub fn bytes_saludo(p: &mut Pedido) -> &[u8] {
    let b = p.listo();
    let n = b.len();
    p.datos[2..4].copy_from_slice(&11u16.to_le_bytes());
    &p.datos[..n]
}

/// Lee un número de 16 bits en `b[i..]`.
pub fn leer_u16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

/// Lee un número de 16 bits con signo en `b[i..]`.
pub fn leer_i16(b: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([b[i], b[i + 1]])
}

/// Lee un número de 32 bits en `b[i..]`.
pub fn leer_u32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Lo que mide un mensaje del servidor que empieza en `b`, si ya llegó la cabecera: los
/// eventos y los errores miden 32 bytes; las respuestas, 32 más su largo.
pub fn largo_mensaje(b: &[u8]) -> Option<usize> {
    if b.len() < 32 {
        return None;
    }
    if b[0] == 1 { Some(32 + leer_u32(b, 4) as usize * 4) } else { Some(32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_pedido_lleva_su_largo_en_unidades_de_4() {
        // MapWindow (8) de la ventana 0x0040_0001: 8 bytes, 2 unidades.
        let mut p = Pedido::nuevo(8, 0).u32(0x0040_0001);
        assert_eq!(p.listo(), &[8, 0, 2, 0, 1, 0, 0x40, 0]);
    }

    #[test]
    fn los_bytes_se_rellenan_a_4() {
        let mut p = Pedido::nuevo(16, 0).u16(5).u16(0).bytes(b"HOLA!");
        let b = p.listo();
        assert_eq!(b.len(), 16);
        assert_eq!(&b[8..13], b"HOLA!");
        assert_eq!(&b[13..16], &[0, 0, 0]);
        assert_eq!(leer_u16(b, 2), 4);
    }

    #[test]
    fn el_saludo_lleva_la_version_y_la_llave() {
        let mut p = saludo(b"MIT-MAGIC-COOKIE-1", &[7; 16]);
        let b = bytes_saludo(&mut p);
        assert_eq!(b[0], b'l');
        assert_eq!(leer_u16(b, 2), 11);
        assert_eq!(leer_u16(b, 6), 18);
        assert_eq!(leer_u16(b, 8), 16);
        // 12 de cabecera + 20 del nombre (18 relleno a 20) + 16 de la llave.
        assert_eq!(b.len(), 48);
        assert_eq!(&b[12..30], b"MIT-MAGIC-COOKIE-1");
        assert_eq!(&b[32..48], &[7; 16]);
    }

    #[test]
    fn lo_que_no_entra_rompe_el_pedido() {
        let p = Pedido::nuevo(18, 0).bytes(&[1; MAX_PEDIDO]);
        assert!(p.roto);
    }

    #[test]
    fn el_largo_de_cada_mensaje() {
        let mut evento = [0u8; 32];
        evento[0] = 6;
        assert_eq!(largo_mensaje(&evento), Some(32));
        let mut respuesta = [0u8; 32];
        respuesta[0] = 1;
        respuesta[4] = 3;
        assert_eq!(largo_mensaje(&respuesta), Some(44));
        assert_eq!(largo_mensaje(&evento[..10]), None);
    }
}
