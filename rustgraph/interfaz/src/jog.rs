//! El jog: el deslizador con el cero en el medio (la variante [`variante::JOG`]), para mover a
//! mano un eje o una articulación. Se arrastra con el mismo nodo del deslizador y se mueve con
//! las flechas.
//!
//! ```text
//!  ┌───────┐
//!  │  +65  │  −200  ───────────┃██████▌────────  200
//!  └───────┘                   cero   tapa
//! ```
//!
//! La cajita lleva el número con su signo (o el texto de la app, con `titulo_de`); lo lleno sale
//! del cero hacia el valor, para los dos lados.

use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{capa, variante};
use rustgraph_logica::director::medida;
use rustgraph_logica::tensor::{c0, cn, estado};
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, i64_a_dec, Fuente};

/// El alto del riel y el tamaño de la tapa, en píxeles.
pub const RIEL: u32 = 4;
pub const TAPA: (u32, u32) = (8, 20);

/// ¿Es un jog? (Un deslizador con la variante [`variante::JOG`].)
pub const fn es_jog(t: &TensorWidget) -> bool {
    t.variante(capa::CONTENIDO) == variante::JOG
}

/// Dónde cae el valor `v` en el riel `[x, w]` del rango `(min, max)`, en píxeles enteros.
pub fn x_de(v: Q64, x: i32, w: i32, (min, max): (Q64, Q64)) -> i32 {
    if max.0 <= min.0 {
        return x;
    }
    let v = Q64(v.0.clamp(min.0, max.0));
    x + Q64::de_entero(w as i64).mul_div(v - min, max - min).piso() as i32
}

/// Escribe `n` con su signo: «+65», «-12», «0».
fn con_signo(n: i64, buf: &mut [u8; 24]) -> &str {
    let mut cifras = [0u8; 20];
    let k = i64_a_dec(n.abs(), &mut cifras);
    let signo: &[u8] = if n > 0 {
        b"+"
    } else if n < 0 {
        b"-"
    } else {
        b""
    };
    buf[..signo.len()].copy_from_slice(signo);
    buf[signo.len()..signo.len() + k].copy_from_slice(&cifras[..k]);
    core::str::from_utf8(&buf[..signo.len() + k]).unwrap_or("")
}

/// Un número en letra chica, como entero.
fn entero(n: Q64, buf: &mut [u8; 24]) -> &str {
    let mut cifras = [0u8; 20];
    let k = i64_a_dec(n.piso(), &mut cifras);
    buf[..k].copy_from_slice(&cifras[..k]);
    core::str::from_utf8(&buf[..k]).unwrap_or("")
}

/// Dibuja el jog de la entidad `e`.
pub fn dibujar_jog<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
    if !t.visible() || w <= 0 || h <= 0 {
        return;
    }
    let [zx, _, zw, _] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso() as i32);
    let medio = y + h / 2;
    let rango = t.rango();
    let est = t.bits(c0::ESTADO);
    let contenido = t.encendida(capa::CONTENIDO);
    if contenido {
        // La cajita del número.
        let caja = Rect::new(x, medio - 12, medida::JOG_CAJA as u32, 24);
        s.fill_rounded_rect(caja, 5, mezclar(Rgb::new(0, 0, 0), p.vista, 30));
        let filo = if est & estado::FOCO != 0 { p.acento } else { mezclar(p.texto, p.vista, 22) };
        s.stroke_rounded_rect(caja, 5, 1, filo);
        let mut b = [0u8; 24];
        let numero = match d.titulo(e, textos) {
            Some(propio) => propio,
            None => con_signo(t.valor().piso(), &mut b),
        };
        let f = &Fuente::NORMAL;
        let an = ancho_texto_con(numero, f) as i32;
        dibujar_texto_con(s, caja.x + (caja.w as i32 - an) / 2, medio - f.alto as i32 / 2, numero, f, p.texto);
        // El mínimo y el máximo, a los costados del riel.
        let f = &Fuente::PEQUENA;
        let ty = medio - f.alto as i32 / 2;
        let mut b = [0u8; 24];
        let txt = entero(rango.0, &mut b);
        let an = ancho_texto_con(txt, f) as i32;
        dibujar_texto_con(s, zx - medida::JOG_ENTRE as i32 - an, ty, txt, f, p.texto_tenue);
        let mut b = [0u8; 24];
        let txt = entero(rango.1, &mut b);
        dibujar_texto_con(s, zx + zw + medida::JOG_ENTRE as i32, ty, txt, f, p.texto_tenue);
        if zw <= 0 {
            return;
        }
        // El riel, la raya del cero y lo lleno del cero al valor.
        let riel = Rect::new(zx, medio - RIEL as i32 / 2, zw as u32, RIEL);
        s.fill_rounded_rect(riel, RIEL / 2, p.riel());
        let cero = x_de(Q64::CERO, zx, zw, rango);
        s.fill_rect(Rect::new(cero, medio - 7, 1, 14), p.texto_tenue);
        let aca = x_de(t.valor(), zx, zw, rango);
        let (a, b) = if aca < cero { (aca, cero) } else { (cero, aca) };
        if b > a {
            s.fill_rounded_rect(Rect::new(a, riel.y, (b - a) as u32, RIEL), RIEL / 2, p.acento);
        }
    }
    // La tapa: una pastilla parada, clara, con su sombra.
    let aca = x_de(t.valor(), zx, zw, rango);
    let tapa = Rect::new(aca - TAPA.0 as i32 / 2, medio - TAPA.1 as i32 / 2, TAPA.0, TAPA.1);
    if t.encendida(capa::SOMBRA) {
        s.velar_redondeado(Rect::new(tapa.x + 1, tapa.y + 2, tapa.w, tapa.h), 3, Rgb::new(0, 0, 0), 110);
    }
    let base = if p.oscura { Rgb::new(226, 226, 232) } else { Rgb::new(252, 252, 254) };
    let base = if est & estado::PRESIONADO != 0 {
        mezclar(Rgb::new(0, 0, 0), base, 18)
    } else if est & estado::ENCIMA != 0 {
        Rgb::new(255, 255, 255)
    } else {
        base
    };
    s.fill_rounded_rect(tapa, 3, base);
    if t.encendida(capa::BORDE) {
        s.stroke_rounded_rect(tapa, 3, 1, mezclar(Rgb::new(0, 0, 0), base, 35));
    }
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

    const ANCHO: u32 = 440;
    const ALTO: u32 = 60;

    type D = Director<'static, [TensorWidget; 1], 1, 0>;

    /// Un jog en (10, 10), de 420 × 40, de −200 a 200.
    fn jog(v: i64) -> D {
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::DESLIZADOR, "J1", Lugar::En([q(10), q(10), q(420), q(40)]), "").unwrap();
        r.variante(variante::JOG).unwrap();
        r.rango(q(-200), q(200)).unwrap();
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

    fn zona(d: &D) -> (i32, i32) {
        let z = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso() as i32);
        (z[0], z[2])
    }

    fn es_acento(px: &[u32], x: i32) -> bool {
        let p = Paleta::oscura();
        px[(30 * ANCHO + x as u32) as usize] == ((p.acento.r as u32) << 16 | (p.acento.g as u32) << 8 | p.acento.b as u32)
    }

    #[test]
    fn lo_lleno_sale_del_cero_para_los_dos_lados() {
        let (zx, zw) = zona(&jog(0));
        let cero = zx + zw / 2;
        assert_eq!(x_de(q(0), zx, zw, (q(-200), q(200))), cero, "el cero en el medio");
        // Positivo: lleno a la derecha del cero, no a la izquierda.
        let px = pintar(&jog(100));
        assert!(es_acento(&px, cero + zw / 8), "con +100, a la derecha del cero");
        assert!(!es_acento(&px, cero - zw / 8), "con +100, a la izquierda no");
        // Negativo: al revés.
        let px = pintar(&jog(-100));
        assert!(es_acento(&px, cero - zw / 8), "con −100, a la izquierda del cero");
        assert!(!es_acento(&px, cero + zw / 8), "con −100, a la derecha no");
    }

    #[test]
    fn el_numero_lleva_su_signo() {
        let mut b = [0u8; 24];
        assert_eq!(con_signo(65, &mut b), "+65");
        assert_eq!(con_signo(-12, &mut b), "-12");
        assert_eq!(con_signo(0, &mut b), "0");
    }

    #[test]
    fn se_arrastra_a_los_negativos() {
        let mut d = jog(0);
        let (zx, zw) = zona(&d);
        let cero = zx + zw / 2;
        let ir = |d: &mut D, x: i64, s: Suceso| {
            let _ = d.vuelta(&Entrada::en(x, 30, s), 0);
        };
        ir(&mut d, cero as i64, Suceso::Movio);
        ir(&mut d, cero as i64, Suceso::Clic);
        ir(&mut d, zx as i64, Suceso::Movio);
        assert_eq!(d.tensor(0).unwrap().valor(), q(-200), "a la punta izquierda: el mínimo");
        // Va de a enteros, para abajo: −200 + ⌊400 · rel / ancho⌋.
        let rel = zw * 3 / 4;
        ir(&mut d, (zx + rel) as i64, Suceso::Movio);
        assert_eq!(d.tensor(0).unwrap().valor(), q(-200 + (400 * rel / zw) as i64), "a los tres cuartos: cerca de +100");
        ir(&mut d, 0, Suceso::Suelto);
    }
}
