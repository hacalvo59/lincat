//! Propiedades físicas de la pieza: volumen, masa y centro de masa.
//!
//! La pieza es la unión de los salientes menos la de los cortes; cada uno es
//! un prisma: un polígono en su plano extruido entre dos distancias. Se
//! integra por columnas verticales sobre una grilla fina en XY: en cada
//! columna los tramos en Z de cada prisma salen exactos (un polígono del plano
//! superior da un tramo si la columna cae adentro; uno frontal o lateral, los
//! cruces de la columna con su polígono), se unen, se restan y se suman.

use crate::diseno::Plano;
use croquis::extrusion::MAX_POLIGONO;
use motor::q64::{Ancho, Q64};

/// Un punto del plano de un prisma y uno del espacio, en Q64 (todo el sólido es Q64).
pub type P2 = [Q64; 2];
pub type P3 = [Q64; 3];

/// Tolerancias (mm): 1e-7, 1e-9, 1e-12, 1e-15, 1e-18.
const E7: Q64 = Q64::de_fraccion(1, 10_000_000);
const E9: Q64 = Q64::de_fraccion(1, 1_000_000_000);
const E12: Q64 = Q64::de_fraccion(1, 1_000_000_000_000);
const E15: Q64 = Q64::de_fraccion(1, 1_000_000_000_000_000);
const E18: Q64 = Q64::de_fraccion(1, 1_000_000_000_000_000_000);
const CERO: Q64 = Q64::CERO;
const UNO: Q64 = Q64::UNO;
const MEDIO: Q64 = Q64::MEDIO;
const DOS: Q64 = Q64::de_entero(2);

/// Volúmenes de la pieza, todos los sketchs juntos. Lo que no entra no se
/// descarta callado: deja el sólido marcado (`Solido::tope`).
pub const MAX_PRISMAS: usize = 1024;
/// Nodos del árbol booleano de los cuerpos y cuerpos finales.
pub const MAX_NODOS: usize = 96;
pub const MAX_CUERPOS: usize = 16;
/// `Nodo::Base(TODOS)`: todos los salientes (si no se definieron cuerpos).
pub const TODOS: u8 = 255;
/// Biseles (redondeos y chaflanes de las aristas de una tapa).
pub const MAX_BISELES: usize = 16;
pub const MAX_LADOS_BISEL: usize = 16;
/// Cara de la superficie de un bisel: `CARA_BISEL | índice del bisel`.
pub const CARA_BISEL: u32 = 0x8000;
/// Lo normal a lo largo de una recta: tramos en un prisma, cruces con su
/// polígono y tramos en toda la pieza. Al pasarse se repite con lugar de sobra.
pub const TRAMOS_RECTA: usize = 16;
const CRUCES: usize = 96;
pub const LISTA_RECTA: usize = 128;
/// Con lugar de sobra: un polígono tiene hasta `MAX_POLIGONO` lados (la mitad
/// de tramos, y lo que parta un bisel) y la recta no junta más que esto.
pub const TRAMOS_RECTA_LARGA: usize = MAX_POLIGONO;
pub const LISTA_RECTA_LARGA: usize = 4096;
/// Medio lado de los prismas auxiliares (semiespacios para dividir), en mm.
const INFINITO: Q64 = Q64::de_entero(100_000);
/// Un círculo son 60 puntos: entran todos los volúmenes redondos.
pub const MAX_PUNTOS: usize = MAX_PRISMAS * 64;
/// Columnas a lo largo del lado más largo de la pieza.
const DIVISIONES: i64 = 420;

// Identificador de una cara de la vista: cuerpo (o componente) << 28 |
// (prisma + 1) << 16 | cara del prisma. El 0 es el fondo.
const _: () = assert!(MAX_PRISMAS < 1 << 12 && MAX_CUERPOS <= 1 << 4);

pub const fn id_cara(cuerpo: usize, prisma: usize, cara: u32) -> u32 {
    (cuerpo as u32) << 28 | (prisma as u32 + 1) << 16 | (cara & 0xFFFF)
}

/// El cuerpo (en un ensamblaje, el componente) de una cara.
pub const fn cuerpo_de_cara(id: u32) -> usize {
    (id >> 28) as usize
}

/// El prisma de una cara, más uno (0 = ninguno).
pub const fn prisma_de_cara(id: u32) -> usize {
    (id >> 16 & 0xFFF) as usize
}

/// La cara sin su cuerpo.
pub const fn sin_cuerpo(id: u32) -> u32 {
    id & 0x0FFF_FFFF
}

/// Qué no entró al armar el sólido. Con algo acá la pieza está incompleta:
/// no se genera ni se verifica contra ella.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tope {
    Nada = 0,
    Volumenes,
    Puntos,
    Contorno,
    Cuerpos,
    Biseles,
    /// Un maquinado perdió su contorno cerrado.
    Abierto,
    /// Un sketch perdió la cara donde estaba.
    Apoyo,
}

impl Tope {
    pub fn motivo(self) -> Option<&'static str> {
        Some(match self {
            Tope::Nada => return None,
            Tope::Volumenes => "La pieza pasa el máximo de 1024 maquinados: está incompleta y no se genera. Deshacé lo último.",
            Tope::Puntos => "La pieza tiene más curvas de las que entran: está incompleta y no se genera. Deshacé lo último.",
            Tope::Contorno => "Un contorno tiene demasiados puntos: la pieza está incompleta y no se genera. Simplificalo.",
            Tope::Cuerpos => "La pieza pasa el máximo de 16 cuerpos: está incompleta y no se genera. Deshacé lo último.",
            Tope::Abierto => "Un maquinado perdió su contorno cerrado: cerralo o borralo en el árbol. Hasta entonces no se genera.",
            Tope::Apoyo => "Un sketch perdió la cara donde estaba: deshacé (Ctrl+Z) o borralo en el árbol. Hasta entonces no se genera.",
            Tope::Biseles => "La pieza pasa el máximo de redondeos y chaflanes: está incompleta y no se genera. Deshacé lo último.",
        })
    }
}

/// Un extremo de un tramo de una recta dentro de un prisma: dónde y qué cara
/// (0 = tapa en w0, 1 = tapa en w1, 2 + g = lado de la figura g,
/// `CARA_BISEL | b` = superficie del bisel b).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Extremo {
    pub t: Q64,
    pub cara: u32,
}

/// Redondeo (o chaflán) de las aristas de una tapa de un prisma: las que
/// separan la tapa de los lados de las figuras `grupos`. En un corte
/// redondea el borde del hueco.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Bisel {
    pub prisma: u16,
    pub tapa: u8,
    pub medida: Q64,
    pub chaflan: bool,
    pub grupos: [u16; MAX_LADOS_BISEL],
    pub n: usize,
}

/// Árbol booleano de un cuerpo. `Base(b)`: los salientes del cuerpo base `b`
/// menos todos los cortes; `Prisma(i)`: lo de adentro del prisma `i`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Nodo {
    Base(u8),
    Prisma(u16),
    Union(u16, u16),
    Resta(u16, u16),
    Inter(u16, u16),
}

/// Marco de un prisma: origen y ejes (u, v en el plano del croquis; w hacia
/// donde se extruye), ortonormales y derechos. Los tres planos son casos
/// particulares; una cara lateral o una inclinada, otros.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Marco {
    pub o: P3,
    pub u: P3,
    pub v: P3,
    pub w: P3,
}

/// Si `a` es un eje del mundo (±x, ±y o ±z): cuál y si va al revés.
fn eje_del_mundo(a: P3) -> Option<(usize, bool)> {
    let mut r = None;
    for (k, &x) in a.iter().enumerate() {
        if x == UNO || x == -UNO {
            if r.is_some() {
                return None;
            }
            r = Some((k, x < CERO));
        } else if x != CERO {
            return None;
        }
    }
    r
}

impl Marco {
    /// El de un plano de trabajo (como `Plano::mundo`).
    pub fn de_plano(pl: Plano) -> Self {
        let o = [CERO; 3];
        let m = -UNO;
        match pl {
            Plano::Superior => Marco { o, u: [UNO, CERO, CERO], v: [CERO, UNO, CERO], w: [CERO, CERO, UNO] },
            Plano::Frontal => Marco { o, u: [UNO, CERO, CERO], v: [CERO, CERO, UNO], w: [CERO, m, CERO] },
            Plano::Lateral => Marco { o, u: [CERO, UNO, CERO], v: [CERO, CERO, UNO], w: [UNO, CERO, CERO] },
        }
    }
    /// Punto del mundo → coordenadas del marco (u, v, w).
    pub fn local(&self, p: P3) -> P3 {
        let d = [p[0] - self.o[0], p[1] - self.o[1], p[2] - self.o[2]];
        self.local_vec(d)
    }
    /// Vector del mundo → coordenadas del marco (sin el origen). Un eje del marco que es un
    /// eje del mundo (lo común: los planos) solo elige la coordenada y su signo: el mismo
    /// resultado, bit a bit, sin multiplicar.
    pub fn local_vec(&self, d: P3) -> P3 {
        let pt = |a: P3| match eje_del_mundo(a) {
            Some((k, false)) => d[k],
            Some((k, true)) => -d[k],
            None => a[0] * d[0] + a[1] * d[1] + a[2] * d[2],
        };
        [pt(self.u), pt(self.v), pt(self.w)]
    }
    /// Los inversos (1/d) de un vector pasado al marco, dados los del mundo: si los tres ejes
    /// del marco son ejes del mundo, es elegir y cambiar el signo (`None`: no lo son).
    pub fn local_inv(&self, inv: P3) -> Option<P3> {
        let mut r = [CERO; 3];
        for (k, a) in [self.u, self.v, self.w].into_iter().enumerate() {
            let (j, neg) = eje_del_mundo(a)?;
            r[k] = if neg { -inv[j] } else { inv[j] };
        }
        Some(r)
    }
    /// Vector del marco → mundo.
    pub fn mundo_vec(&self, l: P3) -> P3 {
        [
            self.u[0] * l[0] + self.v[0] * l[1] + self.w[0] * l[2],
            self.u[1] * l[0] + self.v[1] * l[1] + self.w[1] * l[2],
            self.u[2] * l[0] + self.v[2] * l[1] + self.w[2] * l[2],
        ]
    }
    /// Punto en coordenadas del marco (u, v, w) → mundo.
    pub fn punto3(&self, l: P3) -> P3 {
        let d = self.mundo_vec(l);
        [self.o[0] + d[0], self.o[1] + d[1], self.o[2] + d[2]]
    }

    /// Punto del marco (u, v) a distancia w → mundo.
    pub fn punto(&self, q: P2, w: Q64) -> P3 {
        let d = self.mundo_vec([q[0], q[1], w]);
        [self.o[0] + d[0], self.o[1] + d[1], self.o[2] + d[2]]
    }
}

#[derive(Copy, Clone, Debug)]
pub struct Prisma {
    pub marco: Marco,
    /// Puntos del polígono (coordenadas del plano) en [`Solido::puntos`].
    pub ini: usize,
    pub n: usize,
    /// Distancias desde el plano (como `Plano::mundo`).
    pub w0: Q64,
    pub w1: Q64,
    /// Caja en su marco (u0, v0, u1, v1) y cuánto se sale por un bisel: para
    /// descartar una recta sin recorrer el polígono.
    caja: [Q64; 4],
    holgura: Q64,
    pub corte: bool,
    /// Cuerpo base al que pertenece un saliente.
    pub cuerpo: u8,
    /// No es pieza: un semiespacio para dividir o lo que conserva otro corte.
    pub auxiliar: bool,
    /// Conserva (prisma + 1): adentro de este, el corte de ese prisma no quita.
    conserva: u16,
}

/// La pieza como lista de prismas. Pasa el megabyte: vive en la memoria grande
/// y no se copia (no es `Copy`), se presta.
pub struct Solido {
    pub puntos: [P2; MAX_PUNTOS],
    /// Cara lateral de cada lado (el lado k va del punto k al siguiente): los
    /// lados de una misma figura (un arco, un círculo) forman una sola cara.
    pub grupos: [u16; MAX_PUNTOS],
    pub n_puntos: usize,
    pub prismas: [Prisma; MAX_PRISMAS],
    pub n_prismas: usize,
    /// Árbol de los cuerpos y la raíz de cada cuerpo final (sin cuerpos: uno solo, todo).
    pub nodos: [Nodo; MAX_NODOS],
    pub n_nodos: usize,
    pub cuerpos: [u16; MAX_CUERPOS],
    pub n_cuerpos: usize,
    pub biseles: [Bisel; MAX_BISELES],
    pub n_biseles: usize,
    tope: Tope,
    /// La vista, cargada una vez por cuadro: (p × d) de cada punto con la dirección `vista_d`
    /// de los rayos (en el marco de su prisma). Con eso, de qué lado del rayo de un píxel
    /// está cada punto es una resta: la figura no se recalcula, se lee.
    vista_lado: [Q64; MAX_PUNTOS],
    vista_d: P3,
    vista_cargada: bool,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Propiedades {
    /// mm³
    pub volumen: Q64,
    /// mm, en el sistema de la pieza.
    pub centro: P3,
    /// Volumen de cada cuerpo final.
    pub por_cuerpo: [Q64; MAX_CUERPOS],
    pub n_cuerpos: usize,
}

/// Las propiedades en f64, para las pruebas.
#[cfg(test)]
#[derive(Copy, Clone, Debug)]
pub struct PropiedadesF {
    pub volumen: f64,
    pub centro: [f64; 3],
    pub por_cuerpo: [f64; MAX_CUERPOS],
    pub n_cuerpos: usize,
}

#[cfg(test)]
impl Propiedades {
    pub fn en_f64(&self) -> PropiedadesF {
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        PropiedadesF { volumen: f(self.volumen), centro: self.centro.map(f), por_cuerpo: self.por_cuerpo.map(f), n_cuerpos: self.n_cuerpos }
    }
    /// El volumen en f64, para las pruebas.
    pub fn volumen_f(&self) -> f64 {
        self.volumen.0 as f64 / 18_446_744_073_709_551_616.0
    }
    pub fn centro_f(&self) -> [f64; 3] {
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        [f(self.centro[0]), f(self.centro[1]), f(self.centro[2])]
    }
}

// SAFETY: todo en cero es un sólido vacío válido (contadores en 0, Q64 en 0,
// `Nodo::Base(0)`, `Tope::Nada`, `false`).
unsafe impl croquis::CeroValido for Solido {}

impl Solido {
    /// Lo vacía para volver a armarlo (sin tocar la memoria grande).
    pub fn reiniciar(&mut self) {
        self.n_puntos = 0;
        self.n_prismas = 0;
        self.n_nodos = 0;
        self.n_cuerpos = 0;
        self.n_biseles = 0;
        self.tope = Tope::Nada;
        self.vista_cargada = false;
    }

    /// Carga la vista para los rayos de dirección `d` (coordenadas de la pieza): lo que de
    /// cada punto no cambia en todo el cuadro. Si ya está cargada para `d`, no hace nada.
    pub fn cargar_vista(&mut self, d: P3) {
        if self.vista_cargada && self.vista_d == d {
            return;
        }
        for pr in &self.prismas[..self.n_prismas] {
            let dl = pr.marco.local_vec(d);
            for k in pr.ini..pr.ini + pr.n {
                let p = self.puntos[k];
                self.vista_lado[k] = p[0] * dl[1] - p[1] * dl[0];
            }
        }
        self.vista_d = d;
        self.vista_cargada = true;
    }

    /// Uno vacío, para las pruebas (en el montón: no entra en su pila).
    #[cfg(test)]
    pub fn nuevo() -> std::boxed::Box<Self> {
        // SAFETY: en cero es un sólido vacío válido (`CeroValido`).
        unsafe { std::boxed::Box::<Self>::new_zeroed().assume_init() }
    }

    /// Qué no entró (`Tope::Nada` = la pieza está entera).
    pub fn tope(&self) -> Tope {
        self.tope
    }

    /// Lo marca incompleto (vale el primer motivo).
    pub fn marcar(&mut self, tope: Tope) {
        if self.tope == Tope::Nada {
            self.tope = tope;
        }
    }

    /// Agrega un prisma. `false` si no entra (queda marcado).
    pub fn agregar(&mut self, plano: Plano, poligono: impl Iterator<Item = P2>, w0: Q64, w1: Q64, corte: bool) -> bool {
        self.agregar_con_grupos(plano, poligono.enumerate().map(|(k, p)| (p, k as u16)), w0, w1, corte)
    }

    /// Como [`agregar`](Self::agregar), con la cara lateral de cada lado.
    pub fn agregar_con_grupos(&mut self, plano: Plano, poligono: impl Iterator<Item = (P2, u16)>, w0: Q64, w1: Q64, corte: bool) -> bool {
        self.agregar_en(Marco::de_plano(plano), poligono, w0, w1, corte)
    }

    /// Prisma en un marco cualquiera (polígono en (u, v), extruido de w0 a w1).
    pub fn agregar_en(&mut self, marco: Marco, poligono: impl Iterator<Item = (P2, u16)>, w0: Q64, w1: Q64, corte: bool) -> bool {
        if self.n_prismas == MAX_PRISMAS {
            self.marcar(Tope::Volumenes);
            return false;
        }
        let ini = self.n_puntos;
        let mut caja = [Q64::MAX, Q64::MAX, Q64::MIN, Q64::MIN];
        for (p, g) in poligono {
            if self.n_puntos == MAX_PUNTOS {
                self.n_puntos = ini;
                self.marcar(Tope::Puntos);
                return false;
            }
            caja = [caja[0].min(p[0]), caja[1].min(p[1]), caja[2].max(p[0]), caja[3].max(p[1])];
            self.puntos[self.n_puntos] = p;
            self.grupos[self.n_puntos] = g;
            self.n_puntos += 1;
            self.vista_cargada = false;
        }
        let n = self.n_puntos - ini;
        if n < 3 || w1 <= w0 {
            self.n_puntos = ini;
            return n < 3; // un polígono degenerado no es un error
        }
        self.prismas[self.n_prismas] = Prisma { marco, ini, n, w0, w1, caja, holgura: E7, corte, cuerpo: 0, auxiliar: false, conserva: 0 };
        self.n_prismas += 1;
        true
    }

    /// Lo que el corte del prisma `corte` deja en pie (un relieve, una pieza recortada).
    pub fn agregar_conservado(&mut self, marco: Marco, poligono: impl Iterator<Item = (P2, u16)>, w0: Q64, w1: Q64, corte: u16) -> bool {
        let antes = self.n_prismas;
        if !self.agregar_en(marco, poligono, w0, w1, false) || self.n_prismas == antes {
            return false;
        }
        let pr = &mut self.prismas[antes];
        (pr.auxiliar, pr.conserva) = (true, corte + 1);
        true
    }

    /// Agrega un bisel (redondeo o chaflán) a las aristas de una tapa.
    pub fn agregar_bisel(&mut self, b: Bisel) -> bool {
        if b.prisma as usize >= self.n_prismas || b.medida <= CERO {
            return false;
        }
        if self.n_biseles == MAX_BISELES {
            self.marcar(Tope::Biseles);
            return false;
        }
        let mut b = b;
        self.seguir_tangentes(&mut b);
        let pr = &mut self.prismas[b.prisma as usize];
        pr.holgura = pr.holgura.max(b.medida * Q64::de_fraccion(101, 100));
        self.biseles[self.n_biseles] = b;
        self.n_biseles += 1;
        true
    }

    /// Suma al bisel las figuras que siguen tangentes a las suyas (una recta
    /// que entra en un arco, y así hasta un quiebre), como la propagación
    /// tangente de un CAD: sin escalón donde termina lo elegido.
    fn seguir_tangentes(&self, b: &mut Bisel) {
        let pr = &self.prismas[b.prisma as usize];
        let pol = self.poligono(pr);
        let n = pol.len();
        if n < 3 {
            return;
        }
        let g = |k: usize| self.grupos[pr.ini + k % n];
        let dir = |k: usize| {
            let (a, c) = (pol[k % n], pol[(k + 1) % n]);
            let (x, y) = (c[0] - a[0], c[1] - a[1]);
            let l = (x * x + y * y).raiz();
            if l > E12 { [x / l, y / l] } else { [CERO, CERO] }
        };
        let unir = |a: P2, c: P2, f: Q64| {
            let v = [a[0] + (a[0] - c[0]) * f, a[1] + (a[1] - c[1]) * f];
            let l = (v[0] * v[0] + v[1] * v[1]).raiz();
            if l > E12 { [v[0] / l, v[1] / l] } else { a }
        };
        // ¿Tangentes en el vértice k+1, entre el lado k y el k+1? En una curva
        // (lados del mismo grupo) la tangente se estima con la cuerda de al lado.
        let tangente = |k: usize| {
            let (k0, k1) = (k % n, (k + 1) % n);
            let t_in = if g(k0 + n - 1) == g(k0) { unir(dir(k0), dir(k0 + n - 1), MEDIO) } else { dir(k0) };
            let t_out = if g(k1 + 1) == g(k1) { unir(dir(k1), dir(k1 + 1), MEDIO) } else { dir(k1) };
            t_in[0] * t_out[0] + t_in[1] * t_out[1] > Q64::de_fraccion(9994, 10_000) // menos de 2°
        };
        loop {
            let mut sumo = false;
            for k in 0..n {
                let (ga, gb) = (g(k), g(k + 1));
                if ga == gb || !tangente(k) {
                    continue;
                }
                let tiene = |x: u16| b.grupos[..b.n].contains(&x);
                let nuevo = match (tiene(ga), tiene(gb)) {
                    (true, false) => gb,
                    (false, true) => ga,
                    _ => continue,
                };
                if b.n == MAX_LADOS_BISEL {
                    return;
                }
                b.grupos[b.n] = nuevo;
                b.n += 1;
                sumo = true;
            }
            if !sumo {
                return;
            }
        }
    }

    /// Distancia (en el plano del prisma) de (u, v) a los lados del bisel, y el punto más cercano.
    fn distancia_lados(&self, b: &Bisel, pr: &Prisma, u: Q64, v: Q64) -> (Q64, P2) {
        let pol = self.poligono(pr);
        let n = pol.len();
        let en_bisel = |k: usize| b.grupos[..b.n].contains(&self.grupos[pr.ini + k]);
        let mut mejor = (Q64::MAX, [u, v]);
        for k in 0..n {
            if !en_bisel(k) {
                continue;
            }
            let (a, c) = (pol[k], pol[(k + 1) % n]);
            let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
            let l2 = ex * ex + ey * ey;
            let s = if l2 > CERO { ((u - a[0]) * ex + (v - a[1]) * ey) / l2 } else { CERO };
            // Más allá de la punta solo si el lado vecino también se redondea
            // (la esquina redonda); si no, termina plano contra esa pared.
            if (s < CERO && !en_bisel((k + n - 1) % n)) || (s > UNO && !en_bisel((k + 1) % n)) {
                continue;
            }
            let s = s.clamp(CERO, UNO);
            let q = [a[0] + ex * s, a[1] + ey * s];
            let d2 = (q[0] - u) * (q[0] - u) + (q[1] - v) * (q[1] - v);
            if d2 < mejor.0 {
                mejor = (d2, q);
            }
        }
        (mejor.0.raiz(), mejor.1)
    }

    /// La distancia² de (u, v) a los lados del bisel, si alguno está a menos de `m` (con la
    /// misma regla de las puntas que [`distancia_lados`](Self::distancia_lados)). Los lados
    /// lejanos se descartan con su caja; en los cercanos, una división como mucho y sin raíz.
    fn distancia2_lados(&self, b: &Bisel, pr: &Prisma, u: Q64, v: Q64, m: Q64) -> Option<Q64> {
        let pol = self.poligono(pr);
        let n = pol.len();
        let en_bisel = |k: usize| b.grupos[..b.n].contains(&self.grupos[pr.ini + k]);
        let m2 = m * m;
        let mut mejor = m2;
        for k in 0..n {
            let (a, c) = (pol[k], pol[(k + 1) % n]);
            if u < a[0].min(c[0]) - m || u > a[0].max(c[0]) + m || v < a[1].min(c[1]) - m || v > a[1].max(c[1]) + m {
                continue;
            }
            if !en_bisel(k) {
                continue;
            }
            let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
            let (px, py) = (u - a[0], v - a[1]);
            let l2 = ex * ex + ey * ey;
            let pu = px * ex + py * ey;
            // s = pu / l2 sin dividir: antes de la punta (s < 0), después (s > 1) o en el medio.
            let d2 = if l2 <= CERO || pu < CERO {
                if l2 > CERO && !en_bisel((k + n - 1) % n) {
                    continue;
                }
                px * px + py * py
            } else if pu > l2 {
                if !en_bisel((k + 1) % n) {
                    continue;
                }
                let (qx, qy) = (u - c[0], v - c[1]);
                qx * qx + qy * qy
            } else {
                let cruz = px * ey - py * ex;
                cruz.mul_div(cruz, l2)
            };
            if d2 < mejor {
                mejor = d2;
            }
        }
        if mejor < m2 { Some(mejor) } else { None }
    }

    /// ¿El bisel quita el punto (del lado del material)? Redondeo: fuera de
    /// la bola de radio `medida` que rueda por la arista; chaflán: sobre el plano a 45°.
    /// Todo al cuadrado (d² y no d): sin raíz.
    fn quita(&self, b: &Bisel, pr: &Prisma, p: P3) -> bool {
        let m = b.medida;
        let h = if b.tapa == 1 { p[2] - (pr.w1 - m) } else { (pr.w0 + m) - p[2] };
        if h <= CERO || h > m + m * E9 {
            return false;
        }
        let Some(d2) = self.distancia2_lados(b, pr, p[0], p[1], m) else { return false };
        if b.chaflan {
            // h > d
            h * h > d2
        } else {
            // (m − d)² + h² > m²  ⇔  d² + h² > 2·m·d  ⇔  (d² + h²)² > 4·m²·d²
            let s = d2 + h * h;
            s * s > Q64::de_entero(4) * m * m * d2
        }
    }

    /// Dónde cruza la recta `o + d·t` (en `rango`) los bordes exactos del bisel
    /// de cada lado recto cercano: las puntas, la pared, el ancho del bisel y
    /// el cilindro (o el plano a 45°). Con ellos el muestreo no saltea las
    /// astillas finas junto a la pared. Devuelve cuántos.
    #[allow(clippy::too_many_arguments)]
    fn nudos_bisel(&self, b: &Bisel, pr: &Prisma, o: P3, d: P3, rango: (Q64, Q64), out: &mut [Q64; NUDOS_BISEL]) -> usize {
        let m = b.medida;
        let pol = self.poligono(pr);
        let np = pol.len();
        // Altura sobre el pie del bisel: h0 + h1·t.
        let (h0, h1) = if b.tapa == 1 { (o[2] - (pr.w1 - m), d[2]) } else { ((pr.w0 + m) - o[2], -d[2]) };
        let (t0, t1) = rango;
        let (pa, pb) = ([o[0] + d[0] * t0, o[1] + d[1] * t0], [o[0] + d[0] * t1, o[1] + d[1] * t1]);
        let mut n = 0;
        let mut poner = |t: Q64, out: &mut [Q64; NUDOS_BISEL]| {
            if t > t0 && t < t1 && n < NUDOS_BISEL {
                out[n] = t;
                n += 1;
            }
        };
        let lineal = |c0: Q64, c1: Q64| if c1.abs() > E12 { Some(-c0 / c1) } else { None };
        for k in 0..np {
            if !b.grupos[..b.n].contains(&self.grupos[pr.ini + k]) {
                continue;
            }
            let (a, c) = (pol[k], pol[(k + 1) % np]);
            if !segmentos_cerca(pa, pb, a, c, m) {
                continue;
            }
            let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
            let l = (ex * ex + ey * ey).raiz();
            if l < E12 {
                continue;
            }
            let (ux, uy) = (ex / l, ey / l);
            // Distancia con signo a la pared (e) y avance a lo largo del lado (s).
            let (e0, e1) = ((o[0] - a[0]) * -uy + (o[1] - a[1]) * ux, d[0] * -uy + d[1] * ux);
            let (s0, s1) = ((o[0] - a[0]) * ux + (o[1] - a[1]) * uy, d[0] * ux + d[1] * uy);
            for (c0, c1) in [(s0, s1), (s0 - l, s1), (e0, e1), (e0 - m, e1), (e0 + m, e1)] {
                if let Some(t) = lineal(c0, c1) {
                    poner(t, out);
                }
            }
            for sg in [UNO, -UNO] {
                if b.chaflan {
                    // h = ±e
                    if let Some(t) = lineal(h0 - sg * e0, h1 - sg * e1) {
                        poner(t, out);
                    }
                    continue;
                }
                // (m − sg·e)² + h² = m²  ⇔  e² − 2m·sg·e + h² = 0
                let qa = e1 * e1 + h1 * h1;
                let qb = DOS * (e0 * e1 + h0 * h1 - m * sg * e1);
                let qc = e0 * e0 + h0 * h0 - DOS * m * sg * e0;
                if qa < E18 {
                    continue;
                }
                let disc = qb * qb - Q64::de_entero(4) * qa * qc;
                if disc >= CERO {
                    let r = disc.raiz();
                    poner((-qb - r) / (DOS * qa), out);
                    poner((-qb + r) / (DOS * qa), out);
                }
            }
        }
        n
    }

    /// Normal (coordenadas del plano del prisma) de la superficie del bisel `bi` en `p`.
    pub fn normal_bisel(&self, bi: usize, p: P3) -> P3 {
        let b = &self.biseles[bi.min(self.n_biseles.saturating_sub(1))];
        let pr = &self.prismas[b.prisma as usize];
        let (d, q) = self.distancia_lados(b, pr, p[0], p[1]);
        let dir = if d > E12 { [(p[0] - q[0]) / d, (p[1] - q[1]) / d] } else { [CERO, CERO] };
        let s = if b.tapa == 1 { UNO } else { -UNO };
        if b.chaflan {
            return [-dir[0], -dir[1], s];
        }
        // Del centro de la bola al punto.
        let c = [q[0] + dir[0] * b.medida, q[1] + dir[1] * b.medida, if b.tapa == 1 { pr.w1 - b.medida } else { pr.w0 + b.medida }];
        [p[0] - c[0], p[1] - c[1], p[2] - c[2]]
    }

    /// Tramos de la recta `o + d·t` (mundo) dentro del prisma `i`, con sus
    /// biseles. `None`: son más de los que entran en `out`.
    pub fn tramos_recta<const N: usize>(&self, i: usize, o: P3, d: P3, out: &mut [(Extremo, Extremo); N]) -> Option<usize> {
        self.tramos_recta_caja(i, o, d, None, out, true)
    }

    /// Como [`tramos_recta`](Self::tramos_recta), para quien ya sabe que la recta pasa cerca
    /// del prisma (la vista lo mira en la pantalla): no se revisa su caja (es solo un descarte
    /// rápido, el resultado es el mismo).
    /// `inv`: los inversos de `d` (1/d de cada coordenada, la misma recta para todo el
    /// cuadro): así no se divide en cada píxel.
    pub fn tramos_recta_cerca<const N: usize>(&self, i: usize, o: P3, d: P3, inv: P3, out: &mut [(Extremo, Extremo); N]) -> Option<usize> {
        self.tramos_recta_caja(i, o, d, Some(inv), out, false)
    }

    fn tramos_recta_caja<const N: usize>(&self, i: usize, o: P3, d: P3, inv: Option<P3>, out: &mut [(Extremo, Extremo); N], caja: bool) -> Option<usize> {
        let pr = &self.prismas[i];
        let d_pieza = d;
        let (o, d) = (pr.marco.local(o), pr.marco.local_vec(d));
        if caja && !pr.cerca_de(o, d) {
            return Some(0);
        }
        let inv = inv.and_then(|v| pr.marco.local_inv(v));
        let vista = self.vista_cargada && self.vista_d == d_pieza;
        let mut n = match tramos_prisma::<CRUCES, N>(self, pr, o, d, inv, vista, out) {
            Ok(n) => n,
            Err(Lleno::Cruces) => tramos_prisma_largo(self, pr, o, d, inv, vista, out)?,
            Err(Lleno::Tramos) => return None,
        };
        if pr.holgura > E7 {
            for (bi, b) in self.biseles[..self.n_biseles].iter().enumerate() {
                if b.prisma as usize == i {
                    n = self.aplicar_bisel(bi, b, pr, o, d, inv, out, n)?;
                }
            }
        }
        Some(n)
    }

    /// El lado del polígono del prisma `i` por el que la recta `o + d·t` (pieza) cruza en `t`:
    /// de los lados que cruza, el de su t más cerca (con la vista cargada, sin recalcular).
    pub fn lado_cruzado(&self, i: usize, o: P3, d: P3, t: Q64) -> usize {
        let pr = &self.prismas[i];
        let vista = self.vista_cargada && self.vista_d == d;
        let (o, d) = (pr.marco.local(o), pr.marco.local_vec(d));
        let mut mejor = (Q64::MAX, 0);
        if d[0].abs() >= E12 || d[1].abs() >= E12 {
            cruces_lados(self, pr, o, d, vista, |k, tk| {
                let e = (tk - t).abs();
                if e < mejor.0 {
                    mejor = (e, k);
                }
                true
            });
        }
        mejor.1
    }

    /// Recorta (salientes) o agranda (cortes) los tramos donde el bisel quita material.
    #[allow(clippy::too_many_arguments)]
    fn aplicar_bisel<const N: usize>(&self, bi: usize, b: &Bisel, pr: &Prisma, o: P3, d: P3, inv: Option<P3>, out: &mut [(Extremo, Extremo); N], n: usize) -> Option<usize> {
        let inv_de = |k: usize| match inv {
            Some(v) => v[k],
            None => UNO / d[k],
        };
        let m = b.medida;
        let (wb0, wb1) = if b.tapa == 1 { (pr.w1 - m, pr.w1) } else { (pr.w0, pr.w0 + m) };
        // Parte de la recta en la franja del bisel...
        let (mut t0, mut t1) = if d[2].abs() < E12 {
            if o[2] < wb0 || o[2] > wb1 {
                return Some(n);
            }
            (Q64::MIN, Q64::MAX)
        } else {
            let inv = inv_de(2);
            let (a, c) = ((wb0 - o[2]) * inv, (wb1 - o[2]) * inv);
            (a.min(c), a.max(c))
        };
        // ...y cerca de los lados (caja de los lados agrandada en la medida).
        let pol = self.poligono(pr);
        let mut caja = (Q64::MAX, Q64::MAX, Q64::MIN, Q64::MIN);
        let mut alguno = false;
        for k in 0..pol.len() {
            if b.grupos[..b.n].contains(&self.grupos[pr.ini + k]) {
                alguno = true;
                for q in [pol[k], pol[(k + 1) % pol.len()]] {
                    caja = (caja.0.min(q[0]), caja.1.min(q[1]), caja.2.max(q[0]), caja.3.max(q[1]));
                }
            }
        }
        if !alguno {
            return Some(n);
        }
        let caja = (caja.0 - m, caja.1 - m, caja.2 + m, caja.3 + m);
        for (k, oe, de, lo, hi) in [(0, o[0], d[0], caja.0, caja.2), (1, o[1], d[1], caja.1, caja.3)] {
            if de.abs() < E12 {
                if oe < lo || oe > hi {
                    return Some(n);
                }
            } else {
                let inv = inv_de(k);
                let (a, c) = ((lo - oe) * inv, (hi - oe) * inv);
                t0 = t0.max(a.min(c));
                t1 = t1.min(a.max(c));
            }
        }
        if t0 >= t1 || t0 == Q64::MIN || t1 == Q64::MAX {
            return Some(n);
        }
        let punto = |t: Q64| [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        // Descarte exacto: el tramo de la recta en la franja (visto en el plano) lejos de todos los lados.
        let (pa, pb) = (punto(t0), punto(t1));
        let mut cerca = false;
        for k in 0..pol.len() {
            if b.grupos[..b.n].contains(&self.grupos[pr.ini + k]) && segmentos_cerca([pa[0], pa[1]], [pb[0], pb[1]], pol[k], pol[(k + 1) % pol.len()], m) {
                cerca = true;
                break;
            }
        }
        if !cerca {
            return Some(n);
        }
        let mut nudos = [CERO; NUDOS_BISEL];
        let n_nudos = self.nudos_bisel(b, pr, o, d, (t0, t1), &mut nudos);
        let nudos = &nudos[..n_nudos];
        let cara = CARA_BISEL | bi as u32;
        let mut nuevos = [(Extremo { t: CERO, cara: 0 }, Extremo { t: CERO, cara: 0 }); N];
        let lleno = core::cell::Cell::new(false);
        let mut m_n = 0;
        let mut poner = |a: Extremo, c: Extremo, nuevos: &mut [(Extremo, Extremo); N]| {
            if c.t <= a.t {
                return;
            }
            // Se une con el anterior si se tocan.
            if m_n > 0 && (a.t - nuevos[m_n - 1].1.t).abs() < E9 {
                nuevos[m_n - 1].1 = c;
            } else if m_n < N {
                nuevos[m_n] = (a, c);
                m_n += 1;
            } else {
                lleno.set(true);
            }
        };
        if !pr.corte {
            // Saliente: dentro de cada tramo, lo que el bisel no quita.
            for &(a, c) in &out[..n] {
                let (s0, s1) = (a.t.max(t0), c.t.min(t1));
                if s0 >= s1 {
                    poner(a, c, &mut nuevos);
                    continue;
                }
                poner(a, Extremo { t: s0, cara: a.cara }, &mut nuevos);
                muestrear(|t| !self.quita(b, pr, punto(t)), s0, s1, nudos, |x, y| {
                    let e0 = if x == s0 && s0 == a.t { a } else { Extremo { t: x, cara } };
                    let e1 = if y == s1 && s1 == c.t { c } else { Extremo { t: y, cara } };
                    poner(e0, e1, &mut nuevos);
                });
                poner(Extremo { t: s1, cara }, c, &mut nuevos);
            }
        } else {
            // Corte: lo que tenía más lo que el bisel quita alrededor del hueco.
            let mut extra = [(CERO, CERO); N];
            let mut ne = 0;
            muestrear(|t| { let p = punto(t); !dentro(pol, p[0], p[1]) && self.quita(b, pr, p) }, t0, t1, nudos, |x, y| {
                if ne < N {
                    extra[ne] = (x, y);
                    ne += 1;
                } else {
                    lleno.set(true);
                }
            });
            // Unir las dos listas (ordenadas) por inicio.
            let (mut i, mut j) = (0, 0);
            while i < n || j < ne {
                let toma_extra = j < ne && (i >= n || extra[j].0 < out[i].0.t);
                let (a, c) = if toma_extra {
                    let e = extra[j];
                    j += 1;
                    (Extremo { t: e.0, cara }, Extremo { t: e.1, cara })
                } else {
                    i += 1;
                    out[i - 1]
                };
                if m_n > 0 && a.t <= nuevos[m_n - 1].1.t + E9 {
                    if c.t > nuevos[m_n - 1].1.t {
                        nuevos[m_n - 1].1 = c;
                    }
                } else if m_n < N {
                    nuevos[m_n] = (a, c);
                    m_n += 1;
                } else {
                    lleno.set(true);
                }
            }
        }
        if lleno.get() {
            return None;
        }
        out[..m_n].copy_from_slice(&nuevos[..m_n]);
        Some(m_n)
    }

    /// Cuerpo base del último prisma agregado.
    pub fn fijar_cuerpo_ultimo(&mut self, cuerpo: u8) {
        if self.n_prismas > 0 {
            self.prismas[self.n_prismas - 1].cuerpo = cuerpo;
        }
    }

    /// Semiespacio w ≥ `w` del plano (para dividir). Devuelve su prisma.
    pub fn agregar_semiespacio(&mut self, plano: Plano, w: Q64) -> Option<u16> {
        let caja = [[-INFINITO, -INFINITO], [INFINITO, -INFINITO], [INFINITO, INFINITO], [-INFINITO, INFINITO]];
        if !self.agregar(plano, caja.into_iter(), w, INFINITO, false) {
            return None;
        }
        let i = self.n_prismas - 1;
        self.prismas[i].auxiliar = true;
        Some(i as u16)
    }

    pub fn nodo(&mut self, n: Nodo) -> Option<u16> {
        if self.n_nodos == MAX_NODOS {
            self.marcar(Tope::Cuerpos);
            return None;
        }
        self.nodos[self.n_nodos] = n;
        self.n_nodos += 1;
        Some(self.n_nodos as u16 - 1)
    }

    /// Fija los cuerpos finales (raíces del árbol).
    pub fn fijar_cuerpos(&mut self, raices: &[u16]) {
        let n = raices.len().min(MAX_CUERPOS);
        self.cuerpos[..n].copy_from_slice(&raices[..n]);
        self.n_cuerpos = n;
    }

    /// Cuántos cuerpos finales hay.
    pub fn cantidad_cuerpos(&self) -> usize {
        if self.n_cuerpos > 0 {
            self.n_cuerpos
        } else {
            self.prismas[..self.n_prismas].iter().any(|p| !p.corte && !p.auxiliar) as usize
        }
    }

    /// ¿El cuerpo final `c` contiene el punto? `dentro`: los prismas donde está.
    pub fn en_cuerpo(&self, c: usize, dentro: &[u16]) -> bool {
        if self.n_cuerpos == 0 {
            return self.evaluar_base(TODOS, dentro);
        }
        self.evaluar(self.cuerpos[c], dentro, 0)
    }

    fn evaluar_base(&self, b: u8, dentro: &[u16]) -> bool {
        let mut lleno = false;
        for &i in dentro {
            let p = &self.prismas[i as usize];
            if p.auxiliar {
                continue;
            }
            if p.corte {
                if dentro.iter().any(|&j| self.prismas[j as usize].conserva == i + 1) {
                    continue;
                }
                return false;
            }
            lleno |= b == TODOS || p.cuerpo == b;
        }
        lleno
    }

    fn evaluar(&self, nodo: u16, dentro: &[u16], fondo: u32) -> bool {
        // El árbol no pasa de MAX_NODOS de hondo: esto solo corta un ciclo.
        if fondo as usize > MAX_NODOS {
            return false;
        }
        match self.nodos[nodo as usize] {
            Nodo::Base(b) => self.evaluar_base(b, dentro),
            Nodo::Prisma(i) => dentro.contains(&i),
            Nodo::Union(a, b) => self.evaluar(a, dentro, fondo + 1) || self.evaluar(b, dentro, fondo + 1),
            Nodo::Resta(a, b) => self.evaluar(a, dentro, fondo + 1) && !self.evaluar(b, dentro, fondo + 1),
            Nodo::Inter(a, b) => self.evaluar(a, dentro, fondo + 1) && self.evaluar(b, dentro, fondo + 1),
        }
    }

    pub fn poligono(&self, p: &Prisma) -> &[P2] {
        &self.puntos[p.ini..p.ini + p.n]
    }

    /// Caja (mín, máx) de los salientes en el mundo.
    pub fn caja(&self) -> Option<(P3, P3)> {
        let mut caja: Option<(P3, P3)> = None;
        for pr in self.prismas[..self.n_prismas].iter().filter(|p| !p.corte && !p.auxiliar) {
            for q in self.poligono(pr) {
                for w in [pr.w0, pr.w1] {
                    let m = pr.marco.punto(*q, w);
                    caja = Some(match caja {
                        None => (m, m),
                        Some((lo, hi)) => ([lo[0].min(m[0]), lo[1].min(m[1]), lo[2].min(m[2])], [hi[0].max(m[0]), hi[1].max(m[1]), hi[2].max(m[2])]),
                    });
                }
            }
        }
        caja
    }

    /// Altura de arriba de la pieza en la columna (x, y): lo más alto que está
    /// adentro de algún cuerpo. `None` si la columna no toca la pieza.
    pub fn altura_columna(&self, x: Q64, y: Q64) -> Option<Q64> {
        self.altura_recta([x, y, CERO], [CERO, CERO, UNO])
    }

    /// Como [`altura_columna`](Self::altura_columna) sobre la recta `o + d·t`:
    /// el t más alto adentro de algún cuerpo.
    pub fn altura_recta(&self, o: P3, d: P3) -> Option<Q64> {
        let mut alto: Option<Q64> = None;
        self.recorrer_recta(o, d, &mut |_, z1, dentro| {
            if (0..self.cantidad_cuerpos().max(1)).any(|c| self.en_cuerpo(c, dentro)) {
                alto = Some(z1);
                return false;
            }
            true
        });
        alto
    }

    /// De arriba hacia abajo, cada tramo de la recta y los prismas en que está.
    /// `f` devuelve si sigue. Si no entra en las tablas cortas, repite con las largas.
    fn recorrer_recta(&self, o: P3, d: P3, f: &mut dyn FnMut(Q64, Q64, &[u16]) -> bool) {
        if !self.recorrer_con::<TRAMOS_RECTA, LISTA_RECTA>(o, d, f) {
            self.recorrer_larga(o, d, f);
        }
    }

    #[cold]
    #[inline(never)]
    fn recorrer_larga(&self, o: P3, d: P3, f: &mut dyn FnMut(Q64, Q64, &[u16]) -> bool) {
        let entro = self.recorrer_con::<TRAMOS_RECTA_LARGA, LISTA_RECTA_LARGA>(o, d, f);
        debug_assert!(entro, "una recta con más tramos de los que existen");
    }

    /// `false`: no entró (y `f` no se llamó).
    fn recorrer_con<const T: usize, const L: usize>(&self, o: P3, d: P3, f: &mut dyn FnMut(Q64, Q64, &[u16]) -> bool) -> bool {
        let mut lista = [(CERO, CERO, 0u16); L];
        let mut tr = [(Extremo { t: CERO, cara: 0 }, Extremo { t: CERO, cara: 0 }); T];
        let (mut n, mut hay_pieza) = (0, false);
        for (k, pr) in self.prismas[..self.n_prismas].iter().enumerate() {
            let Some(nt) = self.tramos_recta(k, o, d, &mut tr) else { return false };
            for &(a, b) in &tr[..nt] {
                if b.t > a.t {
                    if n == L {
                        return false;
                    }
                    lista[n] = (a.t, b.t, k as u16);
                    n += 1;
                    hay_pieza |= !pr.corte && !pr.auxiliar;
                }
            }
        }
        if !hay_pieza {
            return true;
        }
        let (mut ini, mut fin) = ([CERO; L], [CERO; L]);
        for k in 0..n {
            (ini[k], fin[k]) = (lista[k].0, lista[k].1);
        }
        ordenar(&mut ini[..n]);
        ordenar(&mut fin[..n]);
        let mut dentro = [0u16; L];
        // De a pares entre extremos vecinos, bajando por las dos listas ordenadas.
        let (mut i, mut j) = (n, n);
        let mut z1 = Q64::MAX;
        while i > 0 || j > 0 {
            let z0 = if j > 0 && (i == 0 || fin[j - 1] >= ini[i - 1]) {
                j -= 1;
                fin[j]
            } else {
                i -= 1;
                ini[i]
            };
            if z1 != Q64::MAX && z0 < z1 {
                let medio = (z0 + z1) * MEDIO;
                let mut m = 0;
                for &(a, b, k) in &lista[..n] {
                    if a <= medio && medio < b {
                        dentro[m] = k;
                        m += 1;
                    }
                }
                if m > 0 && !f(z0, z1, &dentro[..m]) {
                    return true;
                }
            }
            z1 = z0;
        }
        true
    }

    /// Volumen y centro de masa (de todos los cuerpos) y el volumen de cada
    /// uno. `None` si no hay sólido.
    pub fn propiedades(&self) -> Option<Propiedades> {
        let (lo, hi) = self.caja()?;
        let paso = ((hi[0] - lo[0]).max(hi[1] - lo[1]).div_entero(DIVISIONES)).max(Q64::de_fraccion(1, 1000));
        let area = paso * paso;
        let (nx, ny) = (((hi[0] - lo[0]) / paso).piso().max(0) as usize + 1, ((hi[1] - lo[1]) / paso).piso().max(0) as usize + 1);
        let nc = self.cantidad_cuerpos().max(1);
        let mut vol = [CERO; MAX_CUERPOS];
        let (mut v, mut mx, mut my, mut mz) = (CERO, CERO, CERO, CERO);
        // El centro de la columna k: lo + paso·(k + ½) (crudo exacto: paso·(2k + 1) / 2).
        let centro = |o: Q64, k: usize| o + Q64(paso.0 * (2 * k as i128 + 1) >> 1);
        for j in 0..ny {
            let y = centro(lo[1], j);
            for i in 0..nx {
                let x = centro(lo[0], i);
                // Columna vertical: z = t.
                self.recorrer_recta([x, y, CERO], [CERO, CERO, UNO], &mut |z0, z1, dentro| {
                    for (c, total) in vol[..nc].iter_mut().enumerate() {
                        if self.en_cuerpo(c, dentro) {
                            *total += z1 - z0;
                            sumar(z0, z1, x, y, &mut v, &mut mx, &mut my, &mut mz);
                        }
                    }
                    true
                });
            }
        }
        if v <= CERO {
            return None;
        }
        for x in vol.iter_mut() {
            *x = *x * area;
        }
        Some(Propiedades { volumen: v * area, centro: [mx / v, my / v, mz / v], por_cuerpo: vol, n_cuerpos: nc })
    }
}

impl Prisma {
    /// ¿La recta (en su marco) pasa por su caja?
    fn cerca_de(&self, o: P3, d: P3) -> bool {
        let h = self.holgura;
        let lo = [self.caja[0] - h, self.caja[1] - h, self.w0 - h];
        let hi = [self.caja[2] + h, self.caja[3] + h, self.w1 + h];
        let (mut t0, mut t1) = (Q64::MIN, Q64::MAX);
        for k in 0..3 {
            if d[k].abs() < E12 {
                if o[k] < lo[k] || o[k] > hi[k] {
                    return false;
                }
            } else {
                // Una división por eje (no dos): el inverso y dos productos.
                let inv = UNO / d[k];
                let (a, b) = ((lo[k] - o[k]) * inv, (hi[k] - o[k]) * inv);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
                if t0 > t1 {
                    return false;
                }
            }
        }
        true
    }
}

fn sumar(z0: Q64, z1: Q64, x: Q64, y: Q64, v: &mut Q64, mx: &mut Q64, my: &mut Q64, mz: &mut Q64) {
    let l = z1 - z0;
    *v += l;
    *mx += x * l;
    *my += y * l;
    *mz += (z1 * z1 - z0 * z0) * MEDIO;
}

/// ¿Está p a menos de `m` (`m2` = m²) del segmento s0–s1? Sin dividir ni raíz: en el medio
/// del segmento se compara cruz² con m²·largo² en 256 bits (exacto).
fn punto_cerca_seg(p: P2, s0: P2, s1: P2, m2: Q64) -> bool {
    let (ex, ey) = (s1[0] - s0[0], s1[1] - s0[1]);
    let (px, py) = (p[0] - s0[0], p[1] - s0[1]);
    let l2 = ex * ex + ey * ey;
    let pu = px * ex + py * ey;
    if l2 <= CERO || pu <= CERO {
        return px * px + py * py < m2;
    }
    if pu >= l2 {
        let (qx, qy) = (p[0] - s1[0], p[1] - s1[1]);
        return qx * qx + qy * qy < m2;
    }
    let cruz = px * ey - py * ex;
    Ancho::mul(cruz.0, cruz.0).menor(Ancho::mul(m2.0, l2.0))
}

/// ¿Están los segmentos a–b y c–d del plano a menos de `m`? (se cruzan, o una punta está
/// cerca del otro). Primero las cajas agrandadas en `m`.
fn segmentos_cerca(a: P2, b: P2, c: P2, d: P2, m: Q64) -> bool {
    if a[0].max(b[0]) + m < c[0].min(d[0]) || c[0].max(d[0]) + m < a[0].min(b[0]) || a[1].max(b[1]) + m < c[1].min(d[1]) || c[1].max(d[1]) + m < a[1].min(b[1]) {
        return false;
    }
    let cruz = |o: P2, p: P2, q: P2| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let (d1, d2, d3, d4) = (cruz(c, d, a), cruz(c, d, b), cruz(a, b, c), cruz(a, b, d));
    if (d1 > CERO) != (d2 > CERO) && (d3 > CERO) != (d4 > CERO) {
        return true;
    }
    let m2 = m * m;
    punto_cerca_seg(a, c, d, m2) || punto_cerca_seg(b, c, d, m2) || punto_cerca_seg(c, a, b, m2) || punto_cerca_seg(d, a, b, m2)
}

/// Tramos donde `f` es verdadera en [t0, t1]: muestras y bisección en cada cambio.
/// Puntos de corte exactos que puede sumar un bisel al muestreo de una recta.
const NUDOS_BISEL: usize = 64;

/// Tramos de [t0, t1] donde vale `f`: muestras parejas más una entre cada
/// par de `nudos` (bordes exactos conocidos), y bisección en cada cambio.
fn muestrear(f: impl Fn(Q64) -> bool, t0: Q64, t1: Q64, nudos: &[Q64], mut tramo: impl FnMut(Q64, Q64)) {
    const N: usize = 48;
    let largo = t1 - t0;
    let borde = |mut a: Q64, mut b: Q64, va: bool| {
        for _ in 0..30 {
            let m = (a + b) * MEDIO;
            if f(m) == va { a = m } else { b = m }
        }
        (a + b) * MEDIO
    };
    // Divisiones: las parejas y los nudos, en orden; se mira el medio de cada una.
    let mut div = [CERO; N + 1 + NUDOS_BISEL];
    let mut nd = 0;
    for k in 0..=N {
        div[nd] = t0 + largo.mul_div(Q64::de_entero(k as i64), Q64::de_entero(N as i64));
        nd += 1;
    }
    for &x in nudos.iter().take(NUDOS_BISEL) {
        if x > t0 && x < t1 {
            let mut i = nd;
            while i > 0 && div[i - 1] > x {
                div[i] = div[i - 1];
                i -= 1;
            }
            div[i] = x;
            nd += 1;
        }
    }
    let medio = |k: usize| (div[k] + div[k + 1]) * MEDIO;
    let mut ini = if f(medio(0)) { Some(t0) } else { None };
    let mut ta = medio(0);
    let mut va = ini.is_some();
    for k in 1..nd - 1 {
        let tb = medio(k);
        let vb = f(tb);
        if vb != va {
            let x = borde(ta, tb, va);
            if vb {
                ini = Some(x);
            } else if let Some(s) = ini.take() {
                tramo(s, x);
            }
        }
        ta = tb;
        va = vb;
    }
    if let Some(s) = ini {
        tramo(s, t1);
    }
}

/// Tramos de la recta `o + d·t` (coordenadas del plano) dentro del prisma, sin biseles.
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn tramos_prisma_largo<const N: usize>(sol: &Solido, pr: &Prisma, o: P3, d: P3, inv: Option<P3>, vista: bool, out: &mut [(Extremo, Extremo); N]) -> Option<usize> {
    tramos_prisma::<MAX_POLIGONO, N>(sol, pr, o, d, inv, vista, out).ok()
}

/// Qué tabla no alcanzó.
enum Lleno {
    Cruces,
    Tramos,
}

/// Los lados del polígono del prisma que cruza la recta `o + d·t` (en su marco; `d` no a lo
/// largo de la extrusión): `f(lado, t)` para cada uno, hasta que devuelva `false`.
/// `vista`: los (p × d) de los puntos están cargados para esta `d` ([`Solido::cargar_vista`]).
fn cruces_lados(sol: &Solido, pr: &Prisma, o: P3, d: P3, vista: bool, mut f: impl FnMut(usize, Q64) -> bool) {
    let pol = sol.poligono(pr);
    let n = pol.len();
    if n == 0 {
        return;
    }
    let (du, dv) = (d[0], d[1]);
    // De qué lado de la recta está cada vértice: (p − o) × d. Cada vértice se usa en sus dos
    // lados, y el denominador del lado es la resta de sus dos puntas.
    // Con la vista cargada: (p − o) × d = p × d − o × d, y p × d ya está: una resta.
    let od = o[0] * dv - o[1] * du;
    let cargado = &sol.vista_lado[pr.ini..pr.ini + n];
    let lado_de = |k: usize| if vista { cargado[k] - od } else { (pol[k][0] - o[0]) * dv - (pol[k][1] - o[1]) * du };
    let mut num_b = lado_de(0);
    for k in 0..n {
        let k1 = if k + 1 == n { 0 } else { k + 1 };
        let num = num_b;
        num_b = lado_de(k1);
        let den = num - num_b;
        if den.abs() < E15 {
            continue;
        }
        // ¿Cruza el lado? 0 ≤ s < 1 con s = num/den, sin dividir (la división de 128 bits es
        // lo más caro del rayo y la mayoría de los lados no se cruzan).
        let cruza = if den > CERO { num >= CERO && num < den } else { num <= CERO && num > den };
        if !cruza {
            continue;
        }
        let (a, b) = (pol[k], pol[k1]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let (ax, ay) = (a[0] - o[0], a[1] - o[1]);
        if !f(k, (ax * ey - ay * ex) / den) {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tramos_prisma<const C: usize, const N: usize>(sol: &Solido, pr: &Prisma, o: P3, d: P3, inv: Option<P3>, vista: bool, out: &mut [(Extremo, Extremo); N]) -> Result<usize, Lleno> {
    // Franja entre las dos tapas.
    let (ta, tb, ca, cb) = if d[2].abs() < E12 {
        if o[2] < pr.w0 || o[2] > pr.w1 {
            return Ok(0);
        }
        (Q64::MIN, Q64::MAX, 0, 1)
    } else {
        let inv = match inv {
            Some(v) => v[2],
            None => UNO / d[2],
        };
        let (a, b) = ((pr.w0 - o[2]) * inv, (pr.w1 - o[2]) * inv);
        if a < b { (a, b, 0, 1) } else { (b, a, 1, 0) }
    };
    let pol = sol.poligono(pr);
    let (du, dv) = (d[0], d[1]);
    if du.abs() < E12 && dv.abs() < E12 {
        // A lo largo de la extrusión: adentro o afuera del polígono.
        if !dentro(pol, o[0], o[1]) {
            return Ok(0);
        }
        out[0] = (Extremo { t: ta, cara: ca }, Extremo { t: tb, cara: cb });
        return Ok(1);
    }
    let mut cruces = [Extremo { t: CERO, cara: 0 }; C];
    let mut nc = 0;
    let mut lleno = false;
    cruces_lados(sol, pr, o, d, vista, |k, t| {
        if nc == C {
            lleno = true;
            return false;
        }
        cruces[nc] = Extremo { t, cara: 2 + sol.grupos[pr.ini + k] as u32 };
        nc += 1;
        true
    });
    if lleno {
        return Err(Lleno::Cruces);
    }
    for i in 1..nc {
        let mut j = i;
        while j > 0 && cruces[j - 1].t > cruces[j].t {
            cruces.swap(j - 1, j);
            j -= 1;
        }
    }
    let mut m = 0;
    let mut i = 0;
    while i + 1 < nc {
        let (e, s) = (cruces[i], cruces[i + 1]);
        i += 2;
        let entra = if e.t > ta { e } else { Extremo { t: ta, cara: ca } };
        let sale = if s.t < tb { s } else { Extremo { t: tb, cara: cb } };
        if entra.t < sale.t {
            if m == N {
                return Err(Lleno::Tramos);
            }
            out[m] = (entra, sale);
            m += 1;
        }
    }
    Ok(m)
}

/// ¿(x, y) está dentro del polígono? (regla par-impar)
fn dentro(pol: &[P2], x: Q64, y: Q64) -> bool {
    let mut d = false;
    let n = pol.len();
    for k in 0..n {
        let (a, b) = (pol[k], pol[(k + 1) % n]);
        if (a[1] > y) != (b[1] > y) && x < a[0] + (b[0] - a[0]).mul_div(y - a[1], b[1] - a[1]) {
            d = !d;
        }
    }
    d
}

fn ordenar(c: &mut [Q64]) {
    for i in 1..c.len() {
        let mut j = i;
        while j > 0 && c[j - 1] > c[j] {
            c.swap(j - 1, j);
            j -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// De f64 a Q64 (las pruebas arman las figuras con decimales; el sólido es Q64).
    fn q(v: f64) -> Q64 {
        Q64((v * 18_446_744_073_709_551_616.0) as i128)
    }
    fn f(v: Q64) -> f64 {
        v.0 as f64 / 18_446_744_073_709_551_616.0
    }
    fn q2(p: [f64; 2]) -> P2 {
        [q(p[0]), q(p[1])]
    }
    fn q3(p: [f64; 3]) -> P3 {
        [q(p[0]), q(p[1]), q(p[2])]
    }
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        std::vec![q2([x0, y0]), q2([x1, y0]), q2([x1, y1]), q2([x0, y1])]
    }
    fn circulo(cx: f64, cy: f64, r: f64, n: usize) -> Vec<P2> {
        (0..n).map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            q2([cx + r * a.cos(), cy + r * a.sin()])
        }).collect()
    }
    fn cerca(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn placa_con_agujero() {
        let mut s = Solido::nuevo();
        assert!(s.propiedades().is_none(), "sin salientes no hay sólido");
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(18.0), false);
        let p = s.propiedades().unwrap();
        assert!(cerca(p.volumen_f(), 108_000.0, 1e-4), "{p:?}");
        assert!(cerca(p.centro_f()[0], 50.0, 1e-3) && cerca(p.centro_f()[1], 30.0, 1e-3) && cerca(p.centro_f()[2], 9.0, 1e-3), "{p:?}");
        // Agujero pasante Ø20 (polígono de 60 lados, como el croquis).
        let hueco = circulo(30.0, 30.0, 10.0, 60);
        let area: f64 = 30.0 * 100.0 * (std::f64::consts::TAU / 60.0).sin();
        s.agregar(Plano::Superior, hueco.into_iter(), q(-1.0), q(19.0), true);
        let p = s.propiedades().unwrap();
        assert!(cerca(p.volumen_f(), 108_000.0 - area * 18.0, 2e-4), "{p:?}");
        assert!(p.centro_f()[0] > 50.0, "el agujero corre el centro: {p:?}");
    }

    #[test]
    fn una_recta_con_muchos_cruces_no_pierde_ninguno() {
        // 200 ranuras de costado a la recta: pasa la tabla corta (128).
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 801.0, 20.0).into_iter(), q(0.0), q(10.0), false);
        for k in 0..200 {
            let x = 1.0 + 4.0 * k as f64;
            assert!(s.agregar(Plano::Superior, rect(x, -1.0, x + 2.0, 21.0).into_iter(), q(-1.0), q(11.0), true));
        }
        let (mut tramos, mut largo) = (0, 0.0);
        s.recorrer_recta(q3([0.0, 10.0, 5.0]), q3([1.0, 0.0, 0.0]), &mut |z0, z1, dentro| {
            if s.en_cuerpo(0, dentro) {
                tramos += 1;
                largo += f(z1 - z0);
            }
            true
        });
        assert!(tramos == 201 && cerca(largo, 401.0, 1e-9), "{tramos} tramos, {largo} mm de material");
        assert_eq!(s.altura_recta(q3([0.0, 10.0, 5.0]), q3([1.0, 0.0, 0.0])).map(|t| f(t).round()), Some(801.0));

        // Un peine de 300 dientes en un solo volumen: 600 cruces (la corta, 96).
        let mut pol = std::vec![[0.0, 0.0], [900.0, 0.0]];
        for k in (0..300).rev() {
            let x = 3.0 * k as f64;
            pol.extend([[x + 2.0, 1.0], [x + 2.0, 10.0], [x + 1.0, 10.0]]);
            if k > 0 {
                pol.push([x + 1.0, 1.0]);
            }
        }
        pol.extend([[1.0, 1.0], [0.0, 1.0]]);
        assert!(pol.len() > 1000);
        let mut p = Solido::nuevo();
        p.agregar(Plano::Superior, pol.into_iter().map(q2), q(0.0), q(4.0), false);
        let mut dientes = 0;
        p.recorrer_recta(q3([-1.0, 5.0, 2.0]), q3([1.0, 0.0, 0.0]), &mut |_, _, dentro| {
            dientes += p.en_cuerpo(0, dentro) as u32;
            true
        });
        assert_eq!(dientes, 300);
    }

    #[test]
    fn lo_que_no_entra_queda_marcado() {
        let mut s = Solido::nuevo();
        for k in 0..MAX_PRISMAS {
            assert!(s.agregar(Plano::Superior, rect(k as f64, 0.0, k as f64 + 0.5, 1.0).into_iter(), q(0.0), q(1.0), false));
        }
        assert_eq!(s.tope(), Tope::Nada);
        assert!(!s.agregar(Plano::Superior, rect(0.0, 5.0, 1.0, 6.0).into_iter(), q(0.0), q(1.0), false));
        assert_eq!(s.tope(), Tope::Volumenes);
        s.reiniciar();
        assert_eq!(s.tope(), Tope::Nada, "al rearmar se vuelve a mirar");
    }

    #[test]
    fn la_cara_de_un_volumen_mayor_que_255_no_se_mezcla_con_el_cuerpo() {
        let f = id_cara(15, 1023, CARA_BISEL | 3);
        assert_eq!((cuerpo_de_cara(f), prisma_de_cara(f), f & 0xFFFF), (15, 1024, CARA_BISEL | 3));
        assert_eq!(id_cara(0, 0, 1), (1 << 16) | 1, "las de siempre (y los .ensamble guardados) no cambian");
    }

    #[test]
    fn planos_frontal_y_lateral_se_cruzan() {
        // Perfil frontal 100×50 (x, z) extruido 30 hacia -y.
        let mut s = Solido::nuevo();
        s.agregar(Plano::Frontal, rect(0.0, 0.0, 100.0, 50.0).into_iter(), q(0.0), q(30.0), false);
        let p = s.propiedades().unwrap();
        assert!(cerca(p.volumen_f(), 150_000.0, 1e-4), "{p:?}");
        assert!(cerca(p.centro_f()[0], 50.0, 1e-3) && cerca(p.centro_f()[1], -15.0, 1e-3) && cerca(p.centro_f()[2], 25.0, 1e-3), "{p:?}");
        // Ranura desde el plano lateral: (y, z) = (-20..-10, 30..60), a lo largo de x 40..60.
        s.agregar(Plano::Lateral, rect(-20.0, 30.0, -10.0, 60.0).into_iter(), q(40.0), q(60.0), true);
        let p = s.propiedades().unwrap();
        assert!(cerca(p.volumen_f(), 150_000.0 - 20.0 * 10.0 * 20.0, 1e-3), "{p:?}");
    }

    /// Perfil de un bloque de prueba: x desde el
    /// borde izquierdo, y desde la base; A, B son las medidas que cambian.
    fn tool_block(a: f64, b: f64) -> Vec<[f64; 2]> {
        let arco = |c: (f64, f64), r: f64, p: (f64, f64), q: (f64, f64), antihorario: bool, out: &mut Vec<[f64; 2]>| {
            let a0 = (p.1 - c.1).atan2(p.0 - c.0);
            let mut a1 = (q.1 - c.1).atan2(q.0 - c.0);
            if antihorario && a1 < a0 {
                a1 += std::f64::consts::TAU;
            }
            if !antihorario && a1 > a0 {
                a1 -= std::f64::consts::TAU;
            }
            for k in 0..30 {
                let t = a0 + (a1 - a0) * k as f64 / 30.0;
                out.push([c.0 + r * t.cos(), c.1 + r * t.sin()]);
            }
        };
        let cx29 = (a - 29.0) + 29.0 * 19.0 / (b - 24.0);
        let c29 = (cx29, 19.0);
        let xb = cx29 - (29.0f64 * 29.0 - 19.0 * 19.0).sqrt();
        let c5 = (cx29 - (34.0f64 * 34.0 - 25.0).sqrt(), 14.0);
        let t5b = (c5.0 + 5.0 * (c29.0 - c5.0) / 34.0, c5.1 + 5.0 * (c29.1 - c5.1) / 34.0);
        let (sa, ca) = (-10.0f64).to_radians().sin_cos();
        let (d, n) = ((ca, sa), (-sa, ca));
        let base = (14.0 + 19.0 * n.0 - (a - 29.0), 51.0 + 19.0 * n.1 - b);
        let bq = 2.0 * (base.0 * d.0 + base.1 * d.1);
        let cq = base.0 * base.0 + base.1 * base.1 - 361.0;
        let s = (-bq - (bq * bq - 4.0 * cq).sqrt()) / 2.0;
        let c19 = (14.0 + 19.0 * n.0 + s * d.0, 51.0 + 19.0 * n.1 + s * d.1);
        let t19 = (14.0 + s * d.0, 51.0 + s * d.1);
        let mut v = std::vec![[7.0, 19.0]];
        arco(c5, 5.0, (c5.0, 19.0), t5b, false, &mut v);
        arco(c29, 29.0, t5b, (xb, 0.0), true, &mut v);
        v.extend([[xb, 0.0], [a - 29.0, 0.0], [a, b - 24.0], [a, b - 5.0], [a - 5.0, b]]);
        arco(c19, 19.0, (a - 29.0, b), t19, false, &mut v);
        v.extend([[t19.0, t19.1], [14.0, 51.0], [7.0, 51.0], [0.0, 44.0], [0.0, 26.0]]);
        v
    }

    #[test]
    fn bloque_de_prueba() {
        // Acero AISI 1020, densidad 0,0079 g/mm³; el Ø14 es pasante.
        for (a, b, c, masa) in [(81.0, 57.0, 43.0, 939.54), (84.0, 59.0, 45.0, 1032.32)] {
            let mut s = Solido::nuevo();
            s.agregar(Plano::Frontal, tool_block(a, b).into_iter().map(q2), q(0.0), q(c), false);
            s.agregar(Plano::Frontal, circulo(14.0, 33.0, 7.0, 60).into_iter(), q(-1.0), q(c + 1.0), true);
            let p = s.propiedades().unwrap();
            let m = p.volumen_f() * 0.0079;
            std::eprintln!("Tool Block A={a} B={b} C={c}: {m:.2} g (examen: {masa} g)");
            // El examen pide estar dentro del 1 %; el cálculo da mucho mejor.
            assert!(cerca(m, masa, 0.002), "A={a} B={b} C={c}: {m:.2} g (esperado {masa})");
        }
    }

    fn bisel(prisma: u16, tapa: u8, medida: f64, chaflan: bool, grupos: &[u16]) -> Bisel {
        let mut g = [0u16; MAX_LADOS_BISEL];
        g[..grupos.len()].copy_from_slice(grupos);
        Bisel { prisma, tapa, medida: q(medida), chaflan, grupos: g, n: grupos.len() }
    }

    #[test]
    fn redondeo_y_chaflan_de_una_arista_de_arriba() {
        use std::f64::consts::PI;
        let placa = || {
            let mut s = Solido::nuevo();
            s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(20.0), false);
            s
        };
        // Redondeo r5 en el borde de arriba del lado y = 0 (lado 0): quita (r² − πr²/4)·100.
        let mut s = placa();
        assert!(s.agregar_bisel(bisel(0, 1, 5.0, false, &[0])));
        let v = s.propiedades().unwrap().volumen_f();
        let quitado = (25.0 - PI * 25.0 / 4.0) * 100.0;
        assert!((120_000.0 - v - quitado).abs() < quitado * 0.03, "quitó {} (esperado {quitado})", 120_000.0 - v);
        // Chaflán 5 en el mismo borde: quita r²/2·100; y en la tapa de abajo, lo mismo.
        let mut s = placa();
        s.agregar_bisel(bisel(0, 1, 5.0, true, &[0]));
        let v = s.propiedades().unwrap().volumen_f();
        assert!((120_000.0 - v - 1250.0).abs() < 1250.0 * 0.03, "quitó {}", 120_000.0 - v);
        let mut s = placa();
        s.agregar_bisel(bisel(0, 0, 5.0, true, &[0]));
        let p = s.propiedades().unwrap();
        assert!((120_000.0 - p.volumen_f() - 1250.0).abs() < 1250.0 * 0.03, "abajo quitó {}", 120_000.0 - p.volumen_f());
        assert!(p.centro_f()[2] > 10.0, "sin el borde de abajo el centro sube: {:?}", p.centro);
    }

    #[test]
    fn redondeo_del_borde_de_un_agujero() {
        use std::f64::consts::PI;
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(20.0), false);
        s.agregar(Plano::Superior, circulo(50.0, 30.0, 10.0, 60).into_iter(), q(0.0), q(20.0), true);
        let antes = s.propiedades().unwrap().volumen_f();
        // Todos los lados del círculo (60) en el borde de arriba del hueco.
        let grupos: Vec<u16> = (0..16).collect();
        let mut b = bisel(1, 1, 2.0, false, &grupos);
        // El círculo tiene 60 lados: un bisel con los 16 primeros cubre un cuarto y pico; se usan cuatro.
        let mut quitado_total = 0.0;
        for k in 0..4u16 {
            for (j, g) in b.grupos.iter_mut().enumerate() {
                *g = (k * 15 + j as u16).min(59);
            }
            b.n = 16;
            s.agregar_bisel(b);
        }
        let despues = s.propiedades().unwrap().volumen_f();
        quitado_total += antes - despues;
        // Sección quitada r²(1 − π/4), su centro a r(10 − 3π)/(12 − 3π) del borde.
        let r = 2.0;
        let seccion = r * r * (1.0 - PI / 4.0);
        let xc = r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
        let esperado = seccion * 2.0 * PI * (10.0 + xc);
        assert!((quitado_total - esperado).abs() < esperado * 0.08, "quitó {quitado_total} (esperado {esperado})");
    }

    /// Bloque 100×60×20 con un rebaje (20, 20)-(80, 40) de 10 y un R4 en el
    /// borde de arriba de su lado de atrás (y = 40, grupo 2).
    fn rebaje_con_redondeo_atras() -> std::boxed::Box<Solido> {
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(20.0), false);
        s.agregar(Plano::Superior, rect(20.0, 20.0, 80.0, 40.0).into_iter(), q(10.0), q(20.0), true);
        s.agregar_bisel(bisel(1, 1, 4.0, false, &[2]));
        s
    }

    #[test]
    fn redondeo_termina_plano_contra_la_pared_de_al_lado() {
        use std::f64::consts::PI;
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(20.0), false);
        s.agregar(Plano::Superior, rect(20.0, 20.0, 80.0, 40.0).into_iter(), q(10.0), q(20.0), true);
        let antes = s.propiedades().unwrap().volumen_f();
        s.agregar_bisel(bisel(1, 1, 4.0, false, &[2]));
        let quitado = antes - s.propiedades().unwrap().volumen_f();
        // Solo a lo largo de los 60 del lado: sin tapas redondas en las puntas.
        let esperado = 16.0 * (1.0 - PI / 4.0) * 60.0;
        assert!((quitado - esperado).abs() < esperado * 0.03, "quitó {quitado} (esperado {esperado})");
    }

    #[test]
    fn redondeo_sigue_por_las_tangentes() {
        use std::f64::consts::PI;
        // Placa 100×60 con esquinas R10: rectas (grupos pares) y arcos (impares).
        let mut pol = Vec::new();
        let r = 10.0;
        let esquinas = [(90.0, 10.0, -90.0), (90.0, 50.0, 0.0), (10.0, 50.0, 90.0), (10.0, 10.0, 180.0)];
        for (k, &(cx, cy, a0)) in esquinas.iter().enumerate() {
            for j in 0..=12 {
                let a = (a0 + 90.0 * j as f64 / 12.0) * PI / 180.0;
                // Cada punto empieza el lado que sale de él: arco, salvo el último
                // (que empieza la recta hasta el arco siguiente).
                let g = if j < 12 { 2 * k as u16 + 1 } else { 2 * k as u16 + 2 };
                pol.push(([cx + r * a.cos(), cy + r * a.sin()], g % 8));
            }
        }
        let mut s = Solido::nuevo();
        s.agregar_con_grupos(Plano::Superior, pol.into_iter().map(|(p, g)| (q2(p), g)), q(0.0), q(18.0), false);
        let antes = s.propiedades().unwrap().volumen_f();
        // Solo la recta de abajo (grupo 2): sigue por los arcos y las demás rectas.
        s.agregar_bisel(bisel(0, 1, 2.0, false, &[2]));
        assert_eq!(s.biseles[0].n, 8, "todas las figuras: {:?}", &s.biseles[0].grupos[..s.biseles[0].n]);
        let quitado = antes - s.propiedades().unwrap().volumen_f();
        let m = 2.0;
        let seccion = m * m * (1.0 - PI / 4.0);
        let xc = m * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
        let esperado = seccion * (2.0 * (80.0 + 40.0) + 2.0 * PI * (r - xc));
        assert!((quitado - esperado).abs() < esperado * 0.05, "quitó {quitado} (esperado {esperado})");
        // Un quiebre (la esquina de un rectángulo) no sigue.
        let mut s = Solido::nuevo();
        s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(18.0), false);
        s.agregar_bisel(bisel(0, 1, 2.0, false, &[0]));
        assert_eq!(s.biseles[0].n, 1);
    }

    #[test]
    fn redondeo_sin_serrucho_junto_a_la_pared() {
        // Rectas como las de la vista (de frente y desde arriba) que cruzan la
        // pared del rebaje al pie del redondeo, donde lo que quita es una astilla
        // fina contra la pared: cada punto tiene que dar lo mismo que la cuenta exacta.
        let s = rebaje_con_redondeo_atras();
        let mut tr = [(Extremo { t: Q64::CERO, cara: 0 }, Extremo { t: Q64::CERO, cara: 0 }); 64];
        let d = [0.35, 0.8, -0.45];
        let (mut errores, mut astilla) = (0, 0);
        for ix in 0..20 {
            for iz in 0..20 {
                // Cruza la pared y = 40 en (x, 40, z).
                let (x, z) = (30.0 + 2.0 * ix as f64, 16.2 + 0.09 * iz as f64);
                let o = [x - d[0] * 10.0, 40.0 - d[1] * 10.0, z - d[2] * 10.0];
                let n = s.tramos_recta(1, q3(o), q3(d), &mut tr).unwrap();
                let mut t = 10.0;
                while t < 10.5 {
                    let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
                    let (e, h) = (p[1] - 40.0, p[2] - 16.0);
                    let borde = (4.0 - e) * (4.0 - e) + h * h - 16.0;
                    if e > 1e-6 && h > 0.0 && borde.abs() > 1e-6 {
                        let quita = borde > 0.0;
                        astilla += quita as usize;
                        let dentro = tr[..n].iter().any(|(a, b)| f(a.t) <= t && t < f(b.t));
                        errores += (quita != dentro) as usize;
                    }
                    t += 0.0005;
                }
            }
        }
        assert!(astilla > 1000, "{astilla}");
        assert_eq!(errores, 0, "{errores} puntos al revés (de {astilla} en la astilla)");
    }

    #[test]
    fn chaflan_y_redondeo_del_borde_de_un_agujero_de_una_figura() {
        use std::f64::consts::PI;
        for chaflan in [true, false] {
            let mut s = Solido::nuevo();
            s.agregar(Plano::Superior, rect(0.0, 0.0, 100.0, 60.0).into_iter(), q(0.0), q(18.0), false);
            // Círculo: todos los lados del mismo grupo (una figura), como en el croquis.
            s.agregar_con_grupos(Plano::Superior, circulo(50.0, 30.0, 4.0, 60).into_iter().map(|p| (p, 7)), q(0.0), q(18.0), true);
            let antes = s.propiedades().unwrap().volumen_f();
            s.agregar_bisel(bisel(1, 1, 2.0, chaflan, &[7]));
            let despues = s.propiedades().unwrap().volumen_f();
            // Chaflán: triángulo de 2×2 a 45° alrededor (centro a 2/3 del borde);
            // redondeo: r²(1 − π/4) con su centro a r(10 − 3π)/(12 − 3π).
            let esperado = if chaflan {
                2.0 * 2.0 / 2.0 * 2.0 * PI * (4.0 + 2.0 / 3.0)
            } else {
                4.0 * (1.0 - PI / 4.0) * 2.0 * PI * (4.0 + 2.0 * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI))
            };
            assert!((antes - despues - esperado).abs() < esperado * 0.06, "chaflán={chaflan}: quitó {} (esperado {esperado})", antes - despues);
        }
    }
}
