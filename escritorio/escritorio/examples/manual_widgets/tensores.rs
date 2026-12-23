//! Cada widget del catálogo con su tensor, como el botón: cuatro imágenes por widget.
//!
//! 1. `<widget>-tensor`: el widget en pantalla con un número en cada capa, y al lado su tensor
//!    leído de verdad (lo que guarda; el dibujo solo lo lee).
//! 2. `<widget>-capas`: los ojos de sus capas, encendidos de a uno.
//! 3. `<widget>-vueltas`: lo que pasa en el tensor en cada vuelta del ciclo T.
//! 4. `<widget>-que-tocar`: el mismo widget cambiando una cosa por vez (el rótulo es lo que se
//!    escribe).
//!
//! Todo se dibuja con `rustgraph_interfaz::capas` leyendo el tensor que llenó el director: es el
//! mismo código que usan las apps.

use super::*;
use rustgraph_catalogo::{capa, cat, widget, Clave, CAPAS};
use rustgraph_interfaz::capas::*;
use rustgraph_interfaz::arbol::Marca;
use rustgraph_logica::arbol::FilaArbol;
use rustgraph_logica::tensor::{c0, cn, estado};
use rustgraph_logica::{def, Aplicacion, Dir, Director, Entrada, Lugar, Opcion, Relaciones, Salida, Suceso, TensorWidget};
use rustgraph_teclado::codigo;

pub type D = Director<'static, [TensorWidget; 8], 8, 8>;
pub type Rel = Relaciones<8, 8>;

/// El ancho y el alto de la pantalla de los directores de estas imágenes (la lista de la
/// desplegable tiene que entrar).
const PANTALLA: (i64, i64) = (1200, 900);

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

/// Un lugar fijo.
pub fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(w), q(h)])
}

/// Adentro de la entidad `de`, con el tamaño de siempre.
pub fn dentro(de: u8) -> Lugar {
    Lugar::Dentro { de, ancho: Q64::CERO, alto: Q64::CERO }
}

/// Un director con lo que declara `f`; la app tiene las funciones `funciones`.
pub fn armar(funciones: &'static [&'static str], f: impl FnOnce(&mut Rel)) -> D {
    let mut r = Rel::nueva();
    f(&mut r);
    let r: &'static Rel = Box::leak(Box::new(r));
    let app = Aplicacion { funciones, condiciones: &[], textos: &[], paneles: &[], pantalla: [q(PANTALLA.0), q(PANTALLA.1)] };
    Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga")
}

/// Una vuelta con el puntero en (x, y) y ese suceso.
pub fn vuelta(d: &mut D, x: i64, y: i64, s: Suceso) -> Salida {
    d.vuelta(&Entrada::en(x, y, s), 0)
}

/// Los bits del estado, con sus nombres.
fn nombres_estado(b: u128) -> String {
    let mut v = Vec::new();
    for (bit, n) in [(estado::ENCIMA, "ENCIMA"), (estado::TOMADO, "TOMADO"), (estado::PRESIONADO, "PRESIONADO"), (estado::FOCO, "FOCO"), (estado::ABIERTO, "ABIERTO"), (estado::APAGADO, "APAGADO"), (estado::ACTIVO, "ACTIVO"), (estado::ARRASTRANDO, "ARRASTRANDO"), (estado::SOBRE_CERRAR, "SOBRE_CERRAR")] {
        if b & bit != 0 {
            v.push(n);
        }
    }
    if v.is_empty() { "0 (nada)".into() } else { v.join(" + ") }
}

/// Los avisos, con sus nombres.
fn nombres_aviso(b: u128) -> String {
    let mut v = Vec::new();
    for a in rustgraph_catalogo::AVISOS.iter() {
        if b & (1u128 << a.numero) != 0 {
            v.push(a.nombre.to_uppercase());
        }
    }
    if v.is_empty() { "0".into() } else { v.join(" + ") }
}

fn chico(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::PEQUENA, c);
}

/// El puntero: una flecha chica.
fn puntero(s: &Surface, p: &Paleta, x: i64, y: i64) {
    let (x, y) = (x as i32, y as i32);
    for k in 0..12 {
        s.fill_rect(Rect::new(x, y + k, (k / 2 + 1) as u32, 1), p.texto);
    }
}

/// Un rectángulo en el formato del tensor, en píxeles.
fn rect_txt(r: [Q64; 4]) -> String {
    let r = r.map(|v| v.piso());
    format!("{} {} {} {}", r[0], r[1], r[2], r[3])
}

/// Lo que hace falta para las imágenes de un widget.
pub struct Ficha {
    /// El nombre del archivo: `casilla` da `casilla-tensor.png`…
    pub archivo: &'static str,
    /// La fila que se explica (casi siempre la 0; en la barra, el primer título).
    pub ent: u8,
    /// Los renglones de la app (los títulos de las pestañas, los nombres del árbol), para
    /// dibujar.
    pub renglones: &'static (dyn Renglones + Sync),
    /// Cómo se nombra en el título: «La casilla».
    pub nombre: &'static str,
    /// Las funciones de la app (para decir cuál corre).
    pub funciones: &'static [&'static str],
    /// Arma el director con el widget en (x, y) (la entidad 0 es el widget que se explica).
    pub armar: fn(i64, i64) -> D,
    /// El tamaño de una celda de las tiras, y dónde va el widget en ella.
    pub tam: (u32, u32),
    pub en: (i64, i64),
    /// Qué pinta cada capa ("" si no la usa).
    pub pinta: [&'static str; 7],
    /// Cómo se deja para la imagen del tensor y la de las capas (el puntero, el foco…), con el
    /// widget en (x, y).
    pub preparar: fn(&mut D, i64, i64),
    /// Los números sobre el widget: (círculo, punta, capa), relativos a su esquina.
    pub marcas: &'static [((i32, i32), (i32, i32), u32)],
    /// Las vueltas: (rótulo, puntero relativo a su esquina, suceso).
    pub vueltas: &'static [(&'static str, (i64, i64), Suceso)],
}

/// 1. El widget y su tensor, punto por punto.
pub fn con_su_tensor(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha) {
    let (w, h) = (1180u32, 660u32);
    let (ox, oy) = (70i64, 130i64);
    let mut d = (f.armar)(ox, oy);
    (f.preparar)(&mut d, ox, oy);
    let mut l = Lienzo::nuevo(w, h, p.escritorio);
    let s = l.s();
    titulo(&s, p, 20, 14, &format!("{} y su tensor: cada número es una capa (una matriz del tensor)", f.nombre));
    s.fill_rect(Rect::new(20, 50, 490, 590), p.fondo);
    rotulo(&s, p, 34, 60, "En pantalla:");
    dibujar_todos_con(&s, p, &d, &[], f.renglones);
    let t = d.tensor(f.ent).unwrap();
    let lugar = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
    puntos(&s, Rect::new(lugar[0], lugar[1], lugar[2] as u32, lugar[3] as u32));
    for &((cx, cy), (px, py), n) in f.marcas {
        marca(&s, p, (cx + ox as i32, cy + oy as i32), (px + ox as i32, py + oy as i32), n);
    }
    let apagadas: Vec<String> = (1..7).filter(|&c| f.pinta[c].is_empty()).map(|c| c.to_string()).collect();
    if !apagadas.is_empty() {
        rotulo(&s, p, 34, 600, &format!("Las capas {} no las usa: están en el tensor, apagadas y sin costo.", apagadas.join(", ")));
    }
    tabla(&s, p, 540, 56, &d, f);
    l.guardar(dir, &format!("{}-tensor{sufijo}", f.archivo));
}

/// El tensor de la entidad 0, leído de verdad, capa por capa.
fn tabla(s: &Surface, p: &Paleta, x: i32, mut y: i32, d: &D, f: &Ficha) {
    let t = d.tensor(f.ent).unwrap();
    let w = def(d.widget(f.ent).unwrap()).unwrap();
    let logica = Clave::de_bits(t.bits(c0::LOGICA) as u16);
    let nodo = rustgraph_catalogo::nombre(logica).unwrap_or("?");
    let palabra = rustgraph_catalogo::nombre(Clave::nueva(cat::WIDGETS, w.numero)).unwrap_or("?");
    rotulo(s, p, x, y, &format!("El tensor de «{palabra}» (lo que guarda; el dibujo solo lo lee):"));
    y += 24;
    let si = |c: u8| if t.encendida(c) { "encendida" } else { "apagada" };
    for c in 0..7u8 {
        let mut lineas: Vec<String> = Vec::new();
        let cab = if c == 0 {
            lineas.push(format!("LUGAR (casillas 8-11) = {}", rect_txt(t.rect(Dir::c0(c0::LUGAR_X)))));
            lineas.push(format!("ACTIVAS (12) = {:08b}  (bit 7 = VIVO; bits 0-6 = los ojos)", t.bits(c0::ACTIVAS) as u8));
            lineas.push(format!("LOGICA (13) = catálogo {} · nodo {} ({nodo})", logica.catalogo(), logica.numero()));
            lineas.push(format!("ESTADO (15) = {}", nombres_estado(t.bits(c0::ESTADO))));
            if t.entero(c0::RENGLONES) > 0 {
                lineas.push(format!("RENGLONES (18) = {} · MARCADO (16) = {} · ELEGIDO (17) = {}", t.entero(c0::RENGLONES), t.entero(c0::MARCADO), t.entero(c0::ELEGIDO)));
            }
            let llamada = t.rect(Dir::c0(c0::LLAMADA_X));
            if llamada[2] > Q64::CERO {
                lineas.push(format!("LLAMADA (22-25) = {} (donde lo llama el clic)", rect_txt(llamada)));
            }
            if t.bits(c0::RAYAS) != 0 {
                lineas.push(format!("RAYAS (27) = {:b} (bit n = raya arriba del renglón n)", t.bits(c0::RAYAS)));
            }
            "Capa 0 · Transformación y control".to_string()
        } else {
            if c == capa::RESERVA && d.widget(f.ent) == Some(widget::LINEA) {
                let l = d.linea(f.ent).unwrap();
                lineas.push("no se dibuja: guarda el texto en UTF-8, 16 bytes por casilla".to_string());
                lineas.push(format!("TEXTO (casillas 1-16) = «{}»", l.texto()));
                lineas.push(format!("LARGO (casilla 17) = {} bytes ({} letras)", l.texto().len(), l.texto().chars().count()));
            } else if c == capa::RESERVA && matches!(d.widget(f.ent), Some(widget::CAMPO | widget::PEDIR)) {
                let campo = d.campo(f.ent).unwrap();
                lineas.push("no se dibuja: guarda el texto, 16 bytes por casilla".to_string());
                lineas.push(format!("TEXTO (casillas 1-16) = «{}»", campo.texto()));
                lineas.push(format!("LARGO (casilla 17) = {}", campo.texto().len()));
            } else if c == capa::RESERVA && d.widget(f.ent) == Some(widget::ARBOL) {
                use rustgraph_logica::arbol as ar;
                lineas.push("no se dibuja: guarda las filas que se ven, un byte cada una".to_string());
                let filas: Vec<String> = (0..rustgraph_logica::lista::cuantas(t)).map(|k| format!("{:08b}", ar::fila(t, k).byte())).collect();
                lineas.push(format!("FILAS (casillas 1-31) = {}", filas.join(" ")));
                lineas.push("(bit 7 = abierta, bit 6 = carpeta, bits 0-5 = el nivel)".to_string());
            } else if f.pinta[c as usize].is_empty() {
                lineas.push(format!("{} no la usa", f.nombre.to_lowercase()));
            } else {
                lineas.push(format!("pinta: {}", f.pinta[c as usize]));
            }
            if c == capa::CONTENIDO {
                lineas.push(format!("VARIANTE (casilla 0) = {}", t.variante(capa::CONTENIDO)));
                if d.widget(f.ent) == Some(widget::LISTA) {
                    lineas.push(format!("DESDE (9) = {} · PEDIDO (13) = {}", t.entero_cn(cn::DESDE), t.entero_cn(cn::PEDIDO)));
                    lineas.push(format!("ULTIMO (20) = {} · ULTIMO_NS (21) = {} (el último clic, para el doble)", t.entero_cn(cn::ULTIMO), t.entero_cn(cn::ULTIMO_NS)));
                    lineas.push(format!("PUNTERO (22, 23) = {} {} (dónde quedó el puntero)", t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y)));
                }
                if matches!(d.widget(f.ent), Some(widget::CAMPO | widget::PEDIR)) {
                    lineas.push(format!("CURSOR (26) = {} · ANCLA (27) = {} · MODO (31) = {}", t.entero_cn(cn::CURSOR), t.entero_cn(cn::ANCLA), t.entero_cn(cn::MODO)));
                    lineas.push(format!("DESP (28) = {} · DESPV (29) = {} · ANCHO_UTIL (30) = {}", t.entero_cn(cn::DESP), t.entero_cn(cn::DESPV), t.entero_cn(cn::ANCHO_UTIL)));
                    lineas.push(format!("ULTIMO_NS (21) = {} (el momento de la vuelta: el parpadeo) · APRETADA (11) = {}", t.entero_cn(cn::ULTIMO_NS), t.entero_cn(cn::APRETADA)));
                }
                if d.widget(f.ent) == Some(widget::LINEA) {
                    let m = t.entero_cn(cn::MODO);
                    lineas.push(format!("CURSOR (26) = {} (en bytes) · MODO (31) = {m} (bit 0 oculto, bit 1 con barra; del 8, la tecla muerta)", t.entero_cn(cn::CURSOR)));
                }
                if d.widget(f.ent) == Some(widget::DIVISOR) {
                    let [a, b, c] = d.partir_divisor(f.ent).unwrap();
                    lineas.push(format!("X0 (12) = {} (dónde se tomó la raya) · variante {}", t.entero_cn(cn::X0), if rustgraph_logica::divisor::horizontal(t) { "HORIZONTAL" } else { "0 (lado a lado)" }));
                    lineas.push(format!("partes: {a:?} · raya {b:?} · {c:?}"));
                }
                if d.widget(f.ent) == Some(widget::VISTA) {
                    lineas.push(format!("APRETADA (11) = {} (apretado desde ella) · ULTIMO (20) = {} (el puntero estaba encima)", t.entero_cn(cn::APRETADA), t.entero_cn(cn::ULTIMO)));
                    lineas.push("el contenido lo guarda y lo dibuja su módulo (acá, el editor)".to_string());
                }
                if d.widget(f.ent) == Some(widget::ARCHIVOS) {
                    lineas.push("el contenido lo guarda y lo dibuja su módulo (DialogoArchivo)".to_string());
                }
                if d.widget(f.ent) == Some(widget::GLOBO) {
                    lineas.push(format!("PUNTERO (22, 23) = {} {} · ULTIMO_NS (21) = {} (desde cuándo está quieto)", t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y), t.entero_cn(cn::ULTIMO_NS)));
                }
                if matches!(d.widget(f.ent), Some(widget::DIALOGO | widget::PEDIR)) {
                    lineas.push(format!("LINEAS (25) = {} (los renglones del texto, contados al abrir)", t.entero_cn(cn::LINEAS)));
                    lineas.push(format!("PUNTERO (22, 23) = {} {} (dónde quedó el puntero)", t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y)));
                }
                if d.widget(f.ent) == Some(widget::ARBOL) {
                    lineas.push(format!("DESDE (9) = {} · APRETADA (11) = {} · X0 (12) = {} · Y0 (15) = {}", t.entero_cn(cn::DESDE), t.entero_cn(cn::APRETADA), t.entero_cn(cn::X0), t.entero_cn(cn::Y0)));
                    lineas.push(format!("PEDIDO (13) = {} · DE (14) = {} · UN_CLIC (24) = {}", t.entero_cn(cn::PEDIDO), t.entero_cn(cn::DE), t.entero_cn(cn::UN_CLIC)));
                    lineas.push(format!("ULTIMO (20) = {} · ULTIMO_NS (21) = {} · PUNTERO (22, 23) = {} {}", t.entero_cn(cn::ULTIMO), t.entero_cn(cn::ULTIMO_NS), t.entero_cn(cn::PUNTERO_X), t.entero_cn(cn::PUNTERO_Y)));
                }
                if d.widget(f.ent) == Some(widget::PESTANAS) {
                    use rustgraph_logica::pestanas as ps;
                    let anchos: Vec<String> = (0..ps::cuantas(t)).map(|k| ps::ancho(t, k).to_string()).collect();
                    lineas.push(format!("DESDE (9) = {} · MARCAS (10) = {:b} · APRETADA (11) = {}", ps::entero(t, cn::DESDE), ps::bits_cn(t, cn::MARCAS), ps::entero(t, cn::APRETADA)));
                    lineas.push(format!("PEDIDO (13) = {} · DE (14) = {}", ps::entero(t, cn::PEDIDO), ps::entero(t, cn::DE)));
                    lineas.push(format!("ANCHOS (16-19) = {} (un byte por pestaña)", anchos.join(" ")));
                }
                let icono = t.leer(Dir::nueva(capa::CONTENIDO, cn::ICONO)).piso();
                if icono > 0 {
                    let n = rustgraph_catalogo::nombre(Clave::nueva(cat::ICONOS, icono as u8)).unwrap_or("?");
                    lineas.push(format!("ICONO (8) = {icono} ({n}, del catálogo de íconos)"));
                }
                if d.valor(f.ent).is_some() {
                    let (min, max) = t.rango();
                    lineas.push(format!("VALOR (5) = {} · MIN (6) = {} · MAX (7) = {}", t.valor().piso(), min.piso(), max.piso()));
                }
            }
            let zona = t.rect(Dir::nueva(c, cn::ZONA_X));
            if zona[2] > Q64::CERO {
                lineas.push(format!("ZONA (casillas 1-4) = {}", rect_txt(zona)));
            }
            format!("Capa {c} · {} ({})", CAPAS[c as usize].nombre, si(c))
        };
        let tenue = c > 0 && f.pinta[c as usize].is_empty();
        if !tenue {
            marca(s, p, (x + 10, y + 9), (x + 10, y + 9), c as u32);
        }
        dibujar_texto_con(s, x + 30, y, &cab, &Fuente::NORMAL.negrita(), if tenue { p.texto_tenue } else { p.texto });
        y += 22;
        for li in &lineas {
            chico(s, x + 30, y, li, p.texto_tenue);
            y += 17;
        }
        y += 7;
    }
}

/// 2. Las capas de a una: se encienden los ojos que usa, de a uno.
pub fn capas(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha) {
    let usa: Vec<u8> = (1..7u8).filter(|&c| !f.pinta[c as usize].is_empty()).collect();
    let mut nombres = vec!["todas apagadas: el lugar".to_string()];
    for &c in &usa {
        nombres.push(format!("+ capa {c}, {}", CAPAS[c as usize].nombre));
    }
    let (cw, ch) = (f.tam.0, f.tam.1 + 24);
    tira(dir, &format!("{}-capas{sufijo}", f.archivo), p, p.escritorio, p.fondo, &format!("{}, capa por capa: se encienden los ojos de a uno (ACTIVAS, casilla 12)", f.nombre), (cw, ch), 3, &nombres, false, &|s, i| {
        let (x, y) = f.en;
        let mut d = (f.armar)(x, y);
        (f.preparar)(&mut d, x, y);
        // Las del widget que se explica, de a una; lo de adentro queda entero.
        for c in 1..7u8 {
            assert!(d.encender(f.ent, c, usa[..i].contains(&c)));
        }
        dibujar_todos_con(s, p, &d, &[], f.renglones);
        if i == 0 {
            let l = d.tensor(f.ent).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
            puntos(s, Rect::new(l[0], l[1], l[2] as u32, l[3] as u32));
        }
        let a = d.tensor(f.ent).unwrap().bits(c0::ACTIVAS) as u8;
        chico(s, 10, ch as i32 - 20, &format!("ACTIVAS = {a:08b}"), p.texto_tenue);
    });
}

/// 3. Vuelta por vuelta: lo que queda en el tensor y lo que corre la app.
pub fn vueltas(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha) {
    let (cw, ch) = (f.tam.0, f.tam.1 + 92);
    let nombres: Vec<String> = f.vueltas.iter().map(|v| v.0.to_string()).collect();
    tira(dir, &format!("{}-vueltas{sufijo}", f.archivo), p, p.escritorio, p.fondo, &format!("{}, vuelta por vuelta: cada celda es una vuelta del ciclo T (lo de antes queda en el tensor)", f.nombre), (cw, ch), 4, &nombres, false, &|s, i| {
        let (x, y) = f.en;
        let mut d = (f.armar)(x, y);
        let mut salida = None;
        // El globo necesita que pase el tiempo: cada vuelta, 300 ms. Los demás, en el momento 0.
        let paso_ns = if d.widget(f.ent) == Some(widget::GLOBO) { 300_000_000 } else { 0 };
        // El contenido de una vista lo lleva su módulo: arranca de nuevo en cada celda y recibe,
        // como haría la app, el evento de cada vuelta que avisa «entrada».
        reiniciar_contenido(d.widget(f.ent));
        for (k, (_, (px, py), su)) in f.vueltas[..=i].iter().enumerate() {
            // La línea escribe con el teclado de la entrada: el latinoamericano (la ñ, ´ + o = ó).
            let teclado = rustgraph_teclado::Teclado::nuevo(if d.widget(f.ent) == Some(widget::LINEA) { rustgraph_teclado::Distribucion::Latinoamerica } else { rustgraph_teclado::Distribucion::Us });
            let s = d.vuelta(&Entrada::en(x + px, y + py, *su).en_momento(k as u64 * paso_ns).con_teclado(teclado), 0);
            for &fun in s.funciones() {
                pasar_al_contenido(&mut d, f.ent, f.funciones[fun as usize], &evento_de(*su, x + px, y + py));
            }
            // El foco del editor lo dice el director, haya corrido algo o no.
            if d.widget(f.ent) == Some(widget::VISTA) {
                EDITOR_VISTA.with(|ed| ed.borrow_mut().poner_foco(d.tiene_foco(f.ent)));
            }
            salida = Some(s);
        }
        let salida = salida.unwrap();
        dibujar_todos_con(s, p, &d, &[], f.renglones);
        let (px, py) = f.vueltas[i].1;
        puntero(s, p, x + px, y + py);
        let t = d.tensor(f.ent).unwrap();
        let mut ty = f.tam.1 as i32 + 2;
        chico(s, 10, ty, &format!("ESTADO = {}", nombres_estado(t.bits(c0::ESTADO))), p.texto);
        ty += 18;
        let aviso = nombres_aviso(t.bits(c0::AVISO));
        chico(s, 10, ty, &format!("AVISO = {aviso}"), if aviso == "0" { p.texto_tenue } else { p.acento });
        ty += 18;
        if let Some(v) = d.valor(f.ent) {
            chico(s, 10, ty, &format!("VALOR = {}", v.piso()), p.texto);
            ty += 18;
        }
        let corre: Vec<String> = salida.funciones().iter().map(|&k| format!("«{}»", f.funciones[k as usize])).collect();
        let corre = if corre.is_empty() { "nada".to_string() } else { corre.join(", ") };
        chico(s, 10, ty, &format!("la app corre: {corre}"), if salida.funciones().is_empty() { p.texto_tenue } else { p.acento });
        ty += 18;
        chico(s, 10, ty, &format!("el suceso es de un widget: {}", if salida.tomado { "sí" } else { "no" }), p.texto_tenue);
    });
}

/// Un caso de «qué se puede tocar»: su rótulo (lo que se escribe) y cómo se dibuja.
pub type Caso = (String, Box<dyn Fn(&Surface, &Paleta)>);

/// 4. Qué se puede tocar: una cosa por vez.
pub fn que_tocar(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha, casos: &[Caso]) {
    let nombres: Vec<String> = casos.iter().map(|c| c.0.clone()).collect();
    tira(dir, &format!("{}-que-tocar{sufijo}", f.archivo), p, p.escritorio, p.fondo, &format!("Qué se puede tocar en {}: cambiando una cosa por vez (el rótulo es lo que se escribe)", f.nombre.to_lowercase()), f.tam, 4, &nombres, false, &|s, i| (casos[i].1)(s, p));
}

/// Las cuatro imágenes de un widget.
pub fn todas(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha, casos: &[Caso]) {
    con_su_tensor(dir, p, sufijo, f);
    capas(dir, p, sufijo, f);
    vueltas(dir, p, sufijo, f);
    que_tocar(dir, p, sufijo, f, casos);
}

/// Un caso con su rótulo.
pub fn caso(rotulo: &str, f: impl Fn(&Surface, &Paleta) + 'static) -> Caso {
    (rotulo.to_string(), Box::new(f))
}

/// La paleta con el acento verde.
pub fn verde(p: &Paleta) -> Paleta {
    Paleta { acento: Rgb::new(40, 170, 90), ..*p }
}

const NEGRO: Rgb = Rgb::new(0, 0, 0);

// ── La etiqueta ─────────────────────────────────────────────────────────────

fn armar_etiqueta(x: i64, y: i64) -> D {
    armar(&[], |r| {
        r.agregar(widget::ETIQUETA, "Velocidad de avance", en(x, y, 220, 20), "").unwrap();
    })
}

pub const ETIQUETA: Ficha = Ficha {
    archivo: "etiqueta",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La etiqueta",
    funciones: &[],
    armar: armar_etiqueta,
    tam: (260, 70),
    en: (20, 24),
    pinta: ["", "el texto (la etiqueta de su fila)", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((120, 60), (60, 10), 1)],
    vueltas: &[
        ("cargada: nace a la vista", (-15, -15), Suceso::Nada),
        ("el puntero llega: Movio", (40, 8), Suceso::Movio),
        ("un clic encima: Clic", (40, 8), Suceso::Clic),
        ("el puntero se va", (-15, -15), Suceso::Movio),
    ],
};

pub fn etiqueta_casos() -> Vec<Caso> {
    vec![
        caso("la de siempre", |s, p| dibujar_todos(s, p, &armar_etiqueta(20, 24), &[])),
        caso("p.texto = otro color (la paleta)", |s, p| {
            let pal = Paleta { texto: p.acento, ..*p };
            dibujar_todos(s, &pal, &armar_etiqueta(20, 24), &[]);
        }),
        caso("d.encender(e, CONTENIDO, false)", |s, p| {
            let mut d = armar_etiqueta(20, 24);
            assert!(d.encender(0, capa::CONTENIDO, false));
            dibujar_todos(s, p, &d, &[]);
            chico(s, 20, 30, "(no se ve: su única capa, apagada)", p.texto_tenue);
        }),
        caso("dibujo propio leyendo el tensor", |s, p| {
            // Otro dibujo con el mismo tensor: en negrita y con una raya debajo.
            let d = armar_etiqueta(20, 24);
            let r = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
            negrita(s, r[0], r[1], d.etiqueta(0).unwrap(), p.texto);
            s.fill_rect(Rect::new(r[0], r[1] + 20, ancho_negrita(d.etiqueta(0).unwrap()) as u32, 2), p.acento);
        }),
    ]
}

// ── La casilla ──────────────────────────────────────────────────────────────

fn armar_casilla(x: i64, y: i64) -> D {
    armar(&["rejilla"], |r| {
        r.agregar(widget::CASILLA, "Mostrar la rejilla", en(x, y, 200, 28), "rejilla").unwrap();
    })
}

fn casilla_marcada(x: i64, y: i64) -> D {
    armar(&["rejilla"], |r| {
        r.agregar(widget::CASILLA, "Mostrar la rejilla", en(x, y, 200, 28), "rejilla").unwrap();
        r.valor(Q64::UNO).unwrap();
    })
}

pub const CASILLA: Ficha = Ficha {
    archivo: "casilla",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La casilla",
    funciones: &["rejilla"],
    armar: casilla_marcada,
    tam: (240, 70),
    en: (20, 22),
    pinta: ["", "el relleno del cuadrito, la tilde y el texto", "", "el contorno del cuadrito y el anillo del foco", "", "", ""],
    preparar: |d, _, _| assert!(d.enfocar(0)),
    marcas: &[((-40, -50), (0, 0), 0), ((40, 70), (10, 18), 1), ((240, 70), (196, 14), 1), ((-40, 50), (-2, 20), 3)],
    vueltas: &[
        ("cargada: valor 1 (marcada)", (-15, -15), Suceso::Nada),
        ("el puntero llega: Movio", (10, 14), Suceso::Movio),
        ("un clic: se desmarca", (10, 14), Suceso::Clic),
        ("otro clic: se marca", (10, 14), Suceso::Clic),
        ("Tab: el foco", (-15, -15), Suceso::Tecla(codigo::TAB)),
        ("Espacio, con el foco", (-15, -15), Suceso::Tecla(codigo::ESPACIO)),
        ("Enter: no es suyo", (-15, -15), Suceso::Tecla(codigo::ENTER)),
    ],
};

pub fn casilla_casos() -> Vec<Caso> {
    let con = |marcada: bool, encima: bool, foco: bool, apagar: &'static [u8], pal: fn(&Paleta) -> Paleta| {
        move |s: &Surface, p: &Paleta| {
            let mut d = if marcada { casilla_marcada(20, 22) } else { armar_casilla(20, 22) };
            vuelta(&mut d, if encima { 30 } else { 1 }, if encima { 36 } else { 1 }, Suceso::Movio);
            if foco {
                assert!(d.enfocar(0));
            }
            for &c in apagar {
                assert!(d.encender(0, c, false));
            }
            dibujar_todos(s, &pal(p), &d, &[]);
        }
    };
    let igual = |p: &Paleta| *p;
    vec![
        caso("sin marcar: valor 0 (el de siempre)", con(false, false, false, &[], igual)),
        caso("r.valor(Q64::UNO): marcada", con(true, false, false, &[], igual)),
        caso("puntero encima, sin marcar", con(false, true, false, &[], igual)),
        caso("puntero encima, marcada", con(true, true, false, &[], igual)),
        caso("d.enfocar(e): el anillo", con(false, false, true, &[], igual)),
        caso("foco, ojo BORDE apagado", con(true, false, true, &[capa::BORDE], igual)),
        caso("p.acento = verde (la paleta)", con(true, false, true, &[], verde)),
        caso("pila con sombra + encender(SOMBRA)", |s, p| {
            let mut d = casilla_marcada(20, 22);
            // La sombra va a la capa 2, que la casilla nace con el ojo cerrado: se abre.
            assert!(d.encender(0, capa::SOMBRA, true));
            let pila = |c: Rgb| Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 2, blur: 4, spread: 0, color: NEGRO, alpha: 150 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(c)), SIEMPRE);
            dibujar_casilla_con(s, p, &d, 0, &pila(p.control()), &pila(p.acento));
        }),
    ]
}

// ── El deslizador ───────────────────────────────────────────────────────────

fn armar_deslizador(x: i64, y: i64) -> D {
    armar(&["zoom"], |r| {
        r.agregar(widget::DESLIZADOR, "Zoom", en(x, y, 320, 30), "zoom").unwrap();
        r.rango(q(0), q(250)).unwrap();
        r.valor(q(90)).unwrap();
    })
}

pub const DESLIZADOR: Ficha = Ficha {
    archivo: "deslizador",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El deslizador",
    funciones: &["zoom"],
    armar: armar_deslizador,
    tam: (360, 70),
    en: (20, 22),
    pinta: ["", "el riel, el tramo recorrido, el relleno del pomo, el nombre y el número", "la sombra del pomo", "el contorno del pomo y el anillo del foco", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 90, y + 15, Suceso::Movio);
        assert!(d.enfocar(0));
    },
    marcas: &[((-40, -50), (0, 0), 0), ((40, 80), (30, 16), 1), ((200, 80), (220, 16), 1), ((100, -40), (88, 13), 3), ((150, 80), (90, 25), 2)],
    vueltas: &[
        ("cargado: valor 90", (-15, -15), Suceso::Nada),
        ("el puntero pasa: no cambia", (150, 15), Suceso::Movio),
        ("un clic en el riel", (150, 15), Suceso::Clic),
        ("arrastrando: Movio", (190, 15), Suceso::Movio),
        ("arrastrando afuera", (330, 60), Suceso::Movio),
        ("se suelta", (330, 60), Suceso::Suelto),
        ("Tab: el foco", (-15, -15), Suceso::Tecla(codigo::TAB)),
        ("flecha izquierda: un décimo", (-15, -15), Suceso::Tecla(codigo::IZQUIERDA)),
    ],
};

pub fn deslizador_casos() -> Vec<Caso> {
    let con = |valor: i64, encima: bool, foco: bool, apagar: &'static [u8], pal: fn(&Paleta) -> Paleta| {
        move |s: &Surface, p: &Paleta| {
            let mut d = armar_deslizador(20, 22);
            assert!(d.poner_valor(0, q(valor)));
            vuelta(&mut d, if encima { 120 } else { 1 }, if encima { 37 } else { 1 }, Suceso::Movio);
            if foco {
                assert!(d.enfocar(0));
            }
            for &c in apagar {
                assert!(d.encender(0, c, false));
            }
            dibujar_todos(s, &pal(p), &d, &[]);
        }
    };
    let igual = |p: &Paleta| *p;
    vec![
        caso("d.poner_valor(e, 0): el mínimo", con(0, false, false, &[], igual)),
        caso("d.poner_valor(e, 90)", con(90, false, false, &[], igual)),
        caso("d.poner_valor(e, 250): el máximo", con(250, false, false, &[], igual)),
        caso("r.rango(0, 9999): el riel se acorta", |s, p| {
            let d = armar(&["zoom"], |r| {
                r.agregar(widget::DESLIZADOR, "Zoom", en(20, 22, 320, 30), "zoom").unwrap();
                r.rango(q(0), q(9999)).unwrap();
                r.valor(q(5000)).unwrap();
            });
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("d.enfocar(e): el anillo del pomo", con(90, false, true, &[], igual)),
        caso("foco, ojo BORDE apagado", con(90, false, true, &[capa::BORDE], igual)),
        caso("ojo SOMBRA apagado", con(90, false, false, &[capa::SOMBRA], igual)),
        caso("p.acento = verde (la paleta)", con(90, false, false, &[], verde)),
        caso("pila propia: pomo cuadrado y acento", |s, p| {
            let d = armar_deslizador(20, 22);
            let pomo = Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 2, blur: 4, spread: 0, color: NEGRO, alpha: 160 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(p.acento)), SIEMPRE)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.texto), lado: Lado::Dentro }, SIEMPRE);
            // El radio sale de la pila: sin redondeo propio el pomo es el mismo círculo; con un
            // borde grueso y otro color cambia de carácter.
            dibujar_deslizador_con(s, p, &d, 0, &estilo_riel(p), &pomo);
        }),
        caso("pila propia: riel acento con borde", |s, p| {
            let d = armar_deslizador(20, 22);
            let riel = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.vista)), SIEMPRE).con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.acento), lado: Lado::Fuera }, SIEMPRE);
            dibujar_deslizador_con(s, p, &d, 0, &riel, &estilo_pomo(p));
        }),
        caso("CNC: solo Contenido", con(90, false, true, &[capa::SOMBRA, capa::BORDE], igual)),
    ]
}

// ── La desplegable y el menú ────────────────────────────────────────────────

fn armar_desplegable(x: i64, y: i64) -> D {
    armar(&["material"], |r| {
        r.agregar(widget::DESPLEGABLE, "Material", en(x, y, 180, 30), "material").unwrap();
        for o in ["Pino", "Roble", "Cedro", "Nogal"] {
            r.opcion(Opcion::nueva(o, "")).unwrap();
        }
        r.valor(q(1)).unwrap();
    })
}

pub const DESPLEGABLE: Ficha = Ficha {
    archivo: "desplegable",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La desplegable",
    funciones: &["material"],
    armar: armar_desplegable,
    tam: (250, 200),
    en: (20, 16),
    pinta: ["", "la cabeza (como un botón), la elegida, la flecha, la lista y sus renglones", "la sombra de la lista", "el contorno de la lista y el anillo del foco", "el renglón bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 20, y + 10, Suceso::Clic);
        vuelta(d, x + 40, y + 34 + 6 + 2 * 30 + 15, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((-40, 10), (12, 15), 1), ((230, 120), (150, 90), 1), ((-40, 140), (5, 115), 4), ((100, 220), (90, 166), 2), ((230, 40), (179, 60), 3)],
    vueltas: &[
        ("cargada: valor 1 (Roble)", (-12, -12), Suceso::Nada),
        ("un clic: se abre", (20, 12), Suceso::Clic),
        ("el puntero sobre «Cedro»", (40, 115), Suceso::Movio),
        ("un clic: elige y se cierra", (40, 115), Suceso::Clic),
        ("Tab: el foco", (-12, -12), Suceso::Tecla(codigo::TAB)),
        ("flecha abajo: Nogal", (-12, -12), Suceso::Tecla(codigo::ABAJO)),
        ("Enter: se abre", (-12, -12), Suceso::Tecla(codigo::ENTER)),
        ("Esc: se cierra", (-12, -12), Suceso::Tecla(codigo::ESC)),
    ],
};

/// La desplegable abierta, con el puntero sobre el renglón `sobre` (o ninguno).
fn desplegable_abierta(sobre: Option<i64>) -> D {
    let mut d = armar_desplegable(20, 16);
    vuelta(&mut d, 40, 26, Suceso::Clic);
    if let Some(k) = sobre {
        vuelta(&mut d, 60, 16 + 34 + 6 + k * 30 + 15, Suceso::Movio);
    }
    d
}

pub fn desplegable_casos() -> Vec<Caso> {
    vec![
        caso("cerrada (la de siempre)", |s, p| dibujar_todos(s, p, &armar_desplegable(20, 16), &[])),
        caso("abierta: d.vuelta(Clic encima)", |s, p| dibujar_todos(s, p, &desplegable_abierta(None), &[])),
        caso("abierta, el puntero sobre un renglón", |s, p| dibujar_todos(s, p, &desplegable_abierta(Some(3)), &[])),
        caso("ojo RESALTADO apagado (tema CNC)", |s, p| {
            let mut d = desplegable_abierta(None);
            assert!(d.encender(0, capa::RESALTADO, false));
            vuelta(&mut d, 60, 16 + 34 + 6 + 3 * 30 + 15, Suceso::Movio);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojos SOMBRA y BORDE apagados", |s, p| {
            let mut d = desplegable_abierta(Some(2));
            assert!(d.encender(0, capa::SOMBRA, false) && d.encender(0, capa::BORDE, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("Opcion::nueva(..).si(..): apagada", |s, p| {
            let r: &'static Rel = Box::leak(Box::new({
                let mut r = Rel::nueva();
                r.agregar(widget::DESPLEGABLE, "Material", en(20, 16, 180, 30), "").unwrap();
                r.opcion(Opcion::nueva("Pino", "")).unwrap();
                r.opcion(Opcion::nueva("Roble (sin stock)", "").si("hay_roble")).unwrap();
                r.opcion(Opcion::nueva("Cedro", "")).unwrap();
                r
            }));
            let app = Aplicacion { funciones: &[], condiciones: &["hay_roble"], textos: &[], paneles: &[], pantalla: [q(PANTALLA.0), q(PANTALLA.1)] };
            let mut d: D = Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).unwrap();
            vuelta(&mut d, 40, 26, Suceso::Clic);
            vuelta(&mut d, 60, 16 + 34 + 6 + 30 + 15, Suceso::Movio);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.acento = verde (la paleta)", |s, p| dibujar_todos(s, &verde(p), &desplegable_abierta(Some(0)), &[])),
        caso("pila propia: lista sin sombra, con borde", |s, p| {
            let d = desplegable_abierta(Some(1));
            let lista = Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.fondo)), SIEMPRE)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.acento), lado: Lado::Dentro }, SIEMPRE);
            dibujar_desplegable_con(s, p, &d, 0, &estilo_boton(p, rustgraph_catalogo::variante::NORMAL), &lista);
        }),
    ]
}

fn armar_menu(x: i64, y: i64) -> D {
    armar(&["abrir", "guardar", "salir"], |r| {
        r.agregar(widget::MENU, "Archivo", en(x, y, 120, 30), "").unwrap();
        r.opcion(Opcion::nueva("Abrir", "abrir")).unwrap();
        r.opcion(Opcion::nueva("Guardar", "guardar")).unwrap();
        r.opcion(Opcion::nueva("Salir", "salir")).unwrap();
    })
}

pub const MENU: Ficha = Ficha {
    archivo: "menu",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El menú",
    funciones: &["abrir", "guardar", "salir"],
    armar: armar_menu,
    tam: (230, 170),
    en: (20, 16),
    pinta: ["", "el ícono, el título, la cabeza con el puntero, la lista y sus renglones", "la sombra de la lista", "el contorno de la lista y el anillo del foco", "el renglón bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 20, y + 10, Suceso::Clic);
        vuelta(d, x + 40, y + 34 + 6 + 30 + 15, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((-40, 10), (14, 15), 1), ((210, 100), (120, 115), 1), ((-40, 90), (5, 85), 4), ((100, 170), (90, 136), 2), ((210, 40), (159, 60), 3)],
    vueltas: &[
        ("cargado", (-12, -12), Suceso::Nada),
        ("un clic: se abre", (20, 12), Suceso::Clic),
        ("el puntero sobre «Guardar»", (40, 85), Suceso::Movio),
        ("un clic: corre su función", (40, 85), Suceso::Clic),
        ("un clic: se abre otra vez", (20, 12), Suceso::Clic),
        ("un clic afuera: se cierra", (200, 150), Suceso::Clic),
    ],
};

pub fn menu_casos() -> Vec<Caso> {
    let abierto = |sobre: Option<i64>| {
        let mut d = armar_menu(20, 16);
        vuelta(&mut d, 40, 26, Suceso::Clic);
        if let Some(k) = sobre {
            vuelta(&mut d, 60, 16 + 34 + 6 + k * 30 + 15, Suceso::Movio);
        }
        d
    };
    vec![
        caso("cerrado: sin fondo en reposo", |s, p| dibujar_todos(s, p, &armar_menu(20, 16), &[])),
        caso("el puntero encima", |s, p| {
            let mut d = armar_menu(20, 16);
            vuelta(&mut d, 40, 26, Suceso::Movio);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("abierto, el puntero sobre «Salir»", move |s, p| dibujar_todos(s, p, &abierto(Some(2)), &[])),
        caso("ojos SOMBRA y RESALTADO apagados", move |s, p| {
            let mut d = abierto(None);
            assert!(d.encender(0, capa::SOMBRA, false) && d.encender(0, capa::RESALTADO, false));
            vuelta(&mut d, 60, 16 + 34 + 6 + 15, Suceso::Movio);
            dibujar_todos(s, p, &d, &[]);
        }),
    ]
}

// ── Los fondos ──────────────────────────────────────────────────────────────

fn armar_panel(x: i64, y: i64) -> D {
    armar(&["aplicar", "rejilla"], |r| {
        r.agregar(widget::PANEL, "", en(x, y, 300, 190), "").unwrap();
        r.agregar(widget::ETIQUETA, "Medidas en mm", dentro(0), "").unwrap();
        r.agregar(widget::CASILLA, "Rejilla", dentro(0), "rejilla").unwrap();
        r.agregar(widget::BOTON, "Aplicar", dentro(0), "aplicar").unwrap();
    })
}

pub const PANEL: Ficha = Ficha {
    archivo: "panel",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El panel",
    funciones: &["aplicar", "rejilla"],
    armar: armar_panel,
    tam: (340, 230),
    en: (20, 20),
    pinta: ["", "el fondo", "la sombra corta", "el contorno fino", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((360, 150), (290, 150), 1), ((150, 230), (150, 191), 2), ((360, 40), (299, 40), 3)],
    vueltas: &[
        ("cargado: lo de adentro, apilado", (-12, -12), Suceso::Nada),
        ("un clic en el fondo: es suyo", (220, 160), Suceso::Clic),
        ("un clic en la casilla: de ella", (18, 76), Suceso::Clic),
        ("un clic afuera: de la app", (320, 210), Suceso::Clic),
    ],
};

pub fn panel_casos() -> Vec<Caso> {
    vec![
        caso("el de siempre", |s, p| dibujar_todos(s, p, &armar_panel(20, 20), &[])),
        caso("Lugar::Dentro con su tamaño", |s, p| {
            let d = armar(&[], |r| {
                r.agregar(widget::PANEL, "", en(20, 20, 300, 190), "").unwrap();
                r.agregar(widget::BOTON, "Ancho", Lugar::Dentro { de: 0, ancho: q(280), alto: q(50) }, "").unwrap();
                r.agregar(widget::BOTON, "Chico", Lugar::Dentro { de: 0, ancho: q(80), alto: q(30) }, "").unwrap();
            });
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojos SOMBRA y BORDE apagados", |s, p| {
            let mut d = armar_panel(20, 20);
            assert!(d.encender(0, capa::SOMBRA, false) && d.encender(0, capa::BORDE, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("pila propia: degradado y borde", |s, p| {
            let d = armar_panel(20, 20);
            let pila = Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 4, blur: 12, spread: 0, color: NEGRO, alpha: 160 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Vertical(p.vista, p.fondo)), SIEMPRE)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.acento), lado: Lado::Dentro }, SIEMPRE);
            dibujar_fondo_con(s, &d, 0, RADIO_PANEL, &pila);
            for e in 1..d.len() as u8 {
                dibujar(s, p, &d, e, &[]);
            }
        }),
    ]
}

fn armar_ventana(x: i64, y: i64) -> D {
    armar(&["cerrar", "aplicar"], |r| {
        r.agregar(widget::VENTANA, "Ajustes", en(x, y, 320, 200), "cerrar").unwrap();
        r.agregar(widget::ETIQUETA, "Las medidas van en mm", dentro(0), "").unwrap();
        r.agregar(widget::BOTON, "Aplicar", dentro(0), "aplicar").unwrap();
    })
}

pub const VENTANA: Ficha = Ficha {
    archivo: "ventana",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La ventana",
    funciones: &["cerrar", "aplicar"],
    armar: armar_ventana,
    tam: (360, 250),
    en: (20, 20),
    pinta: ["", "la cabecera, el cuerpo, el título y el botón de cerrar", "la sombra larga", "el contorno fino y la raya bajo la cabecera", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((250, -40), (192, 22), 1), ((360, -10), (296, 22), 1), ((360, 150), (300, 150), 1), ((160, 240), (160, 201), 2), ((-40, 60), (1, 45), 3)],
    vueltas: &[
        ("cargada: lo de adentro, debajo de la cabecera", (-12, -12), Suceso::Nada),
        ("un clic en el cuerpo: es suyo", (220, 160), Suceso::Clic),
        ("un clic en cerrar: «cerrar»", (296, 22), Suceso::Clic),
    ],
};

pub fn ventana_casos() -> Vec<Caso> {
    vec![
        caso("la de siempre", |s, p| dibujar_todos(s, p, &armar_ventana(20, 20), &[])),
        caso("ojo SOMBRA apagado", |s, p| {
            let mut d = armar_ventana(20, 20);
            assert!(d.encender(0, capa::SOMBRA, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.cabecera = acento (la paleta)", |s, p| {
            let pal = Paleta { cabecera: p.acento, ..*p };
            dibujar_todos(s, &pal, &armar_ventana(20, 20), &[]);
        }),
        caso("pila propia: sombra dura", |s, p| {
            let d = armar_ventana(20, 20);
            let pila = Estilo::vacio()
                .con(Capa::Sombra { dx: 8, dy: 8, blur: 0, spread: 0, color: NEGRO, alpha: 200 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(p.cabecera)), SIEMPRE)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.texto), lado: Lado::Dentro }, SIEMPRE);
            dibujar_ventana_con(s, p, &d, 0, &pila);
            for e in 1..d.len() as u8 {
                dibujar(s, p, &d, e, &[]);
            }
        }),
    ]
}

fn armar_grilla(x: i64, y: i64) -> D {
    armar(&["a", "b"], |r| {
        r.agregar(widget::GRILLA, "", en(x, y, 330, 140), "").unwrap();
        r.celdas(2, 3).unwrap();
        r.agregar(widget::BOTON, "Uno", Lugar::Celda { de: 0, fila: 0, columna: 0 }, "a").unwrap();
        r.agregar(widget::BOTON, "Dos", Lugar::Celda { de: 0, fila: 0, columna: 2 }, "b").unwrap();
        r.agregar(widget::CASILLA, "Tres", Lugar::Celda { de: 0, fila: 1, columna: 1 }, "").unwrap();
    })
}

pub const GRILLA: Ficha = Ficha {
    archivo: "grilla",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La grilla",
    funciones: &["a", "b"],
    armar: armar_grilla,
    tam: (370, 180),
    en: (20, 20),
    pinta: ["", "el fondo", "la sombra corta", "el contorno fino", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((360, 130), (320, 120), 1), ((160, 170), (160, 141), 2), ((360, 30), (329, 30), 3)],
    vueltas: &[
        ("cargada: cada uno en su celda", (-12, -12), Suceso::Nada),
        ("un clic entre celdas: es suyo", (110, 70), Suceso::Clic),
        ("un clic en «Uno»: del botón", (40, 30), Suceso::Clic),
    ],
};

pub fn grilla_casos() -> Vec<Caso> {
    vec![
        caso("r.celdas(2, 3)", |s, p| dibujar_todos(s, p, &armar_grilla(20, 20), &[])),
        caso("r.celdas(3, 2): las mismas filas declaradas", |s, p| {
            let d = armar(&[], |r| {
                r.agregar(widget::GRILLA, "", en(20, 20, 330, 140), "").unwrap();
                r.celdas(3, 2).unwrap();
                r.agregar(widget::BOTON, "Uno", Lugar::Celda { de: 0, fila: 0, columna: 0 }, "").unwrap();
                r.agregar(widget::BOTON, "Dos", Lugar::Celda { de: 0, fila: 2, columna: 1 }, "").unwrap();
                r.agregar(widget::CASILLA, "Tres", Lugar::Celda { de: 0, fila: 1, columna: 1 }, "").unwrap();
            });
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojos SOMBRA, CONTENIDO y BORDE de la grilla apagados", |s, p| {
            let mut d = armar_grilla(20, 20);
            assert!(d.encender(0, capa::SOMBRA, false) && d.encender(0, capa::CONTENIDO, false) && d.encender(0, capa::BORDE, false));
            dibujar_todos(s, p, &d, &[]);
        }),
    ]
}

fn armar_desplazable(x: i64, y: i64) -> D {
    armar(&["corrido"], |r| {
        r.agregar(widget::DESPLAZABLE, "", en(x, y, 220, 150), "corrido").unwrap();
        r.rango(q(0), q(300)).unwrap();
    })
}

pub const DESPLAZABLE: Ficha = Ficha {
    archivo: "desplazable",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El desplazable",
    funciones: &["corrido"],
    armar: armar_desplazable,
    tam: (260, 190),
    en: (20, 20),
    pinta: ["", "el fondo y la barra", "la sombra corta", "el contorno fino", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 100, y + 60, Suceso::Movio);
        vuelta(d, x + 100, y + 60, Suceso::Tecla(codigo::ABAJO));
        vuelta(d, x + 100, y + 60, Suceso::Tecla(codigo::ABAJO));
    },
    marcas: &[((-40, -50), (0, 0), 0), ((-40, 100), (2, 100), 1), ((260, 40), (215, 30), 1), ((110, 180), (110, 151), 2), ((260, 120), (219, 120), 3)],
    vueltas: &[
        ("cargado: arriba (valor 0)", (100, 60), Suceso::Nada),
        ("el puntero llega", (100, 60), Suceso::Movio),
        ("flecha abajo: 20 píxeles", (100, 60), Suceso::Tecla(codigo::ABAJO)),
        ("flecha abajo otra vez", (100, 60), Suceso::Tecla(codigo::ABAJO)),
        ("flecha arriba", (100, 60), Suceso::Tecla(codigo::ARRIBA)),
        ("el puntero se va", (240, 170), Suceso::Movio),
        ("flecha abajo: de la app", (240, 170), Suceso::Tecla(codigo::ABAJO)),
    ],
};

pub fn desplazable_casos() -> Vec<Caso> {
    let con = |recorrido: i64, valor: i64| {
        move |s: &Surface, p: &Paleta| {
            let d = armar(&[], |r| {
                r.agregar(widget::DESPLAZABLE, "", en(20, 20, 220, 150), "").unwrap();
                r.rango(q(0), q(recorrido)).unwrap();
                r.valor(q(valor)).unwrap();
            });
            dibujar_todos(s, p, &d, &[]);
        }
    };
    vec![
        caso("r.rango(0, 0): nada que correr", con(0, 0)),
        caso("r.rango(0, 300), arriba", con(300, 0)),
        caso("r.valor(150): por la mitad", con(300, 150)),
        caso("r.valor(300): al fondo", con(300, 300)),
        caso("r.rango(0, 6000): barra corta", con(6000, 2000)),
    ]
}

// ── El menú contextual ──────────────────────────────────────────────────────

/// Un director con lo que declara `f`, con funciones y condiciones de la app.
fn armar_con(funciones: &'static [&'static str], condiciones: &'static [&'static str], f: impl FnOnce(&mut Rel)) -> D {
    let mut r = Rel::nueva();
    f(&mut r);
    let r: &'static Rel = Box::leak(Box::new(r));
    let app = Aplicacion { funciones, condiciones, textos: &[], paneles: &[], pantalla: [q(PANTALLA.0), q(PANTALLA.1)] };
    Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga")
}

const ORDENES: &[&str] = &["cortar", "copiar", "pegar", "todo"];

/// El menú contextual con su zona (donde lo llama el clic derecho) en (x, y), de 280 × 180.
/// `raya`: «Seleccionar todo» separada; `si`: «Copiar» solo con la condición «hay_copia».
fn contextual_con(x: i64, y: i64, raya: bool, si: bool) -> D {
    let condiciones: &'static [&'static str] = if si { &["hay_copia"] } else { &[] };
    armar_con(ORDENES, condiciones, |r| {
        r.agregar(widget::CONTEXTUAL, "Editor", en(x, y, 280, 180), "").unwrap();
        r.opcion(Opcion::nueva("Cortar", "cortar").atajo("Ctrl+X")).unwrap();
        let copiar = Opcion::nueva("Copiar", "copiar").atajo("Ctrl+C");
        r.opcion(if si { copiar.si("hay_copia") } else { copiar }).unwrap();
        r.opcion(Opcion::nueva("Pegar", "pegar").atajo("Ctrl+V")).unwrap();
        let todo = Opcion::nueva("Seleccionar todo", "todo").atajo("Ctrl+A");
        r.opcion(if raya { todo.raya() } else { todo }).unwrap();
    })
}

fn armar_contextual(x: i64, y: i64) -> D {
    contextual_con(x, y, true, false)
}

pub const CONTEXTUAL: Ficha = Ficha {
    archivo: "contextual",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El menú contextual",
    funciones: ORDENES,
    armar: armar_contextual,
    tam: (300, 200),
    en: (10, 10),
    pinta: ["", "el fondo, las órdenes con su atajo y la raya entre grupos", "la sombra corrida", "el contorno", "la orden bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 40, y + 20, Suceso::ClicDerecho);
        vuelta(d, x + 70, y + 20 + 4 + 26 + 10, Suceso::Movio);
    },
    marcas: &[((-40, -50), (40, 20), 0), ((330, 40), (200, 37), 1), ((150, 200), (150, 143), 2), ((330, 120), (234, 120), 3), ((-40, 63), (46, 63), 4)],
    vueltas: &[
        ("cargado: escondido", (-12, -12), Suceso::Nada),
        ("clic derecho: aparece ahí", (40, 20), Suceso::ClicDerecho),
        ("el puntero sobre «Pegar»", (70, 86), Suceso::Movio),
        ("flecha abajo: «Seleccionar todo»", (70, 86), Suceso::Tecla(codigo::ABAJO)),
        ("Enter: corre «todo» y se esconde", (70, 86), Suceso::Tecla(codigo::ENTER)),
        ("clic derecho en la esquina: se corre", (262, 170), Suceso::ClicDerecho),
        ("un clic afuera: de la app", (-12, -12), Suceso::Clic),
    ],
};

pub fn contextual_casos() -> Vec<Caso> {
    let (x, y) = CONTEXTUAL.en;
    let abierto = move |raya: bool, si: bool, cond: u128, cx: i64, cy: i64, sobre: Option<i64>| {
        let mut d = contextual_con(x, y, raya, si);
        d.vuelta(&Entrada::en(x + cx, y + cy, Suceso::ClicDerecho), cond);
        if let Some(k) = sobre {
            let l = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
            let rayas = if raya && k >= 3 { 9 } else { 0 };
            d.vuelta(&Entrada::en(l[0] + 30, l[1] + 4 + k * 26 + rayas + 10, Suceso::Movio), cond);
        }
        d
    };
    let zona = move |s: &Surface| puntos(s, Rect::new(x as i32, y as i32, 280, 180));
    vec![
        caso("escondido: espera el clic derecho", move |s, p| {
            let d = abierto(true, false, 0, -1000, -1000, None);
            zona(s);
            dibujar_todos(s, p, &d, &[]);
            chico(s, 20, 90, "(la zona que lo llama, de puntos)", p.texto_tenue);
        }),
        caso("clic derecho: aparece en el puntero", move |s, p| {
            zona(s);
            dibujar_todos(s, p, &abierto(true, false, 0, 40, 20, None), &[]);
        }),
        caso("contra el borde: se corre y sube", move |s, p| {
            zona(s);
            dibujar_todos(s, p, &abierto(true, false, 0, 262, 170, None), &[]);
        }),
        caso(".si(\"hay_copia\"): «Copiar» apagada", move |s, p| {
            zona(s);
            dibujar_todos(s, p, &abierto(true, true, 0, 40, 20, Some(1)), &[]);
        }),
        caso("ojos SOMBRA y BORDE apagados (CNC)", move |s, p| {
            let mut d = abierto(true, false, 0, 40, 20, Some(2));
            assert!(d.encender(0, capa::SOMBRA, false) && d.encender(0, capa::BORDE, false));
            zona(s);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojo RESALTADO apagado", move |s, p| {
            let mut d = abierto(true, false, 0, 40, 20, None);
            assert!(d.encender(0, capa::RESALTADO, false));
            vuelta(&mut d, x + 70, y + 20 + 4 + 52 + 10, Suceso::Movio);
            zona(s);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.fondo = p.cabecera (la paleta)", move |s, p| {
            let pal = Paleta { fondo: p.cabecera, ..*p };
            zona(s);
            dibujar_todos(s, &pal, &abierto(true, false, 0, 40, 20, Some(0)), &[]);
        }),
        caso("sin .raya(): todo parejo", move |s, p| {
            zona(s);
            dibujar_todos(s, p, &abierto(false, false, 0, 40, 20, Some(3)), &[]);
        }),
    ]
}

// ── La barra de menú ────────────────────────────────────────────────────────

const ORDENES_BARRA: &[&str] = &["abrir", "guardar", "salir", "simulacion", "rejilla"];

/// La barra (entidad 0) en (x, y), de 360 × 44, con «Archivo» (1) y «Ver» (2). `raya`: «Salir»
/// separada; `si`: «Guardar» solo con la condición «hay_cambios».
fn barra_con(x: i64, y: i64, raya: bool, si: bool) -> D {
    let condiciones: &'static [&'static str] = if si { &["hay_cambios"] } else { &[] };
    armar_con(ORDENES_BARRA, condiciones, |r| {
        r.agregar(widget::BARRA, "", en(x, y, 360, 44), "").unwrap();
        r.agregar(widget::TITULO, "Archivo", dentro(0), "").unwrap();
        r.opcion(Opcion::nueva("Abrir…", "abrir").atajo("Ctrl+O")).unwrap();
        let guardar = Opcion::nueva("Guardar", "guardar").atajo("Ctrl+S");
        r.opcion(if si { guardar.si("hay_cambios") } else { guardar }).unwrap();
        let salir = Opcion::nueva("Salir", "salir");
        r.opcion(if raya { salir.raya() } else { salir }).unwrap();
        r.agregar(widget::TITULO, "Ver", dentro(0), "").unwrap();
        r.opcion(Opcion::nueva("Simulación", "simulacion")).unwrap();
        r.opcion(Opcion::nueva("Rejilla", "rejilla").atajo("G")).unwrap();
    })
}

fn armar_barra(x: i64, y: i64) -> D {
    barra_con(x, y, true, false)
}

pub const BARRA: Ficha = Ficha {
    archivo: "barra",
    ent: 1,
    renglones: &SinRenglones,
    nombre: "La barra de menú",
    funciones: ORDENES_BARRA,
    armar: armar_barra,
    tam: (400, 200),
    en: (10, 10),
    pinta: ["", "el texto del título; abierta, la caja con sus órdenes y la raya", "la sombra de la lista", "el contorno de la lista", "el título abierto y la orden bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 30, y + 20, Suceso::Clic);
        vuelta(d, x + 60, y + 95, Suceso::Movio);
    },
    marcas: &[((-40, -50), (4, 3), 0), ((300, -30), (40, 20), 1), ((-40, 30), (6, 25), 4), ((-40, 120), (20, 125), 1), ((100, 195), (100, 157), 2), ((260, 140), (184, 140), 3), ((260, 95), (150, 95), 4)],
    vueltas: &[
        ("cargada: cerrada", (-12, -12), Suceso::Nada),
        ("el puntero sobre «Ver»", (100, 20), Suceso::Movio),
        ("clic en «Archivo»: se abre", (30, 20), Suceso::Clic),
        ("el puntero sobre «Guardar»", (60, 95), Suceso::Movio),
        ("flecha derecha: pasa a «Ver»", (60, 95), Suceso::Tecla(codigo::DERECHA)),
        ("flecha izquierda: vuelve", (60, 95), Suceso::Tecla(codigo::IZQUIERDA)),
        ("el puntero sobre «Guardar»", (60, 95), Suceso::Movio),
        ("clic: corre «guardar»", (60, 95), Suceso::Clic),
    ],
};

pub fn barra_casos() -> Vec<Caso> {
    let (x, y) = BARRA.en;
    let con = move |raya: bool, si: bool, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = barra_con(x, y, raya, si);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const ABIERTA: &[(i64, i64, Suceso)] = &[(30, 20, Suceso::Clic)];
    const GUARDAR: &[(i64, i64, Suceso)] = &[(30, 20, Suceso::Clic), (60, 95, Suceso::Movio)];
    vec![
        caso("la de siempre: cerrada", move |s, p| dibujar_todos(s, p, &con(true, false, &[]), &[])),
        caso("clic en «Archivo»: abierta", move |s, p| dibujar_todos(s, p, &con(true, false, ABIERTA), &[])),
        caso("abierta, el puntero pasa a «Ver»", move |s, p| dibujar_todos(s, p, &con(true, false, &[(30, 20, Suceso::Clic), (100, 20, Suceso::Movio)]), &[])),
        caso(".si(\"hay_cambios\"): «Guardar» apagada", move |s, p| dibujar_todos(s, p, &con(true, true, GUARDAR), &[])),
        caso("ojos SOMBRA y BORDE del título apagados", move |s, p| {
            let mut d = con(true, false, GUARDAR);
            assert!(d.encender(1, capa::SOMBRA, false) && d.encender(1, capa::BORDE, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(true, false, GUARDAR);
            assert!(d.encender(1, capa::RESALTADO, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.cabecera = acento (la paleta)", move |s, p| {
            let pal = Paleta { cabecera: p.acento, ..*p };
            dibujar_todos(s, &pal, &con(true, false, ABIERTA), &[]);
        }),
        caso("sin .raya(): todo parejo", move |s, p| dibujar_todos(s, p, &con(false, false, GUARDAR), &[])),
    ]
}

// ── La barra de herramientas ────────────────────────────────────────────────

const ORDENES_HERRAMIENTAS: &[&str] = &["abrir", "guardar", "simular"];

/// La barra de herramientas (entidad 0) en (x, y), de 260 × 44: «Abrir» (1, con `icono`),
/// «Guardar» (2, solo con «hay_cambios»), un separador (3) y «Simular» (4, alternada con
/// «simulando»).
fn herramientas_con(x: i64, y: i64, icono: u8) -> D {
    use rustgraph_catalogo::icono as ic;
    armar_con(ORDENES_HERRAMIENTAS, &["hay_cambios", "simulando"], |r| {
        r.agregar(widget::HERRAMIENTAS, "", en(x, y, 260, 44), "").unwrap();
        r.agregar(widget::HERRAMIENTA, "Abrir", dentro(0), "abrir").unwrap();
        r.icono(icono).unwrap();
        r.agregar(widget::HERRAMIENTA, "Guardar", dentro(0), "guardar").unwrap();
        r.icono(ic::GUARDAR).unwrap();
        r.si("hay_cambios").unwrap();
        r.agregar(widget::SEPARADOR, "", dentro(0), "").unwrap();
        r.agregar(widget::HERRAMIENTA, "Simular", dentro(0), "simular").unwrap();
        r.icono(ic::REPRODUCIR).unwrap();
        r.activo_si("simulando").unwrap();
    })
}

fn armar_herramientas(x: i64, y: i64) -> D {
    herramientas_con(x, y, rustgraph_catalogo::icono::CARPETA)
}

pub const HERRAMIENTAS: Ficha = Ficha {
    archivo: "herramientas",
    ent: 1,
    renglones: &SinRenglones,
    nombre: "La barra de herramientas",
    funciones: ORDENES_HERRAMIENTAS,
    armar: armar_herramientas,
    tam: (290, 100),
    en: (10, 10),
    pinta: ["", "el ícono y, con el puntero encima, la ayuda", "", "", "el fondo: encima, hundida o alternada", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 20, y + 20, Suceso::Movio);
    },
    marcas: &[((-40, -50), (6, 4), 0), ((200, -40), (24, 22), 1), ((-40, 30), (8, 30), 4), ((200, 110), (60, 68), 1)],
    vueltas: &[
        ("cargada: quieta", (-12, -12), Suceso::Nada),
        ("el puntero sobre «Abrir»: la ayuda", (20, 20), Suceso::Movio),
        ("clic: se hunde", (20, 20), Suceso::Clic),
        ("soltar encima: corre «abrir»", (20, 20), Suceso::Suelto),
        ("el puntero sobre «Guardar» (apagada)", (60, 20), Suceso::Movio),
        ("clic: no se hunde", (60, 20), Suceso::Clic),
        ("soltar: nada", (60, 20), Suceso::Suelto),
    ],
};

pub fn herramientas_casos() -> Vec<Caso> {
    let (x, y) = HERRAMIENTAS.en;
    // Con las condiciones `cond` (bit 0: «hay_cambios»; bit 1: «simulando») y los pasos.
    let con = move |icono: u8, cond: u128, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = herramientas_con(x, y, icono);
        d.vuelta(&Entrada::en(-100, -100, Suceso::Movio), cond);
        for &(px, py, su) in pasos {
            d.vuelta(&Entrada::en(x + px, y + py, su), cond);
        }
        d
    };
    use rustgraph_catalogo::icono::{CANGREJO, CARPETA};
    const ENCIMA: &[(i64, i64, Suceso)] = &[(20, 20, Suceso::Movio)];
    vec![
        caso("la de siempre: quieta", move |s, p| dibujar_todos(s, p, &con(CARPETA, 1, &[]), &[])),
        caso("el puntero encima: la ayuda", move |s, p| dibujar_todos(s, p, &con(CARPETA, 1, ENCIMA), &[])),
        caso("clic: hundida", move |s, p| dibujar_todos(s, p, &con(CARPETA, 1, &[(20, 20, Suceso::Movio), (20, 20, Suceso::Clic)]), &[])),
        caso(".si(\"hay_cambios\") sin cambios: apagada", move |s, p| dibujar_todos(s, p, &con(CARPETA, 0, &[(60, 20, Suceso::Movio)]), &[])),
        caso(".activo_si(\"simulando\"): alternada", move |s, p| dibujar_todos(s, p, &con(CARPETA, 0b11, &[]), &[])),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(CARPETA, 0b11, ENCIMA);
            for e in [1, 4] {
                assert!(d.encender(e, capa::RESALTADO, false));
            }
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("r.icono(icono::CANGREJO)", move |s, p| dibujar_todos(s, p, &con(CANGREJO, 1, &[]), &[])),
        caso("p.acento verde (la paleta)", move |s, p| dibujar_todos(s, &verde(p), &con(CARPETA, 0b11, &[]), &[])),
    ]
}

// ── Las pestañas ────────────────────────────────────────────────────────────

const ORDENES_PESTANAS: &[&str] = &["elegir", "cerrar", "mover", "menu"];
const TITULOS: &[&str] = &["main.rs", "lib.rs", "Cargo.toml"];
const MUCHOS: &[&str] = &["main.rs", "lib.rs", "pestanas.rs", "capas.rs", "director.rs", "tensor.rs", "Cargo.toml", "LEEME"];

/// Las pestañas (entidad 0) en (x, y), de 360 × 30, con estos títulos (los da la app), las que
/// tienen cambios y la elegida.
fn pestanas_con(x: i64, y: i64, titulos: &[&str], marcas: u128, elegida: usize) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_PESTANAS, &[], |r| {
        r.agregar(widget::PESTANAS, "Archivos", en(x, y, 360, 30), "elegir").unwrap();
        r.al(aviso::CERRAR, "cerrar").unwrap();
        r.al(aviso::MOVIDO, "mover").unwrap();
        r.al(aviso::MENU, "menu").unwrap();
    });
    d.poner_renglones(0, titulos, marcas, Some(elegida)).unwrap();
    d
}

fn armar_pestanas(x: i64, y: i64) -> D {
    pestanas_con(x, y, TITULOS, 0b10, 0)
}

pub const PESTANAS: Ficha = Ficha {
    archivo: "pestanas",
    ent: 0,
    renglones: &TITULOS,
    nombre: "Las pestañas",
    funciones: ORDENES_PESTANAS,
    armar: armar_pestanas,
    tam: (380, 68),
    en: (10, 15),
    pinta: ["", "el fondo, las pestañas y sus títulos, la raya del acento, la «×» o el punto, las flechas", "", "las rayas entre pestañas y la de abajo", "la pestaña y la «×» bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 190, y + 15, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((40, -50), (30, 15), 1), ((170, -50), (141, 15), 1), ((-40, 80), (84, 20), 3), ((300, 80), (200, 20), 4)],
    vueltas: &[
        ("cargadas: elegida «main.rs»", (-12, -12), Suceso::Nada),
        ("el puntero sobre «Cargo.toml»", (190, 15), Suceso::Movio),
        ("clic: la elige", (190, 15), Suceso::Clic),
        ("soltar", (190, 15), Suceso::Suelto),
        ("el puntero sobre la «×» de «lib.rs»", (141, 15), Suceso::Movio),
        ("clic en la «×»: avisa «cerrar»", (141, 15), Suceso::Clic),
        ("clic derecho en «main.rs»: «menú»", (20, 15), Suceso::ClicDerecho),
        ("botón del medio en «lib.rs»: «cerrar»", (105, 15), Suceso::ClicMedio),
    ],
};

pub fn pestanas_casos() -> Vec<Caso> {
    let (x, y) = PESTANAS.en;
    let con = move |titulos: &'static [&'static str], marcas: u128, elegida: usize, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = pestanas_con(x, y, titulos, marcas, elegida);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const ENCIMA: &[(i64, i64, Suceso)] = &[(105, 15, Suceso::Movio)];
    const CERRAR: &[(i64, i64, Suceso)] = &[(141, 15, Suceso::Movio)];
    const MOVIDOS: &[&str] = &["lib.rs", "Cargo.toml", "main.rs"];
    vec![
        caso("las de siempre", move |s, p| dibujar_todos_con(s, p, &con(TITULOS, 0, 0, &[]), &[], &TITULOS)),
        caso("el puntero encima: su «×»", move |s, p| dibujar_todos_con(s, p, &con(TITULOS, 0, 0, ENCIMA), &[], &TITULOS)),
        caso("sobre la «×»", move |s, p| dibujar_todos_con(s, p, &con(TITULOS, 0, 0, CERRAR), &[], &TITULOS)),
        caso("marcas 0b110: sin guardar", move |s, p| dibujar_todos_con(s, p, &con(TITULOS, 0b110, 0, &[]), &[], &TITULOS)),
        caso("ocho: las flechas", move |s, p| dibujar_todos_con(s, p, &con(MUCHOS, 0, 7, &[]), &[], &MUCHOS)),
        caso("arrastrar «main.rs» al final", move |s, p| {
            let d = con(TITULOS, 0, 0, &[(20, 15, Suceso::Movio), (20, 15, Suceso::Clic), (200, 15, Suceso::Movio), (200, 15, Suceso::Suelto)]);
            dibujar_todos_con(s, p, &d, &[], &MOVIDOS);
            chico(s, 10, 47, "(«movido»: la app mueve sus títulos)", p.texto_tenue);
        }),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(TITULOS, 0, 0, CERRAR);
            assert!(d.encender(0, capa::RESALTADO, false));
            dibujar_todos_con(s, p, &d, &[], &TITULOS);
        }),
        caso("ojo BORDE apagado", move |s, p| {
            let mut d = con(TITULOS, 0, 0, &[]);
            assert!(d.encender(0, capa::BORDE, false));
            dibujar_todos_con(s, p, &d, &[], &TITULOS);
        }),
        caso("p.acento verde (la paleta)", move |s, p| dibujar_todos_con(s, &verde(p), &con(TITULOS, 0, 0, &[]), &[], &TITULOS)),
    ]
}

// ── La lista ────────────────────────────────────────────────────────────────

const ORDENES_LISTA: &[&str] = &["elegir", "abrir", "menu"];
const FILAS: &[&str] = &["Fresa 6 mm", "Fresa 3 mm", "Broca 5 mm", "Broca 8 mm", "V 60°", "V 90°", "Bola 4 mm", "Bola 6 mm", "Plana 10 mm", "Planeadora 25 mm"];

/// La lista (entidad 0) en (x, y), de 220 × 120 (cinco filas), con las primeras `n` filas de
/// [`FILAS`] (las da la app) y la elegida.
fn lista_con(x: i64, y: i64, n: usize, elegida: Option<usize>) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_LISTA, &[], |r| {
        r.agregar(widget::LISTA, "Herramientas", en(x, y, 220, 120), "elegir").unwrap();
        r.al(aviso::ABRIR, "abrir").unwrap();
        r.al(aviso::MENU, "menu").unwrap();
    });
    d.poner_cuantos(0, n, elegida).unwrap();
    d
}

fn armar_lista(x: i64, y: i64) -> D {
    lista_con(x, y, FILAS.len(), None)
}

pub const LISTA: Ficha = Ficha {
    archivo: "lista",
    ent: 0,
    renglones: &FILAS,
    nombre: "La lista",
    funciones: ORDENES_LISTA,
    armar: armar_lista,
    tam: (250, 140),
    en: (10, 10),
    pinta: ["", "el fondo, la fila elegida, los textos y la barrita de cuánto se corrió", "", "", "la fila bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 50, y + 60, Suceso::Clic);
        vuelta(d, x + 50, y + 108, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((290, 20), (100, 60), 1), ((290, 60), (216, 40), 1), ((290, 110), (150, 108), 4)],
    vueltas: &[
        ("cargada: nada elegido", (-12, -12), Suceso::Nada),
        ("el puntero sobre «Fresa 3 mm»", (50, 36), Suceso::Movio),
        ("clic: la elige y toma el foco", (50, 36), Suceso::Clic),
        ("otro clic enseguida: «abrir»", (50, 36), Suceso::Clic),
        ("flecha abajo", (50, 36), Suceso::Tecla(codigo::ABAJO)),
        ("Fin: la última, y la trae", (50, 36), Suceso::Tecla(codigo::FIN)),
        ("la rueda hacia arriba", (50, 36), Suceso::Rueda(1)),
        ("clic derecho: «menú»", (50, 84), Suceso::ClicDerecho),
    ],
};

pub fn lista_casos() -> Vec<Caso> {
    let (x, y) = LISTA.en;
    let con = move |n: usize, elegida: Option<usize>, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = lista_con(x, y, n, elegida);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const FOCO: &[(i64, i64, Suceso)] = &[(50, 60, Suceso::Clic)];
    const ENCIMA: &[(i64, i64, Suceso)] = &[(50, 60, Suceso::Clic), (50, 108, Suceso::Movio)];
    const FIN: &[(i64, i64, Suceso)] = &[(50, 60, Suceso::Clic), (50, 60, Suceso::Tecla(codigo::FIN))];
    vec![
        caso("la de siempre: sin foco", move |s, p| dibujar_todos_con(s, p, &con(FILAS.len(), Some(2), &[]), &[], &FILAS)),
        caso("un clic: el foco", move |s, p| dibujar_todos_con(s, p, &con(FILAS.len(), None, FOCO), &[], &FILAS)),
        caso("el puntero encima", move |s, p| dibujar_todos_con(s, p, &con(FILAS.len(), None, ENCIMA), &[], &FILAS)),
        caso("Fin: corrida al final", move |s, p| dibujar_todos_con(s, p, &con(FILAS.len(), None, FIN), &[], &FILAS)),
        caso("poner_cuantos(0, 3, …): sin barrita", move |s, p| dibujar_todos_con(s, p, &con(3, None, ENCIMA), &[], &FILAS)),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(FILAS.len(), None, ENCIMA);
            assert!(d.encender(0, capa::RESALTADO, false));
            dibujar_todos_con(s, p, &d, &[], &FILAS);
        }),
        caso("p.acento verde (la selección)", move |s, p| dibujar_todos_con(s, &verde(p), &con(FILAS.len(), None, ENCIMA), &[], &FILAS)),
    ]
}

// ── El árbol ────────────────────────────────────────────────────────────────

const ORDENES_ARBOL: &[&str] = &["elegir", "abrir", "alternar", "mover", "afuera", "menu"];
const NOMBRES_ARBOL: &[&str] = &["proyecto", "src", "main.rs", "lib.rs", "docs", "Cargo.toml", "README.md", "notas", "notas 2"];

/// Las filas que se ven, como las da la app: proyecto y src abiertos, docs cerrada.
const FILAS_ARBOL: &[FilaArbol] = &[
    FilaArbol::nueva(0, true, true),
    FilaArbol::nueva(1, true, true),
    FilaArbol::nueva(2, false, false),
    FilaArbol::nueva(2, false, false),
    FilaArbol::nueva(1, true, false),
    FilaArbol::nueva(1, false, false),
    FilaArbol::nueva(1, false, false),
    FilaArbol::nueva(0, false, false),
    FilaArbol::nueva(0, false, false),
];

/// Lo mismo con src cerrada (la app sacó sus dos hijos).
const FILAS_SRC_CERRADA: &[FilaArbol] = &[
    FilaArbol::nueva(0, true, true),
    FilaArbol::nueva(1, true, false),
    FilaArbol::nueva(1, true, false),
    FilaArbol::nueva(1, false, false),
    FilaArbol::nueva(1, false, false),
    FilaArbol::nueva(0, false, false),
    FilaArbol::nueva(0, false, false),
];
const NOMBRES_SRC_CERRADA: &[&str] = &["proyecto", "src", "docs", "Cargo.toml", "README.md", "notas", "notas 2"];

/// Lo que la app da al dibujar el árbol: el nombre, el ícono (un cangrejo para los `.rs`) y
/// la marca (el estado de git: «M» cambiado, «A» agregado).
struct NombresArbol(&'static [&'static str]);

impl Renglones for NombresArbol {
    fn texto(&self, _e: u8, k: usize) -> &str {
        self.0.get(k).copied().unwrap_or("")
    }
    fn icono(&self, _e: u8, k: usize) -> Option<Icono> {
        self.texto(0, k).ends_with(".rs").then_some(Icono::Cangrejo)
    }
    fn marca(&self, _e: u8, k: usize) -> Marca {
        match self.texto(0, k) {
            "lib.rs" | "Cargo.toml" => Marca { letra: 'M', color: Some(Rgb::new(220, 160, 60)) },
            "README.md" => Marca { letra: 'A', color: Some(Rgb::new(90, 190, 100)) },
            _ => Marca::NINGUNA,
        }
    }
}

static ARBOL_APP: NombresArbol = NombresArbol(NOMBRES_ARBOL);
static ARBOL_SRC_CERRADA: NombresArbol = NombresArbol(NOMBRES_SRC_CERRADA);

/// El árbol (entidad 0) en (x, y), de 220 × 168 (siete filas), con esas filas (las da la app)
/// y la elegida; `un_clic`: un clic alcanza para abrir.
fn arbol_con(x: i64, y: i64, filas: &[FilaArbol], elegida: Option<usize>, un_clic: bool) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_ARBOL, &[], |r| {
        r.agregar(widget::ARBOL, "Proyecto", en(x, y, 220, 168), "elegir").unwrap();
        r.al(aviso::ABRIR, "abrir").unwrap();
        r.al(aviso::ALTERNAR, "alternar").unwrap();
        r.al(aviso::MOVIDO, "mover").unwrap();
        r.al(aviso::AFUERA, "afuera").unwrap();
        r.al(aviso::MENU, "menu").unwrap();
        if un_clic {
            r.un_clic().unwrap();
        }
    });
    d.poner_filas(0, filas, elegida).unwrap();
    d
}

fn armar_arbol(x: i64, y: i64) -> D {
    arbol_con(x, y, FILAS_ARBOL, None, false)
}

pub const ARBOL: Ficha = Ficha {
    archivo: "arbol",
    ent: 0,
    renglones: &ARBOL_APP,
    nombre: "El árbol",
    funciones: ORDENES_ARBOL,
    armar: armar_arbol,
    tam: (250, 190),
    en: (10, 10),
    pinta: ["", "el fondo, la elegida y, por fila, triángulo, ícono, texto y marca; la barrita; lo arrastrado", "", "", "la fila bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 120, y + 84, Suceso::Clic);
        vuelta(d, x + 120, y + 84, Suceso::Suelto);
        vuelta(d, x + 120, y + 132, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((290, 10), (24, 36), 1), ((290, 50), (56, 60), 1), ((290, 90), (120, 84), 1), ((290, 130), (205, 84), 1), ((290, 175), (120, 132), 4)],
    vueltas: &[
        ("cargado: las filas de la app", (-12, -12), Suceso::Nada),
        ("el puntero sobre «lib.rs»", (120, 84), Suceso::Movio),
        ("clic: lo elige y toma el foco", (120, 84), Suceso::Clic),
        ("soltar", (120, 84), Suceso::Suelto),
        ("otro clic enseguida: «abrir»", (120, 84), Suceso::Clic),
        ("soltar", (120, 84), Suceso::Suelto),
        ("flecha izquierda: sube a «src»", (120, 84), Suceso::Tecla(codigo::IZQUIERDA)),
        ("clic derecho en «Cargo.toml»: «menú»", (120, 132), Suceso::ClicDerecho),
        ("clic en el triángulo de «docs»: «alternar»", (24, 108), Suceso::Clic),
    ],
};

pub fn arbol_casos() -> Vec<Caso> {
    let (x, y) = ARBOL.en;
    let con = move |filas: &'static [FilaArbol], elegida: Option<usize>, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = arbol_con(x, y, filas, elegida, false);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const FOCO: &[(i64, i64, Suceso)] = &[(120, 84, Suceso::Clic), (120, 84, Suceso::Suelto)];
    const ENCIMA: &[(i64, i64, Suceso)] = &[(120, 84, Suceso::Clic), (120, 84, Suceso::Suelto), (120, 132, Suceso::Movio)];
    const ARRASTRA: &[(i64, i64, Suceso)] = &[(120, 132, Suceso::Clic), (120, 108, Suceso::Movio)];
    const RUEDA: &[(i64, i64, Suceso)] = &[(120, 84, Suceso::Movio), (120, 84, Suceso::Rueda(-3))];
    vec![
        caso("el de siempre: sin foco", move |s, p| dibujar_todos_con(s, p, &con(FILAS_ARBOL, Some(3), &[]), &[], &ARBOL_APP)),
        caso("un clic: el foco", move |s, p| dibujar_todos_con(s, p, &con(FILAS_ARBOL, None, FOCO), &[], &ARBOL_APP)),
        caso("el puntero encima", move |s, p| dibujar_todos_con(s, p, &con(FILAS_ARBOL, None, ENCIMA), &[], &ARBOL_APP)),
        caso("arrastrar «Cargo.toml» a «docs»", move |s, p| dibujar_todos_con(s, p, &con(FILAS_ARBOL, None, ARRASTRA), &[], &ARBOL_APP)),
        caso("la rueda: corrido al final", move |s, p| dibujar_todos_con(s, p, &con(FILAS_ARBOL, None, RUEDA), &[], &ARBOL_APP)),
        caso("poner_filas con «src» cerrada", move |s, p| dibujar_todos_con(s, p, &con(FILAS_SRC_CERRADA, Some(1), &[]), &[], &ARBOL_SRC_CERRADA)),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(FILAS_ARBOL, None, ENCIMA);
            assert!(d.encender(0, capa::RESALTADO, false));
            dibujar_todos_con(s, p, &d, &[], &ARBOL_APP);
        }),
        caso("p.acento verde (carpetas, cangrejos)", move |s, p| dibujar_todos_con(s, &verde(p), &con(FILAS_ARBOL, None, ENCIMA), &[], &ARBOL_APP)),
    ]
}

// ── El diálogo ──────────────────────────────────────────────────────────────

const ORDENES_DIALOGO: &[&str] = &["guardar", "no_guardar", "seguir", "cancelar", "cerrar_archivo"];
const PREGUNTA: &[&str] = &["¿Guardar «pieza.nc» antes de cerrar?"];
const LARGO: &[&str] = &["Se van a borrar las tres trayectorias de la cara de arriba y sus herramientas.\nNo se puede deshacer."];
const TRES_BOTONES: &[(&str, &str)] = &[("Guardar", "guardar"), ("No guardar", "no_guardar"), ("Cancelar", "seguir")];

/// El diálogo (entidad 1) centrado en (x, y, 460, 200), abierto con `texto`; detrás, un botón
/// (entidad 0) para que se vea cómo se oscurece lo de atrás.
fn dialogo_con(x: i64, y: i64, botones: &'static [(&'static str, &'static str)], icono: u8, texto: &str) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_DIALOGO, &[], |r| {
        r.agregar(widget::BOTON, "Cerrar archivo", en(x + 20, y + 14, 150, 32), "cerrar_archivo").unwrap();
        r.agregar(widget::DIALOGO, "Cambios sin guardar", en(x, y, 460, 200), "").unwrap();
        for &(b, f) in botones {
            r.opcion(Opcion::nueva(b, f)).unwrap();
        }
        r.al(aviso::CERRAR, "cancelar").unwrap();
        if icono != 0 {
            r.icono(icono).unwrap();
        }
    });
    d.abrir_dialogo(1, texto).unwrap();
    d
}

fn armar_dialogo(x: i64, y: i64) -> D {
    dialogo_con(x, y, TRES_BOTONES, 0, PREGUNTA[0])
}

pub const DIALOGO: Ficha = Ficha {
    archivo: "dialogo",
    ent: 1,
    renglones: &PREGUNTA,
    nombre: "El diálogo",
    funciones: ORDENES_DIALOGO,
    armar: armar_dialogo,
    tam: (480, 220),
    en: (10, 10),
    pinta: ["", "la caja, el ícono, el título, la «×», el texto y los botones (el marcado, del acento)", "su lugar oscurecido y la sombra de la caja", "el contorno de la caja", "la «×» y el botón bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 259, y + 122, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((20, 260), (30, 44), 1), ((90, 260), (150, 80), 1), ((160, 260), (377, 122), 1), ((230, 260), (5, 190), 2), ((300, 260), (100, 156), 3), ((370, 260), (259, 122), 4)],
    vueltas: &[
        ("abierto con abrir_dialogo", (-12, -12), Suceso::Nada),
        ("el puntero sobre «No guardar»", (259, 122), Suceso::Movio),
        ("Tab: marca el siguiente", (259, 122), Suceso::Tecla(codigo::TAB)),
        ("flecha derecha: vuelve", (259, 122), Suceso::Tecla(codigo::DERECHA)),
        ("el puntero sobre la «×»", (429, 41), Suceso::Movio),
        ("clic afuera de la caja: es suyo", (60, 30), Suceso::Clic),
        ("clic en «No guardar»: «tocado»", (259, 122), Suceso::Clic),
        ("cerrado: el botón vuelve a ver", (60, 30), Suceso::Movio),
    ],
};

pub fn dialogo_casos() -> Vec<Caso> {
    use rustgraph_catalogo::icono;
    let (x, y) = DIALOGO.en;
    let con = move |botones: &'static [(&'static str, &'static str)], ic: u8, texto: &str, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = dialogo_con(x, y, botones, ic, texto);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const ENCIMA: &[(i64, i64, Suceso)] = &[(259, 122, Suceso::Movio)];
    const UNO: &[(&str, &str)] = &[("Aceptar", "seguir")];
    vec![
        caso("el de siempre", move |s, p| dibujar_todos_con(s, p, &con(TRES_BOTONES, 0, PREGUNTA[0], &[]), &[], &PREGUNTA)),
        caso("r.icono(icono::ADVERTENCIA)", move |s, p| dibujar_todos_con(s, p, &con(TRES_BOTONES, icono::ADVERTENCIA, PREGUNTA[0], &[]), &[], &PREGUNTA)),
        caso("una sola opción", move |s, p| dibujar_todos_con(s, p, &con(UNO, 0, PREGUNTA[0], &[]), &[], &PREGUNTA)),
        caso("abrir_dialogo con más texto", move |s, p| dibujar_todos_con(s, p, &con(TRES_BOTONES, 0, LARGO[0], &[]), &[], &LARGO)),
        caso("Mayús + Tab: el último", move |s, p| {
            let mut d = con(TRES_BOTONES, 0, PREGUNTA[0], &[]);
            d.vuelta(&Entrada::en(0, 0, Suceso::Tecla(codigo::TAB)).con_mayus(true), 0);
            dibujar_todos_con(s, p, &d, &[], &PREGUNTA);
        }),
        caso("ojo SOMBRA apagado", move |s, p| {
            let mut d = con(TRES_BOTONES, 0, PREGUNTA[0], ENCIMA);
            assert!(d.encender(1, capa::SOMBRA, false));
            dibujar_todos_con(s, p, &d, &[], &PREGUNTA);
        }),
        caso("ojo RESALTADO apagado (tema CNC)", move |s, p| {
            let mut d = con(TRES_BOTONES, 0, PREGUNTA[0], ENCIMA);
            assert!(d.encender(1, capa::RESALTADO, false));
            dibujar_todos_con(s, p, &d, &[], &PREGUNTA);
        }),
        caso("p.acento verde (el marcado)", move |s, p| dibujar_todos_con(s, &verde(p), &con(TRES_BOTONES, 0, PREGUNTA[0], ENCIMA), &[], &PREGUNTA)),
    ]
}

// ── El campo de texto ───────────────────────────────────────────────────────

const ORDENES_CAMPO: &[&str] = &["cambio", "aceptar"];

/// El campo (entidad 0) en (x, y), de `w` × `h`, con el campo `c` (texto, modo).
fn campo_con(x: i64, y: i64, w: i64, h: i64, c: &rustgraph_entrada_texto::Campo) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_CAMPO, &[], |r| {
        r.agregar(widget::CAMPO, "Nombre de la pieza", en(x, y, w, h), "cambio").unwrap();
        r.al(aviso::ACEPTAR, "aceptar").unwrap();
    });
    d.poner_campo(0, c).unwrap();
    d
}

fn con_texto(t: &str) -> rustgraph_entrada_texto::Campo {
    let mut c = rustgraph_entrada_texto::Campo::nuevo();
    c.con_texto(t).unwrap();
    c
}

fn armar_campo(x: i64, y: i64) -> D {
    campo_con(x, y, 300, 34, &con_texto("tapa lateral"))
}

pub const CAMPO: Ficha = Ficha {
    archivo: "campo",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El campo de texto",
    funciones: ORDENES_CAMPO,
    armar: armar_campo,
    tam: (330, 100),
    en: (10, 13),
    pinta: ["", "la caja con su anillo, el texto, la selección, el cursor y el marcador (su etiqueta)", "", "", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 250, y + 17, Suceso::Clic);
        vuelta(d, x + 250, y + 17, Suceso::Suelto);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((40, 80), (40, 17), 1), ((150, 80), (101, 17), 1), ((260, 80), (299, 20), 1)],
    vueltas: &[
        ("cargado: poner_texto", (-12, -12), Suceso::Nada),
        ("clic al final: el foco y el cursor", (250, 17), Suceso::Clic),
        ("soltar", (250, 17), Suceso::Suelto),
        ("retroceso: «cambiado»", (250, 17), Suceso::Tecla(codigo::RETROCESO)),
        ("la tecla S: «cambiado»", (250, 17), Suceso::Tecla(31)),
        ("Enter: «aceptar»", (250, 17), Suceso::Tecla(codigo::ENTER)),
        ("clic al principio", (16, 17), Suceso::Clic),
        ("arrastrar: selecciona", (60, 17), Suceso::Movio),
    ],
};

pub fn campo_casos() -> Vec<Caso> {
    let (x, y) = CAMPO.en;
    let con = move |w: i64, h: i64, c: rustgraph_entrada_texto::Campo, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = campo_con(x, y, w, h, &c);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const FOCO: &[(i64, i64, Suceso)] = &[(250, 17, Suceso::Clic), (250, 17, Suceso::Suelto)];
    const ELEGIR: &[(i64, i64, Suceso)] = &[(16, 17, Suceso::Clic), (60, 17, Suceso::Movio), (60, 17, Suceso::Suelto)];
    vec![
        caso("vacío y sin foco: el marcador", move |s, p| dibujar_todos(s, p, &con(300, 34, con_texto(""), &[]), &[])),
        caso("un clic: el foco y el cursor", move |s, p| dibujar_todos(s, p, &con(300, 34, con_texto("tapa lateral"), FOCO), &[])),
        caso("arrastrar: la selección", move |s, p| dibujar_todos(s, p, &con(300, 34, con_texto("tapa lateral"), ELEGIR), &[])),
        caso("Campo::poner_contrasena(true)", move |s, p| {
            let mut c = con_texto("secreto");
            let _ = c.poner_contrasena(true);
            dibujar_todos(s, p, &con(300, 34, c, FOCO), &[]);
        }),
        caso("Campo::poner_multilinea(true)", move |s, p| {
            let mut c = con_texto("una nota larga que se parte en renglones al llegar al borde");
            let _ = c.poner_multilinea(true);
            dibujar_todos(s, p, &con(300, 74, c, FOCO), &[]);
        }),
        caso("texto largo: se corre", move |s, p| dibujar_todos(s, p, &con(160, 34, con_texto("un texto que no entra en el campo"), FOCO), &[])),
        caso("en otro momento: el cursor apagado", move |s, p| {
            let mut d = con(300, 34, con_texto("tapa lateral"), FOCO);
            d.vuelta(&Entrada::en(0, 0, Suceso::Nada).en_momento(600_000_000), 0);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.acento verde (anillo y selección)", move |s, p| dibujar_todos(s, &verde(p), &con(300, 34, con_texto("tapa lateral"), ELEGIR), &[])),
    ]
}

// ── El campo de una línea ───────────────────────────────────────────────────

const ORDENES_LINEA: &[&str] = &["buscar", "aceptar"];

/// El campo de una línea (entidad 0) en (x, y), de `w` × 34, con el campo `c` (texto, modo).
fn linea_con(x: i64, y: i64, w: i64, c: &rustgraph_entrada_texto::linea::CampoLinea) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_LINEA, &[], |r| {
        r.agregar(widget::LINEA, "Buscar una pieza", en(x, y, w, 34), "buscar").unwrap();
        r.al(aviso::ACEPTAR, "aceptar").unwrap();
    });
    d.poner_linea(0, c).unwrap();
    d
}

fn linea_texto(t: &str) -> rustgraph_entrada_texto::linea::CampoLinea {
    let mut c = rustgraph_entrada_texto::linea::CampoLinea::nuevo();
    assert!(c.fijar(t));
    c
}

fn armar_linea(x: i64, y: i64) -> D {
    linea_con(x, y, 300, &linea_texto("cajón"))
}

pub const LINEA: Ficha = Ficha {
    archivo: "linea",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El campo de una línea",
    funciones: ORDENES_LINEA,
    armar: armar_linea,
    tam: (330, 100),
    en: (10, 13),
    pinta: ["", "la caja con su anillo, el texto (o sus puntos), el cursor y lo que se ve vacío (su etiqueta)", "", "", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 250, y + 17, Suceso::Clic);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((40, 80), (40, 17), 1), ((150, 80), (62, 20), 1)],
    vueltas: &[
        ("cargado: poner_texto(«cajón»)", (-12, -12), Suceso::Nada),
        ("clic: el foco", (250, 17), Suceso::Clic),
        ("espacio: «cambiado»", (250, 17), Suceso::Tecla(57)),
        ("la ñ (teclado latinoamericano)", (250, 17), Suceso::Tecla(39)),
        ("la tecla muerta ´: espera", (250, 17), Suceso::Tecla(26)),
        ("o: ´ + o = ó; «cambiado»", (250, 17), Suceso::Tecla(24)),
        ("Enter: «aceptar»", (250, 17), Suceso::Tecla(codigo::ENTER)),
        ("clic afuera: pierde el foco", (320, 90), Suceso::Clic),
    ],
};

pub fn linea_casos() -> Vec<Caso> {
    let (x, y) = LINEA.en;
    let con = move |w: i64, c: rustgraph_entrada_texto::linea::CampoLinea, foco: bool| {
        let mut d = linea_con(x, y, w, &c);
        if foco {
            vuelta(&mut d, x + 20, y + 17, Suceso::Clic);
        }
        d
    };
    vec![
        caso("vacío y sin foco: lo que se ve vacío", move |s, p| dibujar_todos(s, p, &con(300, linea_texto(""), false), &[])),
        caso("con el foco: anillo y cursor", move |s, p| dibujar_todos(s, p, &con(300, linea_texto("cajón de herrajes"), true), &[])),
        caso("acentos y eñes: «año, pestaña, ñandú»", move |s, p| dibujar_todos(s, p, &con(300, linea_texto("año, pestaña, ñandú"), true), &[])),
        caso("c.oculto = true: una clave", move |s, p| {
            let mut c = linea_texto("contraseña");
            c.oculto = true;
            dibujar_todos(s, p, &con(300, c, true), &[]);
        }),
        caso("texto largo: se corre", move |s, p| dibujar_todos(s, p, &con(160, linea_texto("un nombre de archivo bastante largo.nc"), true), &[])),
        caso("ojo CONTENIDO apagado", move |s, p| {
            let mut d = con(300, linea_texto("cajón"), true);
            assert!(d.encender(0, capa::CONTENIDO, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.acento verde (el anillo)", move |s, p| dibujar_todos(s, &verde(p), &con(300, linea_texto("cajón"), true), &[])),
    ]
}

// ── El diálogo que pide un texto ────────────────────────────────────────────

const ORDENES_PEDIR: &[&str] = &["renombrar", "cancelar", "cambio", "cerrar_archivo"];
const NOMBRE_NUEVO: &[&str] = &["El nombre nuevo del archivo:"];
const ACEPTAR_CANCELAR: &[(&str, &str)] = &[("Aceptar", "renombrar"), ("Cancelar", "cancelar")];

/// El diálogo que pide un texto (entidad 1) centrado en (x, y, 460, 240), abierto con
/// `inicial` escrito (todo elegido); detrás, un botón (entidad 0).
fn pedir_con(x: i64, y: i64, icono: u8, inicial: &str) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_PEDIR, &[], |r| {
        r.agregar(widget::BOTON, "Cerrar archivo", en(x + 20, y + 14, 150, 32), "cerrar_archivo").unwrap();
        r.agregar(widget::PEDIR, "Renombrar", en(x, y, 460, 240), "cambio").unwrap();
        for &(b, f) in ACEPTAR_CANCELAR {
            r.opcion(Opcion::nueva(b, f)).unwrap();
        }
        r.al(aviso::CERRAR, "cancelar").unwrap();
        if icono != 0 {
            r.icono(icono).unwrap();
        }
    });
    d.pedir_texto(1, NOMBRE_NUEVO[0], inicial).unwrap();
    d
}

fn armar_pedir(x: i64, y: i64) -> D {
    pedir_con(x, y, 0, "pieza.nc")
}

pub const PEDIR: Ficha = Ficha {
    archivo: "pedir",
    ent: 1,
    renglones: &NOMBRE_NUEVO,
    nombre: "El diálogo que pide un texto",
    funciones: ORDENES_PEDIR,
    armar: armar_pedir,
    tam: (480, 260),
    en: (10, 10),
    pinta: ["", "la caja, el ícono, el título, la «×», el texto, el campo (con el foco) y los botones", "su lugar oscurecido y la sombra de la caja", "el contorno de la caja", "la «×» y el botón bajo el puntero", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 259, y + 162, Suceso::Movio);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((20, 290), (30, 32), 1), ((90, 290), (150, 110), 1), ((160, 290), (377, 162), 1), ((230, 290), (5, 230), 2), ((300, 290), (100, 196), 3), ((370, 290), (259, 162), 4)],
    vueltas: &[
        ("abierto con pedir_texto: todo elegido", (-12, -12), Suceso::Nada),
        ("la tecla P: reemplaza; «cambiado»", (-12, -12), Suceso::Tecla(25)),
        ("la tecla E: «cambiado»", (-12, -12), Suceso::Tecla(18)),
        ("flecha izquierda: el cursor, no el botón", (-12, -12), Suceso::Tecla(codigo::IZQUIERDA)),
        ("clic al principio del campo", (40, 110), Suceso::Clic),
        ("arrastrar apretado: elige", (48, 110), Suceso::Movio),
        ("soltar: deja de elegir", (200, 110), Suceso::Suelto),
        ("Enter: «tocado» → «renombrar»", (200, 110), Suceso::Tecla(codigo::ENTER)),
    ],
};

pub fn pedir_casos() -> Vec<Caso> {
    use rustgraph_catalogo::icono;
    let (x, y) = PEDIR.en;
    let con = move |ic: u8, inicial: &str, pasos: &'static [(i64, i64, Suceso)]| {
        let mut d = pedir_con(x, y, ic, inicial);
        for &(px, py, su) in pasos {
            vuelta(&mut d, x + px, y + py, su);
        }
        d
    };
    const ESCRIBIR: &[(i64, i64, Suceso)] = &[(-12, -12, Suceso::Tecla(25)), (-12, -12, Suceso::Tecla(18)), (-12, -12, Suceso::Tecla(46)), (-12, -12, Suceso::Tecla(24))];
    const ELEGIR: &[(i64, i64, Suceso)] = &[(40, 110, Suceso::Clic), (70, 110, Suceso::Movio), (70, 110, Suceso::Suelto)];
    vec![
        caso("el de siempre: pedir_texto", move |s, p| dibujar_todos_con(s, p, &con(0, "pieza.nc", &[]), &[], &NOMBRE_NUEVO)),
        caso("vacío: abrir_dialogo", move |s, p| {
            let mut d = con(0, "pieza.nc", &[]);
            d.abrir_dialogo(1, NOMBRE_NUEVO[0]).unwrap();
            dibujar_todos_con(s, p, &d, &[], &NOMBRE_NUEVO);
        }),
        caso("escribir reemplaza lo elegido", move |s, p| dibujar_todos_con(s, p, &con(0, "pieza.nc", ESCRIBIR), &[], &NOMBRE_NUEVO)),
        caso("arrastrar: una parte elegida", move |s, p| dibujar_todos_con(s, p, &con(0, "pieza.nc", ELEGIR), &[], &NOMBRE_NUEVO)),
        caso("un nombre largo: se corre", move |s, p| dibujar_todos_con(s, p, &con(0, "tapa_lateral_izquierda_del_mueble_bajo_de_cocina_con_tres_cajones_v2.nc", &[]), &[], &NOMBRE_NUEVO)),
        caso("r.icono(icono::ADVERTENCIA)", move |s, p| dibujar_todos_con(s, p, &con(icono::ADVERTENCIA, "pieza.nc", &[]), &[], &NOMBRE_NUEVO)),
        caso("ojo SOMBRA apagado", move |s, p| {
            let mut d = con(0, "pieza.nc", &[]);
            assert!(d.encender(1, capa::SOMBRA, false));
            dibujar_todos_con(s, p, &d, &[], &NOMBRE_NUEVO);
        }),
        caso("p.acento verde (anillo, selección, marcado)", move |s, p| dibujar_todos_con(s, &verde(p), &con(0, "pieza.nc", &[]), &[], &NOMBRE_NUEVO)),
    ]
}

// ── El progreso ─────────────────────────────────────────────────────────────

/// El progreso (entidad 0) en (x, y), de `w` × `h`, de `min` a `max`, en `v`.
fn progreso_con(x: i64, y: i64, w: i64, h: i64, min: i64, max: i64, v: i64) -> D {
    let mut d = armar_con(&[], &[], |r| {
        r.agregar(widget::PROGRESO, "Calculando trayectorias", en(x, y, w, h), "").unwrap();
        r.rango(q(min), q(max)).unwrap();
    });
    assert!(d.poner_valor(0, q(v)));
    d
}

fn armar_progreso(x: i64, y: i64) -> D {
    progreso_con(x, y, 400, 8, 0, 100, 64)
}

pub const PROGRESO: Ficha = Ficha {
    archivo: "progreso",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El progreso",
    funciones: &[],
    armar: armar_progreso,
    tam: (430, 60),
    en: (15, 26),
    pinta: ["", "la barra entera y, en acento, el tramo hecho", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((120, 60), (100, 4), 1), ((320, 60), (330, 4), 1)],
    vueltas: &[
        ("cargado: r.rango y d.poner_valor(64)", (-12, -12), Suceso::Nada),
        ("el puntero encima: no hace nada", (200, 4), Suceso::Movio),
        ("un clic: tampoco; el valor lo pone la app", (200, 4), Suceso::Clic),
        ("soltar", (200, 4), Suceso::Suelto),
    ],
};

pub fn progreso_casos() -> Vec<Caso> {
    let (x, y) = PROGRESO.en;
    vec![
        caso("d.poner_valor(0)", move |s, p| dibujar_todos(s, p, &progreso_con(x, y, 400, 8, 0, 100, 0), &[])),
        caso("d.poner_valor(64)", move |s, p| dibujar_todos(s, p, &progreso_con(x, y, 400, 8, 0, 100, 64), &[])),
        caso("d.poner_valor(100)", move |s, p| dibujar_todos(s, p, &progreso_con(x, y, 400, 8, 0, 100, 100), &[])),
        caso("r.rango(10, 20) y 15", move |s, p| dibujar_todos(s, p, &progreso_con(x, y, 400, 8, 10, 20, 15), &[])),
        caso("más alto: 20 píxeles", move |s, p| dibujar_todos(s, p, &progreso_con(x, y - 6, 400, 20, 0, 100, 64), &[])),
        caso("3 de 1000: lo mínimo se ve", move |s, p| dibujar_todos(s, p, &progreso_con(x, y, 400, 8, 0, 1000, 3), &[])),
        caso("ojo CONTENIDO apagado", move |s, p| {
            let mut d = progreso_con(x, y, 400, 8, 0, 100, 64);
            assert!(d.encender(0, capa::CONTENIDO, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.acento verde", move |s, p| dibujar_todos(s, &verde(p), &progreso_con(x, y, 400, 8, 0, 100, 64), &[])),
    ]
}

// ── El divisor ──────────────────────────────────────────────────────────────

const ORDENES_DIVISOR: &[&str] = &["repartir"];

/// El divisor (entidad 0) que reparte (x, y, 400, 200): lado a lado (o acostado), con ese
/// mínimo y esa posición; sin nada a los lados.
fn divisor_con(x: i64, y: i64, acostado: bool, min: i64, pos: i64) -> D {
    divisor_y_lados(x, y, acostado, min, pos, false)
}

/// Lo mismo y, si `lados`, un panel en cada lado (`Lugar::Lado`) y un botón en el segundo.
fn divisor_y_lados(x: i64, y: i64, acostado: bool, min: i64, pos: i64, lados: bool) -> D {
    let mut d = armar_con(ORDENES_DIVISOR, &[], |r| {
        r.agregar(widget::DIVISOR, "", en(x, y, 400, 200), "repartir").unwrap();
        r.rango(q(min), q(1_000_000)).unwrap();
        r.valor(q(pos)).unwrap();
        if acostado {
            r.variante(rustgraph_catalogo::variante::HORIZONTAL).unwrap();
        }
        if lados {
            r.agregar(widget::PANEL, "Piezas", Lugar::Lado { de: 0, lado: 0 }, "").unwrap();
            r.agregar(widget::PANEL, "Vista", Lugar::Lado { de: 0, lado: 1 }, "").unwrap();
            r.agregar(widget::BOTON, "Ir", Lugar::Dentro { de: 2, ancho: q(56), alto: q(30) }, "").unwrap();
        }
    });
    vuelta(&mut d, 0, 0, Suceso::Nada);
    d
}

fn armar_divisor(x: i64, y: i64) -> D {
    divisor_y_lados(x, y, false, 80, 150, true)
}

pub const DIVISOR: Ficha = Ficha {
    archivo: "divisor",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El divisor",
    funciones: ORDENES_DIVISOR,
    armar: armar_divisor,
    tam: (430, 230),
    en: (15, 15),
    pinta: ["", "la raya (del color del fondo) y su línea del medio (del acento mientras se arrastra)", "", "", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 153, y + 100, Suceso::Clic);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((153, 230), (153, 150), 1)],
    vueltas: &[
        ("cargado: r.valor(150); un panel en cada lado", (-12, -12), Suceso::Nada),
        ("el puntero sobre la raya: nada", (153, 100), Suceso::Movio),
        ("clic en la raya: la toma", (153, 100), Suceso::Clic),
        ("moverse: la lleva; «cambiado»; los lados la siguen", (233, 100), Suceso::Movio),
        ("más allá: se para en el mínimo (el botón entra)", (390, 100), Suceso::Movio),
        ("soltar", (390, 100), Suceso::Suelto),
        ("moverse: ya no la lleva", (100, 100), Suceso::Movio),
        ("clic afuera de la raya: nada", (50, 100), Suceso::Clic),
    ],
};

pub fn divisor_casos() -> Vec<Caso> {
    let (x, y) = DIVISOR.en;
    let tomado = move |acostado: bool, min: i64, pos: i64| {
        let mut d = divisor_con(x, y, acostado, min, pos);
        let raya = d.partir_divisor(0).unwrap()[1];
        vuelta(&mut d, raya[0] + 1, raya[1] + 1, Suceso::Clic);
        d
    };
    vec![
        caso("lado a lado: r.valor(150)", move |s, p| dibujar_todos(s, p, &divisor_con(x, y, false, 80, 150), &[])),
        caso("Lugar::Lado: un panel en cada lado", move |s, p| dibujar_todos(s, p, &divisor_y_lados(x, y, false, 80, 150, true), &[])),
        caso("acostado, con sus lados", move |s, p| dibujar_todos(s, p, &divisor_y_lados(x, y, true, 70, 90, true), &[])),
        caso("variante HORIZONTAL: acostado", move |s, p| dibujar_todos(s, p, &divisor_con(x, y, true, 40, 80), &[])),
        caso("r.valor(300): otra posición", move |s, p| dibujar_todos(s, p, &divisor_con(x, y, false, 80, 300), &[])),
        caso("r.valor(390) con mínimo 80: se para en 314", move |s, p| dibujar_todos(s, p, &divisor_con(x, y, false, 80, 390), &[])),
        caso("tomado: la línea del acento", move |s, p| dibujar_todos(s, p, &tomado(false, 80, 150), &[])),
        caso("acostado y tomado", move |s, p| dibujar_todos(s, p, &tomado(true, 40, 80), &[])),
        caso("ojo CONTENIDO apagado", move |s, p| {
            let mut d = divisor_con(x, y, false, 80, 150);
            assert!(d.encender(0, capa::CONTENIDO, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.acento verde (tomado)", move |s, p| dibujar_todos(s, &verde(p), &tomado(false, 80, 150), &[])),
    ]
}

// ── El globo ────────────────────────────────────────────────────────────────

const ORDENES_GLOBO: &[&str] = &["abrir"];
const AYUDA: &str = "Abrir una carpeta (Ctrl+O)";

/// Un botón «Abrir» en (x + 20, y + 20, 120, 32) y, sobre el mismo lugar, el globo (entidad 1)
/// con `texto`.
fn globo_con(x: i64, y: i64, texto: &'static str) -> D {
    armar_con(ORDENES_GLOBO, &[], |r| {
        r.agregar(widget::BOTON, "Abrir", en(x + 20, y + 20, 120, 32), "abrir").unwrap();
        r.agregar(widget::GLOBO, texto, en(x + 20, y + 20, 120, 32), "").unwrap();
    })
}

/// Deja el puntero quieto en (px, py) lo suficiente: el globo aparece.
fn quieto(d: &mut D, px: i64, py: i64) {
    d.vuelta(&Entrada::en(px, py, Suceso::Movio).en_momento(1_000), 0);
    d.vuelta(&Entrada::en(px, py, Suceso::Nada).en_momento(1_000 + rustgraph_logica::globo::REPOSO_NS), 0);
}

fn armar_globo(x: i64, y: i64) -> D {
    globo_con(x, y, AYUDA)
}

pub const GLOBO: Ficha = Ficha {
    archivo: "globo",
    ent: 1,
    renglones: &SinRenglones,
    nombre: "El globo",
    funciones: ORDENES_GLOBO,
    armar: armar_globo,
    tam: (330, 130),
    en: (10, 10),
    pinta: ["", "el cartelito con su etiqueta, debajo del puntero (o arriba, si no entra)", "", "", "", "", ""],
    preparar: |d, x, y| quieto(d, x + 60, y + 36),
    marcas: &[((-40, -50), (0, 0), 0), ((150, 130), (90, 58), 1)],
    vueltas: &[
        ("cargado", (-12, -12), Suceso::Nada),
        ("el puntero llega al botón", (60, 36), Suceso::Movio),
        ("quieto 300 ms: todavía no", (60, 36), Suceso::Nada),
        ("quieto 600 ms: aparece", (60, 36), Suceso::Nada),
        ("se mueve: se va", (70, 36), Suceso::Movio),
        ("quieto 300 ms", (70, 36), Suceso::Nada),
        ("quieto 600 ms: aparece otra vez", (70, 36), Suceso::Nada),
        ("el puntero sale", (220, 100), Suceso::Movio),
    ],
};

pub fn globo_casos() -> Vec<Caso> {
    let (x, y) = GLOBO.en;
    let con = move |texto: &'static str, px: i64, py: i64| {
        let mut d = globo_con(x, y, texto);
        quieto(&mut d, x + px, y + py);
        d
    };
    vec![
        caso("el de siempre", move |s, p| dibujar_todos(s, p, &con(AYUDA, 60, 36), &[])),
        caso("su etiqueta: otro texto", move |s, p| dibujar_todos(s, p, &con("Guardar (Ctrl+S)", 60, 36), &[])),
        caso("un texto largo: en renglones", move |s, p| dibujar_todos(s, p, &con("Abre la carpeta de un proyecto: sus piezas, sus programas y sus herramientas quedan a mano en el árbol", 60, 36), &[])),
        caso("el puntero en otro punto: sale de ahí", move |s, p| dibujar_todos(s, p, &con(AYUDA, 135, 50), &[])),
        caso("sin quedarse quieto: nada", move |s, p| {
            let mut d = globo_con(x, y, AYUDA);
            vuelta(&mut d, x + 60, y + 36, Suceso::Movio);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("ojo CONTENIDO apagado", move |s, p| {
            let mut d = con(AYUDA, 60, 36);
            assert!(d.encender(1, capa::CONTENIDO, false));
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("se mueve un píxel: se va", move |s, p| {
            let mut d = con(AYUDA, 60, 36);
            d.vuelta(&Entrada::en(x + 61, y + 36, Suceso::Movio).en_momento(5_000), 0);
            dibujar_todos(s, p, &d, &[]);
        }),
        caso("p.fondo: otro color", move |s, p| dibujar_todos(s, &Paleta { fondo: Rgb::new(40, 60, 90), ..*p }, &con(AYUDA, 60, 36), &[])),
    ]
}

// ── La vista ────────────────────────────────────────────────────────────────

const ORDENES_VISTA: &[&str] = &["al_editor", "otro"];
const CODIGO: &[u8] = b"fn main() {\n    let piezas = 3;\n    for i in 0..piezas {\n        cortar(i);\n    }\n}\n";

/// Un editor con su memoria (de por vida: es un ejemplo).
fn editor_de_muestra() -> rustgraph_editor::Editor<'static> {
    let m: &'static mut [u8] = Box::leak(vec![0u8; rustgraph_editor::bytes_memoria(4096)].into_boxed_slice());
    let mut e = rustgraph_editor::Editor::nuevo(m).unwrap();
    e.cargar(CODIGO).unwrap();
    e.poner_lenguaje(&rustgraph_editor::lenguaje::RUST);
    e
}

/// Una terminal con algo escrito.
fn terminal_de_muestra() -> rustgraph_terminal::Terminal<'static> {
    use rustgraph_terminal::{celdas_memoria, Terminal, CELDA_VACIA};
    let c: &'static mut [rustgraph_terminal::Celda] = Box::leak(vec![CELDA_VACIA; celdas_memoria(48, 10, 4)].into_boxed_slice());
    let mut t = Terminal::nueva(c, 48, 10).unwrap();
    t.recibir(b"\x1b[32m~/lincat\x1b[0m $ cargo test\r\ntest result: \x1b[32mok\x1b[0m. 980 passed\r\n\x1b[32m~/lincat\x1b[0m $ ");
    t
}

/// El contenido de la vista en las imágenes: un editor (la ficha es una constante: va en un
/// hilo, de por vida). En las vueltas recibe lo que le pasa la app.
struct ContenidoVista;
thread_local! {
    static EDITOR_VISTA: std::cell::RefCell<rustgraph_editor::Editor<'static>> = std::cell::RefCell::new(editor_de_muestra());
    static DIALOGO_ARCHIVOS: std::cell::RefCell<rustgraph_interfaz::archivos::DialogoArchivo<'static>> = std::cell::RefCell::new(dialogo_archivo(rustgraph_interfaz::archivos::ModoDialogo::Abrir));
}

/// El evento que da la app para un suceso de la vuelta (lo contrario de `Entrada::de_evento`).
fn evento_de(su: Suceso, x: i64, y: i64) -> Evento {
    let p = Point2D::new(x as i32, y as i32);
    match su {
        Suceso::Nada => Evento::Nulo,
        Suceso::Movio => Evento::MouseMove(p),
        Suceso::Clic => Evento::MouseClick(p),
        Suceso::Suelto => Evento::MouseSuelto(p),
        Suceso::ClicDerecho => Evento::MouseAuxClick(p),
        Suceso::ClicMedio => Evento::MouseMedio(p),
        Suceso::Rueda(r) => Evento::Rueda(r),
        Suceso::Tecla(k) => Evento::TeclaPresionada(k),
        Suceso::TeclaSuelta(k) => Evento::TeclaLiberada(k),
    }
}

/// Deja el módulo de una vista como al principio.
fn reiniciar_contenido(w: Option<u8>) {
    match w {
        Some(widget::VISTA) => EDITOR_VISTA.with(|e| *e.borrow_mut() = editor_de_muestra()),
        Some(widget::ARCHIVOS) => DIALOGO_ARCHIVOS.with(|a| *a.borrow_mut() = dialogo_archivo(rustgraph_interfaz::archivos::ModoDialogo::Abrir)),
        _ => {}
    }
}

/// Lo que hace la app en la función del aviso «entrada»: le pasa el evento a su módulo (y
/// cierra el diálogo de archivos cuando contesta).
fn pasar_al_contenido(d: &mut D, e: u8, funcion: &str, ev: &Evento) {
    let l = d.lugar(e).unwrap();
    let r = Rect::new(l[0] as i32, l[1] as i32, l[2] as u32, l[3] as u32);
    match funcion {
        "al_editor" => EDITOR_VISTA.with(|ed| {
            let mut ed = ed.borrow_mut();
            ed.procesar(ev, r);
            ed.poner_foco(d.tiene_foco(e));
        }),
        "al_dialogo" => {
            if DIALOGO_ARCHIVOS.with(|a| a.borrow_mut().procesar(ev, r).1.is_some()) {
                assert!(d.abrir_archivos(e, false));
            }
        }
        _ => {}
    }
}

impl Renglones for ContenidoVista {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        EDITOR_VISTA.with(|e| e.borrow_mut().dibujar(s, p, r, 0));
    }
}

/// Una terminal como contenido (para «qué tocar»).
struct ContenidoTerminal(std::cell::RefCell<rustgraph_terminal::Terminal<'static>>);

impl Renglones for ContenidoTerminal {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        self.0.borrow().dibujar(s, p, r, &Fuente::MONO);
    }
}

/// La vista (entidad 0) en (x, y, w, h) y un botón al lado (entidad 1).
fn vista_con(x: i64, y: i64, w: i64, h: i64) -> D {
    use rustgraph_catalogo::aviso;
    armar_con(ORDENES_VISTA, &[], |r| {
        r.agregar(widget::VISTA, "Editor", en(x, y, w, h), "").unwrap();
        r.al(aviso::ENTRADA, "al_editor").unwrap();
        r.agregar(widget::BOTON, "Otro", en(x + w + 10, y, 80, 32), "otro").unwrap();
    })
}

fn armar_vista(x: i64, y: i64) -> D {
    vista_con(x, y, 380, 150)
}

pub const VISTA: Ficha = Ficha {
    archivo: "vista",
    ent: 0,
    renglones: &ContenidoVista,
    nombre: "La vista",
    funciones: ORDENES_VISTA,
    armar: armar_vista,
    tam: (500, 175),
    en: (10, 12),
    pinta: ["", "su contenido, que dibuja su módulo (el editor, la terminal) en su lugar", "", "", "", "", ""],
    preparar: |d, x, y| {
        vuelta(d, x + 100, y + 40, Suceso::Clic);
    },
    marcas: &[((-40, -50), (0, 0), 0), ((200, 175), (200, 100), 1)],
    vueltas: &[
        ("cargado", (-12, -12), Suceso::Nada),
        ("el puntero encima: «entrada»", (100, 40), Suceso::Movio),
        ("clic: el foco; «entrada»", (100, 40), Suceso::Clic),
        ("soltar: «entrada»", (100, 40), Suceso::Suelto),
        ("una tecla con el foco: «entrada»", (100, 40), Suceso::Tecla(30)),
        ("Tab: es del contenido", (100, 40), Suceso::Tecla(codigo::TAB)),
        ("clic en el botón: pierde el foco", (420, 16), Suceso::Clic),
        ("una tecla sin el foco: nada", (420, 16), Suceso::Tecla(30)),
    ],
};

pub fn vista_casos() -> Vec<Caso> {
    let (x, y) = VISTA.en;
    vec![
        caso("con el foco: el editor", move |s, p| {
            let mut d = vista_con(x, y, 380, 150);
            vuelta(&mut d, x + 100, y + 40, Suceso::Clic);
            let mut e = editor_de_muestra();
            e.poner_foco(true);
            let c = ContenidoEditor(std::cell::RefCell::new(e));
            dibujar_todos_con(s, p, &d, &[], &c);
        }),
        caso("sin el foco", move |s, p| {
            let c = ContenidoEditor(std::cell::RefCell::new(editor_de_muestra()));
            dibujar_todos_con(s, p, &vista_con(x, y, 380, 150), &[], &c);
        }),
        caso("otro módulo: la terminal", move |s, p| {
            let c = ContenidoTerminal(std::cell::RefCell::new(terminal_de_muestra()));
            dibujar_todos_con(s, p, &vista_con(x, y, 380, 150), &[], &c);
        }),
        caso("su lugar: más chica", move |s, p| {
            let c = ContenidoEditor(std::cell::RefCell::new(editor_de_muestra()));
            dibujar_todos_con(s, p, &vista_con(x, y, 240, 90), &[], &c);
        }),
        caso("ojo CONTENIDO apagado", move |s, p| {
            let mut d = vista_con(x, y, 380, 150);
            assert!(d.encender(0, capa::CONTENIDO, false));
            let c = ContenidoEditor(std::cell::RefCell::new(editor_de_muestra()));
            dibujar_todos_con(s, p, &d, &[], &c);
        }),
        caso("p.acento verde (el cursor, lo elegido)", move |s, p| {
            let mut e = editor_de_muestra();
            e.poner_foco(true);
            let c = ContenidoEditor(std::cell::RefCell::new(e));
            dibujar_todos_con(s, &verde(p), &vista_con(x, y, 380, 150), &[], &c);
        }),
    ]
}

/// Un editor como contenido (para «qué tocar»).
struct ContenidoEditor(std::cell::RefCell<rustgraph_editor::Editor<'static>>);

impl Renglones for ContenidoEditor {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        self.0.borrow_mut().dibujar(s, p, r, 0);
    }
}

// ── El diálogo de archivos ──────────────────────────────────────────────────

const ORDENES_ARCHIVOS: &[&str] = &["abrir", "al_dialogo"];

/// Una carpeta de ejemplo con programas.
fn carpeta_de_muestra() -> String {
    let d = format!("{}/programas", std::env::temp_dir().display());
    let _ = std::fs::create_dir_all(format!("{d}/Puertas"));
    let _ = std::fs::create_dir_all(format!("{d}/Cajones"));
    for f in ["tapa.nc", "lateral.nc", "fondo.nc", "notas.txt"] {
        let _ = std::fs::write(format!("{d}/{f}"), b"G0 X0\n");
    }
    d
}

fn dialogo_archivo(modo: rustgraph_interfaz::archivos::ModoDialogo) -> rustgraph_interfaz::archivos::DialogoArchivo<'static> {
    use rustgraph_interfaz::archivos::{DialogoArchivo, Entrada as Fila, BANCO_NOMBRES, MAX_ENTRADAS};
    let titulo = match modo {
        rustgraph_interfaz::archivos::ModoDialogo::Abrir => "Abrir programa",
        rustgraph_interfaz::archivos::ModoDialogo::Guardar => "Guardar programa",
        rustgraph_interfaz::archivos::ModoDialogo::Carpeta => "Elegir la carpeta del proyecto",
    };
    let mut a = DialogoArchivo::nuevo(modo, titulo, Vec::leak(vec![0u8; BANCO_NOMBRES]), Vec::leak(vec![Fila::default(); MAX_ENTRADAS]));
    a.extensiones = &["nc"];
    let carpeta = carpeta_de_muestra();
    assert!(a.agregar_lugar("Programas", carpeta.as_bytes()));
    assert!(a.agregar_lugar("Puertas", format!("{carpeta}/Puertas").as_bytes()));
    assert!(a.agregar_lugar("Raíz", b"/"));
    let _ = a.abrir_en(carpeta.as_bytes());
    a
}

struct ContenidoArchivos;

impl Renglones for ContenidoArchivos {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        DIALOGO_ARCHIVOS.with(|a| a.borrow_mut().dibujar(s, p, r));
    }
}

struct ContenidoArchivo(std::cell::RefCell<rustgraph_interfaz::archivos::DialogoArchivo<'static>>);

impl Renglones for ContenidoArchivo {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn dibujar_vista(&self, _e: u8, s: &Surface, p: &Paleta, r: Rect) {
        self.0.borrow_mut().dibujar(s, p, r);
    }
}

/// Un botón (entidad 0) y el diálogo de archivos (entidad 1) en (x, y, 560, 340), abierto.
fn archivos_con(x: i64, y: i64) -> D {
    use rustgraph_catalogo::aviso;
    let mut d = armar_con(ORDENES_ARCHIVOS, &[], |r| {
        r.agregar(widget::BOTON, "Abrir…", en(x + 10, y + 10, 100, 30), "abrir").unwrap();
        r.agregar(widget::ARCHIVOS, "Abrir programa", en(x, y, 560, 340), "").unwrap();
        r.al(aviso::ENTRADA, "al_dialogo").unwrap();
    });
    assert!(d.abrir_archivos(1, true));
    d
}

pub const ARCHIVOS: Ficha = Ficha {
    archivo: "archivos",
    ent: 1,
    renglones: &ContenidoArchivos,
    nombre: "El diálogo de archivos",
    funciones: ORDENES_ARCHIVOS,
    armar: archivos_con,
    tam: (580, 360),
    en: (10, 10),
    pinta: ["", "su contenido, que dibuja su módulo (la caja, los lugares, la carpeta, la lista, el nombre)", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -50), (0, 0), 0), ((280, 360), (280, 200), 1)],
    vueltas: &[
        ("abierto con abrir_archivos", (-12, -12), Suceso::Nada),
        ("el puntero: «entrada»", (300, 150), Suceso::Movio),
        ("clic en un archivo: es suyo, lo elige", (240, 162), Suceso::Clic),
        ("flecha abajo: «entrada», elige el siguiente", (240, 162), Suceso::Tecla(codigo::ABAJO)),
        ("Tab: suyo, no pasa el foco", (20, 20), Suceso::Tecla(codigo::TAB)),
        ("Escape: «entrada»; contesta Cancelar y la app lo cierra", (20, 20), Suceso::Tecla(codigo::ESC)),
        ("cerrado: el clic es del botón de abajo", (20, 20), Suceso::Clic),
    ],
};

pub fn archivos_casos() -> Vec<Caso> {
    use rustgraph_interfaz::archivos::ModoDialogo;
    let (x, y) = ARCHIVOS.en;
    let con = move |modo: ModoDialogo| ContenidoArchivo(std::cell::RefCell::new(dialogo_archivo(modo)));
    vec![
        caso("ModoDialogo::Abrir", move |s, p| dibujar_todos_con(s, p, &archivos_con(x, y), &[], &con(ModoDialogo::Abrir))),
        caso("ModoDialogo::Guardar", move |s, p| dibujar_todos_con(s, p, &archivos_con(x, y), &[], &con(ModoDialogo::Guardar))),
        caso("ModoDialogo::Carpeta", move |s, p| dibujar_todos_con(s, p, &archivos_con(x, y), &[], &con(ModoDialogo::Carpeta))),
        caso("cerrado: abrir_archivos(e, false)", move |s, p| {
            let mut d = archivos_con(x, y);
            assert!(d.abrir_archivos(1, false));
            dibujar_todos_con(s, p, &d, &[], &con(ModoDialogo::Abrir));
        }),
        caso("p.acento verde", move |s, p| dibujar_todos_con(s, &verde(p), &archivos_con(x, y), &[], &con(ModoDialogo::Abrir))),
    ]
}

/// Todas las fichas.
pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    todas(dir, p, sufijo, &ETIQUETA, &etiqueta_casos());
    todas(dir, p, sufijo, &CASILLA, &casilla_casos());
    todas(dir, p, sufijo, &DESLIZADOR, &deslizador_casos());
    todas(dir, p, sufijo, &DESPLEGABLE, &desplegable_casos());
    todas(dir, p, sufijo, &MENU, &menu_casos());
    todas(dir, p, sufijo, &PANEL, &panel_casos());
    todas(dir, p, sufijo, &VENTANA, &ventana_casos());
    todas(dir, p, sufijo, &GRILLA, &grilla_casos());
    todas(dir, p, sufijo, &DESPLAZABLE, &desplazable_casos());
    todas(dir, p, sufijo, &CONTEXTUAL, &contextual_casos());
    todas(dir, p, sufijo, &BARRA, &barra_casos());
    todas(dir, p, sufijo, &HERRAMIENTAS, &herramientas_casos());
    todas(dir, p, sufijo, &PESTANAS, &pestanas_casos());
    todas(dir, p, sufijo, &LISTA, &lista_casos());
    todas(dir, p, sufijo, &ARBOL, &arbol_casos());
    todas(dir, p, sufijo, &DIALOGO, &dialogo_casos());
    todas(dir, p, sufijo, &CAMPO, &campo_casos());
    todas(dir, p, sufijo, &PEDIR, &pedir_casos());
    todas(dir, p, sufijo, &PROGRESO, &progreso_casos());
    todas(dir, p, sufijo, &DIVISOR, &divisor_casos());
    todas(dir, p, sufijo, &GLOBO, &globo_casos());
    todas(dir, p, sufijo, &VISTA, &vista_casos());
    todas(dir, p, sufijo, &ARCHIVOS, &archivos_casos());
    todas(dir, p, sufijo, &LINEA, &linea_casos());
}
