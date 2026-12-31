//! El dibujo de los widgets de la lógica (`rustgraph-logica`), **leído de su tensor** (la
//! regla de la lectura): dónde está, si está a la vista, qué renglón está resaltado y cuáles
//! están habilitados. Acá no se decide nada: lo decidieron sus funciones en la vuelta; acá solo
//! se pintan sus capas.

use crate::menu::{pintar_caja_por_capas, MARGEN_OPCION};
use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{letra_sobre, mezclar, rgb_de, Icono, Paleta};
use rustgraph_catalogo::{capa, variante, widget};
use rustgraph_logica::director::medida;
use rustgraph_texto::{dibujar_texto, i64_a_dec};
use rustgraph_logica::tensor::{c0, cn, estado, ALTO_RAYA};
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
    let propia = paleta_de(p, t);
    let p = &propia;
    match d.widget(e) {
        Some(widget::CAJA) => dibujar_caja(s, p, d, e, t, textos),
        Some(widget::BOTON) => dibujar_boton_con(s, p, d, e, &estilo_boton_tensor(p, t)),
        Some(widget::ETIQUETA) => dibujar_etiqueta(s, p, d, e, textos),
        Some(widget::CASILLA) if d.tensor(e).is_some_and(crate::interruptor::es_encendido) => crate::interruptor::dibujar_encendido(s, p, d, e),
        Some(widget::CASILLA) => dibujar_casilla_con(s, p, d, e, &estilo_casilla(p, false), &estilo_casilla(p, true)),
        Some(widget::DESLIZADOR) if d.tensor(e).is_some_and(crate::fader::es_fader) => crate::fader::dibujar_fader(s, p, d, e, textos),
        Some(widget::DESLIZADOR) if d.tensor(e).is_some_and(crate::jog::es_jog) => crate::jog::dibujar_jog(s, p, d, e, textos),
        Some(widget::DESLIZADOR) => dibujar_deslizador_con(s, p, d, e, &estilo_riel(p), &estilo_pomo(p)),
        Some(widget::DESPLEGABLE) => dibujar_desplegable_con(s, p, d, e, &estilo_boton(p, variante::NORMAL), &estilo_lista(p)),
        Some(widget::MENU) => dibujar_menu_con(s, p, d, e, &estilo_boton(p, variante::NORMAL), &estilo_lista(p)),
        Some(widget::PANEL) => dibujar_fondo_con(s, d, e, RADIO_PANEL, &estilo_panel_de(p, t.color().map_or(p.vista, rgb_de))),
        Some(widget::GRILLA) => dibujar_fondo_con(s, d, e, RADIO_BOTON, &estilo_panel_de(p, t.color().map_or(p.vista, rgb_de))),
        Some(widget::DESPLAZABLE) => dibujar_desplazable_con(s, p, d, e, &estilo_panel(p)),
        Some(widget::VENTANA) => dibujar_ventana_con(s, p, d, e, &estilo_ventana(p)),
        Some(widget::CONTEXTUAL) => dibujar_contextual(s, p, d, e, textos, &SinRenglones),
        Some(widget::BARRA) => dibujar_barra(s, p, d, e),
        Some(widget::TITULO) => dibujar_titulo_partes(s, p, d, e, textos, true, true),
        Some(widget::HERRAMIENTAS) => dibujar_herramientas(s, p, d, e),
        Some(widget::HERRAMIENTA) => dibujar_herramienta(s, p, d, e, &SinRenglones),
        Some(widget::COLUMNA) => {}
        Some(widget::SEPARADOR) => dibujar_separador(s, p, d, e),
        Some(widget::DIALOGO | widget::PEDIR) => {}
        Some(widget::CAMPO) => dibujar_campo(s, p, d, e),
        Some(widget::LINEA) => dibujar_linea(s, p, d, e),
        Some(widget::PROGRESO) => dibujar_progreso(s, p, d, e),
        Some(widget::MEDIDOR) => crate::medidores::dibujar_medidor(s, p, d, e, textos),
        Some(widget::NIVEL) => crate::medidores::dibujar_nivel(s, p, d, e),
        Some(widget::INDICADOR) => crate::medidores::dibujar_indicador(s, p, d, e, textos),
        Some(widget::VUMETRO) => crate::medidores::dibujar_vumetro(s, p, d, e, textos),
        Some(widget::GRAFICO) => crate::graficos::dibujar_grafico(s, p, d, e, textos, None),
        Some(widget::DONA) => crate::graficos::dibujar_dona(s, p, d, e, textos),
        Some(widget::BRAZO) => crate::brazo::dibujar_brazo(s, p, d, e),
        Some(widget::DIVISOR) => dibujar_divisor(s, p, d, e),
        Some(widget::GLOBO | widget::VISTA | widget::ARCHIVOS) => {}
        _ => {}
    }
}

/// La paleta con que se dibuja el widget: la del tema, o con el color propio del widget
/// (`.color(c)`) en lugar del acento.
fn paleta_de(p: &Paleta, t: &TensorWidget) -> Paleta {
    t.color().map_or(*p, |c| p.con_acento(rgb_de(c)))
}

/// Los renglones de la app (los títulos de las pestañas): el texto del renglón `k` de la
/// entidad `e`. Los da la app al dibujar; el director solo guardó cuántos son y cuánto mide
/// cada uno.
pub trait Renglones {
    fn texto(&self, e: u8, k: usize) -> &str;
    /// El ícono propio del renglón (el árbol: un cangrejo para los `.rs`); `None`: el de
    /// siempre (carpeta o documento).
    fn icono(&self, _e: u8, _k: usize) -> Option<Icono> {
        None
    }
    /// La marca del renglón (el árbol: el estado de git de un archivo).
    fn marca(&self, _e: u8, _k: usize) -> crate::arbol::Marca {
        crate::arbol::Marca::NINGUNA
    }
    /// El árbol: la fila va resaltada como la elegida (la app lleva varias elegidas a la vez).
    fn resaltada(&self, _e: u8, _k: usize) -> bool {
        false
    }
    /// El árbol: el ícono de la fila lo dibuja la app (`dibujar_icono(e, k, …)`), no el del
    /// catálogo.
    fn icono_de_la_app(&self, _e: u8, _k: usize) -> bool {
        false
    }
    /// El árbol y la lista: una nota corta a la derecha de la fila, tenue (lo que está oculto,
    /// bloqueado…; en la lista, en letra chica: el atajo de una orden).
    fn nota(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    /// La lista: un texto corto antes del de la fila, tenue, en una columna de
    /// [`ANCHO_ANTES`] píxeles con una sangría (el número de la línea de un resultado). Las filas
    /// sin él empiezan en el borde.
    fn antes(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    /// La lista `e`: el ancho de la columna de [`antes`](Renglones::antes), si la app lo elige
    /// (el nombre de un menú es más largo que un número de línea).
    fn ancho_antes(&self, _e: u8) -> i32 {
        ANCHO_ANTES
    }
    /// La lista: los bytes del texto de la fila que van marcados, sobre una caja del acento (lo
    /// encontrado en una búsqueda). `None`: nada marcado.
    fn marcado(&self, _e: u8, _k: usize) -> Option<(usize, usize)> {
        None
    }
    /// La etiqueta `e`: el color de su texto, si la app lo elige (un aviso en rojo, lo que está
    /// en marcha en el acento); `None`: el de su variante. La letra sigue siendo la de la
    /// variante. En el cartel es el color del fondo (un aviso en rojo), y el texto va blanco o
    /// negro según cuál se lea mejor encima.
    fn color(&self, _e: u8) -> Option<Rgb> {
        None
    }
    /// El contenido de la vista `e` (el editor, la terminal), en su lugar `r`: lo dibuja su
    /// módulo, que es de la app (`editor.dibujar(s, p, r, ahora)`). Se llama en su turno, en el
    /// orden de la tabla, así lo que va encima (un menú, un diálogo) la tapa.
    fn dibujar_vista(&self, _e: u8, _s: &Surface, _p: &Paleta, _r: Rect) {}
    /// El dibujo de la opción `k` (en el orden de la tabla) del menú contextual `e` que lleva
    /// dibujos (`con_iconos`), con el centro en (`cx`, `cy`) y `lado` píxeles: la base en el
    /// color `base` y lo que resalta en `acento` (los dos cambian bajo el puntero).
    fn dibujar_icono(&self, _e: u8, _k: usize, _s: &Surface, _cx: i32, _cy: i32, _lado: u32, _base: Rgb, _acento: Rgb) {}
    /// El gráfico que corre `e`: los valores de antes (el último a la derecha). `None`: sin
    /// línea, queda la cara y el número. Desde la versión 24.
    fn serie(&self, _e: u8) -> Option<crate::graficos::Serie<'_>> {
        None
    }
}

/// Sin renglones de la app.
pub struct SinRenglones;

impl Renglones for SinRenglones {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
}

/// Los mismos textos para cualquier entidad (cuando hay un solo widget con renglones).
impl Renglones for &[&str] {
    fn texto(&self, _e: u8, k: usize) -> &str {
        self.get(k).copied().unwrap_or("")
    }
}

/// Dibuja todos los widgets en el orden de la tabla (lo de afuera antes que lo de adentro) y
/// al final las listas abiertas, la ayuda de la herramienta bajo el puntero y los menús
/// contextuales, que van encima de todo.
pub fn dibujar_todos<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    dibujar_todos_con(s, p, d, textos, &SinRenglones);
}

/// Lo mismo que [`dibujar_todos`], con los renglones de la app (los títulos de las pestañas).
///
/// Un widget corrido (`Director::transformar` con solo un corrimiento) se dibuja corrido, en el
/// mismo pase. Uno girado o agrandado no se dibuja acá: lo gira y lo estira el compositor, con
/// su capa (`compositor::DelCatalogo`), sin volver a dibujarlo.
pub fn dibujar_todos_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    for pase in Pase::TODOS {
        for e in 0..d.len() as u8 {
            if let Some(sv) = vista_de(s, d, e) {
                dibujar_pase(&sv, p, d, e, textos, renglones, pase);
            }
        }
    }
}

/// Solo lo de abajo de cada widget, sin lo que flota (listas, ayudas, contextuales, globos,
/// diálogos): para la app que dibuja otras cosas entre lo de abajo y lo que flota (la barra de
/// menús, con el resto de la pantalla encima, y sus listas después: [`dibujar_listas`]).
pub fn dibujar_widgets<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    dibujar_un_pase(s, p, d, textos, &SinRenglones, Pase::Widgets);
}

/// Lo mismo que [`dibujar_widgets`], con los renglones de la app (los dibujos de los botones de
/// la cinta, que hace la app).
pub fn dibujar_widgets_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    for e in 0..d.len() as u8 {
        if let Some(sv) = vista_de(s, d, e) {
            dibujar_pase(&sv, p, d, e, textos, renglones, Pase::Widgets);
        }
    }
}

/// Solo las listas abiertas (y las ayudas) de todos los widgets: lo que flota encima de lo que
/// dibujó [`dibujar_widgets`].
pub fn dibujar_listas<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    dibujar_un_pase(s, p, d, textos, &SinRenglones, Pase::Listas);
}

/// Como [`dibujar_listas`], con los renglones de la app (las opciones de una desplegable que
/// las toma de la app; desde la versión 20).
pub fn dibujar_listas_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    dibujar_un_pase(s, p, d, textos, renglones, Pase::Listas);
}

fn dibujar_un_pase<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, textos: &[&str], renglones: &dyn Renglones, pase: Pase)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    for e in 0..d.len() as u8 {
        if let Some(sv) = vista_de(s, d, e) {
            dibujar_pase(&sv, p, d, e, textos, renglones, pase);
        }
    }
}

/// El widget `e` entero (su lista, su ayuda, su globo o su diálogo incluidos), sin su
/// transformación: lo que va en su capa del compositor.
pub fn dibujar_uno_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    for pase in Pase::TODOS {
        dibujar_pase(s, p, d, e, textos, renglones, pase);
    }
}

/// La vista donde se dibuja el widget `e` en el pase directo: corrida si tiene un corrimiento;
/// `None` si gira o se agranda (eso es del compositor).
fn vista_de<S, const R: usize, const O: usize>(s: &Surface, d: &Director<S, R, O>, e: u8) -> Option<Surface>
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::transformacion as tf;
    let t = d.tensor(e)?;
    if tf::gira_o_escala(t) {
        return None;
    }
    let (dx, dy) = tf::corrimiento(t);
    Some(if dx == Q64::CERO && dy == Q64::CERO { *s } else { s.trasladada(dx.redondear() as i32, dy.redondear() as i32) })
}

/// Los pases del dibujo, de abajo arriba: lo de cada widget; las listas abiertas y la ayuda;
/// los menús contextuales; los globos; los diálogos.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Pase {
    Widgets,
    Listas,
    Contextuales,
    Globos,
    Dialogos,
}

impl Pase {
    const TODOS: [Pase; 5] = [Pase::Widgets, Pase::Listas, Pase::Contextuales, Pase::Globos, Pase::Dialogos];
}

/// Lo de abajo de cada widget (el pase de los widgets).
#[allow(clippy::too_many_arguments)]
fn dibujar_pase_widgets<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], renglones: &dyn Renglones, w: Option<u8>, t: Option<&TensorWidget>)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    match (w, t) {
        (Some(widget::PESTANAS), _) => dibujar_pestanas(s, p, d, e, renglones),
        (Some(widget::LISTA), _) => dibujar_lista_app(s, p, d, e, renglones),
        (Some(widget::ARBOL), _) => dibujar_arbol(s, p, d, e, renglones),
        (Some(widget::VISTA), Some(t)) => {
            if let Some(r) = lugar_visible(t).filter(|_| t.encendida(capa::CONTENIDO)) {
                renglones.dibujar_vista(e, s, p, r);
            }
        }
        // La desplegable y el menú, sin su lista (va después).
        (Some(widget::DESPLEGABLE), Some(t)) => dibujar_desplegable_partes(s, p, d, e, t, &estilo_boton(p, variante::NORMAL), &estilo_lista(p), true, false, renglones),
        (Some(widget::MENU), Some(t)) => dibujar_menu_partes(s, p, d, e, t, &estilo_boton(p, variante::NORMAL), &estilo_lista(p), true, false),
        (Some(widget::CONTEXTUAL), _) => {}
        (Some(widget::HERRAMIENTA), _) => dibujar_herramienta(s, p, d, e, renglones),
        (Some(widget::TITULO), _) => dibujar_titulo_partes(s, p, d, e, textos, true, false),
        (Some(widget::ETIQUETA), _) => dibujar_etiqueta_con_color(s, p, d, e, textos, renglones.color(e)),
        (Some(widget::GRAFICO), _) => crate::graficos::dibujar_grafico(s, p, d, e, textos, renglones.serie(e)),
        _ => dibujar(s, p, d, e, textos),
    }
}

/// Lo del widget `e` que va en el pase `pase`.
fn dibujar_pase<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], renglones: &dyn Renglones, pase: Pase)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let (w, t) = (d.widget(e), d.tensor(e));
    let propia = t.map_or(*p, |t| paleta_de(p, t));
    let p = &propia;
    // La luz que corre por el borde (capa Resaltado), encima del widget, después de pintarlo.
    if pase == Pase::Widgets {
        dibujar_pase_widgets(s, p, d, e, textos, renglones, w, t);
        crate::luz_borde::dibujar_luz_que_corre(s, d, e);
        return;
    }
    match pase {
        Pase::Widgets => {}
        Pase::Listas => match (w, t) {
            (Some(widget::DESPLEGABLE), Some(t)) => dibujar_desplegable_partes(s, p, d, e, t, &estilo_boton(p, variante::NORMAL), &estilo_lista(p), false, true, renglones),
            (Some(widget::MENU), Some(t)) => dibujar_menu_partes(s, p, d, e, t, &estilo_boton(p, variante::NORMAL), &estilo_lista(p), false, true),
            (Some(widget::TITULO), _) => dibujar_titulo_partes(s, p, d, e, textos, false, true),
            (Some(widget::HERRAMIENTA), _) => dibujar_ayuda(s, p, d, e, renglones),
            _ => {}
        },
        Pase::Contextuales => {
            if w == Some(widget::CONTEXTUAL) {
                dibujar_contextual(s, p, d, e, textos, renglones);
            }
        }
        // Los globos, encima de lo que explican (y debajo de un diálogo abierto).
        Pase::Globos => {
            if w == Some(widget::GLOBO) {
                dibujar_globo(s, p, d, e);
            }
        }
        // Los diálogos, encima de todo (oscurecen lo de atrás).
        Pase::Dialogos => match (w, t) {
            (Some(widget::DIALOGO | widget::PEDIR), _) => dibujar_dialogo(s, p, d, e, textos, renglones),
            (Some(widget::ARCHIVOS), Some(t)) => {
                if let Some(r) = lugar_visible(t).filter(|_| t.encendida(capa::CONTENIDO)) {
                    renglones.dibujar_vista(e, s, p, r);
                }
            }
            _ => {}
        },
    }
}

// ── El progreso, el divisor y el globo ──────────────────────────────────────

/// El progreso de la entidad `e`, leído del tensor: en el Contenido, la barra entera y el tramo
/// hecho (lo que va de su valor desde el mínimo, sobre el rango), en acento.
pub fn dibujar_progreso<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    let (min, max) = t.rango();
    let hecho = (t.valor() - min).piso().max(0) as u64;
    crate::aviso::dibujar_progreso(s, p, r, hecho, (max - min).piso().max(0) as u64);
}

/// El divisor de la entidad `e`, leído del tensor: en el Contenido, la raya (del color del
/// fondo) con su línea del medio, del borde o, mientras se arrastra, del acento.
pub fn dibujar_divisor<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::divisor as dv;
    let Some(t) = d.tensor(e) else { return };
    if lugar_visible(t).is_none() || !t.encendida(capa::CONTENIDO) {
        return;
    }
    let [x, y, w, h] = dv::partes(t)[1];
    let m = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    s.fill_rect(m, p.fondo);
    let linea = if dv::horizontal(t) { Rect::new(m.x, m.y + m.h as i32 / 2, m.w, 1) } else { Rect::new(m.x + m.w as i32 / 2, m.y, 1, m.h) };
    s.fill_rect(linea, if dv::arrastrando(t) { p.acento } else { p.borde() });
}

/// El globo de la entidad `e`, leído del tensor: abierto (el puntero quieto sobre su lugar),
/// el cartelito con su etiqueta debajo del puntero (o arriba, si no entra), sin salirse de la
/// pantalla. Se dibuja al final del cuadro.
pub fn dibujar_globo<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    if !t.visible() || !t.encendida(capa::CONTENIDO) || t.bits(c0::ESTADO) & estado::ABIERTO == 0 {
        return;
    }
    let (x, y) = rustgraph_logica::globo::punto(t);
    crate::aviso::dibujar_aviso(s, p, motor::Point2D::new(x as i32, y as i32), d.etiqueta(e).unwrap_or(""), s.bounds(), &Fuente::PEQUENA);
}

// ── El campo de texto ───────────────────────────────────────────────────────

/// El campo de texto de la entidad `e`: el campo de siempre, armado con lo que guarda el tensor
/// (el texto, el cursor, la selección, lo corrido, el modo y el foco), lo pinta entero en el
/// Contenido (la caja con su anillo, el texto, la selección, el cursor y, vacío y sin foco, su
/// etiqueta como marcador). El cursor parpadea según el momento de la última vuelta. No escribe
/// nada: la vista ya la acomodó la vuelta.
pub fn dibujar_campo<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    let mut c = rustgraph_logica::campo::campo(t);
    c.dibujar(s, p, r, t.entero_cn(cn::ULTIMO_NS).max(0) as u64, d.etiqueta(e).unwrap_or(""));
}

/// El campo de una línea de la entidad `e`, leído del tensor: el `CampoLinea` de siempre armado
/// con lo que guarda (el texto con acentos y eñes, el cursor, el modo; el foco, del estado), con
/// su etiqueta como lo que se ve vacío. Todo en el Contenido.
pub fn dibujar_linea<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    rustgraph_logica::linea::linea(t).dibujar(s, p, r, d.etiqueta(e).unwrap_or(""));
}

// ── El diálogo ──────────────────────────────────────────────────────────────

/// El diálogo de la entidad `e`, leído del tensor (abierto, la caja en la `ZONA`); el texto lo
/// da la app (`renglones.texto(e, 0)`, el mismo que dio a `abrir_dialogo`). Sombra: su lugar
/// oscurecido (cada píxel mezclado con negro) y la sombra de la caja. Contenido: la caja, el
/// ícono (el de su fila; sin ninguno, el de información; el de advertencia va con el color de
/// lo destructivo), el título (su etiqueta, o el que da la app en `renglones.texto(e, 1)` si
/// no está vacío: el que cambia, como «Error» o «Guardado»), la «×», el texto y los botones (el marcado, del
/// acento). Borde: el contorno de la caja. Resaltado: la «×» y el botón bajo el puntero. El que
/// pide un texto suma su campo entre el texto y los botones, en el Contenido (el campo de
/// siempre, armado con lo que guarda el tensor, siempre con el foco y sin marcador).
pub fn dibujar_dialogo<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::dialogo as dl;
    let Some(t) = d.tensor(e) else { return };
    let Some(lugar) = lugar_visible(t) else { return };
    let (contenido, sombra, borde, resaltado) = (t.encendida(capa::CONTENIDO), t.encendida(capa::SOMBRA), t.encendida(capa::BORDE), t.encendida(capa::RESALTADO));
    let s = &s.con_recorte(lugar);
    let negro = Rgb::new(0, 0, 0);
    if sombra {
        let b = s.bounds();
        for y in b.y..b.y + b.h as i32 {
            for x in b.x..b.x + b.w as i32 {
                s.blend_pixel(x, y, negro, 110);
            }
        }
    }
    let r4 = |r: [i64; 4]| Rect::new(r[0] as i32, r[1] as i32, r[2].max(0) as u32, r[3].max(0) as u32);
    let caja = r4(dl::caja(t));
    if sombra {
        s.fill_rounded_rect(Rect::new(caja.x + 2, caja.y + 4, caja.w, caja.h), 10, negro);
    }
    if contenido {
        s.fill_rounded_rect(caja, 10, p.fondo);
    }
    if borde {
        s.stroke_rounded_rect(caja, 10, 1, p.borde());
    }
    let relleno = dl::RELLENO as i32;
    let sobre_cerrar = t.bits(c0::ESTADO) & estado::SOBRE_CERRAR != 0;
    let c = r4(dl::cerrar(dl::caja(t)));
    if contenido {
        let n = t.leer(Dir::nueva(capa::CONTENIDO, cn::ICONO)).piso();
        let icono = Icono::de_numero(n as u8).filter(|_| n > 0).unwrap_or(Icono::Info);
        let color = if icono == Icono::Advertencia { p.destructivo } else { p.acento };
        icono.dibujar(s, caja.x + relleno, caja.y + relleno, 22, color);
        let de_la_app = renglones.texto(e, 1);
        let titulo = if de_la_app.is_empty() { d.etiqueta(e).unwrap_or("") } else { de_la_app };
        dibujar_texto_con(s, caja.x + relleno + 30, caja.y + relleno + 2, titulo, &Fuente::NEGRITA, p.texto);
    }
    if resaltado && sobre_cerrar {
        s.fill_rounded_rect(c, 4, mezclar(p.texto, p.fondo, 40));
    }
    if !contenido {
        return;
    }
    Icono::Cerrar.dibujar(s, c.x + 3, c.y + 3, 16, p.texto_tenue);
    let fuente = Fuente::NORMAL;
    let y0 = caja.y + relleno + dl::ALTO_TITULO as i32;
    dl::partir(renglones.texto(e, 0), |k, linea| dibujar_texto_con(s, caja.x + relleno, y0 + k as i32 * dl::ALTO_RENGLON as i32, linea, &fuente, p.texto));
    if d.widget(e) == Some(widget::PEDIR) {
        let mut c = rustgraph_logica::pedir::campo_de(t);
        c.dibujar(s, p, dl::campo(t), t.entero_cn(cn::ULTIMO_NS).max(0) as u64, "");
    }
    let (marcado, encima) = (t.entero(c0::ELEGIDO), t.entero(c0::MARCADO));
    for i in 0..dl::botones(t) {
        let r = r4(dl::boton(dl::caja(t), i));
        let es = i == marcado;
        let fondo = if es { p.acento } else if resaltado && i == encima { p.control_hover() } else { p.control() };
        s.fill_rounded_rect(r, 6, fondo);
        let texto = d.renglon(e, i as usize, textos).map_or("", |g| g.texto);
        let w = ancho_texto_con(texto, &fuente) as i32;
        let color = if es { p.sobre_acento } else { p.texto };
        dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + (dl::ALTO_BOTON as i32 - fuente.alto as i32) / 2, texto, &fuente, color);
    }
}

/// El renglón `k` dentro de `caja`, leído del tensor: el margen, el alto de renglón y las
/// rayas que tiene arriba (la misma cuenta que hacen sus funciones).
/// El renglón `k` de una lista a la vista (el menú contextual: dentro de su lugar), en
/// píxeles: donde la app lo toca en sus pruebas.
pub fn rect_de_renglon(t: &TensorWidget, k: usize) -> Rect {
    rect_renglon(t, rect_de(t.rect(Dir::c0(c0::LUGAR_X))), k)
}

fn rect_renglon(t: &TensorWidget, caja: Rect, k: usize) -> Rect {
    let m = t.leer(Dir::c0(c0::MARGEN)).piso() as i32;
    let alto = t.leer(Dir::c0(c0::ALTO_RENGLON)).piso() as i32;
    let arriba = t.entero(c0::ARRIBA) as i32;
    let hasta = if k >= 127 { u128::MAX } else { (1u128 << (k + 1)) - 1 };
    let rayas = (t.bits(c0::RAYAS) & hasta).count_ones() as i32;
    // Corrida: la lista de la desplegable con más opciones de las que entran.
    let k = k as i32 - corrida(t) as i32;
    Rect::new(caja.x + m, caja.y + arriba + m + k * alto + rayas * ALTO_RAYA as i32, caja.w.saturating_sub(2 * m as u32), alto as u32)
}

/// Desde qué renglón se ve la lista abierta (0 si entran todos).
fn corrida(t: &TensorWidget) -> usize {
    t.entero_cn(cn::DESDE).max(0) as usize
}

/// La raya fina arriba del renglón `r` si la lleva (separa dos grupos), al medio del hueco, a
/// `adentro` píxeles de los costados de la caja.
fn raya_de(s: &Surface, p: &Paleta, t: &TensorWidget, caja: Rect, r: Rect, k: usize, adentro: i32) {
    if k < 128 && t.bits(c0::RAYAS) & (1 << k) != 0 {
        s.fill_rect(Rect::new(caja.x + adentro, r.y - (ALTO_RAYA as i32 + 1) / 2, caja.w.saturating_sub(2 * adentro as u32), 1), p.borde());
    }
}

// ── La lista ────────────────────────────────────────────────────────────────

/// La lista de la entidad `e`, leída del tensor; los textos de las filas los da la app
/// (`renglones`). Contenido: el fondo, la fila elegida (del color de la selección con el foco;
/// sin él, tenue), los textos y, si no entran todas, la barrita que dice cuánto se corrió.
/// Resaltado: la fila bajo el puntero (si no es la elegida). De cada fila, la app puede dar
/// además lo de antes (`Renglones::antes`: tenue, en su columna), lo marcado
/// (`Renglones::marcado`, sobre el acento) y el color del texto (`Renglones::marca`).
pub fn dibujar_lista_app<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::lista as li;
    let Some(t) = d.tensor(e) else { return };
    let Some(area) = lugar_visible(t) else { return };
    let (contenido, resaltado) = (t.encendida(capa::CONTENIDO), t.encendida(capa::RESALTADO));
    let s = &s.con_recorte(area);
    if contenido {
        s.fill_rect(area, p.vista);
    }
    let fuente = Fuente::NORMAL;
    let alto = li::alto_fila(t) as i32;
    let (n, v, desde) = (li::cuantas(t), li::visibles(t), li::desde(t));
    let elegida = t.entero(c0::ELEGIDO);
    let marcada = t.entero(c0::MARCADO);
    let foco = t.bits(c0::ESTADO) & estado::FOCO != 0;
    let dy = (alto - fuente.alto as i32) / 2;
    for i in desde..(desde + v).min(n) {
        let y = area.y + (i - desde) as i32 * alto;
        let r = Rect::new(area.x, y, area.w, alto as u32);
        if contenido {
            let k = i as usize;
            if elegida == i {
                s.fill_rect(r, if foco { p.seleccion() } else { mezclar(p.texto, p.vista, 30) });
            }
            // Lo de antes (tenue, en su columna) corre el texto; lo marcado va sobre el acento.
            let antes = renglones.antes(e, k);
            let mut x = area.x + 8;
            if !antes.is_empty() {
                x += SANGRIA_ANTES;
                dibujar_texto_con(s, x, y + dy, antes, &fuente, p.texto_tenue);
                x += renglones.ancho_antes(e);
            }
            // La nota, chica y tenue, contra el borde derecho (antes de la barrita).
            let nota = renglones.nota(e, k);
            if !nota.is_empty() {
                let chica = Fuente::PEQUENA;
                let xn = area.right() as i32 - 10 - if n > v { 6 } else { 0 } - ancho_texto_con(nota, &chica) as i32;
                dibujar_texto_con(s, xn, y + (alto - chica.alto as i32) / 2, nota, &chica, p.texto_tenue);
            }
            let texto = renglones.texto(e, k);
            if let Some((a, z)) = renglones.marcado(e, k) {
                if let (Some(previo), Some(m)) = (texto.get(..a), texto.get(a..z)) {
                    let xm = x + ancho_texto_con(previo, &fuente) as i32;
                    let caja = Rect::new(xm - 1, y + 2, ancho_texto_con(m, &fuente) + 2, (alto - 4).max(0) as u32);
                    s.fill_rounded_rect(caja, 3, mezclar(p.acento, p.vista, 90));
                }
            }
            dibujar_texto_con(s, x, y + dy, texto, &fuente, renglones.marca(e, k).color.unwrap_or(p.texto));
        }
        if resaltado && elegida != i && marcada == i {
            p.resaltar(s, r, 0);
        }
    }
    if contenido && n > v {
        let (h, v, n, desde) = (area.h as u64, v as u64, n as u64, desde as u64);
        let barra = ((h * v / n) as u32).max(16).min(area.h);
        let y = area.y + ((area.h - barra) as u64 * desde / (n - v)) as i32;
        s.fill_rect(Rect::new(area.x + area.w as i32 - 6, y, 4, barra), mezclar(p.texto, p.vista, 70));
    }
}

// ── El árbol ────────────────────────────────────────────────────────────────

/// El árbol de la entidad `e`, leído del tensor (las filas que se ven, con su nivel); los
/// textos, los íconos propios y las marcas los da la app (`renglones`). Contenido: el fondo;
/// la fila elegida (del color de la selección con el foco; sin él, tenue); mientras se
/// arrastra, el contorno de la carpeta de abajo; por cada fila, corrida según su nivel, el
/// triángulo de la carpeta (abierta o cerrada), su ícono, su texto y la letra de su marca a la
/// derecha; la barrita si no entran todas; y lo que se arrastra, junto al puntero. Resaltado:
/// la fila bajo el puntero (si no se arrastra). Con filas de [`DOS_RENGLONES`] píxeles o más y
/// una nota, el texto va en negrita arriba y la nota debajo, chica y tenue.
pub fn dibujar_arbol<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::arbol as ar;
    use rustgraph_logica::lista as li;
    let Some(t) = d.tensor(e) else { return };
    let Some(area) = lugar_visible(t) else { return };
    let (contenido, resaltado) = (t.encendida(capa::CONTENIDO), t.encendida(capa::RESALTADO));
    let s = &s.con_recorte(area);
    if contenido {
        s.fill_rect(area, p.vista);
    }
    let fuente = Fuente::NORMAL;
    let alto = li::alto_fila(t) as i32;
    let (n, v, desde) = (li::cuantas(t), li::visibles(t), li::desde(t));
    let elegida = t.entero(c0::ELEGIDO);
    let marcada = t.entero(c0::MARCADO);
    let est = t.bits(c0::ESTADO);
    let (foco, arrastrando) = (est & estado::FOCO != 0, est & estado::ARRASTRANDO != 0);
    let sangria = ar::SANGRIA as i32;
    let dy = (alto - fuente.alto as i32) / 2;
    let tenue = mezclar(p.texto, p.vista, 170);
    for i in desde..(desde + v).min(n) {
        let y = area.y + (i - desde) as i32 * alto;
        let r = Rect::new(area.x, y, area.w, alto as u32);
        let nd = ar::fila(t, i);
        let de_la_app = renglones.resaltada(e, i as usize);
        // El color de fondo de la fila (la nota se escribe sobre él).
        let mut fondo = p.vista;
        if elegida == i || de_la_app {
            fondo = if foco || de_la_app { p.seleccion() } else { mezclar(p.texto, p.vista, 30) };
            if contenido {
                s.fill_rect(r, fondo);
            }
        } else if arrastrando && marcada == i && nd.carpeta {
            if contenido {
                s.stroke_rect(r, 1, p.acento);
            }
        } else if resaltado && !arrastrando && marcada == i {
            fondo = mezclar(p.texto, p.vista, 14);
            s.fill_rect(r, fondo);
        }
        if !contenido {
            continue;
        }
        let xi = area.x + nd.nivel as i32 * sangria;
        // Con lugar para dos renglones y una nota: el texto en negrita arriba y la nota debajo,
        // en la letra chica y tenue (los proyectos recientes: el nombre y la ruta).
        let nota = renglones.nota(e, i as usize);
        if alto >= DOS_RENGLONES && !nota.is_empty() {
            let xt = xi + sangria + 20;
            if renglones.icono_de_la_app(e, i as usize) {
                renglones.dibujar_icono(e, i as usize, s, xi + sangria + 8, y + alto / 2, 16, tenue, p.acento);
            } else {
                let icono = renglones.icono(e, i as usize).unwrap_or(if nd.carpeta { Icono::Carpeta } else { Icono::Documento });
                icono.dibujar(s, xi + sangria, y + (alto - 16) / 2, 16, p.acento);
            }
            let marca = renglones.marca(e, i as usize);
            let (fn_, fc) = (&Fuente::NEGRITA, &Fuente::PEQUENA);
            let arriba = y + (alto - fn_.alto as i32 - fc.alto as i32 - 2) / 2;
            dibujar_texto_con(s, xt, arriba, renglones.texto(e, i as usize), fn_, marca.color.unwrap_or(p.texto));
            dibujar_texto_con(s, xt, arriba + fn_.alto as i32 + 2, nota, fc, p.texto_tenue);
            continue;
        }
        if nd.carpeta {
            let tri = if nd.abierta { Icono::TrianguloAbajo } else { Icono::TrianguloDerecha };
            tri.dibujar(s, xi, y + (alto - 16) / 2, 16, tenue);
        }
        if renglones.icono_de_la_app(e, i as usize) {
            renglones.dibujar_icono(e, i as usize, s, xi + sangria + 8, y + alto / 2, 16, tenue, p.acento);
        } else {
            let propio = renglones.icono(e, i as usize);
            let icono = propio.unwrap_or(if nd.carpeta { Icono::Carpeta } else { Icono::Documento });
            icono.dibujar(s, xi + sangria, y + (alto - 16) / 2, 16, if nd.carpeta || propio.is_some() { p.acento } else { tenue });
        }
        let marca = renglones.marca(e, i as usize);
        dibujar_texto_con(s, xi + sangria + 20, y + dy, renglones.texto(e, i as usize), &fuente, marca.color.unwrap_or(p.texto));
        if !nota.is_empty() {
            // Encima del final del texto, si es largo: con el fondo de la fila, hasta el borde.
            let w = ancho_texto_con(nota, &fuente) as i32;
            let xn = area.right() as i32 - 10 - w;
            s.fill_rect(Rect::new(xn - 4, y + 1, (area.right() as i32 - xn + 4) as u32, (alto - 2).max(0) as u32), fondo);
            dibujar_texto_con(s, xn, y + dy, nota, &fuente, p.texto_tenue);
        }
        if marca.letra != '\0' {
            let mut b = [0u8; 4];
            let l = marca.letra.encode_utf8(&mut b);
            let w = ancho_texto_con(l, &fuente) as i32;
            dibujar_texto_con(s, area.right() as i32 - 14 - w, y + dy, l, &fuente, marca.color.unwrap_or(p.texto_tenue));
        }
    }
    if !contenido {
        return;
    }
    if n > v {
        let (h, v, n, desde) = (area.h as u64, v as u64, n as u64, desde as u64);
        let barra = ((h * v / n) as u32).max(16).min(area.h);
        let y = area.y + ((area.h - barra) as u64 * desde / (n - v)) as i32;
        s.fill_rect(Rect::new(area.x + area.w as i32 - 6, y, 4, barra), mezclar(p.texto, p.vista, 70));
    }
    // Lo que se arrastra, junto al puntero.
    let apretada = t.entero_cn(cn::APRETADA);
    if arrastrando && apretada >= 0 {
        let texto = renglones.texto(e, apretada as usize);
        let w = ancho_texto_con(texto, &fuente) + 12;
        let (px, py) = (t.entero_cn(cn::PUNTERO_X) as i32, t.entero_cn(cn::PUNTERO_Y) as i32);
        let r = Rect::new(px + 12, py + 8, w, alto as u32);
        s.fill_rect(r, mezclar(p.acento, p.vista, 90));
        dibujar_texto_con(s, r.x + 6, r.y + dy, texto, &fuente, p.texto);
    }
}

/// La lista: la sangría y el ancho de la columna de lo que va antes del texto
/// (`Renglones::antes`).
pub const SANGRIA_ANTES: i32 = 8;
pub const ANCHO_ANTES: i32 = 48;

/// Desde este alto de fila (en píxeles), el árbol escribe la nota debajo del texto.
pub const DOS_RENGLONES: i32 = 40;

// ── Las pestañas ────────────────────────────────────────────────────────────

/// Las pestañas de la entidad `e`, leídas del tensor; los títulos los da la app
/// (`renglones`). Contenido: el fondo, cada pestaña (la elegida del color de la vista, con la
/// raya del acento arriba), su título (la elegida, claro; las otras, tenue), la «×» en la
/// elegida y en la que tiene el puntero, o un punto si tiene cambios sin guardar, y las flechas
/// si no entran todas. Borde: la raya entre pestañas y la de abajo. Resaltado: la pestaña y la
/// «×» bajo el puntero.
pub fn dibujar_pestanas<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    use rustgraph_logica::pestanas as ps;
    let Some(t) = d.tensor(e) else { return };
    let Some(area) = lugar_visible(t) else { return };
    let (contenido, borde, resaltado) = (t.encendida(capa::CONTENIDO), t.encendida(capa::BORDE), t.encendida(capa::RESALTADO));
    let s = &s.con_recorte(area);
    if contenido {
        s.fill_rect(area, p.cabecera_inactiva);
    }
    let fuente = Fuente::NORMAL;
    let dy = (area.h as i32 - fuente.alto as i32) / 2;
    let elegida = t.entero(c0::ELEGIDO);
    let marcada = if resaltado { t.entero(c0::MARCADO) } else { -1 };
    let sobre_cerrar = t.bits(c0::ESTADO) & estado::SOBRE_CERRAR != 0;
    let marcas = ps::bits_cn(t, cn::MARCAS);
    ps::lugares(t, |k, l| {
        let r = Rect::new(l[0] as i32, l[1] as i32, l[2].max(0) as u32, l[3].max(0) as u32);
        let es = k as i64 == elegida;
        let encima = k as i64 == marcada;
        if contenido || (resaltado && encima && !es) {
            let fondo = if es { p.vista } else if encima { p.cabecera } else { p.cabecera_inactiva };
            s.fill_rect(r, fondo);
        }
        if contenido && es {
            s.fill_rect(Rect::new(r.x, r.y, r.w, 2), p.acento);
        }
        if borde {
            s.fill_rect(Rect::new(r.x + r.w as i32 - 1, r.y + 6, 1, r.h.saturating_sub(12)), p.borde());
        }
        let color = if es { p.texto } else { p.texto_tenue };
        let lado = ps::LADO_CERRAR as i32;
        if contenido {
            let sub = s.con_recorte(Rect::new(r.x, r.y, (r.w as i32 - lado - ps::RELLENO as i32 / 2).max(0) as u32, r.h));
            dibujar_texto_con(&sub, r.x + ps::RELLENO as i32, r.y + dy, renglones.texto(e, k), &fuente, color);
        }
        let c = ps::cerrar_de(l).map(|v| v as i32);
        if k < 128 && marcas & (1 << k) != 0 && !encima {
            if contenido {
                s.fill_circle(c[0] + lado / 2, c[1] + lado / 2, 4, color);
            }
        } else if es || encima {
            if encima && sobre_cerrar && resaltado {
                s.fill_rounded_rect(Rect::new(c[0], c[1], lado as u32, lado as u32), 3, mezclar(p.texto, p.vista, 40));
            }
            if contenido {
                Icono::Cerrar.dibujar(s, c[0], c[1], lado as u32, color);
            }
        }
    });
    if contenido && ps::sobran(t) {
        let fl = ps::ANCHO_FLECHA as i32;
        let xf = area.x + area.w as i32 - 2 * fl;
        s.fill_rect(Rect::new(xf, area.y, 2 * fl as u32, area.h), p.cabecera_inactiva);
        let lado = 16;
        let y = area.y + (area.h as i32 - lado) / 2;
        Icono::Atras.dibujar(s, xf + (fl - lado) / 2, y, lado as u32, p.texto);
        Icono::Adelante.dibujar(s, xf + fl + (fl - lado) / 2, y, lado as u32, p.texto);
    }
    if borde {
        s.fill_rect(Rect::new(area.x, area.y + area.h as i32 - 1, area.w, 1), p.borde());
    }
}

// ── La barra de herramientas ────────────────────────────────────────────────

/// El lado del ícono de una herramienta.
pub const LADO_ICONO: u32 = 20;
/// El radio del fondo de una herramienta y el de su ayuda.
pub const RADIO_HERRAMIENTA: u32 = 8;
pub const RADIO_AYUDA: u32 = 6;

/// La barra de herramientas de la entidad `e`: el fondo (Contenido) y la raya de abajo
/// (Borde). Las herramientas y los separadores son sus propias filas.
pub fn dibujar_herramientas<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let pestanas = t.variante(capa::CONTENIDO) == variante::PESTANA;
    if t.encendida(capa::CONTENIDO) {
        // La fila de pestañas va del color de la cabecera.
        s.fill_rect(r, if pestanas { p.cabecera } else { p.fondo });
    }
    if t.encendida(capa::BORDE) {
        if pestanas {
            s.fill_rect(Rect::new(r.x, r.y, r.w, 1), p.borde());
        }
        s.fill_rect(Rect::new(r.x, r.bottom() as i32 - 1, r.w, 1), p.borde());
    }
}

/// La herramienta de la entidad `e`: el fondo según su estado (Resaltado: hundida, alternada o
/// con el puntero encima; apagada, ninguno) y su ícono al centro (Contenido; apagada, tenue).
/// Sin ícono del catálogo, el dibujo lo hace la app (`renglones.dibujar_icono(e, 0, …)`). Las de
/// la cinta llevan su texto (su etiqueta): la grande, el ícono arriba y el texto abajo; la
/// chica, el ícono a la izquierda y el texto al lado; la pestaña, solo el texto (alternada es
/// la elegida: del fondo, con la raya del acento abajo). La ayuda va al final del cuadro
/// ([`dibujar_ayuda`]).
pub fn dibujar_herramienta<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let est = t.bits(c0::ESTADO);
    let apagada = est & estado::APAGADO != 0;
    let v = t.variante(capa::CONTENIDO);
    let texto = d.etiqueta(e).unwrap_or("");
    let f = &Fuente::PEQUENA;
    if v == variante::PESTANA {
        let elegida = est & estado::ACTIVO != 0;
        if t.encendida(capa::RESALTADO) {
            if elegida {
                s.fill_rect(r, p.fondo);
                s.fill_rect(Rect::new(r.x, r.bottom() as i32 - 2, r.w, 2), p.acento);
            } else if est & estado::ENCIMA != 0 && !apagada {
                s.fill_rect(r, p.control_hover());
            }
        }
        if t.encendida(capa::CONTENIDO) {
            let w = ancho_texto_con(texto, f) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 3, texto, f, if elegida { p.texto } else { p.texto_tenue });
        }
        return;
    }
    if t.encendida(capa::RESALTADO) && !apagada {
        let fondo = if est & estado::PRESIONADO != 0 {
            Some(p.control_presionado())
        } else if est & estado::ACTIVO != 0 {
            Some(mezclar(p.acento, p.fondo, 70))
        } else if est & estado::ENCIMA != 0 {
            Some(p.control_hover())
        } else {
            None
        };
        if let Some(f) = fondo {
            s.fill_rounded_rect(r, RADIO_HERRAMIENTA, f);
        }
    }
    if t.encendida(capa::CONTENIDO) {
        let (base, acento) = if apagada { (p.texto_tenue, p.texto_tenue) } else { (p.texto, p.acento) };
        let (cx, cy, lado) = match v {
            variante::GRANDE => (r.centro().x, r.y + 6 + LADO_GRANDE as i32 / 2, LADO_GRANDE),
            variante::CHICA => (r.x + 4 + medida::LADO_CHICA as i32 / 2, r.centro().y, medida::LADO_CHICA as u32),
            _ => (r.centro().x, r.centro().y, LADO_ICONO),
        };
        let n = t.leer(Dir::nueva(capa::CONTENIDO, cn::ICONO)).piso();
        match Icono::de_numero(n.clamp(0, 255) as u8).filter(|_| n > 0) {
            Some(i) => i.dibujar_centrado(s, cx, cy, lado, base),
            None => renglones.dibujar_icono(e, 0, s, cx, cy, lado, base, acento),
        }
        match v {
            variante::GRANDE => {
                let w = ancho_texto_con(texto, f) as i32;
                dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 40, texto, f, base);
            }
            variante::CHICA => dibujar_texto_con(s, r.x + medida::LADO_CHICA as i32 + 10, r.y + 2, texto, f, base),
            _ => {}
        }
    }
}

/// El lado del ícono del botón grande de la cinta.
const LADO_GRANDE: u32 = 28;

/// La ayuda de la herramienta `e`, si tiene el puntero encima y no está hundida: una caja con
/// el texto (su etiqueta) en su zona de la capa Contenido, debajo del botón. Con
/// `ayuda_de_la_app`, el texto es el que da la app (`renglones.texto(e, 0)`) y la caja mide lo
/// que él. Cerca del borde de la pantalla, la caja se corre para adentro.
pub fn dibujar_ayuda<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    if lugar_visible(t).is_none() || !t.encendida(capa::CONTENIDO) {
        return;
    }
    let est = t.bits(c0::ESTADO);
    let de_la_app = d.ayuda_de_la_app(e);
    let texto = if de_la_app { renglones.texto(e, 0) } else { d.ayuda(e).unwrap_or("") };
    if est & estado::ENCIMA == 0 || est & estado::PRESIONADO != 0 || texto.is_empty() || t.variante(capa::CONTENIDO) == variante::PESTANA {
        return;
    }
    let mut caja = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
    if de_la_app {
        caja.w = ancho_texto_con(texto, &Fuente::PEQUENA) + 2 * medida::RELLENO_AYUDA as u32;
    }
    // Cerca del borde de la pantalla se corre para adentro: entra entera.
    let sb = s.bounds();
    caja.x = caja.x.min(sb.right() as i32 - caja.w as i32 - 4).max(sb.x + 4);
    s.fill_rounded_rect(caja, RADIO_AYUDA, mezclar(p.texto, p.fondo, 230));
    dibujar_texto_con(s, caja.x + medida::RELLENO_AYUDA as i32, caja.y + medida::ARRIBA_AYUDA as i32, texto, &Fuente::PEQUENA, p.fondo);
}

/// El separador de la entidad `e`: una raya fina (Contenido), de pie si su lugar es más alto
/// que ancho y acostada si es más ancho que alto; encendido (`activo_si`), de 3 píxeles y del
/// acento.
pub fn dibujar_separador<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if t.encendida(capa::CONTENIDO) {
        // Encendido (`activo_si`: el borde que se agarra, con el puntero cerca): más grueso y
        // del acento.
        let (grueso, color) = if t.bits(c0::ESTADO) & estado::ACTIVO != 0 { (3, p.acento) } else { (1, p.borde()) };
        // De pie (entre botones) o acostado (entre partes de una ventana), según su lugar.
        if r.w > r.h {
            s.fill_rect(Rect::new(r.x + 6, r.y + r.h as i32 / 2 - grueso as i32 / 2, r.w.saturating_sub(12), grueso), color);
        } else {
            s.fill_rect(Rect::new(r.x + 6 - grueso as i32 / 2, r.y + 6, grueso, r.h.saturating_sub(12)), color);
        }
    }
}

// ── La barra de menú ────────────────────────────────────────────────────────

/// La barra de la entidad `e`: el fondo del color de la cabecera (Contenido) y la raya de abajo
/// (Borde). Los títulos son sus propias filas.
pub fn dibujar_barra<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    if t.encendida(capa::CONTENIDO) {
        s.fill_rect(r, p.cabecera);
    }
    if t.encendida(capa::BORDE) {
        s.fill_rect(Rect::new(r.x, r.bottom() as i32 - 1, r.w, 1), p.borde());
    }
}

/// El título de la barra de la entidad `e`, con estas partes: la cabeza (el texto, resaltado
/// si está abierto, o si tiene el puntero encima y no hay otro abierto) y la lista abierta (la
/// caja de los menús con sus órdenes). La lista va al final del cuadro.
pub fn dibujar_titulo_partes<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], con_cabeza: bool, con_lista: bool)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let abierto = t.bits(c0::ESTADO) & estado::ABIERTO != 0;
    if con_cabeza {
        if t.encendida(capa::CONTENIDO) {
            let ty = r.y + (r.h as i32 - Fuente::NORMAL.alto as i32) / 2;
            dibujar_texto_con(s, r.x + MARGEN_OPCION, ty, d.etiqueta(e).unwrap_or(""), &Fuente::NORMAL, p.texto);
        }
        let encima = t.bits(c0::ESTADO) & estado::ENCIMA != 0 && !d.otro_abierto_en_su_barra(e);
        if t.encendida(capa::RESALTADO) && (abierto || encima) {
            p.resaltar(s, r, 6);
        }
    }
    if con_lista && abierto {
        let caja = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
        pintar_caja_por_capas(s, p, caja, t.encendida(capa::SOMBRA), t.encendida(capa::CONTENIDO), t.encendida(capa::BORDE));
        renglones_de_caja(s, p, d, e, t, caja, textos);
    }
}

// ── El menú contextual ──────────────────────────────────────────────────────

/// El radio de las esquinas del menú contextual.
pub const RADIO_CONTEXTUAL: u32 = 6;

/// El menú contextual de la entidad `e`, si está a la vista: una sombra corrida (Sombra), el
/// fondo (Contenido) y el contorno (Borde); las órdenes con su atajo a la derecha (las
/// apagadas, tenues) y las rayas entre grupos (Contenido); el renglón bajo el puntero
/// (Resaltado). `textos`: los valores de los textos de la app (los atajos que cambian y el
/// título). Con título (`titulo_de`), arriba va lo que dice ese texto, tenue y en negrita, con
/// una raya fina debajo; con dibujos (`con_iconos`), a la izquierda de cada texto va el que
/// hace la app (`renglones.dibujar_icono`, con la opción en el orden de la tabla). Los
/// renglones son las órdenes que se ven (las que llevan `ver` y no se cumplen, no están).
pub fn dibujar_contextual<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(caja) = lugar_visible(t) else { return };
    let rad = RADIO_CONTEXTUAL;
    if t.encendida(capa::SOMBRA) {
        s.fill_rounded_rect(Rect::new(caja.x + 2, caja.y + 3, caja.w, caja.h), rad, mezclar(Rgb::new(0, 0, 0), p.fondo, 90));
    }
    let contenido = t.encendida(capa::CONTENIDO);
    if contenido {
        s.fill_rounded_rect(caja, rad, p.fondo);
    }
    if t.encendida(capa::BORDE) {
        s.stroke_rounded_rect(caja, rad, 1, p.borde());
    }
    if contenido {
        let f = &Fuente::NORMAL;
        let dy = (t.leer(Dir::c0(c0::ALTO_RENGLON)).piso() as i32 - f.alto as i32) / 2;
        let relleno = medida::RELLENO_CONTEXTUAL as i32;
        let izquierda = t.entero(c0::IZQUIERDA) as i32;
        let arriba = t.entero(c0::ARRIBA) as i32;
        if let Some(titulo) = d.titulo(e, textos).filter(|_| arriba > 0) {
            // El título (lo elegido), tenue y en negrita, con una raya fina debajo.
            let sc = s.con_recorte(Rect::new(caja.x, caja.y, caja.w, arriba as u32));
            dibujar_texto_con(&sc, caja.x + relleno, caja.y + (arriba - Fuente::NEGRITA.alto as i32) / 2 + 2, titulo, &Fuente::NEGRITA, p.texto_tenue);
            s.fill_rect(Rect::new(caja.x + 8, caja.y + arriba + 1, caja.w.saturating_sub(16), 1), p.borde());
        }
        for k in 0..t.entero(c0::RENGLONES).max(0) as usize {
            let Some(g) = d.renglon(e, k, textos) else { break };
            let r = rect_renglon(t, caja, k);
            raya_de(s, p, t, caja, r, k, 8);
            if izquierda > 0 {
                // Apagada, tenue entera; si no, la base del color del texto y lo que resalta del
                // acento (el resaltado bajo el puntero es un vidrio encima: se ve igual).
                let (base, acento) = if g.habilitado { (p.texto, p.acento) } else { (p.texto_tenue, p.texto_tenue) };
                if let Some(o) = d.opcion_de(e, k) {
                    renglones.dibujar_icono(e, o, s, r.x + relleno + 8, r.y + r.h as i32 / 2, 16, base, acento);
                }
            }
            dibujar_texto_con(s, r.x + relleno + izquierda, r.y + dy, g.texto, f, if g.habilitado { p.texto } else { p.texto_tenue });
            let wa = ancho_texto_con(g.atajo, f) as i32;
            dibujar_texto_con(s, r.x + r.w as i32 - relleno - wa, r.y + dy, g.atajo, f, p.texto_tenue);
        }
    }
    let zona = rect_de(t.rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X)));
    if t.encendida(capa::RESALTADO) && zona.w > 0 {
        p.resaltar(s, zona, 4);
    }
}

// ── Los fondos: panel, grilla, desplazable y ventana ────────────────────────

/// El radio de las esquinas del panel (y de la ventana).
pub const RADIO_PANEL: u32 = 12;

/// El contorno fino de los fondos.
const fn borde_fino(p: &Paleta) -> Rgb {
    if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 22) } else { mezclar(Rgb::new(0, 0, 0), p.fondo, 34) }
}

/// El panel (y la grilla y el desplazable): una sombra corta (Sombra), el fondo de la vista
/// (Contenido) y el contorno fino (Borde).
pub const fn estilo_panel(p: &Paleta) -> Estilo {
    estilo_panel_de(p, p.vista)
}

/// El panel con otro relleno: el color propio que le puso la app (`.color(c)`).
pub const fn estilo_panel_de(p: &Paleta, relleno: Rgb) -> Estilo {
    Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 1, blur: 3, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 90 } else { 28 } }, SIEMPRE)
        .con(Capa::Relleno(Pintura::Solido(relleno)), SIEMPRE)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde_fino(p)), lado: Lado::Dentro }, SIEMPRE)
}

/// La ventana: una sombra larga (Sombra), el color de la cabecera (Contenido; el cuerpo se
/// pinta encima con el fondo) y el contorno fino (Borde).
pub const fn estilo_ventana(p: &Paleta) -> Estilo {
    Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 4, blur: 18, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 150 } else { 70 } }, SIEMPRE)
        .con(Capa::Relleno(Pintura::Solido(p.cabecera)), SIEMPRE)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde_fino(p)), lado: Lado::Dentro }, SIEMPRE)
}

/// Un fondo (el panel, la grilla) con esta pila de capas y este radio. Lo de adentro son sus
/// propias filas: se dibujan después, cada una con lo suyo.
pub fn dibujar_fondo_con<S, const R: usize, const O: usize>(s: &Surface, d: &Director<S, R, O>, e: u8, radio: u32, estilo: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    s.pintar_estilo(r, radio, &solo_encendidas(estilo, t), NORMAL);
    // La luz propia del panel (capa Brillo), solo adentro de su forma.
    if t.encendida(capa::BRILLO) {
        if let Some(luz) = t.luz() {
            let (x, y) = luz.punto(r.x, r.y, r.w, r.h);
            let color = Rgb::new((luz.color >> 16) as u8, (luz.color >> 8) as u8, luz.color as u8);
            s.iluminar_redondeado(r, radio, x, y, color, luz.fuerza, luz.alcance);
        }
    }
}

/// El desplazable: el fondo y, si hay algo que correr (su máximo es lo que se puede correr),
/// una barra fina a la derecha, de largo proporcional a lo que se ve y corrida según su valor.
pub fn dibujar_desplazable_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, estilo: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    s.pintar_estilo(r, RADIO_BOTON, &solo_encendidas(estilo, t), NORMAL);
    let recorrido = (t.rango().1 - t.rango().0).piso();
    if recorrido <= 0 || !t.encendida(capa::CONTENIDO) {
        return;
    }
    let alto = r.h as i64;
    let contenido = alto + recorrido;
    let largo = (alto * alto / contenido).max(10).min(alto);
    let corrido = (t.valor() - t.rango().0).piso().clamp(0, recorrido);
    let y = r.y + (corrido * (alto - largo) / recorrido) as i32;
    let barra = Rect::new(r.x + r.w as i32 - 10 + 2, y + 2, 6, (largo as u32).saturating_sub(4));
    s.fill_rounded_rect(barra, 3, mezclar(p.texto, p.vista, 90));
}

/// La ventana de la entidad `e` con esta pila de capas: la forma con el color de la cabecera,
/// el cuerpo con el fondo, la raya bajo la cabecera (Borde), el título (su etiqueta) en negrita
/// al medio y el botón de cerrar (la zona de su capa Contenido).
pub fn dibujar_ventana_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, estilo: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    let hc = (rustgraph_logica::widgets::ALTO_CABECERA as u32).min(r.h);
    let rad = RADIO_PANEL;
    s.pintar_estilo(r, rad, &solo_encendidas(estilo, t), NORMAL);
    let contenido = t.encendida(capa::CONTENIDO);
    if r.h > hc {
        let cuerpo = Rect::new(r.x + 1, r.y + hc as i32, r.w.saturating_sub(2), r.h - hc - 1);
        if contenido {
            s.fill_rect(Rect::new(cuerpo.x, cuerpo.y, cuerpo.w, rad.min(cuerpo.h)), p.fondo);
            s.pintar_estilo(cuerpo, rad.saturating_sub(1), &Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL), NORMAL);
        }
        if t.encendida(capa::BORDE) {
            s.fill_rect(Rect::new(r.x + 1, r.y + hc as i32 - 1, r.w.saturating_sub(2), 1), p.borde());
        }
    }
    if !contenido {
        return;
    }
    let titulo = d.etiqueta(e).unwrap_or("");
    let w = ancho_texto_con(titulo, &Fuente::NEGRITA) as i32;
    dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + (hc as i32 - alto_texto() as i32) / 2, titulo, &Fuente::NEGRITA, p.texto);
    let bc = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
    s.pintar_estilo(bc, bc.w / 2, &estilo_boton(p, variante::NORMAL), NORMAL);
    Icono::Cerrar.dibujar(s, bc.x + 4, bc.y + 4, 16, p.texto);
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

/// La etiqueta: su texto arriba a la izquierda de su lugar (en la letra y el color de su
/// variante). Es Contenido: con esa capa apagada no se ve.
pub fn dibujar_etiqueta<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    dibujar_etiqueta_con_color(s, p, d, e, textos, None);
}

/// Como [`dibujar_etiqueta`], con el color del texto que elige la app (`Renglones::color`);
/// `None`: el de la variante.
pub fn dibujar_etiqueta_con_color<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], propio: Option<Rgb>)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let Some(r) = lugar_visible(t) else { return };
    // El color que da la app al dibujar manda; si no, el propio del widget (`.color(c)`).
    let propio = propio.or(t.color().map(rgb_de));
    if t.encendida(capa::CONTENIDO) {
        // Con `titulo_de`, el texto de la app; si no, su etiqueta. La variante dice la letra y
        // el color: chica y tenue, negrita, o del color de lo destructivo (un error).
        let texto = d.titulo(e, textos).unwrap_or(d.etiqueta(e).unwrap_or(""));
        if t.variante(capa::CONTENIDO) == variante::CARTEL {
            // El cartel: la caja redondeada y el texto en negrita, centrado.
            let fondo = propio.unwrap_or(p.acento);
            let letra = propio.map_or(p.sobre_acento, letra_sobre);
            s.fill_rounded_rect(r, RADIO_CARTEL, fondo);
            let f = &Fuente::NEGRITA;
            let w = ancho_texto_con(texto, f) as i32;
            let corte = s.con_recorte(r);
            dibujar_texto_con(&corte, r.x + (r.w as i32 - w).max(2 * MARGEN_CARTEL) / 2, r.y + (r.h as i32 - f.alto as i32) / 2, texto, f, letra);
            return;
        }
        let (fuente, color) = match t.variante(capa::CONTENIDO) {
            variante::TENUE => (Fuente::PEQUENA, p.texto_tenue),
            variante::NEGRITA => (Fuente::NEGRITA, p.texto),
            variante::DESTRUCTIVO => (Fuente::NORMAL, p.destructivo),
            variante::GRANDE => (LETRA_GRANDE, p.texto),
            _ => (Fuente::NORMAL, p.texto),
        };
        dibujar_texto_con(s, r.x, r.y, texto, &fuente, propio.unwrap_or(color));
    }
}

/// La letra de la etiqueta grande (`variante::GRANDE`): números que se leen de lejos, como las
/// coordenadas de un tablero. De ancho fijo, para que los números no bailen al cambiar.
pub const LETRA_GRANDE: Fuente = Fuente { alto: 40, semi: 26, espaciado: 0, mono: 170 };

/// El radio de las esquinas del cartel.
pub const RADIO_CARTEL: u32 = 8;
/// Lo que queda a cada lado del texto en el cartel: la app le da al cartel el ancho del texto
/// en negrita más dos márgenes.
pub const MARGEN_CARTEL: i32 = 16;

// ── La casilla ──────────────────────────────────────────────────────────────

/// El lado del cuadrito, a lo sumo.
pub const LADO_CASILLA: u32 = medida::LADO_CASILLA as u32;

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
    dibujar_texto(s, r.x + lado as i32 + medida::ENTRE_CASILLA as i32, ty, d.etiqueta(e).unwrap_or(""), p.texto);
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
    if !contenido || t.variante(capa::CONTENIDO) == variante::RIEL {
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

// ── La desplegable y el menú ────────────────────────────────────────────────

/// El radio de las esquinas de la lista.
pub const RADIO_LISTA: u32 = 12;

/// La lista abierta: su sombra (Sombra), el fondo (Contenido) y un contorno fino (Borde).
pub const fn estilo_lista(p: &Paleta) -> Estilo {
    let negro = Rgb::new(0, 0, 0);
    let fondo = if p.oscura { Rgb::new(56, 56, 60) } else { p.vista };
    let borde = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 22) } else { mezclar(negro, p.fondo, 34) };
    Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 3, blur: 12, spread: 0, color: negro, alpha: if p.oscura { 140 } else { 60 } }, SIEMPRE)
        .con(Capa::Relleno(Pintura::Solido(fondo)), SIEMPRE)
        .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(borde), lado: Lado::Dentro }, SIEMPRE)
}

/// El lado del ícono según el alto (16 en los controles comunes).
const fn lado_icono(alto: u32) -> u32 {
    if alto >= 28 { 16 } else if alto > 18 { alto - 8 } else { 10 }
}

/// El estado de la cabeza: abierta, hundida; si no, el del tensor.
const fn estado_cabeza(t: &TensorWidget) -> u8 {
    if t.bits(c0::ESTADO) & estado::ABIERTO != 0 { PRESIONADO } else { estado_del_tensor(t) }
}

/// La lista abierta, en la zona de la capa Contenido: la tarjeta, los renglones (el `marcado`
/// con su fondo y su tilde; los apagados, tenues) y el resaltado bajo el puntero.
/// Los renglones son los de la tabla; la desplegable sin opciones en la tabla los toma de
/// `renglones` (los de la app), y si no entran todos se ven los de su corrida.
#[allow(clippy::too_many_arguments)]
fn dibujar_lista<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, estilo: &Estilo, marcado: Option<usize>, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let caja = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
    s.pintar_estilo(caja, RADIO_LISTA, &solo_encendidas(estilo, t), NORMAL);
    let s = &s.con_recorte(caja);
    if t.encendida(capa::CONTENIDO) {
        let alto = medida::ALTO_OPCION as i32;
        let ht = alto_texto() as i32;
        let de_la_app = d.opciones_de_la_app(e);
        for k in corrida(t)..t.entero(c0::RENGLONES).max(0) as usize {
            let (texto, habilitado) = if de_la_app {
                (renglones.texto(e, k), t.habilitado(k as i64))
            } else {
                let Some(g) = d.renglon(e, k, &[]) else { break };
                (g.texto, g.habilitado)
            };
            let celda = rect_renglon(t, caja, k);
            if celda.y >= caja.bottom() as i32 {
                break;
            }
            let fy = celda.y;
            raya_de(s, p, t, caja, celda, k, 8);
            if marcado == Some(k) {
                s.fill_rounded_rect(celda, 6, p.seleccion());
                Icono::Marca.dibujar(s, celda.x + celda.w as i32 - 24, fy + (alto - 16) / 2, 16, p.texto);
            }
            dibujar_texto(s, celda.x + 10, fy + (alto - ht) / 2, texto, if habilitado { p.texto } else { p.texto_tenue });
        }
    }
    let zona = rect_de(t.rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X)));
    if t.encendida(capa::RESALTADO) && zona.w > 0 {
        p.resaltar(s, zona, 6);
    }
}

/// La desplegable de la entidad `e` con estas pilas de capas (la cabeza, como un botón; la
/// lista). La cabeza muestra la opción elegida (su valor) y una flecha; abierta, se ve hundida
/// y debajo va la lista con la elegida marcada. La lista va encima de lo que está debajo: se
/// dibuja al final del cuadro.
pub fn dibujar_desplegable_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, cabeza: &Estilo, lista: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    dibujar_desplegable_partes(s, p, d, e, t, cabeza, lista, true, true, &SinRenglones);
}

/// La cabeza y la lista de la desplegable, las dos o una (la lista va al final del cuadro).
#[allow(clippy::too_many_arguments)]
fn dibujar_desplegable_partes<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, cabeza: &Estilo, lista: &Estilo, con_cabeza: bool, con_lista: bool, renglones: &dyn Renglones)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(r) = lugar_visible(t) else { return };
    let elegida = t.valor().piso().max(0) as usize;
    if con_cabeza {
        s.pintar_estilo(r, RADIO_BOTON, &solo_encendidas(cabeza, t), estado_cabeza(t));
    }
    if con_cabeza && t.encendida(capa::CONTENIDO) {
        let texto = if d.opciones_de_la_app(e) { renglones.texto(e, elegida) } else { d.renglon(e, elegida, &[]).map_or("", |g| g.texto) };
        let li = lado_icono(r.h);
        // El texto no pisa la flechita: se corta antes.
        let corte = s.con_recorte(Rect::new(r.x, r.y, r.w.saturating_sub(li + 14), r.h));
        dibujar_texto(&corte, r.x + 10, r.y + (r.h as i32 - alto_texto() as i32) / 2, texto, p.texto);
        Icono::Abajo.dibujar(s, r.x + r.w as i32 - li as i32 - 8, r.y + (r.h as i32 - li as i32) / 2, li, p.texto);
    }
    if con_lista && t.bits(c0::ESTADO) & estado::ABIERTO != 0 {
        dibujar_lista(s, p, d, e, t, lista, Some(elegida), renglones);
    }
}

/// El menú de la entidad `e` con estas pilas de capas. La cabeza: sin fondo en reposo (como el
/// botón plano), el ícono de menú y su etiqueta; abierto, la lista de sus opciones.
pub fn dibujar_menu_con<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, cabeza: &Estilo, lista: &Estilo)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    dibujar_menu_partes(s, p, d, e, t, cabeza, lista, true, true);
}

/// La cabeza y la lista del menú, las dos o una (la lista va al final del cuadro).
#[allow(clippy::too_many_arguments)]
fn dibujar_menu_partes<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, cabeza: &Estilo, lista: &Estilo, con_cabeza: bool, con_lista: bool)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(r) = lugar_visible(t) else { return };
    let estado = estado_cabeza(t);
    if con_cabeza && estado != NORMAL {
        s.pintar_estilo(r, RADIO_BOTON, &solo_encendidas(cabeza, t), estado);
    }
    if con_cabeza && t.encendida(capa::CONTENIDO) {
        let li = lado_icono(r.h);
        Icono::Menu.dibujar(s, r.x + 8, r.y + (r.h as i32 - li as i32) / 2, li, p.texto);
        dibujar_texto(s, r.x + 8 + li as i32 + 8, r.y + (r.h as i32 - alto_texto() as i32) / 2, d.etiqueta(e).unwrap_or(""), p.texto);
    }
    if con_lista && t.bits(c0::ESTADO) & estado::ABIERTO != 0 {
        dibujar_lista(s, p, d, e, t, lista, None, &SinRenglones);
    }
}

// ── El botón ────────────────────────────────────────────────────────────────

/// El radio de las esquinas del botón.
pub const RADIO_BOTON: u32 = 6;

/// La pila de capas de un botón de esa variante, con los colores de la paleta. Es la de
/// siempre; para otros efectos se arma otra y se dibuja con [`dibujar_boton_con`].
pub const fn estilo_boton(p: &Paleta, v: u8) -> Estilo {
    estilo_boton_de(p, v, None)
}

/// Los cuatro tonos de un botón pintado de `c`: en reposo, con el puntero encima (más
/// claro), hundido (más oscuro) y el anillo del foco.
const fn tonos_de(p: &Paleta, c: Rgb) -> (Rgb, Rgb, Rgb, Rgb) {
    (c, mezclar(Rgb::new(255, 255, 255), c, 26), mezclar(Rgb::new(0, 0, 0), c, 40), mezclar(c, p.fondo, 150))
}

/// Los tonos del botón: los de su color propio, o los de su variante.
const fn tonos_boton(p: &Paleta, v: u8, propio: Option<Rgb>) -> (Rgb, Rgb, Rgb, Rgb) {
    match (propio, v) {
        (Some(c), _) => tonos_de(p, c),
        (None, variante::SUGERIDO) => tonos_de(p, p.acento),
        (None, variante::DESTRUCTIVO) => tonos_de(p, p.destructivo),
        (None, _) => (p.control(), p.control_hover(), p.control_presionado(), mezclar(p.acento, p.fondo, 150)),
    }
}

/// La pila del botón según su tensor: su variante, su color propio y, si lo pidió y su capa
/// Sombra está encendida, el relieve. El plano no lleva relieve (no tiene fondo).
pub fn estilo_boton_tensor(p: &Paleta, t: &TensorWidget) -> Estilo {
    let v = t.variante(capa::CONTENIDO);
    let propio = t.color().map(rgb_de);
    let relieve = t.variante(capa::SOMBRA) == variante::RELIEVE && t.encendida(capa::SOMBRA) && v != variante::PLANO;
    if relieve { estilo_boton_relieve(p, v, propio) } else { estilo_boton_de(p, v, propio) }
}

/// El cuerpo de `c` con volumen: más claro arriba, más oscuro abajo.
const fn cuerpo_con_volumen(c: Rgb) -> Pintura {
    Pintura::Vertical(mezclar(Rgb::new(255, 255, 255), c, 40), mezclar(Rgb::new(0, 0, 0), c, 40))
}

/// El botón con relieve: una sombra abajo, el cuerpo más claro arriba que abajo y un filo de
/// luz arriba y de sombra abajo. Al apretarlo, sin sombra de afuera y con una adentro: se hunde.
pub const fn estilo_boton_relieve(p: &Paleta, v: u8, propio: Option<Rgb>) -> Estilo {
    let (normal, hover, presionado, foco) = tonos_boton(p, v, propio);
    let blanco = Rgb::new(255, 255, 255);
    let negro = Rgb::new(0, 0, 0);
    Estilo::vacio()
        .con(Capa::Sombra { dx: 0, dy: 2, blur: 5, spread: 0, color: negro, alpha: if p.oscura { 150 } else { 70 } }, NORMAL | HOVER | FOCO)
        .con(Capa::Relleno(cuerpo_con_volumen(normal)), NORMAL)
        .con(Capa::Relleno(cuerpo_con_volumen(hover)), HOVER)
        .con(Capa::Relleno(Pintura::Solido(presionado)), PRESIONADO)
        .con(Capa::SombraInterior { dx: 0, dy: 2, blur: 4, color: negro, alpha: 110 }, PRESIONADO)
        .con(Capa::Biselado { luz: mezclar(blanco, normal, 110), sombra: mezclar(negro, normal, 90) }, NORMAL | HOVER)
        .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(foco), lado: Lado::Fuera }, FOCO)
}

/// El botón de esa variante con su color propio (`.color(c)`), si la app le puso uno: el
/// relleno es ese color en vez del de la variante.
pub const fn estilo_boton_de(p: &Paleta, v: u8, propio: Option<Rgb>) -> Estilo {
    let (normal, hover, presionado, foco) = tonos_boton(p, v, propio);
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

/// El estilo con solo las capas cuya capa del tensor está encendida (el «ojo»). Si la app le
/// dio al widget una sombra propia (`r.sombra`), va en lugar de la del tema.
pub fn solo_encendidas(e: &Estilo, t: &TensorWidget) -> Estilo {
    let mut r = *e;
    for c in r.capas.iter_mut() {
        if let Some(ce) = c {
            if !t.encendida(capa_del_tensor(&ce.capa)) {
                *c = None;
            }
        }
    }
    if t.encendida(capa::SOMBRA) {
        if let Some(propia) = t.sombra() {
            r = con_sombra_propia(&r, propia);
        }
    }
    r
}

/// El estilo con la sombra propia en lugar de las del tema. Va primero, debajo de todo.
fn con_sombra_propia(e: &Estilo, s: rustgraph_logica::Sombra) -> Estilo {
    let color = Rgb::new((s.color >> 16) as u8, (s.color >> 8) as u8, s.color as u8);
    let sombra = Capa::Sombra {
        dx: s.dx,
        dy: s.dy,
        blur: s.blur,
        spread: 0,
        color,
        alpha: s.opacidad,
    };
    let mut r = Estilo::vacio().con(sombra, NORMAL | HOVER | PRESIONADO | FOCO);
    for ce in e.capas.iter().flatten() {
        if !matches!(ce.capa, Capa::Sombra { .. }) {
            r = r.con(ce.capa, ce.cuando);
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

/// El radio de las esquinas de un botón: [`RADIO_BOTON`], o la mitad del alto si es una
/// píldora (`r.pildora()`, la variante [`variante::PILDORA`] de su capa Borde).
pub fn radio_boton(t: &TensorWidget, r: Rect) -> u32 {
    if t.variante(capa::BORDE) == variante::PILDORA {
        r.h.min(r.w) / 2
    } else {
        RADIO_BOTON
    }
}

/// El botón de la entidad `e` con la pila de capas `estilo` (la de siempre es
/// [`estilo_boton`]). Todo sale del tensor: el lugar, si está a la vista, el estado, la
/// variante y qué capas están encendidas. El texto es su etiqueta, en negrita y al medio; con
/// ícono (`r.icono(n)`), el dibujo va a su izquierda y los dos juntos al medio.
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
    s.pintar_estilo(r, radio_boton(t, r), &solo_encendidas(estilo, t), estado);
    // 3. El texto es Contenido: con esa capa apagada no se escribe.
    if !t.encendida(capa::CONTENIDO) {
        return;
    }
    let texto = d.etiqueta(e).unwrap_or("");
    // Con color propio, la letra que se lee sobre él (el botón plano no tiene fondo: la letra
    // es de ese color).
    let color = match (t.color().map(rgb_de), t.variante(capa::CONTENIDO)) {
        (Some(c), variante::PLANO) => c,
        (Some(c), _) => letra_sobre(c),
        (None, variante::SUGERIDO | variante::DESTRUCTIVO) => p.sobre_acento,
        (None, _) => p.texto,
    };
    // Con ícono (`r.icono(n)`): el dibujo a la izquierda del texto, y los dos juntos al medio.
    let n = t.leer(Dir::nueva(capa::CONTENIDO, cn::ICONO)).piso();
    let icono = Icono::de_numero(n.clamp(0, 255) as u8).filter(|_| n > 0);
    let con = if icono.is_some() { (LADO_ICONO_BOTON + ENTRE_ICONO_BOTON) as i32 } else { 0 };
    let w = ancho_texto_con(texto, &Fuente::NEGRITA) as i32 + con;
    let tx = r.x + (r.w as i32 - w) / 2;
    let ty = r.y + (r.h as i32 - alto_texto() as i32) / 2;
    if let Some(i) = icono {
        i.dibujar(s, tx, r.y + (r.h as i32 - LADO_ICONO_BOTON as i32) / 2, LADO_ICONO_BOTON, color);
    }
    dibujar_texto_con(s, tx + con, ty, texto, &Fuente::NEGRITA, color);
}

/// El lado del ícono de un botón con ícono, y lo que lo separa del texto.
pub const LADO_ICONO_BOTON: u32 = medida::LADO_ICONO_BOTON as u32;
pub const ENTRE_ICONO_BOTON: u32 = medida::ENTRE_ICONO_BOTON as u32;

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
    renglones_de_caja(s, p, d, e, t, caja, textos);
}

/// Los renglones de una caja de menú (la del borde, la lista de un título de la barra): el
/// texto, el atajo en la fuente chica a la derecha (los apagados, tenues), las rayas entre
/// grupos (Contenido) y el renglón bajo el puntero (Resaltado).
fn renglones_de_caja<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, t: &TensorWidget, caja: Rect, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let alto = medida::ALTO_OPCION as i32;
    let renglones = if t.encendida(capa::CONTENIDO) { t.entero(c0::RENGLONES).max(0) as usize } else { 0 };
    for k in 0..renglones {
        let Some(g) = d.renglon(e, k, textos) else { break };
        let r = rect_renglon(t, caja, k);
        raya_de(s, p, t, caja, r, k, medida::MARGEN as i32);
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

    /// Lo que se dibujó y se pidió en una prueba, resumido en un número por paso (FNV-1a de 64
    /// bits). Las pruebas que comparaban con los widgets de antes píxel por píxel anotaron sus
    /// huellas mientras daban lo mismo que aquellos (2026-12-21); borrados los de antes, cada una
    /// sigue pidiendo esas huellas. Si un dibujo cambia a propósito, la falla muestra las huellas
    /// nuevas para anotarlas en su lugar.
    struct Huellas {
        prueba: &'static str,
        todas: std::vec::Vec<u64>,
    }

    impl Huellas {
        fn nuevas(prueba: &'static str) -> Huellas {
            Huellas { prueba, todas: std::vec::Vec::new() }
        }
        fn sumar(h: &mut u64, b: &[u8]) {
            for &x in b {
                *h ^= x as u64;
                *h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
        /// Anota una imagen.
        fn imagen(&mut self, px: &[u32]) {
            let mut h = 0xcbf2_9ce4_8422_2325;
            for v in px {
                Self::sumar(&mut h, &v.to_le_bytes());
            }
            self.todas.push(h);
        }
        /// Anota un dato (lo que pide, lo que contesta), por cómo se escribe.
        fn dato(&mut self, d: &dyn core::fmt::Debug) {
            let mut h = 0xcbf2_9ce4_8422_2325;
            Self::sumar(&mut h, std::format!("{d:?}").as_bytes());
            self.todas.push(h);
        }
        /// Las compara con las anotadas.
        fn comprobar(&self, anotadas: &[u64]) {
            let primera = self.todas.iter().zip(anotadas).position(|(a, b)| a != b);
            assert!(
                self.todas.len() == anotadas.len() && primera.is_none(),
                "{}: la huella {primera:?} no es la anotada (son {} y se anotaron {}); las de ahora: {:?}",
                self.prueba,
                self.todas.len(),
                anotadas.len(),
                self.todas
            );
        }
    }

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

    /// El botón en cada variante y cada estado, con los dos temas, se ve como se anotó (las
    /// huellas salen de cuando daba los mismos píxeles que el botón de antes).
    #[test]
    fn el_boton_se_ve_en_cada_variante_y_estado() {
        let mut huellas = Huellas::nuevas("el_boton_se_ve_en_cada_variante_y_estado");
        use rustgraph_catalogo::variante as v;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        for p in [Paleta::oscura(), Paleta::clara()] {
            for vt in [v::NORMAL, v::SUGERIDO, v::DESTRUCTIVO, v::PLANO] {
                // (puntero encima, hundido, foco)
                for (encima, hundido, foco) in [(false, false, false), (true, false, false), (true, true, false), (false, false, true), (true, false, true)] {
                    if vt == v::PLANO && !encima && foco {
                        continue; // no se anotó: el de antes no mostraba el foco del plano en reposo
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
                    huellas.imagen(&pintar_con(&p, 200, 80, &|s| dibujar(s, &p, &d, 0, &[])));
                }
            }
        }
        huellas.comprobar(HUELLAS_EL_BOTON);
    }

    /// El botón con ícono: el dibujo a la izquierda del texto y los dos juntos al medio (lo
    /// pintado empieza 13 píxeles antes que sin ícono, la mitad de 18 + 8, menos el margen que
    /// el dibujo deja adentro de su cuadro).
    #[test]
    fn el_boton_con_icono_lo_pone_antes_del_texto() {
        let q = Q64::de_entero;
        let p = Paleta::oscura();
        let primera = |con: bool| {
            let mut r: Relaciones<1, 1> = Relaciones::nueva();
            r.agregar(widget::BOTON, "Abrir carpeta", Lugar::En([q(0), q(0), q(200), q(40)]), "abrir").unwrap();
            if con {
                r.icono(rustgraph_catalogo::icono::CARPETA).unwrap();
            }
            let app = Aplicacion { funciones: &["abrir"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(200), q(40)] };
            let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            let mut px = std::vec![0u32; 200 * 40];
            // SAFETY: el buffer mide 200 × 40 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 200, 40, 200, 16, 8, 0) };
            dibujar(&s, &p, &d, 0, &[]);
            // La primera columna (sin las esquinas) con algo distinto del fondo del botón.
            let fondo = px[20 * 200 + 12];
            (12..188).find(|&x| (8..32).any(|y| px[y * 200 + x] != fondo)).unwrap()
        };
        let (sin, con) = (primera(false), primera(true));
        let corrido = sin as i32 - con as i32;
        assert!((9..=13).contains(&corrido), "sin ícono empieza en {sin}, con ícono en {con}");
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

    /// La etiqueta, la casilla y el deslizador, en cada estado y con los dos temas, se ven como
    /// se anotó (cuando daban los mismos píxeles que los de antes), y el deslizador con el mismo
    /// riel.
    #[test]
    fn la_etiqueta_la_casilla_y_el_deslizador_se_ven_en_cada_estado() {
        let mut huellas = Huellas::nuevas("la_etiqueta_la_casilla_y_el_deslizador_se_ven_en_cada_estado");
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(360), q(80)] };
        let se_ve = |h: &mut Huellas, p: &Paleta, d: &Director<[TensorWidget; 1], 1, 1>| h.imagen(&pintar_con(p, 360, 80, &|s| dibujar(s, p, d, 0, &[])));
        for p in [Paleta::oscura(), Paleta::clara()] {
            // La etiqueta.
            let mut r: Relaciones<1, 1> = Relaciones::nueva();
            r.agregar(widget::ETIQUETA, "Velocidad de avance", Lugar::En([q(12), q(20), q(200), q(20)]), "").unwrap();
            let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            se_ve(&mut huellas, &p, &d);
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
                se_ve(&mut huellas, &p, &d);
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
                se_ve(&mut huellas, &p, &d);
                let riel = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
                huellas.dato(&(riel[0], riel[2]));
            }
        }
        huellas.comprobar(HUELLAS_LA_ETIQUETA_LA_CASILLA_Y_EL_DESLIZADOR);
    }

    /// La casilla se da vuelta con un clic o con Espacio y avisa; el deslizador sigue al clic, al
    /// arrastre (aunque salga) y a las flechas, sin salirse del rango; moverse sin apretar no lo
    /// cambia.
    /// La letra y el color de la etiqueta según su variante (versión 19): la de siempre, chica y
    /// tenue, negrita y del color de lo destructivo; cuatro dibujos distintos, y la chica ocupa
    /// menos a lo ancho.
    #[test]
    fn la_etiqueta_tiene_letra_y_color_por_variante() {
        use rustgraph_catalogo::variante;
        let q = Q64::de_entero;
        let pintar = |v: u8| {
            let r: &'static mut Relaciones<1, 0> = std::boxed::Box::leak(std::boxed::Box::new(Relaciones::nueva()));
            r.agregar(widget::ETIQUETA, "Diámetro (mm)", Lugar::En([q(10), q(10), q(200), q(24)]), "").unwrap();
            r.variante(v).unwrap();
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(240), q(50)] };
            let d = Director::cargar(r, &app, [TensorWidget::nuevo()]).unwrap();
            let mut px = std::vec![0u32; 240 * 50];
            // SAFETY: el buffer mide 240 × 50 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 240, 50, 240, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), &d, &[]);
            px
        };
        let caras = [variante::NORMAL, variante::TENUE, variante::NEGRITA, variante::DESTRUCTIVO].map(pintar);
        for i in 0..4 {
            for j in 0..i {
                assert!(caras[i] != caras[j], "las variantes {i} y {j} se ven distintas");
            }
        }
        let ancho = |px: &std::vec::Vec<u32>| (0..240).rev().find(|&x| (0..50).any(|y| px[y * 240 + x] != 0)).unwrap_or(0);
        assert!(ancho(&caras[1]) < ancho(&caras[0]), "la chica, más angosta");
    }

    /// El color propio (versión 28): el botón y el panel se rellenan de él, con la letra que
    /// se lee encima; la etiqueta escribe con él. Sin color, igual que siempre.
    #[test]
    fn el_color_propio_pinta_el_boton_el_panel_y_la_etiqueta() {
        use rustgraph_aspecto::color::{AMARILLO, AZUL, VERDE};
        use rustgraph_logica::en;
        static CON: Relaciones<3, 0> = Relaciones::nueva()
            .boton("Marcha", en(10, 10, 120, 40), "").sugerido().color(VERDE)
            .con(widget::PANEL, "", en(10, 60, 120, 40), "").color(AZUL)
            .etiqueta("Atención", en(140, 10, 90, 24)).color(AMARILLO);
        static SIN: Relaciones<3, 0> = Relaciones::nueva()
            .boton("Marcha", en(10, 10, 120, 40), "").sugerido()
            .con(widget::PANEL, "", en(10, 60, 120, 40), "")
            .etiqueta("Atención", en(140, 10, 90, 24));
        let pintar = |r: &'static Relaciones<3, 0>| {
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [Q64::de_entero(240), Q64::de_entero(110)] };
            let d = Director::cargar(r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
            let mut px = std::vec![0u32; 240 * 110];
            // SAFETY: el buffer mide 240 × 110 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 240, 110, 240, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), &d, &[]);
            px
        };
        let (con, sin) = (pintar(&CON), pintar(&SIN));
        let en_px = |px: &std::vec::Vec<u32>, x: usize, y: usize| px[y * 240 + x] & 0xFF_FFFF;
        assert_eq!(en_px(&con, 16, 30), VERDE, "el botón, relleno de verde");
        let acento = Paleta::oscura().acento;
        let acento = (acento.r as u32) << 16 | (acento.g as u32) << 8 | acento.b as u32;
        assert_eq!(en_px(&sin, 16, 30), acento, "sin color, el acento del tema");
        assert_eq!(en_px(&con, 70, 80), AZUL, "el panel, de azul");
        let letra = (140..230).flat_map(|x| (10..34).map(move |y| (x, y)));
        assert!(letra.clone().any(|(x, y)| en_px(&con, x, y) == AMARILLO), "la etiqueta escribe en amarillo");
        assert!(!letra.clone().any(|(x, y)| en_px(&sin, x, y) == AMARILLO));
        // La letra del botón verde se lee: es blanca.
        assert!((10..130).flat_map(|x| (10..50).map(move |y| (x, y))).any(|(x, y)| en_px(&con, x, y) == 0xFF_FF_FF));
    }

    /// Los demás widgets también toman el color propio: lo que pintan con el acento del tema
    /// (la marca de la casilla, el lleno del deslizador y del progreso) sale de ese color.
    #[test]
    fn el_color_propio_llega_a_la_casilla_el_deslizador_y_el_progreso() {
        use rustgraph_aspecto::color::VIOLETA;
        use rustgraph_logica::en;
        let pintar = |con: bool| {
            let r: &'static mut Relaciones<3, 0> = std::boxed::Box::leak(std::boxed::Box::new(Relaciones::nueva()));
            for (k, w) in [widget::CASILLA, widget::DESLIZADOR, widget::PROGRESO].into_iter().enumerate() {
                r.agregar(w, "", en(10, 10 + 40 * k as i64, 200, 24), "").unwrap();
                let (_, max) = (r.fila(k as u8).unwrap().min, r.fila(k as u8).unwrap().max);
                r.valor(max).unwrap();
                if con {
                    r.poner_color(VIOLETA).unwrap();
                }
            }
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [Q64::de_entero(240), Q64::de_entero(140)] };
            let d = Director::cargar(r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
            let mut px = std::vec![0u32; 240 * 140];
            // SAFETY: el buffer mide 240 × 140 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 240, 140, 240, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), &d, &[]);
            px
        };
        let (con, sin) = (pintar(true), pintar(false));
        for (k, nombre) in ["casilla", "deslizador", "progreso"].into_iter().enumerate() {
            let franja = |px: &std::vec::Vec<u32>| (0..240).flat_map(|x| (10 + 40 * k..34 + 40 * k).map(move |y| (x, y))).any(|(x, y)| px[y * 240 + x] & 0xFF_FFFF == VIOLETA);
            assert!(franja(&con), "{nombre}: con color, pinta en violeta");
            assert!(!franja(&sin), "{nombre}: sin color, nada violeta");
        }
    }

    /// El relieve (versión 28): sombra debajo del botón y el cuerpo más claro arriba que
    /// abajo; sin él, plano. Con la capa Sombra apagada, plano otra vez.
    /// Y el botón cuadrado con `.oblongo()` es redondo: sus esquinas quedan sin pintar.
    #[test]
    fn el_relieve_da_volumen_y_el_oblongo_cuadrado_es_redondo() {
        use rustgraph_aspecto::color::AZUL;
        use rustgraph_logica::en;
        static PLANO: Relaciones<1, 0> = Relaciones::nueva().boton("", en(20, 10, 100, 40), "").color(AZUL);
        static RELIEVE: Relaciones<1, 0> = Relaciones::nueva().boton("", en(20, 10, 100, 40), "").color(AZUL).relieve();
        static REDONDO: Relaciones<1, 0> = Relaciones::nueva().boton("", en(20, 10, 40, 40), "").color(AZUL).oblongo();
        // Sobre un fondo gris: una sombra negra sobre negro no se vería.
        const GRIS: u32 = 0x40_40_40;
        let pintar = |r: &'static Relaciones<1, 0>, sin_sombra: bool| {
            let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [Q64::de_entero(140), Q64::de_entero(70)] };
            let mut d = Director::cargar(r, &app, [TensorWidget::nuevo()]).unwrap();
            if sin_sombra {
                assert!(d.encender(0, capa::SOMBRA, false));
            }
            let mut px = std::vec![GRIS; 140 * 70];
            // SAFETY: el buffer mide 140 × 70 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 140, 70, 140, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), &d, &[]);
            px
        };
        let luz = |v: u32| ((v >> 16) & 0xff) + ((v >> 8) & 0xff) + (v & 0xff);
        let (plano, relieve, cnc) = (pintar(&PLANO, false), pintar(&RELIEVE, false), pintar(&RELIEVE, true));
        // Debajo del botón (y = 52): con relieve hay sombra; plano, nada.
        assert_eq!(plano[52 * 140 + 70], GRIS, "plano: sin sombra debajo");
        assert!(luz(relieve[52 * 140 + 70]) < luz(GRIS), "relieve: la sombra asoma debajo");
        // El cuerpo: plano, parejo; con relieve, más claro arriba que abajo.
        assert_eq!(plano[14 * 140 + 30], plano[46 * 140 + 30]);
        assert!(luz(relieve[14 * 140 + 30]) > luz(relieve[46 * 140 + 30]), "relieve: más claro arriba");
        assert_eq!(cnc, plano, "con la capa Sombra apagada, el relieve vuelve a ser plano");
        // El redondo: el centro pintado; la esquina de su cuadro, no.
        let redondo = pintar(&REDONDO, false);
        assert_eq!(redondo[30 * 140 + 40] & 0xFF_FFFF, AZUL, "el centro, azul");
        assert_eq!(redondo[11 * 140 + 21], GRIS, "la esquina, sin pintar: es redondo");
    }

    /// La etiqueta con un texto de la app (versión 18): dice ese texto, igual que una etiqueta
    /// que lo tuviera fijo; sin él en la app, no carga.
    #[test]
    fn la_etiqueta_dice_el_texto_de_la_app() {
        let q = Q64::de_entero;
        let lugar = Lugar::En([q(10), q(10), q(200), q(24)]);
        let pintar = |d: &Director<[TensorWidget; 1], 1, 0>, textos: &[&str]| {
            let mut px = std::vec![0u32; 240 * 50];
            // SAFETY: el buffer mide 240 × 50 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 240, 50, 240, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), d, textos);
            px
        };
        let r: &'static mut Relaciones<1, 0> = std::boxed::Box::leak(std::boxed::Box::new(Relaciones::nueva()));
        r.agregar(widget::ETIQUETA, "", lugar, "").unwrap();
        r.titulo_de("tiempo").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &["tiempo"], paneles: &[], pantalla: [q(240), q(50)] };
        let d = Director::cargar(r, &app, [TensorWidget::nuevo()]).unwrap();
        let fijo: &'static mut Relaciones<1, 0> = std::boxed::Box::leak(std::boxed::Box::new(Relaciones::nueva()));
        fijo.agregar(widget::ETIQUETA, "0:12.5 / 1:30.0", lugar, "").unwrap();
        let df = Director::cargar(fijo, &Aplicacion { textos: &[], ..app }, [TensorWidget::nuevo()]).unwrap();
        assert!(pintar(&d, &["0:12.5 / 1:30.0"]) == pintar(&df, &[]));
        assert!(pintar(&d, &["0:13.0 / 1:30.0"]) != pintar(&df, &[]), "cambia con el texto");
        let sin = Aplicacion { textos: &[], ..app };
        assert!(Director::cargar(r, &sin, [TensorWidget::nuevo()]).is_err());
    }

    /// El deslizador que es solo el riel (versión 18): de lado a lado, sin el nombre ni el
    /// número (con cualquier etiqueta se ve igual), y se arrastra como el de siempre.
    #[test]
    fn el_deslizador_solo_riel_va_de_lado_a_lado() {
        use rustgraph_catalogo::variante;
        use rustgraph_logica::director::medida;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let cargar = |nombre: &'static str| {
            let r: &'static mut Relaciones<1, 0> = std::boxed::Box::leak(std::boxed::Box::new(Relaciones::nueva()));
            r.agregar(widget::DESLIZADOR, nombre, Lugar::En([q(20), q(10), q(400), q(30)]), "ir").unwrap();
            r.variante(variante::RIEL).unwrap();
            r.rango(q(0), q(1000)).unwrap();
            let app = Aplicacion { funciones: &["ir"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(500), q(60)] };
            Director::cargar(r, &app, [TensorWidget::nuevo()]).unwrap()
        };
        let mut d = cargar("Tiempo");
        let z = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        assert_eq!(z, [20 + medida::RIEL_MARGEN, 10, 400 - 2 * medida::RIEL_MARGEN, 30]);
        // Un clic en la mitad: la mitad del rango; arrastrado hasta afuera, el máximo.
        d.vuelta(&Entrada::en(z[0] + z[2] / 2, 25, Suceso::Clic), 0);
        assert_eq!(d.valor(0), Some(q(1000 * (z[2] / 2) / z[2])));
        d.vuelta(&Entrada::en(900, 25, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(900, 25, Suceso::Suelto), 0);
        assert_eq!(d.valor(0), Some(q(1000)));
        // Sin texto: con otra etiqueta, los mismos puntos.
        let pintar = |d: &Director<[TensorWidget; 1], 1, 0>| {
            let mut px = std::vec![0u32; 500 * 60];
            // SAFETY: el buffer mide 500 × 60 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 500, 60, 500, 16, 8, 0) };
            dibujar_todos(&s, &Paleta::oscura(), d, &[]);
            px
        };
        let mut otro = cargar("");
        assert!(otro.poner_valor(0, q(1000)));
        assert!(pintar(&d) == pintar(&otro), "sin el nombre ni el número");
    }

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

    /// La desplegable y el menú, cerrados y abiertos, con el puntero, con el foco y con los dos
    /// temas, se ven como se anotó (cuando daban los mismos píxeles que los de antes).
    #[test]
    fn la_desplegable_y_el_menu_se_ven_cerrados_y_abiertos() {
        let mut huellas = Huellas::nuevas("la_desplegable_y_el_menu_se_ven_cerrados_y_abiertos");
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(360), q(200)] };
        let opciones = ["Pino", "Roble", "Cedro"];
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; 360 * 200];
            // SAFETY: el buffer mide 360 × 200 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 360, 200, 360, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, 360, 200), p.fondo);
            f(&s);
            px
        };
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (elegida, abierta, encima, foco) in [(0, false, false, false), (1, false, true, false), (2, false, false, true), (1, true, false, false), (0, true, true, true)] {
                for menu in [false, true] {
                    let mut r: Relaciones<1, 3> = Relaciones::nueva();
                    let (w, lugar) = if menu { (widget::MENU, [q(12), q(10), q(110), q(30)]) } else { (widget::DESPLEGABLE, [q(12), q(10), q(150), q(30)]) };
                    r.agregar(w, "Archivo", Lugar::En(lugar), "").unwrap();
                    for o in opciones {
                        r.opcion(Opcion::nueva(o, "")).unwrap();
                    }
                    if !menu {
                        r.valor(q(elegida as i64)).unwrap();
                    }
                    let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                    let (x, y) = if encima { (20, 20) } else { (350, 190) };
                    if abierta {
                        d.vuelta(&Entrada::en(20, 20, Suceso::Clic), 0);
                    }
                    d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
                    if foco {
                        assert!(d.enfocar(0));
                    }
                    huellas.imagen(&pintar(&p, &|s| dibujar(s, &p, &d, 0, &[])));
                }
            }
        }
        huellas.comprobar(HUELLAS_LA_DESPLEGABLE_Y_EL_MENU_SE_VEN_CERRADOS_Y_ABIERTOS);
    }

    /// El menú contextual se ve como se anotó (cuando daba los mismos píxeles que el de antes):
    /// abierto en el medio, contra el borde de la derecha y de abajo (se corre y se abre hacia
    /// arriba), con una orden apagada, con una raya y con el puntero encima de una orden.
    #[test]
    fn el_contextual_se_ve_donde_se_abre() {
        let mut huellas = Huellas::nuevas("el_contextual_se_ve_donde_se_abre");
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let (ancho, alto) = (400, 300);
        let pantalla = Rect::new(0, 0, ancho, alto);
        let mut r: Relaciones<1, 4> = Relaciones::nueva();
        r.agregar(widget::CONTEXTUAL, "", Lugar::En([q(0), q(0), q(ancho as i64), q(alto as i64)]), "").unwrap();
        r.opcion(Opcion::nueva("Cortar", "x").atajo("Ctrl+X")).unwrap();
        r.opcion(Opcion::nueva("Copiar", "x").atajo("Ctrl+C").si("hay_copia")).unwrap();
        r.opcion(Opcion::nueva("Pegar", "x").atajo("Ctrl+V")).unwrap();
        r.opcion(Opcion::nueva("Seleccionar todo", "x").atajo("Ctrl+A").raya()).unwrap();
        let app = Aplicacion { funciones: &["x"], condiciones: &["hay_copia"], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(pantalla, p.vista);
            f(&s);
            px
        };
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (x, y) in [(100, 100), (390, 290), (5, 280), (300, 10)] {
                for apagada in [false, true] {
                    // Encima de ninguna, de la primera, de la apagada y de la que lleva la raya.
                    for sobre in [None, Some(0), Some(1), Some(3)] {
                        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                        let cond = if apagada { 0 } else { 1 };
                        d.vuelta(&Entrada::en(x, y, Suceso::ClicDerecho), cond);
                        if let Some(k) = sobre {
                            let caja = rect_de(d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)));
                            let rr = rect_renglon(d.tensor(0).unwrap(), caja, k);
                            let (px, py) = (rr.x + 20, rr.y + 10);
                            d.vuelta(&Entrada::en(px as i64, py as i64, Suceso::Movio), cond);
                        }
                        huellas.imagen(&pintar(&p, &|s| dibujar_todos(s, &p, &d, &[])));
                    }
                }
            }
        }
        huellas.comprobar(HUELLAS_EL_CONTEXTUAL_SE_VE_DONDE_SE_ABRE);
    }

    /// La cinta (versión 17): una fila de pestañas (botones con ícono como pestañas: la
    /// alternada es la elegida) y una franja de botones por pestaña, que se ve solo con su
    /// condición (`ver`, con todo lo de adentro). Los grandes miden lo de su texto (al menos 50),
    /// los chicos van de a tres en una columna que mide lo de su más ancho; la ayuda es aparte
    /// del texto, y el dibujo de cada uno lo hace la app.
    #[test]
    fn la_cinta_acomoda_esconde_y_ayuda() {
        use rustgraph_catalogo::variante;
        use rustgraph_logica::director::medida;
        use rustgraph_logica::{ErrorRelacion, Suceso};
        let q = Q64::de_entero;
        let dentro = |de: u8| Lugar::Dentro { de, ancho: q(0), alto: q(0) };
        let mut r: Relaciones<12, 0> = Relaciones::nueva();
        r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(70), q(600), q(24)]), "").unwrap(); // 0
        r.variante(variante::PESTANA).unwrap();
        for (nombre, cual) in [("Material", "pestana_0"), ("Sketch", "pestana_1")] {
            r.agregar(widget::HERRAMIENTA, nombre, dentro(0), cual).unwrap(); // 1, 2
            r.variante(variante::PESTANA).unwrap();
            r.activo_si(cual).unwrap();
        }
        r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(600), q(70)]), "").unwrap(); // 3
        r.ver("pestana_0").unwrap();
        r.agregar(widget::HERRAMIENTA, "Nuevo", dentro(3), "nuevo").unwrap(); // 4
        r.variante(variante::GRANDE).unwrap();
        r.ayuda("Trabajo nuevo").unwrap();
        r.agregar(widget::HERRAMIENTA, "Propiedades físicas", dentro(3), "nuevo").unwrap(); // 5
        r.variante(variante::GRANDE).unwrap();
        r.agregar(widget::SEPARADOR, "", dentro(3), "").unwrap(); // 6
        r.agregar(widget::COLUMNA, "", dentro(3), "").unwrap(); // 7
        for (k, t) in ["Mover", "Matriz circular", "Rotar"].iter().enumerate() {
            r.agregar(widget::HERRAMIENTA, t, dentro(7), "mover").unwrap(); // 8, 9, 10
            r.variante(variante::CHICA).unwrap();
            if k == 0 {
                r.ayuda("Mover lo elegido (W)").unwrap();
            }
        }
        r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(600), q(70)]), "").unwrap(); // 11
        r.ver("pestana_1").unwrap();
        let app = Aplicacion { funciones: &["pestana_0", "pestana_1", "nuevo", "mover"], condiciones: &["pestana_0", "pestana_1"], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 12, _>(|_| TensorWidget::nuevo())).unwrap();
        let lugar = |d: &Director<[TensorWidget; 12], 12, 0>, e: u8| d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let chico = |t: &str| ancho_texto_con(t, &Fuente::PEQUENA) as i64;
        // Las pestañas: pegadas arriba, a lo alto de la fila menos su raya, con aire a los lados.
        assert_eq!(lugar(&d, 1), [6, 70, chico("Material") + 28, 23]);
        // Los grandes: lo de su texto, al menos 50; a lo alto, la franja menos 4 arriba y abajo.
        assert_eq!(lugar(&d, 4), [6, 4, 50, 62], "«Nuevo» es corto: 50");
        assert_eq!(lugar(&d, 5)[2], chico("Propiedades físicas") + 12);
        // Los chicos, uno debajo del otro, a lo ancho de su columna (la del más ancho).
        let col = lugar(&d, 7);
        assert_eq!(col[2], chico("Matriz circular") + medida::LADO_CHICA + 12);
        for (k, e) in [8u8, 9, 10].iter().enumerate() {
            assert_eq!(lugar(&d, *e), [col[0], col[1] + k as i64 * (medida::ALTO_CHICA + 1), col[2], medida::ALTO_CHICA]);
        }
        // Lo que se ve: la franja de la pestaña elegida, con lo de adentro.
        let vivo = |d: &Director<[TensorWidget; 12], 12, 0>, e: u8| d.tensor(e).unwrap().visible();
        d.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0b10);
        assert!(!vivo(&d, 3) && !vivo(&d, 4) && !vivo(&d, 9) && vivo(&d, 11));
        assert!(d.tensor(2).unwrap().bits(c0::ESTADO) & rustgraph_logica::tensor::estado::ACTIVO != 0, "«Sketch» es la elegida");
        // Escondido no se toca.
        let [x, y, w, h] = lugar(&d, 4);
        let (cx, cy) = (x + w / 2, y + h / 2);
        d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0b10);
        assert!(d.vuelta(&Entrada::en(cx, cy, Suceso::Suelto), 0b10).funciones().is_empty());
        // Un clic en «Material»: su función; y con su condición se ve su franja otra vez.
        let [x, y, ..] = lugar(&d, 1);
        d.vuelta(&Entrada::en(x + 5, y + 5, Suceso::Clic), 0b10);
        assert_eq!(d.vuelta(&Entrada::en(x + 5, y + 5, Suceso::Suelto), 0b10).funciones(), &[0]);
        d.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0b01);
        assert!(vivo(&d, 3) && vivo(&d, 4) && vivo(&d, 9) && !vivo(&d, 11), "lo de adentro vuelve");
        d.vuelta(&Entrada::en(cx, cy, Suceso::Clic), 0b01);
        assert_eq!(d.vuelta(&Entrada::en(cx, cy, Suceso::Suelto), 0b01).funciones(), &[2]);
        // La ayuda es la suya (o la etiqueta), y su zona mide lo de ese texto.
        assert_eq!(d.ayuda(4), Some("Trabajo nuevo"));
        assert_eq!(d.ayuda(5), Some("Propiedades físicas"));
        assert_eq!(d.tensor(8).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X))[2].piso(), chico("Mover lo elegido (W)") + 2 * medida::RELLENO_AYUDA);
        // El dibujo lo hace la app: el grande con 28 de lado y el chico con 16.
        struct Dibujos(core::cell::RefCell<std::vec::Vec<(u8, u32)>>);
        impl Renglones for Dibujos {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn dibujar_icono(&self, e: u8, _k: usize, _s: &Surface, _cx: i32, _cy: i32, lado: u32, _b: Rgb, _a: Rgb) {
                self.0.borrow_mut().push((e, lado));
            }
        }
        let dib = Dibujos(core::cell::RefCell::new(std::vec::Vec::new()));
        let mut px = std::vec![0u32; 600 * 400];
        // SAFETY: el buffer mide 600 × 400 y vive mientras se usa la vista.
        let sup = unsafe { Surface::new(px.as_mut_ptr(), 600, 400, 600, 16, 8, 0) };
        dibujar_todos_con(&sup, &Paleta::oscura(), &d, &[], &dib);
        assert_eq!(*dib.0.borrow(), std::vec![(4, 28), (5, 28), (8, 16), (9, 16), (10, 16)], "las pestañas no llevan dibujo");
        // La ayuda aparte es del botón con ícono, y lo que aparece solo no se esconde con ver.
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::BOTON, "a", Lugar::En([q(0); 4]), "").unwrap();
        assert_eq!(r.ayuda("x"), Err(ErrorRelacion::SoloHerramienta));
        r.agregar(widget::CONTEXTUAL, "", Lugar::En([q(0), q(0), q(100), q(100)]), "").unwrap();
        assert_eq!(r.ver("x"), Err(ErrorRelacion::NoSeEsconde));
    }

    /// El menú contextual con órdenes que se esconden (versión 16): se ven las que tienen
    /// sentido (las de `ver`), juntas, cada raya con su orden y ninguna arriba de todo; el clic y las flechas eligen la que se ve (su función es la de
    /// la tabla) y el menú mide lo que miden. Lleva título (un texto de la app, que lo agranda si
    /// es largo) y el lugar de los dibujos, que hace la app con el número de la opción. De dos
    /// menús en la misma zona aparece el que tiene su condición; si se apaga a la vista, se
    /// esconde. Fuera del contextual, el título, los dibujos y `ver` no se aceptan.
    #[test]
    fn el_contextual_esconde_ordenes_y_lleva_titulo_y_dibujos() {
        use rustgraph_logica::director::medida;
        use rustgraph_logica::{ErrorRelacion, Suceso};
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let zona = Lugar::En([q(0), q(0), q(400), q(300)]);
        let mut r: Relaciones<2, 6> = Relaciones::nueva();
        r.agregar(widget::CONTEXTUAL, "Croquis", zona, "").unwrap();
        r.si("en_croquis").unwrap();
        r.titulo_de("elegido").unwrap();
        r.con_iconos().unwrap();
        r.opcion(Opcion::nueva("Línea", "linea").ver("hay_linea")).unwrap();
        r.opcion(Opcion::nueva("Cortar adentro", "cortar").ver("hay_contorno").raya()).unwrap();
        r.opcion(Opcion::nueva("Cortar alrededor", "rodear").ver("hay_contorno")).unwrap();
        r.opcion(Opcion::nueva("Borrar", "borrar").raya()).unwrap();
        r.agregar(widget::CONTEXTUAL, "Vista", zona, "").unwrap();
        r.si("en_vista").unwrap();
        r.opcion(Opcion::nueva("Isométrica", "iso")).unwrap();
        r.opcion(Opcion::nueva("Encuadrar", "encuadrar").raya()).unwrap();
        const CROQUIS: u128 = 1;
        const CONTORNO: u128 = 2;
        const VISTA: u128 = 4;
        const LINEA: u128 = 8;
        let app = Aplicacion {
            funciones: &["linea", "cortar", "rodear", "borrar", "iso", "encuadrar"],
            condiciones: &["en_croquis", "hay_contorno", "en_vista", "hay_linea"],
            textos: &["elegido"],
            paneles: &[],
            pantalla: [q(400), q(300)],
        };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        d.poner_textos(&["Croquis"]).unwrap();
        let t = |d: &Director<[TensorWidget; 2], 2, 6>, e: u8| d.tensor(e).unwrap().clone();
        let alto = |n: i64, rayas: i64| n * medida::ALTO_CONTEXTUAL + rayas * 9 + 2 * medida::MARGEN_CONTEXTUAL + medida::TITULO_CONTEXTUAL;
        let clic_en = |d: &mut Director<[TensorWidget; 2], 2, 6>, k: usize, cond: u128| {
            let tt = d.tensor(0).unwrap().clone();
            let rr = rect_renglon(&tt, rect_de(tt.rect(Dir::c0(c0::LUGAR_X))), k);
            d.vuelta(&Entrada::en(rr.x as i64 + 30, rr.y as i64 + 10, Suceso::Clic), cond).funciones().to_vec()
        };
        // Todo a la vista: cuatro órdenes, dos rayas, el título arriba y el lugar de los dibujos.
        let todo = CROQUIS | CONTORNO | LINEA;
        let s = d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), todo);
        assert!(s.tomado && t(&d, 0).visible() && !t(&d, 1).visible(), "aparece el que tiene su condición");
        assert_eq!(t(&d, 0).entero(c0::RENGLONES), 4);
        assert_eq!(t(&d, 0).bits(c0::RAYAS), 0b1010);
        assert_eq!(t(&d, 0).entero(c0::ARRIBA), medida::TITULO_CONTEXTUAL);
        assert_eq!(t(&d, 0).entero(c0::IZQUIERDA), medida::ICONO_CONTEXTUAL);
        assert_eq!(t(&d, 0).rect(Dir::c0(c0::LUGAR_X))[3].piso(), alto(4, 2));
        assert_eq!(clic_en(&mut d, 3, todo), std::vec![3], "«Borrar»");
        // Sin contorno: «Línea» y «Borrar», con la raya de «Borrar»; el menú se achica.
        let solo = CROQUIS | LINEA;
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), solo);
        assert_eq!(t(&d, 0).entero(c0::RENGLONES), 2);
        assert_eq!(t(&d, 0).bits(c0::RAYAS), 0b10);
        assert_eq!(t(&d, 0).rect(Dir::c0(c0::LUGAR_X))[3].piso(), alto(2, 1));
        assert_eq!((d.opcion_de(0, 0), d.opcion_de(0, 1), d.opcion_de(0, 2)), (Some(0), Some(3), None));
        assert_eq!(clic_en(&mut d, 1, solo), std::vec![3], "el segundo que se ve es «Borrar»");
        // Las flechas y Enter: abajo, abajo da la vuelta a «Línea».
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), solo);
        for _ in 0..3 {
            d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ABAJO)), solo);
        }
        assert_eq!(t(&d, 0).entero(c0::MARCADO), 0);
        assert_eq!(d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ENTER)), solo).funciones(), &[0]);
        // Sin «Línea»: arriba de todo no va raya (la de «Cortar adentro» se va).
        let sin_linea = CROQUIS | CONTORNO;
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), sin_linea);
        assert_eq!(t(&d, 0).entero(c0::RENGLONES), 3);
        assert_eq!(t(&d, 0).bits(c0::RAYAS), 0b100);
        assert_eq!(clic_en(&mut d, 0, sin_linea), std::vec![1], "«Cortar adentro»");
        // Un título largo lo agranda.
        let ancho = t(&d, 0).rect(Dir::c0(c0::LUGAR_X))[2].piso();
        let largo = "Croquis en la cara de arriba del bloque";
        d.poner_textos(&[largo]).unwrap();
        let w = t(&d, 0).rect(Dir::c0(c0::LUGAR_X))[2].piso();
        assert!(w > ancho && w >= ancho_texto_con(largo, &Fuente::NEGRITA) as i64 + 24, "{w}");
        // En la vista aparece el otro; y el del croquis, si se apaga a la vista, se esconde.
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), todo);
        assert!(t(&d, 0).visible());
        d.vuelta(&Entrada::en(100, 100, Suceso::Nada), VISTA);
        assert!(!t(&d, 0).visible(), "apagado, se esconde");
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), VISTA);
        assert!(t(&d, 1).visible() && !t(&d, 0).visible());
        assert_eq!(t(&d, 1).entero(c0::ARRIBA), 0, "sin título");
        assert_eq!(t(&d, 1).entero(c0::IZQUIERDA), 0, "sin dibujos");
        assert_eq!(d.titulo(1, &["x"]), None);
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ESC)), VISTA);
        // El dibujo: la app hace el de cada opción que se ve (con su número en la tabla); el
        // título es el texto de la app.
        struct Dibujos(core::cell::RefCell<std::vec::Vec<usize>>);
        impl Renglones for Dibujos {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn dibujar_icono(&self, _e: u8, k: usize, s: &Surface, cx: i32, cy: i32, _lado: u32, _base: Rgb, acento: Rgb) {
                self.0.borrow_mut().push(k);
                s.fill_rect(Rect::new(cx - 4, cy - 4, 8, 8), acento);
            }
        }
        let pintar = |d: &Director<[TensorWidget; 2], 2, 6>, textos: &[&str], dib: &Dibujos| {
            let mut px = std::vec![0u32; 400 * 300];
            // SAFETY: el buffer mide 400 × 300 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 400, 300, 400, 16, 8, 0) };
            dibujar_todos_con(&s, &Paleta::oscura(), d, textos, dib);
            px
        };
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), solo);
        let dib = Dibujos(core::cell::RefCell::new(std::vec::Vec::new()));
        let a = pintar(&d, &["Croquis"], &dib);
        assert_eq!(*dib.0.borrow(), std::vec![0, 3], "los dibujos de «Línea» y «Borrar»");
        let b = pintar(&d, &["Pieza"], &dib);
        assert!(a != b, "el título es el texto de la app");
        // Fuera del contextual no van (el título, sí en la etiqueta: lo que dice).
        let mut r: Relaciones<2, 2> = Relaciones::nueva();
        r.agregar(widget::ETIQUETA, "", zona, "").unwrap();
        assert_eq!(r.titulo_de("x"), Ok(()));
        r.agregar(widget::CAJA, "", zona, "").unwrap();
        assert_eq!(r.titulo_de("x"), Err(ErrorRelacion::SoloContextual));
        assert_eq!(r.con_iconos(), Err(ErrorRelacion::SoloContextual));
        assert_eq!(r.opcion(Opcion::nueva("a", "a").ver("x")), Err(ErrorRelacion::SoloContextual));
        // Lo que se ve tiene que entrar a lo alto en su zona: si no, no aparece y la vuelta lo
        // dice. Lo que no se esconde nunca tiene que entrar ya al cargar.
        let chica = |alto: i64| {
            let mut r: Relaciones<1, 6> = Relaciones::nueva();
            r.agregar(widget::CONTEXTUAL, "Chico", Lugar::En([q(0), q(0), q(400), q(alto)]), "").unwrap();
            r.opcion(Opcion::nueva("Siempre", "a")).unwrap();
            for _ in 0..5 {
                r.opcion(Opcion::nueva("A veces", "a").ver("muchas")).unwrap();
            }
            r
        };
        let app = Aplicacion { funciones: &["a"], condiciones: &["muchas"], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let r = chica(120);
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::ClicDerecho), 1);
        assert_eq!(s.no_entra, Some(0), "seis no entran en 120");
        assert!(!d.tensor(0).unwrap().visible());
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::ClicDerecho), 0);
        assert_eq!(s.no_entra, None);
        assert!(d.tensor(0).unwrap().visible(), "una sola entra");
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::Nada), 1);
        assert_eq!(s.no_entra, None, "sin el clic derecho no se lo llamó");
        let r = chica(20);
        let err = Director::cargar(&r, &app, [TensorWidget::nuevo()]).err().expect("la que no se esconde no entra");
        assert_eq!(err.tipo, rustgraph_logica::TipoError::NoEntra);
    }

    /// El menú contextual aparece con el clic derecho y toma ese clic; se elige con el clic
    /// (corre la función de la orden y se esconde) o con las flechas (salteando la apagada y
    /// dando la vuelta) y Enter; el clic en la raya no elige nada; Esc lo esconde; un clic
    /// afuera lo esconde y es de la app; otro clic derecho lo lleva a otro lado.
    #[test]
    fn el_contextual_aparece_elige_y_se_esconde() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 4> = Relaciones::nueva();
        r.agregar(widget::CONTEXTUAL, "", Lugar::En([q(0), q(0), q(400), q(300)]), "").unwrap();
        r.opcion(Opcion::nueva("Cortar", "cortar")).unwrap();
        r.opcion(Opcion::nueva("Copiar", "copiar").si("hay_copia")).unwrap();
        r.opcion(Opcion::nueva("Pegar", "pegar")).unwrap();
        r.opcion(Opcion::nueva("Todo", "todo").raya()).unwrap();
        let app = Aplicacion { funciones: &["cortar", "copiar", "pegar", "todo"], condiciones: &["hay_copia"], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        fn t<'d>(d: &'d Director<'_, [TensorWidget; 1], 1, 4>) -> &'d TensorWidget {
            d.tensor(0).unwrap()
        }
        assert!(!t(&d).visible(), "nace escondido");
        // Un clic izquierdo no lo abre.
        let s = d.vuelta(&Entrada::en(100, 100, Suceso::Clic), 1);
        assert!(!t(&d).visible() && !s.tomado);
        // El clic derecho lo abre ahí y es suyo.
        let s = d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), 1);
        assert!(t(&d).visible() && s.tomado);
        let lugar = t(&d).rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!((lugar[0], lugar[1]), (100, 100));
        let caja = rect_de(t(&d).rect(Dir::c0(c0::LUGAR_X)));
        let renglon = |d: &Director<[TensorWidget; 1], 1, 4>, k: usize| rect_renglon(t(d), caja, k);
        // Un clic en «Pegar»: corre «pegar» y se esconde.
        let rp = renglon(&d, 2);
        let s = d.vuelta(&Entrada::en(rp.x as i64 + 5, rp.y as i64 + 5, Suceso::Clic), 1);
        assert_eq!(s.funciones(), &[2]);
        assert!(!t(&d).visible());
        // Con «Copiar» apagada, las flechas la saltean: abajo, abajo → «Pegar»; Enter la elige.
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), 0);
        for _ in 0..2 {
            assert!(d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ABAJO)), 0).tomado);
        }
        assert_eq!(t(&d).entero(c0::MARCADO), 2);
        // Arriba dos veces: «Cortar» y da la vuelta hasta «Todo».
        d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ARRIBA)), 0);
        d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ARRIBA)), 0);
        assert_eq!(t(&d).entero(c0::MARCADO), 3);
        let s = d.vuelta(&Entrada::en(100, 100, Suceso::Tecla(codigo::ENTER)), 0);
        assert_eq!(s.funciones(), &[3]);
        assert!(!t(&d).visible());
        // El hueco de la raya no es de nadie: no elige, sigue abierto.
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), 1);
        let rt = renglon(&d, 3);
        let s = d.vuelta(&Entrada::en(rt.x as i64 + 5, rt.y as i64 - 4, Suceso::Clic), 1);
        assert!(s.funciones().is_empty() && t(&d).visible() && s.tomado);
        // Un clic en una apagada tampoco.
        let rc = renglon(&d, 1);
        let s = d.vuelta(&Entrada::en(rc.x as i64 + 5, rc.y as i64 + 5, Suceso::Clic), 0);
        assert!(s.funciones().is_empty() && t(&d).visible());
        // Otro clic derecho, en otro lado: lo lleva ahí.
        d.vuelta(&Entrada::en(300, 250, Suceso::ClicDerecho), 1);
        let l = t(&d).rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert!(t(&d).visible() && l[0] + l[2] <= 400 && l[1] + l[3] <= 300 && l[1] < 250, "se corre y se abre hacia arriba: {l:?}");
        // Esc lo esconde y es suyo.
        let s = d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ESC)), 1);
        assert!(!t(&d).visible() && s.tomado);
        // Un clic afuera lo esconde y el clic es de la app.
        d.vuelta(&Entrada::en(100, 100, Suceso::ClicDerecho), 1);
        let s = d.vuelta(&Entrada::en(380, 20, Suceso::Clic), 1);
        assert!(!t(&d).visible() && !s.tomado);
        // Escondido, las flechas y Enter son de la app.
        assert!(!d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 1).tomado);
        assert!(!d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ENTER)), 1).tomado);
    }

    /// La raya sirve en cualquier lista: en la desplegable la lista crece lo que ocupa la raya
    /// y el clic debajo de ella elige la orden que corresponde.
    #[test]
    fn la_raya_corre_los_renglones_de_cualquier_lista() {
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let cargar = |raya: bool| {
            let mut r: Relaciones<1, 3> = Relaciones::nueva();
            r.agregar(widget::DESPLEGABLE, "M", Lugar::En([q(0), q(0), q(150), q(30)]), "m").unwrap();
            r.opcion(Opcion::nueva("Pino", "")).unwrap();
            r.opcion(Opcion::nueva("Roble", "")).unwrap();
            let o = Opcion::nueva("Cedro", "");
            r.opcion(if raya { o.raya() } else { o }).unwrap();
            r
        };
        let (sin, con) = (cargar(false), cargar(true));
        let app = Aplicacion { funciones: &["m"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut a = Director::cargar(&sin, &app, [TensorWidget::nuevo()]).unwrap();
        let mut b = Director::cargar(&con, &app, [TensorWidget::nuevo()]).unwrap();
        let alto = |d: &Director<[TensorWidget; 1], 1, 3>| d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X))[3].piso();
        assert_eq!(alto(&b), alto(&a) + ALTO_RAYA);
        // Abiertas; el clic en el lugar de «Cedro» de la que tiene raya.
        a.vuelta(&Entrada::en(20, 10, Suceso::Clic), 0);
        b.vuelta(&Entrada::en(20, 10, Suceso::Clic), 0);
        let t = b.tensor(0).unwrap();
        let caja = rect_de(t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)));
        let cedro = rect_renglon(t, caja, 2);
        b.vuelta(&Entrada::en(cedro.x as i64 + 5, cedro.y as i64 + 5, Suceso::Clic), 0);
        assert_eq!(b.valor(0), Some(q(2)));
    }

    /// La barra de menú (la barra y sus títulos, cada uno su fila) se ve como se anotó (cuando
    /// daba los mismos píxeles que la de antes): cerrada, con el puntero sobre un título,
    /// abierta, con el puntero sobre una orden (habilitada o apagada), pasando a otro título con
    /// el puntero y con la flecha de la derecha.
    #[test]
    fn la_barra_se_ve_cerrada_abierta_y_pasando() {
        let mut huellas = Huellas::nuevas("la_barra_se_ve_cerrada_abierta_y_pasando");
        use crate::menu::ALTO_BARRA;
        use motor::Point2D;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (800u32, 400u32);
        let mut r: Relaciones<3, 5> = Relaciones::nueva();
        r.agregar(widget::BARRA, "", Lugar::En([q(0), q(0), q(ancho as i64), q(ALTO_BARRA as i64)]), "").unwrap();
        let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
        r.agregar(widget::TITULO, "Archivo", dentro, "").unwrap();
        r.opcion(Opcion::nueva("Abrir…", "x").atajo("Ctrl+O")).unwrap();
        r.opcion(Opcion::nueva("Guardar", "x").atajo("Ctrl+S").si("hay")).unwrap();
        r.opcion(Opcion::nueva("Salir", "x").raya()).unwrap();
        r.agregar(widget::TITULO, "Ver", dentro, "").unwrap();
        r.opcion(Opcion::nueva("Simulación", "x")).unwrap();
        r.opcion(Opcion::nueva("Rejilla", "x").atajo("G")).unwrap();
        let app = Aplicacion { funciones: &["x"], condiciones: &["hay"], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.vista);
            f(&s);
            px
        };
        // Un suceso en (x, y).
        enum Paso { Mover(i32, i32), Clic(i32, i32), Tecla(u32) }
        let casos: &[(&str, bool, &[Paso])] = &[
            ("cerrada", false, &[]),
            ("puntero sobre «Ver»", false, &[Paso::Mover(110, 20)]),
            ("abierta", false, &[Paso::Clic(40, 20)]),
            ("sobre «Guardar»", false, &[Paso::Clic(40, 20), Paso::Mover(60, 95)]),
            ("sobre «Guardar» apagada", true, &[Paso::Clic(40, 20), Paso::Mover(60, 95)]),
            ("sobre «Salir» (con raya)", false, &[Paso::Clic(40, 20), Paso::Mover(60, 135)]),
            ("pasa a «Ver» con el puntero", false, &[Paso::Clic(40, 20), Paso::Mover(110, 20)]),
            ("pasa a «Ver» con la flecha", false, &[Paso::Clic(40, 20), Paso::Tecla(codigo::DERECHA), Paso::Tecla(codigo::ABAJO)]),
            ("vuelve a «Archivo» dando la vuelta", false, &[Paso::Clic(110, 20), Paso::Tecla(codigo::DERECHA), Paso::Tecla(codigo::ARRIBA)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (_nombre, apagada, pasos) in casos {
                let cond = if *apagada { 0 } else { 1 };
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
                let mut puntero = Point2D::new(0, 0);
                for paso in pasos.iter() {
                    let entrada = match *paso {
                        Paso::Mover(x, y) => Entrada::en(x as i64, y as i64, Suceso::Movio),
                        Paso::Clic(x, y) => Entrada::en(x as i64, y as i64, Suceso::Clic),
                        Paso::Tecla(k) => Entrada::en(puntero.x as i64, puntero.y as i64, Suceso::Tecla(k)),
                    };
                    if let Paso::Mover(x, y) | Paso::Clic(x, y) = *paso {
                        puntero = Point2D::new(x, y);
                    }
                    d.vuelta(&entrada, cond);
                }
                huellas.imagen(&pintar(&p, &|s| dibujar_todos(s, &p, &d, &[])));
            }
        }
        huellas.comprobar(HUELLAS_LA_BARRA_SE_VE_CERRADA_ABIERTA_Y_PASANDO);
    }

    /// La barra: un clic en un título abre su lista y es suyo; una orden corre su función y
    /// cierra; la apagada no; Esc cierra; con uno abierto, otro clic en otro título lo cambia y
    /// queda uno solo abierto; las flechas de los costados son de la barra solo con uno
    /// abierto; un título que no entra en la barra lo dice.
    #[test]
    fn la_barra_abre_elige_y_pasa() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<3, 3> = Relaciones::nueva();
        r.agregar(widget::BARRA, "", Lugar::En([q(0), q(0), q(600), q(44)]), "").unwrap();
        let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
        r.agregar(widget::TITULO, "Archivo", dentro, "").unwrap();
        r.opcion(Opcion::nueva("Abrir", "abrir")).unwrap();
        r.opcion(Opcion::nueva("Guardar", "guardar").si("hay")).unwrap();
        r.agregar(widget::TITULO, "Ver", dentro, "").unwrap();
        r.opcion(Opcion::nueva("Rejilla", "rejilla")).unwrap();
        let app = Aplicacion { funciones: &["abrir", "guardar", "rejilla"], condiciones: &["hay"], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        let abierto = |d: &Director<[TensorWidget; 3], 3, 3>, e: u8| d.tensor(e).unwrap().bits(c0::ESTADO) & estado::ABIERTO != 0;
        let lugar = |d: &Director<[TensorWidget; 3], 3, 3>, e: u8| d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        // En fila: «Ver» empieza donde termina «Archivo».
        let (a, v) = (lugar(&d, 1), lugar(&d, 2));
        assert_eq!((a[0], a[1], a[3]), (4, 3, 38));
        assert_eq!(v[0], a[0] + a[2]);
        // Sin nada abierto, las flechas son de la app.
        assert!(!d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::DERECHA)), 1).tomado);
        // Clic en «Archivo»: abre y es suyo.
        assert!(d.vuelta(&Entrada::en(20, 20, Suceso::Clic), 1).tomado);
        assert!(abierto(&d, 1));
        // Clic en «Ver»: queda solo «Ver» abierto.
        d.vuelta(&Entrada::en(v[0] as i64 + 5, 20, Suceso::Clic), 1);
        assert!(!abierto(&d, 1) && abierto(&d, 2));
        // La flecha de la izquierda: a «Archivo», y es de la barra.
        assert!(d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::IZQUIERDA)), 1).tomado);
        assert!(abierto(&d, 1) && !abierto(&d, 2));
        // «Guardar» apagada: abajo, abajo → «Abrir» (salteada y dando la vuelta); Enter corre.
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 0);
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 0);
        let s = d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ENTER)), 0);
        assert_eq!(s.funciones(), &[0]);
        assert!(!abierto(&d, 1));
        // Clic en «Guardar» habilitada: corre y cierra.
        d.vuelta(&Entrada::en(20, 20, Suceso::Clic), 1);
        let z = d.tensor(1).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        assert_eq!(z[1], 44, "la lista, al pie de la barra");
        let s = d.vuelta(&Entrada::en(z[0] + 20, z[1] + 6 + 30 + 10, Suceso::Clic), 1);
        assert_eq!(s.funciones(), &[1]);
        assert!(!abierto(&d, 1));
        // Esc cierra.
        d.vuelta(&Entrada::en(20, 20, Suceso::Clic), 1);
        assert!(d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ESC)), 1).tomado);
        assert!(!abierto(&d, 1));
        // Un título que no entra en la barra lo dice.
        let mut r2: Relaciones<2, 0> = Relaciones::nueva();
        r2.agregar(widget::BARRA, "", Lugar::En([q(0), q(0), q(60), q(44)]), "").unwrap();
        r2.agregar(widget::TITULO, "Herramientas", dentro, "").unwrap();
        let app2 = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        assert!(Director::cargar(&r2, &app2, [TensorWidget::nuevo(), TensorWidget::nuevo()]).is_err());
    }

    /// Las herramientas del test: abrir; guardar (apagada sin «hay_cambios»); un separador;
    /// reproducir (alternada con «simulando»).
    fn relaciones_herramientas(ancho: i64) -> Relaciones<5, 0> {
        use rustgraph_catalogo::icono;
        let q = Q64::de_entero;
        let mut r: Relaciones<5, 0> = Relaciones::nueva();
        r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(ancho), q(44)]), "").unwrap();
        let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
        r.agregar(widget::HERRAMIENTA, "Abrir", dentro, "abrir").unwrap();
        r.icono(icono::CARPETA).unwrap();
        r.agregar(widget::HERRAMIENTA, "Guardar", dentro, "guardar").unwrap();
        r.icono(icono::GUARDAR).unwrap();
        r.si("hay_cambios").unwrap();
        r.agregar(widget::SEPARADOR, "", dentro, "").unwrap();
        r.agregar(widget::HERRAMIENTA, "Simular", dentro, "simular").unwrap();
        r.icono(icono::REPRODUCIR).unwrap();
        r.activo_si("simulando").unwrap();
        r
    }

    /// La barra de herramientas se ve como se anotó (cuando daba los mismos píxeles que la de
    /// antes), con los dos temas: quieta, con el puntero encima, hundida, alternada, apagada (con
    /// el puntero encima: sin fondo, el ícono tenue y la ayuda igual).
    #[test]
    fn las_herramientas_se_ven_en_cada_estado() {
        let mut huellas = Huellas::nuevas("las_herramientas_se_ven_en_cada_estado");
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let (ancho, alto) = (500u32, 120u32);
        let r = relaciones_herramientas(ancho as i64);
        let app = Aplicacion { funciones: &["abrir", "guardar", "simular"], condiciones: &["hay_cambios", "simulando"], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.vista);
            f(&s);
            px
        };
        enum Paso { Mover(i32, i32), Clic(i32, i32), Soltar(i32, i32) }
        // (nombre, condiciones, pasos). Abrir: x 6..42; guardar: 44..80; simular: 95..131.
        let casos: &[(&str, u128, &[Paso])] = &[
            ("quieta", 1, &[]),
            ("puntero sobre «Abrir»", 1, &[Paso::Mover(20, 20)]),
            ("«Abrir» hundida", 1, &[Paso::Mover(20, 20), Paso::Clic(20, 20)]),
            ("«Abrir» soltada", 1, &[Paso::Mover(20, 20), Paso::Clic(20, 20), Paso::Soltar(20, 20)]),
            ("hundida y el puntero afuera", 1, &[Paso::Mover(20, 20), Paso::Clic(20, 20), Paso::Mover(300, 20)]),
            ("«Simular» alternada", 0b11, &[]),
            ("puntero sobre «Simular» alternada", 0b11, &[Paso::Mover(110, 20)]),
            ("«Guardar» apagada", 0, &[]),
            ("puntero sobre «Guardar» apagada", 0, &[Paso::Mover(60, 20)]),
            ("clic en «Guardar» apagada", 0, &[Paso::Mover(60, 20), Paso::Clic(60, 20)]),
            ("puntero sobre el separador", 1, &[Paso::Mover(87, 20)]),
            ("de «Abrir» a «Guardar»", 1, &[Paso::Mover(20, 20), Paso::Mover(60, 20)]),
            ("de «Abrir» a «Guardar» apagada", 0, &[Paso::Mover(20, 20), Paso::Mover(60, 20)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (_nombre, cond, pasos) in casos {
                let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 5, _>(|_| TensorWidget::nuevo())).unwrap();
                d.vuelta(&Entrada::en(0, 100, Suceso::Movio), *cond);
                for paso in pasos.iter() {
                    let entrada = match *paso {
                        Paso::Mover(x, y) => Entrada::en(x as i64, y as i64, Suceso::Movio),
                        Paso::Clic(x, y) => Entrada::en(x as i64, y as i64, Suceso::Clic),
                        Paso::Soltar(x, y) => Entrada::en(x as i64, y as i64, Suceso::Suelto),
                    };
                    d.vuelta(&entrada, *cond);
                }
                huellas.imagen(&pintar(&p, &|s| dibujar_todos(s, &p, &d, &[])));
            }
        }
        huellas.comprobar(HUELLAS_LAS_HERRAMIENTAS_SE_VEN_EN_CADA_ESTADO);
    }

    /// La ayuda que da la app (`ayuda_de_la_app`): con el puntero encima se ve su texto, en una
    /// caja que mide lo que él (otro texto, otra caja); en otro widget, lo dice.
    #[test]
    fn la_ayuda_puede_darla_la_app() {
        use rustgraph_logica::Suceso;
        struct Ayudas(&'static str);
        impl Renglones for Ayudas {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                self.0
            }
        }
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(300), q(44)]), "").unwrap();
        r.agregar(widget::HERRAMIENTA, "", Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO }, "quitar").unwrap();
        r.icono(rustgraph_catalogo::icono::CARPETA).unwrap();
        r.ayuda_de_la_app().unwrap();
        let app = Aplicacion { funciones: &["quitar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(120)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 2, _>(|_| TensorWidget::nuevo())).unwrap();
        assert!(d.ayuda_de_la_app(1) && !d.ayuda_de_la_app(0));
        let (ancho, alto) = (300u32, 120u32);
        let pintar = |d: &Director<[TensorWidget; 2], 2, 0>, texto: &'static str| {
            let p = Paleta::oscura();
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.vista);
            dibujar_todos_con(&s, &p, d, &[], &Ayudas(texto));
            // Hasta dónde llega la caja de la ayuda, en la fila del medio de ella.
            let y = 46 + 12;
            (0..ancho as usize).rev().find(|&x| px[y * ancho as usize + x] != px[y * ancho as usize + ancho as usize - 1]).unwrap_or(0)
        };
        assert_eq!(pintar(&d, "Quitar: Horizontal"), 0, "sin el puntero encima no hay ayuda");
        d.vuelta(&Entrada::en(20, 20, Suceso::Movio), 0);
        let corta = pintar(&d, "Quitar: Horizontal");
        let larga = pintar(&d, "Quitar: Horizontal entre la línea 1 y la 2");
        assert!(corta > 40 && larga > corta, "la caja mide lo del texto: {corta} {larga}");
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Ir", Lugar::En([q(0), q(0), q(50), q(30)]), "").unwrap();
        assert_eq!(r.ayuda_de_la_app(), Err(rustgraph_logica::ErrorRelacion::SoloHerramienta));
    }

    /// El árbol con lo que da la app: varias filas resaltadas, el ícono dibujado por ella y una
    /// nota tenue a la derecha (encima del final de un texto largo, con el fondo de la fila).
    #[test]
    fn el_arbol_con_resaltadas_iconos_y_notas_de_la_app() {
        use rustgraph_logica::arbol::FilaArbol;
        struct DeLaApp;
        impl Renglones for DeLaApp {
            fn texto(&self, _e: u8, k: usize) -> &str {
                ["uno", "dos con un nombre muy largo que sigue y sigue", "tres"][k]
            }
            fn resaltada(&self, _e: u8, k: usize) -> bool {
                k != 1
            }
            fn icono_de_la_app(&self, _e: u8, k: usize) -> bool {
                k == 2
            }
            fn dibujar_icono(&self, _e: u8, _k: usize, s: &Surface, cx: i32, cy: i32, _lado: u32, _b: Rgb, _a: Rgb) {
                s.fill_rect(Rect::new(cx - 2, cy - 2, 4, 4), Rgb::new(255, 0, 0));
            }
            fn nota(&self, _e: u8, k: usize) -> &str {
                if k == 1 { "oculta" } else { "" }
            }
        }
        let q = Q64::de_entero;
        let alto_fila = rustgraph_logica::arbol::ALTO_FILA as i32;
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::ARBOL, "", Lugar::En([q(0), q(0), q(200), q(3 * alto_fila as i64)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(200), q(100)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        d.poner_filas(0, &[FilaArbol::nueva(0, false, false); 3], None).unwrap();
        let p = Paleta::oscura();
        let (ancho, alto) = (200u32, 100u32);
        let mut px = std::vec![0u32; (ancho * alto) as usize];
        // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
        dibujar_todos_con(&s, &p, &d, &[], &DeLaApp);
        let en = |x: i32, y: i32| px[(y * ancho as i32 + x) as usize];
        let color = |c: Rgb| {
            let mut v = [0u32; 1];
            // SAFETY: un píxel, vivo mientras se usa la vista.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), c);
            v[0]
        };
        // Las resaltadas, con el fondo de lo elegido; la del medio no.
        assert_eq!(en(198, 2), color(p.seleccion()));
        assert_eq!(en(198, 2 * alto_fila + 2), color(p.seleccion()));
        assert_eq!(en(198, alto_fila + 2), color(p.vista));
        // El ícono de la app en la tercera: 16 de sangría más 8, en el medio de la fila.
        assert_eq!(en(rustgraph_logica::arbol::SANGRIA as i32 + 8, 2 * alto_fila + alto_fila / 2), color(Rgb::new(255, 0, 0)));
        // La nota tapa el final del texto largo: a su izquierda, el hueco con el fondo de la fila.
        let w = ancho_texto_con("oculta", &Fuente::NORMAL) as i32;
        let xn = 200 - 10 - w;
        let fila: std::vec::Vec<u32> = (xn - 4..xn).map(|x| en(x, alto_fila + alto_fila / 2)).collect();
        assert!(fila.iter().all(|&c| c == color(p.vista)), "el hueco antes de la nota");
        let y = alto_fila + alto_fila / 2;
        assert!((200 - 9..200).all(|x| en(x, y) == color(p.vista)), "y después, hasta el borde: el texto largo no asoma");
        assert!((xn..200 - 10).any(|x| (alto_fila..2 * alto_fila).any(|y| en(x, y) != color(p.vista))), "la nota se escribe");
    }

    /// La lista con lo que da la app: el color de la fila, lo de antes en su columna y lo
    /// marcado sobre el acento; de un clic, abre.
    #[test]
    fn la_lista_con_columna_marcado_y_color_de_un_clic() {
        struct Resultados;
        impl Renglones for Resultados {
            fn texto(&self, _e: u8, k: usize) -> &str {
                ["src/lib.rs", "pub fn resaltar()"][k]
            }
            fn antes(&self, _e: u8, k: usize) -> &str {
                if k == 1 { "162" } else { "" }
            }
            fn marcado(&self, _e: u8, k: usize) -> Option<(usize, usize)> {
                (k == 1).then_some((7, 15))
            }
            fn marca(&self, _e: u8, k: usize) -> crate::arbol::Marca {
                crate::arbol::Marca { letra: '\0', color: (k == 0).then_some(Rgb::new(255, 0, 0)) }
            }
        }
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::LISTA, "", Lugar::En([q(0), q(0), q(300), q(48)]), "abrir").unwrap();
        r.al(rustgraph_catalogo::aviso::ABRIR, "abrir").unwrap();
        r.un_clic().unwrap();
        let app = Aplicacion { funciones: &["abrir"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(48)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        d.poner_cuantos(0, 2, None).unwrap();
        let p = Paleta::oscura();
        let mut px = std::vec![0u32; 300 * 48];
        // SAFETY: el buffer mide 300 × 48 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 300, 48, 300, 16, 8, 0) };
        dibujar_todos_con(&s, &p, &d, &[], &Resultados);
        let color = |c: Rgb| {
            let mut v = [0u32; 1];
            // SAFETY: un píxel, vivo mientras se usa la vista.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), c);
            v[0]
        };
        let fila = |y0: usize, y1: usize| (y0..y1).flat_map(|y| (0..300).map(move |x| (x, y)));
        assert!(fila(0, 24).any(|(x, y)| px[y * 300 + x] == color(Rgb::new(255, 0, 0))), "la primera, del color de la app");
        // La segunda: el texto empieza después de la columna; lo marcado, sobre el acento.
        let xt = 8 + SANGRIA_ANTES + ANCHO_ANTES;
        let xm = xt + ancho_texto_con("pub fn ", &Fuente::NORMAL) as i32;
        let caja = color(mezclar(p.acento, p.vista, 90));
        assert_eq!(px[26 * 300 + xm as usize + 2], caja, "lo marcado");
        assert_ne!(px[26 * 300 + xt as usize - 4], caja);
        // Un clic abre (sin doble clic).
        let f = d.vuelta(&Entrada::en(50, 30, rustgraph_logica::Suceso::Clic), 0);
        assert_eq!(f.funciones(), &[0]);
        assert_eq!(d.elegido(0), Some(1));
    }

    /// Con filas de dos renglones (`poner_alto_fila`), la nota va debajo del texto y no a la
    /// derecha; el alto fuera de 1 a 255, o en otro widget, se dice.
    #[test]
    fn el_arbol_de_dos_renglones_pone_la_nota_debajo() {
        use rustgraph_logica::arbol::FilaArbol;
        struct Recientes;
        impl Renglones for Recientes {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                "lincat"
            }
            fn nota(&self, _e: u8, _k: usize) -> &str {
                "/home/usuario/lincat"
            }
        }
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::ARBOL, "", Lugar::En([q(0), q(0), q(300), q(92)]), "").unwrap();
        r.agregar(widget::BOTON, "Ir", Lugar::En([q(0), q(0), q(50), q(30)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(100)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        assert!(d.poner_alto_fila(1, 46).is_err(), "un botón no tiene filas");
        assert!(d.poner_alto_fila(0, 0).is_err() && d.poner_alto_fila(0, 256).is_err());
        d.poner_alto_fila(0, 46).unwrap();
        d.poner_filas(0, &[FilaArbol::nueva(0, false, false); 2], None).unwrap();
        let p = Paleta::oscura();
        let (ancho, alto) = (300u32, 100u32);
        let mut px = std::vec![0u32; (ancho * alto) as usize];
        // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
        dibujar_todos_con(&s, &p, &d, &[], &Recientes);
        let fondo = px[(ancho - 1) as usize];
        let escrito = |y0: i32, y1: i32, x0: i32, x1: i32| (y0..y1).any(|y| (x0..x1).any(|x| px[(y * ancho as i32 + x) as usize] != fondo));
        // Las dos mitades de la primera fila tienen letras desde el mismo lugar (después del
        // ícono); a la derecha, donde iba la nota, no hay nada.
        let xt = rustgraph_logica::arbol::SANGRIA as i32 + 20;
        assert!(escrito(2, 23, xt, xt + 40), "el nombre arriba");
        assert!(escrito(24, 44, xt, xt + 40), "la ruta abajo");
        assert!(!escrito(0, 46, 260, 300), "nada a la derecha");
        // La segunda fila empieza a los 46.
        assert!(escrito(46 + 24, 92, xt, xt + 40));
    }

    /// La etiqueta con el color que elige la app (`Renglones::color`): la letra sigue siendo la
    /// de su variante; sin color de la app, el de la variante.
    #[test]
    fn la_etiqueta_con_el_color_de_la_app() {
        struct Rojo(bool);
        impl Renglones for Rojo {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn color(&self, _e: u8) -> Option<Rgb> {
                self.0.then_some(Rgb::new(255, 0, 0))
            }
        }
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::ETIQUETA, "Aviso", Lugar::En([q(0), q(0), q(100), q(20)]), "").unwrap();
        r.variante(variante::TENUE).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(100), q(20)] };
        let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let p = Paleta::oscura();
        let pintar = |rojo: bool| {
            let mut px = std::vec![0u32; 100 * 20];
            // SAFETY: el buffer mide 100 × 20 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 100, 20, 100, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, 100, 20), p.vista);
            dibujar_todos_con(&s, &p, &d, &[], &Rojo(rojo));
            px
        };
        let (tenue, roja) = (pintar(false), pintar(true));
        let fondo = tenue[0];
        let dibujados = |px: &[u32]| px.iter().filter(|&&c| c != fondo).count();
        assert!(dibujados(&tenue) > 0 && dibujados(&tenue) == dibujados(&roja), "la misma letra");
        let mut v = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), Rgb::new(255, 0, 0));
        assert!(roja.contains(&v[0]) && !tenue.contains(&v[0]), "en rojo solo con el color de la app");
    }

    /// El cartel: la caja del acento con el texto centrado en negrita; con el color de la app,
    /// la caja de ese color y la letra que se lee encima (blanca en el rojo).
    #[test]
    fn el_cartel_centrado_en_su_caja() {
        struct Fondo(Option<Rgb>);
        impl Renglones for Fondo {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn color(&self, _e: u8) -> Option<Rgb> {
                self.0
            }
        }
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::ETIQUETA, "Clic en una cara", Lugar::En([q(10), q(5), q(180), q(34)]), "").unwrap();
        r.variante(variante::CARTEL).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(200), q(44)] };
        let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let p = Paleta::oscura();
        let pintar = |color: Option<Rgb>| {
            let mut px = std::vec![0u32; 200 * 44];
            // SAFETY: el buffer mide 200 × 44 y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), 200, 44, 200, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, 200, 44), p.vista);
            dibujar_todos_con(&s, &p, &d, &[], &Fondo(color));
            px
        };
        let un_px = |c: Rgb| {
            let mut v = [0u32; 1];
            // SAFETY: un píxel, vivo mientras se usa la vista.
            let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
            s1.fill_rect(Rect::new(0, 0, 1, 1), c);
            v[0]
        };
        let acento = pintar(None);
        assert_eq!(acento[22 * 200 + 12], un_px(p.acento), "la caja del acento");
        assert_eq!(acento[22 * 200 + 5], un_px(p.vista), "afuera no pinta");
        // El texto, centrado: lo que no es la caja queda a los dos lados casi por igual (±4:
        // lo que cada letra deja a sus costados).
        let fila_texto = |px: &[u32], fondo: u32| {
            let (mut a, mut b) = (200, 0);
            // Lejos de las esquinas redondeadas.
            for y in 14..30 {
                for x in 10..190 {
                    if px[y * 200 + x] != fondo {
                        (a, b) = (a.min(x), b.max(x));
                    }
                }
            }
            (a, b)
        };
        let (a, b) = fila_texto(&acento, un_px(p.acento));
        assert!(a > 10 && b < 189 && ((a - 10) as i32 - (189 - b) as i32).abs() <= 4, "centrado: {a}..{b}");
        let rojo = Rgb::new(200, 40, 40);
        let roja = pintar(Some(rojo));
        assert_eq!(roja[22 * 200 + 12], un_px(rojo), "la caja del color de la app");
        assert!(roja.contains(&un_px(Rgb::new(255, 255, 255))), "letra blanca en el rojo");
    }

    /// La barra de herramientas: en fila, con 2 píxeles entre una y otra; clic y soltar encima
    /// corre su función; soltar afuera no; la apagada no se hunde ni corre; Enter tampoco la
    /// toca (no toma el foco); una condición o un ícono que no existen lo dicen.
    #[test]
    fn las_herramientas_tocan_y_se_apagan() {
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let r = relaciones_herramientas(500);
        let app = Aplicacion { funciones: &["abrir", "guardar", "simular"], condiciones: &["hay_cambios", "simulando"], textos: &[], paneles: &[], pantalla: [q(500), q(120)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 5, _>(|_| TensorWidget::nuevo())).unwrap();
        let lugar = |d: &Director<[TensorWidget; 5], 5, 0>, e: u8| d.tensor(e).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        assert_eq!(lugar(&d, 1), [6, 4, 36, 36]);
        assert_eq!(lugar(&d, 2), [44, 4, 36, 36]);
        assert_eq!(lugar(&d, 3), [82, 4, 11, 36]);
        assert_eq!(lugar(&d, 4), [95, 4, 36, 36]);
        let z = d.tensor(1).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        assert_eq!((z[0], z[1], z[3]), (6, 46, 24), "la ayuda, debajo del botón");
        let tocar = |d: &mut Director<[TensorWidget; 5], 5, 0>, x: i64, cond: u128| {
            d.vuelta(&Entrada::en(x, 20, Suceso::Movio), cond);
            d.vuelta(&Entrada::en(x, 20, Suceso::Clic), cond);
            let s = d.vuelta(&Entrada::en(x, 20, Suceso::Suelto), cond);
            let mut f = [0u16; 4];
            f[..s.funciones().len()].copy_from_slice(s.funciones());
            (s.funciones().len(), f[0])
        };
        // De una a otra: la de antes ya no tiene el puntero encima (la tapa la de al lado, que
        // toma el suceso).
        d.vuelta(&Entrada::en(20, 20, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(60, 20, Suceso::Movio), 0);
        assert_eq!(d.tensor(1).unwrap().bits(c0::ESTADO) & estado::ENCIMA, 0);
        assert!(d.tensor(2).unwrap().bits(c0::ESTADO) & estado::ENCIMA != 0);
        assert_eq!(tocar(&mut d, 20, 0), (1, 0), "abrir");
        assert_eq!(tocar(&mut d, 60, 1), (1, 1), "guardar, con cambios");
        assert_eq!(tocar(&mut d, 60, 0).0, 0, "guardar apagada no corre");
        assert_eq!(d.tensor(2).unwrap().bits(c0::ESTADO) & estado::PRESIONADO, 0, "ni se hunde");
        assert!(d.tensor(2).unwrap().bits(c0::ESTADO) & estado::APAGADO != 0);
        // Soltar afuera: se arrepiente.
        d.vuelta(&Entrada::en(110, 20, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(110, 20, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(300, 20, Suceso::Movio), 0);
        assert!(d.vuelta(&Entrada::en(300, 20, Suceso::Suelto), 0).funciones().is_empty());
        // Alternada mientras se cumple «simulando».
        d.vuelta(&Entrada::en(300, 20, Suceso::Movio), 0b10);
        assert!(d.tensor(4).unwrap().bits(c0::ESTADO) & estado::ACTIVO != 0);
        d.vuelta(&Entrada::en(300, 20, Suceso::Movio), 0);
        assert_eq!(d.tensor(4).unwrap().bits(c0::ESTADO) & estado::ACTIVO, 0);
        // Una condición que la app no tiene, o un ícono que no existe, lo dicen.
        let app2 = Aplicacion { condiciones: &["hay_cambios"], ..app };
        assert!(Director::cargar(&r, &app2, core::array::from_fn::<_, 5, _>(|_| TensorWidget::nuevo())).is_err());
        let mut r3: Relaciones<2, 0> = Relaciones::nueva();
        assert!(r3.icono(1).is_err(), "sin widget arriba");
        r3.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(500), q(44)]), "").unwrap();
        assert!(r3.icono(0).is_err() && r3.icono(32).is_err());
        // Más de las que entran en la barra: lo dice.
        let mut r4: Relaciones<4, 0> = Relaciones::nueva();
        r4.agregar(widget::HERRAMIENTAS, "", Lugar::En([q(0), q(0), q(100), q(44)]), "").unwrap();
        let dentro = Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO };
        for _ in 0..3 {
            r4.agregar(widget::HERRAMIENTA, "", dentro, "").unwrap();
        }
        let app4 = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(500), q(120)] };
        assert!(Director::cargar(&r4, &app4, core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).is_err());
    }

    /// El catálogo de íconos va en el orden de `Icono::TODOS`, con los mismos nombres.
    #[test]
    fn los_iconos_del_catalogo_son_los_de_aspecto() {
        use rustgraph_catalogo::{cat, nombre, Clave};
        for (i, ic) in Icono::TODOS.iter().enumerate() {
            let n = nombre(Clave::nueva(cat::ICONOS, i as u8 + 1)).expect("cada ícono tiene su número");
            let a = std::format!("{ic:?}").to_lowercase();
            let b: std::string::String = n.chars().filter(|c| *c != ' ').collect();
            assert_eq!(a, b);
            assert_eq!(Icono::de_numero(i as u8 + 1), Some(*ic));
        }
        assert_eq!(Icono::de_numero(0), None);
        assert_eq!(Icono::de_numero(Icono::TODOS.len() as u8 + 1), None);
    }

    /// Las pestañas piden y se ven como se anotó, con los dos temas: quietas, con el puntero
    /// encima, sobre la «×», elegir, con cambios sin guardar, arrastrar, muchas (con flechas),
    /// las flechas, la rueda. Las huellas salen de cuando daban lo mismo que las de antes, salvo
    /// las de las flechas y la rueda: las de antes no se corrían de la elegida (la falla que se
    /// arregló el 2026-12-21), y en esos casos se mira además que la vista se corra.
    #[test]
    fn las_pestanas_piden_y_se_ven_en_cada_caso() {
        let mut huellas = Huellas::nuevas("las_pestanas_piden_y_se_ven_en_cada_caso");
        use crate::pestanas::{AccionPestana, ALTO_PESTANAS};
        use motor::Point2D;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let (ancho, alto) = (600u32, 60u32);
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::PESTANAS, "Archivos", Lugar::En([q(0), q(0), q(ancho as i64), q(ALTO_PESTANAS as i64)]), "elegir").unwrap();
        r.al(rustgraph_catalogo::aviso::CERRAR, "cerrar").unwrap();
        r.al(rustgraph_catalogo::aviso::MOVIDO, "mover").unwrap();
        r.al(rustgraph_catalogo::aviso::MENU, "menu").unwrap();
        let app = Aplicacion { funciones: &["elegir", "cerrar", "mover", "menu"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.vista);
            f(&s);
            px
        };
        #[derive(Copy, Clone)]
        enum Paso { Mover(i32, i32), Clic(i32, i32), Soltar(i32, i32), Medio(i32, i32), Derecho(i32, i32), Rueda(i32) }
        const TRES: &[&str] = &["main.rs", "lib.rs", "Cargo.toml"];
        const VEINTE: &[&str] = &["archivo_largo.rs"; 20];
        // (nombre, títulos, con cambios, pasos). Con tres: main.rs 0..97, lib.rs 97..181.
        let casos: &[(&str, &[&str], u128, &[Paso])] = &[
            ("quietas", TRES, 0, &[]),
            ("puntero sobre «main.rs»", TRES, 0, &[Paso::Mover(20, 15)]),
            ("puntero sobre la «×» de «lib.rs»", TRES, 0, &[Paso::Mover(170, 15)]),
            ("clic en «main.rs»", TRES, 0, &[Paso::Mover(20, 15), Paso::Clic(20, 15), Paso::Soltar(20, 15)]),
            ("clic en la «×»: la app decide", TRES, 0, &[Paso::Mover(170, 15), Paso::Clic(170, 15)]),
            ("«lib.rs» con cambios", TRES, 0b10, &[Paso::Mover(400, 15)]),
            ("«lib.rs» con cambios y el puntero encima", TRES, 0b10, &[Paso::Mover(120, 15)]),
            ("arrastrar «main.rs» al final", TRES, 0b1, &[Paso::Mover(20, 15), Paso::Clic(20, 15), Paso::Mover(250, 15), Paso::Soltar(250, 15)]),
            ("apretar y soltar sin correr", TRES, 0, &[Paso::Mover(20, 15), Paso::Clic(20, 15), Paso::Mover(22, 15), Paso::Soltar(22, 15)]),
            ("botón del medio y derecho", TRES, 0, &[Paso::Medio(20, 15), Paso::Derecho(120, 15)]),
            ("veinte: flechas y la elegida a la vista", VEINTE, 0, &[]),
            ("veinte: la flecha izquierda", VEINTE, 0, &[Paso::Mover(560, 15), Paso::Clic(560, 15)]),
            ("veinte: la rueda", VEINTE, 0, &[Paso::Mover(100, 15), Paso::Rueda(3)]),
            ("veinte: elegir y correr con la rueda", VEINTE, 0, &[Paso::Mover(500, 15), Paso::Clic(500, 15), Paso::Soltar(500, 15), Paso::Rueda(2), Paso::Rueda(-1)]),
        ];
        // Desde cuál se ve al final, en los casos de las flechas y la rueda: con la última
        // elegida, desde la 17; la flecha izquierda corre una; la rueda, de a una por paso.
        let corridas: &[(&str, i64)] = &[("veinte: flechas y la elegida a la vista", 17), ("veinte: la flecha izquierda", 16), ("veinte: la rueda", 14), ("veinte: elegir y correr con la rueda", 16)];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (nombre, titulos, cambios, pasos) in casos {
                let mut mios: std::vec::Vec<&str> = titulos.to_vec();
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                // La última queda elegida, como al ir abriéndolas.
                d.poner_renglones(0, &mios, *cambios, Some(titulos.len() - 1)).unwrap();
                for &paso in pasos.iter() {
                    let entrada = match paso {
                        Paso::Mover(x, y) => Entrada::en(x as i64, y as i64, Suceso::Movio),
                        Paso::Clic(x, y) => Entrada::en(x as i64, y as i64, Suceso::Clic),
                        Paso::Soltar(x, y) => Entrada::en(x as i64, y as i64, Suceso::Suelto),
                        Paso::Medio(x, y) => Entrada::en(x as i64, y as i64, Suceso::ClicMedio),
                        Paso::Derecho(x, y) => Entrada::en(x as i64, y as i64, Suceso::ClicDerecho),
                        Paso::Rueda(n) => Entrada::en(100, 15, Suceso::Rueda(n)),
                    };
                    let s = d.vuelta(&entrada, 0);
                    let ahora = s.funciones().first().map(|&f| match f {
                        0 => AccionPestana::Elegir(d.elegido(0).unwrap()),
                        1 => AccionPestana::Cerrar(d.pedido(0).unwrap()),
                        2 => AccionPestana::Mover { de: d.movido_de(0).unwrap(), a: d.pedido(0).unwrap() },
                        _ => AccionPestana::Menu { pestana: d.pedido(0).unwrap(), punto: Point2D::new(entrada.x.piso() as i32, entrada.y.piso() as i32) },
                    });
                    huellas.dato(&ahora);
                    if let Some(AccionPestana::Mover { de, a }) = ahora {
                        // La app mueve sus títulos.
                        let x = mios.remove(de);
                        mios.insert(a, x);
                    }
                }
                if let Some(&(_, desde)) = corridas.iter().find(|c| c.0 == *nombre) {
                    assert_eq!(d.tensor(0).unwrap().entero_cn(cn::DESDE), desde, "{nombre}: desde cuál se ve");
                    assert_eq!(d.elegido(0), Some(19), "{nombre}: la elegida no cambia");
                }
                huellas.imagen(&pintar(&p, &|s| dibujar_todos_con(s, &p, &d, &[], &mios.as_slice())));
            }
        }
        huellas.comprobar(HUELLAS_LAS_PESTANAS_PIDEN_Y_SE_VEN_EN_CADA_CASO);
    }

    /// Las pestañas: lo que la app da y lo que dice si no entra.
    #[test]
    fn las_pestanas_reciben_sus_renglones() {
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::PESTANAS, "Archivos", Lugar::En([q(0), q(0), q(600), q(30)]), "").unwrap();
        r.agregar(widget::ETIQUETA, "x", Lugar::En([q(0), q(40), q(60), q(20)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(100)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 2, _>(|_| TensorWidget::nuevo())).unwrap();
        assert_eq!(d.elegido(0), None, "sin pestañas, ninguna elegida");
        let muchas = ["x"; 65];
        assert!(d.poner_renglones(0, &muchas, 0, None).is_err(), "más de 64 lo dice");
        assert!(d.poner_renglones(1, &["x"], 0, None).is_err(), "la etiqueta no lleva renglones");
        d.poner_renglones(0, &["uno", "dos"], 0, Some(5)).unwrap();
        assert_eq!(d.elegido(0), None, "una elegida que no existe no queda");
        d.poner_renglones(0, &["uno", "dos"], 0, Some(1)).unwrap();
        assert_eq!(d.elegido(0), Some(1));
        let mut r2: Relaciones<1, 0> = Relaciones::nueva();
        r2.agregar(widget::PESTANAS, "", Lugar::En([q(0), q(0), q(600), q(30)]), "").unwrap();
        assert!(r2.al(0, "x").is_err() && r2.al(rustgraph_catalogo::aviso::N, "x").is_err(), "tocado va al destino; uno de más no existe");
    }

    /// La lista pide y se ve como se anotó (cuando daba lo mismo que la de antes), con los dos
    /// temas: quieta, con el puntero encima, elegir, el doble clic, perder el foco, las teclas,
    /// la rueda, el menú, pocas filas.
    #[test]
    fn la_lista_pide_y_se_ve_en_cada_caso() {
        let mut huellas = Huellas::nuevas("la_lista_pide_y_se_ve_en_cada_caso");
        use motor::Point2D;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        /// Lo que pide, escrito como se anotó.
        #[derive(Debug)]
        #[allow(dead_code)] // se lee por cómo se escribe
        enum AccionLista {
            Elegir(usize),
            Abrir(usize),
            Menu { fila: Option<usize>, punto: Point2D },
        }
        const ALTO_FILA_LISTA: i32 = 24;
        let q = Q64::de_entero;
        let (ancho, alto) = (400u32, 160u32);
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::LISTA, "Herramientas", Lugar::En([q(10), q(10), q(200), q(5 * ALTO_FILA_LISTA as i64)]), "elegir").unwrap();
        r.al(rustgraph_catalogo::aviso::ABRIR, "abrir").unwrap();
        r.al(rustgraph_catalogo::aviso::MENU, "menu").unwrap();
        let app = Aplicacion { funciones: &["elegir", "abrir", "menu"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.escritorio);
            f(&s);
            px
        };
        let filas: std::vec::Vec<std::string::String> = (0..20).map(|k| std::format!("Fila {k}")).collect();
        let textos: std::vec::Vec<&str> = filas.iter().map(|x| x.as_str()).collect();
        #[derive(Copy, Clone)]
        enum Paso { Mover(i32, i32), Clic(i32, i32, u64), Derecho(i32, i32), Tecla(u32), Rueda(i32) }
        // (nombre, cuántas filas, pasos). Fila k: y de 10 + 24·k a 10 + 24·(k + 1).
        let casos: &[(&str, usize, &[Paso])] = &[
            ("quieta", 20, &[]),
            ("puntero sobre la fila 1", 20, &[Paso::Mover(50, 40)]),
            ("clic en la fila 1", 20, &[Paso::Mover(50, 40), Paso::Clic(50, 40, 1_000_000_000)]),
            ("doble clic en la fila 1", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Clic(50, 40, 1_200_000_000)]),
            ("dos clics lentos", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Clic(50, 40, 2_000_000_000)]),
            ("tres clics: el tercero elige", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Clic(50, 40, 1_100_000_000), Paso::Clic(50, 40, 1_200_000_000)]),
            ("clic afuera: sin foco", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Clic(300, 40, 1_100_000_000)]),
            ("Fin y la trae", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Tecla(codigo::FIN)]),
            ("Fin y Re Pág", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Tecla(codigo::FIN), Paso::Tecla(codigo::RE_PAG)]),
            ("abajo, arriba, Av Pág, Enter", 20, &[Paso::Clic(50, 40, 1_000_000_000), Paso::Tecla(codigo::ABAJO), Paso::Tecla(codigo::ARRIBA), Paso::Tecla(codigo::AV_PAG), Paso::Tecla(codigo::ENTER)]),
            ("teclas sin foco: nada", 20, &[Paso::Tecla(codigo::FIN)]),
            ("la rueda", 20, &[Paso::Mover(50, 40), Paso::Rueda(-2)]),
            ("la rueda de más", 20, &[Paso::Mover(50, 40), Paso::Rueda(-9), Paso::Rueda(1)]),
            ("menú en la fila 2", 20, &[Paso::Mover(50, 65), Paso::Derecho(50, 65)]),
            ("tres filas, menú abajo", 3, &[Paso::Derecho(50, 120)]),
            ("tres filas: clic abajo y flecha", 3, &[Paso::Clic(50, 120, 1_000_000_000), Paso::Tecla(codigo::ABAJO)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (_nombre, n, pasos) in casos {
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                d.poner_cuantos(0, *n, None).unwrap();
                let mut ahora = 0u64;
                let mut puntero = (0i64, 0i64);
                for &paso in pasos.iter() {
                    if let Paso::Clic(_, _, ns) = paso {
                        ahora = ns;
                    }
                    let entrada = match paso {
                        Paso::Mover(x, y) => Entrada::en(x as i64, y as i64, Suceso::Movio),
                        Paso::Clic(x, y, _) => Entrada::en(x as i64, y as i64, Suceso::Clic),
                        Paso::Derecho(x, y) => Entrada::en(x as i64, y as i64, Suceso::ClicDerecho),
                        Paso::Tecla(k) => Entrada::en(puntero.0, puntero.1, Suceso::Tecla(k)),
                        Paso::Rueda(k) => Entrada::en(puntero.0, puntero.1, Suceso::Rueda(k)),
                    };
                    if let Paso::Mover(x, y) | Paso::Clic(x, y, _) | Paso::Derecho(x, y) = paso {
                        puntero = (x as i64, y as i64);
                    }
                    let s = d.vuelta(&entrada.en_momento(ahora), 0);
                    let ahora_pide = s.funciones().first().map(|&f| match f {
                        0 => AccionLista::Elegir(d.elegido(0).unwrap()),
                        1 => AccionLista::Abrir(d.elegido(0).unwrap()),
                        _ => AccionLista::Menu { fila: d.pedido(0), punto: Point2D::new(puntero.0 as i32, puntero.1 as i32) },
                    });
                    huellas.dato(&ahora_pide);
                }
                huellas.imagen(&pintar(&p, &|s| dibujar_todos_con(s, &p, &d, &[], &textos.as_slice())));
            }
        }
        // Lo que no es una lista no lleva cuántas.
        let mut r2: Relaciones<1, 0> = Relaciones::nueva();
        r2.agregar(widget::ETIQUETA, "x", Lugar::En([q(0), q(0), q(50), q(20)]), "").unwrap();
        let app2 = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(100), q(100)] };
        let mut d2 = Director::cargar(&r2, &app2, [TensorWidget::nuevo()]).unwrap();
        assert!(d2.poner_cuantos(0, 3, None).is_err());
        huellas.comprobar(HUELLAS_LA_LISTA_PIDE_Y_SE_VE_EN_CADA_CASO);
    }

    /// El árbol pide y se ve como se anotó (cuando daba lo mismo que el de antes), paso a paso:
    /// la app es dueña de los nodos (un Arbol, el modelo) y le da al director las filas que se
    /// ven después de cada vuelta.
    #[test]
    fn el_arbol_pide_y_se_ve_paso_a_paso() {
        let mut huellas = Huellas::nuevas("el_arbol_pide_y_se_ve_paso_a_paso");
        use crate::arbol::{AccionArbol, Arbol, Marca, ALTO_FILA as ALTO_FILA_ARBOL, NODO_VACIO};
        use motor::Point2D;
        use rustgraph_catalogo::aviso;
        use rustgraph_logica::arbol::FilaArbol;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (400u32, 200u32);
        let relaciones = |un_clic: bool| {
            let mut r: Relaciones<1, 0> = Relaciones::nueva();
            r.agregar(widget::ARBOL, "Proyecto", Lugar::En([q(10), q(10), q(200), q(6 * ALTO_FILA_ARBOL as i64)]), "elegir").unwrap();
            r.al(aviso::ABRIR, "abrir").unwrap();
            r.al(aviso::ALTERNAR, "alternar").unwrap();
            r.al(aviso::MOVIDO, "movido").unwrap();
            r.al(aviso::AFUERA, "afuera").unwrap();
            r.al(aviso::MENU, "menu").unwrap();
            if un_clic {
                r.un_clic().unwrap();
            }
            r
        };
        let app = Aplicacion { funciones: &["elegir", "abrir", "alternar", "movido", "afuera", "menu"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(Rect::new(0, 0, ancho, alto), p.escritorio);
            f(&s);
            px
        };
        let rojo = Rgb { r: 0xE0, g: 0x40, b: 0x40 };
        // proyecto/ (src/ (main.rs, lib.rs, sub/ (x.rs)), docs/ (a.md), Cargo.toml, README.md),
        // notas 1 … notas 6; proyecto abierto. Las mismas llamadas dan los mismos números.
        let armar = |a: &mut Arbol| {
            let p = a.agregar(None, b"proyecto", true, 0).unwrap();
            let src = a.agregar(Some(p), b"src", true, 0).unwrap();
            a.agregar(Some(src), b"main.rs", false, 0).unwrap();
            a.agregar(Some(src), b"lib.rs", false, 0).unwrap();
            let sub = a.agregar(Some(src), b"sub", true, 0).unwrap();
            a.agregar(Some(sub), b"x.rs", false, 0).unwrap();
            let docs = a.agregar(Some(p), b"docs", true, 0).unwrap();
            a.agregar(Some(docs), b"a.md", false, 0).unwrap();
            let cargo = a.agregar(Some(p), b"Cargo.toml", false, 0).unwrap();
            let leeme = a.agregar(Some(p), b"README.md", false, 0).unwrap();
            for k in 1..=6 {
                a.agregar(None, std::format!("notas {k}").as_bytes(), false, 0).unwrap();
            }
            a.alternar(p);
            a.marcar(cargo, Marca { letra: 'M', color: Some(rojo) });
            a.marcar(leeme, Marca { letra: 'A', color: None });
        };
        fn icono_de(nombre: &[u8], _carpeta: bool) -> Option<Icono> {
            nombre.ends_with(b".rs").then_some(Icono::Cangrejo)
        }
        // Lo que la app da al dibujar: por fila, el texto, el ícono y la marca de su nodo.
        struct DelModelo {
            textos: std::vec::Vec<std::string::String>,
            iconos: std::vec::Vec<Option<Icono>>,
            marcas: std::vec::Vec<Marca>,
        }
        impl Renglones for DelModelo {
            fn texto(&self, _e: u8, k: usize) -> &str {
                self.textos.get(k).map_or("", |x| x.as_str())
            }
            fn icono(&self, _e: u8, k: usize) -> Option<Icono> {
                self.iconos.get(k).copied().flatten()
            }
            fn marca(&self, _e: u8, k: usize) -> Marca {
                self.marcas.get(k).copied().unwrap_or(Marca::NINGUNA)
            }
        }
        // Las filas que se ven del modelo: (los nodos, las filas para el director, lo de dibujar).
        let leer = |m: &Arbol| {
            let (mut nodos, mut filas) = (std::vec::Vec::new(), std::vec::Vec::new());
            m.filas(|_, x, nivel| {
                let nd = m.nodo(x).unwrap();
                nodos.push(x);
                filas.push(FilaArbol::nueva(nivel as u8, nd.carpeta, nd.abierto));
                true
            });
            let r = DelModelo {
                textos: nodos.iter().map(|&x| std::string::String::from_utf8(m.texto(x).to_vec()).unwrap()).collect(),
                iconos: nodos.iter().map(|&x| icono_de(m.texto(x), m.nodo(x).unwrap().carpeta)).collect(),
                marcas: nodos.iter().map(|&x| m.nodo(x).unwrap().marca).collect(),
            };
            (nodos, filas, r)
        };
        #[derive(Copy, Clone)]
        enum Paso { Mover(i32, i32), Clic(i32, i32, u64), Suelto(i32, i32), Derecho(i32, i32), Tecla(u32), Rueda(i32) }
        use Paso::*;
        const T: u64 = 1_000_000_000;
        // Fila k: y de 10 + 24·k a 34 + 24·k (el medio, 22 + 24·k). Filas: 0 proyecto, 1 src,
        // 2 docs, 3 Cargo.toml, 4 README.md, 5 a 10 notas. El triángulo de nivel 1: x de 26 a 42.
        let casos: &[(&str, bool, &[Paso])] = &[
            ("quieto", false, &[]),
            ("puntero sobre src", false, &[Mover(100, 46)]),
            ("clic en el triángulo de src", false, &[Mover(30, 46), Clic(30, 46, T), Suelto(30, 46)]),
            ("clic en el nombre de src", false, &[Clic(100, 46, T), Suelto(100, 46)]),
            ("doble clic en src", false, &[Clic(100, 46, T), Suelto(100, 46), Clic(100, 46, T + 200_000_000), Suelto(100, 46)]),
            ("doble clic en Cargo.toml", false, &[Clic(100, 94, T), Suelto(100, 94), Clic(100, 94, T + 200_000_000), Suelto(100, 94)]),
            ("dos clics lentos", false, &[Clic(100, 94, T), Suelto(100, 94), Clic(100, 94, 2 * T), Suelto(100, 94)]),
            ("flechas hasta x.rs y Enter", false, &[Clic(100, 46, T), Suelto(100, 46), Tecla(codigo::DERECHA), Tecla(codigo::DERECHA), Tecla(codigo::ABAJO), Tecla(codigo::ABAJO), Tecla(codigo::DERECHA), Tecla(codigo::DERECHA), Tecla(codigo::ENTER)]),
            ("la izquierda sube y cierra", false, &[Clic(100, 46, T), Suelto(100, 46), Tecla(codigo::DERECHA), Tecla(codigo::DERECHA), Tecla(codigo::IZQUIERDA), Tecla(codigo::IZQUIERDA)]),
            ("Enter en una carpeta", false, &[Clic(100, 70, T), Suelto(100, 70), Tecla(codigo::ENTER)]),
            ("cerrar con lo elegido adentro", false, &[Clic(100, 46, T), Suelto(100, 46), Tecla(codigo::DERECHA), Tecla(codigo::DERECHA), Clic(30, 46, 2 * T), Suelto(30, 46)]),
            ("Fin la trae", false, &[Clic(100, 22, T), Suelto(100, 22), Tecla(codigo::FIN)]),
            ("Fin e Inicio", false, &[Clic(100, 22, T), Suelto(100, 22), Tecla(codigo::FIN), Tecla(codigo::INICIO)]),
            ("teclas sin foco: nada", false, &[Tecla(codigo::ABAJO)]),
            ("clic afuera: sin foco", false, &[Clic(100, 46, T), Suelto(100, 46), Clic(300, 46, 2 * T), Suelto(300, 46)]),
            ("la rueda", false, &[Mover(100, 46), Rueda(-2)]),
            ("la rueda de más", false, &[Mover(100, 46), Rueda(-9), Rueda(1)]),
            ("menú en Cargo.toml", false, &[Mover(100, 94), Derecho(100, 94)]),
            ("arrastrando Cargo.toml sobre docs", false, &[Clic(100, 94, T), Mover(100, 70)]),
            ("arrastrando sobre un archivo", false, &[Clic(100, 94, T), Mover(100, 118)]),
            ("soltar Cargo.toml sobre docs", false, &[Clic(100, 94, T), Mover(100, 70), Suelto(100, 70)]),
            ("proyecto no entra en src", false, &[Clic(100, 22, T), Mover(100, 46), Suelto(100, 46)]),
            ("soltar afuera", false, &[Clic(100, 94, T), Mover(300, 100), Suelto(300, 100)]),
            ("sin moverse no se arrastra", false, &[Clic(100, 94, T), Mover(102, 95), Suelto(102, 95)]),
            ("un clic abre src", true, &[Clic(100, 46, T), Suelto(100, 46)]),
            ("un clic abre Cargo.toml", true, &[Clic(100, 94, T), Suelto(100, 94)]),
            ("un clic: abre y cierra src", true, &[Clic(100, 46, T), Suelto(100, 46), Clic(100, 46, T + 100_000_000), Suelto(100, 46)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (nombre, un_clic, pasos) in casos {
                // Los nodos de la app (el modelo).
                let (mut n2, mut t2) = (std::vec![NODO_VACIO; 32], std::vec![0u8; 512]);
                let mut m = Arbol::nuevo(&mut n2, &mut t2);
                armar(&mut m);
                let r = relaciones(*un_clic);
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let (mut nodos, filas, _) = leer(&m);
                d.poner_filas(0, &filas, None).unwrap();
                let mut ahora = 0u64;
                let mut puntero = (0i64, 0i64);
                for &paso in pasos.iter() {
                    if let Clic(_, _, ns) = paso {
                        ahora = ns;
                    }
                    let pt = |x: i32, y: i32| Point2D::new(x, y);
                    let entrada = match paso {
                        Mover(x, y) => Entrada::en(x as i64, y as i64, Suceso::Movio),
                        Clic(x, y, _) => Entrada::en(x as i64, y as i64, Suceso::Clic),
                        Suelto(x, y) => Entrada::en(x as i64, y as i64, Suceso::Suelto),
                        Derecho(x, y) => Entrada::en(x as i64, y as i64, Suceso::ClicDerecho),
                        Tecla(k) => Entrada::en(puntero.0, puntero.1, Suceso::Tecla(k)),
                        Rueda(k) => Entrada::en(puntero.0, puntero.1, Suceso::Rueda(k)),
                    };
                    if let Mover(x, y) | Clic(x, y, _) | Suelto(x, y) | Derecho(x, y) = paso {
                        puntero = (x as i64, y as i64);
                    }
                    let s = d.vuelta(&entrada.en_momento(ahora), 0);
                    // Lo que pide, con los nodos de las filas de antes.
                    let de_fila = |k: Option<usize>| nodos[k.expect("una fila")];
                    let ahora_pide = s.funciones().first().map(|&f| match f {
                        0 => AccionArbol::Elegir(de_fila(d.elegido(0))),
                        1 => AccionArbol::Abrir(de_fila(d.elegido(0))),
                        2 => AccionArbol::Alternar(de_fila(d.pedido(0))),
                        3 => AccionArbol::Soltar { nodo: de_fila(d.movido_de(0)), sobre: de_fila(d.pedido(0)) },
                        4 => {
                            let (x, y) = d.soltado_en(0).unwrap();
                            AccionArbol::SoltarFuera { nodo: de_fila(d.movido_de(0)), punto: pt(x as i32, y as i32) }
                        }
                        _ => AccionArbol::Menu { nodo: d.pedido(0).map(|k| nodos[k]), punto: pt(puntero.0 as i32, puntero.1 as i32) },
                    });
                    huellas.dato(&ahora_pide);
                    assert!(s.funciones().len() <= 1, "{nombre}: un aviso por vuelta");
                    // La app: lo elegido, abrir o cerrar la carpeta, y otra vez las filas.
                    if let Some(k) = d.elegido(0) {
                        m.elegir(nodos[k]);
                    }
                    if s.funciones().first() == Some(&2) {
                        m.alternar(de_fila(d.pedido(0)));
                    }
                    let (n, filas, _) = leer(&m);
                    nodos = n;
                    d.poner_filas(0, &filas, m.elegido().and_then(|x| m.fila_de(x)).map(|f| f as usize)).unwrap();
                }
                let (_, _, renglones) = leer(&m);
                huellas.imagen(&pintar(&p, &|s| dibujar_todos_con(s, &p, &d, &[], &renglones)));
            }
        }
        // Lo que no es un árbol no lleva filas; demasiadas o muy hondas, lo dice.
        let r = relaciones(false);
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let muchas = std::vec![FilaArbol::nueva(0, false, false); rustgraph_logica::arbol::MAX_FILAS + 1];
        let mut b = [0u8; 256];
        let err = d.poner_filas(0, &muchas, None).unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("diste 497 renglones a «Proyecto» y lleva 496"));
        let err = d.poner_filas(0, &[FilaArbol::nueva(64, false, false)], None).unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("una fila de «Proyecto» está 64 carpetas adentro"));
        let mut r2: Relaciones<1, 0> = Relaciones::nueva();
        r2.agregar(widget::LISTA, "x", Lugar::En([q(0), q(0), q(50), q(50)]), "").unwrap();
        let app2 = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(100), q(100)] };
        let mut d2 = Director::cargar(&r2, &app2, [TensorWidget::nuevo()]).unwrap();
        assert!(d2.poner_filas(0, &[], None).is_err());
        huellas.comprobar(HUELLAS_EL_ARBOL_PIDE_Y_SE_VE_PASO_A_PASO);
    }

    /// El diálogo contesta y se ve como se anotó (cuando daba lo mismo que el de antes), paso a
    /// paso, en tres clases (mensaje, advertencia de tres botones, pregunta de texto largo).
    #[test]
    fn el_dialogo_contesta_y_se_ve_paso_a_paso() {
        let mut huellas = Huellas::nuevas("el_dialogo_contesta_y_se_ve_paso_a_paso");
        use crate::dialogo::Respuesta;
        use rustgraph_catalogo::{aviso, icono};
        use rustgraph_logica::dialogo as dl;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (600u32, 400u32);
        let pantalla = Rect::new(0, 0, ancho, alto);
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(pantalla, p.escritorio);
            s.fill_rect(Rect::new(40, 30, 200, 120), p.acento);
            f(&s);
            px
        };
        // (con el ícono de advertencia, título, texto, botones)
        let clases: &[(bool, &str, &str, &[&'static str])] = &[
            (false, "Listo", "El programa se guardó.", &["Aceptar"]),
            (true, "Cambios sin guardar", "¿Guardar «pieza.nc» antes de cerrar?", &["Guardar", "No guardar", "Cancelar"]),
            (false, "Borrar", "Se van a borrar las tres trayectorias de la cara de arriba y sus herramientas.\nNo se puede deshacer. ¿Seguro?", &["Sí", "No"]),
        ];
        #[derive(Copy, Clone)]
        enum Paso { Boton(i64), Cerrar, Afuera, Caja, Clic(i64), ClicCerrar, ClicAfuera, ClicCaja, Tecla(u32), TabAtras }
        use Paso::*;
        let casos: &[(&str, &[Paso])] = &[
            ("abierto", &[]),
            ("el puntero sobre el último botón", &[Boton(2)]),
            ("el puntero sobre la «×»", &[Cerrar]),
            ("el puntero afuera", &[Cerrar, Afuera]),
            ("Tab y Tab", &[Tecla(codigo::TAB), Tecla(codigo::TAB)]),
            ("Mayús + Tab", &[TabAtras]),
            ("izquierda, izquierda, derecha", &[Tecla(codigo::IZQUIERDA), Tecla(codigo::IZQUIERDA), Tecla(codigo::DERECHA)]),
            ("Tab y Enter", &[Tecla(codigo::TAB), Tecla(codigo::ENTER)]),
            ("Escape", &[Tecla(codigo::ESC)]),
            ("clic en el último botón", &[Boton(2), Clic(2)]),
            ("clic en la «×»", &[ClicCerrar]),
            ("clic afuera: sigue abierto", &[ClicAfuera]),
            ("clic en la caja: sigue abierto", &[Caja, ClicCaja]),
            ("otra tecla: nada", &[Tecla(codigo::INICIO)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for &(advertencia, titulo, texto, botones) in clases {
                let mut r: Relaciones<1, 3> = Relaciones::nueva();
                r.agregar(widget::DIALOGO, titulo, Lugar::En([q(0), q(0), q(ancho as i64), q(alto as i64)]), "").unwrap();
                for (i, b) in botones.iter().enumerate() {
                    r.opcion(Opcion::nueva(b, ["b0", "b1", "b2"][i])).unwrap();
                }
                r.al(aviso::CERRAR, "cancelar").unwrap();
                if advertencia {
                    r.icono(icono::ADVERTENCIA).unwrap();
                }
                let app = Aplicacion { funciones: &["b0", "b1", "b2", "cancelar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
                for (nombre, pasos) in casos {
                    let nombre = std::format!("{titulo}: {nombre}");
                    let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                    assert!(!d.dialogo_abierto(0), "nace escondido");
                    d.abrir_dialogo(0, texto).unwrap();
                    assert!(d.dialogo_abierto(0));
                    let caja = dl::caja(d.tensor(0).unwrap());
                    let n = botones.len() as i64;
                    let centro = |r: [i64; 4]| (r[0] + r[2] / 2, r[1] + r[3] / 2);
                    let mut puntero = (5i64, 5i64);
                    for &paso in pasos.iter() {
                        let (x, y) = match paso {
                            Boton(i) | Clic(i) => centro(dl::boton(caja, i.min(n - 1))),
                            Cerrar | ClicCerrar => centro(dl::cerrar(caja)),
                            Afuera | ClicAfuera => (10, 10),
                            Caja | ClicCaja => (caja[0] + 40, caja[1] + 60),
                            Tecla(_) | TabAtras => puntero,
                        };
                        puntero = (x, y);
                        let entrada = match paso {
                            Boton(_) | Cerrar | Afuera | Caja => Entrada::en(x, y, Suceso::Movio),
                            Clic(_) | ClicCerrar | ClicAfuera | ClicCaja => Entrada::en(x, y, Suceso::Clic),
                            Tecla(k) => Entrada::en(x, y, Suceso::Tecla(k)),
                            TabAtras => Entrada::en(x, y, Suceso::Tecla(codigo::TAB)).con_mayus(true),
                        };
                        let s = d.vuelta(&entrada, 0);
                        let ahora = s.funciones().first().map(|&f| if f == 3 { Respuesta::Cancelar } else { Respuesta::Boton(f as usize) });
                        huellas.dato(&(ahora, s.tomado, d.dialogo_abierto(0)));
                        assert!(s.tomado, "{nombre}: abierto, todo es suyo");
                    }
                    let textos = [texto];
                    huellas.imagen(&pintar(&p, &|s| dibujar_todos_con(s, &p, &d, &[], &textos.as_slice())));
                }
            }
        }
        huellas.comprobar(HUELLAS_EL_DIALOGO_CONTESTA_Y_SE_VE_PASO_A_PASO);
    }

    /// El diálogo que pide un texto escribe, contesta y se ve como se anotó (cuando daba lo
    /// mismo que el de antes), paso a paso; «cambiado» avisa solo cuando cambia lo escrito.
    #[test]
    fn el_dialogo_que_pide_un_texto_escribe_contesta_y_se_ve() {
        let mut huellas = Huellas::nuevas("el_dialogo_que_pide_un_texto_escribe_contesta_y_se_ve");
        use crate::dialogo::Respuesta;
        use rustgraph_catalogo::aviso;
        use rustgraph_logica::dialogo as dl;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (600u32, 400u32);
        let pantalla = Rect::new(0, 0, ancho, alto);
        let pintar = |p: &Paleta, f: &dyn Fn(&Surface)| {
            let mut px = std::vec![0u32; (ancho * alto) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
            s.fill_rect(pantalla, p.escritorio);
            s.fill_rect(Rect::new(40, 30, 200, 120), p.acento);
            f(&s);
            px
        };
        let (titulo, texto) = ("Renombrar", "El nombre nuevo del archivo:");
        #[derive(Copy, Clone)]
        enum Paso { Mover(i64, i64), Clic(i64, i64), Soltar, Tecla(u32), ConMayus(u32), Boton(i64), ClicBoton(i64), ClicCerrar }
        use Paso::*;
        // En el campo: (x, y) desde su esquina.
        let casos: &[(&str, &str, &[Paso])] = &[
            ("abierto: todo elegido", "pieza.nc", &[]),
            ("vacío", "", &[]),
            ("escribir reemplaza lo elegido", "pieza.nc", &[Tecla(25), Tecla(18), Tecla(46), Tecla(24)]),
            ("retroceso: borra lo elegido", "pieza.nc", &[Tecla(codigo::RETROCESO)]),
            ("las flechas mueven el cursor, no el botón", "pieza.nc", &[Tecla(codigo::IZQUIERDA), Tecla(codigo::IZQUIERDA), Tecla(codigo::DERECHA)]),
            ("Inicio y Mayús + Fin", "pieza.nc", &[Tecla(codigo::INICIO), ConMayus(codigo::FIN)]),
            ("clic en el campo", "pieza.nc", &[Clic(30, 16), Soltar]),
            ("arrastrar en el campo", "pieza.nc", &[Clic(14, 16), Mover(50, 16), Soltar]),
            ("moverse sin apretar no elige", "pieza.nc", &[Clic(14, 16), Soltar, Mover(60, 16), Mover(2, 16)]),
            ("el puntero sobre un botón", "pieza.nc", &[Boton(1)]),
            ("Tab marca el otro botón", "pieza.nc", &[Tecla(codigo::TAB)]),
            ("Mayús + Tab", "pieza.nc", &[ConMayus(codigo::TAB)]),
            ("Enter: el marcado", "pieza.nc", &[Tecla(25), Tecla(codigo::ENTER)]),
            ("Tab y Enter: el otro", "pieza.nc", &[Tecla(codigo::TAB), Tecla(codigo::ENTER)]),
            ("Escape", "pieza.nc", &[Tecla(codigo::ESC)]),
            ("clic en un botón", "pieza.nc", &[Boton(1), ClicBoton(1)]),
            ("clic en la «×»", "pieza.nc", &[ClicCerrar]),
            ("un nombre largo se corre", "tapa_lateral_izquierda_del_mueble_bajo_de_cocina_con_tres_cajones_v2.nc", &[]),
            ("un nombre largo: Inicio, y clic corrido", "tapa_lateral_izquierda_del_mueble_bajo_de_cocina_con_tres_cajones_v2.nc", &[Clic(200, 16), Soltar, Tecla(codigo::INICIO)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut r: Relaciones<1, 2> = Relaciones::nueva();
            r.agregar(widget::PEDIR, titulo, Lugar::En([q(0), q(0), q(ancho as i64), q(alto as i64)]), "cambio").unwrap();
            r.opcion(Opcion::nueva("Aceptar", "b0")).unwrap();
            r.opcion(Opcion::nueva("Cancelar", "b1")).unwrap();
            r.al(aviso::CERRAR, "cancelar").unwrap();
            let app = Aplicacion { funciones: &["b0", "b1", "cancelar", "cambio"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
            for &(nombre, inicial, pasos) in casos {
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                assert!(!d.dialogo_abierto(0), "nace escondido");
                d.pedir_texto(0, texto, inicial).unwrap();
                assert!(d.dialogo_abierto(0));
                let t = d.tensor(0).unwrap();
                let (caja, rc) = (dl::caja(t), dl::campo(t));
                let centro = |r: [i64; 4]| (r[0] + r[2] / 2, r[1] + r[3] / 2);
                let mut puntero = (5i64, 5i64);
                for &paso in pasos {
                    let (x, y) = match paso {
                        Mover(x, y) | Clic(x, y) => (rc.x as i64 + x, rc.y as i64 + y),
                        Boton(i) | ClicBoton(i) => centro(dl::boton(caja, i)),
                        ClicCerrar => centro(dl::cerrar(caja)),
                        Soltar | Tecla(_) | ConMayus(_) => puntero,
                    };
                    puntero = (x, y);
                    let entrada = match paso {
                        Mover(..) | Boton(_) => Entrada::en(x, y, Suceso::Movio),
                        Clic(..) | ClicBoton(_) | ClicCerrar => Entrada::en(x, y, Suceso::Clic),
                        Soltar => Entrada::en(x, y, Suceso::Suelto),
                        Tecla(k) => Entrada::en(x, y, Suceso::Tecla(k)),
                        ConMayus(k) => Entrada::en(x, y, Suceso::Tecla(k)).con_mayus(true),
                    };
                    let antes_texto = std::string::String::from(d.campo(0).unwrap().texto());
                    let s = d.vuelta(&entrada, 0);
                    let cambio = d.dialogo_abierto(0) && d.campo(0).unwrap().texto() != antes_texto;
                    let respuesta = s.funciones().iter().find(|&&f| f != 3).map(|&f| if f == 2 { Respuesta::Cancelar } else { Respuesta::Boton(f as usize) });
                    huellas.dato(&(respuesta, s.funciones().contains(&3), s.tomado, d.dialogo_abierto(0), d.campo(0).unwrap().texto()));
                    assert_eq!(cambio, s.funciones().contains(&3), "{nombre}: «cambiado» cuando cambió lo escrito");
                    assert!(s.tomado, "{nombre}: abierto, todo es suyo");
                }
                let textos = [texto];
                huellas.imagen(&pintar(&p, &|s| dibujar_todos_con(s, &p, &d, &[], &textos.as_slice())));
            }
            // Lo que no entra lo dice y no abre; abrir_dialogo lo abre vacío.
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            let err = d.pedir_texto(0, texto, "ma\u{7}ana.nc").unwrap_err();
            assert_eq!(err.tipo, rustgraph_logica::TipoError::CaracterNoVa);
            let mut d2 = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
            assert!(d2.pedir_texto(0, texto, "ma\u{f1}ana.nc").is_ok(), "con eñe entra");
            assert_eq!(d2.campo(0).unwrap().texto(), "ma\u{f1}ana.nc");
            let err = d.pedir_texto(0, texto, &"a".repeat(300)).unwrap_err();
            assert_eq!(err.tipo, rustgraph_logica::TipoError::TextoDeMas);
            let err = d.pedir_texto(0, &"palabra ".repeat(100), "x").unwrap_err();
            assert_eq!(err.tipo, rustgraph_logica::TipoError::TextoDeMas);
            assert!(!d.dialogo_abierto(0));
            d.abrir_dialogo(0, texto).unwrap();
            assert!(d.dialogo_abierto(0) && d.campo(0).unwrap().texto().is_empty());
        }
        // A un diálogo sin campo no se le pide un texto, y no tiene campo.
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::DIALOGO, "Aviso", Lugar::En([q(0), q(0), q(600), q(400)]), "").unwrap();
        r.opcion(Opcion::nueva("Aceptar", "")).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert_eq!(d.pedir_texto(0, "x", "y").unwrap_err().tipo, rustgraph_logica::TipoError::NoLlevaRenglones);
        assert!(d.campo(0).is_none());
        huellas.comprobar(HUELLAS_EL_DIALOGO_QUE_PIDE_UN_TEXTO_ESCRIBE_CONTESTA_Y_SE_VE);
    }

    /// El progreso leído del tensor da los mismos píxeles que `dibujar_progreso` de siempre.
    #[test]
    fn el_progreso_del_tensor_es_el_de_siempre() {
        let q = Q64::de_entero;
        let (ancho, alto) = (500u32, 60u32);
        let casos: &[(i64, i64, i64, [i64; 4])] = &[
            (0, 100, 0, [20, 20, 400, 8]),
            (0, 100, 64, [20, 20, 400, 8]),
            (0, 100, 100, [20, 20, 400, 8]),
            (10, 20, 15, [20, 10, 300, 20]),
            (0, 0, 0, [20, 20, 400, 8]),
            (0, 1000, 3, [20, 20, 400, 8]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for &(min, max, v, l) in casos {
                let mut r: Relaciones<1, 1> = Relaciones::nueva();
                r.agregar(widget::PROGRESO, "Calculando", Lugar::En(l.map(q)), "").unwrap();
                r.rango(q(min), q(max)).unwrap();
                let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                assert!(d.poner_valor(0, q(v)));
                assert!(!d.poner_valor(0, q(max + 1)), "fuera del rango no se pone");
                let a = pintar_con(&p, ancho, alto, &|s| dibujar_todos(s, &p, &d, &[]));
                let rect = Rect::new(l[0] as i32, l[1] as i32, l[2] as u32, l[3] as u32);
                let b = pintar_con(&p, ancho, alto, &|s| crate::aviso::dibujar_progreso(s, &p, rect, (v - min) as u64, (max - min) as u64));
                assert!(a == b, "{v} de {min} a {max}");
            }
        }
    }

    /// El divisor reparte, arrastra, avisa y se ve como se anotó (cuando daba lo mismo que el
    /// de antes); el suceso es suyo solo con la raya o mientras se arrastra.
    #[test]
    fn el_divisor_reparte_arrastra_y_se_ve() {
        let mut huellas = Huellas::nuevas("el_divisor_reparte_arrastra_y_se_ve");
        use rustgraph_logica::divisor as dv;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let (ancho, alto) = (700u32, 460u32);
        // (vertical, mínimo, posición, área)
        let clases: &[(bool, i64, i64, [i64; 4])] = &[
            (true, 120, 260, [20, 10, 600, 400]),
            (false, 80, 150, [20, 10, 600, 400]),
            (true, 120, 500, [20, 10, 600, 400]),
            (true, 120, 260, [20, 10, 200, 400]),
            (false, 40, 40, [0, 0, 700, 300]),
        ];
        #[derive(Copy, Clone)]
        enum Paso { Mover(i64), Clic(i64), Soltar }
        use Paso::*;
        // Las coordenadas, desde la raya (a lo largo del eje que corta).
        let pasos: &[Paso] = &[Mover(2), Clic(2), Mover(52), Mover(-400), Mover(900), Mover(30), Soltar, Mover(-60), Clic(-30)];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for &(vertical, min, pos, l) in clases {
                let nombre = std::format!("vertical {vertical}, mínimo {min}, posición {pos}, área {l:?}");
                let mut r: Relaciones<1, 1> = Relaciones::nueva();
                r.agregar(widget::DIVISOR, "", Lugar::En(l.map(q)), "repartir").unwrap();
                r.rango(q(min), q(1_000_000)).unwrap();
                r.valor(q(pos)).unwrap();
                if !vertical {
                    r.variante(variante::HORIZONTAL).unwrap();
                }
                let app = Aplicacion { funciones: &["repartir"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                d.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0);
                huellas.dato(&d.partir_divisor(0).unwrap());
                for (k, &paso) in pasos.iter().enumerate() {
                    let raya = d.partir_divisor(0).unwrap()[1];
                    let a_lo_largo = |c: i64| if vertical { (raya[0] + c, raya[1] + raya[3] / 2) } else { (raya[0] + raya[2] / 2, raya[1] + c) };
                    let (x, y, su) = match paso {
                        Mover(c) => { let (x, y) = a_lo_largo(c); (x, y, Suceso::Movio) }
                        Clic(c) => { let (x, y) = a_lo_largo(c); (x, y, Suceso::Clic) }
                        Soltar => (0, 0, Suceso::Suelto),
                    };
                    let antes = dv::arrastrando(d.tensor(0).unwrap());
                    let en_la_raya = x >= raya[0] && x < raya[0] + raya[2] && y >= raya[1] && y < raya[1] + raya[3];
                    let s = d.vuelta(&Entrada::en(x, y, su), 0);
                    let suyo = match paso { Clic(_) => en_la_raya, Mover(_) | Soltar => antes };
                    assert_eq!(s.tomado, suyo, "{nombre}: paso {k}, el suceso es suyo solo con la raya");
                    huellas.dato(&(s.funciones().contains(&0), s.tomado, d.partir_divisor(0).unwrap(), dv::arrastrando(d.tensor(0).unwrap())));
                }
                huellas.imagen(&pintar_con(&p, ancho, alto, &|s| dibujar_todos(s, &p, &d, &[])));
                // Mientras se arrastra, la línea es del acento.
                let mut d2 = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let raya = d2.partir_divisor(0).unwrap()[1];
                d2.vuelta(&Entrada::en(raya[0] + 1, raya[1] + 1, Suceso::Clic), 0);
                assert!(dv::arrastrando(d2.tensor(0).unwrap()), "{nombre}");
                huellas.imagen(&pintar_con(&p, ancho, alto, &|s| dibujar_todos(s, &p, &d2, &[])));
            }
        }
        // Lo que no es un divisor no se parte.
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::PROGRESO, "", Lugar::En([q(0), q(0), q(10), q(10)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(10), q(10)] };
        assert!(Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap().partir_divisor(0).is_none());
        huellas.comprobar(HUELLAS_EL_DIVISOR_REPARTE_ARRASTRA_Y_SE_VE);
    }

    /// El globo leído del tensor aparece y se va cuando el Reposo de siempre lo dice, da los
    /// mismos píxeles que `dibujar_aviso` y no le quita el ratón a lo de abajo.
    #[test]
    fn el_globo_del_tensor_es_el_de_siempre() {
        use crate::aviso::{Reposo, REPOSO_AVISO_NS as R};
        use motor::Point2D;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let (ancho, alto) = (500u32, 300u32);
        let pantalla = Rect::new(0, 0, ancho, alto);
        let texto = "Abrir una carpeta (Ctrl+O)";
        let lugar = [100, 100, 150, 40];
        // (x, y, momento, suceso)
        let pasos: &[(i64, i64, u64, Suceso)] = &[
            (0, 0, 0, Suceso::Nada),
            (120, 110, 1000, Suceso::Movio),
            (120, 110, 1000 + R - 1, Suceso::Nada),
            (120, 110, 1000 + R, Suceso::Nada),
            (120, 110, 5 * R, Suceso::Movio),
            (121, 110, 5 * R + 1, Suceso::Movio),
            (121, 110, 6 * R, Suceso::Nada),
            (121, 110, 6 * R + 1, Suceso::Nada),
            (240, 135, 7 * R, Suceso::Movio),
            (240, 135, 9 * R, Suceso::Nada),
            (400, 250, 10 * R, Suceso::Movio),
            (400, 250, 12 * R, Suceso::Nada),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut r: Relaciones<2, 1> = Relaciones::nueva();
            r.agregar(widget::BOTON, "Abrir", Lugar::En(lugar.map(q)), "abrir").unwrap();
            r.agregar(widget::GLOBO, texto, Lugar::En(lugar.map(q)), "").unwrap();
            let app = Aplicacion { funciones: &["abrir"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
            let mut v = Reposo::nuevo();
            let rect = Rect::new(lugar[0] as i32, lugar[1] as i32, lugar[2] as u32, lugar[3] as u32);
            for (k, &(x, y, ns, su)) in pasos.iter().enumerate() {
                if su.de_raton() {
                    v.puntero(Point2D::new(x as i32, y as i32), ns);
                }
                d.vuelta(&Entrada::en(x, y, su).en_momento(ns), 0);
                let abierto = d.tensor(1).unwrap().bits(c0::ESTADO) & estado::ABIERTO != 0;
                assert_eq!(abierto, v.quieto_sobre(rect, ns), "paso {k}");
                // Solo el botón: el globo se dibuja aparte, encima.
                let a = pintar_con(&p, ancho, alto, &|s| dibujar_todos(s, &p, &d, &[]));
                let pt = v.punto();
                let b = pintar_con(&p, ancho, alto, &|s| {
                    dibujar(s, &p, &d, 0, &[]);
                    if abierto {
                        crate::aviso::dibujar_aviso(s, &p, pt, texto, pantalla, &Fuente::PEQUENA);
                    }
                });
                assert!(a == b, "paso {k}");
            }
            // El ratón sigue siendo del botón de abajo.
            d.vuelta(&Entrada::en(120, 110, Suceso::Clic), 0);
            let s = d.vuelta(&Entrada::en(120, 110, Suceso::Suelto), 0);
            assert_eq!(s.funciones(), &[0], "el botón de abajo se tocó");
        }
    }

    /// Un editor y una terminal manejados por una vista (la vista toma lo suyo y avisa
    /// «entrada»; la app se lo pasa) quedan igual, y se dibujan igual, que los de siempre, que
    /// recibían todos los eventos y se ocupaban solos de su foco.
    #[test]
    fn la_vista_le_pasa_a_su_contenido_lo_suyo() {
        use core::cell::RefCell;
        use motor::Point2D;
        use rustgraph_catalogo::aviso;
        use rustgraph_editor::Editor;
        use rustgraph_teclado::codigo;
        use rustgraph_terminal::{celdas_memoria, Terminal, CELDA_VACIA};
        let q = Q64::de_entero;
        let (ancho, alto) = (640u32, 480u32);
        let (le, lt) = ([20i64, 20, 380, 200], [20i64, 240, 380, 200]);
        let r4 = |l: [i64; 4]| Rect::new(l[0] as i32, l[1] as i32, l[2] as u32, l[3] as u32);
        struct Contenido<'a, 'b> {
            editor: RefCell<Editor<'a>>,
            terminal: RefCell<Terminal<'b>>,
        }
        impl Renglones for Contenido<'_, '_> {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, r: Rect) {
                match e {
                    1 => self.editor.borrow_mut().dibujar(s, p, r, 0),
                    _ => self.terminal.borrow().dibujar(s, p, r, &Fuente::MONO),
                }
            }
        }
        // (evento, entrada)
        let tecla = |k: u32| [Evento::TeclaPresionada(k), Evento::TeclaLiberada(k)];
        let en = |l: [i64; 4], dx: i64, dy: i64| Point2D::new((l[0] + dx) as i32, (l[1] + dy) as i32);
        let mut evs: std::vec::Vec<Evento> = std::vec::Vec::new();
        evs.push(Evento::MouseMove(en(le, 60, 20)));
        evs.push(Evento::MouseClick(en(le, 60, 20)));
        evs.push(Evento::MouseSuelto(en(le, 60, 20)));
        for k in [30, 48, codigo::TAB, 46] {
            evs.extend(tecla(k));
        }
        evs.push(Evento::TeclaPresionada(codigo::MAYUS_IZQ));
        evs.extend(tecla(codigo::IZQUIERDA));
        evs.extend(tecla(codigo::IZQUIERDA));
        evs.push(Evento::TeclaLiberada(codigo::MAYUS_IZQ));
        evs.extend(tecla(30));
        // Arrastrar para elegir, saliendo del editor y soltando afuera.
        evs.push(Evento::MouseClick(en(le, 30, 20)));
        evs.push(Evento::MouseMove(en(le, 80, 20)));
        evs.push(Evento::MouseMove(en(le, 500, 20)));
        evs.push(Evento::MouseSuelto(en(le, 500, 20)));
        // A la terminal: el editor pierde el foco; las teclas van a la terminal.
        evs.push(Evento::MouseMove(en(lt, 50, 50)));
        evs.push(Evento::MouseClick(en(lt, 50, 50)));
        evs.push(Evento::MouseSuelto(en(lt, 50, 50)));
        for k in [38, 31, codigo::TAB, codigo::ENTER] {
            evs.extend(tecla(k));
        }
        // Al botón: nadie tiene el foco; la tecla no va a ninguno.
        evs.push(Evento::MouseMove(Point2D::new(500, 40)));
        evs.push(Evento::MouseClick(Point2D::new(500, 40)));
        evs.push(Evento::MouseSuelto(Point2D::new(500, 40)));
        evs.extend(tecla(30));
        // La rueda sobre el editor.
        evs.push(Evento::MouseMove(en(le, 60, 60)));
        evs.push(Evento::Rueda(-1));
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut r: Relaciones<3, 1> = Relaciones::nueva();
            r.agregar(widget::BOTON, "Otro", Lugar::En([q(440), q(20), q(120), q(32)]), "otro").unwrap();
            r.agregar(widget::VISTA, "Editor", Lugar::En(le.map(q)), "").unwrap();
            r.al(aviso::ENTRADA, "al_editor").unwrap();
            r.agregar(widget::VISTA, "Terminal", Lugar::En(lt.map(q)), "").unwrap();
            r.al(aviso::ENTRADA, "a_la_terminal").unwrap();
            let app = Aplicacion { funciones: &["otro", "al_editor", "a_la_terminal"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
            let (mut ma, mut mb) = (std::vec![0u8; rustgraph_editor::bytes_memoria(4096)], std::vec![0u8; rustgraph_editor::bytes_memoria(4096)]);
            let mut va = Editor::nuevo(&mut ma).unwrap();
            va.cargar(b"fn main() {\n    let x = 1;\n}\n").unwrap();
            let mut vb = Editor::nuevo(&mut mb).unwrap();
            vb.cargar(b"fn main() {\n    let x = 1;\n}\n").unwrap();
            let (mut ca, mut cb) = (std::vec![CELDA_VACIA; celdas_memoria(40, 10, 4)], std::vec![CELDA_VACIA; celdas_memoria(40, 10, 4)]);
            let mut ta = Terminal::nueva(&mut ca, 40, 10).unwrap();
            let tb = Terminal::nueva(&mut cb, 40, 10).unwrap();
            ta.recibir(b"\x1b[32m~/lincat\x1b[0m $ ");
            let c = Contenido { editor: RefCell::new(vb), terminal: RefCell::new(tb) };
            c.terminal.borrow_mut().recibir(b"\x1b[32m~/lincat\x1b[0m $ ");
            let mut puntero = Point2D::new(0, 0);
            for (k, ev) in evs.iter().enumerate() {
                // El de siempre: todo a los dos, y cada uno ve su foco con sus clics.
                va.procesar(ev, r4(le));
                if let Evento::MouseClick(pt) = ev {
                    ta.foco = r4(lt).contains(*pt);
                }
                if ta.foco || !matches!(ev, Evento::TeclaPresionada(_)) {
                    ta.procesar(ev, r4(lt));
                }
                // El del tensor: lo que la vista dice que es suyo.
                if let Evento::MouseMove(pt) | Evento::MouseClick(pt) | Evento::MouseSuelto(pt) = ev {
                    puntero = *pt;
                }
                let s = d.vuelta(&Entrada::de_evento(ev, puntero), 0);
                for &f in s.funciones() {
                    match f {
                        1 => { c.editor.borrow_mut().procesar(ev, r4(le)); }
                        2 => { c.terminal.borrow_mut().procesar(ev, r4(lt)); }
                        _ => {}
                    }
                }
                c.editor.borrow_mut().poner_foco(d.tiene_foco(1));
                c.terminal.borrow_mut().foco = d.tiene_foco(2);
                assert_eq!(va.texto(), c.editor.borrow().texto(), "paso {k}: el texto del editor");
                assert_eq!(ta.para_enviar(), c.terminal.borrow().para_enviar(), "paso {k}: lo que manda la terminal");
            }
            assert!(c.terminal.borrow().para_enviar().len() >= 3, "la terminal recibió las teclas");
            assert!(va.texto() != b"fn main() {\n    let x = 1;\n}\n", "el editor recibió las teclas");
            let a = pintar_con(&p, ancho, alto, &|s| dibujar_todos_con(s, &p, &d, &[], &c));
            let va = RefCell::new(va);
            let b = pintar_con(&p, ancho, alto, &|s| {
                dibujar(s, &p, &d, 0, &[]);
                va.borrow_mut().dibujar(s, &p, r4(le), 0);
                ta.dibujar(s, &p, r4(lt), &Fuente::MONO);
            });
            if a != b {
                let difs: std::vec::Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
                std::eprintln!("{} distintos, primero en ({}, {})", difs.len(), difs[0] % ancho as usize, difs[0] / ancho as usize);
            }
            assert!(a == b);
        }
    }

    /// El diálogo de archivos como vista modal: abierto, todo es de su contenido (el mismo
    /// DialogoArchivo de siempre contesta lo mismo y se dibuja igual) y lo de abajo no ve nada;
    /// cerrado, lo de abajo vuelve a ver.
    #[test]
    fn el_dialogo_de_archivos_es_una_vista_que_tapa_todo() {
        use crate::archivos::{DialogoArchivo, Entrada as Fila, ModoDialogo, RespuestaDialogo, BANCO_NOMBRES, MAX_ENTRADAS};
        use core::cell::RefCell;
        use motor::Point2D;
        use rustgraph_catalogo::aviso;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (800u32, 560u32);
        let dir = std::format!("{}/rg-vista-archivos-{}", std::env::temp_dir().display(), std::process::id());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(std::format!("{dir}/Programas")).unwrap();
        for f in ["pieza.nc", "brida.nc", "notas.txt"] {
            std::fs::write(std::format!("{dir}/{f}"), b"G0 X0\n").unwrap();
        }
        std::fs::write(std::format!("{dir}/Programas/tapa.nc"), b"G0\n").unwrap();
        struct Contenido<'a>(RefCell<DialogoArchivo<'a>>);
        impl Renglones for Contenido<'_> {
            fn texto(&self, _e: u8, _k: usize) -> &str {
                ""
            }
            fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
                self.0.borrow_mut().dibujar(s, p, r);
            }
        }
        let nuevo = || {
            let mut a = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir programa", std::vec::Vec::leak(std::vec![0u8; BANCO_NOMBRES]), std::vec::Vec::leak(std::vec![Fila::default(); MAX_ENTRADAS]));
            a.extensiones = &["nc"];
            a.abrir_en(dir.as_bytes()).unwrap();
            a
        };
        let lugar = [40i64, 30, 720, 480];
        let area = Rect::new(40, 30, 720, 480);
        let tecla = |k: u32| [Evento::TeclaPresionada(k), Evento::TeclaLiberada(k)];
        for p in [Paleta::oscura(), Paleta::clara()] {
            let mut r: Relaciones<3, 1> = Relaciones::nueva();
            r.agregar(widget::BOTON, "Abrir…", Lugar::En([q(10), q(10), q(100), q(30)]), "abrir").unwrap();
            r.agregar(widget::CAMPO, "Buscar", Lugar::En([q(120), q(10), q(200), q(30)]), "").unwrap();
            r.agregar(widget::ARCHIVOS, "Abrir programa", Lugar::En(lugar.map(q)), "").unwrap();
            r.al(aviso::ENTRADA, "al_dialogo").unwrap();
            let app = Aplicacion { funciones: &["abrir", "al_dialogo"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
            let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
            assert!(!d.dialogo_abierto(2), "nace escondido");
            assert!(d.abrir_archivos(2, true) && d.dialogo_abierto(2));
            assert!(!d.abrir_archivos(0, true), "un botón no es un diálogo de archivos");
            let mut v = nuevo();
            let c = Contenido(RefCell::new(nuevo()));
            // Abierto: el botón de abajo no ve el clic, Tab no pasa el foco al campo, y las
            // teclas y los clics van al diálogo.
            let mut evs: std::vec::Vec<Evento> = std::vec![Evento::MouseMove(Point2D::new(50, 20)), Evento::MouseClick(Point2D::new(50, 20)), Evento::MouseSuelto(Point2D::new(50, 20))];
            evs.extend(tecla(codigo::TAB));
            evs.extend(tecla(codigo::ABAJO));
            evs.push(Evento::MouseMove(Point2D::new(400, 200)));
            evs.extend(tecla(codigo::ENTER));
            let mut puntero = Point2D::new(0, 0);
            let mut respuesta = None;
            for (k, ev) in evs.iter().chain(tecla(codigo::ESC).iter()).enumerate() {
                let antes = v.procesar(ev, area).1;
                if let Evento::MouseMove(pt) | Evento::MouseClick(pt) | Evento::MouseSuelto(pt) = ev {
                    puntero = *pt;
                }
                let s = d.vuelta(&Entrada::de_evento(ev, puntero), 0);
                assert!(!s.funciones().contains(&0), "paso {k}: el botón de abajo no ve nada");
                assert!(!d.tiene_foco(1), "paso {k}: Tab no pasa el foco con el diálogo abierto");
                let mut ahora = None;
                for &f in s.funciones() {
                    if f == 1 {
                        ahora = c.0.borrow_mut().procesar(ev, area).1;
                    }
                }
                assert_eq!(antes, ahora, "paso {k}");
                assert_eq!(v.carpeta(), c.0.borrow().carpeta(), "paso {k}");
                if ahora.is_some() {
                    respuesta = ahora;
                    break;
                }
                if k == evs.len() - 1 {
                    // Antes de Escape: se dibujan igual.
                    let a = pintar_con(&p, ancho, alto, &|s| dibujar_todos_con(s, &p, &d, &[], &c));
                    let vv = RefCell::new(&mut v);
                    let b = pintar_con(&p, ancho, alto, &|s| {
                        dibujar(s, &p, &d, 0, &[]);
                        dibujar(s, &p, &d, 1, &[]);
                        vv.borrow_mut().dibujar(s, &p, area);
                    });
                    assert!(a == b, "se dibuja igual");
                }
            }
            assert_eq!(respuesta, Some(RespuestaDialogo::Cancelar));
            assert!(c.0.borrow().carpeta().ends_with(b"Programas"), "Enter entró a la carpeta");
            // Cerrado por la app: el botón vuelve a ver.
            assert!(d.abrir_archivos(2, false) && !d.dialogo_abierto(2));
            d.vuelta(&Entrada::en(50, 20, Suceso::Clic), 0);
            let s = d.vuelta(&Entrada::en(50, 20, Suceso::Suelto), 0);
            assert_eq!(s.funciones(), &[0]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Un clic en un widget de más arriba le saca el foco al campo y a la vista de abajo (antes,
    /// como a ellos el clic les llegaba como nada, se quedaban con el foco y con las teclas).
    #[test]
    fn un_clic_en_otro_saca_el_foco() {
        use rustgraph_catalogo::aviso;
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let mut r: Relaciones<3, 1> = Relaciones::nueva();
        r.agregar(widget::CAMPO, "Nombre", Lugar::En([q(10), q(10), q(200), q(34)]), "cambio").unwrap();
        r.agregar(widget::VISTA, "Editor", Lugar::En([q(10), q(60), q(300), q(200)]), "").unwrap();
        r.al(aviso::ENTRADA, "al_editor").unwrap();
        r.agregar(widget::BOTON, "Otro", Lugar::En([q(400), q(10), q(100), q(32)]), "otro").unwrap();
        let app = Aplicacion { funciones: &["cambio", "al_editor", "otro"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        for (e, (x, y)) in [(0u8, (50, 20)), (1, (50, 100))] {
            d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
            d.vuelta(&Entrada::en(x, y, Suceso::Suelto), 0);
            assert!(d.tiene_foco(e), "{e}: el clic adentro le da el foco");
            d.vuelta(&Entrada::en(420, 20, Suceso::Clic), 0);
            assert_eq!(d.vuelta(&Entrada::en(420, 20, Suceso::Suelto), 0).funciones(), &[2]);
            assert!(!d.tiene_foco(e), "{e}: el clic en el botón se lo saca");
            let s = d.vuelta(&Entrada::en(420, 20, Suceso::Tecla(30)), 0);
            assert!(s.funciones().is_empty() && !s.tomado, "{e}: la tecla ya no es suya");
        }
    }

    #[test]
    fn el_dialogo_abierto_tapa_todo() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<4, 2> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Uno", Lugar::En([q(10), q(10), q(100), q(30)]), "uno").unwrap();
        r.agregar(widget::BOTON, "Dos", Lugar::En([q(10), q(50), q(100), q(30)]), "dos").unwrap();
        r.agregar(widget::BOTON, "Tres", Lugar::En([q(10), q(90), q(100), q(30)]), "tres").unwrap();
        r.agregar(widget::DIALOGO, "Aviso", Lugar::En([q(0), q(0), q(600), q(400)]), "").unwrap();
        r.opcion(Opcion::nueva("Aceptar", "aceptar")).unwrap();
        r.opcion(Opcion::nueva("Cancelar", "")).unwrap();
        let app = Aplicacion { funciones: &["uno", "dos", "tres", "aceptar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
        let foco = |d: &Director<[TensorWidget; 4], 4, 2>| (0..4u8).find(|&e| d.tensor(e).unwrap().bits(c0::ESTADO) & estado::FOCO != 0);
        // Tab y Mayús + Tab, sin diálogo.
        d.vuelta(&Entrada::en(500, 300, Suceso::Tecla(codigo::TAB)), 0);
        assert_eq!(foco(&d), Some(0));
        d.vuelta(&Entrada::en(500, 300, Suceso::Tecla(codigo::TAB)).con_mayus(true), 0);
        assert_eq!(foco(&d), Some(2), "para atrás da la vuelta");
        d.vuelta(&Entrada::en(500, 300, Suceso::Tecla(codigo::TAB)).con_mayus(true), 0);
        assert_eq!(foco(&d), Some(1));
        // Abierto: el clic en «Uno» no llega y Tab es del diálogo.
        d.abrir_dialogo(3, "¿Seguro?").unwrap();
        for su in [Suceso::Clic, Suceso::Suelto] {
            let s = d.vuelta(&Entrada::en(20, 20, su), 0);
            assert!(s.funciones().is_empty() && s.tomado);
        }
        d.vuelta(&Entrada::en(20, 20, Suceso::Tecla(codigo::TAB)), 0);
        assert_eq!(foco(&d), Some(1), "Tab no pasa el foco");
        assert_eq!(d.elegido(3), Some(1), "Tab marcó el otro botón");
        // Enter: «Cancelar» no lleva función; se cierra igual.
        let s = d.vuelta(&Entrada::en(20, 20, Suceso::Tecla(codigo::ENTER)), 0);
        assert!(s.funciones().is_empty() && !d.dialogo_abierto(3));
        // Cerrado, el clic en «Uno» vuelve a llegar.
        d.vuelta(&Entrada::en(20, 20, Suceso::Movio), 0);
        d.vuelta(&Entrada::en(20, 20, Suceso::Clic), 0);
        assert_eq!(d.vuelta(&Entrada::en(20, 20, Suceso::Suelto), 0).funciones(), &[0]);
        // Lo que no entra, y lo que no es un diálogo.
        let mut b = [0u8; 256];
        let err = d.abrir_dialogo(3, &"palabra ".repeat(100)).unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("el texto de «Aviso» ocupa 800 y entran 512"));
        let err = d.abrir_dialogo(3, &"a\n".repeat(11)).unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("el texto de «Aviso» ocupa 12 y entran 10"));
        assert!(d.abrir_dialogo(0, "x").is_err() && !d.dialogo_abierto(3));
        // Sin botones no carga.
        let mut r2: Relaciones<1, 0> = Relaciones::nueva();
        r2.agregar(widget::DIALOGO, "Mudo", Lugar::En([q(0), q(0), q(600), q(400)]), "").unwrap();
        let app2 = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(400)] };
        let err = Director::cargar(&r2, &app2, [TensorWidget::nuevo()]).err().expect("sin botones");
        assert!(err.escribir(&mut b).unwrap().starts_with("el diálogo «Mudo» no tiene botones"));
    }

    /// El campo de una línea leído del tensor da los mismos píxeles, deja el mismo texto y toma
    /// las mismas teclas que el CampoLinea de siempre manejado a mano, con el teclado
    /// latinoamericano (acentos, eñes, teclas muertas, Mayús y AltGr); avisa «cambiado» al
    /// cambiar el texto y «aceptar» con Enter.
    #[test]
    fn el_campo_de_una_linea_del_tensor_es_el_de_siempre() {
        use motor::Point2D;
        use rustgraph_entrada_texto::linea::CampoLinea;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::{codigo, Distribucion, Teclado};
        let q = Q64::de_entero;
        let (ancho, alto) = (360u32, 80u32);
        #[derive(Copy, Clone)]
        enum Paso { Clic(i32, i32), Tecla(u32), Mayus(u32), AltGr(u32) }
        use Paso::*;
        let clic = Clic(60, 27);
        let con = |teclas: &[Paso]| [&[clic][..], teclas].concat();
        // c a m i ´ o n
        let camion = [Tecla(46), Tecla(30), Tecla(50), Tecla(23), Tecla(26), Tecla(24), Tecla(49)];
        // (nombre, ancho, oculto, con barra, distribución, texto de entrada, pasos)
        let casos: std::vec::Vec<(&str, u32, bool, bool, Distribucion, &str, std::vec::Vec<Paso>)> = std::vec![
            ("vacío: el marcador", 240, false, false, Distribucion::Latinoamerica, "", std::vec![]),
            ("un clic: el foco", 240, false, false, Distribucion::Latinoamerica, "", std::vec![clic]),
            ("«camión» con la tecla muerta", 240, false, false, Distribucion::Latinoamerica, "", con(&camion)),
            ("la tecla muerta espera", 240, false, false, Distribucion::Latinoamerica, "", con(&[Tecla(46), Tecla(26)])),
            ("´ + b: los dos", 240, false, false, Distribucion::Latinoamerica, "", con(&[Tecla(26), Tecla(48)])),
            ("la eñe y Mayús", 240, false, false, Distribucion::Latinoamerica, "", con(&[Mayus(25), Tecla(23), Tecla(39), Tecla(18)])),
            ("AltGr: la arroba", 240, false, false, Distribucion::Latinoamerica, "", con(&[Tecla(23), Tecla(49), Tecla(32), Tecla(24), AltGr(16)])),
            ("retroceso sobre la ñ", 240, false, false, Distribucion::Latinoamerica, "año", con(&[Tecla(codigo::IZQUIERDA), Tecla(codigo::RETROCESO)])),
            ("inicio y suprimir", 240, false, false, Distribucion::Latinoamerica, "ñandú", con(&[Tecla(codigo::INICIO), Tecla(codigo::SUPRIMIR), Tecla(codigo::DERECHA)])),
            ("la «/» no va", 240, false, false, Distribucion::Us, "a", con(&[Tecla(53), Tecla(48)])),
            ("con barra, la «/» va", 240, false, true, Distribucion::Us, "a", con(&[Tecla(53), Tecla(48)])),
            ("oculto: puntos", 240, true, false, Distribucion::Latinoamerica, "", con(&camion)),
            ("texto largo: se corre", 160, false, false, Distribucion::Latinoamerica, "un nombre de archivo bastante largo", con(&[Tecla(codigo::FIN)])),
            ("Enter: «aceptar»", 240, false, false, Distribucion::Latinoamerica, "pieza", con(&[Tecla(codigo::ENTER)])),
            ("una tecla que no hace nada no es suya", 240, false, false, Distribucion::Latinoamerica, "pieza", con(&[Tecla(codigo::F5)])),
            ("clic afuera: sin foco", 240, false, false, Distribucion::Latinoamerica, "", con(&[Tecla(30), Clic(300, 70), Tecla(30)])),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (nombre, w, oculto, barra, dist, inicial, pasos) in &casos {
                let mut r: Relaciones<1, 0> = Relaciones::nueva();
                r.agregar(widget::LINEA, "Buscar", Lugar::En([q(10), q(10), q(*w as i64), q(34)]), "cambio").unwrap();
                r.al(rustgraph_catalogo::aviso::ACEPTAR, "aceptar").unwrap();
                let app = Aplicacion { funciones: &["cambio", "aceptar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let rect = Rect::new(10, 10, *w, 34);
                let mut v = CampoLinea::nuevo();
                v.oculto = *oculto;
                v.con_barra = *barra;
                assert!(v.fijar(inicial));
                d.poner_linea(0, &v).unwrap();
                for &paso in pasos.iter() {
                    let antes = std::string::String::from(v.texto());
                    let mut teclado = Teclado::nuevo(*dist);
                    // El de siempre, a mano.
                    let (entrada, suya) = match paso {
                        Clic(x, y) => {
                            v.foco = rect.contains(Point2D::new(x, y));
                            (Entrada::en(x as i64, y as i64, Suceso::Clic), v.foco)
                        }
                        Tecla(k) | Mayus(k) | AltGr(k) => {
                            teclado.mayus = matches!(paso, Mayus(_));
                            teclado.altgr = matches!(paso, AltGr(_));
                            let suya = v.foco && (k == codigo::ENTER || {
                                let p0 = v.partes();
                                v.tecla(k, &teclado) || v.partes() != p0
                            });
                            (Entrada::en(60, 27, Suceso::Tecla(k)).con_teclado(teclado), suya)
                        }
                    };
                    let aceptar = v.foco && matches!(paso, Tecla(codigo::ENTER));
                    let s = d.vuelta(&entrada, 0);
                    assert_eq!(s.tomado, suya, "{nombre}: si la tecla es suya");
                    let cambio = v.texto() != antes;
                    let esperadas: std::vec::Vec<u16> = [cambio.then_some(0), aceptar.then_some(1)].into_iter().flatten().collect();
                    assert_eq!(s.funciones(), &esperadas[..], "{nombre}");
                    let guardado = d.linea(0).unwrap();
                    assert_eq!((guardado.partes(), guardado.foco), (v.partes(), v.foco), "{nombre}: lo guardado");
                }
                let pintar = |f: &dyn Fn(&Surface)| {
                    let mut px = std::vec![0u32; (ancho * alto) as usize];
                    // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
                    let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
                    s.fill_rect(Rect::new(0, 0, ancho, alto), p.fondo);
                    f(&s);
                    px
                };
                let a = pintar(&|s| dibujar_todos(s, &p, &d, &[]));
                let b = pintar(&|s| v.dibujar(s, &p, rect, "Buscar"));
                assert!(a == b, "{nombre}");
            }
        }
        // Lo que no entra, el texto de siempre y lo que no es un campo de una línea; Tab pasa el
        // foco (no escribe).
        let mut r: Relaciones<3, 0> = Relaciones::nueva();
        r.agregar(widget::LINEA, "Nombre", Lugar::En([q(0), q(0), q(200), q(34)]), "").unwrap();
        r.agregar(widget::LINEA, "Clave", Lugar::En([q(0), q(40), q(200), q(34)]), "").unwrap();
        r.agregar(widget::ETIQUETA, "x", Lugar::En([q(0), q(80), q(50), q(20)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(120)] };
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 3, _>(|_| TensorWidget::nuevo())).unwrap();
        d.poner_texto(0, "señal").unwrap();
        assert_eq!(d.linea(0).unwrap().texto(), "señal");
        let largo = "ñ".repeat(128);
        let e = d.poner_texto(0, &largo).unwrap_err();
        assert_eq!((e.tipo, e.tiene, e.entran), (rustgraph_logica::TipoError::TextoDeMas, 256, 255));
        assert_eq!(d.linea(0).unwrap().texto(), "señal", "si no entra, no cambia");
        assert_eq!(d.poner_linea(2, &CampoLinea::nuevo()).unwrap_err().tipo, rustgraph_logica::TipoError::NoLlevaRenglones);
        assert!(d.linea(2).is_none());
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::Tecla(codigo::TAB)), 0);
        assert!(s.tomado && d.tiene_foco(1) && !d.tiene_foco(0));
        assert_eq!(d.linea(0).unwrap().texto(), "señal");
    }

    /// El campo leído del tensor da los mismos píxeles, y deja el mismo texto, que el Campo de
    /// siempre manejado a mano (el foco con el clic, el clic y el arrastre, las teclas), paso a
    /// paso; y avisa «cambiado» al cambiar el texto y «aceptar» con Enter.
    #[test]
    fn el_campo_del_tensor_es_el_de_siempre() {
        use motor::Point2D;
        use rustgraph_entrada_texto::Campo;
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let (ancho, alto) = (360u32, 140u32);
        #[derive(Copy, Clone)]
        enum Paso { Clic(i32, i32), Mover(i32, i32), Suelto(i32, i32), Tecla(u32), Mayus(u32), Momento(u64) }
        use Paso::*;
        // Las teclas de «hola mundo» (evdev).
        const HOLA: &[Paso] = &[Tecla(35), Tecla(24), Tecla(38), Tecla(30), Tecla(57), Tecla(50), Tecla(22), Tecla(49), Tecla(32), Tecla(24)];
        let hola_y = |mas: &[Paso]| [&[Clic(60, 27)][..], HOLA, mas].concat();
        // (nombre, lugar, contraseña, varios renglones, texto de entrada, pasos)
        let casos: std::vec::Vec<(&str, [i32; 4], bool, bool, &str, std::vec::Vec<Paso>)> = std::vec![
            ("vacío: el marcador", [10, 10, 240, 34], false, false, "", std::vec![]),
            ("un clic: el foco y el cursor", [10, 10, 240, 34], false, false, "", std::vec![Clic(60, 27)]),
            ("el cursor apagado (otro momento)", [10, 10, 240, 34], false, false, "", std::vec![Clic(60, 27), Momento(600_000_000)]),
            ("escribir «hola mundo»", [10, 10, 240, 34], false, false, "", hola_y(&[])),
            ("Mayús + Inicio: selecciona", [10, 10, 240, 34], false, false, "", hola_y(&[Mayus(codigo::INICIO)])),
            ("seleccionar y escribir encima", [10, 10, 240, 34], false, false, "", hola_y(&[Mayus(codigo::IZQUIERDA), Mayus(codigo::IZQUIERDA), Tecla(45)])),
            ("retroceso y suprimir", [10, 10, 240, 34], false, false, "", hola_y(&[Tecla(codigo::RETROCESO), Tecla(codigo::INICIO), Tecla(codigo::SUPRIMIR)])),
            ("arrastrar con el ratón", [10, 10, 240, 34], false, false, "una medida de 25 mm", std::vec![Clic(30, 27), Mover(120, 27), Suelto(120, 27)]),
            ("mover sin apretar no selecciona", [10, 10, 240, 34], false, false, "una medida de 25 mm", std::vec![Clic(30, 27), Suelto(30, 27), Mover(120, 27)]),
            ("texto largo: se corre", [10, 10, 160, 34], false, false, "un texto bastante largo que no entra", std::vec![Clic(150, 27), Tecla(codigo::FIN)]),
            ("Enter: «aceptar»", [10, 10, 240, 34], false, false, "", hola_y(&[Tecla(codigo::ENTER)])),
            ("clic afuera: sin foco", [10, 10, 240, 34], false, false, "", hola_y(&[Clic(300, 120)])),
            ("contraseña", [10, 10, 240, 34], true, false, "", hola_y(&[Mayus(codigo::IZQUIERDA)])),
            ("varios renglones", [10, 10, 240, 100], false, true, "", hola_y(&[Tecla(codigo::ENTER), Tecla(35), Tecla(24), Tecla(codigo::ARRIBA)])),
            ("varios renglones que se envuelven", [10, 10, 160, 60], false, true, "las palabras que no entran bajan al renglon siguiente", std::vec![Clic(40, 30), Tecla(codigo::ABAJO), Tecla(codigo::ABAJO)]),
        ];
        for p in [Paleta::oscura(), Paleta::clara()] {
            for (nombre, l, pass, multi, inicial, pasos) in &casos {
                let mut r: Relaciones<1, 0> = Relaciones::nueva();
                r.agregar(widget::CAMPO, "Nombre de la pieza", Lugar::En([q(l[0] as i64), q(l[1] as i64), q(l[2] as i64), q(l[3] as i64)]), "cambio").unwrap();
                r.al(rustgraph_catalogo::aviso::ACEPTAR, "aceptar").unwrap();
                let app = Aplicacion { funciones: &["cambio", "aceptar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ancho as i64), q(alto as i64)] };
                let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                let rect = Rect::new(l[0], l[1], l[2] as u32, l[3] as u32);
                let mut v = Campo::nuevo();
                assert!(v.poner_contrasena(*pass) || !*pass);
                assert!(v.poner_multilinea(*multi) || !*multi);
                v.con_texto(inicial).unwrap();
                v.ajustar(rect); // como si ya se hubiera dibujado una vez
                d.poner_campo(0, &v).unwrap();
                let (mut ahora, mut apretado, mut puntero) = (0u64, false, (0i64, 0i64));
                for &paso in pasos.iter() {
                    let (cambio_antes, tocado_antes) = (v.texto().len(), false);
                    let _ = cambio_antes;
                    let mut tocado_viejo = tocado_antes;
                    let texto_antes = std::string::String::from(v.texto());
                    // El de siempre, a mano.
                    let entrada = match paso {
                        Clic(x, y) => {
                            let pt = Point2D::new(x, y);
                            let _ = v.poner_foco(rect.contains(pt));
                            if rect.contains(pt) {
                                v.clic(pt, rect);
                                apretado = true;
                            }
                            puntero = (x as i64, y as i64);
                            Entrada::en(x as i64, y as i64, Suceso::Clic)
                        }
                        Mover(x, y) => {
                            if apretado {
                                v.arrastrar_a(Point2D::new(x, y), rect);
                            }
                            puntero = (x as i64, y as i64);
                            Entrada::en(x as i64, y as i64, Suceso::Movio)
                        }
                        Suelto(x, y) => {
                            apretado = false;
                            Entrada::en(x as i64, y as i64, Suceso::Suelto)
                        }
                        Tecla(k) | Mayus(k) => {
                            let mayus = matches!(paso, Mayus(_));
                            if v.tiene_foco() {
                                if k == codigo::ENTER && !v.es_multilinea() {
                                    tocado_viejo = true;
                                } else {
                                    v.procesar_tecla(k, mayus);
                                }
                            }
                            Entrada::en(puntero.0, puntero.1, Suceso::Tecla(k)).con_mayus(mayus)
                        }
                        Momento(ns) => {
                            ahora = ns;
                            Entrada::en(puntero.0, puntero.1, Suceso::Nada)
                        }
                    };
                    v.ajustar(rect);
                    let s = d.vuelta(&entrada.en_momento(ahora), 0);
                    let t = d.tensor(0).unwrap();
                    let av = t.bits(c0::AVISO);
                    assert_eq!(av & (1 << rustgraph_catalogo::aviso::CAMBIADO) != 0, v.texto() != texto_antes, "{nombre}: «cambiado»");
                    assert_eq!(av & (1 << rustgraph_catalogo::aviso::ACEPTAR) != 0, tocado_viejo, "{nombre}: «aceptar»");
                    let esperadas: std::vec::Vec<u16> = [(v.texto() != texto_antes).then_some(0), tocado_viejo.then_some(1)].into_iter().flatten().collect();
                    assert_eq!(s.funciones(), &esperadas[..], "{nombre}");
                    assert_eq!(d.campo(0).unwrap().partes(), v.partes(), "{nombre}: lo guardado");
                }
                let pintar = |f: &dyn Fn(&Surface)| {
                    let mut px = std::vec![0u32; (ancho * alto) as usize];
                    // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
                    let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
                    s.fill_rect(Rect::new(0, 0, ancho, alto), p.fondo);
                    f(&s);
                    px
                };
                let a = pintar(&|s| dibujar_todos(s, &p, &d, &[]));
                let v = core::cell::RefCell::new(v);
                let b = pintar(&|s| v.borrow_mut().dibujar(s, &p, rect, ahora, "Nombre de la pieza"));
                assert!(a == b, "{nombre}");
            }
        }
        // Lo que no entra, lo que no va y lo que no es un campo.
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::CAMPO, "Clave", Lugar::En([q(0), q(0), q(200), q(34)]), "").unwrap();
        r.agregar(widget::ETIQUETA, "x", Lugar::En([q(0), q(40), q(50), q(20)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(300), q(100)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        let mut b = [0u8; 256];
        let err = d.poner_texto(0, &"x".repeat(300)).unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("el texto de «Clave» ocupa 300 y entran 256"));
        let err = d.poner_texto(0, "ma\tñana").unwrap_err();
        assert!(err.escribir(&mut b).unwrap().starts_with("el campo «Clave» no lleva letras de control"));
        d.poner_texto(0, "mañana").unwrap();
        assert_eq!(d.campo(0).unwrap().texto(), "mañana", "con eñe entra");
        assert!(d.poner_texto(1, "x").is_err() && d.campo(1).is_none());
        d.poner_texto(0, "pieza.nc").unwrap();
        assert_eq!(d.campo(0).unwrap().texto(), "pieza.nc");
    }

    /// Un menú contextual que no entra en su zona lo dice al cargar.
    #[test]
    fn el_contextual_que_no_entra_lo_dice() {
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 4> = Relaciones::nueva();
        r.agregar(widget::CONTEXTUAL, "Editor", Lugar::En([q(0), q(0), q(400), q(60)]), "").unwrap();
        for o in ["Uno", "Dos", "Tres"] {
            r.opcion(Opcion::nueva(o, "x")).unwrap();
        }
        let app = Aplicacion { funciones: &["x"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let err = Director::cargar(&r, &app, [TensorWidget::nuevo()]).err().expect("no entra");
        let mut b = [0u8; 256];
        let m = err.escribir(&mut b).unwrap();
        assert!(m.starts_with("la lista de «Editor» tiene 3 opciones y entran 2"), "{m}");
    }

    /// La desplegable se abre con el clic, elige con el clic en la lista (y su valor cambia y
    /// avisa) o con las flechas; Esc y el clic afuera la cierran. El menú lleva cada opción a
    /// su función. El renglón bajo el puntero se resalta.
    #[test]
    fn la_desplegable_con_opciones_de_la_app_se_corre() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        extern crate std;
        let q = Q64::de_entero;
        // Sin opciones en la tabla: las da la app (cuántas, con poner_cuantos; los textos, al
        // dibujar). Son más de las que entran hasta el pie: la lista mide las que entran y se corre.
        let mut r: Relaciones<1, 0> = Relaciones::nueva();
        r.agregar(widget::DESPLEGABLE, "Capa", Lugar::En([q(0), q(0), q(150), q(30)]), "capa").unwrap();
        let app = Aplicacion { funciones: &["capa"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(d.opciones_de_la_app(0));
        d.poner_cuantos(0, 40, Some(30)).unwrap();
        assert_eq!(d.valor(0), Some(q(30)), "la elegida es el valor");
        let t = d.tensor(0).unwrap();
        let [_, y, _, alto] = t.rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        let entran = (alto - 2 * medida::MARGEN) / medida::ALTO_OPCION;
        assert!(entran > 3 && entran < 40 && y + alto <= 300, "mide las que entran hasta el pie: {entran}");
        let abierta = |d: &Director<[TensorWidget; 1], 1, 0>| d.tensor(0).unwrap().bits(c0::ESTADO) & estado::ABIERTO != 0;
        let desde = |d: &Director<[TensorWidget; 1], 1, 0>| d.tensor(0).unwrap().entero_cn(cn::DESDE);
        // Al abrirse, la elegida queda a la vista (abajo de todo).
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        assert!(abierta(&d));
        assert_eq!(desde(&d), 31 - entran);
        // La rueda corre de a tres, sin pasarse.
        let (xl, yl) = (20, y + medida::MARGEN + 5);
        let s = d.vuelta(&Entrada::en(xl, yl, Suceso::Rueda(1)), 0);
        assert!(s.tomado);
        assert_eq!(desde(&d), 28 - entran);
        for _ in 0..20 {
            d.vuelta(&Entrada::en(xl, yl, Suceso::Rueda(-1)), 0);
        }
        assert_eq!(desde(&d), 40 - entran, "la última queda abajo de todo");
        // Un clic en el primer renglón que se ve elige ese (el de la corrida).
        let s = d.vuelta(&Entrada::en(xl, yl, Suceso::Clic), 0);
        assert_eq!((s.funciones(), d.valor(0), abierta(&d)), (&[0u16][..], Some(q(40 - entran)), false));
        // La app pone otra y las flechas siguen desde ahí.
        assert!(d.poner_valor(0, q(5)));
        assert!(d.enfocar(0));
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 0);
        assert_eq!(d.valor(0), Some(q(6)));
        // Menos opciones: la lista se achica y la elegida no pasa de la última.
        d.poner_cuantos(0, 3, Some(9)).unwrap();
        assert_eq!((d.valor(0), desde(&d)), (Some(q(2)), 0));
        let alto3 = d.tensor(0).unwrap().leer(Dir::nueva(capa::CONTENIDO, cn::ZONA_ALTO)).piso();
        assert_eq!(alto3, 3 * medida::ALTO_OPCION + 2 * medida::MARGEN);
        assert!(d.poner_cuantos(0, 200, None).is_err(), "más de 128 no se pueden");
        // Los textos son de la app; se dibujan la cabeza y la lista abierta (en los dos temas).
        struct Capas;
        impl Renglones for Capas {
            fn texto(&self, _e: u8, k: usize) -> &str {
                ["Marco", "Agujeros", "Grabado"][k.min(2)]
            }
        }
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        assert!(abierta(&d));
        let (w, h) = (400u32, 300u32);
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let sf = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        for pa in [Paleta::oscura(), Paleta::clara()] {
            sf.clear(Rgb::new(0, 0, 0));
            dibujar_widgets_con(&sf, &pa, &d, &[], &Capas);
            dibujar_listas_con(&sf, &pa, &d, &[], &Capas);
            assert!(px.iter().any(|&c| c != 0));
        }
        // Una desplegable con opciones en la tabla no las toma de la app.
        let mut r: Relaciones<1, 2> = Relaciones::nueva();
        r.agregar(widget::DESPLEGABLE, "M", Lugar::En([q(0), q(0), q(150), q(30)]), "").unwrap();
        r.opcion(Opcion::nueva("Pino", "")).unwrap();
        r.opcion(Opcion::nueva("Roble", "")).unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        assert!(!d.opciones_de_la_app(0) && d.poner_cuantos(0, 5, None).is_err());
    }

    #[test]
    fn la_lista_abierta_recibe_el_clic_antes_que_lo_de_abajo() {
        // La lista de la desplegable abierta tapa un botón declarado después: el clic es de la
        // lista (va encima de todo), no del botón.
        use rustgraph_logica::Suceso;
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 3> = Relaciones::nueva();
        r.agregar(widget::DESPLEGABLE, "Madera", Lugar::En([q(0), q(0), q(150), q(30)]), "madera").unwrap();
        for o in ["Pino", "Roble", "Cedro"] {
            r.opcion(Opcion::nueva(o, "")).unwrap();
        }
        r.agregar(widget::BOTON, "Borrar", Lugar::En([q(0), q(40), q(150), q(100)]), "borrar").unwrap();
        let app = Aplicacion { funciones: &["madera", "borrar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        let [x, y, _, _] = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        let (x, y) = (x + 20, y + medida::MARGEN + medida::ALTO_OPCION + 10);
        assert!(y > 40 && y < 140, "el renglón «Roble» está sobre el botón");
        d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
        d.vuelta(&Entrada::en(x, y, Suceso::Suelto), 0);
        assert_eq!((s.funciones(), d.valor(0)), (&[0u16][..], Some(q(1))), "eligió «Roble» y no tocó «Borrar»");
        // Cerrada, el mismo clic es del botón.
        d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(x, y, Suceso::Suelto), 0);
        assert_eq!(s.funciones(), &[1]);
    }

    #[test]
    fn la_desplegable_y_el_menu_eligen() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let mut r: Relaciones<2, 6> = Relaciones::nueva();
        r.agregar(widget::DESPLEGABLE, "Material", Lugar::En([q(0), q(0), q(150), q(30)]), "material").unwrap();
        r.opcion(Opcion::nueva("Pino", "")).unwrap();
        r.opcion(Opcion::nueva("Roble", "")).unwrap();
        r.opcion(Opcion::nueva("Cedro", "")).unwrap();
        r.agregar(widget::MENU, "Archivo", Lugar::En([q(200), q(0), q(100), q(30)]), "").unwrap();
        r.opcion(Opcion::nueva("Abrir", "abrir")).unwrap();
        r.opcion(Opcion::nueva("Guardar", "guardar")).unwrap();
        let app = Aplicacion { funciones: &["material", "abrir", "guardar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(300)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo(), TensorWidget::nuevo()]).unwrap();
        let abierta = |d: &Director<[TensorWidget; 2], 2, 6>, e: u8| d.tensor(e).unwrap().bits(c0::ESTADO) & estado::ABIERTO != 0;
        // El renglón k de la lista de e: su centro.
        let renglon = |d: &Director<[TensorWidget; 2], 2, 6>, e: u8, k: i64| {
            let [x, y, _, _] = d.tensor(e).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
            (x + 20, y + medida::MARGEN + k * medida::ALTO_OPCION + 15)
        };
        assert_eq!(d.valor(0), Some(q(0)));
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        assert!(s.tomado && abierta(&d, 0));
        let (x, y) = renglon(&d, 0, 2);
        d.vuelta(&Entrada::en(x, y, Suceso::Movio), 0);
        assert_eq!(d.tensor(0).unwrap().entero(c0::MARCADO), 2);
        assert!(d.tensor(0).unwrap().rect(Dir::nueva(capa::RESALTADO, cn::ZONA_X))[2] > Q64::CERO, "el resaltado sobre «Cedro»");
        let s = d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
        assert_eq!((s.funciones(), d.valor(0), abierta(&d, 0)), (&[0u16][..], Some(q(2)), false), "elige «Cedro», avisa y cierra");
        // Elegir la misma no avisa; Esc y el clic afuera cierran.
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
        assert!(s.funciones().is_empty() && !abierta(&d, 0));
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(10, 10, Suceso::Tecla(codigo::ESC)), 0);
        assert!(s.tomado && !abierta(&d, 0));
        d.vuelta(&Entrada::en(10, 10, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(390, 290, Suceso::Clic), 0);
        assert!(!s.tomado && !abierta(&d, 0), "el clic afuera cierra y sigue para los demás");
        // Las flechas con el foco.
        assert!(d.enfocar(0));
        let s = d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ARRIBA)), 0);
        assert_eq!((s.funciones(), d.valor(0)), (&[0u16][..], Some(q(1))));
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 0);
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ABAJO)), 0);
        assert_eq!(d.valor(0), Some(q(2)), "no pasa de la última");
        let s = d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ENTER)), 0);
        assert!(s.tomado && abierta(&d, 0), "Enter con el foco la abre");
        d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::ENTER)), 0);
        // El menú: cada opción a su función; no tiene valor.
        d.vuelta(&Entrada::en(210, 10, Suceso::Clic), 0);
        let (x, y) = renglon(&d, 1, 1);
        let s = d.vuelta(&Entrada::en(x, y, Suceso::Clic), 0);
        assert_eq!(s.funciones(), &[2], "«Guardar» corre guardar");
        assert!(!abierta(&d, 1) && d.valor(1).is_none());
    }

    #[test]
    fn la_lista_que_no_entra_lo_dice() {
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 20> = Relaciones::nueva();
        r.agregar(widget::DESPLEGABLE, "Material", Lugar::En([q(0), q(200), q(150), q(30)]), "").unwrap();
        for _ in 0..10 {
            r.opcion(Opcion::nueva("Madera", "")).unwrap();
        }
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(400)] };
        let Err(err) = Director::cargar(&r, &app, [TensorWidget::nuevo()]) else { panic!("no entra") };
        let mut b = [0u8; 256];
        // Desde 234 hasta 400, menos los márgenes, de a 30: entran 5.
        assert_eq!(err.escribir(&mut b), Ok("la lista de «Material» tiene 10 opciones y entran 5 hasta el pie de la pantalla; subila o sacá 5"));
    }

    /// Pinta con `f` sobre un fondo de `w` × `h`.
    fn pintar_con(p: &Paleta, w: u32, h: u32, f: &dyn Fn(&Surface)) -> std::vec::Vec<u32> {
        let mut px = std::vec![0u32; (w * h) as usize];
        // SAFETY: el buffer mide w × h y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, w, h), p.fondo);
        f(&s);
        px
    }

    /// El panel, la ventana, la grilla y el desplazable, con lo de adentro acomodado por el
    /// director, se ven como se anotó (cuando daban los mismos píxeles que los de antes con lo
    /// suyo acomodado por ellos), con los dos temas.
    #[test]
    fn los_contenedores_se_ven_con_lo_de_adentro() {
        let mut huellas = Huellas::nuevas("los_contenedores_se_ven_con_lo_de_adentro");
        let q = Q64::de_entero;
        let (w, h) = (420u32, 360u32);
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(w as i64), q(h as i64)] };
        let dentro = |de| Lugar::Dentro { de, ancho: Q64::CERO, alto: Q64::CERO };
        for p in [Paleta::oscura(), Paleta::clara()] {
            // El panel y la ventana, con un botón, una etiqueta, una casilla y un deslizador.
            for ventana in [false, true] {
                let mut r: Relaciones<5, 0> = Relaciones::nueva();
                let lugar = [q(20), q(20), q(360), q(300)];
                if ventana {
                    r.agregar(widget::VENTANA, "Ajustes", Lugar::En(lugar), "").unwrap();
                } else {
                    r.agregar(widget::PANEL, "", Lugar::En(lugar), "").unwrap();
                }
                r.agregar(widget::BOTON, "Aplicar", dentro(0), "").unwrap();
                r.agregar(widget::ETIQUETA, "Medidas en mm", dentro(0), "").unwrap();
                r.agregar(widget::CASILLA, "Rejilla", dentro(0), "").unwrap();
                r.agregar(widget::DESLIZADOR, "Paso", Lugar::Dentro { de: 0, ancho: q(260), alto: Q64::CERO }, "").unwrap();
                let d = Director::cargar(&r, &app, core::array::from_fn::<_, 5, _>(|_| TensorWidget::nuevo())).unwrap();
                huellas.imagen(&pintar_con(&p, w, h, &|s| dibujar_todos(s, &p, &d, &[])));
            }
            // La grilla de 2 × 2 con un botón, una casilla y un deslizador.
            let mut r: Relaciones<4, 0> = Relaciones::nueva();
            r.agregar(widget::GRILLA, "", Lugar::En([q(10), q(10), q(400), q(160)]), "").unwrap();
            r.celdas(2, 2).unwrap();
            r.agregar(widget::BOTON, "Uno", Lugar::Celda { de: 0, fila: 0, columna: 0 }, "").unwrap();
            r.agregar(widget::CASILLA, "Dos", Lugar::Celda { de: 0, fila: 0, columna: 1 }, "").unwrap();
            r.agregar(widget::DESLIZADOR, "Tres", Lugar::Celda { de: 0, fila: 1, columna: 1 }, "").unwrap();
            let d = Director::cargar(&r, &app, core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
            huellas.imagen(&pintar_con(&p, w, h, &|s| dibujar_todos(s, &p, &d, &[])));
            // El desplazable: sin nada que correr, arriba, en el medio y al fondo.
            for (recorrido, valor) in [(0, 0), (500, 0), (500, 260), (500, 500), (5000, 77)] {
                let mut r: Relaciones<1, 0> = Relaciones::nueva();
                r.agregar(widget::DESPLAZABLE, "", Lugar::En([q(30), q(20), q(200), q(300)]), "").unwrap();
                r.rango(q(0), q(recorrido)).unwrap();
                r.valor(q(valor)).unwrap();
                let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
                huellas.imagen(&pintar_con(&p, w, h, &|s| dibujar(s, &p, &d, 0, &[])));
            }
        }
        huellas.comprobar(HUELLAS_LOS_CONTENEDORES_SE_VEN_CON_LO_DE_ADENTRO);
    }

    /// Lo de adentro que no entra lo dice; el botón de cerrar de la ventana lleva a su función;
    /// la ventana toma el clic que le cae encima y lo de adentro lo ve primero; el desplazable
    /// se corre con las flechas.
    #[test]
    fn los_contenedores_acomodan_toman_y_avisan() {
        use rustgraph_logica::Suceso;
        use rustgraph_teclado::codigo;
        let q = Q64::de_entero;
        let app = Aplicacion { funciones: &["cerrar", "aplicar", "corrido"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(600), q(600)] };
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::VENTANA, "Ajustes", Lugar::En([q(0), q(0), q(300), q(200)]), "cerrar").unwrap();
        r.agregar(widget::BOTON, "Aplicar", Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO }, "aplicar").unwrap();
        r.agregar(widget::DESPLAZABLE, "", Lugar::En([q(320), q(0), q(200), q(200)]), "corrido").unwrap();
        r.rango(q(0), q(30)).unwrap();
        let mut d = Director::cargar(&r, &app, core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
        assert_eq!(d.tensor(1).unwrap().rect(Dir::c0(c0::LUGAR_X)), [q(10), q(56), q(100), q(40)], "debajo de la cabecera, con el relleno");
        // El botón de cerrar.
        let [x, y, _, _] = d.tensor(0).unwrap().rect(Dir::nueva(capa::CONTENIDO, cn::ZONA_X)).map(|v| v.piso());
        let s = d.vuelta(&Entrada::en(x + 5, y + 5, Suceso::Clic), 0);
        assert!(s.tomado && s.funciones() == [0], "el clic en cerrar corre «cerrar»");
        // Un clic en el cuerpo: la ventana lo toma (lo de abajo no lo ve) y no corre nada.
        let s = d.vuelta(&Entrada::en(200, 150, Suceso::Clic), 0);
        assert!(s.tomado && s.funciones().is_empty());
        // El botón de adentro lo ve primero.
        d.vuelta(&Entrada::en(50, 70, Suceso::Clic), 0);
        let s = d.vuelta(&Entrada::en(50, 70, Suceso::Suelto), 0);
        assert_eq!(s.funciones(), &[1]);
        // El desplazable con las flechas, de a 20 y sin pasarse.
        d.vuelta(&Entrada::en(400, 100, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(400, 100, Suceso::Tecla(codigo::ABAJO)), 0);
        assert!(s.tomado && s.funciones() == [2] && d.valor(2) == Some(q(20)));
        d.vuelta(&Entrada::en(400, 100, Suceso::Tecla(codigo::ABAJO)), 0);
        assert_eq!(d.valor(2), Some(q(30)));
        d.vuelta(&Entrada::en(590, 590, Suceso::Movio), 0);
        let s = d.vuelta(&Entrada::en(590, 590, Suceso::Tecla(codigo::ARRIBA)), 0);
        assert!(!s.tomado && d.valor(2) == Some(q(30)), "sin el puntero encima, la flecha es de la app");
        // Lo que no entra adentro lo dice.
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        r.agregar(widget::PANEL, "", Lugar::En([q(0), q(0), q(200), q(100)]), "").unwrap();
        r.agregar(widget::BOTON, "Uno", Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO }, "").unwrap();
        r.agregar(widget::BOTON, "Dos", Lugar::Dentro { de: 0, ancho: Q64::CERO, alto: Q64::CERO }, "").unwrap();
        let Err(err) = Director::cargar(&r, &app, core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())) else { panic!("no entra") };
        let mut b = [0u8; 256];
        // El segundo empieza en 10 + 50 = 60 y termina en 100, más el relleno: 110.
        assert_eq!(err.escribir(&mut b), Ok("«Dos» no entra adentro de su contenedor: se pasa 10 píxeles; agrandá el contenedor o achicá lo de adentro"));
    }

    fn pintar_fondo(p: &Paleta) -> u32 {
        let mut px = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s.fill_rect(Rect::new(0, 0, 1, 1), p.vista);
        px[0]
    }

    // Las huellas anotadas (ver `Huellas`).
    const HUELLAS_EL_BOTON: &[u64] = &[
        0xfdfc5778c86d4392, 0x8c32ee584f408094, 0x7f655132ea1a0fad, 0xa2a115a6a587adba, 0x95478d14bfa9eb0c,
        0xd932ac4e82556bc8, 0x8158be10486fbc2f, 0x5f787439dcabd966, 0x9e980226b3b7fcc8, 0x7a9372fedb2a3d07,
        0xceacfebefa0040d7, 0x9d7c8de745f1479a, 0x44b06e8106fac42d, 0xc9b5518dea1e4957, 0xf161705511cf5be2,
        0x5e88e41eb8f97bca, 0x8c32ee584f408094, 0x7f655132ea1a0fad, 0x95478d14bfa9eb0c, 0x8a2a3d709b0373cc,
        0x794d48d4d4ccbeb5, 0x2bbcf2b63e209730, 0x7e2740bdd3744c9c, 0xa5a95b73622ad355, 0x856744d25e1c11df,
        0xa1f0460ba35cff56, 0x77b7d663beb2fd35, 0x6232c5cfdb97524f, 0x4d0c78c7f974d646, 0xc1915ca7974f3eda,
        0x56f565320bbbb414, 0x0f10fc737c0ff9e5, 0x86766a8f04891c22, 0xbaf9e812e43462cc, 0xbb3bbea977f68e1e,
        0x794d48d4d4ccbeb5, 0x2bbcf2b63e209730, 0xa5a95b73622ad355,
    ];

    const HUELLAS_EL_CONTEXTUAL_SE_VE_DONDE_SE_ABRE: &[u64] = &[
        0xb47a4823bb432a46, 0x71b555684bd06388, 0x344a0bf6899db020, 0xd779a30ebf29eb33, 0x62bd826dcdd2d44a,
        0x15aaca23f9c6132c, 0x62bd826dcdd2d44a, 0x9e62c48c8bec73b7, 0xb8ff155e9c46a8d6, 0x039cfc0f8c9d4600,
        0xa4197b20bf5ae72c, 0x37a9a8ba38f14c37, 0x5492ca1724abec7a, 0x148c33015d51b8ec, 0x5492ca1724abec7a,
        0x5df7f6be6f623e7b, 0x497211e79955edc2, 0x707a6644674a2828, 0xbd15167ae254f7dc, 0x644e419b3e1cfbc3,
        0x9172a608327de146, 0x909452276250780c, 0x9172a608327de146, 0xda880b01cec19617, 0x91059b6ddc56e496,
        0x9096d0505f191d80, 0x2b8c25e21defda2c, 0x80a280ada15cd377, 0x76915c3d958ec0fa, 0x79d74e704c46a72c,
        0x76915c3d958ec0fa, 0x8b99cb7c7a3ca67b, 0x2c11e48c9f676618, 0xc5eaa2011db0e908, 0xf23c1a54c9155a20,
        0x219aa094c3d91cf2, 0xe9927d8f0b98f01c, 0xe059b1ff957f55ac, 0xe9927d8f0b98f01c, 0x4c69ea0f6f8de046,
        0x1386cbee57e8b8a0, 0x6beaec1dced32ba0, 0xd9f1b6582b63ed18, 0x40e6bd6ecdf94a16, 0xbdda88019dea258c,
        0x163ea83114d4988c, 0xbdda88019dea258c, 0x3ec76c6b9506bff2, 0xf15b5bdacf286c04, 0x46b54508e30cc780,
        0xd36b9cd2624e2204, 0xec147e2564ed0576, 0xdc6a67cd4458f374, 0x1572382a788bab88, 0xdc6a67cd4458f374,
        0x65fb1b5b21382b46, 0x047718c187f3eda0, 0xa6190f970c53b9a0, 0xbf55af4f1c176318, 0x278bf972f2ae6e16,
        0xa5a2bf1e0ca91e8c, 0x4744b5f39108ea8c, 0xa5a2bf1e0ca91e8c, 0xb2efa921e7ff19f2,
    ];

    const HUELLAS_EL_ARBOL_PIDE_Y_SE_VE_PASO_A_PASO: &[u64] = &[
        0x7e683c4b066cd7f4, 0x669b18c6d2d9c95b, 0xa1adb1fb212a966c, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f,
        0x669b18c6d2d9c95b, 0x54777c6ee126b857, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x23b0421a931b6aba,
        0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0xa4e355cb2a3a20b5,
        0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x4c140674eda35c83, 0x669b18c6d2d9c95b, 0x2d2bfdb5bf485db1,
        0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x2d2bfdb5bf485db1,
        0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x61d3ef3930ddf2f9, 0x59314e392bfbd26a,
        0x515a393927c65323, 0x507763e988051364, 0x4881783922b66cc4, 0x20cb3974d520d488, 0xd6c36a06de54294a,
        0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x61d3ef3930ddf2f9, 0x6b2714393655df80,
        0x7bc030e9a0879b5f, 0x23b0421a931b6aba, 0x3fd0f3391dc83e6d, 0x669b18c6d2d9c95b, 0x3ffe2de97eee4d0e,
        0x0abbbc4ebbe2d797, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x61d3ef3930ddf2f9,
        0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0x23b0421a931b6aba, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b,
        0x477a8a374103c08f, 0x7c1cebb152f23b38, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x477a8a374103c08f,
        0x73c9c5393b381b3f, 0xf9623dc438157a7c, 0x669b18c6d2d9c95b, 0x7e683c4b066cd7f4, 0x6b2714393655df80,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x6d3010539c281ce6, 0x669b18c6d2d9c95b,
        0x669b18c6d2d9c95b, 0xac2df1acde032f0f, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0xdf9661e303abf043, 0x669b18c6d2d9c95b, 0x2ab72d81a200e4c3, 0xb8143f2ea757ff0d, 0x2ddb1d39136e1627,
        0x669b18c6d2d9c95b, 0x2e3413012099c190, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0xdbb15eae02cbef7c,
        0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x31106dbbad1b81ee, 0xd3561d58c411f181, 0x73c9c5393b381b3f,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0xf291b089e52455b4, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b,
        0x501e61aff7d68795, 0x2d2bfdb5bf485db1, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x2d2bfdb5bf485db1, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0xa4e355cb2a3a20b5, 0x4c140674eda35c83,
        0x669b18c6d2d9c95b, 0x2d2bfdb5bf485db1, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f,
        0x669b18c6d2d9c95b, 0x23b0421a931b6aba, 0x1a63e64f317149a5, 0x669b18c6d2d9c95b, 0x3a964f367d5c5557,
        0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0x07f9e3d08c5436f9, 0x6b2714393655df80,
        0x669b18c6d2d9c95b, 0xa1e158cc45137e18, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f,
        0x669b18c6d2d9c95b, 0xd119aa6e6f59a07a, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x4c140674eda35c83,
        0x669b18c6d2d9c95b, 0x2adf3b34809053b0, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x2ddb1d39136e1627,
        0x669b18c6d2d9c95b, 0x2adf3b34809053b0, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f,
        0x61d3ef3930ddf2f9, 0x59314e392bfbd26a, 0x515a393927c65323, 0x507763e988051364, 0x4881783922b66cc4,
        0x20cb3974d520d488, 0x9146e6f8fa60c4be, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f,
        0x61d3ef3930ddf2f9, 0x6b2714393655df80, 0x7bc030e9a0879b5f, 0xa1e158cc45137e18, 0x3fd0f3391dc83e6d,
        0x669b18c6d2d9c95b, 0x3ffe2de97eee4d0e, 0x8c9d7d5b891e7360, 0x6b2714393655df80, 0x669b18c6d2d9c95b,
        0x7bc030e9a0879b5f, 0x61d3ef3930ddf2f9, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0xa1e158cc45137e18,
        0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x477a8a374103c08f, 0xc4fd0189ee6ddfcd, 0x73c9c5393b381b3f,
        0x669b18c6d2d9c95b, 0x477a8a374103c08f, 0x73c9c5393b381b3f, 0xe161c803bc133abc, 0x669b18c6d2d9c95b,
        0x1a63e64f317149a5, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x0b2416eb9f51e038, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x7a19c465ca306907, 0x669b18c6d2d9c95b,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x75415da540e88720, 0x669b18c6d2d9c95b, 0x2ab72d81a200e4c3,
        0xa7798a537ae3fe46, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x11811409eb99cae2, 0x2ddb1d39136e1627,
        0x669b18c6d2d9c95b, 0xac2c38716d3b6d2a, 0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x31106dbbad1b81ee,
        0x7c5bc5dfa5224e8b, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x0c1404c2a6a9d9de,
        0x2ddb1d39136e1627, 0x669b18c6d2d9c95b, 0x501e61aff7d68795, 0x2adf3b34809053b0, 0x2ddb1d39136e1627,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x2adf3b34809053b0, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b,
        0xd119aa6e6f59a07a, 0x4c140674eda35c83, 0x669b18c6d2d9c95b, 0x2adf3b34809053b0, 0x7bc030e9a0879b5f,
        0x669b18c6d2d9c95b, 0x7bc030e9a0879b5f, 0x669b18c6d2d9c95b, 0xa1e158cc45137e18,
    ];

    const HUELLAS_EL_DIALOGO_CONTESTA_Y_SE_VE_PASO_A_PASO: &[u64] = &[
        0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0x774a14eede739de8,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0x89afeba6c4b5493b, 0x6d6d7abcd26defa5,
        0x88a9341f04701d6d, 0x6d6d7abcd26defa5, 0xb5b7ce1c719ab9e8, 0x89afeba6c4b5493b, 0x6d6d7abcd26defa5,
        0x88a9341f04701d6d, 0x6d6d7abcd26defa5, 0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xb5b7ce1c719ab9e8, 0xdbb979ec89356130, 0xe9350b7f35df3512,
        0xb5b7ce1c719ab9e8, 0x54f7a969ca44cf8b, 0xb5b7ce1c719ab9e8, 0x4f13bb4642f408ba, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0xe9350b7f35df3512, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xefb4519a86de161d,
        0xb5b7ce1c719ab9e8, 0xefb4519a86de161d, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0xb25de4035224ca50, 0xb5b7ce1c719ab9e8, 0x4db366964ee57258, 0x6d6d7abcd26defa5, 0x88a9341f04701d6d,
        0x6d6d7abcd26defa5, 0xb5b7ce1c719ab9e8, 0x2bfea057fd547fbd, 0x6d6d7abcd26defa5, 0x88a9341f04701d6d,
        0x6d6d7abcd26defa5, 0xb5b7ce1c719ab9e8, 0xe9350b7f35df3512, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0xe9350b7f35df3512, 0xb5b7ce1c719ab9e8, 0xe9350b7f35df3512, 0x5c8835e9b4ca1808, 0xb5b7ce1c719ab9e8,
        0xf617fc4b0c72dce5, 0xb5b7ce1c719ab9e8, 0x6543540ca301f330, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0x5c8835e9b4ca1808, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x5c8835e9b4ca1808, 0xb5b7ce1c719ab9e8,
        0x5142da9548337472, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x5c8835e9b4ca1808,
        0xb5b7ce1c719ab9e8, 0x4db366964ee57258, 0x6d6d7abcd26defa5, 0x88a9341f04701d6d, 0x6d6d7abcd26defa5,
        0xb5b7ce1c719ab9e8, 0x4db366964ee57258, 0x6d6d7abcd26defa5, 0x88a9341f04701d6d, 0x6d6d7abcd26defa5,
        0xb5b7ce1c719ab9e8, 0x5c8835e9b4ca1808, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x5c8835e9b4ca1808,
        0xb5b7ce1c719ab9e8, 0x5c8835e9b4ca1808, 0x1c258cc569a50811, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811,
        0xb5b7ce1c719ab9e8, 0x5a21895d296a5731, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811, 0xb5b7ce1c719ab9e8,
        0x89afeba6c4b5493b, 0x076717e4d70fbd25, 0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8,
        0x89afeba6c4b5493b, 0x076717e4d70fbd25, 0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8,
        0x1c258cc569a50811, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x1c258cc569a50811, 0xb5b7ce1c719ab9e8,
        0x1c258cc569a50811, 0xbf281b804c5e3c27, 0xb5b7ce1c719ab9e8, 0xaf4f933dc410d698, 0xb5b7ce1c719ab9e8,
        0xdb3ccb77b348725f, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xbf281b804c5e3c27, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0xf3873f76b532ade6, 0xb5b7ce1c719ab9e8, 0xf3873f76b532ade6, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xaf448980f398ca38, 0xb5b7ce1c719ab9e8, 0x4db366964ee57258,
        0x076717e4d70fbd25, 0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8, 0x2bfea057fd547fbd,
        0x076717e4d70fbd25, 0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8, 0xbf281b804c5e3c27,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0xbf281b804c5e3c27, 0xb5b7ce1c719ab9e8, 0xbf281b804c5e3c27,
        0x38159ca5d057928b, 0xb5b7ce1c719ab9e8, 0x973fdacd1c5dc179, 0xb5b7ce1c719ab9e8, 0xcdbd4c74f9a6d82b,
        0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8, 0x38159ca5d057928b, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0x38159ca5d057928b, 0xb5b7ce1c719ab9e8, 0xecb87165eecd0721, 0xb5b7ce1c719ab9e8, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0x38159ca5d057928b, 0xb5b7ce1c719ab9e8, 0x4db366964ee57258, 0x076717e4d70fbd25,
        0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8, 0x4db366964ee57258, 0x076717e4d70fbd25,
        0x88a9341f04701d6d, 0x076717e4d70fbd25, 0xb5b7ce1c719ab9e8, 0x38159ca5d057928b, 0xb5b7ce1c719ab9e8,
        0xb5b7ce1c719ab9e8, 0x38159ca5d057928b, 0xb5b7ce1c719ab9e8, 0x38159ca5d057928b,
    ];

    const HUELLAS_EL_DIVISOR_REPARTE_ARRASTRA_Y_SE_VE: &[u64] = &[
        0x73795594ab52e5c6, 0x1b2ca97eb6ac1b38, 0x300643f610cdb9f0, 0xe0e0d555be194063, 0x6531e270c99b1691,
        0xeea003d60a83bcf9, 0x64832fa28b62d44e, 0xfae9f52738fb7f95, 0xdfdae51708f6a962, 0xdfdae51708f6a962,
        0x2c03e9ecd3c328e5, 0xd21b41176a734ca5, 0x48997a658a51f61a, 0x5623c00d623b8a0c, 0x1b4a40315db3f35c,
        0xf6d3ac04bfe37aeb, 0xdc3ae2db975b4c6d, 0x6fa9ef3ce7da77e8, 0x4715b1c36aece369, 0xd13437ad8305d6cc,
        0x8853cd9b8f90fc79, 0x8853cd9b8f90fc79, 0xc7fc4a6967c38225, 0x3bebf7927f30ce55, 0x252e56f664f262a0,
        0xdfdae51708f6a962, 0x64832fa28b62d44e, 0x64832fa28b62d44e, 0x6531e270c99b1691, 0xeea003d60a83bcf9,
        0x64832fa28b62d44e, 0xfae9f52738fb7f95, 0xdfdae51708f6a962, 0xdfdae51708f6a962, 0x2c03e9ecd3c328e5,
        0xf01f326dd55b5ca5, 0x79fecd39636a49aa, 0x0bbe9714d44847fc, 0x79e6626e6c386b04, 0x79e6626e6c386b04,
        0x79e6626e6c386b04, 0x79e6626e6c386b04, 0x79e6626e6c386b04, 0xa2f506fdf36ac343, 0x0bbe9714d44847fc,
        0x0bbe9714d44847fc, 0xca055431035128e5, 0x04ece46d67807ea5, 0x4ce1f1ede0ad72b3, 0xf08f956c53a6afcd,
        0x6c398793b6e64f11, 0x18713522a1615042, 0xe2bf050bdb3f7454, 0x7daf1235879297e5, 0xb8cab03624ea3aec,
        0x0a9c8278ab76388b, 0xa60134d1d47b143a, 0xa60134d1d47b143a, 0x4998aa8f6b5ef265, 0x4fe6e8b463069e2d,
        0x73795594ab52e5c6, 0x1b2ca97eb6ac1b38, 0x300643f610cdb9f0, 0xe0e0d555be194063, 0x6531e270c99b1691,
        0xeea003d60a83bcf9, 0x64832fa28b62d44e, 0xfae9f52738fb7f95, 0xdfdae51708f6a962, 0xdfdae51708f6a962,
        0x13679286f4cf2e85, 0x40e5de35a2b705a5, 0x48997a658a51f61a, 0x5623c00d623b8a0c, 0x1b4a40315db3f35c,
        0xf6d3ac04bfe37aeb, 0xdc3ae2db975b4c6d, 0x6fa9ef3ce7da77e8, 0x4715b1c36aece369, 0xd13437ad8305d6cc,
        0x8853cd9b8f90fc79, 0x8853cd9b8f90fc79, 0xa24e70e5e60824a5, 0xecbe72c38fde4725, 0x252e56f664f262a0,
        0xdfdae51708f6a962, 0x64832fa28b62d44e, 0x64832fa28b62d44e, 0x6531e270c99b1691, 0xeea003d60a83bcf9,
        0x64832fa28b62d44e, 0xfae9f52738fb7f95, 0xdfdae51708f6a962, 0xdfdae51708f6a962, 0x13679286f4cf2e85,
        0x1524a6d18ee565a5, 0x79fecd39636a49aa, 0x0bbe9714d44847fc, 0x79e6626e6c386b04, 0x79e6626e6c386b04,
        0x79e6626e6c386b04, 0x79e6626e6c386b04, 0x79e6626e6c386b04, 0xa2f506fdf36ac343, 0x0bbe9714d44847fc,
        0x0bbe9714d44847fc, 0xcd204e284d000e85, 0x08e40a23805ae5a5, 0x4ce1f1ede0ad72b3, 0xf08f956c53a6afcd,
        0x6c398793b6e64f11, 0x18713522a1615042, 0xe2bf050bdb3f7454, 0x7daf1235879297e5, 0xb8cab03624ea3aec,
        0x0a9c8278ab76388b, 0xa60134d1d47b143a, 0xa60134d1d47b143a, 0xec8af18cba32f865, 0xe64f09cdb9902fa5,
    ];

    const HUELLAS_LA_BARRA_SE_VE_CERRADA_ABIERTA_Y_PASANDO: &[u64] = &[
        0x188b510e76811b6d, 0x4b448d65bb7f54f9, 0x0374154e7a3e5d7d, 0x2e9575be2874a870, 0x91d7caf2b4aafdc9,
        0xec7af41e55474cef, 0xdcbd73407990017b, 0xbd163501b67884a6, 0xec7af41e55474cef, 0x0c44f38018a0f494,
        0x4d6042e27d1097c3, 0x3c0007850a5bebc2, 0xde5d9df3fa4b3162, 0x5af515a64154549c, 0x38b2e508206f28c0,
        0xc397cdbea502dd37, 0xbce0737b3c575fdc, 0x38b2e508206f28c0,
    ];

    const HUELLAS_LA_DESPLEGABLE_Y_EL_MENU_SE_VEN_CERRADOS_Y_ABIERTOS: &[u64] = &[
        0x39eec6d67a4bc3eb, 0xe63f0933601fdec0, 0xe21b38532c8f6351, 0xb0ae23e8f9f7ca57, 0x73f0a8de2f2d8a18,
        0x219bd3df5160c983, 0x8eb2e31037ecb820, 0x3044bd3492d043ee, 0x6c942d3d204f93f9, 0x3044bd3492d043ee,
        0x1e57a606f8c47681, 0xbe6b9f4aec6b3995, 0x23c2eef62c8777d5, 0x097dc1ce496c8791, 0x93dd13599f9c02d1,
        0xb2343b883fe515b2, 0x4b0db32e2c5080bd, 0x4fb1262351b6ee1f, 0xa9c785a067b1ca1b, 0x4fb1262351b6ee1f,
    ];

    const HUELLAS_LA_ETIQUETA_LA_CASILLA_Y_EL_DESLIZADOR: &[u64] = &[
        0x3ec8eb00c9667fee, 0x776c961058ba698c, 0x5a35bf349244c5dc, 0x71d084724bb7d49e, 0x3921e4c79d76cade,
        0xa25d3511ef8823c4, 0xe52030de5466f396, 0x5935932ec0fbbd0c, 0xe1e0f8ffc82a001b, 0xa9807d2d129934a5,
        0xe1e0f8ffc82a001b, 0xda871eed637421e0, 0xe1e0f8ffc82a001b, 0x9134c9267790515f, 0xe1e0f8ffc82a001b,
        0xf24b8770596bebbe, 0xe1e0f8ffc82a001b, 0x2ab46d75a2e7dc58, 0x1b7e122f9f32df95, 0x549b361ae5aa2c95,
        0x1008bad7c3cb1e26, 0x6dfe8cdf7ef7c627, 0x936ddbc0f8c4b5e5, 0x2ac7481a64c27697, 0xdd7da4ba83137a4e,
        0xe1e0f8ffc82a001b, 0xe35c6391a677bbbd, 0xe1e0f8ffc82a001b, 0xd4a88f2ce012eaee, 0xe1e0f8ffc82a001b,
        0xf0dffeea53de55de, 0xe1e0f8ffc82a001b, 0xe7b55c18ab37c897, 0xe1e0f8ffc82a001b,
    ];

    const HUELLAS_LA_LISTA_PIDE_Y_SE_VE_EN_CADA_CASO: &[u64] = &[
        0x8e17e31a9855bd2a, 0x669b18c6d2d9c95b, 0x942375b7dff96ff4, 0x669b18c6d2d9c95b, 0x6b2714393655df80,
        0x5fb9c1215ff05f3b, 0x6b2714393655df80, 0xfefefd74c239f5ac, 0x5fb9c1215ff05f3b, 0x6b2714393655df80,
        0x6b2714393655df80, 0x5fb9c1215ff05f3b, 0x6b2714393655df80, 0xfefefd74c239f5ac, 0x6b2714393655df80,
        0x5fb9c1215ff05f3b, 0x6b2714393655df80, 0x669b18c6d2d9c95b, 0xc96fd389afc3f0e8, 0x6b2714393655df80,
        0xdeaf1637056ab4bb, 0x40d48ef12ebf225d, 0x6b2714393655df80, 0xdeaf1637056ab4bb, 0x3dfe59373b68ba90,
        0x86d4d308a6036557, 0x6b2714393655df80, 0x61d3ef3930ddf2f9, 0x6b2714393655df80, 0x3fd0f3391dc83e6d,
        0x17e49474d004e061, 0xde62965acc610abf, 0x669b18c6d2d9c95b, 0x8e17e31a9855bd2a, 0x669b18c6d2d9c95b,
        0x669b18c6d2d9c95b, 0xcb4dd5a6543b9947, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x994654caa96d0cc0, 0x669b18c6d2d9c95b, 0xe5cef8f9eeace91d, 0x8f6bc1f6951994ff, 0x32d464f967d4d130,
        0x54fafd132b538ec5, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x5bed830f2b1f0c11, 0xc898c0170a82c476,
        0x669b18c6d2d9c95b, 0x63295998c67dc245, 0x669b18c6d2d9c95b, 0x6b2714393655df80, 0xc8c9da00d8f7eccc,
        0x6b2714393655df80, 0xfefefd74c239f5ac, 0xc8c9da00d8f7eccc, 0x6b2714393655df80, 0x6b2714393655df80,
        0xc8c9da00d8f7eccc, 0x6b2714393655df80, 0xfefefd74c239f5ac, 0x6b2714393655df80, 0xc8c9da00d8f7eccc,
        0x6b2714393655df80, 0x669b18c6d2d9c95b, 0xca73c63bcfbe8b8f, 0x6b2714393655df80, 0xdeaf1637056ab4bb,
        0xe5aedf0d03c3e0ab, 0x6b2714393655df80, 0xdeaf1637056ab4bb, 0x3dfe59373b68ba90, 0x632517f7963ca11d,
        0x6b2714393655df80, 0x61d3ef3930ddf2f9, 0x6b2714393655df80, 0x3fd0f3391dc83e6d, 0x17e49474d004e061,
        0xaa9e1032d8d8f387, 0x669b18c6d2d9c95b, 0xc898c0170a82c476, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0xda732c1d25518a8d, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x0cfb242790182e04,
        0x669b18c6d2d9c95b, 0xe5cef8f9eeace91d, 0x9e4ef605bd60d1b8, 0x32d464f967d4d130, 0xda0c7b18120e75e5,
        0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x89cc9781366c4373,
    ];

    const HUELLAS_LAS_HERRAMIENTAS_SE_VEN_EN_CADA_ESTADO: &[u64] = &[
        0x31e621a473eb8271, 0x97880316d2550f66, 0xe7415c1b73b35a4a, 0x97880316d2550f66, 0xe7415c1b73b35a4a,
        0x61fead3c307eae65, 0x410e9fa997a8552d, 0x5c47e2312d4795a1, 0x1666af6ec6808cd8, 0x1666af6ec6808cd8,
        0x31e621a473eb8271, 0x00870bc1eb37e362, 0x1666af6ec6808cd8, 0x28d31a15a27be0df, 0xff14188d03ca1a0e,
        0xf8698597f8aa0926, 0xff14188d03ca1a0e, 0xf8698597f8aa0926, 0xc84eb1c12c433038, 0xabd9a13197618d13,
        0x03a74af5ca2fa15f, 0xfd377dd47e1a6e13, 0xfd377dd47e1a6e13, 0x28d31a15a27be0df, 0xfdc29245e9b22add,
        0xfd377dd47e1a6e13,
    ];

    const HUELLAS_EL_DIALOGO_QUE_PIDE_UN_TEXTO_ESCRIBE_CONTESTA_Y_SE_VE: &[u64] = &[
        0x34606e63086f908d, 0x340c3224a341b72d, 0x5123c2c7a306a416, 0xe7709938e2e58093, 0x0756fea856372d96,
        0x5a7762092d5a5249, 0x9899c4df543c1c8c, 0xc4eb92d4e9661208, 0x340c3224a341b72d, 0x78a6f6af73addb23,
        0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x8bafaaa4bea0cf45, 0x78a6f6af73addb23, 0x78a6f6af73addb23,
        0x34606e63086f908d, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0xd7fa8892ecff75e1, 0x78a6f6af73addb23,
        0x78a6f6af73addb23, 0x78a6f6af73addb23, 0xaa770eef99140a00, 0x78a6f6af73addb23, 0x78a6f6af73addb23,
        0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x0f4467cbabb79224, 0x78a6f6af73addb23, 0x1041ac89e841f2b8,
        0x78a6f6af73addb23, 0x702a056f2abd481f, 0x78a6f6af73addb23, 0x702a056f2abd481f, 0x5123c2c7a306a416,
        0x107e5ee42a73c5e0, 0x6d6d7abcd26defa5, 0x78a6f6af73addb23, 0x7e749d0c9e8b7fd7, 0x6d6d7abcd26defa5,
        0xc08f921c9adad1f0, 0x6d6d7abcd26defa5, 0x78a6f6af73addb23, 0x7e749d0c9e8b7fd7, 0x6d6d7abcd26defa5,
        0xc08f921c9adad1f0, 0x6d6d7abcd26defa5, 0xb62e3746ca6f1606, 0xad2158c07abab5f6, 0xad2158c07abab5f6,
        0xad2158c07abab5f6, 0xcb294c20352ffe49, 0xf0e1fcf5732e169c, 0x47194b1a2e89bbcf, 0x5123c2c7a306a416,
        0xe7709938e2e58093, 0x0756fea856372d96, 0x5a7762092d5a5249, 0x1f87e94c1e9fdbff, 0xc4eb92d4e9661208,
        0x47194b1a2e89bbcf, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0xdd26dd99321d4075,
        0x78a6f6af73addb23, 0x78a6f6af73addb23, 0xf0e1fcf5732e169c, 0x78a6f6af73addb23, 0x78a6f6af73addb23,
        0xd57b3aa13ffac61f, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x422440f362b8251f,
        0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0x78a6f6af73addb23, 0xbc878cef737e4392,
        0x78a6f6af73addb23, 0x93ee073d37fc8d9f, 0x78a6f6af73addb23, 0x056490706b101889, 0x78a6f6af73addb23,
        0x056490706b101889, 0x5123c2c7a306a416, 0x107e5ee42a73c5e0, 0x076717e4d70fbd25, 0x78a6f6af73addb23,
        0x7e749d0c9e8b7fd7, 0x076717e4d70fbd25, 0xc08f921c9adad1f0, 0x076717e4d70fbd25, 0x78a6f6af73addb23,
        0x7e749d0c9e8b7fd7, 0x076717e4d70fbd25, 0xc08f921c9adad1f0, 0x076717e4d70fbd25, 0x43f1e84f966a7a25,
        0xad2158c07abab5f6, 0xad2158c07abab5f6, 0xad2158c07abab5f6, 0x64494033ff6958da,
    ];

    const HUELLAS_LAS_PESTANAS_PIDEN_Y_SE_VEN_EN_CADA_CASO: &[u64] = &[
        0x0b873da4ef8d64d2, 0x669b18c6d2d9c95b, 0x12b7289fc2b1215b, 0x669b18c6d2d9c95b, 0x0b873da4ef8d64d2,
        0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x693ac0e050df9471, 0x669b18c6d2d9c95b,
        0x61d3ef3930ddf2f9, 0x0b873da4ef8d64d2, 0x669b18c6d2d9c95b, 0x738cedcb07144e65, 0x669b18c6d2d9c95b,
        0xd3b274b80c06aaa1, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x43781c34163db847,
        0xacb2e9edf258d6ad, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x693ac0e050df9471, 0x04fc67a62ec9eb6e, 0x4b09701a3a0619de, 0x0b873da4ef8d64d2, 0xce3d755bd4eb7558,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0xe1156c5babd76a6f, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x61815b25d7010e85, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x669b18c6d2d9c95b, 0xe1156c5babd76a6f, 0xfc284170e8a1f303, 0x669b18c6d2d9c95b, 0xce5b420b87de46c8,
        0x669b18c6d2d9c95b, 0xfc284170e8a1f303, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f, 0x669b18c6d2d9c95b,
        0x9e6bb281247a666d, 0x669b18c6d2d9c95b, 0x61d3ef3930ddf2f9, 0xfc284170e8a1f303, 0x669b18c6d2d9c95b,
        0x2316a69a28de54fa, 0x669b18c6d2d9c95b, 0xfc7188eeb62fc31d, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f,
        0x669b18c6d2d9c95b, 0x43781c34163db847, 0x5b60a7d4868043c1, 0x669b18c6d2d9c95b, 0x73c9c5393b381b3f,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x9e6bb281247a666d, 0x04fc67a62ec9eb6e, 0x4b09701a3a0619de,
        0xfc284170e8a1f303, 0xe0f6cfecf74aa0d5, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0xdebadc165dda434c,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x690dfb2843856b73, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b,
        0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0x669b18c6d2d9c95b, 0xdebadc165dda434c,
    ];

    const HUELLAS_LOS_CONTENEDORES_SE_VEN_CON_LO_DE_ADENTRO: &[u64] = &[
        0x6d52b1fb06d61122, 0x03cc5bd920618c2b, 0x52c0c5e8a398e820, 0x4dcbb11ce80b330b, 0xd600b7b62a7c4741,
        0x8a99b2bfba7e394b, 0x4fa2246c6b3ade91, 0x773093fdb774bf2b, 0x54cb85fbc3051f07, 0xe5da0b019b8b9599,
        0xbf81bd6e33ba1334, 0x54fbb188663a8bff, 0x6fb0957caf734ec3, 0xdfb9d8c01317c3ff, 0x4e50547340fc5dcf,
        0xa00a2b78a2758f7f,
    ];
}
