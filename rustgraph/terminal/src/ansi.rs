//! **Lo que manda el programa:** texto UTF-8 y órdenes de terminal (las secuencias que empiezan
//! con ESC). Se lee byte a byte, así no importa cómo llegan cortados los datos. Lo que no se
//! entiende se saltea.

use super::{estilo, Atributos, Color, Guardado, Terminal, MAX_TITULO};

/// Cuántos números puede tener una orden (`ESC [ 1 ; 2 ; 3 m`).
const MAX_NUMEROS: usize = 16;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Paso {
    Texto,
    Esc,
    /// `ESC [`: números y la letra final.
    Csi,
    /// `ESC ]`: un texto (el título) hasta BEL o `ESC \`.
    Osc,
    OscEsc,
    /// `ESC (` y parecidos: se saltea el byte que sigue.
    Saltar,
}

pub(crate) struct Lector {
    paso: Paso,
    numeros: [u16; MAX_NUMEROS],
    n: usize,
    /// `ESC [ ?`: modos privados.
    privado: bool,
    /// UTF-8 a medias.
    utf: u32,
    faltan: u8,
    /// El texto de `ESC ]` (número y texto).
    osc: [u8; MAX_TITULO + 4],
    n_osc: usize,
}

impl Lector {
    pub(crate) const fn nuevo() -> Self {
        Self { paso: Paso::Texto, numeros: [0; MAX_NUMEROS], n: 0, privado: false, utf: 0, faltan: 0, osc: [0; MAX_TITULO + 4], n_osc: 0 }
    }

    /// El número `i` de la orden, o `defecto` si no está o es 0.
    fn num(&self, i: usize, defecto: u16) -> u16 {
        if i < self.n && self.numeros[i] != 0 { self.numeros[i] } else { defecto }
    }
}

impl Terminal<'_> {
    pub(crate) fn byte(&mut self, b: u8) {
        match self.lector.paso {
            Paso::Texto => self.texto(b),
            Paso::Esc => self.esc(b),
            Paso::Csi => self.csi(b),
            Paso::Osc => match b {
                0x07 => self.fin_osc(),
                0x1B => self.lector.paso = Paso::OscEsc,
                _ => {
                    let l = &mut self.lector;
                    if l.n_osc < l.osc.len() {
                        l.osc[l.n_osc] = b;
                        l.n_osc += 1;
                    }
                }
            },
            Paso::OscEsc => {
                // `ESC \` cierra; cualquier otra cosa también (y se lee de nuevo).
                self.fin_osc();
                if b != b'\\' {
                    self.byte(b);
                }
            }
            Paso::Saltar => self.lector.paso = Paso::Texto,
        }
    }

    fn texto(&mut self, b: u8) {
        let l = &mut self.lector;
        if l.faltan > 0 {
            if b & 0xC0 == 0x80 {
                l.utf = (l.utf << 6) | (b & 0x3F) as u32;
                l.faltan -= 1;
                if l.faltan == 0 {
                    let c = char::from_u32(l.utf).unwrap_or('\u{FFFD}');
                    self.imprimir(c);
                }
                return;
            }
            // Cortado: se marca y se lee el byte de nuevo.
            l.faltan = 0;
            self.imprimir('\u{FFFD}');
        }
        match b {
            0x1B => {
                self.lector.paso = Paso::Esc;
            }
            b'\r' => {
                self.cx = 0;
                self.salto_pendiente = false;
            }
            b'\n' | 0x0B | 0x0C => {
                self.nueva_linea();
                self.salto_pendiente = false;
            }
            0x08 => {
                if self.salto_pendiente {
                    self.salto_pendiente = false;
                } else if self.cx > 0 {
                    self.cx -= 1;
                }
            }
            b'\t' => {
                self.cx = ((self.cx / 8 + 1) * 8).min(self.ancho - 1);
                self.salto_pendiente = false;
            }
            0x00..=0x1F | 0x7F => {} // BEL y los demás controles: nada.
            0x20..=0x7E => self.imprimir(b as char),
            0xC0..=0xDF => self.utf8(b & 0x1F, 1),
            0xE0..=0xEF => self.utf8(b & 0x0F, 2),
            0xF0..=0xF7 => self.utf8(b & 0x07, 3),
            _ => self.imprimir('\u{FFFD}'),
        }
    }

    fn utf8(&mut self, inicio: u8, faltan: u8) {
        self.lector.utf = inicio as u32;
        self.lector.faltan = faltan;
    }

    fn esc(&mut self, b: u8) {
        self.lector.paso = Paso::Texto;
        match b {
            b'[' => {
                let l = &mut self.lector;
                l.paso = Paso::Csi;
                l.n = 0;
                l.numeros = [0; MAX_NUMEROS];
                l.privado = false;
            }
            b']' => {
                self.lector.paso = Paso::Osc;
                self.lector.n_osc = 0;
            }
            b'(' | b')' | b'*' | b'+' | b'#' | b'%' => self.lector.paso = Paso::Saltar,
            b'7' => self.guardado = Guardado { cx: self.cx, cy: self.cy, attr: self.attr },
            b'8' => self.recuperar(),
            b'D' => self.nueva_linea(),
            b'E' => {
                self.cx = 0;
                self.nueva_linea();
            }
            b'M' => {
                // Sube el cursor; arriba de la zona, la zona baja.
                if self.cy == self.arriba {
                    self.bajar(1);
                } else if self.cy > 0 {
                    self.cy -= 1;
                }
            }
            b'c' => self.reiniciar(),
            b'=' => self.teclas_app = true,
            b'>' => self.teclas_app = false,
            _ => {}
        }
    }

    fn recuperar(&mut self) {
        let g = self.guardado;
        self.cx = g.cx.min(self.ancho - 1);
        self.cy = g.cy.min(self.alto - 1);
        self.attr = g.attr;
        self.salto_pendiente = false;
    }

    fn fin_osc(&mut self) {
        self.lector.paso = Paso::Texto;
        // `0;título` o `2;título`.
        let l = &self.lector;
        let t = &l.osc[..l.n_osc];
        if let Some(p) = t.iter().position(|&b| b == b';') {
            if &t[..p] == b"0" || &t[..p] == b"2" {
                let titulo = &t[p + 1..];
                let mut copia = [0u8; MAX_TITULO];
                let n = if titulo.len() <= MAX_TITULO {
                    copia[..titulo.len()].copy_from_slice(titulo);
                    titulo.len()
                } else {
                    // No entra: lo que entra, sin partir una letra UTF-8, y «…» (se ve que falta).
                    const PUNTOS: &[u8] = "…".as_bytes();
                    let mut n = MAX_TITULO - PUNTOS.len();
                    while n > 0 && titulo[n] & 0xC0 == 0x80 {
                        n -= 1;
                    }
                    copia[..n].copy_from_slice(&titulo[..n]);
                    copia[n..n + PUNTOS.len()].copy_from_slice(PUNTOS);
                    n + PUNTOS.len()
                };
                self.titulo[..n].copy_from_slice(&copia[..n]);
                self.n_titulo = n;
            }
        }
    }

    fn csi(&mut self, b: u8) {
        match b {
            b'0'..=b'9' => {
                let l = &mut self.lector;
                if l.n == 0 {
                    l.n = 1;
                }
                if l.n <= MAX_NUMEROS {
                    let v = &mut l.numeros[l.n - 1];
                    *v = v.saturating_mul(10).saturating_add((b - b'0') as u16);
                }
            }
            b';' | b':' => {
                let l = &mut self.lector;
                if l.n == 0 {
                    l.n = 1;
                }
                l.n = (l.n + 1).min(MAX_NUMEROS + 1);
            }
            b'?' | b'>' | b'=' => self.lector.privado = true,
            0x20..=0x2F => {} // intermedios: se ignoran
            0x40..=0x7E => {
                self.lector.paso = Paso::Texto;
                self.lector.n = self.lector.n.min(MAX_NUMEROS);
                self.orden(b);
            }
            0x1B => self.lector.paso = Paso::Esc,
            _ => self.lector.paso = Paso::Texto,
        }
    }

    /// Una orden `ESC [ … letra`.
    fn orden(&mut self, letra: u8) {
        let n1 = self.lector.num(0, 1);
        let (ancho, alto) = (self.ancho, self.alto);
        if self.lector.privado {
            match letra {
                b'h' | b'l' => self.modos(letra == b'h'),
                _ => {}
            }
            return;
        }
        self.salto_pendiente = false;
        match letra {
            b'A' => self.cy = self.cy.saturating_sub(n1).max(if self.cy >= self.arriba { self.arriba } else { 0 }),
            b'B' | b'e' => self.cy = (self.cy + n1).min(if self.cy <= self.abajo { self.abajo } else { alto - 1 }),
            b'C' | b'a' => self.cx = (self.cx + n1).min(ancho - 1),
            b'D' => self.cx = self.cx.saturating_sub(n1),
            b'E' => {
                self.cy = (self.cy + n1).min(alto - 1);
                self.cx = 0;
            }
            b'F' => {
                self.cy = self.cy.saturating_sub(n1);
                self.cx = 0;
            }
            b'G' | b'`' => self.cx = (n1 - 1).min(ancho - 1),
            b'd' => self.cy = (n1 - 1).min(alto - 1),
            b'H' | b'f' => {
                self.cy = (self.lector.num(0, 1) - 1).min(alto - 1);
                self.cx = (self.lector.num(1, 1) - 1).min(ancho - 1);
            }
            b'J' => {
                let (cx, cy) = (self.cx, self.cy);
                match self.lector.num(0, 0) {
                    0 => {
                        self.borrar_fila(cy, cx, ancho);
                        for y in cy + 1..alto {
                            self.borrar_fila(y, 0, ancho);
                        }
                    }
                    1 => {
                        for y in 0..cy {
                            self.borrar_fila(y, 0, ancho);
                        }
                        self.borrar_fila(cy, 0, cx + 1);
                    }
                    2 | 3 => {
                        for y in 0..alto {
                            self.borrar_fila(y, 0, ancho);
                        }
                        if self.lector.num(0, 0) == 3 {
                            self.en_historial = 0;
                            self.vista = 0;
                        }
                    }
                    _ => {}
                }
            }
            b'K' => {
                let (cx, cy) = (self.cx, self.cy);
                match self.lector.num(0, 0) {
                    0 => self.borrar_fila(cy, cx, ancho),
                    1 => self.borrar_fila(cy, 0, cx + 1),
                    2 => self.borrar_fila(cy, 0, ancho),
                    _ => {}
                }
            }
            b'L' | b'M' if self.cy >= self.arriba && self.cy <= self.abajo => {
                // Insertar o borrar líneas: la zona se achica desde el cursor.
                let arriba = self.arriba;
                self.arriba = self.cy;
                if letra == b'L' {
                    self.bajar(n1);
                } else {
                    self.subir_sin_historial(n1);
                }
                self.arriba = arriba;
                self.cx = 0;
            }
            b'P' => {
                let (cx, cy, b) = (self.cx as usize, self.cy, self.blanco());
                let fila = self.fila_mut(cy);
                let n = (n1 as usize).min(fila.len() - cx);
                fila.copy_within(cx + n.., cx);
                let largo = fila.len();
                for c in &mut fila[largo - n..] {
                    *c = b;
                }
            }
            b'@' => {
                let (cx, cy, b) = (self.cx as usize, self.cy, self.blanco());
                let fila = self.fila_mut(cy);
                let n = (n1 as usize).min(fila.len() - cx);
                let largo = fila.len();
                fila.copy_within(cx..largo - n, cx + n);
                for c in &mut fila[cx..cx + n] {
                    *c = b;
                }
            }
            b'X' => {
                let (cx, cy) = (self.cx, self.cy);
                self.borrar_fila(cy, cx, cx.saturating_add(n1));
            }
            b'S' => self.subir_sin_historial(n1),
            b'T' => self.bajar(n1),
            b'm' => self.colores(),
            b'r' => {
                let a = self.lector.num(0, 1) - 1;
                let z = self.lector.num(1, alto) - 1;
                if a < z && z < alto {
                    self.arriba = a;
                    self.abajo = z;
                    self.cx = 0;
                    self.cy = 0;
                }
            }
            b's' => self.guardado = Guardado { cx: self.cx, cy: self.cy, attr: self.attr },
            b'u' => self.recuperar(),
            b'n' => match self.lector.num(0, 0) {
                5 => {
                    self.enviar(b"\x1b[0n");
                }
                6 => {
                    // La posición del cursor: ESC [ fila ; columna R
                    let mut r = [0u8; 16];
                    let mut k = 0;
                    r[k] = 0x1B;
                    r[k + 1] = b'[';
                    k += 2;
                    k += decimal(self.cy as u32 + 1, &mut r[k..]);
                    r[k] = b';';
                    k += 1;
                    k += decimal(self.cx as u32 + 1, &mut r[k..]);
                    r[k] = b'R';
                    self.enviar(&r[..k + 1]);
                }
                _ => {}
            },
            b'c' => {
                self.enviar(b"\x1b[?6c");
            }
            _ => {}
        }
    }

    /// Como `subir`, pero nunca guarda en el historial (órdenes que borran líneas).
    fn subir_sin_historial(&mut self, n: u16) {
        if self.arriba == 0 && self.abajo == self.alto - 1 && !self.alterna {
            // La zona entera: se copia en el lugar en vez de correr el anillo.
            let n = n.min(self.alto);
            for y in 0..self.alto - n {
                self.copiar_fila(y + n, y);
            }
            for y in self.alto - n..self.alto {
                self.borrar_fila(y, 0, self.ancho);
            }
        } else {
            self.subir(n);
        }
    }

    fn modos(&mut self, si: bool) {
        for i in 0..self.lector.n {
            match self.lector.numeros[i] {
                1 => self.teclas_app = si,
                25 => self.cursor_visible = si,
                47 | 1047 | 1049 => self.pantalla_alterna(si),
                _ => {}
            }
        }
    }

    /// `ESC [ … m`: colores y estilos.
    fn colores(&mut self) {
        let l = &self.lector;
        let n = l.n.max(1);
        let nums = l.numeros;
        let mut i = 0;
        while i < n {
            let v = nums[i];
            let a = &mut self.attr;
            match v {
                0 => *a = Atributos { frente: Color::Defecto, fondo: Color::Defecto, estilo: 0 },
                1 => a.estilo |= estilo::NEGRITA,
                2 => a.estilo |= estilo::TENUE,
                3 => a.estilo |= estilo::CURSIVA,
                4 => a.estilo |= estilo::SUBRAYADO,
                7 => a.estilo |= estilo::INVERSO,
                22 => a.estilo &= !(estilo::NEGRITA | estilo::TENUE),
                23 => a.estilo &= !estilo::CURSIVA,
                24 => a.estilo &= !estilo::SUBRAYADO,
                27 => a.estilo &= !estilo::INVERSO,
                30..=37 => a.frente = Color::Indice((v - 30) as u8),
                39 => a.frente = Color::Defecto,
                40..=47 => a.fondo = Color::Indice((v - 40) as u8),
                49 => a.fondo = Color::Defecto,
                90..=97 => a.frente = Color::Indice((v - 90 + 8) as u8),
                100..=107 => a.fondo = Color::Indice((v - 100 + 8) as u8),
                38 | 48 => {
                    // 38;5;n o 38;2;r;g;b
                    let c = match nums.get(i + 1) {
                        Some(5) if i + 2 < n => {
                            let c = Color::Indice(nums[i + 2].min(255) as u8);
                            i += 2;
                            Some(c)
                        }
                        Some(2) if i + 4 < n => {
                            let c = Color::Rgb(nums[i + 2].min(255) as u8, nums[i + 3].min(255) as u8, nums[i + 4].min(255) as u8);
                            i += 4;
                            Some(c)
                        }
                        _ => None,
                    };
                    if let Some(c) = c {
                        if v == 38 {
                            a.frente = c;
                        } else {
                            a.fondo = c;
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// Escribe `v` en decimal; devuelve cuántos bytes.
fn decimal(v: u32, s: &mut [u8]) -> usize {
    let mut d = [0u8; 10];
    let mut k = d.len();
    let mut v = v;
    loop {
        k -= 1;
        d[k] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    let n = d.len() - k;
    s[..n].copy_from_slice(&d[k..]);
    n
}

#[cfg(test)]
mod tests {
    extern crate std;
    use crate::pruebas::{fila, memoria};
    use crate::{estilo, Color, Terminal};

    #[test]
    fn mover_y_borrar() {
        let mut m = memoria(10, 4, 0);
        let mut t = Terminal::nueva(&mut m, 10, 4).unwrap();
        t.recibir(b"0123456789\x1b[2;3Hab\x1b[4;1Hfin");
        assert_eq!(fila(&t, 0), "0123456789");
        assert_eq!(fila(&t, 1), "  ab");
        assert_eq!(fila(&t, 3), "fin");
        // Borrar desde el cursor al final de la línea, y la pantalla.
        t.recibir(b"\x1b[1;5H\x1b[K");
        assert_eq!(fila(&t, 0), "0123");
        t.recibir(b"\x1b[1;2H\x1b[1K");
        assert_eq!(fila(&t, 0), "  23");
        t.recibir(b"\x1b[2J");
        assert!((0..4).all(|y| fila(&t, y).is_empty()));
        // Insertar y borrar caracteres.
        t.recibir(b"\x1b[1;1Habcdef\x1b[1;2H\x1b[2P");
        assert_eq!(fila(&t, 0), "adef");
        t.recibir(b"\x1b[3@");
        assert_eq!(fila(&t, 0), "a   def");
        t.recibir(b"\x1b[1;1H\x1b[2X");
        assert_eq!(fila(&t, 0), "    def");
        // El cursor no se sale.
        t.recibir(b"\x1b[99;99H");
        assert_eq!(t.cursor(), (9, 3));
        t.recibir(b"\x1b[50D\x1b[50A");
        assert_eq!(t.cursor(), (0, 0));
    }

    #[test]
    fn colores_de_16_256_y_24_bits() {
        let mut m = memoria(10, 2, 0);
        let mut t = Terminal::nueva(&mut m, 10, 2).unwrap();
        t.recibir(b"\x1b[1;31ma\x1b[38;5;200;48;2;1;2;3mb\x1b[0;7;94mc\x1b[mn");
        let f = t.fila(0);
        assert_eq!((f[0].frente, f[0].estilo), (Color::Indice(1), estilo::NEGRITA));
        assert_eq!((f[1].frente, f[1].fondo), (Color::Indice(200), Color::Rgb(1, 2, 3)));
        assert_eq!((f[2].frente, f[2].estilo), (Color::Indice(12), estilo::INVERSO));
        assert_eq!((f[3].frente, f[3].fondo, f[3].estilo), (Color::Defecto, Color::Defecto, 0));
    }

    #[test]
    fn zona_de_desplazamiento_y_pantalla_alterna() {
        let mut m = memoria(5, 4, 10);
        let mut t = Terminal::nueva(&mut m, 5, 4).unwrap();
        t.recibir(b"a\r\nb\r\nc\r\nd");
        // Zona: filas 2 y 3. Bajar al fondo y saltar: solo se mueve la zona, sin historial.
        t.recibir(b"\x1b[2;3r\x1b[3;1H\nX");
        assert_eq!((fila(&t, 0), fila(&t, 1), fila(&t, 2), fila(&t, 3)), ("a".into(), "c".into(), "X".into(), "d".into()));
        assert_eq!(t.lineas_historial(), 0);
        t.recibir(b"\x1b[r");
        // La pantalla alternativa: se borra al entrar y al salir vuelve todo.
        t.recibir(b"\x1b[?1049h");
        assert!((0..4).all(|y| fila(&t, y).is_empty()));
        t.recibir(b"\x1b[1;1Hed");
        assert_eq!(fila(&t, 0), "ed");
        t.recibir(b"\x1b[?1049l");
        assert_eq!(fila(&t, 0), "a");
        assert_eq!(fila(&t, 2), "X");
    }

    #[test]
    fn insertar_y_borrar_lineas_e_indice_inverso() {
        let mut m = memoria(3, 4, 5);
        let mut t = Terminal::nueva(&mut m, 3, 4).unwrap();
        t.recibir(b"1\r\n2\r\n3\r\n4\x1b[2;1H\x1b[L");
        assert_eq!((fila(&t, 1), fila(&t, 2), fila(&t, 3)), ("".into(), "2".into(), "3".into()));
        t.recibir(b"\x1b[M");
        assert_eq!((fila(&t, 1), fila(&t, 2), fila(&t, 3)), ("2".into(), "3".into(), "".into()));
        // ESC M arriba de todo: la pantalla baja.
        t.recibir(b"\x1b[1;1H\x1bM");
        assert_eq!((fila(&t, 0), fila(&t, 1)), ("".into(), "1".into()));
        assert_eq!(t.lineas_historial(), 0);
    }

    #[test]
    fn respuestas_titulo_y_utf8_cortado() {
        let mut m = memoria(10, 3, 0);
        let mut t = Terminal::nueva(&mut m, 10, 3).unwrap();
        t.recibir(b"\x1b[2;4H\x1b[6n\x1b[c");
        assert_eq!(t.para_enviar(), b"\x1b[2;4R\x1b[?6c");
        t.recibir(b"\x1b]0;mi t\xc3\xadtulo\x07");
        assert_eq!(t.titulo(), "mi título".as_bytes());
        t.recibir(b"\x1b]2;otro\x1b\\");
        assert_eq!(t.titulo(), b"otro");
        // Un carácter que llega en dos pedazos.
        t.recibir(b"\x1b[3;1H\xc3");
        t.recibir(b"\xb1");
        assert_eq!(fila(&t, 2), "ñ");
        // Uno roto: se marca y sigue.
        t.recibir(b"\xc3x");
        assert_eq!(fila(&t, 2), "ñ\u{FFFD}x");
        // Una orden desconocida no rompe nada.
        t.recibir(b"\x1b[?2004h\x1b[5;7;9zok");
        assert_eq!(fila(&t, 2), "ñ\u{FFFD}xok");
    }

    #[test]
    fn un_titulo_largo_no_parte_letras() {
        let mut m = memoria(10, 4, 0);
        let mut t = Terminal::nueva(&mut m, 10, 4).unwrap();
        let mut orden = std::vec::Vec::from(&b"\x1b]0;"[..]);
        orden.extend("ñ".repeat(40).as_bytes());
        orden.push(7);
        t.recibir(&orden);
        let titulo = core::str::from_utf8(t.titulo()).expect("sigue siendo UTF-8");
        assert_eq!(titulo, std::format!("{}…", "ñ".repeat(30)));
    }
}
