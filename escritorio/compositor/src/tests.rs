//! Pruebas del compositor sin hardware: memoria de `Vec` (solo en tests).

extern crate std;

use super::*;
use motor::q64::Q64;
use rustgraph_render::Rgb;
use std::vec;
use std::vec::Vec;

const W: u32 = 320;
const H: u32 = 200;

fn vista(b: &mut [u32], w: u32, h: u32) -> Surface {
    // SAFETY: el buffer tiene w×h u32 y vive mientras se use la vista.
    unsafe { Surface::new(b.as_mut_ptr(), w, h, w, 16, 8, 0) }
}

/// Memoria de un compositor de prueba (vive todo el test).
fn memoria(w: u32, h: u32, bloques: usize) -> (&'static mut [u32], &'static mut [u32]) {
    (Vec::leak(vec![0u32; px_ventana(w, h)]), Vec::leak(vec![0u32; bloques * PX_BLOQUE]))
}

fn compositor(w: u32, h: u32, bloques: usize) -> Compositor<'static> {
    let (v, b) = memoria(w, h, bloques);
    let mut f = vec![0u32; 1];
    let formato = vista(&mut f, 1, 1);
    Compositor::nuevo(w, h, v, b, &formato).unwrap()
}

/// Una ventana con dibujo (no lisa), para que se note cualquier error.
fn pintar_ventana(c: &mut Compositor) {
    let s = c.ventana();
    s.clear(Rgb::new(30, 32, 36));
    for k in 0..40 {
        s.fill_rect(Rect::new(k * 9, 0, 1, H), Rgb::new(70, 70, 80));
        s.fill_rect(Rect::new(0, k * 7, W, 1), Rgb::new(60, 90, 60));
    }
}

/// Widget de prueba: un cuadro con sombra, borde y brillo.
struct Cuadro {
    id: u8,
    w: u32,
    h: u32,
    af: Afin,
    activas: u8,
    color: Rgb,
}

impl Cuadro {
    fn nuevo(id: u8, w: u32, h: u32, x: i32, y: i32, color: Rgb) -> Self {
        Self { id, w, h, af: Afin::en(x, y), activas: tabla_ids::ACTIVAS_DISENO, color }
    }

    /// Rota `angulo` (radianes) y escala `escala` alrededor del centro.
    fn transformar(&mut self, angulo: Q64, escala: Q64) {
        let (s, c) = angulo.sin_cos();
        self.af.a = c * escala;
        self.af.b = -(s * escala);
        self.af.c = s * escala;
        self.af.d = c * escala;
    }
}

impl Widget for Cuadro {
    fn id(&self) -> u8 {
        self.id
    }
    fn activas(&self) -> u8 {
        self.activas
    }
    fn tamano(&self) -> (u32, u32) {
        (self.w, self.h)
    }
    fn margen(&self, m: u8) -> u32 {
        if m == id::SOMBRA { 6 } else { 1 }
    }
    fn afin(&self) -> Option<Afin> {
        Some(self.af)
    }
    fn rasterizar(&self, m: u8, s: &Surface, r: Rect, _densidad: Q64, _p: &Paleta) {
        match m {
            id::CONTENIDO => {
                s.fill_rounded_rect(r, 5, self.color);
                s.fill_rect(Rect::new(r.x + 4, r.y + 4, r.w / 2, 3), Rgb::new(240, 240, 240));
            }
            id::SOMBRA => {
                let o = r.outset(4);
                for y in o.y..o.bottom() as i32 {
                    for x in o.x..o.right() as i32 {
                        s.blend_pixel(x + 2, y + 2, Rgb::new(0, 0, 0), 90);
                    }
                }
            }
            id::BORDE => s.stroke_rounded_rect(r, 5, 1, Rgb::new(200, 200, 210)),
            id::BRILLO => {
                for y in r.y..r.y + r.h as i32 / 3 {
                    for x in r.x + 2..r.right() as i32 - 2 {
                        s.blend_pixel(x, y, Rgb::new(255, 255, 255), 40);
                    }
                }
            }
            _ => {}
        }
    }
}

fn paleta() -> Paleta {
    Paleta::oscura()
}

#[test]
fn bloques_se_toman_seguidos_y_se_devuelven() {
    let mut c = compositor(W, H, 10);
    assert_eq!(c.bloques_libres(), 10);
    let a = c.tomar(4).unwrap();
    let b = c.tomar(4).unwrap();
    assert_eq!((a, b), (0, 4));
    assert_eq!(c.tomar(3), Err(Error::SinBloques), "quedan 2: no alcanzan para 3");
    c.marcar_bloques(a, 4, true);
    assert_eq!(c.tomar(3), Ok(0), "reusa el hueco");
    assert_eq!(c.bloques_libres(), 3);
}

#[test]
fn sin_lugar_lo_dice_y_no_pierde_bloques() {
    let mut c = compositor(W, H, 3);
    let grande = Cuadro::nuevo(1, 200, 100, 100, 100, Rgb::new(200, 0, 0));
    // Necesita 6 bloques de capa + 6 de borrador: no hay.
    assert_eq!(c.rasterizar(&grande, id::CONTENIDO, &paleta()), Err(Error::SinBloques));
    assert_eq!(c.bloques_libres(), 3, "no quedó nada tomado a medias");
    assert!(!c.tiene_capa(1, id::CONTENIDO));
}

#[test]
fn la_capa_guarda_su_transparencia() {
    let mut c = compositor(W, H, 64);
    let q = Cuadro::nuevo(1, 40, 30, 100, 100, Rgb::new(200, 40, 40));
    c.rasterizar(&q, id::SOMBRA, &paleta()).unwrap();
    c.rasterizar(&q, id::CONTENIDO, &paleta()).unwrap();
    let capa = c.capas[1][id::SOMBRA as usize].unwrap();
    let px = |cp: &Capa, x: u32, y: u32| c.bloques[cp.ini as usize * PX_BLOQUE + (y * cp.ancho as u32 + x) as usize];
    // Sombra: negra al 90/255 dentro, nada en la esquina de afuera.
    assert_eq!(px(&capa, 20, 20) >> 24, 90);
    assert_eq!(px(&capa, 20, 20) & 0xFFFFFF, 0, "negro premultiplicado = 0");
    assert_eq!(px(&capa, 0, 0), 0, "fuera de todo: transparente");
    // Contenido: opaco adentro, con su color.
    let cont = c.capas[1][id::CONTENIDO as usize].unwrap();
    assert_eq!(px(&cont, 20, 20), 0xFF00_0000 | 0xC82828);
}

#[test]
fn sin_transformar_queda_igual_que_dibujado_directo() {
    let mut c = compositor(W, H, 64);
    pintar_ventana(&mut c);
    let mut q = Cuadro::nuevo(1, 41, 27, 150, 90, Rgb::new(40, 120, 200));
    q.activas = CONTROL | (1 << id::TRANSFORMACION) | (1 << id::CONTENIDO);
    c.rasterizar_todo(&q, &paleta()).unwrap();
    let mut salida = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut salida, W, H), Rect::new(0, 0, W, H), [&q].into_iter());
    // Lo mismo dibujado a mano sobre la ventana.
    let mut esperado = c.ventana.to_vec();
    let r = Rect::new(150 - 41 / 2, 90 - 27 / 2, 41, 27);
    q.rasterizar(id::CONTENIDO, &vista(&mut esperado, W, H), r, Q64::UNO, &paleta());
    assert_eq!(salida, esperado);
}

/// Arma todo de cero en un buffer nuevo (la referencia).
fn todo(c: &mut Compositor, ws: &[&Cuadro]) -> Vec<u32> {
    let mut b = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut b, W, H), Rect::new(0, 0, W, H), ws.iter().copied());
    b
}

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

#[test]
fn por_zonas_es_igual_a_armar_todo_y_la_ventana_no_se_toca() {
    let mut c = compositor(W, H, 256);
    pintar_ventana(&mut c);
    let ventana_antes = c.ventana.to_vec();
    let mut ws = [
        Cuadro::nuevo(1, 60, 40, 80, 60, Rgb::new(200, 60, 60)),
        Cuadro::nuevo(2, 50, 50, 160, 100, Rgb::new(60, 200, 60)),
        Cuadro::nuevo(3, 30, 70, 240, 130, Rgb::new(60, 60, 200)),
    ];
    for w in &ws {
        c.rasterizar_todo(w, &paleta()).unwrap();
        c.tomar_danio(w);
    }
    let dibujadas = c.capas_dibujadas;
    let mut pantalla = todo(&mut c, &[&ws[0], &ws[1], &ws[2]]);
    let mut azar = Azar(0x9E37_79B9_7F4A_7C15);
    for paso in 0..300 {
        let k = azar.hasta(3) as usize;
        let w = &mut ws[k];
        match azar.hasta(3) {
            0 => {
                let mover = |c: Q64, d: i32, max: i32| Q64::de_entero(((c.redondear() as i32) + d - 20).clamp(-30, max + 30) as i64);
                w.af.centro_x = mover(w.af.centro_x, azar.hasta(41), W as i32);
                w.af.centro_y = mover(w.af.centro_y, azar.hasta(41), H as i32);
            }
            1 => w.transformar(Q64::de_fraccion(azar.hasta(4_000) as i64, 1_000) * Q64::PI_2, Q64::UNO),
            _ => w.transformar(Q64::de_fraccion(azar.hasta(4_000) as i64, 1_000) * Q64::PI_2, Q64::de_fraccion(32768 + azar.hasta(98304) as i64, 65536)),
        }
        let (antes, ahora) = c.tomar_danio(&ws[k]);
        let orden = [&ws[0], &ws[1], &ws[2]];
        for zona in [antes, ahora] {
            c.componer(&vista(&mut pantalla, W, H), zona, orden.iter().copied());
        }
        let referencia = todo(&mut c, &orden);
        if pantalla != referencia {
            let i = pantalla.iter().zip(&referencia).position(|(a, b)| a != b).unwrap();
            panic!("paso {paso}: difiere en ({}, {})", i % W as usize, i / W as usize);
        }
    }
    assert_eq!(c.ventana.to_vec(), ventana_antes, "la ventana nunca se escribió");
    assert_eq!(c.capas_dibujadas, dibujadas, "mover, rotar y escalar no redibuja ninguna capa");
}

#[test]
fn mover_un_widget_cuesta_lo_que_mide_no_la_pantalla() {
    let (w, h) = (1280, 800);
    let mut c = compositor(w, h, 64);
    let mut q = Cuadro::nuevo(1, 120, 36, 400, 300, Rgb::new(90, 90, 200));
    c.rasterizar_todo(&q, &paleta()).unwrap();
    c.tomar_danio(&q);
    let mut salida = vec![0u32; px_ventana(w, h)];
    let s = vista(&mut salida, w, h);
    c.px_armados = 0;
    for _ in 0..10 {
        q.af.centro_x = q.af.centro_x + Q64::de_entero(5);
        q.transformar(Q64(Q64::PI_2.0 / 10), Q64::UNO);
        let (antes, ahora) = c.tomar_danio(&q);
        c.componer(&s, antes, [&q].into_iter());
        c.componer(&s, ahora, [&q].into_iter());
    }
    let por_cuadro = c.px_armados / 10;
    let pantalla = w as u64 * h as u64;
    assert!(por_cuadro * 50 < pantalla, "{por_cuadro} píxeles por cuadro de {pantalla}");
}

#[test]
fn apagar_una_matriz_suelta_su_capa_y_deja_de_verse() {
    let mut c = compositor(W, H, 64);
    let mut q = Cuadro::nuevo(1, 40, 30, 100, 100, Rgb::new(200, 40, 40));
    c.rasterizar_todo(&q, &paleta()).unwrap();
    assert!(c.tiene_capa(1, id::SOMBRA) && c.tiene_capa(1, id::BRILLO));
    assert!(!c.tiene_capa(1, id::TRANSFORMACION), "la transformación no tiene píxeles");
    let libres = c.bloques_libres();
    q.activas = tabla_ids::ACTIVAS_CNC;
    c.rasterizar(&q, id::SOMBRA, &paleta()).unwrap();
    c.rasterizar(&q, id::BRILLO, &paleta()).unwrap();
    assert!(!c.tiene_capa(1, id::SOMBRA) && !c.tiene_capa(1, id::BRILLO));
    assert!(c.bloques_libres() > libres, "la capa apagada no ocupa bloques");
    // Con la CNC solo se ve el contenido: lejos del cuadro queda la ventana.
    let mut b = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut b, W, H), Rect::new(0, 0, W, H), [&q].into_iter());
    assert_eq!(b[(118 * W + 100) as usize], 0, "donde iba la sombra, la ventana (vacía)");
    c.quitar(1);
    assert_eq!(c.bloques_libres(), c.bloques_totales());
}

#[test]
fn el_bus_ordena_por_jerarquia_y_ciclo() {
    let mut c = compositor(W, H, 64);
    let q = Cuadro::nuevo(7, 40, 30, 100, 100, Rgb::new(200, 40, 40));
    c.rasterizar_todo(&q, &paleta()).unwrap();
    c.tomar_danio(&q);
    let bus = Bus::nuevo();
    let dibujadas = c.capas_dibujadas;
    let buscar = |i: u8| if i == 7 { Some(&q) } else { None };
    // Transformación: solo daño, sin dibujar nada.
    assert!(bus.publicar_cambio_capa(7, id::TRANSFORMACION));
    let mut zonas = Vec::new();
    c.atender(&bus, 1, &paleta(), buscar, |r| zonas.push(r)).unwrap();
    assert_eq!(zonas.len(), 2);
    assert_eq!(c.capas_dibujadas, dibujadas);
    // Brillo (ciclo 4) y contenido (ciclo 1) en la vuelta 1: el brillo espera.
    assert!(bus.publicar_cambio_capa(7, id::BRILLO));
    assert!(bus.publicar_cambio_capa(7, id::CONTENIDO));
    c.atender(&bus, 1, &paleta(), buscar, |_| {}).unwrap();
    assert_eq!(c.capas_dibujadas, dibujadas + 1, "solo el contenido");
    assert_eq!(c.pendientes(7), 1 << id::BRILLO, "el brillo no se perdió");
    for t in 2..4 {
        c.atender(&bus, t, &paleta(), buscar, |_| {}).unwrap();
        assert_eq!(c.pendientes(7), 1 << id::BRILLO);
    }
    c.atender(&bus, 4, &paleta(), buscar, |_| {}).unwrap();
    assert_eq!(c.pendientes(7), 0);
    assert_eq!(c.capas_dibujadas, dibujadas + 2);
}

#[test]
fn las_tablas_de_orden_salen_de_la_tabla_de_ids() {
    // z: de abajo hacia arriba, sin la transformación.
    let z: Vec<u8> = ORDEN_Z.0[..ORDEN_Z.1].to_vec();
    assert_eq!(z.len(), N_MATRICES - 1);
    assert_eq!(z[0], id::SOMBRA);
    assert!(!z.contains(&id::TRANSFORMACION));
    // Jerarquía: la transformación primero, todas una vez.
    assert_eq!(ORDEN_JERARQUIA[0], id::TRANSFORMACION);
    let mut vistos = [false; N_MATRICES];
    for &m in &ORDEN_JERARQUIA {
        assert!(!vistos[m as usize]);
        vistos[m as usize] = true;
    }
}

#[test]
fn ventanas_reales_rotadas_por_zonas_igual_que_todo() {
    use escritorio::contenido::{Contenido, CELDAS_BLOQUE};
    use escritorio::objeto::{ConContenido, ObjetoUniversal, RegistroObjetos};
    let mut c = compositor(W, H, 512);
    pintar_ventana(&mut c);
    let mut reg = RegistroObjetos::nuevo();
    let mut ct = Contenido::nuevo(Vec::leak(vec![0u32; CELDAS_BLOQUE * 4]));
    for (i, x) in [(10u8, 20), (11, 130)] {
        let mut v = ObjetoUniversal::ventana(i, Rect::new(x, 40, 150, 90), "Ventana");
        v.crear_capa(&mut ct, 1, 16, 16).unwrap();
        v.llenar_capa(&mut ct, 1, 0x004400);
        v.tomar_cambios(); // el estado inicial no es un cambio: se dibuja abajo
        assert!(reg.agregar(v));
    }
    let ct = &ct;
    // Cada uso arma su objeto con contenido (el préstamo dura solo esa llamada).
    fn con<'o, 'c>(objeto: &'o ObjetoUniversal, contenido: &'o Contenido<'c>) -> ConContenido<'o, 'c> {
        ConContenido { objeto, contenido }
    }
    for v in reg.iter() {
        c.rasterizar_todo(&con(v, ct), &paleta()).unwrap();
        c.tomar_danio(&con(v, ct));
    }
    let dibujadas = c.capas_dibujadas;
    let ventana_antes = c.ventana.to_vec();
    let mut pantalla = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut pantalla, W, H), Rect::new(0, 0, W, H), reg.iter().map(|o| con(o, ct)));
    let bus = Bus::nuevo();
    for paso in 0..40 {
        let v = reg.buscar_mut(10 + (paso % 2) as u8).unwrap();
        v.rotar(Q64(Q64::PI_2.0 / 7));
        v.mover(3, 1);
        if paso % 5 == 0 {
            v.escalar(Q64::de_fraccion(65536 + 6000, 65536));
        }
        // Avisos por el bus, como en la app: solo la transformación cambió.
        for o in reg.iter_mut() {
            let bits = o.tomar_cambios();
            for m in 0..N_MATRICES as u8 {
                if bits & (1 << m) != 0 {
                    assert!(bus.publicar_cambio_capa(o.id, m));
                }
            }
        }
        let mut zonas = Vec::new();
        c.atender(&bus, paso, &paleta(), |i| reg.buscar(i).map(|o| con(o, ct)), |r| zonas.push(r)).unwrap();
        for z in zonas {
            c.componer(&vista(&mut pantalla, W, H), z, reg.iter().map(|o| con(o, ct)));
        }
        let mut referencia = vec![0u32; px_ventana(W, H)];
        c.componer(&vista(&mut referencia, W, H), Rect::new(0, 0, W, H), reg.iter().map(|o| con(o, ct)));
        assert!(pantalla == referencia, "paso {paso}");
    }
    assert_eq!(c.capas_dibujadas, dibujadas, "rotar y mover ventanas no redibuja ninguna capa");
    assert_eq!(c.ventana.to_vec(), ventana_antes);
    // Las capas tienen algo: la ventana se ve (no quedó la ventana de abajo sola).
    assert!(pantalla != ventana_antes);
}

/// Píxeles «a medio camino» entre el fondo y el color del cuadro en la fila `y`: el borde
/// desdibujado. Nítido = 1 o 2; estirado = muchos más.
fn borroso_en_fila(px: &[u32], w: u32, y: u32, fondo: u32, color: u32) -> usize {
    let canal = |p: u32| (p >> 16) & 0xFF;
    let (f, c) = (canal(fondo), canal(color));
    let (lo, hi) = (f.min(c) + 8, f.max(c).saturating_sub(8));
    (0..w).filter(|&x| (lo..=hi).contains(&canal(px[(y * w + x) as usize]))).count()
}

#[test]
fn al_agrandarse_mucho_la_capa_se_vuelve_a_dibujar_nitida() {
    let mut c = compositor(W, H, 200);
    let fondo = Rgb::new(10, 10, 10);
    c.ventana().clear(fondo);
    let color = Rgb::new(250, 250, 250);
    let mut q = Cuadro::nuevo(3, 30, 20, 160, 100, color);
    q.activas = tabla_ids::ACTIVAS_CNC;
    c.rasterizar_todo(&q, &paleta()).unwrap();
    assert_eq!(c.densidad(3), Q64::UNO);
    let mut salida = vec![0u32; (W * H) as usize];
    let componer = |c: &mut Compositor, q: &Cuadro, salida: &mut [u32]| {
        let s = vista(salida, W, H);
        c.componer(&s, c.pantalla(), core::iter::once(q));
    };
    // Agrandado 3 veces: primero se ve la capa vieja estirada (borde desdibujado).
    q.transformar(Q64::CERO, Q64::de_entero(3));
    let buscar = |_: u8| Some(&q);
    c.aviso(3, id::TRANSFORMACION, buscar, |_| ());
    assert_eq!(c.densidad(3), Q64::de_entero(3), "pide redibujar a densidad 3");
    assert_ne!(c.pendientes(3), 0);
    componer(&mut c, &q, &mut salida);
    let f = c.formato.pack(fondo);
    let k = c.formato.pack(color);
    let estirado = borroso_en_fila(&salida, W, 100, f, k);
    // Cuando le toca, se redibuja: el borde queda nítido.
    for t in 0..64 {
        c.atender_pendientes(t, &paleta(), |_| Some(&q), |_| ()).unwrap();
    }
    assert_eq!(c.pendientes(3), 0);
    componer(&mut c, &q, &mut salida);
    let nitido = borroso_en_fila(&salida, W, 100, f, k);
    assert!(estirado >= 4 && nitido <= 2, "estirado {estirado} píxeles borrosos, redibujado {nitido}");
    // Un cambio chico (×3 → ×3,5) no redibuja; volver a ×1 sí (achicó mucho).
    q.transformar(Q64::CERO, Q64::de_fraccion(7, 2));
    c.aviso(3, id::TRANSFORMACION, |_| Some(&q), |_| ());
    assert_eq!((c.densidad(3), c.pendientes(3)), (Q64::de_entero(3), 0));
    q.transformar(Q64::CERO, Q64::UNO);
    c.aviso(3, id::TRANSFORMACION, |_| Some(&q), |_| ());
    assert_eq!(c.densidad(3), Q64::UNO);
}

#[test]
fn sin_bloques_para_tanta_densidad_se_dibuja_con_menos() {
    // 300 × 200 a densidad 8 no entra en 40 bloques; a 1 sí: se baja a la mitad hasta que entra.
    let mut c = compositor(W, H, 40);
    let mut q = Cuadro::nuevo(5, 300, 200, 160, 100, Rgb::new(200, 0, 0));
    q.activas = tabla_ids::ACTIVAS_CNC;
    q.transformar(Q64::CERO, Q64::de_entero(8));
    c.aviso(5, id::TRANSFORMACION, |_| Some(&q), |_| ());
    c.rasterizar(&q, id::CONTENIDO, &paleta()).unwrap();
    assert!(c.tiene_capa(5, id::CONTENIDO));
    assert!(c.bloques_libres() < 40);
    // Sin lugar ni a densidad 1: el error se dice.
    let grande = Cuadro::nuevo(6, 2000, 2000, 0, 0, Rgb::new(0, 0, 0));
    assert_eq!(c.rasterizar(&grande, id::CONTENIDO, &paleta()), Err(Error::SinBloques));
}

#[test]
fn en_un_plano_se_ve_igual_y_moverlo_no_dania_la_pantalla() {
    let mut c = compositor(W, H, 200);
    pintar_ventana(&mut c);
    let mut q = Cuadro::nuevo(7, 60, 40, 150, 90, Rgb::new(200, 80, 40));
    q.transformar(Q64::CERO, Q64::de_fraccion(3, 2));
    c.rasterizar_todo(&q, &paleta()).unwrap();
    // Lo que da el compositor mezclado en la pantalla.
    let mut pantalla = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut pantalla, W, H), c.pantalla(), core::iter::once(&q));
    // Aplanado en un «plano» y puesto encima de la ventana como lo hace la placa
    // (premultiplicado: color + fondo · (1 − opacidad)).
    let mut plano = vec![0xDEAD_BEEFu32; px_ventana(W, H)];
    let zona = c.aplanar(&q, &vista(&mut plano, W, H)).expect("sin giro va a un plano");
    let mut peor = 0;
    for y in 0..zona.h {
        for x in 0..zona.w {
            let p = plano[(y * W + x) as usize];
            let (sx, sy) = (zona.x as u32 + x, zona.y as u32 + y);
            let fondo = c.ventana[(sy * W + sx) as usize];
            let a = p >> 24;
            for o in [16, 8, 0] {
                let encima = ((p >> o) & 0xFF) + (((fondo >> o) & 0xFF) * (255 - a) + 127) / 255;
                let compuesto = (pantalla[(sy * W + sx) as usize] >> o) & 0xFF;
                peor = peor.max((encima.min(255) as i32 - compuesto as i32).abs());
            }
        }
    }
    assert!(peor <= 2, "diferencia {peor}");
    // Girado no va a un plano.
    let mut g = Cuadro::nuevo(8, 60, 40, 150, 90, Rgb::new(0, 0, 0));
    g.transformar(Q64::de_fraccion(1, 3), Q64::UNO);
    c.rasterizar_todo(&g, &paleta()).unwrap();
    assert!(c.aplanar(&g, &vista(&mut plano, W, H)).is_none());
    // En el plano: la pantalla no lo muestra y moverlo no la daña.
    c.poner_en_plano(7, true);
    assert!(c.tomar_plano_sucio(7), "recién subido, hay que aplanarlo");
    let mut sin = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut sin, W, H), c.pantalla(), core::iter::once(&q));
    assert_eq!(sin, c.ventana.to_vec(), "la pantalla queda como la ventana sola");
    q.af.centro_x = q.af.centro_x + Q64::de_entero(30);
    let mut danios = 0;
    c.aviso(7, id::TRANSFORMACION, |_| Some(&q), |_| danios += 1);
    assert_eq!(danios, 0);
    // Sus capas cambian: no daña la pantalla, pide volver a aplanarlo.
    c.aviso(7, id::CONTENIDO, |_| Some(&q), |_| ());
    for t in 0..64 {
        c.atender_pendientes(t, &paleta(), |_| Some(&q), |_| danios += 1).unwrap();
    }
    assert_eq!(danios, 0);
    assert!(c.tomar_plano_sucio(7));
    c.poner_en_plano(7, false);
    assert!(!c.esta_en_plano(7));
}

#[test]
fn un_id_fuera_de_la_tabla_no_pisa_al_ultimo() {
    let mut c = compositor(320, 200, 16);
    let ultimo = Cuadro::nuevo((MAX_IDS - 1) as u8, 40, 30, 50, 50, Rgb::new(200, 0, 0));
    let afuera = Cuadro::nuevo(MAX_IDS as u8 + 10, 40, 30, 200, 120, Rgb::new(0, 200, 0));
    c.tomar_danio(&ultimo);
    c.tomar_danio(&afuera);
    let (antes, _) = c.tomar_danio(&ultimo);
    assert_eq!(antes, c.area(&ultimo), "lo guardado del último sigue siendo suyo");
}

/// ¿Iguales, con a lo sumo `tol` de diferencia por canal?
fn casi(a: u32, b: u32, tol: u32) -> bool {
    (0..3).all(|k| ((a >> (8 * k)) & 0xFF).abs_diff((b >> (8 * k)) & 0xFF) <= tol)
}

/// Unos widgets del catálogo: un botón, una casilla marcada, un campo con texto y un
/// deslizador, en (x, y).
fn del_catalogo_en(x: i64, y: i64) -> rustgraph_logica::Relaciones<4, 0> {
    use rustgraph_catalogo::widget;
    use rustgraph_logica::Lugar;
    let q = Q64::de_entero;
    let mut r = rustgraph_logica::Relaciones::nueva();
    r.agregar(widget::BOTON, "Correr", Lugar::En([q(x), q(y), q(110), q(36)]), "").unwrap();
    r.agregar(widget::CASILLA, "Refrigerante", Lugar::En([q(x), q(y + 46), q(160), q(24)]), "").unwrap();
    r.valor(Q64::UNO).unwrap();
    r.agregar(widget::LINEA, "Buscar", Lugar::En([q(x + 130), q(y), q(150), q(34)]), "").unwrap();
    r.agregar(widget::DESLIZADOR, "Avance", Lugar::En([q(x + 130), q(y + 46), q(150), q(40)]), "").unwrap();
    r
}

fn app_catalogo() -> rustgraph_logica::Aplicacion<'static> {
    rustgraph_logica::Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [Q64::de_entero(W as i64), Q64::de_entero(H as i64)] }
}

/// Un widget del catálogo en el compositor, sin transformar, da los mismos píxeles que su
/// dibujo directo sobre la misma ventana.
#[test]
fn del_catalogo_sin_transformar_queda_igual_que_dibujado_directo() {
    use rustgraph_interfaz::capas::{dibujar_todos, SinRenglones};
    use rustgraph_logica::{Director, TensorWidget};
    let r = del_catalogo_en(20, 30);
    let mut d = Director::cargar(&r, &app_catalogo(), core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
    d.poner_texto(2, "cajón").unwrap();
    let mut c = compositor(W, H, 512);
    pintar_ventana(&mut c);
    let ws: Vec<DelCatalogo<_, 4, 0>> = (0..4).map(|e| DelCatalogo { director: &d, e, textos: &[], renglones: &SinRenglones }).collect();
    for w in &ws {
        c.rasterizar_todo(w, &paleta()).unwrap();
    }
    let mut salida = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut salida, W, H), Rect::new(0, 0, W, H), ws.iter());
    let mut esperado = c.ventana.to_vec();
    dibujar_todos(&vista(&mut esperado, W, H), &paleta(), &d, &[]);
    // En los bordes suavizados (un píxel a medias), sacar la opacidad del dibujo sobre negro y
    // sobre blanco redondea: a lo sumo 1 por canal. Lo demás, igual.
    assert!(salida != c.ventana.to_vec(), "se ve algo");
    for i in 0..(W * H) as usize {
        assert!(casi(salida[i], esperado[i], 1), "({}, {}): {:06x} contra {:06x}", i as u32 % W, i as u32 / W, salida[i] & 0xFF_FFFF, esperado[i] & 0xFF_FFFF);
    }
}

/// Girado y agrandado por su capa 0: se ve girado (donde lo toca el ratón), sin volver a
/// dibujar su capa; el dibujo directo no lo dibuja (es del compositor) y uno solo corrido lo
/// dibuja corrido, igual que declarado en el lugar nuevo.
#[test]
fn del_catalogo_girado_lo_pone_el_compositor_sin_redibujar() {
    use motor::q64::{Cuaternion, Vector3};
    use rustgraph_interfaz::capas::{dibujar_todos, SinRenglones};
    use rustgraph_logica::{Director, Entrada, Suceso, TensorWidget};
    let r = del_catalogo_en(20, 30);
    let mut d = Director::cargar(&r, &app_catalogo(), core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
    let mut c = compositor(W, H, 512);
    pintar_ventana(&mut c);
    fn boton<'a>(d: &'a Director<'a, [TensorWidget; 4], 4, 0>) -> DelCatalogo<'a, [TensorWidget; 4], 4, 0> {
        DelCatalogo { director: d, e: 0, textos: &[], renglones: &SinRenglones }
    }
    c.rasterizar_todo(&boton(&d), &paleta()).unwrap();
    let dibujadas = c.capas_dibujadas;
    let ventana = c.ventana.to_vec();
    // El botón (20..130, 30..66, centro en 75, 48) girado 90°: de 57 a 93 a lo ancho y de -7 a
    // 103 a lo alto.
    let giro = Cuaternion::desde_eje_angulo(Vector3::new(Q64::CERO, Q64::CERO, Q64::UNO), Q64::PI_2);
    assert!(d.transformar(0, (Q64::CERO, Q64::CERO), giro, Q64::UNO));
    let mut salida = vec![0u32; px_ventana(W, H)];
    c.componer(&vista(&mut salida, W, H), Rect::new(0, 0, W, H), [boton(&d)].into_iter());
    assert_eq!(c.capas_dibujadas, dibujadas, "girarlo no lo vuelve a dibujar");
    let px = |b: &[u32], x: u32, y: u32| b[(y * W + x) as usize] & 0xFF_FFFF;
    // Cada píxel de adentro del botón girado es el del botón sin girar que le toca: girar 90°
    // alrededor de (75, 48) lleva el punto (lx, ly) a (75 + 48 − 1 − ly, lx − 75 + 48).
    let mut sin_girar = ventana.clone();
    rustgraph_interfaz::capas::dibujar(&vista(&mut sin_girar, W, H), &paleta(), &{
        let mut d0 = Director::cargar(&r, &app_catalogo(), core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
        d0.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0);
        d0
    }, 0, &[]);
    for ly in 34..62u32 {
        for lx in 27..126u32 {
            let (x, y) = (75 + 48 - 1 - ly, lx + 48 - 75);
            assert!(casi(salida[(y * W + x) as usize], sin_girar[(ly * W + lx) as usize], 2), "({lx}, {ly}) → ({x}, {y})");
        }
    }
    assert_eq!(px(&salida, 25, 48), px(&ventana, 25, 48), "a la izquierda ya no está");
    // Donde se ve (arriba, donde no hay otro), el ratón lo toca.
    d.vuelta(&Entrada::en(75, 10, Suceso::Movio), 0);
    assert_ne!(d.tensor(0).unwrap().bits(rustgraph_logica::tensor::c0::ESTADO) & rustgraph_logica::tensor::estado::ENCIMA, 0);
    // El dibujo directo no dibuja lo girado.
    let mut directo = ventana.clone();
    dibujar_todos(&vista(&mut directo, W, H), &paleta(), &d, &[]);
    assert_eq!(px(&directo, 75, 10), px(&ventana, 75, 10));
    // Solo corrido (40, 100): el dibujo directo lo dibuja corrido, igual que declarado ahí.
    assert!(d.transformar(0, (Q64::de_entero(40), Q64::de_entero(100)), Cuaternion::IDENTIDAD, Q64::UNO));
    // El puntero se va (estaba encima del girado).
    d.vuelta(&Entrada::en(0, 0, Suceso::Movio), 0);
    let mut corrido = ventana.clone();
    dibujar_todos(&vista(&mut corrido, W, H), &paleta(), &d, &[]);
    let r2 = del_catalogo_en(60, 130);
    let mut d2 = Director::cargar(&r2, &app_catalogo(), core::array::from_fn::<_, 4, _>(|_| TensorWidget::nuevo())).unwrap();
    d2.vuelta(&Entrada::en(0, 0, Suceso::Nada), 0);
    let mut alla = ventana.clone();
    let s = vista(&mut alla, W, H);
    rustgraph_interfaz::capas::dibujar(&s, &paleta(), &d2, 0, &[]);
    for e in 1..4 {
        rustgraph_interfaz::capas::dibujar(&vista(&mut alla, W, H), &paleta(), &d, e, &[]);
    }
    assert!(corrido == alla, "corrido = declarado en el lugar nuevo");
}
