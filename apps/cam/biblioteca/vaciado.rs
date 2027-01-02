//! **El vaciado por el procedimiento** (la cajera). La geometría es la de siempre: el borde y sus
//! islas, la espiral o el zigzag por donde la fresa no muerde, el remecanizado de lo que no
//! alcanzó la herramienta anterior, las vueltas de acabado y la cajera abierta. Lo que cambia es
//! a dónde va: cada nivel se carga una vez como secuencia, medido desde su z (los niveles con la
//! misma bajada son la misma secuencia, guardada una vez), y el W pone cada una en su nivel
//! (`DESPLIEGA … DONDE` la lista de las z). Antes de escribir, una corrida en seco mira si cada
//! cajera entra en sus lugares; si alguna no, el vaciado entero va por `trayectorias`.

use crate::carga::{self, Hoja};
use crate::generador::{Cortado, ErrorGenerar, Escritor, EstrategiaCajera, OpcionesVaciado, ParametrosCorte, Sentido, PASO_LATERAL};
use crate::pasos::{self, RETIRA};
use crate::vuelta::{niveles, no_cabe, punto_y_direccion, ya_paso, Cadena, Carga, Figuras, Helice, Punta, CAMINO_LLENO, MAX_NIVELES};
use dibujo::contorno::{anidar, area, contiene, encadenar, invertir, Contorno, Elemento, Figura, TOLERANCIA_UNION};
use motor::q64::{Ancho, Punto2, Q64};
use recorte::camino::Camino;
use recorte::{cuerdas, fila, Bordes, Giro, Indice};

const NO_ENTRA: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("el vaciado no entra en los lugares del vaciado");
const FILA_LLENA: ErrorGenerar = ErrorGenerar::DemasiadoComplejo("el vaciado tiene demasiados tramos por fila");
/// Tramos que faltan en un remecanizado, como mucho (por región).
const MAX_TRAMOS_RESTO: usize = 512;
/// Vueltas de una espiral, como mucho (una cajera de 2 m con fresa de 1 mm entra).
const MAX_VUELTAS_ESPIRAL: usize = 4096;
/// Palabras del conjunto de anillos de una región: un bit por cada contorno posible.
const PALABRAS_REGION: usize = (1 << 16) / 64;
/// Elementos que entran en una cajera abierta (la cadena más el cierre).
const MAX_CAJERA_ABIERTA: usize = 1024;
/// Contornos de una cajera abierta con sus islas, como mucho.
const MAX_CONTORNOS_ABIERTA: usize = 256;

/// Dónde baja la fresa al empezar un recorrido: arriba del nivel si entra en rampa.
fn bajar_hasta(za: Q64, zb: Q64, p: &ParametrosCorte) -> Q64 {
    if p.rampa { za } else { zb }
}

/// Vacía el interior de los contornos cerrados hasta la profundidad, como
/// `trayectorias::generador::vaciar`. Lo que no entra en los lugares va por allá.
pub fn vaciar<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    if !ya_paso(p) {
        return crate::generador::vaciar(elementos, contornos, p, w);
    }
    // Antes de escribir nada, si cada cajera entra en sus lugares (encadena y orienta igual: con
    // las figuras ya en orden no cambia nada). Otra falla la repite la corrida de verdad.
    if vaciar_en::<F>(elementos, contornos, p, None).err() == Some(NO_ENTRA) {
        return crate::generador::vaciar(elementos, contornos, p, w);
    }
    vaciar_en(elementos, contornos, p, Some(w))
}

/// El vaciado; sin escritor, solo mira si entra.
#[inline(never)]
fn vaciar_en<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, mut w: Option<&mut Escritor<F>>) -> Result<Cortado, ErrorGenerar> {
    let nc = encadenar(elementos, contornos, TOLERANCIA_UNION);
    if nc > contornos.len() {
        return Err(ErrorGenerar::DemasiadosContornos { necesarios: nc });
    }
    if nc > PALABRAS_REGION * 64 {
        return Err(ErrorGenerar::DemasiadoComplejo("el vaciado tiene demasiados contornos"));
    }
    let contornos = &mut contornos[..nc];
    anidar(elementos, contornos);
    // El borde es un corte por dentro, las islas por fuera.
    let concordante = p.sentido == Sentido::Concordante;
    for c in contornos.iter().filter(|c| c.cerrado) {
        let tramo = &mut elementos[c.ini as usize..(c.ini + c.n) as usize];
        let interior = c.profundidad % 2 == 0;
        let quiero_antihorario = interior == concordante;
        if (area(tramo) > Q64::CERO) != quiero_antihorario {
            invertir(tramo);
        }
    }
    let (elementos, contornos): (&[Elemento], &[Contorno]) = (elementos, contornos);
    let radio = p.diametro.mul(Q64::MEDIO);
    let d = if concordante { radio } else { -radio };
    let ov = &OpcionesVaciado { estrategia: p.vaciado.estrategia.para(false), ..p.vaciado };
    let minimo = Q64::de_fraccion(1, 100);
    let dinamico = ov.estrategia == EstrategiaCajera::Dinamico && ov.remecanizar <= Q64::CERO;
    let paso_de_fabrica = if dinamico { p.diametro.mul(Q64::de_fraccion(15, 100)) } else { p.diametro.mul(PASO_LATERAL) };
    let paso = if ov.paso > Q64::CERO { ov.paso } else { paso_de_fabrica }.max(minimo);
    let espiral = ov.estrategia == EstrategiaCajera::Espiral || dinamico;
    let de_adentro = ov.de_adentro || dinamico;
    let sobremetal = p.sobremetal_pared;
    let extra_acabado = ov.separacion_acabado * Q64::de_entero(ov.acabados.saturating_sub(1) as i64);
    let despeje = if sobremetal == Q64::CERO && extra_acabado == Q64::CERO { radio } else { radio + sobremetal + extra_acabado };
    let mut r = Cortado::default();
    let mut camino = Camino::nuevo();
    let indice = Indice::nuevo(elementos);
    let mut anillos = [0u64; PALABRAS_REGION];
    let palabras = nc.div_ceil(64);
    let dec = p.decimales.min(6);
    let resolucion = Q64::de_fraccion(1, 10i64.pow(dec));
    let corte = pasos::Corte { seguro: p.z_seguro, avance: p.avance, avance_z: p.avance_z };
    let mut lugares = [0i128; carga::LUGARES];
    let mut sim = [0u8; MAX_NIVELES];
    // Los cerrados que quedan adentro de una cajera abierta son sus islas: van con ella.
    let mut de_abierta = [0u64; PALABRAS_REGION];
    let mut cierres = 0usize;
    for ci in contornos.iter().filter(|c| !c.cerrado) {
        let cadena = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
        let cierre = cierre_abierta(cadena, p)?;
        cierres += 1;
        for (j, cj) in contornos.iter().enumerate() {
            if cj.cerrado && de_abierta[j / 64] >> (j % 64) & 1 == 0 && dentro_de_abierta(cadena, &cierre, elementos[cj.ini as usize].figura.inicio()) {
                de_abierta[j / 64] |= 1 << (j % 64);
            }
        }
    }
    for i in 0..nc {
        let ci = contornos[i];
        if !ci.cerrado {
            let c = cajera_abierta(i, elementos, contornos, &de_abierta, p, w.as_deref_mut())?;
            r.contornos += c.contornos;
            r.sin_alcanzar += c.sin_alcanzar;
            continue;
        }
        if cierres > 0 && de_abierta[i / 64] >> (i % 64) & 1 == 1 {
            continue;
        }
        if ci.profundidad % 2 == 1 {
            continue;
        }
        let borde = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
        anillos[..palabras].fill(0);
        anillos[i / 64] |= 1 << (i % 64);
        for (j, cj) in contornos.iter().enumerate() {
            if cj.cerrado && cj.profundidad == ci.profundidad + 1 && contiene(borde, elementos[cj.ini as usize].figura.inicio()) {
                anillos[j / 64] |= 1 << (j % 64);
            }
        }
        let anillos = &anillos[..palabras];
        let anillo = |j: usize| anillos[j / 64] >> (j % 64) & 1 == 1;
        let tramo_de = |j: usize| {
            let cj = contornos[j];
            &elementos[cj.ini as usize..(cj.ini + cj.n) as usize]
        };
        let bordes = Bordes { elementos, contornos, elegidos: Some(anillos), indice: &indice };
        let giro = if espiral { Giro::NINGUNO } else { Giro::de_grados(ov.angulo) };
        let (mut xmin, mut xmax) = (Q64::MAX, Q64::MIN);
        let (mut ymin, mut ymax) = (Q64::MAX, Q64::MIN);
        for e in borde {
            cuerdas(&e.figura, &mut |a: Punto2, b: Punto2| {
                let (a, b) = (giro.al_marco(a), giro.al_marco(b));
                xmin = xmin.min(a.x).min(b.x);
                xmax = xmax.max(a.x).max(b.x);
                ymin = ymin.min(a.y).min(b.y);
                ymax = ymax.max(a.y).max(b.y);
            });
        }
        let (ymin, ymax) = (ymin + despeje, ymax - despeje);
        let paso_espiral = paso.min(radio.mul(Q64::de_fraccion(95, 100))).max(minimo);
        let d0_espiral = despeje + if ov.acabados > 0 { paso_espiral } else { Q64::CERO };
        let lado = if d > Q64::CERO { Q64::UNO } else { -Q64::UNO };
        let mut n_vueltas = 0usize;
        if espiral {
            loop {
                let dist = d0_espiral + paso_espiral * Q64::de_entero(n_vueltas as i64);
                let mut hay = false;
                for j in (0..nc).filter(|&j| anillo(j)) {
                    camino
                        .compensado(tramo_de(j), &bordes, lado.mul(dist), &mut |cm: &Camino| hay |= (0..cm.n_cadenas).any(|k| Cadena::nueva(Figuras::Camino(cm.cadena(k)), false).is_some()))
                        .map_err(|_| CAMINO_LLENO)?;
                }
                if !hay || n_vueltas >= MAX_VUELTAS_ESPIRAL {
                    break;
                }
                n_vueltas += 1;
            }
        }
        // La hoja de esta cajera: cada nivel, una secuencia medida desde su z.
        let mut h = Hoja::nueva(&mut lugares, NO_ENTRA);
        let mut carga = Carga { h: &mut h, p, dec, resolucion, base: Q64::CERO };
        let mut n = 0usize;
        if ov.remecanizar > Q64::CERO {
            let r1 = ov.remecanizar.mul(Q64::MEDIO);
            let paso_r = paso.min(radio.mul(Q64::de_fraccion(95, 100))).max(minimo);
            // Los tramos que faltan: (vuelta k, anillo j, bloque, cadena, desde, hasta, punto de entrada).
            let mut faltan = [(0usize, 0usize, 0usize, 0usize, Q64::CERO, Q64::CERO, Punto2::ORIGEN); MAX_TRAMOS_RESTO];
            let mut nf = 0usize;
            let mut k = 0usize;
            loop {
                let dist = radio + sobremetal + paso_r * Q64::de_entero(k as i64);
                if dist >= r1 || k >= MAX_VUELTAS_ESPIRAL {
                    break;
                }
                let mut hubo = false;
                for j in (0..nc).filter(|&j| anillo(j)) {
                    let mut bloque = 0usize;
                    let mut hacer = |camino: &Camino| {
                        for kk in 0..camino.n_cadenas {
                            let rec = camino.cadena(kk);
                            let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado) else { continue };
                            let largo = cad.largo;
                            hubo = true;
                            // ¿Ya lo limpió la anterior? Sí, si el punto corrido hacia adentro
                            // R₁ − d es un lugar libre para ella.
                            let falta = |s: Q64| {
                                let (q, u) = punto_y_direccion(cad.figs, s);
                                let c = q + u.izquierda().escalar(lado.mul(r1 - dist));
                                !bordes.libre(c, c, r1 - Q64::de_fraccion(2, 100))
                            };
                            let h = radio.mul(Q64::MEDIO).clamp(Q64::de_fraccion(5, 100), Q64::MEDIO);
                            let ns = (-(-(largo / h)).piso()).max(1);
                            let mut tramos = [(Q64::CERO, Q64::CERO); 64];
                            let mut nt = 0;
                            let mut desde: Option<Q64> = None;
                            for i in 0..=ns {
                                let s = (h * Q64::de_entero(i)).min(largo);
                                match (falta(s), desde) {
                                    (true, None) => desde = Some(s),
                                    (false, Some(s0)) => {
                                        if nt < tramos.len() {
                                            tramos[nt] = (s0, s);
                                            nt += 1;
                                        }
                                        desde = None;
                                    }
                                    _ => {}
                                }
                            }
                            if let (Some(s0), true) = (desde, nt < tramos.len()) {
                                tramos[nt] = (s0, largo);
                                nt += 1;
                            }
                            // En una vuelta cerrada, el tramo que termina en el final y el que
                            // empieza en el principio son uno solo (cruza la costura).
                            let cerrada = cad.cerrado;
                            if cerrada && nt > 1 && tramos[0].0 <= Q64(4 << 32) && tramos[nt - 1].1 >= largo - Q64(4 << 32) {
                                tramos[0] = (tramos[nt - 1].0, tramos[0].1 + largo);
                                nt -= 1;
                            }
                            for &(s0, s1) in &tramos[..nt] {
                                // Un radio más de cada lado, para entrar y salir prolijo.
                                let (a, b) = if cerrada { (s0 - radio, s1 + radio) } else { ((s0 - radio).max(Q64::CERO), (s1 + radio).min(largo)) };
                                let (a, b) = if cerrada && b - a >= largo { (Q64::CERO, largo) } else { (a, b) };
                                let a = if a < Q64::CERO { a + largo } else { a };
                                let b = if b < a { b + largo } else { b };
                                if b - a < Q64::de_fraccion(1, 1000) || nf == faltan.len() {
                                    continue;
                                }
                                let (q0, _) = punto_y_direccion(cad.figs, a);
                                faltan[nf] = (k, j, bloque, kk, a, b, q0);
                                nf += 1;
                            }
                        }
                        bloque += 1;
                    };
                    camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                }
                if !hubo {
                    break;
                }
                k += 1;
            }
            if nf == faltan.len() {
                return Err(ErrorGenerar::DemasiadoComplejo("el remecanizado tiene demasiados tramos"));
            }
            let lejos2 = |a: Punto2, b: Punto2| {
                let (dx, dy) = ((a.x - b.x).0, (a.y - b.y).0);
                Ancho::mul(dx, dx) + Ancho::mul(dy, dy)
            };
            for (za, zb) in niveles(p) {
                let desde_paso = carga.h.pasos();
                // Todo medido desde el nivel.
                carga.base = zb;
                let (za, zb) = (za - zb, Q64::CERO);
                let mut hecho = [false; MAX_TRAMOS_RESTO];
                let mut punta: Option<Punta> = None;
                for _ in 0..nf {
                    let desde = punta.map_or(faltan[0].6, |q| q.p);
                    let Some(e) = (0..nf).filter(|&e| !hecho[e]).min_by_key(|&x| lejos2(faltan[x].6, desde)) else { break };
                    hecho[e] = true;
                    let (k, j, bloque, kk, a, b, q0) = faltan[e];
                    let dist = radio + sobremetal + paso_r * Q64::de_entero(k as i64);
                    let mut n_bloque = 0usize;
                    let mut error = None;
                    let mut hacer = |camino: &Camino| {
                        if n_bloque == bloque && kk < camino.n_cadenas {
                            let rec = camino.cadena(kk);
                            if let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado) {
                                let enlace = ((r1 + radio) * Q64::de_entero(2) + paso_r).max(Q64::CERO);
                                let hecho_tramo = match punta.as_mut() {
                                    // Dentro del mismo rincón y libre de la pieza: se enlaza sin
                                    // levantar y el tramo va plano.
                                    Some(q) if lejos2(q0, q.p) <= Ancho::mul(enlace.0, enlace.0) && bordes.libre(q.p, q0, radio) => {
                                        carga.recta(q0, q);
                                        carga.tramo_cerrado(&cad, a, b, zb, zb, q)
                                    }
                                    _ => {
                                        let mut q = carga.ir(q0, bajar_hasta(za, zb, p));
                                        let hecho_tramo = carga.tramo_cerrado(&cad, a, b, za, zb, &mut q);
                                        punta = Some(q);
                                        hecho_tramo
                                    }
                                };
                                if error.is_none() {
                                    error = hecho_tramo.err();
                                }
                            }
                        }
                        n_bloque += 1;
                    };
                    camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                    if let Some(e) = error {
                        return Err(e);
                    }
                }
                carga.h.paso(RETIRA, 0, 0, 0, 0, 0)?;
                sim[n] = carga.h.secuencia(desde_paso)? as u8;
                n += 1;
            }
        } else {
            let mut primer_nivel = true;
            let mut niveles_cajera = niveles(p).peekable();
            while let Some((za_nivel, zb_nivel)) = niveles_cajera.next() {
                let ultimo_nivel = niveles_cajera.peek().is_none();
                let desde_paso = carga.h.pasos();
                carga.base = zb_nivel;
                let (za, zb) = (za_nivel - zb_nivel, Q64::CERO);
                let mut cortado = false;
                // Entrada en hélice si entra (se achica); si no, en rampa.
                let helice_en = |a: Punto2, u: Punto2| -> Option<Helice> {
                    if ov.helice <= Q64::CERO || za - zb <= Q64::de_fraccion(1, 1_000_000) {
                        return None;
                    }
                    [Q64::UNO, Q64::MEDIO, Q64::de_fraccion(1, 4)]
                        .into_iter()
                        .map(|e| ov.helice.mul(e))
                        .find(|&rh| Helice::nueva(a, u, rh, concordante).libre(&bordes, radio + sobremetal))
                        .map(|rh| Helice::nueva(a, u, rh, concordante))
                };
                if espiral {
                    // Vueltas paralelas al borde y a las islas, de adentro hacia afuera (o al revés).
                    let mut punta: Option<Punta> = None;
                    let orden: &mut dyn Iterator<Item = usize> = if de_adentro { &mut (0..n_vueltas).rev() } else { &mut (0..n_vueltas) };
                    let cerca = paso_espiral * Q64::de_entero(2) + minimo;
                    for k in orden {
                        let dist = d0_espiral + paso_espiral * Q64::de_entero(k as i64);
                        for j in (0..nc).filter(|&j| anillo(j)) {
                            let mut error = None;
                            let mut hacer = |camino: &Camino| {
                                for kk in 0..camino.n_cadenas {
                                    let rec = camino.cadena(kk);
                                    let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado) else { continue };
                                    let a = cad.figs.figura(0).inicio();
                                    let hecha = match punta.as_mut() {
                                        // Cerca y libre: se enlaza sin levantar y la vuelta va plana.
                                        Some(q) if (a - q.p).longitud() <= cerca && bordes.libre(q.p, a, radio) => {
                                            carga.recta(a, q);
                                            carga.pasada(&cad, zb, zb, q)
                                        }
                                        _ => {
                                            let (_, u) = punto_y_direccion(cad.figs, Q64::CERO);
                                            let helice = helice_en(a, u);
                                            let mut q = match helice {
                                                Some(h) => carga.helice(&h, za, zb),
                                                None => carga.ir(a, bajar_hasta(za, zb, p)),
                                            };
                                            let za_v = if helice.is_some() { zb } else { za };
                                            let hecha = carga.pasada(&cad, za_v, zb, &mut q).and_then(|_| carga.rematar(&cad, za_v, zb, &mut q));
                                            punta = Some(q);
                                            hecha
                                        }
                                    };
                                    if error.is_none() {
                                        error = hecha.err();
                                    }
                                    cortado = true;
                                }
                            };
                            camino.compensado(tramo_de(j), &bordes, lado.mul(dist), &mut hacer).map_err(|_| CAMINO_LLENO)?;
                            if let Some(e) = error {
                                return Err(e);
                            }
                        }
                    }
                } else {
                    // Zigzag.
                    let mut punta: Option<Punta> = None;
                    let mut y = ymin + paso.mul(Q64::MEDIO).min((ymax - ymin).mul(Q64::MEDIO).max(Q64::CERO));
                    // Un sentido: todas las filas para el mismo lado (concordante hacia +X).
                    let un_sentido = ov.estrategia == EstrategiaCajera::UnSentido;
                    let mut adelante = !un_sentido || concordante;
                    let mut error = None;
                    while y < ymax {
                        fila(&bordes, giro, y, despeje, (xmin - Q64::UNO, xmax + Q64::UNO), adelante, &mut |x0, x1| {
                            if (x1 - x0).abs() < Q64::de_fraccion(2, 1000) {
                                return;
                            }
                            let (a, b) = (giro.al_dibujo(Punto2::new(x0, y)), giro.al_dibujo(Punto2::new(x1, y)));
                            match punta.as_mut() {
                                Some(q) if !un_sentido && y - giro.al_marco(q.p).y <= paso + Q64::de_fraccion(1, 1000) && bordes.libre(q.p, a, radio) => {
                                    carga.recta(a, q);
                                    carga.recta(b, q);
                                }
                                _ => {
                                    let una = [Figura::Linea { a, b }];
                                    let helice = helice_en(a, (b - a).normalizar());
                                    let mut q = match helice {
                                        Some(h) => carga.helice(&h, za, zb),
                                        None => carga.ir(a, bajar_hasta(za, zb, p)),
                                    };
                                    let za_fila = if helice.is_some() { zb } else { za };
                                    if let Some(cad) = Cadena::nueva(Figuras::Lista(&una), false) {
                                        let hecha = carga.pasada(&cad, za_fila, zb, &mut q);
                                        if error.is_none() {
                                            error = hecha.err();
                                        }
                                    }
                                    punta = Some(q);
                                }
                            }
                            cortado = true;
                        })
                        .map_err(|_| FILA_LLENA)?;
                        if let Some(e) = error.take() {
                            return Err(e);
                        }
                        y += paso;
                        if !un_sentido {
                            adelante = !adelante;
                        }
                    }
                }
                // Terminación: el borde y las islas, de la vuelta más lejana a la del borde.
                // «Solo al fondo»: una vez, al final, de arriba a toda la profundidad.
                let n_acabados = ov.acabados as usize;
                let hay_acabado = ov.acabados > 0 && (!ov.acabado_solo_al_fondo || ultimo_nivel);
                let (za_ac, zb_ac) = if ov.acabado_solo_al_fondo { (p.z_superficie - zb_nivel, zb) } else { (za, zb) };
                for k in (0..n_acabados).rev().filter(|_| hay_acabado) {
                    let extra = sobremetal + ov.separacion_acabado * Q64::de_entero(k as i64);
                    let dk = if extra == Q64::CERO { d } else if d > Q64::CERO { d + extra } else { d - extra };
                    for j in (0..nc).filter(|&j| anillo(j)) {
                        let mut error = None;
                        let mut hacer = |camino: &Camino| {
                            for kk in 0..camino.n_cadenas {
                                let rec = camino.cadena(kk);
                                let Some(cad) = Cadena::nueva(Figuras::Camino(rec), rec.cerrado) else { continue };
                                let mut q = carga.ir(cad.figs.figura(0).inicio(), bajar_hasta(za_ac, zb_ac, p));
                                let hecha = carga.pasada(&cad, za_ac, zb_ac, &mut q).and_then(|_| carga.rematar(&cad, za_ac, zb_ac, &mut q));
                                if error.is_none() {
                                    error = hecha.err();
                                }
                                cortado = true;
                            }
                        };
                        let (faltan, _) = camino.compensado(tramo_de(j), &bordes, dk, &mut hacer).map_err(|_| CAMINO_LLENO)?;
                        if let Some(e) = error {
                            return Err(e);
                        }
                        if primer_nivel && k == 0 {
                            r.sin_alcanzar += faltan;
                        }
                    }
                }
                if !cortado {
                    return Err(no_cabe(borde));
                }
                carga.h.paso(RETIRA, 0, 0, 0, 0, 0)?;
                sim[n] = carga.h.secuencia(desde_paso)? as u8;
                n += 1;
                primer_nivel = false;
            }
        }
        match w.as_deref_mut() {
            None if !h.entra(1) => return Err(NO_ENTRA),
            None => {}
            Some(w) => {
                let donde = |k: usize, _: usize| niveles(p).nth(k).map_or(0, |(_, z)| z.0);
                carga::desplegar(h, &[3], n, |k| sim[k] as usize, donde, &corte, w)?;
            }
        }
        r.contornos += 1;
    }
    Ok(r)
}

/// Cajera abierta: la cadena va de A a B y el lado abierto es AB. Se cierra con
/// B → B′ → A′ → A, corridos e = r + solape hacia el lado contrario a la cadena, así la
/// fresa pasa el borde abierto. Devuelve esos tres tramos.
fn cierre_abierta(cadena: &[Elemento], p: &ParametrosCorte) -> Result<[Elemento; 3], ErrorGenerar> {
    let (a, b) = (cadena[0].figura.inicio(), cadena[cadena.len() - 1].figura.fin());
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let largo = (dx * dx + dy * dy).raiz();
    if largo <= Q64::de_fraccion(1, 1000) {
        return Err(ErrorGenerar::Parametro("una cadena abierta en una cajera tiene que tener los extremos separados (el lado abierto)"));
    }
    // Normal de AB hacia afuera: del lado contrario al promedio de los puntos de la cadena.
    let mut n = (-dy / largo, dx / largo);
    let (mut sx, mut sy) = (Q64::CERO, Q64::CERO);
    for e in cadena {
        let q = e.figura.fin();
        sx += q.x - a.x;
        sy += q.y - a.y;
    }
    if sx * n.0 + sy * n.1 > Q64::CERO {
        n = (-n.0, -n.1);
    }
    let r = p.diametro.mul(Q64::MEDIO);
    let e = r + if p.vaciado.solape_abierta > Q64::CERO { p.vaciado.solape_abierta } else { r };
    let corrido = |q: Punto2| Punto2::new(q.x + n.0 * e, q.y + n.1 * e);
    let (a2, b2) = (corrido(a), corrido(b));
    let tramo = |desde: Punto2, hasta: Punto2| Elemento { figura: Figura::Linea { a: desde, b: hasta }, ..cadena[0] };
    Ok([tramo(b, b2), tramo(b2, a2), tramo(a2, a)])
}

/// ¿`q` queda adentro de la cajera abierta cerrada (la cadena más su cierre)? Rayo hacia +X por
/// las cuerdas de las dos, regla par-impar.
fn dentro_de_abierta(cadena: &[Elemento], cierre: &[Elemento; 3], q: Punto2) -> bool {
    let mut dentro = false;
    for e in cadena.iter().chain(cierre.iter()) {
        cuerdas(&e.figura, &mut |a: Punto2, b: Punto2| {
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (b.x - a.x).mul_div(q.y - a.y, b.y - a.y) {
                dentro = !dentro;
            }
        });
    }
    dentro
}

/// Vacía la cajera abierta `i`: la cadena más su cierre, con los cerrados que marca `islas` que
/// quedan adentro, como una cajera común.
fn cajera_abierta<F: FnMut(&[u8])>(i: usize, elementos: &[Elemento], contornos: &[Contorno], islas: &[u64], p: &ParametrosCorte, w: Option<&mut Escritor<F>>) -> Result<Cortado, ErrorGenerar> {
    let ci = contornos[i];
    let cadena = &elementos[ci.ini as usize..(ci.ini + ci.n) as usize];
    let cierre = cierre_abierta(cadena, p)?;
    let mut buf = [cadena[0]; MAX_CAJERA_ABIERTA];
    let mut k = 0usize;
    let mut poner = |tramo: &[Elemento]| {
        if k + tramo.len() > MAX_CAJERA_ABIERTA {
            return Err(ErrorGenerar::DemasiadoComplejo("la cajera abierta tiene demasiados tramos (con sus islas)"));
        }
        buf[k..k + tramo.len()].copy_from_slice(tramo);
        k += tramo.len();
        Ok(())
    };
    poner(cadena)?;
    poner(&cierre)?;
    // Las islas: las marcadas que quedan adentro, salvo las que ya tomó una abierta anterior.
    let de_antes = |q: Punto2| -> Result<bool, ErrorGenerar> {
        for cx in contornos[..i].iter().filter(|c| !c.cerrado) {
            let otra = &elementos[cx.ini as usize..(cx.ini + cx.n) as usize];
            if dentro_de_abierta(otra, &cierre_abierta(otra, p)?, q) {
                return Ok(true);
            }
        }
        Ok(false)
    };
    for (j, cj) in contornos.iter().enumerate() {
        let q = elementos[cj.ini as usize].figura.inicio();
        if cj.cerrado && islas[j / 64] >> (j % 64) & 1 == 1 && dentro_de_abierta(cadena, &cierre, q) && !de_antes(q)? {
            poner(&elementos[cj.ini as usize..(cj.ini + cj.n) as usize])?;
        }
    }
    let mut c = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; MAX_CONTORNOS_ABIERTA];
    vaciar_en(&mut buf[..k], &mut c, p, w)
}

#[cfg(test)]
mod tests;
