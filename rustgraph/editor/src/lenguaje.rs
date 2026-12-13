//! **Los lenguajes como datos.** Un [`Lenguaje`] es una tabla fija (`const`): sus comentarios,
//! cadenas, palabras clave, tipos y lo especial, más unas pocas reglas que se encienden o no. El
//! editor no sabe de ningún lenguaje: lee la tabla. Cada app da la suya (o usa una de las que
//! vienen: [`TEXTO`], [`GCODE`], [`CODIGO_W`], [`RUST`]).
//!
//! El lector recorre una línea y avisa cada tramo con su [`Clase`]; el color de cada clase sale
//! del tema (`EsquemaCodigo`). Lo que cruza líneas (un comentario de bloque, una cadena larga)
//! viaja en un [`Estado`] de una línea a la siguiente.

use rustgraph_aspecto::EsquemaCodigo;
use rustgraph_render::Rgb;

/// La clase de un tramo de texto: decide su color.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Clase {
    Normal,
    Clave,
    Tipo,
    Funcion,
    Cadena,
    Numero,
    Comentario,
    Operador,
    Especial,
}

impl Clase {
    /// El color de la clase en un esquema.
    pub const fn color(self, e: &EsquemaCodigo) -> Rgb {
        match self {
            Clase::Normal => e.normal,
            Clase::Clave => e.clave,
            Clase::Tipo => e.tipo,
            Clase::Funcion => e.funcion,
            Clase::Cadena => e.cadena,
            Clase::Numero => e.numero,
            Clase::Comentario => e.comentario,
            Clase::Operador => e.operador,
            Clase::Especial => e.especial,
        }
    }
}

/// Lo que pasa de una línea a la siguiente.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Estado {
    #[default]
    Normal,
    /// Dentro del comentario de bloque número `n` de la tabla.
    Bloque(u8),
    /// Dentro de una cadena que abrió con este byte.
    Cadena(u8),
}

/// Un fragmento: lo que se escribe al elegir el atajo. En el cuerpo, `$1`…`$9` son los huecos
/// que se recorren con Tab y `$0` es donde queda el cursor al final.
#[derive(Copy, Clone, Debug)]
pub struct Fragmento {
    pub atajo: &'static str,
    pub cuerpo: &'static str,
    pub descripcion: &'static str,
}

/// La definición de un lenguaje. Todo es dato: se puede escribir como `const` en cualquier app.
#[derive(Copy, Clone, Debug)]
pub struct Lenguaje {
    pub nombre: &'static str,
    /// Extensiones de archivo (sin el punto).
    pub extensiones: &'static [&'static str],
    /// Lo que empieza un comentario hasta el final de la línea (`//`, `;`, `#`).
    pub comentario_linea: &'static [&'static str],
    /// Comentarios de bloque: (abre, cierra).
    pub comentario_bloque: &'static [(&'static str, &'static str)],
    /// Los bytes que abren y cierran cadenas (`"`). Dentro, `\` escapa el siguiente.
    pub cadenas: &'static [u8],
    /// ¿Pueden los comentarios de bloque y las cadenas seguir en la línea siguiente?
    pub multilinea: bool,
    pub claves: &'static [&'static str],
    pub tipos: &'static [&'static str],
    pub especiales: &'static [&'static str],
    /// Las palabras se comparan sin mirar mayúsculas.
    pub sin_mayusculas: bool,
    /// Como en el G-code: cada palabra es una letra y su número, y la letra da la clase.
    pub por_letra: &'static [(u8, Clase)],
    /// Colorea los números y los signos de operación.
    pub numeros_y_signos: bool,
    /// Un nombre seguido de `(` es una función.
    pub funcion_antes_de_parentesis: bool,
    /// Un nombre seguido de `!` es especial (las macros de Rust).
    pub especial_con_admiracion: bool,
    /// Un nombre que empieza con mayúscula es un tipo.
    pub tipo_con_mayuscula: bool,
    /// `'x'` es un carácter (cadena); `'nombre` sin cerrar es especial.
    pub caracter_con_comilla: bool,
    /// Ayudas para el puntero: (palabra, explicación).
    pub ayudas: &'static [(&'static str, &'static str)],
    /// Fragmentos para completar.
    pub fragmentos: &'static [Fragmento],
}

const fn de_nombre(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

const fn de_operador(c: u8) -> bool {
    matches!(c, b'+' | b'-' | b'*' | b'/' | b'%' | b'=' | b'<' | b'>' | b'!' | b'&' | b'|' | b'^' | b'~' | b'?' | b':')
}

fn empieza(t: &[u8], i: usize, p: &str) -> bool {
    t[i..].starts_with(p.as_bytes())
}

fn buscar(t: &[u8], desde: usize, p: &str) -> Option<usize> {
    let p = p.as_bytes();
    if p.is_empty() || desde > t.len() {
        return None;
    }
    t[desde..].windows(p.len()).position(|w| w == p).map(|k| desde + k)
}

/// Junta los tramos seguidos de la misma clase antes de avisarlos.
struct Tramos<F: FnMut(usize, usize, Clase)> {
    f: F,
    pendiente: Option<(usize, usize, Clase)>,
}

impl<F: FnMut(usize, usize, Clase)> Tramos<F> {
    fn dar(&mut self, a: usize, b: usize, c: Clase) {
        if a >= b {
            return;
        }
        match self.pendiente {
            Some((pa, pb, pc)) if pc == c && pb == a => self.pendiente = Some((pa, b, c)),
            Some((pa, pb, pc)) => {
                (self.f)(pa, pb, pc);
                self.pendiente = Some((a, b, c));
            }
            None => self.pendiente = Some((a, b, c)),
        }
    }
    fn terminar(&mut self) {
        if let Some((a, b, c)) = self.pendiente.take() {
            (self.f)(a, b, c);
        }
    }
}

impl Lenguaje {
    /// ¿Hay algo que pase de una línea a otra? Si no, cada línea se lee sola.
    pub const fn cruza_lineas(&self) -> bool {
        self.multilinea && (!self.comentario_bloque.is_empty() || !self.cadenas.is_empty())
    }

    fn igual(&self, a: &[u8], b: &str) -> bool {
        if self.sin_mayusculas { a.eq_ignore_ascii_case(b.as_bytes()) } else { a == b.as_bytes() }
    }

    fn esta(&self, lista: &[&str], palabra: &[u8]) -> bool {
        lista.iter().any(|w| self.igual(palabra, w))
    }

    /// La explicación de una palabra, si el lenguaje la tiene.
    pub fn ayuda(&self, palabra: &[u8]) -> Option<&'static str> {
        self.ayudas.iter().find(|(w, _)| self.igual(palabra, w)).map(|(_, a)| *a)
    }

    /// Lee la línea `t` (sin el salto) empezando en el estado `e`. Avisa cada tramo (de, hasta,
    /// clase), en orden y sin huecos, y devuelve el estado para la línea siguiente.
    pub fn leer_linea(&self, t: &[u8], e: Estado, f: impl FnMut(usize, usize, Clase)) -> Estado {
        let mut tr = Tramos { f, pendiente: None };
        let fin = self.leer(t, e, &mut tr);
        tr.terminar();
        if self.multilinea { fin } else { Estado::Normal }
    }

    fn leer<F: FnMut(usize, usize, Clase)>(&self, t: &[u8], mut e: Estado, tr: &mut Tramos<F>) -> Estado {
        let n = t.len();
        let mut i = 0;
        while i < n {
            match e {
                Estado::Bloque(k) => {
                    let cierra = self.comentario_bloque[k as usize].1;
                    match buscar(t, i, cierra) {
                        Some(j) => {
                            tr.dar(i, j + cierra.len(), Clase::Comentario);
                            i = j + cierra.len();
                            e = Estado::Normal;
                        }
                        None => {
                            tr.dar(i, n, Clase::Comentario);
                            return e;
                        }
                    }
                }
                Estado::Cadena(d) => {
                    let mut j = i;
                    while j < n && t[j] != d {
                        j += if t[j] == b'\\' { 2 } else { 1 };
                    }
                    if j < n {
                        tr.dar(i, j + 1, Clase::Cadena);
                        i = j + 1;
                        e = Estado::Normal;
                    } else {
                        tr.dar(i, n, Clase::Cadena);
                        return e;
                    }
                }
                Estado::Normal => {
                    if self.comentario_linea.iter().any(|p| empieza(t, i, p)) {
                        tr.dar(i, n, Clase::Comentario);
                        return e;
                    }
                    if let Some(k) = self.comentario_bloque.iter().position(|(a, _)| empieza(t, i, a)) {
                        let abre = self.comentario_bloque[k].0.len();
                        tr.dar(i, i + abre, Clase::Comentario);
                        i += abre;
                        e = Estado::Bloque(k as u8);
                        continue;
                    }
                    let c = t[i];
                    if self.cadenas.contains(&c) {
                        tr.dar(i, i + 1, Clase::Cadena);
                        i += 1;
                        e = Estado::Cadena(c);
                        continue;
                    }
                    i = self.leer_palabra(t, i, tr);
                }
            }
        }
        e
    }

    /// Una palabra (o un signo) desde `i`, fuera de comentarios y cadenas. Devuelve dónde sigue.
    fn leer_palabra<F: FnMut(usize, usize, Clase)>(&self, t: &[u8], i: usize, tr: &mut Tramos<F>) -> usize {
        let n = t.len();
        let c = t[i];
        if !self.por_letra.is_empty() && c.is_ascii_alphabetic() {
            // G-code: la letra y su número.
            let clase = self.por_letra.iter().find(|(l, _)| l.eq_ignore_ascii_case(&c)).map_or(Clase::Normal, |(_, k)| *k);
            let mut j = i + 1;
            while j < n && matches!(t[j], b'0'..=b'9' | b'.' | b'-' | b'+' | b' ') {
                // Un blanco entre la letra y el número también es de la palabra («G 1»), pero
                // no después del número.
                if t[j] == b' ' && t[i + 1..j].iter().any(|d| d.is_ascii_digit()) {
                    break;
                }
                j += 1;
            }
            while j > i + 1 && t[j - 1] == b' ' {
                j -= 1;
            }
            tr.dar(i, j, clase);
            return j;
        }
        if self.caracter_con_comilla && c == b'\'' {
            // 'x', '\n' o '\u{..}': un carácter. Si no cierra, es una etiqueta ('a).
            let cierre = if i + 1 < n && t[i + 1] == b'\\' {
                t[i + 2..].iter().position(|&b| b == b'\'').map(|k| i + 2 + k)
            } else {
                let largo = t.get(i + 1).map_or(1, |&b| utf8_largo(b));
                Some(i + 1 + largo).filter(|&j| j < n && t[j] == b'\'')
            };
            if let Some(j) = cierre {
                tr.dar(i, j + 1, Clase::Cadena);
                return j + 1;
            }
            let mut j = i + 1;
            while j < n && de_nombre(t[j]) {
                j += 1;
            }
            tr.dar(i, j, Clase::Especial);
            return j;
        }
        if !self.numeros_y_signos {
            // Solo palabras: los números y los signos quedan normales.
            if de_nombre(c) || c.is_ascii_digit() {
                let mut j = i + 1;
                while j < n && de_nombre(t[j]) {
                    j += 1;
                }
                let palabra = &t[i..j];
                let clase = if self.esta(self.claves, palabra) {
                    Clase::Clave
                } else if self.esta(self.tipos, palabra) {
                    Clase::Tipo
                } else if self.esta(self.especiales, palabra) {
                    Clase::Especial
                } else {
                    Clase::Normal
                };
                tr.dar(i, j, clase);
                return j;
            }
            let j = (i + utf8_largo(c)).min(n);
            tr.dar(i, j, Clase::Normal);
            return j;
        }
        if c.is_ascii_digit() || (c == b'.' && t.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            let mut j = i + 1;
            while j < n && (t[j].is_ascii_alphanumeric() || t[j] == b'_' || (t[j] == b'.' && t.get(j + 1).is_some_and(u8::is_ascii_digit))) {
                j += 1;
            }
            tr.dar(i, j, Clase::Numero);
            return j;
        }
        if de_nombre(c) {
            let mut j = i + 1;
            while j < n && de_nombre(t[j]) {
                j += 1;
            }
            let palabra = &t[i..j];
            let siguiente = t[j..].iter().find(|&&b| b != b' ').copied();
            let clase = if self.esta(self.claves, palabra) {
                Clase::Clave
            } else if self.esta(self.tipos, palabra) {
                Clase::Tipo
            } else if self.esta(self.especiales, palabra) {
                Clase::Especial
            } else if self.especial_con_admiracion && t.get(j) == Some(&b'!') {
                tr.dar(i, j + 1, Clase::Especial);
                return j + 1;
            } else if self.funcion_antes_de_parentesis && siguiente == Some(b'(') {
                Clase::Funcion
            } else if self.tipo_con_mayuscula && c.is_ascii_uppercase() {
                Clase::Tipo
            } else {
                Clase::Normal
            };
            tr.dar(i, j, clase);
            return j;
        }
        if de_operador(c) {
            let mut j = i + 1;
            while j < n && de_operador(t[j]) && !self.comentario_linea.iter().any(|p| empieza(t, j, p)) && !self.comentario_bloque.iter().any(|(a, _)| empieza(t, j, a)) {
                j += 1;
            }
            tr.dar(i, j, Clase::Operador);
            return j;
        }
        // Blancos y signos sueltos (un carácter UTF-8 entero).
        let j = (i + utf8_largo(c)).min(n);
        tr.dar(i, j, Clase::Normal);
        j
    }
}

/// Bytes del carácter UTF-8 que empieza con `b`.
const fn utf8_largo(b: u8) -> usize {
    match b {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}

/// Busca el lenguaje de un archivo por su extensión.
pub fn por_extension<'l>(ruta: &str, lista: &[&'l Lenguaje]) -> Option<&'l Lenguaje> {
    let ext = ruta.rsplit_once('.').map(|(_, e)| e)?;
    lista.iter().copied().find(|l| l.extensiones.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

// ── Los lenguajes que vienen con la librería ────────────────────────

const NADA: Lenguaje = Lenguaje {
    nombre: "",
    extensiones: &[],
    comentario_linea: &[],
    comentario_bloque: &[],
    cadenas: &[],
    multilinea: false,
    claves: &[],
    tipos: &[],
    especiales: &[],
    sin_mayusculas: false,
    por_letra: &[],
    numeros_y_signos: false,
    funcion_antes_de_parentesis: false,
    especial_con_admiracion: false,
    tipo_con_mayuscula: false,
    caracter_con_comilla: false,
    ayudas: &[],
    fragmentos: &[],
};

/// Texto sin colores.
pub const TEXTO: Lenguaje = Lenguaje { nombre: "Texto", extensiones: &["txt"], ..NADA };

/// TOML (como `Cargo.toml`): `#` comenta; textos entre comillas; números, `true` y `false`; los
/// nombres de Cargo (secciones y claves habituales) como especiales.
pub const TOML: Lenguaje = Lenguaje {
    nombre: "TOML",
    extensiones: &["toml"],
    comentario_linea: &["#"],
    cadenas: b"\"'",
    claves: &["true", "false"],
    especiales: &[
        "package", "dependencies", "dev-dependencies", "build-dependencies", "workspace", "features", "lib", "bin", "profile",
        "release", "dev", "name", "version", "edition", "authors", "license", "description", "path", "members", "resolver",
        "default", "optional", "default-features", "panic", "opt-level", "debug", "lto", "test", "bench", "env", "build",
    ],
    numeros_y_signos: true,
    ..NADA
};

/// G-code: cada palabra es una letra y su número; `(…)` y `;` son comentarios.
pub const GCODE: Lenguaje = Lenguaje {
    nombre: "G-code",
    extensiones: &["nc", "ngc", "gcode", "tap", "cnc"],
    comentario_linea: &[";"],
    comentario_bloque: &[("(", ")")],
    sin_mayusculas: true,
    por_letra: &[
        (b'G', Clase::Clave),
        (b'M', Clase::Especial),
        (b'F', Clase::Tipo),
        (b'S', Clase::Tipo),
        (b'T', Clase::Tipo),
        (b'N', Clase::Comentario),
    ],
    ayudas: &[
        ("G0", "Movimiento rápido (sin cortar)"),
        ("G00", "Movimiento rápido (sin cortar)"),
        ("G1", "Movimiento lineal al avance F"),
        ("G01", "Movimiento lineal al avance F"),
        ("G2", "Arco en sentido horario"),
        ("G02", "Arco en sentido horario"),
        ("G3", "Arco en sentido antihorario"),
        ("G03", "Arco en sentido antihorario"),
        ("G4", "Pausa (P: segundos)"),
        ("G17", "Plano XY"),
        ("G18", "Plano XZ"),
        ("G19", "Plano YZ"),
        ("G20", "Unidades en pulgadas"),
        ("G21", "Unidades en milímetros"),
        ("G28", "Volver al origen de máquina"),
        ("G40", "Sin compensación de radio"),
        ("G41", "Compensación de radio a la izquierda"),
        ("G42", "Compensación de radio a la derecha"),
        ("G43", "Compensación de largo de herramienta"),
        ("G54", "Sistema de coordenadas de pieza 1"),
        ("G80", "Fin del ciclo fijo"),
        ("G81", "Ciclo de taladrado"),
        ("G83", "Ciclo de taladrado con picoteo"),
        ("G90", "Coordenadas absolutas"),
        ("G91", "Coordenadas incrementales"),
        ("M0", "Parada del programa"),
        ("M00", "Parada del programa"),
        ("M1", "Parada opcional"),
        ("M2", "Fin del programa"),
        ("M3", "Husillo en sentido horario"),
        ("M03", "Husillo en sentido horario"),
        ("M4", "Husillo en sentido antihorario"),
        ("M5", "Husillo detenido"),
        ("M05", "Husillo detenido"),
        ("M6", "Cambio de herramienta"),
        ("M06", "Cambio de herramienta"),
        ("M8", "Refrigerante encendido"),
        ("M9", "Refrigerante apagado"),
        ("M30", "Fin del programa y vuelta al principio"),
    ],
    fragmentos: &[
        Fragmento { atajo: "inicio", cuerpo: "G21 G90 G17\nG54\nT$1 M6\nS$2 M3\n$0", descripcion: "Encabezado: mm, absolutas, herramienta y husillo" },
        Fragmento { atajo: "fin", cuerpo: "M5\nG28\nM30\n$0", descripcion: "Final: husillo detenido, al origen y fin" },
        Fragmento { atajo: "taladro", cuerpo: "G81 X$1 Y$2 Z$3 R$4 F$5\nG80\n$0", descripcion: "Ciclo de taladrado" },
    ],
    ..NADA
};

/// El código W (el cubo en texto): una orden por línea, `#` comenta.
pub const CODIGO_W: Lenguaje = Lenguaje {
    nombre: "Código W",
    extensiones: &["cw"],
    comentario_linea: &["#"],
    cadenas: b"\"",
    numeros_y_signos: true,
    claves: &[
        "CW", "BLOQUE", "MAYA", "CARA", "CAPA", "PROF", "P", "R", "A", "T", "C", "AGUJERO", "H", "V", "DH", "DV", "D", "RADIO",
        "IGUAL", "FIJO", "HERRAMIENTA", "COMPENSA", "GIRO", "AVANCE", "CAMBIO", "PARALELO", "PERP", "TANG", "SIMETRICO", "MEDIO",
        "ANGULO",
    ],
    especiales: &[
        "abajo", "izquierda", "frente", "derecha", "fondo", "arriba", "contorno", "vaciado", "perforado", "grabado", "no", "automatico",
        "manual",
    ],
    ayudas: &[
        ("BLOQUE", "Los lados de la pieza (mm): BLOQUE largo ancho alto"),
        ("MAYA", "El desplegado y la celda: MAYA desplegado celda"),
        ("CARA", "Lo que sigue va en esta cara: abajo, izquierda, frente, derecha, fondo o arriba"),
        ("CAPA", "La operación de lo que sigue: contorno, vaciado, perforado o grabado"),
        ("PROF", "Profundidad hacia adentro (mm) de lo que sigue"),
        ("P", "Un punto con nombre: P nombre x y"),
        ("R", "Recta: R a b"),
        ("A", "Arco antihorario: A centro desde hasta"),
        ("C", "Círculo: C centro radio"),
        ("T", "Texto: T punto alto \"texto\""),
        ("AGUJERO", "Un agujero en el punto, a la profundidad vigente"),
        ("FIJO", "El punto queda anclado"),
        ("HERRAMIENTA", "La herramienta del setup del taller para las capas que siguen"),
    ],
    fragmentos: &[
        Fragmento { atajo: "pieza", cuerpo: "CW 1\nBLOQUE $1 $2 $3\nCARA arriba\nCAPA contorno\nPROF $4\n$0", descripcion: "Una pieza nueva" },
        Fragmento { atajo: "agujero", cuerpo: "P $1 $2 $3\nAGUJERO $1\n$0", descripcion: "Un punto y su agujero" },
    ],
    ..NADA
};

/// Rust.
pub const RUST: Lenguaje = Lenguaje {
    nombre: "Rust",
    extensiones: &["rs"],
    comentario_linea: &["//"],
    comentario_bloque: &[("/*", "*/")],
    cadenas: b"\"",
    multilinea: true,
    numeros_y_signos: true,
    claves: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl",
        "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true",
        "type", "unsafe", "use", "where", "while",
    ],
    tipos: &[
        "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64", "Self",
    ],
    funcion_antes_de_parentesis: true,
    especial_con_admiracion: true,
    tipo_con_mayuscula: true,
    caracter_con_comilla: true,
    ayudas: &[
        ("fn", "Define una función"),
        ("let", "Declara una variable (inmutable salvo con mut)"),
        ("mut", "Se puede cambiar"),
        ("match", "Elige según la forma del valor"),
        ("impl", "Implementa métodos o un rasgo para un tipo"),
        ("unsafe", "Código que el compilador no puede comprobar: va con su comentario SAFETY"),
    ],
    fragmentos: &[
        Fragmento { atajo: "fn", cuerpo: "fn $1($2) {\n    $0\n}", descripcion: "Una función" },
        Fragmento { atajo: "test", cuerpo: "#[test]\nfn $1() {\n    $0\n}", descripcion: "Una prueba" },
        Fragmento { atajo: "match", cuerpo: "match $1 {\n    $2 => $0,\n}", descripcion: "Un match" },
    ],
    ..NADA
};

/// Los lenguajes que vienen con la librería.
pub const TODOS: [&Lenguaje; 4] = [&TEXTO, &GCODE, &CODIGO_W, &RUST];

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    extern crate std;

    fn tramos(l: &Lenguaje, t: &str, e: Estado) -> (Vec<(std::string::String, Clase)>, Estado) {
        let mut v = Vec::new();
        let b = t.as_bytes();
        let mut fin_anterior = 0;
        let e2 = l.leer_linea(b, e, |a, z, c| {
            assert_eq!(a, fin_anterior, "hueco o tramos desordenados en {t:?}");
            fin_anterior = z;
            v.push((std::string::String::from(&t[a..z]), c));
        });
        assert_eq!(fin_anterior, b.len(), "no cubrió la línea {t:?}");
        (v, e2)
    }

    fn clase_de(v: &[(std::string::String, Clase)], s: &str) -> Clase {
        v.iter().find(|(t, _)| t.contains(s)).unwrap_or_else(|| panic!("no está {s:?} en {v:?}")).1
    }

    #[test]
    fn gcode_por_letra() {
        let (v, e) = tramos(&GCODE, "N10 G1 X10.5 Y-2 F600 M3 S12000 (corte) ; fin", Estado::Normal);
        assert_eq!(e, Estado::Normal);
        assert_eq!(clase_de(&v, "N10"), Clase::Comentario);
        assert_eq!(clase_de(&v, "G1"), Clase::Clave);
        assert_eq!(clase_de(&v, "X10.5"), Clase::Normal);
        assert_eq!(clase_de(&v, "F600"), Clase::Tipo);
        assert_eq!(clase_de(&v, "M3"), Clase::Especial);
        assert_eq!(clase_de(&v, "(corte)"), Clase::Comentario);
        assert_eq!(clase_de(&v, "; fin"), Clase::Comentario);
        // Minúsculas también; un paréntesis sin cerrar no pasa a la línea siguiente.
        let (v, e) = tramos(&GCODE, "g0 x1 (sin cerrar", Estado::Normal);
        assert_eq!(clase_de(&v, "g0"), Clase::Clave);
        assert_eq!(e, Estado::Normal);
        assert_eq!(GCODE.ayuda(b"g1"), Some("Movimiento lineal al avance F"));
    }

    #[test]
    fn rust_palabras_cadenas_y_bloques() {
        let (v, e) = tramos(&RUST, "pub fn sumar(a: u32) -> Self { println!(\"x\\\"y\"); 'a: loop { let c = 'z'; } } // fin", Estado::Normal);
        assert_eq!(e, Estado::Normal);
        assert_eq!(clase_de(&v, "pub"), Clase::Clave);
        assert_eq!(clase_de(&v, "sumar"), Clase::Funcion);
        assert_eq!(clase_de(&v, "u32"), Clase::Tipo);
        assert_eq!(clase_de(&v, "Self"), Clase::Tipo);
        assert_eq!(clase_de(&v, "println!"), Clase::Especial);
        assert_eq!(clase_de(&v, "\"x\\\"y\""), Clase::Cadena);
        assert_eq!(clase_de(&v, "'a"), Clase::Especial);
        assert_eq!(clase_de(&v, "'z'"), Clase::Cadena);
        assert_eq!(clase_de(&v, "->"), Clase::Operador);
        assert_eq!(clase_de(&v, "// fin"), Clase::Comentario);
        // Un comentario de bloque que sigue en la línea siguiente.
        let (v, e) = tramos(&RUST, "let x = 1; /* empieza", Estado::Normal);
        assert_eq!(clase_de(&v, "1"), Clase::Numero);
        assert_eq!(e, Estado::Bloque(0));
        let (v, e) = tramos(&RUST, "sigue */ fn f()", e);
        assert_eq!(clase_de(&v, "sigue */"), Clase::Comentario);
        assert_eq!(clase_de(&v, "fn"), Clase::Clave);
        assert_eq!(e, Estado::Normal);
        // Y una cadena larga.
        let (_, e) = tramos(&RUST, "let s = \"una", Estado::Normal);
        assert_eq!(e, Estado::Cadena(b'"'));
        let (v, e) = tramos(&RUST, "dos\" + 1", e);
        assert_eq!(clase_de(&v, "dos\""), Clase::Cadena);
        assert_eq!(e, Estado::Normal);
    }

    #[test]
    fn codigo_w_y_por_extension() {
        let (v, _) = tramos(&CODIGO_W, "CARA arriba   # la cara de arriba", Estado::Normal);
        assert_eq!(clase_de(&v, "CARA"), Clase::Clave);
        assert_eq!(clase_de(&v, "arriba"), Clase::Especial);
        assert_eq!(clase_de(&v, "# la"), Clase::Comentario);
        let (v, _) = tramos(&CODIGO_W, "T t 20 \"ROBLE\"", Estado::Normal);
        assert_eq!(clase_de(&v, "ROBLE"), Clase::Cadena);
        assert_eq!(clase_de(&v, "20"), Clase::Numero);
        assert_eq!(por_extension("pieza.CW", &TODOS).map(|l| l.nombre), Some("Código W"));
        assert_eq!(por_extension("main.rs", &TODOS).map(|l| l.nombre), Some("Rust"));
        assert_eq!(por_extension("programa.nc", &TODOS).map(|l| l.nombre), Some("G-code"));
        assert!(por_extension("sin_extension", &TODOS).is_none());
        // Texto: todo normal, en un tramo.
        let (v, _) = tramos(&TEXTO, "fn \"hola\" // no", Estado::Normal);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, Clase::Normal);
    }

    #[test]
    fn utf8_no_se_corta() {
        let (v, _) = tramos(&RUST, "let año = «ñ» + 'é';", Estado::Normal);
        for (t, _) in &v {
            assert!(!t.is_empty());
        }
        assert_eq!(clase_de(&v, "año"), Clase::Normal);
        assert_eq!(clase_de(&v, "'é'"), Clase::Cadena);
    }
}
