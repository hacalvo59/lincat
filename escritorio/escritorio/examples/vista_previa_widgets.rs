//! Vista previa de los temas planos, sin pantalla: dibuja en memoria y guarda un PPM.
//!     cargo run -p escritorio --example vista_previa_widgets -- salida.ppm
use motor::Rect;
use rustgraph_render::Surface;
use rustgraph_widgets::*;
use escritorio::objeto::ObjetoUniversal;
use bus::Evento;
use motor::Point2D;
use std::io::Write;

const W: u32 = 760;
const H: u32 = 640;

fn escena(s: &Surface, t: &Theme, ox: i32) {
    s.fill_rect(Rect::new(ox, 0, W, H), t.fondo_app);
    let p = t.paleta;

    // Ventana de escritorio (bus) inactiva detrás
    let vb = ObjetoUniversal::ventana(2, Rect::new(ox + 420, 300, 300, 180), "Vista 3D");
    vb.dibujar(s, &p, &escritorio::contenido::Contenido::vacio());

    // Ventana principal
    let x = ox + 30;
    let y = 30;
    let mut win = Ventana::nuevo("w", Rect::new(x, y, 460, 420), "RustGraph");
    let yc = y + t.alto_cabecera as i32 + 16;
    assert!(win.agregar_boton(Button::nuevo("Abrir", Rect::new(x + 20, yc, 100, 34)).con_icono(Icono::Carpeta)), "la ventana lleva a lo sumo 8 de cada tipo");
    assert!(win.agregar_boton(Button::nuevo("Guardar", Rect::new(x + 130, yc, 100, 34)).con_variante(Variante::Sugerido)), "la ventana lleva a lo sumo 8 de cada tipo");
    assert!(win.agregar_boton(Button::nuevo("Borrar", Rect::new(x + 240, yc, 90, 34)).con_variante(Variante::Destructivo)), "la ventana lleva a lo sumo 8 de cada tipo");
    assert!(win.agregar_boton(Button::nuevo("#buscar", Rect::new(x + 340, yc, 34, 34)).con_icono(Icono::Buscar)), "la ventana lleva a lo sumo 8 de cada tipo");
    let mut b_hover = Button::nuevo("#ajustes", Rect::new(x + 384, yc, 34, 34)).con_icono(Icono::Ajustes);
    b_hover.hover = true;
    assert!(win.agregar_boton(b_hover), "la ventana lleva a lo sumo 8 de cada tipo");
    let mut c1 = Checkbox::nuevo("Mostrar malla", Rect::new(x + 20, yc + 56, 20, 20));
    c1.marcado = true;
    assert!(win.agregar_checkbox(c1), "la ventana lleva a lo sumo 8 de cada tipo");
    assert!(win.agregar_checkbox(Checkbox::nuevo("Ajustar a la grilla", Rect::new(x + 20, yc + 88, 20, 20))), "la ventana lleva a lo sumo 8 de cada tipo");
    let mut sl = Slider::nuevo("Paso", Rect::new(x + 20, yc + 124, 240, 28), 16, 120);
    sl.valor = 48;
    sl.focus = true;
    assert!(win.agregar_slider(sl), "la ventana lleva a lo sumo 8 de cada tipo");
    assert!(win.agregar_label(Label::nuevo("l", Rect::new(x + 20, yc + 170, 300, 16), "Tab mueve el foco - Esc sale")), "la ventana lleva a lo sumo 8 de cada tipo");
    win.draw(s, t);

    // Tarjeta (panel) con íconos
    let card = Panel::nuevo("card", Rect::new(x + 20, yc + 196, 420, 90));
    card.draw(s, t);
    for (i, ic) in Icono::TODOS.iter().enumerate() {
        let cx = x + 34 + (i as i32 % 10) * 40;
        let cy = yc + 210 + (i as i32 / 10) * 36;
        ic.dibujar(s, cx, cy, 16, p.texto);
    }

    // Combo abierto
    let mut combo = ComboBox::nuevo("c", Rect::new(x + 280, yc + 52, 160, 34), &["Milímetros", "Pulgadas", "Puntos"]).expect("3 opciones entran");
    combo.update(&Evento::MouseClick(Point2D::new(x + 290, yc + 60)));
    combo.seleccionada = 0;
    combo.draw(s, t);

    // Muestra de la fuente
    use rustgraph_texto::{dibujar_texto_con, Fuente};
    let fy = 486;
    let lineas = [
        "ABCDEFGHIJKLMNÑOPQRSTUVWXYZ 0123456789",
        "abcdefghijklmnñopqrstuvwxyz áéíóú ü ç ¿?¡!",
        "Ø25 ±0,05 mm · 45° · R12,5 · 3×M8 · 10 µm · (x+y)/2 = {a; b} [100%] #3 & @ $ €",
    ];
    for (i, l) in lineas.iter().enumerate() {
        dibujar_texto_con(s, ox + 30, fy + i as i32 * 24, l, &Fuente::NORMAL, p.texto);
    }
    dibujar_texto_con(s, ox + 30, fy + 74, "Diseño de mobiliario", &Fuente::TITULO.negrita(), p.texto);
    dibujar_texto_con(s, ox + 330, fy + 82, "Texto secundario pequeño", &Fuente::PEQUENA, p.texto_tenue);
}

fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "vista_previa.ppm".into());
    let mut buf = vec![0u32; (W * 2 * H) as usize];
    let s = unsafe { Surface::new(buf.as_mut_ptr(), W * 2, H, W * 2, 16, 8, 0) };
    escena(&s, &Theme::plano_claro(), 0);
    escena(&s, &Theme::plano_oscuro(), W as i32);
    let mut f = std::fs::File::create(&ruta).unwrap();
    write!(f, "P6\n{} {}\n255\n", W * 2, H).unwrap();
    let mut out = Vec::with_capacity(buf.len() * 3);
    for p in &buf { out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]); }
    f.write_all(&out).unwrap();
    eprintln!("guardado {ruta}");
}
