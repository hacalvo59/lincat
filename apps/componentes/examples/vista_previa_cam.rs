//! Vista previa de los componentes en una pantalla tipo CAM (sin hardware).
//!
//!     cargo run -p componentes --example vista_previa_cam -- salida.png [oscuro|claro] [dialogo]

use rustgraph_aspecto::{Icono, Paleta};
use componentes::dialogo::{DialogoArchivo, ModoDialogo};
use componentes::editor::Editor;
use componentes::herramientas::{BarraHerramientas, BotonHerramienta, Divisor, ALTO_HERRAMIENTAS};
use componentes::menu::{BarraMenu, ItemMenu, Menu, ALTO_BARRA};
use componentes::reproduccion::{Reproduccion, ALTO_REPRODUCCION};
use componentes::vista::VistaTrayectoria;
use motor::Rect;
use rustgraph_render::Surface;
use rustgraph_texto::{dibujar_texto_con, Fuente};

const ARCHIVO: &[ItemMenu] = &[
    ItemMenu::nuevo("Nuevo", "Ctrl+N", 1),
    ItemMenu::nuevo("Abrir…", "Ctrl+O", 2),
    ItemMenu::nuevo("Guardar", "Ctrl+S", 3),
    ItemMenu::nuevo("Guardar como…", "Ctrl+Mayús+S", 4),
    ItemMenu::nuevo("Importar DXF…", "", 5).con_separador(),
    ItemMenu::nuevo("Exportar a la CNC…", "", 6),
    ItemMenu::nuevo("Salir", "Ctrl+Q", 7).con_separador(),
];
const EDITAR: &[ItemMenu] = &[ItemMenu::nuevo("Deshacer", "Ctrl+Z", 10), ItemMenu::nuevo("Buscar…", "Ctrl+F", 11)];
const VER: &[ItemMenu] = &[ItemMenu::nuevo("Isométrica", "0", 20), ItemMenu::nuevo("Superior", "1", 21), ItemMenu::nuevo("Encuadrar", "F", 22)];
const SIMULAR: &[ItemMenu] = &[ItemMenu::nuevo("Simular", "F5", 30)];
const MENUS: &[Menu] = &[
    Menu { titulo: "Archivo", items: ARCHIVO },
    Menu { titulo: "Editar", items: EDITAR },
    Menu { titulo: "Ver", items: VER },
    Menu { titulo: "Simulación", items: SIMULAR },
];
const BOTONES: &[BotonHerramienta] = &[
    BotonHerramienta::nuevo(Icono::Documento, 1, "Nuevo"),
    BotonHerramienta::nuevo(Icono::Carpeta, 2, "Abrir"),
    BotonHerramienta::nuevo(Icono::Guardar, 3, "Guardar"),
    BotonHerramienta::SEPARADOR,
    BotonHerramienta::nuevo(Icono::Reproducir, 30, "Simular"),
    BotonHerramienta::nuevo(Icono::Exportar, 6, "Exportar a la CNC"),
    BotonHerramienta::SEPARADOR,
    BotonHerramienta::nuevo(Icono::Malla, 22, "Encuadrar"),
];

const PROGRAMA: &str = "%
(PIEZA: BRIDA 80x60 - FRESA 6 mm)
G21 G90 G17
G0 Z5
G0 X0 Y0
M3 S12000
G1 Z-2 F300
G1 X80 F900
G1 Y60
G1 X0
G1 Y0
G0 Z5
(AGUJERO CENTRAL R15)
G0 X55 Y30
G1 Z-2 F300
G2 X55 Y30 I-15 J0 F700
G0 Z5
(ESPIRAL DE DESBASTE)
G0 X25 Y30
G3 X25 Y30 Z-4 I15 J0 F500
G3 X25 Y30 Z-6 I15 J0
G0 Z20
M5
M30
%
";

/// Pieza de muestra en DXF: contorno con un lado curvo (bulge), dos agujeros y
/// una ranura redondeada.
const DXF: &str = "  0\nSECTION\n  2\nENTITIES\n\
  0\nLWPOLYLINE\n  8\nPIEZA\n 70\n1\n 10\n0\n 20\n0\n 10\n120\n 20\n0\n 10\n120\n 20\n60\n 42\n0.4\n 10\n0\n 20\n60\n\
  0\nCIRCLE\n  8\nAGUJEROS\n 10\n20\n 20\n30\n 40\n8\n\
  0\nCIRCLE\n  8\nAGUJEROS\n 10\n100\n 20\n30\n 40\n8\n\
  0\nLWPOLYLINE\n  8\nRANURA\n 70\n1\n 10\n45\n 20\n25\n 10\n75\n 20\n25\n 42\n1\n 10\n75\n 20\n35\n 10\n45\n 20\n35\n 42\n1\n\
  0\nENDSEC\n  0\nEOF\n";

/// DXF → G-code con el generador de `cam-biblioteca`.
fn gcode_desde_dxf() -> String {
    use dibujo::contorno::Contorno;
    use dibujo::dxf::{leer, ItemDxf};
    use trayectorias::generador::{generar, ParametrosCorte};
    let mut elementos = Vec::new();
    let mut puntos = Vec::new();
    let info = leer(DXF.as_bytes(), |i| match i {
        ItemDxf::Figura(e) => elementos.push(e),
        ItemDxf::Punto { p, .. } => puntos.push(p),
    })
    .unwrap();
    let mut contornos = vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 64];
    let mut g = String::new();
    let r = generar(&mut elementos, &mut contornos, &puntos, &ParametrosCorte::default(), |l| g.push_str(std::str::from_utf8(l).unwrap())).unwrap();
    println!("DXF: {} entidades → {} contornos, {} líneas de G-code", info.entidades, r.contornos, r.lineas);
    g
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let salida = args.get(1).map(String::as_str).unwrap_or("vista_previa_cam.png");
    let paleta = if args.iter().any(|a| a == "claro") { Paleta::clara() } else { Paleta::oscura() };
    let con_dialogo = args.iter().any(|a| a == "dialogo");
    let desde_dxf = args.iter().any(|a| a == "dxf");
    let programa = if desde_dxf { gcode_desde_dxf() } else { PROGRAMA.to_string() };
    let (w, h) = (1280u32, 800u32);
    let mut px = vec![0u32; (w * h) as usize];
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    s.clear(paleta.fondo);

    let mut menu = BarraMenu::nueva(MENUS);
    assert!(menu.fijar_habilitado(10, false));
    menu.dibujar(&s, &paleta, Rect::new(0, 0, w, ALTO_BARRA));

    let mut barra = BarraHerramientas::nueva(BOTONES);
    assert!(barra.fijar_activo(30, true));
    let y_barra = ALTO_BARRA as i32;
    barra.dibujar(&s, &paleta, Rect::new(0, y_barra, w, ALTO_HERRAMIENTAS));

    let y_cuerpo = y_barra + ALTO_HERRAMIENTAS as i32;
    let alto_cuerpo = h - y_cuerpo as u32 - ALTO_REPRODUCCION - 28;
    let cuerpo = Rect::new(0, y_cuerpo, w, alto_cuerpo);
    let mut divisor = Divisor::nuevo(470, true, 200);
    let (izq, _, der) = divisor.partir(cuerpo);
    divisor.dibujar(&s, &paleta, cuerpo);

    // Editor con el programa; la simulación va por la mitad.
    let mut almacen = vec![0u8; 1 << 20];
    let mut editor = Editor::nuevo(&mut almacen).expect("la memoria alcanza");
    editor.cargar(programa.as_bytes()).unwrap();
    let area_editor = Rect::new(izq.x + 8, izq.y + 8, izq.w - 8, izq.h - 16);

    let area_vista = Rect::new(der.x, der.y + 8, der.w - 8, der.h - 16);
    let mut capa = vec![0u32; (area_vista.w * area_vista.h) as usize];
    let mut vista = VistaTrayectoria::nueva(&mut capa);
    vista.cargar(editor.texto(), editor.version(), area_vista, true);
    let total = vista.duracion_ms();
    let t = total * 62 / 100;
    vista.dibujar(&s, &paleta, area_vista, editor.texto(), Some(t));
    let linea = vista.estado().map(|e| e.linea);
    editor.resaltar_linea(linea);
    editor.poner_foco(true);
    editor.dibujar(&s, &paleta, area_editor, 0);

    let mut rep = Reproduccion::nueva();
    rep.fijar_total(total);
    rep.fijar_tiempo(t);
    rep.reproducir();
    let y_rep = (h - ALTO_REPRODUCCION - 28) as i32;
    rep.dibujar(&s, &paleta, Rect::new(0, y_rep, w, ALTO_REPRODUCCION));

    // Barra de estado.
    let y_estado = (h - 28) as i32;
    s.fill_rect(Rect::new(0, y_estado, w, 28), paleta.cabecera);
    let estado = format!(
        "brida.nc  ·  Línea {}, Col {}  ·  {} líneas  ·  ejecutando línea {}",
        editor.linea_cursor(),
        editor.columna_cursor(),
        editor.total_lineas(),
        linea.unwrap_or(0)
    );
    dibujar_texto_con(&s, 12, y_estado + 6, &estado, &Fuente::PEQUENA, paleta.texto_tenue);
    if let Some(r) = vista.resumen() {
        let mut b = [0u8; 48];
        let txt = format!("Recorrido: {} mm  ·  Rápidos: {} mm", r.distancia_total.escribir(1, &mut b), {
            let mut b2 = [0u8; 48];
            r.distancia_rapidos.escribir(1, &mut b2).to_string()
        });
        dibujar_texto_con(&s, w as i32 - 420, y_estado + 6, &txt, &Fuente::PEQUENA, paleta.texto_tenue);
    }

    if con_dialogo {
        // Diálogo de guardar sobre el repositorio (carpeta real).
        let nombres = Vec::leak(vec![0u8; componentes::dialogo::BANCO_NOMBRES]);
        let entradas = Vec::leak(vec![Default::default(); componentes::dialogo::MAX_ENTRADAS]);
        let mut d = DialogoArchivo::nuevo(ModoDialogo::Guardar, "Guardar programa", nombres, entradas);
        d.extensiones = &["rs", "toml", "nc"];
        d.agregar_lugar("Raíz", b"/");
        d.agregar_lugar("Temporal", b"/tmp");
        let _ = d.abrir_en(env!("CARGO_MANIFEST_DIR").as_bytes());
        d.fijar_nombre("brida_80x60");
        d.dibujar(&s, &paleta, Rect::new(240, 140, 800, 500));
    } else if !desde_dxf {
        // Menú "Archivo" abierto, encima de todo.
        let r = bus::Evento::MouseClick(motor::Point2D::new(40, 15));
        menu.procesar(&r, Rect::new(0, 0, w, ALTO_BARRA));
        menu.procesar(&bus::Evento::MouseMove(motor::Point2D::new(60, 150)), Rect::new(0, 0, w, ALTO_BARRA));
        menu.dibujar(&s, &paleta, Rect::new(0, 0, w, ALTO_BARRA));
        menu.dibujar_desplegable(&s, &paleta);
    }

    rustgraph_png::guardar_surface_png(salida, &s).unwrap();
    println!("{salida}: {w}x{h}, simulación al {}% ({} de {} ms), línea {:?}", 62, t, total, linea);
}
