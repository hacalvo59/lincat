//! **Las pasadas del vaciado con el setup del taller**: el enchufe del código G desde el cubo
//! (`codigo_g::Pasadas`). Con la ficha de la herramienta asignada (diámetro, paso en Z, avances,
//! giro) llama al generador de trayectorias (`trayectorias::generador::vaciar`: zigzag, islas,
//! pasadas en Z y la vuelta de acabado). Primero ensaya sin escribir: si el vaciado no se puede
//! armar (la herramienta no entra, no está en la biblioteca), no deja nada a medias, escribe un
//! comentario que dice por qué y sale el borde.

use croquis::codigo_g::Pasadas;
use croquis::codigo_w::Ajuste;
use dibujo::contorno::{Contorno, Elemento};
use motor::q64::Q64;
use taller::biblioteca::Biblioteca;
use trayectorias::generador::{escritor, vaciar, ErrorGenerar, ParametrosCorte};

/// La altura segura de los rápidos (mm sobre la cara), la misma del código G desde el cubo.
const SEGURO: i64 = 5;

/// El enchufe: la biblioteca del taller y los búferes del generador.
pub struct PasadasTaller<'a> {
    pub biblioteca: &'a Biblioteca,
    pub figuras: &'a mut [Elemento],
    pub contornos: &'a mut [Contorno],
    /// Vaciados hechos con sus pasadas, y los que salieron con el borde.
    pub hechos: usize,
    pub con_borde: usize,
}

impl<'a> PasadasTaller<'a> {
    pub fn nuevo(biblioteca: &'a Biblioteca, figuras: &'a mut [Elemento], contornos: &'a mut [Contorno]) -> PasadasTaller<'a> {
        PasadasTaller { biblioteca, figuras, contornos, hechos: 0, con_borde: 0 }
    }
}

/// Los parámetros del corte de un vaciado: la ficha de la herramienta y el ajuste de la capa.
fn parametros(bib: &Biblioteca, a: &Ajuste) -> Option<ParametrosCorte> {
    let f = bib.buscar(a.herramienta as u32)?;
    Some(ParametrosCorte {
        diametro: f.herramienta.diametro,
        profundidad: -a.prof,
        paso_z: f.corte.paso_z,
        z_superficie: Q64::CERO,
        z_seguro: Q64::de_entero(SEGURO),
        avance: if a.avance.0 != 0 { a.avance } else { f.corte.avance },
        avance_z: f.corte.avance_z,
        rpm: if a.giro != 0 { a.giro } else { f.corte.rpm },
        decimales: 4,
        herramienta: None,
        ..ParametrosCorte::default()
    })
}

impl Pasadas for PasadasTaller<'_> {
    /// La primera mitad: la otra guarda una copia para escribir lo mismo que se ensayó.
    fn figuras(&mut self) -> &mut [Elemento] {
        let mitad = self.figuras.len() / 2;
        &mut self.figuras[..mitad]
    }

    fn vaciar(&mut self, a: &Ajuste, n: usize, out: &mut dyn core::fmt::Write, lineas: &mut usize) -> Result<bool, core::fmt::Error> {
        let Some(p) = parametros(self.biblioteca, a) else {
            self.con_borde += 1;
            *lineas += 1;
            writeln!(out, "(la T{} no está en la biblioteca del taller: solo el borde)", a.herramienta)?;
            return Ok(false);
        };
        // El ensayo, sin escribir. El generador reordena e invierte las figuras: se guarda una
        // copia en la otra mitad y se vuelve a ella antes de escribir.
        let mitad = self.figuras.len() / 2;
        let (trabajo, copia) = self.figuras.split_at_mut(mitad);
        copia[..n].copy_from_slice(&trabajo[..n]);
        let mut w = escritor(|_: &[u8]| {}, p.decimales);
        if let Err(e) = vaciar(&mut self.figuras[..n], self.contornos, &p, &mut w) {
            self.con_borde += 1;
            *lineas += 1;
            let mut motivo = [0u8; 160];
            let m = escribir_error(&e, &mut motivo);
            writeln!(out, "(el vaciado no se pudo armar: {m}; solo el borde)")?;
            return Ok(false);
        }
        // La escritura, con las figuras como llegaron.
        let (trabajo, copia) = self.figuras.split_at_mut(mitad);
        trabajo[..n].copy_from_slice(&copia[..n]);
        let mut falla = false;
        let mut w = escritor(
            |b: &[u8]| {
                if out.write_str(core::str::from_utf8(b).unwrap_or("")).is_err() {
                    falla = true;
                }
            },
            p.decimales,
        );
        let hecho = vaciar(&mut self.figuras[..n], self.contornos, &p, &mut w);
        *lineas += w.lineas() as usize;
        if falla || hecho.is_err() {
            return Err(core::fmt::Error);
        }
        self.hechos += 1;
        Ok(true)
    }
}

/// El motivo de un error del generador, sin paréntesis (va dentro de un comentario de código G).
fn escribir_error<'b>(e: &ErrorGenerar, buf: &'b mut [u8; 160]) -> &'b str {
    struct Sin<'c>(&'c mut [u8; 160], usize);
    impl core::fmt::Write for Sin<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for c in s.chars() {
                let c = if c == '(' || c == ')' { '-' } else { c };
                let mut b = [0u8; 4];
                let t = c.encode_utf8(&mut b).as_bytes();
                if self.1 + t.len() > self.0.len() {
                    return Ok(());
                }
                self.0[self.1..self.1 + t.len()].copy_from_slice(t);
                self.1 += t.len();
            }
            Ok(())
        }
    }
    let mut s = Sin(buf, 0);
    let _ = core::fmt::write(&mut s, format_args!("{e}"));
    let n = s.1;
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}
