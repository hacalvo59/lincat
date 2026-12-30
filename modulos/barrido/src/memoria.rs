//! **Ensayo: el barrido completo en memoria.** Un palpador fino lee el sketch una vez, fila por
//! fila; se descarta la sombra y se guardan solo los tramos con luz, cada uno con su profundidad
//! final (como el fax, que no mandaba el blanco punto por punto). Después se procesa lo guardado:
//! cada herramienta, de la más gruesa a la más fina, trabaja por donde entra entera; lo que tocó
//! queda hecho, y lo que sobra (lo leído menos lo hecho) es lo de la siguiente.
//!
//! Todo en enteros: puntos del palpador y micras.

/// Un tramo con luz de una fila: de `x0` a `x1` (puntos, los dos adentro), a `z` micras.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Tira {
    pub y: u32,
    pub x0: u32,
    pub x1: u32,
    pub z: u32,
}

/// Lo que leyó el palpador. Los arreglos los da quien llama.
pub struct Lectura<'a> {
    pub ancho: u32,
    pub alto: u32,
    /// El lado de cada punto del palpador, en micras.
    pub grano: u32,
    /// Los tramos, fila por fila.
    pub tiras: &'a [Tira],
    /// Dónde empieza cada fila en `tiras` (`alto + 1` lugares).
    pub inicio: &'a [u32],
}

/// El barrido completo: el palpador pasa por cada punto y pregunta al sketch su profundidad
/// final (`hondo(x, y)` en micras, 0 = sombra). Guarda los tramos; devuelve cuántos.
pub fn leer(ancho: u32, alto: u32, hondo: impl Fn(u32, u32) -> u32, tiras: &mut [Tira], inicio: &mut [u32]) -> Result<usize, &'static str> {
    if inicio.len() < alto as usize + 1 {
        return Err("el índice de filas necesita alto + 1 lugares");
    }
    let mut n = 0;
    for y in 0..alto {
        inicio[y as usize] = n as u32;
        let mut x = 0;
        while x < ancho {
            let z = hondo(x, y);
            if z == 0 {
                x += 1;
                continue;
            }
            let x0 = x;
            while x + 1 < ancho && hondo(x + 1, y) == z {
                x += 1;
            }
            if n == tiras.len() {
                return Err("se llenó la memoria de los tramos");
            }
            tiras[n] = Tira { y, x0, x1: x, z };
            n += 1;
            x += 1;
        }
    }
    inicio[alto as usize] = n as u32;
    Ok(n)
}

impl Lectura<'_> {
    fn fila(&self, y: i64) -> &[Tira] {
        if y < 0 || y >= self.alto as i64 {
            return &[];
        }
        let y = y as usize;
        &self.tiras[self.inicio[y] as usize..self.inicio[y + 1] as usize]
    }

    /// La profundidad final que leyó el palpador en el punto.
    pub fn hondo(&self, x: u32, y: u32) -> u32 {
        self.fila(y as i64).iter().find(|t| t.x0 <= x && x <= t.x1).map_or(0, |t| t.z)
    }

    /// Lo que sobra: los puntos con algo por sacar que todavía no llegaron a su profundidad.
    pub fn queda(&self, hecho: &[u32]) -> u32 {
        self.tiras.iter().map(|t| (t.x0..=t.x1).filter(|&x| hecho[(t.y * self.ancho + x) as usize] < t.z).count() as u32).sum()
    }
}

/// Una herramienta: su diámetro y su paso entre filas (micras).
#[derive(Copy, Clone)]
pub struct Herramienta {
    pub diametro: u32,
    pub paso: u32,
}

/// Una pasada de la herramienta: su centro recorre la fila `y` de `x0` a `x1`, a `z` micras.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Pasada {
    pub y: u32,
    pub x0: u32,
    pub x1: u32,
    pub z: u32,
}

const MAX_TRAMOS: usize = 64;
const MAX_HONDOS: usize = 16;
const MAX_RADIO: usize = 1024;

/// Tramos de una fila, en puntos (pueden salir de la imagen: los bordes del disco).
#[derive(Copy, Clone)]
struct Tramos {
    t: [(i64, i64); MAX_TRAMOS],
    n: usize,
}

impl Tramos {
    const NADA: Tramos = Tramos { t: [(0, 0); MAX_TRAMOS], n: 0 };
    fn poner(&mut self, a: i64, b: i64) {
        if a <= b && self.n < MAX_TRAMOS {
            self.t[self.n] = (a, b);
            self.n += 1;
        }
    }
    fn tramos(&self) -> &[(i64, i64)] {
        &self.t[..self.n]
    }
    /// Lo que está en los dos.
    fn y(&self, otro: &Tramos) -> Tramos {
        let mut r = Tramos::NADA;
        for &(a, b) in self.tramos() {
            for &(c, d) in otro.tramos() {
                r.poner(a.max(c), b.min(d));
            }
        }
        r
    }
    fn se_tocan(&self, a: i64, b: i64) -> bool {
        self.tramos().iter().any(|&(c, d)| c <= b && a <= d)
    }
}

/// Raíz entera (lo que entra), para la forma del disco: se arma una vez por herramienta.
fn raiz(n: i64) -> i64 {
    let mut r = 0;
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// Procesa lo leído con una herramienta. Por cada profundidad final (de la menos honda a la más),
/// el centro va por donde el disco entra entero en lo que pide esa profundidad o más; las filas,
/// cada `paso`, más la primera y la última de cada cosa. Lo que toca el disco queda hecho en
/// `hecho` (la profundidad lograda en cada punto, la da quien llama). Con `solo_lo_que_queda`,
/// la herramienta pasa solo donde su disco alcanza algo que sobró. Devuelve las pasadas.
pub fn procesar(l: &Lectura, h: Herramienta, hecho: &mut [u32], solo_lo_que_queda: bool, mut pasada: impl FnMut(Pasada)) -> Result<u32, &'static str> {
    let r = (h.diametro / 2 / l.grano) as i64;
    let paso = (h.paso / l.grano).max(1) as i64;
    if r as usize >= MAX_RADIO {
        return Err("la herramienta es más grande de lo que mide la forma del disco");
    }
    if hecho.len() < (l.ancho * l.alto) as usize {
        return Err("lo hecho necesita un lugar por punto");
    }
    // La forma del disco: medio ancho en cada fila desde el centro (una vez).
    let mut cuerda = [0i64; MAX_RADIO];
    for (dy, c) in cuerda.iter_mut().enumerate().take(r as usize + 1) {
        *c = raiz(r * r - (dy * dy) as i64);
    }
    // Las profundidades finales que hay, de la menos honda a la más.
    let mut hondos = [0u32; MAX_HONDOS];
    let mut nh = 0;
    for t in l.tiras {
        if !hondos[..nh].contains(&t.z) {
            if nh == MAX_HONDOS {
                return Err("demasiadas profundidades distintas");
            }
            hondos[nh] = t.z;
            nh += 1;
        }
    }
    hondos[..nh].sort_unstable();
    let ancho = l.ancho as i64;
    let mut pasadas = 0;
    for &z in &hondos[..nh] {
        // Lo que pide esta profundidad o más, en la fila y (tramos seguidos, juntos).
        let pide = |y: i64| -> Tramos {
            let mut t = Tramos::NADA;
            for s in l.fila(y).iter().filter(|s| s.z >= z) {
                if t.n > 0 && t.t[t.n - 1].1 + 1 == s.x0 as i64 {
                    t.t[t.n - 1].1 = s.x1 as i64;
                } else {
                    t.poner(s.x0 as i64, s.x1 as i64);
                }
            }
            t
        };
        // Por dónde puede ir el centro en la fila y: el disco entra entero.
        let centro = |y: i64| -> Tramos {
            let mut c = Tramos::NADA;
            c.poner(i64::MIN / 4, i64::MAX / 4);
            for dy in -r..=r {
                let k = cuerda[dy.unsigned_abs() as usize];
                let mut achicado = Tramos::NADA;
                for &(a, b) in pide(y + dy).tramos() {
                    achicado.poner(a + k, b - k);
                }
                c = c.y(&achicado);
                if c.n == 0 {
                    break;
                }
            }
            c
        };
        let mut ultima: Option<i64> = None;
        let (mut antes, mut ahora) = (Tramos::NADA, centro(0));
        for y in 0..l.alto as i64 {
            let despues = centro(y + 1);
            let toca = ultima.is_none_or(|u| y - u >= paso);
            let mut hubo = false;
            for &(a, b) in ahora.tramos() {
                // Cada paso, o la primera y la última fila de cada cosa (los bordes).
                if !(toca || !antes.se_tocan(a, b) || !despues.se_tocan(a, b)) {
                    continue;
                }
                let (mut a, mut b) = (a, b);
                if solo_lo_que_queda {
                    // Solo donde el disco alcanza algo que sobró: del primer centro que lo alcanza al último.
                    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
                    for dy in -r..=r {
                        let yy = y + dy;
                        if yy < 0 || yy >= l.alto as i64 {
                            continue;
                        }
                        let k = cuerda[dy.unsigned_abs() as usize];
                        for s in l.fila(yy).iter().filter(|s| s.z >= z) {
                            for x in (s.x0 as i64).max(a - k)..=(s.x1 as i64).min(b + k) {
                                if hecho[(yy * ancho + x) as usize] < z {
                                    lo = lo.min(x - k);
                                    hi = hi.max(x + k);
                                }
                            }
                        }
                    }
                    (a, b) = (a.max(lo), b.min(hi));
                    if a > b {
                        continue;
                    }
                }
                pasada(Pasada { y: y as u32, x0: a as u32, x1: b as u32, z });
                pasadas += 1;
                hubo = true;
                // Lo que toca el disco queda hecho a z.
                for dy in -r..=r {
                    let yy = y + dy;
                    if yy < 0 || yy >= l.alto as i64 {
                        continue;
                    }
                    let k = cuerda[dy.unsigned_abs() as usize];
                    for x in (a - k).max(0)..=(b + k).min(ancho - 1) {
                        let p = &mut hecho[(yy * ancho + x) as usize];
                        *p = (*p).max(z);
                    }
                }
            }
            if hubo && toca {
                ultima = Some(y);
            }
            (antes, ahora) = (ahora, despues);
        }
    }
    Ok(pasadas)
}
