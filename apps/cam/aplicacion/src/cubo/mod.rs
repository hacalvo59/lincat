//! **El cubo en la interfaz** (paso 5; 2026-12-06): la ventana «El cubo» con la maya en pantalla y
//! el código W al lado. A la izquierda, el bloque desplegado con lo que leen los cubos en cada cara
//! (`maya`); a la derecha, el código W en su editor. Se puede editar a mano (una cota, una
//! profundidad, una capa): **F5 lo vuelve a leer** y el dibujo cambia; un error se muestra con su
//! línea. Un clic en una cara la agranda; otro, vuelve a la cruz. **F9 genera el código G** desde ese código W (con las pasadas de los vaciados con
//! herramienta) y lo guarda junto al dibujo (`pieza.cw`). Lo de la app: abrir, leer, generar y los
//! eventos; el trabajo lo hace la biblioteca (`cam_biblioteca::capas`).

pub mod maya;

use crate::config::TextoFijo;
use crate::{App, Modal};
use core::fmt::Write;
use rustgraph_aspecto::{Icono, Paleta};
use bus::Evento;
use cam_biblioteca::capas::{escribir_w, figuras_a_croquis, leer_w, EnBytes, Operacion};
use componentes::teclado::codigo;
use kernel as k;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

const F5: u32 = 63;
const F9: u32 = 67;

/// Los botones de la ventana.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Boton {
    Cerrar,
    Leer,
    Generar,
}

impl App<'_> {
    fn rect_boton_cubo(&self, b: Boton) -> Rect {
        let a = self.area_herramientas_ventana();
        match b {
            Boton::Cerrar => Rect::new(a.x + 12, a.y + 8, 100, 32),
            Boton::Leer => Rect::new(a.right() as i32 - 352, a.y + 8, 150, 32),
            Boton::Generar => Rect::new(a.right() as i32 - 192, a.y + 8, 180, 32),
        }
    }

    /// El panel de la maya y el del código W.
    fn paneles_cubo(&self) -> (Rect, Rect) {
        let a = self.area_herramientas_ventana();
        let (y, h) = (a.y + 56, a.h.saturating_sub(56 + 44));
        let ancho_w = (a.w * 2 / 5).max(300).min(a.w.saturating_sub(320));
        let maya = Rect::new(a.x + 12, y, a.w.saturating_sub(ancho_w + 36), h);
        let w = Rect::new(maya.right() as i32 + 12, y, ancho_w, h);
        (maya, w)
    }

    /// **Abrir la ventana del cubo**: con el dibujo importado y la lista de capas, el croquis y su
    /// código W; si no hay dibujo, el código W que ya estaba en el editor.
    pub(crate) fn abrir_cubo(&mut self) {
        self.cubo_error = TextoFijo::vacio();
        self.cubo_cara = None;
        if self.dxf_cargado {
            self.capas_vigentes();
            let (p, _) = match self.lista_capas.a_proceso(&self.biblioteca) {
                Ok(x) => x,
                Err(e) => {
                    let mut m: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(m, "{e}.");
                    self.mensaje("El cubo", m.como_str(), true);
                    return;
                }
            };
            let Some(esp) = self.cubos.as_mut() else {
                self.mensaje("El cubo", "No hay memoria para el croquis.", true);
                return;
            };
            let (elementos, puntos) = (&self.dxf_elementos[..self.dxf_n_elementos], &self.dxf_puntos[..self.dxf_n_puntos]);
            let prog = match figuras_a_croquis(elementos, puntos, &p, esp.octavo, esp.croquis) {
                Ok((prog, _)) => prog,
                Err(e) => {
                    let mut m: TextoFijo<240> = TextoFijo::vacio();
                    let _ = write!(m, "{e}.");
                    self.mensaje("El cubo", m.como_str(), true);
                    return;
                }
            };
            // Su código W, en el editor de la ventana.
            let croquis = &*esp.croquis;
            let escrito = self.editor_w.cargar_desde(|buf| {
                let mut w = EnBytes::nuevo(buf);
                escribir_w(croquis, &prog, &mut w).map(|_| w.n)
            });
            if escrito.is_err() {
                self.mensaje("El cubo", "El código W no entra en su editor.", true);
                return;
            }
            self.editor_w.marcar_guardado();
            self.cubo_prog = Some(prog);
        } else if self.editor_w.texto().is_empty() {
            self.mensaje("El cubo", "Primero importá un dibujo DXF (Proceso → Importar DXF).", false);
            return;
        } else {
            self.leer_cubo();
        }
        self.editor_w.poner_foco(true);
        self.modal = Modal::Cubo;
        self.sucio = true;
    }

    /// **F5: leer el código W del editor** y volver a dibujar; un error, con su línea.
    pub(crate) fn leer_cubo(&mut self) -> bool {
        self.cubo_error = TextoFijo::vacio();
        let Some(esp) = self.cubos.as_mut() else { return false };
        let Ok(texto) = core::str::from_utf8(self.editor_w.texto()) else {
            self.cubo_error = TextoFijo::de("El texto no es UTF-8.");
            return false;
        };
        match leer_w(esp, texto) {
            Ok(prog) => {
                self.cubo_prog = Some(prog);
                self.editor_w.resaltar_linea(None);
                self.sucio = true;
                true
            }
            Err(e) => {
                let _ = write!(self.cubo_error, "Línea {}: {}.", e.linea, e.que);
                self.editor_w.resaltar_linea(Some(e.linea.saturating_sub(1)));
                self.cubo_prog = None;
                self.sucio = true;
                false
            }
        }
    }

    /// **F9: el código G desde el código W del editor** (leído de nuevo), y el código W junto al
    /// dibujo.
    pub(crate) fn generar_desde_cubo(&mut self) -> bool {
        if !self.leer_cubo() {
            return false;
        }
        let Some(prog) = self.cubo_prog else { return false };
        let Some(r) = self.volcar_g(&prog) else { return false };
        let guardado = match self.junto_al_dibujo(b".cw") {
            Some(ruta) => k::guardar_seguro(ruta.con_cero(), self.editor_w.texto(), 0o644).is_ok(),
            None => false,
        };
        self.modal = Modal::Ninguno;
        let mut a: TextoFijo<480> = TextoFijo::vacio();
        let _ = write!(a, "Desde el código W: {} líneas, {} agujeros, {} cambios de herramienta.", r.resumen.lineas, r.resumen.agujeros, r.resumen.cambios);
        if r.vaciados > 0 {
            let _ = write!(a, " {} vaciados con sus pasadas.", r.vaciados);
        }
        if r.vaciados_con_borde > 0 {
            let _ = write!(a, " {} vaciados con solo el borde (el programa dice por qué).", r.vaciados_con_borde);
        }
        a.agregar(if guardado { " Código W junto al dibujo." } else { " El código W no se guardó (el dibujo no tiene nombre)." });
        self.mensaje("Generado desde el cubo", a.como_str(), false);
        true
    }

    fn boton_cubo_en(&self, p: Point2D) -> Option<Boton> {
        [Boton::Cerrar, Boton::Leer, Boton::Generar].into_iter().find(|&b| self.rect_boton_cubo(b).contains(p))
    }

    fn boton_cubo(&mut self, b: Boton) {
        match b {
            Boton::Cerrar => {
                self.editor_w.poner_foco(false);
                self.modal = Modal::Ninguno;
            }
            Boton::Leer => {
                self.leer_cubo();
            }
            Boton::Generar => {
                self.generar_desde_cubo();
            }
        }
        self.sucio = true;
    }

    /// Los eventos de la ventana: los botones, Esc, F5, F9; lo demás, al editor del código W.
    pub(crate) fn evento_cubo(&mut self, ev: &Evento) {
        match *ev {
            Evento::MouseClick(p) => {
                if let Some(b) = self.boton_cubo_en(p) {
                    return self.boton_cubo(b);
                }
                // Un clic en una cara la agranda; otro clic vuelve a la cruz.
                let (rm, _) = self.paneles_cubo();
                if rm.contains(p) {
                    self.cubo_cara = match (self.cubo_cara, self.cubo_prog) {
                        (None, Some(prog)) => maya::cara_en(rm, &prog, None, p),
                        _ => None,
                    };
                    self.sucio = true;
                    return;
                }
            }
            Evento::TeclaPresionada(codigo::ESC) => return self.boton_cubo(Boton::Cerrar),
            Evento::TeclaPresionada(F5) => return self.boton_cubo(Boton::Leer),
            Evento::TeclaPresionada(F9) => return self.boton_cubo(Boton::Generar),
            Evento::MouseMove(p) => {
                let h = self.boton_cubo_en(p).map(|b| b as u8);
                if h != self.cubo_hover {
                    self.cubo_hover = h;
                    self.sucio = true;
                }
            }
            _ => {}
        }
        let (_, w) = self.paneles_cubo();
        if self.editor_w.procesar(ev, w) {
            self.sucio = true;
        }
    }

    /// **Dibuja la ventana**: la maya a la izquierda, el código W a la derecha, y el pie.
    pub(crate) fn dibujar_cubo(&mut self, s: &Surface, p: &Paleta, momento_ns: u64) {
        let area = self.area_herramientas_ventana();
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);
        let titulo = "El cubo · la maya y su código W";
        let tw = ancho_texto_con(titulo, &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + (area.w as i32 - tw) / 2, area.y + 14, titulo, &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        for (b, t, sugerido) in [(Boton::Cerrar, "Cerrar", false), (Boton::Leer, "Leer (F5)", false), (Boton::Generar, "Generar G-code (F9)", true)] {
            let r = self.rect_boton_cubo(b);
            let encima = self.cubo_hover == Some(b as u8);
            let fondo = match (sugerido, encima) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let w = ancho_texto_con(t, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - w) / 2, r.y + 7, t, &Fuente::NORMAL, if sugerido { p.sobre_acento } else { p.texto });
        }
        let (rm, rw) = self.paneles_cubo();
        // La maya.
        let leidos = match (self.cubo_prog, self.cubos.as_mut()) {
            (Some(prog), Some(esp)) => maya::dibujar(s, p, rm, &prog, self.cubo_cara, esp),
            _ => {
                s.fill_rounded_rect(rm, 8, p.vista);
                dibujar_texto_con(s, rm.x + 12, rm.y + 12, "Sin cubo: corregí el código W y tocá Leer (F5).", &Fuente::NORMAL, p.texto_tenue);
                None
            }
        };
        // El código W.
        self.editor_w.dibujar(s, p, rw, momento_ns);
        // El pie: el error, o lo leído y los colores de las operaciones.
        let (x, y) = (area.x + 12, area.bottom() as i32 - 32);
        if !self.cubo_error.esta_vacio() {
            Icono::Advertencia.dibujar(s, x, y - 2, 18, p.destructivo);
            dibujar_texto_con(s, x + 24, y, self.cubo_error.como_str(), &Fuente::PEQUENA, p.destructivo);
        } else {
            let mut t: TextoFijo<120> = TextoFijo::vacio();
            if let Some(n) = leidos {
                let _ = write!(t, "{n} carriles leídos de los cubos; {}.  ", if self.cubo_cara.is_some() { "clic: toda la cruz" } else { "clic en una cara: agrandarla" });
            }
            dibujar_texto_con(s, x, y, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
            let mut cx = x + ancho_texto_con(t.como_str(), &Fuente::PEQUENA) as i32;
            for op in Operacion::TODAS {
                s.fill_rect(Rect::new(cx, y + 4, 14, 8), maya::color(op, p));
                dibujar_texto_con(s, cx + 18, y, op.nombre(), &Fuente::PEQUENA, p.texto_tenue);
                cx += 26 + ancho_texto_con(op.nombre(), &Fuente::PEQUENA) as i32 + 12;
            }
        }
    }
}
