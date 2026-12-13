//! **Cambiar de tamaño sin perder lo escrito:** al mover el divisor o mostrar un panel, la
//! terminal cambia de columnas y filas. Lo que ya estaba (la salida de cargo, sus errores)
//! queda: cada fila se corta o se completa al ancho nuevo y lo último queda abajo, con el
//! cursor en su renglón. La pantalla alternativa (la de los programas de pantalla completa) sí
//! se borra: el programa la vuelve a dibujar al recibir el aviso del cambio.
//!
//! Todo se hace dentro de la misma memoria: se ordena el anillo (lo más viejo primero), se
//! cambia el ancho fila por fila y se mueve el bloque a su lugar nuevo.

use super::{celdas_memoria, ErrorTerminal, Terminal, CELDA_VACIA};

impl Terminal<'_> {
    /// Cambia el tamaño conservando el historial y la pantalla (lo que entre). `Err` si la
    /// pantalla nueva no entra en la memoria.
    pub fn redimensionar(&mut self, ancho: u16, alto: u16) -> Result<(), ErrorTerminal> {
        if ancho == 0 || alto == 0 {
            return Err(ErrorTerminal::Medida);
        }
        let necesario = celdas_memoria(ancho, alto, 0);
        if self.celdas.len() < necesario {
            return Err(ErrorTerminal::NoEntra { necesario, capacidad: self.celdas.len() });
        }
        if (ancho, alto) == (self.ancho, self.alto) {
            return Ok(());
        }
        let (a0, h0, n0) = (self.ancho as usize, self.alto as usize, self.filas_anillo as usize);
        let (a1, h1) = (ancho as usize, alto as usize);
        let largo = self.celdas.len();
        let hist = self.en_historial as usize;
        // Las filas que valen: el historial y la pantalla normal hasta su última fila escrita
        // (o la del cursor).
        let escrita = |t: &Self, y: usize| {
            let i = (h0 + (t.base as usize + y) % n0) * a0;
            t.celdas[i..i + a0].iter().any(|c| *c != CELDA_VACIA)
        };
        let mut en_pantalla = (0..h0).rev().find(|&y| escrita(self, y)).map_or(0, |y| y + 1);
        if !self.alterna {
            en_pantalla = en_pantalla.max(self.cy as usize + 1);
        }
        let usadas = hist + en_pantalla;
        let cursor = hist + self.cy as usize; // la fila del cursor, contando desde la más vieja
        // 1. El anillo en orden: la fila más vieja primero.
        let base0 = h0 * a0;
        let anillo = &mut self.celdas[base0..base0 + n0 * a0];
        anillo.rotate_left((self.base as usize + n0 - hist) % n0 * a0);
        // Las que entran (con el ancho nuevo, mientras se arma y en el anillo nuevo); se pierden
        // las más viejas.
        let n1 = largo / a1 - h1;
        let k = usadas.min(n1).min((largo - base0) / a1);
        let primera = usadas - k;
        anillo.rotate_left(primera * a0);
        // 2. Cada fila al ancho nuevo (si se angosta, de arriba abajo; si se ensancha, de abajo
        // arriba: así nada se pisa antes de moverse).
        let c = &mut *self.celdas;
        if a1 <= a0 {
            for j in 0..k {
                c.copy_within(base0 + j * a0..base0 + j * a0 + a1, base0 + j * a1);
            }
        } else {
            for j in (0..k).rev() {
                c.copy_within(base0 + j * a0..base0 + (j + 1) * a0, base0 + j * a1);
                c[base0 + j * a1 + a0..base0 + (j + 1) * a1].fill(CELDA_VACIA);
            }
        }
        // 3. El bloque a su lugar (después de la pantalla alternativa nueva); lo demás, en blanco.
        let base1 = h1 * a1;
        c.copy_within(base0..base0 + k * a1, base1);
        c[..base1].fill(CELDA_VACIA);
        c[base1 + k * a1..].fill(CELDA_VACIA);
        // Lo último queda abajo: lo que no entra en la pantalla pasa al historial.
        let arriba = k.saturating_sub(h1);
        self.ancho = ancho;
        self.alto = alto;
        self.filas_anillo = n1 as u32;
        self.base = arriba as u32;
        self.en_historial = arriba as u32;
        let ultima = (alto - 1) as usize;
        self.cy = cursor.saturating_sub(primera + arriba).min(ultima) as u16;
        self.cx = self.cx.min(ancho - 1);
        self.guardado.cx = self.guardado.cx.min(ancho - 1);
        self.guardado.cy = self.guardado.cy.min(alto - 1);
        self.salto_pendiente = false;
        self.arriba = 0;
        self.abajo = alto - 1;
        self.vista = 0;
        self.version += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::pruebas::memoria;
    use crate::Terminal;
    extern crate std;
    use std::string::String;
    use std::vec::Vec;

    /// El historial (lo más viejo primero) y la pantalla, sin los blancos del final.
    fn todo(t: &Terminal) -> Vec<String> {
        let fila = |f: &[crate::Celda]| f.iter().map(|c| c.c).collect::<String>().trim_end().into();
        let mut v: Vec<String> = (1..=t.lineas_historial()).rev().map(|h| fila(t.fila_historial(h).unwrap())).collect();
        v.extend((0..t.alto()).map(|y| fila(t.fila(y))));
        v
    }

    #[test]
    fn al_cambiar_de_tamano_lo_escrito_queda() {
        let mut m = memoria(10, 3, 6);
        let mut t = Terminal::nueva(&mut m, 10, 3).unwrap();
        t.recibir(b"uno\r\ndos\r\ntres\r\ncuatro\r\n$ ");
        assert_eq!(todo(&t), ["uno", "dos", "tres", "cuatro", "$"]);
        // Más alta: todo en la pantalla, el cursor sigue detrás del «$ ».
        t.redimensionar(10, 6).unwrap();
        assert_eq!(todo(&t), ["uno", "dos", "tres", "cuatro", "$", ""]);
        assert_eq!(t.cursor(), (2, 4));
        t.recibir(b"ls");
        assert_eq!(todo(&t)[4], "$ ls");
        // Más angosta: se corta; más baja: lo de arriba pasa al historial.
        t.redimensionar(3, 2).unwrap();
        assert_eq!(todo(&t), ["uno", "dos", "tre", "cua", "$ l"]);
        assert_eq!((t.lineas_historial(), t.cursor()), (3, (2, 1)));
        // Más ancha otra vez: lo cortado no vuelve, pero el resto queda y se escribe bien.
        t.redimensionar(8, 3).unwrap();
        assert_eq!(todo(&t), ["uno", "dos", "tre", "cua", "$ l"]);
        t.recibir(b"\r\nfin");
        assert_eq!(todo(&t)[5..], ["fin"]);
        assert_eq!(t.cursor(), (3, 2));
    }

    #[test]
    fn el_historial_lleno_y_la_pantalla_alternativa() {
        let mut m = memoria(6, 2, 3);
        let mut t = Terminal::nueva(&mut m, 6, 2).unwrap();
        for i in 0..20u8 {
            t.recibir(&[b'a' + i, b'\r', b'\n']);
        }
        // El anillo dio vueltas: se ordena antes de cambiar.
        let antes = todo(&t);
        t.redimensionar(4, 2).unwrap();
        assert_eq!(todo(&t), antes);
        // Más ancho que lo que entra con todo el historial: se pierden las más viejas.
        t.redimensionar(10, 2).unwrap();
        let despues = todo(&t);
        assert_eq!(despues, antes[antes.len() - 2..], "solo entran la pantalla: «t» y el renglón del cursor");
        // En la pantalla alternativa: se borra (el programa la redibuja), lo normal queda.
        t.recibir(b"\x1b[?1049hTOP");
        t.redimensionar(7, 2).unwrap();
        assert!((0..2).all(|y| t.fila(y).iter().all(|c| c.c == ' ')));
        t.recibir(b"\x1b[?1049l");
        assert!(todo(&t).iter().any(|l| l == "t"), "{:?}", todo(&t));
    }
}
