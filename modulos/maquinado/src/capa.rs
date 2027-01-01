//! **La capa:** le dice al tensor cómo verlo (la cara), qué hacer y con qué herramienta del setup.
//! Trae su figura (la del sketch, con sus cotas desde esa cara) y su fondo. El tensor no elige
//! herramientas: solo rechaza lo que no puede ser. La forma del camino es la del sketch; los bits
//! deciden dónde cortar. Todo en puntos de la cara (el tamaño del punto lo pone quien llama).

use crate::figura::{self, Tramo, MAX_TRAMOS, NADA};
use crate::{Hoja, niveles, palabras};
use motor::q64::Q64;

/// La placa nunca se da vuelta y la base no se usa: arriba y los cuatro cantos. Cada cara es un eje y
/// el sentido en que entra la herramienta.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cara {
    /// Baja en −Z desde arriba: u = x, v = y.
    Arriba,
    /// Entra en +X desde x = 0: u = y, v = z.
    CantoX0,
    /// Entra en −X desde el otro extremo: u = y, v = z.
    CantoXFin,
    /// Entra en +Y desde y = 0: u = x, v = z.
    CantoY0,
    /// Entra en −Y desde el otro borde: u = x, v = z.
    CantoYFin,
}

impl Cara {
    /// De (u, v, w) de la cara (w = cuánto entró la herramienta) a (x, y, z) de la pieza de
    /// `l = (lx, ly, lz)` puntos.
    pub const fn a_pieza(self, u: isize, v: isize, w: isize, l: (isize, isize, isize)) -> (isize, isize, isize) {
        match self {
            Cara::Arriba => (u, v, l.2 - 1 - w),
            Cara::CantoX0 => (w, u, v),
            Cara::CantoXFin => (l.0 - 1 - w, u, v),
            Cara::CantoY0 => (u, w, v),
            Cara::CantoYFin => (u, l.1 - 1 - w, v),
        }
    }

    /// De (x, y, z) de la pieza a (u, v, w) de la cara.
    pub const fn de_pieza(self, x: isize, y: isize, z: isize, l: (isize, isize, isize)) -> (isize, isize, isize) {
        match self {
            Cara::Arriba => (x, y, l.2 - 1 - z),
            Cara::CantoX0 => (y, z, x),
            Cara::CantoXFin => (y, z, l.0 - 1 - x),
            Cara::CantoY0 => (x, z, y),
            Cara::CantoYFin => (x, z, l.1 - 1 - y),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Mecha,
    Plana,
}

/// Una herramienta del setup de la máquina.
#[derive(Clone, Copy, Debug)]
pub struct Herramienta {
    pub numero: u8,
    pub tipo: Tipo,
    pub diametro: usize,
    pub largo_util: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hacer {
    Perforado,
    Vaciado,
    Ranura,
    /// Recorte pasante, bajando de a `paso_z` puntos con la misma vuelta; en el último `alto` quedan
    /// `puentes` puentes de `largo` puntos (pestañas que sujetan la pieza a la placa). Del lado del
    /// signo de la primera figura: si queda, por fuera; si se come, por dentro.
    Recorte { puentes: u8, largo: usize, alto: usize, paso_z: usize },
}

/// Cuántos puentes puede llevar un recorte.
pub const MAX_PUENTES: usize = 8;

/// La figura del sketch, en puntos de la cara.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Figura {
    Circulo { cx: usize, cy: usize, r: usize },
    Rect { x0: usize, y0: usize, x1: usize, y1: usize },
    Linea { x0: usize, y0: usize, x1: usize, y1: usize },
    /// Cualquier figura cerrada del sketch: `n` tramos (rectas y arcos) desde el `ini` de los
    /// tramos de la capa.
    Contorno { ini: u16, n: u16 },
}

impl Figura {
    /// Sus tramos: el círculo y el rectángulo los arman en `buf`; el contorno los toma de `todos`.
    /// Un solo camino para dibujarlas y recorrerlas.
    pub fn tramos<'t>(&self, todos: &'t [Tramo], buf: &'t mut [Tramo; 4]) -> &'t [Tramo] {
        let q = |v: usize| Q64::de_entero(v as i64);
        match *self {
            Figura::Circulo { cx, cy, r } => {
                buf[0] = figura::circulo(q(cx), q(cy), q(r))[0];
                &buf[..1]
            }
            Figura::Rect { x0, y0, x1, y1 } => {
                *buf = figura::rectangulo(q(x0), q(y0), q(x1), q(y1));
                &buf[..]
            }
            Figura::Linea { x0, y0, x1, y1 } => {
                buf[0] = Tramo::Recta { a: (q(x0), q(y0)), b: (q(x1), q(y1)) };
                &buf[..1]
            }
            Figura::Contorno { ini, n } => {
                let (i, f) = (ini as usize, ini as usize + n as usize);
                if f <= todos.len() { &todos[i..f] } else { &[] }
            }
        }
    }
}

/// Cuántas figuras puede llevar una capa.
pub const MAX_FIGURAS: usize = 8;

/// El signo de una figura: − se come (desbaste, extrusión negativa); + queda (relieve, extrusión
/// positiva). La misma figura, del mismo tamaño, puede ser cualquiera de las dos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signo {
    Come,
    Queda,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Capa<'t> {
    pub cara: Cara,
    pub hacer: Hacer,
    pub herramienta: u8,
    /// Las figuras del sketch con su signo, en orden: cada una come o deja sobre lo anterior.
    /// La primera da la forma (en un perforado o una ranura es la única).
    pub figuras: [Option<(Figura, Signo)>; MAX_FIGURAS],
    pub fondo: usize,
    /// Los tramos de las figuras de contorno (los da quien arma la capa, desde su sketch).
    pub tramos: &'t [Tramo],
}

impl Capa<'_> {
    /// Una capa de una sola figura que se come.
    pub const fn una(cara: Cara, hacer: Hacer, herramienta: u8, figura: Figura, fondo: usize) -> Self {
        let mut figuras = [None; MAX_FIGURAS];
        figuras[0] = Some((figura, Signo::Come));
        Self { cara, hacer, herramienta, figuras, fondo, tramos: &[] }
    }

    /// La primera figura (la que da la forma).
    pub fn figura(&self) -> Option<Figura> {
        self.figuras[0].map(|(f, _)| f)
    }
}

/// Lo que no puede ser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rechazo {
    NoEstaEnElSetup,
    ElLargoUtilNoLlega,
    LaMechaNoEsDelDiametro,
    LaHerramientaNoEntra,
    NoVaConEsaHerramientaOFigura,
    /// Un contorno sin tramos, con más de `MAX_TRAMOS` o que apunta fuera de los tramos de la capa.
    ContornoSinTramos,
}

/// Lo que le llega a la máquina, de a uno: la forma la da el sketch; los bits, dónde.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paso {
    /// Empieza un pedazo del vaciado: la herramienta levanta y viaja hasta su primera fila.
    Pedazo,
    /// La herramienta baja hasta el fondo en ese punto (perforado).
    Bajar { x: usize, y: usize },
    /// Una fila del vaciado, de x0 a x1 a la altura y (puntos del centro de la herramienta; x0 ≤ x1).
    /// `al_reves`: se recorre de x1 a x0 (zigzag). `enlazada`: el tramo desde el final de la fila
    /// anterior hasta el comienzo de esta cae adentro del pedazo: se va sin levantar.
    Fila { y: usize, x0: usize, x1: usize, al_reves: bool, enlazada: bool },
    /// La vuelta de una figura del sketch; la compensación del radio la hace el control: por dentro
    /// si la figura se come, por fuera si queda.
    Vuelta(Figura, Signo),
    /// Un trazo: la herramienta recorre la línea (ranura); un contorno, sus tramos exactos de punta a
    /// punta (sin compensar: la ranura es del ancho de la herramienta).
    Trazo(Figura),
    /// Lo que sigue va a esta profundidad (puntos).
    Nivel(usize),
    /// Una vuelta en partes: empieza (entra y compensa), salta (va por la figura hasta el punto más
    /// cercano a (x, y) y cambia a la profundidad z) y termina (cierra la vuelta y sale).
    Empieza(Figura, Signo),
    Saltito { x: usize, y: usize, z: usize },
    Termina,
    /// Tallado: la punta va derecho hasta (x, y) a `z_um` micras de hondo. `fila_nueva`: levanta y
    /// entra ahí (empieza otra fila).
    Tallar { x: usize, y: usize, z_um: usize, fila_nueva: bool },
    /// La vuelta que sigue entra por este punto (puntos del centro de la herramienta, exacto) y no
    /// por el de dos radios, que no deja lugar a la fresa (vaciado).
    Entrada { x: Q64, y: Q64 },
    /// Hacia dónde se inclina la herramienta (5 ejes), en grados: `a` cuánto, `c` hacia dónde se va
    /// el mango (0 = +x, 90 = +y). El control resuelve sus ejes; la punta sigue en X Y Z.
    Orientar { a: i32, c: i32 },
}

/// Las hojas de trabajo, todas del mismo tamaño (las da quien llama).
pub struct Mesa<'a> {
    pub h: [Hoja<'a>; 5],
}

impl Capa<'_> {
    /// La herramienta de la capa, o por qué no puede ser.
    pub fn revisar<'s>(&self, setup: &'s [Herramienta]) -> Result<&'s Herramienta, Rechazo> {
        let h = setup.iter().find(|h| h.numero == self.herramienta).ok_or(Rechazo::NoEstaEnElSetup)?;
        if self.fondo > h.largo_util {
            return Err(Rechazo::ElLargoUtilNoLlega);
        }
        let radio = h.diametro / 2;
        let Some(figura) = self.figura() else { return Err(Rechazo::NoVaConEsaHerramientaOFigura) };
        for (f, _) in self.figuras.iter().flatten() {
            if let Figura::Contorno { ini, n } = *f {
                if n == 0 || n as usize > MAX_TRAMOS || ini as usize + n as usize > self.tramos.len() {
                    return Err(Rechazo::ContornoSinTramos);
                }
            }
        }
        match (self.hacer, h.tipo, figura) {
            (Hacer::Perforado, Tipo::Mecha, Figura::Circulo { r, .. }) if r != radio => Err(Rechazo::LaMechaNoEsDelDiametro),
            (Hacer::Perforado, Tipo::Mecha, Figura::Circulo { .. }) => Ok(h),
            (Hacer::Vaciado, Tipo::Plana, Figura::Circulo { r, .. }) if r <= radio => Err(Rechazo::LaHerramientaNoEntra),
            (Hacer::Vaciado, Tipo::Plana, Figura::Rect { x0, y0, x1, y1 }) if x1 - x0 < 2 * radio || y1 - y0 < 2 * radio => {
                Err(Rechazo::LaHerramientaNoEntra)
            }
            (Hacer::Vaciado, Tipo::Plana, Figura::Circulo { .. } | Figura::Rect { .. } | Figura::Contorno { .. }) => Ok(h),
            (Hacer::Ranura, Tipo::Plana, Figura::Linea { .. } | Figura::Contorno { .. }) => Ok(h),
            (Hacer::Recorte { puentes, .. }, Tipo::Plana, Figura::Circulo { .. } | Figura::Rect { .. } | Figura::Contorno { .. }) if puentes as usize <= MAX_PUENTES => Ok(h),
            _ => Err(Rechazo::NoVaConEsaHerramientaOFigura),
        }
    }
}

/// Dibuja la figura en la hoja (sumando).
pub fn dibujar(h: &mut Hoja, f: Figura, tramos: &[Tramo]) {
    match f {
        // La línea es un trazo, no encierra nada.
        Figura::Linea { x0, y0, x1, y1 } => h.poner(x0, y0, x1, y1),
        _ => {
            let mut buf = [figura::NADA; 4];
            figura::dibujar_contorno(h, f.tramos(tramos, &mut buf));
        }
    }
}

impl Hoja<'_> {
    /// El primer bit encendido, fila por fila.
    pub fn primero(&self) -> Option<(usize, usize)> {
        let pf = palabras(self.ancho);
        let i = self.bits.iter().position(|&w| w != 0)?;
        Some((i % pf * 64 + self.bits[i].trailing_zeros() as usize, i / pf))
    }

    /// Los tramos de la fila `y`: cada corrida de bits seguidos (un cero corta la fila).
    pub fn tramos(&self, y: usize, mut tramo: impl FnMut(usize, usize)) {
        let mut desde = None;
        for x in 0..=self.ancho {
            match (x < self.ancho && self.bit(x, y), desde) {
                (true, None) => desde = Some(x),
                (false, Some(d)) => {
                    tramo(d, x - 1);
                    desde = None;
                }
                _ => {}
            }
        }
    }

    /// ¿Hay algún bit en la fila `y` entre `a` y `b` (los dos adentro, recortados a la hoja)?
    pub fn alguno(&self, y: usize, a: usize, b: usize) -> bool {
        (a..=b.min(self.ancho - 1)).any(|x| self.bit(x, y))
    }

    /// El pedazo de esta hoja que contiene `(x, y)`, en `pedazo` (del mismo tamaño): crece por filas,
    /// un tramo es del pedazo si toca (también en diagonal) el pedazo en la fila de al lado; se pasa
    /// hacia abajo y hacia arriba hasta que no cambia nada.
    pub fn pedazo_desde(&self, x: usize, y: usize, pedazo: &mut Hoja) {
        pedazo.bits.fill(0);
        self.tramos(y, |a, b| {
            if a <= x && x <= b {
                pedazo.poner(a, y, b, y);
            }
        });
        let mut cambio = true;
        while cambio {
            cambio = false;
            for abajo in [true, false] {
                for k in 1..self.alto {
                    let (fy, vecina) = if abajo { (k, k - 1) } else { (self.alto - 1 - k, self.alto - k) };
                    self.tramos(fy, |a, b| {
                        if !pedazo.bit(a, fy) && pedazo.alguno(vecina, a.saturating_sub(1), b + 1) {
                            pedazo.poner(a, fy, b, fy);
                            cambio = true;
                        }
                    });
                }
            }
        }
    }

    /// ¿La recta de (x0, y0) a (x1, y1) va por adentro? Paso a paso, de punto en punto, sin cuentas
    /// de punto flotante. Cada punto puede caer a un punto del encendido: el centro ya es prudente
    /// por un punto, así que la fresa sigue sin tocar la pared.
    pub fn segmento_dentro(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> bool {
        let (dx, dy) = (x1 as isize - x0 as isize, y1 as isize - y0 as isize);
        let pasos = dx.abs().max(dy.abs());
        let cerca = |x: isize, y: isize| {
            (-1..=1).any(|j| (-1..=1).any(|i| {
                let (a, b) = (x + i, y + j);
                a >= 0 && b >= 0 && (a as usize) < self.ancho && (b as usize) < self.alto && self.bit(a as usize, b as usize)
            }))
        };
        (0..=pasos).all(|k| {
            let (x, y) = if pasos == 0 { (x0 as isize, y0 as isize) } else { (x0 as isize + dx * k / pasos, y0 as isize + dy * k / pasos) };
            cerca(x, y)
        })
    }

    /// Las filas que tienen algún bit: la primera y la última.
    pub fn filas_con_bits(&self) -> Option<(usize, usize)> {
        let pf = palabras(self.ancho);
        let con = |y: usize| self.bits[y * pf..(y + 1) * pf].iter().any(|&w| w != 0);
        let y0 = (0..self.alto).find(|&y| con(y))?;
        let y1 = (0..self.alto).rev().find(|&y| con(y))?;
        Some((y0, y1))
    }
}

/// El disco que achica la figura para el centro de la fresa de radio `r`, como radio al cuadrado: el
/// radio más √2 puntos. El rincón de la figura cae en un punto encendido (el dibujo marca lo de
/// adentro y el borde) y el primer punto apagado puede estar en diagonal, a √2: con un punto solo,
/// la fila se metía hasta (√2 − 1) punto en la pared. En enteros, el mayor r2 ≤ (r + √2)² =
/// r² + 2 + 2√2·r, con 2√2·r = √(8r²) tomado por abajo.
pub fn disco_justo(r: usize) -> usize {
    let (n, mut raiz, mut bit) = (8 * r * r, 0usize, 1usize << (usize::BITS - 2));
    while bit > n {
        bit >>= 2;
    }
    let mut resto = n;
    while bit != 0 {
        if resto >= raiz + bit {
            resto -= raiz + bit;
            raiz = (raiz >> 1) + bit;
        } else {
            raiz >>= 1;
        }
        bit >>= 2;
    }
    r * r + 2 + raiz
}

/// El vaciado de la hoja `figura` (lo que hay que sacar) con la plana de radio `r` y paso `paso`:
/// el centro es la figura achicada por el radio más √2 puntos ([`disco_justo`]; la vuelta del
/// sketch limpia esa franja); cada pedazo del centro (una semilla ensanchada hasta que no crece) da sus filas,
/// repartidas parejo y del medio hacia afuera, en tramos. Hojas de trabajo: las cinco de la mesa.
pub fn vaciar(figura: &Hoja, r: usize, paso: usize, mesa: &mut Mesa, mut paso_maquina: impl FnMut(Paso)) {
    let [centro, pedazo, franja, parte, junto] = &mut mesa.h;
    centro.copiar(figura);
    centro.disco_cuadrado(disco_justo(r), false, franja, parte, junto);
    let pf = palabras(centro.ancho);
    while let Some((x, y)) = centro.primero() {
        centro.pedazo_desde(x, y, pedazo);
        centro.y_no(pedazo);
        paso_maquina(Paso::Pedazo);
        let mut ultimo: Option<(usize, usize)> = None;
        // El pedazo se corta en franjas de filas con la misma cantidad de tramos: alrededor de una
        // isla cada lado queda solo, y la fresa recorre un lado entero sin saltar por encima de ella.
        while let Some((y0, y1)) = pedazo.filas_con_bits() {
            let n = |y: usize| {
                let mut n = 0;
                pedazo.tramos(y, |_, _| n += 1);
                n
            };
            let n0 = n(y0);
            let yb = (y0..=y1).take_while(|&y| n(y) == n0).last().unwrap_or(y0);
            franja.bits.fill(0);
            franja.bits[y0 * pf..(yb + 1) * pf].copy_from_slice(&pedazo.bits[y0 * pf..(yb + 1) * pf]);
            pedazo.bits[y0 * pf..(yb + 1) * pf].fill(0);
            while let Some((x, y)) = franja.primero() {
                franja.pedazo_desde(x, y, parte);
                franja.y_no(parte);
                filas(parte, paso, &mut ultimo, &mut paso_maquina);
            }
        }
    }
}

/// Las filas de una parte (un solo tramo por fila), repartidas parejo y del medio hacia afuera, en
/// zigzag; cada una se enlaza con la anterior si la recta entre las dos va por adentro.
fn filas(parte: &Hoja, paso: usize, ultimo: &mut Option<(usize, usize)>, paso_maquina: &mut impl FnMut(Paso)) {
    let Some((y0, y1)) = parte.filas_con_bits() else { return };
    let partes = (y1 - y0).div_ceil(paso.max(1)).next_multiple_of(2).max(2);
    let medio = partes / 2;
    for d in 0..=medio {
        let ks = [medio + d, medio - d];
        for &k in &ks[..if d == 0 { 1 } else { 2 }] {
            let y = y0 + (y1 - y0) * k / partes;
            parte.tramos(y, |x0, x1| {
                // Empieza por la punta más cerca de donde terminó la fila anterior; si la recta hasta
                // ella sale de la parte (una pared curva en el medio), prueba la otra punta, y si
                // tampoco, levanta.
                let cerca = ultimo.is_some_and(|(ux, _): (usize, usize)| ux.abs_diff(x1) < ux.abs_diff(x0));
                let llega = |al_reves: bool| {
                    let desde = if al_reves { x1 } else { x0 };
                    ultimo.is_some_and(|(ux, uy)| parte.segmento_dentro(ux, uy, desde, y))
                };
                let (al_reves, enlazada) = if llega(cerca) {
                    (cerca, true)
                } else if llega(!cerca) {
                    (!cerca, true)
                } else {
                    (cerca, false)
                };
                paso_maquina(Paso::Fila { y, x0, x1, al_reves, enlazada });
                *ultimo = Some((if al_reves { x0 } else { x1 }, y));
            });
        }
    }
}

impl Capa<'_> {
    /// Cuánto lugar hay alrededor de `p` (puntos): la distancia exacta a la pared más cercana de
    /// todas las figuras de la capa.
    fn lugar(&self, p: (Q64, Q64)) -> Q64 {
        let mut menor = Q64::MAX;
        for &(f, _) in self.figuras.iter().flatten() {
            let mut buf = [NADA; 4];
            for &t in f.tramos(self.tramos, &mut buf) {
                menor = menor.min(figura::dist2(figura::cercano(t, p), p));
            }
        }
        menor.raiz()
    }

    /// Por dónde entra la vuelta de una figura del vaciado. La de siempre es el punto a dos radios por
    /// la normal del arranque; si ahí la fresa no cabe (otra pared a menos de un radio: al bajar la
    /// mordía), el punto de esa normal, entre uno y dos radios, con más lugar, si la fresa cabe (de a
    /// 1/16 de punto). `None`: la de siempre (cabe, o no hay otra mejor).
    fn entrada(&self, f: Figura, signo: Signo, r: usize) -> Option<(Q64, Q64)> {
        if matches!(f, Figura::Linea { .. }) {
            return None;
        }
        let (mut buf, mut ruta) = ([NADA; 4], [NADA; MAX_TRAMOS + 1]);
        let rc = figura::recorrido(f.tramos(self.tramos, &mut buf), signo == Signo::Come, &mut ruta)?;
        let (a, dir) = (rc.arranque, rc.direccion);
        let largo = (dir.0.mul(dir.0) + dir.1.mul(dir.1)).raiz();
        let en = |d: Q64| (a.0 - dir.1.mul(d) / largo, a.1 + dir.0.mul(d) / largo);
        let radio = Q64::de_entero(r as i64);
        if self.lugar(en(radio * Q64::de_entero(2))) >= radio {
            return None;
        }
        let mut mejor: Option<((Q64, Q64), Q64)> = None;
        for k in (16 * r as i64..=32 * r as i64).rev() {
            let p = en(Q64::de_fraccion(k, 16));
            let l = self.lugar(p);
            if l >= radio && mejor.is_none_or(|(_, m)| l > m) {
                mejor = Some((p, l));
            }
        }
        mejor.map(|(p, _)| p)
    }

    /// Hace la capa con su herramienta (ya revisada): entrega los pasos para la máquina de a uno.
    /// `figura` es una hoja del tamaño de la cara (se usa para el vaciado).
    pub fn hacer(&self, h: &Herramienta, figura: &mut Hoja, mesa: &mut Mesa, paso: usize, mut paso_maquina: impl FnMut(Paso)) {
        let Some(forma) = self.figura() else { return };
        match (self.hacer, forma) {
            (Hacer::Perforado, Figura::Circulo { cx, cy, .. }) => paso_maquina(Paso::Bajar { x: cx, y: cy }),
            (Hacer::Vaciado, _) => {
                // En orden: lo que se come se suma, lo que queda se resta.
                figura.bits.fill(0);
                for &(f, signo) in self.figuras.iter().flatten() {
                    mesa.h[0].bits.fill(0);
                    dibujar(&mut mesa.h[0], f, self.tramos);
                    if signo == Signo::Come { figura.o(&mesa.h[0]) } else { figura.y_no(&mesa.h[0]) }
                }
                let r = h.diametro / 2;
                vaciar(figura, r, paso, mesa, &mut paso_maquina);
                for &(f, signo) in self.figuras.iter().flatten() {
                    if let Some((x, y)) = self.entrada(f, signo, r) {
                        paso_maquina(Paso::Entrada { x, y });
                    }
                    paso_maquina(Paso::Vuelta(f, signo));
                }
            }
            (Hacer::Ranura, f) => paso_maquina(Paso::Trazo(f)),
            (Hacer::Recorte { puentes, largo, alto, paso_z }, _) => {
                // La misma vuelta, bajando de a paso_z hasta donde empiezan los puentes. Del lado del
                // signo de la figura: si queda, por fuera; si se come, por dentro.
                let signo = self.figuras[0].map_or(Signo::Queda, |(_, s)| s);
                let hasta = if puentes > 0 { self.fondo - alto } else { self.fondo };
                let mut z = [0u32; 64];
                let Ok(n) = niveles(&[hasta as u32], paso_z as u32, &mut z) else { return };
                for &zi in &z[..n] {
                    paso_maquina(Paso::Nivel(zi as usize));
                    paso_maquina(Paso::Vuelta(forma, signo));
                }
                if puentes > 0 {
                    paso_maquina(Paso::Nivel(self.fondo));
                    paso_maquina(Paso::Empieza(forma, signo));
                    let fondo = self.fondo;
                    saltitos(forma, self.tramos, signo, h.diametro / 2, puentes, largo / 2 + h.diametro / 2, mesa, figura, |x, y, sube| {
                        paso_maquina(Paso::Saltito { x, y, z: if sube { fondo - alto } else { fondo } })
                    });
                    paso_maquina(Paso::Termina);
                }
            }
            _ => {}
        }
    }
}

/// Dónde salta la fresa en la última vuelta de un recorte con puentes, sea cual sea la figura. El
/// camino del centro de la fresa es la franja de un punto a `rt` de la figura, del lado de la
/// herramienta (si la figura queda, afuera: la figura ensanchada en bits; si se come, adentro:
/// achicada); los puentes van repartidos parejo a lo largo de la vuelta de la
/// máquina, a mitad de camino de su comienzo; en cada uno se saca del camino lo que está a menos de
/// `hueco` de donde pasa el centro (ahí el disco de la fresa tocaría el puente). Las puntas de los
/// pedazos que quedan se entregan en el orden de la vuelta: la primera sube, la segunda baja…
#[allow(clippy::too_many_arguments)]
fn saltitos(forma: Figura, tramos: &[Tramo], signo: Signo, rt: usize, puentes: u8, hueco: usize, mesa: &mut Mesa, uno: &mut Hoja, mut saltito: impl FnMut(usize, usize, bool)) {
    let [camino, abajo, puntas, a, b] = &mut mesa.h;
    puntas.bits.fill(0);
    dibujar(puntas, forma, tramos);
    let afuera = signo == Signo::Queda;
    let (lejos, cerca) = if afuera { (rt + 1, rt) } else { (rt, rt + 1) };
    camino.copiar(puntas);
    camino.disco(lejos, afuera, a, b, uno);
    abajo.copiar(puntas);
    abajo.disco(cerca, afuera, a, b, uno);
    camino.y_no(abajo);
    abajo.copiar(camino);
    // La vuelta como la recorre la máquina (con la herramienta a la izquierda: si la figura queda,
    // en sentido horario; si se come, antihorario).
    let mut buf = [figura::NADA; 4];
    let mut ruta = [figura::NADA; MAX_TRAMOS + 1];
    let Some(vuelta) = figura::recorrido(forma.tramos(tramos, &mut buf), !afuera, &mut ruta) else { return };
    let ruta = &ruta[..vuelta.n];
    let total = ruta.iter().fold(Q64::CERO, |s, &t| s + figura::largo(t));
    let r = Q64::de_entero(rt as i64);
    for k in 0..puentes as i64 {
        // El punto de la figura a esa distancia del comienzo y, a `rt` a su izquierda (del lado de
        // la herramienta), el centro de la fresa.
        let mut s = total.mul(Q64::de_fraccion(2 * k + 1, 2 * puentes as i64));
        let mut j = 0;
        while j + 1 < ruta.len() && s > figura::largo(ruta[j]) {
            s = s - figura::largo(ruta[j]);
            j += 1;
        }
        let (p, d) = figura::punto_en(ruta[j], s);
        let l = (d.0.mul(d.0) + d.1.mul(d.1)).raiz();
        if l == Q64::CERO {
            continue;
        }
        let (px, py) = ((p.0 - d.1.mul(r) / l).redondear(), (p.1 + d.0.mul(r) / l).redondear());
        a.bits.fill(0);
        a.poner_circulo(px.max(0) as usize, py.max(0) as usize, hueco);
        abajo.y_no(a);
    }
    // Las puntas: los puntos del camino que quedan pegados a un hueco (en diagonal también).
    puntas.copiar(camino);
    puntas.y_no(abajo);
    puntas.disco_cuadrado(2, true, a, b, uno);
    puntas.y(abajo);
    camino.copiar(puntas);
    // Las puntas vecinas son una sola: se juntan ensanchando y se toma un punto de cada grupo.
    puntas.disco_cuadrado(9, true, a, b, uno);
    let mut lista = [((0usize, Q64::CERO), 0usize, 0usize); 2 * MAX_PUENTES];
    let mut n = 0;
    while let Some((x, y)) = puntas.primero() {
        puntas.pedazo_desde(x, y, uno);
        puntas.y_no(uno);
        uno.y(camino);
        let Some((x, y)) = uno.primero() else { continue };
        if n < lista.len() {
            lista[n] = (figura::posicion(ruta, (Q64::de_entero(x as i64), Q64::de_entero(y as i64))), x, y);
            n += 1;
        }
    }
    lista[..n].sort_unstable();
    for (i, &(_, x, y)) in lista[..n].iter().enumerate() {
        saltito(x, y, i % 2 == 0);
    }
}
