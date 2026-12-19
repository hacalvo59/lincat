//! El dibujo de los widgets de la lógica (`rustgraph-logica`), **leído de su tensor** (la
//! regla de la lectura): dónde está, si está a la vista, qué renglón está resaltado y cuáles
//! están habilitados. Acá no se decide nada: lo decidieron sus funciones en la vuelta; acá solo
//! se pintan sus capas.

use crate::menu::{pintar_caja_por_capas, MARGEN_OPCION};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_logica::director::medida;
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
        _ => {}
    }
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

    fn pintar_fondo(p: &Paleta) -> u32 {
        let mut px = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, 1, 1), p.vista);
        px[0]
    }
}
