//! **Recorrer el proyecto:** cada archivo de la carpeta, de las subcarpetas para abajo, en el
//! mismo orden en cada máquina (en cada carpeta los archivos primero, por nombre). Se saltean lo
//! oculto, las carpetas `target` y lo que diga quien llama (lo que git ignora). Lo usan el índice
//! para completar y la búsqueda en el proyecto.

use kernel::{self as k, TipoEntrada, RUTA_MAX};

/// Hasta qué profundidad se baja en las carpetas.
pub const MAX_PROFUNDIDAD: usize = 12;
/// Las entradas que se miran por carpeta.
const ENTRADAS_CARPETA: usize = 512;
/// Los bytes de nombres por carpeta.
const BYTES_CARPETA: usize = 8192;

/// Lo que se le pasa a cada archivo: su ruta completa (terminada en 0, para abrirla) y dónde
/// empieza la parte relativa a la raíz.
pub struct Archivo<'r> {
    pub ruta: &'r [u8],
    pub rel: usize,
}

impl Archivo<'_> {
    /// La ruta sin el 0 final.
    pub fn completa(&self) -> &[u8] {
        &self.ruta[..self.ruta.len() - 1]
    }

    /// La ruta desde la raíz del proyecto (`src/lib.rs`).
    pub fn relativa(&self) -> &[u8] {
        &self.ruta[self.rel.min(self.ruta.len() - 1)..self.ruta.len() - 1]
    }
}

/// Recorre `raiz`: llama a `f` con cada archivo cuyo nombre acepte `quiere` (`f` da `false` para
/// cortar). `ignorado(ruta relativa)` saltea archivos y carpetas. `false` si algo quedó afuera
/// (demasiadas entradas, demasiado hondo, una ruta muy larga) o si `f` cortó.
pub fn recorrer(raiz: &[u8], ignorado: &mut dyn FnMut(&[u8]) -> bool, quiere: &dyn Fn(&[u8]) -> bool, f: &mut dyn FnMut(Archivo) -> bool) -> bool {
    let mut ruta = [0u8; RUTA_MAX];
    let raiz = raiz.strip_suffix(b"/").unwrap_or(raiz);
    if raiz.len() + 1 >= RUTA_MAX {
        return false;
    }
    ruta[..raiz.len()].copy_from_slice(raiz);
    let mut completo = true;
    en(&mut ruta, raiz.len(), raiz.len() + 1, 0, ignorado, quiere, f, &mut completo);
    completo
}

/// Recorre la carpeta `ruta[..largo]`. Devuelve `false` si `f` pidió cortar.
#[allow(clippy::too_many_arguments)]
fn en(ruta: &mut [u8; RUTA_MAX], largo: usize, rel: usize, prof: usize, ignorado: &mut dyn FnMut(&[u8]) -> bool, quiere: &dyn Fn(&[u8]) -> bool, f: &mut dyn FnMut(Archivo) -> bool, completo: &mut bool) -> bool {
    let mut banco = [0u8; BYTES_CARPETA];
    let mut entradas = [(0u16, 0u8, false); ENTRADAS_CARPETA];
    let (mut n, mut usados) = (0usize, 0usize);
    ruta[largo] = 0;
    let r = k::listar_carpeta(&ruta[..=largo], |nombre, tipo| {
        let carpeta = tipo == TipoEntrada::Carpeta;
        if nombre.first() == Some(&b'.') || (carpeta && nombre == b"target") || (!carpeta && !quiere(nombre)) {
            return;
        }
        if n == ENTRADAS_CARPETA || usados + nombre.len() > banco.len() || nombre.len() > 255 {
            *completo = false;
            return;
        }
        banco[usados..usados + nombre.len()].copy_from_slice(nombre);
        entradas[n] = (usados as u16, nombre.len() as u8, carpeta);
        usados += nombre.len();
        n += 1;
    });
    if r.is_err() {
        *completo = false;
        return true;
    }
    let lista = &mut entradas[..n];
    let nombre = |e: &(u16, u8, bool)| &banco[e.0 as usize..e.0 as usize + e.1 as usize];
    lista.sort_unstable_by(|a, b| a.2.cmp(&b.2).then_with(|| nombre(a).cmp(nombre(b))));
    for e in lista.iter() {
        let nom = nombre(e);
        let fin = largo + 1 + nom.len();
        if fin + 1 >= RUTA_MAX {
            *completo = false;
            continue;
        }
        ruta[largo] = b'/';
        ruta[largo + 1..fin].copy_from_slice(nom);
        ruta[fin] = 0;
        if ignorado(&ruta[rel.min(fin)..fin]) {
            continue;
        }
        if e.2 {
            if prof + 1 >= MAX_PROFUNDIDAD {
                *completo = false;
            } else if !en(ruta, fin, rel, prof + 1, ignorado, quiere, f, completo) {
                return false;
            }
        } else if !f(Archivo { ruta: &ruta[..=fin], rel }) {
            *completo = false;
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;
    use std::vec::Vec;

    #[test]
    fn en_orden_sin_lo_oculto_ni_lo_ignorado() {
        let raiz = std::env::temp_dir().join(std::format!("ide_recorrer_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        for r in ["b.rs", "a.txt", "src/z.rs", "src/a/b.rs", "target/x.rs", ".git/y", "viejo/z.rs"] {
            let p = raiz.join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let raiz_b = raiz.to_str().unwrap().as_bytes();
        let mut vistos: Vec<String> = Vec::new();
        let completo = recorrer(raiz_b, &mut |r| r == b"viejo", &|_| true, &mut |a| {
            assert_eq!(a.ruta.last(), Some(&0));
            assert!(a.completa().starts_with(raiz_b));
            vistos.push(String::from_utf8(a.relativa().to_vec()).unwrap());
            true
        });
        assert!(completo);
        assert_eq!(vistos, ["a.txt", "b.rs", "src/z.rs", "src/a/b.rs"]);
        // Solo lo que se quiere, y cortar.
        let mut n = 0;
        assert!(!recorrer(raiz_b, &mut |_| false, &|x| x.ends_with(b".rs"), &mut |_| {
            n += 1;
            n < 2
        }));
        assert_eq!(n, 2);
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
