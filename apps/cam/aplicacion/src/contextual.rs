//! Menú del botón derecho: las herramientas que sirven para lo que está
//! elegido (o para la vista, si no hay nada).

use crate::cinta::Comando;
use crate::config::TextoFijo;
use crate::iconos::Ico;
use rustgraph_aspecto::{mezclar, Paleta};
use bus::Evento;
use componentes::teclado::codigo;
use motor::{Point2D, Rect};
use rustgraph_render::{Capa, Estilo, Lado, Pintura, Rgb, Surface, NORMAL};
use rustgraph_texto::{ancho_texto_con, dibujar_texto_con, Fuente};

pub const MAX_OPCIONES: usize = 32;
const ALTO_OPCION: i32 = 26;
const ALTO_TITULO: i32 = 26;
const ALTO_SEPARADOR: i32 = 9;

#[derive(Copy, Clone)]
pub struct Opcion {
    pub cmd: Comando,
    pub texto: &'static str,
    pub icono: Ico,
    /// Línea separadora antes de esta opción.
    pub separador: bool,
}

pub struct MenuContextual {
    abierto: bool,
    caja: Rect,
    titulo: TextoFijo<48>,
    opciones: [Option<Opcion>; MAX_OPCIONES],
    n: usize,
    hover: Option<usize>,
}

impl MenuContextual {
    pub const fn nuevo() -> Self {
        Self { abierto: false, caja: Rect { x: 0, y: 0, w: 0, h: 0 }, titulo: TextoFijo::vacio(), opciones: [None; MAX_OPCIONES], n: 0, hover: None }
    }

    pub fn esta_abierto(&self) -> bool {
        self.abierto
    }

    pub fn cerrar(&mut self) {
        self.abierto = false;
        self.hover = None;
    }

    /// Empieza a armar el menú (después: [`agregar`](Self::agregar) y [`mostrar`](Self::mostrar)).
    pub fn empezar(&mut self, titulo: &str) {
        self.titulo = TextoFijo::de(titulo);
        self.n = 0;
        self.hover = None;
    }

    pub fn fijar_titulo(&mut self, titulo: &str) {
        self.titulo = TextoFijo::de(titulo);
    }

    pub fn agregar(&mut self, cmd: Comando, texto: &'static str, icono: Ico, separador: bool) {
        if self.n < MAX_OPCIONES {
            self.opciones[self.n] = Some(Opcion { cmd, texto, icono, separador: separador && self.n > 0 });
            self.n += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    /// Abre el menú con su esquina en `p`, sin salirse de `pantalla`.
    pub fn mostrar(&mut self, p: Point2D, pantalla: Rect) {
        if self.n == 0 {
            return;
        }
        let mut w = ancho_texto_con(self.titulo.como_str(), &Fuente::NEGRITA) as i32 + 24;
        let mut h = ALTO_TITULO + 8;
        for o in self.opciones[..self.n].iter().flatten() {
            w = w.max(ancho_texto_con(o.texto, &Fuente::PEQUENA) as i32 + 52);
            h += ALTO_OPCION + if o.separador { ALTO_SEPARADOR } else { 0 };
        }
        let w = w.max(190);
        let x = p.x.min(pantalla.right() as i32 - w - 4).max(pantalla.x + 4);
        let y = p.y.min(pantalla.bottom() as i32 - h - 4).max(pantalla.y + 4);
        self.caja = Rect::new(x, y, w as u32, h as u32);
        self.abierto = true;
    }

    fn rect_opcion(&self, i: usize) -> Rect {
        let mut y = self.caja.y + ALTO_TITULO + 4;
        for (k, o) in self.opciones[..self.n].iter().flatten().enumerate() {
            if o.separador {
                y += ALTO_SEPARADOR;
            }
            if k == i {
                return Rect::new(self.caja.x + 4, y, self.caja.w - 8, ALTO_OPCION as u32);
            }
            y += ALTO_OPCION;
        }
        Rect::new(0, 0, 0, 0)
    }

    fn opcion_en(&self, p: Point2D) -> Option<usize> {
        (0..self.n).find(|&i| self.rect_opcion(i).contains(p))
    }

    /// Centro de la opción con ese texto (para las pruebas).
    pub fn centro_de(&self, texto: &str) -> Option<Point2D> {
        (0..self.n).find(|&i| self.opciones[i].is_some_and(|o| o.texto == texto)).map(|i| self.rect_opcion(i).centro())
    }

    /// ¿Tiene una opción con ese texto?
    pub fn tiene(&self, texto: &str) -> bool {
        self.centro_de(texto).is_some()
    }

    /// Con el menú abierto se queda con todo: `(redibujar, comando elegido)`.
    pub fn procesar(&mut self, ev: &Evento) -> (bool, Option<Comando>) {
        match *ev {
            Evento::MouseMove(p) => {
                let h = self.opcion_en(p);
                let cambio = h != self.hover;
                self.hover = h;
                (cambio, None)
            }
            Evento::MouseClick(p) => {
                let elegido = self.opcion_en(p).and_then(|i| self.opciones[i]).map(|o| o.cmd);
                if elegido.is_some() || !self.caja.contains(p) {
                    self.cerrar();
                }
                (true, elegido)
            }
            Evento::MouseAuxClick(_) => {
                self.cerrar();
                (true, None)
            }
            Evento::TeclaPresionada(codigo::ESC) => {
                self.cerrar();
                (true, None)
            }
            Evento::TeclaPresionada(codigo::ABAJO) => {
                self.hover = Some(self.hover.map_or(0, |i| (i + 1) % self.n));
                (true, None)
            }
            Evento::TeclaPresionada(codigo::ARRIBA) => {
                self.hover = Some(self.hover.map_or(self.n - 1, |i| (i + self.n - 1) % self.n));
                (true, None)
            }
            Evento::TeclaPresionada(codigo::ENTER | codigo::KP_ENTER) => {
                let elegido = self.hover.and_then(|i| self.opciones[i]).map(|o| o.cmd);
                self.cerrar();
                (true, elegido)
            }
            _ => (false, None),
        }
    }

    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        if !self.abierto {
            return;
        }
        let fondo = if p.oscura { mezclar(Rgb::new(255, 255, 255), p.fondo, 14) } else { p.vista };
        let caja = Estilo::vacio()
            .con(Capa::Sombra { dx: 0, dy: 6, blur: 18, spread: 0, color: Rgb::new(0, 0, 0), alpha: if p.oscura { 170 } else { 70 } }, NORMAL)
            .con(Capa::Relleno(Pintura::Solido(fondo)), NORMAL)
            .con(Capa::Borde { grosor: 1, pintura: Pintura::Solido(p.borde()), lado: Lado::Dentro }, NORMAL);
        s.pintar_estilo(self.caja, 8, &caja, NORMAL);
        dibujar_texto_con(s, self.caja.x + 12, self.caja.y + 6, self.titulo.como_str(), &Fuente::NEGRITA, p.texto_tenue);
        s.fill_rect(Rect::new(self.caja.x + 8, self.caja.y + ALTO_TITULO + 1, self.caja.w - 16, 1), p.borde());
        for (i, o) in self.opciones[..self.n].iter().flatten().enumerate() {
            let r = self.rect_opcion(i);
            if o.separador {
                s.fill_rect(Rect::new(r.x + 6, r.y - ALTO_SEPARADOR / 2 - 1, r.w - 12, 1), p.borde());
            }
            let sel = self.hover == Some(i);
            if sel {
                s.fill_rounded_rect(r, 5, p.acento);
            }
            let (base, acento) = if sel { (p.sobre_acento, p.sobre_acento) } else { (p.texto, p.acento) };
            o.icono.dibujar(s, r.x + 16, r.centro().y, 16, base, acento);
            dibujar_texto_con(s, r.x + 34, r.y + 4, o.texto, &Fuente::PEQUENA, if sel { p.sobre_acento } else { p.texto });
        }
    }
}
