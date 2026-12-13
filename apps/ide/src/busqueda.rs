//! **Buscar en todo el proyecto:** cada archivo de texto (sin lo que git ignora), con las mismas
//! reglas que el editor (mayúsculas, palabra entera). Los resultados son filas: una por archivo
//! (su ruta) y debajo una por coincidencia (su línea, recortada). Si el archivo está abierto se
//! busca en lo que tiene el editor, aunque no esté guardado.
//!
//! **Reemplazar en los archivos cerrados** se hace en el disco igual que al guardar: en un
//! archivo aparte que se renombra encima (si algo falla a la mitad, el original queda entero).
//!
//! La memoria la da `main` ([`MAX_FILAS`] filas y [`BYTES_BUSQUEDA`] bytes de textos); al llegar
//! al tope se dice ([`Busqueda::cortado`]).

use crate::recorrer;
use kernel::{self as k, Errno, Ruta};
use rustgraph_editor::{coincide, OpcionesBusqueda};

/// Cuántas filas (archivos más coincidencias) entran.
pub const MAX_FILAS: usize = 10_000;
/// Los bytes para las rutas y las líneas que se muestran.
pub const BYTES_BUSQUEDA: usize = 2 << 20;
/// Lo más largo que se guarda de cada línea.
pub const MAX_VISTA: usize = 160;
/// El patrón más largo.
pub const MAX_PATRON: usize = 256;

/// Una fila de resultados.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Fila {
    /// 0: la fila del archivo (el texto es su ruta relativa); si no, la línea (1 = la primera).
    pub linea: u32,
    /// La columna de la coincidencia en caracteres (1 = la primera).
    pub columna: u32,
    /// Dónde está la coincidencia dentro del texto que se muestra (bytes) y cuánto mide.
    pub en_vista: u16,
    pub largo: u16,
    /// La fila de su archivo (para saber de qué archivo es).
    pub archivo: u32,
    texto: u32,
    n_texto: u16,
}

pub struct Busqueda {
    filas: &'static mut [Fila],
    banco: &'static mut [u8],
    n: usize,
    n_banco: usize,
    patron: [u8; MAX_PATRON],
    n_patron: usize,
    pub op: OpcionesBusqueda,
    /// Archivos con alguna coincidencia y cuántas coincidencias hay.
    pub archivos: usize,
    pub coincidencias: usize,
    /// Cuántos archivos se miraron.
    pub mirados: usize,
    /// Algo no entró (filas, textos, archivos demasiado grandes o carpetas de más).
    pub cortado: bool,
}

/// Lo que se puede leer como texto: UTF-8 y sin bytes 0.
fn es_texto(t: &[u8]) -> bool {
    !t.contains(&0) && core::str::from_utf8(t).is_ok()
}

/// Cuántos caracteres hay en `t` (UTF-8).
fn caracteres(t: &[u8]) -> usize {
    t.iter().filter(|&&c| c & 0xC0 != 0x80).count()
}

impl Busqueda {
    pub fn nueva(filas: &'static mut [Fila], banco: &'static mut [u8]) -> Busqueda {
        Busqueda { filas, banco, n: 0, n_banco: 0, patron: [0; MAX_PATRON], n_patron: 0, op: OpcionesBusqueda::default(), archivos: 0, coincidencias: 0, mirados: 0, cortado: false }
    }

    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_banco = 0;
        self.archivos = 0;
        self.coincidencias = 0;
        self.mirados = 0;
        self.cortado = false;
    }

    pub const fn filas(&self) -> usize {
        self.n
    }

    pub fn fila(&self, i: usize) -> Option<&Fila> {
        self.filas[..self.n].get(i)
    }

    /// El texto de la fila: la ruta relativa (fila de archivo) o la línea recortada.
    pub fn texto(&self, f: &Fila) -> &str {
        core::str::from_utf8(&self.banco[f.texto as usize..f.texto as usize + f.n_texto as usize]).unwrap_or("")
    }

    /// Lo que se buscó.
    pub fn patron(&self) -> &[u8] {
        &self.patron[..self.n_patron]
    }

    /// Guarda una fila con su texto. `false` si no entra.
    fn guardar(&mut self, mut f: Fila, texto: &[u8]) -> bool {
        if self.n == self.filas.len() || self.n_banco + texto.len() > self.banco.len() {
            self.cortado = true;
            return false;
        }
        self.banco[self.n_banco..self.n_banco + texto.len()].copy_from_slice(texto);
        f.texto = self.n_banco as u32;
        f.n_texto = texto.len() as u16;
        self.n_banco += texto.len();
        self.filas[self.n] = f;
        self.n += 1;
        true
    }

    /// Anota las coincidencias de un texto (si hay alguna, primero la fila del archivo).
    /// `false` si ya no entra nada más.
    pub fn anotar(&mut self, ruta: &[u8], t: &[u8]) -> bool {
        let patron = self.patron;
        let patron = &patron[..self.n_patron];
        let (m, op) = (patron.len(), self.op);
        if m == 0 || t.len() < m {
            return true;
        }
        let mut archivo = None;
        let (mut linea, mut ini_linea) = (1u32, 0usize);
        let mut i = 0;
        while i + m <= t.len() {
            if t[i] == b'\n' {
                linea += 1;
                ini_linea = i + 1;
                i += 1;
                continue;
            }
            if !coincide(t, i, patron, op, None) {
                i += 1;
                continue;
            }
            if archivo.is_none() {
                archivo = Some(self.n as u32);
                if !self.guardar(Fila { archivo: self.n as u32, ..Fila::default() }, ruta) {
                    return false;
                }
                self.archivos += 1;
            }
            // La línea, sin la sangría y recortada en un carácter entero; la coincidencia, dentro.
            let fin_linea = t[i..].iter().position(|&c| c == b'\n').map_or(t.len(), |p| i + p);
            let mut desde = ini_linea;
            while desde < i && (t[desde] == b' ' || t[desde] == b'\t') {
                desde += 1;
            }
            // Si la coincidencia queda muy a la derecha, se muestra desde un poco antes.
            if i - desde > MAX_VISTA / 2 {
                desde = i - MAX_VISTA / 4;
                while desde < i && t[desde] & 0xC0 == 0x80 {
                    desde += 1;
                }
            }
            let mut hasta = fin_linea.min(desde + MAX_VISTA);
            while hasta > desde && core::str::from_utf8(&t[desde..hasta]).is_err() {
                hasta -= 1;
            }
            let fila = Fila {
                linea,
                columna: caracteres(&t[ini_linea..i]) as u32 + 1,
                en_vista: (i - desde) as u16,
                largo: m.min(hasta.saturating_sub(i)) as u16,
                archivo: archivo.unwrap_or(0),
                ..Fila::default()
            };
            if !self.guardar(fila, &t[desde..hasta]) {
                return false;
            }
            self.coincidencias += 1;
            i += m;
        }
        true
    }

    /// Busca `patron` en cada archivo de texto de `raiz`. `abierto(ruta completa)` da el texto
    /// del editor si el archivo está abierto; los demás se leen en `lectura`.
    pub fn buscar<'t>(&mut self, raiz: &[u8], patron: &[u8], op: OpcionesBusqueda, lectura: &mut [u8], ignorado: &mut dyn FnMut(&[u8]) -> bool, abierto: &dyn Fn(&[u8]) -> Option<&'t [u8]>) {
        self.vaciar();
        let m = patron.len().min(MAX_PATRON);
        self.patron[..m].copy_from_slice(&patron[..m]);
        self.n_patron = m;
        self.op = OpcionesBusqueda { atras: false, ..op };
        if m == 0 || m < patron.len() {
            self.cortado = m < patron.len();
            return;
        }
        let completo = recorrer::recorrer(raiz, ignorado, &|_| true, &mut |a| {
            self.mirados += 1;
            if let Some(t) = abierto(a.completa()) {
                return self.anotar(a.relativa(), t);
            }
            match k::leer_archivo(a.ruta, lectura) {
                Ok(n) if es_texto(&lectura[..n]) => self.anotar(a.relativa(), &lectura[..n]),
                Ok(_) => true, // no es texto
                Err(_) => {
                    self.cortado = true;
                    true
                }
            }
        });
        self.cortado |= !completo;
    }
}

/// Cambia cada coincidencia de `patron` por `nuevo` en el archivo `ruta` (leído en `lectura`),
/// por un archivo aparte que se renombra encima. Da cuántas cambió (0: no lo toca).
pub fn reemplazar_en_disco(ruta: &Ruta, patron: &[u8], nuevo: &[u8], op: OpcionesBusqueda, lectura: &mut [u8]) -> Result<usize, Errno> {
    let n = k::leer_archivo(ruta.con_cero(), lectura)?;
    let t = &lectura[..n];
    if patron.is_empty() || !es_texto(t) {
        return Ok(0);
    }
    let cuantas = || {
        let (mut c, mut i) = (0, 0);
        while i + patron.len() <= t.len() {
            if coincide(t, i, patron, op, None) {
                c += 1;
                i += patron.len();
            } else {
                i += 1;
            }
        }
        c
    };
    let c = cuantas();
    if c == 0 {
        return Ok(0);
    }
    let mut aparte = ruta.clone();
    aparte.agregar(b".guardando")?;
    let r = (|| {
        let fd = k::crear(aparte.con_cero(), 0o644)?;
        let escrito = (|| {
            let (mut desde, mut i) = (0, 0);
            while i + patron.len() <= t.len() {
                if coincide(t, i, patron, op, None) {
                    k::escribir_todo(fd, &t[desde..i])?;
                    k::escribir_todo(fd, nuevo)?;
                    i += patron.len();
                    desde = i;
                } else {
                    i += 1;
                }
            }
            k::escribir_todo(fd, &t[desde..])
        })();
        let cerrado = k::close(fd);
        escrito.and(cerrado)?;
        k::renombrar(aparte.con_cero(), ruta.con_cero())
    })();
    match r {
        Ok(()) => Ok(c),
        Err(e) => {
            let _ = k::borrar(aparte.con_cero());
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::String;
    use std::vec;
    use std::vec::Vec;

    fn busqueda(filas: usize, bytes: usize) -> Busqueda {
        Busqueda::nueva(Vec::leak(vec![Fila::default(); filas]), Vec::leak(vec![0u8; bytes]))
    }

    fn filas(b: &Busqueda) -> Vec<(u32, u32, String, String)> {
        (0..b.filas()).map(|i| {
            let f = b.fila(i).unwrap();
            let t = b.texto(f);
            let marcado = t.get(f.en_vista as usize..(f.en_vista + f.largo) as usize).unwrap_or("").into();
            (f.linea, f.columna, t.into(), marcado)
        }).collect()
    }

    #[test]
    fn filas_por_archivo_y_por_coincidencia() {
        let mut b = busqueda(100, 4096);
        b.n_patron = 3;
        b.patron[..3].copy_from_slice(b"rgb");
        b.anotar(b"src/a.rs", "fn rgb() {}\n    let ñ = Rgb::new(rgb);\nnada\n".as_bytes());
        b.anotar(b"src/b.rs", b"sin nada\n");
        assert_eq!(
            filas(&b),
            [
                (0, 0, "src/a.rs".into(), "".into()),
                (1, 4, "fn rgb() {}".into(), "rgb".into()),
                (2, 13, "let ñ = Rgb::new(rgb);".into(), "Rgb".into()),
                (2, 22, "let ñ = Rgb::new(rgb);".into(), "rgb".into()),
            ]
        );
        assert_eq!((b.archivos, b.coincidencias), (1, 3));
        assert!(b.fila(3).is_some_and(|f| f.archivo == 0));
        // Con mayúsculas y palabra entera, solo «Rgb» suelto.
        b.vaciar();
        b.op = OpcionesBusqueda { mayusculas: true, palabra: true, atras: false };
        b.patron[..3].copy_from_slice(b"Rgb");
        b.anotar(b"x", b"Rgb RgbA aRgb Rgb_\n");
        assert_eq!(filas(&b).len(), 2);
    }

    #[test]
    fn lineas_largas_y_tope() {
        let mut b = busqueda(3, 4096);
        b.n_patron = 1;
        b.patron[0] = b'x';
        let larga = std::format!("{}x{}", "a".repeat(500), "b".repeat(500));
        b.anotar(b"l", larga.as_bytes());
        let f = filas(&b);
        assert_eq!(f[1].3, "x", "la coincidencia se ve aunque esté lejos");
        assert!(f[1].2.len() <= MAX_VISTA);
        assert_eq!(f[1].1, 501);
        // Al llegar al tope de filas, lo dice.
        assert!(!b.anotar(b"m", b"x\nx\n"));
        assert!(b.cortado);
    }

    #[test]
    fn busca_en_la_carpeta_y_reemplaza_en_el_disco() {
        let raiz = std::env::temp_dir().join(std::format!("ide_busqueda_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        for (r, t) in [("a.rs", "uno dos uno\n"), ("b/c.txt", "dos\n"), ("binario", "uno\0"), ("viejo/d.rs", "uno\n"), ("abierto.rs", "uno\n")] {
            let p = raiz.join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let raiz_s = String::from(raiz.to_str().unwrap());
        let mut b = busqueda(100, 4096);
        let mut lectura = vec![0u8; 1024];
        let abierto_ruta = std::format!("{raiz_s}/abierto.rs");
        b.buscar(raiz_s.as_bytes(), b"uno", OpcionesBusqueda::default(), &mut lectura, &mut |r| r == b"viejo", &|r| (r == abierto_ruta.as_bytes()).then_some(&b"nada\n"[..]));
        let rutas: Vec<_> = filas(&b).into_iter().filter(|f| f.0 == 0).map(|f| f.2).collect();
        assert_eq!(rutas, ["a.rs"], "lo binario, lo ignorado y lo abierto (que ya no lo tiene) no");
        assert_eq!((b.coincidencias, b.mirados, b.cortado), (2, 4, false));
        // Reemplazar en el disco.
        let r = Ruta::de(std::format!("{raiz_s}/a.rs").as_bytes()).unwrap();
        assert_eq!(reemplazar_en_disco(&r, b"uno", b"1", OpcionesBusqueda::default(), &mut lectura), Ok(2));
        assert_eq!(std::fs::read_to_string(raiz.join("a.rs")).unwrap(), "1 dos 1\n");
        assert_eq!(reemplazar_en_disco(&r, b"uno", b"1", OpcionesBusqueda::default(), &mut lectura), Ok(0));
        assert!(!raiz.join("a.rs.guardando").exists());
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
