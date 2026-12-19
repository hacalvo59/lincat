//! **Arrastrar y soltar texto:** apretar sobre la selección y arrastrar la lleva a otro lugar
//! (con Ctrl apretado al soltar, la copia). Mientras se arrastra, una raya muestra dónde caerá.
//! Un clic sin moverse deja el cursor ahí, como siempre. [`soltar_texto`](Editor::soltar_texto)
//! recibe texto que otro widget suelta sobre el editor.
//!
//! Mover es un solo paso de deshacer. El texto se lleva por la cola del almacén (sin memoria
//! aparte); si no hay lugar, no se mueve y lo dice.

use super::Editor;
use motor::Point2D;

/// Lo que está pasando con el arrastre de texto.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Arrastre {
    Nada,
    /// Se apretó sobre la selección en esta posición (todavía no se movió).
    Pendiente(usize),
    /// Se está arrastrando: caería en esta posición.
    Moviendo(usize),
}

impl Editor<'_> {
    /// ¿Cae `pos` dentro de la selección (sin contar sus bordes)?
    fn dentro_de_seleccion(&self, pos: usize) -> bool {
        let (sa, sb) = self.seleccion();
        sa < sb && pos > sa && pos < sb
    }

    /// Un clic en `pos`: si cae sobre la selección, puede empezar un arrastre. `true` si lo
    /// tomó (y el cursor no se mueve todavía).
    pub(crate) fn apretar_para_arrastrar(&mut self, pos: usize) -> bool {
        let (sa, sb) = self.seleccion();
        if self.solo_lectura || sa == sb || pos < sa || pos > sb || self.teclado.mayus {
            return false;
        }
        self.arrastre = Arrastre::Pendiente(pos);
        true
    }

    /// El puntero se movió con el botón apretado: actualiza dónde caería. `true` si es un arrastre
    /// de texto.
    pub(crate) fn mover_arrastre(&mut self, pos: usize) -> bool {
        match self.arrastre {
            Arrastre::Nada => false,
            Arrastre::Pendiente(p0) if p0 == pos => true,
            _ => {
                self.arrastre = Arrastre::Moviendo(pos);
                true
            }
        }
    }

    /// Se soltó el botón. `true` si había un arrastre de texto (hecho o solo un clic).
    pub(crate) fn soltar_arrastre(&mut self) -> bool {
        let a = core::mem::replace(&mut self.arrastre, Arrastre::Nada);
        match a {
            Arrastre::Nada => false,
            Arrastre::Pendiente(p) => {
                // Fue un clic: el cursor va ahí.
                self.ir_a(p, false);
                true
            }
            Arrastre::Moviendo(destino) => {
                let copiar = self.teclado.ctrl;
                if !self.dentro_de_seleccion(destino) {
                    self.llevar_seleccion(destino, copiar);
                }
                true
            }
        }
    }

    /// Lleva (o copia) la selección a `destino`. Queda seleccionado el texto en su lugar nuevo.
    pub fn llevar_seleccion(&mut self, destino: usize, copiar: bool) -> bool {
        let (sa, sb) = self.seleccion();
        let m = sb - sa;
        let cap = self.buf.len();
        if self.solo_lectura || m == 0 || destino > self.n || self.n + 2 * m > cap || (!copiar && destino > sa && destino < sb) {
            return false;
        }
        // El texto a la cola (las copias: la cola está más allá del texto, no se pisan).
        self.buf.copy_within(sa..sb, cap - m);
        self.grupo = self.grupo.wrapping_add(1);
        let nuevo = if copiar {
            self.insertar_desde_cola(destino, m);
            destino
        } else if destino >= sb {
            // Primero lo de más abajo, así lo de arriba no se corre.
            self.insertar_desde_cola(destino, m);
            self.borrar_rango(sa, sb);
            destino - m
        } else {
            self.borrar_rango(sa, sb);
            self.insertar_desde_cola(destino, m);
            destino
        };
        self.grupo = self.grupo.wrapping_add(1);
        self.tocado();
        self.ir_a(nuevo, false);
        self.ir_a(nuevo + m, true);
        true
    }

    /// Otro widget suelta `texto` sobre el editor en el punto `p`: se inserta ahí (un paso de
    /// deshacer) y queda seleccionado. `false` si `p` cae fuera, si no entra o es de solo lectura.
    pub fn soltar_texto(&mut self, p: Point2D, texto: &[u8]) -> bool {
        if self.solo_lectura || !self.area.contains(p) {
            return false;
        }
        let pos = self.posicion_en(p);
        self.ir_a(pos, false);
        self.grupo = self.grupo.wrapping_add(1);
        if !self.insertar(texto) {
            return false;
        }
        self.ir_a(pos, false);
        self.ir_a(pos + texto.len(), true);
        true
    }

    /// Dónde caería el texto que se arrastra (para dibujar la raya).
    pub(crate) fn destino_arrastre(&self) -> Option<usize> {
        match self.arrastre {
            Arrastre::Moviendo(d) if !self.dentro_de_seleccion(d) => Some(d),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::{editor, txt};
    use crate::{ALTO_LINEA, MARGEN};
    use bus::Evento;
    use motor::Point2D;
    use rustgraph_texto::x_columna;
    use std::vec;
    extern crate std;

    fn punto(e: &crate::Editor, linea: i32, col: u32) -> Point2D {
        let x = e.area.x + e.ancho_numeros() + MARGEN + x_columna(&e.fuente, col);
        Point2D::new(x, e.area.y + MARGEN + linea * ALTO_LINEA + ALTO_LINEA / 2)
    }

    #[test]
    fn arrastrar_lleva_y_ctrl_copia() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10\nG0 Z5\nM30");
        let area = e.area;
        // Seleccionar «X10» y llevarlo al final de la línea 2.
        e.ir_a(3, false);
        e.ir_a(6, true);
        e.procesar(&Evento::MouseClick(punto(&e, 0, 4)), area);
        assert_eq!(e.seleccion(), (3, 6), "apretar sobre la selección no la pierde");
        e.procesar(&Evento::MouseMove(punto(&e, 1, 5)), area);
        assert_eq!(e.destino_arrastre(), Some(12));
        e.procesar(&Evento::MouseSuelto(punto(&e, 1, 5)), area);
        assert_eq!(txt(&e), "G1 \nG0 Z5X10\nM30");
        assert_eq!(e.texto_seleccionado(), b"X10");
        // Un paso de deshacer.
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G1 X10\nG0 Z5\nM30");
        // Con Ctrl, copia (hacia arriba).
        e.ir_a(13, false);
        e.ir_a(16, true);
        e.procesar(&Evento::MouseClick(punto(&e, 2, 1)), area);
        e.procesar(&Evento::MouseMove(punto(&e, 0, 0)), area);
        e.teclado.ctrl = true;
        e.procesar(&Evento::MouseSuelto(punto(&e, 0, 0)), area);
        e.teclado.ctrl = false;
        assert_eq!(txt(&e), "M30G1 X10\nG0 Z5\nM30");
        assert_eq!(e.texto_seleccionado(), b"M30");
    }

    #[test]
    fn un_clic_sin_moverse_y_soltar_desde_afuera() {
        let mut b = vec![0u8; crate::bytes_memoria(1024)];
        let mut e = editor(&mut b, "G1 X10\nM30");
        let area = e.area;
        e.ir_a(3, false);
        e.ir_a(6, true);
        let p = punto(&e, 0, 4);
        e.procesar(&Evento::MouseClick(p), area);
        e.procesar(&Evento::MouseSuelto(p), area);
        assert_eq!(e.seleccion(), (4, 4));
        // Soltar dentro de la selección no hace nada.
        e.ir_a(0, false);
        e.ir_a(6, true);
        e.procesar(&Evento::MouseClick(punto(&e, 0, 2)), area);
        e.procesar(&Evento::MouseMove(punto(&e, 0, 4)), area);
        assert_eq!(e.destino_arrastre(), None);
        e.procesar(&Evento::MouseSuelto(punto(&e, 0, 4)), area);
        assert_eq!(txt(&e), "G1 X10\nM30");
        // Texto que suelta otro widget.
        assert!(e.soltar_texto(punto(&e, 1, 3), b" ; fin"));
        assert_eq!(txt(&e), "G1 X10\nM30 ; fin");
        assert_eq!(e.texto_seleccionado(), b" ; fin");
        assert!(!e.soltar_texto(Point2D::new(-5, -5), b"x"));
        assert!(e.deshacer());
        assert_eq!(txt(&e), "G1 X10\nM30");
    }

    #[test]
    fn sin_lugar_no_se_mueve() {
        let mut b = vec![0u8; crate::bytes_memoria(12)];
        let mut e = editor(&mut b, "abcdef\nghij");
        e.ir_a(0, false);
        e.ir_a(6, true);
        assert!(!e.llevar_seleccion(11, false));
        assert_eq!(txt(&e), "abcdef\nghij");
    }
}
