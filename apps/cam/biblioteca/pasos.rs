//! **El post de los pasos:** los pasos que deja el procedimiento (`procedimiento`), escritos en
//! código G con el escritor de LINCAT. No decide ni calcula: traduce cada paso a su renglón.
//!
//! Cada paso ocupa 8 lugares: qué es, x, y, z, dos lugares más (`a`, `b`) que dicen lo suyo según
//! el paso, el avance (`f`; 0, el de siempre) y si el paso escribe la Z (en la recta y los arcos). x, y y z son medidas en Q64 (mm; z es la cota, no la profundidad): salen exactas del
//! procedimiento y solo se redondean al escribirse.

use crate::generador::Escritor;
use motor::q64::Q64;

/// Qué es cada paso.
/// En rápido a (x, y), a la altura donde esté: subir antes es otro paso (el post no decide).
pub const RAPIDO: i128 = 0;
/// En corte a (x, y, z). En el mismo (x, y), solo cambia z: con el avance de bajada.
pub const RECTA: i128 = 1;
/// Un arco hasta (x, y) (y z, si la escribe), con el centro a (`a`, `b`) del punto donde empieza
/// (I, J, en Q64): G2 en sentido horario, G3 antihorario.
pub const HORARIO: i128 = 2;
pub const ANTIHORARIO: i128 = 3;
/// En rápido hasta la cota z, en el mismo lugar.
pub const ARRIMA: i128 = 7;
/// En rápido al retiro, en el mismo lugar.
pub const RETIRA: i128 = 8;
/// Una espera de `a` segundos (Q64), G4.
pub const ESPERA: i128 = 9;
/// El husillo: M y el número `a` (3 a la derecha, 4 al revés, 5 parado).
pub const HUSILLO: i128 = 10;
/// En rápido a (x, y) sin subir antes (de agujero en agujero por el plano R, G99).
pub const TRASLADA: i128 = 11;
/// El ciclo fijo que sigue: z es el id del ciclo en la tabla de LINCAT (la palabra G sale de
/// ahí), `a` es 1 si vuelve al plano R (G99) y 0 si al nivel inicial (G98), `b` la letra del
/// tercer valor (Q, P o 0 si no lleva). No escribe nada.
pub const MODO: i128 = 13;
/// El ciclo fijo entero en (x, y): fondo z, plano R en `a`, y el tercer valor en `b`.
pub const FIJO: i128 = 14;
/// Otro agujero del mismo ciclo fijo: solo X Y.
pub const AGUJERO: i128 = 15;
/// Fin del ciclo fijo (G80).
pub const FIN_FIJO: i128 = 16;
/// En corte a (x, y) (y z, si la escribe).
pub const LINEA: i128 = 17;
/// En rápido hasta la cota `a` (Q64), en el mismo lugar: una cota que no se corre con la lista
/// (el plano de avance).
pub const SUBE: i128 = 18;
/// En corte hasta la cota z, en el mismo lugar (G1 Z).
pub const ZETA: i128 = 19;
/// El código de compensación al principio del renglón que sigue: `a` = 41 o 42 (con `D` = `b`)
/// o 40.
pub const CODIGO: i128 = 20;
/// Lugares de cada paso.
pub const PASO: usize = 8;

/// El retiro y los avances.
#[derive(Clone, Copy, Debug)]
pub struct Corte {
    pub seguro: Q64,
    pub avance: Q64,
    pub avance_z: Q64,
}

/// Lo que puede salir mal: un paso que no se conoce, o un ciclo fijo mal dicho (en ese paso).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Falla {
    PasoDesconocido(usize),
    PasosIncompletos,
    CicloDesconocido(usize),
}

/// Lo que el post recuerda de un renglón al otro: dónde está la herramienta (x, y, z) y el ciclo
/// fijo dicho. Un programa escrito en varias tandas sigue con el mismo.
#[derive(Clone, Copy, Debug)]
pub struct Estado {
    px: Option<Q64>,
    py: Option<Q64>,
    pz: Option<Q64>,
    ciclo: Option<(&'static str, bool, u8)>,
}

impl Estado {
    /// Al empezar: sin lugar conocido y sin ciclo.
    pub const NUEVO: Estado = Estado { px: None, py: None, pz: None, ciclo: None };
}

/// Escribe los movimientos de `pasos`, siguiendo desde `e`.
pub fn escribir<F: FnMut(&[u8])>(w: &mut Escritor<F>, pasos: &[i128], c: &Corte, e: &mut Estado) -> Result<(), Falla> {
    if pasos.len() % PASO != 0 {
        return Err(Falla::PasosIncompletos);
    }
    let Estado { mut px, mut py, mut pz, mut ciclo } = *e;
    let r = escribir_desde(w, pasos, c, &mut px, &mut py, &mut pz, &mut ciclo);
    *e = Estado { px, py, pz, ciclo };
    r
}

#[allow(clippy::too_many_arguments)]
fn escribir_desde<F: FnMut(&[u8])>(
    w: &mut Escritor<F>,
    pasos: &[i128],
    c: &Corte,
    px: &mut Option<Q64>,
    py: &mut Option<Q64>,
    pz: &mut Option<Q64>,
    ciclo: &mut Option<(&'static str, bool, u8)>,
) -> Result<(), Falla> {
    for (n, p) in pasos.chunks(PASO).enumerate() {
        let (que, x, y, z, a, b) = (p[0], Q64(p[1]), Q64(p[2]), Q64(p[3]), p[4], p[5]);
        let (f, con_z) = (if p[6] == 0 { c.avance } else { Q64(p[6]) }, p[7] != 0);
        match que {
            RAPIDO | TRASLADA => {
                w.texto("G0").palabra('X', x).palabra('Y', y).fin();
                (*px, *py, *pz) = (Some(x), Some(y), None);
            }
            ARRIMA => {
                w.texto("G0").palabra('Z', z).fin();
                *pz = Some(z);
            }
            SUBE => {
                w.texto("G0").palabra('Z', Q64(a)).fin();
                *pz = Some(Q64(a));
            }
            LINEA | HORARIO | ANTIHORARIO => {
                w.texto(match que {
                    LINEA => "G1",
                    HORARIO => "G2",
                    _ => "G3",
                })
                .palabra('X', x)
                .palabra('Y', y);
                if con_z {
                    w.palabra('Z', z);
                    *pz = Some(z);
                }
                if que != LINEA {
                    w.palabra('I', Q64(a)).palabra('J', Q64(b));
                }
                w.avance(f).fin();
                (*px, *py) = (Some(x), Some(y));
            }
            ZETA => {
                w.texto("G1").palabra('Z', z).avance(f).fin();
                *pz = Some(z);
            }
            RETIRA => {
                w.texto("G0").palabra('Z', c.seguro).fin();
                // Arriba de todo: la próxima bajada en el lugar es bajada, aunque vaya al mismo z.
                *pz = None;
            }
            RECTA => {
                let en_el_lugar = *px == Some(x) && *py == Some(y);
                w.texto("G1");
                if !en_el_lugar {
                    w.palabra('X', x).palabra('Y', y);
                }
                w.palabra('Z', z);
                w.avance(if en_el_lugar && *pz != Some(z) { c.avance_z } else { c.avance });
                w.fin();
                (*px, *py, *pz) = (Some(x), Some(y), Some(z));
            }
            ESPERA => w.texto("G4").palabra('P', Q64(a)).fin(),
            HUSILLO => {
                let m = u32::try_from(a).map_err(|_| Falla::PasoDesconocido(n))?;
                w.texto("M").palabra_sin_espacio(m).fin();
            }
            MODO => {
                let id = u8::try_from(z.0).map_err(|_| Falla::CicloDesconocido(n))?;
                let g = tabla::de(id).filter(|d| d.gcode.starts_with('G')).ok_or(Falla::CicloDesconocido(n))?.gcode;
                let letra = u8::try_from(b).ok().filter(|l| matches!(l, 0 | b'Q' | b'P')).ok_or(Falla::CicloDesconocido(n))?;
                *ciclo = Some((g, a == 1, letra));
            }
            FIJO => {
                let (g, g99, letra) = ciclo.ok_or(Falla::CicloDesconocido(n))?;
                w.texto("G0").palabra('X', x).palabra('Y', y).fin();
                w.texto(if g99 { "G99 " } else { "G98 " }).texto(g).palabra('Z', z).palabra('R', Q64(a));
                if letra != 0 {
                    w.palabra(letra as char, Q64(b));
                }
                w.avance(c.avance_z).fin();
                (*px, *py, *pz) = (Some(x), Some(y), None);
            }
            AGUJERO => {
                ciclo.ok_or(Falla::CicloDesconocido(n))?;
                w.texto("").palabra('X', x).palabra('Y', y).fin();
                (*px, *py) = (Some(x), Some(y));
            }
            CODIGO => {
                // «G41 D…», «G42 D…» o «G40», armado sin memoria de más.
                let mut t = [0u8; 16];
                t[..3].copy_from_slice(match a {
                    41 => b"G41",
                    42 => b"G42",
                    40 => b"G40",
                    _ => return Err(Falla::PasoDesconocido(n)),
                });
                let mut largo = 3;
                if a != 40 {
                    let mut d = u32::try_from(b).map_err(|_| Falla::PasoDesconocido(n))?;
                    let mut cifras = [0u8; 10];
                    let mut k = cifras.len();
                    loop {
                        k -= 1;
                        cifras[k] = b'0' + (d % 10) as u8;
                        d /= 10;
                        if d == 0 {
                            break;
                        }
                    }
                    t[3..5].copy_from_slice(b" D");
                    t[5..5 + cifras.len() - k].copy_from_slice(&cifras[k..]);
                    largo = 5 + cifras.len() - k;
                }
                w.antes(core::str::from_utf8(&t[..largo]).unwrap_or(""));
            }
            FIN_FIJO => {
                w.texto("G80").fin();
                *ciclo = None;
            }
            _ => return Err(Falla::PasoDesconocido(n)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use std::string::String;

    fn q(v: i64, d: i64) -> i128 {
        Q64::de_fraccion(v, d).0
    }

    fn escrito(pasos: &[i128]) -> Result<String, Falla> {
        let mut g = String::new();
        let c = Corte { seguro: Q64::de_entero(10), avance: Q64::de_entero(800), avance_z: Q64::de_entero(200) };
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
        let mut e = Estado::NUEVO;
        let r = escribir(&mut w, pasos, &c, &mut e);
        drop(w);
        r.map(|_| g)
    }

    #[test]
    fn cada_paso_con_su_renglon() {
        let g = escrito(&[
            RAPIDO, q(1, 3), q(2, 1), 0, 0, 0, 0, 0, //
            ARRIMA, 0, 0, q(1, 1), 0, 0, 0, 0, //
            RECTA, q(1, 3), q(2, 1), q(-2, 1), 0, 0, 0, 0, //
            RECTA, q(5, 1), q(2, 1), q(-2, 1), 0, 0, 0, 0, //
            RECTA, q(5, 1), q(2, 1), q(-3, 1), 0, 0, 0, 0, //
            ESPERA, 0, 0, 0, q(1, 2), 0, 0, 0, //
            HUSILLO, 0, 0, 0, 5, 0, 0, 0, //
            RAPIDO, q(7, 1), q(0, 1), 0, 0, 0, 0, 0, //
            TRASLADA, q(8, 1), q(0, 1), 0, 0, 0, 0, 0, //
            RETIRA, 0, 0, 0, 0, 0, 0, 0, //
            SUBE, 0, 0, 0, q(3, 1), 0, 0, 0, //
            RECTA, q(8, 1), q(0, 1), q(-1, 1), 0, 0, 0, 0, //
            LINEA, q(9, 1), q(0, 1), 0, 0, 0, 0, 0, //
            ANTIHORARIO, q(9, 1), q(2, 1), 0, q(0, 1), q(1, 1), 0, 0, //
            HORARIO, q(9, 1), q(0, 1), 0, q(0, 1), q(-1, 1), 0, 0, //
            LINEA, q(9, 1), q(1, 1), q(-2, 1), 0, 0, q(150, 1), 1, //
            ZETA, 0, 0, q(-3, 1), 0, 0, q(200, 1), 0, //
            HORARIO, q(9, 1), q(0, 1), q(-4, 1), q(0, 1), q(-1, 1), q(150, 1), 1,
        ])
        .unwrap();
        assert_eq!(g, "G0 X0.333 Y2\nG0 Z1\nG1 Z-2 F200\nG1 X5 Y2 Z-2 F800\nG1 Z-3 F200\nG4 P0.5\nM5\nG0 X7 Y0\nG0 X8 Y0\nG0 Z10\nG0 Z3\nG1 Z-1\nG1 X9 Y0 F800\nG3 X9 Y2 I0 J1\nG2 X9 Y0 I0 J-1\nG1 X9 Y1 Z-2 F150\nG1 Z-3 F200\nG2 X9 Y0 Z-4 I0 J-1 F150\n");
        let g = escrito(&[
            MODO, 0, 0, tabla::id::PICOTEO as i128, 1, b'Q' as i128, 0, 0, //
            FIJO, q(1, 1), q(2, 1), q(-6, 1), q(1, 1), q(2, 1), 0, 0, //
            AGUJERO, q(3, 1), q(2, 1), 0, 0, 0, 0, 0, //
            FIN_FIJO, 0, 0, 0, 0, 0, 0, 0,
        ])
        .unwrap();
        assert_eq!(g, "G0 X1 Y2\nG99 G83 Z-6 R1 Q2 F200\nX3 Y2\nG80\n");
    }

    #[test]
    fn el_codigo_de_compensacion_va_delante() {
        let g = escrito(&[CODIGO, 0, 0, 0, 42, 12, 0, 0, LINEA, q(1, 1), 0, 0, 0, 0, 0, 0, CODIGO, 0, 0, 0, 40, 0, 0, 0, LINEA, q(2, 1), 0, 0, 0, 0, 0, 0]).unwrap();
        assert!(g.contains("G42 D12 G1 X1 Y0 F800") && g.contains("G40 G1 X2 Y0"), "{g}");
    }

    #[test]
    fn lo_mal_dicho_se_dice() {
        assert_eq!(escrito(&[RAPIDO, 0, 0]), Err(Falla::PasosIncompletos));
        assert_eq!(escrito(&[RAPIDO, 0, 0, 0, 0, 0, 0, 0, 99, 0, 0, 0, 0, 0, 0, 0]), Err(Falla::PasoDesconocido(1)));
        assert_eq!(escrito(&[HUSILLO, 0, 0, 0, -1, 0, 0, 0]), Err(Falla::PasoDesconocido(0)));
        // Un ciclo fijo sin su modo, un id que no es de la tabla, una letra que no va.
        assert_eq!(escrito(&[FIJO, 0, 0, 0, 0, 0, 0, 0]), Err(Falla::CicloDesconocido(0)));
        assert_eq!(escrito(&[AGUJERO, 0, 0, 0, 0, 0, 0, 0]), Err(Falla::CicloDesconocido(0)));
        assert_eq!(escrito(&[CODIGO, 0, 0, 0, 43, 1, 0, 0]), Err(Falla::PasoDesconocido(0)));
        assert_eq!(escrito(&[CODIGO, 0, 0, 0, 41, -1, 0, 0]), Err(Falla::PasoDesconocido(0)));
        assert_eq!(escrito(&[MODO, 0, 0, 0x7f_i128 << 64, 0, 0, 0, 0]), Err(Falla::CicloDesconocido(0)));
        assert_eq!(escrito(&[MODO, 0, 0, tabla::id::PICOTEO as i128, 0, b'X' as i128, 0, 0]), Err(Falla::CicloDesconocido(0)));
    }
}
