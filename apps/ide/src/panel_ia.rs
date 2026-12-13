//! **El panel de la IA** (abajo, junto a la terminal): la pregunta, los botones (preguntar,
//! explicar o revisar lo elegido, insertar el código de la respuesta, empezar de nuevo, el
//! modelo) y la conversación. El texto se ajusta al ancho; los bloques de código (entre ```) van
//! en letra de ancho fijo sobre un fondo apenas distinto. Mientras llega la respuesta, la vista la
//! sigue (salvo que se suba con la rueda).

use crate::conversacion::Conversacion;
use crate::ia::Rol;
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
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

pub struct PanelIa {
    pub pregunta: CampoLinea,
    /// Desde dónde se ve la conversación (píxeles desde arriba) y si sigue al final.
    desde: i32,
    seguir: bool,
    raton: Point2D,
}

impl Default for PanelIa {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// Los botones, en orden.
const BOTONES: [(AccionIa, &str); 5] = [(AccionIa::Preguntar, "Preguntar"), (AccionIa::Explicar, "Explicar"), (AccionIa::Revisar, "Revisar"), (AccionIa::Insertar, "Insertar código"), (AccionIa::Nueva, "Nueva")];

impl PanelIa {
    pub const fn nuevo() -> Self {
        let mut pregunta = CampoLinea::nuevo();
        pregunta.con_barra = true;
        PanelIa { pregunta, desde: 0, seguir: true, raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    /// Que la vista vuelva a seguir el final (al preguntar).
    pub fn seguir_final(&mut self) {
        self.seguir = true;
    }

    fn ancho_boton(t: &str) -> u32 {
        ancho_texto_con(t, &Fuente::PEQUENA) + 24
    }

    /// El rectángulo del botón de `accion` (el del modelo, a la derecha, mide según su texto).
    fn rect_boton(area: Rect, accion: AccionIa, modelo: &str) -> Rect {
        let y = area.y + 8;
        let h = ALTO_CAMPO - 4;
        if accion == AccionIa::Modelo {
            let w = Self::ancho_boton(modelo).max(80);
            return Rect::new(area.right() as i32 - MARGEN - w as i32, y, w, h);
        }
        let accion = if accion == AccionIa::Parar { AccionIa::Preguntar } else { accion };
        let total: u32 = BOTONES.iter().map(|b| Self::ancho_boton(b.1) + 6).sum();
        let modelo = Self::rect_boton(area, AccionIa::Modelo, modelo);
        let mut x = modelo.x - 12 - total as i32;
        for (a, t) in BOTONES {
            let w = Self::ancho_boton(t);
            if a == accion {
                return Rect::new(x, y, w, h);
            }
            x += w as i32 + 6;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn rect_pregunta(area: Rect, modelo: &str) -> Rect {
        let primero = Self::rect_boton(area, AccionIa::Preguntar, modelo);
        Rect::new(area.x + MARGEN, area.y + 6, (primero.x - area.x - MARGEN - 8).max(60) as u32, ALTO_CAMPO)
    }

    fn rect_conversacion(area: Rect) -> Rect {
        let y = area.y + 6 + ALTO_CAMPO as i32 + 8;
        Rect::new(area.x, y, area.w, (area.bottom() as i32 - y).max(0) as u32)
    }

    /// Un evento sobre el panel. `corriendo`: está llegando una respuesta.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, teclado: &Teclado, corriendo: bool, modelo: &str) -> Option<AccionIa> {
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                None
            }
            Evento::Rueda(d) => {
                self.desde -= d * 3 * ALTO_RENGLON;
                self.seguir = false;
                None
            }
            Evento::MouseClick(p) => {
                self.raton = p;
                if Self::rect_pregunta(area, modelo).contains(p) {
                    self.pregunta.foco = true;
                    return None;
                }
                let a = [AccionIa::Preguntar, AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Modelo].into_iter().find(|&a| Self::rect_boton(area, a, modelo).contains(p))?;
                Some(if a == AccionIa::Preguntar && corriendo { AccionIa::Parar } else { a })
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

    /// Dibuja el panel. `estado`: lo que se muestra cuando no hay conversación (o un error).
    #[allow(clippy::too_many_arguments)]
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, c: &Conversacion, corriendo: bool, modelo: &str, estado: &str, con_foco: bool) {
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.vista);
        self.pregunta.foco = con_foco;
        let marcador = if corriendo { "Llegando la respuesta…" } else { "Preguntá algo (si elegiste código en el editor, va con la pregunta)" };
        self.pregunta.dibujar(s, p, Self::rect_pregunta(area, modelo), marcador);
        for (a, t) in BOTONES.into_iter().chain([(AccionIa::Modelo, modelo)]) {
            let (a, t) = if a == AccionIa::Preguntar && corriendo { (AccionIa::Parar, "Parar") } else { (a, t) };
            let r = Self::rect_boton(area, a, modelo);
            let principal = a == AccionIa::Preguntar || a == AccionIa::Parar;
            let fondo = match (principal, r.contains(self.raton)) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 6, fondo);
            let w = ancho_texto_con(t, &Fuente::PEQUENA) as i32;
            let color = if principal { p.sobre_acento } else if a == AccionIa::Modelo { p.texto_tenue } else { p.texto };
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + (r.h as i32 - Fuente::PEQUENA.alto as i32) / 2, t, &Fuente::PEQUENA, color);
        }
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
    fn botones_y_teclas() {
        let mut pi = PanelIa::nuevo();
        let t = Teclado::nuevo(Distribucion::Us);
        let area = Rect::new(280, 500, 1000, 230);
        let m = "qwen2.5:7b";
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, false, m), None, "sin pregunta, nada");
        pi.procesar(&Evento::TeclaPresionada(35), area, &t, false, m); // «h»
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, false, m), Some(AccionIa::Preguntar));
        assert_eq!(pi.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, true, m), None, "llegando: no se manda otra");
        let clic = |pi: &mut PanelIa, a: AccionIa, corriendo: bool| {
            let r = PanelIa::rect_boton(area, a, m);
            pi.procesar(&Evento::MouseClick(Point2D::new(r.x + 3, r.y + 3)), area, &t, corriendo, m)
        };
        for a in [AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Modelo] {
            assert_eq!(clic(&mut pi, a, false), Some(a));
        }
        assert_eq!(clic(&mut pi, AccionIa::Preguntar, true), Some(AccionIa::Parar), "llegando, el primero es «Parar»");
        // Los botones no se pisan y entran en el panel.
        let rs: Vec<Rect> = [AccionIa::Preguntar, AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Modelo].iter().map(|&a| PanelIa::rect_boton(area, a, m)).collect();
        for w in rs.windows(2) {
            assert!(w[0].right() as i32 <= w[1].x);
        }
        assert!(PanelIa::rect_pregunta(area, m).right() as i32 <= rs[0].x);
        // Se dibuja sin romper nada (con y sin conversación).
        let mut px = vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        let mut c = Conversacion::nueva(Vec::leak(vec![0u8; 4096]));
        pi.dibujar(&s, &Paleta::oscura(), area, &c, false, m, "Sin conversación", true);
        for i in 0..40 {
            c.preguntar(std::format!("pregunta {i}").as_bytes());
            c.sumar(b"respuesta\n```\ncodigo\n```");
        }
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, m, "", true);
        assert!(pi.desde > 0 && pi.seguir, "sigue el final");
        pi.procesar(&Evento::Rueda(2), area, &t, true, m);
        let antes = pi.desde;
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, m, "", true);
        assert!(pi.desde < antes + 1 && !pi.seguir, "subió con la rueda y no lo arrastra");
    }
}
