//! La vista previa del recorrido de una operación (la página «Vista previa» del diálogo de
//! operación): lo que se está editando, generado como el programa de verdad y leído por el
//! intérprete, guardado como tramos en el plano XY (los rápidos aparte), con el cero del dibujo
//! (el programa tiene el de la pieza: se le resta el corrimiento).
//!
//! Los tramos viven en la memoria que da `main` (hasta [`MAX_TRAMOS`]); si el recorrido tiene
//! más, se ve hasta ahí y lo dice. Se vuelve a armar solo cuando cambia la huella de la operación
//! (sus parámetros, su geometría o el material).

use crate::config::TextoFijo;
use cam_biblioteca::gcode::parsear_linea;
use cam_biblioteca::trayectoria::{Interprete, Movimiento, Tramo, TipoMovimiento, MAX_REGISTROS_D};
use core::fmt::Write;
use motor::q64::{Punto2, Punto3, Q64};

/// Cuántos tramos se guardan.
pub const MAX_TRAMOS: usize = 16384;
/// En cuántos tramos rectos se dibuja un arco.
const PARTES_ARCO: i64 = 12;

/// Un tramo del recorrido en el plano XY.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Trazo {
    pub a: Punto2,
    pub b: Punto2,
    /// Un rápido (G0): se dibuja tenue.
    pub rapido: bool,
}

impl Trazo {
    pub const VACIO: Trazo = Trazo { a: Punto2 { x: Q64::CERO, y: Q64::CERO }, b: Punto2 { x: Q64::CERO, y: Q64::CERO }, rapido: false };
}

/// La vista previa armada.
pub struct Previa<'a> {
    trazos: &'a mut [Trazo],
    n: usize,
    /// La huella de lo que se armó (`None`: nada armado todavía).
    huella: Option<u64>,
    /// Lo que se dice debajo: el error, o que no entró todo.
    aviso: TextoFijo<200>,
}

impl<'a> Previa<'a> {
    /// Una vista previa vacía sobre la memoria de `main` (como mucho `trazos.len()` tramos).
    pub fn nueva(trazos: &'a mut [Trazo]) -> Self {
        Previa { trazos, n: 0, huella: None, aviso: TextoFijo::vacio() }
    }

    pub fn trazos(&self) -> &[Trazo] {
        &self.trazos[..self.n]
    }

    pub fn aviso(&self) -> &str {
        self.aviso.como_str()
    }

    /// ¿Está armada para esta huella?
    pub fn vigente(&self, huella: u64) -> bool {
        self.huella == Some(huella)
    }

    /// Que se vuelva a armar la próxima vez (al abrir otra operación).
    pub fn olvidar(&mut self) {
        self.huella = None;
    }

    /// No se puede armar: queda vacía, con el motivo.
    pub fn fallo(&mut self, huella: u64, motivo: &str) {
        self.n = 0;
        self.huella = Some(huella);
        self.aviso = TextoFijo::de(motivo);
    }

    /// Arma la vista previa: `generar` escribe el programa renglón por renglón (como el
    /// generador del CAM) y cada renglón pasa por el intérprete, con la tabla de radios del
    /// control (para que la compensación en el control se vea como en la máquina).
    /// `corrimiento`: del cero del dibujo al de la pieza (`Proceso::desplazamiento`). `ejes`: la
    /// vuelta de un canto escrito de costado (se ve con la cara arriba).
    pub fn armar<E: core::fmt::Display>(&mut self, huella: u64, radios: &[Q64; MAX_REGISTROS_D], ejes: Option<cam_biblioteca::gcode::Ejes>, corrimiento: Punto2, generar: impl FnOnce(&mut dyn FnMut(&[u8])) -> Result<(), E>) {
        self.n = 0;
        self.huella = Some(huella);
        self.aviso = TextoFijo::vacio();
        let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(radios).con_ejes(ejes);
        let mut numero = 0u32;
        let mut error: Option<TextoFijo<200>> = None;
        let mut cortada = false;
        let (trazos, n) = (&mut *self.trazos, &mut self.n);
        let mut guardar = |m: &Movimiento| {
            let rapido = m.tipo == TipoMovimiento::Rapido;
            let mut poner = |a: Punto3, b: Punto3| {
                if *n < trazos.len() {
                    let d = corrimiento;
                    trazos[*n] = Trazo { a: Punto2 { x: a.x - d.x, y: a.y - d.y }, b: Punto2 { x: b.x - d.x, y: b.y - d.y }, rapido };
                    *n += 1;
                } else {
                    cortada = true;
                }
            };
            match m.tramo {
                Tramo::Linea { inicio, fin } => {
                    // Lo que solo sube o baja no se ve desde arriba.
                    if inicio.x != fin.x || inicio.y != fin.y {
                        poner(inicio, fin);
                    }
                }
                Tramo::Arco(a) => {
                    let mut antes = a.inicio();
                    for k in 1..=PARTES_ARCO {
                        let p = a.evaluar(Q64::de_entero(k) / Q64::de_entero(PARTES_ARCO));
                        poner(antes, p);
                        antes = p;
                    }
                }
            }
        };
        let r = generar(&mut |linea: &[u8]| {
            if error.is_some() {
                return;
            }
            numero += 1;
            let mut fin = linea.len();
            while fin > 0 && matches!(linea[fin - 1], b'\n' | b'\r') {
                fin -= 1;
            }
            let l = match parsear_linea(&linea[..fin], numero) {
                Ok(l) => l,
                Err(e) => {
                    let mut t = TextoFijo::vacio();
                    let _ = write!(t, "El programa no se pudo leer: {e}.");
                    error = Some(t);
                    return;
                }
            };
            match interprete.procesar(&l) {
                Ok(Some(m)) => {
                    guardar(&m);
                    while let Some(m) = interprete.siguiente() {
                        guardar(&m);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    let mut t = TextoFijo::vacio();
                    let _ = write!(t, "El programa no se pudo recorrer: {e}.");
                    error = Some(t);
                }
            }
        });
        if error.is_none() {
            match interprete.fin() {
                Ok(()) => {
                    while let Some(m) = interprete.siguiente() {
                        guardar(&m);
                    }
                }
                Err(e) => {
                    let mut t = TextoFijo::vacio();
                    let _ = write!(t, "El programa no se pudo recorrer: {e}.");
                    error = Some(t);
                }
            }
        }
        if let Err(e) = r {
            self.n = 0;
            let _ = write!(self.aviso, "No se pudo generar: {e}.");
        } else if let Some(t) = error {
            self.n = 0;
            self.aviso = t;
        } else if cortada {
            let _ = write!(self.aviso, "Se ven los primeros {} tramos: el recorrido tiene más.", self.trazos.len());
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn armar(texto: &str, lugar: usize) -> (std::vec::Vec<Trazo>, std::string::String) {
        let mem = std::vec![Trazo::VACIO; lugar].leak();
        let mut v = Previa::nueva(mem);
        v.armar::<&str>(1, &[Q64::CERO; MAX_REGISTROS_D], None, Punto2::ORIGEN, |f| {
            for l in texto.lines() {
                f(l.as_bytes());
                f(b"\n");
            }
            Ok(())
        });
        (v.trazos().to_vec(), v.aviso().into())
    }

    #[test]
    fn rapidos_cortes_y_arcos_desde_arriba() {
        let q = Q64::de_entero;
        let (t, aviso) = armar("G21 G90\nG0 X0 Y0 Z5\nG1 Z-2 F300\nG1 X10\nG2 X20 Y0 I5 J0\nG0 Z5\n", 64);
        assert!(aviso.is_empty(), "{aviso}");
        // El rápido de arriba (de 0,0 a 0,0 en Z) y las bajadas no se ven: el corte, y el arco en 12.
        assert_eq!(t.len(), 1 + PARTES_ARCO as usize);
        assert_eq!(t[0], Trazo { a: Punto2 { x: q(0), y: q(0) }, b: Punto2 { x: q(10), y: q(0) }, rapido: false });
        let fin = t.last().unwrap().b;
        assert!((fin.x - q(20)).abs() < Q64::de_fraccion(1, 1000) && fin.y.abs() < Q64::de_fraccion(1, 1000), "{fin:?}");
        // El arco (G2, horario, de izquierda a derecha) pasa por arriba.
        assert!(t[PARTES_ARCO as usize / 2].b.y > q(4), "el medio del arco: {:?}", t[6].b);
    }

    #[test]
    fn lo_que_no_entra_lo_dice_y_el_error_tambien() {
        let (t, aviso) = armar("G0 X0 Y0\nG1 X1 F100\nG1 X2\nG1 X3\n", 2);
        assert_eq!(t.len(), 2);
        assert!(aviso.contains("primeros 2"), "{aviso}");
        let (t, aviso) = armar("G0 X0 Y0\nG1 X1 F100 ?\n", 8);
        assert!(t.is_empty() && aviso.starts_with("El programa no se pudo leer"), "{aviso}");
        let mem = std::vec![Trazo::VACIO; 4].leak();
        let mut v = Previa::nueva(mem);
        v.armar(7, &[Q64::CERO; MAX_REGISTROS_D], None, Punto2::ORIGEN, |_| Err("falta la herramienta T9"));
        assert!(v.vigente(7) && !v.vigente(8) && v.trazos().is_empty());
        assert_eq!(v.aviso(), "No se pudo generar: falta la herramienta T9.");
        v.olvidar();
        assert!(!v.vigente(7));
    }
}
