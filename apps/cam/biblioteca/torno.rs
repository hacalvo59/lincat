//! El trabajo de torno en el CAM. La pieza se dibuja como en el plano: **el medio perfil arriba
//! del eje**, con el frente a la derecha (la x más grande) y el plato a la izquierda. El eje es
//! una recta horizontal que va debajo de todo (la más baja del croquis): el perfil se mide
//! desde ella, esté donde esté el dibujo. Lo que va sobre el eje no cuenta, y la cara del fondo
//! que baja al eje tampoco (ahí se tronza).
//!
//! Con agujero, el frente no baja al eje: arranca en la boca del agujero. Desde ahí sube la cara
//! del frente (el perfil de afuera) y entra el agujero; la cara del fondo baja hasta el agujero
//! (pasante) o el agujero llega al eje (ciego, con la punta de la mecha).
//!
//! Con el perfil, el CAM arma el trabajo: el bruto (una barra un poco más grande que la pieza),
//! las herramientas de la biblioteca y las operaciones: refrentar, desbastar y acabar afuera
//! (hasta donde llega la plaquita), la cuchilla en lo que la plaquita no alcanza, la mecha y la
//! barra de interiores en el agujero, la rosca que se pida y tronzar. El programa se verifica
//! con la simulación del torno, con la forma de cada herramienta: que la pieza que queda sea el
//! perfil, afuera y adentro, y que ningún rápido toque material.

use crate::biblioteca::{Biblioteca, Ficha};
use crate::contorno::Figura;
use crate::generador::{escritor, ErrorGenerar, Escritor};
use crate::herramienta::{PlaquitaTorno, TipoHerramienta, TipoPunta};
use codigo_g::torno::{Forma, PiezaTorno, Puesto};
pub use codigo_g::torno::Anillo;
use motor::q64::{Punto2, Q64};
use trayectorias::torno::alcance::{alcance, HOLGURA};
use trayectorias::torno::escritura::{encabezado, herramienta, pie, rapido_x, rapido_z, CorteTorno, HerramientaTorno, Marco, Velocidad};
use trayectorias::torno::operaciones::{acabar, cuchilla_en_zonas, desbastar, refrentar, roscar, taladrar, tronzar, Bruto};
pub use trayectorias::torno::perfil::PerfilPieza;

/// Figuras del croquis que se miran, como mucho.
pub const MAX_FIGURAS: usize = 64;
/// Lo que se toma por el mismo punto al encadenar (mm).
const JUNTO: Q64 = Q64::de_fraccion(1, 1000);
/// La distancia entre muestras de la verificación (mm).
pub const PASO_VERIFICACION: Q64 = Q64::de_fraccion(1, 20);
/// Lo más que la pieza simulada puede apartarse del perfil (mm).
pub const DESVIO_ADMITIDO: Q64 = Q64::de_fraccion(1, 100);
/// Lo que se trabaja más allá de donde se tronza (mm, y no más que media cuchilla): el
/// redondeo de la punta queda en lo que se lleva la cuchilla, no en el borde de la pieza.
const PROLONGAR: Q64 = Q64::UNO;
/// Lo que la mecha deja, como poco, para la barra de interiores (en el radio, mm).
const PARA_LA_BARRA: Q64 = Q64::MEDIO;
/// La profundidad del filete de la rosca métrica de afuera, por paso.
const FILETE: Q64 = Q64::de_fraccion(6134, 10_000);
/// Herramientas que se simulan, como mucho.
const MAX_PUESTOS: usize = 16;
/// Esquinas de adentro que se miran al verificar, como mucho.
const MAX_ESQUINAS: usize = 64;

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

/// El agujero de la pieza.
#[derive(Debug, Clone, Copy)]
pub struct Agujero {
    /// Del frente (la boca) hacia el plato, en radios.
    pub perfil: PerfilPieza,
    /// Ciego: la z donde el dibujo llega al eje (la punta de la mecha, o el fondo plano).
    pub ciego: Option<Q64>,
}

/// La pieza de torno: el perfil de afuera y el agujero, si hay.
#[derive(Debug, Clone, Copy)]
pub struct PerfilTorno {
    pub afuera: PerfilPieza,
    pub agujero: Option<Agujero>,
}

/// Agrega a `perfil` la figura `f` (ya recorrida desde el punto `p`), medida desde el frente
/// `x0`.
fn poner(perfil: &mut PerfilPieza, f: Figura, p: Punto2, x0: Q64) -> Result<(), &'static str> {
    let b = f.fin();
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
    .map_err(|e| e.mensaje())
}

/// El medio perfil de la pieza (y su agujero) desde las figuras del croquis.
pub fn perfil_de_figuras(figuras: impl Iterator<Item = Figura>) -> Result<PerfilTorno, &'static str> {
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
    // El frente: la x más grande; arranca en su punto más bajo (el eje, o la boca del agujero).
    let mut frente = figs[0].inicio();
    let mut x_fondo = frente.x;
    for f in &figs[..n] {
        for p in [f.inicio(), f.fin()] {
            if p.x > frente.x + JUNTO || ((p.x - frente.x).abs() <= JUNTO && p.y < frente.y) {
                frente = p;
            }
            x_fondo = x_fondo.min(p.x);
        }
    }
    let x0 = frente.x;
    let mut usada = [false; MAX_FIGURAS];
    let toca = |i: usize, p: Punto2| junto(figs[i].inicio(), p) || junto(figs[i].fin(), p);
    let desde = |i: usize, p: Punto2| if junto(figs[i].inicio(), p) { figs[i] } else { al_reves(figs[i]) };
    // Afuera: en el frente, la figura que más sube (con agujero, la cara del frente; la otra
    // entra en el agujero).
    let mut afuera = PerfilPieza::nuevo(frente.y);
    let mut p = frente;
    let mut fondo_del_agujero = None;
    let mut primera = true;
    loop {
        let mut elegida: Option<usize> = None;
        for i in (0..n).filter(|&i| !usada[i] && toca(i, p)) {
            if !primera {
                elegida = Some(i);
                break;
            }
            if elegida.is_none_or(|e| desde(i, p).fin().y > desde(e, p).fin().y) {
                elegida = Some(i);
            }
        }
        let Some(i) = elegida else { break };
        primera = false;
        usada[i] = true;
        let f = desde(i, p);
        let b = f.fin();
        // La cara del fondo, que baja al eje o, en la x del fondo, al agujero: ahí se tronza
        // (no es del perfil).
        if matches!(f, Figura::Linea { .. }) && (b.x - p.x).abs() <= JUNTO && b.y < p.y && (b.y <= JUNTO || (p.x - x_fondo).abs() <= JUNTO) {
            if b.y > JUNTO {
                fondo_del_agujero = Some(b);
            }
            break;
        }
        poner(&mut afuera, f, p, x0)?;
        p = b;
    }
    // El agujero: del frente hacia el plato, con lo que quedó.
    let mut agujero = None;
    if frente.y > JUNTO {
        let mut perfil = PerfilPieza::nuevo(frente.y);
        let mut p = frente;
        let mut ciego = None;
        while let Some(i) = (0..n).find(|&i| !usada[i] && toca(i, p)) {
            usada[i] = true;
            let f = desde(i, p);
            let b = f.fin();
            if b.y <= JUNTO {
                // Llega al eje: el fondo de un agujero ciego.
                ciego = Some(b.x - x0);
                break;
            }
            poner(&mut perfil, f, p, x0)?;
            p = b;
        }
        if perfil.tramos().is_empty() {
            return Err("el frente no llega al eje y no hay agujero: el perfil de torno arranca en el eje (o en la boca del agujero)");
        }
        match (ciego, fondo_del_agujero) {
            (None, Some(b)) if junto(p, b) => {}
            (None, _) => return Err("el agujero no llega ni al fondo de la pieza ni al eje: dibujalo entero, de la boca al fondo"),
            (Some(_), Some(_)) => return Err("el agujero llega al eje pero la cara del fondo no: un agujero es pasante o ciego"),
            (Some(_), None) => {}
        }
        perfil.validar().map_err(|e| e.mensaje())?;
        agujero = Some(Agujero { perfil, ciego });
    } else if fondo_del_agujero.is_some() {
        return Err("la cara del fondo no llega al eje: sin agujero, la pieza es maciza");
    }
    if (0..n).any(|i| !usada[i]) {
        return Err("hay figuras del croquis que no siguen el perfil desde el frente: el perfil de torno es una sola línea del frente al plato (y el agujero, otra)");
    }
    afuera.validar().map_err(|e| e.mensaje())?;
    Ok(PerfilTorno { afuera, agujero })
}

/// Una rosca métrica de afuera sobre un cilindro del perfil: de `z_frente` a `z_fondo`, de
/// `paso` mm por vuelta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoscaPedida {
    pub z_frente: Q64,
    pub z_fondo: Q64,
    pub paso: Q64,
}

impl RoscaPedida {
    /// La profundidad del filete.
    pub fn profundidad(&self) -> Q64 {
        self.paso.mul(FILETE)
    }
}

/// El trabajo de torno: el bruto, las herramientas y qué operaciones van.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcesoTorno {
    pub bruto: Bruto,
    /// El sobremetal que deja el desbaste para el acabado: en el radio y por el eje.
    pub sobre_x: Q64,
    pub sobre_z: Q64,
    /// Las herramientas (números T): la plaquita de cilindrar, la cuchilla (para lo que la
    /// plaquita no alcanza y para tronzar), la mecha, la barra de interiores y la de roscar.
    pub cilindrar: u32,
    pub cuchilla: Option<u32>,
    pub mecha: Option<u32>,
    pub interior: Option<u32>,
    pub roscar: Option<u32>,
    pub refrentar: bool,
    pub desbastar: bool,
    pub acabar: bool,
    /// El agujero (si la pieza tiene): la mecha y la barra de interiores.
    pub agujero: bool,
    pub tronzar: bool,
    /// La rosca que se pide (no sale del dibujo).
    pub rosca: Option<RoscaPedida>,
    /// Cuánto se aparta la punta para moverse en rápido.
    pub despeje: Q64,
    /// El picoteo de la cuchilla (sin él, entra de una).
    pub picoteo: Option<Q64>,
    /// El origen de trabajo: 1 = G54 … 6 = G59.
    pub origen: u8,
}

/// La mecha de torno (una broca con su avance por vuelta) de la biblioteca para un agujero
/// de radio mínimo `r_min`: la del mismo radio si hay (no hace falta la barra donde el agujero
/// es de la mecha); si no, la más grande que deja lugar para la barra. Con `exacta`, solo la del
/// mismo radio.
fn mecha_para(biblioteca: &Biblioteca, r_min: Q64, exacta: bool) -> Option<u32> {
    let mechas = || biblioteca.iter().filter(|f| f.herramienta.tipo == TipoHerramienta::Broca && f.corte.fz.is_some());
    let radio = |f: &Ficha| f.herramienta.diametro.mul(Q64::MEDIO);
    if let Some(f) = mechas().find(|f| (radio(f) - r_min).abs() <= JUNTO) {
        return Some(f.numero_t);
    }
    if exacta {
        return None;
    }
    mechas().filter(|f| radio(f) + PARA_LA_BARRA <= r_min).max_by_key(|f| f.herramienta.diametro).map(|f| f.numero_t)
}

impl ProcesoTorno {
    /// El trabajo de siempre para `perfil`: una barra de 2 mm más de diámetro que la pieza
    /// (al mm entero) con 1 mm para refrentar, las primeras herramientas de cada tipo de la
    /// biblioteca, y todas las operaciones (sin rosca: esa se pide).
    pub fn para(perfil: &PerfilTorno, biblioteca: &Biblioteca) -> Result<ProcesoTorno, &'static str> {
        let de_tipo = |t: TipoHerramienta| biblioteca.iter().find(|f| f.herramienta.tipo == t).map(|f| f.numero_t);
        let cilindrar = de_tipo(TipoHerramienta::Torno).ok_or("la biblioteca no tiene una herramienta de torno para cilindrar (tipo torno)")?;
        let diametro = perfil.afuera.radios().1.mul(Q64::de_entero(2));
        let entero = -(-diametro).piso();
        let mecha = perfil.agujero.and_then(|a| {
            let (r_min, _) = a.perfil.radios();
            // Ciego, el fondo es de la mecha: la del radio del final del agujero.
            match a.ciego {
                Some(_) => mecha_para(biblioteca, a.perfil.fin().y, true),
                None => mecha_para(biblioteca, r_min, false),
            }
        });
        Ok(ProcesoTorno {
            bruto: Bruto { diametro: Q64::de_entero(entero + 2), sobre_frente: Q64::UNO },
            sobre_x: Q64::de_fraccion(3, 10),
            sobre_z: Q64::de_fraccion(1, 10),
            cilindrar,
            cuchilla: de_tipo(TipoHerramienta::Cuchilla),
            mecha,
            interior: de_tipo(TipoHerramienta::Interior),
            roscar: de_tipo(TipoHerramienta::Roscar),
            refrentar: true,
            desbastar: true,
            acabar: true,
            agujero: perfil.agujero.is_some(),
            tronzar: true,
            rosca: None,
            despeje: Q64::UNO,
            picoteo: Some(Q64::de_entero(2)),
            origen: 1,
        })
    }
}

/// El radio de la punta de una ficha (cero si no es redonda).
fn radio_punta(f: &Ficha) -> Q64 {
    match f.herramienta.tipo_punta {
        TipoPunta::Esferica { radio } => radio,
        _ => Q64::CERO,
    }
}

/// Cómo corta la ficha `f` en el torno.
fn corte_de(f: &Ficha, despeje: Q64) -> Result<CorteTorno, ErrorGenerar> {
    let h = &f.herramienta;
    let mecha = h.tipo == TipoHerramienta::Broca;
    if !h.tipo.es_de_torno() && !mecha {
        return Err(ErrorGenerar::Parametro("la herramienta elegida no es de torno"));
    }
    let avance = f.corte.fz.ok_or(ErrorGenerar::Parametro("la herramienta de torno necesita su avance por vuelta (fz)"))?;
    Ok(CorteTorno {
        herramienta: HerramientaTorno {
            numero: f.numero_t,
            corrector: f.corrector_h,
            radio_punta: if mecha { Q64::CERO } else { radio_punta(f) },
            ancho: if h.tipo == TipoHerramienta::Cuchilla { h.diametro } else { Q64::CERO },
        },
        velocidad: match f.corte.vc {
            Some(vc) if !mecha => Velocidad::Constante { vc, maxima: f.corte.rpm },
            _ => Velocidad::Fija(f.corte.rpm),
        },
        avance,
        paso: f.corte.paso_z,
        despeje,
    })
}

/// La forma de la ficha `f` para la simulación (`None` si no es de torno).
fn forma_de(f: &Ficha) -> Option<Forma> {
    let h = &f.herramienta;
    let plaquita = f.plaquita_torno.unwrap_or(PlaquitaTorno::DE_FABRICA);
    let angulo_punta = match h.tipo_punta {
        TipoPunta::Pasante { angulo, .. } => angulo,
        _ => Q64::de_entero(118),
    };
    Some(match h.tipo {
        TipoHerramienta::Torno => Forma::Plaquita { radio: radio_punta(f), angulo: plaquita.angulo, posicion: plaquita.posicion, largo: h.longitud_corte },
        TipoHerramienta::Interior => Forma::Interior { radio: radio_punta(f), angulo: plaquita.angulo, posicion: plaquita.posicion, barra: h.diametro, largo: h.longitud_corte },
        TipoHerramienta::Cuchilla => Forma::Cuchilla { ancho: h.diametro, radio: Q64::CERO, largo: h.longitud_corte, atras: false },
        TipoHerramienta::Roscar => Forma::Roscar { angulo: angulo_punta, largo: h.longitud_corte },
        TipoHerramienta::Broca if f.corte.fz.is_some() => Forma::Mecha { diametro: h.diametro, angulo: angulo_punta, largo: h.longitud_corte },
        _ => return None,
    })
}

/// El largo de la punta cónica de una mecha.
fn cono(f: &Ficha) -> Q64 {
    match f.herramienta.tipo_punta {
        TipoPunta::Pasante { longitud, .. } => longitud,
        _ => Q64::CERO,
    }
}

/// Lo que la de roscar arranca antes del comienzo de la rosca (el plato y el carro se
/// sincronizan): dos pasos, o el despeje.
fn entrada_rosca(rp: &RoscaPedida, despeje: Q64) -> Q64 {
    despeje.max(rp.paso + rp.paso)
}

/// El radio de la cresta de la rosca `rp` sobre `afuera`: el del cilindro donde va (mirado un
/// poco adentro de sus puntas: en una cara el perfil tiene dos radios). `None` si no es un
/// cilindro, o si delante no hay lugar para la entrada (nada más alto que la cresta).
fn cresta(afuera: &PerfilPieza, rp: &RoscaPedida, despeje: Q64) -> Option<Q64> {
    if rp.z_frente > Q64::CERO || rp.z_fondo < afuera.fin().x || rp.z_frente <= rp.z_fondo {
        return None;
    }
    let adentro = Q64::de_fraccion(1, 100);
    let r = afuera.radio_en(rp.z_frente - adentro)?;
    let iguales = [rp.z_fondo + adentro, (rp.z_frente + rp.z_fondo).mul(Q64::MEDIO)].iter().all(|z| afuera.radio_en(*z).is_some_and(|x| (x - r).abs() <= JUNTO));
    // Y nada más alto en el medio ni delante, donde entra.
    let delante = (rp.z_frente + entrada_rosca(rp, despeje)).min(Q64::CERO);
    (iguales && afuera.maximo(delante, rp.z_fondo + adentro).is_some_and(|m| m <= r + JUNTO)).then_some(r)
}

/// Lo que se generó.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResumenTornoCam {
    pub operaciones: u32,
    pub pasadas: u32,
    pub cambios_herramienta: u32,
    pub lineas: u32,
}

/// El perfil del agujero que trabaja la barra: hasta donde el agujero es más grande que la
/// mecha de radio `r_mecha` (lo que sigue, del radio de la mecha, lo hizo ella).
fn para_la_barra(agujero: &PerfilPieza, r_mecha: Q64) -> Result<Option<PerfilPieza>, ErrorGenerar> {
    let mas_grande = |r: Q64| r > r_mecha + JUNTO;
    // El último tramo que termina o arranca más grande que la mecha.
    let mut ultimo = None;
    for (k, (a, b, _)) in agujero.con_puntas().enumerate() {
        if mas_grande(a.y) || mas_grande(b.y) {
            ultimo = Some(k);
        }
    }
    let Some(ultimo) = ultimo else { return Ok(None) };
    let mut p = PerfilPieza::desde(agujero.inicio());
    for (k, (_, b, f)) in agujero.con_puntas().enumerate() {
        if k > ultimo {
            // Lo que sigue tiene que ser de la mecha.
            if (b.y - r_mecha).abs() > JUNTO {
                return Err(ErrorGenerar::Parametro("el agujero tiene partes más chicas que la mecha"));
            }
            continue;
        }
        p.seguir(f, b).map_err(|_| ErrorGenerar::Parametro("el perfil del agujero no se puede seguir"))?;
    }
    Ok(Some(p))
}

/// Escribe el programa de torno de `p` para `perfil`.
pub fn generar(p: &ProcesoTorno, perfil: &PerfilTorno, biblioteca: &Biblioteca, decimales: u32, salida: impl FnMut(&[u8])) -> Result<ResumenTornoCam, ErrorGenerar> {
    let ficha = |t: u32| biblioteca.buscar(t).ok_or(ErrorGenerar::Parametro("una herramienta del trabajo de torno no está en la biblioteca"));
    let cil = ficha(p.cilindrar)?;
    let c = corte_de(cil, p.despeje)?;
    let cuchilla = match p.cuchilla {
        Some(t) => Some((ficha(t)?, corte_de(ficha(t)?, p.despeje)?)),
        None => None,
    };
    if p.tronzar && cuchilla.is_none() {
        return Err(ErrorGenerar::Parametro("para tronzar hace falta un buril de tronzar (tipo cuchilla) en la biblioteca"));
    }
    let afuera_pieza = &perfil.afuera;
    let z_fin = afuera_pieza.fin().x;
    // Más allá de donde se tronza, si se tronza.
    let prolongar = match cuchilla {
        Some((_, ct)) if p.tronzar => PROLONGAR.min(ct.herramienta.ancho.mul(Q64::MEDIO)),
        _ => Q64::CERO,
    };
    let error_alcance = |_| ErrorGenerar::Parametro("los ángulos de la plaquita no dejan tornear (el ángulo y la posición suman 180 o más)");
    let error_perfil = |_| ErrorGenerar::Parametro("el perfil de la pieza no se puede seguir");
    let plaquita = cil.plaquita_torno.unwrap_or(PlaquitaTorno::DE_FABRICA);
    let trabajo = afuera_pieza.prolongado(prolongar).map_err(error_perfil)?;
    let alc = alcance(&trabajo, plaquita.bajada() - HOLGURA, plaquita.posicion - HOLGURA).map_err(error_alcance)?;
    if !alc.zonas().is_empty() && cuchilla.is_none() && (p.desbastar || p.acabar) {
        return Err(ErrorGenerar::Parametro("el buril de cilindrar no alcanza todo el perfil y no hay un buril de tronzar (tipo cuchilla) para lo que queda"));
    }
    // El agujero: la mecha y, donde es más grande que ella, la barra.
    let mut del_agujero = None;
    if let (true, Some(a)) = (p.agujero, perfil.agujero) {
        let t = p.mecha.ok_or(ErrorGenerar::Parametro(if a.ciego.is_some() {
            "el agujero ciego se hace con la mecha: hace falta una mecha de torno (broca con fz) del diámetro del fondo"
        } else {
            "para el agujero hace falta una mecha de torno (una broca con su avance por vuelta, fz) más chica que el agujero"
        }))?;
        let fm = ficha(t)?;
        let r_mecha = fm.herramienta.diametro.mul(Q64::MEDIO);
        let cm = corte_de(fm, p.despeje)?;
        // La punta: pasante, que el diámetro entero pase el fin de la pieza; ciego, que llegue
        // al fondo del dibujo con el diámetro entero (o a la punta dibujada).
        let z_ultimo = a.perfil.fin().x;
        let punta = match a.ciego {
            None => z_fin - prolongar.max(Q64::UNO) - cono(fm),
            Some(z) => z.min(z_ultimo - cono(fm)),
        };
        if Q64::CERO - punta > fm.herramienta.longitud_corte {
            return Err(ErrorGenerar::Parametro("el agujero es más hondo que lo que corta la mecha"));
        }
        if a.ciego.is_some() && (a.perfil.fin().y - r_mecha).abs() > JUNTO {
            return Err(ErrorGenerar::Parametro("el fondo de un agujero ciego tiene que ser del diámetro de la mecha"));
        }
        let barra = match para_la_barra(&a.perfil, r_mecha)? {
            None => None,
            Some(bp) => {
                let t = p.interior.ok_or(ErrorGenerar::Parametro("el agujero es más grande que la mecha: hace falta un buril interior (tipo interior)"))?;
                let fi = ficha(t)?;
                let ci = corte_de(fi, p.despeje)?;
                // La barra, con la plaquita que sobresale un octavo, tiene que entrar en lo que
                // dejó la mecha con su despeje.
                let ocupa = fi.herramienta.diametro + fi.herramienta.diametro.mul(Q64::de_fraccion(1, 8));
                if ocupa + p.despeje >= r_mecha + r_mecha {
                    return Err(ErrorGenerar::Parametro("el buril interior no entra en el agujero de la mecha"));
                }
                if Q64::CERO - bp.fin().x > fi.herramienta.longitud_corte {
                    return Err(ErrorGenerar::Parametro("el agujero es más hondo que lo que entra el buril interior"));
                }
                let techo = p.bruto.radio();
                let hasta_el_fin = a.ciego.is_none() && (bp.fin().x - z_fin).abs() <= JUNTO;
                let bp = if hasta_el_fin { bp.prolongado(prolongar).map_err(error_perfil)? } else { bp };
                let virtual_ = bp.dado_vuelta(techo).map_err(error_perfil)?;
                let pi = fi.plaquita_torno.unwrap_or(PlaquitaTorno::DE_FABRICA);
                let ai = alcance(&virtual_, pi.bajada() - HOLGURA, pi.posicion - HOLGURA).map_err(error_alcance)?;
                if !ai.zonas().is_empty() {
                    return Err(ErrorGenerar::Parametro("adentro hay partes que el buril interior no alcanza (las gargantas de adentro todavía no)"));
                }
                Some((fi, ci, ai.perfil, techo, techo - r_mecha))
            }
        };
        del_agujero = Some((fm, cm, punta, barra));
    }
    // La rosca: de afuera, sobre un cilindro del perfil.
    let mut de_la_rosca = None;
    if let Some(rp) = p.rosca {
        let t = p.roscar.ok_or(ErrorGenerar::Parametro("para la rosca hace falta un buril de roscar (tipo roscar)"))?;
        let fr = ficha(t)?;
        let mut cr = corte_de(fr, p.despeje).or_else(|_| {
            // La de roscar no necesita avance: el avance es el paso de la rosca.
            let mut f = *fr;
            f.corte.fz = Some(rp.paso);
            corte_de(&f, p.despeje)
        })?;
        cr.velocidad = Velocidad::Fija(fr.corte.rpm);
        let r_cresta = cresta(afuera_pieza, &rp, p.despeje).ok_or(ErrorGenerar::Parametro("la rosca va sobre un cilindro del perfil de afuera, del frente hacia el plato, sin nada más alto delante (por donde entra la herramienta)"))?;
        de_la_rosca = Some((fr, cr, rp, r_cresta));
    }
    let mut res = ResumenTornoCam::default();
    let mut w = escritor(salida, decimales);
    encabezado(&mut w, p.origen);
    // Donde se cambia de herramienta: lejos de la barra y adelante (la que llega puede ser
    // ancha, como la mecha, o larga, como la barra de interiores).
    let lejos = Punto2::new(p.bruto.sobre_frente + Q64::de_entero(25), p.bruto.radio() + Q64::de_entero(25));
    // El comentario con el número y el nombre de la herramienta, y la herramienta puesta (la
    // que estaba se va primero lejos: afuera por X, adelante por Z).
    let poner_herramienta = |w: &mut Escritor<_>, f: &Ficha, c: &CorteTorno, res: &mut ResumenTornoCam| {
        if res.cambios_herramienta > 0 {
            rapido_x(w, Marco::AFUERA, lejos.y);
            rapido_z(w, lejos.x);
        }
        let (mut num, mut linea) = ([0u8; 12], [0u8; 64]);
        let k = codigo_g::trayectoria::escribir_entero(f.numero_t, &mut num);
        let mut n = 0;
        for parte in [&b"T"[..], &num[..k], b" ", f.herramienta.nombre.como_str().as_bytes()] {
            let m = parte.len().min(linea.len() - n);
            linea[n..n + m].copy_from_slice(&parte[..m]);
            n += m;
        }
        w.comentario(core::str::from_utf8(&linea[..n]).unwrap_or(""));
        herramienta(w, c);
        res.cambios_herramienta += 1;
    };
    if p.refrentar || p.desbastar || p.acabar {
        poner_herramienta(&mut w, cil, &c, &mut res);
    }
    if p.refrentar {
        res.pasadas += refrentar(&p.bruto, &c, &mut w)?;
        res.operaciones += 1;
    }
    if p.desbastar {
        res.pasadas += desbastar(p.bruto.radio(), &alc.perfil, p.sobre_x, p.sobre_z, &c, Marco::AFUERA, &mut w)?;
        res.operaciones += 1;
    }
    if p.acabar {
        acabar(p.bruto.radio(), &alc.perfil, &c, Marco::AFUERA, &mut w)?;
        res.pasadas += 1;
        res.operaciones += 1;
    }
    if let (Some((f, ct)), false, true) = (cuchilla, alc.zonas().is_empty(), p.desbastar || p.acabar) {
        poner_herramienta(&mut w, f, &ct, &mut res);
        res.pasadas += cuchilla_en_zonas(&trabajo, &alc.perfil, alc.zonas(), c.herramienta.radio_punta, p.sobre_x, p.sobre_z, p.picoteo, &ct, &mut w)?;
        res.operaciones += 1;
    }
    let mut cuchilla_puesta = matches!((cuchilla, alc.zonas().is_empty(), p.desbastar || p.acabar), (Some(_), false, true));
    if let Some((fm, cm, punta, barra)) = del_agujero {
        poner_herramienta(&mut w, fm, &cm, &mut res);
        res.pasadas += taladrar(punta, Some(cm.paso), &cm, &mut w)?;
        res.operaciones += 1;
        if let Some((fi, ci, bp, techo, r_bruto)) = barra {
            let adentro = Marco::adentro(techo);
            poner_herramienta(&mut w, fi, &ci, &mut res);
            res.pasadas += desbastar(r_bruto, &bp, p.sobre_x, p.sobre_z, &ci, adentro, &mut w)?;
            acabar(r_bruto, &bp, &ci, adentro, &mut w)?;
            res.pasadas += 1;
            res.operaciones += 2;
        }
        cuchilla_puesta = false;
    }
    if let Some((fr, cr, rp, r_cresta)) = de_la_rosca {
        poner_herramienta(&mut w, fr, &cr, &mut res);
        res.pasadas += roscar(rp.z_frente, rp.z_fondo, r_cresta, rp.profundidad(), rp.paso, &cr, Marco::AFUERA, &mut w)?;
        res.operaciones += 1;
        cuchilla_puesta = false;
    }
    if let (true, Some((f, ct))) = (p.tronzar, cuchilla) {
        if !cuchilla_puesta {
            poner_herramienta(&mut w, f, &ct, &mut res);
        }
        tronzar(z_fin, &p.bruto, p.picoteo, &ct, &mut w)?;
        res.pasadas += 1;
        res.operaciones += 1;
    }
    pie(&mut w, lejos);
    res.lineas = w.lineas();
    Ok(res)
}

/// Lo que dijo la verificación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificacionTorno {
    /// Rápidos que tocaron material, y la línea del primero.
    pub choques: u32,
    pub primer_choque: Option<u32>,
    /// Lo más lejos que quedó la pieza del perfil (afuera o en el agujero), y dónde (z).
    pub desvio: Q64,
    pub donde: Q64,
    /// ¿El desvío es del agujero?
    pub en_el_agujero: bool,
    /// Lo que quedó en las esquinas de adentro (el redondeo de la punta, que no cuenta).
    pub en_esquinas: Q64,
    /// ¿Se tronzó (la pieza se separó de la barra)?
    pub tronzada: bool,
    /// Los anillos de la pieza (antes de tronzar) que se pusieron, para verla girada.
    pub anillos: usize,
}

impl VerificacionTorno {
    pub fn bien(&self) -> bool {
        self.choques == 0 && self.desvio <= DESVIO_ADMITIDO
    }
}

/// Las muestras que pide [`verificar`].
pub fn muestras(p: &ProcesoTorno, perfil: &PerfilTorno) -> usize {
    PiezaTorno::muestras(p.bruto.sobre_frente, perfil.afuera.fin().x - Q64::de_entero(10), PASO_VERIFICACION)
}

/// La dirección de una figura al final (`fin`) o al comienzo, de largo 1 (o casi, en un arco).
fn direccion(f: &Figura, fin: bool) -> Punto2 {
    match *f {
        Figura::Linea { a, b } => {
            let d = b - a;
            let l = d.longitud();
            if l > Q64::CERO {
                Punto2::new(d.x / l, d.y / l)
            } else {
                d
            }
        }
        Figura::Arco { ang, barrido, .. } => {
            let (s, c) = (if fin { ang + barrido } else { ang }).sin_cos();
            if barrido >= Q64::CERO {
                Punto2::new(-s, c)
            } else {
                Punto2::new(s, -c)
            }
        }
    }
}

/// Las z de las esquinas de adentro del perfil (donde la punta redonda no llega): `material`
/// es de qué lado está la pieza (+1 abajo, como afuera; −1 arriba, como en el agujero).
fn esquinas(p: &PerfilPieza, material: i64, z: &mut [Q64; MAX_ESQUINAS]) -> usize {
    let mut n = 0;
    let mut anterior: Option<Punto2> = None;
    for (a, _, f) in p.con_puntas() {
        let d = direccion(f, false);
        if let Some(t) = anterior {
            let cruz = t.cruz(&d);
            let casi = Q64::de_fraccion(1, 1000);
            if (material > 0 && cruz < -casi) || (material < 0 && cruz > casi) {
                if n < MAX_ESQUINAS {
                    z[n] = a.x;
                    n += 1;
                }
            }
        }
        anterior = Some(direccion(f, true));
    }
    n
}

/// Lo más que `radios` se aparta de `p` entre la cara y `z_fin`, con la resolución de la
/// simulación (vale cualquier radio del perfil a menos de una muestra: en una pared casi
/// vertical, un error chico en z es uno grande en el radio). Lo que cae a menos de `radio` de
/// una esquina de `cerca` va aparte (el redondeo de la punta). `rosca` es una zona (de z a z)
/// donde el radio puede bajar hasta el fondo del filete.
fn desvio(radios: impl Iterator<Item = (Q64, Q64)>, p: &PerfilPieza, z_fin: Q64, cerca: &[Q64], radio: Q64, rosca: Option<(Q64, Q64, Q64)>) -> (Q64, Q64, Q64) {
    let (casi, paso) = (Q64::de_fraccion(1, 1000), PASO_VERIFICACION);
    let (mut peor, mut donde, mut esquina) = (Q64::CERO, Q64::CERO, Q64::CERO);
    for (z, r) in radios {
        if z > Q64::CERO || z < z_fin - casi {
            continue;
        }
        let (mut lo, mut hi) = (Q64::MAX, Q64::MIN);
        for zz in [z + paso, z + casi, z, z - casi, z - paso] {
            if let Some(x) = p.radio_en(zz.min(Q64::CERO).max(z_fin)) {
                (lo, hi) = (lo.min(x), hi.max(x));
            }
        }
        if let Some((alto, bajo, r_min)) = rosca {
            if z <= alto + casi && z >= bajo - casi {
                lo = lo.min(r_min);
            }
        }
        let d = if r < lo { lo - r } else if r > hi { r - hi } else { Q64::CERO };
        if cerca.iter().any(|e| (z - *e).abs() <= radio + paso) {
            esquina = esquina.max(d);
        } else if d > peor {
            (peor, donde) = (d, z);
        }
    }
    (peor, donde, esquina)
}

/// Lo que se aparta un anillo de la pieza simulada al verla girada (mm).
const TOL_ANILLOS: Q64 = Q64::de_fraccion(1, 100);

/// Simula el programa `texto` sobre la barra de `p` (en `buf`, de [`muestras`] radios) con la
/// forma de cada herramienta de la biblioteca: la pieza antes de tronzar contra el perfil
/// (afuera y el agujero), y los rápidos de todo el programa. La pieza que quedó antes de
/// tronzar va a `anillos` (para verla girada; los que entren).
pub fn verificar(texto: &[u8], p: &ProcesoTorno, perfil: &PerfilTorno, biblioteca: &Biblioteca, buf: &mut [Q64], anillos: &mut [Anillo]) -> Result<VerificacionTorno, codigo_g::torno::ErrorTorno> {
    let mut puestos = [Puesto { lugar: 0, corrector: None, forma: Forma::Punta }; MAX_PUESTOS];
    let mut np = 0;
    for f in biblioteca.iter() {
        if let (Some(forma), true) = (forma_de(f), np < MAX_PUESTOS) {
            puestos[np] = Puesto { lugar: f.numero_t, corrector: None, forma };
            np += 1;
        }
    }
    let puestos = &puestos[..np];
    let z_fin = perfil.afuera.fin().x;
    let mut pieza = PiezaTorno::nueva(buf, p.bruto.radio(), p.bruto.sobre_frente, z_fin - Q64::de_entero(10), PASO_VERIFICACION)?;
    // Hasta el tronzado, la pieza; después, el tronzado.
    let corte = texto.windows(10).position(|w| w == b"(TRONZADO)").unwrap_or(texto.len());
    let antes = pieza.simular(&texto[..corte], puestos)?;
    let radio_de = |t: Option<u32>| t.and_then(|t| biblioteca.buscar(t)).map(radio_punta).unwrap_or(Q64::CERO);
    let mut zs = [Q64::CERO; MAX_ESQUINAS];
    // Afuera; en la rosca, hasta el fondo del filete: desde donde entra la herramienta (lo que
    // haya delante, como un chaflán, también se rosca) hasta un poco después del final (el filo
    // en V se pasa del fondo lo que le da su ángulo).
    let rosca = p.rosca.and_then(|rp| {
        let cresta = cresta(&perfil.afuera, &rp, p.despeje)?;
        let salida = rp.profundidad() + PASO_VERIFICACION;
        Some(((rp.z_frente + entrada_rosca(&rp, p.despeje)).min(Q64::CERO), rp.z_fondo - salida, cresta - rp.profundidad()))
    });
    let ne = esquinas(&perfil.afuera, 1, &mut zs);
    let (mut desvio_, mut donde, mut en_esquinas) = desvio(pieza.radios(), &perfil.afuera, z_fin, &zs[..ne], radio_de(Some(p.cilindrar)), rosca);
    let mut en_el_agujero = false;
    if let (true, Some(a)) = (p.agujero, perfil.agujero) {
        let ne = esquinas(&a.perfil, -1, &mut zs);
        let (d, z, e) = desvio(pieza.huecos(), &a.perfil, a.perfil.fin().x, &zs[..ne], radio_de(p.interior), None);
        en_esquinas = en_esquinas.max(e);
        if d > desvio_ {
            (desvio_, donde, en_el_agujero) = (d, z, true);
        }
    }
    let n_anillos = pieza.anillos(Q64::CERO, z_fin, TOL_ANILLOS, anillos);
    let despues = pieza.simular(&texto[corte..], puestos)?;
    let tronzada = corte < texto.len() && pieza.radio_en(z_fin + Q64::MEDIO) == Some(Q64::CERO);
    Ok(VerificacionTorno {
        choques: antes.choques + despues.choques,
        primer_choque: antes.primer_choque.or(despues.primer_choque.map(|l| l + linea_de(texto, corte))),
        desvio: desvio_,
        donde,
        en_el_agujero,
        en_esquinas,
        tronzada,
        anillos: n_anillos,
    })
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

    fn lineas(puntas: &[((i64, i64), (i64, i64))]) -> std::vec::Vec<Figura> {
        puntas.iter().map(|(a, b)| Figura::Linea { a: p(a.0, a.1), b: p(b.0, b.1) }).collect()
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

    fn programa(proceso: &ProcesoTorno, perfil: &PerfilTorno, b: &Biblioteca) -> String {
        let mut g = std::vec::Vec::new();
        generar(proceso, perfil, b, 3, |l| g.extend_from_slice(l)).unwrap();
        String::from_utf8(g).unwrap()
    }

    #[test]
    fn el_perfil_desde_el_croquis() {
        let perfil = perfil_de_figuras(croquis().into_iter()).unwrap();
        assert!(perfil.agujero.is_none());
        let perfil = perfil.afuera;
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
        let corrido = perfil_de_figuras(croquis().into_iter().map(|f| corrida(f, d))).unwrap().afuera;
        assert_eq!(corrido.fin(), perfil.fin());
        assert_eq!(corrido.tramos().len(), 5);
    }

    #[test]
    fn el_trabajo_de_torno_de_punta_a_punta() {
        let perfil = perfil_de_figuras(croquis().into_iter()).unwrap();
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        assert_eq!(proceso.bruto.diametro, q(32));
        assert_eq!((proceso.cilindrar, proceso.cuchilla, proceso.mecha, proceso.agujero), (31, Some(32), None, false));
        let mut g = std::vec::Vec::new();
        let res = generar(&proceso, &perfil, &b, 3, |l| g.extend_from_slice(l)).unwrap();
        let texto = String::from_utf8(g).unwrap();
        assert_eq!((res.operaciones, res.cambios_herramienta), (4, 2), "{texto}");
        assert!(texto.contains("(T31 Buril de cilindrar R0,4)\nT3131\nG50 S3000\nG96 S180 M3\n"), "{texto}");
        assert!(texto.contains("(T32 Buril de tronzar 3)\nT3232\nG50 S1500\nG96 S90 M3\n"), "{texto}");
        assert!(texto.contains("G42 G1"), "el acabado con la compensación del radio: {texto}");
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
        // La esquina de adentro del escalón queda con el radio de la punta: se dice aparte.
        assert!(v.en_esquinas > Q64::de_fraccion(5, 100) && v.en_esquinas < Q64::de_fraccion(4, 10), "{v:?}");
        // Un rápido metido en la barra: lo encuentra con su línea.
        let malo = texto.replacen("(TRONZADO)", "G0 X10 Z-20\n(TRONZADO)", 1);
        let v = verificar(malo.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.choques > 0 && !v.bien(), "{v:?}");
        // Sin cuchilla en la biblioteca, no tronza.
        let mut sin = b.clone();
        let _ = sin.quitar(32);
        let mut proceso2 = ProcesoTorno::para(&perfil, &sin).unwrap();
        assert!(generar(&proceso2, &perfil, &sin, 3, |_| {}).is_err());
        proceso2.tronzar = false;
        assert!(generar(&proceso2, &perfil, &sin, 3, |_| {}).is_ok());
    }

    /// Chaflán, escalón, garganta de media vuelta y otro escalón: la plaquita «D» no llega a la
    /// pared de la garganta que mira al plato; la cuchilla hace lo que queda. La garganta de media vuelta de radio 5 con una cuchilla plana de 3 deja su fondo
    /// sin hacer (la verificación lo dice); con fondo plano, queda como el perfil.
    #[test]
    fn la_garganta_con_la_cuchilla() {
        let mut figs = lineas(&[((0, 0), (120, 0)), ((120, 0), (120, 10)), ((120, 10), (118, 12)), ((118, 12), (90, 12)), ((90, 12), (90, 20)), ((90, 20), (70, 20)), ((60, 20), (30, 20)), ((30, 20), (30, 25)), ((30, 25), (10, 25)), ((10, 25), (10, 0))]);
        figs.push(Figura::Arco { c: p(65, 20), r: q(5), ang: Q64::PI, barrido: Q64::PI });
        let perfil = perfil_de_figuras(figs.into_iter()).unwrap();
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        let texto = programa(&proceso, &perfil, &b);
        assert!(texto.contains("(LO QUE LA PLAQUITA NO ALCANZA - CUCHILLA)"), "{texto}");
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert_eq!(v.choques, 0, "{v:?}\n{texto}");
        assert!(!v.bien() && v.desvio > Q64::de_fraccion(1, 10) && v.donde < q(-50) && v.donde > q(-60), "el fondo redondo: {v:?}");
        // Con el fondo plano (de 10 de ancho, la cuchilla entra), la pieza es el perfil.
        let figs = lineas(&[((0, 0), (120, 0)), ((120, 0), (120, 10)), ((120, 10), (118, 12)), ((118, 12), (90, 12)), ((90, 12), (90, 20)), ((90, 20), (70, 20)), ((70, 20), (70, 15)), ((70, 15), (60, 15)), ((60, 15), (60, 20)), ((60, 20), (30, 20)), ((30, 20), (30, 25)), ((30, 25), (10, 25)), ((10, 25), (10, 0))]);
        let perfil = perfil_de_figuras(figs.into_iter()).unwrap();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        let texto = programa(&proceso, &perfil, &b);
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
    }

    /// Un buje: Ø40 afuera con un chaflán; adentro, Ø26 en la boca con chaflán, Ø24 hasta la
    /// mitad y Ø14 pasante. La mecha de 12 y la barra de 8; la pieza simulada es el perfil afuera
    /// y adentro.
    #[test]
    fn un_buje_con_su_agujero() {
        let figs = lineas(&[
            ((0, 0), (100, 0)),
            ((100, 13), (100, 19)),
            ((100, 19), (99, 20)),
            ((99, 20), (60, 20)),
            ((60, 20), (60, 7)),
            ((100, 13), (99, 12)),
            ((99, 12), (80, 12)),
            ((80, 12), (80, 7)),
            ((80, 7), (60, 7)),
        ]);
        let perfil = perfil_de_figuras(figs.into_iter()).unwrap();
        let a = perfil.agujero.unwrap();
        assert_eq!(a.ciego, None);
        assert_eq!((perfil.afuera.inicio(), perfil.afuera.fin()), (Punto2::new(Q64::CERO, q(13)), Punto2::new(q(-40), q(20))));
        assert_eq!((a.perfil.inicio(), a.perfil.fin()), (Punto2::new(Q64::CERO, q(13)), Punto2::new(q(-40), q(7))));
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        assert_eq!((proceso.mecha, proceso.interior, proceso.agujero), (Some(35), Some(33), true));
        let texto = programa(&proceso, &perfil, &b);
        for parte in ["(TALADRADO)", "(T33 Buril interior R0,4 barra 8)", "(DESBASTE INTERIOR)", "G41 G1"] {
            assert!(texto.contains(parte), "{parte}\n{texto}");
        }
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let mut anillos = [Anillo::default(); 64];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut anillos).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
        // La pieza girada: del frente al plato, con su agujero (el chaflán de la boca, el Ø24 y
        // el Ø14) y afuera el chaflán y el Ø40.
        let a = &anillos[..v.anillos];
        assert!(a.len() >= 4 && a.len() < 64, "{a:?}");
        assert!(a.iter().all(|x| x.afuera[0] > x.hueco[0] && x.z0 > x.z1));
        assert!(a.iter().any(|x| (x.hueco[0] - q(12)).abs() < Q64::de_fraccion(2, 100) && (x.afuera[0] - q(20)).abs() < Q64::de_fraccion(2, 100)), "{a:?}");
        assert!((a.last().unwrap().hueco[1] - q(7)).abs() < Q64::de_fraccion(2, 100), "{a:?}");
        // Sin la mecha de torno, lo dice.
        let mut sin = b.clone();
        let _ = sin.quitar(35);
        let proceso2 = ProcesoTorno::para(&perfil, &sin).unwrap();
        assert!(matches!(generar(&proceso2, &perfil, &sin, 3, |_| {}), Err(ErrorGenerar::Parametro(m)) if m.contains("mecha")));
    }

    /// Un agujero ciego de Ø12 con la punta de la mecha: solo la mecha.
    #[test]
    fn un_agujero_ciego_de_la_mecha() {
        let mut figs = lineas(&[((0, 0), (60, 0)), ((60, 6), (60, 15)), ((60, 15), (20, 15)), ((20, 15), (20, 0)), ((60, 6), (40, 6))]);
        figs.push(Figura::Linea { a: p(40, 6), b: Punto2::new(q(40) - Q64::de_fraccion(36, 10), Q64::CERO) });
        let perfil = perfil_de_figuras(figs.into_iter()).unwrap();
        let a = perfil.agujero.unwrap();
        assert_eq!(a.ciego, Some(-q(20) - Q64::de_fraccion(36, 10)));
        let b = Biblioteca::de_fabrica();
        let proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        assert_eq!(proceso.mecha, Some(35));
        let texto = programa(&proceso, &perfil, &b);
        assert!(texto.contains("(TALADRADO)") && !texto.contains("INTERIOR"), "{texto}");
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
        assert!(perfil_de_figuras(lineas(&[((0, 0), (60, 0)), ((60, 6), (60, 15)), ((60, 15), (20, 15)), ((20, 15), (20, 6)), ((60, 6), (40, 6))]).into_iter()).is_err(), "un agujero que no llega a ningún lado");
    }

    /// Una rosca M20 × 1,5 en el Ø20 del frente.
    #[test]
    fn la_rosca_pedida() {
        let perfil = perfil_de_figuras(lineas(&[((0, 0), (60, 0)), ((60, 0), (60, 10)), ((60, 10), (30, 10)), ((30, 10), (30, 15)), ((30, 15), (10, 15)), ((10, 15), (10, 0))]).into_iter()).unwrap();
        let b = Biblioteca::de_fabrica();
        let mut proceso = ProcesoTorno::para(&perfil, &b).unwrap();
        proceso.rosca = Some(RoscaPedida { z_frente: Q64::CERO, z_fondo: q(-25), paso: Q64::de_fraccion(3, 2) });
        let texto = programa(&proceso, &perfil, &b);
        assert!(texto.contains("(ROSCADO)") && texto.contains("G32 Z-25 F1.5"), "{texto}");
        let mut buf = std::vec![Q64::CERO; muestras(&proceso, &perfil)];
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.bien() && v.tronzada, "{v:?}\n{texto}");
        // Fuera de un cilindro, no.
        proceso.rosca = Some(RoscaPedida { z_frente: q(-20), z_fondo: q(-35), paso: Q64::de_fraccion(3, 2) });
        assert!(generar(&proceso, &perfil, &b, 3, |_| {}).is_err());
        // Detrás del escalón, sí: entra por el aire, sobre el Ø20.
        proceso.rosca = Some(RoscaPedida { z_frente: q(-31), z_fondo: q(-45), paso: Q64::de_fraccion(3, 2) });
        let texto = programa(&proceso, &perfil, &b);
        let v = verificar(texto.as_bytes(), &proceso, &perfil, &b, &mut buf, &mut []).unwrap();
        assert!(v.bien(), "{v:?}\n{texto}");
        // Con algo más alto delante (un Ø30 delante de un Ø20), la herramienta no entra.
        let escalon = perfil_de_figuras(lineas(&[((0, 0), (60, 0)), ((60, 0), (60, 15)), ((60, 15), (40, 15)), ((40, 15), (40, 10)), ((40, 10), (10, 10)), ((10, 10), (10, 0))]).into_iter()).unwrap();
        let mut proceso = ProcesoTorno::para(&escalon, &b).unwrap();
        proceso.rosca = Some(RoscaPedida { z_frente: q(-21), z_fondo: q(-40), paso: Q64::de_fraccion(3, 2) });
        assert!(generar(&proceso, &escalon, &b, 3, |_| {}).is_err());
    }
}
