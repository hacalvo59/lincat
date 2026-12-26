//! El G-code del torno. El plano es el ZX (G18); `X` es el diámetro (el doble del radio) y `Z`
//! va por el eje; en los arcos, `I` es la distancia al centro en el radio y `K`, por el eje
//! (las dos desde donde arranca el arco). El avance va en mm por vuelta (G95) y la velocidad
//! de corte puede ser constante (G96, con el tope de vueltas de G50) o fija (G97).
//!
//! Cada punto de corte se escribe como la lectura del tensor en su tick (el dato no se toca):
//! el tensor recorre la tabla de dos puntos `[hasta, desde]` y se lee en el tick 1.

use crate::generador::{ErrorGenerar, Escritor};
use codigo_g::trayectoria::escribir_entero;
use dibujo::contorno::Figura;
use motor::q64::{Punto2, Q64};
use tensor::{Corrida, Tensor};

/// Cómo gira el plato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Velocidad {
    /// Velocidad de corte constante (m/min, G96), con un tope de vueltas por minuto (G50): al
    /// acercarse al eje el plato acelera hasta el tope.
    Constante { vc: Q64, maxima: u32 },
    /// Vueltas por minuto fijas (G97).
    Fija(u32),
}

/// La herramienta de torno: su lugar en la torreta, su corrector y su punta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HerramientaTorno {
    /// El lugar en la torreta (T01 …).
    pub numero: u32,
    /// El corrector (el desgaste y las medidas de la punta en el control).
    pub corrector: u32,
    /// El radio de la punta de la plaquita: lo compensa el control (G41/G42).
    pub radio_punta: Q64,
    /// El ancho de una cuchilla de ranurar o de tronzar (cero en las de cilindrar).
    pub ancho: Q64,
}

/// Con qué se corta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorteTorno {
    pub herramienta: HerramientaTorno,
    pub velocidad: Velocidad,
    /// Avance de corte (mm por vuelta).
    pub avance: Q64,
    /// Cuánto baja el radio en cada pasada de desbaste o de refrentado (mm).
    pub paso: Q64,
    /// Cuánto se aparta la punta del material para moverse en rápido (mm).
    pub despeje: Q64,
}

impl CorteTorno {
    pub fn validar(&self) -> Result<(), ErrorGenerar> {
        if self.avance <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("el avance del torno debe ser mayor que cero"));
        }
        if self.paso <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("el paso del torno debe ser mayor que cero"));
        }
        if self.despeje <= Q64::CERO {
            return Err(ErrorGenerar::Parametro("el despeje del torno debe ser mayor que cero"));
        }
        if self.herramienta.radio_punta < Q64::CERO || self.herramienta.ancho < Q64::CERO {
            return Err(ErrorGenerar::Parametro("el radio de punta y el ancho no pueden ser negativos"));
        }
        match self.velocidad {
            Velocidad::Constante { vc, maxima } if vc <= Q64::CERO || maxima == 0 => Err(ErrorGenerar::Parametro("la velocidad de corte y su tope deben ser mayores que cero")),
            Velocidad::Fija(0) => Err(ErrorGenerar::Parametro("las vueltas del plato deben ser mayores que cero")),
            _ => Ok(()),
        }
    }
}

/// El comienzo de un programa de torno: milímetros, absoluto, plano ZX, sin compensación,
/// avance por vuelta y el origen de trabajo (1 = G54 … 6 = G59).
pub fn encabezado<F: FnMut(&[u8])>(w: &mut Escritor<F>, origen: u8) {
    w.texto("%").fin();
    w.texto("(generado por RustGraph CAM - TORNO)").fin();
    w.texto("G21 G18 G90 G40 G95 ").texto(crate::generador::codigo_origen(origen)).fin();
}

/// Dos cifras (con cero adelante): 1 → «01».
fn dos_cifras(n: u32, b: &mut [u8; 12]) -> &str {
    let mut t = [0u8; 12];
    let k = escribir_entero(n, &mut t);
    let mut m = 0;
    if k < 2 {
        b[0] = b'0';
        m = 1;
    }
    b[m..m + k].copy_from_slice(&t[..k]);
    core::str::from_utf8(&b[..m + k]).unwrap_or("00")
}

/// Gira la torreta a la herramienta (T0101: lugar y corrector) y arranca el plato.
pub fn herramienta<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: &CorteTorno) {
    let (mut a, mut b) = ([0u8; 12], [0u8; 12]);
    w.texto("T").texto(dos_cifras(c.herramienta.numero, &mut a)).texto(dos_cifras(c.herramienta.corrector, &mut b)).fin();
    match c.velocidad {
        Velocidad::Constante { vc, maxima } => {
            w.texto("G50").palabra('S', Q64::de_entero(maxima as i64)).fin();
            w.texto("G96").palabra('S', vc).texto(" M3").fin();
        }
        Velocidad::Fija(rpm) => {
            w.texto("G97").palabra('S', Q64::de_entero(rpm as i64)).texto(" M3").fin();
        }
    }
}

/// El final: lejos de la pieza, el plato parado y el fin del programa.
pub fn pie<F: FnMut(&[u8])>(w: &mut Escritor<F>, retiro: Punto2) {
    rapido(w, Marco::AFUERA, retiro);
    w.texto("M5").fin();
    w.texto("M30").fin();
    w.texto("%").fin();
}

/// De qué lado del material se trabaja. Afuera, el radio es el radio. Adentro (un agujero),
/// las operaciones ven el agujero **dado vuelta**: el radio `r` de ellas es `techo − r` en la
/// pieza. Así lo de afuera y lo de adentro se calculan igual; al escribir se vuelve a dar
/// vuelta (y los arcos y la compensación cambian de mano).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marco {
    techo: Option<Q64>,
}

impl Marco {
    pub const AFUERA: Marco = Marco { techo: None };

    /// Adentro, visto dado vuelta desde `techo`.
    pub const fn adentro(techo: Q64) -> Marco {
        Marco { techo: Some(techo) }
    }

    pub const fn es_adentro(&self) -> bool {
        self.techo.is_some()
    }

    /// El radio en la pieza.
    pub fn r(&self, r: Q64) -> Q64 {
        match self.techo {
            Some(t) => t - r,
            None => r,
        }
    }

    /// El punto en la pieza.
    pub fn p(&self, p: Punto2) -> Punto2 {
        Punto2::new(p.x, self.r(p.y))
    }

    /// La compensación con la punta del lado de afuera del material yendo hacia el plato.
    pub const fn compensacion(&self) -> &'static str {
        if self.es_adentro() {
            "G41"
        } else {
            "G42"
        }
    }
}

/// En rápido hasta `p` (x = z, y = radio).
pub fn rapido<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: Marco, p: Punto2) {
    let p = m.p(p);
    w.texto("G0").palabra('X', p.y + p.y).palabra('Z', p.x).fin();
}

/// En rápido solo en el diámetro, o solo por el eje.
pub fn rapido_x<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: Marco, r: Q64) {
    let r = m.r(r);
    w.texto("G0").palabra('X', r + r).fin();
}
pub fn rapido_z<F: FnMut(&[u8])>(w: &mut Escritor<F>, z: Q64) {
    w.texto("G0").palabra('Z', z).fin();
}

/// La lectura del tensor al recorrer de `desde` a `hasta`: el punto que se escribe.
pub fn lectura(desde: Punto2, hasta: Punto2) -> Result<Punto2, ErrorGenerar> {
    let tabla = [hasta, desde];
    let mut m = Tensor::VACIO;
    m.vuelta(Punto2::ORIGEN, 1, 1, 0)?;
    let tablas: [&[Punto2]; 1] = [&tabla];
    let mut c: Corrida = m.correr(&tablas)?;
    c.saltar(1);
    let q = c.punto();
    Ok(Punto2::new(q.x, q.y))
}

/// Corta en recto de `desde` a `hasta`.
pub fn corte<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: Marco, desde: Punto2, hasta: Punto2, avance: Q64) -> Result<(), ErrorGenerar> {
    let q = lectura(m.p(desde), m.p(hasta))?;
    w.texto("G1").palabra('X', q.y + q.y).palabra('Z', q.x).avance(avance).fin();
    Ok(())
}

/// Corta un tramo del perfil (recta o arco) de `desde` a `hasta`.
pub fn tramo<F: FnMut(&[u8])>(w: &mut Escritor<F>, m: Marco, desde: Punto2, hasta: Punto2, f: &Figura, avance: Q64) -> Result<Punto2, ErrorGenerar> {
    match *f {
        Figura::Linea { .. } => corte(w, m, desde, hasta, avance)?,
        Figura::Arco { c, barrido, .. } => {
            let (d, c) = (m.p(desde), m.p(c));
            let q = lectura(d, m.p(hasta))?;
            // Visto con el eje acostado y el radio para arriba: antihorario es G3 (dado vuelta
            // en el radio, cambia de mano).
            let antihorario = (barrido > Q64::CERO) != m.es_adentro();
            w.texto(if antihorario { "G3" } else { "G2" }).palabra('X', q.y + q.y).palabra('Z', q.x);
            w.palabra('I', c.y - d.y).palabra('K', c.x - d.x).avance(avance).fin();
        }
    }
    Ok(hasta)
}

/// Una pasada de rosca (G32) hasta `z`, con el paso de la rosca como avance por vuelta.
pub fn rosca<F: FnMut(&[u8])>(w: &mut Escritor<F>, z: Q64, paso: Q64) {
    w.texto("G32").palabra('Z', z).avance(paso).fin();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generador::escritor;
    extern crate std;
    use std::string::String;

    #[test]
    fn la_herramienta_y_el_plato() {
        let mut g = std::vec::Vec::new();
        {
            let mut w = escritor(|l: &[u8]| g.extend_from_slice(l), 3);
            let h = HerramientaTorno { numero: 3, corrector: 13, radio_punta: Q64::de_fraccion(4, 10), ancho: Q64::CERO };
            let mut c = CorteTorno { herramienta: h, velocidad: Velocidad::Constante { vc: Q64::de_entero(180), maxima: 2500 }, avance: Q64::de_fraccion(2, 10), paso: Q64::UNO, despeje: Q64::UNO };
            assert!(c.validar().is_ok());
            herramienta(&mut w, &c);
            c.velocidad = Velocidad::Fija(800);
            herramienta(&mut w, &c);
            c.velocidad = Velocidad::Fija(0);
            assert!(c.validar().is_err());
            rapido(&mut w, Marco::AFUERA, Punto2::new(Q64::de_entero(2), Q64::de_entero(21)));
            // Adentro, dado vuelta desde 30: el radio 21 es el 9 de la pieza.
            rapido(&mut w, Marco::adentro(Q64::de_entero(30)), Punto2::new(Q64::de_entero(2), Q64::de_entero(21)));
        }
        let g = String::from_utf8(g).unwrap();
        assert_eq!(g, "T0313\nG50 S2500\nG96 S180 M3\nT0313\nG97 S800 M3\nG0 X42 Z2\nG0 X18 Z2\n");
    }
}
