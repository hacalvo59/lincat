//! **El espacio de trabajo** del proceso por capas: un solo bloque de bytes (lo reserva quien usa
//! el proceso, una vez, al arrancar) repartido en el croquis, la tabla del octavo y los búferes de
//! la carga al cubo. Sin asignación dinámica.

use croquis::cubo::{Buferes, Carril};
use dibujo::contorno::{Contorno, Elemento, Figura};
use fijos::nombre::Nombre;
use croquis::{en_memoria, Croquis, Resolutor, MAX_ENTIDADES, MAX_PUNTOS};
// El croquis y las tablas que lee el tensor son Q64.
use motor::q64::Punto2;
use tensor::canales::{cargar_octavo, Tramo, OCTAVO};
use tensor::glifos::Trazo;
use tensor::secuencia::Pedazo;

/// Cuántos pedazos, carriles, puntos de letras, tramos y trazos caben.
pub const PEDAZOS: usize = 4 * MAX_ENTIDADES;
pub const CARRILES: usize = MAX_ENTIDADES;
const TEXTO: usize = 4096;
const TRAMOS: usize = 1024;
const TRAZOS: usize = 256;
/// Las figuras de un vaciado (la mitad, más su copia) y los contornos del generador.
pub const FIGURAS: usize = 2 * 4 * MAX_ENTIDADES;
pub const CONTORNOS: usize = MAX_ENTIDADES;

/// El croquis, el octavo y los búferes.
pub struct Espacio<'a> {
    pub croquis: &'a mut Croquis,
    /// Para las relaciones y cotas del código W (al leerlo).
    pub resolutor: &'a mut Resolutor,
    pub octavo: &'a [Punto2],
    pub pedazos: &'a mut [Pedazo],
    pub carriles: &'a mut [Carril],
    pub radios: &'a mut [Punto2],
    pub texto: &'a mut [Punto2],
    pub tramos: &'a mut [Tramo],
    pub trazos: &'a mut [Trazo],
    /// La tabla de los puntos del croquis, para leer el cubo.
    pub puntos: &'a mut [Punto2],
    /// Para las pasadas de los vaciados: las figuras y los contornos del generador.
    pub figuras: &'a mut [Elemento],
    pub contornos: &'a mut [Contorno],
}

/// Lo que ocupa un búfer de `n` elementos de `T`, con lo que puede perder al alinearse.
const fn lugar<T>(n: usize) -> usize {
    n * core::mem::size_of::<T>() + core::mem::align_of::<T>()
}

/// Cuántos bytes necesita el espacio.
pub const fn bytes_memoria() -> usize {
    lugar::<Croquis>(1) + lugar::<Resolutor>(1) + lugar::<Punto2>(OCTAVO as usize + 1) + lugar::<Pedazo>(PEDAZOS) + lugar::<Carril>(CARRILES) + lugar::<Punto2>(MAX_ENTIDADES) + lugar::<Punto2>(TEXTO) + lugar::<Tramo>(TRAMOS) + lugar::<Trazo>(TRAZOS) + lugar::<Punto2>(MAX_PUNTOS) + lugar::<Elemento>(FIGURAS) + lugar::<Contorno>(CONTORNOS)
}

/// Toma del comienzo de `resto` un búfer de `n` elementos alineado, con cada uno en `valor`.
fn tomar<'a, T: Copy>(resto: &mut &'a mut [u8], n: usize, valor: T) -> Option<&'a mut [T]> {
    let todo = core::mem::take(resto);
    let salto = todo.as_ptr().align_offset(core::mem::align_of::<T>());
    let largo = n.checked_mul(core::mem::size_of::<T>())?;
    if salto.checked_add(largo)? > todo.len() {
        return None;
    }
    let (_, desde) = todo.split_at_mut(salto);
    let (mio, queda) = desde.split_at_mut(largo);
    *resto = queda;
    let p = mio.as_mut_ptr() as *mut T;
    for i in 0..n {
        // SAFETY: `p` está alineado para T y hay lugar para n elementos (comprobado arriba); se
        // escribe cada uno antes de formar la porción.
        unsafe { p.add(i).write(valor) };
    }
    // SAFETY: los n elementos están escritos y la memoria es solo de esta porción.
    Some(unsafe { core::slice::from_raw_parts_mut(p, n) })
}

/// Toma del comienzo de `resto` un `T` alineado, en cero (`en_memoria`).
fn en_cero<'a, T: croquis::CeroValido>(resto: &mut &'a mut [u8]) -> Option<&'a mut T> {
    let todo = core::mem::take(resto);
    let salto = todo.as_ptr().align_offset(core::mem::align_of::<T>());
    let tam = core::mem::size_of::<T>();
    if salto.checked_add(tam)? > todo.len() {
        return None;
    }
    let (_, desde) = todo.split_at_mut(salto);
    let (mio, queda) = desde.split_at_mut(tam);
    *resto = queda;
    en_memoria::<T>(mio)
}

impl<'a> Espacio<'a> {
    /// Reparte `bytes` (al menos `bytes_memoria()`); `None` si no alcanza.
    pub fn en(bytes: &'a mut [u8]) -> Option<Espacio<'a>> {
        let salto = bytes.as_ptr().align_offset(core::mem::align_of::<Croquis>());
        let tam = core::mem::size_of::<Croquis>();
        if salto.checked_add(tam)? > bytes.len() {
            return None;
        }
        let (_, desde) = bytes.split_at_mut(salto);
        let (mio, mut resto) = desde.split_at_mut(tam);
        let croquis = en_memoria::<Croquis>(mio)?;
        let resolutor = en_cero::<Resolutor>(&mut resto)?;
        let octavo = tomar(&mut resto, OCTAVO as usize + 1, Punto2::ORIGEN)?;
        cargar_octavo(octavo).ok()?;
        Some(Espacio {
            croquis,
            resolutor,
            octavo: &*octavo,
            pedazos: tomar(&mut resto, PEDAZOS, Pedazo::lista(0, 0, 0, 0, 0))?,
            carriles: tomar(&mut resto, CARRILES, Carril::default())?,
            radios: tomar(&mut resto, MAX_ENTIDADES, Punto2::ORIGEN)?,
            texto: tomar(&mut resto, TEXTO, Punto2::ORIGEN)?,
            tramos: tomar(&mut resto, TRAMOS, Tramo::Recta { a: Punto2::ORIGEN, b: Punto2::ORIGEN, t0: 0, n: 0 })?,
            trazos: tomar(&mut resto, TRAZOS, Trazo::default())?,
            puntos: tomar(&mut resto, MAX_PUNTOS, Punto2::ORIGEN)?,
            figuras: tomar(&mut resto, FIGURAS, Elemento { figura: Figura::Linea { a: Punto2::ORIGEN, b: Punto2::ORIGEN }, capa: Nombre::VACIO, entidad: 0 })?,
            contornos: tomar(&mut resto, CONTORNOS, Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 })?,
        })
    }

    /// Los búferes de la carga al cubo, lo demás que lee la salida, y los del generador.
    pub fn partes(&mut self) -> (&Croquis, &[Punto2], Buferes<'_>, &mut [Punto2], &mut [Elemento], &mut [Contorno]) {
        let b = Buferes { pedazos: self.pedazos, carriles: self.carriles, radios: self.radios, texto: self.texto, tramos: self.tramos, trazos: self.trazos };
        (self.croquis, self.octavo, b, self.puntos, self.figuras, self.contornos)
    }
}
