//! Lógica del demo (showroom), separada de la pantalla y de la entrada para
//! poder probarla sin hardware: `main.rs` solo abre DRM/evdev y le pasa a la
//! `App` los eventos y el buffer trasero.
//!
//! - Izquierda: ventana con botones, checkbox y slider (estilos por capas del Theme).
//! - Derecha: vista cartesiana con malla, ejes y el boceto (puntos con snap).
//! - Ventanas del escritorio (ObjetoUniversal): clic para seleccionar, arrastre
//!   para mover, botones de cabecera (minimizar/cerrar), flechas del teclado
//!   numérico para mover, R rota (cuaternión), +/- escalan, T/Q pintan la capa 1,
//!   M minimiza/restaura, X cierra.
//! - Capas (norma de RustGraph: cada capa se dibuja una vez): lo que no flota (fondo, panel, malla,
//!   botones, barra) es la VENTANA, la capa de abajo: vive en su memoria y
//!   solo se redibuja la zona que cambia ella misma. Las ventanas A, B y C son
//!   widgets del compositor: sus matrices se dibujan una vez y moverlas,
//!   rotarlas o escalarlas solo arma esa zona (ventana copiada + capas encima).
#![cfg_attr(not(test), no_std)]

use core::cell::UnsafeCell;

use escritorio::escritorio::Escritorio;
use bus::evento_registro::Evento as EventoRegistro;
use escritorio::logica::{COMPUTO_ARCO, COMPUTO_CERRADO, COMPUTO_LINEA};
use escritorio::objeto::{BotonCabecera, ObjetoUniversal, ACTIVO, CON_MARCO, VISIBLE};
use compositor::{Compositor, Error as ErrorCapas};
use escritorio::contenido::{Contenido, ErrorContenido, CELDAS_BLOQUE};
use escritorio::objeto::ConContenido;
use bus::{Bus, Evento};
use input as tecla;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{rasterizaciones_totales, reiniciar_rasterizaciones, Danio, DanioDoble, Rgb, Surface};
use rustgraph_texto::{alto_texto, ancho_texto, dibujar_texto, u32_a_dec};
use rustgraph_widgets::{estado_de, Button, Checkbox, Label, Slider, Theme, Ventana, Widget};

// ── Sprites de los botones ───────────────────────────────────────────

/// Botones cacheados del showroom.
pub const NBOT: usize = 3;
/// NORMAL/HOVER/PRESIONADO × sin/con foco.
const ESTADOS: usize = 6;
/// Botón 120×40 + margen 8 por lado (sombra blur 5, glow 6).
const SP_W: u32 = 136;
const SP_H: u32 = 56;
const SP_PX: usize = (SP_W * SP_H) as usize;
const POOL_PX: usize = NBOT * ESTADOS * SP_PX;

/// Id de los botones en el bus de capas (0..=127 entra en el registro de 64 bits),
/// lejos de los ids de los ObjetoUniversal del escritorio.
const ID_BOTON_BASE: u8 = 100;
/// Id de la ventana que muestra el último cálculo.
const ID_VENTANA_CALCULO: u8 = 12;

/// Escala de un paso de +/- (×1.25 y su inversa).
const ESCALA_PASO: Q64 = Q64::de_fraccion(5, 4);
const ESCALA_PASO_INV: Q64 = Q64::de_fraccion(4, 5);
/// Rotación de un toque de R (radianes, ~14°).
const ROTACION_PASO: Q64 = Q64::de_fraccion(1, 4);

/// Lo que la sombra de la ventana showroom sobresale de su rect.
const MARGEN_PANEL: u32 = 32;
/// Unidad de mundo del boceto: 1 nodo de malla = UNI.
const UNI: i32 = 16;
/// Puntos del boceto (tamaño fijo).
const MAX_PTS: usize = 32;

/// Bloques de capas del compositor (16 KB cada uno: 4 MB).
pub const BLOQUES: usize = 256;

/// Bloques de la reserva de contenido de las ventanas (64 × 64 celdas cada uno).
pub const BLOQUES_CONTENIDO: usize = 16;

/// Memoria grande del demo: la da `main` (mmap) o las pruebas.
pub struct Memoria {
    /// La capa de la ventana: ancho × alto píxeles.
    pub ventana: &'static mut [u32],
    /// Reserva de bloques para las capas de los widgets (`BLOQUES` × `PX_BLOQUE`).
    pub bloques: &'static mut [u32],
    /// Reserva de contenido de las ventanas (`BLOQUES_CONTENIDO` × `CELDAS_BLOQUE` celdas).
    pub contenido: &'static mut [u32],
}

impl Memoria {
    /// Lo que necesita cada parte (en `u32`) para una pantalla de `w` × `h`: ventana, bloques
    /// de capas y contenido.
    pub const fn tamanos(w: u32, h: u32) -> (usize, usize, usize) {
        (compositor::px_ventana(w, h), BLOQUES * compositor::PX_BLOQUE, BLOQUES_CONTENIDO * CELDAS_BLOQUE)
    }
}

/// Lo que puede fallar al armar el demo (nunca callado).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorApp {
    Capas(ErrorCapas),
    Contenido(ErrorContenido),
    /// La ventana del muestrario no tiene lugar para todos sus widgets (8 de cada tipo).
    Widgets,
}

impl From<ErrorCapas> for ErrorApp {
    fn from(e: ErrorCapas) -> Self {
        ErrorApp::Capas(e)
    }
}

/// Zona que ocupa el cursor centrado en (x, y).
const fn rect_cursor(x: i32, y: i32) -> Rect {
    Rect::new(x - 8, y - 8, 17, 17)
}

/// Zona del sprite de un botón (el botón más el margen de sombra/brillo).
const fn rect_sprite(r: Rect) -> Rect {
    Rect::new(r.x - 8, r.y - 8, SP_W, SP_H)
}

/// Slot del pool para el estado del botón: 0..2 = NORMAL/HOVER/PRESIONADO,
/// +3 con foco (el glow del foco es otra capa del estilo → otro sprite).
fn slot_de(presionado: bool, hover: bool, foco: bool) -> usize {
    let base = if presionado { 2 } else if hover { 1 } else { 0 };
    base + if foco { 3 } else { 0 }
}

/// Firma barata (FNV-1a) de una lista de valores: si cambia, cambió lo que se ve.
fn firma(vals: &[i32]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in vals {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// Mezcla `a` sobre `b` con peso `t`/255.
fn mezcla(a: Rgb, b: Rgb, t: u32) -> Rgb {
    let m = |x: u8, y: u8| ((x as u32 * t + y as u32 * (255 - t)) / 255) as u8;
    Rgb::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}

/// Dibuja el número entero `v` desde `x` y devuelve la X siguiente al texto.
fn txt_num(s: &Surface, x: i32, y: i32, v: i32, c: Rgb) -> i32 {
    let mut fin = x;
    if v < 0 {
        dibujar_texto(s, fin, y, "-", c);
        fin += ancho_texto("-") as i32;
    }
    let mut buf = [0u8; 12];
    let n = u32_a_dec(v.unsigned_abs(), &mut buf);
    if let Ok(t) = core::str::from_utf8(&buf[..n]) {
        dibujar_texto(s, fin, y, t, c);
        fin += ancho_texto(t) as i32;
    }
    fin
}

/// Cursor tipo cruz: sombra oscura gruesa, trazo claro y centro acentuado.
fn dibujar_cursor(s: &Surface, x: i32, y: i32, centro: Rgb) {
    let sombra = Rgb::new(8, 8, 12);
    let claro = Rgb::new(235, 238, 246);
    s.fill_rect(Rect::new(x - 8, y - 1, 17, 3), sombra);
    s.fill_rect(Rect::new(x - 1, y - 8, 3, 17), sombra);
    s.fill_rect(Rect::new(x - 8, y, 17, 1), claro);
    s.fill_rect(Rect::new(x, y - 8, 1, 17), claro);
    s.fill_rect(Rect::new(x, y, 1, 1), centro);
}

/// Flecha hacia arriba en la capa `capa` (16 × 16) de la ventana `id` (para que se vea la
/// rotación).
fn dibujar_flecha(esc: &mut Escritorio, id: u8, capa: u8, color: u32) {
    for y in 4..13 {
        esc.poner_celda(id, capa, 7, y, color);
        esc.poner_celda(id, capa, 8, y, color);
    }
    for i in 0..4 {
        for x in (7 - i)..=(8 + i) {
            esc.poner_celda(id, capa, x, 1 + i, color);
        }
    }
}

/// Un aro fino en la capa `capa` (64 × 64) de la ventana `id`: el contenido de más resolución
/// que 16 × 16 (con 16 celdas el aro sería escalonado).
fn dibujar_aro(esc: &mut Escritorio, id: u8, capa: u8, color: u32) {
    for y in 0..64i32 {
        for x in 0..64i32 {
            let d2 = (2 * x - 63) * (2 * x - 63) + (2 * y - 63) * (2 * y - 63);
            // Radio 26 a 28 celdas (en dobles: 52² a 56²).
            if (52 * 52..=56 * 56).contains(&d2) {
                esc.poner_celda(id, capa, x as u32, y as u32, color);
            }
        }
    }
}

/// La ventana `o` con la reserva de contenido del escritorio (para el compositor).
fn con<'e, 'a>(o: &'e ObjetoUniversal, esc: &'e Escritorio<'a>) -> ConContenido<'e, 'a> {
    ConContenido { objeto: o, contenido: &esc.contenido }
}

/// El demo entero: estado, eventos, daño y dibujo. Sin I/O.
pub struct App {
    w: u32,
    h: u32,
    tema_oscuro: Theme,
    tema_claro: Theme,
    usar_claro: bool,
    win: Ventana,
    escritorio: Escritorio<'static>,
    ultimo_resultado: u32,
    saliendo: bool,

    // Cursor y arrastres
    mx: i32,
    my: i32,
    ventana_arrastrando: bool,
    win_grab: (i32, i32),
    arrastrando: bool,
    grab: (i32, i32),
    inicio_pan: (i32, i32),

    // Vista cartesiana y boceto
    vista: Rect,
    off_x: i32,
    off_y: i32,
    pts: [(i32, i32); MAX_PTS],
    n_pts: usize,

    // Barra de estado
    barra: Rect,

    // Bus de capas: productores = vigilante de botones y escritorio;
    // consumidor = el dibujo (marca daño y elige el sprite de cada botón).
    bus_capas: Bus,
    perdidos_vistos: u32,
    prev_slot: [u8; NBOT],
    capa_actual: [u8; NBOT],

    // Daño y firmas de lo que no viaja por flags
    danio: DanioDoble,
    firma_panel: u64,
    firma_vista: u64,
    firma_barra: u64,
    cursor_prev: (i32, i32, bool),
    claro_prev: bool,

    // KPIs de la barra (lo que se muestra queda fijo durante el dibujo)
    skips: u32,
    skips_mostrado: u32,
    rast_mostrado: usize,

    // Cache de sprites: pool fijo, un tema a la vez.
    calibrado_para: u8,
    sprites: UnsafeCell<[u32; POOL_PX]>,

    // Capas: la ventana (lo que no flota) y las de los widgets que flotan.
    comp: Compositor<'static>,
    /// Zonas de la ventana que cambiaron ellas mismas (se redibujan en su capa).
    danio_ventana: Danio,
    /// Vuelta del ciclo t (las matrices de efecto se atienden según su ciclo).
    t: u32,
    /// Capas dibujadas, y si alguna no tuvo lugar (se muestra, nunca callado).
    capas_mostrado: u32,
    sin_lugar: bool,
    /// La ventana que va en un plano de la placa (P la sube y la baja).
    plano: Option<u8>,
    /// Por qué la placa no dio el plano (se muestra en la barra).
    falla_plano: Option<&'static str>,
    /// Píxeles de la ventana redibujados desde el arranque (prueba de que mover
    /// widgets no la toca).
    px_ventana_redibujados: u64,
}

impl App {
    /// `mem`: la capa de la ventana y la reserva de bloques (ver `Memoria`).
    pub fn nuevo(w: u32, h: u32, mem: Memoria) -> Result<Self, ErrorApp> {
        let tema_oscuro = Theme::plano_oscuro();
        let tema_claro = Theme::plano_claro();

        // ── Showroom: ventana con widgets colocados a mano ──
        let wx0: i32 = 16;
        let wy0: i32 = 28;
        let wpanel: u32 = 310;
        let hpanel: u32 = h.saturating_sub(180).max(300);
        let mut win = Ventana::nuevo("win", Rect::new(wx0, wy0, wpanel, hpanel), "RustGraph · estilos");
        let wyc: i32 = wy0 + tema_oscuro.alto_cabecera as i32 - 24;

        let mut entran = true;
        entran &= win.agregar_boton(Button::nuevo("Tema", Rect::new(wx0 + 12, wyc + 36, 120, 40)));
        entran &= win.agregar_boton(Button::nuevo("Malla", Rect::new(wx0 + 144, wyc + 36, 120, 40)));
        entran &= win.agregar_boton(Button::nuevo("Salir", Rect::new(wx0 + 12, wyc + 88, 120, 40)));
        // El pintado directo de los botones lo reemplaza el blit del sprite.
        for bi in 0..NBOT {
            if let Some(b) = win.panel.botones[bi].as_mut() {
                b.obj.estilo.visible = false;
            }
        }
        entran &= win.agregar_label(Label::nuevo("ayuda1", Rect::new(wx0 + 144, wyc + 94, 155, 16), "Tab mueve el foco"));
        entran &= win.agregar_label(Label::nuevo("ayuda2", Rect::new(wx0 + 144, wyc + 112, 155, 16), "Esp/Ent activan"));
        entran &= win.agregar_label(Label::nuevo("ayuda3", Rect::new(wx0 + 144, wyc + 130, 155, 16), "Arrastrá la malla"));
        let mut chk = Checkbox::nuevo("Mostrar malla", Rect::new(wx0 + 12, wyc + 144, 20, 20));
        chk.marcado = true;
        entran &= win.agregar_checkbox(chk);
        let mut paso = Slider::nuevo("Paso", Rect::new(wx0 + 12, wyc + 184, 190, 24), 16, 120);
        paso.valor = 40;
        entran &= win.agregar_slider(paso);
        entran &= win.agregar_label(Label::nuevo("ayuda4", Rect::new(wx0 + 12, wyc + 224, 190, 16), "Rueda: zoom también"));
        entran &= win.agregar_label(Label::nuevo("ayuda5", Rect::new(wx0 + 12, wyc + 244, 220, 16), "Clic corto: punto · C limpia"));
        entran &= win.agregar_label(Label::nuevo("ayuda6", Rect::new(wx0 + 12, wyc + 264, 260, 16), "Botones: 1 rasterización, luego blit"));

        if !entran {
            return Err(ErrorApp::Widgets);
        }

        // ── Escritorio: un solo registro de ObjetoUniversal ──
        let mut escritorio = Escritorio::nuevo(Contenido::nuevo(mem.contenido));
        // Objetos de cómputo (sin marco): destino de los requests de los botones.
        for bi in 0..NBOT {
            escritorio.registrar(ObjetoUniversal::calculo(bi as u8));
        }
        // Ventanas: capa 1 = fondo de color, capa 2 = flecha encima (z mayor).
        let (wm, hm) = (w as i32, h as i32);
        let ventanas: [(u8, Rect, &'static str, u32, u32); 3] = [
            (10, Rect::new(wm / 2 - 240, hm / 2 - 80, 200, 120), "Ventana A", COMPUTO_LINEA, 0x004400),
            (11, Rect::new(wm / 2 + 40, hm / 2 - 80, 200, 120), "Ventana B", COMPUTO_ARCO, 0x000044),
            (ID_VENTANA_CALCULO, Rect::new(wm / 2 - 100, hm / 2 + 60, 200, 100), "Ventana C", COMPUTO_CERRADO, 0x440000),
        ];
        for (id, r, titulo, flag, color) in ventanas {
            let mut v = ObjetoUniversal::ventana(id, r, titulo);
            v.activar_flag(flag);
            escritorio.registrar(v);
            // Capa 1 (16 × 16): el fondo; capa 2 (16 × 16): la flecha; capa 3 (64 × 64): un aro.
            for (capa, lado) in [(1, 16), (2, 16), (3, 64)] {
                escritorio.crear_capa(id, capa, lado, lado).map_err(ErrorApp::Contenido)?;
            }
            escritorio.llenar_capa(id, 1, color);
            dibujar_flecha(&mut escritorio, id, 2, 0xE8E8F0);
            dibujar_aro(&mut escritorio, id, 3, 0xF0C040);
            if let Some(v) = escritorio.buscar_mut(id) {
                v.tomar_cambios(); // el estado inicial no es un "cambio"
            }
        }
        escritorio.activar(Some(10));

        // Vista cartesiana a la derecha del panel; barra de estado abajo.
        let vx = wx0 + wpanel as i32 + 16;
        let vy = wy0 + 16;
        let vista = Rect::new(vx, vy, w.saturating_sub(vx as u32 + 16).max(64), h.saturating_sub(vy as u32 + 96).max(64));
        let barra = Rect::new(16, h as i32 - 56, w.saturating_sub(32), 40);

        let mut prev_slot = [0u8; NBOT];
        for (bi, slot) in prev_slot.iter_mut().enumerate() {
            if let Some(b) = win.panel.botones[bi].as_ref() {
                *slot = slot_de(b.presionado, b.hover, b.focus) as u8;
            }
        }

        let mut app = Self {
            w,
            h,
            tema_oscuro,
            tema_claro,
            usar_claro: false,
            win,
            escritorio,
            ultimo_resultado: 0,
            saliendo: false,
            mx: w as i32 / 2,
            my: h as i32 / 2,
            ventana_arrastrando: false,
            win_grab: (0, 0),
            arrastrando: false,
            grab: (0, 0),
            inicio_pan: (0, 0),
            vista,
            off_x: 0,
            off_y: 0,
            pts: [(0, 0); MAX_PTS],
            n_pts: 0,
            barra,
            bus_capas: Bus::nuevo(),
            perdidos_vistos: 0,
            prev_slot,
            capa_actual: prev_slot,
            danio: DanioDoble::nuevo(Rect::new(0, 0, w, h)),
            firma_panel: 0,
            firma_vista: 0,
            firma_barra: 0,
            cursor_prev: (w as i32 / 2, h as i32 / 2, false),
            claro_prev: false,
            skips: 0,
            skips_mostrado: 0,
            rast_mostrado: 0,
            calibrado_para: 255,
            sprites: UnsafeCell::new([0; POOL_PX]),
            comp: {
                // Formato de la pantalla DRM (XRGB8888); `calibrar` lo ajusta.
                // SAFETY: vista sin píxeles: solo se usa su formato.
                let formato = unsafe { Surface::new(core::ptr::null_mut(), 0, 0, 0, 16, 8, 0) };
                Compositor::nuevo(w, h, mem.ventana, mem.bloques, &formato)?
            },
            danio_ventana: Danio::nuevo(),
            t: 0,
            capas_mostrado: 0,
            sin_lugar: false,
            plano: None,
            falla_plano: None,
            px_ventana_redibujados: 0,
        };
        app.danio_ventana.marcar(Rect::new(0, 0, w, h));
        app.firma_panel = app.calc_firma_panel();
        app.firma_vista = app.calc_firma_vista();
        app.firma_barra = app.calc_firma_barra();
        Ok(app)
    }

    /// Posición del cursor (para sincronizar los dispositivos de entrada).
    pub const fn cursor(&self) -> Point2D {
        Point2D::new(self.mx, self.my)
    }

    /// El usuario pidió salir (ESC o botón "Salir").
    pub const fn quiere_salir(&self) -> bool {
        self.saliendo
    }

    fn tema(&self) -> &Theme {
        if self.usar_claro { &self.tema_claro } else { &self.tema_oscuro }
    }

    fn paso_malla(&self) -> i32 {
        self.win.panel.sliders[0].as_ref().map_or(40, |sl| sl.valor).max(2) as i32
    }

    fn malla_visible(&self) -> bool {
        self.win.panel.checkboxes[0].as_ref().is_some_and(|c| c.marcado)
    }

    /// Origen (0, 0) del mundo en pantalla.
    fn origen(&self) -> (i32, i32) {
        (self.vista.x + self.vista.w as i32 / 2 + self.off_x, self.vista.y + self.vista.h as i32 / 2 + self.off_y)
    }

    /// Vista del sprite `(bi, ei)` dentro del pool (rangos disjuntos, sin alloc).
    fn sprite(&self, bi: usize, ei: usize) -> Surface {
        debug_assert!(bi < NBOT && ei < ESTADOS);
        let base = (bi * ESTADOS + ei) * SP_PX;
        // SAFETY: el pool vive lo que vive `self`; cada sprite es un rango
        // disjunto [base, base+SP_PX). UnsafeCell permite escribirlo a través
        // de `&self` (solo la calibración escribe, y nada lee al mismo tiempo).
        unsafe {
            let ptr = (self.sprites.get() as *mut u32).add(base);
            Surface::new(ptr, SP_W, SP_H, SP_W, 16, 8, 0)
        }
    }

    // ── Eventos ──────────────────────────────────────────────────────

    /// Procesa un evento de entrada.
    pub fn evento(&mut self, ev: &Evento) {
        match *ev {
            Evento::MouseMove(p) => {
                self.mx = p.x.clamp(0, self.w as i32 - 1);
                self.my = p.y.clamp(0, self.h as i32 - 1);
                self.win.actualizar_hover(Point2D::new(self.mx, self.my));
                if self.ventana_arrastrando {
                    // Arrastrar la ventana activa: solo cambia su capa 0.
                    let (dx, dy) = (self.mx - self.win_grab.0, self.my - self.win_grab.1);
                    if let Some(v) = self.escritorio.activo_mut() {
                        v.mover(dx, dy);
                    }
                    self.win_grab = (self.mx, self.my);
                } else if self.arrastrando {
                    // Pan pegado al mouse.
                    self.off_x = (self.inicio_pan.0 + (self.mx - self.grab.0)).clamp(-2000, 2000);
                    self.off_y = (self.inicio_pan.1 + (self.my - self.grab.1)).clamp(-2000, 2000);
                }
            }
            Evento::MouseClick(p) => self.clic(p),
            Evento::MouseSuelto(_) => {
                if self.arrastrando {
                    // Clic corto (sin mover): fija un punto con snap al nodo más cercano.
                    let mov = (self.mx - self.grab.0).abs().max((self.my - self.grab.1).abs());
                    if mov <= 4 && self.n_pts < MAX_PTS {
                        let paso = self.paso_malla();
                        let (ox, oy) = self.origen();
                        // Pantalla → mundo (redondeo hacia −∞ también en negativos).
                        let wx = ((self.mx - ox) * UNI + paso / 2).div_euclid(paso);
                        let wy = ((self.my - oy) * UNI + paso / 2).div_euclid(paso);
                        let snap = |v: i32| (v + UNI / 2).div_euclid(UNI) * UNI;
                        self.pts[self.n_pts] = (snap(wx), snap(wy));
                        self.n_pts += 1;
                    }
                }
                self.arrastrando = false;
                self.ventana_arrastrando = false;
            }
            Evento::Rueda(delta) => {
                // Ruleta = zoom: mueve el slider real para que todo quede sincronizado.
                if let Some(sl) = self.win.panel.sliders[0].as_mut() {
                    let nv = if delta > 0 { sl.valor.saturating_sub(4) } else { sl.valor.saturating_add(4) };
                    sl.valor = nv.clamp(sl.min, sl.max);
                }
            }
            Evento::TeclaPresionada(k) => self.tecla(k),
            _ => {}
        }
        // Click, soltar, Tab y Espacio los procesan los propios widgets.
        self.win.update(ev);
        // Vigilante de capas: si la capa activa de un botón cambió, el flag viaja
        // por el bus. Capa 0 es la transformación: el sprite `slot` es la capa `slot+1`.
        for bi in 0..NBOT {
            if let Some(b) = self.win.panel.botones[bi].as_ref() {
                let slot = slot_de(b.presionado, b.hover, b.focus) as u8;
                if slot != self.prev_slot[bi] {
                    self.prev_slot[bi] = slot;
                    // Lleno: el bus lo cuenta en perdidos() y la vuelta repinta todo.
                    let _ = self.bus_capas.publicar_cambio_capa(ID_BOTON_BASE + bi as u8, slot + 1);
                }
            }
        }
    }

    fn clic(&mut self, p: Point2D) {
        if let Some(id) = self.escritorio.en_punto(p.x, p.y) {
            self.escritorio.activar(Some(id));
            self.arrastrando = false;
            // Botones de la cabecera: mapeo inverso a locales, así que sirve
            // igual con la ventana girada o ampliada.
            match self.escritorio.buscar(id).and_then(|o| o.boton_en(p.x, p.y)) {
                Some(BotonCabecera::Cerrar) => {
                    self.escritorio.cerrar(id);
                    self.ventana_arrastrando = false;
                }
                Some(BotonCabecera::Minimizar) => {
                    if let Some(v) = self.escritorio.buscar_mut(id) {
                        if v.esta_minimizado() { v.restaurar() } else { v.minimizar() }
                    }
                    self.ventana_arrastrando = false;
                }
                None => {
                    self.ventana_arrastrando = true;
                    self.win_grab = (p.x, p.y);
                }
            }
        } else if self.vista.contains(p) {
            // Clic dentro de la vista = agarrar el pan (o fijar punto si no se mueve).
            self.arrastrando = true;
            self.ventana_arrastrando = false;
            self.grab = (p.x, p.y);
            self.inicio_pan = (self.off_x, self.off_y);
        }
    }

    fn tecla(&mut self, k: u32) {
        let Ok(k) = u16::try_from(k) else { return };
        match k {
            tecla::KEY_ESC => self.saliendo = true,
            // Pan de la vista: A/D/W/S o flechas.
            tecla::KEY_A | tecla::KEY_LEFT => self.off_x = (self.off_x - 40).max(-2000),
            tecla::KEY_D | tecla::KEY_RIGHT => self.off_x = (self.off_x + 40).min(2000),
            tecla::KEY_W | tecla::KEY_UP => self.off_y = (self.off_y - 40).max(-2000),
            tecla::KEY_S | tecla::KEY_DOWN => self.off_y = (self.off_y + 40).min(2000),
            tecla::KEY_ENTER => { self.off_x = 0; self.off_y = 0; }
            tecla::KEY_C => self.n_pts = 0,
            // La ventana activa a un plano de la placa (o de vuelta a la pantalla).
            tecla::KEY_P => {
                if self.plano.is_some() {
                    self.bajar_plano();
                } else if let Some(id) = self.escritorio.activo() {
                    let puede = self.escritorio.buscar(id).map(|o| o.afin_2d()).is_some_and(|(cx, cy, [a, b, c, d])| {
                        Compositor::puede_ir_a_plano(&compositor::Afin { centro_x: cx, centro_y: cy, a, b, c, d })
                    });
                    if puede {
                        self.comp.poner_en_plano(id, true);
                        self.plano = Some(id);
                        self.falla_plano = None;
                        self.marcar_zona(id);
                    } else {
                        self.falla_plano = Some("girada no va a un plano");
                    }
                }
                self.marcar_ventana(self.barra);
            }
            // Contenido de la ventana activa (capa 1).
            tecla::KEY_T | tecla::KEY_Q => {
                if let Some(id) = self.escritorio.activo() {
                    self.escritorio.llenar_capa(id, 1, if k == tecla::KEY_T { 0x00FF00 } else { 0xFF0000 });
                }
            }
            // Ventana activa: cerrar o minimizar/restaurar.
            tecla::KEY_X => {
                if let Some(id) = self.escritorio.activo() {
                    self.escritorio.cerrar(id);
                    self.ventana_arrastrando = false;
                }
            }
            _ => {
                let Some(v) = self.escritorio.activo_mut() else { return };
                match k {
                    // Transformación (capa 0): teclado numérico mueve, R rota, +/- escalan.
                    tecla::KEY_KP4 => v.mover(-40, 0),
                    tecla::KEY_KP6 => v.mover(40, 0),
                    tecla::KEY_KP8 => v.mover(0, -40),
                    tecla::KEY_KP2 => v.mover(0, 40),
                    tecla::KEY_R => {
                        v.rotar(ROTACION_PASO);
                        // Los planos no giran: girada vuelve a la pantalla.
                        if self.plano.is_some() {
                            self.bajar_plano();
                        }
                    }
                    // En 1/8 u 8 la escala ya no cambia: se ve en la pantalla.
                    tecla::KEY_KPPLUS | tecla::KEY_EQUAL => { v.escalar(ESCALA_PASO); }
                    tecla::KEY_KPMINUS | tecla::KEY_MINUS => { v.escalar(ESCALA_PASO_INV); }
                    tecla::KEY_M => {
                        if v.esta_minimizado() { v.restaurar() } else { v.minimizar() }
                    }
                    _ => {}
                }
            }
        }
    }

    // ── Frame ────────────────────────────────────────────────────────

    /// Avanza un frame. Si hay algo que mostrar lo dibuja en `s` (el buffer
    /// trasero) y devuelve `true`: el llamante hace present y `tras_present`.
    /// Sin cambios no toca nada y devuelve `false`.
    pub fn frame(&mut self, s: &Surface) -> bool {
        reiniciar_rasterizaciones();
        self.acciones();
        if self.saliendo {
            return false;
        }
        self.recolectar_danio();
        if !self.danio.hay_cambios() {
            self.skips += 1;
            return false;
        }

        if self.calibrado_para != self.usar_claro as u8 {
            self.calibrar(s);
            // El buffer quedó con el frame de calibración: hay que pintarlo entero.
            self.danio.marcar_todo();
        }

        // Lo que muestra la barra queda fijo durante todo el dibujo.
        self.skips_mostrado = self.skips;
        self.skips = 0;
        // 1. La ventana: solo las zonas que cambiaron ellas mismas.
        let ventana = self.comp.ventana();
        self.danio_ventana.recortar(Rect::new(0, 0, self.w, self.h));
        let zonas = self.danio_ventana;
        for r in zonas.rects() {
            self.dibujar_ventana(&ventana.con_recorte(*r));
            self.px_ventana_redibujados += r.area();
        }
        self.danio_ventana.limpiar();
        // 2. Armar la salida: ventana copiada + widgets encima + cursor.
        let a_pintar = self.danio.a_pintar();
        let centro = self.color_cursor();
        for r in a_pintar.rects() {
            let (comp, esc) = (&mut self.comp, &self.escritorio);
            comp.componer(s, *r, en_orden(esc));
            dibujar_cursor(&s.con_recorte(*r), self.mx, self.my, centro);
        }
        true
    }

    fn color_cursor(&self) -> Rgb {
        // Rojo mientras algo está agarrado.
        if self.cursor_prev.2 { Rgb::new(255, 90, 90) } else { self.tema().focus }
    }

    /// Marca una zona de la ventana (cambió ella misma) y la de la salida.
    fn marcar_ventana(&mut self, r: Rect) {
        self.danio_ventana.marcar(r);
        self.danio.marcar(r);
    }

    /// Dibuja de nuevo todas las capas de los widgets (tema nuevo o flags perdidos).
    fn rasterizar_widgets(&mut self) {
        let paleta = if self.usar_claro { &self.tema_claro.paleta } else { &self.tema_oscuro.paleta };
        for o in self.escritorio.objetos.iter() {
            let w = con(o, &self.escritorio);
            if self.comp.rasterizar_todo(&w, paleta).is_err() {
                self.sin_lugar = true;
            }
            let (antes, ahora) = self.comp.tomar_danio(&w);
            self.danio.marcar(antes);
            self.danio.marcar(ahora);
        }
    }

    /// Llamar después de cada present.
    pub fn tras_present(&mut self) {
        self.danio.tras_present();
        self.rast_mostrado = rasterizaciones_totales();
        self.capas_mostrado = self.comp.capas_dibujadas;
    }

    /// Acciones de los botones del showroom y contenido dinámico.
    fn acciones(&mut self) {
        for bi in 0..NBOT {
            let Some(b) = self.win.panel.botones[bi].as_mut() else { continue };
            if !b.presionado {
                continue;
            }
            b.presionado = false;
            // El botón envía un Request al escritorio para calcular.
            let flags = match bi {
                0 => COMPUTO_LINEA,
                1 => COMPUTO_LINEA | COMPUTO_ARCO,
                _ => COMPUTO_LINEA | COMPUTO_ARCO | COMPUTO_CERRADO,
            };
            let req = EventoRegistro::request_con_flags(bi as u8, 0, flags, 100);
            if !self.escritorio.bus.publicar_registro(req) {
                b.presionado = true; // Bus lleno: el pedido queda para la vuelta siguiente.
                continue;
            }
            if let Some(res) = self.escritorio.procesar_un_evento() {
                self.ultimo_resultado = res;
            }
            let _ = self.escritorio.bus.recibir_registro(); // la respuesta ya se usó
            match bi {
                0 => self.usar_claro = !self.usar_claro,
                1 => {
                    if let Some(c) = self.win.panel.checkboxes[0].as_mut() {
                        c.marcado = !c.marcado;
                    }
                }
                _ => self.saliendo = true,
            }
        }
        // La ventana C muestra el último cálculo en su capa 1 (solo marca si cambió).
        let color = if self.ultimo_resultado > 0 { 0x00FF00 | ((self.ultimo_resultado & 0xFF) << 16) } else { 0x440000 };
        self.escritorio.llenar_capa(ID_VENTANA_CALCULO, 1, color);
    }

    /// Marca para rearmar la zona que ocupa la ventana `id`.
    fn marcar_zona(&mut self, id: u8) {
        if let Some(o) = self.escritorio.buscar(id) {
            let r = self.comp.area(&con(o, &self.escritorio));
            self.danio.marcar(r);
        }
    }

    /// La ventana del plano vuelve a la pantalla (también si la placa no tiene un plano libre).
    pub fn bajar_plano(&mut self) {
        if let Some(id) = self.plano.take() {
            self.comp.poner_en_plano(id, false);
            self.marcar_zona(id);
            self.marcar_ventana(self.barra);
        }
    }

    /// La placa no dio (o no pudo mostrar) el plano: la ventana vuelve a la pantalla y el
    /// motivo queda en la barra.
    pub fn fallo_plano(&mut self, motivo: &'static str) {
        self.bajar_plano();
        self.falla_plano = Some(motivo);
        self.marcar_ventana(self.barra);
    }

    /// La ventana que va en un plano y dónde se ve, si hay una.
    pub fn plano(&self) -> Option<(u8, Rect)> {
        let id = self.plano?;
        let o = self.escritorio.buscar(id)?;
        Some((id, self.comp.area(&con(o, &self.escritorio))))
    }

    /// ¿Hay que volver a aplanar la ventana del plano? (sus capas cambiaron).
    pub fn plano_sucio(&mut self) -> bool {
        self.plano.is_some_and(|id| self.comp.tomar_plano_sucio(id))
    }

    /// Aplana la ventana del plano en `s` (el buffer del plano). Devuelve dónde va.
    pub fn aplanar_plano(&self, s: &Surface) -> Option<Rect> {
        let o = self.escritorio.buscar(self.plano?)?;
        self.comp.aplanar(&con(o, &self.escritorio), s)
    }

    /// Cambios → flags → daño.
    fn recolectar_danio(&mut self) {
        // Los objetos convierten sus bits `sucio` en flags del bus...
        self.escritorio.publicar_cambios(&self.bus_capas);
        // ...y el dibujo los consume: cada uno marca su zona vieja y nueva.
        while let Some(ev) = self.bus_capas.recibir() {
            let Some(flag) = ev.registro() else { continue };
            if !flag.es_cambio_capa() {
                continue;
            }
            let (id, capa) = (flag.entidad(), flag.matriz());
            let bi = id.wrapping_sub(ID_BOTON_BASE) as usize;
            if bi < NBOT && capa >= 1 {
                // Los botones del panel son parte de la ventana.
                self.capa_actual[bi] = capa - 1;
                if let Some(r) = self.win.panel.botones[bi].as_ref().map(|b| rect_sprite(b.rect())) {
                    self.marcar_ventana(r);
                }
            } else {
                // Widget del escritorio: el compositor decide (transformación =
                // solo armar la zona; otra matriz = redibujar esa capa).
                let (comp, esc, danio) = (&mut self.comp, &self.escritorio, &mut self.danio);
                comp.aviso(id, capa, |i| esc.buscar(i).map(|o| con(o, esc)), |r| danio.marcar(r));
            }
        }
        {
            let paleta = if self.usar_claro { &self.tema_claro.paleta } else { &self.tema_oscuro.paleta };
            let (comp, esc, danio) = (&mut self.comp, &self.escritorio, &mut self.danio);
            if comp.atender_pendientes(self.t, paleta, |i| esc.buscar(i).map(|o| con(o, esc)), |r| danio.marcar(r)).is_err() {
                self.sin_lugar = true;
            }
            self.t = self.t.wrapping_add(1);
        }
        // Si el bus perdió flags no sabemos qué cambió: se rehace todo.
        if self.bus_capas.perdidos() != self.perdidos_vistos {
            self.perdidos_vistos = self.bus_capas.perdidos();
            self.rasterizar_widgets();
            self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        }
        // Lo que no viaja por flags se compara por firma.
        let f = self.calc_firma_panel();
        if f != self.firma_panel {
            self.firma_panel = f;
            self.marcar_ventana(self.win.rect().outset(MARGEN_PANEL));
        }
        let f = self.calc_firma_vista();
        if f != self.firma_vista {
            self.firma_vista = f;
            self.marcar_ventana(self.vista);
        }
        let cursor = (self.mx, self.my, self.arrastrando || self.ventana_arrastrando);
        if cursor != self.cursor_prev {
            self.danio.marcar(rect_cursor(self.cursor_prev.0, self.cursor_prev.1));
            self.danio.marcar(rect_cursor(cursor.0, cursor.1));
            self.cursor_prev = cursor;
        }
        if self.usar_claro != self.claro_prev {
            self.claro_prev = self.usar_claro;
            self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        }
        // Barra: si cambió lo que muestra, o si igual se dibuja (Skip/Rast).
        let f = self.calc_firma_barra();
        if f != self.firma_barra || self.danio.hay_cambios() {
            self.firma_barra = f;
            self.marcar_ventana(self.barra);
        }
    }

    /// Estado visible del panel (sin los botones: esos van por flags).
    fn calc_firma_panel(&self) -> u64 {
        let mut vals = [0i32; 24];
        let mut n = 0;
        for c in self.win.panel.checkboxes.iter().flatten() {
            vals[n] = c.marcado as i32 | (c.hover as i32) << 1 | (c.focus as i32) << 2;
            n += 1;
        }
        for sl in self.win.panel.sliders.iter().flatten() {
            vals[n] = sl.valor as i32;
            vals[n + 1] = sl.hover as i32 | (sl.focus as i32) << 1;
            n += 2;
        }
        firma(&vals[..n])
    }

    fn calc_firma_vista(&self) -> u64 {
        let mut vals = [0i32; 5 + 2 * MAX_PTS];
        vals[0] = self.off_x;
        vals[1] = self.off_y;
        vals[2] = self.paso_malla();
        vals[3] = self.malla_visible() as i32;
        vals[4] = self.n_pts as i32;
        for (i, p) in self.pts[..self.n_pts].iter().enumerate() {
            vals[5 + 2 * i] = p.0;
            vals[6 + 2 * i] = p.1;
        }
        firma(&vals[..5 + 2 * self.n_pts])
    }

    fn calc_firma_barra(&self) -> u64 {
        let ult = if self.n_pts > 0 { self.pts[self.n_pts - 1] } else { (0, 0) };
        firma(&[
            self.mx, self.my, self.paso_malla(), self.off_x, self.off_y, self.n_pts as i32,
            ult.0, ult.1, self.ultimo_resultado as i32, self.ventanas_visibles() as i32,
        ])
    }

    fn ventanas_visibles(&self) -> usize {
        self.escritorio.objetos.iter().filter(|o| o.tiene(CON_MARCO) && o.tiene(VISIBLE)).count()
    }

    /// Transforma una ventana del escritorio (demos y capturas): escala y rota
    /// alrededor de su centro. `false` si el id no existe.
    pub fn transformar_ventana(&mut self, id: u8, escala: Q64, angulo: Q64) -> bool {
        match self.escritorio.buscar_mut(id) {
            Some(v) => {
                if escala != Q64::CERO {
                    v.escalar(escala);
                }
                if angulo != Q64::CERO {
                    v.rotar(angulo);
                }
                true
            }
            None => false,
        }
    }

    /// Activa una ventana del escritorio (demos y capturas).
    pub fn activar_ventana(&mut self, id: u8) {
        self.escritorio.activar(Some(id));
    }

    /// Cache de sprites: cada (botón × estado) se rasteriza UNA vez por tema.
    pub fn calibrar(&mut self, pantalla: &Surface) {
        // Las capas usan el formato de color de la pantalla.
        if self.comp.fijar_formato(pantalla).is_err() {
            self.sin_lugar = true;
        }
        // Se trabaja en la capa de la ventana; después se redibuja entera.
        let s = &self.comp.ventana();
        let tema = if self.usar_claro { &self.tema_claro } else { &self.tema_oscuro };
        // (a) Frame limpio SIN botones ni cursor: el parche capturado es solo el
        //     fondo estático del panel alrededor de cada botón.
        s.clear(tema.fondo_app);
        self.win.draw(s, tema);
        for bi in 0..NBOT {
            let Some(b) = self.win.panel.botones[bi].as_ref() else { continue };
            let r = b.rect();
            if let Some(parche) = s.sub(rect_sprite(r)) {
                for ei in 0..ESTADOS {
                    self.sprite(bi, ei).copiar_de(&parche);
                }
            }
            // (b) Rasterizar cada estado: estilo + texto, como Button::draw.
            for ei in 0..ESTADOS {
                let base = ei % 3; // 0=NORMAL 1=HOVER 2=PRESIONADO
                let estado = estado_de(base == 2, base == 1, ei >= 3);
                let sp = self.sprite(bi, ei);
                sp.pintar_estilo(Rect::new(8, 8, r.w, r.h), tema.corner_radius, &tema.boton, estado);
                let wt = ancho_texto(b.obj.nombre) as i32;
                let ht = alto_texto() as i32;
                dibujar_texto(&sp, 8 + (r.w as i32 - wt) / 2, 8 + (r.h as i32 - ht) / 2, b.obj.nombre, tema.texto);
            }
        }
        self.calibrado_para = self.usar_claro as u8;
        // Tema nuevo: la ventana entera y todas las capas de los widgets.
        self.marcar_ventana(Rect::new(0, 0, self.w, self.h));
        self.rasterizar_widgets();
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    /// La escena completa desde cero: la ventana dibujada de nuevo, los
    /// widgets encima con sus capas y el cursor (referencia de las pruebas y
    /// de las capturas; el frame normal copia la capa de la ventana).
    pub fn escena(&self, s: &Surface) {
        self.dibujar_ventana(s);
        self.comp.poner_widgets(s, s.bounds(), en_orden(&self.escritorio));
        dibujar_cursor(s, self.mx, self.my, self.color_cursor());
    }

    /// La ventana (la capa de abajo): todo lo que no flota. Se llama con el
    /// recorte puesto en la zona que cambió.
    fn dibujar_ventana(&self, s: &Surface) {
        let tema = self.tema();
        // Fondo: borra lo que hubiera en la zona.
        s.clear(tema.fondo_app);
        self.dibujar_vista(s, tema);
        // Ventana showroom con acabado por capas.
        self.win.draw(s, tema);
        // Botones: blit del sprite de la capa que indicó el último flag.
        for bi in 0..NBOT {
            if let Some(b) = self.win.panel.botones[bi].as_ref() {
                let r = rect_sprite(b.rect());
                s.blit(r.x, r.y, &self.sprite(bi, self.capa_actual[bi] as usize));
            }
        }
        self.dibujar_barra(s, tema);
    }

    /// Vista cartesiana: malla cada `paso` px, ejes por el origen y el boceto.
    fn dibujar_vista(&self, s: &Surface, tema: &Theme) {
        let v = self.vista;
        if v.intersect(&s.bounds()).is_none() {
            return;
        }
        s.fill_rounded_rect(v, tema.corner_radius, tema.fondo_panel);
        s.stroke_rounded_rect(v, tema.corner_radius, 1, tema.borde);
        let sc = s.con_recorte(v.inset(2));
        let interior = sc.bounds();
        if interior.is_empty() {
            return;
        }
        let paso = self.paso_malla();
        let (ox, oy) = self.origen();
        if self.malla_visible() {
            let c = mezcla(tema.borde, tema.fondo_panel, 140);
            // Primera línea visible: el múltiplo de `paso` (desde el origen) más a la izquierda.
            let mut x = ox - (ox - interior.x).div_euclid(paso) * paso;
            while (x as i64) < interior.right() {
                sc.fill_rect(Rect::new(x, interior.y, 1, interior.h), c);
                x += paso;
            }
            let mut y = oy - (oy - interior.y).div_euclid(paso) * paso;
            while (y as i64) < interior.bottom() {
                sc.fill_rect(Rect::new(interior.x, y, interior.w, 1), c);
                y += paso;
            }
        }
        // Ejes.
        let eje = mezcla(tema.focus, tema.fondo_panel, 200);
        sc.fill_rect(Rect::new(ox, interior.y, 1, interior.h), eje);
        sc.fill_rect(Rect::new(interior.x, oy, interior.w, 1), eje);
        // Boceto: los puntos unidos en orden.
        let a_pantalla = |p: (i32, i32)| (ox + p.0 * paso / UNI, oy + p.1 * paso / UNI);
        for i in 1..self.n_pts {
            let (x0, y0) = a_pantalla(self.pts[i - 1]);
            let (x1, y1) = a_pantalla(self.pts[i]);
            sc.draw_line(x0, y0, x1, y1, tema.texto);
        }
        for p in &self.pts[..self.n_pts] {
            let (x, y) = a_pantalla(*p);
            sc.fill_circle(x, y, 4, tema.focus);
        }
    }

    fn dibujar_barra(&self, s: &Surface, tema: &Theme) {
        let barra = self.barra;
        if barra.intersect(&s.bounds()).is_none() {
            return;
        }
        s.fill_rounded_rect(barra, 6, tema.fondo_panel);
        s.stroke_rounded_rect(barra, 6, 1, tema.borde);
        // Todo el texto queda dentro de la barra (lo que no entra, se corta).
        let s = &s.con_recorte(barra.inset(2));
        let ytxt = barra.y + (barra.h as i32 - alto_texto() as i32) / 2;
        let campo = |x: &mut i32, nombre: &str| {
            dibujar_texto(s, *x, ytxt, nombre, tema.texto);
            *x += ancho_texto(nombre) as i32 + 6;
        };
        let mut x = barra.x + 12;
        campo(&mut x, "Mouse:");
        x = txt_num(s, x, ytxt, self.mx, tema.focus) + 4;
        x = txt_num(s, x, ytxt, self.my, tema.focus) + 14;
        campo(&mut x, "Paso:");
        x = txt_num(s, x, ytxt, self.paso_malla(), tema.focus) + 14;
        campo(&mut x, "Pan:");
        x = txt_num(s, x, ytxt, self.off_x, tema.focus) + 4;
        x = txt_num(s, x, ytxt, self.off_y, tema.focus) + 14;
        campo(&mut x, "Pts:");
        x = txt_num(s, x, ytxt, self.n_pts as i32, tema.focus) + 14;
        if self.n_pts > 0 {
            let (ux, uy) = self.pts[self.n_pts - 1];
            x = txt_num(s, x, ytxt, ux / UNI, tema.texto) + 3;
            x = txt_num(s, x, ytxt, uy / UNI, tema.texto) + 14;
        }
        campo(&mut x, "Rast:");
        x = txt_num(s, x, ytxt, self.rast_mostrado as i32, tema.focus) + 14;
        // Capas de widgets dibujadas: mover o rotar una ventana no las aumenta.
        campo(&mut x, if self.sin_lugar { "Capas (sin lugar!):" } else { "Capas:" });
        x = txt_num(s, x, ytxt, self.capas_mostrado as i32, tema.focus) + 14;
        campo(&mut x, "Esc:");
        x = txt_num(s, x, ytxt, self.ultimo_resultado as i32, tema.focus) + 14;
        campo(&mut x, "Win:");
        x = txt_num(s, x, ytxt, self.ventanas_visibles() as i32, tema.focus) + 14;
        // Frames dormidos desde el último dibujo (descanso por flag).
        campo(&mut x, "Skip:");
        x = txt_num(s, x, ytxt, self.skips_mostrado as i32, tema.focus) + 14;
        // P: la ventana activa en un plano de la placa (se ve igual; la mueve la placa).
        campo(&mut x, "Plano:");
        let (texto, color) = match (self.plano, self.falla_plano) {
            (Some(_), _) => ("sí (la mueve la placa)", tema.focus),
            (None, Some(m)) => (m, Rgb::new(240, 110, 90)),
            (None, None) => ("no (P)", tema.texto),
        };
        dibujar_texto(s, x, ytxt, texto, color);

        let ayuda = "ESC: salir";
        let xa = barra.right() as i32 - ancho_texto(ayuda) as i32 - 4;
        dibujar_texto(s, xa, ytxt, ayuda, tema.texto);
    }
}

/// Los objetos del escritorio en orden de dibujo: inactivos y el activo encima
/// (los de cómputo no se componen: su byte de activación no tiene control).
fn en_orden<'e, 'a>(esc: &'e Escritorio<'a>) -> impl Iterator<Item = ConContenido<'e, 'a>> + 'e {
    esc.objetos.iter().filter(|o| !o.tiene(ACTIVO)).chain(esc.objetos.iter().filter(|o| o.tiene(ACTIVO))).map(move |o| con(o, esc))
}

/// Apertura de los dispositivos de entrada, compartida por los binarios.
pub mod entrada {
    use input::Input;
    use kernel as k;
    use motor::Point2D;

    /// Dispositivos evdev a probar (event0..event31: teclados USB, ratones
    /// inalámbricos y touchpads suelen estar más allá del 7).
    pub const MAX_ENTRADAS: usize = 32;

    /// Abre todos los /dev/input/eventN que se dejen abrir, acotados a la
    /// pantalla `w`×`h` y con el cursor en `cursor`.
    pub fn abrir(w: u32, h: u32, cursor: Point2D) -> [Option<Input>; MAX_ENTRADAS] {
        let mut ins: [Option<Input>; MAX_ENTRADAS] = [const { None }; MAX_ENTRADAS];
        let mut ruta = *b"/dev/input/event00\0";
        for (i, slot) in ins.iter_mut().enumerate() {
            // "/dev/input/eventN\0" con N de uno o dos dígitos.
            let n = if i < 10 {
                ruta[16] = b'0' + i as u8;
                ruta[17] = 0;
                18
            } else {
                ruta[16] = b'0' + (i / 10) as u8;
                ruta[17] = b'0' + (i % 10) as u8;
                ruta[18] = 0;
                19
            };
            if let Ok(mut inp) = Input::open(&ruta[..n]) {
                inp.fijar_limites(w, h);
                inp.fijar_posicion(cursor);
                *slot = Some(inp);
            }
        }
        ins
    }

    /// ¿Se abrió al menos un dispositivo?
    pub fn alguna(ins: &[Option<Input>]) -> bool {
        ins.iter().any(|i| i.is_some())
    }

    /// Epoll sobre los dispositivos abiertos: el proceso DUERME hasta que
    /// llegue entrada real (o venza el timeout) — sin sondeo, el kernel
    /// despierta al proceso. Sistema dedicado: la única fuente de
    /// despertares es la propia app.
    pub struct Esperador {
        ep: i32,
    }

    impl Esperador {
        /// Crea el epoll y registra todos los dispositivos abiertos.
        pub fn nuevo(ins: &[Option<Input>; MAX_ENTRADAS]) -> Result<Self, k::Errno> {
            let ep = k::epoll_crear()?;
            let mut registrados = 0usize;
            for (i, slot) in ins.iter().enumerate() {
                if let Some(inp) = slot {
                    if k::epoll_agregar(ep, inp.fd(), i as u64).is_ok() {
                        registrados += 1;
                    }
                }
            }
            if registrados == 0 {
                let _ = k::close(ep);
                return Err(k::Errno(22)); // EINVAL: no hay nada que esperar
            }
            Ok(Self { ep })
        }

        /// Duerme hasta que haya entrada o venza `timeout_ms`. Devuelve si
        /// hay entrada lista: los eventos se leen después con `leer_evento`.
        pub fn esperar(&self, timeout_ms: i32) -> bool {
            let mut evs = [k::EpollEvento::nuevo(); 8];
            matches!(k::epoll_esperar(self.ep, &mut evs, timeout_ms), Ok(n) if n > 0)
        }
    }

    /// Mensaje para cuando no se pudo abrir ninguno.
    pub const AYUDA_PERMISOS: &str = "no se pudo abrir ningún /dev/input/event*.\n  \
        Agregá tu usuario al grupo 'input' (sudo usermod -aG input $USER) y volvé a \
        iniciar sesión, o ejecutá con sudo.";
}

#[cfg(test)]
mod tests;
