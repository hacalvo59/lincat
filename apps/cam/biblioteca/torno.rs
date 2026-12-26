//! El trabajo de torno en el CAM. La pieza se dibuja como en el plano: **el medio perfil arriba
//! del eje**, con el frente a la derecha (la x más grande) y el plato a la izquierda. El eje es
//! una recta horizontal que va debajo de todo (la más baja del croquis): el perfil se mide
//! desde ella, esté donde esté el dibujo. Lo que va sobre el eje no cuenta, y la cara del fondo
//! que baja al eje tampoco (ahí se tronza).
//!
//! Con el perfil, el CAM arma el trabajo: el bruto (una barra un poco más grande que la pieza),
//! la plaquita de cilindrar y la cuchilla de la biblioteca, y las operaciones (refrentar,
//! desbastar, acabar y tronzar). El programa se verifica con la simulación del torno: que la
//! pieza que queda sea el perfil y que ningún rápido toque material.

use crate::biblioteca::{Biblioteca, Ficha};
use crate::contorno::Figura;
use crate::generador::{escritor, ErrorGenerar};
use crate::herramienta::{TipoHerramienta, TipoPunta};
use codigo_g::torno::PiezaTorno;
use motor::q64::{Punto2, Q64};
use trayectorias::torno::escritura::{encabezado, herramienta, pie, CorteTorno, HerramientaTorno, Velocidad};
use trayectorias::torno::operaciones::{acabar, desbastar, refrentar, tronzar, Bruto};
pub use trayectorias::torno::perfil::PerfilPieza;

/// Figuras del croquis que se miran, como mucho.
pub const MAX_FIGURAS: usize = 64;
/// Lo que se toma por el mismo punto al encadenar (mm).
const JUNTO: Q64 = Q64::de_fraccion(1, 1000);
/// La distancia entre muestras de la verificación (mm).
pub const PASO_VERIFICACION: Q64 = Q64::de_fraccion(1, 20);
/// Lo más que la pieza simulada puede apartarse del perfil (mm).
pub const DESVIO_ADMITIDO: Q64 = Q64::de_fraccion(1, 100);

fn junto(a: Punto2, b: Punto2) -> bool {
    a.cerca(&b, JUNTO)
}

/// La figura recorrida al revés.
fn al_reves(f: Figura) -> Figura {
    match f {
        Figura::Linea { a, b } => Figura::Linea { a: b, b: a },
        Figura::Arco { c, r, ang, barrido } => Figura::Arco { c, r, ang: ang + barrido, barrido: -barrido },
    }
}

/// ¿Está sobre el eje (una recta con las dos puntas en y = 0)?
fn sobre_el_eje(f: &Figura) -> bool {
    matches!(*f, Figura::Linea { a, b } if a.y.abs() <= JUNTO && b.y.abs() <= JUNTO)
}

/// La figura corrida `d`.
fn corrida(f: Figura, d: Punto2) -> Figura {
    match f {
        Figura::Linea { a, b } => Figura::Linea { a: a + d, b: b + d },
        Figura::Arco { c, r, ang, barrido } => Figura::Arco { c: c + d, r, ang, barrido },
    }
}

/// El medio perfil de la pieza desde las figuras del croquis.
pub fn perfil_de_figuras(figuras: impl Iterator<Item = Figura>) -> Result<PerfilPieza, &'static str> {
    let mut figs = [Figura::Linea { a: Punto2::ORIGEN, b: Punto2::ORIGEN }; MAX_FIGURAS];
    let mut n = 0;
    for f in figuras {
        if n == MAX_FIGURAS {
            return Err("el perfil de torno admite hasta 64 figuras");
        }
        figs[n] = f;
        n += 1;
    }
    if n == 0 {
        return Err("no hay perfil: dibujá el medio perfil arriba del eje, con el frente a la derecha");
    }
    // El eje: la recta horizontal más baja, que no tenga nada debajo.
    let horizontal = |f: &Figura| matches!(*f, Figura::Linea { a, b } if (a.y - b.y).abs() <= JUNTO);
    let eje = figs[..n].iter().filter(|f| horizontal(f)).map(|f| f.inicio().y).min().ok_or("falta el eje: dibujá una recta horizontal debajo del perfil, donde gira la pieza")?;
    if figs[..n].iter().any(|f| f.inicio().y < eje - JUNTO || f.fin().y < eje - JUNTO) {
        return Err("falta el eje: la recta horizontal más baja tiene figuras debajo (el perfil de torno va arriba del eje)");
    }
    // Todo medido desde el eje (y = 0); lo que va sobre él no es del perfil.
    let mut m = 0;
    for i in 0..n {
        let f = corrida(figs[i], Punto2::new(Q64::CERO, -eje));
        if !sobre_el_eje(&f) {
            figs[m] = f;
            m += 1;
        }
    }
    let n = m;
    if n == 0 {
        return Err("no hay perfil: arriba del eje no hay nada dibujado");
    }
    // El frente: la x más grande; arranca en su punto más bajo.
    let mut frente = figs[0].inicio();
    for f in &figs[..n] {
        for p in [f.inicio(), f.fin()] {
            if p.x > frente.x + JUNTO || ((p.x - frente.x).abs() <= JUNTO && p.y < frente.y) {
                frente = p;
            }
        }
    }
    let x0 = frente.x;
    let mut perfil = PerfilPieza::nuevo(frente.y);
    let mut usada = [false; MAX_FIGURAS];
    let mut p = frente;
    loop {
        let Some(i) = (0..n).find(|&i| !usada[i] && (junto(figs[i].inicio(), p) || junto(figs[i].fin(), p))) else { break };
        usada[i] = true;
        let f = if junto(figs[i].inicio(), p) { figs[i] } else { al_reves(figs[i]) };
        let b = f.fin();
        // La cara del fondo que baja al eje: ahí se tronza (no es del perfil).
        if matches!(f, Figura::Linea { .. }) && (b.x - p.x).abs() <= JUNTO && b.y <= JUNTO && b.y < p.y {
            p = b;
            continue;
        }
        let (z, r) = (b.x - x0, b.y.max(Q64::CERO));
        match f {
            Figura::Linea { .. } => perfil.recta(z, r),
            Figura::Arco { c, r: radio, ang, barrido } => {
                if barrido.abs() > Q64::PI + Q64::de_fraccion(1, 1_000_000) {
                    return Err("un arco del perfil de torno da más de media vuelta");
                }
                // Convexo si el medio del arco queda a la derecha de la cuerda (hacia afuera,
                // yendo hacia el plato).
                let medio = c.polar(radio, ang + barrido.mul(Q64::MEDIO));
                let d = b - p;
                let lado = (medio.x - p.x) * d.y - (medio.y - p.y) * d.x;
                perfil.arco(z, r, radio, lado > Q64::CERO)
            }
        }
        .map_err(|e| e.mensaje())?;
        p = b;
    }
    if (0..n).any(|i| !usada[i]) {
        return Err("hay figuras del croquis que no siguen el perfil desde el frente: el perfil de torno es una sola línea del frente al plato");
    }
    perfil.validar().map_err(|e| e.mensaje())?;
    Ok(perfil)
}

/// El trabajo de torno: el bruto, las herramientas y qué operaciones van.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcesoTorno {
    pub bruto: Bruto,
    /// El sobremetal que deja el desbaste para el acabado: en el radio y por el eje.
    pub sobre_x: Q64,
    pub sobre_z: Q64,
    /// La plaquita de cilindrar (número T) y la cuchilla de tronzar (si hay).
    pub cilindrar: u32,
    pub cuchilla: Option<u32>,
    pub refrentar: bool,
    pub desbastar: bool,
    pub acabar: bool,
    pub tronzar: bool,
    /// Cuánto se aparta la punta para moverse en rápido.
    pub despeje: Q64,
    /// El picoteo del tronzado (sin él, entra de una).
    pub picoteo: Option<Q64>,
    /// El origen de trabajo: 1 = G54 … 6 = G59.
    pub origen: u8,
}

impl ProcesoTorno {
    /// El trabajo de siempre para `perfil`: una barra de 2 mm más de diámetro que la pieza
    /// (al mm entero) con 1 mm para refrentar, la primera plaquita y la primera cuchilla de la
    /// biblioteca, y las cuatro operaciones.
    pub fn para(perfil: &PerfilPieza, biblioteca: &Biblioteca) -> Result<ProcesoTorno, &'static str> {
        let de_tipo = |t: TipoHerramienta| biblioteca.iter().find(|f| f.herramienta.tipo == t).map(|f| f.numero_t);
        let cilindrar = de_tipo(TipoHerramienta::Torno).ok_or("la biblioteca no tiene una herramienta de torno para cilindrar (tipo torno)")?;
        let diametro = perfil.radios().1.mul(Q64::de_entero(2));
        let entero = -(-diametro).piso();
        Ok(ProcesoTorno {
            bruto: Bruto { diametro: Q64::de_entero(entero + 2), sobre_frente: Q64::UNO },
            sobre_x: Q64::de_fraccion(3, 10),
            sobre_z: Q64::de_fraccion(1, 10),
            cilindrar,
            cuchilla: de_tipo(TipoHerramienta::Cuchilla),
            refrentar: true,
            desbastar: true,
            acabar: true,
            tronzar: true,
            despeje: Q64::UNO,
            picoteo: Some(Q64::de_entero(2)),
            origen: 1,
        })
    }
}

/// Cómo corta la ficha `f` en el torno.
fn corte_de(f: &Ficha, despeje: Q64) -> Result<CorteTorno, ErrorGenerar> {
    let h = &f.herramienta;
    if !h.tipo.es_de_torno() {
        return Err(ErrorGenerar::Parametro("la herramienta elegida no es de torno"));
    }
    let avance = f.corte.fz.ok_or(ErrorGenerar::Parametro("la herramienta de torno necesita su avance por vuelta (fz)"))?;
    let radio_punta = match h.tipo_punta {
        TipoPunta::Esferica { radio } => radio,
        _ => Q64::CERO,
    };
    Ok(CorteTorno {
        herramienta: HerramientaTorno { numero: f.numero_t, corrector: f.corrector_h, radio_punta, ancho: if h.tipo == TipoHerramienta::Cuchilla { h.diametro } else { Q64::CERO } },
        velocidad: match f.corte.vc {
            Some(vc) => Velocidad::Constante { vc, maxima: f.corte.rpm },
            None => Velocidad::Fija(f.corte.rpm),
        },
        avance,
        paso: f.corte.paso_z,
        despeje,
    })
}

/// Lo que se generó.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResumenTornoCam {
    pub operaciones: u32,
    pub pasadas: u32,
    pub cambios_herramienta: u32,
    pub lineas: u32,
}

/// Escribe el programa de torno de `p` para `perfil`.
pub fn generar(p: &ProcesoTorno, perfil: &PerfilPieza, biblioteca: &Biblioteca, decimales: u32, salida: impl FnMut(&[u8])) -> Result<ResumenTornoCam, ErrorGenerar> {
    let ficha = |t: u32| biblioteca.buscar(t).ok_or(ErrorGenerar::Parametro("una herramienta del trabajo de torno no está en la biblioteca"));
    let cil = ficha(p.cilindrar)?;
    let c = corte_de(cil, p.despeje)?;
    let cuchilla = match (p.tronzar, p.cuchilla) {
        (false, _) => None,
        (true, Some(t)) => Some((ficha(t)?, corte_de(ficha(t)?, p.despeje)?)),
        (true, None) => return Err(ErrorGenerar::Parametro("para tronzar hace falta una cuchilla (tipo cuchilla) en la biblioteca")),
    };
    let mut res = ResumenTornoCam::default();
    let mut w = escritor(salida, decimales);
    encabezado(&mut w, p.origen);
    // El comentario con el número y el nombre de la herramienta.
    let con_nombre = |w: &mut crate::generador::Escritor<_>, f: &Ficha| {
        let (mut num, mut linea) = ([0u8; 12], [0u8; 64]);
        let k = codigo_g::trayectoria::escribir_entero(f.numero_t, &mut num);
        let mut n = 0;
        for parte in [&b"T"[..], &num[..k], b" ", f.herramienta.nombre.como_str().as_bytes()] {
            let m = parte.len().min(linea.len() - n);
            linea[n..n + m].copy_from_slice(&parte[..m]);
            n += m;
        }
        w.comentario(core::str::from_utf8(&linea[..n]).unwrap_or(""));
    };
    if p.refrentar || p.desbastar || p.acabar {
        con_nombre(&mut w, cil);
        herramienta(&mut w, &c);
        res.cambios_herramienta += 1;
    }
    if p.refrentar {
        res.pasadas += refrentar(&p.bruto, &c, &mut w)?;
        res.operaciones += 1;
    }
    if p.desbastar {
        res.pasadas += desbastar(&p.bruto, perfil, p.sobre_x, p.sobre_z, &c, &mut w)?;
        res.operaciones += 1;
    }
    if p.acabar {
        acabar(&p.bruto, perfil, &c, &mut w)?;
        res.pasadas += 1;
        res.operaciones += 1;
    }
    if let Some((f, ct)) = cuchilla {
        con_nombre(&mut w, f);
        herramienta(&mut w, &ct);
        res.cambios_herramienta += 1;
        tronzar(perfil.fin().x, &p.bruto, p.picoteo, &ct, &mut w)?;
        res.pasadas += 1;
        res.operaciones += 1;
    }
    let lejos = p.bruto.radio() + Q64::de_entero(25);
    pie(&mut w, Punto2::new(p.bruto.sobre_frente + Q64::de_entero(25), lejos));
    res.lineas = w.lineas();
    Ok(res)
}

/// Lo que dijo la verificación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificacionTorno {
    /// Rápidos que tocaron material, y la línea del primero.
    pub choques: u32,
    pub primer_choque: Option<u32>,
    /// Lo más lejos que quedó la pieza del perfil, y dónde (z).
    pub desvio: Q64,
    pub donde: Q64,
    /// ¿Se tronzó (la pieza se separó de la barra)?
    pub tronzada: bool,
}

impl VerificacionTorno {
    pub fn bien(&self) -> bool {
        self.choques == 0 && self.desvio <= DESVIO_ADMITIDO
    }
}

/// Las muestras que pide [`verificar`].
pub fn muestras(p: &ProcesoTorno, perfil: &PerfilPieza) -> usize {
    PiezaTorno::muestras(p.bruto.sobre_frente, perfil.fin().x - Q64::de_entero(10), PASO_VERIFICACION)
}

/// Simula el programa `texto` sobre la barra de `p` (en `buf`, de [`muestras`] radios): la
/// pieza antes de tronzar contra el perfil, y los rápidos de todo el programa.
pub fn verificar(texto: &[u8], p: &ProcesoTorno, perfil: &PerfilPieza, biblioteca: &Biblioteca, buf: &mut [Q64]) -> Result<VerificacionTorno, codigo_g::torno::ErrorTorno> {
    let mut anchos = [(0u32, Q64::CERO); 8];
    let mut na = 0;
    for f in biblioteca.iter().filter(|f| f.herramienta.tipo == TipoHerramienta::Cuchilla) {
        if na < anchos.len() {
            anchos[na] = (f.numero_t, f.herramienta.diametro);
            na += 1;
        }
    }
    let anchos = &anchos[..na];
    let mut pieza = PiezaTorno::nueva(buf, p.bruto.radio(), p.bruto.sobre_frente, PASO_VERIFICACION);
    // Hasta el tronzado, la pieza; después, el tronzado.
    let corte = texto.windows(10).position(|w| w == b"(TRONZADO)").unwrap_or(texto.len());
    let antes = pieza.simular(&texto[..corte], anchos)?;
    let z_fin = perfil.fin().x;
    let casi = Q64::de_fraccion(1, 1000);
    let (mut desvio, mut donde) = (Q64::CERO, Q64::CERO);
    for (z, r) in pieza.radios() {
        if z > Q64::CERO || z < z_fin - casi {
            continue;
        }
        // En una cara vertical el perfil tiene dos radios: vale el de cualquier lado.
        let d = [z + casi, z.max(z_fin), z - casi].iter().map(|zz| (r - perfil.radio_en(*zz).unwrap_or(Q64::CERO)).abs()).min().unwrap_or(Q64::CERO);
        if d > desvio {
            (desvio, donde) = (d, z);
        }
    }
    let despues = pieza.simular(&texto[corte..], anchos)?;
    let tronzada = corte < texto.len() && pieza.radio_en(z_fin + Q64::MEDIO) == Some(Q64::CERO);
    Ok(VerificacionTorno { choques: antes.choques + despues.choques, primer_choque: antes.primer_choque.or(despues.primer_choque.map(|l| l + linea_de(texto, corte))), desvio, donde, tronzada })
}

/// Las líneas antes de la posición `pos` del texto.
fn linea_de(texto: &[u8], pos: usize) -> u32 {
    texto[..pos].iter().filter(|b| **b == b'\n').count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::string::String;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn p(x: i64, y: i64) -> Punto2 {
        Punto2::de_enteros(x, y)
    }

    /// El medio perfil como se dibuja: el eje, el frente a la derecha (x = 60), un canto
    /// redondeado, un escalón y la cara del fondo que baja al eje (en x = 10).
    fn croquis() -> std::vec::Vec<Figura> {
        let canto = Figura::Arco { c: p(58, 8), r: q(2), ang: Q64::CERO, barrido: Q64::PI_2 };
        std::vec![
            Figura::Linea { a: p(10, 0), b: p(60, 0) },
            Figura::Linea { a: p(60, 0), b: p(60, 8) },
            canto,
            Figura::Linea { a: p(58, 10), b: p(40, 10) },
            Figura::Linea { a: p(40, 15), b: p(40, 10) },
            Figura::Linea { a: p(40, 15), b: p(10, 15) },
            Figura::Linea { a: p(10, 15), b: p(10, 0) },
        ]
    }

    #[test]
    fn el_perfil_desde_el_croquis() {
        let perfil = perfil_de_figuras(croquis().into_iter()).unwrap();
        assert_eq!(perfil.inicio(), Punto2::new(Q64::CERO, Q64::CERO));
        assert_eq!(perfil.fin(), Punto2::new(q(-50), q(15)));
        assert_eq!(perfil.tramos().len(), 5, "la cara, el canto, el Ø20, el escalón y el Ø30");
        assert!((perfil.radio_en(q(-1)).unwrap() - (q(8) + Q64::de_entero(3).raiz())).abs() < Q64::de_fraccion(1, 10_000), "el canto es convexo");
        // Lo que no es un perfil de torno.
        let mut abajo = croquis();
        abajo.push(Figura::Linea { a: p(20, 0), b: p(20, -5) });
        assert!(perfil_de_figuras(abajo.into_iter()).unwrap_err().contains("figuras debajo"));
        let mut suelta = croquis();
        suelta.push(Figura::Linea { a: p(20, 30), b: p(25, 30) });
        assert!(perfil_de_figuras(suelta.into_iter()).unwrap_err().contains("no siguen el perfil"));
        assert!(perfil_de_figuras(core::iter::empty()).unwrap_err().contains("no hay perfil"));
        assert!(perfil_de_figuras(croquis().into_iter().skip(1)).unwrap_err().contains("falta el eje"), "sin la recta del eje");
        // Corrido a cualquier lugar (como queda un DXF importado), el mismo perfil.
        let d = p(100, 10);
        let corrido = perfil_de_figuras(croquis().into_iter().map(|f| corrida(f, d))).unwrap();
        assert_eq!(corrido.fin(), perfil.fin());
        assert_eq!(corrido.tramos().len(), 5);
    }

    #[test]
    fn el_trabajo_de_torno_de_punta_a_punta() {
        let perfil = perfil_de_figuras(croquis().into_iter()).unwrap();
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        assert_eq!(proceso.bruto.diametro, q(32));
        assert_eq!((proceso.cilindrar, proceso.cuchilla), (31, Some(32)));
        let mut g = std::vec::Vec::new();
        let res = generar(&proceso, &perfil, &b, 3, |l| g.extend_from_slice(l)).unwrap();
        let texto = String::from_utf8(g).unwrap();
        assert_eq!((res.operaciones, res.cambios_herramienta), (4, 2), "{texto}");
        assert!(texto.contains("(T31 Torno cilindrar R0,4)\nT3131\nG50 S3000\nG96 S180 M3\n"), "{texto}");
        assert!(texto.contains("(T32 Cuchilla tronzar 3)\nT3232\nG50 S1500\nG96 S90 M3\n"), "{texto}");
        assert!(texto.contains("G1 X0 Z-50 F0.05") || texto.contains("G1 X0 Z-50\n"), "{texto}");
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
        // Un rápido metido en la barra: lo encuentra con su línea.
        let malo = texto.replacen("(TRONZADO)", "G0 X10 Z-20\n(TRONZADO)", 1);
        let v = verificar(malo.as_bytes(), &proceso, &perfil, &b, &mut buf).unwrap();
        assert!(v.choques > 0 && !v.bien(), "{v:?}");
        // Sin cuchilla en la biblioteca, no tronza.
        let mut sin = b.clone();
        let _ = sin.quitar(32);
        let mut proceso2 = ProcesoTorno::para(&perfil, &sin).unwrap();
        assert!(generar(&proceso2, &perfil, &sin, 3, |_| {}).is_err());
        proceso2.tronzar = false;
        assert!(generar(&proceso2, &perfil, &sin, 3, |_| {}).is_ok());
    }

    /// Chaflán, escalón, garganta de media vuelta y otro escalón. Con el sobremetal de Z corrido
    /// hacia un solo lado, la pared de la garganta que mira al plato se metía 0,6 mm en la pieza
    /// (lo encontró la verificación).
    #[test]
    fn una_garganta_de_media_vuelta() {
        let mut figs = std::vec::Vec::new();
        for (a, b) in [((0, 0), (120, 0)), ((120, 0), (120, 10)), ((120, 10), (118, 12)), ((118, 12), (90, 12)), ((90, 12), (90, 20)), ((90, 20), (70, 20)), ((60, 20), (30, 20)), ((30, 20), (30, 25)), ((30, 25), (10, 25)), ((10, 25), (10, 0))] {
            figs.push(Figura::Linea { a: p(a.0, a.1), b: p(b.0, b.1) });
        }
        figs.push(Figura::Arco { c: p(65, 20), r: q(5), ang: Q64::PI, barrido: Q64::PI });
        let perfil = perfil_de_figuras(figs.into_iter()).unwrap();
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        let mut g = std::vec::Vec::new();
        generar(&proceso, &perfil, &b, 3, |l| g.extend_from_slice(l)).unwrap();
        let texto = String::from_utf8(g).unwrap();
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf).unwrap();
        assert!(v.bien(), "{v:?}");
    }
}
