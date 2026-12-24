//! El botón redondo de encendido, el de los aparatos: una casilla con la variante
//! [`variante::ENCENDIDO`]. Se da vuelta con un clic o con Espacio (el nodo de la casilla, sin
//! cambios); apagado, el ícono queda tenue; prendido, el ícono y un anillo toman el acento y
//! alrededor queda un resplandor. La etiqueta va debajo, si entra.

use motor::Rect;
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_catalogo::{capa, variante};
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{Dir, Director, TensorWidget};
use motor::q64::Q64;
use rustgraph_render::{Arco, Rumbo, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

use crate::capas::{estado_del_tensor, estilo_boton, solo_encendidas};

/// Dieciseisavos de píxel por píxel.
const D: i32 = 16;

/// Lo que se deja debajo del círculo para la etiqueta.
pub const LUGAR_ETIQUETA: u32 = 22;

/// Lo que se agranda el resplandor alrededor del círculo, en píxeles.
pub const RESPLANDOR: i32 = 7;

/// ¿Es un botón de encendido? (Una casilla con la variante [`variante::ENCENDIDO`].)
pub const fn es_encendido(t: &TensorWidget) -> bool {
    t.variante(capa::CONTENIDO) == variante::ENCENDIDO
}

/// El círculo del botón: lo más grande que entra a lo ancho y a lo alto (dejando lugar para la
/// etiqueta, si el lugar es más alto que ancho), arriba y al medio.
pub fn circulo(r: Rect, con_etiqueta: bool) -> Rect {
    let alto = if con_etiqueta && r.h >= r.w.min(r.h) + LUGAR_ETIQUETA { r.h - LUGAR_ETIQUETA } else { r.h };
    let lado = r.w.min(alto);
    Rect::new(r.x + (r.w as i32 - lado as i32) / 2, r.y + (alto as i32 - lado as i32) / 2, lado, lado)
}

/// Un anillo entero del acento, de `dentro` a `fuera` (en dieciseisavos): tres arcos de 120°.
fn anillo(s: &Surface, centro: (i32, i32), dentro: i32, fuera: i32, p: &Paleta) {
    let tercio = Q64::PI.mul_div(Q64::de_entero(2), Q64::de_entero(3));
    for k in 0..3 {
        let desde = tercio.mul(Q64::de_entero(k));
        let arco = Arco { centro, dentro, fuera, desde: Rumbo::de_angulo(desde), hasta: Rumbo::de_angulo(desde + tercio), largo: false, puntas_redondas: false };
        s.arco(&arco, p.acento, 255);
    }
}

/// Dibuja el botón de encendido de la entidad `e`.
pub fn dibujar_encendido<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    if !t.visible() || r.is_empty() {
        return;
    }
    let etiqueta = d.etiqueta(e).unwrap_or("");
    let c = circulo(r, !etiqueta.is_empty());
    if c.w < 8 {
        return;
    }
    let prendido = t.valor() == t.rango().1;
    let radio = c.w as i32 / 2;
    let centro = ((c.x + radio) * D + if c.w % 2 == 1 { D / 2 } else { 0 }, (c.y + radio) * D + if c.w % 2 == 1 { D / 2 } else { 0 });
    // El resplandor, debajo de todo: dos discos del acento, muy transparentes.
    if prendido && t.encendida(capa::CONTENIDO) {
        s.disco(centro, (radio + RESPLANDOR) * D, p.acento, 40);
        s.disco(centro, (radio + RESPLANDOR / 2) * D, p.acento, 60);
    }
    // El cuerpo: el estilo del botón de siempre (sombra, relleno, borde, puntero, hundido),
    // redondo.
    s.pintar_estilo(c, c.w / 2, &solo_encendidas(&estilo_boton(p, variante::NORMAL), t), estado_del_tensor(t));
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    // Prendido: un anillo fino del acento por dentro del borde.
    if prendido {
        anillo(s, centro, (radio - 3) * D, (radio - 1) * D, p);
    }
    let color = if prendido { p.acento } else { p.texto_tenue };
    let lado = (c.w * 11 / 20).max(8);
    Icono::Encender.dibujar_centrado(s, c.x + radio, c.y + radio, lado, color);
    if !etiqueta.is_empty() && c.y + c.h as i32 + LUGAR_ETIQUETA as i32 <= r.y + r.h as i32 {
        let f = &Fuente::PEQUENA;
        let ancho = ancho_texto_con(etiqueta, f) as i32;
        dibujar_texto_con(s, r.x + (r.w as i32 - ancho) / 2, c.y + c.h as i32 + 6, etiqueta, f, p.texto_tenue);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::dibujar_todos;
    use rustgraph_catalogo::widget;
    use rustgraph_logica::{Aplicacion, Lugar, Relaciones};
    use rustgraph_render::Rgb;
    extern crate std;
    use std::vec::Vec;

    const ANCHO: u32 = 160;
    const ALTO: u32 = 160;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    fn pintar(prendido: bool) -> Vec<u32> {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::CASILLA, "Encendido", Lugar::En([q(30), q(20), q(100), q(122)]), "").unwrap();
        r.variante(variante::ENCENDIDO).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_valor(0, q(prendido as i64)));
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos(&s, &p, &d, &[]);
        px
    }

    fn en(px: &[u32], x: u32, y: u32) -> Rgb {
        let v = px[(y * ANCHO + x) as usize];
        Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    #[test]
    fn el_circulo_deja_lugar_para_la_etiqueta() {
        let c = circulo(Rect::new(30, 20, 100, 122), true);
        assert_eq!((c.x, c.y, c.w, c.h), (30, 20, 100, 100));
        let c = circulo(Rect::new(0, 0, 120, 60), true);
        assert_eq!((c.x, c.y, c.w, c.h), (30, 0, 60, 60), "más ancho que alto: al medio, sin etiqueta");
    }

    #[test]
    fn prendido_el_icono_toma_el_acento_y_resplandece() {
        let p = Paleta::oscura();
        let apagado = pintar(false);
        let prendido = pintar(true);
        // El círculo: centro (80, 70), radio 50. La raya del ícono baja por el medio, arriba
        // del centro.
        let raya = (80, 62);
        assert_eq!(en(&prendido, raya.0, raya.1), p.acento, "prendido, la raya es del acento");
        assert_ne!(en(&apagado, raya.0, raya.1), p.acento, "apagado, no");
        assert_ne!(en(&apagado, raya.0, raya.1), en(&apagado, 80, 100), "apagado, la raya se ve igual");
        // El resplandor: afuera del círculo, a 4 px del borde, a la izquierda.
        let afuera = (80 - 54, 70);
        assert_eq!(en(&apagado, afuera.0, afuera.1), p.fondo, "apagado, afuera queda el fondo");
        assert_ne!(en(&prendido, afuera.0, afuera.1), p.fondo, "prendido, afuera se tiñe");
    }
}
