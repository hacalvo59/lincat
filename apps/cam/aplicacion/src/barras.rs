//! Las barras de íconos chicos del CAM: la de acceso rápido (en la barra de menú) y la que flota
//! sobre el ensamblaje. Son barras de herramientas del catálogo: una tabla por barra, armada en
//! tiempo de compilación con su lista de botones; la función de cada botón es su ayuda, y el
//! dibujo de cada ícono lo hace el CAM (sus íconos de dos tonos).

use crate::cinta::caja_flotante;
use crate::iconos::{self as ic, Ico};
use crate::id;
use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{capa, widget};
use rustgraph_interfaz::capas::Renglones;
use rustgraph_logica::tensor::{c0, estado};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Relaciones, TensorWidget};
use rustgraph_render::{Rgb, Surface};

/// Botón de una barra chica: ícono, comando de la app y ayuda. `id` 0 = separador.
pub struct BotonChico {
    pub icono: Ico,
    pub id: u16,
    pub ayuda: &'static str,
}

pub const fn bc(icono: Ico, id: u16, ayuda: &'static str) -> BotonChico {
    BotonChico { icono, id, ayuda }
}
pub const SEPARADOR: BotonChico = BotonChico { icono: ic::BORRAR, id: 0, ayuda: "" };

/// Lado de cada botón.
const LADO: i64 = 30;
/// Lo que ocupa a lo ancho un separador (con lo que lo separa del siguiente).
const ANCHO_SEPARADOR: i64 = 9;
/// Entre un botón y otro (el de la barra del catálogo).
const ENTRE: i64 = 2;
/// Lo que deja la barra del catálogo a la izquierda y arriba de lo de adentro.
const IZQUIERDA: i64 = 6;
const ARRIBA: i64 = 4;

/// Lo que miden a lo ancho los botones de una barra, uno al lado del otro.
const fn ancho_botones(botones: &[BotonChico]) -> i64 {
    let (mut w, mut i) = (0, 0);
    while i < botones.len() {
        w += if botones[i].id == 0 { ANCHO_SEPARADOR } else { LADO + ENTRE };
        i += 1;
    }
    w
}

const fn q(v: i64) -> Q64 {
    Q64((v as i128) << 64)
}

/// La tabla de una barra: el fondo y, adentro, cada botón (o separador) en fila.
const fn tabla<const N: usize>(botones: &'static [BotonChico]) -> Relaciones<N, 0> {
    assert!(N == botones.len() + 1, "una fila por botón, más la barra");
    let mut r = Relaciones::nueva();
    let ancho = IZQUIERDA + ancho_botones(botones) + IZQUIERDA;
    let barra = declarar(r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(ancho), q(LADO + 2 * ARRIBA)]), ""));
    let mut i = 0;
    while i < botones.len() {
        let b = &botones[i];
        if b.id == 0 {
            declarar(r.agregar(widget::SEPARADOR, "", Lugar::Dentro { de: barra, ancho: q(ANCHO_SEPARADOR - ENTRE), alto: q(LADO) }, ""));
        } else {
            declarar(r.agregar(widget::HERRAMIENTA, b.ayuda, Lugar::Dentro { de: barra, ancho: q(LADO), alto: q(LADO) }, b.ayuda));
            declarar(r.ayuda(b.ayuda));
        }
        i += 1;
    }
    r
}

/// Las funciones de una barra: la de la fila e es la ayuda de su botón (la barra no tiene).
const fn funciones<const N: usize>(botones: &'static [BotonChico]) -> [&'static str; N] {
    let mut f = ["la barra"; N];
    let mut i = 0;
    while i < botones.len() {
        f[i + 1] = botones[i].ayuda;
        i += 1;
    }
    f
}

/// Filas de la barra de acceso rápido y de la del ensamblaje.
pub const NR: usize = RAPIDA.len() + 1;
pub const NE: usize = VISTA_PROGRAMA.len() + 1;
/// Los tensores que toman las dos barras de la reserva de `main`.
pub const TENSORES: usize = NR + NE;

static TABLA_RAPIDA: Relaciones<NR, 0> = tabla(RAPIDA);
static FUNCIONES_RAPIDA: [&str; NR] = funciones(RAPIDA);
static TABLA_ENSAMBLE: Relaciones<NE, 0> = tabla(VISTA_PROGRAMA);
static FUNCIONES_ENSAMBLE: [&str; NE] = funciones(VISTA_PROGRAMA);

/// La barra de acceso rápido y la del ensamblaje.
pub type BarraRapida<'a> = BarraChica<'a, NR>;
pub type BarraEnsamble<'a> = BarraChica<'a, NE>;

/// Los dibujos de los botones, para el dibujo del catálogo.
struct Dibujos(&'static [BotonChico]);

impl Renglones for Dibujos {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_icono(&self, e: u8, _k: usize, s: &Surface, cx: i32, cy: i32, lado: u32, base: Rgb, acento: Rgb) {
        if let Some(b) = (e as usize).checked_sub(1).and_then(|i| self.0.get(i)) {
            b.icono.dibujar(s, cx, cy, lado, base, acento);
        }
    }
}

/// Barra de íconos chicos: la de acceso rápido o la flotante (con su caja y su sombra).
pub struct BarraChica<'a, const N: usize> {
    botones: &'static [BotonChico],
    d: Director<'static, &'a mut [TensorWidget], N, 0>,
    /// Esquina de la barra (la fija quien la dibuja).
    origen: Point2D,
    flotante: bool,
}

/// Carga la tabla de una barra. Si no carga es una falla del programa (la tabla es fija y la
/// prueban las pruebas): lo dice y para.
fn cargar<'a, const N: usize>(tabla: &'static Relaciones<N, 0>, funciones: &'static [&'static str; N], tensores: &'a mut [TensorWidget]) -> Director<'static, &'a mut [TensorWidget], N, 0> {
    let app = Aplicacion { funciones, condiciones: &[], textos: &[], paneles: &[], pantalla: [q(1920), q(1080)] };
    let mut d = match Director::cargar(tabla, &app, tensores) {
        Ok(d) => d,
        Err(e) => {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("una barra chica del CAM no se pudo cargar: {t}")
        }
    };
    // El fondo y el borde de la barra no se ven: va sobre la barra de menú o en su caja.
    let apagadas = d.encender(0, capa::CONTENIDO, false) && d.encender(0, capa::BORDE, false);
    assert!(apagadas, "la barra chica tiene fondo y borde");
    d
}

impl<'a> BarraChica<'a, NR> {
    /// La de acceso rápido, en la barra de menú.
    pub fn rapida(tensores: &'a mut [TensorWidget]) -> Self {
        Self { botones: RAPIDA, d: cargar(&TABLA_RAPIDA, &FUNCIONES_RAPIDA, tensores), origen: Point2D::new(0, 0), flotante: false }
    }
}

impl<'a> BarraChica<'a, NE> {
    /// La que flota sobre el ensamblaje.
    pub fn ensamble(tensores: &'a mut [TensorWidget]) -> Self {
        Self { botones: VISTA_PROGRAMA, d: cargar(&TABLA_ENSAMBLE, &FUNCIONES_ENSAMBLE, tensores), origen: Point2D::new(0, 0), flotante: true }
    }
}

impl<'a, const N: usize> BarraChica<'a, N> {
    fn margen(&self) -> i32 {
        if self.flotante { 4 } else { 0 }
    }

    /// Ancho total de la barra.
    pub fn ancho(&self) -> u32 {
        (ancho_botones(self.botones) as i32 + 2 * self.margen()) as u32
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.origen.x, self.origen.y, self.ancho(), (LADO as i32 + 2 * self.margen()) as u32)
    }

    /// Ubica la barra con su esquina en `p`.
    pub fn ubicar(&mut self, p: Point2D) {
        if p == self.origen {
            return;
        }
        self.origen = p;
        let m = self.margen() as i64;
        let ancho = IZQUIERDA + ancho_botones(self.botones) + IZQUIERDA;
        // Mover la barra entera no cambia nada de lo de adentro: siempre entra.
        let _ = self.d.poner_lugar(0, [q(p.x as i64 + m - IZQUIERDA), q(p.y as i64 + m - ARRIBA), q(ancho), q(LADO + 2 * ARRIBA)]);
    }

    /// Dónde está el botón `i` de la lista (para las pruebas).
    pub fn rect_boton(&self, i: usize) -> Rect {
        let Some(t) = self.d.tensor(i as u8 + 1) else { return Rect::new(0, 0, 0, 0) };
        let [x, y, w, h] = t.rect(rustgraph_logica::Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
    }

    /// Lo que se ve de cada botón: encima, hundido (lo demás del estado, y la barra y sus rayas,
    /// no cambian el dibujo).
    fn foto(&self) -> [u128; N] {
        let visto = (estado::ENCIMA | estado::PRESIONADO) as u128;
        let boton = |e: usize| e.checked_sub(1).and_then(|i| self.botones.get(i)).is_some_and(|b| b.id != 0);
        core::array::from_fn(|e| if boton(e) { self.d.tensor(e as u8).map_or(0, |t| t.bits(c0::ESTADO) as u128 & visto) } else { 0 })
    }

    /// `(redibujar, id, usado)`. Un clic sobre la barra (aunque no en un botón) la usa igual.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<u16>, bool) {
        let p = match *ev {
            Evento::MouseMove(p) | Evento::MouseClick(p) | Evento::MouseSuelto(p) => p,
            _ => return (false, None, false),
        };
        let antes = self.foto();
        let hundido = antes.iter().any(|&b| b & estado::PRESIONADO as u128 != 0);
        let s = self.d.vuelta(&Entrada::de_evento(ev, p), 0);
        let id = s.funciones().last().and_then(|&f| self.botones.get((f as usize).checked_sub(1)?)).map(|b| b.id);
        let usado = match *ev {
            Evento::MouseClick(p) => self.rect().contains(p),
            Evento::MouseSuelto(_) => hundido,
            _ => false,
        };
        (antes != self.foto() || id.is_some(), id, usado)
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        if self.flotante {
            caja_flotante(s, self.rect(), 8, p);
        }
        rustgraph_interfaz::capas::dibujar_widgets_con(s, p, &self.d, &[], &Dibujos(self.botones));
    }

    /// Ayuda del botón bajo el puntero (llamar al final, queda encima).
    pub fn dibujar_ayuda(&self, s: &Surface, p: &Paleta) {
        rustgraph_interfaz::capas::dibujar_listas(s, p, &self.d, &[]);
    }

    /// El director (para las pruebas).
    pub fn director(&self) -> &Director<'static, &'a mut [TensorWidget], N, 0> {
        &self.d
    }
}

/// Acceso rápido, en la barra de menú.
pub const RAPIDA: &[BotonChico] = &[
    bc(ic::NUEVO, id::NUEVO, "Nuevo (Ctrl+N)"),
    bc(ic::ABRIR, id::ABRIR, "Abrir (Ctrl+O)"),
    bc(ic::GUARDAR, id::GUARDAR, "Guardar (Ctrl+S)"),
    SEPARADOR,
    bc(ic::DESHACER, id::DESHACER, "Deshacer (Ctrl+Z)"),
    bc(ic::REHACER, id::REHACER, "Rehacer (Ctrl+Y)"),
];

/// Barra flotante de la vista del modelo.
pub const VISTA_MODELO: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::INFERIOR, id::VISTA_ABAJO, "Inferior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frente"),
    bc(ic::FONDO, id::VISTA_ATRAS, "Fondo"),
    bc(ic::LATERAL_IZQ, id::VISTA_IZQUIERDA, "Lateral izquierdo"),
    bc(ic::LATERAL, id::LATERAL, "Lateral derecho"),
    SEPARADOR,
    bc(ic::VISTA_SOLIDO, id::ESTILO_SOLIDO, "Sólido (sombreado con aristas)"),
    bc(ic::VISTA_TRANSPARENTE, id::ESTILO_TRANSPARENTE, "Transparente (se ve lo de atrás)"),
    bc(ic::VISTA_ALAMBRE, id::ESTILO_ALAMBRE, "Alambre (solo aristas)"),
    SEPARADOR,
    bc(ic::CROQUIS, id::VER_CROQUIS, "Volver al croquis"),
];

/// Barra flotante de la vista del programa.
pub const VISTA_PROGRAMA: &[BotonChico] = &[
    bc(ic::ENCUADRAR, id::ENCUADRAR, "Encuadrar (ver todo)"),
    SEPARADOR,
    bc(ic::ISOMETRICA, id::ISOMETRICA, "Isométrica"),
    bc(ic::SUPERIOR, id::SUPERIOR, "Superior"),
    bc(ic::INFERIOR, id::VISTA_ABAJO, "Inferior"),
    bc(ic::FRONTAL, id::FRONTAL, "Frente"),
    bc(ic::FONDO, id::VISTA_ATRAS, "Fondo"),
    bc(ic::LATERAL_IZQ, id::VISTA_IZQUIERDA, "Lateral izquierdo"),
    bc(ic::LATERAL, id::LATERAL, "Lateral derecho"),
];


#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec;
    use std::vec::Vec;

    fn tensores(n: usize) -> &'static mut [TensorWidget] {
        Vec::leak(vec![TensorWidget::nuevo(); n])
    }

    /// Donde iba cada botón en la barra de antes: uno al lado del otro, `lado + 2` (el
    /// separador, 9), corridos 4 en la flotante.
    fn como_antes(botones: &[BotonChico], origen: Point2D, flotante: bool) -> Vec<Rect> {
        let pad = if flotante { 4 } else { 0 };
        let mut x = origen.x + pad;
        let mut v = Vec::new();
        for b in botones {
            if b.id != 0 {
                v.push(Rect::new(x, origen.y + pad, 30, 30));
            }
            x += if b.id == 0 { 9 } else { 32 };
        }
        v
    }

    fn reales<const N: usize>(b: &BarraChica<N>, botones: &[BotonChico]) -> Vec<Rect> {
        (0..botones.len()).filter(|&i| botones[i].id != 0).map(|i| b.rect_boton(i)).collect()
    }

    /// Los botones van donde iban, del mismo tamaño, en las dos barras; la barra mide lo mismo.
    #[test]
    fn los_botones_van_donde_iban() {
        let mut r = BarraChica::rapida(tensores(NR));
        let o = Point2D::new(560, 7);
        r.ubicar(o);
        assert_eq!(reales(&r, RAPIDA), como_antes(RAPIDA, o, false));
        assert_eq!(r.rect(), Rect::new(560, 7, 5 * 32 + 9, 30));
        let mut e = BarraChica::ensamble(tensores(NE));
        let o = Point2D::new(700, 200);
        e.ubicar(o);
        assert_eq!(reales(&e, VISTA_PROGRAMA), como_antes(VISTA_PROGRAMA, o, true));
        assert_eq!(e.rect(), Rect::new(700, 200, 8 * 32 + 9 + 8, 38), "encuadrar y las siete vistas");
        // Se mueve con la ventana.
        e.ubicar(Point2D::new(100, 50));
        assert_eq!(reales(&e, VISTA_PROGRAMA), como_antes(VISTA_PROGRAMA, Point2D::new(100, 50), true));
    }

    /// El clic y soltar encima da su comando; soltar afuera, nada; el puntero encima pide
    /// dibujar una vez; un clic en la caja de la flotante (entre botones) la usa igual.
    #[test]
    fn contesta_como_antes() {
        let mut r = BarraChica::rapida(tensores(NR));
        r.ubicar(Point2D::new(560, 7));
        let guardar = r.rect_boton(2).centro();
        assert_eq!(r.procesar(&Evento::MouseClick(guardar)), (true, None, true));
        assert_eq!(r.procesar(&Evento::MouseSuelto(guardar)), (true, Some(id::GUARDAR), true));
        r.procesar(&Evento::MouseClick(guardar));
        let afuera = Point2D::new(10, 300);
        let (_, nada, usado) = r.procesar(&Evento::MouseSuelto(afuera));
        assert_eq!((nada, usado), (None, true), "soltar afuera no corre nada");
        assert!(r.procesar(&Evento::MouseMove(guardar)).0);
        assert!(!r.procesar(&Evento::MouseMove(Point2D::new(guardar.x + 1, guardar.y))).0);
        assert!(r.procesar(&Evento::MouseMove(afuera)).0);
        assert_eq!(r.procesar(&Evento::MouseClick(afuera)), (false, None, false));
        let mut e = BarraChica::ensamble(tensores(NE));
        e.ubicar(Point2D::new(700, 200));
        let raya = Point2D::new(e.rect_boton(0).right() as i32 + 4, 210);
        assert_eq!(e.procesar(&Evento::MouseClick(raya)), (false, None, true));
    }

    /// Se dibujan los íconos del CAM (en los dos temas, la flotante con su caja) y la ayuda del
    /// botón bajo el puntero, debajo de él.
    #[test]
    fn se_dibuja_con_sus_iconos_y_su_ayuda() {
        let (w, h) = (900usize, 300usize);
        let mut px = vec![0u32; w * h];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w as u32, h as u32, w as u32, 16, 8, 0) };
        let mut e = BarraChica::ensamble(tensores(NE));
        e.ubicar(Point2D::new(300, 20));
        for pa in [Paleta::clara(), Paleta::oscura()] {
            s.clear(pa.fondo);
            e.dibujar(&s, &pa);
            let caja = px[(e.rect().y as usize + 2) * w + e.rect().x as usize + 10];
            for i in [0usize, 2, 3, 4, 5] {
                let r = e.rect_boton(i);
                assert!((r.y..r.bottom() as i32).any(|y| (r.x..r.right() as i32).any(|x| px[y as usize * w + x as usize] != caja)), "el ícono {i}");
            }
        }
        let r = e.rect_boton(2);
        e.procesar(&Evento::MouseMove(r.centro()));
        let antes = px.clone();
        e.dibujar_ayuda(&s, &Paleta::oscura());
        assert!((r.bottom() as usize..h).any(|y| (0..w).any(|x| px[y * w + x] != antes[y * w + x])), "la ayuda, debajo");
    }
}
