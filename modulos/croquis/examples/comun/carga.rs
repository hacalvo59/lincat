//! Lo que comparten los ejemplos del croquis en cubos: utilidades de medida y un adaptador de la
//! carga de la biblioteca (`croquis::cubo`, sin asignación) a vectores.

#![allow(dead_code, unused_imports)]

pub use croquis::cubo::{acondicionar, ancho_texto, Carril, Tipo, OCT, PUNTOS, RADIOS, TEXTO};
use croquis::cubo::{cargar, texto, Buferes, Cargado};
use croquis::{en_memoria, CeroValido, Croquis};
// El croquis y las tablas que lee el tensor son Q64.
pub use motor::q64::{Punto2 as P64, Q64};
use tensor::canales::Tramo;
use tensor::glifos::Trazo;
use tensor::secuencia::Pedazo;

pub const BITS: u32 = 17;
pub const CELDA_BITS: u8 = 8;

/// Un crudo Q64 en mm (solo para mostrar).
pub fn mm(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}
/// Un crudo Q64 en mm (solo para mostrar).
pub fn mm64(v: i128) -> f64 {
    v as f64 / 18_446_744_073_709_551_616.0
}
/// Un entero de mm en crudo Q64.
pub fn q(v: i64) -> i128 {
    (v as i128) << 64
}
/// Un entero de mm en crudo Q64.
pub fn q64(v: i64) -> i128 {
    (v as i128) << 64
}

/// `T` en cero en el montón (el croquis y el resolutor son grandes).
pub fn nuevo<T: CeroValido>() -> &'static mut T {
    let palabras = std::mem::size_of::<T>() / 8 + 1;
    let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
    let bytes = unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
    en_memoria::<T>(bytes).unwrap()
}

/// El croquis cargado, en vectores: los pedazos de cada carril, los carriles, y las tablas de
/// radios y de letras.
pub struct Carga {
    pub pz: Vec<Vec<Pedazo>>,
    pub carriles: Vec<Carril>,
    pub rad: Vec<P64>,
    pub txt: Vec<P64>,
}

fn buferes<'a>(p: &'a mut [Pedazo], c: &'a mut [Carril], r: &'a mut [P64], t: &'a mut [P64], tr: &'a mut [Tramo], tz: &'a mut [Trazo]) -> Buferes<'a> {
    Buferes { pedazos: p, carriles: c, radios: r, texto: t, tramos: tr, trazos: tz }
}

fn repartir(p: &[Pedazo], c: &[Carril], h: Cargado) -> Vec<Vec<Pedazo>> {
    c[..h.carriles].iter().map(|k| p[k.ini..k.ini + k.n].to_vec()).collect()
}

/// La carga de la biblioteca, a vectores.
pub fn cargar_vec(c: &Croquis, oct: &[P64]) -> Carga {
    let cero = Pedazo::lista(0, 0, 0, 0, 0);
    let (mut p, mut k, mut r, mut t) = (vec![cero; 4096], vec![Carril::default(); 32], vec![P64::ORIGEN; c.n_entidades], vec![P64::ORIGEN; 4096]);
    let (mut tr, mut tz) = (vec![Tramo::Recta { a: P64::ORIGEN, b: P64::ORIGEN, t0: 0, n: 0 }; 1024], vec![Trazo::default(); 64]);
    let h = cargar(c, oct, &mut buferes(&mut p, &mut k, &mut r, &mut t, &mut tr, &mut tz)).expect("la carga entra");
    Carga { pz: repartir(&p, &k, h), carriles: k[..h.carriles].to_vec(), rad: r[..h.radios].to_vec(), txt: t[..h.texto].to_vec() }
}

/// Las letras de un texto, a vectores (sus vértices se agregan a `txt`).
pub fn pedazos_de_texto(p: u16, contenido: &str, altura: Q64, oct: &[P64], txt: &mut Vec<P64>) -> Vec<Vec<Pedazo>> {
    let cero = Pedazo::lista(0, 0, 0, 0, 0);
    let (mut pz, mut k, mut r, mut t) = (vec![cero; 4096], vec![Carril::default(); 64], vec![], vec![P64::ORIGEN; 4096]);
    let (mut tr, mut tz) = (vec![Tramo::Recta { a: P64::ORIGEN, b: P64::ORIGEN, t0: 0, n: 0 }; 1024], vec![Trazo::default(); 64]);
    t[..txt.len()].copy_from_slice(txt);
    let mut h = Cargado { texto: txt.len(), ..Cargado::default() };
    texto(p, contenido, altura, oct, &mut buferes(&mut pz, &mut k, &mut r, &mut t, &mut tr, &mut tz), &mut h).expect("el texto entra");
    *txt = t[..h.texto].to_vec();
    repartir(&pz, &k, h)
}
