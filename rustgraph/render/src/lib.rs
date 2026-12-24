//! rustgraph-render: superficie de píxeles y primitivas por software.
//! Sin libc, sin alloc, sin floats. Es la única pieza que escribe píxeles.
//!
//! Una `Surface` es una *vista* (puntero + dimensiones + zancada). `sub()` crea
//! vistas disjuntas del mismo buffer: cada hilo pinta su tesela sin tocar a los demás.
#![no_std]

use core::sync::atomic::{AtomicUsize, Ordering};
use motor::Rect;

pub mod arco;
pub mod borde;
pub mod danio;
pub use arco::{Arco, Rumbo};
pub use borde::Borde;
pub use danio::{Danio, DanioDoble, MAX_DANIO};

// ── KPI del modelo nuevo (ObjetoUniversal) ─────────────────────────────────────
// El motor rasteriza un estilo UNA VEZ por (forma × estado × tema) a un sprite;
// después solo hay `blit`. Este contador mide cuántas veces se rasterizó desde
// el arranque: el demo lo muestra como "Rast/frame" para ver el salto 11 → 0.
static RASTERIZACIONES: AtomicUsize = AtomicUsize::new(0);

/// Total de rasterizaciones de estilos desde el arranque (KPI del cache de sprites).
pub fn rasterizaciones_totales() -> usize {
    RASTERIZACIONES.load(Ordering::Relaxed)
}

/// Reinicia el contador, para medir rasterizaciones de un solo frame.
pub fn reiniciar_rasterizaciones() {
    RASTERIZACIONES.store(0, Ordering::Relaxed);
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct Surface {
    ptr: *mut u32,
    width: u32,
    height: u32,
    stride_px: u32,
    r_off: u32,
    g_off: u32,
    b_off: u32,
    /// Recorte activo, en las MISMAS coordenadas que la vista (el origen no se
    /// mueve). Toda primitiva pinta solo dentro de él. Por defecto, la vista entera.
    clip: Rect,
    /// El corrimiento del origen (ver `trasladada`): lo que se dibuja en (x, y) cae en el
    /// píxel (x − ox, y − oy) de la memoria. Cero en una vista recién hecha.
    ox: i32,
    oy: i32,
}

// SAFETY: la Surface es solo una vista; quien reparte teselas disjuntas entre hilos
// es responsable de que no se solapen (ver `sub`).
unsafe impl Send for Surface {}

// ═══════════════════════════════════════════════════════════════════════════════
// ESTILOS DE LÍNEA PARA CAD/CNC
// ═══════════════════════════════════════════════════════════════════════════════

/// Estilos de línea para dibujo técnico.
#[derive(Copy, Clone, Debug)]
pub enum LineStyle {
    /// Línea continua.
    Solid,
    /// Línea punteada: `dash` píxeles dibujados, `gap` en blanco.
    Dashed { dash: u16, gap: u16 },
    /// Línea guion-punto: `dash` dibujados, `gap` salto, 1 punto, `gap` salto.
    DashDot { dash: u16, dot_gap: u16 },
    /// Línea de centro: `long` largo, `gap`, `short` corto, `gap`.
    Center { long: u16, short: u16, gap: u16 },
}

impl Surface {
    /// # Safety
    /// `ptr` debe apuntar a memoria válida para lectura/escritura de al menos
    /// `stride_px * height` u32 (con `stride_px >= width`) durante toda la vida de la vista.
    pub const unsafe fn new(
        ptr: *mut u32,
        width: u32,
        height: u32,
        stride_px: u32,
        r_off: u32,
        g_off: u32,
        b_off: u32,
    ) -> Self {
        Self { ptr, width, height, stride_px, r_off, g_off, b_off, clip: Rect::new(0, 0, width, height), ox: 0, oy: 0 }
    }

    /// Otra superficie (otro buffer) con el MISMO formato de color que esta:
    /// para capas fuera de pantalla que después se copian con `blit`.
    ///
    /// # Safety
    /// Las mismas condiciones que `new` para `ptr`, `width`, `height` y `stride_px`.
    pub const unsafe fn mismo_formato(&self, ptr: *mut u32, width: u32, height: u32, stride_px: u32) -> Surface {
        Surface { ptr, width, height, stride_px, r_off: self.r_off, g_off: self.g_off, b_off: self.b_off, clip: Rect::new(0, 0, width, height), ox: 0, oy: 0 }
    }

    /// La misma memoria, con el origen corrido: lo que se dibuja en (x, y) cae donde esta vista
    /// dibujaría (x + dx, y + dy). Para dibujar en su propia capa algo que sabe dónde va en la
    /// pantalla (un widget del catálogo, con su lugar): la capa empieza en su esquina. El
    /// recorte se corre con el origen; no se pinta nada fuera de la memoria.
    pub const fn trasladada(&self, dx: i32, dy: i32) -> Surface {
        let clip = Rect::new(self.clip.x - dx, self.clip.y - dy, self.clip.w, self.clip.h);
        Surface { clip, ox: self.ox - dx, oy: self.oy - dy, ..*self }
    }

    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub const fn stride_px(&self) -> u32 {
        self.stride_px
    }

    /// Vista de bytes crudos del buffer (4 por píxel, fila por fila,
    /// `stride_px * height * 4` en total). Solo lectura, para volcar el
    /// frame a archivo e inspeccionarlo fuera de la máquina.
    pub fn bytes(&self) -> &[u8] {
        unsafe {
            core::slice::from_raw_parts(
                self.ptr as *const u8,
                (self.stride_px as usize) * (self.height as usize) * 4,
            )
        }
    }

    /// Puntero al primer píxel del buffer (fila 0, columna 0). Cada fila tiene
    /// `stride_px` u32; los primeros `width` de cada fila son válidos.
    pub const fn puntero(&self) -> *mut u32 {
        self.ptr
    }
    /// Zona pintable: la vista entera, o el recorte activo (ver `con_recorte`).
    pub const fn bounds(&self) -> Rect {
        self.clip
    }

    /// Misma vista (mismo origen y coordenadas) pero que solo pinta dentro de `r`.
    /// Base del repintado parcial: se redibuja la escena entera con el recorte
    /// puesto en la zona dañada, y todo lo de afuera queda intacto.
    pub fn con_recorte(&self, r: Rect) -> Surface {
        let clip = r.intersect(&self.clip).unwrap_or(Rect::new(0, 0, 0, 0));
        Surface { clip, ..*self }
    }

    /// Escribe un píxel ya empaquetado, solo si cae dentro del recorte.
    #[inline]
    fn poner(&self, x: i32, y: i32, px: u32) {
        if self.dentro(x, y) {
            self.row(y as u32, x as u32, 1)[0] = px;
        }
    }

    /// ¿(x, y) cae dentro del recorte?
    #[inline]
    const fn dentro(&self, x: i32, y: i32) -> bool {
        (x as i64) >= self.clip.x as i64
            && (x as i64) < self.clip.right()
            && (y as i64) >= self.clip.y as i64
            && (y as i64) < self.clip.bottom()
    }

    #[inline]
    pub const fn pack(&self, c: Rgb) -> u32 {
        ((c.r as u32) << self.r_off) | ((c.g as u32) << self.g_off) | ((c.b as u32) << self.b_off)
    }

    /// Una fila, en las coordenadas de lo que se dibuja (con el origen corrido).
    #[inline]
    fn row(&self, y: u32, x: u32, len: u32) -> &mut [u32] {
        self.fila_de_memoria((y as i32 - self.oy) as u32, (x as i32 - self.ox) as u32, len)
    }

    /// Una fila, en las coordenadas de la memoria (sin el corrimiento).
    #[inline]
    fn fila_de_memoria(&self, y: u32, x: u32, len: u32) -> &mut [u32] {
        debug_assert!(y < self.height && x as u64 + len as u64 <= self.width as u64);
        // SAFETY: invariante de `new` + comprobaciones de los llamantes (siempre recortado).
        unsafe {
            let p = self.ptr.add(y as usize * self.stride_px as usize + x as usize);
            core::slice::from_raw_parts_mut(p, len as usize)
        }
    }

    /// Vista de la región `r` (recortada a los límites). `None` si queda vacía.
    pub fn sub(&self, r: Rect) -> Option<Surface> {
        let r = r.intersect(&self.bounds())?;
        let (x, y) = (r.x - self.ox, r.y - self.oy);
        // SAFETY: r está dentro del recorte, que está dentro de la memoria: el offset cae adentro.
        let ptr = unsafe { self.ptr.add(y as usize * self.stride_px as usize + x as usize) };
        Some(Surface { ptr, width: r.w, height: r.h, clip: Rect::new(0, 0, r.w, r.h), ox: 0, oy: 0, ..*self })
    }

    /// Pinta toda la zona pintable (respeta el recorte).
    pub fn clear(&self, c: Rgb) {
        self.fill_rect(self.clip, c);
    }

    pub fn fill_rect(&self, r: Rect, c: Rgb) {
        let Some(r) = r.intersect(&self.bounds()) else { return };
        let px = self.pack(c);
        // Con signo: con el origen corrido, lo recortado puede empezar en negativo.
        for y in r.y..r.y + r.h as i32 {
            self.row(y as u32, r.x as u32, r.w).fill(px);
        }
    }

    /// Un velo: mezcla `c` con opacidad `alfa` sobre todo el rectángulo (para oscurecer lo que
    /// queda detrás de un diálogo sin taparlo).
    pub fn velar(&self, r: Rect, c: Rgb, alfa: u8) {
        let Some(r) = r.intersect(&self.bounds()) else { return };
        for y in r.y..r.y + r.h as i32 {
            self.velar_fila(y, r.x, r.x + r.w as i32, c, alfa);
        }
    }

    /// Un velo con las esquinas redondeadas: cada píxel se mezcla una sola vez, así la opacidad
    /// es pareja en todo el rectángulo (también en las esquinas).
    pub fn velar_redondeado(&self, r: Rect, radio: u32, c: Rgb, alfa: u8) {
        let radio = radio.min(r.w / 2).min(r.h / 2) as i32;
        let (arriba, abajo) = (r.y + radio, r.y + r.h as i32 - radio - 1);
        let r2 = (radio as i64) * (radio as i64);
        for y in r.y..r.y + r.h as i32 {
            // En las filas de las esquinas se entra lo que falta para llegar al círculo.
            let d = if y < arriba { arriba - y } else if y > abajo { y - abajo } else { 0 };
            let entra = if d == 0 { 0 } else { radio - isqrt64((r2 - (d as i64) * (d as i64)).max(0) as u64) as i32 };
            self.velar_fila(y, r.x + entra, r.x + r.w as i32 - entra, c, alfa);
        }
    }

    /// Un vidrio: el velo redondeado con un filo de 1 px de opacidad `alfa_filo` (el canto). Cada
    /// píxel se mezcla una sola vez: el filo y el relleno no se pisan.
    pub fn vidrio_redondeado(&self, r: Rect, radio: u32, c: Rgb, alfa: u8, alfa_filo: u8) {
        if r.w < 3 || r.h < 3 {
            self.velar_redondeado(r, radio, c, alfa_filo);
            return;
        }
        let tramo = |r: Rect, radio: i32, y: i32| -> (i32, i32) {
            let (arriba, abajo) = (r.y + radio, r.y + r.h as i32 - radio - 1);
            let d = if y < arriba { arriba - y } else if y > abajo { y - abajo } else { 0 };
            let r2 = (radio as i64) * (radio as i64);
            let entra = if d == 0 { 0 } else { radio - isqrt64((r2 - (d as i64) * (d as i64)).max(0) as u64) as i32 };
            (r.x + entra, r.x + r.w as i32 - entra)
        };
        let radio = radio.min(r.w / 2).min(r.h / 2) as i32;
        let dentro = Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2);
        let radio_dentro = (radio - 1).max(0).min(dentro.w as i32 / 2).min(dentro.h as i32 / 2);
        for y in r.y..r.y + r.h as i32 {
            let (a0, a1) = tramo(r, radio, y);
            if y == r.y || y == r.y + r.h as i32 - 1 {
                self.velar_fila(y, a0, a1, c, alfa_filo);
                continue;
            }
            let (b0, b1) = tramo(dentro, radio_dentro, y);
            let (b0, b1) = (b0.max(a0 + 1), b1.min(a1 - 1));
            self.velar_fila(y, a0, b0, c, alfa_filo);
            self.velar_fila(y, b0, b1, c, alfa);
            self.velar_fila(y, b1, a1, c, alfa_filo);
        }
    }

    /// Mezcla `c` con opacidad `alfa` en la fila `y`, de `x0` a `x1` (sin incluir), recortado.
    fn velar_fila(&self, y: i32, x0: i32, x1: i32, c: Rgb, alfa: u8) {
        let c0 = self.clip;
        let (x0, x1) = (x0.max(c0.x), (x1 as i64).min(c0.right()) as i32);
        if (y as i64) < c0.y as i64 || (y as i64) >= c0.bottom() || x0 >= x1 {
            return;
        }
        let (a, ia) = (alfa as u32, 255 - alfa as u32);
        let (cr, cg, cb) = (c.r as u32 * a, c.g as u32 * a, c.b as u32 * a);
        let (ro, go, bo) = (self.r_off, self.g_off, self.b_off);
        for d in self.row(y as u32, x0 as u32, (x1 - x0) as u32).iter_mut() {
            let m = |o: u32, cc: u32| (((cc + ((*d >> o) & 0xff) * ia) / 255) & 0xff) << o;
            *d = m(ro, cr) | m(go, cg) | m(bo, cb);
        }
    }

    /// Pone un píxel individual en (x, y), recortando si está fuera de los límites.
    pub fn set_pixel(&self, x: i32, y: i32, c: Rgb) {
        if !self.dentro(x, y) {
            return;
        }
        let px = self.pack(c);
        self.row(y as u32, x as u32, 1)[0] = px;
    }

    /// Contorno de `t` píxeles hacia dentro.
    pub fn stroke_rect(&self, r: Rect, t: u32, c: Rgb) {
        if r.is_empty() || t == 0 {
            return;
        }
        let t = t.min(r.w / 2 + 1).min(r.h / 2 + 1);
        self.fill_rect(Rect::new(r.x, r.y, r.w, t), c);
        self.fill_rect(Rect::new(r.x, (r.bottom() - t as i64) as i32, r.w, t), c);
        self.fill_rect(Rect::new(r.x, r.y, t, r.h), c);
        self.fill_rect(Rect::new((r.right() - t as i64) as i32, r.y, t, r.h), c);
    }

    /// Rectángulo con esquinas redondeadas, relleno.
    /// `radius` es el radio de las esquinas. Si es 0, se comporta como `fill_rect`.
    pub fn fill_rounded_rect(&self, r: Rect, radius: u32, c: Rgb) {
        // La forma se calcula con el rect ENTERO (no recortado): si no, las
        // esquinas aparecerían en el borde del recorte. Cada escritura se recorta.
        if r.intersect(&self.bounds()).is_none() {
            return;
        }
        if radius == 0 || r.w <= radius * 2 || r.h <= radius * 2 {
            self.fill_rect(r, c);
            return;
        }
        let px = self.pack(c);
        let r2 = (radius as i64) * (radius as i64);

        // Cuerpo central (sin esquinas)
        self.fill_rect(Rect::new(r.x + radius as i32, r.y, r.w.saturating_sub(radius * 2), r.h), c);
        // Bandas laterales
        self.fill_rect(Rect::new(r.x, r.y + radius as i32, radius, r.h.saturating_sub(radius * 2)), c);
        self.fill_rect(Rect::new((r.right() - radius as i64) as i32, r.y + radius as i32, radius, r.h.saturating_sub(radius * 2)), c);

        // Cuatro esquinas (cuartos de círculo)
        let cx_tl = r.x + radius as i32;
        let cy_tl = r.y + radius as i32;
        let cx_tr = (r.right() - radius as i64) as i32 - 1;
        let cy_tr = r.y + radius as i32;
        let cx_bl = r.x + radius as i32;
        let cy_bl = (r.bottom() - radius as i64) as i32 - 1;
        let cx_br = (r.right() - radius as i64) as i32 - 1;
        let cy_br = (r.bottom() - radius as i64) as i32 - 1;

        for dy in 0..=radius as i32 {
            for dx in 0..=radius as i32 {
                if (dx as i64) * (dx as i64) + (dy as i64) * (dy as i64) <= r2 {
                    // Top-left
                    self.poner(cx_tl - dx, cy_tl - dy, px);
                    // Top-right
                    self.poner(cx_tr + dx, cy_tr - dy, px);
                    // Bottom-left
                    self.poner(cx_bl - dx, cy_bl + dy, px);
                    // Bottom-right
                    self.poner(cx_br + dx, cy_br + dy, px);
                }
            }
        }
    }

    /// Contorno con esquinas redondeadas.
    /// `radius` = radio de las esquinas, `t` = grosor del borde.
    pub fn stroke_rounded_rect(&self, r: Rect, radius: u32, t: u32, c: Rgb) {
        if r.is_empty() || t == 0 {
            return;
        }
        let t = t.min(r.w / 2 + 1).min(r.h / 2 + 1);
        if radius == 0 || r.w <= radius * 2 || r.h <= radius * 2 {
            self.stroke_rect(r, t, c);
            return;
        }
        let px = self.pack(c);
        let r_inner = (radius as i64).saturating_sub(t as i64) as u32;
        let r2_out = (radius as i64) * (radius as i64);
        let r2_in = (r_inner as i64) * (r_inner as i64);

        // Bordes rectos (arriba, abajo, izquierda, derecha), recortados para no tocar esquinas
        self.fill_rect(Rect::new(r.x + radius as i32, r.y, r.w.saturating_sub(radius * 2), t), c);
        self.fill_rect(Rect::new(r.x + radius as i32, (r.bottom() - t as i64) as i32, r.w.saturating_sub(radius * 2), t), c);
        self.fill_rect(Rect::new(r.x, r.y + radius as i32, t, r.h.saturating_sub(radius * 2)), c);
        self.fill_rect(Rect::new((r.right() - t as i64) as i32, r.y + radius as i32, t, r.h.saturating_sub(radius * 2)), c);

        // Cuatro esquinas: solo el anillo entre r_inner y radius
        let cx_tl = r.x + radius as i32;
        let cy_tl = r.y + radius as i32;
        let cx_tr = (r.right() - radius as i64) as i32 - 1;
        let cy_tr = r.y + radius as i32;
        let cx_bl = r.x + radius as i32;
        let cy_bl = (r.bottom() - radius as i64) as i32 - 1;
        let cx_br = (r.right() - radius as i64) as i32 - 1;
        let cy_br = (r.bottom() - radius as i64) as i32 - 1;

        for dy in 0..=radius as i32 {
            for dx in 0..=radius as i32 {
                let d2 = (dx as i64) * (dx as i64) + (dy as i64) * (dy as i64);
                if d2 <= r2_out && d2 > r2_in {
                    // Top-left
                    self.poner(cx_tl - dx, cy_tl - dy, px);
                    // Top-right
                    self.poner(cx_tr + dx, cy_tr - dy, px);
                    // Bottom-left
                    self.poner(cx_bl - dx, cy_bl + dy, px);
                    // Bottom-right
                    self.poner(cx_br + dx, cy_br + dy, px);
                }
            }
        }
    }

    /// Sombra simple: rectángulo desplazado con color oscuro.
    pub fn draw_shadow(&self, r: Rect, offset: i32, color: Rgb) {
        let shadow = Rect::new(r.x + offset, r.y + offset, r.w, r.h);
        self.fill_rect(shadow, color);
    }

    /// Degradado vertical (arriba `c1`, abajo `c2`), solo enteros.
    pub fn fill_gradient_rect_v(&self, r: Rect, c1: Rgb, c2: Rgb) {
        let Some(r) = r.intersect(&self.bounds()) else { return };
        for y in r.y..r.y + r.h as i32 {
            let t = if r.h == 0 { 0 } else { ((y - r.y) as u64 * 256 / r.h as u64) as u32 };
            let inv = 256u32.saturating_sub(t);
            let rr = ((c1.r as u32 * inv + c2.r as u32 * t) / 256) as u8;
            let gg = ((c1.g as u32 * inv + c2.g as u32 * t) / 256) as u8;
            let bb = ((c1.b as u32 * inv + c2.b as u32 * t) / 256) as u8;
            let px = self.pack(Rgb::new(rr, gg, bb));
            for x in r.x..r.x + r.w as i32 {
                self.row(y as u32, x as u32, 1)[0] = px;
            }
        }
    }

    /// Círculo relleno (algoritmo de punto medio, solo enteros).
    pub fn fill_circle(&self, cx: i32, cy: i32, radius: u32, c: Rgb) {
        if radius == 0 {
            return;
        }
        let px = self.pack(c);
        let r = radius as i32;
        let mut x = r;
        let mut y = 0;
        let mut err = 0;

        while x >= y {
            for dx in -x..=x {
                for dy in -y..=y {
                    let px_x = cx + dx;
                    let px_y = cy + dy;
                    if self.dentro(px_x, px_y) {
                        self.row(px_y as u32, px_x as u32, 1)[0] = px;
                    }
                }
            }
            for dx in -y..=y {
                for dy in -x..=x {
                    let px_x = cx + dx;
                    let px_y = cy + dy;
                    if self.dentro(px_x, px_y) {
                        self.row(px_y as u32, px_x as u32, 1)[0] = px;
                    }
                }
            }

            y += 1;
            if err <= 0 {
                err += 2 * y + 1;
            }
            if err > 0 {
                x -= 1;
                err -= 2 * x + 1;
            }
        }
    }

    /// Línea de Bresenham (solo enteros, sin floats).
    pub fn draw_line(&self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb) {
        let px = self.pack(c);
        let mut x0 = x0;
        let mut y0 = y0;
        let x1 = x1;
        let y1 = y1;
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx - dy;

        loop {
            if self.dentro(x0, y0) {
                self.row(y0 as u32, x0 as u32, 1)[0] = px;
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 > -dy {
                err -= dy;
                x0 += sx;
            }
            if e2 < dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Dibuja una línea con estilo usando algoritmo de Bresenham (solo enteros).
    /// El patrón se repite a lo largo de toda la línea independientemente del ángulo.
    pub fn draw_line_styled(&self, x0: i32, y0: i32, x1: i32, y1: i32, style: LineStyle, c: Rgb) {
        let px = self.pack(c);
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = (y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx - dy;

        let mut step: u32 = 0; // contador de posición en el patrón

        loop {
            let draw = match style {
                LineStyle::Solid => true,
                LineStyle::Dashed { dash, gap } => {
                    let cycle = dash as u32 + gap as u32;
                    if cycle == 0 { true } else { (step % cycle) < dash as u32 }
                }
                LineStyle::DashDot { dash, dot_gap } => {
                    // Patrón: dash dibujados, dot_gap salto, 1 punto (dot), dot_gap salto
                    let cycle = dash as u32 + dot_gap as u32 + 1 + dot_gap as u32;
                    if cycle == 0 { true } else {
                        let pos = step % cycle;
                        if pos < dash as u32 { true }
                        else if pos == dash as u32 + dot_gap as u32 { true } // el punto (dot)
                        else { false }
                    }
                }
                LineStyle::Center { long, short, gap } => {
                    // Patrón: long dibujados, gap salto, short dibujados, gap salto
                    let cycle = long as u32 + gap as u32 + short as u32 + gap as u32;
                    if cycle == 0 { true } else {
                        let pos = step % cycle;
                        if pos < long as u32 { true }
                        else if pos < long as u32 + gap as u32 + short as u32 { true }
                        else { false }
                    }
                }
            };

            if draw {
                if self.dentro(x, y) {
                    self.row(y as u32, x as u32, 1)[0] = px;
                }
            }

            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 > -dy {
                err -= dy;
                x += sx;
            }
            if e2 < dx {
                err += dx;
                y += sy;
            }
            step = step.wrapping_add(1);
        }
    }

    /// Copia `src` (sin escalar) con su esquina en (dx, dy), recortando. `src` no debe solaparse.
    /// Devuelve `true` si al menos un píxel fue copiado.
    pub fn blit(&self, dx: i32, dy: i32, src: &Surface) -> bool {
        let dst_r = Rect::new(dx, dy, src.width, src.height);
        let Some(vis) = dst_r.intersect(&self.bounds()) else { return false };
        let off_x = (vis.x as i64 - dx as i64) as u32;
        let off_y = (vis.y as i64 - dy as i64) as u32;
        let mut copied = false;
        for j in 0..vis.h {
            let d = self.row((vis.y + j as i32) as u32, vis.x as u32, vis.w);
            let s = src.fila_de_memoria(off_y + j, off_x, vis.w);
            d.copy_from_slice(s);
            copied = true;
        }
        copied
    }

    /// Copia `src` sobre toda esta superficie. Mismas dimensiones: copia por filas.
    /// Distintas: vecino más cercano en enteros, sin divisiones por píxel.
    pub fn copiar_de(&self, src: &Surface) {
        if src.width == 0 || src.height == 0 || self.width == 0 || self.height == 0 {
            return;
        }
        if self.width == src.width && self.height == src.height {
            for y in 0..self.height {
                self.fila_de_memoria(y, 0, self.width).copy_from_slice(src.fila_de_memoria(y, 0, src.width));
            }
            return;
        }
        let (dw, dh) = (self.width, self.height);
        let (sw, sh) = (src.width, src.height);
        // sy = floor(y * sh / dh), calculado de forma incremental.
        let (qy, ry) = (sh / dh, sh % dh);
        let (qx, rx) = (sw / dw, sw % dw);
        let (mut sy, mut remy) = (0u32, 0u32);
        for y in 0..dh {
            let d = self.fila_de_memoria(y, 0, dw);
            let s = src.fila_de_memoria(sy, 0, sw);
            let (mut sx, mut remx) = (0u32, 0u32);
            for px in d.iter_mut() {
                *px = s[sx as usize];
                sx += qx;
                remx += rx;
                if remx >= dw {
                    remx -= dw;
                    sx += 1;
                }
            }
            sy += qy;
            remy += ry;
            if remy >= dh {
                remy -= dh;
                sy += 1;
            }
        }
    }

    // ══════════════════════════════════════════════════════════════════════════
    // MEZCLA POR ALFA: `out = (c·a + dst·(255−a)) / 255`
    // La Surface no guarda canal alfa; se mezcla contra lo que ya hay en el buffer.
    // ══════════════════════════════════════════════════════════════════════════

    /// Mezcla `c` con opacidad `alpha` (0–255) sobre el píxel (x, y) del framebuffer.
    /// alpha = 0 deja el destino sin cambio, 255 lo sobreescribe (píxel sólido).
    pub fn blend_pixel(&self, x: i32, y: i32, c: Rgb, alpha: u8) {
        if alpha == 0 {
            return;
        }
        if alpha == 255 {
            self.set_pixel(x, y, c);
            return;
        }
        if !self.dentro(x, y) {
            return;
        }
        let idx = (y - self.oy) as usize * self.stride_px as usize + (x - self.ox) as usize;
        // SAFETY: el buffer tiene al menos `stride_px * height` u32 y el punto está
        // dentro de los límites recién comprobados.
        unsafe {
            let p = self.ptr.add(idx);
            let dst = p.read();
            let a = alpha as u32;
            let ia = 255 - a;
            let dr = ((dst >> self.r_off) & 0xff) as u32;
            let dg = ((dst >> self.g_off) & 0xff) as u32;
            let db = ((dst >> self.b_off) & 0xff) as u32;
            let out_r = ((c.r as u32 * a + dr * ia) / 255) & 0xff;
            let out_g = ((c.g as u32 * a + dg * ia) / 255) & 0xff;
            let out_b = ((c.b as u32 * a + db * ia) / 255) & 0xff;
            let px = (out_r << self.r_off) | (out_g << self.g_off) | (out_b << self.b_off);
            p.write(px);
        }
    }

    /// Ilumina lo que ya está pintado con una luz puesta en (`x0`, `y0`): cada píxel se acerca
    /// al color `luz`, con `fuerza` (0 a 255) en el lugar de la luz, y cada vez menos hasta
    /// `alcance` píxeles, donde ya no llega.
    ///
    /// ```text
    ///  luz ●━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━▶ alcance
    ///      fuerza          la mitad                0
    /// ```
    ///
    /// La caída es suave: (1 − d²/alcance²)², sin raíces. Todo en enteros, y lo fijo se calcula
    /// una vez: por píxel, una multiplicación y un corrimiento. Para el fondo de una ventana,
    /// que se pinta una sola vez.
    pub fn iluminar(&self, x0: i32, y0: i32, luz: Rgb, fuerza: u8, alcance: u32) {
        self.iluminar_zona(self.bounds(), None, x0, y0, luz, fuerza, alcance);
    }

    /// Como [`Self::iluminar`], solo adentro del rectángulo redondeado `r` (radio `radio`),
    /// con el borde suavizado: la luz propia de un panel, que no se sale de él.
    pub fn iluminar_redondeado(&self, r: Rect, radio: u32, x0: i32, y0: i32, luz: Rgb, fuerza: u8, alcance: u32) {
        self.iluminar_zona(r, Some(radio), x0, y0, luz, fuerza, alcance);
    }

    /// La luz en `zona`; con `radio`, solo adentro de la zona con las esquinas redondeadas.
    fn iluminar_zona(&self, zona: Rect, radio: Option<u32>, x0: i32, y0: i32, luz: Rgb, fuerza: u8, alcance: u32) {
        if alcance == 0 || fuerza == 0 {
            return;
        }
        let Some(dentro) = zona.intersect(&self.bounds()) else { return };
        let alcance2 = alcance as i64 * alcance as i64;
        // 1 / alcance², en 32 bits de fracción: d² · inversa >> 32 es d² / alcance².
        let inversa = (1i64 << 32) / alcance2;
        for y in dentro.y..dentro.y + dentro.h as i32 {
            let dy = (y - y0) as i64;
            let dy2 = dy * dy;
            if dy2 >= alcance2 {
                continue;
            }
            for x in dentro.x..dentro.x + dentro.w as i32 {
                let dx = (x - x0) as i64;
                let d2 = dx * dx + dy2;
                if d2 >= alcance2 {
                    continue;
                }
                // Lo que queda de luz, de 0 a 2³²: 1 − d²/alcance².
                let queda = (1i64 << 32) - ((d2 * inversa).min(1i64 << 32));
                // Al cuadrado, para que se apague suave (sigue de 0 a 2³²), y por la fuerza: de 0
                // a 255.
                let suave = (queda >> 16) * (queda >> 16);
                let mut alfa = (suave * fuerza as i64) >> 32;
                // Con esquinas redondeadas: afuera nada; en el borde, la parte del píxel que cae
                // adentro.
                if let Some(radio) = radio {
                    let cubre = cobertura16(sdf16_round_rect(x, y, zona, radio as i32)) as i64;
                    alfa = alfa * cubre / 255;
                }
                self.blend_pixel(x, y, luz, alfa as u8);
            }
        }
    }

    /// Pinta el estilo compuesto `e` con la forma `r` de radio `radio` y máscara de estados `estado`.
    /// /// Recorre ampliando el margen por sombras y resplandores, calcula la SDF UNA VEZ
    /// por píxel y compone las capas de abajo hacia arriba (ordenadas del array).
    pub fn pintar_estilo(&self, r: Rect, radio: u32, e: &Estilo, estado: u8) {
        RASTERIZACIONES.fetch_add(1, Ordering::Relaxed);
        // Margen extra por sombra/resplandor/borde exterior
        let mut margin: u32 = 1;
        for c in e.capas.iter().flatten() {
            match c.capa {
                Capa::Sombra { blur, spread, dx, dy, .. } => {
                    let d = (dx as i32).unsigned_abs().max((dy as i32).unsigned_abs());
                    margin = margin.max(blur as u32 + d);
                    margin = margin.max((spread as i32).unsigned_abs() as u32 + blur as u32 + d);
                }
                Capa::Resplandor { blur, .. } => margin = margin.max(blur as u32),
                Capa::Borde { grosor, lado: Lado::Fuera, .. } => margin = margin.max(grosor as u32 + 1),
                Capa::Borde { grosor, lado: Lado::Centro, .. } => margin = margin.max(grosor as u32 / 2 + 1),
                _ => {}
            }
        }
        let m = margin as i32;
        let area = Rect::new(r.x - m, r.y - m, r.w + margin * 2, r.h + margin * 2)
            .intersect(&self.bounds());
        let Some(area) = area else { return };

        let cx = r.x + r.w as i32 / 2;
        let cy = r.y + r.h as i32 / 2;
        let hw = r.w as i32 / 2;
        let hh = r.h as i32 / 2;
        let radius = radio as i32;

        // ── Vía rápida del interior ──
        // Lejos de los bordes solo cuenta el ÚLTIMO relleno activo (lo de abajo queda
        // tapado y bordes/sombras no llegan). Ese núcleo se pinta por filas enteras y
        // el bucle por píxel se lo salta: el costo pasa a depender del perímetro.
        let mut ultimo_relleno: Option<Pintura> = None;
        let mut borde_max: u32 = 0;
        let mut interior_simple = true;
        for c in e.capas.iter().flatten() {
            if estado & c.cuando == 0 { continue; }
            match c.capa {
                Capa::Relleno(p) => ultimo_relleno = Some(p),
                Capa::Borde { grosor, .. } => borde_max = borde_max.max(grosor as u32),
                Capa::SombraInterior { .. } | Capa::Ruido { .. } => interior_simple = false,
                _ => {}
            }
        }
        let k = radio.min(r.w / 2).min(r.h / 2) + borde_max + 2;
        let nucleo = match (interior_simple, ultimo_relleno) {
            (true, Some(p)) if r.w > 2 * k && r.h > 2 * k => {
                let n = Rect::new(r.x + k as i32, r.y + k as i32, r.w - 2 * k, r.h - 2 * k);
                n.intersect(&self.bounds()).map(|n| (n, p))
            }
            _ => None,
        };
        if let Some((n, p)) = nucleo {
            match p {
                Pintura::Solido(c) => self.fill_rect(n, c),
                Pintura::Vertical(..) => {
                    for y in n.y..(n.y + n.h as i32) {
                        self.fill_rect(Rect::new(n.x, y, n.w, 1), color_pintura(p, r, y));
                    }
                }
            }
        }
        let (nx0, nx1, ny0, ny1) = match nucleo {
            Some((n, _)) => (n.x, n.x + n.w as i32, n.y, n.y + n.h as i32),
            None => (0, 0, 0, 0),
        };

        for y in area.y..(area.y + area.h as i32) {
            let fila_nucleo = y >= ny0 && y < ny1;
            let mut x = area.x;
            while x < area.x + area.w as i32 {
                if fila_nucleo && x == nx0 { x = nx1; continue; }
                let xa = x;
                x += 1;
                let x = xa;
                // Distancia con signo en 1/16 px (centro de píxel): bordes suavizados.
                let s16 = sdf16_round_rect(x, y, r, radius);
                // Distancia entera para sombras/resplandores (no necesitan subpíxel).
                let sdf = s16 >> 4;

                // Componer capas en orden (abajo → arriba)
                for c in e.capas.iter().flatten() {
                    if estado & c.cuando == 0 {
                        continue;
                    }
                    match c.capa {
                        Capa::Relleno(p) => {
                            let a = cobertura16(s16);
                            if a > 0 {
                                self.blend_pixel(x, y, color_pintura(p, r, y), a);
                            }
                        }
                        Capa::Borde { grosor, pintura, lado } => {
                            let g = grosor as i32;
                            // Anillo = cobertura(forma exterior) − cobertura(forma interior)
                            let (exp_out, exp_in) = match lado {
                                Lado::Dentro => (0, -g),
                                Lado::Fuera => (g, 0),
                                Lado::Centro => (g / 2, g / 2 - g),
                            };
                            let a_out = cobertura16(sdf16_round_rect(x, y, expandir(r, exp_out), (radius + exp_out).max(0)));
                            if a_out == 0 { continue; }
                            let a_in = cobertura16(sdf16_round_rect(x, y, expandir(r, exp_in), (radius + exp_in).max(0)));
                            let a = a_out.saturating_sub(a_in);
                            if a > 0 {
                                self.blend_pixel(x, y, color_pintura(pintura, r, y), a);
                            }
                        }
                        Capa::Biselado { luz, sombra } => {
                            // Línea de 1 px clara arriba, oscura abajo (estilo clásico 3D).
                            if sdf <= 0 {
                                let dy_top = sdf_round_rect(x, y, cx, cy, hw - 1, hh - 1, (radius - 1).max(0));
                                if dy_top > -1 && dy_top <= 0 {
                                    self.blend_pixel(x, y, luz, 128);
                                }
                                let dy_bot = sdf_round_rect(x, y, cx, cy, hw - 1, hh - 1, (radius - 1).max(0));
                                if dy_bot > 0 - 1 && dy_bot < 1 {
                                    self.blend_pixel(x, y, sombra, 128);
                                }
                            }
                        }
                        Capa::Sombra { dx: ddx, dy: ddy, blur, spread, color, alpha } => {
                            if alpha == 0 { continue; }
                            let hw_s = hw + spread as i32;
                            let hh_s = hh + spread as i32;
                            let sdf_s = sdf_round_rect(x, y, cx + ddx as i32, cy + ddy as i32, hw_s, hh_s, radius);
                            // Fuera de la forma (o en su borde suavizado): la sombra se difumina
                            // a ambos lados del contorno desplazado, sin escalón duro.
                            if s16 > -16 {
                                let blur_i = (blur as u32).max(1) as i32;
                                let t = (((sdf_s + blur_i / 2).max(0) * 255) / blur_i).min(255) as u32;
                                let a = lut_sombra(t);
                                let final_a = ((a as u32 * alpha as u32) / 255) as u8;
                                self.blend_pixel(x, y, color, final_a);
                            }
                        }
                        Capa::SombraInterior { dx: ddx, dy: ddy, blur, color, alpha } => {
                            if alpha == 0 { continue; }
                            if sdf < 0 {
                                // La sombra interior decrece hacia el centro
                                let blur_i = (blur as u32).max(1) as i32;
                                let t = (-sdf * 255).saturating_div(blur_i) as u32;
                                let a = lut_sombra(t);
                                let final_a = ((a as u32 * alpha as u32) / 255) as u8;
                                // Desplazada según dx/dy
                                let shift_x = x - ddx as i32;
                                let shift_y = y - ddy as i32;
                                let _ = (shift_x, shift_y);
                                self.blend_pixel(x, y, color, final_a);
                            }
                        }
                        Capa::Resplandor { blur, color, alpha } => {
                            if alpha == 0 { continue; }
                            if sdf > 0 {
                                let blur_i = (blur as u32).max(1) as i32;
                                let t = ((sdf * 255) / blur_i).min(255) as u32;
                                let a = lut_sombra(t);
                                self.blend_pixel(x, y, color, ((a as u32 * alpha as u32) / 255) as u8);
                            }
                        }
                        Capa::Ruido { alpha } => {
                            if alpha == 0 { continue; }
                            if sdf <= 0 {
                                // PRNG determinista basado en la posición
                                let mut h = (x as u32).wrapping_mul(73856093)
                                    ^ (y as u32).wrapping_mul(19349663);
                                h ^= h >> 13;
                                h = h.wrapping_mul(0xa76a747f) | 1;
                                h ^= h >> 16;
                                let d = (h & 1).wrapping_mul(2).wrapping_sub(1) as i32;
                                let c = Rgb::new(
                                    (128 + d * 2) as u8,
                                    (128 + d * 2) as u8,
                                    (128 + d * 2) as u8,
                                );
                                self.blend_pixel(x, y, c, (alpha as u32).min(16) as u8);
                            }
                        }
                    }
                }
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// RAÍZ CUADRADA ENTERA (Newton)
// ─────────────────────────────────────────────────────────────────────────────

#[inline]
fn isqrt(v: u32) -> u32 {
    if v < 2 { return v; }
    let mut lo: u32 = 1;
    let mut hi: u32 = v;
    while lo < hi {
        let mid = lo.saturating_add((hi - lo) / 2);
        if mid <= v / mid { lo = mid.saturating_add(1); } else { hi = mid; }
    }
    lo.saturating_sub(1)
}

/// Distancia con signo desde punto a rectángulo redondeado.
/// < 0 dentro, > 0 fuera, 0 en el borde.
#[inline]
pub fn sdf_round_rect(x: i32, y: i32, cx: i32, cy: i32, hw: i32, hh: i32, r: i32) -> i32 {
    let dx = (x - cx).abs() - hw + r;
    let dy = (y - cy).abs() - hh + r;
    if dx > 0 && dy > 0 {
        (isqrt((dx * dx + dy * dy) as u32) as i32) - r
    } else {
        dx.max(dy) - r
    }
}

/// Distancia con signo al rectángulo redondeado `r` (radio `radio`) en 1/16 de píxel,
/// medida desde el CENTRO del píxel (x, y). < 0 dentro. Base del suavizado de bordes.
#[inline]
pub fn sdf16_round_rect(x: i32, y: i32, r: Rect, radio: i32) -> i32 {
    let w = r.w as i64;
    let h = r.h as i64;
    let rad = (radio as i64).min(w / 2).min(h / 2).max(0) * 16;
    let dx = ((2 * x as i64 + 1) - (2 * r.x as i64 + w)).abs() * 8 - w * 8 + rad;
    let dy = ((2 * y as i64 + 1) - (2 * r.y as i64 + h)).abs() * 8 - h * 8 + rad;
    let d = if dx > 0 && dy > 0 {
        isqrt64((dx * dx + dy * dy) as u64) as i64
    } else {
        dx.max(dy)
    };
    (d - rad).clamp(i32::MIN as i64 / 2, i32::MAX as i64 / 2) as i32
}

/// Cobertura 0–255 de un píxel a partir de su distancia en 1/16 px (filtro de caja de 1 px).
#[inline]
pub const fn cobertura16(s16: i32) -> u8 {
    let c = 8 - s16;
    if c <= 0 { 0 } else if c >= 16 { 255 } else { ((c * 255) / 16) as u8 }
}

/// Raíz cuadrada entera de 64 bits: método dígito a dígito (solo
/// desplazamientos y restas, sin divisiones ni floats; 32 pasos fijos).
#[inline]
pub fn isqrt64(mut v: u64) -> u64 {
    let mut r: u64 = 0;
    let mut bit: u64 = 1 << 62;
    while bit > v { bit >>= 2; }
    while bit != 0 {
        if v >= r + bit {
            v -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

/// Agranda (d > 0) o achica (d < 0) un rect por igual en los cuatro lados.
#[inline]
const fn expandir(r: Rect, d: i32) -> Rect {
    let w = r.w as i32 + 2 * d;
    let h = r.h as i32 + 2 * d;
    Rect::new(r.x - d, r.y - d, if w > 0 { w as u32 } else { 0 }, if h > 0 { h as u32 } else { 0 })
}

/// Color de una `Pintura` en la fila `y` de la forma `r`.
#[inline]
fn color_pintura(p: Pintura, r: Rect, y: i32) -> Rgb {
    match p {
        Pintura::Solido(c) => c,
        Pintura::Vertical(c1, c2) => {
            let alto = r.h.max(1);
            let t = (y - r.y).clamp(0, alto as i32) as u32;
            let inv = 256u32 - ((t * 256) / alto);
            let mix = |a: u8, b: u8| ((a as u32 * inv + b as u32 * (256 - inv)) / 256) as u8;
            Rgb::new(mix(c1.r, c2.r), mix(c1.g, c2.g), mix(c1.b, c2.b))
        }
    }
}

/// LUT de alpha para sombra/resplandor: 0 = borde del rectángulo (mayor), 255 = fuera (ya no).
/// Curva smoothstep aproximada en enteros.
#[inline]
pub fn lut_sombra(t: u32) -> u8 {
    let t = t.min(255);
    // s = t²·(3·256 − 2t) / 65536 = smoothstep en escala 0..=256
    let s = (t * t * (3 * 256 - 2 * t)) / 65_536;
    let s = s.min(255);
    (255u32.saturating_sub(s)) as u8
}

// ─────────────────────────────────────────────────────────────────────────────
// MODELO DE CAPAS (estilo por datos, no por primitivas)
// ─────────────────────────────────────────────────────────────────────────────

/// Modo de pintura: color sólido o degradado vertical.
#[derive(Copy, Clone, Debug)]
pub enum Pintura {
    /// Color plano.
    Solido(Rgb),
    /// Arriba `Rgb.0`, abajo `Rgb.1`.
    Vertical(Rgb, Rgb),
}

/// Lado de un borde (para GROOVE / Borde).
#[derive(Copy, Clone, Debug)]
pub enum Lado {
    Dentro,
    Fuera,
    Centro,
}

/// Efectos de capa disponibles.
#[derive(Copy, Clone, Debug)]
pub enum Capa {
    /// Sombra exterior difusa: `dx,dy` desplazamiento, `blur` difuminado, `spread` expansión.
    Sombra { dx: i8, dy: i8, blur: u8, spread: i8, color: Rgb, alpha: u8 },
    /// Relleno (color o degradado).
    Relleno(Pintura),
    /// Sombra proyectada hacia el interior.
    SombraInterior { dx: i8, dy: i8, blur: u8, color: Rgb, alpha: u8 },
    /// Línea clara arriba y oscura abajo (efecto 3D clásico de 1 px).
    Biselado { luz: Rgb, sombra: Rgb },
    /// Borde con lado.
    Borde { grosor: u8, pintura: Pintura, lado: Lado },
    /// Resplandor exterior (foco/estado activo).
    Resplandor { blur: u8, color: Rgb, alpha: u8 },
    /// Ruido determinista.
    Ruido { alpha: u8 },
}

/// Máscaras de estados: combinables a nivel de bits.
pub const NORMAL: u8 = 1;
pub const HOVER: u8 = 2;
pub const PRESIONADO: u8 = 4;
pub const FOCO: u8 = 8;

/// Una capa + bitmask de cuándo se aplica.
#[derive(Copy, Clone, Debug)]
pub struct CapaEstado {
    pub capa: Capa,
    pub cuando: u8,
}

/// Capas que lleva a lo sumo un [`Estilo`].
pub const MAX_CAPAS_ESTILO: usize = 8;

/// Estilo: hasta [`MAX_CAPAS_ESTILO`] capas (sin Vec, const-construible). Cada capa con su
/// bitmask `cuando`.
#[derive(Copy, Clone, Debug)]
pub struct Estilo {
    pub capas: [Option<CapaEstado>; MAX_CAPAS_ESTILO],
}

impl Estilo {
    /// Estilo vacío (nada se dibuja).
    pub const fn vacio() -> Self {
        Self { capas: [None; MAX_CAPAS_ESTILO] }
    }

    /// Encadena una capa sobre el estilo. Consume self, retorna otro (se puede usar en una
    /// constante). Una capa de más que [`MAX_CAPAS_ESTILO`] no se tira callada: en una constante
    /// no compila y al correr se detiene con el mensaje. Para preguntar antes, [`Self::intentar_con`].
    pub const fn con(self, capa: Capa, cuando: u8) -> Self {
        match self.intentar_con(capa, cuando) {
            Some(e) => e,
            None => panic!("el estilo ya tiene 8 capas (MAX_CAPAS_ESTILO): sacar una o juntar dos"),
        }
    }

    /// Como [`Self::con`], pero `None` si ya tiene [`MAX_CAPAS_ESTILO`] capas.
    pub const fn intentar_con(mut self, capa: Capa, cuando: u8) -> Option<Self> {
        let mut i = 0;
        while i < MAX_CAPAS_ESTILO {
            if self.capas[i].is_none() {
                self.capas[i] = Some(CapaEstado { capa, cuando });
                return Some(self);
            }
            i += 1;
        }
        None
    }

    /// Recorre los índices y elimina `None` (hay que usar `Self::comprimir` después).
    pub const fn comprimir(mut self) -> Self {
        let mut n = 0;
        let mut i = 0;
        while i < MAX_CAPAS_ESTILO {
            if let Some(_) = self.capas[i] {
                let tmp = self.capas[i];
                self.capas[i] = None;
                self.capas[n] = tmp;
                n += 1;
            }
            i += 1;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;
    use std::vec::Vec;

    fn surf(buf: &mut Vec<u32>, w: u32, h: u32) -> Surface {
        unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) }
    }

    /// La luz: entera en su lugar, a la mitad del camino bastante menos, y nada desde su
    /// alcance. Siempre igual: enteros.
    #[test]
    fn la_luz_se_apaga_con_la_distancia() {
        let mut buf = vec![0u32; 200 * 100];
        let s = surf(&mut buf, 200, 100);
        s.clear(Rgb::new(0, 0, 0));
        s.iluminar(0, 0, Rgb::new(255, 255, 255), 200, 150);
        let gris = |x: usize, y: usize| buf[y * 200 + x] & 0xff;
        // En la esquina de la luz: casi toda su fuerza.
        assert!(gris(0, 0) >= 198, "{}", gris(0, 0));
        // A la mitad del alcance: (1 − 1/4)² = 0,5625 de la fuerza, unos 112.
        let medio = gris(75, 0);
        assert!((110..=114).contains(&medio), "{medio}");
        // Baja siempre al alejarse.
        assert!(gris(40, 0) > gris(80, 0));
        assert!(gris(80, 0) > gris(120, 0));
        // Desde el alcance, nada.
        assert_eq!(gris(150, 0), 0);
        assert_eq!(gris(199, 99), 0);
        // Sin fuerza o sin alcance, no toca nada.
        let antes = buf.clone();
        let s = surf(&mut buf, 200, 100);
        s.iluminar(0, 0, Rgb::new(255, 255, 255), 0, 150);
        s.iluminar(0, 0, Rgb::new(255, 255, 255), 200, 0);
        assert_eq!(buf, antes);
    }

    /// Lo dibujado en una capa chica con el origen corrido da los mismos píxeles que la misma
    /// zona dibujada en la pantalla entera (también con un recorte y una sub-vista encima).
    #[test]
    fn la_capa_con_el_origen_corrido_es_la_zona_de_la_pantalla() {
        let escena = |s: &Surface| {
            s.fill_rect(Rect::new(30, 20, 90, 50), Rgb::new(200, 100, 50));
            s.fill_rounded_rect(Rect::new(40, 30, 70, 40), 8, Rgb::new(10, 160, 90));
            s.stroke_rounded_rect(Rect::new(35, 25, 80, 45), 6, 2, Rgb::new(250, 250, 250));
            s.fill_circle(100, 60, 12, Rgb::new(90, 30, 200));
            s.draw_line(20, 90, 140, 15, Rgb::new(255, 255, 0));
            s.velar(Rect::new(50, 40, 60, 20), Rgb::new(0, 0, 0), 120);
            s.blend_pixel(70, 50, Rgb::new(255, 0, 0), 77);
            // Lo que empieza afuera, en coordenadas negativas.
            s.fill_rect(Rect::new(-10, -10, 40, 30), Rgb::new(40, 40, 200));
            s.fill_rounded_rect(Rect::new(-6, 2, 30, 20), 5, Rgb::new(120, 20, 20));
            s.fill_circle(0, 0, 9, Rgb::new(220, 220, 220));
            s.velar(Rect::new(-4, -4, 20, 20), Rgb::new(0, 0, 0), 90);
            s.draw_line(-20, 5, 30, -8, Rgb::new(0, 255, 255));
        };
        let (w, h) = (160u32, 100u32);
        let mut pantalla = vec![0u32; (w * h) as usize];
        escena(&surf(&mut pantalla, w, h));
        // La capa: la zona (32, 18, 96, 64) de la pantalla, en su propia memoria.
        let z = Rect::new(32, 18, 96, 64);
        let mut capa = vec![0u32; (z.w * z.h) as usize];
        escena(&surf(&mut capa, z.w, z.h).trasladada(-z.x, -z.y));
        for y in 0..z.h {
            for x in 0..z.w {
                let p = pantalla[((z.y as u32 + y) * w + z.x as u32 + x) as usize];
                assert_eq!(capa[(y * z.w + x) as usize], p, "({x}, {y})");
            }
        }
        // Con un recorte y una sub-vista sobre la capa corrida: solo adentro, igual.
        let mut otra = vec![0u32; (z.w * z.h) as usize];
        let corrida = surf(&mut otra, z.w, z.h).trasladada(-z.x, -z.y);
        escena(&corrida.con_recorte(Rect::new(60, 30, 40, 30)));
        let sub = corrida.sub(Rect::new(100, 50, 20, 20)).unwrap();
        sub.fill_rect(Rect::new(0, 0, 4, 4), Rgb::new(1, 2, 3));
        for y in 0..z.h {
            for x in 0..z.w {
                let (ax, ay) = (z.x + x as i32, z.y + y as i32);
                let v = otra[(y * z.w + x) as usize];
                if (100..104).contains(&ax) && (50..54).contains(&ay) {
                    assert_eq!(v, surf(&mut vec![0], 1, 1).pack(Rgb::new(1, 2, 3)));
                } else if (60..100).contains(&ax) && (30..60).contains(&ay) {
                    assert_eq!(v, pantalla[(ay as u32 * w + ax as u32) as usize]);
                } else {
                    assert_eq!(v, 0, "afuera del recorte no se pinta: ({ax}, {ay})");
                }
            }
        }
        // Lo que cae fuera de la memoria no se pinta ni rompe nada.
        let mut chica = vec![0u32; 16];
        surf(&mut chica, 4, 4).trasladada(-1000, 1000).fill_rect(Rect::new(0, 0, 3000, 3000), Rgb::new(9, 9, 9));
        surf(&mut chica, 4, 4).trasladada(-2, -2).fill_rect(Rect::new(0, 0, 3, 3), Rgb::new(9, 9, 9));
        assert_eq!(chica.iter().filter(|&&v| v != 0).count(), 1, "solo el píxel (2, 2) → (0, 0)");
        // Corrida al revés (el recorte queda en coordenadas negativas): la escena entera, igual
        // que en la pantalla corrida 7 a la derecha y 5 abajo.
        let mut corrida = vec![0u32; (w * h) as usize];
        escena(&surf(&mut corrida, w, h).trasladada(7, 5));
        for y in 5..h {
            for x in 7..w {
                assert_eq!(corrida[(y * w + x) as usize], pantalla[((y - 5) * w + x - 7) as usize], "({x}, {y})");
            }
        }
    }

    #[test]
    fn velo_redondeado_parejo_y_sin_esquinas() {
        let mut px = [0u32; 40 * 20];
        // SAFETY: el arreglo mide 40 × 20 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 40, 20, 40, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, 40, 20), Rgb::new(0, 0, 200));
        s.velar_redondeado(Rect::new(0, 0, 40, 20), 6, Rgb::new(255, 0, 0), 128);
        let esperado = (((255 * 128) / 255) << 16) | ((200 * 127) / 255);
        // Por dentro, la misma mezcla en todos lados (cada píxel una sola vez, también donde
        // se juntan las esquinas con los costados): lo de abajo se ve a través.
        for (x, y) in [(20, 10), (6, 0), (0, 6), (33, 19), (39, 13), (6, 6)] {
            assert_eq!(px[y * 40 + x], esperado, "({x}, {y})");
        }
        // Las esquinas quedan como estaban.
        for (x, y) in [(0, 0), (39, 0), (0, 19), (39, 19)] {
            assert_eq!(px[y * 40 + x], 200, "({x}, {y})");
        }
    }

    #[test]
    fn vidrio_con_filo_y_relleno_sin_pisarse() {
        let mut px = [0u32; 40 * 20];
        // SAFETY: el arreglo mide 40 × 20 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 40, 20, 40, 16, 8, 0) };
        s.vidrio_redondeado(Rect::new(0, 0, 40, 20), 6, Rgb::new(255, 0, 0), 50, 150);
        let rojo = |a: u32| (255 * a / 255) << 16;
        // El relleno, parejo; el filo, más fuerte, en los cuatro lados.
        for (x, y) in [(20, 10), (1, 10), (38, 10), (20, 1), (20, 18), (6, 6)] {
            assert_eq!(px[y * 40 + x], rojo(50), "relleno ({x}, {y})");
        }
        for (x, y) in [(20, 0), (20, 19), (0, 10), (39, 10)] {
            assert_eq!(px[y * 40 + x], rojo(150), "filo ({x}, {y})");
        }
        assert_eq!(px[0], 0, "la esquina no se toca");
    }

    #[test]
    fn isqrt64_exacta() {
        for v in (0u64..5000).chain([u32::MAX as u64, 1 << 40, (1 << 40) - 1, u64::MAX / 3]) {
            let r = isqrt64(v);
            assert!(r * r <= v && (r + 1).checked_mul(r + 1).map_or(true, |q| q > v), "v={v}");
        }
    }

    #[test]
    fn via_rapida_del_interior_igual_a_la_lenta() {
        let base = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 3, blur: 8, spread: 0, color: Rgb::new(0, 0, 0), alpha: 90 }, NORMAL)
            .con(Capa::Relleno(Pintura::Vertical(Rgb::new(200, 30, 30), Rgb::new(20, 30, 200))), NORMAL)
            .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(Rgb::new(250, 250, 0)), lado: Lado::Dentro }, NORMAL);
        // Una sombra interior de alfa 0 no pinta nada pero desactiva la vía rápida.
        let lenta = base.con(Capa::SombraInterior { dx: 0, dy: 0, blur: 1, color: Rgb::new(0, 0, 0), alpha: 0 }, NORMAL);
        for (r, radio) in [(Rect::new(10, 12, 90, 60), 12), (Rect::new(-20, 5, 80, 40), 6), (Rect::new(30, 30, 9, 9), 4)] {
            let mut a = vec![0x00101010u32; 120 * 90];
            let mut b = a.clone();
            surf(&mut a, 120, 90).pintar_estilo(r, radio, &base, NORMAL);
            surf(&mut b, 120, 90).pintar_estilo(r, radio, &lenta, NORMAL);
            assert_eq!(a, b, "difiere para {:?}", r);
        }
    }

    /// Escena de prueba con todo lo que mezcla contra el destino (sombra, alfa).
    fn escena(s: &Surface) {
        s.clear(Rgb::new(20, 22, 30));
        let e = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 4, blur: 10, spread: 0, color: Rgb::new(0, 0, 0), alpha: 160 }, NORMAL)
            .con(Capa::Relleno(Pintura::Vertical(Rgb::new(200, 30, 30), Rgb::new(20, 30, 200))), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(Rgb::new(250, 250, 0)), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(Rect::new(15, 10, 70, 50), 10, &e, NORMAL);
        s.fill_circle(90, 60, 14, Rgb::new(0, 200, 0));
        s.draw_line(0, 79, 119, 0, Rgb::new(255, 255, 255));
        s.draw_line_styled(0, 5, 119, 85, LineStyle::Dashed { dash: 4, gap: 3 }, Rgb::new(9, 9, 200));
        s.blend_pixel(60, 40, Rgb::new(255, 0, 255), 128);
        s.stroke_rounded_rect(Rect::new(5, 5, 110, 80), 8, 2, Rgb::new(100, 100, 100));
    }

    #[test]
    fn repintar_por_zonas_igual_a_repintar_todo() {
        let (w, h) = (120u32, 90u32);
        let mut entera = vec![0u32; (w * h) as usize];
        escena(&surf(&mut entera, w, h));

        // Buffer con basura, repintado SOLO por zonas recortadas que cubren todo.
        let mut zonas = vec![0x00ABCDEFu32; (w * h) as usize];
        let s = surf(&mut zonas, w, h);
        for r in [Rect::new(0, 0, 50, 37), Rect::new(50, 0, 70, 37), Rect::new(0, 37, 83, 53), Rect::new(83, 37, 37, 53)] {
            escena(&s.con_recorte(r));
        }
        assert_eq!(entera, zonas);
    }

    #[test]
    fn el_recorte_no_toca_lo_de_afuera() {
        let (w, h) = (120u32, 90u32);
        let mut b = vec![0x00ABCDEFu32; (w * h) as usize];
        let zona = Rect::new(30, 20, 40, 30);
        escena(&surf(&mut b, w, h).con_recorte(zona));
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if !zona.contains(motor::Point2D::new(x, y)) {
                    assert_eq!(b[(y as u32 * w + x as u32) as usize], 0x00ABCDEF, "({x},{y}) pintado fuera del recorte");
                }
            }
        }
    }

    #[test]
    fn rect_recortado() {
        let mut b = vec![0u32; 16];
        let s = surf(&mut b, 4, 4);
        s.fill_rect(Rect::new(-2, -2, 4, 4), Rgb::new(255, 0, 0));
        s.fill_rect(Rect::new(3, 3, 10, 10), Rgb::new(0, 0, 255));
        assert_eq!(b[0], 0xFF0000);
        assert_eq!(b[5], 0xFF0000);
        assert_eq!(b[2], 0);
        assert_eq!(b[15], 0x0000FF);
    }

    #[test]
    fn escalado_igual_que_formula_directa() {
        let mut a: Vec<u32> = (0..35).collect(); // 7x5
        let src = surf(&mut a, 7, 5);
        for (dw, dh) in [(3u32, 2u32), (7, 5), (20, 13), (1, 1), (50, 3)] {
            let mut d = vec![0u32; (dw * dh) as usize];
            let dst = surf(&mut d, dw, dh);
            dst.copiar_de(&src);
            for y in 0..dh {
                for x in 0..dw {
                    let sx = (x as u64 * 7 / dw as u64) as u32;
                    let sy = (y as u64 * 5 / dh as u64) as u32;
                    assert_eq!(d[(y * dw + x) as usize], sy * 7 + sx, "{dw}x{dh} en ({x},{y})");
                }
            }
        }
    }

    /// Base del determinismo multihilo: pintar por teselas == pintar de golpe.
    #[test]
    fn teselas_equivalen_a_pintar_entero() {
        fn escena(s: &Surface) {
            s.clear(Rgb::new(10, 20, 30));
            s.fill_rect(Rect::new(5, 5, 50, 30), Rgb::new(200, 100, 50));
            s.stroke_rect(Rect::new(2, 2, 60, 40), 2, Rgb::new(1, 2, 3));
        }
        let (w, h) = (64u32, 48u32);
        let mut entero = vec![0u32; (w * h) as usize];
        escena(&surf(&mut entero, w, h));

        let mut teselado = vec![0u32; (w * h) as usize];
        let s = surf(&mut teselado, w, h);
        for ty in 0..3 {
            for tx in 0..4 {
                let r = Rect::new((tx * 16) as i32, (ty * 16) as i32, 16, 16);
                let t = s.sub(r).unwrap();
                // Cada tesela pinta la escena trasladada a su origen local.
                let local = unsafe { Surface::new(t.ptr, t.width, t.height, t.stride_px, 16, 8, 0) };
                t.clear(Rgb::new(10, 20, 30));
                // recorte de la escena global a coordenadas locales
                local.fill_rect(Rect::new(5 - r.x, 5 - r.y, 50, 30), Rgb::new(200, 100, 50));
                local.stroke_rect(Rect::new(2 - r.x, 2 - r.y, 60, 40), 2, Rgb::new(1, 2, 3));
            }
        }
        assert_eq!(entero, teselado);
    }

    #[test]
    fn blit_recorta() {
        let mut a = vec![7u32; 4];
        let src = surf(&mut a, 2, 2);
        let mut d = vec![0u32; 9];
        let dst = surf(&mut d, 3, 3);
        dst.blit(2, 2, &src);
        dst.blit(-1, -1, &src);
        assert_eq!(d, [7, 0, 0, 0, 0, 0, 0, 0, 7]);
    }

    /// La capa base usa blit(0, 0) con src del tamaño de la pantalla: copia
    /// exacta píxel a píxel; si no intersecta, no copia nada.
    #[test]
    fn blit_mismo_tamano_copia_exacto() {
        let mut a: Vec<u32> = (0..48u32).map(|i| i * 7 + 1).collect(); // 8x6
        let src = surf(&mut a, 8, 6);
        let mut d = vec![0u32; 48];
        let dst = surf(&mut d, 8, 6);
        assert!(dst.blit(0, 0, &src));
        assert_eq!(d, a);
        assert!(!dst.blit(8, 0, &src), "fuera de rango: nada copia");
    }

    // ───── Estilo por capas (SDF + blend) ─────

    #[test]
    fn la_sdf_round_rect_da_cero_en_borde() {
        // En (5,0) y (0,5), justo en el borde del rect 10×10 radio 0.
        assert_eq!(sdf_round_rect(5, 0, 0, 0, 5, 5, 0), 0, "borde en x=5");
        assert_eq!(sdf_round_rect(0, 5, 0, 0, 5, 5, 0), 0, "borde en y=5");
        // Centro: dentro a -5 px.
        assert_eq!(sdf_round_rect(0, 0, 0, 0, 5, 5, 0), -5, "centro (−5 px del borde)");
        let inside = sdf_round_rect(2, 0, 0, 0, 5, 5, 0);
        assert!(inside < 0, "dentro ≠ 0");
        let outside = sdf_round_rect(7, 0, 0, 0, 5, 5, 0);
        assert_eq!(outside, 2, "a 2 px fuera");
    }

    #[test]
    fn la_lut_sombra_da_255_en_borde_y_0_fuera() {
        assert_eq!(lut_sombra(0), 255, "borde su máximo");
        assert_eq!(lut_sombra(255), 0, "extremo su mínimo");
        // Monotónica
        let mut prev = 255u8;
        let mut hay_degradado = false;
        for i in 0..256 {
            let a = lut_sombra(i as u32);
            if a < prev { hay_degradado = true; }
            assert!(a <= prev, "debe ser monótona (no creciente en la curva)");
            prev = a;
        }
        assert!(hay_degradado, "debe haber un degradado real");
    }

    #[test]
    fn blend_pixel_puro_255_reemplaza() {
        let mut b = vec![0u32; 4];
        let s = surf(&mut b, 2, 2);
        s.blend_pixel(0, 0, Rgb::new(200, 100, 50), 255);
        assert_eq!(b[0], 0xC86432); // 200,100,50 en packing RGB
    }

    #[test]
    fn blend_pixel_a_media_mejor_a_luz() {
        let mut b = vec![0u32; 4];
        let s = surf(&mut b, 2, 2);
        s.blend_pixel(0, 0, Rgb::new(100, 100, 100), 128);
        // Mezcla 128 (50%) de color 100 con negro: ~50.
        assert_eq!(b[0], 0x323232);
    }

    #[test]
    fn el_estilo_dice_cuando_no_entra_otra_capa() {
        let capa = Capa::Ruido { alpha: 1 };
        let mut e = Estilo::vacio();
        for _ in 0..MAX_CAPAS_ESTILO {
            e = e.intentar_con(capa, NORMAL).expect("entra");
        }
        assert!(e.intentar_con(capa, NORMAL).is_none(), "la novena no entra y lo dice");
        let r = std::panic::catch_unwind(|| e.con(capa, NORMAL));
        assert!(r.is_err(), "con() no la tira callada");
    }

    #[test]
    fn pintar_estilo_relleno_solido() {
        let mut b = vec![0u32; 25];
        let s = surf(&mut b, 5, 5);
        let e = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(Rgb::new(10, 20, 30))), NORMAL);
        s.pintar_estilo(Rect::new(0, 0, 5, 5), 0, &e, NORMAL);
        assert_eq!(b[12], 0x0A141E, "el centro debe pintarse");
        assert_eq!(b[0], 0x0A141E, "la esquina debe pintarse (radio 0)");
    }

    #[test]
    fn pintar_estilo_con_borde_dentro() {
        let mut b = vec![0u32; 25];
        let s = surf(&mut b, 5, 5);
        let e = Estilo::vacio()
            .con(Capa::Relleno(Pintura::Solido(Rgb::new(0, 0, 0))), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(Rgb::new(255, 0, 0)), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(Rect::new(0, 0, 5, 5), 0, &e, NORMAL);
        assert_eq!(b[12], 0x000000, "el centro mantiene relleno");
        assert_eq!(b[0], 0xFF0000, "la esquina es borde");
    }

    #[test]
    fn pintar_estilo_sombra_amplia() {
        let mut b = vec![0u32; 100];
        let s = surf(&mut b, 10, 10);
        let e = Estilo::vacio().con(
            Capa::Sombra { dx: 0, dy: 2, blur: 2, spread: 0, color: Rgb::new(128, 0, 0), alpha: 255 },
            NORMAL,
        );
        s.pintar_estilo(Rect::new(2, 0, 6, 2), 0, &e, NORMAL);
        // La zona debajo del rect debe tener algo de sombra difuminada
        let hay_sombra = b.iter().any(|&p| p != 0);
        assert!(hay_sombra, "debe quedar algo de sombra difuminada");
    }
}
