//! **Los fragmentos:** un atajo que se convierte en un trozo de código con huecos. En el cuerpo:
//!
//! - `$1` … `$9`: los huecos, que se recorren con Tab (Mayús+Tab vuelve);
//! - `${1:texto}`: un hueco con un texto ya puesto (queda seleccionado: lo que se escribe lo
//!   reemplaza);
//! - `$0`: donde queda el cursor al final (si no está, al final del fragmento);
//! - `$$`: un `$`.
//!
//! Las líneas del cuerpo toman la sangría de la línea donde se escribe. Se expande eligiéndolo
//! al completar, o con Tab justo después de escribir su atajo. Escape termina los huecos.

use super::{Editor, Fragmento};

/// Cuántos huecos (del `$0` al `$9`).
pub const MAX_HUECOS: usize = 10;
/// El largo máximo de un fragmento ya armado (bytes).
pub const MAX_FRAGMENTO: usize = 1024;

/// Los huecos del fragmento en curso.
pub(crate) struct Huecos {
    /// [de, hasta) de cada número; `hay` dice si el cuerpo lo tenía.
    rango: [(usize, usize); MAX_HUECOS],
    hay: [bool; MAX_HUECOS],
    /// El hueco donde está el cursor; `None`: no hay fragmento en curso.
    actual: Option<u8>,
}

impl Huecos {
    pub(crate) const fn nuevos() -> Self {
        Self { rango: [(0, 0); MAX_HUECOS], hay: [false; MAX_HUECOS], actual: None }
    }

    pub(crate) const fn activos(&self) -> bool {
        self.actual.is_some()
    }

    /// Los huecos que se dibujan (los numerados, mientras hay fragmento en curso).
    pub(crate) fn visibles(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (1..MAX_HUECOS).filter(move |&k| self.actual.is_some() && self.hay[k]).map(|k| self.rango[k])
    }

    /// Se insertaron `largo` bytes en `pos`: lo que se escribe en un hueco (o en su borde) lo
    /// agranda.
    pub(crate) fn insertados(&mut self, pos: usize, largo: usize) {
        if self.actual.is_none() {
            return;
        }
        for k in 0..MAX_HUECOS {
            let (de, hasta) = &mut self.rango[k];
            if pos < *de {
                *de += largo;
                *hasta += largo;
            } else if pos <= *hasta {
                *hasta += largo;
            }
        }
    }

    /// Se borró [a, b).
    pub(crate) fn borrados(&mut self, a: usize, b: usize) {
        if self.actual.is_none() {
            return;
        }
        let mover = |p: usize| if p <= a { p } else if p >= b { p - (b - a) } else { a };
        for (de, hasta) in &mut self.rango {
            *de = mover(*de);
            *hasta = mover(*hasta);
        }
    }
}

/// Arma el cuerpo: saca las marcas, pone la sangría en cada línea nueva y anota los huecos
/// (relativos al comienzo). `None` si no entra en `salida`.
fn armar(cuerpo: &str, sangria: &[u8], salida: &mut [u8], h: &mut Huecos) -> Option<usize> {
    let c = cuerpo.as_bytes();
    let mut n = 0;
    let poner = |salida: &mut [u8], n: &mut usize, b: &[u8]| -> Option<()> {
        salida.get_mut(*n..*n + b.len())?.copy_from_slice(b);
        *n += b.len();
        Some(())
    };
    let mut i = 0;
    while i < c.len() {
        match (c[i], c.get(i + 1).copied()) {
            (b'$', Some(b'$')) => {
                poner(salida, &mut n, b"$")?;
                i += 2;
            }
            (b'$', Some(d @ b'0'..=b'9')) => {
                let k = (d - b'0') as usize;
                if !h.hay[k] {
                    h.hay[k] = true;
                    h.rango[k] = (n, n);
                }
                i += 2;
            }
            (b'$', Some(b'{')) if c.get(i + 2).is_some_and(u8::is_ascii_digit) && c.get(i + 3) == Some(&b':') => {
                let k = (c[i + 2] - b'0') as usize;
                let fin = c[i + 4..].iter().position(|&b| b == b'}').map(|p| i + 4 + p)?;
                let de = n;
                poner(salida, &mut n, &c[i + 4..fin])?;
                if !h.hay[k] {
                    h.hay[k] = true;
                    h.rango[k] = (de, n);
                }
                i = fin + 1;
            }
            (b'\n', _) => {
                poner(salida, &mut n, b"\n")?;
                poner(salida, &mut n, sangria)?;
                i += 1;
            }
            (b, _) => {
                poner(salida, &mut n, &[b])?;
                i += 1;
            }
        }
    }
    Some(n)
}

impl Editor<'_> {
    /// Cambia [desde, cursor) por el fragmento `f` y lleva el cursor a su primer hueco. Un paso
    /// de deshacer. `false` si no entra o es de solo lectura.
    pub fn expandir_fragmento(&mut self, desde: usize, f: &Fragmento) -> bool {
        if self.solo_lectura || desde > self.cur {
            return false;
        }
        // La sangría de la línea.
        let ini = self.inicio_linea(desde);
        let mut s = ini;
        while s < desde && (self.buf[s] == b' ' || self.buf[s] == b'\t') {
            s += 1;
        }
        let mut sangria = [0u8; 64];
        let ls = (s - ini).min(sangria.len());
        sangria[..ls].copy_from_slice(&self.buf[ini..ini + ls]);
        let mut texto = [0u8; MAX_FRAGMENTO];
        let mut h = Huecos::nuevos();
        let Some(n) = armar(f.cuerpo, &sangria[..ls], &mut texto, &mut h) else { return false };
        // Un grupo nuevo: no se junta con lo escrito antes.
        self.grupo = self.grupo.wrapping_add(1);
        let cur = self.cur;
        if !self.cambiar_rango(desde, cur, &texto[..n]) {
            return false;
        }
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        for k in 0..MAX_HUECOS {
            h.rango[k].0 += desde;
            h.rango[k].1 += desde;
        }
        if !h.hay[0] {
            h.hay[0] = true;
            h.rango[0] = (desde + n, desde + n);
        }
        // Al primer hueco numerado; si no hay, a `$0` (y termina).
        let primero = (1..MAX_HUECOS).find(|&k| h.hay[k]).unwrap_or(0);
        h.actual = Some(0);
        self.huecos = h;
        self.ir_al_hueco(primero);
        true
    }

    /// Selecciona el hueco `k`; el `$0` termina el fragmento.
    fn ir_al_hueco(&mut self, k: usize) {
        let (de, hasta) = self.huecos.rango[k];
        self.col_deseada = None;
        self.ir_a(de, false);
        self.ir_a(hasta, true);
        self.huecos.actual = if k == 0 { None } else { Some(k as u8) };
    }

    /// Tab dentro de un fragmento: va al hueco siguiente (o al anterior, con `atras`). Al pasar
    /// el último, deja el cursor en `$0` y termina. `false` si no hay fragmento en curso.
    pub fn siguiente_hueco(&mut self, atras: bool) -> bool {
        let Some(actual) = self.huecos.actual else { return false };
        let actual = actual as usize;
        // Orden de recorrido: 1, 2, …, 9 y al final 0.
        let orden = |k: usize| if k == 0 { MAX_HUECOS } else { k };
        let hay = self.huecos.hay;
        let candidatos = (0..MAX_HUECOS).filter(|&k| hay[k]);
        let siguiente = if atras {
            candidatos.filter(|&k| k != 0 && orden(k) < orden(actual)).max_by_key(|&k| orden(k))
        } else {
            candidatos.filter(|&k| orden(k) > orden(actual)).min_by_key(|&k| orden(k))
        };
        let Some(k) = siguiente.or(if atras { Some(actual).filter(|&a| a != 0) } else { None }) else {
            self.huecos.actual = None;
            return true;
        };
        self.ir_al_hueco(k);
        true
    }

    /// ¿Hay un fragmento en curso (Tab recorre sus huecos)?
    pub const fn en_fragmento(&self) -> bool {
        self.huecos.activos()
    }

    /// Termina el fragmento en curso (Escape).
    pub fn terminar_fragmento(&mut self) {
        self.huecos.actual = None;
    }

    /// El fragmento cuyo atajo es la palabra justo antes del cursor, y dónde empieza esa palabra.
    pub(crate) fn fragmento_antes_del_cursor(&self) -> Option<(usize, &'static Fragmento)> {
        let desde = self.inicio_palabra(self.cur);
        if desde == self.cur || self.cur != self.seleccion().1 || self.anc != self.cur {
            return None;
        }
        let palabra = &self.buf[desde..self.cur];
        self.lenguaje.fragmentos.iter().find(|f| f.atajo.as_bytes() == palabra).map(|f| (desde, f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lenguaje::{Fragmento, RUST};
    use crate::tests::{editor, tecla, txt};
    use rustgraph_teclado::codigo;
    use std::vec;
    extern crate std;

    const F: Fragmento = Fragmento { atajo: "si", cuerpo: "if ${1:cond} {\n    $2\n}$0", descripcion: "" };

    #[test]
    fn huecos_con_tab() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "    si");
        e.ir_a(6, false);
        assert!(e.expandir_fragmento(4, &F));
        // La sangría de la línea pasa a las líneas nuevas.
        assert_eq!(txt(&e), "    if cond {\n        \n    }");
        // El primer hueco queda seleccionado: escribir lo reemplaza.
        assert_eq!(e.texto_seleccionado(), b"cond");
        assert!(e.insertar(b"x > 0"));
        tecla(&mut e, codigo::TAB);
        assert_eq!((e.linea_cursor(), e.columna_cursor()), (2, 9));
        assert!(e.insertar(b"y();"));
        // Mayús+Tab vuelve al primero (con lo que se escribió).
        e.teclado.mayus = true;
        tecla(&mut e, codigo::TAB);
        e.teclado.mayus = false;
        assert_eq!(e.texto_seleccionado(), b"x > 0");
        tecla(&mut e, codigo::TAB);
        tecla(&mut e, codigo::TAB);
        // Al final: el cursor en $0 y el fragmento terminado.
        assert!(!e.en_fragmento());
        assert_eq!(txt(&e), "    if x > 0 {\n        y();\n    }");
        assert_eq!(e.seleccion(), (e.texto().len(), e.texto().len()));
        // Un paso de deshacer por lo expandido.
        while e.deshacer() {}
        assert_eq!(txt(&e), "    si");
    }

    #[test]
    fn tab_despues_del_atajo_y_escape() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "");
        e.poner_lenguaje(&RUST);
        assert!(e.insertar(b"fn"));
        tecla(&mut e, codigo::TAB);
        assert_eq!(txt(&e), "fn () {\n    \n}");
        assert!(e.en_fragmento());
        assert_eq!(e.columna_cursor(), 4);
        tecla(&mut e, codigo::ESC);
        assert!(!e.en_fragmento());
        // Sin atajo antes, Tab escribe un tabulador.
        let mut b2 = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b2, "");
        e.poner_lenguaje(&RUST);
        assert!(e.insertar(b"fnx"));
        tecla(&mut e, codigo::TAB);
        assert_eq!(txt(&e), "fnx\t");
    }

    #[test]
    fn signo_pesos_y_sin_lugar() {
        let mut h = Huecos::nuevos();
        let mut s = [0u8; 16];
        assert_eq!(armar("a$$b$1", b"", &mut s, &mut h), Some(3));
        assert_eq!(&s[..3], b"a$b");
        assert_eq!(h.rango[1], (3, 3));
        let mut h = Huecos::nuevos();
        let mut chico = [0u8; 4];
        assert_eq!(armar("abcdef", b"", &mut chico, &mut h), None);
        // Un fragmento que no entra en el almacén: no hace nada.
        let mut b = vec![0u8; crate::bytes_memoria(8)];
        let mut e = editor(&mut b, "si");
        e.ir_a(2, false);
        assert!(!e.expandir_fragmento(0, &F));
        assert_eq!(txt(&e), "si");
    }
}
