//! La familia «mostrar datos»: el gráfico que corre, leído del tensor (su rango, su último
//! valor, sus ojos) y de la serie que le da quien lo dibuja (los valores de antes).
//!
//! ```text
//!  ┌ vibración ─────────────────────── 2,22 ┐
//!  │ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ │
//!  │        ╱╲      ╱╲╱╲            ╱╲  ●  │   ← el más nuevo, a la derecha
//!  │ ─ ─ ╱─ ─╲─ ─╱─ ─ ─ ─╲─ ─ ─╱╲─╱─ ─╲╱─ │
//!  │ ╲╱╱░░░░░░╲╱░░░░░░░░░░╲░░░╱░░╲░░░░░░░ │   ← el velo bajo la línea (Brillo)
//!  └───────────────────────────────────────┘
//! ```
//!
//! La serie es un anillo: guarda hasta `puntos.len()` valores y el más viejo se pisa. El
//! gráfico reparte todo el anillo a lo ancho, así cada valor nuevo corre la línea a la izquierda.

use motor::q64::Q64;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_catalogo::capa;
use rustgraph_logica::tensor::c0;
use rustgraph_logica::{Dir, Director, TensorWidget};
use rustgraph_logica::tensor::MAX_PARTES;
use rustgraph_render::{Arco, Rgb, Rumbo, Surface};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, i64_a_dec, Fuente};

/// Dieciseisavos de píxel por píxel.
const D: i64 = 16;

/// Los valores de antes de un gráfico: un anillo de `puntos.len()` lugares, con `n` llenos desde
/// `primero` (el más viejo).
#[derive(Copy, Clone, Debug)]
pub struct Serie<'a> {
    pub puntos: &'a [Q64],
    pub primero: usize,
    pub n: usize,
}

impl Serie<'_> {
    /// Cuántos valores tiene.
    pub fn len(&self) -> usize {
        self.n.min(self.puntos.len())
    }

    /// ¿No tiene ninguno?
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// El valor que llegó `atras` lugares antes del último (0 = el último).
    pub fn de_atras(&self, atras: usize) -> Option<Q64> {
        let n = self.len();
        if atras >= n {
            return None;
        }
        let i = (self.primero + n - 1 - atras) % self.puntos.len();
        Some(self.puntos[i])
    }
}

/// Un anillo de valores: guarda los últimos `memoria.len()` y pisa el más viejo. Es lo que usa
/// la puerta de entrada para cada gráfico; la memoria la da quien llama.
pub struct Anillo<'a> {
    memoria: &'a mut [Q64],
    primero: usize,
    n: usize,
}

impl<'a> Anillo<'a> {
    /// Un anillo vacío sobre `memoria`.
    pub fn nuevo(memoria: &'a mut [Q64]) -> Anillo<'a> {
        Anillo { memoria, primero: 0, n: 0 }
    }

    /// Suma un valor; si está lleno, pisa el más viejo. Sin memoria no guarda nada: `false`.
    pub fn sumar(&mut self, v: Q64) -> bool {
        let cap = self.memoria.len();
        if cap == 0 {
            return false;
        }
        if self.n < cap {
            self.memoria[(self.primero + self.n) % cap] = v;
            self.n += 1;
        } else {
            self.memoria[self.primero] = v;
            self.primero = (self.primero + 1) % cap;
        }
        true
    }

    /// Lo que guarda, para dibujar.
    pub fn serie(&self) -> Serie<'_> {
        Serie { puntos: self.memoria, primero: self.primero, n: self.n }
    }
}

/// Las rayas de fondo del gráfico: cada cuarto del rango.
pub const RAYAS_GRAFICO: i64 = 4;
/// Lo que deja arriba para la etiqueta y el número.
const ARRIBA: i32 = 26;

/// El gráfico que corre de la entidad `e`, con su `serie` (los valores de antes, el último a
/// la derecha): la cara, las rayas, el velo bajo la línea (Brillo), la línea del acento con un
/// punto en el último valor, la etiqueta arriba a la izquierda y el número arriba a la derecha.
pub fn dibujar_grafico<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str], serie: Option<Serie>)
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    if !t.visible() || r.w < 24 || r.h < ARRIBA as u32 + 16 {
        return;
    }
    let (contenido, brillo) = (t.encendida(capa::CONTENIDO), t.encendida(capa::BRILLO));
    // La zona de la línea, adentro de la cara.
    let zona = Rect::new(r.x + 8, r.y + ARRIBA, r.w - 16, r.h - ARRIBA as u32 - 8);
    let (min, max) = t.rango();
    // Dónde cae, en dieciseisavos, el valor que llegó `atras` lugares antes del último.
    let cap = serie.map(|s| s.puntos.len()).unwrap_or(0).max(2) as i64;
    let derecha = (zona.x as i64 + zona.w as i64 - 1) * D + D / 2;
    let abajo = (zona.y as i64 + zona.h as i64 - 1) * D + D / 2;
    let ancho = (zona.w as i64 - 1) * D;
    let alto = (zona.h as i64 - 1) * D;
    let punto = |atras: usize, v: Q64| -> (i32, i32) {
        let f = if max.0 > min.0 { Q64::UNO.mul_div(Q64(v.0.clamp(min.0, max.0)) - min, max - min) } else { Q64::CERO };
        let px = derecha - ancho * atras as i64 / (cap - 1);
        let py = abajo - Q64::de_entero(alto).mul(f).piso();
        (px as i32, py as i32)
    };
    if contenido {
        s.fill_rounded_rect(r, 6, mezclar(p.texto, p.vista, 14));
        // Las rayas: un velo del texto, finito, en cada cuarto.
        for k in 1..RAYAS_GRAFICO {
            let yk = zona.y + (zona.h as i64 * k / RAYAS_GRAFICO) as i32;
            s.velar(Rect::new(zona.x, yk, zona.w, 1), p.texto, 18);
        }
    }
    let n = serie.map(|s| s.len()).unwrap_or(0);
    if let (Some(serie), true) = (serie, n > 0) {
        // Capa 5, Brillo: el velo bajo la línea, columna por columna (cada columna una sola
        // vez: de la x de un punto hasta antes de la del siguiente).
        if brillo {
            let fondo = zona.y + zona.h as i32;
            for a in (1..n).rev() {
                let (Some(va), Some(vb)) = (serie.de_atras(a), serie.de_atras(a - 1)) else { continue };
                let (p0, p1) = (punto(a, va), punto(a - 1, vb));
                let (x0, x1) = (p0.0 as i64 / D, p1.0 as i64 / D);
                for xc in x0..x1.max(x0 + 1) {
                    let yc = if x1 > x0 { p0.1 as i64 + (p1.1 - p0.1) as i64 * (xc - x0) / (x1 - x0) } else { p1.1 as i64 } / D;
                    let yc = (yc as i32).clamp(zona.y, fondo);
                    s.velar(Rect::new(xc as i32, yc, 1, (fondo - yc) as u32), p.acento, 40);
                }
            }
        }
        // Capa 1, Contenido: la línea y el punto del último valor.
        if contenido {
            for a in (1..n).rev() {
                let (Some(va), Some(vb)) = (serie.de_atras(a), serie.de_atras(a - 1)) else { continue };
                s.trazo(punto(a, va), punto(a - 1, vb), 2 * D as i32, p.acento, 255);
            }
            if let Some(v) = serie.de_atras(0) {
                s.disco(punto(0, v), 4 * D as i32, p.acento, 255);
                s.disco(punto(0, v), 2 * D as i32, p.texto, 255);
            }
        }
    }
    if !contenido {
        return;
    }
    // La etiqueta y el número de ahora (o el texto de la app).
    if let Some(etiqueta) = d.etiqueta(e).filter(|x| !x.is_empty()) {
        dibujar_texto_con(s, r.x + 8, r.y + 6, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
    }
    let mut buf = [0u8; 24];
    let numero = match d.titulo(e, textos) {
        Some(propio) => propio,
        None => {
            let k = i64_a_dec(t.valor().piso(), &mut buf);
            core::str::from_utf8(&buf[..k]).unwrap_or("")
        }
    };
    let f = &Fuente::NEGRITA;
    let wn = ancho_texto_con(numero, f) as i32;
    dibujar_texto_con(s, r.x + r.w as i32 - 8 - wn, r.y + 4, numero, f, p.texto);
}

// ── La dona ─────────────────────────────────────────────────────────────────

/// El color de la porción `k`: el acento, el texto y sus mezclas (naranja y grises).
pub const fn color_parte(p: &Paleta, k: usize) -> Rgb {
    match k % MAX_PARTES {
        0 => p.acento,
        1 => p.texto,
        2 => mezclar(p.acento, p.vista, 120),
        3 => p.texto_tenue,
        4 => mezclar(p.acento, p.texto, 128),
        _ => mezclar(p.texto, p.vista, 60),
    }
}

/// El hueco entre dos porciones: grado y medio, a cada lado.
fn hueco() -> Q64 {
    Q64::PI.div_entero(120)
}

/// `v` sobre `total`, en por ciento redondeado.
fn por_ciento(v: Q64, total: Q64) -> i64 {
    if total.0 <= 0 {
        return 0;
    }
    let x = Q64::de_entero(100).mul_div(v, total);
    Q64(x.0 + Q64::UNO.0 / 2).piso()
}

/// Lo alto de cada renglón de los nombres.
const RENGLON_DONA: i32 = 24;

/// La dona de la entidad `e`: el anillo partido en sus porciones (cada una del color de su
/// lugar, con un hueco finito entre una y otra; arranca arriba y va a favor del reloj); en el
/// medio, el por ciento de la más grande (o el texto de la app, `titulo_de`) con su nombre; y al
/// lado, si entra, cada nombre con su color y su por ciento.
pub fn dibujar_dona<S, const R: usize, const O: usize>(s: &Surface, p: &Paleta, d: &Director<S, R, O>, e: u8, textos: &[&str])
where
    S: AsRef<[TensorWidget]> + AsMut<[TensorWidget]>,
{
    let Some(t) = d.tensor(e) else { return };
    let [x, y, w, h] = t.rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso());
    let r = Rect::new(x as i32, y as i32, w.max(0) as u32, h.max(0) as u32);
    if !t.visible() || !t.encendida(capa::CONTENIDO) {
        return;
    }
    let lado = (r.w.min(r.h)) as i32;
    if lado < 24 {
        return;
    }
    let n = d.cuantas_opciones(e).min(MAX_PARTES);
    let mut total = Q64::CERO;
    let mut con_algo = 0;
    for k in 0..n {
        total = total + t.parte(k);
        con_algo += (t.parte(k).0 > 0) as usize;
    }
    let centro = (r.x * 16 + lado * 8, r.y * 16 + r.h as i32 * 8);
    let fuera = (lado / 2 - 2) * 16;
    let grueso = (lado / 5).max(6) * 16;
    let todo = Arco {
        centro,
        dentro: fuera - grueso,
        fuera,
        desde: Rumbo::de_angulo(Q64::PI_2.mul(Q64::de_entero(3))),
        hasta: Rumbo::de_angulo(Q64::PI_2.mul(Q64::de_entero(3))),
        largo: true,
        puntas_redondas: false,
    };
    if total.0 <= 0 {
        // Sin nada todavía: el anillo apagado.
        s.arco(&todo, mezclar(p.texto, p.vista, 30), 255);
    } else {
        // Cada porción, desde arriba (270°) y a favor del reloj.
        let mut desde = Q64::PI_2.mul(Q64::de_entero(3));
        for k in 0..n {
            let v = t.parte(k);
            if v.0 <= 0 {
                continue;
            }
            let barrido = Q64::TAU.mul_div(v, total);
            let g = if con_algo > 1 { Q64(hueco().0.min(barrido.0 / 4)) } else { Q64::CERO };
            let parte = Arco {
                desde: Rumbo::de_angulo(desde + g),
                hasta: Rumbo::de_angulo(desde + barrido - g),
                largo: (barrido - g - g).0 > Q64::PI.0,
                ..todo
            };
            s.arco(&parte, color_parte(p, k), 255);
            desde = desde + barrido;
        }
    }
    // En el medio: el por ciento de la más grande (o el texto de la app) y su nombre (la
    // primera si son iguales).
    let (cx, cy) = (centro.0 / 16, centro.1 / 16);
    let mayor = (0..n).fold(0, |m, k| if t.parte(k).0 > t.parte(m).0 { k } else { m });
    let mut buf = [0u8; 24];
    let medio = match d.titulo(e, textos) {
        Some(propio) => propio,
        None => {
            let k = i64_a_dec(por_ciento(t.parte(mayor), total), &mut buf[..20]);
            buf[k] = b' ';
            buf[k + 1] = b'%';
            core::str::from_utf8(&buf[..k + 2]).unwrap_or("")
        }
    };
    let letra = if lado >= 110 { Fuente::TITULO } else { Fuente::NEGRITA };
    let wm = ancho_texto_con(medio, &letra) as i32;
    let alto_medio = letra.alto as i32;
    let nombre = d.texto_opcion(e, mayor).unwrap_or("");
    let con_nombre = !nombre.is_empty() && lado >= 90;
    let arriba = cy - (alto_medio + if con_nombre { 16 } else { 0 }) / 2;
    dibujar_texto_con(s, cx - wm / 2, arriba, medio, &letra, p.texto);
    if con_nombre {
        let f = &Fuente::PEQUENA;
        let wn = ancho_texto_con(nombre, f) as i32;
        dibujar_texto_con(s, cx - wn / 2, arriba + alto_medio, nombre, f, p.texto_tenue);
    }
    // Al lado, si entra: el título, y cada nombre con su color y su por ciento.
    let x0 = r.x + lado + 16;
    let derecha = r.x + r.w as i32;
    if derecha - x0 < 80 {
        return;
    }
    let etiqueta = d.etiqueta(e).filter(|x| !x.is_empty());
    let renglones = n as i32 + etiqueta.is_some() as i32;
    let mut yk = cy - renglones * RENGLON_DONA / 2;
    if let Some(etiqueta) = etiqueta {
        dibujar_texto_con(s, x0, yk + 4, etiqueta, &Fuente::PEQUENA, p.texto_tenue);
        yk += RENGLON_DONA;
    }
    for k in 0..n {
        let f = &Fuente::NORMAL;
        s.fill_rounded_rect(Rect::new(x0, yk + 6, 10, 10), 3, color_parte(p, k));
        dibujar_texto_con(s, x0 + 18, yk + 2, d.texto_opcion(e, k).unwrap_or(""), f, p.texto);
        let mut b = [0u8; 24];
        let c = i64_a_dec(por_ciento(t.parte(k), total), &mut b[..20]);
        b[c] = b' ';
        b[c + 1] = b'%';
        let pc = core::str::from_utf8(&b[..c + 2]).unwrap_or("");
        let wp = ancho_texto_con(pc, f) as i32;
        dibujar_texto_con(s, derecha - wp, yk + 2, pc, f, p.texto_tenue);
        yk += RENGLON_DONA;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capas::{dibujar_todos, dibujar_todos_con, Renglones};
    use rustgraph_catalogo::widget;
    use rustgraph_logica::{Aplicacion, Lugar, Relaciones};
    use rustgraph_render::Rgb;
    extern crate std;
    use std::vec::Vec;

    fn q(n: i64) -> Q64 {
        Q64::de_entero(n)
    }

    const ANCHO: u32 = 300;
    const ALTO: u32 = 160;

    /// Da la serie de la entidad 0.
    struct ConSerie<'a>(Serie<'a>);

    impl Renglones for ConSerie<'_> {
        fn texto(&self, _e: u8, _k: usize) -> &str {
            ""
        }
        fn serie(&self, e: u8) -> Option<Serie<'_>> {
            (e == 0).then_some(self.0)
        }
    }

    /// El gráfico en (20, 20, 260, 120) con estos valores (el último es su valor).
    fn pintar(valores: &[i64], brillo: bool, capacidad: usize) -> Vec<u32> {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::GRAFICO, "vibración", Lugar::En([q(20), q(20), q(260), q(120)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        if let Some(&v) = valores.last() {
            assert!(d.poner_valor(0, q(v)));
        }
        if !brillo {
            assert!(d.encender(0, capa::BRILLO, false));
        }
        let mut memoria = std::vec![Q64::CERO; capacidad];
        let mut anillo = Anillo::nuevo(&mut memoria);
        for &v in valores {
            assert!(anillo.sumar(q(v)));
        }
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos_con(&s, &p, &d, &[], &ConSerie(anillo.serie()));
        px
    }

    fn es(px: &[u32], x: u32, y: u32, c: Rgb) -> bool {
        px[(y * ANCHO + x) as usize] == ((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
    }

    #[test]
    fn el_anillo_pisa_el_mas_viejo() {
        let mut m = [Q64::CERO; 3];
        let mut a = Anillo::nuevo(&mut m);
        for v in 1..=5 {
            assert!(a.sumar(q(v)));
        }
        let s = a.serie();
        assert_eq!(s.len(), 3);
        assert_eq!(s.de_atras(0), Some(q(5)));
        assert_eq!(s.de_atras(2), Some(q(3)));
        assert_eq!(s.de_atras(3), None);
        let mut nada: [Q64; 0] = [];
        assert!(!Anillo::nuevo(&mut nada).sumar(q(1)), "sin memoria no guarda y lo dice");
    }

    #[test]
    fn la_linea_va_por_los_valores_y_el_ultimo_a_la_derecha() {
        let p = Paleta::oscura();
        // Cinco lugares en el anillo, todos llenos en 50: la línea, derecha, a la mitad.
        // La zona: x de 28 a 271, y de 46 a 131; la mitad de alto, y = 88,5.
        let px = pintar(&[50, 50, 50, 50, 50], true, 5);
        assert!(es(&px, 150, 88, p.acento), "la línea en el medio");
        assert!(!es(&px, 150, 70, p.acento), "arriba de la línea no");
        // El velo (Brillo) tiñe debajo de la línea, no arriba.
        let cara = mezclar(p.texto, p.vista, 14);
        assert!(!es(&px, 150, 120, cara), "debajo, el velo");
        assert!(es(&px, 150, 60, cara), "arriba, la cara");
        let sin = pintar(&[50, 50, 50, 50, 50], false, 5);
        assert!(es(&sin, 150, 120, cara), "sin brillo, sin velo");
        // Un valor solo: el punto a la derecha, nada a la izquierda.
        let uno = pintar(&[100], true, 5);
        assert!(es(&uno, 271, 46, p.texto) || es(&uno, 270, 47, p.texto), "el punto del último, arriba a la derecha");
        assert!(!(28..200).any(|x| es(&uno, x, 46, p.acento)), "nada más a la izquierda");
    }

    #[test]
    fn corre_a_la_izquierda_al_llegar_un_valor() {
        // Con tres lugares: 0, 0, 100 tiene la subida a la derecha; con uno más (0, 100, 0), la
        // subida pasa a la mitad.
        let a = pintar(&[0, 0, 100], false, 3);
        let b = pintar(&[0, 0, 100, 0], false, 3);
        let p = Paleta::oscura();
        // Los tres puntos caen en x = 28, 150 y 271; abajo es y = 131 y arriba y = 46.
        let medio_izquierda = (89, 88);
        assert!(!es(&a, medio_izquierda.0, medio_izquierda.1, p.acento), "antes: a la izquierda, la línea va abajo");
        assert!(es(&a, 210, 88, p.acento), "antes: la subida a la derecha");
        assert!(es(&b, medio_izquierda.0, medio_izquierda.1, p.acento), "después: la subida pasó a la izquierda");
        assert!(es(&b, 150, 46, p.acento), "después: la punta en el medio");
    }

    /// La dona en (20, 20, 280, 120) con tres porciones que valen esto.
    fn pintar_dona(partes: [i64; 3]) -> Vec<u32> {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 3> = Relaciones::nueva();
        r.agregar(widget::DONA, "Tiempo", Lugar::En([q(20), q(20), q(280), q(120)]), "").unwrap();
        for (n, v) in [("Cortando", "a"), ("Moviéndose", "b"), ("Parada", "c")] {
            r.opcion(rustgraph_logica::Opcion::parte(n, v)).unwrap();
        }
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(400), q(200)] };
        let mut d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        for (k, v) in partes.into_iter().enumerate() {
            assert!(d.poner_parte(0, k, q(v)));
        }
        assert!(!d.poner_parte(0, 3, q(1)), "no tiene cuarta porción");
        assert!(!d.poner_parte(0, 0, q(-1)), "una porción no es negativa");
        let mut px = std::vec![0u32; (400 * 200) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 400, 200, 400, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos(&s, &p, &d, &[]);
        px
    }

    fn color(px: &[u32], x: u32, y: u32) -> u32 {
        px[(y * 400 + x) as usize] & 0xff_ffff
    }

    fn rgb(c: Rgb) -> u32 {
        (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32
    }

    #[test]
    fn la_dona_reparte_el_anillo() {
        let p = Paleta::oscura();
        // Lado 120: centro (80, 80), radio del medio 58 − 12 = 46. Arranca arriba y gira a
        // favor del reloj: con la mitad, un cuarto y un cuarto, la primera va de arriba a abajo
        // por la derecha, la segunda abajo a la izquierda y la tercera arriba a la izquierda.
        let px = pintar_dona([2, 1, 1]);
        assert_eq!(color(&px, 80 + 46, 80), rgb(color_parte(&p, 0)), "la derecha, de la primera");
        assert_eq!(color(&px, 80 - 33, 80 + 33), rgb(color_parte(&p, 1)), "abajo a la izquierda, la segunda");
        assert_eq!(color(&px, 80 - 33, 80 - 33), rgb(color_parte(&p, 2)), "arriba a la izquierda, la tercera");
        // Una sola con algo: el anillo entero de su color, sin huecos.
        let sola = pintar_dona([0, 5, 0]);
        assert_eq!(color(&sola, 80, 80 - 46), rgb(color_parte(&p, 1)), "arriba, sin hueco");
        assert_eq!(color(&sola, 80 + 46, 80), rgb(color_parte(&p, 1)));
        // Todo en cero: el anillo apagado.
        let nada = pintar_dona([0, 0, 0]);
        assert_eq!(color(&nada, 80 + 46, 80), rgb(mezclar(p.texto, p.vista, 30)));
        // El hueco entre porciones: arriba, donde empieza la primera, queda el fondo.
        assert_eq!(color(&px, 80, 80 - 46), rgb(p.fondo), "el hueco de arriba");
    }

    #[test]
    fn el_por_ciento_se_redondea() {
        assert_eq!(por_ciento(q(1), q(3)), 33);
        assert_eq!(por_ciento(q(2), q(3)), 67);
        assert_eq!(por_ciento(q(1), q(0)), 0);
    }

    #[test]
    fn una_parte_solo_va_en_la_dona() {
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::MENU, "Archivo", Lugar::En([q(0), q(0), q(100), q(30)]), "").unwrap();
        assert_eq!(r.opcion(rustgraph_logica::Opcion::parte("x", "x")), Err(rustgraph_logica::ErrorRelacion::NoLlevaValor));
    }

    #[test]
    fn sin_serie_queda_la_cara_y_el_numero() {
        let p = Paleta::oscura();
        let mut r: Relaciones<1, 1> = Relaciones::nueva();
        r.agregar(widget::GRAFICO, "vibración", Lugar::En([q(20), q(20), q(260), q(120)]), "").unwrap();
        let app = Aplicacion { funciones: &[], condiciones: &[], textos: &[], paneles: &[], pantalla: [q(ANCHO as i64), q(ALTO as i64)] };
        let d = Director::cargar(&r, &app, [TensorWidget::nuevo()]).unwrap();
        let mut px = std::vec![0u32; (ANCHO * ALTO) as usize];
        // SAFETY: `px` vive toda la prueba.
        let s = unsafe { Surface::new(px.as_mut_ptr(), ANCHO, ALTO, ANCHO, 16, 8, 0) };
        s.clear(p.fondo);
        dibujar_todos(&s, &p, &d, &[]);
        assert!(es(&px, 150, 88, mezclar(p.texto, p.vista, 14)), "la cara, sin línea");
    }
}
