//! **El panel «Buscar en el proyecto»** (en el lugar del explorador): qué buscar, con qué
//! reemplazar, las opciones (mayúsculas, palabra entera) y la lista de resultados: una fila por
//! archivo y debajo sus líneas, con lo encontrado marcado. Un clic en una línea la abre.
//!
//! El panel solo guarda lo escrito, las opciones y desde dónde se ve la lista; los resultados
//! los tiene [`Busqueda`]. Lo que pide (buscar, abrir, reemplazar todo) lo hace la app. Los dos
//! campos son del catálogo ([`CAMPOS`]): los lleva el director y lo escrito vive en sus tensores.

use crate::busqueda::Busqueda;
use bus::Evento;
use motor::{Point2D, Rect};
use rustgraph_aspecto::{mezclar, Paleta};
use rustgraph_editor::OpcionesBusqueda;
use motor::q64::Q64;
use rustgraph_catalogo::{aviso, widget};
use rustgraph_interfaz::campo::{CampoLinea, ALTO_CAMPO};
use rustgraph_interfaz::LineasFijas;
use rustgraph_logica::{declarar, Lugar, Relaciones};
use rustgraph_render::Surface;
use rustgraph_teclado::{codigo, Teclado};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

/// Alto de cada fila de resultados.
pub const ALTO_RESULTADO: i32 = 22;
const MARGEN: i32 = 8;
const BOTON: u32 = 30;

/// Lo que pidió el usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccionBuscar {
    /// Buscar de nuevo (Enter en «Buscar» o al cambiar una opción).
    Buscar,
    /// Abrir la fila `i` de los resultados.
    Abrir(usize),
    /// Reemplazar todo lo encontrado (la app pregunta antes).
    ReemplazarTodo,
}

/// Los dos campos, declarados: «Buscar» y «Reemplazar» (su lugar lo da el panel). Enter en
/// cualquiera de los dos busca.
pub static CAMPOS: Relaciones<2, 0> = {
    let mut r = Relaciones::nueva();
    let q = Q64::de_entero;
    declarar(r.agregar(widget::LINEA, "Buscar", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    declarar(r.agregar(widget::LINEA, "Reemplazar", Lugar::En([q(0), q(0), q(60), q(ALTO_CAMPO as i64)]), ""));
    declarar(r.al(aviso::ACEPTAR, "aceptar"));
    r
};
const BUSCAR: u8 = 0;
const REEMPLAZAR: u8 = 1;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Parte {
    Buscar,
    Mayusculas,
    Palabra,
    Reemplazar,
    Todo,
    Lista,
}

pub struct PanelBuscar {
    /// «Buscar» y «Reemplazar»: los lleva el director.
    campos: LineasFijas<2>,
    pub mayusculas: bool,
    pub palabra: bool,
    /// Qué tiene el teclado (Buscar, Reemplazar o la lista).
    foco: Parte,
    /// La primera fila que se ve y la elegida.
    desde: usize,
    pub elegida: Option<usize>,
    raton: Point2D,
}

impl Default for PanelBuscar {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl PanelBuscar {
    pub fn nuevo() -> Self {
        let mut campos = LineasFijas::cargar(&CAMPOS);
        // Los dos aceptan la «/» (las rutas); vacíos, siempre entran.
        let mut c = CampoLinea::nuevo();
        c.con_barra = true;
        campos.poner_campo(BUSCAR, &c);
        campos.poner_campo(REEMPLAZAR, &c);
        PanelBuscar { campos, mayusculas: false, palabra: false, foco: Parte::Buscar, desde: 0, elegida: None, raton: Point2D::new(i32::MIN, i32::MIN) }
    }

    /// Las opciones elegidas.
    pub const fn opciones(&self) -> OpcionesBusqueda {
        OpcionesBusqueda { mayusculas: self.mayusculas, palabra: self.palabra, atras: false }
    }

    /// Lo escrito en «Buscar».
    pub fn buscar(&self) -> CampoLinea {
        self.campos.campo(BUSCAR)
    }

    /// Lo escrito en «Reemplazar».
    pub fn reemplazar(&self) -> CampoLinea {
        self.campos.campo(REEMPLAZAR)
    }

    /// Pone el texto de «Reemplazar» (`false` si pasa de 255 bytes: no cambia nada).
    pub fn poner_reemplazar(&mut self, texto: &str) -> bool {
        self.campos.poner(REEMPLAZAR, texto)
    }

    /// El teclado al campo «Buscar», con `texto` si no está vacío (lo elegido en el editor; si
    /// pasa de 255 bytes queda lo que había).
    pub fn enfocar(&mut self, texto: &str) {
        if !texto.is_empty() && !texto.contains('\n') {
            self.campos.poner(BUSCAR, texto);
        }
        self.foco = Parte::Buscar;
    }

    /// Los campos en su lugar y con el foco que les toca (`con_foco`: el panel tiene el teclado).
    fn acomodar(&mut self, area: Rect, con_foco: bool) {
        self.campos.colocar(BUSCAR, Self::rect(area, Parte::Buscar));
        self.campos.colocar(REEMPLAZAR, Self::rect(area, Parte::Reemplazar));
        self.campos.enfocar(match (con_foco, self.foco) {
            (true, Parte::Buscar) => Some(BUSCAR),
            (true, Parte::Reemplazar) => Some(REEMPLAZAR),
            _ => None,
        });
    }

    /// Después de buscar: la lista desde arriba.
    pub fn nuevos_resultados(&mut self) {
        self.desde = 0;
        self.elegida = None;
    }

    fn rect(area: Rect, parte: Parte) -> Rect {
        let (x, w) = (area.x + MARGEN, area.w.saturating_sub(2 * MARGEN as u32));
        let campo = w.saturating_sub(2 * (BOTON + 4));
        let y1 = area.y + MARGEN;
        let y2 = y1 + ALTO_CAMPO as i32 + 6;
        let boton = |y: i32, k: i32| Rect::new(x + campo as i32 + 4 + k * (BOTON as i32 + 4), y + 2, BOTON, ALTO_CAMPO - 4);
        match parte {
            Parte::Buscar => Rect::new(x, y1, campo, ALTO_CAMPO),
            Parte::Mayusculas => boton(y1, 0),
            Parte::Palabra => boton(y1, 1),
            Parte::Reemplazar => Rect::new(x, y2, campo, ALTO_CAMPO),
            Parte::Todo => Rect::new(x + campo as i32 + 4, y2 + 2, 2 * BOTON + 4, ALTO_CAMPO - 4),
            Parte::Lista => {
                let y = y2 + ALTO_CAMPO as i32 + 30;
                Rect::new(area.x, y, area.w, (area.bottom() as i32 - y).max(0) as u32)
            }
        }
    }

    fn visibles(area: Rect) -> usize {
        (Self::rect(area, Parte::Lista).h as i32 / ALTO_RESULTADO).max(1) as usize
    }

    /// Que la fila `i` se vea.
    fn mostrar(&mut self, i: usize, area: Rect) {
        let v = Self::visibles(area);
        if i < self.desde {
            self.desde = i;
        } else if i >= self.desde + v {
            self.desde = i + 1 - v;
        }
    }

    /// Un evento sobre el panel (`area`). `n` = cuántas filas de resultados hay.
    pub fn procesar(&mut self, ev: &Evento, area: Rect, teclado: &Teclado, n: usize) -> Option<AccionBuscar> {
        // Primero los campos (las teclas de la lista no son de ellos).
        let de_la_lista = self.foco == Parte::Lista && matches!(ev, Evento::TeclaPresionada(_));
        if !de_la_lista {
            self.acomodar(area, true);
            if let Evento::MouseMove(p) | Evento::MouseClick(p) = *ev {
                self.raton = p;
            }
            let en = self.campos.evento(ev, self.raton, teclado);
            match en.foco {
                Some(BUSCAR) => self.foco = Parte::Buscar,
                Some(REEMPLAZAR) => self.foco = Parte::Reemplazar,
                _ => {}
            }
            if en.aceptado.is_some() {
                return Some(AccionBuscar::Buscar);
            }
            if en.tomado {
                return None;
            }
        }
        match *ev {
            Evento::MouseMove(p) => {
                self.raton = p;
                None
            }
            Evento::Rueda(d) => {
                let v = Self::visibles(area);
                self.desde = (self.desde as i64 - 3 * d as i64).clamp(0, n.saturating_sub(v) as i64) as usize;
                None
            }
            Evento::MouseClick(p) => {
                self.raton = p;
                let parte = [Parte::Buscar, Parte::Mayusculas, Parte::Palabra, Parte::Reemplazar, Parte::Todo, Parte::Lista].into_iter().find(|&x| Self::rect(area, x).contains(p))?;
                match parte {
                    Parte::Buscar | Parte::Reemplazar => {
                        self.foco = parte;
                        None
                    }
                    Parte::Mayusculas => {
                        self.mayusculas = !self.mayusculas;
                        Some(AccionBuscar::Buscar)
                    }
                    Parte::Palabra => {
                        self.palabra = !self.palabra;
                        Some(AccionBuscar::Buscar)
                    }
                    Parte::Todo => (n > 0).then_some(AccionBuscar::ReemplazarTodo),
                    Parte::Lista => {
                        self.foco = Parte::Lista;
                        let i = self.desde + ((p.y - Self::rect(area, Parte::Lista).y) / ALTO_RESULTADO) as usize;
                        (i < n).then(|| {
                            self.elegida = Some(i);
                            AccionBuscar::Abrir(i)
                        })
                    }
                }
            }
            Evento::TeclaPresionada(t) => {
                // Las teclas de la lista: flechas para elegir, Enter para abrir.
                if self.foco == Parte::Lista {
                    let e = self.elegida;
                    let nueva = match t {
                        codigo::ABAJO => Some(e.map_or(0, |e| (e + 1).min(n.saturating_sub(1)))),
                        codigo::ARRIBA => Some(e.map_or(0, |e| e.saturating_sub(1))),
                        codigo::ENTER | codigo::KP_ENTER => return e.filter(|&e| e < n).map(AccionBuscar::Abrir),
                        codigo::TAB => {
                            self.foco = Parte::Buscar;
                            None
                        }
                        _ => None,
                    };
                    if let Some(i) = nueva.filter(|_| n > 0) {
                        self.elegida = Some(i);
                        self.mostrar(i, area);
                    }
                    return None;
                }
                match t {
                    codigo::ENTER | codigo::KP_ENTER => Some(AccionBuscar::Buscar),
                    // Tab pasa de «Buscar» a «Reemplazar» y a la lista.
                    codigo::TAB => {
                        self.foco = if self.foco == Parte::Buscar { Parte::Reemplazar } else { Parte::Lista };
                        if self.foco == Parte::Lista && self.elegida.is_none() && n > 0 {
                            self.elegida = Some(0);
                        }
                        None
                    }
                    codigo::ABAJO if n > 0 => {
                        self.foco = Parte::Lista;
                        self.elegida = Some(self.elegida.unwrap_or(0));
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Dibuja el panel en `area`. `buscado`: ya se buscó lo que hay escrito (si no, se invita a
    /// apretar Enter). `con_foco`: el panel tiene el teclado.
    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect, b: &Busqueda, buscado: bool, con_foco: bool) {
        let s = &s.con_recorte(area);
        s.fill_rect(area, p.cabecera_inactiva);
        self.acomodar(area, con_foco);
        self.campos.dibujar(s, p, BUSCAR);
        self.campos.dibujar(s, p, REEMPLAZAR);
        // Los botones: «Aa» (mayúsculas), «ab» con barra (palabra entera) y «Todo».
        for (parte, texto, activo) in [(Parte::Mayusculas, "Aa", self.mayusculas), (Parte::Palabra, "|ab|", self.palabra), (Parte::Todo, "Todo", false)] {
            let r = Self::rect(area, parte);
            let encima = r.contains(self.raton);
            let fondo = match (activo, encima) {
                (true, _) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 6, fondo);
            let w = ancho_texto_con(texto, &Fuente::PEQUENA) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + (r.h as i32 - Fuente::PEQUENA.alto as i32) / 2, texto, &Fuente::PEQUENA, if activo { p.sobre_acento } else { p.texto });
        }
        // El resumen.
        let lista = Self::rect(area, Parte::Lista);
        let mut t = [0u8; 120];
        let mut w = crate::Escritor { b: &mut t, n: 0 };
        let _ = if self.buscar().bytes().is_empty() {
            core::fmt::Write::write_str(&mut w, "Escribí qué buscar y Enter")
        } else if !buscado {
            core::fmt::Write::write_str(&mut w, "Enter para buscar")
        } else if b.coincidencias == 0 {
            core::fmt::Write::write_fmt(&mut w, format_args!("Sin resultados ({} archivos mirados)", b.mirados))
        } else {
            let s_ = |n: usize| if n == 1 { "" } else { "s" };
            core::fmt::Write::write_fmt(&mut w, format_args!("{} resultado{} en {} archivo{}{}", b.coincidencias, s_(b.coincidencias), b.archivos, s_(b.archivos), if b.cortado { " (no entró todo)" } else { "" }))
        };
        let n_t = w.n;
        let color = if b.cortado && buscado { p.destructivo } else { p.texto_tenue };
        dibujar_texto_con(s, area.x + MARGEN, lista.y - 22, core::str::from_utf8(&t[..n_t]).unwrap_or(""), &Fuente::PEQUENA, color);
        // Los resultados.
        let s = &s.con_recorte(lista);
        let n = if buscado { b.filas() } else { 0 };
        let v = Self::visibles(area);
        self.desde = self.desde.min(n.saturating_sub(v));
        let f = &Fuente::PEQUENA;
        let dy = (ALTO_RESULTADO - f.alto as i32) / 2;
        for i in self.desde..(self.desde + v + 1).min(n) {
            let Some(fila) = b.fila(i) else { break };
            let y = lista.y + (i - self.desde) as i32 * ALTO_RESULTADO;
            let r = Rect::new(lista.x, y, lista.w, ALTO_RESULTADO as u32);
            if self.elegida == Some(i) {
                s.fill_rect(r, if con_foco && self.foco == Parte::Lista { p.seleccion() } else { mezclar(p.texto, p.vista, 30) });
            }
            let texto = b.texto(fila);
            if fila.linea == 0 {
                // La fila del archivo: su ruta, en el color del acento.
                dibujar_texto_con(s, lista.x + MARGEN, y + dy, texto, f, p.acento);
            } else {
                // La línea, con su número tenue y lo encontrado marcado.
                let mut num = [0u8; 12];
                let k = rustgraph_texto::u32_a_dec(fila.linea, &mut num);
                let num = core::str::from_utf8(&num[..k]).unwrap_or("");
                let x0 = lista.x + 2 * MARGEN + 4;
                dibujar_texto_con(s, x0, y + dy, num, f, p.texto_tenue);
                let x = x0 + ancho_texto_con("00000", f) as i32;
                let (a, z) = (fila.en_vista as usize, (fila.en_vista + fila.largo) as usize);
                let (antes, marcado) = (texto.get(..a).unwrap_or(""), texto.get(a..z).unwrap_or(""));
                let xm = x + ancho_texto_con(antes, f) as i32;
                let wm = ancho_texto_con(marcado, f);
                s.fill_rounded_rect(Rect::new(xm - 1, y + 2, wm + 2, (ALTO_RESULTADO - 4) as u32), 3, mezclar(p.acento, p.cabecera_inactiva, 90));
                dibujar_texto_con(s, x, y + dy, texto, f, p.texto);
            }
            if self.elegida != Some(i) && r.contains(self.raton) {
                p.resaltar(s, r, 0);
            }
        }
        if n > v {
            let alto = ((lista.h as u64 * v as u64 / n as u64) as u32).max(16).min(lista.h);
            let y = lista.y + ((lista.h - alto) as u64 * self.desde as u64 / (n - v) as u64) as i32;
            s.fill_rect(Rect::new(lista.right() as i32 - 6, y, 4, alto), mezclar(p.texto, p.vista, 70));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_teclado::Distribucion;

    #[test]
    fn teclas_y_clics() {
        let mut pb = PanelBuscar::nuevo();
        let t = Teclado::nuevo(Distribucion::Us);
        let area = Rect::new(0, 30, 280, 600);
        for k in [19, 23, 34] {
            assert_eq!(pb.procesar(&Evento::TeclaPresionada(k), area, &t, 0), None); // «rig»
        }
        assert_eq!(pb.buscar().texto(), "rig");
        assert_eq!(pb.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, 0), Some(AccionBuscar::Buscar));
        // Tab va a «Reemplazar».
        pb.procesar(&Evento::TeclaPresionada(codigo::TAB), area, &t, 0);
        pb.procesar(&Evento::TeclaPresionada(30), area, &t, 0);
        assert_eq!(pb.reemplazar().texto(), "a");
        // Un clic en «Buscar» le devuelve el teclado; con acento (latinoamericano).
        let b = PanelBuscar::rect(area, Parte::Buscar);
        pb.procesar(&Evento::MouseClick(Point2D::new(b.x + 5, b.y + 5)), area, &t, 0);
        let lat = Teclado::nuevo(Distribucion::Latinoamerica);
        for k in [26, 30] {
            pb.procesar(&Evento::TeclaPresionada(k), area, &lat, 0);
        }
        assert_eq!(pb.buscar().texto(), "rigá");
        assert_eq!(pb.reemplazar().texto(), "a");
        // Las opciones vuelven a buscar.
        let c = PanelBuscar::rect(area, Parte::Mayusculas).inset(2);
        assert_eq!(pb.procesar(&Evento::MouseClick(Point2D::new(c.x, c.y)), area, &t, 0), Some(AccionBuscar::Buscar));
        assert!(pb.opciones().mayusculas);
        // «Todo» sin resultados no hace nada; con resultados, pide reemplazar.
        let todo = PanelBuscar::rect(area, Parte::Todo).inset(2);
        assert_eq!(pb.procesar(&Evento::MouseClick(Point2D::new(todo.x, todo.y)), area, &t, 0), None);
        assert_eq!(pb.procesar(&Evento::MouseClick(Point2D::new(todo.x, todo.y)), area, &t, 5), Some(AccionBuscar::ReemplazarTodo));
        // Un clic en la lista abre esa fila; las flechas eligen y Enter abre.
        let l = PanelBuscar::rect(area, Parte::Lista);
        assert_eq!(pb.procesar(&Evento::MouseClick(Point2D::new(l.x + 5, l.y + ALTO_RESULTADO + 3)), area, &t, 5), Some(AccionBuscar::Abrir(1)));
        pb.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area, &t, 5);
        assert_eq!(pb.procesar(&Evento::TeclaPresionada(codigo::ENTER), area, &t, 5), Some(AccionBuscar::Abrir(2)));
        assert_eq!(pb.procesar(&Evento::MouseClick(Point2D::new(l.x + 5, l.y + 5 * ALTO_RESULTADO + 3)), area, &t, 5), None, "más allá de la última");
        // Con muchas, elegir hacia abajo hace bajar la vista.
        for _ in 0..200 {
            pb.procesar(&Evento::TeclaPresionada(codigo::ABAJO), area, &t, 300);
        }
        assert_eq!(pb.elegida, Some(202));
        assert!(pb.desde > 0 && pb.desde <= 202 && 202 < pb.desde + PanelBuscar::visibles(area));
    }
}
