//! Capturas del IDE en PNG (sin la pantalla real):
//!
//!     cargo run --release -p ide --example captura_ide -- <carpeta de salida> [proyecto]
use bus::Evento;
use core::mem::MaybeUninit;
use ide::{App, Memoria, BYTES_ARCHIVO, BYTES_NOMBRES, CELDAS_TERMINAL, MAX_ARCHIVOS, MAX_NODOS};
use motor::Point2D;
use rustgraph_interfaz::NODO_VACIO;
use rustgraph_render::Surface;
use rustgraph_terminal::CELDA_VACIA;

fn memoria() -> Memoria {
    let leak = |n| Vec::leak(vec![0u8; n]);
    Memoria {
        editores: Vec::leak((0..MAX_ARCHIVOS).map(|_| MaybeUninit::uninit()).collect()),
        textos: leak(MAX_ARCHIVOS * ide::BYTES_EDITOR),
        lectura: leak(BYTES_ARCHIVO),
        nodos: Vec::leak(vec![NODO_VACIO; MAX_NODOS]),
        nombres: leak(BYTES_NOMBRES),
        celdas: Vec::leak(vec![CELDA_VACIA; CELDAS_TERMINAL]),
        archivos: Box::leak(Box::new(MaybeUninit::uninit())),
        archivos_nombres: leak(rustgraph_interfaz::archivos::BANCO_NOMBRES),
        archivos_entradas: Vec::leak(vec![Default::default(); rustgraph_interfaz::archivos::MAX_ENTRADAS]),
        git: leak(ide::git::BYTES_GIT),
        indice_entradas: Vec::leak(vec![ide::indice::Entrada::default(); ide::indice::MAX_ENTRADAS]),
        indice_banco: leak(ide::indice::BYTES_INDICE),
        busqueda_filas: Vec::leak(vec![ide::busqueda::Fila::default(); ide::busqueda::MAX_FILAS]),
        busqueda_banco: leak(ide::busqueda::BYTES_BUSQUEDA),
        ia: leak(ide::ia::BYTES_IA),
        campos: Vec::leak(vec![rustgraph_logica::TensorWidget::nuevo(); ide::CAMPOS]),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).cloned().unwrap_or_else(|| ".".into());
    let proyecto = args.get(2).cloned().unwrap_or_else(|| std::env::current_dir().unwrap().display().to_string());
    let (w, h) = (1280u32, 760u32);
    let mut px = vec![0u32; (w * h) as usize];
    // SAFETY: `px` vive hasta el final y mide w × h.
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    let mut app = App::nueva(w, h, memoria(), std::env::var("HOME").ok().map(|h| Vec::leak(h.into_bytes()) as &[u8]));
    app.cargar_recientes(format!("{proyecto}\n/home/usuario/proyectos/torno\n").as_bytes());
    let guardar = |app: &mut App, s: &Surface, nombre: &str| {
        app.evento(&Evento::MouseMove(Point2D::new(1000, 700)));
        app.frame(s, 0);
        let ruta = format!("{dir}/{nombre}");
        rustgraph_png::guardar_surface_png(&ruta, s).unwrap();
        println!("{ruta}");
    };
    guardar(&mut app, &s, "1_bienvenida.png");
    // Con el ratón sobre la ✕ de la primera fila de recientes.
    app.evento(&Evento::MouseMove(Point2D::new(970, 340)));
    app.frame(&s, 0);
    rustgraph_png::guardar_surface_png(&format!("{dir}/1b_quitar_reciente.png"), &s).unwrap();
    app.ejecutar(ide::id::NUEVO_PROYECTO);
    guardar(&mut app, &s, "1c_nuevo_proyecto.png");
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra el formulario
    app.ejecutar(ide::id::ABRIR_CARPETA);
    guardar(&mut app, &s, "2_abrir_carpeta.png");
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra el diálogo
    app.abrir_proyecto(proyecto.as_bytes());
    for f in ["Cargo.toml", "apps/ide/src/main.rs", "apps/ide/src/lib.rs"] {
        app.abrir_archivo(format!("{proyecto}/{f}").as_bytes());
    }
    app.recibir_terminal(b"\x1b[32m~/lincat\x1b[0m $ cargo build --release -p ide\r\n    Finished `release` profile [optimized]\r\n\x1b[32m~/lincat\x1b[0m $ ");
    // Git, como lo corre `main`.
    if app.pedido_git(1) {
        let orden = std::str::from_utf8(&ide::git::ORDEN_ESTADO[..ide::git::ORDEN_ESTADO.len() - 1]).unwrap();
        let r = std::process::Command::new("/bin/sh").args(["-c", orden, "ide-git", &proyecto]).stderr(std::process::Stdio::null()).output().unwrap();
        app.recibir_git(&r.stdout);
        app.git_terminado(r.status.success());
    }
    guardar(&mut app, &s, "3_trabajo.png");
    // El menú «Archivo» abierto, con el ratón sobre la segunda opción.
    app.evento(&Evento::MouseClick(Point2D::new(86, 22)));
    app.evento(&Evento::MouseSuelto(Point2D::new(86, 22)));
    app.evento(&Evento::MouseMove(Point2D::new(110, 100)));
    app.frame(&s, 0);
    rustgraph_png::guardar_surface_png(&format!("{dir}/4_menu.png"), &s).unwrap();
    println!("{dir}/4_menu.png");
    // El formulario de confirmar (hay cambios sin confirmar en el proyecto).
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra el menú
    app.ejecutar(ide::id::GIT_CONFIRMAR);
    for k in [30, 50, 19, 23, 18, 22] {
        app.evento(&Evento::TeclaPresionada(k)); // «amriel» (unas letras)
        app.evento(&Evento::TeclaLiberada(k));
    }
    guardar(&mut app, &s, "5_confirmar.png");
    // Completar «a la LINCAT»: los avisos de la norma (en rojo) y lo del proyecto.
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra el formulario
    app.evento(&Evento::MouseClick(Point2D::new(700, 300)));
    app.evento(&Evento::MouseSuelto(Point2D::new(700, 300)));
    for k in [107, 28, 47, 18] {
        app.evento(&Evento::TeclaPresionada(k)); // Fin, Enter, «ve»
        app.evento(&Evento::TeclaLiberada(k));
    }
    guardar(&mut app, &s, "6_completar.png");
    // Un error de cargo en la terminal, con el ratón encima: subrayado, Ctrl+clic lo abre.
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra la lista
    app.recibir_terminal(b"cargo build --release -p ide\r\n\x1b[1m\x1b[31merror[E0308]\x1b[0m\x1b[1m: mismatched types\x1b[0m\r\n  \x1b[1m\x1b[34m-->\x1b[0m apps/ide/src/lib.rs:1741:29\r\n\x1b[32m~/lincat\x1b[0m $ ");
    app.frame(&s, 0);
    app.evento(&Evento::MouseMove(Point2D::new(420, 616)));
    app.frame(&s, 0);
    rustgraph_png::guardar_surface_png(&format!("{dir}/7_error_cargo.png"), &s).unwrap();
    println!("{dir}/7_error_cargo.png");
    // Buscar en todo el proyecto.
    app.ejecutar(ide::id::BUSCAR_PROYECTO);
    for k in [19, 18, 31, 30, 38, 20, 30, 19, 28] {
        app.evento(&Evento::TeclaPresionada(k)); // «resaltar» y Enter
        app.evento(&Evento::TeclaLiberada(k));
    }
    app.evento(&Evento::MouseMove(Point2D::new(150, 300)));
    guardar(&mut app, &s, "8_buscar.png");
    // Todas las órdenes (Ctrl+Mayús+P), con «git» escrito.
    app.ejecutar(ide::id::ORDENES);
    for k in [34, 23, 20] {
        app.evento(&Evento::TeclaPresionada(k));
        app.evento(&Evento::TeclaLiberada(k));
    }
    guardar(&mut app, &s, "9_ordenes.png");
    // La IA local: una pregunta y una respuesta de muestra (sin conectarse a Ollama).
    app.evento(&Evento::TeclaPresionada(1)); // Esc cierra la lista de órdenes
    app.ejecutar(ide::id::IA_PREGUNTAR);
    let q = "¿Cómo guardo 64 lecturas de un sensor sin usar Vec? Dame un ejemplo corto.";
    app.preguntar_ia(q.as_bytes(), q.as_bytes(), false);
    assert!(app.tomar_pedido_ia().is_some());
    app.recibir_ia("HTTP/1.0 200 OK\r\n\r\n{\"message\":{\"content\":\"Con un arreglo fijo y un contador:\\n```rust\\nconst MAX: usize = 64;\\nlet mut lecturas = [0i128; MAX];\\nlet mut n = 0;\\n```\\nAl llegar a MAX, se avisa (no se agranda).\"},\"done\":true}\n".as_bytes());
    app.ia_terminada(true);
    guardar(&mut app, &s, "10_ia.png");
    // Al acercar el ratón al borde derecho aparecen las opciones; se recorren con el resaltado.
    for p in [Point2D::new(1275, 640), Point2D::new(1150, 581)] {
        app.evento(&Evento::MouseMove(p));
    }
    app.frame(&s, 0);
    rustgraph_png::guardar_surface_png(&format!("{dir}/11_ia_opciones.png"), &s).unwrap();
    println!("{dir}/11_ia_opciones.png");
}
