//! El dibujo de los widgets de la lógica (`rustgraph-logica`), **leído de su tensor** (la
//! regla de la lectura): dónde está, si está a la vista, qué renglón está resaltado y cuáles
//! están habilitados. Acá no se decide nada: lo decidieron sus funciones en la vuelta; acá solo
//! se pintan sus capas.

use crate::menu::{pintar_caja_por_capas, MARGEN_OPCION};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_logica::director::medida;
use rustgraph_texto::{dibujar_texto, i64_a_dec};
use rustgraph_logica::tensor::{c0, cn, estado};
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, FOCO, HOVER, NORMAL, PRESIONADO};
use rustgraph_texto::{alto_texto, ancho_texto_con, dibujar_texto_con, Fuente};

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
    match d.widget(e) {
        Some(widget::CAJA) => dibujar_caja(s, p, d, e, t, textos),
        Some(widget::BOTON) => dibujar_boton_con(s, p, d, e, &estilo_boton(p, t.variante(capa::CONTENIDO))),
        Some(widget::ETIQUETA) => dibujar_etiqueta(s, p, d, e),
        Some(widget::CASILLA) => dibujar_casilla_con(s, p, d, e, &estilo_casilla(p, false), &estilo_casilla(p, true)),
        Some(widget::DESLIZADOR) => dibujar_deslizador_con(s, p, d, e, &estilo_riel(p), &estilo_pomo(p)),
        _ => {}
    }
}

/// El lugar del widget, si está a la vista y tiene tamaño.
fn lugar_visible(t: &TensorWidget) -> Option<Rect> {
    let r = rect_de(t.rect(Dir::c0(c0::LUGAR_X)));
    (t.visible() && !r.is_empty()).then_some(r)
}

/// El anillo del foco: 2 px por fuera, del acento mezclado con el fondo.
const fn anillo(p: &Paleta) -> Capa {
    Capa::Borde { grosor: 2, pintura: Pintura::Solido(mezclar(p.acento, p.fondo, 150)), lado: Lado::Fuera }
}

/// En todos los estados.
const SIEMPRE: u8 = NORMAL | HOVER | PRESIONADO | FOCO;

// ── La etiqueta ─────────────────────────────────────────────────────────────

/// La etiqueta: su texto arriba a la izquierda de su lugar. Es Contenido: con esa capa
/// apagada no se ve.
pub fn dibujar_etiqueta<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if t.encendida(capa::CONTENIDO) {
        dibujar_texto(s, r.x, r.y, d.etiqueta(e).unwrap_or(""), p.texto);
    }
}

// ── La casilla ──────────────────────────────────────────────────────────────

/// El lado del cuadrito, a lo sumo.
pub const LADO_CASILLA: u32 = 20;

/// La pila de capas del cuadrito, sin marcar o marcado. Sin marcar: el contorno (Borde) y,
/// con el puntero encima, un relleno suave (Contenido). Marcado: el relleno del acento,
/// más claro con el puntero encima y más oscuro hundido. Los dos: el anillo del foco (Borde).
pub const fn estilo_casilla(p: &Paleta, marcada: bool) -> Estilo {
    if marcada {
        return Estilo::vacio()
            .con(Capa::Relleno(Pintura::Solido(p.acento)), NORMAL | FOCO)
            .con(Capa::Relleno(Pintura::Solido(p.acento_hover())), HOVER)
            .con(Capa::Relleno(Pintura::Solido(p.acento_presionado())), PRESIONADO)
            .con(anillo(p), FOCO);
    }
    Estilo::vacio()
        .con(Capa::Relleno(Pintura::Solido(p.control_hover())), HOVER | PRESIONADO)
        .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(mezclar(p.texto, p.fondo, 90)), lado: Lado::Dentro }, SIEMPRE)
        .con(anillo(p), FOCO)
}

/// La casilla de la entidad `e` con estas pilas de capas (sin marcar y marcada; las de
/// siempre son [`estilo_casilla`]). El cuadrito a la izquierda, centrado a lo alto; marcada,
/// la tilde encima; el texto a su derecha. Marcada es su valor en el máximo (1).
pub fn dibujar_casilla_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, sin_marcar: &Estilo, marcada: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let lado = r.w.min(r.h).min(LADO_CASILLA);
    let cuadro = Rect::new(r.x, r.y + (r.h as i32 - lado as i32) / 2, lado, lado);
    let si = t.valor() == t.rango().1;
    let estado = estado_del_tensor(t);
    s.pintar_estilo(cuadro, lado / 4, &solo_encendidas(if si { marcada } else { sin_marcar }, t), estado);
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    if si {
        Icono::Marca.dibujar(s, cuadro.x + 2, cuadro.y + 2, lado.saturating_sub(4), p.sobre_acento);
    }
    let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
    dibujar_texto(s, r.x + lado as i32 + 8, ty, d.etiqueta(e).unwrap_or(""), p.texto);
}

// ── El deslizador ───────────────────────────────────────────────────────────

/// El diámetro del pomo.
pub const POMO: u32 = 18;

/// El riel: un relleno liso (Contenido).
pub const fn estilo_riel(p: &Paleta) -> Estilo {
    Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.riel())), SIEMPRE)
}

/// El pomo: su sombra (Sombra), el relleno claro (Contenido), un contorno fino (Borde) y el
/// anillo del foco (Borde).
pub const fn estilo_pomo(p: &Paleta) -> Estilo {
    let negro = Rgb::new(0, 0, 0);
    let pomo = if p.oscura { Rgb::new(236, 236, 240) } else { Rgb::new(255, 255, 255) };
    Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 1, blur: 3, spread: 0, color: negro, alpha: 90 }, SIEMPRE)
        .con(Capa::Relleno(Pintura::Solido(pomo)), SIEMPRE)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(mezclar(negro, pomo, 30)), lado: Lado::Dentro }, SIEMPRE)
        .con(anillo(p), FOCO)
}

/// Dónde va el pomo: `riel + (valor − mín) · ancho / rango`, en píxeles enteros.
pub fn pomo_x(t: &TensorWidget) -> i32 {
    let [x, _, w, _] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X));
    let (min, max) = t.rango();
    if max <= min {
        return x.piso() as i32;
    }
    (x + Q64::de_entero((t.valor() - min).mul_div(w, max - min).piso())).piso() as i32
}

/// El deslizador de la entidad `e` con estas pilas de capas (las de siempre son
/// [`estilo_riel`] y [`estilo_pomo`]). El riel es la zona de su capa Contenido (la puso el
/// director al colocarlo); el tramo hasta el pomo, del acento; a la derecha, su nombre y su
/// número.
pub fn dibujar_deslizador_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, riel: &Estilo, pomo: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let z = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
    let tira = Rect::new(z.x, r.y + r.h as i32 / 2 - 2, z.w, 4);
    let px = pomo_x(t);
    let contenido = t.encendida(capa::CONTENIDO);
    if contenido {
        s.pintar_estilo(tira, 2, &solo_encendidas(riel, t), NORMAL);
        let lleno = Rect::new(tira.x, tira.y, (px - tira.x).max(0) as u32, tira.h);
        if !lleno.is_empty() {
            s.fill_rounded_rect(lleno, 2, p.acento);
        }
    }
    let bola = Rect::new(px - POMO as i32 / 2, r.y + (r.h as i32 - POMO as i32) / 2, POMO, POMO);
    s.pintar_estilo(bola, POMO / 2, &solo_encendidas(pomo, t), estado_del_tensor(t));
    if !contenido {
        return;
    }
    let nombre = d.etiqueta(e).unwrap_or("");
    let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
    let tx = z.x + z.w as i32 + 18;
    dibujar_texto(s, tx, ty, nombre, p.texto);
    let mut b = [0u8; 20];
    let n = i64_a_dec(t.valor().piso(), &mut b);
    let numero = core::str::from_utf8(&b[..n]).unwrap_or("");
    dibujar_texto(s, tx + ancho_texto_con(nombre, &Fuente::NORMAL) as i32 + 6, ty, numero, p.texto_tenue);
}

// ── El botón ────────────────────────────────────────────────────────────────

/// El radio de las esquinas del botón.
pub const RADIO_BOTON: u32 = 6;

/// La pila de capas de un botón de esa variante, con los colores de la paleta. Es la de
/// siempre; para otros efectos se arma otra y se dibuja con [`dibujar_boton_con`].
pub const fn estilo_boton(p: &Paleta, v: u8) -> Estilo {
    let blanco = Rgb::new(255, 255, 255);
    let negro = Rgb::new(0, 0, 0);
    let (normal, hover, presionado, foco) = match v {
        variante::SUGERIDO => (p.acento, p.acento_hover(), p.acento_presionado(), mezclar(p.acento, p.fondo, 150)),
        variante::DESTRUCTIVO => (p.destructivo, mezclar(blanco, p.destructivo, 26), mezclar(negro, p.destructivo, 40), mezclar(p.destructivo, p.fondo, 150)),
        _ => (p.control(), p.control_hover(), p.control_presionado(), mezclar(p.acento, p.fondo, 150)),
    };
    let anillo = Capa::Borde { grosor: 2, pintura: Pintura::Solido(foco), lado: Lado::Fuera };
    if v == variante::PLANO {
        // Sin fondo en reposo: solo con el puntero encima o hundido.
        return Estilo::vacio()
            .con(Capa::Relleno(Pintura::Solido(hover)), HOVER)
            .con(Capa::Relleno(Pintura::Solido(presionado)), PRESIONADO)
            .con(anillo, FOCO);
    }
    Estilo::vacio()
        .con(Capa::Relleno(Pintura::Solido(normal)), NORMAL)
        .con(Capa::Relleno(Pintura::Solido(hover)), HOVER)
        .con(Capa::Relleno(Pintura::Solido(presionado)), PRESIONADO)
        .con(anillo, FOCO)
}

/// En qué capa del tensor va una capa de un estilo: la sombra en Sombra; el borde y el anillo
/// en Borde; el resplandor en Brillo; el relleno, el bisel, la sombra de adentro y el ruido en
/// Contenido (son el cuerpo del widget).
pub const fn capa_del_tensor(c: &Capa) -> u8 {
    match c {
        Capa::Sombra { .. } => capa::SOMBRA,
        Capa::Borde { .. } => capa::BORDE,
        Capa::Resplandor { .. } => capa::BRILLO,
        Capa::Relleno(_) | Capa::SombraInterior { .. } | Capa::Biselado { .. } | Capa::Ruido { .. } => capa::CONTENIDO,
    }
}

/// El estilo con solo las capas cuya capa del tensor está encendida (el «ojo»).
pub fn solo_encendidas(e: &Estilo, t: &TensorWidget) -> Estilo {
    let mut r = *e;
    for c in r.capas.iter_mut() {
        if let Some(ce) = c {
            if !t.encendida(capa_del_tensor(&ce.capa)) {
                *c = None;
            }
        }
    }
    r
}

/// El estado para `pintar_estilo`, leído del tensor: hundido, o el puntero encima, o en
/// reposo; y aparte, el foco.
pub const fn estado_del_tensor(t: &TensorWidget) -> u8 {
    let b = t.bits(c0::ESTADO);
    let base = if b & estado::PRESIONADO != 0 {
        PRESIONADO
    } else if b & estado::ENCIMA != 0 {
        HOVER
    } else {
        NORMAL
    };
    if b & estado::FOCO != 0 { base | FOCO } else { base }
}

/// El botón de la entidad `e` con la pila de capas `estilo` (la de siempre es
/// [`estilo_boton`]). Todo sale del tensor: el lugar, si está a la vista, el estado, la
/// variante y qué capas están encendidas. El texto es su etiqueta, en negrita y al medio.
pub fn dibujar_boton_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, estilo: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    if !t.visible() {
        return;
    }
    // 1. El lugar (matriz 0, casillas 8 a 11).
    let r = rect_de(t.rect(Dir::c0(c0::LUGAR_X)));
    if r.is_empty() {
        return;
    }
    // 2. El estado (matriz 0, casilla 15) y las capas encendidas (casilla 12).
    let estado = estado_del_tensor(t);
    s.pintar_estilo(r, RADIO_BOTON, &solo_encendidas(estilo, t), estado);
    // 3. El texto es Contenido: con esa capa apagada no se escribe.
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    let texto = d.etiqueta(e).unwrap_or("");
    let color = match t.variante(capa::CONTENIDO) {
        variante::SUGERIDO | variante::DESTRUCTIVO => p.sobre_acento,
        _ => p.texto,
    };
    let w = ancho_texto_con(texto, &Fuente::NEGRITA) as i32;
    let tx = r.x + (r.w as i32 - w) / 2;
    let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
    dibujar_texto_con(s, tx, ty, texto, &Fuente::NEGRITA, color);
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

    /// El botón leído del tensor da los mismos píxeles que el botón de `rustgraph-widgets`, en
    /// cada variante y cada estado: es el mismo botón, hecho de la otra forma.
    #[test]
    fn el_boton_del_tensor_es_el_de_siempre() {
        use rustgraph_catalogo::variante as v;
        use rustgraph_logica::Suceso;
        use rustgraph_widgets::{Button, Theme, Variante, Widget};
        let q = Q64::de_entero;
        let variantes = [(v::NORMAL, Variante::Normal), (v::SUGERIDO, Variante::Sugerido), (v::DESTRUCTIVO, Variante::Destructivo), (v::PLANO, Variante::Plano)];
        for tema in [Theme::plano_oscuro(), Theme::plano_claro()] {
            let p = tema.paleta;
            for (vt, vw) in variantes {
                // (puntero encima, hundido, foco)
                for (encima, hundido, foco) in [(false, false, false), (true, false, false), (true, true, false), (false, false, true), (true, false, true)] {
                    if vt == v::PLANO && !encima && foco {
                        continue; // el plano de antes no mostraba el foco en reposo; este sí
                    }
                    let mut r: Relaciones<1, 1> = Relaciones::nueva();
                    r.agregar(widget::BOTON, "Guardar", Lugar::En([q(30), q(20), q(140), q(40)]), "guardar").unwrap();
                    r.variante(vt).unwrap();
                    let app = Aplicacion { funciones: &["guardar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(200), q(80)] };
                    let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                    let (x, y) = if encima { (100, 40) } else { (5, 5) };
                    d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
                    if hundido {
                        d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
                    }
                    if foco {
                        assert!(d.enfocar(0));
                    }
                    let mut a = std::vec![0u32; 200 * 80];
                    let mut b = std::vec![0u32; 200 * 80];
                    // SAFETY: los dos buffers miden 200 × 80 y viven mientras se usan las vistas.
                    let (sa, sb) = unsafe { (Surface::new(a.as_mut_ptr(), 200, 80, 200, 16, 8, 0), Surface::new(b.as_mut_ptr(), 200, 80, 200, 16, 8, 0)) };
                    sa.fill_rect(Rect::new(0, 0, 200, 80), p.fondo);
                    sb.fill_rect(Rect::new(0, 0, 200, 80), p.fondo);
                    dibujar(&sa, &p, &d, 0, &[]);
                    let mut boton = Button::nuevo("Guardar", Rect::new(30, 20, 140, 40)).con_variante(vw);
                    boton.hover = encima;
                    boton.presionado = hundido;
                    boton.focus = foco;
                    boton.draw(&sb, &tema);
                    assert!(a == b, "variante {vt}, encima {encima}, hundido {hundido}, foco {foco}: no da lo mismo");
                }
            }
        }
    }

    /// Un clic: se hunde al apretar, avisa al soltar encima y la app corre su función; soltar
    /// afuera no toca. Tab le da el foco y Enter lo toca.
    #[test]
    fn el_boton_se_hunde_avisa_y_se_toca_con_enter() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 1> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Cancelar", Lugar::En([q(0), q(0), q(100), q(30)]), "cancelar").unwrap();
        r.agregar(widget::BOTON, "Guardar", Lugar::En([q(120), q(0), q(100), q(30)]), "guardar").unwrap();
        let app = Aplicacion { funciones: &["cancelar", "guardar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(100)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        let est = |d: &Director<[TensorWidget; 2], 2, 1>, e: u8| d.tensor(e).unwrap().bits(c0::ESTADO);
        assert!(d.tensor(0).unwrap().visible(), "el botón nace a la vista");
        d.vuelta(&Entrada::en(150, 10, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(150, 10, Suceso::Clic), 0);
        assert!(s.tomado && s.funciones().is_empty(), "apretar lo hunde, todavía no toca");
        assert_ne!(est(&d, 1) & estado::PRESIONADO, 0);
        let s = d.vuelta(&Entrada::en(150, 10, Suceso::Suelto), 0);
        assert_eq!(s.funciones(), &[1], "soltar encima corre «guardar»");
        assert_eq!(est(&d, 1) & estado::PRESIONADO, 0, "y se levanta");
        // Apretar y soltar afuera: se levanta sin tocar.
        d.vuelta(&Entrada::en(150, 10, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(150, 90, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(150, 90, Suceso::Suelto), 0);
        assert!(s.funciones().is_empty() && est(&d, 1) & estado::PRESIONADO == 0);
        // Tab: el primero; Tab: el segundo; Enter lo toca.
        let s = d.vuelta(&Entrada::en(150, 90, Suceso::Tecla(codigo::TAB)), 0);
        assert!(s.tomado && est(&d, 0) & estado::FOCO != 0);
        d.vuelta(&Entrada::en(150, 90, Suceso::Tecla(codigo::TAB)), 0);
        assert!(est(&d, 0) & estado::FOCO == 0 && est(&d, 1) & estado::FOCO != 0);
        let s = d.vuelta(&Entrada::en(150, 90, Suceso::Tecla(codigo::ENTER)), 0);
        assert_eq!(s.funciones(), &[1], "Enter con el foco corre «guardar»");
        // Esc no es del botón: la app lo ve.
        let s = d.vuelta(&Entrada::en(150, 10, Suceso::Tecla(codigo::ESC)), 0);
        assert!(!s.tomado);
    }

    /// Pinta un widget del tensor y uno de antes sobre el mismo fondo: `true` si dan lo mismo.
    fn iguales<S, const R: usize, const O: usize>(p: &Paleta, d: &Director<S, R, O>, viejo: &dyn Fn(&Surface)) -> bool
    where
        S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
    {
        let (w, h) = (360u32, 80u32);
        let mut a = std::vec![0u32; (w * h) as usize];
        let mut b = std::vec![0u32; (w * h) as usize];
        // SAFETY: los dos buffers miden w × h y viven mientras se usan las vistas.
        let (sa, sb) = unsafe { (Surface::new(a.as_mut_ptr(), w, h, w, 16, 8, 0), Surface::new(b.as_mut_ptr(), w, h, w, 16, 8, 0)) };
        sa.fill_rect(Rect::new(0, 0, w, h), p.fondo);
        sb.fill_rect(Rect::new(0, 0, w, h), p.fondo);
        dibujar(&sa, p, d, 0, &[]);
        viejo(&sb);
        a == b
    }

    /// La etiqueta, la casilla y el deslizador leídos del tensor dan los mismos píxeles que los
    /// de `rustgraph-widgets`, en cada estado y con los dos temas.
    #[test]
    fn la_etiqueta_la_casilla_y_el_deslizador_del_tensor_son_los_de_siempre() {
        use rustgraph_logica::Suceso;
        use rustgraph_widgets::{Checkbox, Label, Slider, Theme, Widget};
        let q = Q64::de_entero;
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(360), q(80)] };
        for tema in [Theme::plano_oscuro(), Theme::plano_claro()] {
            let p = tema.paleta;
            // La etiqueta.
            let mut r: Relaciones<1, 1> = Relaciones::nueva();
            r.agregar(widget::ETIQUETA, "Velocidad de avance", Lugar::En([q(12), q(20), q(200), q(20)]), "").unwrap();
            let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            let l = Label::nuevo("l", Rect::new(12, 20, 200, 20), "Velocidad de avance");
            assert!(iguales(&p, &d, &|s| l.draw(s, &tema)), "la etiqueta");
            // La casilla: marcada o no, con el puntero encima o no, con el foco o no.
            for (marcada, encima, foco) in [(false, false, false), (false, true, false), (true, false, false), (true, true, false), (false, false, true), (true, true, true)] {
                let mut r: Relaciones<1, 1> = Relaciones::nueva();
                r.agregar(widget::CASILLA, "Rejilla", Lugar::En([q(12), q(20), q(160), q(28)]), "").unwrap();
                if marcada {
                    r.valor(Q64::UNO).unwrap();
                }
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let (x, y) = if encima { (60, 30) } else { (300, 70) };
                d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
                if foco {
                    assert!(d.enfocar(0));
                }
                let mut c = Checkbox::nuevo("Rejilla", Rect::new(12, 20, 160, 28));
                (c.marcado, c.hover, c.focus) = (marcada, encima, foco);
                assert!(iguales(&p, &d, &|s| c.draw(s, &tema)), "la casilla: marcada {marcada}, encima {encima}, foco {foco}");
            }
            // El deslizador: en el mínimo, en el medio, en el máximo; con el puntero y el foco.
            for (valor, encima, foco) in [(0u32, false, false), (37, false, false), (250, true, false), (250, false, true), (90, true, true)] {
                let mut r: Relaciones<1, 1> = Relaciones::nueva();
                r.agregar(widget::DESLIZADOR, "Zoom", Lugar::En([q(12), q(20), q(320), q(30)]), "").unwrap();
                r.rango(q(0), q(250)).unwrap();
                r.valor(q(valor as i64)).unwrap();
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let (x, y) = if encima { (20, 35) } else { (350, 75) };
                d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
                if foco {
                    assert!(d.enfocar(0));
                }
                let mut v = Slider::nuevo("Zoom", Rect::new(12, 20, 320, 30), 0, 250);
                (v.valor, v.hover, v.focus) = (valor, encima, foco);
                assert!(iguales(&p, &d, &|s| v.draw(s, &tema)), "el deslizador: valor {valor}, encima {encima}, foco {foco}");
                let riel = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
                assert_eq!((riel[0] as i32, riel[2] as i32), v.riel(Rect::new(12, 20, 320, 30)), "el mismo riel");
            }
        }
    }

    /// La casilla se da vuelta con un clic o con Espacio y avisa; el deslizador sigue al clic, al
    /// arrastre (aunque salga) y a las flechas, sin salirse del rango; moverse sin apretar no lo
    /// cambia.
    #[test]
    fn la_casilla_y_el_deslizador_cambian_y_avisan() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 1> = Relaciones::nueva();
        r.agregar(widget::CASILLA, "Rejilla", Lugar::En([q(0), q(0), q(160), q(28)]), "rejilla").unwrap();
        r.agregar(widget::DESLIZADOR, "Zoom", Lugar::En([q(0), q(40), q(320), q(30)]), "zoom").unwrap();
        r.rango(q(10), q(110)).unwrap();
        let app = Aplicacion { funciones: &["rejilla", "zoom"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(100)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        // La casilla.
        assert_eq!(d.valor(0), Some(q(0)));
        d.vuelta(&Entrada::en(5, 10, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(5, 10, Suceso::Clic), 0);
        assert!(s.tomado);
        assert_eq!((s.funciones(), d.valor(0)), (&[0u16][..], Some(q(1))), "un clic la marca y corre «rejilla»");
        let s = d.vuelta(&Entrada::en(5, 10, Suceso::Tecla(codigo::ESPACIO)), 0);
        assert!(!s.tomado && d.valor(0) == Some(q(1)), "sin el foco, Espacio es de la app");
        assert!(d.enfocar(0));
        let s = d.vuelta(&Entrada::en(5, 10, Suceso::Tecla(codigo::ESPACIO)), 0);
        assert!(s.tomado && d.valor(0) == Some(q(0)) && s.funciones() == [0]);
        let s = d.vuelta(&Entrada::en(5, 10, Suceso::Tecla(codigo::ENTER)), 0);
        assert!(!s.tomado, "Enter no es de la casilla");
        // El deslizador: el riel va de x = 10 a x = 10 + ancho.
        let [rx, _, rw, _] = d.tensor(1).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        d.vuelta(&Entrada::en(rx + rw / 2, 55, Suceso::Movio), 0);
        assert_eq!(d.valor(1), Some(q(10)), "pasar por encima no lo cambia");
        let s = d.vuelta(&Entrada::en(rx + rw / 2, 55, Suceso::Clic), 0);
        assert_eq!((s.funciones(), d.valor(1)), (&[1u16][..], Some(q(10 + 100 * (rw / 2) / rw))));
        // Arrastrar hasta afuera: llega al máximo y el suceso sigue siendo suyo.
        let s = d.vuelta(&Entrada::en(rx + rw + 300, 99, Suceso::Movio), 0);
        assert!(s.tomado && d.valor(1) == Some(q(110)));
        d.vuelta(&Entrada::en(rx + rw + 300, 99, Suceso::Suelto), 0);
        let s = d.vuelta(&Entrada::en(rx - 50, 99, Suceso::Movio), 0);
        assert!(!s.tomado && d.valor(1) == Some(q(110)), "soltado, ya no lo sigue");
        // Las flechas con el foco: de a un décimo del rango, sin pasarse.
        assert!(d.enfocar(1));
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::DERECHA)), 0);
        assert_eq!(d.valor(1), Some(q(110)), "en el máximo no sube");
        let s = d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::IZQUIERDA)), 0);
        assert!(s.tomado && d.valor(1) == Some(q(100)) && s.funciones() == [1]);
        // La app pone el valor: dentro del rango sí, afuera no; la etiqueta no lleva valor.
        assert!(d.poner_valor(1, q(42)) && d.valor(1) == Some(q(42)));
        assert!(!d.poner_valor(1, q(111)) && !d.poner_valor(0, q(2)));
        assert!(!d.poner_valor(5, q(0)));
    }

    fn pintar_fondo(p: &Paleta) -> u32 {
        let mut px = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, 1, 1), p.vista);
        px[0]
    }
}
