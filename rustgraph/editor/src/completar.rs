//! **Completar:** mientras se escribe una palabra, una lista de cómo puede seguir. Junta las
//! palabras clave, tipos y especiales del lenguaje, sus fragmentos, las palabras que da la app y
//! las que ya están escritas cerca del cursor.
//!
//! - Primero las que empiezan igual (sin mirar mayúsculas), después las que tienen las mismas
//!   letras en orden («gcd» encuentra «G_CODIGO»). Hasta [`MAX_SUGERENCIAS`].
//! - Ctrl+Espacio la abre; con [`completar_auto`](Editor::completar_auto) se abre sola al
//!   escribir dos letras. ↑/↓ eligen, Enter o Tab aceptan, Escape cierra.
//! - Las palabras del texto se buscan solo en [`LIMITE_PALABRAS`] bytes alrededor del cursor:
//!   el costo no depende del tamaño del archivo.

use super::{de_palabra, Editor};

/// Cuántas sugerencias muestra la lista.
pub const MAX_SUGERENCIAS: usize = 10;
/// Cuántos bytes antes y después del cursor se miran para juntar palabras del texto.
pub const LIMITE_PALABRAS: usize = 32 * 1024;
/// Letras escritas para que la lista se abra sola.
const LETRAS_AUTO: usize = 2;
/// La palabra más larga que se sugiere (bytes).
const MAX_PALABRA: usize = 64;

/// De dónde sale una sugerencia (se muestra al lado, en tenue).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OrigenSugerencia {
    Clave,
    Tipo,
    Especial,
    /// Un fragmento del lenguaje (por su número).
    Fragmento(u16),
    /// Una palabra que dio la app.
    App,
    /// Una palabra que ya está en el texto.
    Texto,
}

impl OrigenSugerencia {
    pub const fn nombre(self) -> &'static str {
        match self {
            OrigenSugerencia::Clave => "clave",
            OrigenSugerencia::Tipo => "tipo",
            OrigenSugerencia::Especial => "especial",
            OrigenSugerencia::Fragmento(_) => "fragmento",
            OrigenSugerencia::App => "",
            OrigenSugerencia::Texto => "texto",
        }
    }
}

#[derive(Copy, Clone)]
enum Palabra {
    Fija(&'static str),
    /// Un tramo del texto (vale hasta la próxima edición: la lista se arma de nuevo cada vez).
    DelTexto(usize, usize),
}

#[derive(Copy, Clone)]
struct Sugerencia {
    palabra: Palabra,
    origen: OrigenSugerencia,
    puntaje: u32,
}

pub(crate) struct Completar {
    sug: [Sugerencia; MAX_SUGERENCIAS],
    n: usize,
    pub(crate) elegida: usize,
    /// Donde empieza la palabra que se completa.
    pub(crate) desde: usize,
    pub(crate) abierto: bool,
}

impl Completar {
    pub(crate) const fn nuevo() -> Self {
        let vacia = Sugerencia { palabra: Palabra::Fija(""), origen: OrigenSugerencia::App, puntaje: 0 };
        Self { sug: [vacia; MAX_SUGERENCIAS], n: 0, elegida: 0, desde: 0, abierto: false }
    }
}

/// Cuánto se parece `cand` a lo escrito (`pre`): las que empiezan igual valen más, y entre
/// ellas las más cortas; después, las que tienen las letras en orden (menos saltos, más).
/// `None` si no sirve.
fn puntaje(cand: &[u8], pre: &[u8]) -> Option<u32> {
    if cand.len() < pre.len() || cand.len() > MAX_PALABRA {
        return None;
    }
    if cand[..pre.len()].eq_ignore_ascii_case(pre) {
        return Some(2000 - cand.len() as u32);
    }
    let (mut i, mut saltos) = (0, 0u32);
    for &c in cand {
        if i < pre.len() && c.eq_ignore_ascii_case(&pre[i]) {
            i += 1;
        } else if i > 0 && i < pre.len() {
            saltos += 1;
        }
    }
    (i == pre.len() && !pre.is_empty() && cand[0].eq_ignore_ascii_case(&pre[0])).then(|| 1000u32.saturating_sub(saltos * 10 + cand.len() as u32))
}

impl Editor<'_> {
    /// Donde empieza la palabra que termina en `pos`.
    pub(crate) fn inicio_palabra(&self, pos: usize) -> usize {
        let mut i = pos;
        while i > 0 && de_palabra(self.buf[i - 1]) {
            i -= 1;
        }
        i
    }

    fn texto_de(&self, p: Palabra) -> &[u8] {
        match p {
            Palabra::Fija(s) => s.as_bytes(),
            Palabra::DelTexto(a, b) => &self.buf[a..b],
        }
    }

    /// Suma una candidata en su lugar (ordenadas por puntaje; sin repetidas).
    fn sumar(&mut self, palabra: Palabra, origen: OrigenSugerencia, pre: &[u8]) {
        let t = self.texto_de(palabra);
        let Some(p) = puntaje(t, pre) else { return };
        // Lo ya escrito entero no se sugiere (salvo un fragmento, que se expande).
        if t == pre && !matches!(origen, OrigenSugerencia::Fragmento(_)) {
            return;
        }
        let c = &self.completar;
        if c.sug[..c.n].iter().any(|s| self.texto_de(s.palabra) == t && !matches!(origen, OrigenSugerencia::Fragmento(_)) && !matches!(s.origen, OrigenSugerencia::Fragmento(_))) {
            return;
        }
        let n = self.completar.n;
        let lugar = self.completar.sug[..n].iter().position(|s| s.puntaje < p).unwrap_or(n);
        if lugar >= MAX_SUGERENCIAS {
            return;
        }
        let ultimo = n.min(MAX_SUGERENCIAS - 1);
        self.completar.sug.copy_within(lugar..ultimo, lugar + 1);
        self.completar.sug[lugar] = Sugerencia { palabra, origen, puntaje: p };
        self.completar.n = (n + 1).min(MAX_SUGERENCIAS);
    }

    /// Arma la lista para la palabra antes del cursor. `false` (y cierra) si no hay ninguna.
    fn armar_lista(&mut self, manual: bool) -> bool {
        let desde = self.inicio_palabra(self.cur);
        let (sa, sb) = self.seleccion();
        let largo = self.cur - desde;
        if sa != sb || (!manual && largo < LETRAS_AUTO) || largo > MAX_PALABRA {
            self.completar.abierto = false;
            return false;
        }
        let mut pre = [0u8; MAX_PALABRA];
        pre[..largo].copy_from_slice(&self.buf[desde..self.cur]);
        let pre = &pre[..largo];
        self.completar.n = 0;
        self.completar.desde = desde;
        let l = self.lenguaje;
        for (i, f) in l.fragmentos.iter().enumerate() {
            self.sumar(Palabra::Fija(f.atajo), OrigenSugerencia::Fragmento(i as u16), pre);
        }
        for (lista, origen) in [(l.claves, OrigenSugerencia::Clave), (l.tipos, OrigenSugerencia::Tipo), (l.especiales, OrigenSugerencia::Especial)] {
            for &w in lista {
                self.sumar(Palabra::Fija(w), origen, pre);
            }
        }
        for &w in self.palabras_app {
            self.sumar(Palabra::Fija(w), OrigenSugerencia::App, pre);
        }
        // Las palabras del texto, cerca del cursor (sin la que se está escribiendo).
        let ini = self.cur.saturating_sub(LIMITE_PALABRAS);
        let fin = (self.cur + LIMITE_PALABRAS).min(self.n);
        let mut i = ini;
        while i < fin {
            if !de_palabra(self.buf[i]) {
                i += 1;
                continue;
            }
            let a = i;
            while i < self.n && de_palabra(self.buf[i]) {
                i += 1;
            }
            if a != desde && i - a >= 3 && !self.buf[a].is_ascii_digit() {
                self.sumar(Palabra::DelTexto(a, i), OrigenSugerencia::Texto, pre);
            }
        }
        self.completar.elegida = 0;
        self.completar.abierto = self.completar.n > 0;
        self.completar.abierto
    }

    /// Ctrl+Espacio: abre la lista para la palabra antes del cursor. `false` si no hay nada.
    pub fn abrir_completar(&mut self) -> bool {
        self.armar_lista(true)
    }

    pub const fn completando(&self) -> bool {
        self.completar.abierto
    }

    /// Cuántas sugerencias hay en la lista abierta.
    pub const fn n_sugerencias(&self) -> usize {
        if self.completar.abierto { self.completar.n } else { 0 }
    }

    /// La sugerencia `i`: su texto y de dónde sale.
    pub fn sugerencia(&self, i: usize) -> Option<(&[u8], OrigenSugerencia)> {
        (i < self.n_sugerencias()).then(|| (self.texto_de(self.completar.sug[i].palabra), self.completar.sug[i].origen))
    }

    pub const fn sugerencia_elegida(&self) -> usize {
        self.completar.elegida
    }

    /// Acepta la sugerencia elegida: cambia la palabra por ella (o expande el fragmento).
    pub fn aceptar_sugerencia(&mut self) -> bool {
        if !self.completar.abierto {
            return false;
        }
        self.completar.abierto = false;
        let s = self.completar.sug[self.completar.elegida];
        let desde = self.completar.desde;
        if let OrigenSugerencia::Fragmento(i) = s.origen {
            let f = &self.lenguaje.fragmentos[i as usize];
            return self.expandir_fragmento(desde, f);
        }
        let mut t = [0u8; MAX_PALABRA];
        let largo = {
            let p = self.texto_de(s.palabra);
            t[..p.len()].copy_from_slice(p);
            p.len()
        };
        if self.solo_lectura {
            return false;
        }
        self.grupo = self.grupo.wrapping_add(1);
        let cur = self.cur;
        if !self.cambiar_rango(desde, cur, &t[..largo]) {
            return false;
        }
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ajustar_vista();
        true
    }

    /// Dibuja la lista debajo de la palabra (o arriba, si no entra).
    pub(crate) fn dibujar_completar(&self, s: &rustgraph_render::Surface, p: &rustgraph_aspecto::Paleta, x_texto: i32) {
        use super::{ALTO_LINEA, MARGEN};
        use motor::Rect;
        use rustgraph_aspecto::mezclar;
        use rustgraph_texto::{dibujar_texto_con, x_columna};
        let n = self.n_sugerencias();
        if n == 0 || self.cur_linea < self.primera {
            return;
        }
        let largo = (0..n).map(|i| self.texto_de(self.completar.sug[i].palabra).len()).max().unwrap_or(0);
        let cols = largo as u32 + 2 + 10;
        let w = x_columna(&self.fuente, cols) + 2 * MARGEN;
        let h = n as i32 * ALTO_LINEA + 2;
        let fila = self.filas_entre(self.primera, self.cur_linea) as i32;
        let x = (x_texto - self.desp_x + x_columna(&self.fuente, self.columna_de(self.completar.desde)) - MARGEN).max(self.area.x);
        let mut y = self.area.y + MARGEN + (fila + 1) * ALTO_LINEA;
        if y + h > self.area.y + self.area.h as i32 {
            y = self.area.y + MARGEN + fila * ALTO_LINEA - h;
        }
        let caja = Rect::new(x, y, w as u32, h as u32);
        s.fill_rect(caja, mezclar(p.texto, p.vista, 16));
        s.stroke_rect(caja, 1, p.borde());
        let dy = (ALTO_LINEA - self.fuente.alto as i32) / 2;
        for i in 0..n {
            let yi = y + 1 + i as i32 * ALTO_LINEA;
            let sg = self.completar.sug[i];
            let t = core::str::from_utf8(self.texto_de(sg.palabra)).unwrap_or("?");
            dibujar_texto_con(s, x + MARGEN, yi + dy, t, &self.fuente, p.texto);
            let xo = x + MARGEN + x_columna(&self.fuente, largo as u32 + 2);
            dibujar_texto_con(s, xo, yi + dy, sg.origen.nombre(), &self.fuente, p.texto_tenue);
            // El resaltado encima del texto (matriz «Resaltado», z 3): se ve a través.
            if i == self.completar.elegida {
                p.resaltar(s, Rect::new(x + 1, yi, w as u32 - 2, ALTO_LINEA as u32), 0);
            }
        }
    }

    /// Las teclas mientras la lista está abierta. `Some` si la tecla fue de la lista.
    pub(crate) fn tecla_completar(&mut self, k: u32) -> Option<bool> {
        use rustgraph_teclado::codigo::*;
        let n = self.completar.n;
        match k {
            ARRIBA => self.completar.elegida = (self.completar.elegida + n - 1) % n,
            ABAJO => self.completar.elegida = (self.completar.elegida + 1) % n,
            ENTER | KP_ENTER | TAB => return Some(self.aceptar_sugerencia()),
            ESC => self.completar.abierto = false,
            _ => return None,
        }
        Some(true)
    }

    /// Después de una tecla: con la lista abierta se rearma; si no, se abre sola si corresponde.
    pub(crate) fn despues_de_tecla(&mut self, escribio_letra: bool) {
        if self.completar.abierto || (self.completar_auto && escribio_letra) {
            if escribio_letra || self.cur > self.completar.desde {
                self.armar_lista(false);
            } else {
                self.completar.abierto = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lenguaje::{GCODE, RUST};
    use crate::tests::{editor, tecla, txt};
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    fn lista(e: &Editor) -> std::vec::Vec<std::string::String> {
        (0..e.n_sugerencias()).map(|i| std::string::String::from_utf8_lossy(e.sugerencia(i).unwrap().0).into_owned()).collect()
    }

    #[test]
    fn junta_del_lenguaje_y_del_texto() {
        let mut b = vec![0u8; 4096];
        let mut e = editor(&mut b, "let velocidad_corte = 3;\nlet ve");
        e.poner_lenguaje(&RUST);
        e.ir_a(e.texto().len(), false);
        assert!(e.abrir_completar());
        assert_eq!(lista(&e), ["velocidad_corte"]);
        // «m» encuentra la clave, el fragmento y nada más.
        let mut b2 = vec![0u8; 4096];
        let mut e = editor(&mut b2, "ma");
        e.poner_lenguaje(&RUST);
        e.ir_a(2, false);
        assert!(e.abrir_completar());
        let l = lista(&e);
        assert!(l.contains(&"match".into()));
        assert_eq!(e.sugerencia(0).unwrap().1, OrigenSugerencia::Fragmento(2));
        // Aceptar la clave (la segunda).
        tecla(&mut e, codigo::ABAJO);
        tecla(&mut e, codigo::ENTER);
        assert_eq!(txt(&e), "match");
        assert!(!e.completando());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "ma");
    }

    #[test]
    fn letras_en_orden_y_mayusculas() {
        assert!(puntaje(b"velocidad_corte", b"vc").is_some());
        assert!(puntaje(b"velocidad_corte", b"cv").is_none());
        assert!(puntaje(b"Velocidad", b"vel").unwrap() > puntaje(b"vXeXl", b"vel").unwrap());
        assert!(puntaje(b"ab", b"abc").is_none());
        // Más corta, primero.
        assert!(puntaje(b"vel", b"v").unwrap() > puntaje(b"velocidad", b"v").unwrap());
    }

    #[test]
    fn se_abre_sola_y_sigue_lo_escrito() {
        let mut b = vec![0u8; 4096];
        let mut e = editor(&mut b, "AVANCE_MAXIMO\n");
        e.poner_lenguaje(&GCODE);
        e.completar_auto = true;
        e.ir_a(e.texto().len(), false);
        tecla(&mut e, 30); // a
        assert!(!e.completando()); // una letra: todavía no
        tecla(&mut e, 47); // v
        assert!(e.completando());
        assert_eq!(lista(&e), ["AVANCE_MAXIMO"]);
        tecla(&mut e, 16); // q: ya no sirve
        assert!(!e.completando());
        tecla(&mut e, codigo::RETROCESO);
        assert!(!e.completando()); // cerrada, borrar no la abre
        assert!(e.abrir_completar());
        tecla(&mut e, codigo::ESC);
        assert!(!e.completando());
        // Tab acepta.
        assert!(e.abrir_completar());
        tecla(&mut e, codigo::TAB);
        assert_eq!(txt(&e), "AVANCE_MAXIMO\nAVANCE_MAXIMO");
    }

    #[test]
    fn el_fragmento_se_expande_y_el_tope() {
        let mut b = vec![0u8; 4096];
        let mut e = editor(&mut b, "fi");
        e.poner_lenguaje(&GCODE);
        e.ir_a(2, false);
        assert!(e.abrir_completar());
        assert_eq!(e.sugerencia(0), Some((&b"fin"[..], OrigenSugerencia::Fragmento(1))));
        assert!(e.aceptar_sugerencia());
        assert_eq!(txt(&e), "M5\nG28\nM30\n");
        // Muchas palabras: la lista no pasa del tope.
        let mut texto = std::string::String::new();
        for i in 0..50 {
            texto.push_str(&std::format!("pal{i:02} "));
        }
        texto.push_str("pa");
        let mut b2 = vec![0u8; 4096];
        let mut e = editor(&mut b2, &texto);
        e.ir_a(e.texto().len(), false);
        assert!(e.abrir_completar());
        assert_eq!(e.n_sugerencias(), MAX_SUGERENCIAS);
    }
}
