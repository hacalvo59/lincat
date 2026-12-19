//! Pantalla genérica armada con el árbol retenido, dibujada en memoria.
//! Mide tiempos de disposición y dibujo para ver el jitter.
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_render::Surface;
use rustgraph_ui::*;
use std::io::Write;
use std::time::Instant;

const W: u32 = 1000;
const H: u32 = 640;

fn construir() -> Arbol<256> {
    let mut ui: Arbol<256> = Arbol::nuevo();
    ui.fijar_area(Rect::new(0, 0, W, H));

    // Encabezado: título, espacio elástico y acciones.
    let cab = ui.fila(RAIZ);
    ui.con(cab).ancho(Medida::Llenar(1));
    ui.titulo(cab, "Panel de control");
    ui.espaciador(cab);
    ui.boton_icono(cab, Icono::Buscar);
    ui.boton_icono(cab, Icono::Menu);
    let guardar = ui.boton(cab, "Guardar");
    ui.con(guardar).variante(Variante::Sugerido);

    // Cuerpo: dos columnas.
    let cuerpo = ui.fila(RAIZ);
    ui.con(cuerpo).llenar().alinear(Alinear::Estirar).espacio(16);

    let izq = ui.columna(cuerpo);
    ui.con(izq).ancho(Medida::Fija(320)).espacio(12);
    let t1 = ui.tarjeta(izq);
    ui.etiqueta(t1, "Opciones");
    let e = ui.etiqueta(t1, "Se aplican al instante");
    ui.con(e).tenue();
    ui.separador(t1);
    let i1 = ui.interruptor(t1, "Modo oscuro", false);
    ui.con(i1).ancho(Medida::Llenar(1));
    let i2 = ui.interruptor(t1, "Sonidos", true);
    ui.con(i2).ancho(Medida::Llenar(1));
    ui.casilla(t1, "Mostrar grilla", true);
    ui.casilla(t1, "Ajustar a la grilla", false);

    let t2 = ui.tarjeta(izq);
    let fila_vel = ui.fila(t2);
    ui.etiqueta(fila_vel, "Velocidad");
    ui.espaciador(fila_vel);
    let v = ui.etiqueta(fila_vel, "60 %");
    ui.con(v).tenue();
    ui.con(fila_vel).ancho(Medida::Llenar(1));
    let d = ui.deslizador(t2, 0, 100, 60);
    ui.con(d).ancho(Medida::Llenar(1));
    ui.etiqueta(t2, "Progreso de la tarea");
    let p = ui.progreso(t2, 100, 35);
    ui.con(p).ancho(Medida::Llenar(1));

    let der = ui.columna(cuerpo);
    ui.con(der).llenar().alinear(Alinear::Estirar).espacio(12);
    let barra = ui.fila(der);
    ui.boton_icono(barra, Icono::Atras);
    ui.boton_icono(barra, Icono::Adelante);
    ui.separador(barra);
    let b = ui.boton(barra, "Abrir");
    ui.con(b).icono(Icono::Carpeta);
    ui.boton(barra, "Exportar");
    ui.espaciador(barra);
    let borrar = ui.boton(barra, "Borrar");
    ui.con(borrar).variante(Variante::Destructivo);
    ui.lienzo(der);
    let g = ui.grilla(der, 4);
    ui.con(g).alinear(Alinear::Estirar);
    for t in ["Uno", "Dos", "Tres", "Cuatro", "Cinco", "Seis", "Siete", "Ocho"] {
        ui.boton(g, t);
    }
    ui
}

fn main() {
    let ruta = std::env::args().nth(1).unwrap_or_else(|| "arbol.ppm".into());
    let mut buf = vec![0u32; (W * 2 * H) as usize];
    let s = unsafe { Surface::new(buf.as_mut_ptr(), W * 2, H, W * 2, 16, 8, 0) };

    for (k, tema) in [Theme::plano_claro(), Theme::plano_oscuro()].iter().enumerate() {
        let sub = s.sub(Rect::new((k as u32 * W) as i32, 0, W, H)).unwrap();
        let mut ui = construir();
        sub.clear(tema.paleta.fondo);
        // Simular hover sobre "Guardar" y foco en el deslizador.
        ui.disponer();
        ui.procesar(&Evento::TeclaPresionada(tecla::TAB));
        ui.dibujar(&sub, tema, 0);
        if k == 0 {
            // Medir: 300 frames con un evento distinto cada vez (hover moviéndose).
            let mut disp = Vec::new();
            let mut dib = Vec::new();
            for f in 0..300 {
                assert!(ui.fijar_texto(1, if f % 2 == 0 { "Panel de control" } else { "Panel de control " }));
                let t0 = Instant::now();
                ui.disponer();
                let t1 = Instant::now();
                ui.procesar(&Evento::MouseMove(Point2D::new((f * 3 % W as i32) as i32, 300)));
                sub.clear(tema.paleta.fondo);
                ui.dibujar(&sub, tema, 0);
                let t2 = Instant::now();
                disp.push((t1 - t0).as_secs_f64() * 1e6);
                dib.push((t2 - t1).as_secs_f64() * 1e6);
            }
            let st = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); (v[0], v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]) };
            let (a, b, c, d) = st(&mut disp);
            eprintln!("nodos: {}", ui.len());
            eprintln!("disponer  µs  min {a:.1}  mediana {b:.1}  p99 {c:.1}  max {d:.1}");
            let (a, b, c, d) = st(&mut dib);
            eprintln!("dibujar   µs  min {a:.0}  mediana {b:.0}  p99 {c:.0}  max {d:.0}");
            // Dejar el cuadro final limpio para la captura.
            let mut ui2 = construir();
            sub.clear(tema.paleta.fondo);
            ui2.disponer();
            ui2.procesar(&Evento::TeclaPresionada(tecla::TAB));
            ui2.dibujar(&sub, tema, 0);
        }
    }
    let mut f = std::fs::File::create(&ruta).unwrap();
    write!(f, "P6\n{} {}\n255\n", W * 2, H).unwrap();
    let mut out = Vec::with_capacity(buf.len() * 3);
    for p in &buf { out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]); }
    f.write_all(&out).unwrap();
}
