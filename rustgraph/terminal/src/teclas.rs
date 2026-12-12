//! **Lo que va al programa:** cada tecla como la espera un programa de terminal (Enter es `\r`,
//! Retroceso es 127, las flechas son `ESC [ A`…, Ctrl+letra es su control) y los eventos del
//! ratón y del teclado de RustGraph.

use super::Terminal;
use bus::Evento;
use motor::Rect;
use rustgraph_teclado::codigo;

impl Terminal<'_> {
    /// Los bytes de una tecla (con los modificadores del teclado). 0 si no manda nada. Las
    /// teclas muertas se componen acá (`´` + `a` manda `á`), por eso pide `&mut`.
    pub fn bytes_de_tecla(&mut self, k: u32, salida: &mut [u8; 8]) -> usize {
        use codigo::*;
        let t = self.teclado;
        let flecha = |l: u8, s: &mut [u8; 8]| -> usize {
            s[0] = 0x1B;
            s[1] = if self.teclas_app { b'O' } else { b'[' };
            s[2] = l;
            3
        };
        let tilde = |n: &[u8], s: &mut [u8; 8]| -> usize {
            s[0] = 0x1B;
            s[1] = b'[';
            s[2..2 + n.len()].copy_from_slice(n);
            s[2 + n.len()] = b'~';
            3 + n.len()
        };
        match k {
            ENTER | KP_ENTER => {
                salida[0] = b'\r';
                1
            }
            RETROCESO => {
                salida[0] = 0x7F;
                1
            }
            TAB if t.mayus => {
                salida[..3].copy_from_slice(b"\x1b[Z");
                3
            }
            TAB => {
                salida[0] = b'\t';
                1
            }
            ESC => {
                salida[0] = 0x1B;
                1
            }
            ARRIBA => flecha(b'A', salida),
            ABAJO => flecha(b'B', salida),
            DERECHA => flecha(b'C', salida),
            IZQUIERDA => flecha(b'D', salida),
            INICIO => flecha(b'H', salida),
            FIN => flecha(b'F', salida),
            SUPRIMIR => tilde(b"3", salida),
            RE_PAG => tilde(b"5", salida),
            AV_PAG => tilde(b"6", salida),
            _ => {
                if t.ctrl {
                    // Ctrl+letra: su control (Ctrl+C = 3); Ctrl+Espacio = 0.
                    if k == ESPACIO {
                        salida[0] = 0;
                        return 1;
                    }
                    return match t.letra(k) {
                        Some(c) => {
                            salida[0] = c as u8 - b'a' + 1;
                            1
                        }
                        None => 0,
                    };
                }
                let alt = t.alt;
                let mut sin_alt = rustgraph_teclado::Teclado { alt: false, ..t };
                let e = sin_alt.escribir(k);
                self.teclado.muerta = sin_alt.muerta;
                if e.es_nada() {
                    return 0;
                }
                // Alt+tecla: ESC y la tecla (como esperan los programas).
                let mut n = 0;
                if alt {
                    salida[0] = 0x1B;
                    n = 1;
                }
                for c in e {
                    n += c.encode_utf8(&mut salida[n..]).len();
                }
                n
            }
        }
    }

    /// Un evento sobre `area`: las teclas van al programa ([`para_enviar`](Self::para_enviar)),
    /// la rueda mira el historial, el clic da el foco. `true` si hay que redibujar.
    pub fn procesar(&mut self, ev: &Evento, area: Rect) -> bool {
        match *ev {
            Evento::MouseClick(p) => {
                let antes = self.foco;
                self.foco = area.contains(p);
                self.foco != antes
            }
            Evento::Rueda(d) => {
                self.desplazar(3 * d);
                true
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
                false
            }
            Evento::TeclaPresionada(k) => {
                if self.teclado.registrar(k, true) || !self.foco {
                    return false;
                }
                // Mayús+RePág / Mayús+AvPág miran el historial sin mandar nada.
                if self.teclado.mayus && (k == codigo::RE_PAG || k == codigo::AV_PAG) {
                    let paso = self.alto as i32 - 1;
                    self.desplazar(if k == codigo::RE_PAG { paso } else { -paso });
                    return true;
                }
                // Ctrl+Mayús+V pega (Ctrl+V solo es del programa).
                if self.teclado.ctrl && self.teclado.mayus && self.teclado.letra(k) == Some('v') {
                    self.pegar();
                    return false;
                }
                let mut b = [0u8; 8];
                let n = self.bytes_de_tecla(k, &mut b);
                if n > 0 {
                    self.enviar(&b[..n]);
                    // Escribir vuelve a la pantalla.
                    if self.vista > 0 {
                        self.vista = 0;
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::pruebas::memoria;
    use crate::Terminal;
    use bus::Evento;
    use motor::Rect;
    use rustgraph_teclado::codigo;

    fn teclas(t: &mut Terminal, ks: &[u32]) -> std::vec::Vec<u8> {
        let area = Rect::new(0, 0, 100, 100);
        for &k in ks {
            t.procesar(&Evento::TeclaPresionada(k), area);
            t.procesar(&Evento::TeclaLiberada(k), area);
        }
        let v = t.para_enviar().to_vec();
        let n = v.len();
        t.enviado(n);
        v
    }
    extern crate std;

    #[test]
    fn teclas_como_las_espera_un_programa() {
        let mut m = memoria(10, 3, 5);
        let mut t = Terminal::nueva(&mut m, 10, 3).unwrap();
        t.foco = true;
        assert_eq!(teclas(&mut t, &[38, 31, codigo::ENTER]), b"ls\r");
        assert_eq!(teclas(&mut t, &[codigo::ARRIBA, codigo::RETROCESO, codigo::SUPRIMIR]), b"\x1b[A\x7f\x1b[3~");
        // Ctrl+C.
        t.teclado.ctrl = true;
        assert_eq!(teclas(&mut t, &[46]), [3]);
        t.teclado.ctrl = false;
        // Alt+b.
        t.teclado.alt = true;
        assert_eq!(teclas(&mut t, &[48]), b"\x1bb");
        t.teclado.alt = false;
        // El programa pide las flechas «de aplicación».
        t.recibir(b"\x1b[?1h");
        assert_eq!(teclas(&mut t, &[codigo::IZQUIERDA]), b"\x1bOD");
        // Teclas muertas: ´ + a manda «á» en UTF-8.
        t.teclado.distribucion = rustgraph_teclado::Distribucion::Latinoamerica;
        assert_eq!(teclas(&mut t, &[26, 30]), "á".as_bytes());
        t.teclado.distribucion = rustgraph_teclado::Distribucion::Us;
        // Ctrl+Mayús+V pega el portapapeles compartido.
        let c = std::format!("{}/rg-term-porta-{}", std::env::temp_dir().display(), std::process::id());
        let _ = std::fs::remove_dir_all(&c);
        std::fs::create_dir_all(&c).unwrap();
        let p = rustgraph_portapapeles::Portapapeles::en(c.as_bytes()).unwrap();
        p.copiar(b"cargo build --release").unwrap();
        t.compartido = Some(&p);
        t.teclado.ctrl = true;
        t.teclado.mayus = true;
        assert_eq!(teclas(&mut t, &[47]), b"cargo build --release");
        t.teclado.ctrl = false;
        t.teclado.mayus = false;
        t.compartido = None;
        let _ = std::fs::remove_dir_all(&c);
        // Sin foco, nada.
        t.foco = false;
        assert_eq!(teclas(&mut t, &[38]), b"");
    }

    #[test]
    fn la_rueda_mira_el_historial() {
        let mut m = memoria(10, 3, 50);
        let mut t = Terminal::nueva(&mut m, 10, 3).unwrap();
        t.foco = true;
        for _ in 0..20 {
            t.recibir(b"linea\r\n");
        }
        assert_eq!(t.lineas_historial(), 18);
        t.procesar(&Evento::Rueda(2), Rect::new(0, 0, 10, 10));
        assert_eq!(t.vista(), 6);
        t.procesar(&Evento::Rueda(100), Rect::new(0, 0, 10, 10));
        assert_eq!(t.vista(), 18);
        // Llega más texto: se sigue viendo lo mismo (la vista se corre con el historial).
        t.recibir(b"nueva\r\n");
        assert_eq!((t.lineas_historial(), t.vista()), (19, 19));
        // Escribir vuelve a la pantalla.
        teclas(&mut t, &[38]);
        assert_eq!(t.vista(), 0);
    }
}
