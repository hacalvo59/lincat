//! **El perforado por el procedimiento.** La carga arma una sola vez el ciclo de un agujero en el
//! (0, 0), como pasos (los niveles del picoteo los da `funcion_mat::niveles`); el W lo pone en cada
//! agujero (`DESPLIEGA … DONDE` la lista de los agujeros) y el post (`pasos`) lo escribe. El orden
//! de los agujeros lo da `funcion_mat::orden`.
//!
//! Tres secuencias: 1, el primer agujero; 2, los demás (en G99 llegan ya en el plano R); 3, el
//! cierre (el fin del ciclo fijo; en G99, la subida al retiro). Sale como ciclo fijo (si la
//! máquina lo acepta) o expandido en G0/G1 (cualquier control).
//!
//! Los lugares van en la pila ([`LUGARES`]); si los agujeros no entran todos juntos, el W corre
//! de a tandas. El ciclo de un agujero tiene que entrar solo: si no, se dice.

use crate::generador::{ErrorGenerar, Escritor, ParametrosCorte};
use crate::pasos::{self, AGUJERO, ARRIMA, ESPERA, FIJO, FIN_FIJO, HUSILLO, MODO, PASO, RAPIDO, RECTA, RETIRA, TRASLADA};
use trayectorias::pedido::{CicloPerforado, OrdenPuntos, Perforado};
use funcion_mat::niveles::{niveles, MISMA_Z};
use funcion_mat::orden::orden;
use motor::q64::{Punto2, Q64};
use tabla::id;

/// Los lugares del perforado: 256 KB en la pila.
pub const LUGARES: usize = 16 * 1024;
/// Dónde está cada cosa: el índice (3 lugares por secuencia, desde la 1), lo que se lleva al
/// final y cuántos pasos salieron, y la hoja con las secuencias. Detrás de la hoja, la tanda:
/// la palabra (una secuencia por agujero), la lista DONDE (x, y de cada uno) y la salida.
const INDICE: usize = 0;
const LLEVA: usize = 13;
const CUENTA: usize = 14;
const HOJA: usize = 16;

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

/// La hoja donde la carga escribe las secuencias, paso por paso.
struct Hoja<'a> {
    l: &'a mut [i128],
    n: usize,
}

impl Hoja<'_> {
    fn paso(&mut self, que: i128, z: Q64, a: i128, b: i128) -> Result<(), ErrorGenerar> {
        let d = HOJA + PASO * self.n;
        self.l.get_mut(d..d + PASO).ok_or(NO_ENTRA)?.copy_from_slice(&[que, 0, 0, z.0, a, b]);
        self.n += 1;
        Ok(())
    }

    /// Cierra la secuencia `s` que empezó en el paso `desde`.
    fn secuencia(&mut self, s: usize, desde: usize) {
        self.l[INDICE + 3 * s..INDICE + 3 * s + 3].copy_from_slice(&[desde as i128, (self.n - desde) as i128, 0]);
    }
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
            return h.paso(AGUJERO, cero, 0, 0);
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
        h.paso(MODO, Q64(i as i128), f.retorno_r as i128, letra as i128)?;
        return h.paso(FIJO, fondo, r.0, valor.0);
    }
    h.paso(if primero || !f.retorno_r { RAPIDO } else { TRASLADA }, cero, 0, 0)?;
    // El de siempre (picoteo con retiro de viruta, elegido así aunque no tenga paso): los niveles
    // desde la superficie.
    if f.ciclo == CicloPerforado::Picoteo && !f.retorno_r {
        let retiro = (p.z_superficie + RETIRO_SOBRE_SUPERFICIE).min(p.z_seguro);
        if let Some(za) = p.z_avance {
            h.paso(ARRIMA, za, 0, 0)?;
        }
        for (arriba, hasta) in niveles(p.z_superficie, p.profundidad, q, p.pasadas_z_acabado, p.paso_z_acabado) {
            if arriba < p.z_superficie - MISMA_Z {
                h.paso(ARRIMA, retiro, 0, 0)?;
                h.paso(ARRIMA, arriba + ARRIMAR_AL_FONDO, 0, 0)?;
            }
            h.paso(RECTA, hasta, 0, 0)?;
        }
        return h.paso(RETIRA, cero, 0, 0);
    }
    if primero || !f.retorno_r {
        h.paso(ARRIMA, r, 0, 0)?;
    }
    // La vuelta: al plano R (G99) o al retiro (G98). Si el plano R es el retiro, ya está ahí.
    let volver = |h: &mut Hoja| if f.retorno_r { h.paso(ARRIMA, r, 0, 0) } else { h.paso(RETIRA, cero, 0, 0) };
    let volver_si_hace_falta = |h: &mut Hoja| if f.retorno_r || r == p.z_seguro { Ok(()) } else { h.paso(RETIRA, cero, 0, 0) };
    match c {
        CicloPerforado::Picoteo | CicloPerforado::Rompevirutas => {
            // Desde R, de a q, hasta el fondo.
            for (_, hasta) in niveles(r, r - fondo, q, 0, cero) {
                h.paso(RECTA, hasta, 0, 0)?;
                if hasta <= fondo {
                    break;
                }
                if c == CicloPerforado::Picoteo {
                    h.paso(ARRIMA, r, 0, 0)?;
                }
                h.paso(ARRIMA, (hasta + ARRIMAR_AL_FONDO).min(r), 0, 0)?;
            }
            volver(h)
        }
        CicloPerforado::Roscado => {
            // El macho baja, el husillo invierte en el fondo y sale al mismo avance.
            h.paso(RECTA, fondo, 0, 0)?;
            h.paso(HUSILLO, cero, 5, 0)?;
            h.paso(HUSILLO, cero, 4, 0)?;
            h.paso(RECTA, r, 0, 0)?;
            h.paso(HUSILLO, cero, 5, 0)?;
            h.paso(HUSILLO, cero, 3, 0)?;
            volver_si_hace_falta(h)
        }
        CicloPerforado::Mandrinado => {
            h.paso(RECTA, fondo, 0, 0)?;
            h.paso(RECTA, r, 0, 0)?;
            volver_si_hace_falta(h)
        }
        CicloPerforado::MandrinadoParada => {
            h.paso(RECTA, fondo, 0, 0)?;
            h.paso(HUSILLO, cero, 5, 0)?;
            volver(h)?;
            h.paso(HUSILLO, cero, 3, 0)
        }
        CicloPerforado::Espera => {
            h.paso(RECTA, fondo, 0, 0)?;
            h.paso(ESPERA, cero, f.espera.0, 0)?;
            volver(h)
        }
        CicloPerforado::Taladrado => {
            h.paso(RECTA, fondo, 0, 0)?;
            volver(h)
        }
    }
}

/// El cierre: el fin del ciclo fijo y, en G99, la subida al retiro.
fn cierre(h: &mut Hoja, f: &Perforado, fijos: bool) -> Result<(), ErrorGenerar> {
    if fijos {
        h.paso(FIN_FIJO, Q64::CERO, 0, 0)?;
    }
    if f.retorno_r {
        h.paso(RETIRA, Q64::CERO, 0, 0)?;
    }
    Ok(())
}

/// El texto W, armado sin memoria de más: palabras y números.
struct Texto {
    b: [u8; 160],
    n: usize,
}

impl Texto {
    fn poner(&mut self, t: &str) -> &mut Self {
        self.b[self.n..self.n + t.len()].copy_from_slice(t.as_bytes());
        self.n += t.len();
        self
    }

    fn numero(&mut self, mut v: usize) -> &mut Self {
        let mut d = [0u8; 20];
        let mut k = d.len();
        loop {
            k -= 1;
            d[k] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        let t = &d[k..];
        self.b[self.n..self.n + t.len()].copy_from_slice(t);
        self.n += t.len();
        self.poner(" ")
    }

    fn como_texto(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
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
    let mut lugares = [0i128; LUGARES];
    // La carga, una vez: las tres secuencias.
    let mut h = Hoja { l: &mut lugares, n: 0 };
    let mut largo = [0usize; 4];
    for s in 1..=3 {
        let desde = h.n;
        match s {
            1 => ciclo(&mut h, p, f, fijos, true)?,
            2 => ciclo(&mut h, p, f, fijos, false)?,
            _ => cierre(&mut h, f, fijos)?,
        }
        h.secuencia(s, desde);
        largo[s] = h.n - desde;
        // Los demás agujeros iguales al primero (salvo en G99): la misma secuencia, una sola vez.
        if s == 2 && largo[2] == largo[1] && h.l[HOJA..HOJA + PASO * largo[1]] == h.l[HOJA + PASO * desde..HOJA + PASO * h.n] {
            // La 1 empieza en el paso 0 y mide lo mismo que esta: el índice de la 2 apunta ahí.
            h.n = desde;
            h.secuencia(2, 0);
        }
    }
    // La tanda: cuántos agujeros entran detrás de la hoja (la palabra, la lista y la salida).
    let detras = HOJA + PASO * h.n;
    let por_agujero = 3 + PASO * largo[1].max(largo[2]);
    let libre = LUGARES.checked_sub(detras + 3 + PASO * largo[3]).ok_or(NO_ENTRA)?;
    let tanda = libre / por_agujero;
    if tanda == 0 {
        return Err(NO_ENTRA);
    }
    let corte = pasos::Corte { seguro: p.z_seguro, avance: p.avance, avance_z: p.avance_z };
    let mut hechos = 0;
    while hechos < puntos.len() {
        let estos = &puntos[hechos..puntos.len().min(hechos + tanda)];
        let ultima = hechos + estos.len() == puntos.len();
        // La palabra: la secuencia de cada agujero; en la última tanda, el cierre (en el último).
        let simbolos = estos.len() + ultima as usize;
        let (palabra, donde) = (detras, detras + simbolos);
        let salida = donde + 2 * simbolos;
        for (k, q) in estos.iter().chain(ultima.then(|| estos.last()).flatten()).enumerate() {
            let s = if k == estos.len() { 3 } else if hechos + k == 0 { 1 } else { 2 };
            lugares[palabra + k] = s;
            lugares[donde + 2 * k] = q.x.0;
            lugares[donde + 2 * k + 1] = q.y.0;
        }
        let mut t = Texto { b: [0; 160], n: 0 };
        t.poner("DESPLIEGA ").numero(palabra).numero(palabra + simbolos - 1).poner("1 EN ").numero(INDICE).numero(HOJA).numero(PASO);
        t.poner("CORRE 1 2 ESCRIBE ").numero(salida).poner("LLEVA 0 ").numero(LLEVA).poner("CUENTA ").numero(CUENTA).poner("DONDE ").numero(donde);
        procedimiento::correr(t.como_texto(), &[], &mut lugares).map_err(|_| NO_ENTRA)?;
        let n = lugares[CUENTA] as usize;
        pasos::escribir(w, &lugares[salida..salida + PASO * n], &corte).map_err(|_| ErrorGenerar::Parametro("un paso del perforado que el post no conoce"))?;
        hechos += estos.len();
    }
    Ok(puntos.len() as u32)
}

#[cfg(test)]
mod tests;
