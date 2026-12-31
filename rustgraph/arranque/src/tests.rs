//! Pruebas de la puerta sin pantalla: los eventos se inventan y el dibujo va a la memoria.

extern crate std;

use std::vec;
use std::vec::Vec;

use bus::Evento;
use motor::Point2D;
use rustgraph_logica::TensorWidget;
use rustgraph_logica::TipoError;
use rustgraph_render::Surface;
use rustgraph_teclado::codigo;

use crate::declarar;
use crate::puerta::Simple;
use crate::q;
use crate::Q64;
use crate::variante;
use crate::widget;
use crate::App;
use crate::Lugar;
use crate::Puerta;
use crate::Relaciones;
use crate::Seguir;
use crate::Sombra;
use crate::Textos;
use crate::Valores;

/// El primer programa del manual: un saludo y un botón para salir.
static VENTANA: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ETIQUETA, "Hola, mundo", Lugar::En([q(40), q(40), q(300), q(30)]), ""));
    declarar(r.agregar(widget::BOTON, "Salir", Lugar::En([q(40), q(90), q(110), q(34)]), "salir"));
    declarar(r.variante(variante::SUGERIDO));
    r
};

const FUNCIONES: &[&str] = &["salir"];

/// El medio del botón «Salir».
const MEDIO_BOTON: Point2D = Point2D::new(95, 107);

/// Una app simple con las funciones de la ventana y lo que hace al tocar.
fn app<F: FnMut(&'static str) -> Seguir>(al_tocar: F) -> Simple<F> {
    Simple { funciones: FUNCIONES, al_tocar }
}

fn tensores() -> [TensorWidget; 2] {
    [TensorWidget::nuevo(), TensorWidget::nuevo()]
}

/// Un lienzo de 640 × 480 en memoria.
fn pixeles() -> Vec<u32> {
    vec![0u32; 640 * 480]
}

fn lienzo(px: &mut [u32]) -> Surface {
    // SAFETY: `px` mide 640 × 480 y vive mientras se usa el lienzo.
    unsafe { Surface::new(px.as_mut_ptr(), 640, 480, 640, 16, 8, 0) }
}

/// El color (r, g, b) de un píxel.
fn rgb(punto: u32) -> (u32, u32, u32) {
    ((punto >> 16) & 0xff, (punto >> 8) & 0xff, punto & 0xff)
}

#[test]
fn tocar_el_boton_avisa_su_destino() {
    let mut t = tensores();
    let mut tocados = Vec::new();
    let mut la_app = app(|nombre| {
        tocados.push(nombre);
        Seguir::Si
    });
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    // Apretar sobre el botón todavía no lo toca: se toca al soltar.
    assert_eq!(puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut la_app), Seguir::Si);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut la_app), Seguir::Si);
    drop(la_app);
    assert_eq!(tocados, ["salir"]);
}

#[test]
fn la_app_decide_salir() {
    let mut t = tensores();
    let mut la_app = app(|nombre| match nombre {
        "salir" => Seguir::Salir,
        _ => Seguir::Si,
    });
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut la_app);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut la_app), Seguir::Salir);
}

#[test]
fn soltar_afuera_no_toca() {
    let mut t = tensores();
    let mut veces = 0;
    let mut la_app = app(|_| {
        veces += 1;
        Seguir::Si
    });
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut la_app);
    puerta.evento(&Evento::MouseSuelto(Point2D::new(400, 400)), &mut la_app);
    drop(la_app);
    assert_eq!(veces, 0);
}

#[test]
fn esc_sin_dueno_sale() {
    let mut t = tensores();
    let mut la_app = app(|_| Seguir::Si);
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    let esc = Evento::TeclaPresionada(codigo::ESC);
    assert_eq!(puerta.evento(&esc, &mut la_app), Seguir::Salir);
}

#[test]
fn un_destino_que_la_app_no_tiene_no_carga() {
    // «salir» es una acción y siempre está; «abrir» no la tiene ni la app ni la librería.
    static ABRIR: Relaciones<2, 0> = Relaciones::nueva()
        .etiqueta("Hola, mundo", crate::en(40, 40, 300, 30))
        .boton("Abrir", crate::en(40, 90, 110, 34), "abrir");
    let mut t = tensores();
    let otra = Simple { funciones: &["guardar"], al_tocar: |_: &'static str| Seguir::Si };
    let Err(e) = Puerta::nueva(&ABRIR, &otra, (640, 480), &mut t) else {
        panic!("tenía que fallar: la app no tiene «abrir»");
    };
    assert_eq!(e.tipo, TipoError::SinDestino);
    let mut buf = [0u8; rustgraph_logica::LARGO_MENSAJE];
    let mensaje = e.escribir(&mut buf).unwrap();
    assert!(mensaje.contains("abrir"), "{mensaje}");
}

#[test]
fn el_puntero_sigue_al_raton_y_pide_dibujo() {
    let mut t = tensores();
    let mut la_app = app(|_| Seguir::Si);
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    // Arranca en el medio de la pantalla.
    assert_eq!(puerta.puntero(), Point2D::new(320, 240));
    let mut px = pixeles();
    let l = lienzo(&mut px);
    puerta.dibujar(&l);
    assert!(!puerta.hay_que_dibujar());
    puerta.evento(&Evento::MouseMove(Point2D::new(10, 20)), &mut la_app);
    assert_eq!(puerta.puntero(), Point2D::new(10, 20));
    assert!(puerta.hay_que_dibujar());
    // Un evento vacío no cambia nada.
    puerta.dibujar(&l);
    puerta.evento(&Evento::Nulo, &mut la_app);
    assert!(!puerta.hay_que_dibujar());
    // Pasar el tiempo sin que la app cambie nada, tampoco.
    puerta.pasar(1_000_000, &mut la_app);
    assert!(!puerta.hay_que_dibujar());
}

#[test]
fn dibuja_el_boton_sugerido_en_naranja() {
    let mut t = tensores();
    let la_app = app(|_| Seguir::Si);
    let mut puerta = Puerta::nueva(&VENTANA, &la_app, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    // Un punto del botón, lejos del texto: el naranja del acento (245, 130, 30).
    let punto = px[95 * 640 + 45];
    assert_eq!(rgb(punto), (245, 130, 30), "punto {punto:06x}");
    // El fondo de la pantalla: el de la paleta oscura.
    let fondo = px[400 * 640 + 600] & 0xff_ffff;
    assert_eq!(fondo, 0x24_2427);
}

/// Un panel con sombra magenta, como la de un tablero.
static PANEL_MAGENTA: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([q(100), q(100), q(200), q(100)]), ""));
    declarar(r.sombra(Sombra { color: 0xFF00FF, opacidad: 255, dx: 10, dy: 10, blur: 2 }));
    r
};

#[test]
fn la_sombra_propia_se_pinta_con_su_color() {
    let mut t = [TensorWidget::nuevo()];
    let sin_funciones = Simple { funciones: &[], al_tocar: |_: &'static str| Seguir::Si };
    let mut puerta = Puerta::nueva(&PANEL_MAGENTA, &sin_funciones, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    // La luz arriba a la izquierda: la sombra cae abajo y a la derecha del panel (que va de
    // x 100 a 300 y de y 100 a 200), corrida 10 px.
    let (r, g, b) = rgb(px[205 * 640 + 200]);
    assert!(r > 200 && g < 60 && b > 200, "magenta debajo del panel: {r} {g} {b}");
    let (r, g, b) = rgb(px[150 * 640 + 305]);
    assert!(r > 200 && g < 60 && b > 200, "magenta a la derecha del panel: {r} {g} {b}");
    // Arriba y a la izquierda no hay sombra: se corre 10 y se apaga en 2.
    let arriba = px[95 * 640 + 200] & 0xff_ffff;
    assert_eq!(arriba, 0x24_2427, "arriba queda el fondo");
    let izquierda = px[150 * 640 + 95] & 0xff_ffff;
    assert_eq!(izquierda, 0x24_2427, "a la izquierda queda el fondo");
}

/// Una etiqueta que muestra un texto de la app que cambia con el tiempo.
static RELOJ: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::ETIQUETA, "", Lugar::En([q(20), q(20), q(300), q(40)]), ""));
    declarar(r.titulo_de("segundos"));
    declarar(r.variante(variante::GRANDE));
    r
};

/// Una app con reloj: cuenta los segundos en su texto.
struct Contador {
    ultimo: u64,
}

impl App for Contador {
    fn funciones(&self) -> &'static [&'static str] {
        &[]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }

    fn textos(&self) -> &'static [&'static str] {
        &["segundos"]
    }

    fn al_pasar(&mut self, ns: u64, textos: &mut Textos, _valores: &mut Valores) {
        let segundos = ns / 1_000_000_000;
        if segundos != self.ultimo {
            self.ultimo = segundos;
            assert!(textos.poner("segundos", format_args!("{segundos} s")));
        }
    }
}

#[test]
fn el_reloj_cambia_el_texto_y_pide_dibujo() {
    let mut t = [TensorWidget::nuevo()];
    let mut contador = Contador { ultimo: 0 };
    let mut puerta = Puerta::nueva(&RELOJ, &contador, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    let vacio = px.clone();
    // Medio segundo: no cambia nada.
    puerta.pasar(500_000_000, &mut contador);
    assert!(!puerta.hay_que_dibujar());
    // Dos segundos: el texto cambia y hay que dibujar.
    puerta.pasar(2_000_000_000, &mut contador);
    assert!(puerta.hay_que_dibujar());
    assert_eq!(puerta.textos().valor(0), "2 s");
    puerta.dibujar(&lienzo(&mut px));
    assert_ne!(px, vacio, "la etiqueta muestra el texto nuevo");
    assert!(puerta.tomar_fallo().is_none());
}

#[test]
fn los_textos_cortan_lo_que_no_entra_y_lo_dicen() {
    let mut textos = Textos::nuevos(&["x"]).unwrap();
    assert!(textos.poner("x", format_args!("{}", 12)));
    assert_eq!(textos.valor(0), "12");
    // Un nombre que no existe.
    assert!(!textos.poner("y", format_args!("{}", 1)));
    // Más largo de lo que entra: queda cortado en una letra entera.
    let largo = "ñ".repeat(40);
    assert!(!textos.poner("x", format_args!("{largo}")));
    assert_eq!(textos.valor(0), "ñ".repeat(crate::LARGO_TEXTO / 2));
}

/// Una app con la luz del fondo arriba a la izquierda.
struct ConLuz;

impl App for ConLuz {
    fn funciones(&self) -> &'static [&'static str] {
        &[]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }

    fn luz(&self) -> Option<crate::Luz> {
        Some(crate::Luz { color: 0xFFFFFF, fuerza: 60, alcance: 700, desde: crate::Esquina::ArribaIzquierda })
    }
}

/// Sin widgets: solo el fondo.
static NADA: Relaciones<1, 0> = Relaciones::nueva();

#[test]
fn el_fondo_con_luz_se_pinta_una_vez_y_se_copia() {
    let mut t = [TensorWidget::nuevo()];
    let mut puerta = Puerta::nueva(&NADA, &ConLuz, (640, 480), &mut t).unwrap();
    // Primero sin memoria propia: se pinta directo.
    let mut directo = pixeles();
    puerta.dibujar(&lienzo(&mut directo));
    // La esquina de la luz es más clara que la de enfrente, que queda en el fondo parejo.
    let (r0, _, _) = rgb(directo[0]);
    let (r1, _, _) = rgb(directo[479 * 640 + 639]);
    assert!(r0 > r1 + 40, "la luz aclara la esquina: {r0} contra {r1}");
    assert_eq!(directo[479 * 640 + 639] & 0xff_ffff, 0x24_2427);
    // Una memoria que no mide la pantalla no se usa.
    let mut chica = vec![0u32; 10];
    assert!(!puerta.dar_fondo(&mut chica));
    // Con memoria propia: da lo mismo, píxel por píxel, y queda pintada en ella.
    let mut memoria = pixeles();
    assert!(puerta.dar_fondo(&mut memoria));
    let mut copiado = pixeles();
    puerta.dibujar(&lienzo(&mut copiado));
    assert_eq!(copiado, directo);
    // La segunda vez se copia, igual.
    let mut otra = pixeles();
    puerta.dibujar(&lienzo(&mut otra));
    assert_eq!(otra, directo);
    drop(puerta);
    // En la memoria quedó solo el fondo (el dibujo lleva además el puntero, en el medio): las
    // primeras 100 filas son iguales.
    assert_eq!(memoria[..640 * 100], directo[..640 * 100], "el fondo quedó en su memoria");
}

/// Un panel con su luz propia abajo a la derecha.
static PANEL_CON_LUZ: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::PANEL, "", Lugar::En([q(100), q(100), q(200), q(100)]), ""));
    declarar(r.luz(crate::Luz { color: 0xFFFFFF, fuerza: 80, alcance: 200, desde: crate::Esquina::AbajoDerecha }));
    r
};

#[test]
fn la_luz_propia_aclara_el_panel_desde_su_esquina() {
    let mut t = [TensorWidget::nuevo()];
    let sin_funciones = Simple { funciones: &[], al_tocar: |_: &'static str| Seguir::Si };
    let mut puerta = Puerta::nueva(&PANEL_CON_LUZ, &sin_funciones, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    // Adentro del panel (de x 100 a 300, de y 100 a 200): más claro abajo a la derecha.
    let (claro, _, _) = rgb(px[195 * 640 + 295]);
    let (oscuro, _, _) = rgb(px[105 * 640 + 105]);
    assert!(claro > oscuro + 30, "abajo a la derecha {claro}, arriba a la izquierda {oscuro}");
    // Afuera del panel la luz no llega: el fondo queda parejo.
    assert_eq!(px[210 * 640 + 310] & 0xff_ffff, 0x24_2427);
}


/// Un medidor de la carga y una luz de marcha, con los números de la app.
static MEDIDORES: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::MEDIDOR, "Carga", Lugar::En([q(20), q(20), q(140), q(158)]), ""));
    declarar(r.rango(q(0), q(200)));
    declarar(r.valor_de("carga"));
    declarar(r.agregar(widget::INDICADOR, "Marcha", Lugar::En([q(200), q(20), q(120), q(22)]), ""));
    declarar(r.valor_de("marcha"));
    r
};

/// Una app que mide: la carga sube con el tiempo y la marcha se enciende al tocar.
struct Medidora;

impl App for Medidora {
    fn funciones(&self) -> &'static [&'static str] {
        &[]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }

    fn valores(&self) -> &'static [&'static str] {
        &["carga", "marcha"]
    }

    fn al_pasar(&mut self, ns: u64, _textos: &mut Textos, valores: &mut Valores) {
        assert!(valores.poner("carga", q((ns / 1_000_000_000) as i64 * 50)));
        assert!(valores.poner("marcha", q(1)));
        assert!(!valores.poner("otro", q(1)), "un número que la app no tiene");
    }
}

#[test]
fn los_numeros_de_la_app_llegan_a_sus_medidores() {
    let mut t = [TensorWidget::nuevo(), TensorWidget::nuevo()];
    let mut app = Medidora;
    let mut puerta = Puerta::nueva(&MEDIDORES, &app, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    assert!(!puerta.hay_que_dibujar());
    puerta.pasar(2_000_000_000, &mut app);
    assert!(puerta.hay_que_dibujar(), "cambió un número: hay que dibujar");
    assert_eq!(puerta.director().valor(0), Some(q(100)));
    assert_eq!(puerta.director().valor(1), Some(q(1)));
    assert_eq!(puerta.valores().valor("carga"), Some(q(100)));
    // Se pasa del rango (200): el medidor queda en la punta, como la aguja de verdad.
    puerta.pasar(9_000_000_000, &mut app);
    assert_eq!(puerta.director().valor(0), Some(q(200)));
    let antes = px.clone();
    puerta.dibujar(&lienzo(&mut px));
    assert_ne!(px, antes, "el arco y la luz cambiaron");
}

/// Un medidor que muestra un número que la app no tiene.
static SIN_NUMERO: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::MEDIDOR, "Carga", Lugar::En([q(20), q(20), q(140), q(158)]), ""));
    declarar(r.valor_de("cargo"));
    r
};

#[test]
fn un_numero_que_falta_se_dice_al_cargar() {
    let mut t = [TensorWidget::nuevo()];
    let Err(e) = Puerta::nueva(&SIN_NUMERO, &Medidora, (640, 480), &mut t) else { panic!("tenía que fallar") };
    assert_eq!(e.tipo, rustgraph_logica::TipoError::SinValor);
    assert_eq!(e.sugerencia, Some("carga"), "sugiere el parecido");
    // Lo que no lleva valor no puede mostrar un número.
    let mut r: Relaciones<1, 0> = Relaciones::nueva();
    r.agregar(widget::ETIQUETA, "x", Lugar::En([q(0), q(0), q(10), q(10)]), "").unwrap();
    assert_eq!(r.valor_de("carga"), Err(rustgraph_logica::ErrorRelacion::NoLlevaValor));
}

/// Un gráfico de la carga.
static GRAFICO: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::GRAFICO, "Carga", Lugar::En([q(20), q(20), q(300), q(140)]), ""));
    declarar(r.valor_de("carga"));
    r
};

#[test]
fn el_grafico_suma_un_punto_por_cada_numero_que_llega() {
    let mut t = [TensorWidget::nuevo()];
    let mut app = Medidora;
    let mut puerta = Puerta::nueva(&GRAFICO, &app, (640, 480), &mut t).unwrap();
    assert_eq!(puerta.puntos_que_pide(), crate::PUNTOS_GRAFICO);
    // Sin memoria: el número llega, el punto no se guarda y lo dice una vez.
    puerta.pasar(1_000_000_000, &mut app);
    let fallo = puerta.tomar_fallo().expect("dice que falta la memoria");
    assert_eq!(fallo.tipo, rustgraph_logica::TipoError::SinMemoriaGrafico);
    puerta.pasar(2_000_000_000, &mut app);
    assert!(puerta.tomar_fallo().is_none(), "lo dice una sola vez");
    // Con memoria de otro tamaño no la toma; con la justa, sí.
    let mut chica = vec![Q64::CERO; 3];
    assert!(!puerta.dar_historias(&mut chica));
    let mut memoria = vec![Q64::CERO; crate::PUNTOS_GRAFICO];
    assert!(puerta.dar_historias(&mut memoria));
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    let vacio = px.clone();
    // El mismo valor dos veces son dos puntos: la línea aparece.
    puerta.pasar(2_000_000_000, &mut app);
    puerta.pasar(2_100_000_000, &mut app);
    assert!(puerta.hay_que_dibujar());
    puerta.dibujar(&lienzo(&mut px));
    assert_ne!(px, vacio, "la línea con sus dos puntos");
    drop(puerta);
    assert_eq!(memoria[0], q(100), "el primer punto quedó en la memoria");
    assert_eq!(memoria[1], q(100));
}

/// Nueve gráficos: uno de más.
static NUEVE_GRAFICOS: Relaciones<9, 0> = {
    let mut r = Relaciones::nueva();
    let mut k = 0;
    while k < 9 {
        declarar(r.agregar(widget::GRAFICO, "", Lugar::En([q(0), q(k * 50), q(100), q(48)]), ""));
        k += 1;
    }
    r
};

#[test]
fn los_graficos_de_mas_se_dicen_al_cargar() {
    let mut t: Vec<TensorWidget> = (0..9).map(|_| TensorWidget::nuevo()).collect();
    let Err(e) = Puerta::nueva(&NUEVE_GRAFICOS, &Medidora, (640, 480), &mut t) else { panic!("tenía que fallar") };
    assert_eq!(e.tipo, rustgraph_logica::TipoError::DemasiadosGraficos);
    assert_eq!((e.tiene, e.entran), (9, crate::MAX_GRAFICOS));
}

/// Una dona con dos porciones de los números de la app.
static DONA: Relaciones<1, 2> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::DONA, "Tiempo", Lugar::En([q(20), q(20), q(300), q(140)]), ""));
    declarar(r.opcion(rustgraph_logica::Opcion::parte("Carga", "carga")));
    declarar(r.opcion(rustgraph_logica::Opcion::parte("Marcha", "marcha")));
    r
};

#[test]
fn las_porciones_de_la_dona_siguen_a_sus_numeros() {
    let mut t = [TensorWidget::nuevo()];
    let mut app = Medidora;
    let mut puerta = Puerta::nueva(&DONA, &app, (640, 480), &mut t).unwrap();
    puerta.pasar(2_000_000_000, &mut app);
    let partes = puerta.director().tensor(0).map(|t| (t.parte(0), t.parte(1)));
    assert_eq!(partes, Some((q(100), q(1))));
}

/// Una dona con una porción de un número que la app no tiene.
static DONA_SIN_NUMERO: Relaciones<1, 1> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::DONA, "Tiempo", Lugar::En([q(20), q(20), q(300), q(140)]), ""));
    declarar(r.opcion(rustgraph_logica::Opcion::parte("Corte", "cargo")));
    r
};

#[test]
fn una_porcion_sin_numero_se_dice_al_cargar() {
    let mut t = [TensorWidget::nuevo()];
    let Err(e) = Puerta::nueva(&DONA_SIN_NUMERO, &Medidora, (640, 480), &mut t) else { panic!("tenía que fallar") };
    assert_eq!(e.tipo, TipoError::SinValor);
    assert_eq!(e.sugerencia, Some("carga"));
}

/// Un botón con una luz que corre por el borde.
static CON_LUZ_QUE_CORRE: Relaciones<1, 0> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::BOTON, "Marcha", Lugar::En([q(40), q(40), q(200), q(50)]), ""));
    declarar(r.luz_que_corre(crate::LuzQueCorre { color: 0xFFFFFF, fuerza: 220, vuelta_ms: 3000, largo: 18, grosor: 2 }));
    r
};

#[test]
fn la_luz_que_corre_avanza_con_el_reloj() {
    let mut t = [TensorWidget::nuevo()];
    let mut app = Medidora;
    let mut puerta = Puerta::nueva(&CON_LUZ_QUE_CORRE, &app, (640, 480), &mut t).unwrap();
    let mut px = pixeles();
    puerta.dibujar(&lienzo(&mut px));
    assert!(!puerta.hay_que_dibujar());
    // Medio segundo: la luz avanzó un sexto de la vuelta y hay que dibujar.
    puerta.pasar(500_000_000, &mut app);
    assert!(puerta.hay_que_dibujar());
    let fase = puerta.director().tensor(0).map(|t| t.fase_luz());
    assert_eq!(fase, Some(Q64::de_fraccion(500, 3000)));
    let antes = px.clone();
    puerta.dibujar(&lienzo(&mut px));
    assert_ne!(px, antes, "la luz se ve en otro lugar");
    // Una vuelta entera después está en el mismo lugar.
    puerta.pasar(3_500_000_000, &mut app);
    assert_eq!(puerta.director().tensor(0).map(|t| t.fase_luz()), fase);
}

#[test]
fn juntar_arma_la_ruta_del_escritorio() {
    let mut ruta = [0u8; 16];
    assert_eq!(crate::juntar(&mut ruta, &[b"/run/1000", b"/", b"wayland-0"]), None, "no entra");
    let mut ruta = [0u8; 32];
    let n = crate::juntar(&mut ruta, &[b"/run/user/1000", b"/", b"wayland-0"]).expect("entra");
    assert_eq!(&ruta[..n], b"/run/user/1000/wayland-0");
    assert_eq!(crate::juntar(&mut ruta, &[]), Some(0));
}

/// El hola corto: la misma ventana en cadena, y el botón lleva a la acción salir.
static CORTA: Relaciones<2, 0> = Relaciones::nueva()
    .etiqueta("Hola, mundo", crate::en(40, 40, 300, 30))
    .boton("Salir", crate::en(40, 90, 110, 34), crate::SALIR)
    .sugerido();

/// Toca el botón de `ventana` en una app sin funciones propias y dice qué pasó.
fn tocar_sin_funciones(ventana: &Relaciones<2, 0>) -> (Seguir, i32) {
    let mut t = tensores();
    let mut sola = crate::puerta::Sola;
    let mut puerta = Puerta::nueva(ventana, &sola, (640, 480), &mut t).unwrap();
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut sola);
    (puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut sola), puerta.codigo_de_salida())
}

#[test]
fn el_hola_corto_es_la_misma_ventana() {
    for e in 0..2 {
        assert_eq!(CORTA.fila(e), VENTANA.fila(e), "fila {e}");
    }
}

#[test]
fn la_accion_salir_no_la_escribe_la_app() {
    assert_eq!(tocar_sin_funciones(&CORTA), (Seguir::Salir, crate::salida::BIEN));
}

#[test]
fn cada_accion_termina_con_su_codigo() {
    use crate::{ACEPTAR, CANCELAR, CERRAR, SALIR};
    for (accion, codigo) in [(SALIR, 0), (CERRAR, 0), (ACEPTAR, 0), (CANCELAR, crate::salida::CANCELADO)] {
        let mut r = Relaciones::<2, 0>::nueva().etiqueta("", crate::en(40, 40, 300, 30));
        declarar(r.agregar(widget::BOTON, "B", crate::en(40, 90, 110, 34), accion));
        assert_eq!(tocar_sin_funciones(&r), (Seguir::Salir, codigo), "{accion}");
    }
    assert_eq!([SALIR, CERRAR, ACEPTAR, CANCELAR], ["salir", "cerrar", "aceptar", "cancelar"]);
}

#[test]
fn una_funcion_de_la_app_con_el_nombre_de_una_accion_la_reemplaza() {
    // La app guarda antes de salir: corre la suya, no la de la librería.
    let mut t = tensores();
    let mut veces = 0;
    let mut la_app = app(|_| {
        veces += 1;
        Seguir::Si
    });
    let mut puerta = Puerta::nueva(&CORTA, &la_app, (640, 480), &mut t).unwrap();
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut la_app);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut la_app), Seguir::Si);
    drop(la_app);
    assert_eq!(veces, 1);
}

#[test]
fn las_funciones_propias_y_las_acciones_conviven() {
    // Un botón lleva a la app y otro a la acción salir, sin que la app la nombre.
    static DOS: Relaciones<2, 0> = Relaciones::nueva()
        .boton("Hacer", crate::en(40, 40, 110, 34), "hacer")
        .boton("Salir", crate::en(40, 90, 110, 34), crate::SALIR);
    let mut t = tensores();
    let mut hechas = 0;
    let mut la_app = Simple {
        funciones: &["hacer"],
        al_tocar: |_| {
            hechas += 1;
            Seguir::Si
        },
    };
    let mut puerta = Puerta::nueva(&DOS, &la_app, (640, 480), &mut t).unwrap();
    let hacer = Point2D::new(95, 57);
    puerta.evento(&Evento::MouseClick(hacer), &mut la_app);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(hacer), &mut la_app), Seguir::Si);
    puerta.evento(&Evento::MouseClick(MEDIO_BOTON), &mut la_app);
    assert_eq!(puerta.evento(&Evento::MouseSuelto(MEDIO_BOTON), &mut la_app), Seguir::Salir);
    drop(la_app);
    assert_eq!(hechas, 1);
}

#[test]
fn un_destino_que_no_existe_se_dice_al_cargar() {
    static MAL: Relaciones<1, 0> = Relaciones::nueva().boton("Salir", crate::en(0, 0, 10, 10), "salirr");
    let mut t = [TensorWidget::nuevo()];
    let e = Puerta::nueva(&MAL, &crate::puerta::Sola, (640, 480), &mut t).err().expect("no carga");
    assert_eq!(e.tipo, TipoError::SinDestino);
    assert_eq!(e.sugerencia, Some("salir"), "sugiere la acción parecida");
}

#[test]
fn demasiadas_funciones_se_dice_al_cargar() {
    static MUCHAS: [&str; crate::MAX_FUNCIONES + 1] = [""; crate::MAX_FUNCIONES + 1];
    let mut t = tensores();
    let la_app = Simple { funciones: &MUCHAS, al_tocar: |_| Seguir::Si };
    let e = Puerta::nueva(&CORTA, &la_app, (640, 480), &mut t).err().expect("no carga");
    assert_eq!((e.tipo, e.tiene, e.entran), (TipoError::DemasiadasFunciones, crate::MAX_FUNCIONES + 1, crate::MAX_FUNCIONES));
}
