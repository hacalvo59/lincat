//! **El cubo en la interfaz** (paso 5): lo que necesita una pantalla para mostrar la maya y el
//! código W al lado, sin saber de pantallas.
//!
//! - [`leer_w`]: el código W (escrito o editado a mano) al croquis del espacio: lo lee, resuelve
//!   las relaciones y cotas, hace la pasada exacta y lo acondiciona al cubo.
//! - [`caras`]: las caras de la maya desplegada, con su lugar y sus medidas en el lienzo.
//! - [`trazos`]: **lo que leen los cubos** (la regla de la lectura: el dato no se toca; se lee el
//!   tensor en sus ticks), en tramos rectos sobre el lienzo, con su capa y su operación. Las rectas
//!   y las letras, en cada tick; los arcos, un tramo por grado; los agujeros, un punto.
//!
//! Sin asignación dinámica.

use super::{ErrorCapas, ErrorSalida, Espacio};
use croquis::codigo_w::{leer, ErrorW, Operacion, Programa};
use croquis::cubo::{acondicionar, cargar, Tipo};
// Lo que se lee del cubo y lo que da la vista: Q64.
use motor::q64::{Punto2, Punto2 as P64};
use tensor::canales::VUELTA;
use tensor::maya::cara;

/// Tramos por vuelta entera al dibujar un arco.
const TRAMOS_VUELTA: i64 = 360;

/// **Leer el código W** en el croquis del espacio, listo para cargar en el cubo.
pub fn leer_w(esp: &mut Espacio, texto: &str) -> Result<Programa, ErrorW> {
    let prog = leer(texto, esp.croquis)?;
    // Con relaciones o cotas: el resolutor y la pasada exacta, antes de acondicionar.
    if esp.croquis.n_restricciones > 0 {
        esp.resolutor.resolver(esp.croquis);
        esp.croquis.exacto();
    }
    acondicionar(esp.croquis, esp.octavo);
    Ok(prog)
}

/// Una cara de la maya en el lienzo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CaraVista {
    /// La casilla del desplegado (el byte de la maya) y la cara del bloque que va ahí.
    pub casilla: u8,
    pub cara: u8,
    pub nombre: &'static str,
    /// Dónde empieza y cuánto mide (u, v en mm, crudos Q64).
    pub origen: [i128; 2],
    pub medidas: [i128; 2],
}

/// **Las caras** de la maya del programa, en el lienzo.
pub fn caras(prog: &Programa) -> impl Iterator<Item = CaraVista> + '_ {
    let lados = prog.lados.map(|l| l.0);
    (0..6u8).filter_map(move |casilla| {
        let origen = prog.maya.origen(casilla)?;
        let c = prog.maya.byte(casilla).cara() % 6;
        let medidas = prog.maya.medidas(casilla, lados);
        Some(CaraVista { casilla, cara: c, nombre: cara::NOMBRES[c as usize], origen, medidas })
    })
}

/// Un tramo de lo que leen los cubos (en el lienzo, mm Q64).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TrazoVista {
    pub a: Punto2,
    pub b: Punto2,
    pub capa: u8,
    pub operacion: Operacion,
    /// Un agujero: `a == b`, el punto.
    pub agujero: bool,
}

/// **Lo que leen los cubos**: carga el croquis del espacio y lee cada carril en sus ticks;
/// cuántos carriles.
pub fn trazos(esp: &mut Espacio, prog: &Programa, mut f: impl FnMut(TrazoVista)) -> Result<usize, ErrorCapas> {
    let (c, octavo, mut b, tabla, _, _) = esp.partes();
    let h = cargar(c, octavo, &mut b).map_err(|e| ErrorCapas::Salida(ErrorSalida::Carga(e)))?;
    if tabla.len() < c.n_puntos {
        return Err(ErrorCapas::Salida(ErrorSalida::SinLugar));
    }
    for (i, p) in c.puntos[..c.n_puntos].iter().enumerate() {
        tabla[i] = p.p;
    }
    let tablas: [&[P64]; 4] = [&tabla[..c.n_puntos], octavo, &b.radios[..h.radios], &b.texto[..h.texto]];
    for ca in &b.carriles[..h.carriles] {
        let operacion = prog.ajuste(ca.capa).operacion;
        let v = &b.pedazos[ca.ini..ca.ini + ca.n];
        if ca.tipo == Tipo::Agujero {
            let q = v[0].en(&tablas, 0);
            f(TrazoVista { a: q, b: q, capa: ca.capa, operacion, agujero: true });
            continue;
        }
        // El último pedazo es la punta final (quieta).
        for p in v[..v.len().saturating_sub(1)].iter().filter(|p| p.cuantos != 0) {
            let n = p.cuantos.abs();
            let m = if p.es_arco() { (n * TRAMOS_VUELTA / VUELTA).max(2) } else { n };
            let mut a = p.en(&tablas, 0);
            for j in 1..=m {
                let q = p.en(&tablas, ((j * n) << 32) / m);
                f(TrazoVista { a, b: q, capa: ca.capa, operacion, agujero: false });
                a = q;
            }
        }
    }
    Ok(h.carriles)
}
