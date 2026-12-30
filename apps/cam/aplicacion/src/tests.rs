//! Pruebas de la app sin hardware: flujos completos con archivos reales en una
//! carpeta temporal, red contra un servidor local y dibujo en memoria.

extern crate std;

use super::*;
use cam_biblioteca::contorno::Figura;
use cam_biblioteca::nombre::Nombre;
use componentes::teclado::codigo;
use motor::q64::Punto2;
use motor::q64::Q64;
use std::string::String;
use std::vec;
use std::vec::Vec;

const W: u32 = 1280;
const H: u32 = 800;
const S: u64 = 1_000_000_000;

std::thread_local! {
    /// Las reservas de la prueba que corre en este hilo: se devuelven cuando termina (cada
    /// prueba corre en su hilo). Sin esto cada prueba dejaba su app entera reservada y, con
    /// doscientas, la máquina se quedaba sin memoria.
    static RESERVAS: core::cell::RefCell<Vec<std::boxed::Box<dyn core::any::Any>>> = const { core::cell::RefCell::new(Vec::new()) };
}

/// Como `Vec::leak`, pero la memoria se devuelve al terminar la prueba (cuando termina su
/// hilo, después de soltar la app que la usa).
pub(crate) fn reserva<T: 'static>(mut v: Vec<T>) -> &'static mut [T] {
    let (p, n) = (v.as_mut_ptr(), v.len());
    // Mover el Vec no mueve lo que guarda: el puntero sigue valiendo.
    RESERVAS.with(|r| r.borrow_mut().push(std::boxed::Box::new(v)));
    // SAFETY: lo guardado vive hasta que termina el hilo de la prueba, y la app que lo usa se
    // suelta antes (vive dentro de la función de la prueba).
    unsafe { core::slice::from_raw_parts_mut(p, n) }
}

/// Memoria de prueba (vive todo el test).
fn memoria() -> Memoria<'static> {
    let vacio = Elemento { figura: Figura::Linea { a: motor::q64::Punto2::ORIGEN, b: motor::q64::Punto2::ORIGEN }, capa: Nombre::VACIO, entidad: 0 };
    Memoria {
        editor: reserva(vec![0u8; 4 << 20]),
        capa: reserva(vec![0u32; (W * H) as usize]),
        dxf_texto: reserva(vec![0u8; 1 << 20]),
        dxf_elementos: reserva(vec![vacio; 10_000]),
        dxf_contornos: reserva(vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 1000]),
        dxf_puntos: reserva(vec![cam_biblioteca::proceso::PuntoCapa { p: motor::q64::Punto2::ORIGEN, capa: Nombre::VACIO }; 1000]),
        diseno: reserva(vec![0u8; crate::diseno::bytes_memoria()]),
        diseno_color: reserva(vec![0u32; (W * H) as usize]),
        diseno_caras: reserva(vec![0u32; (W * H) as usize]),
        ensamble: reserva(vec![0u8; crate::ensamble::bytes_memoria()]),
        ensamble_color: reserva(vec![0u32; (W * H) as usize]),
        ensamble_caras: reserva(vec![0u32; (W * H) as usize]),
        pieza_aux: reserva(Vec::new()),
        material: q64_en_cero(3 << 17),
        material_color: reserva(vec![0u32; (W * H) as usize]),
        cubos: reserva(vec![0u8; cam_biblioteca::capas::bytes_memoria()]),
        texto_w: reserva(vec![0u8; 1 << 20]),
        archivos_nombres: reserva(vec![0u8; componentes::dialogo::BANCO_NOMBRES]),
        archivos_entradas: reserva(vec![Default::default(); componentes::dialogo::MAX_ENTRADAS]),
        campos: reserva(vec![rustgraph_logica::TensorWidget::nuevo(); crate::CAMPOS]),
        previa: reserva(vec![crate::previa::Trazo::VACIO; crate::previa::MAX_TRAMOS]),
        hoja: reserva(vec![0u8; crate::informe::HOJA_BYTES]),
        hoja_renglones: reserva(vec![0u32; crate::informe::HOJA_RENGLONES]),
        relieve: crate::tallado::MemoriaRelieve {
            alturas: q64_en_cero(crate::tallado::CELDAS),
            dist: reserva(vec![0i64; crate::tallado::CELDAS]),
            trabajo: reserva(vec![0i64; crate::tallado::LARGO_TRABAJO]),
            huella: q64_en_cero(crate::tallado::LARGO_HUELLA),
            z: q64_en_cero(crate::tallado::CELDAS),
            medio: reserva(vec![0i64; crate::tallado::CELDAS]),
        },
        en_v: crate::tallado::MemoriaV {
            dist: reserva(vec![0i64; crate::tallado::CELDAS]),
            rasgo: reserva(vec![0u32; crate::tallado::CELDAS]),
            marca: reserva(vec![0u8; crate::tallado::CELDAS]),
            trabajo: reserva(vec![0i64; crate::tallado::LARGO_TRABAJO_V]),
        },
        tensor: reserva(vec![0u64; cam_biblioteca::tensor::PALABRAS]),
        imagen_archivo: reserva(vec![0u8; crate::imagen_relieve::ARCHIVO_BYTES]),
        imagen_trabajo: reserva(vec![0u8; crate::imagen_relieve::TRABAJO_BYTES]),
        imagen_px: reserva(vec![0u32; crate::imagen_relieve::PIXELES]),
        imagen_marcas: reserva(vec![0u8; crate::imagen_relieve::MARCAS]),
        imagen_vuelta: reserva(vec![motor::q64::Punto2::ORIGEN; crate::imagen_relieve::VUELTA]),
        torno: q64_en_cero(crate::torno::MUESTRAS),
        anillos: reserva(vec![cam_biblioteca::torno::Anillo::default(); crate::torno::ANILLOS]),
    }
}

/// `n` Q64 en cero sin recorrerlos (la memoria en cero no ocupa páginas hasta que se usa;
/// un `vec![Q64::CERO; n]` las tocaba todas). Todo en cero es un Q64 válido.
fn q64_en_cero(n: usize) -> &'static mut [Q64] {
    let bytes = reserva(vec![0u128; n]);
    // SAFETY: `Q64` es un `i128` (repr transparente o un campo): mismo tamaño y alineación; cero es válido.
    unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut Q64, n) }
}

/// App ya en la pantalla principal.
/// En la memoria del sistema: un `App` pesa 300 KB y la pila de una prueba
/// es de 2 MB (en debug cada paso lo copia).
fn app(config: Config) -> std::boxed::Box<App<'static>> {
    let mut a = std::boxed::Box::new(App::nueva(W, H, config, memoria(), None, 0));
    a.evento(&Evento::TeclaPresionada(codigo::ESPACIO));
    a.evento(&Evento::TeclaLiberada(codigo::ESPACIO));
    assert_eq!(a.pantalla(), Pantalla::Principal);
    // Estas pruebas son del programa; las del diseño usan `app_diseno`.
    a.fijar_modo(Modo::Programa);
    a
}

/// App en la pestaña Diseño.
fn app_diseno() -> std::boxed::Box<App<'static>> {
    let mut a = app(Config::default());
    a.fijar_modo(Modo::Diseno);
    // Como un archivo anterior (sin material): lo que ya andaba sigue andando.
    a.diseno.limpiar();
    a
}

struct Pantalla_ {
    px: Vec<u32>,
}
impl Pantalla_ {
    fn nueva() -> Self {
        Self { px: vec![0; (W * H) as usize] }
    }
    fn s(&mut self) -> Surface {
        unsafe { Surface::new(self.px.as_mut_ptr(), W, H, W, 16, 8, 0) }
    }
}

/// Carpeta temporal que se borra sola.
struct Tmp(String);
impl Tmp {
    fn nueva(nombre: &str) -> Self {
        let d = std::format!("{}/cam-app-{}-{}", std::env::temp_dir().display(), nombre, std::process::id());
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
    fn ruta(&self, f: &str) -> String {
        std::format!("{}/{}", self.0, f)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// De f64 a Q64 y de vuelta (las pruebas miden en mm decimales; el CAM es Q64).
fn qf(v: f64) -> Q64 {
    Q64((v * 18_446_744_073_709_551_616.0) as i128)
}
fn fq(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}
fn q3f(p: [f64; 3]) -> [Q64; 3] {
    p.map(qf)
}

fn tecla(a: &mut App, k: u32) {
    a.evento(&Evento::TeclaPresionada(k));
    a.evento(&Evento::TeclaLiberada(k));
}

fn con_ctrl(a: &mut App, k: u32, mayus: bool) {
    a.evento(&Evento::TeclaPresionada(codigo::CTRL_IZQ));
    if mayus {
        a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    }
    tecla(a, k);
    if mayus {
        a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    }
    a.evento(&Evento::TeclaLiberada(codigo::CTRL_IZQ));
}

const PROGRAMA: &str = "G21 G90\nG0 X0 Y0 Z5\nG1 Z-1 F300\nG1 X40 F600\nG1 Y20\nG1 X0\nG1 Y0\nG0 Z5\n";

#[test]
fn inicio_se_va_solo_o_con_un_clic() {
    let mut a = std::boxed::Box::new(App::nueva(W, H, Config::default(), memoria(), None, 0));
    let mut p = Pantalla_::nueva();
    assert!(matches!(a.pantalla(), Pantalla::Inicio { .. }));
    assert!(a.frame(&p.s(), S));
    assert!(matches!(a.pantalla(), Pantalla::Inicio { .. }), "a 1 s sigue (3 s por defecto)");
    a.frame(&p.s(), 4 * S);
    assert_eq!(a.pantalla(), Pantalla::Principal);
    a.ejecutar(id::ACERCA);
    assert!(matches!(a.pantalla(), Pantalla::Inicio { hasta_ns: 0 }));
    a.frame(&p.s(), 100 * S);
    assert!(matches!(a.pantalla(), Pantalla::Inicio { .. }), "\"Acerca de\" espera un clic");
    a.evento(&Evento::MouseClick(Point2D::new(10, 10)));
    assert_eq!(a.pantalla(), Pantalla::Principal);
}

#[test]
fn abrir_editar_y_guardar() {
    let t = Tmp::nueva("abrir");
    let ruta = t.ruta("pieza.nc");
    std::fs::write(&ruta, PROGRAMA).unwrap();
    let mut a = app(Config::default());
    assert!(a.abrir_archivo(ruta.as_bytes()));
    assert_eq!(a.editor.texto(), PROGRAMA.as_bytes());
    assert_eq!(a.vista.resumen().unwrap().movimientos, 7);
    assert_eq!(a.reproduccion.total_ms(), a.vista.duracion_ms());
    // Escribir al principio: "M3" + Enter (teclado latinoamericano).
    for k in [50, 4, codigo::ENTER] {
        // m, 3, Enter
        tecla(&mut a, k);
    }
    assert!(a.editor.texto().starts_with(b"m3\nG21"));
    assert!(a.editor.modificado());
    con_ctrl(&mut a, 31, false); // Ctrl+S
    assert!(!a.editor.modificado());
    assert_eq!(std::fs::read(&ruta).unwrap(), a.editor.texto());
}

#[test]
fn guardar_como_y_reemplazar() {
    let t = Tmp::nueva("guardar");
    let mut c = Config::default();
    c.carpeta = TextoFijo::de(&t.0);
    let mut a = app(c);
    a.editor.insertar(b"G0 X1\n");
    con_ctrl(&mut a, 31, true); // Ctrl+Mayús+S
    assert!(a.hay_dialogo());
    a.dialogo.fijar_nombre("brida");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.hay_dialogo());
    let ruta = t.ruta("brida.nc");
    assert_eq!(std::fs::read(&ruta).unwrap(), b"G0 X1\n", "agrega la extensión .nc");
    assert_eq!(a.archivo(), Some(ruta.as_bytes()));
    // Otra vez con el mismo nombre: pregunta antes de reemplazar.
    a.editor.insertar(b"G0 X2\n");
    a.ejecutar(id::GUARDAR_COMO);
    a.dialogo.fijar_nombre("brida.nc");
    tecla(&mut a, codigo::ENTER);
    assert!(a.texto_modal().unwrap().contains("ya existe"));
    tecla(&mut a, codigo::ENTER); // Reemplazar
    assert_eq!(std::fs::read(&ruta).unwrap(), b"G0 X1\nG0 X2\n");
}

#[test]
fn cambios_sin_guardar_preguntan() {
    let mut a = app(Config::default());
    a.editor.insertar(b"G1 X5\n");
    con_ctrl(&mut a, 49, false); // Ctrl+N
    assert!(a.texto_modal().unwrap().contains("sin guardar"));
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.editor.texto(), b"G1 X5\n", "Cancelar no toca nada");
    con_ctrl(&mut a, 49, false);
    tecla(&mut a, codigo::ENTER); // Descartar
    assert_eq!(a.editor.texto(), b"");
    // Salir también pregunta.
    a.editor.insertar(b"x");
    a.ejecutar(id::SALIR);
    assert!(!a.quiere_salir());
    tecla(&mut a, codigo::ENTER);
    assert!(a.quiere_salir());
}

#[test]
fn importar_dxf_genera_gcode() {
    let t = Tmp::nueva("dxf");
    let ruta = t.ruta("tapa.dxf");
    std::fs::write(
        &ruta,
        "  0\nSECTION\n  2\nENTITIES\n  0\nLWPOLYLINE\n 70\n1\n 10\n0\n 20\n0\n 10\n80\n 20\n0\n 10\n80\n 20\n40\n 10\n0\n 20\n40\n  0\nCIRCLE\n 10\n40\n 20\n20\n 40\n8\n  0\nSPLINE\n  0\nENDSEC\n  0\nEOF\n",
    )
    .unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(ruta.as_bytes()));
    assert!(matches!(a.modal, Modal::Proceso), "importar abre la ventana de proceso");
    tecla(&mut a, 67); // F9: generar
    let texto = core::str::from_utf8(a.editor.texto()).unwrap();
    assert!(texto.starts_with("%\n(generado por RustGraph CAM)\nG21 G90 G17 G54\n"), "{texto}");
    assert!(a.editor.modificado(), "es un documento nuevo sin guardar");
    assert_eq!(a.archivo(), None);
    let m = a.texto_modal().unwrap();
    assert!(m.contains("2 contornos") && m.contains("ignoraron 1"), "{m}");
    assert!(a.vista.error().is_none());
    let caja = a.vista.resumen().unwrap().caja_corte;
    assert_eq!(caja.max.x, Q64::de_entero(83), "exterior compensado 3 mm");
    // DXF roto: aviso, el editor queda como estaba antes del error de lectura.
    std::fs::write(&ruta, "  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n 10\nmal\n").unwrap();
    tecla(&mut a, codigo::ENTER);
    assert!(!a.importar_dxf(ruta.as_bytes()));
    assert!(a.texto_modal().unwrap().contains("número inválido"));
}

#[test]
fn importar_dxf_con_tallado_en_v() {
    // Una tabla de 80 × 50 con una «L» (trazo 6) y una «O» (radios 8 y 4) en la capa «TALLADO V».
    let t = Tmp::nueva("dxf_v");
    let ruta = t.ruta("cartel.dxf");
    std::fs::write(
        &ruta,
        "  0\nSECTION\n  2\nENTITIES\n\
          0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n80\n 20\n0\n 10\n80\n 20\n50\n 10\n0\n 20\n50\n\
          0\nLWPOLYLINE\n  8\nTALLADO V\n 70\n1\n 10\n10\n 20\n10\n 10\n30\n 20\n10\n 10\n30\n 20\n16\n 10\n16\n 20\n16\n 10\n16\n 20\n40\n 10\n10\n 20\n40\n\
          0\nCIRCLE\n  8\nTALLADO V\n 10\n55\n 20\n25\n 40\n8\n\
          0\nCIRCLE\n  8\nTALLADO V\n 10\n55\n 20\n25\n 40\n4\n\
          0\nENDSEC\n  0\nEOF\n",
    )
    .unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(ruta.as_bytes()));
    let tipos: Vec<_> = a.proceso.operaciones.iter().map(|o| o.tipo).collect();
    assert_eq!(tipos, [cam_biblioteca::proceso::TipoOperacion::TalladoV, cam_biblioteca::proceso::TipoOperacion::ContornoExterior]);
    tecla(&mut a, 67); // F9: generar
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("(Tallado en V"), "{}", &g[..g.len().min(600)]);
    let tallado = &g[g.find("(Tallado en V").unwrap()..g.find("(Contorno exterior").unwrap()];
    let zs: Vec<f64> = tallado.lines().filter(|l| l.starts_with("G1")).filter_map(|l| l.split(' ').find(|w| w.starts_with('Z'))).map(|w| w[1..].parse().unwrap()).collect();
    assert!(zs.iter().all(|&z| (-3.0 - 1e-9..=0.0).contains(&z)), "entre la superficie y el cono del grabador");
    // El simulador: sin choques; el medio de la «L» queda a 3 de hondo, el de la «O» a 2, y
    // al lado de las letras no se tocó.
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!(c.rapidos, 0, "{c:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!((z(13.0, 28.0) + 3.0).abs() < 0.3, "el medio de la L: {}", z(13.0, 28.0));
    assert!((z(55.0, 31.0) + 2.0).abs() < 0.3, "el medio de la O: {}", z(55.0, 31.0));
    assert!(z(55.0, 25.0).abs() < 0.01 && z(40.0, 30.0).abs() < 0.01, "el hueco de la O y entre letras, sin tocar");
    // De costado la «L» es una V: baja 1 por cada 1 desde el borde (fresa de 90°).
    assert!((z(11.0, 28.0) + 1.0).abs() < 0.2 && (z(15.0, 28.0) + 1.0).abs() < 0.2, "{} {}", z(11.0, 28.0), z(15.0, 28.0));
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/tallado_en_v.png"), &pant.s()).ok();
    }
}

#[test]
fn simulacion_resalta_la_linea_en_ejecucion() {
    let t = Tmp::nueva("sim");
    let ruta = t.ruta("p.nc");
    std::fs::write(&ruta, PROGRAMA).unwrap();
    let mut a = app(Config::default());
    a.abrir_archivo(ruta.as_bytes());
    let mut p = Pantalla_::nueva();
    a.frame(&p.s(), 0);
    a.ejecutar(id::REPRODUCIR);
    assert!(a.reproduccion.reproduciendo());
    let mut lineas = Vec::new();
    let mut ahora = 0;
    while a.reproduccion.reproduciendo() && ahora < 120 * S {
        // De a 50 ms: el rápido de la línea 2 dura 60 ms.
        ahora += S / 20;
        a.frame(&p.s(), ahora);
        assert_eq!(a.editor.solo_lectura, a.reproduccion.reproduciendo(), "no se edita mientras se simula");
        let resaltada = a.editor.linea_resaltada();
        assert_eq!(resaltada, a.vista.estado().map(|e| e.linea), "editor y vista de acuerdo");
        if lineas.last() != resaltada.as_ref() {
            lineas.push(resaltada.unwrap());
        }
    }
    assert!(!a.reproduccion.reproduciendo(), "termina sola");
    assert_eq!(lineas, [2, 3, 4, 5, 6, 7, 8], "recorre las líneas con movimiento en orden");
    a.frame(&p.s(), ahora + S);
    assert!(!a.editor.solo_lectura);
    // Paso a paso desde el inicio.
    a.ejecutar(id::DETENER);
    a.frame(&p.s(), ahora + 2 * S);
    a.ejecutar(id::PASO);
    a.frame(&p.s(), ahora + 3 * S);
    a.ejecutar(id::PASO);
    a.frame(&p.s(), ahora + 4 * S);
    assert_eq!(a.editor.linea_resaltada(), Some(3));
}

#[test]
fn enviar_por_red_a_la_cnc() {
    use std::io::Read;
    let servidor = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = servidor.local_addr().unwrap().port();
    let hilo = std::thread::spawn(move || {
        let (mut c, _) = servidor.accept().unwrap();
        let mut v = Vec::new();
        c.read_to_end(&mut v).unwrap();
        v
    });
    let mut c = Config::default();
    c.red_ip = Some([127, 0, 0, 1]);
    c.red_puerto = puerto;
    let mut a = app(c);
    a.editor.insertar(PROGRAMA.as_bytes());
    assert!(a.enviar_por_red());
    assert_eq!(hilo.join().unwrap(), PROGRAMA.as_bytes());
    assert!(a.texto_modal().unwrap().contains("Se enviaron"));
    // Sin configurar: aviso claro.
    let mut b = app(Config::default());
    assert!(!b.enviar_por_red());
    assert!(b.texto_modal().unwrap().contains("red.ip"));
}

#[test]
fn errores_de_archivo_se_explican() {
    let mut a = app(Config::default());
    assert!(!a.abrir_archivo(b"/no/existe/pieza.nc"));
    assert_eq!(a.texto_modal().unwrap(), "No se pudo abrir \"pieza.nc\": no existe.");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.texto_modal(), None);
}

#[test]
fn aviso_de_configuracion_al_arrancar() {
    let c = config::leer(b"corte.lado = arriba\n");
    let a = std::boxed::Box::new(App::nueva(W, H, c, memoria(), None, 0));
    assert!(a.texto_modal().unwrap().contains("línea 1"));
}

#[test]
fn dibuja_todas_las_pantallas() {
    // Logo sintético 40×20 con transparencia.
    let logo_px: &'static [u32] = reserva((0..800u32).map(|i| if i % 40 < 20 { 0xFF2060C0 } else { 0x00000000 }).collect());
    let mut a = std::boxed::Box::new(App::nueva(W, H, Config::default(), memoria(), Some(Logo { pixeles: logo_px, ancho: 40, alto: 20 }), 0));
    let mut p = Pantalla_::nueva();
    a.dibujar(&p.s(), 0);
    assert!(p.px.iter().any(|&c| c == 0x2060C0), "logo en la pantalla de inicio");
    a.evento(&Evento::MouseClick(Point2D::new(1, 1)));
    a.editor.insertar(PROGRAMA.as_bytes());
    for paso in [0, 1, 2, 3] {
        match paso {
            1 => a.ejecutar(id::ABRIR),
            2 => a.mensaje("Prueba", "Un texto largo que tiene que partirse en varias líneas para entrar en el cuadro de aviso sin salirse.", true),
            3 => a.ejecutar(id::TEMA),
            _ => {}
        }
        a.dibujar(&p.s(), 0);
        if paso >= 1 {
            tecla(&mut a, codigo::ESC);
        }
    }
}

#[test]
fn herramientas_se_editan_guardan_y_recuperan() {
    let t = Tmp::nueva("herr");
    let ruta = t.ruta("herramientas.conf");
    let mut c = Config::default();
    c.ruta_herramientas = TextoFijo::de(&ruta);
    let mut a = app(c);
    a.cargar_herramientas(None); // no hay archivo: la de fábrica
    assert_eq!(a.biblioteca.ficha_activa().unwrap().numero_t, 1);
    a.ejecutar(id::HERRAMIENTAS);
    assert!(matches!(a.modal, Modal::Herramientas));
    // Elegir la T3 en la lista, usarla y cambiarle el avance a 650.
    let v = &mut a.ventana_herramientas;
    v.procesar(&Evento::TeclaPresionada(codigo::ABAJO), Rect::new(0, 0, 0, 0));
    v.procesar(&Evento::TeclaPresionada(codigo::ABAJO), Rect::new(0, 0, 0, 0));
    v.biblioteca.activa = Some(3);
    let mut f = *v.biblioteca.buscar(3).unwrap();
    f.corte.avance = Q64::de_entero(650);
    v.biblioteca.reemplazar(3, f).unwrap();
    con_ctrl(&mut a, 31, false); // Ctrl+S dentro de la ventana = Guardar
    assert!(matches!(a.modal, Modal::Ninguno), "{:?}", a.texto_modal());
    let guardado = std::fs::read_to_string(&ruta).unwrap();
    assert!(guardado.contains("activa = 3") && guardado.contains("avance = 650"), "{guardado}");
    // Otra sesión: se recupera todo del archivo.
    let mut c2 = Config::default();
    c2.ruta_herramientas = TextoFijo::de(&ruta);
    let mut b = app(c2);
    b.cargar_herramientas(Some(guardado.as_bytes()));
    let activa = b.biblioteca.ficha_activa().unwrap();
    assert_eq!((activa.numero_t, activa.corte.avance), (3, Q64::de_entero(650)));
    // Cancelar no toca la biblioteca.
    b.ejecutar(id::HERRAMIENTAS);
    b.ventana_herramientas.biblioteca.activa = Some(1);
    tecla(&mut b, codigo::ESC);
    assert_eq!(b.biblioteca.activa, Some(3));
}

#[test]
fn importar_dxf_usa_la_herramienta_activa() {
    let t = Tmp::nueva("dxf-herr");
    let ruta = t.ruta("p.dxf");
    std::fs::write(&ruta, "  0\nSECTION\n  2\nENTITIES\n  0\nLWPOLYLINE\n 70\n1\n 10\n0\n 20\n0\n 10\n50\n 20\n0\n 10\n50\n 20\n30\n 10\n0\n 20\n30\n  0\nENDSEC\n  0\nEOF\n").unwrap();
    let mut a = app(Config::default());
    a.cargar_herramientas(None);
    a.biblioteca.activa = Some(2); // Fresa plana 3, 18000 rpm, 600 mm/min
    assert!(a.importar_dxf(ruta.as_bytes()));
    assert!(a.generar_programa());
    let g = core::str::from_utf8(a.editor.texto()).unwrap();
    assert!(g.contains("(T2 Fresa plana 3)\nT2 M6\nM3 S18000\n"), "{g}");
    assert!(g.contains("F600"), "{g}");
    assert_eq!(a.vista.resumen().unwrap().caja_corte.max.x, Q64::de_fraccion(515, 10), "radio 1,5");
    assert!(a.texto_modal().unwrap().contains("1 cambio de herramienta"), "{:?}", a.texto_modal());
    // Archivo de herramientas roto: aviso y la de fábrica.
    a.cargar_herramientas(Some(b"[T1]\nnombre = A\nraro = 1\n"));
    assert!(a.texto_modal().unwrap().contains("línea 3"));
    assert_eq!(a.biblioteca.len(), 10, "las cinco de fresar y las cinco de torno");
}

#[test]
fn proceso_por_capas_se_genera_y_se_recuerda() {
    let t = Tmp::nueva("proceso");
    let ruta = t.ruta("tapa.DXF");
    std::fs::write(
        &ruta,
        "  0\nSECTION\n  2\nENTITIES\n\
         0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n120\n 20\n0\n 10\n120\n 20\n80\n 10\n0\n 20\n80\n\
         0\nCIRCLE\n  8\nAGUJEROS\n 10\n20\n 20\n20\n 40\n3\n\
         0\nCIRCLE\n  8\nAGUJEROS\n 10\n100\n 20\n20\n 40\n3\n\
         0\nLINE\n  8\nGRABADO\n 10\n40\n 20\n40\n 11\n80\n 21\n40\n\
         0\nENDSEC\n  0\nEOF\n",
    )
    .unwrap();
    let mut a = app(Config::default());
    a.cargar_herramientas(None);
    assert!(a.importar_dxf(ruta.as_bytes()));
    // Propuesta: perforado (broca T4), grabado (T5), contorno exterior (T1).
    let ops: Vec<(u32, String)> = a.ventana_proceso.proceso.operaciones.iter().map(|o| (o.herramienta, String::from(o.capa.como_str()))).collect();
    assert_eq!(ops, [(4, "AGUJEROS".into()), (5, "GRABADO".into()), (1, "CORTE".into())]);
    // Desactivar el grabado desde la ventana y generar.
    a.ventana_proceso.proceso.operacion_mut(1).unwrap().activa = false;
    tecla(&mut a, 67); // F9
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("T4 M6") && g.contains("T1 M6") && !g.contains("T5 M6"), "{g}");
    assert!(g.contains("G0 X20 Y20") && g.contains("G0 X100 Y20"), "perfora los centros:\n{g}");
    assert!(a.texto_modal().unwrap().contains("2 operaciones"), "{:?}", a.texto_modal());
    let guardado = std::fs::read_to_string(t.ruta("tapa.proceso")).unwrap();
    assert!(guardado.contains("capa = GRABADO") && guardado.contains("activa = no"), "{guardado}");
    assert!(a.vista.material.is_some(), "el bloque de material se ve en la vista");
    // Reimportar: se recupera el proceso guardado (el grabado sigue desactivado).
    tecla(&mut a, codigo::ENTER);
    a.editor.marcar_guardado();
    assert!(a.importar_dxf(ruta.as_bytes()));
    assert!(!a.ventana_proceso.proceso.operacion(1).unwrap().activa);
    // Cancelar la ventana no cambia el proceso de la app; Ctrl+P la vuelve a abrir.
    tecla(&mut a, codigo::ESC);
    con_ctrl(&mut a, 25, false); // Ctrl+P
    assert!(matches!(a.modal, Modal::Proceso));
}

#[test]
fn proceso_sin_dibujo_avisa() {
    let mut a = app(Config::default());
    a.ejecutar(id::PROCESO);
    assert!(a.texto_modal().unwrap().contains("importá un dibujo"));
    tecla(&mut a, codigo::ENTER);
    assert!(!a.generar_programa());
}


#[test]
fn abrir_fallido_no_toca_el_programa_ni_su_archivo() {
    let t = Tmp::nueva("abrir-fallido");
    let a_ruta = t.ruta("a.nc");
    std::fs::write(&a_ruta, "G0 X1\nG1 X2 F100\n").unwrap();
    let mut a = app(Config::default());
    assert!(a.abrir_archivo(a_ruta.as_bytes()));
    // No existe: aviso, y el editor y el archivo actual siguen igual.
    assert!(!a.abrir_archivo(t.ruta("no_existe.nc").as_bytes()));
    assert!(a.texto_modal().unwrap().contains("no existe"));
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.editor.texto(), b"G0 X1\nG1 X2 F100\n");
    assert_eq!(a.archivo(), Some(a_ruta.as_bytes()));
    // Más grande que el editor (4 MB en los tests): tampoco toca nada.
    let grande = t.ruta("grande.nc");
    std::fs::write(&grande, vec![b'G'; 5 << 20]).unwrap();
    assert!(!a.abrir_archivo(grande.as_bytes()));
    assert!(a.texto_modal().unwrap().contains("más grande"), "{:?}", a.texto_modal());
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.editor.texto(), b"G0 X1\nG1 X2 F100\n");
    // Guardar escribe el programa de siempre, no uno vacío.
    assert!(a.guardar());
    assert_eq!(std::fs::read(&a_ruta).unwrap(), b"G0 X1\nG1 X2 F100\n");
}

const DXF_RECTANGULO: &str = "  0\nSECTION\n  2\nENTITIES\n  0\nLWPOLYLINE\n 70\n1\n 10\n0\n 20\n0\n 10\n50\n 20\n0\n 10\n50\n 20\n30\n 10\n0\n 20\n30\n  0\nENDSEC\n  0\nEOF\n";

#[test]
fn generar_pregunta_antes_de_pisar_cambios() {
    let t = Tmp::nueva("generar-cambios");
    let prog = t.ruta("mio.nc");
    std::fs::write(&prog, "G0 X1\n").unwrap();
    let dxf = t.ruta("p.dxf");
    std::fs::write(&dxf, DXF_RECTANGULO).unwrap();
    let mut a = app(Config::default());
    assert!(a.abrir_archivo(prog.as_bytes()));
    a.editor.insertar(b"G1 X9\n");
    // Importar no pregunta (no toca el editor) y abre la ventana de proceso.
    assert!(a.importar_dxf(dxf.as_bytes()));
    assert!(matches!(a.modal, Modal::Proceso));
    tecla(&mut a, 67); // F9 en la ventana: hay cambios sin guardar → pregunta.
    assert!(a.texto_modal().unwrap().contains("cambios sin guardar"), "{:?}", a.texto_modal());
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.editor.texto(), b"G1 X9\nG0 X1\n", "Cancelar no toca el programa");
    assert_eq!(a.archivo(), Some(prog.as_bytes()));
    // Generar desde la pantalla principal también pregunta; Descartar genera.
    a.ejecutar(id::GENERAR);
    assert!(a.texto_modal().unwrap().contains("cambios sin guardar"));
    tecla(&mut a, codigo::ENTER);
    assert!(a.editor.texto().starts_with(b"%\n(generado por RustGraph CAM)"));
    assert!(a.texto_modal().unwrap().contains(" líneas."));
    tecla(&mut a, codigo::ENTER);
    // Regenerar sobre el G-code recién generado (sin tocar) no pregunta.
    a.ejecutar(id::GENERAR);
    assert!(a.texto_modal().unwrap().contains(" líneas."), "{:?}", a.texto_modal());
    tecla(&mut a, codigo::ENTER);
    // Pero si se editó a mano, sí.
    a.editor.insertar(b"(a mano)\n");
    a.ejecutar(id::GENERAR);
    assert!(a.texto_modal().unwrap().contains("cambios sin guardar"));
    tecla(&mut a, codigo::ESC);
    assert!(a.editor.texto().starts_with(b"(a mano)\n"));
}

#[test]
fn generar_con_error_no_toca_el_editor() {
    let t = Tmp::nueva("generar-error");
    let prog = t.ruta("mio.nc");
    std::fs::write(&prog, "G0 X1\n").unwrap();
    let dxf = t.ruta("p.dxf");
    std::fs::write(&dxf, DXF_RECTANGULO).unwrap();
    let mut a = app(Config::default());
    assert!(a.abrir_archivo(prog.as_bytes()));
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    a.proceso.material.largo = Q64::CERO; // material inválido
    assert!(!a.generar_programa());
    assert!(a.texto_modal().unwrap().contains("."), "{:?}", a.texto_modal());
    assert_eq!(a.editor.texto(), b"G0 X1\n");
    assert_eq!(a.archivo(), Some(prog.as_bytes()));
    assert!(!a.editor.modificado());
}

// ── Diseño de piezas ─────────────────────────────────────────────────

use croquis::{Estado, Forma, Tipo};

/// Mueve, aprieta y suelta el ratón sobre el punto (mm) del diseño.
fn clic_mm(a: &mut App, x: i64, y: i64) {
    let p = a.diseno.punto_en_pantalla(Punto2::de_enteros(x, y));
    a.evento(&Evento::MouseMove(p));
    a.evento(&Evento::MouseClick(p));
    a.evento(&Evento::MouseSuelto(p));
}

fn mover_mm(a: &mut App, x: i64, y: i64) {
    let p = a.diseno.punto_en_pantalla(Punto2::de_enteros(x, y));
    a.evento(&Evento::MouseMove(p));
}

/// Escribe con el teclado (letras minúsculas, dígitos, espacio, punto, coma).
fn escribir(a: &mut App, t: &str) {
    for ch in t.chars() {
        let k = match ch {
            '1'..='9' => ch as u32 - '1' as u32 + 2,
            '0' => 11,
            ' ' => codigo::ESPACIO,
            '.' => 52,
            ',' => 51,
            'a'..='z' => {
                let filas = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
                let bases = [16, 30, 44];
                let (f, i) = filas.iter().enumerate().find_map(|(f, fila)| fila.find(ch).map(|i| (f, i))).unwrap();
                bases[f] + i as u32
            }
            _ => panic!("tecla sin mapa: {ch}"),
        };
        tecla(a, k);
    }
}

/// Lo dibujado del sketch: sin lo de construcción (las aristas de la cara, por ejemplo).
fn dibujadas(c: &croquis::Croquis) -> usize {
    c.vivos_entidades().filter(|&e| !c.entidades[e as usize].construccion).count()
}

fn cerca(a: Q64, b: i64) -> bool {
    (a - Q64::de_entero(b)).abs() < Q64::de_fraccion(1, 1000)
}

fn lineas(a: &App) -> usize {
    let c = &a.diseno.croquis;
    c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. })).count()
}

fn cotas(a: &App) -> Vec<Tipo> {
    let c = &a.diseno.croquis;
    c.vivas_restricciones().map(|r| c.restricciones[r as usize].tipo).filter(|t| t.es_cota()).collect()
}

#[test]
fn rectangulo_desde_el_origen_con_medidas_queda_definido() {
    let mut a = app_diseno();
    mover_mm(&mut a, 20, 20);
    escribir(&mut a, "r");
    assert_eq!(a.diseno.herramienta, crate::diseno::Herramienta::Rectangulo);
    clic_mm(&mut a, 0, 0); // engancha el origen (anclado)
    mover_mm(&mut a, 50, 30); // hacia arriba a la derecha
    escribir(&mut a, "120 60");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(lineas(&a), 4);
    let c = &a.diseno.croquis;
    assert_eq!(c.estado, Estado::Definido, "libres: {} aviso: {}", c.grados_libres, a.diseno.aviso());
    let caja = c.caja().unwrap();
    assert!(cerca(caja.0.x, 0) && cerca(caja.0.y, 0) && cerca(caja.1.x, 120) && cerca(caja.1.y, 60), "{caja:?}");
    assert_eq!(cotas(&a).len(), 2);
    assert!(a.diseno.modificado);
    // Deshacer y rehacer.
    con_ctrl(&mut a, 44, false); // Ctrl+Z
    assert_eq!(lineas(&a), 0);
    con_ctrl(&mut a, 21, false); // Ctrl+Y
    assert_eq!(lineas(&a), 4);
    assert_eq!(a.diseno.croquis.estado, Estado::Definido);
}

#[test]
fn lineas_encadenadas_infieren_horizontal_y_vertical() {
    let mut a = app_diseno();
    mover_mm(&mut a, 10, 10);
    escribir(&mut a, "l");
    clic_mm(&mut a, 10, 10);
    clic_mm(&mut a, 60, 11); // casi horizontal: se endereza
    mover_mm(&mut a, 61, 40);
    escribir(&mut a, "25"); // vertical de 25 mm escrita
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC); // termina la cadena
    assert_eq!(lineas(&a), 2);
    let c = &a.diseno.croquis;
    let tipos: Vec<Tipo> = c.vivas_restricciones().map(|r| c.restricciones[r as usize].tipo).collect();
    assert!(tipos.iter().any(|t| matches!(t, Tipo::Horizontal { .. })), "{tipos:?}");
    assert!(tipos.iter().any(|t| matches!(t, Tipo::Vertical { .. })), "{tipos:?}");
    assert!(tipos.iter().any(|t| matches!(t, Tipo::Distancia { v, .. } if *v == Q64::de_entero(25))), "{tipos:?}");
    // Las dos líneas comparten el punto de la esquina.
    let ls: Vec<(u16, u16)> = c.vivos_entidades().filter_map(|e| c.extremos(e)).collect();
    assert_eq!(ls[0].1, ls[1].0);
    let fin = c.p(ls[1].1);
    assert!(cerca(fin.y - c.p(ls[0].1).y, 25) && fin.x == c.p(ls[0].1).x, "{fin:?}");
}

#[test]
fn circulo_con_diametro_y_cota_editable() {
    let mut a = app_diseno();
    mover_mm(&mut a, 40, 40);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 40);
    mover_mm(&mut a, 50, 40);
    escribir(&mut a, "12,5");
    tecla(&mut a, codigo::ENTER);
    let k = a.diseno.croquis.vivos_entidades().next().unwrap();
    assert!(cerca(a.diseno.croquis.radio(k) * Q64::de_entero(2) - Q64::de_fraccion(1, 2), 12));
    // Elegir la cota (con la herramienta Elegir), Enter y nuevo valor.
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let r = a.diseno.croquis.vivas_restricciones().find(|&r| a.diseno.croquis.restricciones[r as usize].tipo.es_cota()).unwrap();
    a.diseno.elegir_varios(&[crate::diseno::Sel::Restriccion(r)]);
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.escribiendo());
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "30");
    tecla(&mut a, codigo::ENTER);
    assert!(cerca(a.diseno.croquis.radio(k), 15), "{:?}", a.diseno.croquis.radio(k));
}

#[test]
fn dentro_de_la_vista_el_puntero_es_la_cruz_y_en_lo_demas_la_flecha() {
    let mut a = app_diseno();
    mover_mm(&mut a, 40, 40);
    assert!(a.puntero_en_cruz(), "sobre el dibujo: la cruz");
    // Sobre el panel de la izquierda: la flecha.
    let r = a.diseno.rect_cuerpo_panel();
    a.evento(&Evento::MouseMove(Point2D::new(r.x + 20, r.y + 20)));
    assert!(!a.puntero_en_cruz(), "sobre el panel: la flecha");
    // En 3D, dentro de la vista, también la cruz.
    a.evento(&Evento::MouseMove(a.diseno.punto_en_pantalla(Punto2::de_enteros(40, 40))));
    a.diseno.fijar_3d(true);
    assert!(a.puntero_en_cruz(), "en 3D: la cruz");
    a.diseno.fijar_3d(false);
    // Sobre un panel flotante puesto encima del dibujo: la flecha.
    let p = a.diseno.punto_en_pantalla(Punto2::de_enteros(40, 40));
    a.paneles.fijar_lugar(crate::paneles::IdPanel::Vista, crate::paneles::Lugar::Flotante(Point2D::new(p.x - 10, p.y - 10)));
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0); // los paneles se ubican al dibujar
    a.evento(&Evento::MouseMove(p));
    assert!(!a.puntero_en_cruz(), "sobre el panel flotante: la flecha");
}

#[test]
fn la_medida_se_escribe_en_la_figura_y_no_en_el_panel() {
    let mut a = app_diseno();
    mover_mm(&mut a, 40, 40);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 40);
    mover_mm(&mut a, 47, 40);
    // Antes de escribir: ningún campo, la medida va en su recuadro junto al cursor.
    assert_eq!(a.diseno.campo_de_medida(), (None, false));
    escribir(&mut a, "25");
    // El campo está junto al cursor, arriba a la derecha, y el panel no tiene otro.
    let cursor = a.diseno.punto_en_pantalla(Punto2::de_enteros(47, 40));
    let (r, en_panel) = a.diseno.campo_de_medida();
    let r = r.expect("el campo va en la figura");
    assert!(!en_panel, "el panel no muestra el campo");
    assert!(r.x > cursor.x && r.x - cursor.x < 30 && r.bottom() as i32 <= cursor.y, "{r:?} {cursor:?}");
    // La vista previa sigue lo escrito.
    assert_eq!(a.diseno.medida_escrita(), Some(([Q64::de_entero(25), Q64::CERO], 1)));
    tecla(&mut a, codigo::ENTER);
    let k = a.diseno.croquis.vivos_entidades().next().unwrap();
    assert!(cerca(a.diseno.croquis.radio(k) * Q64::de_entero(2), 25));
    assert_eq!(a.diseno.campo_de_medida(), (None, false), "con Enter el campo se va");
}

#[test]
fn el_rectangulo_pasa_del_ancho_al_alto_con_tab() {
    let mut a = app_diseno();
    mover_mm(&mut a, 10, 10);
    escribir(&mut a, "r");
    clic_mm(&mut a, 10, 10);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "40");
    tecla(&mut a, codigo::TAB);
    tecla(&mut a, codigo::TAB); // un segundo Tab no agrega otro espacio
    escribir(&mut a, "20");
    assert_eq!(a.diseno.medida_escrita(), Some(([Q64::de_entero(40), Q64::de_entero(20)], 2)));
    tecla(&mut a, codigo::ENTER);
    assert_eq!(lineas(&a), 4);
    let c = &a.diseno.croquis;
    let (mut lo, mut hi) = (Punto2::new(Q64::de_entero(1000), Q64::de_entero(1000)), Punto2::new(-Q64::de_entero(1000), -Q64::de_entero(1000)));
    for e in c.vivos_entidades() {
        if let Some((p, q)) = c.extremos(e) {
            for v in [c.p(p), c.p(q)] {
                lo = Punto2::new(lo.x.min(v.x), lo.y.min(v.y));
                hi = Punto2::new(hi.x.max(v.x), hi.y.max(v.y));
            }
        }
    }
    assert!(cerca(hi.x - lo.x, 40) && cerca(hi.y - lo.y, 20), "{lo:?} {hi:?}");
}

#[test]
fn restricciones_sobre_la_seleccion_y_conflictos() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 10, 10);
    clic_mm(&mut a, 50, 20);
    tecla(&mut a, codigo::ESC);
    clic_mm(&mut a, 10, 40);
    clic_mm(&mut a, 45, 60);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC); // vuelve a Elegir
    let es: Vec<u16> = a.diseno.croquis.vivos_entidades().collect();
    use crate::diseno::{Accion, Sel};
    // Nada elegido: avisa qué hace falta.
    a.diseno.accion(Accion::Paralelo);
    assert_eq!(a.diseno.aviso(), "Elegí dos líneas.");
    a.diseno.elegir_varios(&[Sel::Entidad(es[0]), Sel::Entidad(es[1])]);
    a.diseno.accion(Accion::Paralelo);
    fn d(a: &App, e: u16) -> Punto2 {
        let c = &a.diseno.croquis;
        c.extremos(e).map(|(x, y)| c.p(y) - c.p(x)).unwrap()
    }
    assert!(d(&a, es[0]).normalizar().cruz(&d(&a, es[1])).abs() < Q64::de_fraccion(1, 10_000));
    // Horizontal en la primera (con la tecla H) y perpendicular: choca → se deshace.
    a.diseno.elegir_varios(&[Sel::Entidad(es[0])]);
    escribir(&mut a, "h");
    let n = a.diseno.croquis.vivas_restricciones().count();
    a.diseno.elegir_varios(&[Sel::Entidad(es[0]), Sel::Entidad(es[1])]);
    a.diseno.accion(Accion::Perpendicular);
    assert!(a.diseno.aviso().contains("choca"), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.croquis.vivas_restricciones().count(), n, "no quedó agregada");
    assert_ne!(a.diseno.croquis.estado, Estado::Conflicto);
    // Igual largo y borrar.
    a.diseno.accion(Accion::Igual);
    assert!((d(&a, es[0]).longitud() - d(&a, es[1]).longitud()).abs() < Q64::de_fraccion(1, 10_000));
    a.diseno.elegir_varios(&[Sel::Entidad(es[1])]);
    tecla(&mut a, codigo::SUPRIMIR);
    assert_eq!(lineas(&a), 1);
}

#[test]
fn arrastrar_un_punto_respeta_las_restricciones() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    clic_mm(&mut a, 40, 20);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // Arrastrar la esquina opuesta: sigue siendo un rectángulo anclado en el origen.
    let desde = a.diseno.punto_en_pantalla(Punto2::de_enteros(40, 20));
    let hasta = a.diseno.punto_en_pantalla(Punto2::de_enteros(70, 35));
    a.evento(&Evento::MouseMove(desde));
    a.evento(&Evento::MouseClick(desde));
    a.evento(&Evento::MouseMove(Point2D::new((desde.x + hasta.x) / 2, (desde.y + hasta.y) / 2)));
    a.evento(&Evento::MouseMove(hasta));
    a.evento(&Evento::MouseSuelto(hasta));
    let (lo, hi) = a.diseno.croquis.caja().unwrap();
    assert!(cerca(lo.x, 0) && cerca(lo.y, 0) && cerca(hi.x, 70) && cerca(hi.y, 35), "{lo:?} {hi:?}");
    assert_eq!(lineas(&a), 4);
    // Deshacer vuelve al tamaño anterior.
    con_ctrl(&mut a, 44, false);
    let (_, hi) = a.diseno.croquis.caja().unwrap();
    assert!(cerca(hi.x, 40) && cerca(hi.y, 20), "{hi:?}");
}

#[test]
fn guardar_abrir_exportar_y_mecanizar_el_diseno() {
    let t = Tmp::nueva("diseno");
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    // Placa de 100×50 con dos agujeros (capa AGUJEROS).
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 50");
    tecla(&mut a, codigo::ENTER);
    a.diseno.accion(crate::diseno::Accion::CapaSiguiente);
    escribir(&mut a, "p");
    clic_mm(&mut a, 20, 25);
    clic_mm(&mut a, 80, 25);
    tecla(&mut a, codigo::ESC);
    // Guardar: pide nombre la primera vez.
    a.ejecutar(id::GUARDAR);
    assert!(a.hay_dialogo());
    a.dialogo.abrir_en(t.0.as_bytes()).unwrap();
    a.dialogo.fijar_nombre("placa");
    tecla(&mut a, codigo::ENTER);
    let ruta = t.ruta("placa.croquis");
    let texto = std::fs::read_to_string(&ruta).unwrap();
    assert!(texto.starts_with("croquis 1\n") && texto.contains("capa 1 AGUJEROS") && texto.contains("restriccion distanciah"), "{texto}");
    assert!(!a.diseno.modificado);
    assert_eq!(a.archivo_diseno(), Some(ruta.as_bytes()));
    // Exportar a DXF.
    a.ejecutar(id::EXPORTAR_DXF);
    a.dialogo.abrir_en(t.0.as_bytes()).unwrap();
    tecla(&mut a, codigo::ENTER); // nombre sugerido: placa.dxf
    let dxf = std::fs::read_to_string(t.ruta("placa.dxf")).unwrap();
    assert_eq!(dxf.matches("\nLINE\n").count(), 4);
    assert_eq!(dxf.matches("\nPOINT\n").count(), 2);
    tecla(&mut a, codigo::ENTER); // cierra el aviso
    // Nuevo y volver a abrir.
    a.ejecutar(id::NUEVO);
    assert_eq!(lineas(&a), 0);
    assert!(a.abrir_diseno(ruta.as_bytes()));
    assert_eq!(lineas(&a), 4);
    let c = &a.diseno.croquis;
    assert_eq!((c.estado, c.grados_libres), (Estado::Subdefinido, 4), "la placa está definida; los agujeros, sueltos");
    // Mecanizar: la ventana de proceso propone perforar los agujeros y cortar el contorno.
    con_ctrl(&mut a, 50, false); // Ctrl+M
    assert!(matches!(a.modal, Modal::Proceso), "{:?}", a.texto_modal());
    let ops: Vec<String> = a.ventana_proceso.proceso.operaciones.iter().map(|o| String::from(o.capa.como_str())).collect();
    assert_eq!(ops, ["AGUJEROS", "CONTORNO"]);
    tecla(&mut a, 67); // F9
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("G0 X20 Y25") && g.contains("G0 X80 Y25"), "{g}");
    assert_eq!(a.modo(), Modo::Programa, "muestra el programa generado");
    assert!(std::fs::read_to_string(t.ruta("placa.proceso")).unwrap().contains("capa = AGUJEROS"));
    // Importar el DXF exportado como diseño editable.
    tecla(&mut a, codigo::ENTER);
    a.diseno.modificado = false;
    assert!(a.abrir_diseno(t.ruta("placa.dxf").as_bytes()));
    assert_eq!(a.modo(), Modo::Diseno);
    assert_eq!(lineas(&a), 4);
    assert_eq!(a.diseno.croquis.estado, Estado::Subdefinido, "sin restricciones: todo libre");
}

#[test]
fn salir_con_el_diseno_sin_guardar_pregunta() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "c");
    clic_mm(&mut a, 10, 10);
    clic_mm(&mut a, 15, 10);
    a.ejecutar(id::SALIR);
    assert!(a.texto_modal().unwrap().contains("diseño"));
    assert!(!a.quiere_salir());
    tecla(&mut a, codigo::ESC);
    // Mecanizar un diseño vacío avisa.
    a.ejecutar(id::NUEVO);
    tecla(&mut a, codigo::ENTER); // descartar
    assert_eq!(a.diseno.croquis.vivos_entidades().count(), 0);
    a.ejecutar(id::MECANIZAR);
    assert!(a.texto_modal().unwrap().contains("vacío"));
}

#[test]
fn empalmar_las_esquinas_de_un_rectangulo() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // Elegir las cuatro esquinas.
    let c = &a.diseno.croquis;
    let esquinas: Vec<crate::diseno::Sel> = c.vivos_entidades().filter_map(|e| c.extremos(e)).map(|(p, _)| crate::diseno::Sel::Punto(p)).collect();
    assert_eq!(esquinas.len(), 4);
    a.diseno.elegir_varios(&esquinas);
    escribir(&mut a, "g");
    assert!(a.diseno.escribiendo(), "pide el radio");
    for _ in 0..6 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "8");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    let arcos: Vec<u16> = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Arco { .. })).collect();
    assert_eq!(arcos.len(), 4, "aviso: {}", a.diseno.aviso());
    assert!(arcos.iter().all(|&e| cerca(c.radio(e), 8)));
    assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
    let (lo, hi) = c.caja().unwrap();
    assert!(cerca(lo.x, 0) && cerca(hi.x, 100) && cerca(hi.y, 60), "{lo:?} {hi:?}");
    // Un radio que no entra: avisa y no cambia nada.
    con_ctrl(&mut a, 44, false); // deshacer los empalmes
    assert_eq!(a.diseno.croquis.vivos_entidades().count(), 4);
    let c = &a.diseno.croquis;
    let p = c.vivos_entidades().filter_map(|e| c.extremos(e)).map(|(p, _)| p).nth(1).unwrap();
    a.diseno.elegir_varios(&[crate::diseno::Sel::Punto(p)]);
    assert!(!a.diseno.empalmar(Q64::de_entero(70)));
    assert!(a.diseno.aviso().contains("radio"), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.croquis.vivos_entidades().count(), 4);
}

#[test]
fn recortar_con_el_raton() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 20);
    clic_mm(&mut a, 80, 20);
    tecla(&mut a, codigo::ESC);
    clic_mm(&mut a, 40, 0);
    clic_mm(&mut a, 40, 50);
    tecla(&mut a, codigo::ESC);
    escribir(&mut a, "k");
    assert_eq!(a.diseno.herramienta, crate::diseno::Herramienta::Recortar);
    clic_mm(&mut a, 40, 40); // brazo de arriba de la vertical
    let c = &a.diseno.croquis;
    let (lo, hi) = c.caja().unwrap();
    assert!(cerca(hi.y, 20) && cerca(lo.y, 0), "la vertical termina en la horizontal: {lo:?} {hi:?}");
    // El brazo izquierdo de la horizontal.
    clic_mm(&mut a, 10, 20);
    let c = &a.diseno.croquis;
    let (lo, _) = c.caja().unwrap();
    assert!(cerca(lo.x, 40), "{lo:?}");
    assert_eq!(lineas(&a), 2);
    // Deshacer devuelve el brazo.
    con_ctrl(&mut a, 44, false);
    assert!(cerca(a.diseno.croquis.caja().unwrap().0.x, 0));
}

#[test]
fn texto_para_grabar_de_punta_a_punta() {
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    // Una placa para que haya contorno.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "120 50");
    tecla(&mut a, codigo::ENTER);
    // Texto: pasa solo a la capa GRABADO.
    escribir(&mut a, "q");
    clic_mm(&mut a, 10, 20);
    assert!(a.diseno.escribiendo());
    escribir(&mut a, "hola mundo");
    tecla(&mut a, codigo::TAB);
    for _ in 0..4 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "8");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.diseno.escribiendo(), "aviso: {}", a.diseno.aviso());
    let c = &a.diseno.croquis;
    let t = c.vivos_entidades().find(|&e| c.texto(e).is_some()).expect("hay un texto");
    assert_eq!(c.texto(t).unwrap().como_str(), "hola mundo");
    assert_eq!(c.texto(t).unwrap().altura, Q64::de_entero(8));
    assert_eq!(c.capa(c.entidades[t as usize].capa), "GRABADO");
    // Elegirlo y Enter: se edita.
    tecla(&mut a, codigo::ESC);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(t)]);
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.escribiendo());
    for _ in 0..12 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "pieza");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.texto(t).unwrap().como_str(), "pieza");
    // Mecanizar: el proceso propone grabar la capa GRABADO.
    a.ejecutar(id::MECANIZAR);
    assert!(matches!(a.modal, Modal::Proceso), "{:?}", a.texto_modal());
    let ops: Vec<(String, cam_biblioteca::proceso::TipoOperacion)> = a.ventana_proceso.proceso.operaciones.iter().map(|o| (String::from(o.capa.como_str()), o.tipo)).collect();
    assert!(ops.iter().any(|(capa, tipo)| capa == "GRABADO" && *tipo == cam_biblioteca::proceso::TipoOperacion::Grabado), "{ops:?}");
    tecla(&mut a, 67); // F9
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.lines().count() > 100, "las letras generan recorrido:\n{g}");
    assert!(a.vista.error().is_none());
}

#[test]
fn chaflan_desde_el_panel() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "60 40");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // Sin esquina elegida, avisa.
    escribir(&mut a, "j");
    assert!(a.diseno.aviso().contains("esquinas"), "{}", a.diseno.aviso());
    // Las dos líneas de la esquina de arriba a la derecha.
    let c = &a.diseno.croquis;
    let lados: Vec<crate::diseno::Sel> = c
        .vivos_entidades()
        .filter(|&e| c.extremos(e).is_some_and(|(x, y)| c.p(x).x.max(c.p(y).x) == Q64::de_entero(60) && c.p(x).y.max(c.p(y).y) == Q64::de_entero(40)))
        .map(crate::diseno::Sel::Entidad)
        .collect();
    assert_eq!(lados.len(), 2);
    a.diseno.elegir_varios(&lados);
    escribir(&mut a, "j");
    assert!(a.diseno.escribiendo());
    for _ in 0..6 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "6");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    assert_eq!(lineas(&a), 5, "aviso: {}", a.diseno.aviso());
    assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
    assert!(c.vivos_entidades().any(|e| c.extremos(e).is_some_and(|(x, y)| {
        let (p, q) = (c.p(x), c.p(y));
        (p.distancia(&Punto2::de_enteros(54, 40)) < Q64::de_fraccion(1, 1000) && q.distancia(&Punto2::de_enteros(60, 34)) < Q64::de_fraccion(1, 1000))
            || (q.distancia(&Punto2::de_enteros(54, 40)) < Q64::de_fraccion(1, 1000) && p.distancia(&Punto2::de_enteros(60, 34)) < Q64::de_fraccion(1, 1000))
    })));
}

#[test]
fn equidistancia_de_un_contorno() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "60 40");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    con_ctrl(&mut a, 30, false); // Ctrl+A: todo
    escribir(&mut a, "u");
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    for _ in 0..6 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "4");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(lineas(&a), 8, "aviso: {}", a.diseno.aviso());
    let c = &a.diseno.croquis;
    assert_eq!(c.estado, Estado::Definido, "libres: {}", c.grados_libres);
    let (lo, hi) = c.caja().unwrap();
    assert!(cerca(lo.x, -4) && cerca(lo.y, -4) && cerca(hi.x, 64) && cerca(hi.y, 44), "{lo:?} {hi:?}");
}

#[test]
fn extrusion_vista_3d_y_mecanizado() {
    use cam_biblioteca::proceso::{Profundidad, TipoOperacion};
    let t = Tmp::nueva("extrusion");
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    // Placa 100×60, agujero Ø20 y rebaje cuadrado de 20×20.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    escribir(&mut a, "c");
    clic_mm(&mut a, 30, 30);
    mover_mm(&mut a, 40, 30);
    escribir(&mut a, "20");
    tecla(&mut a, codigo::ENTER);
    escribir(&mut a, "r");
    clic_mm(&mut a, 60, 20);
    mover_mm(&mut a, 70, 30);
    escribir(&mut a, "20 20");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let lado_placa = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, y)| c.p(x).y == Q64::CERO && c.p(y).y == Q64::CERO && c.p(y).x == Q64::de_entero(100))).unwrap();
    let circulo = c.vivos_entidades().find(|&e| matches!(c.forma(e), Forma::Circulo { .. })).unwrap();
    let lado_rebaje = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, _)| c.p(x) == Punto2::de_enteros(60, 20))).unwrap();
    use crate::diseno::Sel;
    // Sin elegir nada: avisa.
    escribir(&mut a, "b");
    assert!(a.diseno.aviso().contains("contorno"), "{}", a.diseno.aviso());
    // Placa: saliente de 18 hacia arriba (el valor propuesto).
    a.diseno.elegir_varios(&[Sel::Entidad(lado_placa)]);
    escribir(&mut a, "b");
    assert!(a.diseno.escribiendo());
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.vista_3d(), "muestra la pieza en 3D");
    assert_eq!(a.diseno.croquis.alturas_pieza(), Some((Q64::CERO, Q64::de_entero(18))));
    // Dibujar algo vuelve al croquis; Bloque 3D alterna.
    a.ejecutar(id::VISTA_3D);
    assert!(!a.diseno.vista_3d());
    // Agujero: corte, propone pasante (18).
    a.diseno.elegir_varios(&[Sel::Entidad(circulo)]);
    escribir(&mut a, "n");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC); // vuelve al croquis
    // Rebaje de 5.
    a.diseno.elegir_varios(&[Sel::Entidad(lado_rebaje)]);
    escribir(&mut a, "n");
    for _ in 0..6 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "5");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    assert_eq!(c.rango_extrusion(c.extrusion_de(lado_rebaje).unwrap()), (Q64::de_entero(13), Q64::de_entero(18)));
    // Se dibuja en 3D sin problemas.
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    // Se guarda y se vuelve a leer con las extrusiones.
    a.ejecutar(id::GUARDAR);
    a.dialogo.abrir_en(t.0.as_bytes()).unwrap();
    a.dialogo.fijar_nombre("caja");
    tecla(&mut a, codigo::ENTER);
    let texto = std::fs::read_to_string(t.ruta("caja.croquis")).unwrap();
    assert_eq!(texto.matches("\nextrusion ").count(), 3, "{texto}");
    a.ejecutar(id::NUEVO);
    assert!(a.abrir_diseno(t.ruta("caja.croquis").as_bytes()));
    assert_eq!(a.diseno.croquis.alturas_pieza(), Some((Q64::CERO, Q64::de_entero(18))));
    // Mecanizar: espesor 18, pieza por fuera pasante, agujero pasante, rebaje a 5.
    a.ejecutar(id::MECANIZAR);
    assert!(matches!(a.modal, Modal::Proceso), "{:?}", a.texto_modal());
    let p = &a.ventana_proceso.proceso;
    assert_eq!(p.material.espesor, Q64::de_entero(18));
    let op = |capa: &str| p.operaciones.iter().find(|o| o.capa.como_str() == capa).copied();
    let pieza = op("PIEZA").expect("operación de la pieza");
    assert_eq!((pieza.tipo, pieza.profundidad), (TipoOperacion::ContornoExterior, Profundidad::Pasante));
    let agujero = op("CORTE PASANTE").expect("operación del agujero");
    assert_eq!((agujero.tipo, agujero.profundidad), (TipoOperacion::ContornoInterior, Profundidad::Pasante));
    let rebaje = op("CORTE 5").expect("operación del rebaje");
    assert_eq!((rebaje.tipo, rebaje.profundidad), (TipoOperacion::Vaciado, Profundidad::Fija(Q64::de_entero(5))));
    // El exterior va al final (no suelta la pieza antes de tiempo).
    assert_eq!(p.operaciones.iter().last().unwrap().capa.como_str(), "PIEZA");
    tecla(&mut a, 67); // F9
    assert!(a.vista.error().is_none());
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("Z-5"), "el rebaje baja a 5 mm:\n{g}");
}

#[test]
fn resalte_sobre_una_placa_se_rebaja_alrededor() {
    use cam_biblioteca::proceso::{Profundidad, TipoOperacion};
    use croquis::extrusion::{Direccion, TipoExtrusion};
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    // Placa 80×50 de 10 mm y una torre 20×20 de 18 mm encima.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "80 50");
    tecla(&mut a, codigo::ENTER);
    clic_mm(&mut a, 30, 15);
    mover_mm(&mut a, 40, 25);
    escribir(&mut a, "20 20");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let placa = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, y)| c.p(x) == Punto2::de_enteros(0, 0) || c.p(y) == Punto2::de_enteros(0, 0))).unwrap();
    let torre = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, _)| c.p(x) == Punto2::de_enteros(30, 15))).unwrap();
    use crate::diseno::Sel;
    a.diseno.elegir_varios(&[Sel::Entidad(placa)]);
    assert!(a.diseno.extruir(TipoExtrusion::Saliente, Direccion::Positiva, Q64::de_entero(10)));
    a.diseno.elegir_varios(&[Sel::Entidad(torre)]);
    assert!(a.diseno.extruir(TipoExtrusion::Saliente, Direccion::Positiva, Q64::de_entero(18)));
    a.ejecutar(id::MECANIZAR);
    assert!(matches!(a.modal, Modal::Proceso), "{:?}", a.texto_modal());
    let p = &a.ventana_proceso.proceso;
    assert_eq!(p.material.espesor, Q64::de_entero(18));
    let capas: Vec<(String, TipoOperacion, Profundidad)> = p.operaciones.iter().map(|o| (String::from(o.capa.como_str()), o.tipo, o.profundidad)).collect();
    assert!(capas.contains(&(String::from("REBAJE 8"), TipoOperacion::Vaciado, Profundidad::Fija(Q64::de_entero(8)))), "{capas:?}");
    assert_eq!(capas.last().unwrap().0, "PIEZA", "{capas:?}");
    tecla(&mut a, 67); // F9
    assert!(a.vista.error().is_none(), "{:?}", a.vista.error());
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    // El rebaje baja a 8 y nunca entra en la torre (30..50 × 15..35, más el radio 3).
    assert!(g.contains("Z-8"), "{g}");
    let mut en_torre = 0;
    let mut revisadas = 0;
    let mut en_rebaje = false;
    for l in g.lines() {
        if l.starts_with("(Vaciado") {
            en_rebaje = true;
        } else if l.starts_with("(Contorno") || l.starts_with("(Perforado") || l.starts_with("(Grabado") {
            en_rebaje = false;
        }
        if !en_rebaje || !l.starts_with("G1 X") {
            continue;
        }
        let num = |c: char| l.split_whitespace().find(|w| w.starts_with(c)).and_then(|w| w[1..].parse::<f64>().ok());
        if let (Some(x), Some(y)) = (num('X'), num('Y')) {
            revisadas += 1;
            // Distancia del centro de la fresa a la torre (30..50 × 15..35): ≥ radio 3.
            let dx = (30.0 - x).max(x - 50.0).max(0.0);
            let dy = (15.0 - y).max(y - 35.0).max(0.0);
            if dx * dx + dy * dy < 2.99 * 2.99 {
                en_torre += 1;
            }
        }
    }
    assert!(revisadas > 20, "se revisaron los movimientos del vaciado ({revisadas}):\n{g}");
    assert_eq!(en_torre, 0, "la fresa no entra en la torre:\n{g}");
}

fn arrastrar_mm(a: &mut App, desde: (i64, i64), hasta: (i64, i64)) {
    let d = a.diseno.punto_en_pantalla(Punto2::de_enteros(desde.0, desde.1));
    let h = a.diseno.punto_en_pantalla(Punto2::de_enteros(hasta.0, hasta.1));
    a.evento(&Evento::MouseMove(d));
    a.evento(&Evento::MouseClick(d));
    a.evento(&Evento::MouseMove(Point2D::new((d.x + h.x) / 2, (d.y + h.y) / 2)));
    a.evento(&Evento::MouseMove(h));
    a.evento(&Evento::MouseSuelto(h));
}

fn circulos(a: &App) -> Vec<Punto2> {
    let c = &a.diseno.croquis;
    c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Circulo { .. })).map(|e| c.p(c.centro(e).unwrap())).collect()
}

fn cerca_p(p: Punto2, x: i64, y: i64) -> bool {
    p.distancia(&Punto2::de_enteros(x, y)) < Q64::de_fraccion(1, 100)
}

#[test]
fn ventana_de_seleccion_adentro_y_por_cruce() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "c");
    clic_mm(&mut a, 20, 20);
    clic_mm(&mut a, 25, 20);
    clic_mm(&mut a, 60, 20);
    clic_mm(&mut a, 65, 20);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 40);
    clic_mm(&mut a, 80, 40);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // De izquierda a derecha alrededor del primer círculo: solo ese.
    arrastrar_mm(&mut a, (10, 10), (32, 33));
    assert_eq!(a.diseno.seleccion().len(), 1, "{:?}", a.diseno.seleccion());
    // De derecha a izquierda, cruzando la línea y el segundo círculo (sin encerrarlos).
    arrastrar_mm(&mut a, (64, 45), (55, 15));
    assert_eq!(a.diseno.seleccion().len(), 2, "{:?}", a.diseno.seleccion());
    // Clic en el vacío limpia.
    clic_mm(&mut a, 40, 70);
    assert!(a.diseno.seleccion().is_empty());
}

#[test]
fn mover_copiar_rotar_y_espejo() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "c");
    clic_mm(&mut a, 20, 10);
    clic_mm(&mut a, 23, 10);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // Sin elegir: avisa.
    escribir(&mut a, "w");
    assert!(a.diseno.aviso().contains("Elegí"), "{}", a.diseno.aviso());
    arrastrar_mm(&mut a, (10, 0), (30, 20));
    // Mover con dos clics: de (20,10) a (40,10).
    escribir(&mut a, "w");
    clic_mm(&mut a, 20, 10);
    clic_mm(&mut a, 40, 10);
    assert!(cerca_p(circulos(&a)[0], 40, 10), "{:?} {}", circulos(&a), a.diseno.aviso());
    // Copiar dos veces con «dx dy» escrito.
    escribir(&mut a, "w"); // la selección sigue
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(crate::diseno::Accion::Herr(crate::diseno::Herramienta::Copiar));
    clic_mm(&mut a, 40, 10);
    escribir(&mut a, "0 15");
    tecla(&mut a, codigo::ENTER);
    escribir(&mut a, "0 30");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    let cs = circulos(&a);
    assert_eq!(cs.len(), 3, "{cs:?} {}", a.diseno.aviso());
    assert!(cerca_p(cs[1], 40, 25) && cerca_p(cs[2], 40, 40), "{cs:?}");
    // Rotar el original 90° alrededor del origen escribiendo el ángulo.
    tecla(&mut a, codigo::ESC);
    arrastrar_mm(&mut a, (30, 0), (50, 20));
    assert_eq!(a.diseno.seleccion().len(), 1);
    escribir(&mut a, "y");
    clic_mm(&mut a, 0, 0);
    escribir(&mut a, "90");
    tecla(&mut a, codigo::ENTER);
    assert!(circulos(&a).iter().any(|&p| cerca_p(p, -10, 40)), "{:?} {}", circulos(&a), a.diseno.aviso());
    // Espejo sobre el eje vertical x = 0: copia en (10, 40).
    escribir(&mut a, "i");
    clic_mm(&mut a, 0, 0);
    clic_mm(&mut a, 0, 30);
    assert!(circulos(&a).iter().any(|&p| cerca_p(p, 10, 40)), "{:?} {}", circulos(&a), a.diseno.aviso());
    assert_eq!(circulos(&a).len(), 4);
}

#[test]
fn matrices_desde_el_panel() {
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "c");
    clic_mm(&mut a, 30, 0);
    mover_mm(&mut a, 32, 0);
    escribir(&mut a, "4");
    tecla(&mut a, codigo::ENTER); // Ø4 con su cota
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    arrastrar_mm(&mut a, (25, -5), (35, 5));
    assert_eq!(a.diseno.seleccion().len(), 1);
    // Circular: 6 alrededor del origen.
    a.diseno.accion(crate::diseno::Accion::Herr(crate::diseno::Herramienta::MatrizCircular));
    clic_mm(&mut a, 0, 0);
    assert!(a.diseno.escribiendo());
    tecla(&mut a, codigo::ENTER); // «6», el valor propuesto
    let cs = circulos(&a);
    assert_eq!(cs.len(), 6, "{}", a.diseno.aviso());
    assert!(cs.iter().any(|&p| cerca_p(p, -30, 0)));
    con_ctrl(&mut a, 44, false); // deshacer
    assert_eq!(circulos(&a).len(), 1);
    // Rectangular 4 × 3 cada 15 × 10.
    arrastrar_mm(&mut a, (25, -5), (35, 5));
    a.diseno.accion(crate::diseno::Accion::MatrizRectangular);
    for _ in 0..12 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "4 3 15 10");
    tecla(&mut a, codigo::ENTER);
    let cs = circulos(&a);
    assert_eq!(cs.len(), 12, "{}", a.diseno.aviso());
    assert!(cs.iter().any(|&p| cerca_p(p, 75, 20)), "{cs:?}");
    // Cada copia con su cota de diámetro.
    let c = &a.diseno.croquis;
    assert_eq!(c.vivas_restricciones().filter(|&r| matches!(c.restricciones[r as usize].tipo, Tipo::Diametro { .. })).count(), 12);
}

#[test]
fn planos_frontal_y_lateral() {
    use crate::diseno::{Plano, Sel};
    use croquis::extrusion::{Direccion, TipoExtrusion};
    let t = Tmp::nueva("planos");
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    // Placa 100×60×18 en el plano superior.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let lado = c.vivos_entidades().find(|&e| matches!(c.forma(e), Forma::Linea { .. })).unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    assert!(a.diseno.extruir(TipoExtrusion::Saliente, Direccion::Positiva, Q64::de_entero(18)));
    tecla(&mut a, codigo::ESC); // vuelve al croquis
    // Plano frontal (botón arriba a la izquierda del lienzo): croquis vacío.
    a.diseno.fijar_plano(Plano::Frontal);
    assert_eq!(a.diseno.plano(), Plano::Frontal);
    assert_eq!(lineas(&a), 0);
    // Agujero Ø8 en la cara frontal (X 50, Z 9), cortado hacia adentro 60 mm.
    escribir(&mut a, "c");
    clic_mm(&mut a, 50, 9);
    mover_mm(&mut a, 55, 9);
    escribir(&mut a, "8");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let k = c.vivos_entidades().find(|&e| matches!(c.forma(e), Forma::Circulo { .. })).unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(k)]);
    escribir(&mut a, "n");
    tecla(&mut a, codigo::TAB); // de «hacia arriba» (hacia quien mira) a «hacia abajo» (hacia adentro)
    for _ in 0..6 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "60");
    tecla(&mut a, codigo::ENTER);
    let f = a.diseno.croquis_de(Plano::Frontal);
    assert_eq!(f.n_extrusiones, 1, "{}", a.diseno.aviso());
    assert_eq!(f.rango_extrusion(0), (Q64::de_entero(-60), Q64::CERO), "por dirección, no desde arriba");
    assert!(a.diseno.vista_3d());
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    // Volver al superior: la placa sigue ahí.
    a.diseno.fijar_plano(Plano::Superior);
    assert_eq!(lineas(&a), 4);
    assert_eq!(a.diseno.croquis.alturas_pieza(), Some((Q64::CERO, Q64::de_entero(18))));
    // Guardar y abrir: los dos planos vuelven.
    a.ejecutar(id::GUARDAR);
    a.dialogo.abrir_en(t.0.as_bytes()).unwrap();
    a.dialogo.fijar_nombre("bloque");
    tecla(&mut a, codigo::ENTER);
    let texto = std::fs::read_to_string(t.ruta("bloque.croquis")).unwrap();
    assert!(texto.contains("\nplano frontal\ncroquis 1\n"), "{texto}");
    assert!(!texto.contains("plano lateral"), "un plano vacío no se guarda");
    a.ejecutar(id::NUEVO);
    assert!(a.abrir_diseno(t.ruta("bloque.croquis").as_bytes()));
    assert_eq!(a.diseno.plano(), Plano::Superior);
    assert_eq!(a.diseno.croquis_de(Plano::Frontal).n_extrusiones, 1);
    assert!(a.diseno.croquis_de(Plano::Frontal).cortes_por_direccion);
    // El corte frontal no sale desde ninguna cara (formato viejo, sin material): se dice y se
    // mecaniza lo de arriba (la placa). El 3D viejo (foto de alturas) ya no está.
    a.cargar_herramientas(None);
    a.ejecutar(id::MECANIZAR);
    assert!(a.diseno.aviso().contains("no se mecaniza"), "{}", a.diseno.aviso());
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let g = core::str::from_utf8(a.editor.texto()).unwrap();
    assert!(!g.contains("(Desbaste") && !g.contains("(Acabado") && g.contains("(Contorno exterior"), "{g}");
}

#[test]
fn clic_en_un_area_la_elige_entera() {
    let mut a = app_diseno();
    // Placa con un agujero adentro.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    clic_mm(&mut a, 80, 50);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 25);
    clic_mm(&mut a, 50, 25);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    use crate::diseno::Sel;
    let n_figuras = |a: &App| a.diseno.seleccion().iter().filter(|s| matches!(s, Sel::Entidad(_))).count();
    // Entre el borde y el agujero: la placa (4 líneas).
    clic_mm(&mut a, 10, 40);
    assert_eq!(n_figuras(&a), 4, "{:?}", a.diseno.seleccion());
    // Dentro del agujero (lejos del centro, que es un punto): solo el círculo.
    clic_mm(&mut a, 44, 28);
    assert_eq!(n_figuras(&a), 1);
    let c = &a.diseno.croquis;
    assert!(matches!(a.diseno.seleccion()[0], Sel::Entidad(e) if matches!(c.forma(e), Forma::Circulo { .. })));
    // Con Mayús se suman; afuera de todo limpia.
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    clic_mm(&mut a, 10, 40);
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    assert_eq!(n_figuras(&a), 5);
    clic_mm(&mut a, 95, 60);
    assert!(a.diseno.seleccion().is_empty());
    // Elegir el área y extruir, directo.
    clic_mm(&mut a, 10, 40);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.alturas_pieza(), Some((Q64::CERO, Q64::de_entero(18))));
    // Se dibuja con el área iluminada sin problemas.
    tecla(&mut a, codigo::ESC);
    mover_mm(&mut a, 40, 25);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
}

fn clic_en(a: &mut App, p: Point2D) {
    a.evento(&Evento::MouseMove(p));
    a.evento(&Evento::MouseClick(p));
    a.evento(&Evento::MouseSuelto(p));
}

#[test]
fn cinta_elige_herramientas_y_simula() {
    use crate::cinta::Comando;
    use crate::diseno::{Herramienta, Plano};
    let mut a = app_diseno();
    a.evento(&Evento::MouseMove(Point2D::new(600, 400)));
    // Sketch → Línea: queda elegida y el panel muestra sus propiedades.
    a.cinta.pestana = crate::cinta::PESTANA_SKETCH;
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let r = a.cinta.rect_comando(Comando::App(id::MENU_LINEA)).expect("botón Línea");
    clic_en(&mut a, r.centro());
    // Se abre la caja de la línea, colgando del botón, con las especiales.
    assert!(a.contextual.esta_abierto(), "la caja de la línea");
    for t in ["Línea", "Línea paralela", "Línea perpendicular", "Línea más cercana"] {
        assert!(a.contextual.tiene(t), "{t} en la caja");
    }
    let l = a.contextual.centro_de("Línea").unwrap();
    assert!(l.y > r.bottom() as i32 && (l.x - r.x).abs() < 200, "debajo del botón: {l:?} {r:?}");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/cinta_caja_linea.png"), &pant.s()).ok();
    }
    {
        // La ayuda del botón no asoma por detrás de la caja: el cuadro no la trae (dibujarla a
        // propósito encima cambia lo que está a la derecha de la caja).
        let mut con = Pantalla_::nueva();
        a.dibujar(&con.s(), 0);
        let antes = con.px.clone();
        a.cinta.dibujar_ayuda(&con.s(), &rustgraph_aspecto::Paleta::oscura());
        let caja_fin = (r.x + 210) as usize;
        let cambia = (r.bottom() as usize..r.bottom() as usize + 30)
            .any(|y| (caja_fin..caja_fin + 150).any(|x| con.px[y * W as usize + x] != antes[y * W as usize + x]));
        assert!(cambia, "la ayuda ya estaba en el cuadro, asomando detrás de la caja");
    }
    let o = a.contextual.centro_de("Línea paralela").unwrap();
    clic_en(&mut a, o);
    assert!(!a.contextual.esta_abierto());
    assert_eq!(a.diseno.herramienta, Herramienta::Paralela);
    assert!(a.comando_activo(Comando::App(id::MENU_LINEA)), "el botón, encendido con la especial");
    tecla(&mut a, codigo::ESC);
    clic_en(&mut a, r.centro());
    let o = a.contextual.centro_de("Línea").unwrap();
    clic_en(&mut a, o);
    assert_eq!(a.diseno.herramienta, Herramienta::Linea);
    assert!(a.diseno.en_comando());
    // Los planos no están en la cinta; un archivo anterior los sigue teniendo.
    a.ejecutar(id::PLANO_FRONTAL);
    assert_eq!(a.diseno.plano(), Plano::Frontal);
    let p = a.cinta.rect_pestana(crate::cinta::PESTANA_MATERIAL).centro();
    clic_en(&mut a, p);
    assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_MATERIAL);
    // Pieza 3D y la barra de la vista: Superior deja la vista 3D desde arriba.
    let r = a.cinta.rect_comando(Comando::App(id::VISTA_3D)).unwrap();
    clic_en(&mut a, r.centro());
    assert!(a.diseno.vista_3d());
    a.ejecutar(id::VER_CROQUIS);
    assert!(!a.diseno.vista_3d());
    // Simular desde el modelo pasa al programa (y a la pestaña Simulación).
    let p = a.cinta.rect_pestana(crate::cinta::PESTANA_SIMULACION).centro();
    clic_en(&mut a, p);
    let r = a.cinta.rect_comando(Comando::App(id::REPRODUCIR)).unwrap();
    clic_en(&mut a, r.centro());
    assert_eq!(a.modo(), Modo::Programa);
    // Volver al modelo devuelve la cinta al croquis.
    a.fijar_modo(Modo::Diseno);
    assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_MATERIAL);
}

#[test]
fn arbol_y_panel_de_propiedades() {
    use crate::diseno::{Herramienta, Plano};
    let mut a = app_diseno();
    // Una línea de 50 con el teclado; Aceptar termina el comando.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 0);
    escribir(&mut a, "50");
    let centro = a.diseno.centro_aceptar();
    clic_en(&mut a, centro);
    assert_eq!(a.diseno.herramienta, Herramienta::Seleccionar, "{}", a.diseno.aviso());
    assert!(!a.diseno.en_comando());
    assert_eq!(lineas(&a), 1);
    // El árbol muestra los croquis, no los planos.
    assert!(a.diseno.centro_fila("Croquis1 (Superior)").is_some());
    for plano in ["Plano Superior", "Plano Frontal", "Plano Lateral"] {
        assert!(a.diseno.centro_fila(plano).is_none(), "{plano}");
    }
    a.ejecutar(id::PLANO_LATERAL);
    assert_eq!(a.diseno.plano(), Plano::Lateral);
    let p = a.diseno.centro_fila("Croquis1 (Superior)").unwrap();
    clic_en(&mut a, p);
    assert_eq!(a.diseno.plano(), Plano::Superior);
    assert_eq!(lineas(&a), 1, "el croquis del plano superior sigue ahí");
}

#[test]
fn panel_izquierdo_se_ensancha_arrastrando_su_borde() {
    let mut a = app_diseno();
    a.evento(&Evento::MouseMove(Point2D::new(600, 400)));
    let w0 = a.diseno.ancho_panel() as i32;
    let y = 400;
    a.evento(&Evento::MouseMove(Point2D::new(w0, y)));
    a.evento(&Evento::MouseClick(Point2D::new(w0, y)));
    a.evento(&Evento::MouseMove(Point2D::new(w0 + 120, y)));
    a.evento(&Evento::MouseSuelto(Point2D::new(w0 + 120, y)));
    assert_eq!(a.diseno.ancho_panel() as i32, w0 + 120);
    // El dibujo sigue respondiendo en su lugar nuevo: no se eligió ninguna herramienta ni figura.
    assert!(a.diseno.seleccion().is_empty());
    // Hacia la izquierda, hasta el mínimo.
    let w1 = a.diseno.ancho_panel() as i32;
    a.evento(&Evento::MouseMove(Point2D::new(w1, y)));
    a.evento(&Evento::MouseClick(Point2D::new(w1, y)));
    a.evento(&Evento::MouseMove(Point2D::new(10, y)));
    a.evento(&Evento::MouseSuelto(Point2D::new(10, y)));
    assert_eq!(a.diseno.ancho_panel(), 200);
}

#[test]
fn propiedades_fisicas_de_la_pieza() {
    use crate::diseno::Sel;
    let mut a = app_diseno();
    // Sin sólido: avisa.
    a.ejecutar(id::PROPIEDADES_FISICAS);
    assert!(a.diseno.aviso().contains("sólido"), "{}", a.diseno.aviso());
    // Placa 100×60 extruida 18.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let e = a.diseno.croquis.vivos_entidades().next().unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    let f = a.diseno.propiedades_f().unwrap();
    assert!((f.volumen - 108_000.0).abs() < 20.0, "{f:?}");
    // Desde la cinta (pestaña Evaluar): queda en 3D y el panel muestra los resultados.
    assert!(a.diseno.vista_3d());
    a.ejecutar(id::PROPIEDADES_FISICAS);
    assert!(a.diseno.vista_3d(), "evaluar no saca de la vista 3D");
    assert!(a.diseno.en_comando() && a.diseno.escribiendo());
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    // Densidad del acero: se guarda con Enter.
    for _ in 0..12 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "0,0079");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.diseno.en_comando());
    assert_eq!(a.diseno.densidad, Q64::leer(b"0.0079").unwrap());
    // Una densidad inválida no se acepta.
    a.ejecutar(id::PROPIEDADES_FISICAS);
    for _ in 0..12 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "0");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.en_comando(), "sigue abierto para corregir");
    assert_eq!(a.diseno.densidad, Q64::leer(b"0.0079").unwrap());
}

fn derecho_en(a: &mut App, p: Point2D) {
    a.evento(&Evento::MouseMove(p));
    a.evento(&Evento::MouseAuxClick(p));
}

#[test]
fn boton_derecho_ofrece_lo_que_sirve() {
    use crate::diseno::{Herramienta, Sel};
    let mut a = app_diseno();
    // Sobre el fondo, sin nada elegido: herramientas de dibujo.
    let fondo = a.diseno.punto_en_pantalla(Punto2::de_enteros(60, 90));
    derecho_en(&mut a, fondo);
    assert!(a.contextual.esta_abierto());
    assert!(a.contextual.tiene("Línea") && !a.contextual.tiene("Borrar"));
    let p = a.contextual.centro_de("Rectángulo").unwrap();
    clic_en(&mut a, p);
    assert!(!a.contextual.esta_abierto());
    assert_eq!(a.diseno.herramienta, Herramienta::Rectangulo);
    // Durante un comando: aceptar o cancelar.
    derecho_en(&mut a, fondo);
    assert!(a.contextual.tiene("Aceptar") && a.contextual.tiene("Cancelar"));
    let p = a.contextual.centro_de("Cancelar").unwrap();
    clic_en(&mut a, p);
    assert_eq!(a.diseno.herramienta, Herramienta::Seleccionar);
    // Un rectángulo 100×60.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    // Botón derecho sobre el lado de abajo: lo elige y ofrece relaciones y sólidos.
    let lado = a.diseno.punto_en_pantalla(Punto2::de_enteros(50, 0));
    derecho_en(&mut a, lado);
    assert!(matches!(a.diseno.seleccion(), [Sel::Entidad(_)]), "{:?}", a.diseno.seleccion());
    for t in ["Horizontal", "Vertical", "Cota", "Extruir saliente", "Extruir corte", "Mover", "Borrar"] {
        assert!(a.contextual.tiene(t), "falta {t}");
    }
    assert!(!a.contextual.tiene("Concéntrica"));
    // Esc lo cierra sin hacer nada.
    tecla(&mut a, codigo::ESC);
    assert!(!a.contextual.esta_abierto());
    assert_eq!(a.diseno.seleccion().len(), 1);
    // Extruir desde el menú abre la distancia.
    derecho_en(&mut a, lado);
    let p = a.contextual.centro_de("Extruir saliente").unwrap();
    clic_en(&mut a, p);
    assert!(a.diseno.escribiendo());
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.vista_3d());
    // En 3D: vistas y propiedades.
    derecho_en(&mut a, fondo);
    assert!(a.contextual.tiene("Superior") && a.contextual.tiene("Propiedades físicas"));
    for v in ["Isométrica", "Superior", "Inferior", "Frente", "Fondo", "Lateral izquierdo", "Lateral derecho"] {
        assert!(a.contextual.tiene(v), "la vista {v}");
    }
    tecla(&mut a, codigo::ESC);
    // En el programa: la vista y el editor tienen los suyos.
    a.fijar_modo(Modo::Programa);
    let (editor, vista) = a.areas();
    derecho_en(&mut a, vista.centro());
    for v in ["Isométrica", "Superior", "Inferior", "Frente", "Fondo", "Lateral izquierdo", "Lateral derecho"] {
        assert!(a.contextual.tiene(v), "la vista {v} en el programa");
    }
    tecla(&mut a, codigo::ESC);
    derecho_en(&mut a, editor.centro());
    assert!(a.contextual.tiene("Pegar"));
}

#[test]
fn estilos_de_la_vista_3d_y_cara_bajo_el_puntero() {
    use crate::diseno::Sel;
    use crate::render3d::EstiloVista;
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let e = a.diseno.croquis.vivos_entidades().next().unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.estilo, EstiloVista::Solido);
    // Vista superior: el centro del lienzo cae en la tapa de arriba.
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let centro = a.area_lienzo().centro();
    assert_eq!(a.diseno.cara_en(centro), (1 << 16) | 1);
    let esquina = Point2D::new(a.area_lienzo().x + 3, a.area_lienzo().y + 3);
    assert_eq!(a.diseno.cara_en(esquina), 0);
    // Transparente y alambre (alambre no usa la imagen sombreada).
    a.ejecutar(id::ESTILO_TRANSPARENTE);
    assert_eq!(a.diseno.estilo, EstiloVista::Transparente);
    a.dibujar(&pant.s(), 0);
    a.ejecutar(id::ESTILO_ALAMBRE);
    a.dibujar(&pant.s(), 0);
    // En alambre también se traza (para poder elegir caras), aunque no se muestre.
    assert_eq!(a.diseno.cara_en(centro), (1 << 16) | 1);
    // Desde el croquis, elegir un estilo pasa a 3D.
    a.ejecutar(id::VER_CROQUIS);
    a.ejecutar(id::ESTILO_SOLIDO);
    assert!(a.diseno.vista_3d());
}

#[test]
fn elegir_caras_y_aristas_en_3d() {
    use crate::diseno::{Plano, Sel, Sel3};
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let abajo = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, y)| c.p(x).y == Q64::CERO && c.p(y).y == Q64::CERO)).unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(abajo)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let l = a.area_lienzo();
    // Desde arriba: el centro es la tapa; un clic la elige y la barra de estado la nombra.
    let centro = l.centro();
    a.evento(&Evento::MouseMove(centro));
    a.evento(&Evento::MouseClick(centro));
    a.evento(&Evento::MouseSuelto(centro));
    assert_eq!(a.diseno.seleccion_3d(), &[Sel3::Cara((1 << 16) | 1)]);
    assert!(a.diseno.indicacion().0.contains("Cara plana de Extruir1"), "{}", a.diseno.indicacion().0);
    // El borde de abajo de la placa (y = 0) es una arista de 100 mm.
    let borde = a.diseno.punto_en_pantalla_3d(Punto2::de_enteros(50, 0));
    let borde = Point2D::new(borde.x, borde.y - 1);
    a.evento(&Evento::MouseMove(borde));
    a.evento(&Evento::MouseClick(borde));
    a.evento(&Evento::MouseSuelto(borde));
    assert!(matches!(a.diseno.seleccion_3d(), [Sel3::Arista(..)]), "{:?}", a.diseno.seleccion_3d());
    a.evento(&Evento::MouseMove(Point2D::new(l.x + 5, l.y + 5)));
    let ind = a.diseno.indicacion().0;
    assert!(ind.contains("100.00 mm"), "{ind}");
    // Mayús suma la tapa; Esc limpia sin salir del 3D.
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    a.evento(&Evento::MouseMove(centro));
    a.evento(&Evento::MouseClick(centro));
    a.evento(&Evento::MouseSuelto(centro));
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    assert_eq!(a.diseno.seleccion_3d().len(), 2);
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.seleccion_3d().is_empty() && a.diseno.vista_3d());
    // Arrastrar no elige: orbita.
    a.evento(&Evento::MouseClick(centro));
    a.evento(&Evento::MouseMove(Point2D::new(centro.x + 40, centro.y)));
    a.evento(&Evento::MouseSuelto(Point2D::new(centro.x + 40, centro.y)));
    assert!(a.diseno.seleccion_3d().is_empty());
    // Botón derecho sobre la tapa: la elige y ofrece editar su croquis o su extrusión.
    a.ejecutar(id::SUPERIOR);
    a.dibujar(&pant.s(), 0);
    derecho_en(&mut a, centro);
    assert_eq!(a.diseno.seleccion_3d().len(), 1);
    assert!(a.contextual.tiene("Editar extrusión") && a.contextual.tiene("Editar croquis"));
    let p = a.contextual.centro_de("Editar extrusión").unwrap();
    clic_en(&mut a, p);
    assert!(!a.diseno.vista_3d());
    assert_eq!(a.diseno.plano(), Plano::Superior);
    assert!(a.diseno.escribiendo(), "abre la distancia de la extrusión");
}


/// Círculo de diámetro `d` en (x, y) de la hoja actual, extruido (`b`) o cortado (`n`) con lo propuesto o `dist`.
fn circulo_extruido(a: &mut App, x: i64, y: i64, d: &str, tecla_op: &str, dist: Option<&str>) {
    use crate::diseno::Sel;
    mover_mm(a, x, y);
    escribir(a, "c");
    clic_mm(a, x, y);
    mover_mm(a, x + 3, y);
    escribir(a, d);
    tecla(a, codigo::ENTER);
    tecla(a, codigo::ESC);
    tecla(a, codigo::ESC);
    let c = &a.diseno.croquis;
    let circ = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Circulo { .. })).last().unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(circ)]);
    escribir(a, tecla_op);
    if let Some(v) = dist {
        for _ in 0..12 {
            tecla(a, codigo::RETROCESO);
        }
        escribir(a, v);
    }
    tecla(a, codigo::ENTER);
}

#[test]
fn croquis_sobre_una_cara() {
    use crate::diseno::{Apoyo, Sel, Sel3};
    use core::f64::consts::PI;
    let area_circ = |d: f64| 0.5 * 60.0 * (d / 2.0) * (d / 2.0) * (2.0 * PI / 60.0).sin();
    let mut a = app_diseno();
    // Placa 100×60×18 en el plano superior.
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "r");
    clic_mm(&mut a, 0, 0);
    mover_mm(&mut a, 30, 30);
    escribir(&mut a, "100 60");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let e = a.diseno.croquis.vivos_entidades().next().unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    // Elegir la tapa de arriba en 3D y abrir un croquis ahí (con el botón derecho).
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let centro = a.area_lienzo().centro();
    derecho_en(&mut a, centro);
    assert_eq!(a.diseno.seleccion_3d(), &[Sel3::Cara((1 << 16) | 1)]);
    let p = a.contextual.centro_de("Croquis en esta cara").expect("ofrece croquis en la cara");
    clic_en(&mut a, p);
    assert!(!a.diseno.vista_3d());
    assert_eq!(a.diseno.hoja(), 3);
    let sp = a.diseno.soporte(3);
    assert_eq!((sp.o.z, sp.w), (Q64::de_entero(18), motor::q64::Vector3::Z));
    assert!(a.diseno.centro_fila("Croquis2 (cara de Extruir1)").is_some(), "el árbol muestra el croquis nuevo");
    // Un saliente Ø20 de 10 sobre la cara y un agujero Ø8 que entra (pasante: los 18 de la placa).
    circulo_extruido(&mut a, 50, 30, "20", "b", Some("10"));
    a.ejecutar(id::VER_CROQUIS);
    circulo_extruido(&mut a, 20, 30, "8", "n", None);
    let f = a.diseno.propiedades_f().unwrap();
    let esperado = 100.0 * 60.0 * 18.0 + area_circ(20.0) * 10.0 - area_circ(8.0) * 18.0;
    assert!((f.volumen - esperado).abs() < esperado * 2e-3, "{} vs {esperado}", f.volumen);
    assert!(f.centro[2] > 9.0, "el saliente de arriba sube el centro: {:?}", f.centro);
    // Más alta la placa: el croquis de la cara sube con ella.
    a.diseno.fijar_hoja(0);
    let c = &a.diseno.croquis;
    let lado = c.vivos_entidades().next().unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    for _ in 0..12 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "30");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.soporte(3).o.z, Q64::de_entero(30));
    let f2 = a.diseno.propiedades_f().unwrap();
    let esperado2 = 100.0 * 60.0 * 30.0 + area_circ(20.0) * 10.0 - area_circ(8.0) * 18.0;
    assert!((f2.volumen - esperado2).abs() < esperado2 * 2e-3, "{} vs {esperado2}", f2.volumen);
    // Guardar y abrir: las hojas en caras vuelven con su apoyo.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap();
    assert_eq!(b.diseno.n_hojas(), 4);
    assert!(matches!(b.diseno.soporte(3), s if s.o.z == Q64::de_entero(30)));
    let f3 = b.diseno.propiedades_f().unwrap();
    assert!((f3.volumen - f2.volumen).abs() < 1.0, "{} vs {}", f3.volumen, f2.volumen);
    // Cara de abajo: mira hacia −Z; un saliente de 5 crece hacia abajo.
    let h = b.diseno.croquis_en_cara(0, 0, 0).unwrap();
    assert_eq!(b.diseno.soporte(h).w, -motor::q64::Vector3::Z);
    assert_eq!(b.diseno.soporte(h).o.z, Q64::CERO);
    let _ = Apoyo::Plano(crate::diseno::Plano::Superior);
    circulo_extruido(&mut b, -50, 30, "20", "b", Some("5"));
    let f4 = b.diseno.propiedades_f().unwrap();
    assert!((f4.volumen - (f3.volumen + area_circ(20.0) * 5.0)).abs() < f3.volumen * 2e-3, "{} vs {}", f4.volumen, f3.volumen);
    assert!(f4.centro[0] < f3.centro[0] + 1.0 && f4.centro[2] < f3.centro[2], "el saliente de abajo baja el centro: {:?} {:?}", f4.centro, f3.centro);
}

/// Rectángulo de `w`×`h` con la esquina en (x, y) de la hoja actual; devuelve un lado.
fn rectangulo(a: &mut App, x: i64, y: i64, w: i64, h: i64) -> u16 {
    mover_mm(a, x, y);
    escribir(a, "r");
    clic_mm(a, x, y);
    mover_mm(a, x + 5, y + 5);
    escribir(a, &std::format!("{w} {h}"));
    tecla(a, codigo::ENTER);
    tecla(a, codigo::ESC);
    tecla(a, codigo::ESC);
    let c = &a.diseno.croquis;
    let (qx, qy) = (Q64::de_entero(x), Q64::de_entero(y));
    c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(p, q)| c.p(p).y == qy && c.p(q).y == qy && c.p(p).x.min(c.p(q).x) == qx)).unwrap()
}

fn borrar_campo(a: &mut App) {
    for _ in 0..14 {
        tecla(a, codigo::RETROCESO);
    }
}

#[test]
fn cuerpos_combinar_y_dividir() {
    use crate::diseno::Sel;
    let cerca = |v: f64, e: f64| (v - e).abs() <= e.abs() * 3e-3 + 1.0;
    let mut a = app_diseno();
    // Placa 100×60×20 (cuerpo principal).
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "20");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::VER_CROQUIS);
    assert_eq!(a.diseno.cantidad_cuerpos(), 1);
    // Bloque 40×40×30 que la pisa, sin fusionar: cuerpo aparte.
    let lado = rectangulo(&mut a, 80, 20, 40, 40);
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "30");
    let f = a.diseno.centro_fusionar().expect("el panel ofrece fusionar");
    clic_en(&mut a, f);
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.cantidad_cuerpos(), 2);
    let p = a.diseno.propiedades_f().unwrap();
    assert_eq!(p.n_cuerpos, 2);
    assert!(cerca(p.por_cuerpo[0], 120_000.0) && cerca(p.por_cuerpo[1], 48_000.0), "{:?}", p.por_cuerpo);
    // Combinar: al Cuerpo1 se le resta el Cuerpo2 (elegidos en el árbol).
    let c1 = a.diseno.centro_fila("Cuerpo1").expect("carpeta de cuerpos");
    clic_en(&mut a, c1);
    let c2 = a.diseno.centro_fila("Cuerpo2").unwrap();
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    clic_en(&mut a, c2);
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    a.ejecutar(id::COMBINAR);
    assert!(a.diseno.en_comando());
    let tipo = a.diseno.centro_tipo().unwrap();
    elegir_en_lista(&mut a, tipo, 1); // sumar → restar
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.cantidad_cuerpos(), 1);
    let p = a.diseno.propiedades_f().unwrap();
    assert!(cerca(p.volumen, 120_000.0 - 20.0 * 40.0 * 20.0), "{}", p.volumen);
    assert!(a.diseno.centro_fila("Combinar1").is_some());
    // Dividir con el plano lateral en x = 50.
    a.ejecutar(id::DIVIDIR);
    let tipo = a.diseno.centro_tipo().unwrap();
    elegir_en_lista(&mut a, tipo, 2); // frontal → lateral
    borrar_campo(&mut a);
    escribir(&mut a, "50");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.cantidad_cuerpos(), 2);
    let p = a.diseno.propiedades_f().unwrap();
    assert!(cerca(p.por_cuerpo[0], 50.0 * 60.0 * 20.0 - 16_000.0) && cerca(p.por_cuerpo[1], 60_000.0), "{:?}", p.por_cuerpo);
    // Se ve: la vista 3D tiene caras de los dos cuerpos.
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let l = a.area_lienzo();
    let (izq, der) = (a.diseno.punto_en_pantalla_3d(Punto2::de_enteros(25, 30)), a.diseno.punto_en_pantalla_3d(Punto2::de_enteros(70, 30)));
    assert!(l.contains(izq) && l.contains(der));
    let (ci, cd) = (a.diseno.cara_en(izq), a.diseno.cara_en(der));
    assert!(ci != 0 && cd != 0 && ci >> 28 != cd >> 28, "{ci:x} {cd:x}");
    // Guardar y abrir.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    let s = String::from_utf8(texto.clone()).unwrap();
    assert!(s.contains("cuerpos\nseparada 0 1\ncombinar restar 0 2\ndividir lateral 50"), "{s}");
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap();
    assert_eq!(b.diseno.cantidad_cuerpos(), 2);
    let p2 = b.diseno.propiedades_f().unwrap();
    assert!(cerca(p2.volumen, p.volumen), "{} vs {}", p2.volumen, p.volumen);
    // Borrar la división desde el árbol.
    // Como en la pantalla: se dibuja antes del clic (la franja de paneles cambia el área).
    b.dibujar(&Pantalla_::nueva().s(), 0);
    let d = b.diseno.centro_fila("Dividir1").unwrap();
    clic_en(&mut b, d);
    tecla(&mut b, codigo::SUPRIMIR);
    assert_eq!(b.diseno.cantidad_cuerpos(), 1);
}

#[test]
fn redondeo_y_chaflan_de_aristas_en_3d() {
    use crate::diseno::Sel3;
    use core::f64::consts::PI;
    let mut a = app_diseno();
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "20");
    tecla(&mut a, codigo::ENTER);
    let v0 = a.diseno.propiedades_f().unwrap().volumen;
    // Desde arriba, el borde y = 0 (tapa contra el fondo): redondeo R5.
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_en_pantalla_3d(Punto2::de_enteros(50, 0));
    let p = Point2D::new(p.x, p.y - 1);
    clic_en(&mut a, p);
    assert!(matches!(a.diseno.seleccion_3d(), [Sel3::Arista(..)]), "{:?}", a.diseno.seleccion_3d());
    derecho_en(&mut a, p);
    let r = a.contextual.centro_de("Redondeo").expect("ofrece redondeo para aristas");
    clic_en(&mut a, r);
    assert!(a.diseno.en_comando());
    borrar_campo(&mut a);
    escribir(&mut a, "5");
    tecla(&mut a, codigo::ENTER);
    let v1 = a.diseno.propiedades_f().unwrap().volumen;
    let quitado = (25.0 - PI * 25.0 / 4.0) * 100.0;
    assert!((v0 - v1 - quitado).abs() < quitado * 0.05, "quitó {} (esperado {quitado}); {}", v0 - v1, a.diseno.aviso());
    assert!(a.diseno.centro_fila("Redondeo1").is_some());
    // En isométrica, la arista vertical de la esquina (100, 0): empalme del croquis.
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(100, 0, 8);
    clic_en(&mut a, p);
    let vertical = matches!(a.diseno.seleccion_3d(), [Sel3::Arista(x, y)] if (x & 0xFFFF) >= 2 && (y & 0xFFFF) >= 2);
    assert!(vertical, "{:?}", a.diseno.seleccion_3d());
    a.ejecutar(id::REDONDEO);
    borrar_campo(&mut a);
    escribir(&mut a, "5");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis_de_hoja(0);
    assert!(c.vivos_entidades().any(|e| matches!(c.forma(e), Forma::Arco { .. })), "la esquina del croquis tiene un arco");
    let v2 = a.diseno.propiedades_f().unwrap().volumen;
    let seccion = 25.0 - PI * 25.0 / 4.0;
    let esquina = seccion * 20.0;
    // El R5 de arriba sigue por tangentes: por el arco nuevo y el lado x = 100
    // (55 de recta, menos los 5 del borde y = 0 que ahora quita la esquina).
    // El centro de la sección va a 5 − 1,117 del centro del arco.
    let sigue = seccion * 50.0 + seccion * PI / 2.0 * (5.0 - 5.0 * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI));
    assert!((v1 - v2 - esquina - sigue).abs() < (esquina + sigue) * 0.05, "la esquina quitó {} (esperado {})", v1 - v2, esquina + sigue);
    // Guardar y abrir; borrar el redondeo desde el árbol.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    assert!(String::from_utf8(texto.clone()).unwrap().contains("\nredondeo 0 0 1 5"));
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap();
    let v3 = b.diseno.propiedades_f().unwrap().volumen;
    assert!((v3 - v2).abs() < 1.0, "{v3} vs {v2}");
    // Como en la pantalla: se dibuja antes del clic (la franja de paneles cambia el área).
    b.dibujar(&Pantalla_::nueva().s(), 0);
    let f = b.diseno.centro_fila("Redondeo1").unwrap();
    clic_en(&mut b, f);
    tecla(&mut b, codigo::SUPRIMIR);
    assert!(b.diseno.centro_fila("Redondeo1").is_none());
    assert!(b.diseno.propiedades_f().unwrap().volumen > v3 + quitado * 0.9);
}



#[test]
fn croquis_sobre_una_cara_lateral() {
    use crate::diseno::{Sel, Sel3};
    use core::f64::consts::PI;
    use motor::q64::{Punto3, Vector3};
    let mut a = app_diseno();
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "18");
    tecla(&mut a, codigo::ENTER);
    let v0 = a.diseno.propiedades_f().unwrap().volumen;
    // De frente: el centro de la vista cae en la cara lateral y = 0.
    a.ejecutar(id::FRONTAL);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let centro = a.area_lienzo().centro();
    derecho_en(&mut a, centro);
    let cara = match a.diseno.seleccion_3d() {
        [Sel3::Cara(f)] => *f,
        otro => panic!("{otro:?}"),
    };
    assert!((cara & 0xFFFF) >= 2, "es una cara lateral: {cara:x}");
    let p = a.contextual.centro_de("Croquis en esta cara").expect("ofrece croquis en la cara lateral");
    clic_en(&mut a, p);
    assert_eq!(a.diseno.hoja(), 3);
    let sp = a.diseno.soporte(3);
    assert_eq!(sp.w, -Vector3::Y, "mira hacia −Y (afuera de la placa)");
    assert_eq!(sp.o.y, Q64::CERO, "apoyada en la cara y = 0");
    assert!(a.diseno.centro_fila("Croquis2 (lado de Extruir1)").is_some());
    // Un agujero Ø10 en el medio de la cara, que atraviesa los 60 mm.
    let q = sp.local(Punto3::new(Q64::de_entero(50), Q64::CERO, Q64::de_entero(9)));
    let (qx, qy) = (q.x.redondear(), q.y.redondear());
    circulo_extruido(&mut a, qx, qy, "10", "n", Some("60"));
    let v1 = a.diseno.propiedades_f().unwrap().volumen;
    let hueco = 0.5 * 60.0 * 25.0 * (2.0 * PI / 60.0).sin() * 60.0;
    assert!((v0 - v1 - hueco).abs() < hueco * 0.01, "quitó {} (esperado {hueco})", v0 - v1);
    // Guardar y abrir.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    assert!(String::from_utf8(texto.clone()).unwrap().contains("\nhoja lado 0 0 "));
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap();
    assert_eq!(b.diseno.soporte(3), sp);
    assert!((b.diseno.propiedades_f().unwrap().volumen - v1).abs() < 1.0);
}

#[test]
fn croquis_sobre_una_cara_inclinada() {
    use crate::diseno::{Sel, Sel3};
    use core::f64::consts::PI;
    use motor::q64::Punto3;
    let mut a = app_diseno();
    let abajo = rectangulo(&mut a, 0, 0, 100, 60);
    // Chaflán de 20 en la esquina (100, 0): una cara a 45°.
    let c = &a.diseno.croquis;
    let derecha = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(p, q)| c.p(p).x == Q64::de_entero(100) && c.p(q).x == Q64::de_entero(100))).unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(abajo), Sel::Entidad(derecha)]);
    escribir(&mut a, "j");
    borrar_campo(&mut a);
    escribir(&mut a, "20");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    let lado = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(p, _)| c.p(p).y == Q64::CERO)).unwrap();
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "18");
    tecla(&mut a, codigo::ENTER);
    let v0 = a.diseno.propiedades_f().unwrap().volumen;
    // En isométrica, el centro de la cara del chaflán (90, 10, 9).
    a.ejecutar(id::ISOMETRICA);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(90, 10, 9);
    clic_en(&mut a, p);
    assert!(matches!(a.diseno.seleccion_3d(), [Sel3::Cara(f)] if (f & 0xFFFF) >= 2), "{:?}", a.diseno.seleccion_3d());
    a.ejecutar(id::CROQUIS_EN_CARA);
    assert_eq!(a.diseno.hoja(), 3, "{}", a.diseno.aviso());
    let sp = a.diseno.soporte(3);
    // Mira hacia (+X, −Y)/√2.
    let (wx, wy) = (sp.w.x.0 as f64 / 18_446_744_073_709_551_616.0, sp.w.y.0 as f64 / 18_446_744_073_709_551_616.0);
    assert!((wx - 0.70710678).abs() < 1e-6 && (wy + 0.70710678).abs() < 1e-6 && sp.w.z == Q64::CERO, "{:?}", sp.w);
    // Saliente Ø10 de 5 hacia afuera en el centro de la cara.
    let q = sp.local(Punto3::new(Q64::de_entero(90), Q64::de_entero(10), Q64::de_entero(9)));
    circulo_extruido(&mut a, q.x.redondear(), q.y.redondear(), "10", "b", Some("5"));
    let v1 = a.diseno.propiedades_f().unwrap().volumen;
    let saliente = 0.5 * 60.0 * 25.0 * (2.0 * PI / 60.0).sin() * 5.0;
    assert!((v1 - v0 - saliente).abs() < saliente * 0.02, "sumó {} (esperado {saliente})", v1 - v0);
}

#[test]
fn flags_de_cambio_y_apariencia_de_los_cuerpos() {
    use crate::diseno::{Sel, Sel3};
    let mut a = app_diseno();
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "18");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.verificar_cache());
    // Un bloque aparte sobre la placa (cuerpo 2).
    a.ejecutar(id::VER_CROQUIS);
    let lado = rectangulo(&mut a, 60, 20, 30, 20);
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "30");
    let f = a.diseno.centro_fusionar().unwrap();
    clic_en(&mut a, f);
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.verificar_cache());
    assert_eq!(a.diseno.cantidad_cuerpos(), 2);
    // Desde arriba: el centro del bloque es del cuerpo 2.
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let g0 = a.diseno.generacion_solido();
    let p = a.diseno.punto_en_pantalla_3d(Punto2::de_enteros(75, 30));
    let cara = a.diseno.cara_en(p);
    assert_eq!(cara >> 28, 1, "{cara:x}");
    let px = |pant: &mut Pantalla_| pant.px[(p.y as u32 * W + p.x as u32) as usize];
    let antes = px(&mut pant);
    // Color del cuerpo: cambia el píxel, no se rearma el sólido ni cambia qué cara se ve.
    clic_en(&mut a, p);
    assert!(matches!(a.diseno.seleccion_3d(), [Sel3::Cara(_)]));
    a.ejecutar(id::COLOR_CUERPO);
    a.evento(&Evento::MouseMove(Point2D::new(a.area_lienzo().x + 3, a.area_lienzo().y + 3)));
    a.dibujar(&pant.s(), 0);
    assert_ne!(px(&mut pant), antes, "cambió el color");
    assert_eq!(a.diseno.cara_en(p), cara);
    assert_eq!(a.diseno.generacion_solido(), g0, "un cambio de color no rearma el sólido");
    // Mover la cámara tampoco.
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    assert_eq!(a.diseno.generacion_solido(), g0);
    // Ocultar el cuerpo 2: desde arriba se ve la placa (cuerpo 1) en ese lugar.
    a.ejecutar(id::SUPERIOR);
    a.dibujar(&pant.s(), 0);
    clic_en(&mut a, p);
    a.ejecutar(id::OCULTAR_CUERPO);
    a.dibujar(&pant.s(), 0);
    assert_eq!(a.diseno.cara_en(p) >> 28, 0, "ahora se ve la placa: {:x}", a.diseno.cara_en(p));
    assert_eq!(a.diseno.generacion_solido(), g0);
    // Guardar y abrir: la apariencia vuelve.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    let s = String::from_utf8(texto.clone()).unwrap();
    assert!(s.contains("\napariencia 1 ") && s.contains(" oculto\n"), "{s}");
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap();
    assert_eq!(b.diseno.apariencias[1], a.diseno.apariencias[1]);
    // Mostrar todos; una edición sí rearma el sólido (y la caché sigue bien), y deshacer también.
    a.ejecutar(id::MOSTRAR_CUERPOS);
    assert!(!a.diseno.apariencias[1].oculto);
    a.ejecutar(id::VER_CROQUIS);
    let c = &a.diseno.croquis;
    let circ_c = c.vivos_entidades().count();
    circulo_extruido(&mut a, 20, 30, "10", "n", None);
    assert!(a.diseno.generacion_solido() > g0);
    assert!(a.diseno.verificar_cache());
    a.ejecutar(id::VER_CROQUIS);
    let g1 = a.diseno.generacion_solido();
    assert!(a.diseno.deshacer());
    assert!(a.diseno.generacion_solido() > g1, "deshacer avisa el cambio");
    assert!(a.diseno.verificar_cache());
    assert!(a.diseno.croquis.vivos_entidades().count() <= circ_c + 1);
}

/// App con memoria para leer piezas, en el heap (los tests tienen poca pila).
fn app_con_piezas() -> std::boxed::Box<App<'static>> {
    let mut m = memoria();
    m.pieza_aux = reserva(vec![0u8; crate::diseno::bytes_memoria()]);
    let mut a = std::boxed::Box::new(App::nueva(W, H, Config::default(), m, None, 0));
    a.evento(&Evento::TeclaPresionada(codigo::ESPACIO));
    a.evento(&Evento::TeclaLiberada(codigo::ESPACIO));
    a
}

/// Guarda una pieza armada con `armar` en `ruta`.
#[inline(never)]
fn guardar_pieza_en(ruta: &str, armar: &dyn Fn(&mut App)) {
    let mut a = app_diseno();
    armar(&mut a);
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    std::fs::write(ruta, texto).unwrap();
}

/// Arma el ensamblaje placa + perno, lo prueba y lo guarda; devuelve sus propiedades.
#[inline(never)]
fn ensamblaje_armar(t: &Tmp, ruta: &str) -> PropEns {
    use core::f64::consts::PI;
    use motor::q64::Punto3;
    let mut a = app_con_piezas();
    assert!(a.insertar_componente(t.ruta("placa.croquis").as_bytes()), "{:?}", a.texto_modal());
    assert!(a.insertar_componente(t.ruta("perno.croquis").as_bytes()), "{:?}", a.texto_modal());
    assert_eq!(a.modo(), Modo::Ensamble);
    let nombres: Vec<_> = a.ensamble.componentes().iter().map(|c| String::from(c.nombre.como_str())).collect();
    assert_eq!(nombres, ["placa", "perno"]);
    assert!(a.ensamble.componentes()[1].posicion[0] > Q64::de_entero(100), "el segundo va a la derecha");
    // El perno parado en el medio de la placa (su capa de transformación).
    a.ensamble.colocar(1, [Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(18)], [Q64::CERO; 3]);
    let area_perno = 0.5 * 60.0 * 25.0 * (2.0 * PI / 60.0).sin();
    let (v1, v2) = (108_000.0, area_perno * 40.0);
    let p = a.ensamble.propiedades_f(0.0079).map(|(volumen, masa, centro, _)| PropEns { volumen, masa, centro }).unwrap();
    assert!((p.volumen - (v1 + v2)).abs() < (v1 + v2) * 2e-3, "{p:?}");
    let zc = (9.0 * v1 + 38.0 * v2) / (v1 + v2);
    assert!((p.centro[0] - 50.0).abs() < 0.1 && (p.centro[1] - 30.0).abs() < 0.1 && (p.centro[2] - zc).abs() < 0.1, "{p:?} (z esperada {zc})");
    // Girado 90° en X: el eje del perno queda a lo largo de −Y.
    a.ensamble.colocar(1, [Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(18)], [Q64::de_entero(90), Q64::CERO, Q64::CERO]);
    let p2 = a.ensamble.propiedades_f(0.0079).map(|(volumen, masa, centro, _)| PropEns { volumen, masa, centro }).unwrap();
    let yc = (30.0 * v1 + 10.0 * v2) / (v1 + v2);
    assert!((p2.centro[1] - yc).abs() < 0.1 && (p2.centro[2] - (9.0 * v1 + 18.0 * v2) / (v1 + v2)).abs() < 0.1, "{p2:?}");
    // Vista: desde arriba, un clic sobre el perno lo elige; sobre la placa, la placa.
    a.ensamble.colocar(1, [Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(18)], [Q64::CERO; 3]);
    a.ejecutar(id::SUPERIOR);
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let l = a.ensamble.lienzo();
    let (x, y) = a.ensamble.camara.proyectar(Punto3::new(Q64::de_entero(50), Q64::de_entero(30), Q64::de_entero(58)), l);
    clic_en(&mut a, Point2D::new(x as i32, y as i32));
    assert_eq!(a.ensamble.elegido(), Some(1));
    let (x, y) = a.ensamble.camara.proyectar(Punto3::new(Q64::de_entero(10), Q64::de_entero(10), Q64::de_entero(18)), l);
    clic_en(&mut a, Point2D::new(x as i32, y as i32));
    assert_eq!(a.ensamble.elegido(), Some(0), "la placa");
    // Guardar.
    assert!(a.guardar_ensamble_en(ruta.as_bytes()));
    let texto = std::fs::read_to_string(ruta).unwrap();
    assert!(texto.contains("componente 50 30 18 0 0 0 ") && texto.contains("perno.croquis"), "{texto}");
    p
}

#[test]
fn ensamblaje_de_dos_piezas() {
    use crate::diseno::Sel;
    let t = Tmp::nueva("ensamble");
    // Dos piezas: una placa 100×60×18 y un perno Ø10×40 con el centro en el origen.
    guardar_pieza_en(&t.ruta("placa.croquis"), &|a| {
        let lado = rectangulo(a, 0, 0, 100, 60);
        a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
        escribir(a, "b");
        borrar_campo(a);
        escribir(a, "18");
        tecla(a, codigo::ENTER);
    });
    guardar_pieza_en(&t.ruta("perno.croquis"), &|a| circulo_extruido(a, 0, 0, "10", "b", Some("40")));
    let ruta = t.ruta("conjunto.ensamble");
    let p = ensamblaje_armar(&t, &ruta);
    // Abrir el ensamblaje guardado: las mismas propiedades.
    let mut b = app_con_piezas();
    assert!(b.abrir_ensamble(ruta.as_bytes()), "{:?}", b.texto_modal());
    assert_eq!(b.ensamble.componentes().len(), 2);
    let p3 = b.ensamble.propiedades_f(0.0079).map(|(volumen, masa, centro, _)| PropEns { volumen, masa, centro }).unwrap();
    assert!((p3.centro[2] - p.centro[2]).abs() < 1e-6 && (p3.masa - p.masa).abs() < 1e-6);
}

#[derive(Debug)]
struct PropEns {
    volumen: f64,
    masa: f64,
    centro: [f64; 3],
}

/// Arma, relaciona y guarda el ensamblaje de las relaciones; devuelve los marcos.
#[inline(never)]
fn relaciones_armar(t: &Tmp, ruta: &str) -> [crate::masa::Marco; 3] {
    use crate::ensamble::TipoRelacion as T;
    let mut a = app_con_piezas();
    assert!(a.insertar_componente(t.ruta("placa.croquis").as_bytes()), "{:?}", a.texto_modal());
    assert!(a.insertar_componente(t.ruta("perno.croquis").as_bytes()), "{:?}", a.texto_modal());
    assert!(a.insertar_componente(t.ruta("placa.croquis").as_bytes()), "{:?}", a.texto_modal());
    // El perno empieza en cualquier lado y girado.
    a.ensamble.colocar(1, [Q64::de_entero(120), Q64::de_entero(10), Q64::de_entero(5)], [Q64::de_entero(90), Q64::CERO, Q64::de_entero(30)]);
    let e = &a.ensamble;
    let (agujero, perno) = (e.cara_cilindrica(0).expect("agujero"), e.cara_cilindrica(1).expect("perno"));
    let abajo_placa = e.cara_plana(0, q3f([0.0, 0.0, -1.0])).expect("cara de abajo de la placa");
    assert!(a.ensamble.agregar_relacion(T::Concentrica, Q64::CERO, agujero, perno), "{}", a.ensamble.aviso());
    // Ya vertical: la tapa de abajo del perno, al ras de la de abajo de la placa.
    let abajo_perno = a.ensamble.cara_plana(1, q3f([0.0, 0.0, -1.0])).expect("tapa de abajo del perno");
    assert!(a.ensamble.agregar_relacion(T::Coincidente, Q64::CERO, abajo_placa, abajo_perno), "{}", a.ensamble.aviso());
    // La segunda placa: concéntrica, apoyada arriba de la primera y girada 45°.
    let e = &a.ensamble;
    let (agujero2, abajo2) = (e.cara_cilindrica(2).unwrap(), e.cara_plana(2, q3f([0.0, 0.0, -1.0])).unwrap());
    let arriba1 = e.cara_plana(0, q3f([0.0, 0.0, 1.0])).unwrap();
    assert!(a.ensamble.agregar_relacion(T::Concentrica, Q64::CERO, agujero, agujero2));
    assert!(a.ensamble.agregar_relacion(T::Coincidente, Q64::CERO, arriba1, abajo2));
    let (frente1, frente2) = (a.ensamble.cara_plana(0, q3f([0.0, -1.0, 0.0])).unwrap(), a.ensamble.cara_plana(2, q3f([0.0, -1.0, 0.0])).unwrap());
    assert!(a.ensamble.agregar_relacion(T::Angulo, Q64::de_entero(45), frente1, frente2));
    assert_eq!(a.ensamble.relaciones().len(), 5);
    assert!(a.guardar_ensamble_en(ruta.as_bytes()));
    core::array::from_fn(|k| a.ensamble.componentes()[k].marco())
}

#[test]
fn relaciones_de_posicion_en_el_ensamblaje() {
    use crate::diseno::Sel;
    let t = Tmp::nueva("relaciones");
    // Placa 100×60×18 con un agujero Ø10 pasante en (30, 30); perno Ø10×40 con el centro en el origen.
    guardar_pieza_en(&t.ruta("placa.croquis"), &|a| {
        let lado = rectangulo(a, 0, 0, 100, 60);
        a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
        escribir(a, "b");
        borrar_campo(a);
        escribir(a, "18");
        tecla(a, codigo::ENTER);
        a.ejecutar(id::VER_CROQUIS);
        circulo_extruido(a, 30, 30, "10", "n", None);
    });
    guardar_pieza_en(&t.ruta("perno.croquis"), &|a| circulo_extruido(a, 0, 0, "10", "b", Some("40")));
    let ruta = t.ruta("conjunto.ensamble");
    let m = relaciones_armar(&t, &ruta);
    let cerca = |a: Q64, b: f64| (fq(a) - b).abs() < 1e-3;
    // Perno: vertical, en el eje del agujero, desde z = 0.
    let pm = m[1];
    assert!(cerca(pm.w[2].abs(), 1.0), "eje vertical: {:?}", pm.w);
    assert!(cerca(pm.o[0], 30.0) && cerca(pm.o[1], 30.0) && cerca(pm.o[2], if pm.w[2] > Q64::CERO { 0.0 } else { 40.0 }), "{:?}", pm.o);
    // Segunda placa: arriba de la primera (z = 18), girada 45° alrededor del eje del agujero.
    let p2 = m[2];
    assert!(cerca(p2.w[2], 1.0) && cerca(p2.o[2], 18.0), "{:?}", p2);
    assert!(cerca(p2.u[0].abs(), core::f64::consts::FRAC_1_SQRT_2) && cerca(p2.u[1].abs(), core::f64::consts::FRAC_1_SQRT_2), "girada 45°: {:?}", p2.u);
    // El agujero de la segunda sigue sobre el de la primera: (30,30) local va a (30,30) del mundo.
    let ag = p2.punto3(q3f([30.0, 30.0, 0.0]));
    assert!(cerca(ag[0], 30.0) && cerca(ag[1], 30.0), "{ag:?}");
    // Abrir el ensamblaje guardado: las relaciones vuelven y dejan todo igual.
    let mut b = app_con_piezas();
    assert!(b.abrir_ensamble(ruta.as_bytes()), "{:?}", b.texto_modal());
    assert_eq!(b.ensamble.relaciones().len(), 5);
    for k in 0..3 {
        let (x, y) = (m[k], b.ensamble.componentes()[k].marco());
        for e in 0..3 {
            assert!(cerca(x.o[e], fq(y.o[e])) && cerca(x.u[e], fq(y.u[e])) && cerca(x.w[e], fq(y.w[e])), "componente {k}: {x:?} vs {y:?}");
        }
    }
}

#[test]
fn en_el_ensamblaje_los_comandos_son_del_ensamblaje() {
    let mut a = app(Config::default());
    a.ejecutar(id::MODO_ENSAMBLE);
    a.ensamble.modificado = true;
    a.ejecutar(id::GUARDAR);
    assert!(matches!(a.modal, Modal::Dialogo(Proposito::GuardarEnsambleComo)));
    a.modal = Modal::Ninguno;
    for (accion, que) in [(id::NUEVO, "nuevo"), (id::ABRIR, "abrir"), (id::ABRIR_ENSAMBLE, "abrir ensamblaje"), (id::SALIR, "salir")] {
        a.ejecutar(accion);
        assert!(matches!(a.modal, Modal::Pregunta(_)), "{que} tiene que preguntar");
        a.modal = Modal::Ninguno;
    }
    assert!(!a.quiere_salir());
    let programa = a.editor.version();
    for accion in [id::DESHACER, id::REHACER, id::CORTAR, id::PEGAR] {
        a.ejecutar(accion);
    }
    assert_eq!(a.editor.version(), programa, "no toca el programa escondido");
}

#[test]
fn deshacer_incluye_dividir_y_cuerpo_aparte() {
    let mut a = app_diseno();
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "18");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::DIVIDIR);
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.cantidad_cuerpos(), 2);
    assert!(a.diseno.deshacer());
    assert_eq!(a.diseno.cantidad_cuerpos(), 1, "deshace solo la división");
    assert!(a.diseno.croquis.alturas_pieza().is_some(), "la extrusión sigue");
    assert!(a.diseno.rehacer());
    assert_eq!(a.diseno.cantidad_cuerpos(), 2);
    assert!(a.diseno.deshacer() && a.diseno.deshacer());
    assert_eq!(a.diseno.cantidad_cuerpos(), 0, "un paso más: la extrusión");
    assert!(a.diseno.verificar_cache());
}




/// Corre el programa generado sobre el bloque y lo compara con el sólido exacto
/// del diseño, visto desde la cara del proceso. Devuelve lo que salió mal.
#[inline(never)]
/// `recorrer` con la tabla de radios de compensación (D0, D1, …).
fn recorrer_con_radios(texto: &[u8], radios: &[Q64], mut f: impl FnMut(&cam_biblioteca::trayectoria::Movimiento)) {
    use cam_biblioteca::gcode::Lineas;
    use cam_biblioteca::trayectoria::Interprete;
    let mut it = Interprete::nuevo(motor::q64::Punto3::ORIGEN, Q64::de_fraccion(1, 100)).con_radios(radios);
    for l in Lineas::nuevo(texto) {
        if let Some(m) = it.procesar(&l.unwrap()).unwrap() {
            f(&m);
            while let Some(m) = it.siguiente() {
                f(&m);
            }
        }
    }
    it.fin().unwrap();
    while let Some(m) = it.siguiente() {
        f(&m);
    }
}

fn programa_contra_la_pieza(a: &App) -> String {
    use cam_biblioteca::herramienta::TipoPunta;
    use cam_biblioteca::trayectoria::TipoMovimiento;
    const CELDA: f64 = 0.7;
    const TOL: f64 = 0.04;
    let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
    let cara = a.proceso.setup.cara;
    let e = crate::diseno::Diseno::ejes_cara(cara);
    let (lo, hi) = a.diseno.caja_maquina(cara).unwrap();
    let (lo, hi) = (lo.map(fq), hi.map(fq));
    let corrido = a.proceso.desplazamiento();
    let (cx, cy) = (f(corrido.x), f(corrido.y));
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let (nx, ny) = ((w / CELDA) as usize, (h / CELDA) as usize);
    // Desfasado de la grilla del mapa a propósito.
    let centro = |i: usize, j: usize| (0.037 + i as f64 * CELDA, 0.059 + j as f64 * CELDA);
    let pieza: Vec<f64> = a.diseno.con_solido(|s| {
        (0..nx * ny)
            .map(|k| {
                let (x, y) = centro(k % nx, k / nx);
                let (u, v) = (qf(x + lo[0]), qf(y + lo[1]));
                let o = [u * e[0][0] + v * e[1][0], u * e[0][1] + v * e[1][1], u * e[0][2] + v * e[1][2]];
                s.altura_recta(o, e[2]).map_or(f64::NEG_INFINITY, |t| fq(t) - hi[2])
            })
            .collect()
    });
    let mut stock = vec![0f64; nx * ny];
    let texto = a.editor.texto();
    let g = core::str::from_utf8(texto).unwrap();
    let mut herramienta_de = vec![1u32];
    let mut t = 1;
    for l in g.lines() {
        if l.starts_with('T') && l.ends_with(" M6") {
            t = l[1..l.len() - 3].parse().unwrap();
        }
        herramienta_de.push(t);
    }
    let (mut mal, mut n_mal) = (String::new(), 0);
    // Como la máquina: con la tabla de radios del control (G41/G42).
    recorrer_con_radios(texto, &a.radios, |m| {
        let h = a.biblioteca.buscar(herramienta_de[m.linea as usize]).unwrap();
        let r = f(h.herramienta.diametro) * 0.5;
        let bola = matches!(h.herramienta.tipo_punta, TipoPunta::Esferica { .. });
        let rapido = m.tipo == TipoMovimiento::Rapido;
        let pasos = (f(m.longitud) / 0.2) as usize + 1;
        let (mut choque, mut mordida) = (0f64, 0f64);
        for k in 0..=pasos {
            let p = m.tramo.evaluar(Q64((k as f64 / pasos as f64 * 18_446_744_073_709_551_616.0) as i128));
            let (px, py, pz) = (f(p.x) - cx, f(p.y) - cy, f(p.z));
            if pz > 0.0 {
                continue;
            }
            let rango = |v: f64, n: usize| (((v - r) / CELDA).max(0.0) as usize, (((v + r) / CELDA + 1.0).max(0.0) as usize).min(n));
            let ((i0, i1), (j0, j1)) = (rango(px, nx), rango(py, ny));
            for j in j0..j1 {
                for i in i0..i1 {
                    let (x, y) = centro(i, j);
                    let d2 = (x - px) * (x - px) + (y - py) * (y - py);
                    if d2 > r * r {
                        continue;
                    }
                    let punta = pz + if bola { r - (r * r - d2).sqrt() } else { 0.0 };
                    let q = j * nx + i;
                    if d2 < (r - TOL) * (r - TOL) {
                        if rapido {
                            choque = choque.max(stock[q] - punta);
                        } else {
                            mordida = mordida.max(pieza[q] - punta);
                        }
                    }
                    if !rapido {
                        stock[q] = stock[q].min(punta);
                    }
                }
            }
        }
        if choque > TOL || mordida > TOL {
            if n_mal == 0 {
                mal = std::format!("línea {} ({}): rápido en material {choque:.3}, mordida {mordida:.3}", m.linea, g.lines().nth(m.linea as usize - 1).unwrap_or(""));
            }
            n_mal += 1;
        }
    });
    if n_mal > 0 { std::format!("{n_mal} movimientos malos; {mal}") } else { String::new() }
}

#[test]
fn el_programa_25d_de_la_app_contra_la_pieza_exacta() {
    use cam_biblioteca::proceso::Origen;
    for origen in [Origen::Esquina, Origen::Centro] {
        let mut a = app_diseno();
        a.cargar_herramientas(None);
        let lado = rectangulo(&mut a, -30, -20, 90, 60);
        a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
        escribir(&mut a, "b");
        tecla(&mut a, codigo::ENTER);
        a.ejecutar(id::VISTA_3D); // al croquis
        circulo_extruido(&mut a, 0, 10, "16", "n", None);
        tecla(&mut a, codigo::ESC);
        circulo_extruido(&mut a, 35, 10, "24", "n", Some("5"));
        assert!(a.diseno.con_solido(|s| s.n_prismas) >= 3, "pieza con agujero y rebaje: {}", a.diseno.aviso());
        a.ejecutar(id::MECANIZAR);
        a.modal = Modal::Ninguno;
        assert!(!a.diseno.necesita_3d() && a.proceso.operaciones.len() == 3, "{:?}", a.proceso.operaciones.len());
        a.proceso.setup.origen = origen;
        assert!(a.generar_programa(), "{:?}", a.texto_modal());
        let mal = programa_contra_la_pieza(&a);
        assert!(mal.is_empty(), "cero {origen:?}: {mal}");
    }
}


/// Placa 80×50 con un rebaje, mecanizada y con el programa generado.
#[inline(never)]
fn app_con_programa() -> std::boxed::Box<App<'static>> {
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    let lado = rectangulo(&mut a, 0, 0, 80, 50);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::VISTA_3D); // al croquis
    circulo_extruido(&mut a, 40, 25, "20", "n", Some("5"));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a
}

#[test]
fn material_el_programa_generado_no_choca_y_se_ve_cortado() {
    let mut a = app_con_programa();
    assert!(a.sim.compara_con_pieza(), "compara con la pieza del diseño");
    for boton in [id::VER_MATERIAL, id::VERIFICAR] {
        assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_SIMULACION, "al generar, el botón {boton} queda a la vista");
    }
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let z = |x, y| a.sim.altura(x, y).unwrap();
    assert!((z(40., 25.) + 5.).abs() < 0.01, "rebaje de 5: {}", z(40., 25.));
    let g = core::str::from_utf8(a.editor.texto()).unwrap();
    assert!(g.contains("(Vaciado") && !g.contains("Broca"), "un rebaje redondo no se hace con la broca");
    assert!(z(5., 5.).abs() < 0.01, "lo de arriba queda sin tocar");
}

#[test]
fn material_marca_los_choques_de_un_programa_editado() {
    let mut a = app_con_programa();
    // Le mete un rápido por el bloque y un corte donde va pieza entera.
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    let lineas = g.lines().count() as u32;
    let malo = g.replace("M30", "G0 X10 Y10\nG0 Z-3\nG0 Z5\nG0 X70 Y10\nG1 Z-2 F100\nG0 Z5\nM30");
    a.editor
        .cargar_desde(|buf| {
            buf[..malo.len()].copy_from_slice(malo.as_bytes());
            Ok::<usize, ()>(malo.len())
        })
        .unwrap();
    a.programa_cambiado(false);
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (1, 1), "{c:?}");
    assert!(c.primera_linea.unwrap() >= lineas - 2, "la línea del primero: {c:?}");
    // Se ve en rojo.
    let mut pant = Pantalla_::nueva();
    a.vista.camara.superior();
    a.dibujar(&pant.s(), 0);
    let rojos = pant.px.iter().filter(|&&p| (p >> 16 & 255) > 200 && (p >> 8 & 255) < 70 && (p & 255) < 70).count();
    assert!(rojos > 100, "píxeles rojos: {rojos}");
}

/// Les pone a todas las herramientas un porta de Ø30 × 40 con `voladizo`.
fn con_porta(a: &mut App, voladizo: i64) {
    let ts: Vec<u32> = a.biblioteca.iter().map(|f| f.numero_t).collect();
    for t in ts {
        let mut f = *a.biblioteca.buscar(t).unwrap();
        f.porta = Some(cam_biblioteca::biblioteca::Porta { diametro: Q64::de_entero(30), largo: Q64::de_entero(40), voladizo: Q64::de_entero(voladizo) });
        a.biblioteca.reemplazar(t, f).unwrap();
    }
}

#[test]
fn material_el_porta_choca_si_el_voladizo_no_alcanza() {
    let mut a = app_con_programa();
    // El rebaje tiene 5 de hondo: con 3 de voladizo el porta toca el borde del bloque.
    con_porta(&mut a, 3);
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert!(c.porta > 0 && c.rapidos == 0 && c.mordidas == 0, "{c:?}");
    assert!(c.primera_linea.is_some());
    assert_eq!(a.verificacion.unwrap().porta, c.porta, "la verificación lo guarda");
    // Con 20 de voladizo, no (y verificar arranca de cero: no queda nada de antes).
    con_porta(&mut a, 20);
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
}

#[test]
fn material_lo_que_quedo_sin_cortar_se_ve_en_azul() {
    let mut a = app_con_programa();
    a.ejecutar(id::VERIFICAR);
    let s = a.sim.sobrante().expect("hay pieza para comparar");
    assert!(s.area < Q64::de_entero(2), "el programa generado deja todo como el diseño: {s:?}");
    // Sin el vaciado: el rebaje redondo (Ø20, 5 de hondo) queda entero.
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    let corte = g.find("(Vaciado").unwrap();
    let malo = std::format!("{}M30\n", &g[..corte]);
    a.editor
        .cargar_desde(|buf| {
            buf[..malo.len()].copy_from_slice(malo.as_bytes());
            Ok::<usize, ()>(malo.len())
        })
        .unwrap();
    a.programa_cambiado(false);
    assert!(a.verificacion.is_none(), "otro programa: la verificación de antes no vale");
    a.ejecutar(id::VERIFICAR);
    let s = a.verificacion.unwrap().sobrante.unwrap();
    let pi_r2 = Q64::de_fraccion(31416, 100);
    assert!((s.area - pi_r2).abs() < Q64::de_entero(15), "≈ π·10²: {s:?}");
    assert!((s.alto - Q64::de_entero(5)).abs() < Q64::de_fraccion(1, 10), "{s:?}");
    // Azul en la vista.
    let mut pant = Pantalla_::nueva();
    a.vista.camara.superior();
    a.dibujar(&pant.s(), 0);
    let azules = pant.px.iter().filter(|&&p| (p & 255) > 180 && (p >> 16 & 255) < 110).count();
    assert!(azules > 100, "píxeles azules: {azules}");
}

#[test]
fn informe_y_hoja_de_setup() {
    let mut a = app_con_programa();
    a.ejecutar(id::INFORME);
    assert_eq!(a.modal, Modal::Informe);
    let h = String::from_utf8(a.hoja.texto().to_vec()).unwrap();
    for esta in ["HOJA DE SETUP", "Material: ", "Origen de trabajo: G54", "Corte:     X ", "HERRAMIENTAS (1)\nT1   Fresa plana 6", "OPERACIONES (2)\n 1  Vaciado", " 2  Contorno exterior", "AGUJEROS (0)", "Choques: ninguno.", "Sin cortar: "] {
        assert!(h.contains(esta), "falta «{esta}»:\n{h}");
    }
    assert!(!a.hoja.cortada());
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    if let Ok(dir) = std::env::var("CAPTURAS") {
        rustgraph_png::guardar_surface_png(&std::format!("{dir}/informe.png"), &pant.s()).ok();
    }
    // «Guardar hoja…» pide dónde, con el nombre del programa.
    let r = a.ventana_informe.rect_boton(true);
    clic_en(&mut a, r.centro());
    assert_eq!(a.modal, Modal::Dialogo(Proposito::GuardarHoja));
    assert_eq!(a.dialogo.nombre_escrito(), "pieza.hoja.txt", "sin archivo: «pieza.nc» → «pieza.hoja.txt»");
    // Se guarda tal cual.
    let tmp = Tmp::nueva("hoja");
    let ruta = tmp.ruta("pieza.hoja.txt");
    a.modal = Modal::Ninguno;
    a.guardar_hoja_en(ruta.as_bytes());
    assert_eq!(std::fs::read(&ruta).unwrap(), a.hoja.texto());
    assert!(a.texto_modal().unwrap_or("").contains("Hoja de setup guardada"), "{:?}", a.texto_modal());
    // Esc cierra la ventana.
    a.modal = Modal::Informe;
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.modal, Modal::Ninguno);
    // Sin programa, se dice.
    let mut b = app_diseno();
    b.ejecutar(id::INFORME);
    assert!(b.texto_modal().unwrap_or("").contains("No hay programa"), "{:?}", b.texto_modal());
}

#[test]
fn material_avanzar_de_a_poco_da_lo_mismo_que_de_una() {
    let mut a = app_con_programa();
    let total = a.vista.duracion_ms();
    let foto = |a: &App| -> Vec<f64> { (0..40 * 25).map(|k| a.sim.altura((k % 40) as f64 * 2. + 0.6, (k / 40) as f64 * 2. + 0.6).unwrap()).collect() };
    let mitad = total / 2;
    a.sim.llevar_a(a.editor.texto(), a.config.simulacion, &a.biblioteca, mitad, total);
    let de_una = foto(&a);
    a.sim.reiniciar();
    for k in 1..=97 {
        a.sim.llevar_a(a.editor.texto(), a.config.simulacion, &a.biblioteca, mitad * k / 97, total);
    }
    let de_a_poco = foto(&a);
    assert!(de_una.iter().zip(&de_a_poco).all(|(x, y)| x == y || (x - y).abs() < 0.01), "distinto");
    // Volver atrás: el bloque entero.
    a.sim.llevar_a(a.editor.texto(), a.config.simulacion, &a.biblioteca, 0, total);
    assert!(foto(&a).iter().all(|&z| z == 0.0));
}

#[test]
fn extruir_se_encuentra_sin_elegir_antes() {
    // Un solo contorno: lo toma solo.
    let mut a = app_diseno();
    rectangulo(&mut a, 0, 0, 80, 50);
    a.diseno.elegir_varios(&[]);
    escribir(&mut a, "b");
    assert!(a.diseno.escribiendo(), "pide la distancia: {}", a.diseno.aviso());
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.alturas_pieza(), Some((Q64::CERO, Q64::de_entero(18))));
    // El agujero que se dibuja después es el único sin extruir.
    a.ejecutar(id::VISTA_3D); // al croquis
    mover_mm(&mut a, 40, 25);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 25);
    clic_mm(&mut a, 48, 25);
    tecla(&mut a, codigo::ESC);
    a.diseno.elegir_varios(&[]);
    escribir(&mut a, "n");
    assert!(a.diseno.escribiendo(), "corta el único libre: {}", a.diseno.aviso());
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.n_extrusiones, 2);

    // Varios: espera el clic adentro del área y sigue.
    let mut a = app_diseno();
    rectangulo(&mut a, 0, 0, 40, 30);
    rectangulo(&mut a, 50, 0, 40, 30);
    a.diseno.elegir_varios(&[]);
    a.ejecutar(id::EXTRUIR);
    assert!(!a.diseno.escribiendo());
    let (t, error) = a.diseno.indicacion();
    assert!(t.contains("clic") && !error, "guía, no es un error: {t}");
    clic_mm(&mut a, 70, 15);
    assert!(a.diseno.escribiendo(), "con el clic sigue: {}", a.diseno.aviso());
    assert!(!a.diseno.indicacion().0.contains("Contorno cerrado elegido"), "la pista sobra si ya pide la distancia");
    assert!(a.diseno.indicacion().0.contains("escribí la distancia"), "la barra dice qué escribir: {}", a.diseno.indicacion().0);
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.n_extrusiones, 1);

    // Esc lo cancela: el clic siguiente solo elige, y dice qué se puede hacer.
    a.ejecutar(id::VISTA_3D);
    rectangulo(&mut a, 0, 40, 40, 30);
    a.diseno.elegir_varios(&[]);
    a.ejecutar(id::CORTAR_EXTRUSION);
    tecla(&mut a, codigo::ESC);
    clic_mm(&mut a, 20, 15);
    assert!(!a.diseno.escribiendo());
    assert!(a.diseno.indicacion().0.contains("Extruir"), "{}", a.diseno.indicacion().0);

    // El botón derecho lo ofrece sin nada elegido.
    a.diseno.elegir_varios(&[]);
    let mut hay = false;
    crate::contextual::ordenes_con(a.diseno.contexto().0, |o| hay |= o.texto == "Extruir saliente");
    assert!(hay, "botón derecho");

    // Sin nada cerrado: dice qué falta.
    let mut a = app_diseno();
    a.ejecutar(id::EXTRUIR);
    let (t, error) = a.diseno.indicacion();
    assert!(error && t.contains("cerrado"), "{t}");
}

/// Placa de 18 con `n` círculos, por DXF (como llega un dibujo de agujeros).
#[inline(never)]
fn placa_con_circulos(n: i64, columnas: i64, d: i64) -> (std::boxed::Box<App<'static>>, Vec<u16>) {
    let mut a = app_diseno();
    a.cargar_herramientas(None);
    let paso = d + 6;
    let (w, h) = (columnas * paso + 10, (n + columnas - 1) / columnas * paso + 10);
    let mut t = String::from("  0\nSECTION\n  2\nENTITIES\n");
    let m = [(0, 0), (w, 0), (w, h), (0, h)];
    for k in 0..4 {
        let (p, q) = (m[k], m[(k + 1) % 4]);
        t += &std::format!("  0\nLINE\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", p.0, p.1, q.0, q.1);
    }
    for k in 0..n {
        let (x, y) = (5 + paso / 2 + (k % columnas) * paso, 5 + paso / 2 + (k / columnas) * paso);
        t += &std::format!("  0\nCIRCLE\n 10\n{x}\n 20\n{y}\n 40\n{}\n", d as f64 / 2.0);
    }
    t += "  0\nENDSEC\n  0\nEOF\n";
    a.diseno.importar_dxf(t.as_bytes()).unwrap();
    let c = &a.diseno.croquis;
    let lado = c.vivos_entidades().find(|&e| c.extremos(e).is_some()).unwrap();
    let circulos: Vec<u16> = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Circulo { .. })).collect();
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    tecla(&mut a, codigo::ENTER);
    a.diseno.fijar_3d(false);
    (a, circulos)
}

#[test]
fn cien_agujeros_de_una_se_cortan_todos() {
    let (mut a, circulos) = placa_con_circulos(100, 10, 8);
    let lleno = a.diseno.propiedades_f().unwrap().volumen;
    let sel: Vec<crate::diseno::Sel> = circulos.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
    a.diseno.elegir_varios(&sel);
    escribir(&mut a, "n");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.croquis.n_extrusiones, 101, "{}", a.diseno.aviso());
    assert_eq!(a.diseno.con_solido(|s| s.n_prismas), 101, "el sólido los tiene a todos");
    // Cada uno es un hueco de lado a lado, también el último.
    for &e in &circulos {
        let Forma::Circulo { c: centro, .. } = a.diseno.croquis.forma(e) else { panic!() };
        let p = a.diseno.croquis.p(centro);
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        let _ = f;
        assert!(a.diseno.con_solido(|s| s.altura_columna(p.x, p.y).is_none()), "falta el agujero en {p:?}");
    }
    let quitado = lleno - a.diseno.propiedades_f().unwrap().volumen;
    let uno = core::f64::consts::PI * 16.0 * 18.0;
    assert!((quitado - 100.0 * uno).abs() < 100.0 * uno * 0.02, "quitó {quitado}");
    // Y llegan al programa, que no muerde la pieza.
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    for &e in &circulos {
        let Forma::Circulo { c: centro, r } = a.diseno.croquis.forma(e) else { panic!() };
        let p = a.diseno.croquis.p(centro);
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        // Cerca de la pared: el del medio puede quedar como tapón.
        let z = a.sim.altura(f(p.x) + f(r) - 1.0, f(p.y)).unwrap();
        assert!(z < -17.9, "el programa no cortó el agujero en {p:?}: {z}");
    }
}

#[test]
fn veinte_profundidades_distintas_se_mecanizan_todas() {
    let (mut a, circulos) = placa_con_circulos(20, 5, 14);
    for (k, &e) in circulos.iter().enumerate() {
        a.diseno.fijar_3d(false);
        a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(e)]);
        assert!(a.diseno.extruir(croquis::extrusion::TipoExtrusion::Corte, croquis::extrusion::Direccion::Positiva, Q64::de_fraccion(2 + k as i64, 2)), "{}", a.diseno.aviso());
    }
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    // Los veinte rebajes y el contorno.
    assert_eq!(a.proceso.operaciones.len(), 21);
    use cam_biblioteca::proceso::{Profundidad, TipoOperacion};
    for k in 0..20i64 {
        let d = Q64::de_fraccion(2 + k, 2);
        assert!(
            a.proceso.operaciones.iter().any(|o| o.tipo == TipoOperacion::Vaciado && o.profundidad == Profundidad::Fija(d)),
            "falta el rebaje de {d:?}"
        );
    }
}

#[test]
fn una_pieza_que_no_entra_avisa_y_no_se_genera() {
    let (mut a, circulos) = placa_con_circulos(17, 6, 8);
    // Cada círculo, un cuerpo aparte: con la placa son 18 (entran 16).
    for &e in &circulos {
        a.diseno.fijar_3d(false);
        a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(e)]);
        escribir(&mut a, "b");
        let casilla = a.diseno.centro_fusionar_publico().expect("la casilla Fusionar resultado");
        clic_en(&mut a, casilla);
        tecla(&mut a, codigo::ENTER);
    }
    let motivo = a.diseno.pieza_incompleta().expect("se pasa de cuerpos y lo sabe");
    assert!(motivo.contains("16 cuerpos"), "{motivo}");
    assert_eq!(a.diseno.cantidad_cuerpos(), crate::masa::MAX_CUERPOS, "el árbol no lista cuerpos que no existen (las máscaras son de 16 bits)");
    assert_eq!(a.diseno.indicacion(), (motivo, true));
    a.ejecutar(id::MECANIZAR);
    assert!(matches!(a.modal, Modal::Mensaje { error: true }), "no mecaniza a medias");
}


// ── El trabajo: material, sketchs y maquinados (etapa 1) ────────────────

use crate::diseno::Bloque;
use cam_biblioteca::proceso::CaraMecanizado;
use croquis::extrusion::{Direccion, TipoExtrusion};

/// App con un bloque de ese tamaño, sin la ficha abierta.
#[inline(never)]
fn app_trabajo(largo: i64, ancho: i64, espesor: i64) -> std::boxed::Box<App<'static>> {
    let mut a = app(Config::default());
    a.fijar_modo(Modo::Diseno);
    a.cargar_herramientas(None);
    a.diseno.terminar();
    a.diseno.nuevo_trabajo(Bloque { tipo: 0, largo: Q64::de_entero(largo), ancho: Q64::de_entero(ancho), espesor: Q64::de_entero(espesor) });
    a
}

/// Un círculo en el sketch donde se está.
fn circulo_en_sketch(a: &mut App, x: i64, y: i64, r: i64) -> u16 {
    let c = &mut *a.diseno.croquis;
    let p = c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
    c.agregar_circulo(p, Q64::de_entero(r), 0).unwrap()
}

fn rect_en_sketch(a: &mut App, x0: i64, y0: i64, x1: i64, y1: i64) -> u16 {
    let c = &mut *a.diseno.croquis;
    let p = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| c.agregar_punto(Punto2::de_enteros(x, y)).unwrap());
    let l: Vec<u16> = (0..4).map(|k| c.agregar_linea(p[k], p[(k + 1) % 4], 0).unwrap()).collect();
    l[0]
}

/// Maquina esos contornos del sketch y vuelve a entrar.
fn maquinar(a: &mut App, e: &[u16], tipo: TipoExtrusion, d: i64) -> bool {
    let sel: Vec<crate::diseno::Sel> = e.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
    a.diseno.elegir_varios(&sel);
    let ok = a.diseno.extruir(tipo, Direccion::Negativa, Q64::de_entero(d));
    a.diseno.fijar_3d(false);
    ok
}

/// ¿Hay material en el punto?
fn hay_material(a: &App, p: [f64; 3]) -> bool {
    a.diseno.con_solido(|s| {
        let mut dentro = Vec::new();
        let mut tr = [(crate::masa::Extremo { t: Q64::CERO, cara: 0 }, crate::masa::Extremo { t: Q64::CERO, cara: 0 }); 64];
        // Una recta que no es paralela a nada, por el punto.
        let d = q3f([0.013, 0.029, 0.9994]);
        for i in 0..s.n_prismas {
            let n = s.tramos_recta(i, q3f(p), d, &mut tr).unwrap();
            if tr[..n].iter().any(|(e, f)| e.t <= Q64::CERO && Q64::CERO < f.t) {
                dentro.push(i as u16);
            }
        }
        s.en_cuerpo(0, &dentro)
    })
}

#[test]
fn arranca_con_el_material_y_sin_planos() {
    let mut a = app(Config::default());
    a.fijar_modo(Modo::Diseno);
    let b = a.diseno.bloque().expect("arranca con material");
    assert_eq!((b.largo, b.ancho, b.espesor), (Q64::de_entero(300), Q64::de_entero(200), Q64::de_entero(18)));
    assert!(a.diseno.vista_3d() && a.diseno.en_comando(), "el bloque a la vista y la ficha abierta");
    assert_eq!(a.diseno.con_solido(|s| s.n_prismas), 1);
    // El material se elige de la lista (Aluminio es el séptimo).
    let m = a.diseno.centro_material().expect("la ficha tiene la lista de los materiales");
    clic_en(&mut a, m);
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/ficha_material.png"), &pant.s()).ok();
    }
    let o = a.diseno.centro_opcion(6).expect("la lista se abrió");
    clic_en(&mut a, o);
    // Escribe las medidas: largo, Tab, ancho, Tab, espesor, Enter.
    for v in ["120", "80", "25"] {
        borrar_campo(&mut a);
        escribir(&mut a, v);
        if v == "25" { tecla(&mut a, codigo::ENTER) } else { tecla(&mut a, codigo::TAB) }
    }
    let b = a.diseno.bloque().unwrap();
    assert_eq!((b.largo, b.ancho, b.espesor), (Q64::de_entero(120), Q64::de_entero(80), Q64::de_entero(25)), "{}", a.diseno.aviso());
    let v = a.diseno.propiedades_f().unwrap().volumen;
    assert!((v - 240_000.0).abs() < 2400.0, "{v}");
    assert_eq!(b.tipo, 6, "el material elegido en la lista");
    assert!(a.diseno.centro_fila("Aluminio").is_some());
    assert!(a.diseno.centro_fila("Nuevo sketch…").is_some());
    for nombre in ["Origen", "Plano Superior", "Plano Frontal", "Plano Lateral"] {
        assert!(a.diseno.centro_fila(nombre).is_none(), "{nombre} en el árbol");
    }
    // En la cinta no hay planos, restricciones, ensamblaje ni extruir saliente.
    for p in crate::cinta::PESTANAS {
        assert!(p.titulo != "Ensamblaje");
        for b in p.grupos.iter().flat_map(|g| g.botones.iter()) {
            for malo in ["Plano", "Extruir", "Horizontal", "Paralela", "Tangente", "Igual", "Fijar", "Combinar", "Dividir"] {
                assert!(!b.texto.starts_with(malo), "{} está en la cinta", b.texto);
            }
        }
    }
    // F7 ya no lleva al ensamblaje.
    tecla(&mut a, 65);
    assert_eq!(a.modo(), Modo::Diseno);
}

#[test]
fn sketch_con_clics_de_la_cara_al_agujero() {
    use crate::cinta::Comando;
    use crate::diseno::Accion;
    let mut a = app_trabajo(120, 80, 20);
    let mut pant = Pantalla_::nueva();
    a.cinta.pestana = crate::cinta::PESTANA_MATERIAL;
    a.dibujar(&pant.s(), 0);
    let r = a.cinta.rect_comando(Comando::App(id::NUEVO_SKETCH)).expect("botón Sketch");
    clic_en(&mut a, r.centro());
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(60, 40, 20);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_SKETCH, "la cinta acompaña");
    assert_eq!(a.diseno.soporte(a.diseno.hoja()).o, motor::q64::Punto3::de_enteros(0, 0, 20), "cero en la esquina de la cara");
    mover_mm(&mut a, 40, 30);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 30);
    mover_mm(&mut a, 50, 30);
    escribir(&mut a, "20");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    a.diseno.elegir_varios(&[]);
    a.dibujar(&pant.s(), 0);
    let r = a.cinta.rect_comando(Comando::Diseno(Accion::CortarExtrusion)).expect("Cortar adentro a la vista en el sketch");
    clic_en(&mut a, r.centro());
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ENTER); // lo que propone: pasante
    assert!(a.diseno.vista_3d());
    assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_MAQUINADO);
    assert!(!hay_material(&a, [40., 30., 10.]) && hay_material(&a, [80., 30., 10.]));
    assert!(a.diseno.centro_fila("Sketch 1").is_some() && a.diseno.centro_fila("Agujero Ø20 pasante").is_some());
    // Del árbol, un clic: adentro de ese sketch, con su dibujo.
    let f = a.diseno.centro_fila("Sketch 1").unwrap();
    clic_en(&mut a, f);
    assert!(a.diseno.en_sketch());
    assert_eq!(dibujadas(&a.diseno.croquis), 1, "el agujero (las aristas de la cara son de construcción)");
    // Esc sale al bloque.
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.vista_3d());
}

#[test]
fn dibujar_desde_el_bloque_pide_la_cara() {
    let mut a = app_trabajo(120, 80, 20);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    escribir(&mut a, "r");
    assert!(a.diseno.vista_3d() && !a.diseno.en_sketch(), "sin cara no se dibuja");
    let p = a.diseno.punto_3d(60, 0, 10);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.herramienta, crate::diseno::Herramienta::Rectangulo, "sigue con lo que pidió");
    assert_eq!(a.diseno.soporte(a.diseno.hoja()).o, motor::q64::Punto3::de_enteros(0, 0, 0), "la del frente");
}

#[test]
fn el_cero_de_cada_cara_es_su_esquina() {
    use CaraMecanizado as C;
    // En cada cara un Ø8 en (15, 10), de 6 de hondo: dónde queda en el mundo.
    let casos = [
        (C::Arriba, [15., 10., 47.], [15., 10., 41.]),
        (C::Abajo, [15., 70., 3.], [15., 70., 9.]),
        (C::Frente, [15., 3., 10.], [15., 9., 10.]),
        (C::Atras, [105., 77., 10.], [105., 71., 10.]),
        (C::Izquierda, [3., 65., 10.], [9., 65., 10.]),
        (C::Derecha, [117., 15., 10.], [111., 15., 10.]),
    ];
    for (cara, hueco, lleno) in casos {
        let mut a = app_trabajo(120, 80, 50);
        assert!(hay_material(&a, hueco), "{cara:?}: el bloque está entero");
        assert!(a.diseno.sketch_en_bloque(cara));
        let e = circulo_en_sketch(&mut a, 15, 10, 4);
        assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 6), "{}", a.diseno.aviso());
        assert!(!hay_material(&a, hueco), "{cara:?}: falta el agujero");
        assert!(hay_material(&a, lleno), "{cara:?}: cortó de más");
    }
}

#[test]
fn editar_un_sketch_toca_solo_ese_y_lo_apoyado_lo_acompana() {
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let h1 = a.diseno.hoja();
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 8));
    // Sketch en el piso del rebaje, con los clics de siempre.
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::SUPERIOR);
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(40, 35, 22);
    clic_en(&mut a, p);
    a.ejecutar(id::CROQUIS_EN_CARA);
    let h2 = a.diseno.hoja();
    assert!(a.diseno.en_sketch() && h2 != h1, "{}", a.diseno.aviso());
    assert_eq!(a.diseno.soporte(h2).o, motor::q64::Punto3::de_enteros(0, 0, 22), "mismo cero, en el piso");
    let e = circulo_en_sketch(&mut a, 40, 35, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 4), "{}", a.diseno.aviso());
    assert!(!hay_material(&a, [40., 35., 19.]) && hay_material(&a, [40., 35., 16.]));
    // Otro, en el frente.
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let h3 = a.diseno.hoja();
    let e = circulo_en_sketch(&mut a, 100, 15, 4);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 10));
    let foto = |a: &App, h: usize| {
        let c = a.diseno.croquis_de_hoja(h);
        let puntos: Vec<Punto2> = c.puntos[..c.n_puntos].iter().map(|p| p.p).collect();
        (puntos, c.n_entidades, c.n_extrusiones)
    };
    let (antes2, antes3) = (foto(&a, h2), foto(&a, h3));
    // Se edita solo el primero: el rebaje pasa de 8 a 12.
    assert!(a.diseno.editar_sketch(h1));
    assert_eq!(a.diseno.hoja(), h1);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 12));
    assert_eq!((foto(&a, h2), foto(&a, h3)), (antes2, antes3), "los otros sketchs no se tocan");
    assert_eq!(a.diseno.soporte(h2).o, motor::q64::Punto3::de_enteros(0, 0, 18), "el del piso lo acompaña");
    assert!(!hay_material(&a, [40., 35., 15.]) && hay_material(&a, [40., 35., 12.]));
    assert!(!hay_material(&a, [100., 5., 15.]), "el del frente sigue");
    assert!(a.diseno.pieza_incompleta().is_none());
}

#[test]
fn sketch_en_la_pared_de_un_rebaje() {
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 20));
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    // La pared y = 60 del rebaje mira hacia la cámara.
    let p = a.diseno.punto_3d(40, 60, 25);
    clic_en(&mut a, p);
    a.ejecutar(id::CROQUIS_EN_CARA);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!((sp.o.y, sp.o.z), (Q64::de_entero(60), Q64::de_entero(10)), "cero abajo, en el piso: {sp:?}");
    assert_eq!(sp.v, motor::q64::Vector3::Z, "derecho: arriba es arriba");
    assert!(sp.w.y < Q64::CERO, "mira al hueco");
    let e = circulo_en_sketch(&mut a, 30, 10, 4);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 5), "{}", a.diseno.aviso());
    assert!(!hay_material(&a, [40., 62., 20.]) && hay_material(&a, [40., 67., 20.]), "un agujero de 5 hacia adentro de la pared");
    // Se mecaniza desde arriba, de costado: la figura en la trama de la pared, escrita en la de
    // la cara (u → X, v → Z, hacia adentro de la pared → +Y), plano XZ (G18).
    assert!(!a.diseno.necesita_3d());
    let h = a.diseno.hoja();
    let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
    let (cx, cz) = (f(sp.o.x + sp.u.x.mul(Q64::de_entero(30))), f(sp.o.z + Q64::de_entero(10)) - 30.0);
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let capa = std::format!("CORTE 5 H{h}");
    let op = *a.proceso.operaciones.iter().find(|o| o.capa.como_str() == capa).unwrap_or_else(|| panic!("falta {capa}"));
    assert!(op.trama.is_some());
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let g = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    let i = g.find("\nG18\n").expect("la pared en el plano XZ");
    let j = i + g[i..].find("\nG17\n").expect("y vuelve al XY");
    let num = |l: &str, c: char| l.split_whitespace().find(|p| p.starts_with(c)).and_then(|p| p[1..].parse::<f64>().ok());
    let mut cortes = 0;
    for l in g[i..j].lines().filter(|l| l.starts_with("G1 ") || l.starts_with("G2 ") || l.starts_with("G3 ")) {
        if let Some(y) = num(l, 'Y') {
            assert!((60.0 - 1e-6..=65.0 + 1e-6).contains(&y), "entra en la pared hasta 5: {l}");
        }
        if let (Some(x), Some(z)) = (num(l, 'X'), num(l, 'Z')) {
            cortes += 1;
            assert!((x - cx).abs() <= 1.0 + 1e-6 && (z - cz).abs() <= 1.0 + 1e-6, "dentro del agujero ({cx}, {cz}): {l}");
        }
    }
    assert!(cortes > 0, "{}", &g[i..j]);
    assert!(g[j..].contains("G0 Z5"), "arriba al terminar");
}

#[test]
fn pasante_sigue_pasante_si_cambia_el_material() {
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = circulo_en_sketch(&mut a, 30, 30, 5);
    let f = circulo_en_sketch(&mut a, 70, 30, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 18));
    assert!(maquinar(&mut a, &[f], TipoExtrusion::Corte, 7));
    let b = a.diseno.bloque().unwrap();
    a.diseno.cambiar_material(Bloque { espesor: Q64::de_entero(25), ..b });
    assert!(!hay_material(&a, [30., 30., 1.]), "el pasante atraviesa los 25");
    assert!(!hay_material(&a, [70., 30., 19.]) && hay_material(&a, [70., 30., 16.]), "el de 7 sigue de 7 desde arriba");
    assert!(a.diseno.deshacer());
    assert_eq!(a.diseno.bloque(), Some(b), "el material se deshace");
}

#[test]
fn deshacer_es_uno_solo_para_todo_el_trabajo() {
    let mut a = app_trabajo(120, 80, 30);
    let prismas = |a: &App| a.diseno.con_solido(|s| s.n_prismas);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let h1 = a.diseno.hoja();
    let e = circulo_en_sketch(&mut a, 30, 30, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 30));
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let h2 = a.diseno.hoja();
    let f = circulo_en_sketch(&mut a, 60, 15, 4);
    assert!(maquinar(&mut a, &[f], TipoExtrusion::Corte, 10));
    // Mirar los otros sketchs no es un cambio.
    assert!(a.diseno.editar_sketch(h1));
    assert!(a.diseno.editar_sketch(h2));
    assert!(a.diseno.editar_sketch(h1));
    assert_eq!(prismas(&a), 3);
    assert!(a.diseno.deshacer());
    assert_eq!((prismas(&a), a.diseno.hoja()), (2, h2), "deshace el último cambio, donde fue");
    assert!(a.diseno.deshacer()); // el sketch del frente
    assert_eq!(prismas(&a), 2);
    assert!(a.diseno.centro_fila("Sketch 2").is_none(), "y su sketch");
    assert!(a.diseno.deshacer());
    assert_eq!(prismas(&a), 1, "sigue hacia atrás en el otro sketch");
    for _ in 0..3 {
        assert!(a.diseno.rehacer());
    }
    assert_eq!(prismas(&a), 3);
    assert!(!a.diseno.rehacer());
}

#[test]
fn alrededor_recorta_dos_piezas_y_deja_el_relieve() {
    let mut a = app_trabajo(200, 100, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let p1 = rect_en_sketch(&mut a, 10, 10, 90, 90);
    let p2 = rect_en_sketch(&mut a, 110, 10, 190, 90);
    assert!(maquinar(&mut a, &[p1, p2], TipoExtrusion::Saliente, 18), "{}", a.diseno.aviso());
    assert!(hay_material(&a, [50., 50., 9.]) && hay_material(&a, [150., 50., 9.]), "quedan las dos piezas");
    assert!(!hay_material(&a, [100., 50., 9.]) && !hay_material(&a, [3., 3., 9.]), "se va lo de alrededor");

    let mut a = app_trabajo(100, 70, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let isla = circulo_en_sketch(&mut a, 50, 35, 15);
    assert!(maquinar(&mut a, &[isla], TipoExtrusion::Saliente, 5));
    assert!(hay_material(&a, [50., 35., 16.]), "la isla");
    assert!(!hay_material(&a, [10., 10., 16.]) && hay_material(&a, [10., 10., 11.]), "rebajado alrededor, no más");
    let esperado = 100. * 70. * 18. - (7000. - core::f64::consts::PI * 225.) * 5.;
    let v = a.diseno.propiedades_f().unwrap().volumen;
    assert!((v - esperado).abs() < esperado * 0.01, "{v} de {esperado}");
}

#[test]
fn alrededor_no_va_adentro_de_un_rebaje() {
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 8));
    a.diseno.fijar_3d(true);
    a.ejecutar(id::SUPERIOR);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let p = a.diseno.punto_3d(40, 35, 22);
    clic_en(&mut a, p);
    a.ejecutar(id::CROQUIS_EN_CARA);
    let e = circulo_en_sketch(&mut a, 40, 35, 5);
    assert!(!maquinar(&mut a, &[e], TipoExtrusion::Saliente, 3));
    assert!(a.diseno.aviso().contains("alrededor"), "{}", a.diseno.aviso());
}

#[test]
fn el_trabajo_se_mecaniza_y_verifica() {
    // Recorte de la pieza, rebaje, agujeros y relieve, todo desde arriba.
    let mut a = app_trabajo(160, 100, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 150, 90);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    let rebaje = rect_en_sketch(&mut a, 25, 25, 75, 75);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6));
    let agujeros = [circulo_en_sketch(&mut a, 110, 30, 6), circulo_en_sketch(&mut a, 110, 70, 6)];
    assert!(maquinar(&mut a, &agujeros, TipoExtrusion::Corte, 18));
    // Una línea suelta no corta.
    let c = &mut *a.diseno.croquis;
    let (p, q) = (c.agregar_punto(Punto2::de_enteros(30, 50)).unwrap(), c.agregar_punto(Punto2::de_enteros(140, 50)).unwrap());
    c.agregar_linea(p, q, 0).unwrap();
    assert!(!a.diseno.necesita_3d());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert_eq!(a.proceso.material.nombre.como_str(), "MDF");
    assert_eq!((a.proceso.material.largo, a.proceso.material.ancho, a.proceso.material.espesor), (Q64::de_entero(160), Q64::de_entero(100), Q64::de_entero(18)));
    assert_eq!(a.proceso.operaciones.len(), 3, "la línea suelta no es una operación");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.ejecutar(id::VERIFICAR);
    assert!(a.sim.compara_con_pieza());
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let z = |x, y| a.sim.altura(x, y).unwrap();
    assert!((z(50., 50.) + 6.).abs() < 0.02, "rebaje: {}", z(50., 50.));
    assert!(z(114.5, 30.) < -17.9 && z(114.5, 70.) < -17.9, "agujeros pasantes");
    assert!(z(130., 50.).abs() < 0.01, "la línea suelta no cortó");
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
}

#[test]
fn un_bloque_de_acero_va_con_los_datos_del_acero() {
    // El mismo rebaje en MDF y en acero: el acero va más lento, con inundación, y el mensaje
    // lo dice.
    let programa = |tipo: u8| {
        let mut a = app_trabajo(100, 60, 20);
        a.diseno.nuevo_trabajo(Bloque { tipo, largo: Q64::de_entero(100), ancho: Q64::de_entero(60), espesor: Q64::de_entero(20) });
        assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
        let rebaje = rect_en_sketch(&mut a, 20, 15, 80, 45);
        assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 3));
        a.ejecutar(id::MECANIZAR);
        a.modal = Modal::Ninguno;
        assert!(a.generar_programa(), "{:?}", a.texto_modal());
        (a.proceso.material.grupo, String::from_utf8(a.editor.texto().to_vec()).unwrap(), a.texto_modal().unwrap_or_default().to_string())
    };
    let (grupo, mdf, mensaje_mdf) = programa(0);
    assert_eq!(grupo, cam_biblioteca::material::GrupoMaterial::Madera);
    assert!(!mdf.contains("M8") && !mdf.contains("M7"), "{mdf}");
    let acero = crate::diseno::MATERIALES.iter().position(|&m| m == "Acero").unwrap() as u8;
    let (grupo, g, mensaje) = programa(acero);
    assert_eq!(grupo, cam_biblioteca::material::GrupoMaterial::Acero);
    assert!(g.contains("M8\n"), "{g}");
    assert!(mensaje.contains("datos de corte de cada herramienta para el acero"), "{mensaje}");
    // El rebaje es una cajera: en el acero va por vueltas de la figura, y el mensaje lo dice.
    assert!(mensaje.contains("En el acero las cajeras van por vueltas de la figura"), "{mensaje}");
    assert!(!mensaje_mdf.contains("vueltas"), "{mensaje_mdf}");
    // Las vueltas no son las de la madera.
    let rpm = |t: &str| t.lines().filter_map(|l| l.split_whitespace().find_map(|p| p.strip_prefix('S'))).filter_map(|v| v.parse::<u32>().ok()).max().unwrap();
    assert!(rpm(&g) < rpm(&mdf), "acero {} y MDF {}", rpm(&g), rpm(&mdf));
}

#[test]
fn la_cajera_del_acero_va_por_vueltas_y_se_verifica_limpia() {
    // Un rebaje de 3 en un bloque de acero: la cajera según el material va por vueltas de la
    // figura (el dinámico), entra en rampa, no choca y deja el piso entero a −3.
    let mut a = app_trabajo(100, 60, 20);
    let acero = crate::diseno::MATERIALES.iter().position(|&m| m == "Acero").unwrap() as u8;
    a.diseno.nuevo_trabajo(Bloque { tipo: acero, largo: Q64::de_entero(100), ancho: Q64::de_entero(60), espesor: Q64::de_entero(20) });
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let rebaje = rect_en_sketch(&mut a, 20, 15, 80, 45);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 3));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    for (x, y) in [(23., 18.), (50., 30.), (77., 42.), (50., 18.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 3.).abs() < 0.02, "sin rebajar en ({x}, {y}): {z}");
    }
    assert!(a.sim.altura(10., 30.).unwrap().abs() < 0.01, "afuera del rebaje no se toca");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/cajera_acero_vueltas.png"), &pant.s()).ok();
    }
}

#[test]
fn las_bridas_se_esquivan_y_se_verifican() {
    use cam_biblioteca::sujecion::Sujecion;
    // Un rebaje de 3 en el medio de un bloque de 100 × 60, agarrado con dos bridas.
    let programa = |sujecion: Sujecion| {
        let mut a = app_trabajo(100, 60, 20);
        assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
        let rebaje = rect_en_sketch(&mut a, 20, 15, 80, 45);
        assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 3));
        a.ejecutar(id::MECANIZAR);
        a.modal = Modal::Ninguno;
        a.proceso.setup.sujecion = sujecion;
        assert!(a.generar_programa(), "{:?}", a.texto_modal());
        let mensaje = a.texto_modal().unwrap_or_default().to_string();
        a.modal = Modal::Ninguno;
        a.ejecutar(id::VERIFICAR);
        a.modal = Modal::Ninguno;
        (a, mensaje)
    };
    // Las bridas de siempre entran 15 (hasta x = 15): el rebaje arranca en 20, no las toca.
    let (a, mensaje) = programa(Sujecion::BRIDAS);
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    assert!(g.contains("G0 Z17") && !g.lines().any(|l| l == "G0 Z5"), "los retiros, arriba de las bridas:\n{g}");
    assert!(mensaje.contains("Los retiros suben a Z17 para pasar por arriba de las bridas"), "{mensaje}");
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert_eq!(a.sim.sujecion().count(), 2, "el simulador tiene las dos bridas");
    assert_eq!(a.vista.sujecion.iter().flatten().count(), 2, "y la vista también");
    // Si entran 25, la fresa del rebaje (de 20 a 80) les pasa por debajo: choque.
    let (a, _) = programa(Sujecion { entra: Q64::de_entero(25), ..Sujecion::BRIDAS });
    let c = a.sim.choques();
    assert!(c.sujecion > 0 && c.rapidos == 0 && c.mordidas == 0, "{c:?}");
    // El primero es un movimiento abajo de las bridas, no un rápido al retiro.
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    let primera = g.lines().nth(c.primera_linea.unwrap() as usize - 1).unwrap();
    assert!(!primera.contains("Z17") && !primera.starts_with('('), "{primera}\n{g}");
    assert_eq!(a.verificacion.unwrap().sujecion, c.sujecion, "la verificación lo guarda");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut a = a;
        let mut pant = Pantalla_::nueva();
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/sujecion_bridas_choque.png"), &pant.s()).ok();
    }
    // La morsa de siempre (el bloque asoma 5) no la toca un rebaje de 3.
    let (a, mensaje) = programa(Sujecion::MORSA);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!(!mensaje.contains("suben") && mensaje.contains("Verificar marca lo que toque la morsa"), "{mensaje}");
    // Si asoma 2, el rebaje de 3 llega a las mordazas solo si pasa por arriba de ellas: no
    // pasa (están afuera del bloque, adelante y atrás); el corte va adentro.
    let (a, _) = programa(Sujecion { alto: Q64::de_entero(2), ..Sujecion::MORSA });
    assert_eq!(a.sim.choques().sujecion, 0);
}

#[test]
fn el_relieve_limpia_hasta_las_esquinas_del_bloque() {
    let mut a = app_trabajo(100, 70, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let isla = circulo_en_sketch(&mut a, 50, 35, 15);
    assert!(maquinar(&mut a, &[isla], TipoExtrusion::Saliente, 5));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    for (x, y) in [(0.5, 0.5), (99.5, 0.5), (0.5, 69.5), (99.5, 69.5), (50., 12.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 5.).abs() < 0.02, "sin rebajar en ({x}, {y}): {z}");
    }
    assert!(a.sim.altura(50., 35.).unwrap().abs() < 0.01, "la isla queda");
}

#[test]
fn la_maquina_del_taller_se_elige_en_su_caja_y_dice_que_caras_alcanza() {
    // Un trabajo en la cara de arriba y en el frente.
    let mut a = app_trabajo(63, 41, 22);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 8, 8, 35, 33);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let e = circulo_en_sketch(&mut a, 50, 11, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 8));
    tecla(&mut a, codigo::ESC);
    let frente = 1u8 << cam_biblioteca::proceso::CARAS_MECANIZADO.iter().position(|&c| c == CaraMecanizado::Frente).unwrap();
    // Las de fábrica: el botón «Máquina» abre su caja, debajo del botón, con la fresadora, el
    // router y el centro de mecanizado; un clic en una crea el grupo de máquina con ella.
    a.cinta.pestana = crate::cinta::PESTANA_MAQUINA;
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let boton = a.cinta.rect_comando(Comando::App(id::MENU_MAQUINA)).expect("botón Máquina");
    clic_en(&mut a, boton.centro());
    assert!(a.contextual.esta_abierto(), "la caja de las máquinas");
    assert!(a.contextual.tiene("Fresadora") && a.contextual.tiene("Router") && a.contextual.tiene("Centro de mecanizado"));
    assert!(!a.contextual.tiene("Máquina 4") && !a.contextual.tiene(""), "solo las del taller");
    let f = a.contextual.centro_de("Fresadora").unwrap();
    assert!(f.y > boton.bottom() as i32, "debajo del botón");
    clic_en(&mut a, f);
    assert!(!a.contextual.esta_abierto());
    let g = a.gestor.as_ref().expect("el grupo de máquina");
    assert_eq!((g.maquina, g.nombre_maquina.como_str()), (crate::gestor::TipoMaquina::Fresadora, "Fresadora"));
    // La de tres ejes no alcanza el frente sin dar vuelta la pieza, y lo dice.
    assert_eq!(a.caras_sin_alcance(), frente);
    assert!(a.diseno.aviso().contains("«Fresadora» no alcanza") && a.diseno.aviso().contains(": Frente."), "{}", a.diseno.aviso());
    // Un taller con un router con mechas horizontales (una mira al frente), uno de cinco ejes, un
    // torno y un centro de mecanizado: los cuatro en la caja, por su nombre.
    a.cargar_maquinas(Some(include_bytes!("../maquinas.conf.ejemplo")));
    assert_eq!(a.maquinas.len(), 4, "{:?}", a.texto_modal());
    clic_en(&mut a, boton.centro());
    let nombres = ["Router con perforado", "Router de cinco ejes", "Torno", "Centro de mecanizado"];
    for n in nombres {
        assert!(a.contextual.tiene(n), "{n} en la caja");
    }
    // El router con perforado alcanza el frente con su mecha horizontal: sin aviso.
    let p = a.contextual.centro_de("Router con perforado").unwrap();
    a.diseno.avisar_publico("");
    clic_en(&mut a, p);
    let g = a.gestor.as_ref().unwrap();
    assert_eq!((g.maquina, g.nombre_maquina.como_str()), (crate::gestor::TipoMaquina::Router, "Router con perforado"));
    assert_eq!(a.caras_sin_alcance(), 0);
    assert!(!a.diseno.aviso().contains("no alcanza"), "{}", a.diseno.aviso());
    let ficha = a.ficha_maquina().unwrap();
    assert_eq!(ficha.alcanza(CaraMecanizado::Frente.ejes()[2]), Some(cam_biblioteca::maquina::Alcance::Puesto(22)));
    // El de cinco ejes inclina el cabezal hasta cualquier canto; la de abajo, nunca.
    a.ejecutar(id::MAQUINA_2);
    let cinco = a.ficha_maquina().unwrap();
    for c in cam_biblioteca::proceso::CARAS_MECANIZADO {
        let esperado = match c {
            CaraMecanizado::Arriba => Some(cam_biblioteca::maquina::Alcance::Husillo),
            CaraMecanizado::Abajo => None,
            _ => Some(cam_biblioteca::maquina::Alcance::Cabezal),
        };
        assert_eq!(cinco.alcanza(c.ejes()[2]), esperado, "{c:?}");
    }
    // El torno: el croquis (un rectángulo) es el medio perfil de un cilindro (su recta de abajo
    // es el eje): arma el programa de torno y el grupo sigue con la máquina de antes.
    a.ejecutar(id::MAQUINA_3);
    assert!(a.texto_modal().unwrap_or_default().contains("Barra de Ø52"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    assert_eq!(a.gestor.as_ref().unwrap().nombre_maquina.como_str(), "Router de cinco ejes");
    // Un archivo con error: lo dice con su línea y quedan las de fábrica.
    a.cargar_maquinas(Some(b"[Router]\nclase = cepilladora\n"));
    assert!(a.texto_modal().unwrap_or_default().contains("línea 2"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    assert_eq!(a.maquinas.len(), 3);
    // El trabajo guardado con una máquina que el taller ya no tiene: una de tres ejes de su clase.
    assert_eq!(a.ficha_maquina().unwrap().nombre.como_str(), "Router de cinco ejes");
    assert_eq!(a.caras_sin_alcance(), frente);
    // Mecanizar sin elegir máquina: la primera del taller que trabaja por caras.
    let mut b = app_trabajo(63, 41, 22);
    assert!(b.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut b, 8, 8, 35, 33);
    assert!(maquinar(&mut b, &[r], TipoExtrusion::Corte, 6));
    tecla(&mut b, codigo::ESC);
    b.cargar_maquinas(Some(b"[Torno]\nclase = torno\n[Router grande]\nclase = router\n"));
    b.ejecutar(id::MECANIZAR);
    let g = b.gestor.as_ref().expect("el grupo de máquina");
    assert_eq!((g.maquina, g.nombre_maquina.como_str()), (crate::gestor::TipoMaquina::Router, "Router grande"));
}

#[test]
fn un_trabajo_en_dos_caras_recorre_cada_cara_sin_morder() {
    let mut a = app_trabajo(63, 41, 22);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 8, 8, 35, 33);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let e = circulo_en_sketch(&mut a, 50, 11, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 8));
    // Cada cara es un recorrido de su croquis: no es 3D.
    assert!(!a.diseno.necesita_3d());
    assert_eq!(a.diseno.caras_con_trabajo().count_ones(), 2);
    a.ejecutar(id::MECANIZAR);
    assert_eq!(a.diseno.cara_mecanizado(), CaraMecanizado::Arriba, "primero la de arriba");
    for cara in [CaraMecanizado::Arriba, CaraMecanizado::Frente] {
        a.modal = Modal::Ninguno;
        a.proceso.setup.cara = cara;
        if !a.generar_programa() {
            // Otra cara: se arma su proceso desde su croquis y se genera.
            assert_eq!(a.diseno.cara_mecanizado(), cara, "{:?}", a.texto_modal());
            a.modal = Modal::Ninguno;
            assert!(a.generar_programa(), "{cara:?}: {:?}", a.texto_modal());
        }
        let g = core::str::from_utf8(a.editor.texto()).unwrap();
        assert!(!g.contains("Desbaste") && !g.contains("Acabado del modelo"), "{cara:?}: sin 3D");
        let mal = programa_contra_la_pieza(&a);
        assert!(mal.is_empty(), "{cara:?}: {mal}");
        a.ejecutar(id::VERIFICAR);
        let z = if cara == CaraMecanizado::Arriba { (a.sim.altura(20., 20.).unwrap(), -6.0) } else { (a.sim.altura(50., 11.).unwrap(), -8.0) };
        assert!((z.0 - z.1).abs() < 0.1, "{cara:?}: quedó en {}", z.0);
    }
}

#[test]
fn el_trabajo_se_guarda_y_vuelve_igual() {
    let mut a = app_trabajo(150, 90, 22);
    a.diseno.cambiar_material(Bloque { tipo: 2, largo: Q64::de_fraccion(301, 2), ancho: Q64::de_entero(90), espesor: Q64::de_entero(22) });
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 7));
    let e = circulo_en_sketch(&mut a, 100, 40, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 22));
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Atras));
    let e = circulo_en_sketch(&mut a, 20, 11, 4);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 9));
    let v = a.diseno.propiedades_f().unwrap().volumen;
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    let mut b = app_diseno();
    b.diseno.leer(&texto).unwrap_or_else(|e| panic!("{e:?}\n{}", String::from_utf8_lossy(&texto)));
    assert_eq!(b.diseno.bloque(), a.diseno.bloque(), "el material, con su nombre de dos palabras");
    assert!(b.diseno.vista_3d());
    assert!((b.diseno.propiedades_f().unwrap().volumen - v).abs() < 1.0);
    for fila in ["Madera blanda", "Sketch 1", "Sketch 2", "Rebaje prof. 7", "Agujero Ø10 pasante", "Agujero Ø8 prof. 9"] {
        assert!(b.diseno.centro_fila(fila).is_some(), "falta {fila}");
    }
    // Los pasantes siguen siéndolo.
    let m = b.diseno.bloque().unwrap();
    b.diseno.cambiar_material(Bloque { espesor: Q64::de_entero(30), ..m });
    assert!(!hay_material(&b, [100., 40., 1.]));
    // Un archivo anterior abre sin material.
    let mut viejo = app_diseno();
    rectangulo(&mut viejo, 0, 0, 40, 30);
    let mut t2 = Vec::new();
    viejo.diseno.escribir(|b| t2.extend_from_slice(b));
    b.diseno.leer(&t2).unwrap();
    assert!(b.diseno.bloque().is_none() && !b.diseno.vista_3d());
}

#[test]
fn nada_se_pierde_callado_al_borrar() {
    use crate::diseno::Sel;
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let h1 = a.diseno.hoja();
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 8));
    // Borrar una línea, aunque sea la semilla: queda roto y a la vista.
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    tecla(&mut a, codigo::SUPRIMIR);
    assert!(a.diseno.pieza_incompleta().is_some_and(|m| m.contains("contorno")), "se ve roto");
    assert!(a.diseno.centro_fila("Rebaje prof. 8").is_some(), "sigue en el árbol para arreglarlo");
    // Y se ve: el cartel rojo abajo del lienzo.
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    if let Ok(dir) = std::env::var("CAPTURAS") {
        rustgraph_png::guardar_surface_png(&format!("{dir}/cartel_incompleta.png"), &pant.s()).ok();
    }
    let rojo = {
        let mut v = [0u32; 1];
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), a.paleta().destructivo);
        v[0]
    };
    assert!(pant.px.iter().filter(|&&c| c == rojo).count() > 5000, "el cartel rojo se ve");
    a.ejecutar(id::MECANIZAR);
    assert!(matches!(a.modal, Modal::Mensaje { error: true }));
    a.modal = Modal::Ninguno;
    assert!(a.diseno.deshacer());
    assert!(a.diseno.pieza_incompleta().is_none());
    // Con un sketch en su piso no se borra.
    a.diseno.fijar_3d(true);
    a.ejecutar(id::SUPERIOR);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let p = a.diseno.punto_3d(40, 35, 22);
    clic_en(&mut a, p);
    a.ejecutar(id::CROQUIS_EN_CARA);
    assert!(a.diseno.en_sketch() && a.diseno.hoja() != h1);
    let fila = a.diseno.centro_fila("Rebaje prof. 8").unwrap();
    clic_en(&mut a, fila);
    assert_eq!(a.diseno.hoja(), h1, "el maquinado lleva a su sketch");
    tecla(&mut a, codigo::SUPRIMIR);
    assert!(a.diseno.aviso().contains("No se borra"), "{}", a.diseno.aviso());
    assert!(!hay_material(&a, [40., 35., 25.]));
}

#[test]
fn borrar_un_maquinado_del_arbol_deja_el_dibujo() {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = circulo_en_sketch(&mut a, 30, 30, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 6));
    a.diseno.fijar_3d(true);
    let fila = a.diseno.centro_fila("Agujero Ø10 prof. 6").unwrap();
    clic_en(&mut a, fila);
    tecla(&mut a, codigo::SUPRIMIR);
    assert!(hay_material(&a, [30., 30., 18.]), "el maquinado se fue");
    assert_eq!(dibujadas(&a.diseno.croquis), 1, "el dibujo queda");
    assert!(a.diseno.deshacer());
    assert!(!hay_material(&a, [30., 30., 18.]));
    // Otro clic en la fila edita la profundidad.
    let fila = a.diseno.centro_fila("Agujero Ø10 prof. 6").unwrap();
    clic_en(&mut a, fila);
    clic_en(&mut a, fila);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
}

#[test]
fn cien_agujeros_son_un_renglon_del_arbol() {
    let mut a = app_trabajo(160, 160, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let es: Vec<u16> = (0..100).map(|k| circulo_en_sketch(&mut a, 12 + (k % 10) * 15, 12 + (k / 10) * 15, 4)).collect();
    assert!(maquinar(&mut a, &es, TipoExtrusion::Corte, 18), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.con_solido(|s| s.n_prismas), 101);
    assert!(a.diseno.centro_fila("Agujero Ø8 pasante").is_some());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!(a.sim.altura(150.5, 147.).unwrap() < -17.9, "el último también");
}

#[test]
fn un_dxf_abre_como_trabajo() {
    let t = Tmp::nueva("dxf_trabajo");
    let ruta = t.ruta("pieza.dxf");
    std::fs::write(&ruta, "  0\nSECTION\n  2\nENTITIES\n  0\nCIRCLE\n 10\n-20\n 20\n-5\n 40\n15\n  0\nENDSEC\n  0\nEOF\n").unwrap();
    let mut a = app(Config::default());
    assert!(a.abrir_diseno(ruta.as_bytes()), "{:?}", a.texto_modal());
    let b = a.diseno.bloque().expect("con material");
    assert_eq!((b.largo, b.ancho), (Q64::de_entero(50), Q64::de_entero(50)), "el dibujo y 10 de margen");
    assert!(a.diseno.en_sketch(), "en el sketch de arriba");
    let c = &a.diseno.croquis;
    let e = c.vivos_entidades().next().unwrap();
    let Forma::Circulo { c: centro, .. } = c.forma(e) else { panic!() };
    assert_eq!(c.p(centro), Punto2::de_enteros(25, 25), "adentro del material");
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 4));
    assert!(!hay_material(&a, [25., 25., 16.]));
}

#[test]
fn borrar_el_contorno_entero_o_volver_a_cerrarlo() {
    use crate::diseno::Sel;
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 8));
    // La semilla afuera y otra línea en su lugar: el rebaje se repara solo.
    let Forma::Linea { a: p, b: q } = a.diseno.croquis.forma(lado) else { panic!() };
    a.diseno.elegir_varios(&[Sel::Entidad(lado)]);
    tecla(&mut a, codigo::SUPRIMIR);
    let pos = |a: &App, i: u16| { let p = a.diseno.croquis.p(i); ((p.x.redondear()), (p.y.redondear())) };
    let (pp, qq) = (pos(&a, p), pos(&a, q));
    assert!(a.diseno.pieza_incompleta().is_some());
    escribir(&mut a, "l");
    clic_mm(&mut a, pp.0, pp.1);
    clic_mm(&mut a, qq.0, qq.1);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.pieza_incompleta().is_none(), "cerrado de nuevo");
    assert!(!hay_material(&a, [40., 35., 25.]), "el rebaje volvió");
    // Entero: el maquinado se va con su dibujo, sin avisos.
    let todas: Vec<Sel> = a.diseno.croquis.vivos_entidades().map(Sel::Entidad).collect();
    a.diseno.elegir_varios(&todas);
    tecla(&mut a, codigo::SUPRIMIR);
    assert!(a.diseno.pieza_incompleta().is_none(), "nada roto");
    assert!(a.diseno.centro_fila("Rebaje prof. 8").is_none());
    assert!(hay_material(&a, [40., 35., 25.]));
}

#[test]
fn el_arbol_dice_diametro_y_profundidad() {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = [circulo_en_sketch(&mut a, 20, 20, 4), circulo_en_sketch(&mut a, 50, 20, 4)];
    assert!(maquinar(&mut a, &e, TipoExtrusion::Corte, 12));
    a.diseno.fijar_3d(true);
    assert!(a.diseno.centro_fila("Agujero Ø8 prof. 12").is_some(), "la profundidad no se confunde con el Ø");
    // Otro Ø con la misma profundidad va al mismo renglón: ya no hay un solo Ø.
    let e = circulo_en_sketch(&mut a, 90, 20, 3);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 12));
    a.diseno.fijar_3d(true);
    assert!(a.diseno.centro_fila("Agujero prof. 12").is_some());
}

#[test]
fn cortar_muestra_el_corte_mientras_se_escribe() {
    use crate::diseno::Sel;
    let borrar = |a: &mut App| {
        for _ in 0..8 {
            tecla(a, codigo::RETROCESO);
        }
    };
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = circulo_en_sketch(&mut a, 30, 30, 5);
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    a.ejecutar(id::CORTAR_EXTRUSION);
    assert!(a.diseno.escribiendo());
    assert!(a.diseno.vista_3d(), "la vista previa se mira en 3D");
    // Propone pasante: ya se ve.
    assert!(!hay_material(&a, [30., 30., 1.]));
    borrar(&mut a);
    escribir(&mut a, "6");
    assert!(!hay_material(&a, [30., 30., 16.]) && hay_material(&a, [30., 30., 12.]), "6 de hondo");
    assert!(a.diseno.verificar_cache());
    assert_eq!(a.diseno.croquis.n_extrusiones, 0, "la vista previa no toca el sketch");
    // Esc: nada cambió y vuelve al sketch.
    tecla(&mut a, codigo::ESC);
    assert!(hay_material(&a, [30., 30., 16.]) && !a.diseno.vista_3d());
    assert_eq!(a.diseno.croquis.n_extrusiones, 0, "nada quedó");

    // Con Enter queda, y un solo paso de deshacer.
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    a.ejecutar(id::CORTAR_EXTRUSION);
    borrar(&mut a);
    escribir(&mut a, "6");
    tecla(&mut a, codigo::ENTER);
    assert!(!hay_material(&a, [30., 30., 16.]) && hay_material(&a, [30., 30., 12.]));
    // Cambiar la profundidad: la previa reemplaza a la vieja.
    a.diseno.fijar_3d(false);
    a.diseno.elegir_varios(&[Sel::Entidad(e)]);
    a.ejecutar(id::CORTAR_EXTRUSION);
    borrar(&mut a);
    escribir(&mut a, "2");
    assert!(hay_material(&a, [30., 30., 16.]) && !hay_material(&a, [30., 30., 19.]), "2 de hondo, no 6");
    tecla(&mut a, codigo::ESC);
    assert!(!hay_material(&a, [30., 30., 16.]), "Esc deja el de 6");
    // Un deshacer saca el maquinado entero: la previa no dejó pasos.
    assert!(a.diseno.deshacer());
    assert!(hay_material(&a, [30., 30., 16.]) && hay_material(&a, [30., 30., 1.]));
}

#[test]
fn cortar_alrededor_tambien_se_ve_mientras_se_escribe() {
    use crate::diseno::Sel;
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 10, 10, 110, 70);
    a.diseno.elegir_varios(&[Sel::Entidad(r)]);
    a.ejecutar(id::EXTRUIR);
    assert!(a.diseno.escribiendo() && a.diseno.vista_3d());
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "5");
    assert!(!hay_material(&a, [5., 5., 18.]) && hay_material(&a, [5., 5., 12.]), "alrededor, 5 de hondo");
    assert!(hay_material(&a, [60., 40., 18.]), "el contorno queda");
    assert!(a.diseno.verificar_cache());
    tecla(&mut a, codigo::ESC);
    assert!(hay_material(&a, [5., 5., 18.]));
}

#[test]
fn redondeo_en_el_trabajo_elige_aristas_con_el_comando_abierto() {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    let v0 = a.diseno.propiedades_f().unwrap().volumen;
    // Sin nada elegido se abre y espera los clics.
    a.ejecutar(id::REDONDEO);
    assert!(a.diseno.en_comando(), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.en_comando() && a.diseno.aviso().contains("clic"), "sin aristas sigue abierto: {}", a.diseno.aviso());
    // Dos clics suman (sin Mayús): el borde de atrás del rebaje y el del material.
    for p in [(60, 60, 20), (60, 0, 20)] {
        let q = a.diseno.punto_3d(p.0, p.1, p.2);
        clic_en(&mut a, q);
        assert!(a.diseno.en_comando(), "el clic no cierra el comando");
    }
    assert_eq!(a.diseno.seleccion_3d().len(), 2);
    // Un tercer clic en la misma quita.
    let q = a.diseno.punto_3d(60, 0, 20);
    clic_en(&mut a, q);
    assert_eq!(a.diseno.seleccion_3d().len(), 1);
    clic_en(&mut a, q);
    borrar_campo(&mut a);
    escribir(&mut a, "3");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.diseno.en_comando());
    assert!(a.diseno.aviso().starts_with("2 arista(s)"), "{}", a.diseno.aviso());
    let v1 = a.diseno.propiedades_f().unwrap().volumen;
    let r3 = 9.0 - core::f64::consts::PI * 9.0 / 4.0;
    assert!((v0 - v1 - r3 * (60.0 + 120.0)).abs() < r3 * 180.0 * 0.15, "quitó {}", v0 - v1);
    a.dibujar(&pant.s(), 0);
    // La esquina vertical del material: dice qué hacer en lugar de eso.
    let q = a.diseno.punto_3d(120, 0, 10);
    clic_en(&mut a, q);
    assert!(a.diseno.aviso().is_empty(), "el clic nuevo limpia el aviso anterior");
    a.ejecutar(id::REDONDEO);
    borrar_campo(&mut a);
    escribir(&mut a, "3");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.aviso().contains("Cortar alrededor"), "{}", a.diseno.aviso());
    // El borde cercano del rebaje, visto de costado: no es una arista.
    a.dibujar(&pant.s(), 0);
    let q = a.diseno.punto_3d(60, 20, 20);
    clic_en(&mut a, q);
    a.ejecutar(id::REDONDEO);
    borrar_campo(&mut a);
    escribir(&mut a, "3");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.aviso().contains("Girá la vista"), "{}", a.diseno.aviso());
}

/// Bloque 120×80×30 con un rebaje 60×50 de 20 arriba, en isométrica.
fn trabajo_con_rebaje() -> (std::boxed::Box<App<'static>>, Pantalla_) {
    let mut a = app_trabajo(120, 80, 30);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let lado = rect_en_sketch(&mut a, 10, 10, 70, 60);
    assert!(maquinar(&mut a, &[lado], TipoExtrusion::Corte, 20));
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    (a, pant)
}

#[test]
fn croquis_en_cara_sin_elegir_espera_el_clic_en_la_pared() {
    let (mut a, mut pant) = trabajo_con_rebaje();
    a.diseno.elegir_varios(&[]);
    a.ejecutar(id::CROQUIS_EN_CARA);
    assert!(!a.diseno.en_sketch() && a.diseno.vista_3d(), "sin cara espera");
    assert!(a.diseno.aviso().contains("clic"), "{}", a.diseno.aviso());
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(40, 60, 25);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!((sp.o.y, sp.o.z), (Q64::de_entero(60), Q64::de_entero(10)), "{sp:?}");
    assert_eq!(sp.v, motor::q64::Vector3::Z, "arriba es arriba");
    assert!(sp.w.y < Q64::CERO, "mira al hueco");
}

#[test]
fn croquis_en_cara_con_clic_en_el_piso_de_un_corte() {
    let (mut a, mut pant) = trabajo_con_rebaje();
    a.ejecutar(id::CROQUIS_EN_CARA);
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(40, 35, 10);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!(sp.o.z, Q64::de_entero(10), "en el piso: {sp:?}");
    assert_eq!(sp.w, motor::q64::Vector3::Z, "mira arriba");
    // Un agujero ahí baja desde el piso.
    let e = circulo_en_sketch(&mut a, 30, 25, 4);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 5), "{}", a.diseno.aviso());
    let (x, y) = (sp.o.x.redondear() + 30, sp.o.y.redondear() + 25);
    assert!(!hay_material(&a, [x as f64, y as f64, 7.]) && hay_material(&a, [x as f64, y as f64, 3.]), "agujero de 5 desde el piso");
    // Se mecaniza desde la cara de arriba: el sketch del piso tiene sus ejes, corridos hacia
    // abajo; su agujero baja desde arriba hasta el piso + 5 (no es 3D).
    assert!(!a.diseno.necesita_3d());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    a.ejecutar(id::VERIFICAR);
    let e = a.diseno.bloque().unwrap().espesor.redondear() as f64;
    let fondo = a.sim.altura(x as f64, y as f64).unwrap();
    assert!((fondo - (5.0 - e)).abs() < 0.1, "el agujero llega a 5 mm del piso: {fondo} (espesor {e})");
}

#[test]
fn croquis_en_la_misma_cara_vuelve_al_mismo_sketch() {
    let (mut a, mut pant) = trabajo_con_rebaje();
    a.ejecutar(id::CROQUIS_EN_CARA);
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(40, 60, 25);
    clic_en(&mut a, p);
    let h = a.diseno.hoja();
    let n = a.diseno.n_hojas();
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.vista_3d());
    a.ejecutar(id::CROQUIS_EN_CARA);
    a.dibujar(&pant.s(), 0);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    assert_eq!((a.diseno.hoja(), a.diseno.n_hojas()), (h, n), "el mismo, no otro");
}

#[test]
fn croquis_en_cara_curva_avisa_y_sigue_esperando() {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = circulo_en_sketch(&mut a, 60, 40, 20);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 20));
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    a.ejecutar(id::CROQUIS_EN_CARA);
    a.dibujar(&pant.s(), 0);
    // La pared del fondo del agujero (y = 60) se ve desde la cámara.
    let p = a.diseno.punto_3d(60, 60, 15);
    clic_en(&mut a, p);
    assert!(!a.diseno.en_sketch(), "una pared curva no");
    assert!(a.diseno.aviso().contains("curva"), "{}", a.diseno.aviso());
    let p = a.diseno.punto_3d(100, 40, 20);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "sigue esperando: {}", a.diseno.aviso());
    assert_eq!(a.diseno.soporte(a.diseno.hoja()).w, motor::q64::Vector3::Z);
}

#[test]
fn croquis_en_cara_con_clics_en_una_extrusion_sin_material() {
    use motor::q64::Vector3;
    let mut a = app_diseno();
    let lado = rectangulo(&mut a, 0, 0, 100, 60);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    escribir(&mut a, "b");
    borrar_campo(&mut a);
    escribir(&mut a, "18");
    tecla(&mut a, codigo::ENTER);
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    a.diseno.elegir_varios(&[]);
    // La tapa.
    a.ejecutar(id::CROQUIS_EN_CARA);
    assert!(a.diseno.vista_3d(), "espera el clic");
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(50, 30, 18);
    clic_en(&mut a, p);
    assert!(!a.diseno.vista_3d(), "{}", a.diseno.aviso());
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!((sp.w, sp.o.z), (Vector3::Z, Q64::de_entero(18)), "{sp:?}");
    let tapa = a.diseno.hoja();
    // Un lado: el de y = 0, que se ve en isométrica.
    a.diseno.fijar_3d(true);
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    a.ejecutar(id::CROQUIS_EN_CARA);
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(50, 0, 9);
    clic_en(&mut a, p);
    assert!(!a.diseno.vista_3d(), "{}", a.diseno.aviso());
    assert_ne!(a.diseno.hoja(), tapa, "otra hoja");
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!((sp.w, sp.o.y), (-Vector3::Y, Q64::CERO), "{sp:?}");
}

/// Bloque 120×80×20 con un rebaje 60×40 de 6 arriba, en isométrica.
fn trabajo_para_redondear() -> (std::boxed::Box<App<'static>>, Pantalla_) {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    a.diseno.fijar_3d(true);
    let mut pant = Pantalla_::nueva();
    a.ejecutar(id::ISOMETRICA);
    a.dibujar(&pant.s(), 0);
    (a, pant)
}

fn volumen(a: &App) -> f64 {
    a.diseno.propiedades_f().unwrap().volumen
}

fn medida_redondeo(a: &mut App, pant: &mut Pantalla_, m: &str) {
    borrar_campo(a);
    escribir(a, m);
    a.dibujar(&pant.s(), 0);
}

#[test]
fn redondeo_se_ve_antes_del_enter_y_esc_lo_descarta() {
    let (mut a, mut pant) = trabajo_para_redondear();
    let v0 = volumen(&a);
    a.ejecutar(id::REDONDEO);
    let q = a.diseno.punto_3d(60, 60, 20);
    clic_en(&mut a, q);
    medida_redondeo(&mut a, &mut pant, "3");
    // El borde de atrás del rebaje (60 de largo) ya se ve redondeado.
    let r3 = 9.0 - core::f64::consts::PI * 9.0 / 4.0;
    let previa = volumen(&a);
    assert!((v0 - previa - r3 * 60.0).abs() < r3 * 60.0 * 0.15, "la vista previa quita {}", v0 - previa);
    assert!(a.diseno.en_comando() && a.diseno.centro_fila("Redondeo1").is_none(), "todavía no es un redondeo");
    // Esc: como estaba.
    tecla(&mut a, codigo::ESC);
    a.dibujar(&pant.s(), 0);
    assert!((volumen(&a) - v0).abs() < 1e-6, "Esc la descarta");
    // De nuevo (la arista sigue elegida), con Enter: queda lo mismo que se veía.
    a.ejecutar(id::REDONDEO);
    assert_eq!(a.diseno.seleccion_3d().len(), 1, "Esc deja lo elegido");
    medida_redondeo(&mut a, &mut pant, "3");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.diseno.en_comando(), "{}", a.diseno.aviso());
    assert!(a.diseno.centro_fila("Redondeo1").is_some());
    assert!((volumen(&a) - previa).abs() < 1e-6, "lo hecho es lo que se vio");
}

#[test]
fn redondeo_previa_sigue_a_la_medida_escrita() {
    let (mut a, mut pant) = trabajo_para_redondear();
    let v0 = volumen(&a);
    a.ejecutar(id::REDONDEO);
    let q = a.diseno.punto_3d(60, 60, 20);
    clic_en(&mut a, q);
    medida_redondeo(&mut a, &mut pant, "2");
    let v2 = volumen(&a);
    medida_redondeo(&mut a, &mut pant, "4");
    let v4 = volumen(&a);
    assert!(v0 > v2 && v2 > v4, "{v0} {v2} {v4}");
    // Lo que no es una medida: sin vista previa.
    medida_redondeo(&mut a, &mut pant, "x");
    assert!((volumen(&a) - v0).abs() < 1e-6);
    // Chaflán: quita la mitad de un cuadrado de lado d.
    tecla(&mut a, codigo::ESC);
    a.ejecutar(id::CHAFLAN_3D);
    medida_redondeo(&mut a, &mut pant, "3");
    let quita = v0 - volumen(&a);
    assert!((quita - 4.5 * 60.0).abs() < 4.5 * 60.0 * 0.15, "chaflán quita {quita}");
}

#[test]
fn redondeo_previa_de_una_esquina_vertical() {
    let (mut a, mut pant) = trabajo_para_redondear();
    let v0 = volumen(&a);
    a.ejecutar(id::REDONDEO);
    // La esquina de atrás a la izquierda del rebaje (30, 60), de 6 de alto.
    let q = a.diseno.punto_3d(30, 60, 17);
    clic_en(&mut a, q);
    assert_eq!(a.diseno.seleccion_3d().len(), 1, "{:?}", a.diseno.seleccion_3d());
    medida_redondeo(&mut a, &mut pant, "5");
    // Redondear la esquina de un hueco deja material en el rincón.
    let rincon = (25.0 - core::f64::consts::PI * 25.0 / 4.0) * 6.0;
    let previa = volumen(&a);
    assert!((previa - v0 - rincon).abs() < rincon * 0.1, "suma {} (esperado {rincon})", previa - v0);
    tecla(&mut a, codigo::ESC);
    a.dibujar(&pant.s(), 0);
    assert!((volumen(&a) - v0).abs() < 1e-6, "Esc la descarta");
    // Con Enter es un empalme en el sketch: lo mismo que se vio.
    a.ejecutar(id::REDONDEO);
    medida_redondeo(&mut a, &mut pant, "5");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.aviso().starts_with("1 arista"), "{}", a.diseno.aviso());
    a.dibujar(&pant.s(), 0);
    assert!((volumen(&a) - previa).abs() < rincon * 0.05, "hecho {} visto {}", volumen(&a) - v0, previa - v0);
}

#[test]
fn redondeo_clic_en_lo_redondeado_quita_esa_arista() {
    let (mut a, mut pant) = trabajo_para_redondear();
    let v0 = volumen(&a);
    a.ejecutar(id::REDONDEO);
    medida_redondeo(&mut a, &mut pant, "4");
    for p in [(60, 60, 20), (60, 0, 20)] {
        let q = a.diseno.punto_3d(p.0, p.1, p.2);
        clic_en(&mut a, q);
        a.dibujar(&pant.s(), 0);
    }
    assert_eq!(a.diseno.seleccion_3d().len(), 2);
    let r4 = 16.0 - core::f64::consts::PI * 4.0;
    assert!((v0 - volumen(&a) - r4 * 180.0).abs() < r4 * 180.0 * 0.15, "las dos se ven");
    // En la superficie redondeada del borde del frente (y = 0).
    let s = (1.0 - core::f64::consts::FRAC_1_SQRT_2) * 4.0;
    let q = a.diseno.punto_3d_f(60.0, s, 20.0 - s);
    clic_en(&mut a, q);
    a.dibujar(&pant.s(), 0);
    assert_eq!(a.diseno.seleccion_3d().len(), 1, "quitó la del frente");
    let con_una = volumen(&a);
    assert!((v0 - con_una - r4 * 60.0).abs() < r4 * 60.0 * 0.15, "queda la del rebaje (60): quita {}", v0 - con_una);
    assert!(a.diseno.en_comando());
}

// ── Paneles acoplables y flotantes (etapa 2) ─────────────────────────────

use crate::diseno::Sel;
use crate::paneles::{Clase, IdPanel, Lugar, ALTO_FRANJA, IDS};

/// Trabajo con un sketch arriba y figuras sueltas: un rectángulo (líneas
/// 0–3), una línea inclinada, dos círculos y un punto. Devuelve sus números.
struct Figuras {
    rect: [u16; 4],
    esquinas: [u16; 4],
    linea: u16,
    extremos: (u16, u16),
    circulos: [u16; 2],
    punto: u16,
}

#[inline(never)]
fn app_con_figuras() -> (std::boxed::Box<App<'static>>, Figuras) {
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let c = &mut *a.diseno.croquis;
    let esquinas = [(10, 10), (50, 10), (50, 40), (10, 40)].map(|(x, y)| c.agregar_punto(Punto2::de_enteros(x, y)).unwrap());
    let rect = [0, 1, 2, 3].map(|k| c.agregar_linea(esquinas[k], esquinas[(k + 1) % 4], 0).unwrap());
    let extremos = (c.agregar_punto(Punto2::de_enteros(60, 12)).unwrap(), c.agregar_punto(Punto2::de_enteros(90, 30)).unwrap());
    let linea = c.agregar_linea(extremos.0, extremos.1, 0).unwrap();
    let circulos = [(30, 60, 6), (70, 60, 4)].map(|(x, y, r)| {
        let p = c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
        c.agregar_circulo(p, Q64::de_entero(r), 0).unwrap()
    });
    let punto = c.agregar_punto(Punto2::de_enteros(100, 70)).unwrap();
    a.dibujar(&Pantalla_::nueva().s(), 0);
    (a, Figuras { rect, esquinas, linea, extremos, circulos, punto })
}

/// Ayudas del panel de restricciones: (para poner, ya puestas).
fn botones_panel(a: &App) -> (Vec<String>, Vec<String>) {
    let (mut poner, mut puestas) = (Vec::new(), Vec::new());
    a.paneles.botones(IdPanel::Restricciones, |t, clase| if clase == Clase::Puesta { puestas.push(t.into()) } else { poner.push(t.into()) });
    (poner, puestas)
}

/// Arrastra de `desde` a `hasta` con el ratón.
fn arrastrar(a: &mut App, desde: Point2D, hasta: Point2D) {
    a.evento(&Evento::MouseMove(desde));
    a.evento(&Evento::MouseClick(desde));
    a.evento(&Evento::MouseMove(Point2D::new((desde.x + hasta.x) / 2, (desde.y + hasta.y) / 2)));
    a.evento(&Evento::MouseMove(hasta));
    a.evento(&Evento::MouseSuelto(hasta));
}

#[test]
fn panel_de_restricciones_ofrece_lo_mismo_que_el_boton_derecho() {
    use crate::cinta::Comando;
    use crate::diseno::Accion as Ac;
    let (mut a, f) = app_con_figuras();
    let es_relacion = |x: Ac| {
        matches!(
            x,
            Ac::Horizontal | Ac::Vertical | Ac::Paralelo | Ac::Perpendicular | Ac::Igual | Ac::Tangente | Ac::Concentrico | Ac::Coincidente | Ac::PuntoMedio | Ac::Simetrico | Ac::Fijar | Ac::Cota | Ac::CotaH | Ac::CotaV
        )
    };
    let selecciones: Vec<Vec<Sel>> = vec![
        vec![Sel::Entidad(f.linea)],
        vec![Sel::Entidad(f.linea), Sel::Entidad(f.rect[0])],
        vec![Sel::Entidad(f.circulos[0])],
        vec![Sel::Entidad(f.circulos[0]), Sel::Entidad(f.circulos[1])],
        vec![Sel::Entidad(f.linea), Sel::Entidad(f.circulos[1])],
        vec![Sel::Punto(f.punto)],
        vec![Sel::Punto(f.punto), Sel::Punto(f.extremos.0)],
        vec![Sel::Punto(f.punto), Sel::Entidad(f.linea)],
        vec![Sel::Punto(f.punto), Sel::Entidad(f.circulos[0])],
        vec![Sel::Punto(f.punto), Sel::Punto(f.esquinas[0]), Sel::Entidad(f.linea)],
        vec![Sel::Punto(f.punto), Sel::Punto(f.esquinas[0]), Sel::Punto(f.esquinas[2])],
        vec![Sel::Entidad(f.rect[0]), Sel::Entidad(f.rect[1]), Sel::Entidad(f.rect[2])],
    ];
    for sel in &selecciones {
        a.diseno.elegir_varios(sel);
        a.dibujar(&Pantalla_::nueva().s(), 0);
        let mut menu = Vec::new();
        crate::contextual::ordenes_con(a.diseno.contexto().0, |o| {
            if matches!(o.cmd, Comando::Diseno(x) if es_relacion(x)) {
                menu.push(String::from(o.texto));
            }
        });
        let (poner, _) = botones_panel(&a);
        assert_eq!(poner, menu, "con {sel:?}");
        assert!(a.paneles.visible(IdPanel::Restricciones));
    }
    // Sin nada elegido, acoplado se ve igual (con su aviso) y sin botones.
    a.diseno.elegir_varios(&[]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(a.paneles.visible(IdPanel::Restricciones));
    assert_eq!(botones_panel(&a), (vec![], vec![]));
    assert_eq!(a.area_franja().h, ALTO_FRANJA, "en el sketch hay franja");
}

#[test]
fn el_panel_pone_y_quita_restricciones_con_clics() {
    let (mut a, f) = app_con_figuras();
    a.diseno.elegir_varios(&[Sel::Entidad(f.linea)]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let (poner, puestas) = botones_panel(&a);
    assert_eq!(poner, ["Horizontal", "Vertical", "Cota"]);
    assert!(puestas.is_empty());
    let b = a.paneles.centro_boton(IdPanel::Restricciones, "Horizontal").unwrap();
    assert!(a.area_franja().contains(b), "acoplado, en la franja");
    clic_en(&mut a, b);
    let y = |a: &App, p: u16| a.diseno.croquis.p(p).y;
    assert_eq!(y(&a, f.extremos.0), y(&a, f.extremos.1), "quedó horizontal");
    assert_eq!(a.diseno.seleccion(), &[Sel::Entidad(f.linea)], "el clic en el panel no toca lo elegido");
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let (_, puestas) = botones_panel(&a);
    assert_eq!(puestas, ["Quitar: Horizontal"]);
    // Quitarla: la línea se queda donde está, pero ya no está atada.
    let q = a.paneles.centro_boton(IdPanel::Restricciones, "Quitar: Horizontal").unwrap();
    clic_en(&mut a, q);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(botones_panel(&a).1.is_empty());
    assert_eq!(y(&a, f.extremos.0), y(&a, f.extremos.1));
    assert!(a.diseno.deshacer(), "se deshace como cualquier cambio");
    a.diseno.elegir_varios(&[Sel::Entidad(f.linea)]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert_eq!(botones_panel(&a).1, ["Quitar: Horizontal"]);
    // Un punto de la línea también la muestra; el punto suelto, no.
    a.diseno.elegir_varios(&[Sel::Punto(f.extremos.1)]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert_eq!(botones_panel(&a).1, ["Quitar: Horizontal"]);
    a.diseno.elegir_varios(&[Sel::Punto(f.punto)]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(botones_panel(&a).1.is_empty());
}

#[test]
fn panel_se_suelta_flotando_y_vuelve_a_la_franja() {
    let (mut a, f) = app_con_figuras();
    assert_eq!(a.paneles.lugar(IdPanel::Restricciones), Lugar::Acoplado(2), "Edición, Vista, Restricciones");
    let arriba = a.area_diseno().y;
    // Sacarlo de la franja: flota donde se soltó y la franja se cierra.
    let agarre = a.paneles.centro_agarre(IdPanel::Restricciones);
    let r0 = a.paneles.rect(IdPanel::Restricciones);
    let (dx, dy) = (agarre.x - r0.x, agarre.y - r0.y);
    arrastrar(&mut a, agarre, Point2D::new(700, 500));
    assert_eq!(a.paneles.lugar(IdPanel::Restricciones), Lugar::Flotante(Point2D::new(700 - dx, 500 - dy)));
    assert_eq!(a.area_diseno().y, arriba, "la franja se queda: nada salta");
    // Flotando, sin nada que ofrecer se esconde; con algo elegido aparece ahí.
    a.diseno.elegir_varios(&[]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(!a.paneles.visible(IdPanel::Restricciones));
    a.diseno.elegir_varios(&[Sel::Entidad(f.linea)]);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(a.paneles.visible(IdPanel::Restricciones));
    assert_eq!(a.paneles.rect(IdPanel::Restricciones).x, 700 - dx);
    // Un clic en un botón flotante también pone la relación (y no llega al dibujo).
    let b = a.paneles.centro_boton(IdPanel::Restricciones, "Vertical").unwrap();
    clic_en(&mut a, b);
    assert_eq!(a.diseno.croquis.p(f.extremos.0).x, a.diseno.croquis.p(f.extremos.1).x);
    // No se sale de la pantalla, ni por la derecha ni por arriba.
    let pantalla = Rect::new(0, 0, W, H);
    for destino in [Point2D::new(W as i32 - 1, H as i32 - 1), Point2D::new(0, 0)] {
        let agarre = a.paneles.centro_agarre(IdPanel::Restricciones);
        arrastrar(&mut a, agarre, destino);
        a.dibujar(&Pantalla_::nueva().s(), 0);
        let r = a.paneles.rect(IdPanel::Restricciones);
        assert!(r.x >= 0 && r.y >= 0 && r.right() <= pantalla.right() && r.bottom() <= pantalla.bottom(), "{r:?}");
    }
    // Soltarlo sobre la franja lo acopla. La franja va entre los botones de
    // la cinta y sus pestañas.
    assert_eq!(a.area_franja().y, a.area_cinta().bottom() as i32);
    assert_eq!(a.area_pestanas_cinta().y, a.area_franja().bottom() as i32);
    assert_eq!(a.area_diseno().y, a.area_pestanas_cinta().bottom() as i32);
    let agarre = a.paneles.centro_agarre(IdPanel::Restricciones);
    let franja = a.area_franja();
    arrastrar(&mut a, agarre, Point2D::new(2, franja.centro().y));
    assert_eq!(a.paneles.lugar(IdPanel::Restricciones), Lugar::Acoplado(0), "soltado a la izquierda de todos, va primero");
    assert_eq!(a.paneles.lugar(IdPanel::Edicion), Lugar::Acoplado(1));
    let r = a.paneles.rect(IdPanel::Restricciones);
    assert!(r.x < a.paneles.rect(IdPanel::Edicion).x && a.area_franja().contains(r.centro()));
}

#[test]
fn franja_en_todo_el_trabajo() {
    // Como al arrancar: en el bloque 3D, sin sketch, la franja y los de uso continuo ya se ven.
    let mut a = std::boxed::Box::new(App::nueva(W, H, Config::default(), memoria(), None, 0));
    a.evento(&Evento::MouseClick(Point2D::new(5, 5)));
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(a.diseno.vista_3d() && !a.diseno.en_sketch());
    assert_eq!(a.area_franja().h, ALTO_FRANJA);
    assert!(a.paneles.visible(IdPanel::Edicion) && a.paneles.visible(IdPanel::Vista));
    assert!(!a.paneles.visible(IdPanel::Restricciones), "fuera del sketch no hay relaciones");
    assert!(a.paneles.flechas().is_none(), "entran todos");
    // Centrados en la franja.
    let (e, v) = (a.paneles.rect(IdPanel::Edicion), a.paneles.rect(IdPanel::Vista));
    let (izq, der) = (e.x, W as i32 - v.right() as i32);
    assert!((izq - der).abs() <= 2, "{izq} {der}");
    // En el sketch aparece Restricciones; en el programa, Vista sigue.
    let (mut a, _) = app_con_figuras();
    assert!(a.paneles.visible(IdPanel::Restricciones));
    a.fijar_modo(Modo::Programa);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert_eq!(a.area_franja().h, ALTO_FRANJA, "siempre está");
    assert!(a.paneles.visible(IdPanel::Vista) && a.paneles.visible(IdPanel::Edicion));
    assert!(!a.paneles.visible(IdPanel::Restricciones));
    let mut copiar = false;
    a.paneles.botones(IdPanel::Edicion, |t, _| copiar |= t.starts_with("Copiar"));
    assert!(copiar, "en el programa, la edición es del texto");
}

#[test]
fn panel_vista_cambia_el_estilo_y_lo_muestra() {
    let (mut a, _) = app_con_figuras();
    a.diseno.fijar_3d(true);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let b = a.paneles.centro_boton(IdPanel::Vista, "Alambre (solo aristas)").unwrap();
    clic_en(&mut a, b);
    assert_eq!(a.diseno.estilo, render3d::EstiloVista::Alambre);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let mut encendido = Vec::new();
    a.paneles.botones(IdPanel::Vista, |t, c| if c == Clase::Encendido { encendido.push(String::from(t)) });
    assert_eq!(encendido, ["Alambre (solo aristas)"]);
}

#[test]
fn si_no_entran_los_paneles_hay_flechitas() {
    let ancho = 700;
    let mut a = std::boxed::Box::new(App::nueva(ancho, H, Config::default(), memoria(), None, 0));
    a.evento(&Evento::MouseClick(Point2D::new(5, 5)));
    a.fijar_modo(Modo::Diseno);
    a.cargar_herramientas(None);
    a.diseno.terminar();
    a.diseno.nuevo_trabajo(Bloque { tipo: 0, largo: Q64::de_entero(120), ancho: Q64::de_entero(80), espesor: Q64::de_entero(20) });
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let (izq, der) = a.paneles.flechas().expect("no entran los tres en 700 px");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.evento(&Evento::MouseMove(der.centro()));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/paneles_flechitas.png"), &pant.s()).ok();
    }
    let ocultos = |a: &App| IDS.iter().filter(|&&i| a.paneles.oculto(i)).count();
    assert!(ocultos(&a) > 0);
    assert!(!a.paneles.oculto(IdPanel::Edicion), "se empieza por el primero");
    // Ningún panel visible se mete en las flechitas ni se sale de la franja.
    let franja = a.area_franja();
    for &i in &IDS {
        if a.paneles.visible(i) {
            let r = a.paneles.rect(i);
            assert!(r.x >= 0 && r.right() as i32 <= izq.x, "{i:?} {r:?}");
            assert!(franja.contains(r.centro()));
        }
    }
    // La de la derecha muestra los que siguen; la de la izquierda vuelve.
    clic_en(&mut a, der.centro());
    clic_en(&mut a, der.centro());
    assert!(!a.paneles.oculto(IdPanel::Restricciones), "llegó al último");
    assert!(a.paneles.oculto(IdPanel::Edicion));
    clic_en(&mut a, izq.centro());
    clic_en(&mut a, izq.centro());
    assert!(!a.paneles.oculto(IdPanel::Edicion));
    // Un clic en las flechitas no llega al dibujo.
    assert!(a.diseno.seleccion().is_empty() && a.diseno.en_sketch());
    // Sacar uno a flotar hace lugar.
    let agarre = a.paneles.centro_agarre(IdPanel::Edicion);
    arrastrar(&mut a, agarre, Point2D::new(300, 500));
    a.dibujar(&Pantalla_::nueva().s(), 0);
    assert!(a.paneles.visible(IdPanel::Edicion));
}

#[test]
fn lugar_de_los_paneles_se_guarda_y_se_lee() {
    let tmp = Tmp::nueva("paneles");
    let ruta = tmp.ruta("paneles.conf");
    let mut a = app_trabajo(120, 80, 20);
    a.config.ruta_paneles = TextoFijo::de(&ruta);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let agarre = a.paneles.centro_agarre(IdPanel::Restricciones);
    arrastrar(&mut a, agarre, Point2D::new(600, 420));
    let lugar = a.paneles.lugar(IdPanel::Restricciones);
    assert!(matches!(lugar, Lugar::Flotante(_)));
    let texto = std::fs::read(&ruta).expect("se guardó al soltarlo");
    assert!(String::from_utf8_lossy(&texto).contains("restricciones = flotante "));
    let mut b = app_trabajo(120, 80, 20);
    b.cargar_paneles(&texto);
    assert_eq!(b.paneles.lugar(IdPanel::Restricciones), lugar);
    // Lo que no se entiende no cambia nada.
    b.cargar_paneles(b"restricciones = flotante 10\nrestricciones = volando\notro = acoplado 0\n\xff\n");
    assert_eq!(b.paneles.lugar(IdPanel::Restricciones), lugar);
    b.cargar_paneles(b"# comentario\n restricciones = acoplado 3 \n");
    assert_eq!(b.paneles.lugar(IdPanel::Restricciones), Lugar::Acoplado(2), "acoplados sin huecos");
}


/// Agujeros de Ø`d10`/10 mm en el sketch donde se está.
fn agujeros_en_sketch(a: &mut App, centros: &[(i64, i64)], d10: i64) -> Vec<u16> {
    let c = &mut *a.diseno.croquis;
    centros
        .iter()
        .map(|&(x, y)| {
            let p = c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
            c.agregar_circulo(p, Q64::de_fraccion(d10, 20), 0).unwrap()
        })
        .collect()
}

/// Abre Cortar sobre `e` y pasa por las herramientas que ofrece el panel
/// hasta una que diga `buscada` (devuelve todas las que vio).
fn elegir_herramienta(a: &mut App, e: &[u16], buscada: &str) -> Vec<String> {
    let sel: Vec<crate::diseno::Sel> = e.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
    a.diseno.fijar_3d(false);
    a.diseno.elegir_varios(&sel);
    a.ejecutar(id::CORTAR_EXTRUSION);
    let p = a.diseno.centro_herr().expect("el panel tiene el renglón de la herramienta");
    let mut vistas = vec![a.diseno.herr_en_panel()];
    for k in 1..9 {
        if vistas.last().unwrap().contains(buscada) {
            break;
        }
        clic_en(a, p);
        let Some(o) = a.diseno.centro_opcion(k) else { break };
        clic_en(a, o);
        vistas.push(a.diseno.herr_en_panel());
    }
    vistas
}

/// Abre la lista desplegable que está en `cabeza` y elige su opción `k`.
fn elegir_en_lista(a: &mut App, cabeza: Point2D, k: usize) {
    clic_en(a, cabeza);
    let o = a.diseno.centro_opcion(k).expect("la lista se abrió");
    clic_en(a, o);
}

#[test]
fn cada_maquinado_lleva_su_herramienta() {
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 10, 10, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    let agujeros = agujeros_en_sketch(&mut a, &[(85, 20), (85, 60)], 50);
    assert!(maquinar(&mut a, &agujeros, TipoExtrusion::Corte, 18));
    // De fábrica, la fresa activa.
    assert_eq!(a.diseno.herr_de_fila("Rebaje prof. 5").as_deref(), Some("T1 Fresa plana 6"));
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 pasante").as_deref(), Some("T1 Fresa plana 6"));
    assert_eq!(a.diseno.extra_fila("Agujero Ø5 pasante").as_deref(), Some("×2"));

    // A los agujeros se les ofrece la broca de su diámetro.
    let vistas = elegir_herramienta(&mut a, &agujeros, "T4 Broca 5");
    assert!(vistas.last().unwrap().contains("T4 Broca 5"), "{vistas:?}");
    assert!(vistas[0].contains("auto (T1"), "empieza en la automática: {vistas:?}");
    // La lista abierta va encima del lienzo y dice cuál está elegida.
    let p = a.diseno.centro_herr().unwrap();
    clic_en(&mut a, p);
    assert!(a.diseno.centro_opcion(0).is_some(), "la lista se abrió");
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    if let Ok(dir) = std::env::var("CAPTURAS") {
        rustgraph_png::guardar_surface_png(&format!("{dir}/panel_lista_herr.png"), &pant.s()).ok();
    }
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.centro_opcion(0).is_none(), "Esc cierra la lista");
    assert!(a.diseno.en_comando(), "y el comando sigue");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 pasante").as_deref(), Some("T4 Broca 5"));
    // Al rebaje no: se le ofrecen solo las fresas.
    let vistas = elegir_herramienta(&mut a, &[r], "nunca");
    assert!(vistas.iter().all(|v| !v.contains("Broca") && !v.contains("Grabador")), "{vistas:?}");
    assert!(vistas.iter().any(|v| v.contains("T2 Fresa plana 3")), "{vistas:?}");
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.diseno.herr_de_fila("Rebaje prof. 5").as_deref(), Some("T1 Fresa plana 6"), "Esc no cambió nada");

    // Cambiar la profundidad no le cambia la herramienta.
    a.diseno.fijar_3d(false);
    let sel: Vec<crate::diseno::Sel> = agujeros.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
    a.diseno.elegir_varios(&sel);
    a.ejecutar(id::CORTAR_EXTRUSION);
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "12");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 prof. 12").as_deref(), Some("T4 Broca 5"));
    // Deshacer y rehacer la llevan con el maquinado.
    assert!(a.diseno.deshacer());
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 pasante").as_deref(), Some("T4 Broca 5"));
    assert!(a.diseno.deshacer());
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 pasante").as_deref(), Some("T1 Fresa plana 6"));
    assert!(a.diseno.rehacer() && a.diseno.rehacer());
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 prof. 12").as_deref(), Some("T4 Broca 5"));

    // Se guarda en el trabajo.
    let mut texto = Vec::new();
    a.diseno.escribir(|b| texto.extend_from_slice(b));
    let mut b = app_trabajo(10, 10, 10);
    b.diseno.leer(&texto).unwrap();
    assert_eq!(b.diseno.herr_de_fila("Agujero Ø5 prof. 12").as_deref(), Some("T4 Broca 5"));

    // El proceso perfora con la broca y rebaja con la fresa.
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let op = |capa: &str| *a.proceso.operaciones.iter().find(|o| o.capa.como_str() == capa).unwrap_or_else(|| panic!("falta {capa}"));
    let (agu, reb) = (op("CORTE 12"), op("CORTE 5"));
    assert_eq!((agu.tipo, agu.herramienta), (cam_biblioteca::proceso::TipoOperacion::Perforado, 4));
    assert_eq!((reb.tipo, reb.herramienta), (cam_biblioteca::proceso::TipoOperacion::Vaciado, 1));
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    assert!(String::from_utf8_lossy(a.editor.texto()).contains("T4"), "cambia a la broca");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    for (x, y) in [(85., 20.), (85., 60.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 12.).abs() < 0.6, "agujero perforado a 12 (más la punta): {z}");
        assert!(a.sim.altura(x + 3.5, y).unwrap().abs() < 0.01, "la broca no ensancha el agujero");
    }
    assert!((a.sim.altura(35., 30.).unwrap() + 5.).abs() < 0.02, "rebaje");
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
}

#[test]
fn dos_caras_no_es_3d_y_el_arbol_sigue_con_herramientas() {
    let mut a = app_trabajo(63, 41, 22);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 8, 8, 35, 33);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    assert_eq!(a.diseno.herr_de_fila("Rebaje prof. 6").as_deref(), Some("T1 Fresa plana 6"));
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let e = circulo_en_sketch(&mut a, 50, 11, 5);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 8));
    // Dos caras: cada una es su recorrido, cada maquinado con su herramienta.
    assert_eq!(a.diseno.herr_de_fila("Rebaje prof. 6").as_deref(), Some("T1 Fresa plana 6"));
}

fn con_alt(a: &mut App, k: u32) {
    a.evento(&Evento::TeclaPresionada(codigo::ALT_IZQ));
    tecla(a, k);
    a.evento(&Evento::TeclaLiberada(codigo::ALT_IZQ));
}

#[test]
fn atajos_del_teclado() {
    use crate::render3d::EstiloVista;
    const F1: u32 = 59;
    let mut a = app_trabajo(100, 60, 20);
    // Alt+1…7: las siete vistas estándar (se mira desde la dirección dada).
    let r3 = 1.0 / 3f64.sqrt();
    for (k, nombre, desde) in [
        (2, "Superior", [0.0, 0.0, 1.0]),
        (3, "Frente", [0.0, -1.0, 0.0]),
        (4, "Fondo", [0.0, 1.0, 0.0]),
        (5, "Inferior", [0.0, 0.0, -1.0]),
        (6, "Lateral derecho", [1.0, 0.0, 0.0]),
        (7, "Lateral izquierdo", [-1.0, 0.0, 0.0]),
        (8, "Isométrica", [r3, -r3, r3]),
    ] {
        con_alt(&mut a, k);
        assert_eq!(a.diseno.nombre_vista(), nombre);
        assert!(a.diseno.vista_3d());
        let (_, _, h) = a.diseno.camara.ejes();
        let f = |q: Q64| q.0 as f64 / 18_446_744_073_709_551_616.0;
        let h = [f(h.x), f(h.y), f(h.z)];
        assert!((0..3).all(|i| (h[i] - desde[i]).abs() < 1e-4), "{nombre}: {h:?}");
    }
    // Alt+P: la anterior, y otra vez vuelve.
    con_alt(&mut a, 25);
    assert_eq!(a.diseno.nombre_vista(), "Lateral izquierdo");
    con_alt(&mut a, 25);
    assert_eq!(a.diseno.nombre_vista(), "Isométrica");
    // F2 aleja a la mitad, Alt+F2 al 80 %, Alt+F1 encuadra.
    let e = a.diseno.camara.escala;
    tecla(&mut a, F1 + 1);
    assert!((a.diseno.camara.escala.0 as f64 / e.0 as f64 - 0.5).abs() < 1e-6);
    con_alt(&mut a, F1 + 1);
    assert!((a.diseno.camara.escala.0 as f64 / e.0 as f64 - 0.4).abs() < 1e-6);
    con_alt(&mut a, F1);
    assert!((a.diseno.camara.escala.0 as f64 / e.0 as f64 - 1.0).abs() < 1e-6, "encuadrar vuelve al tamaño");
    // Alt+S sombreado ↔ alambre; Ctrl+T translucidez.
    assert_eq!(a.diseno.estilo, EstiloVista::Solido);
    con_alt(&mut a, 31);
    assert_eq!(a.diseno.estilo, EstiloVista::Alambre);
    con_alt(&mut a, 31);
    assert_eq!(a.diseno.estilo, EstiloVista::Solido);
    con_ctrl(&mut a, 20, false);
    assert_eq!(a.diseno.estilo, EstiloVista::Transparente);
    con_ctrl(&mut a, 20, false);
    assert_eq!(a.diseno.estilo, EstiloVista::Solido);
    assert!(!matches!(a.modal, Modal::Herramientas), "Ctrl+T ya no abre la biblioteca");
    // F5 borra lo elegido; Ctrl+Z lo trae.
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let e = circulo_en_sketch(&mut a, 30, 30, 5);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(e)]);
    let antes = a.diseno.croquis.vivos_entidades().count();
    tecla(&mut a, F1 + 4);
    assert_eq!(a.diseno.croquis.vivos_entidades().count(), antes - 1);
    // F9 ya no genera (muestra los ejes): el editor no cambia.
    tecla(&mut a, F1 + 8);
    assert!(a.editor.texto().is_empty());
}

#[test]
fn f1_zoom_ventana_en_3d_y_en_el_sketch() {
    const F1: u32 = 59;
    let q = |v: Q64| v.0 as f64 / 18_446_744_073_709_551_616.0;
    let mut a = app_trabajo(100, 60, 20);
    let mut pant = Pantalla_::nueva();
    con_alt(&mut a, 8); // isométrica
    a.dibujar(&pant.s(), 0);
    let util = a.diseno.lienzo_util();
    // Ventana de 120 × 60 px centrada en la esquina de arriba del bloque.
    let (ab, _) = a.diseno.esquinas_bloque().unwrap();
    let (x, y, z) = (ab[0].redondear(), ab[1].redondear(), ab[2].redondear() + 20);
    let c = a.diseno.punto_3d(x, y, z);
    let e0 = a.diseno.camara.escala;
    tecla(&mut a, F1);
    assert!(a.diseno.esperando_ventana());
    arrastrar(&mut a, Point2D::new(c.x - 60, c.y - 30), Point2D::new(c.x + 60, c.y + 30));
    assert!(!a.diseno.esperando_ventana(), "la ventana terminó el gesto");
    let f = (util.w as f64 / 120.0).min(util.h as f64 / 60.0);
    assert!((q(a.diseno.camara.escala) / q(e0) - f).abs() < 1e-6, "llena el lienzo: {}", q(a.diseno.camara.escala) / q(e0));
    let ahora = a.diseno.punto_3d(x, y, z);
    let centro = util.centro();
    // El centro de la ventana ya venía redondeado a píxeles (±½ px): el zoom lo agranda f veces.
    let tol = (f / 2.0).ceil() as i32 + 1;
    assert!((ahora.x - centro.x).abs() <= tol && (ahora.y - centro.y).abs() <= tol, "el centro de la ventana va al centro: {ahora:?} vs {centro:?}");
    // Dos clics; Esc cancela sin tocar nada; un clic en el mismo lugar no es ventana.
    let e1 = a.diseno.camara;
    tecla(&mut a, F1);
    a.evento(&Evento::MouseClick(centro));
    a.evento(&Evento::MouseClick(Point2D::new(centro.x + 2, centro.y + 2)));
    assert!(a.diseno.esperando_ventana(), "2 px no es una ventana: sigue esperando");
    tecla(&mut a, codigo::ESC);
    assert!(!a.diseno.esperando_ventana());
    assert_eq!(a.diseno.camara, e1);
    tecla(&mut a, F1);
    a.evento(&Evento::MouseClick(Point2D::new(centro.x - 40, centro.y - 40)));
    a.evento(&Evento::MouseSuelto(Point2D::new(centro.x - 40, centro.y - 40)));
    a.evento(&Evento::MouseClick(Point2D::new(centro.x + 40, centro.y + 40)));
    assert!(!a.diseno.esperando_ventana());
    assert!((q(a.diseno.camara.escala) / q(e1.escala) - (util.w as f64 / 80.0).min(util.h as f64 / 80.0)).abs() < 1e-6);
    // RePág / AvPág: acercan y alejan alrededor del centro (6/5 en 3D).
    let e2 = a.diseno.camara.escala;
    tecla(&mut a, codigo::RE_PAG);
    assert!((q(a.diseno.camara.escala) / q(e2) - 1.2).abs() < 1e-6);
    tecla(&mut a, codigo::AV_PAG);
    assert!((q(a.diseno.camara.escala) / q(e2) - 1.0).abs() < 1e-6);

    // En el sketch (2D): la ventana llena el lienzo igual.
    let mut a = app_diseno();
    a.dibujar(&pant.s(), 0);
    let util = a.diseno.lienzo_util();
    let o = a.diseno.punto_en_pantalla(motor::q64::Punto2::ORIGEN);
    let d = (a.diseno.punto_en_pantalla(motor::q64::Punto2::new(Q64::de_entero(10), Q64::CERO)).x - o.x) as f64;
    tecla(&mut a, F1);
    arrastrar(&mut a, Point2D::new(o.x - 50, o.y - 50), Point2D::new(o.x + 50, o.y + 50));
    let o2 = a.diseno.punto_en_pantalla(motor::q64::Punto2::ORIGEN);
    let centro = util.centro();
    assert!((o2.x - centro.x).abs() <= 1 && (o2.y - centro.y).abs() <= 1, "{o2:?} vs {centro:?}");
    let d2 = (a.diseno.punto_en_pantalla(motor::q64::Punto2::new(Q64::de_entero(10), Q64::CERO)).x - o2.x) as f64;
    let f = (util.w as f64 / 100.0).min(util.h as f64 / 100.0);
    assert!((d2 / d - f).abs() < 0.05 * f, "10 mm: {d} px → {d2} px (f = {f})");
    // RePág en 2D: 5/4.
    let d3 = |a: &App| (a.diseno.punto_en_pantalla(motor::q64::Punto2::new(Q64::de_entero(100), Q64::CERO)).x - a.diseno.punto_en_pantalla(motor::q64::Punto2::ORIGEN).x) as f64;
    let antes = d3(&a);
    tecla(&mut a, codigo::RE_PAG);
    assert!((d3(&a) / antes - 1.25).abs() < 0.02, "{} / {antes}", d3(&a));
}

#[test]
fn f1_zoom_ventana_en_el_programa() {
    const F1: u32 = 59;
    let mut a = app(Config::default());
    a.editor.insertar(PROGRAMA.as_bytes());
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let (_, area) = a.areas();
    let c = area.centro();
    let e0 = a.vista.camara.escala;
    tecla(&mut a, F1);
    assert!(a.vista.esperando_ventana());
    a.dibujar(&pant.s(), 0);
    arrastrar(&mut a, Point2D::new(c.x - 50, c.y - 25), Point2D::new(c.x + 50, c.y + 25));
    assert!(!a.vista.esperando_ventana());
    let f = (area.w as f64 / 100.0).min(area.h as f64 / 50.0);
    let r = a.vista.camara.escala.0 as f64 / e0.0 as f64;
    assert!((r - f).abs() < 1e-6, "{r} vs {f}");
    // RePág en el programa es del editor: la vista no cambia.
    let e1 = a.vista.camara.escala;
    tecla(&mut a, codigo::RE_PAG);
    assert_eq!(a.vista.camara.escala, e1);
}

/// La vista del programa muestra sus avisos con los carteles del catálogo: el error del G-code
/// abajo en rojo y, con F1, la indicación de la ventana arriba en el acento.
#[test]
fn la_vista_del_programa_avisa_con_carteles() {
    const F1: u32 = 59;
    let mut a = app(Config::default());
    a.editor.insertar(b"G1 X1 F100\nG2 X5 Y0 I1 J0\n");
    let mut pant = Pantalla_::nueva();
    a.frame(&pant.s(), 0);
    a.dibujar(&pant.s(), 0);
    assert!(a.vista.error().is_some(), "el arco no cierra: error en la línea 2");
    let (_, area) = a.areas();
    let color = |c: rustgraph_render::Rgb| {
        let mut v = [0u32; 1];
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), c);
        v[0]
    };
    let cuenta = |px: &[u32], c: u32, y0: i32, y1: i32| (y0..y1).flat_map(|y| (area.x..area.right() as i32).map(move |x| (x, y))).filter(|&(x, y)| px[(y * W as i32 + x) as usize] == c).count();
    let (rojo, acento) = (color(a.paleta().destructivo), color(a.paleta().acento));
    let abajo = area.bottom() as i32;
    assert!(cuenta(&pant.px, rojo, abajo - 80, abajo - 40) > 2000, "el cartel rojo del error");
    tecla(&mut a, F1);
    a.dibujar(&pant.s(), 0);
    assert!(cuenta(&pant.px, acento, area.y + 50, area.y + 95) > 2000, "el cartel de la ventana");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        rustgraph_png::guardar_surface_png(&format!("{dir}/carteles_programa.png"), &pant.s()).ok();
    }
}

#[test]
fn f9_ejes_alt_f9_gnomones_y_barra_de_estado() {
    const F1: u32 = 59;
    let mut a = app_diseno();
    let mut pant = Pantalla_::nueva();
    a.dibujar(&pant.s(), 0);
    let util = a.diseno.lienzo_util();
    let o = a.diseno.punto_en_pantalla(motor::q64::Punto2::ORIGEN);
    // Lejos del origen, sobre la recta del eje X: solo con F9 hay eje.
    let (x, y) = (util.right() as i32 - 60, o.y);
    let px = |p: &Pantalla_| p.px[(y as u32 * W + x as u32) as usize] & 0xFF_FFFF;
    let rojo = 0xDC_50_46;
    assert_ne!(px(&pant), rojo);
    assert!(!a.diseno.ejes_largos());
    tecla(&mut a, F1 + 8);
    assert!(a.diseno.ejes_largos());
    a.dibujar(&pant.s(), 0);
    assert_eq!(px(&pant), rojo, "el eje X cruza todo el lienzo");
    tecla(&mut a, F1 + 8);
    assert!(!a.diseno.ejes_largos());
    // Alt+F9: gnomones, en 2D y en 3D (con F9 también), sin romper el dibujo.
    con_alt(&mut a, F1 + 8);
    assert!(a.diseno.gnomones());
    tecla(&mut a, F1 + 8);
    a.dibujar(&pant.s(), 0);
    a.diseno.fijar_3d(true);
    a.dibujar(&pant.s(), 0);
    con_alt(&mut a, F1 + 8);
    assert!(!a.diseno.gnomones());
    // Barra de estado: X Y Z del cursor y los planos.
    let mut a = app_trabajo(100, 60, 20);
    con_alt(&mut a, 2); // arriba: el rayo cae derecho sobre z = 0
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(30, 20, 0);
    a.evento(&Evento::MouseMove(p));
    let mut t: crate::config::TextoFijo<200> = crate::config::TextoFijo::vacio();
    a.diseno.estado_vista(&mut t);
    let t = t.como_str();
    assert!(t.contains("Plano constr.") && t.contains("Plano herr. Arriba") && t.contains("Cero Arriba") && t.contains("Sólido"), "{t}");
    let num = |eje: &str| -> f64 {
        let i = t.find(eje).unwrap() + eje.len();
        t[i..].split_whitespace().next().unwrap().replace(',', ".").parse().unwrap()
    };
    let paso = 1.0 / q64_a_f(a.diseno.camara.escala);
    assert!((num("X ") - 30.0).abs() <= paso && (num("Y ") - 20.0).abs() <= paso && num("Z ").abs() < 1e-9, "{t}");
    a.dibujar(&pant.s(), 0);
}

fn q64_a_f(v: Q64) -> f64 {
    v.0 as f64 / 18_446_744_073_709_551_616.0
}

#[test]
fn boton_del_medio_rota_alrededor_de_la_pieza() {
    let mut a = app_trabajo(100, 60, 20);
    let mut pant = Pantalla_::nueva();
    a.diseno.fijar_3d(true);
    a.dibujar(&pant.s(), 0);
    // Un punto de la cara de arriba del bloque, lejos del centro de la vista.
    let (ab, _) = a.diseno.esquinas_bloque().unwrap();
    let (x, y, z) = (ab[0].redondear() + 80, ab[1].redondear() + 45, ab[2].redondear() + 20);
    let arriba = a.diseno.punto_3d(x, y, z);
    let medio = |a: &mut App, desde: Point2D, hasta: Point2D| {
        a.evento(&Evento::MouseMedio(desde));
        a.evento(&Evento::MouseMove(Point2D::new((desde.x + hasta.x) / 2, (desde.y + hasta.y) / 2)));
        a.evento(&Evento::MouseMove(hasta));
        a.evento(&Evento::MouseMedioSuelto(hasta));
    };
    let antes = a.diseno.camara;
    medio(&mut a, arriba, Point2D::new(arriba.x + 60, arriba.y + 25));
    assert_ne!(a.diseno.camara.orientacion, antes.orientacion, "giró");
    let ahora = a.diseno.punto_3d(x, y, z);
    assert!((ahora.x - arriba.x).abs() <= 2 && (ahora.y - arriba.y).abs() <= 2, "el punto de la pieza quedó quieto: {arriba:?} → {ahora:?}");
    assert_eq!(a.diseno.nombre_vista(), "", "ya no es una vista estándar");
    // Con Mayús desplaza: no gira.
    let o = a.diseno.camara.orientacion;
    a.evento(&Evento::TeclaPresionada(codigo::MAYUS_IZQ));
    medio(&mut a, ahora, Point2D::new(ahora.x + 30, ahora.y));
    a.evento(&Evento::TeclaLiberada(codigo::MAYUS_IZQ));
    assert_eq!(a.diseno.camara.orientacion, o);
    let corrido = a.diseno.punto_3d(x, y, z);
    assert!((corrido.x - ahora.x - 30).abs() <= 1 && (corrido.y - ahora.y).abs() <= 1, "{ahora:?} → {corrido:?}");
    // Alt+1 vuelve a una vista estándar exacta.
    con_alt(&mut a, 2);
    assert_eq!(a.diseno.nombre_vista(), "Superior");
}

#[test]
fn el_gestor_sigue_al_trabajo() {
    use crate::gestor::OrigenOp;
    use cam_biblioteca::proceso::{Profundidad, TipoOperacion};
    let mut a = app_trabajo(160, 100, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 150, 90);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    let rebaje = rect_en_sketch(&mut a, 25, 25, 75, 75);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6));
    // Una línea en GRABADO: capa suelta, también es una operación.
    let c = &mut *a.diseno.croquis;
    let capa = c.agregar_capa("GRABADO").unwrap();
    let (p, q) = (c.agregar_punto(Punto2::de_enteros(100, 30)).unwrap(), c.agregar_punto(Punto2::de_enteros(140, 30)).unwrap());
    c.agregar_linea(p, q, capa).unwrap();
    assert!(a.gestor.is_none(), "sin máquina todavía");
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let g = a.gestor.as_ref().expect("Mecanizar elige Fresadora");
    assert_eq!(g.maquina, crate::gestor::TipoMaquina::Fresadora);
    let ops: Vec<(TipoOperacion, String)> = g.ops().iter().map(|o| (o.op.tipo, String::from(o.comentario.como_str()))).collect();
    assert_eq!(ops, [(TipoOperacion::Grabado, "GRABADO".into()), (TipoOperacion::Vaciado, "Rebaje prof. 6".into()), (TipoOperacion::ContornoExterior, "Contorno pasante".into())], "{ops:?}");
    assert!(matches!(g.ops()[1].origen, OrigenOp::Maquinado { .. }) && g.ops()[0].origen == OrigenOp::Capa(cam_biblioteca::nombre::Nombre::nuevo("GRABADO")));
    assert!((0..3).all(|i| a.operacion_sucia(i) == Some(true)), "nunca se generaron");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    assert!((0..3).all(|i| a.operacion_sucia(i) == Some(false)), "Generar las deja al día");
    // Más hondo el rebaje: su operación se actualiza y queda sucia; las otras no.
    a.modal = Modal::Ninguno;
    a.fijar_modo(Modo::Diseno);
    a.diseno.fijar_3d(false);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 9));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let g = a.gestor.as_ref().unwrap();
    assert_eq!(g.ops().len(), 3);
    assert_eq!(g.ops()[1].op.profundidad, Profundidad::Fija(Q64::de_entero(9)));
    assert_eq!((a.operacion_sucia(0), a.operacion_sucia(1), a.operacion_sucia(2)), (Some(false), Some(true), Some(false)));
    // Se guarda con el trabajo y vuelve igual.
    let t = Tmp::nueva("gestor");
    let ruta = t.ruta("tapa.croquis");
    a.fijar_modo(Modo::Diseno);
    assert!(a.guardar_diseno_como(ruta.as_bytes()));
    let guardado = a.gestor;
    let mut b = app_trabajo(10, 10, 10);
    assert!(b.abrir_diseno(ruta.as_bytes()), "{:?}", b.texto_modal());
    assert_eq!(b.gestor, guardado, "el gestor vuelve igual");
    // Un archivo sin gestor abre sin él; uno con el gestor roto avisa la línea.
    let texto = std::fs::read_to_string(&ruta).unwrap();
    let sin = &texto[..texto.find("maquina ").unwrap()];
    std::fs::write(&ruta, sin).unwrap();
    assert!(b.abrir_diseno(ruta.as_bytes()));
    assert!(b.gestor.is_none());
    std::fs::write(&ruta, texto.replace("tipo = vaciado", "tipo = taladrar")).unwrap();
    assert!(!b.abrir_diseno(ruta.as_bytes()));
    let m = b.texto_modal().unwrap();
    assert!(m.contains("tipo de operación desconocido") && m.contains("Línea "), "{m}");
}

#[test]
fn el_panel_de_trayectorias_se_maneja_con_el_raton() {
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(160, 100, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 150, 90);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    let rebaje = rect_en_sketch(&mut a, 25, 25, 75, 75);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6));
    // Sin máquina, Alt+O avisa.
    con_alt(&mut a, 24);
    assert!(a.texto_modal().unwrap().contains("Máquina"));
    a.modal = Modal::Ninguno;
    // Máquina → Fresadora: grupo con las operaciones y el gestor a la vista.
    a.ejecutar(id::MAQUINA_1);
    assert_eq!(a.modal, Modal::Ninguno);
    assert_eq!(a.modo(), Modo::Diseno);
    let n = a.gestor.as_ref().unwrap().ops().len();
    assert_eq!(n, 2);
    assert!(a.diseno.mostrando_trayectorias());
    a.dibujar(&pant.s(), 0);
    let area = a.diseno.rect_cuerpo_panel();
    let g = a.gestor.unwrap();
    // Clic en la segunda operación (el contorno) y subirla.
    let p = a.panel_tray.centro_op(area, &g, 1).unwrap();
    clic_en(&mut a, p);
    assert_eq!(a.panel_tray.elegidas, 0b10);
    clic_en(&mut a, crate::trayectorias::PanelTrayectorias::centro_boton(area, 11));
    let g = a.gestor.as_ref().unwrap();
    assert_eq!(g.ops()[0].op.tipo, TipoOperacion::ContornoExterior, "subió");
    assert_eq!(a.panel_tray.elegidas, 0b01, "la elección la sigue");
    // Regenerar la elegida: sale su G-code y solo ella queda al día.
    clic_en(&mut a, crate::trayectorias::PanelTrayectorias::centro_boton(area, 2));
    assert!(!a.editor.texto().is_empty(), "{:?}", a.texto_modal());
    assert_eq!((a.operacion_sucia(0), a.operacion_sucia(1)), (Some(false), Some(true)), "solo la elegida");
    assert_eq!(a.proceso.operaciones.len(), 1, "el G-code es de la elegida");
    // Elegir las sucias y regenerarlas: todas al día.
    a.modal = Modal::Ninguno;
    a.fijar_modo(Modo::Diseno);
    a.dibujar(&pant.s(), 0);
    clic_en(&mut a, crate::trayectorias::PanelTrayectorias::centro_boton(area, 1));
    assert_eq!(a.panel_tray.elegidas, 0b10);
    clic_en(&mut a, crate::trayectorias::PanelTrayectorias::centro_boton(area, 3));
    assert!(a.sucias().iter().all(|s| !s), "regeneradas");
    a.panel_tray.elegidas = 0b01;
    // Alt+T oculta la elegida (el resumen del G-code se cierra antes).
    assert!(matches!(a.modal, Modal::Mensaje { .. }));
    a.modal = Modal::Ninguno;
    a.fijar_modo(Modo::Diseno);
    con_alt(&mut a, 20);
    let g = a.gestor.as_ref().unwrap();
    assert!(!g.ops()[0].visible && g.ops()[1].visible);
    // Alt+O oculta y muestra el gestor.
    con_alt(&mut a, 24);
    assert!(!a.diseno.mostrando_trayectorias());
    con_alt(&mut a, 24);
    assert!(a.diseno.mostrando_trayectorias());
    // Borrar la elegida.
    a.dibujar(&pant.s(), 0);
    clic_en(&mut a, crate::trayectorias::PanelTrayectorias::centro_boton(area, 14));
    assert_eq!(a.gestor.as_ref().unwrap().ops().len(), 1);
    rustgraph_png::guardar_surface_png(&format!("{}/panel_tray.png", std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into())), &pant.s()).ok();
}

#[test]
fn el_gestor_ve_los_cambios_del_trabajo_y_el_3d() {
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(160, 100, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let rebaje = rect_en_sketch(&mut a, 25, 25, 75, 75);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert_eq!(a.sucias()[0], false);
    // Cambiar el trabajo con el gestor a la vista: al soltar, la operación ya está sucia.
    a.fijar_modo(Modo::Diseno);
    a.diseno.fijar_3d(false);
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 8));
    a.dibujar(&pant.s(), 0);
    let centro = a.diseno.punto_3d(80, 50, 0);
    a.evento(&Evento::MouseSuelto(centro));
    assert_eq!(a.sucias()[0], true, "se ve enseguida, sin Mecanizar");
    // Post: regenera y pide dónde guardar el programa.
    a.accion_trayectorias(AccionTray::Post);
    assert!(matches!(a.modal, Modal::Dialogo(_)), "{:?}", a.texto_modal());
    assert_eq!(a.sucias()[0], false);
    a.modal = Modal::Ninguno;
    // Backplot: regenera y reproduce.
    a.fijar_modo(Modo::Diseno);
    a.accion_trayectorias(AccionTray::Backplot);
    assert_eq!(a.modo(), Modo::Programa);
    assert!(a.reproduccion.reproduciendo());

    // Un trabajo en dos caras: el gestor tiene las operaciones de la cara que se mecaniza
    // (cada cara es el recorrido de su croquis; nada del modelo 3D).
    let mut b = app_trabajo(63, 41, 22);
    assert!(b.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut b, 8, 8, 35, 33);
    assert!(maquinar(&mut b, &[r], TipoExtrusion::Corte, 6));
    assert!(b.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let e = circulo_en_sketch(&mut b, 50, 11, 5);
    assert!(maquinar(&mut b, &[e], TipoExtrusion::Corte, 8));
    b.ejecutar(id::MAQUINA_1);
    let g = b.gestor.as_ref().unwrap();
    assert_eq!(g.ops().len(), 1, "la de arriba");
    b.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    b.modal = Modal::Ninguno;
    assert!(!b.sucias()[0], "{:?}", b.texto_modal());
    // Cambia la de arriba: queda sucia.
    b.fijar_modo(Modo::Diseno);
    assert!(b.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    assert!(maquinar(&mut b, &[r], TipoExtrusion::Corte, 7));
    assert!(b.preparar_gestor(true));
    assert!(b.sucias()[0]);
}

#[test]
fn propiedades_del_grupo_de_maquina() {
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert!(!a.sucias()[0]);
    // Proceso, con un trabajo y su gestor, abre las propiedades en Stock.
    a.ejecutar(id::PROCESO);
    assert_eq!(a.modal, Modal::PropiedadesGrupo);
    // Z seguro: Tab hasta el campo (Stock tiene el cero, la cara, el origen de trabajo, Z
    // seguro y Sobrepasada), borrar y escribir 12.
    for _ in 0..4 {
        tecla(&mut a, codigo::TAB);
    }
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "12");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::Ninguno, "{:?}", a.ventana_propiedades_error());
    assert_eq!(a.gestor.as_ref().unwrap().stock.z_seguro, Q64::de_entero(12));
    assert!(a.sucias()[0], "cambió el stock: la operación queda sucia");
    // Un valor inválido no se acepta: la ventana sigue abierta y lo dice.
    a.accion_trayectorias(AccionTray::Propiedades(2));
    for _ in 0..4 {
        tecla(&mut a, codigo::TAB);
    }
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "0");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::PropiedadesGrupo);
    assert!(a.ventana_propiedades_error().contains("Z seguro"));
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.gestor.as_ref().unwrap().stock.z_seguro, Q64::de_entero(12), "Cancelar no toca nada");
    // Archivos: Post propone el nombre y la extensión del grupo.
    let g = a.gestor.as_mut().unwrap();
    g.archivos.nombre_nc = crate::config::TextoFijo::de("tapa");
    g.archivos.extension = crate::config::TextoFijo::de("tap");
    a.accion_trayectorias(AccionTray::Post);
    assert!(matches!(a.modal, Modal::Dialogo(_)));
    assert_eq!(a.nombre_programa_post().como_str(), "tapa.tap");
}

#[test]
fn el_origen_de_trabajo_se_elige_y_va_al_programa() {
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert!(String::from_utf8_lossy(a.editor.texto()).contains("\nG21 G90 G17 G54\n"), "de fábrica, G54");
    assert!(a.gestor.as_ref().unwrap().titulo(0).como_str().contains("[Cero: Arriba · G54]"));
    // En las propiedades del grupo (Stock): el origen va tras la cara. Dos abajo: G56.
    a.fijar_modo(Modo::Diseno);
    a.accion_trayectorias(AccionTray::Propiedades(2));
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/propiedades_stock.png"), &pant.s()).ok();
    }
    for _ in 0..3 {
        tecla(&mut a, codigo::TAB);
    }
    tecla(&mut a, codigo::ABAJO);
    tecla(&mut a, codigo::ABAJO);
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::Ninguno, "{:?}", a.ventana_propiedades_error());
    assert_eq!(a.gestor.as_ref().unwrap().stock.origen_trabajo, 3);
    assert!(a.sucias()[0], "otro origen: la operación queda sucia");
    // El título de la operación (el del diálogo) lo dice junto a la cara.
    assert!(a.gestor.as_ref().unwrap().titulo(0).como_str().contains("[Cero: Arriba · G56]"));
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(g.contains("\nG21 G90 G17 G56\n"), "{g}");
    assert!(!a.sucias()[0]);
    // Se guarda y se lee, en el gestor y en el proceso.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|b| texto.extend_from_slice(b));
    let t = core::str::from_utf8(&texto).unwrap();
    assert!(t.contains("stock.origen_trabajo = G56\n"), "{t}");
    assert_eq!(crate::gestor::GrupoMaquina::leer(t).unwrap().stock.origen_trabajo, 3);
    let mut p = Vec::new();
    a.proceso.escribir(|l| p.extend_from_slice(l));
    assert_eq!(cam_biblioteca::proceso::Proceso::leer(&p).unwrap().setup.origen_trabajo, 3);
    // La simulación lo corre (G56 no mueve nada: el CAM simula desde el cero de pieza).
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert_eq!(cam_biblioteca::proceso::origen_de("g59"), Some(6));
    assert_eq!(cam_biblioteca::proceso::origen_de("G53"), None);
}

#[test]
fn el_enlace_de_cada_operacion_llega_al_g_code() {
    use crate::gestor::{Altura, ModoAltura};
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::Refrigerante;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("G0 Z1\nG1 Z"), "de fábrica, en rápido hasta 1 mm sobre el tope:\n{g}");
    assert!(g.contains("G0 Z5\n"), "retiro al Z seguro del stock:\n{g}");
    // Despeje 40 y refrigerante: la operación queda sucia y el programa los lleva.
    let o = a.gestor.as_mut().unwrap().op_mut(0).unwrap();
    o.enlace.despeje = Some(Altura { valor: Q64::de_entero(40), modo: ModoAltura::Absoluto });
    o.op.refrigerante = Refrigerante::Inundacion;
    assert!(a.sucias()[0]);
    a.fijar_modo(Modo::Diseno);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("M8\nG0 Z40\n") && g.contains("G0 Z40\nM9\n"), "{g}");
    assert!(!a.sucias()[0]);
    // Y la simulación sigue cortando lo mismo.
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!((a.sim.altura(40., 35.).unwrap() + 5.).abs() < 0.02);
}

#[test]
fn el_dialogo_de_operacion_se_abre_desde_el_arbol() {
    use crate::dialogo_operacion::Pagina;
    use crate::trayectorias::{AccionTray, PanelTrayectorias};
    use cam_biblioteca::proceso::Refrigerante;
    let mut a = app_trabajo(120, 80, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    a.fijar_modo(Modo::Diseno);
    a.dibujar(&pant.s(), 0);
    let area = a.diseno.rect_cuerpo_panel();
    let g = a.gestor.unwrap();
    assert!(a.panel_tray.centro_hijo(area, &g, 0, 0).is_none(), "sin elegir no se despliega");
    // Elegir la operación la despliega; «Parámetros» abre el diálogo.
    let p = a.panel_tray.centro_op(area, &g, 0).unwrap();
    clic_en(&mut a, p);
    a.dibujar(&pant.s(), 0);
    let p = a.panel_tray.centro_hijo(area, &g, 0, 0).expect("desplegada");
    clic_en(&mut a, p);
    assert_eq!(a.modal, Modal::Operacion);
    a.dibujar(&pant.s(), 0);
    let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
    rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_corte.png"), &pant.s()).ok();
    tecla(&mut a, codigo::ESC);
    for (pg, nombre) in [(Pagina::Enlace, "enlace"), (Pagina::Herramienta, "herramienta")] {
        a.accion_trayectorias(AccionTray::Editar(0, pg));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_{nombre}.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Corte));
    // Esc no cambia nada.
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.modal, Modal::Ninguno);
    assert!(!a.sucias()[0]);
    // Enter acepta sin cambios: sigue al día.
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Enlace));
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::Ninguno, "{}", a.ventana_operacion_error());
    assert!(!a.sucias()[0], "aceptar sin cambios no ensucia");
    // Un cambio en el enlace ensucia la operación. El Tab salta el despeje (apagado)
    // y el retiro (asociativo, toma el Z seguro): cae en el plano de avance.
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Enlace));
    tecla(&mut a, codigo::TAB);
    for _ in 0..8 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "3");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::Ninguno, "{}", a.ventana_operacion_error());
    assert_eq!(a.gestor.as_ref().unwrap().ops()[0].enlace.plano_avance.valor, Q64::de_entero(3));
    assert!(a.sucias()[0], "cambió el enlace: sucia");
    // Bloqueada: no se abre.
    a.gestor.as_mut().unwrap().op_mut(0).unwrap().bloqueada = true;
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Corte));
    assert!(a.texto_modal().unwrap().contains("bloqueada"));
    assert_eq!(a.gestor.as_ref().unwrap().ops()[0].op.refrigerante, Refrigerante::DelMaterial, "el de siempre: según el material");
    let _ = PanelTrayectorias::centro_boton(area, 0);
}



#[test]
fn renombrar_un_grupo_de_trayectorias_en_el_arbol() {
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.fijar_modo(Modo::Diseno);
    a.dibujar(&pant.s(), 0);
    let area = a.diseno.rect_cuerpo_panel();
    let g = a.gestor.unwrap();
    let p = a.panel_tray.centro_grupo(area, &g, 0).unwrap();
    // Primer clic elige el grupo; el segundo abre el nombre.
    clic_en(&mut a, p);
    assert!(!a.panel_tray.renombrando());
    clic_en(&mut a, p);
    assert!(a.panel_tray.renombrando());
    a.dibujar(&pant.s(), 0);
    // Las teclas son del nombre (Alt+O no oculta el panel, F5 no borra).
    for _ in 0..40 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "interior 2");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.panel_tray.renombrando());
    assert_eq!(a.gestor.as_ref().unwrap().grupos()[0].como_str(), "interior 2");
    // Esc deja el nombre como estaba.
    clic_en(&mut a, p);
    assert!(a.panel_tray.renombrando());
    escribir(&mut a, " xx");
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.gestor.as_ref().unwrap().grupos()[0].como_str(), "interior 2");
    // Vacío: avisa y queda el anterior.
    a.accion_trayectorias(AccionTray::Renombrar(0, crate::config::TextoFijo::de("   ")));
    assert!(a.texto_modal().unwrap().contains("vacío"));
    a.modal = Modal::Ninguno;
    assert_eq!(a.gestor.as_ref().unwrap().grupos()[0].como_str(), "interior 2");
    // Se guarda con el trabajo.
    let mut texto = std::vec::Vec::new();
    a.gestor.as_ref().unwrap().escribir(|b| texto.extend_from_slice(b));
    let texto = String::from_utf8(texto).unwrap();
    assert!(texto.contains("grupo = interior 2"), "{texto}");
}

#[test]
fn perforados_con_ciclos_fijos_en_la_fresadora_y_expandidos_en_el_router() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::{CicloPerforado, TipoOperacion};
    for (maquina, fijos) in [(id::MAQUINA_1, true), (id::MAQUINA_2, false)] {
        let mut a = app_trabajo(120, 80, 18);
        assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
        let agujeros = agujeros_en_sketch(&mut a, &[(85, 20), (85, 60), (30, 40)], 50);
        assert!(maquinar(&mut a, &agujeros, TipoExtrusion::Corte, 12));
        elegir_herramienta(&mut a, &agujeros, "T4 Broca 5");
        tecla(&mut a, codigo::ENTER);
        a.ejecutar(maquina);
        let g = a.gestor.as_ref().unwrap();
        assert_eq!(g.archivos.ciclos_fijos, fijos);
        let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::Perforado).expect("perforado con la broca");
        a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
        a.modal = Modal::Ninguno;
        let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
        assert_eq!(t.contains(" G83 Z"), fijos, "{t}");
        assert_eq!(t.contains("G80"), fijos, "{t}");
        // La simulación con material entiende el ciclo: tres agujeros a 12 (más la punta), sin choques.
        a.ejecutar(id::VERIFICAR);
        assert_eq!(a.sim.choques(), crate::material::Choques::default());
        for (x, y) in [(85., 20.), (85., 60.), (30., 40.)] {
            let z = a.sim.altura(x, y).unwrap();
            assert!((z + 12.).abs() < 0.6, "agujero a 12: {z}");
        }
        let mal = programa_contra_la_pieza(&a);
        assert!(mal.is_empty(), "{mal}");
        // Cambiar el ciclo ensucia la operación; G81 sale como ciclo o expandido.
        a.fijar_modo(Modo::Diseno);
        if fijos {
            let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
            let mut pant = Pantalla_::nueva();
            a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
            a.dibujar(&pant.s(), 0);
            rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_perforado.png"), &pant.s()).ok();
            tecla(&mut a, codigo::ESC);
            a.accion_trayectorias(AccionTray::Propiedades(0));
            a.dibujar(&pant.s(), 0);
            rustgraph_png::guardar_surface_png(&format!("{capturas}/propiedades_archivos.png"), &pant.s()).ok();
            tecla(&mut a, codigo::ESC);
        }
        a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.perforado.ciclo = CicloPerforado::Taladrado;
        assert!(a.sucias()[i]);
        a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: true });
        a.modal = Modal::Ninguno;
        let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
        assert_eq!(t.contains(" G81 Z"), fijos, "{t}");
        assert!(!a.sucias()[i]);
    }
}

#[test]
fn agujeros_elegidos_a_mano_y_de_otra_operacion() {
    use crate::gestor::huella_punto;
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let hondos = agujeros_en_sketch(&mut a, &[(20, 20), (60, 20), (100, 20)], 50);
    assert!(maquinar(&mut a, &hondos, TipoExtrusion::Corte, 12));
    elegir_herramienta(&mut a, &hondos, "T4 Broca 5");
    tecla(&mut a, codigo::ENTER);
    let bajos = agujeros_en_sketch(&mut a, &[(20, 60), (100, 60)], 50);
    assert!(maquinar(&mut a, &bajos, TipoExtrusion::Corte, 4));
    elegir_herramienta(&mut a, &bajos, "T4 Broca 5");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let perf: Vec<usize> = (0..g.ops().len()).filter(|&i| g.ops()[i].op.tipo == TipoOperacion::Perforado).collect();
    assert_eq!(perf.len(), 2, "un perforado por profundidad");
    let hondo = *perf.iter().find(|&&i| g.ops()[i].op.profundidad == cam_biblioteca::proceso::Profundidad::Fija(Q64::de_entero(12))).unwrap();
    let bajo = *perf.iter().find(|&&i| i != hondo).unwrap();
    // A mano: solo el de la derecha y después el de la izquierda (el del medio no).
    {
        let o = a.gestor.as_mut().unwrap().op_mut(hondo).unwrap();
        o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(100, 20)));
        o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(20, 20)));
    }
    // El bajo toma los agujeros del hondo (los mismos dos, a su profundidad).
    let origen_hondo = a.gestor.as_ref().unwrap().ops()[hondo].origen;
    a.gestor.as_mut().unwrap().op_mut(bajo).unwrap().agujeros.de = Some(origen_hondo);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    let xy: Vec<&str> = t.lines().filter(|l| l.starts_with("G0 X")).collect();
    assert_eq!(xy, ["G0 X100 Y20", "G0 X20 Y20", "G0 X100 Y20", "G0 X20 Y20"], "dos perforados sobre los mismos dos agujeros, en el orden elegido:\n{t}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!((a.sim.altura(100., 20.).unwrap() + 12.).abs() < 0.6);
    assert!(a.sim.altura(60., 20.).unwrap().abs() < 0.01, "el del medio no se perfora");
    assert!(a.sim.altura(20., 60.).unwrap().abs() < 0.01, "los bajos van sobre los agujeros del hondo");
    // Si cambia la elección del hondo, las dos quedan sucias.
    a.fijar_modo(Modo::Diseno);
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(hondo as u8, crate::dialogo_operacion::Pagina::Geometria));
        assert_eq!(a.modal, Modal::Operacion);
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_geometria.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.gestor.as_mut().unwrap().op_mut(hondo).unwrap().agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(60, 20)));
    assert!(a.sucias()[hondo] && a.sucias()[bajo]);
    // Un agujero elegido que desaparece del dibujo se avisa.
    a.gestor.as_mut().unwrap().op_mut(hondo).unwrap().agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(7, 7)));
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(a.texto_modal().unwrap().contains("ya no están"), "{:?}", a.texto_modal());
}

#[test]
fn fresado_circular_con_agujeros_elegidos_a_mano() {
    use crate::gestor::huella_punto;
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    // Dos de Ø10 a los costados y uno de Ø16 en el medio.
    let mut todos = agujeros_en_sketch(&mut a, &[(20, 20), (100, 20)], 100);
    todos.extend(agujeros_en_sketch(&mut a, &[(60, 20)], 160));
    assert!(maquinar(&mut a, &todos, TipoExtrusion::Corte, 4));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = (0..g.ops().len()).find(|&i| g.ops()[i].op.profundidad == cam_biblioteca::proceso::Profundidad::Fija(Q64::de_entero(4))).expect("la operación de los agujeros");
    {
        let o = a.gestor.as_mut().unwrap().op_mut(i).unwrap();
        o.op.tipo = TipoOperacion::FresadoCircular;
        o.tipo_manual = true; // como al elegirlo en la página Tipo
        o.op.agujeros.diametro = Q64::CERO; // el del círculo del dibujo
        // A mano: el de la derecha y el del medio (el de la izquierda no).
        assert!(o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(100, 20))));
        assert!(o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(60, 20))));
    }
    // La página Geometría vale ahora para el fresado circular (y dice «fresan»).
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Geometria));
        assert_eq!(a.modal, Modal::Operacion);
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_geometria_circular.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.modal = Modal::Ninguno;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    // Cada uno con su diámetro: la fresa de 6 va por R2 en el de Ø10 y por R5 en el de Ø16.
    let mut v = Vec::new();
    cam_biblioteca::trayectoria::recorrer(t.as_bytes(), motor::q64::Punto3::ORIGEN, Q64::CERO, |m| v.push(*m)).unwrap();
    let mut centros: Vec<(i64, i64, i64)> = v
        .iter()
        .filter_map(|m| match m.tramo {
            cam_biblioteca::trayectoria::Tramo::Arco(c) => Some(((c.centro.x.0 >> 64) as i64, (c.centro.y.0 >> 64) as i64, ((c.radio * Q64::de_entero(1000)).0 >> 64) as i64)),
            _ => None,
        })
        .collect();
    centros.sort();
    centros.dedup();
    assert!(centros.iter().all(|c| c.0 != 20), "el de la izquierda no se fresa:\n{t}");
    assert!(centros.iter().any(|c| c.0 == 100 && c.2 == 2000), "el de la derecha, por R2: {centros:?}");
    assert!(centros.iter().any(|c| c.0 == 60 && c.2 == 5000), "el del medio, por R5 (su Ø16): {centros:?}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!(a.sim.altura(100., 20.).unwrap() < -3.0, "el de la derecha queda hecho");
    assert!(a.sim.altura(60. + 7.5, 20.).unwrap() < -3.0, "el del medio llega a su pared (R8)");
    assert!(a.sim.altura(60. + 9.5, 20.).unwrap().abs() < 0.01, "y no la pasa");
    assert!(a.sim.altura(20., 20.).unwrap().abs() < 0.01, "el de la izquierda queda sin hacer");
}

#[test]
fn contorno_con_pasadas_laterales_y_sobremetal() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 110, 70);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::ContornoExterior).expect("contorno de la pieza");
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let simple = String::from_utf8_lossy(a.editor.texto()).into_owned();
    // Dos de desbaste a 2 mm, una de acabado a 0,5 solo al fondo, 0,3 de sobremetal en la pared.
    a.fijar_modo(Modo::Diseno);
    a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.contorno = cam_biblioteca::proceso::ParamContorno {
        sobremetal_pared: Q64::de_fraccion(3, 10),
        pasadas_desbaste: 2,
        separacion_desbaste: Q64::de_entero(2),
        pasadas_acabado: 1,
        separacion_acabado: Q64::de_fraccion(1, 2),
        acabado_solo_al_fondo: true,
        ..cam_biblioteca::proceso::ParamContorno::DE_FABRICA
    };
    assert!(a.sucias()[i]);
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_contorno.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.lines().count() > simple.lines().count(), "más pasadas, más programa");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    // La pared queda 0,3 afuera de la medida: el borde de la pieza (x = 10) no se cortó.
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    assert!(a.sim.altura(9.8, 40.).unwrap() > 17.9 - 18.0 - 0.01, "queda sobremetal en la pared");
    assert!(a.sim.altura(9.5, 40.).unwrap() < -17.0, "más afuera, cortado");
}

#[test]
fn contorno_con_entrada_y_salida() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::generador::{EntradaSalida, Guia};
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 110, 70);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::ContornoExterior).unwrap();
    let guia = Guia { largo_recta: Q64::de_entero(4), perpendicular: false, radio_arco: Q64::de_entero(4), barrido_arco: Q64::de_entero(90) };
    a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.contorno.entrada_salida = EntradaSalida { entrada: guia, salida: guia, solape: Q64::UNO };
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("chocaban"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.contains("G3 ") || t.contains("G2 "), "{t}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "la entrada y la salida no muerden la pieza: {mal}");
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.fijar_modo(Modo::Diseno);
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::EntradaSalida));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_entrada.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    // Se guarda con el trabajo.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|b| texto.extend_from_slice(b));
    let leido = crate::gestor::GrupoMaquina::leer(core::str::from_utf8(&texto).unwrap()).unwrap();
    assert_eq!(leido.ops()[i].op.contorno.entrada_salida.entrada, guia);
}

#[test]
fn compensacion_en_el_control_simulada_con_la_tabla_de_radios() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::generador::{EntradaSalida, Guia, TipoCompensacion};
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 110, 70);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    a.ejecutar(id::MAQUINA_1);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::ContornoExterior).unwrap();
    let t = g.ops()[i].op.herramienta;
    let guia = Guia { largo_recta: Q64::de_entero(8), perpendicular: false, radio_arco: Q64::de_entero(6), barrido_arco: Q64::de_entero(90) };
    {
        let c = &mut a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.contorno;
        c.entrada_salida = EntradaSalida { entrada: guia, salida: guia, solape: Q64::UNO };
        c.compensacion = TipoCompensacion::Control;
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let texto = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(texto.contains(&format!("G41 D{t} G1 X")) && texto.contains("G40 G1 X"), "{texto}");
    // El programa va sobre la geometría: la esquina de la pieza (10, 70) está en el programa.
    assert!(texto.contains("X10 Y70"), "{texto}");
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.fijar_modo(Modo::Diseno);
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_compensacion.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    // La tabla de radios tiene el radio de la herramienta: la verificación no muerde.
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "con D = radio, el control llega a la pieza justa: {mal}");
    // Control negativo: sin la tabla (D = 0), la fresa iría por la línea y mordería la pieza.
    a.fijar_modo(Modo::Diseno);
    a.fijar_radios_para_pruebas([Q64::CERO; cam_biblioteca::trayectoria::MAX_REGISTROS_D]);
    a.ejecutar(id::VERIFICAR);
    let mal = programa_contra_la_pieza(&a);
    assert!(!mal.is_empty(), "sin el radio en la tabla, la simulación muestra la mordida");
    // La misma herramienta en el control y por desgaste a la vez: error claro.
    a.fijar_modo(Modo::Diseno);
    let j = a.gestor.as_mut().unwrap().copiar_despues(i).unwrap();
    a.gestor.as_mut().unwrap().op_mut(j).unwrap().op.contorno.compensacion = TipoCompensacion::Desgaste;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(a.texto_modal().unwrap().contains("registro D"), "{:?}", a.texto_modal());
}

#[test]
fn chaflan_2d_sobre_la_pieza() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::{Chaflan, TipoOperacion};
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 110, 70);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::ContornoExterior).unwrap();
    // Primero el contorno pasante, después el chaflán con la V de 90° sobre la misma pieza.
    let j = a.gestor.as_mut().unwrap().copiar_despues(i).unwrap();
    let v = a.biblioteca.iter().find(|f| f.herramienta.tipo == cam_biblioteca::herramienta::TipoHerramienta::Grabador).unwrap().numero_t;
    {
        let o = &mut a.gestor.as_mut().unwrap().op_mut(j).unwrap().op;
        o.herramienta = v;
        o.puentes = 0;
        o.contorno.chaflan = Some(Chaflan { ancho: Q64::UNO, punta: Q64::de_fraccion(1, 2) });
    }
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(j as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_chaflan.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.contains(&format!("T{v} M6")) && t.contains("Z-1.5"), "{t}");
    a.ejecutar(id::VERIFICAR);
    // El modelo del trabajo no tiene el chaflán (arista viva): lo que el chaflán saca
    // cuenta como mordida contra él. Todas tienen que ser del chaflán, ninguna del contorno.
    let ch = a.sim.choques();
    let inicio_chaflan = t.lines().position(|l| l == format!("T{v} M6")).unwrap() as u32 + 1;
    assert_eq!(ch.rapidos, 0);
    assert!(ch.primera_linea.is_none_or(|l| l >= inicio_chaflan), "{ch:?}: el contorno no muerde; el chaflán empieza en la línea {inicio_chaflan}");
    // El chaflán de 1 × 1 en la arista de la pieza (x = 10, arriba en z = 0):
    // a 0,5 adentro la superficie está a −0,5; a 1,5 adentro, sin tocar.
    let z_medio = a.sim.altura(10.5, 40.).unwrap();
    let z_afuera = a.sim.altura(11.5, 40.).unwrap();
    assert!((z_medio + 0.5).abs() < 0.3, "chaflán a 45°: {z_medio}");
    assert!(z_afuera.abs() < 0.05, "más allá del ancho no corta: {z_afuera}");
}

#[test]
fn cajera_con_helice_un_sentido_y_sobremetal() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 80, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::Vaciado).expect("el rebaje es una cajera");
    a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.cajera = cam_biblioteca::proceso::ParamCajera {
        sobremetal_pared: Q64::de_fraccion(1, 2),
        sobremetal_piso: Q64::de_fraccion(1, 2),
        paso_z: Q64::de_entero(2),
        opciones: cam_biblioteca::generador::OpcionesVaciado { estrategia: cam_biblioteca::generador::EstrategiaCajera::UnSentido, de_adentro: true, paso: Q64::de_entero(2), acabados: 2, separacion_acabado: Q64::de_fraccion(1, 2), acabado_solo_al_fondo: false, helice: Q64::de_entero(2), remecanizar: Q64::CERO, solape_abierta: Q64::CERO, angulo: Q64::de_entero(30) },
        ..cam_biblioteca::proceso::ParamCajera::DE_FABRICA
    };
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_cajera.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.lines().any(|l| (l.starts_with("G3 ") || l.starts_with("G2 ")) && l.contains(" Z-")), "entra en hélice:\n{t}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    // El piso queda a 6 − 0,5 = 5,5 y la pared con 0,5 de sobremetal.
    let piso = a.sim.altura(50., 40.).unwrap();
    assert!((piso + 5.5).abs() < 0.05, "piso: {piso}");
    assert!(a.sim.altura(20.3, 40.).unwrap() > -0.01, "a 0,3 de la pared queda material");
    assert!(a.sim.altura(21.0, 40.).unwrap() < -5.0, "a 1 de la pared ya está cortado");
}

#[test]
fn cajera_en_espiral_con_isla_verificada() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::generador::EstrategiaCajera;
    use cam_biblioteca::proceso::TipoOperacion;
    // Relieve: la isla redonda queda en pie y todo el bloque alrededor baja 5 mm
    // (así se hace una isla en el trabajo; cortar el rectángulo y el círculo juntos
    // corta los dos).
    let mut a = app_trabajo(100, 70, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let isla = circulo_en_sketch(&mut a, 50, 35, 15);
    assert!(maquinar(&mut a, &[isla], TipoExtrusion::Saliente, 5));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::Vaciado).expect("el relieve es una cajera");
    {
        let o = &mut a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.cajera.opciones;
        o.estrategia = EstrategiaCajera::Espiral;
        o.helice = Q64::de_entero(2);
    }
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_espiral.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    // Rebajado hasta las esquinas del bloque y entre la isla y los bordes; la isla en pie.
    for (x, y) in [(0.5, 0.5), (99.5, 0.5), (0.5, 69.5), (99.5, 69.5), (50., 12.), (80., 35.), (20., 60.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 5.).abs() < 0.02, "sin rebajar en ({x}, {y}): {z}");
    }
    assert!(a.sim.altura(50., 35.).unwrap().abs() < 0.01, "la isla queda en pie");
}

#[test]
fn cajera_dinamica_con_isla_verificada() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::generador::EstrategiaCajera;
    use cam_biblioteca::proceso::TipoOperacion;
    // El mismo relieve que la espiral, en dinámico: nada muerde, todo rebajado, la isla en pie.
    let mut a = app_trabajo(100, 70, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let isla = circulo_en_sketch(&mut a, 50, 35, 15);
    assert!(maquinar(&mut a, &[isla], TipoExtrusion::Saliente, 5));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::Vaciado).expect("el relieve es una cajera");
    {
        // El dinámico se usa a toda la profundidad (ap grande, ae chico): un solo nivel.
        let c = &mut a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.cajera;
        c.opciones.estrategia = EstrategiaCajera::Dinamico;
        c.paso_z = Q64::de_entero(5);
    }
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_dinamico.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.lines().any(|l| l.starts_with("G2 ") || l.starts_with("G3 ")), "el filtro junta en arcos");
    a.ejecutar(id::VERIFICAR);
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/verificado_dinamico.png"), &pant.s()).ok();
    }
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    for (x, y) in [(0.5, 0.5), (99.5, 0.5), (0.5, 69.5), (99.5, 69.5), (50., 12.), (80., 35.), (20., 60.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 5.).abs() < 0.02, "sin rebajar en ({x}, {y}): {z}");
    }
    assert!(a.sim.altura(50., 35.).unwrap().abs() < 0.01, "la isla queda en pie");
    // Y vuelve igual del archivo.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|l: &[u8]| texto.extend_from_slice(l));
    assert!(String::from_utf8_lossy(&texto).contains("cajera.estrategia = dinamico"));
}

#[test]
fn planeado_de_la_cara_de_arriba() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    // Sin máquina, avisa.
    a.ejecutar(id::PLANEADO);
    assert!(a.texto_modal().unwrap().contains("Máquina"));
    a.modal = Modal::Ninguno;
    a.ejecutar(id::MAQUINA_2);
    a.ejecutar(id::PLANEADO);
    let g = a.gestor.as_ref().unwrap();
    assert_eq!(g.ops()[0].op.tipo, TipoOperacion::Planeado, "el planeado va primero");
    assert_eq!(a.panel_tray.elegidas, 1, "y queda elegido");
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        a.accion_trayectorias(AccionTray::Editar(0, crate::dialogo_operacion::Pagina::Corte));
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_planeado.png"), &pant.s()).ok();
        tecla(&mut a, codigo::ESC);
    }
    a.panel_tray.elegidas = 0;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    let inicio_rebaje = t.lines().position(|l| l.starts_with("(Vaciado") || l.starts_with("(Rebaje")).map_or(u32::MAX, |k| k as u32 + 1);
    a.ejecutar(id::VERIFICAR);
    // Sin sobreespesor, la cara de arriba del trabajo es la del material: lo que planea cuenta
    // como mordida contra el modelo (ver `planeado_con_sobreespesor`). Ningún rápido en
    // material, y las mordidas tienen que ser todas del planeado (antes del rebaje).
    let ch = a.sim.choques();
    assert_eq!(ch.rapidos, 0, "{ch:?}");
    assert!(ch.primera_linea.is_none_or(|l| l < inicio_rebaje), "{ch:?}");
    // Toda la cara queda a −0,5, hasta los bordes; el rebaje a −5.
    for (x, y) in [(0.3, 0.3), (119.7, 0.3), (0.3, 79.7), (119.7, 79.7), (60., 10.), (10., 40.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 0.5).abs() < 0.02, "cara planeada en ({x}, {y}): {z}");
    }
    assert!((a.sim.altura(60., 40.).unwrap() + 5.).abs() < 0.05, "el rebaje");
}

#[test]
fn planeado_con_sobreespesor() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_2);
    // El material sobra 1,5 mm arriba de la pieza: sin planeado, eso queda (se ve en azul) y
    // los rápidos al plano de avance (1 mm sobre la pieza) entran en él: choques de verdad.
    a.gestor.as_mut().unwrap().stock.sobreespesor = Q64::de_fraccion(3, 2);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let ch = a.sim.choques();
    assert!(ch.rapidos > 0 && ch.mordidas == 0, "los rápidos entran en lo que sobra: {ch:?}");
    // Sobra toda la cara menos la cajera: 120 × 80 − 60 × 40 = 7200 mm².
    let sobra = a.sim.sobrante().expect("compara con la pieza");
    assert!(sobra.area > Q64::de_entero(7000), "queda el sobreespesor: {sobra:?}");
    assert!((a.sim.altura(10., 10.).unwrap() - 1.5).abs() < 0.02, "el bloque arranca a +1,5");
    // El planeado nuevo va desde arriba del material hasta la cara de la pieza.
    a.ejecutar(id::PLANEADO);
    let g = a.gestor.as_ref().unwrap();
    assert_eq!(g.ops()[0].op.tipo, TipoOperacion::Planeado);
    let z = g.alturas_resueltas(0);
    assert_eq!((z[3], z[4]), (Some(Q64::de_fraccion(3, 2)), Some(Q64::CERO)), "tope en el stock, fondo en la pieza");
    a.panel_tray.elegidas = 0;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    // Ahora el planeado no muerde: no hay ningún choque y no sobra nada arriba.
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    // Solo las esquinas vivas de la cajera, que ninguna fresa redonda alcanza.
    let sobra = a.sim.sobrante().expect("compara con la pieza");
    assert!(sobra.area < Q64::de_entero(30), "{sobra:?}");
    for (x, y) in [(0.3, 0.3), (119.7, 79.7), (60., 10.), (10., 40.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!(z.abs() < 0.02, "cara planeada a z = 0 en ({x}, {y}): {z}");
    }
    assert!((a.sim.altura(60., 40.).unwrap() + 5.).abs() < 0.05, "el rebaje");
    // Si cambia el sobreespesor, el planeado lo sigue (sus alturas están atadas al stock).
    a.gestor.as_mut().unwrap().stock.sobreespesor = Q64::UNO;
    let z = a.gestor.as_ref().unwrap().alturas_resueltas(0);
    assert_eq!((z[3], z[4]), (Some(Q64::UNO), Some(Q64::CERO)));
    // Se guarda en el archivo del gestor y vuelve.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|l: &[u8]| texto.extend_from_slice(l));
    assert!(String::from_utf8_lossy(&texto).contains("stock.sobreespesor = 1\n"));
}

#[test]
fn remecanizado_limpia_los_rincones_en_la_pieza() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 80, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 4));
    a.ejecutar(id::MAQUINA_2);
    let g = a.gestor.as_ref().unwrap();
    let i = g.ops().iter().position(|o| o.op.tipo == TipoOperacion::Vaciado).unwrap();
    // Con la fresa de 6 sola, el rincón queda (radio 3).
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let antes = a.sim.altura(20.7, 20.7).unwrap();
    assert!(antes > -1.0, "la de 6 no llega al rincón: {antes}");
    // Remecanizado con la de 3, desde la de 6.
    a.fijar_modo(Modo::Diseno);
    let j = a.gestor.as_mut().unwrap().copiar_despues(i).unwrap();
    let chica = a.biblioteca.iter().find(|f| f.herramienta.diametro == Q64::de_entero(3)).unwrap().numero_t;
    {
        let o = &mut a.gestor.as_mut().unwrap().op_mut(j).unwrap().op;
        o.herramienta = chica;
        o.cajera.opciones.remecanizar = Q64::de_entero(6);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    for (x, y) in [(20.7, 20.7), (79.3, 20.7), (20.7, 59.3), (79.3, 59.3)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 4.0).abs() < 0.3, "rincón ({x}, {y}) remecanizado: {z}");
    }
    // Y el remecanizado va solo a los rincones: una entrada por rincón y por nivel (con
    // las vueltas del rincón enlazadas sin levantar), todas dentro de un rincón.
    let ini = t.find(&format!("T{chica} M6")).unwrap();
    let resto = &t[ini..];
    let entradas: Vec<(f64, f64)> = resto
        .lines()
        .filter_map(|l| l.strip_prefix("G0 X"))
        .map(|l| {
            let (x, y) = l.split_once(" Y").unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    // Los niveles, aparte: 4 mm de profundidad con el paso Z de la de 3.
    let paso_z = a.biblioteca.buscar(chica).unwrap().corte.paso_z.0 as f64 / 18_446_744_073_709_551_616.0;
    let niveles = (4.0 / paso_z).ceil() as usize;
    assert_eq!(entradas.len(), 4 * niveles, "una entrada por rincón y por nivel: {entradas:?}");
    let cerca = |v: f64, a: f64, b: f64| (v - a).abs() < 8.0 || (v - b).abs() < 8.0;
    assert!(entradas.iter().all(|&(x, y)| cerca(x, 20.0, 80.0) && cerca(y, 20.0, 60.0)), "todas en un rincón: {entradas:?}");
}

#[test]
fn fresado_circular_helicoidal_y_rosca_en_un_agujero_del_trabajo() {
    use crate::trayectorias::AccionTray;
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    // Un agujero Ø30 de 8 de hondo.
    let ag = circulo_en_sketch(&mut a, 60, 40, 15);
    assert!(maquinar(&mut a, &[ag], TipoExtrusion::Corte, 8));
    a.ejecutar(id::MAQUINA_2);
    let i = 0;
    let previo = a.gestor.as_ref().unwrap().ops()[i].op.tipo;
    // Elegido a mano: fresado circular (por el diálogo).
    a.accion_trayectorias(AccionTray::Editar(i as u8, crate::dialogo_operacion::Pagina::Tipo));
    while a.gestor_en_dialogo_tipo() != TipoOperacion::FresadoCircular {
        a.tipo_siguiente_en_dialogo();
    }
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.modal, Modal::Ninguno, "{:?}", a.texto_modal());
    let o = a.gestor.as_ref().unwrap().ops()[i];
    assert_eq!((o.op.tipo, o.tipo_manual), (TipoOperacion::FresadoCircular, true), "antes era {previo:?}");
    // La sincronización lo respeta.
    assert!(a.preparar_gestor(true));
    assert_eq!(a.gestor.as_ref().unwrap().ops()[i].op.tipo, TipoOperacion::FresadoCircular);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    for (x, y) in [(60., 40.), (60. + 14.7, 40.), (60., 40. - 14.7), (60. - 10., 40. + 10.)] {
        let z = a.sim.altura(x, y).unwrap();
        assert!((z + 8.).abs() < 0.3, "fondo del agujero en ({x}, {y}): {z}");
    }
    // Helicoidal en vez de circular: lo mismo.
    a.fijar_modo(Modo::Diseno);
    a.gestor.as_mut().unwrap().op_mut(i).unwrap().op.tipo = TipoOperacion::MandrinadoHelicoidal;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    assert!(programa_contra_la_pieza(&a).is_empty());
    assert!((a.sim.altura(60. + 14.7, 40.).unwrap() + 8.).abs() < 0.3);
    // Y una rosca M30 × 2 después, sobre el mismo agujero (copia con otro tipo).
    a.fijar_modo(Modo::Diseno);
    let j = a.gestor.as_mut().unwrap().copiar_despues(i).unwrap();
    {
        let o = a.gestor.as_mut().unwrap().op_mut(j).unwrap();
        o.op.tipo = TipoOperacion::FresadoRosca;
        o.tipo_manual = true;
        o.op.agujeros.paso_helice = Q64::de_entero(2);
    }
    {
        let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
        let mut pant = Pantalla_::nueva();
        for (pg, nombre) in [(crate::dialogo_operacion::Pagina::Tipo, "tipo"), (crate::dialogo_operacion::Pagina::Corte, "rosca")] {
            a.accion_trayectorias(AccionTray::Editar(j as u8, pg));
            a.dibujar(&pant.s(), 0);
            rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_{nombre}.png"), &pant.s()).ok();
            tecla(&mut a, codigo::ESC);
        }
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    assert!(!a.texto_modal().unwrap_or("").contains("No se pudo"), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let t = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(t.lines().any(|l| l.starts_with("G3 ") && l.contains(" Z-6 ")), "la rosca sube de a 2 desde −8:\n{t}");
    a.ejecutar(id::VERIFICAR);
    // La rosca corta más allá de la pared del modelo (los filetes): mordidas esperadas,
    // pero ningún rápido en material.
    assert_eq!(a.sim.choques().rapidos, 0);
}

/// Un marco con un agujero, en dos capas.
const DXF_MARCO_AGUJERO: &str = "  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n  8\nMARCO\n 10\n0\n 20\n0\n 11\n100\n 21\n0\n  0\nLINE\n  8\nMARCO\n 10\n100\n 20\n0\n 11\n100\n 21\n60\n  0\nLINE\n  8\nMARCO\n 10\n100\n 20\n60\n 11\n0\n 21\n60\n  0\nLINE\n  8\nMARCO\n 10\n0\n 20\n60\n 11\n0\n 21\n0\n  0\nPOINT\n  8\nAGUJEROS\n 10\n50\n 20\n30\n  0\nENDSEC\n  0\nEOF\n";

/// La sierra: un disco de 200 con brida de 60 y 4 de espesor. El corte pasante de borde a
/// borde atraviesa toda la recta; la ranura de 10 no se pasa de su línea en la superficie (el
/// fondo queda en arco) y tiene el ancho del disco. Un arco en la capa no se puede.
/// El torno: el medio perfil de un DXF (con su eje), la máquina torno del taller y el programa
/// de torno en el editor, verificado con la barra simulada.
#[test]
fn el_torno_hace_la_pieza_del_perfil() {
    let dxf_texto = {
        let linea = |a: (i32, i32), b: (i32, i32)| std::format!("  0\nLINE\n  8\nTORNO\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
        let mut d = String::from("  0\nSECTION\n  2\nENTITIES\n");
        // El eje, la cara del frente, un chaflán, el Ø20, el escalón, el Ø30 y la cara del fondo.
        for (a, b) in [((0, 0), (60, 0)), ((60, 0), (60, 8)), ((60, 8), (58, 10)), ((58, 10), (40, 10)), ((40, 10), (40, 15)), ((40, 15), (10, 15)), ((10, 15), (10, 0))] {
            d += &linea(a, b);
        }
        d + "  0\nENDSEC\n  0\nEOF\n"
    };
    let t = Tmp::nueva("torno");
    let dxf = t.ruta("eje.dxf");
    std::fs::write(&dxf, dxf_texto).unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    a.cargar_maquinas(Some(b"[Torno]\nclase = torno\n[Router]\nclase = router\n"));
    a.elegir_maquina_del_taller(0);
    let modal = a.texto_modal().unwrap_or_default();
    assert!(modal.contains("sin choques y la pieza es el perfil") && modal.contains("Barra de Ø32"), "{modal}");
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    assert!(g.contains("G21 G18 G90 G40 G95 G54") && g.contains("T3131") && g.contains("T3232") && g.contains("(TRONZADO)"), "{g}");
    // El chaflán y el escalón, en diámetro.
    assert!(g.contains("G1 X16 Z0\nG1 X20 Z-2\nG1 X20 Z-20\nG1 X30 Z-20\nG1 X30 Z-50"), "{g}");
    assert_eq!(a.modo, Modo::Programa);
    // La vista recibe la pieza simulada en anillos (la barra, el escalón, el Ø20 y el chaflán).
    let anillos = a.vista.anillos();
    assert!(anillos.len() >= 4, "{}", anillos.len());
    let cerca = |v: Q64, mm: i64| (v - Q64::de_entero(mm)).abs() < Q64::de_fraccion(1, 100);
    assert!(anillos.iter().any(|r| cerca(r.afuera[0], 15) && cerca(r.afuera[1], 15) && r.z0 - r.z1 > Q64::de_entero(25)), "{anillos:?}");
    assert!(anillos.iter().any(|r| cerca(r.afuera[0], 8) && cerca(r.afuera[1], 10)), "{anillos:?}");
    // Proceso, con el programa de torno a la vista: el trabajo de torno. Enter lo acepta y el
    // programa se vuelve a escribir y verificar.
    a.modal = Modal::Ninguno;
    a.ejecutar(id::PROCESO);
    assert_eq!(a.modal, Modal::Torno);
    tecla(&mut a, codigo::ENTER);
    assert!(a.texto_modal().unwrap_or_default().contains("sin choques y la pieza es el perfil"), "{:?}", a.texto_modal());
    // Con una rosca M20 × 1,5 pedida en el Ø20 (después del chaflán), el programa la trae.
    let (mut p, perfil) = a.torno_trabajo.unwrap();
    p.rosca = Some(cam_biblioteca::torno::RoscaPedida { z_frente: Q64::de_entero(-2), z_fondo: Q64::de_entero(-15), paso: Q64::de_fraccion(3, 2) });
    assert!(a.programa_de_torno(p, perfil), "{:?}", a.texto_modal());
    assert!(String::from_utf8(a.editor.texto().to_vec()).unwrap().contains("G32 Z-15 F1.5"));
    // Verificar (la simulación de la fresadora) con el programa de torno a la vista.
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    assert!(a.texto_modal().unwrap_or_default().contains("sin choques y la pieza es el perfil"), "{:?}", a.texto_modal());
    // Un rápido metido en la barra a mano: Verificar lo encuentra.
    a.modal = Modal::Ninguno;
    let malo = g.replacen("(TRONZADO)", "G0 X10 Z-20\n(TRONZADO)", 1);
    let _ = a.editor.cargar_desde(|buf: &mut [u8]| -> Result<usize, ()> {
        buf[..malo.len()].copy_from_slice(malo.as_bytes());
        Ok(malo.len())
    });
    a.ejecutar(id::VERIFICAR);
    assert!(a.texto_modal().unwrap_or_default().contains("toca material sin cortar (en la línea 71)"), "{:?}", a.texto_modal());
    // Sin herramientas de torno en la biblioteca, lo dice.
    a.modal = Modal::Ninguno;
    let _ = a.biblioteca.quitar(31);
    a.elegir_maquina_del_taller(0);
    assert!(a.texto_modal().unwrap_or_default().contains("herramienta de torno"), "{:?}", a.texto_modal());
}

#[test]
fn la_sierra_corta_rectas_con_su_disco() {
    use cam_biblioteca::proceso::{Operacion, Profundidad, TipoOperacion};
    let dxf_texto = {
        let linea = |capa: &str, a: (i32, i32), b: (i32, i32)| std::format!("  0\nLINE\n  8\n{capa}\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
        let mut d = String::from("  0\nSECTION\n  2\nENTITIES\n");
        for (a, b) in [((0, 0), (300, 0)), ((300, 0), (300, 200)), ((300, 200), (0, 200)), ((0, 200), (0, 0))] {
            d += &linea("MARCO", a, b);
        }
        d += &linea("CORTE", (0, 150), (300, 150));
        d += &linea("RANURA", (50, 60), (250, 60));
        d += "  0\nCIRCLE\n  8\nARCO\n 10\n150\n 20\n100\n 40\n10\n";
        d + "  0\nENDSEC\n  0\nEOF\n"
    };
    let t = Tmp::nueva("sierra");
    let dxf = t.ruta("tabla.dxf");
    std::fs::write(&dxf, dxf_texto).unwrap();
    let mut a = app(Config::default());
    let sierra = cam_biblioteca::biblioteca::Biblioteca::leer(b"[T9]\nnombre = Sierra 200\ntipo = sierra\ndiametro = 200\nlargo_corte = 4\nfilos = 48\nbrida = 60\n").unwrap();
    a.biblioteca.agregar(*sierra.buscar(9).unwrap()).unwrap();
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    a.proceso.operaciones = cam_biblioteca::lista::ListaFija::nueva();
    let mut ranura = Operacion::nueva(TipoOperacion::Sierra, Nombre::nuevo("RANURA"), 9);
    ranura.profundidad = Profundidad::Fija(Q64::de_entero(10));
    a.proceso.operaciones.agregar(ranura).unwrap();
    a.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::Sierra, Nombre::nuevo("CORTE"), 9)).unwrap();
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    assert!(g.contains("T9 M6") && g.matches("(SIERRA A 0 GRADOS)").count() == 2, "{g}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let d = a.proceso.desplazamiento();
    let (dx, dy) = (cam_biblioteca::numeros::num(d.x), cam_biblioteca::numeros::num(d.y));
    let z = |x: f64, y: f64| a.sim.altura(x + dx, y + dy).unwrap();
    // La ranura: 10 en el medio; en la superficie llega a su punta y no se pasa.
    assert!((z(150.0, 60.0) + 10.0).abs() < 0.3, "el fondo: {}", z(150.0, 60.0));
    assert!(z(52.0, 60.0) < -0.3 && z(52.0, 60.0) > -2.0, "el arco del disco cerca de la punta: {}", z(52.0, 60.0));
    assert!(z(46.0, 60.0).abs() < 0.01, "antes de la línea, intacto: {}", z(46.0, 60.0));
    assert!(z(150.0, 64.0).abs() < 0.01, "el ancho es el del disco: {}", z(150.0, 64.0));
    // El corte pasante: atraviesa en toda la recta, de punta a punta.
    for x in [2.0, 150.0, 298.0] {
        assert!(z(x, 150.0) <= -18.0, "pasante en {x}: {}", z(x, 150.0));
    }
    // Un arco no se puede: lo dice.
    a.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::Sierra, Nombre::nuevo("ARCO"), 9)).unwrap();
    a.modal = Modal::Ninguno;
    assert!(!a.generar_programa());
    assert!(a.texto_modal().unwrap_or_default().contains("solo rectas"), "{:?}", a.texto_modal());
}

#[test]
fn generar_desde_los_cubos_por_capas() {
    use cam_biblioteca::proceso::{Operacion, Profundidad, TipoOperacion};
    let t = Tmp::nueva("generar-cubos");
    let dxf = t.ruta("marco.dxf");
    std::fs::write(&dxf, DXF_MARCO_AGUJERO).unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    // El proceso: primero el agujero, después el marco pasante (el orden del proceso).
    a.proceso.operaciones = cam_biblioteca::lista::ListaFija::nueva();
    let mut agujero = Operacion::nueva(TipoOperacion::Perforado, Nombre::nuevo("AGUJEROS"), 4);
    agujero.profundidad = Profundidad::Fija(Q64::de_entero(10));
    a.proceso.operaciones.agregar(agujero).unwrap();
    // El marco se rebaja 2 mm (vaciado con la T1: sus pasadas) y después se recorta pasante.
    let mut rebaje = Operacion::nueva(TipoOperacion::Vaciado, Nombre::nuevo("MARCO"), 1);
    rebaje.profundidad = Profundidad::Fija(Q64::de_entero(2));
    a.proceso.operaciones.agregar(rebaje).unwrap();
    a.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::ContornoExterior, Nombre::nuevo("MARCO"), 1)).unwrap();
    a.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::Planeado, Nombre::nuevo("MARCO"), 1)).unwrap();
    a.ejecutar(id::GENERAR_CUBOS);
    let aviso = a.texto_modal().unwrap().to_string();
    assert!(aviso.contains("3 capas") && aviso.contains("1 agujeros") && aviso.contains("2 cambios") && aviso.contains("1 vaciados con sus pasadas"), "{aviso}");
    assert!(aviso.contains("1 operaciones todavía van por «Generar G-code»") && aviso.contains("Código W junto al dibujo"), "{aviso}");
    tecla(&mut a, codigo::ENTER);
    let g = std::string::String::from_utf8(a.editor.texto().to_vec()).unwrap();
    // El bloque es el que dejó la importación (el dibujo y su margen).
    let m = a.proceso.material;
    let bloque = std::format!("(LINCAT · bloque {} x {} x {})\n(herramientas del setup: T4 · T1)", m.largo.0 >> 64, m.ancho.0 >> 64, m.espesor.0 >> 64);
    assert!(g.starts_with(&bloque), "{g}");
    assert!(g.find("G81 X50.0000 Y30.0000 Z-10.0000").unwrap() < g.find("G1 Z-18.5000").unwrap(), "el agujero antes que el marco\n{g}");
    assert!(g.contains("T4 M6") && g.contains("S3000 M3"), "la herramienta del setup con su giro\n{g}");
    assert!(g.contains("(vaciado a 2 mm con la T1 del setup; las pasadas del generador de trayectorias"), "{g}");
    assert!(a.editor.modificado() && a.archivo().is_none());
    // El código W, junto al dibujo.
    let w = std::fs::read_to_string(t.ruta("marco.cw")).unwrap();
    assert!(w.starts_with("CW 1\n") && w.contains("HERRAMIENTA 4") && w.contains("AGUJERO"), "{w}");
    // Regenerar sobre lo recién generado no pregunta.
    a.ejecutar(id::GENERAR_CUBOS);
    assert!(a.texto_modal().unwrap().contains("3 capas"), "{:?}", a.texto_modal());
}

#[test]
fn generar_desde_los_cubos_sin_operaciones_no_toca_el_editor() {
    use cam_biblioteca::proceso::{Operacion, TipoOperacion};
    let t = Tmp::nueva("generar-cubos-nada");
    let dxf = t.ruta("marco.dxf");
    std::fs::write(&dxf, DXF_MARCO_AGUJERO).unwrap();
    let mut a = app(Config::default());
    a.editor.insertar(b"G0 X1\n");
    a.editor.marcar_guardado();
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    a.proceso.operaciones = cam_biblioteca::lista::ListaFija::nueva();
    a.proceso.operaciones.agregar(Operacion::nueva(TipoOperacion::Planeado, Nombre::nuevo("MARCO"), 1)).unwrap();
    assert!(!a.generar_por_capas());
    assert!(a.texto_modal().unwrap().contains("Ninguna operación"), "{:?}", a.texto_modal());
    assert_eq!(a.editor.texto(), b"G0 X1\n");
}

#[test]
fn las_capas_del_proceso_se_editan_generan_y_quedan_junto_al_dibujo() {
    use cam_biblioteca::capas::{Compensa, Operacion};
    let t = Tmp::nueva("capas-proceso");
    let dxf = t.ruta("marco.dxf");
    std::fs::write(&dxf, DXF_MARCO_AGUJERO).unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    // La ventana abre con la lista que sale del proceso propuesto al importar.
    a.ejecutar(id::CAPAS);
    assert!(matches!(a.modal, Modal::Capas));
    let capas: Vec<&str> = a.ventana_capas.lista.filas().iter().map(|f| f.capa.como_str()).collect();
    assert!(capas.contains(&"MARCO") && capas.contains(&"AGUJEROS"), "{capas:?}");
    // Se edita: el marco, con la T1 y compensación derecha; el agujero, a mano (sin herramienta).
    let l = &mut a.ventana_capas.lista;
    for i in 0..l.filas().len() {
        let f = l.fila_mut(i).unwrap();
        if f.capa.como_str() == "MARCO" {
            (f.operacion, f.herramienta, f.compensa) = (Operacion::Contorno, 1, Compensa::Derecha);
        } else {
            f.herramienta = 0;
        }
    }
    tecla(&mut a, 67); // F9: genera
    let aviso = a.texto_modal().unwrap().to_string();
    assert!(aviso.contains("Generado") || aviso.contains("capas,"), "{aviso}");
    tecla(&mut a, codigo::ENTER);
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    assert!(g.contains("(herramientas del setup: T1)") && g.contains("G42 D1 G1 "), "la compensación derecha, entrando sobre una recta\n{g}");
    assert!(g.contains("(perforado a ") && g.contains("el operador pone la broca"), "{g}");
    // La lista quedó junto al dibujo; al volver a importar, se recupera tal cual.
    let guardada = std::fs::read_to_string(t.ruta("marco.capas")).unwrap();
    assert!(guardada.starts_with("CAPAS 1\n") && guardada.contains("T1 derecha MARCO"), "{guardada}");
    let antes = a.lista_capas;
    let mut b = app(Config::default());
    assert!(b.importar_dxf(dxf.as_bytes()));
    tecla(&mut b, codigo::ESC);
    assert!(b.lista_editada && b.lista_capas == antes);
    // Cancelar no cambia nada.
    b.ejecutar(id::CAPAS);
    b.ventana_capas.lista.quitar(0);
    tecla(&mut b, codigo::ESC);
    assert!(matches!(b.modal, Modal::Ninguno) && b.lista_capas == antes);
}

#[test]
fn el_cubo_la_maya_y_su_codigo_w() {
    let t = Tmp::nueva("cubo");
    let dxf = t.ruta("marco.dxf");
    std::fs::write(&dxf, DXF_MARCO_AGUJERO).unwrap();
    let mut a = app(Config::default());
    assert!(a.importar_dxf(dxf.as_bytes()));
    tecla(&mut a, codigo::ESC);
    // Abre con el código W del dibujo y su cubo leído.
    a.ejecutar(id::CUBO);
    assert!(matches!(a.modal, Modal::Cubo));
    let w = String::from_utf8(a.editor_w.texto().to_vec()).unwrap();
    assert!(w.starts_with("CW 1\n") && a.cubo_prog.is_some(), "{w}");
    // Se dibuja, en los dos temas.
    let (ancho, alto) = (W, H);
    let mut px = vec![0u32; (ancho * alto) as usize];
    let s = unsafe { Surface::new(px.as_mut_ptr(), ancho, alto, ancho, 16, 8, 0) };
    a.dibujar(&s, 0);
    // A mano: la primera profundidad pasa a 7 mm; F5 la lee.
    let i = w.lines().position(|l| l.starts_with("PROF ")).unwrap_or_else(|| panic!("{w}"));
    let editado: String = w.lines().enumerate().map(|(k, l)| if k == i { "PROF 7\n".into() } else { std::format!("{l}\n") }).collect();
    let cargar = |a: &mut App, texto: &str| {
        let _ = a.editor_w.cargar_desde(|b| {
            b[..texto.len()].copy_from_slice(texto.as_bytes());
            Ok::<usize, ()>(texto.len())
        });
    };
    cargar(&mut a, &editado);
    tecla(&mut a, 63); // F5
    assert!(a.cubo_error.esta_vacio(), "{}", a.cubo_error.como_str());
    let prog = a.cubo_prog.unwrap();
    assert!(prog.prof.iter().any(|p| *p == Q64::de_entero(-7)), "{:?}", prog.prof);
    // Un error: se muestra con su línea y no hay cubo; corregido, vuelve.
    cargar(&mut a, &std::format!("{editado}TORNEAR 3\n"));
    tecla(&mut a, 63);
    let n = editado.lines().count() + 1;
    assert!(a.cubo_error.como_str().starts_with(&std::format!("Línea {n}:")), "{}", a.cubo_error.como_str());
    assert!(a.cubo_prog.is_none());
    a.dibujar(&s, 0);
    cargar(&mut a, &editado);
    tecla(&mut a, 63);
    assert!(a.cubo_prog.is_some());
    // F9: el código G desde el código W editado, y el código W junto al dibujo.
    tecla(&mut a, 67);
    assert!(matches!(a.modal, Modal::Mensaje { .. }), "{:?}", a.texto_modal());
    assert!(a.texto_modal().unwrap().contains("Desde el código W") && a.texto_modal().unwrap().contains("Código W junto al dibujo"), "{:?}", a.texto_modal());
    let g = String::from_utf8(a.editor.texto().to_vec()).unwrap();
    assert!(g.contains("Z-7.0000"), "la profundidad editada a mano\n{g}");
    assert_eq!(std::fs::read_to_string(t.ruta("marco.cw")).unwrap(), editado);
    tecla(&mut a, codigo::ENTER);
    // Tema claro: también se dibuja; Esc cierra.
    a.ejecutar(id::TEMA);
    a.ejecutar(id::CUBO);
    a.dibujar(&s, 0);
    tecla(&mut a, codigo::ESC);
    assert!(matches!(a.modal, Modal::Ninguno));
}

#[test]
fn redondeo_y_chaflan_son_una_vuelta_con_su_fresa() {
    // Cajera 60 × 40 × 6 con la boca redondeada R3 (los cuatro lados) y el borde de arriba del
    // bloque con un chaflán de 2. La forma la da la fresa: una vuelta por la figura, del lado
    // que corresponde, a la profundidad de la medida.
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    let h = a.diseno.hoja();
    let lados: Vec<u16> = {
        let c = &a.diseno.croquis;
        c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. }) && !c.entidades[e as usize].construccion).collect()
    };
    assert_eq!(lados.len(), 4);
    assert!(a.diseno.redondear_lados(h, 0, 1, &lados, Q64::de_entero(3), false));
    assert!(a.diseno.redondear_lados(255, 0, 1, &[0, 1, 2, 3], Q64::de_entero(2), true));
    assert!(!a.diseno.necesita_3d(), "se recorren desde la cara");
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let op = |capa: &str| *a.proceso.operaciones.iter().find(|o| o.capa.como_str() == capa).unwrap_or_else(|| panic!("falta {capa}"));
    let (red, cha) = (op("REDONDEO 3"), op("CHAFLAN 2 EXT"));
    assert_eq!(red.tipo, cam_biblioteca::proceso::TipoOperacion::ContornoInterior);
    assert_eq!(cha.tipo, cam_biblioteca::proceso::TipoOperacion::ContornoExterior);
    assert_eq!(cha.herramienta, 5, "el chaflán con la fresa en V");
    assert!(red.contorno.perfil.is_some_and(|p| !p.chaflan && p.medida == Q64::de_entero(3)));
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    // Cada uno, una sola vuelta (sin escalones).
    let g = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    let tramo = |desde: &str, hasta: &str| -> String { let i = g.find(desde).unwrap(); let j = g[i..].find(hasta).map_or(g.len(), |j| i + j); g[i..j].to_string() };
    let (red_g, cha_g) = (tramo("(Contorno interior)", "(Contorno exterior)"), tramo("(Contorno exterior)", "M30"));
    let zs = |t: &str| t.split_whitespace().filter(|p| p.starts_with('Z')).filter_map(|p| p[1..].parse::<f64>().ok()).filter(|&z| z < 0.0).collect::<Vec<_>>();
    assert_eq!(zs(&red_g).iter().copied().fold(0.0, f64::min), -3.0, "el redondeo, a la profundidad de la medida");
    assert_eq!(zs(&red_g).iter().filter(|&&z| z == -3.0).count(), 1, "una sola vuelta (sin escalones): {red_g}");
    assert_eq!(zs(&cha_g), [-2.0], "el chaflán, una vuelta a 2 con la V: {cha_g}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    // El cono de la V hace el chaflán: a 0,5 mm del borde del bloque baja 1,5.
    let z = a.sim.altura(60.0, 0.5).unwrap();
    assert!((z + 1.5).abs() < 0.1, "chaflán a 0,5 mm del borde: {z}");
    assert!((a.sim.altura(60.0, 40.0).unwrap() + 6.0).abs() < 0.05, "el piso de la cajera");
    assert!(a.sim.altura(15.0, 40.0).unwrap().abs() < 0.01, "lejos de los bordes no se toca");
}

#[test]
fn chaflan_de_un_solo_lado_recorre_ese_lado() {
    // Solo el canto del frente del bloque (lado 0: de (0, 0) a (120, 0)): la V recorre ese
    // lado sobre la línea; los demás cantos quedan como están.
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 30, 20, 90, 60);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 6));
    assert!(a.diseno.redondear_lados(255, 0, 1, &[0], Q64::de_entero(2), true));
    assert!(!a.diseno.necesita_3d(), "algunos lados también se recorren desde la cara");
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let g = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    let i = g.find("(Contorno exterior)").expect("el chaflán");
    let cha = &g[i..];
    assert!(cha.contains("X120 Y0") && !cha.contains("Y80"), "solo ese lado: {cha}");
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
    let z = a.sim.altura(60.0, 0.5).unwrap();
    assert!((z + 1.5).abs() < 0.1, "chaflán en el frente: {z}");
    assert!(a.sim.altura(60.0, 79.5).unwrap().abs() < 0.01, "el canto de atrás, intacto");
    assert!(a.sim.altura(0.5, 40.0).unwrap().abs() < 0.01, "el de la izquierda, intacto");
}

#[test]
fn un_canto_de_costado_desde_arriba_es_el_mismo_recorrido() {
    // Tabla de 120 × 80 × 18 con una ranura en el canto del frente: de x 10 a 110, de 4 a 14 de
    // alto y 10 de hondo. Dando vuelta la pieza o de costado desde arriba (cabezal lateral), el
    // recorrido es el mismo: solo cambia a qué eje va cada letra (u → X, v → Z, hondo → Y).
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let r = rect_en_sketch(&mut a, 10, 4, 110, 14);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 10));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert_eq!(a.proceso.setup.cara, CaraMecanizado::Frente);
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let vuelta = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    a.proceso.setup.lateral = true;
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let costado = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    assert!(costado.contains("G21 G90 G18") && !costado.contains("G17"), "plano XZ");
    // Línea por línea: X igual, Y de la vuelta → Z − 18, Z de la vuelta → −Y.
    let num = |l: &str, c: char| l.split_whitespace().find(|p| p.starts_with(c)).and_then(|p| p[1..].parse::<f64>().ok());
    let (lv, lc): (Vec<&str>, Vec<&str>) = (vuelta.lines().collect(), costado.lines().collect());
    assert_eq!(lv.len(), lc.len());
    let mut movimientos = 0;
    for (v, c) in lv.iter().zip(&lc) {
        let cod = v.split_whitespace().next().unwrap_or("");
        if !matches!(cod, "G0" | "G1" | "G2" | "G3") {
            continue;
        }
        movimientos += 1;
        assert_eq!(num(v, 'X'), num(c, 'X'), "{v} / {c}");
        if let Some(y) = num(v, 'Y') {
            assert!((num(c, 'Z').unwrap() - (y - 18.0)).abs() < 1e-9, "{v} / {c}");
        }
        if let Some(z) = num(v, 'Z') {
            assert!((num(c, 'Y').unwrap() + z).abs() < 1e-9, "{v} / {c}");
        }
        // El frente mira a −Y: visto desde +Y, los arcos van al revés.
        if cod == "G2" {
            assert!(c.starts_with("G3 "), "{v} / {c}");
        }
    }
    assert!(movimientos > 10);
    // La ranura queda dentro de su lugar: 0 ≤ Y ≤ 10 (hacia adentro) y −14 ≤ Z ≤ −4 al cortar.
    for l in costado.lines().filter(|l| l.starts_with("G1 ")) {
        if let (Some(y), Some(z)) = (num(l, 'Y'), num(l, 'Z')) {
            assert!((0.0..=10.0).contains(&y) && (-14.0..=-4.0).contains(&z), "{l}");
        }
    }
    // El archivo del proceso lo recuerda.
    let mut t = Vec::new();
    a.proceso.escribir(|l| t.extend_from_slice(l));
    assert!(String::from_utf8(t.clone()).unwrap().contains("setup.lateral = si"));
    assert!(cam_biblioteca::proceso::Proceso::leer(&t).unwrap().setup.lateral);
}

/// Un agujero en el canto del frente, según la máquina: la fresadora de tres ejes da vuelta la
/// pieza; el router con su mecha horizontal T22 lo perfora de costado con la mecha (el ciclo en
/// G18, con la R sobre el eje de la mecha); el de cinco ejes inclina el cabezal y usa la broca.
/// Si la cara tiene otra cosa además de agujeros, la mecha no sirve: se dice y se da vuelta. La
/// vista y el simulador ven el costado con la cara arriba: el agujero queda donde va.
#[test]
fn los_agujeros_del_canto_segun_la_maquina() {
    use cam_biblioteca::proceso::TipoOperacion;
    let mut a = app_trabajo(120, 80, 18);
    // La mecha horizontal del router (T22) en la biblioteca: una broca de 5.
    let mut mecha = *a.biblioteca.buscar(4).unwrap();
    mecha.numero_t = 22;
    mecha.corrector_h = 22;
    mecha.corrector_d = 22;
    a.biblioteca.agregar(mecha).unwrap();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let c = circulo_en_sketch(&mut a, 60, 9, 2);
    assert!(maquinar(&mut a, &[c], TipoExtrusion::Corte, 20));
    let generar = |a: &mut App<'static>| -> String {
        a.ejecutar(id::MECANIZAR);
        a.modal = Modal::Ninguno;
        assert_eq!(a.proceso.setup.cara, CaraMecanizado::Frente);
        for o in a.proceso.operaciones.iter_mut() {
            o.tipo = TipoOperacion::Perforado;
            o.herramienta = 4;
        }
        assert!(a.generar_programa(), "{:?}", a.texto_modal());
        core::str::from_utf8(a.editor.texto()).unwrap().to_string()
    };
    let hondo_en = |a: &mut App<'static>| {
        a.ejecutar(id::VERIFICAR);
        assert_eq!(a.sim.choques(), crate::material::Choques::default());
        a.sim.altura(60.0, 9.0).unwrap()
    };
    // Sin máquina del taller (la fresadora de fábrica): dada vuelta, con la broca.
    let vuelta = generar(&mut a);
    assert!(vuelta.contains("(CARA frente ARRIBA - PIEZA DADA VUELTA)") && vuelta.contains("T4 ") && vuelta.contains("G17"), "{vuelta}");
    let hondo = hondo_en(&mut a);
    assert!(hondo < -15.0, "el agujero dado vuelta: {hondo}");
    // El router con perforado: la mecha horizontal que mira al frente.
    a.cargar_maquinas(Some(include_bytes!("../maquinas.conf.ejemplo")));
    a.gestor = None;
    let mecha = generar(&mut a);
    assert_eq!(a.gestor.as_ref().unwrap().nombre_maquina.como_str(), "Router con perforado");
    assert!(mecha.contains("(CARA frente - MECHA HORIZONTAL T22)") && mecha.contains("T22 ") && !mecha.contains("T4 "), "{mecha}");
    assert!(mecha.contains("G18") && !mecha.contains("G17"), "{mecha}");
    // La R y el fondo van sobre Y (el frente mira a −Y: hacia adentro es +Y).
    let ciclo = mecha.lines().find(|l| l.contains("G81") || l.contains("G83")).map(String::from);
    let expandido = mecha.lines().any(|l| l.starts_with("G1 Y"));
    assert!(ciclo.as_deref().is_some_and(|l| l.contains(" Y") && l.contains(" R-")) || expandido, "{mecha}");
    assert_eq!(a.proceso.setup.llegada, cam_biblioteca::proceso::Llegada::DadaVuelta, "la llegada no se guarda en el proceso");
    let costado = hondo_en(&mut a);
    assert!((costado - hondo).abs() < 0.01, "el mismo agujero visto con la cara arriba: {costado} / {hondo}");
    // El de cinco ejes: el cabezal se inclina, con la broca de la operación.
    a.ejecutar(id::MAQUINA_2);
    let cinco = generar(&mut a);
    assert!(cinco.contains("(CARA frente - EL CABEZAL SE INCLINA)") && cinco.contains("T4 ") && cinco.contains("G18"), "{cinco}");
    // Con una ranura además del agujero, la mecha no sirve: se dice y se da vuelta.
    a.ejecutar(id::MAQUINA_1);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Frente));
    let r = rect_en_sketch(&mut a, 80, 4, 110, 14);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    // El agujero (el corte de 20) con la broca; la ranura queda con su fresa.
    for o in a.proceso.operaciones.iter_mut().filter(|o| o.capa.como_str().contains("20")) {
        o.tipo = TipoOperacion::Perforado;
        o.herramienta = 4;
    }
    assert!(a.proceso.operaciones.iter().any(|o| o.activa && o.tipo != TipoOperacion::Perforado));
    a.diseno.avisar_publico("");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let mixto = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    assert!(mixto.contains("PIEZA DADA VUELTA") && !mixto.contains("T22"), "{mixto}");
    assert!(a.diseno.aviso().contains("mecha horizontal T22 solo perfora"), "{}", a.diseno.aviso());
}

#[test]
fn redondeo_del_fondo_es_una_vuelta_en_el_fondo() {
    // Bloque 120 × 80 × 30 con un rebaje 60 × 50 de 20: el borde del fondo redondeado R2 es una
    // vuelta por adentro a la profundidad del fondo (la forma la da la fresa).
    let (mut a, _pant) = trabajo_con_rebaje();
    let padre = a.diseno.hoja();
    let lados: Vec<u16> = {
        let c = a.diseno.croquis_de_hoja(padre);
        c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. }) && !c.entidades[e as usize].construccion).collect()
    };
    assert_eq!(lados.len(), 4);
    assert!(a.diseno.redondear_lados(padre, 0, 0, &lados, Q64::de_entero(2), false));
    assert!(!a.diseno.necesita_3d(), "desde la cara de arriba");
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let fondo = *a.proceso.operaciones.iter().find(|o| o.capa.como_str() == "REDONDEO 2 P18").expect("el redondeo del fondo");
    assert_eq!(fondo.tipo, cam_biblioteca::proceso::TipoOperacion::ContornoInterior);
    assert_eq!(fondo.profundidad, cam_biblioteca::proceso::Profundidad::Fija(Q64::de_entero(20)));
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let g = core::str::from_utf8(a.editor.texto()).unwrap().to_string();
    let i = g.rfind("(Contorno interior)").unwrap();
    let zs: Vec<f64> = g[i..].split_whitespace().filter(|p| p.starts_with('Z')).filter_map(|p| p[1..].parse::<f64>().ok()).filter(|&z| z < 0.0).collect();
    assert_eq!(zs.iter().copied().fold(0.0, f64::min), -20.0, "en el fondo: {}", &g[i..]);
}

#[test]
fn sketch_en_la_tapa_de_la_pieza_recortada_se_hace_desde_la_cara() {
    // La pieza recortada del bloque (cortar alrededor, pasante) y, en su tapa de arriba, un
    // agujero de 5: la tapa es la cara de arriba del material.
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 110, 70);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18));
    let padre = a.diseno.hoja();
    a.diseno.croquis_en_cara(padre, 0, 1).expect("sketch en la tapa");
    let sp = a.diseno.soporte(a.diseno.hoja());
    assert_eq!(sp.o.z, Q64::de_entero(18), "la tapa, arriba");
    let e = circulo_en_sketch(&mut a, 60, 40, 6);
    assert!(maquinar(&mut a, &[e], TipoExtrusion::Corte, 5), "{}", a.diseno.aviso());
    assert!(!a.diseno.necesita_3d(), "se hace desde la cara de arriba");
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.proceso.operaciones.iter().any(|o| o.capa.como_str() == "CORTE 5"), "el agujero");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    let mal = programa_contra_la_pieza(&a);
    assert!(mal.is_empty(), "{mal}");
    a.ejecutar(id::VERIFICAR);
    let z = a.sim.altura(60.0 + f64::from(sp.o.x.redondear() as i32), 40.0 + f64::from(sp.o.y.redondear() as i32)).unwrap();
    assert!((z + 5.0).abs() < 0.05, "el agujero de 5: {z}");
}


#[test]
fn el_dialogo_de_archivos_es_del_catalogo_y_tapa_todo() {
    let mut a = app(Config::default());
    a.ejecutar(id::ABRIR);
    assert!(matches!(a.modal, Modal::Dialogo(Proposito::Abrir)));
    assert!(a.vista_archivos.abierto(), "el tensor dice que está abierto");
    // Abierto, todo es suyo: un clic arriba (en la barra de menús) no abre ningún menú.
    let barra = a.menu.centro_titulo(0);
    a.evento(&Evento::MouseClick(barra));
    assert!(!a.menu.abierto() && a.vista_archivos.abierto());
    // Escape: Cancelar; se cierra y el CAM vuelve a ver.
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.modal, Modal::Ninguno);
    assert!(!a.vista_archivos.abierto());
    a.evento(&Evento::MouseClick(barra));
    assert!(a.menu.abierto(), "cerrado, la barra vuelve a ver el clic");
}

/// Los avisos y las preguntas son el diálogo del catálogo: abiertos tapan todo (un clic en la
/// barra no abre nada); se contestan con el teclado y con el puntero (el sí, el «Cancelar» y la
/// «×»); el título del mensaje es el que da el CAM.
#[test]
fn los_avisos_son_del_catalogo_y_tapan_todo() {
    use rustgraph_logica::dialogo as dl;
    let centro = |r: [i64; 4]| Point2D::new((r[0] + r[2] / 2) as i32, (r[1] + r[3] / 2) as i32);
    let mut a = app(Config::default());
    let barra = a.menu.centro_titulo(0);
    // Un mensaje: el título es el que dio el CAM.
    a.mensaje("Red", "Se enviaron 3 líneas.", false);
    assert_eq!(a.avisos.cual(), Some(avisos::MENSAJE));
    assert_eq!(a.avisos.titulo(), "Red");
    a.evento(&Evento::MouseClick(barra));
    assert!(!a.menu.abierto() && a.avisos.abierto(), "abierto, todo es suyo");
    tecla(&mut a, codigo::KP_ENTER);
    assert_eq!(a.modal, Modal::Ninguno);
    assert!(!a.avisos.abierto());
    // Un error lleva su fila (la del ícono de advertencia).
    a.mensaje("Archivo", "No se pudo abrir.", true);
    assert_eq!(a.avisos.cual(), Some(avisos::ERROR));
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.modal, Modal::Ninguno);
    // Una pregunta con el puntero: «Cancelar» y la «×» no tocan nada; el sí descarta.
    a.editor.insertar(b"G1 X5\n");
    for boton in [1i64, -1, 0] {
        con_ctrl(&mut a, 49, false); // Ctrl+N
        assert_eq!(a.avisos.cual(), Some(avisos::DESCARTAR));
        let caja = dl::caja(a.avisos.director().tensor(avisos::DESCARTAR).unwrap());
        let p = if boton < 0 { centro(dl::cerrar(caja)) } else { centro(dl::boton(caja, boton)) };
        a.sucio = false;
        a.evento(&Evento::MouseMove(p));
        assert!(a.sucio, "el botón bajo el puntero se resalta: hay que dibujar");
        a.evento(&Evento::MouseClick(p));
        assert_eq!(a.modal, Modal::Ninguno);
        assert_eq!(a.editor.texto(), if boton == 0 { &b""[..] } else { &b"G1 X5\n"[..] }, "botón {boton}");
    }
    a.evento(&Evento::MouseClick(barra));
    assert!(a.menu.abierto(), "cerrado, la barra vuelve a ver el clic");
    tecla(&mut a, codigo::ESC);
}

#[test]
fn la_vista_previa_muestra_el_recorrido_sin_ensuciar() {
    use crate::dialogo_operacion::Pagina;
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let programa = a.editor.texto().to_vec();
    a.fijar_modo(Modo::Diseno);
    // Abrir la página arma el recorrido: cortes dentro del rectángulo (más el radio), algún rápido.
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Vista));
    assert_eq!(a.modal, Modal::Operacion);
    let t = a.previa.trazos();
    assert!(!t.is_empty(), "{}", a.previa.aviso());
    assert!(a.previa.aviso().is_empty(), "{}", a.previa.aviso());
    assert!(t.iter().any(|t| t.rapido) && t.iter().any(|t| !t.rapido));
    let margen = Q64::de_entero(10);
    for c in t.iter().filter(|t| !t.rapido) {
        for p in [c.a, c.b] {
            assert!(p.x > Q64::de_entero(20) - margen && p.x < Q64::de_entero(60) + margen, "{p:?}");
            assert!(p.y > Q64::de_entero(20) - margen && p.y < Q64::de_entero(50) + margen, "{p:?}");
        }
    }
    let n = t.len();
    a.dibujar(&pant.s(), 0);
    let capturas = std::env::var("CAPTURAS").unwrap_or_else(|_| "/tmp".into());
    rustgraph_png::guardar_surface_png(&format!("{capturas}/dialogo_vista.png"), &pant.s()).ok();
    // Volver a dibujar no la rearma.
    assert!(!a.armar_previa());
    // Mirarla no ensucia la operación ni cambia el programa.
    tecla(&mut a, codigo::ESC);
    assert_eq!(a.modal, Modal::Ninguno);
    assert!(!a.sucias()[0], "la vista previa no toca el dibujo");
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert_eq!(a.editor.texto(), &programa[..]);
    // Un cambio en el diálogo la rearma: más profundo, más pasadas (los mismos XY, más tramos).
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Vista));
    assert_eq!(a.previa.trazos().len(), n);
    a.ventana_operacion.grupo.op_mut(0).unwrap().op.profundidad = cam_biblioteca::proceso::Profundidad::Fija(Q64::de_entero(15));
    assert!(a.armar_previa());
    assert!(a.previa.trazos().len() > n, "{} > {n}", a.previa.trazos().len());
    tecla(&mut a, codigo::ESC);
}

#[test]
fn la_vista_previa_de_agujeros_elegidos() {
    use crate::dialogo_operacion::Pagina;
    use crate::gestor::huella_punto;
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let hondos = agujeros_en_sketch(&mut a, &[(20, 20), (60, 20), (100, 20)], 50);
    assert!(maquinar(&mut a, &hondos, TipoExtrusion::Corte, 12));
    elegir_herramienta(&mut a, &hondos, "T4 Broca 5");
    tecla(&mut a, codigo::ENTER);
    a.ejecutar(id::MAQUINA_2);
    a.modal = Modal::Ninguno;
    a.fijar_modo(Modo::Diseno);
    {
        let o = a.gestor.as_mut().unwrap().op_mut(0).unwrap();
        o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(100, 20)));
        o.agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(20, 20)));
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let programa = a.editor.texto().to_vec();
    assert!(!a.sucias()[0], "un perforado con agujeros elegidos queda al día al generarlo");
    a.accion_trayectorias(AccionTray::Editar(0, Pagina::Vista));
    assert_eq!(a.modal, Modal::Operacion);
    let puntos_op = a.dxf_n_puntos_op;
    a.previa.olvidar();
    assert!(a.armar_previa());
    assert!(a.previa.aviso().is_empty(), "{}", a.previa.aviso());
    // Los rápidos llegan a los dos elegidos, en ese orden, y nunca al del medio.
    let llegadas: Vec<(i64, i64)> = a.previa.trazos().iter().filter(|t| t.rapido).map(|t| (t.b.x.redondear(), t.b.y.redondear())).filter(|&p| p != (0, 0)).collect();
    assert!(!llegadas.contains(&(60, 20)), "{llegadas:?}");
    let i100 = llegadas.iter().position(|&p| p == (100, 20)).expect("llega al de la derecha");
    let i20 = llegadas.iter().position(|&p| p == (20, 20)).expect("llega al de la izquierda");
    assert!(i100 < i20, "{llegadas:?}");
    assert_eq!(a.dxf_n_puntos_op, puntos_op, "los agujeros de la vista previa no se suman a los del programa");
    // Elegir también el del medio (en el diálogo) la rearma.
    a.ventana_operacion.grupo.op_mut(0).unwrap().agujeros.alternar(huella_punto(motor::q64::Punto2::de_enteros(60, 20)));
    assert!(a.armar_previa());
    assert!(a.previa.trazos().iter().any(|t| t.rapido && t.b.x.redondear() == 60 && t.b.y.redondear() == 20));
    tecla(&mut a, codigo::ESC);
    assert!(!a.sucias()[0], "Esc no se lleva lo elegido en el diálogo");
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert_eq!(a.editor.texto(), &programa[..], "el programa no cambia por mirar la vista previa");
}

#[test]
fn el_texto_en_el_programa_va_antes_y_despues_de_la_operacion() {
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert!(!a.sucias()[0]);
    {
        let o = a.gestor.as_mut().unwrap().op_mut(0).unwrap();
        o.op.texto_antes = cam_biblioteca::proceso::TextoPrograma::nuevo("M0 (revisar la sujecion)");
        o.op.texto_despues = cam_biblioteca::proceso::TextoPrograma::nuevo("M1");
    }
    assert!(a.sucias()[0], "cambiar el texto ensucia la operación");
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    assert!(!a.sucias()[0]);
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    let antes = g.find("\nM0 (revisar la sujecion)\n").expect("la línea de antes");
    let cambio = g.find(" M6\n").unwrap();
    assert!(antes < cambio, "antes va tras el comentario de la operación y antes del cambio:\n{g}");
    let despues = g.find("\nM1\n").expect("la línea de después");
    assert!(despues > cambio && despues < g.find("\nM30").unwrap(), "{g}");
    // El gestor la guarda y la lee.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|b| texto.extend_from_slice(b));
    let t = core::str::from_utf8(&texto).unwrap();
    assert!(t.contains("texto.antes = M0 (revisar la sujecion)\ntexto.despues = M1\n"), "{t}");
    let leido = crate::gestor::GrupoMaquina::leer(t).unwrap();
    assert_eq!(leido.ops()[0].op.texto_antes, a.gestor.as_ref().unwrap().ops()[0].op.texto_antes);
    assert_eq!(leido.ops()[0].op.texto_despues.como_str(), "M1");
    // Y el proceso junto al dibujo también.
    let mut p = Vec::new();
    a.proceso.escribir(|l| p.extend_from_slice(l));
    let pr = cam_biblioteca::proceso::Proceso::leer(&p).unwrap();
    assert_eq!(pr.operaciones.iter().next().unwrap().texto_despues.como_str(), "M1");
    // La simulación lo corre (M0 y M1 no mueven nada).
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
}

#[test]
fn el_punto_de_referencia_lleva_la_herramienta_antes_y_despues() {
    use crate::trayectorias::AccionTray;
    use motor::q64::Punto2;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let sin = String::from_utf8_lossy(a.editor.texto()).into_owned();
    {
        let o = a.gestor.as_mut().unwrap().op_mut(0).unwrap();
        o.op.referencia.entrada = Some(Punto2::new(Q64::de_entero(-10), Q64::de_entero(-10)));
        o.op.referencia.salida = Some(Punto2::new(Q64::de_entero(130), Q64::de_entero(90)));
    }
    assert!(a.sucias()[0], "cambiar el punto de referencia ensucia la operación");
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    // Entrada: tras arrancar el husillo, al retiro y al punto; después, lo de siempre.
    let ent = g.find("\nG0 X-10 Y-10\n").expect("va a la entrada");
    assert!(ent > g.find("M3 S").unwrap() && ent < g.find("\nG1").unwrap(), "{g}");
    let sal = g.find("\nG0 X130 Y90\n").expect("va a la salida");
    assert!(sal > g.rfind("\nG1").unwrap() && sal < g.find("\nM30").unwrap(), "{g}");
    // Sin ellos, el programa es el de antes más esas líneas.
    assert_eq!(g.lines().count(), sin.lines().count() + 4, "dos subidas y dos rápidos:\n{g}");
    // Se guarda y se lee.
    let mut texto = Vec::new();
    a.gestor.as_ref().unwrap().escribir(|b| texto.extend_from_slice(b));
    let t = core::str::from_utf8(&texto).unwrap();
    assert!(t.contains("referencia.entrada = -10 -10\nreferencia.salida = 130 90\n"), "{t}");
    let leido = crate::gestor::GrupoMaquina::leer(t).unwrap();
    assert_eq!(leido.ops()[0].op.referencia, a.gestor.as_ref().unwrap().ops()[0].op.referencia);
    let mut p = Vec::new();
    a.proceso.escribir(|l| p.extend_from_slice(l));
    let pr = cam_biblioteca::proceso::Proceso::leer(&p).unwrap();
    assert_eq!(pr.operaciones.iter().next().unwrap().referencia, a.gestor.as_ref().unwrap().ops()[0].op.referencia);
    // La simulación corre sin choques (los rápidos van arriba).
    a.ejecutar(id::VERIFICAR);
    assert_eq!(a.sim.choques(), crate::material::Choques::default());
}

#[test]
fn el_punto_de_referencia_sigue_al_cero_de_pieza() {
    use crate::trayectorias::AccionTray;
    use motor::q64::Punto2;
    let mut a = app_trabajo(120, 80, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let r = rect_en_sketch(&mut a, 20, 20, 60, 50);
    assert!(maquinar(&mut a, &[r], TipoExtrusion::Corte, 5));
    a.ejecutar(id::MAQUINA_1);
    a.gestor.as_mut().unwrap().op_mut(0).unwrap().op.referencia.entrada = Some(Punto2::new(Q64::CERO, Q64::CERO));
    a.gestor.as_mut().unwrap().stock.origen = cam_biblioteca::proceso::Origen::Centro;
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    // La esquina del dibujo, con el cero al centro del material de 120 × 80.
    assert!(g.contains("\nG0 X-60 Y-40\n"), "{g}");
}

/// Las restricciones del croquis que son de un tipo (sin mirar los números).
fn relaciones(a: &App, que: fn(&Tipo) -> bool) -> usize {
    let c = &a.diseno.croquis;
    c.vivas_restricciones().filter(|&k| que(&c.restricciones[k as usize].tipo)).count()
}

#[test]
fn linea_paralela_con_el_raton() {
    use crate::diseno::{Accion, Herramienta};
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 20);
    clic_mm(&mut a, 80, 30);
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(Accion::Herr(Herramienta::Paralela));
    assert_eq!(a.diseno.herramienta, Herramienta::Paralela);
    // Un clic en el vacío no es una línea: lo dice.
    clic_mm(&mut a, 40, 80);
    assert!(a.diseno.aviso().contains("línea"), "{}", a.diseno.aviso());
    clic_mm(&mut a, 40, 25); // la referencia
    assert!(a.diseno.aviso().is_empty(), "el aviso viejo se va: {}", a.diseno.aviso());
    if let Ok(dir) = std::env::var("CAPTURAS") {
        mover_mm(&mut a, 40, 60);
        let pestana = a.cinta.pestana;
        a.cinta.pestana = crate::cinta::PESTANA_SKETCH;
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/linea_paralela.png"), &pant.s()).ok();
        a.cinta.pestana = pestana;
    }
    clic_mm(&mut a, 40, 60); // por dónde pasa
    assert_eq!(lineas(&a), 2);
    assert_eq!(relaciones(&a, |t| matches!(t, Tipo::Paralelo { .. })), 1, "queda atada");
    let c = &a.diseno.croquis;
    let nueva = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. })).last().unwrap();
    let (p, q) = c.extremos(nueva).unwrap();
    let (p, q) = (c.p(p), c.p(q));
    // Corrida de costado: mismo largo y misma dirección (de 10 en Y por cada 80 en X).
    assert!(((q - p).longitud() - Punto2::de_enteros(80, 10).longitud()).abs() < Q64::de_fraccion(1, 1000), "{p:?} {q:?}");
    assert!((q - p).cruz(&Punto2::de_enteros(80, 10)).abs() < Q64::de_fraccion(1, 100), "{p:?} {q:?}");
    // Sobre la misma línea, no.
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(Accion::Herr(Herramienta::Paralela));
    clic_mm(&mut a, 40, 25);
    let antes = lineas(&a);
    clic_mm(&mut a, 40, 25);
    assert_eq!(lineas(&a), antes);
    assert!(a.diseno.aviso().contains("misma línea"), "{}", a.diseno.aviso());
}

#[test]
fn linea_perpendicular_con_el_raton() {
    use crate::diseno::{Accion, Herramienta};
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 20);
    clic_mm(&mut a, 80, 20);
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(Accion::Herr(Herramienta::Perpendicular));
    clic_mm(&mut a, 30, 20);
    clic_mm(&mut a, 50, 60);
    assert_eq!(lineas(&a), 2);
    assert_eq!(relaciones(&a, |t| matches!(t, Tipo::Perpendicular { .. })), 1);
    let c = &a.diseno.croquis;
    let nueva = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. })).last().unwrap();
    let (p, q) = c.extremos(nueva).unwrap();
    assert!(c.p(p).cerca(&Punto2::de_enteros(50, 60), Q64::de_fraccion(1, 100)) && c.p(q).cerca(&Punto2::de_enteros(50, 20), Q64::de_fraccion(1, 100)), "{:?} {:?}", c.p(p), c.p(q));
    // A un círculo: por el centro.
    tecla(&mut a, codigo::ESC);
    escribir(&mut a, "c");
    clic_mm(&mut a, 120, 40);
    clic_mm(&mut a, 130, 40);
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(Accion::Herr(Herramienta::Perpendicular));
    clic_mm(&mut a, 110, 40); // sobre el círculo
    clic_mm(&mut a, 120, 70);
    let c = &a.diseno.croquis;
    let nueva = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. })).last().unwrap();
    let (p, q) = c.extremos(nueva).unwrap();
    assert!(c.p(q).cerca(&Punto2::de_enteros(120, 50), Q64::de_fraccion(1, 100)), "{:?} {:?}", c.p(p), c.p(q));
}

#[test]
fn linea_mas_cercana_con_el_raton() {
    use crate::diseno::{Accion, Herramienta};
    let mut a = app_diseno();
    mover_mm(&mut a, 0, 0);
    escribir(&mut a, "l");
    clic_mm(&mut a, 0, 0);
    clic_mm(&mut a, 80, 0);
    tecla(&mut a, codigo::ESC);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 40);
    clic_mm(&mut a, 50, 40);
    tecla(&mut a, codigo::ESC);
    a.diseno.accion(Accion::Herr(Herramienta::MasCercana));
    clic_mm(&mut a, 20, 0);
    // La misma figura dos veces, no.
    clic_mm(&mut a, 20, 0);
    assert!(a.diseno.aviso().contains("distintas"), "{}", a.diseno.aviso());
    clic_mm(&mut a, 30, 40); // el círculo
    assert_eq!(lineas(&a), 2);
    let c = &a.diseno.croquis;
    let nueva = c.vivos_entidades().filter(|&e| matches!(c.forma(e), Forma::Linea { .. })).last().unwrap();
    let (p, q) = c.extremos(nueva).unwrap();
    assert!(c.p(p).cerca(&Punto2::de_enteros(40, 0), Q64::de_fraccion(1, 100)) && c.p(q).cerca(&Punto2::de_enteros(40, 30), Q64::de_fraccion(1, 100)), "{:?} {:?}", c.p(p), c.p(q));
    assert_eq!(relaciones(&a, |t| matches!(t, Tipo::EnEntidad { .. })), 2, "sus extremos quedan sobre las figuras");
    // Deshacer la saca.
    con_ctrl(&mut a, 44, false);
    assert_eq!(lineas(&a), 1);
}

fn fnv_vacio() -> u64 {
    crate::diseno::Fnv::nuevo().0
}

#[test]
fn relieve_desde_la_pestana_tallado() {
    use crate::cinta::Comando;
    use croquis::tallado::{MezclaRelieve, TipoForma};
    let mut a = app_diseno();
    mover_mm(&mut a, 40, 40);
    escribir(&mut a, "c");
    clic_mm(&mut a, 40, 40);
    mover_mm(&mut a, 50, 40);
    escribir(&mut a, "30");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    tecla(&mut a, codigo::ESC);
    let k = a.diseno.croquis.vivos_entidades().next().unwrap();
    // Sin nada elegido, lo dice.
    a.diseno.accion(crate::diseno::Accion::Relieve);
    assert!(a.diseno.aviso().contains("contorno cerrado"), "{}", a.diseno.aviso());
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(k)]);
    // La pestaña Tallado y su botón Relieve.
    a.evento(&Evento::MouseMove(Point2D::new(600, 400)));
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let p = a.cinta.rect_pestana(crate::cinta::PESTANA_TALLADO).centro();
    clic_en(&mut a, p);
    assert_eq!(a.cinta.pestana, crate::cinta::PESTANA_TALLADO);
    a.dibujar(&Pantalla_::nueva().s(), 0);
    let r = a.cinta.rect_comando(Comando::Diseno(crate::diseno::Accion::Relieve)).expect("botón Relieve");
    clic_en(&mut a, r.centro());
    assert!(a.diseno.escribiendo(), "pide el relieve");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        let mut pant = Pantalla_::nueva();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/tallado_relieve.png"), &pant.s()).ok();
    }
    for _ in 0..24 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "3 plano sumar");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    assert_eq!(c.n_relieves, 1, "{}", a.diseno.aviso());
    let x = c.relieves[0];
    assert_eq!((x.altura, x.forma, x.mezcla, x.viva), (Q64::de_entero(3), TipoForma::Plano, MezclaRelieve::Sumar, true));
    // La huella del relieve de la cara (la geometría de sus operaciones) sigue al relieve.
    let h3 = a.diseno.huella_relieve_cara();
    assert_ne!(h3, fnv_vacio(), "con relieve");
    // Mal escrito: lo dice y sigue escribiendo, sin cambiar nada.
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(k)]);
    a.diseno.accion(crate::diseno::Accion::Relieve);
    for _ in 0..24 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "2 cono");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.aviso().contains("no se entiende") && a.diseno.escribiendo(), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.croquis.relieves[0].altura, Q64::de_entero(3));
    // 0 lo quita; deshacer lo vuelve.
    for _ in 0..24 {
        tecla(&mut a, codigo::RETROCESO);
    }
    escribir(&mut a, "0");
    tecla(&mut a, codigo::ENTER);
    assert!(!a.diseno.croquis.hay_relieve());
    assert_ne!(a.diseno.huella_relieve_cara(), h3, "al quitarlo cambia");
    assert_eq!(a.diseno.huella_relieve_cara(), fnv_vacio());
}

#[test]
fn letras_en_v_desde_el_diseno() {
    // Sobre un bloque de 120 × 80 × 20: una «O» (aro de radio 20 con hueco de 14) y un punto
    // (círculo de 5), marcados «en V» en la pestaña Tallado; la fresa en V de Ø6 y 90° baja 3.
    let mut a = app_trabajo(120, 80, 20);
    let mut pant = Pantalla_::nueva();
    a.cinta.pestana = crate::cinta::PESTANA_MATERIAL;
    a.dibujar(&pant.s(), 0);
    let r = a.cinta.rect_comando(Comando::App(id::NUEVO_SKETCH)).expect("botón Sketch");
    clic_en(&mut a, r.centro());
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(60, 40, 20);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    let afuera = circulo_en_sketch(&mut a, 60, 40, 20);
    let hueco = circulo_en_sketch(&mut a, 60, 40, 14);
    let punto = circulo_en_sketch(&mut a, 20, 20, 5);
    let marcar = |a: &mut App, e: &[u16], t: &str| {
        let sel: Vec<crate::diseno::Sel> = e.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
        a.diseno.elegir_varios(&sel);
        assert!(a.diseno.aplicar_relieve(t), "{t}: {}", a.diseno.aviso());
    };
    marcar(&mut a, &[afuera, hueco], "v");
    marcar(&mut a, &[punto], "en v 4");
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.hay_en_v_cara() && !a.diseno.hay_relieve_cara());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let v: Vec<_> = a.proceso.operaciones.iter().filter(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::TalladoV).copied().collect();
    assert_eq!(v.len(), 1, "{:?}", a.proceso.operaciones.iter().map(|o| o.nombre.como_str().to_string()).collect::<Vec<_>>());
    assert_eq!(v[0].capa.como_str(), crate::tallado::CAPA_EN_V);
    assert_eq!(v[0].profundidad, cam_biblioteca::proceso::Profundidad::Fija(Q64::de_entero(4)), "el tope más hondo de los contornos");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("(Tallado en V"), "{}", &g[..g.len().min(600)]);
    let zs: Vec<f64> = g.lines().filter(|l| l.starts_with("G1")).filter_map(|l| l.split(' ').find(|w| w.starts_with('Z'))).map(|w| w[1..].parse().unwrap()).collect();
    assert!(zs.iter().all(|&z| (-3.0 - 1e-9..=1e-9).contains(&z)), "entre la superficie y el cono de la fresa");
    // El simulador: sin choques; el medio del aro a 3, el hueco de la «O» sin tocar y el punto
    // con fondo plano a 3 (el cono de la fresa).
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "{c:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!((z(77.0, 40.0) + 3.0).abs() < 0.3, "el medio del aro: {}", z(77.0, 40.0));
    assert!(z(60.0, 40.0).abs() < 0.01, "el hueco de la O");
    assert!((z(20.0, 20.0) + 3.0).abs() < 0.3, "el punto: {}", z(20.0, 20.0));
    assert!(z(100.0, 70.0).abs() < 0.01, "lejos, sin tocar");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/letras_en_v.png"), &pant.s()).ok();
    }
    // Sin la «O» en V, solo queda el punto: el aro ya no se talla.
    for e in [afuera, hueco] {
        assert!(a.diseno.croquis.quitar_relieve(e));
    }
    assert!(a.diseno.croquis.poner_relieve(punto, croquis::tallado::Relieve { altura: Q64::CERO, ..a.diseno.croquis.relieves[2] }).is_ok());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!(z(77.0, 40.0).abs() < 0.01, "el aro ya no: {}", z(77.0, 40.0));
    assert!((z(20.0, 20.0) + 3.0).abs() < 0.3, "el punto sí: {}", z(20.0, 20.0));
}

#[test]
fn aplique_tallado_de_punta_a_punta() {
    // Una flor sobre un bloque de 120 × 80 × 20: un fondo plano redondo, el centro en domo de 6
    // y seis pétalos en domo de 4; desbaste y acabado, y el simulador.
    let mut a = app_trabajo(120, 80, 20);
    let mut pant = Pantalla_::nueva();
    a.cinta.pestana = crate::cinta::PESTANA_MATERIAL;
    a.dibujar(&pant.s(), 0);
    let r = a.cinta.rect_comando(Comando::App(id::NUEVO_SKETCH)).expect("botón Sketch");
    clic_en(&mut a, r.centro());
    a.dibujar(&pant.s(), 0);
    let p = a.diseno.punto_3d(60, 40, 20);
    clic_en(&mut a, p);
    assert!(a.diseno.en_sketch(), "{}", a.diseno.aviso());
    let centro = circulo_en_sketch(&mut a, 60, 40, 8);
    let mut petalos = Vec::new();
    for k in 0..6 {
        let ang = k as f64 * std::f64::consts::TAU / 6.0;
        petalos.push(circulo_en_sketch(&mut a, 60 + (17.0 * ang.cos()).round() as i64, 40 + (17.0 * ang.sin()).round() as i64, 6));
    }
    let aro = circulo_en_sketch(&mut a, 60, 40, 30);
    let relieve = |a: &mut App, e: &[u16], t: &str| {
        let sel: Vec<crate::diseno::Sel> = e.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
        a.diseno.elegir_varios(&sel);
        assert!(a.diseno.aplicar_relieve(t), "{t}: {}", a.diseno.aviso());
    };
    // El aro es el fondo (plano de 0); afuera de él no se toca.
    relieve(&mut a, &[aro], "0 plano");
    relieve(&mut a, &petalos, "4 domo mayor");
    relieve(&mut a, &[centro], "6 domo mayor");
    assert_eq!(a.diseno.croquis.n_relieves, 8);
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.hay_relieve_cara());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let rel: Vec<_> = a.proceso.operaciones.iter().filter(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve).copied().collect();
    assert_eq!(rel.len(), 2, "desbaste y acabado: {:?}", a.proceso.operaciones.iter().map(|o| o.nombre.como_str().to_string()).collect::<Vec<_>>());
    assert!(!rel[0].relieve.acabado && rel[1].relieve.acabado);
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let g = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert!(g.contains("(Relieve desbaste") && g.contains("(Relieve acabado"), "{}", &g[..g.len().min(600)]);
    assert!(g.matches("M6").count() >= 2, "la plana para desbastar y la de bola para el acabado");
    // Z nunca más arriba de la superficie mientras corta, ni más abajo que la ranura.
    let mut z_min = f64::MAX;
    for l in g.lines().filter(|l| l.starts_with("G1")) {
        if let Some(z) = l.split(' ').find(|w| w.starts_with('Z')) {
            let z: f64 = z[1..].parse().unwrap();
            assert!(z <= 1e-9, "corta arriba de la superficie: {l}");
            z_min = z_min.min(z);
        }
    }
    assert!((z_min + 6.0).abs() < 0.01, "lo más hondo: el fondo (el domo de 6 llega a la superficie): {z_min}");
    // El simulador: sin choques; el centro del domo queda arriba y el fondo abajo.
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "{c:?}");
    let z = |x, y| a.sim.altura(x, y).unwrap();
    assert!(z(60., 40.) > -0.3, "lo alto del domo del centro: {}", z(60., 40.));
    assert!((z(60. + 23.5, 40.) + 6.0).abs() < 0.3, "entre los pétalos y el aro, el fondo: {}", z(83.5, 40.));
    assert!(z(5., 5.).abs() < 0.01, "afuera del aro, sin tocar");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/aplique_tallado.png"), &pant.s()).ok();
    }
    // El mismo desbaste por el tensor: el archivo guarda la estrategia, el programa no corta arriba
    // de la superficie ni más hondo que el fondo, y el simulador no ve choques ni mordidas.
    let k = (0..a.proceso.operaciones.len()).find(|&k| a.proceso.operaciones.iter().nth(k).is_some_and(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve && !o.relieve.acabado)).unwrap();
    a.proceso.operacion_mut(k).unwrap().relieve.tensor = true;
    let mut texto = String::new();
    a.proceso.escribir(|l| texto.push_str(core::str::from_utf8(l).unwrap()));
    assert!(texto.contains("relieve.estrategia = tensor\n"), "{texto}");
    assert_eq!(cam_biblioteca::proceso::Proceso::leer(texto.as_bytes()).unwrap(), a.proceso);
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let g2 = String::from(core::str::from_utf8(a.editor.texto()).unwrap());
    assert_ne!(g2, g, "el desbaste cambió");
    let mut z_min = f64::MAX;
    for l in g2.lines().filter(|l| l.starts_with("G1")) {
        if let Some(z) = l.split(' ').find(|w| w.starts_with('Z')) {
            let z: f64 = z[1..].parse().unwrap();
            assert!(z <= 1e-9, "corta arriba de la superficie: {l}");
            z_min = z_min.min(z);
        }
    }
    assert!((z_min + 6.0).abs() < 0.01, "lo más hondo, el fondo: {z_min}");
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "por el tensor: {c:?}");
    let z = |x, y| a.sim.altura(x, y).unwrap();
    assert!(z(60., 40.) > -0.3, "por el tensor, lo alto del domo del centro: {}", z(60., 40.));
    assert!((z(60. + 23.5, 40.) + 6.0).abs() < 0.3, "por el tensor, el fondo: {}", z(83.5, 40.));
    assert!(z(5., 5.).abs() < 0.01, "por el tensor, afuera del aro sin tocar");
    std::eprintln!("aplique tallado: {} líneas con el desbaste de siempre, {} por el tensor", g.lines().count(), g2.lines().count());
}

#[test]
fn calado_con_relieve_de_punta_a_punta() {
    // Un medallón calado sobre un bloque de 140 × 100 × 18: la pieza es un círculo de 45 (se
    // suelta por fuera con sus puentes), adentro un fondo plano de 40 con tres hojas en domo de 4
    // y dos huecos pasantes de 5 entre ellas. Primero el relieve, después los huecos y al final la
    // pieza.
    let mut a = app_trabajo(140, 100, 18);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = circulo_en_sketch(&mut a, 70, 50, 45);
    let fondo = circulo_en_sketch(&mut a, 70, 50, 40);
    let hojas = [circulo_en_sketch(&mut a, 50, 50, 8), circulo_en_sketch(&mut a, 90, 50, 8), circulo_en_sketch(&mut a, 70, 72, 8)];
    let huecos = [circulo_en_sketch(&mut a, 58, 28, 5), circulo_en_sketch(&mut a, 82, 28, 5)];
    let relieve = |a: &mut App, e: &[u16], t: &str| {
        let sel: Vec<crate::diseno::Sel> = e.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
        a.diseno.elegir_varios(&sel);
        assert!(a.diseno.aplicar_relieve(t), "{t}: {}", a.diseno.aviso());
    };
    relieve(&mut a, &[fondo], "0 plano");
    relieve(&mut a, &hojas, "4 domo mayor");
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18), "{}", a.diseno.aviso());
    assert!(maquinar(&mut a, &huecos, TipoExtrusion::Corte, 18), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ESC);
    assert!(a.diseno.hay_relieve_cara());
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    use cam_biblioteca::proceso::{Profundidad, TipoOperacion as T};
    let tipos: Vec<_> = a.proceso.operaciones.iter().map(|o| o.tipo).collect();
    let nombres: Vec<_> = a.proceso.operaciones.iter().map(|o| o.nombre.como_str().to_string()).collect();
    let pos = |t: T| tipos.iter().position(|&x| x == t).unwrap_or_else(|| panic!("falta {t:?}: {nombres:?}"));
    assert!(pos(T::Relieve) < pos(T::ContornoInterior) && pos(T::ContornoInterior) < pos(T::ContornoExterior), "{nombres:?}");
    let int = a.proceso.operaciones.iter().find(|o| o.tipo == T::ContornoInterior).unwrap();
    assert_eq!(int.profundidad, Profundidad::Pasante);
    let ext = a.proceso.operaciones.iter().find(|o| o.tipo == T::ContornoExterior).unwrap();
    assert!(ext.puentes > 0, "la pieza queda sujeta");
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "{c:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    for (x, y) in [(58.0, 28.0), (82.0, 28.0)] {
        assert!(z(x, y) < -17.9, "hueco pasante en ({x}, {y}): {}", z(x, y));
    }
    assert!(z(50.0, 50.0) > -0.5 && z(90.0, 50.0) > -0.5, "lo alto de las hojas");
    assert!((z(70.0, 40.0) + 4.0).abs() < 0.3, "el fondo entre las hojas: {}", z(70.0, 40.0));
    assert!(z(70.0, 3.0) < -17.9, "afuera de la pieza, cortado: {}", z(70.0, 3.0));
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/calado_relieve.png"), &pant.s()).ok();
    }
}

#[test]
fn relieve_desde_una_imagen() {
    // Un rectángulo de 80 × 40 sobre un bloque de 120 × 80 × 20 con una imagen de 80 × 40
    // píxeles: un círculo claro en el medio que se oscurece hacia afuera (negro en las
    // esquinas). Lo claro queda arriba (toca la superficie) y lo negro 5 abajo.
    let tmp = Tmp::nueva("imagen-relieve");
    let png = tmp.ruta("cerro claro.png");
    let px: Vec<u32> = (0..80 * 40)
        .map(|k| {
            let (x, y) = ((k % 80) as f64 + 0.5 - 40.0, (k / 80) as f64 + 0.5 - 20.0);
            let g = (255.0 * (1.0 - (x * x + y * y).sqrt() / 20.0).max(0.0)).round() as u32;
            g << 16 | g << 8 | g
        })
        .collect();
    rustgraph_png::guardar_png(&png, 80, 40, &px).unwrap();
    let mut a = app_trabajo(120, 80, 20);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let lado = rect_en_sketch(&mut a, 20, 20, 100, 60);
    // Sin nada elegido, lo dice y no abre el diálogo.
    a.diseno.elegir_varios(&[]);
    a.ejecutar(id::IMAGEN_RELIEVE);
    assert_eq!(a.modal, Modal::Ninguno);
    assert!(a.diseno.aviso().contains("contorno cerrado"), "{}", a.diseno.aviso());
    // Con el rectángulo: el diálogo para elegir el PNG.
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    a.ejecutar(id::IMAGEN_RELIEVE);
    assert_eq!(a.modal, Modal::Dialogo(Proposito::ImagenRelieve));
    a.modal = Modal::Ninguno;
    // Un archivo que no está: lo dice y no cambia nada.
    assert!(!a.poner_imagen_relieve(tmp.ruta("no está.png").as_bytes()));
    assert!(a.texto_modal().is_some_and(|t| t.contains("no se pudo leer")), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    assert_eq!(a.diseno.croquis.n_relieves, 0);
    // El que sí: 3 mm de fábrica, sumado.
    assert!(a.poner_imagen_relieve(png.as_bytes()), "{:?} {}", a.texto_modal(), a.diseno.aviso());
    assert!(a.diseno.aviso().contains("80 × 40"), "{}", a.diseno.aviso());
    let c = &a.diseno.croquis;
    assert_eq!((c.n_relieves, c.relieves[0].forma, c.relieves[0].altura), (1, croquis::tallado::TipoForma::Imagen, Q64::de_entero(3)));
    assert_eq!(c.imagen.ruta(), png);
    // La altura se escribe como cualquier relieve; la inversión cambia la huella.
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    assert!(a.diseno.aplicar_relieve("5 imagen"), "{}", a.diseno.aviso());
    assert_eq!(a.diseno.croquis.relieves[0].altura, Q64::de_entero(5));
    let h = a.diseno.huella_relieve_cara();
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    assert!(a.diseno.aplicar_relieve("imagen invertida"));
    assert!(a.diseno.croquis.imagen.invertir && a.diseno.huella_relieve_cara() != h);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(lado)]);
    assert!(a.diseno.aplicar_relieve("imagen normal"));
    assert_eq!(a.diseno.huella_relieve_cara(), h);
    tecla(&mut a, codigo::ESC);
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    let rel = a.proceso.operaciones.iter().filter(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve).count();
    assert_eq!(rel, 2, "desbaste y acabado: {:?}", a.proceso.operaciones.iter().map(|o| o.nombre.como_str().to_string()).collect::<Vec<_>>());
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let ch = a.sim.choques();
    assert_eq!((ch.rapidos, ch.mordidas), (0, 0), "{ch:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!(z(60.0, 40.0) > -0.4, "lo claro del medio, arriba: {}", z(60.0, 40.0));
    assert!((z(60.0 + 10.0, 40.0) + 2.5).abs() < 0.4, "a medio camino, medio gris: {}", z(70.0, 40.0));
    assert!((z(24.0, 24.0) + 5.0).abs() < 0.3, "lo negro de la esquina, abajo: {}", z(24.0, 24.0));
    assert!(z(5.0, 5.0).abs() < 0.01, "afuera del rectángulo, sin tocar");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/relieve_imagen.png"), &pant.s()).ok();
    }
}

#[test]
fn contornos_de_una_imagen_al_sketch() {
    // Un dibujo negro sobre papel blanco de 120 × 80 píxeles: un aro (radio 25 con hueco de 15)
    // y una mancha redonda de radio 8, con algo de ruido suelto. Adentro de un rectángulo de
    // 120 × 80 mm: 1 mm por píxel.
    let tmp = Tmp::nueva("contornos-imagen");
    let png = tmp.ruta("dibujo.png");
    let px: Vec<u32> = (0..120 * 80)
        .map(|k| {
            let (x, y) = ((k % 120) as f64 + 0.5, (k / 120) as f64 + 0.5);
            let d = ((x - 45.0).powi(2) + (y - 40.0).powi(2)).sqrt();
            let m = ((x - 100.0).powi(2) + (y - 40.0).powi(2)).sqrt();
            let ruido = k % 977 == 0;
            let negro = (15.0..25.0).contains(&d) || m < 8.0 || ruido;
            if negro { 0x10_1010 } else { 0xF0_F0F0 }
        })
        .collect();
    rustgraph_png::guardar_png(&png, 120, 80, &px).unwrap();
    let blanco = tmp.ruta("blanco.png");
    rustgraph_png::guardar_png(&blanco, 10, 10, &[0xFF_FFFF; 100]).unwrap();
    let mut a = app_trabajo(140, 100, 20);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let marco = rect_en_sketch(&mut a, 10, 10, 130, 90);
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(marco)]);
    a.ejecutar(id::CONTORNOS_IMAGEN);
    assert_eq!(a.modal, Modal::Dialogo(Proposito::ContornosImagen));
    a.modal = Modal::Ninguno;
    // Una imagen toda pareja no tiene contornos: lo dice.
    assert!(!a.contornos_de_imagen(blanco.as_bytes()));
    assert!(a.texto_modal().is_some_and(|t| t.contains("pareja")), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    let antes = a.diseno.croquis.n_entidades;
    assert!(a.contornos_de_imagen(png.as_bytes()), "{:?} {}", a.texto_modal(), a.diseno.aviso());
    assert!(a.diseno.aviso().starts_with("3 contornos") && a.diseno.aviso().contains("oscuro"), "{}", a.diseno.aviso());
    let nuevas: Vec<u16> = a.diseno.croquis.vivos_entidades().filter(|&e| e as usize >= antes).collect();
    assert!(nuevas.len() > 30 && nuevas.len() < 400, "{} líneas", nuevas.len());
    // Todas forman contornos cerrados, y quedan donde estaba el dibujo (la imagen va de arriba
    // hacia abajo: la fila 40 es y = 50 en la cara).
    let c = &a.diseno.croquis;
    let mut t = [croquis::extrusion::TramoContorno { e: 0, adelante: true }; croquis::extrusion::MAX_CONTORNO];
    for &e in &nuevas {
        assert!(croquis::extrusion::contorno(c, e, &mut t).is_some(), "línea {e} suelta");
        if let croquis::Forma::Linea { a: p, .. } = c.forma(e) {
            let q = c.p(p);
            let (d, m) = (fq(q.distancia(&Punto2::de_enteros(55, 50))), fq(q.distancia(&Punto2::de_enteros(110, 50))));
            // Los escalones de los píxeles (hasta √½ mm) más la simplificación (½ mm).
            assert!((d - 15.0).abs() < 1.25 || (d - 25.0).abs() < 1.25 || (m - 8.0).abs() < 1.25, "({}, {}) fuera del dibujo", fq(q.x), fq(q.y));
        }
    }
    // Se tallan en V: el aro por el medio, el hueco sin tocar.
    let sel: Vec<crate::diseno::Sel> = nuevas.iter().map(|&e| crate::diseno::Sel::Entidad(e)).collect();
    a.diseno.elegir_varios(&sel);
    assert!(a.diseno.aplicar_relieve("v"), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ESC);
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.proceso.operaciones.iter().any(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::TalladoV));
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let ch = a.sim.choques();
    assert_eq!((ch.rapidos, ch.mordidas), (0, 0), "{ch:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!(z(55.0 + 20.0, 50.0) < -2.5, "el medio del aro: {}", z(75.0, 50.0));
    assert!(z(55.0, 50.0).abs() < 0.01, "el hueco del aro");
    assert!(z(110.0, 50.0) < -2.5, "la mancha: {}", z(110.0, 50.0));
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/contornos_imagen.png"), &pant.s()).ok();
    }
}

#[test]
fn molduras_y_texturas_de_punta_a_punta() {
    // Un panel levantado de 100 × 60 sobre un bloque de 120 × 80 × 20: alrededor un fondo
    // plano (de 112 × 72), el panel con bocel de 3 de alto y 8 de ancho en el borde, y en un
    // círculo del medio estrías de 1 de hondo y paso 4 restadas.
    let mut a = app_trabajo(120, 80, 20);
    let mut pant = Pantalla_::nueva();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let fondo = rect_en_sketch(&mut a, 4, 4, 116, 76);
    let panel = rect_en_sketch(&mut a, 10, 10, 110, 70);
    let medio = circulo_en_sketch(&mut a, 60, 40, 15);
    let relieve = |a: &mut App, e: u16, t: &str| {
        a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(e)]);
        assert!(a.diseno.aplicar_relieve(t), "{t}: {}", a.diseno.aviso());
    };
    relieve(&mut a, fondo, "0 plano");
    relieve(&mut a, panel, "3 bocel 8 sumar");
    // Sin el paso, lo dice y no cambia nada.
    a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(medio)]);
    assert!(!a.diseno.aplicar_relieve("1 estrías restar"));
    assert!(a.diseno.aviso().contains("paso"), "{}", a.diseno.aviso());
    relieve(&mut a, medio, "1 estrías 4 restar");
    assert_eq!(a.diseno.croquis.n_relieves, 3);
    tecla(&mut a, codigo::ESC);
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert_eq!(a.proceso.operaciones.iter().filter(|o| o.tipo == cam_biblioteca::proceso::TipoOperacion::Relieve).count(), 2);
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let ch = a.sim.choques();
    assert_eq!((ch.rapidos, ch.mordidas), (0, 0), "{ch:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    // Lo alto del panel toca la superficie; el bocel baja hacia el borde.
    assert!(z(30.0, 40.0).abs() < 0.3, "lo plano del panel: {}", z(30.0, 40.0));
    let bocel = 3.0 * (1.0 - 0.25f64).sqrt() - 3.0;
    assert!((z(14.0, 40.0) - bocel).abs() < 0.3, "a medio bocel: {} contra {bocel}", z(14.0, 40.0));
    assert!(z(10.5, 40.0) < -1.0, "junto al borde, abajo: {}", z(10.5, 40.0));
    assert!((z(7.0, 40.0) + 3.0).abs() < 0.3, "el fondo alrededor: {}", z(7.0, 40.0));
    // Las estrías: el fondo de una ranura a 1 y la cresta entre dos casi arriba.
    assert!((z(62.0, 40.0) + 1.0).abs() < 0.3, "el fondo de la ranura: {}", z(62.0, 40.0));
    assert!(z(60.0, 40.0) > -0.4, "la cresta: {}", z(60.0, 40.0));
    assert!(z(2.0, 2.0).abs() < 0.01, "afuera del fondo, sin tocar");
    if let Ok(dir) = std::env::var("CAPTURAS") {
        a.vista.camara.isometrica();
        a.dibujar(&pant.s(), 0);
        rustgraph_png::guardar_surface_png(&format!("{dir}/molduras_texturas.png"), &pant.s()).ok();
    }
}

#[test]
fn moldura_de_borde_a_borde() {
    // Una cuña de 80 de largo que se abre de 12 a 32 (como una hoja o el trazo de una letra), con
    // bocel de 3 de borde a borde sobre un fondo plano: el lomo toca la superficie en la punta
    // angosta y en la ancha.
    let mut a = app_trabajo(120, 80, 20);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let fondo = rect_en_sketch(&mut a, 5, 5, 115, 75);
    let c = &mut *a.diseno.croquis;
    let p = [(20, 34), (100, 24), (100, 56), (20, 46)].map(|(x, y)| c.agregar_punto(Punto2::de_enteros(x, y)).unwrap());
    let cuna: Vec<u16> = (0..4).map(|k| c.agregar_linea(p[k], p[(k + 1) % 4], 0).unwrap()).collect();
    for (e, t) in [(fondo, "0 plano"), (cuna[0], "3 bocel sumar")] {
        a.diseno.elegir_varios(&[crate::diseno::Sel::Entidad(e)]);
        assert!(a.diseno.aplicar_relieve(t), "{t}: {}", a.diseno.aviso());
    }
    assert_eq!(a.diseno.croquis.relieves[1].paso, Q64::CERO);
    tecla(&mut a, codigo::ESC);
    a.ejecutar(id::MECANIZAR);
    a.modal = Modal::Ninguno;
    assert!(a.generar_programa(), "{:?}", a.texto_modal());
    a.modal = Modal::Ninguno;
    a.ejecutar(id::VERIFICAR);
    let ch = a.sim.choques();
    assert_eq!((ch.rapidos, ch.mordidas), (0, 0), "{ch:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    for x in [30.0, 60.0, 90.0] {
        assert!(z(x, 40.0) > -0.5, "el lomo en x = {x}: {}", z(x, 40.0));
    }
    assert!((z(10.0, 40.0) + 3.0).abs() < 0.3, "el fondo: {}", z(10.0, 40.0));
}

#[test]
fn el_centro_de_mecanizado_y_el_orden_por_herramienta() {
    // La tapa en el centro de mecanizado de fábrica (almacén de 24): el rebaje con la T1, los
    // agujeros con la T4 y la pieza otra vez con la T1.
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(200, 120, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 190, 110);
    let rebaje = rect_en_sketch(&mut a, 70, 40, 130, 80);
    let agujeros = [(25, 25), (175, 25), (25, 95), (175, 95)].map(|(x, y)| {
        let c = &mut *a.diseno.croquis;
        let p = c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
        c.agregar_circulo(p, Q64::de_fraccion(5, 2), 0).unwrap()
    });
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6), "{}", a.diseno.aviso());
    assert!(maquinar(&mut a, &agujeros, TipoExtrusion::Corte, 18), "{}", a.diseno.aviso());
    elegir_herramienta(&mut a, &agujeros, "T4 Broca 5");
    tecla(&mut a, codigo::ENTER);
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ESC);
    let n = a.maquinas.iter().position(|m| m.nombre.como_str() == "Centro de mecanizado").expect("de fábrica");
    a.elegir_maquina_del_taller(n);
    a.modal = Modal::Ninguno;
    // El rebaje va antes que los agujeros: T1, T4, T1 (tres cambios).
    {
        let g = a.gestor.as_mut().unwrap();
        let i = g.ops().iter().position(|o| o.op.tipo == cam_biblioteca::proceso::TipoOperacion::Perforado).unwrap();
        if i == 0 {
            g.mover(0, 1);
        }
        assert_eq!(g.cambios_de_herramienta(), 3);
    }
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    let m = a.texto_modal().unwrap_or("").to_string();
    a.modal = Modal::Ninguno;
    assert!(m.contains("Centro de mecanizado: 3 cambios desde el almacén"), "{m}");
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert!(g.contains("T1 M6\nT4\nG43 H1\n") && g.contains("T4 M6\nT1\nG43 H4\n"), "{g}");
    assert!(g.contains("\nG49\nM5\nM30\n") && !g.contains("G53"), "{g}");
    a.accion_trayectorias(AccionTray::Verificar);
    a.modal = Modal::Ninguno;
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "{c:?}");
    // Ordenar por herramienta: la pieza se queda al final (suelta la pieza); el rebaje no se
    // junta con ella, así que no hay nada que ganar.
    a.accion_trayectorias(AccionTray::OrdenarPorHerramienta);
    let m = a.texto_modal().unwrap_or("").to_string();
    a.modal = Modal::Ninguno;
    assert!(m.contains("Ya estaba en el mejor orden: 3 cambios"), "{m}");
    // Una copia del rebaje y otra de los agujeros, intercaladas: T1, T4, T1, T4, T1.
    {
        let g = a.gestor.as_mut().unwrap();
        g.copiar_despues(1).unwrap();
        g.copiar_despues(0).unwrap();
        g.mover(1, 1);
        assert_eq!(g.cambios_de_herramienta(), 5);
    }
    a.accion_trayectorias(AccionTray::OrdenarPorHerramienta);
    let m = a.texto_modal().unwrap_or("").to_string();
    a.modal = Modal::Ninguno;
    assert!(m.contains("5 cambios de herramienta pasan a 3"), "{m}");
    let tipos: Vec<_> = a.gestor.as_ref().unwrap().ops().iter().map(|o| (o.op.tipo, o.op.herramienta)).collect();
    use cam_biblioteca::proceso::TipoOperacion as T;
    assert_eq!(tipos, [(T::Vaciado, 1), (T::Vaciado, 1), (T::Perforado, 4), (T::Perforado, 4), (T::ContornoExterior, 1)]);
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    assert_eq!(g.matches(" M6\n").count(), 3, "{g}");
}

#[test]
fn manual_la_tapa_de_punta_a_punta() {
    // La pieza del capítulo 1 del manual de uso, paso por paso: una tapa de 180 × 100 sacada de
    // un bloque de MDF de 200 × 120 × 18, con un rebaje de 60 × 40 y 6 de hondo en el medio y
    // cuatro agujeros pasantes de Ø5 en las esquinas. Lo que dice el manual sale de acá.
    use crate::trayectorias::AccionTray;
    let mut a = app_trabajo(200, 120, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let pieza = rect_en_sketch(&mut a, 10, 10, 190, 110);
    let rebaje = rect_en_sketch(&mut a, 70, 40, 130, 80);
    let agujeros = [(25, 25), (175, 25), (25, 95), (175, 95)].map(|(x, y)| {
        let c = &mut *a.diseno.croquis;
        let p = c.agregar_punto(Punto2::de_enteros(x, y)).unwrap();
        c.agregar_circulo(p, Q64::de_fraccion(5, 2), 0).unwrap()
    });
    assert!(maquinar(&mut a, &[rebaje], TipoExtrusion::Corte, 6), "{}", a.diseno.aviso());
    assert!(maquinar(&mut a, &agujeros, TipoExtrusion::Corte, 18), "{}", a.diseno.aviso());
    // A los agujeros se les elige la broca de su diámetro en el panel del corte.
    let vistas = elegir_herramienta(&mut a, &agujeros, "T4 Broca 5");
    assert!(vistas.last().unwrap().contains("T4 Broca 5"), "{vistas:?}");
    tecla(&mut a, codigo::ENTER);
    assert_eq!(a.diseno.herr_de_fila("Agujero Ø5 pasante").as_deref(), Some("T4 Broca 5"));
    assert!(maquinar(&mut a, &[pieza], TipoExtrusion::Saliente, 18), "{}", a.diseno.aviso());
    tecla(&mut a, codigo::ESC);
    // Máquina → Fresadora: una operación por maquinado.
    a.ejecutar(id::MAQUINA_1);
    let n = a.gestor.as_ref().unwrap().ops().len();
    let titulos: Vec<String> = (0..n).map(|i| a.gestor.as_ref().unwrap().titulo(i).como_str().to_string()).collect();
    eprintln!("operaciones: {titulos:#?}");
    assert_eq!(n, 3, "{titulos:?}");
    assert!(titulos.iter().any(|t| t.contains("Vaciado")), "{titulos:?}");
    assert!(titulos.iter().any(|t| t.contains("Perforado")), "{titulos:?}");
    assert!(titulos.iter().any(|t| t.contains("Contorno")), "{titulos:?}");
    // El contorno de la pieza es el último (lo que suelta la pieza va al final) y lleva puentes.
    assert!(titulos[n - 1].contains("Contorno"), "{titulos:?}");
    use cam_biblioteca::proceso::TipoOperacion as T;
    let ext = a.proceso.operaciones.iter().find(|o| o.tipo == T::ContornoExterior).unwrap();
    assert!(ext.puentes > 0, "la pieza queda sujeta");
    // Regenerar: el programa.
    a.accion_trayectorias(AccionTray::Regenerar { solo_sucias: false });
    a.modal = Modal::Ninguno;
    let g = String::from_utf8_lossy(a.editor.texto()).into_owned();
    eprintln!("{}", g.lines().take(30).collect::<Vec<_>>().join("\n"));
    assert!(g.starts_with("%\n(generado por RustGraph CAM)\nG21 G90 G17 G54\n"), "{g}");
    assert!(g.contains("T4 M6"), "la broca de 5: {g}");
    assert!(g.contains("T1 M6"), "la fresa de 6: {g}");
    assert!(g.trim_end().ends_with("M30\n%") || g.trim_end().ends_with("%"), "{g}");
    assert!(!a.sucias().iter().any(|&s| s), "regeneradas");
    // Verify: sin choques, el rebaje a 6, los agujeros y el contorno pasantes.
    a.accion_trayectorias(AccionTray::Verificar);
    a.modal = Modal::Ninguno;
    let c = a.sim.choques();
    assert_eq!((c.rapidos, c.mordidas), (0, 0), "{c:?}");
    let z = |x: f64, y: f64| a.sim.altura(x, y).unwrap();
    assert!((z(100.0, 60.0) + 6.0).abs() < 0.2, "el rebaje: {}", z(100.0, 60.0));
    for (x, y) in [(25.0, 25.0), (175.0, 95.0)] {
        assert!(z(x, y) < -17.9, "agujero en ({x}, {y}): {}", z(x, y));
    }
    assert!(z(50.0, 30.0) > -0.1, "la cara de la tapa queda: {}", z(50.0, 30.0));
    // Post: pide dónde guardar, con el nombre de Propiedades → Archivos.
    a.fijar_modo(Modo::Diseno);
    a.accion_trayectorias(AccionTray::Post);
    assert!(matches!(a.modal, Modal::Dialogo(_)), "{:?}", a.texto_modal());
    eprintln!("post: {}", a.nombre_programa_post().como_str());
}

#[test]
fn el_circulo_se_ubica_desde_las_aristas_que_se_elijan() {
    // Un frente de 600 × 400 × 18: el círculo de Ø35 a 64 del borde derecho y a 32 del de arriba.
    // Se elige la arista y el círculo, y se da la cota. Al agrandar el material, el círculo sigue
    // a esas distancias de sus bordes.
    use crate::diseno::{Accion, Sel};
    let mut a = app_trabajo(600, 400, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    mover_mm(&mut a, 300, 200);
    escribir(&mut a, "c");
    clic_mm(&mut a, 300, 200);
    mover_mm(&mut a, 320, 200);
    escribir(&mut a, "35");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    let c = &a.diseno.croquis;
    let k = c.vivos_entidades().find(|&e| matches!(c.forma(e), Forma::Circulo { .. })).unwrap();
    // Las cuatro aristas de la cara están, de construcción (no se maquinan).
    let aristas: Vec<u16> = c.vivos_entidades().filter(|&e| c.entidades[e as usize].construccion && matches!(c.forma(e), Forma::Linea { .. })).collect();
    assert_eq!(aristas.len(), 4);
    let arista = |a: &App, vertical: bool, lejos: i64| {
        let c = &a.diseno.croquis;
        *aristas.iter().find(|&&e| {
            let (p, q) = c.extremos(e).unwrap();
            let (p, q) = (c.p(p), c.p(q));
            if vertical { p.x == q.x && cerca(p.x, lejos) } else { p.y == q.y && cerca(p.y, lejos) }
        }).unwrap()
    };
    let (derecha, arriba) = (arista(&a, true, 600), arista(&a, false, 400));
    // La arista derecha y el círculo: se ofrece la cota, y mide del centro a la arista.
    a.diseno.elegir_varios(&[Sel::Entidad(derecha), Sel::Entidad(k)]);
    let mut ofrece = Vec::new();
    a.diseno.relaciones_posibles(|ac, _, _| ofrece.push(ac));
    assert!(ofrece.contains(&Accion::Cota), "{ofrece:?}");
    a.diseno.accion(Accion::Cota);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    escribir(&mut a, "64");
    tecla(&mut a, codigo::ENTER);
    // La de arriba, con la cota vertical.
    a.diseno.elegir_varios(&[Sel::Entidad(arriba), Sel::Entidad(k)]);
    a.diseno.accion(Accion::CotaV);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    escribir(&mut a, "32");
    tecla(&mut a, codigo::ENTER);
    let centro = |a: &App| {
        let c = &a.diseno.croquis;
        c.p(c.centro(k).unwrap())
    };
    let m = centro(&a);
    assert!(cerca(m.x, 600 - 64) && cerca(m.y, 400 - 32), "{m:?} aviso: {}", a.diseno.aviso());
    // El material crece: el círculo sigue a 64 del borde derecho y a 32 del de arriba.
    a.diseno.cambiar_material(Bloque { tipo: 0, largo: Q64::de_entero(800), ancho: Q64::de_entero(500), espesor: Q64::de_entero(18) });
    let m = centro(&a);
    assert!(cerca(m.x, 800 - 64) && cerca(m.y, 500 - 32), "{m:?}");
    // Las aristas no salen al dibujo ni al maquinado: solo el círculo.
    let mut trazos = 0;
    a.diseno.croquis.trazos(|_, _| trazos += 1);
    assert_eq!(trazos, 1);
    // Volver a entrar al sketch no repite las aristas.
    a.diseno.terminar();
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    let c = &a.diseno.croquis;
    assert_eq!(c.vivos_entidades().filter(|&e| c.entidades[e as usize].construccion).count(), 4);
}

#[test]
fn la_cazoleta_del_minifix_con_sus_cotas_desde_las_esquinas() {
    // Un lateral de 2450 × 600 × 18: la cazoleta de Ø35 con el centro a 64 del costado corto y a
    // 32 del largo. Con el círculo elegido, la cota horizontal y la vertical miden su centro desde
    // el cero (la esquina) y se escribe el valor.
    use crate::diseno::{Accion, Sel};
    let mut a = app_trabajo(2450, 600, 18);
    assert!(a.diseno.sketch_en_bloque(CaraMecanizado::Arriba));
    mover_mm(&mut a, 300, 300);
    escribir(&mut a, "c");
    clic_mm(&mut a, 300, 300);
    mover_mm(&mut a, 320, 300);
    escribir(&mut a, "35");
    tecla(&mut a, codigo::ENTER);
    tecla(&mut a, codigo::ESC);
    let k = a.diseno.croquis.vivos_entidades().find(|&e| matches!(a.diseno.croquis.forma(e), Forma::Circulo { .. })).unwrap();
    assert!(cerca(a.diseno.croquis.radio(k) * Q64::de_entero(2), 35));
    // La cota horizontal con el círculo solo: se ofrece y abre el valor medido (300).
    a.diseno.elegir_varios(&[Sel::Entidad(k)]);
    let mut ofrece = Vec::new();
    a.diseno.relaciones_posibles(|ac, _, _| ofrece.push(ac));
    assert!(ofrece.contains(&Accion::CotaH) && ofrece.contains(&Accion::CotaV), "{ofrece:?}");
    a.diseno.accion(Accion::CotaH);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    escribir(&mut a, "64");
    tecla(&mut a, codigo::ENTER);
    a.diseno.elegir_varios(&[Sel::Entidad(k)]);
    a.diseno.accion(Accion::CotaV);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    escribir(&mut a, "32");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    let centro = c.p(c.centro(k).unwrap());
    assert!(cerca(centro.x, 64) && cerca(centro.y, 32), "aviso: {}", a.diseno.aviso());
    // El círculo queda definido: centro y diámetro.
    assert_eq!(cotas(&a).len(), 3, "el diámetro y las dos de posición");
    // Los números fueron con el círculo (de 300 a 64): ninguno quedó suelto donde estaba (a más
    // de 80 de lo que mide; se pusieron a menos de 70).
    let sueltos = |a: &App| {
        let c = &a.diseno.croquis;
        c.vivas_restricciones()
            .filter(|&r| c.restricciones[r as usize].tipo.es_cota())
            .filter(|&r| {
                let (ancla, radio) = c.ancla_cota(r).unwrap();
                c.restricciones[r as usize].pos.distancia(&ancla) > radio + Q64::de_entero(80)
            })
            .count()
    };
    assert_eq!(sueltos(&a), 0, "los números acompañan a lo que miden");
    // Otro tamaño: la cota del diámetro abre su valor (35) y lo escrito lo reemplaza.
    let r = a.diseno.croquis.vivas_restricciones().find(|&r| matches!(a.diseno.croquis.restricciones[r as usize].tipo, Tipo::Diametro { .. })).expect("la cota del diámetro");
    a.diseno.elegir_varios(&[Sel::Restriccion(r)]);
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.escribiendo());
    escribir(&mut a, "35,5");
    tecla(&mut a, codigo::ENTER);
    let c = &a.diseno.croquis;
    assert!(cerca(c.radio(k) * Q64::de_entero(4), 71), "{:?}", c.radio(k));
    assert!(cerca(c.p(c.centro(k).unwrap()).x, 64), "el centro no se mueve");
    assert_eq!(sueltos(&a), 0, "con otro diámetro, el número sigue afuera del círculo");
    // Cortar adentro 13 (propone 18, el espesor: lo escrito lo reemplaza).
    a.diseno.elegir_varios(&[]);
    a.diseno.accion(Accion::CortarExtrusion);
    assert!(a.diseno.escribiendo(), "{}", a.diseno.aviso());
    escribir(&mut a, "13");
    tecla(&mut a, codigo::ENTER);
    assert!(a.diseno.vista_3d(), "{}", a.diseno.aviso());
    assert!(!hay_material(&a, [64., 32., 6.]) && hay_material(&a, [64., 32., 4.]), "13 de hondo en 18");
}

