//! **Del DXF al croquis sobre la maya**: cada figura va a la capa del croquis del ajuste de su capa
//! del dibujo; las capas del croquis se crean primero, **en el orden del proceso** (así el código
//! G sigue ese orden aunque el DXF traiga las figuras mezcladas). Las puntas que coinciden se
//! comparten (las cadenas quedan unidas); un arco de una vuelta entera es un círculo; un punto
//! suelto, un agujero. Lo que está en una capa que el proceso no nombra se cuenta y se deja.
//! Al final, el croquis se acondiciona al cubo (las puntas de los arcos en su casilla exacta).

use super::ProcesoCapas;
use croquis::codigo_w::{capa_para, Programa};
use croquis::cubo::acondicionar;
use croquis::Croquis;
use crate::proceso::PuntoCapa;
use dibujo::contorno::{Elemento, Figura};
use fijos::nombre::Nombre;
use dibujo::dxf::{leer, ErrorDxf, ItemDxf};
use motor::q64::{Punto2, Q64};

/// Lo leído.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Leido {
    /// Figuras del dibujo puestas en el croquis (rectas, arcos, círculos; una figura cuya capa está
    /// varias veces en el proceso cuenta una vez).
    pub figuras: usize,
    /// Puntos sueltos (agujeros).
    pub puntos: usize,
    /// Lo que estaba en capas que el proceso no nombra (se dejó afuera).
    pub sin_capa: usize,
}

/// Lo que no se pudo leer.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorCapas {
    Dxf(ErrorDxf),
    /// El croquis no tiene lugar (puntos, entidades o capas).
    Croquis(&'static str),
    DemasiadasCapas,
    /// La cara elegida no está en el desplegado de la maya.
    SinCara,
    Salida(super::ErrorSalida),
}

impl core::fmt::Display for ErrorCapas {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            ErrorCapas::Dxf(e) => write!(f, "el dibujo tiene un error ({e})"),
            ErrorCapas::Croquis(que) => write!(f, "el dibujo tiene más {que} de los que caben en el croquis"),
            ErrorCapas::DemasiadasCapas => write!(f, "el proceso tiene más de {} capas", super::MAX_CAPAS),
            ErrorCapas::SinCara => f.write_str("la cara elegida no está en el desplegado del bloque"),
            ErrorCapas::Salida(e) => write!(f, "{e}"),
        }
    }
}

/// Dos puntas a menos de esto (2⁻¹² mm ≈ 0,00024) son la misma (el DXF escribe las puntas
/// de los arcos y las rectas con decimales distintos).
const MISMA: Q64 = Q64(1 << 52);
/// Un arco de barrido mayor que esto (2π menos un poco) es un círculo.
const VUELTA_CASI: Q64 = Q64(Q64::TAU.0 - (1 << 48));

/// Lo que se va armando: el proceso, la capa del croquis de cada capa del proceso, el origen de
/// la cara y la cuenta.
struct Armado<'p> {
    p: &'p ProcesoCapas,
    capa_de: [u8; super::MAX_CAPAS],
    o: [i128; 2],
    h: Leido,
}

impl Armado<'_> {
    /// Un punto del dibujo en el lienzo: el que ya está ahí, o uno nuevo (fijo: es geometría).
    fn punto(&self, c: &mut Croquis, q: Punto2) -> Result<u16, ErrorCapas> {
        let q = Punto2::new(Q64(q.x.0 + self.o[0]), Q64(q.y.0 + self.o[1]));
        if let Some(i) = c.punto_cercano(q, MISMA) {
            return Ok(i);
        }
        let i = c.agregar_punto(q).ok_or(ErrorCapas::Croquis("puntos"))?;
        c.puntos[i as usize].fijo = true;
        Ok(i)
    }

    /// Una figura del dibujo, en cada capa del proceso que nombra su capa.
    fn figura(&mut self, c: &mut Croquis, e: &Elemento) -> Result<(), ErrorCapas> {
        let mut puesta = false;
        for i in self.p.buscar(&e.capa) {
            let capa = self.capa_de[i];
            match e.figura {
                Figura::Linea { a, b } => {
                    let (pa, pb) = (self.punto(c, a)?, self.punto(c, b)?);
                    c.agregar_linea(pa, pb, capa).ok_or(ErrorCapas::Croquis("entidades"))?;
                }
                Figura::Arco { c: ce, r, barrido, .. } if barrido.abs() >= VUELTA_CASI => {
                    let pc = self.punto(c, ce)?;
                    c.agregar_circulo(pc, r, capa).ok_or(ErrorCapas::Croquis("entidades"))?;
                }
                Figura::Arco { c: ce, r, ang, barrido } => {
                    // El croquis guarda los arcos antihorarios: de a hasta b.
                    let (a, b) = (ce.polar(r, ang), ce.polar(r, ang + barrido));
                    let (a, b) = if barrido.0 >= 0 { (a, b) } else { (b, a) };
                    let (pc, pa, pb) = (self.punto(c, ce)?, self.punto(c, a)?, self.punto(c, b)?);
                    c.agregar_arco(pc, pa, pb, capa).ok_or(ErrorCapas::Croquis("entidades"))?;
                }
            }
            puesta = true;
        }
        if puesta {
            self.h.figuras += 1;
        } else {
            self.h.sin_capa += 1;
        }
        Ok(())
    }

    /// Un punto suelto del dibujo (un agujero), en cada capa del proceso que nombra su capa.
    fn suelto(&mut self, c: &mut Croquis, q: Punto2, capa: &Nombre) -> Result<(), ErrorCapas> {
        let mut puesto = false;
        for i in self.p.buscar(capa) {
            let pq = self.punto(c, q)?;
            c.agregar_punto_suelto(pq, self.capa_de[i]).ok_or(ErrorCapas::Croquis("entidades"))?;
            puesto = true;
        }
        if puesto {
            self.h.puntos += 1;
        } else {
            self.h.sin_capa += 1;
        }
        Ok(())
    }
}

/// Empezar: limpia el croquis, arma el programa y crea las capas del croquis en el orden del
/// proceso.
fn empezar<'p>(p: &'p ProcesoCapas, c: &mut Croquis) -> Result<(Programa, Armado<'p>), ErrorCapas> {
    c.limpiar();
    let mut prog = Programa::VACIO;
    prog.maya = p.maya;
    prog.lados = p.lados;
    prog.cambio = p.cambio;
    // La capa 0 del croquis es la del ajuste inicial: cuenta desde el comienzo.
    let mut usadas = 1;
    let mut capa_de = [0u8; super::MAX_CAPAS];
    for (i, k) in p.capas().iter().enumerate() {
        capa_de[i] = capa_para(c, &mut prog, &mut usadas, k.ajuste).map_err(ErrorCapas::Croquis)?;
    }
    let o = p.maya.origen(p.cara).ok_or(ErrorCapas::SinCara)?;
    Ok((prog, Armado { p, capa_de, o, h: Leido::default() }))
}

/// **Leer el DXF** según el proceso, en el croquis `c` (lo limpia antes). Devuelve el programa
/// (la maya, los lados, el ajuste de cada capa, el cambio) y lo leído.
pub fn dxf_a_croquis(dxf: &[u8], p: &ProcesoCapas, octavo: &[motor::q64::Punto2], c: &mut Croquis) -> Result<(Programa, Leido), ErrorCapas> {
    let (prog, mut a) = empezar(p, c)?;
    let mut falla: Option<ErrorCapas> = None;
    leer(dxf, |item| {
        if falla.is_some() {
            return;
        }
        let r = match item {
            ItemDxf::Figura(e) => a.figura(c, &e),
            ItemDxf::Punto { p: q, capa, .. } => a.suelto(c, q, &capa),
        };
        if let Err(e) = r {
            falla = Some(e);
        }
    })
    .map_err(ErrorCapas::Dxf)?;
    if let Some(e) = falla {
        return Err(e);
    }
    acondicionar(c, octavo);
    Ok((prog, a.h))
}

/// **Las figuras ya leídas** del dibujo (lo que guarda la app al importar el DXF), según el
/// proceso, en el croquis `c` (lo limpia antes).
pub fn figuras_a_croquis(elementos: &[Elemento], puntos: &[PuntoCapa], p: &ProcesoCapas, octavo: &[motor::q64::Punto2], c: &mut Croquis) -> Result<(Programa, Leido), ErrorCapas> {
    let (prog, mut a) = empezar(p, c)?;
    for e in elementos {
        a.figura(c, e)?;
    }
    for q in puntos {
        a.suelto(c, q.p, &q.capa)?;
    }
    acondicionar(c, octavo);
    Ok((prog, a.h))
}
