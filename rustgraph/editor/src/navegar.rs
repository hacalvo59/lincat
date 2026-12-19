//! **Moverse y seleccionar:** por palabras (Ctrl+←/→, con Mayús selecciona), ir a una línea y
//! columna, doble clic (la palabra) y triple clic (la línea), ampliar y achicar la selección
//! (Alt+Mayús+→/←: palabra, lo de adentro de los paréntesis, con los paréntesis, la línea, todo),
//! y la **selección en bloque** (rectangular: Alt+arrastre o Alt+Mayús+↑/↓), donde escribir y
//! borrar se hace en todas sus líneas a la vez.

use super::{de_palabra, Editor, BYTES_PORTAPAPELES};

/// Cuánto puede pasar entre dos clics para que cuenten como doble (o triple).
pub const DOBLE_CLIC_NS: u64 = 450_000_000;
/// Cuántas selecciones recuerda «ampliar» para poder achicar.
const MAX_AMPLIAR: usize = 16;

/// El último clic (para el doble y el triple).
#[derive(Copy, Clone, Default)]
pub(crate) struct Clic {
    pub(crate) pos: usize,
    pub(crate) momento: u64,
    pub(crate) veces: u8,
}

/// La selección en bloque: el ancla y el extremo, en (línea, columna).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Bloque {
    pub(crate) activo: bool,
    pub(crate) ancla: (u32, u32),
    pub(crate) punta: (u32, u32),
}

impl Bloque {
    /// (primera línea, última línea, columna izquierda, columna derecha).
    pub(crate) fn caja(&self) -> (u32, u32, u32, u32) {
        let (a, p) = (self.ancla, self.punta);
        (a.0.min(p.0), a.0.max(p.0), a.1.min(p.1), a.1.max(p.1))
    }
}

/// Lo que recuerda «ampliar».
pub(crate) struct Ampliar {
    pila: [(usize, usize); MAX_AMPLIAR],
    n: usize,
}

impl Ampliar {
    pub(crate) const fn nuevo() -> Self {
        Self { pila: [(0, 0); MAX_AMPLIAR], n: 0 }
    }
}

impl Editor<'_> {
    // ── Palabras ─────────────────────────────────────────────────────

    /// El comienzo de la palabra anterior a `pos` (saltando blancos y signos).
    pub(crate) fn palabra_anterior(&self, pos: usize) -> usize {
        let mut i = pos;
        while i > 0 && !de_palabra(self.buf[i - 1]) && self.buf[i - 1] != b'\n' {
            i -= 1;
        }
        if i == pos && i > 0 && self.buf[i - 1] == b'\n' {
            return i - 1;
        }
        self.inicio_palabra(i)
    }

    /// El final de la palabra siguiente a `pos`.
    pub(crate) fn palabra_siguiente(&self, pos: usize) -> usize {
        let mut i = pos;
        while i < self.n && !de_palabra(self.buf[i]) && self.buf[i] != b'\n' {
            i += 1;
        }
        if i == pos && i < self.n && self.buf[i] == b'\n' {
            return i + 1;
        }
        while i < self.n && de_palabra(self.buf[i]) {
            i += 1;
        }
        i
    }

    /// Lleva el cursor a la línea `linea` y la columna `col` (las dos desde 1).
    pub fn ir_a_linea_columna(&mut self, linea: u32, col: u32) {
        let ini = self.offset_de_linea(linea.saturating_sub(1));
        let p = self.pos_de_columna(ini, col.saturating_sub(1));
        self.col_deseada = None;
        self.ir_a(p, false);
    }

    /// Selecciona la palabra que contiene `pos` (doble clic). Si no hay palabra, el carácter.
    pub fn seleccionar_palabra(&mut self, pos: usize) {
        let mut b = pos;
        while b < self.n && de_palabra(self.buf[b]) {
            b += 1;
        }
        let a = self.inicio_palabra(pos);
        let (a, b) = if a == b { (pos, self.siguiente(pos)) } else { (a, b) };
        self.ir_a(a, false);
        self.ir_a(b, true);
    }

    /// Selecciona la línea entera de `pos`, con su salto (triple clic).
    pub fn seleccionar_linea(&mut self, pos: usize) {
        let a = self.inicio_linea(pos);
        let b = self.fin_linea(pos);
        self.ir_a(a, false);
        self.ir_a((b + 1).min(self.n), true);
    }

    /// Un clic en `pos`: cuenta si es doble o triple y selecciona como corresponde. Devuelve
    /// cuántas veces van (1, 2 o 3).
    pub(crate) fn clic_en(&mut self, pos: usize) -> u8 {
        let ahora = self.ayuda.ahora;
        let c = self.clic;
        let seguido = c.veces > 0 && c.pos == pos && ahora.saturating_sub(c.momento) <= DOBLE_CLIC_NS;
        let veces = if seguido { c.veces % 3 + 1 } else { 1 };
        self.clic = Clic { pos, momento: ahora, veces };
        match veces {
            2 => self.seleccionar_palabra(pos),
            3 => self.seleccionar_linea(pos),
            _ => {}
        }
        veces
    }

    // ── Ampliar y achicar ────────────────────────────────────────────

    /// El par de paréntesis más chico que encierra [a, b): (el que abre, el que cierra).
    fn par_que_encierra(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let mut nivel = 0i32;
        let desde = a.saturating_sub(super::ayudas::LIMITE_PAR);
        for i in (desde..a).rev() {
            match self.buf[i] {
                b')' | b']' | b'}' => nivel += 1,
                b'(' | b'[' | b'{' => {
                    if nivel == 0 {
                        if let Some(j) = self.par_de(i) {
                            if j >= b {
                                return Some((i, j));
                            }
                        }
                    } else {
                        nivel -= 1;
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Alt+Mayús+→: amplía la selección al siguiente nivel (palabra, adentro de los paréntesis,
    /// con ellos, la línea, todo). `false` si ya está todo.
    pub fn ampliar_seleccion(&mut self) -> bool {
        let (sa, sb) = self.seleccion();
        let mut candidatos = [(0usize, 0usize); 6];
        let mut n = 0;
        let mut sumar = |c: (usize, usize)| {
            if n < candidatos.len() {
                candidatos[n] = c;
                n += 1;
            }
        };
        // La palabra (si lo seleccionado es parte de una).
        if self.buf[sa..sb].iter().all(|&c| de_palabra(c)) {
            let mut pb = sb;
            while pb < self.n && de_palabra(self.buf[pb]) {
                pb += 1;
            }
            sumar((self.inicio_palabra(sa), pb));
        }
        // Los paréntesis que la encierran: adentro y con ellos.
        if let Some((i, j)) = self.par_que_encierra(sa, sb) {
            sumar((i + 1, j));
            sumar((i, j + 1));
        }
        // La línea (sin la sangría y entera) y todo.
        let (li, lf) = (self.inicio_linea(sa), self.fin_linea(sb));
        let mut ls = li;
        while ls < lf && (self.buf[ls] == b' ' || self.buf[ls] == b'\t') {
            ls += 1;
        }
        sumar((ls, lf));
        sumar((li, lf));
        sumar((0, self.n));
        // La más chica que encierra a la actual y es más grande.
        let mejor = candidatos[..n].iter().copied().filter(|&(a, b)| a <= sa && b >= sb && (a, b) != (sa, sb)).min_by_key(|&(a, b)| b - a);
        let Some((a, b)) = mejor else { return false };
        if self.ampliar.n < MAX_AMPLIAR {
            self.ampliar.pila[self.ampliar.n] = (sa, sb);
            self.ampliar.n += 1;
        }
        self.ir_a(a, false);
        self.ir_a(b, true);
        true
    }

    /// Alt+Mayús+←: vuelve a la selección de antes de ampliar. `false` si no hay.
    pub fn achicar_seleccion(&mut self) -> bool {
        if self.ampliar.n == 0 {
            return false;
        }
        self.ampliar.n -= 1;
        let (a, b) = self.ampliar.pila[self.ampliar.n];
        self.ir_a(a, false);
        self.ir_a(b, true);
        true
    }

    // ── Selección en bloque ──────────────────────────────────────────

    /// Empieza (o extiende) la selección en bloque hasta la línea y columna del cursor.
    pub(crate) fn bloque_hasta(&mut self, linea: u32, col: u32) {
        if !self.bloque.activo {
            self.bloque = Bloque { activo: true, ancla: (self.cur_linea, self.columna_de(self.cur)), punta: (linea, col) };
        } else {
            self.bloque.punta = (linea, col);
        }
        let ini = self.offset_de_linea(linea);
        let p = self.pos_de_columna(ini, col);
        self.ir_a(p, false);
    }

    /// Alt+Mayús+↑/↓: extiende el bloque una línea.
    pub(crate) fn bloque_vertical(&mut self, abajo: bool) -> bool {
        let (l, c) = if self.bloque.activo { self.bloque.punta } else { (self.cur_linea, self.columna_de(self.cur)) };
        let destino = if abajo { (l + 1).min(self.total_lineas - 1) } else { l.saturating_sub(1) };
        self.bloque_hasta(destino, c);
        true
    }

    /// ¿Hay selección en bloque?
    pub const fn en_bloque(&self) -> bool {
        self.bloque.activo
    }

    /// La caja del bloque: (primera línea, última línea, columna izquierda, columna derecha),
    /// líneas desde 1 y columnas desde 1.
    pub fn caja_bloque(&self) -> Option<(u32, u32, u32, u32)> {
        let (a, b, c, d) = self.bloque.caja();
        self.bloque.activo.then_some((a + 1, b + 1, c + 1, d + 1))
    }

    pub fn terminar_seleccion_bloque(&mut self) {
        self.bloque.activo = false;
    }

    /// El tramo [de, hasta) de la línea `l` entre las columnas del bloque.
    fn tramo_bloque(&self, l: u32) -> (usize, usize) {
        let (_, _, c0, c1) = self.bloque.caja();
        let ini = self.offset_de_linea(l);
        (self.pos_columna_abajo(ini, c0), self.pos_columna_abajo(ini, c1))
    }

    /// La posición en la línea que empieza en `ini` donde empieza la columna `col` (o el final
    /// de la línea si es más corta), sin redondear hacia el carácter siguiente.
    fn pos_columna_abajo(&self, ini: usize, col: u32) -> usize {
        let fin = self.fin_linea(ini);
        let (mut c, mut p) = (0u32, ini);
        while p < fin {
            let ancho = if self.buf[p] == b'\t' { (c / super::COLS_TAB + 1) * super::COLS_TAB - c } else { 1 };
            if c + ancho > col {
                return p;
            }
            c += ancho;
            p = self.siguiente(p);
        }
        fin
    }

    /// Copia el bloque al portapapeles (una línea por línea del bloque). `false` si no entra.
    pub fn copiar_bloque(&mut self) -> bool {
        if !self.bloque.activo {
            return false;
        }
        let (l0, l1, _, _) = self.bloque.caja();
        let mut n = 0;
        for l in l0..=l1 {
            let (a, b) = self.tramo_bloque(l);
            let extra = if l < l1 { 1 } else { 0 };
            if n + (b - a) + extra > BYTES_PORTAPAPELES {
                return false;
            }
            self.porta[n..n + (b - a)].copy_from_slice(&self.buf[a..b]);
            n += b - a;
            if l < l1 {
                self.porta[n] = b'\n';
                n += 1;
            }
        }
        self.n_porta = n;
        self.publicar_porta();
        true
    }

    /// Escribe `texto` (sin saltos) en todas las líneas del bloque, reemplazando lo que el
    /// bloque tenga; después el bloque queda angosto, justo detrás de lo escrito. Un paso de
    /// deshacer. Con `texto` vacío, borra (y si el bloque ya era angosto, Retroceso borra el
    /// carácter de antes en cada línea).
    pub fn escribir_en_bloque(&mut self, texto: &[u8], retroceso: bool) -> bool {
        if self.solo_lectura || !self.bloque.activo || texto.contains(&b'\n') {
            return false;
        }
        let (l0, l1, c0, c1) = self.bloque.caja();
        let lineas = (l1 - l0 + 1) as usize;
        if self.n + lineas * texto.len() > self.buf.len() {
            return false;
        }
        self.grupo = self.grupo.wrapping_add(1);
        let angosto = c0 == c1;
        let mut nueva_col = c0;
        // De abajo hacia arriba: lo de arriba no se corre.
        for l in (l0..=l1).rev() {
            let (mut a, b) = self.tramo_bloque(l);
            if angosto && retroceso && texto.is_empty() {
                // En una línea más corta que el bloque, borra su último carácter (como se escribió
                // al final de ella).
                if a == self.offset_de_linea(l) {
                    continue;
                }
                a = self.anterior(a);
                self.mover_cursor(a);
                self.borrar_rango(a, b);
                nueva_col = c0.saturating_sub(1);
                continue;
            }
            if b > a {
                self.borrar_rango(a, b);
            }
            if !texto.is_empty() {
                self.mover_cursor(a);
                self.crudo_insertar(a, texto);
                self.anotar(true, a, a, texto.len());
            }
            nueva_col = c0 + texto.iter().filter(|&&c| c & 0xC0 != 0x80).count() as u32;
        }
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        let (ancla, punta) = (self.bloque.ancla.0, self.bloque.punta.0);
        self.bloque.ancla = (ancla, nueva_col);
        self.bloque.punta = (punta, nueva_col);
        let ini = self.offset_de_linea(punta);
        let p = self.pos_de_columna(ini, nueva_col);
        self.ir_a(p, false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{editor, tecla, txt};
    use bus::Evento;
    use motor::Point2D;
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    #[test]
    fn por_palabras() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10.5 (corte)\nM30");
        e.ir_a(0, false);
        e.teclado.ctrl = true;
        tecla(&mut e, codigo::DERECHA);
        assert_eq!(e.seleccion(), (2, 2));
        tecla(&mut e, codigo::DERECHA);
        assert_eq!(e.seleccion(), (6, 6));
        // Con Mayús selecciona.
        e.teclado.mayus = true;
        tecla(&mut e, codigo::DERECHA);
        assert_eq!(e.seleccion(), (6, 8));
        e.teclado.mayus = false;
        // Al final de la línea, el salto cuenta como un paso.
        e.ir_a(16, false);
        tecla(&mut e, codigo::DERECHA);
        assert_eq!(e.seleccion(), (17, 17));
        tecla(&mut e, codigo::IZQUIERDA);
        assert_eq!(e.seleccion(), (16, 16));
        tecla(&mut e, codigo::IZQUIERDA);
        assert_eq!(e.seleccion(), (10, 10));
        e.teclado.ctrl = false;
        e.ir_a_linea_columna(2, 3);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (2, 3));
    }

    #[test]
    fn doble_y_triple_clic() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10.5\nM30");
        let area = e.area;
        let x = e.area.x + e.ancho_numeros() + super::super::MARGEN + rustgraph_texto::x_columna(&e.fuente, 4);
        let p = Point2D::new(x, e.area.y + super::super::MARGEN + 5);
        let clic = |e: &mut Editor, t: u64| {
            e.ayuda.ahora = t;
            e.procesar(&Evento::MouseClick(p), area);
            e.procesar(&Evento::MouseSuelto(p), area);
        };
        clic(&mut e, 1_000);
        assert_eq!(e.seleccion(), (4, 4));
        clic(&mut e, 1_000 + DOBLE_CLIC_NS / 2);
        assert_eq!(e.texto_seleccionado(), b"X10");
        clic(&mut e, 1_000 + DOBLE_CLIC_NS);
        assert_eq!(e.texto_seleccionado(), b"G1 X10.5\n");
        // Muy tarde: vuelve a ser un clic.
        clic(&mut e, 10 * DOBLE_CLIC_NS);
        assert_eq!(e.seleccion(), (4, 4));
    }

    #[test]
    fn ampliar_y_achicar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "fn f() {\n    g(alfa, beta);\n}");
        e.ir_a(17, false); // dentro de «alfa»
        let pasos = [
            "alfa",
            "alfa, beta",
            "(alfa, beta)",
            "g(alfa, beta);",
            "    g(alfa, beta);",
            "\n    g(alfa, beta);\n",
            "{\n    g(alfa, beta);\n}",
            "fn f() {\n    g(alfa, beta);\n}",
        ];
        for p in pasos {
            assert!(e.ampliar_seleccion(), "antes de {p:?}");
            assert_eq!(core::str::from_utf8(e.texto_seleccionado()).unwrap(), p);
        }
        assert!(!e.ampliar_seleccion());
        assert!(e.achicar_seleccion());
        assert_eq!(e.texto_seleccionado(), b"{\n    g(alfa, beta);\n}");
        // Con las teclas.
        e.ir_a(17, false);
        e.teclado.alt = true;
        e.teclado.mayus = true;
        tecla(&mut e, codigo::DERECHA);
        assert_eq!(e.texto_seleccionado(), b"alfa");
        tecla(&mut e, codigo::IZQUIERDA);
        assert_eq!(e.seleccion(), (17, 17));
    }

    #[test]
    fn bloque_escribir_borrar_y_copiar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10 Y5\nG1 X20 Y6\nG1\nG1 X40 Y8");
        // Desde la columna 4 de la línea 1 hasta la columna 6 de la línea 4: «X10», «X20», nada, «X40».
        e.ir_a(3, false);
        e.teclado.alt = true;
        e.teclado.mayus = true;
        for _ in 0..3 {
            tecla(&mut e, codigo::ABAJO);
        }
        e.teclado.alt = false;
        e.teclado.mayus = false;
        assert!(e.en_bloque());
        e.bloque.punta.1 = 6;
        assert_eq!(e.caja_bloque(), Some((1, 4, 4, 7)));
        assert!(e.copiar_bloque());
        assert_eq!(&e.porta[..e.n_porta], b"X10\nX20\n\nX40");
        // Escribir reemplaza en todas las líneas (la corta queda igual).
        tecla(&mut e, 45); // x
        assert_eq!(txt(&e), "G1 x Y5\nG1 x Y6\nG1x\nG1 x Y8");
        tecla(&mut e, 2); // 1
        assert_eq!(txt(&e), "G1 x1 Y5\nG1 x1 Y6\nG1x1\nG1 x1 Y8");
        // Retroceso con el bloque angosto: borra el de antes en cada línea.
        tecla(&mut e, codigo::RETROCESO);
        assert_eq!(txt(&e), "G1 x Y5\nG1 x Y6\nG1x\nG1 x Y8");
        // Todo junto se deshace en tres pasos.
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G1 X10 Y5\nG1 X20 Y6\nG1\nG1 X40 Y8");
        // Escape termina el bloque.
        tecla(&mut e, codigo::ESC);
        assert!(!e.en_bloque());
    }
}
