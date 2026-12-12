//! La suma de bits: es la misma para todos los casos, así que se escribe una sola vez.
//!
//! Una función finita carga los valores en la matriz una vez; después los datos **no se
//! tocan nunca más**. Lo que se mueve es la lectura:
//!
//! - [`Lectura`]: un offset que se suma de a 1 por tick, con una máscara que cierra la
//!   vuelta. Es el truco del buffer circular: el dato está fijo y se mueve el puntero. El
//!   cuadrante dice si el offset corre sobre las columnas o sobre las filas, y en qué
//!   sentido. Sirve para cualquier matriz de 2ᵃ × 2ᵇ (la tabla de una vuelta es una sola
//!   fila de 2ⁿ).
//! - [`Suma`]: una cantidad repartida en n ticks, exacta bit a bit al final (DDA,
//!   Bresenham). Es la Z de una hélice, o cualquier cosa que avance parejo.
//! - [`Ritmo`]: la misma suma para una razón cualquiera (num / den por tick, sin tope de
//!   ticks): cuántas unidades enteras tocan en cada tick para que, en total, nunca se aparte
//!   más de media unidad de lo exacto. Es la capa de velocidad: cuántos ticks del tensor
//!   avanza la ejecución en cada ciclo del bus.
//!
//! Cada tick es O(1): una suma y una máscara, sin importar cuántas capas haya ni lo que
//! midan. Saltar k ticks de una vez también es O(1) y da lo mismo, bit a bit, que k ticks.

use crate::{fuera, FueraDeDominio};

/// Id con el que estos motores reportan un dominio roto: la suma de bits que usan todos.
const ID_BITS: u8 = tabla::id::BITS;

/// Bits máximos por eje.
pub const BITS_EJE_MAX: u8 = 20;

/// Cómo corre el offset (2 bits).
pub mod cuadrante {
    /// Sobre las columnas, la lectura avanza: datos[i][j + offset].
    pub const COLUMNAS_ADELANTE: u8 = 0;
    /// Sobre las columnas, la lectura retrocede: datos[i][j − offset] (el contenido se ve
    /// correr hacia adelante).
    pub const COLUMNAS_ATRAS: u8 = 1;
    /// Sobre las filas, la lectura avanza: datos[i + offset][j].
    pub const FILAS_ADELANTE: u8 = 2;
    /// Sobre las filas, la lectura retrocede: datos[i − offset][j].
    pub const FILAS_ATRAS: u8 = 3;
}

/// Una capa de lectura sobre datos fijos de 2^`bits_filas` × 2^`bits_columnas`,
/// guardados por filas (índice = fila · columnas + columna).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lectura {
    offset: u32,
    bits_filas: u8,
    bits_columnas: u8,
    cuadrante: u8,
}

impl Lectura {
    pub const fn nueva(bits_filas: u8, bits_columnas: u8, cuadrante: u8) -> Result<Lectura, FueraDeDominio> {
        if bits_filas > BITS_EJE_MAX || bits_columnas > BITS_EJE_MAX {
            return Err(fuera(ID_BITS, "cada eje de la lectura tiene a lo sumo 2^20"));
        }
        if cuadrante > 3 {
            return Err(fuera(ID_BITS, "el cuadrante va de 0 a 3"));
        }
        Ok(Lectura { offset: 0, bits_filas, bits_columnas, cuadrante })
    }

    /// Una sola fila de 2^`bits` (la tabla de una vuelta); `atras` lee hacia atrás.
    pub const fn fila(bits: u8, atras: bool) -> Result<Lectura, FueraDeDominio> {
        Lectura::nueva(0, bits, if atras { cuadrante::COLUMNAS_ATRAS } else { cuadrante::COLUMNAS_ADELANTE })
    }

    /// Cuántos datos tiene que tener la matriz.
    pub const fn datos(&self) -> usize {
        1usize << (self.bits_filas + self.bits_columnas)
    }

    const fn mascara_filas(&self) -> u32 {
        (1u32 << self.bits_filas) - 1
    }

    const fn mascara_columnas(&self) -> u32 {
        (1u32 << self.bits_columnas) - 1
    }

    /// La máscara del eje sobre el que corre el offset.
    const fn mascara_eje(&self) -> u32 {
        if self.cuadrante < cuadrante::FILAS_ADELANTE { self.mascara_columnas() } else { self.mascara_filas() }
    }

    /// LECTURA VIRTUAL: dónde está ahora, en los datos fijos, el elemento (i, j).
    pub const fn indice(&self, i: u32, j: u32) -> usize {
        let (mf, mc, o) = (self.mascara_filas(), self.mascara_columnas(), self.offset);
        let (fi, co) = match self.cuadrante {
            cuadrante::COLUMNAS_ADELANTE => (i & mf, j.wrapping_add(o) & mc),
            cuadrante::COLUMNAS_ATRAS => (i & mf, j.wrapping_sub(o) & mc),
            cuadrante::FILAS_ADELANTE => (i.wrapping_add(o) & mf, j & mc),
            _ => (i.wrapping_sub(o) & mf, j & mc),
        };
        ((fi << self.bits_columnas) | co) as usize
    }

    /// TICK: sumar 1 y cerrar la vuelta con la máscara. Devuelve `true` al cerrarla.
    pub fn tick(&mut self) -> bool {
        self.saltar(1) == 1
    }

    /// Salta `k` ticks de una vez (lo mismo que `k` ticks). Devuelve cuántas veces cerró
    /// la vuelta.
    pub fn saltar(&mut self, k: u64) -> u64 {
        let total = self.offset as u64 + k;
        let bits = if self.cuadrante < cuadrante::FILAS_ADELANTE { self.bits_columnas } else { self.bits_filas };
        self.offset = (total & self.mascara_eje() as u64) as u32;
        total >> bits
    }

    pub const fn offset(&self) -> u32 {
        self.offset
    }

    /// La misma lectura con el offset `offset` (cerrado con la máscara de su eje): para
    /// guardar el estado en una casilla y retomarlo.
    pub const fn con_offset(self, offset: u32) -> Lectura {
        Lectura { offset: offset & self.mascara_eje(), ..self }
    }

    /// El sentido: ¿la lectura retrocede?
    pub const fn atras(&self) -> bool {
        self.cuadrante & 1 != 0
    }
}

/// Una cantidad repartida en n ticks: cada n ticks suma exactamente la cantidad, bit a
/// bit; entre medio, cada suma parcial es la recta ideal redondeada al más cercano. El
/// signo es el sentido.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Suma {
    entero: u128,
    resto: u64,
    acum: u64,
    ticks: u64,
    negativo: bool,
}

impl Suma {
    /// `cantidad` (en unidades crudas: para un Q64, su `.0`) repartida en 2^`bits` ticks.
    pub const fn nueva(cantidad: i128, bits: u8) -> Result<Suma, FueraDeDominio> {
        if bits > BITS_EJE_MAX {
            return Err(fuera(ID_BITS, "la suma reparte en a lo sumo 2^20 ticks por vuelta"));
        }
        Suma::repartida(cantidad, 1u64 << bits)
    }

    /// `cantidad` repartida en `ticks` ticks (cualquier número, no solo 2ⁿ).
    pub const fn repartida(cantidad: i128, ticks: u64) -> Result<Suma, FueraDeDominio> {
        if ticks == 0 || ticks > 1u64 << 40 {
            return Err(fuera(ID_BITS, "la suma reparte en 1 a 2^40 ticks"));
        }
        let m = cantidad.unsigned_abs();
        // Arranca en la mitad (punto medio de Bresenham): cada suma parcial queda redondeada
        // al más cercano, no truncada, y al cerrar los `ticks` vuelve a la mitad (exacto).
        Ok(Suma { entero: m / ticks as u128, resto: (m % ticks as u128) as u64, acum: ticks / 2, ticks, negativo: cantidad < 0 })
    }

    /// En cuántos ticks reparte la cantidad.
    pub const fn ticks(&self) -> u64 {
        self.ticks
    }

    /// El acumulador del DDA (el estado entre ticks), para guardarlo en una casilla.
    pub const fn acum(&self) -> u64 {
        self.acum
    }

    /// La misma suma con el acumulador `acum` (el que se guardó).
    pub const fn con_acum(self, acum: u64) -> Suma {
        Suma { acum: acum % self.ticks, ..self }
    }

    /// TICK: lo que toca sumar en este tick (en unidades crudas).
    pub fn tick(&mut self) -> i128 {
        self.saltar(1)
    }

    /// Lo que suman `k` ticks seguidos, de una vez (lo mismo, bit a bit, que `k` ticks).
    /// Satura si no entra en un `i128`.
    pub fn saltar(&mut self, k: u64) -> i128 {
        let a = self.acum as u128 + self.resto as u128 * k as u128;
        let extra = a / self.ticks as u128;
        self.acum = (a % self.ticks as u128) as u64;
        let d = self.entero.saturating_mul(k as u128).saturating_add(extra).min(i128::MAX as u128) as i128;
        if self.negativo { -d } else { d }
    }
}

/// Una razón `num / den` por tick, repartida en unidades enteras: en el tick n, la suma de lo
/// entregado es la razón por n redondeada al más cercano (DDA, punto medio). No se acumula
/// error: cada tick decide con el resto exacto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Ritmo {
    num: u128,
    den: u128,
    acum: u128,
}

impl Ritmo {
    /// `num / den` unidades por tick (`den` > 0).
    pub const fn nuevo(num: u128, den: u128) -> Result<Ritmo, FueraDeDominio> {
        if den == 0 {
            return Err(fuera(ID_BITS, "el ritmo necesita un denominador"));
        }
        Ok(Ritmo { num, den, acum: den / 2 })
    }

    /// TICK: cuántas unidades tocan en este tick.
    pub fn tick(&mut self) -> u64 {
        let a = self.acum + self.num;
        self.acum = a % self.den;
        (a / self.den) as u64
    }
}

#[cfg(test)]
mod tests_ritmo {
    use super::Ritmo;

    #[test]
    fn el_ritmo_no_se_aparta_mas_de_media_unidad() {
        // 5,2 unidades por tick (26/5): en 1000 ticks, 5200 justas.
        let mut r = Ritmo::nuevo(26, 5).unwrap();
        let mut total = 0u64;
        for n in 1..=1000u64 {
            let k = r.tick();
            assert!(k == 5 || k == 6);
            total += k;
            let exacto = n as f64 * 5.2;
            assert!((total as f64 - exacto).abs() <= 0.5 + 1e-9, "tick {n}");
        }
        assert_eq!(total, 5200);
        assert!(Ritmo::nuevo(1, 0).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABCD: [u8; 16] = *b"ABCDEFGHIJKLMNOP";

    fn fila0(l: &Lectura) -> [u8; 4] {
        [0, 1, 2, 3].map(|j| ABCD[l.indice(0, j)])
    }

    fn columna0(l: &Lectura) -> [u8; 4] {
        [0, 1, 2, 3].map(|i| ABCD[l.indice(i, 0)])
    }

    #[test]
    fn el_offset_corre_la_lectura_sin_tocar_los_datos() {
        let mut l = Lectura::nueva(2, 2, cuadrante::COLUMNAS_ATRAS).unwrap();
        // La tabla del ejemplo: el contenido se ve correr hacia la derecha.
        let esperado = [*b"ABCD", *b"DABC", *b"CDAB", *b"BCDA", *b"ABCD"];
        for (t, e) in esperado.iter().enumerate() {
            assert_eq!(&fila0(&l), e, "tick {t}");
            let cerro = l.tick();
            assert_eq!(cerro, t == 3, "cierra la vuelta en el cuarto tick");
        }
        let mut l = Lectura::nueva(2, 2, cuadrante::COLUMNAS_ADELANTE).unwrap();
        l.tick();
        assert_eq!(&fila0(&l), b"BCDA");
    }

    #[test]
    fn filas_adelante_y_atras() {
        let mut l = Lectura::nueva(2, 2, cuadrante::FILAS_ADELANTE).unwrap();
        l.tick();
        assert_eq!(&columna0(&l), b"EIMA");
        assert_eq!(&fila0(&l), b"EFGH", "la fila entera viene de la siguiente");
        let mut l = Lectura::nueva(2, 2, cuadrante::FILAS_ATRAS).unwrap();
        l.tick();
        assert_eq!(&columna0(&l), b"MAEI");
    }

    #[test]
    fn capas_con_su_propio_offset() {
        // Varias capas sobre los mismos datos, cada una con su cuadrante y su ritmo.
        let mut capas = [cuadrante::COLUMNAS_ADELANTE, cuadrante::FILAS_ADELANTE, cuadrante::COLUMNAS_ATRAS].map(|c| Lectura::nueva(2, 2, c).unwrap());
        for _ in 0..5 {
            capas.iter_mut().for_each(|c| {
                c.tick();
            });
        }
        capas[1].tick();
        assert_eq!(capas.map(|c| c.offset()), [1, 2, 1]);
        assert_eq!(ABCD[capas[0].indice(0, 0)], b'B');
        assert_eq!(ABCD[capas[1].indice(0, 0)], b'I');
        assert_eq!(ABCD[capas[2].indice(0, 0)], b'D');
    }

    #[test]
    fn una_fila_larga_y_matrices_no_cuadradas() {
        let mut l = Lectura::fila(16, false).unwrap();
        assert_eq!(l.datos(), 65_536);
        for _ in 0..65_535 {
            assert!(!l.tick());
        }
        assert!(l.tick(), "2^16 ticks cierran la vuelta");
        let mut r = Lectura::nueva(1, 3, cuadrante::COLUMNAS_ATRAS).unwrap();
        r.tick();
        assert_eq!(r.indice(1, 0), 8 + 7, "fila 1, columna 0 − 1 = 7");
        assert!(Lectura::nueva(21, 0, 0).is_err());
        assert!(Lectura::nueva(0, 0, 4).is_err());
    }

    /// 3,7 mm y −1,5 mm en Q64 (ya no entran en 64 bits).
    const Q64_3_7: i128 = 68_253_953_072_725_340_979;
    const Q64_MENOS_1_5: i128 = -27_670_116_110_564_327_424;

    #[test]
    fn la_suma_cierra_exacta() {
        for (cantidad, bits) in [(3_435_973_837i128, 16u8), (-6_442_450_944, 12), (10_021_590_016, 8), (7, 4), (Q64_3_7, 12), (Q64_MENOS_1_5, 8)] {
            let mut s = Suma::nueva(cantidad, bits).unwrap();
            let n = 1i128 << bits;
            let (mut total, mut desvio) = (0i128, 0i128);
            for i in 1..=50 * n {
                total += s.tick();
                // La recta ideal redondeada al más cercano (en magnitud): exacta.
                let m = cantidad.unsigned_abs() as i128 * i;
                let ideal = ((m + n / 2) / n) * cantidad.signum();
                desvio = desvio.max((total - ideal).abs());
                if i % n == 0 {
                    assert_eq!(total, cantidad * (i / n));
                }
            }
            assert_eq!(desvio, 0, "cada suma parcial es la ideal redondeada");
        }
        assert!(Suma::nueva(1, 21).is_err());
        assert!(Suma::repartida(1, 0).is_err());
    }

    #[test]
    fn la_suma_en_cualquier_numero_de_ticks() {
        // 3,7 mm en 3 vueltas de 2^8: termina exacto aunque 3 no sea potencia de 2.
        for cantidad in [-15_891_378_995i128, Q64_3_7] {
            let mut s = Suma::repartida(cantidad, 3 << 8).unwrap();
            let total: i128 = (0..3 << 8).map(|_| s.tick()).sum();
            assert_eq!(total, cantidad);
        }
    }

    #[test]
    fn saltar_es_lo_mismo_que_k_ticks() {
        for (cantidad, ticks) in [(3_435_973_837i128, 65_536u64), (-15_891_378_995, 768), (7, 5), (Q64_MENOS_1_5, 999)] {
            let (mut a, mut b) = (Suma::repartida(cantidad, ticks).unwrap(), Suma::repartida(cantidad, ticks).unwrap());
            for k in [1u64, 2, 37, ticks / 2, ticks, 3 * ticks + 11] {
                let uno_a_uno: i128 = (0..k).map(|_| a.tick()).sum();
                assert_eq!(b.saltar(k), uno_a_uno, "{cantidad} en {ticks}, salto {k}");
                assert_eq!(a, b);
            }
        }
        // Guardar y retomar el estado da lo mismo que seguir.
        let mut s = Suma::repartida(-15_891_378_995, 768).unwrap();
        s.saltar(100);
        let mut r = Suma::repartida(-15_891_378_995, 768).unwrap().con_acum(s.acum());
        assert_eq!(s.saltar(77), r.saltar(77));
        let l = Lectura::fila(8, false).unwrap().con_offset(300);
        assert_eq!(l.offset(), 300 & 255);
        let (mut a, mut b) = (Lectura::fila(8, true).unwrap(), Lectura::fila(8, true).unwrap());
        for k in [1u64, 255, 256, 1000] {
            let vueltas = (0..k).filter(|_| a.tick()).count() as u64;
            assert_eq!(b.saltar(k), vueltas);
            assert_eq!(a, b);
        }
    }
}
