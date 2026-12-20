//! Propiedades del grupo de máquina:
//! tres pestañas, **Archivos | Herramientas | Stock**, con Aceptar y Cancelar.
//!
//! Se edita una copia del grupo; Aceptar la devuelve solo si todo es válido
//! (el error se ve en la ventana, nunca se acepta a medias).

use crate::config::TextoFijo;
use crate::gestor::{CalculoAvance, GrupoMaquina};
use core::fmt::Write;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use cam_biblioteca::proceso::{CaraMecanizado, Material, Origen, CARAS_MECANIZADO};
use rustgraph_interfaz::{solo_lineas, Lineas};
use rustgraph_logica::{Relaciones, TensorWidget};
use componentes::teclado::{codigo, Teclado};
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

const PESTANAS: [&str; 3] = ["Archivos", "Herramientas", "Stock"];

/// Un control del formulario.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Control {
    NombreNc,
    Extension,
    Post,
    CiclosFijos,
    Avance,
    Secuencial,
    Repetidas,
    Programa,
    SecuenciaInicio,
    SecuenciaPaso,
    Origen,
    Cara,
    ZSeguro,
    Sobrepasada,
}

impl Control {
    const fn pestana(self) -> u8 {
        match self {
            Control::NombreNc | Control::Extension | Control::Post | Control::CiclosFijos => 0,
            Control::Avance | Control::Secuencial | Control::Repetidas | Control::Programa | Control::SecuenciaInicio | Control::SecuenciaPaso => 1,
            Control::Origen | Control::Cara | Control::ZSeguro | Control::Sobrepasada => 2,
        }
    }
    /// Índice del campo de texto, si es uno.
    const fn campo(self) -> Option<usize> {
        match self {
            Control::NombreNc => Some(0),
            Control::Extension => Some(1),
            Control::Post => Some(2),
            Control::Programa => Some(3),
            Control::SecuenciaInicio => Some(4),
            Control::SecuenciaPaso => Some(5),
            Control::ZSeguro => Some(6),
            Control::Sobrepasada => Some(7),
            _ => None,
        }
    }
    const fn etiqueta(self) -> &'static str {
        match self {
            Control::NombreNc => "Nombre del programa",
            Control::Extension => "Extensión",
            Control::Post => "Post",
            Control::CiclosFijos => "Perforados con ciclos fijos (G81…)",
            Control::Avance => "Cálculo de avances",
            Control::Secuencial => "Numerar herramientas en orden",
            Control::Repetidas => "Avisar números repetidos",
            Control::Programa => "Número de programa",
            Control::SecuenciaInicio => "Secuencia: inicio",
            Control::SecuenciaPaso => "Secuencia: paso",
            Control::Origen => "Cero de pieza",
            Control::Cara => "Cara a mecanizar",
            Control::ZSeguro => "Z seguro (mm)",
            Control::Sobrepasada => "Sobrepasada (mm)",
        }
    }
}

const CONTROLES: [Control; 14] = [
    Control::NombreNc,
    Control::Extension,
    Control::Post,
    Control::CiclosFijos,
    Control::Avance,
    Control::Secuencial,
    Control::Repetidas,
    Control::Programa,
    Control::SecuenciaInicio,
    Control::SecuenciaPaso,
    Control::Origen,
    Control::Cara,
    Control::ZSeguro,
    Control::Sobrepasada,
];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Zona {
    Pestana(u8),
    Control(Control),
    Aceptar,
    Cancelar,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RespuestaPropiedades {
    Aceptar,
    Cancelar,
}

/// Cuántos campos de texto lleva (sus tensores los da `main`).
pub const CAMPOS: usize = 8;

/// Los campos, declarados (del catálogo: los lleva el director; lo escrito vive en sus tensores).
static DECLARADOS: Relaciones<CAMPOS, 0> = solo_lineas();

pub struct VentanaPropiedades<'a> {
    pub grupo: GrupoMaquina,
    material: Material,
    pestana: u8,
    campos: Lineas<&'a mut [TensorWidget], CAMPOS>,
    foco: Option<Control>,
    hover: Option<Zona>,
    area: Rect,
    teclado: Teclado,
    error: TextoFijo<160>,
}

fn q(v: Q64) -> TextoFijo<32> {
    let mut b = [0u8; 48];
    TextoFijo::de(v.escribir_corto(4, &mut b))
}

fn nombre_avance(a: CalculoAvance) -> &'static str {
    match a {
        CalculoAvance::DeLaHerramienta => "De la herramienta",
        CalculoAvance::DelMaterial => "Del material",
        CalculoAvance::PorDefecto => "Por defecto",
        CalculoAvance::AMano => "A mano",
    }
}

impl<'a> VentanaPropiedades<'a> {
    /// `tensores`: los de sus campos (al menos [`CAMPOS`]).
    pub fn nueva(teclado: Teclado, grupo: GrupoMaquina, material: Material, tensores: &'a mut [TensorWidget]) -> Self {
        Self { grupo, material, pestana: 0, campos: Lineas::cargar_en(&DECLARADOS, tensores), foco: None, hover: None, area: Rect::new(0, 0, 0, 0), teclado, error: TextoFijo::vacio() }
    }

    /// Abre con una copia del grupo, en la pestaña `pestana` (0 archivos, 1 herramientas, 2 stock).
    pub fn abrir(&mut self, grupo: &GrupoMaquina, material: Material, pestana: u8) {
        self.grupo = *grupo;
        self.material = material;
        self.pestana = pestana.min(2);
        self.error = TextoFijo::vacio();
        self.foco = None;
        let g = &self.grupo;
        let mut num = |i: usize, v: u32| {
            let mut t: TextoFijo<16> = TextoFijo::vacio();
            let _ = write!(t, "{v}");
            self.campos.poner(i as u8, t.como_str());
        };
        num(3, g.herramientas.programa);
        num(4, g.herramientas.secuencia_inicio);
        num(5, g.herramientas.secuencia_paso);
        self.campos.poner(0, g.archivos.nombre_nc.como_str());
        self.campos.poner(1, g.archivos.extension.como_str());
        self.campos.poner(2, g.archivos.post.como_str());
        self.campos.poner(6, q(g.stock.z_seguro).como_str());
        self.campos.poner(7, q(g.stock.sobrepasada).como_str());
        self.marcar_foco();
    }

    pub fn error(&self) -> &str {
        self.error.como_str()
    }

    fn marcar_foco(&mut self) {
        for c in CONTROLES {
            if let Some(i) = c.campo() {
                if self.foco == Some(c) {
                    self.campos.enfocar(Some(i as u8));
                    return;
                }
            }
        }
        self.campos.enfocar(None);
    }

    // ── Disposición ──────────────────────────────────────────────────

    fn rect_pestana(&self, i: u8) -> Rect {
        let mut x = self.area.x + 20;
        for (k, t) in PESTANAS.iter().enumerate() {
            let w = ancho_texto_con(t, &Fuente::NORMAL) + 24;
            if k as u8 == i {
                return Rect::new(x, self.area.y + 56, w, 30);
            }
            x += w as i32 + 4;
        }
        Rect::new(x, self.area.y + 56, 0, 0)
    }

    fn rect_control(&self, c: Control) -> Rect {
        let fila = CONTROLES.iter().filter(|o| o.pestana() == c.pestana()).position(|o| *o == c).unwrap_or(0) as i32;
        let x = self.area.x + 250;
        let w = (self.area.w as i32 - 270).clamp(80, 320) as u32;
        let alto = if c.campo().is_some() || matches!(c, Control::Avance | Control::Origen | Control::Cara) { 30 } else { 24 };
        Rect::new(x, self.area.y + 110 + fila * 40, w, alto)
    }

    fn rect_boton(&self, aceptar: bool) -> Rect {
        let (w, h) = (110u32, 34u32);
        let y = self.area.bottom() as i32 - h as i32 - 16;
        let x = self.area.right() as i32 - 16 - w as i32 - if aceptar { 0 } else { w as i32 + 10 };
        Rect::new(x, y, w, h)
    }

    fn zona_en(&self, p: Point2D) -> Option<Zona> {
        if self.rect_boton(true).contains(p) {
            return Some(Zona::Aceptar);
        }
        if self.rect_boton(false).contains(p) {
            return Some(Zona::Cancelar);
        }
        if let Some(i) = (0..3).find(|&i| self.rect_pestana(i).contains(p)) {
            return Some(Zona::Pestana(i));
        }
        CONTROLES.into_iter().find(|c| c.pestana() == self.pestana && self.rect_control(*c).contains(p)).map(Zona::Control)
    }

    // ── Edición ──────────────────────────────────────────────────────

    /// Clic en un control que no es de texto: cambia su valor.
    fn tocar(&mut self, c: Control) {
        let g = &mut self.grupo;
        match c {
            Control::Avance => {
                g.herramientas.avance = match g.herramientas.avance {
                    CalculoAvance::DeLaHerramienta => CalculoAvance::DelMaterial,
                    CalculoAvance::DelMaterial => CalculoAvance::PorDefecto,
                    CalculoAvance::PorDefecto => CalculoAvance::AMano,
                    CalculoAvance::AMano => CalculoAvance::DeLaHerramienta,
                }
            }
            Control::Secuencial => g.herramientas.secuencial = !g.herramientas.secuencial,
            Control::CiclosFijos => g.archivos.ciclos_fijos = !g.archivos.ciclos_fijos,
            Control::Repetidas => g.herramientas.avisar_repetidas = !g.herramientas.avisar_repetidas,
            Control::Origen => g.stock.origen = if g.stock.origen == Origen::Esquina { Origen::Centro } else { Origen::Esquina },
            Control::Cara => {
                let i = CARAS_MECANIZADO.iter().position(|x| *x == g.stock.cara).unwrap_or(0);
                g.stock.cara = CARAS_MECANIZADO[(i + 1) % CARAS_MECANIZADO.len()];
            }
            _ => {}
        }
    }

    /// Pasa los campos al grupo. `false` (con el error) si algo no vale.
    fn aplicar(&mut self) -> bool {
        self.error = TextoFijo::vacio();
        let campos = self.campos.todos();
        let texto = |i: usize| campos[i].texto().trim();
        let entero = |i: usize, que: &str| -> Result<u32, TextoFijo<160>> {
            texto(i).parse::<u32>().map_err(|_| {
                let mut e: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(e, "{que}: tiene que ser un número entero.");
                e
            })
        };
        let medida = |i: usize, que: &str| -> Result<Q64, TextoFijo<160>> {
            Q64::leer(sin_coma(texto(i)).como_bytes()).ok_or_else(|| {
                let mut e: TextoFijo<160> = TextoFijo::vacio();
                let _ = write!(e, "{que}: no es una medida válida.");
                e
            })
        };
        let resultado = (|| {
            let ext = texto(1);
            if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(TextoFijo::de("Extensión: solo letras y números (sin punto), por ejemplo «nc»."));
            }
            let programa = entero(3, "Número de programa")?;
            let inicio = entero(4, "Secuencia: inicio")?;
            let paso = entero(5, "Secuencia: paso")?;
            if paso == 0 {
                return Err(TextoFijo::de("Secuencia: el paso no puede ser cero."));
            }
            let z = medida(6, "Z seguro")?;
            if z <= Q64::CERO {
                return Err(TextoFijo::de("Z seguro: tiene que estar arriba de la pieza (mayor que cero)."));
            }
            let sobre = medida(7, "Sobrepasada")?;
            if sobre < Q64::CERO {
                return Err(TextoFijo::de("Sobrepasada: no puede ser negativa."));
            }
            Ok((programa, inicio, paso, z, sobre))
        })();
        match resultado {
            Ok((programa, inicio, paso, z, sobre)) => {
                let g = &mut self.grupo;
                g.archivos.nombre_nc = TextoFijo::de(texto(0));
                g.archivos.extension = TextoFijo::de(texto(1));
                g.archivos.post = TextoFijo::de(texto(2));
                g.herramientas.programa = programa;
                g.herramientas.secuencia_inicio = inicio;
                g.herramientas.secuencia_paso = paso;
                g.stock.z_seguro = z;
                g.stock.sobrepasada = sobre;
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }

    fn mover_foco(&mut self, d: isize) {
        let de_la_pestana: [Control; 6] = core::array::from_fn(|i| CONTROLES.iter().copied().filter(|c| c.pestana() == self.pestana && c.campo().is_some()).nth(i).unwrap_or(Control::NombreNc));
        let n = CONTROLES.iter().filter(|c| c.pestana() == self.pestana && c.campo().is_some()).count();
        if n == 0 {
            return;
        }
        let actual = self.foco.and_then(|f| de_la_pestana[..n].iter().position(|c| *c == f));
        let siguiente = match actual {
            Some(i) => (i as isize + d).rem_euclid(n as isize) as usize,
            None => 0,
        };
        self.foco = Some(de_la_pestana[siguiente]);
        self.marcar_foco();
    }

    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> (bool, Option<RespuestaPropiedades>) {
        self.area = area;
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.zona_en(p);
                let c = h != self.hover;
                self.hover = h;
                (c, None)
            }
            Evento::MouseClick(p) => match self.zona_en(p) {
                Some(Zona::Aceptar) => {
                    if self.aplicar() {
                        (true, Some(RespuestaPropiedades::Aceptar))
                    } else {
                        (true, None)
                    }
                }
                Some(Zona::Cancelar) => (true, Some(RespuestaPropiedades::Cancelar)),
                Some(Zona::Pestana(i)) => {
                    self.pestana = i;
                    self.foco = None;
                    self.marcar_foco();
                    (true, None)
                }
                Some(Zona::Control(c)) => {
                    if c.campo().is_some() {
                        self.foco = Some(c);
                    } else {
                        self.foco = None;
                        self.tocar(c);
                    }
                    self.marcar_foco();
                    (true, None)
                }
                None => (false, None),
            },
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                (false, None)
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) {
                    return (false, None);
                }
                match k {
                    codigo::ESC => return (true, Some(RespuestaPropiedades::Cancelar)),
                    codigo::TAB => {
                        self.mover_foco(if self.teclado.mayus { -1 } else { 1 });
                        return (true, None);
                    }
                    codigo::ENTER | codigo::KP_ENTER => {
                        return if self.aplicar() { (true, Some(RespuestaPropiedades::Aceptar)) } else { (true, None) };
                    }
                    _ => {}
                }
                match self.foco.and_then(|c| c.campo()) {
                    Some(i) => {
                        let t = self.teclado;
                        (self.campos.tecla(i as u8, k, &t), None)
                    }
                    None => (false, None),
                }
            }
            _ => (false, None),
        }
    }

    // ── Dibujo ───────────────────────────────────────────────────────

    pub fn dibujar(&mut self, s: &Surface, p: &Paleta, area: Rect) {
        self.area = area;
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 24, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 90 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(p.fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(area, 12, &caja, NORMAL);
        let s = &s.con_recorte(area);
        let mut titulo: TextoFijo<64> = TextoFijo::vacio();
        let _ = write!(titulo, "Propiedades del grupo de máquina - {}", self.grupo.maquina.nombre());
        let w = ancho_texto_con(titulo.como_str(), &Fuente::NEGRITA) as i32;
        dibujar_texto_con(s, area.x + (area.w as i32 - w) / 2, area.y + 14, titulo.como_str(), &Fuente::NEGRITA, p.texto);
        s.fill_rect(Rect::new(area.x, area.y + 47, area.w, 1), p.borde());
        // Pestañas.
        for i in 0..3u8 {
            let r = self.rect_pestana(i);
            if i == self.pestana {
                s.fill_rounded_rect(r, 6, p.control());
                s.fill_rect(Rect::new(r.x + 6, r.bottom() as i32 - 2, r.w - 12, 2), p.acento);
            } else if self.hover == Some(Zona::Pestana(i)) {
                s.fill_rounded_rect(r, 6, p.control_hover());
            }
            dibujar_texto_con(s, r.x + 12, r.y + 6, PESTANAS[i as usize], &Fuente::NORMAL, if i == self.pestana { p.texto } else { p.texto_tenue });
        }
        // Formulario.
        let g = self.grupo;
        for c in CONTROLES.into_iter().filter(|c| c.pestana() == self.pestana) {
            let r = self.rect_control(c);
            dibujar_texto_con(s, area.x + 24, r.y + 6, c.etiqueta(), &Fuente::PEQUENA, p.texto_tenue);
            match c.campo() {
                Some(i) => self.campos.dibujar_en(s, p, i as u8, r, ""),
                None => {
                    let fondo = if self.hover == Some(Zona::Control(c)) { p.control_hover() } else { p.control() };
                    match c {
                        Control::Secuencial | Control::Repetidas | Control::CiclosFijos => {
                            let on = match c {
                                Control::Secuencial => g.herramientas.secuencial,
                                Control::Repetidas => g.herramientas.avisar_repetidas,
                                _ => g.archivos.ciclos_fijos,
                            };
                            let caja = Rect::new(r.x, r.y + 2, 20, 20);
                            s.fill_rounded_rect(caja, 4, if on { p.acento } else { fondo });
                            if on {
                                crate::iconos::ACEPTAR.dibujar(s, caja.centro().x, caja.centro().y, 14, p.sobre_acento, p.sobre_acento);
                            }
                        }
                        _ => {
                            s.fill_rounded_rect(r, 6, fondo);
                            let t = match c {
                                Control::Avance => nombre_avance(g.herramientas.avance),
                                Control::Origen => if g.stock.origen == Origen::Centro { "Centro del material" } else { "Esquina del material" },
                                _ => cara_nombre(g.stock.cara),
                            };
                            let mut tt: TextoFijo<64> = TextoFijo::vacio();
                            let _ = write!(tt, "{t}   (clic cambia)");
                            dibujar_texto_con(s, r.x + 10, r.y + 6, tt.como_str(), &Fuente::PEQUENA, p.texto);
                        }
                    }
                }
            }
        }
        // Stock: las medidas son las del material del trabajo.
        if self.pestana == 2 {
            let m = &self.material;
            let mut t: TextoFijo<128> = TextoFijo::vacio();
            let _ = write!(t, "Material: {} · {} × {} × {} mm (se cambia en la pestaña Material)", m.nombre.como_str(), q(m.largo).como_str(), q(m.ancho).como_str(), q(m.espesor).como_str());
            dibujar_texto_con(s, area.x + 24, area.y + 110 + 4 * 40 + 8, t.como_str(), &Fuente::PEQUENA, p.texto_tenue);
        }
        // Error y botones.
        if !self.error.esta_vacio() {
            let r = Rect::new(area.x + 20, self.rect_boton(true).y - 44, area.w - 40, 32);
            s.fill_rounded_rect(r, 6, mezclar(p.destructivo, p.fondo, if p.oscura { 46 } else { 70 }));
            dibujar_texto_con(s, r.x + 12, r.y + 7, self.error.como_str(), &Fuente::PEQUENA, p.texto);
        }
        for (aceptar, t) in [(false, "Cancelar"), (true, "Aceptar")] {
            let r = self.rect_boton(aceptar);
            let hover = self.hover == Some(if aceptar { Zona::Aceptar } else { Zona::Cancelar });
            let fondo = match (aceptar, hover) {
                (true, true) => p.acento_hover(),
                (true, false) => p.acento,
                (false, true) => p.control_hover(),
                (false, false) => p.control(),
            };
            s.fill_rounded_rect(r, 8, fondo);
            let tw = ancho_texto_con(t, &Fuente::NORMAL) as i32;
            dibujar_texto_con(s, r.x + (r.w as i32 - tw) / 2, r.y + 7, t, &Fuente::NORMAL, if aceptar { p.sobre_acento } else { p.texto });
        }
    }
}

/// «12,5» → «12.5», sin alloc.
fn sin_coma(t: &str) -> TextoFijo<32> {
    let mut r: TextoFijo<32> = TextoFijo::vacio();
    for ch in t.chars() {
        let mut b = [0u8; 4];
        r.agregar(if ch == ',' { "." } else { ch.encode_utf8(&mut b) });
    }
    r
}

fn cara_nombre(c: CaraMecanizado) -> &'static str {
    c.nombre()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gestor::TipoMaquina;
    use cam_biblioteca::proceso::Proceso;

    fn ventana() -> VentanaPropiedades<'static> {
        extern crate std;
        let g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaPropiedades::nueva(Teclado::default(), g, Proceso::default().material, tensores);
        v.abrir(&g, Proceso::default().material, 0);
        v.area = Rect::new(0, 0, 700, 560);
        v
    }

    fn escribir(v: &mut VentanaPropiedades, c: Control, t: &str) {
        assert!(v.campos.poner(c.campo().unwrap() as u8, t));
    }

    #[test]
    fn valida_antes_de_aceptar() {
        let mut v = ventana();
        escribir(&mut v, Control::Extension, ".nc");
        assert!(!v.aplicar());
        assert!(v.error().contains("Extensión"));
        escribir(&mut v, Control::Extension, "tap");
        escribir(&mut v, Control::ZSeguro, "0");
        assert!(!v.aplicar() && v.error().contains("Z seguro"));
        escribir(&mut v, Control::ZSeguro, "12,5");
        escribir(&mut v, Control::SecuenciaPaso, "0");
        assert!(!v.aplicar() && v.error().contains("paso"));
        escribir(&mut v, Control::SecuenciaPaso, "5");
        escribir(&mut v, Control::NombreNc, "tapa 3");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.archivos.extension.como_str(), "tap");
        assert_eq!(v.grupo.archivos.nombre_nc.como_str(), "tapa 3");
        assert_eq!(v.grupo.stock.z_seguro, Q64::de_fraccion(25, 2));
        assert_eq!(v.grupo.herramientas.secuencia_paso, 5);
    }

    #[test]
    fn se_escribe_tecleando_con_acentos() {
        extern crate std;
        let g = GrupoMaquina::nuevo(TipoMaquina::Fresadora, Proceso::default().setup);
        let tensores = std::vec::Vec::leak(std::vec![TensorWidget::nuevo(); CAMPOS]);
        let mut v = VentanaPropiedades::nueva(Teclado::nuevo(componentes::teclado::Distribucion::Latinoamerica), g, Proceso::default().material, tensores);
        v.abrir(&g, Proceso::default().material, 0);
        let area = Rect::new(0, 0, 700, 560);
        v.area = area;
        escribir(&mut v, Control::NombreNc, "");
        // Un clic en el campo le da el foco; la tecla muerta y la «e» dan «é».
        let r = v.rect_control(Control::NombreNc).centro();
        v.procesar(&Evento::MouseClick(r), area);
        for k in [26, 18, 30] {
            v.procesar(&Evento::TeclaPresionada(k), area);
        }
        assert_eq!(v.campos.campo(0).texto(), "éa");
        assert_eq!(v.campos.foco(), Some(0));
        // Retroceso borra la última.
        v.procesar(&Evento::TeclaPresionada(codigo::RETROCESO), area);
        assert_eq!(v.campos.campo(0).texto(), "é");
        assert!(v.aplicar(), "{}", v.error());
        assert_eq!(v.grupo.archivos.nombre_nc.como_str(), "é");
    }

    #[test]
    fn clics_en_pestanas_y_selectores() {
        let mut v = ventana();
        let clic = |v: &mut VentanaPropiedades, p: Point2D| v.procesar(&Evento::MouseClick(p), Rect::new(0, 0, 700, 560));
        let t = v.rect_pestana(2).centro();
        clic(&mut v, t);
        assert_eq!(v.pestana, 2);
        let origen = v.rect_control(Control::Origen).centro();
        clic(&mut v, origen);
        assert_eq!(v.grupo.stock.origen, Origen::Centro);
        let cara = v.rect_control(Control::Cara).centro();
        clic(&mut v, cara);
        assert_eq!(v.grupo.stock.cara, CaraMecanizado::Abajo);
        let t = v.rect_pestana(1).centro();
        clic(&mut v, t);
        let sec = v.rect_control(Control::Secuencial).centro();
        clic(&mut v, sec);
        assert!(!v.grupo.herramientas.secuencial);
        let t = v.rect_boton(true).centro();
        let (_, r) = clic(&mut v, t);
        assert_eq!(r, Some(RespuestaPropiedades::Aceptar));
        let (_, r) = v.procesar(&Evento::TeclaPresionada(codigo::ESC), Rect::new(0, 0, 700, 560));
        assert_eq!(r, Some(RespuestaPropiedades::Cancelar));
    }
}
