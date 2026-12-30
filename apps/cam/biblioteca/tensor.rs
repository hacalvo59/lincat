//! **Las operaciones por el tensor** (`modulos/maquinado`): las hojas de bits deciden dónde va la
//! fresa y la pared va exacta por la figura del sketch, con la compensación del control (`G41 D`,
//! el registro D = el número T). Acá se juntan los dos módulos: las figuras del dibujo se encadenan,
//! se pasan a tramos en puntos de la cara y lo que escribe el maquinado se vuelve a escribir con el
//! escritor de la máquina (su trama, sus decimales). Lo común a todas las operaciones está una sola
//! vez; cada una solo arma su capa. Sin memoria propia: las hojas las da quien llama.
//!
//! - **Vaciado:** todas las figuras de la capa; las de adentro de otra son islas (adentro de una
//!   isla se vuelve a comer). Filas del medio hacia afuera y la vuelta, en cada nivel.
//! - **Recorte (contorno):** por fuera, cada figura de afuera; por dentro, cada figura. La vuelta
//!   baja de a un paso; si es pasante y lleva puentes, la última vuelta salta en cada puente.
//! - **Ranura:** cada figura es un óvalo; si es del ancho de la fresa, la fresa recorre la línea
//!   de centros por niveles (sin compensar); si es más ancha, se vacía como una cajera.
//! - **Desbaste del relieve:** por niveles, de arriba hacia abajo; cada nivel es el vaciado de la
//!   hoja de las celdas cuya altura final (la del relieve más el sobremetal) queda por debajo del
//!   nivel: el tensor achica esa hoja el radio de la fresa más un punto, y la fresa nunca toca una
//!   celda más alta. Del centro hacia afuera, sin pasar por el aire (cada nivel queda adentro del de
//!   arriba). Las alturas no se tocan: solo se comparan.

use crate::contorno::{anidar, encadenar, Contorno, Elemento, Figura, TOLERANCIA_UNION};
use crate::generador::{Cortado, ErrorGenerar, Escritor, ParametrosCorte};
use maquinado::capa::{Capa, Cara, Figura as FiguraT, Hacer, Herramienta, Mesa, Paso, Signo, Tipo, MAX_FIGURAS};
use maquinado::figura::{Tramo, MAX_TRAMOS};
use maquinado::{niveles, palabras, Hoja};
use motor::q64::Q64;

/// Las hojas del tensor: la figura y las cinco de la mesa.
pub const HOJAS: usize = 6;
/// Lo que ocupa una hoja (palabras de 64 bits): 4096 × 4096 puntos.
pub const PALABRAS_HOJA: usize = 4096 / 64 * 4096;
/// La memoria del tensor (palabras de 64 bits), la que da `main`: 12 MB.
pub const PALABRAS: usize = HOJAS * PALABRAS_HOJA;
/// Tramos de todas las figuras de una capa.
pub const MAX_TRAMOS_CAPA: usize = 256;
/// El punto de la cara (mm): el más fino que entra en la memoria. Potencias de dos: pasar de
/// milímetros a puntos es exacto.
const PUNTOS: [(i64, i64); 4] = [(1, 4), (1, 2), (1, 1), (2, 1)];
/// Puntos de margen alrededor de lo que se toca.
const MARGEN: i64 = 4;
/// Una unidad de profundidad: 1 µm (se cuenta en enteros; a milímetros solo al escribir).
const MICRA: Q64 = Q64::de_fraccion(1, 1000);
const NADA: Tramo = Tramo::Recta { a: (Q64::CERO, Q64::CERO), b: (Q64::CERO, Q64::CERO) };

/// Vacía las figuras cerradas de `elementos` con la fresa plana `t`.
pub fn vaciar_por_el_tensor<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, t: u8, memoria: &mut [u64], w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    let contornos = cerrados(elementos, contornos)?;
    if contornos.len() > MAX_FIGURAS {
        return Err(ErrorGenerar::DemasiadoComplejo("por el tensor, hasta 8 figuras por capa"));
    }
    let mut tramos = [NADA; MAX_TRAMOS_CAPA];
    let mut nt = 0;
    let mut figuras = [None; MAX_FIGURAS];
    for (k, c) in contornos.iter().enumerate() {
        let (ini, n) = juntar(elementos, c, &mut tramos, &mut nt)?;
        let signo = if c.profundidad % 2 == 0 { Signo::Come } else { Signo::Queda };
        figuras[k] = Some((FiguraT::Contorno { ini, n }, signo));
    }
    let lugar = Lugar::para(&mut tramos[..nt], Q64::CERO, memoria.len())?;
    let fondo = micras(p.profundidad)?;
    let paso_z = if p.paso_z > Q64::CERO { micras(p.paso_z)?.max(1) } else { fondo };
    let mut z = [0u32; 64];
    let nz = niveles(&[fondo], paso_z, &mut z).map_err(|_| ErrorGenerar::DemasiadoComplejo("por el tensor, hasta 64 niveles"))?;
    let capa = Capa { cara: Cara::Arriba, hacer: Hacer::Vaciado, herramienta: t, figuras, fondo: fondo as usize, tramos: &tramos[..nt] };
    let paso_mm = if p.vaciado.paso > Q64::CERO { p.vaciado.paso } else { p.diametro.mul(crate::generador::PASO_LATERAL) };
    let paso = paso_mm.mul(lugar.por_mm).piso().max(1) as usize;
    escribir(&capa, &lugar, p, memoria, Some(&z[..nz]), paso, w)?;
    Ok(Cortado { contornos: contornos.len() as u32, ..Cortado::default() })
}

/// Recorta las figuras cerradas de `elementos` con la fresa plana `t`: por fuera, cada figura de
/// afuera; por dentro (`por_dentro`), cada figura. La misma vuelta bajando de a un paso; pasante y
/// con puentes (`p.puentes`), la última vuelta salta en cada puente (6 mm de ancho; de alto 2 mm,
/// sin pasar de medio espesor).
pub fn recortar_por_el_tensor<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, t: u8, por_dentro: bool, memoria: &mut [u64], w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    use trayectorias::cadena::{ALTO_PUENTE, ANCHO_PUENTE};
    let contornos = cerrados(elementos, contornos)?;
    let fondo = micras(p.profundidad)?;
    let paso_z = if p.paso_z > Q64::CERO { micras(p.paso_z)?.max(1) } else { fondo };
    let pasante = p.espesor > Q64::CERO && p.profundidad >= p.espesor - Q64::de_fraccion(1, 10_000);
    let puentes = if pasante { p.puentes } else { 0 };
    let alto = micras(ALTO_PUENTE.min(p.espesor.mul(Q64::MEDIO)))?;
    let mut r = Cortado::default();
    let signo = if por_dentro { Signo::Come } else { Signo::Queda };
    for c in contornos.iter().filter(|c| por_dentro || c.profundidad == 0) {
        let mut tramos = [NADA; MAX_TRAMOS];
        let mut nt = 0;
        let (ini, n) = juntar(elementos, c, &mut tramos, &mut nt)?;
        // Lugar para la fresa y su camino (por fuera, alrededor de la figura).
        let lugar = Lugar::para(&mut tramos[..nt], p.diametro, memoria.len())?;
        let largo = techo(ANCHO_PUENTE.mul(lugar.por_mm)) as usize;
        let hacer = Hacer::Recorte { puentes, largo, alto: alto as usize, paso_z: paso_z as usize };
        let mut figuras = [None; MAX_FIGURAS];
        figuras[0] = Some((FiguraT::Contorno { ini, n }, signo));
        let capa = Capa { cara: Cara::Arriba, hacer, herramienta: t, figuras, fondo: fondo as usize, tramos: &tramos[..nt] };
        escribir(&capa, &lugar, p, memoria, None, 0, w)?;
        r.contornos += 1;
    }
    if r.contornos == 0 {
        return Err(ErrorGenerar::Parametro("por el tensor: la capa no tiene figuras para recortar"));
    }
    Ok(r)
}

/// Hace las ranuras de `elementos` con la fresa plana `t`: cada figura cerrada tiene que ser un
/// óvalo (dos rectas y dos semicírculos iguales). Del ancho de la fresa (al milésimo), la fresa va
/// por la línea de centros, de punta a punta, en cada nivel; más ancho, el óvalo se vacía como una
/// cajera (filas del medio hacia afuera y la vuelta con G41). Más angosto que la fresa, no va.
pub fn ranurar_por_el_tensor<F: FnMut(&[u8])>(elementos: &mut [Elemento], contornos: &mut [Contorno], p: &ParametrosCorte, t: u8, memoria: &mut [u64], w: &mut Escritor<F>) -> Result<Cortado, ErrorGenerar> {
    let nc = cerrados(elementos, contornos)?.len();
    let fondo = micras(p.profundidad)?;
    let paso_z = if p.paso_z > Q64::CERO { micras(p.paso_z)?.max(1) } else { fondo };
    let mut z = [0u32; 64];
    let nz = niveles(&[fondo], paso_z, &mut z).map_err(|_| ErrorGenerar::DemasiadoComplejo("por el tensor, hasta 64 niveles"))?;
    let radio_fresa = p.diametro.mul(Q64::MEDIO);
    let milesimo = Q64::de_fraccion(1, 1000);
    let mut r = Cortado::default();
    for k in 0..nc {
        let c = contornos[k];
        let (ini, n) = (c.ini as usize, c.n as usize);
        let (c1, c2, radio) = crate::agujeros::ovalo(&elementos[ini..ini + n]).ok_or(ErrorGenerar::Parametro("una figura de la capa no es una ranura (dos rectas y dos semicírculos iguales)"))?;
        if radio < radio_fresa - milesimo {
            return Err(ErrorGenerar::Parametro("la fresa es más ancha que la ranura"));
        }
        if radio <= radio_fresa + milesimo {
            // Del ancho de la fresa: la línea de centros, exacta.
            let mut tramos = [Tramo::Recta { a: (c1.x, c1.y), b: (c2.x, c2.y) }];
            let lugar = Lugar::para(&mut tramos, p.diametro, memoria.len())?;
            let mut figuras = [None; MAX_FIGURAS];
            figuras[0] = Some((FiguraT::Contorno { ini: 0, n: 1 }, Signo::Come));
            let capa = Capa { cara: Cara::Arriba, hacer: Hacer::Ranura, herramienta: t, figuras, fondo: fondo as usize, tramos: &tramos };
            escribir(&capa, &lugar, p, memoria, Some(&z[..nz]), 0, w)?;
        } else {
            // Más ancha: el óvalo solo, como una cajera.
            let mut uno = [Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 4];
            vaciar_por_el_tensor(&mut elementos[ini..ini + n], &mut uno, p, t, memoria, w)?;
        }
        r.contornos += 1;
    }
    Ok(r)
}

/// Desbasta el relieve de la rejilla `r` (las alturas exactas de la tabla, una por celda; las de
/// afuera de los contornos no se tocan) con la herramienta `t`, corrido `corrimiento` (el cero de
/// pieza). Cada celda es un punto de las hojas. Las alturas se miden desde el fondo del relieve, que
/// está a `p.profundidad` de la superficie; queda `sobremetal` sobre el relieve. Los niveles bajan de
/// a `p.paso_z` (0: de una). Cualquier punta sirve: se cuenta como plana de su diámetro (la bola y la
/// V cortan menos que la plana, nunca más). Devuelve cuántos niveles hubo.
#[allow(clippy::too_many_arguments)]
pub fn desbastar_relieve_por_el_tensor<F: FnMut(&[u8])>(
    r: &relieve::Rejilla,
    alturas: &[Q64],
    corrimiento: motor::q64::Punto2,
    sobremetal: Q64,
    p: &ParametrosCorte,
    t: u8,
    paso_lateral: Q64,
    memoria: &mut [u64],
    w: &mut Escritor<F>,
) -> Result<u32, ErrorGenerar> {
    let n = r.celdas();
    if p.diametro <= Q64::CERO {
        return Err(ErrorGenerar::Parametro("el relieve necesita una fresa con diámetro"));
    }
    if paso_lateral > p.diametro {
        return Err(ErrorGenerar::Parametro("el paso lateral del relieve no puede pasar el diámetro: quedarían crestas"));
    }
    if alturas.len() < n || sobremetal < Q64::CERO {
        return Err(ErrorGenerar::Parametro("por el tensor: la tabla del relieve no vale"));
    }
    let adentro = |h: Q64| h < relieve::LIMITE_RELIEVE;
    let Some(bajo) = alturas[..n].iter().copied().filter(|&h| adentro(h)).min() else {
        return Err(ErrorGenerar::Parametro("por el tensor: el relieve no tiene celdas"));
    };
    // Del primer nivel al más hondo, en micras desde la superficie.
    // Todo en ticks de 1 µm desde la superficie: cada celda termina a tantas micras enteras (las
    // más cercanas: 0,3 mm leído del texto no es exacto en Q64, y son 300 micras), y el nivel `d`
    // baja solo donde terminan a `d` o más. Multiplicar por mil es exacto.
    let mil = Q64::de_entero(1000);
    let ticks = |h: Q64| (p.profundidad - h - sobremetal).mul(mil).redondear();
    let hondo = ticks(bajo).max(0);
    let hondo = u32::try_from(hondo).map_err(|_| ErrorGenerar::Parametro("por el tensor: el relieve es demasiado hondo"))?;
    if hondo == 0 {
        return Ok(0);
    }
    let paso_z = if p.paso_z > Q64::CERO { micras(p.paso_z)?.max(1) } else { hondo };
    let mut z = [0u32; 64];
    let nz = niveles(&[hondo], paso_z, &mut z).map_err(|_| ErrorGenerar::DemasiadoComplejo("por el tensor, hasta 64 niveles"))?;
    // Cada celda es un punto; el (0, 0) de las hojas es el centro de la primera celda.
    let medio = r.paso.mul(Q64::MEDIO);
    let lugar = Lugar { punto: r.paso, por_mm: Q64::UNO / r.paso, origen: (r.origen.x + medio + corrimiento.x, r.origen.y + medio + corrimiento.y), ancho: r.nx, alto: r.ny };
    let paso_mm = if paso_lateral > Q64::CERO { paso_lateral } else { p.diametro.mul(Q64::MEDIO) };
    let paso = (paso_mm / r.paso).piso().max(1) as usize;
    escribir_con(&lugar, p, t, hondo as usize, &[], memoria, w, |radio, figura, mesa, sale| {
        for &d in &z[..nz] {
            // La hoja: las celdas que terminan a `d` micras o más de la superficie.
            let nivel = d as i64;
            figura.bits.fill(0);
            for j in 0..r.ny {
                let fila = &alturas[j * r.nx..(j + 1) * r.nx];
                let mut i = 0;
                while i < r.nx {
                    let baja = |h: Q64| adentro(h) && ticks(h) >= nivel;
                    if !baja(fila[i]) {
                        i += 1;
                        continue;
                    }
                    let i0 = i;
                    while i + 1 < r.nx && baja(fila[i + 1]) {
                        i += 1;
                    }
                    figura.poner(i0, j, i, j);
                    i += 1;
                }
            }
            sale(Paso::Nivel(d as usize));
            maquinado::capa::vaciar(figura, radio, paso, mesa, &mut *sale);
        }
        Ok(())
    })?;
    Ok(nz as u32)
}

/// Encadena y anida las figuras de la capa; tienen que ser cerradas. Quedan en orden de anidado:
/// primero las de afuera (cada una come o deja sobre lo anterior).
fn cerrados<'c>(elementos: &mut [Elemento], contornos: &'c mut [Contorno]) -> Result<&'c [Contorno], ErrorGenerar> {
    let nc = encadenar(elementos, contornos, TOLERANCIA_UNION);
    if nc > contornos.len() {
        return Err(ErrorGenerar::DemasiadosContornos { necesarios: nc });
    }
    let contornos = &mut contornos[..nc];
    anidar(elementos, contornos);
    if contornos.iter().any(|c| !c.cerrado) {
        return Err(ErrorGenerar::Parametro("por el tensor: solo figuras cerradas"));
    }
    if nc == 0 {
        return Err(ErrorGenerar::Parametro("por el tensor: la capa no tiene figuras"));
    }
    contornos.sort_unstable_by_key(|c| c.profundidad);
    Ok(contornos)
}

/// Suma a `tramos` (desde `nt`) los tramos de un contorno del dibujo, en milímetros: cada uno
/// empieza donde terminó el anterior (el contorno cierra justo). Devuelve desde dónde y cuántos.
fn juntar(elementos: &[Elemento], c: &Contorno, tramos: &mut [Tramo], nt: &mut usize) -> Result<(u16, u16), ErrorGenerar> {
    let n = c.n as usize;
    if n > MAX_TRAMOS || *nt + n > tramos.len() {
        return Err(ErrorGenerar::DemasiadoComplejo("por el tensor, hasta 64 tramos por figura y 256 por capa"));
    }
    let cadena = &elementos[c.ini as usize..c.ini as usize + n];
    for (j, e) in cadena.iter().enumerate() {
        let a = cadena[(j + n - 1) % n].figura.fin();
        let b = e.figura.fin();
        tramos[*nt + j] = match e.figura {
            Figura::Linea { .. } => Tramo::Recta { a: (a.x, a.y), b: (b.x, b.y) },
            Figura::Arco { c, r, barrido, .. } => Tramo::Arco { c: (c.x, c.y), r, a: (a.x, a.y), b: (b.x, b.y), antihorario: barrido > Q64::CERO },
        };
    }
    let ini = *nt as u16;
    *nt += n;
    Ok((ini, n as u16))
}

/// La cara del tensor en la máquina: la medida del punto y dónde cae su (0, 0).
struct Lugar {
    punto: Q64,
    por_mm: Q64,
    origen: (Q64, Q64),
    ancho: usize,
    alto: usize,
}

impl Lugar {
    /// La cara para los tramos (en mm; quedan pasados a puntos) con `afuera` mm más de cada lado:
    /// el punto más fino con el que las seis hojas entran en `palabras` palabras.
    fn para(tramos: &mut [Tramo], afuera: Q64, palabras_hay: usize) -> Result<Lugar, ErrorGenerar> {
        // La caja de las figuras (los arcos, con su círculo entero).
        let (mut x0, mut y0, mut x1, mut y1) = (Q64::MAX, Q64::MAX, Q64::MIN, Q64::MIN);
        for t in tramos.iter() {
            let (a, b) = match *t {
                Tramo::Recta { a, b } => (a, b),
                Tramo::Arco { c, r, .. } => ((c.0 - r, c.1 - r), (c.0 + r, c.1 + r)),
            };
            (x0, y0, x1, y1) = (x0.min(a.0).min(b.0), y0.min(a.1).min(b.1), x1.max(a.0).max(b.0), y1.max(a.1).max(b.1));
        }
        let (x0, y0, x1, y1) = (x0 - afuera, y0 - afuera, x1 + afuera, y1 + afuera);
        let mut lugar = None;
        for (num, den) in PUNTOS {
            let k = Q64::de_fraccion(den, num);
            let (an, al) = ((x1 - x0).mul(k).piso() + 2 * MARGEN + 2, (y1 - y0).mul(k).piso() + 2 * MARGEN + 2);
            if an > 0 && al > 0 && palabras(an as usize) * al as usize * HOJAS <= palabras_hay {
                // El punto (0, 0) de la cara, sobre la trama de los puntos.
                let (ix, iy) = (x0.mul(k).piso() - MARGEN, y0.mul(k).piso() - MARGEN);
                let punto = Q64::de_fraccion(num, den);
                lugar = Some(Lugar { punto, por_mm: k, origen: (punto.mul(Q64::de_entero(ix)), punto.mul(Q64::de_entero(iy))), ancho: an as usize, alto: al as usize });
                break;
            }
        }
        let l = lugar.ok_or(ErrorGenerar::DemasiadoComplejo("por el tensor: la figura no entra en la memoria de las hojas"))?;
        let a_puntos = |q: (Q64, Q64)| ((q.0 - l.origen.0).mul(l.por_mm), (q.1 - l.origen.1).mul(l.por_mm));
        for t in tramos.iter_mut() {
            *t = match *t {
                Tramo::Recta { a, b } => Tramo::Recta { a: a_puntos(a), b: a_puntos(b) },
                Tramo::Arco { c, r, a, b, antihorario } => Tramo::Arco { c: a_puntos(c), r: r.mul(l.por_mm), a: a_puntos(a), b: a_puntos(b), antihorario },
            };
        }
        Ok(l)
    }
}

/// Lo que mide en micras enteras (redondeado al µm).
fn micras(v: Q64) -> Result<u32, ErrorGenerar> {
    let m = v.dividir(MICRA).map_or(0, |m| m.redondear().max(0));
    if m == 0 {
        return Err(ErrorGenerar::Parametro("la profundidad debe ser mayor que cero"));
    }
    u32::try_from(m).map_err(|_| ErrorGenerar::Parametro("por el tensor: la profundidad es demasiado grande"))
}

/// El entero de arriba.
fn techo(v: Q64) -> i64 {
    let p = v.piso();
    if Q64::de_entero(p) < v { p + 1 } else { p }
}

/// Hace la capa con la fresa de la operación y la escribe con el escritor de la máquina. Con
/// `niveles`, la capa se hace una vez por nivel (el vaciado); sin ellos, una vez (el recorte baja
/// solo).
fn escribir<F: FnMut(&[u8])>(capa: &Capa, lugar: &Lugar, p: &ParametrosCorte, memoria: &mut [u64], niveles: Option<&[u32]>, paso: usize, w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    escribir_con(lugar, p, capa.herramienta, capa.fondo, capa.tramos, memoria, w, |r_puntos, figura, mesa, sale| {
        let setup = [Herramienta { numero: capa.herramienta, tipo: Tipo::Plana, diametro: 2 * r_puntos, largo_util: capa.fondo }];
        let h = capa.revisar(&setup).map_err(|_| ErrorGenerar::Parametro("por el tensor: la figura no va con esa herramienta"))?;
        match niveles {
            Some(z) => {
                for &zi in z {
                    sale(Paso::Nivel(zi as usize));
                    capa.hacer(h, figura, mesa, paso, &mut *sale);
                }
            }
            None => capa.hacer(h, figura, mesa, paso, &mut *sale),
        }
        Ok(())
    })
}

/// Lo común de toda operación por el tensor: las seis hojas de la memoria que dio quien llama, el
/// escritor del maquinado (con el decimal exacto) y, paso por paso, lo que escribe pasado al
/// escritor de la máquina, que pone la trama y los decimales. `hacer` recibe el radio de la fresa en
/// puntos (hacia arriba: con el punto de prudencia del tensor, el centro nunca pasa del lugar de la
/// fresa de verdad), la hoja de la figura, la mesa y por dónde salen los pasos. La herramienta `t`
/// ya está puesta; la pared, si la hay, la da su registro D.
#[allow(clippy::too_many_arguments)]
fn escribir_con<F: FnMut(&[u8])>(
    lugar: &Lugar,
    p: &ParametrosCorte,
    t: u8,
    fondo: usize,
    tramos: &[Tramo],
    memoria: &mut [u64],
    w: &mut Escritor<F>,
    hacer: impl FnOnce(usize, &mut Hoja, &mut Mesa, &mut dyn FnMut(Paso)) -> Result<(), ErrorGenerar>,
) -> Result<(), ErrorGenerar> {
    let r_puntos = techo(p.diametro.mul(Q64::MEDIO) / lugar.punto).max(1) as usize;
    // Las hojas, de la memoria que dio quien llama.
    let n = palabras(lugar.ancho) * lugar.alto;
    if memoria.len() < HOJAS * n {
        return Err(ErrorGenerar::DemasiadoComplejo("por el tensor: la figura no entra en la memoria de las hojas"));
    }
    let (uno, resto) = memoria.split_at_mut(n);
    let (b0, resto) = resto.split_at_mut(n);
    let (b1, resto) = resto.split_at_mut(n);
    let (b2, resto) = resto.split_at_mut(n);
    let (b3, resto) = resto.split_at_mut(n);
    let b4 = &mut resto[..n];
    let hoja = |b| Hoja::nueva(lugar.ancho, lugar.alto, b).map_err(ErrorGenerar::DemasiadoComplejo);
    let mut figura = hoja(uno)?;
    let mut mesa = Mesa { h: [hoja(b0)?, hoja(b1)?, hoja(b2)?, hoja(b3)?, hoja(b4)?] };
    let mut texto = [0u8; 16 * 1024];
    let mut e = maquinado::salida::Escritor::nuevo(&mut texto, lugar.punto, p.z_seguro, p.avance, p.avance_z)
        .con_lugar(lugar.origen, p.z_superficie, MICRA)
        .con_decimales(None)
        .con_tramos(tramos);
    e.usar(t, r_puntos, fondo);
    let mut mal: Option<ErrorGenerar> = None;
    let mut pasar = |e: &mut maquinado::salida::Escritor, paso: Option<Paso>, mal: &mut Option<ErrorGenerar>| {
        if mal.is_some() {
            return;
        }
        let r = match paso {
            Some(p) => e.paso(p),
            None => e.levantar(),
        };
        if r.is_err() {
            *mal = Some(ErrorGenerar::DemasiadoComplejo("por el tensor: un paso no entra en el texto"));
        } else if let Err(m) = reescribir(e.texto(), w) {
            *mal = Some(m);
        }
        e.largo = 0;
    };
    let hecho = hacer(r_puntos, &mut figura, &mut mesa, &mut |paso| pasar(&mut e, Some(paso), &mut mal));
    pasar(&mut e, None, &mut mal);
    w.olvidar_avance();
    hecho?;
    mal.map_or(Ok(()), Err)
}

/// Vuelve a escribir el código G del maquinado con el escritor de la máquina: los códigos tal
/// cual (G41 ↔ G42 y G2 ↔ G3 si la trama va en espejo) y los valores de nuevo, con sus decimales.
fn reescribir<F: FnMut(&[u8])>(texto: &[u8], w: &mut Escritor<F>) -> Result<(), ErrorGenerar> {
    let ilegible = ErrorGenerar::Parametro("por el tensor: un valor del programa no se entiende");
    for linea in texto.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        for (k, palabra) in linea.split(|&c| c == b' ').filter(|p| !p.is_empty()).enumerate() {
            match palabra[0] {
                l @ (b'X' | b'Y' | b'Z' | b'I' | b'J' | b'F') => {
                    w.palabra(l as char, Q64::leer(&palabra[1..]).ok_or(ilegible)?);
                }
                _ => {
                    if k > 0 {
                        w.texto(" ");
                    }
                    w.texto(core::str::from_utf8(palabra).map_err(|_| ilegible)?);
                }
            }
        }
        w.fin();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::generador_relieve::{tallar, ParamRelieve};
    use crate::trayectoria::{Interprete, TipoMovimiento};
    use motor::q64::{Punto2, Punto3};
    use relieve::fresa::{adonde_baja, largo_huella, Fresa, Punta};
    use relieve::pasadas::Direccion;
    use relieve::{largo_trabajo, Forma, FormaRelieve, Mezcla, Rejilla, Tabla};
    use std::string::String;
    use std::vec;

    fn num(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }

    /// La fresa plana de radio `radio` simulada en continuo por el programa: lo más bajo que llegó
    /// sobre cada celda de la rejilla, y cuántas Z distintas cortaron.
    fn simular(g: &str, r: &Rejilla, radio: f64) -> (std::vec::Vec<f64>, usize) {
        let paso = num(r.paso);
        let (ox, oy) = (num(r.origen.x), num(r.origen.y));
        let mut comido = vec![f64::INFINITY; r.celdas()];
        let mut zs = std::vec::Vec::new();
        let k = (radio / paso) as isize + 2;
        let mut mirar = |m: crate::trayectoria::Movimiento| {
            if m.tipo == TipoMovimiento::Rapido {
                return;
            }
            let pasos = (num(m.longitud) / paso * 16.0).ceil().max(1.0) as i64;
            let zf = num(m.tramo.fin().z);
            if (num(m.tramo.inicio().z) - zf).abs() < 1e-9 && !zs.iter().any(|&z: &f64| (z - zf).abs() < 1e-9) {
                zs.push(zf);
            }
            for s in 0..=pasos {
                let p = m.tramo.evaluar(Q64::de_fraccion(s, pasos));
                let (x, y, z) = (num(p.x), num(p.y), num(p.z));
                let (ci, cj) = (((x - ox) / paso - 0.5).round() as isize, ((y - oy) / paso - 0.5).round() as isize);
                for dj in -k..=k {
                    for di in -k..=k {
                        let (i, j) = (ci + di, cj + dj);
                        if i < 0 || j < 0 || i as usize >= r.nx || j as usize >= r.ny {
                            continue;
                        }
                        let (cx, cy) = (ox + (i as f64 + 0.5) * paso, oy + (j as f64 + 0.5) * paso);
                        if (cx - x).powi(2) + (cy - y).powi(2) <= radio * radio + 1e-9 {
                            let c = j as usize * r.nx + i as usize;
                            comido[c] = comido[c].min(z);
                        }
                    }
                }
            }
        };
        let mut it = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO);
        for l in crate::gcode::Lineas::nuevo(g.as_bytes()) {
            if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
                mirar(m);
                while let Some(m) = it.siguiente() {
                    mirar(m);
                }
            }
        }
        it.fin().unwrap();
        while let Some(m) = it.siguiente() {
            mirar(m);
        }
        (comido, zs.len())
    }

    /// El desbaste del relieve por el tensor contra el de siempre, con la misma fresa plana Ø6 sobre
    /// un relieve con un domo, dos crestas y un martelado (40 × 40 mm, celdas de 0,25): ninguno se
    /// mete en la pieza más el sobremetal; se compara lo que deja cada uno y cuánto escribe.
    #[test]
    fn el_desbaste_del_relieve_por_el_tensor() {
        let q = Q64::de_entero;
        let r = Rejilla::cubrir(Punto2::ORIGEN, Punto2::de_enteros(40, 40), Q64::de_fraccion(1, 4)).unwrap();
        let (mut a, mut d, mut t) = (vec![Q64::CERO; r.celdas()], vec![0i64; r.celdas()], vec![0i64; largo_trabajo(r.nx.max(r.ny))]);
        let mut tabla = Tabla::nueva(r, &mut a, &mut d, &mut t).unwrap();
        let caja = |x0: i64, y0: i64, x1: i64, y1: i64| [Punto2::de_enteros(x0, y0), Punto2::de_enteros(x1, y0), Punto2::de_enteros(x1, y1), Punto2::de_enteros(x0, y1)];
        let forma = |forma, altura, mezcla| FormaRelieve { forma, altura: q(altura), base: Q64::CERO, mezcla };
        tabla.aplicar(&caja(1, 1, 39, 39), &forma(Forma::Plano, 0, Mezcla::Sumar)).unwrap();
        tabla.aplicar(&caja(3, 3, 19, 19), &forma(Forma::Domo, 4, Mezcla::Mayor)).unwrap();
        tabla.aplicar(&caja(22, 4, 37, 18), &forma(Forma::Angulo(q(40)), 5, Mezcla::Mayor)).unwrap();
        let rombo = [Punto2::de_enteros(10, 22), Punto2::de_enteros(19, 30), Punto2::de_enteros(10, 38), Punto2::de_enteros(2, 30)];
        tabla.aplicar(&rombo, &forma(Forma::Angulo(q(60)), 6, Mezcla::Mayor)).unwrap();
        let textura = Forma::Textura(relieve::texturas::Textura::Martelado, q(3), q(30));
        tabla.aplicar(&caja(22, 22, 38, 38), &forma(textura, 2, Mezcla::Mayor)).unwrap();
        let sobremetal = Q64::MEDIO;
        let p = ParametrosCorte { diametro: q(6), profundidad: q(7), paso_z: q(2), z_superficie: Q64::CERO, z_seguro: q(5), avance: q(2000), avance_z: q(500), decimales: 3, ..ParametrosCorte::default() };
        // Por el tensor.
        let mut mem = vec![0u64; PALABRAS];
        let mut g = String::new();
        let t0 = std::time::Instant::now();
        let mut w = crate::generador::escritor(|l: &[u8]| g.push_str(core::str::from_utf8(l).unwrap()), 3);
        let niveles = desbastar_relieve_por_el_tensor(&r, tabla.alturas(), Punto2::ORIGEN, sobremetal, &p, 3, Q64::CERO, &mut mem, &mut w).unwrap();
        drop(w);
        let t_tensor = t0.elapsed().as_secs_f64();
        // El de siempre (la tabla de la fresa, prudente a lo largo de la fila).
        let fresa = Fresa { punta: Punta::Plana, radio: q(3) };
        let mut huella = vec![Q64::CERO; largo_huella(fresa.radio_celdas(r.paso))];
        let mut z = vec![Q64::CERO; r.celdas()];
        let t0 = std::time::Instant::now();
        adonde_baja(&tabla, &fresa, Direccion::X, &mut huella, &mut z).unwrap();
        let mut v = String::new();
        let mut w = crate::generador::escritor(|l: &[u8]| v.push_str(core::str::from_utf8(l).unwrap()), 3);
        let o = ParamRelieve { acabado: false, direccion: Direccion::X, paso_lateral: Q64::CERO, sobremetal };
        tallar(&r, &z, Punto2::ORIGEN, &o, &p, &mut w).unwrap();
        drop(w);
        let t_viejo = t0.elapsed().as_secs_f64();
        let h = tabla.alturas();
        for (nombre, prog, t) in [("tensor", &g, t_tensor), ("de siempre", &v, t_viejo)] {
            let (comido, n_z) = simular(prog, &r, 3.0);
            let (mut hondo, mut mal, mut deja, mut celdas, mut alto) = (0f64, 0usize, 0f64, 0usize, 0f64);
            for c in 0..r.celdas() {
                if h[c] >= relieve::LIMITE_RELIEVE {
                    assert!(!comido[c].is_finite() || comido[c] >= -1e-9, "{nombre}: la fresa toca lo de afuera del relieve");
                    continue;
                }
                let fin = -7.0 + num(h[c]) + 0.5;
                let llego = comido[c].min(0.0);
                celdas += 1;
                deja += llego - fin;
                alto = alto.max(llego - fin);
                if fin - llego > 0.0005 + 1e-9 {
                    mal += 1;
                    hondo = hondo.max(fin - llego);
                }
            }
            let lineas = prog.lines().count();
            std::eprintln!("desbaste del relieve {nombre}: {lineas} líneas en {t:.3} s, {n_z} alturas de corte; se mete {hondo:.4} mm en {mal} celdas; deja {:.3} mm en promedio, {alto:.3} lo más", deja / celdas as f64);
            assert_eq!(mal, 0, "{nombre}: la fresa se mete en la pieza");
        }
        assert_eq!(niveles, 4, "de 0 a −6,5 de a 2: −2, −4, −6 y −6,5");
        let zs: std::vec::Vec<f64> = g.lines().filter_map(|l| l.split(' ').find(|p| p.starts_with('Z'))).map(|p| p[1..].parse().unwrap()).collect();
        assert!(zs.iter().all(|z| [5.0, -2.0, -4.0, -6.0, -6.5].contains(z)), "solo las alturas de los niveles: {zs:?}");
        if std::env::var_os("CAM_DIBUJO").is_some() {
            std::eprintln!("{}", &g[..g.len().min(3000)]);
        }
        // Lo que no vale.
        let mut w = crate::generador::escritor(|_: &[u8]| {}, 3);
        assert!(desbastar_relieve_por_el_tensor(&r, tabla.alturas(), Punto2::ORIGEN, sobremetal, &p, 3, q(7), &mut mem, &mut w).is_err());
        assert!(desbastar_relieve_por_el_tensor(&r, tabla.alturas(), Punto2::ORIGEN, sobremetal, &p, 3, Q64::CERO, &mut mem[..10], &mut w).is_err());
    }
}
