//! Adónde baja la fresa: para cada celda, la altura más baja a la que puede llegar la punta
//! con el eje en el centro de la celda sin meterse en el relieve de alrededor.
//!
//! La punta tiene su perfil: cuánto sube su filo a la distancia r del eje (plana: nada; bola:
//! R − √(R² − r²); en V: r / tan(½ ángulo)). La fresa baja hasta que algún punto de su filo toca
//! el relieve: z(c) = máx sobre las celdas c' de su huella de (h(c') − perfil(|c − c'|)).
//!
//! El perfil se calcula una vez por celda de la huella (la memoria la da quien llama) y
//! después solo se resta y se compara.
//!
//! **Prudente por una celda en el sentido de la fila.** Las pasadas van de centro a centro en
//! línea recta, y en el medio el filo puede tocar una celda que en las dos puntas quedaba más
//! lejos (en un borde empinado, la fresa se mete). Por eso la huella mide la distancia desde
//! la celda hasta el tramo de una celda a cada lado del eje, a lo largo de la fila:
//! d = √(máx(0, |dx| − 1)² + dy²) celdas. Así, en cualquier punto entre dos centros, el filo
//! queda sobre el relieve: cada celda que toca está, para las dos puntas, a lo sumo a esa
//! distancia, y la recta entre las dos alturas no baja de la menor.

use crate::pasadas::Direccion;
use crate::{ErrorRelieve, Rejilla, Tabla};
use motor::q64::Q64;

/// Radio de la fresa, en celdas, como mucho (con celdas de 0,1 mm, 6,4 mm).
pub const MAX_RADIO_CELDAS: usize = 64;

/// La punta de la fresa.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Punta {
    Plana,
    Bola,
    /// Tórica: plana en el medio y redonda en la esquina, con este radio (0 < rc ≤ radio; con
    /// rc = radio es la bola).
    Toro(Q64),
    /// En V, con su ángulo total (grados, 0 < a < 180).
    V(Q64),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Fresa {
    pub punta: Punta,
    pub radio: Q64,
}

/// Marca de la huella: esa celda queda fuera del filo.
const AFUERA: Q64 = Q64::MAX;

impl Fresa {
    /// El radio en celdas de `paso` (las celdas cuyo centro puede tocar el filo).
    pub fn radio_celdas(&self, paso: Q64) -> usize {
        (self.radio / paso).piso().max(0) as usize
    }

    /// Cuánto sube el filo a la distancia `r` del eje (`None` si queda fuera del radio).
    pub fn perfil(&self, r: Q64, tan_medio: Q64) -> Option<Q64> {
        if r > self.radio {
            return None;
        }
        Some(match self.punta {
            Punta::Plana => Q64::CERO,
            Punta::Bola => self.radio - (self.radio.mul(self.radio) - r.mul(r)).max(Q64::CERO).raiz(),
            Punta::Toro(rc) => {
                let plano = self.radio - rc;
                if r <= plano {
                    Q64::CERO
                } else {
                    let u = r - plano;
                    rc - (rc.mul(rc) - u.mul(u)).max(Q64::CERO).raiz()
                }
            }
            Punta::V(_) => r / tan_medio,
        })
    }

    fn tan_medio(&self) -> Result<Q64, ErrorRelieve> {
        match self.punta {
            Punta::V(a) => {
                if a <= Q64::CERO || a >= Q64::de_entero(180) {
                    return Err(ErrorRelieve::Forma);
                }
                let (s, c) = (a.mul(Q64::PI) / Q64::de_entero(360)).sin_cos();
                Ok(s / c)
            }
            Punta::Toro(rc) if rc <= Q64::CERO || rc > self.radio => Err(ErrorRelieve::Forma),
            _ => Ok(Q64::UNO),
        }
    }
}

/// El largo de la huella de una fresa de `radio_celdas` (con la celda de prudencia a cada lado).
pub const fn largo_huella(radio_celdas: usize) -> usize {
    (2 * radio_celdas + 3) * (2 * radio_celdas + 3)
}

/// Llena `salida` (una altura por celda, como la tabla) con adónde baja la fresa para pasadas
/// en filas de `direccion`. `huella` es el lugar del perfil: al menos [`largo_huella`] del radio
/// en celdas.
pub fn adonde_baja(tabla: &Tabla, fresa: &Fresa, direccion: Direccion, huella: &mut [Q64], salida: &mut [Q64]) -> Result<(), ErrorRelieve> {
    let r: Rejilla = tabla.rejilla;
    if fresa.radio < Q64::CERO {
        return Err(ErrorRelieve::Forma);
    }
    let k = fresa.radio_celdas(r.paso);
    if k > MAX_RADIO_CELDAS {
        return Err(ErrorRelieve::Forma);
    }
    if huella.len() < largo_huella(k) || salida.len() < r.celdas() {
        return Err(ErrorRelieve::Memoria);
    }
    // Una celda más a cada lado, solo a lo largo de la fila.
    let (kx, ky) = match direccion {
        Direccion::X => (k + 1, k),
        Direccion::Y => (k, k + 1),
    };
    let (lado_x, lado_y) = (2 * kx + 1, 2 * ky + 1);
    let tan_medio = fresa.tan_medio()?;
    for dj in 0..lado_y {
        for di in 0..lado_x {
            let (x, y) = ((di as i64 - kx as i64).abs(), (dj as i64 - ky as i64).abs());
            let (x, y) = match direccion {
                Direccion::X => ((x - 1).max(0), y),
                Direccion::Y => (x, (y - 1).max(0)),
            };
            let d = Q64::de_entero(x * x + y * y).raiz().mul(r.paso);
            huella[dj * lado_x + di] = fresa.perfil(d, tan_medio).unwrap_or(AFUERA);
        }
    }
    let h = tabla.alturas();
    for j in 0..r.ny {
        let (j0, j1) = (j.saturating_sub(ky), (j + ky).min(r.ny - 1));
        for i in 0..r.nx {
            let (i0, i1) = (i.saturating_sub(kx), (i + kx).min(r.nx - 1));
            let mut z = Q64::MIN;
            for jj in j0..=j1 {
                let fila_h = &h[jj * r.nx..(jj + 1) * r.nx];
                let fila_p = &huella[(jj + ky - j) * lado_x..(jj + ky - j + 1) * lado_x];
                for ii in i0..=i1 {
                    let p = fila_p[ii + kx - i];
                    if p != AFUERA {
                        z = z.max(fila_h[ii] - p);
                    }
                }
            }
            salida[j * r.nx + i] = z;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::{largo_trabajo, Forma, FormaRelieve, Mezcla};
    use motor::q64::Punto2;
    use std::vec;

    #[test]
    fn la_fresa_no_se_mete_en_el_relieve() {
        // Un escalón de 3 mm: con una plana de radio 2, el eje baja al fondo recién a más de
        // 2 mm del escalón; la bola va bajando redonda; la V de 90° baja 1 a 1. Las filas van en
        // Y, a lo largo del escalón: la prudencia no cambia nada (el escalón es igual en toda
        // la fila).
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(20, 10), Q64::de_fraccion(1, 4)).unwrap();
        let (mut a, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx)]);
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        // El fondo (plano 0 en toda la rejilla) y la mitad de la izquierda 3 más arriba.
        let todo = [Punto2::de_enteros(-1, -1), Punto2::de_enteros(21, -1), Punto2::de_enteros(21, 11), Punto2::de_enteros(-1, 11)];
        tabla.aplicar(&todo, &FormaRelieve { forma: Forma::Plano, altura: Q64::CERO, base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
        let mitad = [Punto2::de_enteros(-1, -1), Punto2::de_enteros(10, -1), Punto2::de_enteros(10, 11), Punto2::de_enteros(-1, 11)];
        tabla.aplicar(&mitad, &FormaRelieve { forma: Forma::Plano, altura: Q64::de_entero(3), base: Q64::CERO, mezcla: Mezcla::Sumar }).unwrap();
        let mut huella = vec![Q64::CERO; largo_huella(MAX_RADIO_CELDAS)];
        let mut z = vec![Q64::CERO; r.celdas()];
        let en = |z: &[Q64], x: i64| z[20 * r.nx + (x * 4 / 10) as usize]; // x en décimas de mm
        let dos = Q64::de_entero(2);
        adonde_baja(&tabla, &Fresa { punta: Punta::Plana, radio: dos }, Direccion::Y, &mut huella, &mut z).unwrap();
        assert_eq!(en(&z, 115), Q64::de_entero(3), "a 1,5 mm del escalón la plana no baja");
        assert_eq!(en(&z, 125), Q64::CERO, "a 2,5 mm ya está en el fondo");
        adonde_baja(&tabla, &Fresa { punta: Punta::Bola, radio: dos }, Direccion::Y, &mut huella, &mut z).unwrap();
        let bola = en(&z, 115); // eje en 11,625; la última celda alta, en 9,875: a 1,75 → 3 − (2 − √(4 − 1,75²))
        let esperada = 3.0 - (2.0 - (4.0f64 - 1.75 * 1.75).sqrt());
        assert!((bola.0 as f64 / 2f64.powi(64) - esperada).abs() < 1e-9, "bola {}", bola.0 as f64 / 2f64.powi(64));
        adonde_baja(&tabla, &Fresa { punta: Punta::V(Q64::de_entero(90)), radio: Q64::de_entero(4) }, Direccion::Y, &mut huella, &mut z).unwrap();
        let v = en(&z, 115).0 as f64 / 2f64.powi(64);
        assert!((v - (3.0 - 1.75)).abs() < 1e-9, "V {v}");
        // Con las filas en X (cruzan el escalón) la V queda una celda más prudente: como si el
        // escalón estuviera a 1,5.
        adonde_baja(&tabla, &Fresa { punta: Punta::V(Q64::de_entero(90)), radio: Q64::de_entero(4) }, Direccion::X, &mut huella, &mut z).unwrap();
        let v = en(&z, 115).0 as f64 / 2f64.powi(64);
        assert!((v - (3.0 - 1.5)).abs() < 1e-9, "V prudente {v}");
        // Nunca por debajo del relieve debajo del eje.
        for k in 0..r.celdas() {
            assert!(z[k] >= tabla.alturas()[k]);
        }
        // La tórica con rc = radio es la bola; con rc chico, casi la plana.
        let mut zt = vec![Q64::CERO; r.celdas()];
        adonde_baja(&tabla, &Fresa { punta: Punta::Toro(dos), radio: dos }, Direccion::Y, &mut huella, &mut zt).unwrap();
        adonde_baja(&tabla, &Fresa { punta: Punta::Bola, radio: dos }, Direccion::Y, &mut huella, &mut z).unwrap();
        assert_eq!(zt, z);
        adonde_baja(&tabla, &Fresa { punta: Punta::Toro(Q64::de_fraccion(1, 2)), radio: dos }, Direccion::Y, &mut huella, &mut zt).unwrap();
        // A 1,75 del escalón: 0,25 dentro de la esquina redonda (la parte plana llega a 1,5).
        let toro = en(&zt, 115).0 as f64 / 2f64.powi(64);
        assert!((toro - (3.0 - (0.5 - (0.25f64 - 0.0625).sqrt()))).abs() < 1e-9, "tórica {toro}");
        assert_eq!(adonde_baja(&tabla, &Fresa { punta: Punta::Toro(Q64::de_entero(3)), radio: dos }, Direccion::Y, &mut huella, &mut zt), Err(ErrorRelieve::Forma));
        assert_eq!(adonde_baja(&tabla, &Fresa { punta: Punta::Bola, radio: Q64::de_entero(17) }, Direccion::Y, &mut huella, &mut z), Err(ErrorRelieve::Forma));
        assert_eq!(adonde_baja(&tabla, &Fresa { punta: Punta::Bola, radio: dos }, Direccion::Y, &mut huella[..10], &mut z), Err(ErrorRelieve::Memoria));
    }
}
