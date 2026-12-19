//! El dibujo de los widgets de la lógica (`rustgraph-logica`), **leído de su tensor** (la
//! regla de la lectura): dónde está, si está a la vista, qué renglón está resaltado y cuáles
//! están habilitados. Acá no se decide nada: lo decidieron sus funciones en la vuelta; acá solo
//! se pintan sus capas.

use crate::menu::{pintar_caja_por_capas, MARGEN_OPCION};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{capa, widget};
use rustgraph_logica::director::medida;
use rustgraph_logica::tensor::{c0, cn};
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

fn rect_de(r: [Q64; 4]) -> Rect {
    let [x, y, w, h] = r.map(|v| v.piso());
    Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32)
}

/// Dibuja el widget de la entidad `e`. `textos`: los valores de los textos de la app (el
/// modelo elegido…). Se llama al final del cuadro: la caja abierta va encima de todo.
pub fn dibujar<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    if d.widget(e) == Some(widget::CAJA) {
        dibujar_caja(s, p, d, e, t, textos);
    }
}

/// La caja: escondida, una marca chica en el borde que la llama; a la vista, la caja de los
/// menús con sus renglones y el resaltado sobre el marcado.
fn dibujar_caja<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    if !t.visible() {
        let zona = rect_de(t.rect(Dir::c0(c0::LLAMADA_X)));
        if zona.h >= 40 {
            let alto = 36.min(zona.h as i32 - 16);
            let r = Rect::new(zona.right() as i32 - 7, zona.y + (zona.h as i32 - alto) / 2, 3, alto as u32);
            s.fill_rounded_rect(r, 1, mezclar(p.texto, p.vista, 40));
        }
        return;
    }
    let caja = rect_de(t.rect(Dir::c0(c0::LUGAR_X)));
    // Cada capa, con su «ojo»: la sombra (capa 2), el fondo (capa 1, Contenido) y el borde
    // (capa 3). Los textos son contenido; el resaltado, su capa (4).
    pintar_caja_por_capas(s, p, caja, t.encendida(capa::SOMBRA), t.encendida(capa::CONTENIDO), t.encendida(capa::BORDE));
    let (m, alto) = (medida::MARGEN as i32, medida::ALTO_OPCION as i32);
    let renglones = if t.encendida(capa::CONTENIDO) { t.entero(c0::RENGLONES).max(0) as usize } else { 0 };
    for k in 0..renglones {
        let Some(g) = d.renglon(e, k, textos) else { break };
        let r = Rect::new(caja.x + m, caja.y + m + k as i32 * alto, caja.w.saturating_sub(2 * m as u32), alto as u32);
        let color = if g.habilitado { p.texto } else { p.texto_tenue };
        dibujar_texto_con(s, r.x + MARGEN_OPCION - 4, r.y + (alto - Fuente::NORMAL.alto as i32) / 2, g.texto, &Fuente::NORMAL, color);
        if !g.atajo.is_empty() {
            let w = ancho_texto_con(g.atajo, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.right() as i32 - MARGEN_OPCION - w, r.y + (alto - Fuente::PEQUENA.alto as i32) / 2, g.atajo, &Fuente::PEQUENA, p.texto_tenue);
        }
    }
    // El resaltado: si su capa está encendida (el tema) y la lógica dejó una zona.
    let zona = rect_de(t.rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X)));
    if t.encendida(capa::RESALTADO) && zona.w > 0 {
        p.resaltar(s, zona, 6);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use bus::Evento;
    use motor::Point2D;
    use rustgraph_logica::{Aplicacion, Entrada, Lugar, Opcion, Relaciones};

    // Antes de borrar la caja hecha a mano (`caja_borde.rs`, 2026-12-19), esta caja se comparó
    // con aquella píxel por píxel, escondida y abierta: salieron iguales.
    #[test]
    fn escondida_deja_la_marca_y_abierta_la_caja() {
        let mut r: Relaciones<1, 3> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("P"), "").unwrap();
        r.opcion(Opcion::nueva("Explicar", "x")).unwrap();
        r.opcion(Opcion::nueva("Revisar", "x").si("no")).unwrap();
        r.opcion(Opcion::nueva("Nueva", "x").atajo("Ctrl+N")).unwrap();
        let q = Q64::de_entero;
        let app = Aplicacion { funciones: &["x"], condiciones: &["no"], textos: &[], paneles: &[("P", [q(0), q(500), q(1000), q(200)])], pantalla: [q(1000), q(800)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let p = Paleta::oscura();
        let pintar = |d: &Director<[TensorWidget; 1], 1, 3>| {
            let mut px = std::vec![0u32; 1000 * 800];
            // SAFETY: el buffer mide 1000 × 800 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 1000, 800, 1000, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, 1000, 800), p.vista);
            dibujar(&s, &p, d, 0, &[]);
            px
        };
        let fondo = |px: &[u32], x: usize, y: usize| px[y * 1000 + x] == pintar_fondo(&p);
        let px = pintar(&d);
        assert!(!fondo(&px, 994, 600), "escondida: la marca en el borde");
        assert!(fondo(&px, 900, 530), "escondida: no hay caja");
        for ev in [Evento::MouseMove(Point2D::new(990, 600)), Evento::MouseMove(Point2D::new(900, 530))] {
            d.vuelta(&Entrada::de_evento(&ev, Point2D::new(0, 0)), 0);
        }
        let px = pintar(&d);
        assert!(!fondo(&px, 900, 530) && !fondo(&px, 900, 590), "abierta: la caja con sus renglones");
        // Capa por capa: debajo de la caja está su sombra; con la capa Sombra apagada, no.
        let caja = rect_de(d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)));
        let (x, y) = ((caja.x + caja.w as i32 / 2) as usize, (caja.bottom() as i32 + 4) as usize);
        assert!(!fondo(&px, x, y), "con la capa Sombra encendida, la sombra se ve");
        assert!(d.encender(0, capa::SOMBRA, false));
        let px = pintar(&d);
        assert!(fondo(&px, x, y), "con la capa Sombra apagada, no se pinta");
        assert!(!fondo(&px, 900, 530), "y la caja sigue ahí");
        assert!(!d.encender(0, capa::TRANSFORMACION, false), "la transformación no se apaga");
        assert!(!d.encender(5, capa::SOMBRA, false), "una entidad que no existe lo dice");
        // El ojo es del tema: apagado el Resaltado, la lógica escribe su zona pero no lo prende.
        assert!(d.encender(0, capa::RESALTADO, false));
        for ev in [Evento::MouseMove(Point2D::new(900, 540)), Evento::MouseMove(Point2D::new(900, 570))] {
            d.vuelta(&Entrada::de_evento(&ev, Point2D::new(0, 0)), 0);
        }
        assert!(!d.tensor(0).unwrap().encendida(capa::RESALTADO), "la lógica no pisa al tema");
    }

    fn pintar_fondo(p: &Paleta) -> u32 {
        let mut px = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, 1, 1), p.vista);
        px[0]
    }
}
