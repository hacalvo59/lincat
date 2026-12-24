//! Las fichas de la familia «mostrar un valor»: el medidor de arco, la barra de nivel, el
//! indicador y el vúmetro; y las de «mostrar datos»: el gráfico que corre y la dona. Cada uno con las cuatro imágenes de siempre (su tensor, sus capas,
//! sus vueltas y qué se puede tocar, donde se ve qué pasa al cambiar el número) y su imagen
//! explotada (las capas como placas numeradas).

use super::explosion;
use super::tensores::{caso, todas, verde, Caso, Ficha, D, Rel};
use super::*;
use rustgraph_catalogo::{capa, widget};
use rustgraph_interfaz::capas::{dibujar_todos, dibujar_todos_con, Renglones, SinRenglones};
use rustgraph_interfaz::graficos::Serie;
use rustgraph_interfaz::medidores::luz;
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{Aplicacion, Dir, Director, Lugar, Opcion, Suceso, TensorWidget};

fn q(v: i64) -> Q64 {
    Q64::de_entero(v)
}

fn en(x: i64, y: i64, w: i64, h: i64) -> Lugar {
    Lugar::En([q(x), q(y), q(w), q(h)])
}

/// El texto que da la app en los casos con `titulo_de("dicho")`.
const DICHO: [&str; 1] = ["38,2 %"];

/// Un medidor de la familia: el widget `w` («etiqueta») en `l`, con su rango, su valor y, si
/// `dicho`, el número escrito por la app (`titulo_de`).
fn con(w: u8, etiqueta: &'static str, l: [i64; 4], rango: Option<(i64, i64)>, v: i64, dicho: bool) -> D {
    let mut r = Rel::nueva();
    r.agregar(w, etiqueta, en(l[0], l[1], l[2], l[3]), "").unwrap();
    if let Some((min, max)) = rango {
        r.rango(q(min), q(max)).unwrap();
    }
    if dicho {
        r.titulo_de("dicho").unwrap();
    }
    let r: &'static Rel = Box::leak(Box::new(r));
    let textos: &'static [&'static str] = if dicho { &["dicho"] } else { &[] };
    let app = Aplicacion { funciones: &[], condiciones: &[], textos, paneles: &[], pantalla: [q(1200), q(900)] };
    let mut d = Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga");
    assert!(d.poner_valor(0, q(v)), "el valor {v}");
    d
}

/// Dibuja el director con los textos de la app (el «38,2 %» si lo usa).
fn pintar(s: &Surface, p: &Paleta, d: &D, dicho: bool) {
    dibujar_todos(s, p, d, if dicho { &DICHO } else { &[] });
}

/// Con el ojo `ojo` apagado.
fn sin(mut d: D, ojo: u8) -> D {
    assert!(d.encender(0, ojo, false));
    d
}

/// Las vueltas de todos: no hacen nada con el ratón; el valor lo pone la app.
const VUELTAS: &[(&str, (i64, i64), Suceso)] = &[
    ("cargado: d.poner_valor(64)", (-12, -12), Suceso::Nada),
    ("el puntero encima: no hace nada", (40, 40), Suceso::Movio),
    ("un clic: tampoco; el valor lo pone la app", (40, 40), Suceso::Clic),
    ("soltar", (40, 40), Suceso::Suelto),
];

// ── El medidor de arco ──────────────────────────────────────────────────────

const L_MEDIDOR: (i64, i64) = (150, 170);

fn armar_medidor(x: i64, y: i64) -> D {
    con(widget::MEDIDOR, "CARGA", [x, y, L_MEDIDOR.0, L_MEDIDOR.1], None, 64, false)
}

pub const MEDIDOR: Ficha = Ficha {
    archivo: "medidor",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El medidor de arco",
    funciones: &[],
    armar: armar_medidor,
    tam: (200, 200),
    en: (25, 15),
    pinta: ["", "el arco apagado, el tramo hecho del acento, el número y la etiqueta", "", "", "", "el resplandor del tramo hecho", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((-40, 110), (6, 90), 1), ((-40, 30), (22, 40), 5)],
    vueltas: VUELTAS,
};

fn medidor_casos() -> Vec<Caso> {
    let (x, y) = MEDIDOR.en;
    let l = [x, y, L_MEDIDOR.0, L_MEDIDOR.1];
    let m = move |v: i64| con(widget::MEDIDOR, "CARGA", l, None, v, false);
    vec![
        caso("d.poner_valor(0)", move |s, p| pintar(s, p, &m(0), false)),
        caso("d.poner_valor(25)", move |s, p| pintar(s, p, &m(25), false)),
        caso("d.poner_valor(64)", move |s, p| pintar(s, p, &m(64), false)),
        caso("d.poner_valor(100)", move |s, p| pintar(s, p, &m(100), false)),
        caso("r.rango(0, 400) y 300", move |s, p| pintar(s, p, &con(widget::MEDIDOR, "CARGA", l, Some((0, 400)), 300, false), false)),
        caso("r.titulo_de(\"dicho\"): «38,2 %»", move |s, p| pintar(s, p, &con(widget::MEDIDOR, "CARGA", l, None, 38, true), true)),
        caso("ojo BRILLO apagado (CNC)", move |s, p| pintar(s, p, &sin(m(64), capa::BRILLO), false)),
        caso("ojo CONTENIDO apagado: solo el brillo", move |s, p| pintar(s, p, &sin(m(64), capa::CONTENIDO), false)),
        caso("sin etiqueta", move |s, p| pintar(s, p, &con(widget::MEDIDOR, "", l, None, 64, false), false)),
        caso("chico: 90 × 100 (letra negrita)", move |s, p| pintar(s, p, &con(widget::MEDIDOR, "CARGA", [x + 30, y + 30, 90, 100], None, 64, false), false)),
        caso("p.acento verde", move |s, p| pintar(s, &verde(p), &m(64), false)),
    ]
}

// ── La barra de nivel ───────────────────────────────────────────────────────

fn armar_nivel(x: i64, y: i64) -> D {
    con(widget::NIVEL, "", [x, y, 24, 150], None, 64, false)
}

pub const NIVEL: Ficha = Ficha {
    archivo: "nivel",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La barra de nivel",
    funciones: &[],
    armar: armar_nivel,
    tam: (200, 190),
    en: (88, 20),
    pinta: ["", "el riel, lo lleno del acento (de abajo hacia arriba) y una raya en cada cuarto", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((-40, 130), (12, 130), 1), ((-40, 40), (12, 38), 1)],
    vueltas: VUELTAS,
};

fn nivel_casos() -> Vec<Caso> {
    let (x, y) = NIVEL.en;
    let n = move |v: i64| con(widget::NIVEL, "", [x, y, 24, 150], None, v, false);
    vec![
        caso("d.poner_valor(0)", move |s, p| pintar(s, p, &n(0), false)),
        caso("d.poner_valor(25)", move |s, p| pintar(s, p, &n(25), false)),
        caso("d.poner_valor(64)", move |s, p| pintar(s, p, &n(64), false)),
        caso("d.poner_valor(100)", move |s, p| pintar(s, p, &n(100), false)),
        caso("r.rango(200, 600) y 420 (°C × 10)", move |s, p| pintar(s, p, &con(widget::NIVEL, "", [x, y, 24, 150], Some((200, 600)), 420, false), false)),
        caso("ancha: 40 de ancho", move |s, p| pintar(s, p, &con(widget::NIVEL, "", [x - 8, y, 40, 150], None, 64, false), false)),
        caso("acostada: se llena a la derecha", move |s, p| pintar(s, p, &con(widget::NIVEL, "", [10, 90, 180, 10], None, 64, false), false)),
        caso("ojo CONTENIDO apagado", move |s, p| pintar(s, p, &sin(n(64), capa::CONTENIDO), false)),
        caso("p.acento verde", move |s, p| pintar(s, &verde(p), &n(64), false)),
    ]
}

// ── El indicador ────────────────────────────────────────────────────────────

fn armar_indicador(x: i64, y: i64) -> D {
    con(widget::INDICADOR, "Marcha", [x, y, 130, 22], None, luz::ENCENDIDA, false)
}

pub const INDICADOR: Ficha = Ficha {
    archivo: "indicador",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El indicador",
    funciones: &[],
    armar: armar_indicador,
    tam: (200, 70),
    en: (30, 24),
    pinta: ["", "la luz (apagada, del acento o de la falla), su brillito y lo que dice al lado", "", "", "", "el resplandor de la luz encendida", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((40, 60), (11, 11), 1), ((110, 60), (70, 11), 1), ((-40, 50), (-6, 18), 5)],
    vueltas: VUELTAS,
};

fn indicador_casos() -> Vec<Caso> {
    let (x, y) = INDICADOR.en;
    let i = move |v: i64| con(widget::INDICADOR, "Marcha", [x, y, 130, 22], None, v, false);
    vec![
        caso("d.poner_valor(0): apagada", move |s, p| pintar(s, p, &i(luz::APAGADA), false)),
        caso("d.poner_valor(1): encendida", move |s, p| pintar(s, p, &i(luz::ENCENDIDA), false)),
        caso("d.poner_valor(2): en falla", move |s, p| pintar(s, p, &i(luz::FALLA), false)),
        caso("r.titulo_de(\"dicho\"): lo dice la app", move |s, p| pintar(s, p, &con(widget::INDICADOR, "Marcha", [x, y, 130, 22], None, 1, true), true)),
        caso("chica: 14 de alto", move |s, p| pintar(s, p, &con(widget::INDICADOR, "Marcha", [x, y + 4, 130, 14], None, 1, false), false)),
        caso("ojo BRILLO apagado (CNC)", move |s, p| pintar(s, p, &sin(i(luz::ENCENDIDA), capa::BRILLO), false)),
        caso("ojo CONTENIDO apagado: solo el brillo", move |s, p| pintar(s, p, &sin(i(luz::ENCENDIDA), capa::CONTENIDO), false)),
        caso("p.acento verde", move |s, p| pintar(s, &verde(p), &i(luz::ENCENDIDA), false)),
    ]
}

// ── El vúmetro ──────────────────────────────────────────────────────────────

const L_VUMETRO: (i64, i64) = (240, 160);

fn armar_vumetro(x: i64, y: i64) -> D {
    con(widget::VUMETRO, "mm/s RMS", [x, y, L_VUMETRO.0, L_VUMETRO.1], None, 64, false)
}

pub const VUMETRO: Ficha = Ficha {
    archivo: "vumetro",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "El vúmetro",
    funciones: &[],
    armar: armar_vumetro,
    tam: (280, 190),
    en: (20, 15),
    pinta: ["", "la cara, la escala con sus rayas (el último cuarto de peligro), la aguja, el número y la etiqueta", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((-40, 60), (40, 60), 1), ((270, 20), (205, 50), 1)],
    vueltas: VUELTAS,
};

fn vumetro_casos() -> Vec<Caso> {
    let (x, y) = VUMETRO.en;
    let l = [x, y, L_VUMETRO.0, L_VUMETRO.1];
    let v = move |n: i64| con(widget::VUMETRO, "mm/s RMS", l, None, n, false);
    vec![
        caso("d.poner_valor(0)", move |s, p| pintar(s, p, &v(0), false)),
        caso("d.poner_valor(50)", move |s, p| pintar(s, p, &v(50), false)),
        caso("d.poner_valor(64)", move |s, p| pintar(s, p, &v(64), false)),
        caso("d.poner_valor(90): en el peligro", move |s, p| pintar(s, p, &v(90), false)),
        caso("r.rango(0, 400) y 222", move |s, p| pintar(s, p, &con(widget::VUMETRO, "mm/s RMS", l, Some((0, 400)), 222, false), false)),
        caso("r.titulo_de(\"dicho\"): «38,2 %»", move |s, p| pintar(s, p, &con(widget::VUMETRO, "mm/s RMS", l, None, 38, true), true)),
        caso("más bajo: 240 × 110 (aguja más corta)", move |s, p| pintar(s, p, &con(widget::VUMETRO, "mm/s RMS", [x, y + 50, 240, 110], None, 64, false), false)),
        caso("ojo CONTENIDO apagado", move |s, p| pintar(s, p, &sin(v(64), capa::CONTENIDO), false)),
        caso("p.acento verde", move |s, p| pintar(s, &verde(p), &v(64), false)),
        caso("r.variante(DIGITAL) y 50: verde", move |s, p| pintar(s, p, &digital([x, y + 50, 240, 70], 50), false)),
        caso("DIGITAL y 80: llega al amarillo", move |s, p| pintar(s, p, &digital([x, y + 50, 240, 70], 80), false)),
        caso("DIGITAL y 100: a tope, rojo", move |s, p| pintar(s, p, &digital([x, y + 50, 240, 70], 100), false)),
        caso("DIGITAL parado (70 × 170) y 72", move |s, p| pintar(s, p, &digital([x + 85, y, 70, 170], 72), false)),
    ]
}

/// Un vúmetro digital en `l` con el valor `v`.
fn digital(l: [i64; 4], v: i64) -> D {
    let mut r = Rel::nueva();
    r.agregar(widget::VUMETRO, "nivel", en(l[0], l[1], l[2], l[3]), "").unwrap();
    r.variante(rustgraph_catalogo::variante::DIGITAL).unwrap();
    let r: &'static Rel = Box::leak(Box::new(r));
    let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(1200), q(900)] };
    let mut d = Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga");
    assert!(d.poner_valor(0, q(v)), "el valor {v}");
    d
}

// ── El gráfico que corre ────────────────────────────────────────────────────

/// Los valores de antes del ejemplo: una onda con ruido, siempre la misma.
const PUNTOS: [Q64; 90] = {
    let mut a = [Q64::CERO; 90];
    let mut i = 0;
    while i < 90 {
        let onda = (i as i64 * 7) % 40;
        let sube = if onda < 20 { onda } else { 40 - onda };
        let ruido = ((i as i64 * 37) % 13) - 6;
        a[i] = Q64::de_entero(35 + sube + ruido);
        i += 1;
    }
    a
};

/// Da la serie del ejemplo a la entidad 0, con los últimos `n` valores.
struct SerieFija(usize);

impl Renglones for SerieFija {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    fn serie(&self, e: u8) -> Option<Serie<'_>> {
        (e == 0).then_some(Serie { puntos: &PUNTOS, primero: 0, n: self.0 })
    }
}

static SERIE_LLENA: SerieFija = SerieFija(90);

const L_GRAFICO: (i64, i64) = (300, 150);

fn armar_grafico(x: i64, y: i64) -> D {
    con(widget::GRAFICO, "vibración", [x, y, L_GRAFICO.0, L_GRAFICO.1], None, PUNTOS[89].piso(), false)
}

pub const GRAFICO: Ficha = Ficha {
    archivo: "grafico",
    ent: 0,
    renglones: &SERIE_LLENA,
    nombre: "El gráfico que corre",
    funciones: &[],
    armar: armar_grafico,
    tam: (340, 180),
    en: (20, 15),
    pinta: ["", "la cara, las rayas de cada cuarto, la línea, el punto del último valor, la etiqueta y el número", "", "", "", "el velo bajo la línea", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((-40, 60), (20, 60), 1), ((330, 20), (290, 12), 1), ((-40, 130), (60, 130), 5)],
    vueltas: VUELTAS,
};

fn grafico_casos() -> Vec<Caso> {
    let (x, y) = GRAFICO.en;
    let l = [x, y, L_GRAFICO.0, L_GRAFICO.1];
    let g = move || armar_grafico(x, y);
    static DIEZ: SerieFija = SerieFija(10);
    static UNO: SerieFija = SerieFija(1);
    vec![
        caso("sin valores todavía", move |s, p| dibujar_todos(s, p, &g(), &[])),
        caso("llega el primero", move |s, p| dibujar_todos_con(s, p, &g(), &[], &UNO)),
        caso("diez valores: corren desde la derecha", move |s, p| dibujar_todos_con(s, p, &g(), &[], &DIEZ)),
        caso("el anillo lleno (90)", move |s, p| dibujar_todos_con(s, p, &g(), &[], &SERIE_LLENA)),
        caso("r.rango(0, 400): los mismos, más abajo", move |s, p| dibujar_todos_con(s, p, &con(widget::GRAFICO, "vibración", l, Some((0, 400)), 60, false), &[], &SERIE_LLENA)),
        caso("r.titulo_de(\"dicho\"): «38,2 %»", move |s, p| dibujar_todos_con(s, p, &con(widget::GRAFICO, "vibración", l, None, 38, true), &DICHO, &SERIE_LLENA)),
        caso("ojo BRILLO apagado (CNC): sin velo", move |s, p| dibujar_todos_con(s, p, &sin(g(), capa::BRILLO), &[], &SERIE_LLENA)),
        caso("ojo CONTENIDO apagado: solo el velo", move |s, p| dibujar_todos_con(s, p, &sin(g(), capa::CONTENIDO), &[], &SERIE_LLENA)),
        caso("p.acento verde", move |s, p| dibujar_todos_con(s, &verde(p), &g(), &[], &SERIE_LLENA)),
    ]
}

// ── La dona ─────────────────────────────────────────────────────────────────

const L_DONA: (i64, i64) = (300, 130);

/// La dona del tiempo (cortando, moviéndose, parada) con lo que vale cada porción.
fn dona_con(l: [i64; 4], partes: &[i64], dicho: bool) -> D {
    let mut r = Rel::nueva();
    r.agregar(widget::DONA, "TIEMPO", en(l[0], l[1], l[2], l[3]), "").unwrap();
    for nombre in ["Cortando", "Moviéndose", "Parada", "Cambio", "Medición", "Otra"].iter().take(partes.len()) {
        r.opcion(Opcion::parte(nombre, "")).unwrap();
    }
    if dicho {
        r.titulo_de("dicho").unwrap();
    }
    let r: &'static Rel = Box::leak(Box::new(r));
    let textos: &'static [&'static str] = if dicho { &["dicho"] } else { &[] };
    let app = Aplicacion { funciones: &[], condiciones: &[], textos, paneles: &[], pantalla: [q(1200), q(900)] };
    let mut d = Director::cargar(r, &app, core::array::from_fn(|_| TensorWidget::nuevo())).expect("carga");
    for (k, &v) in partes.iter().enumerate() {
        assert!(d.poner_parte(0, k, q(v)));
    }
    d
}

fn armar_dona(x: i64, y: i64) -> D {
    dona_con([x, y, L_DONA.0, L_DONA.1], &[69, 23, 8], false)
}

pub const DONA: Ficha = Ficha {
    archivo: "dona",
    ent: 0,
    renglones: &SinRenglones,
    nombre: "La dona",
    funciones: &[],
    armar: armar_dona,
    tam: (340, 160),
    en: (20, 15),
    pinta: ["", "las porciones (cada una de su color, con un hueco entre ellas), el por ciento del medio y los nombres", "", "", "", "", ""],
    preparar: |_, _, _| {},
    marcas: &[((-40, -30), (0, 0), 0), ((-40, 65), (10, 65), 1), ((330, 150), (240, 90), 1)],
    vueltas: VUELTAS,
};

fn dona_casos() -> Vec<Caso> {
    let (x, y) = DONA.en;
    let l = [x, y, L_DONA.0, L_DONA.1];
    vec![
        caso("poner_parte: 69, 23 y 8", move |s, p| dibujar_todos(s, p, &dona_con(l, &[69, 23, 8], false), &[])),
        caso("mitad y mitad", move |s, p| dibujar_todos(s, p, &dona_con(l, &[1, 1], false), &[])),
        caso("una sola con algo: sin huecos", move |s, p| dibujar_todos(s, p, &dona_con(l, &[0, 5, 0], false), &[])),
        caso("todo en cero: el anillo apagado", move |s, p| dibujar_todos(s, p, &dona_con(l, &[0, 0, 0], false), &[])),
        caso("seis porciones (lo más que lleva)", move |s, p| dibujar_todos(s, p, &dona_con(l, &[30, 20, 15, 15, 12, 8], false), &[])),
        caso("r.titulo_de(\"dicho\"): «38,2 %»", move |s, p| dibujar_todos(s, p, &dona_con(l, &[69, 23, 8], true), &DICHO)),
        caso("angosta: sin lugar para los nombres", move |s, p| dibujar_todos(s, p, &dona_con([x + 85, y, 130, 130], &[69, 23, 8], false), &[])),
        caso("ojo CONTENIDO apagado", move |s, p| dibujar_todos(s, p, &sin(armar_dona(x, y), capa::CONTENIDO), &[])),
        caso("p.acento verde", move |s, p| dibujar_todos(s, &verde(p), &armar_dona(x, y), &[])),
    ]
}

// ── Explotados ──────────────────────────────────────────────────────────────

/// El widget explotado: sus capas como placas, con lo que guarda la capa 0 leído del tensor.
fn explotar(dir: &str, p: &Paleta, sufijo: &str, f: &Ficha, nombre: &str, tam: (u32, u32), en_placa: (i64, i64), wh: (u32, u32)) {
    let renglones = f.renglones;
    let d = (f.armar)(en_placa.0, en_placa.1);
    let t = d.tensor(0).unwrap();
    let r = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let (min, max) = t.rango();
    let datos = vec![
        format!("LUGAR (casillas 8-11) = {} {} {} {}", r[0], r[1], r[2], r[3]),
        format!("ACTIVAS (12) = {:08b}  (bit 7 = VIVO)", t.bits(c0::ACTIVAS) as u8),
        if f.archivo == "dona" {
            format!("PARTES (Contenido 9-11) = {} {} {}", t.parte(0).piso(), t.parte(1).piso(), t.parte(2).piso())
        } else {
            format!("VALOR = {}, de {} a {}", t.valor().piso(), min.piso(), max.piso())
        },
    ];
    let armar = f.armar;
    let dibujar = move |s: &Surface, p: &Paleta, sola: Option<u8>| {
        let mut d = armar(en_placa.0, en_placa.1);
        if let Some(c) = sola {
            for o in [capa::CONTENIDO, capa::BRILLO] {
                // El nivel y el vúmetro no tienen Brillo: encender una capa que no usa no pinta.
                assert!(d.encender(0, o, o == c));
            }
        }
        dibujar_todos_con(s, p, &d, &[], renglones);
    };
    let e = explosion::Explosion {
        archivo: f.archivo,
        nombre,
        tam,
        lugar: Rect::new(en_placa.0 as i32, en_placa.1 as i32, wh.0, wh.1),
        datos,
        pinta: f.pinta,
        dibujar: &dibujar,
    };
    explosion::explotado(dir, p, sufijo, &e);
}

/// Las fichas y los explotados de las dos familias.
pub fn todas_las_fichas(dir: &str, p: &Paleta, sufijo: &str) {
    todas(dir, p, sufijo, &MEDIDOR, &medidor_casos());
    todas(dir, p, sufijo, &NIVEL, &nivel_casos());
    todas(dir, p, sufijo, &INDICADOR, &indicador_casos());
    todas(dir, p, sufijo, &VUMETRO, &vumetro_casos());
    explotar(dir, p, sufijo, &MEDIDOR, "El medidor de arco", (260, 220), (55, 25), (L_MEDIDOR.0 as u32, L_MEDIDOR.1 as u32));
    explotar(dir, p, sufijo, &NIVEL, "La barra de nivel", (200, 200), (88, 25), (24, 150));
    explotar(dir, p, sufijo, &INDICADOR, "El indicador", (240, 90), (45, 34), (130, 22));
    explotar(dir, p, sufijo, &VUMETRO, "El vúmetro", (300, 200), (30, 20), (L_VUMETRO.0 as u32, L_VUMETRO.1 as u32));
    todas(dir, p, sufijo, &GRAFICO, &grafico_casos());
    todas(dir, p, sufijo, &DONA, &dona_casos());
    explotar(dir, p, sufijo, &GRAFICO, "El gráfico que corre", (340, 190), (20, 20), (L_GRAFICO.0 as u32, L_GRAFICO.1 as u32));
    explotar(dir, p, sufijo, &DONA, "La dona", (340, 170), (20, 20), (L_DONA.0 as u32, L_DONA.1 as u32));
}
