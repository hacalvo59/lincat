//! **La tabla de atajos:** qué combinación de teclas hace qué orden de la app, configurable. Las
//! combinaciones se escriben como texto («Ctrl+Mayús+S», «Alt+F4», «Ctrl+/») y se leen y escriben
//! así (para los menús y para un archivo de configuración: `guardar = Ctrl+S`).
//!
//! Las teclas se nombran por su lugar en el teclado de EE. UU. (como hacen los programas):
//! Ctrl+/ es la tecla de la barra de ese teclado, aunque en otro diga «-».

use rustgraph_teclado::{caracter_de, codigo, Distribucion, Teclado};

/// Cuántos atajos entran en la tabla.
pub const MAX_ATAJOS: usize = 128;

/// Una combinación de teclas.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Combinacion {
    pub tecla: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub mayus: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorAtajo {
    /// La tabla está llena.
    Lleno,
    /// El texto no es una combinación que se entienda.
    Malo,
    /// La combinación ya es de otra orden.
    Repetido(u16),
    /// En la configuración, una orden que la app no conoce.
    OrdenDesconocida,
}

/// Las teclas con nombre.
const NOMBRES: [(&str, u32); 22] = [
    ("Enter", codigo::ENTER),
    ("Esc", codigo::ESC),
    ("Tab", codigo::TAB),
    ("Espacio", codigo::ESPACIO),
    ("Retroceso", codigo::RETROCESO),
    ("Supr", codigo::SUPRIMIR),
    ("Inicio", codigo::INICIO),
    ("Fin", codigo::FIN),
    ("RePág", codigo::RE_PAG),
    ("AvPág", codigo::AV_PAG),
    ("Arriba", codigo::ARRIBA),
    ("Abajo", codigo::ABAJO),
    ("Izquierda", codigo::IZQUIERDA),
    ("Derecha", codigo::DERECHA),
    ("F1", 59),
    ("F2", 60),
    ("F3", 61),
    ("F4", 62),
    ("F5", 63),
    ("F6", 64),
    ("F11", 87),
    ("F12", 88),
];

/// Las que faltan de las F (F7 a F10).
const F7_F10: [(&str, u32); 4] = [("F7", 65), ("F8", 66), ("F9", 67), ("F10", 68)];

/// La tecla (del teclado de EE. UU.) que escribe `c` sin Mayús.
fn tecla_de_caracter(c: char) -> Option<u32> {
    let c = c.to_ascii_lowercase();
    (1..90).find(|&k| caracter_de(Distribucion::Us, k, false, false) == Some(c))
}

impl Combinacion {
    /// Lee «Ctrl+Mayús+S». Acepta Ctrl, Alt, Mayús (o Shift), en cualquier orden, y una tecla.
    pub fn leer(texto: &str) -> Option<Combinacion> {
        let mut c = Combinacion { tecla: 0, ctrl: false, alt: false, mayus: false };
        let texto = texto.trim();
        if texto.is_empty() {
            return None;
        }
        // La tecla es lo último; «Ctrl++» es Ctrl y la tecla «+».
        let (mods, tecla) = match texto.strip_suffix("++") {
            Some(m) => (m, "+"),
            None => match texto.rsplit_once('+') {
                Some((m, t)) => (m, t),
                None => ("", texto),
            },
        };
        for m in mods.split('+').filter(|m| !m.is_empty()) {
            match m.trim() {
                x if x.eq_ignore_ascii_case("ctrl") => c.ctrl = true,
                x if x.eq_ignore_ascii_case("alt") => c.alt = true,
                x if x.eq_ignore_ascii_case("mayús") || x.eq_ignore_ascii_case("mayus") || x.eq_ignore_ascii_case("shift") => c.mayus = true,
                _ => return None,
            }
        }
        let tecla = tecla.trim();
        c.tecla = NOMBRES.iter().chain(F7_F10.iter()).find(|(n, _)| n.eq_ignore_ascii_case(tecla)).map(|(_, k)| *k).or_else(|| {
            let mut ch = tecla.chars();
            match (ch.next(), ch.next()) {
                (Some(x), None) => tecla_de_caracter(x),
                _ => None,
            }
        })?;
        Some(c)
    }

    /// La escribe como «Ctrl+Mayús+S». Devuelve cuántos bytes.
    pub fn escribir(&self, salida: &mut [u8]) -> usize {
        let mut n = 0;
        let mut poner = |t: &str, salida: &mut [u8]| {
            let b = t.as_bytes();
            if n + b.len() <= salida.len() {
                salida[n..n + b.len()].copy_from_slice(b);
                n += b.len();
            }
        };
        if self.ctrl {
            poner("Ctrl+", salida);
        }
        if self.alt {
            poner("Alt+", salida);
        }
        if self.mayus {
            poner("Mayús+", salida);
        }
        if let Some((nombre, _)) = NOMBRES.iter().chain(F7_F10.iter()).find(|(_, k)| *k == self.tecla) {
            poner(nombre, salida);
        } else if let Some(c) = caracter_de(Distribucion::Us, self.tecla, false, false) {
            let mut b = [0u8; 4];
            let s = c.to_ascii_uppercase().encode_utf8(&mut b);
            poner(s, salida);
        }
        n
    }

    /// ¿Es esta la combinación de la tecla `k` con los modificadores de `t`?
    pub fn coincide(&self, t: &Teclado, k: u32) -> bool {
        self.tecla == k && self.ctrl == t.ctrl && self.alt == t.alt && self.mayus == t.mayus
    }
}

/// La tabla: combinación → orden (un número de la app).
pub struct Atajos {
    a: [(Combinacion, u16); MAX_ATAJOS],
    n: usize,
}

impl Default for Atajos {
    fn default() -> Self {
        Self::nuevos()
    }
}

impl Atajos {
    pub const fn nuevos() -> Self {
        Self { a: [(Combinacion { tecla: 0, ctrl: false, alt: false, mayus: false }, 0); MAX_ATAJOS], n: 0 }
    }

    /// Asigna `combinacion` a la orden `orden`.
    pub fn registrar(&mut self, combinacion: &str, orden: u16) -> Result<(), ErrorAtajo> {
        let c = Combinacion::leer(combinacion).ok_or(ErrorAtajo::Malo)?;
        if let Some(&(_, o)) = self.a[..self.n].iter().find(|(x, _)| *x == c) {
            return if o == orden { Ok(()) } else { Err(ErrorAtajo::Repetido(o)) };
        }
        if self.n == MAX_ATAJOS {
            return Err(ErrorAtajo::Lleno);
        }
        self.a[self.n] = (c, orden);
        self.n += 1;
        Ok(())
    }

    /// Saca un atajo. `false` si no estaba.
    pub fn quitar(&mut self, combinacion: &str) -> bool {
        let Some(c) = Combinacion::leer(combinacion) else { return false };
        match self.a[..self.n].iter().position(|(x, _)| *x == c) {
            Some(i) => {
                self.a.copy_within(i + 1..self.n, i);
                self.n -= 1;
                true
            }
            None => false,
        }
    }

    /// La orden de la tecla `k` con el estado del teclado `t` (al apretarla).
    pub fn orden(&self, t: &Teclado, k: u32) -> Option<u16> {
        self.a[..self.n].iter().find(|(c, _)| c.coincide(t, k)).map(|(_, o)| *o)
    }

    /// El atajo de la orden `orden` escrito (para mostrarlo en un menú). 0 si no tiene.
    pub fn texto_de(&self, orden: u16, salida: &mut [u8]) -> usize {
        match self.a[..self.n].iter().find(|(_, o)| *o == orden) {
            Some((c, _)) => c.escribir(salida),
            None => 0,
        }
    }

    pub fn lista(&self) -> &[(Combinacion, u16)] {
        &self.a[..self.n]
    }

    /// Lee una configuración: una línea por atajo, `nombre = Combinación`; `#` comenta. Los nombres
    /// de las órdenes los da la app. Devuelve cuántos leyó, o la línea (desde 1) que no entendió.
    pub fn cargar(&mut self, texto: &str, ordenes: &[(&str, u16)]) -> Result<usize, (usize, ErrorAtajo)> {
        let mut k = 0;
        for (i, linea) in texto.lines().enumerate() {
            let linea = linea.split('#').next().unwrap_or("").trim();
            if linea.is_empty() {
                continue;
            }
            let (nombre, combinacion) = linea.split_once('=').ok_or((i + 1, ErrorAtajo::Malo))?;
            let orden = ordenes.iter().find(|(n, _)| *n == nombre.trim()).map(|(_, o)| *o).ok_or((i + 1, ErrorAtajo::OrdenDesconocida))?;
            self.registrar(combinacion, orden).map_err(|e| (i + 1, e))?;
            k += 1;
        }
        Ok(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn escrita(c: &Combinacion) -> std::string::String {
        let mut b = [0u8; 64];
        let n = c.escribir(&mut b);
        std::string::String::from_utf8(b[..n].to_vec()).unwrap()
    }

    #[test]
    fn leer_y_escribir() {
        let c = Combinacion::leer("Ctrl+Mayús+S").unwrap();
        assert_eq!((c.ctrl, c.alt, c.mayus), (true, false, true));
        assert_eq!(escrita(&c), "Ctrl+Mayús+S");
        assert_eq!(escrita(&Combinacion::leer("shift+ctrl+s").unwrap()), "Ctrl+Mayús+S");
        assert_eq!(escrita(&Combinacion::leer("Alt+F4").unwrap()), "Alt+F4");
        assert_eq!(escrita(&Combinacion::leer("F9").unwrap()), "F9");
        assert_eq!(escrita(&Combinacion::leer("Ctrl+/").unwrap()), "Ctrl+/");
        assert_eq!(Combinacion::leer("Ctrl+/").unwrap().tecla, 53);
        assert_eq!(escrita(&Combinacion::leer("Ctrl+Espacio").unwrap()), "Ctrl+Espacio");
        assert!(Combinacion::leer("Ctrl+Nada").is_none());
        assert!(Combinacion::leer("Hiper+S").is_none());
        assert!(Combinacion::leer("").is_none());
    }

    #[test]
    fn la_tabla() {
        const GUARDAR: u16 = 1;
        const SIMULAR: u16 = 2;
        let mut a = Atajos::nuevos();
        a.registrar("Ctrl+S", GUARDAR).unwrap();
        a.registrar("F5", SIMULAR).unwrap();
        assert_eq!(a.registrar("ctrl+s", SIMULAR), Err(ErrorAtajo::Repetido(GUARDAR)));
        assert_eq!(a.registrar("Ctrl+Algo", SIMULAR), Err(ErrorAtajo::Malo));
        let mut t = Teclado::default();
        t.ctrl = true;
        assert_eq!(a.orden(&t, 31), Some(GUARDAR)); // la tecla S
        t.ctrl = false;
        assert_eq!(a.orden(&t, 31), None);
        assert_eq!(a.orden(&t, 63), Some(SIMULAR));
        let mut b = [0u8; 32];
        let n = a.texto_de(GUARDAR, &mut b);
        assert_eq!(&b[..n], b"Ctrl+S");
        assert!(a.quitar("Ctrl+S"));
        assert!(!a.quitar("Ctrl+S"));
        // El tope.
        let mut a = Atajos::nuevos();
        let teclas = "abcdefghijklmnopqrstuvwxyz0123456789";
        let mut k = 0;
        'fuera: for mods in ["", "Ctrl+", "Alt+", "Ctrl+Alt+", "Mayús+"] {
            for c in teclas.chars() {
                let r = a.registrar(&std::format!("{mods}{c}"), k);
                if k as usize == MAX_ATAJOS {
                    assert_eq!(r, Err(ErrorAtajo::Lleno));
                    break 'fuera;
                }
                r.unwrap();
                k += 1;
            }
        }
        assert_eq!(a.lista().len(), MAX_ATAJOS);
    }

    #[test]
    fn configuracion() {
        let ordenes = [("guardar", 1), ("simular", 2), ("comentar", 3)];
        let mut a = Atajos::nuevos();
        let texto = "# atajos del CAM\nguardar = Ctrl+S\n\nsimular = F5   # la simulación\ncomentar = Ctrl+/\n";
        assert_eq!(a.cargar(texto, &ordenes), Ok(3));
        let mut b = Atajos::nuevos();
        assert_eq!(b.cargar("guardar = Ctrl+S\nvolar = F2", &ordenes), Err((2, ErrorAtajo::OrdenDesconocida)));
        assert_eq!(b.cargar("simular", &ordenes), Err((1, ErrorAtajo::Malo)));
    }
}
