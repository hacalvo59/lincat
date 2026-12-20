//! rustgraph-entrada-texto: campo de texto editable de una línea.
//!
//! Estado fijo (sin alloc, sin recursión): un buffer de [`CAP_MAX`] bytes de
//! UTF-8 (cualquier letra menos las de control), cursor y anclaje de selección
//! en índices de byte, siempre en el límite de una letra (moverse, borrar y
//! elegir van de a letras enteras), desplazamiento horizontal en píxeles
//! (scroll) y modo contraseña. Lee teclas crudas de evdev con el teclado de la
//! app (`procesar_tecla_con`: la distribución, acentos y teclas muertas) y dibuja una caja con relleno, borde y brillo de foco sobre una
//! `Surface` con la paleta de `rustgraph-aspecto`.
//!
//! El foco lo decide el contenedor con `poner_foco`; la tecla MAYÚS la reporta
//! el anfitrión como `mayus` (extiende la selección y produce mayúsculas).
//!
//! Filosofía RustGraph: `#![no_std]`, sin alloc, coste por frame acotado al
//! bbox de la caja (dos pasadas: caja y contenido).

#![no_std]

use core::str::from_utf8;
use rustgraph_aspecto::Paleta;
use motor::{Point2D, Rect};
use rustgraph_render::{cobertura16, sdf16_round_rect, Surface};
use rustgraph_texto::{alto_texto, ancho_texto, dibujar_texto};

/// Capacidad fija del texto, en bytes de UTF-8 (una «ñ» o una «á» ocupan dos).
pub const CAP_MAX: usize = 256;

/// Por qué un texto no entra en el campo ([`Campo::con_texto`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCabe {
    /// Tiene más de [`CAP_MAX`] bytes.
    Largo { tiene: usize },
    /// La letra que empieza en esa posición (en bytes) es de control (o es un
    /// salto en un campo de una línea).
    Caracter { posicion: usize },
}

/// ¿Entra `s` en un campo (multilínea o no)? Lo mismo que revisa
/// [`Campo::con_texto`], para preguntarlo antes de crear el campo.
pub fn cabe(s: &str, multilinea: bool) -> Result<(), NoCabe> {
    if s.len() > CAP_MAX {
        return Err(NoCabe::Largo { tiene: s.len() });
    }
    for (i, c) in s.char_indices() {
        if c.is_control() && !(multilinea && c == '\n') {
            return Err(NoCabe::Caracter { posicion: i });
        }
    }
    Ok(())
}

impl NoCabe {
    /// El error en castellano, para mostrarlo.
    pub const fn mensaje(&self) -> &'static str {
        match self {
            NoCabe::Largo { .. } => "el texto pasa los 256 bytes del campo: acortarlo",
            NoCabe::Caracter { .. } => "el campo no lleva letras de control (los saltos, solo si es multilínea)",
        }
    }
}

/// Alto de una línea de texto en el modo multilínea (interlineado incluido).
pub const ALTO_LINEA: i32 = (alto_texto() + 2) as i32;

/// Medio periodo del parpadeo del cursor: visible un medio, invisible el
/// otro. La fase la decide el momento que entra a `dibujar`
/// (`momento / PARPADEO_NS % 2`), así que el anfitrión decide cuándo
/// redibujar y la lógica queda pura y determinista.
pub const PARPADEO_NS: u64 = 530_000_000;

/// Slice de bytes como `&str` (cortado en límites de letra, siempre es UTF-8).
fn str_de(b: &[u8]) -> &str {
    from_utf8(b).unwrap_or("")
}
/// Margen interior horizontal (px) entre el borde y el texto.
pub const PAD: i32 = 10;
/// Radio de esquina de la caja (px).
pub const RADIO: u32 = 6;
/// Ancho del cursor de inserción (px).
const ANCHO_CURSOR: u32 = 2;

/// Códigos de tecla evdev que entiende el campo (los mismos que publica
/// `Evento::TeclaPresionada`; ver `input`).
pub mod linea;

pub mod tecla {
    pub const RETROCESO: u32 = 14;
    pub const ENTER: u32 = 28;
    pub const ESPACIO: u32 = 57;
    pub const INICIO: u32 = 102;
    pub const ARRIBA: u32 = 103;
    pub const FIN: u32 = 107;
    pub const ABAJO: u32 = 108;
    pub const IZQUIERDA: u32 = 105;
    pub const DERECHA: u32 = 106;
    pub const SUPRIMIR: u32 = 111;
}

/// Campo de texto editable de una línea.
///
/// Invariante: guarda UTF-8 sin letras de control (salvo `\n` en multilínea), y
/// el cursor y el anclaje están siempre en el límite de una letra.
#[derive(Copy, Clone, Debug)]
pub struct Campo {
    b: [u8; CAP_MAX],
    n: usize,
    /// Cursor de inserción (índice de byte en 0..=n).
    cur: usize,
    /// Anclaje de la selección (índice de byte en 0..=n).
    anc: usize,
    /// Modo contraseña: dibuja asteriscos, guarda el texto real. Solo en una
    /// línea (`multi` y `pass` se excluyen: el último que se activa gana).
    pass: bool,
    /// Modo multilínea: acepta saltos `\n` (ENTER los inserta), envuelve las
    /// líneas al ancho de la caja y hace scroll vertical.
    multi: bool,
    /// El contenedor decide cuándo el campo tiene el foco.
    foco: bool,
    /// Desplazamiento horizontal del texto (px positivos = se recortó a la
    /// izquierda). Lo fija `dibujar` para mantener el cursor a la vista.
    desp: i32,
    /// Desplazamiento vertical del texto (px, solo multilínea).
    despv: i32,
    /// Ancho útil de texto de la última caja dibujada (px): lo usan ARRIBA/
    /// ABAJO e INICIO/FIN para decidir los cortes de línea visibles. 0 = sin
    /// dibujar todavía (las líneas visibles son las lógicas, sin envolver).
    disp: i32,
    /// La tecla muerta que espera su letra (´ + a = á).
    muerta: Option<char>,
}

/// Todo lo que guarda un campo, a la vista: para llevarlo a otro lado (el tensor de un widget)
/// y traerlo de vuelta igual ([`Campo::partes`], [`Campo::de_partes`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PartesCampo {
    pub texto: [u8; CAP_MAX],
    pub largo: usize,
    pub cursor: usize,
    pub ancla: usize,
    pub contrasena: bool,
    pub multilinea: bool,
    pub foco: bool,
    pub desp: i32,
    pub despv: i32,
    pub ancho_util: i32,
    /// La tecla muerta que espera su letra.
    pub muerta: Option<char>,
}

impl Campo {
    /// Lo que guarda, a la vista (después del largo, ceros: lo que quedó de antes no cuenta).
    pub fn partes(&self) -> PartesCampo {
        let mut texto = [0u8; CAP_MAX];
        texto[..self.n].copy_from_slice(&self.b[..self.n]);
        PartesCampo { texto, largo: self.n, cursor: self.cur, ancla: self.anc, contrasena: self.pass, multilinea: self.multi, foco: self.foco, desp: self.desp, despv: self.despv, ancho_util: self.disp, muerta: self.muerta }
    }

    /// Un campo con esas partes. Lo que no respeta lo que guarda un campo (un largo de más, un
    /// cursor fuera del texto o a mitad de una letra, un texto que no es UTF-8 o con una letra
    /// de control) da `None`.
    pub fn de_partes(p: &PartesCampo) -> Option<Self> {
        if p.largo > CAP_MAX || p.cursor > p.largo || p.ancla > p.largo || (p.contrasena && p.multilinea) {
            return None;
        }
        let texto = from_utf8(&p.texto[..p.largo]).ok()?;
        cabe(texto, p.multilinea).ok()?;
        if !texto.is_char_boundary(p.cursor) || !texto.is_char_boundary(p.ancla) {
            return None;
        }
        let mut b = [0u8; CAP_MAX];
        b[..p.largo].copy_from_slice(&p.texto[..p.largo]);
        Some(Self { b, n: p.largo, cur: p.cursor, anc: p.ancla, pass: p.contrasena, multi: p.multilinea, foco: p.foco, desp: p.desp, despv: p.despv, disp: p.ancho_util, muerta: p.muerta })
    }

    /// Acomoda la vista a la caja `r` (la misma de [`Campo::dibujar`]): guarda el ancho útil y
    /// corre el texto para que el cursor se vea. Es lo que hace `dibujar` antes de pintar; quien
    /// guarda el campo en otro lado lo llama en su vuelta, y el dibujo ya no cambia nada.
    pub fn ajustar(&mut self, r: Rect) {
        if r.is_empty() || r.w < 5 || r.h < 5 {
            return;
        }
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        self.disp = (caja.w as i32 - 2 * PAD).max(0);
        if self.multi {
            self.asegurar_scroll_vertical(caja);
        } else {
            self.asegurar_scroll(r);
        }
    }

    /// Campo vacío, sin foco, normal.
    pub const fn nuevo() -> Self {
        Self {
            b: [0; CAP_MAX],
            n: 0,
            cur: 0,
            anc: 0,
            pass: false,
            multi: false,
            foco: false,
            desp: 0,
            despv: 0,
            disp: 0,
            muerta: None,
        }
    }

    // ── Límites de letra ─────────────────────────────────────────────────────

    /// ¿Empieza una letra en `i` (o es el final)? Un byte de continuación de UTF-8
    /// es `10xxxxxx`.
    fn es_limite(&self, i: usize) -> bool {
        i >= self.n || self.b[i] & 0xC0 != 0x80
    }

    /// El comienzo de la letra anterior a `i`.
    fn anterior(&self, i: usize) -> usize {
        let mut j = i.min(self.n).saturating_sub(1);
        while j > 0 && !self.es_limite(j) {
            j -= 1;
        }
        j
    }

    /// El comienzo de la letra siguiente a `i` (o el final).
    fn siguiente(&self, i: usize) -> usize {
        if i >= self.n {
            return self.n;
        }
        let mut j = i + 1;
        while !self.es_limite(j) {
            j += 1;
        }
        j
    }

    /// `i`, llevado al comienzo de la letra donde cae.
    fn piso(&self, i: usize) -> usize {
        let mut j = i.min(self.n);
        while !self.es_limite(j) {
            j -= 1;
        }
        j
    }

    /// Cuántas letras hay en `[a, b)`.
    fn letras(&self, a: usize, b: usize) -> usize {
        self.b[a..b].iter().filter(|&&c| c & 0xC0 != 0x80).count()
    }

    /// Reemplaza todo el texto; el cursor y el anclaje van al final.
    /// Entra cualquier texto UTF-8 sin letras de control (`\n` sí, en modo multilínea), hasta
    /// [`CAP_MAX`]. Si algo no entra lo dice ([`NoCabe`]) y no cambia nada:
    /// nunca recorta callado. `Ok` dice si el texto cambió.
    pub fn con_texto(&mut self, s: &str) -> Result<bool, NoCabe> {
        cabe(s, self.multi)?;
        let cambia = self.texto() != s;
        self.b[..s.len()].copy_from_slice(s.as_bytes());
        self.n = s.len();
        self.cur = self.n;
        self.anc = self.n;
        self.desp = 0;
        self.despv = 0;
        Ok(cambia)
    }

    /// Borra todo. La selección y el cursor vuelven al inicio.
    pub fn vaciar(&mut self) -> bool {
        let habia = self.n > 0;
        self.muerta = None;
        self.n = 0;
        self.cur = 0;
        self.anc = 0;
        self.desp = 0;
        self.despv = 0;
        habia
    }

    /// Texto real guardado (aunque esté en modo contraseña).
    pub fn texto(&self) -> &str {
        from_utf8(&self.b[..self.n]).unwrap_or("")
    }

    /// Activa/desactiva el modo contraseña. El texto no se toca. Es
    /// excluyente con el modo multilínea (el último que se activa gana: al
    /// pasar a contraseña se caen los saltos del texto).
    pub fn poner_contrasena(&mut self, on: bool) -> bool {
        if self.pass == on {
            return false;
        }
        self.pass = on;
        if on {
            self.multi = false;
            self.compactar_saltos();
        }
        true
    }

    pub const fn es_contrasena(&self) -> bool {
        self.pass
    }

    /// Activa/desactiva el modo multilínea. Al desactivarlo se caen los
    /// saltos `\n` del texto. Es excluyente con el modo contraseña.
    pub fn poner_multilinea(&mut self, on: bool) -> bool {
        if self.multi == on {
            return false;
        }
        self.multi = on;
        if on {
            self.pass = false;
        } else {
            self.compactar_saltos();
        }
        true
    }

    pub const fn es_multilinea(&self) -> bool {
        self.multi
    }

    /// Quita los saltos `\n` del texto (al salir del modo multilínea).
    fn compactar_saltos(&mut self) {
        if self.b[..self.n].contains(&b'\n') {
            let mut m = 0;
            for i in 0..self.n {
                let c = self.b[i];
                if c != b'\n' {
                    self.b[m] = c;
                    m += 1;
                }
            }
            self.n = m;
        }
        self.cur = self.cur.min(self.n);
        self.anc = self.anc.min(self.n);
    }

    /// Da o quita el foco. Al perderlo se suelta la selección.
    pub fn poner_foco(&mut self, on: bool) -> bool {
        if self.foco == on {
            return false;
        }
        self.foco = on;
        if !on {
            self.soltar_seleccion();
        }
        true
    }

    pub const fn tiene_foco(&self) -> bool {
        self.foco
    }

    /// Selección como rango de bytes `(desde, hasta)`, `desde <= hasta`.
    pub const fn seleccion(&self) -> (usize, usize) {
        if self.anc <= self.cur {
            (self.anc, self.cur)
        } else {
            (self.cur, self.anc)
        }
    }

    /// ¿Hay texto seleccionado?
    pub const fn hay_seleccion(&self) -> bool {
        self.anc != self.cur
    }

    /// Selecciona todo el texto (cursor al final, ancla al inicio).
    pub fn seleccionar_todo(&mut self) -> bool {
        if self.n == 0 && self.anc == 0 && self.cur == 0 {
            return false;
        }
        self.anc = 0;
        self.cur = self.n;
        true
    }

    /// Colapsa la selección: cursor y anclaje juntos en el cursor actual.
    pub fn soltar_seleccion(&mut self) -> bool {
        if self.anc == self.cur {
            return false;
        }
        self.anc = self.cur;
        true
    }

    /// Inserta un carácter si es ASCII imprimible (para cualquier letra, [`Campo::letra`]).
    /// Reemplaza la selección.
    pub fn caracter(&mut self, c: u8) -> bool {
        if !(32..=126).contains(&c) {
            return false;
        }
        self.insertar(c as char)
    }

    /// Inserta una letra cualquiera (con acento, eñe…) si no es de control.
    /// Reemplaza la selección. `false` si es de control o no entra.
    pub fn letra(&mut self, c: char) -> bool {
        if c.is_control() {
            return false;
        }
        self.insertar(c)
    }

    /// Inserta un salto de línea (solo multilínea). Reemplaza la selección.
    pub fn salto_linea(&mut self) -> bool {
        if !self.multi {
            return false;
        }
        self.insertar('\n')
    }

    /// Inserta una letra (imprimible o salto) en el cursor.
    fn insertar(&mut self, c: char) -> bool {
        self.borrar_seleccion();
        let mut u = [0u8; 4];
        let u = c.encode_utf8(&mut u).as_bytes();
        if self.n + u.len() > CAP_MAX {
            return false;
        }
        self.b.copy_within(self.cur..self.n, self.cur + u.len());
        self.b[self.cur..self.cur + u.len()].copy_from_slice(u);
        self.n += u.len();
        self.cur += u.len();
        // Toda inserción colapsa la selección en el cursor (también al
        // escribir el primer carácter de un campo recién vaciado).
        self.anc = self.cur;
        true
    }

    /// BORRAR (atrás): borra la selección, o el carácter a la izquierda.
    pub fn retroceso(&mut self) -> bool {
        if self.hay_seleccion() {
            return self.borrar_seleccion();
        }
        if self.cur == 0 {
            return false;
        }
        let a = self.anterior(self.cur);
        self.b.copy_within(self.cur..self.n, a);
        self.n -= self.cur - a;
        self.cur = a;
        self.anc = self.cur;
        true
    }

    /// SUPR: borra la selección, o el carácter a la derecha.
    pub fn suprimir(&mut self) -> bool {
        if self.hay_seleccion() {
            return self.borrar_seleccion();
        }
        if self.cur == self.n {
            return false;
        }
        let b = self.siguiente(self.cur);
        self.b.copy_within(b..self.n, self.cur);
        self.n -= b - self.cur;
        self.anc = self.cur;
        true
    }

    /// Borra el rango seleccionado (si lo hay) y colapsa el cursor en él.
    pub fn borrar_seleccion(&mut self) -> bool {
        if !self.hay_seleccion() {
            return false;
        }
        let (s0, s1) = self.seleccion();
        self.b.copy_within(s1..self.n, s0);
        self.n -= s1 - s0;
        self.cur = s0;
        self.anc = s0;
        true
    }

    /// Mueve el cursor `d` letras (−1 izquierda, +1 derecha). Con
    /// `extender` (MAYÚS) la selección crece desde su anclaje.
    pub fn mover(&mut self, d: isize, extender: bool) -> bool {
        let mut nueva = self.cur;
        for _ in 0..d.unsigned_abs() {
            nueva = if d < 0 { self.anterior(nueva) } else { self.siguiente(nueva) };
        }
        if nueva == self.cur && nueva == self.anc {
            return false;
        }
        self.cur = nueva;
        if !extender {
            self.anc = nueva;
        }
        true
    }

    /// Salta a una posición absoluta (`INICIO` es 0, `FIN` es el largo).
    pub fn ir_a(&mut self, pos: usize, extender: bool) -> bool {
        let pos = self.piso(pos);
        if pos == self.cur && pos == self.anc {
            return false;
        }
        self.cur = pos;
        if !extender {
            self.anc = pos;
        }
        true
    }

    /// Interpreta una tecla evdev cruda: edición y navegación, y letras,
    /// dígitos y símbolos con su variante MAYÚS. Devuelve si cambió algo
    /// (ENTER en modo una línea, ESC y TAB quedan para el contenedor).
    /// `mayus` es el estado de MAYÚS que reporta el anfitrión.
    pub fn procesar_tecla(&mut self, k: u32, mayus: bool) -> bool {
        match k {
            tecla::RETROCESO => self.retroceso(),
            tecla::SUPRIMIR => self.suprimir(),
            tecla::IZQUIERDA => self.mover(-1, mayus),
            tecla::DERECHA => self.mover(1, mayus),
            // Multilínea: ARRIBA/ABAJO cambian de línea visible conservando
            // la columna; INICIO/FIN van al inicio/fin de la línea visible;
            // ENTER inserta un salto.
            tecla::ARRIBA if self.multi => self.mover_linea(-1, mayus),
            tecla::ABAJO if self.multi => self.mover_linea(1, mayus),
            tecla::INICIO if self.multi => {
                let (a, _) = self.rango_linea_cursor();
                self.ir_a(a, mayus)
            }
            tecla::FIN if self.multi => {
                let (_, b) = self.rango_linea_cursor();
                self.ir_a(b, mayus)
            }
            tecla::ENTER if self.multi => self.salto_linea(),
            // Una línea: INICIO/FIN son el inicio/fin del texto.
            tecla::INICIO => self.ir_a(0, mayus),
            tecla::FIN => self.ir_a(self.n, mayus),
            _ => match caracter_de(k, mayus) {
                Some(c) => self.caracter(c),
                None => false,
            },
        }
    }

    /// Lo mismo que [`procesar_tecla`](Self::procesar_tecla), con el teclado de la app: su
    /// distribución (acentos, eñes, AltGr) y las teclas muertas (´ + a = á; la muerta espera
    /// guardada en el campo). Mayús es la del teclado. `true` si hizo algo: escribió, borró,
    /// movió el cursor o dejó una tecla muerta esperando.
    pub fn procesar_tecla_con(&mut self, k: u32, t: &rustgraph_teclado::Teclado) -> bool {
        let mayus = t.mayus;
        let edicion = matches!(k, tecla::RETROCESO | tecla::SUPRIMIR | tecla::IZQUIERDA | tecla::DERECHA | tecla::INICIO | tecla::FIN)
            || (self.multi && matches!(k, tecla::ARRIBA | tecla::ABAJO | tecla::ENTER));
        if edicion {
            return self.procesar_tecla(k, mayus);
        }
        let antes = self.muerta;
        let mut cambio = false;
        for c in rustgraph_teclado::componer(&mut self.muerta, t, k) {
            cambio |= self.letra(c);
        }
        cambio || self.muerta != antes
    }

    // ── Mouse: clic y arrastre de la selección ───────────────────────────────

    /// Índice de byte más cercano al punto `p` (pantalla) sobre la caja
    /// completa `r` (la misma que recibe `dibujar`). El clic por arriba de la
    /// primera línea va a su inicio y por debajo de la última al final del
    /// texto; dentro de una línea, la posición cuya x se acerque más gana.
    fn posicion_de(&self, p: Point2D, r: Rect) -> usize {
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        let x0 = caja.x + PAD;
        let y0 = caja.y + 6;
        // Fila de la línea visible (solo multi; en una línea el alto no
        // importa y el envoltorio tampoco: disp 0 = la línea lógica entera).
        let fila = if self.multi {
            let rel = p.y - (y0 - self.despv);
            if rel < 0 { 0 } else { rel / ALTO_LINEA }
        } else {
            0
        };
        let disp = if self.multi { self.disp } else { 0 };
        let mut k = -1i32;
        let mut res = self.n;
        let mut visto = false;
        self.por_linea_visible(disp, |a, b, _, _| {
            if visto { return; }
            k += 1;
            if (k as i32) < fila { return; }
            visto = true;
            let mut x = x0 - self.desp;
            res = self.mas_cerca(a, b, &mut x, p.x);
        });
        res
    }

    /// Clic sobre la caja: colapsa la selección y deja el cursor en la
    /// posición del punto.
    pub fn clic(&mut self, p: Point2D, r: Rect) {
        let i = self.posicion_de(p, r);
        self.cur = i;
        self.anc = i;
    }

    /// Arrastre con el botón presionado: extiende la selección desde el
    /// ancla (donde quedó el clic) hasta la posición del punto.
    pub fn arrastrar_a(&mut self, p: Point2D, r: Rect) {
        self.cur = self.posicion_de(p, r);
    }

    /// Desplazamiento horizontal activo (px). 0 = el texto empieza en el borde.
    pub const fn desp_px(&self) -> i32 {
        self.desp
    }

    /// Desplaza el texto horizontalmente para mantener el cursor a la vista:
    /// no más lejos que el final del texto, y el cursor dentro de la franja
    /// visible. `r` es la caja completa (con borde).
    fn asegurar_scroll(&mut self, r: Rect) {
        let disp = (r.w as i32 - 4 - 2 * PAD).max(0);
        let extra = (ancho_texto(self.texto()) as i32 - disp).max(0);
        let mut d = self.desp.clamp(0, extra);
        let xc = PAD + ancho_texto(str_de(&self.b[..self.cur])) as i32 - d;
        if xc > PAD + disp {
            d += xc - (PAD + disp);
        }
        if xc < PAD {
            d -= PAD - xc;
        }
        self.desp = d.clamp(0, extra);
    }

    /// Desplazamiento vertical para mantener el cursor a la vista (solo
    /// multilínea): sin scroll horizontal (el texto se envuelve a la caja),
    /// no más lejos del final del texto, y la línea del cursor dentro de la
    /// franja visible (`caja.h` − 6 px por lado). `caja` es la caja interior.
    fn asegurar_scroll_vertical(&mut self, caja: Rect) {
        self.desp = 0;
        let franja = (caja.h as i32 - 12).max(0);
        let total = self.alto_total(self.disp);
        let mut d = self.despv.clamp(0, (total - franja).max(0));
        let yc = self.fila_del_cursor().0;
        if yc + ALTO_LINEA > d + franja {
            d = yc + ALTO_LINEA - franja;
        }
        if yc < d {
            d = yc;
        }
        self.despv = d.clamp(0, (total - franja).max(0));
    }

    // ── Líneas visibles (ajuste de línea del modo multilínea) ───────────────

    /// De los límites de letra de `[a, b]`, el más cerca de `objetivo` (en x): `x` es la x de
    /// `a` y avanza letra por letra.
    fn mas_cerca(&self, a: usize, b: usize, x: &mut i32, objetivo: i32) -> usize {
        let mut mejor_i = a;
        let mut mejor_d = i32::MAX;
        let mut i = a;
        loop {
            let dx = (*x - objetivo).abs();
            if dx < mejor_d {
                mejor_d = dx;
                mejor_i = i;
            }
            if i >= b {
                break;
            }
            let j = self.siguiente(i).min(b);
            *x += self.ancho_de(i, j);
            i = j;
        }
        mejor_i
    }

    /// Ancho en px del rango de bytes `[a, b)`.
    fn ancho_de(&self, a: usize, b: usize) -> i32 {
        ancho_texto(str_de(&self.b[a..b])) as i32
    }

    /// Recorre las líneas visibles del texto (cortes por `\n` y por ajuste
    /// de línea al ancho `disp`) y llama a `f(inicio, fin, ancho_px, y_px)`
    /// por cada una: `[inicio, fin)` es el rango de bytes de la línea
    /// visible, `ancho_px` su ancho y `y_px` su origen vertical en px desde
    /// la primera línea. Sin alloc ni recursión: O(len) con contadores.
    ///
    /// Con `disp <= 0` no se envuelve: las líneas visibles son las lógicas
    /// (lo que pasa antes del primer dibujo).
    fn por_linea_visible<F: FnMut(usize, usize, i32, i32)>(&self, disp: i32, mut f: F) {
        let envolver = disp > 0;
        let mut y = 0i32;
        let mut i = 0usize;
        loop {
            // Línea lógica [i, e): hasta el salto o el final. Con el texto
            // vacío se emite una única línea visible vacía (donde van el
            // cursor y el marcador).
            let mut e = i;
            while e < self.n && self.b[e] != b'\n' {
                e += 1;
            }
            if envolver {
                // Cortes por palabra dentro de la línea lógica.
                let mut k = i; // inicio de la línea visible actual
                let mut x = 0i32; // ancho acumulado de la línea visible
                let mut j = i;
                while j < e {
                    // Palabra [j, p) y espacios que la siguen [p, q).
                    let mut p = j;
                    while p < e && self.b[p] != b' ' {
                        p += 1;
                    }
                    let mut q = p;
                    while q < e && self.b[q] == b' ' {
                        q += 1;
                    }
                    let w_pal = self.ancho_de(j, p);
                    if x > 0 && x + w_pal > disp {
                        // La palabra no cabe: cerrar la línea visible aquí
                        // (los espacios de la cola quedan con la línea).
                        f(k, j, x, y);
                        y += ALTO_LINEA;
                        k = j;
                        x = 0;
                    }
                    if w_pal > disp {
                        // La palabra sola no cabe: se rompe por caracteres.
                        let mut m = j;
                        while m < p {
                            let sig = self.siguiente(m).min(p);
                            let wm = self.ancho_de(m, sig);
                            if x > 0 && x + wm > disp {
                                f(k, m, x, y);
                                y += ALTO_LINEA;
                                k = m;
                                x = 0;
                            }
                            x += wm;
                            m = sig;
                        }
                    } else {
                        x += w_pal;
                    }
                    x += self.ancho_de(p, q);
                    j = q;
                }
                // La última (o única) línea visible de esta línea lógica.
                f(k, e, x, y);
            } else {
                // Sin envolver: la línea lógica entera es visible.
                f(i, e, self.ancho_de(i, e), y);
            }
            y += ALTO_LINEA;
            if e >= self.n {
                break;
            }
            i = e + 1; // saltar el salto de línea
        }
    }

    /// Alto total del texto envuelto a `disp` (px). El texto vacío mide una
    /// línea (donde van el cursor y el marcador).
    fn alto_total(&self, disp: i32) -> i32 {
        let mut alto = 0;
        self.por_linea_visible(disp, |_, _, _, y| alto = y + ALTO_LINEA);
        alto
    }

    /// Línea visible que contiene al cursor (la primera que cumple
    /// `inicio <= cur <= fin`): su origen vertical y la x del cursor en px.
    fn fila_del_cursor(&self) -> (i32, i32) {
        let mut fila = (0i32, 0i32);
        let mut visto = false;
        self.por_linea_visible(self.disp, |a, b, _, y| {
            if !visto && a <= self.cur && self.cur <= b {
                fila = (y, self.ancho_de(a, self.cur));
                visto = true;
            }
        });
        fila
    }

    /// Rango de bytes `[inicio, fin)` de la línea visible del cursor.
    fn rango_linea_cursor(&self) -> (usize, usize) {
        let mut r = (0usize, self.n);
        let mut visto = false;
        self.por_linea_visible(self.disp, |a, b, _, _| {
            if !visto && a <= self.cur && self.cur <= b {
                r = (a, b);
                visto = true;
            }
        });
        r
    }

    /// Mueve el cursor a la línea visible contigua (±1) conservando la
    /// columna: el índice cuya x se acerque más a la actual.
    fn mover_linea(&mut self, d: isize, extender: bool) -> bool {
        let (y_cur, x_cur) = self.fila_del_cursor();
        let y_dest = y_cur + d as i32 * ALTO_LINEA;
        let mut destino: Option<usize> = None;
        self.por_linea_visible(self.disp, |a, b, _, y| {
            if destino.is_some() || y != y_dest {
                return;
            }
            // Escanear las posiciones a..=b: la de x más cercana gana.
            let mut x = 0i32;
            destino = Some(self.mas_cerca(a, b, &mut x, x_cur));
        });
        match destino {
            Some(i) => self.ir_a(i, extender),
            None => false,
        }
    }

    /// ¿El cursor de inserción se ve en este momento? Fase pura del tiempo:
    /// `momento / PARPADEO_NS % 2 == 0` (sin foco nunca hay cursor).
    pub const fn cursor_visible(&self, momento_ns: u64) -> bool {
        self.foco && momento_ns / PARPADEO_NS % 2 == 0
    }

    /// Dibuja el contenido multilínea: líneas envueltas, bloque de selección
    /// por línea, marcador y cursor parpadeante. `caja` es la caja interior
    /// (sin borde) y `sc` ya viene recortada a ella.
    fn dibujar_multi(&mut self, sc: &Surface, p: &Paleta, caja: Rect, momento_ns: u64, marcador: &str) {
        let x0 = caja.x + PAD;
        let y0 = caja.y + 6;
        let despv = self.despv;
        let disp = self.disp;
        let (s0, s1) = self.seleccion();
        let alto_bloque = (alto_texto() + 4) as u32;

        // Marcador (placeholder): caja vacía y sin foco, en la primera línea.
        if self.n == 0 && !self.foco && !marcador.is_empty() {
            dibujar_texto(sc, x0, y0 - despv, marcador, p.texto_tenue);
        }

        // Texto: una pasada por línea visible, en 3 partes
        // (antes/seleccionado/después) cuando hay selección.
        self.por_linea_visible(disp, |a, b, _, y| {
            let ly = y0 + y - despv;
            // Bloque de selección del trozo de línea seleccionado.
            if s0 < s1 {
                let xs = a.max(s0);
                let xe = b.min(s1);
                if xs < xe {
                    let fx = x0 + self.ancho_de(a, xs);
                    let fw = self.ancho_de(xs, xe).max(0);
                    sc.fill_rect(Rect::new(fx, ly - 2, fw as u32, alto_bloque), p.acento);
                }
            }
            let pre = if s0 < s1 { s0.min(b).max(a) } else { b };
            let sel = if s0 < s1 { s1.min(b).max(pre) } else { b };
            let xpre = x0 + self.ancho_de(a, pre);
            let xsel = xpre + self.ancho_de(pre, sel);
            if pre > a {
                dibujar_texto(sc, x0, ly, str_de(&self.b[a..pre]), p.texto);
            }
            if sel > pre && s0 < s1 {
                dibujar_texto(sc, xpre, ly, str_de(&self.b[pre..sel]), p.sobre_acento);
            }
            if b > sel {
                dibujar_texto(sc, xsel, ly, str_de(&self.b[sel..b]), p.texto);
            }
        });

        // Cursor de inserción: la primera línea visible que cumple
        // `a <= cur <= b`, solo con foco, sin selección y en la fase visible
        // del parpadeo.
        if self.cursor_visible(momento_ns) && s0 == s1 {
            let cur = self.cur;
            let mut hecho = false;
            self.por_linea_visible(disp, |a, b, _, y| {
                if !hecho && a <= cur && cur <= b {
                    let xc = x0 + self.ancho_de(a, cur);
                    sc.fill_rect(Rect::new(xc, y0 + y - despv - 2, ANCHO_CURSOR, alto_bloque), p.acento);
                    hecho = true;
                }
            });
        }
    }

    /// Dibuja la caja (glow de foco, borde, relleno) y el contenido: texto
    /// (o asteriscos en modo contraseña), selección y cursor. El cursor
    /// parpadea según `momento_ns` (ver [`PARPADEO_NS`]). Con la caja vacía
    /// y sin foco se dibuja `marcador` (placeholder) en color tenue; el
    /// anfitrión lo trae cada frame (en `ui` vive en `Nodo::texto`).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, r: Rect, momento_ns: u64, marcador: &str) {
        if r.is_empty() || r.w < 5 || r.h < 5 {
            return;
        }
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        // Ancho útil de texto (lo guardan ARRIBA/ABAJO e INICIO/FIN para envolver igual que la
        // última caja dibujada) y el texto corrido para que el cursor se vea.
        self.ajustar(r);

        // Colores: con foco el borde es acento (2 px), sin foco un borde fino.
        let (c_ext, c_int) = if self.foco { (p.acento, p.acento) } else { (p.borde(), p.vista) };

        // Pase 1: caja. Glow de foco fuera del marco (decae en 2 px),
        // anillo exterior, anillo interior y relleno, con SDF en 1/16 px.
        let glow = Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4);
        if let Some(z) = glow.intersect(&s.bounds()) {
            let r_in1 = Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2);
            for py in z.y as u32..z.y as u32 + z.h {
                for pxx in z.x as u32..z.x as u32 + z.w {
                    let s0 = sdf16_round_rect(pxx as i32, py as i32, r, RADIO as i32);
                    let a0 = cobertura16(s0);
                    if a0 == 0 {
                        let al = 55 - (s0.clamp(0, 64) as i32 * 55 / 64) as u32;
                        if al > 0 {
                            s.blend_pixel(pxx as i32, py as i32, p.acento, al as u8);
                        }
                        continue;
                    }
                    let a1 = cobertura16(sdf16_round_rect(pxx as i32, py as i32, r_in1, (RADIO - 1) as i32));
                    let a2 = cobertura16(sdf16_round_rect(pxx as i32, py as i32, caja, (RADIO - 2) as i32));
                    if a2 > 0 {
                        s.blend_pixel(pxx as i32, py as i32, p.vista, a2);
                    }
                    let ai = a1.saturating_sub(a2);
                    if ai > 0 {
                        s.blend_pixel(pxx as i32, py as i32, c_int, ai);
                    }
                    let ae = a0.saturating_sub(a1);
                    if ae > 0 {
                        s.blend_pixel(pxx as i32, py as i32, c_ext, ae);
                    }
                }
            }
        }

        // Pase 2: contenido, recortado a la caja interior.
        let sc = s.con_recorte(caja);
        if sc.bounds().is_empty() {
            return;
        }
        if self.multi {
            self.dibujar_multi(&sc, p, caja, momento_ns, marcador);
            return;
        }
        let paso = ancho_texto("*") as i32;
        let x0 = caja.x + PAD - self.desp;
        let yt = caja.y + (caja.h as i32 - alto_texto() as i32) / 2;
        let (s0, s1) = self.seleccion();
        let alto_sel = alto_texto() + 4;

        // Selección: rect del acento detrás del texto.
        if s0 < s1 {
            let (xs, xe) = if self.pass {
                (x0 + self.letras(0, s0) as i32 * paso, x0 + self.letras(0, s1) as i32 * paso)
            } else {
                (x0 + ancho_texto(str_de(&self.b[..s0])) as i32, x0 + ancho_texto(str_de(&self.b[..s1])) as i32)
            };
            sc.fill_rect(Rect::new(xs, yt - 2, (xe - xs).max(0) as u32, alto_sel as u32), p.acento);
        }

        // Texto (o asteriscos).
        if self.pass {
            // Un asterisco por letra (no por byte).
            let (mut i, mut k) = (0, 0i32);
            while i < self.n {
                let c = if i >= s0 && i < s1 { p.sobre_acento } else { p.texto };
                dibujar_texto(&sc, x0 + k * paso, yt, "*", c);
                i = self.siguiente(i);
                k += 1;
            }
        } else if s0 < s1 {
            let (a, m, d) = (
                from_utf8(&self.b[..s0]).unwrap_or(""),
                from_utf8(&self.b[s0..s1]).unwrap_or(""),
                from_utf8(&self.b[s1..self.n]).unwrap_or(""),
            );
            dibujar_texto(&sc, x0, yt, a, p.texto);
            let am = ancho_texto(a) as i32;
            dibujar_texto(&sc, x0 + am, yt, m, p.sobre_acento);
            dibujar_texto(&sc, x0 + am + ancho_texto(m) as i32, yt, d, p.texto);
        } else if self.n > 0 {
            dibujar_texto(&sc, x0, yt, self.texto(), p.texto);
        }

        // Marcador (placeholder): caja vacía y sin foco, en color tenue.
        if self.n == 0 && !self.foco && !marcador.is_empty() {
            dibujar_texto(&sc, x0, yt, marcador, p.texto_tenue);
        }

        // Cursor de inserción: solo con foco, sin selección y en la fase
        // visible del parpadeo.
        if self.cursor_visible(momento_ns) && s0 == s1 {
            let xc = if self.pass { x0 + self.letras(0, self.cur) as i32 * paso } else { x0 + ancho_texto(str_de(&self.b[..self.cur])) as i32 };
            sc.fill_rect(Rect::new(xc, yt - 2, ANCHO_CURSOR, alto_sel as u32), p.acento);
        }
    }
}

/// Tecla evdev → carácter ASCII (`None` = no es escribir: ENTER, ESC, TAB,
/// MAYÚS, CTRL...). `mayus` produce mayúsculas y los símbolos alternativos.
pub fn caracter_de(k: u32, mayus: bool) -> Option<u8> {
    const LETRAS_A: [u8; 10] = *b"qwertyuiop";
    const LETRAS_B: [u8; 9] = *b"asdfghjkl";
    const LETRAS_C: [u8; 7] = *b"zxcvbnm";
    const DIGITOS_ALT: [u8; 10] = *b"!@#$%^&*()";
    let m = mayus as u8;

    let fila = |i: usize, arr: &[u8]| -> Option<u8> {
        arr.get(i).map(|&c| c - (m << 5)) // 'q' → 'Q' (ASCII: −32)
    };

    match k {
        // Filas QWERTY de evdev: 16..25 arriba, 30..38 medio, 44..50 abajo.
        16..=25 => fila((k - 16) as usize, &LETRAS_A),
        30..=38 => fila((k - 30) as usize, &LETRAS_B),
        44..=50 => fila((k - 44) as usize, &LETRAS_C),
        // Dígitos: 2..11 → "1".."0"; con MAYÚS, su símbolo.
        2..=11 => {
            let i = (k - 2) as usize;
            Some(if mayus { DIGITOS_ALT[i] } else { b"1234567890"[i] })
        }
        12 => Some(if mayus { b'_' } else { b'-' }),
        13 => Some(if mayus { b'+' } else { b'=' }),
        26 => Some(if mayus { b'{' } else { b'[' }),
        27 => Some(if mayus { b'}' } else { b']' }),
        39 => Some(if mayus { b':' } else { b';' }),
        40 => Some(if mayus { b'"' } else { b'\'' }),
        41 => Some(if mayus { b'~' } else { b'`' }),
        43 => Some(if mayus { b'|' } else { b'\\' }),
        51 => Some(if mayus { b'<' } else { b',' }),
        52 => Some(if mayus { b'>' } else { b'.' }),
        53 => Some(if mayus { b'?' } else { b'/' }),
        tecla::ESPACIO => Some(b' '),
        _ => None,
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use rustgraph_render::Rgb;
    use std::vec;

    const FONDO: u32 = 0x0011AA22;

    fn campo(s: &str) -> Campo {
        let mut c = Campo::nuevo();
        c.con_texto(s).unwrap();
        c
    }

    /// Píxel (x, y) de una superficie con offsets 16/8/0.
    fn px(buf: &[u32], w: u32, x: i32, y: i32) -> u32 {
        buf[y as usize * w as usize + x as usize]
    }

    // ── Escritura y lectura ────────────────────────────────────────────────

    #[test]
    fn debug_tinta_por_columna() {
        extern crate std;
        use std::eprintln;
        let p = Paleta::oscura();
        let (buf, s) = lienzo(160, 48);
        let r = Rect::new(10, 8, 140, 32);
        let mut c = campo("hola");
        c.poner_foco(true);
        c.dibujar(&s, &p, r, 0, "");
        let objetivo = ((p.texto.r as u32) << 16) | ((p.texto.g as u32) << 8) | p.texto.b as u32;
        for x in 12..60 {
            let mut cnt = 0;
            for y in 0..48 {
                if px(&buf, 160, x, y) == objetivo {
                    cnt += 1;
                }
            }
            if cnt > 0 {
                eprintln!("col {x}: {cnt} píxeles texto exacto");
            }
        }
        eprintln!("ancho_texto(hola) = {}", ancho_texto("hola"));
        eprintln!("alto_texto() = {}", alto_texto());
    }

    #[test]
    fn escribir_y_leer() {
        let mut c = Campo::nuevo();
        for ch in b"hola" {
            assert!(c.caracter(*ch));
        }
        assert_eq!(c.texto(), "hola");
        assert_eq!(c.cur, 4);

        // con_texto dice lo que no entra y no cambia nada; lo que entra
        // vacía la selección y deja el cursor al final.
        let mut c = campo("abc");
        assert_eq!(c.con_texto("ab\tc"), Err(NoCabe::Caracter { posicion: 2 }), "una letra de control no va");
        assert_eq!(c.con_texto("a\nb"), Err(NoCabe::Caracter { posicion: 1 }), "el salto, solo en multilínea");
        assert_eq!(c.texto(), "abc");
        let largo = [b'x'; CAP_MAX + 1];
        let largo = core::str::from_utf8(&largo).unwrap();
        assert_eq!(c.con_texto(largo), Err(NoCabe::Largo { tiene: CAP_MAX + 1 }));
        assert_eq!(c.texto(), "abc");
        assert_eq!(c.con_texto("espaa"), Ok(true));
        assert_eq!(c.texto(), "espaa");
        assert!(!c.hay_seleccion());
        assert!(c.ir_a(0, false));
        assert!(c.caracter(b'x'));
        assert_eq!(c.texto(), "xespaa", "el carácter se inserta en el cursor");
    }

    #[test]
    fn utf8_de_a_letras_enteras() {
        use rustgraph_teclado::{Distribucion, Teclado};
        let mut c = campo("piñón");
        assert_eq!(c.texto().len(), 7, "la ñ y la ó ocupan dos bytes");
        // Retroceso borra la «n»; otro, la «ó» entera.
        assert!(c.retroceso() && c.retroceso());
        assert_eq!(c.texto(), "piñ");
        // A la izquierda salta la «ñ» entera; Supr la borra entera.
        assert!(c.mover(-1, false));
        assert_eq!(c.cur, 2);
        assert!(c.suprimir());
        assert_eq!(c.texto(), "pi");
        // Una letra cualquiera entra; una de control, no.
        assert!(c.letra('ç') && c.letra('€') && !c.letra('\u{7}'));
        assert_eq!(c.texto(), "piç€");
        // Con Mayús se elige de a letras.
        c.ir_a(0, false);
        assert!(c.mover(3, true));
        assert_eq!(c.seleccion(), (0, 4));
        // ir_a a mitad de una letra va a su comienzo.
        c.ir_a(5, false);
        assert_eq!(c.cur, 4);
        // Con el teclado latinoamericano: tecla muerta + vocal; la muerta sola hace algo.
        let t = Teclado::nuevo(Distribucion::Latinoamerica);
        let mut c = Campo::nuevo();
        assert!(c.procesar_tecla_con(26, &t), "la muerta espera: hizo algo");
        assert_eq!(c.texto(), "");
        assert!(c.procesar_tecla_con(18, &t));
        assert!(c.procesar_tecla_con(39, &t), "la ñ tiene su tecla");
        assert_eq!(c.texto(), "éñ");
        assert!(c.procesar_tecla_con(tecla::RETROCESO, &t));
        assert_eq!(c.texto(), "é");
        // La muerta viaja en las partes.
        assert!(c.procesar_tecla_con(26, &t));
        let d = Campo::de_partes(&c.partes()).unwrap();
        assert_eq!(d.partes(), c.partes());
        // Partes con el cursor a mitad de una letra, o que no son UTF-8, no son de un campo.
        let mut p = campo("ñ").partes();
        p.cursor = 1;
        assert!(Campo::de_partes(&p).is_none());
        let mut p = campo("ab").partes();
        p.texto[0] = 0xFF;
        assert!(Campo::de_partes(&p).is_none());
        // La clave: un asterisco por letra.
        let mut k = campo("ñu");
        k.poner_contrasena(true);
        k.poner_foco(true);
        let (b1, s) = lienzo(200, 40);
        k.dibujar(&s, &Paleta::oscura(), Rect::new(0, 0, 200, 40), 0, "");
        let (b2, s2) = lienzo(200, 40);
        let mut k2 = campo("nu");
        k2.poner_contrasena(true);
        k2.poner_foco(true);
        k2.dibujar(&s2, &Paleta::oscura(), Rect::new(0, 0, 200, 40), 0, "");
        assert_eq!(b1, b2, "«ñu» y «nu» se ven igual: dos asteriscos y el cursor después");
    }

    #[test]
    fn solo_ascii_imprimible() {
        let mut c = Campo::nuevo();
        assert!(!c.caracter(b'\n'), "el salto no es imprimible");
        assert!(!c.caracter(b'\t'));
        assert!(!c.caracter(0));
        assert!(!c.caracter(127), "DEL no es imprimible");
        assert!(c.caracter(b'~') && c.caracter(b' '), "32 y 126 son imprimibles");
        assert_eq!(c.texto(), "~ ");
    }

    #[test]
    fn limite_fijo_sin_perder_datos() {
        let mut c = Campo::nuevo();
        // Llenar exactamente: 64 escrituras ok, la 65.ª no cabe y no rompe.
        for i in 0..(CAP_MAX + 8) {
            let c8 = b'0' + (i % 10) as u8;
            assert_eq!(c.caracter(c8), i < CAP_MAX, "i={i}");
        }
        assert_eq!(c.n, CAP_MAX);
        assert_eq!(c.texto().len(), CAP_MAX);
        // El contenido quedó bien: el último byte es el de la escritura 63.
        assert_eq!(c.texto().as_bytes()[CAP_MAX - 1], b'0' + ((CAP_MAX - 1) % 10) as u8);
        // Después del límite, borrar abre lugar de nuevo.
        assert!(c.retroceso());
        assert!(c.caracter(b'x'));
        assert_eq!(c.texto().as_bytes()[CAP_MAX - 1], b'x');
    }

    // ── Borrado ────────────────────────────────────────────────────────────

    #[test]
    fn retroceso_y_suprimir_en_los_bordes() {
        let mut c = campo("abcd");
        // `con_texto` deja el cursor al final: retroceder borra desde ahí.
        assert!(!c.hay_seleccion());
        assert!(c.retroceso() && c.retroceso());
        assert_eq!(c.texto(), "ab");
        assert!(!c.suprimir(), "SUPR al final no hace nada");
        assert!(c.ir_a(0, false)); // INICIO
        assert!(!c.retroceso(), "retroceso al inicio no hace nada");
        assert!(c.suprimir());
        assert_eq!(c.texto(), "b");
        assert_eq!(c.cur, 0, "el cursor queda donde estaba");
    }

    #[test]
    fn seleccion_se_borra_con_retroceso_o_supr() {
        let mut c = campo("abcdef");
        c.seleccionar_todo();
        assert!(c.retroceso());
        assert_eq!(c.texto(), "");
        c.con_texto("abcdef").unwrap();
        c.ir_a(1, false);
        c.mover(2, true); // selecciona "bc"
        assert!(c.suprimir());
        assert_eq!(c.texto(), "adef");
        assert_eq!(c.cur, 1, "el cursor colapsa al inicio de la selección");
    }

    // ── Navegación ──────────────────────────────────────────────────────────

    #[test]
    fn flechas_inicio_y_fin() {
        let mut c = campo("abc");
        // El cursor viene al final (invariante de `con_texto`).
        assert!(!c.hay_seleccion());
        assert!(c.ir_a(0, false), "INICIO con el cursor al final cambia algo");
        assert_eq!(c.cur, 0);
        assert!(c.mover(1, false) && c.mover(1, false) && c.mover(1, false));
        assert_eq!(c.cur, 3);
        assert!(!c.mover(1, false), "DERECHA al final no cambia nada");
        assert!(c.mover(-1, false));
        assert_eq!(c.cur, 2);
        assert!(c.ir_a(c.n, false));
        assert_eq!(c.cur, 3);
    }

    #[test]
    fn seleccion_con_mayus() {
        let mut c = campo("abcdef");
        c.ir_a(3, false);
        assert!(!c.hay_seleccion());
        c.mover(-1, true); // MAYÚS + izquierda: selecciona "c"
        assert_eq!(c.seleccion(), (2, 3));
        c.mover(-1, true);
        assert_eq!(c.seleccion(), (1, 3), "la selección crece desde el anclaje");
        c.mover(1, true); // aún no cruza el anclaje (cur=2 < anc=3)
        assert_eq!(c.seleccion(), (2, 3));
        c.mover(1, true); // cur=3 == anc: colapsa
        assert!(!c.hay_seleccion());
        c.mover(1, true); // cur=4 > anc=3: cruzó el anclaje, selecciona "d"
        assert_eq!(c.seleccion(), (3, 4));
        // SIN extender colapsa la selección donde queda el cursor.
        c.mover(1, false);
        assert!(!c.hay_seleccion());
        assert_eq!(c.cur, 5);
    }

    #[test]
    fn escribir_reemplaza_la_seleccion() {
        let mut c = campo("hola mundo");
        c.seleccionar_todo();
        assert!(c.caracter(b'x'));
        assert_eq!(c.texto(), "x");
        assert!(!c.hay_seleccion());
        c.con_texto("pepe").unwrap();
        c.ir_a(0, false);
        c.mover(2, true); // "pe"
        assert!(c.caracter(b'P'));
        assert_eq!(c.texto(), "Ppe");
    }

    #[test]
    fn perder_el_foco_suelta_la_seleccion() {
        let mut c = campo("abc");
        c.poner_foco(true);
        c.seleccionar_todo();
        assert!(c.hay_seleccion());
        c.poner_foco(false);
        assert!(!c.hay_seleccion());
        assert!(!c.tiene_foco());
    }

    // ── Teclado evdev ───────────────────────────────────────────────────────

    #[test]
    fn caracter_de_mapa_qwerty() {
        assert_eq!(caracter_de(16, false), Some(b'q'));
        assert_eq!(caracter_de(16, true), Some(b'Q'));
        assert_eq!(caracter_de(20, false), Some(b't'));
        assert_eq!(caracter_de(30, false), Some(b'a'));
        assert_eq!(caracter_de(30, true), Some(b'A'));
        assert_eq!(caracter_de(38, false), Some(b'l'));
        assert_eq!(caracter_de(44, false), Some(b'z'));
        assert_eq!(caracter_de(50, false), Some(b'm'));
        assert_eq!(caracter_de(2, false), Some(b'1'));
        assert_eq!(caracter_de(11, false), Some(b'0'));
        assert_eq!(caracter_de(2, true), Some(b'!'));
        assert_eq!(caracter_de(11, true), Some(b')'));
        assert_eq!(caracter_de(tecla::ESPACIO, false), Some(b' '));
        assert_eq!(caracter_de(12, false), Some(b'-'));
        assert_eq!(caracter_de(12, true), Some(b'_'));
        assert_eq!(caracter_de(53, true), Some(b'?'));
        // Teclas que no escriben: ENTER, ESC, TAB, MAYÚS.
        assert_eq!(caracter_de(28, false), None);
        assert_eq!(caracter_de(1, false), None);
        assert_eq!(caracter_de(15, false), None);
        assert_eq!(caracter_de(42, false), None);
        assert_eq!(caracter_de(200, false), None);
    }

    #[test]
    fn procesar_tecla_edita() {
        let mut c = Campo::nuevo();
        assert!(c.procesar_tecla(30, false)); // 'a'
        assert!(c.procesar_tecla(tecla::ESPACIO, false));
        assert!(c.procesar_tecla(17, false)); // 'w'
        assert_eq!(c.texto(), "a w");
        assert!(!c.procesar_tecla(28, false), "ENTER no es del campo");
        assert!(c.procesar_tecla(tecla::IZQUIERDA, false));
        assert_eq!(c.cur, 2);
        assert!(c.procesar_tecla(tecla::INICIO, false));
        assert_eq!(c.cur, 0);
        assert!(c.procesar_tecla(tecla::FIN, false));
        assert_eq!(c.cur, 3);
        assert!(c.procesar_tecla(tecla::RETROCESO, false));
        assert_eq!(c.texto(), "a ");
        // SUPR al final no hace nada; en medio sí (entre 'a' y ' ').
        assert!(!c.procesar_tecla(tecla::SUPRIMIR, false));
        assert!(c.procesar_tecla(tecla::IZQUIERDA, false));
        assert!(c.procesar_tecla(tecla::SUPRIMIR, false));
        assert_eq!(c.texto(), "a");
        // MAYÚS mantiene el anclaje y escribe mayúscula.
        c.procesar_tecla(44, true); // 'Z'
        assert_eq!(c.texto(), "aZ");
        c.procesar_tecla(tecla::IZQUIERDA, true);
        assert_eq!(c.seleccion(), (1, 2), "MAYÚS+izquierda selecciona la 'Z'");
    }

    // ── Dibujo ──────────────────────────────────────────────────────────────

    /// Superficie de prueba con fondo exclusivo.
    fn lienzo(w: u32, h: u32) -> (std::vec::Vec<u32>, Surface) {
        let mut buf = vec![FONDO; (w * h) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) };
        (buf, s)
    }

    /// Fila superior del texto dentro de la caja `r` (centrado vertical).
    fn y_texto(r: Rect) -> i32 {
        r.y + 2 + (r.h as i32 - 4 - alto_texto() as i32) / 2
    }

    /// Píxel de un color como u32 (formato 16/8/0).
    fn rgb32(c: Rgb) -> u32 {
        (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
    }

    /// Tinta: píxel del interior que ya no es relleno puro (mezcla del texto,
    /// incluidos los píxeles casi transparentes). Umbral manhattan 24.
    fn es_tinta(v: u32, p: Paleta) -> bool {
        let (r, g, b) = ((v >> 16) as i32, ((v >> 8) & 0xFF) as i32, (v & 0xFF) as i32);
        let (vr, vg, vb) = (p.vista.r as i32, p.vista.g as i32, p.vista.b as i32);
        (r - vr).abs() + (g - vg).abs() + (b - vb).abs() > 24
    }

    /// Extensión horizontal (min, max de columnas) con `f(v) == true` en la
    /// franja de columnas [x0c, x1c) y filas [y0, y1). `None` si no hay nada.
    fn extension_en(
        buf: &[u32], w: u32, f: impl Fn(u32) -> bool, x0c: i32, x1c: i32, y0: i32, y1: i32,
    ) -> Option<(i32, i32)> {
        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for y in y0..y1 {
            for x in x0c..x1c {
                if f(px(buf, w, x, y)) {
                    min = min.min(x);
                    max = max.max(x);
                }
            }
        }
        (min <= max).then_some((min, max))
    }

    /// Racha más larga de píxeles contiguos con `f(v)` en la fila y.
    fn racha_en_fila(buf: &[u32], w: u32, f: impl Fn(u32) -> bool, y: i32) -> u32 {
        let mut mejor = 0;
        let mut racha = 0;
        for x in 0..w as i32 {
            if f(px(buf, w, x, y)) {
                racha += 1;
                mejor = mejor.max(racha);
            } else {
                racha = 0;
            }
        }
        mejor
    }

    /// Interior de la caja sin el anillo de borde (2 px).
    fn interior(r: Rect) -> Rect {
        Rect::new(r.x + 4, r.y + 4, r.w - 8, r.h - 8)
    }

    #[test]
    fn dibuja_caja_texto_y_cursor_con_foco() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(160, 48);
        let r = Rect::new(10, 8, 140, 32);
        let mut c = campo("hola");
        c.poner_foco(true);
        c.dibujar(&s, &p, r, 0, "");
        // El borde de foco (2 px) y el cursor son acento EXACTO: los bordes
        // del marco son rachas sólidas de su color.
        let acento = rgb32(p.acento);
        let acentos = buf.iter().filter(|&&v| v == acento).count();
        assert!(acentos > 300, "borde de foco (perímetro 2×~320 px): {acentos}");
        // El texto está: tinta dentro del interior, y su extensión no pasa
        // del ancho del texto dibujado en x0 = caja.x + PAD.
        let ca = interior(r);
        let yt = y_texto(r);
        let (xmin, xmax) = extension_en(&buf, 160, |v| es_tinta(v, p), ca.x, ca.x + ca.w as i32, yt, yt + alto_texto() as i32)
            .expect("el texto está pintado");
        let x0 = ca.x + PAD;
        let ancho_t = ancho_texto("hola") as i32;
        assert!(
            xmin >= x0 - 2 && xmax <= x0 + ancho_t + 2 && xmin < xmax,
            "tinta {xmin}..{xmax} vs texto en {x0}+{ancho_t}",
        );
        // El cursor con foco: el píxel central del interior en xc es acento.
        // x0 del dibujo = caja.x + PAD (caja = r inset 2), desp = 0 aquí.
        let xc = r.x + 2 + PAD + ancho_t;
        assert_eq!(px(&buf, 160, xc, yt + alto_texto() as i32 / 2), acento, "cursor en {xc}");
    }

    /// El cursor solo se ve en la fase par del parpadeo y solo con foco.
    #[test]
    fn el_cursor_parpadea_con_el_momento() {
        let p = Paleta::oscura();
        let r = Rect::new(10, 8, 140, 32);
        let xc = r.x + 2 + PAD + ancho_texto("hola") as i32;
        let yc = y_texto(r) + alto_texto() as i32 / 2;

        let dibuja = |momento: u64| -> std::vec::Vec<u32> {
            let (buf, s) = lienzo(160, 48);
            let mut c = campo("hola");
            c.poner_foco(true);
            c.dibujar(&s, &p, r, momento, "");
            buf
        };

        // Fase par (momento 0): cursor visible.
        assert_eq!(px(&dibuja(0), 160, xc, yc), rgb32(p.acento));
        // Fase impar: invisible (queda el relleno puro).
        assert_eq!(px(&dibuja(PARPADEO_NS), 160, xc, yc), rgb32(p.vista));
        // Vuelve a la fase par.
        assert_eq!(px(&dibuja(2 * PARPADEO_NS), 160, xc, yc), rgb32(p.acento));

        // Sin foco no hay cursor aunque toque la fase visible.
        let (buf, s) = lienzo(160, 48);
        let mut c = campo("hola");
        c.dibujar(&s, &p, r, 0, "");
        assert!(!c.cursor_visible(0));
        assert_eq!(px(&buf, 160, xc, yc), rgb32(p.vista));
    }

    /// El marcador (placeholder) solo se dibuja con la caja vacía y sin
    /// foco; con texto o con foco desaparece.
    #[test]
    fn el_marcador_aparece_solo_vacio_y_sin_foco() {
        let p = Paleta::oscura();
        let r = Rect::new(10, 8, 140, 32);
        let marcador = "Escribe aquí…";
        let x0 = r.x + 2 + PAD;

        // Tinta que no es ni relleno ni cursor de acento.
        let tinta_real = |v: u32| -> bool {
            let (pr, pg, pb) = ((v >> 16) as i32, ((v >> 8) & 0xFF) as i32, (v & 0xFF) as i32);
            let d = |c: Rgb| (pr - c.r as i32).abs() + (pg - c.g as i32).abs() + (pb - c.b as i32).abs();
            d(p.vista) > 24 && d(p.acento) > 24
        };

        // Vacío y sin foco: hay tinta del marcador, empezando en x0.
        let (buf, s) = lienzo(160, 48);
        let mut c = Campo::nuevo();
        c.dibujar(&s, &p, r, 0, marcador);
        let ca = interior(r);
        let yt = y_texto(r);
        let (xmin, xmax) = extension_en(&buf, 160, tinta_real, ca.x, ca.right() as i32, yt, yt + alto_texto() as i32)
            .expect("el marcador está pintado");
        assert_eq!(xmin, x0);
        assert!(xmax > xmin, "el marcador ocupa más de una columna");

        // Vacío y sin foco, sin marcador: no hay nada.
        let (buf, s) = lienzo(160, 48);
        let mut c = Campo::nuevo();
        c.dibujar(&s, &p, r, 0, "");
        assert!(extension_en(&buf, 160, tinta_real, ca.x, ca.right() as i32, yt, yt + alto_texto() as i32).is_none());

        // Con foco (caja vacía): solo el cursor, sin marcador.
        let (buf, s) = lienzo(160, 48);
        let mut c = Campo::nuevo();
        c.poner_foco(true);
        c.dibujar(&s, &p, r, PARPADEO_NS, marcador); // fase impar: ni cursor
        assert!(extension_en(&buf, 160, tinta_real, ca.x, ca.right() as i32, yt, yt + alto_texto() as i32).is_none());

        // Con texto: solo el texto (que empieza en x0 y no es tenue).
        let (buf, s) = lienzo(160, 48);
        let mut c = campo("hola");
        c.dibujar(&s, &p, r, 0, marcador);
        let hay_texto = extension_en(&buf, 160, tinta_real, ca.x, ca.right() as i32, yt, yt + alto_texto() as i32);
        assert!(hay_texto.is_some());
        let _ = c;
    }

    #[test]
    fn sin_foco_no_pinta_acento() {        let p = Paleta::oscura();
        let (buf, s) = lienzo(160, 48);
        let mut c = campo("hola");
        c.dibujar(&s, &p, Rect::new(10, 8, 140, 32), 0, "");
        assert_eq!(
            buf.iter().filter(|&&v| v == rgb32(p.acento)).count(),
            0,
            "sin foco: ni glow ni cursor acento",
        );
        // Y el texto sí está.
        let yt = y_texto(Rect::new(10, 8, 140, 32));
        let (xmin, _) = extension_en(&buf, 160, |v| es_tinta(v, p), 12, 152, yt, yt + alto_texto() as i32)
            .expect("el texto está");
        assert!(xmin >= 12 + PAD - 2);
    }

    #[test]
    fn seleccion_pinta_bloque_acento() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(220, 48);
        let r = Rect::new(10, 8, 200, 32);
        let mut c = campo("hola mundo");
        c.poner_foco(true);
        c.ir_a(0, false);
        c.mover(4, true); // "hola" seleccionado
        c.dibujar(&s, &p, r, 0, "");
        // El bloque de selección es la racha de acento MÁS LARGA de la fila
        // justo encima del texto (el texto del glifo pinta encima del bloque
        // y rompería la racha en su fila).
        let ancho_sel = ancho_texto("hola") as i32;
        let yt = y_texto(r);
        let racha = racha_en_fila(&buf, 220, |v| v == rgb32(p.acento), yt - 1) as i32;
        assert!(
            racha >= ancho_sel - 6 && racha <= ancho_sel + 8,
            "racha de acento {racha} vs ancho de 'hola' {ancho_sel}",
        );
        // El texto seleccionado se dibuja en sobre_acento (blanco): su glifo
        // sólido del medio deja píxeles exactos.
        let yt = y_texto(r);
        let hay_sobre = extension_en(&buf, 220, |v| v == rgb32(p.sobre_acento), 12, 208, yt, yt + alto_texto() as i32)
            .is_some();
        assert!(hay_sobre, "el texto sobre el bloque es sobre_acento");
    }

    #[test]
    fn contrasena_dibuja_asteriscos() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(320, 48);
        let r = Rect::new(10, 8, 300, 32);
        let mut c = campo("secreto");
        assert!(c.poner_contrasena(true));
        assert!(c.es_contrasena());
        assert_eq!(c.texto(), "secreto", "el texto real se conserva");
        c.poner_foco(true);
        c.dibujar(&s, &p, r, 0, "");
        let yt = y_texto(r);
        let paso = ancho_texto("*") as i32;
        let n = 7;
        let x0 = r.x + 4 + PAD;
        // 7 asteriscos con paso fijo: la tinta empieza dentro del primero y
        // termina dentro del último.
        let (xmin, xmax) = extension_en(&buf, 320, |v| es_tinta(v, p), r.x + 4, r.x + r.w as i32 - 4, yt, yt + alto_texto() as i32)
            .expect("asteriscos pintados");
        assert!(
            xmin >= x0 - 2 && xmax <= x0 + n * paso + 2 && xmax - xmin >= (n - 1) * paso,
            "tinta {xmin}..{xmax} vs asteriscos en {x0}+{n}·{paso}",
        );
        // El cursor con foco está después del último asterisco, no al final
        // del ancho del texto real ("secreto" es más ancho que 7 asteriscos).
        // x0 del dibujo = caja.x + PAD (caja = r inset 2), desp = 0 aquí.
        let xc = r.x + 2 + PAD + n * paso;
        assert_eq!(px(&buf, 320, xc, yt + alto_texto() as i32 / 2), rgb32(p.acento), "cursor en {xc}");
    }

    #[test]
    fn scroll_mantiene_el_cursor_visible() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(120, 48);
        let r = Rect::new(0, 0, 80, 40); // interior 76 − 2·10 = 56 px visibles
        let mut c = campo("012345678901234567890123456789"); // 30 dígitos
        assert!(ancho_texto(c.texto()) as i32 > 56, "el texto desborda");

        // Cursor al final: hay que desplazar para verlo.
        c.dibujar(&s, &p, r, 0, "");
        let desp_fin = c.desp_px();
        let disp = 56;
        assert!(desp_fin > 0, "con el cursor al FIN el texto debe desplazarse");
        assert!(desp_fin <= ancho_texto(c.texto()) as i32 - disp);
        // El primer carácter ya no se ve: la tinta toca el borde izquierdo
        // del interior (el recorte corta el glifo a mitad).
        let yt = y_texto(r);
        let (xmin, _) = extension_en(&buf, 120, |v| es_tinta(v, p), r.x + 4, r.x + r.w as i32 - 4, yt, yt + alto_texto() as i32)
            .expect("hay texto visible");
        assert!(xmin < r.x + 2 + PAD, "el texto llegó al borde ({xmin}): está recortado");

        // INICIO: sin desplazamiento y el principio a la vista.
        assert!(c.procesar_tecla(tecla::INICIO, false));
        c.dibujar(&s, &p, r, 0, "");
        assert_eq!(c.desp_px(), 0);
        let (xmin, _) = extension_en(&buf, 120, |v| es_tinta(v, p), r.x + 4, r.x + r.w as i32 - 4, yt, yt + alto_texto() as i32)
            .expect("hay texto visible");
        assert!(xmin <= r.x + 4 + PAD, "el primer carácter se ve al inicio ({xmin})");
    }

    #[test]
    fn nada_se_pinta_fuera_de_la_caja() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(200, 200);
        let r = Rect::new(50, 50, 60, 20);
        let mut c = campo("texto demasiado largo para la caja");
        c.seleccionar_todo();
        c.poner_foco(true);
        c.dibujar(&s, &p, r, 0, "");
        // Todo lo pintado (caja + glow de 2 px) cabe en r expandido 2 px.
        let fuera = buf.iter().enumerate().filter(|(i, &v)| {
            if v == FONDO {
                return false;
            }
            let (x, y) = (*i as u32 % 200, *i as u32 / 200);
            let (lx, rx, ty, by) = (
                (r.x - 2) as u32, (r.x + r.w as i32) as u32 + 2, (r.y - 2) as u32, (r.y + r.h as i32) as u32 + 2,
            );
            x < lx || x >= rx || y < ty || y >= by
        }).count();
        assert_eq!(fuera, 0, "{fuera} píxeles fuera de la caja+glow");
    }

    #[test]
    fn caja_chica_no_panica() {
        let p = Paleta::oscura();
        let (buf, s) = lienzo(64, 64);
        let mut c = campo("abc");
        c.poner_foco(true);
        c.seleccionar_todo();
        // Cajas al límite del tamaño y del recorte: solo debe no fallar.
        for r in [
            Rect::new(0, 0, 5, 5),
            Rect::new(0, 0, 6, 9),
            Rect::new(60, 60, 10, 10),
            Rect::new(-4, -4, 10, 10),
            Rect::new(0, 0, 4, 40),
        ] {
            c.dibujar(&s, &p, r, 0, "");
        }
        let _ = px(&buf, 64, 0, 0);
    }

    // ── Modo multilínea ───────────────────────────────────────────────────

    /// Rangos de bytes de las líneas visibles a un ancho `disp`.
    fn rangos(c: &Campo, disp: i32) -> std::vec::Vec<(usize, usize)> {
        let mut v = std::vec::Vec::new();
        c.por_linea_visible(disp, |a, b, _, _| v.push((a, b)));
        v
    }

    fn multilinea(s: &str) -> Campo {
        let mut c = Campo::nuevo();
        c.poner_multilinea(true);
        c.con_texto(s).unwrap();
        c
    }

    #[test]
    fn los_saltos_solo_entran_en_multilinea() {
        // Sin multi: un salto no entra y lo dice.
        let mut c = Campo::nuevo();
        assert_eq!(c.con_texto("a\nb"), Err(NoCabe::Caracter { posicion: 1 }));
        assert_eq!(c.texto(), "");
        // Con multi: se guardan.
        let mut m = Campo::nuevo();
        m.poner_multilinea(true);
        assert_eq!(m.con_texto("a\nb"), Ok(true));
        assert_eq!(m.texto(), "a\nb");
        // Al salir del modo multi se compactan.
        assert!(m.poner_multilinea(false));
        assert_eq!(m.texto(), "ab");
        // El exclusor con contraseña: al activarla se caen los saltos.
        let mut p = multilinea("x\ny");
        p.poner_contrasena(true);
        assert!(p.es_contrasena() && !p.es_multilinea());
        assert_eq!(p.texto(), "xy");
        p.poner_contrasena(false);
        p.poner_multilinea(true);
        assert!(p.es_multilinea() && !p.es_contrasena());
    }

    #[test]
    fn clic_deja_el_cursor_en_la_posicion() {
        let p = Paleta::oscura();
        let r = Rect::new(10, 8, 160, 32);
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        let x0 = caja.x + PAD;
        let yc = caja.y + caja.h as i32 / 2;

        // Una línea: dibujar primero (fija disp y desp), luego clic.
        let mut c = campo("hola mundo");
        c.dibujar(&lienzo(200, 48).1, &p, r, 0, "");
        c.clic(Point2D::new(x0 + ancho_texto("ho") as i32, yc), r);
        assert_eq!(c.seleccion(), (2, 2), "clic tras 'ho'");
        // Clic más allá del final: al final del texto.
        c.clic(Point2D::new(x0 + ancho_texto("hola mundo") as i32 + 30, yc), r);
        assert_eq!(c.seleccion(), (10, 10));
        // Clic antes del texto: al inicio.
        c.clic(Point2D::new(x0 - 5, yc), r);
        assert_eq!(c.seleccion(), (0, 0));

        // Multilínea: la fila decide la línea, la x la columna. Caja alta
        // (el scroll vertical de una caja corta desplazaría las filas).
        let r2 = Rect::new(10, 8, 160, 100);
        let mut m = multilinea("hola\nmundo");
        m.dibujar(&lienzo(200, 110).1, &p, r2, 0, "");
        let y0 = caja.y + 6;
        assert_eq!(m.despv, 0);
        m.clic(Point2D::new(x0, y0 + ALTO_LINEA + alto_texto() as i32 / 2), r2);
        assert_eq!(m.seleccion(), (5, 5), "clic al borde izquierdo de la línea 2");
        // Clic por debajo de la última línea: al final del texto.
        m.clic(Point2D::new(x0, y0 + 6 * ALTO_LINEA), r2);
        assert_eq!(m.seleccion(), (10, 10));
        // Clic por encima de la primera: al inicio (x en el borde).
        m.clic(Point2D::new(x0, y0 - 10), r2);
        assert_eq!(m.seleccion(), (0, 0));
    }

    #[test]
    fn arrastrar_extiende_la_seleccion_desde_el_ancla() {
        let p = Paleta::oscura();
        let r = Rect::new(10, 8, 160, 32);
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        let x0 = caja.x + PAD;
        let yc = caja.y + caja.h as i32 / 2;

        let mut c = campo("hola mundo");
        c.dibujar(&lienzo(200, 48).1, &p, r, 0, "");
        c.clic(Point2D::new(x0 + ancho_texto("hola") as i32, yc), r);
        assert_eq!(c.seleccion(), (4, 4));
        // Arrastre al final del texto: [ancla, cursor).
        c.arrastrar_a(Point2D::new(x0 + ancho_texto("hola mundo") as i32 + 30, yc), r);
        assert_eq!(c.seleccion(), (4, 10));
        // Arrastre a la izquierda del ancla: el rango queda normalizado.
        c.arrastrar_a(Point2D::new(x0 + ancho_texto("ho") as i32, yc), r);
        assert_eq!(c.seleccion(), (2, 4));
        // El ancla no se movió: al escribir se reemplaza la selección.
        assert!(c.caracter(b'x'));
        assert_eq!(c.texto(), "hox mundo");

        // Multilínea: arrastre cruzando el salto selecciona ambas líneas.
        let r2 = Rect::new(10, 8, 160, 100);
        let mut m = multilinea("hola\nmundo");
        m.dibujar(&lienzo(200, 110).1, &p, r2, 0, "");
        let y0 = caja.y + 6;
        m.clic(Point2D::new(x0, y0 + alto_texto() as i32 / 2), r2);
        m.arrastrar_a(
            Point2D::new(x0 + ancho_texto("mundo") as i32, y0 + ALTO_LINEA + alto_texto() as i32 / 2),
            r2,
        );
        assert_eq!(m.seleccion(), (0, 10), "de la línea 1 al final de la línea 2");
    }

    #[test]
    fn enter_inserta_salto_solo_en_multilinea() {
        let mut c = campo("ab");
        assert!(!c.procesar_tecla(tecla::ENTER, false), "una línea: ENTER no cambia nada");
        assert_eq!(c.texto(), "ab");

        let mut m = multilinea("ab");
        assert!(m.procesar_tecla(tecla::ENTER, false));
        assert_eq!(m.texto(), "ab\n");
        assert_eq!(m.cur, 3);
        m.procesar_tecla(24, false); // 'o'
        m.procesar_tecla(tecla::ESPACIO, false);
        assert_eq!(m.texto(), "ab\no ");
        assert_eq!(rangos(&m, 0), std::vec![(0, 2), (3, 5)]);
    }

    #[test]
    fn envuelve_por_palabras() {
        let m = multilinea("hola mundo que tal");
        // disp = ancho de "hola mundo": "hola mundo" cabe, "que" no.
        let disp = ancho_texto("hola mundo") as i32;
        assert!(disp > 0);
        assert_eq!(rangos(&m, disp), std::vec![(0, 11), (11, 18)]);
        // Alto total: 2 líneas de ALTO_LINEA.
        let mut alto = 0;
        m.por_linea_visible(disp, |_, _, _, y| alto = y + ALTO_LINEA);
        assert_eq!(alto, 2 * ALTO_LINEA);
        // Con disp <= 0 no se envuelve: líneas lógicas.
        assert_eq!(rangos(&m, 0), std::vec![(0, 18)]);
    }

    #[test]
    fn palabra_mas_ancha_que_disp_se_corta_por_caracteres() {
        let m = multilinea("abcdefgh");
        let disp = ancho_texto("abc") as i32;
        assert!(disp > 0);
        let rs = rangos(&m, disp);
        // La palabra sola no cabe: se parte en varias líneas visibles
        // contiguas (corte por caracteres, sin espacios que la separen).
        assert!(rs.len() >= 3, "rs = {rs:?}");
        assert_eq!(rs.first().map(|r| r.0), Some(0));
        assert_eq!(rs.last().map(|r| r.1), Some(8));
        for w in rs.windows(2) {
            assert_eq!(w[0].1, w[1].0, "líneas visibles contiguas");
        }
        // Con espacios la palabra no se rompe al final: la línea vacía final
        // tras el salto también existe.
        let m2 = multilinea("ab\n");
        assert_eq!(rangos(&m2, 100), std::vec![(0, 2), (3, 3)]);
        let m3 = multilinea("a\n\nb");
        assert_eq!(rangos(&m3, 100), std::vec![(0, 1), (2, 2), (3, 4)]);
        // Vacío: una única línea visible donde van cursor y marcador.
        assert_eq!(rangos(&Campo::nuevo(), 100), std::vec![(0, 0)]);
    }

    #[test]
    fn retroceso_y_suprimir_unen_lineas() {
        // RETROCESO con el cursor tras el salto: une las líneas.
        let mut m = multilinea("ab\ncd");
        assert!(m.ir_a(3, false));
        assert!(m.procesar_tecla(tecla::RETROCESO, false));
        assert_eq!(m.texto(), "abcd");
        assert_eq!(m.cur, 2);
        // SUPRIMIR con el cursor antes del salto: idem.
        let mut m2 = multilinea("ab\ncd");
        assert!(m2.ir_a(2, false));
        assert!(m2.procesar_tecla(tecla::SUPRIMIR, false));
        assert_eq!(m2.texto(), "abcd");
        assert_eq!(m2.cur, 2);
        // La selección multi-línea se reemplaza entera.
        let mut m3 = multilinea("uno\ndos\ntres");
        m3.seleccionar_todo();
        assert!(m3.procesar_tecla(57, false)); // ESPACIO
        assert_eq!(m3.texto(), " ");
        assert_eq!(m3.cur, 1);
    }

    #[test]
    fn arriba_y_abajo_conservan_columna() {
        let mut m = multilinea("abc\nabcdef");
        // Sin dibujar: disp = 0 → líneas lógicas [0,3) y [4,10).
        m.ir_a(1, false); // x = ancho("a")
        assert!(m.procesar_tecla(tecla::ABAJO, false));
        assert_eq!(m.cur, 5, "la x más cercana a la de 'a' en la línea de abajo");
        assert!(m.procesar_tecla(tecla::ARRIBA, false));
        assert_eq!(m.cur, 1);
        // Abajo desde la última línea: no se mueve.
        m.ir_a(10, false);
        assert!(!m.procesar_tecla(tecla::ABAJO, false));
        assert_eq!(m.cur, 10);
        // ARRIBA desde la primera: no se mueve.
        m.ir_a(1, false);
        assert!(!m.procesar_tecla(tecla::ARRIBA, false));
        assert_eq!(m.cur, 1);
        // Con MAYÚS extiende la selección.
        m.procesar_tecla(tecla::ABAJO, true);
        assert_eq!(m.seleccion(), (1, 5));
    }

    #[test]
    fn inicio_y_fin_de_linea_visible() {
        let mut m = multilinea("abc\ndefg");
        m.ir_a(5, false);
        assert!(m.procesar_tecla(tecla::INICIO, false));
        assert_eq!(m.cur, 4);
        assert!(m.procesar_tecla(tecla::FIN, false));
        assert_eq!(m.cur, 8);
        // Con envoltura: la línea visible empieza tras el corte. `disp` se
        // fija en `dibujar` (el frame anterior alimenta la navegación).
        let mut w = multilinea("aaaa bbbb");
        let disp = ancho_texto("aaaa") as i32;
        assert_eq!(rangos(&w, disp), std::vec![(0, 5), (5, 9)]);
        w.disp = disp;
        w.ir_a(6, false);
        assert!(w.procesar_tecla(tecla::INICIO, false));
        assert_eq!(w.cur, 5);
        // De nuevo en 6 (la convención hace que el cursor en la frontera
        // pertenezca a la línea anterior: FIN con cur=5 es un no-op).
        w.ir_a(6, false);
        assert!(w.procesar_tecla(tecla::FIN, false));
        assert_eq!(w.cur, 9);
        // Una línea: INICIO/FIN siguen siendo el inicio/fin del texto.
        let mut c = campo("xyz");
        c.procesar_tecla(tecla::INICIO, false);
        assert_eq!(c.cur, 0);
        c.procesar_tecla(tecla::FIN, false);
        assert_eq!(c.cur, 3);
    }

    #[test]
    fn scroll_vertical_sigue_al_cursor() {
        let r = Rect::new(10, 8, 140, 100);
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        // 6 líneas lógicas (disp = 0): total = 6*ALTO_LINEA = 120 > franja 84.
        let mut m = multilinea("1\n2\n3\n4\n5\n6");
        m.asegurar_scroll_vertical(caja);
        // El cursor está al final (línea 6, y = 100): el scroll lo trae.
        assert_eq!(m.despv, 36, "franja = 96−12 = 84; 100+20−84 = 36");
        // Con el cursor arriba el scroll vuelve a 0.
        let mut m2 = multilinea("1\n2\n3\n4\n5\n6");
        m2.ir_a(0, false);
        m2.asegurar_scroll_vertical(caja);
        assert_eq!(m2.despv, 0);
        // Caja que alcanza: sin scroll.
        let mut m3 = multilinea("1\n2\n3");
        m3.asegurar_scroll_vertical(caja);
        assert_eq!(m3.despv, 0);
    }

    #[test]
    fn dibuja_varias_lineas_con_marcador_y_seleccion() {
        let p = Paleta::oscura();
        let r = Rect::new(10, 8, 200, 100);
        let caja = Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4);
        let interior = Rect::new(caja.x + 4, caja.y + 4, caja.w - 8, caja.h - 8);
        let x0 = caja.x + PAD;
        let y0 = caja.y + 6;
        let alto_t = alto_texto() as i32;

        // Dos líneas y un marcador (caja vacía, sin foco).
        let (buf, s) = lienzo(220, 110);
        let mut m = multilinea("");
        m.dibujar(&s, &p, r, 0, "Escribe aquí…");
        let (xmin, xmax) = extension_en(&buf, 220, |v| es_tinta(v, p), interior.x, interior.right() as i32, y0, y0 + alto_t)
            .expect("el marcador multilínea está");
        assert_eq!(xmin, x0);
        assert!(xmax > xmin);
        // No hay nada en la franja de la segunda línea.
        assert!(extension_en(&buf, 220, |v| es_tinta(v, p), interior.x, interior.right() as i32, y0 + ALTO_LINEA + 4, y0 + ALTO_LINEA + alto_t + 2).is_none());

        // Dos líneas de texto: tinta en ambas franjas, nada en el interlineado.
        let (buf, s) = lienzo(220, 110);
        let mut m = multilinea("hola\nmundo");
        m.dibujar(&s, &p, r, 0, "");
        let linea = |k: i32| extension_en(&buf, 220, |v| es_tinta(v, p), interior.x, interior.right() as i32, y0 + k * ALTO_LINEA, y0 + k * ALTO_LINEA + alto_t).expect("línea con tinta");
        let (x1, _) = linea(0);
        let (x2, _) = linea(1);
        assert_eq!(x1, x0);
        assert_eq!(x2, x0);
        // Interlineado (2 px): sin tinta.
        assert!(extension_en(&buf, 220, |v| es_tinta(v, p), interior.x, interior.right() as i32, y0 + alto_t, y0 + ALTO_LINEA).is_none());

        // Selección de todo con foco: bloques sólidos de acento por línea
        // (verificar bajo el glifo: el glifo mismo mezcla sobre_acento).
        let acento = rgb32(p.acento);
        let (buf, s) = lienzo(220, 110);
        let mut m = multilinea("hola\nmundo");
        m.poner_foco(true);
        m.seleccionar_todo();
        m.dibujar(&s, &p, r, PARPADEO_NS, ""); // fase impar: sin cursor
        assert_eq!(px(&buf, 220, x0 + 1, y0 + alto_t + 1), acento, "bloque de la línea 1");
        assert_eq!(px(&buf, 220, x0 + 1, y0 + ALTO_LINEA + alto_t + 1), acento, "bloque de la línea 2");
        // Cursor con foco, sin selección, fase par: en la posición del
        // cursor (ir_a lo lleva al inicio de la línea 1).
        let (buf, s) = lienzo(220, 110);
        let mut m = multilinea("hola\nmundo");
        m.poner_foco(true);
        m.ir_a(0, false);
        m.dibujar(&s, &p, r, 0, "");
        assert_eq!(px(&buf, 220, x0, y0 + alto_t / 2), acento, "cursor al inicio de la línea 1");
        // Cursor al final del salto: segunda línea visible (la vacía).
        let mut m2 = multilinea("hola\n");
        m2.poner_foco(true);
        m2.dibujar(&s, &p, r, 0, "");
        assert_eq!(px(&buf, 220, x0, y0 + ALTO_LINEA + alto_t / 2), acento, "cursor en la línea vacía final");
        // Cursor al final con scroll (despv = 36): la línea 6 se dibuja en
        // y0 + 100 − 36, con el cursor tras el "6".
        let (buf, s) = lienzo(220, 110);
        let mut m3 = multilinea("1\n2\n3\n4\n5\n6");
        m3.poner_foco(true);
        m3.dibujar(&s, &p, r, 0, "");
        let yc = y0 + 100 - 36;
        let xc = x0 + ancho_texto("6") as i32;
        assert_eq!(px(&buf, 220, xc, yc + alto_t / 2), acento, "cursor de la línea 6 tras el scroll");
        // La franja superior ya no es la línea 1: la línea que la ocupa
        // empieza en x0 igual que todas (la 1 está recortada por la caja).
        assert!(extension_en(&buf, 220, |v| es_tinta(v, p), interior.x, interior.right() as i32, y0, y0 + alto_t).is_some());
        let _ = caja;
    }
}
