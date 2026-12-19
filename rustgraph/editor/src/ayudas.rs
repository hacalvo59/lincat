//! Las ayudas al escribir: la sangría (automática, poner y quitar en bloque), el par de cada
//! paréntesis, mover líneas y pasar a mayúsculas o minúsculas.
//!
//! Mover líneas y cambiar mayúsculas no cambian el largo del texto: se hacen **en el lugar**
//! (sin correr el resto del almacén) y se anotan como un par borrar + insertar que deshacer y
//! rehacer vuelven a copiar en el mismo lugar.

use super::{cuenta_saltos, Editor, Op, BYTES_HISTORIA, COLS_TAB, OPS_HISTORIA};

/// Hasta dónde se busca el par de un paréntesis (bytes), para que dibujar no dependa del tamaño
/// del archivo. Más lejos, no se resalta.
pub const LIMITE_PAR: usize = 64 * 1024;
/// La sangría más larga que copia Enter (bytes); lo que pase se corta.
const MAX_SANGRIA: usize = 255;

/// El par de un paréntesis: (el que abre, el que cierra, ¿se busca hacia adelante?).
const fn par_de_byte(c: u8) -> Option<(u8, u8, bool)> {
    match c {
        b'(' => Some((b'(', b')', true)),
        b'[' => Some((b'[', b']', true)),
        b'{' => Some((b'{', b'}', true)),
        b')' => Some((b'(', b')', false)),
        b']' => Some((b'[', b']', false)),
        b'}' => Some((b'{', b'}', false)),
        _ => None,
    }
}

/// Cambia letras a mayúsculas o minúsculas: ASCII y las de Latín-1 de dos bytes que tienen su
/// par del mismo largo (á/Á, ñ/Ñ, ü/Ü…). Con `aplicar = false` solo dice si cambiaría algo.
fn convertir(t: &mut [u8], mayus: bool, aplicar: bool) -> bool {
    let mut cambia = false;
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        if c.is_ascii_alphabetic() {
            let nuevo = if mayus { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() };
            if nuevo != c {
                cambia = true;
                if aplicar {
                    t[i] = nuevo;
                }
            }
            i += 1;
        } else if c == 0xC3 && i + 1 < t.len() {
            let d = t[i + 1];
            // Minúsculas U+00E0..U+00FE (sin ÷) ↔ mayúsculas U+00C0..U+00DE (sin ×).
            let nuevo = if mayus && (0xA0..=0xBE).contains(&d) && d != 0xB7 {
                d - 0x20
            } else if !mayus && (0x80..=0x9E).contains(&d) && d != 0x97 {
                d + 0x20
            } else {
                d
            };
            if nuevo != d {
                cambia = true;
                if aplicar {
                    t[i + 1] = nuevo;
                }
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    cambia
}

impl Editor<'_> {
    // ── Las líneas de la selección ──────────────────────────────────

    /// La línea (0 = primera) de `pos`, contando desde el cursor.
    pub(crate) fn linea_de(&self, pos: usize) -> u32 {
        if pos <= self.cur {
            self.cur_linea - cuenta_saltos(&self.buf[pos..self.cur])
        } else {
            self.cur_linea + cuenta_saltos(&self.buf[self.cur..pos])
        }
    }

    /// Las líneas que toca la selección (o la del cursor): el inicio de la primera y el final
    /// de la última (sin su salto). Si la selección termina al comienzo de una línea, esa no
    /// cuenta.
    pub(crate) fn bloque_de_lineas(&self) -> (usize, usize) {
        let (sa, sb) = self.seleccion();
        let sb = if sb > sa && self.buf[sb - 1] == b'\n' { sb - 1 } else { sb };
        (self.inicio_linea(sa), self.fin_linea(sb))
    }

    /// Las columnas de la sangría de la línea [ini, fin) (0 si la línea no tiene nada más).
    pub(crate) fn columnas_de_sangria(&self, ini: usize, fin: usize) -> u32 {
        let mut col = 0;
        for &c in &self.buf[ini..fin] {
            match c {
                b' ' => col += 1,
                b'\t' => col = (col / COLS_TAB + 1) * COLS_TAB,
                _ => return col,
            }
        }
        0
    }

    pub(crate) fn unidad_sangria(&self) -> u32 {
        self.ancho_sangria.clamp(1, 16) as u32
    }

    // ── Sangría ──────────────────────────────────────────────────────

    /// Enter: un salto y, con [`sangria_auto`](Self::sangria_auto), la misma sangría de la
    /// línea (hasta el cursor).
    pub fn nueva_linea(&mut self) -> bool {
        let mut t = [0u8; 1 + MAX_SANGRIA];
        t[0] = b'\n';
        let mut k = 1;
        if self.sangria_auto {
            let (sa, _) = self.seleccion();
            let mut i = self.inicio_linea(sa);
            while i < sa && k < t.len() && (self.buf[i] == b' ' || self.buf[i] == b'\t') {
                t[k] = self.buf[i];
                k += 1;
                i += 1;
            }
        }
        self.insertar(&t[..k])
    }

    /// Tab: con una selección de varias líneas, les pone sangría a todas; si no, escribe un
    /// tabulador (o espacios hasta la próxima parada).
    pub fn tabular(&mut self) -> bool {
        let (sa, sb) = self.seleccion();
        if self.buf[sa..sb].contains(&b'\n') {
            return self.poner_sangria();
        }
        if self.sangria_con_espacios {
            let u = self.unidad_sangria();
            let faltan = u - self.columna_de(sa) % u;
            self.insertar(&[b' '; 16][..faltan as usize])
        } else {
            self.insertar(b"\t")
        }
    }

    /// Pone un nivel de sangría a cada línea (no vacía) de la selección, como un solo paso de
    /// deshacer, y deja seleccionadas las líneas enteras. `false` si no entra o es de solo
    /// lectura.
    pub fn poner_sangria(&mut self) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (a0, a1) = self.bloque_de_lineas();
        let espacios = [b' '; 16];
        let unidad: &[u8] = if self.sangria_con_espacios { &espacios[..self.unidad_sangria() as usize] } else { b"\t" };
        let lineas = cuenta_saltos(&self.buf[a0..a1]) as usize + 1;
        if self.n + lineas * unidad.len() > self.buf.len() {
            return false;
        }
        // Un grupo nuevo: lo primero no se junta con la escritura de antes.
        self.grupo = self.grupo.wrapping_add(1);
        let mut puestos = 0;
        let mut ls = self.inicio_linea(a1);
        loop {
            if ls < self.fin_linea(ls) {
                self.mover_cursor(ls);
                self.crudo_insertar(ls, unidad);
                self.anotar(true, ls, ls, unidad.len());
                puestos += unidad.len();
            }
            if ls == a0 {
                break;
            }
            ls = self.inicio_linea(ls - 1);
        }
        self.terminar_bloque(a0, a1 + puestos, puestos > 0)
    }

    /// Mayús+Tab: quita un nivel de sangría (un tabulador o hasta un nivel de espacios) a cada
    /// línea de la selección, o a la del cursor. `false` si no había nada que quitar.
    pub fn quitar_sangria(&mut self) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (sa, sb) = self.seleccion();
        let (a0, a1) = self.bloque_de_lineas();
        let unidad = self.unidad_sangria() as usize;
        let cur = self.cur;
        self.grupo = self.grupo.wrapping_add(1);
        let mut quitados = 0;
        // Lo que se quitó de la línea del cursor, antes del cursor.
        let mut antes_del_cursor = 0;
        let mut ls = self.inicio_linea(a1);
        loop {
            let fin = self.fin_linea(ls);
            let k = if ls < fin && self.buf[ls] == b'\t' {
                1
            } else {
                self.buf[ls..fin].iter().take(unidad).take_while(|&&c| c == b' ').count()
            };
            if k > 0 {
                if ls <= cur && cur <= fin {
                    antes_del_cursor = k.min(cur - ls);
                }
                self.mover_cursor(ls);
                self.anotar(false, ls, ls, k);
                self.crudo_borrar(ls, ls + k);
                quitados += k;
            }
            if ls == a0 {
                break;
            }
            ls = self.inicio_linea(ls - 1);
        }
        if sa != sb {
            return self.terminar_bloque(a0, a1 - quitados, quitados > 0);
        }
        if quitados == 0 {
            return false;
        }
        self.mover_cursor(cur - antes_del_cursor);
        self.anc = self.cur;
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Deja seleccionadas las líneas [a0, a1) y cierra el grupo si hubo cambios.
    fn terminar_bloque(&mut self, a0: usize, a1: usize, hubo: bool) -> bool {
        self.mover_cursor(a0);
        self.anc = a0;
        self.mover_cursor(a1);
        if hubo {
            self.grupo = self.grupo.wrapping_add(1);
            self.tocado();
        }
        self.ajustar_vista();
        hubo
    }

    // ── Paréntesis ───────────────────────────────────────────────────

    /// El par del paréntesis que está en `i` (hasta [`LIMITE_PAR`] bytes de distancia).
    pub(crate) fn par_de(&self, i: usize) -> Option<usize> {
        let (abre, cierra, adelante) = par_de_byte(self.buf[i])?;
        let mut nivel = 0u32;
        if adelante {
            let hasta = (i + LIMITE_PAR).min(self.n);
            for j in i..hasta {
                match self.buf[j] {
                    c if c == abre => nivel += 1,
                    c if c == cierra => {
                        nivel -= 1;
                        if nivel == 0 {
                            return Some(j);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let desde = i.saturating_sub(LIMITE_PAR);
            for j in (desde..=i).rev() {
                match self.buf[j] {
                    c if c == cierra => nivel += 1,
                    c if c == abre => {
                        nivel -= 1;
                        if nivel == 0 {
                            return Some(j);
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    /// El paréntesis junto al cursor (el de después; si no, el de antes) y el suyo.
    fn paren_y_par(&self) -> Option<(usize, usize)> {
        let junto = [Some(self.cur).filter(|&c| c < self.n), self.cur.checked_sub(1)];
        junto.into_iter().flatten().find_map(|i| self.par_de(i).map(|j| (i, j)))
    }

    /// El par de paréntesis junto al cursor, en orden (el que abre, el que cierra). Sirve para
    /// `()`, `[]` y `{}`.
    pub fn par_del_cursor(&self) -> Option<(usize, usize)> {
        self.paren_y_par().map(|(i, j)| (i.min(j), i.max(j)))
    }

    /// Ctrl+M: lleva el cursor al par del paréntesis que tiene al lado. `false` si no hay.
    pub fn ir_al_par(&mut self) -> bool {
        match self.paren_y_par() {
            Some((_, j)) => {
                self.col_deseada = None;
                self.ir_a(j, false);
                true
            }
            None => false,
        }
    }

    // ── Cambios en el lugar ──────────────────────────────────────────

    /// Cambia [a, b) en el lugar con `f` (sin cambiar el largo ni los saltos) y lo anota como un
    /// par que se deshace en un paso. `giro`: líneas de la primera parte si se movieron líneas.
    /// Devuelve `false` si no entraba en la historia (el cambio se hace igual, sin deshacer).
    fn cambiar_en_lugar(&mut self, a: usize, b: usize, giro: u32, f: impl FnOnce(&mut [u8])) -> bool {
        let largo = b - a;
        let linea = self.linea_de(a);
        self.estados_desde(linea);
        self.pliegues.tocar(linea, linea + cuenta_saltos(&self.buf[a..b]));
        self.n_hist = self.pos_hist;
        let mut usados = if self.n_hist > 0 { self.hist[self.n_hist - 1].ini + self.hist[self.n_hist - 1].largo } else { 0 };
        let cabe = 2 * largo <= BYTES_HISTORIA;
        if cabe && (self.n_hist + 2 > OPS_HISTORIA || usados + 2 * largo > BYTES_HISTORIA) {
            // Historia llena: se empieza de nuevo.
            self.n_hist = 0;
            usados = 0;
        }
        let op = Op { insertar: false, pos: a, ini: usados, largo, grupo: self.grupo, en_lugar: true, giro };
        if cabe {
            self.hist_datos[usados..usados + largo].copy_from_slice(&self.buf[a..b]);
            self.hist[self.n_hist] = op;
        }
        f(&mut self.buf[a..b]);
        if cabe {
            let ini = usados + largo;
            self.hist_datos[ini..ini + largo].copy_from_slice(&self.buf[a..b]);
            self.hist[self.n_hist + 1] = Op { insertar: true, ini, ..op };
            self.n_hist += 2;
        } else {
            self.n_hist = 0;
        }
        self.pos_hist = self.n_hist;
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        cabe
    }

    /// Deshacer o rehacer un par en el lugar: copia los bytes de `op` en su lugar y, si movió
    /// líneas, lleva las marcas con ellas.
    pub(crate) fn copiar_en_lugar(&mut self, op: Op, giro: u32, deshaciendo: bool) {
        let (a, b) = (op.pos, op.pos + op.largo);
        self.mover_cursor(a);
        self.estados_desde(self.cur_linea);
        let l = self.cur_linea;
        self.pliegues.tocar(l, l + cuenta_saltos(&self.buf[a..b]));
        if giro > 0 {
            let total = cuenta_saltos(&self.buf[a..b]) + 1;
            // Al deshacer, lo que está ahora es (segunda parte, primera de `giro` líneas).
            let (k1, k2) = if deshaciendo { (total - giro, giro) } else { (giro, total - giro) };
            self.marcas.movidas(self.cur_linea, k1, k2);
        }
        self.buf[a..b].copy_from_slice(&self.hist_datos[op.ini..op.ini + op.largo]);
        self.mover_cursor(b);
        self.anc = self.cur;
        self.tocado();
        self.ajustar_vista();
    }

    // ── Mover líneas ─────────────────────────────────────────────────

    /// Alt+↑ / Alt+↓: sube o baja la línea del cursor (o las de la selección) un lugar, con la
    /// selección y las marcas. Un paso de deshacer. `false` si ya está en la punta o es de solo
    /// lectura.
    pub fn mover_lineas(&mut self, abajo: bool) -> bool {
        if self.solo_lectura {
            return false;
        }
        let (a0, a1) = self.bloque_de_lineas();
        // [x0, mid) primera parte, `mid` el salto entre las dos, (mid, x1) segunda parte.
        let (x0, mid, x1) = if abajo {
            if a1 >= self.n {
                return false;
            }
            (a0, a1, self.fin_linea(a1 + 1))
        } else {
            if a0 == 0 {
                return false;
            }
            (self.inicio_linea(a0 - 1), a0 - 1, a1)
        };
        let (largo1, largo2) = (mid - x0, x1 - mid - 1);
        let k1 = cuenta_saltos(&self.buf[x0..mid]) + 1;
        let k2 = cuenta_saltos(&self.buf[mid + 1..x1]) + 1;
        let linea_x0 = self.linea_de(x0);
        let (cur, anc) = (self.cur, self.anc);
        let mover = |p: usize| if abajo { p + largo2 + 1 } else { p - (largo1 + 1) };
        // primera '\n' segunda  →  segunda '\n' primera
        self.cambiar_en_lugar(x0, x1, k1, |t| {
            t.rotate_left(largo1 + 1);
            t[largo2..].rotate_right(1);
        });
        self.marcas.movidas(linea_x0, k1, k2);
        // El cursor y el ancla van con el bloque (y lo pasan si la selección terminaba al
        // comienzo de la línea de después).
        self.cur = mover(cur).min(self.n);
        self.anc = mover(anc).min(self.n);
        self.cur_linea = linea_x0 + cuenta_saltos(&self.buf[x0..self.cur]);
        self.ajustar_vista();
        true
    }

    // ── Mayúsculas ───────────────────────────────────────────────────

    /// Ctrl+Mayús+U / Ctrl+U: pasa la selección a mayúsculas o a minúsculas (un paso de
    /// deshacer). `false` si no hay selección, si no cambia nada o es de solo lectura.
    pub fn cambiar_mayusculas(&mut self, mayus: bool) -> bool {
        let (sa, sb) = self.seleccion();
        if self.solo_lectura || sa == sb || !convertir(&mut self.buf[sa..sb], mayus, false) {
            return false;
        }
        self.cambiar_en_lugar(sa, sb, 0, |t| {
            convertir(t, mayus, true);
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{editor, tecla, txt};
    use crate::{OpcionesBusqueda, TipoMarca};
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    fn con_alt(e: &mut Editor, k: u32) {
        e.teclado.alt = true;
        tecla(e, k);
        e.teclado.alt = false;
    }

    #[test]
    fn enter_copia_la_sangria() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "fn main() {\n\tif x {");
        e.ir_a(e.texto().len(), false);
        tecla(&mut e, codigo::ENTER);
        assert_eq!(txt(&e), "fn main() {\n\tif x {\n\t");
        // Dentro de la sangría: copia solo hasta el cursor.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "    G1 X1");
        e.ir_a(2, false);
        tecla(&mut e, codigo::ENTER);
        assert_eq!(txt(&e), "  \n    G1 X1");
        assert_eq!(e.columna_cursor(), 3);
        // Apagada: solo el salto.
        e.sangria_auto = false;
        e.ir_a(e.texto().len(), false);
        tecla(&mut e, codigo::ENTER);
        assert_eq!(txt(&e), "  \n    G1 X1\n");
    }

    #[test]
    fn tab_y_mayus_tab_en_bloque() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "a\n\nb\nc");
        // Seleccionar de «a» hasta el comienzo de «c»: la línea de «c» no cuenta.
        e.ir_a(0, false);
        e.ir_a(5, true);
        tecla(&mut e, codigo::TAB);
        // La línea vacía no recibe sangría.
        assert_eq!(txt(&e), "\ta\n\n\tb\nc");
        assert_eq!(e.seleccion(), (0, 6));
        // Un solo paso de deshacer.
        assert!(e.deshacer());
        assert_eq!(txt(&e), "a\n\nb\nc");
        assert!(e.rehacer());
        assert_eq!(txt(&e), "\ta\n\n\tb\nc");
        // Mayús+Tab la saca (rehacer no deja selección: se vuelve a elegir).
        e.ir_a(0, false);
        e.ir_a(6, true);
        e.teclado.mayus = true;
        tecla(&mut e, codigo::TAB);
        e.teclado.mayus = false;
        assert_eq!(txt(&e), "a\n\nb\nc");
        // Con espacios: hasta la próxima parada; Mayús+Tab saca un nivel en la línea del cursor.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "ab\n      x");
        e.sangria_con_espacios = true;
        e.ir_a(1, false);
        tecla(&mut e, codigo::TAB);
        assert_eq!(txt(&e), "a   b\n      x");
        e.ir_a(e.texto().len(), false);
        assert!(e.quitar_sangria());
        assert_eq!(txt(&e), "a   b\n  x");
        assert_eq!(e.columna_cursor(), 4);
        assert!(e.quitar_sangria());
        assert_eq!(txt(&e), "a   b\nx");
        assert!(!e.quitar_sangria());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "a   b\n  x");
    }

    #[test]
    fn sangria_no_se_junta_con_lo_escrito() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "b");
        // Lo escrito termina justo donde empieza la línea de «b»: la sangría que va ahí no
        // debe sumarse a esa escritura.
        assert!(e.insertar(b"a\n"));
        e.seleccionar_todo();
        assert!(e.poner_sangria());
        assert_eq!(txt(&e), "\ta\n\tb");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "a\nb");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "b");
    }

    #[test]
    fn guias_cuentan_la_sangria() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let e = editor(&mut b, "\t  x\n        \n    y");
        assert_eq!(e.columnas_de_sangria(0, 4), 6);
        assert_eq!(e.columnas_de_sangria(5, 13), 0); // solo blancos
        assert_eq!(e.columnas_de_sangria(14, 19), 4);
    }

    #[test]
    fn pares_de_parentesis() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "f(a[1], {b}) (x");
        e.ir_a(1, false); // antes de «(»
        assert_eq!(e.par_del_cursor(), Some((1, 11)));
        e.ir_a(12, false); // después de «)»
        assert_eq!(e.par_del_cursor(), Some((1, 11)));
        e.ir_a(3, false);
        assert_eq!(e.par_del_cursor(), Some((3, 5)));
        e.ir_a(10, false); // antes de «}»
        assert_eq!(e.par_del_cursor(), Some((8, 10)));
        e.ir_a(13, false); // «(» sin cerrar
        assert_eq!(e.par_del_cursor(), None);
        // Ctrl+M salta al par y vuelve.
        e.ir_a(1, false);
        assert!(e.ir_al_par());
        assert_eq!(e.seleccion(), (11, 11));
        assert!(e.ir_al_par());
        assert_eq!(e.seleccion(), (1, 1));
        e.ir_a(14, false);
        assert!(!e.ir_al_par());
    }

    #[test]
    fn mover_lineas_con_marcas_y_deshacer() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "uno\ndos\ntres");
        assert!(e.marcar(1, TipoMarca::Marcador));
        assert!(e.marcar(3, TipoMarca::Error));
        e.ir_a(1, false); // en «uno»
        con_alt(&mut e, codigo::ABAJO);
        assert_eq!(txt(&e), "dos\nuno\ntres");
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (2, 2));
        assert!(e.tiene_marca(2, TipoMarca::Marcador));
        con_alt(&mut e, codigo::ABAJO);
        // La última línea no tiene salto: igual queda bien.
        assert_eq!(txt(&e), "dos\ntres\nuno");
        assert_eq!(e.linea_cursor(), 3);
        assert!(e.tiene_marca(3, TipoMarca::Marcador) && e.tiene_marca(2, TipoMarca::Error));
        assert!(!e.mover_lineas(true));
        // Deshacer dos veces: el texto y las marcas vuelven.
        assert!(e.deshacer());
        assert_eq!(txt(&e), "dos\nuno\ntres");
        assert!(e.tiene_marca(2, TipoMarca::Marcador) && e.tiene_marca(3, TipoMarca::Error));
        assert!(e.deshacer());
        assert_eq!(txt(&e), "uno\ndos\ntres");
        assert!(e.tiene_marca(1, TipoMarca::Marcador) && e.tiene_marca(3, TipoMarca::Error));
        assert!(e.rehacer());
        assert_eq!(txt(&e), "dos\nuno\ntres");
        assert!(e.tiene_marca(2, TipoMarca::Marcador));
        assert_eq!(e.total_lineas(), 3);
    }

    #[test]
    fn mover_un_bloque_hacia_arriba() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "a\nb\nc\nd");
        // Seleccionar «c» y «d».
        e.ir_a(4, false);
        e.ir_a(7, true);
        con_alt(&mut e, codigo::ARRIBA);
        assert_eq!(txt(&e), "a\nc\nd\nb");
        assert_eq!(e.texto_seleccionado(), b"c\nd");
        con_alt(&mut e, codigo::ARRIBA);
        assert_eq!(txt(&e), "c\nd\na\nb");
        assert!(!e.mover_lineas(false));
        // Selección hasta el comienzo de la línea siguiente, hacia abajo hasta el final.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "a\nb");
        e.ir_a(0, false);
        e.ir_a(2, true);
        assert!(e.mover_lineas(true));
        assert_eq!(txt(&e), "b\na");
        assert_eq!(e.seleccion(), (2, 3));
        assert_eq!(e.linea_cursor(), 2);
    }

    #[test]
    fn mayusculas_y_minusculas() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "g1 x10 (año ÷ ß ÿ)");
        e.seleccionar_todo();
        e.teclado.mayus = true;
        e.teclado.ctrl = true;
        tecla(&mut e, 22); // U
        e.teclado.mayus = false;
        assert_eq!(txt(&e), "G1 X10 (AÑO ÷ ß ÿ)");
        // Sigue seleccionado todo.
        assert_eq!(e.seleccion(), (0, e.texto().len()));
        tecla(&mut e, 22);
        e.teclado.ctrl = false;
        assert_eq!(txt(&e), "g1 x10 (año ÷ ß ÿ)");
        assert!(!e.cambiar_mayusculas(false)); // ya está
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G1 X10 (AÑO ÷ ß ÿ)");
        assert!(e.deshacer());
        assert_eq!(txt(&e), "g1 x10 (año ÷ ß ÿ)");
        assert!(!e.deshacer());
    }

    #[test]
    fn en_lugar_sin_lugar_en_la_historia() {
        // Más grande que la mitad de la historia: se hace, pero no se puede deshacer.
        let mut b = vec![0u8; crate::bytes_memoria(64 * 1024)];
        let mut e = editor(&mut b, "");
        let mut t = std::string::String::new();
        for _ in 0..(BYTES_HISTORIA / 2 + 10) {
            t.push('a');
        }
        e.cargar(t.as_bytes()).unwrap();
        e.seleccionar_todo();
        assert!(e.cambiar_mayusculas(true));
        assert!(e.texto().iter().all(|&c| c == b'A'));
        assert!(!e.deshacer());
    }

    /// Lo que el editor lleva de forma incremental tiene que coincidir con contar de nuevo.
    fn coherente(e: &Editor) {
        let t = e.texto();
        assert_eq!(e.total_lineas, cuenta_saltos(t) + 1, "total de líneas");
        assert_eq!(e.cur_linea, cuenta_saltos(&t[..e.cur]), "línea del cursor");
        assert!(core::str::from_utf8(t).is_ok(), "UTF-8 roto");
        assert!(e.marcas().iter().all(|m| m.linea < e.total_lineas), "marca fuera del texto");
        assert!(!e.pliegues.oculta(e.cur_linea), "el cursor quedó en una línea oculta");
    }

    #[test]
    fn deshacer_todo_vuelve_exacto() {
        let original = "G0 X0 Y0 {\n\tG1 X10 (año)\n  G1 Y10\n}\nM30 [\nfin\n]";
        let mut exactas = 0;
        for semilla in 1..=20u64 {
            let mut b = vec![0u8; crate::bytes_memoria(4096)];
            let mut e = editor(&mut b, original);
            assert!(e.marcar(2, TipoMarca::Marcador));
            let mut x = semilla;
            let mut azar = |n: u64| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (x >> 33) % n
            };
            let mut reinicio = false;
            for _ in 0..200 {
                let antes = e.n_hist;
                let largo = e.texto().len() as u64;
                let p1 = azar(largo + 1) as usize;
                let p2 = azar(largo + 1) as usize;
                e.ir_a(p1, false);
                if azar(2) == 0 {
                    e.ir_a(p2, true);
                }
                match azar(20) {
                    19 => {
                        // Unas teclas de modal al azar (incluido visual y operadores a medias).
                        e.modal = true;
                        let teclas = b"hjklwbe0^$xXdDcyYpPuJ~r>vVoGg2";
                        for _ in 0..1 + azar(4) {
                            let c = teclas[azar(teclas.len() as u64) as usize];
                            e.normal_o_visual(c);
                        }
                        e.modal = false;
                        e.reiniciar_modal();
                    }
                    18 => {
                        let destino = azar(e.texto().len() as u64 + 1) as usize;
                        let destino = if e.texto().get(destino).is_some_and(|&c| c & 0xC0 == 0x80) { e.siguiente(destino) } else { destino };
                        e.llevar_seleccion(destino, azar(2) == 0);
                    }
                    16 => {
                        e.plegar_todo();
                    }
                    17 => {
                        e.desplegar_todo();
                    }
                    15 => {
                        e.anc = e.cur;
                        e.bloque_vertical(true);
                        e.bloque_vertical(true);
                        let r = azar(3);
                        e.escribir_en_bloque(if r == 0 { b"" } else { b"z" }, r == 1);
                        e.bloque.activo = false;
                    }
                    11 => {
                        e.ordenar_lineas(azar(2) == 0);
                    }
                    12 => {
                        e.comentar();
                    }
                    13 => {
                        e.cambiar_nombres([crate::EstiloNombre::Serpiente, crate::EstiloNombre::Camello, crate::EstiloNombre::Constante][azar(3) as usize]);
                    }
                    14 => {
                        e.volver_a_sangrar();
                    }
                    9 => {
                        if e.abrir_completar() {
                            e.aceptar_sugerencia();
                        }
                    }
                    10 => {
                        let f = &crate::lenguaje::GCODE.fragmentos[azar(3) as usize];
                        let desde = e.inicio_palabra(e.cur);
                        e.anc = e.cur;
                        e.expandir_fragmento(desde, f);
                        if azar(2) == 0 {
                            e.siguiente_hueco(false);
                        }
                    }
                    0 => { e.insertar(["a", "ñ", "\n", "(x)", " \t"][azar(5) as usize].as_bytes()); }
                    1 => { e.retroceso(); }
                    2 => { e.mover_lineas(azar(2) == 0); }
                    3 => { e.poner_sangria(); }
                    4 => { e.quitar_sangria(); }
                    5 => { e.cambiar_mayusculas(azar(2) == 0); }
                    6 => { e.nueva_linea(); }
                    7 => { e.reemplazar_todo(b"X", b"XY", OpcionesBusqueda::default()); }
                    _ => { e.suprimir(); }
                }
                coherente(&e);
                // Sin deshacer en el medio, la historia solo se achica si se llenó y empezó de nuevo.
                reinicio |= e.n_hist < antes;
            }
            let final_ = std::string::String::from(txt(&e));
            let mut pasos = 0;
            while e.deshacer() {
                coherente(&e);
                pasos += 1;
            }
            assert!(pasos <= 200);
            // Si la historia se llenó y empezó de nuevo, no se puede volver al original.
            if !reinicio {
                exactas += 1;
                assert_eq!(txt(&e), original, "semilla {semilla}");
            }
            while e.rehacer() {
                coherente(&e);
            }
            assert_eq!(txt(&e), final_, "semilla {semilla}");
        }
        assert!(exactas >= 5, "la prueba quedó floja: {exactas} de 20");
    }
}
