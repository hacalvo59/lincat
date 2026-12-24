//! Las imágenes del manual: cada widget de RustGraph dibujado en su PNG, con sus estados, sus
//! variantes de color y de efectos, y círculos numerados que el manual explica punto por punto.
//! Dibuja en memoria (sin pantalla) con el mismo código que usan las apps.
//!
//!     cargo run --release -p escritorio --example manual_widgets -- rustgraph/docs/por-dentro/img
//!
//! `tensores.rs`: cada widget del catálogo con su tensor (punto por punto, capa por capa, vuelta
//! por vuelta y qué se puede tocar). `medidores.rs`: lo mismo para la familia «mostrar un
//! valor», con su imagen explotada.
//!
//! Cada imagen sale en dos versiones: `nombre.png` (tema oscuro) y `nombre-claro.png`.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Icono, Paleta};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, FOCO, HOVER, NORMAL, PRESIONADO};
use rustgraph_texto::{dibujar_texto_con, Fuente};

mod explosion;
mod encendido;
mod fader;
mod luz_que_corre;
mod medidores;
mod robot;
mod tensores;

const SIEMPRE: u8 = NORMAL | HOVER | PRESIONADO | FOCO;

/// Un lienzo en memoria del tamaño pedido.
struct Lienzo {
    px: Vec<u32>,
    w: u32,
    h: u32,
}

impl Lienzo {
    fn nuevo(w: u32, h: u32, fondo: Rgb) -> Lienzo {
        let mut l = Lienzo { px: vec![0; (w * h) as usize], w, h };
        l.s().clear(fondo);
        l
    }
    fn s(&mut self) -> Surface {
        // SAFETY: `px` mide w × h y vive mientras se usa la vista (cada llamada la rehace).
        unsafe { Surface::new(self.px.as_mut_ptr(), self.w, self.h, self.w, 16, 8, 0) }
    }
    fn guardar(&mut self, dir: &str, nombre: &str) {
        let ruta = format!("{dir}/{nombre}.png");
        rustgraph_png::guardar_png(&ruta, self.w, self.h, &self.px).unwrap();
        println!("{ruta}");
    }
}

/// Un círculo naranja con el número `n`, unido con una raya al punto que explica.
fn marca(s: &Surface, p: &Paleta, (x, y): (i32, i32), (px, py): (i32, i32), n: u32) {
    let naranja = Rgb::new(245, 130, 30);
    linea(s, x, y, px, py, naranja);
    s.fill_rect(Rect::new(px - 2, py - 2, 5, 5), naranja);
    let r = 10;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                s.set_pixel(x + dx, y + dy, naranja);
            }
        }
    }
    let t = n.to_string();
    let f = Fuente::PEQUENA.negrita();
    let ancho = rustgraph_texto::ancho_texto_con(&t, &f) as i32;
    dibujar_texto_con(s, x - ancho / 2, y - 8, &t, &f, Rgb::new(16, 16, 16));
    let _ = p;
}

fn linea(s: &Surface, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb) {
    let pasos = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=pasos {
        s.set_pixel(x0 + (x1 - x0) * i / pasos, y0 + (y1 - y0) * i / pasos, c);
    }
}

/// Un rótulo chico (para nombrar estados y variantes).
fn rotulo(s: &Surface, p: &Paleta, x: i32, y: i32, t: &str) {
    dibujar_texto_con(s, x, y, t, &Fuente::PEQUENA, p.texto_tenue);
}

fn titulo(s: &Surface, p: &Paleta, x: i32, y: i32, t: &str) {
    dibujar_texto_con(s, x, y, t, &Fuente::NORMAL.negrita(), p.texto);
}

// ── Las imágenes ─────────────────────────────────────────────────────────────

fn caja_logica(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
    static CAJA: Relaciones<1, 4> = {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(rustgraph_catalogo::widget::CAJA, "", Lugar::BordeDerecho("P"), ""));
        declarar(r.opcion(Opcion::nueva("Explicar el código", "explicar")));
        declarar(r.opcion(Opcion::nueva("Revisar", "revisar").si("hay_codigo")));
        declarar(r.opcion(Opcion::nueva("Nueva conversación", "nueva").atajo("Ctrl+N")));
        declarar(r.opcion(Opcion::nueva("Cambiar de modelo", "modelo").atajo_de("modelo")));
        r
    };
    let q = Q64::de_entero;
    let app = Aplicacion { funciones: &["explicar", "revisar", "nueva", "modelo"], condiciones: &["hay_codigo"], textos: &["modelo"], paneles: &[("P", [q(0), q(40), q(760), q(300)])], pantalla: [q(760), q(360)] };
    let mut d = Director::cargar(&CAJA, &app, [TensorWidget::nuevo()]).expect("la caja carga");
    let textos = ["qwen 7b"];
    for (nombre, abierta) in [("escondida", false), ("abierta", true)] {
        if abierta {
            d.vuelta(&Entrada::en(750, 60, Suceso::Movio), 0);
            d.vuelta(&Entrada::en(640, 70, Suceso::Movio), 0);
        }
        let mut l = Lienzo::nuevo(760, 360, p.fondo);
        let s = l.s();
        s.fill_rect(Rect::new(0, 40, 760, 300), p.vista);
        titulo(&s, p, 20, 12, if abierta { "Caja del borde: abierta (sin «hay_codigo», «Revisar» queda apagada)" } else { "Caja del borde: escondida (solo la marca)" });
        rustgraph_interfaz::capas::dibujar(&s, p, &d, 0, &textos);
        if abierta {
            marca(&s, p, (420, 60), (545, 70), 1); // la opción bajo el puntero, resaltada
            marca(&s, p, (420, 130), (545, 100), 2); // deshabilitada por la condición
            marca(&s, p, (420, 230), (720, 158), 3); // el texto de la app como atajo
        } else {
            marca(&s, p, (690, 120), (752, 186), 1);
        }
        l.guardar(dir, &format!("caja-{nombre}{sufijo}"));
    }
}

/// La misma caja abierta con distintas capas encendidas: qué pone cada capa en la pantalla.
fn caja_capas(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_catalogo::capa;
    use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
    static CAJA: Relaciones<1, 3> = {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(rustgraph_catalogo::widget::CAJA, "", Lugar::BordeDerecho("P"), ""));
        declarar(r.opcion(Opcion::nueva("Explicar", "explicar")));
        declarar(r.opcion(Opcion::nueva("Revisar", "revisar")));
        declarar(r.opcion(Opcion::nueva("Nueva", "nueva").atajo("Ctrl+N")));
        r
    };
    let q = Q64::de_entero;
    let casos: [(&str, &[u8]); 6] = [
        ("1 todas: la de siempre", &[]),
        ("2 sin Sombra (capa 2)", &[capa::SOMBRA]),
        ("3 sin Borde (capa 3)", &[capa::BORDE]),
        ("4 sin Resaltado (capa 4)", &[capa::RESALTADO]),
        ("5 sin Contenido (capa 1)", &[capa::CONTENIDO]),
        ("6 CNC: solo Contenido", &[capa::SOMBRA, capa::BORDE, capa::RESALTADO]),
    ];
    let (cw, ch) = (300i32, 260i32);
    let mut l = Lienzo::nuevo(cw as u32 * 3, ch as u32 * 2 + 40, p.fondo);
    let s = l.s();
    titulo(&s, p, 20, 10, "La misma caja: cada capa encendida o apagada (el «ojo» de la capa)");
    for (i, (nombre, apagar)) in casos.iter().enumerate() {
        let (ox, oy) = ((i as i32 % 3) * cw, 40 + (i as i32 / 3) * ch);
        let panel = [q(ox as i64), q(oy as i64 + 24), q(cw as i64 - 10), q(ch as i64 - 30)];
        let app = Aplicacion { funciones: &["explicar", "revisar", "nueva"], condiciones: &[], textos: &[], paneles: &[("P", panel)], pantalla: [q(cw as i64 * 3), q(ch as i64 * 2 + 40)] };
        let mut d = Director::cargar(&CAJA, &app, [TensorWidget::nuevo()]).expect("la caja carga");
        let borde = (ox + cw - 14) as i64;
        d.vuelta(&Entrada::en(borde, (oy + ch / 2) as i64, Suceso::Movio), 0);
        let caja = d.tensor(0).unwrap().rect(rustgraph_logica::Dir::c0(rustgraph_logica::tensor::c0::LUGAR_X));
        d.vuelta(&Entrada::en((caja[0] + q(30)).piso(), (caja[1] + q(50)).piso(), Suceso::Movio), 0);
        for &c in *apagar {
            assert!(d.encender(0, c, false));
        }
        s.fill_rect(Rect::new(ox, oy + 24, cw as u32 - 10, ch as u32 - 30), p.vista);
        rotulo(&s, p, ox + 8, oy + 4, nombre);
        rustgraph_interfaz::capas::dibujar(&s, p, &d, 0, &[]);
    }
    l.guardar(dir, &format!("caja-capas{sufijo}"));
}

fn archivos(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_interfaz::archivos::{Entrada, BANCO_NOMBRES, MAX_ENTRADAS};
    use rustgraph_interfaz::{DialogoArchivo, ModoDialogo};
    // Una carpeta de ejemplo, siempre igual.
    let carpeta = std::env::temp_dir().join("rustgraph-manual-archivos");
    let _ = std::fs::remove_dir_all(&carpeta);
    std::fs::create_dir_all(carpeta.join("planos")).unwrap();
    std::fs::create_dir_all(carpeta.join("programas")).unwrap();
    for f in ["tapa.nc", "lateral.nc", "estante.nc", "notas.txt"] {
        std::fs::write(carpeta.join(f), b"").unwrap();
    }
    let mut nombres = vec![0u8; BANCO_NOMBRES];
    let mut entradas = vec![Entrada::default(); MAX_ENTRADAS];
    let mut d = DialogoArchivo::nuevo(ModoDialogo::Abrir, "Abrir programa", &mut nombres, &mut entradas);
    d.extensiones = &["nc"];
    assert!(d.agregar_lugar("Inicio", b"/home"));
    assert!(d.agregar_lugar("Raíz", b"/"));
    d.abrir_en(carpeta.to_str().unwrap().as_bytes()).unwrap();
    let mut l = Lienzo::nuevo(860, 520, p.escritorio);
    let s = l.s();
    d.dibujar(&s, p, Rect::new(0, 0, 860, 520));
    marca(&s, p, (60, 200), (40, 104), 1); // los lugares
    marca(&s, p, (150, 110), (186, 68), 2); // subir a la carpeta de arriba
    marca(&s, p, (400, 300), (260, 223), 3); // solo los .nc (notas.txt no se ve)
    marca(&s, p, (800, 90), (797, 30), 4); // el botón sugerido
    l.guardar(dir, &format!("dialogo-archivos{sufijo}"));
    let _ = std::fs::remove_dir_all(&carpeta);
}

fn editor_y_terminal(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_editor::{lenguaje, Editor, TipoMarca};
    use rustgraph_terminal::{celdas_memoria, Terminal, CELDA_VACIA};
    const CODIGO: &str = "//! Un programa en código W.\nuse motor::q64::Q64;\n\nfn main() {\n    let pieza = Pieza::nueva(400, 180, 18);\n    for agujero in pieza.agujeros() {\n        taladrar(agujero, Q64::de_entero(12));\n    }\n}\n";
    let mut memoria = vec![0u8; rustgraph_editor::bytes_memoria(16 * 1024)];
    let mut e = Editor::nuevo(&mut memoria).expect("la memoria alcanza");
    e.cargar(CODIGO.as_bytes()).unwrap();
    e.poner_lenguaje(&lenguaje::RUST);
    e.minimapa = true;
    e.marcar(6, TipoMarca::Marcador);
    e.ir_a_linea_columna(6, 9);
    e.poner_foco(true);
    let mut celdas = vec![CELDA_VACIA; celdas_memoria(110, 6, 10)];
    let mut term = Terminal::nueva(&mut celdas, 110, 6).unwrap();
    term.recibir(b"\x1b[32m~/lincat\x1b[0m $ cargo test\r\ntest result: \x1b[32mok\x1b[0m. 923 passed; 0 failed\r\n\x1b[32m~/lincat\x1b[0m $ ");
    let mut l = Lienzo::nuevo(860, 460, p.fondo);
    let s = l.s();
    e.dibujar(&s, p, Rect::new(0, 0, 860, 300), 0);
    term.dibujar(&s, p, Rect::new(0, 304, 860, 156), &Fuente::MONO);
    marca(&s, p, (30, 250), (4, 116), 1); // la marca del renglón (marcador)
    marca(&s, p, (90, 250), (54, 116), 2); // plegar el bloque
    marca(&s, p, (620, 160), (560, 116), 3); // el renglón del cursor
    marca(&s, p, (720, 60), (815, 14), 4); // el minimapa
    marca(&s, p, (560, 60), (462, 96), 5); // los colores del lenguaje
    marca(&s, p, (600, 380), (360, 336), 6); // la terminal con sus colores
    l.guardar(dir, &format!("editor-terminal{sufijo}"));
}

fn objeto_universal(dir: &str, p: &Paleta, sufijo: &str) {
    use escritorio::contenido::Contenido;
    use escritorio::objeto::{ObjetoUniversal, ACTIVO};
    let mut l = Lienzo::nuevo(760, 380, p.escritorio);
    let s = l.s();
    let atras = ObjetoUniversal::ventana(2, Rect::new(300, 130, 420, 220), "Inactiva (atrás)");
    atras.dibujar(&s, p, &Contenido::vacio());
    let mut activa = ObjetoUniversal::ventana(1, Rect::new(40, 40, 420, 240), "Activa (encima)");
    activa.poner_estado(ACTIVO, true);
    activa.dibujar(&s, p, &Contenido::vacio());
    marca(&s, p, (250, 20), (250, 62), 1); // la activa: título claro, encima
    marca(&s, p, (560, 110), (520, 153), 2); // la inactiva: título tenue
    marca(&s, p, (520, 30), (437, 63), 3); // minimizar y cerrar
    marca(&s, p, (200, 330), (300, 280), 4); // la sombra la separa de la de atrás
    l.guardar(dir, &format!("objeto-universal{sufijo}"));
}

// ── Cómo se arma, paso a paso ────────────────────────────────────────────────
//
// Cada tira repite, en orden, lo mismo que hace el `draw` del widget: una celda por paso, cada
// una con todo lo anterior más lo suyo. Un `Estilo` se abre en sus capas (las que su «cuándo»
// enciende en ese estado). La última celda es el widget de verdad (su `draw`), y antes de guardar
// se comprueba que el último paso y el `draw` den los mismos píxeles: si el código del widget
// cambia y la tira no, el ejemplo se detiene y lo dice.

/// Un rectángulo de puntos naranjas: dónde va algo (no es parte del widget).
fn puntos(s: &Surface, r: Rect) {
    let c = Rgb::new(245, 130, 30);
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

impl Lienzo {
    /// Una vista de una parte del lienzo, con su propio (0, 0).
    fn parte(&mut self, x: i32, y: i32, w: u32, h: u32) -> Surface {
        assert!(x >= 0 && y >= 0 && x as u32 + w <= self.w && y as u32 + h <= self.h);
        let i = (y as u32 * self.w + x as u32) as usize;
        // SAFETY: la parte cae dentro de `px` (lo comprueba el assert) y el paso de fila es el ancho entero.
        unsafe { Surface::new(self.px.as_mut_ptr().add(i), w, h, self.w, 16, 8, 0) }
    }
}

/// La tira: una celda por nombre (de a `cols` por fila), cada una pintada por `celda(s, i)` en
/// su zona de `cw × ch`. Con `igual`, la última celda (el widget de verdad) lleva «=» en vez de número.
#[allow(clippy::too_many_arguments)]
fn tira(dir: &str, archivo: &str, p: &Paleta, fondo: Rgb, zona: Rgb, titulo_txt: &str, (cw, ch): (u32, u32), cols: usize, nombres: &[String], igual: bool, celda: &dyn Fn(&Surface, usize)) {
    let filas = nombres.len().div_ceil(cols);
    let (sep, banda) = (14i32, 24i32);
    let w = 20 + cols as u32 * (cw + sep as u32);
    let h = 50 + filas as u32 * (ch + banda as u32 + sep as u32);
    let mut l = Lienzo::nuevo(w, h, fondo);
    {
        let s = l.s();
        titulo(&s, p, 20, 14, titulo_txt);
    }
    for (i, n) in nombres.iter().enumerate() {
        let x = 20 + (i % cols) as i32 * (cw as i32 + sep);
        let y = 50 + (i / cols) as i32 * (ch as i32 + banda + sep);
        {
            let s = l.s();
            let ultimo = igual && i + 1 == nombres.len();
            let f = Fuente::PEQUENA.negrita();
            let num = if ultimo { "=".to_string() } else { (i + 1).to_string() };
            dibujar_texto_con(&s, x, y + 4, &num, &f, Rgb::new(245, 130, 30));
            let wn = rustgraph_texto::ancho_texto_con(&num, &f) as i32;
            rotulo(&s, p, x + wn + 6, y + 4, n);
        }
        let s = l.parte(x, y + banda, cw, ch);
        s.clear(zona);
        celda(&s, i);
    }
    l.guardar(dir, archivo);
}

fn negrita(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::NEGRITA, c);
}

fn ancho_negrita(t: &str) -> i32 {
    rustgraph_texto::ancho_texto_con(t, &Fuente::NEGRITA) as i32
}

/// La caja de la lógica, encendiendo sus capas de a una con el «ojo» (`Director::encender`).
fn caja_pasos(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_catalogo::capa;
    use rustgraph_logica::tensor::c0;
    use rustgraph_logica::{declarar, Aplicacion, Director, Dir, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
    static CAJA: Relaciones<1, 3> = {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(rustgraph_catalogo::widget::CAJA, "", Lugar::BordeDerecho("P"), ""));
        declarar(r.opcion(Opcion::nueva("Explicar", "explicar")));
        declarar(r.opcion(Opcion::nueva("Revisar", "revisar")));
        declarar(r.opcion(Opcion::nueva("Nueva", "nueva").atajo("Ctrl+N")));
        r
    };
    let q = Q64::de_entero;
    let (cw, ch) = (280u32, 200u32);
    let todas: &[u8] = &[capa::SOMBRA, capa::CONTENIDO, capa::BORDE, capa::RESALTADO];
    // (rótulo, abierta, capas encendidas)
    let casos: [(&str, bool, &[u8]); 7] = [
        ("escondida: la marca en el borde", false, todas),
        ("abierta: colocar() le dio su lugar", true, &[]),
        ("+ capa 2, Sombra", true, &[capa::SOMBRA]),
        ("+ capa 1, Contenido: fondo y renglones", true, &[capa::SOMBRA, capa::CONTENIDO]),
        ("+ capa 3, Borde", true, &[capa::SOMBRA, capa::CONTENIDO, capa::BORDE]),
        ("+ capa 4, Resaltado (el puntero)", true, todas),
        ("la de siempre: capas::dibujar()", true, todas),
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.0.to_string()).collect();
    tira(dir, &format!("caja-pasos{sufijo}"), p, p.fondo, p.vista, "Cómo se arma la caja de la lógica: su lugar y sus capas, de a una", (cw, ch), 4, &nombres, true, &|s, i| {
        let (_, abierta, encendidas) = casos[i];
        let panel = [q(0), q(0), q(cw as i64), q(ch as i64)];
        let app = Aplicacion { funciones: &["explicar", "revisar", "nueva"], condiciones: &[], textos: &[], paneles: &[("P", panel)], pantalla: [q(cw as i64), q(ch as i64)] };
        let mut d = Director::cargar(&CAJA, &app, [TensorWidget::nuevo()]).expect("la caja carga");
        if abierta {
            d.vuelta(&Entrada::en(cw as i64 - 4, ch as i64 / 2, Suceso::Movio), 0);
            let caja = d.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X));
            d.vuelta(&Entrada::en((caja[0] + q(30)).piso(), (caja[1] + q(50)).piso(), Suceso::Movio), 0);
        }
        for c in [capa::CONTENIDO, capa::SOMBRA, capa::BORDE, capa::RESALTADO] {
            assert!(d.encender(0, c, encendidas.contains(&c)));
        }
        rustgraph_interfaz::capas::dibujar(s, p, &d, 0, &[]);
        let t = d.tensor(0).unwrap();
        let de = |r: [Q64; 4]| Rect::new(r[0].piso() as i32, r[1].piso() as i32, r[2].piso().max(0) as u32, r[3].piso().max(0) as u32);
        if i == 0 {
            puntos(s, de(t.rect(Dir::c0(c0::LLAMADA_X))));
        } else if i == 1 {
            puntos(s, de(t.rect(Dir::c0(c0::LUGAR_X))));
        }
    });
}

// ── El botón del tensor ───────────────────────────────────────────────────────
//
// El botón hecho como la caja: una fila de Relaciones, su tensor, las funciones de su nodo y el
// dibujo leído del tensor (`rustgraph_interfaz::capas`). Todas las imágenes salen del director.

mod boton_del_tensor {
    use super::*;
    use rustgraph_catalogo::{capa, variante, widget, Clave};
    use rustgraph_interfaz::capas::{dibujar_boton_con, estilo_boton};
    use rustgraph_logica::tensor::{c0, estado};
    use rustgraph_logica::{Aplicacion, Director, Dir, Entrada, Lugar, Relaciones, Salida, Suceso, TensorWidget};
    use rustgraph_teclado::codigo;

    pub type D = Director<'static, [TensorWidget; 1], 1, 1>;

    /// Un director con un botón «Guardar» en `lugar`, de la variante `v`, que lleva a `guardar`.
    pub fn uno(v: u8, lugar: [i64; 4], pantalla: (i64, i64)) -> D {
        let q = Q64::de_entero;
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Guardar", Lugar::En(lugar.map(q)), "guardar").expect("entra");
        r.variante(v).expect("existe");
        let r: &'static Relaciones<1, 1> = Box::leak(Box::new(r));
        let app = Aplicacion { funciones: &["guardar"], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(pantalla.0), q(pantalla.1)] };
        Director::cargar(r, &app, [TensorWidget::nuevo()]).expect("el botón carga")
    }

    /// Una vuelta con el puntero en (x, y) y ese suceso.
    pub fn vuelta(d: &mut D, x: i64, y: i64, s: Suceso) -> Salida {
        d.vuelta(&Entrada::en(x, y, s), 0)
    }

    /// Una pila con una capa en cada matriz que usa el botón: así se ve qué pinta cada una.
    pub fn estilo_completo(p: &Paleta) -> Estilo {
        let negro = Rgb::new(0, 0, 0);
        Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 5, blur: 10, spread: 0, color: negro, alpha: 160 }, SIEMPRE)
            .con(Capa::Relleno(Pintura::Vertical(p.acento_hover(), p.acento_presionado())), SIEMPRE)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(mezclar(negro, p.acento, 70)), lado: Lado::Dentro }, SIEMPRE)
            .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.texto), lado: Lado::Fuera }, FOCO)
            .con(Capa::Resplandor { blur: 14, color: p.acento, alpha: 190 }, FOCO)
    }

    /// Los bits del estado, con sus nombres.
    pub fn nombres_estado(b: u128) -> String {
        let mut v = Vec::new();
        for (bit, n) in [(estado::ENCIMA, "ENCIMA"), (estado::TOMADO, "TOMADO"), (estado::PRESIONADO, "PRESIONADO"), (estado::FOCO, "FOCO")] {
            if b & bit != 0 {
                v.push(n);
            }
        }
        if v.is_empty() { "0 (nada)".into() } else { v.join(" + ") }
    }

    fn texto(s: &Surface, p: &Paleta, x: i32, y: i32, t: &str, c: Rgb) {
        dibujar_texto_con(s, x, y, t, &Fuente::PEQUENA, c);
        let _ = p;
    }

    /// 1. El botón y su tensor, punto por punto: cada número es una capa (una matriz).
    pub fn con_su_tensor(dir: &str, p: &Paleta, sufijo: &str) {
        let (w, h) = (1180u32, 600u32);
        let mut d = uno(variante::SUGERIDO, [150, 250, 210, 56], (w as i64, h as i64));
        vuelta(&mut d, 250, 270, Suceso::Movio);
        assert!(d.enfocar(0));
        let mut l = Lienzo::nuevo(w, h, p.escritorio);
        let s = l.s();
        titulo(&s, p, 20, 14, "El botón y su tensor: cada número es una capa (una matriz del tensor)");
        s.fill_rect(Rect::new(20, 50, 480, 530), p.fondo);
        rotulo(&s, p, 34, 60, "En pantalla (puntero encima y con el foco):");
        dibujar_boton_con(&s, p, &d, 0, &estilo_completo(p));
        puntos(&s, Rect::new(150, 250, 210, 56));
        // Los puntos sobre el botón.
        marca(&s, p, (90, 190), (150, 250), 0); // el lugar
        marca(&s, p, (90, 330), (205, 278), 1); // relleno y texto
        marca(&s, p, (260, 400), (260, 318), 2); // la sombra
        marca(&s, p, (430, 200), (361, 262), 3); // borde y anillo
        marca(&s, p, (430, 360), (378, 300), 5); // el resplandor
        rotulo(&s, p, 34, 470, "La capa 4 (Resaltado) y la 6 (Reserva) no las usa:");
        rotulo(&s, p, 34, 488, "están en el tensor, apagadas y sin costo.");
        rotulo(&s, p, 34, 520, "La pila de este dibujo tiene una capa en cada matriz;");
        rotulo(&s, p, 34, 538, "la de siempre (estilo_boton) usa solo la 1 y la 3.");

        // El tensor, leído de verdad.
        let t = d.tensor(0).unwrap();
        let r = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let activas = t.bits(c0::ACTIVAS) as u8;
        let logica = Clave::de_bits(t.bits(c0::LOGICA) as u16);
        let si = |c: u8| if t.encendida(c) { "encendida" } else { "apagada" };
        let filas: [(u32, String, Vec<String>); 7] = [
            (0, "Capa 0 · Transformación y control".into(), vec![
                format!("LUGAR (casillas 8-11) = {} {} {} {}", r[0], r[1], r[2], r[3]),
                format!("ACTIVAS (12) = {activas:08b}  (bit 7 = VIVO; bits 0-6 = los ojos)"),
                format!("LOGICA (13) = catálogo {} · nodo {} (boton)", logica.catalogo(), logica.numero()),
                format!("ESTADO (15) = {}", nombres_estado(t.bits(c0::ESTADO))),
            ]),
            (1, format!("Capa 1 · Contenido ({})", si(capa::CONTENIDO)), vec![
                format!("VARIANTE (casilla 0) = {} (sugerido)", t.variante(capa::CONTENIDO)),
                "pinta: el relleno y el texto «Guardar» (de la fila)".into(),
            ]),
            (2, format!("Capa 2 · Sombra ({})", si(capa::SOMBRA)), vec!["pinta: la sombra de la pila".into()]),
            (3, format!("Capa 3 · Borde ({})", si(capa::BORDE)), vec!["pinta: el borde y el anillo del foco".into()]),
            (4, format!("Capa 4 · Resaltado ({})", si(capa::RESALTADO)), vec!["el botón no la usa".into()]),
            (5, format!("Capa 5 · Brillo ({})", si(capa::BRILLO)), vec!["pinta: el resplandor".into()]),
            (6, format!("Capa 6 · Reserva ({})", si(capa::RESERVA)), vec!["libre".into()]),
        ];
        let x = 530;
        let mut y = 56;
        rotulo(&s, p, x, y, "El tensor del botón (lo que guarda; el dibujo solo lo lee):");
        y += 26;
        for (n, cab, lineas) in filas.iter() {
            let tenue = *n == 4 || *n == 6;
            if !tenue {
                marca(&s, p, (x + 10, y + 9), (x + 10, y + 9), *n);
            }
            dibujar_texto_con(&s, x + 30, y, cab, &Fuente::NORMAL.negrita(), if tenue { p.texto_tenue } else { p.texto });
            y += 22;
            for li in lineas {
                texto(&s, p, x + 30, y, li, p.texto_tenue);
                y += 17;
            }
            y += 8;
        }
        l.guardar(dir, &format!("boton-tensor{sufijo}"));
    }

    /// 2. Las capas de a una, con el ojo de cada una (`Director::encender`).
    pub fn capas(dir: &str, p: &Paleta, sufijo: &str) {
        let (cw, ch) = (250u32, 130u32);
        let casos: [(&str, &[u8]); 6] = [
            ("todas apagadas: el lugar", &[]),
            ("+ capa 1, Contenido", &[capa::CONTENIDO]),
            ("+ capa 2, Sombra", &[capa::CONTENIDO, capa::SOMBRA]),
            ("+ capa 3, Borde", &[capa::CONTENIDO, capa::SOMBRA, capa::BORDE]),
            ("+ capa 5, Brillo", &[capa::CONTENIDO, capa::SOMBRA, capa::BORDE, capa::BRILLO]),
            ("el botón entero", &[capa::CONTENIDO, capa::SOMBRA, capa::BORDE, capa::BRILLO]),
        ];
        let nombres: Vec<String> = casos.iter().map(|c| c.0.to_string()).collect();
        tira(dir, &format!("boton-tensor-capas{sufijo}"), p, p.escritorio, p.fondo, "El botón, capa por capa: se encienden los ojos de a uno (ACTIVAS, casilla 12)", (cw, ch), 3, &nombres, true, &|s, i| {
            let mut d = uno(variante::SUGERIDO, [25, 30, 200, 52], (cw as i64, ch as i64));
            vuelta(&mut d, 120, 50, Suceso::Movio);
            assert!(d.enfocar(0));
            for c in [capa::CONTENIDO, capa::SOMBRA, capa::BORDE, capa::BRILLO] {
                assert!(d.encender(0, c, casos[i].1.contains(&c)));
            }
            dibujar_boton_con(s, p, &d, 0, &estilo_completo(p));
            if i == 0 {
                puntos(s, Rect::new(25, 30, 200, 52));
            }
            let a = d.tensor(0).unwrap().bits(c0::ACTIVAS) as u8;
            texto(s, p, 25, 108, &format!("ACTIVAS = {a:08b}"), p.texto_tenue);
        });
    }

    /// 3. El viaje de un clic: lo que pasa en el tensor en cada vuelta.
    pub fn vueltas(dir: &str, p: &Paleta, sufijo: &str) {
        let (cw, ch) = (270u32, 170u32);
        // (rótulo, puntero, suceso)
        let pasos: [(&str, (i64, i64), Suceso); 7] = [
            ("cargado: nace a la vista", (5, 5), Suceso::Nada),
            ("el puntero llega: Movio", (120, 45), Suceso::Movio),
            ("se aprieta: Clic", (120, 45), Suceso::Clic),
            ("se suelta encima: Suelto", (120, 45), Suceso::Suelto),
            ("el puntero se va: Movio", (5, 5), Suceso::Movio),
            ("Tab: el foco", (5, 5), Suceso::Tecla(codigo::TAB)),
            ("Enter, con el foco", (5, 5), Suceso::Tecla(codigo::ENTER)),
        ];
        let nombres: Vec<String> = pasos.iter().map(|c| c.0.to_string()).collect();
        tira(dir, &format!("boton-vueltas{sufijo}"), p, p.escritorio, p.fondo, "El viaje de un clic: cada celda es una vuelta del ciclo T (lo de antes queda en el tensor)", (cw, ch), 4, &nombres, false, &|s, i| {
            let mut d = uno(variante::SUGERIDO, [35, 20, 200, 50], (cw as i64, ch as i64));
            let mut salida = None;
            for (_, (x, y), su) in &pasos[..=i] {
                salida = Some(vuelta(&mut d, *x, *y, *su));
            }
            let salida = salida.unwrap();
            dibujar_boton_con(s, p, &d, 0, &estilo_boton(p, variante::SUGERIDO));
            let t = d.tensor(0).unwrap();
            let (x, y) = pasos[i].1;
            if x > 10 {
                // El puntero.
                s.fill_rect(Rect::new(x as i32, y as i32, 2, 12), p.texto);
                s.fill_rect(Rect::new(x as i32, y as i32, 9, 2), p.texto);
            }
            let aviso = if t.bits(c0::AVISO) & 1 != 0 { "TOCADO" } else { "0" };
            let corre = if salida.funciones().is_empty() { "nada".to_string() } else { "«guardar»".to_string() };
            texto(s, p, 12, 86, &format!("ESTADO = {}", nombres_estado(t.bits(c0::ESTADO))), p.texto);
            texto(s, p, 12, 106, &format!("AVISO = {aviso}"), if aviso == "0" { p.texto_tenue } else { p.acento });
            texto(s, p, 12, 126, &format!("la app corre: {corre}"), if salida.funciones().is_empty() { p.texto_tenue } else { p.acento });
            texto(s, p, 12, 146, &format!("el suceso es del botón: {}", if salida.tomado { "sí" } else { "no" }), p.texto_tenue);
        });
    }

    /// 5. El botón explotado: sus capas separadas en el espacio, de la 0 (abajo) a la 6.
    pub fn explotado(dir: &str, p: &Paleta, sufijo: &str) {
        // La placa de cada capa y el lugar del botón en ella.
        let tam = (300u32, 150u32);
        let lugar = [50i64, 49, 200, 52];
        // El botón como en las otras imágenes: el puntero encima y con el foco.
        let armado = || {
            let mut d = uno(variante::SUGERIDO, lugar, (tam.0 as i64, tam.1 as i64));
            vuelta(&mut d, 150, 75, Suceso::Movio);
            assert!(d.enfocar(0));
            d
        };
        // Lo que guarda la capa 0, leído del tensor.
        let d = armado();
        let t = d.tensor(0).unwrap();
        let r = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
        let activas = t.bits(c0::ACTIVAS) as u8;
        let datos = vec![
            format!("LUGAR (casillas 8-11) = {} {} {} {}", r[0], r[1], r[2], r[3]),
            format!("ACTIVAS (12) = {activas:08b}  (bit 7 = VIVO)"),
            format!("ESTADO (15) = {}", nombres_estado(t.bits(c0::ESTADO))),
        ];
        // Una capa sola: se abre solo su ojo; el widget entero: los ojos de siempre.
        let dibujar = |s: &Surface, p: &Paleta, sola: Option<u8>| {
            let mut d = armado();
            if let Some(c) = sola {
                for o in [capa::CONTENIDO, capa::SOMBRA, capa::BORDE, capa::BRILLO] {
                    assert!(d.encender(0, o, o == c));
                }
            }
            dibujar_boton_con(s, p, &d, 0, &estilo_completo(p));
        };
        let e = explosion::Explosion {
            archivo: "boton",
            nombre: "El botón",
            tam,
            lugar: Rect::new(lugar[0] as i32, lugar[1] as i32, lugar[2] as u32, lugar[3] as u32),
            datos,
            pinta: [
                "",
                "el relleno naranja y el texto «Guardar»",
                "la sombra, corrida 5 px abajo (solo afuera)",
                "el borde de 1 px y el anillo del foco",
                "",
                "el resplandor del foco, 14 px afuera",
                "",
            ],
            dibujar: &dibujar,
        };
        explosion::explotado(dir, p, sufijo, &e);
    }

    /// 6. Cómo actúa por dentro cada efecto de la pila (`estilo_completo`), ampliado y con cotas.
    pub fn por_dentro(dir: &str, p: &Paleta, sufijo: &str) {
        let negro = Rgb::new(0, 0, 0);
        // Las mismas capas que `estilo_completo`, una por una.
        let relleno = Capa::Relleno(Pintura::Vertical(p.acento_hover(), p.acento_presionado()));
        let borde = Capa::Borde { grosor: 1, pintura: Pintura::Solido(mezclar(negro, p.acento, 70)), lado: Lado::Dentro };
        let anillo = Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.texto), lado: Lado::Fuera };
        let sombra = Capa::Sombra { dx: 0, dy: 5, blur: 10, spread: 0, color: negro, alpha: 160 };
        let resplandor = Capa::Resplandor { blur: 14, color: p.acento, alpha: 190 };
        let paneles = [
            explosion::Panel {
                titulo: "Borde de 1 px por dentro contra anillo de 2 px por fuera (capa 3, Borde)",
                codigo: &[
                    ".con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(mezclar(negro, p.acento, 70)), lado: Lado::Dentro }, SIEMPRE)",
                    ".con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.texto), lado: Lado::Fuera }, FOCO)",
                ],
                estilo: Estilo::vacio().con(relleno, SIEMPRE).con(borde, SIEMPRE).con(anillo, FOCO),
                estado: NORMAL | FOCO,
                cotas: &[anillo, borde],
                vista: explosion::Vista::Esquina,
            },
            explosion::Panel {
                titulo: "La sombra: corrida dy = 5, difuminada en 10 (capa 2, Sombra)",
                codigo: &[".con(Capa::Sombra { dx: 0, dy: 5, blur: 10, spread: 0, color: negro, alpha: 160 }, SIEMPRE)"],
                estilo: Estilo::vacio().con(sombra, SIEMPRE).con(relleno, SIEMPRE),
                estado: NORMAL,
                cotas: &[sombra],
                vista: explosion::Vista::AbajoDerecha,
            },
            explosion::Panel {
                titulo: "El resplandor de 14 (capa 5, Brillo)",
                codigo: &[".con(Capa::Resplandor { blur: 14, color: p.acento, alpha: 190 }, FOCO)"],
                estilo: Estilo::vacio().con(resplandor, FOCO).con(relleno, SIEMPRE),
                estado: NORMAL | FOCO,
                cotas: &[resplandor],
                vista: explosion::Vista::Entero,
            },
        ];
        explosion::por_dentro(dir, p, sufijo, "boton", "El botón", &paneles);
    }

    /// 4. Qué se puede tocar, y qué cambia.
    pub fn que_tocar(dir: &str, p: &Paleta, sufijo: &str) {
        let (cw, ch) = (270u32, 96u32);
        let negro = Rgb::new(0, 0, 0);
        let blanco = Rgb::new(255, 255, 255);
        let verde = Paleta { acento: Rgb::new(40, 170, 90), ..*p };
        let pilas: [(&str, Estilo); 6] = [
            ("pila: relieve", Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 3, blur: 6, spread: 0, color: negro, alpha: 140 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Vertical(p.control_hover(), p.control_presionado())), SIEMPRE)
                .con(Capa::Biselado { luz: blanco, sombra: negro }, SIEMPRE)),
            ("pila: solo contorno", Estilo::vacio()
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.acento), lado: Lado::Dentro }, SIEMPRE)),
            ("pila: neón", Estilo::vacio()
                .con(Capa::Resplandor { blur: 12, color: p.acento, alpha: 200 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Solido(p.fondo)), SIEMPRE)
                .con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(p.acento), lado: Lado::Dentro }, SIEMPRE)),
            ("pila: hundido", Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.control())), SIEMPRE)
                .con(Capa::SombraInterior { dx: 0, dy: 3, blur: 6, color: negro, alpha: 200 }, SIEMPRE)),
            ("pila: con grano", Estilo::vacio()
                .con(Capa::Relleno(Pintura::Solido(p.acento)), SIEMPRE)
                .con(Capa::Ruido { alpha: 60 }, SIEMPRE)),
            ("pila: degradado y sombra", Estilo::vacio()
                .con(Capa::Sombra { dx: 0, dy: 5, blur: 10, spread: 0, color: negro, alpha: 160 }, SIEMPRE)
                .con(Capa::Relleno(Pintura::Vertical(p.acento_hover(), p.acento_presionado())), SIEMPRE)),
        ];
        // (rótulo = lo que se escribe, variante, puntero encima, foco, ojos apagados, paleta, pila)
        struct Caso<'a> { codigo: &'a str, v: u8, encima: bool, foco: bool, apagar: &'a [u8], verde: bool, pila: Option<usize> }
        let c = |codigo, v, encima, foco, apagar: &'static [u8], verde, pila| Caso { codigo, v, encima, foco, apagar, verde, pila };
        let casos = [
            c("r.variante(variante::NORMAL)", variante::NORMAL, false, false, &[], false, None),
            c("r.variante(variante::SUGERIDO)", variante::SUGERIDO, false, false, &[], false, None),
            c("r.variante(variante::DESTRUCTIVO)", variante::DESTRUCTIVO, false, false, &[], false, None),
            c("r.variante(variante::PLANO) · encima", variante::PLANO, true, false, &[], false, None),
            c("puntero encima: ESTADO = ENCIMA", variante::NORMAL, true, false, &[], false, None),
            c("d.enfocar(e): ESTADO = FOCO", variante::NORMAL, false, true, &[], false, None),
            c("foco, con d.encender(e, BORDE, false)", variante::NORMAL, false, true, &[capa::BORDE], false, None),
            c("p.acento = verde (la paleta)", variante::SUGERIDO, false, true, &[], true, None),
            c(pilas[0].0, variante::NORMAL, false, false, &[], false, Some(0)),
            c(pilas[1].0, variante::NORMAL, false, false, &[], false, Some(1)),
            c(pilas[2].0, variante::NORMAL, false, false, &[], false, Some(2)),
            c(pilas[3].0, variante::NORMAL, false, false, &[], false, Some(3)),
            c(pilas[4].0, variante::SUGERIDO, false, false, &[], false, Some(4)),
            c(pilas[5].0, variante::SUGERIDO, false, false, &[], false, Some(5)),
            c("pila de efectos, ojo SOMBRA apagado", variante::SUGERIDO, false, false, &[capa::SOMBRA], false, Some(5)),
            c("CNC: solo Contenido (sin efectos)", variante::SUGERIDO, false, false, &[capa::SOMBRA, capa::BORDE, capa::BRILLO], false, Some(5)),
        ];
        let nombres: Vec<String> = casos.iter().map(|c| c.codigo.to_string()).collect();
        tira(dir, &format!("boton-que-tocar{sufijo}"), p, p.escritorio, p.fondo, "Qué se puede tocar: el mismo botón, cambiando una cosa por vez (el rótulo es lo que se escribe)", (cw, ch), 4, &nombres, false, &|s, i| {
            let k = &casos[i];
            let pal = if k.verde { verde } else { *p };
            let mut d = uno(k.v, [35, 22, 200, 50], (cw as i64, ch as i64));
            vuelta(&mut d, if k.encima { 130 } else { 3 }, if k.encima { 45 } else { 3 }, Suceso::Movio);
            if k.foco {
                assert!(d.enfocar(0));
            }
            for &a in k.apagar {
                assert!(d.encender(0, a, false));
            }
            let estilo = match k.pila { Some(j) => pilas[j].1, None => estilo_boton(&pal, k.v) };
            dibujar_boton_con(s, &pal, &d, 0, &estilo);
        });
    }
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "rustgraph/docs/por-dentro/img".into());
    std::fs::create_dir_all(&dir).unwrap();
    for (p, sufijo) in [(Paleta::oscura(), ""), (Paleta::clara(), "-claro")] {
        caja_logica(&dir, &p, sufijo);
        caja_capas(&dir, &p, sufijo);
        archivos(&dir, &p, sufijo);
        editor_y_terminal(&dir, &p, sufijo);
        objeto_universal(&dir, &p, sufijo);
        caja_pasos(&dir, &p, sufijo);
        boton_del_tensor::con_su_tensor(&dir, &p, sufijo);
        boton_del_tensor::capas(&dir, &p, sufijo);
        boton_del_tensor::vueltas(&dir, &p, sufijo);
        boton_del_tensor::que_tocar(&dir, &p, sufijo);
        boton_del_tensor::explotado(&dir, &p, sufijo);
        boton_del_tensor::por_dentro(&dir, &p, sufijo);
        tensores::todas_las_fichas(&dir, &p, sufijo);
        medidores::todas_las_fichas(&dir, &p, sufijo);
        luz_que_corre::todas_las_fichas(&dir, &p, sufijo);
        encendido::todas_las_fichas(&dir, &p, sufijo);
        fader::todas_las_fichas(&dir, &p, sufijo);
        robot::todas_las_fichas(&dir, &p, sufijo);
    }
}
