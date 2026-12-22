//! El camino compensado de un contorno o de una cajera (de a bloques, sin tope de tamaño),
//! en Q64: lo recorre el tensor (`cadena.rs`).

use dibujo::contorno::Elemento;
use crate::generador::{Esquinas, ParametrosCorte};
use dibujo::contorno::Figura;
use crate::recorte::{compensar, en, Bordes, Falla, PEGADOS, VACIA};
use motor::q64::{Ancho, Punto2, Q64};

/// Hueco que se salva cortando si el camino está libre (mm).
const HUECO: Q64 = Q64::de_fraccion(1, 10);
pub(crate) const MAX_TRAMOS: usize = 5120;
const MAX_CADENAS: usize = 256;

#[derive(Copy, Clone)]
pub(crate) struct Cadena {
    ini: u16,
    n: u16,
    pub cerrada: bool,
}

/// Tramos de un contorno y en qué orden se recorren.
pub(crate) struct Camino {
    tramos: [Figura; MAX_TRAMOS],
    n: usize,
    orden: [u16; MAX_TRAMOS],
    cadenas: [Cadena; MAX_CADENAS],
    pub n_cadenas: usize,
}

impl Camino {
    pub fn nuevo() -> Self {
        Camino { tramos: [VACIA; MAX_TRAMOS], n: 0, orden: [0; MAX_TRAMOS], cadenas: [Cadena { ini: 0, n: 0, cerrada: false }; MAX_CADENAS], n_cadenas: 0 }
    }

    /// El contorno compensado sin morder, de a bloques. Devuelve las figuras
    /// sin alcanzar y si quedó algo de camino.
    pub fn compensado(&mut self, contorno: &[Elemento], bordes: &Bordes, d: Q64, hacer: &mut dyn FnMut(&Camino)) -> Result<(u32, bool), Falla> {
        self.compensado_con(contorno, bordes, d, Esquinas::Todas, hacer)
    }

    /// Como [`Camino::compensado`], con las esquinas de afuera redondeadas o vivas.
    pub fn compensado_con(&mut self, contorno: &[Elemento], bordes: &Bordes, d: Q64, esquinas: Esquinas, hacer: &mut dyn FnMut(&Camino)) -> Result<(u32, bool), Falla> {
        self.n = 0;
        let mut hubo = false;
        let sin_alcanzar = compensar(contorno, bordes, d, esquinas, &mut |t| {
            if self.n == MAX_TRAMOS {
                self.encadenar(bordes, d.abs(), hacer);
                self.n = 0;
            }
            self.tramos[self.n] = t;
            self.n += 1;
            hubo = true;
        })?;
        if self.n > 0 {
            self.encadenar(bordes, d.abs(), hacer);
        }
        Ok((sin_alcanzar, hubo))
    }

    /// Une los trozos en cadenas sin cambiarles el sentido.
    fn encadenar(&mut self, bordes: &Bordes, radio: Q64, hacer: &mut dyn FnMut(&Camino)) {
        self.n_cadenas = 0;
        let mut usado = [false; MAX_TRAMOS];
        let mut puestos = 0;
        // Los cuadrados de crudos Q64 no entran en i128: van en 256 bits (exactos).
        let pega = |a: Punto2, b: Punto2, tol: Q64| {
            let (dx, dy) = ((b.x - a.x).0, (b.y - a.y).0);
            Ancho::mul(dx, dx) + Ancho::mul(dy, dy) <= Ancho::mul(tol.0, tol.0)
        };
        while puestos < self.n {
            let Some(suelto) = (0..self.n).find(|&i| !usado[i]) else { break };
            // Empezar donde el camino se corta, no en medio de una cadena.
            let mut inicio = suelto;
            'atras: for _ in 0..self.n {
                let a = en(&self.tramos[inicio], Q64::CERO);
                let previo = (inicio + self.n - 1) % self.n;
                if !usado[previo] && previo != suelto && previo != inicio && pega(en(&self.tramos[previo], Q64::UNO), a, PEGADOS) {
                    inicio = previo;
                    continue 'atras;
                }
                break;
            }
            let ini = puestos;
            let primero = en(&self.tramos[inicio], Q64::CERO);
            let mut i = inicio;
            let cerrada = loop {
                usado[i] = true;
                self.orden[puestos] = i as u16;
                puestos += 1;
                let fin = en(&self.tramos[i], Q64::UNO);
                let sig = (i + 1) % self.n;
                let sigue = |j: usize, tol: Q64| !usado[j] && pega(fin, en(&self.tramos[j], Q64::CERO), tol);
                if sigue(sig, PEGADOS) {
                    i = sig;
                } else if let Some(j) = (0..self.n).find(|&j| sigue(j, PEGADOS)) {
                    i = j;
                } else if pega(fin, primero, PEGADOS) {
                    break true;
                } else if sigue(sig, HUECO) && bordes.libre(fin, en(&self.tramos[sig], Q64::CERO), radio) {
                    i = sig;
                } else {
                    break pega(fin, primero, HUECO) && bordes.libre(fin, primero, radio);
                }
            };
            if self.n_cadenas == MAX_CADENAS {
                hacer(self);
                self.n_cadenas = 0;
            }
            self.cadenas[self.n_cadenas] = Cadena { ini: ini as u16, n: (puestos - ini) as u16, cerrada };
            self.n_cadenas += 1;
        }
        hacer(self);
    }

    pub fn cadena(&self, k: usize) -> Recorrido<'_> {
        let c = self.cadenas[k];
        Recorrido::nuevo(&self.tramos, &self.orden[c.ini as usize..(c.ini + c.n) as usize], c.cerrada)
    }
}

/// Un recorrido continuo.
#[derive(Copy, Clone)]
pub(crate) struct Recorrido<'a> {
    tramos: &'a [Figura],
    orden: &'a [u16],
    pub cerrado: bool,
}

impl<'a> Recorrido<'a> {
    pub fn nuevo(tramos: &'a [Figura], orden: &'a [u16], cerrado: bool) -> Self {
        Recorrido { tramos, orden, cerrado }
    }

    /// Cuántas figuras tiene.
    pub fn n(&self) -> usize {
        self.orden.len()
    }

    /// La figura `i` (Q64, para que la recorra el tensor).
    pub fn figura(&self, i: usize) -> Figura {
        self.tramos[self.orden[i] as usize]
    }
}

pub(crate) use funcion_mat::niveles::MISMA_Z;

/// Profundidades de las pasadas, de arriba al fondo: (arriba, abajo) de cada nivel
/// (Niveles, 0x26, de la biblioteca).
pub(crate) fn niveles(par: &ParametrosCorte) -> funcion_mat::niveles::Niveles {
    funcion_mat::niveles::niveles(par.z_superficie, par.profundidad, par.paso_z, par.pasadas_z_acabado, par.paso_z_acabado)
}
