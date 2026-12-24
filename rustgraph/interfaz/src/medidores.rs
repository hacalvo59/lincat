//! La familia «mostrar un valor», leída del tensor: el medidor de arco, la barra de nivel, el
//! indicador y el vúmetro. Solo muestran: su valor lo pone la app y acá se pinta.
//!
//! ```text
//!   medidor          nivel       indicador         vúmetro
//!   ╭──━━━╮          ┌─┐                          ╲ │ │ │ ╱▓
//!  ╱  38  ━          │ │         ●  Marcha          ╲  ╱
//!  │  carga│         │█│                             ╲╱
//!   ╲     ╱          │█│                              ●
//!                    └─┘
//! ```
//!
//! Los ángulos van en Q64 (radianes, a favor del reloj desde la derecha); los rumbos de cada
//! dibujo se arman una vez y el bucle por píxel es de `rustgraph_render::arco`.

use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{capa, variante};
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Arco, Rgb, Rumbo, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, i64_a_dec, Fuente};

/// Dieciseisavos de píxel por píxel.
const D: i32 = 16;

/// Lo que va del rango: de 0 a 1 (el valor de ahora en su rango; afuera, en la punta).
fn fraccion(t: &TensorWidget) -> Q64 {
    let (min, max) = t.rango();
    if max.0 <= min.0 {
        return Q64::CERO;
    }
    let v = Q64(t.valor().0.clamp(min.0, max.0));
    Q64::UNO.mul_div(v - min, max - min)
}

/// `g` grados, en radianes Q64.
fn grados(g: i64) -> Q64 {
    Q64::PI.mul_div(Q64::de_entero(g), Q64::de_entero(180))
}

/// El lugar del widget, si está a la vista y tiene tamaño.
fn lugar(t: &TensorWidget) -> Option<Rect> {
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    (t.visible() && !r.is_empty()).then_some(r)
}

/// El número de ahora, en cifras (sin decimales; para otro formato, `titulo_de`).
fn cifras(t: &TensorWidget, buf: &mut [u8; 24]) -> usize {
    i64_a_dec(t.valor().piso(), buf)
}

/// El texto del medio: el de la app (`titulo_de`) o el número.
fn texto_del_medio<'b, S, const R: usize, const O: usize>(d: &Director<S, R, O>, e: u8, t: &TensorWidget, textos: &[&'b str], buf: &'b mut [u8; 24]) -> &'b str
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    if let Some(propio) = d.titulo(e, textos) {
        return propio;
    }
    let n = cifras(t, buf);
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// Un texto centrado a lo ancho en `cx`, con su caja arriba en `y`.
fn centrado(s: &Surface, cx: i32, y: i32, texto: &str, f: &Fuente, c: Rgb) {
    let w = ancho_texto_con(texto, f) as i32;
    dibujar_texto_con(s, cx - w / 2, y, texto, f, c);
}

/// El color del riel: lo apagado, por donde todavía no llegó el valor.
const fn riel(p: &Paleta) -> Rgb {
    mezclar(p.texto, p.vista, 30)
}

// ── El medidor de arco ──────────────────────────────────────────────────────

/// Dónde empieza el arco del medidor: abajo a la izquierda (135°).
pub const DESDE_MEDIDOR: i64 = 135;
/// Cuánto abarca: tres cuartos de vuelta.
pub const BARRIDO_MEDIDOR: i64 = 270;
/// El alto que queda para la etiqueta, abajo.
const ALTO_ETIQUETA: i32 = 18;

/// El medidor de arco de la entidad `e`: el arco apagado, el tramo hecho del acento (con su
/// resplandor si el Brillo está encendido), en el medio el número y abajo la etiqueta.
pub fn dibujar_medidor<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar(t) else { return };
    let (contenido, brillo) = (t.encendida(capa::CONTENIDO), t.encendida(capa::BRILLO));
    if !contenido && !brillo {
        return;
    }
    let etiqueta = d.etiqueta(e).unwrap_or("");
    let abajo = if etiqueta.is_empty() { 0 } else { ALTO_ETIQUETA };
    let lado = (r.w as i32).min(r.h as i32 - abajo);
    if lado < 16 {
        return;
    }
    let centro = ((r.x + r.w as i32 / 2) * D, (r.y + lado / 2) * D + D / 2);
    let fuera = (lado / 2 - 2) * D;
    let grueso = (lado / 12).max(4) * D;
    let dentro = fuera - grueso;
    let desde = grados(DESDE_MEDIDOR);
    let barrido = grados(BARRIDO_MEDIDOR);
    let todo = Arco {
        centro,
        dentro,
        fuera,
        desde: Rumbo::de_angulo(desde),
        hasta: Rumbo::de_angulo(desde + barrido),
        largo: true,
        puntas_redondas: true,
    };
    let f = fraccion(t);
    let hecho = barrido.mul(f);
    let tramo = Arco { hasta: Rumbo::de_angulo(desde + hecho), largo: hecho.0 > Q64::PI.0, ..todo };
    // Capa 5, Brillo: el resplandor, el mismo tramo más ancho y casi transparente, dos veces.
    // Va primero: lo de encima lo tapa donde está el arco.
    if brillo && f.0 > 0 {
        let medio = grueso / 2;
        s.arco(&Arco { dentro: dentro - medio, fuera: fuera + medio, ..tramo }, p.acento, 34);
        s.arco(&Arco { dentro: dentro - medio / 2, fuera: fuera + medio / 2, ..tramo }, p.acento, 48);
    }
    if !contenido {
        return;
    }
    // Capa 1, Contenido: el arco apagado, el tramo hecho, el número y la etiqueta.
    s.arco(&todo, riel(p), 255);
    if f.0 > 0 {
        s.arco(&tramo, p.acento, 255);
    }
    let mut buf = [0u8; 24];
    let numero = texto_del_medio(d, e, t, textos, &mut buf);
    let letra = if lado >= 110 { Fuente::TITULO } else { Fuente::NEGRITA };
    centrado(s, centro.0 / D, centro.1 / D - letra.alto as i32 / 2, numero, &letra, p.texto);
    if !etiqueta.is_empty() {
        centrado(s, centro.0 / D, r.y + r.h as i32 - ALTO_ETIQUETA + 2, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
    }
}

// ── La barra de nivel ───────────────────────────────────────────────────────

/// Las rayas de la barra de nivel: cada cuarto.
pub const RAYAS_NIVEL: i32 = 4;

/// La barra de nivel de la entidad `e`: el riel y lo lleno del acento, de abajo hacia arriba
/// (si es más ancha que alta, de izquierda a derecha), con una raya en cada cuarto.
pub fn dibujar_nivel<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar(t) else { return };
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    let parada = r.h >= r.w;
    let radio = (r.w.min(r.h) / 2).min(6);
    s.fill_rounded_rect(r, radio, riel(p));
    let f = fraccion(t);
    let largo = if parada { r.h } else { r.w };
    let lleno = Q64::de_entero(largo as i64).mul(f).piso() as u32;
    if lleno > 0 {
        let lleno = lleno.max(2 * radio);
        let parte = if parada { Rect::new(r.x, r.y + (r.h - lleno) as i32, r.w, lleno) } else { Rect::new(r.x, r.y, lleno, r.h) };
        s.fill_rounded_rect(parte, radio, p.acento);
    }
    // Las rayas: un velo del fondo, finito, en cada cuarto (no llegan a los bordes).
    for k in 1..RAYAS_NIVEL {
        let raya = if parada {
            Rect::new(r.x + 3, r.y + (r.h as i32 * k) / RAYAS_NIVEL, r.w.saturating_sub(6), 1)
        } else {
            Rect::new(r.x + (r.w as i32 * k) / RAYAS_NIVEL, r.y + 3, 1, r.h.saturating_sub(6))
        };
        s.velar(raya, p.fondo, 140);
    }
}

// ── El indicador ────────────────────────────────────────────────────────────

/// Cómo está un indicador: su valor.
pub mod luz {
    /// Apagado.
    pub const APAGADA: i64 = 0;
    /// Encendido: el acento.
    pub const ENCENDIDA: i64 = 1;
    /// En falla: el color de lo destructivo.
    pub const FALLA: i64 = 2;
}

/// Lo más grande que es la luz del indicador, de lado.
pub const LADO_INDICADOR: u32 = 22;

/// El indicador de la entidad `e`: la luz redonda (apagada, del acento o de la falla, con su
/// resplandor si el Brillo está encendido y un brillito arriba a la izquierda) y, al lado, su
/// etiqueta o el texto de la app (`titulo_de`).
pub fn dibujar_indicador<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar(t) else { return };
    let lado = r.h.min(LADO_INDICADOR) as i32;
    let radio = lado * D / 2;
    let centro = (r.x * D + radio, r.y * D + r.h as i32 * D / 2);
    let estado = t.valor().piso();
    let color = match estado {
        luz::ENCENDIDA => p.acento,
        luz::FALLA => p.destructivo,
        _ => riel(p),
    };
    if estado != luz::APAGADA && t.encendida(capa::BRILLO) {
        // Capa 5, Brillo: el resplandor, la luz del mismo color que se apaga alrededor.
        let (cx, cy) = (centro.0 / D, centro.1 / D);
        let alcance = lado as u32 * 3 / 2;
        let zona = Rect::new(cx - alcance as i32, cy - alcance as i32, 2 * alcance, 2 * alcance);
        s.con_recorte(zona).iluminar(cx, cy, color, 110, alcance);
    }
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    // Capa 1, Contenido: la luz, su brillito y lo que dice al lado.
    s.disco(centro, radio, color, 255);
    // El brillito de arriba a la izquierda: la luz parece una perilla de vidrio.
    let brillo = (centro.0 - radio / 3, centro.1 - radio / 3);
    let blanco = Rgb::new(255, 255, 255);
    s.disco(brillo, radio / 3, blanco, if estado == luz::APAGADA { 24 } else { 70 });
    // Lo que dice al lado: el texto de la app (`titulo_de`) o su etiqueta.
    if let Some(etiqueta) = d.titulo(e, textos).or(d.etiqueta(e)) {
        let f = &Fuente::NORMAL;
        dibujar_texto_con(s, r.x + lado + 8, r.y + (r.h as i32 - f.alto as i32) / 2, etiqueta, f, p.texto);
    }
}

// ── El vúmetro ──────────────────────────────────────────────────────────────

/// Dónde empieza la escala del vúmetro: arriba a la izquierda (225°).
pub const DESDE_VUMETRO: i64 = 225;
/// Cuánto abarca: un cuarto de vuelta.
pub const BARRIDO_VUMETRO: i64 = 90;
/// Las rayas de la escala (las de las puntas y el medio, más largas).
pub const RAYAS_VUMETRO: i64 = 10;
/// Desde dónde la escala es de peligro: el último cuarto (en cuartos).
pub const PELIGRO_VUMETRO: i64 = 3;

/// El vúmetro de la entidad `e`: la cara, la escala con sus rayas (el último cuarto del color
/// de lo destructivo), la aguja del acento con su eje, el número (abajo a la derecha) y la
/// etiqueta (arriba a la izquierda).
pub fn dibujar_vumetro<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar(t) else { return };
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    if t.variante(capa::CONTENIDO) == variante::DIGITAL {
        dibujar_vumetro_digital(s, p, d, e, t, r, textos);
        return;
    }
    s.fill_rounded_rect(r, 6, mezclar(p.texto, p.vista, 14));
    // La aguja cuelga de un eje abajo en el medio; su largo, lo que entra a lo ancho (a 45°) y
    // a lo alto (con lugar arriba para la etiqueta).
    let eje = (r.x + r.w as i32 / 2, r.y + r.h as i32 - 10);
    let por_ancho = (r.w as i32 / 2 - 10) * 1414 / 1000;
    let por_alto = r.h as i32 - 34;
    let largo = por_ancho.min(por_alto);
    if largo < 12 {
        return;
    }
    let centro = (eje.0 * D + D / 2, eje.1 * D + D / 2);
    let desde = grados(DESDE_VUMETRO);
    let barrido = grados(BARRIDO_VUMETRO);
    let radio = largo * D;
    // La escala: una raya fina y, en el último cuarto, gruesa y de peligro.
    let peligro = desde + barrido.mul_div(Q64::de_entero(PELIGRO_VUMETRO), Q64::de_entero(4));
    let escala = Arco {
        centro,
        dentro: radio - D,
        fuera: radio + D / 2,
        desde: Rumbo::de_angulo(desde),
        hasta: Rumbo::de_angulo(peligro),
        largo: false,
        puntas_redondas: false,
    };
    s.arco(&escala, p.texto_tenue, 255);
    let rojo = Arco { dentro: radio - 3 * D, fuera: radio + D / 2, desde: Rumbo::de_angulo(peligro), hasta: Rumbo::de_angulo(desde + barrido), ..escala };
    s.arco(&rojo, p.destructivo, 255);
    for k in 0..=RAYAS_VUMETRO {
        let rumbo = Rumbo::de_angulo(desde + barrido.mul_div(Q64::de_entero(k), Q64::de_entero(RAYAS_VUMETRO)));
        let larga = k == 0 || k == RAYAS_VUMETRO || k == RAYAS_VUMETRO / 2;
        let adentro = if larga { radio - 12 * D } else { radio - 7 * D };
        let color = if k * 4 >= PELIGRO_VUMETRO * RAYAS_VUMETRO { p.destructivo } else { p.texto_tenue };
        s.trazo(rumbo.punto(centro, adentro), rumbo.punto(centro, radio), D + D / 2, color, 255);
    }
    // El número, abajo a la derecha de la cara: la aguja no llega nunca ahí (va de 45° a la
    // izquierda a 45° a la derecha, siempre por arriba del eje).
    let mut buf = [0u8; 24];
    let numero = texto_del_medio(d, e, t, textos, &mut buf);
    let f = &Fuente::TITULO;
    let w = ancho_texto_con(numero, f) as i32;
    dibujar_texto_con(s, r.x + r.w as i32 - 10 - w, r.y + r.h as i32 - 8 - f.alto as i32, numero, f, p.texto);
    // La aguja y su eje.
    let aguja = Rumbo::de_angulo(desde + barrido.mul(fraccion(t)));
    s.trazo(centro, aguja.punto(centro, radio + 2 * D), 2 * D + D / 2, p.acento, 255);
    s.disco(centro, 5 * D, p.texto, 255);
    if let Some(etiqueta) = d.etiqueta(e) {
        dibujar_texto_con(s, r.x + 8, r.y + 5, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
    }
}

/// El verde, el amarillo y el rojo del vúmetro digital: los de un semáforo, iguales en los dos
/// temas (el rojo es el de lo destructivo de la paleta).
pub mod digital {
    use rustgraph_render::Rgb;
    /// Lo normal.
    pub const VERDE: Rgb = Rgb::new(46, 190, 90);
    /// Cerca del tope.
    pub const AMARILLO: Rgb = Rgb::new(240, 196, 40);
    /// Hasta el 60 % del rango, verde; hasta el 85 %, amarillo; después, rojo.
    pub const HASTA_VERDE: i64 = 60;
    pub const HASTA_AMARILLO: i64 = 85;
    /// El ancho de un segmento y el hueco entre dos, en píxeles.
    pub const SEGMENTO: i32 = 8;
    pub const HUECO: i32 = 3;
    /// Lo menos y lo más de segmentos.
    pub const MIN: i32 = 4;
    pub const MAX: i32 = 48;
}

/// El color del segmento `i` de `n` (contando desde 0): verde, amarillo o rojo según dónde
/// termina en el rango.
fn color_segmento(p: &Paleta, i: i32, n: i32) -> Rgb {
    let hasta = (i as i64 + 1) * 100;
    if hasta <= digital::HASTA_VERDE * n as i64 {
        digital::VERDE
    } else if hasta <= digital::HASTA_AMARILLO * n as i64 {
        digital::AMARILLO
    } else {
        p.destructivo
    }
}

/// Cuántos segmentos se encienden de `n`: lo que va del rango, redondeado.
fn encendidos(t: &TensorWidget, n: i32) -> i32 {
    ((fraccion(t).0 * n as i128 + (1i128 << 63)) >> 64) as i32
}

/// El vúmetro digital (variante [`variante::DIGITAL`]): la etiqueta arriba a la izquierda, el
/// número arriba a la derecha y debajo la fila de segmentos. Más alto que ancho, los segmentos
/// van en columna, de abajo hacia arriba, y el número abajo. Los apagados quedan del mismo
/// color, muy tenues: se ve dónde está el tope.
#[allow(clippy::too_many_arguments)]
fn dibujar_vumetro_digital<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, r: Rect, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use digital::{HUECO, MAX, MIN, SEGMENTO};
    s.fill_rounded_rect(r, 6, mezclar(p.texto, p.vista, 14));
    let mut buf = [0u8; 24];
    let numero = texto_del_medio(d, e, t, textos, &mut buf);
    let f = &Fuente::TITULO;
    let wn = ancho_texto_con(numero, f) as i32;
    let parado = r.h > r.w * 3 / 2;
    if let Some(etiqueta) = d.etiqueta(e) {
        dibujar_texto_con(s, r.x + 8, r.y + 5, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
    }
    // La zona de los segmentos y cuántos entran.
    let (zona, largo) = if parado {
        let y0 = r.y + 24;
        let y1 = r.y + r.h as i32 - 12 - f.alto as i32;
        (Rect::new(r.x + 8, y0, r.w.saturating_sub(16), (y1 - y0).max(0) as u32), y1 - y0)
    } else {
        let y0 = r.y + 12 + f.alto as i32;
        (Rect::new(r.x + 10, y0, r.w.saturating_sub(20), (r.y + r.h as i32 - 10 - y0).max(0) as u32), r.w as i32 - 20)
    };
    if parado {
        centrado(s, r.x + r.w as i32 / 2, r.y + r.h as i32 - 8 - f.alto as i32, numero, f, p.texto);
    } else {
        dibujar_texto_con(s, r.x + r.w as i32 - 10 - wn, r.y + 6, numero, f, p.texto);
    }
    let n = ((largo + HUECO) / (SEGMENTO + HUECO)).min(MAX);
    if n < MIN || zona.is_empty() {
        return;
    }
    // Los segmentos se reparten parejo: el sobrante va a los huecos de las puntas.
    let usado = n * SEGMENTO + (n - 1) * HUECO;
    let margen = (largo - usado) / 2;
    let prendidos = encendidos(t, n);
    for i in 0..n {
        let color = color_segmento(p, i, n);
        let color = if i < prendidos { color } else { mezclar(color, p.vista, 16) };
        let paso = margen + i * (SEGMENTO + HUECO);
        let seg = if parado {
            Rect::new(zona.x, zona.y + zona.h as i32 - paso - SEGMENTO, zona.w, SEGMENTO as u32)
        } else {
            Rect::new(zona.x + paso, zona.y, SEGMENTO as u32, zona.h)
        };
        s.fill_rounded_rect(seg, 2, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::dibujar_todos;
    use rustgraph_catalogo::widget;
    use rustgraph_logica::{Aplicacion, Lugar, Relaciones};
    extern crate std;
    use std::vec::Vec;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    const ANCHO: u32 = 240;
    const ALTO: u32 = 200;

    /// Un widget `w` en `l`, con el valor `v` puesto por la app (y el Brillo como lo pide
    /// `brillo`); devuelve los píxeles.
    fn pintar(w: u8, l: [i64; 4], v: i64, brillo: bool, titulo: Option<&'static str>) -> Vec<u32> {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(w, "carga", Lugar::En(l.map(q)), "").unwrap();
        if let Some(n) = titulo {
            r.titulo_de(n).unwrap();
        }
        let textos: &'static [&'static str] = if titulo.is_some() { &["dicho"] } else { &[] };
        let app = Aplicacion { funciones: &[], condiciones: &[], textos, paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_valor(0, q(v)), "el valor {v}");
        if !brillo {
            assert!(d.encender(0, capa::BRILLO, false));
        }
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(p.fondo);
        let dicho = ["38,2 %"];
        dibujar_todos(&s, &p, &d, if titulo.is_some() { &dicho } else { &[] });
        px
    }

    fn es(px: &[u32], x: u32, y: u32, c: Rgb) -> bool {
        px[(y * ANCHO + x) as usize] == ((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
    }

    #[test]
    fn el_medidor_enciende_el_tramo_hasta_su_valor() {
        let p = Paleta::oscura();
        let l = [20, 20, 140, 158];
        // El medidor de 140 de lado: centro (90, 90), radio del medio 62. El arco empieza abajo
        // a la izquierda (135°): la izquierda (180°) está a 45° de 270, un sexto; arriba
        // (270°), a la mitad.
        let en_izquierda = (90 - 62, 90);
        let arriba = (90, 90 - 62);
        let poco = pintar(widget::MEDIDOR, l, 10, true, None);
        assert!(es(&poco, en_izquierda.0, en_izquierda.1, riel(&p)), "con 10, a la izquierda todavía no");
        let algo = pintar(widget::MEDIDOR, l, 20, true, None);
        assert!(es(&algo, en_izquierda.0, en_izquierda.1, p.acento), "con 20, a la izquierda ya llegó");
        assert!(es(&algo, arriba.0, arriba.1, riel(&p)), "con 20, arriba todavía no");
        let mucho = pintar(widget::MEDIDOR, l, 60, true, None);
        assert!(es(&mucho, arriba.0, arriba.1, p.acento), "con 60, arriba ya llegó");
        // El resplandor (Brillo) tiñe lo de afuera del arco; apagado, queda el fondo.
        let afuera = (90 - 72, 90);
        assert!(!es(&algo, afuera.0, afuera.1, p.fondo), "con brillo, afuera se tiñe");
        let sin = pintar(widget::MEDIDOR, l, 20, false, None);
        assert!(es(&sin, afuera.0, afuera.1, p.fondo), "sin brillo, afuera queda el fondo");
    }

    #[test]
    fn el_brillo_es_su_propia_capa() {
        let p = Paleta::oscura();
        let l = [20, 20, 140, 158];
        // Sin el Contenido queda solo el resplandor: el arco apagado no se pinta, pero afuera
        // del tramo sigue teñido.
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::MEDIDOR, "carga", Lugar::En(l.map(q)), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_valor(0, q(20)));
        assert!(d.encender(0, capa::CONTENIDO, false));
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos(&s, &p, &d, &[]);
        assert!(!es(&px, 90 - 72, 90, p.fondo), "el resplandor está");
        assert!(es(&px, 90, 90 - 62, p.fondo), "el arco apagado no");
        assert!(es(&px, 90, 90, p.fondo), "el número no");
    }

    #[test]
    fn el_medidor_muestra_el_texto_de_la_app() {
        let l = [20, 20, 140, 158];
        let con = pintar(widget::MEDIDOR, l, 38, true, Some("dicho"));
        let sin = pintar(widget::MEDIDOR, l, 38, true, None);
        assert!(con != sin, "«38,2 %» no se ve igual que «38»");
    }

    #[test]
    fn el_nivel_se_llena_de_abajo_hacia_arriba() {
        let p = Paleta::oscura();
        let l = [100, 20, 24, 160];
        let px = pintar(widget::NIVEL, l, 30, true, None);
        // El 30 %: lleno hasta 48 píxeles desde abajo (y = 132 a 180).
        assert!(es(&px, 112, 170, p.acento), "abajo, lleno");
        assert!(es(&px, 112, 90, riel(&p)), "arriba, vacío");
        // Las rayas: en cada cuarto, un velo (ni riel ni acento).
        assert!(!es(&px, 112, 60, riel(&p)), "la raya del primer cuarto");
        // Acostada, de izquierda a derecha.
        let px = pintar(widget::NIVEL, [20, 100, 200, 20], 75, true, None);
        assert!(es(&px, 30, 110, p.acento));
        assert!(es(&px, 200, 110, riel(&p)));
    }

    #[test]
    fn el_indicador_cambia_de_color_con_su_estado() {
        let p = Paleta::oscura();
        let l = [20, 20, 140, 22];
        // El centro de la luz: (31, 31); abajo a la derecha del brillito.
        let (x, y) = (34, 35);
        assert!(es(&pintar(widget::INDICADOR, l, luz::APAGADA, true, None), x, y, riel(&p)));
        assert!(es(&pintar(widget::INDICADOR, l, luz::ENCENDIDA, true, None), x, y, p.acento));
        assert!(es(&pintar(widget::INDICADOR, l, luz::FALLA, true, None), x, y, p.destructivo));
        // Encendida, el resplandor tiñe alrededor; apagada, no.
        assert!(!es(&pintar(widget::INDICADOR, l, luz::ENCENDIDA, true, None), 31, 48, p.fondo));
        assert!(es(&pintar(widget::INDICADOR, l, luz::APAGADA, true, None), 31, 48, p.fondo));
        assert!(es(&pintar(widget::INDICADOR, l, luz::ENCENDIDA, false, None), 31, 48, p.fondo), "sin brillo");
    }

    #[test]
    fn la_aguja_del_vumetro_sigue_al_valor() {
        let p = Paleta::oscura();
        let l = [20, 20, 200, 160];
        // Eje en (120, 170); con 50 la aguja va derecho para arriba.
        let medio = pintar(widget::VUMETRO, l, 50, true, None);
        assert!(es(&medio, 120, 110, p.acento), "con 50, la aguja arriba del eje");
        let cero = pintar(widget::VUMETRO, l, 0, true, None);
        assert!(!es(&cero, 120, 110, p.acento), "con 0 la aguja se fue a la izquierda");
        // Con 0, a 45° arriba a la izquierda del eje.
        assert!(es(&cero, 120 - 40, 170 - 40, p.acento), "con 0, arriba a la izquierda");
        // El último cuarto de la escala es de peligro: arriba a la derecha, cerca del radio.
        let rojo = (0..ALTO).any(|y| (120..ANCHO).any(|x| es(&medio, x, y, p.destructivo)));
        assert!(rojo, "la zona de peligro");
    }

    #[test]
    fn el_indicador_solo_va_de_0_a_2() {
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::INDICADOR, "Marcha", Lugar::En([q(0), q(0), q(100), q(20)]), "").unwrap();
        assert!(r.rango(q(0), q(5)).is_err(), "su rango es fijo");
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_valor(0, q(2)));
        assert!(!d.poner_valor(0, q(3)), "no hay estado 3");
    }

    #[test]
    fn el_vumetro_digital_va_de_verde_a_rojo() {
        let p = Paleta::oscura();
        let pintar_digital = |v: i64| {
            let mut r: Relaciones<1, 1> = Relaciones::nueva();
            r.agregar(widget::VUMETRO, "nivel", Lugar::En([20, 20, 200, 70].map(q)), "").unwrap();
            r.variante(variante::DIGITAL).unwrap();
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            assert!(d.poner_valor(0, q(v)));
            let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
            // SAFETY: `px` vive toda la prueba.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
            s.clear(p.fondo);
            dibujar_todos(&s, &p, &d, &[]);
            px
        };
        // 180 px de largo: 16 segmentos (16·8 + 15·3 = 173), margen 3. El segmento i empieza en
        // 30 + 3 + 11·i; la fila de segmentos, en y = 20 + 12 + 21 hasta abajo.
        let n = 16;
        let x = |i: i32| (33 + 11 * i + 4) as u32;
        let y = 70;
        let poco = pintar_digital(30);
        assert!(es(&poco, x(0), y, digital::VERDE), "el primero, verde");
        assert!(!es(&poco, x(8), y, digital::VERDE), "con 30, el noveno está apagado");
        let tope = pintar_digital(100);
        assert!(es(&tope, x(8), y, digital::VERDE), "con 100, el noveno (hasta 56 %) es verde");
        assert!(es(&tope, x(11), y, digital::AMARILLO), "el duodécimo (hasta 75 %) es amarillo");
        assert!(es(&tope, x(n - 1), y, p.destructivo), "el último, rojo");
        assert!(!es(&poco, x(n - 1), y, p.destructivo), "con 30, el último está apagado");
        assert_eq!(color_segmento(&p, 9, 16), digital::AMARILLO, "hasta 62,5 %: ya amarillo");
    }
}
