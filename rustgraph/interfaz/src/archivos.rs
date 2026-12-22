//! Diálogo de archivos: abrir, guardar como y elegir una carpeta (la de un proyecto).
//!
//! Lista carpetas con `kernel` (sin libc), carpetas primero, filtra
//! por extensión, oculta los archivos que empiezan con '.', tiene lugares
//! rápidos (inicio, USB…) y, al guardar, agrega la extensión si falta y avisa
//! si el archivo ya existe. Los nombres van a un banco fijo de bytes.

use crate::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use bus::Evento;
use kernel::{self as k, Errno, Ruta, TipoEntrada};
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Entradas que conviene darle (las que lista una carpeta grande).
pub const MAX_ENTRADAS: usize = 2048;
/// Bytes de nombres que conviene darle (48 bytes por entrada en promedio).
pub const BANCO_NOMBRES: usize = 96 * 1024;
const ALTO_FILA: i32 = 30;
const ALTO_TITULO: i32 = 48;
const ALTO_RUTA: i32 = 40;
const ANCHO_LUGARES: i32 = 170;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModoDialogo {
    Abrir,
    Guardar,
    /// Elegir una carpeta: se muestran solo carpetas; «Abrir esta carpeta» elige la que se
    /// está mirando (para entrar a otra, doble clic o Enter).
    Carpeta,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaDialogo {
    /// Ruta elegida en `ruta_elegida()`; `elegida_existe()` dice si ya existe.
    Aceptar,
    Cancelar,
}

/// Acceso rápido a una carpeta (registro fijo).
#[derive(Copy, Clone, Debug)]
pub struct Lugar {
    nombre: [u8; 32],
    n_nombre: u8,
    ruta: [u8; 256],
    n_ruta: u16,
}

impl Lugar {
    /// `None` si el nombre o la ruta no entran.
    pub fn nuevo(nombre: &str, ruta: &[u8]) -> Option<Lugar> {
        let ruta = ruta.strip_suffix(b"\0").unwrap_or(ruta);
        if nombre.len() > 32 || ruta.len() > 256 {
            return None;
        }
        let mut l = Lugar { nombre: [0; 32], n_nombre: nombre.len() as u8, ruta: [0; 256], n_ruta: ruta.len() as u16 };
        l.nombre[..nombre.len()].copy_from_slice(nombre.as_bytes());
        l.ruta[..ruta.len()].copy_from_slice(ruta);
        Some(l)
    }
    pub fn nombre(&self) -> &str {
        core::str::from_utf8(&self.nombre[..self.n_nombre as usize]).unwrap_or("")
    }
    pub fn ruta(&self) -> &[u8] {
        &self.ruta[..self.n_ruta as usize]
    }
}

pub const MAX_LUGARES: usize = 8;

/// Un renglón de la lista: dónde está su nombre en el banco y si es carpeta. Quien llama da
/// cuántos quiere ([`MAX_ENTRADAS`] conviene); sus campos son del diálogo.
#[derive(Copy, Clone, Debug, Default)]
pub struct Entrada {
    ini: u32,
    largo: u16,
    carpeta: bool,
}

/// El diálogo. Los nombres y las entradas viven en la memoria que da quien llama
/// ([`DialogoArchivo::nuevo`]); si una carpeta tiene más, la lista dice `truncado`.
pub struct DialogoArchivo<'a> {
    pub modo: ModoDialogo,
    pub titulo: &'static str,
    /// Extensiones aceptadas sin punto ("nc"); vacío = todas.
    pub extensiones: &'static [&'static str],
    lugares: [Option<Lugar>; MAX_LUGARES],
    pub teclado: Teclado,
    carpeta: Ruta,
    banco: &'a mut [u8],
    n_banco: usize,
    entradas: &'a mut [Entrada],
    n: usize,
    /// Hubo más entradas de las que entran.
    pub truncado: bool,
    elegida: Option<usize>,
    primera: usize,
    nombre: CampoLinea,
    error: Option<Errno>,
    resultado: Ruta,
    existe: bool,
    area: Rect,
    hover: Option<Boton>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Boton {
    Aceptar,
    Cancelar,
    Subir,
}

fn minuscula(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// Orden: carpetas primero, luego nombre sin distinguir mayúsculas.
fn antes(banco: &[u8], a: &Entrada, b: &Entrada) -> bool {
    if a.carpeta != b.carpeta {
        return a.carpeta;
    }
    let na = &banco[a.ini as usize..a.ini as usize + a.largo as usize];
    let nb = &banco[b.ini as usize..b.ini as usize + b.largo as usize];
    na.iter().map(|&c| minuscula(c)).lt(nb.iter().map(|&c| minuscula(c)))
}

impl<'a> DialogoArchivo<'a> {
    /// `nombres` (bytes, [`BANCO_NOMBRES`] conviene) y `entradas` ([`MAX_ENTRADAS`] conviene) los
    /// da quien llama: es lo grande del diálogo.
    pub fn nuevo(modo: ModoDialogo, titulo: &'static str, nombres: &'a mut [u8], entradas: &'a mut [Entrada]) -> Self {
        Self {
            modo,
            titulo,
            extensiones: &[],
            lugares: [None; MAX_LUGARES],
            teclado: Teclado::default(),
            carpeta: Ruta::vacia(),
            banco: nombres,
            n_banco: 0,
            entradas,
            n: 0,
            truncado: false,
            elegida: None,
            primera: 0,
            nombre: CampoLinea::nuevo(),
            error: None,
            resultado: Ruta::vacia(),
            existe: false,
            area: Rect::new(0, 0, 0, 0),
            hover: None,
        }
    }

    /// Agrega un lugar rápido. `false` si no hay lugar o no entra.
    pub fn agregar_lugar(&mut self, nombre: &str, ruta: &[u8]) -> bool {
        match (self.lugares.iter_mut().find(|l| l.is_none()), Lugar::nuevo(nombre, ruta)) {
            (Some(hueco), Some(l)) => {
                *hueco = Some(l);
                true
            }
            _ => false,
        }
    }

    pub fn carpeta(&self) -> &[u8] {
        self.carpeta.como_bytes()
    }

    pub fn ruta_elegida(&self) -> &[u8] {
        self.resultado.con_cero()
    }

    pub const fn elegida_existe(&self) -> bool {
        self.existe
    }

    /// Lo escrito en el campo del nombre (antes de aceptar).
    pub fn nombre_escrito(&self) -> &str {
        self.nombre.texto()
    }

    /// Nombre propuesto (al guardar). `false` si no entró entero en el campo (255 bytes): queda
    /// lo que entra.
    pub fn fijar_nombre(&mut self, nombre: &str) -> bool {
        self.nombre.fijar(nombre)
    }

    pub fn nombre_entrada(&self, i: usize) -> &[u8] {
        let e = self.entradas[i];
        &self.banco[e.ini as usize..e.ini as usize + e.largo as usize]
    }

    pub const fn cantidad(&self) -> usize {
        self.n
    }

    fn acepta_extension(&self, nombre: &[u8]) -> bool {
        if self.extensiones.is_empty() {
            return true;
        }
        let Some(p) = nombre.iter().rposition(|&c| c == b'.') else { return false };
        let ext = &nombre[p + 1..];
        self.extensiones.iter().any(|e| e.len() == ext.len() && e.bytes().zip(ext).all(|(a, &b)| minuscula(a) == minuscula(b)))
    }

    /// Abre (lista) una carpeta. Con error, la lista queda vacía y se muestra.
    pub fn abrir_en(&mut self, ruta: &[u8]) -> Result<(), Errno> {
        let nueva = Ruta::de(ruta)?;
        self.n = 0;
        self.n_banco = 0;
        self.truncado = false;
        self.elegida = None;
        self.primera = 0;
        self.carpeta = nueva;
        let entradas = &mut *self.entradas;
        let banco = &mut *self.banco;
        let (max_entradas, max_banco) = (entradas.len(), banco.len());
        let mut n = 0;
        let mut n_banco = 0;
        let mut truncado = false;
        let extensiones_ok = |nombre: &[u8]| -> bool {
            if self.extensiones.is_empty() {
                return true;
            }
            let Some(p) = nombre.iter().rposition(|&c| c == b'.') else { return false };
            let ext = &nombre[p + 1..];
            self.extensiones.iter().any(|e| e.len() == ext.len() && e.bytes().zip(ext).all(|(a, &b)| minuscula(a) == minuscula(b)))
        };
        let r = k::listar_carpeta(self.carpeta.con_cero(), |nombre, tipo| {
            if nombre.first() == Some(&b'.') {
                return;
            }
            // Los enlaces y "otros" se muestran como archivo; las carpetas siempre. Al elegir una
            // carpeta los archivos también se ven (apagados), para saber dónde se está.
            let carpeta = tipo == TipoEntrada::Carpeta;
            if !carpeta && !extensiones_ok(nombre) {
                return;
            }
            if n == max_entradas || n_banco + nombre.len() > max_banco || nombre.len() > u16::MAX as usize {
                truncado = true;
                return;
            }
            banco[n_banco..n_banco + nombre.len()].copy_from_slice(nombre);
            entradas[n] = Entrada { ini: n_banco as u32, largo: nombre.len() as u16, carpeta };
            n_banco += nombre.len();
            n += 1;
        });
        // Orden por inserción (una vez por carpeta).
        for i in 1..n {
            let e = entradas[i];
            let mut j = i;
            while j > 0 && antes(banco, &e, &entradas[j - 1]) {
                entradas[j] = entradas[j - 1];
                j -= 1;
            }
            entradas[j] = e;
        }
        self.n = n;
        self.n_banco = n_banco;
        self.truncado = truncado;
        self.error = r.err();
        r
    }

    /// Sube a la carpeta padre.
    pub fn subir(&mut self) -> Result<(), Errno> {
        let actual = self.carpeta.como_bytes();
        let fin = actual.iter().rposition(|&c| c == b'/').unwrap_or(0);
        let mut padre = Ruta::de(if fin == 0 { b"/" } else { &actual[..fin] })?;
        let _ = &mut padre;
        let p = padre.clone();
        self.abrir_en(p.como_bytes())
    }

    /// Un archivo cuando se elige una carpeta: se ve, apagado, pero no se elige.
    fn solo_mirar(&self, i: usize) -> bool {
        self.modo == ModoDialogo::Carpeta && !self.entradas[i].carpeta
    }

    /// Entra a la carpeta `i` o, si es archivo, lo elige.
    fn activar(&mut self, i: usize) -> Option<RespuestaDialogo> {
        let e = self.entradas[i];
        if e.carpeta {
            let mut r = self.carpeta.clone();
            let mut nombre = [0u8; 256];
            let largo = (e.largo as usize).min(255);
            nombre[..largo].copy_from_slice(&self.banco[e.ini as usize..e.ini as usize + largo]);
            if r.unir(&nombre[..largo]).is_ok() {
                let destino = r.clone();
                let _ = self.abrir_en(destino.como_bytes());
            }
            None
        } else {
            if let Ok(t) = core::str::from_utf8(self.nombre_entrada(i)) {
                let mut tmp = [0u8; 255];
                let l = t.len().min(255);
                tmp[..l].copy_from_slice(&t.as_bytes()[..l]);
                self.nombre.fijar(core::str::from_utf8(&tmp[..l]).unwrap_or(""));
            }
            self.aceptar()
        }
    }

    /// Arma la ruta final. `None` si no hay nombre.
    fn aceptar(&mut self) -> Option<RespuestaDialogo> {
        if self.modo == ModoDialogo::Carpeta {
            // La carpeta que se está mirando.
            self.existe = k::estado(self.carpeta.con_cero()).is_ok();
            if !self.existe {
                return None;
            }
            self.resultado = self.carpeta.clone();
            return Some(RespuestaDialogo::Aceptar);
        }
        if self.modo == ModoDialogo::Abrir {
            if let Some(i) = self.elegida.filter(|&i| !self.entradas[i].carpeta) {
                let mut nombre = [0u8; 256];
                let n = self.nombre_entrada(i).len().min(255);
                nombre[..n].copy_from_slice(&self.nombre_entrada(i)[..n]);
                self.nombre.fijar(core::str::from_utf8(&nombre[..n]).unwrap_or(""));
            }
        }
        let nombre = self.nombre.texto();
        if nombre.trim().is_empty() {
            return None;
        }
        let mut r = self.carpeta.clone();
        r.unir(nombre.as_bytes()).ok()?;
        if self.modo == ModoDialogo::Guardar && !self.extensiones.is_empty() && !self.acepta_extension(nombre.as_bytes()) {
            r.agregar(b".").ok()?;
            r.agregar(self.extensiones[0].as_bytes()).ok()?;
        }
        self.existe = k::estado(r.con_cero()).is_ok();
        if self.modo == ModoDialogo::Abrir && !self.existe {
            return None;
        }
        self.resultado = r;
        Some(RespuestaDialogo::Aceptar)
    }

    // ── Geometría ────────────────────────────────────────────────────

    fn rect_lista(&self) -> Rect {
        let a = self.area;
        let abajo = if self.modo == ModoDialogo::Guardar { ALTO_CAMPO as i32 + 24 } else { 12 };
        Rect::new(a.x + ANCHO_LUGARES, a.y + ALTO_TITULO + ALTO_RUTA, (a.w as i32 - ANCHO_LUGARES - 12).max(0) as u32, (a.h as i32 - ALTO_TITULO - ALTO_RUTA - abajo).max(0) as u32)
    }

    fn rect_boton(&self, b: Boton) -> Rect {
        let a = self.area;
        match b {
            Boton::Aceptar => {
                let w = ancho_texto_con(self.texto_aceptar(), &Fuente::NORMAL) as i32 + 28;
                let w = w.max(100);
                Rect::new(a.right() as i32 - 12 - w, a.y + 8, w as u32, 32)
            }
            Boton::Cancelar => Rect::new(a.x + 12, a.y + 8, 100, 32),
            Boton::Subir => Rect::new(a.x + ANCHO_LUGARES, a.y + ALTO_TITULO + 4, 32, 32),
        }
    }

    fn texto_aceptar(&self) -> &'static str {
        match self.modo {
            ModoDialogo::Abrir => "Abrir",
            ModoDialogo::Guardar => "Guardar",
            ModoDialogo::Carpeta => "Abrir esta carpeta",
        }
    }

    fn rect_nombre(&self) -> Rect {
        let l = self.rect_lista();
        Rect::new(l.x + 80, l.bottom() as i32 + 12, l.w.saturating_sub(80), ALTO_CAMPO)
    }

    fn filas_visibles(&self) -> usize {
        (self.rect_lista().h as i32 / ALTO_FILA).max(1) as usize
    }

    fn mostrar_elegida(&mut self) {
        if let Some(i) = self.elegida {
            let vis = self.filas_visibles();
            if i < self.primera {
                self.primera = i;
            } else if i >= self.primera + vis {
                self.primera = i + 1 - vis;
            }
        }
    }

    fn boton_en(&self, p: Point2D) -> Option<Boton> {
        [Boton::Aceptar, Boton::Cancelar, Boton::Subir].into_iter().find(|&b| self.rect_boton(b).contains(p))
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Devuelve `(redibujar, respuesta)`. El diálogo es modal: el llamante le
    /// pasa todos los eventos mientras está abierto.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaDialogo>) {
        self.area = area;
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.boton_en(p);
                let c = h != self.hover;
                self.hover = h;
                (c, None)
            }
            Evento::MouseClick(p) => {
                match self.boton_en(p) {
                    Some(Boton::Aceptar) => return (true, self.aceptar()),
                    Some(Boton::Cancelar) => return (true, Some(RespuestaDialogo::Cancelar)),
                    Some(Boton::Subir) => {
                        let _ = self.subir();
                        return (true, None);
                    }
                    None => {}
                }
                // Lugares.
                for (i, l) in self.lugares.iter().flatten().enumerate() {
                    let r = Rect::new(self.area.x + 8, self.area.y + ALTO_TITULO + ALTO_RUTA + i as i32 * ALTO_FILA, (ANCHO_LUGARES - 16) as u32, ALTO_FILA as u32);
                    if r.contains(p) {
                        let ruta = *l;
                        let _ = self.abrir_en(ruta.ruta());
                        return (true, None);
                    }
                }
                self.nombre.foco = self.modo == ModoDialogo::Guardar && self.rect_nombre().contains(p);
                let lista = self.rect_lista();
                if lista.contains(p) {
                    let i = self.primera + ((p.y - lista.y) / ALTO_FILA) as usize;
                    // Al elegir una carpeta, los archivos solo se miran.
                    if i < self.n && !self.solo_mirar(i) {
                        // Segundo clic sobre la elegida = abrir (doble clic).
                        if self.elegida == Some(i) {
                            return (true, self.activar(i));
                        }
                        self.elegida = Some(i);
                        if self.modo == ModoDialogo::Guardar && !self.entradas[i].carpeta {
                            if let Ok(t) = core::str::from_utf8(self.nombre_entrada(i)) {
                                let mut tmp = [0u8; 255];
                                let l = t.len().min(255);
                                tmp[..l].copy_from_slice(&t.as_bytes()[..l]);
                                self.nombre.fijar(core::str::from_utf8(&tmp[..l]).unwrap_or(""));
                            }
                        }
                    }
                }
                (true, None)
            }
            Evento::Rueda(d) => {
                let max = self.n.saturating_sub(self.filas_visibles());
                self.primera = (self.primera as i64 - 3 * d as i64).clamp(0, max as i64) as usize;
                (true, None)
            }
            Evento::TeclaLiberada(t) => {
                self.teclado.registrar(t, false);
                (false, None)
            }
            Evento::TeclaPresionada(t) => {
                if self.teclado.registrar(t, true) {
                    return (false, None);
                }
                match t {
                    codigo::ESC => (true, Some(RespuestaDialogo::Cancelar)),
                    codigo::ABAJO | codigo::ARRIBA if self.n > 0 => {
                        let i = self.elegida.map_or(0, |i| if t == codigo::ABAJO { (i + 1).min(self.n - 1) } else { i.saturating_sub(1) });
                        self.elegida = Some(i);
                        self.mostrar_elegida();
                        (true, None)
                    }
                    codigo::ENTER | codigo::KP_ENTER => match self.elegida {
                        Some(i) if self.entradas[i].carpeta && !self.nombre.foco => (true, self.activar(i)),
                        _ => (true, self.aceptar()),
                    },
                    codigo::RETROCESO if !self.nombre.foco => {
                        let _ = self.subir();
                        (true, None)
                    }
                    _ if self.nombre.foco => (self.nombre.tecla(t, &self.teclado.clone()), None),
                    _ => {
                        // Buscar por la primera letra.
                        if let Some(c) = self.teclado.caracter(t).filter(|c| c.is_ascii_alphanumeric()) {
                            let c = c.to_ascii_lowercase() as u8;
                            let desde = self.elegida.map_or(0, |i| i + 1);
                            let hallada = (desde..self.n).chain(0..desde).find(|&i| self.nombre_entrada(i).first().map(|&b| minuscula(b)) == Some(c));
                            if let Some(i) = hallada {
                                self.elegida = Some(i);
                                self.mostrar_elegida();
                                return (true, None);
                            }
                        }
                        (false, None)
                    }
                }
            }
            _ => (false, None),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = area;
        let negro = Rgb::new(0, 0, 0);
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: negro, alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);

        // Título y botones.
        let w = ancho_texto_con(self.titulo, &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + (area.w as i32 - w) / 2, area.y + 14, self.titulo, &Fuente::NEGRITA, p.texto);
        let boton = |b: Boton, texto: &str, sugerido: bool| {
            let r = self.rect_boton(b);
            let fondo = match (sugerido, self.hover == Some(b)) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let tw = ancho_texto_con(texto, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - tw) / 2, r.y + 7, texto, &Fuente::NORMAL, if sugerido { p.sobre_acento } else { p.texto });
        };
        boton(Boton::Cancelar, "Cancelar", false);
        boton(Boton::Aceptar, self.texto_aceptar(), true);
        s.fill_rect(Rect::new(area.x, area.y + ALTO_TITULO - 1, area.w, 1), p.borde());

        // Ruta actual con botón "subir".
        let sub = self.rect_boton(Boton::Subir);
        if self.hover == Some(Boton::Subir) {
            s.fill_rounded_rect(sub, 6, p.control_hover());
        }
        Icono::Arriba.dibujar_centrado(s, sub.centro().x, sub.centro().y, 18, p.texto);
        let ruta = core::str::from_utf8(self.carpeta.como_bytes()).unwrap_or("?");
        dibujar_texto_con(s, sub.right() as i32 + 8, area.y + ALTO_TITULO + 11, ruta, &Fuente::NORMAL, p.texto_tenue);

        // Lugares.
        for (i, l) in self.lugares.iter().flatten().enumerate() {
            let y = area.y + ALTO_TITULO + ALTO_RUTA + i as i32 * ALTO_FILA;
            let activo = self.carpeta.como_bytes() == l.ruta();
            if activo {
                s.fill_rounded_rect(Rect::new(area.x + 8, y, (ANCHO_LUGARES - 16) as u32, ALTO_FILA as u32), 6, p.control());
            }
            Icono::Carpeta.dibujar(s, area.x + 16, y + 7, 16, p.texto);
            dibujar_texto_con(s, area.x + 40, y + 6, l.nombre(), &Fuente::NORMAL, p.texto);
        }

        // Lista.
        let lista = self.rect_lista();
        s.fill_rounded_rect(lista, 8, p.vista);
        let sl = s.con_recorte(lista);
        if let Some(e) = self.error {
            let mut b = [0u8; 12];
            let n = rustgraph_texto::u32_a_dec(e.0.unsigned_abs(), &mut b);
            dibujar_texto_con(&sl, lista.x + 12, lista.y + 10, "No se pudo abrir la carpeta (error", &Fuente::NORMAL, p.destructivo);
            let x = lista.x + 12 + ancho_texto_con("No se pudo abrir la carpeta (error ", &Fuente::NORMAL) as i32;
            dibujar_texto_con(&sl, x, lista.y + 10, core::str::from_utf8(&b[..n]).unwrap_or(""), &Fuente::NORMAL, p.destructivo);
        }
        let vis = self.filas_visibles();
        for fila in 0..vis {
            let i = self.primera + fila;
            if i >= self.n {
                break;
            }
            let y = lista.y + fila as i32 * ALTO_FILA;
            let r = Rect::new(lista.x + 4, y + 1, lista.w.saturating_sub(8), (ALTO_FILA - 2) as u32);
            if self.elegida == Some(i) {
                sl.fill_rounded_rect(r, 6, mezclar(p.acento, p.vista, 90));
            }
            let icono = if self.entradas[i].carpeta { Icono::Carpeta } else { Icono::Documento };
            let color = if self.solo_mirar(i) { p.texto_tenue } else { p.texto };
            icono.dibujar(&sl, r.x + 8, y + 7, 16, color);
            let nombre = core::str::from_utf8(self.nombre_entrada(i)).unwrap_or("(nombre no UTF-8)");
            dibujar_texto_con(&sl, r.x + 34, y + 6, nombre, &Fuente::NORMAL, color);
        }
        if self.truncado {
            dibujar_texto_con(&sl, lista.x + 12, lista.bottom() as i32 - 24, "(hay más archivos de los que se muestran)", &Fuente::PEQUENA, p.texto_tenue);
        }

        // Nombre (al guardar).
        if self.modo == ModoDialogo::Guardar {
            let r = self.rect_nombre();
            dibujar_texto_con(s, lista.x, r.y + 8, "Nombre:", &Fuente::NORMAL, p.texto);
            self.nombre.dibujar(s, p, r, "pieza.nc");
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;
    use std::vec::Vec;

    struct Tmp(String);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn carpeta(nombre: &str) -> Tmp {
        let d = std::format!("{}/rg-dialogo-{}-{}", std::env::temp_dir().display(), nombre, std::process::id());
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(std::format!("{d}/Programas")).unwrap();
        std::fs::create_dir_all(std::format!("{d}/archivo_viejo")).unwrap();
        for f in ["pieza.NC", "brida.ngc", "notas.txt", ".oculto.nc", "Árbol.nc"] {
            std::fs::write(std::format!("{d}/{f}"), b"G0 X0\n").unwrap();
        }
        std::fs::write(std::format!("{d}/Programas/tapa.nc"), b"G0\n").unwrap();
        Tmp(d)
    }

    fn nombres(d: &DialogoArchivo) -> std::vec::Vec<String> {
        (0..d.cantidad()).map(|i| String::from_utf8(d.nombre_entrada(i).to_vec()).unwrap()).collect()
    }

    const EXT: &[&str] = &["nc", "ngc"];
    fn area() -> Rect {
        Rect::new(100, 100, 800, 500)
    }

    #[test]
    fn lista_filtra_y_ordena() {
        let t = carpeta("lista");
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir programa", Vec::leak(std::vec![0u8; BANCO_NOMBRES]), Vec::leak(std::vec![Entrada::default(); MAX_ENTRADAS]));
        d.extensiones = EXT;
        d.abrir_en(t.0.as_bytes()).unwrap();
        assert_eq!(nombres(&d), ["archivo_viejo", "Programas", "brida.ngc", "pieza.NC", "Árbol.nc"]);
        assert!(d.abrir_en(b"/no/existe").is_err());
        assert_eq!(d.cantidad(), 0);
    }

    #[test]
    fn navegar_y_abrir_con_teclado() {
        let t = carpeta("navegar");
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir", Vec::leak(std::vec![0u8; BANCO_NOMBRES]), Vec::leak(std::vec![Entrada::default(); MAX_ENTRADAS]));
        d.extensiones = EXT;
        d.abrir_en(t.0.as_bytes()).unwrap();
        // Bajar hasta "Programas" (la segunda) y entrar.
        d.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        d.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        d.procesar(&Evento::TeclaPresionada(codigo::ENTER), area());
        assert!(d.carpeta().ends_with(b"/Programas"));
        assert_eq!(nombres(&d), ["tapa.nc"]);
        d.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area());
        let (_, r) = d.procesar(&Evento::TeclaPresionada(codigo::ENTER), area());
        assert_eq!(r, Some(RespuestaDialogo::Aceptar));
        assert!(d.ruta_elegida().ends_with(b"/Programas/tapa.nc\0"));
        assert!(d.elegida_existe());
        // Retroceso sube de carpeta; Esc cancela.
        d.procesar(&Evento::TeclaPresionada(codigo::RETROCESO), area());
        assert_eq!(d.carpeta(), t.0.as_bytes());
        assert_eq!(d.procesar(&Evento::TeclaPresionada(codigo::ESC), area()).1, Some(RespuestaDialogo::Cancelar));
    }

    #[test]
    fn guardar_agrega_extension_y_avisa_si_existe() {
        let t = carpeta("guardar");
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Guardar, "Guardar como", Vec::leak(std::vec![0u8; BANCO_NOMBRES]), Vec::leak(std::vec![Entrada::default(); MAX_ENTRADAS]));
        d.extensiones = EXT;
        d.abrir_en(t.0.as_bytes()).unwrap();
        d.fijar_nombre("nueva_pieza");
        d.area = area();
        let acepta = d.rect_boton(Boton::Aceptar).centro();
        assert_eq!(d.procesar(&Evento::MouseClick(acepta), area()).1, Some(RespuestaDialogo::Aceptar));
        assert!(d.ruta_elegida().ends_with(b"/nueva_pieza.nc\0"));
        assert!(!d.elegida_existe());
        d.fijar_nombre("brida.ngc");
        d.procesar(&Evento::MouseClick(acepta), area());
        assert!(d.elegida_existe(), "hay que preguntar antes de sobrescribir");
        // Sin nombre no acepta.
        d.fijar_nombre("  ");
        assert_eq!(d.procesar(&Evento::MouseClick(acepta), area()).1, None);
    }

    #[test]
    fn doble_clic_y_dibujo_dentro_del_area() {
        let t = carpeta("clic");
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir", Vec::leak(std::vec![0u8; BANCO_NOMBRES]), Vec::leak(std::vec![Entrada::default(); MAX_ENTRADAS]));
        d.extensiones = EXT;
        d.abrir_en(t.0.as_bytes()).unwrap();
        d.area = area();
        let l = d.rect_lista();
        let fila_pieza = Point2D::new(l.x + 50, l.y + 3 * ALTO_FILA + 10);
        assert_eq!(d.procesar(&Evento::MouseClick(fila_pieza), area()).1, None);
        assert_eq!(d.procesar(&Evento::MouseClick(fila_pieza), area()).1, Some(RespuestaDialogo::Aceptar));
        assert!(d.ruta_elegida().ends_with(b"/pieza.NC\0"));

        let (w, h) = (1000u32, 700u32);
        let mut px = std::vec![0x00ABCDEFu32; (w * h) as usize];
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        d.dibujar(&s, &Paleta::clara(), area());
        // La sombra puede salir un poco del área, pero nada lejos de ella.
        let margen = area().outset(40);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if !margen.contains(Point2D::new(x, y)) {
                    assert_eq!(px[(y as u32 * w + x as u32) as usize], 0x00ABCDEF);
                }
            }
        }
    }

    #[test]
    fn elegir_una_carpeta_de_proyecto() {
        let t = carpeta("proyecto");
        std::fs::create_dir_all(std::format!("{}/lincat/src", t.0)).unwrap();
        std::fs::create_dir_all(std::format!("{}/otro", t.0)).unwrap();
        std::fs::write(std::format!("{}/notas.txt", t.0), b"x").unwrap();
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Carpeta, "Abrir carpeta de proyecto", Vec::leak(std::vec![0u8; BANCO_NOMBRES]), Vec::leak(std::vec![Entrada::default(); MAX_ENTRADAS]));
        d.abrir_en(t.0.as_bytes()).unwrap();
        // Las carpetas primero; los archivos también se ven (apagados), pero no se eligen.
        let todos = nombres(&d);
        assert!(todos.iter().any(|n| n == "notas.txt"), "{todos:?}");
        let i = todos.iter().position(|n| n == "notas.txt").unwrap();
        assert!(d.solo_mirar(i));
        let lista = d.rect_lista();
        let fila = Point2D::new(lista.x + 40, lista.y + (i - d.primera) as i32 * ALTO_FILA + 5);
        d.procesar(&Evento::MouseClick(fila), area());
        assert_eq!(d.elegida, None, "un archivo no se elige al buscar una carpeta");
        // Bajar hasta «lincat», entrar con Enter y elegirla con el botón.
        let a = area();
        d.procesar(&Evento::TeclaPresionada(codigo::ABAJO), a);
        d.procesar(&Evento::TeclaPresionada(codigo::ABAJO), a);
        d.procesar(&Evento::TeclaPresionada(codigo::ENTER), a);
        assert_eq!(nombres(&d), ["src"]);
        let b = d.rect_boton(Boton::Aceptar);
        let (_, r) = d.procesar(&Evento::MouseClick(b.centro()), a);
        assert_eq!(r, Some(RespuestaDialogo::Aceptar));
        let elegida = d.ruta_elegida();
        assert_eq!(&elegida[..elegida.len() - 1], std::format!("{}/lincat", t.0).as_bytes());
        assert!(b.w > 100, "el botón entra con su texto");
    }
}
