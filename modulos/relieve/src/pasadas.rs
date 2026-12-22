//! Las pasadas del relieve: recorren la tabla de adónde baja la fresa ([`crate::fresa`]).
//!
//! - **Acabado en filas:** filas paralelas a X (o a Y), una cada tantas celdas, en zigzag; la
//!   fresa sigue la altura de la tabla. Los puntos en línea recta (misma subida entre vecinos)
//!   no se escriben: solo cambia la cantidad de líneas, no el camino.
//! - **Desbaste por niveles:** de arriba hacia abajo, un nivel cada `paso_z`; en cada nivel,
//!   las mismas filas cortan solo los tramos donde queda material (la tabla más el sobremetal
//!   está por debajo del nivel de antes) y ahí van a la más alta entre el nivel y la tabla más el
//!   sobremetal. Entre tramos sube al retiro.
//!
//! Las alturas que salen son las de la tabla (0 = la base del relieve): quien escribe el
//! programa les suma el fondo. Las pasadas solo dicen [`Mov`]: no saben de G-code.

use crate::{ErrorRelieve, Rejilla, LIMITE_RELIEVE};
use motor::q64::{Punto2, Q64};

/// Un movimiento de las pasadas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mov {
    /// Sube al retiro.
    Retirar,
    /// En el retiro, va arriba de este punto.
    Ir(Punto2),
    /// Baja (despacio) a esta altura, en el lugar.
    Bajar(Q64),
    /// Corta hasta este punto y esta altura.
    Cortar(Punto2, Q64),
}

/// La dirección de las filas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Direccion {
    X,
    Y,
}

/// Las filas: la dirección y cada cuántas celdas va una.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Filas {
    pub direccion: Direccion,
    pub cada: usize,
}

impl Filas {
    /// Las filas para un paso lateral `paso` (mm) sobre la rejilla: cada piso(paso / celda),
    /// al menos 1.
    pub fn con_paso(r: &Rejilla, direccion: Direccion, paso: Q64) -> Filas {
        Filas { direccion, cada: (paso / r.paso).piso().max(1) as usize }
    }

    /// Cuántas filas y cuántas celdas por fila.
    fn medidas(&self, r: &Rejilla) -> (usize, usize) {
        match self.direccion {
            Direccion::X => (r.ny, r.nx),
            Direccion::Y => (r.nx, r.ny),
        }
    }

    /// Las filas que se recorren: de `cada` en `cada`, y siempre la última.
    fn cuantas(&self, r: &Rejilla) -> usize {
        let (n, _) = self.medidas(r);
        (n - 1) / self.cada + 1 + usize::from((n - 1) % self.cada != 0)
    }

    fn fila(&self, r: &Rejilla, f: usize) -> usize {
        let (n, _) = self.medidas(r);
        (f * self.cada).min(n - 1)
    }

    /// La celda `k` de la fila `f` (índice en la tabla y centro).
    fn celda(&self, r: &Rejilla, f: usize, k: usize) -> (usize, Punto2) {
        let (i, j) = match self.direccion {
            Direccion::X => (k, f),
            Direccion::Y => (f, k),
        };
        (j * r.nx + i, r.centro(i, j))
    }
}

fn validar(r: &Rejilla, z: &[Q64], filas: &Filas) -> Result<(), ErrorRelieve> {
    if filas.cada == 0 {
        return Err(ErrorRelieve::Forma);
    }
    if z.len() < r.celdas() {
        return Err(ErrorRelieve::Memoria);
    }
    Ok(())
}

/// Recorre un tramo de la fila (celdas `k0..=k1`, en el sentido `ida`) a la altura `alto(k)`,
/// sin escribir los puntos en línea recta. Empieza bajando en la primera celda.
fn tramo(r: &Rejilla, filas: &Filas, f: usize, k0: usize, k1: usize, ida: bool, alto: &impl Fn(usize) -> Q64, mov: &mut impl FnMut(Mov)) -> u32 {
    let orden = |m: usize| if ida { k0 + m } else { k1 - m };
    let n = k1 - k0 + 1;
    let (_, p0) = filas.celda(r, f, orden(0));
    mov(Mov::Ir(p0));
    mov(Mov::Bajar(alto(orden(0))));
    let mut puntos = 1;
    for m in 1..n {
        let k = orden(m);
        // Se escribe si es la última o si cambia la subida (z(k+1) − z(k) ≠ z(k) − z(k−1)).
        if m + 1 < n {
            let (za, zk, zs) = (alto(orden(m - 1)), alto(k), alto(orden(m + 1)));
            if zk - za == zs - zk {
                continue;
            }
        }
        let (_, p) = filas.celda(r, f, k);
        mov(Mov::Cortar(p, alto(k)));
        puntos += 1;
    }
    mov(Mov::Retirar);
    puntos
}

/// Recorre los tramos de la fila `fila` donde `hay(k)` (en el sentido `ida`; de vuelta, del
/// último al primero), cada uno a la altura `alto(k)`. Devuelve (puntos, hubo alguno).
fn tramos(r: &Rejilla, filas: &Filas, fila: usize, ida: bool, hay: &impl Fn(usize) -> bool, alto: &impl Fn(usize) -> Q64, mov: &mut impl FnMut(Mov)) -> (u32, bool) {
    let (_, largo) = filas.medidas(r);
    let celda = |m: usize| if ida { m } else { largo - 1 - m };
    let (mut puntos, mut hubo) = (0, false);
    let mut m = 0;
    while m < largo {
        if hay(celda(m)) {
            let mut fin = m;
            while fin + 1 < largo && hay(celda(fin + 1)) {
                fin += 1;
            }
            let (a, b) = (celda(m), celda(fin));
            puntos += tramo(r, filas, fila, a.min(b), a.max(b), ida, alto, mov);
            hubo = true;
            m = fin;
        }
        m += 1;
    }
    (puntos, hubo)
}

/// El acabado en filas, solo por lo que está dentro de los contornos (y donde la fresa no toca
/// lo de afuera): devuelve cuántos puntos se escribieron.
pub fn acabado(r: &Rejilla, z: &[Q64], filas: &Filas, mut mov: impl FnMut(Mov)) -> Result<u32, ErrorRelieve> {
    validar(r, z, filas)?;
    let mut puntos = 0;
    let mut ida = true;
    for f in 0..filas.cuantas(r) {
        let fila = filas.fila(r, f);
        let alto = |k: usize| z[filas.celda(r, fila, k).0];
        // Zigzag: una fila de ida, la otra de vuelta (cada tramo sube al retiro al terminar,
        // así el paso entre filas nunca arrastra por el relieve).
        let (n, hubo) = tramos(r, filas, fila, ida, &|k| alto(k) < LIMITE_RELIEVE, &alto, &mut mov);
        puntos += n;
        if hubo {
            ida = !ida;
        }
    }
    Ok(puntos)
}

/// El desbaste por niveles desde `tope` (la altura del material, en la escala de la tabla)
/// bajando `paso_z`, dejando `sobremetal` arriba de la tabla. Devuelve cuántos niveles hubo.
pub fn desbaste(r: &Rejilla, z: &[Q64], filas: &Filas, tope: Q64, paso_z: Q64, sobremetal: Q64, mut mov: impl FnMut(Mov)) -> Result<u32, ErrorRelieve> {
    validar(r, z, filas)?;
    if paso_z <= Q64::CERO || sobremetal < Q64::CERO {
        return Err(ErrorRelieve::Forma);
    }
    let bajo = z[..r.celdas()].iter().fold(Q64::MAX, |m, &v| m.min(v)) + sobremetal;
    let mut arriba = tope;
    let mut niveles = 0;
    while arriba > bajo {
        let nivel = (arriba - paso_z).max(bajo);
        niveles += 1;
        let mut ida = true;
        for f in 0..filas.cuantas(r) {
            let fila = filas.fila(r, f);
            let final_ = |k: usize| z[filas.celda(r, fila, k).0] + sobremetal;
            // Los tramos con material en este nivel: donde lo final queda bajo lo de antes.
            let (_, hubo) = tramos(r, filas, fila, ida, &|k| final_(k) < arriba, &|k| final_(k).max(nivel), &mut mov);
            if hubo {
                ida = !ida;
            }
        }
        arriba = nivel;
    }
    Ok(niveles)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn rejilla(nx: usize, ny: usize) -> Rejilla {
        Rejilla { origen: Punto2::ORIGEN, paso: Q64::UNO, nx, ny }
    }

    #[test]
    fn acabado_en_zigzag_sin_puntos_de_mas() {
        // Una rampa a lo largo de X: cada fila es una recta (dos puntos).
        let r = rejilla(10, 5);
        let z: Vec<Q64> = (0..50).map(|k| Q64::de_entero((k % 10) as i64)).collect();
        let mut m = Vec::new();
        let n = acabado(&r, &z, &Filas { direccion: Direccion::X, cada: 2 }, |x| m.push(x)).unwrap();
        assert_eq!(n, 3 * 2, "filas 0, 2 y 4, dos puntos cada una");
        assert_eq!(m[0], Mov::Ir(Punto2::new(Q64::MEDIO, Q64::MEDIO)));
        assert_eq!(m[1], Mov::Bajar(Q64::CERO));
        assert_eq!(m[2], Mov::Cortar(r.centro(9, 0), Q64::de_entero(9)));
        assert_eq!(m[3], Mov::Retirar);
        // La segunda de vuelta.
        assert_eq!(m[4], Mov::Ir(r.centro(9, 2)));
        // Con filas cada 3 en 5: 0, 3 y la última (4).
        let mut ys = Vec::new();
        acabado(&r, &z, &Filas { direccion: Direccion::X, cada: 3 }, |x| if let Mov::Ir(p) = x { ys.push(p.y) }).unwrap();
        assert_eq!(ys, [r.centro(0, 0).y, r.centro(0, 3).y, r.centro(0, 4).y]);
        // En Y: las columnas.
        let mut n_ir = 0;
        acabado(&r, &z, &Filas { direccion: Direccion::Y, cada: 1 }, |x| n_ir += usize::from(matches!(x, Mov::Ir(_)))).unwrap();
        assert_eq!(n_ir, 10);
    }

    #[test]
    fn desbaste_solo_donde_hay_material() {
        // Un cerro de 6 en el medio y fondo 0; material hasta 6, pasos de 2, sobremetal ½.
        let r = rejilla(9, 1);
        let alto = [0, 0, 2, 4, 6, 4, 2, 0, 0];
        let z: Vec<Q64> = alto.iter().map(|&v| Q64::de_entero(v)).collect();
        let mut m = Vec::new();
        let niveles = desbaste(&r, &z, &Filas { direccion: Direccion::X, cada: 1 }, Q64::de_entero(6), Q64::de_entero(2), Q64::MEDIO, |x| m.push(x)).unwrap();
        // De 6 a ½: niveles 4, 2 y ½.
        assert_eq!(niveles, 3);
        // Nunca corta por debajo de la tabla más el sobremetal.
        for x in &m {
            if let Mov::Cortar(p, zz) = *x {
                let (i, _) = r.celda_de(p).unwrap();
                assert!(zz >= z[i] + Q64::MEDIO);
            }
        }
        // El primer nivel (4) corta a los dos lados del cerro: dos tramos.
        let primeros: Vec<&Mov> = m.iter().take_while(|x| !matches!(x, Mov::Bajar(v) if *v < Q64::de_entero(4))).collect();
        assert_eq!(primeros.iter().filter(|x| matches!(x, Mov::Bajar(_))).count(), 2);
        assert_eq!(desbaste(&r, &z, &Filas { direccion: Direccion::X, cada: 1 }, Q64::de_entero(6), Q64::CERO, Q64::CERO, |_| ()), Err(ErrorRelieve::Forma));
    }
}
