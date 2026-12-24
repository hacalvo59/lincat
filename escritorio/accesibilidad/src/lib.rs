//! Lee desde afuera lo que una app del escritorio publica de sus widgets por el canal de
//! accesibilidad: su nombre, su papel (botón, etiqueta…) y el lugar donde quedaron. Es lo
//! mismo que usan los lectores de pantalla. No se carga nada de la app ni de su biblioteca:
//! solo se pregunta.
//!
//! ```text
//!  bus de la sesión ──GetAddress──▶ dirección del canal de accesibilidad
//!  canal ──GetChildren(raíz)──▶ las apps ──Name──▶ la que buscamos
//!        ──GetChildren──▶ sus widgets, en árbol ──GetRole, Name, GetExtents──▶ el lugar
//! ```
//!
//! Sin alloc: la pila del recorrido la da quien llama (`&mut [Nodo]`) y lo que se encuentra
//! va a su `&mut [Widget]`; si no entra, se dice.

#![no_std]

pub mod dbus;

use dbus::{Conexion, Falla, Pedido};

/// El papel de un botón (el número que usa el canal de accesibilidad).
pub const BOTON: u32 = 43;
/// Lo más largo que se guarda de un nombre (del bus, de un objeto o de un widget).
pub const MAX_NOMBRE: usize = 96;

/// Un texto chico guardado en el lugar.
#[derive(Copy, Clone)]
pub struct Texto {
    b: [u8; MAX_NOMBRE],
    n: u8,
}

impl Texto {
    pub const VACIO: Texto = Texto { b: [0; MAX_NOMBRE], n: 0 };

    /// Copia `t`; si no entra, da `None`.
    pub fn de(t: &[u8]) -> Option<Texto> {
        if t.len() > MAX_NOMBRE {
            return None;
        }
        let mut x = Texto::VACIO;
        x.b[..t.len()].copy_from_slice(t);
        x.n = t.len() as u8;
        Some(x)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.b[..self.n as usize]
    }

    /// El texto para mostrar (si no es UTF-8 válido, vacío).
    pub fn como_str(&self) -> &str {
        core::str::from_utf8(self.bytes()).unwrap_or("")
    }
}

/// Un objeto del canal: quién lo atiende (el nombre en el bus) y su ruta.
#[derive(Copy, Clone)]
pub struct Nodo {
    pub bus: Texto,
    pub ruta: Texto,
}

impl Nodo {
    pub const VACIO: Nodo = Nodo { bus: Texto::VACIO, ruta: Texto::VACIO };
}

/// Dónde quedó un widget, en píxeles, contado desde la esquina de su ventana.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Lugar {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

/// Un widget encontrado.
#[derive(Copy, Clone)]
pub struct Widget {
    pub nombre: Texto,
    pub papel: u32,
    pub lugar: Lugar,
}

impl Widget {
    pub const VACIO: Widget = Widget { nombre: Texto::VACIO, papel: 0, lugar: Lugar { x: 0, y: 0, ancho: 0, alto: 0 } };
}

/// Qué puede pasar al recorrer.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tope {
    /// El árbol es más hondo de lo que entra en la pila que se dio.
    Pila,
    /// Hay más widgets de los que entran en la salida que se dio.
    Salida,
    /// Un nombre o una ruta más largos que `MAX_NOMBRE`.
    Nombre,
}

/// Lo que puede fallar: el bus o un tope.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Bus(Falla),
    Tope(Tope),
}

impl From<Falla> for Error {
    fn from(f: Falla) -> Self {
        Error::Bus(f)
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Bus(b) => write!(f, "{b}"),
            Error::Tope(Tope::Pila) => write!(f, "el árbol de widgets no entra en la pila"),
            Error::Tope(Tope::Salida) => write!(f, "hay más widgets de los que entran"),
            Error::Tope(Tope::Nombre) => write!(f, "un nombre es más largo de lo que se guarda"),
        }
    }
}

/// La entrada al canal de accesibilidad.
pub struct Accesibilidad {
    con: Conexion,
}

impl Accesibilidad {
    /// Pide la dirección del canal al bus de la sesión (`direccion_sesion`, la de
    /// DBUS_SESSION_BUS_ADDRESS) y se conecta a él.
    pub fn abrir(direccion_sesion: &[u8]) -> Result<Accesibilidad, Error> {
        let mut direccion = [0u8; 256];
        let n = {
            let mut sesion = Conexion::abrir(direccion_sesion)?;
            let mut p = Pedido::llamada(b"org.a11y.Bus", b"/org/a11y/bus", b"org.a11y.Bus", b"GetAddress", b"");
            let r = sesion.llamar(&mut p)?;
            let t = sesion.lector(r).texto().ok_or(Falla::Respuesta)?;
            if t.len() > direccion.len() {
                return Err(Error::Tope(Tope::Nombre));
            }
            direccion[..t.len()].copy_from_slice(t);
            t.len()
        };
        Ok(Accesibilidad { con: Conexion::abrir(&direccion[..n])? })
    }

    /// Los hijos de `nodo`, uno por uno, a `cada` (que puede cortar devolviendo `false`).
    fn hijos(&mut self, nodo: &Nodo, cada: &mut dyn FnMut(Nodo) -> Result<bool, Error>) -> Result<(), Error> {
        self.hijos_desde(nodo, 0, cada)
    }

    /// Como `hijos`, salteando los primeros `desde`. La lista llega como a(so): el largo en
    /// bytes y cada estructura alineada a 8. Se copian de a 64 antes de seguir, porque la
    /// próxima pregunta pisa la entrada; si hay más, se vuelve a preguntar desde donde quedó.
    fn hijos_desde(&mut self, nodo: &Nodo, desde: usize, cada: &mut dyn FnMut(Nodo) -> Result<bool, Error>) -> Result<(), Error> {
        let mut desde = desde;
        loop {
            let mut lista = [Nodo::VACIO; 64];
            let mut cuantos = 0;
            let mut p = Pedido::llamada(nodo.bus.bytes(), nodo.ruta.bytes(), b"org.a11y.atspi.Accessible", b"GetChildren", b"");
            let r = self.con.llamar(&mut p)?;
            let mut quedan = false;
            {
                let mut l = self.con.lector(r);
                let total = l.u32().ok_or(Falla::Respuesta)? as usize;
                l.alinear(8);
                let fin = l.i + total;
                let mut k = 0;
                while l.i < fin {
                    l.alinear(8);
                    let bus = l.texto().ok_or(Falla::Respuesta)?;
                    let ruta = l.texto().ok_or(Falla::Respuesta)?;
                    if k >= desde {
                        if cuantos == lista.len() {
                            quedan = true;
                            break;
                        }
                        lista[cuantos] = Nodo {
                            bus: Texto::de(bus).ok_or(Error::Tope(Tope::Nombre))?,
                            ruta: Texto::de(ruta).ok_or(Error::Tope(Tope::Nombre))?,
                        };
                        cuantos += 1;
                    }
                    k += 1;
                }
            }
            self.con.soltar(r);
            for n in &lista[..cuantos] {
                if !cada(*n)? {
                    return Ok(());
                }
            }
            if !quedan {
                return Ok(());
            }
            desde += cuantos;
        }
    }

    /// El nombre de un nodo.
    pub fn nombre(&mut self, nodo: &Nodo) -> Result<Texto, Error> {
        let mut p = Pedido::llamada(nodo.bus.bytes(), nodo.ruta.bytes(), b"org.freedesktop.DBus.Properties", b"Get", b"ss");
        p.texto(b"org.a11y.atspi.Accessible").texto(b"Name");
        let r = self.con.llamar(&mut p)?;
        let t = {
            let mut l = self.con.lector(r);
            let firma = l.firma().ok_or(Falla::Respuesta)?;
            if firma != b"s" {
                return Err(Error::Bus(Falla::Respuesta));
            }
            let s = l.texto().ok_or(Falla::Respuesta)?;
            // Un nombre largo se corta: alcanza para reconocerlo.
            Texto::de(&s[..s.len().min(MAX_NOMBRE)]).ok_or(Error::Tope(Tope::Nombre))?
        };
        self.con.soltar(r);
        Ok(t)
    }

    /// El papel de un nodo (botón, etiqueta…).
    pub fn papel(&mut self, nodo: &Nodo) -> Result<u32, Error> {
        let mut p = Pedido::llamada(nodo.bus.bytes(), nodo.ruta.bytes(), b"org.a11y.atspi.Accessible", b"GetRole", b"");
        let r = self.con.llamar(&mut p)?;
        let v = self.con.lector(r).u32().ok_or(Falla::Respuesta)?;
        self.con.soltar(r);
        Ok(v)
    }

    /// Dónde quedó un nodo, contado desde la esquina de su ventana.
    pub fn lugar(&mut self, nodo: &Nodo) -> Result<Lugar, Error> {
        const VENTANA: u32 = 1;
        let mut p = Pedido::llamada(nodo.bus.bytes(), nodo.ruta.bytes(), b"org.a11y.atspi.Component", b"GetExtents", b"u");
        p.u32(VENTANA);
        let r = self.con.llamar(&mut p)?;
        let lugar = {
            let mut l = self.con.lector(r);
            l.alinear(8);
            Lugar {
                x: l.i32().ok_or(Falla::Respuesta)?,
                y: l.i32().ok_or(Falla::Respuesta)?,
                ancho: l.i32().ok_or(Falla::Respuesta)?,
                alto: l.i32().ok_or(Falla::Respuesta)?,
            }
        };
        self.con.soltar(r);
        Ok(lugar)
    }

    /// La primera app cuyo nombre contiene `pedazo`.
    pub fn buscar_app(&mut self, pedazo: &[u8]) -> Result<Option<Nodo>, Error> {
        let raiz = Nodo {
            bus: Texto::de(b"org.a11y.atspi.Registry").unwrap_or(Texto::VACIO),
            ruta: Texto::de(b"/org/a11y/atspi/accessible/root").unwrap_or(Texto::VACIO),
        };
        let mut apps = [Nodo::VACIO; 64];
        let mut n = 0;
        let mut lleno = false;
        self.hijos(&raiz, &mut |a| {
            if n == apps.len() {
                lleno = true;
                return Ok(false);
            }
            apps[n] = a;
            n += 1;
            Ok(true)
        })?;
        for a in &apps[..n] {
            // Una app que no contesta (se cerró a medias) no corta la búsqueda.
            match self.nombre(a) {
                Ok(t) if contiene(t.bytes(), pedazo) => return Ok(Some(*a)),
                Ok(_) | Err(Error::Bus(Falla::Error)) => {}
                Err(e) => return Err(e),
            }
        }
        if lleno {
            return Err(Error::Tope(Tope::Salida));
        }
        Ok(None)
    }

    /// Recorre el árbol de `app` y anota en `salida` los widgets de papel `papel`, con su
    /// nombre y su lugar. `pila` es el lugar para lo que falta visitar. Da cuántos encontró.
    pub fn recorrer(&mut self, app: &Nodo, papel: u32, pila: &mut [Nodo], salida: &mut [Widget]) -> Result<usize, Error> {
        if pila.is_empty() {
            return Err(Error::Tope(Tope::Pila));
        }
        pila[0] = *app;
        let mut arriba = 1;
        let mut hallados = 0;
        while arriba > 0 {
            arriba -= 1;
            let nodo = pila[arriba];
            if self.papel(&nodo)? == papel {
                if hallados == salida.len() {
                    return Err(Error::Tope(Tope::Salida));
                }
                salida[hallados] = Widget { nombre: self.nombre(&nodo)?, papel, lugar: self.lugar(&nodo)? };
                hallados += 1;
            }
            let base = arriba;
            let mut tope = false;
            self.hijos(&nodo, &mut |h| {
                if arriba == pila.len() {
                    tope = true;
                    return Ok(false);
                }
                pila[arriba] = h;
                arriba += 1;
                Ok(true)
            })?;
            if tope {
                return Err(Error::Tope(Tope::Pila));
            }
            // Los hermanos se dan vuelta en la pila: así el primero sale primero y lo hallado
            // queda en el orden de la app.
            pila[base..arriba].reverse();
        }
        Ok(hallados)
    }
}

/// ¿`t` contiene `pedazo`?
fn contiene(t: &[u8], pedazo: &[u8]) -> bool {
    pedazo.is_empty() || t.windows(pedazo.len()).any(|w| w == pedazo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busca_un_pedazo_del_nombre() {
        assert!(contiene(b"gtk4-builder-tool", b"builder"));
        assert!(!contiene(b"nautilus", b"builder"));
        assert!(contiene(b"x", b""));
    }

    #[test]
    fn un_texto_largo_no_entra_y_lo_dice() {
        assert!(Texto::de(&[b'a'; MAX_NOMBRE]).is_some());
        assert!(Texto::de(&[b'a'; MAX_NOMBRE + 1]).is_none());
        assert_eq!(Texto::de(b"Uno").map(|t| t.como_str() == "Uno"), Some(true));
    }
}
