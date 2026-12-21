//! Pruebas del demo sin hardware: la `App` real recibe eventos sintéticos y
//! dibuja en dos buffers que se alternan como en el page flip de DRM. Cada
//! frame repintado por zonas tiene que ser idéntico, píxel a píxel, a dibujar
//! la escena entera desde cero. Si algo cambia sin marcar su daño, queda un
//! resto viejo en pantalla y la prueba lo detecta.

extern crate std;

use super::*;
use std::vec;
use std::vec::Vec;

const W: u32 = 800;
const H: u32 = 560;

fn surf(b: &mut [u32]) -> Surface {
    assert_eq!(b.len(), (W * H) as usize);
    // SAFETY: el buffer tiene W×H u32 y vive mientras se use la vista.
    unsafe { Surface::new(b.as_mut_ptr(), W, H, W, 16, 8, 0) }
}

/// App con su memoria de capas (de `Vec`, solo en pruebas).
fn app_nueva() -> App {
    let (pv, pb, pc) = Memoria::tamanos(W, H);
    App::nuevo(W, H, Memoria { ventana: Vec::leak(vec![0u32; pv]), bloques: Vec::leak(vec![0u32; pb]), contenido: Vec::leak(vec![0u32; pc]), tensores: Vec::leak(vec![TensorWidget::nuevo(); TENSORES]) }).unwrap()
}

/// Generador xorshift: reproducible, sin dependencias.
struct Azar(u64);
impl Azar {
    fn sig(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn hasta(&mut self, n: u32) -> i32 {
        (self.sig() % n as u64) as i32
    }
}

/// Pantalla simulada: dos buffers y el page flip.
struct Pantalla {
    bufs: [Vec<u32>; 2],
    trasero: usize,
    frames: u32,
}

impl Pantalla {
    fn nueva() -> Self {
        // Basura distinta en cada buffer, como al arrancar.
        Self { bufs: [vec![0x00FF00FF; (W * H) as usize], vec![0x0000FFFF; (W * H) as usize]], trasero: 0, frames: 0 }
    }

    /// Un frame de la App; si dibujó, verifica contra la referencia y hace flip.
    fn frame(&mut self, app: &mut App, contexto: &str) {
        if !app.frame(&surf(&mut self.bufs[self.trasero])) {
            return;
        }
        let mut referencia = vec![0u32; (W * H) as usize];
        app.escena(&surf(&mut referencia));
        let b = &self.bufs[self.trasero];
        if *b != referencia {
            let i = b.iter().zip(&referencia).position(|(a, r)| a != r).unwrap();
            let n = b.iter().zip(&referencia).filter(|(a, r)| a != r).count();
            panic!(
                "frame {}: {} píxeles difieren de redibujar todo; el primero en ({}, {}) [{}]",
                self.frames, n, i as u32 % W, i as u32 / W, contexto
            );
        }
        self.trasero = 1 - self.trasero;
        self.frames += 1;
        app.tras_present();
    }
}

/// Rect actual de una ventana del escritorio (para apuntar los clics).
fn rect_de(app: &App, id: u8) -> Option<Rect> {
    app.escritorio.buscar(id).filter(|o| o.es_visible()).map(|o| o.rect_marco())
}

/// El centro del botón `bi` del showroom (Tema, Malla, Salir).
fn centro_boton(app: &App, bi: usize) -> Point2D {
    let [x, y, w, h] = app.d.lugar(fila::TEMA + bi as u8).unwrap();
    Rect::new(x as i32, y as i32, w as u32, h as u32).centro()
}

/// Un evento aleatorio, sesgado hacia lo interesante (ventanas, botones, vista).
fn evento_azar(az: &mut Azar, app: &App) -> Evento {
    let punto_azar = |az: &mut Azar| Point2D::new(az.hasta(W), az.hasta(H));
    match az.hasta(100) {
        0..=29 => {
            // Mover: a veces lejos, casi siempre poco (arrastres).
            let p = if az.hasta(4) == 0 {
                punto_azar(az)
            } else {
                Point2D::new(app.mx + az.hasta(81) - 40, app.my + az.hasta(81) - 40)
            };
            Evento::MouseMove(p)
        }
        30..=41 => {
            // Clic sobre una ventana: cabecera, botones de la cabecera o cuerpo.
            let id = [10u8, 11, 12][az.hasta(3) as usize];
            match rect_de(app, id) {
                Some(r) => {
                    let o = app.escritorio.buscar(id).unwrap();
                    let (bmin, bcer) = o.rects_controles();
                    let p = match az.hasta(10) {
                        0 => bcer.centro(),
                        1 => bmin.centro(),
                        _ => Point2D::new(r.x + az.hasta(r.w.max(1)), r.y + az.hasta(r.h.max(1))),
                    };
                    Evento::MouseClick(p)
                }
                None => Evento::MouseClick(punto_azar(az)),
            }
        }
        42..=47 => {
            // Clic en un botón del showroom (nunca "Salir": terminaría la prueba).
            Evento::MouseClick(centro_boton(app, az.hasta(2) as usize))
        }
        48..=55 => {
            let v = app.vista;
            Evento::MouseClick(Point2D::new(v.x + az.hasta(v.w), v.y + az.hasta(v.h)))
        }
        56..=59 => Evento::MouseClick(punto_azar(az)),
        60..=71 => Evento::MouseSuelto(Point2D::new(app.mx, app.my)),
        72..=75 => Evento::Rueda(if az.hasta(2) == 0 { 1 } else { -1 }),
        _ => {
            use tecla::*;
            const TECLAS: [u16; 24] = [
                KEY_TAB, KEY_SPACE, KEY_ENTER, KEY_A, KEY_D, KEY_W, KEY_S, KEY_C, KEY_X, KEY_M,
                KEY_R, KEY_R, KEY_T, KEY_Q, KEY_KP4, KEY_KP6, KEY_KP8, KEY_KP2, KEY_KPPLUS,
                KEY_KPMINUS, KEY_EQUAL, KEY_MINUS, KEY_LEFT, KEY_UP,
            ];
            Evento::TeclaPresionada(TECLAS[az.hasta(TECLAS.len() as u32) as usize] as u32)
        }
    }
}

/// Corre `pasos` frames con eventos al azar desde la semilla dada.
fn simular(semilla: u64, pasos: u32) -> u32 {
    let mut app = app_nueva();
    let mut pant = Pantalla::nueva();
    let mut az = Azar(semilla);
    let mut ultimo = std::string::String::new();
    pant.frame(&mut app, "inicio");
    for paso in 0..pasos {
        let n = 1 + az.hasta(3);
        for _ in 0..n {
            let ev = evento_azar(&mut az, &app);
            ultimo = std::format!("semilla {semilla}, paso {paso}, último evento {ev:?}");
            app.evento(&ev);
        }
        pant.frame(&mut app, &ultimo);
        // Tab + Espacio (o un clic al azar) pueden activar "Salir": es correcto;
        // se anota y la simulación sigue para no cortar la cobertura.
        if app.quiere_salir() {
            app.saliendo = false;
            pant.frame(&mut app, &ultimo);
        }
        // Cada tanto, un frame sin eventos (el descanso no debe romper nada).
        if az.hasta(8) == 0 {
            pant.frame(&mut app, &ultimo);
        }
    }
    pant.frames
}

/// Corre en un hilo con pila grande: la App es grande (el bus, el registro de objetos).
fn con_pila_grande(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(64 << 20).spawn(f).unwrap().join().unwrap();
}

#[test]
fn repintado_parcial_identico_a_redibujar_todo() {
    con_pila_grande(|| {
        let mut frames = 0;
        for semilla in [0x9E37_79B9_7F4A_7C15, 0xDEAD_BEEF_1234_5678, 42, 7_777_777] {
            frames += simular(semilla, 250);
        }
        assert!(frames > 500, "solo se dibujaron {frames} frames: el generador no ejercita casi nada");
    });
}

#[test]
fn sin_eventos_no_se_dibuja_nada() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        let mut pant = Pantalla::nueva();
        // El primer frame pinta todo. El otro buffer (basura) no se toca hasta
        // que haya un cambio: entonces se repinta con el daño acumulado.
        pant.frame(&mut app, "1");
        let antes = pant.frames;
        assert_eq!(antes, 1);
        for _ in 0..10 {
            pant.frame(&mut app, "quieto");
        }
        assert_eq!(pant.frames, antes, "sin cambios no debe haber present");
        assert_eq!(app.skips, 10);
    });
}

#[test]
fn escenario_guiado() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        let mut pant = Pantalla::nueva();
        pant.frame(&mut app, "inicio");
        let paso = |app: &mut App, pant: &mut Pantalla, ev: Evento, que: &str| {
            app.evento(&ev);
            pant.frame(app, que);
        };
        // Arrastrar la ventana A por la cabecera.
        let r = rect_de(&app, 10).unwrap();
        let agarre = Point2D::new(r.x + 20, r.y + 10);
        paso(&mut app, &mut pant, Evento::MouseMove(agarre), "ir a A");
        paso(&mut app, &mut pant, Evento::MouseClick(agarre), "agarrar A");
        for i in 1..=10 {
            paso(&mut app, &mut pant, Evento::MouseMove(Point2D::new(agarre.x + 13 * i, agarre.y + 7 * i)), "arrastrar A");
        }
        paso(&mut app, &mut pant, Evento::MouseSuelto(agarre), "soltar A");
        assert_eq!(rect_de(&app, 10).unwrap(), Rect::new(r.x + 130, r.y + 70, r.w, r.h));
        // Rotar, escalar, pintar, minimizar y restaurar la activa.
        for k in [tecla::KEY_R, tecla::KEY_R, tecla::KEY_KPPLUS, tecla::KEY_T, tecla::KEY_M, tecla::KEY_M, tecla::KEY_KPMINUS] {
            paso(&mut app, &mut pant, Evento::TeclaPresionada(k as u32), "tecla");
        }
        // Tab no pinta la ventana (antes 0x0F = Tab estaba mapeado a "verde").
        let antes = app.escritorio.capa(10, 1).unwrap().to_vec();
        paso(&mut app, &mut pant, Evento::TeclaPresionada(tecla::KEY_TAB as u32), "tab");
        assert_eq!(app.escritorio.capa(10, 1).unwrap(), &antes[..]);
        // Cambiar el tema con el botón (dibuja todo de nuevo).
        let b = centro_boton(&app, 0);
        paso(&mut app, &mut pant, Evento::MouseMove(b), "ir a Tema");
        paso(&mut app, &mut pant, Evento::MouseClick(b), "clic Tema");
        paso(&mut app, &mut pant, Evento::MouseSuelto(b), "soltar Tema");
        assert!(app.usar_claro, "el botón Tema debe cambiar el tema");
        // Boceto: tres clics cortos en la vista.
        let v = app.vista;
        for (dx, dy) in [(40, 40), (120, 60), (90, 150)] {
            let p = Point2D::new(v.x + dx, v.y + dy);
            paso(&mut app, &mut pant, Evento::MouseMove(p), "ir a punto");
            paso(&mut app, &mut pant, Evento::MouseClick(p), "clic punto");
            paso(&mut app, &mut pant, Evento::MouseSuelto(p), "soltar punto");
        }
        assert_eq!(app.n_pts, 3);
        // Cerrar B con el botón de su cabecera.
        let (_, bcer) = app.escritorio.buscar(11).unwrap().rects_controles();
        paso(&mut app, &mut pant, Evento::MouseMove(bcer.centro()), "ir a cerrar B");
        paso(&mut app, &mut pant, Evento::MouseClick(bcer.centro()), "cerrar B");
        assert!(rect_de(&app, 11).is_none(), "B debe quedar cerrada");
        // Salir con su botón.
        let s = centro_boton(&app, 2);
        paso(&mut app, &mut pant, Evento::MouseMove(s), "ir a Salir");
        paso(&mut app, &mut pant, Evento::MouseClick(s), "clic Salir");
        app.evento(&Evento::MouseSuelto(s));
        assert!(!app.frame(&surf(&mut pant.bufs[pant.trasero])));
        assert!(app.quiere_salir());
    });
}

#[test]
fn snap_correcto_con_coordenadas_negativas() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        // Subir el origen para que el punto no caiga debajo de una ventana.
        app.off_y = -150;
        let (ox, oy) = app.origen();
        assert!(app.escritorio.en_punto(ox - 37, oy - 37).is_none());
        let paso = app.paso_malla(); // 40 px por nodo
        // Un poco a la izquierda/arriba del nodo (−1, −1): debe caer en él.
        let p = Point2D::new(ox - paso + 3, oy - paso + 3);
        app.evento(&Evento::MouseMove(p));
        app.evento(&Evento::MouseClick(p));
        app.evento(&Evento::MouseSuelto(p));
        assert_eq!(app.pts[0], (-UNI, -UNI));
    });
}

#[test]
fn mover_y_rotar_ventanas_no_redibuja_capas_ni_la_ventana() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        let mut pant = Pantalla::nueva();
        pant.frame(&mut app, "inicio");
        pant.frame(&mut app, "inicio 2");
        let capas = app.comp.capas_dibujadas;
        let ventana = app.px_ventana_redibujados;
        let frames = pant.frames;
        // Arrastrar A por la cabecera.
        let r = rect_de(&app, 10).unwrap();
        let agarre = Point2D::new(r.x + 20, r.y + 10);
        app.evento(&Evento::MouseMove(agarre));
        app.evento(&Evento::MouseClick(agarre));
        pant.frame(&mut app, "agarrar");
        let (capas, ventana, frames) = (app.comp.capas_dibujadas.max(capas), app.px_ventana_redibujados.max(ventana), pant.frames.max(frames));
        for i in 1..=20 {
            app.evento(&Evento::MouseMove(Point2D::new(agarre.x + 9 * i, agarre.y + 4 * i)));
            pant.frame(&mut app, "arrastrar A");
        }
        app.evento(&Evento::MouseSuelto(agarre));
        // Rotar y escalar la activa.
        for k in [tecla::KEY_R, tecla::KEY_R, tecla::KEY_R, tecla::KEY_KPPLUS, tecla::KEY_KPMINUS] {
            app.evento(&Evento::TeclaPresionada(k as u32));
            pant.frame(&mut app, "transformar");
        }
        assert_eq!(app.comp.capas_dibujadas, capas, "mover, rotar y escalar no redibuja ninguna capa");
        // De la ventana solo se redibujó la barra de estado (sus contadores).
        let por_frame = (app.px_ventana_redibujados - ventana) / (pant.frames - frames) as u64;
        assert!(por_frame <= app.barra.area(), "{por_frame} píxeles de la ventana por frame");
    });
}

#[test]
fn p_sube_la_ventana_activa_a_un_plano_y_la_baja() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        let mut pant = Pantalla::nueva();
        pant.frame(&mut app, "inicio");
        let activa = app.escritorio.activo().unwrap();
        app.evento(&Evento::TeclaPresionada(tecla::KEY_P as u32));
        let (id, zona) = app.plano().expect("la activa sube a un plano");
        assert_eq!(id, activa);
        assert!(!zona.is_empty());
        pant.frame(&mut app, "en el plano");
        // Aplanada en su plano: tiene algo opaco (la ventana) y bordes transparentes (la sombra).
        let mut buf = vec![0u32; (zona.w * zona.h) as usize];
        // SAFETY: el buffer tiene zona.w × zona.h u32 y vive mientras se use la vista.
        let sp = unsafe { Surface::new(buf.as_mut_ptr(), zona.w, zona.h, zona.w, 16, 8, 0) };
        assert_eq!(app.aplanar_plano(&sp), Some(zona));
        assert!(buf.iter().any(|&p| p >> 24 == 255) && buf.iter().any(|&p| p >> 24 < 255));
        assert!(app.plano_sucio(), "recién subida, hay que aplanarla");
        assert!(!app.plano_sucio());
        // P de nuevo: vuelve a la pantalla.
        app.evento(&Evento::TeclaPresionada(tecla::KEY_P as u32));
        assert!(app.plano().is_none());
        pant.frame(&mut app, "de vuelta");
        // Girada no se puede subir.
        app.evento(&Evento::TeclaPresionada(tecla::KEY_R as u32));
        app.evento(&Evento::TeclaPresionada(tecla::KEY_P as u32));
        assert!(app.plano().is_none(), "los planos no giran");
    });
}


/// Las piezas del catálogo hacen lo suyo: Malla y la casilla prenden y apagan la malla, la rueda
/// mueve el deslizador del paso y la ✕ de la ventana sale. Cada cuadro, igual que redibujar todo.
#[test]
fn las_piezas_del_catalogo() {
    con_pila_grande(|| {
        let mut app = app_nueva();
        let mut pant = Pantalla::nueva();
        pant.frame(&mut app, "inicio");
        let clic = |app: &mut App, pant: &mut Pantalla, p: Point2D, que: &str| {
            for ev in [Evento::MouseMove(p), Evento::MouseClick(p), Evento::MouseSuelto(p)] {
                app.evento(&ev);
                pant.frame(app, que);
            }
        };
        let centro = |app: &App, e: u8| {
            let [x, y, w, h] = app.d.lugar(e).unwrap();
            Rect::new(x as i32, y as i32, w as u32, h as u32)
        };
        assert!(app.malla_visible());
        let malla = centro_boton(&app, 1);
        clic(&mut app, &mut pant, malla, "Malla");
        assert!(!app.malla_visible(), "Malla la apaga");
        let c = centro(&app, fila::CASILLA);
        clic(&mut app, &mut pant, Point2D::new(c.x + 10, c.y + c.h as i32 / 2), "casilla");
        assert!(app.malla_visible(), "la casilla la prende");
        // La rueda: el paso del deslizador.
        assert_eq!(app.paso_malla(), 40);
        app.evento(&Evento::Rueda(-1));
        pant.frame(&mut app, "rueda");
        assert_eq!(app.paso_malla(), 44);
        assert_eq!(app.d.valor(fila::PASO), Some(Q64::de_entero(44)));
        // La ✕ de la ventana del muestrario.
        let v = centro(&app, fila::VENTANA);
        let x = Point2D::new(v.right() as i32 - 11 - 12, v.y + 11 + 12);
        for ev in [Evento::MouseMove(x), Evento::MouseClick(x), Evento::MouseSuelto(x)] {
            app.evento(&ev);
        }
        assert!(!app.frame(&surf(&mut pant.bufs[pant.trasero])));
        assert!(app.quiere_salir(), "la ✕ sale");
    });
}
