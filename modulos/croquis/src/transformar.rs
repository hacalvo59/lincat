//! Transformaciones de las figuras elegidas: mover, copiar, rotar, espejo y
//! matrices (rectangular y circular).
//!
//! Las restricciones **internas** (las que solo usan figuras y puntos de la
//! selección) acompañan: se copian con las figuras o se transforman con
//! ellas. Las horizontales y verticales dependen de la orientación:
//! - traslación, giros de 0°/180° y espejos sobre un eje horizontal o
//!   vertical las conservan (ajustando el sentido de las cotas H/V);
//! - giros de 90°/270° las intercambian (horizontal ↔ vertical);
//! - cualquier otro giro o espejo las cambia por su equivalente sin
//!   orientación: las líneas horizontales quedan paralelas entre sí (y las
//!   verticales), una horizontal y una vertical quedan perpendiculares, y la
//!   cota H/V de un lado pasa a ser su distancia. Así un rectángulo girado
//!   sigue siendo un rectángulo con sus medidas.

use crate::restriccion::Tipo;
use crate::{Croquis, Forma, Restriccion, MAX_ENTIDADES, MAX_PUNTOS, MAX_RESTRICCIONES};
use core::fmt;
use motor::q64::{Punto2, Q64};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Transformacion {
    Traslacion(Punto2),
    /// Giro antihorario de `angulo` radianes alrededor de `centro`.
    Rotacion { centro: Punto2, angulo: Q64 },
    /// Espejo respecto de la recta que pasa por `a` y `b`.
    Espejo { a: Punto2, b: Punto2 },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorTransformar {
    /// No hay figuras elegidas.
    NadaElegido,
    /// Para mover hay puntos anclados en la selección.
    PuntoFijo,
    /// El eje del espejo tiene largo cero.
    EjeNulo,
    /// No entran las copias.
    SinLugar,
}

impl fmt::Display for ErrorTransformar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErrorTransformar::NadaElegido => "no hay figuras elegidas",
            ErrorTransformar::PuntoFijo => "lo elegido tiene puntos anclados (fijos): no se puede mover",
            ErrorTransformar::EjeNulo => "el eje del espejo tiene que tener dos puntos distintos",
            ErrorTransformar::SinLugar => "no entran tantas copias en el diseño",
        })
    }
}

/// Qué pasa con las horizontales y verticales.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Orientacion {
    /// Se conservan; los signos de las cotas H y V se multiplican por estos.
    Conservar { sh: i8, sv: i8 },
    /// Se intercambian (giro de 90° o 270°): H → V con signo `sh`, V → H con `sv`.
    Intercambiar { sh: i8, sv: i8 },
    /// Se cambian por paralelas, perpendiculares y distancias.
    Convertir,
}

const CASI: Q64 = Q64::de_fraccion(1, 1_000_000); // 1e-6 rad

fn casi_multiplo(a: Q64, de: Q64) -> Option<i64> {
    let k = a.dividir(de)?.redondear();
    ((a - de.mul(Q64::de_entero(k))).abs() <= CASI).then_some(k)
}

impl Transformacion {
    pub fn aplicar(&self, p: Punto2) -> Punto2 {
        match *self {
            Transformacion::Traslacion(d) => p + d,
            Transformacion::Rotacion { centro, angulo } => {
                let (s, c) = angulo.sin_cos();
                let v = p - centro;
                Punto2::new(centro.x + v.x.mul(c) - v.y.mul(s), centro.y + v.x.mul(s) + v.y.mul(c))
            }
            Transformacion::Espejo { a, b } => {
                let u = (b - a).normalizar();
                let v = p - a;
                let k = v.punto(&u);
                Punto2::new(a.x + (u.x.mul(k) + u.x.mul(k)) - v.x, a.y + (u.y.mul(k) + u.y.mul(k)) - v.y)
            }
        }
    }

    fn invierte(&self) -> bool {
        matches!(self, Transformacion::Espejo { .. })
    }

    fn orientacion(&self) -> Orientacion {
        match *self {
            Transformacion::Traslacion(_) => Orientacion::Conservar { sh: 1, sv: 1 },
            Transformacion::Rotacion { angulo, .. } => match casi_multiplo(angulo, Q64::PI_2).map(|k| k.rem_euclid(4)) {
                Some(0) => Orientacion::Conservar { sh: 1, sv: 1 },
                Some(2) => Orientacion::Conservar { sh: -1, sv: -1 },
                // +90°: (x, y) → (−y, x): Δx pasa a ser Δy; Δy pasa a ser −Δx.
                Some(1) => Orientacion::Intercambiar { sh: 1, sv: -1 },
                Some(3) => Orientacion::Intercambiar { sh: -1, sv: 1 },
                _ => Orientacion::Convertir,
            },
            Transformacion::Espejo { a, b } => {
                let d = b - a;
                if d.y.abs() <= Q64::de_fraccion(1, 1_000_000_000) {
                    Orientacion::Conservar { sh: 1, sv: -1 } // eje horizontal: invierte Δy
                } else if d.x.abs() <= Q64::de_fraccion(1, 1_000_000_000) {
                    Orientacion::Conservar { sh: -1, sv: 1 } // eje vertical: invierte Δx
                } else {
                    Orientacion::Convertir
                }
            }
        }
    }
}

const NINGUNO: u16 = u16::MAX;

/// Transforma (`copiar = false`) o copia transformadas (`copiar = true`) las
/// figuras `sel`. Devuelve cuántas figuras quedaron (las copiadas o movidas).
pub fn transformar(c: &mut Croquis, sel: &[u16], t: Transformacion, copiar: bool) -> Result<usize, ErrorTransformar> {
    let mut figuras = [false; MAX_ENTIDADES];
    let mut n_sel = 0;
    for &e in sel {
        if (e as usize) < c.n_entidades && c.entidades[e as usize].viva() && !figuras[e as usize] {
            figuras[e as usize] = true;
            n_sel += 1;
        }
    }
    if n_sel == 0 {
        return Err(ErrorTransformar::NadaElegido);
    }
    if let Transformacion::Espejo { a, b } = t {
        if a == b {
            return Err(ErrorTransformar::EjeNulo);
        }
    }
    // Puntos que usan las figuras elegidas.
    let mut puntos = [false; MAX_PUNTOS];
    let mut n_puntos = 0;
    for e in 0..c.n_entidades as u16 {
        if !figuras[e as usize] {
            continue;
        }
        for p in 0..c.n_puntos as u16 {
            if !puntos[p as usize] && c.entidad_usa_punto(e, p) {
                puntos[p as usize] = true;
                n_puntos += 1;
            }
        }
    }
    // Restricciones internas.
    let mut internas = [false; MAX_RESTRICCIONES];
    let mut n_internas = 0;
    for r in 0..c.n_restricciones {
        let tipo = c.restricciones[r].tipo;
        if tipo == Tipo::Nada {
            continue;
        }
        let pts_ok = tipo.puntos().into_iter().flatten().all(|p| puntos[p as usize]);
        let ents_ok = tipo.entidades().into_iter().flatten().all(|e| figuras[e as usize]);
        if pts_ok && ents_ok {
            internas[r] = true;
            n_internas += 1;
        }
    }
    if copiar {
        if c.n_puntos + n_puntos > MAX_PUNTOS || c.n_entidades + n_sel > MAX_ENTIDADES || c.n_restricciones + 2 * n_internas + 2 > MAX_RESTRICCIONES {
            return Err(ErrorTransformar::SinLugar);
        }
    } else if (0..c.n_puntos).any(|p| puntos[p] && c.puntos[p].fijo) {
        return Err(ErrorTransformar::PuntoFijo);
    }
    // Puntos: copia (con su mapa) o en el lugar.
    let mut mapa_p = [NINGUNO; MAX_PUNTOS];
    for p in 0..c.n_puntos {
        if !puntos[p] {
            continue;
        }
        let q = t.aplicar(c.puntos[p].p);
        if copiar {
            mapa_p[p] = c.agregar_punto(q).ok_or(ErrorTransformar::SinLugar)?;
        } else {
            c.puntos[p].p = q;
            mapa_p[p] = p as u16;
        }
    }
    let giro = match t {
        Transformacion::Rotacion { angulo, .. } => angulo,
        _ => Q64::CERO,
    };
    // Figuras.
    let mut mapa_e = [NINGUNO; MAX_ENTIDADES];
    let n_ent = c.n_entidades;
    for e in 0..n_ent {
        if !figuras[e] {
            continue;
        }
        let ent = c.entidades[e];
        let mp = |p: u16| mapa_p[p as usize];
        let mut forma = match ent.forma {
            Forma::Linea { a, b } => Forma::Linea { a: mp(a), b: mp(b) },
            Forma::Circulo { c: cc, r } => Forma::Circulo { c: mp(cc), r },
            Forma::Arco { c: cc, a, b } => Forma::Arco { c: mp(cc), a: mp(a), b: mp(b) },
            Forma::Punto { p } => Forma::Punto { p: mp(p) },
            Forma::Texto { p, k } => Forma::Texto { p: mp(p), k },
            Forma::Nada => continue,
        };
        // El espejo invierte el sentido de los arcos (antihorario de a a b).
        if t.invierte() {
            if let Forma::Arco { c: cc, a, b } = forma {
                forma = Forma::Arco { c: cc, a: b, b: a };
            }
        }
        let nueva = if copiar {
            let n = match forma {
                Forma::Texto { p, k } => {
                    let tx = c.textos[k as usize];
                    let n = c.agregar_texto(p, tx.como_str(), tx.altura, ent.capa).ok_or(ErrorTransformar::SinLugar)?;
                    if let Some(x) = c.texto_mut(n) {
                        x.angulo = tx.angulo + giro;
                    }
                    n
                }
                _ => {
                    if c.n_entidades >= MAX_ENTIDADES {
                        return Err(ErrorTransformar::SinLugar);
                    }
                    let n = c.n_entidades;
                    c.entidades[n] = ent;
                    c.entidades[n].forma = forma;
                    c.entidades[n].radio_definido = false;
                    c.n_entidades += 1;
                    n as u16
                }
            };
            c.entidades[n as usize].construccion = ent.construccion;
            n
        } else {
            c.entidades[e].forma = forma;
            if let Forma::Texto { .. } = forma {
                if let Some(x) = c.texto_mut(e as u16) {
                    x.angulo = x.angulo + giro;
                }
            }
            e as u16
        };
        mapa_e[e] = nueva;
    }
    // Restricciones internas: copiadas o transformadas.
    let orientacion = t.orientacion();
    let n_restr = c.n_restricciones;
    // Para convertir: las líneas que eran horizontales y verticales.
    let mut horizontales = [NINGUNO; 2];
    let mut verticales = [NINGUNO; 2];
    let linea_de = |c: &Croquis, a: u16, b: u16| -> Option<u16> {
        (0..c.n_entidades as u16).find(|&e| figuras[e as usize] && matches!(c.forma(e), Forma::Linea { a: x, b: y } if (x == a && y == b) || (x == b && y == a)))
    };
    for r in 0..n_restr {
        if !internas[r] {
            continue;
        }
        let Restriccion { tipo, pos } = c.restricciones[r];
        let mut nuevo = tipo;
        nuevo.renumerar(|p| mapa_p[p as usize], |e| mapa_e[e as usize]);
        let invertir = t.invierte();
        let s = |x: i8, k: i8| if k < 0 { -x } else { x };
        nuevo = match (nuevo, orientacion) {
            (Tipo::Horizontal { a, b }, Orientacion::Intercambiar { .. }) => Tipo::Vertical { a, b },
            (Tipo::Vertical { a, b }, Orientacion::Intercambiar { .. }) => Tipo::Horizontal { a, b },
            (Tipo::DistanciaH { a, b, v, signo }, Orientacion::Conservar { sh, .. }) => Tipo::DistanciaH { a, b, v, signo: s(signo, sh) },
            (Tipo::DistanciaV { a, b, v, signo }, Orientacion::Conservar { sv, .. }) => Tipo::DistanciaV { a, b, v, signo: s(signo, sv) },
            (Tipo::DistanciaH { a, b, v, signo }, Orientacion::Intercambiar { sh, .. }) => Tipo::DistanciaV { a, b, v, signo: s(signo, sh) },
            (Tipo::DistanciaV { a, b, v, signo }, Orientacion::Intercambiar { sv, .. }) => Tipo::DistanciaH { a, b, v, signo: s(signo, sv) },
            (Tipo::Horizontal { a, b } | Tipo::Vertical { a, b }, Orientacion::Convertir) => {
                // Se recuerda la línea; las paralelas y perpendiculares van después.
                let original = (0..c.n_puntos as u16).find(|&p| mapa_p[p as usize] == a).zip((0..c.n_puntos as u16).find(|&p| mapa_p[p as usize] == b));
                if let Some(l) = original.and_then(|(oa, ob)| linea_de(c, oa, ob)) {
                    let grupo = if matches!(tipo, Tipo::Horizontal { .. }) { &mut horizontales } else { &mut verticales };
                    if grupo[0] == NINGUNO {
                        grupo[0] = mapa_e[l as usize];
                    } else {
                        grupo[1] = mapa_e[l as usize];
                        // Paralela a la primera del grupo.
                        let primera = grupo[0];
                        nuevo = Tipo::Paralelo { e1: primera, e2: mapa_e[l as usize] };
                        agregar_o_cambiar(c, r, copiar, nuevo, t.aplicar(pos));
                        continue;
                    }
                }
                Tipo::Nada
            }
            (Tipo::DistanciaH { a, b, v, .. } | Tipo::DistanciaV { a, b, v, .. }, Orientacion::Convertir) => {
                // La cota de un lado: su distancia. Otras no tienen equivalente.
                let original = (0..c.n_puntos as u16).find(|&p| mapa_p[p as usize] == a).zip((0..c.n_puntos as u16).find(|&p| mapa_p[p as usize] == b));
                if original.and_then(|(oa, ob)| linea_de(c, oa, ob)).is_some() {
                    Tipo::Distancia { a, b, v }
                } else {
                    Tipo::Nada
                }
            }
            (Tipo::Angulo { e1, e2, v }, _) if invertir => Tipo::Angulo { e1, e2, v: -v },
            (Tipo::DistanciaPuntoLinea { p, e, v, signo }, _) if invertir => Tipo::DistanciaPuntoLinea { p, e, v, signo: -signo },
            (Tipo::Tangente { e1, e2, signo }, _) if invertir && signo.abs() == 1 => Tipo::Tangente { e1, e2, signo: -signo },
            (x, _) => x,
        };
        agregar_o_cambiar(c, r, copiar, nuevo, t.aplicar(pos));
    }
    // Una horizontal y una vertical: perpendiculares.
    if orientacion == Orientacion::Convertir && horizontales[0] != NINGUNO && verticales[0] != NINGUNO {
        c.agregar_restriccion(Tipo::Perpendicular { e1: horizontales[0], e2: verticales[0] }, Punto2::ORIGEN);
    }
    // Una sola línea vertical u horizontal no deja nada: queda libre de girar.
    let _ = (horizontales[1], verticales[1]);
    c.estado = crate::Estado::Nuevo;
    Ok(n_sel)
}

/// Copia: agrega la restricción; mover: reemplaza la `r` (o la borra si es Nada).
fn agregar_o_cambiar(c: &mut Croquis, r: usize, copiar: bool, tipo: Tipo, pos: Punto2) {
    if copiar {
        if tipo != Tipo::Nada {
            c.agregar_restriccion(tipo, pos);
        }
    } else {
        c.restricciones[r] = Restriccion { tipo, pos };
    }
}

/// Matriz rectangular: copias de `sel` en `columnas` × `filas` (contando el
/// original), separadas `dx` y `dy`. Devuelve cuántas copias hizo.
pub fn matriz_rectangular(c: &mut Croquis, sel: &[u16], columnas: u32, filas: u32, dx: Q64, dy: Q64) -> Result<usize, ErrorTransformar> {
    let mut n = 0;
    for j in 0..filas.max(1) {
        for i in 0..columnas.max(1) {
            if i == 0 && j == 0 {
                continue;
            }
            let d = Punto2::new(dx.mul(Q64::de_entero(i as i64)), dy.mul(Q64::de_entero(j as i64)));
            transformar(c, sel, Transformacion::Traslacion(d), true)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Matriz circular: `cantidad` elementos (contando el original) alrededor de
/// `centro`, repartidos en `angulo_total` (2π = vuelta entera, sin repetir el
/// último sobre el primero). Devuelve cuántas copias hizo.
pub fn matriz_circular(c: &mut Croquis, sel: &[u16], centro: Punto2, cantidad: u32, angulo_total: Q64) -> Result<usize, ErrorTransformar> {
    if cantidad < 2 {
        return Ok(0);
    }
    let vuelta = (angulo_total.abs() - Q64::TAU).abs() <= CASI;
    let divisor = if vuelta { cantidad } else { cantidad - 1 };
    let paso = angulo_total.dividir(Q64::de_entero(divisor as i64)).unwrap_or(Q64::CERO);
    for k in 1..cantidad {
        let angulo = paso.mul(Q64::de_entero(k as i64));
        transformar(c, sel, Transformacion::Rotacion { centro, angulo }, true)?;
    }
    Ok(cantidad as usize - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::{croquis, nuevo, pt, q};
    use crate::solver::{Resolutor, Resultado};
    use crate::Estado;

    fn cerca(a: Punto2, b: Punto2) -> bool {
        a.distancia(&b) < Q64::de_fraccion(1, 1000)
    }

    /// Rectángulo 40×20 desde (10, 10), con H/V y cotas H/V (sin anclar).
    fn rectangulo(c: &mut Croquis) -> [u16; 4] {
        let p = [c.agregar_punto(pt(10, 10)).unwrap(), c.agregar_punto(pt(50, 10)).unwrap(), c.agregar_punto(pt(50, 30)).unwrap(), c.agregar_punto(pt(10, 30)).unwrap()];
        let mut l = [0u16; 4];
        for i in 0..4 {
            l[i] = c.agregar_linea(p[i], p[(i + 1) % 4], 0).unwrap();
        }
        c.agregar_restriccion(Tipo::Horizontal { a: p[0], b: p[1] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Horizontal { a: p[3], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[1], b: p[2] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::Vertical { a: p[0], b: p[3] }, Punto2::ORIGEN);
        c.agregar_restriccion(Tipo::DistanciaH { a: p[0], b: p[1], v: q(40), signo: 1 }, pt(30, 5));
        c.agregar_restriccion(Tipo::DistanciaV { a: p[0], b: p[3], v: q(20), signo: 1 }, pt(5, 20));
        l
    }

    fn lados(c: &Croquis, desde: u16) -> [Q64; 4] {
        core::array::from_fn(|i| {
            let (a, b) = c.extremos(desde + i as u16).unwrap();
            c.p(a).distancia(&c.p(b))
        })
    }

    #[test]
    fn mover_y_copiar_conservan_las_restricciones() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let l = rectangulo(c);
        assert_eq!(transformar(c, &l, Transformacion::Traslacion(pt(5, -5)), false), Ok(4));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.p(c.extremos(l[0]).unwrap().0), pt(15, 5)));
        let antes = c.vivas_restricciones().count();
        assert_eq!(transformar(c, &l, Transformacion::Traslacion(pt(60, 0)), true), Ok(4));
        assert_eq!(c.vivas_restricciones().count(), 2 * antes, "las internas se copiaron");
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(cerca(c.p(c.extremos(4).unwrap().0), pt(75, 5)));
        // La copia es independiente: cambiar su ancho no toca al original.
        let cota = c.vivas_restricciones().filter(|&i| matches!(c.restricciones[i as usize].tipo, Tipo::DistanciaH { .. })).last().unwrap();
        c.restricciones[cota as usize].tipo.fijar_valor(q(70));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!((lados(c, 0)[0] - q(40)).abs() < Q64::de_fraccion(1, 1000));
        assert!((lados(c, 4)[0] - q(70)).abs() < Q64::de_fraccion(1, 1000));
    }

    #[test]
    fn girar_un_rectangulo_lo_deja_rectangulo() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let l = rectangulo(c);
        let giro = Q64::PI.dividir(Q64::de_entero(6)).unwrap(); // 30°
        assert_eq!(transformar(c, &l, Transformacion::Rotacion { centro: pt(10, 10), angulo: giro }, false), Ok(4));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        assert!(!c.vivas_restricciones().any(|i| matches!(c.restricciones[i as usize].tipo, Tipo::Horizontal { .. } | Tipo::Vertical { .. })));
        let la = lados(c, 0);
        assert!((la[0] - q(40)).abs() < Q64::de_fraccion(1, 1000) && (la[1] - q(20)).abs() < Q64::de_fraccion(1, 1000), "{la:?}");
        // Sigue girado 30° y con ángulos rectos.
        let (a, b) = c.extremos(l[0]).unwrap();
        let d = c.p(b) - c.p(a);
        assert!((d.angulo() - giro).abs() < Q64::de_fraccion(1, 10_000));
        let (a2, b2) = c.extremos(l[1]).unwrap();
        assert!(d.normalizar().punto(&(c.p(b2) - c.p(a2))).abs() < Q64::de_fraccion(1, 1000));
        // Cambiar el ancho lo estira sin deformarlo.
        let cota = c.vivas_restricciones().find(|&i| matches!(c.restricciones[i as usize].tipo, Tipo::Distancia { v, .. } if v == q(40))).unwrap();
        c.restricciones[cota as usize].tipo.fijar_valor(q(60));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let la = lados(c, 0);
        assert!((la[0] - q(60)).abs() < Q64::de_fraccion(1, 1000) && (la[2] - q(60)).abs() < Q64::de_fraccion(1, 1000), "{la:?}");
        // 90°: H y V se intercambian.
        let c2 = croquis();
        let l2 = rectangulo(c2);
        transformar(c2, &l2, Transformacion::Rotacion { centro: pt(10, 10), angulo: Q64::PI_2 }, false).unwrap();
        assert_eq!(r.resolver(c2), Resultado::Resuelto);
        let (a, b) = c2.extremos(l2[0]).unwrap();
        assert!(cerca(c2.p(a), pt(10, 10)) && cerca(c2.p(b), pt(10, 50)), "{:?} {:?}", c2.p(a), c2.p(b));
        assert!(c2.vivas_restricciones().any(|i| matches!(c2.restricciones[i as usize].tipo, Tipo::Vertical { .. })));
    }

    #[test]
    fn espejo_invierte_arcos_y_conserva() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let cc = c.agregar_punto(pt(20, 0)).unwrap();
        let a = c.agregar_punto(pt(30, 0)).unwrap();
        let b = c.agregar_punto(pt(20, 10)).unwrap();
        let arco = c.agregar_arco(cc, a, b, 0).unwrap(); // cuarto de vuelta, arriba a la derecha
        c.agregar_restriccion(Tipo::Radio { e: arco, v: q(10) }, pt(25, 5));
        // Espejo sobre el eje Y (vertical por x = 0): la copia queda arriba a la izquierda.
        assert_eq!(transformar(c, &[arco], Transformacion::Espejo { a: pt(0, 0), b: pt(0, 1) }, true), Ok(1));
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let copia = 1;
        let (ini, barrido) = c.angulos_arco(copia).unwrap();
        assert!((barrido - Q64::PI_2).abs() < Q64::de_fraccion(1, 10_000), "sigue siendo un cuarto: {barrido:?}");
        let (ea, eb) = c.extremos(copia).unwrap();
        assert!(cerca(c.p(ea), pt(-20, 10)) && cerca(c.p(eb), pt(-30, 0)), "{:?} {:?} {ini:?}", c.p(ea), c.p(eb));
        assert!((c.radio(copia) - q(10)).abs() < Q64::de_fraccion(1, 1000));
        assert_eq!(transformar(c, &[arco], Transformacion::Espejo { a: pt(1, 1), b: pt(1, 1) }, true), Err(ErrorTransformar::EjeNulo));
    }

    #[test]
    fn matrices_rectangular_y_circular() {
        let c = croquis();
        let r = nuevo::<Resolutor>();
        let cc = c.agregar_punto(pt(10, 0)).unwrap();
        let k = c.agregar_circulo(cc, q(2), 0).unwrap();
        c.agregar_restriccion(Tipo::Diametro { e: k, v: q(4) }, pt(12, 2));
        // 4 × 3 agujeros cada 15 × 10.
        assert_eq!(matriz_rectangular(c, &[k], 4, 3, q(15), q(10)), Ok(11));
        assert_eq!(c.vivos_entidades().count(), 12);
        assert_eq!(r.resolver(c), Resultado::Resuelto);
        let ultimo = c.vivos_entidades().last().unwrap();
        assert!(cerca(c.p(c.centro(ultimo).unwrap()), pt(55, 20)));
        assert_eq!(c.vivas_restricciones().count(), 12, "cada copia con su diámetro");
        // Circular: 6 alrededor del origen, vuelta entera.
        let c2 = croquis();
        let cc = c2.agregar_punto(pt(30, 0)).unwrap();
        let k = c2.agregar_circulo(cc, q(3), 0).unwrap();
        assert_eq!(matriz_circular(c2, &[k], pt(0, 0), 6, Q64::TAU), Ok(5));
        let centros: [Punto2; 6] = core::array::from_fn(|i| c2.p(c2.centro(i as u16).unwrap()));
        assert!(cerca(centros[1], Punto2::new(q(15), Q64::de_entero(30).mul(Q64::de_entero(3).raiz()).mul(Q64::MEDIO))), "{:?}", centros[1]);
        assert!(cerca(centros[3], pt(-30, 0)));
        // Abanico de 90° con 3: 0°, 45°, 90°.
        let c3 = croquis();
        let cc = c3.agregar_punto(pt(20, 0)).unwrap();
        let k = c3.agregar_circulo(cc, q(1), 0).unwrap();
        matriz_circular(c3, &[k], pt(0, 0), 3, Q64::PI_2).unwrap();
        assert!(cerca(c3.p(c3.centro(2).unwrap()), pt(0, 20)));
        let _ = Estado::Nuevo;
    }

    #[test]
    fn mover_lo_anclado_no_se_puede() {
        let c = croquis();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(10, 0)).unwrap();
        let l = c.agregar_linea(a, b, 0).unwrap();
        c.puntos[a as usize].fijo = true;
        assert_eq!(transformar(c, &[l], Transformacion::Traslacion(pt(1, 1)), false), Err(ErrorTransformar::PuntoFijo));
        assert_eq!(c.p(b), pt(10, 0));
        assert_eq!(transformar(c, &[l], Transformacion::Traslacion(pt(1, 1)), true), Ok(1), "copiar sí");
        assert_eq!(transformar(c, &[], Transformacion::Traslacion(pt(1, 1)), true), Err(ErrorTransformar::NadaElegido));
    }
}
