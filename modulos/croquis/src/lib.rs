//! Croquis 2D paramétrico: puntos, líneas, círculos y arcos unidos por
//! restricciones geométricas (horizontal, paralelo, tangente, simetría…) y
//! cotas que mueven la geometría. Todo en Q64.64, sin asignación dinámica y
//! con capacidad fija.
//!
//! - Los extremos compartidos son el **mismo punto** (coincidencia = fusión).
//! - Un arco va de `a` a `b` en sentido antihorario alrededor de `c`; la
//!   igualdad de radios |a−c| = |b−c| la impone el resolutor.
//! - `Resolutor` (en [`solver`]) ajusta los puntos para cumplir todo y dice qué
//!   quedó totalmente definido y cuántos grados de libertad quedan.
//!
//! Las estructuras grandes (`Croquis`, `Resolutor`) son válidas con todos los
//! bytes en cero: se crean en memoria del llamante con [`en_memoria`].

#![no_std]

pub mod archivo;
pub mod codigo_g;
pub mod codigo_w;
pub mod cubo;
pub mod derivadas;
pub mod oblicuo;
pub mod dxf;
pub mod edicion;
pub mod extrusion;
pub mod restriccion;
pub mod solver;
pub mod tallado;
pub mod transformar;

pub use restriccion::Tipo;
pub use solver::{Resolutor, Resultado};

use motor::q64::{Ancho, Punto2, Q64};

pub const MAX_PUNTOS: usize = 4096;
pub const MAX_ENTIDADES: usize = 2048;
pub const MAX_RESTRICCIONES: usize = 4096;
pub const MAX_CAPAS: usize = 16;
pub const LARGO_NOMBRE: usize = 24;
pub const MAX_TEXTOS: usize = 128;
/// Bytes UTF-8 por texto.
pub const LARGO_TEXTO: usize = 80;

/// Marca de tipos cuyo patrón de bytes todo en cero es un valor válido.
///
/// # Safety
/// Solo para tipos compuestos de enteros, `bool`, y enums `#[repr(u8)]` cuyo
/// discriminante 0 existe.
pub unsafe trait CeroValido: Sized {}

/// Usa `buf` (alineado y de tamaño suficiente) como un `T` en cero.
pub fn en_memoria<T: CeroValido>(buf: &mut [u8]) -> Option<&mut T> {
    let p = buf.as_mut_ptr();
    if buf.len() < core::mem::size_of::<T>() || (p as usize) % core::mem::align_of::<T>() != 0 {
        return None;
    }
    buf[..core::mem::size_of::<T>()].fill(0);
    // SAFETY: tamaño y alineación comprobados; el cero es válido para T.
    Some(unsafe { &mut *(p as *mut T) })
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Punto {
    pub p: Punto2,
    pub vivo: bool,
    /// Anclado (restricción «fijo»): el resolutor no lo mueve.
    pub fijo: bool,
    /// Calculado por el análisis: su posición no puede cambiar sin violar algo.
    pub definido: bool,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Forma {
    Nada,
    Linea { a: u16, b: u16 },
    Circulo { c: u16, r: Q64 },
    /// De `a` a `b` en sentido antihorario.
    Arco { c: u16, a: u16, b: u16 },
    Punto { p: u16 },
    /// Texto para grabar: empieza en `p` (sobre la línea base); el contenido,
    /// la altura y el ángulo están en `Croquis::textos[k]`.
    Texto { p: u16, k: u16 },
}

/// Contenido de un texto del croquis.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Texto {
    bytes: [u8; LARGO_TEXTO],
    largo: u8,
    /// Alto de las mayúsculas (mm).
    pub altura: Q64,
    /// Giro alrededor del punto de inicio (radianes, antihorario).
    pub angulo: Q64,
}

impl Texto {
    /// Texto suelto (para vistas previas); en el croquis va con `agregar_texto`.
    pub fn nuevo(contenido: &str, altura: Q64) -> Texto {
        let mut t = Texto { bytes: [0; LARGO_TEXTO], largo: 0, altura: altura.abs(), angulo: Q64::CERO };
        t.fijar(contenido);
        t
    }

    pub fn como_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.largo as usize]).unwrap_or("")
    }

    /// Cambia el contenido (se corta en un límite de carácter si no entra).
    pub fn fijar(&mut self, t: &str) {
        let mut n = t.len().min(LARGO_TEXTO);
        while !t.is_char_boundary(n) {
            n -= 1;
        }
        self.bytes[..n].copy_from_slice(&t.as_bytes()[..n]);
        self.largo = n as u8;
    }
}

/// Unidades de la fuente por alto de mayúscula (de y = 5 a la base y = 25).
const UNIDADES_MAYUSCULA: i64 = 20;
/// Espacio extra entre letras al grabar (1/16 de unidad).
const ESPACIADO_GRABADO: i32 = 13;

/// Recorre los trazos del texto `t` que empieza en `p`.
pub fn trazos_texto(p: Punto2, t: &Texto, mut f: impl FnMut(Trazo)) {
    let escala = t.altura.dividir(Q64::de_entero(UNIDADES_MAYUSCULA * 16)).unwrap_or(Q64::CERO);
    let (sen, cos) = t.angulo.sin_cos();
    let mut pluma: i32 = 0;
    for ch in t.como_str().chars() {
        let base = pluma;
        let llevar = |u: i32, v: i32| -> Punto2 {
            let lx = Q64::de_entero((base + u) as i64).mul(escala);
            let ly = Q64::de_entero((25 * 16 - v) as i64).mul(escala);
            Punto2::new(p.x + lx.mul(cos) - ly.mul(sen), p.y + lx.mul(sen) + ly.mul(cos))
        };
        // Los puntos (de la i, la ñ, los dos puntos…) se juntan y van después.
        let mut puntos = [(0i32, 0i32, 0i32); 8];
        let mut n = 0;
        let avance = fuente::trazos_caracter(
            ch,
            |x0, y0, x1, y1| {
                let (a, b) = (llevar(x0, y0), llevar(x1, y1));
                if a != b {
                    f(Trazo::Linea { a, b });
                }
            },
            |x, y, r| {
                if n < puntos.len() {
                    puntos[n] = (x, y, r);
                    n += 1;
                }
            },
        );
        for &(x, y, r) in &puntos[..n] {
            let r = Q64::de_entero(r as i64).mul(escala).max(Q64::de_fraccion(1, 20));
            f(Trazo::Arco { c: llevar(x, y), r, ang: Q64::CERO, barrido: Q64::TAU });
        }
        pluma += avance + ESPACIADO_GRABADO;
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Entidad {
    pub forma: Forma,
    pub capa: u8,
    /// Geometría auxiliar: se dibuja punteada y no se mecaniza.
    pub construccion: bool,
    /// Calculado: el radio del círculo quedó definido.
    pub radio_definido: bool,
}

impl Entidad {
    pub fn viva(&self) -> bool {
        self.forma != Forma::Nada
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Restriccion {
    pub tipo: Tipo,
    /// Posición del texto de la cota (en coordenadas del croquis).
    pub pos: Punto2,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Sin analizar todavía.
    Nuevo,
    /// Totalmente definido.
    Definido,
    /// Quedan grados de libertad.
    Subdefinido,
    /// Las restricciones no se pueden cumplir a la vez.
    Conflicto,
}

/// Figura para mecanizar o exportar (sin la geometría de construcción).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Trazo {
    Linea { a: Punto2, b: Punto2 },
    /// Barrido positivo (antihorario); un círculo tiene barrido 2π.
    Arco { c: Punto2, r: Q64, ang: Q64, barrido: Q64 },
    Punto(Punto2),
}

pub struct Croquis {
    pub puntos: [Punto; MAX_PUNTOS],
    pub n_puntos: usize,
    pub entidades: [Entidad; MAX_ENTIDADES],
    pub n_entidades: usize,
    pub restricciones: [Restriccion; MAX_RESTRICCIONES],
    pub n_restricciones: usize,
    pub textos: [Texto; MAX_TEXTOS],
    /// Extrusiones 2,5D de contornos cerrados.
    pub extrusiones: [extrusion::Extrusion; extrusion::MAX_EXTRUSIONES],
    pub n_extrusiones: usize,
    /// Relieves (tallado de superficies) de contornos cerrados, en el orden de la mezcla.
    pub relieves: [tallado::Relieve; tallado::MAX_RELIEVES],
    pub n_relieves: usize,
    /// La imagen en grises de los relieves «imagen».
    pub imagen: tallado::ImagenCroquis,
    /// Los cortes van por dirección y distancia desde el plano, como los
    /// salientes (planos frontal y lateral). Si no (plano superior), se miden
    /// desde la cara de arriba de la pieza.
    pub cortes_por_direccion: bool,
    capas: [[u8; LARGO_NOMBRE]; MAX_CAPAS],
    largo_capa: [u8; MAX_CAPAS],
    pub n_capas: usize,
    pub estado: Estado,
    pub grados_libres: u32,
}

// SAFETY: enteros, bool, Q64 (i64) y enums repr(u8) con variante 0.
unsafe impl CeroValido for Croquis {}

/// Ángulo en [0, 2π).
pub fn angulo_positivo(a: Q64) -> Q64 {
    let mut a = a;
    while a.es_negativo() {
        a += Q64::TAU;
    }
    while a >= Q64::TAU {
        a -= Q64::TAU;
    }
    a
}

impl Croquis {
    /// Deja el croquis vacío con una capa «CONTORNO».
    pub fn limpiar(&mut self) {
        self.n_puntos = 0;
        self.n_entidades = 0;
        self.n_restricciones = 0;
        self.n_extrusiones = 0;
        self.n_relieves = 0;
        self.imagen = tallado::ImagenCroquis::NINGUNA;
        self.n_capas = 0;
        self.estado = Estado::Nuevo;
        self.grados_libres = 0;
        self.agregar_capa("CONTORNO");
    }

    /// Copia todo `o` (para deshacer) sin pasar por la pila.
    pub fn copiar_desde(&mut self, o: &Croquis) {
        self.puntos[..o.n_puntos].copy_from_slice(&o.puntos[..o.n_puntos]);
        self.entidades[..o.n_entidades].copy_from_slice(&o.entidades[..o.n_entidades]);
        self.restricciones[..o.n_restricciones].copy_from_slice(&o.restricciones[..o.n_restricciones]);
        self.textos = o.textos;
        self.extrusiones[..o.n_extrusiones].copy_from_slice(&o.extrusiones[..o.n_extrusiones]);
        self.n_extrusiones = o.n_extrusiones;
        self.relieves[..o.n_relieves].copy_from_slice(&o.relieves[..o.n_relieves]);
        self.n_relieves = o.n_relieves;
        self.imagen = o.imagen;
        self.cortes_por_direccion = o.cortes_por_direccion;
        self.capas = o.capas;
        self.largo_capa = o.largo_capa;
        self.n_puntos = o.n_puntos;
        self.n_entidades = o.n_entidades;
        self.n_restricciones = o.n_restricciones;
        self.n_capas = o.n_capas;
        self.estado = o.estado;
        self.grados_libres = o.grados_libres;
    }

    // ── Capas ────────────────────────────────────────────────────────────

    pub fn capa(&self, i: u8) -> &str {
        let i = (i as usize).min(MAX_CAPAS - 1);
        core::str::from_utf8(&self.capas[i][..self.largo_capa[i] as usize]).unwrap_or("")
    }

    /// Agrega (o encuentra) una capa por nombre.
    pub fn agregar_capa(&mut self, nombre: &str) -> Option<u8> {
        if let Some(i) = self.buscar_capa(nombre) {
            return Some(i);
        }
        if self.n_capas >= MAX_CAPAS {
            return None;
        }
        let i = self.n_capas;
        self.n_capas += 1;
        self.renombrar_capa(i as u8, nombre);
        Some(i as u8)
    }

    pub fn buscar_capa(&self, nombre: &str) -> Option<u8> {
        (0..self.n_capas).find(|&i| self.capa(i as u8).eq_ignore_ascii_case(nombre)).map(|i| i as u8)
    }

    pub fn renombrar_capa(&mut self, i: u8, nombre: &str) {
        let i = i as usize;
        if i >= MAX_CAPAS {
            return;
        }
        // Cortar en un límite de carácter.
        let mut n = nombre.len().min(LARGO_NOMBRE);
        while !nombre.is_char_boundary(n) {
            n -= 1;
        }
        self.capas[i][..n].copy_from_slice(&nombre.as_bytes()[..n]);
        self.largo_capa[i] = n as u8;
    }

    // ── Alta ─────────────────────────────────────────────────────────────

    pub fn agregar_punto(&mut self, p: Punto2) -> Option<u16> {
        if self.n_puntos >= MAX_PUNTOS {
            return None;
        }
        let i = self.n_puntos;
        self.puntos[i] = Punto { p, vivo: true, fijo: false, definido: false };
        self.n_puntos += 1;
        self.estado = Estado::Nuevo;
        Some(i as u16)
    }

    fn agregar_entidad(&mut self, forma: Forma, capa: u8) -> Option<u16> {
        if self.n_entidades >= MAX_ENTIDADES {
            return None;
        }
        let i = self.n_entidades;
        self.entidades[i] = Entidad { forma, capa, construccion: false, radio_definido: false };
        self.n_entidades += 1;
        self.estado = Estado::Nuevo;
        Some(i as u16)
    }

    pub fn agregar_linea(&mut self, a: u16, b: u16, capa: u8) -> Option<u16> {
        if a == b {
            return None;
        }
        self.agregar_entidad(Forma::Linea { a, b }, capa)
    }

    pub fn agregar_circulo(&mut self, c: u16, r: Q64, capa: u8) -> Option<u16> {
        self.agregar_entidad(Forma::Circulo { c, r: r.abs() }, capa)
    }

    /// Arco antihorario de `a` a `b` alrededor de `c`.
    pub fn agregar_arco(&mut self, c: u16, a: u16, b: u16, capa: u8) -> Option<u16> {
        if a == b || a == c || b == c {
            return None;
        }
        self.agregar_entidad(Forma::Arco { c, a, b }, capa)
    }

    pub fn agregar_punto_suelto(&mut self, p: u16, capa: u8) -> Option<u16> {
        self.agregar_entidad(Forma::Punto { p }, capa)
    }

    /// Texto de alto `altura` (mayúsculas) que empieza en `p`.
    pub fn agregar_texto(&mut self, p: u16, texto: &str, altura: Q64, capa: u8) -> Option<u16> {
        let k = self.casilla_texto_libre()?;
        let t = &mut self.textos[k as usize];
        t.fijar(texto);
        t.altura = altura.abs();
        t.angulo = Q64::CERO;
        self.agregar_entidad(Forma::Texto { p, k }, capa)
    }

    /// Casilla de texto que no usa ninguna figura viva.
    pub fn casilla_texto_libre(&self) -> Option<u16> {
        (0..MAX_TEXTOS as u16).find(|&k| !self.vivos_entidades().any(|e| matches!(self.forma(e), Forma::Texto { k: x, .. } if x == k)))
    }

    /// El texto de la figura `e` (si es un texto).
    pub fn texto(&self, e: u16) -> Option<&Texto> {
        match self.forma(e) {
            Forma::Texto { k, .. } => self.textos.get(k as usize),
            _ => None,
        }
    }

    pub fn texto_mut(&mut self, e: u16) -> Option<&mut Texto> {
        match self.forma(e) {
            Forma::Texto { k, .. } => self.textos.get_mut(k as usize),
            _ => None,
        }
    }

    /// Trazos de una figura (los de un texto, letra por letra).
    pub fn trazos_de(&self, e: u16, mut f: impl FnMut(Trazo)) {
        match self.forma(e) {
            Forma::Linea { a, b } => f(Trazo::Linea { a: self.p(a), b: self.p(b) }),
            Forma::Circulo { c, r } => f(Trazo::Arco { c: self.p(c), r, ang: Q64::CERO, barrido: Q64::TAU }),
            Forma::Arco { c, .. } => {
                let (ang, barrido) = self.angulos_arco(e).unwrap_or((Q64::CERO, Q64::TAU));
                f(Trazo::Arco { c: self.p(c), r: self.radio(e), ang, barrido });
            }
            Forma::Punto { p } => f(Trazo::Punto(self.p(p))),
            Forma::Texto { p, k } => trazos_texto(self.p(p), &self.textos[k as usize], f),
            Forma::Nada => {}
        }
    }

    /// Caja de un texto.
    fn caja_texto(&self, e: u16) -> Option<(Punto2, Punto2)> {
        let mut caja: Option<(Punto2, Punto2)> = None;
        self.trazos_de(e, |t| {
            let (a, b) = match t {
                Trazo::Linea { a, b } => (a, b),
                Trazo::Arco { c, r, .. } => (Punto2::new(c.x - r, c.y - r), Punto2::new(c.x + r, c.y + r)),
                Trazo::Punto(p) => (p, p),
            };
            caja = Some(match caja {
                None => (Punto2::new(a.x.min(b.x), a.y.min(b.y)), Punto2::new(a.x.max(b.x), a.y.max(b.y))),
                Some((lo, hi)) => (Punto2::new(lo.x.min(a.x).min(b.x), lo.y.min(a.y).min(b.y)), Punto2::new(hi.x.max(a.x).max(b.x), hi.y.max(a.y).max(b.y))),
            });
        });
        caja
    }

    pub fn agregar_restriccion(&mut self, tipo: Tipo, pos: Punto2) -> Option<u16> {
        if self.n_restricciones >= MAX_RESTRICCIONES || tipo == Tipo::Nada {
            return None;
        }
        let i = self.n_restricciones;
        self.restricciones[i] = Restriccion { tipo, pos };
        self.n_restricciones += 1;
        self.estado = Estado::Nuevo;
        Some(i as u16)
    }

    // ── Consulta ─────────────────────────────────────────────────────────

    pub fn p(&self, i: u16) -> Punto2 {
        self.puntos[i as usize].p
    }

    pub fn forma(&self, e: u16) -> Forma {
        self.entidades[e as usize].forma
    }

    /// Centro de un círculo o arco.
    pub fn centro(&self, e: u16) -> Option<u16> {
        match self.forma(e) {
            Forma::Circulo { c, .. } | Forma::Arco { c, .. } => Some(c),
            _ => None,
        }
    }

    /// Radio de un círculo o arco (cero para otras).
    pub fn radio(&self, e: u16) -> Q64 {
        match self.forma(e) {
            Forma::Circulo { r, .. } => r,
            Forma::Arco { c, a, .. } => self.p(c).distancia(&self.p(a)),
            _ => Q64::CERO,
        }
    }

    /// De qué se sostiene el número de la cota `r`: el medio de sus dos puntos (en la horizontal
    /// y la vertical, de costado el punto más cercano al número), el punto, el
    /// centro del círculo (con su radio) o el medio de la primera línea del ángulo. Si eso se
    /// mueve, el número se mueve igual ([`Croquis::acompanar_cota`]).
    pub fn ancla_cota(&self, r: u16) -> Option<(Punto2, Q64)> {
        let medio = |a: u16, b: u16| {
            let (pa, pb) = (self.p(a), self.p(b));
            Punto2::new((pa.x + pb.x) * Q64::MEDIO, (pa.y + pb.y) * Q64::MEDIO)
        };
        let pos = self.restricciones[r as usize].pos;
        // La horizontal y la vertical: el medio a lo largo, y de costado la altura del punto
        // más cercano al número (la cota queda a la misma distancia de lo que mide).
        let cercano = |u: Q64, v: Q64, w: Q64| if (u - w).abs() <= (v - w).abs() { u } else { v };
        match self.restricciones[r as usize].tipo {
            Tipo::Distancia { a, b, .. } => Some((medio(a, b), Q64::CERO)),
            Tipo::DistanciaH { a, b, .. } => Some((Punto2::new(medio(a, b).x, cercano(self.p(a).y, self.p(b).y, pos.y)), Q64::CERO)),
            Tipo::DistanciaV { a, b, .. } => Some((Punto2::new(cercano(self.p(a).x, self.p(b).x, pos.x), medio(a, b).y), Q64::CERO)),
            Tipo::DistanciaPuntoLinea { p, .. } => Some((self.p(p), Q64::CERO)),
            Tipo::Radio { e, .. } | Tipo::Diametro { e, .. } => self.centro(e).map(|c| (self.p(c), self.radio(e))),
            Tipo::Angulo { e1, .. } => self.extremos(e1).map(|(a, b)| (medio(a, b), Q64::CERO)),
            _ => None,
        }
    }

    /// Lleva el número de la cota `r` con lo que mide: `antes` es su [`Croquis::ancla_cota`]
    /// de antes del cambio. Se corre lo mismo que el ancla; en un círculo, además, guarda su
    /// distancia al borde (si el círculo crece, el número sigue afuera).
    pub fn acompanar_cota(&mut self, r: u16, antes: (Punto2, Q64)) {
        let Some((ahora, radio)) = self.ancla_cota(r) else { return };
        let res = &mut self.restricciones[r as usize];
        if matches!(res.tipo, Tipo::Radio { .. } | Tipo::Diametro { .. }) {
            let d = res.pos - antes.0;
            let largo = d.distancia(&Punto2::ORIGEN);
            if largo > Q64::CERO {
                let afuera = (largo - antes.1 + radio).max(radio);
                res.pos = ahora + d.normalizar().escalar(afuera);
                return;
            }
        }
        res.pos = ahora + (res.pos - antes.0);
    }

    pub fn extremos(&self, e: u16) -> Option<(u16, u16)> {
        match self.forma(e) {
            Forma::Linea { a, b } | Forma::Arco { a, b, .. } => Some((a, b)),
            _ => None,
        }
    }

    /// ¿La entidad usa el punto (extremo, centro o punto suelto)?
    pub fn entidad_usa_punto(&self, e: u16, p: u16) -> bool {
        match self.forma(e) {
            Forma::Linea { a, b } => a == p || b == p,
            Forma::Circulo { c, .. } => c == p,
            Forma::Arco { c, a, b } => c == p || a == p || b == p,
            Forma::Punto { p: q } | Forma::Texto { p: q, .. } => q == p,
            Forma::Nada => false,
        }
    }

    /// Ángulos (inicio, barrido > 0) de un arco.
    pub fn angulos_arco(&self, e: u16) -> Option<(Q64, Q64)> {
        let Forma::Arco { c, a, b } = self.forma(e) else { return None };
        let c = self.p(c);
        let ini = (self.p(a) - c).angulo();
        let fin = (self.p(b) - c).angulo();
        let mut barrido = angulo_positivo(fin - ini);
        if barrido == Q64::CERO {
            barrido = Q64::TAU;
        }
        Some((ini, barrido))
    }

    pub fn vivos_entidades(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.n_entidades as u16).filter(|&e| self.entidades[e as usize].viva())
    }

    pub fn vivas_restricciones(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.n_restricciones as u16).filter(|&r| self.restricciones[r as usize].tipo != Tipo::Nada)
    }

    /// ¿Cuántas entidades vivas usan el punto?
    pub fn usos_punto(&self, p: u16) -> usize {
        self.vivos_entidades().filter(|&e| self.entidad_usa_punto(e, p)).count()
    }

    /// Punto vivo más cercano a `q` dentro de `tol`.
    pub fn punto_cercano(&self, q: Punto2, tol: Q64) -> Option<u16> {
        let mut mejor: Option<(u16, Q64)> = None;
        for i in 0..self.n_puntos {
            let pt = &self.puntos[i];
            if !pt.vivo {
                continue;
            }
            let d = pt.p.distancia(&q);
            if d <= tol && mejor.is_none_or(|(_, m)| d < m) {
                mejor = Some((i as u16, d));
            }
        }
        mejor.map(|(i, _)| i)
    }

    /// Distancia de `q` a la entidad.
    pub fn distancia_a(&self, e: u16, q: Punto2) -> Q64 {
        match self.forma(e) {
            Forma::Linea { a, b } => distancia_segmento(q, self.p(a), self.p(b)),
            Forma::Circulo { c, r } => (self.p(c).distancia(&q) - r).abs(),
            Forma::Arco { c, a, b } => {
                let (ini, barrido) = self.angulos_arco(e).unwrap_or((Q64::CERO, Q64::TAU));
                let cc = self.p(c);
                let ang = angulo_positivo((q - cc).angulo() - ini);
                if ang <= barrido {
                    (cc.distancia(&q) - self.radio(e)).abs()
                } else {
                    q.distancia(&self.p(a)).min(q.distancia(&self.p(b)))
                }
            }
            Forma::Punto { p } => self.p(p).distancia(&q),
            Forma::Texto { .. } => match self.caja_texto(e) {
                // Distancia a la caja (cero adentro).
                Some((lo, hi)) => {
                    let dx = (lo.x - q.x).max(q.x - hi.x).max(Q64::CERO);
                    let dy = (lo.y - q.y).max(q.y - hi.y).max(Q64::CERO);
                    Punto2::new(dx, dy).longitud()
                }
                None => self.p(self.extremo_texto(e)).distancia(&q),
            },
            Forma::Nada => Q64::MAX,
        }
    }

    fn extremo_texto(&self, e: u16) -> u16 {
        match self.forma(e) {
            Forma::Texto { p, .. } => p,
            _ => 0,
        }
    }

    /// Entidad viva más cercana a `q` dentro de `tol`.
    pub fn entidad_cercana(&self, q: Punto2, tol: Q64) -> Option<u16> {
        let mut mejor: Option<(u16, Q64)> = None;
        for e in self.vivos_entidades() {
            let d = self.distancia_a(e, q);
            if d <= tol && mejor.is_none_or(|(_, m)| d < m) {
                mejor = Some((e, d));
            }
        }
        mejor.map(|(e, _)| e)
    }

    /// Caja envolvente (mín, máx) de la geometría viva.
    pub fn caja(&self) -> Option<(Punto2, Punto2)> {
        let mut caja: Option<(Punto2, Punto2)> = None;
        let mut sumar = |p: Punto2| {
            caja = Some(match caja {
                None => (p, p),
                Some((lo, hi)) => (Punto2::new(lo.x.min(p.x), lo.y.min(p.y)), Punto2::new(hi.x.max(p.x), hi.y.max(p.y))),
            });
        };
        for e in self.vivos_entidades() {
            match self.forma(e) {
                Forma::Circulo { c, r } => {
                    let c = self.p(c);
                    sumar(Punto2::new(c.x - r, c.y - r));
                    sumar(Punto2::new(c.x + r, c.y + r));
                }
                Forma::Arco { c, a, b } => {
                    sumar(self.p(a));
                    sumar(self.p(b));
                    let (ini, barrido) = self.angulos_arco(e).unwrap_or((Q64::CERO, Q64::CERO));
                    let r = self.radio(e);
                    let cc = self.p(c);
                    for k in 0..4 {
                        let eje = Q64::PI_2.mul(Q64::de_entero(k));
                        if angulo_positivo(eje - ini) <= barrido {
                            sumar(cc.polar(r, eje));
                        }
                    }
                }
                Forma::Linea { a, b } => {
                    sumar(self.p(a));
                    sumar(self.p(b));
                }
                Forma::Punto { p } => sumar(self.p(p)),
                Forma::Texto { p, .. } => {
                    sumar(self.p(p));
                    if let Some((lo, hi)) = self.caja_texto(e) {
                        sumar(lo);
                        sumar(hi);
                    }
                }
                Forma::Nada => {}
            }
        }
        caja
    }

    /// Figuras para mecanizar o exportar, con su capa (sin construcción).
    pub fn trazos(&self, mut f: impl FnMut(Trazo, u8)) {
        for e in self.vivos_entidades() {
            let ent = self.entidades[e as usize];
            if ent.construccion {
                continue;
            }
            self.trazos_de(e, |t| f(t, ent.capa));
        }
    }

    // ── Baja y edición ───────────────────────────────────────────────────

    pub fn quitar_restriccion(&mut self, r: u16) {
        if let Some(x) = self.restricciones.get_mut(r as usize) {
            x.tipo = Tipo::Nada;
            self.estado = Estado::Nuevo;
        }
    }

    /// Borra la entidad, sus restricciones y los puntos que quedan sin uso.
    pub fn borrar_entidad(&mut self, e: u16) {
        let forma = self.forma(e);
        if forma == Forma::Nada {
            return;
        }
        self.entidades[e as usize].forma = Forma::Nada;
        for r in 0..self.n_restricciones {
            if self.restricciones[r].tipo.usa_entidad(e) {
                self.restricciones[r].tipo = Tipo::Nada;
            }
        }
        let pts: [Option<u16>; 3] = match forma {
            Forma::Linea { a, b } => [Some(a), Some(b), None],
            Forma::Circulo { c, .. } => [Some(c), None, None],
            Forma::Arco { c, a, b } => [Some(c), Some(a), Some(b)],
            Forma::Punto { p } | Forma::Texto { p, .. } => [Some(p), None, None],
            Forma::Nada => [None; 3],
        };
        for p in pts.into_iter().flatten() {
            if self.usos_punto(p) == 0 {
                self.borrar_punto(p);
            }
        }
        self.estado = Estado::Nuevo;
    }

    /// Borra el punto, las entidades que lo usan y sus restricciones.
    pub fn borrar_punto(&mut self, p: u16) {
        if !self.puntos[p as usize].vivo {
            return;
        }
        self.puntos[p as usize].vivo = false;
        for r in 0..self.n_restricciones {
            if self.restricciones[r].tipo.usa_punto(p) {
                self.restricciones[r].tipo = Tipo::Nada;
            }
        }
        for e in 0..self.n_entidades as u16 {
            if self.entidad_usa_punto(e, p) {
                self.borrar_entidad(e);
            }
        }
        self.estado = Estado::Nuevo;
    }

    /// Coincidencia: `q` pasa a ser `p` en todas partes. Las entidades y
    /// restricciones que quedan degeneradas se borran.
    pub fn fusionar(&mut self, p: u16, q: u16) {
        if p == q || !self.puntos[p as usize].vivo || !self.puntos[q as usize].vivo {
            return;
        }
        let fijo = self.puntos[q as usize].fijo;
        self.puntos[p as usize].fijo |= fijo;
        let cambiar = |x: &mut u16| {
            if *x == q {
                *x = p;
            }
        };
        for e in 0..self.n_entidades {
            match &mut self.entidades[e].forma {
                Forma::Linea { a, b } => {
                    cambiar(a);
                    cambiar(b);
                }
                Forma::Circulo { c, .. } => cambiar(c),
                Forma::Arco { c, a, b } => {
                    cambiar(c);
                    cambiar(a);
                    cambiar(b);
                }
                Forma::Punto { p: x } | Forma::Texto { p: x, .. } => cambiar(x),
                Forma::Nada => {}
            }
        }
        for r in 0..self.n_restricciones {
            self.restricciones[r].tipo.cambiar_punto(q, p);
        }
        self.puntos[q as usize].vivo = false;
        // Degenerados.
        for e in 0..self.n_entidades as u16 {
            let degenerada = match self.forma(e) {
                Forma::Linea { a, b } => a == b,
                Forma::Arco { c, a, b } => a == b || c == a || c == b,
                _ => false,
            };
            if degenerada {
                self.entidades[e as usize].forma = Forma::Nada;
                for r in 0..self.n_restricciones {
                    if self.restricciones[r].tipo.usa_entidad(e) {
                        self.restricciones[r].tipo = Tipo::Nada;
                    }
                }
            }
        }
        for r in 0..self.n_restricciones {
            if self.restricciones[r].tipo.degenerada() {
                self.restricciones[r].tipo = Tipo::Nada;
            }
        }
        // Dos puntos sueltos en el mismo lugar: queda uno.
        let mut visto = false;
        for e in 0..self.n_entidades {
            if self.entidades[e].forma == (Forma::Punto { p }) {
                if visto {
                    self.entidades[e].forma = Forma::Nada;
                }
                visto = true;
            }
        }
        self.estado = Estado::Nuevo;
    }

    /// Quita los huecos (puntos, entidades y restricciones borrados) y
    /// renumera. Se usa antes de guardar.
    pub fn compactar(&mut self) {
        // Puntos: mapa viejo → nuevo en `largo_capa` no sirve; se usa un
        // recorrido en dos pasos sin memoria extra: primero se renumeran las
        // referencias con la posición final, después se mueven.
        let mut nuevo = 0u16;
        for i in 0..self.n_puntos {
            if self.puntos[i].vivo {
                let viejo = i as u16;
                if viejo != nuevo {
                    self.renumerar_punto(viejo, nuevo);
                    self.puntos[nuevo as usize] = self.puntos[i];
                    self.puntos[i].vivo = false;
                }
                nuevo += 1;
            }
        }
        self.n_puntos = nuevo as usize;
        let mut nuevo = 0u16;
        for i in 0..self.n_entidades {
            if self.entidades[i].viva() {
                let viejo = i as u16;
                if viejo != nuevo {
                    for r in 0..self.n_restricciones {
                        self.restricciones[r].tipo.cambiar_entidad(viejo, nuevo);
                    }
                    self.renumerar_semillas(viejo, nuevo);
                    self.renumerar_semillas_relieve(viejo, nuevo);
                    self.entidades[nuevo as usize] = self.entidades[i];
                    self.entidades[i].forma = Forma::Nada;
                }
                nuevo += 1;
            }
        }
        self.n_entidades = nuevo as usize;
        let mut nuevo = 0;
        for i in 0..self.n_restricciones {
            if self.restricciones[i].tipo != Tipo::Nada {
                self.restricciones[nuevo] = self.restricciones[i];
                nuevo += 1;
            }
        }
        self.n_restricciones = nuevo;
    }

    /// Cambia las referencias al punto `viejo` (que no debe estar en uso con
    /// el número `nuevo`, que está libre) por `nuevo`.
    fn renumerar_punto(&mut self, viejo: u16, nuevo: u16) {
        let cambiar = |x: &mut u16| {
            if *x == viejo {
                *x = nuevo;
            }
        };
        for e in 0..self.n_entidades {
            match &mut self.entidades[e].forma {
                Forma::Linea { a, b } => {
                    cambiar(a);
                    cambiar(b);
                }
                Forma::Circulo { c, .. } => cambiar(c),
                Forma::Arco { c, a, b } => {
                    cambiar(c);
                    cambiar(a);
                    cambiar(b);
                }
                Forma::Punto { p } | Forma::Texto { p, .. } => cambiar(p),
                Forma::Nada => {}
            }
        }
        for r in 0..self.n_restricciones {
            self.restricciones[r].tipo.cambiar_punto(viejo, nuevo);
        }
    }

    /// El radio que pide la cota de un arco o círculo: su cota de radio o de diámetro, o la de
    /// otro unido a él por «igual». `None` si ninguna lo fija.
    pub fn radio_cota(&self, e: u16) -> Option<Q64> {
        let mut grupo = [0u16; 64];
        let (mut n, mut i) = (1usize, 0usize);
        grupo[0] = e;
        while i < n {
            let x = grupo[i];
            for r in self.vivas_restricciones() {
                match self.restricciones[r as usize].tipo {
                    restriccion::Tipo::Radio { e: y, v } if y == x => return Some(v),
                    restriccion::Tipo::Diametro { e: y, v } if y == x => return Some(Q64(v.0 / 2)),
                    restriccion::Tipo::Igual { e1, e2 } if (e1 == x || e2 == x) && n < grupo.len() => {
                        let otro = if e1 == x { e2 } else { e1 };
                        if !grupo[..n].contains(&otro) {
                            grupo[n] = otro;
                            n += 1;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        None
    }

    /// **Acondiciona el croquis al cubo** (después de resolver): lleva las puntas de cada arco
    /// a donde las pone `punta(centro, radio, punta)` (en el cubo: la casilla exacta de la vuelta
    /// con el radio de la cota) y las rectas, que comparten esos puntos, las siguen. Devuelve lo
    /// que más se movió una punta (el ruido que dejó el resolutor).
    pub fn acondicionar(&mut self, mut punta: impl FnMut(Punto2, Q64, Punto2) -> Punto2) -> Q64 {
        let mut mayor = Q64::CERO;
        for e in 0..self.n_entidades as u16 {
            if let Forma::Arco { c, a, b } = self.entidades[e as usize].forma {
                let pc = self.puntos[c as usize].p;
                let r = self.radio_cota(e).unwrap_or_else(|| self.radio(e));
                for q in [a, b] {
                    let antes = self.puntos[q as usize].p;
                    let nuevo = punta(pc, r, antes);
                    mayor = mayor.max((nuevo.x - antes.x).abs()).max((nuevo.y - antes.y).abs());
                    self.puntos[q as usize].p = nuevo;
                }
            }
        }
        mayor
    }

    /// Las distancias al cuadrado del centro a las dos puntas de un arco (enteros exactos).
    fn d2_arco(&self, e: u16) -> Option<(Ancho, Ancho)> {
        let Forma::Arco { c, a, b } = self.entidades[e as usize].forma else { return None };
        let p = |i: u16| self.puntos[i as usize].p;
        // Los cuadrados de crudos Q64, exactos en 256 bits.
        let d2 = |q: u16| {
            let v = p(q) - p(c);
            v.punto_ancho(&v)
        };
        Some((d2(a), d2(b)))
    }

    /// **La pasada exacta** (después del resolutor, que da la forma aproximada y los lados):
    /// propaga las cotas en enteros, sin decimales. Horizontal y vertical copian una coordenada;
    /// las distancias horizontal y vertical suman su valor; un punto de un arco alineado con su
    /// centro (horizontal o vertical) queda a un radio justo de la cota, del lado en que lo dejó el
    /// resolutor. Empieza por los puntos fijos. Escribe las coordenadas que quedaron determinadas
    /// y devuelve (restricciones exactas, al medio bit, restricciones que se pueden revisar).
    ///
    /// Lo oblicuo: con el centro conocido y una coordenada de la punta, la otra sale de una raíz
    /// entera (√(r² − d²), redondeada al más cercano: un solo redondeo, de medio bit). Lo mismo
    /// para una distancia en diagonal desde un punto conocido.
    pub fn exacto(&mut self) -> (usize, usize, usize) {
        use restriccion::Tipo as T;
        let n = self.n_puntos;
        // Coordenada desconocida: un valor reservado (sin Option: la mitad de pila).
        const NO: i128 = oblicuo::NO;
        let mut xs = [NO; MAX_PUNTOS];
        let mut ys = [NO; MAX_PUNTOS];
        for i in 0..n {
            if self.puntos[i].vivo && self.puntos[i].fijo {
                xs[i] = self.puntos[i].p.x.0;
                ys[i] = self.puntos[i].p.y.0;
            }
        }
        // La otra coordenada de `p` a distancia `r` de `c` (los dos conocidos en un eje): la raíz de
        // r² − d², exacta en 256 bits y redondeada al más cercano.
        fn circulo(xs: &mut [i128], ys: &mut [i128], c: usize, p: usize, r: i128, aprox: (i128, i128, i128, i128)) -> bool {
            if xs[c] == NO || ys[c] == NO {
                return false;
            }
            let raiz = |d: i128| Q64::raiz_ancho(Ancho::mul(r, r) - Ancho::mul(d, d)).0;
            let (pcx, pcy, ppx, ppy) = aprox;
            if xs[p] != NO && ys[p] == NO {
                let s = raiz(xs[p] - xs[c]);
                ys[p] = ys[c] + if ppy >= pcy { s } else { -s };
                return true;
            }
            if ys[p] != NO && xs[p] == NO {
                let s = raiz(ys[p] - ys[c]);
                xs[p] = xs[c] + if ppx >= pcx { s } else { -s };
                return true;
            }
            false
        }
        // Los arcos con su radio de cota: (centro, punta) para cada punta.
        let mut puntas = [(0u16, 0u16, 0i128); 2 * MAX_ENTIDADES];
        let mut np = 0usize;
        for e in 0..self.n_entidades as u16 {
            if let Forma::Arco { c, a, b } = self.entidades[e as usize].forma {
                if let Some(r) = self.radio_cota(e) {
                    puntas[np] = (c, a, r.0);
                    puntas[np + 1] = (c, b, r.0);
                    np += 2;
                }
            }
        }
        let alineados = |s: &Self, h: bool, p: u16, q: u16| {
            s.vivas_restricciones().any(|r| match s.restricciones[r as usize].tipo {
                T::Horizontal { a, b } if h => (a == p && b == q) || (a == q && b == p),
                T::Vertical { a, b } if !h => (a == p && b == q) || (a == q && b == p),
                _ => false,
            })
        };
        // Copia `de` en `a` (o al revés) sumando `d`: a = de + d.
        fn ligar(v: &mut [i128], a: usize, de: usize, d: i128) -> bool {
            match (v[a] == NO, v[de] == NO) {
                (true, false) => { v[a] = v[de] + d; true }
                (false, true) => { v[de] = v[a] - d; true }
                _ => false,
            }
        }
        loop {
            let mut cambio = false;
            for r in 0..self.n_restricciones {
                match self.restricciones[r].tipo {
                    T::Horizontal { a, b } => cambio |= ligar(&mut ys, b as usize, a as usize, 0),
                    T::Vertical { a, b } => cambio |= ligar(&mut xs, b as usize, a as usize, 0),
                    T::DistanciaH { a, b, v, signo } => cambio |= ligar(&mut xs, b as usize, a as usize, v.0 * signo as i128),
                    T::DistanciaV { a, b, v, signo } => cambio |= ligar(&mut ys, b as usize, a as usize, v.0 * signo as i128),
                    _ => {}
                }
            }
            for &(c, p, r) in &puntas[..np] {
                let (pc, pp) = (self.puntos[c as usize].p, self.puntos[p as usize].p);
                // Alineado en horizontal con su centro: la x a un radio; en vertical: la y.
                if alineados(self, true, c, p) {
                    let d = if pp.x.0 >= pc.x.0 { r } else { -r };
                    cambio |= ligar(&mut xs, p as usize, c as usize, d);
                }
                if alineados(self, false, c, p) {
                    let d = if pp.y.0 >= pc.y.0 { r } else { -r };
                    cambio |= ligar(&mut ys, p as usize, c as usize, d);
                }
                // Lo oblicuo: el centro conocido y una coordenada de la punta.
                cambio |= circulo(&mut xs, &mut ys, c as usize, p as usize, r, (pc.x.0, pc.y.0, pp.x.0, pp.y.0));
            }
            cambio |= oblicuo::propagar(self, &mut xs, &mut ys);
            for r in 0..self.n_restricciones {
                if let T::Distancia { a, b, v } = self.restricciones[r].tipo {
                    let (pa, pb) = (self.puntos[a as usize].p, self.puntos[b as usize].p);
                    cambio |= circulo(&mut xs, &mut ys, a as usize, b as usize, v.0, (pa.x.0, pa.y.0, pb.x.0, pb.y.0));
                    cambio |= circulo(&mut xs, &mut ys, b as usize, a as usize, v.0, (pb.x.0, pb.y.0, pa.x.0, pa.y.0));
                }
            }
            if !cambio {
                break;
            }
        }
        for i in 0..n {
            if xs[i] != NO { self.puntos[i].p.x = Q64(xs[i]); }
            if ys[i] != NO { self.puntos[i].p.y = Q64(ys[i]); }
        }
        // La revisión, en enteros exactos (256 bits): 2 exacta, 1 a lo sumo una unidad de 2⁻⁶⁴ mm
        // (las dos coordenadas redondeadas pueden sumar 0,7), 0 no.
        let medio = |d2: Ancho, r: i128| {
            let (abajo, arriba) = (Ancho::mul(2 * r - 2, 2 * r - 2), Ancho::mul(2 * r + 2, 2 * r + 2));
            let d4 = d2 + d2 + d2 + d2;
            if d2 == Ancho::mul(r, r) { 2u8 } else if abajo <= d4 && d4 <= arriba { 1 } else { 0 }
        };
        let (mut bien, mut casi, mut total) = (0usize, 0usize, 0usize);
        for r in self.vivas_restricciones() {
            let p = |i: u16| self.puntos[i as usize].p;
            let ok = match self.restricciones[r as usize].tipo {
                T::Horizontal { a, b } => Some(2 * (p(a).y == p(b).y) as u8),
                T::Vertical { a, b } => Some(2 * (p(a).x == p(b).x) as u8),
                T::DistanciaH { a, b, v, signo } => Some(2 * (p(b).x.0 - p(a).x.0 == v.0 * signo as i128) as u8),
                T::DistanciaV { a, b, v, signo } => Some(2 * (p(b).y.0 - p(a).y.0 == v.0 * signo as i128) as u8),
                // Distancias al centro al cuadrado, exactas (las dos puntas de un arco).
                T::Radio { e, v } => self.d2_arco(e).map(|(da, db)| medio(da, v.0).min(medio(db, v.0))),
                T::Igual { e1, e2 } => match (self.d2_arco(e1), self.d2_arco(e2)) {
                    (Some((a1, b1)), Some((a2, b2))) => Some(2 * (a1 == b1 && a2 == b2 && a1 == a2) as u8),
                    _ => None,
                },
                T::Distancia { a, b, v } => {
                    let d = p(b) - p(a);
                    Some(medio(d.punto_ancho(&d), v.0))
                }
                otro => oblicuo::revisar(self, otro),
            };
            if let Some(ok) = ok {
                total += 1;
                bien += (ok == 2) as usize;
                casi += (ok == 1) as usize;
            }
        }
        (bien, casi, total)
    }

    /// Divide la línea `e` en el punto `p` (que queda sobre ella): devuelve la
    /// nueva línea de `p` al extremo final. Las restricciones de la línea
    /// original siguen en el primer tramo.
    pub fn dividir_linea(&mut self, e: u16, p: u16) -> Option<u16> {
        let Forma::Linea { a, b } = self.forma(e) else { return None };
        if p == a || p == b {
            return None;
        }
        let capa = self.entidades[e as usize].capa;
        let constr = self.entidades[e as usize].construccion;
        let nueva = self.agregar_linea(p, b, capa)?;
        self.entidades[nueva as usize].construccion = constr;
        self.entidades[e as usize].forma = Forma::Linea { a, b: p };
        Some(nueva)
    }
}

/// Distancia de `q` al segmento `a`–`b` (los productos exactos en 256 bits).
pub fn distancia_segmento(q: Punto2, a: Punto2, b: Punto2) -> Q64 {
    let u = b - a;
    let l2 = u.punto_ancho(&u);
    if l2 == Ancho::CERO {
        return q.distancia(&a);
    }
    let w = q - a;
    let t = w.punto_ancho(&u);
    if t <= Ancho::CERO {
        return q.distancia(&a);
    }
    if t >= l2 {
        return q.distancia(&b);
    }
    // |w × u| / |u|
    let cruz = w.cruz_ancho(&u);
    let cruz = if cruz.es_negativo() { -cruz } else { cruz };
    Q64(cruz.dividir(u.longitud().0.max(1)).unwrap_or(0))
}

/// Proyección de `q` sobre la recta `a`–`b` (sin recortar al segmento).
pub fn proyectar_recta(q: Punto2, a: Punto2, b: Punto2) -> Punto2 {
    let u = b - a;
    let l2 = u.punto_ancho(&u);
    if l2 == Ancho::CERO {
        return a;
    }
    // a + u·t, con t = (q − a)·u / |u|² (exacto en 256 bits, un redondeo).
    let t = Q64::cociente_ancho((q - a).punto_ancho(&u), l2);
    Punto2::new(a.x + u.x * t, a.y + u.y * t)
}

#[cfg(test)]
pub(crate) mod pruebas {
    extern crate std;
    use super::*;
    use std::boxed::Box;
    use std::vec;

    /// `T` en cero en el montón (los tests no tienen pila para estos tamaños).
    pub fn nuevo<T: CeroValido>() -> &'static mut T {
        let palabras = core::mem::size_of::<T>() / 8 + 1;
        let v = Box::leak(vec![0u64; palabras].into_boxed_slice());
        let bytes = unsafe { core::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, palabras * 8) };
        en_memoria::<T>(bytes).unwrap()
    }

    pub fn croquis() -> &'static mut Croquis {
        let c = nuevo::<Croquis>();
        c.limpiar();
        c
    }

    pub fn q(v: i64) -> Q64 {
        Q64::de_entero(v)
    }

    pub fn pt(x: i64, y: i64) -> Punto2 {
        Punto2::de_enteros(x, y)
    }

    #[test]
    fn la_pasada_exacta_en_lo_oblicuo_redondea_medio_bit() {
        // Una puerta de arco: 60 de ancho, el arco de radio 45 con centro a 40 de alto corta los
        // lados sin ser tangente: la altura de los lados es 40 + √(45² − 30²) (no es exacta).
        let c = croquis();
        let (bl, br, tr, tl, ce) = (
            c.agregar_punto(pt(0, 0)).unwrap(),
            c.agregar_punto(pt(60, 0)).unwrap(),
            c.agregar_punto(pt(60, 73)).unwrap(),
            c.agregar_punto(pt(0, 73)).unwrap(),
            c.agregar_punto(pt(30, 40)).unwrap(),
        );
        c.agregar_linea(bl, br, 0).unwrap();
        c.agregar_linea(br, tr, 0).unwrap();
        let arco = c.agregar_arco(ce, tr, tl, 0).unwrap();
        c.agregar_linea(tl, bl, 0).unwrap();
        use restriccion::Tipo as T;
        for t in [
            T::Horizontal { a: bl, b: br }, T::DistanciaH { a: bl, b: br, v: q(60), signo: 1 },
            T::Vertical { a: br, b: tr }, T::Vertical { a: bl, b: tl },
            T::DistanciaH { a: bl, b: ce, v: q(30), signo: 1 }, T::DistanciaV { a: bl, b: ce, v: q(40), signo: 1 },
            T::Radio { e: arco, v: q(45) },
        ] {
            c.agregar_restriccion(t, pt(0, 0)).unwrap();
        }
        c.puntos[bl as usize].fijo = true;
        let s = pruebas::nuevo::<Resolutor>();
        assert_eq!(s.resolver(c), Resultado::Resuelto);
        let (bien, casi, total) = c.exacto();
        assert_eq!((bien, casi, total), (6, 1, 7), "el radio, al medio bit; lo demás, exacto");
        // La altura del lado: 40 + √1125, a lo sumo 2 unidades de 2⁻⁶⁴ mm de la raíz del motor.
        let alto = Q64::de_entero(40) + Q64::de_entero(1125).raiz();
        assert!((c.p(tr).y.0 - alto.0).abs() <= 2, "{:?} contra {alto:?}", c.p(tr).y);
        assert_eq!(c.p(tr).y, c.p(tl).y, "los dos lados, iguales");
    }

    #[test]
    fn el_numero_de_la_cota_acompana_a_lo_que_mide() {
        // Una línea de 100 con su cota 10 más arriba y un círculo de Ø20 con el número 5 afuera
        // del borde. La línea crece a 200 y el círculo a Ø60: los números siguen al lado.
        use restriccion::Tipo as T;
        let c = croquis();
        let (a, b, ce) = (c.agregar_punto(pt(0, 0)).unwrap(), c.agregar_punto(pt(100, 0)).unwrap(), c.agregar_punto(pt(300, 0)).unwrap());
        c.agregar_linea(a, b, 0).unwrap();
        let k = c.agregar_circulo(ce, q(10), 0).unwrap();
        c.puntos[a as usize].fijo = true;
        c.puntos[ce as usize].fijo = true;
        c.agregar_restriccion(T::Horizontal { a, b }, pt(0, 0)).unwrap();
        let largo = c.agregar_restriccion(T::DistanciaH { a, b, v: q(100), signo: 1 }, pt(50, 10)).unwrap();
        let diametro = c.agregar_restriccion(T::Diametro { e: k, v: q(20) }, pt(315, 0)).unwrap();
        let s = pruebas::nuevo::<Resolutor>();
        assert_eq!(s.resolver(c), Resultado::Resuelto);
        assert_eq!(c.restricciones[largo as usize].pos, pt(50, 10), "sin cambios no se mueve");
        c.restricciones[largo as usize].tipo = T::DistanciaH { a, b, v: q(200), signo: 1 };
        c.restricciones[diametro as usize].tipo = T::Diametro { e: k, v: q(60) };
        assert_eq!(s.resolver(c), Resultado::Resuelto);
        assert_eq!(c.p(b), pt(200, 0));
        assert_eq!(c.restricciones[largo as usize].pos, pt(100, 10), "al medio de la línea, 10 más arriba");
        assert_eq!(c.restricciones[diametro as usize].pos, pt(335, 0), "5 afuera del borde");
    }

    #[test]
    fn la_pasada_exacta_deja_las_cotas_justas() {
        // Un rectángulo con esquinas de R10: cotas de 120 × 60 que el resolutor (con decimales)
        // deja con ruido; la pasada exacta las deja justas.
        let c = croquis();
        let p = |c: &mut Croquis, x: i64, y: i64| c.agregar_punto(pt(x, y)).unwrap();
        let (b0, b1, r0, r1, t0, t1, l0, l1) = (p(c, 20, 10), p(c, 100, 10), p(c, 110, 20), p(c, 110, 60), p(c, 100, 70), p(c, 20, 70), p(c, 10, 60), p(c, 10, 20));
        let (cbr, ctr, ctl, cbl) = (p(c, 100, 20), p(c, 100, 60), p(c, 20, 60), p(c, 20, 20));
        c.agregar_linea(b0, b1, 0).unwrap();
        let abr = c.agregar_arco(cbr, b1, r0, 0).unwrap();
        c.agregar_linea(r0, r1, 0).unwrap();
        let atr = c.agregar_arco(ctr, r1, t0, 0).unwrap();
        c.agregar_linea(t0, t1, 0).unwrap();
        let atl = c.agregar_arco(ctl, t1, l0, 0).unwrap();
        c.agregar_linea(l0, l1, 0).unwrap();
        let abl = c.agregar_arco(cbl, l1, b0, 0).unwrap();
        use restriccion::Tipo as T;
        for t in [
            T::Horizontal { a: b0, b: b1 }, T::Horizontal { a: t0, b: t1 }, T::Vertical { a: r0, b: r1 }, T::Vertical { a: l0, b: l1 },
            T::Vertical { a: cbr, b: b1 }, T::Horizontal { a: cbr, b: r0 }, T::Horizontal { a: ctr, b: r1 }, T::Vertical { a: ctr, b: t0 },
            T::Vertical { a: ctl, b: t1 }, T::Horizontal { a: ctl, b: l0 }, T::Horizontal { a: cbl, b: l1 }, T::Vertical { a: cbl, b: b0 },
            T::Igual { e1: abr, e2: atr }, T::Igual { e1: atr, e2: atl }, T::Igual { e1: atl, e2: abl }, T::Radio { e: abl, v: q(10) },
            T::DistanciaV { a: b0, b: t1, v: q(60), signo: 1 }, T::DistanciaH { a: l1, b: r0, v: q(120), signo: 1 },
        ] {
            c.agregar_restriccion(t, pt(0, 0)).unwrap();
        }
        c.puntos[cbl as usize].fijo = true;
        let s = pruebas::nuevo::<Resolutor>();
        assert_eq!(s.resolver(c), Resultado::Resuelto);
        let (bien, casi, total) = c.exacto();
        assert_eq!((bien, casi, total), (18, 0, 18), "todas las restricciones exactas");
        assert_eq!(c.p(r0).x - c.p(l1).x, q(120), "el ancho, justo");
        assert_eq!(c.p(t1).y - c.p(b0).y, q(60), "el alto, justo");
    }

    #[test]
    fn fusionar_y_borrar() {
        let c = croquis();
        let a = c.agregar_punto(pt(0, 0)).unwrap();
        let b = c.agregar_punto(pt(10, 0)).unwrap();
        let b2 = c.agregar_punto(pt(10, 0)).unwrap();
        let d = c.agregar_punto(pt(10, 10)).unwrap();
        let l1 = c.agregar_linea(a, b, 0).unwrap();
        let l2 = c.agregar_linea(b2, d, 0).unwrap();
        c.agregar_restriccion(Tipo::Horizontal { a, b }, Punto2::ORIGEN);
        c.fusionar(b, b2);
        assert_eq!(c.extremos(l2), Some((b, d)));
        assert_eq!(c.usos_punto(b), 2);
        c.borrar_entidad(l1);
        assert!(!c.puntos[a as usize].vivo, "a quedó sin uso");
        assert!(c.puntos[b as usize].vivo, "b sigue en l2");
        assert_eq!(c.vivas_restricciones().count(), 0, "la horizontal de l1 se fue con ella");
        c.compactar();
        assert_eq!(c.n_puntos, 2);
        assert_eq!(c.n_entidades, 1);
        let (x, y) = c.extremos(0).unwrap();
        assert_eq!((c.p(x), c.p(y)), (pt(10, 0), pt(10, 10)));
    }

    #[test]
    fn textos_para_grabar() {
        let c = croquis();
        let grabado = c.agregar_capa("GRABADO").unwrap();
        let p = c.agregar_punto(pt(10, 20)).unwrap();
        let t = c.agregar_texto(p, "HOLA", q(10), grabado).unwrap();
        assert_eq!(c.texto(t).unwrap().como_str(), "HOLA");
        // Mayúsculas de 10 mm sobre la línea base y = 20, desde x = 10.
        let (lo, hi) = c.caja().unwrap();
        let tol = Q64::de_fraccion(1, 100);
        assert!((lo.y - q(20)).abs() < tol && (hi.y - q(30)).abs() < tol, "{lo:?} {hi:?}");
        assert!(lo.x >= q(10) && hi.x > q(30) && hi.x < q(50), "{lo:?} {hi:?}");
        let mut n = 0;
        c.trazos(|tr, capa| {
            assert_eq!(capa, grabado);
            assert!(matches!(tr, Trazo::Linea { .. }));
            n += 1;
        });
        // H = 3 trazos, L = 2, A = 3 y la O en tramos de 12°.
        assert!(n > 30, "{n}");
        assert!(c.distancia_a(t, pt(25, 25)) == Q64::CERO, "adentro de la caja");
        assert_eq!(c.entidad_cercana(pt(25, 25), q(1)), Some(t));
        // Girado 90°: crece hacia arriba.
        c.texto_mut(t).unwrap().angulo = Q64::PI_2;
        let (lo, hi) = c.caja().unwrap();
        assert!((hi.x - q(10)).abs() < tol && (lo.x - q(0)).abs() < tol && hi.y > q(45), "{lo:?} {hi:?}");
        // Mover el punto mueve el texto; borrarlo libera la casilla.
        c.borrar_entidad(t);
        assert_eq!(c.casilla_texto_libre(), Some(0));
        assert!(!c.puntos[p as usize].vivo, "el punto quedó sin uso");
    }

    #[test]
    fn distancias_y_caja() {
        let c = croquis();
        let cc = c.agregar_punto(pt(0, 0)).unwrap();
        let a = c.agregar_punto(pt(10, 0)).unwrap();
        let b = c.agregar_punto(pt(0, 10)).unwrap();
        let arco = c.agregar_arco(cc, a, b, 0).unwrap();
        let (_, barrido) = c.angulos_arco(arco).unwrap();
        assert!((barrido - Q64::PI_2).abs() < Q64::de_fraccion(1, 1000));
        assert!(c.distancia_a(arco, pt(7, 7)) < q(1));
        assert!(c.distancia_a(arco, pt(-10, 0)) > q(10), "fuera del barrido mide a los extremos");
        let (lo, hi) = c.caja().unwrap();
        assert_eq!(lo, pt(0, 0));
        assert!((hi.x - q(10)).abs() < Q64::de_fraccion(1, 1000) && (hi.y - q(10)).abs() < Q64::de_fraccion(1, 1000));
        assert_eq!(distancia_segmento(pt(5, 3), pt(0, 0), pt(10, 0)), q(3));
        assert_eq!(proyectar_recta(pt(5, 3), pt(0, 0), pt(10, 0)), pt(5, 0));
    }
}
