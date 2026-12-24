//! El idioma D-Bus, lo justo para preguntar y leer respuestas: presentarse (EXTERNAL, con el
//! número del usuario), armar un pedido y leer la respuesta que le corresponde.
//!
//! ```text
//!  cabecera fija (16 B)                 campos (a(yv))             cuerpo
//!  ┌──┬────┬────┬───┬──────┬───────┬────────┬─────────────────────┬─────────────┐
//!  │l │tipo│marcas│1 │largo │número │largo de│ destino, ruta,       │ los datos   │
//!  │  │    │      │  │cuerpo│       │campos  │ interfaz, nombre,…   │ (alineados) │
//!  └──┴────┴────┴───┴──────┴───────┴────────┴─────────────────────┴─────────────┘
//! ```
//!
//! Cada dato va alineado a su tamaño (contado desde el principio del mensaje): los números de
//! 32 bits a 4, las estructuras a 8. Los textos llevan su largo delante y un cero al final.

/// Lo más largo que puede ser un pedido.
pub const MAX_PEDIDO: usize = 1024;
/// Lo que se junta de lo que llega (una lista de hijos larga entra holgada).
pub const ENTRADA: usize = 64 * 1024;
/// Cuánto se espera una respuesta.
const ESPERA_NS: u64 = 5_000_000_000;

/// Lo que puede fallar al hablar D-Bus.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Falla {
    /// La dirección no es un socket de esta máquina (`unix:path=…`).
    Direccion,
    /// No se pudo conectar (el número del sistema).
    Conectar(i32),
    /// El bus no aceptó la presentación.
    Rechazo,
    /// Se cortó la conexión o falló al enviar o recibir (el número del sistema).
    Conexion(i32),
    /// El bus contestó con un error.
    Error,
    /// La respuesta no es la esperada.
    Respuesta,
    /// Un pedido no entró en su lugar.
    PedidoLargo,
}

impl core::fmt::Display for Falla {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Falla::Direccion => write!(f, "la dirección del bus no es un socket de esta máquina"),
            Falla::Conectar(e) => write!(f, "no se pudo conectar al bus (error {e})"),
            Falla::Rechazo => write!(f, "el bus no aceptó la presentación"),
            Falla::Conexion(e) => write!(f, "se cortó la conexión con el bus (error {e})"),
            Falla::Error => write!(f, "el bus contestó con un error"),
            Falla::Respuesta => write!(f, "la respuesta del bus no es la esperada"),
            Falla::PedidoLargo => write!(f, "un pedido no entró"),
        }
    }
}

/// La ruta del socket en una dirección de D-Bus («unix:path=/run/user/1000/bus,guid=…»).
pub fn ruta_de(direccion: &[u8]) -> Option<&[u8]> {
    let resto = direccion.strip_prefix(b"unix:")?;
    resto.split(|&c| c == b',').find_map(|parte| parte.strip_prefix(b"path="))
}

/// Un pedido en armado (un mensaje de llamada).
pub struct Pedido {
    datos: [u8; MAX_PEDIDO],
    largo: usize,
    /// Dónde empieza el cuerpo.
    cuerpo: usize,
    /// Algo no entró: el pedido no se manda.
    pub roto: bool,
}

impl Pedido {
    /// Una llamada a `miembro` de `interfaz` en el objeto `ruta` de `destino`, con la firma del
    /// cuerpo `firma` (vacía si no lleva nada). El cuerpo se suma después.
    pub fn llamada(destino: &[u8], ruta: &[u8], interfaz: &[u8], miembro: &[u8], firma: &[u8]) -> Self {
        let mut p = Pedido { datos: [0; MAX_PEDIDO], largo: 0, cuerpo: 0, roto: false };
        p.poner(&[b'l', 1, 0, 1]);
        p.u32(0); // el largo del cuerpo, al final
        p.u32(0); // el número, al mandar
        p.u32(0); // el largo de los campos
        let desde = p.largo;
        p.campo(1, b'o', ruta);
        p.campo(6, b's', destino);
        p.campo(2, b's', interfaz);
        p.campo(3, b's', miembro);
        if !firma.is_empty() {
            p.alinear(8);
            p.poner(&[8, 1, b'g', 0]);
            p.firma(firma);
        }
        let campos = (p.largo - desde) as u32;
        p.datos[12..16].copy_from_slice(&campos.to_le_bytes());
        p.alinear(8);
        p.cuerpo = p.largo;
        p
    }

    fn poner(&mut self, b: &[u8]) {
        if self.largo + b.len() > MAX_PEDIDO {
            self.roto = true;
            return;
        }
        self.datos[self.largo..self.largo + b.len()].copy_from_slice(b);
        self.largo += b.len();
    }

    fn alinear(&mut self, a: usize) {
        while !self.largo.is_multiple_of(a) {
            self.poner(&[0]);
        }
    }

    fn campo(&mut self, codigo: u8, tipo: u8, valor: &[u8]) {
        self.alinear(8);
        self.poner(&[codigo, 1, tipo, 0]);
        self.texto(valor);
    }

    fn firma(&mut self, f: &[u8]) {
        self.poner(&[f.len() as u8]);
        self.poner(f);
        self.poner(&[0]);
    }

    /// Un número de 32 bits sin signo en el cuerpo.
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.alinear(4);
        self.poner(&v.to_le_bytes());
        self
    }

    /// Un texto en el cuerpo.
    pub fn texto(&mut self, t: &[u8]) -> &mut Self {
        self.u32(t.len() as u32);
        self.poner(t);
        self.poner(&[0]);
        self
    }

    /// El mensaje listo, con el número `serie` y el largo del cuerpo puestos.
    pub fn listo(&mut self, serie: u32) -> &[u8] {
        let cuerpo = (self.largo - self.cuerpo) as u32;
        self.datos[4..8].copy_from_slice(&cuerpo.to_le_bytes());
        self.datos[8..12].copy_from_slice(&serie.to_le_bytes());
        &self.datos[..self.largo]
    }
}

/// Un mensaje que llegó: su tipo, a qué pedido responde y dónde está su cuerpo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Cabecera {
    /// 2: respuesta; 3: error; 4: aviso.
    pub tipo: u8,
    pub responde_a: u32,
    /// Dónde empieza el cuerpo y cuánto mide todo el mensaje.
    pub cuerpo: usize,
    pub largo: usize,
}

/// Lee la cabecera de un mensaje que empieza en `b`, si ya llegó entera.
pub fn cabecera(b: &[u8]) -> Option<Cabecera> {
    if b.len() < 16 || b[0] != b'l' {
        return None;
    }
    let largo_cuerpo = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
    let largo_campos = u32::from_le_bytes(b[12..16].try_into().ok()?) as usize;
    let cuerpo = (16 + largo_campos).div_ceil(8) * 8;
    let largo = cuerpo + largo_cuerpo;
    let campos = b.get(16..16 + largo_campos)?;
    let mut l = Lector { b: campos, i: 0, base: 16 };
    let mut responde_a = 0;
    while l.i < campos.len() {
        l.alinear(8);
        let codigo = l.byte()?;
        let firma_largo = l.byte()? as usize;
        let tipo = *campos.get(l.i)?;
        l.i += firma_largo + 1;
        match tipo {
            b'u' => {
                let v = l.u32()?;
                if codigo == 5 {
                    responde_a = v;
                }
            }
            b's' | b'o' => {
                l.texto()?;
            }
            b'g' => {
                l.firma()?;
            }
            _ => return None,
        }
    }
    Some(Cabecera { tipo: b[1], responde_a, cuerpo, largo })
}

/// Lee los datos de un cuerpo, en orden y con sus alineaciones. `base` es dónde empieza `b`
/// dentro del mensaje (las alineaciones se cuentan desde el principio del mensaje).
pub struct Lector<'a> {
    pub b: &'a [u8],
    pub i: usize,
    pub base: usize,
}

impl<'a> Lector<'a> {
    /// Corre hasta el múltiplo de `a`.
    pub fn alinear(&mut self, a: usize) {
        while !(self.base + self.i).is_multiple_of(a) {
            self.i += 1;
        }
    }

    pub fn byte(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.alinear(4);
        let v = u32::from_le_bytes(self.b.get(self.i..self.i + 4)?.try_into().ok()?);
        self.i += 4;
        Some(v)
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }

    /// Un texto (o una ruta de objeto), sin su cero final.
    pub fn texto(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        let t = self.b.get(self.i..self.i + n)?;
        self.i += n + 1;
        Some(t)
    }

    /// Una firma (largo de un byte delante).
    pub fn firma(&mut self) -> Option<&'a [u8]> {
        let n = self.byte()? as usize;
        let f = self.b.get(self.i..self.i + n)?;
        self.i += n + 1;
        Some(f)
    }
}

/// Una conexión a un bus: presentada y con su nombre pedido (Hello).
pub struct Conexion {
    fd: i32,
    serie: u32,
    entrada: [u8; ENTRADA],
    hay: usize,
}

impl Conexion {
    /// Se conecta al bus de la `direccion` («unix:path=…») y se presenta.
    pub fn abrir(direccion: &[u8]) -> Result<Conexion, Falla> {
        let ruta = ruta_de(direccion).ok_or(Falla::Direccion)?;
        let fd = kernel::unix_conectar(ruta).map_err(|e| Falla::Conectar(e.0))?;
        let mut c = Conexion { fd, serie: 0, entrada: [0; ENTRADA], hay: 0 };
        c.presentarse()?;
        let mut hola = Pedido::llamada(b"org.freedesktop.DBus", b"/org/freedesktop/DBus", b"org.freedesktop.DBus", b"Hello", b"");
        c.llamar(&mut hola)?;
        Ok(c)
    }

    /// La presentación EXTERNAL: el número del usuario, en texto y en hexadecimal.
    fn presentarse(&mut self) -> Result<(), Falla> {
        let mut linea = [0u8; 64];
        let mut n = 0;
        for &c in b"\0AUTH EXTERNAL " {
            linea[n] = c;
            n += 1;
        }
        let mut uid = [0u8; 10];
        let digitos = decimal(kernel::usuario(), &mut uid);
        for &d in &uid[..digitos] {
            let hex = b"0123456789abcdef";
            linea[n] = hex[(d >> 4) as usize];
            linea[n + 1] = hex[(d & 15) as usize];
            n += 2;
        }
        linea[n] = b'\r';
        linea[n + 1] = b'\n';
        n += 2;
        self.mandar(&linea[..n])?;
        // La respuesta es una línea: «OK <guid>».
        let limite = kernel::monotonic_ns() + ESPERA_NS;
        loop {
            self.recibir()?;
            if let Some(fin) = self.entrada[..self.hay].windows(2).position(|w| w == b"\r\n") {
                let ok = self.entrada[..fin].starts_with(b"OK");
                self.entrada.copy_within(fin + 2..self.hay, 0);
                self.hay -= fin + 2;
                if !ok {
                    return Err(Falla::Rechazo);
                }
                return self.mandar(b"BEGIN\r\n");
            }
            if kernel::monotonic_ns() > limite {
                return Err(Falla::Conexion(kernel::ETIMEDOUT));
            }
            kernel::sleep_ns(200_000);
        }
    }

    /// Manda el pedido y espera su respuesta: da el cuerpo (y dónde empieza en el mensaje,
    /// para las alineaciones), copiado en `cuerpo`.
    pub fn llamar(&mut self, p: &mut Pedido) -> Result<(usize, usize), Falla> {
        if p.roto {
            return Err(Falla::PedidoLargo);
        }
        self.serie += 1;
        let serie = self.serie;
        let mut copia = [0u8; MAX_PEDIDO];
        let b = p.listo(serie);
        let n = b.len();
        copia[..n].copy_from_slice(b);
        self.mandar(&copia[..n])?;
        let limite = kernel::monotonic_ns() + ESPERA_NS;
        loop {
            // Cada mensaje entero que llegó: el que responde a este pedido se queda al
            // principio de la entrada; los demás (avisos) se descartan.
            while let Some(c) = cabecera(&self.entrada[..self.hay]) {
                if c.largo > ENTRADA {
                    return Err(Falla::Respuesta);
                }
                if c.largo > self.hay {
                    break;
                }
                if (c.tipo == 2 || c.tipo == 3) && c.responde_a == serie {
                    if c.tipo == 3 {
                        self.descartar(c.largo);
                        return Err(Falla::Error);
                    }
                    return Ok((c.cuerpo, c.largo));
                }
                self.descartar(c.largo);
            }
            self.recibir()?;
            if kernel::monotonic_ns() > limite {
                return Err(Falla::Conexion(kernel::ETIMEDOUT));
            }
            kernel::sleep_ns(100_000);
        }
    }

    /// El cuerpo de la última respuesta (lo que dio `llamar`): para leerlo.
    pub fn lector(&self, (cuerpo, largo): (usize, usize)) -> Lector<'_> {
        Lector { b: &self.entrada[cuerpo..largo], i: 0, base: cuerpo }
    }

    /// Saca de la entrada la respuesta ya leída.
    pub fn soltar(&mut self, (_, largo): (usize, usize)) {
        self.descartar(largo);
    }

    fn descartar(&mut self, n: usize) {
        self.entrada.copy_within(n..self.hay, 0);
        self.hay -= n;
    }

    fn mandar(&mut self, b: &[u8]) -> Result<(), Falla> {
        let mut hecho = 0;
        while hecho < b.len() {
            match kernel::enviar_con_fd(self.fd, &b[hecho..], None) {
                Ok(n) => hecho += n,
                Err(kernel::Errno(kernel::EAGAIN)) => kernel::sleep_ns(100_000),
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
        Ok(())
    }

    fn recibir(&mut self) -> Result<(), Falla> {
        loop {
            let mut fds = [-1; kernel::MAX_FD_RECIBIDOS];
            let libre = &mut self.entrada[self.hay..];
            if libre.is_empty() {
                return Ok(());
            }
            match kernel::recibir_con_fds(self.fd, libre, &mut fds) {
                Ok((0, _)) => return Err(Falla::Conexion(0)),
                Ok((n, k)) => {
                    self.hay += n;
                    for &f in &fds[..k] {
                        let _ = kernel::close(f);
                    }
                }
                Err(kernel::Errno(kernel::EAGAIN)) => return Ok(()),
                Err(e) => return Err(Falla::Conexion(e.0)),
            }
        }
    }
}

impl Drop for Conexion {
    fn drop(&mut self) {
        let _ = kernel::close(self.fd);
    }
}

/// `n` en decimal, en `buf`: da cuántos dígitos.
fn decimal(mut n: u32, buf: &mut [u8; 10]) -> usize {
    let mut tmp = [0u8; 10];
    let mut k = 0;
    loop {
        tmp[k] = b'0' + (n % 10) as u8;
        k += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for i in 0..k {
        buf[i] = tmp[k - 1 - i];
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_ruta_de_la_direccion() {
        assert_eq!(ruta_de(b"unix:path=/run/user/1000/bus,guid=da6b"), Some(&b"/run/user/1000/bus"[..]));
        assert_eq!(ruta_de(b"unix:path=/run/user/1000/at-spi/bus"), Some(&b"/run/user/1000/at-spi/bus"[..]));
        assert_eq!(ruta_de(b"tcp:host=x,port=1"), None);
        assert_eq!(ruta_de(b"unix:abstract=/tmp/x"), None);
    }

    #[test]
    fn el_pedido_y_su_cabecera_se_entienden() {
        let mut p = Pedido::llamada(b"org.a11y.Bus", b"/org/a11y/bus", b"org.a11y.Bus", b"GetAddress", b"u");
        p.u32(7);
        let b = p.listo(5);
        assert_eq!(&b[..4], &[b'l', 1, 0, 1]);
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 5, "el número");
        let c = cabecera(b).expect("se lee");
        assert_eq!(c.tipo, 1);
        assert_eq!(c.largo, b.len());
        assert_eq!(c.cuerpo % 8, 0, "el cuerpo empieza alineado a 8");
        assert_eq!(u32::from_le_bytes(b[c.cuerpo..c.cuerpo + 4].try_into().unwrap()), 7);
    }

    #[test]
    fn el_lector_respeta_las_alineaciones() {
        // Un byte, después un número (alineado a 4) y un texto.
        let mut b = [0u8; 32];
        b[0] = 9;
        b[4..8].copy_from_slice(&42u32.to_le_bytes());
        b[8..12].copy_from_slice(&3u32.to_le_bytes());
        b[12..15].copy_from_slice(b"uno");
        let mut l = Lector { b: &b, i: 0, base: 0 };
        assert_eq!(l.byte(), Some(9));
        assert_eq!(l.u32(), Some(42));
        assert_eq!(l.texto(), Some(&b"uno"[..]));
    }

    #[test]
    fn el_numero_en_decimal() {
        let mut b = [0u8; 10];
        let n = decimal(1000, &mut b);
        assert_eq!(&b[..n], b"1000");
        let n = decimal(0, &mut b);
        assert_eq!(&b[..n], b"0");
    }
}
