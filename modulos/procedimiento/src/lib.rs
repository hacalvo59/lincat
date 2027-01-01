//! Un solo procedimiento para todo.
//!
//! - **Lugares:** el tensor. Casillas numeradas de 128 bits; solas no hacen nada. Cada casilla
//!   guarda un entero: un símbolo, una cuenta o una medida en Q64.64 (`motor::q64`, el número de
//!   LINCAT). El procedimiento no sabe cuál es cuál: suma, copia y busca en tablas, así que una
//!   medida en Q64 sale tan exacta como entró. Los lugares los da quien llama
//!   ([`bytes_memoria`]).
//! - **Tablas:** chicas y fijas; la respuesta está en el cruce. Cada casilla de una tabla dice
//!   qué se escribe y qué se lleva al paso siguiente.
//! - **Recorrido:** pasa de lugar en lugar, mira el cruce y se lleva lo que diga la tabla
//!   (el «me llevo uno»).
//! - **Texto W:** dice dónde mirar, en qué tabla y qué se lleva. El procesador no sabe si está
//!   sumando, atendiendo un botón o cualquier otra cosa.
//!
//! Cuatro órdenes, nada más:
//!
//! ```text
//! RECORRE <tabla> <desde> <hasta> <paso> LEE <corrimientos…> ESCRIBE <corrimiento> LLEVA <al empezar> <dónde queda al final>
//! UBICA <desde> <hasta> <paso> FILA <corrimiento> COLUMNA <corrimiento> EN <lugar> <ancho> ESCRIBE <corrimiento>
//! DESPLIEGA <desde> <hasta> <paso> EN <índice> <hoja> <ancho> CORRE <partes…> ESCRIBE <lugar> LLEVA <al empezar> <dónde queda al final> CUENTA <lugar> [DONDE <lista>]
//! CAMINA <tabla> <hoja> <ancho> <alto> DESDE <hoja> ESCRIBE <lugar> CUENTA <lugar> PISA <hoja> [AGREGA <lista>]
//! ```
//!
//! Y una forma de repetir, que no es una orden sino un bloque del texto:
//!
//! ```text
//! REPITE <tope>
//!    …renglones…
//! HASTA CERO <lugar>
//! ```
//!
//! Corre el bloque, mira el lugar y vuelve a correrlo hasta que quede en cero. Si después de
//! `tope` vueltas no quedó en cero, lo dice (no se queda colgado). Los bloques pueden ir uno
//! dentro de otro.
//!
//! Y un bloque con nombre, como un subprograma del código G (no recibe nada, no devuelve nada,
//! no tiene variables propias: trabaja sobre los mismos lugares):
//!
//! ```text
//! BLOQUE <nombre>
//!    …renglones…
//! FIN
//! HACE <nombre>
//! ```
//!
//! Al pasar, el BLOQUE no se corre; HACE lo corre donde está escrito. Un bloque que se hace a sí
//! mismo sin fin se corta en `MAX_HONDO` y se dice.
//!
//! Lugares con nombre e instrucciones que quedan puestas (como F1000 en el código G):
//!
//! ```text
//! LUGAR <nombre> <lugar>      # le da nombre a un lugar (no se corre)
//! <nombre> <valor>            # pone el valor en ese lugar: RADIO 3
//! REPITE <tope> VECES <lugar o nombre>
//!    …renglones…
//! HASTA
//! ```
//!
//! REPITE … VECES corre el bloque tantas veces como diga el lugar al empezar (cero: ninguna); si
//! dice más que el tope, lo dice.
//!
//! RECORRE: en cada paso arma el cruce con lo que se lleva y lo que lee de los lugares (cada
//! uno es una dimensión de la tabla), escribe lo que dice la casilla y se lleva lo que dice.
//! UBICA: en cada paso mira el lugar que está en la fila y la columna que leyó (una hoja
//! guardada en los lugares) y lo escribe. Resolver es ubicar.
//! DESPLIEGA: cuando la casilla guarda una secuencia y no un número. Cada símbolo leído busca
//! en el índice dónde empieza su secuencia, cuántos elementos tiene y cuánto avanza; copia la
//! secuencia (elementos de `ancho` lugares) una detrás de otra, corriendo las partes nombradas
//! por lo que se lleva, y se lleva su avance. Correr es mover el cuadro, no calcular la forma.
//! Con DONDE, cada símbolo se corre además por su lugar en la lista (un valor por cada parte, en
//! el orden de CORRE): la misma secuencia puesta en lugares sueltos, como un ciclo en cada agujero.
//! CAMINA: cuando el camino no es fijo sino que lo da la forma. Camina por la forma de `hoja`,
//! empezando en el primer uno de la hoja DESDE. En cada paso arma el cruce con la dirección que
//! lleva y los cuatro vecinos (este, sur, oeste, norte: un uno donde hay forma). La primera y la
//! última fila y columna de cada hoja son su marco: siempre 0 (fuera de la hoja no hay forma); si la
//! figura lo toca, se dice; la tabla dice la dirección nueva y da el paso. Al empezar no lleva dirección:
//! usa la fila de arranque de la tabla (la quinta). Termina cuando vuelve al comienzo para dar el
//! mismo primer paso. Escribe dónde pisó (fila × ancho + columna, dentro de la hoja) y marca un
//! uno en la hoja PISA por cada lugar pisado. Con AGREGA, el camino va detrás de los anteriores
//! y la lista lleva cuántos caminos hay y el largo de cada uno (un largo cero cuando no encontró
//! nada: sirve de separador).

#![no_std]

/// Una tabla: su nombre, la base de cada dimensión (cuántos valores toma lo que se lee) y sus
/// casillas. Cada casilla: lo que se escribe (byte alto) y lo que se lleva (byte bajo).
pub type Tabla<'a> = (&'a str, u16, &'a [u16]);

/// Cuántos HACE uno dentro de otro, como mucho.
pub const MAX_HONDO: usize = 16;

/// Lecturas de RECORRE y partes que se corren en DESPLIEGA, como mucho.
pub const MAX_PARTES: usize = 8;

/// Lo que se escribe y lo que se lleva, juntos en una casilla de tabla.
pub const fn casilla(escribe: u16, lleva: u16) -> u16 {
    (escribe << 8) | lleva
}

/// Lo que puede salir mal al leer el texto o al recorrer. Siempre se dice, nunca se calla.
#[derive(Debug, PartialEq, Eq)]
pub enum Falla {
    OrdenDesconocida(usize),
    Falta(usize),
    NumeroMalo(usize),
    TablaDesconocida(usize),
    FueraDeLugares(usize),
    FueraDeTabla(usize),
    NoTermina(usize),
    BloqueDesconocido(usize),
    LugarDesconocido(usize),
    MasQueElTope(usize),
    DemasiadoHondo(usize),
    DemasiadasLecturas(usize),
    /// En una figura solo hay 0 (no se toca) y 1 (se come): cualquier otro valor se dice.
    NoEsFigura(usize),
    /// La figura toca el marco de la hoja (su primera o última fila o columna, que son siempre 0).
    TocaElMarco(usize),
}

/// Lo que ocupan `n` lugares: quien llama los reserva y los da como `&mut [i128]`.
pub const fn bytes_memoria(n: usize) -> usize {
    n * core::mem::size_of::<i128>()
}

/// Corre el texto W sobre los lugares, con las tablas dadas. Los resultados quedan en los
/// lugares: se leen de ahí.
pub fn correr(texto: &str, tablas: &[Tabla], lugares: &mut [i128]) -> Result<(), Falla> {
    bloque(texto, Pos { n: 0, b: 0 }, usize::MAX, 0, tablas, lugares)
}

/// Dónde está un renglón: su número (desde 0) y el byte donde empieza. El texto se lee de
/// corrido desde ahí, sin volver a contar los renglones desde el principio.
#[derive(Clone, Copy)]
struct Pos {
    n: usize,
    b: usize,
}

/// Los renglones desde `p`: dónde está cada uno, dónde está el siguiente y su orden (sin el
/// comentario).
fn renglones(texto: &str, p: Pos) -> impl Iterator<Item = (Pos, Pos, core::str::SplitWhitespace<'_>)> {
    let mut pos = p;
    texto[p.b..].split_inclusive('\n').map(move |l| {
        let aqui = pos;
        pos = Pos { n: pos.n + 1, b: pos.b + l.len() };
        (aqui, pos, l.split('#').next().unwrap_or("").split_whitespace())
    })
}

/// Un lugar dicho por número o por su nombre (declarado con LUGAR en cualquier renglón).
fn lugar_dicho(texto: &str, n: usize, t: &str) -> Result<i64, Falla> {
    if let Ok(v) = t.parse() {
        return Ok(v);
    }
    nombre_de_lugar(texto, t).ok_or(Falla::LugarDesconocido(n))
}

/// El lugar que lleva ese nombre, si alguno lo declara.
fn nombre_de_lugar(texto: &str, nombre: &str) -> Option<i64> {
    renglones(texto, Pos { n: 0, b: 0 }).find_map(|(_, _, mut q)| (q.next() == Some("LUGAR") && q.next() == Some(nombre)).then(|| q.next()?.parse().ok()).flatten())
}

/// El FIN que cierra el BLOQUE del renglón `n`, buscado desde `desde`: dónde está y el que sigue.
fn fin_de_bloque(texto: &str, desde: Pos, n: usize) -> Result<(Pos, Pos), Falla> {
    for (aqui, sigue, mut q) in renglones(texto, desde) {
        match q.next() {
            Some("FIN") => return Ok((aqui, sigue)),
            Some("BLOQUE") => return Err(Falla::Falta(n + 1)),
            _ => {}
        }
    }
    Err(Falla::Falta(n + 1))
}

/// Corre los renglones desde `desde` hasta el renglón `hasta` (sin él; contados desde 0).
fn bloque(texto: &str, desde: Pos, hasta: usize, hondo: usize, tablas: &[Tabla], lugares: &mut [i128]) -> Result<(), Falla> {
    let mut lector = renglones(texto, desde);
    while let Some((aqui, sigue, mut p)) = lector.next() {
        let n = aqui.n;
        if n >= hasta {
            break;
        }
        match p.next() {
            None => {}
            Some("RECORRE") => recorre(n + 1, &mut p, tablas, lugares)?,
            Some("UBICA") => ubica(n + 1, &mut p, lugares)?,
            Some("DESPLIEGA") => despliega(n + 1, &mut p, lugares)?,
            Some("CAMINA") => camina(n + 1, &mut p, tablas, lugares)?,
            Some("REPITE") => {
                let tope = numero(n + 1, &mut p)?;
                // VECES: tantas vueltas como diga el lugar al empezar.
                let veces = match p.next() {
                    None => None,
                    Some("VECES") => Some(lugar(n + 1, lugares, lugar_dicho(texto, n + 1, p.next().ok_or(Falla::Falta(n + 1))?)?)?),
                    Some(_) => return Err(Falla::Falta(n + 1)),
                };
                // Dónde termina el bloque: el HASTA que le corresponde.
                let mut hondo_repite = 0;
                let mut fin = None;
                for (en, despues, mut q) in renglones(texto, sigue) {
                    if en.n >= hasta {
                        break;
                    }
                    match q.next() {
                        Some("REPITE") => hondo_repite += 1,
                        Some("HASTA") if hondo_repite == 0 => {
                            fin = Some((en, despues, q));
                            break;
                        }
                        Some("HASTA") => hondo_repite -= 1,
                        _ => {}
                    }
                }
                let (fin, despues, mut q) = fin.ok_or(Falla::Falta(n + 1))?;
                if let Some(v) = veces {
                    if v > tope as i128 {
                        return Err(Falla::MasQueElTope(n + 1));
                    }
                    for _ in 0..v {
                        bloque(texto, sigue, fin.n, hondo, tablas, lugares)?;
                    }
                } else {
                    palabra(fin.n + 1, &mut q, "CERO")?;
                    let mira = lugar_dicho(texto, fin.n + 1, q.next().ok_or(Falla::Falta(fin.n + 1))?)?;
                    let mut quedo_en_cero = false;
                    for _ in 0..tope {
                        bloque(texto, sigue, fin.n, hondo, tablas, lugares)?;
                        if lugar(fin.n + 1, lugares, mira)? == 0 {
                            quedo_en_cero = true;
                            break;
                        }
                    }
                    if !quedo_en_cero {
                        return Err(Falla::NoTermina(n + 1));
                    }
                }
                lector = renglones(texto, despues);
            }
            // Al pasar, el bloque con nombre no se corre: se salta hasta su FIN.
            Some("BLOQUE") => lector = renglones(texto, fin_de_bloque(texto, sigue, n)?.1),
            Some("HACE") => {
                if hondo >= MAX_HONDO {
                    return Err(Falla::DemasiadoHondo(n + 1));
                }
                let nombre = p.next().ok_or(Falla::Falta(n + 1))?;
                let (_, adentro, _) = renglones(texto, Pos { n: 0, b: 0 })
                    .find(|(_, _, q)| {
                        let mut q = q.clone();
                        q.next() == Some("BLOQUE") && q.next() == Some(nombre)
                    })
                    .ok_or(Falla::BloqueDesconocido(n + 1))?;
                let (fin, _) = fin_de_bloque(texto, adentro, adentro.n - 1)?;
                bloque(texto, adentro, fin.n, hondo + 1, tablas, lugares)?;
            }
            Some("LUGAR") => {}
            // Un nombre de lugar con un valor: la instrucción que queda puesta (RADIO 3).
            Some(otra) => match nombre_de_lugar(texto, otra) {
                Some(l) => {
                    let v = valor(n + 1, &mut p)?;
                    poner(n + 1, lugares, l, v)?;
                }
                None => return Err(Falla::OrdenDesconocida(n + 1)),
            },
        }
    }
    Ok(())
}

/// El próximo número del renglón: un lugar, un tope o un corrimiento.
fn numero<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>) -> Result<i64, Falla> {
    p.next().ok_or(Falla::Falta(n))?.parse().map_err(|_| Falla::NumeroMalo(n))
}

/// El próximo valor del renglón: lo que se pone en un lugar (cualquier entero de la casilla).
fn valor<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>) -> Result<i128, Falla> {
    p.next().ok_or(Falla::Falta(n))?.parse().map_err(|_| Falla::NumeroMalo(n))
}

/// La próxima palabra tiene que ser `esperada`.
fn palabra<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, esperada: &str) -> Result<(), Falla> {
    if p.next() == Some(esperada) { Ok(()) } else { Err(Falla::Falta(n)) }
}

/// Los lugares del recorrido, de `desde` hacia `hasta` con `paso` (con signo).
fn pasos(desde: i64, hasta: i64, paso: i64) -> impl Iterator<Item = i64> {
    let mut i = desde;
    let vueltas = if paso == 0 { 0 } else { ((hasta - desde) / paso).max(-1) + 1 };
    (0..vueltas).map(move |_| {
        let ahora = i;
        i += paso;
        ahora
    })
}

fn lugar(n: usize, lugares: &[i128], i: i64) -> Result<i128, Falla> {
    usize::try_from(i).ok().and_then(|i| lugares.get(i)).copied().ok_or(Falla::FueraDeLugares(n))
}

/// Un lugar que dice otro lugar, un largo o una cuenta: tiene que caber en un i64 (si no, se
/// sale de los lugares de todos modos).
fn lugar_i64(n: usize, lugares: &[i128], i: i64) -> Result<i64, Falla> {
    i64::try_from(lugar(n, lugares, i)?).map_err(|_| Falla::FueraDeLugares(n))
}

/// Un lugar leído como una dimensión de una tabla de base `base`: de 0 a `base − 1`.
fn en_la_base(n: usize, lugares: &[i128], i: i64, base: u16) -> Result<usize, Falla> {
    let v = lugar(n, lugares, i)?;
    if (0..base as i128).contains(&v) { Ok(v as usize) } else { Err(Falla::FueraDeTabla(n)) }
}

/// Un lugar de una figura: 0 o 1, nada más.
fn figura(n: usize, lugares: &[i128], i: i64) -> Result<usize, Falla> {
    match lugar(n, lugares, i)? {
        v @ (0 | 1) => Ok(v as usize),
        _ => Err(Falla::NoEsFigura(n)),
    }
}

fn poner(n: usize, lugares: &mut [i128], i: i64, v: i128) -> Result<(), Falla> {
    *usize::try_from(i).ok().and_then(|i| lugares.get_mut(i)).ok_or(Falla::FueraDeLugares(n))? = v;
    Ok(())
}

fn recorre<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, tablas: &[Tabla], lugares: &mut [i128]) -> Result<(), Falla> {
    let nombre = p.next().ok_or(Falla::Falta(n))?;
    let &(_, base, celdas) = tablas.iter().find(|t| t.0 == nombre).ok_or(Falla::TablaDesconocida(n))?;
    let (desde, hasta, paso) = (numero(n, p)?, numero(n, p)?, numero(n, p)?);
    palabra(n, p, "LEE")?;
    let mut lee = [0i64; MAX_PARTES];
    let cuantos = lista(n, p, "ESCRIBE", &mut lee)?;
    let escribe = numero(n, p)?;
    palabra(n, p, "LLEVA")?;
    let llevo_al_empezar = numero(n, p)?;
    let final_ = numero(n, p)?;
    let mut llevo = usize::try_from(llevo_al_empezar).map_err(|_| Falla::FueraDeTabla(n))?;
    for i in pasos(desde, hasta, paso) {
        // El cruce: lo que llevo, y después cada lectura como otra dimensión de la tabla.
        let mut cruce = llevo;
        for &c in &lee[..cuantos] {
            cruce = cruce.checked_mul(base as usize).ok_or(Falla::FueraDeTabla(n))? + en_la_base(n, lugares, i + c, base)?;
        }
        let c = *celdas.get(cruce).ok_or(Falla::FueraDeTabla(n))?;
        poner(n, lugares, i + escribe, (c >> 8) as i128)?;
        llevo = (c & 0xff) as usize;
    }
    poner(n, lugares, final_, llevo as i128)
}

fn ubica<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, lugares: &mut [i128]) -> Result<(), Falla> {
    let (desde, hasta, paso) = (numero(n, p)?, numero(n, p)?, numero(n, p)?);
    palabra(n, p, "FILA")?;
    let fila = numero(n, p)?;
    palabra(n, p, "COLUMNA")?;
    let columna = numero(n, p)?;
    palabra(n, p, "EN")?;
    let (hoja, ancho) = (numero(n, p)?, numero(n, p)?);
    palabra(n, p, "ESCRIBE")?;
    let escribe = numero(n, p)?;
    for i in pasos(desde, hasta, paso) {
        let (f, c) = (lugar_i64(n, lugares, i + fila)?, lugar_i64(n, lugares, i + columna)?);
        if c < 0 || c >= ancho || f < 0 {
            return Err(Falla::FueraDeLugares(n));
        }
        let donde = f.checked_mul(ancho).and_then(|d| d.checked_add(hoja + c)).ok_or(Falla::FueraDeLugares(n))?;
        let v = lugar(n, lugares, donde)?;
        poner(n, lugares, i + escribe, v)?;
    }
    Ok(())
}

/// Lee números hasta la palabra `hasta`; los deja en `en` y dice cuántos son.
fn lista<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, hasta: &str, en: &mut [i64]) -> Result<usize, Falla> {
    let mut cuantos = 0;
    loop {
        match p.next() {
            None => return Err(Falla::Falta(n)),
            Some(t) if t == hasta => return Ok(cuantos),
            Some(t) => {
                *en.get_mut(cuantos).ok_or(Falla::DemasiadasLecturas(n))? = t.parse().map_err(|_| Falla::NumeroMalo(n))?;
                cuantos += 1;
            }
        }
    }
}

fn despliega<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, lugares: &mut [i128]) -> Result<(), Falla> {
    let (desde, hasta, paso) = (numero(n, p)?, numero(n, p)?, numero(n, p)?);
    palabra(n, p, "EN")?;
    let (indice, hoja, ancho) = (numero(n, p)?, numero(n, p)?, numero(n, p)?);
    palabra(n, p, "CORRE")?;
    let mut corre = [0i64; MAX_PARTES];
    let cuantas = lista(n, p, "ESCRIBE", &mut corre)?;
    let mut destino = numero(n, p)?;
    palabra(n, p, "LLEVA")?;
    let mut llevo = valor(n, p)?;
    let final_ = numero(n, p)?;
    palabra(n, p, "CUENTA")?;
    let cuenta = numero(n, p)?;
    // Con DONDE, cada símbolo se corre además por su lugar en la lista: un valor por parte.
    let donde = match p.next() {
        None => None,
        Some("DONDE") => Some(numero(n, p)?),
        Some(_) => return Err(Falla::Falta(n)),
    };
    let fuera = || Falla::FueraDeLugares(n);
    let mut escritos = 0i128;
    for (j, i) in pasos(desde, hasta, paso).enumerate() {
        // En el índice, por cada símbolo: dónde empieza su secuencia, cuántos elementos, cuánto avanza.
        let s = lugar_i64(n, lugares, i)?;
        let en = indice + s.checked_mul(3).ok_or_else(fuera)?;
        let (inicio, largo, avance) = (lugar_i64(n, lugares, en)?, lugar_i64(n, lugares, en + 1)?, lugar(n, lugares, en + 2)?);
        for e in 0..largo {
            for k in 0..ancho {
                let mut v = lugar(n, lugares, hoja + (inicio + e) * ancho + k)?;
                if let Some(parte) = corre[..cuantas].iter().position(|&c| c == k) {
                    v = v.checked_add(llevo).ok_or_else(fuera)?;
                    if let Some(d) = donde {
                        v = v.checked_add(lugar(n, lugares, d + j as i64 * cuantas as i64 + parte as i64)?).ok_or_else(fuera)?;
                    }
                }
                poner(n, lugares, destino, v)?;
                destino += 1;
            }
            escritos += 1;
        }
        llevo = llevo.checked_add(avance).ok_or_else(fuera)?;
    }
    poner(n, lugares, final_, llevo)?;
    poner(n, lugares, cuenta, escritos)
}

/// Caminando de a cuatro vecinos: la dirección que dice que no hay a dónde ir (un punto suelto)
/// y la fila de la tabla que se usa al empezar. De a ocho, las dos son 8.
pub const QUIETO: u16 = 4;
pub const ARRANQUE: u16 = 4;

fn camina<'a>(n: usize, p: &mut impl Iterator<Item = &'a str>, tablas: &[Tabla], lugares: &mut [i128]) -> Result<(), Falla> {
    let nombre = p.next().ok_or(Falla::Falta(n))?;
    let &(_, base, celdas) = tablas.iter().find(|t| t.0 == nombre).ok_or(Falla::TablaDesconocida(n))?;
    // La base de la tabla de caminar dice cuántos vecinos mira: 4 o 8.
    let v = base as usize;
    if v != 4 && v != 8 {
        return Err(Falla::FueraDeTabla(n));
    }
    let (hoja, ancho, alto) = (numero(n, p)?, numero(n, p)?, numero(n, p)?);
    palabra(n, p, "DESDE")?;
    let desde = numero(n, p)?;
    palabra(n, p, "ESCRIBE")?;
    let destino = numero(n, p)?;
    palabra(n, p, "CUENTA")?;
    let cuenta = numero(n, p)?;
    palabra(n, p, "PISA")?;
    let pisa = numero(n, p)?;
    // Con AGREGA, el camino va detrás de los que ya están en la lista.
    let lista = match p.next() {
        None => None,
        Some("AGREGA") => Some(numero(n, p)?),
        Some(_) => return Err(Falla::Falta(n)),
    };
    if ancho <= 0 || alto <= 0 {
        return Err(Falla::FueraDeLugares(n));
    }
    let mut destino = destino;
    if let Some(l) = lista {
        let caminos = lugar_i64(n, lugares, l)?;
        for c in 0..caminos {
            destino += lugar_i64(n, lugares, l + 1 + c)?;
        }
    }
    let anotar = |lugares: &mut [i128], largo: i64| -> Result<(), Falla> {
        poner(n, lugares, cuenta, largo as i128)?;
        if let Some(l) = lista {
            let caminos = lugar_i64(n, lugares, l)?;
            poner(n, lugares, l + 1 + caminos, largo as i128)?;
            poner(n, lugares, l, caminos as i128 + 1)?;
        }
        Ok(())
    };
    let mut inicio = None;
    for i in 0..ancho * alto {
        if figura(n, lugares, desde + i)? == 1 {
            inicio = Some(i);
            break;
        }
    }
    let Some(inicio) = inicio else { return anotar(lugares, 0) };
    let (mut aqui, mut dir, mut primera, mut pisados) = (inicio, v, None, 0i64);
    loop {
        // El marco de la hoja es siempre 0: la figura no lo toca, así que los cuatro vecinos de
        // donde se pisa están siempre dentro de la hoja.
        let (x, y) = (aqui % ancho, aqui / ancho);
        if x == 0 || y == 0 || x + 1 == ancho || y + 1 == alto {
            return Err(Falla::TocaElMarco(n));
        }
        poner(n, lugares, destino + pisados, aqui as i128)?;
        poner(n, lugares, pisa + aqui, 1)?;
        pisados += 1;
        // Los vecinos: este, sur, oeste, norte; o, de a ocho, este, sudeste, sur, sudoeste, oeste,
        // noroeste, norte, noreste.
        let vecinos = if v == 4 { [1, ancho, -1, -ancho, 0, 0, 0, 0] } else { [1, ancho + 1, ancho, ancho - 1, -1, -ancho - 1, -ancho, -ancho + 1] };
        let mut cruce = 0usize;
        for (d, &paso) in vecinos[..v].iter().enumerate() {
            cruce |= figura(n, lugares, hoja + aqui + paso)? << d;
        }
        let nueva = (*celdas.get(dir * (1 << v) + cruce).ok_or(Falla::FueraDeTabla(n))? & 0xff) as usize;
        if nueva == v || (aqui == inicio && primera == Some(nueva)) {
            // Lo último escrito es el comienzo otra vez (o el punto suelto): no se cuenta dos veces.
            if pisados > 1 {
                pisados -= 1;
            }
            return anotar(lugares, pisados);
        }
        if nueva > v {
            return Err(Falla::FueraDeTabla(n));
        }
        if primera.is_none() {
            primera = Some(nueva);
        }
        if pisados > ancho * alto * 4 {
            return Err(Falla::NoTermina(n));
        }
        dir = nueva;
        aqui += vecinos[dir];
    }
}

#[cfg(test)]
mod tests;
