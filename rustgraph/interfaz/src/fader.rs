//! El fader: el deslizador parado, como los de una consola de sonido (la variante
//! [`variante::FADER`]). Se arrastra con el mismo nodo del deslizador (abajo el mínimo, arriba el
//! máximo) y se mueve con las flechas.
//!
//! ```text
//!   VOLUMEN        el nombre, arriba
//!  ─  ┃  ─        la escala a los dos lados de la ranura: una raya cada décimo,
//!  -  ┃  -        más larga en las puntas y en el medio
//! ┌───┸───┐
//! │═══════│       la tapa: clara, con estrías y la raya del medio del acento
//! └───┰───┘
//!  -  █  -        debajo de la tapa, la ranura se llena del acento
//!     72          el número, abajo
//! ```

use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{capa, variante};
use rustgraph_logica::director::medida;
use rustgraph_logica::tensor::{c0, cn, estado};
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, i64_a_dec, Fuente};

/// El ancho de la ranura, en píxeles.
pub const RANURA: u32 = 4;

/// Cuántas rayas tiene la escala (una cada décimo, más la del cero).
pub const RAYAS: i32 = 10;

/// ¿Es un fader? (Un deslizador con la variante [`variante::FADER`].)
pub const fn es_fader(t: &TensorWidget) -> bool {
    t.variante(capa::CONTENIDO) == variante::FADER
}

/// La altura del medio de la tapa para el valor de ahora: la zona es lo que recorre, de abajo
/// (el mínimo) hacia arriba (el máximo).
pub fn medio_tapa(t: &TensorWidget) -> i32 {
    let [_, y, _, h] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X));
    let (min, max) = t.rango();
    let v = Q64(t.valor().0.clamp(min.0, max.0));
    let subio = if max.0 > min.0 { h.mul_div(v - min, max - min) } else { Q64::CERO };
    (y + h - subio).piso() as i32
}

/// Dibuja el fader de la entidad `e`.
pub fn dibujar_fader<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
    if !t.visible() || w <= 0 || h <= 0 {
        return;
    }
    let [_, zy, _, zh] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso() as i32);
    let cx = x + w / 2;
    let tapa_alto = medida::FADER_TAPA as i32;
    let medio = medio_tapa(t);
    let contenido = t.encendida(capa::CONTENIDO);
    if contenido {
        // La escala: una raya cada décimo a cada lado; las de las puntas y la del medio, largas.
        let lejos = (w / 2 - 4).clamp(8, medida::FADER_TAPA_ANCHO as i32 / 2 + 10);
        for k in 0..=RAYAS {
            let ry = zy + zh - zh * k / RAYAS;
            let larga = k == 0 || k == RAYAS || k == RAYAS / 2;
            let largo = if larga { 9 } else { 5 };
            let c = if larga { p.texto_tenue } else { mezclar(p.texto_tenue, p.vista, 60) };
            s.fill_rect(Rect::new(cx - lejos, ry, largo, 1), c);
            s.fill_rect(Rect::new(cx + lejos - largo as i32, ry, largo, 1), c);
        }
        // La ranura, un poco más larga que el recorrido, y debajo de la tapa llena del acento.
        let arriba = zy - tapa_alto / 2;
        let ranura = Rect::new(cx - RANURA as i32 / 2, arriba, RANURA, (zh + tapa_alto) as u32);
        s.fill_rounded_rect(ranura, RANURA / 2, mezclar(Rgb::new(0, 0, 0), p.vista, 55));
        let lleno = Rect::new(ranura.x, medio, RANURA, (ranura.y + ranura.h as i32 - medio).max(0) as u32);
        if !lleno.is_empty() {
            s.fill_rounded_rect(lleno, RANURA / 2, p.acento);
        }
    }
    // La tapa: su sombra (Sombra), el cuerpo en dos tonos y las estrías (Contenido), el filo
    // (Borde). Más clara con el puntero encima; hundida, más oscura.
    let ancho = (w - 8).clamp(16, medida::FADER_TAPA_ANCHO as i32);
    let tapa = Rect::new(cx - ancho / 2, medio - tapa_alto / 2, ancho as u32, tapa_alto as u32);
    let est = t.bits(c0::ESTADO);
    if t.encendida(capa::SOMBRA) {
        s.velar_redondeado(Rect::new(tapa.x + 1, tapa.y + 3, tapa.w, tapa.h), 4, Rgb::new(0, 0, 0), 110);
    }
    let base = if p.oscura { Rgb::new(214, 214, 220) } else { Rgb::new(250, 250, 252) };
    let base = if est & estado::PRESIONADO != 0 {
        mezclar(Rgb::new(0, 0, 0), base, 18)
    } else if est & estado::ENCIMA != 0 {
        mezclar(Rgb::new(255, 255, 255), base, 40)
    } else {
        base
    };
    s.fill_rounded_rect(tapa, 4, base);
    let mitad = tapa.h / 2;
    s.velar(Rect::new(tapa.x + 2, tapa.y + mitad as i32, tapa.w - 4, mitad - 2), Rgb::new(0, 0, 0), 26);
    if contenido {
        // Las estrías y la raya del medio, del acento: se lee dónde está aunque se mire de lejos.
        let estria = mezclar(Rgb::new(0, 0, 0), base, 45);
        for dy in [-7, -4, 4, 7] {
            s.fill_rect(Rect::new(tapa.x + 5, medio + dy, tapa.w - 10, 1), estria);
        }
        s.fill_rect(Rect::new(tapa.x + 3, medio - 1, tapa.w - 6, 2), p.acento);
    }
    if t.encendida(capa::BORDE) {
        let filo = if est & estado::FOCO != 0 { p.acento } else { mezclar(Rgb::new(0, 0, 0), base, 35) };
        s.stroke_rounded_rect(tapa, 4, 1, filo);
    }
    if !contenido {
        return;
    }
    // El nombre arriba y el número abajo, al medio.
    let f = &Fuente::PEQUENA;
    if let Some(nombre) = d.etiqueta(e) {
        let an = ancho_texto_con(nombre, f) as i32;
        dibujar_texto_con(s, cx - an / 2, y + 4, nombre, f, p.texto_tenue);
    }
    let mut b = [0u8; 24];
    let numero = match d.titulo(e, textos) {
        Some(propio) => propio,
        None => {
            let n = i64_a_dec(t.valor().piso(), &mut b);
            core::str::from_utf8(&b[..n]).unwrap_or("")
        }
    };
    let f = &Fuente::TITULO;
    let an = ancho_texto_con(numero, f) as i32;
    dibujar_texto_con(s, cx - an / 2, y + h - 4 - f.alto as i32, numero, f, p.texto);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::dibujar_todos;
    use rustgraph_catalogo::widget;
    use rustgraph_logica::{Aplicacion, Entrada, Lugar, Relaciones, Suceso};
    extern crate std;
    use std::vec::Vec;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    const ANCHO: u32 = 120;
    const ALTO: u32 = 260;

    type D = Director<'static, [TensorWidget; 1], 1, 0>;

    /// Un fader en (20, 10), de 80 × 240, de 0 a 100.
    fn fader(v: i64) -> D {
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::DESLIZADOR, "VOL", Lugar::En([q(20), q(10), q(80), q(240)]), "").unwrap();
        r.variante(variante::FADER).unwrap();
        let r: &'static Relaciones<1, 0> = std::boxed::Box::leak(std::boxed::Box::new(r));
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let mut d = Director::cargar(r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_valor(0, q(v)));
        d
    }

    fn pintar(d: &D) -> Vec<u32> {
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(Paleta::oscura().fondo);
        dibujar_todos(&s, &Paleta::oscura(), d, &[]);
        px
    }

    #[test]
    fn la_tapa_sube_con_el_valor() {
        // La zona: de y = 10 + 24 + 11 = 45, alto 240 − 24 − 30 − 22 = 164 (hasta 209).
        let d = fader(0);
        let z = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        assert_eq!((z[1], z[3]), (45, 164));
        assert_eq!(medio_tapa(d.tensor(0).unwrap()), 209, "en cero, abajo");
        assert_eq!(medio_tapa(fader(100).tensor(0).unwrap()), 45, "a tope, arriba");
        assert_eq!(medio_tapa(fader(50).tensor(0).unwrap()), 127, "en el medio");
        // La raya del medio de la tapa es del acento.
        let p = Paleta::oscura();
        let px = pintar(&fader(50));
        let c = px[(127 * ANCHO + 60) as usize];
        assert_eq!(c, (p.acento.r as u32) << 16 | (p.acento.g as u32) << 8 | p.acento.b as u32);
    }

    #[test]
    fn se_arrastra_para_arriba_y_para_abajo() {
        let mut d = fader(0);
        let ir = |d: &mut D, y: i64, s: Suceso| {
            let _ = d.vuelta(&Entrada::en(60, y, s), 0);
        };
        // Clic sobre la tapa (abajo, en 209) y arrastre hasta el medio del recorrido.
        ir(&mut d, 209, Suceso::Movio);
        ir(&mut d, 209, Suceso::Clic);
        ir(&mut d, 127, Suceso::Movio);
        assert_eq!(d.tensor(0).unwrap().valor(), q(50), "arrastrado al medio: 50");
        ir(&mut d, 0, Suceso::Movio);
        assert_eq!(d.tensor(0).unwrap().valor(), q(100), "más arriba del recorrido: el tope");
        ir(&mut d, 250, Suceso::Movio);
        assert_eq!(d.tensor(0).unwrap().valor(), q(0), "más abajo: el mínimo");
        ir(&mut d, 250, Suceso::Suelto);
    }
}
