//! **El panel de la IA** (abajo, junto a la terminal): la pregunta y la conversación. Las
//! opciones (preguntar o parar, explicar o revisar el código, insertar el de la respuesta,
//! empezar de nuevo, cambiar de modelo) no ocupan lugar: aparecen en una caja al acercar el
//! ratón al borde derecho y se esconden al salir.
//!
//! Es del catálogo ([`CAJA_IA`]): el fondo, la conversación (una vista: su contenido lo dibuja
//! este módulo, como el editor o la terminal), lo que se muestra sin conversación (una
//! etiqueta), la pregunta (una línea: vive en su tensor, con acentos y teclas muertas) y la
//! caja. El director las lleva y devuelve qué función correr (La norma, 7 bis); los tensores
//! los da la reserva de `main`. El texto se ajusta al ancho; los bloques de código (entre ```)
//! van en letra de ancho fijo sobre un fondo apenas distinto. Mientras llega la respuesta, la
//! vista la sigue (salvo que se suba con la rueda).

use crate::conversacion::Conversacion;
use crate::ia::Rol;
use bus::Evento;
use motor::Rect;
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_interfaz::campo::ALTO_CAMPO;
use motor::q64::Q64;
use motor::Point2D;
use rustgraph_catalogo::{aviso, capa, variante, widget};
use rustgraph_logica::director::medida;
use rustgraph_interfaz::capas::{dibujar_uno_con, Renglones};
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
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

/// Lo de abajo del panel, que solo se dibuja (no toma sucesos: el ratón sigue para el panel):
/// el fondo, la conversación (una vista) y lo que se ve sin ella.
pub static FONDO_IA: Relaciones<3, 0> = {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    let cero = Lugar::En([q(0), q(0), q(30), q(30)]);
    declarar(r.agregar(widget::PANEL, "", cero, ""));
    declarar(r.agregar(widget::VISTA, "", cero, ""));
    declarar(r.agregar(widget::ETIQUETA, "", cero, ""));
    declarar(r.titulo_de("estado"));
    declarar(r.variante(variante::TENUE));
    declarar(r.ver("vacia"));
    r
};

/// La pregunta (un campo de una línea; su lugar lo da el panel al acomodarse: arranca en el
/// rincón) y la caja de las opciones, declaradas. Si tuvieran un error, no compilaría. La caja va
/// después: queda encima de la pregunta y toma el ratón primero.
pub static CAJA_IA: Relaciones<2, 6> = {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    declarar(r.agregar(widget::LINEA, "Preguntá algo (si elegiste código en el editor, va con la pregunta)", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), ""));
    declarar(r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("hay_pregunta").o("Parar la respuesta", "corriendo", "parar")));
    declarar(r.opcion(Opcion::nueva("Explicar el código", "explicar").si("libre")));
    declarar(r.opcion(Opcion::nueva("Revisar con la norma", "revisar").si("libre")));
    declarar(r.opcion(Opcion::nueva("Insertar el código de la respuesta", "insertar").si("puede_insertar")));
    declarar(r.opcion(Opcion::nueva("Conversación nueva", "nueva")));
    declarar(r.opcion(Opcion::nueva("Cambiar de modelo", "modelo").atajo_de("modelo")));
    r
};

/// Las funciones adonde lleva la caja, y lo que hace cada una (en el mismo orden). Después, la
/// de la pregunta: «aceptar» (Enter).
const FUNCIONES: [&str; 8] = ["preguntar", "explicar", "revisar", "insertar", "nueva", "parar", "modelo", "aceptar"];
const ACEPTAR: u16 = 7;
const ACCIONES: [AccionIa; 7] = [AccionIa::Preguntar, AccionIa::Explicar, AccionIa::Revisar, AccionIa::Insertar, AccionIa::Nueva, AccionIa::Parar, AccionIa::Modelo];
/// Las condiciones que habilitan las opciones (bit n = la condición n).
const CONDICIONES: [&str; 4] = ["hay_pregunta", "libre", "puede_insertar", "corriendo"];
/// El texto que cambia: el modelo elegido, a la derecha de «Cambiar de modelo».
const TEXTOS: [&str; 1] = ["modelo"];

/// Los tensores que toma de la reserva de `main`: los de lo de abajo y los de la caja.
pub const TENSORES: usize = 5;

/// La pregunta y la caja, ya cargadas por el director (sus tensores, de la reserva de `main`).
pub type CajaIa = Director<'static, &'static mut [TensorWidget], 2, 6>;
/// Lo de abajo, ya cargado.
type FondoIa = Director<'static, &'static mut [TensorWidget], 3, 0>;

/// Las entidades de lo de abajo: el fondo, la conversación y el estado.
pub const FONDO: u8 = 0;
pub const CONVERSACION: u8 = 1;
pub const ESTADO: u8 = 2;
/// La entidad de la pregunta y la de la caja.
pub const PREGUNTA: u8 = 0;
pub const CAJA: u8 = 1;

/// Lo que pasó con un suceso en la pregunta o la caja.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EnLaCaja {
    /// Lo tomaron (nadie más lo ve).
    pub tomado: bool,
    /// Lo que se pidió.
    pub accion: Option<AccionIa>,
    /// Hay que volver a dibujar.
    pub cambio: bool,
    /// La pregunta tomó el foco (con un clic): el panel pasa a tener el teclado.
    pub enfoco: bool,
}

/// Carga la caja con el panel en toda la pantalla (se acomoda al panel de verdad al dibujar), en
/// `tensores` (al menos [`TENSORES`]).
pub fn cargar_caja(pantalla: Rect, tensores: &'static mut [TensorWidget]) -> CajaIa {
    let r = [Q64::de_entero(pantalla.x as i64), Q64::de_entero(pantalla.y as i64), Q64::de_entero(pantalla.w as i64), Q64::de_entero(pantalla.h as i64)];
    let app = Aplicacion { funciones: &FUNCIONES, condiciones: &CONDICIONES, textos: &TEXTOS, paneles: &[("IA", r)], pantalla: [r[2], r[3]] };
    match Director::cargar(&CAJA_IA, &app, tensores) {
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

/// Carga lo de abajo en `tensores` (al menos 3).
fn cargar_fondo(tensores: &'static mut [TensorWidget]) -> FondoIa {
    let grande = Q64::de_entero(1 << 14);
    let app = Aplicacion { funciones: &[], condiciones: &["vacia"], textos: &["estado"], paneles: &[], pantalla: [grande, grande] };
    match Director::cargar(&FONDO_IA, &app, tensores) {
        Ok(mut d) => {
            // El fondo liso; la conversación sin borde.
            let _ = d.encender(FONDO, capa::SOMBRA, false);
            let _ = d.encender(FONDO, capa::BORDE, false);
            let _ = d.encender(CONVERSACION, capa::BORDE, false);
            d
        }
        Err(e) => {
            let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
            let (Ok(t) | Err(t)) = e.escribir(&mut b);
            panic!("el fondo del panel de la IA no se pudo cargar: {t}")
        }
    }
}

pub struct PanelIa {
    /// La pregunta y las opciones (en la caja del borde derecho): las lleva el director.
    pub caja: CajaIa,
    /// El fondo, la conversación y el estado (solo se dibujan).
    fondo: FondoIa,
    /// El panel donde está la caja ahora (para acomodarla solo si cambia).
    area_caja: Rect,
    /// Desde dónde se ve la conversación (píxeles desde arriba) y si sigue al final.
    desde: i32,
    seguir: bool,
    /// La caja ya no entra en su panel (lo dijo el director: quedó donde estaba).
    no_entra: bool,
    /// Pasó a no entrar y todavía no se avisó.
    avisar_no_entra: bool,
    /// No hay conversación (se ve el estado).
    vacia: bool,
}

impl PanelIa {
    pub fn nuevo(pantalla: Rect, tensores: &'static mut [TensorWidget]) -> Self {
        let (abajo, arriba) = tensores.split_at_mut(3);
        let fondo = cargar_fondo(abajo);
        let mut caja = cargar_caja(pantalla, arriba);
        let mut c = rustgraph_interfaz::campo::CampoLinea::nuevo();
        c.con_barra = true;
        // El campo vacío siempre entra.
        let _ = caja.poner_linea(PREGUNTA, &c);
        let mut pi = PanelIa { caja, fondo, area_caja: Rect::new(0, 0, 0, 0), desde: 0, seguir: true, no_entra: false, avisar_no_entra: false, vacia: true };
        pi.acomodar_caja(pantalla, "");
        pi
    }

    /// Lo escrito en la pregunta (lo guarda su tensor).
    pub fn pregunta(&self) -> rustgraph_interfaz::campo::CampoLinea {
        self.caja.linea(PREGUNTA).unwrap_or_else(rustgraph_interfaz::campo::CampoLinea::nuevo)
    }

    /// Pone el texto de la pregunta (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_pregunta(&mut self, texto: &str) -> bool {
        self.caja.poner_texto(PREGUNTA, texto).is_ok()
    }

    /// La pregunta toma el teclado (o lo suelta: el foco está en otro panel).
    pub fn enfocar(&mut self, si: bool) {
        if si {
            let _ = self.caja.enfocar(PREGUNTA);
        } else {
            self.caja.sin_foco();
        }
    }

    /// Las condiciones de la caja en este momento (bit n = `CONDICIONES[n]`).
    fn condiciones(&self, corriendo: bool, hay_codigo: bool) -> u128 {
        let hay_pregunta = !self.pregunta().texto().trim().is_empty();
        [hay_pregunta, !corriendo, hay_codigo && !corriendo, corriendo].iter().enumerate().fold(0, |m, (i, &si)| if si { m | 1 << i } else { m })
    }

    /// Acomoda la pregunta y la caja a su panel y la caja al texto del modelo (solo si
    /// cambiaron). Si en el panel nuevo la caja ya no entra, el director lo dice y queda donde
    /// estaba: se anota para avisarlo una vez ([`tomar_no_entra`](Self::tomar_no_entra)).
    fn acomodar_caja(&mut self, area: Rect, modelo: &str) {
        let mut entra = true;
        if area != self.area_caja {
            self.area_caja = area;
            // El fondo, la conversación, el estado y la pregunta son de lugar fijo: siempre se
            // pueden poner.
            let zona = Self::rect_conversacion(area);
            let _ = self.fondo.poner_lugar(FONDO, q4(area));
            let _ = self.fondo.poner_lugar(CONVERSACION, q4(zona));
            let _ = self.fondo.poner_lugar(ESTADO, q4(Rect::new(zona.x + MARGEN + 8, zona.y + 6, zona.w.saturating_sub(2 * MARGEN as u32 + 8), ALTO_RENGLON as u32)));
            let _ = self.caja.poner_lugar(PREGUNTA, q4(Self::rect_pregunta(area)));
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

    /// Un evento para la pregunta y la caja (antes que nadie), con el teclado de la app y el
    /// foco del panel. Enter manda la pregunta si hay y no está llegando una respuesta.
    #[allow(clippy::too_many_arguments)]
    pub fn caja_evento(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado, con_foco: bool, area: Rect, corriendo: bool, hay_codigo: bool, modelo: &str) -> EnLaCaja {
        self.acomodar_caja(area, modelo);
        self.enfocar(con_foco);
        let c = self.condiciones(corriendo, hay_codigo);
        let s = self.caja.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), c);
        let accion = s.funciones().first().and_then(|&f| match f {
            ACEPTAR if corriendo || c & 1 == 0 => None,
            ACEPTAR => Some(AccionIa::Preguntar),
            f => ACCIONES.get(f as usize).copied(),
        });
        let cambio = self.caja.tomar_cambios(PREGUNTA) | self.caja.tomar_cambios(CAJA) != 0;
        EnLaCaja { tomado: s.tomado, accion, cambio, enfoco: !con_foco && self.caja.tiene_foco(PREGUNTA) }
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

    /// Un evento sobre el panel que no tomaron la pregunta ni la caja: la rueda y las páginas
    /// mueven la conversación.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) {
        match *ev {
            Evento::Rueda(d) => {
                self.desde -= d * 3 * ALTO_RENGLON;
                self.seguir = false;
            }
            Evento::TeclaPresionada(t @ (codigo::RE_PAG | codigo::AV_PAG)) => {
                let paso = Self::rect_conversacion(area).h as i32 - ALTO_RENGLON;
                self.desde += if t == codigo::RE_PAG { -paso } else { paso };
                self.seguir = false;
            }
            _ => {}
        }
    }

    /// La caja de las opciones (o su marca en el borde): al final del cuadro, encima de todo.
    pub fn dibujar_caja(&mut self, s: &Surface, p: &Paleta, area: Rect, modelo: &str) {
        self.acomodar_caja(area, modelo);
        rustgraph_interfaz::capas::dibujar(s, p, &self.caja, CAJA, &[modelo]);
    }

    /// Dibuja el panel. `estado`: lo que se muestra cuando no hay conversación (o un error).
    #[allow(clippy::too_many_arguments)]
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, c: &Conversacion, corriendo: bool, estado: &str, con_foco: bool, modelo: &str) {
        let s = &s.con_recorte(area);
        self.acomodar_caja(area, modelo);
        self.enfocar(con_foco);
        self.vacia = c.cantidad() == 0;
        self.fondo.vuelta(&Entrada::en(-1, -1, Suceso::Nada), self.vacia as u128);
        // Hasta dónde se corre la conversación: de a renglones enteros (arriba nunca queda
        // medio renglón cortado), siguiendo el final si hace falta.
        let zona = Self::rect_conversacion(area);
        let ancho = zona.w as i32 - 2 * MARGEN - 12;
        let mut total = 0;
        if !self.vacia {
            renglones(c, ancho, &mut |_| total += ALTO_RENGLON);
            if corriendo {
                total += ALTO_RENGLON;
            }
        }
        let sobra = (total - zona.h as i32 + 8).max(0);
        let maximo = (sobra + ALTO_RENGLON - 1) / ALTO_RENGLON * ALTO_RENGLON;
        if self.seguir {
            self.desde = maximo;
        }
        self.desde = (self.desde.clamp(0, maximo) + ALTO_RENGLON / 2) / ALTO_RENGLON * ALTO_RENGLON;
        if self.desde == maximo {
            self.seguir = true;
        }
        let de = DeLaIa { c, ancho, total, maximo, desde: self.desde, corriendo };
        for e in [FONDO, CONVERSACION, ESTADO] {
            dibujar_uno_con(s, p, &self.fondo, e, &[estado], &de);
        }
        rustgraph_interfaz::capas::dibujar(s, p, &self.caja, PREGUNTA, &[modelo]);
    }
}

/// Lo que da el panel al dibujar: el contenido de la vista de la conversación.
struct DeLaIa<'c> {
    c: &'c Conversacion,
    ancho: i32,
    total: i32,
    maximo: i32,
    desde: i32,
    corriendo: bool,
}

impl Renglones for DeLaIa<'_> {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }
    /// La conversación: cada renglón (el código sobre su fondo, en letra de ancho fijo; lo del
    /// usuario en el acento, con su raya), los «…» mientras llega y la barrita si no entra.
    fn dibujar_vista(&self, e: u8, s: &Surface, p: &Paleta, zona: Rect) {
        if e != CONVERSACION || self.c.cantidad() == 0 {
            return;
        }
        let s = &s.con_recorte(zona);
        let mut y = zona.y + 4 - self.desde;
        let dy_n = (ALTO_RENGLON - Fuente::NORMAL.alto as i32) / 2;
        let dy_m = (ALTO_RENGLON - Fuente::MONO.alto as i32) / 2;
        let x0 = zona.x + MARGEN;
        let fondo_codigo = mezclar(p.texto, p.vista, 16);
        let ancho = self.ancho;
        renglones(self.c, ancho, &mut |r| {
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
        if self.corriendo {
            dibujar_texto_con(s, x0, y + dy_n, "…", &Fuente::NORMAL, p.texto_tenue);
        }
        if self.maximo > 0 {
            let h = zona.h as i32;
            let alto = (h as i64 * h as i64 / self.total.max(1) as i64).max(16) as i32;
            let yb = zona.y + ((h - alto) as i64 * self.desde as i64 / self.maximo as i64) as i32;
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
    fn el_estado_sin_conversacion_y_la_conversacion_en_su_vista() {
        let mut pi = PanelIa::nuevo(Rect::new(0, 0, 800, 300), std::vec![TensorWidget::nuevo(); TENSORES].leak());
        let mut c = Conversacion::nueva(Vec::leak(vec![0u8; 4096]));
        let area = Rect::new(0, 0, 800, 300);
        let mut px = vec![0u32; 800 * 300];
        // SAFETY: el buffer mide 800 × 300 y vive mientras se usa la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 800, 300, 800, 16, 8, 0) };
        let p = Paleta::oscura();
        pi.dibujar(&s, &p, area, &c, false, "Sin conexión con el modelo", false, "qwen 7b");
        assert!(pi.fondo.tensor(ESTADO).unwrap().visible(), "sin conversación, el estado");
        c.preguntar("¿Qué hace?".as_bytes());
        c.sumar(b"Suma.\n```rust\nfn suma() {}\n```");
        pi.dibujar(&s, &p, area, &c, true, "", false, "qwen 7b");
        assert!(!pi.fondo.tensor(ESTADO).unwrap().visible(), "con ella, no");
        // La raya del acento de la pregunta, en su renglón (el primero de la vista).
        let z = PanelIa::rect_conversacion(area);
        let mut v = [0u32; 1];
        // SAFETY: un píxel, vivo mientras se usa la vista.
        let s1 = unsafe { Surface::new(v.as_mut_ptr(), 1, 1, 1, 16, 8, 0) };
        s1.fill_rect(Rect::new(0, 0, 1, 1), p.acento);
        assert_eq!(px[((z.y + 4 + 10) * 800 + z.x + MARGEN + 1) as usize], v[0]);
        if let Ok(d) = std::env::var("CAPTURAS") {
            rustgraph_png::guardar_surface_png(&std::format!("{d}/ia-ide.png"), &s).ok();
        }
    }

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
        let mut pi = PanelIa::nuevo(Rect::new(0, 0, 1280, 760), std::vec![TensorWidget::nuevo(); TENSORES].leak());
        let t = Teclado::nuevo(Distribucion::Us);
        let area = Rect::new(280, 500, 1000, 230);
        let m = "qwen2.5:7b";
        let p0 = Point2D::new(0, 0);
        let tecla = |pi: &mut PanelIa, k: u32, corriendo: bool| pi.caja_evento(&Evento::TeclaPresionada(k), p0, &t, true, area, corriendo, false, m);
        assert_eq!(tecla(&mut pi, codigo::ENTER, false).accion, None, "sin pregunta, nada");
        let en = tecla(&mut pi, 35, false); // «h»
        assert!(en.tomado && en.cambio && pi.pregunta().texto() == "h");
        assert_eq!(tecla(&mut pi, codigo::ENTER, false).accion, Some(AccionIa::Preguntar));
        assert_eq!(tecla(&mut pi, codigo::ENTER, true).accion, None, "llegando: no se manda otra");
        // Sin el foco en el panel, la tecla no es de la pregunta.
        let en = pi.caja_evento(&Evento::TeclaPresionada(35), p0, &t, false, area, false, false, m);
        assert!(!en.tomado && pi.pregunta().texto() == "h");
        // Un clic en la pregunta le da el foco: el panel pasa a tener el teclado.
        let dentro = Point2D::new(area.x + 40, area.y + 20);
        let en = pi.caja_evento(&Evento::MouseClick(dentro), dentro, &t, false, area, false, false, m);
        assert!(en.tomado && en.enfoco);
        // Con acentos (tecla muerta y vocal) en el teclado latinoamericano.
        let lat = Teclado::nuevo(Distribucion::Latinoamerica);
        pi.poner_pregunta("");
        for k in [26, 30] {
            pi.caja_evento(&Evento::TeclaPresionada(k), p0, &lat, true, area, false, false, m);
        }
        assert_eq!(pi.pregunta().texto(), "á");
        // Las opciones, en la caja del borde derecho: aparece al acercarse y se elige con clic.
        let caja = |pi: &PanelIa| pi.caja.tensor(CAJA).unwrap().rect(Dir::c0(c0::LUGAR_X)).map(|v| v.piso() as i32);
        let visible = |pi: &PanelIa| pi.caja.tensor(CAJA).unwrap().visible();
        let elegir = |pi: &mut PanelIa, i: i32, corriendo: bool, hay_codigo: bool| {
            let franja = Point2D::new(area.right() as i32 - 4, area.y + 100);
            assert!(!pi.caja_evento(&Evento::MouseMove(franja), franja, &t, true, area, corriendo, hay_codigo, m).tomado, "en la franja, el movimiento sigue para el panel");
            assert!(visible(pi));
            let [x, y, _, _] = caja(pi);
            let p = Point2D::new(x + 20, y + 6 + i * 30 + 15);
            pi.caja_evento(&Evento::MouseMove(p), p, &t, true, area, corriendo, hay_codigo, m);
            let en = pi.caja_evento(&Evento::MouseClick(p), p, &t, true, area, corriendo, hay_codigo, m);
            assert!(en.tomado, "el clic sobre la caja es suyo");
            en.accion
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
        assert_eq!(pi.caja.renglon(CAJA, 5, &[m]).unwrap().atajo, m);
        // La caja queda dentro del panel, pegada a su borde derecho.
        let [x, _, w, _] = caja(&pi);
        assert_eq!(x + w, area.right() as i32 - 8);
        // La pregunta ocupa todo el ancho, menos la franja del borde.
        assert!(PanelIa::rect_pregunta(area).right() as i32 <= area.right() as i32 - medida::FRANJA as i32);
        let r = PanelIa::rect_pregunta(area);
        assert_eq!(pi.caja.lugar(PREGUNTA), Some([r.x as i64, r.y as i64, r.w as i64, r.h as i64]));
        // Se dibuja sin romper nada (con y sin conversación).
        let mut px = vec![0u32; 1280 * 760];
        // SAFETY: el buffer mide 1280 × 760 y vive mientras se use la vista.
        let s = unsafe { Surface::new(px.as_mut_ptr(), 1280, 760, 1280, 16, 8, 0) };
        let mut c = Conversacion::nueva(Vec::leak(vec![0u8; 4096]));
        pi.dibujar(&s, &Paleta::oscura(), area, &c, false, "Sin conversación", true, m);
        for i in 0..40 {
            c.preguntar(std::format!("pregunta {i}").as_bytes());
            c.sumar(b"respuesta\n```\ncodigo\n```");
        }
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, "", true, m);
        assert!(pi.desde > 0 && pi.seguir, "sigue el final");
        pi.dibujar_caja(&s, &Paleta::oscura(), area, m);
        pi.procesar(&Evento::Rueda(2), area);
        let antes = pi.desde;
        pi.dibujar(&s, &Paleta::oscura(), area, &c, true, "", true, m);
        assert!(pi.desde < antes + 1 && !pi.seguir, "subió con la rueda y no lo arrastra");
    }

    #[test]
    fn si_la_caja_no_entra_se_avisa_una_vez() {
        let grande = Rect::new(0, 0, 900, 600);
        let mut pi = PanelIa::nuevo(grande, std::vec![TensorWidget::nuevo(); TENSORES].leak());
        let p = Point2D::new(10, 10);
        pi.caja_evento(&Evento::MouseMove(p), p, &Teclado::nuevo(Distribucion::Us), false, grande, false, false, "qwen 7b");
        assert!(!pi.tomar_no_entra());
        // Un panel petiso: las 6 opciones ya no entran a lo alto.
        let chico = Rect::new(0, 0, 900, 40);
        pi.caja_evento(&Evento::MouseMove(p), p, &Teclado::nuevo(Distribucion::Us), false, chico, false, false, "qwen 7b");
        assert!(pi.tomar_no_entra(), "lo dice");
        pi.caja_evento(&Evento::MouseMove(p), p, &Teclado::nuevo(Distribucion::Us), false, chico, false, false, "qwen 7b");
        assert!(!pi.tomar_no_entra(), "una vez, no en cada evento");
    }
}
