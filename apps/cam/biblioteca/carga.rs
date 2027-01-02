//! **Lo común de las cargas:** la hoja donde cada operación deja sus secuencias (una vez), el
//! texto W que las despliega (`DESPLIEGA … DONDE`) y el despliegue de a tandas cuando la lista no
//! entra entera en los lugares. Cada operación pone lo suyo: qué secuencias, qué lista y qué
//! partes de cada paso corre la lista (x e y en el perforado, la z en el contorno).

use crate::generador::{ErrorGenerar, Escritor};
use crate::pasos::{self, PASO};

/// Los lugares de una operación: 384 KB en la pila (lo que entraba con pasos de 6 lugares, con
/// pasos de 8).
pub const LUGARES: usize = 24 * 1024;
/// Dónde está cada cosa: el índice (3 lugares por secuencia, desde la 1), lo que se lleva al
/// final y cuántos pasos salieron, y la hoja con las secuencias. Detrás de la hoja, la tanda:
/// la palabra (una secuencia por lugar de la lista), la lista DONDE y la salida.
const INDICE: usize = 0;
/// Secuencias distintas, como mucho.
pub const MAX_SECUENCIAS: usize = 16;
const LLEVA: usize = 3 * MAX_SECUENCIAS + 3;
const CUENTA: usize = LLEVA + 1;
const HOJA: usize = CUENTA + 3;

/// La hoja donde la carga escribe las secuencias, paso por paso. Si no entra, lo anota y lo dice
/// al cerrar la secuencia, con la falla de la operación (así la carga escribe sin revisar cada
/// paso).
pub struct Hoja<'a> {
    l: &'a mut [i128],
    n: usize,
    /// Cuántas secuencias distintas hay.
    secuencias: usize,
    falla: ErrorGenerar,
    /// Un paso no entró.
    lleno: bool,
}

impl<'a> Hoja<'a> {
    pub fn nueva(l: &'a mut [i128], falla: ErrorGenerar) -> Hoja<'a> {
        Hoja { l, n: 0, secuencias: 0, falla, lleno: false }
    }

    /// Cuántos pasos lleva escritos.
    pub fn pasos(&self) -> usize {
        self.n
    }

    /// Un paso: qué es, x, y, z (en Q64 crudo) y los dos lugares de más.
    pub fn paso(&mut self, que: i128, x: i128, y: i128, z: i128, a: i128, b: i128) -> Result<(), ErrorGenerar> {
        self.paso_con(que, x, y, z, a, b, 0, false)
    }

    /// Un paso con su avance (`f`, Q64 crudo; 0: el de siempre) y si escribe la Z.
    #[allow(clippy::too_many_arguments)]
    pub fn paso_con(&mut self, que: i128, x: i128, y: i128, z: i128, a: i128, b: i128, f: i128, con_z: bool) -> Result<(), ErrorGenerar> {
        let d = HOJA + PASO * self.n;
        match self.l.get_mut(d..d + PASO) {
            Some(l) => {
                l.copy_from_slice(&[que, x, y, z, a, b, f, con_z as i128]);
                self.n += 1;
            }
            None => self.lleno = true,
        }
        Ok(())
    }

    /// Cierra la secuencia que empezó en el paso `desde` y dice su número (desde 1). Si es igual
    /// a una de antes, no se guarda dos veces: es aquella. Más de [`MAX_SECUENCIAS`] distintas,
    /// no entran.
    pub fn secuencia(&mut self, desde: usize) -> Result<usize, ErrorGenerar> {
        if self.lleno {
            return Err(self.falla);
        }
        let largo = self.n - desde;
        let igual = (1..=self.secuencias).find(|&o| {
            let (i, l) = (self.l[INDICE + 3 * o] as usize, self.l[INDICE + 3 * o + 1] as usize);
            l == largo && self.l[HOJA + PASO * i..HOJA + PASO * (i + l)] == self.l[HOJA + PASO * desde..HOJA + PASO * self.n]
        });
        if let Some(o) = igual {
            self.n = desde;
            return Ok(o);
        }
        if self.secuencias == MAX_SECUENCIAS {
            return Err(self.falla);
        }
        self.secuencias += 1;
        let s = self.secuencias;
        self.l[INDICE + 3 * s..INDICE + 3 * s + 3].copy_from_slice(&[desde as i128, largo as i128, 0]);
        Ok(s)
    }

    /// Cuántos pasos mide la secuencia `s`.
    fn largo(&self, s: usize) -> usize {
        self.l[INDICE + 3 * s + 1] as usize
    }
}

impl Hoja<'_> {
    /// ¿Se puede desplegar esta hoja con una lista de `partes` partes (al menos de a un lugar por
    /// tanda)?
    pub fn entra(&self, partes: usize) -> bool {
        let mas_largo = (1..=MAX_SECUENCIAS).map(|s| self.largo(s)).max().unwrap_or(0);
        !self.lleno && HOJA + PASO * self.n + 1 + partes + PASO * mas_largo <= self.l.len()
    }
}

/// ¿Entra una hoja de `pasos` pasos cuya secuencia más larga mide `mas_largo`, con una lista de
/// `partes` partes, al menos de a un lugar de la lista por tanda?
pub const fn cabe(pasos: usize, mas_largo: usize, partes: usize) -> bool {
    HOJA + PASO * pasos + 1 + partes + PASO * mas_largo <= LUGARES
}

/// El texto W, armado sin memoria de más: palabras y números.
struct Texto {
    b: [u8; 200],
    n: usize,
}

impl Texto {
    fn poner(&mut self, t: &str) -> &mut Self {
        self.b[self.n..self.n + t.len()].copy_from_slice(t.as_bytes());
        self.n += t.len();
        self
    }

    fn numero(&mut self, mut v: usize) -> &mut Self {
        let mut d = [0u8; 20];
        let mut k = d.len();
        loop {
            k -= 1;
            d[k] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        let t = &d[k..];
        self.b[self.n..self.n + t.len()].copy_from_slice(t);
        self.n += t.len();
        self.poner(" ")
    }

    fn como_texto(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

/// Despliega la lista sobre la hoja ya cargada y escribe los pasos con el post. La lista tiene
/// `n` lugares: en el `k`, la secuencia `simbolo(k)` corrida por `donde(k, j)` en la parte
/// `partes[j]` de cada paso. Si no entra entera, va de a tandas.
pub fn desplegar<F: FnMut(&[u8])>(
    h: Hoja,
    partes: &[usize],
    n: usize,
    simbolo: impl Fn(usize) -> usize,
    donde: impl Fn(usize, usize) -> i128,
    corte: &pasos::Corte,
    w: &mut Escritor<F>,
) -> Result<(), ErrorGenerar> {
    let falla = h.falla;
    if h.lleno {
        return Err(falla);
    }
    let mas_largo = (1..=MAX_SECUENCIAS).map(|s| h.largo(s)).max().unwrap_or(0);
    let detras = HOJA + PASO * h.n;
    let l = h.l;
    let por_lugar = 1 + partes.len() + PASO * mas_largo;
    let tanda = l.len().saturating_sub(detras) / por_lugar.max(1);
    if tanda == 0 && n > 0 {
        return Err(falla);
    }
    // El post sigue de una tanda a la otra (el ciclo fijo dicho, dónde quedó la herramienta).
    let mut estado = pasos::Estado::NUEVO;
    let mut hechos = 0;
    while hechos < n {
        let estos = tanda.min(n - hechos);
        let (palabra, lista) = (detras, detras + estos);
        let salida = lista + partes.len() * estos;
        for k in 0..estos {
            l[palabra + k] = simbolo(hechos + k) as i128;
            for j in 0..partes.len() {
                l[lista + partes.len() * k + j] = donde(hechos + k, j);
            }
        }
        let mut t = Texto { b: [0; 200], n: 0 };
        t.poner("DESPLIEGA ").numero(palabra).numero(palabra + estos - 1).poner("1 EN ").numero(INDICE).numero(HOJA).numero(PASO).poner("CORRE ");
        for &p in partes {
            t.numero(p);
        }
        t.poner("ESCRIBE ").numero(salida).poner("LLEVA 0 ").numero(LLEVA).poner("CUENTA ").numero(CUENTA).poner("DONDE ").numero(lista);
        procedimiento::correr(t.como_texto(), &[], l).map_err(|_| falla)?;
        let escritos = l[CUENTA] as usize;
        pasos::escribir(w, &l[salida..salida + PASO * escritos], corte, &mut estado).map_err(|_| ErrorGenerar::Parametro("un paso que el post no conoce"))?;
        hechos += estos;
    }
    Ok(())
}
