//! Ensamblajes: piezas (`.croquis`) colocadas como componentes. Cada
//! componente sigue la regla del objeto universal: su capa 0 es la
//! transformación (posición y giros), su contenido es la pieza (guardada una
//! sola vez) y aparte va su apariencia (color, si se ve). Mover un componente
//! solo toca la transformación. La vista traza todas las piezas colocadas; las
//! propiedades físicas dan la masa y el centro de masa del conjunto.

use crate::config::TextoFijo;
use crate::masa::{Marco, Solido};
use crate::render3d;
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use componentes::vista::Camara;
use motor::q64::{Caja3, Punto3, Q64};
use motor::{Point2D, Rect};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const MAX_COMPONENTES: usize = 8;
/// Ancho del panel de la izquierda.
pub const ANCHO_PANEL: u32 = 250;
const ALTO_FILA: i32 = 24;

const fn alinear(n: usize) -> usize {
    (n + 15) & !15
}

/// Bytes de memoria para [`Ensamble::nuevo`] (las piezas de los componentes).
pub const fn bytes_memoria() -> usize {
    64 + alinear(core::mem::size_of::<Solido>()) * MAX_COMPONENTES
}

/// Un componente: qué pieza es, dónde está y cómo se ve.
#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Componente {
    pub nombre: TextoFijo<48>,
    /// Archivo de la pieza (para volver a cargarla).
    pub ruta: TextoFijo<255>,
    /// Posición (mm) y giros alrededor de X, Y y Z (grados, en ese orden).
    pub posicion: [Q64; 3],
    pub giro: [Q64; 3],
    pub color: [u8; 3],
    pub oculto: bool,
}

impl Componente {
    pub fn nuevo(nombre: &str, ruta: &str) -> Self {
        Self { nombre: TextoFijo::de(nombre), ruta: TextoFijo::de(ruta), posicion: [Q64::CERO; 3], giro: [Q64::CERO; 3], color: crate::diseno::COLORES[0], oculto: false }
    }

    /// Transformación del componente: de las coordenadas de la pieza al mundo.
    pub fn marco(&self) -> Marco {
        let rad = |g: Q64| g.mul(Q64::PI).dividir(Q64::de_entero(180)).unwrap_or(Q64::CERO);
        let sc = |g: Q64| rad(g).sin_cos();
        let ((sx, cx), (sy, cy), (sz, cz)) = (sc(self.giro[0]), sc(self.giro[1]), sc(self.giro[2]));
        // R = Rz · Ry · Rx: columnas = ejes de la pieza en el mundo.
        let r = [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ];
        let col = |j: usize| [r[0][j], r[1][j], r[2][j]];
        Marco { o: self.posicion, u: col(0), v: col(1), w: col(2) }
    }
}

/// Copia un sólido de memoria a memoria (sin pasar 80 KB por la pila).
fn copiar_solido(de: &Solido, a: &mut Solido) {
    // SAFETY: `Solido` es `Copy` (datos planos) y `de` y `a` no se superponen
    // (uno es prestado y el otro exclusivo).
    unsafe { core::ptr::copy_nonoverlapping(de as *const Solido, a as *mut Solido, 1) };
}

/// Toma un sólido (en cero) del principio de `buf`, alineado.
fn tomar(buf: &mut [u8]) -> Option<(&mut Solido, &mut [u8])> {
    let desfase = buf.as_ptr().align_offset(core::mem::align_of::<Solido>());
    if desfase > buf.len() {
        return None;
    }
    let (_, resto) = buf.split_at_mut(desfase);
    let n = alinear(core::mem::size_of::<Solido>()).min(resto.len());
    if n < core::mem::size_of::<Solido>() {
        return None;
    }
    let (este, resto) = resto.split_at_mut(n);
    Some((croquis::en_memoria::<Solido>(este)?, resto))
}

/// Campos del componente elegido.
const ETIQUETAS_CAMPOS: [&str; 6] = ["X (mm)", "Y (mm)", "Z (mm)", "Giro X (°)", "Giro Y (°)", "Giro Z (°)"];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Zona {
    Solapa(Solapa),
    Fila(usize),
    Campo(usize),
    Color,
    Ocultar,
    Quitar,
    Relacion(usize),
    Tipo(TipoRelacion),
    Valor,
    Agregar,
}

/// Solapas del panel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Solapa {
    Componentes,
    Relaciones,
}

pub const MAX_RELACIONES: usize = 16;

/// Relación de posición entre dos caras.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TipoRelacion {
    /// Dos planos juntos (o un eje en un plano no: solo planos).
    Coincidente,
    /// Dos ejes (agujeros, pernos) alineados.
    Concentrica,
    /// Dos planos paralelos a una distancia (mm).
    Distancia,
    /// Dos planos a un ángulo (grados), girando alrededor del eje concéntrico.
    Angulo,
}

impl TipoRelacion {
    pub fn nombre(self) -> &'static str {
        match self {
            TipoRelacion::Coincidente => "Coincidente",
            TipoRelacion::Concentrica => "Concéntrica",
            TipoRelacion::Distancia => "Distancia",
            TipoRelacion::Angulo => "Ángulo",
        }
    }
    fn clave(self) -> &'static str {
        match self {
            TipoRelacion::Coincidente => "coincidente",
            TipoRelacion::Concentrica => "concentrica",
            TipoRelacion::Distancia => "distancia",
            TipoRelacion::Angulo => "angulo",
        }
    }
    fn orden(self) -> u8 {
        match self {
            TipoRelacion::Concentrica => 0,
            TipoRelacion::Coincidente | TipoRelacion::Distancia => 1,
            TipoRelacion::Angulo => 2,
        }
    }
    const TODAS: [TipoRelacion; 4] = [TipoRelacion::Coincidente, TipoRelacion::Concentrica, TipoRelacion::Distancia, TipoRelacion::Angulo];
}

/// Una cara de un componente: el número de componente y la cara de su pieza
/// ((prisma + 1) << 16 | cara, como la vista sombreada).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RefCara {
    pub comp: u8,
    pub cara: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Relacion {
    pub tipo: TipoRelacion,
    /// Distancia (mm) o ángulo (grados).
    pub valor: Q64,
    pub a: RefCara,
    pub b: RefCara,
}

/// Geometría de una cara en el mundo: un plano (punto y normal hacia afuera
/// del material) o un eje (punto, dirección y radio).
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Geometria {
    Plano { p: V3, n: V3 },
    Eje { p: V3, d: V3, r: Q64 },
}

type V3 = crate::masa::P3;
type V2 = crate::masa::P2;
const CERO: Q64 = Q64::CERO;
const UNO: Q64 = Q64::UNO;
/// 1e-3, 1e-6, 1e-9, 1e-12 mm (o rad).
const E3: Q64 = Q64::de_fraccion(1, 1000);
const E6: Q64 = Q64::de_fraccion(1, 1_000_000);
const E9: Q64 = Q64::de_fraccion(1, 1_000_000_000);
const E12: Q64 = Q64::de_fraccion(1, 1_000_000_000_000);
fn mas(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn menos(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn por(a: V3, k: Q64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn punto(a: V3, b: V3) -> Q64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cruz(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn largo(a: V3) -> Q64 {
    punto(a, a).raiz()
}
fn unitario(a: V3) -> V3 {
    let l = largo(a);
    if l > E12 { [a[0] / l, a[1] / l, a[2] / l] } else { a }
}
fn atan2(y: Q64, x: Q64) -> Q64 {
    Q64::atan2(y, x)
}

/// Gira `v` alrededor del eje unitario `k` un ángulo `a` (Rodrigues).
fn girar(v: V3, k: V3, a: Q64) -> V3 {
    let (s, c) = a.sin_cos();
    mas(mas(por(v, c), por(cruz(k, v), s)), por(k, punto(k, v) * (UNO - c)))
}

/// Gira el marco alrededor de la recta (punto `c`, eje unitario `k`).
fn girar_marco(m: &mut Marco, c: V3, k: V3, a: Q64) {
    if a.abs() < E12 {
        return;
    }
    m.o = mas(c, girar(menos(m.o, c), k, a));
    m.u = girar(m.u, k, a);
    m.v = girar(m.v, k, a);
    m.w = girar(m.w, k, a);
}

/// Giro que lleva la dirección `a` a la `b` (unitarias): (eje, ángulo).
fn giro_entre(a: V3, b: V3) -> (V3, Q64) {
    let x = cruz(a, b);
    let s = largo(x);
    let c = punto(a, b);
    if s < E9 {
        if c > CERO {
            return ([CERO, CERO, UNO], CERO);
        }
        // Opuestas: cualquier eje perpendicular.
        let otro = if a[0].abs() < Q64::de_fraccion(9, 10) { [UNO, CERO, CERO] } else { [CERO, UNO, CERO] };
        return (unitario(cruz(a, otro)), Q64::PI);
    }
    ([x[0] / s, x[1] / s, x[2] / s], atan2(s, c))
}

/// Masa y centro de masa del conjunto.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PropiedadesEnsamble {
    pub volumen: Q64,
    pub masa: Q64,
    pub centro: V3,
    pub componentes: usize,
}

/// Cuántos campos de texto lleva (sus tensores los da `main`): los seis de la posición y el giro
/// del componente elegido (0 a 5) y el valor de la relación ([`VALOR`]).
pub const CAMPOS: usize = 7;
/// El campo del valor de la relación (distancia o ángulo).
const VALOR: u8 = 6;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct Ensamble<'a> {
    piezas: [&'a mut Solido; MAX_COMPONENTES],
    componentes: [Componente; MAX_COMPONENTES],
    n: usize,
    pub camara: Camara,
    capa: &'a mut [u32],
    caras: &'a mut [u32],
    clave: u64,
    area3d: Rect,
    /// Cambia con cada edición (parte de la clave de la vista).
    version: u64,
    elegido: Option<usize>,
    /// Relaciones de posición, la elegida en la lista y las caras elegidas.
    relaciones: [Relacion; MAX_RELACIONES],
    n_rel: usize,
    sel_rel: Option<usize>,
    caras_sel: [Option<RefCara>; 2],
    tipo_rel: TipoRelacion,
    solapa: Solapa,
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    pub teclado: Teclado,
    area: Rect,
    raton: Point2D,
    orbita: Option<(Point2D, bool)>,
    pulsado: Option<Point2D>,
    hover: Option<Zona>,
    aviso: TextoFijo<160>,
    pub modificado: bool,
    /// Encuadrar al dibujar (se pidió antes de que la vista tuviera tamaño).
    encuadre_pendiente: bool,
}

impl<'a> Ensamble<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nuevo(memoria: &'a mut [u8], capa: &'a mut [u32], caras: &'a mut [u32], teclado: Teclado, tensores: &'a mut [TensorWidget]) -> Option<Self> {
        let mut resto = memoria;
        let mut piezas: [Option<&'a mut Solido>; MAX_COMPONENTES] = Default::default();
        for p in piezas.iter_mut() {
            let (s, r) = tomar(resto)?;
            *p = Some(s);
            resto = r;
        }
        Some(Self {
            piezas: piezas.map(|p| p.expect("pieza")),
            componentes: [Componente::nuevo("", ""); MAX_COMPONENTES],
            n: 0,
            camara: Camara::default(),
            capa,
            caras,
            clave: 0,
            area3d: Rect::new(0, 0, 0, 0),
            version: 1,
            elegido: None,
            relaciones: [Relacion { tipo: TipoRelacion::Coincidente, valor: Q64::CERO, a: RefCara { comp: 0, cara: 0 }, b: RefCara { comp: 0, cara: 0 } }; MAX_RELACIONES],
            n_rel: 0,
            sel_rel: None,
            caras_sel: [None; 2],
            tipo_rel: TipoRelacion::Coincidente,
            solapa: Solapa::Componentes,
            campos: Lineas::cargar_en(&DECLARADOS, tensores),
            teclado,
            area: Rect::new(0, 0, 0, 0),
            raton: Point2D::new(0, 0),
            orbita: None,
            pulsado: None,
            hover: None,
            aviso: TextoFijo::vacio(),
            modificado: false,
            encuadre_pendiente: false,
        })
    }

    pub fn componentes(&self) -> &[Componente] {
        &self.componentes[..self.n]
    }

    pub fn elegido(&self) -> Option<usize> {
        self.elegido
    }

    pub fn aviso(&self) -> &str {
        self.aviso.como_str()
    }

    pub fn avisar(&mut self, t: &str) {
        self.aviso = TextoFijo::de(t);
    }

    pub fn vaciar(&mut self) {
        self.n = 0;
        self.n_rel = 0;
        self.sel_rel = None;
        self.caras_sel = [None; 2];
        self.elegido = None;
        self.version += 1;
        self.modificado = false;
    }

    /// Agrega un componente con la pieza `pieza` (se copia). Si no se dio
    /// posición, va a la derecha de lo que ya hay. Devuelve su número.
    pub fn agregar(&mut self, mut c: Componente, pieza: &Solido, colocar: bool) -> Option<usize> {
        if self.n == MAX_COMPONENTES {
            self.avisar("No entran más componentes en el ensamblaje.");
            return None;
        }
        let i = self.n;
        copiar_solido(pieza, self.piezas.get_mut(i)?);
        if colocar && i > 0 {
            if let Some(caja) = self.caja() {
                let ancho_nuevo = pieza.caja().map_or(CERO, |(lo, _)| lo[0]);
                c.posicion[0] = caja.max.x + Q64::de_entero(10) - ancho_nuevo;
            }
        }
        if colocar {
            c.color = crate::diseno::COLORES[i % crate::diseno::COLORES.len()];
        }
        self.componentes[i] = c;
        self.n += 1;
        self.elegido = Some(i);
        self.cargar_campos();
        self.tocar();
        Some(i)
    }

    fn tocar(&mut self) {
        self.version += 1;
        self.modificado = true;
    }

    /// Quita el componente `i`.
    pub fn quitar(&mut self, i: usize) {
        if i >= self.n {
            return;
        }
        for k in i..self.n - 1 {
            self.componentes[k] = self.componentes[k + 1];
            let (a, b) = self.piezas.split_at_mut(k + 1);
            copiar_solido(b[0], a[k]);
        }
        self.n -= 1;
        let ic = i as u8;
        let mut k = 0;
        for j in 0..self.n_rel {
            let mut r = self.relaciones[j];
            if r.a.comp == ic || r.b.comp == ic {
                continue;
            }
            for c in [&mut r.a, &mut r.b] {
                if c.comp > ic {
                    c.comp -= 1;
                }
            }
            self.relaciones[k] = r;
            k += 1;
        }
        self.n_rel = k;
        self.caras_sel = [None; 2];
        self.elegido = None;
        self.tocar();
    }

    /// Cambia la posición y los giros del componente `i` (su capa de transformación).
    pub fn colocar(&mut self, i: usize, posicion: [Q64; 3], giro: [Q64; 3]) {
        if i < self.n {
            self.componentes[i].posicion = posicion;
            self.componentes[i].giro = giro;
            self.tocar();
            if self.elegido == Some(i) {
                self.cargar_campos();
            }
        }
    }

    pub fn relaciones(&self) -> &[Relacion] {
        &self.relaciones[..self.n_rel]
    }

    /// Geometría de una cara de un componente, en el mundo.
    pub fn geometria(&self, r: RefCara) -> Option<Geometria> {
        let k = r.comp as usize;
        if k >= self.n {
            return None;
        }
        let sol = &*self.piezas[k];
        let i = crate::masa::prisma_de_cara(r.cara);
        if i == 0 || i > sol.n_prismas {
            return None;
        }
        let pr = &sol.prismas[i - 1];
        let c = r.cara & 0xFFFF;
        let marco = self.componentes[k].marco();
        // Primero en coordenadas de la pieza, después al mundo.
        let local = match c {
            0 | 1 => {
                let w = if c == 1 { pr.w1 } else { pr.w0 };
                let n = if c == 1 { pr.marco.w } else { por(pr.marco.w, -UNO) };
                // En un corte la superficie mira al revés (hacia el hueco).
                let n = if pr.corte { por(n, -UNO) } else { n };
                Geometria::Plano { p: pr.marco.punto([CERO, CERO], w), n }
            }
            g if g < crate::masa::CARA_BISEL => {
                let g = (g - 2) as u16;
                let pol = sol.poligono(pr);
                let np = pol.len();
                // Puntos de la figura (en orden).
                let mut pts: [V2; 3] = [[CERO; 2]; 3];
                let (mut primero, mut cuantos, mut ultimo) = (None, 0usize, [CERO; 2]);
                for k in 0..np {
                    if sol.grupos[pr.ini + k] == g {
                        if primero.is_none() {
                            primero = Some(pol[k]);
                        }
                        ultimo = pol[(k + 1) % np];
                        if cuantos == np / 2 || cuantos == 1 {
                            pts[1] = pol[k];
                        }
                        cuantos += 1;
                    }
                }
                let a = primero?;
                pts[0] = a;
                pts[2] = ultimo;
                // ¿Recta o curva? Tres puntos casi alineados = un lado recto.
                let (ab, ac) = ([pts[1][0] - a[0], pts[1][1] - a[1]], [pts[2][0] - a[0], pts[2][1] - a[1]]);
                let area = ab[0] * ac[1] - ab[1] * ac[0];
                let es_circulo = (pts[2][0] - a[0]).abs() < E9 && (pts[2][1] - a[1]).abs() < E9;
                if cuantos >= 3 && (area.abs() > E6 || es_circulo) {
                    // Círculo por tres puntos (en un círculo cerrado el último es el primero: se usa otro).
                    let tercero = if es_circulo {
                        let mut t = a;
                        let mut vistos = 0;
                        for k in 0..np {
                            if sol.grupos[pr.ini + k] == g {
                                vistos += 1;
                                if vistos == cuantos / 4 + 1 {
                                    t = pol[k];
                                }
                            }
                        }
                        t
                    } else {
                        pts[2]
                    };
                    let (b, c2) = (pts[1], tercero);
                    let d = Q64::de_entero(2) * (a[0] * (b[1] - c2[1]) + b[0] * (c2[1] - a[1]) + c2[0] * (a[1] - b[1]));
                    if d.abs() < E12 {
                        return None;
                    }
                    let s = |p: V2| p[0] * p[0] + p[1] * p[1];
                    let ux = (s(a) * (b[1] - c2[1]) + s(b) * (c2[1] - a[1]) + s(c2) * (a[1] - b[1])) / d;
                    let uy = (s(a) * (c2[0] - b[0]) + s(b) * (a[0] - c2[0]) + s(c2) * (b[0] - a[0])) / d;
                    let r = ((a[0] - ux) * (a[0] - ux) + (a[1] - uy) * (a[1] - uy)).raiz();
                    Geometria::Eje { p: pr.marco.punto([ux, uy], pr.w0), d: pr.marco.w, r }
                } else {
                    // Lado recto: normal hacia afuera del material.
                    let (b, e) = (a, ultimo);
                    let dir = unitario([e[0] - b[0], e[1] - b[1], CERO]);
                    let mut n2 = [dir[1], -dir[0]];
                    let medio = [(b[0] + e[0]) * Q64::MEDIO + n2[0] * E3, (b[1] + e[1]) * Q64::MEDIO + n2[1] * E3];
                    let afuera = !dentro(pol, medio[0], medio[1]);
                    if afuera == pr.corte {
                        n2 = [-n2[0], -n2[1]];
                    }
                    Geometria::Plano { p: pr.marco.punto(b, pr.w0), n: pr.marco.mundo_vec([n2[0], n2[1], CERO]) }
                }
            }
            _ => return None,
        };
        Some(match local {
            Geometria::Plano { p, n } => Geometria::Plano { p: marco.punto3(p), n: unitario(marco.mundo_vec(n)) },
            Geometria::Eje { p, d, r } => Geometria::Eje { p: marco.punto3(p), d: unitario(marco.mundo_vec(d)), r },
        })
    }

    /// Todas las caras de la pieza de un componente que se reconocen (para buscar).
    fn caras_de(&self, comp: usize, mut f: impl FnMut(RefCara, Geometria)) {
        let sol = &*self.piezas[comp];
        for i in 0..sol.n_prismas {
            let pr = &sol.prismas[i];
            let mut caras = [0u32; 70];
            let mut n = 0;
            caras[0] = 0;
            caras[1] = 1;
            n += 2;
            for k in 0..pr.n {
                let g = 2 + sol.grupos[pr.ini + k] as u32;
                if !caras[..n].contains(&g) && n < caras.len() {
                    caras[n] = g;
                    n += 1;
                }
            }
            for &c in &caras[..n] {
                let r = RefCara { comp: comp as u8, cara: ((i as u32 + 1) << 16) | c };
                if let Some(g) = self.geometria(r) {
                    f(r, g);
                }
            }
        }
    }

    /// La primera cara cilíndrica (agujero o perno) de un componente.
    pub fn cara_cilindrica(&self, comp: usize) -> Option<RefCara> {
        let mut hallada = None;
        self.caras_de(comp, |r, g| {
            if hallada.is_none() && matches!(g, Geometria::Eje { .. }) {
                hallada = Some(r);
            }
        });
        hallada
    }

    /// La cara plana de un componente cuya normal (en el mundo) es `n`.
    pub fn cara_plana(&self, comp: usize, n: V3) -> Option<RefCara> {
        let mut hallada = None;
        self.caras_de(comp, |r, g| {
            if let Geometria::Plano { n: m, .. } = g {
                if hallada.is_none() && punto(m, n) > Q64::de_fraccion(999, 1000) {
                    hallada = Some(r);
                }
            }
        });
        hallada
    }

    /// Agrega una relación entre dos caras y vuelve a resolver las posiciones.
    pub fn agregar_relacion(&mut self, tipo: TipoRelacion, valor: Q64, a: RefCara, b: RefCara) -> bool {
        if a.comp == b.comp {
            self.avisar("Las dos caras tienen que ser de componentes distintos.");
            return false;
        }
        let (ga, gb) = (self.geometria(a), self.geometria(b));
        let (Some(ga), Some(gb)) = (ga, gb) else {
            self.avisar("No se reconoce la geometría de esas caras.");
            return false;
        };
        let ok = match tipo {
            TipoRelacion::Concentrica => matches!((ga, gb), (Geometria::Eje { .. }, Geometria::Eje { .. })),
            _ => matches!((ga, gb), (Geometria::Plano { .. }, Geometria::Plano { .. })),
        };
        if !ok {
            self.avisar(if tipo == TipoRelacion::Concentrica { "Concéntrica va entre dos caras cilíndricas (agujeros, pernos)." } else { "Esa relación va entre dos caras planas." });
            return false;
        }
        if self.n_rel == MAX_RELACIONES {
            self.avisar("No entran más relaciones.");
            return false;
        }
        self.relaciones[self.n_rel] = Relacion { tipo, valor, a, b };
        self.n_rel += 1;
        self.caras_sel = [None; 2];
        self.aviso = TextoFijo::vacio();
        self.resolver();
        true
    }

    pub fn quitar_relacion(&mut self, i: usize) {
        if i < self.n_rel {
            self.relaciones.copy_within(i + 1..self.n_rel, i);
            self.n_rel -= 1;
            self.sel_rel = None;
            self.tocar();
        }
    }

    /// Cambia el marco de un componente (posición y giros desde los ejes).
    fn fijar_marco(&mut self, k: usize, m: Marco) {
        let grados = |a: Q64| a.mul_div(Q64::de_entero(180), Q64::PI);
        // R = Rz·Ry·Rx con columnas u, v, w.
        let ry = atan2(-m.u[2], (m.u[0] * m.u[0] + m.u[1] * m.u[1]).raiz());
        let rx = atan2(m.v[2], m.w[2]);
        let rz = atan2(m.u[1], m.u[0]);
        let c = &mut self.componentes[k];
        c.posicion = m.o;
        c.giro = [grados(rx), grados(ry), grados(rz)];
    }

    /// Resuelve las relaciones: el primer componente queda fijo; cada
    /// relación mueve al componente insertado después, en orden: concéntrica,
    /// coincidente o distancia, ángulo. Solo cambia la transformación.
    pub fn resolver(&mut self) {
        let mut orden = [0usize; MAX_RELACIONES];
        for (i, o) in orden.iter_mut().enumerate().take(self.n_rel) {
            *o = i;
        }
        let clave = |r: &Relacion| (r.a.comp.max(r.b.comp), r.tipo.orden());
        let rel = self.relaciones;
        // Inserción (estable: conserva el orden en que se agregaron).
        for a in 1..self.n_rel {
            let mut b = a;
            while b > 0 && clave(&rel[orden[b]]) < clave(&rel[orden[b - 1]]) {
                orden.swap(b, b - 1);
                b -= 1;
            }
        }
        // Eje de la concéntrica de cada componente (para girar los ángulos alrededor).
        let mut ejes: [Option<(V3, V3)>; MAX_COMPONENTES] = [None; MAX_COMPONENTES];
        for &i in &orden[..self.n_rel] {
            let r = rel[i];
            // Se mueve el de número más alto; el otro es la referencia.
            let (fija, movil) = if r.b.comp > r.a.comp { (r.a, r.b) } else { (r.b, r.a) };
            let k = movil.comp as usize;
            if k >= self.n {
                continue;
            }
            let (Some(gf), Some(gm)) = (self.geometria(fija), self.geometria(movil)) else { continue };
            let mut m = self.componentes[k].marco();
            match (r.tipo, gf, gm) {
                (TipoRelacion::Concentrica, Geometria::Eje { p: pf, d: df, .. }, Geometria::Eje { p: pm, d: dm, .. }) => {
                    // Ejes paralelos (con el sentido más cercano) y después en la misma recta.
                    let objetivo = if punto(dm, df) >= CERO { df } else { por(df, -UNO) };
                    let (eje, ang) = giro_entre(dm, objetivo);
                    girar_marco(&mut m, pm, eje, ang);
                    let v = menos(pm, pf);
                    let perp = menos(v, por(df, punto(v, df)));
                    m.o = menos(m.o, perp);
                    ejes[k] = Some((pf, df));
                }
                (TipoRelacion::Coincidente | TipoRelacion::Distancia, Geometria::Plano { p: pf, n: nf }, Geometria::Plano { p: pm, n: nm }) => {
                    // Caras enfrentadas o alineadas (la más cercana), después a la distancia.
                    let objetivo = if punto(nm, nf) <= CERO { por(nf, -UNO) } else { nf };
                    let (eje, ang) = giro_entre(nm, objetivo);
                    // Si ya hay un eje concéntrico, el giro no puede sacarlo de él.
                    if ejes[k].is_none() {
                        girar_marco(&mut m, pm, eje, ang);
                    }
                    let pm2 = if ejes[k].is_none() { pm } else { pm };
                    let d = if r.tipo == TipoRelacion::Distancia { r.valor } else { CERO };
                    let falta = punto(menos(pf, pm2), nf) + d;
                    let corrida = por(nf, falta);
                    // Con eje concéntrico, solo a lo largo del eje.
                    let corrida = match ejes[k] {
                        Some((_, de)) => por(de, punto(corrida, de) / punto(nf, de).abs().max(E9) * punto(nf, de).abs()),
                        None => corrida,
                    };
                    m.o = mas(m.o, corrida);
                }
                (TipoRelacion::Angulo, Geometria::Plano { n: nf, .. }, Geometria::Plano { n: nm, .. }) => {
                    let (c, k_eje) = match ejes[k] {
                        Some((p, d)) => (p, d),
                        None => (m.o, unitario(cruz(nf, nm))),
                    };
                    if largo(k_eje) < Q64::MEDIO {
                        continue;
                    }
                    // Ángulo actual entre las normales, visto a lo largo del eje.
                    let pf = unitario(menos(nf, por(k_eje, punto(nf, k_eje))));
                    let pm = unitario(menos(nm, por(k_eje, punto(nm, k_eje))));
                    let actual = atan2(punto(cruz(pf, pm), k_eje), punto(pf, pm));
                    let objetivo = r.valor.mul_div(Q64::PI, Q64::de_entero(180));
                    girar_marco(&mut m, c, k_eje, objetivo - actual);
                }
                _ => continue,
            }
            self.fijar_marco(k, m);
        }
        self.tocar();
        if self.elegido.is_some() {
            self.cargar_campos();
        }
    }

    fn cargar_campos(&mut self) {
        let Some(i) = self.elegido else { return };
        let c = self.componentes[i];
        for (k, v) in c.posicion.iter().chain(c.giro.iter()).enumerate() {
            let mut b = [0u8; 48];
            self.campos.poner(k as u8, v.escribir_corto(3, &mut b));
        }
        if self.campos.foco() != Some(VALOR) {
            self.campos.enfocar(None);
        }
    }

    /// Caja del conjunto en el mundo.
    pub fn caja(&self) -> Option<Caja3> {
        let mut caja = Caja3::VACIA;
        for (k, c) in self.componentes[..self.n].iter().enumerate() {
            let Some((lo, hi)) = self.piezas[k].caja() else { continue };
            let m = c.marco();
            for e in 0..8 {
                let p = m.punto3([if e & 1 == 0 { lo[0] } else { hi[0] }, if e & 2 == 0 { lo[1] } else { hi[1] }, if e & 4 == 0 { lo[2] } else { hi[2] }]);
                caja = caja.incluir(Punto3::new(p[0], p[1], p[2]));
            }
        }
        (!caja.es_vacia()).then_some(caja)
    }

    /// Masa, volumen y centro de masa del conjunto (con la densidad dada, g/mm³).
    pub fn propiedades(&self, densidad: Q64) -> Option<PropiedadesEnsamble> {
        let (mut v, mut c) = (CERO, [CERO; 3]);
        let mut n = 0;
        for (k, comp) in self.componentes[..self.n].iter().enumerate() {
            let Some(p) = self.piezas[k].propiedades() else { continue };
            let centro = comp.marco().punto3(p.centro);
            v += p.volumen;
            for e in 0..3 {
                c[e] += centro[e] * p.volumen;
            }
            n += 1;
        }
        (v > CERO).then(|| PropiedadesEnsamble { volumen: v, masa: v * densidad, centro: [c[0] / v, c[1] / v, c[2] / v], componentes: n })
    }

    /// Las propiedades en f64 (para las pruebas).
    #[cfg(test)]
    pub fn propiedades_f(&self, densidad: f64) -> Option<(f64, f64, [f64; 3], usize)> {
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        let d = Q64((densidad * 18_446_744_073_709_551_616.0) as i128);
        self.propiedades(d).map(|p| (f(p.volumen), f(p.masa), p.centro.map(f), p.componentes))
    }

    pub fn encuadrar(&mut self) {
        let caja = self.caja().unwrap_or(Caja3::new(Punto3::ORIGEN, Punto3::new(Q64::de_entero(100), Q64::de_entero(100), Q64::CERO)));
        let a = self.lienzo();
        if a.w < 50 || a.h < 50 {
            // La vista todavía no tiene tamaño: se encuadra al dibujarla.
            self.encuadre_pendiente = true;
            return;
        }
        self.camara.encuadrar(caja, a);
    }

    pub fn orientar(&mut self, f: fn(&mut Camara)) {
        f(&mut self.camara);
        self.encuadrar();
    }

    // ── Archivo ──────────────────────────────────────────────────────

    /// Escribe el `.ensamble`: una línea por componente.
    pub fn escribir(&self, mut salida: impl FnMut(&[u8])) {
        salida(b"# Ensamblaje de CAM: componente <x> <y> <z> <giro x> <giro y> <giro z> <r> <g> <b> <visible|oculto> <nombre>, y su archivo.\n");
        for c in &self.componentes[..self.n] {
            let mut t: TextoFijo<200> = TextoFijo::vacio();
            t.agregar("componente");
            for v in c.posicion.iter().chain(c.giro.iter()) {
                let mut b = [0u8; 48];
                let _ = write!(t, " {}", v.escribir_corto(4, &mut b));
            }
            let _ = write!(t, " {} {} {} {} {}\n", c.color[0], c.color[1], c.color[2], if c.oculto { "oculto" } else { "visible" }, c.nombre.como_str());
            salida(t.como_bytes());
            let mut r: TextoFijo<270> = TextoFijo::de("archivo ");
            r.agregar(c.ruta.como_str());
            r.agregar("\n");
            salida(r.como_bytes());
        }
        for r in &self.relaciones[..self.n_rel] {
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            let mut b = [0u8; 48];
            let _ = write!(t, "relacion {} {} {} {} {} {}\n", r.tipo.clave(), r.valor.escribir_corto(4, &mut b), r.a.comp, r.a.cara, r.b.comp, r.b.cara);
            salida(t.como_bytes());
        }
    }

    /// Lee las relaciones de un `.ensamble` (después de cargar los componentes) y resuelve.
    pub fn leer_relaciones(&mut self, texto: &[u8]) {
        let Ok(t) = core::str::from_utf8(texto) else { return };
        self.n_rel = 0;
        for l in t.lines() {
            let Some(resto) = l.trim().strip_prefix("relacion ") else { continue };
            let mut p = resto.split_whitespace();
            let tipo = match p.next() {
                Some(c) => TipoRelacion::TODAS.iter().copied().find(|t| t.clave() == c),
                None => None,
            };
            let valor = p.next().and_then(|x| Q64::leer(x.as_bytes()));
            let mut n = || p.next().and_then(|x| x.parse::<u32>().ok());
            let (ac, af, bc, bf) = (n(), n(), n(), n());
            if let (Some(tipo), Some(valor), Some(ac), Some(af), Some(bc), Some(bf)) = (tipo, valor, ac, af, bc, bf) {
                if self.n_rel < MAX_RELACIONES && (ac as usize) < self.n && (bc as usize) < self.n {
                    self.relaciones[self.n_rel] = Relacion { tipo, valor, a: RefCara { comp: ac as u8, cara: af }, b: RefCara { comp: bc as u8, cara: bf } };
                    self.n_rel += 1;
                }
            }
        }
        self.resolver();
        self.modificado = false;
    }

    /// Lee un `.ensamble`: `f(componente)` por cada uno (la pieza la carga quien llama).
    pub fn leer(texto: &[u8], mut f: impl FnMut(Componente)) -> Result<(), u32> {
        let t = core::str::from_utf8(texto).map_err(|_| 0u32)?;
        let mut actual: Option<Componente> = None;
        for (i, l) in t.lines().enumerate() {
            let l = l.trim();
            let error = (i + 1) as u32;
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if let Some(resto) = l.strip_prefix("componente ") {
                if let Some(c) = actual.take() {
                    f(c);
                }
                let mut p = resto.splitn(11, ' ');
                let mut c = Componente::nuevo("", "");
                for k in 0..6 {
                    let v = p.next().and_then(|x| Q64::leer(x.as_bytes())).ok_or(error)?;
                    if k < 3 { c.posicion[k] = v } else { c.giro[k - 3] = v }
                }
                for k in 0..3 {
                    c.color[k] = p.next().and_then(|x| x.parse().ok()).ok_or(error)?;
                }
                c.oculto = match p.next() {
                    Some("oculto") => true,
                    Some("visible") => false,
                    _ => return Err(error),
                };
                c.nombre = TextoFijo::de(p.next().unwrap_or(""));
                actual = Some(c);
            } else if let Some(ruta) = l.strip_prefix("archivo ") {
                let c = actual.as_mut().ok_or(error)?;
                c.ruta = TextoFijo::de(ruta);
            } else if l.starts_with("relacion ") {
                // Las relaciones se leen después (con `leer_relaciones`).
            } else {
                return Err(error);
            }
        }
        if let Some(c) = actual.take() {
            f(c);
        }
        Ok(())
    }

    // ── Vista ────────────────────────────────────────────────────────

    pub fn lienzo(&self) -> Rect {
        Rect::new(self.area.x + ANCHO_PANEL as i32, self.area.y, self.area.w.saturating_sub(ANCHO_PANEL), self.area.h)
    }

    fn preparar(&mut self) {
        let a = self.lienzo();
        let n = a.w as usize * a.h as usize;
        if n == 0 || self.capa.len() < n || self.caras.len() < n {
            return;
        }
        let paso = if self.orbita.is_some() { 3u64 } else { 1 };
        let c = self.camara;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        // Los números de la cámara, con sus 128 bits (con `as u64` se perdería la parte entera).
        let q = |v: Q64| [v.0 as u64, (v.0 >> 64) as u64];
        let [ox, ox2] = q(c.objetivo.x);
        let [oy, oy2] = q(c.objetivo.y);
        let [oz, oz2] = q(c.objetivo.z);
        let [es, es2] = q(c.escala);
        let [qw, qw2] = q(c.orientacion.w);
        let [qx, qx2] = q(c.orientacion.x);
        let [qy, qy2] = q(c.orientacion.y);
        let [qz, qz2] = q(c.orientacion.z);
        for v in [ox, ox2, oy, oy2, oz, oz2, es, es2, qw, qw2, qx, qx2, qy, qy2, qz, qz2, ((a.w as u64) << 32) | a.h as u64, ((a.x as u64) << 32) ^ a.y as u64, paso, self.version] {
            for b in v.to_le_bytes() {
                h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
            }
        }
        if h == self.clave && self.area3d == a {
            return;
        }
        for (k, comp) in self.componentes[..self.n].iter().enumerate() {
            if !comp.oculto {
                self.piezas[k].cargar_vista(render3d::direccion_rayos(&self.camara, Some(comp.marco())));
            }
        }
        let mut trazadores: [Option<render3d::Trazador>; MAX_COMPONENTES] = Default::default();
        for (k, comp) in self.componentes[..self.n].iter().enumerate() {
            if !comp.oculto {
                trazadores[k] = Some(render3d::Trazador::colocado(&*self.piezas[k], &self.camara, a, [255, 255, 255], Some(comp.marco())));
            }
        }
        render3d::trazar_area_varios(&trazadores, a, paso as usize, self.capa, self.caras);
        self.clave = h;
        self.area3d = a;
    }

    /// Cara bajo el punto de pantalla.
    pub fn cara_en(&self, p: Point2D) -> Option<RefCara> {
        let a = self.area3d;
        if !a.contains(p) {
            return None;
        }
        let cara = *self.caras.get((p.y - a.y) as usize * a.w as usize + (p.x - a.x) as usize)?;
        (cara != 0).then_some(RefCara { comp: crate::masa::cuerpo_de_cara(cara) as u8, cara: crate::masa::sin_cuerpo(cara) })
    }

    /// Las caras elegidas para una relación.
    pub fn caras_elegidas(&self) -> [Option<RefCara>; 2] {
        self.caras_sel
    }

    /// Componente bajo el punto de pantalla.
    fn componente_en(&self, p: Point2D) -> Option<usize> {
        let a = self.area3d;
        if !a.contains(p) {
            return None;
        }
        let cara = *self.caras.get((p.y - a.y) as usize * a.w as usize + (p.x - a.x) as usize)?;
        (cara != 0).then_some(crate::masa::cuerpo_de_cara(cara))
    }

    // ── Panel ────────────────────────────────────────────────────────

    fn rect_solapa(&self, s: Solapa) -> Rect {
        let a = self.area;
        match s {
            Solapa::Componentes => Rect::new(a.x + 6, a.y + 4, 116, 26),
            Solapa::Relaciones => Rect::new(a.x + 124, a.y + 4, 110, 26),
        }
    }

    fn rect_relacion(&self, i: usize) -> Rect {
        Rect::new(self.area.x + 6, self.area.y + 36 + i as i32 * 22, ANCHO_PANEL - 12, 22)
    }

    fn y_editor(&self) -> i32 {
        self.area.y + 36 + 10 * 22 + 14
    }

    fn rect_tipo(&self, t: TipoRelacion) -> Rect {
        let k = TipoRelacion::TODAS.iter().position(|x| *x == t).unwrap_or(0) as i32;
        let w = (ANCHO_PANEL as i32 - 26) / 2;
        Rect::new(self.area.x + 10 + (k % 2) * (w + 6), self.y_editor() + 44 + (k / 2) * 32, w as u32, 28)
    }

    fn rect_valor(&self) -> Rect {
        Rect::new(self.area.x + 110, self.y_editor() + 44 + 2 * 32 + 6, ANCHO_PANEL - 120, 28)
    }

    fn rect_agregar(&self) -> Rect {
        Rect::new(self.area.x + 10, self.y_editor() + 44 + 3 * 32 + 12, ANCHO_PANEL - 20, 30)
    }

    fn rect_fila(&self, i: usize) -> Rect {
        Rect::new(self.area.x + 6, self.area.y + 36 + i as i32 * ALTO_FILA, ANCHO_PANEL - 12, ALTO_FILA as u32)
    }

    fn y_propiedades(&self) -> i32 {
        self.area.y + 36 + MAX_COMPONENTES as i32 * ALTO_FILA + 16
    }

    fn rect_campo(&self, k: usize) -> Rect {
        let y = self.y_propiedades() + 26 + k as i32 * 34;
        Rect::new(self.area.x + 110, y, ANCHO_PANEL - 120, 28)
    }

    fn rect_boton(&self, z: Zona) -> Rect {
        let y = self.y_propiedades() + 26 + 6 * 34 + 6;
        let w = (ANCHO_PANEL as i32 - 32) / 3;
        let k = match z {
            Zona::Color => 0,
            Zona::Ocultar => 1,
            _ => 2,
        };
        Rect::new(self.area.x + 10 + k * (w + 6), y, w as u32, 28)
    }

    fn zona_en(&self, p: Point2D) -> Option<Zona> {
        for s in [Solapa::Componentes, Solapa::Relaciones] {
            if self.rect_solapa(s).contains(p) {
                return Some(Zona::Solapa(s));
            }
        }
        if self.solapa == Solapa::Relaciones {
            for i in 0..self.n_rel.min(10) {
                if self.rect_relacion(i).contains(p) {
                    return Some(Zona::Relacion(i));
                }
            }
            if self.caras_sel[1].is_none() {
                return None;
            }
            if let Some(t) = TipoRelacion::TODAS.iter().copied().find(|&t| self.rect_tipo(t).contains(p)) {
                return Some(Zona::Tipo(t));
            }
            if self.rect_valor().contains(p) {
                return Some(Zona::Valor);
            }
            return self.rect_agregar().contains(p).then_some(Zona::Agregar);
        }
        for i in 0..self.n {
            if self.rect_fila(i).contains(p) {
                return Some(Zona::Fila(i));
            }
        }
        self.elegido?;
        for k in 0..6 {
            if self.rect_campo(k).contains(p) {
                return Some(Zona::Campo(k));
            }
        }
        [Zona::Color, Zona::Ocultar, Zona::Quitar].into_iter().find(|&z| self.rect_boton(z).contains(p))
    }

    /// Aplica los seis campos al componente elegido.
    fn aplicar_campos(&mut self) {
        let Some(i) = self.elegido else { return };
        let mut v = [Q64::CERO; 6];
        for k in 0..6 {
            let t: TextoFijo<32> = TextoFijo::de(self.campos.campo(k as u8).texto().trim());
            let t = t.como_str().replace_coma();
            match Q64::leer(t.como_bytes()) {
                Some(x) => v[k] = x,
                None => {
                    let mut a: TextoFijo<80> = TextoFijo::vacio();
                    let _ = write!(a, "\"{}\" no es un número válido.", ETIQUETAS_CAMPOS[k]);
                    self.avisar(a.como_str());
                    return;
                }
            }
        }
        self.aviso = TextoFijo::vacio();
        self.colocar(i, [v[0], v[1], v[2]], [v[3], v[4], v[5]]);
    }

    /// Agrega la relación del editor con las dos caras elegidas.
    pub fn agregar_relacion_elegida(&mut self) -> bool {
        let (Some(a), Some(b)) = (self.caras_sel[0], self.caras_sel[1]) else {
            self.avisar("Elegí dos caras de componentes distintos (clic y Mayús+clic).");
            return false;
        };
        let valor = match self.tipo_rel {
            TipoRelacion::Distancia | TipoRelacion::Angulo => {
                let t: TextoFijo<32> = TextoFijo::de(self.campos.campo(VALOR).texto().trim());
                match Q64::leer(t.como_str().replace_coma().como_bytes()) {
                    Some(v) => v,
                    None => {
                        self.avisar("Escribí el valor (mm o grados).");
                        return false;
                    }
                }
            }
            _ => Q64::CERO,
        };
        self.agregar_relacion(self.tipo_rel, valor, a, b)
    }

    /// Elige el tipo de relación del editor.
    pub fn fijar_tipo_relacion(&mut self, t: TipoRelacion) {
        self.tipo_rel = t;
        if matches!(t, TipoRelacion::Distancia | TipoRelacion::Angulo) {
            self.campos.enfocar(Some(VALOR));
        } else if self.campos.foco() == Some(VALOR) {
            self.campos.enfocar(None);
        }
    }

    fn clic_panel(&mut self, z: Zona) {
        match z {
            Zona::Solapa(s) => self.solapa = s,
            Zona::Relacion(i) => self.sel_rel = if self.sel_rel == Some(i) { None } else { Some(i) },
            Zona::Tipo(t) => self.fijar_tipo_relacion(t),
            Zona::Valor => self.campos.enfocar(Some(VALOR)),
            Zona::Agregar => {
                self.agregar_relacion_elegida();
            }
            Zona::Fila(i) => {
                self.elegido = Some(i);
                self.cargar_campos();
            }
            Zona::Campo(k) => self.campos.enfocar(Some(k as u8)),
            Zona::Color => {
                if let Some(i) = self.elegido {
                    let c = &mut self.componentes[i];
                    let colores = crate::diseno::COLORES;
                    let k = colores.iter().position(|x| *x == c.color).map_or(0, |k| (k + 1) % colores.len());
                    c.color = colores[k];
                    // Solo la apariencia: no se retraza.
                    self.modificado = true;
                }
            }
            Zona::Ocultar => {
                if let Some(i) = self.elegido {
                    self.componentes[i].oculto = !self.componentes[i].oculto;
                    self.tocar();
                }
            }
            Zona::Quitar => {
                if let Some(i) = self.elegido {
                    self.quitar(i);
                }
            }
        }
    }

    /// Indicación para la barra de estado.
    pub fn indicacion(&self) -> &str {
        if !self.aviso.esta_vacio() {
            return self.aviso.como_str();
        }
        if self.n == 0 {
            "Ensamblaje vacío: Insertar componente (una pieza .croquis) o Insertar la pieza actual."
        } else if self.elegido.is_some() {
            "Escribí la posición y los giros del componente; Enter los aplica. Clic elige otro; arrastrar orbita."
        } else {
            "Clic en un componente (o en la lista) para elegirlo; arrastrar orbita, Mayús+arrastrar desplaza, rueda acerca."
        }
    }

    // ── Eventos ──────────────────────────────────────────────────────

    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        self.area = area;
        match *ev {
            Evento::TeclaPresionada(k) => {
                self.teclado.registrar(k, true);
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                return false;
            }
            _ => {}
        }
        let lienzo = self.lienzo();
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                self.hover = self.zona_en(p);
                if let Some(d) = self.pulsado {
                    if (p.x - d.x).abs() > 4 || (p.y - d.y).abs() > 4 {
                        self.pulsado = None;
                        self.orbita = Some((d, self.teclado.mayus));
                    }
                }
                if let Some((desde, desplazar)) = self.orbita {
                    let (dx, dy) = (p.x - desde.x, p.y - desde.y);
                    if desplazar { self.camara.desplazar(dx, dy) } else { self.camara.orbitar(dx, dy) }
                    self.orbita = Some((p, desplazar));
                }
                true
            }
            Evento::MouseClick(p) => {
                if let Some(z) = self.zona_en(p) {
                    self.clic_panel(z);
                    return true;
                }
                if lienzo.contains(p) {
                    self.pulsado = Some(p);
                    return true;
                }
                false
            }
            Evento::MouseSuelto(p) => {
                if self.pulsado.take().is_some() {
                    self.elegido = self.componente_en(p);
                    self.cargar_campos();
                    // La cara: con Mayús es la segunda (para una relación).
                    let cara = self.cara_en(p);
                    if self.teclado.mayus && self.caras_sel[0].is_some() {
                        self.caras_sel[1] = cara.filter(|c| Some(c.comp) != self.caras_sel[0].map(|x| x.comp));
                        if self.caras_sel[1].is_some() {
                            self.solapa = Solapa::Relaciones;
                        }
                    } else {
                        self.caras_sel = [cara, None];
                    }
                }
                self.orbita = None;
                true
            }
            Evento::Rueda(d) if lienzo.contains(self.raton) => {
                self.camara.zoom(d, self.raton, lienzo);
                true
            }
            Evento::TeclaPresionada(k) => {
                let t = self.teclado;
                if self.campos.foco() == Some(VALOR) {
                    match k {
                        codigo::ENTER | codigo::KP_ENTER => {
                            self.agregar_relacion_elegida();
                        }
                        codigo::ESC => self.campos.enfocar(None),
                        _ => {
                            self.campos.tecla(VALOR, k, &t);
                        }
                    }
                    return true;
                }
                if let Some(f) = self.campos.foco() {
                    match k {
                        codigo::ENTER | codigo::KP_ENTER => self.aplicar_campos(),
                        codigo::TAB => {
                            self.campos.enfocar(Some((f + 1) % 6));
                            self.aplicar_campos();
                        }
                        codigo::ESC => self.cargar_campos(),
                        _ => {
                            self.campos.tecla(f, k, &t);
                        }
                    }
                    return true;
                }
                match k {
                    codigo::SUPRIMIR => {
                        if let (Solapa::Relaciones, Some(i)) = (self.solapa, self.sel_rel) {
                            self.quitar_relacion(i);
                        } else if let Some(i) = self.elegido {
                            self.quitar(i);
                        }
                        true
                    }
                    codigo::ESC => {
                        self.elegido = None;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// ¿Hay un campo escribiéndose? (la app no usa las teclas como atajos)
    pub fn escribiendo(&self) -> bool {
        self.campos.foco().is_some()
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = area;
        if self.encuadre_pendiente {
            self.encuadre_pendiente = false;
            self.encuadrar();
        }
        let l = self.lienzo();
        s.fill_rect(l, p.vista);
        self.preparar();
        self.componer(s, p);
        self.dibujar_triedro(s, p, l);
        self.dibujar_panel(s, p);
    }

    fn componer(&self, s: &Surface, p: &Paleta) {
        let a = self.area3d;
        let (w, h) = (a.w as usize, a.h as usize);
        if w == 0 || self.caras.len() < w * h {
            return;
        }
        let arista = if p.oscura { Rgb::new(16, 20, 28) } else { Rgb::new(30, 34, 44) };
        let sel = Rgb::new(255, 160, 40);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let cara = self.caras[i];
                let der = if x + 1 < w { self.caras[i + 1] } else { cara };
                let aba = if y + 1 < h { self.caras[i + w] } else { cara };
                let (px, py) = (a.x + x as i32, a.y + y as i32);
                if der != cara || aba != cara {
                    s.set_pixel(px, py, arista);
                    continue;
                }
                if cara == 0 {
                    continue;
                }
                let k = crate::masa::cuerpo_de_cara(cara);
                let luz = self.capa[i] & 0xFF;
                let base = self.componentes[k.min(MAX_COMPONENTES - 1)].color;
                let c = Rgb::new((base[0] as u32 * luz / 255) as u8, (base[1] as u32 * luz / 255) as u8, (base[2] as u32 * luz / 255) as u8);
                s.set_pixel(px, py, c);
                let esta = RefCara { comp: k as u8, cara: crate::masa::sin_cuerpo(cara) };
                if self.caras_sel.iter().any(|c| *c == Some(esta)) {
                    s.blend_pixel(px, py, Rgb::new(90, 170, 255), 150);
                } else if self.elegido == Some(k) {
                    s.blend_pixel(px, py, sel, 90);
                }
            }
        }
    }

    fn dibujar_triedro(&self, s: &Surface, p: &Paleta, l: Rect) {
        let (bx, by) = (l.x + 44, l.bottom() as i32 - 58);
        let (r, u, _) = self.camara.ejes();
        let ejes = [(Punto3::new(Q64::UNO, Q64::CERO, Q64::CERO), Rgb::new(230, 85, 75), "X"), (Punto3::new(Q64::CERO, Q64::UNO, Q64::CERO), Rgb::new(100, 195, 100), "Y"), (Punto3::new(Q64::CERO, Q64::CERO, Q64::UNO), Rgb::new(95, 145, 240), "Z")];
        for (e, color, letra) in ejes {
            let dx = ((e.x * r.x + e.y * r.y + e.z * r.z) * Q64::de_entero(30)).redondear() as i32;
            let dy = ((e.x * u.x + e.y * u.y + e.z * u.z) * Q64::de_entero(30)).redondear() as i32;
            s.draw_line(bx, by, bx + dx, by - dy, color);
            dibujar_texto_con(s, bx + dx * 4 / 3 - 4, by - dy * 4 / 3 - 8, letra, &Fuente::PEQUENA, color);
        }
        dibujar_texto_con(s, l.x + 14, l.bottom() as i32 - 24, "*Ensamblaje", &Fuente::PEQUENA, p.texto_tenue);
    }

    fn dibujar_panel(&self, s: &Surface, p: &Paleta) {
        let a = self.area;
        let panel = Rect::new(a.x, a.y, ANCHO_PANEL, a.h);
        s.fill_rect(panel, p.fondo);
        s.fill_rect(Rect::new(panel.right() as i32 - 1, a.y, 1, a.h), p.borde());
        s.fill_rect(Rect::new(a.x, a.y, ANCHO_PANEL - 1, 30), p.cabecera);
        for (sol, nombre, n) in [(Solapa::Componentes, "Componentes", self.n), (Solapa::Relaciones, "Relaciones", self.n_rel)] {
            let r = self.rect_solapa(sol);
            let activa = self.solapa == sol;
            if activa {
                s.fill_rect(r, p.fondo);
                s.fill_rect(Rect::new(r.x, r.y, r.w, 2), p.acento);
            } else if self.hover == Some(Zona::Solapa(sol)) {
                s.fill_rect(r, p.control_hover());
            }
            let mut t: TextoFijo<40> = TextoFijo::vacio();
            let _ = write!(t, "{} ({})", nombre, n);
            let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 5, t.como_str(), &Fuente::PEQUENA, if activa { p.texto } else { p.texto_tenue });
        }
        if self.solapa == Solapa::Relaciones {
            self.dibujar_relaciones(s, p);
            return;
        }
        for (i, c) in self.componentes[..self.n].iter().enumerate() {
            let r = self.rect_fila(i);
            if self.elegido == Some(i) {
                s.fill_rounded_rect(r, 4, mezclar(p.acento, p.fondo, 60));
            } else if self.hover == Some(Zona::Fila(i)) {
                s.fill_rounded_rect(r, 4, p.control_hover());
            }
            crate::iconos::CUERPO.dibujar(s, r.x + 12, r.centro().y, 16, p.texto, p.acento);
            dibujar_texto_con(s, r.x + 26, r.y + 4, c.nombre.como_str(), &Fuente::PEQUENA, if c.oculto { p.texto_tenue } else { p.texto });
            s.fill_rounded_rect(Rect::new(r.right() as i32 - 18, r.y + 6, 12, 12), 3, Rgb::new(c.color[0], c.color[1], c.color[2]));
        }
        let Some(i) = self.elegido else { return };
        let y = self.y_propiedades();
        let mut t: TextoFijo<64> = TextoFijo::vacio();
        let _ = write!(t, "Colocación de {}", self.componentes[i].nombre.como_str());
        dibujar_texto_con(s, a.x + 10, y, t.como_str(), &Fuente::NEGRITA, p.texto_tenue);
        for k in 0..6 {
            let r = self.rect_campo(k);
            dibujar_texto_con(s, a.x + 10, r.y + 6, ETIQUETAS_CAMPOS[k], &Fuente::PEQUENA, p.texto_tenue);
            self.campos.dibujar_en(s, p, k as u8, r, "");
        }
        for (z, texto) in [(Zona::Color, "Color"), (Zona::Ocultar, if self.componentes[i].oculto { "Mostrar" } else { "Ocultar" }), (Zona::Quitar, "Quitar")] {
            let r = self.rect_boton(z);
            s.fill_rounded_rect(r, 6, if self.hover == Some(z) { p.control_hover() } else { p.control() });
            let w = ancho_texto_con(texto, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 6, texto, &Fuente::PEQUENA, if z == Zona::Quitar { p.destructivo } else { p.texto });
        }
    }
}

impl Ensamble<'_> {
    fn dibujar_relaciones(&self, s: &Surface, p: &Paleta) {
        let a = self.area;
        if self.n_rel == 0 {
            dibujar_texto_con(s, a.x + 10, a.y + 42, "Sin relaciones.", &Fuente::PEQUENA, p.texto_tenue);
        }
        for (i, r) in self.relaciones[..self.n_rel.min(10)].iter().enumerate() {
            let fila = self.rect_relacion(i);
            if self.sel_rel == Some(i) {
                s.fill_rounded_rect(fila, 4, mezclar(p.acento, p.fondo, 60));
            } else if self.hover == Some(Zona::Relacion(i)) {
                s.fill_rounded_rect(fila, 4, p.control_hover());
            }
            let mut t: TextoFijo<96> = TextoFijo::vacio();
            let nombre = |c: u8| self.componentes[(c as usize).min(MAX_COMPONENTES - 1)].nombre;
            let _ = write!(t, "{}  {} – {}", r.tipo.nombre(), nombre(r.a.comp).como_str(), nombre(r.b.comp).como_str());
            if matches!(r.tipo, TipoRelacion::Distancia | TipoRelacion::Angulo) {
                let mut b = [0u8; 48];
                let _ = write!(t, "  {}{}", r.valor.escribir_corto(2, &mut b), if r.tipo == TipoRelacion::Angulo { "°" } else { " mm" });
            }
            dibujar_texto_con(s, fila.x + 6, fila.y + 3, t.como_str(), &Fuente::PEQUENA, p.texto);
        }
        let y = self.y_editor();
        s.fill_rect(Rect::new(a.x + 10, y - 6, ANCHO_PANEL - 20, 1), p.borde());
        dibujar_texto_con(s, a.x + 10, y, "Relación nueva", &Fuente::NEGRITA, p.texto_tenue);
        let estado = match self.caras_sel {
            [None, _] => "Clic en una cara de un componente.",
            [Some(_), None] => "Mayús+clic en una cara de otro componente.",
            _ => "Elegí el tipo y Agregar.",
        };
        dibujar_texto_con(s, a.x + 10, y + 20, estado, &Fuente::PEQUENA, p.texto_tenue);
        if self.caras_sel[1].is_none() {
            return;
        }
        for t in TipoRelacion::TODAS {
            let r = self.rect_tipo(t);
            let activo = self.tipo_rel == t;
            s.fill_rounded_rect(r, 6, if activo { p.acento } else if self.hover == Some(Zona::Tipo(t)) { p.control_hover() } else { p.control() });
            let w = ancho_texto_con(t.nombre(), &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 6, t.nombre(), &Fuente::PEQUENA, if activo { p.sobre_acento } else { p.texto });
        }
        if matches!(self.tipo_rel, TipoRelacion::Distancia | TipoRelacion::Angulo) {
            let r = self.rect_valor();
            dibujar_texto_con(s, a.x + 10, r.y + 6, if self.tipo_rel == TipoRelacion::Angulo { "Ángulo (°)" } else { "Distancia (mm)" }, &Fuente::PEQUENA, p.texto_tenue);
            self.campos.dibujar_en(s, p, VALOR, r, "");
        }
        let r = self.rect_agregar();
        s.fill_rounded_rect(r, 6, if self.hover == Some(Zona::Agregar) { p.control_hover() } else { p.control() });
        let w = ancho_texto_con("Agregar relación", &Fuente::PEQUENA) as i32;
        dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 7, "Agregar relación", &Fuente::PEQUENA, p.texto);
    }
}

/// ¿(x, y) está dentro del polígono? (par-impar)
fn dentro(pol: &[V2], x: Q64, y: Q64) -> bool {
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

/// Coma decimal → punto.
trait ComaDecimal {
    fn replace_coma(&self) -> TextoFijo<32>;
}

impl ComaDecimal for str {
    fn replace_coma(&self) -> TextoFijo<32> {
        let mut t: TextoFijo<32> = TextoFijo::vacio();
        for ch in self.chars() {
            let mut b = [0u8; 4];
            t.agregar(if ch == ',' { "." } else { ch.encode_utf8(&mut b) });
        }
        t
    }
}
