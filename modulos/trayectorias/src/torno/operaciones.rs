//! Las operaciones del torno. Son solo dos movimientos: **longitudinal** (por el eje, Z) y
//! **transversal** (en el radio, X); el perfil se sigue combinando los dos.
//!
//! - **Refrentar:** la cara del frente, en pasadas transversales hasta el eje.
//! - **Desbastar:** en pasadas longitudinales, bajando el radio de a un paso, hasta el perfil
//!   corrido por el sobremetal; al final, una pasada que sigue ese perfil (saca los escalones).
//! - **Acabar:** sigue el perfil de la pieza; el radio de la punta lo compensa el control (G42).
//! - **Ranurar:** entradas transversales con la cuchilla, de a menos que su ancho.
//! - **Tronzar:** una entrada transversal hasta el eje: separa la pieza del bruto.
//!
//! El bruto es una barra: su radio, y lo que sobra adelante de la cara (`sobre_frente`).

use super::escritura::{corte, rapido, rapido_x, rapido_z, tramo, CorteTorno};
use super::perfil::{PerfilPieza, MAX_TRAMOS};
use crate::generador::{ErrorGenerar, Escritor};
use motor::q64::{Punto2, Q64};

/// Lo que se toma por igual (mm).
const TOL: Q64 = Q64::de_fraccion(1, 1_000_000);
/// Pasadas de una operación, como mucho.
const MAX_PASADAS: i64 = 4096;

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
        rapido(w, desde);
        corte(w, desde, Punto2::new(z, centro), c.avance)?;
        rapido_z(w, z + c.despeje);
        rapido_x(w, afuera);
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

/// Desbasta por fuera, longitudinal: el radio baja de a no más de `paso` desde el del bruto
/// hasta el sobremetal (`sobre_x` en el radio, `sobre_z` por el eje). Cada pasada corta donde
/// la pieza, corrida `sobre_x` hacia afuera y `sobre_z` hacia los dos lados del eje, queda más
/// abajo (lo más alto de las dos corridas: corrida hacia un solo lado, la pared de una garganta
/// que mira al plato se metería en la pieza), y entre tramos sale afuera del bruto. Al final
/// sigue la pieza corrida solo hacia afuera (nunca se mete en ella; en las caras el sobremetal
/// de Z lo dejaron las pasadas). Devuelve las pasadas.
pub fn desbastar<F: FnMut(&[u8])>(b: &Bruto, perfil: &PerfilPieza, sobre_x: Q64, sobre_z: Q64, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    perfil.validar().map_err(|_| ErrorGenerar::Parametro("el perfil de la pieza no tiene tramos"))?;
    if sobre_x < Q64::CERO || sobre_z < Q64::CERO {
        return Err(ErrorGenerar::Parametro("el sobremetal no puede ser negativo"));
    }
    let r_bruto = b.radio();
    if perfil.radios().1 > r_bruto + TOL {
        return Err(ErrorGenerar::Parametro("la pieza no entra en el bruto"));
    }
    let corridos = [perfil.corrido(sobre_z, sobre_x), perfil.corrido(-sobre_z, sobre_x)];
    // Lo más alto de las dos nunca baja de lo más bajo de cada una.
    let piso = corridos[0].radios().0.max(corridos[1].radios().0);
    let afuera = r_bruto + c.despeje;
    let frente = corridos[0].inicio().x;
    // Detrás del final de la pieza la barra no se toca (ahí se tronza).
    let fin = perfil.fin().x;
    w.comentario("DESBASTE LONGITUDINAL");
    rapido_x(w, afuera);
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
                rapido_x(w, arriba);
                let entrada = Punto2::new(z0, r);
                let res = (if arriba > r { corte(w, Punto2::new(z0, arriba), entrada, c.avance) } else { Ok(()) })
                    .and_then(|_| corte(w, entrada, Punto2::new(z1, r), c.avance))
                    .and_then(|_| corte(w, Punto2::new(z1, r), Punto2::new(z1, r + c.despeje), c.avance));
                if let Err(e) = res {
                    error = Some(e);
                }
                rapido_x(w, afuera);
                pasadas += 1;
            });
            if let Some(e) = error {
                return Err(e);
            }
        }
    }
    // La pasada que sigue la pieza corrida hacia afuera.
    seguir(&perfil.corrido(Q64::CERO, sobre_x), r_bruto, c, w)?;
    Ok(pasadas + 1)
}

/// Sigue el perfil de punta a punta: entra desde adelante de la cara y sale afuera del bruto.
fn seguir<F: FnMut(&[u8])>(p: &PerfilPieza, r_bruto: Q64, c: &CorteTorno, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let inicio = p.inicio();
    let afuera = r_bruto + c.despeje;
    rapido_z(w, inicio.x + c.despeje);
    rapido_x(w, inicio.y);
    let mut punta = Punto2::new(inicio.x + c.despeje, inicio.y);
    corte(w, punta, inicio, c.avance)?;
    punta = inicio;
    for (_, hasta, f) in p.con_puntas() {
        punta = tramo(w, punta, hasta, f, c.avance)?;
    }
    corte(w, punta, Punto2::new(punta.x, punta.y + c.despeje), c.avance)?;
    rapido_x(w, afuera);
    Ok(())
}

/// Acaba el perfil de la pieza. El control corre la punta por su radio (G42, lo apaga G40):
/// el programa lleva el perfil tal cual, que es lo que se quiere.
pub fn acabar<F: FnMut(&[u8])>(b: &Bruto, perfil: &PerfilPieza, c: &CorteTorno, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    c.validar()?;
    perfil.validar().map_err(|_| ErrorGenerar::Parametro("el perfil de la pieza no tiene tramos"))?;
    if perfil.radios().1 > b.radio() + TOL {
        return Err(ErrorGenerar::Parametro("la pieza no entra en el bruto"));
    }
    w.comentario("ACABADO - EL CONTROL COMPENSA EL RADIO DE LA PUNTA");
    let inicio = perfil.inicio();
    let afuera = b.radio() + c.despeje;
    rapido_x(w, afuera);
    rapido_z(w, inicio.x + c.despeje);
    rapido_x(w, inicio.y);
    w.antes("G42");
    corte(w, Punto2::new(inicio.x + c.despeje, inicio.y), inicio, c.avance)?;
    let mut punta = inicio;
    for (_, hasta, f) in perfil.con_puntas() {
        punta = tramo(w, punta, hasta, f, c.avance)?;
    }
    corte(w, punta, Punto2::new(punta.x, punta.y + c.despeje), c.avance)?;
    w.texto("G40").fin();
    rapido_x(w, afuera);
    Ok(())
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
        corte(w, Punto2::new(z, r), Punto2::new(z, sig), c.avance)?;
        r = sig;
        if r > r_fondo + TOL {
            rapido_x(w, r + alivio);
            // Vuelve a donde quedó, en rápido hasta cerca y cortando lo que alivió.
            corte(w, Punto2::new(z, r + alivio), Punto2::new(z, r), c.avance)?;
        }
    }
    rapido_x(w, r_arriba);
    Ok(())
}

/// Ranura de `ancho` por el eje, desde `z` hacia el plato, de `r_superficie` a `r_fondo`. La
/// cuchilla se toma por su filo del lado del frente: ocupa de `z` a `z − ancho de la cuchilla`.
/// Entra de a no más de 0,8 del ancho de la cuchilla, la última justo en el borde del plato.
pub fn ranurar<F: FnMut(&[u8])>(z: Q64, ancho: Q64, r_superficie: Q64, r_fondo: Q64, picoteo: Option<Q64>, c: &CorteTorno, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    c.validar()?;
    let cuchilla = c.herramienta.ancho;
    if cuchilla <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("para ranurar hace falta el ancho de la cuchilla"));
    }
    if ancho + TOL < cuchilla {
        return Err(ErrorGenerar::Parametro("la ranura es más angosta que la cuchilla"));
    }
    if r_fondo < Q64::CERO || r_fondo >= r_superficie {
        return Err(ErrorGenerar::Parametro("el fondo de la ranura tiene que quedar entre el eje y la superficie"));
    }
    w.comentario("RANURADO");
    let recorrido = (ancho - cuchilla).max(Q64::CERO);
    let n = if recorrido > TOL { partes(recorrido, cuchilla.mul(Q64::de_fraccion(4, 5)))? } else { 0 };
    let arriba = r_superficie + c.despeje;
    rapido_x(w, arriba);
    for k in 0..=n {
        let zk = if n == 0 { z } else { z - parte(recorrido, k, n) };
        entrar(zk, arriba, r_fondo, picoteo, c, w)?;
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
    rapido_x(w, r_superficie + c.despeje);
    entrar(z, r_superficie + c.despeje, -c.herramienta.radio_punta, picoteo, c, w)
}

#[cfg(test)]
mod tests {
    use super::super::escritura::{HerramientaTorno, Velocidad};
    use super::*;
    use crate::generador::escritor;
    extern crate std;
    use std::string::String;

    fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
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
        let b = Bruto { diametro: q(40), sobre_frente: Q64::CERO };
        let mut n = 0;
        let g = texto(|w| n = desbastar(&b, &escalonado(), Q64::CERO, Q64::CERO, &corte_de(Q64::de_fraccion(5, 2), Q64::CERO), w).unwrap());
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
        let b = Bruto { diametro: q(40), sobre_frente: Q64::CERO };
        let g = texto(|w| {
            desbastar(&b, &escalonado(), Q64::MEDIO, Q64::MEDIO, &corte_de(q(10), Q64::CERO), w).unwrap();
        });
        assert!(g.contains("G1 X17 Z-19.5"), "{g}");
        assert!(!g.contains("X16 "), "{g}");
        let chica = Bruto { diametro: q(20), sobre_frente: Q64::CERO };
        assert!(texto(|w| assert!(desbastar(&chica, &escalonado(), Q64::CERO, Q64::CERO, &corte_de(q(1), Q64::CERO), w).is_err())).is_empty());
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
        let b = Bruto { diametro: q(30), sobre_frente: Q64::CERO };
        let g = texto(|w| {
            desbastar(&b, &p, Q64::CERO, Q64::CERO, &corte_de(q(5), Q64::CERO), w).unwrap();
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
        let b = Bruto { diametro: q(24), sobre_frente: Q64::CERO };
        let g = texto(|w| acabar(&b, &p, &corte_de(q(1), Q64::CERO), w).unwrap());
        assert!(g.contains("G42 G1 X0 Z0 F0.2\nG1 X16 Z0\nG3 X20 Z-2 I0 K-2\nG1 X20 Z-20\nG2 X20 Z-26 I4 K-3\n"), "{g}");
        assert!(g.contains("G1 X22 Z-30\nG40\nG0 X26\n"), "{g}");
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

    /// De punta a punta: refrentar, desbastar, acabar y tronzar un eje con canto redondeado,
    /// escalón y garganta. La barra simulada queda como el perfil en cada muestra, sin que
    /// ningún rápido toque material.
    #[test]
    fn la_pieza_simulada_es_el_perfil() {
        use super::super::escritura::{encabezado, herramienta, pie};
        use codigo_g::torno::PiezaTorno;
        let mut p = PerfilPieza::nuevo(q(0));
        p.recta(q(0), q(8)).unwrap();
        p.arco(q(-2), q(10), q(2), true).unwrap();
        p.recta(q(-20), q(10)).unwrap();
        p.recta(q(-20), q(15)).unwrap();
        p.recta(q(-30), q(15)).unwrap();
        p.arco(q(-36), q(15), q(5), false).unwrap();
        p.recta(q(-50), q(15)).unwrap();
        let b = Bruto { diametro: q(40), sobre_frente: q(2) };
        let cilindrar = corte_de(Q64::de_fraccion(3, 2), Q64::CERO);
        let mut tronzar_con = corte_de(q(1), q(3));
        tronzar_con.herramienta.numero = 2;
        let g = texto(|w| {
            encabezado(w, 1);
            herramienta(w, &cilindrar);
            refrentar(&b, &cilindrar, w).unwrap();
            desbastar(&b, &p, Q64::de_fraccion(3, 10), Q64::de_fraccion(1, 10), &cilindrar, w).unwrap();
            acabar(&b, &p, &cilindrar, w).unwrap();
            herramienta(w, &tronzar_con);
            tronzar(q(-50), &b, Some(q(2)), &tronzar_con, w).unwrap();
            pie(w, Punto2::new(q(50), q(50)));
        });
        let paso = Q64::de_fraccion(1, 20);
        let mut buf = std::vec![Q64::CERO; PiezaTorno::muestras(q(2), q(-60), paso)];
        let mut pieza = PiezaTorno::nueva(&mut buf, q(20), q(2), paso);
        // Hasta antes de tronzar: la pieza en la barra.
        let antes = &g[..g.find("T0201").unwrap()];
        let res = pieza.simular(antes.as_bytes(), &[(2, q(3))]).unwrap();
        assert_eq!(res.choques, 0, "línea {:?}\n{g}", res.primer_choque);
        let mut peor = Q64::CERO;
        for (z, r) in pieza.radios() {
            if z > Q64::CERO {
                assert_eq!(r, Q64::CERO, "adelante de la cara, nada (z {z:?})");
            } else if z >= q(-50) - Q64::de_fraccion(1, 1000) {
                // En una cara vertical el perfil tiene dos radios: vale el de cualquier lado.
                let casi = Q64::de_fraccion(1, 1000);
                let d = [z + casi, z.max(q(-50)), z - casi]
                    .iter()
                    .map(|zz| (r - p.radio_en(*zz).unwrap_or(Q64::CERO)).abs())
                    .min()
                    .unwrap();
                peor = peor.max(d);
            } else {
                assert_eq!(r, q(20), "la barra entera detrás de la pieza (z {z:?})");
            }
        }
        assert!(peor < Q64::de_fraccion(1, 100), "lo más lejos del perfil: {peor:?}");
        // Tronzar: la pieza se cae y queda la barra, con la cara del corte en -53.
        let res = pieza.simular(g[antes.len()..].as_bytes(), &[(2, q(3))]).unwrap();
        assert_eq!(res.choques, 0, "{g}");
        for (z, r) in pieza.radios() {
            assert_eq!(r, if z >= q(-53) - Q64::de_fraccion(1, 1000) { Q64::CERO } else { q(20) }, "z {z:?}");
        }
    }
}
