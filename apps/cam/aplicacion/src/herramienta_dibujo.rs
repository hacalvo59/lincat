//! El dibujo de una herramienta con sus cotas, para la ventana de herramientas: la silueta
//! girada que da su perfil, de pie con la punta abajo, como vidrio (se ve el fondo a través):
//! el filo del color de su recubrimiento, el cuerpo y el vástago de metal, el rodamiento más
//! oscuro; las estrías de la hélice sobre el filo, el portaherramientas como una sombra encima,
//! las plaquitas en la punta y las cotas (Ø de corte, largo de corte, largo total, Ø del vástago,
//! la punta y el porta).
//!
//! Todo sale de la ficha y de su perfil: no hay dibujos guardados. La escala se elige para que
//! la herramienta entera (y el porta, si lo tiene) entre en el marco con lugar para las cotas.

use cam_biblioteca::biblioteca::Ficha;
use cam_biblioteca::herramienta::{TipoHerramienta, TipoPunta};
use cam_biblioteca::perfil::{Parte, Perfil, SentidoHelice};
use core::fmt::Write;
use crate::config::TextoFijo;
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_render::{LineStyle, Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Los puntos de la silueta, como mucho (12 tramos de hasta 8 rectas cada uno, y la punta).
const MAX_PUNTOS: usize = 1 + cam_biblioteca::perfil::MAX_TRAMOS * 8;
/// Opacidad del vidrio (0 = no se ve, 255 = macizo).
const VIDRIO: u8 = 190;
/// El lugar que se deja a cada lado y arriba y abajo para las cotas.
const MARGEN_X: i32 = 74;
const MARGEN_ARRIBA: i32 = 40;
const MARGEN_ABAJO: i32 = 46;

/// El color de un RGB empaquetado.
const fn rgb(c: u32) -> Rgb {
    Rgb::new((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const METAL: u32 = 0xB8_BC_C2;
const RODAMIENTO: u32 = 0x5A_5F_66;

/// Un número de mm corto: «6», «12,7», «0,5».
fn mm(v: Q64) -> TextoFijo<24> {
    let mut b = [0u8; 48];
    let t = v.escribir_corto(2, &mut b);
    let mut s = TextoFijo::vacio();
    for c in t.chars() {
        let _ = s.write_char(if c == '.' { ',' } else { c });
    }
    s
}

/// Dónde cae cada cosa: la escala (px por mm), el eje y la altura de la punta en la pantalla.
#[derive(Copy, Clone)]
struct Escala {
    px_mm: Q64,
    eje: i32,
    punta: i32,
}

impl Escala {
    fn x(&self, r: Q64) -> i32 {
        (r * self.px_mm).redondear() as i32
    }
    fn y(&self, z: Q64) -> i32 {
        self.punta - (z * self.px_mm).redondear() as i32
    }
}

/// La parte del perfil a la altura `z` (la de más arriba en un escalón).
fn parte_a(p: &Perfil, z: Q64) -> Parte {
    let mut parte = p.tramos().first().map_or(Parte::Filo, |t| t.parte);
    for (z0, _, t) in p.con_inicio() {
        if z >= z0 {
            parte = t.parte;
        }
    }
    parte
}

/// Dibuja la herramienta de la ficha `f` (con su perfil `perfil`) dentro de `marco`.
pub fn dibujar(s: &Surface, p: &Paleta, marco: Rect, f: &Ficha, perfil: &Perfil) {
    if marco.w < 2 * MARGEN_X as u32 + 40 || marco.h < (MARGEN_ARRIBA + MARGEN_ABAJO) as u32 + 40 {
        return;
    }
    s.fill_rounded_rect(marco, 8, p.vista);
    let s = &s.con_recorte(marco);
    let largo = perfil.largo();
    if largo <= Q64::CERO {
        return;
    }
    // Lo que tiene que entrar: la herramienta y el porta.
    let mut puntos = [(Q64::CERO, Q64::CERO, Parte::Filo); MAX_PUNTOS];
    let mut n = 0;
    perfil.puntos(8, |z, r, parte| {
        if n < MAX_PUNTOS {
            puntos[n] = (z, r, parte);
            n += 1;
        }
    });
    let puntos = &puntos[..n];
    let mut radio = puntos.iter().fold(Q64::CERO, |a, q| a.max(q.1));
    let mut alto = largo;
    if let Some(po) = f.porta {
        radio = radio.max(po.diametro.mul(Q64::MEDIO));
        alto = alto.max(po.voladizo + po.largo);
    }
    if radio <= Q64::CERO {
        return;
    }
    let ancho_util = Q64::de_entero((marco.w as i32 - 2 * MARGEN_X) as i64);
    let alto_util = Q64::de_entero((marco.h as i32 - MARGEN_ARRIBA - MARGEN_ABAJO) as i64);
    let px_mm = match (ancho_util.dividir(radio * Q64::de_entero(2)), alto_util.dividir(alto)) {
        (Some(a), Some(b)) => a.min(b),
        _ => return,
    };
    let alto_px = (alto * px_mm).redondear() as i32;
    let e = Escala { px_mm, eje: marco.centro().x, punta: marco.y + MARGEN_ARRIBA + (marco.h as i32 - MARGEN_ARRIBA - MARGEN_ABAJO + alto_px) / 2 };

    // El porta, detrás: una sombra a lo alto de donde toma la herramienta.
    if let Some(po) = f.porta {
        let (rx, y0, y1) = (e.x(po.diametro.mul(Q64::MEDIO)), e.y(po.voladizo + po.largo), e.y(po.voladizo));
        let r = Rect::new(e.eje - rx, y0, (2 * rx).max(1) as u32, (y1 - y0).max(1) as u32);
        s.velar(r, p.texto_tenue, 50);
        s.stroke_rect(r, 1, mezclar(p.texto_tenue, p.vista, 160));
    }

    // El cuerpo, fila por fila: cada fila es un cilindro visto de costado (luz a la izquierda).
    let filo = rgb(f.recubrimiento.color());
    let (y_arriba, y_abajo) = (e.y(largo), e.punta);
    for y in y_arriba..=y_abajo {
        let z = Q64::de_entero((e.punta - y) as i64).dividir(px_mm).unwrap_or(Q64::CERO);
        let Some(r) = perfil.radio_a(z) else { continue };
        let rx = e.x(r);
        if rx <= 0 {
            continue;
        }
        let base = match parte_a(perfil, z) {
            Parte::Filo => filo,
            Parte::Cuerpo | Parte::Vastago => rgb(METAL),
            Parte::Rodamiento => rgb(RODAMIENTO),
        };
        for x in -rx..=rx {
            // t de −1 a 1 a lo ancho; la luz cae a un tercio de la izquierda.
            let t = (x * 256) / rx.max(1);
            let d = (t + 85).abs().min(256);
            let luz = (256 - d) as u32;
            let c = if t > 128 { mezclar(Rgb::new(0, 0, 0), base, ((t - 128) / 2) as u8) } else { mezclar(Rgb::new(255, 255, 255), base, (luz * 110 / 256) as u8) };
            s.blend_pixel(e.eje + x, y, c, VIDRIO);
        }
    }

    // Las estrías de la hélice sobre el filo (y la de compresión, cruzada abajo).
    if f.herramienta.tipo != TipoHerramienta::Sierra {
        dibujar_estrias(s, perfil, f, &e, filo);
    }

    // El contorno, a los dos lados, y el eje.
    let borde = mezclar(p.texto, p.vista, 200);
    for par in puntos.windows(2) {
        let ((z0, r0, _), (z1, r1, _)) = (par[0], par[1]);
        for lado in [-1, 1] {
            let a = ((e.eje + lado * e.x(r0)) * 16, e.y(z0) * 16);
            let b = ((e.eje + lado * e.x(r1)) * 16, e.y(z1) * 16);
            s.trazo(a, b, 20, borde, 230);
        }
    }
    // El fondo de la punta (plana) y la tapa de arriba.
    if let Some(&(_, r0, _)) = puntos.first() {
        s.trazo(((e.eje - e.x(r0)) * 16, e.punta * 16), ((e.eje + e.x(r0)) * 16, e.punta * 16), 20, borde, 230);
    }
    if let Some(&(z, r, _)) = puntos.last() {
        s.trazo(((e.eje - e.x(r)) * 16, e.y(z) * 16), ((e.eje + e.x(r)) * 16, e.y(z) * 16), 20, borde, 230);
    }
    let eje_c = mezclar(p.acento, p.vista, 150);
    s.draw_line_styled(e.eje, e.y(alto) - 14, e.eje, e.punta + 14, LineStyle::Dashed { dash: 6, gap: 4 }, eje_c);

    // Las plaquitas: a los dos lados de la punta.
    if let Some(pl) = f.plaquitas {
        let r = e.x(f.herramienta.radio());
        let lado = (e.x(f.herramienta.longitud_corte).clamp(4, 14)) as u32;
        let c = rgb(0xC9_A2_27);
        for sx in [-1, 1] {
            let x = e.eje + sx * r - if sx > 0 { lado as i32 } else { 0 };
            let q = Rect::new(x, e.punta - lado as i32, lado, lado);
            match pl.forma {
                cam_biblioteca::perfil::FormaPlaquita::Redonda => s.fill_circle(q.centro().x, q.centro().y, lado / 2, c),
                _ => s.fill_rect(q, c),
            }
        }
    }

    cotas(s, p, f, perfil, &e, largo, radio);
}

/// Las estrías: rectas inclinadas con el ángulo de la hélice, repartidas según los filos.
fn dibujar_estrias(s: &Surface, perfil: &Perfil, f: &Ficha, e: &Escala, filo: Rgb) {
    let lc = perfil.largo_filo();
    if lc <= Q64::CERO {
        return;
    }
    let (sentido, angulo) = match f.helice {
        Some(h) => (h.sentido, h.angulo),
        None => (SentidoHelice::Arriba, Q64::de_entero(30)),
    };
    let r = f.herramienta.radio();
    let rx = e.x(r).max(1);
    // Cuánto corre la estría en x por cada px de alto.
    let tan = if sentido == SentidoHelice::Recta {
        Q64::CERO
    } else {
        let a = angulo.mul_div(Q64::PI, Q64::de_entero(180));
        a.sin().dividir(a.cos()).unwrap_or(Q64::CERO)
    };
    let oscuro = mezclar(Rgb::new(0, 0, 0), filo, 120);
    let estrias = f.corte.filos.clamp(1, 8) as i32;
    let paso = (2 * rx) / estrias.max(1);
    let (y0, y1) = (e.y(lc), e.punta);
    for k in 0..estrias {
        let x_base = -rx + paso / 2 + k * paso;
        let mut anterior: Option<(i32, i32)> = None;
        for y in (y0..=y1).step_by(2) {
            let z = Q64::de_entero((e.punta - y) as i64).dividir(e.px_mm).unwrap_or(Q64::CERO);
            let Some(rz) = perfil.radio_a(z) else { anterior = None; continue };
            let rzx = e.x(rz);
            // Compresión: abajo al revés (las dos mitades se encuentran a un tercio del filo).
            let signo = match sentido {
                SentidoHelice::Abajo => -1,
                SentidoHelice::Compresion if (e.punta - y) * 3 < (y1 - y0) => -1,
                _ => 1,
            };
            let corrido = (Q64::de_entero((e.punta - y) as i64) * tan).redondear() as i32 * signo;
            // La estría da la vuelta: se ve de un lado a otro y vuelve a aparecer.
            let ancho = 2 * rzx.max(1);
            let x = ((x_base + rx + corrido).rem_euclid(2 * rx) - rx) * rzx / rx;
            if x.abs() >= rzx || ancho <= 2 {
                anterior = None;
                continue;
            }
            if let Some((xa, ya)) = anterior {
                if (xa - x).abs() < rzx {
                    s.trazo(((e.eje + xa) * 16, ya * 16), ((e.eje + x) * 16, y * 16), 18, oscuro, 120);
                }
            }
            anterior = Some((x, y));
        }
    }
}

/// Una cota horizontal entre `x0` y `x1` a la altura `y`, con su texto abajo (o arriba).
fn cota_h(s: &Surface, c: Rgb, x0: i32, x1: i32, y: i32, texto: &str, arriba: bool) {
    s.draw_line(x0, y, x1, y, c);
    for x in [x0, x1] {
        s.draw_line(x, y - 4, x, y + 4, c);
    }
    let w = ancho_texto_con(texto, &Fuente::PEQUENA) as i32;
    let ty = if arriba { y - Fuente::PEQUENA.alto as i32 - 4 } else { y + 5 };
    dibujar_texto_con(s, (x0 + x1) / 2 - w / 2, ty, texto, &Fuente::PEQUENA, c);
}

/// Una cota vertical entre `y0` y `y1` en `x`, con su texto al lado (a la izquierda o derecha).
fn cota_v(s: &Surface, c: Rgb, x: i32, y0: i32, y1: i32, texto: &str, izquierda: bool) {
    s.draw_line(x, y0, x, y1, c);
    for y in [y0, y1] {
        s.draw_line(x - 4, y, x + 4, y, c);
    }
    let w = ancho_texto_con(texto, &Fuente::PEQUENA) as i32;
    let tx = if izquierda { x - w - 6 } else { x + 6 };
    dibujar_texto_con(s, tx, (y0 + y1) / 2 - Fuente::PEQUENA.alto as i32 / 2, texto, &Fuente::PEQUENA, c);
}

fn cotas(s: &Surface, p: &Paleta, f: &Ficha, perfil: &Perfil, e: &Escala, largo: Q64, radio: Q64) {
    let c = p.texto_tenue;
    let h = &f.herramienta;
    let afuera = e.x(radio);
    // Ø de corte, abajo de la punta.
    let rc = e.x(h.radio());
    let mut t: TextoFijo<40> = TextoFijo::vacio();
    let _ = write!(t, "Ø {}", mm(h.diametro).como_str());
    cota_h(s, c, e.eje - rc, e.eje + rc, e.punta + 14, t.como_str(), false);
    // Largo de corte, a la derecha.
    let lc = perfil.largo_filo();
    let mut t: TextoFijo<40> = TextoFijo::vacio();
    let _ = write!(t, "{}", mm(lc).como_str());
    cota_v(s, c, e.eje + afuera + 14, e.y(lc), e.punta, t.como_str(), false);
    // Largo total, a la izquierda (si hay más que el filo).
    if largo > lc {
        let mut t: TextoFijo<40> = TextoFijo::vacio();
        let _ = write!(t, "{}", mm(largo).como_str());
        cota_v(s, c, e.eje - afuera - 14, e.y(largo), e.punta, t.como_str(), true);
        // Ø del vástago, arriba.
        let rv = perfil.radio_a(largo).unwrap_or(Q64::CERO);
        if rv > Q64::CERO {
            let mut t: TextoFijo<40> = TextoFijo::vacio();
            let _ = write!(t, "Ø {}", mm(rv * Q64::de_entero(2)).como_str());
            cota_h(s, c, e.eje - e.x(rv), e.eje + e.x(rv), e.y(largo) - 10, t.como_str(), true);
        }
    }
    // La punta.
    let mut t: TextoFijo<40> = TextoFijo::vacio();
    match h.tipo_punta {
        TipoPunta::Esferica { radio } => {
            let _ = write!(t, "R {}", mm(radio).como_str());
        }
        TipoPunta::Pasante { angulo, .. } => {
            let _ = write!(t, "{}°", mm(angulo).como_str());
        }
        TipoPunta::Plana => {}
    }
    if !t.esta_vacio() && f.perfil_escrito.is_none() {
        dibujar_texto_con(s, e.eje + rc + 8, e.punta - Fuente::PEQUENA.alto as i32 - 2, t.como_str(), &Fuente::PEQUENA, p.acento);
    }
    // El porta.
    if let Some(po) = f.porta {
        let mut t: TextoFijo<40> = TextoFijo::vacio();
        let _ = write!(t, "porta Ø {}", mm(po.diametro).como_str());
        let y = e.y(po.voladizo + po.largo) - Fuente::PEQUENA.alto as i32 - 4;
        let w = ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32;
        dibujar_texto_con(s, e.eje - w / 2, y, t.como_str(), &Fuente::PEQUENA, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cam_biblioteca::biblioteca::Biblioteca;
    extern crate std;

    const MARCO: Rect = Rect::new(20, 10, 360, 460);

    fn pintar(f: &Ficha, perfil: &Perfil) -> std::vec::Vec<u32> {
        let (w, h) = (400u32, 480u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        dibujar(&s, &Paleta::oscura(), MARCO, f, perfil);
        px
    }

    /// Cada herramienta se dibuja distinta, dentro de su marco, y con color de vidrio.
    #[test]
    fn cada_herramienta_tiene_su_dibujo() {
        let b = Biblioteca::de_fabrica();
        let mut vistos = std::vec::Vec::new();
        for f in b.iter() {
            let px = pintar(f, &b.perfil_de(f));
            // Nada afuera del marco.
            for (i, &c) in px.iter().enumerate() {
                let (x, y) = ((i % 400) as i32, (i / 400) as i32);
                let adentro = x >= MARCO.x && x < MARCO.right() as i32 && y >= MARCO.y && y < MARCO.bottom() as i32;
                assert!(adentro || c == 0, "T{}: pinta afuera en ({x}, {y})", f.numero_t);
            }
            assert!(!vistos.contains(&px), "T{} se dibuja igual que otra", f.numero_t);
            vistos.push(px);
        }
        // Con cuerpo, porta, hélice y recubrimiento: cambia el dibujo.
        let t = b"[T1]\nnombre = F8\ndiametro = 8\nlargo_corte = 20\nlargo_total = 60\nvastago = 6\nhelice = compresion 30\nrecubrimiento = tin\nporta.diametro = 25\nporta.largo = 30\nporta.voladizo = 40\nplaquitas = 2 redonda 45\n";
        let b2 = Biblioteca::leer(t).unwrap();
        let f = b2.buscar(1).unwrap();
        let px = pintar(f, &b2.perfil_de(f));
        assert!(!vistos.contains(&px));
        // El dorado del recubrimiento se ve en el filo.
        let dorado = px.iter().filter(|&&c| {
            let (r, g, b) = ((c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
            r > g && g > b && r > 120 && b < 90
        });
        assert!(dorado.count() > 200, "el filo dorado");
        if let Ok(dir) = std::env::var("CAPTURAS") {
            let (w, h) = (400u32, 480u32);
            let mut px = px;
            // SAFETY: el buffer mide w × h.
            let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
            rustgraph_png::guardar_surface_png(&std::format!("{dir}/herramienta_dibujo.png"), &s).ok();
        }
    }

    /// Un marco chico no dibuja nada (no hay lugar para las cotas).
    #[test]
    fn sin_lugar_no_dibuja() {
        let b = Biblioteca::de_fabrica();
        let f = b.buscar(1).unwrap();
        let (w, h) = (100u32, 100u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        dibujar(&s, &Paleta::oscura(), Rect::new(0, 0, 100, 100), f, &b.perfil_de(f));
        assert!(px.iter().all(|&c| c == 0));
    }
}
