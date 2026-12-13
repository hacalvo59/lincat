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
        textos: leak(MAX_ARCHIVOS * BYTES_ARCHIVO),
        lectura: leak(BYTES_ARCHIVO),
        nodos: Vec::leak(vec![NODO_VACIO; MAX_NODOS]),
        nombres: leak(BYTES_NOMBRES),
        celdas: Vec::leak(vec![CELDA_VACIA; CELDAS_TERMINAL]),
        archivos: std::boxed::Box::leak(std::boxed::Box::new(MaybeUninit::uninit())),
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
    (0..a.arbol.cantidad() as u16).filter(|&i| a.arbol.padre(i) == Some(nodo)).map(|i| String::from_utf8(a.arbol.texto(i).to_vec()).unwrap()).collect()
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
    assert!(a.dialogo.abierto(), "pregunta si guarda");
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
    assert!(!a.quiere_salir() && a.dialogo.abierto());
    a.responder(Respuesta::Boton(0));
    assert!(a.quiere_salir());
    assert!(std::fs::read_to_string(std::format!("{}/Cargo.toml", t.0)).unwrap().starts_with("# otro"));
}

#[test]
fn crear_un_proyecto_nuevo() {
    let padre = proyecto("nuevo");
    let mut a = app();
    let p = Ruta::de(padre.0.as_bytes()).unwrap();
    a.crear_proyecto(&p, "1malo");
    assert!(a.aviso_error, "no empieza con número");
    a.crear_proyecto(&p, "fresadora");
    let base = std::format!("{}/fresadora", padre.0);
    assert!(std::fs::read_to_string(std::format!("{base}/Cargo.toml")).unwrap().contains("name = \"fresadora\""));
    assert!(std::fs::read_to_string(std::format!("{base}/src/main.rs")).unwrap().contains("fn main()"));
    assert_eq!(a.proyecto(), Some(base.as_bytes()), "queda abierto");
    assert_eq!(a.pestanas.cantidad(), 1, "con src/main.rs abierto");
    a.crear_proyecto(&p, "fresadora");
    assert!(a.aviso_error, "ya existe");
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
fn la_x_saca_un_proyecto_de_los_recientes_sin_tocar_la_carpeta() {
    let t = proyecto("quitar");
    let mut a = app();
    a.cargar_recientes(std::format!("/uno\n{}\n/tres\n", t.0).as_bytes());
    // Clic en la ✕ de la segunda fila.
    let x = a.quitar_reciente_rect(1);
    a.evento(&Evento::MouseClick(x.centro()));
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
