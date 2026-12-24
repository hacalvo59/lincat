//! El marco de la ventana en el escritorio, con la forma de las ventanas de GNOME: la barra de
//! título con el título al medio y el botón redondo de cerrar, las esquinas redondeadas y la
//! sombra. El escritorio solo proyecta lo que le damos (no le pone marco ni estilo a la
//! ventana): el marco lo dibuja RustGraph, con los colores de la app.
//!
//! ```text
//!        sombra (SOMBRA px, transparente, no recibe clics)
//!    ╭────────────────────────────────────────────────────╮
//!    │                 RustGraph: robot               (✕) │  ← la barra (BARRA px)
//!    ├────────────────────────────────────────────────────┤  ← raya fina
//!    │                                                    │
//!    │              lo de la app (contenido)              │
//!    │                                                    │
//!    ╰────────────────────────────────────────────────────╯  ← esquinas de RADIO px
//! ```
//!
//! Apretar en la barra arrastra la ventana; el botón derecho abre el menú del escritorio
//! (minimizar, mover, siempre encima…); cerrar actúa al soltar encima.
//!
//! La memoria del escritorio lleva transparencia (color ya multiplicado por su opacidad): la
//! sombra se pinta una sola vez en cada búfer (no cambia nunca) y en cada cuadro solo se
//! vuelve opaca la ventana y se recortan sus cuatro esquinas.

use bus::Evento;
use motor::Point2D;
use motor::Rect;
use rustgraph_aspecto::Paleta;
use rustgraph_render::Rgb;
use rustgraph_render::Surface;
use rustgraph_texto::Fuente;

/// El alto de la barra de título, con su raya de abajo.
pub const BARRA: u32 = 47;
/// El margen alrededor de la ventana para la sombra.
pub const SOMBRA: u32 = 28;
/// El radio de las esquinas.
const RADIO: i32 = 12;
/// El botón de cerrar: su radio y la distancia de su centro al borde derecho.
const RADIO_CERRAR: i32 = 12;
const CERRAR_DESDE_DERECHA: i32 = 23;
/// La mitad de la cruz del botón de cerrar.
const CRUZ: i32 = 4;
/// Lo que se puede tocar alrededor del botón (más que el dibujo, como en GNOME).
const TOQUE_CERRAR: i32 = 18;
/// La sombra: cuánto se aleja de la ventana, qué tan oscura empieza y cuánto baja.
const ALCANCE_SOMBRA: i32 = 22;
const OSCURA_SOMBRA: u32 = 96;
const BAJA_SOMBRA: i32 = 3;
/// La raya fina que rodea la ventana (dentro de la sombra), de 255.
const CONTORNO: u32 = 64;
/// Las medidas finas van en dieciseisavos de píxel (para suavizar los bordes en enteros).
const FINO: i32 = 16;

/// Qué hay bajo el puntero.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Zona {
    /// Lo de la app, con el punto ya en sus coordenadas.
    Contenido(Point2D),
    /// La barra de título (se arrastra).
    Barra,
    /// El botón de cerrar.
    Cerrar,
}

/// Lo que pide el marco al tocarlo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    /// Nada: el evento era del marco y ya se atendió.
    Nada,
    /// El evento es de la app: va a la puerta (con el punto corrido a sus coordenadas).
    App(Evento),
    /// Que el escritorio mueva la ventana con el ratón.
    Arrastrar,
    /// Que el escritorio abra su menú de la ventana en este punto.
    Menu(Point2D),
    /// Cerrar la app.
    Cerrar,
}

/// El marco: su tamaño, dónde está el puntero y qué se apretó.
pub struct Marco {
    /// El ancho y el alto de lo de la app.
    contenido: (u32, u32),
    /// El puntero está sobre el botón de cerrar (se resalta).
    sobre_cerrar: bool,
    /// Se apretó el botón de cerrar: cierra si se suelta encima.
    apretado: bool,
    /// Se apretó dentro de lo de la app: hasta soltar, todo va a la app (un deslizador que se
    /// arrastra puede pasar por encima de la barra).
    arrastre_app: bool,
    /// Dónde está el puntero, si está sobre el marco (el marco dibuja el puntero ahí).
    puntero: Option<Point2D>,
    /// La ventana es la de adelante.
    activa: bool,
    /// Algo del marco cambió y hay que dibujarlo.
    cambio: bool,
}

impl Marco {
    /// El marco para lo de la app de `contenido` (ancho × alto).
    pub const fn nuevo(contenido: (u32, u32)) -> Self {
        Self { contenido, sobre_cerrar: false, apretado: false, arrastre_app: false, puntero: None, activa: true, cambio: true }
    }

    /// El tamaño de la ventana, con la barra (sin la sombra).
    pub const fn ventana(&self) -> (u32, u32) {
        (self.contenido.0, self.contenido.1 + BARRA)
    }

    /// El rectángulo de lo de la app dentro de la ventana.
    pub const fn rect_contenido(&self) -> Rect {
        Rect::new(0, BARRA as i32, self.contenido.0, self.contenido.1)
    }

    /// ¿Hay que dibujar el marco de nuevo?
    pub const fn cambio(&self) -> bool {
        self.cambio
    }

    /// La ventana pasó adelante o atrás.
    pub fn poner_activa(&mut self, activa: bool) {
        if self.activa != activa {
            self.activa = activa;
            self.cambio = true;
        }
    }

    /// El centro del botón de cerrar.
    const fn centro_cerrar(&self) -> (i32, i32) {
        (self.contenido.0 as i32 - CERRAR_DESDE_DERECHA, (BARRA as i32 - 1) / 2)
    }

    /// Qué hay en el punto `p` de la ventana.
    pub fn zona(&self, p: Point2D) -> Zona {
        let c = self.rect_contenido();
        if p.x >= c.x && p.x < c.x + c.w as i32 && p.y >= c.y && p.y < c.y + c.h as i32 {
            return Zona::Contenido(Point2D::new(p.x - c.x, p.y - c.y));
        }
        let (cx, cy) = self.centro_cerrar();
        if (p.x - cx).abs() <= TOQUE_CERRAR && (p.y - cy).abs() <= TOQUE_CERRAR {
            return Zona::Cerrar;
        }
        Zona::Barra
    }

    /// El evento del escritorio, repartido: lo que es de la app va corrido a sus coordenadas.
    pub fn evento(&mut self, e: &Evento) -> Pedido {
        let Some(p) = punto(e) else {
            return Pedido::App(*e);
        };
        let c = self.rect_contenido();
        let en_app = Point2D::new(p.x - c.x, p.y - c.y);
        // Mientras se arrastra algo de la app, todo es de la app (aunque pase por la barra).
        if self.arrastre_app {
            if matches!(e, Evento::MouseSuelto(_) | Evento::MouseMedioSuelto(_)) {
                self.arrastre_app = false;
            }
            return Pedido::App(con_punto(e, en_app));
        }
        // El puntero salió de la ventana: nada queda resaltado.
        if p == wayland::FUERA {
            self.salir_del_marco();
            return Pedido::App(*e);
        }
        let zona = self.zona(p);
        if let Zona::Contenido(q) = zona {
            self.salir_del_marco();
            if matches!(e, Evento::MouseClick(_) | Evento::MouseMedio(_)) {
                self.arrastre_app = true;
            }
            return Pedido::App(con_punto(e, q));
        }
        // Sobre el marco: la app deja de ver el puntero (nada suyo queda resaltado).
        let primera_vez = self.puntero.is_none();
        self.puntero = Some(p);
        self.sobre_cerrar = zona == Zona::Cerrar;
        self.cambio = true;
        match (e, zona) {
            (Evento::MouseClick(_), Zona::Cerrar) => {
                self.apretado = true;
                Pedido::Nada
            }
            (Evento::MouseClick(_), _) => Pedido::Arrastrar,
            (Evento::MouseAuxClick(_), Zona::Barra) => Pedido::Menu(p),
            (Evento::MouseSuelto(_), _) => {
                let apretado = core::mem::replace(&mut self.apretado, false);
                if apretado && zona == Zona::Cerrar { Pedido::Cerrar } else { Pedido::Nada }
            }
            (Evento::MouseMove(_), _) if primera_vez => Pedido::App(Evento::MouseMove(wayland::FUERA)),
            _ => Pedido::Nada,
        }
    }

    /// El puntero volvió a lo de la app o se fue: el marco deja de resaltar y de dibujarlo.
    fn salir_del_marco(&mut self) {
        if self.puntero.is_some() || self.sobre_cerrar || self.apretado {
            self.puntero = None;
            self.sobre_cerrar = false;
            self.apretado = false;
            self.cambio = true;
        }
    }

    /// Dibuja la barra en la ventana `s` (lo de la app ya está dibujado abajo).
    pub fn dibujar(&mut self, s: &Surface, paleta: &Paleta, titulo: &str) {
        let (ancho, _) = self.ventana();
        let fondo = if self.activa { paleta.cabecera } else { paleta.cabecera_inactiva };
        s.fill_rect(Rect::new(0, 0, ancho, BARRA - 1), fondo);
        s.fill_rect(Rect::new(0, BARRA as i32 - 1, ancho, 1), mezclar(fondo, Rgb::new(0, 0, 0), 60));
        // El título, en negrita y al medio (si no entra, se corta antes del botón).
        let color = if self.activa { paleta.texto } else { paleta.texto_tenue };
        let fuente = &Fuente::NEGRITA;
        let lugar = ancho as i32 - 4 * CERRAR_DESDE_DERECHA;
        let titulo = rustgraph_texto::lo_que_entra(titulo, lugar, fuente);
        let w = rustgraph_texto::ancho_texto_con(titulo, fuente) as i32;
        let y = (BARRA as i32 - 1 - fuente.alto as i32) / 2;
        rustgraph_texto::dibujar_texto_con(s, (ancho as i32 - w) / 2, y, titulo, fuente, color);
        // El botón de cerrar: un círculo apenas marcado, más fuerte bajo el puntero.
        let centro = self.centro_cerrar();
        let marca = match (self.sobre_cerrar, self.apretado) {
            (true, true) => 76,
            (true, false) => 40,
            _ => 26,
        };
        s.disco(centro, RADIO_CERRAR, paleta.texto, marca);
        let (cx, cy) = centro;
        s.trazo((cx - CRUZ, cy - CRUZ), (cx + CRUZ, cy + CRUZ), 2, color, 255);
        s.trazo((cx - CRUZ, cy + CRUZ), (cx + CRUZ, cy - CRUZ), 2, color, 255);
        // El puntero, si está sobre el marco (adentro lo dibuja la app).
        if let Some(p) = self.puntero {
            rustgraph_interfaz::dibujar_puntero(s, p);
        }
        self.cambio = false;
    }
}

/// La forma de la ventana dentro del búfer: el búfer mide `ancho` × `alto`, con el margen de
/// la sombra alrededor de la ventana.
#[derive(Copy, Clone, Debug)]
pub struct Forma {
    /// El ancho y el alto del búfer entero.
    pub ancho: u32,
    pub alto: u32,
    /// El margen de la sombra por cada lado.
    pub margen: u32,
}

impl Forma {
    /// ¿Qué tan fuera de la ventana redondeada está el centro del píxel (x, y) del búfer, con la
    /// ventana bajada `baja` píxeles? En dieciseisavos de píxel; negativo es adentro.
    fn distancia(&self, x: i32, y: i32, baja: i32) -> i32 {
        let m = self.margen as i32;
        let (w, h) = (self.ancho as i32 - 2 * m, self.alto as i32 - 2 * m);
        // Todo en dieciseisavos, desde el centro de la ventana.
        let px = (x - m) * FINO + FINO / 2 - w * FINO / 2;
        let py = (y - m - baja) * FINO + FINO / 2 - h * FINO / 2;
        let r = RADIO * FINO;
        let qx = (px.abs() - (w * FINO / 2 - r)).max(0) as i64;
        let qy = (py.abs() - (h * FINO / 2 - r)).max(0) as i64;
        // Fuera de las esquinas: la distancia al lado más cercano.
        if qx == 0 || qy == 0 {
            return (px.abs() - w * FINO / 2).max(py.abs() - h * FINO / 2);
        }
        raiz(qx * qx + qy * qy) as i32 - r
    }

    /// La opacidad de la sombra (y de la raya fina) en el píxel (x, y) del búfer, de 255.
    fn sombra(&self, x: i32, y: i32) -> u32 {
        let alcance = ALCANCE_SOMBRA * FINO;
        let d = self.distancia(x, y, BAJA_SOMBRA).max(0);
        let falta = (alcance - d).max(0) as u32;
        let a = OSCURA_SOMBRA * falta * falta / (alcance as u32 * alcance as u32);
        // La raya fina, en el primer píxel de afuera.
        let d0 = self.distancia(x, y, 0);
        let raya = if d0 > 0 { CONTORNO * (FINO - d0).clamp(0, FINO) as u32 / FINO as u32 } else { 0 };
        a + raya * (255 - a) / 255
    }

    /// Cuánto del píxel (x, y) cubre la ventana redondeada, de 0 a [`FINO`].
    fn cubre(&self, x: i32, y: i32) -> u32 {
        (FINO / 2 - self.distancia(x, y, 0)).clamp(0, FINO) as u32
    }

    /// Pinta la sombra en todo el margen del búfer `px` (una vez por búfer: no cambia).
    pub fn pintar_sombra(&self, px: &mut [u32]) {
        let m = self.margen as i32;
        let (w, h) = (self.ancho as i32, self.alto as i32);
        for y in 0..h {
            let fila = &mut px[(y * w) as usize..((y + 1) * w) as usize];
            for (x, p) in fila.iter_mut().enumerate() {
                let x = x as i32;
                let adentro = x >= m && x < w - m && y >= m && y < h - m;
                if !adentro {
                    *p = self.sombra(x, y) << 24;
                }
            }
        }
    }

    /// Vuelve opaca la ventana del búfer `px` (lo dibujado no trae opacidad) y redondea sus
    /// cuatro esquinas sobre la sombra. En cada cuadro, después de dibujar.
    pub fn opacar(&self, px: &mut [u32]) {
        let m = self.margen as usize;
        let (w, h) = (self.ancho as usize, self.alto as usize);
        for y in m..h - m {
            for p in &mut px[y * w + m..y * w + w - m] {
                *p |= 0xFF00_0000;
            }
        }
        let r = RADIO as usize;
        let (izq, der, arr, aba) = (m, w - m - r, m, h - m - r);
        for (x0, y0) in [(izq, arr), (der, arr), (izq, aba), (der, aba)] {
            for y in y0..y0 + r {
                for x in x0..x0 + r {
                    let c = self.cubre(x as i32, y as i32);
                    if c == FINO as u32 {
                        continue;
                    }
                    let p = &mut px[y * w + x];
                    let s = self.sombra(x as i32, y as i32);
                    *p = mezclar_premultiplicado(*p, s << 24, c);
                }
            }
        }
    }
}

/// El píxel `color` (opaco) sobre `sombra` (negra, con su opacidad), cubriendo `c` de [`FINO`].
const fn mezclar_premultiplicado(color: u32, sombra: u32, c: u32) -> u32 {
    let k = FINO as u32;
    let r = ((color >> 16) & 0xFF) * c / k;
    let g = ((color >> 8) & 0xFF) * c / k;
    let b = (color & 0xFF) * c / k;
    let a = 255 * c / k + (sombra >> 24) * (k - c) / k;
    a << 24 | r << 16 | g << 8 | b
}

/// La raíz cuadrada entera (hacia abajo).
const fn raiz(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// El punto de un evento del ratón, si tiene.
const fn punto(e: &Evento) -> Option<Point2D> {
    match *e {
        Evento::MouseMove(p)
        | Evento::MouseClick(p)
        | Evento::MouseSuelto(p)
        | Evento::MouseAuxClick(p)
        | Evento::MouseMedio(p)
        | Evento::MouseMedioSuelto(p) => Some(p),
        _ => None,
    }
}

/// El mismo evento con otro punto.
const fn con_punto(e: &Evento, p: Point2D) -> Evento {
    match *e {
        Evento::MouseMove(_) => Evento::MouseMove(p),
        Evento::MouseClick(_) => Evento::MouseClick(p),
        Evento::MouseSuelto(_) => Evento::MouseSuelto(p),
        Evento::MouseAuxClick(_) => Evento::MouseAuxClick(p),
        Evento::MouseMedio(_) => Evento::MouseMedio(p),
        Evento::MouseMedioSuelto(_) => Evento::MouseMedioSuelto(p),
        otro => otro,
    }
}

/// `b` sobre `a` con `cuanto` de 255.
const fn mezclar(a: Rgb, b: Rgb, cuanto: u32) -> Rgb {
    const fn canal(x: u8, y: u8, k: u32) -> u8 {
        ((x as u32 * (255 - k) + y as u32 * k) / 255) as u8
    }
    Rgb::new(canal(a.r, b.r, cuanto), canal(a.g, b.g, cuanto), canal(a.b, b.b, cuanto))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn marco() -> Marco {
        Marco::nuevo((400, 300))
    }

    #[test]
    fn la_ventana_suma_la_barra() {
        assert_eq!(marco().ventana(), (400, 300 + BARRA));
    }

    #[test]
    fn las_zonas() {
        let m = marco();
        assert_eq!(m.zona(Point2D::new(0, BARRA as i32)), Zona::Contenido(Point2D::new(0, 0)));
        assert_eq!(m.zona(Point2D::new(100, 10)), Zona::Barra);
        assert_eq!(m.zona(Point2D::new(400 - CERRAR_DESDE_DERECHA, 23)), Zona::Cerrar);
    }

    #[test]
    fn el_clic_en_la_app_va_corrido() {
        let mut m = marco();
        let p = Point2D::new(50, BARRA as i32 + 20);
        assert_eq!(m.evento(&Evento::MouseClick(p)), Pedido::App(Evento::MouseClick(Point2D::new(50, 20))));
        // Arrastrando, aunque pase por la barra, sigue siendo de la app; al soltar, termina.
        let arriba = Point2D::new(50, 5);
        assert_eq!(m.evento(&Evento::MouseMove(arriba)), Pedido::App(Evento::MouseMove(Point2D::new(50, 5 - BARRA as i32))));
        assert!(matches!(m.evento(&Evento::MouseSuelto(arriba)), Pedido::App(Evento::MouseSuelto(_))));
        assert_eq!(m.evento(&Evento::MouseClick(arriba)), Pedido::Arrastrar);
        assert_eq!(m.evento(&Evento::MouseAuxClick(arriba)), Pedido::Menu(arriba));
    }

    #[test]
    fn cerrar_actua_al_soltar_encima() {
        let mut m = marco();
        let cerrar = Point2D::new(400 - CERRAR_DESDE_DERECHA, 20);
        let barra = Point2D::new(100, 20);
        assert_eq!(m.evento(&Evento::MouseMove(cerrar)), Pedido::App(Evento::MouseMove(wayland::FUERA)), "la app deja de ver el puntero");
        assert_eq!(m.evento(&Evento::MouseClick(cerrar)), Pedido::Nada);
        assert_eq!(m.evento(&Evento::MouseSuelto(barra)), Pedido::Nada, "soltó afuera del botón");
        assert_eq!(m.evento(&Evento::MouseClick(cerrar)), Pedido::Nada);
        assert_eq!(m.evento(&Evento::MouseSuelto(cerrar)), Pedido::Cerrar);
        // Las teclas pasan a la app sin tocarlas; al salir de la ventana, nada queda resaltado.
        assert_eq!(m.evento(&Evento::TeclaPresionada(30)), Pedido::App(Evento::TeclaPresionada(30)));
        assert_eq!(m.evento(&Evento::MouseMove(wayland::FUERA)), Pedido::App(Evento::MouseMove(wayland::FUERA)));
        assert!(m.puntero.is_none() && !m.sobre_cerrar);
    }

    #[test]
    fn dibuja_la_barra_y_el_titulo() {
        let mut m = marco();
        let (w, h) = m.ventana();
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: la memoria mide w × h y vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let paleta = Paleta::oscura();
        m.dibujar(&s, &paleta, "RustGraph: prueba");
        let color = |c: Rgb| (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32;
        let en = |px: &[u32], x: u32, y: u32| px[(y * w + x) as usize];
        assert_eq!(en(&px, 5, 3), color(paleta.cabecera), "la barra");
        assert_ne!(en(&px, 5, BARRA - 1), color(paleta.cabecera), "la raya de abajo");
        assert_eq!(en(&px, 200, 200), 0, "lo de la app no se toca");
        let con_titulo = (0..BARRA).any(|y| (150..250).any(|x| en(&px, x, y) != color(paleta.cabecera)));
        assert!(con_titulo, "el título al medio");
        assert!(!m.cambio());
        // Atrás: la barra se apaga.
        m.poner_activa(false);
        assert!(m.cambio());
        m.dibujar(&s, &paleta, "RustGraph: prueba");
        assert_eq!(en(&px, 5, 3), color(paleta.cabecera_inactiva), "la barra de atrás");
    }

    #[test]
    fn la_sombra_se_desvanece_y_las_esquinas_se_redondean() {
        let f = Forma { ancho: 200, alto: 160, margen: SOMBRA };
        let mut px = std::vec![0x0012_3456u32; 200 * 160];
        f.pintar_sombra(&mut px);
        f.opacar(&mut px);
        let a = |x: usize, y: usize| px[y * 200 + x] >> 24;
        let m = SOMBRA as usize;
        // Al medio de la ventana: opaco y con su color.
        assert_eq!(px[80 * 200 + 100], 0xFF12_3456);
        // La sombra: más oscura cerca, nada en la punta del margen; más abajo que arriba.
        assert!(a(100, m - 1) > a(100, m - 10));
        assert_eq!(a(100, 0), 0);
        assert!(a(100, 160 - m) > a(100, m - 1), "la sombra baja");
        // La esquina: el píxel de la punta es casi transparente, el del medio opaco.
        assert!(a(m, m) < 128, "la punta de la esquina");
        assert_eq!(a(m + RADIO as usize, m + RADIO as usize), 255);
        // El color premultiplicado nunca pasa a la opacidad.
        for p in &px {
            let al = p >> 24;
            assert!((p >> 16) & 0xFF <= al && (p >> 8) & 0xFF <= al && p & 0xFF <= al);
        }
    }

    #[test]
    fn la_raiz_entera() {
        assert_eq!(raiz(0), 0);
        assert_eq!(raiz(15), 3);
        assert_eq!(raiz(16), 4);
        assert_eq!(raiz(1 << 40), 1 << 20);
    }
}
