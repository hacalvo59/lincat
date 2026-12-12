//! El dibujo de las letras en pantalla (las letras son del módulo `fuente`): bordes
//! suavizados, posicionamiento subpíxel y una caché de letras ya dibujadas.

use core::sync::atomic::{AtomicBool, Ordering};
use fuente::{avance, glifo, trazar, Fuente, Trazado, CAJA, SUB};
use rustgraph_render::{cobertura16, isqrt64, Rgb, Surface};

// ──────────────────────────────────────────────────────────────────────────────
// Caché de glifos: registro fijo de 256 casillas (sin alloc)
// ──────────────────────────────────────────────────────────────────────────────

const CASILLAS: usize = 256;
const MASCARA_LADO: usize = 48;
/// Fases subpíxel por píxel (posicionamiento horizontal a 1/4 px).
const FASES: i64 = 4;

/// Una casilla del caché: cobertura 0–255 del glifo ya rasterizado.
struct Casilla {
    clave: u64,
    ox: i16,
    oy: i16,
    w: u8,
    h: u8,
    mascara: [u8; MASCARA_LADO * MASCARA_LADO],
}

struct Cache {
    casillas: [Casilla; CASILLAS],
}

const CASILLA_VACIA: Casilla = Casilla { clave: u64::MAX, ox: 0, oy: 0, w: 0, h: 0, mascara: [0; MASCARA_LADO * MASCARA_LADO] };

static mut CACHE: Cache = Cache { casillas: [CASILLA_VACIA; CASILLAS] };
/// Cerrojo del caché: si otro hilo lo está usando, se dibuja sin caché.
static CACHE_OCUPADO: AtomicBool = AtomicBool::new(false);

fn clave(c: char, alto: u32, semi: u16, fase: i64) -> u64 {
    (c as u64) | ((alto as u64 & 0xff) << 21) | ((semi as u64) << 29) | ((fase as u64) << 45)
}

fn indice(k: u64) -> usize {
    let h = k.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h >> 56) as usize % CASILLAS
}

/// Dibuja `texto` con la esquina superior izquierda de la caja de línea en `(x, y)`.
pub fn dibujar(s: &Surface, x: i32, y: i32, texto: &str, f: &Fuente, color: Rgb) {
    if f.alto == 0 { return; }
    let alto = f.alto as i64;
    let semi = f.semi as i64;
    let k = CAJA * SUB;
    let mut t = Trazado::vacio();
    let con_cache = CACHE_OCUPADO.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok();
    // Pluma en subunidades desde `x`.
    let mut pluma: i64 = 0;
    for c in texto.chars() {
        let gl = glifo(c);
        // Monoespaciada: el glifo se centra en su celda.
        let centrado = if f.mono > 0 { (f.mono as i64 - gl.base.0 as i64) * SUB / 20 } else { 0 };
        if !gl.base.1.is_empty() {
            // Píxel entero + fase subpíxel de la pluma.
            let pluma = pluma + centrado;
            let q = (pluma * alto * FASES).div_euclid(k);
            let px = q.div_euclid(FASES) as i32;
            let fase = q.rem_euclid(FASES);
            let pluma_fase = fase * k / (FASES * alto);
            let mut hecho = false;
            if con_cache {
                // SAFETY: solo se accede con `CACHE_OCUPADO` tomado (exclusión mutua).
                let cache = unsafe { &mut *(&raw mut CACHE) };
                let kc = clave(c, f.alto, f.semi, fase);
                let cas = &mut cache.casillas[indice(kc)];
                if cas.clave != kc {
                    trazar(&gl, &mut t);
                    hecho = !rasterizar_en_casilla(&t, pluma_fase, alto, semi, cas, kc);
                    if hecho { dibujar_trazado(s, x + px, y, &t, pluma_fase, alto, semi, color); }
                }
                if !hecho {
                    for yy in 0..cas.h as i32 {
                        for xx in 0..cas.w as i32 {
                            let a = cas.mascara[yy as usize * MASCARA_LADO + xx as usize];
                            if a > 0 {
                                s.blend_pixel(x + px + cas.ox as i32 + xx, y + cas.oy as i32 + yy, color, a);
                            }
                        }
                    }
                    hecho = true;
                }
            }
            if !hecho {
                trazar(&gl, &mut t);
                dibujar_trazado(s, x + px, y, &t, pluma_fase, alto, semi, color);
            }
        }
        pluma += avance(c, f);
    }
    if con_cache { CACHE_OCUPADO.store(false, Ordering::Release); }
}

/// Rasteriza en la casilla. Devuelve `false` si el glifo no entra (se dibuja directo).
fn rasterizar_en_casilla(t: &Trazado, pluma: i64, alto: i64, semi: i64, cas: &mut Casilla, kc: u64) -> bool {
    let Some((px0, px1, py0, py1)) = caja_px(t, pluma, alto, semi) else {
        cas.clave = kc; cas.w = 0; cas.h = 0;
        return true;
    };
    let (w, h) = ((px1 - px0) as usize, (py1 - py0) as usize);
    if w > MASCARA_LADO || h > MASCARA_LADO { return false; }
    cas.mascara[..].fill(0);
    cas.clave = kc;
    cas.ox = px0 as i16;
    cas.oy = py0 as i16;
    cas.w = w as u8;
    cas.h = h as u8;
    recorrer(t, pluma, alto, semi, |px, py, a| {
        cas.mascara[(py - py0) as usize * MASCARA_LADO + (px - px0) as usize] = a;
    });
    true
}

/// Rasteriza un glifo directo sobre la superficie.
#[allow(clippy::too_many_arguments)]
fn dibujar_trazado(s: &Surface, x: i32, y: i32, t: &Trazado, pluma: i64, alto: i64, semi: i64, color: Rgb) {
    recorrer(t, pluma, alto, semi, |px, py, a| s.blend_pixel(x + px as i32, y + py as i32, color, a));
}

/// Caja del glifo en píxeles (x0, x1, y0, y1), relativa al origen del texto.
fn caja_px(t: &Trazado, pluma: i64, alto: i64, semi: i64) -> Option<(i64, i64, i64, i64)> {
    if t.caja.0 > t.caja.2 { return None; }
    let k = CAJA * SUB;
    let margen = semi + SUB;
    Some((
        ((pluma + t.caja.0 as i64 - margen) * alto).div_euclid(k),
        ((pluma + t.caja.2 as i64 + margen) * alto).div_euclid(k) + 1,
        ((t.caja.1 as i64 - margen) * alto).div_euclid(k),
        ((t.caja.3 as i64 + margen) * alto).div_euclid(k) + 1,
    ))
}

/// Calcula la cobertura de cada píxel del glifo y se la pasa a `pintar(px, py, a)`.
fn recorrer(t: &Trazado, pluma: i64, alto: i64, semi: i64, mut pintar: impl FnMut(i64, i64, u8)) {
    let Some((px0, px1, py0, py1)) = caja_px(t, pluma, alto, semi) else { return };
    let k = CAJA * SUB; // subunidades por caja de línea
    // Umbral de distancia fuera del cual el píxel no se toca.
    let lejos = semi + k / alto + 1;
    let lejos2 = lejos * lejos;
    for py in py0..py1 {
        // Centro del píxel en subunidades.
        let uy = ((2 * py + 1) * k) / (2 * alto);
        for px in px0..px1 {
            let ux = ((2 * px + 1) * k) / (2 * alto) - pluma;
            let mut d2min = i64::MAX;
            for &(ax, ay, bx, by) in &t.seg[..t.n_seg] {
                let d2 = dist2_segmento(ux, uy, ax as i64, ay as i64, bx as i64, by as i64);
                if d2 < d2min { d2min = d2; }
            }
            // Distancia firmada al borde del trazo, en subunidades.
            let mut du = if d2min < lejos2 { isqrt64(d2min as u64) as i64 - semi } else { lejos };
            for &(cx, cy, r) in &t.puntos[..t.n_puntos] {
                let ex = ux - cx as i64;
                let ey = uy - cy as i64;
                let dd = isqrt64((ex * ex + ey * ey) as u64) as i64 - (r as i64).max(semi);
                if dd < du { du = dd; }
            }
            if du >= lejos { continue; }
            // subunidades → 1/16 px
            let d16 = (du * alto * 16 / k).clamp(-1024, 1024) as i32;
            let a = cobertura16(d16);
            if a > 0 { pintar(px, py, a); }
        }
    }
}

fn dist2_segmento(px: i64, py: i64, ax: i64, ay: i64, bx: i64, by: i64) -> i64 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len2 = vx * vx + vy * vy;
    let (qx, qy) = if len2 == 0 {
        (ax, ay)
    } else {
        let t = (wx * vx + wy * vy).clamp(0, len2);
        (ax + vx * t / len2, ay + vy * t / len2)
    };
    let ex = px - qx;
    let ey = py - qy;
    ex * ex + ey * ey
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use fuente::{ancho, Fuente};
    use std::vec;

    #[test]
    fn dibuja_con_bordes_suaves_y_sin_salirse() {
        let (w, h) = (200u32, 30u32);
        let mut buf = vec![0u32; (w * h) as usize];
        let s = unsafe { Surface::new(buf.as_mut_ptr(), w, h, w, 16, 8, 0) };
        dibujar(&s, 2, 2, "Áñgulo 45° ±0,1", &Fuente::NORMAL, Rgb::new(255, 255, 255));
        let pintados = buf.iter().filter(|&&p| p != 0).count();
        let medios = buf.iter().filter(|&&p| { let v = p & 0xff; v > 0 && v < 255 }).count();
        assert!(pintados > 200);
        assert!(medios > 50);
        assert!(ancho("Áñgulo 45° ±0,1", &Fuente::NORMAL) < w - 4);
    }

    #[test]
    fn el_cache_da_los_mismos_pixeles() {
        let (w, h) = (300u32, 30u32);
        let texto = "Corte Ø6 — placa 2750×1830 ñandú";
        let mut a = vec![0u32; (w * h) as usize];
        let mut b = vec![0u32; (w * h) as usize];
        let sa = unsafe { Surface::new(a.as_mut_ptr(), w, h, w, 16, 8, 0) };
        let sb = unsafe { Surface::new(b.as_mut_ptr(), w, h, w, 16, 8, 0) };
        dibujar(&sa, 3, 4, texto, &Fuente::NORMAL, Rgb::new(255, 255, 255)); // llena el caché
        dibujar(&sb, 3, 4, texto, &Fuente::NORMAL, Rgb::new(255, 255, 255)); // lee del caché
        assert_eq!(a, b);
        // Y coincide con el dibujo sin caché.
        let mut c = vec![0u32; (w * h) as usize];
        let sc = unsafe { Surface::new(c.as_mut_ptr(), w, h, w, 16, 8, 0) };
        CACHE_OCUPADO.store(true, Ordering::SeqCst);
        dibujar(&sc, 3, 4, texto, &Fuente::NORMAL, Rgb::new(255, 255, 255));
        CACHE_OCUPADO.store(false, Ordering::SeqCst);
        assert_eq!(a, c);
    }
}
