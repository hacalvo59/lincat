//! **Los nodos de un árbol** (un explorador de archivos, el árbol de operaciones de una pieza):
//! nodos con su texto, carpetas que se abren y se cierran, el elegido y la marca de cada uno. Los
//! muestra el árbol del catálogo (`widget::ARBOL`): la app le da las filas que se ven
//! ([`Arbol::filas`]) y atiende lo que pide ([`AccionArbol`]).
//!
//! Los nodos y sus textos viven en la memoria que da la app ([`Arbol::nuevo`]); al llegar al tope,
//! `agregar` lo dice. Los números de nodo no cambian mientras no se vacíe.

use motor::Point2D;
use rustgraph_aspecto::Icono;
use rustgraph_render::Rgb;

/// Alto de cada fila del árbol del catálogo.
pub const ALTO_FILA: i32 = rustgraph_logica::arbol::ALTO_FILA as i32;
/// Sin nodo.
const NADA: u16 = u16::MAX;
/// El `padre` de un nodo quitado (su lugar espera en la lista de libres).
const LIBRE: u16 = u16::MAX - 1;

/// Una marca que la app pone en un nodo (por ejemplo, el estado de git de un archivo): una
/// letra a la derecha de la fila y el color del nombre. `Marca::NINGUNA`: sin marca.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Marca {
    /// La letra o el signo (`'\0'` = sin letra).
    pub letra: char,
    /// El color del nombre y de la letra (`None`: el normal).
    pub color: Option<Rgb>,
}

impl Marca {
    pub const NINGUNA: Marca = Marca { letra: '\0', color: None };
}

/// Un nodo del árbol.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NodoArbol {
    padre: u16,
    primer_hijo: u16,
    siguiente: u16,
    ini: u32,
    largo: u16,
    /// Es una carpeta (se abre y se cierra).
    pub carpeta: bool,
    pub abierto: bool,
    /// Un número de la app (por ejemplo, dónde está el archivo en su lista).
    pub dato: u32,
    /// La marca de la app.
    pub marca: Marca,
}

/// Un nodo vacío, para llenar la memoria.
pub const NODO_VACIO: NodoArbol = NodoArbol { padre: NADA, primer_hijo: NADA, siguiente: NADA, ini: 0, largo: 0, carpeta: false, abierto: false, dato: 0, marca: Marca::NINGUNA };

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorArbol {
    /// No hay más lugar para nodos.
    SinNodos,
    /// No hay más lugar para textos.
    SinTexto,
    /// El texto pasa de 65 535 bytes (el largo de un nodo es un `u16`).
    TextoLargo,
    /// El padre no existe o no es carpeta.
    PadreMalo,
}

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionArbol {
    /// Eligió el nodo (clic o flechas).
    Elegir(u16),
    /// Lo abrió (doble clic o Enter sobre un nodo que no es carpeta).
    Abrir(u16),
    /// Abrió o cerró una carpeta (la app puede llenarla recién ahora).
    Alternar(u16),
    /// Soltó el nodo arrastrado sobre la carpeta `sobre`.
    Soltar { nodo: u16, sobre: u16 },
    /// Soltó el nodo arrastrado fuera del árbol, en `punto`.
    SoltarFuera { nodo: u16, punto: Point2D },
    /// Botón derecho sobre el nodo (o sobre nada).
    Menu { nodo: Option<u16>, punto: Point2D },
}

pub struct Arbol<'a> {
    nodos: &'a mut [NodoArbol],
    textos: &'a mut [u8],
    n: usize,
    n_texto: usize,
    primero: u16,
    /// Los nodos quitados, para volver a usarlos (encadenados por `siguiente`).
    libre: u16,
    elegido: Option<u16>,
    /// La app elige el ícono de un nodo por su nombre (por ejemplo, un cangrejo para los `.rs`);
    /// `None` o una respuesta `None`: carpeta o documento. Los elegidos van con el acento.
    pub icono_de: Option<fn(nombre: &[u8], carpeta: bool) -> Option<Icono>>,
}

impl<'a> Arbol<'a> {
    /// Un árbol vacío sobre la memoria de la app: hasta `nodos.len()` nodos y `textos.len()`
    /// bytes de texto entre todos.
    pub fn nuevo(nodos: &'a mut [NodoArbol], textos: &'a mut [u8]) -> Self {
        Arbol {
            nodos,
            textos,
            n: 0,
            n_texto: 0,
            primero: NADA,
            libre: NADA,
            elegido: None,
            icono_de: None,
        }
    }

    /// Borra todo (los números de nodo vuelven a empezar).
    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_texto = 0;
        self.primero = NADA;
        self.libre = NADA;
        self.elegido = None;
    }

    /// Agrega un nodo al final de los hijos de `padre` (o de la raíz). Devuelve su número.
    pub fn agregar(&mut self, padre: Option<u16>, texto: &[u8], carpeta: bool, dato: u32) -> Result<u16, ErrorArbol> {
        self.agregar_antes(padre, None, texto, carpeta, dato)
    }

    /// Agrega un nodo entre los hijos de `padre` (o de la raíz): antes de su hijo `antes`, o al
    /// final si es `None`. Usa el lugar de un nodo quitado si hay. Devuelve su número.
    pub fn agregar_antes(&mut self, padre: Option<u16>, antes: Option<u16>, texto: &[u8], carpeta: bool, dato: u32) -> Result<u16, ErrorArbol> {
        if let Some(p) = padre {
            if self.nodo(p).is_none_or(|x| !x.carpeta) {
                return Err(ErrorArbol::PadreMalo);
            }
        }
        let padre_n = padre.unwrap_or(NADA);
        if antes.is_some_and(|a| self.nodo(a).is_none_or(|x| x.padre != padre_n)) {
            return Err(ErrorArbol::PadreMalo);
        }
        if texto.len() > u16::MAX as usize {
            return Err(ErrorArbol::TextoLargo);
        }
        let largo = texto.len();
        // Un lugar libre: primero uno cuyo texto alcance (se reusa también el texto).
        let (mut previo, mut h, mut elegido) = (NADA, self.libre, None);
        while h != NADA {
            if self.nodos[h as usize].largo as usize >= largo {
                elegido = Some((previo, h, true));
                break;
            }
            if elegido.is_none() {
                elegido = Some((previo, h, false));
            }
            previo = h;
            h = self.nodos[h as usize].siguiente;
        }
        let con_texto = elegido.is_some_and(|e| e.2);
        if !con_texto && self.n_texto + largo > self.textos.len() {
            return Err(ErrorArbol::SinTexto);
        }
        let id = match elegido {
            Some((previo, h, _)) => {
                let sig = self.nodos[h as usize].siguiente;
                if previo == NADA {
                    self.libre = sig;
                } else {
                    self.nodos[previo as usize].siguiente = sig;
                }
                h
            }
            None => {
                if self.n >= self.nodos.len() || self.n >= LIBRE as usize {
                    return Err(ErrorArbol::SinNodos);
                }
                self.n += 1;
                (self.n - 1) as u16
            }
        };
        let ini = if con_texto {
            self.nodos[id as usize].ini as usize
        } else {
            self.n_texto += largo;
            self.n_texto - largo
        };
        self.textos[ini..ini + largo].copy_from_slice(&texto[..largo]);
        self.nodos[id as usize] = NodoArbol { padre: padre_n, primer_hijo: NADA, siguiente: NADA, ini: ini as u32, largo: largo as u16, carpeta, abierto: false, dato, marca: Marca::NINGUNA };
        // Entre sus hermanos.
        let cabeza = match padre {
            Some(p) => self.nodos[p as usize].primer_hijo,
            None => self.primero,
        };
        if cabeza == NADA || antes == Some(cabeza) {
            self.nodos[id as usize].siguiente = cabeza;
            match padre {
                Some(p) => self.nodos[p as usize].primer_hijo = id,
                None => self.primero = id,
            }
        } else {
            let mut h = cabeza;
            while self.nodos[h as usize].siguiente != NADA && Some(self.nodos[h as usize].siguiente) != antes {
                h = self.nodos[h as usize].siguiente;
            }
            self.nodos[id as usize].siguiente = self.nodos[h as usize].siguiente;
            self.nodos[h as usize].siguiente = id;
        }
        Ok(id)
    }

    /// Manda el nodo `id` y todo lo de adentro a la lista de libres (ya desenganchado).
    fn liberar(&mut self, id: u16) {
        let mut h = self.nodos[id as usize].primer_hijo;
        while h != NADA {
            let sig = self.nodos[h as usize].siguiente;
            self.liberar(h);
            h = sig;
        }
        let x = &mut self.nodos[id as usize];
        x.padre = LIBRE;
        x.primer_hijo = NADA;
        x.carpeta = false;
        x.abierto = false;
        x.marca = Marca::NINGUNA;
        x.siguiente = self.libre;
        self.libre = id;
    }

    /// Si el elegido está dentro de `id` (sin ser él), pasa a ser `id`.
    fn subir_elegido(&mut self, id: u16) {
        if self.elegido.is_some_and(|e| e != id && self.es_descendiente(e, id)) {
            self.elegido = Some(id);
        }
    }

    /// Saca los hijos de la carpeta `id` (para volver a llenarla); sus lugares se vuelven a
    /// usar.
    pub fn quitar_hijos(&mut self, id: u16) {
        if self.nodo(id).is_none() {
            return;
        }
        self.subir_elegido(id);
        let mut h = core::mem::replace(&mut self.nodos[id as usize].primer_hijo, NADA);
        while h != NADA {
            let sig = self.nodos[h as usize].siguiente;
            self.liberar(h);
            h = sig;
        }
    }

    /// Saca el nodo `id` con todo lo de adentro; sus lugares se vuelven a usar. Si el elegido
    /// estaba ahí, pasa a ser el padre.
    pub fn quitar(&mut self, id: u16) {
        let Some(x) = self.nodo(id) else { return };
        let padre = x.padre;
        if self.elegido.is_some_and(|e| self.es_descendiente(e, id)) {
            self.elegido = (padre != NADA).then_some(padre);
        }
        let cabeza = if padre == NADA { self.primero } else { self.nodos[padre as usize].primer_hijo };
        let sig = self.nodos[id as usize].siguiente;
        if cabeza == id {
            if padre == NADA {
                self.primero = sig;
            } else {
                self.nodos[padre as usize].primer_hijo = sig;
            }
        } else {
            let mut h = cabeza;
            while h != NADA && self.nodos[h as usize].siguiente != id {
                h = self.nodos[h as usize].siguiente;
            }
            if h != NADA {
                self.nodos[h as usize].siguiente = sig;
            }
        }
        self.liberar(id);
    }

    /// Los hijos del nodo `id`, en orden (los que se ven al abrirlo).
    pub fn hijos(&self, id: u16) -> impl Iterator<Item = u16> + '_ {
        let primero = self.nodos.get(id as usize).filter(|_| (id as usize) < self.n).map_or(NADA, |n| n.primer_hijo);
        core::iter::successors(Some(primero).filter(|&h| h != NADA), move |&h| Some(self.nodos[h as usize].siguiente).filter(|&x| x != NADA))
    }

    /// Pone la marca del nodo `id` (fuera de rango: nada).
    pub fn marcar(&mut self, id: u16, marca: Marca) {
        if (id as usize) < self.n {
            self.nodos[id as usize].marca = marca;
        }
    }

    /// Saca las marcas de todos los nodos.
    pub fn quitar_marcas(&mut self) {
        for n in self.nodos[..self.n].iter_mut() {
            n.marca = Marca::NINGUNA;
        }
    }

    /// El hijo de `id` que se llama `nombre`.
    pub fn hijo_llamado(&self, id: u16, nombre: &[u8]) -> Option<u16> {
        self.hijos(id).find(|&h| self.texto(h) == nombre)
    }

    /// El nodo `id` (`None` si no existe o se quitó).
    pub fn nodo(&self, id: u16) -> Option<&NodoArbol> {
        self.nodos[..self.n].get(id as usize).filter(|x| x.padre != LIBRE)
    }

    /// Cambia el número de la app del nodo `id` (por ejemplo, para anotar que una carpeta ya
    /// se leyó del disco).
    pub fn poner_dato(&mut self, id: u16, dato: u32) {
        if let Some(n) = self.nodos.get_mut(id as usize).filter(|_| (id as usize) < self.n) {
            n.dato = dato;
        }
    }

    pub fn texto(&self, id: u16) -> &[u8] {
        match self.nodo(id) {
            Some(x) => &self.textos[x.ini as usize..x.ini as usize + x.largo as usize],
            None => &[],
        }
    }

    pub fn padre(&self, id: u16) -> Option<u16> {
        self.nodo(id).map(|x| x.padre).filter(|&p| p != NADA)
    }

    pub const fn elegido(&self) -> Option<u16> {
        self.elegido
    }

    /// Elige el nodo `id` y abre sus carpetas de arriba para que se vea.
    pub fn elegir(&mut self, id: u16) {
        if self.nodo(id).is_some() {
            let mut p = self.nodos[id as usize].padre;
            while p != NADA {
                self.nodos[p as usize].abierto = true;
                p = self.nodos[p as usize].padre;
            }
            self.elegido = Some(id);
        }
    }

    /// Abre o cierra la carpeta `id`.
    pub fn alternar(&mut self, id: u16) -> bool {
        match self.nodos[..self.n].get_mut(id as usize) {
            Some(x) if x.carpeta => {
                x.abierto = !x.abierto;
                // Si se cierra con el elegido adentro, el elegido pasa a ser ella.
                if !self.nodos[id as usize].abierto && self.elegido.is_some_and(|e| e != id && self.es_descendiente(e, id)) {
                    self.elegido = Some(id);
                }
                true
            }
            _ => false,
        }
    }

    /// ¿Está `a` dentro de `b` (o es `b`)?
    pub fn es_descendiente(&self, a: u16, b: u16) -> bool {
        let mut x = a;
        while x != NADA {
            if x == b {
                return true;
            }
            x = self.nodos[x as usize].padre;
        }
        false
    }

    /// Cuántos lugares de nodo se usaron (los quitados cuentan hasta que se vuelvan a usar;
    /// [`nodo`](Self::nodo) da `None` para ellos).
    pub const fn cantidad(&self) -> usize {
        self.n
    }

    // ── Las filas que se ven ─────────────────────────────────────────

    /// Recorre las filas que se ven (las de las carpetas abiertas), en orden: (fila, nodo,
    /// nivel). Se corta si `f` devuelve `false`.
    pub fn filas(&self, mut f: impl FnMut(u32, u16, u32) -> bool) {
        let (mut x, mut nivel, mut fila) = (self.primero, 0u32, 0u32);
        while x != NADA {
            if !f(fila, x, nivel) {
                return;
            }
            fila += 1;
            let nd = self.nodos[x as usize];
            if nd.carpeta && nd.abierto && nd.primer_hijo != NADA {
                x = nd.primer_hijo;
                nivel += 1;
                continue;
            }
            // Subir hasta un nodo con hermano siguiente.
            while x != NADA && self.nodos[x as usize].siguiente == NADA {
                x = self.nodos[x as usize].padre;
                nivel = nivel.saturating_sub(1);
            }
            if x != NADA {
                x = self.nodos[x as usize].siguiente;
            }
        }
    }

    /// Cuántas filas se ven (con el árbol desplegado como está).
    pub fn total_filas(&self) -> u32 {
        let mut t = 0;
        self.filas(|_, _, _| {
            t += 1;
            true
        });
        t
    }

    /// La fila del nodo `id` (si se ve).
    pub fn fila_de(&self, id: u16) -> Option<u32> {
        let mut r = None;
        self.filas(|f, x, _| {
            if x == id {
                r = Some(f);
            }
            r.is_none()
        });
        r
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn quitar_y_agregar_ordenado_vuelve_a_usar_los_lugares() {
        let mut nodos = [NODO_VACIO; 6];
        let mut textos = [0u8; 40];
        let mut a = Arbol::nuevo(&mut nodos, &mut textos);
        let src = a.agregar(None, b"src", true, 0).unwrap();
        let lib = a.agregar(Some(src), b"lib.rs", false, 0).unwrap();
        let sub = a.agregar(Some(src), b"sub", true, 0).unwrap();
        a.agregar(Some(sub), b"x.rs", false, 0).unwrap();
        let hijos = |a: &Arbol, id: u16| a.hijos(id).map(|h| std::string::String::from_utf8(a.texto(h).to_vec()).unwrap()).collect::<std::vec::Vec<_>>();
        // Antes de un hermano, al principio y al final.
        let main = a.agregar_antes(Some(src), Some(sub), b"main.rs", false, 0).unwrap();
        assert_eq!(hijos(&a, src), ["lib.rs", "main.rs", "sub"]);
        a.agregar_antes(Some(src), Some(lib), b"a.rs", false, 0).unwrap();
        assert_eq!(hijos(&a, src), ["a.rs", "lib.rs", "main.rs", "sub"]);
        assert_eq!(a.agregar(Some(src), b"lleno", false, 0), Err(ErrorArbol::SinNodos));
        assert_eq!(a.agregar_antes(Some(src), Some(src), b"z", false, 0), Err(ErrorArbol::PadreMalo), "«antes» tiene que ser un hijo");
        // Quitar «sub» (con lo de adentro) con el elegido adentro: el elegido sube al padre.
        let x = a.hijo_llamado(sub, b"x.rs").unwrap();
        a.elegir(x);
        a.quitar(sub);
        assert_eq!(hijos(&a, src), ["a.rs", "lib.rs", "main.rs"]);
        assert_eq!(a.elegido(), Some(src));
        assert!(a.nodo(sub).is_none() && a.nodo(x).is_none() && a.texto(x).is_empty());
        // Sus dos lugares se vuelven a usar (con su texto, si alcanza).
        let n = a.cantidad();
        a.agregar(Some(src), b"b.rs", false, 0).unwrap();
        a.agregar(Some(src), b"c", false, 0).unwrap();
        assert_eq!(a.cantidad(), n);
        assert_eq!(hijos(&a, src), ["a.rs", "lib.rs", "main.rs", "b.rs", "c"]);
        // Quitar el primero y vaciar una carpeta.
        a.quitar(a.hijo_llamado(src, b"a.rs").unwrap());
        assert_eq!(hijos(&a, src)[0], "lib.rs");
        a.quitar_hijos(src);
        assert!(hijos(&a, src).is_empty());
        for nombre in [&b"1"[..], b"2", b"3", b"4", b"5"] {
            a.agregar(Some(src), nombre, false, 0).unwrap();
        }
        assert_eq!(a.cantidad(), 6, "todo con lugares reusados");
        let _ = (main, lib);
    }

    use super::*;
    extern crate std;
    use std::vec;

    /// proyecto/ (src/ (main.rs, lib.rs), Cargo.toml)
    fn ejemplo<'a>(nodos: &'a mut [NodoArbol], textos: &'a mut [u8]) -> Arbol<'a> {
        let mut a = Arbol::nuevo(nodos, textos);
        let p = a.agregar(None, b"proyecto", true, 0).unwrap();
        let src = a.agregar(Some(p), b"src", true, 1).unwrap();
        a.agregar(Some(src), b"main.rs", false, 2).unwrap();
        a.agregar(Some(src), b"lib.rs", false, 3).unwrap();
        a.agregar(Some(p), b"Cargo.toml", false, 4).unwrap();
        a
    }

    #[test]
    fn agregar_y_filas() {
        let (mut n, mut t) = (vec![NODO_VACIO; 8], vec![0u8; 64]);
        let mut a = ejemplo(&mut n, &mut t);
        assert_eq!(a.total_filas(), 1);
        assert!(a.alternar(0));
        assert_eq!(a.total_filas(), 3);
        a.alternar(1);
        assert_eq!(a.total_filas(), 5);
        assert_eq!(a.fila_de(4), Some(4));
        assert_eq!(a.texto(3), b"lib.rs");
        assert_eq!(a.padre(3), Some(1));
        // Topes: nodos, textos, padre que no es carpeta.
        assert_eq!(a.agregar(Some(2), b"x", false, 0), Err(ErrorArbol::PadreMalo));
        assert_eq!(a.agregar(None, &[b'x'; 64], false, 0), Err(ErrorArbol::SinTexto));
        a.agregar(None, b"a", false, 0).unwrap();
        a.agregar(None, b"b", false, 0).unwrap();
        a.agregar(None, b"c", false, 0).unwrap();
        assert_eq!(a.agregar(None, b"d", false, 0), Err(ErrorArbol::SinNodos));
        // Elegir algo escondido abre sus carpetas.
        a.alternar(0);
        a.elegir(2);
        assert!(a.nodo(0).unwrap().abierto && a.nodo(1).unwrap().abierto);
    }
}
