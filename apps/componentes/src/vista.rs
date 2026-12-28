//! Vista 3D de trayectorias de G-code (estilo CAD: proyección ortográfica).
//!
//! - `Camara`: órbita libre (cuaternión, como la capa 0 del objeto universal),
//!   desplazamiento, zoom hacia el puntero, las siete vistas estándar y encuadre.
//!   Todo en Q64.64: posición, escala y la orientación (`motor::q64::Cuaternion`,
//!   el mismo tipo que la capa 0).
//! - `VistaTrayectoria`: dibuja el programa en una CAPA propia (buffer que da la
//!   app). La capa se rehace solo si cambia la cámara o el programa; durante la
//!   simulación solo se pinta encima lo recién ejecutado (incremental, sin
//!   volver a recorrer el programa) y la herramienta va sobre la pantalla.
//!   El recorrido se guarda como offsets: no retiene referencias al texto.

use crate::teclado::Teclado;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use codigo_g::gcode::{Ejes, Lineas, Llamadas};
use codigo_g::simulacion::{resumir_con, ConfiguracionSimulacion, EstadoSimulacion, ErrorSimulacion, MovimientoSimulado, Resumen, Simulador};
use codigo_g::trayectoria::{ErrorTrayectoria, Interprete, TipoMovimiento, Tramo, MAX_REGISTROS_D};
use codigo_g::torno::Anillo;
use motor::q64::{Caja3, Cuaternion, Punto3, Vector3, Q64};
use motor::{Point2D, Rect};
use rustgraph_render::{LineStyle, Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, Fuente};

// ── Cámara ───────────────────────────────────────────────────────────

/// Cámara ortográfica que mira a `objetivo`. `orientacion` lleva el marco de
/// la cámara (X a la derecha, Y hacia arriba, Z hacia el observador) al mundo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Camara {
    pub objetivo: Punto3,
    /// Píxeles por milímetro.
    pub escala: Q64,
    pub orientacion: Cuaternion,
}

impl Default for Camara {
    fn default() -> Self {
        let mut c = Camara { objetivo: Punto3::ORIGEN, escala: Q64::de_entero(4), orientacion: Cuaternion::IDENTIDAD };
        c.isometrica();
        c
    }
}

/// Giro alrededor de un eje unitario dado por componentes.
fn giro(ex: Q64, ey: Q64, ez: Q64, angulo: Q64) -> Cuaternion {
    Cuaternion::desde_eje_angulo(Vector3::new(ex, ey, ez), angulo)
}

impl Camara {
    /// Mira desde la dirección de `azimut` (alrededor de Z, desde +X) y
    /// `elevacion` (sobre el plano XY), con Z hacia arriba en la pantalla.
    pub fn desde(&mut self, azimut: Q64, elevacion: Q64) {
        let rz = giro(Q64::CERO, Q64::CERO, Q64::UNO, azimut + Q64::PI_2);
        let rx = giro(Q64::UNO, Q64::CERO, Q64::CERO, Q64::PI_2 - elevacion);
        self.orientacion = rz.por(&rx).normalizado();
    }
    /// Planta: X a la derecha, Y hacia arriba.
    pub fn superior(&mut self) {
        self.desde(-Q64::PI_2, Q64::PI_2);
    }
    /// Frente (mirando hacia +Y): X a la derecha, Z hacia arriba.
    pub fn frontal(&mut self) {
        self.desde(-Q64::PI_2, Q64::CERO);
    }
    /// Atrás (mirando hacia −Y): X a la izquierda, Z hacia arriba.
    pub fn atras(&mut self) {
        self.desde(Q64::PI_2, Q64::CERO);
    }
    /// Abajo (desde −Z): X a la derecha, Y hacia abajo.
    pub fn abajo(&mut self) {
        self.desde(-Q64::PI_2, -Q64::PI_2);
    }
    /// Lateral derecha (mirando hacia −X): Y a la derecha, Z hacia arriba.
    pub fn lateral(&mut self) {
        self.desde(Q64::CERO, Q64::CERO);
    }
    /// El torno, como en el plano: el eje de la pieza (Z) acostado hacia la derecha y el radio
    /// (X) hacia arriba, mirando desde +Y. Es el giro de −120° sobre (1, 1, 1), que lleva la X
    /// de la cámara a la Z del mundo y su Y a la X.
    pub fn torno(&mut self) {
        let u = Q64::UNO / Q64::de_entero(3).raiz();
        self.orientacion = giro(u, u, u, -(Q64::TAU / Q64::de_entero(3))).normalizado();
    }
    /// Lateral izquierda (mirando hacia +X): Y a la izquierda, Z hacia arriba.
    pub fn izquierda(&mut self) {
        self.desde(Q64::PI, Q64::CERO);
    }
    /// Isométrica (desde +X −Y +Z).
    pub fn isometrica(&mut self) {
        // asin(1/√3) ≈ 35,264°
        self.desde(-Q64::PI_4, Q64::de_fraccion(615_479_709, 1_000_000_000));
    }

    /// (derecha, arriba, hacia el observador) en el mundo.
    pub fn ejes(&self) -> (Vector3, Vector3, Vector3) {
        // Las columnas de la matriz: adónde van X, Y y Z de la cámara.
        let m = self.orientacion.matriz();
        let col = |c: usize| Vector3::new(m[0][c], m[1][c], m[2][c]);
        (col(0), col(1), col(2))
    }

    /// Punto del mundo → pantalla (i64: puede caer muy afuera; recortar antes de dibujar).
    pub fn proyectar(&self, p: Punto3, area: Rect) -> (i64, i64) {
        let (r, u, _) = self.ejes();
        self.proyectar_con(p, area, &r, &u)
    }

    fn proyectar_con(&self, p: Punto3, area: Rect, r: &Vector3, u: &Vector3) -> (i64, i64) {
        let v = p - self.objetivo;
        let x = (v.punto(r) * self.escala).redondear();
        let y = (v.punto(u) * self.escala).redondear();
        let c = area.centro();
        (c.x as i64 + x, c.y as i64 - y)
    }

    /// Ajusta objetivo y escala para que `caja` entre en `area` con margen.
    pub fn encuadrar(&mut self, caja: Caja3, area: Rect) {
        if caja.es_vacia() {
            self.objetivo = Punto3::ORIGEN;
            return;
        }
        let medio = Q64::MEDIO;
        self.objetivo = Punto3::new((caja.min.x + caja.max.x) * medio, (caja.min.y + caja.max.y) * medio, (caja.min.z + caja.max.z) * medio);
        let (r, u, _) = self.ejes();
        let (mut ancho, mut alto) = (Q64::CERO, Q64::CERO);
        for i in 0..8 {
            let p = Punto3::new(
                if i & 1 == 0 { caja.min.x } else { caja.max.x },
                if i & 2 == 0 { caja.min.y } else { caja.max.y },
                if i & 4 == 0 { caja.min.z } else { caja.max.z },
            );
            let v = p - self.objetivo;
            ancho = ancho.max(v.punto(&r).abs());
            alto = alto.max(v.punto(&u).abs());
        }
        let margen = 40;
        let w = Q64::de_entero(((area.w as i64) / 2 - margen).max(10));
        let h = Q64::de_entero(((area.h as i64) / 2 - margen).max(10));
        let ex = if ancho > Q64::CERO { w / ancho } else { Q64::MAX };
        let ey = if alto > Q64::CERO { h / alto } else { Q64::MAX };
        self.escala = ex.min(ey).clamp(Q64::de_fraccion(1, 10_000), Q64::de_entero(100_000));
    }

    /// Órbita libre por arrastre del puntero (píxeles): gira sobre los ejes de
    /// la pantalla (horizontal alrededor del «arriba» de la cámara, vertical
    /// alrededor de su «derecha»). Sin topes: se puede dar la vuelta entera.
    pub fn orbitar(&mut self, dx: i32, dy: i32) {
        let k = Q64::de_fraccion(1, 100); // rad por píxel
        let horizontal = giro(Q64::CERO, Q64::UNO, Q64::CERO, -(Q64::de_entero(dx as i64) * k));
        let vertical = giro(Q64::UNO, Q64::CERO, Q64::CERO, -(Q64::de_entero(dy as i64) * k));
        self.orientacion = self.orientacion.por(&horizontal).por(&vertical).normalizado();
    }

    /// Como `orbitar`, pero alrededor de `pivote`: el punto queda quieto en la
    /// pantalla (rota alrededor de donde se apretó el botón del medio).
    pub fn orbitar_alrededor(&mut self, pivote: Punto3, dx: i32, dy: i32) {
        let (r, u, h) = self.ejes();
        let v = self.objetivo - pivote;
        let (a, b, c) = (v.punto(&r), v.punto(&u), v.punto(&h));
        self.orbitar(dx, dy);
        let (r, u, h) = self.ejes();
        self.objetivo = pivote + r.escalar(a) + u.escalar(b) + h.escalar(c);
    }

    /// El punto del mundo que está bajo `pantalla`, a la profundidad del objetivo.
    pub fn punto_en(&self, pantalla: Point2D, area: Rect) -> Punto3 {
        let c = area.centro();
        let (r, u, _) = self.ejes();
        let dx = Q64::de_entero((pantalla.x - c.x) as i64) / self.escala;
        let dy = Q64::de_entero((pantalla.y - c.y) as i64) / self.escala;
        self.objetivo + r.escalar(dx) - u.escalar(dy)
    }

    /// Desplazamiento en el plano de la pantalla (píxeles).
    pub fn desplazar(&mut self, dx: i32, dy: i32) {
        let (r, u, _) = self.ejes();
        let mx = Q64::de_entero(dx as i64) / self.escala;
        let my = Q64::de_entero(dy as i64) / self.escala;
        self.objetivo = self.objetivo - r.escalar(mx) + u.escalar(my);
    }

    /// Zoom con ventana (F1): el rectángulo de pantalla `a`–`b`
    /// pasa a llenar `area`. `false` (y no toca nada) si la ventana es más
    /// chica que [`VENTANA_MIN`] píxeles de lado.
    pub fn zoom_ventana(&mut self, a: Point2D, b: Point2D, area: Rect) -> bool {
        let (w, h) = ((a.x - b.x).abs() as i64, (a.y - b.y).abs() as i64);
        if w < VENTANA_MIN as i64 || h < VENTANA_MIN as i64 {
            return false;
        }
        let medio = Point2D::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2);
        self.objetivo = self.punto_en(medio, area);
        let f = Q64::de_fraccion(area.w as i64, w).min(Q64::de_fraccion(area.h as i64, h));
        self.escala = (self.escala * f).clamp(Q64::de_fraccion(1, 10_000), Q64::de_entero(100_000));
        true
    }

    /// Zoom (`pasos` > 0 acerca) manteniendo fijo el punto bajo el puntero.
    pub fn zoom(&mut self, pasos: i32, puntero: Point2D, area: Rect) {
        let c = area.centro();
        let (dx, dy) = (Q64::de_entero((puntero.x - c.x) as i64), Q64::de_entero((puntero.y - c.y) as i64));
        let (r, u, _) = self.ejes();
        let bajo = self.objetivo + r.escalar(dx / self.escala) - u.escalar(dy / self.escala);
        let factor = if pasos > 0 { Q64::de_fraccion(6, 5) } else { Q64::de_fraccion(5, 6) };
        for _ in 0..pasos.unsigned_abs() {
            self.escala = (self.escala * factor).clamp(Q64::de_fraccion(1, 10_000), Q64::de_entero(100_000));
        }
        self.objetivo = bajo - r.escalar(dx / self.escala) + u.escalar(dy / self.escala);
    }
}

// ── Zoom con ventana (F1) ────────────────────────────────────────────

/// Lado mínimo de la ventana de zoom, en píxeles (menos es un clic, no una ventana).
pub const VENTANA_MIN: i32 = 5;

/// Lo que pasó con un evento mientras se espera la ventana de zoom.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PasoVentana {
    /// El evento no es del gesto: que lo atienda quien sigue.
    Ninguno,
    /// El gesto lo usó; hay que redibujar.
    Usado,
    /// Ventana completa: esquinas en pantalla.
    Aplicar(Point2D, Point2D),
}

/// El gesto de la ventana de zoom (F1): un arrastre, o dos clics (una esquina
/// y la otra). Esc lo cancela. Lo comparten el diseño y la vista del programa.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ZoomVentana {
    activo: bool,
    desde: Option<Point2D>,
}

impl ZoomVentana {
    /// F1: espera la primera esquina.
    pub fn empezar(&mut self) {
        *self = Self { activo: true, desde: None };
    }

    pub const fn activo(&self) -> bool {
        self.activo
    }

    /// La primera esquina, si ya se marcó.
    pub const fn desde(&self) -> Option<Point2D> {
        self.desde
    }

    pub fn cancelar(&mut self) {
        *self = Self::default();
    }

    /// Atiende `ev` dentro de `area` (la vista). Fuera del gesto, `Ninguno`.
    pub fn evento(&mut self, ev: &Evento, area: Rect) -> PasoVentana {
        if !self.activo {
            return PasoVentana::Ninguno;
        }
        let lejos = |a: Point2D, b: Point2D| (a.x - b.x).abs() >= VENTANA_MIN && (a.y - b.y).abs() >= VENTANA_MIN;
        match (*ev, self.desde) {
            (Evento::TeclaPresionada(crate::teclado::codigo::ESC), _) => {
                self.cancelar();
                PasoVentana::Usado
            }
            (Evento::MouseClick(p), None) if area.contains(p) => {
                self.desde = Some(p);
                PasoVentana::Usado
            }
            // Segundo clic (modo dos clics) o soltar después de arrastrar.
            (Evento::MouseClick(p) | Evento::MouseSuelto(p), Some(a)) if lejos(a, p) => {
                self.cancelar();
                PasoVentana::Aplicar(a, p)
            }
            // Un clic fuera de la vista sin esquina marcada: se deja (los menús siguen andando).
            (Evento::MouseClick(_), None) => PasoVentana::Ninguno,
            (Evento::MouseClick(_) | Evento::MouseSuelto(_), Some(_)) => PasoVentana::Usado,
            (Evento::MouseMove(_), Some(_)) => PasoVentana::Usado,
            _ => PasoVentana::Ninguno,
        }
    }

    /// El rectángulo en curso, de la primera esquina al ratón.
    pub fn dibujar(&self, s: &Surface, raton: Point2D, color: Rgb) {
        let Some(a) = self.desde else { return };
        let (x0, x1) = (a.x.min(raton.x), a.x.max(raton.x));
        let (y0, y1) = (a.y.min(raton.y), a.y.max(raton.y));
        let e = LineStyle::Dashed { dash: 5, gap: 3 };
        s.draw_line_styled(x0, y0, x1, y0, e, color);
        s.draw_line_styled(x1, y0, x1, y1, e, color);
        s.draw_line_styled(x1, y1, x0, y1, e, color);
        s.draw_line_styled(x0, y1, x0, y0, e, color);
    }
}

/// Indicación del gesto de la ventana para la barra o el lienzo.
/// Lo que dice la app si la capa no alcanza para el área de la vista.
pub const CAPA_CHICA: &str = "La capa de la vista es más chica que el área";

pub const INDICACION_VENTANA: &str = "Zoom ventana: arrastrá o marcá dos esquinas  (Esc cancela)";

// ── Recorte de segmentos (Cohen–Sutherland) ──────────────────────────

fn recortar(mut a: (i64, i64), mut b: (i64, i64), r: Rect) -> Option<((i32, i32), (i32, i32))> {
    let (x0, y0, x1, y1) = (r.x as i64, r.y as i64, r.right() - 1, r.bottom() - 1);
    let codigo = |p: (i64, i64)| (p.0 < x0) as u8 | ((p.0 > x1) as u8) << 1 | ((p.1 < y0) as u8) << 2 | ((p.1 > y1) as u8) << 3;
    let (mut ca, mut cb) = (codigo(a), codigo(b));
    for _ in 0..8 {
        if ca | cb == 0 {
            return Some(((a.0 as i32, a.1 as i32), (b.0 as i32, b.1 as i32)));
        }
        if ca & cb != 0 {
            return None;
        }
        let fuera = if ca != 0 { ca } else { cb };
        let (dx, dy) = ((b.0 - a.0) as i128, (b.1 - a.1) as i128);
        let p = if fuera & 8 != 0 {
            (a.0 + (dx * (y1 - a.1) as i128 / dy) as i64, y1)
        } else if fuera & 4 != 0 {
            (a.0 + (dx * (y0 - a.1) as i128 / dy) as i64, y0)
        } else if fuera & 2 != 0 {
            (x1, a.1 + (dy * (x1 - a.0) as i128 / dx) as i64)
        } else {
            (x0, a.1 + (dy * (x0 - a.0) as i128 / dx) as i64)
        };
        if fuera == ca {
            a = p;
            ca = codigo(a);
        } else {
            b = p;
            cb = codigo(b);
        }
    }
    None
}

fn linea(s: &Surface, a: (i64, i64), b: (i64, i64), estilo: Option<LineStyle>, color: Rgb) {
    if let Some(((x0, y0), (x1, y1))) = recortar(a, b, s.bounds()) {
        match estilo {
            Some(e) => s.draw_line_styled(x0, y0, x1, y1, e, color),
            None => s.draw_line(x0, y0, x1, y1, color),
        }
    }
}

// ── Vista de trayectoria ─────────────────────────────────────────────

/// Recorrido ya pintado como ejecutado (offsets: sin referencias al texto).
#[derive(Copy, Clone)]
struct Progreso {
    pos: usize,
    numero: u32,
    /// Los subprogramas (M98) que quedaron abiertos.
    llamadas: Llamadas,
    interprete: Interprete,
    simulador: Simulador,
    actual: Option<MovimientoSimulado>,
    terminado: bool,
}

/// Colores de la vista.
#[derive(Copy, Clone, Debug)]
pub struct ColoresVista {
    pub fondo: Rgb,
    pub grilla: Rgb,
    pub corte: Rgb,
    pub rapido: Rgb,
    pub corte_hecho: Rgb,
    pub rapido_hecho: Rgb,
    pub herramienta: Rgb,
    pub texto: Rgb,
    pub error: Rgb,
    /// La pieza del torno (gris, sin luz).
    pub pieza: Rgb,
}

impl ColoresVista {
    pub fn de_paleta(p: &Paleta) -> Self {
        Self {
            fondo: p.vista,
            grilla: mezclar(p.texto, p.vista, 18),
            corte: mezclar(p.texto, p.vista, 120),
            rapido: mezclar(p.texto, p.vista, 70),
            corte_hecho: p.acento,
            rapido_hecho: mezclar(p.acento, p.vista, 130),
            herramienta: Rgb::new(255, 160, 20),
            texto: p.texto_tenue,
            error: p.destructivo,
            pieza: mezclar(Rgb::new(196, 200, 206), p.vista, 210),
        }
    }
}

const EJE_X: Rgb = Rgb::new(225, 70, 70);
const EJE_Y: Rgb = Rgb::new(70, 185, 90);
const EJE_Z: Rgb = Rgb::new(80, 130, 235);

pub struct VistaTrayectoria<'a> {
    pub camara: Camara,
    /// Bloque de material (se dibuja y entra en el encuadre). Cambiarlo pide `invalidar`.
    pub material: Option<Caja3>,
    /// Las piezas que agarran el bloque (las mordazas o las bridas): se dibujan con sus
    /// aristas y entran en el encuadre. Cambiarlas pide `invalidar`.
    pub sujecion: [Option<Caja3>; 4],
    pub config: ConfiguracionSimulacion,
    capa: &'a mut [u32],
    capa_area: Rect,
    capa_valida: bool,
    version: u64,
    resumen: Option<Resumen>,
    error: Option<ErrorSimulacion>,
    progreso: Option<Progreso>,
    tiempo_pintado: Q64,
    /// Trocito en curso (tramo, desde, hasta, rápido): se dibuja en pantalla.
    parcial: Option<(Tramo, Q64, Q64, bool)>,
    pub teclado: Teclado,
    arrastre: Option<(Point2D, bool)>,
    /// Botón del medio: el punto alrededor del que se rota.
    pivote: Option<Punto3>,
    raton: Point2D,
    area: Rect,
    /// Tabla de radios de compensación (D0, D1, …) para G41/G42.
    radios: [Q64; MAX_REGISTROS_D],
    /// La vuelta de ejes con que se lee el programa (un canto escrito de costado se ve con la
    /// cara arriba, sobre su bloque).
    ejes: Option<Ejes>,
    /// Un programa de torno (X en diámetro, avance por vuelta).
    torno: bool,
    /// La pieza del torno que salió de la simulación (sus anillos; los da quien llama), cuántos
    /// hay y de qué versión del programa son: se ve girada solo con ese programa.
    anillos: &'a mut [Anillo],
    n_anillos: usize,
    version_anillos: u64,
    /// F1: la ventana de zoom en curso.
    ventana: ZoomVentana,
}

impl<'a> VistaTrayectoria<'a> {
    /// La vuelta de ejes del programa ([`Ejes`]; `None`: tal cual). Si cambia, se recalcula
    /// todo.
    pub fn fijar_ejes(&mut self, ejes: Option<Ejes>) {
        if ejes != self.ejes {
            self.ejes = ejes;
            self.version = u64::MAX;
            self.capa_valida = false;
            self.progreso = None;
        }
    }

    /// La tabla de radios de compensación (D0, D1, …). Si cambia, se recalcula todo.
    pub fn fijar_radios(&mut self, radios: &[Q64]) {
        let mut nueva = [Q64::CERO; MAX_REGISTROS_D];
        for (d, &r) in radios.iter().enumerate().take(MAX_REGISTROS_D) {
            nueva[d] = r;
        }
        if nueva != self.radios {
            self.radios = nueva;
            self.version = u64::MAX;
            self.capa_valida = false;
            self.progreso = None;
        }
    }

    /// `capa`: buffer de al menos ancho×alto del área de la vista.
    pub fn nueva(capa: &'a mut [u32]) -> Self {
        Self {
            camara: Camara::default(),
            material: None,
            sujecion: [None; 4],
            config: ConfiguracionSimulacion::default(),
            capa,
            capa_area: Rect::new(0, 0, 0, 0),
            capa_valida: false,
            version: u64::MAX,
            resumen: None,
            error: None,
            progreso: None,
            tiempo_pintado: Q64::CERO,
            parcial: None,
            teclado: Teclado::default(),
            arrastre: None,
            pivote: None,
            raton: Point2D::new(i32::MIN, i32::MIN),
            area: Rect::new(0, 0, 0, 0),
            radios: [Q64::CERO; MAX_REGISTROS_D],
            ejes: None,
            torno: false,
            anillos: &mut [],
            n_anillos: 0,
            version_anillos: u64::MAX,
            ventana: ZoomVentana::default(),
        }
    }

    /// Dónde va la pieza del torno para verla girada (de [`fijar_anillos`](Self::fijar_anillos)).
    pub fn con_anillos(&mut self, anillos: &'a mut [Anillo]) {
        self.anillos = anillos;
        self.n_anillos = 0;
    }

    /// Lo que llena quien simula el torno (después, [`fijar_anillos`](Self::fijar_anillos)).
    pub fn anillos_mut(&mut self) -> &mut [Anillo] {
        self.anillos
    }

    /// La pieza del torno: los primeros `n` anillos, del programa de la versión `version` (con
    /// otro programa no se ve).
    pub fn fijar_anillos(&mut self, n: usize, version: u64) {
        self.n_anillos = n.min(self.anillos.len());
        self.version_anillos = version;
        self.capa_valida = false;
    }

    /// Los anillos que se ven (ninguno si no es el programa que se simuló).
    pub fn anillos(&self) -> &[Anillo] {
        if self.torno && self.version_anillos == self.version { &self.anillos[..self.n_anillos] } else { &[] }
    }

    /// Lo que ocupa la pieza girada: su radio más grande a cada lado del eje, de punta a punta.
    fn caja_anillos(&self) -> Caja3 {
        let anillos = self.anillos();
        if anillos.is_empty() {
            return Caja3::VACIA;
        }
        let mut r = Q64::CERO;
        let (mut z0, mut z1) = (Q64::MAX, Q64::MIN);
        for a in anillos {
            r = r.max(a.afuera[0]).max(a.afuera[1]);
            z0 = z0.min(a.z0).min(a.z1);
            z1 = z1.max(a.z0).max(a.z1);
        }
        Caja3::new(Punto3::new(-r, -r, z0), Punto3::new(r, r, z1))
    }

    /// F1: la próxima ventana que se marque llena la vista.
    pub fn empezar_zoom_ventana(&mut self) {
        self.ventana.empezar();
    }

    /// ¿Se está esperando la ventana de zoom?
    pub const fn esperando_ventana(&self) -> bool {
        self.ventana.activo()
    }

    pub const fn resumen(&self) -> Option<&Resumen> {
        self.resumen.as_ref()
    }

    pub const fn error(&self) -> Option<&ErrorSimulacion> {
        self.error.as_ref()
    }

    /// Duración total del programa en milisegundos (0 si hay error).
    pub fn duracion_ms(&self) -> u64 {
        self.resumen.map_or(0, |r| (r.tiempo_total * Q64::de_entero(1000)).redondear().max(0) as u64)
    }

    /// Hay que rehacer la capa (cambió la cámara, el tema, etc.).
    pub fn invalidar(&mut self) {
        self.capa_valida = false;
    }

    /// ¿Es un programa de torno? Si cambia, se recalcula todo.
    pub fn fijar_torno(&mut self, torno: bool) {
        if torno != self.torno {
            self.torno = torno;
            self.version = u64::MAX;
            self.capa_valida = false;
            self.progreso = None;
        }
    }

    /// Carga (o recarga) el programa. `version` identifica el texto (p. ej.
    /// `Editor::version()`): si no cambió, no hace nada.
    pub fn cargar(&mut self, texto: &[u8], version: u64, area: Rect, encuadrar: bool) {
        if version == self.version {
            return;
        }
        self.version = version;
        match resumir_con(texto, self.config, Punto3::ORIGEN, Q64::CERO, &self.radios, self.ejes, self.torno) {
            Ok(r) => {
                self.resumen = Some(r);
                self.error = None;
                if encuadrar {
                    let caja = self.material.map_or(r.caja, |m| r.caja.unir(m)).unir(self.caja_anillos()).unir(self.caja_sujecion());
                    self.camara.encuadrar(caja, area);
                }
            }
            Err(e) => {
                self.resumen = None;
                self.error = Some(e);
            }
        }
        self.capa_valida = false;
    }

    /// Lo que ocupa la sujeción (vacía si no hay).
    fn caja_sujecion(&self) -> Caja3 {
        self.sujecion.iter().flatten().fold(Caja3::VACIA, |c, s| c.unir(*s))
    }

    pub fn encuadrar(&mut self, area: Rect) {
        let mut caja = self.resumen.map_or(Caja3::VACIA, |r| r.caja);
        if let Some(m) = self.material {
            caja = caja.unir(m);
        }
        self.camara.encuadrar(caja.unir(self.caja_anillos()).unir(self.caja_sujecion()), area);
        self.capa_valida = false;
    }

    /// Ratón: arrastre o botón del medio = órbita (el medio, alrededor del punto
    /// apretado), Mayús = desplazar, rueda = zoom.
    /// Devuelve `true` si hay que redibujar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        self.area = area;
        if let Evento::MouseMove(p) = *ev {
            self.raton = p;
        }
        match self.ventana.evento(ev, area) {
            PasoVentana::Ninguno => {}
            PasoVentana::Usado => return true,
            PasoVentana::Aplicar(a, b) => {
                if self.camara.zoom_ventana(a, b, area) {
                    self.capa_valida = false;
                }
                return true;
            }
        }
        match *ev {
            Evento::MouseClick(p) if area.contains(p) => {
                self.arrastre = Some((p, self.teclado.mayus));
                self.pivote = None;
                false
            }
            Evento::MouseMedio(p) if area.contains(p) => {
                self.arrastre = Some((p, self.teclado.mayus));
                self.pivote = Some(self.camara.punto_en(p, area));
                false
            }
            Evento::MouseMove(p) => {
                self.raton = p;
                let Some((antes, desplazar)) = self.arrastre else { return false };
                let (dx, dy) = (p.x - antes.x, p.y - antes.y);
                if dx == 0 && dy == 0 {
                    return false;
                }
                match (desplazar, self.pivote) {
                    (true, _) => self.camara.desplazar(dx, dy),
                    (false, Some(c)) => self.camara.orbitar_alrededor(c, dx, dy),
                    (false, None) => self.camara.orbitar(dx, dy),
                }
                self.arrastre = Some((p, desplazar));
                self.capa_valida = false;
                true
            }
            Evento::MouseSuelto(_) | Evento::MouseMedioSuelto(_) => {
                self.arrastre = None;
                self.pivote = None;
                false
            }
            Evento::Rueda(d) if area.contains(self.raton) => {
                self.camara.zoom(d, self.raton, area);
                self.capa_valida = false;
                true
            }
            Evento::TeclaPresionada(k) => {
                self.teclado.registrar(k, true);
                false
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                false
            }
            _ => false,
        }
    }

    /// Cuerdas fijas de un tramo a la escala actual (1 para rectas, ~5 px por
    /// cuerda en arcos). Lo pendiente y lo ejecutado usan las mismas, así el
    /// color ejecutado cae exactamente sobre los píxeles del recorrido.
    fn cuerdas(&self, tramo: &Tramo) -> i64 {
        match tramo {
            Tramo::Linea { .. } => 1,
            Tramo::Arco(a) => (((a.radio * a.barrido.abs()) * self.camara.escala).redondear() / 5).clamp(1, 720),
        }
    }

    fn t_de(i: i64, n: i64) -> Q64 {
        Q64::UNO.mul_div(Q64::de_entero(i), Q64::de_entero(n))
    }

    /// Dibuja las cuerdas `desde..hasta` (de `n`) de un tramo.
    fn trazar_cuerdas(&self, s: &Surface, area: Rect, tramo: &Tramo, n: i64, desde: i64, hasta: i64, rapido: bool, color: Rgb) {
        let (r, u, _) = self.camara.ejes();
        let proy = |p: Punto3| self.camara.proyectar_con(p, area, &r, &u);
        let estilo = if rapido { Some(LineStyle::Dashed { dash: 6, gap: 4 }) } else { None };
        if desde >= hasta {
            return;
        }
        let mut previo = proy(tramo.evaluar(Self::t_de(desde, n)));
        for i in desde + 1..=hasta {
            let p = proy(tramo.evaluar(Self::t_de(i, n)));
            linea(s, previo, p, estilo, color);
            previo = p;
        }
    }

    /// Rehace la capa: fondo, grilla, ejes y el programa entero sin ejecutar.
    fn rehacer_capa(&mut self, pantalla: &Surface, texto: &[u8], c: &ColoresVista, area: Rect) {
        let capa_area = Rect::new(0, 0, area.w, area.h);
        // SAFETY: la capa tiene al menos w×h u32 (se comprueba en `dibujar`).
        let s = unsafe { pantalla.mismo_formato(self.capa.as_mut_ptr(), area.w, area.h, area.w) };
        s.clear(c.fondo);
        self.dibujar_grilla(&s, capa_area, c);
        // La pieza del torno girada, debajo del recorrido.
        crate::pieza_girada::dibujar(&s, capa_area, &self.camara, self.anillos(), c.pieza);
        // Programa completo, sin ejecutar.
        let mut interprete = Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&self.radios).con_ejes(self.ejes).con_torno(self.torno);
        for l in Lineas::nuevo(texto) {
            let Ok(l) = l else { break };
            match interprete.procesar(&l) {
                Ok(Some(m)) => {
                    let mut m = Some(m);
                    while let Some(mv) = m {
                        let rapido = mv.tipo == TipoMovimiento::Rapido;
                        let n = self.cuerdas(&mv.tramo);
                        self.trazar_cuerdas(&s, capa_area, &mv.tramo, n, 0, n, rapido, if rapido { c.rapido } else { c.corte });
                        m = interprete.siguiente();
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
        // Lo que quedó esperando en la compensación de radio.
        if interprete.fin().is_ok() {
            while let Some(mv) = interprete.siguiente() {
                let rapido = mv.tipo == TipoMovimiento::Rapido;
                let n = self.cuerdas(&mv.tramo);
                self.trazar_cuerdas(&s, capa_area, &mv.tramo, n, 0, n, rapido, if rapido { c.rapido } else { c.corte });
            }
        }
        self.capa_area = area;
        self.capa_valida = true;
        self.progreso = Simulador::nuevo(self.config).ok().map(|simulador| Progreso {
            pos: 0,
            numero: 0,
            llamadas: Llamadas::NINGUNA,
            interprete: Interprete::nuevo(Punto3::ORIGEN, Q64::CERO).con_radios(&self.radios).con_ejes(self.ejes).con_torno(self.torno),
            simulador,
            actual: None,
            terminado: false,
        });
        self.tiempo_pintado = Q64::CERO;
        self.parcial = None;
    }

    fn dibujar_grilla(&self, s: &Surface, area: Rect, c: &ColoresVista) {
        let (r, u, _) = self.camara.ejes();
        let proy = |p: Punto3| self.camara.proyectar_con(p, area, &r, &u);
        // Paso: 1-2-5 × 10ⁿ mm con al menos 24 px entre líneas.
        let paso_de = |k: usize| {
            let mut v = Q64::de_fraccion([1, 2, 5][k % 3], 10);
            for _ in 0..k / 3 {
                v = v * Q64::de_entero(10);
            }
            v
        };
        let mut k = 0;
        let mut paso = paso_de(0);
        while paso * self.camara.escala < Q64::de_entero(24) && k < 40 {
            k += 1;
            paso = paso_de(k);
        }
        let caja = self.resumen.map(|r| r.caja).filter(|c| !c.es_vacia()).unwrap_or(Caja3::new(Punto3::de_enteros(-50, -50, 0), Punto3::de_enteros(50, 50, 0)));
        let margen = paso * Q64::de_entero(2);
        let (x0, x1) = (((caja.min.x - margen) / paso).piso(), ((caja.max.x + margen) / paso).piso() + 1);
        let (y0, y1) = (((caja.min.y - margen) / paso).piso(), ((caja.max.y + margen) / paso).piso() + 1);
        if (x1 - x0) > 400 || (y1 - y0) > 400 {
            return;
        }
        let q = |i: i64| paso * Q64::de_entero(i);
        for i in x0..=x1 {
            linea(s, proy(Punto3::new(q(i), q(y0), Q64::CERO)), proy(Punto3::new(q(i), q(y1), Q64::CERO)), None, c.grilla);
        }
        for j in y0..=y1 {
            linea(s, proy(Punto3::new(q(x0), q(j), Q64::CERO)), proy(Punto3::new(q(x1), q(j), Q64::CERO)), None, c.grilla);
        }
        // Bloque de material: sus 12 aristas.
        if let Some(m) = self.material {
            let esquina = |i: u8| Punto3::new(if i & 1 == 0 { m.min.x } else { m.max.x }, if i & 2 == 0 { m.min.y } else { m.max.y }, if i & 4 == 0 { m.min.z } else { m.max.z });
            let color = mezclar(c.corte, c.fondo, 120);
            for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                linea(s, proy(esquina(a)), proy(esquina(b)), Some(LineStyle::Dashed { dash: 8, gap: 5 }), color);
            }
        }
        // La sujeción: sus aristas enteras (no a trazos) y la cara de arriba cruzada.
        for m in self.sujecion.iter().flatten() {
            let esquina = |i: u8| Punto3::new(if i & 1 == 0 { m.min.x } else { m.max.x }, if i & 2 == 0 { m.min.y } else { m.max.y }, if i & 4 == 0 { m.min.z } else { m.max.z });
            let color = mezclar(c.corte, c.fondo, 170);
            for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7), (4, 7), (5, 6)] {
                linea(s, proy(esquina(a)), proy(esquina(b)), None, color);
            }
        }
        // Ejes del origen de pieza (40 px).
        let o = proy(Punto3::ORIGEN);
        let largo = Q64::de_entero(40) / self.camara.escala;
        for (eje, color) in [(Vector3::X, EJE_X), (Vector3::Y, EJE_Y), (Vector3::Z, EJE_Z)] {
            let fin = proy(Punto3::ORIGEN + eje.escalar(largo));
            linea(s, o, fin, None, color);
        }
    }

    /// Pinta como ejecutado todo lo que hay hasta `tiempo` (incremental).
    fn avanzar_ejecutado(&mut self, pantalla: &Surface, texto: &[u8], c: &ColoresVista, tiempo: Q64) {
        let Some(mut pr) = self.progreso else { return };
        let area = Rect::new(0, 0, self.capa_area.w, self.capa_area.h);
        // SAFETY: capa validada en `dibujar`.
        let s = unsafe { pantalla.mismo_formato(self.capa.as_mut_ptr(), area.w, area.h, area.w) };
        let mut lineas = Lineas::desde_con(texto, pr.pos, pr.numero, pr.llamadas);
        loop {
            if let Some(m) = pr.actual {
                let rapido = m.movimiento.tipo == TipoMovimiento::Rapido;
                let color = if rapido { c.rapido_hecho } else { c.corte_hecho };
                let d = m.duracion();
                let fraccion = if tiempo >= m.tiempo_fin || d <= Q64::CERO { Q64::UNO } else { ((tiempo - m.tiempo_inicio) / d).clamp(Q64::CERO, Q64::UNO) };
                let n = self.cuerdas(&m.movimiento.tramo);
                // En la capa solo las cuerdas completas; el resto va a la pantalla.
                let completas = (fraccion * Q64::de_entero(n)).piso().clamp(0, n);
                self.trazar_cuerdas(&s, area, &m.movimiento.tramo, n, 0, completas, rapido, color);
                self.parcial = (completas < n).then_some((m.movimiento.tramo, Self::t_de(completas, n), fraccion, rapido));
                // Justo en el final, la línea en ejecución sigue siendo esta (como
                // en `Reproductor`): se pasa a la siguiente recién después.
                if tiempo <= m.tiempo_fin {
                    break;
                }
            }
            if pr.terminado {
                break;
            }
            // Siguiente movimiento.
            let mut siguiente = None;
            // Lo que queda de un ciclo fijo, antes de leer otra línea.
            if let Some(m) = pr.interprete.siguiente() {
                match pr.simulador.agregar(&m) {
                    Ok(sm) => siguiente = Some(sm),
                    Err(_) => pr.terminado = true,
                }
            }
            if siguiente.is_none() && !pr.terminado {
                for l in lineas.by_ref() {
                    let Ok(l) = l else { pr.terminado = true; break };
                    match pr.interprete.procesar(&l) {
                        Ok(Some(m)) => match pr.simulador.agregar(&m) {
                            Ok(sm) => {
                                siguiente = Some(sm);
                                break;
                            }
                            Err(_) => {
                                pr.terminado = true;
                                break;
                            }
                        },
                        Ok(None) => {}
                        Err(_) => {
                            pr.terminado = true;
                            break;
                        }
                    }
                }
            }
            // Fin del programa: lo que quedó esperando en la compensación de radio.
            if siguiente.is_none() && !pr.terminado && pr.interprete.fin().is_ok() {
                if let Some(m) = pr.interprete.siguiente() {
                    siguiente = pr.simulador.agregar(&m).ok();
                }
            }
            match siguiente {
                Some(sm) => pr.actual = Some(sm),
                None => {
                    pr.terminado = true;
                    break;
                }
            }
        }
        pr.pos = lineas.posicion();
        pr.numero = lineas.numero();
        pr.llamadas = lineas.llamadas();
        self.progreso = Some(pr);
        self.tiempo_pintado = tiempo;
    }

    /// Fin (ms) del movimiento en ejecución: para avanzar "un paso".
    pub fn fin_movimiento_actual_ms(&self) -> Option<u64> {
        let m = self.progreso?.actual?;
        Some((m.tiempo_fin * Q64::de_entero(1000)).redondear().max(0) as u64)
    }

    /// Estado de la simulación en el último tiempo dibujado (línea en
    /// ejecución, posición de la herramienta).
    pub fn estado(&self) -> Option<EstadoSimulacion> {
        let m = self.progreso?.actual?;
        let t = self.tiempo_pintado.min(m.tiempo_fin);
        Some(EstadoSimulacion {
            tiempo: t,
            posicion: m.posicion_en_tiempo(t),
            indice_movimiento: m.indice,
            linea: m.linea(),
            tipo: m.movimiento.tipo,
            avance: m.avance,
        })
    }

    /// ¿La capa alcanza para dibujar en `area`? Si no, la vista queda lisa y la app lo dice
    /// ([`CAPA_CHICA`]).
    pub fn capa_alcanza(&self, area: Rect) -> bool {
        (area.w as usize) * (area.h as usize) <= self.capa.len()
    }

    /// Dibuja la vista. `tiempo_ms`: instante de la simulación (None = solo el
    /// recorrido). Si la capa no alcanza para el área, la deja lisa ([`capa_alcanza`]).
    ///
    /// Los avisos (la indicación de la ventana de acercar, el error del programa, la capa
    /// chica) no los escribe: la app los muestra con las piezas del catálogo, leyendo
    /// [`esperando_ventana`](Self::esperando_ventana), [`error`](Self::error) y
    /// [`capa_alcanza`](Self::capa_alcanza).
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, texto: &[u8], tiempo_ms: Option<u64>) {
        self.area = area;
        let c = ColoresVista::de_paleta(p);
        if !self.capa_alcanza(area) {
            s.fill_rect(area, c.fondo);
            return;
        }
        if !self.capa_valida || self.capa_area.w != area.w || self.capa_area.h != area.h {
            self.rehacer_capa(s, texto, &c, area);
        }
        if let Some(ms) = tiempo_ms {
            let t = Q64::de_fraccion(ms.min(i64::MAX as u64) as i64, 1000);
            if t < self.tiempo_pintado {
                // Volvió atrás: se rehace la capa sin lo ejecutado.
                self.rehacer_capa(s, texto, &c, area);
            }
            self.avanzar_ejecutado(s, texto, &c, t);
        }
        // Capa → pantalla.
        // SAFETY: la capa tiene al menos w×h u32.
        let capa = unsafe { s.mismo_formato(self.capa.as_mut_ptr(), area.w, area.h, area.w) };
        s.con_recorte(area).blit(area.x, area.y, &capa);

        let sv = s.con_recorte(area);
        // Trocito en curso (desde la última cuerda completa hasta la herramienta).
        if let (Some(_), Some((tramo, desde, hasta, rapido))) = (tiempo_ms, self.parcial) {
            let (r, u, _) = self.camara.ejes();
            let a = self.camara.proyectar_con(tramo.evaluar(desde), area, &r, &u);
            let b = self.camara.proyectar_con(tramo.evaluar(hasta), area, &r, &u);
            let estilo = if rapido { Some(LineStyle::Dashed { dash: 6, gap: 4 }) } else { None };
            linea(&sv, a, b, estilo, if rapido { c.rapido_hecho } else { c.corte_hecho });
        }
        // Herramienta.
        if tiempo_ms.is_some() {
            if let Some(e) = self.estado() {
                let (x, y) = self.camara.proyectar(e.posicion, area);
                let (x, y) = (x.clamp(-10_000, 10_000) as i32, y.clamp(-10_000, 10_000) as i32);
                let (_, arriba, _) = self.camara.ejes();
                let eje = self.camara.proyectar(e.posicion + arriba.escalar(Q64::de_entero(36) / self.camara.escala), area);
                linea(&sv, (x as i64, y as i64), eje, None, c.herramienta);
                sv.fill_circle(x, y, 6, c.herramienta);
                sv.fill_circle(x, y, 3, c.fondo);
            }
        }
        // Brújula de ejes (abajo a la izquierda).
        let (r, u, _) = self.camara.ejes();
        let (bx, by) = (area.x + 44, area.bottom() as i32 - 44);
        for (eje, color, letra) in [(Vector3::X, EJE_X, "X"), (Vector3::Y, EJE_Y, "Y"), (Vector3::Z, EJE_Z, "Z")] {
            let dx = (eje.punto(&r) * Q64::de_entero(30)).redondear();
            let dy = (eje.punto(&u) * Q64::de_entero(30)).redondear();
            linea(&sv, (bx as i64, by as i64), ((bx as i64) + dx, (by as i64) - dy), None, color);
            dibujar_texto_con(&sv, bx + dx as i32 * 4 / 3 - 4, by - dy as i32 * 4 / 3 - 8, letra, &Fuente::PEQUENA, color);
        }
        if self.ventana.activo() {
            self.ventana.dibujar(&sv, self.raton, c.herramienta);
        }
    }
}

/// Para que la app pueda convertir el error de la vista a la línea del editor.
pub fn linea_de_error(e: &ErrorSimulacion) -> Option<u32> {
    match e {
        ErrorSimulacion::Trayectoria(ErrorTrayectoria { linea, .. }) | ErrorSimulacion::Multieje { linea } => Some(*linea),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    const AREA: Rect = Rect::new(0, 0, 400, 300);

    #[test]
    fn vistas_estandar_proyectan_bien() {
        let mut c = Camara { objetivo: Punto3::ORIGEN, escala: Q64::UNO, orientacion: Cuaternion::IDENTIDAD };
        let centro = (200i64, 150i64);
        let cerca = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
        c.superior();
        assert!(cerca(c.proyectar(Punto3::de_enteros(10, 0, 0), AREA), (centro.0 + 10, centro.1)));
        assert!(cerca(c.proyectar(Punto3::de_enteros(0, 10, 0), AREA), (centro.0, centro.1 - 10)), "Y hacia arriba");
        c.frontal();
        assert!(cerca(c.proyectar(Punto3::de_enteros(10, 0, 0), AREA), (centro.0 + 10, centro.1)));
        assert!(cerca(c.proyectar(Punto3::de_enteros(0, 0, 10), AREA), (centro.0, centro.1 - 10)), "Z hacia arriba");
        assert!(cerca(c.proyectar(Punto3::de_enteros(0, 50, 0), AREA), centro), "Y es profundidad");
        c.lateral();
        assert!(cerca(c.proyectar(Punto3::de_enteros(0, 10, 0), AREA), (centro.0 + 10, centro.1)));
    }

    #[test]
    fn las_siete_vistas_y_la_orbita_libre() {
        let mut c = Camara { objetivo: Punto3::ORIGEN, escala: Q64::UNO, orientacion: Cuaternion::IDENTIDAD };
        let centro = (200i64, 150i64);
        let cerca = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
        let p = |x, y, z| Punto3::de_enteros(x, y, z);
        // (vista, punto, dónde cae): +X, +Y o +Z a 10 mm.
        let casos: [(fn(&mut Camara), Punto3, (i64, i64)); 7] = [
            (Camara::superior, p(0, 10, 0), (centro.0, centro.1 - 10)),
            (Camara::frontal, p(0, 0, 10), (centro.0, centro.1 - 10)),
            (Camara::atras, p(10, 0, 0), (centro.0 - 10, centro.1)),
            (Camara::abajo, p(0, 10, 0), (centro.0, centro.1 + 10)),
            (Camara::lateral, p(0, 10, 0), (centro.0 + 10, centro.1)),
            (Camara::izquierda, p(0, 10, 0), (centro.0 - 10, centro.1)),
            (Camara::isometrica, p(0, 0, 10), (centro.0, centro.1 - 8)),
        ];
        for (i, (vista, punto, esperado)) in casos.iter().enumerate() {
            vista(&mut c);
            assert!(cerca(c.proyectar(*punto, AREA), *esperado), "vista {i}: {:?}", c.proyectar(*punto, AREA));
            // Los ejes quedan ortonormales.
            let (r, u, h) = c.ejes();
            for (a, b) in [(r, u), (u, h), (h, r)] {
                assert!(a.punto(&b).abs() < Q64::de_fraccion(1, 10_000));
            }
        }
        // Desde arriba también gira (con azimut/elevación había un punto muerto),
        // y 628 px ≈ 2π: una vuelta entera vuelve casi a donde estaba.
        c.superior();
        let antes = c.proyectar(p(10, 0, 0), AREA);
        c.orbitar(0, 157);
        assert!(!cerca(c.proyectar(p(0, 10, 0), AREA), (centro.0, centro.1 - 10)), "se movió");
        c.orbitar(0, -157);
        for _ in 0..4 {
            c.orbitar(157, 0);
        }
        let despues = c.proyectar(p(10, 0, 0), AREA);
        assert!((antes.0 - despues.0).abs() <= 1 && (antes.1 - despues.1).abs() <= 1, "{antes:?} {despues:?}");
        // Alrededor de un punto: ese punto no se mueve en la pantalla.
        c.isometrica();
        let pivote = p(30, -20, 5);
        let en = c.proyectar(pivote, AREA);
        c.orbitar_alrededor(pivote, 37, -23);
        assert!(cerca(c.proyectar(pivote, AREA), en));
        let otro = c.punto_en(Point2D::new(en.0 as i32, en.1 as i32), AREA);
        assert!(cerca(c.proyectar(otro, AREA), en), "punto_en es la inversa de proyectar");
    }

    #[test]
    fn encuadrar_y_zoom_hacia_el_puntero() {
        let mut c = Camara::default();
        c.superior();
        let caja = Caja3::new(Punto3::de_enteros(0, 0, 0), Punto3::de_enteros(100, 50, 0));
        c.encuadrar(caja, AREA);
        // 100 mm en (400/2 − 40)·2 = 320 px → 3,2 px/mm.
        assert_eq!(c.escala, Q64::de_fraccion(16, 5));
        let (x0, _) = c.proyectar(caja.min, AREA);
        let (x1, _) = c.proyectar(caja.max, AREA);
        assert_eq!((x0, x1), (40, 360));
        // El punto bajo el puntero no se mueve con el zoom.
        let puntero = Point2D::new(300, 100);
        let antes = c.proyectar(Punto3::de_enteros(78, 40, 0), AREA);
        c.zoom(3, puntero, AREA);
        let despues = c.proyectar(Punto3::de_enteros(78, 40, 0), AREA);
        let d0 = (antes.0 - 300, antes.1 - 100);
        let d1 = (despues.0 - 300, despues.1 - 100);
        assert!(d1.0.abs() >= d0.0.abs() && (d1.0 * d0.0) >= 0, "se aleja del puntero en la misma dirección");
    }

    #[test]
    fn recorte_de_segmentos() {
        let r = Rect::new(0, 0, 100, 100);
        assert_eq!(recortar((-50, 50), (150, 50), r), Some(((0, 50), (99, 50))));
        assert_eq!(recortar((-50, -50), (-10, -10), r), None);
        assert_eq!(recortar((10, 10), (20, 20), r), Some(((10, 10), (20, 20))));
        assert!(recortar((-1_000_000_000_000, 50), (1_000_000_000_000, 50), r).is_some());
    }

    fn px(w: u32, h: u32) -> (std::vec::Vec<u32>, std::vec::Vec<u32>) {
        (vec![0u32; (w * h) as usize], vec![0u32; (w * h) as usize])
    }

    #[test]
    fn simulacion_incremental_igual_a_dibujar_de_una() {
        // Pintar lo ejecutado de a poco tiene que dar lo mismo que de una vez.
        let texto = b"G0 X0 Y0 Z5\nG1 Z0 F600\nG1 X40\nG2 X40 Y40 I0 J20\nG1 X0\nG0 Z5\n";
        let p = Paleta::oscura();
        let (mut capa1, mut pant1) = px(AREA.w, AREA.h);
        let (mut capa2, mut pant2) = px(AREA.w, AREA.h);
        let s1 = unsafe { Surface::new(pant1.as_mut_ptr(), AREA.w, AREA.h, AREA.w, 16, 8, 0) };
        let s2 = unsafe { Surface::new(pant2.as_mut_ptr(), AREA.w, AREA.h, AREA.w, 16, 8, 0) };
        let mut v1 = VistaTrayectoria::nueva(&mut capa1);
        let mut v2 = VistaTrayectoria::nueva(&mut capa2);
        v1.cargar(texto, 1, AREA, true);
        v2.cargar(texto, 1, AREA, true);
        let total = v1.duracion_ms();
        assert!(total > 0);
        let fin = total * 3 / 5;
        let mut t = 0;
        while t < fin {
            v1.dibujar(&s1, &p, AREA, texto, Some(t));
            t += 37;
        }
        v1.dibujar(&s1, &p, AREA, texto, Some(fin));
        v2.dibujar(&s2, &p, AREA, texto, Some(fin));
        assert!(pant1 == pant2, "incremental ≠ de una vez");
        assert_eq!(v1.estado().unwrap().linea, v2.estado().unwrap().linea);
        // Volver atrás también coincide.
        v1.dibujar(&s1, &p, AREA, texto, Some(total / 5));
        v2.invalidar();
        v2.dibujar(&s2, &p, AREA, texto, Some(total / 5));
        assert!(pant1 == pant2, "al retroceder");
        assert!(pant1.iter().any(|&c| c == s1.pack(p.acento)), "hay recorrido ejecutado pintado");
    }

    #[test]
    fn linea_en_ejecucion_y_errores() {
        let texto = b"G21\nG0 X0 Y0\nG1 X10 F600\n(pausa)\nG1 Y10\n";
        let (mut capa, mut pant) = px(AREA.w, AREA.h);
        let s = unsafe { Surface::new(pant.as_mut_ptr(), AREA.w, AREA.h, AREA.w, 16, 8, 0) };
        let mut v = VistaTrayectoria::nueva(&mut capa);
        v.cargar(texto, 7, AREA, true);
        v.dibujar(&s, &Paleta::clara(), AREA, texto, Some(1500));
        assert_eq!(v.estado().unwrap().linea, 5);
        let malo = b"G1 X1 F100\nG2 X5 Y0 I1 J0\n";
        v.cargar(malo, 8, AREA, true);
        assert_eq!(v.error().and_then(linea_de_error), Some(2));
        v.dibujar(&s, &Paleta::clara(), AREA, malo, None);
        // Capa chica: aviso en vez de escribir fuera del buffer.
        let mut chica = vec![0u32; 10];
        let mut v = VistaTrayectoria::nueva(&mut chica);
        v.dibujar(&s, &Paleta::clara(), AREA, texto, None);
    }

    #[test]
    fn zoom_ventana_llena_el_area() {
        let mut c = Camara { objetivo: Punto3::ORIGEN, escala: Q64::UNO, orientacion: Cuaternion::IDENTIDAD };
        c.superior();
        // Ventana de 40 × 20 px alrededor del punto (50, 25): 400/40 = 10, 300/20 = 15 → ×10.
        let p = c.proyectar(Punto3::de_enteros(50, 25, 0), AREA);
        let (a, b) = (Point2D::new(p.0 as i32 - 20, p.1 as i32 - 10), Point2D::new(p.0 as i32 + 20, p.1 as i32 + 10));
        assert!(c.zoom_ventana(b, a, AREA), "las esquinas en cualquier orden");
        assert_eq!(c.escala, Q64::de_entero(10));
        assert_eq!(c.proyectar(Punto3::de_enteros(50, 25, 0), AREA), (200, 150), "el centro de la ventana al centro");
        // Más chica que el mínimo: no toca nada.
        let antes = c;
        assert!(!c.zoom_ventana(Point2D::new(10, 10), Point2D::new(10 + VENTANA_MIN - 1, 80), AREA));
        assert_eq!(c, antes);
    }

    #[test]
    fn gesto_de_la_ventana() {
        let mut z = ZoomVentana::default();
        assert_eq!(z.evento(&Evento::MouseClick(Point2D::new(10, 10)), AREA), PasoVentana::Ninguno, "apagado no se mete");
        z.empezar();
        // Fuera del área, sin esquina: sigue para los menús.
        assert_eq!(z.evento(&Evento::MouseClick(Point2D::new(500, 10)), AREA), PasoVentana::Ninguno);
        assert_eq!(z.evento(&Evento::MouseClick(Point2D::new(10, 10)), AREA), PasoVentana::Usado);
        assert_eq!(z.evento(&Evento::MouseSuelto(Point2D::new(11, 11)), AREA), PasoVentana::Usado, "soltar en el lugar: modo dos clics");
        assert_eq!(z.evento(&Evento::MouseMove(Point2D::new(60, 40)), AREA), PasoVentana::Usado);
        assert_eq!(z.evento(&Evento::MouseClick(Point2D::new(60, 40)), AREA), PasoVentana::Aplicar(Point2D::new(10, 10), Point2D::new(60, 40)));
        assert!(!z.activo());
        z.empezar();
        z.evento(&Evento::MouseClick(Point2D::new(10, 10)), AREA);
        assert_eq!(z.evento(&Evento::TeclaPresionada(crate::teclado::codigo::ESC), AREA), PasoVentana::Usado);
        assert!(!z.activo() && z.desde().is_none());
    }
}
