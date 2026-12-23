//! El widget explotado: sus capas separadas en el espacio, como las de un programa de dibujo
//! vistas de costado, y cómo actúa cada efecto por dentro (ampliado y con cotas).
//!
//! 1. `<widget>-explotado`: una placa por capa del tensor, de la 0 (abajo) a la 6 (arriba), en
//!    perspectiva oblicua; cada placa con su número, su nombre y lo que pinta. Al costado, el
//!    widget entero ya compuesto («= lo que se ve»).
//! 2. `<widget>-por-dentro`: cada efecto ampliado, con el contorno del lugar marcado, sus cotas
//!    en píxeles y la línea de código que lo produce.
//!
//! Sirve para cualquier widget: quien llama da el tamaño de la placa, el lugar del widget en
//! ella y una función que dibuja una sola capa (o el widget entero) con el código de las apps.

use super::linea;
use super::marca;
use super::rotulo;
use super::titulo;
use super::Lienzo;
use motor::Rect;
use rustgraph_aspecto::mezclar;
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::CAPAS;
use rustgraph_render::Capa;
use rustgraph_render::Estilo;
use rustgraph_render::Lado;
use rustgraph_render::Rgb;
use rustgraph_render::Surface;
use rustgraph_texto::ancho_texto_con;
use rustgraph_texto::dibujar_texto_con;
use rustgraph_texto::Fuente;

/// El naranja de las marcas.
const NARANJA: Rgb = Rgb::new(245, 130, 30);

// ── La perspectiva ────────────────────────────────────────────────────────────
//
// Un punto (u, v) de la placa cae en (x, y) del lienzo grande con estos coeficientes, en
// centésimos: x = (PX_U·u + PX_V·v) / 100, y = (PY_U·u + PY_V·v) / 100. La placa queda
// acostada y vista de costado: lo de atrás sube y se corre a la derecha.

const PX_U: i64 = 100;
const PX_V: i64 = 62;
const PY_U: i64 = -16;
const PY_V: i64 = 52;

/// Un punto de la placa, ya en el lienzo grande (sin el origen de la placa).
fn proyectar(u: i64, v: i64) -> (i32, i32) {
    let x = (PX_U * u + PX_V * v) / 100;
    let y = (PY_U * u + PY_V * v) / 100;
    (x as i32, y as i32)
}

/// Las cuatro esquinas de una placa de `w × h` puesta en `origen`, en el lienzo grande:
/// adelante a la izquierda, adelante a la derecha, atrás a la derecha y atrás a la izquierda.
fn esquinas(w: u32, h: u32, origen: (i32, i32)) -> [(i32, i32); 4] {
    let puntos = [(0, h as i64), (w as i64, h as i64), (w as i64, 0), (0, 0)];
    puntos.map(|(u, v)| {
        let (x, y) = proyectar(u, v);
        (x + origen.0, y + origen.1)
    })
}

/// El color de un píxel del lienzo (el formato es 0x00RRGGBB).
fn color_en(l: &Lienzo, x: i64, y: i64) -> (i64, i64, i64) {
    let x = x.clamp(0, l.w as i64 - 1);
    let y = y.clamp(0, l.h as i64 - 1);
    let c = l.px[(y * l.w as i64 + x) as usize] as i64;
    ((c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff)
}

/// El color del lienzo en (u, v), en 1/256 de píxel, mezclando los cuatro vecinos.
fn bilineal(l: &Lienzo, u: i64, v: i64) -> (i64, i64, i64) {
    // Los centros de los píxeles están en la mitad de cada uno.
    let u = u - 128;
    let v = v - 128;
    let (x0, y0) = (u >> 8, v >> 8);
    let (fx, fy) = (u & 255, v & 255);
    let a = color_en(l, x0, y0);
    let b = color_en(l, x0 + 1, y0);
    let c = color_en(l, x0, y0 + 1);
    let d = color_en(l, x0 + 1, y0 + 1);
    let mezcla = |p: i64, q: i64, r: i64, s: i64| {
        let arriba = p * (256 - fx) + q * fx;
        let abajo = r * (256 - fx) + s * fx;
        (arriba * (256 - fy) + abajo * fy) >> 16
    };
    (mezcla(a.0, b.0, c.0, d.0), mezcla(a.1, b.1, c.1, d.1), mezcla(a.2, b.2, c.2, d.2))
}

/// Copia la placa `origen` al lienzo `destino`, acostada con la perspectiva y con su esquina de
/// atrás a la izquierda en `pos`. Cada píxel del destino se busca en la placa con la inversa de
/// la transformación (4 muestras por píxel, así las rayas de 1 px no se pierden), y se mezcla
/// con lo que había con la `opacidad` (0-255).
fn copiar_oblicua(destino: &mut Lienzo, origen: &Lienzo, pos: (i32, i32), opacidad: i64) {
    let det = PX_U * PY_V - PX_V * PY_U;
    let caja = esquinas(origen.w, origen.h, pos);
    let x_min = caja.iter().map(|c| c.0).min().unwrap() - 1;
    let x_max = caja.iter().map(|c| c.0).max().unwrap() + 1;
    let y_min = caja.iter().map(|c| c.1).min().unwrap() - 1;
    let y_max = caja.iter().map(|c| c.1).max().unwrap() + 1;
    let (w, h) = (origen.w as i64 * 256, origen.h as i64 * 256);
    for y in y_min.max(0)..=y_max.min(destino.h as i32 - 1) {
        for x in x_min.max(0)..=x_max.min(destino.w as i32 - 1) {
            let mut suma = (0i64, 0i64, 0i64);
            let mut dentro = 0i64;
            for (sx, sy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                // El punto de muestra, en cuartos de píxel desde el origen de la placa.
                let xs = 4 * (x - pos.0) as i64 + sx;
                let ys = 4 * (y - pos.1) as i64 + sy;
                // La inversa de la perspectiva, en 1/256 de píxel de la placa.
                let u = (PY_V * xs - PX_V * ys) * 100 * 64 / det;
                let v = (PX_U * ys - PY_U * xs) * 100 * 64 / det;
                if u < 0 || v < 0 || u >= w || v >= h {
                    continue;
                }
                let c = bilineal(origen, u, v);
                suma = (suma.0 + c.0, suma.1 + c.1, suma.2 + c.2);
                dentro += 1;
            }
            if dentro == 0 {
                continue;
            }
            let color = Rgb::new((suma.0 / dentro) as u8, (suma.1 / dentro) as u8, (suma.2 / dentro) as u8);
            let alfa = opacidad * dentro / 4;
            destino.s().blend_pixel(x, y, color, alfa as u8);
        }
    }
}

/// Una raya cortada: `lleno` píxeles pintados y `lleno` vacíos.
fn linea_cortada(s: &Surface, (x0, y0): (i32, i32), (x1, y1): (i32, i32), c: Rgb, lleno: i32) {
    let pasos = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=pasos {
        if (i / lleno) % 2 == 0 {
            s.set_pixel(x0 + (x1 - x0) * i / pasos, y0 + (y1 - y0) * i / pasos, c);
        }
    }
}

/// Un rectángulo de puntos de ese color.
fn puntos_de(s: &Surface, r: Rect, c: Rgb) {
    let (x1, y1) = (r.x + r.w as i32 - 1, r.y + r.h as i32 - 1);
    for x in (r.x..=x1).step_by(3) {
        s.set_pixel(x, r.y, c);
        s.set_pixel(x, y1, c);
    }
    for y in (r.y..=y1).step_by(3) {
        s.set_pixel(r.x, y, c);
        s.set_pixel(x1, y, c);
    }
}

/// Un texto con la fuente chica.
fn chico(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::PEQUENA, c);
}

/// Un texto en negrita.
fn fuerte(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::NORMAL.negrita(), c);
}

// ── 1. El widget explotado ────────────────────────────────────────────────────

/// Lo que hace falta para explotar un widget.
pub struct Explosion<'a> {
    /// El nombre del archivo: `boton` da `boton-explotado.png`.
    pub archivo: &'a str,
    /// Cómo se nombra en el título: «El botón».
    pub nombre: &'a str,
    /// El tamaño de cada placa (todas iguales, con lugar para la sombra y el resplandor).
    pub tam: (u32, u32),
    /// El lugar del widget en la placa (la capa 0 lo marca punteado).
    pub lugar: Rect,
    /// Lo que guarda la capa 0, un renglón por dato (LUGAR, ACTIVAS, ESTADO…).
    pub datos: Vec<String>,
    /// Qué pinta cada capa ("" si está apagada; la 0 no pinta).
    pub pinta: [&'a str; 7],
    /// Dibuja el widget en la placa: `Some(c)` solo la capa `c`, `None` el widget entero.
    pub dibujar: &'a dyn Fn(&Surface, &Paleta, Option<u8>),
}

/// La separación vertical entre una placa y la de arriba.
const SEPARACION: i32 = 100;

/// El color de las placas: un poco más claro (u oscuro) que el escritorio.
fn color_placa(p: &Paleta) -> Rgb {
    if p.oscura {
        mezclar(p.texto, p.fondo, 22)
    } else {
        mezclar(Rgb::new(255, 255, 255), p.fondo, 200)
    }
}

/// El borde de las placas.
fn color_canto(p: &Paleta) -> Rgb {
    mezclar(p.texto_tenue, p.escritorio, 170)
}

/// La placa de la capa `c`: el dibujo de esa capa sola sobre el color de la placa, con el lugar
/// del widget marcado (naranja en la 0, tenue en las demás, para ver dónde cae cada una).
fn placa(e: &Explosion, p: &Paleta, c: u8) -> Lienzo {
    let mut l = Lienzo::nuevo(e.tam.0, e.tam.1, color_placa(p));
    let s = l.s();
    let usada = !e.pinta[c as usize].is_empty();
    if usada {
        (e.dibujar)(&s, p, Some(c));
    }
    if c == 0 {
        // La capa 0 no pinta: solo dice dónde va. El lugar, con un punteado doble.
        puntos_de(&s, e.lugar, NARANJA);
        let adentro = Rect::new(e.lugar.x + 1, e.lugar.y + 1, e.lugar.w - 2, e.lugar.h - 2);
        puntos_de(&s, adentro, NARANJA);
    } else {
        puntos_de(&s, e.lugar, mezclar(p.texto_tenue, color_placa(p), 110));
    }
    l
}

/// La imagen del widget explotado: `<archivo>-explotado<sufijo>.png`.
pub fn explotado(dir: &str, p: &Paleta, sufijo: &str, e: &Explosion) {
    let (pw, ph) = e.tam;
    // Dónde cae la placa de más arriba y cuánto ocupa cada una ya acostada.
    let atras = proyectar(pw as i64, 0);
    let adelante = proyectar(0, ph as i64);
    let derecha = proyectar(pw as i64, ph as i64);
    let x_pila = 40;
    let y_arriba = 90 - atras.1;
    // La columna de los rótulos y la del widget compuesto.
    let x_rotulos = x_pila + derecha.0 + 70;
    let x_compuesto = x_rotulos + 400;
    let w = x_compuesto as u32 + pw + 50;
    let h = (y_arriba + 6 * SEPARACION + adelante.1 + 60) as u32;
    let mut l = Lienzo::nuevo(w, h, p.escritorio);
    {
        let s = l.s();
        titulo(&s, p, 20, 14, &format!("{} explotado: cada capa del tensor es una placa; juntas, de la 0 a la 6, dan lo que se ve", e.nombre));
        rotulo(&s, p, 20, 40, "Las placas están separadas para verlas; en la pantalla se pintan una sobre otra, en el mismo lugar.");
    }
    // El origen de la placa de la capa c.
    let origen = |c: u8| (x_pila, y_arriba + (6 - c as i32) * SEPARACION);
    // Las guías: las esquinas de la placa 0 suben hasta la 6 (quedan detrás de las placas).
    {
        let s = l.s();
        let abajo = esquinas(pw, ph, origen(0));
        let arriba = esquinas(pw, ph, origen(6));
        for i in 0..4 {
            linea_cortada(&s, abajo[i], arriba[i], color_canto(p), 4);
        }
    }
    // Las placas, de abajo hacia arriba: cada una tapa en parte a la de abajo.
    for c in 0..7u8 {
        let usada = c == 0 || !e.pinta[c as usize].is_empty();
        let pl = placa(e, p, c);
        let o = origen(c);
        copiar_oblicua(&mut l, &pl, o, if usada { 238 } else { 110 });
        let s = l.s();
        let k = esquinas(pw, ph, o);
        for i in 0..4 {
            if usada {
                linea(&s, k[i].0, k[i].1, k[(i + 1) % 4].0, k[(i + 1) % 4].1, color_canto(p));
            } else {
                linea_cortada(&s, k[i], k[(i + 1) % 4], color_canto(p), 5);
            }
        }
        if !usada {
            // «apagada», derecho y en el medio de la placa.
            let (cx, cy) = proyectar(pw as i64 / 2, ph as i64 / 2);
            let t = "apagada";
            let f = Fuente::NORMAL.negrita();
            let a = ancho_texto_con(t, &f) as i32;
            dibujar_texto_con(&s, o.0 + cx - a / 2, o.1 + cy - 9, t, &f, p.texto_tenue);
        }
    }
    // Los rótulos: el número en su círculo, unido al canto derecho de su placa.
    for c in 0..7u8 {
        let s = l.s();
        let usada = c == 0 || !e.pinta[c as usize].is_empty();
        let o = origen(c);
        let (bx, by) = proyectar(pw as i64, ph as i64 / 2);
        let punta = (o.0 + bx, o.1 + by);
        let circulo = (x_rotulos, punta.1 - 12);
        marca(&s, p, circulo, punta, c as u32);
        let nombre = CAPAS[c as usize].nombre;
        let cabeza = if c == 0 { format!("Capa 0 · {nombre} y control") } else { format!("Capa {c} · {nombre}") };
        let color = if usada { p.texto } else { p.texto_tenue };
        fuerte(&s, x_rotulos + 20, circulo.1 - 9, &cabeza, color);
        let mut y = circulo.1 + 14;
        if c == 0 {
            chico(&s, x_rotulos + 20, y, "no pinta: dice dónde va y qué ojos están abiertos", p.texto_tenue);
            y += 17;
            for d in &e.datos {
                chico(&s, x_rotulos + 20, y, d, p.texto_tenue);
                y += 17;
            }
        } else if usada {
            chico(&s, x_rotulos + 20, y, &format!("pinta: {}", e.pinta[c as usize]), p.texto_tenue);
        } else {
            chico(&s, x_rotulos + 20, y, "apagada: está en el tensor, no pinta y no cuesta", p.texto_tenue);
        }
    }
    // Al costado, el widget entero: las siete placas juntas.
    let mut junto = Lienzo::nuevo(pw, ph, p.fondo);
    {
        let s = junto.s();
        (e.dibujar)(&s, p, None);
    }
    let yc = y_arriba + 3 * SEPARACION - ph as i32 / 2;
    {
        let s = l.s();
        // El «=»: dos barras naranjas.
        s.fill_rect(Rect::new(x_compuesto, yc - 74, 26, 5), NARANJA);
        s.fill_rect(Rect::new(x_compuesto, yc - 64, 26, 5), NARANJA);
        fuerte(&s, x_compuesto + 38, yc - 77, "lo que se ve", p.texto);
        chico(&s, x_compuesto, yc - 34, "las capas encendidas, pintadas en orden", p.texto_tenue);
        chico(&s, x_compuesto, yc - 17, "de la 0 a la 6 en el mismo lugar", p.texto_tenue);
    }
    for y in 0..ph {
        for x in 0..pw {
            let i = (y * pw + x) as usize;
            let j = ((yc as u32 + y) * l.w + x_compuesto as u32 + x) as usize;
            l.px[j] = junto.px[i];
        }
    }
    {
        let s = l.s();
        let r = Rect::new(x_compuesto - 1, yc - 1, pw + 2, ph + 2);
        let k = color_canto(p);
        linea(&s, r.x, r.y, r.x + r.w as i32 - 1, r.y, k);
        linea(&s, r.x, r.y + r.h as i32 - 1, r.x + r.w as i32 - 1, r.y + r.h as i32 - 1, k);
        linea(&s, r.x, r.y, r.x, r.y + r.h as i32 - 1, k);
        linea(&s, r.x + r.w as i32 - 1, r.y, r.x + r.w as i32 - 1, r.y + r.h as i32 - 1, k);
    }
    l.guardar(dir, &format!("{}-explotado{sufijo}", e.archivo));
}

// ── 2. Cómo actúa por dentro ──────────────────────────────────────────────────

/// Qué parte del widget se amplía en un panel.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Vista {
    /// La esquina de arriba a la izquierda, muy de cerca (para contar los píxeles de un borde).
    Esquina,
    /// La esquina de abajo a la derecha, de cerca (para una sombra corrida hacia abajo).
    AbajoDerecha,
    /// El widget entero (para lo que va todo alrededor, como el resplandor).
    Entero,
}

/// Un panel de la imagen «por dentro»: unas capas de un estilo, ampliadas y con sus cotas.
pub struct Panel<'a> {
    /// Qué muestra: «Borde de 1 px por dentro y anillo de 2 px por fuera».
    pub titulo: &'a str,
    /// El código exacto que lo produce, un renglón por capa.
    pub codigo: &'a [&'a str],
    /// Lo que se dibuja (puede llevar el relleno, para ver dónde cae el efecto).
    pub estilo: Estilo,
    /// El estado para pintar (NORMAL, FOCO…).
    pub estado: u8,
    /// Las capas que se acotan (las del código).
    pub cotas: &'a [Capa],
    /// Qué parte se amplía.
    pub vista: Vista,
}

/// El radio de las esquinas del widget de los paneles (el del botón).
const RADIO: u32 = 6;

/// El lienzo chico de los paneles y el lugar del widget en él.
const LIENZO_CHICO: (u32, u32) = (150, 84);
const LUGAR_CHICO: Rect = Rect::new(30, 20, 90, 34);

/// La zona del lienzo chico que se amplía y cuántas veces.
fn zona_de(v: Vista) -> (Rect, i32) {
    match v {
        Vista::Esquina => (Rect::new(22, 12, 36, 20), 14),
        Vista::AbajoDerecha => (Rect::new(84, 38, 58, 32), 9),
        Vista::Entero => (Rect::new(0, 0, 150, 84), 4),
    }
}

/// El color del código: el naranja, más oscuro sobre el tema claro para que se lea.
fn color_codigo(p: &Paleta) -> Rgb {
    if p.oscura {
        NARANJA
    } else {
        mezclar(Rgb::new(0, 0, 0), NARANJA, 60)
    }
}

/// Un rectángulo con un halo del color `halo` alrededor (para que se vea sobre cualquier fondo).
fn con_halo(s: &Surface, r: Rect, c: Rgb, halo: Rgb) {
    s.fill_rect(Rect::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2), halo);
    s.fill_rect(r, c);
}

/// Una flecha de cota vertical en la columna `x`, de `y0` a `y1`, con sus topes.
fn cota_vertical(s: &Surface, x: i32, y0: i32, y1: i32, c: Rgb, halo: Rgb) {
    let (a, b) = (y0.min(y1), y0.max(y1));
    con_halo(s, Rect::new(x, a, 2, (b - a) as u32), c, halo);
    con_halo(s, Rect::new(x - 5, a, 12, 2), c, halo);
    con_halo(s, Rect::new(x - 5, b - 1, 12, 2), c, halo);
    s.fill_rect(Rect::new(x, a, 2, (b - a) as u32), c);
}

/// Una flecha de cota horizontal en la fila `y`, de `x0` a `x1`, con sus topes.
fn cota_horizontal(s: &Surface, y: i32, x0: i32, x1: i32, c: Rgb, halo: Rgb) {
    let (a, b) = (x0.min(x1), x0.max(x1));
    con_halo(s, Rect::new(a, y, (b - a) as u32, 2), c, halo);
    con_halo(s, Rect::new(a, y - 5, 2, 12), c, halo);
    con_halo(s, Rect::new(b - 1, y - 5, 2, 12), c, halo);
    s.fill_rect(Rect::new(a, y, (b - a) as u32, 2), c);
}

/// El contorno de un rectángulo con rayas negras y blancas (se ve sobre cualquier color).
fn contorno_hormiga(s: &Surface, r: Rect, grosor: i32) {
    let negro = Rgb::new(0, 0, 0);
    let blanco = Rgb::new(255, 255, 255);
    let (x1, y1) = (r.x + r.w as i32, r.y + r.h as i32);
    let color = |i: i32| if (i / 6) % 2 == 0 { negro } else { blanco };
    for x in r.x - grosor / 2..x1 + grosor / 2 {
        for g in 0..grosor {
            s.set_pixel(x, r.y - grosor / 2 + g, color(x));
            s.set_pixel(x, y1 - grosor / 2 + g, color(x));
        }
    }
    for y in r.y - grosor / 2..y1 + grosor / 2 {
        for g in 0..grosor {
            s.set_pixel(r.x - grosor / 2 + g, y, color(y));
            s.set_pixel(x1 - grosor / 2 + g, y, color(y));
        }
    }
}

/// Los rótulos de las cotas de un panel: van en una columna, uno debajo del otro sin pisarse,
/// cada uno unido con una raya fina a la punta de su cota.
struct Rotulos {
    x: i32,
    y_libre: i32,
}

impl Rotulos {
    /// Pone un rótulo lo más cerca que pueda de la altura `y`; la primera línea en negrita.
    fn poner(&mut self, s: &Surface, p: &Paleta, punta: (i32, i32), y: i32, lineas: &[String]) {
        let yt = self.y_libre.max(y - 9);
        linea_cortada(s, punta, (self.x - 8, yt + 9), p.texto_tenue, 3);
        for (i, t) in lineas.iter().enumerate() {
            let c = if i == 0 { p.texto } else { p.texto_tenue };
            let f = if i == 0 { Fuente::NORMAL.negrita() } else { Fuente::PEQUENA };
            dibujar_texto_con(s, self.x, yt + i as i32 * 19, t, &f, c);
        }
        self.y_libre = yt + lineas.len() as i32 * 19 + 14;
    }
}

/// La imagen «por dentro»: `<archivo>-por-dentro<sufijo>.png`, un panel debajo del otro.
pub fn por_dentro(dir: &str, p: &Paleta, sufijo: &str, archivo: &str, nombre: &str, paneles: &[Panel]) {
    let (cw, ch) = LIENZO_CHICO;
    let lugar = LUGAR_CHICO;
    let alto_zona = |v: Vista| {
        let (zona, z) = zona_de(v);
        zona.h as i32 * z
    };
    let cabeza = 34;
    let entre = 44;
    let alto_codigos: i32 = paneles.iter().map(|pa| pa.codigo.len() as i32 * 20 + 12).sum();
    let alto_dibujos: i32 = paneles.iter().map(|pa| alto_zona(pa.vista)).sum();
    let h = 80 + paneles.len() as i32 * (cabeza + entre) + alto_codigos + alto_dibujos;
    let w = 1240u32;
    let mut l = Lienzo::nuevo(w, h as u32, p.escritorio);
    {
        let s = l.s();
        titulo(&s, p, 20, 14, &format!("{nombre} por dentro: dónde cae cada efecto respecto del lugar (ampliado, medidas en píxeles)"));
        contorno_hormiga(&s, Rect::new(24, 52, 34, 0), 2);
        rotulo(&s, p, 66, 44, "el borde del lugar (LUGAR, capa 0): adentro es el widget, afuera no");
    }
    let mut y = 84;
    for (n, pa) in paneles.iter().enumerate() {
        let (zona, z) = zona_de(pa.vista);
        // El número y el título.
        {
            let s = l.s();
            marca(&s, p, (32, y + 10), (32, y + 10), n as u32 + 1);
            fuerte(&s, 52, y + 1, pa.titulo, p.texto);
        }
        y += cabeza;
        // El código, tal cual.
        {
            let s = l.s();
            for (i, c) in pa.codigo.iter().enumerate() {
                dibujar_texto_con(&s, 52, y + i as i32 * 20, c, &Fuente::MONO, color_codigo(p));
            }
        }
        y += pa.codigo.len() as i32 * 20 + 12;
        // El widget en su lienzo chico, con el código de las apps.
        let mut chico_l = Lienzo::nuevo(cw, ch, p.fondo);
        {
            let s = chico_l.s();
            s.pintar_estilo(lugar, RADIO, &pa.estilo, pa.estado);
        }
        // La ampliación: cada píxel, un cuadrado de z × z.
        let (ax, ay) = (52, y);
        let ancho_zona = zona.w as i32 * z;
        let alto = zona.h as i32 * z;
        for py in 0..zona.h as i32 {
            for px in 0..zona.w as i32 {
                let c = chico_l.px[((zona.y + py) as u32 * cw + (zona.x + px) as u32) as usize];
                let color = Rgb::new((c >> 16) as u8, (c >> 8) as u8, c as u8);
                let s = l.s();
                s.fill_rect(Rect::new(ax + px * z, ay + py * z, z as u32, z as u32), color);
            }
        }
        // De cerca, la rejilla de los píxeles (para contarlos).
        if z >= 8 {
            let s = l.s();
            let rejilla = mezclar(p.escritorio, p.fondo, 70);
            for i in 0..=zona.w as i32 {
                s.fill_rect(Rect::new(ax + i * z, ay, 1, alto as u32), rejilla);
            }
            for i in 0..=zona.h as i32 {
                s.fill_rect(Rect::new(ax, ay + i * z, ancho_zona as u32, 1), rejilla);
            }
        }
        // Un punto del lienzo chico, en la ampliación.
        let a = |x: i32, yy: i32| (ax + (x - zona.x) * z, ay + (yy - zona.y) * z);
        let (lx0, ly0) = a(lugar.x, lugar.y);
        let (lx1, ly1) = a(lugar.x + lugar.w as i32, lugar.y + lugar.h as i32);
        // Las rayas que pasan por la ampliación, recortadas a ella.
        let sz = l.parte(ax - 1, ay - 1, ancho_zona as u32 + 2, alto as u32 + 2);
        let en_zona = |(x, yy): (i32, i32)| (x - ax + 1, yy - ay + 1);
        // Las cotas que caen afuera de la ampliación, a su derecha, en columnas.
        let col_afuera = |k: i32| ax + ancho_zona + 16 + k * 26;
        let mut rotulos = Rotulos { x: ax + ancho_zona + 84, y_libre: ay };
        let s = l.s();
        let tinta = p.texto;
        let halo = p.escritorio;
        let mut columna = 0;
        for cota in pa.cotas {
            match *cota {
                Capa::Borde { grosor, lado, .. } => {
                    // El canto de arriba sigue recto hasta el final de la ampliación: la cota va
                    // afuera, a su derecha, con dos rayas que la unen.
                    let g = grosor as i32;
                    let (y0, y1, dice, explica) = match lado {
                        Lado::Dentro => (lugar.y, lugar.y + g, "por dentro", "del borde del lugar hacia adentro: tapa el canto del relleno"),
                        Lado::Fuera => (lugar.y - g, lugar.y, "por fuera", "del borde del lugar hacia afuera: no tapa nada del widget"),
                        Lado::Centro => (lugar.y - g / 2, lugar.y + g - g / 2, "centrado", "mitad adentro y mitad afuera del borde del lugar"),
                    };
                    let (_, zy0) = a(0, y0);
                    let (_, zy1) = a(0, y1);
                    let x = col_afuera(columna);
                    columna += 1;
                    linea_cortada(&s, (ax + ancho_zona, zy0), (x + 6, zy0), p.texto_tenue, 2);
                    linea_cortada(&s, (ax + ancho_zona, zy1), (x + 6, zy1), p.texto_tenue, 2);
                    cota_vertical(&s, x, zy0, zy1, tinta, halo);
                    let medio = (zy0 + zy1) / 2;
                    rotulos.poner(&s, p, (x + 4, medio), medio, &[format!("{g} px {dice}"), explica.to_string()]);
                }
                Capa::Sombra { dx, dy, blur, .. } => {
                    let (dx, dy, b) = (dx as i32, dy as i32, blur as i32);
                    // La forma de la sombra: el canto de abajo del lugar, corrido (dx, dy).
                    let abajo = lugar.y + lugar.h as i32 + dy;
                    let (sx0, sy) = a(lugar.x + dx, abajo);
                    let (sx1, _) = a(lugar.x + lugar.w as i32 + dx, abajo);
                    for g in 0..2 {
                        linea_cortada(&sz, en_zona((sx0, sy + g)), en_zona((sx1, sy + g)), NARANJA, 6);
                    }
                    // Las rayas que unen los cantos con las cotas de afuera.
                    let (_, b0) = a(0, abajo - b / 2);
                    let (_, b1) = a(0, abajo + b - b / 2);
                    for yy in [ly1, sy, b0, b1] {
                        linea_cortada(&s, (lx1.min(ax + ancho_zona), yy), (col_afuera(1) + 6, yy), p.texto_tenue, 2);
                    }
                    // Al costado (dx = 0) solo asoma la mitad del difuminado.
                    let (_, fila) = a(0, lugar.y + lugar.h as i32 - 8);
                    let (cx1, _) = a(lugar.x + lugar.w as i32 + dx + b - b / 2, 0);
                    cota_horizontal(&s, fila, lx1, cx1, NARANJA, halo);
                    rotulos.poner(&s, p, (cx1, fila), fila, &[
                        format!("al costado (dx = {dx}): asoma {} px", b - b / 2),
                        "la otra mitad del difuminado cae adentro y no se pinta".to_string(),
                    ]);
                    // dy: del canto de abajo del lugar al de la forma corrida.
                    let x = col_afuera(0);
                    cota_vertical(&s, x, ly1, sy, tinta, halo);
                    rotulos.poner(&s, p, (x + 4, (ly1 + sy) / 2), (ly1 + sy) / 2, &[
                        format!("dy = {dy}: la forma de la sombra, corrida {dy} px abajo"),
                        "la raya naranja cortada es su canto de abajo".to_string(),
                    ]);
                    // blur: se desvanece en `blur` px, la mitad a cada lado de la forma corrida.
                    let x = col_afuera(1);
                    cota_vertical(&s, x, b0, b1, NARANJA, halo);
                    rotulos.poner(&s, p, (x + 4, (b0 + b1) / 2), (b0 + b1) / 2, &[
                        format!("blur = {b}: se desvanece en {b} px"),
                        format!("{} px a cada lado de la raya naranja; adentro del lugar no se pinta", b / 2),
                    ]);
                }
                Capa::Resplandor { blur, .. } => {
                    let b = blur as i32;
                    // Del canto derecho del lugar, `blur` px hacia afuera, y lo mismo arriba.
                    let (_, fila) = a(0, lugar.y + lugar.h as i32 / 2);
                    let (fx1, _) = a(lugar.x + lugar.w as i32 + b, 0);
                    cota_horizontal(&s, fila, lx1, fx1, tinta, halo);
                    let (cx, _) = a(lugar.x + lugar.w as i32 / 3, 0);
                    let (_, fy0) = a(0, lugar.y - b);
                    cota_vertical(&s, cx, fy0, ly0, tinta, halo);
                    rotulos.poner(&s, p, (fx1, fila), fila, &[
                        format!("blur = {b}: nace en el borde del lugar y se apaga a los {b} px"),
                        "va todo alrededor y solo afuera: adentro lo tapa el widget".to_string(),
                    ]);
                }
                _ => {}
            }
        }
        // El borde del lugar, encima de todo, recortado a la ampliación (de cerca, el lugar sigue).
        let r = Rect::new(lx0 - ax + 1, ly0 - ay + 1, (lx1 - lx0) as u32, (ly1 - ly0) as u32);
        contorno_hormiga(&sz, r, 2);
        // El tamaño real, con la zona ampliada marcada.
        let xr = w as i32 - cw as i32 - 30;
        let yr = ay + alto - ch as i32;
        chico(&s, xr, yr - 20, "tamaño real", p.texto_tenue);
        for py in 0..ch {
            for px in 0..cw {
                let j = ((yr as u32 + py) * w + xr as u32 + px) as usize;
                l.px[j] = chico_l.px[(py * cw + px) as usize];
            }
        }
        if pa.vista != Vista::Entero {
            puntos_de(&s, Rect::new(xr + zona.x - 1, yr + zona.y - 1, zona.w + 2, zona.h + 2), NARANJA);
        }
        y += alto + entre;
    }
    l.guardar(dir, &format!("{archivo}-por-dentro{sufijo}"));
}
