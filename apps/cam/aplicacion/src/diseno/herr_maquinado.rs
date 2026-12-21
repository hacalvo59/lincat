//! La herramienta de cada maquinado del trabajo.
//!
//! - Cada maquinado guarda su número T (0 = la que elija el proceso: la fresa
//!   activa o la primera fresa de la biblioteca).
//! - Una clase (mismo tipo y profundidad en el sketch) es una operación del
//!   proceso: su herramienta es la del primer maquinado que tenga una.
//! - Una fresa sirve para todo; una broca, solo para agujeros de su diámetro
//!   (se perforan en vez de fresarse).

use super::*;
use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::herramienta::{CorteLateral, TipoHerramienta};

/// Diferencia de diámetro que todavía es «el mismo» (mm).
const TOLERANCIA_DIAMETRO: Q64 = Q64::de_fraccion(1, 100);

/// Número T de cada maquinado de cada hoja (0 = automática).
#[derive(Copy, Clone)]
pub(super) struct HerrMaquinados([[u8; extrusion::MAX_EXTRUSIONES]; MAX_HOJAS]);

impl HerrMaquinados {
    pub const NINGUNA: HerrMaquinados = HerrMaquinados([[0; extrusion::MAX_EXTRUSIONES]; MAX_HOJAS]);

    pub fn de(&self, h: usize, k: usize) -> u8 {
        self.0[h][k]
    }

    pub fn poner(&mut self, h: usize, k: usize, t: u8) {
        self.0[h][k] = t;
    }
}

/// Lo que el trabajo necesita saber de una herramienta.
#[derive(Copy, Clone)]
pub struct HerrCorta {
    pub t: u8,
    pub nombre: cam_biblioteca::nombre::Nombre,
    pub diametro: Q64,
    /// Corta de costado: sirve para cualquier maquinado.
    pub fresa: bool,
    /// Solo baja: sirve para agujeros de su diámetro.
    pub broca: bool,
}

/// Copia corta de la biblioteca (las T de 1 a 255).
#[derive(Copy, Clone)]
pub(super) struct ListaHerr {
    lista: [Option<HerrCorta>; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS],
    n: usize,
    /// La que se usa si el maquinado no dice (0 = ninguna fresa).
    auto: u8,
}

impl ListaHerr {
    pub const VACIA: ListaHerr = ListaHerr { lista: [None; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS], n: 0, auto: 0 };

    pub fn buscar(&self, t: u8) -> Option<HerrCorta> {
        self.lista[..self.n].iter().flatten().copied().find(|h| h.t == t)
    }

    fn iter(&self) -> impl Iterator<Item = HerrCorta> + '_ {
        self.lista[..self.n].iter().flatten().copied()
    }
}

impl Diseno<'_> {
    /// Las herramientas que se ofrecen (se llama al cargar o cambiar la biblioteca).
    pub fn fijar_herramientas(&mut self, b: &Biblioteca) {
        let mut l = ListaHerr::VACIA;
        for f in b.iter() {
            let Ok(t) = u8::try_from(f.numero_t) else { continue };
            if t == 0 || l.n == l.lista.len() {
                continue;
            }
            let h = f.herramienta;
            let fresa = h.corte_lateral == CorteLateral::Si && h.tipo == TipoHerramienta::Fresa;
            let broca = h.tipo == TipoHerramienta::Broca;
            l.lista[l.n] = Some(HerrCorta { t, nombre: h.nombre, diametro: h.diametro, fresa, broca });
            l.n += 1;
        }
        // Como el proceso: la activa si es fresa; si no, la primera fresa.
        let activa = b.activa.and_then(|t| u8::try_from(t).ok()).and_then(|t| l.buscar(t)).filter(|h| h.fresa);
        l.auto = activa.or_else(|| l.iter().find(|h| h.fresa)).map_or(0, |h| h.t);
        self.lista_herr = l;
    }

    /// El número T guardado de la clase de `k` (0 = automática).
    pub(super) fn herr_clase(&self, h: usize, k: usize) -> u8 {
        let c = self.croquis_de_hoja(h);
        (0..c.n_extrusiones).filter(|&j| c.extrusiones[j].viva && self.misma_clase(h, j, k)).map(|j| self.herr_maq.de(h, j)).find(|&t| t != 0).unwrap_or(0)
    }

    /// Pone `t` a toda la clase de `k`.
    pub(super) fn poner_herr_clase(&mut self, h: usize, k: usize, t: u8) {
        let n = self.croquis_de_hoja(h).n_extrusiones;
        for j in 0..n {
            if self.croquis_de_hoja(h).extrusiones[j].viva && self.misma_clase(h, j, k) {
                self.herr_maq.poner(h, j, t);
            }
        }
    }

    /// El radio común de los agujeros de la clase de `k` (`None`: no son todos
    /// círculos del mismo radio).
    fn radio_clase(&self, h: usize, k: usize) -> Option<Q64> {
        let c = self.croquis_de_hoja(h);
        if c.extrusiones[k].tipo != TipoExtrusion::Corte {
            return None;
        }
        let radio = |j: usize| if let Forma::Circulo { r, .. } = c.forma(c.extrusiones[j].semilla) { Some(r) } else { None };
        let r = radio(k)?;
        (0..c.n_extrusiones).filter(|&j| c.extrusiones[j].viva && self.misma_clase(h, j, k)).all(|j| radio(j) == Some(r)).then_some(r)
    }

    /// ¿Sirve `herr` para agujeros de radio `radio` (o para cualquier contorno)?
    fn herr_sirve(herr: &HerrCorta, radio: Option<Q64>) -> bool {
        herr.fresa || (herr.broca && radio.is_some_and(|r| ((r + r) - herr.diametro).abs() <= TOLERANCIA_DIAMETRO))
    }

    /// La herramienta con la que se hace la clase de `k`: la guardada si
    /// existe y sirve; si no, la automática.
    pub fn herr_efectiva(&self, h: usize, k: usize) -> Option<HerrCorta> {
        let radio = self.radio_clase(h, k);
        let guardada = self.lista_herr.buscar(self.herr_clase(h, k)).filter(|x| Self::herr_sirve(x, radio));
        guardada.or_else(|| self.lista_herr.buscar(self.lista_herr.auto))
    }

    /// El T que va al proceso (0 = la automática).
    pub(super) fn herr_para_proceso(&self, h: usize, k: usize) -> u32 {
        let radio = self.radio_clase(h, k);
        self.lista_herr.buscar(self.herr_clase(h, k)).filter(|x| Self::herr_sirve(x, radio)).map_or(0, |x| x.t as u32)
    }

    /// «T1 Fresa plana 6» para el árbol (con «auto» si no la eligió el maquinado).
    pub(super) fn etiqueta_herr(&self, h: usize, k: usize) -> TextoFijo<40> {
        let mut t: TextoFijo<40> = TextoFijo::vacio();
        match self.herr_efectiva(h, k) {
            Some(x) => {
                let _ = write!(t, "T{} {}", x.t, x.nombre.como_str());
            }
            None => t.agregar("sin fresa en la biblioteca"),
        }
        t
    }

    /// ¿Lleva herramienta propia este sketch? (Uno que se hace desde una cara, o en una pared.)
    pub(super) fn sketch_con_herramientas(&self, h: usize) -> bool {
        self.bloque.is_some() && cam_biblioteca::proceso::CARAS_MECANIZADO.iter().any(|&c| self.hondo_en_cara(h, c).is_some() || self.trama_pared(h, c).is_some())
    }

    /// El radio común de los contornos elegidos (si todos son círculos iguales).
    fn radio_seleccion(&self) -> Option<Q64> {
        let mut contornos = [0u16; SELECCION_MAX];
        let n = self.contornos_sel(&mut contornos).unwrap_or(0);
        let radio = |e: u16| if let Forma::Circulo { r, .. } = self.croquis.forma(e) { Some(r) } else { None };
        let r = radio(*contornos.first()?)?;
        (n > 0 && contornos[..n].iter().all(|&e| radio(e) == Some(r))).then_some(r)
    }

    /// Cortar en el sketch de arriba: se elige con qué herramienta.
    pub(super) fn con_eleccion_herr(&self) -> bool {
        matches!(self.entrada, Entrada::Extrusion(_)) && self.sketch_con_herramientas(self.hoja)
    }

    /// Las herramientas que se ofrecen para lo elegido: primero la automática (0) y después
    /// las que sirven, en orden. Devuelve sus números T y cuántas son.
    pub(super) fn opciones_herr(&self) -> ([u8; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS + 1], usize) {
        let radio = if self.entrada == Entrada::Extrusion(TipoExtrusion::Corte) { self.radio_seleccion() } else { None };
        let mut t = [0u8; cam_biblioteca::biblioteca::MAX_HERRAMIENTAS + 1];
        let mut n = 1;
        for x in self.lista_herr.iter().filter(|x| Self::herr_sirve(x, radio)) {
            if n < t.len() {
                t[n] = x.t;
                n += 1;
            }
        }
        (t, n)
    }

    /// El texto de la opción con la herramienta `t` (0: la automática).
    pub(super) fn texto_opcion_herr(&self, t: u8) -> TextoFijo<96> {
        let mut texto: TextoFijo<96> = TextoFijo::vacio();
        match self.lista_herr.buscar(t).filter(|_| t != 0) {
            Some(x) => {
                let _ = write!(texto, "Herramienta: T{} {}", x.t, x.nombre.como_str());
            }
            None => match self.lista_herr.buscar(self.lista_herr.auto) {
                Some(x) => {
                    let _ = write!(texto, "Herramienta: auto (T{} {})", x.t, x.nombre.como_str());
                }
                None => texto.agregar("Herramienta: no hay fresas en la biblioteca"),
            },
        }
        texto
    }

    /// Elige la herramienta `t` (0: la automática).
    pub(super) fn elegir_herr(&mut self, t: u8) {
        self.herr_elegida = t;
        self.herr_tocada = true;
    }

    /// Al aceptar el corte: la clase de cada contorno maquinado queda con la
    /// herramienta elegida (si no se tocó, con la que ya tenía la clase).
    pub(super) fn aplicar_eleccion_herr(&mut self, contornos: &[u16]) {
        let h = self.hoja;
        for &e in contornos {
            let Some(k) = self.croquis.extrusion_de(e).filter(|&k| self.croquis.extrusiones[k].viva) else { continue };
            let t = if self.herr_tocada { self.herr_elegida } else { self.herr_clase(h, k) };
            self.poner_herr_clase(h, k, t);
        }
    }
}

#[cfg(test)]
impl Diseno<'_> {
    /// Centro del renglón de la herramienta en el panel (para las pruebas).
    pub fn centro_herr(&self) -> Option<Point2D> {
        self.disposicion().herr.map(|r| r.centro())
    }

    /// Lo que dice el renglón de la herramienta.
    pub fn herr_en_panel(&self) -> std::string::String {
        self.texto_opcion_herr(self.herr_elegida).como_str().into()
    }

    /// La herramienta que el árbol muestra debajo del maquinado con ese texto.
    pub fn herr_de_fila(&self, texto: &str) -> Option<std::string::String> {
        let (mut vista, mut hallada) = (false, None);
        self.filas(|_, f| {
            if vista && hallada.is_none() {
                hallada = Some(if f.nivel == 3 { f.texto.como_str().into() } else { std::string::String::new() });
            }
            vista |= f.texto.como_str() == texto;
        });
        hallada.or(vista.then(std::string::String::new))
    }

    /// El texto de la derecha de la fila del árbol con ese texto.
    pub fn extra_fila(&self, texto: &str) -> Option<std::string::String> {
        let mut hallado = None;
        self.filas(|_, f| {
            if hallado.is_none() && f.texto.como_str() == texto {
                hallado = Some(f.extra.como_str().into());
            }
        });
        hallado
    }
}
