//! La medición de la vuelta, para comparar las salidas (pantalla entera, ventana de X11,
//! ventana de Wayland): con `RUSTGRAPH_MEDIR=1`, cada segundo dice por la salida de errores
//! cuántos cuadros se dibujaron, cuánto tardó cada uno (promedio y el peor) y cuántas vueltas
//! dio el programa.
//!
//! ```text
//!  rustgraph x11: 60 cuadros/s, dibujo 4.21 ms (peor 6.80 ms), 412 vueltas/s
//! ```

/// Lo que se junta en un segundo.
pub struct Medidor {
    /// Se mide (si no, no hace nada).
    activo: bool,
    /// Cuándo empezó el segundo, en nanosegundos.
    desde: u64,
    cuadros: u32,
    vueltas: u32,
    /// El tiempo de dibujo sumado y el peor, en nanosegundos.
    dibujo: u64,
    peor: u64,
}

/// Lo que dice el medidor al cerrar un segundo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Segundo {
    pub cuadros: u32,
    pub vueltas: u32,
    /// El promedio y el peor dibujo, en microsegundos.
    pub promedio_us: u64,
    pub peor_us: u64,
}

impl Medidor {
    /// Un medidor que mide si `activo`, desde `ahora` (nanosegundos).
    pub const fn nuevo(activo: bool, ahora: u64) -> Self {
        Self { activo, desde: ahora, cuadros: 0, vueltas: 0, dibujo: 0, peor: 0 }
    }

    /// Un cuadro dibujado, que tardó `ns`.
    pub fn cuadro(&mut self, ns: u64) {
        self.cuadros += 1;
        self.dibujo += ns;
        self.peor = self.peor.max(ns);
    }

    /// Una vuelta: si pasó un segundo desde el anterior, lo da y empieza otro.
    pub fn vuelta(&mut self, ahora: u64) -> Option<Segundo> {
        if !self.activo {
            return None;
        }
        self.vueltas += 1;
        if ahora.saturating_sub(self.desde) < 1_000_000_000 {
            return None;
        }
        let promedio_us = if self.cuadros == 0 { 0 } else { self.dibujo / self.cuadros as u64 / 1000 };
        let s = Segundo { cuadros: self.cuadros, vueltas: self.vueltas, promedio_us, peor_us: self.peor / 1000 };
        *self = Medidor::nuevo(true, ahora);
        Some(s)
    }
}

impl core::fmt::Display for Segundo {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let ms = |us: u64| (us / 1000, us % 1000 / 10);
        let (p, pc) = ms(self.promedio_us);
        let (w, wc) = ms(self.peor_us);
        write!(f, "{} cuadros/s, dibujo {p}.{pc:02} ms (peor {w}.{wc:02} ms), {} vueltas/s", self.cuadros, self.vueltas)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::string::ToString;

    #[test]
    fn junta_un_segundo_y_empieza_otro() {
        let mut m = Medidor::nuevo(true, 0);
        m.cuadro(4_000_000);
        m.cuadro(6_000_000);
        assert_eq!(m.vuelta(500_000_000), None);
        let s = m.vuelta(1_000_000_000).expect("pasó un segundo");
        assert_eq!(s, Segundo { cuadros: 2, vueltas: 2, promedio_us: 5000, peor_us: 6000 });
        assert_eq!(s.to_string(), "2 cuadros/s, dibujo 5.00 ms (peor 6.00 ms), 2 vueltas/s");
        assert_eq!(m.vuelta(1_500_000_000), None, "empezó otro");
    }

    #[test]
    fn apagado_no_dice_nada() {
        let mut m = Medidor::nuevo(false, 0);
        m.cuadro(1);
        assert_eq!(m.vuelta(5_000_000_000), None);
    }
}
