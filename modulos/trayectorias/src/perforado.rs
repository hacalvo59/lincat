//! Perforado: ciclos G81/G82/G83/G73/G84/G85/G86, orden de
//! los puntos y retorno G98/G99. Sale como ciclo fijo (si la máquina lo acepta)
//! o expandido en G0/G1 (cualquier control, también GRBL). Todo en Q64.
//!
//! Con los valores de fábrica (picoteo, expandido, retorno al nivel inicial) el
//! programa es exactamente el de antes: se usa el mismo camino de `cortar`.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use crate::pasadas::{niveles, MISMA_Z};
use crate::pedido::{CicloPerforado, OrdenPuntos, Perforado};
use codigo_g::trayectoria::DESPEJE_CICLO;
use funcion_mat::orden::orden;
use motor::q64::{Punto2, Q64};
use tabla::{self as tabla, flag, id, pos};
use tensor::{casilla, Corrida, Tensor};

/// El plano R: el plano de avance, o 1 mm sobre el tope (nunca arriba del retiro).
fn plano_r(p: &ParametrosCorte) -> Q64 {
    p.z_avance.unwrap_or(p.z_superficie + Q64::UNO).min(p.z_seguro)
}

/// Picoteo (mm por picotazo): el del ciclo o, si es 0, el paso Z de la herramienta.
fn picoteo(p: &ParametrosCorte, f: &Perforado) -> Q64 {
    if f.picoteo > Q64::CERO { f.picoteo } else { p.paso_z.max(Q64::CERO) }
}

/// El orden de los puntos (Orden, 0x12, de la biblioteca).
pub fn ordenar(puntos: &mut [Punto2], orden: OrdenPuntos, tolerancia_fila: Q64) -> Result<(), ErrorGenerar> {
    let o = match orden {
        OrdenPuntos::Dibujo => orden::DIBUJO,
        OrdenPuntos::Cercano => orden::CERCANO,
        OrdenPuntos::ZigzagX => orden::ZIGZAG_X,
        OrdenPuntos::ZigzagY => orden::ZIGZAG_Y,
    };
    Ok(funcion_mat::orden::ordenar(puntos, o, tolerancia_fila)?)
}

/// El id del ciclo en la tabla.
const fn id_ciclo(c: CicloPerforado) -> u8 {
    match c {
        CicloPerforado::Taladrado => id::TALADRADO,
        CicloPerforado::Espera => id::ESPERA,
        CicloPerforado::Picoteo => id::PICOTEO,
        CicloPerforado::Rompevirutas => id::ROMPEVIRUTAS,
        CicloPerforado::Roscado => id::ROSCADO,
        CicloPerforado::Mandrinado => id::MANDRINADO,
        CicloPerforado::MandrinadoParada => id::MANDRINADO_PARADA,
    }
}

/// Retiro de viruta: cuánto sube sobre la superficie entre picotazos.
const RETIRO_SOBRE_SUPERFICIE: Q64 = Q64::UNO;
/// Hasta dónde vuelve en rápido sobre el fondo ya hecho.
const ARRIMAR_AL_FONDO: Q64 = Q64::MEDIO;

/// Picoteo con retiro de viruta (el de siempre, expandido): un solo tensor (el ciclo 0x67)
/// recorre los agujeros; las Z las da Niveles (desbaste y acabado). Devuelve cuántos hizo.
pub(crate) fn picoteo_con_retiro<F: FnMut(&[u8])>(puntos: &[Punto2], p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    if puntos.is_empty() {
        return Ok(0);
    }
    let retiro = (p.z_superficie + RETIRO_SOBRE_SUPERFICIE).min(p.z_seguro);
    let mut t = Tensor::VACIO;
    t.ciclo(id::PICOTEO_RETIRO, retiro, p.z_superficie - p.profundidad, p.z_seguro, p.paso_z.max(Q64::CERO), Q64::CERO)?;
    let ciclo = *t.matriz(pos::TRAYECTORIA);
    let (retiro, retorno) = (ciclo[casilla::R], ciclo[casilla::RETORNO]);
    for pt in puntos {
        t.punto(*pt);
        let q = t.correr(&[])?.punto();
        w.texto("G0").palabra('X', q.x).palabra('Y', q.y).fin();
        if let Some(za) = p.z_avance {
            w.texto("G0").palabra('Z', za).fin();
        }
        for (arriba, z) in niveles(p) {
            if arriba < p.z_superficie - MISMA_Z {
                w.texto("G0").palabra('Z', retiro).fin();
                w.texto("G0").palabra('Z', arriba + ARRIMAR_AL_FONDO).fin();
            }
            w.texto("G1").palabra('Z', z).avance(p.avance_z).fin();
        }
        w.texto("G0").palabra('Z', retorno).fin();
    }
    Ok(puntos.len() as u32)
}

/// Perfora los puntos (ya ordenados). Devuelve cuántos agujeros hizo. Un solo tensor
/// recorre los agujeros: el ciclo (trayectoria), y si pica, eleva (baja el picoteo en cada
/// tick desde R) + profundidad (tope entre el fondo y R); de agujero en agujero solo cambia
/// el punto.
pub fn perforar<F: FnMut(&[u8])>(
    puntos: &[Punto2],
    p: &ParametrosCorte,
    f: &Perforado,
    ciclos_fijos: bool,
    w: &mut Escritor<F>,
) -> Result<u32, ErrorGenerar> {
    if puntos.is_empty() {
        return Ok(0);
    }
    if f.espera < Q64::CERO || f.picoteo < Q64::CERO {
        return Err(ErrorGenerar::Parametro("la espera y el picoteo no pueden ser negativos"));
    }
    let q = picoteo(p, f);
    let mut p_ciclo = *p;
    p_ciclo.paso_z = q;
    // El de siempre: picoteo expandido con retorno al retiro.
    if !ciclos_fijos && f.ciclo == CicloPerforado::Picoteo && !f.retorno_r {
        return picoteo_con_retiro(puntos, &p_ciclo, w);
    }
    let r = plano_r(p);
    let fondo = p.z_superficie - p.profundidad;
    let retorno = if f.retorno_r { r } else { p.z_seguro };
    let mut t = Tensor::VACIO;
    t.ciclo(id_ciclo(f.ciclo), r, fondo, retorno, q, f.espera)?;
    t.poner_flag(flag::RETORNO_R, f.retorno_r);
    if matches!(t.id(pos::TRAYECTORIA), id::PICOTEO | id::ROMPEVIRUTAS) {
        t.suma(r, -q, 1)?;
        t.tope(fondo, r)?;
    }
    for (k, pt) in puntos.iter().enumerate() {
        t.punto(*pt);
        let mut c = t.correr(&[])?;
        if ciclos_fijos {
            ciclo_fijo(w, &c, k == 0, p.avance_z);
        } else {
            ciclo_expandido(w, &mut c, k == 0, p.avance_z);
        }
    }
    if ciclos_fijos {
        w.texto("G80").fin();
    }
    if f.retorno_r {
        w.texto("G0").palabra('Z', p.z_seguro).fin();
    }
    Ok(puntos.len() as u32)
}

// ── El post de los ciclos: lee la trayectoria del tensor por su id ──────────

/// Ciclo fijo: el primer agujero lleva el ciclo entero (G98/G99, la palabra del id, Z, R,
/// Q si pica, P si espera); los demás, solo X Y.
fn ciclo_fijo<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: &Corrida, primero: bool, avance_z: Q64) {
    let t = c.tensor();
    let (ciclo, d) = (t.id(pos::TRAYECTORIA), t.matriz(pos::TRAYECTORIA));
    let pt = c.punto();
    if !primero {
        w.texto("").palabra('X', pt.x).palabra('Y', pt.y).fin();
        return;
    }
    w.texto("G0").palabra('X', pt.x).palabra('Y', pt.y).fin();
    let g = tabla::de(ciclo).map_or("G81", |d| d.gcode);
    w.texto(if t.flag(flag::RETORNO_R) { "G99 " } else { "G98 " }).texto(g).palabra('Z', d[casilla::FONDO]).palabra('R', d[casilla::R]);
    if matches!(ciclo, id::PICOTEO | id::ROMPEVIRUTAS) {
        w.palabra('Q', d[casilla::PICOTEO]);
    }
    if ciclo == id::ESPERA {
        w.palabra('P', d[casilla::ESPERA]);
    }
    w.avance(avance_z).fin();
}

/// Ciclo expandido en G0/G1 (cualquier control, también GRBL).
fn ciclo_expandido<F: FnMut(&[u8])>(w: &mut Escritor<F>, c: &mut Corrida, primero: bool, avance_z: Q64) {
    let t = *c.tensor();
    let (ciclo, d) = (t.id(pos::TRAYECTORIA), *t.matriz(pos::TRAYECTORIA));
    let (r, fondo, retorno, espera) = (d[casilla::R], d[casilla::FONDO], d[casilla::RETORNO], d[casilla::ESPERA]);
    let pt = c.punto();
    w.texto("G0").palabra('X', pt.x).palabra('Y', pt.y).fin();
    if primero || !t.flag(flag::RETORNO_R) {
        w.texto("G0").palabra('Z', r).fin();
    }
    match ciclo {
        id::PICOTEO | id::ROMPEVIRUTAS => {
            loop {
                c.saltar(1);
                let hasta = c.punto().z;
                w.texto("G1").palabra('Z', hasta).avance(avance_z).fin();
                if hasta <= fondo {
                    break;
                }
                if ciclo == id::PICOTEO {
                    w.texto("G0").palabra('Z', r).fin();
                }
                w.texto("G0").palabra('Z', (hasta + DESPEJE_CICLO).min(r)).fin();
            }
            w.texto("G0").palabra('Z', retorno).fin();
        }
        id::ROSCADO => {
            // El macho baja, el husillo invierte en el fondo y sale al mismo avance.
            w.texto("G1").palabra('Z', fondo).avance(avance_z).fin();
            w.texto("M5").fin();
            w.texto("M4").fin();
            w.texto("G1").palabra('Z', r).fin();
            w.texto("M5").fin();
            w.texto("M3").fin();
            if retorno != r {
                w.texto("G0").palabra('Z', retorno).fin();
            }
        }
        id::MANDRINADO => {
            w.texto("G1").palabra('Z', fondo).avance(avance_z).fin();
            w.texto("G1").palabra('Z', r).fin();
            if retorno != r {
                w.texto("G0").palabra('Z', retorno).fin();
            }
        }
        id::MANDRINADO_PARADA => {
            w.texto("G1").palabra('Z', fondo).avance(avance_z).fin();
            w.texto("M5").fin();
            w.texto("G0").palabra('Z', retorno).fin();
            w.texto("M3").fin();
        }
        id::ESPERA => {
            w.texto("G1").palabra('Z', fondo).avance(avance_z).fin();
            w.texto("G4").palabra('P', espera).fin();
            w.texto("G0").palabra('Z', retorno).fin();
        }
        _ => {
            w.texto("G1").palabra('Z', fondo).avance(avance_z).fin();
            w.texto("G0").palabra('Z', retorno).fin();
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador::escritor;
    use codigo_g::trayectoria::{recorrer, TipoMovimiento};
    use motor::q64::Punto3;
    use std::string::String;
    use std::vec::Vec;

    fn n(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    fn generar(puntos: &[Punto2], f: &Perforado, fijos: bool) -> String {
        let p = ParametrosCorte { profundidad: n(6), paso_z: n(2), z_seguro: n(10), ..ParametrosCorte::default() };
        let mut g = String::new();
        let mut w = escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
        w.texto("G0").palabra('Z', n(10)).fin();
        perforar(puntos, &p, f, fijos, &mut w).unwrap();
        drop(w);
        g
    }

    /// Los movimientos de corte (G1) como (x, y, z final) y si algún rápido baja
    /// hasta material sin cortar (más hondo que lo ya perforado en ese agujero).
    fn cortes(g: &str) -> (Vec<(Q64, Q64, Q64)>, bool) {
        let mut v = Vec::new();
        let mut rapido_en_material = false;
        let mut hondo = Q64::CERO;
        recorrer(g.as_bytes(), Punto3::ORIGEN, Q64::CERO, |m| {
            let (i, f) = (m.tramo.inicio(), m.tramo.fin());
            if (i.x, i.y) != (f.x, f.y) {
                hondo = Q64::CERO;
            }
            if m.tipo == TipoMovimiento::Rapido {
                rapido_en_material |= f.z < i.z && f.z <= hondo;
            } else {
                hondo = hondo.min(f.z);
                v.push((f.x, f.y, f.z));
            }
        })
        .unwrap();
        (v, rapido_en_material)
    }

    #[test]
    fn el_ciclo_fijo_y_el_expandido_cortan_lo_mismo() {
        let puntos = [Punto2::de_enteros(10, 10), Punto2::de_enteros(30, 10), Punto2::de_enteros(30, 40)];
        for ciclo in crate::pedido::CICLOS {
            for retorno_r in [false, true] {
                let f = Perforado { ciclo, retorno_r, espera: Q64::MEDIO, ..Perforado::DE_FABRICA };
                let (a, ra) = cortes(&generar(&puntos, &f, true));
                let (b, rb) = cortes(&generar(&puntos, &f, false));
                assert!(!ra && !rb, "{ciclo:?}: ningún rápido baja hasta material sin cortar");
                // Mismos fondos en los mismos lugares.
                let fondos = |v: &[(Q64, Q64, Q64)]| v.iter().filter(|c| c.2 == n(-6)).map(|c| (c.0, c.1)).collect::<Vec<_>>();
                assert_eq!(fondos(&a), fondos(&b), "{ciclo:?} retorno_r {retorno_r}");
                assert_eq!(fondos(&a).len(), 3, "{ciclo:?}");
            }
        }
        let g = generar(&puntos, &Perforado { ciclo: CicloPerforado::Picoteo, ..Perforado::DE_FABRICA }, true);
        assert!(g.contains("G98 G83 Z-6 R1 Q2 F200\nX30 Y10\nX30 Y40\nG80\n"), "{g}");
        let g = generar(&puntos, &Perforado { ciclo: CicloPerforado::Espera, espera: Q64::MEDIO, retorno_r: true, ..Perforado::DE_FABRICA }, true);
        assert!(g.contains("G99 G82 Z-6 R1 P0.5 F200\n") && g.ends_with("G80\nG0 Z10\n"), "{g}");
        let g = generar(&puntos, &Perforado { ciclo: CicloPerforado::Espera, espera: Q64::MEDIO, ..Perforado::DE_FABRICA }, false);
        assert!(g.contains("G4 P0.5\n"), "{g}");
    }
}
