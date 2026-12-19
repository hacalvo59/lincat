//! **Transformar el texto:** cambiar el estilo de los nombres (snake_case, camelCase,
//! PascalCase, kebab-case), ordenar líneas, quitar las repetidas, comentar y descomentar, volver
//! a sangrar, y cerrar solos los paréntesis y las comillas (o rodear la selección con ellos).
//!
//! Lo nuevo se arma en la cola del almacén (la parte libre del final) y se pone de una vez, con
//! un solo paso de deshacer. Si no hay lugar, la función devuelve `false` y el texto no cambia.

use super::{de_palabra, Editor, COLS_TAB};

/// Cuántas líneas se pueden ordenar o revisar de una vez.
pub const MAX_LINEAS_BLOQUE: usize = 4096;
/// Partes que puede tener un nombre.
const MAX_PARTES: usize = 32;

/// El estilo de un nombre.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EstiloNombre {
    /// `velocidad_de_corte`
    Serpiente,
    /// `velocidadDeCorte`
    Camello,
    /// `VelocidadDeCorte`
    Pascal,
    /// `velocidad-de-corte`
    Kebab,
    /// `VELOCIDAD_DE_CORTE`
    Constante,
}

/// Escribe en un trozo de memoria, avisando si se acaba.
pub(crate) struct Escritor<'s> {
    s: &'s mut [u8],
    n: usize,
    lleno: bool,
}

impl Escritor<'_> {
    fn poner(&mut self, b: &[u8]) {
        match self.s.get_mut(self.n..self.n + b.len()) {
            Some(d) => {
                d.copy_from_slice(b);
                self.n += b.len();
            }
            None => self.lleno = true,
        }
    }
    fn byte(&mut self, b: u8) {
        self.poner(&[b]);
    }
}

/// Las líneas de `t` (sin los saltos): avisa (inicio, fin) de cada una.
fn lineas(t: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut ini = 0;
    let mut hecho = false;
    core::iter::from_fn(move || {
        if hecho {
            return None;
        }
        let fin = t[ini..].iter().position(|&b| b == b'\n').map_or(t.len(), |k| ini + k);
        let r = (ini, fin);
        if fin >= t.len() {
            hecho = true;
        } else {
            ini = fin + 1;
        }
        Some(r)
    })
}

/// La sangría de una línea: (bytes, columnas).
fn sangria(l: &[u8]) -> (usize, u32) {
    let mut col = 0;
    for (i, &c) in l.iter().enumerate() {
        match c {
            b' ' => col += 1,
            b'\t' => col = (col / COLS_TAB + 1) * COLS_TAB,
            _ => return (i, col),
        }
    }
    (l.len(), col)
}

/// Corta un nombre en sus partes: en `_` y `-`, y donde cambia de minúscula a mayúscula
/// (`velocidadDe` → velocidad, De) o termina una sigla (`HTTPServidor` → HTTP, Servidor).
fn partes(t: &[u8], p: &mut [(usize, usize); MAX_PARTES]) -> usize {
    let mut n = 0;
    let mut ini = None::<usize>;
    let es_may = |c: u8| c.is_ascii_uppercase();
    let es_min = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c >= 0x80;
    for i in 0..=t.len() {
        let corte = if i == t.len() || t[i] == b'_' || t[i] == b'-' {
            true
        } else if let Some(a) = ini {
            i > a && ((es_min(t[i - 1]) && es_may(t[i])) || (es_may(t[i - 1]) && es_may(t[i]) && t.get(i + 1).is_some_and(|&c| c.is_ascii_lowercase())))
        } else {
            false
        };
        if corte {
            if let Some(a) = ini.take() {
                if n < MAX_PARTES {
                    p[n] = (a, i);
                    n += 1;
                }
            }
        }
        if i < t.len() && t[i] != b'_' && t[i] != b'-' && ini.is_none() {
            ini = Some(i);
        }
    }
    n
}

/// Escribe el nombre `t` en el estilo `e`.
fn escribir_nombre(t: &[u8], e: EstiloNombre, w: &mut Escritor) {
    let mut p = [(0, 0); MAX_PARTES];
    let n = partes(t, &mut p);
    for (k, &(a, b)) in p[..n].iter().enumerate() {
        if k > 0 {
            match e {
                EstiloNombre::Serpiente | EstiloNombre::Constante => w.byte(b'_'),
                EstiloNombre::Kebab => w.byte(b'-'),
                _ => {}
            }
        }
        for (j, &c) in t[a..b].iter().enumerate() {
            let mayus = match e {
                EstiloNombre::Constante => true,
                EstiloNombre::Pascal => j == 0,
                EstiloNombre::Camello => j == 0 && k > 0,
                _ => false,
            };
            w.byte(if mayus { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() });
        }
    }
}

/// El par que cierra a `c`.
const fn cierre_de(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

impl Editor<'_> {
    /// Arma en la cola lo que escribe `f` a partir del texto [a, b). Devuelve su largo, o `None`
    /// si no entra.
    fn armar(&mut self, a: usize, b: usize, f: impl FnOnce(&[u8], &mut Escritor)) -> Option<usize> {
        let cap = self.buf.len();
        let l = self.lugar_en_cola(a, b).min(cap - self.n);
        let (texto, cola) = self.buf.split_at_mut(cap - l);
        let mut w = Escritor { s: cola, n: 0, lleno: false };
        f(&texto[a..b], &mut w);
        if w.lleno {
            return None;
        }
        let m = w.n;
        self.buf.copy_within(cap - l..cap - l + m, cap - m);
        Some(m)
    }

    /// Cambia [a, b) por lo que arma `f` (si cambia algo) y deja seleccionado lo nuevo.
    fn transformar(&mut self, a: usize, b: usize, f: impl FnOnce(&[u8], &mut Escritor)) -> bool {
        if self.solo_lectura {
            return false;
        }
        let Some(m) = self.armar(a, b, f) else { return false };
        let cap = self.buf.len();
        if self.buf[cap - m..] == self.buf[a..b] {
            return false;
        }
        if !self.reemplazar_por_cola(a, b, m) {
            return false;
        }
        self.mover_cursor(a);
        self.anc = a;
        self.mover_cursor(a + m);
        self.ajustar_vista();
        true
    }

    /// La selección, o el nombre del cursor si no hay (con los `-` entre letras, por si es
    /// kebab-case).
    fn seleccion_o_nombre(&self) -> (usize, usize) {
        let (sa, sb) = self.seleccion();
        if sa != sb {
            return (sa, sb);
        }
        let t = &self.buf[..self.n];
        let de_nombre = |j: usize| de_palabra(t[j]) || (t[j] == b'-' && j > 0 && j + 1 < t.len() && de_palabra(t[j - 1]) && de_palabra(t[j + 1]));
        let (mut a, mut b) = (self.cur, self.cur);
        while a > 0 && de_nombre(a - 1) {
            a -= 1;
        }
        while b < t.len() && de_nombre(b) {
            b += 1;
        }
        (a, b)
    }

    /// Las líneas enteras de la selección (o la del cursor).
    fn bloque(&self) -> (usize, usize) {
        self.bloque_de_lineas()
    }

    /// Pasa los nombres de la selección (o el del cursor) al estilo `e`.
    pub fn cambiar_nombres(&mut self, e: EstiloNombre) -> bool {
        let (a, b) = self.seleccion_o_nombre();
        if a == b {
            return false;
        }
        self.transformar(a, b, |t, w| {
            // Cada nombre (letras, números, `_`, y `-` entre letras), en el estilo; lo demás igual.
            let mut i = 0;
            while i < t.len() {
                let de_nombre = |j: usize| de_palabra(t[j]) || (t[j] == b'-' && j > 0 && j + 1 < t.len() && de_palabra(t[j - 1]) && de_palabra(t[j + 1]));
                if !de_nombre(i) {
                    w.byte(t[i]);
                    i += 1;
                    continue;
                }
                let ini = i;
                while i < t.len() && de_nombre(i) {
                    i += 1;
                }
                escribir_nombre(&t[ini..i], e, w);
            }
        })
    }

    /// Ordena las líneas de la selección (de menor a mayor, por sus bytes; con `sin_mayusculas`,
    /// sin mirar mayúsculas). Las iguales quedan en su orden.
    pub fn ordenar_lineas(&mut self, sin_mayusculas: bool) -> bool {
        let (a, b) = self.bloque();
        self.transformar(a, b, |t, w| {
            let mut l = [(0usize, 0usize); MAX_LINEAS_BLOQUE];
            let mut n = 0;
            for r in lineas(t) {
                if n == MAX_LINEAS_BLOQUE {
                    w.lleno = true;
                    return;
                }
                l[n] = r;
                n += 1;
            }
            let menor = |x: (usize, usize), y: (usize, usize)| {
                let (p, q) = (&t[x.0..x.1], &t[y.0..y.1]);
                if sin_mayusculas {
                    p.iter().map(u8::to_ascii_lowercase).lt(q.iter().map(u8::to_ascii_lowercase))
                } else {
                    p < q
                }
            };
            // Inserción (estable).
            for i in 1..n {
                let v = l[i];
                let mut j = i;
                while j > 0 && menor(v, l[j - 1]) {
                    l[j] = l[j - 1];
                    j -= 1;
                }
                l[j] = v;
            }
            for (k, &(x, y)) in l[..n].iter().enumerate() {
                if k > 0 {
                    w.byte(b'\n');
                }
                w.poner(&t[x..y]);
            }
        })
    }

    /// Quita las líneas repetidas de la selección (queda la primera de cada una).
    pub fn quitar_repetidas(&mut self) -> bool {
        let (a, b) = self.bloque();
        self.transformar(a, b, |t, w| {
            let mut primera = true;
            let mut vistas = 0;
            for (x, y) in lineas(t) {
                vistas += 1;
                if vistas > MAX_LINEAS_BLOQUE {
                    w.lleno = true;
                    return;
                }
                let linea = &t[x..y];
                // ¿Ya estuvo antes? (`t[..x - 1]`: las líneas anteriores, sin el último salto.)
                if x > 0 && lineas(&t[..x - 1]).any(|(p, q)| &t[p..q] == linea) {
                    continue;
                }
                if !primera {
                    w.byte(b'\n');
                }
                primera = false;
                w.poner(linea);
            }
        })
    }

    /// Ctrl+/: comenta las líneas de la selección con el comentario de línea del lenguaje (a la
    /// sangría de la menos sangrada), o las descomenta si ya lo están todas. Si el lenguaje solo
    /// tiene comentario de bloque, rodea la selección (o lo quita). `false` si el lenguaje no
    /// tiene comentarios.
    pub fn comentar(&mut self) -> bool {
        let l = self.lenguaje;
        if let Some(&marca) = l.comentario_linea.first() {
            let (a, b) = self.bloque();
            let marca = marca.as_bytes();
            return self.transformar(a, b, |t, w| {
                let con_texto = |x: usize, y: usize| t[x..y].iter().any(|c| !c.is_ascii_whitespace());
                let todas = lineas(t).filter(|&(x, y)| con_texto(x, y)).all(|(x, y)| t[x + sangria(&t[x..y]).0..y].starts_with(marca));
                let col_min = lineas(t).filter(|&(x, y)| con_texto(x, y)).map(|(x, y)| sangria(&t[x..y]).1).min().unwrap_or(0);
                for (k, (x, y)) in lineas(t).enumerate() {
                    if k > 0 {
                        w.byte(b'\n');
                    }
                    let linea = &t[x..y];
                    if !con_texto(x, y) {
                        w.poner(linea);
                        continue;
                    }
                    if todas {
                        let s = sangria(linea).0;
                        let mut resto = &linea[s + marca.len()..];
                        if resto.first() == Some(&b' ') {
                            resto = &resto[1..];
                        }
                        w.poner(&linea[..s]);
                        w.poner(resto);
                    } else {
                        // La marca en la columna de la menos sangrada.
                        let mut col = 0;
                        let mut i = 0;
                        while i < linea.len() && col < col_min {
                            col = if linea[i] == b'\t' { (col / COLS_TAB + 1) * COLS_TAB } else { col + 1 };
                            i += 1;
                        }
                        w.poner(&linea[..i]);
                        w.poner(marca);
                        w.byte(b' ');
                        w.poner(&linea[i..]);
                    }
                }
            });
        }
        let Some(&(abre, cierra)) = l.comentario_bloque.first() else { return false };
        let (sa, sb) = self.seleccion();
        let (a, b) = if sa == sb { self.bloque() } else { (sa, sb) };
        let (abre, cierra) = (abre.as_bytes(), cierra.as_bytes());
        self.transformar(a, b, |t, w| {
            if t.starts_with(abre) && t.ends_with(cierra) && t.len() >= abre.len() + cierra.len() {
                w.poner(&t[abre.len()..t.len() - cierra.len()]);
            } else {
                w.poner(abre);
                w.poner(t);
                w.poner(cierra);
            }
        })
    }

    /// Vuelve a sangrar las líneas de la selección: cada una con la sangría de la anterior (con
    /// texto), un nivel más si la anterior termina abriendo `( [ {`, y uno menos si ella empieza
    /// cerrando.
    pub fn volver_a_sangrar(&mut self) -> bool {
        let (a, b) = self.bloque();
        // La línea con texto de antes del bloque da el punto de partida.
        let mut previa: (u32, bool) = (0, false);
        let mut p = a;
        while p > 0 {
            let fin = p - 1;
            let ini = self.inicio_linea(fin);
            let l = &self.buf[ini..fin];
            if l.iter().any(|c| !c.is_ascii_whitespace()) {
                let ultimo = l.iter().rev().find(|c| !c.is_ascii_whitespace()).copied();
                previa = (sangria(l).1, matches!(ultimo, Some(b'(' | b'[' | b'{')));
                break;
            }
            p = ini;
        }
        let unidad = self.unidad_sangria();
        let espacios = self.sangria_con_espacios;
        self.transformar(a, b, |t, w| {
            let (mut col_prev, mut abre_prev) = previa;
            for (k, (x, y)) in lineas(t).enumerate() {
                if k > 0 {
                    w.byte(b'\n');
                }
                let linea = &t[x..y];
                let s = sangria(linea).0;
                let resto = &linea[s..];
                if resto.is_empty() {
                    continue; // las líneas vacías quedan vacías
                }
                let mut col = col_prev + if abre_prev { unidad } else { 0 };
                if matches!(resto[0], b')' | b']' | b'}') {
                    col = col.saturating_sub(unidad);
                }
                if espacios {
                    for _ in 0..col {
                        w.byte(b' ');
                    }
                } else {
                    for _ in 0..col / COLS_TAB {
                        w.byte(b'\t');
                    }
                    for _ in 0..col % COLS_TAB {
                        w.byte(b' ');
                    }
                }
                w.poner(resto);
                let ultimo = resto.iter().rev().find(|c| !c.is_ascii_whitespace()).copied();
                abre_prev = matches!(ultimo, Some(b'(' | b'[' | b'{'));
                col_prev = col;
            }
        })
    }

    /// Con [`cerrar_pares`](Self::cerrar_pares): escribir `c` como par. `None` si `c` no es de
    /// un par (se escribe normal).
    pub(crate) fn escribir_par(&mut self, c: char) -> Option<bool> {
        let (sa, sb) = self.seleccion();
        let siguiente = self.buf.get(self.cur).copied().filter(|_| self.cur < self.n);
        let es_comilla = c == '"' || c == '\'';
        if es_comilla && !self.lenguaje.cadenas.contains(&(c as u8)) {
            return None;
        }
        // Un cierre ya escrito: se pasa por encima.
        if sa == sb && siguiente == Some(c as u8) && matches!(c, ')' | ']' | '}' | '"' | '\'') {
            self.ir_a(self.cur + 1, false);
            return Some(true);
        }
        let cierre = cierre_de(c)?;
        if sa != sb {
            // Rodear la selección.
            let (ab, ci) = (c as u8, cierre as u8);
            let hecho = self.transformar(sa, sb, |t, w| {
                w.byte(ab);
                w.poner(t);
                w.byte(ci);
            });
            if hecho {
                self.ir_a(sa + 1, false);
                self.ir_a(sb + 1, true);
            }
            return Some(hecho);
        }
        let libre = siguiente.is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b')' | b']' | b'}' | b',' | b';'));
        let antes_palabra = self.cur > 0 && de_palabra(self.buf[self.cur - 1]);
        if !libre || (es_comilla && antes_palabra) {
            return None;
        }
        let par = [c as u8, cierre as u8];
        if !self.insertar(&par) {
            return Some(false);
        }
        self.ir_a(self.cur - 1, false);
        Some(true)
    }

    /// Retroceso entre un par vacío (`(|)`): borra los dos. `None` si no es el caso.
    pub(crate) fn borrar_par(&mut self) -> Option<bool> {
        let (sa, sb) = self.seleccion();
        if sa != sb || self.cur == 0 || self.cur >= self.n {
            return None;
        }
        let (a, b) = (self.buf[self.cur - 1] as char, self.buf[self.cur]);
        if cierre_de(a).is_some_and(|c| c as u8 == b) {
            let cur = self.cur;
            self.ir_a(cur - 1, false);
            self.ir_a(cur + 1, true);
            return Some(self.retroceso());
        }
        None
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

    #[test]
    fn estilos_de_nombre() {
        let casos = [
            ("velocidadDeCorte", EstiloNombre::Serpiente, "velocidad_de_corte"),
            ("velocidad_de_corte", EstiloNombre::Camello, "velocidadDeCorte"),
            ("velocidad-de-corte", EstiloNombre::Pascal, "VelocidadDeCorte"),
            ("HTTPServidor", EstiloNombre::Kebab, "http-servidor"),
            ("eje2Avance", EstiloNombre::Constante, "EJE2_AVANCE"),
            ("año_nuevo", EstiloNombre::Camello, "añoNuevo"),
        ];
        for (de, e, a) in casos {
            let mut b = vec![0u8; crate::bytes_memoria(1024)];
            let mut ed = editor(&mut b, de);
            ed.ir_a(2, false);
            assert!(ed.cambiar_nombres(e), "{de}");
            assert_eq!(txt(&ed), a, "{de} → {e:?}");
        }
        // En una selección: cada nombre, y lo demás igual (el «-» entre blancos es una resta).
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut ed = editor(&mut b, "let maxAvance = velocidadBase - 2;");
        ed.seleccionar_todo();
        assert!(ed.cambiar_nombres(EstiloNombre::Serpiente));
        assert_eq!(txt(&ed), "let max_avance = velocidad_base - 2;");
        assert!(ed.deshacer());
        assert_eq!(txt(&ed), "let maxAvance = velocidadBase - 2;");
        // Si ya está en ese estilo, no cambia nada.
        ed.ir_a(1, false);
        assert!(!ed.cambiar_nombres(EstiloNombre::Serpiente));
    }

    #[test]
    fn ordenar_y_quitar_repetidas() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "inicio\nG1 X3\ng1 X1\nG1 X2\nG1 X3\nfin");
        // De la línea 2 a la 5.
        e.ir_a(7, false);
        e.ir_a(30, true);
        assert!(e.ordenar_lineas(false));
        assert_eq!(txt(&e), "inicio\nG1 X2\nG1 X3\nG1 X3\ng1 X1\nfin");
        assert!(e.ordenar_lineas(true));
        assert_eq!(txt(&e), "inicio\ng1 X1\nG1 X2\nG1 X3\nG1 X3\nfin");
        // Lo ordenado queda seleccionado: se puede seguir.
        assert!(e.quitar_repetidas());
        assert_eq!(txt(&e), "inicio\ng1 X1\nG1 X2\nG1 X3\nfin");
        assert!(!e.quitar_repetidas());
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert!(e.deshacer());
        assert_eq!(txt(&e), "inicio\nG1 X3\ng1 X1\nG1 X2\nG1 X3\nfin");
    }

    #[test]
    fn comentar_y_descomentar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "fn f() {\n    let a = 1;\n\n        let b = 2;\n}");
        e.poner_lenguaje(&RUST);
        e.ir_a(9, false);
        e.ir_a(40, true);
        e.teclado.ctrl = true;
        tecla(&mut e, 53); // Ctrl+/
        e.teclado.ctrl = false;
        assert_eq!(txt(&e), "fn f() {\n    // let a = 1;\n\n    //     let b = 2;\n}");
        // Otra vez: vuelve como estaba.
        assert!(e.comentar());
        assert_eq!(txt(&e), "fn f() {\n    let a = 1;\n\n        let b = 2;\n}");
        // G-code: con «;».
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "G0 X0\nG1 X10");
        e.poner_lenguaje(&GCODE);
        e.seleccionar_todo();
        assert!(e.comentar());
        assert_eq!(txt(&e), "; G0 X0\n; G1 X10");
        // Sin comentarios en el lenguaje: no hace nada.
        let mut b3 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b3, "hola");
        e.poner_lenguaje(&crate::lenguaje::TEXTO);
        assert!(!e.comentar());
    }

    #[test]
    fn volver_a_sangrar() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "fn f() {\nif x {\ny();\n}\n\n}");
        e.sangria_con_espacios = true;
        e.ir_a(9, false);
        e.seleccionar_todo();
        assert!(e.volver_a_sangrar());
        assert_eq!(txt(&e), "fn f() {\n    if x {\n        y();\n    }\n\n}");
        assert!(!e.volver_a_sangrar());
    }

    #[test]
    fn cerrar_pares_y_rodear() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "");
        e.poner_lenguaje(&RUST);
        e.cerrar_pares = true;
        e.teclado.mayus = true;
        tecla(&mut e, 10); // (
        e.teclado.mayus = false;
        assert_eq!(txt(&e), "()");
        assert_eq!(e.seleccion(), (1, 1));
        tecla(&mut e, 30); // a
        // El cierre ya está: se pasa por encima.
        e.teclado.mayus = true;
        tecla(&mut e, 11); // )
        e.teclado.mayus = false;
        assert_eq!(txt(&e), "(a)");
        assert_eq!(e.seleccion(), (3, 3));
        // Retroceso entre un par vacío borra los dos.
        e.teclado.mayus = true;
        tecla(&mut e, 40); // "
        e.teclado.mayus = false;
        assert_eq!(txt(&e), "(a)\"\"");
        tecla(&mut e, codigo::RETROCESO);
        assert_eq!(txt(&e), "(a)");
        // Con selección: la rodea y la deja seleccionada.
        e.ir_a(1, false);
        e.ir_a(2, true);
        tecla(&mut e, 26); // [
        assert_eq!(txt(&e), "([a])");
        assert_eq!(e.texto_seleccionado(), b"a");
        // Apagado: escribe normal.
        e.cerrar_pares = false;
        e.ir_a(5, false);
        tecla(&mut e, 26);
        assert_eq!(txt(&e), "([a])[");
    }

    #[test]
    fn sin_lugar_no_cambia() {
        // Un almacén casi lleno: lo nuevo no entra en la cola.
        let mut b = vec![0u8; crate::bytes_memoria(12)];
        let mut e = editor(&mut b, "aaa\nbbb\naaa");
        e.seleccionar_todo();
        assert!(!e.cambiar_nombres(EstiloNombre::Constante));
        assert_eq!(txt(&e), "aaa\nbbb\naaa");
    }
}
