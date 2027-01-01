//! **El perforado por el procedimiento.** La carga arma una sola vez el ciclo de un agujero en el
//! (0, 0), como pasos (los niveles del picoteo los da `funcion_mat::niveles`); el W lo pone en cada
//! agujero (`DESPLIEGA … DONDE` la lista de los agujeros) y el post (`pasos`) lo escribe. El orden
//! de los agujeros lo da `funcion_mat::orden`.
//!
//! Tres secuencias: 1, el primer agujero; 2, los demás (en G99 llegan ya en el plano R); 3, el
//! cierre (el fin del ciclo fijo; en G99, la subida al retiro). Sale como ciclo fijo (si la
//! máquina lo acepta) o expandido en G0/G1 (cualquier control).
//!
//! Los lugares van en la pila ([`carga::LUGARES`]); si los agujeros no entran todos juntos, el W
//! corre de a tandas. El ciclo de un agujero tiene que entrar solo: si no, se dice.

use crate::carga::{self, Hoja};
use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use crate::pasos::{self, AGUJERO, ARRIMA, ESPERA, FIJO, FIN_FIJO, HUSILLO, MODO, RAPIDO, RECTA, RETIRA, TRASLADA};
use trayectorias::pedido::{CicloPerforado, OrdenPuntos, Perforado};
use funcion_mat::niveles::{niveles, MISMA_Z};
use funcion_mat::orden::orden;
use motor::q64::{Punto2, Q64};
use tabla::id;

/// Retiro de viruta: cuánto sube sobre la superficie entre picotazos.
const RETIRO_SOBRE_SUPERFICIE: Q64 = Q64::UNO;
/// Hasta dónde vuelve en rápido sobre el fondo ya hecho.
const ARRIMAR_AL_FONDO: Q64 = Q64::MEDIO;

/// El plano R: el plano de avance, o 1 mm sobre el tope (nunca arriba del retiro).
fn plano_r(p: &ParametrosCorte) -> Q64 {
    p.z_avance.unwrap_or(p.z_superficie + Q64::UNO).min(p.z_seguro)
}

/// El orden de los puntos (de la librería de cálculos).
pub fn ordenar(puntos: &mut [Punto2], o: OrdenPuntos, tolerancia_fila: Q64) -> Result<(), ErrorGenerar> {
    let o = match o {
        OrdenPuntos::Dibujo => orden::DIBUJO,
        OrdenPuntos::Cercano => orden::CERCANO,
        OrdenPuntos::ZigzagX => orden::ZIGZAG_X,
        OrdenPuntos::ZigzagY => orden::ZIGZAG_Y,
    };
    Ok(funcion_mat::orden::ordenar(puntos, o, tolerancia_fila)?)
}

const NO_ENTRA: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("el ciclo de un agujero no entra en los lugares del perforado (el picoteo es demasiado fino para tanta profundidad)");

/// Un paso del ciclo en el (0, 0): qué es, la cota z y los dos lugares de más.
fn paso(h: &mut Hoja, que: i128, z: Q64, a: i128, b: i128) -> Result<(), ErrorGenerar> {
    h.paso(que, 0, 0, z.0, a, b)
}

/// La carga: el ciclo de un agujero en el (0, 0). `primero`: el del primer agujero.
fn ciclo(h: &mut Hoja, p: &ParametrosCorte, f: &Perforado, fijos: bool, primero: bool) -> Result<(), ErrorGenerar> {
    let r = plano_r(p);
    let fondo = p.z_superficie - p.profundidad;
    let q = if f.picoteo > Q64::CERO { f.picoteo } else { p.paso_z.max(Q64::CERO) };
    let cero = Q64::CERO;
    // El picoteo y el rompevirutas sin picoteo son un taladrado.
    let c = match f.ciclo {
        CicloPerforado::Picoteo | CicloPerforado::Rompevirutas if q == Q64::CERO => CicloPerforado::Taladrado,
        c => c,
    };
    if fijos {
        if !primero {
            return paso(h, AGUJERO, cero, 0, 0);
        }
        let (i, letra, valor) = match c {
            CicloPerforado::Taladrado => (id::TALADRADO, 0, cero),
            CicloPerforado::Espera => (id::ESPERA, b'P', f.espera),
            CicloPerforado::Picoteo => (id::PICOTEO, b'Q', q),
            CicloPerforado::Rompevirutas => (id::ROMPEVIRUTAS, b'Q', q),
            CicloPerforado::Roscado => (id::ROSCADO, 0, cero),
            CicloPerforado::Mandrinado => (id::MANDRINADO, 0, cero),
            CicloPerforado::MandrinadoParada => (id::MANDRINADO_PARADA, 0, cero),
        };
        paso(h, MODO, Q64(i as i128), f.retorno_r as i128, letra as i128)?;
        return paso(h, FIJO, fondo, r.0, valor.0);
    }
    paso(h, if primero || !f.retorno_r { RAPIDO } else { TRASLADA }, cero, 0, 0)?;
    // El de siempre (picoteo con retiro de viruta, elegido así aunque no tenga paso): los niveles
    // desde la superficie.
    if f.ciclo == CicloPerforado::Picoteo && !f.retorno_r {
        let retiro = (p.z_superficie + RETIRO_SOBRE_SUPERFICIE).min(p.z_seguro);
        if let Some(za) = p.z_avance {
            paso(h, ARRIMA, za, 0, 0)?;
        }
        for (arriba, hasta) in niveles(p.z_superficie, p.profundidad, q, p.pasadas_z_acabado, p.paso_z_acabado) {
            if arriba < p.z_superficie - MISMA_Z {
                paso(h, ARRIMA, retiro, 0, 0)?;
                paso(h, ARRIMA, arriba + ARRIMAR_AL_FONDO, 0, 0)?;
            }
            paso(h, RECTA, hasta, 0, 0)?;
        }
        return paso(h, RETIRA, cero, 0, 0);
    }
    if primero || !f.retorno_r {
        paso(h, ARRIMA, r, 0, 0)?;
    }
    // La vuelta: al plano R (G99) o al retiro (G98). Si el plano R es el retiro, ya está ahí.
    let volver = |h: &mut Hoja| if f.retorno_r { paso(h, ARRIMA, r, 0, 0) } else { paso(h, RETIRA, cero, 0, 0) };
    let volver_si_hace_falta = |h: &mut Hoja| if f.retorno_r || r == p.z_seguro { Ok(()) } else { paso(h, RETIRA, cero, 0, 0) };
    match c {
        CicloPerforado::Picoteo | CicloPerforado::Rompevirutas => {
            // Desde R, de a q, hasta el fondo.
            for (_, hasta) in niveles(r, r - fondo, q, 0, cero) {
                paso(h, RECTA, hasta, 0, 0)?;
                if hasta <= fondo {
                    break;
                }
                if c == CicloPerforado::Picoteo {
                    paso(h, ARRIMA, r, 0, 0)?;
                }
                paso(h, ARRIMA, (hasta + ARRIMAR_AL_FONDO).min(r), 0, 0)?;
            }
            volver(h)
        }
        CicloPerforado::Roscado => {
            // El macho baja, el husillo invierte en el fondo y sale al mismo avance.
            paso(h, RECTA, fondo, 0, 0)?;
            paso(h, HUSILLO, cero, 5, 0)?;
            paso(h, HUSILLO, cero, 4, 0)?;
            paso(h, RECTA, r, 0, 0)?;
            paso(h, HUSILLO, cero, 5, 0)?;
            paso(h, HUSILLO, cero, 3, 0)?;
            volver_si_hace_falta(h)
        }
        CicloPerforado::Mandrinado => {
            paso(h, RECTA, fondo, 0, 0)?;
            paso(h, RECTA, r, 0, 0)?;
            volver_si_hace_falta(h)
        }
        CicloPerforado::MandrinadoParada => {
            paso(h, RECTA, fondo, 0, 0)?;
            paso(h, HUSILLO, cero, 5, 0)?;
            volver(h)?;
            paso(h, HUSILLO, cero, 3, 0)
        }
        CicloPerforado::Espera => {
            paso(h, RECTA, fondo, 0, 0)?;
            paso(h, ESPERA, cero, f.espera.0, 0)?;
            volver(h)
        }
        CicloPerforado::Taladrado => {
            paso(h, RECTA, fondo, 0, 0)?;
            volver(h)
        }
    }
}

/// El cierre: el fin del ciclo fijo y, en G99, la subida al retiro.
fn cierre(h: &mut Hoja, f: &Perforado, fijos: bool) -> Result<(), ErrorGenerar> {
    if fijos {
        paso(h, FIN_FIJO, Q64::CERO, 0, 0)?;
    }
    if f.retorno_r {
        paso(h, RETIRA, Q64::CERO, 0, 0)?;
    }
    Ok(())
}

/// Perfora los puntos (ya ordenados). Devuelve cuántos agujeros hizo.
pub fn perforar<F: FnMut(&[u8])>(puntos: &[Punto2], p: &ParametrosCorte, f: &Perforado, fijos: bool, w: &mut Escritor<F>) -> Result<u32, ErrorGenerar> {
    if puntos.is_empty() {
        return Ok(0);
    }
    if f.espera < Q64::CERO || f.picoteo < Q64::CERO {
        return Err(ErrorGenerar::Parametro("la espera y el picoteo no pueden ser negativos"));
    }
    let arriba = if !fijos && f.ciclo == CicloPerforado::Picoteo && !f.retorno_r { (p.z_superficie + RETIRO_SOBRE_SUPERFICIE).min(p.z_seguro) } else { plano_r(p) };
    if p.z_superficie - p.profundidad >= arriba {
        return Err(ErrorGenerar::Parametro("el fondo del agujero queda arriba del plano R"));
    }
    let mut lugares = [0i128; carga::LUGARES];
    // La carga, una vez: las tres secuencias.
    let mut h = Hoja::nueva(&mut lugares, NO_ENTRA);
    let mut sim = [0usize; 3];
    for (s, numero) in sim.iter_mut().enumerate() {
        let desde = h.pasos();
        match s {
            0 => ciclo(&mut h, p, f, fijos, true)?,
            1 => ciclo(&mut h, p, f, fijos, false)?,
            _ => cierre(&mut h, f, fijos)?,
        }
        *numero = h.secuencia(desde)?;
    }
    // La lista: cada agujero (el primero con su secuencia) y, al final, el cierre en el último.
    let n = puntos.len();
    let corte = pasos::Corte { seguro: p.z_seguro, avance: p.avance, avance_z: p.avance_z };
    let simbolo = |k: usize| if k == n { sim[2] } else if k == 0 { sim[0] } else { sim[1] };
    let donde = |k: usize, j: usize| {
        let q = puntos[k.min(n - 1)];
        if j == 0 { q.x.0 } else { q.y.0 }
    };
    carga::desplegar(h, &[1, 2], n + 1, simbolo, donde, &corte, w)?;
    Ok(n as u32)
}

#[cfg(test)]
mod tests;
