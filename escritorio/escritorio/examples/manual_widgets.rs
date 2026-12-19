//! Las imágenes del manual: cada widget de RustGraph dibujado en su PNG, con sus estados, sus
//! variantes de color y de efectos, y círculos numerados que el manual explica punto por punto.
//! Dibuja en memoria (sin pantalla) con el mismo código que usan las apps.
//!
//!     cargo run --release -p escritorio --example manual_widgets -- rustgraph/docs/manual/img
//!
//! Cada imagen sale en dos versiones: `nombre.png` (tema oscuro) y `nombre-claro.png`.

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{Icono, Paleta};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, FOCO, HOVER, NORMAL, PRESIONADO};
use rustgraph_texto::{dibujar_texto_con, Fuente};
use rustgraph_widgets::*;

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
    let _ = p;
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
    bm.fijar_habilitado(3, false);
    bm.dibujar(&s, p, barra);
    bm.procesar(&Evento::MouseClick(Point2D::new(20, 16)), barra);
    bm.dibujar(&s, p, barra);
    let mut bh = BarraHerramientas::nueva(&HERRAMIENTAS);
    bh.fijar_activo(3, true);
    bh.dibujar(&s, p, Rect::new(300, 0, 460, 34));
    let mut mc = MenuContextual::nuevo();
    mc.abrir(&CONTEXTUAL, Point2D::new(460, 150));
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
    l.guardar(dir, &format!("objeto-universal{sufijo}"));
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
        menus_y_barras(&dir, &p, sufijo);
        pestanas_lista_arbol(&dir, &p, sufijo);
        dialogos(&dir, &p, sufijo);
        archivos(&dir, &p, sufijo);
        avisos_y_divisor(&dir, &p, sufijo);
        editor_y_terminal(&dir, &p, sufijo);
        objeto_universal(&dir, &p, sufijo);
    }
    temas(&dir);
}
