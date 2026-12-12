//! **La lista de capas del proceso**: lo que edita el diálogo de capas de la app, sin pantalla.
//! Una fila por capa del proceso, en el orden del proceso: la capa del dibujo, la operación, la
//! profundidad (fija o pasante) y, si el taller la asigna, la herramienta del setup y su
//! compensación (0 = la pone el operador). Arriba, el bloque, la cara, el cambio de herramienta y
//! cuánto pasa lo pasante.
//!
//! - `proponer`: una fila por capa del dibujo, adivinando la operación por lo que tiene y su nombre.
//! - `escribir` / `leer`: el archivo junto al dibujo (`pieza.capas`), texto de una orden por línea.
//! - `a_proceso`: el proceso por capas, con el giro y el avance de la ficha de cada herramienta.
//!
//! Sin asignación dinámica.

use super::{ErrorCapas, ProcesoCapas, MAX_CAPAS};
use core::fmt::Write;
use croquis::codigo_w::{Ajuste, Cambio, Compensa, Operacion};
use fijos::nombre::Nombre;
use motor::q64::Q64;
use taller::biblioteca::{leer_decimal, Biblioteca};
use tensor::maya::cara;

/// Una capa del proceso.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FilaCapa {
    pub capa: Nombre,
    pub operacion: Operacion,
    /// El espesor más la sobrepasada (si no, `prof`).
    pub pasante: bool,
    /// La profundidad (mm, positiva).
    pub prof: Q64,
    /// La herramienta del setup (0 = la pone el operador en el CNC).
    pub herramienta: u16,
    pub compensa: Compensa,
}

impl FilaCapa {
    pub fn nueva(capa: &str, operacion: Operacion, prof: Option<Q64>) -> FilaCapa {
        FilaCapa { capa: Nombre::nuevo(capa), operacion, pasante: prof.is_none(), prof: prof.unwrap_or(Q64::CERO), herramienta: 0, compensa: Compensa::No }
    }
}

/// La lista de capas y lo que vale para todas.
#[derive(Copy, Clone, Debug)]
pub struct ListaCapas {
    pub lados: [Q64; 3],
    /// La cara de la maya donde va el dibujo (`maya::cara`).
    pub cara: u8,
    pub cambio: Cambio,
    /// Cuánto pasa por debajo lo pasante (mm).
    pub sobrepasada: Q64,
    filas: [FilaCapa; MAX_CAPAS],
    n: usize,
}

/// Dos listas son iguales si lo son sus datos y sus filas (no los lugares libres).
impl PartialEq for ListaCapas {
    fn eq(&self, o: &Self) -> bool {
        (self.lados, self.cara, self.cambio, self.sobrepasada) == (o.lados, o.cara, o.cambio, o.sobrepasada) && self.filas() == o.filas()
    }
}

impl Eq for ListaCapas {}

/// Lo que no se pudo leer del archivo: la línea y por qué.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ErrorLista {
    pub linea: usize,
    pub motivo: &'static str,
}

/// ¿El nombre tiene alguna de estas palabras (sin mirar mayúsculas)?
fn tiene(nombre: &str, palabras: &[&str]) -> bool {
    let b = nombre.as_bytes();
    palabras.iter().any(|p| b.windows(p.len()).any(|w| w.eq_ignore_ascii_case(p.as_bytes())))
}

impl ListaCapas {
    /// Una lista vacía para un bloque de `lados`, con el dibujo arriba.
    pub fn nueva(lados: [Q64; 3]) -> ListaCapas {
        ListaCapas { lados, cara: cara::ARRIBA, cambio: Cambio::Automatico, sobrepasada: Q64::MEDIO, filas: [FilaCapa::nueva("", Operacion::Contorno, None); MAX_CAPAS], n: 0 }
    }

    pub fn filas(&self) -> &[FilaCapa] {
        &self.filas[..self.n]
    }

    pub fn fila_mut(&mut self, i: usize) -> Option<&mut FilaCapa> {
        self.filas[..self.n].get_mut(i)
    }

    pub fn esta_vacia(&self) -> bool {
        self.n == 0
    }

    pub fn agregar(&mut self, f: FilaCapa) -> Result<usize, ErrorCapas> {
        if self.n == MAX_CAPAS {
            return Err(ErrorCapas::DemasiadasCapas);
        }
        self.filas[self.n] = f;
        self.n += 1;
        Ok(self.n - 1)
    }

    pub fn quitar(&mut self, i: usize) {
        if i < self.n {
            self.filas.copy_within(i + 1..self.n, i);
            self.n -= 1;
            self.filas[self.n] = FilaCapa::nueva("", Operacion::Contorno, None);
        }
    }

    /// Mueve la fila `i` un lugar (`arriba`: antes en el proceso); dónde quedó.
    pub fn mover(&mut self, i: usize, arriba: bool) -> Option<usize> {
        let j = if arriba { i.checked_sub(1)? } else { i + 1 };
        if i >= self.n || j >= self.n {
            return None;
        }
        self.filas.swap(i, j);
        Some(j)
    }

    /// La profundidad de una fila (mm, positiva).
    pub fn profundidad(&self, f: &FilaCapa) -> Q64 {
        if f.pasante { self.lados[2] + self.sobrepasada } else { f.prof }
    }

    /// **Proponer** una fila por capa del dibujo (`(nombre, figuras, puntos)`): solo puntos, un
    /// perforado pasante; por el nombre, un grabado de 1 mm o un vaciado de 3 mm; si no, un
    /// contorno pasante. Las capas sin nada no entran.
    pub fn proponer(&mut self, capas: impl Iterator<Item = (Nombre, usize, usize)>) -> Result<(), ErrorCapas> {
        self.n = 0;
        for (nombre, figuras, _) in capas.filter(|c| c.1 + c.2 > 0) {
            let n = nombre.como_str();
            let (operacion, prof) = if figuras == 0 {
                (Operacion::Perforado, None)
            } else if tiene(n, &["GRAB", "TEXT", "LETRA", "ENGRAV"]) {
                (Operacion::Grabado, Some(Q64::UNO))
            } else if tiene(n, &["VAC", "CAJ", "POCK", "REBAJ"]) {
                (Operacion::Vaciado, Some(Q64::de_entero(3)))
            } else if tiene(n, &["AGUJ", "PERF", "DRILL", "TALAD"]) {
                (Operacion::Perforado, None)
            } else {
                (Operacion::Contorno, None)
            };
            self.agregar(FilaCapa { capa: nombre, ..FilaCapa::nueva("", operacion, prof) })?;
        }
        Ok(())
    }

    /// **El proceso por capas**: el ajuste de cada fila, con el giro y el avance de la ficha de su
    /// herramienta; y cuántas herramientas no tienen ficha (van con su número solo).
    pub fn a_proceso(&self, biblioteca: &Biblioteca) -> Result<(ProcesoCapas, usize), ErrorCapas> {
        let mut p = ProcesoCapas::nuevo(self.lados, self.cara);
        p.cambio = self.cambio;
        let mut sin_ficha = 0;
        for f in self.filas() {
            let mut a = Ajuste { operacion: f.operacion, prof: -self.profundidad(f), ..Ajuste::INICIAL };
            if f.herramienta != 0 {
                a.herramienta = f.herramienta;
                a.compensa = f.compensa;
                match biblioteca.buscar(f.herramienta as u32) {
                    Some(fi) => (a.giro, a.avance) = (fi.corte.rpm, fi.corte.avance),
                    None => sin_ficha += 1,
                }
            }
            p.agregar(f.capa.como_str(), a)?;
        }
        Ok((p, sin_ficha))
    }

    /// **Escribir** el archivo de la lista (`pieza.capas`).
    pub fn escribir<W: Write>(&self, out: &mut W) -> core::fmt::Result {
        let mut b = [0u8; 48];
        out.write_str("CAPAS 1\nBLOQUE")?;
        for l in self.lados {
            write!(out, " {}", l.escribir_corto(4, &mut b))?;
        }
        writeln!(out, "\nCARA {}", cara::NOMBRES[self.cara as usize % 6])?;
        writeln!(out, "CAMBIO {}", if self.cambio == Cambio::Manual { "manual" } else { "automatico" })?;
        writeln!(out, "SOBREPASADA {}", self.sobrepasada.escribir_corto(4, &mut b))?;
        // Una fila por línea: la operación, la profundidad, la herramienta, la compensación y, al
        // final, el nombre de la capa (puede tener espacios).
        for f in self.filas() {
            write!(out, "CAPA {} ", f.operacion.nombre())?;
            if f.pasante {
                out.write_str("pasante")?;
            } else {
                out.write_str(f.prof.escribir_corto(4, &mut b))?;
            }
            writeln!(out, " T{} {} {}", f.herramienta, f.compensa.nombre(), f.capa.como_str())?;
        }
        Ok(())
    }

    /// **Leer** el archivo de la lista.
    pub fn leer(texto: &str) -> Result<ListaCapas, ErrorLista> {
        let mut l = ListaCapas::nueva([Q64::de_entero(600), Q64::de_entero(400), Q64::de_entero(18)]);
        let mut version = false;
        for (k, linea) in texto.lines().enumerate() {
            let err = |motivo| ErrorLista { linea: k + 1, motivo };
            let linea = linea.trim();
            if linea.is_empty() {
                continue;
            }
            let (orden, resto) = linea.split_once(' ').unwrap_or((linea, ""));
            let medida = |t: &str| leer_decimal(t).filter(|v| *v >= Q64::CERO).ok_or(err("una medida en mm"));
            match orden {
                "CAPAS" if resto.trim() == "1" => version = true,
                "CAPAS" => return Err(err("versión desconocida")),
                _ if !version => return Err(err("falta «CAPAS 1» al comienzo")),
                "BLOQUE" => {
                    let mut v = resto.split_whitespace();
                    for i in 0..3 {
                        l.lados[i] = medida(v.next().ok_or(err("BLOQUE: largo, ancho y espesor"))?)?;
                    }
                }
                "CARA" => l.cara = cara::NOMBRES.iter().position(|&n| n == resto.trim()).ok_or(err("CARA: arriba, abajo, frente, fondo, izquierda o derecha"))? as u8,
                "CAMBIO" => {
                    l.cambio = match resto.trim() {
                        "manual" => Cambio::Manual,
                        "automatico" => Cambio::Automatico,
                        _ => return Err(err("CAMBIO: automatico o manual")),
                    }
                }
                "SOBREPASADA" => l.sobrepasada = medida(resto.trim())?,
                "CAPA" => {
                    let mut v = resto.splitn(5, ' ');
                    let op = v.next().unwrap_or("");
                    let operacion = Operacion::TODAS[Operacion::NOMBRES.iter().position(|&n| n == op).ok_or(err("CAPA: contorno, vaciado, perforado o grabado"))?];
                    let prof = v.next().unwrap_or("");
                    let (pasante, prof) = if prof == "pasante" { (true, Q64::CERO) } else { (false, medida(prof)?) };
                    let herramienta = v.next().and_then(|t| t.strip_prefix('T')).and_then(|t| t.parse::<u16>().ok()).ok_or(err("CAPA: la herramienta, T0 si la pone el operador"))?;
                    let c = v.next().unwrap_or("");
                    let compensa = Compensa::TODAS[Compensa::NOMBRES.iter().position(|&n| n == c).ok_or(err("CAPA: compensación no, izquierda o derecha"))?];
                    let capa = Nombre::nuevo(v.next().unwrap_or(""));
                    l.agregar(FilaCapa { capa, operacion, pasante, prof, herramienta, compensa }).map_err(|_| err("demasiadas capas"))?;
                }
                _ => return Err(err("orden desconocida")),
            }
        }
        if !version {
            return Err(ErrorLista { linea: 1, motivo: "falta «CAPAS 1» al comienzo" });
        }
        Ok(l)
    }
}
