//! Los textos que cambian: lo que la app muestra y va cambiando (una coordenada, una
//! temperatura). Cada texto tiene un nombre; una etiqueta lo muestra con `r.titulo_de("x")`.
//!
//! ```text
//!  la app:      textos.poner("x", format_args!("{}", 12))
//!                              │
//!  la etiqueta: titulo_de("x") ─┘   muestra «12»
//! ```

use core::fmt;
use core::fmt::Write as _;

use rustgraph_logica::director::MAX_TEXTOS;

/// Lo más largo que puede ser un texto, en bytes.
pub const LARGO_TEXTO: usize = 48;

/// Los textos de la app, con su nombre y su valor de ahora.
pub struct Textos {
    /// Los nombres, en el orden en que los dio la app.
    nombres: &'static [&'static str],
    /// Los valores, uno por nombre.
    valores: [[u8; LARGO_TEXTO]; MAX_TEXTOS],
    /// Cuántos bytes ocupa cada valor.
    largos: [usize; MAX_TEXTOS],
    /// Cambió alguno desde la última vez que se mostraron.
    cambio: bool,
}

impl Textos {
    /// Los textos con estos nombres, todos vacíos. Si son más de los que entran, `None`.
    pub fn nuevos(nombres: &'static [&'static str]) -> Option<Textos> {
        if nombres.len() > MAX_TEXTOS {
            return None;
        }
        Some(Textos {
            nombres,
            valores: [[0; LARGO_TEXTO]; MAX_TEXTOS],
            largos: [0; MAX_TEXTOS],
            cambio: false,
        })
    }

    /// Le da un valor nuevo al texto `nombre`:
    /// `textos.poner("x", format_args!("{} mm", 12))`.
    ///
    /// Devuelve `false` si no hay ningún texto con ese nombre o si el valor no entra en
    /// [`LARGO_TEXTO`] bytes (en ese caso queda cortado en una letra entera).
    pub fn poner(&mut self, nombre: &str, valor: fmt::Arguments) -> bool {
        let Some(n) = self.nombres.iter().position(|&x| x == nombre) else {
            return false;
        };
        let mut nuevo = Escritor { buf: [0; LARGO_TEXTO], n: 0, cortado: false };
        let _ = nuevo.write_fmt(valor);
        if nuevo.buf[..nuevo.n] != self.valores[n][..self.largos[n]] {
            self.valores[n] = nuevo.buf;
            self.largos[n] = nuevo.n;
            self.cambio = true;
        }
        !nuevo.cortado
    }

    /// El valor de ahora del texto número `n` ("" si no existe).
    pub fn valor(&self, n: usize) -> &str {
        if n >= self.nombres.len() {
            return "";
        }
        // Siempre se guarda cortado en una letra entera: es UTF-8 válido.
        core::str::from_utf8(&self.valores[n][..self.largos[n]]).unwrap_or("")
    }

    /// Los nombres.
    pub fn nombres(&self) -> &'static [&'static str] {
        self.nombres
    }

    /// Cuántos textos hay.
    pub fn len(&self) -> usize {
        self.nombres.len()
    }

    /// ¿No hay ninguno?
    pub fn is_empty(&self) -> bool {
        self.nombres.is_empty()
    }

    /// Todos los valores, en el orden de los nombres (para el director y el dibujo).
    pub(crate) fn todos(&self) -> [&str; MAX_TEXTOS] {
        let mut r = [""; MAX_TEXTOS];
        for (n, lugar) in r.iter_mut().enumerate().take(self.nombres.len()) {
            *lugar = self.valor(n);
        }
        r
    }

    /// ¿Cambió alguno desde la última vez? Lo pregunta y lo olvida.
    pub(crate) fn tomar_cambio(&mut self) -> bool {
        let c = self.cambio;
        self.cambio = false;
        c
    }
}

/// Escribe en un arreglo fijo, cortando en una letra entera si no entra.
struct Escritor {
    buf: [u8; LARGO_TEXTO],
    n: usize,
    cortado: bool,
}

impl fmt::Write for Escritor {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let libre = LARGO_TEXTO - self.n;
        let mut cabe = s.len().min(libre);
        while !s.is_char_boundary(cabe) {
            cabe -= 1;
        }
        self.buf[self.n..self.n + cabe].copy_from_slice(&s.as_bytes()[..cabe]);
        self.n += cabe;
        if cabe < s.len() {
            self.cortado = true;
            return Err(fmt::Error);
        }
        Ok(())
    }
}
