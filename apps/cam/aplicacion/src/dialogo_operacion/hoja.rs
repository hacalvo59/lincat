//! Una hoja del diálogo: una tabla del catálogo con su director. El diálogo tiene varias (el
//! marco y una por grupo de páginas); cada una lleva lo suyo y se ubica, corre y dibuja igual.

use rustgraph_aspecto::Paleta;
use rustgraph_entrada_texto::linea::CampoLinea;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{Aplicacion, Director, Entrada, Relaciones, TensorWidget};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_render::Surface;

pub(super) const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

fn lugar(r: Rect) -> [Q64; 4] {
    [q(r.x as i64), q(r.y as i64), q(r.w as i64), q(r.h as i64)]
}

/// Las funciones que corrieron en una vuelta (sus nombres, en orden).
pub(super) struct Corrio {
    pub nombres: [&'static str; 8],
    pub n: usize,
}

impl Corrio {
    pub fn iter(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.nombres[..self.n].iter().copied()
    }
}

pub(super) struct Hoja<'a, const N: usize, const O: usize> {
    pub d: Director<'static, &'a mut [TensorWidget], N, O>,
    funciones: &'static [&'static str],
    /// La huella de los lugares de la última vez (se vuelven a poner solo si cambian).
    huella: u64,
}

impl<'a, const N: usize, const O: usize> Hoja<'a, N, O> {
    /// Carga la tabla en los tensores. Si no carga es una falla del programa (es fija y la
    /// prueban las pruebas): lo dice y para.
    pub fn cargar(tabla: &'static Relaciones<N, O>, funciones: &'static [&'static str], condiciones: &'static [&'static str], textos: &'static [&'static str], tensores: &'a mut [TensorWidget], nombre: &str) -> Self {
        let app = Aplicacion { funciones, condiciones, textos, paneles: &[], pantalla: [q(1920), q(1080)] };
        match Director::cargar(tabla, &app, tensores) {
            Ok(d) => Self { d, funciones, huella: 0 },
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("la hoja «{nombre}» del diálogo de la operación no se pudo cargar: {t}")
            }
        }
    }

    /// Pone cada pieza en su lugar, si algo cambió desde la última vez. `pie`: hasta dónde
    /// llegan las listas que se abren.
    pub fn ubicar(&mut self, pie: Rect, lugares: &[(u8, Rect)]) {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for v in [pie.x, pie.y, pie.w as i32, pie.h as i32].into_iter().chain(lugares.iter().flat_map(|(e, r)| [*e as i32, r.x, r.y, r.w as i32, r.h as i32])) {
            h = (h ^ v as u32 as u64).wrapping_mul(0x100_0000_01b3);
        }
        if h == self.huella {
            return;
        }
        self.huella = h;
        self.d.poner_pantalla([q(pie.right() as i64), q(pie.bottom() as i64)]);
        for &(e, r) in lugares {
            // Cada uno va suelto y las desplegables se corren: entra mientras quepa un renglón
            // de su lista.
            let _ = self.d.poner_lugar(e, lugar(r));
        }
    }

    /// Una vuelta con la entrada: qué funciones corrieron.
    pub fn vuelta(&mut self, e: &Entrada, condiciones: u128) -> Corrio {
        let s = self.d.vuelta(e, condiciones);
        let mut c = Corrio { nombres: [""; 8], n: 0 };
        for &f in s.funciones().iter().take(8) {
            if let Some(&nombre) = self.funciones.get(f as usize) {
                c.nombres[c.n] = nombre;
                c.n += 1;
            }
        }
        c
    }

    /// La opción elegida de la desplegable `e`.
    pub fn indice(&self, e: u8) -> usize {
        self.d.valor(e).map_or(0, |v| v.piso().max(0) as usize)
    }

    /// La desplegable `e` (con las opciones de la app) ofrece `n` y tiene elegida la `k`.
    pub fn elegir(&mut self, e: u8, n: usize, k: usize) {
        let renglones = self.d.tensor(e).map_or(0, |t| t.entero(c0::RENGLONES));
        if renglones != n as i64 || self.indice(e) != k {
            let _ = self.d.poner_cuantos(e, n, Some(k));
        }
    }

    pub fn casilla(&self, e: u8) -> bool {
        self.indice(e) != 0
    }

    pub fn marcar(&mut self, e: u8, si: bool) {
        if self.casilla(e) != si {
            let _ = self.d.poner_valor(e, q(si as i64));
        }
    }

    pub fn linea(&self, e: u8) -> CampoLinea {
        self.d.linea(e).unwrap_or_else(CampoLinea::nuevo)
    }

    pub fn poner(&mut self, e: u8, texto: &str) {
        // Los números y los comentarios son cortos: siempre entran.
        let _ = self.d.poner_texto(e, texto);
    }

    pub fn enfocar(&mut self, e: u8) {
        if !self.d.enfocar(e) {
            self.d.sin_foco();
        }
    }

    /// ¿Hay una lista desplegable abierta?
    pub fn lista_abierta(&self) -> bool {
        (0..N as u8).any(|e| self.d.tensor(e).is_some_and(|t| t.bits(c0::ESTADO) & estado::ABIERTO != 0))
    }

    /// Le da el foco a la pieza visible que está en (x, y) y lo puede tener (pruebas: lo que
    /// haría el Tab hasta llegar a ella).
    #[cfg(test)]
    pub fn enfocar_en(&mut self, x: i64, y: i64) -> bool {
        let e = (0..N as u8).find(|&e| {
            let visible = self.d.tensor(e).is_some_and(|t| t.visible());
            let adentro = self.d.lugar(e).is_some_and(|[lx, ly, w, h]| x >= lx && x < lx + w && y >= ly && y < ly + h);
            visible && adentro && self.d.enfocar(e)
        });
        e.is_some()
    }

    /// Las piezas que se ven fuera de `area` o en el lugar de partida, [`CERO`] (no se pudieron
    /// ubicar).
    #[cfg(test)]
    pub fn mal_ubicadas(&self, area: Rect) -> usize {
        let (ax, ay, ar, ab) = (area.x as i64, area.y as i64, area.right() as i64, area.bottom() as i64);
        (0..N as u8)
            .filter(|&e| self.d.tensor(e).is_some_and(|t| t.visible()))
            .filter(|&e| self.d.lugar(e).is_none_or(|[x, y, w, h]| [x, y, w, h] == [0, 0, 200, 32] || x < ax || y < ay || x + w > ar || y + h > ab))
            .count()
    }

    /// Lo que se ve de cada pieza (para pedir dibujar solo si cambió algo).
    pub fn foto(&self) -> u64 {
        let visto = (estado::ENCIMA | estado::PRESIONADO | estado::ACTIVO | estado::ABIERTO | estado::FOCO) as u128;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for e in 0..N as u8 {
            if let Some(t) = self.d.tensor(e) {
                for v in [(t.bits(c0::ESTADO) as u128 & visto) as u64, t.entero(c0::MARCADO) as u64, t.visible() as u64] {
                    h = (h ^ v).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
        h
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta, textos: &[&str], renglones: &dyn Renglones) {
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, textos, renglones);
    }

    pub fn dibujar_listas(&self, s: &Surface, p: &Paleta, textos: &[&str], renglones: &dyn Renglones) {
        rustgraph_interfaz::capas::dibujar_listas_con(s, p, &self.d, textos, renglones);
    }
}

// ── Para declarar las tablas ─────────────────────────────────────────

use rustgraph_catalogo::{variante, widget};
use rustgraph_logica::{declarar, Lugar};

/// Donde se declara todo (en marcha, el lugar de verdad lo pone `ubicar`).
pub(super) const CERO: Lugar = Lugar::En([Q64(0), Q64(0), q(200), q(32)]);

/// Una etiqueta con su texto (`ver` vacío: siempre a la vista).
pub(super) const fn etiqueta<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, texto: &'static str, var: u8, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::ETIQUETA, texto, CERO, ""));
    if var != variante::NORMAL {
        declarar(r.variante(var));
    }
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

/// Una etiqueta que dice un texto de la app.
pub(super) const fn texto_app<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, texto: &'static str, var: u8, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::ETIQUETA, "", CERO, ""));
    declarar(r.titulo_de(texto));
    if var != variante::NORMAL {
        declarar(r.variante(var));
    }
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

/// Un campo de una línea.
pub(super) const fn linea<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::LINEA, "", CERO, ""));
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

/// Una lista desplegable con las opciones de la app.
pub(super) const fn desplegable<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, nombre: &'static str, destino: &'static str, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::DESPLEGABLE, nombre, CERO, destino));
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

pub(super) const fn casilla<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, destino: &'static str, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::CASILLA, "", CERO, destino));
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

pub(super) const fn boton<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, texto: &'static str, destino: &'static str, var: u8, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::BOTON, texto, CERO, destino));
    if var != variante::NORMAL {
        declarar(r.variante(var));
    }
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

/// Una lista con las filas de la app.
pub(super) const fn lista<const N: usize, const O: usize>(r: &mut Relaciones<N, O>, destino: &'static str, ver: &'static str) -> u8 {
    let e = declarar(r.agregar(widget::LISTA, "", CERO, destino));
    if !ver.is_empty() {
        declarar(r.ver(ver));
    }
    e
}

/// El lugar de un texto chico que empieza en (x, y).
pub(super) fn chico(x: i32, y: i32, t: &str) -> Rect {
    Rect::new(x, y, ancho_texto_con(t, &Fuente::PEQUENA).max(1), Fuente::PEQUENA.alto)
}

/// El lugar de un texto chico que termina en `derecha`.
pub(super) fn chico_a_la_izquierda(derecha: i32, y: i32, t: &str) -> Rect {
    let w = ancho_texto_con(t, &Fuente::PEQUENA).max(1);
    Rect::new(derecha - w as i32, y, w, Fuente::PEQUENA.alto)
}

/// El lugar de un texto chico (de la app: cambia) de `x` hasta `derecha`.
pub(super) fn renglon(x: i32, y: i32, derecha: i32) -> Rect {
    Rect::new(x, y, (derecha - x).max(1) as u32, Fuente::PEQUENA.alto)
}

use rustgraph_texto::{ancho_texto_con, Fuente};
