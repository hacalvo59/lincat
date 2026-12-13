//! **El árbol** (un explorador de archivos, el árbol de operaciones de una pieza): nodos con su
//! texto, carpetas que se abren y se cierran, elegir con el ratón o las flechas, abrir con doble
//! clic o Enter, el menú del botón derecho, y **arrastrar un nodo**: soltarlo sobre una carpeta
//! (mover) o fuera del árbol (la app lo lleva a otro widget, por ejemplo al editor).
//!
//! Los nodos y sus textos viven en la memoria que da la app ([`Arbol::nuevo`]); al llegar al tope,
//! `agregar` lo dice. Los números de nodo no cambian mientras no se vacíe.

use crate::{doble_clic, UMBRAL_ARRASTRE};
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use rustgraph_render::{Rgb, Surface};
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{dibujar_texto_con, Fuente};

/// Alto de cada fila.
pub const ALTO_FILA: i32 = 24;
/// Cuánto se corre cada nivel.
const SANGRIA: i32 = 16;
/// Sin nodo.
const NADA: u16 = u16::MAX;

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
    elegido: Option<u16>,
    /// La primera fila que se ve.
    desde: u32,
    pub foco: bool,
    pub teclado: Teclado,
    pub fuente: Fuente,
    /// La app elige el ícono de un nodo por su nombre (por ejemplo, un cangrejo para los `.rs`);
    /// `None` o una respuesta `None`: carpeta o documento. Los elegidos van con el acento.
    pub icono_de: Option<fn(nombre: &[u8], carpeta: bool) -> Option<Icono>>,
    /// Un clic alcanza: en una carpeta la abre o la cierra, en un archivo lo abre (sin doble
    /// clic; como en los exploradores de proyectos).
    pub un_clic: bool,
    raton: Point2D,
    /// Apretado sobre un nodo: (nodo, dónde).
    apretado: Option<(u16, Point2D)>,
    arrastrando: bool,
    /// El último clic: (nodo, momento).
    ultimo_clic: (u16, u64),
    /// La hora, que llega al dibujar (para el doble clic).
    ahora: u64,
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
            elegido: None,
            desde: 0,
            foco: false,
            teclado: Teclado::default(),
            fuente: Fuente::NORMAL,
            icono_de: None,
            un_clic: false,
            raton: Point2D::new(i32::MIN, i32::MIN),
            apretado: None,
            arrastrando: false,
            ultimo_clic: (NADA, 0),
            ahora: 0,
        }
    }

    /// Borra todo (los números de nodo vuelven a empezar).
    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_texto = 0;
        self.primero = NADA;
        self.elegido = None;
        self.desde = 0;
    }

    /// Agrega un nodo al final de los hijos de `padre` (o de la raíz). Devuelve su número.
    pub fn agregar(&mut self, padre: Option<u16>, texto: &[u8], carpeta: bool, dato: u32) -> Result<u16, ErrorArbol> {
        if let Some(p) = padre {
            if p as usize >= self.n || !self.nodos[p as usize].carpeta {
                return Err(ErrorArbol::PadreMalo);
            }
        }
        if self.n >= self.nodos.len() || self.n >= NADA as usize {
            return Err(ErrorArbol::SinNodos);
        }
        let largo = texto.len().min(u16::MAX as usize);
        if self.n_texto + largo > self.textos.len() {
            return Err(ErrorArbol::SinTexto);
        }
        self.textos[self.n_texto..self.n_texto + largo].copy_from_slice(&texto[..largo]);
        let id = self.n as u16;
        self.nodos[self.n] = NodoArbol { padre: padre.unwrap_or(NADA), primer_hijo: NADA, siguiente: NADA, ini: self.n_texto as u32, largo: largo as u16, carpeta, abierto: false, dato, marca: Marca::NINGUNA };
        self.n += 1;
        self.n_texto += largo;
        // Al final de sus hermanos.
        let cabeza = match padre {
            Some(p) => self.nodos[p as usize].primer_hijo,
            None => self.primero,
        };
        if cabeza == NADA {
            match padre {
                Some(p) => self.nodos[p as usize].primer_hijo = id,
                None => self.primero = id,
            }
        } else {
            let mut h = cabeza;
            while self.nodos[h as usize].siguiente != NADA {
                h = self.nodos[h as usize].siguiente;
            }
            self.nodos[h as usize].siguiente = id;
        }
        Ok(id)
    }

    /// Saca los hijos de la carpeta `id` (para volver a llenarla). Su lugar no se recupera hasta
    /// vaciar el árbol.
    pub fn quitar_hijos(&mut self, id: u16) {
        if (id as usize) < self.n {
            self.nodos[id as usize].primer_hijo = NADA;
            if self.elegido.is_some_and(|e| self.es_descendiente(e, id) && e != id) {
                self.elegido = Some(id);
            }
        }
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

    pub fn nodo(&self, id: u16) -> Option<&NodoArbol> {
        self.nodos[..self.n].get(id as usize)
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
        if (id as usize) < self.n {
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

    pub const fn cantidad(&self) -> usize {
        self.n
    }

    // ── Las filas que se ven ─────────────────────────────────────────

    /// Recorre las filas que se ven (las de las carpetas abiertas), en orden: (fila, nodo,
    /// nivel). Se corta si `f` devuelve `false`.
    fn filas(&self, mut f: impl FnMut(u32, u16, u32) -> bool) {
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

    /// El nodo de la fila `fila` y su nivel.
    fn en_fila(&self, fila: u32) -> Option<(u16, u32)> {
        let mut r = None;
        self.filas(|f, x, n| {
            if f == fila {
                r = Some((x, n));
            }
            f < fila
        });
        r
    }

    fn filas_visibles(area: Rect) -> u32 {
        (area.h as i32 / ALTO_FILA).max(1) as u32
    }

    /// Que el elegido se vea.
    fn traer_elegido(&mut self, area: Rect) {
        let Some(f) = self.elegido.and_then(|e| self.fila_de(e)) else { return };
        let vis = Self::filas_visibles(area);
        if f < self.desde {
            self.desde = f;
        } else if f >= self.desde + vis {
            self.desde = f + 1 - vis;
        }
    }

    fn fila_en(&self, p: Point2D, area: Rect) -> Option<(u16, u32)> {
        if !area.contains(p) {
            return None;
        }
        self.en_fila(self.desde + ((p.y - area.y) / ALTO_FILA) as u32)
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Un evento sobre `area`: `(redibujar, lo que pidió el usuario)`.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<AccionArbol>) {
        match *ev {
            Evento::MouseClick(p) => {
                let antes = self.foco;
                self.foco = area.contains(p);
                let Some((x, nivel)) = self.fila_en(p, area) else { return (self.foco != antes, None) };
                // El triángulo de la carpeta.
                let x_tri = area.x + nivel as i32 * SANGRIA;
                if self.nodos[x as usize].carpeta && p.x >= x_tri && p.x < x_tri + SANGRIA {
                    self.alternar(x);
                    return (true, Some(AccionArbol::Alternar(x)));
                }
                self.elegido = Some(x);
                self.apretado = Some((x, p));
                if self.un_clic {
                    if self.nodos[x as usize].carpeta {
                        self.alternar(x);
                        return (true, Some(AccionArbol::Alternar(x)));
                    }
                    return (true, Some(AccionArbol::Abrir(x)));
                }
                let (u, t) = self.ultimo_clic;
                self.ultimo_clic = (x, self.ahora);
                if doble_clic(u == x, t, self.ahora) {
                    self.ultimo_clic = (NADA, 0);
                    self.apretado = None;
                    if self.nodos[x as usize].carpeta {
                        self.alternar(x);
                        return (true, Some(AccionArbol::Alternar(x)));
                    }
                    return (true, Some(AccionArbol::Abrir(x)));
                }
                (true, Some(AccionArbol::Elegir(x)))
            }
            Evento::MouseMove(p) => {
                self.raton = p;
                if let Some((_, p0)) = self.apretado {
                    if !self.arrastrando && ((p.x - p0.x).abs() > UMBRAL_ARRASTRE || (p.y - p0.y).abs() > UMBRAL_ARRASTRE) {
                        self.arrastrando = true;
                    }
                    return (self.arrastrando, None);
                }
                (area.contains(p), None)
            }
            Evento::MouseSuelto(p) => {
                let apretado = self.apretado.take();
                let arrastraba = core::mem::take(&mut self.arrastrando);
                let Some((nodo, _)) = apretado else { return (false, None) };
                if !arrastraba {
                    return (false, None);
                }
                if !area.contains(p) {
                    return (true, Some(AccionArbol::SoltarFuera { nodo, punto: p }));
                }
                match self.fila_en(p, area) {
                    Some((sobre, _)) if self.nodos[sobre as usize].carpeta && !self.es_descendiente(sobre, nodo) => (true, Some(AccionArbol::Soltar { nodo, sobre })),
                    _ => (true, None),
                }
            }
            Evento::MouseAuxClick(p) if area.contains(p) => {
                let nodo = self.fila_en(p, area).map(|(x, _)| x);
                if let Some(x) = nodo {
                    self.elegido = Some(x);
                }
                (true, Some(AccionArbol::Menu { nodo, punto: p }))
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                let max = self.total_filas().saturating_sub(Self::filas_visibles(area));
                self.desde = (self.desde as i64 - 3 * d as i64).clamp(0, max as i64) as u32;
                (true, None)
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) || !self.foco {
                    return (false, None);
                }
                let r = self.tecla(k);
                self.traer_elegido(area);
                r
            }
            _ => (false, None),
        }
    }

    fn tecla(&mut self, k: u32) -> (bool, Option<AccionArbol>) {
        use codigo::*;
        let total = self.total_filas();
        if total == 0 {
            return (false, None);
        }
        let fila = self.elegido.and_then(|e| self.fila_de(e));
        let ir = |a: &mut Self, f: u32| match a.en_fila(f) {
            Some((x, _)) => {
                a.elegido = Some(x);
                (true, Some(AccionArbol::Elegir(x)))
            }
            None => (false, None),
        };
        match (k, fila) {
            (ABAJO, None) | (INICIO, _) => ir(self, 0),
            (FIN, _) => ir(self, total - 1),
            (ABAJO, Some(f)) => ir(self, (f + 1).min(total - 1)),
            (ARRIBA, Some(f)) => ir(self, f.saturating_sub(1)),
            (DERECHA, Some(_)) | (IZQUIERDA, Some(_)) | (ENTER | KP_ENTER, Some(_)) => {
                let x = self.elegido.unwrap_or(0);
                let nd = self.nodos[x as usize];
                match k {
                    DERECHA if nd.carpeta && !nd.abierto => {
                        self.alternar(x);
                        (true, Some(AccionArbol::Alternar(x)))
                    }
                    DERECHA if nd.carpeta && nd.primer_hijo != NADA => {
                        self.elegido = Some(nd.primer_hijo);
                        (true, Some(AccionArbol::Elegir(nd.primer_hijo)))
                    }
                    IZQUIERDA if nd.carpeta && nd.abierto => {
                        self.alternar(x);
                        (true, Some(AccionArbol::Alternar(x)))
                    }
                    IZQUIERDA if nd.padre != NADA => {
                        self.elegido = Some(nd.padre);
                        (true, Some(AccionArbol::Elegir(nd.padre)))
                    }
                    ENTER | KP_ENTER if nd.carpeta => {
                        self.alternar(x);
                        (true, Some(AccionArbol::Alternar(x)))
                    }
                    ENTER | KP_ENTER => (true, Some(AccionArbol::Abrir(x))),
                    _ => (false, None),
                }
            }
            _ => (false, None),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// Dibuja el árbol en `area`. `momento_ns` es la hora (para el doble clic).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, momento_ns: u64) {
        self.ahora = momento_ns;
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.vista);
        let vis = Self::filas_visibles(area);
        let total = self.total_filas();
        self.desde = self.desde.min(total.saturating_sub(vis));
        let dy = (ALTO_FILA - self.fuente.alto as i32) / 2;
        let destino = if self.arrastrando { self.fila_en(self.raton, area).map(|(x, _)| x) } else { None };
        let desde = self.desde;
        let mut filas = [(NADA, 0u32); 128];
        let mut n = 0;
        self.filas(|f, x, nivel| {
            if f >= desde && n < filas.len() && f < desde + vis {
                filas[n] = (x, nivel);
                n += 1;
            }
            f < desde + vis
        });
        for (i, &(x, nivel)) in filas[..n].iter().enumerate() {
            let y = area.y + i as i32 * ALTO_FILA;
            let fila = Rect::new(area.x, y, area.w, ALTO_FILA as u32);
            let nd = self.nodos[x as usize];
            if self.elegido == Some(x) {
                s.fill_rect(fila, if self.foco { p.seleccion() } else { mezclar(p.texto, p.vista, 30) });
            } else if destino == Some(x) && nd.carpeta {
                s.stroke_rect(fila, 1, p.acento);
            } else if fila.contains(self.raton) && !self.arrastrando {
                s.fill_rect(fila, mezclar(p.texto, p.vista, 14));
            }
            let xi = area.x + nivel as i32 * SANGRIA;
            let color = mezclar(p.texto, p.vista, 170);
            if nd.carpeta {
                let icono = if nd.abierto { Icono::TrianguloAbajo } else { Icono::TrianguloDerecha };
                icono.dibujar(s, xi, y + (ALTO_FILA - 16) / 2, 16, color);
            }
            let propio = self.icono_de.and_then(|f| f(self.texto(x), nd.carpeta));
            let icono = propio.unwrap_or(if nd.carpeta { Icono::Carpeta } else { Icono::Documento });
            icono.dibujar(s, xi + SANGRIA, y + (ALTO_FILA - 16) / 2, 16, if nd.carpeta || propio.is_some() { p.acento } else { color });
            let t = core::str::from_utf8(self.texto(x)).unwrap_or("?");
            dibujar_texto_con(s, xi + SANGRIA + 20, y + dy, t, &self.fuente, nd.marca.color.unwrap_or(p.texto));
            // La letra de la marca, a la derecha (antes de la barra).
            if nd.marca.letra != '\0' {
                let mut b = [0u8; 4];
                let l = nd.marca.letra.encode_utf8(&mut b);
                let w = rustgraph_texto::ancho_texto_con(l, &self.fuente) as i32;
                dibujar_texto_con(s, area.right() as i32 - 14 - w, y + dy, l, &self.fuente, nd.marca.color.unwrap_or(p.texto_tenue));
            }
        }
        // La barra, si no entra todo.
        if total > vis {
            let alto = ((area.h as u64 * vis as u64 / total as u64) as u32).max(16).min(area.h);
            let y = area.y + ((area.h - alto) as u64 * self.desde as u64 / (total - vis) as u64) as i32;
            s.fill_rect(Rect::new(area.x + area.w as i32 - 6, y, 4, alto), mezclar(p.texto, p.vista, 70));
        }
        // Lo que se arrastra, junto al puntero.
        if let (true, Some((x, _))) = (self.arrastrando, self.apretado) {
            let t = core::str::from_utf8(self.texto(x)).unwrap_or("?");
            let w = rustgraph_texto::ancho_texto_con(t, &self.fuente) + 12;
            let r = Rect::new(self.raton.x + 12, self.raton.y + 8, w, ALTO_FILA as u32);
            s.fill_rect(r, mezclar(p.acento, p.vista, 90));
            dibujar_texto_con(s, r.x + 6, r.y + dy, t, &self.fuente, p.texto);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DOBLE_CLIC_NS;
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
        a.foco = true;
        a
    }

    fn clic(a: &mut Arbol, area: Rect, fila: i32, x: i32, t: u64) -> Option<AccionArbol> {
        a.ahora = t;
        let p = Point2D::new(area.x + x, area.y + fila * ALTO_FILA + 5);
        let r = a.procesar(&Evento::MouseClick(p), area).1;
        a.procesar(&Evento::MouseSuelto(p), area);
        r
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

    #[test]
    fn raton_y_teclado() {
        let (mut n, mut t) = (vec![NODO_VACIO; 16], vec![0u8; 256]);
        let mut a = ejemplo(&mut n, &mut t);
        let area = Rect::new(0, 0, 200, 10 * ALTO_FILA as u32);
        // Clic en el triángulo de «proyecto»: se abre.
        assert_eq!(clic(&mut a, area, 0, 4, 0), Some(AccionArbol::Alternar(0)));
        // Clic en el texto de «Cargo.toml» (fila 2): elegir; doble clic: abrir.
        assert_eq!(clic(&mut a, area, 2, 60, 1_000), Some(AccionArbol::Elegir(4)));
        assert_eq!(clic(&mut a, area, 2, 60, 1_000 + DOBLE_CLIC_NS / 2), Some(AccionArbol::Abrir(4)));
        // Teclado: arriba a «src», derecha la abre, abajo a «main.rs», Enter la abre.
        let tecla = |a: &mut Arbol, k| a.procesar(&Evento::TeclaPresionada(k), area).1;
        assert_eq!(tecla(&mut a, codigo::ARRIBA), Some(AccionArbol::Elegir(1)));
        assert_eq!(tecla(&mut a, codigo::DERECHA), Some(AccionArbol::Alternar(1)));
        assert_eq!(tecla(&mut a, codigo::DERECHA), Some(AccionArbol::Elegir(2)));
        assert_eq!(tecla(&mut a, codigo::ENTER), Some(AccionArbol::Abrir(2)));
        // Izquierda: al padre; otra vez: lo cierra.
        assert_eq!(tecla(&mut a, codigo::IZQUIERDA), Some(AccionArbol::Elegir(1)));
        assert_eq!(tecla(&mut a, codigo::IZQUIERDA), Some(AccionArbol::Alternar(1)));
        assert_eq!(a.total_filas(), 3);
        // Botón derecho.
        let p = Point2D::new(50, ALTO_FILA * 2 + 3);
        assert_eq!(a.procesar(&Evento::MouseAuxClick(p), area).1, Some(AccionArbol::Menu { nodo: Some(4), punto: p }));
    }

    #[test]
    fn arrastrar_y_soltar() {
        let (mut n, mut t) = (vec![NODO_VACIO; 16], vec![0u8; 256]);
        let mut a = ejemplo(&mut n, &mut t);
        let area = Rect::new(0, 0, 200, 10 * ALTO_FILA as u32);
        a.alternar(0);
        // «Cargo.toml» (fila 2) sobre la carpeta «src» (fila 1).
        let de = Point2D::new(60, 2 * ALTO_FILA + 5);
        a.procesar(&Evento::MouseClick(de), area);
        a.procesar(&Evento::MouseMove(Point2D::new(60, ALTO_FILA + 5)), area);
        let r = a.procesar(&Evento::MouseSuelto(Point2D::new(60, ALTO_FILA + 5)), area).1;
        assert_eq!(r, Some(AccionArbol::Soltar { nodo: 4, sobre: 1 }));
        // Una carpeta no se suelta dentro de sí misma.
        let de = Point2D::new(60, ALTO_FILA + 5);
        a.procesar(&Evento::MouseClick(de), area);
        a.procesar(&Evento::MouseMove(Point2D::new(60, 5)), area);
        a.procesar(&Evento::MouseMove(Point2D::new(60, ALTO_FILA + 6)), area);
        assert_eq!(a.procesar(&Evento::MouseSuelto(Point2D::new(60, ALTO_FILA + 6)), area).1, None);
        // Fuera del árbol: para la app.
        a.procesar(&Evento::MouseClick(Point2D::new(60, 2 * ALTO_FILA + 5)), area);
        a.procesar(&Evento::MouseMove(Point2D::new(500, 40)), area);
        assert_eq!(a.procesar(&Evento::MouseSuelto(Point2D::new(500, 40)), area).1, Some(AccionArbol::SoltarFuera { nodo: 4, punto: Point2D::new(500, 40) }));
        // Sin moverse no es arrastre.
        a.procesar(&Evento::MouseClick(de), area);
        assert_eq!(a.procesar(&Evento::MouseSuelto(de), area).1, None);
    }

    #[test]
    fn dibuja_dentro() {
        let (mut n, mut t) = (vec![NODO_VACIO; 16], vec![0u8; 256]);
        let mut a = ejemplo(&mut n, &mut t);
        a.alternar(0);
        a.alternar(1);
        a.elegir(3);
        let (w, h) = (300u32, 200u32);
        let mut px = vec![0x123456u32; (w * h) as usize];
        // SAFETY: `px` vive toda la prueba y mide w × h.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let area = Rect::new(20, 20, 200, 3 * ALTO_FILA as u32);
        a.dibujar(&s, &Paleta::oscura(), area, 0);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                assert!(area.contains(Point2D::new(x, y)) || px[(y as u32 * w + x as u32) as usize] == 0x123456);
            }
        }
        // Con 3 filas a la vista y 5 en total, la elegida (fila 3) se trae al tocar una tecla.
        a.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area);
        assert_eq!(a.elegido(), Some(4));
        assert_eq!(a.desde, 2);
    }

    #[test]
    fn con_un_clic_alcanza() {
        let mut nodos = [NODO_VACIO; 16];
        let mut textos = [0u8; 256];
        let mut a = Arbol::nuevo(&mut nodos, &mut textos);
        a.un_clic = true;
        let raiz = a.agregar(None, b"proyecto", true, 0).unwrap();
        let src = a.agregar(Some(raiz), b"src", true, 0).unwrap();
        a.agregar(Some(src), b"main.rs", false, 0).unwrap();
        a.alternar(raiz);
        let area = Rect::new(0, 0, 300, 300);
        let fila = |n: u32| Point2D::new(120, area.y + n as i32 * ALTO_FILA + ALTO_FILA / 2);
        // Clic en el nombre de «src» (no en el triángulo): se abre.
        assert_eq!(a.procesar(&Evento::MouseClick(fila(1)), area).1, Some(AccionArbol::Alternar(src)));
        assert!(a.nodo(src).unwrap().abierto);
        a.procesar(&Evento::MouseSuelto(fila(1)), area);
        // Clic en «main.rs»: se abre el archivo.
        assert_eq!(a.procesar(&Evento::MouseClick(fila(2)), area).1, Some(AccionArbol::Abrir(2)));
        a.procesar(&Evento::MouseSuelto(fila(2)), area);
        // Otro clic en «src»: se cierra (dos clics seguidos no se anulan).
        assert_eq!(a.procesar(&Evento::MouseClick(fila(1)), area).1, Some(AccionArbol::Alternar(src)));
        assert!(!a.nodo(src).unwrap().abierto);
    }
}
