//! Capturas de la app sin hardware (para revisar el diseño).
//!
//!     cargo run --release --example captura -- <carpeta_salida>

use cam::config;
use cam::{id, App, Logo, Memoria};
use bus::Evento;
use cam_biblioteca::contorno::{Contorno, Elemento, Figura};
use cam_biblioteca::nombre::Nombre;
use motor::q64::Punto2;
use motor::Point2D;
use rustgraph_render::Surface;

const DXF: &str = "  0\nSECTION\n  2\nENTITIES\n\
  0\nLWPOLYLINE\n  8\nCORTE\n 70\n1\n 10\n0\n 20\n0\n 10\n140\n 20\n0\n 10\n140\n 20\n70\n 42\n0.35\n 10\n0\n 20\n70\n\
  0\nCIRCLE\n  8\nAGUJEROS\n 10\n25\n 20\n35\n 40\n4\n\
  0\nCIRCLE\n  8\nAGUJEROS\n 10\n115\n 20\n35\n 40\n4\n\
  0\nLWPOLYLINE\n  8\nRANURA\n 70\n1\n 10\n50\n 20\n28\n 10\n90\n 20\n28\n 42\n1\n 10\n90\n 20\n42\n 10\n50\n 20\n42\n 42\n1\n\
  0\nLINE\n  8\nGRABADO\n 10\n45\n 20\n58\n 11\n95\n 21\n58\n\
  0\nENDSEC\n  0\nEOF\n";

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let (w, h) = (1366u32, 768u32);
    let cfg = config::leer(include_bytes!("../cam.conf"));
    // Logo: el de muestra (generado con `--example logo`), si está.
    let logo_png = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/logo.png")).ok();
    let logo = logo_png.as_ref().and_then(|png| {
        let i = rustgraph_imagen::info(png).ok()?;
        let mut t = vec![0u8; i.tamano_trabajo()];
        let px: &'static mut [u32] = Vec::leak(vec![0u32; i.pixeles()]);
        rustgraph_imagen::decodificar(png, &mut t, px).ok()?;
        Some(Logo { pixeles: px, ancho: i.ancho, alto: i.alto })
    });
    let vacio = Elemento { figura: Figura::Linea { a: motor::q64::Punto2::ORIGEN, b: motor::q64::Punto2::ORIGEN }, capa: Nombre::VACIO, entidad: 0 };
    let m = Memoria {
        editor: Vec::leak(vec![0u8; 8 << 20]),
        capa: Vec::leak(vec![0u32; (w * h) as usize]),
        dxf_texto: Vec::leak(vec![0u8; 1 << 20]),
        dxf_elementos: Vec::leak(vec![vacio; 10_000]),
        dxf_contornos: Vec::leak(vec![Contorno { ini: 0, n: 0, cerrado: false, profundidad: 0 }; 1000]),
        dxf_puntos: Vec::leak(vec![cam_biblioteca::proceso::PuntoCapa { p: motor::q64::Punto2::ORIGEN, capa: Nombre::VACIO }; 1000]),
        diseno: Vec::leak(vec![0u8; cam::diseno::bytes_memoria()]),
        diseno_color: Vec::leak(vec![0u32; (w * h) as usize]),
        diseno_caras: Vec::leak(vec![0u32; (w * h) as usize]),
        ensamble: Vec::leak(vec![0u8; cam::ensamble::bytes_memoria()]),
        ensamble_color: Vec::leak(vec![0u32; (w * h) as usize]),
        ensamble_caras: Vec::leak(vec![0u32; (w * h) as usize]),
        pieza_aux: Vec::leak(vec![0u8; cam::diseno::bytes_memoria()]),
        // SAFETY: todo en cero es un Q64 válido (un i128); así no se tocan las páginas.
        material: unsafe { let v = Vec::leak(vec![0u128; 3 << 19]); core::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut motor::q64::Q64, 3 << 19) },
        material_color: Vec::leak(vec![0u32; (w * h) as usize]),
        cubos: Vec::leak(vec![0u8; cam_biblioteca::capas::bytes_memoria()]),
        texto_w: Vec::leak(vec![0u8; 1 << 20]),
        archivos_nombres: Vec::leak(vec![0u8; componentes::dialogo::BANCO_NOMBRES]),
        archivos_entradas: Vec::leak(vec![Default::default(); componentes::dialogo::MAX_ENTRADAS]),
        campos: Vec::leak(vec![rustgraph_logica::TensorWidget::nuevo(); cam::CAMPOS]),
        previa: Vec::leak(vec![cam::previa::Trazo::VACIO; cam::previa::MAX_TRAMOS]),
        hoja: Vec::leak(vec![0u8; cam::informe::HOJA_BYTES]),
        hoja_renglones: Vec::leak(vec![0u32; cam::informe::HOJA_RENGLONES]),
        relieve: cam::tallado::MemoriaRelieve {
            alturas: Vec::leak(vec![motor::q64::Q64::CERO; cam::tallado::CELDAS]),
            dist: Vec::leak(vec![0i64; cam::tallado::CELDAS]),
            trabajo: Vec::leak(vec![0i64; cam::tallado::LARGO_TRABAJO]),
            huella: Vec::leak(vec![motor::q64::Q64::CERO; cam::tallado::LARGO_HUELLA]),
            z: Vec::leak(vec![motor::q64::Q64::CERO; cam::tallado::CELDAS]),
            medio: Vec::leak(vec![0i64; cam::tallado::CELDAS]),
        },
        en_v: cam::tallado::MemoriaV {
            dist: Vec::leak(vec![0i64; cam::tallado::CELDAS]),
            rasgo: Vec::leak(vec![0u32; cam::tallado::CELDAS]),
            marca: Vec::leak(vec![0u8; cam::tallado::CELDAS]),
            trabajo: Vec::leak(vec![0i64; cam::tallado::LARGO_TRABAJO_V]),
        },
        imagen_archivo: Vec::leak(vec![0u8; cam::imagen_relieve::ARCHIVO_BYTES]),
        imagen_trabajo: Vec::leak(vec![0u8; cam::imagen_relieve::TRABAJO_BYTES]),
        imagen_px: Vec::leak(vec![0u32; cam::imagen_relieve::PIXELES]),
        imagen_marcas: Vec::leak(vec![0u8; cam::imagen_relieve::MARCAS]),
        tensor: Vec::leak(vec![0u64; cam_biblioteca::tensor::PALABRAS]),
        imagen_vuelta: Vec::leak(vec![motor::q64::Punto2::ORIGEN; cam::imagen_relieve::VUELTA]),
        torno: Vec::leak(vec![motor::q64::Q64::CERO; cam::torno::MUESTRAS]),
        anillos: Vec::leak(vec![cam_biblioteca::torno::Anillo::default(); cam::torno::ANILLOS]),
    };
    let mut app = App::nueva(w, h, cfg, m, logo, 0);
    let mut px = vec![0u32; (w * h) as usize];
    let s = unsafe { Surface::new(px.as_mut_ptr(), w, h, w, 16, 8, 0) };
    let guardar = |nombre: &str, s: &Surface| {
        let ruta = format!("{dir}/{nombre}");
        rustgraph_png::guardar_surface_png(&ruta, s).unwrap();
        println!("{ruta}");
    };

    // 1. Inicio.
    app.dibujar(&s, 0);
    guardar("1_inicio.png", &s);

    // 1b. Diseño: placa con agujeros, ranura y cotas, dibujada con el ratón.
    app.evento(&Evento::MouseClick(Point2D::new(5, 5)));
    let mm = |app: &App, x: i64, y: i64| app.diseno.punto_en_pantalla(Punto2::de_enteros(x, y));
    let clic = |app: &mut App, x: i64, y: i64| {
        let p = mm(app, x, y);
        app.evento(&Evento::MouseMove(p));
        app.evento(&Evento::MouseClick(p));
        app.evento(&Evento::MouseSuelto(p));
    };
    let tecla = |app: &mut App, k: u32| {
        app.evento(&Evento::TeclaPresionada(k));
        app.evento(&Evento::TeclaLiberada(k));
    };
    app.evento(&Evento::MouseMove(Point2D::new(600, 400)));
    // 0. El trabajo, como se usa: material, cara, sketch y maquinados.
    {
        use cam::cinta::{self, Comando};
        use cam::diseno::{Accion, Sel};
        app.dibujar(&s, 0);
        guardar("0a_material.png", &s);
        let numero = |app: &mut App, v: &str| {
            for _ in 0..10 {
                tecla(app, 14);
            }
            for c in v.chars() {
                tecla(app, if c == '0' { 11 } else { c as u32 - '1' as u32 + 2 });
            }
        };
        numero(&mut app, "160");
        tecla(&mut app, 15);
        numero(&mut app, "100");
        tecla(&mut app, 15);
        numero(&mut app, "22");
        tecla(&mut app, 28);
        let apretar = |app: &mut App, p: Point2D| {
            app.evento(&Evento::MouseMove(p));
            app.evento(&Evento::MouseClick(p));
            app.evento(&Evento::MouseSuelto(p));
        };
        app.dibujar(&s, 0);
        let boton = app.cinta.rect_comando(Comando::App(id::NUEVO_SKETCH)).expect("botón Sketch").centro();
        apretar(&mut app, boton);
        let cara = app.diseno.punto_3d(80, 50, 22);
        app.dibujar(&s, 0);
        app.evento(&Evento::MouseMove(cara));
        app.dibujar(&s, 0);
        guardar("0b_elegir_cara.png", &s);
        apretar(&mut app, cara);
        app.dibujar(&s, 0);
        // Pieza, rebaje y dos agujeros.
        for (a, b) in [((8, 8), (152, 92)), ((24, 24), (84, 76))] {
            tecla(&mut app, 19); // R
            clic(&mut app, a.0, a.1);
            clic(&mut app, b.0, b.1);
            tecla(&mut app, 1);
        }
        for y in [28, 72] {
            tecla(&mut app, 46); // C
            clic(&mut app, 122, y);
            clic(&mut app, 129, y);
            tecla(&mut app, 1);
        }
        app.diseno.elegir_varios(&[]);
        let p = mm(&app, 100, 50);
        app.evento(&Evento::MouseMove(p));
        app.dibujar(&s, 0);
        guardar("0c_sketch.png", &s);
        // El círculo mientras se estira: la medida en su recuadro; al escribir, el campo en la figura.
        tecla(&mut app, 46); // C
        clic(&mut app, 60, 50);
        let p = mm(&app, 66, 50);
        app.evento(&Evento::MouseMove(p));
        app.dibujar(&s, 0);
        guardar("0c1_circulo_medida.png", &s);
        numero(&mut app, "30");
        app.dibujar(&s, 0);
        guardar("0c2_circulo_escrito.png", &s);
        for _ in 0..3 {
            tecla(&mut app, 1); // Esc: la medida, el centro y la herramienta
        }
        // Un agujero ubicado desde la arista derecha: la arista, el círculo y la cota (30 mm).
        let (agujero, derecha) = {
            let c = &app.diseno.croquis;
            let agujero = c.vivos_entidades().find(|&e| matches!(c.forma(e), croquis::Forma::Circulo { .. }) && c.p(c.centro(e).unwrap()).y < motor::q64::Q64::de_entero(50)).unwrap();
            let derecha = c.vivos_entidades().find(|&e| match c.forma(e) {
                croquis::Forma::Linea { a, b } => c.entidades[e as usize].construccion && c.p(a).x == motor::q64::Q64::de_entero(160) && c.p(b).x == motor::q64::Q64::de_entero(160),
                _ => false,
            }).unwrap();
            (agujero, derecha)
        };
        app.diseno.elegir_varios(&[Sel::Entidad(derecha), Sel::Entidad(agujero)]);
        app.diseno.accion(Accion::Cota);
        numero(&mut app, "30");
        tecla(&mut app, 28);
        app.diseno.elegir_varios(&[]);
        let p = mm(&app, 160, 50);
        app.evento(&Evento::MouseMove(p));
        app.dibujar(&s, 0);
        guardar("0c3_cota_desde_arista.png", &s);
        app.diseno.deshacer(); // las capturas que siguen, como estaban
        // Cortar adentro sin elegir: pide el clic; después, la profundidad.
        let boton = app.cinta.rect_comando(Comando::Diseno(Accion::CortarExtrusion)).expect("Cortar adentro").centro();
        apretar(&mut app, boton);
        let p = mm(&app, 60, 40);
        app.evento(&Evento::MouseMove(p));
        app.dibujar(&s, 0);
        guardar("0d_clic_adentro.png", &s);
        clic(&mut app, 60, 40);
        numero(&mut app, "8");
        app.dibujar(&s, 0);
        guardar("0e_profundidad.png", &s);
        tecla(&mut app, 28);
        let h1 = app.diseno.hoja();
        app.diseno.editar_sketch(h1);
        let redondos: Vec<Sel> = app.diseno.croquis.vivos_entidades().filter(|&e| matches!(app.diseno.croquis.forma(e), croquis::Forma::Circulo { .. })).map(Sel::Entidad).collect();
        app.diseno.elegir_varios(&redondos);
        tecla(&mut app, 49); // N
        tecla(&mut app, 28); // lo que propone: pasante
        app.diseno.editar_sketch(h1);
        app.diseno.elegir_varios(&[]);
        clic(&mut app, 100, 50);
        tecla(&mut app, 48); // B
        tecla(&mut app, 28);
        // Un sketch en el frente.
        app.dibujar(&s, 0);
        app.diseno.sketch_en_bloque(cam_biblioteca::proceso::CaraMecanizado::Frente);
        tecla(&mut app, 46);
        clic(&mut app, 50, 11);
        clic(&mut app, 55, 11);
        tecla(&mut app, 1);
        app.diseno.elegir_varios(&[]);
        tecla(&mut app, 49);
        numero(&mut app, "20");
        tecla(&mut app, 28);
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        app.dibujar(&s, 0);
        guardar("0f_trabajo.png", &s);
        // Redondeo: se ve antes del Enter (borde de atrás y esquina del rebaje).
        app.ejecutar(id::REDONDEO);
        for (x, y, z) in [(54, 76, 22), (24, 76, 18)] {
            app.dibujar(&s, 0);
            let q = app.diseno.punto_3d(x, y, z);
            apretar(&mut app, q);
        }
        numero(&mut app, "4");
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        app.dibujar(&s, 0);
        guardar("0f_redondeo_previa.png", &s);
        tecla(&mut app, 1); // Esc: no queda
        app.dibujar(&s, 0);
        // Editar: solo ese sketch.
        app.diseno.editar_sketch(h1);
        app.cinta.pestana = cinta::PESTANA_SKETCH;
        app.dibujar(&s, 0);
        guardar("0g_editar_sketch.png", &s);
        // Restricciones: con lo elegido, en el botón derecho.
        let linea = app.diseno.croquis.vivos_entidades().find(|&e| app.diseno.croquis.extremos(e).is_some()).unwrap();
        app.diseno.elegir_varios(&[Sel::Entidad(linea)]);
        let p = mm(&app, 80, 8);
        app.evento(&Evento::MouseMove(p));
        app.evento(&Evento::MouseAuxClick(p));
        app.dibujar(&s, 0);
        guardar("0h_derecho.png", &s);
        tecla(&mut app, 1);
        // Etapa 2: las mismas restricciones en su panel, acoplado bajo la cinta.
        use cam::paneles::IdPanel;
        app.diseno.elegir_varios(&[Sel::Entidad(linea)]);
        app.dibujar(&s, 0);
        if let Some(b) = app.paneles.centro_boton(IdPanel::Restricciones, "Vertical") {
            app.evento(&Evento::MouseMove(b));
        }
        app.dibujar(&s, 0);
        guardar("0i_panel_restricciones.png", &s);
        // Arrastrado de la agarradera: flota sobre el dibujo.
        let agarre = app.paneles.centro_agarre(IdPanel::Restricciones);
        app.evento(&Evento::MouseMove(agarre));
        app.evento(&Evento::MouseClick(agarre));
        app.evento(&Evento::MouseMove(Point2D::new(820, 520)));
        app.evento(&Evento::MouseSuelto(Point2D::new(820, 520)));
        app.diseno.elegir_varios(&[Sel::Entidad(linea)]);
        app.dibujar(&s, 0);
        guardar("0j_panel_flotante.png", &s);
        // De vuelta a la franja (para las capturas que siguen).
        let agarre = app.paneles.centro_agarre(IdPanel::Restricciones);
        app.evento(&Evento::MouseMove(agarre));
        app.evento(&Evento::MouseClick(agarre));
        app.evento(&Evento::MouseMove(Point2D::new(300, 175)));
        app.evento(&Evento::MouseSuelto(Point2D::new(300, 175)));
        app.diseno.elegir_varios(&[]);
        // Lo que sigue son archivos anteriores, sin material.
        app.diseno.terminar();
        app.diseno.limpiar();
        app.fijar_modo(cam::Modo::Diseno);
        app.cinta.pestana = cinta::PESTANA_MATERIAL;
        app.evento(&Evento::MouseMove(Point2D::new(600, 400)));
    }
    tecla(&mut app, 19); // R
    clic(&mut app, 0, 0);
    let p = mm(&app, 40, 40);
    app.evento(&Evento::MouseMove(p));
    for k in [2, 5, 11, 57, 8, 11] {
        tecla(&mut app, k); // "140 70"
    }
    tecla(&mut app, 28);
    // Empalme R10 en las dos esquinas de la derecha.
    tecla(&mut app, 1);
    tecla(&mut app, 1);
    {
        use cam::diseno::Sel;
        let c = &app.diseno.croquis;
        let derecha: Vec<Sel> = c
            .vivos_entidades()
            .filter_map(|e| c.extremos(e))
            .map(|(p, _)| p)
            .filter(|&p| c.p(p).x > motor::q64::Q64::de_entero(100))
            .map(Sel::Punto)
            .collect();
        app.diseno.elegir_varios(&derecha);
        app.diseno.empalmar(motor::q64::Q64::de_entero(10));
    }
    // Chaflán de 8 en la esquina de arriba a la izquierda.
    {
        use cam::diseno::Sel;
        let c = &app.diseno.croquis;
        let arriba_izq: Vec<Sel> = c
            .vivos_entidades()
            .filter_map(|e| c.extremos(e))
            .flat_map(|(p, q)| [p, q])
            .filter(|&p| c.p(p) == Punto2::de_enteros(0, 70))
            .take(1)
            .map(Sel::Punto)
            .collect();
        app.diseno.elegir_varios(&arriba_izq);
        app.diseno.chaflan(motor::q64::Q64::de_entero(8));
    }
    tecla(&mut app, 46); // C
    clic(&mut app, 25, 35);
    let p = mm(&app, 30, 35);
    app.evento(&Evento::MouseMove(p));
    tecla(&mut app, 9); // "8"
    tecla(&mut app, 28);
    clic(&mut app, 115, 35);
    clic(&mut app, 119, 35);
    // Texto "PIEZA 01" de 8 mm (capa GRABADO).
    tecla(&mut app, 16); // Q
    clic(&mut app, 45, 50);
    app.evento(&Evento::TeclaPresionada(42)); // Mayús
    for k in [25, 23, 18, 44, 30] {
        tecla(&mut app, k); // PIEZA
    }
    app.evento(&Evento::TeclaLiberada(42));
    for k in [57, 11, 2] {
        tecla(&mut app, k); // " 01"
    }
    tecla(&mut app, 15); // Tab → altura
    for _ in 0..4 {
        tecla(&mut app, 14);
    }
    tecla(&mut app, 9); // 8
    tecla(&mut app, 28);
    tecla(&mut app, 38); // L: línea a medio dibujar
    clic(&mut app, 50, 15);
    clic(&mut app, 90, 15);
    let p = mm(&app, 96, 52);
    app.evento(&Evento::MouseMove(p));
    app.diseno.encuadrar();
    let p = mm(&app, 96, 52);
    app.evento(&Evento::MouseMove(p));
    app.dibujar(&s, 0);
    guardar("1b_diseno.png", &s);
    tecla(&mut app, 1);
    tecla(&mut app, 1);
    // 1c. La placa extruida 18 mm con los dos agujeros pasantes, en 3D.
    {
        use cam::diseno::Sel;
        use croquis::extrusion::{Direccion, TipoExtrusion};
        use motor::q64::Q64;
        let c = &app.diseno.croquis;
        let base = c.vivos_entidades().find(|&e| c.extremos(e).is_some_and(|(x, y)| c.p(x).y == Q64::CERO && c.p(y).y == Q64::CERO)).unwrap();
        let circulos: Vec<Sel> = c.vivos_entidades().filter(|&e| matches!(c.forma(e), croquis::Forma::Circulo { .. })).map(Sel::Entidad).collect();
        app.diseno.elegir_varios(&[Sel::Entidad(base)]);
        app.diseno.extruir(TipoExtrusion::Saliente, Direccion::Positiva, Q64::de_entero(18));
        app.diseno.elegir_varios(&circulos);
        app.diseno.extruir(TipoExtrusion::Corte, Direccion::Positiva, Q64::de_entero(18));
        app.evento(&Evento::MouseMove(Point2D::new(900, 600)));
        app.dibujar(&s, 0);
        for (nombre, f) in [("Superior", (|c: &mut componentes::vista::Camara| c.superior()) as fn(&mut componentes::vista::Camara)), ("Isométrica", |c| c.isometrica())] {
            let t0 = std::time::Instant::now();
            app.diseno.ver_3d(nombre, f);
            app.dibujar(&s, 0);
            println!("trazado sólido ({nombre}): {:?}", t0.elapsed());
        }
        let t0 = std::time::Instant::now();
        app.dibujar(&s, 0);
        println!("redibujo con la imagen guardada: {:?}", t0.elapsed());
        guardar("1c_pieza_3d.png", &s);
        app.ejecutar(cam::id::ESTILO_TRANSPARENTE);
        app.dibujar(&s, 0);
        guardar("1c_transparente.png", &s);
        app.ejecutar(cam::id::ESTILO_ALAMBRE);
        app.dibujar(&s, 0);
        guardar("1c_alambre.png", &s);
        app.ejecutar(cam::id::ESTILO_SOLIDO);
        // Elegir en 3D: la cara de arriba elegida y una arista bajo el puntero.
        app.dibujar(&s, 0);
        let centro = app.diseno.punto_en_pantalla_3d(Punto2::de_enteros(60, 30));
        app.evento(&Evento::MouseMove(centro));
        app.evento(&Evento::MouseClick(centro));
        app.evento(&Evento::MouseSuelto(centro));
        let arista = app.diseno.punto_en_pantalla_3d(Punto2::de_enteros(60, 0));
        app.evento(&Evento::MouseMove(Point2D::new(arista.x, arista.y - 2)));
        app.dibujar(&s, 0);
        guardar("1c_elegir_3d.png", &s);
        app.evento(&Evento::TeclaPresionada(1));
        app.evento(&Evento::TeclaLiberada(1));
        // 1c'. Evaluar → Propiedades físicas (acero).
        app.diseno.densidad = Q64::leer(b"0.0079").unwrap();
        app.cinta.pestana = 2;
        app.ejecutar(cam::id::PROPIEDADES_FISICAS);
        app.dibujar(&s, 0);
        guardar("1c_propiedades_fisicas.png", &s);
        app.evento(&Evento::TeclaPresionada(1)); // Esc
        app.evento(&Evento::TeclaLiberada(1));
        app.cinta.pestana = 0;
        app.diseno.fijar_3d(false);
        // 1c''. Botón derecho sobre el lado de abajo de la placa.
        let lado = app.diseno.punto_en_pantalla(Punto2::de_enteros(70, 0));
        app.evento(&Evento::MouseMove(lado));
        app.evento(&Evento::MouseAuxClick(lado));
        let p = app.contextual.centro_de("Extruir saliente").unwrap_or(lado);
        app.evento(&Evento::MouseMove(p));
        app.dibujar(&s, 0);
        guardar("1c_boton_derecho.png", &s);
        app.evento(&Evento::TeclaPresionada(1));
        app.evento(&Evento::TeclaLiberada(1));
        app.evento(&Evento::TeclaPresionada(1));
        app.evento(&Evento::TeclaLiberada(1));
        // 1d. Desde el plano frontal: un agujero Ø8 que atraviesa la placa de frente.
        use cam::diseno::Plano;
        app.diseno.fijar_plano(Plano::Frontal);
        app.evento(&Evento::MouseMove(Point2D::new(900, 600)));
        app.dibujar(&s, 0);
        guardar("1d_plano_frontal.png", &s);
        let c = &mut app.diseno.croquis;
        let centro = c.agregar_punto(Punto2::de_enteros(100, 9)).unwrap();
        let k = c.agregar_circulo(centro, Q64::de_entero(4), 0).unwrap();
        app.diseno.elegir_varios(&[Sel::Entidad(k)]);
        app.diseno.extruir(TipoExtrusion::Corte, Direccion::Negativa, Q64::de_entero(70));
        app.diseno.fijar_3d(false);
        app.diseno.fijar_3d(true);
        app.evento(&Evento::MouseMove(Point2D::new(900, 600)));
        app.dibujar(&s, 0);
        guardar("1d_planos_3d.png", &s);
        // 1e. Croquis sobre la cara de arriba: un saliente Ø30 de 12 mm.
        app.ejecutar(cam::id::SUPERIOR);
        app.dibujar(&s, 0);
        let cara = app.diseno.punto_en_pantalla_3d(Punto2::de_enteros(70, 35));
        app.evento(&Evento::MouseMove(cara));
        app.evento(&Evento::MouseClick(cara));
        app.evento(&Evento::MouseSuelto(cara));
        app.ejecutar(cam::id::CROQUIS_EN_CARA);
        app.diseno.herramienta = cam::diseno::Herramienta::Circulo;
        clic(&mut app, 70, 35);
        let p = mm(&app, 80, 35);
        app.evento(&Evento::MouseMove(p));
        for k in [4, 11] {
            tecla(&mut app, k); // "30"
        }
        tecla(&mut app, 28);
        app.evento(&Evento::MouseMove(Point2D::new(700, 650)));
        app.dibujar(&s, 0);
        guardar("1e_croquis_en_cara.png", &s);
        tecla(&mut app, 1);
        tecla(&mut app, 1);
        let c = &app.diseno.croquis;
        let circ = c.vivos_entidades().last().unwrap();
        app.diseno.elegir_varios(&[cam::diseno::Sel::Entidad(circ)]);
        app.diseno.extruir(TipoExtrusion::Saliente, Direccion::Positiva, Q64::de_entero(12));
        app.diseno.ver_3d("Isométrica", |c| c.isometrica());
        app.evento(&Evento::MouseMove(Point2D::new(900, 650)));
        app.dibujar(&s, 0);
        guardar("1e_saliente_en_cara.png", &s);
        // 1e'. Redondeo R3 en dos bordes de arriba y chaflán en el borde de un agujero.
        app.diseno.ver_3d("Isométrica", |c| c.isometrica());
        app.dibujar(&s, 0);
        let mayus = |app: &mut App, si: bool| app.evento(&if si { Evento::TeclaPresionada(42) } else { Evento::TeclaLiberada(42) });
        let clic_en = |app: &mut App, p: Point2D| {
            app.evento(&Evento::MouseMove(p));
            app.evento(&Evento::MouseClick(p));
            app.evento(&Evento::MouseSuelto(p));
        };
        let q = app.diseno.punto_3d(60, 0, 18);
        clic_en(&mut app, q);
        mayus(&mut app, true);
        let q = app.diseno.punto_3d(140, 30, 18);
        clic_en(&mut app, q);
        mayus(&mut app, false);
        app.ejecutar(cam::id::REDONDEO);
        for _ in 0..12 {
            tecla(&mut app, 14);
        }
        tecla(&mut app, 4); // 3
        tecla(&mut app, 28);
        app.dibujar(&s, 0);
        // Borde del agujero de la derecha (Ø8 en (115, 35)): punto del borde que da al frente.
        let q = app.diseno.punto_3d(115, 31, 18);
        clic_en(&mut app, q);
        app.ejecutar(cam::id::CHAFLAN_3D);
        for _ in 0..12 {
            tecla(&mut app, 14);
        }
        tecla(&mut app, 3); // 2
        tecla(&mut app, 28);
        app.diseno.ver_3d("Isométrica", |c| c.isometrica());
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        let t0 = std::time::Instant::now();
        app.dibujar(&s, 0);
        println!("trazado con redondeos: {:?} — {}", t0.elapsed(), app.diseno.aviso());
        guardar("1e_redondeos.png", &s);
        // 1g. Mecanizado de esa pieza (cada cara desde su croquis): simulación a mitad de camino.
        app.ejecutar(cam::id::MECANIZAR);
        let t0 = std::time::Instant::now();
        let ok = app.generar_programa();
        println!("G-code: {} en {:?} — {:?}", ok, t0.elapsed(), app.texto_modal());
        tecla(&mut app, 28); // cierra el mensaje
        app.fijar_modo(cam::Modo::Programa);
        let total = app.vista.duracion_ms();
        app.reproduccion.fijar_tiempo(total * 55 / 100);
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        app.dibujar(&s, 0);
        guardar("1g_mecanizado_3d.png", &s);
        // Verificar: el programa entero sobre el material, contra la pieza.
        let t0 = std::time::Instant::now();
        app.ejecutar(cam::id::VERIFICAR);
        println!("verificar: {:?} — {:?}", t0.elapsed(), app.sim.choques());
        let t0 = std::time::Instant::now();
        app.dibujar(&s, 0);
        println!("dibujo del material: {:?}", t0.elapsed());
        guardar("1g_verificado.png", &s);
        // 1h. La misma pieza dada vuelta: la cara de adelante arriba (el agujero frontal).
        app.reproduccion.fijar_tiempo(0);
        app.proceso.setup.cara = cam_biblioteca::proceso::CaraMecanizado::Frente;
        let ok = app.generar_programa();
        println!("G-code cara frente: {} — {:?}", ok, app.texto_modal());
        tecla(&mut app, 28);
        app.fijar_modo(cam::Modo::Programa);
        let total = app.vista.duracion_ms();
        app.reproduccion.fijar_tiempo(total * 70 / 100);
        app.dibujar(&s, 0);
        guardar("1h_cara_frente.png", &s);
        app.proceso.setup.cara = cam_biblioteca::proceso::CaraMecanizado::Arriba;
        app.reproduccion.fijar_tiempo(0);
        app.fijar_modo(cam::Modo::Diseno);
        // 1f. Cuerpos: un cilindro aparte que se resta y la pieza dividida en dos.
        app.diseno.fijar_3d(false);
        app.diseno.fijar_plano(Plano::Superior);
        app.diseno.herramienta = cam::diseno::Herramienta::Circulo;
        clic(&mut app, 110, 35);
        let p = mm(&app, 120, 35);
        app.evento(&Evento::MouseMove(p));
        for k in [3, 5] {
            tecla(&mut app, k); // "24"
        }
        tecla(&mut app, 28);
        tecla(&mut app, 1);
        tecla(&mut app, 1);
        let c = &app.diseno.croquis;
        let circ = c.vivos_entidades().last().unwrap();
        app.diseno.elegir_varios(&[cam::diseno::Sel::Entidad(circ)]);
        tecla(&mut app, 48); // B
        if let Some(f) = app.diseno.centro_fusionar_publico() {
            app.evento(&Evento::MouseMove(f));
            app.evento(&Evento::MouseClick(f));
            app.evento(&Evento::MouseSuelto(f));
        }
        app.dibujar(&s, 0);
        guardar("1f_saliente_fusionar.png", &s);
        tecla(&mut app, 28);
        app.diseno.elegir_cuerpos(0b11);
        app.ejecutar(cam::id::COMBINAR);
        app.diseno.fijar_tipo_combinar(cam::diseno::TipoCombinar::Restar);
        app.dibujar(&s, 0);
        guardar("1f_combinar.png", &s);
        tecla(&mut app, 28);
        app.ejecutar(cam::id::DIVIDIR);
        tecla(&mut app, 28);
        app.diseno.elegir_cuerpos(0b10);
        app.diseno.ver_3d("Isométrica", |c| c.isometrica());
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        app.dibujar(&s, 0);
        guardar("1f_cuerpos.png", &s);
        app.diseno.elegir_cuerpos(0);
        app.diseno.fijar_3d(false);
        app.diseno.fijar_plano(Plano::Superior);
    }

    // 1i. Ensamblaje: dos copias de la pieza, una girada y apoyada al lado.
    {
        let ruta = format!("{dir}/pieza-ejemplo.croquis");
        let mut texto = Vec::new();
        app.diseno.escribir(|b| texto.extend_from_slice(b));
        std::fs::write(&ruta, texto).unwrap();
        app.insertar_componente(ruta.as_bytes());
        app.insertar_componente(ruta.as_bytes());
        use motor::q64::Q64;
        app.ensamble.colocar(1, [Q64::de_entero(160), Q64::de_entero(0), Q64::de_entero(70)], [Q64::de_entero(90), Q64::CERO, Q64::CERO]);
        app.ejecutar(cam::id::ISOMETRICA);
        app.evento(&Evento::MouseMove(Point2D::new(1300, 700)));
        app.dibujar(&s, 0);
        app.dibujar(&s, 0);
        guardar("1i_ensamblaje.png", &s);
        // La pestaña de las relaciones: una distancia entre las caras de abajo.
        let abajo = |a: &cam::App, k| a.ensamble.cara_plana(k, [Q64::CERO, Q64::CERO, Q64::de_entero(-1)]);
        if let (Some(c0), Some(c1)) = (abajo(&app, 0), abajo(&app, 1)) {
            app.ensamble.agregar_relacion(cam::ensamble::TipoRelacion::Distancia, Q64::de_entero(40), c0, c1);
        }
        for e in [Evento::MouseMove(Point2D::new(150, 189)), Evento::MouseClick(Point2D::new(150, 189)), Evento::MouseSuelto(Point2D::new(150, 189))] {
            app.evento(&e);
        }
        app.dibujar(&s, 0);
        app.dibujar(&s, 0);
        guardar("1i_relaciones.png", &s);
        let _ = std::fs::remove_file(&ruta);
    }

    // 2. DXF importado: ventana de proceso con las operaciones propuestas.
    app.fijar_modo(cam::Modo::Programa);
    let ruta_dxf = std::env::temp_dir().join("cam-captura-pieza.dxf");
    let _ = std::fs::remove_file(std::env::temp_dir().join("cam-captura-pieza.proceso"));
    let _ = std::fs::remove_file(std::env::temp_dir().join("cam-captura-pieza.capas"));
    std::fs::write(&ruta_dxf, DXF).unwrap();
    app.importar_dxf(ruta_dxf.to_str().unwrap().as_bytes());
    app.evento(&Evento::MouseMove(Point2D::new(683, 600)));
    app.dibujar(&s, 0);
    guardar("2_proceso.png", &s);
    // El contorno exterior elegido: lleva puentes.
    for e in [Evento::MouseMove(Point2D::new(640, 222)), Evento::MouseClick(Point2D::new(640, 222)), Evento::MouseSuelto(Point2D::new(640, 222))] {
        app.evento(&e);
    }
    app.dibujar(&s, 0);
    guardar("2b_proceso_contorno.png", &s);

    // 3. Generado (F9) y simulación por la mitad, con el bloque de material.
    app.evento(&Evento::TeclaPresionada(67));
    app.evento(&Evento::TeclaLiberada(67));
    app.evento(&Evento::TeclaPresionada(28)); // cerrar el aviso
    app.evento(&Evento::TeclaLiberada(28));
    app.reproduccion.fijar_tiempo(app.reproduccion.total_ms() * 55 / 100);
    app.evento(&Evento::MouseMove(Point2D::new(900, 420)));
    app.dibujar(&s, 0);
    guardar("3_simulacion.png", &s);
    app.ejecutar(cam::id::VERIFICAR);
    app.dibujar(&s, 0);
    guardar("3b_verificado.png", &s);
    // El mismo programa con dos movimientos malos agregados: los choques en rojo.
    let malo = String::from_utf8(app.editor.texto().to_vec()).unwrap().replace("M30", "G0 X30 Y40\nG0 Z-3\nG0 X70 Y40\nG0 Z5\nM30");
    let _ = app.editor.cargar_desde(|b| {
        b[..malo.len()].copy_from_slice(malo.as_bytes());
        Ok::<usize, ()>(malo.len())
    });
    app.frame(&s, 0);
    app.ejecutar(cam::id::VERIFICAR);
    app.dibujar(&s, 0);
    guardar("3c_choques.png", &s);

    // 4. Diálogo de abrir, en tema claro.
    app.ejecutar(id::TEMA);
    app.ejecutar(id::ABRIR);
    app.evento(&Evento::TeclaPresionada(1)); // "¿descartar cambios?" → Cancelar
    app.editor.marcar_guardado();
    app.ejecutar(id::ABRIR);
    app.dibujar(&s, 0);
    guardar("4_dialogo_claro.png", &s);
    // 5. Biblioteca de herramientas (tema oscuro), con la broca elegida.
    app.evento(&Evento::TeclaPresionada(1));
    app.ejecutar(id::TEMA);
    app.ejecutar(id::HERRAMIENTAS);
    for _ in 0..3 {
        app.evento(&Evento::TeclaPresionada(108)); // flecha abajo en la lista
    }
    app.evento(&Evento::MouseMove(Point2D::new(700, 650)));
    app.dibujar(&s, 0);
    guardar("5_herramientas.png", &s);
    // 6. Las capas del proceso (generar desde los cubos), con la segunda capa elegida.
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra la biblioteca
    app.ejecutar(id::CAPAS);
    app.evento(&Evento::TeclaPresionada(108));
    app.dibujar(&s, 0);
    guardar("6_capas.png", &s);
    // 6b. La lista de las herramientas del taller, abierta (las opciones las da la ventana).
    app.evento(&Evento::MouseMove(Point2D::new(913, 545)));
    app.evento(&Evento::MouseClick(Point2D::new(913, 545)));
    app.evento(&Evento::MouseSuelto(Point2D::new(913, 545)));
    app.evento(&Evento::MouseMove(Point2D::new(800, 640)));
    app.dibujar(&s, 0);
    guardar("6b_capas_herramienta.png", &s);
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra la lista
    // 7. El cubo: la maya y su código W.
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra las capas
    app.ejecutar(id::CUBO);
    app.dibujar(&s, 0);
    guardar("7_cubo.png", &s);
    // 7b. La cara de arriba, agrandada (un clic sobre ella).
    app.evento(&Evento::MouseClick(Point2D::new(380, 235)));
    app.dibujar(&s, 0);
    guardar("7b_cubo_arriba.png", &s);
    // 8. Propiedades del grupo de máquina, en la pestaña Stock.
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra el cubo
    app.ejecutar(id::MAQUINA_1);
    app.abrir_propiedades_grupo(2);
    app.evento(&Evento::MouseMove(Point2D::new(700, 650)));
    app.dibujar(&s, 0);
    guardar("8_propiedades.png", &s);
    // 9. El torno: un medio perfil con su eje (chaflán, escalón, canto redondeado y garganta), la
    // máquina torno del taller y su programa.
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra las propiedades
    let ruta_torno = std::env::temp_dir().join("cam-captura-eje.dxf");
    {
        let linea = |a: (i32, i32), b: (i32, i32)| format!("  0\nLINE\n  8\nTORNO\n 10\n{}\n 20\n{}\n 11\n{}\n 21\n{}\n", a.0, a.1, b.0, b.1);
        let arco = |c: (i32, i32), r: i32, a0: i32, a1: i32| format!("  0\nARC\n  8\nTORNO\n 10\n{}\n 20\n{}\n 40\n{}\n 50\n{}\n 51\n{}\n", c.0, c.1, r, a0, a1);
        let mut d = String::from("  0\nSECTION\n  2\nENTITIES\n");
        for (a, b) in [((0, 0), (120, 0)), ((120, 0), (120, 10)), ((120, 10), (118, 12)), ((118, 12), (90, 12)), ((90, 12), (90, 20)), ((90, 20), (70, 20)), ((60, 20), (30, 20)), ((30, 20), (30, 25)), ((30, 25), (10, 25)), ((10, 25), (10, 0))] {
            d += &linea(a, b);
        }
        d += &arco((65, 20), 5, 180, 360);
        let _ = std::fs::write(&ruta_torno, d + "  0\nENDSEC\n  0\nEOF\n");
    }
    app.importar_dxf(ruta_torno.to_str().unwrap().as_bytes());
    app.evento(&Evento::TeclaPresionada(1));
    app.cargar_maquinas(Some(b"[Torno]\nclase = torno\n[Router]\nclase = router\n"));
    app.elegir_maquina_del_taller(0);
    app.dibujar(&s, 0);
    guardar("9_torno.png", &s);
    app.evento(&Evento::TeclaPresionada(1)); // Esc: cierra el mensaje
    app.dibujar(&s, 0);
    guardar("9b_torno_programa.png", &s);
    let _ = std::fs::remove_file(&ruta_torno);
    let _ = std::fs::remove_file(&ruta_dxf);
    let _ = std::fs::remove_file(std::env::temp_dir().join("cam-captura-pieza.proceso"));
    let _ = std::fs::remove_file(std::env::temp_dir().join("cam-captura-pieza.capas"));
}
