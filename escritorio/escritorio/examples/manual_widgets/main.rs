//! Las imágenes del manual: cada widget de RustGraph dibujado en su PNG, con sus estados, sus
//! variantes de color y de efectos, y círculos numerados que el manual explica punto por punto.
//! Dibuja en memoria (sin pantalla) con el mismo código que usan las apps.
//!
//!     cargo run --release -p escritorio --example manual_widgets -- rustgraph/docs/manual/img
//!
//! `tensores.rs`: cada widget del catálogo con su tensor (punto por punto, capa por capa, vuelta
//! por vuelta y qué se puede tocar).
//!
//! Cada imagen sale en dos versiones: `nombre.png` (tema oscuro) y `nombre-claro.png`.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, FOCO, HOVER, NORMAL, PRESIONADO};
use rustgraph_texto::{dibujar_texto_con, Fuente};
use rustgraph_widgets::*;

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

// ── rustgraph-widgets ────────────────────────────────────────────────────────

fn boton(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 330, t.fondo_panel);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Botón: variantes (filas) y estados (columnas)");
    let estados = ["normal", "puntero encima", "presionado", "con foco"];
    for (c, e) in estados.iter().enumerate() {
        rotulo(&s, &p, 170 + c as i32 * 145, 46, e);
    }
    let variantes = [(Variante::Normal, "Normal"), (Variante::Sugerido, "Sugerido"), (Variante::Destructivo, "Destructivo"), (Variante::Plano, "Plano")];
    for (f, (v, nombre)) in variantes.iter().enumerate() {
        let y = 70 + f as i32 * 52;
        rotulo(&s, &p, 20, y + 10, nombre);
        for c in 0..4 {
            let mut b = Button::nuevo("Guardar", Rect::new(170 + c * 145, y, 120, 34)).con_variante(*v);
            b.hover = c == 1;
            b.presionado = c == 2;
            b.focus = c == 3;
            b.draw(&s, t);
        }
    }
    // Con ícono y solo ícono.
    let y = 70 + 4 * 52;
    rotulo(&s, &p, 20, y + 10, "Con ícono");
    Button::nuevo("Abrir", Rect::new(170, y, 120, 34)).con_icono(Icono::Carpeta).draw(&s, t);
    let mut solo = Button::nuevo("#buscar", Rect::new(315, y, 34, 34)).con_icono(Icono::Buscar);
    solo.hover = true;
    solo.draw(&s, t);
    rotulo(&s, &p, 360, y + 10, "solo ícono (nombre con #): redondo");
    // Los puntos que explica el manual.
    marca(&s, &p, (742, 60), (690, 88), 1); // anillo de foco
    marca(&s, &p, (140, 62), (178, 80), 2); // relleno
    marca(&s, &p, (300, 165), (232, 142), 3); // texto en negrita (sobre el acento, negro)
    l.guardar(dir, &format!("boton{sufijo}"));
}

/// El mismo botón con un efecto más por vez: así se arma un estilo, capa sobre capa.
fn boton_efectos(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let negro = Rgb::new(0, 0, 0);
    let blanco = Rgb::new(255, 255, 255);
    let acento = p.acento;
    let relleno = Capa::Relleno(Pintura::Solido(p.control()));
    let pasos: [(&str, Estilo); 8] = [
        ("1 solo relleno", Estilo::vacio().con(relleno, SIEMPRE)),
        ("2 + sombra", Estilo::vacio().con(Capa::Sombra { dx: 0, dy: 3, blur: 8, spread: 0, color: negro, alpha: 120 }, SIEMPRE).con(relleno, SIEMPRE)),
        ("3 + degradado", Estilo::vacio().con(Capa::Sombra { dx: 0, dy: 3, blur: 8, spread: 0, color: negro, alpha: 120 }, SIEMPRE).con(Capa::Relleno(Pintura::Vertical(p.control_hover(), p.control_presionado())), SIEMPRE)),
        ("4 + biselado", Estilo::vacio().con(Capa::Relleno(Pintura::Vertical(p.control_hover(), p.control_presionado())), SIEMPRE).con(Capa::Biselado { luz: blanco, sombra: negro }, SIEMPRE)),
        ("5 + borde", Estilo::vacio().con(relleno, SIEMPRE).con(Capa::Borde { grosor: 2, pintura: Pintura::Solido(acento), lado: Lado::Dentro }, SIEMPRE)),
        ("6 + resplandor", Estilo::vacio().con(Capa::Resplandor { blur: 10, color: acento, alpha: 160 }, SIEMPRE).con(relleno, SIEMPRE)),
        ("7 + sombra interior", Estilo::vacio().con(relleno, SIEMPRE).con(Capa::SombraInterior { dx: 0, dy: 2, blur: 6, color: negro, alpha: 160 }, SIEMPRE)),
        ("8 + ruido", Estilo::vacio().con(relleno, SIEMPRE).con(Capa::Ruido { alpha: 40 }, SIEMPRE)),
    ];
    let mut l = Lienzo::nuevo(760, 330, t.fondo_panel);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Efectos: el mismo botón con otra pila de capas (Estilo)");
    for (i, (nombre, estilo)) in pasos.iter().enumerate() {
        let (cx, cy) = (30 + (i as i32 % 4) * 180, 70 + (i as i32 / 4) * 120);
        let mut tema = *t;
        tema.boton = *estilo;
        Button::nuevo("Guardar", Rect::new(cx + 10, cy + 24, 130, 40)).draw(&s, &tema);
        rotulo(&s, &p, cx, cy, nombre);
    }
    rotulo(&s, &p, 30, 300, "Cada capa tiene su «cuándo» (NORMAL, HOVER, PRESIONADO, FOCO): hasta 8 por estilo.");
    l.guardar(dir, &format!("boton-efectos{sufijo}"));
}

fn casilla_y_deslizador(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 300, t.fondo_panel);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Casilla y deslizador");
    let nombres = ["sin marcar", "marcada", "puntero encima", "con foco"];
    for (i, n) in nombres.iter().enumerate() {
        let x = 20 + i as i32 * 180;
        let mut c = Checkbox::nuevo("Mostrar malla", Rect::new(x, 60, 20, 20));
        c.marcado = i == 1 || i == 3;
        c.hover = i == 2;
        c.focus = i == 3;
        c.draw(&s, t);
        rotulo(&s, &p, x, 94, n);
    }
    for (i, (v, foco)) in [(16, false), (60, false), (110, true)].iter().enumerate() {
        let y = 140 + i as i32 * 48;
        let mut sl = Slider::nuevo("Paso", Rect::new(20, y, 300, 28), 0, 120);
        sl.valor = *v;
        sl.focus = *foco;
        sl.draw(&s, t);
        rotulo(&s, &p, 340, y + 8, &format!("valor {v} de 0 a 120{}", if *foco { ", con foco" } else { "" }));
    }
    marca(&s, &p, (560, 150), (20 + 3 * 180 + 10, 70), 1); // anillo
    marca(&s, &p, (40, 270), (100, 250), 2); // riel
    marca(&s, &p, (300, 270), (230, 250), 3); // pomo
    l.guardar(dir, &format!("casilla-deslizador{sufijo}"));
}

fn etiqueta_panel_grilla(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 360, t.fondo_app);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Etiqueta, panel (tarjeta) y grilla");
    Label::nuevo("l", Rect::new(20, 50, 300, 18), "Una etiqueta: texto que no se toca").draw(&s, t);
    let mut panel = Panel::nuevo("card", Rect::new(20, 90, 330, 230));
    let mut entran = true;
    entran &= panel.agregar_label_auto(Label::nuevo("t", Rect::new(0, 0, 280, 18), "Panel: apila solo"));
    entran &= panel.agregar_boton_auto(Button::nuevo("Primero", Rect::new(0, 0, 140, 34)));
    entran &= panel.agregar_checkbox_auto(Checkbox::nuevo("Segundo", Rect::new(0, 0, 20, 20)));
    entran &= panel.agregar_slider_auto(Slider::nuevo("Tercero", Rect::new(0, 0, 300, 28), 0, 10));
    assert!(entran, "a lo sumo 8 de cada tipo");
    panel.draw(&s, t);
    let mut g = Grid::nuevo("g", Rect::new(380, 90, 360, 230), 3, 2).expect("3 × 2 entra");
    let mut entran = true;
    entran &= g.poner_label(0, 0, Label::nuevo("a", Rect::new(0, 0, 150, 18), "Fila 0, columna 0"));
    entran &= g.poner_boton(0, 1, Button::nuevo("Celda 0,1", Rect::new(0, 0, 150, 34)));
    entran &= g.poner_checkbox(1, 0, Checkbox::nuevo("Celda 1,0", Rect::new(0, 0, 20, 20)));
    entran &= g.poner_slider(2, 0, Slider::nuevo("Celda 2,0", Rect::new(0, 0, 150, 28), 0, 10));
    entran &= g.poner_boton(2, 1, Button::nuevo("Celda 2,1", Rect::new(0, 0, 150, 34)).con_variante(Variante::Sugerido));
    assert!(entran, "las celdas existen");
    g.draw(&s, t);
    marca(&s, &p, (360, 80), (340, 100), 1); // sombra y borde de la tarjeta
    marca(&s, &p, (750, 80), (560, 100), 2); // celdas de la grilla
    l.guardar(dir, &format!("etiqueta-panel-grilla{sufijo}"));
}

fn ventana(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 420, t.fondo_app);
    let s = l.s();
    let mut v = Ventana::nuevo("w", Rect::new(40, 30, 460, 360), "Ajustes de la pieza");
    let yc = 30 + t.alto_cabecera as i32 + 16;
    let mut entran = true;
    entran &= v.agregar_label(Label::nuevo("l", Rect::new(60, yc, 300, 18), "Espesor del material"));
    let mut espesor = Slider::nuevo("mm", Rect::new(60, yc + 28, 380, 28), 3, 40);
    espesor.valor = 18;
    entran &= v.agregar_slider(espesor);
    entran &= v.agregar_checkbox(Checkbox::nuevo("Ajustar a la grilla", Rect::new(60, yc + 80, 20, 20)));
    entran &= v.agregar_boton(Button::nuevo("Cancelar", Rect::new(240, yc + 240, 110, 34)));
    entran &= v.agregar_boton(Button::nuevo("Aceptar", Rect::new(360, yc + 240, 110, 34)).con_variante(Variante::Sugerido));
    assert!(entran);
    v.draw(&s, t);
    // ScrollArea al lado.
    let mut sa = ScrollArea::nuevo("sa", Rect::new(540, 60, 180, 300), 900);
    sa.scroll_abajo(6);
    sa.hover = true;
    sa.draw(&s, t);
    rotulo(&s, &p, 540, 370, "Desplazable (ScrollArea)");
    marca(&s, &p, (20, 20), (60, 50), 1); // cabecera
    marca(&s, &p, (520, 20), (v.rect_cerrar(t).x + 8, v.rect_cerrar(t).y + 8), 2); // cerrar
    marca(&s, &p, (20, 400), (44, 380), 3); // sombra
    marca(&s, &p, (740, 40), (716, 120), 4); // barra
    l.guardar(dir, &format!("ventana{sufijo}"));
}

fn combo_y_menu(dir: &str, t: &Theme, sufijo: &str) {
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 300, t.fondo_panel);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Lista desplegable (ComboBox) y menú");
    let cerrado = ComboBox::nuevo("c", Rect::new(20, 60, 180, 34), &["Milímetros", "Pulgadas", "Puntos"]).expect("3 opciones");
    cerrado.draw(&s, t);
    rotulo(&s, &p, 20, 104, "cerrada");
    let mut abierto = ComboBox::nuevo("c", Rect::new(240, 60, 180, 34), &["Milímetros", "Pulgadas", "Puntos"]).expect("3 opciones");
    abierto.update(&Evento::MouseClick(Point2D::new(250, 70)));
    abierto.seleccionada = 1;
    abierto.draw(&s, t);
    rotulo(&s, &p, 430, 70, "abierta: la elegida, marcada");
    let mut m = Menu::nuevo("m", Rect::new(520, 110, 140, 34), "Archivo", &["Nuevo", "Abrir…", "Guardar", "Salir"]).expect("4 ítems");
    m.update(&Evento::MouseClick(Point2D::new(530, 120)));
    m.draw(&s, t);
    marca(&s, &p, (180, 150), (185, 77), 1); // la flecha: abre la lista
    marca(&s, &p, (470, 230), (398, 150), 2); // la elegida, resaltada y con la tilde
    marca(&s, &p, (700, 80), (535, 128), 3); // el ícono del menú
    l.guardar(dir, &format!("combo-menu{sufijo}"));
}

/// La misma escena en cada tema: el cambio de color es solo el tema (los flags y la paleta).
fn temas(dir: &str) {
    let temas = [
        ("plano oscuro", Theme::plano_oscuro()),
        ("plano claro", Theme::plano_claro()),
        ("por defecto", Theme::por_defecto()),
        ("oscuro azul", Theme::oscuro_azul()),
        ("claro verde", Theme::claro_verde()),
        ("esquinas afiladas", Theme::esquinas_afiladas()),
    ];
    let (cw, ch) = (370, 190);
    let mut l = Lienzo::nuevo(cw * 2, ch * 3, Rgb::new(30, 30, 33));
    let s = l.s();
    for (i, (nombre, t)) in temas.iter().enumerate() {
        let (ox, oy) = ((i as i32 % 2) * cw as i32, (i as i32 / 2) * ch as i32);
        s.fill_rect(Rect::new(ox, oy, cw, ch), t.fondo_app);
        let p = t.paleta;
        titulo(&s, &p, ox + 14, oy + 10, nombre);
        let mut b = Button::nuevo("Aceptar", Rect::new(ox + 14, oy + 44, 110, 34)).con_variante(Variante::Sugerido);
        b.focus = true;
        b.draw(&s, t);
        Button::nuevo("Cancelar", Rect::new(ox + 134, oy + 44, 110, 34)).draw(&s, t);
        let mut c = Checkbox::nuevo("Marcada", Rect::new(ox + 14, oy + 96, 20, 20));
        c.marcado = true;
        c.draw(&s, t);
        let mut sl = Slider::nuevo("Paso", Rect::new(ox + 14, oy + 136, 300, 28), 0, 10);
        sl.valor = 7;
        sl.draw(&s, t);
    }
    l.guardar(dir, "temas");
}

// ── rustgraph-ui: el árbol que se acomoda solo ───────────────────────────────

fn arbol_ui(dir: &str, t: &Theme, sufijo: &str) {
    use rustgraph_ui::{Arbol, Medida, RAIZ};
    let p = t.paleta;
    let mut a = Arbol::<64>::nuevo();
    a.fijar_area(Rect::new(0, 0, 760, 460));
    let tarjeta = a.tarjeta(RAIZ);
    a.titulo(tarjeta, "Nueva pieza");
    let fila = a.fila(tarjeta);
    a.con(fila).ancho(Medida::Llenar(1));
    a.etiqueta(fila, "Nombre");
    let nombre = a.campo(fila, "tapa lateral");
    a.con(nombre).ancho(Medida::Llenar(1));
    a.casilla(tarjeta, "Veta vertical", true);
    a.interruptor(tarjeta, "Cantear los bordes", false);
    a.deslizador(tarjeta, 3, 40, 18);
    a.progreso(tarjeta, 100, 64);
    let clave = a.campo_contrasena(tarjeta, "secreto");
    assert!(a.marcador(clave, "Clave"));
    a.area(tarjeta, "Notas:\nlado A con canto");
    a.separador(tarjeta);
    let botones = a.fila(tarjeta);
    a.con(botones).ancho(Medida::Llenar(1));
    a.espaciador(botones);
    a.boton(botones, "Cancelar");
    a.boton(botones, "Crear");
    a.disponer();
    let mut l = Lienzo::nuevo(760, 460, t.fondo_app);
    let s = l.s();
    a.dibujar(&s, t, 0);
    marca(&s, &p, (250, 40), (150, 42), 1); // el título de la tarjeta
    marca(&s, &p, (600, 125), (500, 80), 2); // el campo llena lo que sobra de la fila
    marca(&s, &p, (300, 154), (200, 154), 3); // el interruptor
    marca(&s, &p, (300, 210), (205, 215), 4); // el progreso
    marca(&s, &p, (420, 430), (500, 404), 5); // el espaciador empuja los botones a la derecha
    l.guardar(dir, &format!("arbol-ui{sufijo}"));
}

// ── rustgraph-entrada-texto ──────────────────────────────────────────────────

fn campo(dir: &str, t: &Theme, sufijo: &str) {
    use rustgraph_entrada_texto::Campo;
    let p = t.paleta;
    let mut l = Lienzo::nuevo(760, 260, t.fondo_panel);
    let s = l.s();
    titulo(&s, &p, 20, 14, "Campo de texto");
    let casos: [(&str, &str, bool, bool, bool); 5] = [
        ("vacío: se ve el marcador", "", false, false, false),
        ("con texto", "tapa lateral", false, false, false),
        ("con foco: cursor y anillo", "tapa lateral", true, false, false),
        ("todo seleccionado", "tapa lateral", true, true, false),
        ("contraseña", "secreto", true, false, true),
    ];
    for (i, (nombre, texto, foco, todo, clave)) in casos.iter().enumerate() {
        let (x, y) = (20 + (i as i32 % 2) * 370, 50 + (i as i32 / 2) * 70);
        let mut c = Campo::nuevo();
        c.con_texto(texto).expect("entra");
        c.poner_contrasena(*clave);
        c.poner_foco(*foco);
        if *todo {
            c.seleccionar_todo();
        }
        c.dibujar(&s, &p, Rect::new(x, y + 18, 330, 34), 0, "Nombre de la pieza");
        rotulo(&s, &p, x, y, nombre);
    }
    marca(&s, &p, (250, 48), (180, 86), 1); // el marcador, tenue
    marca(&s, &p, (200, 112), (108, 145), 2); // el cursor
    marca(&s, &p, (620, 210), (478, 162), 3); // la selección
    marca(&s, &p, (250, 190), (86, 222), 4); // la contraseña: asteriscos
    l.guardar(dir, &format!("campo{sufijo}"));
}

// ── rustgraph-interfaz ───────────────────────────────────────────────────────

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

fn menus_y_barras(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_interfaz::herramientas::{BarraHerramientas, BotonHerramienta};
    use rustgraph_interfaz::{BarraMenu, ItemMenu, Menu as MenuBarra, MenuContextual};
    static ARCHIVO: [ItemMenu; 4] = [ItemMenu::nuevo("Nuevo", "Ctrl+N", 1), ItemMenu::nuevo("Abrir…", "Ctrl+O", 2), ItemMenu::nuevo("Guardar", "Ctrl+S", 3), ItemMenu::nuevo("Salir", "Ctrl+Q", 4).con_separador()];
    static VER: [ItemMenu; 1] = [ItemMenu::nuevo("Tema oscuro", "", 5)];
    static MENUS: [MenuBarra; 2] = [MenuBarra { titulo: "Archivo", items: &ARCHIVO }, MenuBarra { titulo: "Ver", items: &VER }];
    static HERRAMIENTAS: [BotonHerramienta; 4] = [BotonHerramienta::nuevo(Icono::Carpeta, 1, "Abrir"), BotonHerramienta::nuevo(Icono::Guardar, 2, "Guardar"), BotonHerramienta::nuevo(Icono::Buscar, 3, "Buscar"), BotonHerramienta::nuevo(Icono::Ajustes, 4, "Ajustes")];
    static CONTEXTUAL: [ItemMenu; 3] = [ItemMenu::nuevo("Renombrar", "F2", 1), ItemMenu::nuevo("Copiar", "Ctrl+C", 2), ItemMenu::nuevo("Borrar", "Supr", 3).con_separador()];
    let mut l = Lienzo::nuevo(760, 360, p.vista);
    let s = l.s();
    let barra = Rect::new(0, 0, 760, 34);
    let mut bm = BarraMenu::nueva(&MENUS);
    assert!(bm.fijar_habilitado(3, false));
    bm.dibujar(&s, p, barra);
    bm.procesar(&Evento::MouseClick(Point2D::new(20, 16)), barra);
    bm.dibujar(&s, p, barra);
    let mut bh = BarraHerramientas::nueva(&HERRAMIENTAS);
    assert!(bh.fijar_activo(3, true));
    bh.dibujar(&s, p, Rect::new(300, 0, 460, 34));
    let mut mc = MenuContextual::nuevo();
    assert!(mc.abrir(&CONTEXTUAL, Point2D::new(460, 150)));
    mc.dibujar(&s, p, Rect::new(0, 0, 760, 360));
    bm.dibujar_desplegable(&s, p);
    marca(&s, p, (260, 120), (100, 125), 1); // deshabilitado
    marca(&s, p, (520, 80), (400, 32), 2); // herramienta activa
    l.guardar(dir, &format!("menus-barras{sufijo}"));
}

fn pestanas_lista_arbol(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_interfaz::{Arbol, Lista, Pestanas, ALTO_PESTANAS, NODO_VACIO};
    let mut l = Lienzo::nuevo(760, 380, p.fondo);
    let s = l.s();
    let mut pe = Pestanas::nuevas();
    pe.agregar("pieza.cw", 0).unwrap();
    pe.agregar("main.rs", 1).unwrap();
    pe.agregar("norma.txt", 2).unwrap();
    pe.marcar_modificada(0, true);
    pe.elegir(1);
    pe.dibujar(&s, p, Rect::new(0, 0, 760, ALTO_PESTANAS as u32));
    let mut nodos = vec![NODO_VACIO; 32];
    let mut textos = vec![0u8; 512];
    let mut a = Arbol::nuevo(&mut nodos, &mut textos);
    let raiz = a.agregar(None, b"lincat", true, 0).unwrap();
    let src = a.agregar(Some(raiz), b"src", true, 0).unwrap();
    let m = a.agregar(Some(src), b"main.rs", false, 0).unwrap();
    a.agregar(Some(src), b"pieza.rs", false, 0).unwrap();
    a.agregar(Some(raiz), b"Cargo.toml", false, 0).unwrap();
    a.alternar(raiz);
    a.alternar(src);
    a.elegir(m);
    a.foco = true;
    a.dibujar(&s, p, Rect::new(0, ALTO_PESTANAS + 10, 360, 330), 0);
    let mut li = Lista::nueva();
    li.elegir(Some(2));
    li.foco = true;
    let filas = ["Fresa 6 mm", "Fresa 8 mm", "Broca 5 mm", "Sierra 3 mm", "Cuchilla en V 90°"];
    li.dibujar(&s, p, Rect::new(390, ALTO_PESTANAS + 10, 350, 200), 0, filas.len(), |i| filas[i]);
    marca(&s, p, (200, 60), (82, 16), 1); // modificada
    marca(&s, p, (360, 70), (128, 26), 2); // elegida
    l.guardar(dir, &format!("pestanas-lista-arbol{sufijo}"));
}

fn dialogos(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_interfaz::{Dialogo, TipoDialogo};
    let pantalla = Rect::new(0, 0, 760, 360);
    let casos: [(&str, &dyn Fn(&mut Dialogo) -> bool); 3] = [
        ("dialogo-mensaje", &|d| d.mensaje("Listo", "El programa se guardó en pieza.nc.")),
        ("dialogo-pregunta", &|d| d.abrir(TipoDialogo::Advertencia, "Cambios sin guardar", "¿Guardar «pieza.nc» antes de cerrar?", &["Guardar", "No guardar", "Cancelar"])),
        ("dialogo-entrada", &|d| d.entrada("Renombrar", "El nombre nuevo del archivo:", "pieza.nc")),
    ];
    for (nombre, abrir) in casos {
        let mut d = Dialogo::nuevo();
        assert!(abrir(&mut d), "entra");
        let mut l = Lienzo::nuevo(760, 360, p.escritorio);
        let s = l.s();
        d.dibujar(&s, p, pantalla, 0);
        if nombre == "dialogo-pregunta" {
            marca(&s, p, (120, 60), (189, 103), 1); // el ícono del tipo
            marca(&s, p, (640, 260), (540, 186), 2); // el sugerido, a la derecha
            marca(&s, p, (640, 60), (578, 93), 3); // cerrar = cancelar
        }
        l.guardar(dir, &format!("{nombre}{sufijo}"));
    }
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

fn avisos_y_divisor(dir: &str, p: &Paleta, sufijo: &str) {
    use rustgraph_interfaz::herramientas::Divisor;
    use rustgraph_interfaz::{dibujar_aviso, dibujar_progreso, CampoLinea};
    let mut l = Lienzo::nuevo(760, 300, p.fondo);
    let s = l.s();
    let mut dv = Divisor::nuevo(260, true, 120);
    let area = Rect::new(0, 0, 760, 300);
    let (izq, _, der) = dv.partir(area);
    s.fill_rect(izq, p.vista);
    s.fill_rect(der, p.fondo);
    dv.dibujar(&s, p, area);
    dibujar_aviso(&s, p, Point2D::new(60, 60), "Abrir una carpeta (Ctrl+O)", area, &Fuente::PEQUENA);
    dibujar_progreso(&s, p, Rect::new(300, 40, 400, 8), 64, 100);
    rotulo(&s, p, 300, 56, "progreso: 64 de 100");
    let mut c = CampoLinea::nuevo();
    c.fijar("pieza.nc");
    c.foco = true;
    c.dibujar(&s, p, Rect::new(300, 100, 300, 34), "Nombre del archivo");
    rotulo(&s, p, 300, 140, "campo de una línea (UTF-8)");
    marca(&s, p, (230, 200), (260, 150), 1); // divisor
    l.guardar(dir, &format!("avisos-divisor{sufijo}"));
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

/// Un paso: su nombre, lo que pinta y una guía (líneas de puntos) que se ve solo en su celda.
struct Paso<'a> {
    nombre: String,
    /// 0 = suelto. Los pasos de un mismo `Estilo` comparten grupo: cada uno lo pinta entero
    /// hasta su capa, así que solo se dibuja el último del grupo que ya llegó.
    grupo: u32,
    dibujar: Box<dyn Fn(&Surface) + 'a>,
    guia: Option<Box<dyn Fn(&Surface) + 'a>>,
}

impl<'a> Paso<'a> {
    fn nuevo(nombre: &str, dibujar: impl Fn(&Surface) + 'a) -> Self {
        Paso { nombre: nombre.into(), grupo: 0, dibujar: Box::new(dibujar), guia: None }
    }
    fn guia(nombre: &str, guia: impl Fn(&Surface) + 'a) -> Self {
        Paso { nombre: nombre.into(), grupo: 0, dibujar: Box::new(|_| {}), guia: Some(Box::new(guia)) }
    }
}

/// Pinta los pasos `0..=hasta` (y la guía del último, si se pide).
fn armar(s: &Surface, pasos: &[Paso], hasta: usize, guias: bool) {
    for i in 0..=hasta {
        let g = pasos[i].grupo;
        if i < hasta && g != 0 && pasos[i + 1].grupo == g {
            continue;
        }
        (pasos[i].dibujar)(s);
    }
    if guias {
        if let Some(g) = &pasos[hasta].guia {
            g(s);
        }
    }
}

/// El nombre de una capa de un estilo, para el rótulo.
fn nombre_capa(c: &Capa) -> &'static str {
    match c {
        Capa::Sombra { .. } => "sombra",
        Capa::Relleno(Pintura::Solido(_)) => "relleno",
        Capa::Relleno(Pintura::Vertical(..)) => "relleno degradado",
        Capa::SombraInterior { .. } => "sombra interior",
        Capa::Biselado { .. } => "biselado",
        Capa::Borde { lado: Lado::Fuera, .. } => "anillo (borde afuera)",
        Capa::Borde { .. } => "borde",
        Capa::Resplandor { .. } => "resplandor",
        Capa::Ruido { .. } => "ruido",
    }
}

/// Un paso por cada capa de `e` que se pinta en `estado` (como `pintar_estilo`, de abajo arriba).
fn pasos_estilo<'a>(v: &mut Vec<Paso<'a>>, grupo: u32, quien: &str, r: Rect, radio: u32, e: Estilo, estado: u8) {
    for (i, c) in e.capas.iter().enumerate() {
        let Some(c) = c else { continue };
        if c.cuando & estado == 0 {
            continue;
        }
        let mut parcial = e;
        for j in i + 1..parcial.capas.len() {
            parcial.capas[j] = None;
        }
        v.push(Paso {
            nombre: format!("{quien}: {}", nombre_capa(&c.capa)),
            grupo,
            dibujar: Box::new(move |s| s.pintar_estilo(r, radio, &parcial, estado)),
            guia: None,
        });
    }
}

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

/// La tira de unos pasos, más el widget de verdad al final; antes comprueba que sean iguales.
#[allow(clippy::too_many_arguments)]
fn tira_pasos(dir: &str, archivo: &str, t: &Theme, titulo_txt: &str, tam: (u32, u32), cols: usize, pasos: &[Paso], real: &dyn Fn(&Surface)) {
    let (cw, ch) = tam;
    let mut a = Lienzo::nuevo(cw, ch, t.fondo_panel);
    let mut b = Lienzo::nuevo(cw, ch, t.fondo_panel);
    armar(&a.s(), pasos, pasos.len() - 1, false);
    real(&b.s());
    assert!(a.px == b.px, "{archivo}: los pasos ya no dan lo mismo que el draw del widget: hay que poner la tira al día");
    let mut nombres: Vec<String> = pasos.iter().map(|p| p.nombre.clone()).collect();
    nombres.push("el widget de verdad: su draw()".into());
    let n = pasos.len();
    tira(dir, archivo, &t.paleta, t.fondo_app, t.fondo_panel, titulo_txt, tam, cols, &nombres, true, &|s, i| {
        if i < n {
            armar(s, pasos, i, true)
        } else {
            real(s)
        }
    });
}

fn negrita(s: &Surface, x: i32, y: i32, t: &str, c: Rgb) {
    dibujar_texto_con(s, x, y, t, &Fuente::NEGRITA, c);
}

fn ancho_negrita(t: &str) -> i32 {
    rustgraph_texto::ancho_texto_con(t, &Fuente::NEGRITA) as i32
}

/// El botón, paso a paso: el mismo orden que `Button::draw`.
fn boton_pasos(dir: &str, t: &Theme, archivo: &str, variante: Variante, hover: bool, foco: bool) {
    let r = Rect::new(30, 26, 140, 40);
    let estado = estado_de(false, hover, foco);
    let (estilo, color) = match variante {
        Variante::Sugerido => (t.boton_sugerido, t.paleta.sobre_acento),
        Variante::Destructivo => (t.boton_destructivo, t.paleta.sobre_acento),
        _ => (t.boton, t.texto),
    };
    let mut v = vec![Paso::guia("el lugar: rect()", move |s| puntos(s, r))];
    pasos_estilo(&mut v, 1, "estilo", r, t.corner_radius, estilo, estado);
    let plano = t.plano;
    v.push(Paso::nuevo(if plano { "texto en negrita, centrado" } else { "texto, centrado" }, move |s| {
        let ht = rustgraph_texto::alto_texto() as i32;
        let ty = r.y + (r.h as i32 - ht) / 2;
        if plano {
            negrita(s, r.x + (r.w as i32 - ancho_negrita("Guardar")) / 2, ty, "Guardar", color);
        } else {
            let w = rustgraph_texto::ancho_texto("Guardar") as i32;
            rustgraph_texto::dibujar_texto(s, r.x + (r.w as i32 - w) / 2, ty, "Guardar", color);
        }
    }));
    let real = move |s: &Surface| {
        let mut b = Button::nuevo("Guardar", r).con_variante(variante);
        b.hover = hover;
        b.focus = foco;
        b.draw(s, t);
    };
    let que = match (hover, foco) {
        (true, true) => "puntero encima y foco",
        (_, true) => "con foco",
        (true, _) => "con el puntero encima",
        _ => "en reposo",
    };
    tira_pasos(dir, archivo, t, &format!("Cómo se arma un botón ({que}), paso a paso"), (200, 92), 4, &v, &real);
}

fn casilla_pasos(dir: &str, t: &Theme, sufijo: &str) {
    let r = Rect::new(20, 30, 170, 20);
    let lado = r.w.min(r.h).min(20);
    let caja = Rect::new(r.x, r.y + (r.h as i32 - lado as i32) / 2, lado, lado);
    let estado = estado_de(false, false, true);
    let p = t.paleta;
    let mut v = vec![Paso::guia("el lugar y la caja (20 × 20)", move |s| {
        puntos(s, Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4));
        puntos(s, caja);
    })];
    pasos_estilo(&mut v, 1, "estilo marcada", caja, lado / 4, t.casilla_marcada, estado);
    v.push(Paso::nuevo("la tilde (ícono Marca)", move |s| Icono::Marca.dibujar(s, caja.x + 2, caja.y + 2, lado - 4, p.sobre_acento)));
    let texto = t.texto;
    v.push(Paso::nuevo("el nombre, 8 px a la derecha", move |s| {
        let ty = r.y + (r.h as i32 - rustgraph_texto::alto_texto() as i32) / 2;
        rustgraph_texto::dibujar_texto(s, r.x + lado as i32 + 8, ty, "Mostrar malla", texto);
    }));
    let real = move |s: &Surface| {
        let mut c = Checkbox::nuevo("Mostrar malla", r);
        c.marcado = true;
        c.focus = true;
        c.draw(s, t);
    };
    tira_pasos(dir, &format!("casilla-pasos{sufijo}"), t, "Cómo se arma una casilla (marcada, con foco), paso a paso", (210, 80), 4, &v, &real);
}

fn deslizador_pasos(dir: &str, t: &Theme, sufijo: &str) {
    let r = Rect::new(14, 26, 330, 28);
    let mut sl = Slider::nuevo("Paso", r, 0, 120);
    sl.valor = 60;
    sl.focus = true;
    let (rx, rw) = sl.riel(r);
    let tx = sl.thumb_x(r);
    let track = Rect::new(rx, r.y + r.h as i32 / 2 - 2, rw as u32, 4);
    let d = 18u32;
    let pomo = Rect::new(tx - d as i32 / 2, r.y + (r.h as i32 - d as i32) / 2, d, d);
    let p = t.paleta;
    let texto_x = rx + rw + 18;
    let ty = r.y + (r.h as i32 - rustgraph_texto::alto_texto() as i32) / 2;
    let mut v = vec![Paso::guia("el lugar; riel() aparta el texto", move |s| {
        puntos(s, r);
        puntos(s, Rect::new(rx, r.y + 4, rw as u32, r.h - 8));
    })];
    pasos_estilo(&mut v, 1, "riel (4 px)", track, 2, t.slider_riel, NORMAL);
    v.push(Paso::nuevo("tramo hecho, con el acento", move |s| {
        s.fill_rounded_rect(Rect::new(track.x, track.y, (tx - track.x).max(0) as u32, track.h), 2, p.acento)
    }));
    pasos_estilo(&mut v, 2, "pomo", pomo, d / 2, t.slider_pomo, estado_de(false, false, true));
    let texto = t.texto;
    v.push(Paso::nuevo("el nombre", move |s| rustgraph_texto::dibujar_texto(s, texto_x, ty, "Paso", texto)));
    v.push(Paso::nuevo("el valor, tenue", move |s| {
        let w = rustgraph_texto::ancho_texto("Paso") as i32;
        rustgraph_texto::dibujar_texto(s, texto_x + w + 6, ty, "60", p.texto_tenue)
    }));
    let real = move |s: &Surface| sl.draw(s, t);
    tira_pasos(dir, &format!("deslizador-pasos{sufijo}"), t, "Cómo se arma un deslizador (valor 60 de 0 a 120, con foco), paso a paso", (360, 80), 3, &v, &real);
}

fn panel_pasos(dir: &str, t: &Theme, sufijo: &str) {
    let r = Rect::new(16, 14, 250, 150);
    let mut panel = Panel::nuevo("ajustes", r);
    assert!(panel.agregar_label_auto(Label::nuevo("t", Rect::new(0, 0, 0, 0), "Ajustes de la pieza")));
    assert!(panel.agregar_checkbox_auto(Checkbox::nuevo("Mostrar malla", Rect::new(0, 0, 0, 0))));
    assert!(panel.agregar_boton_auto(Button::nuevo("Aceptar", Rect::new(0, 0, 120, 34)).con_variante(Variante::Sugerido)));
    let panel = &panel;
    let mut v = vec![Paso::guia("el lugar del panel", move |s| puntos(s, r))];
    pasos_estilo(&mut v, 1, "estilo del panel", r, t.radio_ventana, t.panel, NORMAL);
    v.push(Paso::nuevo("los botones", move |s| panel.botones.iter().flatten().for_each(|b| b.draw(s, t))));
    v.push(Paso::nuevo("las etiquetas", move |s| panel.labels.iter().flatten().for_each(|l| l.draw(s, t))));
    v.push(Paso::nuevo("las casillas (y deslizadores)", move |s| panel.checkboxes.iter().flatten().for_each(|c| c.draw(s, t))));
    let real = move |s: &Surface| panel.draw(s, t);
    tira_pasos(dir, &format!("panel-pasos{sufijo}"), t, "Cómo se arma un panel: su estilo y después cada hijo, por tipo", (282, 180), 4, &v, &real);
}

fn ventana_pasos(dir: &str, t: &Theme, sufijo: &str) {
    let r = Rect::new(18, 16, 300, 200);
    let mut ve = Ventana::nuevo("v", r, "Ajustes");
    assert!(ve.agregar_label_auto(Label::nuevo("t", Rect::new(0, 0, 0, 0), "Medidas de la pieza")));
    assert!(ve.agregar_checkbox_auto(Checkbox::nuevo("Mostrar malla", Rect::new(0, 0, 0, 0))));
    let p = t.paleta;
    let hc = t.alto_cabecera.min(r.h);
    let rad = t.radio_ventana;
    let mut forma = t.ventana;
    for c in forma.capas.iter_mut().flatten() {
        if let Capa::Relleno(_) = c.capa {
            c.capa = Capa::Relleno(Pintura::Solido(p.cabecera));
        }
    }
    let mut v = vec![Paso::guia("el lugar y la cabecera (46 px)", move |s| {
        puntos(s, r);
        puntos(s, Rect::new(r.x + 2, r.y + 2, r.w - 4, hc - 4));
    })];
    pasos_estilo(&mut v, 1, "forma entera", r, rad, forma, NORMAL);
    v.push(Paso::nuevo("el cuerpo, color fondo", move |s| {
        let cuerpo = Rect::new(r.x + 1, r.y + hc as i32, r.w.saturating_sub(2), r.h - hc - 1);
        s.fill_rect(Rect::new(cuerpo.x, cuerpo.y, cuerpo.w, rad.min(cuerpo.h)), p.fondo);
        let solo = Estilo::vacio().con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL);
        s.pintar_estilo(cuerpo, rad.saturating_sub(1), &solo, NORMAL);
    }));
    v.push(Paso::nuevo("la raya bajo la cabecera", move |s| s.fill_rect(Rect::new(r.x + 1, r.y + hc as i32 - 1, r.w.saturating_sub(2), 1), p.borde())));
    v.push(Paso::nuevo("el título, negrita y al medio", move |s| {
        let tx = r.x + (r.w as i32 - ancho_negrita("Ajustes")) / 2;
        negrita(s, tx, r.y + (hc as i32 - rustgraph_texto::alto_texto() as i32) / 2, "Ajustes", p.texto);
    }));
    let bc = ve.rect_cerrar(t);
    let boton = t.boton;
    v.push(Paso::nuevo("cerrar: botón redondo", move |s| s.pintar_estilo(bc, bc.w / 2, &boton, NORMAL)));
    v.push(Paso::nuevo("cerrar: ícono X", move |s| Icono::Cerrar.dibujar(s, bc.x + 4, bc.y + 4, 16, p.texto)));
    let ve = &ve;
    v.push(Paso::nuevo("el contenido (sus hijos)", move |s| {
        ve.panel.labels.iter().flatten().for_each(|l| l.draw(s, t));
        ve.panel.checkboxes.iter().flatten().for_each(|c| c.draw(s, t));
    }));
    let real = move |s: &Surface| ve.draw(s, t);
    tira_pasos(dir, &format!("ventana-pasos{sufijo}"), t, "Cómo se arma una ventana, paso a paso", (336, 236), 4, &v, &real);
}

fn combo_pasos(dir: &str, t: &Theme, sufijo: &str) {
    let r = Rect::new(14, 14, 200, 34);
    let opciones = ["Desbaste", "Acabado", "Ranurado"];
    let mut cb = ComboBox::nuevo("op", r, &opciones).expect("entran");
    cb.seleccionada = 1;
    cb.abierta = true;
    let p = t.paleta;
    let ht = rustgraph_texto::alto_texto() as i32;
    let li = if r.h >= 28 { 16 } else { r.h.saturating_sub(8).max(10) };
    let (fila, pad) = (30i32, 6i32);
    let lista = Rect::new(r.x, r.y + r.h as i32 + 4, r.w.max(120), (opciones.len() as i32 * fila + pad * 2) as u32);
    let celda = move |i: usize| Rect::new(lista.x + pad, lista.y + pad + i as i32 * fila, lista.w - pad as u32 * 2, fila as u32);
    let mut v = vec![Paso::guia("el lugar", move |s| puntos(s, r))];
    pasos_estilo(&mut v, 1, "estilo (abierta = presionado)", r, t.corner_radius, t.boton, PRESIONADO);
    v.push(Paso::nuevo("la opción elegida", move |s| rustgraph_texto::dibujar_texto(s, r.x + 10, r.y + (r.h as i32 - ht) / 2, "Acabado", p.texto)));
    v.push(Paso::nuevo("la flecha (ícono Abajo)", move |s| {
        Icono::Abajo.dibujar(s, r.x + r.w as i32 - li as i32 - 8, r.y + (r.h as i32 - li as i32) / 2, li, p.texto)
    }));
    v.push(Paso::guia("la lista: 4 px abajo, 30 por fila", move |s| puntos(s, lista)));
    pasos_estilo(&mut v, 2, "lista emergente", lista, t.radio_ventana, t.emergente, NORMAL);
    v.push(Paso::nuevo("la fila elegida: fondo y tilde", move |s| {
        let c = celda(1);
        s.fill_rounded_rect(c, 6, p.seleccion());
        Icono::Marca.dibujar(s, c.x + c.w as i32 - 24, c.y + (fila - 16) / 2, 16, p.texto);
    }));
    v.push(Paso::nuevo("los textos de las filas", move |s| {
        for (i, o) in opciones.iter().enumerate() {
            let c = celda(i);
            rustgraph_texto::dibujar_texto(s, c.x + 10, c.y + (fila - ht) / 2, o, p.texto);
        }
    }));
    let real = move |s: &Surface| cb.draw(s, t);
    tira_pasos(dir, &format!("combo-pasos{sufijo}"), t, "Cómo se arma una lista desplegable (abierta), paso a paso", (232, 172), 4, &v, &real);
}

/// El campo de texto: los dos pases de su dibujo, mostrados por estados (es el mismo `dibujar`).
fn campo_pasos(dir: &str, t: &Theme, sufijo: &str) {
    use rustgraph_entrada_texto::{Campo, PARPADEO_NS};
    let p = t.paleta;
    let r = Rect::new(14, 24, 300, 34);
    // (rótulo, texto, foco, seleccionar todo, momento: 0 = cursor a la vista)
    let casos: [(&str, &str, bool, bool, u64); 6] = [
        ("pase 1 sin foco: borde fino y relleno", "", false, false, 0),
        ("pase 2: el marcador (vacío, sin foco)", "", false, false, 0),
        ("con foco: borde de acento y resplandor", "", true, false, PARPADEO_NS),
        ("pase 2: el texto (recortado a la caja)", "tapa lateral", true, false, PARPADEO_NS),
        ("pase 2: + el cursor (parpadea)", "tapa lateral", true, false, 0),
        ("pase 2: la selección, debajo del texto", "tapa lateral", true, true, 0),
    ];
    let nombres: Vec<String> = casos.iter().map(|c| c.0.to_string()).collect();
    tira(dir, &format!("campo-pasos{sufijo}"), &p, t.fondo_app, t.fondo_panel, "Cómo se arma un campo de texto: dos pases, el marco y después el contenido", (330, 80), 3, &nombres, false, &|s, i| {
        let (_, texto, foco, todo, momento) = casos[i];
        let mut c = Campo::nuevo();
        c.con_texto(texto).expect("entra");
        c.poner_foco(foco);
        if todo {
            c.seleccionar_todo();
        }
        let marcador = if i == 0 { "" } else { "Nombre de la pieza" };
        c.dibujar(s, &p, r, momento, marcador);
        if i == 0 {
            puntos(s, Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4));
        }
    });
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
    let dir = std::env::args().nth(1).unwrap_or_else(|| "rustgraph/docs/manual/img".into());
    std::fs::create_dir_all(&dir).unwrap();
    for (t, sufijo) in [(Theme::plano_oscuro(), ""), (Theme::plano_claro(), "-claro")] {
        let p = t.paleta;
        boton(&dir, &t, sufijo);
        boton_efectos(&dir, &t, sufijo);
        casilla_y_deslizador(&dir, &t, sufijo);
        etiqueta_panel_grilla(&dir, &t, sufijo);
        ventana(&dir, &t, sufijo);
        combo_y_menu(&dir, &t, sufijo);
        arbol_ui(&dir, &t, sufijo);
        campo(&dir, &t, sufijo);
        caja_logica(&dir, &p, sufijo);
        caja_capas(&dir, &p, sufijo);
        menus_y_barras(&dir, &p, sufijo);
        pestanas_lista_arbol(&dir, &p, sufijo);
        dialogos(&dir, &p, sufijo);
        archivos(&dir, &p, sufijo);
        avisos_y_divisor(&dir, &p, sufijo);
        editor_y_terminal(&dir, &p, sufijo);
        objeto_universal(&dir, &p, sufijo);
        boton_pasos(&dir, &t, &format!("boton-pasos{sufijo}"), Variante::Sugerido, false, true);
        boton_pasos(&dir, &t, &format!("boton-pasos-hover{sufijo}"), Variante::Normal, true, false);
        casilla_pasos(&dir, &t, sufijo);
        deslizador_pasos(&dir, &t, sufijo);
        panel_pasos(&dir, &t, sufijo);
        ventana_pasos(&dir, &t, sufijo);
        combo_pasos(&dir, &t, sufijo);
        campo_pasos(&dir, &t, sufijo);
        caja_pasos(&dir, &p, sufijo);
        boton_del_tensor::con_su_tensor(&dir, &p, sufijo);
        boton_del_tensor::capas(&dir, &p, sufijo);
        boton_del_tensor::vueltas(&dir, &p, sufijo);
        boton_del_tensor::que_tocar(&dir, &p, sufijo);
        tensores::todas_las_fichas(&dir, &p, sufijo);
    }
    // El mismo botón con un tema clásico: su estilo tiene más capas (sombra, degradado, bisel…).
    boton_pasos(&dir, &Theme::por_defecto(), "boton-pasos-clasico", Variante::Normal, true, true);
    temas(&dir);
}
