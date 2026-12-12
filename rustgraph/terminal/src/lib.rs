//! rustgraph-terminal: una terminal dentro de la app (como las de los IDE).
//!
//! - **La grilla:** celdas de un carácter con su color y estilo, en la memoria que da la app
//!   ([`bytes_memoria`]); la pantalla, el historial (un anillo: lo más viejo se pisa) y la
//!   pantalla alternativa (la que usan los programas de pantalla completa).
//! - **Lo que llega** (`ansi.rs`): texto UTF-8 y las órdenes de terminal más usadas (mover el
//!   cursor, borrar, colores de 16, 256 y 24 bits, zona de desplazamiento, pantalla alternativa,
//!   preguntas por la posición del cursor). Lo que no entiende, lo saltea.
//! - **Lo que sale** (`teclas.rs`): las teclas como las espera un programa de terminal.
//! - **El dibujo** (`dibujo.rs`): con la letra monoespaciada y los colores del tema.
//!
//! La terminal no lanza programas: la app los conecta (por ejemplo con `kernel::proceso::Pty`)
//! y le pasa lo que lee con [`Terminal::recibir`], y escribe lo que [`Terminal::para_enviar`]
//! le da.
#![no_std]

use rustgraph_teclado::Teclado;

mod ansi;
mod dibujo;
mod teclas;

pub use dibujo::{color_ansi, medida_para, ALTO_FILA};

/// Estilos de una celda (se combinan).
pub mod estilo {
    pub const NEGRITA: u8 = 1;
    pub const TENUE: u8 = 2;
    pub const CURSIVA: u8 = 4;
    pub const SUBRAYADO: u8 = 8;
    pub const INVERSO: u8 = 16;
}

/// El color de una celda.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Color {
    /// El del tema (texto o fondo).
    Defecto,
    /// Uno de los 256 de terminal (0–15: los de siempre; 16–231: el cubo; 232–255: grises).
    Indice(u8),
    Rgb(u8, u8, u8),
}

/// Un lugar de la grilla.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Celda {
    pub c: char,
    pub frente: Color,
    pub fondo: Color,
    pub estilo: u8,
}

pub const CELDA_VACIA: Celda = Celda { c: ' ', frente: Color::Defecto, fondo: Color::Defecto, estilo: 0 };

/// El tope de lo que la terminal guarda para mandar al programa (teclas y respuestas).
/// Lo que se junta para mandar al programa (teclas, respuestas y lo pegado).
pub const MAX_ENVIO: usize = 16 * 1024;
/// El largo máximo del título que pone el programa.
pub const MAX_TITULO: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorTerminal {
    /// La memoria no alcanza para la pantalla y la pantalla alternativa.
    NoEntra { necesario: usize, capacidad: usize },
    /// Ancho o alto cero, o más de lo que cabe en un `u16`.
    Medida,
}

/// Celdas que necesita una terminal de `ancho` × `alto` con `historial` líneas guardadas.
pub const fn celdas_memoria(ancho: u16, alto: u16, historial: u32) -> usize {
    // La pantalla alternativa más el anillo (la pantalla y el historial).
    ancho as usize * (alto as usize * 2 + historial as usize)
}

/// Bytes de memoria para [`celdas_memoria`] celdas.
pub const fn bytes_memoria(ancho: u16, alto: u16, historial: u32) -> usize {
    celdas_memoria(ancho, alto, historial) * core::mem::size_of::<Celda>()
}

/// Atributos con que se escribe.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Atributos {
    pub(crate) frente: Color,
    pub(crate) fondo: Color,
    pub(crate) estilo: u8,
}

const ATRIBUTOS_BASE: Atributos = Atributos { frente: Color::Defecto, fondo: Color::Defecto, estilo: 0 };

/// La posición y los atributos guardados (ESC 7 / ESC 8).
#[derive(Copy, Clone, Debug)]
pub(crate) struct Guardado {
    pub(crate) cx: u16,
    pub(crate) cy: u16,
    pub(crate) attr: Atributos,
}

pub struct Terminal<'a> {
    celdas: &'a mut [Celda],
    pub(crate) ancho: u16,
    pub(crate) alto: u16,
    /// Filas del anillo (pantalla + historial).
    filas_anillo: u32,
    /// Fila del anillo donde empieza la pantalla.
    base: u32,
    /// Cuántas líneas de historial valen.
    pub(crate) en_historial: u32,
    /// Escribiendo en la pantalla alternativa.
    pub(crate) alterna: bool,
    pub(crate) cx: u16,
    pub(crate) cy: u16,
    /// Se escribió en la última columna: el salto se hace con el próximo carácter.
    pub(crate) salto_pendiente: bool,
    pub(crate) attr: Atributos,
    pub(crate) guardado: Guardado,
    /// La zona que se desplaza (filas, inclusive).
    pub(crate) arriba: u16,
    pub(crate) abajo: u16,
    pub(crate) cursor_visible: bool,
    /// Las flechas mandan `ESC O A` en vez de `ESC [ A` (lo pide el programa).
    pub(crate) teclas_app: bool,
    pub(crate) lector: ansi::Lector,
    envio: [u8; MAX_ENVIO],
    n_envio: usize,
    /// Se perdió algo para enviar porque no había lugar.
    pub(crate) envio_perdido: bool,
    pub(crate) titulo: [u8; MAX_TITULO],
    pub(crate) n_titulo: usize,
    /// Cuántas líneas hacia atrás se está mirando el historial (0: la pantalla).
    pub(crate) vista: u32,
    pub teclado: Teclado,
    /// El portapapeles compartido (lo da la app): Ctrl+Mayús+V lo pega.
    pub compartido: Option<&'a rustgraph_portapapeles::Portapapeles>,
    /// El último problema al pegar (`NO_ENTRA`: más de lo que entra para mandar de una vez).
    pub error_portapapeles: Option<rustgraph_portapapeles::Errno>,
    pub foco: bool,
    /// Cambia con cada cambio de lo que se ve (para saber si redibujar).
    pub(crate) version: u64,
}

impl<'a> Terminal<'a> {
    /// Una terminal de `ancho` × `alto` sobre `celdas`; lo que sobra después de la pantalla y
    /// la pantalla alternativa es historial.
    pub fn nueva(celdas: &'a mut [Celda], ancho: u16, alto: u16) -> Result<Self, ErrorTerminal> {
        if ancho == 0 || alto == 0 {
            return Err(ErrorTerminal::Medida);
        }
        let necesario = celdas_memoria(ancho, alto, 0);
        if celdas.len() < necesario {
            return Err(ErrorTerminal::NoEntra { necesario, capacidad: celdas.len() });
        }
        let filas_anillo = (celdas.len() / ancho as usize - alto as usize) as u32;
        let mut t = Terminal {
            celdas,
            ancho,
            alto,
            filas_anillo,
            base: 0,
            en_historial: 0,
            alterna: false,
            cx: 0,
            cy: 0,
            salto_pendiente: false,
            attr: ATRIBUTOS_BASE,
            guardado: Guardado { cx: 0, cy: 0, attr: ATRIBUTOS_BASE },
            arriba: 0,
            abajo: alto - 1,
            cursor_visible: true,
            teclas_app: false,
            lector: ansi::Lector::nuevo(),
            envio: [0; MAX_ENVIO],
            n_envio: 0,
            envio_perdido: false,
            titulo: [0; MAX_TITULO],
            n_titulo: 0,
            vista: 0,
            teclado: Teclado::nuevo(rustgraph_teclado::Distribucion::Us),
            compartido: None,
            error_portapapeles: None,
            foco: false,
            version: 0,
        };
        t.reiniciar();
        Ok(t)
    }

    /// Vuelve al estado del comienzo (ESC c): pantalla e historial en blanco.
    pub fn reiniciar(&mut self) {
        for c in self.celdas.iter_mut() {
            *c = CELDA_VACIA;
        }
        self.base = 0;
        self.en_historial = 0;
        self.alterna = false;
        self.cx = 0;
        self.cy = 0;
        self.salto_pendiente = false;
        self.attr = ATRIBUTOS_BASE;
        self.arriba = 0;
        self.abajo = self.alto - 1;
        self.cursor_visible = true;
        self.teclas_app = false;
        self.vista = 0;
        self.version += 1;
    }

    pub const fn ancho(&self) -> u16 {
        self.ancho
    }

    pub const fn alto(&self) -> u16 {
        self.alto
    }

    /// El cursor: (columna, fila), desde 0.
    pub const fn cursor(&self) -> (u16, u16) {
        (self.cx, self.cy)
    }

    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Las líneas de historial guardadas.
    pub const fn lineas_historial(&self) -> u32 {
        self.en_historial
    }

    /// El título que puso el programa (vacío si ninguno).
    pub fn titulo(&self) -> &[u8] {
        &self.titulo[..self.n_titulo]
    }

    /// Cambia el tamaño. La pantalla y el historial se borran (el programa vuelve a dibujar al
    /// recibir el aviso del cambio de tamaño). `Err` si no entra en la memoria.
    pub fn redimensionar(&mut self, ancho: u16, alto: u16) -> Result<(), ErrorTerminal> {
        if ancho == 0 || alto == 0 {
            return Err(ErrorTerminal::Medida);
        }
        let necesario = celdas_memoria(ancho, alto, 0);
        if self.celdas.len() < necesario {
            return Err(ErrorTerminal::NoEntra { necesario, capacidad: self.celdas.len() });
        }
        self.ancho = ancho;
        self.alto = alto;
        self.filas_anillo = (self.celdas.len() / ancho as usize - alto as usize) as u32;
        self.reiniciar();
        Ok(())
    }

    // ── La grilla ────────────────────────────────────────────────────

    /// El comienzo (en `celdas`) de la fila `y` de la pantalla.
    fn inicio_fila(&self, y: u16) -> usize {
        let a = self.ancho as usize;
        if self.alterna {
            y as usize * a
        } else {
            let fila = (self.base + y as u32) % self.filas_anillo;
            (self.alto as usize + fila as usize) * a
        }
    }

    /// La fila `y` de la pantalla.
    pub fn fila(&self, y: u16) -> &[Celda] {
        let i = self.inicio_fila(y);
        &self.celdas[i..i + self.ancho as usize]
    }

    pub(crate) fn fila_mut(&mut self, y: u16) -> &mut [Celda] {
        let i = self.inicio_fila(y);
        let a = self.ancho as usize;
        &mut self.celdas[i..i + a]
    }

    /// La línea `h` del historial (1 = la más nueva, justo encima de la pantalla).
    pub fn fila_historial(&self, h: u32) -> Option<&[Celda]> {
        if h == 0 || h > self.en_historial {
            return None;
        }
        let fila = (self.base + self.filas_anillo - h) % self.filas_anillo;
        let i = (self.alto as usize + fila as usize) * self.ancho as usize;
        Some(&self.celdas[i..i + self.ancho as usize])
    }

    /// Una celda en blanco con el fondo actual (así borran las terminales).
    pub(crate) fn blanco(&self) -> Celda {
        Celda { fondo: self.attr.fondo, ..CELDA_VACIA }
    }

    pub(crate) fn borrar_fila(&mut self, y: u16, desde: u16, hasta: u16) {
        let b = self.blanco();
        let hasta = hasta.min(self.ancho);
        for c in &mut self.fila_mut(y)[desde as usize..hasta as usize] {
            *c = b;
        }
    }

    /// Copia la fila `de` sobre la fila `a` (de la pantalla).
    pub(crate) fn copiar_fila(&mut self, de: u16, a: u16) {
        let (i, j, n) = (self.inicio_fila(de), self.inicio_fila(a), self.ancho as usize);
        self.celdas.copy_within(i..i + n, j);
    }

    /// Sube `n` líneas la zona de desplazamiento; abajo quedan líneas en blanco. Si la zona es
    /// la pantalla entera (y no la alternativa), lo que sale por arriba va al historial.
    pub(crate) fn subir(&mut self, n: u16) {
        let n = n.min(self.abajo - self.arriba + 1);
        if self.arriba == 0 && self.abajo == self.alto - 1 && !self.alterna {
            for _ in 0..n {
                self.base = (self.base + 1) % self.filas_anillo;
                self.en_historial = (self.en_historial + 1).min(self.filas_anillo - self.alto as u32);
                self.borrar_fila(self.alto - 1, 0, self.ancho);
            }
            if self.vista > 0 {
                // Quien mira el historial sigue viendo lo mismo.
                self.vista = (self.vista + n as u32).min(self.en_historial);
            }
        } else {
            for y in self.arriba..=self.abajo - n {
                self.copiar_fila(y + n, y);
            }
            for y in self.abajo + 1 - n..=self.abajo {
                self.borrar_fila(y, 0, self.ancho);
            }
        }
    }

    /// Baja `n` líneas la zona de desplazamiento; arriba quedan líneas en blanco.
    pub(crate) fn bajar(&mut self, n: u16) {
        let n = n.min(self.abajo - self.arriba + 1);
        for y in (self.arriba + n..=self.abajo).rev() {
            self.copiar_fila(y - n, y);
        }
        for y in self.arriba..self.arriba + n {
            self.borrar_fila(y, 0, self.ancho);
        }
    }

    /// Pasa a la pantalla alternativa (o vuelve), guardando y recuperando el cursor.
    pub(crate) fn pantalla_alterna(&mut self, si: bool) {
        if si == self.alterna {
            return;
        }
        if si {
            self.guardado = Guardado { cx: self.cx, cy: self.cy, attr: self.attr };
            self.alterna = true;
            for y in 0..self.alto {
                self.borrar_fila(y, 0, self.ancho);
            }
        } else {
            self.alterna = false;
            self.cx = self.guardado.cx.min(self.ancho - 1);
            self.cy = self.guardado.cy.min(self.alto - 1);
            self.attr = self.guardado.attr;
        }
        self.salto_pendiente = false;
    }

    // ── Escribir ─────────────────────────────────────────────────────

    /// Escribe un carácter en el cursor y avanza.
    pub(crate) fn imprimir(&mut self, c: char) {
        if self.salto_pendiente {
            self.cx = 0;
            self.nueva_linea();
            self.salto_pendiente = false;
        }
        let celda = Celda { c, frente: self.attr.frente, fondo: self.attr.fondo, estilo: self.attr.estilo };
        let x = self.cx as usize;
        let y = self.cy;
        self.fila_mut(y)[x] = celda;
        if self.cx + 1 >= self.ancho {
            self.salto_pendiente = true;
        } else {
            self.cx += 1;
        }
    }

    /// Baja una línea (con desplazamiento si está al fondo de la zona).
    pub(crate) fn nueva_linea(&mut self) {
        if self.cy == self.abajo {
            self.subir(1);
        } else if self.cy + 1 < self.alto {
            self.cy += 1;
        }
    }

    /// Lo que mandó el programa: se interpreta y queda en la grilla.
    pub fn recibir(&mut self, datos: &[u8]) {
        for &b in datos {
            self.byte(b);
        }
        self.version += 1;
    }

    // ── Lo que va al programa ────────────────────────────────────────

    /// Guarda bytes para mandar al programa. `false` si no había lugar (se pierden).
    pub(crate) fn enviar(&mut self, b: &[u8]) -> bool {
        if self.n_envio + b.len() > MAX_ENVIO {
            self.envio_perdido = true;
            return false;
        }
        self.envio[self.n_envio..self.n_envio + b.len()].copy_from_slice(b);
        self.n_envio += b.len();
        true
    }

    /// Pega el portapapeles compartido (va al programa como si se escribiera). `false` si no hay
    /// portapapeles, está vacío o no entra (se dice en `error_portapapeles`).
    pub fn pegar(&mut self) -> bool {
        let Some(p) = self.compartido else { return false };
        match p.pegar(&mut self.envio[self.n_envio..]) {
            Ok(n) => {
                self.n_envio += n;
                self.error_portapapeles = None;
                n > 0
            }
            Err(e) => {
                self.error_portapapeles = Some(e);
                false
            }
        }
    }

    /// Lo que hay que escribir al programa (teclas y respuestas). Después, [`enviado`].
    pub fn para_enviar(&self) -> &[u8] {
        &self.envio[..self.n_envio]
    }

    /// Ya se escribieron los primeros `n` bytes de [`para_enviar`].
    pub fn enviado(&mut self, n: usize) {
        let n = n.min(self.n_envio);
        self.envio.copy_within(n..self.n_envio, 0);
        self.n_envio -= n;
    }

    /// ¿Se perdió algo para enviar por falta de lugar? (Lo dice una vez.)
    pub fn se_perdio_envio(&mut self) -> bool {
        core::mem::take(&mut self.envio_perdido)
    }

    /// Mira el historial: `lineas` hacia atrás (positivo) o hacia adelante.
    pub fn desplazar(&mut self, lineas: i32) {
        let v = self.vista as i64 + lineas as i64;
        self.vista = v.clamp(0, self.en_historial as i64) as u32;
        self.version += 1;
    }

    /// Cuántas líneas hacia atrás se está mirando.
    pub const fn vista(&self) -> u32 {
        self.vista
    }

    /// El texto de la fila `y` de la pantalla (sin los blancos del final), en UTF-8.
    pub fn texto_fila(&self, y: u16, salida: &mut [u8]) -> usize {
        let fila = self.fila(y);
        let fin = fila.iter().rposition(|c| c.c != ' ').map_or(0, |i| i + 1);
        let mut n = 0;
        for c in &fila[..fin] {
            let mut b = [0u8; 4];
            let s = c.c.encode_utf8(&mut b);
            if n + s.len() > salida.len() {
                break;
            }
            salida[n..n + s.len()].copy_from_slice(s.as_bytes());
            n += s.len();
        }
        n
    }
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    extern crate std;
    use std::string::String;
    use std::vec::Vec;

    pub(crate) fn memoria(ancho: u16, alto: u16, historial: u32) -> Vec<Celda> {
        std::vec![CELDA_VACIA; celdas_memoria(ancho, alto, historial)]
    }

    pub(crate) fn fila(t: &Terminal, y: u16) -> String {
        let mut b = [0u8; 512];
        let n = t.texto_fila(y, &mut b);
        String::from(core::str::from_utf8(&b[..n]).unwrap())
    }

    #[test]
    fn memoria_y_medidas() {
        let mut m = memoria(10, 3, 5);
        let t = Terminal::nueva(&mut m, 10, 3).unwrap();
        assert_eq!(t.filas_anillo, 8);
        let mut chica = memoria(10, 3, 0);
        assert!(Terminal::nueva(&mut chica[..59], 10, 3).is_err());
        assert_eq!(Terminal::nueva(&mut chica, 0, 3).err(), Some(ErrorTerminal::Medida));
        assert_eq!(bytes_memoria(80, 24, 1000), 80 * (48 + 1000) * core::mem::size_of::<Celda>());
    }

    #[test]
    fn escribe_salta_y_guarda_historial() {
        let mut m = memoria(5, 2, 3);
        let mut t = Terminal::nueva(&mut m, 5, 2).unwrap();
        t.recibir(b"uno\r\ndos\r\ntres\r\n");
        assert_eq!(fila(&t, 0), "tres");
        assert_eq!(fila(&t, 1), "");
        assert_eq!(t.lineas_historial(), 2);
        assert_eq!(t.fila_historial(1).unwrap()[0].c, 'd');
        assert_eq!(t.fila_historial(2).unwrap()[0].c, 'u');
        // La línea larga sigue abajo (el salto se hace con el próximo carácter).
        t.recibir(b"abcdefg");
        assert_eq!(fila(&t, 0), "abcde");
        assert_eq!(fila(&t, 1), "fg");
        // El anillo: el historial no pasa de 3 líneas.
        t.recibir(b"\r\n1\r\n2\r\n3\r\n4");
        assert_eq!(t.lineas_historial(), 3);
        assert_eq!(fila(&t, 1), "4");
    }

    #[test]
    fn para_enviar_y_su_tope() {
        let mut m = memoria(5, 2, 0);
        let mut t = Terminal::nueva(&mut m, 5, 2).unwrap();
        assert!(t.enviar(b"ab"));
        assert_eq!(t.para_enviar(), b"ab");
        t.enviado(1);
        assert_eq!(t.para_enviar(), b"b");
        assert!(!t.enviar(&[0; MAX_ENVIO]));
        assert!(t.se_perdio_envio());
        assert!(!t.se_perdio_envio());
    }
}
