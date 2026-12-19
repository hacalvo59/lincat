//! rustgraph-widgets: widgets de usuario sobre RustGraph.
//! Provee `Widget` (trait), `Label`, `Button`, `Checkbox`, `Slider`, `Panel`,
//! `Ventana`, `Grid`, `ScrollArea`, `ComboBox`, `Menu` y `Theme`.
//! Temas planos (`Theme::plano_claro/oscuro`) con íconos monocromo de `rustgraph-aspecto`.
//! Todo dibuja sobre una `Surface` de `rustgraph-render`; no abre pantalla ni
//! lee hardware por sí mismo. Es librería pura.
//!
//! #![no_std]

#![no_std]

use core::cell::Cell;
use motor::{Point2D, Rect};
use rustgraph_render::{Surface, Rgb, Estilo, Capa, Pintura, Lado, NORMAL, HOVER, PRESIONADO, FOCO};
use rustgraph_dialecto::{Objeto, Caracteristicas, Transform};
use bus::Evento;
use rustgraph_texto::{dibujar_texto, ancho_texto, alto_texto, u32_a_dec, dibujar_texto_con, ancho_texto_con, Fuente};
use rustgraph_teclado::codigo;

/// Cuántos widgets de cada tipo lleva un panel (y opciones un combo o un menú).
pub const MAX_POR_TIPO: usize = 8;

/// Se pidieron más de [`MAX_POR_TIPO`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Demasiadas {
    pub pedidas: usize,
}

impl Demasiadas {
    /// Qué pasó y cómo arreglarlo.
    pub const fn mensaje(&self) -> &'static str {
        "se pidieron más de 8; repartilas en dos o usá una lista"
    }
}
pub use rustgraph_aspecto::{Icono, Paleta, mezclar};

// ══════════════════════════════════════════════════════════════════════════════
// 1. TEMA PERSONALIZABLE (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

/// Colores y estilo visual de la interfaz.
#[derive(Copy, Clone, Debug)]
pub struct Theme {
    /// Fondo general de la aplicación (capa de fondo)
    pub fondo_app: Rgb,
    /// Fondo de paneles y contenedores (capa intermedia)
    pub fondo_panel: Rgb,
    /// Color de botón en estado normal (capa de relleno)
    pub boton_normal: Rgb,
    /// Color de botón en estado activo (capa de relleno + resalte)
    pub boton_activo: Rgb,
    /// Color del borde (capa de contorno)
    pub borde: Rgb,
    /// Color del título de la ventana (capa de texto)
    pub titulo: Rgb,
    /// Color del texto (capa de etiqueta)
    pub texto: Rgb,
    /// Color del foco/selección (capa de resalte)
    pub focus: Rgb,
    /// Color del hover (capa de interacción)
    pub hover: Rgb,
    /// Radio de las esquinas (0 = rectángulos afilados, 2-3 = estilo moderno)
    /// Las capas de esquinas rojas usan este radio; valores >3 no benefician a escala píxel.
    pub corner_radius: u32,
    /// Grosor del borde
    pub border_width: u32,

    // ── Estilos por capas (SDF + composición): acabado con capas ──
    /// Estilo del botón: sombra suave, degradado por estado, bisel, borde y resplandor de foco.
    pub boton: Estilo,
    /// Estilo de paneles y contenedores.
    pub panel: Estilo,
    /// Estilo de la ventana (sombra grande, superficie y borde).
    pub ventana: Estilo,
    /// Estilo del riel del slider.
    pub slider_riel: Estilo,
    /// Estilo del pulgar del slider.
    pub slider_pomo: Estilo,

    // ── Aspecto plano (paleta + estilos extra) ──
    /// Paleta base de la que salen los colores del tema.
    pub paleta: Paleta,
    /// `true` = dibujo plano moderno (cabecera, íconos, controles redondos);
    /// `false` = acabado clásico por capas.
    pub plano: bool,
    /// Alto de la barra de título / cabecera.
    pub alto_cabecera: u32,
    /// Radio de esquina de ventanas, tarjetas y menús emergentes.
    pub radio_ventana: u32,
    /// Botón de acción sugerida (relleno con acento).
    pub boton_sugerido: Estilo,
    /// Botón de acción destructiva.
    pub boton_destructivo: Estilo,
    /// Casilla sin marcar.
    pub casilla: Estilo,
    /// Casilla marcada.
    pub casilla_marcada: Estilo,
    /// Menú emergente (lista del combo, menú).
    pub emergente: Estilo,
}

impl Theme {
    /// Máscara "esta capa aplica en todos los estados".
    const SIEMPRE: u8 = NORMAL | HOVER | PRESIONADO | FOCO;

    // ─── Fábricas de estilos por capas (const, sin Vec) ─────────────────────

    /// Botón acabado con capas: sombra suave abajo, degradado por estado,
    /// sombra interior al presionar, bisel de 1 px, borde fino y resplandor con foco.
    const fn estilo_boton(
        arriba: Rgb, abajo: Rgb,
        hover_a: Rgb, hover_b: Rgb,
        presionado: Rgb,
        luz: Rgb, sombra: Rgb,
        borde: Rgb, glow: Rgb,
    ) -> Estilo {
        Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 2, blur: 5, spread: 0, color: Rgb::new(0, 0, 0), alpha: 110 }, Self::SIEMPRE)
            .con(Capa::Relleno(Pintura::Vertical(arriba, abajo)), NORMAL)
            .con(Capa::Relleno(Pintura::Vertical(hover_a, hover_b)), HOVER)
            .con(Capa::Relleno(Pintura::Solido(presionado)), PRESIONADO)
            .con(Capa::SombraInterior { dx: 0, dy: 2, blur: 4, color: Rgb::new(0, 0, 0), alpha: 90 }, PRESIONADO)
            .con(Capa::Biselado { luz, sombra }, NORMAL | HOVER | FOCO)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, Self::SIEMPRE)
            .con(Capa::Resplandor { blur: 6, color: glow, alpha: 140 }, FOCO)
    }

    /// Panel: sombra suave, degradado vertical sutil y borde interior fino.
    const fn estilo_panel(
        arriba: Rgb, abajo: Rgb, borde: Rgb, sombra_alpha: u8,
    ) -> Estilo {
        Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 2, blur: 6, spread: 0, color: Rgb::new(0, 0, 0), alpha: sombra_alpha }, Self::SIEMPRE)
            .con(Capa::Relleno(Pintura::Vertical(arriba, abajo)), Self::SIEMPRE)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, Self::SIEMPRE)
    }

    /// Ventana: sombra grande abajo, superficie degradada y borde.
    const fn estilo_ventana(
        arriba: Rgb, abajo: Rgb, borde: Rgb,
    ) -> Estilo {
        Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 3, blur: 10, spread: 0, color: Rgb::new(0, 0, 0), alpha: 120 }, Self::SIEMPRE)
            .con(Capa::Relleno(Pintura::Vertical(arriba, abajo)), Self::SIEMPRE)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, Self::SIEMPRE)
    }

    /// Riel del slider: relleno oscuro, borde y resplandor cuando hay foco.
    const fn estilo_riel(riel: Rgb, borde: Rgb, glow: Rgb) -> Estilo {
        Estilo::vacio()
            .con(Capa::Relleno(Pintura::Solido(riel)), Self::SIEMPRE)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, Self::SIEMPRE)
            .con(Capa::Resplandor { blur: 4, color: glow, alpha: 120 }, FOCO)
    }

    /// Pulgar del slider: sombra, degradado, bisel, borde y resplandor de foco.
    const fn estilo_pomo(
        arriba: Rgb, abajo: Rgb, luz: Rgb, sombra: Rgb, borde: Rgb, glow: Rgb,
    ) -> Estilo {
        Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 1, blur: 2, spread: 0, color: Rgb::new(0, 0, 0), alpha: 120 }, Self::SIEMPRE)
            .con(Capa::Relleno(Pintura::Vertical(arriba, abajo)), Self::SIEMPRE)
            .con(Capa::Biselado { luz, sombra }, Self::SIEMPRE)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, Self::SIEMPRE)
            .con(Capa::Resplandor { blur: 5, color: glow, alpha: 150 }, FOCO)
    }

    /// Anillo de foco por fuera de la forma (2 px de acento).
    const fn anillo(color: Rgb) -> Capa {
        Capa::Borde { grosor: 2, pintura: Pintura::Solido(color), lado: Lado::Fuera }
    }

    /// Botón plano: relleno liso por estado y anillo de foco.
    const fn estilo_plano(normal: Rgb, hover: Rgb, presionado: Rgb, foco: Rgb) -> Estilo {
        Estilo::vacio()
            .con(Capa::Relleno(Pintura::Solido(normal)), NORMAL)
            .con(Capa::Relleno(Pintura::Solido(hover)), HOVER)
            .con(Capa::Relleno(Pintura::Solido(presionado)), PRESIONADO)
            .con(Self::anillo(foco), FOCO)
    }

    /// Tema plano construido a partir de una `Paleta`.
    pub const fn plano(p: Paleta) -> Self {
        let blanco = Rgb::new(255, 255, 255);
        let negro = Rgb::new(0, 0, 0);
        let foco = mezclar(p.acento, p.fondo, 150);
        let borde_fino = if p.oscura { mezclar(blanco, p.fondo, 22) } else { mezclar(negro, p.fondo, 34) };
        let sombra_ventana: u8 = if p.oscura { 150 } else { 70 };
        let fondo_emergente = if p.oscura { Rgb::new(56, 56, 60) } else { p.vista };
        let pomo = if p.oscura { Rgb::new(236, 236, 240) } else { blanco };
        Self {
            fondo_app: p.escritorio,
            fondo_panel: p.fondo,
            boton_normal: p.control(),
            boton_activo: p.acento,
            borde: p.borde(),
            titulo: p.cabecera,
            texto: p.texto,
            focus: p.acento,
            hover: p.control_hover(),
            corner_radius: 6,
            border_width: 1,
            boton: Self::estilo_plano(p.control(), p.control_hover(), p.control_presionado(), foco),
            panel: Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 1, blur: 3, spread: 0, color: negro, alpha: if p.oscura { 90 } else { 28 } }, Self::SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(p.vista)), Self::SIEMPRE)
                .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde_fino), lado: Lado::Dentro }, Self::SIEMPRE),
            ventana: Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 4, blur: 18, spread: 0, color: negro, alpha: sombra_ventana }, Self::SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(p.fondo)), Self::SIEMPRE)
                .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde_fino), lado: Lado::Dentro }, Self::SIEMPRE),
            slider_riel: Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.riel())), Self::SIEMPRE),
            slider_pomo: Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 1, blur: 3, spread: 0, color: negro, alpha: 90 }, Self::SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(pomo)), Self::SIEMPRE)
                .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(mezclar(negro, pomo, 30)), lado: Lado::Dentro }, Self::SIEMPRE)
                .con(Self::anillo(foco), FOCO),
            paleta: p,
            plano: true,
            alto_cabecera: ALTO_CABECERA,
            radio_ventana: 12,
            boton_sugerido: Self::estilo_plano(p.acento, p.acento_hover(), p.acento_presionado(), foco),
            boton_destructivo: Self::estilo_plano(
                p.destructivo,
                mezclar(blanco, p.destructivo, 26),
                mezclar(negro, p.destructivo, 40),
                mezclar(p.destructivo, p.fondo, 150),
            ),
            casilla: Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.control_hover())), HOVER | PRESIONADO)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(mezclar(p.texto, p.fondo, 90)), lado: Lado::Dentro }, Self::SIEMPRE)
                .con(Self::anillo(foco), FOCO),
            casilla_marcada: Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.acento)), NORMAL | FOCO)
                .con(Capa::Relleno(Pintura::Solido(p.acento_hover())), HOVER)
                .con(Capa::Relleno(Pintura::Solido(p.acento_presionado())), PRESIONADO)
                .con(Self::anillo(foco), FOCO),
            emergente: Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 3, blur: 12, spread: 0, color: negro, alpha: if p.oscura { 140 } else { 60 } }, Self::SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(fondo_emergente)), Self::SIEMPRE)
                .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde_fino), lado: Lado::Dentro }, Self::SIEMPRE),
        }
    }

    /// Tema plano claro.
    pub const fn plano_claro() -> Self { Self::plano(Paleta::clara()) }
    /// Tema plano oscuro.
    pub const fn plano_oscuro() -> Self { Self::plano(Paleta::oscura()) }

    /// La paleta de un tema clásico con su propio acento (y el color del texto encima): así el
    /// botón sugerido, la casilla marcada y el anillo van del color del tema y no con el naranja de
    /// la paleta común.
    const fn con_acento(mut p: Paleta, acento: Rgb, sobre_acento: Rgb) -> Paleta {
        p.acento = acento;
        p.sobre_acento = sobre_acento;
        p
    }

    /// Campos nuevos para los temas clásicos: mantienen su dibujo por capas.
    const fn clasico(p: Paleta, radio: u32) -> Self {
        let mut t = Self::plano(p);
        t.plano = false;
        t.alto_cabecera = 24;
        t.radio_ventana = radio;
        t
    }

    pub const fn por_defecto() -> Self {
        Self {
            fondo_app: Rgb::new(16, 18, 28),
            fondo_panel: Rgb::new(30, 34, 45),
            boton_normal: Rgb::new(60, 65, 80),
            boton_activo: Rgb::new(90, 130, 220),
            borde: Rgb::new(200, 200, 210),
            titulo: Rgb::new(50, 55, 70),
            texto: Rgb::new(240, 240, 250),
            focus: Rgb::new(255, 215, 0),
            hover: Rgb::new(80, 90, 110),
            corner_radius: 3,
            border_width: 1,
            boton: Self::estilo_boton(
                Rgb::new(84, 90, 106), Rgb::new(48, 52, 64),
                Rgb::new(96, 104, 128), Rgb::new(64, 70, 88),
                Rgb::new(36, 40, 52),
                Rgb::new(212, 220, 240), Rgb::new(12, 14, 22),
                Rgb::new(120, 128, 148), Rgb::new(90, 130, 220),
            ),
            panel: Self::estilo_panel(
                Rgb::new(36, 40, 52), Rgb::new(27, 31, 42),
                Rgb::new(72, 78, 96), 100,
            ),
            ventana: Self::estilo_ventana(
                Rgb::new(33, 37, 49), Rgb::new(25, 29, 39),
                Rgb::new(122, 132, 152),
            ),
            slider_riel: Self::estilo_riel(
                Rgb::new(42, 47, 58), Rgb::new(76, 82, 100), Rgb::new(255, 215, 0),
            ),
            slider_pomo: Self::estilo_pomo(
                Rgb::new(236, 241, 250), Rgb::new(192, 200, 218),
                Rgb::new(255, 255, 255), Rgb::new(38, 42, 54),
                Rgb::new(92, 102, 122), Rgb::new(255, 215, 0),
            ),
            ..Self::clasico(Self::con_acento(Paleta::oscura(), Rgb::new(90, 130, 220), Rgb::new(255, 255, 255)), 3)
        }
    }

    pub const fn oscuro_azul() -> Self {
        Self {
            fondo_app: Rgb::new(10, 12, 20),
            fondo_panel: Rgb::new(22, 26, 38),
            boton_normal: Rgb::new(40, 50, 70),
            boton_activo: Rgb::new(60, 120, 240),
            borde: Rgb::new(150, 170, 200),
            titulo: Rgb::new(40, 60, 100),
            texto: Rgb::new(220, 230, 245),
            focus: Rgb::new(100, 180, 255),
            hover: Rgb::new(50, 65, 95),
            corner_radius: 3,
            border_width: 1,
            boton: Self::estilo_boton(
                Rgb::new(54, 66, 92), Rgb::new(38, 48, 68),
                Rgb::new(62, 82, 120), Rgb::new(46, 60, 88),
                Rgb::new(32, 40, 58),
                Rgb::new(150, 175, 210), Rgb::new(8, 10, 20),
                Rgb::new(92, 112, 148), Rgb::new(100, 180, 255),
            ),
            panel: Self::estilo_panel(
                Rgb::new(28, 33, 46), Rgb::new(21, 25, 36),
                Rgb::new(62, 78, 102), 100,
            ),
            ventana: Self::estilo_ventana(
                Rgb::new(26, 31, 44), Rgb::new(19, 23, 34),
                Rgb::new(82, 102, 138),
            ),
            slider_riel: Self::estilo_riel(
                Rgb::new(40, 48, 66), Rgb::new(66, 80, 104), Rgb::new(100, 180, 255),
            ),
            slider_pomo: Self::estilo_pomo(
                Rgb::new(192, 207, 232), Rgb::new(140, 155, 185),
                Rgb::new(235, 242, 252), Rgb::new(10, 14, 24),
                Rgb::new(72, 92, 122), Rgb::new(100, 180, 255),
            ),
            ..Self::clasico(Self::con_acento(Paleta::oscura(), Rgb::new(60, 120, 240), Rgb::new(255, 255, 255)), 3)
        }
    }

    pub const fn claro_verde() -> Self {
        Self {
            fondo_app: Rgb::new(240, 245, 250),
            fondo_panel: Rgb::new(220, 225, 230),
            boton_normal: Rgb::new(180, 200, 170),
            boton_activo: Rgb::new(100, 180, 100),
            borde: Rgb::new(100, 140, 100),
            titulo: Rgb::new(60, 100, 60),
            texto: Rgb::new(30, 40, 30),
            focus: Rgb::new(60, 160, 60),
            hover: Rgb::new(150, 180, 140),
            corner_radius: 3,
            border_width: 1,
            boton: Self::estilo_boton(
                Rgb::new(205, 224, 192), Rgb::new(168, 190, 158),
                Rgb::new(214, 230, 202), Rgb::new(180, 202, 170),
                Rgb::new(150, 170, 142),
                Rgb::new(255, 255, 255), Rgb::new(104, 124, 104),
                Rgb::new(104, 142, 104), Rgb::new(100, 180, 100),
            ),
            panel: Self::estilo_panel(
                Rgb::new(230, 234, 238), Rgb::new(214, 222, 228),
                Rgb::new(122, 152, 122), 80,
            ),
            ventana: Self::estilo_ventana(
                Rgb::new(240, 244, 248), Rgb::new(226, 232, 238),
                Rgb::new(112, 144, 112),
            ),
            slider_riel: Self::estilo_riel(
                Rgb::new(176, 186, 196), Rgb::new(130, 160, 130), Rgb::new(60, 160, 60),
            ),
            slider_pomo: Self::estilo_pomo(
                Rgb::new(248, 250, 253), Rgb::new(208, 218, 230),
                Rgb::new(255, 255, 255), Rgb::new(110, 125, 140),
                Rgb::new(112, 128, 146), Rgb::new(60, 160, 60),
            ),
            ..Self::clasico(Self::con_acento(Paleta::clara(), Rgb::new(60, 150, 60), Rgb::new(255, 255, 255)), 3)
        }
    }

    /// Tema con esquinas afiladas (cajas rectas, sin redondeo)
    pub const fn esquinas_afiladas() -> Self {
        let mut t = Self::por_defecto();
        t.corner_radius = 0;
        t.border_width = 1;
        t
    }
}

/// Estado composible para `pintar_estilo`: NORMAL/HOVER/PRESIONADO como base
/// (exactamente uno) y FOCO como bit aparte.
pub const fn estado_de(presionado: bool, hover: bool, foco: bool) -> u8 {
    let mut e = NORMAL;
    if presionado {
        e = PRESIONADO;
    } else if hover {
        e = HOVER;
    }
    if foco {
        e |= FOCO;
    }
    e
}

/// Texto en negrita (títulos, botones).
fn texto_negrita(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::NEGRITA, c);
}

/// Ancho del texto en negrita.
fn ancho_negrita(t: &str) -> u32 { ancho_texto_con(t, &Fuente::NEGRITA) }

/// Tamaño de ícono acorde al alto disponible (16 px en controles normales).
fn lado_icono(alto: u32) -> u32 {
    if alto >= 28 { 16 } else { alto.saturating_sub(8).max(10) }
}

// ══════════════════════════════════════════════════════════════════════════════
// 2. TRAIT WIDGET
// ══════════════════════════════════════════════════════════════════════════════

pub trait Widget {
    fn rect(&self) -> Rect;
    fn update(&mut self, ev: &Evento);
    fn draw(&self, s: &Surface, theme: &Theme);
    fn contiene(&self, p: Point2D) -> bool {
        self.rect().contains(p)
    }
    fn set_hover(&mut self, _h: bool) {}
    fn tiene_hover(&self) -> bool { false }
    fn set_focus(&mut self, _f: bool) {}
    fn tiene_focus(&self) -> bool { false }
    fn es_enfocable(&self) -> bool { false }
}

// ══════════════════════════════════════════════════════════════════════════════
// 3. ETIQUETA (Label)
// ══════════════════════════════════════════════════════════════════════════════

pub struct Label {
    pub obj: Objeto,
    pub texto: &'static str,
}

impl Label {
    pub const fn nuevo(nombre: &'static str, r: Rect, texto: &'static str) -> Self {
        Self { obj: Objeto::nuevo(nombre, r), texto }
    }
}

impl Widget for Label {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, _ev: &Evento) {}
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        dibujar_texto(s, r.x, r.y, self.texto, theme.texto);
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 4. BOTÓN (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

/// Variante visual de un botón.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Variante {
    /// Botón común.
    Normal,
    /// Acción principal (relleno con el acento).
    Sugerido,
    /// Acción que borra o descarta.
    Destructivo,
    /// Sin fondo en reposo; solo se marca al pasar el puntero (barras de cabecera).
    Plano,
}

pub struct Button {
    pub obj: Objeto,
    pub presionado: bool,
    pub hover: bool,
    pub focus: bool,
    pub variante: Variante,
    /// Ícono opcional. Si el nombre empieza con `#`, el botón muestra solo el ícono.
    pub icono: Option<Icono>,
}

impl Button {
    pub const fn nuevo(nombre: &'static str, r: Rect) -> Self {
        Self { obj: Objeto::nuevo(nombre, r), presionado: false, hover: false, focus: false, variante: Variante::Normal, icono: None }
    }
    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }
    pub const fn con_variante(mut self, v: Variante) -> Self { self.variante = v; self }
    pub const fn con_icono(mut self, i: Icono) -> Self { self.icono = Some(i); self }

    /// Texto visible: los nombres que empiezan con `#` son internos (botón de solo ícono).
    fn etiqueta(&self) -> &'static str {
        if self.obj.nombre.as_bytes().first() == Some(&b'#') { "" } else { self.obj.nombre }
    }
}

impl Widget for Button {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        if let Evento::MouseClick(p) = ev { if self.contiene(*p) { self.presionado = true; } }
        // El click fuente (BTN_LEFT release) despresiona siempre, esté dentro o fuera.
        if let Evento::MouseSuelto(_) = ev { self.presionado = false; }
        if self.focus { if let Evento::TeclaPresionada(k) = ev { if *k == codigo::ENTER { self.presionado = true; } } }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        let estado = estado_de(self.presionado, self.hover, self.focus);
        let p = &theme.paleta;
        let (estilo, color) = match self.variante {
            Variante::Sugerido => (&theme.boton_sugerido, p.sobre_acento),
            Variante::Destructivo => (&theme.boton_destructivo, p.sobre_acento),
            Variante::Normal | Variante::Plano => (&theme.boton, theme.texto),
        };
        // El botón plano no tiene fondo en reposo.
        let reposo = estado == NORMAL;
        if !(self.variante == Variante::Plano && reposo) {
            // Solo ícono y cuadrado → círculo.
            let radio = if self.etiqueta().is_empty() && r.w == r.h { r.w / 2 } else { theme.corner_radius };
            s.pintar_estilo(r, radio, estilo, estado);
        }
        let texto = self.etiqueta();
        let w_texto = ancho_texto(texto) as i32;
        let h_texto = alto_texto() as i32;
        let ty = r.y + (r.h as i32 - h_texto) / 2;
        match self.icono {
            Some(ic) => {
                let li = lado_icono(r.h) as i32;
                let sep = if texto.is_empty() { 0 } else { 8 };
                let total = li + sep + w_texto;
                let x0 = r.x + (r.w as i32 - total) / 2;
                ic.dibujar(s, x0, r.y + (r.h as i32 - li) / 2, li as u32, color);
                if !texto.is_empty() { dibujar_texto(s, x0 + li + sep, ty, texto, color); }
            }
            None => {
                let w_texto = if theme.plano { ancho_negrita(texto) as i32 } else { w_texto };
                let tx = r.x + (r.w as i32 - w_texto) / 2;
                if theme.plano { texto_negrita(s, tx, ty, texto, color); } else { dibujar_texto(s, tx, ty, texto, color); }
            }
        }
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn set_focus(&mut self, f: bool) { self.focus = f; }
    fn tiene_focus(&self) -> bool { self.focus }
    fn es_enfocable(&self) -> bool { true }
}

// ══════════════════════════════════════════════════════════════════════════════
// 5. CHECKBOX (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

pub struct Checkbox {
    pub obj: Objeto,
    pub marcado: bool,
    pub hover: bool,
    pub focus: bool,
}

impl Checkbox {
    pub const fn nuevo(nombre: &'static str, r: Rect) -> Self {
        Self { obj: Objeto::nuevo(nombre, r), marcado: false, hover: false, focus: false }
    }
    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }
}

impl Widget for Checkbox {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        if let Evento::MouseClick(p) = ev { if self.contiene(*p) { self.marcado = !self.marcado; } }
        if self.focus { if let Evento::TeclaPresionada(k) = ev { if *k == codigo::ESPACIO { self.marcado = !self.marcado; } } }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        if theme.plano {
            // Casilla cuadrada de esquinas suaves; marcada = acento + tilde.
            let lado = r.w.min(r.h).min(20);
            let caja = Rect::new(r.x, r.y + (r.h as i32 - lado as i32) / 2, lado, lado);
            let estado = estado_de(false, self.hover, self.focus);
            if self.marcado {
                s.pintar_estilo(caja, lado / 4, &theme.casilla_marcada, estado);
                let li = lado.saturating_sub(4);
                Icono::Marca.dibujar(s, caja.x + 2, caja.y + 2, li, theme.paleta.sobre_acento);
            } else {
                s.pintar_estilo(caja, lado / 4, &theme.casilla, estado);
            }
            let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
            dibujar_texto(s, r.x + lado as i32 + 8, ty, self.obj.nombre, theme.texto);
            return;
        }
        // Marcado = aspecto presionado; hover/focus añaden sus bits.
        let mut estado = estado_de(false, self.hover, self.focus);
        if self.marcado { estado = PRESIONADO | (estado & FOCO); }
        s.pintar_estilo(r, theme.corner_radius, &theme.boton, estado);
        if self.marcado {
            // Relleno del color activo del tema y la tilde encima, como en los temas planos.
            let interior = r.inset(theme.border_width + 1);
            if !interior.is_empty() {
                s.fill_rounded_rect(interior, theme.corner_radius.saturating_sub(1), theme.boton_activo);
                let li = interior.w.min(interior.h).saturating_sub(2);
                Icono::Marca.dibujar(s, interior.x + 1, interior.y + 1, li, theme.texto);
            }
        }
        let h_texto = alto_texto() as i32;
        let tx = r.x + r.w as i32 + 6;
        let ty = r.y + (r.h as i32 - h_texto) / 2;
        dibujar_texto(s, tx, ty, self.obj.nombre, theme.texto);
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn set_focus(&mut self, f: bool) { self.focus = f; }
    fn tiene_focus(&self) -> bool { self.focus }
    fn es_enfocable(&self) -> bool { true }
}

// ══════════════════════════════════════════════════════════════════════════════
// 6. SLIDER (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

pub struct Slider {
    pub obj: Objeto,
    pub valor: u32,
    pub min: u32,
    pub max: u32,
    pub hover: bool,
    pub focus: bool,
    /// Se apretó encima y todavía no se soltó: mover el ratón lo arrastra.
    pub arrastrando: bool,
}

impl Slider {
    pub const fn nuevo(nombre: &'static str, r: Rect, min: u32, max: u32) -> Self {
        Self { obj: Objeto::nuevo(nombre, r), valor: min, min, max, hover: false, focus: false, arrastrando: false }
    }

    /// Pone el valor donde está `x` sobre el riel (sin salir del rango).
    fn seguir(&mut self, x: i32) {
        let (track_x, track_w) = self.riel(self.obj.rect_pantalla());
        if track_w > 0 {
            let rel = (x - track_x).clamp(0, track_w) as u64;
            // En 64 bits: rango × ancho no entra en 32 con rangos grandes.
            let rango = self.max.saturating_sub(self.min) as u64;
            self.valor = self.min + (rango * rel / track_w as u64) as u32;
        }
    }
    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }

    /// Lo que ocupa a la derecha el texto (nombre y el valor más largo), adentro del rectángulo.
    fn ancho_texto(&self) -> i32 {
        let mut buf = [0u8; 16];
        let n = u32_a_dec(self.max, &mut buf);
        let valor = core::str::from_utf8(&buf[..n]).unwrap_or("");
        let nombre = ancho_texto(self.obj.nombre).max(ancho_negrita(self.obj.nombre)) as i32;
        8 + nombre + 6 + ancho_texto(valor) as i32
    }

    /// El riel en `r` (el rectángulo en pantalla): `(x, ancho)`. El texto va a su derecha, todo
    /// adentro de `r`.
    pub fn riel(&self, r: Rect) -> (i32, i32) {
        (r.x + 10, (r.w as i32 - 20 - self.ancho_texto()).max(0))
    }

    /// Dónde va el pomo en `r`.
    pub fn thumb_x(&self, r: Rect) -> i32 {
        let (x, w) = self.riel(r);
        if self.max == self.min { return x; }
        let rango = (self.max - self.min) as i64;
        let pos = (self.valor - self.min) as i64;
        x + ((pos * w as i64) / rango) as i32
    }

    /// El nombre y el valor, a la derecha del riel.
    fn dibujar_texto(&self, s: &Surface, r: Rect, color_valor: Rgb, theme: &Theme) {
        let (x, w) = self.riel(r);
        let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
        let texto_x = x + w + 18;
        dibujar_texto(s, texto_x, ty, self.obj.nombre, theme.texto);
        let mut buf = [0u8; 16];
        let n = u32_a_dec(self.valor, &mut buf);
        if n > 0 {
            let s_valor = core::str::from_utf8(&buf[..n]).unwrap();
            let w_nombre = ancho_texto(self.obj.nombre) as i32;
            dibujar_texto(s, texto_x + w_nombre + 6, ty, s_valor, color_valor);
        }
    }
}

impl Widget for Slider {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        // Cambia con un clic encima o arrastrando lo apretado (aunque salga); pasar por
        // encima sin apretar no lo cambia.
        match ev {
            Evento::MouseClick(p) if self.contiene(*p) => {
                self.arrastrando = true;
                self.seguir(p.x);
            }
            Evento::MouseMove(p) if self.arrastrando => self.seguir(p.x),
            Evento::MouseSuelto(_) => self.arrastrando = false,
            Evento::TeclaPresionada(k) if self.focus => {
                // Un décimo del rango, y al menos 1 (con un rango chico, el décimo da 0).
                let paso = (self.max.saturating_sub(self.min) / 10).max(1);
                match k {
                    &codigo::DERECHA | &codigo::ARRIBA => { self.valor = self.valor.saturating_add(paso).min(self.max); }
                    &codigo::IZQUIERDA | &codigo::ABAJO => { self.valor = self.valor.saturating_sub(paso).max(self.min); }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }

        if theme.plano {
            // Riel fino, tramo recorrido con acento y pomo circular.
            let (rx, rw) = self.riel(r);
            let track = Rect::new(rx, r.y + r.h as i32 / 2 - 2, rw as u32, 4);
            s.pintar_estilo(track, 2, &theme.slider_riel, NORMAL);
            let tx = self.thumb_x(r);
            let lleno = Rect::new(track.x, track.y, (tx - track.x).max(0) as u32, track.h);
            if !lleno.is_empty() { s.fill_rounded_rect(lleno, 2, theme.paleta.acento); }
            let d = 18u32;
            let pomo = Rect::new(tx - d as i32 / 2, r.y + (r.h as i32 - d as i32) / 2, d, d);
            s.pintar_estilo(pomo, d / 2, &theme.slider_pomo, estado_de(false, self.hover, self.focus));
            self.dibujar_texto(s, r, theme.paleta.texto_tenue, theme);
            return;
        }
        // Riel con estilo por capas (el foco añade resplandor por el bitmask)
        let (rx, rw) = self.riel(r);
        let track = Rect::new(rx, r.y + r.h as i32 / 2 - 3, rw as u32, 6);
        if !track.is_empty() {
            let estado_riel = if self.focus { FOCO } else { NORMAL };
            s.pintar_estilo(track, 2, &theme.slider_riel, estado_riel);
        }

        // Barra de llenado proporcional al valor
        if self.max > self.min {
            let rango = self.max - self.min;
            let lleno = ((self.valor - self.min) as u64 * track.w as u64 / rango as u64) as u32;
            let lleno_rect = Rect::new(track.x, track.y, lleno, track.h);
            if !lleno_rect.is_empty() {
                s.fill_rounded_rect(lleno_rect, 2, theme.boton_activo);
            }
        }

        // Pulgar con estilo por capas (sombra, bisel, borde)
        let tx = self.thumb_x(r);
        let pulgar = Rect::new(tx - 4, r.y + r.h as i32 / 2 - 8, 8, 16);
        s.pintar_estilo(pulgar, 2, &theme.slider_pomo, estado_de(false, self.hover, self.focus));

        // Etiqueta: nombre + valor, adentro del rectángulo.
        self.dibujar_texto(s, r, theme.texto, theme);
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn set_focus(&mut self, f: bool) { self.focus = f; }
    fn tiene_focus(&self) -> bool { self.focus }
    fn es_enfocable(&self) -> bool { true }
}

// ══════════════════════════════════════════════════════════════════════════════
// 7. PANEL con layout vertical, horizontal y focus
// ══════════════════════════════════════════════════════════════════════════════

pub struct Panel {
    pub obj: Objeto,
    pub botones: [Option<Button>; 8],
    pub labels: [Option<Label>; 8],
    pub checkboxes: [Option<Checkbox>; 8],
    pub sliders: [Option<Slider>; 8],
    pub n_botones: usize,
    pub n_labels: usize,
    pub n_checkboxes: usize,
    pub n_sliders: usize,
    pub padding: u32,
    pub fila_actual: u32,
    pub columna_actual: u32,
    /// Alto ya ocupado por las filas puestas con `agregar_*_auto` (con su separación).
    pub alto_usado: u32,
    /// Ancho ya ocupado por las columnas puestas con `agregar_*_horizontal`.
    pub ancho_usado: u32,
    pub focus_idx: Option<usize>,
}

/// Alto de la cabecera de la ventana en los temas planos (los clásicos usan 24): la ventana lo
/// reserva para que lo que se acomoda solo no quede debajo del título.
pub const ALTO_CABECERA: u32 = 46;

/// El tamaño de un widget que se acomoda solo: el suyo, o el de siempre si vino en cero.
const fn tamano(r: Rect, w: u32, h: u32) -> (u32, u32) {
    (if r.w == 0 { w } else { r.w }, if r.h == 0 { h } else { r.h })
}

impl Panel {
    pub fn nuevo(nombre: &'static str, r: Rect) -> Self {
        Self {
            obj: Objeto::nuevo(nombre, r),
            botones: core::array::from_fn(|_| None),
            labels: core::array::from_fn(|_| None),
            checkboxes: core::array::from_fn(|_| None),
            sliders: core::array::from_fn(|_| None),
            n_botones: 0, n_labels: 0, n_checkboxes: 0, n_sliders: 0,
            padding: 10, fila_actual: 0, columna_actual: 0, alto_usado: 0, ancho_usado: 0, focus_idx: None,
        }
    }

    /// El lugar de la fila siguiente para algo de `alto`, debajo de lo ya puesto (cada fila con
    /// su propio alto). `None` si ya no entra en el panel.
    fn next_y(&mut self, alto: u32) -> Option<i32> {
        let y = self.obj.rect.y + self.padding as i32 + self.alto_usado as i32;
        if y + alto as i32 + self.padding as i32 > self.obj.rect.bottom() as i32 {
            return None;
        }
        self.alto_usado += alto + self.padding;
        self.fila_actual += 1;
        Some(y)
    }

    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton_auto(&mut self, b: Button) -> bool {
        if self.n_botones >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(b.obj.rect, 100, 40);
        let Some(y) = self.next_y(h) else { return false };
        let mut btn = b;
        btn.obj.rect = Rect::new(self.obj.rect.x + self.padding as i32, y, w, h);
        self.botones[self.n_botones] = Some(btn);
        self.n_botones += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton(&mut self, b: Button) -> bool { if self.n_botones < MAX_POR_TIPO { self.botones[self.n_botones] = Some(b); self.n_botones += 1; true } else { false } }

    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label_auto(&mut self, l: Label) -> bool {
        if self.n_labels >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(l.obj.rect, 200, 16);
        let Some(y) = self.next_y(h) else { return false };
        let mut lbl = l;
        lbl.obj.rect = Rect::new(self.obj.rect.x + self.padding as i32, y, w, h);
        self.labels[self.n_labels] = Some(lbl);
        self.n_labels += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label(&mut self, l: Label) -> bool { if self.n_labels < MAX_POR_TIPO { self.labels[self.n_labels] = Some(l); self.n_labels += 1; true } else { false } }

    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox_auto(&mut self, c: Checkbox) -> bool {
        if self.n_checkboxes >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(c.obj.rect, 20, 20);
        let Some(y) = self.next_y(h) else { return false };
        let mut chk = c;
        chk.obj.rect = Rect::new(self.obj.rect.x + self.padding as i32, y, w, h);
        self.checkboxes[self.n_checkboxes] = Some(chk);
        self.n_checkboxes += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox(&mut self, c: Checkbox) -> bool { if self.n_checkboxes < MAX_POR_TIPO { self.checkboxes[self.n_checkboxes] = Some(c); self.n_checkboxes += 1; true } else { false } }

    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider_auto(&mut self, sl: Slider) -> bool {
        if self.n_sliders >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(sl.obj.rect, 150, 24);
        let Some(y) = self.next_y(h) else { return false };
        let mut sld = sl;
        sld.obj.rect = Rect::new(self.obj.rect.x + self.padding as i32, y, w, h);
        self.sliders[self.n_sliders] = Some(sld);
        self.n_sliders += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider(&mut self, sl: Slider) -> bool { if self.n_sliders < MAX_POR_TIPO { self.sliders[self.n_sliders] = Some(sl); self.n_sliders += 1; true } else { false } }

    /// Como [`Self::next_y`], a lo ancho.
    fn next_x(&mut self, ancho: u32) -> Option<i32> {
        let x = self.obj.rect.x + self.padding as i32 + self.ancho_usado as i32;
        if x + ancho as i32 + self.padding as i32 > self.obj.rect.right() as i32 {
            return None;
        }
        self.ancho_usado += ancho + self.padding;
        self.columna_actual += 1;
        Some(x)
    }

    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton_horizontal(&mut self, b: Button) -> bool {
        if self.n_botones >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(b.obj.rect, 100, 40);
        let Some(x) = self.next_x(w) else { return false };
        let mut btn = b;
        btn.obj.rect = Rect::new(x, self.obj.rect.y + self.padding as i32, w, h);
        self.botones[self.n_botones] = Some(btn);
        self.n_botones += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label_horizontal(&mut self, l: Label) -> bool {
        if self.n_labels >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(l.obj.rect, 200, 16);
        let Some(x) = self.next_x(w) else { return false };
        let mut lbl = l;
        lbl.obj.rect = Rect::new(x, self.obj.rect.y + self.padding as i32, w, h);
        self.labels[self.n_labels] = Some(lbl);
        self.n_labels += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox_horizontal(&mut self, c: Checkbox) -> bool {
        if self.n_checkboxes >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(c.obj.rect, 20, 20);
        let Some(x) = self.next_x(w) else { return false };
        let mut chk = c;
        chk.obj.rect = Rect::new(x, self.obj.rect.y + self.padding as i32, w, h);
        self.checkboxes[self.n_checkboxes] = Some(chk);
        self.n_checkboxes += 1;
        true
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider_horizontal(&mut self, sl: Slider) -> bool {
        if self.n_sliders >= MAX_POR_TIPO {
            return false;
        }
        let (w, h) = tamano(sl.obj.rect, 150, 24);
        let Some(x) = self.next_x(w) else { return false };
        let mut sld = sl;
        sld.obj.rect = Rect::new(x, self.obj.rect.y + self.padding as i32, w, h);
        self.sliders[self.n_sliders] = Some(sld);
        self.n_sliders += 1;
        true
    }

    pub fn enfocar_siguiente(&mut self) {
        let total = self.n_botones + self.n_checkboxes + self.n_sliders;
        if total == 0 { self.focus_idx = None; return; }
        let siguiente = match self.focus_idx { None => 0, Some(i) => (i + 1) % total };
        self.focus_idx = Some(siguiente);
        self.aplicar_focus();
    }

    fn aplicar_focus(&mut self) {
        self.quitar_focus_todos();
        if let Some(idx) = self.focus_idx {
            let mut acumulado = 0usize;
            for i in 0..self.n_botones { if acumulado == idx { if let Some(ref mut b) = self.botones[i] { b.set_focus(true); } return; } if self.botones[i].is_some() { acumulado += 1; } }
            for i in 0..self.n_checkboxes { if acumulado == idx { if let Some(ref mut c) = self.checkboxes[i] { c.set_focus(true); } return; } if self.checkboxes[i].is_some() { acumulado += 1; } }
            for i in 0..self.n_sliders { if acumulado == idx { if let Some(ref mut s) = self.sliders[i] { s.set_focus(true); } return; } if self.sliders[i].is_some() { acumulado += 1; } }
        }
    }

    fn quitar_focus_todos(&mut self) {
        for i in 0..self.n_botones { if let Some(ref mut b) = self.botones[i] { b.set_focus(false); } }
        for i in 0..self.n_checkboxes { if let Some(ref mut c) = self.checkboxes[i] { c.set_focus(false); } }
        for i in 0..self.n_sliders { if let Some(ref mut s) = self.sliders[i] { s.set_focus(false); } }
    }

    pub fn actualizar_hover(&mut self, p: Point2D) {
        for i in 0..self.n_botones { if let Some(ref mut b) = self.botones[i] { b.set_hover(b.contiene(p)); } }
        for i in 0..self.n_checkboxes { if let Some(ref mut c) = self.checkboxes[i] { c.set_hover(c.contiene(p)); } }
        for i in 0..self.n_sliders { if let Some(ref mut s) = self.sliders[i] { s.set_hover(s.contiene(p)); } }
    }
}

impl Widget for Panel {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        if let Evento::MouseMove(p) = ev { self.actualizar_hover(*p); }
        if let Evento::TeclaPresionada(k) = ev { if *k == codigo::TAB { self.enfocar_siguiente(); } }
        for i in 0..self.n_botones { if let Some(ref mut b) = self.botones[i] { b.update(ev); } }
        for i in 0..self.n_labels { if let Some(ref mut l) = self.labels[i] { l.update(ev); } }
        for i in 0..self.n_checkboxes { if let Some(ref mut c) = self.checkboxes[i] { c.update(ev); } }
        for i in 0..self.n_sliders { if let Some(ref mut s) = self.sliders[i] { s.update(ev); } }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        let radio = if theme.plano { theme.radio_ventana } else { theme.corner_radius };
        s.pintar_estilo(r, radio, &theme.panel, NORMAL);
        for i in 0..self.n_botones { if let Some(ref b) = self.botones[i] { b.draw(s, theme); } }
        for i in 0..self.n_labels { if let Some(ref l) = self.labels[i] { l.draw(s, theme); } }
        for i in 0..self.n_checkboxes { if let Some(ref c) = self.checkboxes[i] { c.draw(s, theme); } }
        for i in 0..self.n_sliders { if let Some(ref sld) = self.sliders[i] { sld.draw(s, theme); } }
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 8. GRID — layout en filas y columnas
// ══════════════════════════════════════════════════════════════════════════════

pub enum Celda {
    Vacia,
    Boton(Button),
    Label(Label),
    Checkbox(Checkbox),
    Slider(Slider),
}

pub struct Grid {
    pub obj: Objeto,
    pub celdas: [[Option<Celda>; 8]; 8],
    pub n_filas: u32,
    pub n_cols: u32,
    pub ancho_col: u32,
    pub alto_fila: u32,
    pub padding: u32,
    pub focus_idx: Option<(u32, u32)>,
}

impl Grid {
    /// Una grilla de `n_filas` × `n_cols` que reparte su rectángulo en celdas iguales. Hasta
    /// [`MAX_POR_TIPO`] filas y columnas: si pide más, lo dice.
    pub fn nuevo(nombre: &'static str, r: Rect, n_filas: u32, n_cols: u32) -> Result<Self, Demasiadas> {
        let max = MAX_POR_TIPO as u32;
        if n_filas == 0 || n_cols == 0 || n_filas > max || n_cols > max {
            return Err(Demasiadas { pedidas: n_filas.max(n_cols) as usize });
        }
        let padding = 10;
        Ok(Self {
            obj: Objeto::nuevo(nombre, r),
            celdas: core::array::from_fn(|_| core::array::from_fn(|_| None)),
            n_filas, n_cols,
            ancho_col: r.w.saturating_sub(padding * (n_cols + 1)) / n_cols,
            alto_fila: r.h.saturating_sub(padding * (n_filas + 1)) / n_filas,
            padding,
            focus_idx: None,
        })
    }

    #[must_use = "devuelve false si la celda no existe (8 × 8)"]
    pub fn poner_boton(&mut self, fila: u32, col: u32, b: Button) -> bool {
        if fila >= self.n_filas || col >= self.n_cols {
            return false;
        }
        let mut btn = b;
        btn.obj.rect = Rect::new(
            self.obj.rect.x + (col as i32 * (self.ancho_col as i32 + self.padding as i32)) + self.padding as i32,
            self.obj.rect.y + (fila as i32 * (self.alto_fila as i32 + self.padding as i32)) + self.padding as i32,
            self.ancho_col, self.alto_fila,
        );
        self.celdas[fila as usize][col as usize] = Some(Celda::Boton(btn));
        true
    }

    #[must_use = "devuelve false si la celda no existe (8 × 8)"]
    pub fn poner_label(&mut self, fila: u32, col: u32, l: Label) -> bool {
        if fila >= self.n_filas || col >= self.n_cols {
            return false;
        }
        let mut lbl = l;
        lbl.obj.rect = Rect::new(
            self.obj.rect.x + (col as i32 * (self.ancho_col as i32 + self.padding as i32)) + self.padding as i32,
            self.obj.rect.y + (fila as i32 * (self.alto_fila as i32 + self.padding as i32)) + self.padding as i32,
            self.ancho_col, self.alto_fila,
        );
        self.celdas[fila as usize][col as usize] = Some(Celda::Label(lbl));
        true
    }

    #[must_use = "devuelve false si la celda no existe (8 × 8)"]
    pub fn poner_checkbox(&mut self, fila: u32, col: u32, c: Checkbox) -> bool {
        if fila >= self.n_filas || col >= self.n_cols {
            return false;
        }
        let mut chk = c;
        chk.obj.rect = Rect::new(
            self.obj.rect.x + (col as i32 * (self.ancho_col as i32 + self.padding as i32)) + self.padding as i32,
            self.obj.rect.y + (fila as i32 * (self.alto_fila as i32 + self.padding as i32)) + self.padding as i32,
            self.ancho_col, self.alto_fila,
        );
        self.celdas[fila as usize][col as usize] = Some(Celda::Checkbox(chk));
        true
    }

    #[must_use = "devuelve false si la celda no existe (8 × 8)"]
    pub fn poner_slider(&mut self, fila: u32, col: u32, sl: Slider) -> bool {
        if fila >= self.n_filas || col >= self.n_cols {
            return false;
        }
        let mut sld = sl;
        sld.obj.rect = Rect::new(
            self.obj.rect.x + (col as i32 * (self.ancho_col as i32 + self.padding as i32)) + self.padding as i32,
            self.obj.rect.y + (fila as i32 * (self.alto_fila as i32 + self.padding as i32)) + self.padding as i32,
            self.ancho_col, self.alto_fila,
        );
        self.celdas[fila as usize][col as usize] = Some(Celda::Slider(sld));
        true
    }

    pub fn enfocar_siguiente(&mut self) {
        let total = self.n_filas * self.n_cols;
        if total == 0 { self.focus_idx = None; return; }
        let (f, c) = match self.focus_idx {
            None => (0, 0),
            Some((f, c)) => {
                let nxt = f * self.n_cols + c + 1;
                if nxt >= total { (0, 0) } else { (nxt / self.n_cols, nxt % self.n_cols) }
            }
        };
        self.focus_idx = Some((f, c));
        self.aplicar_focus();
    }

    fn aplicar_focus(&mut self) {
        for fila in 0..8 { for col in 0..8 {
            if let Some(ref mut celda) = self.celdas[fila][col] {
                let tiene = self.focus_idx == Some((fila as u32, col as u32));
                match celda {
                    Celda::Vacia => {}
                    Celda::Boton(b) => { b.set_focus(tiene); }
                    Celda::Checkbox(c) => { c.set_focus(tiene); }
                    Celda::Slider(s) => { s.set_focus(tiene); }
                    Celda::Label(_) => {}
                }
            }
        }}
    }

    pub fn actualizar_hover(&mut self, p: Point2D) {
        for fila in 0..8 { for col in 0..8 {
            if let Some(ref mut celda) = self.celdas[fila][col] {
                match celda {
                    Celda::Vacia => {}
                    Celda::Boton(b) => { b.set_hover(b.contiene(p)); }
                    Celda::Checkbox(c) => { c.set_hover(c.contiene(p)); }
                    Celda::Slider(s) => { s.set_hover(s.contiene(p)); }
                    Celda::Label(_) => {}
                }
            }
        }}
    }
}

impl Widget for Grid {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        if let Evento::MouseMove(p) = ev { self.actualizar_hover(*p); }
        if let Evento::TeclaPresionada(k) = ev { if *k == codigo::TAB { self.enfocar_siguiente(); } }
        for fila in 0..8 { for col in 0..8 {
            if let Some(ref mut celda) = self.celdas[fila][col] {
                match celda {
                    Celda::Vacia => {}
                    Celda::Boton(b) => { b.update(ev); }
                    Celda::Label(l) => { l.update(ev); }
                    Celda::Checkbox(c) => { c.update(ev); }
                    Celda::Slider(s) => { s.update(ev); }
                }
            }
        }}
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        s.pintar_estilo(r, theme.corner_radius, &theme.panel, NORMAL);
        for fila in 0..self.n_filas { for col in 0..self.n_cols {
            if let Some(ref celda) = self.celdas[fila as usize][col as usize] {
                match celda {
                    Celda::Vacia => {}
                    Celda::Boton(b) => { b.draw(s, theme); }
                    Celda::Label(l) => { l.draw(s, theme); }
                    Celda::Checkbox(c) => { c.draw(s, theme); }
                    Celda::Slider(sld) => { sld.draw(s, theme); }
                }
            }
        }}
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 9. VENTANA (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

pub struct Ventana {
    pub panel: Panel,
    pub titulo: &'static str,
}

impl Ventana {
    /// Lo que se acomoda solo (`agregar_*_auto`) empieza debajo de la cabecera: se reserva la
    /// más alta de los temas ([`ALTO_CABECERA`]), así sirve con cualquiera.
    pub fn nuevo(nombre: &'static str, r: Rect, titulo: &'static str) -> Self {
        let mut panel = Panel::nuevo(nombre, r);
        panel.alto_usado = ALTO_CABECERA;
        Self { panel, titulo }
    }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton(&mut self, b: Button) -> bool { self.panel.agregar_boton(b) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton_auto(&mut self, b: Button) -> bool { self.panel.agregar_boton_auto(b) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_boton_horizontal(&mut self, b: Button) -> bool { self.panel.agregar_boton_horizontal(b) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label(&mut self, l: Label) -> bool { self.panel.agregar_label(l) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label_auto(&mut self, l: Label) -> bool { self.panel.agregar_label_auto(l) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_label_horizontal(&mut self, l: Label) -> bool { self.panel.agregar_label_horizontal(l) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox(&mut self, c: Checkbox) -> bool { self.panel.agregar_checkbox(c) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox_auto(&mut self, c: Checkbox) -> bool { self.panel.agregar_checkbox_auto(c) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_checkbox_horizontal(&mut self, c: Checkbox) -> bool { self.panel.agregar_checkbox_horizontal(c) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider(&mut self, sl: Slider) -> bool { self.panel.agregar_slider(sl) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider_auto(&mut self, sl: Slider) -> bool { self.panel.agregar_slider_auto(sl) }
    #[must_use = "devuelve false si no entró: 8 por tipo, o no hay lugar"]
    pub fn agregar_slider_horizontal(&mut self, sl: Slider) -> bool { self.panel.agregar_slider_horizontal(sl) }
    pub fn enfocar_siguiente(&mut self) { self.panel.enfocar_siguiente(); }
    pub fn actualizar_hover(&mut self, p: Point2D) { self.panel.actualizar_hover(p); }

    /// Rect del botón circular de cerrar en la cabecera.
    pub fn rect_cerrar(&self, theme: &Theme) -> Rect {
        let r = self.rect();
        let d = 24u32;
        let m = (theme.alto_cabecera as i32 - d as i32) / 2;
        Rect::new(r.x + r.w as i32 - m - d as i32, r.y + m, d, d)
    }

    /// Ventana plana: cabecera integrada, título centrado y botón de cerrar redondo.
    fn draw_plano(&self, s: &Surface, theme: &Theme, r: Rect) {
        let p = &theme.paleta;
        let hc = theme.alto_cabecera.min(r.h);
        let rad = theme.radio_ventana;
        // 1. Sombra + forma completa con color de cabecera.
        let mut e = theme.ventana;
        for c in e.capas.iter_mut().flatten() {
            if let Capa::Relleno(_) = c.capa { c.capa = Capa::Relleno(Pintura::Solido(p.cabecera)); }
        }
        s.pintar_estilo(r, rad, &e, NORMAL);
        // 2. Cuerpo con el fondo: tramo recto arriba + redondeado abajo.
        if r.h > hc {
            let cuerpo = Rect::new(r.x + 1, r.y + hc as i32, r.w.saturating_sub(2), r.h - hc - 1);
            s.fill_rect(Rect::new(cuerpo.x, cuerpo.y, cuerpo.w, rad.min(cuerpo.h)), p.fondo);
            let solo_relleno = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL);
            s.pintar_estilo(cuerpo, rad.saturating_sub(1), &solo_relleno, NORMAL);
            // Separador bajo la cabecera.
            s.fill_rect(Rect::new(r.x + 1, r.y + hc as i32 - 1, r.w.saturating_sub(2), 1), p.borde());
        }
        // 3. Título centrado.
        let w_titulo = ancho_negrita(self.titulo) as i32;
        let tx = r.x + (r.w as i32 - w_titulo) / 2;
        let ty = r.y + (hc as i32 - alto_texto() as i32) / 2;
        texto_negrita(s, tx, ty, self.titulo, p.texto);
        // 4. Botón de cerrar.
        let bc = self.rect_cerrar(theme);
        s.pintar_estilo(bc, bc.w / 2, &theme.boton, NORMAL);
        Icono::Cerrar.dibujar(s, bc.x + 4, bc.y + 4, 16, p.texto);
        // 5. Contenido.
        for i in 0..self.panel.n_botones { if let Some(ref b) = self.panel.botones[i] { b.draw(s, theme); } }
        for i in 0..self.panel.n_labels { if let Some(ref l) = self.panel.labels[i] { l.draw(s, theme); } }
        for i in 0..self.panel.n_checkboxes { if let Some(ref c) = self.panel.checkboxes[i] { c.draw(s, theme); } }
        for i in 0..self.panel.n_sliders { if let Some(ref sld) = self.panel.sliders[i] { sld.draw(s, theme); } }
    }
}

impl Widget for Ventana {
    fn rect(&self) -> Rect { self.panel.rect() }
    fn update(&mut self, ev: &Evento) { self.panel.update(ev); }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.panel.obj.estilo.visible { return; }
        if theme.plano {
            self.draw_plano(s, theme, r);
            return;
        }
        let alto_barra = 24u32;
        // Ventana en una sola pasada: sombra grande + superficie + borde
        s.pintar_estilo(r, theme.corner_radius, &theme.ventana, NORMAL);
        // Barra de título: franja con estilo de panel
        let barra = Rect::new(r.x, r.y, r.w, alto_barra);
        s.pintar_estilo(barra, theme.corner_radius, &theme.panel, NORMAL);
        // Línea separadora bajo la barra
        s.fill_rect(Rect::new(r.x, r.y + alto_barra as i32, r.w, 1), theme.borde);
        let w_titulo = ancho_texto(self.titulo) as i32;
        let tx = r.x + (r.w as i32 - w_titulo) / 2;
        dibujar_texto(s, tx, r.y + 5, self.titulo, theme.texto);
        for i in 0..self.panel.n_botones { if let Some(ref b) = self.panel.botones[i] { b.draw(s, theme); } }
        for i in 0..self.panel.n_labels { if let Some(ref l) = self.panel.labels[i] { l.draw(s, theme); } }
        for i in 0..self.panel.n_checkboxes { if let Some(ref c) = self.panel.checkboxes[i] { c.draw(s, theme); } }
        for i in 0..self.panel.n_sliders { if let Some(ref sld) = self.panel.sliders[i] { sld.draw(s, theme); } }
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// 10. SCROLLAREA
// ══════════════════════════════════════════════════════════════════════════════

pub struct ScrollArea {
    pub obj: Objeto,
    pub contenido_alto: u32,
    pub scroll_y: u32,
    pub hover: bool,
}

impl ScrollArea {
    pub fn nuevo(nombre: &'static str, r: Rect, contenido_alto: u32) -> Self {
        Self { obj: Objeto::nuevo(nombre, r), contenido_alto, scroll_y: 0, hover: false }
    }

    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }

    pub fn scroll_arriba(&mut self, pasos: u32) {
        self.scroll_y = self.scroll_y.saturating_sub(pasos);
    }
    pub fn scroll_abajo(&mut self, pasos: u32) {
        let max = self.contenido_alto.saturating_sub(self.obj.rect.h);
        self.scroll_y = (self.scroll_y + pasos).min(max);
    }
}

impl Widget for ScrollArea {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        match ev {
            Evento::MouseMove(p) => { self.hover = self.contiene(*p); }
            Evento::TeclaPresionada(k) if self.hover => {
                match k {
                    &codigo::ARRIBA => { self.scroll_arriba(20); }
                    &codigo::ABAJO => { self.scroll_abajo(20); }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        s.pintar_estilo(r, theme.corner_radius, &theme.panel, NORMAL);
        if self.contenido_alto > self.obj.rect.h {
            let barra_x = r.x + r.w as i32 - 10;
            let barra_w = 8;
            // El largo, con su mínimo de 10 px ya puesto: el lugar se calcula con el largo que se
            // dibuja (si no, con un contenido muy alto la barra se salía por abajo).
            let alto = self.obj.rect.h as u64;
            let barra_h = (alto * alto / self.contenido_alto as u64).max(10).min(alto);
            let barra_y = r.y + (self.scroll_y as u64 * (alto - barra_h) / (self.contenido_alto as u64 - alto)) as i32;
            let barra = Rect::new(barra_x, barra_y, barra_w, barra_h as u32);
            if theme.plano {
                // Píldora fina, sin borde.
                let fina = Rect::new(barra.x + 2, barra.y + 2, 6, barra.h.saturating_sub(4));
                s.fill_rounded_rect(fina, 3, mezclar(theme.paleta.texto, theme.paleta.vista, 90));
            } else {
                s.fill_rect(barra, theme.boton_normal);
                s.stroke_rect(barra, 1, theme.borde);
            }
        }
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn es_enfocable(&self) -> bool { true }
    fn set_focus(&mut self, f: bool) { self.hover = f; }
    fn tiene_focus(&self) -> bool { self.hover }
}

// ══════════════════════════════════════════════════════════════════════════════
// 11. COMBOBOX (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

pub struct ComboBox {
    pub obj: Objeto,
    pub opciones: [&'static str; 8],
    pub n_opciones: usize,
    pub seleccionada: usize,
    pub abierta: bool,
    pub hover: bool,
    pub focus: bool,
    /// Dónde quedaron los renglones de la lista la última vez que se dibujó abierta (depende
    /// del tema): ahí busca el clic que elige.
    pub filas: Cell<Filas>,
}

/// Dónde están los renglones de una lista abierta: el primero en (x, y), cada uno de `alto`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Filas {
    pub x: i32,
    pub y: i32,
    pub ancho: u32,
    pub alto: u32,
}

impl Filas {
    /// El renglón bajo `p` entre los `n` primeros, si hay alguno.
    pub fn en(&self, p: Point2D, n: usize) -> Option<usize> {
        if self.alto == 0 || p.x < self.x || p.x >= self.x + self.ancho as i32 || p.y < self.y {
            return None;
        }
        let k = ((p.y - self.y) / self.alto as i32) as usize;
        (k < n).then_some(k)
    }
}

impl ComboBox {
    /// Con sus opciones; si son más de [`MAX_POR_TIPO`], lo dice (`Err` con cuántas eran).
    pub fn nuevo(nombre: &'static str, r: Rect, opciones: &[&'static str]) -> Result<Self, Demasiadas> {
        if opciones.len() > MAX_POR_TIPO {
            return Err(Demasiadas { pedidas: opciones.len() });
        }
        let mut opts = [""; MAX_POR_TIPO];
        opts[..opciones.len()].copy_from_slice(opciones);
        Ok(Self { obj: Objeto::nuevo(nombre, r), opciones: opts, n_opciones: opciones.len(), seleccionada: 0, abierta: false, hover: false, focus: false, filas: Cell::new(Filas { x: 0, y: 0, ancho: 0, alto: 0 }) })
    }

    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }

    pub const fn valor_actual(&self) -> &'static str {
        if self.seleccionada < self.n_opciones { self.opciones[self.seleccionada] } else { "" }
    }

    fn draw_plano(&self, s: &Surface, theme: &Theme, r: Rect, estado: u8) {
        let p = &theme.paleta;
        s.pintar_estilo(r, theme.corner_radius, &theme.boton, estado);
        let ht = alto_texto() as i32;
        dibujar_texto(s, r.x + 10, r.y + (r.h as i32 - ht) / 2, self.valor_actual(), p.texto);
        let li = lado_icono(r.h);
        Icono::Abajo.dibujar(s, r.x + r.w as i32 - li as i32 - 8, r.y + (r.h as i32 - li as i32) / 2, li, p.texto);
        if self.abierta {
            self.filas.set(dibujar_lista_emergente(s, theme, Rect::new(r.x, r.y + r.h as i32 + 4, r.w.max(120), 0),
                &self.opciones[..self.n_opciones], Some(self.seleccionada)));
        }
    }
}

/// Menú emergente plano: tarjeta con sombra y filas; la fila marcada lleva tilde. Devuelve
/// dónde quedaron las filas.
fn dibujar_lista_emergente(s: &Surface, theme: &Theme, en: Rect, items: &[&'static str], marcada: Option<usize>) -> Filas {
    let p = &theme.paleta;
    let fila = 30i32;
    let pad = 6i32;
    let alto = items.len() as i32 * fila + pad * 2;
    let caja = Rect::new(en.x, en.y, en.w, alto as u32);
    s.pintar_estilo(caja, theme.radio_ventana, &theme.emergente, NORMAL);
    let ht = alto_texto() as i32;
    for (i, it) in items.iter().enumerate() {
        let fy = caja.y + pad + i as i32 * fila;
        let celda = Rect::new(caja.x + pad, fy, caja.w.saturating_sub(pad as u32 * 2), fila as u32);
        if marcada == Some(i) {
            s.fill_rounded_rect(celda, 6, p.seleccion());
            Icono::Marca.dibujar(s, celda.x + celda.w as i32 - 24, fy + (fila - 16) / 2, 16, p.texto);
        }
        dibujar_texto(s, celda.x + 10, fy + (fila - ht) / 2, it, p.texto);
    }
    Filas { x: caja.x + pad, y: caja.y + pad, ancho: caja.w.saturating_sub(pad as u32 * 2), alto: fila as u32 }
}

impl Widget for ComboBox {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        match ev {
            Evento::MouseClick(p) => {
                if self.contiene(*p) {
                    self.abierta = !self.abierta;
                } else if self.abierta {
                    // Un clic sobre un renglón lo elige; en cualquier otro lado, solo cierra.
                    if let Some(k) = self.filas.get().en(*p, self.n_opciones) {
                        self.seleccionada = k;
                    }
                    self.abierta = false;
                }
            }
            Evento::TeclaPresionada(k) if self.focus => {
                match k {
                    &codigo::ARRIBA => { if self.seleccionada > 0 { self.seleccionada -= 1; } }
                    &codigo::ABAJO => { if self.seleccionada + 1 < self.n_opciones { self.seleccionada += 1; } }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        // Abierta = aspecto presionado (deprimido); hover/focus si no.
        let estado = if self.abierta { PRESIONADO } else { estado_de(false, self.hover, self.focus) };
        if theme.plano {
            self.draw_plano(s, theme, r, estado);
            return;
        }
        s.pintar_estilo(r, theme.corner_radius, &theme.boton, estado);
        let txt = self.valor_actual();
        let h_texto = alto_texto() as i32;
        let tx = r.x + 4;
        let ty = r.y + (r.h as i32 - h_texto) / 2;
        dibujar_texto(s, tx, ty, txt, theme.texto);
        if self.abierta {
            self.filas.set(Filas { x: r.x, y: r.y + r.h as i32, ancho: r.w, alto: 16 });
            let lista_h = (self.n_opciones as u32 * 16).min(120);
            let lista = Rect::new(r.x, r.y + r.h as i32, r.w, lista_h);
            s.fill_rounded_rect(lista, theme.corner_radius, theme.fondo_panel);
            s.stroke_rounded_rect(lista, theme.corner_radius, theme.border_width, theme.borde);
            for i in 0..self.n_opciones {
                let fy = r.y + r.h as i32 + (i as i32 * 16);
                let celda = Rect::new(r.x, fy, r.w, 16);
                let sel = i == self.seleccionada;
                if sel { s.fill_rect(celda, theme.boton_activo); }
                dibujar_texto(s, r.x + 4, fy + 2, self.opciones[i], if sel { Rgb::new(255,255,255) } else { theme.texto });
            }
        }
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn set_focus(&mut self, f: bool) { self.focus = f; }
    fn tiene_focus(&self) -> bool { self.focus }
    fn es_enfocable(&self) -> bool { true }
}

// ══════════════════════════════════════════════════════════════════════════════
// 12. MENÚ (con esquinas redondeadas)
// ══════════════════════════════════════════════════════════════════════════════

pub struct Menu {
    pub obj: Objeto,
    pub titulo: &'static str,
    pub items: [&'static str; 8],
    pub n_items: usize,
    pub abierta: bool,
    pub hover: bool,
    pub focus: bool,
    /// El último renglón elegido con un clic.
    pub seleccionado: Option<usize>,
    /// Dónde quedaron los renglones la última vez que se dibujó abierto (ver [`Filas`]).
    pub filas: Cell<Filas>,
}

impl Menu {
    /// Con sus ítems; si son más de [`MAX_POR_TIPO`], lo dice (`Err` con cuántos eran).
    pub fn nuevo(nombre: &'static str, r: Rect, titulo: &'static str, items: &[&'static str]) -> Result<Self, Demasiadas> {
        if items.len() > MAX_POR_TIPO {
            return Err(Demasiadas { pedidas: items.len() });
        }
        let mut its = [""; MAX_POR_TIPO];
        its[..items.len()].copy_from_slice(items);
        Ok(Self { obj: Objeto::nuevo(nombre, r), titulo, items: its, n_items: items.len(), abierta: false, hover: false, focus: false, seleccionado: None, filas: Cell::new(Filas { x: 0, y: 0, ancho: 0, alto: 0 }) })
    }

    pub const fn con_transform(mut self, t: Transform) -> Self { self.obj.transform = t; self }
    pub const fn con_estilo(mut self, s: Caracteristicas) -> Self { self.obj.estilo = s; self }
}

impl Widget for Menu {
    fn rect(&self) -> Rect { self.obj.rect_pantalla() }
    fn update(&mut self, ev: &Evento) {
        match ev {
            Evento::MouseClick(p) => {
                if self.contiene(*p) {
                    self.abierta = !self.abierta;
                } else {
                    // Un clic sobre un renglón lo elige; en cualquier otro lado, solo cierra.
                    if self.abierta {
                        if let Some(k) = self.filas.get().en(*p, self.n_items) {
                            self.seleccionado = Some(k);
                        }
                    }
                    self.abierta = false;
                }
            }
            Evento::TeclaPresionada(k) if self.focus => {
                match k {
                    &codigo::ENTER => { self.abierta = !self.abierta; }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn draw(&self, s: &Surface, theme: &Theme) {
        let r = self.rect();
        if r.is_empty() || !self.obj.estilo.visible { return; }
        let estado = if self.abierta { PRESIONADO } else { estado_de(false, self.hover, self.focus) };
        if theme.plano {
            // Botón con ícono de menú (y título si lo hay) + lista emergente.
            if estado != NORMAL { s.pintar_estilo(r, theme.corner_radius, &theme.boton, estado); }
            let li = lado_icono(r.h);
            let ht = alto_texto() as i32;
            Icono::Menu.dibujar(s, r.x + 8, r.y + (r.h as i32 - li as i32) / 2, li, theme.texto);
            dibujar_texto(s, r.x + 8 + li as i32 + 8, r.y + (r.h as i32 - ht) / 2, self.titulo, theme.texto);
            if self.abierta {
                self.filas.set(dibujar_lista_emergente(s, theme, Rect::new(r.x, r.y + r.h as i32 + 4, r.w.max(160), 0),
                    &self.items[..self.n_items], self.seleccionado));
            }
            return;
        }
        s.pintar_estilo(r, theme.corner_radius, &theme.boton, estado);
        dibujar_texto(s, r.x + 4, r.y + 2, self.titulo, theme.texto);
        if self.abierta {
            self.filas.set(Filas { x: r.x + 2, y: r.y + r.h as i32, ancho: r.w.saturating_sub(8), alto: 18 });
            let lista_h = (self.n_items as u32 * 18).min(144);
            let lista = Rect::new(r.x, r.y + r.h as i32, r.w.saturating_sub(4), lista_h);
            s.fill_rounded_rect(lista, theme.corner_radius, theme.fondo_panel);
            s.stroke_rounded_rect(lista, theme.corner_radius, theme.border_width, theme.borde);
            for i in 0..self.n_items {
                let fy = r.y + r.h as i32 + (i as i32 * 18);
                let celda = Rect::new(r.x + 2, fy, r.w.saturating_sub(8), 18);
                let sel = self.seleccionado == Some(i);
                if sel { s.fill_rect(celda, theme.boton_activo); }
                dibujar_texto(s, r.x + 6, fy + 2, self.items[i], if sel { Rgb::new(255,255,255) } else { theme.texto });
            }
        }
    }
    fn set_hover(&mut self, h: bool) { self.hover = h; }
    fn tiene_hover(&self) -> bool { self.hover }
    fn set_focus(&mut self, f: bool) { self.focus = f; }
    fn tiene_focus(&self) -> bool { self.focus }
    fn es_enfocable(&self) -> bool { true }
}

// ══════════════════════════════════════════════════════════════════════════════
// 13. TESTS (modelo de estados y capas del Theme)
// ══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn n_capas(e: &Estilo) -> usize {
        e.capas.iter().filter(|c| c.is_some()).count()
    }

    #[test]
    fn el_panel_apila_cada_fila_con_su_alto_y_dice_cuando_no_entra() {
        let mut p = Panel::nuevo("p", Rect::new(0, 0, 300, 130));
        assert!(p.agregar_boton_auto(Button::nuevo("a", Rect::new(0, 0, 140, 34))));
        assert!(p.agregar_checkbox_auto(Checkbox::nuevo("b", Rect::new(0, 0, 20, 20))));
        let b = p.botones[0].as_ref().unwrap().obj.rect;
        let c = p.checkboxes[0].as_ref().unwrap().obj.rect;
        assert_eq!((b.w, b.h), (140, 34), "respeta el tamaño que se le dio");
        assert!(c.y >= b.bottom() as i32, "la casilla va debajo del botón, no encima");
        // 10 + 34 + 10 + 20 + 10 + 28 + 10 = 122: el deslizador entra en 130; otro botón de 40 ya no (lo dice).
        assert!(p.agregar_slider_auto(Slider::nuevo("c", Rect::new(0, 0, 200, 28), 0, 10)));
        assert!(!p.agregar_boton_auto(Button::nuevo("d", Rect::new(0, 0, 100, 40))));
        assert_eq!(p.n_botones, 1);
    }

    #[test]
    fn la_grilla_reparte_su_tamano_y_no_acepta_celdas_de_mas() {
        assert!(Grid::nuevo("g", Rect::new(0, 0, 100, 100), 9, 1).is_err(), "más de 8 filas: lo dice");
        let mut g = Grid::nuevo("g", Rect::new(0, 0, 330, 230), 2, 3).unwrap();
        assert_eq!((g.ancho_col, g.alto_fila), (96, 100), "(330 - 4 × 10) / 3 y (230 - 3 × 10) / 2");
        assert!(g.poner_boton(1, 2, Button::nuevo("x", Rect::new(0, 0, 1, 1))));
        assert!(!g.poner_boton(2, 0, Button::nuevo("x", Rect::new(0, 0, 1, 1))), "la fila 2 no existe en una grilla de 2");
    }

    #[test]
    fn el_deslizador_queda_adentro_de_su_rectangulo() {
        let r = Rect::new(10, 0, 300, 28);
        let mut sl = Slider::nuevo("Paso", r, 0, 120);
        sl.valor = 120;
        let (x, w) = sl.riel(r);
        assert!(x + w + sl.ancho_texto() <= r.right() as i32, "el riel deja lugar al texto adentro");
        assert!(sl.thumb_x(r) <= x + w);
        // Un clic al final del riel da el máximo; uno en el texto no pasa del máximo.
        sl.valor = 0;
        sl.update(&Evento::MouseClick(Point2D::new(x + w, 10)));
        assert_eq!(sl.valor, 120);
        sl.update(&Evento::MouseClick(Point2D::new(r.right() as i32 - 2, 10)));
        assert_eq!(sl.valor, 120);
    }

    #[test]
    fn un_clic_en_la_lista_abierta_elige() {
        let mut px = [0u32; 400 * 300];
        // SAFETY: el buffer mide 400 × 300 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 400, 300, 400, 16, 8, 0) };
        for tema in [Theme::plano_oscuro(), Theme::oscuro_azul()] {
            let mut c = ComboBox::nuevo("c", Rect::new(10, 10, 150, 30), &["Pino", "Roble", "Cedro"]).unwrap();
            c.update(&Evento::MouseClick(Point2D::new(20, 20)));
            assert!(c.abierta);
            c.draw(&s, &tema);
            let f = c.filas.get();
            c.update(&Evento::MouseClick(Point2D::new(f.x + 5, f.y + 2 * f.alto as i32 + 3)));
            assert_eq!((c.seleccionada, c.abierta), (2, false), "el clic sobre «Cedro» lo elige y cierra");
            c.update(&Evento::MouseClick(Point2D::new(20, 20)));
            c.update(&Evento::MouseClick(Point2D::new(390, 290)));
            assert_eq!((c.seleccionada, c.abierta), (2, false), "afuera solo cierra");
            let mut m = Menu::nuevo("m", Rect::new(10, 10, 100, 30), "Archivo", &["Abrir", "Guardar"]).unwrap();
            m.update(&Evento::MouseClick(Point2D::new(20, 20)));
            m.draw(&s, &tema);
            let f = m.filas.get();
            m.update(&Evento::MouseClick(Point2D::new(f.x + 5, f.y + f.alto as i32 + 3)));
            assert_eq!((m.seleccionado, m.abierta), (Some(1), false));
        }
    }

    #[test]
    fn el_deslizador_cambia_con_el_clic_y_el_arrastre_no_al_pasar() {
        let r = Rect::new(0, 0, 300, 28);
        let mut sl = Slider::nuevo("s", r, 0, 100);
        let (x, w) = sl.riel(r);
        sl.update(&Evento::MouseMove(Point2D::new(x + w / 2, 10)));
        assert_eq!(sl.valor, 0, "pasar por encima no lo cambia");
        sl.update(&Evento::MouseClick(Point2D::new(x + w / 2, 10)));
        assert_eq!(sl.valor, 50);
        sl.update(&Evento::MouseMove(Point2D::new(x + w + 200, 90)));
        assert_eq!(sl.valor, 100, "arrastrando sigue aunque salga");
        sl.update(&Evento::MouseSuelto(Point2D::new(x + w + 200, 90)));
        sl.update(&Evento::MouseMove(Point2D::new(x, 10)));
        assert_eq!(sl.valor, 100, "soltado ya no lo sigue");
    }

    #[test]
    fn la_ventana_acomoda_debajo_de_la_cabecera() {
        let r = Rect::new(10, 20, 300, 200);
        let mut v = Ventana::nuevo("v", r, "Ajustes");
        assert!(v.agregar_label_auto(Label::nuevo("l", Rect::new(0, 0, 0, 0), "Medidas")));
        let l = v.panel.labels[0].as_ref().unwrap();
        assert!(l.obj.rect.y >= r.y + ALTO_CABECERA as i32, "el texto no va encima del título");
        assert_eq!(Theme::plano_oscuro().alto_cabecera, ALTO_CABECERA);
        // Lo que no entra debajo de la cabecera lo dice.
        let mut chica = Ventana::nuevo("c", Rect::new(0, 0, 200, 60), "Chica");
        assert!(!chica.agregar_boton_auto(Button::nuevo("No entra", Rect::new(0, 0, 100, 40))));
    }

    #[test]
    fn estado_de_compone_bits() {
        assert_eq!(estado_de(false, false, false), NORMAL);
        assert_eq!(estado_de(false, true, false), HOVER);
        assert_eq!(estado_de(true, true, false), PRESIONADO);
        assert_eq!(estado_de(false, false, true), NORMAL | FOCO);
        assert_eq!(estado_de(true, false, true), PRESIONADO | FOCO);
        assert_eq!(estado_de(false, true, true), HOVER | FOCO);
    }

    #[test]
    fn los_temas_construyen_estilos_const() {
        for t in [Theme::por_defecto(), Theme::oscuro_azul(), Theme::claro_verde(), Theme::esquinas_afiladas(),
                  Theme::plano_claro(), Theme::plano_oscuro()] {
            assert!(n_capas(&t.boton) >= 1 && n_capas(&t.boton) <= 8);
            assert!(n_capas(&t.panel) >= 1 && n_capas(&t.panel) <= 8);
            assert!(n_capas(&t.ventana) >= 1 && n_capas(&t.ventana) <= 8);
            assert!(n_capas(&t.slider_riel) >= 1 && n_capas(&t.slider_riel) <= 8);
            assert!(n_capas(&t.slider_pomo) >= 1 && n_capas(&t.slider_pomo) <= 8);
        }
    }

    #[test]
    fn boton_capas_en_orden() {
        let t = Theme::por_defecto();
        // Capa 0: sombra siempre activa
        let sombra = t.boton.capas[0].expect("sombra");
        assert!(matches!(sombra.capa, Capa::Sombra { .. }));
        assert_eq!(sombra.cuando, NORMAL | HOVER | PRESIONADO | FOCO);
        // Capas 1..3: relleno por estado (NORMAL → HOVER → PRESIONADO)
        assert!(matches!(t.boton.capas[1].expect("r0").capa, Capa::Relleno(_)));
        assert_eq!(t.boton.capas[1].unwrap().cuando, NORMAL);
        assert_eq!(t.boton.capas[2].unwrap().cuando, HOVER);
        assert_eq!(t.boton.capas[3].unwrap().cuando, PRESIONADO);
        // Última capa: resplandor solo con foco
        let ult = t.boton.capas.iter().flatten().last().unwrap();
        assert!(matches!(ult.capa, Capa::Resplandor { .. }));
        assert_eq!(ult.cuando, FOCO);
    }

    #[test]
    fn esquinas_afiladas_hereda_estilos_y_ponen_radio() {
        let a = Theme::esquinas_afiladas();
        let p = Theme::por_defecto();
        assert_eq!(a.corner_radius, 0);
        assert_eq!(a.border_width, 1);
        assert_eq!(n_capas(&a.boton), n_capas(&p.boton));
        assert_eq!(n_capas(&a.panel), n_capas(&p.panel));
    }

    #[test]
    fn las_teclas_son_las_de_linux() {
        // El teclado manda los códigos de evdev (flecha derecha = 106): con otros números el
        // deslizador, la lista y el desplazable no respondían.
        let tecla = |k| Evento::TeclaPresionada(k);
        let mut sl = Slider::nuevo("s", Rect::new(0, 0, 300, 28), 0, 5);
        sl.focus = true;
        sl.update(&tecla(codigo::DERECHA));
        assert_eq!(sl.valor, 1, "con un rango de 5 el paso es 1, no 0");
        sl.update(&tecla(codigo::ARRIBA));
        sl.update(&tecla(codigo::IZQUIERDA));
        assert_eq!(sl.valor, 1);
        let mut c = ComboBox::nuevo("c", Rect::new(0, 0, 100, 30), &["a", "b"]).unwrap();
        c.focus = true;
        c.update(&tecla(codigo::ABAJO));
        assert_eq!(c.seleccionada, 1);
        let mut m = Menu::nuevo("m", Rect::new(0, 0, 100, 30), "M", &["x"]).unwrap();
        m.focus = true;
        m.update(&tecla(codigo::ENTER));
        assert!(m.abierta);
        let mut sa = ScrollArea::nuevo("sa", Rect::new(0, 0, 100, 100), 400);
        sa.hover = true;
        sa.update(&tecla(codigo::ABAJO));
        assert_eq!(sa.scroll_y, 20);
        let mut cb = Checkbox::nuevo("k", Rect::new(0, 0, 20, 20));
        cb.focus = true;
        cb.update(&tecla(codigo::ESPACIO));
        assert!(cb.marcado);
    }

    #[test]
    fn el_deslizador_no_desborda_con_un_rango_grande() {
        let mut sl = Slider::nuevo("s", Rect::new(0, 0, 300, 28), 0, 4_000_000_000);
        let r = sl.obj.rect_pantalla();
        let (x, w) = sl.riel(r);
        sl.update(&Evento::MouseClick(Point2D::new(x + w, 10)));
        assert_eq!(sl.valor, 4_000_000_000);
    }

    #[test]
    fn los_temas_clasicos_usan_su_propio_acento() {
        // El sugerido y la casilla marcada van del color del tema, no del naranja común.
        assert_eq!(Theme::oscuro_azul().paleta.acento, Rgb::new(60, 120, 240));
        assert_eq!(Theme::claro_verde().paleta.acento, Rgb::new(60, 150, 60));
        assert_eq!(Theme::plano_oscuro().paleta.acento, Paleta::oscura().acento);
    }
}
