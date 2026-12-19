//! **El modo modal** (se enciende con [`modal`](Editor::modal)): editar con el teclado sin soltarlo,
//! con modos (normal, insertar, visual y órdenes).
//!
//! - **Normal:** `h j k l` (y las flechas), `w b e`, `0 ^ $`, `gg G` (con número, a esa línea),
//!   `x X`, `dd yy cc`, `d c y` + movimiento, `D C`, `p P`, `u` y Ctrl+R, `i a I A o O`, `v V`,
//!   `J` (juntar líneas), `r` + carácter, `~`, `>> <<`, `/` y `n N` (buscar). Un número antes
//!   repite (`3dd`, `5j`).
//! - **Insertar:** escribir normal; Escape vuelve a normal.
//! - **Visual** (`v`, de caracteres; `V`, de líneas): los movimientos extienden; `d x y c > < ~`.
//! - **Órdenes** (`:`): `:N` va a la línea N, `:%s/a/b/g` reemplaza todo, `:s/a/b/` en la línea;
//!   las demás (`:w`, `:q`…) quedan para la app ([`orden_modal`](Editor::orden_modal)).

use super::{de_palabra, Editor, OpcionesBusqueda, BYTES_PORTAPAPELES};

/// El largo máximo de una orden (`:…` o `/…`).
pub const MAX_ORDEN: usize = 128;

/// En qué modo está.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModoModal {
    Normal,
    Insertar,
    Visual,
    VisualLineas,
    /// Escribiendo una orden después de `:` (o una búsqueda después de `/`).
    Orden,
}

pub(crate) struct Modal {
    pub(crate) modo: ModoModal,
    cuenta: u32,
    /// Un operador esperando su movimiento (`d`, `c`, `y`, `>`, `<`).
    operador: Option<u8>,
    /// Se apretó `g` (esperando la segunda `g`), o `r` (esperando el carácter).
    previo: Option<u8>,
    /// Desde dónde empezó la selección visual.
    ancla: usize,
    /// La orden que se escribe y su primer carácter (`:` o `/`).
    orden: [u8; MAX_ORDEN],
    n_orden: usize,
    tipo_orden: u8,
    /// Una orden terminada para la app.
    para_app: bool,
    /// La última búsqueda.
    buscado: [u8; MAX_ORDEN],
    n_buscado: usize,
    /// El portapapeles tiene líneas enteras (se pegan abajo o arriba).
    lineas: bool,
}

impl Modal {
    pub(crate) const fn nuevo() -> Self {
        Self {
            modo: ModoModal::Normal,
            cuenta: 0,
            operador: None,
            previo: None,
            ancla: 0,
            orden: [0; MAX_ORDEN],
            n_orden: 0,
            tipo_orden: b':',
            para_app: false,
            buscado: [0; MAX_ORDEN],
            n_buscado: 0,
            lineas: false,
        }
    }
}

impl Editor<'_> {
    /// El modo modal actual (si está encendido).
    pub fn modo_modal(&self) -> Option<ModoModal> {
        self.modal.then_some(self.estado_modal.modo)
    }

    /// Una orden `:` que la app tiene que hacer (`w`, `q`, `wq`…), sin los dos puntos. Se lee una
    /// vez.
    pub fn orden_modal(&mut self) -> Option<&[u8]> {
        if !core::mem::take(&mut self.estado_modal.para_app) {
            return None;
        }
        Some(&self.estado_modal.orden[..self.estado_modal.n_orden])
    }

    /// Lo que se escribe en la línea de órdenes (con su `:` o `/`), para mostrarla.
    pub fn linea_orden_modal(&self) -> Option<(u8, &[u8])> {
        let v = &self.estado_modal;
        (self.modal && v.modo == ModoModal::Orden).then(|| (v.tipo_orden, &v.orden[..v.n_orden]))
    }

    /// Vuelve a normal, sin nada pendiente ni selección visual.
    pub fn reiniciar_modal(&mut self) {
        self.poner_modo(ModoModal::Normal);
        self.vista_visual = None;
        self.anc = self.cur;
    }

    fn poner_modo(&mut self, m: ModoModal) {
        self.estado_modal.modo = m;
        self.estado_modal.operador = None;
        self.estado_modal.previo = None;
        self.estado_modal.cuenta = 0;
    }

    // ── Movimientos ──────────────────────────────────────────────────

    /// El comienzo de la palabra siguiente (`w`).
    fn modal_w(&self, p: usize) -> usize {
        let mut i = p;
        let palabra = i < self.n && de_palabra(self.buf[i]);
        while i < self.n && !self.buf[i].is_ascii_whitespace() && de_palabra(self.buf[i]) == palabra {
            i += 1;
        }
        while i < self.n && self.buf[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    }

    /// El final de la palabra (`e`): el último carácter de la palabra de adelante.
    fn modal_e(&self, p: usize) -> usize {
        let mut i = (p + 1).min(self.n);
        while i < self.n && self.buf[i].is_ascii_whitespace() {
            i += 1;
        }
        let palabra = i < self.n && de_palabra(self.buf[i]);
        while i + 1 < self.n && !self.buf[i + 1].is_ascii_whitespace() && de_palabra(self.buf[i + 1]) == palabra {
            i += 1;
        }
        i.min(self.n)
    }

    /// El comienzo de la palabra anterior (`b`).
    fn modal_b(&self, p: usize) -> usize {
        let mut i = p;
        while i > 0 && self.buf[i - 1].is_ascii_whitespace() {
            i -= 1;
        }
        if i == 0 {
            return 0;
        }
        let palabra = de_palabra(self.buf[i - 1]);
        while i > 0 && !self.buf[i - 1].is_ascii_whitespace() && de_palabra(self.buf[i - 1]) == palabra {
            i -= 1;
        }
        i
    }

    /// El primer carácter que no es blanco de la línea (`^`).
    fn primer_no_blanco(&self, p: usize) -> usize {
        let mut i = self.inicio_linea(p);
        let fin = self.fin_linea(p);
        while i < fin && (self.buf[i] == b' ' || self.buf[i] == b'\t') {
            i += 1;
        }
        i
    }

    /// Adónde lleva el movimiento `c` desde `p` (repetido `n` veces). `None` si `c` no es un
    /// movimiento. El segundo valor dice si el movimiento es de líneas (j, k, G, gg).
    fn movimiento(&self, c: u8, p: usize, n: u32) -> Option<(usize, bool)> {
        let n = n.max(1);
        let mut q = p;
        let lineas = matches!(c, b'j' | b'k' | b'G');
        for _ in 0..n {
            q = match c {
                b'h' => {
                    if q > self.inicio_linea(q) {
                        self.anterior(q)
                    } else {
                        q
                    }
                }
                b'l' => {
                    if q < self.fin_linea(q) {
                        self.siguiente(q)
                    } else {
                        q
                    }
                }
                b'w' => self.modal_w(q),
                b'b' => self.modal_b(q),
                b'e' => self.modal_e(q),
                b'0' => self.inicio_linea(q),
                b'^' => self.primer_no_blanco(q),
                b'$' => self.fin_linea(q),
                b'j' | b'k' => {
                    let l = self.linea_de(q);
                    let col = self.columna_de(q);
                    let destino = self.mover_filas(l, if c == b'j' { 1 } else { -1 });
                    self.pos_de_columna(self.offset_de_linea(destino), col)
                }
                _ => return None,
            };
        }
        Some((q, lineas))
    }

    // ── Operar ───────────────────────────────────────────────────────

    /// Copia [a, b) al portapapeles (`lineas`: son líneas enteras).
    /// Si no entra en el portapapeles, no copia y lo dice (`error_portapapeles`).
    fn modal_copiar(&mut self, a: usize, b: usize, lineas: bool) {
        if b - a > BYTES_PORTAPAPELES {
            self.error_portapapeles = Some(rustgraph_portapapeles::NO_ENTRA);
            return;
        }
        self.porta[..b - a].copy_from_slice(&self.buf[a..b]);
        self.n_porta = b - a;
        self.estado_modal.lineas = lineas;
        self.publicar_porta();
    }

    /// Borra [a, b) (un paso de deshacer).
    fn modal_borrar(&mut self, a: usize, b: usize) {
        if a < b {
            self.ir_a(a, false);
            self.ir_a(b, true);
            self.retroceso();
        }
    }

    /// Las líneas enteras de `p` y las `n - 1` siguientes: [inicio, fin con el salto).
    fn lineas_desde(&self, p: usize, n: u32) -> (usize, usize) {
        let a = self.inicio_linea(p);
        let mut b = self.fin_linea(p);
        for _ in 1..n.max(1) {
            if b >= self.n {
                break;
            }
            b = self.fin_linea(b + 1);
        }
        (a, (b + 1).min(self.n))
    }

    /// Aplica el operador `op` a [a, b).
    fn operar(&mut self, op: u8, a: usize, b: usize, lineas: bool) {
        let (a, b) = (a.min(b), a.max(b));
        match op {
            b'd' => {
                self.modal_copiar(a, b, lineas);
                // Borrando líneas enteras al final del texto: también el salto de antes.
                let a2 = if lineas && b == self.n && a > 0 && self.buf[b - 1] != b'\n' { a - 1 } else { a };
                self.modal_borrar(a2, b);
                if lineas {
                    let p = self.primer_no_blanco(self.cur.min(self.n));
                    self.ir_a(p, false);
                }
            }
            b'c' => {
                // En líneas, se deja la línea vacía (sin borrar su salto).
                let b2 = if lineas && b > a && self.buf[b - 1] == b'\n' { b - 1 } else { b };
                self.modal_copiar(a, b2, false);
                self.modal_borrar(a, b2);
                self.poner_modo(ModoModal::Insertar);
            }
            b'y' => {
                self.modal_copiar(a, b, lineas);
                self.ir_a(a, false);
            }
            b'>' | b'<' => {
                self.ir_a(a, false);
                self.ir_a(b.saturating_sub(1).max(a), true);
                if op == b'>' {
                    self.poner_sangria();
                } else {
                    self.quitar_sangria();
                }
                let p = self.primer_no_blanco(self.inicio_linea(a.min(self.n)));
                self.ir_a(p, false);
            }
            b'~' => {
                self.ir_a(a, false);
                self.ir_a(b, true);
                let t = &self.buf[a..b];
                let mayus = t.iter().any(|c| c.is_ascii_lowercase());
                self.cambiar_mayusculas(mayus);
                self.ir_a(a, false);
            }
            _ => {}
        }
    }

    /// Pega el portapapeles después del cursor (`p`) o antes (`P`).
    fn modal_pegar(&mut self, despues: bool) {
        if !self.traer_porta() || self.n_porta == 0 {
            return;
        }
        if self.compartido.is_some() {
            // Lo pudo copiar otra app: son líneas si termina en un salto.
            self.estado_modal.lineas = self.porta[self.n_porta - 1] == b'\n';
        }
        if self.estado_modal.lineas {
            // Líneas: debajo o encima de la del cursor.
            let destino = if despues { (self.fin_linea(self.cur) + 1).min(self.n) } else { self.inicio_linea(self.cur) };
            let falta_salto = destino == self.n && self.n > 0 && self.buf[self.n - 1] != b'\n';
            self.ir_a(destino, false);
            if falta_salto {
                // Al final de un texto sin salto final: «\n» y las líneas sin su último salto, en
                // un solo paso de deshacer.
                let m = self.n_porta;
                let sin_ultimo = if self.porta[m - 1] == b'\n' { m - 1 } else { m };
                let mut t = [0u8; BYTES_PORTAPAPELES + 1];
                t[0] = b'\n';
                t[1..1 + sin_ultimo].copy_from_slice(&self.porta[..sin_ultimo]);
                self.insertar(&t[..1 + sin_ultimo]);
                let p = self.primer_no_blanco(destino + 1);
                self.ir_a(p, false);
                return;
            }
            let inicio = self.cur;
            self.pegar();
            let p = self.primer_no_blanco(inicio);
            self.ir_a(p, false);
        } else {
            if despues && self.cur < self.fin_linea(self.cur) {
                self.ir_a(self.siguiente(self.cur), false);
            }
            self.pegar();
            let p = self.anterior(self.cur);
            self.ir_a(p, false);
        }
    }

    /// Junta la línea del cursor con la siguiente (`J`), con un blanco entre las dos.
    fn modal_juntar(&mut self) {
        let fin = self.fin_linea(self.cur);
        if fin >= self.n {
            return;
        }
        let mut b = fin + 1;
        while b < self.n && (self.buf[b] == b' ' || self.buf[b] == b'\t') {
            b += 1;
        }
        self.ir_a(fin, false);
        self.ir_a(b, true);
        self.insertar(b" ");
        let p = self.anterior(self.cur);
        self.ir_a(p, false);
    }

    /// Busca hacia adelante (o atrás) la última búsqueda.
    fn modal_buscar(&mut self, atras: bool) -> bool {
        let n = self.estado_modal.n_buscado;
        if n == 0 {
            return false;
        }
        let mut pat = [0u8; MAX_ORDEN];
        pat[..n].copy_from_slice(&self.estado_modal.buscado[..n]);
        // Desde el carácter siguiente al cursor (o el anterior).
        let p = self.cur;
        self.ir_a(if atras { p } else { self.siguiente(p) }, false);
        let op = OpcionesBusqueda { mayusculas: true, palabra: false, atras };
        let hallado = self.buscar_con(&pat[..n], op);
        let (a, _) = self.seleccion();
        self.ir_a(if hallado { a } else { p }, false);
        hallado
    }

    /// Termina una orden `:` o `/`.
    fn ejecutar_orden(&mut self) {
        let v = &self.estado_modal;
        let n = v.n_orden;
        let mut t = [0u8; MAX_ORDEN];
        t[..n].copy_from_slice(&v.orden[..n]);
        let t = &t[..n];
        let tipo = v.tipo_orden;
        self.poner_modo(ModoModal::Normal);
        if tipo == b'/' {
            self.estado_modal.buscado[..n].copy_from_slice(t);
            self.estado_modal.n_buscado = n;
            self.modal_buscar(false);
            return;
        }
        // :N
        if !t.is_empty() && t.iter().all(u8::is_ascii_digit) {
            let l = t.iter().fold(0u32, |v, &d| v.saturating_mul(10).saturating_add((d - b'0') as u32));
            self.ir_a_linea(l.max(1));
            let p = self.primer_no_blanco(self.cur);
            self.ir_a(p, false);
            return;
        }
        // :%s/a/b/g y :s/a/b/
        let (todo, resto) = if let Some(r) = t.strip_prefix(b"%s") { (true, r) } else if let Some(r) = t.strip_prefix(b"s") { (false, r) } else { (false, &t[..0]) };
        if resto.len() > 1 {
            let sep = resto[0];
            let partes = &resto[1..];
            let mut it = partes.splitn(3, |&c| c == sep);
            if let (Some(a), Some(b)) = (it.next(), it.next()) {
                let op = OpcionesBusqueda { mayusculas: true, ..OpcionesBusqueda::default() };
                if todo {
                    self.reemplazar_todo(a, b, op);
                } else {
                    // Solo en la línea del cursor: la primera.
                    let ini = self.inicio_linea(self.cur);
                    let fin = self.fin_linea(self.cur);
                    if let Some(k) = self.buf[ini..fin].windows(a.len().max(1)).position(|w| w == a) {
                        self.ir_a(ini + k, false);
                        self.ir_a(ini + k + a.len(), true);
                        self.insertar(b);
                    }
                }
                let p = self.primer_no_blanco(self.cur.min(self.n));
                self.ir_a(p, false);
                return;
            }
        }
        // Lo demás es de la app.
        self.estado_modal.orden[..n].copy_from_slice(t);
        self.estado_modal.n_orden = n;
        self.estado_modal.para_app = true;
    }

    // ── Las teclas ───────────────────────────────────────────────────

    /// Una tecla en modo modal. `None`: la tecla sigue su camino normal (escribir en Insertar).
    pub(crate) fn tecla_modal(&mut self, k: u32) -> Option<bool> {
        use rustgraph_teclado::codigo::*;
        let t = self.teclado;
        let modo = self.estado_modal.modo;
        if modo == ModoModal::Insertar {
            if k == ESC {
                self.poner_modo(ModoModal::Normal);
                if self.cur > self.inicio_linea(self.cur) {
                    let p = self.anterior(self.cur);
                    self.ir_a(p, false);
                }
                return Some(true);
            }
            return None;
        }
        if modo == ModoModal::Orden {
            match k {
                ESC => self.poner_modo(ModoModal::Normal),
                ENTER | KP_ENTER => self.ejecutar_orden(),
                RETROCESO => {
                    if self.estado_modal.n_orden == 0 {
                        self.poner_modo(ModoModal::Normal);
                    } else {
                        self.estado_modal.n_orden -= 1;
                    }
                }
                _ => {
                    if let Some(c) = t.caracter(k) {
                        let mut b = [0u8; 4];
                        let s = c.encode_utf8(&mut b).as_bytes();
                        let v = &mut self.estado_modal;
                        if v.n_orden + s.len() <= MAX_ORDEN {
                            v.orden[v.n_orden..v.n_orden + s.len()].copy_from_slice(s);
                            v.n_orden += s.len();
                        }
                    }
                }
            }
            return Some(true);
        }
        // Normal y visual: las flechas valen como h j k l; Ctrl+R rehace.
        if t.ctrl {
            return match t.letra(k) {
                Some('r') => Some(self.rehacer()),
                _ => Some(false),
            };
        }
        let c = match k {
            IZQUIERDA => b'h',
            DERECHA => b'l',
            ARRIBA => b'k',
            ABAJO => b'j',
            ESC => {
                if matches!(modo, ModoModal::Visual | ModoModal::VisualLineas) {
                    let p = self.cur;
                    self.poner_modo(ModoModal::Normal);
                    self.ir_a(p, false);
                } else {
                    self.poner_modo(ModoModal::Normal);
                }
                return Some(true);
            }
            _ => match t.caracter(k) {
                Some(ch) if ch.is_ascii() => ch as u8,
                Some(_) => return Some(false),
                None => return Some(false),
            },
        };
        Some(self.normal_o_visual(c))
    }

    pub(crate) fn normal_o_visual(&mut self, c: u8) -> bool {
        let modo = self.estado_modal.modo;
        let visual = matches!(modo, ModoModal::Visual | ModoModal::VisualLineas);
        if visual {
            // Los movimientos salen del cursor visual (la selección termina después de él).
            let vc = self.cursor_visual();
            self.anc = vc;
            self.mover_cursor(vc);
        }
        // Lo que espera un carácter: r{c}; y la segunda g.
        if let Some(prev) = self.estado_modal.previo.take() {
            match prev {
                b'r' => {
                    if self.cur < self.fin_linea(self.cur) {
                        let p = self.cur;
                        self.ir_a(p, false);
                        self.ir_a(self.siguiente(p), true);
                        self.insertar(&[c]);
                        self.ir_a(p, false);
                    }
                    self.estado_modal.cuenta = 0;
                    return true;
                }
                b'g' if c == b'g' => {
                    let l = self.estado_modal.cuenta.max(1);
                    self.estado_modal.cuenta = 0;
                    return self.ir_y_operar(self.offset_de_linea(l - 1), true, true);
                }
                _ => {}
            }
        }
        // La cuenta (un 0 al comienzo es «inicio de línea»).
        if c.is_ascii_digit() && (c != b'0' || self.estado_modal.cuenta > 0) {
            self.estado_modal.cuenta = self.estado_modal.cuenta.saturating_mul(10).saturating_add((c - b'0') as u32).min(1_000_000);
            return true;
        }
        let n = self.estado_modal.cuenta;
        // Los movimientos (con el operador pendiente, si lo hay).
        if c == b'G' {
            let l = if n == 0 { self.total_lineas } else { n };
            self.estado_modal.cuenta = 0;
            return self.ir_y_operar(self.offset_de_linea(l - 1), true, true);
        }
        if let Some((q, lineas)) = self.movimiento(c, self.cur, n) {
            self.estado_modal.cuenta = 0;
            // `cw` cambia hasta el final de la palabra (no se come el blanco).
            let q = if self.estado_modal.operador == Some(b'c') && c == b'w' { self.modal_e(self.cur) + 1 } else { q };
            // `de`, `ce`: incluyen el último carácter.
            let q = if self.estado_modal.operador.is_some() && c == b'e' { (q + 1).min(self.n) } else { q };
            return self.ir_y_operar(q, lineas, false);
        }
        if visual {
            return self.tecla_visual(c);
        }
        let op = self.estado_modal.operador;
        self.estado_modal.cuenta = 0;
        match (op, c) {
            // dd, yy, cc, >>, <<: líneas enteras.
            (Some(o), _) if o == c => {
                self.estado_modal.operador = None;
                let (a, b) = self.lineas_desde(self.cur, n);
                self.operar(o, a, b, true);
            }
            (Some(_), _) => self.estado_modal.operador = None,
            (None, b'd' | b'c' | b'y' | b'>' | b'<') => {
                self.estado_modal.operador = Some(c);
                self.estado_modal.cuenta = n;
            }
            (None, b'g' | b'r') => {
                self.estado_modal.previo = Some(c);
                self.estado_modal.cuenta = n;
            }
            (None, b'x') => {
                let (a, fin) = (self.cur, self.fin_linea(self.cur));
                let mut b = a;
                for _ in 0..n.max(1) {
                    if b < fin {
                        b = self.siguiente(b);
                    }
                }
                self.operar(b'd', a, b, false);
            }
            (None, b'X') => {
                let ini = self.inicio_linea(self.cur);
                let mut a = self.cur;
                for _ in 0..n.max(1) {
                    if a > ini {
                        a = self.anterior(a);
                    }
                }
                self.operar(b'd', a, self.cur, false);
            }
            (None, b'D') => self.operar(b'd', self.cur, self.fin_linea(self.cur), false),
            (None, b'C') => self.operar(b'c', self.cur, self.fin_linea(self.cur), false),
            (None, b'p') => self.modal_pegar(true),
            (None, b'P') => self.modal_pegar(false),
            (None, b'u') => {
                for _ in 0..n.max(1) {
                    self.deshacer();
                }
            }
            (None, b'J') => self.modal_juntar(),
            (None, b'~') => {
                let b = if self.cur < self.fin_linea(self.cur) { self.siguiente(self.cur) } else { self.cur };
                let a = self.cur;
                self.operar(b'~', a, b, false);
                self.ir_a(b.min(self.fin_linea(b)), false);
            }
            (None, b'i') => self.poner_modo(ModoModal::Insertar),
            (None, b'a') => {
                if self.cur < self.fin_linea(self.cur) {
                    self.ir_a(self.siguiente(self.cur), false);
                }
                self.poner_modo(ModoModal::Insertar);
            }
            (None, b'I') => {
                let p = self.primer_no_blanco(self.cur);
                self.ir_a(p, false);
                self.poner_modo(ModoModal::Insertar);
            }
            (None, b'A') => {
                self.ir_a(self.fin_linea(self.cur), false);
                self.poner_modo(ModoModal::Insertar);
            }
            (None, b'o') => {
                self.ir_a(self.fin_linea(self.cur), false);
                self.nueva_linea();
                self.poner_modo(ModoModal::Insertar);
            }
            (None, b'O') => {
                let ini = self.inicio_linea(self.cur);
                self.ir_a(ini, false);
                self.nueva_linea();
                let p = self.anterior(self.cur);
                self.ir_a(p.min(ini), false);
                self.poner_modo(ModoModal::Insertar);
            }
            (None, b'v') => {
                self.estado_modal.ancla = self.cur;
                self.poner_modo(ModoModal::Visual);
                self.marcar_visual();
            }
            (None, b'V') => {
                self.estado_modal.ancla = self.cur;
                self.poner_modo(ModoModal::VisualLineas);
                self.marcar_visual();
            }
            (None, b':') | (None, b'/') => {
                self.poner_modo(ModoModal::Orden);
                self.estado_modal.tipo_orden = c;
                self.estado_modal.n_orden = 0;
            }
            (None, b'n') => {
                self.modal_buscar(false);
            }
            (None, b'N') => {
                self.modal_buscar(true);
            }
            _ => return false,
        }
        true
    }

    /// Lleva el cursor a `q` o, con un operador pendiente, lo aplica de aquí a `q`.
    fn ir_y_operar(&mut self, q: usize, lineas: bool, linea_destino: bool) -> bool {
        if let Some(op) = self.estado_modal.operador.take() {
            if lineas {
                let (a1, b1) = self.lineas_desde(self.cur.min(q), 1);
                let (_, b2) = self.lineas_desde(self.cur.max(q), 1);
                self.operar(op, a1, b1.max(b2), true);
            } else {
                self.operar(op, self.cur, q, false);
            }
            return true;
        }
        let q = if linea_destino { self.primer_no_blanco(q) } else { q };
        let visual = matches!(self.estado_modal.modo, ModoModal::Visual | ModoModal::VisualLineas);
        self.col_deseada = None;
        self.ir_a(q, false);
        if visual {
            self.marcar_visual();
        }
        true
    }

    /// La selección visual: del ancla al cursor (incluido), o sus líneas enteras.
    fn marcar_visual(&mut self) {
        let (a, c) = (self.estado_modal.ancla, self.cur);
        if self.estado_modal.modo == ModoModal::VisualLineas {
            let (ini, _) = self.lineas_desde(a.min(c), 1);
            let (_, fin) = self.lineas_desde(a.max(c), 1);
            // El cursor queda donde estaba; la selección cubre las líneas.
            self.anc = ini;
            self.mover_cursor(fin);
            self.vista_visual = Some(c);
        } else {
            let (x, y) = (a.min(c), a.max(c));
            let y = if y < self.n { self.siguiente(y) } else { y };
            self.anc = x;
            self.mover_cursor(y);
            self.vista_visual = Some(c);
        }
    }

    /// Las teclas propias del modo visual.
    fn tecla_visual(&mut self, c: u8) -> bool {
        self.marcar_visual();
        let (a, b) = self.seleccion();
        let lineas = self.estado_modal.modo == ModoModal::VisualLineas;
        let op = match c {
            b'd' | b'x' => b'd',
            b'y' => b'y',
            b'c' => b'c',
            b'>' => b'>',
            b'<' => b'<',
            b'~' => b'~',
            b'o' => {
                // Al otro extremo.
                let otro = self.estado_modal.ancla;
                self.estado_modal.ancla = self.vista_visual.unwrap_or(self.cur);
                self.ir_a(otro, false);
                self.marcar_visual();
                return true;
            }
            _ => return false,
        };
        self.poner_modo(ModoModal::Normal);
        self.vista_visual = None;
        self.operar(op, a, b, lineas);
        if op != b'c' {
            self.poner_modo(ModoModal::Normal);
        }
        true
    }

    /// El cursor de verdad en visual (la selección termina después de él).
    pub(crate) fn cursor_visual(&self) -> usize {
        match (self.modal, self.vista_visual) {
            (true, Some(c)) if matches!(self.estado_modal.modo, ModoModal::Visual | ModoModal::VisualLineas) => c,
            _ => self.cur,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{editor, tecla, txt};
    use rustgraph_teclado::{caracter_de, codigo, Distribucion};
    use std::vec;
    extern crate std;

    /// La tecla (y si va con Mayús) que escribe `c` en el teclado de EE. UU.
    fn tecla_de(c: char) -> (u32, bool) {
        for k in 1..90 {
            for m in [false, true] {
                if caracter_de(Distribucion::Us, k, m, false) == Some(c) {
                    return (k, m);
                }
            }
        }
        panic!("no hay tecla para {c:?}");
    }

    /// Escribe una secuencia de teclas de modal («<esc>» y «<cr>» son Escape y Enter).
    fn modal(e: &mut Editor, s: &str) {
        let mut resto = s;
        while !resto.is_empty() {
            if let Some(r) = resto.strip_prefix("<esc>") {
                tecla(e, codigo::ESC);
                resto = r;
                continue;
            }
            if let Some(r) = resto.strip_prefix("<cr>") {
                tecla(e, codigo::ENTER);
                resto = r;
                continue;
            }
            let c = resto.chars().next().unwrap();
            let (k, m) = tecla_de(c);
            e.teclado.mayus = m;
            tecla(e, k);
            e.teclado.mayus = false;
            resto = &resto[c.len_utf8()..];
        }
    }

    fn con_modal<'b>(b: &'b mut [u8], t: &str) -> Editor<'b> {
        let mut e = editor(b, t);
        e.modal = true;
        e.ir_a(0, false);
        e
    }

    #[test]
    fn moverse() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b, "G1 X10 Y20\n  M3 S1000\nM30");
        modal(&mut e, "w");
        assert_eq!(e.cur, 3);
        modal(&mut e, "2w");
        assert_eq!(e.cur, 11 + 2); // «M3» de la línea 2
        modal(&mut e, "b");
        assert_eq!(e.cur, 7);
        modal(&mut e, "e");
        assert_eq!(e.cur, 9);
        modal(&mut e, "$");
        assert_eq!(e.cur, 10);
        modal(&mut e, "j^");
        assert_eq!(e.cur, 13);
        modal(&mut e, "0");
        assert_eq!(e.cur, 11);
        modal(&mut e, "G");
        assert_eq!(e.linea_cursor(), 3);
        modal(&mut e, "gg");
        assert_eq!(e.cur, 0);
        modal(&mut e, "2G");
        assert_eq!(e.cur, 13);
        modal(&mut e, "lll");
        assert_eq!(e.cur, 16);
        modal(&mut e, "kh");
        assert_eq!(e.linea_cursor(), 1);
        // En normal, las letras no se escriben.
        assert_eq!(txt(&e), "G1 X10 Y20\n  M3 S1000\nM30");
    }

    #[test]
    fn borrar_copiar_y_pegar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b, "uno\ndos\ntres\ncuatro");
        modal(&mut e, "dd");
        assert_eq!(txt(&e), "dos\ntres\ncuatro");
        modal(&mut e, "p");
        assert_eq!(txt(&e), "dos\nuno\ntres\ncuatro");
        modal(&mut e, "2yyGp");
        assert_eq!(txt(&e), "dos\nuno\ntres\ncuatro\nuno\ntres");
        modal(&mut e, "u");
        assert_eq!(txt(&e), "dos\nuno\ntres\ncuatro");
        modal(&mut e, "ggxx");
        assert_eq!(txt(&e), "s\nuno\ntres\ncuatro");
        modal(&mut e, "u");
        modal(&mut e, "u");
        assert_eq!(txt(&e), "dos\nuno\ntres\ncuatro");
        // dw, D, y Ctrl+R rehace.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b2, "G1 X10 Y20");
        modal(&mut e, "wdw");
        assert_eq!(txt(&e), "G1 Y20");
        modal(&mut e, "D");
        assert_eq!(txt(&e), "G1 ");
        modal(&mut e, "u");
        e.teclado.ctrl = true;
        tecla(&mut e, 19); // Ctrl+R
        e.teclado.ctrl = false;
        assert_eq!(txt(&e), "G1 ");
        // dd en la última línea se lleva también el salto de antes.
        let mut b3 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b3, "a\nb");
        modal(&mut e, "jdd");
        assert_eq!(txt(&e), "a");
    }

    #[test]
    fn insertar_cambiar_y_juntar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b, "G1 X10\nG0 Z5");
        modal(&mut e, "A F600<esc>");
        assert_eq!(txt(&e), "G1 X10 F600\nG0 Z5");
        assert_eq!(e.modo_modal(), Some(ModoModal::Normal));
        modal(&mut e, "0wcwX20<esc>");
        assert_eq!(txt(&e), "G1 X20 F600\nG0 Z5");
        modal(&mut e, "oM5<esc>");
        assert_eq!(txt(&e), "G1 X20 F600\nM5\nG0 Z5");
        modal(&mut e, "ggJ");
        assert_eq!(txt(&e), "G1 X20 F600 M5\nG0 Z5");
        modal(&mut e, "0rgw~");
        assert_eq!(txt(&e), "g1 x20 F600 M5\nG0 Z5");
        modal(&mut e, "jcc(fin)<esc>");
        assert_eq!(txt(&e), "g1 x20 F600 M5\n(fin)");
        modal(&mut e, "gg>>");
        assert_eq!(txt(&e), "\tg1 x20 F600 M5\n(fin)");
    }

    #[test]
    fn visual() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b, "uno dos tres\ncuatro\ncinco");
        modal(&mut e, "wvey");
        assert_eq!(&e.porta[..e.n_porta], b"dos");
        assert_eq!(e.modo_modal(), Some(ModoModal::Normal));
        modal(&mut e, "Vjd");
        assert_eq!(txt(&e), "cinco");
        modal(&mut e, "u");
        assert_eq!(txt(&e), "uno dos tres\ncuatro\ncinco");
        modal(&mut e, "gg0vl~");
        assert_eq!(txt(&e), "UNo dos tres\ncuatro\ncinco");
    }

    #[test]
    fn ordenes_y_busqueda() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = con_modal(&mut b, "G1 X1\nG1 X2\nG1 X3");
        modal(&mut e, ":3<cr>");
        assert_eq!(e.linea_cursor(), 3);
        modal(&mut e, ":%s/X/Y/g<cr>");
        assert_eq!(txt(&e), "G1 Y1\nG1 Y2\nG1 Y3");
        modal(&mut e, "gg:s/G1/G0/<cr>");
        assert_eq!(txt(&e), "G0 Y1\nG1 Y2\nG1 Y3");
        modal(&mut e, "/Y3<cr>");
        assert_eq!(e.cur, 15);
        modal(&mut e, "N");
        assert_eq!(e.cur, 15);
        modal(&mut e, "/Y<cr>");
        assert_eq!(e.cur, 3);
        modal(&mut e, "n");
        assert_eq!(e.cur, 9);
        // Lo que no es del editor, para la app.
        modal(&mut e, ":w<cr>");
        assert_eq!(e.orden_modal(), Some(&b"w"[..]));
        assert_eq!(e.orden_modal(), None);
        // Escape cancela la orden.
        modal(&mut e, ":wq<esc>");
        assert_eq!(e.orden_modal(), None);
        assert_eq!(e.modo_modal(), Some(ModoModal::Normal));
    }
}
