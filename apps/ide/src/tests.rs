//! Pruebas del IDE sin hardware, contra el disco real (en una carpeta temporal).

extern crate std;

use super::*;
use rustgraph_interfaz::NODO_VACIO;
use rustgraph_terminal::CELDA_VACIA;
use std::string::String;
use std::vec;
use std::vec::Vec;

fn memoria() -> Memoria {
    let leak = |n| Vec::leak(vec![0u8; n]);
    Memoria {
        editores: Vec::leak((0..MAX_ARCHIVOS).map(|_| MaybeUninit::uninit()).collect()),
        textos: leak(MAX_ARCHIVOS * BYTES_EDITOR),
        lectura: leak(BYTES_ARCHIVO),
        nodos: Vec::leak(vec![NODO_VACIO; MAX_NODOS]),
        nombres: leak(BYTES_NOMBRES),
        celdas: Vec::leak(vec![CELDA_VACIA; CELDAS_TERMINAL]),
        archivos: std::boxed::Box::leak(std::boxed::Box::new(MaybeUninit::uninit())),
        archivos_nombres: leak(rustgraph_interfaz::archivos::BANCO_NOMBRES),
        archivos_entradas: Vec::leak(vec![Default::default(); rustgraph_interfaz::archivos::MAX_ENTRADAS]),
        git: leak(git::BYTES_GIT),
        indice_entradas: Vec::leak(vec![indice::Entrada::default(); indice::MAX_ENTRADAS]),
        indice_banco: leak(indice::BYTES_INDICE),
        busqueda_filas: Vec::leak(vec![busqueda::Fila::default(); busqueda::MAX_FILAS]),
        busqueda_banco: leak(busqueda::BYTES_BUSQUEDA),
        ia: leak(ia::BYTES_IA),
        campos: Vec::leak(vec![rustgraph_logica::TensorWidget::nuevo(); crate::CAMPOS]),
    }
}

/// Una carpeta temporal con un proyecto chico; se borra al soltarla.
struct Tmp(String);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn proyecto(nombre: &str) -> Tmp {
    let d = std::format!("{}/rg-ide-{}-{}", std::env::temp_dir().display(), nombre, std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(std::format!("{d}/src")).unwrap();
    std::fs::create_dir_all(std::format!("{d}/docs")).unwrap();
    std::fs::write(std::format!("{d}/Cargo.toml"), "[package]\nname = \"pieza\"\n").unwrap();
    std::fs::write(std::format!("{d}/src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(std::format!("{d}/.oculto"), "x").unwrap();
    std::fs::write(std::format!("{d}/binario.bin"), [0xFFu8, 0xFE, 0x00]).unwrap();
    Tmp(d)
}

fn app() -> App {
    App::nueva(1280, 760, memoria(), None)
}

/// Los nombres de los hijos del nodo, en el orden del explorador.
fn hijos(a: &App, nodo: u16) -> Vec<String> {
    a.arbol.hijos(nodo).map(|i| String::from_utf8(a.arbol.texto(i).to_vec()).unwrap()).collect()
}

fn tecla(a: &mut App, k: u32) {
    a.evento(&Evento::TeclaPresionada(k));
    a.evento(&Evento::TeclaLiberada(k));
}

#[test]
fn abrir_un_proyecto_lee_la_carpeta_y_lanza_la_terminal() {
    let t = proyecto("abrir");
    let mut a = app();
    assert_eq!(a.pantalla, Pantalla::Bienvenida);
    a.abrir_proyecto(t.0.as_bytes());
    assert_eq!(a.pantalla, Pantalla::Trabajo);
    assert_eq!(a.proyecto(), Some(t.0.as_bytes()));
    assert!(a.tomar_pedido_shell(), "main tiene que lanzar el intérprete en la carpeta");
    assert!(!a.tomar_pedido_shell());
    // Carpetas primero, por nombre; los ocultos no.
    assert_eq!(hijos(&a, 0), ["docs", "src", "binario.bin", "Cargo.toml"]);
    // Abrir una carpeta la lee una sola vez.
    let src = (0..a.arbol.cantidad() as u16).find(|&i| a.arbol.texto(i) == b"src").unwrap();
    a.cargar_carpeta(src);
    a.cargar_carpeta(src);
    assert_eq!(hijos(&a, src), ["main.rs"]);
    // Una carpeta que no existe se dice.
    let mut b = app();
    b.abrir_proyecto(b"/no/existe/esto");
    assert_eq!((b.pantalla, b.aviso_error), (Pantalla::Bienvenida, true));
}

#[test]
fn editar_y_guardar_un_archivo() {
    let t = proyecto("guardar");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    let main_rs = std::format!("{}/src/main.rs", t.0);
    a.abrir_archivo(main_rs.as_bytes());
    assert_eq!(a.pestanas.cantidad(), 1);
    assert_eq!(a.foco, Foco::Editor);
    let rn = a.ranura_activa().unwrap();
    assert_eq!(a.editores[rn].lenguaje().nombre, "Rust", "el lenguaje por la extensión");
    // Abrirlo de nuevo no duplica la pestaña.
    a.abrir_archivo(main_rs.as_bytes());
    assert_eq!(a.pestanas.cantidad(), 1);
    // Escribir (el teclado va al editor con el foco) marca la pestaña.
    let area = a.rect_trabajo();
    let r = a.dist.rect_de(EDITOR, area).unwrap();
    let (_, ed) = App::partes_editor(r);
    a.evento(&Evento::MouseClick(Point2D::new(ed.x + 200, ed.y + 10)));
    a.evento(&Evento::MouseSuelto(Point2D::new(ed.x + 200, ed.y + 10)));
    tecla(&mut a, codigo::FIN);
    tecla(&mut a, 30); // «a»
    assert!(a.editores[rn].modificado());
    assert!(a.pestanas.modificada(0));
    // Ctrl+S guarda (por un archivo aparte que se renombra: no queda ningún «.guardando»).
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    tecla(&mut a, 31); // «s»
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert!(!a.editores[rn].modificado() && !a.pestanas.modificada(0));
    let guardado = std::fs::read_to_string(&main_rs).unwrap();
    assert!(guardado.starts_with("fn main() {}a"), "{guardado:?}");
    assert!(!std::path::Path::new(&std::format!("{main_rs}.guardando")).exists());
    // Lo que no es texto no se abre, y se dice.
    a.abrir_archivo(std::format!("{}/binario.bin", t.0).as_bytes());
    assert_eq!((a.pestanas.cantidad(), a.aviso_error), (1, true));
}

#[test]
fn cerrar_con_cambios_pregunta() {
    let t = proyecto("cerrar");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    a.abrir_archivo(std::format!("{}/Cargo.toml", t.0).as_bytes());
    let rn = a.ranura_activa().unwrap();
    a.editores[rn].insertar(b"# cambio\n");
    a.ejecutar(id::CERRAR_PESTANA);
    assert!(a.dialogos.abierto(), "pregunta si guarda");
    a.responder(Respuesta::Boton(2)); // Cancelar
    assert_eq!(a.pestanas.cantidad(), 1);
    a.ejecutar(id::CERRAR_PESTANA);
    a.responder(Respuesta::Boton(1)); // No guardar
    assert_eq!(a.pestanas.cantidad(), 0);
    assert_eq!(std::fs::read_to_string(std::format!("{}/Cargo.toml", t.0)).unwrap(), "[package]\nname = \"pieza\"\n", "no se guardó");
    // Salir con cambios también pregunta; «Guardar todo» guarda y sale.
    a.abrir_archivo(std::format!("{}/Cargo.toml", t.0).as_bytes());
    let rn = a.ranura_activa().unwrap();
    a.editores[rn].insertar(b"# otro\n");
    a.ejecutar(id::SALIR);
    assert!(!a.quiere_salir() && a.dialogos.abierto());
    a.responder(Respuesta::Boton(0));
    assert!(a.quiere_salir());
    assert!(std::fs::read_to_string(std::format!("{}/Cargo.toml", t.0)).unwrap().starts_with("# otro"));
}

#[test]
fn crear_un_proyecto_nuevo_binario_o_libreria() {
    let padre = proyecto("nuevo");
    let mut a = app();
    let p = Ruta::de(padre.0.as_bytes()).unwrap();
    assert!(!a.crear_proyecto(&p, "1malo", false, false));
    assert!(!a.form.error.is_empty(), "el motivo queda en el formulario");
    assert!(a.crear_proyecto(&p, "fresadora", false, false));
    let base = std::format!("{}/fresadora", padre.0);
    assert!(std::fs::read_to_string(std::format!("{base}/Cargo.toml")).unwrap().contains("name = \"fresadora\""));
    assert!(std::fs::read_to_string(std::format!("{base}/src/main.rs")).unwrap().contains("fn main()"));
    assert_eq!(a.proyecto(), Some(base.as_bytes()), "queda abierto");
    assert_eq!(a.pestanas.cantidad(), 1, "con src/main.rs abierto");
    assert!(!a.crear_proyecto(&p, "fresadora", false, false), "ya existe");
    // Una librería: src/lib.rs (con una prueba), sin main.rs.
    assert!(a.crear_proyecto(&p, "geometria", true, false));
    let lib = std::format!("{}/geometria/src", padre.0);
    assert!(std::fs::read_to_string(std::format!("{lib}/lib.rs")).unwrap().contains("#[test]"));
    assert!(!std::path::Path::new(&std::format!("{lib}/main.rs")).exists());
}

#[test]
fn el_formulario_junta_ubicacion_nombre_tipo_y_workspace() {
    let ws = proyecto("ws");
    std::fs::write(std::format!("{}/Cargo.toml", ws.0), "[workspace]\nresolver = \"2\"\nmembers = [\n    \"pieza\",\n]\n").unwrap();
    let mut a = app();
    a.ejecutar(id::NUEVO_PROYECTO);
    assert!(a.form.abierta);
    // Elegir la ubicación: el diálogo de carpetas, y la elegida vuelve al formulario.
    a.form.fijar_ubicacion(ws.0.as_bytes());
    assert_eq!(a.form.workspace, Some(true), "la ubicación es un workspace: se ofrece agregarlo");
    // Escribir el nombre (el campo tiene el foco), elegir librería y crear.
    assert!(a.form.poner_nombre(""));
    for k in [46, 30, 49] {
        tecla(&mut a, k); // «can»
    }
    // El tipo: abrir la lista y elegir «Librería».
    let pant = a.pantalla_rect();
    let cabeza = nuevo::FormNuevo::rect_de(nuevo::FormNuevo::rect_en(pant), nuevo::fila::TIPO).centro();
    for ev in [Evento::MouseMove(cabeza), Evento::MouseClick(cabeza), Evento::MouseSuelto(cabeza)] {
        a.evento(&ev);
    }
    let o = a.form.opcion_tipo(1).unwrap();
    let lib = Point2D::new(o.x + 20, o.y + 15);
    for ev in [Evento::MouseMove(lib), Evento::MouseClick(lib), Evento::MouseSuelto(lib)] {
        a.evento(&ev);
    }
    assert!(a.form.libreria);
    // Enter crea con el nombre enfocado.
    let n = nuevo::FormNuevo::rect_de(nuevo::FormNuevo::rect_en(pant), nuevo::fila::NOMBRE).centro();
    for ev in [Evento::MouseClick(n), Evento::MouseSuelto(n)] {
        a.evento(&ev);
    }
    tecla(&mut a, codigo::ENTER);
    assert!(!a.form.abierta, "creado");
    let cargo = std::fs::read_to_string(std::format!("{}/Cargo.toml", ws.0)).unwrap();
    assert!(cargo.contains("\"pieza\",") && cargo.contains("\"can\""), "agregado a los miembros: {cargo:?}");
    assert!(std::path::Path::new(&std::format!("{}/can/src/lib.rs", ws.0)).exists());
    // Esc cierra sin crear.
    a.ejecutar(id::NUEVO_PROYECTO);
    tecla(&mut a, codigo::ESC);
    assert!(!a.form.abierta);
}

#[test]
fn agregar_un_miembro_a_cualquier_forma_de_workspace() {
    let t = proyecto("miembros");
    let r = Ruta::de(t.0.as_bytes()).unwrap();
    let cargo = std::format!("{}/Cargo.toml", t.0);
    for (antes, despues) in [
        ("[workspace]\nmembers = [\"a\", \"b\"]\n", "[workspace]\nmembers = [\"a\", \"b\", \"nuevo\"]\n"),
        ("[workspace]\nmembers = [\n    \"a\",\n]\n", "[workspace]\nmembers = [\n    \"a\", \"nuevo\"]\n"),
        ("[workspace]\nmembers = []\n", "[workspace]\nmembers = [\"nuevo\"]\n"),
        ("[workspace]\nresolver = \"2\"\n", "[workspace]\nmembers = [\"nuevo\"]\nresolver = \"2\"\n"),
    ] {
        std::fs::write(&cargo, antes).unwrap();
        assert!(nuevo::es_workspace(&r));
        nuevo::agregar_miembro(&r, "nuevo").unwrap();
        assert_eq!(std::fs::read_to_string(&cargo).unwrap(), despues, "desde {antes:?}");
    }
    std::fs::write(&cargo, "[package]\nname = \"x\"\n").unwrap();
    assert!(!nuevo::es_workspace(&r), "un paquete no es un workspace");
}

#[test]
fn los_recientes_van_primero_y_sin_repetir() {
    let (t1, t2) = (proyecto("rec1"), proyecto("rec2"));
    let mut a = app();
    a.cargar_recientes(b"/uno\n/dos\n");
    let mut buf = [0u8; 4096];
    assert_eq!(a.tomar_recientes(&mut buf), None, "sin cambios no hay nada que guardar");
    a.abrir_proyecto(t1.0.as_bytes());
    a.abrir_proyecto(t2.0.as_bytes());
    a.abrir_proyecto(t1.0.as_bytes());
    let n = a.tomar_recientes(&mut buf).unwrap();
    let lineas: Vec<&str> = core::str::from_utf8(&buf[..n]).unwrap().lines().collect();
    assert_eq!(lineas, [t1.0.as_str(), t2.0.as_str(), "/uno", "/dos"]);
}

#[test]
fn la_terminal_toma_el_tamano_de_su_panel() {
    let t = proyecto("term");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    assert!(a.frame(&s, 0));
    let (c, f) = a.tomar_tamano_terminal().expect("el tamaño del panel");
    assert!(c > 40 && f > 5, "{c} × {f}");
    a.recibir_terminal(b"hola");
    assert!(a.frame(&s, 0), "lo que llega se dibuja");
    assert!(!a.frame(&s, 0), "sin cambios no se dibuja");
    // Ctrl+J pasa el foco a la terminal; lo que se escribe va al programa.
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    tecla(&mut a, 36); // «j»
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert_eq!(a.foco, Foco::Terminal);
    tecla(&mut a, 38); // «l»
    tecla(&mut a, 31); // «s»
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.terminal_para_enviar(), b"ls\r");
}

#[test]
fn el_teclado_del_sistema_llega_a_todos_los_paneles() {
    let t = proyecto("teclado");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    a.fijar_teclado(rustgraph_teclado::Distribucion::Espana);
    // En la terminal: la tecla de la derecha de la L es la «ñ», y Mayús+7 es la barra.
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    tecla(&mut a, 36); // «j»
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert_eq!(a.foco, Foco::Terminal);
    tecla(&mut a, 39);
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    tecla(&mut a, 8);
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    assert_eq!(a.terminal_para_enviar(), "ñ/".as_bytes());
    let n = a.terminal_para_enviar().len();
    a.terminal_enviado(n);
    // En el editor, lo mismo.
    let main_rs = std::format!("{}/src/main.rs", t.0);
    a.abrir_archivo(main_rs.as_bytes());
    let rn = a.ranura_activa().unwrap();
    tecla(&mut a, codigo::FIN);
    tecla(&mut a, 39);
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    tecla(&mut a, 31); // «s»
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert!(!a.editores[rn].modificado());
    let guardado = std::fs::read_to_string(&main_rs).unwrap();
    assert!(guardado.starts_with("fn main() {}ñ"), "{guardado:?}");
}

#[test]
fn la_x_saca_un_proyecto_de_los_recientes_sin_tocar_la_carpeta() {
    let t = proyecto("quitar");
    let mut a = app();
    a.cargar_recientes(std::format!("/uno\n{}\n/tres\n", t.0).as_bytes());
    // Clic en la ✕ de la segunda fila.
    let x = a.quitar_reciente_rect(1);
    for ev in [Evento::MouseMove(x.centro()), Evento::MouseClick(x.centro()), Evento::MouseSuelto(x.centro())] {
        a.evento(&ev);
    }
    let mut buf = [0u8; 4096];
    let n = a.tomar_recientes(&mut buf).unwrap();
    assert_eq!(core::str::from_utf8(&buf[..n]).unwrap(), "/uno\n/tres\n");
    assert_eq!(a.pantalla, Pantalla::Bienvenida, "no lo abrió");
    assert!(std::path::Path::new(&std::format!("{}/Cargo.toml", t.0)).exists(), "la carpeta queda en el disco");
    // Un clic en la fila (fuera de la ✕) lo abre.
    let f = a.fila_reciente(0);
    a.quitar_reciente(0);
    a.cargar_recientes(t.0.as_bytes());
    a.evento(&Evento::MouseClick(Point2D::new(f.x + 20, f.y + 20)));
    assert_eq!(a.pantalla, Pantalla::Trabajo);
}

#[test]
fn el_menu_del_explorador_crea_renombra_copia_pega_y_manda_a_la_papelera() {
    let t = proyecto("menu");
    let casa = std::format!("{}/casa", t.0);
    std::fs::create_dir_all(&casa).unwrap();
    let mut a = App::nueva(1280, 760, memoria(), Some(casa.as_bytes()));
    a.abrir_proyecto(t.0.as_bytes());
    let nodo = |a: &App, n: &str| (0..a.arbol.cantidad() as u16).rev().find(|&i| a.arbol.texto(i) == n.as_bytes()).unwrap();
    let docs = nodo(&a, "docs");
    // Nueva carpeta y nuevo archivo dentro de «docs».
    a.accion_explorador(id::NUEVA_CARPETA, Some(docs));
    a.dialogos.cerrar();
    a.pendiente = Pendiente::NuevaCarpeta(docs);
    a.responder_con_texto("planos");
    assert!(std::path::Path::new(&std::format!("{}/docs/planos", t.0)).is_dir());
    a.pendiente = Pendiente::NuevoArchivo(docs);
    a.responder_con_texto("pieza.nc");
    assert!(std::path::Path::new(&std::format!("{}/docs/pieza.nc", t.0)).is_file());
    assert_eq!(a.pestanas.cantidad(), 1, "el archivo nuevo queda abierto");
    assert_eq!(hijos(&a, docs), ["planos", "pieza.nc"], "el explorador se actualizó");
    // Uno que ya existe no se pisa.
    a.pendiente = Pendiente::NuevoArchivo(docs);
    a.responder_con_texto("pieza.nc");
    assert!(a.aviso_error);
    // Renombrar: el archivo abierto sigue en su pestaña con el nombre nuevo.
    let pieza = nodo(&a, "pieza.nc");
    a.pendiente = Pendiente::Renombrar(pieza);
    a.responder_con_texto("tapa.nc");
    assert!(std::path::Path::new(&std::format!("{}/docs/tapa.nc", t.0)).exists());
    assert_eq!(a.pestanas.titulo(0), "tapa.nc");
    // Copiar y pegar en la misma carpeta: «tapa_copia.nc»; otra vez: «tapa_copia2.nc».
    let tapa = nodo(&a, "tapa.nc");
    a.accion_explorador(id::COPIAR, Some(tapa));
    a.accion_explorador(id::PEGAR, Some(docs));
    a.accion_explorador(id::PEGAR, Some(tapa)); // sobre un archivo: en su carpeta
    for n in ["tapa_copia.nc", "tapa_copia2.nc"] {
        assert!(std::path::Path::new(&std::format!("{}/docs/{n}", t.0)).exists(), "{n}");
    }
    // Una carpeta entera, con lo que tiene; y no adentro de sí misma.
    std::fs::write(std::format!("{}/docs/planos/a.txt", t.0), "hola").unwrap();
    let docs = nodo(&a, "docs");
    a.accion_explorador(id::COPIAR, Some(docs));
    a.accion_explorador(id::PEGAR, None); // en la raíz
    assert_eq!(std::fs::read_to_string(std::format!("{}/docs_copia/planos/a.txt", t.0)).unwrap(), "hola");
    let planos = nodo(&a, "planos");
    a.accion_explorador(id::PEGAR, Some(planos));
    assert!(a.aviso_error, "no se pega dentro de sí misma");
    // Eliminar: a la papelera (con su ficha), y la pestaña se cierra.
    let tapa = nodo(&a, "tapa.nc");
    a.accion_explorador(id::ELIMINAR, Some(tapa));
    assert!(a.dialogos.abierto(), "pregunta antes");
    a.responder(Respuesta::Boton(0));
    assert!(!std::path::Path::new(&std::format!("{}/docs/tapa.nc", t.0)).exists());
    let papelera = std::format!("{casa}/.local/share/Trash");
    assert!(std::path::Path::new(&std::format!("{papelera}/files/tapa.nc")).exists(), "está en la papelera");
    let ficha = std::fs::read_to_string(std::format!("{papelera}/info/tapa.nc.trashinfo")).unwrap();
    assert!(ficha.starts_with("[Trash Info]\nPath=") && ficha.contains("/docs/tapa.nc\nDeletionDate=20"), "{ficha}");
    assert_eq!(a.pestanas.cantidad(), 0, "la pestaña del archivo eliminado se cerró");
    // La raíz no se renombra ni se elimina.
    a.dialogos.cerrar();
    a.accion_explorador(id::ELIMINAR, None);
    assert!(!a.dialogos.abierto() && a.aviso_error);
}

#[test]
fn la_fecha_de_la_papelera() {
    assert_eq!(operaciones::fecha(0), (1970, 1, 1, 0, 0, 0));
    assert_eq!(operaciones::fecha(1_700_000_000), (2023, 11, 14, 22, 13, 20));
    assert_eq!(operaciones::fecha(951_782_400), (2000, 2, 29, 0, 0, 0));
    let mut b = [0u8; 256];
    let n = operaciones::ficha_trashinfo("/home/a b/ñ.rs".as_bytes(), 1_700_000_000, &mut b);
    assert_eq!(core::str::from_utf8(&b[..n]).unwrap(), "[Trash Info]\nPath=/home/a%20b/%C3%B1.rs\nDeletionDate=2023-11-14T22:13:20\n");
}

#[test]
fn abrir_carpeta_arranca_en_el_ultimo_proyecto() {
    let t = proyecto("ultimo");
    let mut a = app();
    a.cargar_recientes(std::format!("{}\n/no/existe\n", t.0).as_bytes());
    a.ejecutar(id::ABRIR_CARPETA);
    assert!(a.elegir.abierto());
    assert_eq!(a.archivos.carpeta(), t.0.as_bytes(), "en el último proyecto abierto");
    // Si el último ya no existe, en el inicio.
    let mut b = App::nueva(1280, 760, memoria(), Some(b"/tmp"));
    b.cargar_recientes(b"/no/existe\n");
    b.ejecutar(id::ABRIR_CARPETA);
    assert_eq!(b.archivos.carpeta(), b"/tmp");
}

/// Corre la orden de git como `main` (con std: es una prueba) y le pasa lo que sale a la app.
fn correr_git(a: &mut App, ahora: u64) -> bool {
    if !a.pedido_git(ahora) {
        return false;
    }
    let carpeta = String::from_utf8(a.proyecto().unwrap().to_vec()).unwrap();
    let orden = std::str::from_utf8(&git::ORDEN_ESTADO[..git::ORDEN_ESTADO.len() - 1]).unwrap();
    let r = std::process::Command::new("/bin/sh").args(["-c", orden, "ide-git", &carpeta]).stderr(std::process::Stdio::null()).output().unwrap();
    a.recibir_git(&r.stdout);
    a.git_terminado(r.status.success());
    true
}

/// La marca del nodo con esa ruta (desde la raíz del proyecto).
fn marca(a: &App, ruta: &str) -> Marca {
    let mut n = 0u16;
    for parte in ruta.split('/') {
        n = a.arbol.hijo_llamado(n, parte.as_bytes()).unwrap_or_else(|| panic!("no está {ruta}"));
    }
    a.arbol.nodo(n).unwrap().marca
}

#[test]
fn git_marca_el_explorador_y_dice_la_rama() {
    let t = proyecto("git");
    let sh = |orden: &str| {
        let ok = std::process::Command::new("/bin/sh")
            .args(["-c", orden])
            .current_dir(&t.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "p").env("GIT_AUTHOR_EMAIL", "p@p").env("GIT_COMMITTER_NAME", "p").env("GIT_COMMITTER_EMAIL", "p@p")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "{orden}");
    };
    let mut a = app();
    // Sin repositorio: nada de git.
    a.abrir_proyecto(t.0.as_bytes());
    assert!(correr_git(&mut a, 1));
    assert!(!a.git.es_repo);
    assert!(!correr_git(&mut a, 2), "no se vuelve a mirar enseguida");
    // Con repositorio: un archivo cambiado, uno nuevo, una carpeta ignorada.
    sh("git init -q -b principal && printf 'target/\\n' > .gitignore && git add -A && git commit -qm uno");
    std::fs::write(std::format!("{}/src/main.rs", t.0), "fn main() { cambio }\n").unwrap();
    std::fs::write(std::format!("{}/src/nuevo.rs", t.0), "\n").unwrap();
    std::fs::create_dir_all(std::format!("{}/target/release", t.0)).unwrap();
    // El explorador se entera de lo creado afuera al recargar (después, con el vigilante).
    a.recargar_carpeta(0);
    a.git_pedido = false;
    // Al pasar el período se vuelve a mirar solo (lo hecho afuera, en la terminal, también cuenta).
    assert!(correr_git(&mut a, 2 + git::PERIODO_GIT_NS));
    assert!(a.git.es_repo);
    assert_eq!(a.git.rama(), b"principal");
    // La carpeta «src» no se abrió todavía: lleva el punto con el color del cambio más pesado.
    let amarillo = Some(Rgb::new(226, 192, 100));
    let verde = Some(Rgb::new(120, 200, 140));
    assert_eq!(marca(&a, "src"), Marca { letra: '•', color: amarillo });
    assert_eq!(marca(&a, "target").color, Some(a.paleta.texto_tenue), "ignorada: apagada");
    assert_eq!(marca(&a, "Cargo.toml"), Marca::NINGUNA);
    // Al abrirla, cada archivo con su letra.
    a.cargar_carpeta(a.arbol.hijo_llamado(0, b"src").unwrap());
    assert_eq!(marca(&a, "src/main.rs"), Marca { letra: 'M', color: amarillo });
    assert_eq!(marca(&a, "src/nuevo.rs"), Marca { letra: 'U', color: verde });
    // Lo de adentro de una carpeta ignorada, también apagado.
    a.cargar_carpeta(a.arbol.hijo_llamado(0, b"target").unwrap());
    assert_eq!(marca(&a, "target/release").color, Some(a.paleta.texto_tenue));
    // Se ve la rama en la barra de estado (sin romper el dibujo).
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.frame(&s, 0);
    // Guardar pide mirar git otra vez enseguida; con todo commiteado, las marcas se van.
    sh("git add -A && git commit -qm dos");
    a.pedir_git();
    assert!(correr_git(&mut a, 3 + git::PERIODO_GIT_NS));
    assert_eq!(marca(&a, "src/main.rs"), Marca::NINGUNA);
    assert_eq!(marca(&a, "src"), Marca::NINGUNA);
    // Cambiar de proyecto mientras corre: lo que llega se descarta.
    assert!(a.pedido_git(10 * git::PERIODO_GIT_NS));
    a.abrir_proyecto(t.0.as_bytes());
    a.recibir_git(b"basura\n? src/main.rs\0");
    a.git_terminado(true);
    assert_eq!(marca(&a, "src"), Marca::NINGUNA);
}

/// Corre la tarea pedida como `main` (con std).
fn correr_tarea(a: &mut App) -> bool {
    let Some(t) = a.tomar_tarea() else { return false };
    let carpeta = String::from_utf8(a.proyecto().unwrap().to_vec()).unwrap();
    let orden = std::str::from_utf8(&t.orden()[..t.orden().len() - 1]).unwrap();
    let texto = String::from_utf8(a.texto_tarea()[..a.texto_tarea().len() - 1].to_vec()).unwrap();
    let mut b = [0u8; 256];
    let n = a.clave_tarea(&mut b);
    let clave = String::from_utf8(b[..n].to_vec()).unwrap();
    let r = std::process::Command::new("/bin/sh")
        .args(["-c", orden, "ide-git", &carpeta, &texto])
        .env("IDE_CLAVE", clave)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "p").env("GIT_AUTHOR_EMAIL", "p@p").env("GIT_COMMITTER_NAME", "p").env("GIT_COMMITTER_EMAIL", "p@p")
        .output()
        .unwrap();
    a.olvidar_clave();
    a.recibir_tarea(&r.stdout);
    a.recibir_tarea(&r.stderr);
    a.tarea_terminada(t, r.status.success());
    true
}

#[test]
fn el_menu_git_inicia_el_repositorio_y_dice_sin_git_antes() {
    let t = proyecto("git_iniciar");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    // Antes de mirar, «Iniciar» no se puede (no se sabe si hay repositorio).
    a.habilitar_menus();
    assert!(!a.barra.habilitado(id::GIT_INICIAR));
    assert!(correr_git(&mut a, 1));
    assert!(a.git_visto && !a.git.es_repo);
    a.habilitar_menus();
    assert!(a.barra.habilitado(id::GIT_INICIAR), "sin repositorio: se puede iniciar");
    // Se ve «sin git» (sin romper el dibujo).
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.frame(&s, 0);
    // Iniciar: git init y el .gitignore de cargo; el explorador lo muestra y git se vuelve a mirar.
    std::fs::write(std::format!("{}/Cargo.toml", t.0), "[package]\nname = \"p\"\n").unwrap();
    a.ejecutar(id::GIT_INICIAR);
    assert!(correr_tarea(&mut a));
    assert!(!a.aviso_error, "{}", a.aviso);
    assert_eq!(std::fs::read_to_string(std::format!("{}/.gitignore", t.0)).unwrap(), "/target\n");
    assert!(a.arbol.hijo_llamado(0, b".gitignore").is_none(), "los ocultos no se listan");
    assert!(correr_git(&mut a, 2), "se pidió mirar enseguida");
    assert!(a.git.es_repo);
    assert_eq!(marca(&a, "src").letra, 'U', "una carpeta entera nueva: sin seguir");
    a.habilitar_menus();
    assert!(!a.barra.habilitado(id::GIT_INICIAR), "ya hay repositorio");
    // Si falla, lo dice (otra vez sobre el mismo: git init no falla; se fuerza con una carpeta borrada).
    a.tarea = Some(git::Tarea::Iniciar);
    let carpeta = t.0.clone();
    std::fs::remove_dir_all(&carpeta).unwrap();
    assert!(correr_tarea(&mut a));
    assert!(a.aviso_error);
    // F5 pide mirar git.
    a.git_pedido = false;
    std::fs::create_dir_all(&carpeta).unwrap();
    tecla(&mut a, codigo::F5);
    assert!(a.git_pedido);
}

#[test]
fn confirmar_subir_y_bajar_desde_el_menu() {
    let t = proyecto("git_ciclo");
    let base = std::format!("{}", std::path::Path::new(&t.0).parent().unwrap().display());
    let remoto = std::format!("{base}/git_ciclo_remoto.git");
    let otra = std::format!("{base}/git_ciclo_otra");
    let _ = std::fs::remove_dir_all(&remoto);
    let _ = std::fs::remove_dir_all(&otra);
    let sh = |dir: &str, orden: &str| {
        let r = std::process::Command::new("/bin/sh")
            .args(["-c", orden])
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "p").env("GIT_AUTHOR_EMAIL", "p@p").env("GIT_COMMITTER_NAME", "p").env("GIT_COMMITTER_EMAIL", "p@p")
            .output()
            .unwrap();
        assert!(r.status.success(), "{orden}: {}", String::from_utf8_lossy(&r.stderr));
        String::from_utf8(r.stdout).unwrap()
    };
    sh(&base, &std::format!("git init -q --bare -b principal {remoto}"));
    sh(&t.0, &std::format!("git init -q -b principal && git add -A && git commit -qm uno && git remote add origin {remoto}"));
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    assert!(correr_git(&mut a, 1));
    // Sin cambios: no abre el formulario, lo dice.
    a.ejecutar(id::GIT_CONFIRMAR);
    assert!(!a.form_git.abierta);
    // Un cambio: el formulario pide el mensaje (vacío no deja).
    std::fs::write(std::format!("{}/src/main.rs", t.0), "fn main() { dos }\n").unwrap();
    a.pedir_git();
    assert!(correr_git(&mut a, 2));
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    tecla(&mut a, 34); // «g»
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert!(a.form_git.abierta && a.form_git.cambios == 1);
    tecla(&mut a, codigo::ENTER);
    assert!(a.form_git.abierta && !a.form_git.error.is_empty(), "sin mensaje no confirma");
    // El mensaje con barra y acento (teclas muertas incluidas).
    assert!(a.form_git.poner_mensaje("arreglo del menú / git"));
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.frame(&s, 0);
    tecla(&mut a, codigo::ENTER);
    assert!(!a.form_git.abierta);
    assert!(correr_tarea(&mut a));
    assert!(!a.aviso_error, "{} {:?}", a.aviso, String::from_utf8_lossy(a.salida_tarea()));
    assert_eq!(sh(&t.0, "git log -1 --format=%s").trim(), "arreglo del menú / git");
    assert!(correr_git(&mut a, 3));
    assert_eq!(marca(&a, "src"), Marca::NINGUNA, "confirmado: sin marcas");
    // Subir (la primera vez, con -u origin HEAD); con una clave que después no queda.
    a.ejecutar(id::GIT_SUBIR);
    assert!(a.form_git.abierta);
    assert!(a.form_git.poner_clave("secreta"));
    a.frame(&s, 0);
    tecla(&mut a, codigo::ENTER);
    assert!(correr_tarea(&mut a));
    assert!(!a.aviso_error, "{} {:?}", a.aviso, String::from_utf8_lossy(a.salida_tarea()));
    assert!(a.clave_tarea(&mut [0u8; 256]) == 0, "la clave no queda");
    assert_eq!(sh(&remoto, "git log -1 --format=%s principal").trim(), "arreglo del menú / git");
    assert!(correr_git(&mut a, 4));
    assert_eq!((a.git.adelante, a.git.atras), (0, 0));
    // Otro sube un cambio; bajarlo.
    sh(&base, &std::format!("git clone -q {remoto} {otra}"));
    sh(&otra, "printf 'nuevo\\n' > NUEVO.txt && git add -A && git commit -qm tres && git push -q");
    a.ejecutar(id::GIT_BAJAR);
    tecla(&mut a, codigo::ENTER);
    assert!(correr_tarea(&mut a));
    assert!(!a.aviso_error, "{} {:?}", a.aviso, String::from_utf8_lossy(a.salida_tarea()));
    assert!(std::path::Path::new(&std::format!("{}/NUEVO.txt", t.0)).exists());
    assert!(a.arbol.hijo_llamado(0, b"NUEVO.txt").is_some(), "el explorador lo muestra");
    // Una falla se explica: confirmar sin cambios y sin agregar.
    a.form_git.abrir_confirmar(1);
    assert!(a.form_git.poner_mensaje("nada"));
    a.form_git.todo = false;
    tecla(&mut a, codigo::ENTER);
    assert!(correr_tarea(&mut a));
    assert!(a.aviso_error && a.n_detalle > 0);
    a.frame(&s, 0);
    // Escape cancela y borra la clave.
    a.ejecutar(id::GIT_SUBIR);
    assert!(a.form_git.poner_clave("otra"));
    tecla(&mut a, codigo::ESC);
    assert!(!a.form_git.abierta && a.clave_tarea(&mut [0u8; 256]) == 0 && a.tarea.is_none());
    let _ = std::fs::remove_dir_all(&remoto);
    let _ = std::fs::remove_dir_all(&otra);
}

#[test]
fn completa_con_lo_del_proyecto_y_avisa_la_norma() {
    let t = proyecto("indice");
    std::fs::write(std::format!("{}/src/vidrio.rs", t.0), "/// Mezcla con opacidad.\npub fn velar_todo() {}\n").unwrap();
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    assert_eq!(a.indice(), (0, false), "se arma después de mirar git");
    assert!(correr_git(&mut a, 1));
    assert_eq!(a.indice(), (1, false));
    let main_rs = std::format!("{}/src/main.rs", t.0);
    a.abrir_archivo(main_rs.as_bytes());
    let rn = a.ranura_activa().unwrap();
    assert_eq!(a.editores[rn].lenguaje().fragmentos.iter().filter(|f| ["fn", "tope", "prueba"].contains(&f.atajo)).count(), 3);
    let (_, ed) = App::partes_editor(a.dist.rect_de(EDITOR, a.rect_trabajo()).unwrap());
    a.evento(&Evento::MouseClick(Point2D::new(ed.x + 200, ed.y + 10)));
    a.evento(&Evento::MouseSuelto(Point2D::new(ed.x + 200, ed.y + 10)));
    tecla(&mut a, codigo::FIN);
    tecla(&mut a, codigo::ENTER);
    let lista = |a: &App| -> Vec<String> {
        let e = &a.editores[rn];
        (0..e.n_sugerencias()).map(|i| String::from_utf8(e.sugerencia(i).unwrap().0.to_vec()).unwrap()).collect()
    };
    for k in [47, 18, 38] {
        tecla(&mut a, k); // «vel»
    }
    assert_eq!(lista(&a), ["velar_todo"]);
    assert_eq!(a.editores[rn].detalle_sugerencia(0), "fn · Mezcla con opacidad.");
    // Lo que la norma no permite: primero y en rojo (es un aviso).
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ENTER);
    for k in [33, 7] {
        tecla(&mut a, k); // «f6»
    }
    assert_eq!(lista(&a)[0], "f64");
    assert!(matches!(a.editores[rn].sugerencia(0).unwrap().1, rustgraph_editor::OrigenSugerencia::Aviso(_)));
    assert!(a.editores[rn].detalle_sugerencia(0).contains("Q64"));
    // Dentro de las pruebas no se avisa.
    tecla(&mut a, codigo::ESC);
    a.editores[rn].insertar(b"\n#[cfg(test)]\nf6");
    tecla(&mut a, 7);
    assert!(!lista(&a).iter().any(|w| w == "f64"), "{:?}", lista(&a));
    // Guardar un .rs vuelve a armar el índice (después de mirar git).
    std::fs::write(std::format!("{}/src/vidrio.rs", t.0), "pub fn velar_todo() {}\npub const VELO: u8 = 3;\n").unwrap();
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    tecla(&mut a, 31);
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert!(correr_git(&mut a, 2));
    assert_eq!(a.indice(), (2, false));
}

#[test]
fn ctrl_clic_en_un_error_de_cargo_abre_el_archivo_ahi() {
    let t = proyecto("ubicacion");
    std::fs::write(std::format!("{}/src/main.rs", t.0), "fn main() {\n    let x: u8 = \"no\";\n}\n").unwrap();
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    // La terminal, debajo de las pestañas «Terminal | IA».
    let r = App::area_abajo(a.dist.rect_de(TERMINAL, a.rect_trabajo()).unwrap());
    // El punto de la pantalla donde está la celda (columna, renglón).
    let punto = |a: &App, c: u16, f: u16| {
        (r.y..r.y + r.h as i32)
            .flat_map(|y| (r.x..r.x + r.w as i32).map(move |x| Point2D::new(x, y)))
            .find(|&p| a.terminal.celda_en(r, &Fuente::MONO, p) == Some((c, f)))
            .unwrap()
    };
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.recibir_terminal(b"error[E0308]: mismatched types\r\n --> src/main.rs:2:17\r\n --> src/falta.rs:1:1\r\n");
    a.frame(&s, 0); // la terminal toma el tamaño de su panel: lo escrito queda
    // Encima: se subraya y la barra de estado dice qué hacer.
    let sobre = punto(&a, 8, 1);
    a.evento(&Evento::MouseMove(sobre));
    assert!(a.ubicacion_en(r, sobre).is_some());
    assert!(a.ubicacion_en(r, punto(&a, 2, 0)).is_none(), "«error[E0308]» no es una ubicación");
    a.frame(&s, 0);
    // Un clic solo da el foco a la terminal; con Ctrl abre el archivo.
    a.evento(&Evento::MouseClick(sobre));
    a.evento(&Evento::MouseSuelto(sobre));
    assert_eq!(a.pestanas.cantidad(), 0);
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    a.evento(&Evento::MouseClick(sobre));
    a.evento(&Evento::MouseSuelto(sobre));
    let rn = a.ranura_activa().unwrap();
    assert_eq!(a.pestanas.cantidad(), 1);
    assert_eq!(a.foco, Foco::Editor);
    let e = &a.editores[rn];
    assert_eq!(&e.texto()[e.seleccion().0..][..4], b"\"no\"", "línea 2, columna 17");
    // Lo que no existe se dice.
    let falta = punto(&a, 8, 2);
    a.evento(&Evento::MouseClick(falta));
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert!(a.aviso_error);
    assert_eq!(a.pestanas.cantidad(), 1);
}

#[test]
fn buscar_y_reemplazar_en_todo_el_proyecto() {
    let t = proyecto("buscar");
    std::fs::write(std::format!("{}/src/main.rs", t.0), "fn main() {\n    pieza();\n}\n").unwrap();
    std::fs::write(std::format!("{}/src/pieza.rs", t.0), "pub fn pieza() {}\n// otra pieza, no piezas\n").unwrap();
    std::fs::write(std::format!("{}/docs/notas.txt", t.0), "la pieza\n").unwrap();
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    assert!(correr_git(&mut a, 1));
    // main.rs abierto y cambiado sin guardar: se busca en lo que tiene el editor.
    a.abrir_archivo(std::format!("{}/src/main.rs", t.0).as_bytes());
    let rn = a.ranura_activa().unwrap();
    a.editores[rn].ir_a(0, false);
    a.editores[rn].insertar(b"// pieza nueva\n");
    // Ctrl+Mayús+F abre el panel con el teclado en «Buscar»; se escribe y Enter.
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    tecla(&mut a, 33);
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    assert_eq!((a.lateral, a.foco), (Lateral::Buscar, Foco::Explorador));
    for k in [25, 23, 18, 44, 30] {
        tecla(&mut a, k); // «pieza»
    }
    tecla(&mut a, codigo::ENTER);
    let filas = |a: &App| -> Vec<(u32, String)> { (0..a.busqueda.filas()).map(|i| { let f = a.busqueda.fila(i).unwrap(); (f.linea, String::from(a.busqueda.texto(f))) }).collect() };
    assert_eq!(
        filas(&a),
        [
            (0, "Cargo.toml".into()),
            (2, "name = \"pieza\"".into()),
            (0, "docs/notas.txt".into()),
            (1, "la pieza".into()),
            (0, "src/main.rs".into()),
            (1, "// pieza nueva".into()),
            (3, "pieza();".into()),
            (0, "src/pieza.rs".into()),
            (1, "pub fn pieza() {}".into()),
            (2, "// otra pieza, no piezas".into()),
            (2, "// otra pieza, no piezas".into()),
        ]
    );
    // Se dibuja sin romper nada.
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.frame(&s, 0);
    // Abrir un resultado: el archivo, con lo encontrado elegido.
    a.abrir_resultado(9);
    let r = a.ranura_activa().unwrap();
    assert!(a.rutas[r].as_ref().unwrap().como_bytes().ends_with(b"src/pieza.rs"));
    assert_eq!(a.editores[r].texto_seleccionado(), b"pieza");
    assert_eq!(a.editores[r].seleccion().0, "pub fn pieza() {}\n// otra ".len());
    a.quitar_ranura(r);
    // Con palabra entera, «piezas» no cuenta; reemplazar todo pregunta antes.
    a.panel_buscar.palabra = true;
    assert!(a.panel_buscar.poner_reemplazar("parte"));
    a.accion_buscar(panel_buscar::AccionBuscar::ReemplazarTodo);
    assert_eq!(a.busqueda.coincidencias, 6);
    assert_eq!(a.pendiente, Pendiente::ReemplazarProyecto);
    a.responder(Respuesta::Boton(0));
    // Los cerrados, en el disco; el abierto, en el editor (sin guardar).
    assert_eq!(std::fs::read_to_string(std::format!("{}/src/pieza.rs", t.0)).unwrap(), "pub fn parte() {}\n// otra parte, no piezas\n");
    assert_eq!(std::fs::read_to_string(std::format!("{}/docs/notas.txt", t.0)).unwrap(), "la parte\n");
    assert_eq!(std::fs::read_to_string(std::format!("{}/src/main.rs", t.0)).unwrap(), "fn main() {\n    pieza();\n}\n");
    assert_eq!(a.editores[rn].texto(), b"// parte nueva\nfn main() {\n    parte();\n}\n");
    assert!(a.editores[rn].modificado());
    assert_eq!((a.busqueda.coincidencias, a.aviso, a.aviso_error), (0, "Reemplazado", false));
    assert_eq!(&a.detalle[..a.n_detalle], b"6 en 4 archivos");
    assert!(std::fs::read_to_string(std::format!("{}/Cargo.toml", t.0)).unwrap().contains("name = \"parte\""));
    // Esc vuelve al editor; la pestaña «Explorador» vuelve al árbol.
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.foco, Foco::Editor);
    let r = a.dist.rect_de(EXPLORADOR, a.rect_trabajo()).unwrap();
    let pe = App::pestana_lateral(r, Lateral::Explorador);
    for ev in [Evento::MouseMove(Point2D::new(pe.x + 5, pe.y + 5)), Evento::MouseClick(Point2D::new(pe.x + 5, pe.y + 5)), Evento::MouseSuelto(Point2D::new(pe.x + 5, pe.y + 5))] {
        a.evento(&ev);
    }
    assert_eq!(a.lateral, Lateral::Explorador);
}

#[test]
fn lo_hecho_afuera_aparece_solo() {
    let t = proyecto("vigilar");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    let src = a.arbol.hijo_llamado(0, b"src").unwrap();
    a.cargar_carpeta(src);
    a.arbol.alternar(src);
    assert!(!a.revisar_cambios(), "sin cambios, nada");
    // Afuera: un archivo en la raíz, uno en src y una carpeta nueva.
    std::fs::write(std::format!("{}/build.rs", t.0), "fn main() {}\n").unwrap();
    std::fs::write(std::format!("{}/src/aaa.rs", t.0), "\n").unwrap();
    std::fs::create_dir(std::format!("{}/Ejemplos", t.0)).unwrap();
    assert!(a.revisar_cambios());
    assert_eq!(hijos(&a, 0), ["docs", "Ejemplos", "src", "binario.bin", "build.rs", "Cargo.toml"], "cada uno en su lugar");
    assert_eq!(hijos(&a, src), ["aaa.rs", "main.rs"]);
    assert_eq!(a.arbol.hijo_llamado(0, b"src"), Some(src), "src es el mismo nodo");
    assert!(a.arbol.nodo(src).unwrap().abierto, "y sigue abierta");
    // Borrado afuera: se va.
    std::fs::remove_file(std::format!("{}/src/aaa.rs", t.0)).unwrap();
    std::fs::remove_dir(std::format!("{}/Ejemplos", t.0)).unwrap();
    assert!(a.revisar_cambios());
    assert_eq!(hijos(&a, src), ["main.rs"]);
    assert_eq!(hijos(&a, 0), ["docs", "src", "binario.bin", "build.rs", "Cargo.toml"]);
    // Un archivo abierto sin cambios que cambia afuera se vuelve a leer.
    let main_rs = std::format!("{}/src/main.rs", t.0);
    a.abrir_archivo(main_rs.as_bytes());
    let rn = a.ranura_activa().unwrap();
    std::fs::write(&main_rs, "fn main() { afuera() }\n").unwrap();
    assert!(a.revisar_cambios());
    assert_eq!(a.editores[rn].texto(), b"fn main() { afuera() }\n");
    assert!(!a.editores[rn].modificado());
    // Con cambios sin guardar, no se toca.
    a.editores[rn].insertar(b"// mio\n");
    std::fs::write(&main_rs, "otra cosa\n").unwrap();
    a.revisar_cambios();
    assert!(a.editores[rn].texto().starts_with(b"// mio\n"));
    // Un archivo abierto de una carpeta que no está abierta en el explorador también.
    std::fs::write(std::format!("{}/docs/leeme.txt", t.0), "uno\n").unwrap();
    a.revisar_cambios();
    a.abrir_archivo(std::format!("{}/docs/leeme.txt", t.0).as_bytes());
    let rd = a.ranura_activa().unwrap();
    std::fs::write(std::format!("{}/docs/leeme.txt", t.0), "dos\n").unwrap();
    assert!(a.revisar_cambios());
    assert_eq!(a.editores[rd].texto(), b"dos\n");
    // Muchos cambios seguidos: los lugares del explorador se vuelven a usar.
    let antes = a.arbol.cantidad();
    for i in 0..50 {
        let f = std::format!("{}/src/tmp{i}.rs", t.0);
        std::fs::write(&f, "").unwrap();
        a.revisar_cambios();
        std::fs::remove_file(&f).unwrap();
        a.revisar_cambios();
    }
    assert!(a.arbol.cantidad() <= antes + 1, "{} > {}", a.arbol.cantidad(), antes + 1);
}

#[test]
fn todas_las_ordenes_con_ctrl_mayus_p() {
    let t = proyecto("ordenes");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    let abrir = |a: &mut App| {
        a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
        a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
        tecla(a, 25); // «p»
        a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
        a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
    };
    abrir(&mut a);
    assert!(a.lanzador.abierto);
    // «termi» + Enter: oculta la terminal (como el menú Ver).
    for k in [20, 18, 19, 50, 23] {
        tecla(&mut a, k);
    }
    assert!(a.ver_terminal);
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut px = vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        a.frame(&s, 0);
        rustgraph_png::guardar_surface_png(&std::format!("{dir}/lanzador.png"), &s).ok();
    }
    tecla(&mut a, codigo::ENTER);
    assert!(!a.lanzador.abierto && !a.ver_terminal);
    // «buscar»: el panel de búsqueda.
    abrir(&mut a);
    for k in [48, 22, 31, 46, 30, 19] {
        tecla(&mut a, k);
    }
    let mut px = vec![0u32; 1280 * 760];
    // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
    let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
    a.frame(&s, 0);
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.lateral, Lateral::Buscar);
    // Esc cierra sin hacer nada.
    abrir(&mut a);
    tecla(&mut a, codigo::ESC);
    assert!(!a.lanzador.abierto);
}

#[test]
fn la_ia_responde_de_a_pedazos_y_se_inserta_su_codigo() {
    let t = proyecto("ia");
    std::fs::write(std::format!("{}/src/main.rs", t.0), "fn main() {}\n").unwrap();
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    // Sin un archivo abierto no hay qué explicar; igual se muestra el panel.
    a.ejecutar(id::IA_EXPLICAR);
    assert_eq!(a.abajo, Abajo::Ia);
    assert!(a.tomar_pedido_ia().is_none());
    a.ir_a_ubicacion(b"src/main.rs", 1, 0);
    a.ejecutar(id::IA_EXPLICAR);
    let p = String::from_utf8_lossy(a.tomar_pedido_ia().unwrap()).into_owned();
    assert!(p.starts_with("POST /api/chat HTTP/1.0\r\n"), "{p}");
    assert!(p.contains("\"model\":\"qwen2.5:7b\""), "{p}");
    assert!(p.contains("Archivo src/main.rs:\\n```rust\\nfn main() {}"), "{p}");
    // Mientras responde no se pregunta otra cosa.
    a.ejecutar(id::IA_REVISAR);
    assert!(a.tomar_pedido_ia().is_none());
    // La respuesta llega cortada en cualquier lado (hasta en medio de una letra).
    a.recibir_ia(b"HTTP/1.0 200 OK\r\nContent-Type: application/x-ndjson\r\n\r\n{\"message\":{\"role\":\"assistant\",\"content\":\"Hola. Us\xc3");
    a.recibir_ia(b"\xa1:\\n```rust\\nfn uno() {}\\n```\"},\"done\":false}\n{\"message\":{\"content\":\"\"},\"done\":true}\n");
    a.ia_terminada(true);
    assert!(!a.ia_error);
    assert_eq!(a.conversacion.turno(1).unwrap().1, "Hola. Usá:\n```rust\nfn uno() {}\n```".as_bytes());
    // «Insertar código» lo pone en el editor, donde está el cursor.
    a.ejecutar(id::IA_INSERTAR);
    let rn = a.ranura_activa().unwrap();
    assert!(String::from_utf8_lossy(a.editores[rn].texto()).contains("fn uno() {}"));
    assert_eq!(a.foco, Foco::Editor);
    // La pregunta siguiente lleva lo conversado.
    assert!(a.panel_ia.poner_pregunta("¿y después?"));
    a.accion_ia(panel_ia::AccionIa::Preguntar);
    assert_eq!(a.panel_ia.pregunta().texto(), "");
    let p = String::from_utf8_lossy(a.tomar_pedido_ia().unwrap()).into_owned();
    assert!(p.contains("Hola. Usá") && p.contains("¿y después?"), "{p}");
    assert_eq!(a.conversacion.cantidad(), 4);
    // Sin Ollama (no se pudo conectar): lo dice.
    a.ia_terminada(false);
    assert!(a.ia_error);
    assert_eq!(a.conversacion.turno(3).unwrap().1, b"[sin respuesta]");
    // Parar corta la respuesta en curso.
    a.ejecutar(id::IA_EXPLICAR);
    assert!(a.tomar_pedido_ia().is_some());
    a.recibir_ia(b"HTTP/1.0 200 OK\r\n\r\n{\"message\":{\"content\":\"Es\"},\"done\":false}\n");
    a.accion_ia(panel_ia::AccionIa::Parar);
    assert!(a.cortar_ia());
    a.ia_terminada(false);
    assert_eq!(a.conversacion.turno(5).unwrap().1, b"Es [cortado]");
    // Un modelo que no está: el error de Ollama va al aviso.
    a.accion_ia(panel_ia::AccionIa::Nueva);
    assert_eq!(a.conversacion.cantidad(), 0);
    assert!(a.panel_ia.poner_pregunta("hola"));
    a.accion_ia(panel_ia::AccionIa::Preguntar);
    assert!(a.tomar_pedido_ia().is_some());
    a.recibir_ia(b"HTTP/1.0 404 Not Found\r\n\r\n{\"error\":\"model 'x' not found\"}");
    a.ia_terminada(true);
    assert!(a.ia_error);
    assert_eq!(&a.detalle[..a.n_detalle], b"model 'x' not found");
    // Los modelos instalados: se piden y se pasa al siguiente (y main lo guarda).
    a.ejecutar(id::IA_MODELO);
    assert_eq!(a.tomar_pedido_ia(), Some(ia::PEDIDO_MODELOS));
    a.recibir_ia(b"HTTP/1.0 200 OK\r\n\r\n{\"models\":[{\"name\":\"qwen2.5:7b\",\"model\":\"qwen2.5:7b\"},{\"name\":\"gemma4:12b\"}]}");
    a.ia_terminada(true);
    assert_eq!(a.tomar_modelo_ia(), Some(&b"gemma4:12b"[..]));
    assert_eq!(a.tomar_modelo_ia(), None);
    a.ejecutar(id::IA_MODELO);
    assert_eq!(a.tomar_modelo_ia(), Some(&b"qwen2.5:7b"[..]), "da la vuelta");
    a.cargar_modelo_ia(b"gemma4:12b\n");
    assert!(a.panel_ia.poner_pregunta("hola"));
    a.accion_ia(panel_ia::AccionIa::Preguntar);
    let p = String::from_utf8_lossy(a.tomar_pedido_ia().unwrap()).into_owned();
    assert!(p.contains("\"model\":\"gemma4:12b\""), "{p}");
}

#[test]
fn la_ventana_de_un_archivo_largo_toma_lineas_enteras() {
    let t = b"uno\ndos\ntres\ncuatro\ncinco\n";
    assert_eq!(ventana(t, 0, 100), &t[..]);
    let v = ventana(t, 10, 12);
    assert!(v.len() <= 12 && v.ends_with(b"\n"), "{:?}", String::from_utf8_lossy(v));
    assert!(v.starts_with(b"dos") || v.starts_with(b"tres"), "{:?}", String::from_utf8_lossy(v));
}

#[test]
fn los_dialogos_del_catalogo_se_contestan_con_el_teclado() {
    use rustgraph_teclado::codigo;
    let t = proyecto("dialogos");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    // Los mensajes: los dos textos entran; Enter y Escape los cierran.
    a.ejecutar(id::ATAJOS);
    assert_eq!(a.dialogos.cual(), Some(dialogos::ATAJOS), "el texto de los atajos entra");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.dialogos.abierto());
    a.ejecutar(id::ACERCA);
    assert_eq!(a.dialogos.cual(), Some(dialogos::ACERCA));
    tecla(&mut a, codigo::ESC);
    assert!(!a.dialogos.abierto());
    // Cerrar con cambios: Tab, Tab y Enter es «Cancelar»; Tab y Enter, «No guardar».
    a.abrir_archivo(std::format!("{}/Cargo.toml", t.0).as_bytes());
    let rn = a.ranura_activa().unwrap();
    a.editores[rn].insertar(b"# cambio\n");
    a.ejecutar(id::CERRAR_PESTANA);
    assert_eq!(a.dialogos.cual(), Some(dialogos::CAMBIOS_ARCHIVO));
    for k in [codigo::TAB, codigo::TAB, codigo::ENTER] {
        tecla(&mut a, k);
    }
    assert!(!a.dialogos.abierto() && a.pestanas.cantidad() == 1, "cancelado: la pestaña sigue");
    a.ejecutar(id::CERRAR_PESTANA);
    for k in [codigo::TAB, codigo::ENTER] {
        tecla(&mut a, k);
    }
    assert_eq!(a.pestanas.cantidad(), 0, "no guardar: se cerró");
    // Un archivo nuevo con acento, con el teclado latinoamericano (tecla muerta y vocal).
    a.fijar_teclado(rustgraph_teclado::Distribucion::Latinoamerica);
    a.accion_explorador(id::NUEVO_ARCHIVO, None);
    assert_eq!(a.dialogos.cual(), Some(dialogos::NUEVO_ARCHIVO));
    for k in [26, 30, 49, 52, 19, 31, codigo::ENTER] {
        tecla(&mut a, k);
    }
    assert!(!a.dialogos.abierto());
    assert!(std::path::Path::new(&std::format!("{}/án.rs", t.0)).exists(), "se creó «án.rs»");
}

#[test]
fn el_menu_del_explorador_es_del_catalogo() {
    use rustgraph_teclado::codigo;
    let t = proyecto("contextual");
    let mut a = app();
    a.abrir_proyecto(t.0.as_bytes());
    let area = a.rect_trabajo();
    let r = a.dist.rect_de(EXPLORADOR, area).unwrap();
    // Un clic derecho en lo vacío del explorador: el menú de la raíz.
    let vacio = Point2D::new(r.x + 20, r.y + r.h as i32 - 40);
    a.evento(&Evento::MouseMove(vacio));
    a.evento(&Evento::MouseAuxClick(vacio));
    assert!(a.menu.abierto(), "el clic derecho lo abre");
    // Abajo, abajo y Enter: «Nueva carpeta»; pide el nombre y la crea.
    for k in [codigo::ABAJO, codigo::ABAJO, codigo::ENTER] {
        tecla(&mut a, k);
    }
    assert!(!a.menu.abierto());
    assert_eq!(a.dialogos.cual(), Some(dialogos::NUEVA_CARPETA));
    for k in [46, codigo::ENTER] {
        tecla(&mut a, k); // «c»
    }
    assert!(std::path::Path::new(&std::format!("{}/c", t.0)).is_dir(), "se creó la carpeta «c»");
    // Otro clic derecho y un clic afuera: se cierra sin hacer nada.
    a.evento(&Evento::MouseAuxClick(vacio));
    assert!(a.menu.abierto());
    let afuera = Point2D::new(r.right() as i32 + 300, r.y + 20);
    a.evento(&Evento::MouseClick(afuera));
    assert!(!a.menu.abierto() && !a.dialogos.abierto());
}

#[test]
fn la_barra_de_menus_es_del_catalogo() {
    use rustgraph_teclado::codigo;
    let mut a = app();
    // «Ayuda», abajo y Enter: los atajos.
    let ayuda = a.barra.centro_titulo(4);
    a.evento(&Evento::MouseMove(ayuda));
    a.evento(&Evento::MouseClick(ayuda));
    assert!(a.barra.abierto());
    tecla(&mut a, codigo::ABAJO);
    tecla(&mut a, codigo::ENTER);
    assert!(!a.barra.abierto());
    assert_eq!(a.dialogos.cual(), Some(dialogos::ATAJOS));
    tecla(&mut a, codigo::ESC);
    // Sin proyecto, «Iniciar repositorio» no se puede elegir (ni en el lanzador).
    a.habilitar_menus();
    assert!(!a.barra.habilitado(id::GIT_INICIAR) && !a.barra.habilitado(id::GIT_ACTUALIZAR));
    // Un clic en un título abre; otro clic afuera cierra, y el clic sigue para la pantalla.
    let archivo = a.barra.centro_titulo(0);
    a.evento(&Evento::MouseClick(archivo));
    assert!(a.barra.abierto());
    a.evento(&Evento::MouseClick(Point2D::new(600, 500)));
    assert!(!a.barra.abierto() && !a.dialogos.abierto());
}

#[test]
fn el_dialogo_de_carpetas_es_del_catalogo_y_tapa_todo() {
    use rustgraph_teclado::codigo;
    let t = proyecto("elegir");
    let mut a = app();
    a.cargar_recientes(std::format!("{}\n", t.0).as_bytes());
    a.ejecutar(id::ABRIR_CARPETA);
    assert!(a.elegir.abierto());
    // Tapa todo: un clic en el explorador de abajo no le llega; Escape lo cierra sin abrir nada.
    a.evento(&Evento::MouseClick(Point2D::new(5, 300)));
    assert!(a.elegir.abierto(), "el clic es suyo");
    tecla(&mut a, codigo::ESC);
    assert!(!a.elegir.abierto());
    assert!(a.proyecto.is_none(), "cancelado: no abrió nada");
}
