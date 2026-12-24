//! La luz que corre por el borde de un widget (`r.luz_que_corre`), leída del tensor: dos
//! cometas enfrentados, uno en la fase y el otro media vuelta más allá. La fase la mueve el reloj
//! (`Director::mover_luz`); acá solo se pinta. Va en la capa Resaltado: con su ojo apagado (el
//! tema de CNC) no se pinta.

use motor::q64::Q64;
use motor::Rect;
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Rgb, Surface};

use crate::capas::{radio_boton, RADIO_CARTEL, RADIO_PANEL};

/// El radio de las esquinas del widget `w` (el borde por donde corre la luz).
fn radio_de(w: Option<u8>, t: &TensorWidget, r: Rect) -> u32 {
    match w {
        Some(widget::PANEL) => RADIO_PANEL,
        Some(widget::ETIQUETA) if t.variante(capa::CONTENIDO) == variante::CARTEL => RADIO_CARTEL,
        Some(widget::ETIQUETA) => 0,
        _ => radio_boton(t, r),
    }
}

/// Pinta la luz que corre por el borde de la entidad `e`, si tiene y su capa Resaltado está
/// encendida.
pub fn dibujar_luz_que_corre<S, const R: usize, const O: usize>(s: &Surface, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(l) = t.luz_que_corre() else { return };
    if !t.visible() || !t.encendida(capa::RESALTADO) {
        return;
    }
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    let radio = radio_de(d.widget(e), t, r);
    let color = Rgb::new((l.color >> 16) as u8, (l.color >> 8) as u8, l.color as u8);
    let largo = Q64::de_fraccion(l.largo as i64, 100);
    let grosor = l.grosor as i32 * 16;
    let fase = t.fase_luz();
    // Los dos cometas: uno en la fase y el otro media vuelta más allá.
    let mitad = Q64::UNO.div_entero(2);
    let otra = if fase.0 >= mitad.0 { fase - mitad } else { fase + mitad };
    for cabeza in [fase, otra] {
        s.luz_en_borde(r, radio, cabeza, largo, grosor, color, l.fuerza);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::dibujar_todos;
    use rustgraph_aspecto::Paleta;
    use rustgraph_logica::{Aplicacion, Lugar, LuzQueCorre, Relaciones};
    extern crate std;
    use std::vec::Vec;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    const L: LuzQueCorre = LuzQueCorre { color: 0xFF_FFFF, fuerza: 255, vuelta_ms: 4000, largo: 15, grosor: 2 };

    /// Un botón de (40, 40, 200, 50) con luz que corre, en el momento `ms`.
    fn pintar(ms: u64, resaltado: bool) -> Vec<u32> {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Marcha", Lugar::En([q(40), q(40), q(200), q(50)]), "").unwrap();
        r.luz_que_corre(L).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(140)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let movio = d.mover_luz(0, ms);
        assert_eq!(movio, ms % 4000 != 0, "se mueve si la fase cambia");
        if !resaltado {
            assert!(d.encender(0, capa::RESALTADO, false));
        }
        let mut px = std::vec![0u32; 300 * 140];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 300, 140, 300, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos(&s, &p, &d, &[]);
        px
    }

    /// Lo claro del píxel (el más alto de sus tres colores).
    fn claro(px: &[u32], x: usize, y: usize) -> u32 {
        let c = px[y * 300 + x];
        ((c >> 16) & 0xff).max((c >> 8) & 0xff).max(c & 0xff)
    }

    #[test]
    fn las_dos_luces_van_enfrentadas_y_corren() {
        // La vuelta del borde mide unos 2·(200 − 12) + 2·(50 − 12) + 4 esquinas ≈ 490 px. En la
        // fase 0 una cabeza está arriba a la izquierda y la otra abajo a la derecha; a un 20 %
        // de la vuelta (800 ms) la primera ya va arriba, cerca de la derecha (≈ x 150).
        let quieto = pintar(0, true);
        let corrido = pintar(800, true);
        let sin = pintar(800, false);
        assert_ne!(quieto, corrido, "la luz se movió");
        // Con el ojo Resaltado apagado, ningún píxel del borde de arriba brilla más que en el
        // botón sin luz.
        let arriba_corrido = (40..240).map(|x| claro(&corrido, x, 41)).max().unwrap();
        let arriba_sin = (40..240).map(|x| claro(&sin, x, 41)).max().unwrap();
        assert!(arriba_corrido > arriba_sin + 60, "la luz brilla arriba: {arriba_corrido} contra {arriba_sin}");
        // Cuando una va arriba, la otra va abajo: el brillo de abajo también sube, del lado de
        // enfrente (a la izquierda).
        let abajo_izq = (40..140).map(|x| claro(&corrido, x, 88)).max().unwrap();
        let abajo_izq_sin = (40..140).map(|x| claro(&sin, x, 88)).max().unwrap();
        assert!(abajo_izq > abajo_izq_sin + 60, "la otra, abajo a la izquierda: {abajo_izq} contra {abajo_izq_sin}");
    }
}
