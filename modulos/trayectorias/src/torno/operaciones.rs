//! Las operaciones del torno. Son solo dos movimientos: **longitudinal** (por el eje, Z) y
//! **transversal** (en el radio, X); el perfil se sigue combinando los dos.
//!
//! - **Refrentar:** la cara del frente, en pasadas transversales hasta el eje.
//! - **Desbastar:** en pasadas longitudinales, bajando el radio de a un paso, hasta el perfil
//!   corrido por el sobremetal; al final, una pasada que sigue ese perfil (saca los escalones).
//! - **Acabar:** sigue el perfil de la pieza; el radio de la punta lo compensa el control (G42).
//! - **Lo que la plaquita no alcanza** ([`cuchilla_en_zonas`]): la cuchilla entra de a pedazos
//!   y después sigue la pieza con la esquina del frente.
//! - **Ranurar:** entradas transversales con la cuchilla, de a menos que su ancho.
//! - **Taladrar:** la mecha en el eje, de a picoteos.
//! - **Roscar:** pasadas de rosca (G32), cada una más honda, de igual viruta.
//! - **Tronzar:** una entrada transversal hasta el eje: separa la pieza del bruto.
//!
//! Desbastar, acabar y roscar sirven afuera y adentro (en un agujero): adentro reciben el perfil
//! del agujero dado vuelta en el radio y el [`Marco`] lo vuelve a dar vuelta al escribir.
//!
//! El bruto es una barra: su radio, y lo que sobra adelante de la cara (`sobre_frente`).

use super::escritura::{corte, rapido, rapido_x, rapido_z, rosca, tramo, CorteTorno, Marco};
use super::perfil::{PerfilPieza, MAX_TRAMOS};
use crate::generador::{ErrorGenerar, Escritor};
use motor::q64::{Punto2, Q64};

/// Lo que se toma por igual (mm).
const TOL: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Pasadas de una operación, como mucho.
const MAX_PASADAS: i64 = 4096;
/// Pasadas de rosca, como mucho.
const MAX_PASADAS_ROSCA: i64 = 64;
/// Lo que el camino de la cuchilla puede apartarse de lo que tiene debajo (mm).
const TOL_CAMINO: Q64 = Q64::de_fraccion(1, 2000);

const AFUERA: Marco = Marco::AFUERA;

/// La barra de donde sale la pieza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bruto {
    pub diametro: Q64,
    /// Lo que sobra adelante de la cara del frente (se refrenta).
    pub sobre_frente: Q64,
}

impl Bruto {
    pub fn radio(&self) -> Q64 {
        self.diametro.mul(Q64::MEDIO)
    }
}

/// Cuántas partes iguales, de no más de `paso`, hacen `total` (al menos una).
fn partes(total: Q64, paso: Q64) -> Result<i64, ErrorGenerar> {
    let n = -(-(total / paso)).piso();
    if n > MAX_PASADAS {
        return Err(ErrorGenerar::Parametro("demasiadas pasadas: el paso es muy chico para lo que hay que sacar"));
    }
    Ok(n.max(1))
}

/// La parte `k` de `n` de `total`.
fn parte(total: Q64, k: i64, n: i64) -> Q64 {
    Q64(total.0 * k as i128 / n as i128)
}

/// Refrenta la cara del frente: de `sobre_frente` a cero, en pasadas de no más de `paso`,
/// cada una desde afuera del bruto hasta pasar el eje por el radio de la punta.
pub fn refrentar<F: FnMut(&[u8])>(b: &Bruto, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    if b.sobre_frente <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("no sobra nada adelante de la cara para refrentar"));
    }
    w.comentario("REFRENTADO");
    let n = partes(b.sobre_frente, c.paso)?;
    let afuera = b.radio() + c.despeje;
    let centro = -c.herramienta.radio_punta;
    for k in 1..=n {
        let z = b.sobre_frente - parte(b.sobre_frente, k, n);
        let desde = Punto2::new(z, afuera);
        rapido(w, AFUERA, desde);
        corte(w, AFUERA, desde, Punto2::new(z, centro), c.avance)?;
        rapido_z(w, z + c.despeje);
        rapido_x(w, AFUERA, afuera);
    }
    Ok(n as u32)
}

/// Los tramos de z (de mayor a menor) donde lo más alto de los perfiles `ps` queda por debajo
/// del radio `r`.
fn debajo(ps: &[PerfilPieza; 2], r: Q64, mut f: impl FnMut(Q64, Q64)) {
    let mut zs = [Q64::CERO; 2 * (4 * MAX_TRAMOS + 2)];
    let mut n = 0;
    for p in ps {
        p.cortes(r, |z| {
            if n < zs.len() {
                zs[n] = z;
                n += 1;
            }
        });
    }
    // De mayor a menor (por inserción: son pocas), sin repetidas.
    for i in 1..n {
        let mut j = i;
        while j > 0 && zs[j - 1] < zs[j] {
            zs.swap(j - 1, j);
            j -= 1;
        }
    }
    let mut abierto: Option<(Q64, Q64)> = None;
    for i in 1..n {
        let (z0, z1) = (zs[i - 1], zs[i]);
        if z0 - z1 <= TOL {
            continue;
        }
        let medio = z1 + (z0 - z1).mul(Q64::MEDIO);
        let alto = ps.iter().filter_map(|p| p.radio_en(medio)).max();
        let adentro = alto.is_some_and(|rm| rm < r + TOL);
        match (adentro, abierto) {
            (true, Some((a, _))) => abierto = Some((a, z1)),
            (true, None) => abierto = Some((z0, z1)),
            (false, Some((a, z))) => {
                f(a, z);
                abierto = None;
            }
            (false, None) => {}
        }
    }
    if let Some((a, z)) = abierto {
        f(a, z);
    }
}

/// Desbasta longitudinal: el radio baja de a no más de `paso` desde `r_bruto` hasta el
/// sobremetal (`sobre_x` en el radio, `sobre_z` por el eje). Cada pasada corta donde la pieza,
/// corrida `sobre_x` hacia afuera y `sobre_z` hacia los dos lados del eje, queda más abajo (lo
/// más alto de las dos corridas: corrida hacia un solo lado, la pared de una garganta que mira
/// al plato se metería en la pieza), y entre tramos sale afuera del bruto. Al final sigue la
/// pieza corrida solo hacia afuera (nunca se mete en ella; en las caras el sobremetal de Z lo
/// dejaron las pasadas). Devuelve las pasadas.
///
/// Afuera, `r_bruto` es el radio de la barra; adentro (con el perfil del agujero dado vuelta),
/// el del agujero que dejó la mecha, dado vuelta.
pub fn desbastar<F: FnMut(&[u8])>(r_bruto: Q64, perfil: &PerfilPieza, sobre_x: Q64, sobre_z: Q64, c: &CorteTorno, m: Marco, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    perfil.validar().map_err(|_| ErrorGenerar::Parametro("el perfil de la pieza no tiene tramos"))?;
    if sobre_x < Q64::CERO || sobre_z < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el sobremetal no puede ser negativo"));
    }
    if perfil.radios().1 > r_bruto + TOL {
        return Err(ErrorGenerar::Parametro(if m.es_adentro() { "el agujero es más chico que lo que dejó la mecha" } else { "la pieza no entra en el bruto" }));
    }
    let corridos = [perfil.corrido(sobre_z, sobre_x), perfil.corrido(-sobre_z, sobre_x)];
    // Lo más alto de las dos nunca baja de lo más bajo de cada una.
    let piso = corridos[0].radios().0.max(corridos[1].radios().0);
    let afuera = r_bruto + c.despeje;
    let frente = corridos[0].inicio().x;
    // Detrás del final de la pieza la barra no se toca (ahí se tronza).
    let fin = perfil.fin().x;
    w.comentario(if m.es_adentro() { "DESBASTE INTERIOR" } else { "DESBASTE LONGITUDINAL" });
    rapido_x(w, m, afuera);
    let mut pasadas = 0u32;
    if piso < r_bruto - TOL {
        let total = r_bruto - piso;
        let n = partes(total, c.paso)?;
        let mut error = None;
        for k in 1..=n {
            let r = r_bruto - parte(total, k, n);
            let anterior = r_bruto - parte(total, k - 1, n);
            debajo(&corridos, r, |z0, z1| {
                let z1 = z1.max(fin);
                if error.is_some() || z0 - z1 <= TOL {
                    return;
                }
                // Del frente, entra desde el aire; si no, baja en el lugar (ya cortado arriba).
                let (z0, arriba) = if z0 >= frente - TOL { (z0.max(frente) + c.despeje, r) } else { (z0, anterior + c.despeje) };
                rapido_z(w, z0);
                rapido_x(w, m, arriba);
                let entrada = Punto2::new(z0, r);
                let res = (if arriba > r { corte(w, m, Punto2::new(z0, arriba), entrada, c.avance) } else { Ok(()) })
                    .and_then(|_| corte(w, m, entrada, Punto2::new(z1, r), c.avance))
                    .and_then(|_| corte(w, m, Punto2::new(z1, r), Punto2::new(z1, r + c.despeje), c.avance));
                if let Err(e) = res {
                    error = Some(e);
                }
                rapido_x(w, m, afuera);
                pasadas += 1;
            });
            if let Some(e) = error {
                return Err(e);
            }
        }
    }
    // La pasada que sigue la pieza corrida hacia afuera.
    seguir(&perfil.corrido(Q64::CERO, sobre_x), r_bruto, c, m, w)?;
    salir(perfil, c, m, w);
    Ok(pasadas + 1)
}

/// Sigue el perfil de punta a punta: entra desde adelante de la cara y sale afuera del bruto.
fn seguir<F: FnMut(&[u8])>(p: &PerfilPieza, r_bruto: Q64, c: &CorteTorno, m: Marco, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let inicio = p.inicio();
    let afuera = r_bruto + c.despeje;
    rapido_z(w, inicio.x + c.despeje);
    rapido_x(w, m, inicio.y);
    let mut punta = Punto2::new(inicio.x + c.despeje, inicio.y);
    corte(w, m, punta, inicio, c.avance)?;
    punta = inicio;
    for (_, hasta, f) in p.con_puntas() {
        punta = tramo(w, m, punta, hasta, f, c.avance)?;
    }
    corte(w, m, punta, Punto2::new(punta.x, punta.y + c.despeje), c.avance)?;
    rapido_x(w, m, afuera);
    Ok(())
}

/// Acaba el perfil de la pieza. El control corre la punta por su radio (G42 afuera, G41
/// adentro; lo apaga G40): el programa lleva el perfil tal cual, que es lo que se quiere.
pub fn acabar<F: FnMut(&[u8])>(r_bruto: Q64, perfil: &PerfilPieza, c: &CorteTorno, m: Marco, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    c.validar()?;
    perfil.validar().map_err(|_| ErrorGenerar::Parametro("el perfil de la pieza no tiene tramos"))?;
    if perfil.radios().1 > r_bruto + TOL {
        return Err(ErrorGenerar::Parametro(if m.es_adentro() { "el agujero es más chico que lo que dejó la mecha" } else { "la pieza no entra en el bruto" }));
    }
    w.comentario(if m.es_adentro() { "ACABADO INTERIOR - EL CONTROL COMPENSA EL RADIO DE LA PUNTA" } else { "ACABADO - EL CONTROL COMPENSA EL RADIO DE LA PUNTA" });
    let inicio = perfil.inicio();
    let afuera = r_bruto + c.despeje;
    rapido_x(w, m, afuera);
    rapido_z(w, inicio.x + c.despeje);
    rapido_x(w, m, inicio.y);
    w.antes(m.compensacion());
    corte(w, m, Punto2::new(inicio.x + c.despeje, inicio.y), inicio, c.avance)?;
    let mut punta = inicio;
    for (_, hasta, f) in perfil.con_puntas() {
        punta = tramo(w, m, punta, hasta, f, c.avance)?;
    }
    corte(w, m, punta, Punto2::new(punta.x, punta.y + c.despeje), c.avance)?;
    w.texto("G40").fin();
    rapido_x(w, m, afuera);
    salir(perfil, c, m, w);
    Ok(())
}

/// Adentro, la barra termina saliendo del agujero por el eje (adelante de la cara): lo que
/// sigue puede ir a cualquier lado sin cruzar la pared. Afuera ya quedó afuera del bruto.
fn salir<F: FnMut(&[u8])>(perfil: &PerfilPieza, c: &CorteTorno, m: Marco, w: &mut Escritor<F>) {
    if m.es_adentro() {
        rapido_z(w, perfil.inicio().x + c.despeje);
    }
}

/// Una entrada transversal en `z` desde `r_arriba` (donde ya está la punta, despejada) hasta
/// `r_fondo`. Con `picoteo`, entra de a ese tanto y sale un poco cada vez (rompe la viruta).
fn entrar<F: FnMut(&[u8])>(z: Q64, r_arriba: Q64, r_fondo: Q64, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    rapido_z(w, z);
    let mut r = r_arriba;
    let pico = picoteo.filter(|p| *p > Q64::CERO).unwrap_or(r_arriba - r_fondo);
    let alivio = c.despeje.min(Q64::MEDIO);
    let mut vueltas = 0;
    while r > r_fondo + TOL {
        vueltas += 1;
        if vueltas > MAX_PASADAS {
            return Err(ErrorGenerar::Parametro("demasiados picoteos: el picoteo es muy chico"));
        }
        let sig = (r - pico).max(r_fondo);
        corte(w, AFUERA, Punto2::new(z, r), Punto2::new(z, sig), c.avance)?;
        r = sig;
        if r > r_fondo + TOL {
            rapido_x(w, AFUERA, r + alivio);
            // Vuelve a donde quedó, en rápido hasta cerca y cortando lo que alivió.
            corte(w, AFUERA, Punto2::new(z, r + alivio), Punto2::new(z, r), c.avance)?;
        }
    }
    rapido_x(w, AFUERA, r_arriba);
    Ok(())
}

/// Ranura de `ancho` por el eje, desde `z` hacia el plato, de `r_superficie` a `r_fondo`. La
/// cuchilla se toma por su filo del lado del frente: ocupa de `z` a `z − ancho de la cuchilla`.
/// Entra de a no más de 0,8 del ancho de la cuchilla, la última justo en el borde del plato.
pub fn ranurar<F: FnMut(&[u8])>(z: Q64, ancho: Q64, r_superficie: Q64, r_fondo: Q64, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    let cuchilla = c.herramienta.ancho;
    if cuchilla <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("para ranurar hace falta el ancho del buril de tronzar"));
    }
    if ancho + TOL < cuchilla {
        return Err(ErrorGenerar::Parametro("la ranura es más angosta que el buril de tronzar"));
    }
    if r_fondo < Q64::CERO || r_fondo >= r_superficie {
        return Err(ErrorGenerar::Parametro("el fondo de la ranura tiene que quedar entre el eje y la superficie"));
    }
    w.comentario("RANURADO");
    let recorrido = (ancho - cuchilla).max(Q64::CERO);
    let n = if recorrido > TOL { partes(recorrido, cuchilla.mul(Q64::de_fraccion(4, 5)))? } else { 0 };
    let arriba = r_superficie + c.despeje;
    rapido_x(w, AFUERA, arriba);
    for k in 0..=n {
        let zk = if n == 0 { z } else { z - parte(recorrido, k, n) };
        entrar(zk, arriba, r_fondo, picoteo, c, w)?;
    }
    Ok(n as u32 + 1)
}

/// El camino de la esquina del frente de la cuchilla de `za` a `zb` (za > zb), a la altura
/// `d(z)` (lo más alto de la pieza debajo de la cuchilla): en recto donde `d` va en recto, y
/// en escalera donde salta (una pared), sin bajar nunca de `d`.
fn camino(d: &dyn Fn(Q64) -> Q64, (za, da): (Q64, Q64), (zb, db): (Q64, Q64), hondo: u32, f: &mut dyn FnMut(Punto2) -> Result<(), ErrorGenerar>) -> Result<(), ErrorGenerar> {
    let largo = za - zb;
    if largo <= Q64::de_fraccion(1, 1000) || hondo > 40 {
        // Una pared: sube primero si lo que sigue es más alto, o baja después.
        if db > da {
            f(Punto2::new(za, db))?;
        } else {
            f(Punto2::new(zb, da))?;
        }
        return f(Punto2::new(zb, db));
    }
    let en = |t: i64| {
        let z = za - largo.mul_div(Q64::de_entero(t), Q64::de_entero(4));
        let recta = da + (db - da).mul_div(Q64::de_entero(t), Q64::de_entero(4));
        (z, d(z), recta)
    };
    let (zm, dm, _) = en(2);
    let derecho = largo <= Q64::de_entero(4)
        && (1..=3).all(|t| {
            let (_, v, recta) = en(t);
            (v - recta).abs() <= TOL_CAMINO
        });
    if derecho {
        return f(Punto2::new(zb, db));
    }
    camino(d, (za, da), (zm, dm), hondo + 1, f)?;
    camino(d, (zm, dm), (zb, db), hondo + 1, f)
}

/// Lo que la plaquita no alcanza, con la cuchilla (afuera). `pieza` es el perfil; `hecho`, lo
/// que dejó la plaquita (su alcance); `zonas`, de la z más alta a la más baja. En cada zona la
/// cuchilla entra de a no más de 0,8 de su ancho hasta el sobremetal, y después la esquina del
/// frente sigue lo más alto de la pieza debajo de la cuchilla: baja por una pared con un costado
/// y sube por la otra con el otro. Una zona más angosta que la cuchilla queda sin hacer (con un
/// comentario en el programa). `margen` (el radio de la punta de la plaquita) agranda cada zona
/// de los dos lados: donde la sombra vuelve a tocar la pieza, el redondeo de la punta deja un
/// poco que la cuchilla se lleva. Devuelve las entradas.
#[allow(clippy::too_many_arguments)]
pub fn cuchilla_en_zonas<F: FnMut(&[u8])>(pieza: &PerfilPieza, hecho: &PerfilPieza, zonas: &[(Q64, Q64)], margen: Q64, sobre_x: Q64, sobre_z: Q64, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    let ancho = c.herramienta.ancho;
    if ancho <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("para lo que el buril de cilindrar no alcanza hace falta un buril de tronzar con su ancho"));
    }
    if zonas.is_empty() {
        return Ok(0);
    }
    w.comentario("LO QUE LA PLAQUITA NO ALCANZA - CUCHILLA");
    let mut entradas = 0;
    let alto_de = |p: &PerfilPieza, a: Q64, b: Q64| p.maximo(a, b).unwrap_or(Q64::CERO);
    // De una zona a otra se va por encima de toda la pieza; a la primera se llega en Z desde
    // donde dejó la herramienta la operación anterior (afuera del bruto).
    let encima = hecho.radios().1.max(pieza.radios().1) + c.despeje;
    let mut primera = true;
    let (frente, fondo) = (pieza.inicio().x, pieza.fin().x);
    for &(alto, bajo) in zonas {
        let (alto, bajo) = ((alto + margen.max(Q64::CERO)).min(frente), (bajo - margen.max(Q64::CERO)).max(fondo));
        if alto - bajo + TOL < ancho {
            // No entra: queda sin hacer (la verificación dice dónde y cuánto).
            w.comentario("UNA ZONA MAS ANGOSTA QUE LA CUCHILLA QUEDA SIN HACER");
            continue;
        }
        let seguro = alto_de(hecho, alto, bajo).max(alto_de(pieza, alto, bajo)) + c.despeje;
        let (zmax, zmin) = (alto, bajo + ancho);
        // Las entradas, hasta el sobremetal.
        let recorrido = zmax - zmin;
        let n = if recorrido > TOL { partes(recorrido, ancho.mul(Q64::de_fraccion(4, 5)))? } else { 0 };
        if !primera {
            rapido_x(w, AFUERA, encima);
        }
        primera = false;
        rapido_z(w, zmax);
        rapido_x(w, AFUERA, seguro);
        for k in 0..=n {
            let zr = if n == 0 { zmax } else { zmax - parte(recorrido, k, n) };
            let fondo = alto_de(pieza, zr + sobre_z, zr - ancho - sobre_z) + sobre_x;
            let arriba = alto_de(hecho, zr, zr - ancho) + c.despeje;
            if fondo < arriba - c.despeje - TOL {
                rapido_z(w, zr);
                rapido_x(w, AFUERA, arriba);
                entrar(zr, arriba, fondo, picoteo, c, w)?;
                rapido_x(w, AFUERA, seguro);
                entradas += 1;
            }
        }
        // El acabado: la esquina del frente sobre lo más alto debajo de la cuchilla.
        let d = |z: Q64| alto_de(pieza, z, z - ancho);
        let (da, db) = (d(zmax), d(zmin));
        rapido_z(w, zmax);
        rapido_x(w, AFUERA, da + c.despeje);
        let mut punta = Punto2::new(zmax, da + c.despeje);
        corte(w, AFUERA, punta, Punto2::new(zmax, da), c.avance)?;
        punta = Punto2::new(zmax, da);
        camino(&d, (zmax, da), (zmin, db), 0, &mut |q| {
            corte(w, AFUERA, punta, q, c.avance)?;
            punta = q;
            Ok(())
        })?;
        corte(w, AFUERA, punta, Punto2::new(punta.x, punta.y + c.despeje), c.avance)?;
        rapido_x(w, AFUERA, seguro);
        entradas += 1;
    }
    Ok(entradas)
}

/// Taladra en el eje hasta que la punta de la mecha llega a `z_fondo`, de a `picoteo` (sale
/// del agujero cada vez para sacar la viruta).
pub fn taladrar<F: FnMut(&[u8])>(z_fondo: Q64, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    if z_fondo >= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el agujero tiene que entrar en la pieza"));
    }
    w.comentario("TALADRADO");
    let afuera = c.despeje;
    // Desde donde dejó la herramienta la operación anterior (afuera de la pieza): primero
    // adelante de la cara, después al eje.
    rapido_z(w, afuera);
    rapido_x(w, AFUERA, Q64::CERO);
    let pico = picoteo.filter(|p| *p > Q64::CERO).unwrap_or(afuera - z_fondo);
    let alivio = c.despeje.min(Q64::MEDIO);
    let mut z = afuera;
    let mut picos = 0;
    while z > z_fondo + TOL {
        picos += 1;
        if picos > MAX_PASADAS {
            return Err(ErrorGenerar::Parametro("demasiados picoteos: el picoteo es muy chico"));
        }
        let sig = (z - pico).max(z_fondo);
        corte(w, AFUERA, Punto2::new(z, Q64::CERO), Punto2::new(sig, Q64::CERO), c.avance)?;
        z = sig;
        if z > z_fondo + TOL {
            // Afuera a soltar la viruta, y de vuelta hasta cerca de donde quedó.
            rapido_z(w, afuera);
            rapido_z(w, z + alivio);
            corte(w, AFUERA, Punto2::new(z + alivio, Q64::CERO), Punto2::new(z, Q64::CERO), c.avance)?;
        }
    }
    rapido_z(w, afuera);
    Ok(picos as u32)
}

/// Rosca de `z_frente` a `z_fondo`: la punta arranca tocando en `r_cresta` y baja hasta
/// `profundidad`, en pasadas de igual viruta (cada una a `profundidad · √(k/n)`, la primera de
/// no más del paso de la herramienta) y una más en el fondo (el repaso). Cada pasada arranca
/// antes del frente (dos pasos de la rosca o el despeje: el plato y el carro se sincronizan) y
/// avanza el paso de la rosca por vuelta. Afuera baja; adentro (dado vuelta), sube.
#[allow(clippy::too_many_arguments)]
pub fn roscar<F: FnMut(&[u8])>(z_frente: Q64, z_fondo: Q64, r_cresta: Q64, profundidad: Q64, paso_rosca: Q64, c: &CorteTorno, m: Marco, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    if paso_rosca <= Q64::CERO || profundidad <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("la rosca necesita su paso y su profundidad"));
    }
    if z_frente <= z_fondo {
        return Err(ErrorGenerar::Parametro("la rosca va del frente hacia el plato"));
    }
    if profundidad >= r_cresta {
        return Err(ErrorGenerar::Parametro("la rosca es más honda que la pieza"));
    }
    w.comentario(if m.es_adentro() { "ROSCADO INTERIOR" } else { "ROSCADO" });
    let razon = profundidad / c.paso;
    let n = (-(-(razon * razon)).piso()).clamp(1, MAX_PASADAS_ROSCA);
    let entrada = z_frente + c.despeje.max(paso_rosca + paso_rosca);
    let afuera = r_cresta + c.despeje;
    rapido_x(w, m, afuera);
    rapido_z(w, entrada);
    for k in 1..=n + 1 {
        let d = profundidad.mul(Q64::de_fraccion(k.min(n), n).raiz());
        rapido_x(w, m, r_cresta - d);
        rosca(w, z_fondo, paso_rosca);
        rapido_x(w, m, afuera);
        rapido_z(w, entrada);
    }
    Ok(n as u32 + 1)
}

/// Tronza en `z` (el filo de la cuchilla del lado del frente: la pieza queda de `z` para
/// adelante) hasta pasar el eje por el radio de la punta. Entra desde afuera del bruto: detrás
/// de la pieza la barra está entera, y la cuchilla ocupa de `z` a `z − ancho`.
pub fn tronzar<F: FnMut(&[u8])>(z: Q64, b: &Bruto, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let r_superficie = b.radio();
    c.validar()?;
    if c.herramienta.ancho <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("para tronzar hace falta el ancho de la cuchilla"));
    }
    w.comentario("TRONZADO");
    rapido_x(w, AFUERA, r_superficie + c.despeje);
    entrar(z, r_superficie + c.despeje, -c.herramienta.radio_punta, picoteo, c, w)
}

#[cfg(test)]
mod tests {
    use super::super::alcance::alcance;
    use super::super::escritura::{encabezado, herramienta, pie, HerramientaTorno, Velocidad};
    use super::*;
    use crate::generador::escritor;
    use codigo_g::torno::{Forma, PiezaTorno, Puesto};
    extern crate std;
    use std::string::String;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn mm(a: i64, b: i64) -> Q64 {
        Q64::de_fraccion(a, b)
    }

    fn corte_de(paso: Q64, ancho: Q64) -> CorteTorno {
        CorteTorno {
            herramienta: HerramientaTorno { numero: 1, corrector: 1, radio_punta: Q64::CERO, ancho },
            velocidad: Velocidad::Constante { vc: q(200), maxima: 3000 },
            avance: Q64::de_fraccion(2, 10),
            paso,
            despeje: q(1),
        }
    }

    fn texto(f: impl FnOnce(&mut Escritor<&mut dyn FnMut(&[u8])>)) -> String {
        let mut g = std::vec::Vec::new();
        {
            let mut salida = |l: &[u8]| g.extend_from_slice(l);
            let mut w = escritor(&mut salida as &mut dyn FnMut(&[u8]), 3);
            f(&mut w);
        }
        String::from_utf8(g).unwrap()
    }

    /// Un eje simple: Ø16 hasta 20 de largo, después Ø30 hasta 50.
    fn escalonado() -> PerfilPieza {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(8)).unwrap();
        p.recta(q(-20), q(8)).unwrap();
        p.recta(q(-20), q(15)).unwrap();
        p.recta(q(-50), q(15)).unwrap();
        p
    }

    /// La barra simulada, de `radio`, de `frente` a 60 hacia el plato.
    fn barra(buf: &mut std::vec::Vec<Q64>, radio: Q64, frente: i64) -> PiezaTorno<'_> {
        let paso = mm(1, 20);
        buf.resize(PiezaTorno::muestras(q(frente), q(-60), paso), Q64::CERO);
        PiezaTorno::nueva(buf, radio, q(frente), q(-60), paso).unwrap()
    }

    /// Lo más que la barra se aparta del perfil entre la cara y `z_fin`, con la resolución de
    /// la simulación: la barra se mide de a una muestra en z, así que vale cualquier radio del
    /// perfil a menos de una muestra (en una pared casi vertical, un error chico en z es uno
    /// grande en el radio; en una cara vertical el perfil tiene dos radios).
    fn desvio(radios: impl Iterator<Item = (Q64, Q64)>, p: &PerfilPieza, z_fin: Q64) -> (Q64, Q64) {
        let (casi, paso) = (mm(1, 1000), mm(1, 20));
        let mut peor = (Q64::CERO, Q64::CERO);
        for (z, r) in radios {
            if z <= Q64::CERO && z >= z_fin - casi {
                let (mut lo, mut hi) = (Q64::MAX, Q64::MIN);
                for zz in [z + paso, z + casi, z, z - casi, z - paso] {
                    if let Some(x) = p.radio_en(zz.min(Q64::CERO).max(z_fin)) {
                        (lo, hi) = (lo.min(x), hi.max(x));
                    }
                }
                let d = if r < lo { lo - r } else if r > hi { r - hi } else { Q64::CERO };
                if d > peor.0 {
                    peor = (d, z);
                }
            }
        }
        peor
    }

    #[test]
    fn refrentar_hasta_el_eje() {
        let b = Bruto { diametro: q(40), sobre_frente: q(2) };
        let g = texto(|w| assert_eq!(refrentar(&b, &corte_de(q(1), Q64::CERO), w).unwrap(), 2));
        assert!(g.contains("(REFRENTADO)\nG0 X42 Z1\nG1 X0 Z1 F0.2\nG0 Z2\nG0 X42\nG0 X42 Z0\nG1 X0 Z0\n"), "{g}");
        let b = Bruto { diametro: q(40), sobre_frente: Q64::CERO };
        assert!(texto(|w| assert!(refrentar(&b, &corte_de(q(1), Q64::CERO), w).is_err())).is_empty());
    }

    /// El desbaste baja de a 2,5 (de radio 20 a 15 en dos, de 15 a 8 en tres) y corta solo
    /// donde el perfil está más abajo.
    #[test]
    fn desbastar_por_pasadas() {
        let mut n = 0;
        let g = texto(|w| n = desbastar(q(20), &escalonado(), Q64::CERO, Q64::CERO, &corte_de(Q64::de_fraccion(5, 2), Q64::CERO), AFUERA, w).unwrap());
        // 20 → 8 son 12: cinco pasadas de 2,4; las de radio 17,6 y 15,2 van de punta a punta,
        // las de 12,8, 10,4 y 8 hasta el escalón.
        assert_eq!(n, 6, "{g}");
        assert!(g.contains("G0 Z1\nG0 X35.2\nG1 X35.2 Z-50 F0.2\nG1 X37.2 Z-50\nG0 X42\n"), "{g}");
        assert!(g.contains("G0 Z1\nG0 X16\nG1 X16 Z-20\nG1 X18 Z-20\nG0 X42\n"), "{g}");
        assert!(!g.contains("X16 Z-50"), "no pasa del escalón: {g}");
        // Termina siguiendo el perfil.
        assert!(g.ends_with("G0 X42\nG0 Z1\nG0 X0\nG1 X0 Z0\nG1 X16 Z0\nG1 X16 Z-20\nG1 X30 Z-20\nG1 X30 Z-50\nG1 X32 Z-50\nG0 X42\n"), "{g}");
    }

    /// Con sobremetal, el perfil corrido hacia afuera y hacia el frente.
    #[test]
    fn desbastar_deja_el_sobremetal() {
        let g = texto(|w| {
            desbastar(q(20), &escalonado(), Q64::MEDIO, Q64::MEDIO, &corte_de(q(10), Q64::CERO), AFUERA, w).unwrap();
        });
        assert!(g.contains("G1 X17 Z-19.5"), "{g}");
        assert!(!g.contains("X16 "), "{g}");
        assert!(texto(|w| assert!(desbastar(q(10), &escalonado(), Q64::CERO, Q64::CERO, &corte_de(q(1), Q64::CERO), AFUERA, w).is_err())).is_empty());
    }

    /// Una garganta en el medio: la pasada corta antes y después, y sale entre los dos.
    #[test]
    fn desbastar_una_garganta() {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(15)).unwrap();
        p.recta(q(-10), q(15)).unwrap();
        p.recta(q(-10), q(10)).unwrap();
        p.recta(q(-20), q(10)).unwrap();
        p.recta(q(-20), q(15)).unwrap();
        p.recta(q(-30), q(15)).unwrap();
        let g = texto(|w| {
            desbastar(q(15), &p, Q64::CERO, Q64::CERO, &corte_de(q(5), Q64::CERO), AFUERA, w).unwrap();
        });
        // Una sola bajada de 15 a 10: entra en z -10 desde 16 (despejado), corta hasta -20.
        assert!(g.contains("G0 Z-10\nG0 X32\nG1 X20 Z-10 F0.2\nG1 X20 Z-20\nG1 X22 Z-20\n"), "{g}");
    }

    #[test]
    fn acabar_con_arcos_y_compensacion() {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(8)).unwrap();
        p.arco(q(-2), q(10), q(2), true).unwrap();
        p.recta(q(-20), q(10)).unwrap();
        p.arco(q(-26), q(10), q(5), false).unwrap();
        p.recta(q(-30), q(10)).unwrap();
        let g = texto(|w| acabar(q(12), &p, &corte_de(q(1), Q64::CERO), AFUERA, w).unwrap());
        assert!(g.contains("G42 G1 X0 Z0 F0.2\nG1 X16 Z0\nG3 X20 Z-2 I0 K-2\nG1 X20 Z-20\nG2 X20 Z-26 I4 K-3\n"), "{g}");
        assert!(g.contains("G1 X22 Z-30\nG40\nG0 X26\n"), "{g}");
        // Adentro, dado vuelta desde 30: G41, y los arcos de la otra mano.
        let g = texto(|w| acabar(q(30), &p.dado_vuelta(q(30)).unwrap(), &corte_de(q(1), Q64::CERO), Marco::adentro(q(30)), w).unwrap());
        assert!(g.contains("G41 G1 X0 Z0 F0.2\nG1 X16 Z0\nG3 X20 Z-2 I0 K-2\n"), "{g}");
    }

    #[test]
    fn ranurar_y_tronzar() {
        let c = corte_de(q(1), q(3));
        // Ranura de 7 con cuchilla de 3: recorre 4, de a no más de 2,4: tres entradas.
        let g = texto(|w| assert_eq!(ranurar(q(-10), q(7), q(15), q(12), None, &c, w).unwrap(), 3));
        assert!(g.contains("(RANURADO)\nG0 X32\nG0 Z-10\nG1 X24 Z-10 F0.2\nG0 X32\n"), "{g}");
        assert!(g.contains("G0 Z-12\n") && g.contains("G0 X32\nG0 Z-14\nG1 X24 Z-14"), "{g}");
        // Con picoteo de 1: entra, alivia medio, vuelve.
        let barra = Bruto { diametro: q(6), sobre_frente: Q64::CERO };
        let g = texto(|w| tronzar(q(-40), &barra, Some(q(1)), &c, w).unwrap());
        assert!(g.contains("(TRONZADO)\nG0 X8\nG0 Z-40\nG1 X6 Z-40 F0.2\nG0 X7\nG1 X6 Z-40\nG1 X4 Z-40\n"), "{g}");
        assert!(g.ends_with("G1 X0 Z-40\nG0 X8\n"), "{g}");
        let g = texto(|w| {
            assert!(ranurar(q(-10), q(2), q(15), q(12), None, &c, w).is_err());
            assert!(tronzar(q(-40), &barra, None, &corte_de(q(1), Q64::CERO), w).is_err());
        });
        assert!(g.is_empty());
    }

    #[test]
    fn taladrar_y_roscar() {
        let c = corte_de(q(1), Q64::CERO);
        let g = texto(|w| assert_eq!(taladrar(q(-25), Some(q(10)), &c, w).unwrap(), 3));
        assert!(g.starts_with("(TALADRADO)\nG0 Z1\nG0 X0\nG1 X0 Z-9 F0.2\nG0 Z1\nG0 Z-8.5\nG1 X0 Z-9\nG1 X0 Z-19\n"), "{g}");
        assert!(g.ends_with("G1 X0 Z-25\nG0 Z1\n"), "{g}");
        // M20 × 1,5: profundidad 0,92, de a no más de 0,3 la primera: 10 pasadas y el repaso.
        let mut c = corte_de(mm(3, 10), Q64::CERO);
        c.velocidad = Velocidad::Fija(800);
        let g = texto(|w| assert_eq!(roscar(q(-2), q(-20), q(10), mm(92, 100), mm(3, 2), &c, AFUERA, w).unwrap(), 11));
        assert!(g.starts_with("(ROSCADO)\nG0 X22\nG0 Z1\nG0 X19.418\nG32 Z-20 F1.5\nG0 X22\nG0 Z1\n"), "{g}");
        assert!(g.ends_with("G0 X18.16\nG32 Z-20\nG0 X22\nG0 Z1\nG0 X18.16\nG32 Z-20\nG0 X22\nG0 Z1\n"), "{g}");
        assert!(texto(|w| assert!(roscar(q(-2), q(-20), q(10), q(11), mm(3, 2), &c, AFUERA, w).is_err())).is_empty());
    }

    const PLAQUITA: Forma = Forma::Plaquita { radio: Q64::de_fraccion(4, 10), angulo: Q64::de_entero(55), posicion: Q64::de_entero(93), largo: Q64::de_entero(10) };
    const CUCHILLA: Forma = Forma::Cuchilla { ancho: Q64::de_entero(3), radio: Q64::CERO, largo: Q64::de_entero(20), atras: false };

    /// De punta a punta, con la forma de verdad de las herramientas: refrentar, desbastar y
    /// acabar hasta donde llega la plaquita «D» (con el radio de su punta), lo demás con la
    /// cuchilla, y tronzar. El eje tiene un canto redondeado, un escalón para arriba, uno para
    /// abajo y una garganta: la barra simulada queda como el perfil en cada muestra, sin que
    /// ningún rápido toque material.
    #[test]
    fn la_pieza_simulada_es_el_perfil() {
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(8)).unwrap();
        p.arco(q(-2), q(10), q(2), true).unwrap();
        // Las esquinas de adentro, redondeadas: la punta de radio 0,4 no hace una viva.
        p.recta(mm(-195, 10), q(10)).unwrap();
        p.arco(q(-20), mm(105, 10), Q64::MEDIO, false).unwrap();
        p.recta(q(-20), q(15)).unwrap();
        // La garganta, recta y de 6 de ancho: la cuchilla plana hace su fondo y sus esquinas.
        p.recta(q(-27), q(15)).unwrap();
        p.recta(q(-27), q(11)).unwrap();
        p.recta(q(-33), q(11)).unwrap();
        p.recta(q(-33), q(15)).unwrap();
        p.recta(q(-40), q(15)).unwrap();
        p.recta(q(-40), q(12)).unwrap();
        p.recta(q(-50), q(12)).unwrap();
        assert!((p.radio_en(mm(-1985, 100)).unwrap() - mm(10143, 1000)).abs() < mm(1, 1000), "el redondeo, para adentro");
        let b = Bruto { diametro: q(40), sobre_frente: q(2) };
        let mut cilindrar = corte_de(Q64::de_fraccion(3, 2), Q64::CERO);
        cilindrar.herramienta.radio_punta = mm(4, 10);
        let mut cuchilla = corte_de(q(1), q(3));
        cuchilla.herramienta.numero = 2;
        cuchilla.herramienta.corrector = 2;
        // Se trabaja hasta 1 más allá de donde se tronza: la cuchilla se lleva el resto.
        let a = alcance(&p.prolongado(q(1)).unwrap(), q(30), q(91)).unwrap();
        assert_eq!(a.zonas().len(), 2, "la garganta y el escalón para abajo: {:?}", a.zonas());
        let (sx, sz) = (Q64::de_fraccion(3, 10), Q64::de_fraccion(1, 10));
        let g = texto(|w| {
            encabezado(w, 1);
            herramienta(w, &cilindrar);
            refrentar(&b, &cilindrar, w).unwrap();
            desbastar(b.radio(), &a.perfil, sx, sz, &cilindrar, AFUERA, w).unwrap();
            acabar(b.radio(), &a.perfil, &cilindrar, AFUERA, w).unwrap();
            herramienta(w, &cuchilla);
            cuchilla_en_zonas(&p, &a.perfil, a.zonas(), mm(4, 10), sx, sz, Some(q(2)), &cuchilla, w).unwrap();
            tronzar(q(-50), &b, Some(q(2)), &cuchilla, w).unwrap();
            pie(w, Punto2::new(q(50), q(50)));
        });
        let puestos = [Puesto { lugar: 1, corrector: None, forma: PLAQUITA }, Puesto { lugar: 2, corrector: None, forma: CUCHILLA }];
        let mut buf = std::vec::Vec::new();
        let mut pieza = barra(&mut buf, q(20), 2);
        let antes = &g[..g.find("(TRONZADO)").unwrap()];
        let res = pieza.simular(antes.as_bytes(), &puestos).unwrap();
        assert_eq!(res.choques, 0, "línea {:?}\n{g}", res.primer_choque);
        for (z, r) in pieza.radios() {
            if z > Q64::CERO {
                assert_eq!(r, Q64::CERO, "adelante de la cara, nada (z {z:?})");
            } else if z < q(-51) - mm(1, 1000) {
                assert_eq!(r, q(20), "la barra entera detrás de la pieza (z {z:?})");
            }
        }
        let (peor, donde) = desvio(pieza.radios(), &p, q(-50));
        assert!(peor < mm(1, 100), "lo más lejos del perfil: {peor:?} en {donde:?}\n{g}");
        // Con la plaquita sola (sin la cuchilla), la garganta queda sin hacer: la verificación lo ve.
        let solo = &g[..g.find("(LO QUE LA PLAQUITA").unwrap()];
        let mut buf2 = std::vec::Vec::new();
        let mut otra = barra(&mut buf2, q(20), 2);
        otra.simular(solo.as_bytes(), &puestos).unwrap();
        assert!(desvio(otra.radios(), &p, q(-50)).0 > Q64::UNO);
        // Tronzar: la pieza se cae y queda la barra, con la cara del corte en -53.
        let res = pieza.simular(g[antes.len()..].as_bytes(), &puestos).unwrap();
        assert_eq!(res.choques, 0, "{g}");
        for (z, r) in pieza.radios() {
            assert_eq!(r, if z >= q(-53) - mm(1, 1000) { Q64::CERO } else { q(20) }, "z {z:?}");
        }
    }

    /// El agujero: la mecha de 10 y la barra de interiores, desbaste y acabado dados vuelta.
    #[test]
    fn el_agujero_simulado_es_el_perfil() {
        // Ø26 en la boca con chaflán, Ø24 hasta -15, Ø16 hasta -40 (pasante).
        let mut h = PerfilPieza::nuevo(q(13));
        h.recta(q(-1), q(12)).unwrap();
        h.recta(mm(-145, 10), q(12)).unwrap();
        h.arco(q(-15), mm(115, 10), Q64::MEDIO, true).unwrap();
        h.recta(q(-15), q(8)).unwrap();
        h.recta(q(-40), q(8)).unwrap();
        assert!((h.radio_en(mm(-1485, 100)).unwrap() - mm(11857, 1000)).abs() < mm(1, 1000), "el redondeo deja material");
        let techo = q(20);
        let adentro = Marco::adentro(techo);
        let virtual_ = h.dado_vuelta(techo).unwrap();
        let mut mecha = corte_de(q(1), Q64::CERO);
        mecha.herramienta.numero = 3;
        let mut barra_int = corte_de(Q64::UNO, Q64::CERO);
        barra_int.herramienta.numero = 4;
        barra_int.herramienta.radio_punta = mm(4, 10);
        let a = alcance(&virtual_.prolongado(q(1)).unwrap(), q(30), q(91)).unwrap();
        assert!(a.zonas().is_empty(), "{:?}", a.zonas());
        let g = texto(|w| {
            herramienta(w, &mecha);
            taladrar(q(-45), Some(q(15)), &mecha, w).unwrap();
            herramienta(w, &barra_int);
            desbastar(techo - q(5), &a.perfil, mm(3, 10), mm(1, 10), &barra_int, adentro, w).unwrap();
            acabar(techo - q(5), &a.perfil, &barra_int, adentro, w).unwrap();
        });
        assert!(g.contains("(DESBASTE INTERIOR)") && g.contains("G41 G1"), "{g}");
        let puestos = [
            Puesto { lugar: 3, corrector: None, forma: Forma::Mecha { diametro: q(10), angulo: q(118), largo: q(60) } },
            Puesto { lugar: 4, corrector: None, forma: Forma::Interior { radio: mm(4, 10), angulo: q(55), posicion: q(93), barra: q(8), largo: q(50) } },
        ];
        let mut buf = std::vec::Vec::new();
        let mut pieza = barra(&mut buf, q(20), 0);
        let res = pieza.simular(g.as_bytes(), &puestos).unwrap();
        assert_eq!(res.choques, 0, "línea {:?}\n{g}", res.primer_choque);
        let (peor, donde) = desvio(pieza.huecos(), &h, q(-40));
        assert!(peor < mm(1, 100), "lo más lejos del agujero: {peor:?} en {donde:?}\n{g}");
        assert_eq!(pieza.radio_en(q(-10)), Some(q(20)), "afuera no se tocó");
    }
}
