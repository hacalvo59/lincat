//! El tallado de superficies en la app: la memoria de la tabla del relieve (la da `main`), el
//! tamaño de las celdas, la tabla armada con los relieves de los sketchs de la cara y las
//! operaciones que se proponen (desbaste con una fresa plana y acabado con una de bola). Los
//! relieves «imagen» leen su PNG con [`crate::imagen_relieve`].
//!
//! Las operaciones del relieve no usan trazos del dibujo: van con una capa interna
//! ([`CAPA_DESBASTE`], [`CAPA_ACABADO`]) que las nombra en el gestor.

use cam_biblioteca::biblioteca::Biblioteca;
use cam_biblioteca::herramienta::{CorteLateral, TipoPunta};
use cam_biblioteca::nombre::Nombre;
use cam_biblioteca::proceso::{Operacion, Proceso, Profundidad, RelieveOp, TipoOperacion};
use croquis::Croquis;
use motor::q64::{Punto2, Q64};
use relieve::{Rejilla, Tabla};

/// Celdas de la tabla, como mucho (1000 × 1000; con las tres tablas, unos 40 MB que se tocan
/// solo al tallar).
pub const CELDAS: usize = 1 << 20;
/// La celda más chica (mm).
const CELDA_MIN: Q64 = Q64::de_fraccion(1, 10);

pub const CAPA_DESBASTE: &str = "#RELIEVE DESBASTE";
pub const CAPA_ACABADO: &str = "#RELIEVE ACABADO";
/// La capa de los contornos en V del diseño (los trazos tal cual, para su operación).
pub const CAPA_EN_V: &str = "#TALLADO V";

/// El largo de cada parte de la memoria (para `main`).
pub const LARGO_TRABAJO: usize = relieve::largo_trabajo(relieve::MAX_LADO);
pub const LARGO_HUELLA: usize = relieve::fresa::largo_huella(relieve::fresa::MAX_RADIO_CELDAS);

/// El trabajo de una fila del tallado en V (para `main`).
pub const LARGO_TRABAJO_V: usize = relieve::en_v::largo_trabajo(relieve::MAX_LADO);

/// La memoria del tallado en V (la misma cantidad de celdas que el relieve; se toca solo al
/// tallar en V).
pub type MemoriaV<'a> = cam_biblioteca::generador_en_v::MemoriaV<'a>;

/// La memoria del relieve.
pub struct MemoriaRelieve<'a> {
    pub alturas: &'a mut [Q64],
    pub dist: &'a mut [i64],
    pub trabajo: &'a mut [i64],
    pub huella: &'a mut [Q64],
    pub z: &'a mut [Q64],
    /// La distancia a la línea del medio (molduras de borde a borde).
    pub medio: &'a mut [i64],
}

/// ¿El proceso tiene operaciones de relieve activas?
pub fn usa_relieve(p: &Proceso) -> bool {
    p.operaciones.iter().any(|o| o.activa && o.tipo == TipoOperacion::Relieve)
}

/// El radio de la fresa más grande de las operaciones de relieve.
fn radio_mayor(p: &Proceso, b: &Biblioteca) -> Q64 {
    p.operaciones.iter().filter(|o| o.activa && o.tipo == TipoOperacion::Relieve).filter_map(|o| b.buscar(o.herramienta)).map(|f| f.herramienta.diametro.mul(Q64::MEDIO)).fold(Q64::CERO, Q64::max)
}

/// La rejilla que cubre `caja` más el radio de la fresa (para que pase alrededor del relieve):
/// la celda más chica que entra en [`CELDAS`] y deja la fresa en su huella, de a centésimas.
pub fn rejilla(caja: (Punto2, Punto2), radio: Q64) -> Result<Rejilla, &'static str> {
    let borde = radio + CELDA_MIN;
    let (a, b) = (Punto2::new(caja.0.x - borde, caja.0.y - borde), Punto2::new(caja.1.x + borde, caja.1.y + borde));
    let (ancho, alto) = (b.x - a.x, b.y - a.y);
    let area = ancho.mul(alto);
    let por_cantidad = (area / Q64::de_entero(CELDAS as i64)).raiz();
    let por_fresa = radio / Q64::de_entero(relieve::fresa::MAX_RADIO_CELDAS as i64);
    let por_lado = ancho.max(alto) / Q64::de_entero(relieve::MAX_LADO as i64);
    let celda = CELDA_MIN.max(por_cantidad).max(por_fresa).max(por_lado);
    // De a centésimas, para arriba (techo).
    let centesimas = -(-(celda.mul(Q64::de_entero(100)))).piso();
    let paso = Q64::de_fraccion(centesimas, 100);
    let r = Rejilla::cubrir(a, b, paso).map_err(|_| "el relieve es demasiado grande para la tabla")?;
    if r.celdas() > CELDAS {
        return Err("el relieve es demasiado grande para la tabla");
    }
    Ok(r)
}

/// Arma la tabla del relieve con `croquis` (los de la cara), en la memoria `m`. `None` si no
/// hay relieves que valgan.
pub fn armar<'m>(croquis: &[&Croquis], p: &Proceso, b: &Biblioteca, alturas: &'m mut [Q64], dist: &'m mut [i64], trabajo: &'m mut [i64], medio: &'m mut [i64], imagen: &mut crate::imagen_relieve::CacheImagen) -> Result<Option<Tabla<'m>>, &'static str> {
    let mut caja: Option<(Punto2, Punto2)> = None;
    for c in croquis {
        if let Some((x, y)) = c.caja_relieves() {
            caja = Some(match caja {
                None => (x, y),
                Some((a, b)) => (Punto2::new(a.x.min(x.x), a.y.min(x.y)), Punto2::new(b.x.max(y.x), b.y.max(y.y))),
            });
        }
    }
    let Some(caja) = caja else { return Ok(None) };
    let r = rejilla(caja, radio_mayor(p, b))?;
    let mut tabla = Tabla::nueva(r, alturas, dist, trabajo).and_then(|t| t.con_medio(medio)).map_err(|_| "no alcanza la memoria del relieve")?;
    for c in croquis {
        let img = if c.hay_imagen() {
            if c.imagen.ruta().is_empty() {
                return Err("un relieve «imagen» no tiene imagen: elegila con Tallado → Imagen");
            }
            Some(imagen.cargar(c.imagen.ruta())?)
        } else {
            None
        };
        c.armar_relieve(&mut tabla, img).map_err(|e| match e {
            relieve::ErrorRelieve::Imagen => "la imagen del relieve no entra en su contorno",
            _ => "un contorno del relieve es demasiado complejo",
        })?;
    }
    Ok(Some(tabla))
}

/// Las dos operaciones del relieve: desbaste con la fresa plana y acabado con la de bola (si
/// no hay, la en V; si no, la plana). La profundidad «pasante» es a la medida del relieve.
pub fn propuestas(b: &Biblioteca) -> [Operacion; 2] {
    let corta = |p: fn(TipoPunta) -> bool| b.iter().find(|f| f.herramienta.corte_lateral == CorteLateral::Si && p(f.herramienta.tipo_punta)).map(|f| f.numero_t);
    let plana = b.activa.filter(|&t| b.buscar(t).is_some_and(|f| f.herramienta.corte_lateral == CorteLateral::Si && f.herramienta.tipo_punta.es_plana())).or_else(|| corta(|p| p.es_plana())).unwrap_or(1);
    let bola = corta(|p| matches!(p, TipoPunta::Esferica { .. })).or_else(|| corta(|p| matches!(p, TipoPunta::Pasante { .. }))).unwrap_or(plana);
    let una = |capa: &str, t: u32, acabado: bool, nombre: &str| {
        let mut o = Operacion::nueva(TipoOperacion::Relieve, Nombre::nuevo(capa), t);
        o.nombre = Nombre::nuevo(nombre);
        o.profundidad = Profundidad::Pasante;
        o.relieve = RelieveOp { acabado, en_y: false, tensor: false };
        o.sobremetal = if acabado { Q64::CERO } else { Q64::de_fraccion(3, 10) };
        o
    };
    [una(CAPA_DESBASTE, plana, false, "Relieve desbaste"), una(CAPA_ACABADO, bola, true, "Relieve acabado")]
}

/// La operación del tallado en V del diseño: con la fresa en V (si no hay, el grabador; si no,
/// la activa) y el tope de los contornos (0: el de fábrica).
pub fn propuesta_en_v(b: &Biblioteca, tope: Q64) -> Operacion {
    let en_v = b.iter().find(|f| f.herramienta.corte_lateral == CorteLateral::Si && f.herramienta.tan_medio_angulo_punta().is_some_and(|t| t > Q64::CERO)).map(|f| f.numero_t);
    let grabador = b.iter().find(|f| f.herramienta.tipo == cam_biblioteca::herramienta::TipoHerramienta::Grabador).map(|f| f.numero_t);
    let t = en_v.or(grabador).or(b.activa).unwrap_or(1);
    let mut o = Operacion::nueva(TipoOperacion::TalladoV, Nombre::nuevo(CAPA_EN_V), t);
    o.nombre = Nombre::nuevo("Tallado en V");
    o.profundidad = Profundidad::Fija(if tope > Q64::CERO { tope } else { Q64::de_entero(cam_biblioteca::proceso::PROFUNDIDAD_EN_V) });
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_celda_entra_en_la_tabla_y_en_la_huella() {
        // Una flor de 100 mm con bola de 3: celdas de 0,1 (más 1 centésima por el techo).
        let r = rejilla((Punto2::de_enteros(0, 0), Punto2::de_enteros(100, 100)), Q64::de_fraccion(3, 2)).unwrap();
        assert!(r.paso <= Q64::de_fraccion(11, 100) && r.celdas() <= CELDAS, "{:?}", r.paso);
        // Una mesa de 1200 × 800: más grande, pero siempre dentro de la tabla.
        let r = rejilla((Punto2::de_enteros(0, 0), Punto2::de_enteros(1200, 800)), Q64::de_entero(3)).unwrap();
        assert!(r.celdas() <= CELDAS && r.nx <= relieve::MAX_LADO);
        // Una fresa de 20 de radio: la celda crece para que quepa en la huella.
        let r = rejilla((Punto2::de_enteros(0, 0), Punto2::de_enteros(50, 50)), Q64::de_entero(20)).unwrap();
        assert!(Q64::de_entero(20) / r.paso <= Q64::de_entero(relieve::fresa::MAX_RADIO_CELDAS as i64));
    }

    #[test]
    fn propone_plana_y_bola() {
        let b = Biblioteca::de_fabrica();
        let [d, a] = propuestas(&b);
        assert!(!d.relieve.acabado && a.relieve.acabado);
        assert!(b.buscar(d.herramienta).unwrap().herramienta.tipo_punta.es_plana());
        assert!(matches!(b.buscar(a.herramienta).unwrap().herramienta.tipo_punta, TipoPunta::Esferica { .. }));
        assert_eq!(a.capa.como_str(), CAPA_ACABADO);
    }

    #[test]
    fn propone_la_fresa_en_v() {
        let b = Biblioteca::de_fabrica();
        let o = propuesta_en_v(&b, Q64::CERO);
        assert_eq!((o.tipo, o.capa.como_str()), (TipoOperacion::TalladoV, CAPA_EN_V));
        assert!(b.buscar(o.herramienta).unwrap().herramienta.tan_medio_angulo_punta().is_some());
        assert_eq!(o.profundidad, Profundidad::Fija(Q64::de_entero(3)));
        assert_eq!(propuesta_en_v(&b, Q64::de_entero(2)).profundidad, Profundidad::Fija(Q64::de_entero(2)));
    }
}
