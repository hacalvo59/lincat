//! El brazo robot visto de costado (el widget `brazo`, 37): una base en el piso y hasta
//! [`MAX_PARTES`] eslabones, cada uno girado por el ángulo de su articulación (las partes del
//! tensor, en grados, con signo: positivo a favor del reloj). Encima de cada articulación flota
//! un anillo con su ángulo (capa Resaltado).
//!
//! ```text
//!                 ╭─╮ +70°          los ángulos van uno sobre otro: el de la articulación k
//!        ╭─╮     ━━━━━━━━━━┓        se suma a los de abajo; 0 en todas es el brazo parado
//!   +70° ╰─╯━━━━┛          ┃▼       derecho
//!       ┃
//!  +60° ╭─╮
//!     ▄▄█▄▄  la base
//! ```
//!
//! El largo de cada eslabón sale de [`PESOS`] y se escala para que el brazo estirado entre a lo
//! alto. Los rumbos se calculan una vez por dibujo en Q64; por píxel solo hay productos.

use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::capa;
use rustgraph_logica::tensor::{c0, MAX_PARTES};
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Arco, Rgb, Rumbo, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, i64_a_dec, Fuente};

use crate::medidores::digital::VERDE;

/// Dieciseisavos de píxel por píxel.
const D: i32 = 16;

/// Lo que mide cada eslabón, en milésimas del primero: del hombro a la muñeca, cada vez más
/// corto.
pub const PESOS: [i64; MAX_PARTES] = [1000, 800, 460, 400, 300, 240];

/// El ancho de cada eslabón, en píxeles: del más grueso al más fino.
pub const ANCHOS: [i32; MAX_PARTES] = [40, 32, 24, 18, 15, 13];

/// El ancho y el alto de la base, en píxeles, y lo que queda debajo para el piso. Arriba de la
/// base, la torreta sube hasta el hombro: [`HOMBRO`] milésimas del alto, desde arriba.
pub const BASE: (i32, i32) = (110, 30);
pub const PISO: i32 = 18;
pub const HOMBRO: i32 = 600;

/// El radio del anillo de cada ángulo, en píxeles.
pub const ANILLO: i32 = 24;

/// Lo que mide la herramienta, en píxeles, siguiendo al último eslabón.
pub const HERRAMIENTA: i32 = 34;

/// El alcance de referencia, en píxeles: a este alcance los anchos son los de [`ANCHOS`]; más
/// chico o más grande, se escalan (entre el 40 % y el 120 %).
pub const ALCANCE_REF: i64 = 330;

/// El brazo estirado, en píxeles: lo que entra a lo alto (menos el anillo de arriba y la
/// herramienta) y a lo ancho, a la derecha del hombro.
pub fn alcance(r: Rect) -> i64 {
    let hombro = hombro_de(r);
    let arriba = (hombro.1 - r.y - ANILLO - HERRAMIENTA - 8) as i64;
    let derecha = (r.x + r.w as i32 - hombro.0 - HERRAMIENTA - 16) as i64;
    arriba.min(derecha).max(0)
}

/// La escala de los anchos, en milésimas: el alcance contra el de referencia.
pub fn escala(r: Rect) -> i64 {
    (alcance(r) * 1000 / ALCANCE_REF).clamp(400, 1200)
}

/// El ancho del eslabón `k` en el brazo `r`, en píxeles.
pub fn ancho(r: Rect, k: usize) -> i32 {
    ((ANCHOS[k] as i64 * escala(r) / 1000) as i32).max(6)
}

/// El radio del anillo de los ángulos: [`ANILLO`], o menos si el eslabón más corto no lo deja
/// (nunca más de la mitad de su largo; al menos 15 px, para que entre el número).
pub fn radio_anillo(r: Rect, n: usize) -> i32 {
    let total: i64 = PESOS[..n.min(MAX_PARTES)].iter().sum::<i64>().max(1);
    let corto = PESOS[..n.min(MAX_PARTES)].iter().min().copied().unwrap_or(1000);
    let largo = (alcance(r) * corto / total) as i32;
    (largo / 2).clamp(15, ANILLO)
}

/// `g` grados (Q64) en radianes.
fn radianes(g: Q64) -> Q64 {
    Q64::PI.mul_div(g, Q64::de_entero(180))
}

/// El hombro del brazo en `r`, en píxeles: arriba de la torreta, a los dos quintos del ancho.
pub fn hombro_de(r: Rect) -> (i32, i32) {
    (r.x + r.w as i32 * 2 / 5, r.y + r.h as i32 * HOMBRO / 1000)
}

/// Las articulaciones del brazo en `r` con los ángulos `angulos` (grados, uno por eslabón):
/// el hombro (arriba de la base) y la punta de cada eslabón, en dieciseisavos. Devuelve los
/// puntos y cuántos son (eslabones + 1).
pub fn articulaciones(r: Rect, angulos: &[Q64]) -> ([(i32, i32); MAX_PARTES + 1], usize) {
    let n = angulos.len().min(MAX_PARTES);
    let mut puntos = [(0, 0); MAX_PARTES + 1];
    let hombro = hombro_de(r);
    puntos[0] = (hombro.0 * D + D / 2, hombro.1 * D + D / 2);
    // El brazo estirado (con la herramienta) entra a lo alto, menos el anillo de arriba, y a lo
    // ancho, a la derecha del hombro.
    let total: i64 = PESOS[..n].iter().sum::<i64>().max(1);
    let alcance = alcance(r) * D as i64;
    // Arriba es 3π/2 (270°); cada ángulo se suma a los de abajo.
    let mut rumbo = Q64::de_entero(270);
    for k in 0..n {
        rumbo = rumbo + angulos[k];
        let largo = (alcance * PESOS[k] / total) as i32;
        puntos[k + 1] = Rumbo::de_angulo(radianes(rumbo)).punto(puntos[k], largo);
    }
    (puntos, n + 1)
}

/// El ángulo con su signo y el «°»: «+70°», «-15°», «0°».
fn grados_txt(g: i64, buf: &mut [u8; 24]) -> &str {
    let mut cifras = [0u8; 20];
    let k = i64_a_dec(g.abs(), &mut cifras);
    let signo: &[u8] = if g > 0 {
        b"+"
    } else if g < 0 {
        b"-"
    } else {
        b""
    };
    let mut n = 0;
    for parte in [signo, &cifras[..k], "°".as_bytes()] {
        buf[n..n + parte.len()].copy_from_slice(parte);
        n += parte.len();
    }
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

/// El anillo del ángulo `g` (grados) en `centro`: un disco oscuro, la vía tenue y el arco
/// verde desde arriba, a favor del reloj si es positivo; en el medio, el número.
fn anillo(s: &Surface, p: &Paleta, centro: (i32, i32), radio: i32, g: Q64) {
    let fondo = mezclar(Rgb::new(0, 0, 0), p.vista, 70);
    s.disco(centro, radio * D, fondo, 235);
    let via = Arco {
        centro,
        dentro: (radio - radio * 7 / 24) * D,
        fuera: (radio - 2) * D,
        desde: Rumbo::de_angulo(Q64::CERO),
        hasta: Rumbo::de_angulo(Q64::PI),
        largo: false,
        puntas_redondas: false,
    };
    s.arco(&via, mezclar(p.texto, fondo, 18), 255);
    s.arco(&Arco { desde: Rumbo::de_angulo(Q64::PI), hasta: Rumbo::de_angulo(Q64::CERO), ..via }, mezclar(p.texto, fondo, 18), 255);
    let barrido = Q64(g.0.clamp(-360 << 64, 360 << 64));
    if barrido.0 != 0 {
        let arriba = Q64::de_entero(270);
        let (desde, hasta) = if barrido.0 > 0 { (arriba, arriba + barrido) } else { (arriba + barrido, arriba) };
        let largo = barrido.0.abs() > (180i128 << 64);
        let arco = Arco { desde: Rumbo::de_angulo(radianes(desde)), hasta: Rumbo::de_angulo(radianes(hasta)), largo, puntas_redondas: true, ..via };
        s.arco(&arco, VERDE, 255);
    }
    let mut b = [0u8; 24];
    let txt = grados_txt(g.piso(), &mut b);
    let f = &Fuente::PEQUENA;
    let an = ancho_texto_con(txt, f) as i32;
    dibujar_texto_con(s, centro.0 / D - an / 2, centro.1 / D - f.alto as i32 / 2, txt, f, p.texto);
}

/// Dibuja el brazo de la entidad `e`.
pub fn dibujar_brazo<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    if !t.visible() || r.is_empty() {
        return;
    }
    let n = d.cuantas_opciones(e).min(MAX_PARTES);
    let mut angulos = [Q64::CERO; MAX_PARTES];
    for (k, a) in angulos.iter_mut().enumerate().take(n) {
        *a = t.parte(k);
    }
    let (puntos, cuantos) = articulaciones(r, &angulos[..n]);
    let hombro = (puntos[0].0 / D, puntos[0].1 / D);
    let piso = r.y + r.h as i32 - PISO;
    // La sombra en el piso: una mancha chata debajo de la base.
    if t.encendida(capa::SOMBRA) {
        s.velar_redondeado(Rect::new(hombro.0 - BASE.0, piso - 6, (BASE.0 * 2) as u32, 14), 7, Rgb::new(0, 0, 0), 90);
    }
    if t.encendida(capa::CONTENIDO) {
        // El piso y la base.
        s.fill_rect(Rect::new(r.x, piso, r.w, 1), mezclar(p.texto, p.vista, 16));
        let oscuro = mezclar(Rgb::new(0, 0, 0), p.acento, 40);
        let base = Rect::new(hombro.0 - BASE.0 / 2, piso - BASE.1, BASE.0 as u32, BASE.1 as u32);
        s.fill_rounded_rect(base, 6, oscuro);
        s.fill_rounded_rect(Rect::new(base.x + 6, base.y, base.w - 12, 8), 3, p.acento);
        // La torreta: de la base al hombro, más angosta, con una luz fina a la izquierda.
        let ancho_torre = ancho(r, 0) + 16;
        let torre = Rect::new(hombro.0 - ancho_torre / 2, hombro.1, ancho_torre as u32, (base.y - hombro.1).max(0) as u32);
        s.fill_rounded_rect(torre, 6, mezclar(Rgb::new(0, 0, 0), p.acento, 22));
        s.fill_rect(Rect::new(torre.x + 5, torre.y + 8, 3, torre.h.saturating_sub(16)), mezclar(Rgb::new(255, 255, 255), p.acento, 25));
        // Los eslabones: un filo oscuro, el cuerpo del acento y una luz fina arriba.
        let filo = mezclar(Rgb::new(0, 0, 0), p.acento, 35);
        let luz = mezclar(Rgb::new(255, 255, 255), p.acento, 28);
        for k in 0..cuantos - 1 {
            let (a, b) = (puntos[k], puntos[k + 1]);
            let ancho = ancho(r, k) * D;
            s.trazo(a, b, ancho + 2 * D, filo, 255);
            s.trazo(a, b, ancho, p.acento, 255);
            s.trazo((a.0, a.1 - ancho / 5), (b.0, b.1 - ancho / 5), ancho / 5, luz, 120);
        }
        // Las articulaciones: un disco oscuro con un tapón claro.
        let gris = mezclar(p.texto, p.vista, 30);
        for k in 0..cuantos - 1 {
            let radio = ancho(r, k) * D * 6 / 10;
            s.disco(puntos[k], radio, mezclar(Rgb::new(0, 0, 0), p.vista, 40), 255);
            s.disco(puntos[k], radio / 2, gris, 255);
        }
        // La herramienta en la punta, siguiendo al último eslabón: el cuerpo y dos dedos.
        let punta = puntos[cuantos - 1];
        let metal = mezclar(p.texto, p.vista, 55);
        let mut rumbo = Q64::de_entero(270);
        for a in &angulos[..cuantos - 1] {
            rumbo = rumbo + *a;
        }
        let ir = Rumbo::de_angulo(radianes(rumbo));
        let lado = Rumbo::de_angulo(radianes(rumbo + Q64::de_entero(90)));
        let cuello = ir.punto(punta, (HERRAMIENTA - 12) * D);
        s.trazo(punta, cuello, 10 * D, metal, 255);
        s.trazo(lado.punto(cuello, -7 * D), lado.punto(cuello, 7 * D), 4 * D, metal, 255);
        for l in [-6 * D, 6 * D] {
            let raiz = lado.punto(cuello, l);
            s.trazo(raiz, ir.punto(raiz, 12 * D), 3 * D, metal, 255);
        }
        if let Some(nombre) = d.etiqueta(e) {
            dibujar_texto_con(s, r.x + 10, r.y + 8, nombre, &Fuente::PEQUENA, p.texto_tenue);
        }
    }
    // Los anillos de los ángulos, arriba de todo.
    if t.encendida(capa::RESALTADO) {
        let radio = radio_anillo(r, cuantos - 1);
        for (k, &a) in angulos.iter().enumerate().take(cuantos - 1) {
            anillo(s, p, puntos[k], radio, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::dibujar_todos;
    use rustgraph_catalogo::widget;
    use rustgraph_logica::{Aplicacion, Lugar, Opcion, Relaciones};
    extern crate std;
    use std::vec::Vec;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    const R: Rect = Rect::new(0, 0, 400, 360);

    #[test]
    fn parado_derecho_la_punta_queda_arriba_del_hombro() {
        let (p, n) = articulaciones(R, &[q(0), q(0), q(0)]);
        assert_eq!(n, 4);
        for k in 1..n {
            assert!((p[k].0 - p[0].0).abs() <= 1, "todo en la misma vertical: {:?}", p);
            assert!(p[k].1 < p[k - 1].1, "cada articulación más arriba");
        }
        // El brazo estirado entra: la punta no pasa el anillo de arriba.
        assert!(p[3].1 >= ANILLO * D, "la punta queda adentro: {}", p[3].1 / D);
    }

    #[test]
    fn los_angulos_se_suman_a_los_de_abajo() {
        // El hombro a +90°: el primer eslabón va a la derecha. El codo a −90°: el segundo
        // vuelve a subir.
        let (p, _) = articulaciones(R, &[q(90), q(-90)]);
        assert!(p[1].0 > p[0].0 && (p[1].1 - p[0].1).abs() <= 1, "a la derecha: {:?}", p);
        assert!((p[2].0 - p[1].0).abs() <= 1 && p[2].1 < p[1].1, "y después para arriba: {:?}", p);
        // A −90°, a la izquierda.
        let (p, _) = articulaciones(R, &[q(-90)]);
        assert!(p[1].0 < p[0].0);
    }

    #[test]
    fn el_texto_del_angulo_lleva_signo_y_grados() {
        let mut b = [0u8; 24];
        assert_eq!(grados_txt(70, &mut b), "+70°");
        assert_eq!(grados_txt(-15, &mut b), "-15°");
        assert_eq!(grados_txt(0, &mut b), "0°");
    }

    #[test]
    fn el_anillo_se_pinta_verde_y_se_apaga_con_su_ojo() {
        let pintar = |angulos: [i64; 2], resaltado: bool| -> Vec<u32> {
            static OPC: [&str; 2] = ["hombro", "codo"];
            let mut r: Relaciones<1, 2> = Relaciones::nueva();
            r.agregar(widget::BRAZO, "ARM", Lugar::En([q(0), q(0), q(400), q(360)]), "").unwrap();
            for o in OPC {
                r.opcion(Opcion::parte(o, o)).unwrap();
            }
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(360)] };
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            for (k, a) in angulos.iter().enumerate() {
                assert!(d.poner_parte(0, k, q(*a)), "el ángulo {a} entra (también negativo)");
            }
            if !resaltado {
                assert!(d.encender(0, capa::RESALTADO, false));
            }
            let mut px = std::vec![0u32; 400 * 360];
            // SAFETY: `px` vive toda la prueba.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 400, 360, 400, 16, 8, 0) };
            s.clear(Paleta::oscura().fondo);
            dibujar_todos(&s, &Paleta::oscura(), &d, &[]);
            px
        };
        let verde = (VERDE.r as u32) << 16 | (VERDE.g as u32) << 8 | VERDE.b as u32;
        // El hombro a +90°: el arco verde va de arriba a la derecha; a 45° está a 19,5 px
        // del centro (el medio de la vía).
        let (p, _) = articulaciones(R, &[q(90), q(-30)]);
        let (cx, cy) = (p[0].0 / D, p[0].1 / D);
        let en45 = (cx + 14, cy - 14);
        let con = pintar([90, -30], true);
        assert_eq!(con[(en45.1 * 400 + en45.0) as usize], verde, "el arco del hombro, verde");
        let sin = pintar([90, -30], false);
        assert_ne!(sin[(en45.1 * 400 + en45.0) as usize], verde, "sin el ojo Resaltado, no hay anillo");
    }
}
