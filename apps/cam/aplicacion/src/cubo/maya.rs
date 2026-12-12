//! **El dibujo de la maya**: el bloque desplegado (la cruz de sus caras) y, sobre cada cara, lo
//! que leen los cubos (`cam_biblioteca::capas::trazos`). Solo pantalla: el lienzo (mm, Q64, v hacia
//! arriba) se ajusta al panel conservando la proporción: toda la cruz, o una sola cara agrandada.

use rustgraph_aspecto::{mezclar, Paleta};
use cam_biblioteca::capas::{caras, trazos, Espacio, Operacion, Programa};
use motor::{Point2D, Rect};
use rustgraph_render::{Rgb, Surface};
use rustgraph_texto::{dibujar_texto_con, Fuente};

/// El color de cada operación.
pub fn color(op: Operacion, p: &Paleta) -> Rgb {
    match op {
        Operacion::Contorno => p.acento,
        Operacion::Vaciado => mezclar(Rgb::new(240, 160, 40), p.vista, 230),
        Operacion::Perforado => p.destructivo,
        Operacion::Grabado => mezclar(Rgb::new(80, 200, 120), p.vista, 230),
    }
}

/// El lienzo → la pantalla.
#[derive(Copy, Clone)]
struct Encuadre {
    x0: i128,
    y0: i128,
    /// Píxeles por mm, en Q16 (el lienzo es Q64: se baja a Q16 mm corriendo 48 bits).
    escala: i64,
    izq: i32,
    abajo: i32,
}

impl Encuadre {
    fn x(&self, u: i128) -> i32 {
        self.izq + ((((u - self.x0) >> 48) as i64) * self.escala >> 32) as i32
    }
    fn y(&self, v: i128) -> i32 {
        self.abajo - ((((v - self.y0) >> 48) as i64) * self.escala >> 32) as i32
    }
}

/// El encuadre de las caras (o de una sola, `sola`: su casilla) en `area`.
fn encuadre(area: Rect, prog: &Programa, sola: Option<u8>) -> Option<Encuadre> {
    let (mut x0, mut y0, mut x1, mut y1) = (i128::MAX, i128::MAX, i128::MIN, i128::MIN);
    for c in caras(prog).filter(|c| sola.is_none_or(|k| k == c.casilla)) {
        x0 = x0.min(c.origen[0]);
        y0 = y0.min(c.origen[1]);
        x1 = x1.max(c.origen[0] + c.medidas[0]);
        y1 = y1.max(c.origen[1] + c.medidas[1]);
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let margen = 28;
    let (w, h) = ((area.w as i64 - 2 * margen).max(1), (area.h as i64 - 2 * margen).max(1));
    // Píxeles por mm (Q16): lo que entre en las dos direcciones.
    let (ancho_mm, alto_mm) = (((x1 - x0) >> 48) as i64, ((y1 - y0) >> 48) as i64);
    let escala = ((w << 32) / ancho_mm.max(1)).min((h << 32) / alto_mm.max(1));
    let (pw, ph) = ((ancho_mm * escala >> 32) as i32, (alto_mm * escala >> 32) as i32);
    Some(Encuadre { x0, y0, escala, izq: area.x + (area.w as i32 - pw) / 2, abajo: area.y + (area.h as i32 + ph) / 2 })
}

/// El rectángulo en pantalla de una cara.
fn rect_cara(e: &Encuadre, origen: [i128; 2], medidas: [i128; 2]) -> Rect {
    let (a, b) = ((e.x(origen[0]), e.y(origen[1] + medidas[1])), (e.x(origen[0] + medidas[0]), e.y(origen[1])));
    Rect::new(a.0, a.1, (b.0 - a.0).max(1) as u32, (b.1 - a.1).max(1) as u32)
}

/// La casilla de la cara bajo el punto `q` de la pantalla (con el mismo encuadre del dibujo).
pub fn cara_en(area: Rect, prog: &Programa, sola: Option<u8>, q: Point2D) -> Option<u8> {
    let e = encuadre(area, prog, sola)?;
    caras(prog).filter(|c| sola.is_none_or(|k| k == c.casilla)).find(|c| rect_cara(&e, c.origen, c.medidas).contains(q)).map(|c| c.casilla)
}

/// **Dibuja la maya** del programa en `area` (toda la cruz, o una sola cara: `sola`, su casilla);
/// cuántos carriles leyó (o `None` si no se pudo).
pub fn dibujar(s: &Surface, p: &Paleta, area: Rect, prog: &Programa, sola: Option<u8>, esp: &mut Espacio) -> Option<usize> {
    s.fill_rounded_rect(area, 8, p.vista);
    let e = encuadre(area, prog, sola)?;
    let s = &s.con_recorte(area);
    // Las caras: su rectángulo y su nombre.
    for c in caras(prog).filter(|c| sola.is_none_or(|k| k == c.casilla)) {
        let r = rect_cara(&e, c.origen, c.medidas);
        s.fill_rect(r, mezclar(p.fondo, p.vista, 60));
        s.stroke_rect(r, 1, p.borde());
        dibujar_texto_con(s, r.x + 4, r.y + 3, c.nombre, &Fuente::PEQUENA, p.texto_tenue);
    }
    // Lo que leen los cubos (lo de las otras caras queda afuera del recorte).
    trazos(esp, prog, |t| {
        let c = color(t.operacion, p);
        let (ax, ay, bx, by) = (e.x(t.a.x.0), e.y(t.a.y.0), e.x(t.b.x.0), e.y(t.b.y.0));
        if t.agujero {
            s.fill_circle(ax, ay, 3, c);
        } else {
            s.draw_line(ax, ay, bx, by, c);
        }
    })
    .ok()
}
