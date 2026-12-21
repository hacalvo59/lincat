//! Las pestañas de los archivos abiertos: un widget del catálogo (`pestanas`), declarado en
//! [`PESTANAS`]. El tensor guarda el estado (cuál está elegida, desde cuál se ve, cuál tiene el
//! puntero, cuál se arrastra); los títulos son de la app, como dice la norma, y viven acá con el
//! número de la ranura de cada archivo y si tiene cambios sin guardar. Cada vez que cambian se
//! le dan al director (`poner_renglones`), que los mide.
//!
//! Elegir una avisa «elegir»; su «×» o el botón del medio, «cerrar» (el IDE decide: pregunta si
//! guarda); arrastrarla a otro lugar la mueve, y acá se mueven sus datos igual.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::{AccionPestana, ALTO_PESTANAS};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

/// Cuántos archivos pueden estar abiertos a la vez.
pub const MAX_PESTANAS: usize = 32;
/// El título más largo (en bytes); uno más largo se corta y lleva «…».
pub const MAX_TITULO: usize = 64;
const _: () = assert!(MAX_PESTANAS <= rustgraph_logica::pestanas::MAX_PESTANAS, "el director las mide todas");

/// Donde se declaran: un lugar cualquiera; al usarlas pasan al de verdad.
const LUGAR: [Q64; 4] = [Q64(0), Q64(0), Q64(800 << 64), Q64((ALTO_PESTANAS as i128) << 64)];

/// Las pestañas del editor.
pub static PESTANAS: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PESTANAS, "Archivos", Lugar::En(LUGAR), "elegir"));
    declarar(r.al(aviso::CERRAR, "cerrar"));
    declarar(r.al(aviso::MOVIDO, "mover"));
    r
};

const FUNCIONES: [&str; 3] = ["elegir", "cerrar", "mover"];
const ELEGIR: u16 = 0;
const CERRAR: u16 = 1;
const MOVER: u16 = 2;

#[derive(Clone, Copy)]
struct Pestana {
    titulo: [u8; MAX_TITULO],
    n: u8,
    dato: u32,
}

const VACIA: Pestana = Pestana { titulo: [0; MAX_TITULO], n: 0, dato: 0 };

/// Las pestañas del editor: el director con su tensor y los títulos de la app.
pub struct PestanasIde {
    d: Director<'static, [TensorWidget; 1], 1, 0>,
    p: [Pestana; MAX_PESTANAS],
    n: usize,
    /// Bit i: la pestaña i tiene cambios sin guardar.
    modificadas: u32,
    /// Donde están ahora (el lugar del tensor).
    lugar: Rect,
}

impl PestanasIde {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevas() -> PestanasIde {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [LUGAR[2], Q64(800 << 64)] };
        let d = match Director::cargar(&PESTANAS, &app, [TensorWidget::nuevo()]) {
            Ok(d) => d,
            // La tabla es fija y la prueban las pruebas: si falla acá es una falla del IDE.
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("las pestañas del IDE no se pudieron cargar: {t}")
            }
        };
        PestanasIde { d, p: [VACIA; MAX_PESTANAS], n: 0, modificadas: 0, lugar: Rect::new(0, 0, 800, ALTO_PESTANAS as u32) }
    }

    /// Cuántas hay.
    pub const fn cantidad(&self) -> usize {
        self.n
    }

    /// La elegida (si hay alguna).
    pub fn activa(&self) -> Option<usize> {
        self.d.elegido(0).filter(|&i| i < self.n)
    }

    /// Elige la pestaña `i` (y la trae a la vista).
    pub fn elegir(&mut self, i: usize) {
        if i < self.n {
            self.subir(Some(i));
        }
    }

    /// Agrega una pestaña (queda elegida). `None` si ya hay [`MAX_PESTANAS`]. El título se corta en
    /// [`MAX_TITULO`] bytes (sin romper una letra) y lleva «…».
    pub fn agregar(&mut self, titulo: &str, dato: u32) -> Option<usize> {
        if self.n == MAX_PESTANAS {
            return None;
        }
        let i = self.n;
        self.p[i] = Pestana { dato, ..VACIA };
        self.modificadas &= !(1 << i);
        self.n += 1;
        self.guardar_titulo(i, titulo);
        self.subir(Some(i));
        Some(i)
    }

    /// Saca la pestaña `i`; la elegida pasa a la de al lado.
    pub fn quitar(&mut self, i: usize) {
        if i >= self.n {
            return;
        }
        let activa = self.activa().unwrap_or(0);
        self.p.copy_within(i + 1..self.n, i);
        let abajo = self.modificadas & ((1 << i) - 1);
        self.modificadas = abajo | ((self.modificadas >> 1) & !((1 << i) - 1));
        self.n -= 1;
        let activa = if activa > i || activa >= self.n { activa.saturating_sub(1) } else { activa };
        self.subir((self.n > 0).then_some(activa));
    }

    /// Le cambia el título a la pestaña `i`.
    pub fn poner_titulo(&mut self, i: usize, titulo: &str) {
        if i < self.n {
            self.guardar_titulo(i, titulo);
            self.subir(self.activa());
        }
    }

    /// El título de la pestaña `i`.
    pub fn titulo(&self, i: usize) -> &str {
        if i >= self.n {
            return "";
        }
        core::str::from_utf8(&self.p[i].titulo[..self.p[i].n as usize]).unwrap_or("?")
    }

    /// Marca si la pestaña `i` tiene cambios sin guardar.
    pub fn marcar_modificada(&mut self, i: usize, si: bool) {
        if i >= self.n || self.modificada(i) == si {
            return;
        }
        self.modificadas ^= 1 << i;
        self.subir(self.activa());
    }

    /// ¿Tiene cambios sin guardar?
    pub fn modificada(&self, i: usize) -> bool {
        i < self.n && self.modificadas & (1 << i) != 0
    }

    /// El número de la app guardado en la pestaña `i`.
    pub fn dato(&self, i: usize) -> Option<u32> {
        (i < self.n).then(|| self.p[i].dato)
    }

    /// La pestaña que tiene el dato `d`.
    pub fn buscar_dato(&self, d: u32) -> Option<usize> {
        self.p[..self.n].iter().position(|x| x.dato == d)
    }

    /// Le pasa lo del ratón (las teclas son del editor), con las pestañas en `area`. Dice qué
    /// pidieron: elegir una o cerrarla (la que se arrastró ya quedó movida, con sus datos).
    pub fn procesar(&mut self, ev: &Evento, area: Rect, puntero: Point2D, teclado: &Teclado) -> Option<AccionPestana> {
        if matches!(ev, Evento::TeclaPresionada(_) | Evento::TeclaLiberada(_)) {
            return None;
        }
        self.acomodar(area);
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), 0);
        let mut accion = None;
        for &f in s.funciones() {
            match f {
                ELEGIR => accion = self.activa().map(AccionPestana::Elegir),
                CERRAR => accion = self.d.pedido(0).filter(|&i| i < self.n).map(AccionPestana::Cerrar),
                MOVER => {
                    if let (Some(de), Some(a)) = (self.d.movido_de(0), self.d.pedido(0)) {
                        self.mover(de, a);
                    }
                }
                _ => {}
            }
        }
        accion
    }

    /// Las dibuja en `area`.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.acomodar(area);
        let mut titulos = [""; MAX_PESTANAS];
        for (i, t) in titulos.iter_mut().enumerate().take(self.n) {
            *t = core::str::from_utf8(&self.p[i].titulo[..self.p[i].n as usize]).unwrap_or("?");
        }
        rustgraph_interfaz::capas::dibujar_todos_con(s, p, &self.d, &[], &&titulos[..self.n]);
    }

    /// La pestaña `de` pasó al lugar `a` (el tensor ya la movió): sus datos van igual.
    fn mover(&mut self, de: usize, a: usize) {
        if de >= self.n || a >= self.n || de == a {
            return;
        }
        let x = self.p[de];
        let m = self.modificada(de);
        if de < a {
            self.p.copy_within(de + 1..=a, de);
        } else {
            self.p.copy_within(a..de, a + 1);
        }
        self.p[a] = x;
        // Las marcas se corren igual que los títulos.
        let mut bits = 0u32;
        let mut k = 0;
        for i in 0..self.n {
            if i == de {
                continue;
            }
            if k == a {
                k += 1;
            }
            bits |= (self.modificadas >> i & 1) << k;
            k += 1;
        }
        self.modificadas = bits | (m as u32) << a;
    }

    fn guardar_titulo(&mut self, i: usize, titulo: &str) {
        if titulo.len() <= MAX_TITULO {
            self.p[i].titulo[..titulo.len()].copy_from_slice(titulo.as_bytes());
            self.p[i].n = titulo.len() as u8;
            return;
        }
        // No entra: lo que entra y «…» al final, para que se vea que falta algo.
        const PUNTOS: &str = "…";
        let mut n = MAX_TITULO - PUNTOS.len();
        while !titulo.is_char_boundary(n) {
            n -= 1;
        }
        self.p[i].titulo[..n].copy_from_slice(&titulo.as_bytes()[..n]);
        self.p[i].titulo[n..n + PUNTOS.len()].copy_from_slice(PUNTOS.as_bytes());
        self.p[i].n = (n + PUNTOS.len()) as u8;
    }

    /// Les da los títulos al director (los mide) con la elegida.
    fn subir(&mut self, elegida: Option<usize>) {
        let mut titulos = [""; MAX_PESTANAS];
        for (i, t) in titulos.iter_mut().enumerate().take(self.n) {
            *t = core::str::from_utf8(&self.p[i].titulo[..self.p[i].n as usize]).unwrap_or("?");
        }
        // Son a lo sumo MAX_PESTANAS (menos de las que mide el director) y el widget es de
        // pestañas: no puede fallar.
        let r = self.d.poner_renglones(0, &titulos[..self.n], self.modificadas as u128, elegida);
        debug_assert!(r.is_ok(), "las pestañas entran en el director");
    }

    /// Si cambió su lugar (se movió un divisor), pasan al nuevo y traen la elegida.
    fn acomodar(&mut self, area: Rect) {
        if area == self.lugar {
            return;
        }
        let q = |v: i64| Q64::de_entero(v);
        if self.d.poner_lugar(0, [q(area.x as i64), q(area.y as i64), q(area.w as i64), q(area.h as i64)]).is_ok() {
            self.lugar = area;
            // Con otro ancho entran otras: la elegida tiene que seguir a la vista.
            self.subir(self.activa());
        }
    }
}

impl Default for PestanasIde {
    fn default() -> Self {
        Self::nuevas()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_teclado::Distribucion;
    extern crate std;

    /// Corridas, para probar que siguen a su lugar.
    const AREA: Rect = Rect::new(250, 74, 600, ALTO_PESTANAS as u32);

    #[derive(Copy, Clone)]
    enum Paso {
        Mover(i32),
        Clic(i32),
        Soltar(i32),
        Medio(i32),
        Rueda(i32),
    }

    /// Lo que pide cada suceso, la elegida y el orden después de cada caso; y lo que se ve cambia
    /// con el puntero encima y con los cambios sin guardar.
    #[test]
    fn piden_lo_suyo_y_se_ven() {
        let (ancho, alto) = (900u32, 120u32);
        let pintar = |p: &Paleta, f: &mut dyn FnMut(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.vista);
            f(&s);
            px
        };
        const TRES: &[&str] = &["main.rs", "lib.rs", "Cargo.toml"];
        const VEINTE: &[&str] = &["archivo_largo.rs"; 20];
        let fin: &[&str] = &["lib.rs", "Cargo.toml", "main.rs"];
        // Con tres: main.rs 0..97, lib.rs 97..181 (desde el borde del área).
        type Caso<'c> = (&'c str, &'c [&'c str], u32, &'c [Paso], Option<AccionPestana>, usize, &'c [&'c str]);
        let casos: &[Caso] = &[
            ("quietas", TRES, 0, &[], None, 2, TRES),
            ("puntero sobre «main.rs»", TRES, 0, &[Paso::Mover(20)], None, 2, TRES),
            ("puntero sobre la «×» de «lib.rs»", TRES, 0, &[Paso::Mover(170)], None, 2, TRES),
            ("clic en «main.rs»", TRES, 0, &[Paso::Mover(20), Paso::Clic(20), Paso::Soltar(20)], Some(AccionPestana::Elegir(0)), 0, TRES),
            ("apretar la «×» (cierra al soltar)", TRES, 0, &[Paso::Mover(170), Paso::Clic(170)], Some(AccionPestana::Elegir(2)), 2, TRES),
            ("«lib.rs» con cambios y el puntero encima", TRES, 0b10, &[Paso::Mover(120)], None, 2, TRES),
            ("arrastrar «main.rs» al final", TRES, 0b1, &[Paso::Mover(20), Paso::Clic(20), Paso::Mover(250), Paso::Soltar(250)], Some(AccionPestana::Elegir(0)), 2, fin),
            ("botón del medio", TRES, 0, &[Paso::Medio(20)], Some(AccionPestana::Cerrar(0)), 2, TRES),
            ("veinte: la elegida, la última", VEINTE, 0, &[], None, 19, &VEINTE[..3]),
            ("veinte: la flecha izquierda", VEINTE, 0, &[Paso::Mover(560), Paso::Clic(560), Paso::Soltar(560)], None, 19, &VEINTE[..3]),
            ("veinte: la rueda", VEINTE, 0, &[Paso::Mover(100), Paso::Rueda(3)], None, 19, &VEINTE[..3]),
        ];
        let t = Teclado::nuevo(Distribucion::Us);
        let p = Paleta::oscura();
        let mut vistas = std::vec::Vec::new();
        for (caso, titulos, cambios, pasos, pide, elegida, orden) in casos {
            let mut n = PestanasIde::nuevas();
            for (k, x) in titulos.iter().enumerate() {
                n.agregar(x, k as u32).unwrap();
                n.marcar_modificada(k, cambios & (1 << k) != 0);
            }
            let mut pedido = None;
            for &paso in pasos.iter() {
                let y = AREA.y + 15;
                let ev = match paso {
                    Paso::Mover(x) => Evento::MouseMove(Point2D::new(AREA.x + x, y)),
                    Paso::Clic(x) => Evento::MouseClick(Point2D::new(AREA.x + x, y)),
                    Paso::Soltar(x) => Evento::MouseSuelto(Point2D::new(AREA.x + x, y)),
                    Paso::Medio(x) => Evento::MouseMedio(Point2D::new(AREA.x + x, y)),
                    Paso::Rueda(r) => Evento::Rueda(r),
                };
                let puntero = match ev {
                    Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) | Evento::MouseMedio(p) => p,
                    _ => Point2D::new(AREA.x + 100, y),
                };
                pedido = n.procesar(&ev, AREA, puntero, &t).or(pedido);
            }
            assert_eq!(pedido, *pide, "{caso}: lo que pide");
            assert_eq!(n.activa(), Some(*elegida), "{caso}: la elegida");
            for (k, x) in orden.iter().enumerate() {
                assert_eq!(n.titulo(k), *x, "{caso}: la pestaña {k}");
            }
            vistas.push(pintar(&p, &mut |s| n.dibujar(s, &p, AREA)));
        }
        assert!(vistas[1] != vistas[0], "el puntero encima se ve");
        assert!(vistas[5] != vistas[1], "los cambios sin guardar se ven");
        assert!(vistas[9] != vistas[8], "la flecha corre las pestañas");
    }

    #[test]
    fn los_datos_siguen_a_cada_pestana() {
        let mut n = PestanasIde::nuevas();
        assert_eq!(n.activa(), None);
        for (k, x) in ["a.rs", "b.rs", "c.rs", "d.rs"].iter().enumerate() {
            assert_eq!(n.agregar(x, 10 + k as u32), Some(k), "la nueva queda elegida");
            assert_eq!(n.activa(), Some(k));
        }
        n.marcar_modificada(1, true);
        n.marcar_modificada(3, true);
        // Sacar una de antes de la elegida: la elegida sigue siendo la misma.
        n.quitar(0);
        assert_eq!((n.cantidad(), n.activa(), n.titulo(0), n.dato(2)), (3, Some(2), "b.rs", Some(13)));
        assert!(n.modificada(0) && !n.modificada(1) && n.modificada(2), "las marcas se corren");
        // Sacar la elegida, la última: pasa a la de al lado.
        n.quitar(2);
        assert_eq!((n.activa(), n.buscar_dato(13)), (Some(1), None));
        n.poner_titulo(0, "otro.rs");
        assert_eq!(n.titulo(0), "otro.rs");
        // Un título largo se corta sin romper una letra y lleva «…».
        let largo = "ñ".repeat(40);
        n.poner_titulo(1, &largo);
        assert!(n.titulo(1).ends_with('…') && n.titulo(1).len() <= MAX_TITULO);
        // Llenas: lo dice.
        while n.cantidad() < MAX_PESTANAS {
            n.agregar("x", 0).unwrap();
        }
        assert_eq!(n.agregar("una más", 0), None);
        // Las teclas no son suyas.
        let t = Teclado::nuevo(Distribucion::Us);
        assert_eq!(n.procesar(&Evento::TeclaPresionada(rustgraph_teclado::codigo::TAB), AREA, Point2D::new(0, 0), &t), None);
    }
}
