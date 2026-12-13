//! **El índice del proyecto** para completar «a la LINCAT»: lo público de cada `.rs` (funciones,
//! constantes, estructuras, enumeraciones, rasgos, módulos) con la primera línea de su
//! documentación. Así, al escribir `RESAL` aparece `RESALTADO = 4 · Resaltado al pasar o
//! apretar.`, sacado de la tabla de ids misma: nunca queda desactualizado.
//!
//! Además, los **avisos de la norma** ([`AVISOS`]): al escribir `Vec`, `f64` o `format` aparece
//! en rojo por qué no va y qué usar en su lugar.
//!
//! La memoria la da `main` ([`MAX_ENTRADAS`] entradas y [`BYTES_INDICE`] bytes de textos); al
//! llegar al tope se dice ([`Indice::cortado`]).

use kernel::{self as k, TipoEntrada, RUTA_MAX};
use rustgraph_editor::{lenguaje, FuenteCompletar, Fragmento, Lenguaje};

/// Cuántas palabras entran en el índice.
pub const MAX_ENTRADAS: usize = 16 * 1024;
/// Los bytes para los nombres y las explicaciones.
pub const BYTES_INDICE: usize = 2 << 20;
/// La explicación más larga que se guarda (bytes).
const MAX_EXPLICACION: usize = 110;

/// Cuántos archivos se leen como mucho (por si la carpeta no es un proyecto).
pub const MAX_ARCHIVOS_INDICE: usize = 4096;
/// Hasta qué profundidad se baja en las carpetas.
pub const MAX_PROFUNDIDAD: usize = 12;
/// Las entradas que se miran por carpeta.
const ENTRADAS_CARPETA: usize = 512;

/// Rust con los fragmentos de LINCAT: lo que se escribe siempre igual bajo la norma.
pub const RUST_LINCAT: Lenguaje = Lenguaje {
    fragmentos: &[
        Fragmento { atajo: "fn", cuerpo: "fn $1($2) {\n    $0\n}", descripcion: "Una función" },
        Fragmento { atajo: "test", cuerpo: "#[test]\nfn $1() {\n    $0\n}", descripcion: "Una prueba" },
        Fragmento { atajo: "match", cuerpo: "match $1 {\n    $2 => $0,\n}", descripcion: "Un match" },
        Fragmento {
            atajo: "tope",
            cuerpo: "/// ${1:El máximo de ...}\npub const ${2:MAX_}: usize = ${3:64};\n$0",
            descripcion: "El máximo de una pieza, en una constante",
        },
        Fragmento { atajo: "lleno", cuerpo: "if self.n == ${1:MAX} {\n    return Err(${2:Lleno});\n}\n$0", descripcion: "Al llegar al tope, decirlo" },
        Fragmento {
            atajo: "fijo",
            cuerpo: "/// $1\npub struct ${2:Nombre} {\n    datos: [${3:u8}; ${4:MAX}],\n    n: usize,\n}\n$0",
            descripcion: "Una lista fija con su largo (sin alloc)",
        },
        Fragmento {
            atajo: "reserva",
            cuerpo: "/// Los bytes que necesita (los pide `main` con mmap).\npub const fn bytes_memoria(${1:ancho}: usize) -> usize {\n    $0\n}",
            descripcion: "Lo grande lo da quien llama",
        },
        Fragmento {
            atajo: "prueba",
            cuerpo: "#[cfg(test)]\nmod tests {\n    extern crate std;\n    use super::*;\n\n    #[test]\n    fn $1() {\n        $0\n    }\n}",
            descripcion: "El módulo de pruebas (ahí sí hay std)",
        },
        Fragmento {
            atajo: "binario",
            cuerpo: "#![no_std]\n#![no_main]\n\nuse rt::entry;\n\nentry!(run);\n\nfn run() -> i32 {\n    $0\n    0\n}",
            descripcion: "Un programa sin libc",
        },
    ],
    ..lenguaje::RUST
};

/// Una palabra del índice: dónde están su nombre y su explicación en el banco.
#[derive(Copy, Clone, Debug, Default)]
pub struct Entrada {
    nombre: u32,
    n_nombre: u8,
    explicacion: u32,
    n_explicacion: u8,
}

/// Lo que la norma no permite, con por qué y qué usar (fuera de las pruebas).
pub const AVISOS: &[(&str, &str)] = &[
    ("Vec", "sin alloc: un arreglo fijo con su máximo en una constante, o &mut [T] que da main"),
    ("vec", "sin alloc: un arreglo fijo [T; N]"),
    ("Box", "sin alloc: se referencia por número (u8, u16), no con Box ni punteros"),
    ("String", "sin alloc: un arreglo [u8; N] con su largo, o un &str prestado"),
    ("format", "sin alloc: core::fmt::Write sobre un arreglo fijo"),
    ("to_string", "sin alloc: core::fmt::Write sobre un arreglo fijo"),
    ("to_vec", "sin alloc: copiar a un arreglo fijo (copy_from_slice)"),
    ("HashMap", "sin alloc: una tabla fija con su máximo (como Ring<T, N> o Arbol<N>)"),
    ("BTreeMap", "sin alloc: una tabla fija con su máximo, ordenada a mano"),
    ("Rc", "se referencia por número (u8, u16), no con punteros compartidos"),
    ("Arc", "se referencia por número (u8, u16), no con punteros compartidos"),
    ("alloc", "sin alloc fuera de las pruebas (nm | grep __rust_alloc debe dar vacío)"),
    ("f32", "todo Q64.64 (motor::q64): el mismo resultado bit a bit en cualquier máquina"),
    ("f64", "todo Q64.64 (motor::q64): el mismo resultado bit a bit en cualquier máquina"),
    ("libc", "sin libc: syscalls directos (kernel::)"),
    ("std", "fuera de las pruebas, #![no_std]: core y kernel::"),
];

pub struct Indice {
    entradas: &'static mut [Entrada],
    banco: &'static mut [u8],
    n: usize,
    n_banco: usize,
    /// Cuántos archivos se leyeron.
    pub archivos: usize,
    /// Algo no entró (palabras, textos o archivos demasiado grandes).
    pub cortado: bool,
}

/// Lo que es una palabra (va al principio de la explicación).
fn clase(palabra: &[u8]) -> Option<&'static str> {
    Some(match palabra {
        b"fn" => "fn",
        b"const" => "const",
        b"static" => "static",
        b"struct" => "struct",
        b"enum" => "enum",
        b"trait" => "trait",
        b"mod" => "mod",
        b"type" => "type",
        _ => return None,
    })
}

fn es_de_nombre(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

impl Indice {
    pub fn nuevo(entradas: &'static mut [Entrada], banco: &'static mut [u8]) -> Indice {
        Indice { entradas, banco, n: 0, n_banco: 0, archivos: 0, cortado: false }
    }

    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_banco = 0;
        self.archivos = 0;
        self.cortado = false;
    }

    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// Guarda una palabra con su explicación (armada de partes). `false` si no entra.
    fn guardar(&mut self, nombre: &[u8], partes: &[&[u8]]) -> bool {
        let largo_expl: usize = partes.iter().map(|p| p.len()).sum::<usize>().min(MAX_EXPLICACION);
        if self.n == self.entradas.len() || nombre.len() > 64 || self.n_banco + nombre.len() + largo_expl > self.banco.len() {
            self.cortado = true;
            return false;
        }
        let ini = self.n_banco;
        self.banco[ini..ini + nombre.len()].copy_from_slice(nombre);
        let mut k = ini + nombre.len();
        let fin = k + largo_expl;
        for p in partes {
            let m = p.len().min(fin - k);
            self.banco[k..k + m].copy_from_slice(&p[..m]);
            k += m;
        }
        // Cortada en un límite de carácter.
        let mut fin = k;
        while fin > ini + nombre.len() && core::str::from_utf8(&self.banco[ini + nombre.len()..fin]).is_err() {
            fin -= 1;
        }
        self.entradas[self.n] = Entrada { nombre: ini as u32, n_nombre: nombre.len() as u8, explicacion: (ini + nombre.len()) as u32, n_explicacion: (fin - ini - nombre.len()) as u8 };
        self.n += 1;
        self.n_banco = fin;
        true
    }

    /// Anota lo público de un archivo de Rust (su texto).
    pub fn anotar(&mut self, texto: &[u8]) {
        self.archivos += 1;
        let mut doc: &[u8] = &[];
        let mut en_doc = false;
        for linea in texto.split(|&c| c == b'\n') {
            let l = linea.trim_ascii();
            if let Some(d) = l.strip_prefix(b"///") {
                // La primera línea de la documentación.
                if !en_doc {
                    doc = d.trim_ascii();
                    en_doc = true;
                }
                continue;
            }
            if l.starts_with(b"#[") {
                continue; // los atributos no cortan la documentación
            }
            let antes = core::mem::take(&mut doc);
            en_doc = false;
            let Some(mut resto) = l.strip_prefix(b"pub ") else { continue };
            for previo in [&b"const unsafe "[..], b"unsafe ", b"const fn "] {
                if resto.starts_with(previo) {
                    resto = if previo == b"const fn " { &resto[6..] } else { &resto[previo.len()..] };
                }
            }
            let Some(esp) = resto.iter().position(|&c| c == b' ') else { continue };
            let Some(clase) = clase(&resto[..esp]) else { continue };
            let resto = &resto[esp + 1..];
            let fin = resto.iter().position(|&c| !es_de_nombre(c)).unwrap_or(resto.len());
            let nombre = &resto[..fin];
            if nombre.is_empty() || nombre[0].is_ascii_digit() {
                continue;
            }
            // Las constantes, con su valor (así se ven los ids de la tabla).
            let valor = if clase == "const" || clase == "static" {
                resto.iter().position(|&c| c == b'=').map_or(&b""[..], |i| {
                    let v = &resto[i + 1..];
                    let v = &v[..v.iter().position(|&c| c == b';').unwrap_or(v.len())];
                    let v = v.trim_ascii();
                    if v.len() <= 28 { v } else { b"" }
                })
            } else {
                b""
            };
            let sep: &[u8] = if antes.is_empty() { b"" } else { b" \xC2\xB7 " }; // « · »
            let ok = if !valor.is_empty() {
                self.guardar(nombre, &[b"= ", valor, sep, antes])
            } else {
                self.guardar(nombre, &[clase.as_bytes(), sep, antes])
            };
            if !ok {
                return;
            }
        }
    }

    /// Recorre la carpeta del proyecto y anota cada `.rs` (lo leen en `lectura`). Se saltean
    /// las carpetas ocultas, `target` y lo que `ignorado(ruta relativa)` diga.
    pub fn anotar_carpeta(&mut self, raiz: &[u8], lectura: &mut [u8], ignorado: &mut dyn FnMut(&[u8]) -> bool) {
        self.vaciar();
        let mut ruta = [0u8; RUTA_MAX];
        let raiz = raiz.strip_suffix(b"/").unwrap_or(raiz);
        if raiz.len() + 1 >= RUTA_MAX {
            return;
        }
        ruta[..raiz.len()].copy_from_slice(raiz);
        self.anotar_en(&mut ruta, raiz.len(), raiz.len() + 1, 0, lectura, ignorado);
    }

    fn anotar_en(&mut self, ruta: &mut [u8; RUTA_MAX], largo: usize, rel: usize, prof: usize, lectura: &mut [u8], ignorado: &mut dyn FnMut(&[u8]) -> bool) {
        let mut banco = [0u8; 8192];
        let mut entradas = [(0u16, 0u8, false); ENTRADAS_CARPETA];
        let (mut n, mut usados) = (0usize, 0usize);
        let mut de_mas = false;
        ruta[largo] = 0;
        let r = k::listar_carpeta(&ruta[..=largo], |nombre, tipo| {
            let carpeta = tipo == TipoEntrada::Carpeta;
            if nombre.first() == Some(&b'.') || (carpeta && nombre == b"target") || (!carpeta && !nombre.ends_with(b".rs")) || nombre.len() > 255 {
                return;
            }
            if n == ENTRADAS_CARPETA || usados + nombre.len() > banco.len() {
                de_mas = true;
                return;
            }
            banco[usados..usados + nombre.len()].copy_from_slice(nombre);
            entradas[n] = (usados as u16, nombre.len() as u8, carpeta);
            usados += nombre.len();
            n += 1;
        });
        self.cortado |= de_mas;
        if r.is_err() {
            return;
        }
        // Los archivos primero, por nombre (el mismo orden en cada máquina).
        let lista = &mut entradas[..n];
        let nombre = |e: &(u16, u8, bool)| &banco[e.0 as usize..e.0 as usize + e.1 as usize];
        lista.sort_unstable_by(|a, b| a.2.cmp(&b.2).then_with(|| nombre(a).cmp(nombre(b))));
        for e in lista.iter() {
            let nom = nombre(e);
            let fin = largo + 1 + nom.len();
            if fin + 1 >= RUTA_MAX {
                self.cortado = true;
                continue;
            }
            ruta[largo] = b'/';
            ruta[largo + 1..fin].copy_from_slice(nom);
            ruta[fin] = 0;
            if ignorado(&ruta[rel.min(fin)..fin]) {
                continue;
            }
            if e.2 {
                if prof + 1 < MAX_PROFUNDIDAD {
                    self.anotar_en(ruta, fin, rel, prof + 1, lectura, ignorado);
                } else {
                    self.cortado = true;
                }
            } else if self.archivos == MAX_ARCHIVOS_INDICE {
                self.cortado = true;
                return;
            } else {
                match k::leer_archivo(&ruta[..=fin], lectura) {
                    Ok(m) => self.anotar(&lectura[..m]),
                    Err(_) => self.cortado = true,
                }
            }
        }
    }

    fn nombre(&self, e: &Entrada) -> &[u8] {
        &self.banco[e.nombre as usize..e.nombre as usize + e.n_nombre as usize]
    }

    fn explicacion(&self, e: &Entrada) -> &str {
        core::str::from_utf8(&self.banco[e.explicacion as usize..e.explicacion as usize + e.n_explicacion as usize]).unwrap_or("")
    }
}

/// Lo que se le presta al editor al completar: el índice y, fuera de las pruebas, los avisos.
pub struct FuenteLincat<'a> {
    pub indice: &'a Indice,
    /// Las palabras del índice (solo en los `.rs`).
    pub palabras: bool,
    pub avisos: bool,
}

impl FuenteCompletar for FuenteLincat<'_> {
    fn recorrer(&self, pre: &[u8], f: &mut dyn FnMut(&str, &str, bool)) {
        let Some(&primera) = pre.first() else { return };
        if self.avisos {
            for &(w, e) in AVISOS {
                if w.len() >= pre.len() && w.as_bytes()[..pre.len()].eq_ignore_ascii_case(pre) {
                    f(w, e, true);
                }
            }
        }
        // Solo las que empiezan con la misma letra (el editor elige las mejores).
        let n = if self.palabras { self.indice.n } else { 0 };
        for e in &self.indice.entradas[..n] {
            let n = self.indice.nombre(e);
            if n[0].eq_ignore_ascii_case(&primera) {
                if let Ok(w) = core::str::from_utf8(n) {
                    f(w, self.indice.explicacion(e), false);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn indice() -> Indice {
        Indice::nuevo(Vec::leak(vec![Entrada::default(); 64]), Vec::leak(vec![0u8; 4096]))
    }

    fn todas(i: &Indice, pre: &str, avisos: bool) -> Vec<(std::string::String, std::string::String, bool)> {
        let mut v = Vec::new();
        FuenteLincat { indice: i, palabras: true, avisos }.recorrer(pre.as_bytes(), &mut |w, e, a| v.push((w.into(), e.into(), a)));
        v
    }

    #[test]
    fn anota_lo_publico_con_su_documentacion() {
        let mut i = indice();
        i.anotar(
            b"pub mod id {
    /// Resaltado al pasar o apretar.
    pub const RESALTADO: u8 = 4;
    /// Brillo o reflejo encima de todo.
    /// (segunda linea, no va)
    #[allow(dead_code)]
    pub const BRILLO: u8 = 5;
}
/// Mezcla `c` con opacidad.
pub fn velar(&self) {}
pub(crate) fn privada() {}
fn suelta() {}
/// Un vidrio.
pub const fn vidrio() {}
pub const unsafe fn rara() {}
pub struct Paleta {
pub enum Pintura {
pub const LARGA: [u8; 4] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
let pub_no = 1;
",
        );
        let r = todas(&i, "R", false);
        assert!(r.contains(&("RESALTADO".into(), "= 4 · Resaltado al pasar o apretar.".into(), false)), "{r:?}");
        assert!(r.contains(&("rara".into(), "fn".into(), false)), "{r:?}");
        let b = todas(&i, "b", false);
        assert_eq!(b, [("BRILLO".into(), "= 5 · Brillo o reflejo encima de todo.".into(), false)]);
        assert_eq!(todas(&i, "v", false), [("velar".into(), "fn · Mezcla `c` con opacidad.".into(), false), ("vidrio".into(), "fn · Un vidrio.".into(), false)]);
        assert!(todas(&i, "p", false).iter().any(|(w, e, _)| w == "Paleta" && e == "struct"));
        assert!(!todas(&i, "p", false).iter().any(|(w, _, _)| w == "privada" || w == "pub_no"));
        assert!(todas(&i, "L", false).iter().any(|(w, e, _)| w == "LARGA" && e == "const"), "valor largo: sin valor");
        assert!(todas(&i, "s", false).is_empty());
    }

    #[test]
    fn recorre_la_carpeta_sin_lo_ignorado() {
        let raiz = std::env::temp_dir().join(std::format!("ide_indice_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        for (r, t) in [
            ("src/lib.rs", "/// La raíz.\npub fn uno() {}\n"),
            ("src/a/b.rs", "pub const DOS: u8 = 2;\n"),
            ("src/leeme.txt", "pub fn no_va() {}\n"),
            ("target/x.rs", "pub fn tampoco() {}\n"),
            (".oculta/y.rs", "pub fn oculta() {}\n"),
            ("viejo/z.rs", "pub fn ignorada() {}\n"),
        ] {
            let p = raiz.join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let mut i = indice();
        let mut lectura = vec![0u8; 1024];
        let mut vistos = Vec::new();
        i.anotar_carpeta(raiz.to_str().unwrap().as_bytes(), &mut lectura, &mut |r| {
            vistos.push(std::string::String::from_utf8(r.to_vec()).unwrap());
            r == b"viejo"
        });
        let mut todo: Vec<_> = ["u", "d", "n", "t", "o", "i"].iter().flat_map(|p| todas(&i, p, false)).map(|x| x.0).collect();
        todo.sort();
        assert_eq!(todo, ["DOS", "uno"]);
        assert_eq!((i.archivos, i.cortado), (2, false));
        assert!(vistos.contains(&"src/a/b.rs".into()) && vistos.contains(&"viejo".into()), "{vistos:?}");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn avisos_solo_fuera_de_las_pruebas_y_tope() {
        let i = indice();
        let v = todas(&i, "ve", true);
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Vec", "vec"], "sin mirar mayúsculas");
        assert!(v.iter().all(|x| x.2 && x.1.starts_with("sin alloc")));
        assert!(todas(&i, "f6", true)[0].1.contains("Q64"));
        assert!(todas(&i, "Ve", false).is_empty());
        // Al llegar al tope lo dice.
        let mut i = Indice::nuevo(Vec::leak(vec![Entrada::default(); 2]), Vec::leak(vec![0u8; 4096]));
        i.anotar(b"pub fn a() {}\npub fn b() {}\npub fn c() {}\n");
        assert_eq!((i.cantidad(), i.cortado), (2, true));
    }
}
