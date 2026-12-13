//! **Vigilar el proyecto:** las carpetas abiertas en el explorador (y las de los archivos
//! abiertos) avisan cuando algo se crea, se borra, se mueve o se termina de escribir; así lo
//! hecho afuera (en la terminal, con otro programa) aparece solo. Usa el vigilante del kernel
//! (inotify): no mira el disco una y otra vez.
//!
//! Guarda qué número de aviso corresponde a qué carpeta del explorador ([`MAX_VIGILADAS`] como
//! mucho; al llegar al tope lo dice con [`Vigilancia::cortado`]).

use kernel::vigilar::{Vigilante, IN_CLOSE_WRITE, IN_CREATE, IN_DELETE, IN_DELETE_SELF, IN_IGNORED, IN_MOVED_FROM, IN_MOVED_TO, IN_MOVE_SELF, IN_Q_OVERFLOW};

/// Cuántas carpetas se vigilan como mucho.
pub const MAX_VIGILADAS: usize = 1024;
/// Lo que interesa de cada carpeta.
pub const QUE: u32 = IN_CREATE | IN_DELETE | IN_MOVED_FROM | IN_MOVED_TO | IN_CLOSE_WRITE | IN_DELETE_SELF | IN_MOVE_SELF;
const SIN_NODO: u16 = u16::MAX;

/// Lo que pasó.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Aviso<'a> {
    /// En una carpeta vigilada (`nodo` del explorador, si lo es) cambió el archivo `nombre`.
    Cambio { nodo: Option<u16>, nombre: &'a [u8] },
    /// Se perdieron avisos: hay que volver a mirar todo.
    Todo,
}

pub struct Vigilancia {
    v: Option<Vigilante>,
    tabla: [(i32, u16); MAX_VIGILADAS],
    n: usize,
    /// No entraron todas las carpetas (o no se pudo abrir el vigilante).
    pub cortado: bool,
}

impl Default for Vigilancia {
    fn default() -> Self {
        Self::nueva()
    }
}

impl Vigilancia {
    pub const fn nueva() -> Self {
        Vigilancia { v: None, tabla: [(0, SIN_NODO); MAX_VIGILADAS], n: 0, cortado: false }
    }

    /// Empieza de cero (al abrir un proyecto): lo vigilado antes se suelta.
    pub fn empezar(&mut self) {
        self.v = None;
        self.v = Vigilante::nuevo().ok();
        self.n = 0;
        self.cortado = self.v.is_none();
    }

    /// Deja de vigilar todo (al cerrar el proyecto).
    pub fn parar(&mut self) {
        self.v = None;
        self.n = 0;
    }

    /// Cuántas carpetas se vigilan.
    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// Vigila la carpeta `ruta` (terminada en 0); `nodo`: la del explorador, si lo es. Vigilar
    /// otra vez la misma ruta conserva su nodo (o lo pone, si ahora lo tiene). `false` si no se
    /// pudo o no entra.
    pub fn vigilar(&mut self, ruta: &[u8], nodo: Option<u16>) -> bool {
        let Some(v) = self.v.as_ref() else { return false };
        let Ok(wd) = v.vigilar(ruta, QUE) else { return false };
        if let Some(e) = self.tabla[..self.n].iter_mut().find(|e| e.0 == wd) {
            if let Some(n) = nodo {
                e.1 = n;
            }
            return true;
        }
        if self.n == MAX_VIGILADAS {
            let _ = v.dejar(wd);
            self.cortado = true;
            return false;
        }
        self.tabla[self.n] = (wd, nodo.unwrap_or(SIN_NODO));
        self.n += 1;
        true
    }

    fn olvidar(&mut self, wd: i32) {
        if let Some(i) = self.tabla[..self.n].iter().position(|e| e.0 == wd) {
            self.tabla[i] = self.tabla[self.n - 1];
            self.n -= 1;
        }
    }

    /// Lee los avisos que haya (sin esperar) y los da de a uno a `f`. Las carpetas que se
    /// borraron o se movieron dejan de vigilarse. Devuelve cuántos avisos hubo.
    pub fn leer(&mut self, mut f: impl FnMut(Aviso)) -> usize {
        let mut buf = [0u8; 4096];
        let mut total = 0;
        loop {
            let Some(v) = self.v.as_ref() else { return total };
            // Primero se anota lo que hay que olvidar (no se puede tocar la tabla mientras se
            // lee el vigilante).
            let mut olvidar = [0i32; 32];
            let mut n_olvidar = 0;
            let mut todo = false;
            let tabla = &self.tabla[..self.n];
            let leidos = v.leer(&mut buf, |c| {
                if c.es(IN_Q_OVERFLOW) {
                    todo = true;
                    return;
                }
                if c.es(IN_DELETE_SELF | IN_MOVE_SELF | IN_IGNORED) {
                    if n_olvidar < olvidar.len() {
                        olvidar[n_olvidar] = c.ruta;
                        n_olvidar += 1;
                    } else {
                        todo = true;
                    }
                    return;
                }
                let nodo = tabla.iter().find(|e| e.0 == c.ruta).map(|e| e.1).filter(|&n| n != SIN_NODO);
                f(Aviso::Cambio { nodo, nombre: c.nombre });
            });
            for &wd in &olvidar[..n_olvidar] {
                if let Some(v) = self.v.as_ref() {
                    let _ = v.dejar(wd);
                }
                self.olvidar(wd);
            }
            if todo {
                f(Aviso::Todo);
            }
            match leidos {
                Ok(0) => return total,
                Ok(k) => total += k,
                Err(_) => {
                    f(Aviso::Todo);
                    return total;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    #[test]
    fn avisa_con_el_nodo_de_cada_carpeta() {
        let raiz = std::env::temp_dir().join(std::format!("ide_vigilancia_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("sub")).unwrap();
        let ruta = |r: &str| std::format!("{}{}\0", raiz.display(), r);
        let mut v = Vigilancia::nueva();
        assert!(!v.vigilar(ruta("").as_bytes(), Some(0)), "sin empezar no vigila");
        v.empezar();
        assert!(v.vigilar(ruta("").as_bytes(), Some(0)));
        assert!(v.vigilar(ruta("/sub").as_bytes(), None));
        assert!(v.vigilar(ruta("/sub").as_bytes(), Some(7)), "la misma: toma el nodo");
        assert_eq!(v.cantidad(), 2);
        let mut vistos: Vec<(Option<u16>, std::string::String)> = Vec::new();
        std::fs::write(raiz.join("a.rs"), "x").unwrap();
        std::fs::write(raiz.join("sub/b.rs"), "x").unwrap();
        v.leer(|a| {
            if let Aviso::Cambio { nodo, nombre } = a {
                vistos.push((nodo, std::string::String::from_utf8(nombre.to_vec()).unwrap()));
            }
        });
        assert!(vistos.contains(&(Some(0), "a.rs".into())) && vistos.contains(&(Some(7), "b.rs".into())), "{vistos:?}");
        // Borrar la subcarpeta: avisa en la de arriba y deja de vigilarla.
        std::fs::remove_dir_all(raiz.join("sub")).unwrap();
        vistos.clear();
        v.leer(|a| {
            if let Aviso::Cambio { nodo, nombre } = a {
                vistos.push((nodo, std::string::String::from_utf8(nombre.to_vec()).unwrap()));
            }
        });
        assert!(vistos.contains(&(Some(0), "sub".into())), "{vistos:?}");
        assert_eq!(v.cantidad(), 1);
        assert_eq!(v.leer(|_| ()), 0, "sin cambios, nada");
        v.parar();
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
