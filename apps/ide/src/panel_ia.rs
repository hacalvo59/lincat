//! **El panel de la IA** (abajo, junto a la terminal): la pregunta y la conversación. Las
//! opciones (preguntar o parar, explicar o revisar el código, insertar el de la respuesta,
//! empezar de nuevo, cambiar de modelo) no ocupan lugar: aparecen en una caja al acercar el
//! ratón al borde derecho y se esconden al salir. La caja está **declarada** ([`CAJA_IA`]): el
//! director de RustGraph la lleva sola y devuelve qué función correr (La norma, 7 bis). El texto se ajusta al ancho; los bloques de código (entre ```) van
//! en letra de ancho fijo sobre un fondo apenas distinto. Mientras llega la respuesta, la vista la
//! sigue (salvo que se suba con la rueda).

use crate::conversacion::Conversacion;
use crate::ia::Rol;
use bus::Evento;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use motor::q64::Q64;
use motor::Point2D;
use rustgraph_catalogo::widget;
use rustgraph_logica::director::medida;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, x_columna, Fuente};

/// Alto de cada renglón de la conversación.
pub const ALTO_RENGLON: i32 = 20;
const MARGEN: i32 = 10;

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionIa {
    /// Mandar la pregunta escrita.
    Preguntar,
    /// Explicar lo elegido en el editor (o el archivo).
    Explicar,
    /// Revisar lo elegido según la norma de LINCAT.
    Revisar,
    /// Poner el último código de la respuesta en el editor.
    Insertar,
    /// Empezar una conversación nueva.
    Nueva,
    /// Cortar la respuesta que está llegando.
    Parar,
    /// Pasar al modelo siguiente.
    Modelo,
}

/// Un renglón ya ajustado de la conversación.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Renglon<'a> {
    pub texto: &'a str,
    pub rol: Rol,
    pub codigo: bool,
}

/// Corta `t` en renglones que entran en `ancho` (por palabras; si una sola no entra, por
/// letras).
fn partir<'a>(t: &'a str, ancho: i32, mide: &dyn Fn(&str) -> i32, f: &mut dyn FnMut(&'a str)) {
    if t.is_empty() {
        f(t);
        return;
    }
    let mut resto = t;
    while !resto.is_empty() {
        if mide(resto) <= ancho {
            f(resto);
            return;
        }
        // El corte más largo que entra: en un espacio si hay, si no en una letra.
        let mut corte = 0;
        let mut ultimo_espacio = None;
        for (i, c) in resto.char_indices() {
            // En un espacio se puede cortar si lo de antes entra (el espacio no hace falta que
            // entre).
            if c == ' ' {
                if mide(&resto[..i]) > ancho {
                    break;
                }
                ultimo_espacio = Some(i + 1);
                continue;
            }
            let fin = i + c.len_utf8();
            if mide(&resto[..fin]) > ancho {
                break;
            }
            corte = fin;
        }
        let corte = match ultimo_espacio {
            Some(e) if e > 0 => e,
            _ => corte.max(resto.chars().next().map_or(1, char::len_utf8)),
        };
        f(resto[..corte].trim_end());
        resto = &resto[corte..];
    }
}

/// Recorre los renglones de la conversación ajustados a `ancho`, con un renglón vacío entre
/// turnos. Las marcas ``` no se muestran: cambian a código y vuelven.
pub fn renglones<'a>(c: &'a Conversacion, ancho: i32, f: &mut dyn FnMut(Renglon<'a>)) {
    let texto = |t: &str| ancho_texto_con(t, &Fuente::NORMAL) as i32;
    let celda = x_columna(&Fuente::MONO, 1).max(1);
    for i in 0..c.cantidad() {
        let Some((rol, t)) = c.turno(i) else { break };
        let t = core::str::from_utf8(t).unwrap_or_else(|e| core::str::from_utf8(&t[..e.valid_up_to()]).unwrap_or(""));
        if i > 0 {
            f(Renglon { texto: "", rol, codigo: false });
        }
        let mut codigo = false;
        let ancho_rol = if rol == Rol::Usuario { ancho - 18 } else { ancho };
        for linea in t.split('\n') {
            if linea.trim_start().starts_with("```") {
                codigo = !codigo;
                continue;
            }
            if codigo {
                // El código, por columnas exactas (sin comerse los espacios).
                let cols = ((ancho_rol - 8) / celda).max(1) as usize;
                let mut resto = linea;
                loop {
                    let corte = resto.char_indices().nth(cols).map_or(resto.len(), |(i, _)| i);
                    f(Renglon { texto: &resto[..corte], rol, codigo: true });
                    resto = &resto[corte..];
                    if resto.is_empty() {
                        break;
                    }
                }
            } else {
                partir(linea, ancho_rol, &texto, &mut |r| f(Renglon { texto: r, rol, codigo: false }));
            }
        }
    }
}

/// La caja de las opciones, declarada. Si tuviera un error, no compilaría.
pub static CAJA_IA: Relaciones<1, 6> = {
    let mut r = Relaciones::nueva();
    declarar(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), ""));
    declarar(r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("hay_pregunta").o("Parar la respuesta", "corriendo", "parar")));
    declarar(r.opcion(Opcion::nueva("Explicar el código", "explicar").si("libre")));
    declarar(r.opcion(Opcion::nueva("Revisar con la norma", "revisar").si("libre")));
    declarar(r.opcion(Opcion::nueva("Insertar el código de la respuesta", "insertar").si("puede_insertar")));
    declarar(r.opcion(Opcion::nueva("Conversación nueva", "nueva")));
    declarar(r.opcion(Opcion::nueva("Cambiar de modelo", "modelo").atajo_de("modelo")));
    r
};

/// Las funciones adonde lleva la caja, y lo que hace cada una (en el mismo orden).
const FUNCIONES: [&str; 7] = ["preguntar", "explicar", "revisar", "insertar", "nueva", "parar", "modelo"];
const ACCIONES: [AccionIa; 7] = [AccionIa::Preguntar, AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Parar, AccionIa::Modelo];
/// Las condiciones que habilitan las opciones (bit n = la condición n).
const CONDICIONES: [&str; 4] = ["hay_pregunta", "libre", "puede_insertar", "corriendo"];
/// El texto que cambia: el modelo elegido, a la derecha de «Cambiar de modelo».
const TEXTOS: [&str; 1] = ["modelo"];

/// La caja, ya cargada por el director (su tensor, adentro: es uno solo).
pub type CajaIa = Director<'static, [TensorWidget; 1], 1, 6>;

/// Carga la caja con el panel en toda la pantalla (se acomoda al panel de verdad al dibujar).
pub fn cargar_caja(pantalla: Rect) -> CajaIa {
    let r = [Q64::de_entero(pantalla.x as i64), Q64::de_entero(pantalla.y as i64), Q64::de_entero(pantalla.w as i64), Q64::de_entero(pantalla.h as i64)];
    let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[("IA", r)], pantalla: [r[2], r[3]] };
    match Director::cargar(&CAJA_IA, &app, [TensorWidget::nuevo()]) {
        Ok(d) => d,
        // La declaración es fija y la prueban las pruebas: si falla acá es una falla del IDE.
        Err(e) => {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("la caja de la IA no se pudo cargar: {t}")
        }
    }
}

fn q4(r: Rect) -> [Q64; 4] {
    [Q64::de_entero(r.x as i64), Q64::de_entero(r.y as i64), Q64::de_entero(r.w as i64), Q64::de_entero(r.h as i64)]
}

pub struct PanelIa {
    pub pregunta: CampoLinea,
    /// Las opciones, en la caja del borde derecho (la lleva el director).
    pub caja: CajaIa,
    /// El panel donde está la caja ahora (para acomodarla solo si cambia).
    area_caja: Rect,
    /// Desde dónde se ve la conversación (píxeles desde arriba) y si sigue al final.
    desde: i32,
    seguir: bool,
    /// La caja ya no entra en su panel (lo dijo el director: quedó donde estaba).
    no_entra: bool,
    /// Pasó a no entrar y todavía no se avisó.
    avisar_no_entra: bool,
}

impl PanelIa {
    pub fn nuevo(pantalla: Rect) -> Self {
        let mut pregunta = CampoLinea::nuevo();
        pregunta.con_barra = true;
        PanelIa { pregunta, caja: cargar_caja(pantalla), area_caja: pantalla, desde: 0, seguir: true, no_entra: false, avisar_no_entra: false }
    }

    /// Las condiciones de la caja en este momento (bit n = `CONDICIONES[n]`).
    fn condiciones(&self, corriendo: bool, hay_codigo: bool) -> u128 {
        let hay_pregunta = !self.pregunta.texto().trim().is_empty();
        [hay_pregunta, !corriendo, hay_codigo && !corriendo, corriendo].iter().enumerate().fold(0, |m, (i, &si)| if si { m | 1 << i } else { m })
    }

    /// Acomoda la caja a su panel y al texto del modelo (solo si cambiaron). Si en el panel
    /// nuevo ya no entra, el director lo dice y la caja queda donde estaba: se anota para
    /// avisarlo una vez ([`tomar_no_entra`](Self::tomar_no_entra)).
    fn acomodar_caja(&mut self, area: Rect, modelo: &str) {
        let mut entra = true;
        if area != self.area_caja {
            self.area_caja = area;
            entra &= self.caja.poner_panel("IA", q4(area)).is_ok();
        }
        entra &= self.caja.poner_textos(&[modelo]).is_ok();
        if !entra && !self.no_entra {
            self.avisar_no_entra = true;
        }
        self.no_entra = !entra;
    }

    /// `true` una vez, cuando la caja pasó a no entrar en su panel: la app lo avisa.
    pub fn tomar_no_entra(&mut self) -> bool {
        core::mem::take(&mut self.avisar_no_entra)
    }

    /// Un evento para la caja (antes que nadie). Devuelve si lo tomó (nadie más lo ve), lo que
    /// pidió y si hay que volver a dibujar.
    pub fn caja_evento(&mut self, ev: &Evento, puntero: Point2D, area: Rect, corriendo: bool, hay_codigo: bool, modelo: &str) -> (bool, Option<AccionIa>, bool) {
        self.acomodar_caja(area, modelo);
        let c = self.condiciones(corriendo, hay_codigo);
        let s = self.caja.vuelta(&Entrada::de_evento(ev, puntero), c);
        let accion = s.funciones().first().map(|&f| ACCIONES[f as usize]);
        (s.tomado, accion, self.caja.tomar_cambios(0) != 0)
    }

    /// Que la vista vuelva a seguir el final (al preguntar).
    pub fn seguir_final(&mut self) {
        self.seguir = true;
    }

    /// La pregunta: todo el ancho (menos la franja del borde, que es de la caja).
    fn rect_pregunta(area: Rect) -> Rect {
        let derecha = area.right() as i32 - medida::FRANJA as i32 - 4;
        Rect::new(area.x + MARGEN, area.y + 6, (derecha - area.x - MARGEN).max(60) as u32, ALTO_CAMPO)
    }

    fn rect_conversacion(area: Rect) -> Rect {
        let y = area.y + 6 + ALTO_CAMPO as i32 + 8;
        Rect::new(area.x, y, area.w, (area.bottom() as i32 - y).max(0) as u32)
    }

    /// Un evento sobre el panel. `corriendo`: está llegando una respuesta; `hay_codigo`: la
    /// última respuesta trae código para insertar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, teclado: &Teclado, corriendo: bool) -> Option<AccionIa> {
        match *ev {
            Evento::Rueda(d) => {
                self.desde -= d * 3 * ALTO_RENGLON;
                self.seguir = false;
                None
            }
            Evento::MouseClick(p) => {
                if Self::rect_pregunta(area).contains(p) {
                    self.pregunta.foco = true;
                }
                None
            }
            Evento::TeclaPresionada(t) => match t {
                codigo::ENTER | codigo::KP_ENTER if !corriendo && !self.pregunta.texto().trim().is_empty() => Some(AccionIa::Preguntar),
                codigo::RE_PAG | codigo::AV_PAG => {
                    let paso = Self::rect_conversacion(area).h as i32 - ALTO_RENGLON;
                    self.desde += if t == codigo::RE_PAG { -paso } else { paso };
                    self.seguir = false;
                    None
                }
                _ => {
                    self.pregunta.tecla(t, teclado);
                    None
                }
            },
            _ => None,
        }
    }

    /// La caja de las opciones (o su marca en el borde): al final del cuadro, encima de todo.
    pub fn dibujar_caja(&mut self, s: &Surface, p: &Paleta, area: Rect, modelo: &str) {
        self.acomodar_caja(area, modelo);
        rustgraph_interfaz::capas::dibujar(s, p, &self.caja, 0, &[modelo]);
    }

    /// Dibuja el panel. `estado`: lo que se muestra cuando no hay conversación (o un error).
    #[allow(clippy::too_many_arguments)]
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, c: &Conversacion, corriendo: bool, estado: &str, con_foco: bool) {
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.vista);
        self.pregunta.foco = con_foco;
        let marcador = if corriendo { "Llegando la respuesta…" } else { "Preguntá algo (si elegiste código en el editor, va con la pregunta)" };
        self.pregunta.dibujar(s, p, Self::rect_pregunta(area), marcador);
        let zona = Self::rect_conversacion(area);
        let s = &s.con_recorte(zona);
        if c.cantidad() == 0 {
            dibujar_texto_con(s, zona.x + MARGEN + 8, zona.y + 6, estado, &Fuente::NORMAL, p.texto_tenue);
            return;
        }
        let ancho = zona.w as i32 - 2 * MARGEN - 12;
        let mut total = 0;
        renglones(c, ancho, &mut |_| total += ALTO_RENGLON);
        if corriendo {
            total += ALTO_RENGLON;
        }
        // De a renglones enteros: arriba nunca queda medio renglón cortado.
        let sobra = (total - zona.h as i32 + 8).max(0);
        let maximo = (sobra + ALTO_RENGLON - 1) / ALTO_RENGLON * ALTO_RENGLON;
        if self.seguir {
            self.desde = maximo;
        }
        self.desde = (self.desde.clamp(0, maximo) + ALTO_RENGLON / 2) / ALTO_RENGLON * ALTO_RENGLON;
        if self.desde == maximo {
            self.seguir = true;
        }
        let mut y = zona.y + 4 - self.desde;
        let dy_n = (ALTO_RENGLON - Fuente::NORMAL.alto as i32) / 2;
        let dy_m = (ALTO_RENGLON - Fuente::MONO.alto as i32) / 2;
        let x0 = zona.x + MARGEN;
        let fondo_codigo = mezclar(p.texto, p.vista, 16);
        renglones(c, ancho, &mut |r| {
            if y >= zona.y && y < zona.bottom() as i32 {
                match (r.rol, r.codigo) {
                    (_, true) => {
                        s.fill_rect(Rect::new(x0, y, (ancho + 4) as u32, ALTO_RENGLON as u32), fondo_codigo);
                        dibujar_texto_con(s, x0 + 6, y + dy_m, r.texto, &Fuente::MONO, p.texto);
                    }
                    (Rol::Usuario, false) => {
                        s.fill_rect(Rect::new(x0, y + 3, 3, (ALTO_RENGLON - 6) as u32), p.acento);
                        dibujar_texto_con(s, x0 + 12, y + dy_n, r.texto, &Fuente::NORMAL, p.acento);
                    }
                    _ => dibujar_texto_con(s, x0, y + dy_n, r.texto, &Fuente::NORMAL, p.texto),
                }
            }
            y += ALTO_RENGLON;
        });
        if corriendo {
            dibujar_texto_con(s, x0, y + dy_n, "…", &Fuente::NORMAL, p.texto_tenue);
        }
        if maximo > 0 {
            let h = zona.h as i32;
            let alto = (h as i64 * h as i64 / total.max(1) as i64).max(16) as i32;
            let yb = zona.y + ((h - alto) as i64 * self.desde as i64 / maximo as i64) as i32;
            s.fill_rect(Rect::new(zona.right() as i32 - 6, yb, 3, alto as u32), mezclar(p.texto, p.vista, 70));
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_logica::tensor::c0;
    use rustgraph_logica::Dir;
    use rustgraph_teclado::Distribucion;
    use std::string::String;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn ajusta_por_palabras_y_el_codigo_aparte() {
        let mut c = Conversacion::nueva(Vec::leak(vec![0u8; 4096]));
        c.preguntar("¿Qué hace esta función tan larga que no entra?".as_bytes());
        c.sumar(b"Suma.\n```rust\nfn suma(a: u8, b: u8) -> u8 { a.saturating_add(b) }\n```\nFin.");
        let ancho = ancho_texto_con("¿Qué hace esta función", &Fuente::NORMAL) as i32 + 18;
        let mut v: Vec<(String, Rol, bool)> = Vec::new();
        renglones(&c, ancho, &mut |r| v.push((r.texto.into(), r.rol, r.codigo)));
        // La pregunta en varios renglones, un renglón vacío, la respuesta con su código aparte.
        assert_eq!(v[0], ("¿Qué hace esta función".into(), Rol::Usuario, false));
        assert!(v.iter().filter(|r| r.1 == Rol::Usuario).count() >= 2);
        let codigo: String = v.iter().filter(|r| r.2).map(|r| r.0.as_str()).collect();
        assert_eq!(codigo, "fn suma(a: u8, b: u8) -> u8 { a.saturating_add(b) }", "el código entero, partido por letras");
        assert!(v.iter().filter(|r| r.2).count() >= 2);
        assert!(!v.iter().any(|r| r.0.contains("```")));
        assert_eq!(v.last().unwrap().0, "Fin.");
        let celda = x_columna(&Fuente::MONO, 1);
        assert!(v.iter().filter(|r| r.2).all(|r| r.0.chars().count() as i32 * celda <= ancho - 8));
    }

    #[test]
    fn opciones_y_teclas() {
        let mut pi = PanelIa::nuevo(Rect::new(0, 0, 1280, 760));
        let t = Teclado::nuevo(Distribucion::Us);
        let area = Rect::new(280, 500, 1000, 230);
        let m = "qwen2.5:7b";
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, false), None, "sin pregunta, nada");
        pi.procesar(&Evento::TeclaPresionada(35), area, &t, false); // «h»
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, false), Some(AccionIa::Preguntar));
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, true), None, "llegando: no se manda otra");
        // Las opciones, en la caja del borde derecho: aparece al acercarse y se elige con clic.
        let caja = |pi: &PanelIa| pi.caja.tensor(0).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
        let visible = |pi: &PanelIa| pi.caja.tensor(0).unwrap().visible();
        let elegir = |pi: &mut PanelIa, i: i32, corriendo: bool, hay_codigo: bool| {
            let franja = Point2D::new(area.right() as i32 - 4, area.y + 100);
            assert_eq!(pi.caja_evento(&Evento::MouseMove(franja), franja, area, corriendo, hay_codigo, m).0, false, "en la franja, el movimiento sigue para el panel");
            assert!(visible(pi));
            let [x, y, _, _] = caja(pi);
            let p = Point2D::new(x + 20, y + 6 + i * 30 + 15);
            pi.caja_evento(&Evento::MouseMove(p), p, area, corriendo, hay_codigo, m);
            let (tomado, a, _) = pi.caja_evento(&Evento::MouseClick(p), p, area, corriendo, hay_codigo, m);
            assert!(tomado, "el clic sobre la caja es suyo");
            a
        };
        let todas = [AccionIa::Preguntar, AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Modelo];
        for (i, a) in todas.iter().enumerate() {
            assert_eq!(elegir(&mut pi, i as i32, false, true), Some(*a));
            assert!(!visible(&pi), "elegida, se esconde");
        }
        assert_eq!(elegir(&mut pi, 0, true, true), Some(AccionIa::Parar), "llegando, la primera es «Parar»");
        // Sin código en la respuesta, «Insertar» está apagada: el clic no lleva a nada.
        assert_eq!(elegir(&mut pi, 3, false, false), None);
        // El modelo va a la derecha de «Cambiar de modelo».
        assert_eq!(pi.caja.renglon(0, 5, &[m]).unwrap().atajo, m);
        // La caja queda dentro del panel, pegada a su borde derecho.
        let [x, _, w, _] = caja(&pi);
        assert_eq!(x + w, area.right() as i32 - 8);
        // La pregunta ocupa todo el ancho, menos la franja del borde.
        assert!(PanelIa::rect_pregunta(area).right() as i32 <= area.right() as i32 - medida::FRANJA as i32);
        // Se dibuja sin romper nada (con y sin conversación).
        let mut px = vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        let mut c = Conversacion::nueva(Vec::leak(vec![0u8; 4096]));
        pi.dibujar(&s, &Paleta::oscura(), area, &c, false, "Sin conversación", true);
        for i in 0..40 {
            c.preguntar(std::format!("pregunta {i}").as_bytes());
            c.sumar(b"respuesta\n```\ncodigo\n```");
        }
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, "", true);
        assert!(pi.desde > 0 && pi.seguir, "sigue el final");
        pi.dibujar_caja(&s, &Paleta::oscura(), area, m);
        pi.procesar(&Evento::Rueda(2), area, &t, true);
        let antes = pi.desde;
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, "", true);
        assert!(pi.desde < antes + 1 && !pi.seguir, "subió con la rueda y no lo arrastra");
    }

    #[test]
    fn si_la_caja_no_entra_se_avisa_una_vez() {
        let grande = Rect::new(0, 0, 900, 600);
        let mut pi = PanelIa::nuevo(grande);
        let p = Point2D::new(10, 10);
        pi.caja_evento(&Evento::MouseMove(p), p, grande, false, false, "qwen 7b");
        assert!(!pi.tomar_no_entra());
        // Un panel petiso: las 6 opciones ya no entran a lo alto.
        let chico = Rect::new(0, 0, 900, 40);
        pi.caja_evento(&Evento::MouseMove(p), p, chico, false, false, "qwen 7b");
        assert!(pi.tomar_no_entra(), "lo dice");
        pi.caja_evento(&Evento::MouseMove(p), p, chico, false, false, "qwen 7b");
        assert!(!pi.tomar_no_entra(), "una vez, no en cada evento");
    }
}
