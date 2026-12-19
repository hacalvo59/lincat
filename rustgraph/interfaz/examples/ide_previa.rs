//! Las piezas de la interfaz juntas, como un IDE (dibujado en un PNG): el explorador en árbol, las
//! pestañas, el editor, la terminal y los divisores; con el menú del botón derecho abierto.
//!
//!     cargo run -p rustgraph-interfaz --example ide_previa -- salida.png [oscuro|claro]

use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_editor::{lenguaje, Editor, TipoMarca};
use rustgraph_interfaz::{Arbol, Distribucion, ItemMenu, MenuContextual, Pestanas, ALTO_PESTANAS, NODO_VACIO};
use rustgraph_render::Surface;
use rustgraph_terminal::{celdas_memoria, Terminal, CELDA_VACIA};
use rustgraph_texto::Fuente;

const EXPLORADOR: u16 = 1;
const EDITOR: u16 = 2;
const TERMINAL: u16 = 3;

const CODIGO: &str = "//! Ejemplo: un programa de fresado en código W.\nuse motor::q64::Q64;\n\nfn main() {\n    let pieza = Pieza::nueva(400, 180, 18);\n    for agujero in pieza.agujeros() {\n        // taladrar a la profundidad del setup\n        taladrar(agujero, Q64::de_entero(12));\n    }\n    println!(\"listo\");\n}\n";

const MENU: &[ItemMenu] = &[
    ItemMenu::nuevo("Abrir", "Enter", 1),
    ItemMenu::nuevo("Renombrar", "F2", 2),
    ItemMenu::nuevo("Borrar", "Supr", 3),
    ItemMenu::nuevo("Nuevo archivo", "Ctrl+N", 4).con_separador(),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let salida = args.get(1).map(String::as_str).unwrap_or("ide.png");
    let p = if args.get(2).map(String::as_str) == Some("claro") { Paleta::clara() } else { Paleta::oscura() };
    let (w, h) = (1280u32, 760u32);
    let pantalla = Rect::new(0, 0, w, h);

    // La distribución: explorador | (editor / terminal).
    let mut d = Distribucion::con_panel(EDITOR);
    d.dividir(EDITOR, EXPLORADOR, true, 210, false);
    d.dividir(EDITOR, TERMINAL, false, 700, true);

    // El explorador.
    let mut nodos = vec![NODO_VACIO; 64];
    let mut textos = vec![0u8; 1024];
    let mut arbol = Arbol::nuevo(&mut nodos, &mut textos);
    let raiz = arbol.agregar(None, b"lincat", true, 0).unwrap();
    let src = arbol.agregar(Some(raiz), b"src", true, 0).unwrap();
    let main_rs = arbol.agregar(Some(src), b"main.rs", false, 0).unwrap();
    arbol.agregar(Some(src), b"pieza.rs", false, 0).unwrap();
    arbol.agregar(Some(src), b"taladro.rs", false, 0).unwrap();
    let docs = arbol.agregar(Some(raiz), b"docs", true, 0).unwrap();
    arbol.agregar(Some(docs), b"norma.txt", false, 0).unwrap();
    arbol.agregar(Some(raiz), b"Cargo.toml", false, 0).unwrap();
    arbol.agregar(Some(raiz), b"pieza.cw", false, 0).unwrap();
    arbol.alternar(raiz);
    arbol.alternar(src);
    arbol.elegir(main_rs);
    arbol.foco = true;

    // Las pestañas y el editor.
    let mut pestanas = Pestanas::nuevas();
    pestanas.agregar("pieza.cw", 0);
    pestanas.agregar("main.rs", 1);
    pestanas.agregar("norma.txt", 2);
    pestanas.marcar_modificada(0, true);
    pestanas.elegir(1);
    let mut almacen = vec![0u8; 64 * 1024];
    let mut editor = Editor::nuevo(&mut almacen).expect("la memoria alcanza");
    editor.cargar(CODIGO.as_bytes()).unwrap();
    editor.poner_lenguaje(&lenguaje::RUST);
    editor.minimapa = true;
    editor.margen_derecho = Some(100);
    editor.marcar(8, TipoMarca::Marcador);
    editor.ir_a_linea_columna(8, 9);
    editor.poner_foco(true);

    // La terminal.
    let mut celdas = vec![CELDA_VACIA; celdas_memoria(150, 12, 100)];
    let mut terminal = Terminal::nueva(&mut celdas, 150, 12).unwrap();
    terminal.recibir(b"\x1b[32m~/lincat\x1b[0m $ cargo test -p rustgraph-interfaz\r\n   Compiling rustgraph-interfaz v0.1.0\r\n    Finished `test` profile\r\ntest result: \x1b[32mok\x1b[0m. 20 passed; 0 failed\r\n\x1b[32m~/lincat\x1b[0m $ ");

    // El menú del botón derecho, abierto sobre el explorador.
    let mut menu = MenuContextual::nuevo();

    let mut px = vec![0u32; (w * h) as usize];
    // SAFETY: `px` vive hasta el final y mide w × h.
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    s.clear(p.fondo);
    d.paneles(pantalla, |id, r| match id {
        EXPLORADOR => {
            arbol.dibujar(&s, &p, r, 0);
            assert!(menu.abrir(MENU, Point2D::new(r.x + 90, r.y + 4 * 24 + 10)));
        }
        EDITOR => {
            let (barra, resto) = (Rect::new(r.x, r.y, r.w, ALTO_PESTANAS as u32), Rect::new(r.x, r.y + ALTO_PESTANAS, r.w, r.h - ALTO_PESTANAS as u32));
            pestanas.dibujar(&s, &p, barra);
            editor.dibujar(&s, &p, resto, 0);
        }
        TERMINAL => terminal.dibujar(&s, &p, r, &Fuente::MONO),
        _ => {}
    });
    d.dibujar(&s, &p, pantalla);
    menu.dibujar(&s, &p, pantalla);
    rustgraph_png::guardar_surface_png(salida, &s).unwrap();
    println!("guardado en {salida}");
}
