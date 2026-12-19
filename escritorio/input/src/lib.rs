#![no_std]

use bus::{Bus, Evento};
use kernel as k;
use motor::Point2D;

// ──────────────────────────────────────────────────────────────────────────────
// Estructura input_event del kernel Linux (include/uapi/linux/input-event-codes.h)
// ──────────────────────────────────────────────────────────────────────────────

/// Un evento crudo leído de un dispositivo evdev. 24 bytes.
#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct InputEvent {
    sec: i64,
    usec: i64,
    type_: u16,
    code: u16,
    value: i32,
}

// Tipos de evento
const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_REL: u16 = 0x02;
const EV_ABS: u16 = 0x03;

// Códigos de teclado (subset común)
pub const KEY_ESC: u16 = 1;
pub const KEY_1: u16 = 2;
pub const KEY_2: u16 = 3;
pub const KEY_3: u16 = 4;
pub const KEY_4: u16 = 5;
pub const KEY_5: u16 = 6;
pub const KEY_6: u16 = 7;
pub const KEY_7: u16 = 8;
pub const KEY_8: u16 = 9;
pub const KEY_9: u16 = 10;
pub const KEY_0: u16 = 11;
pub const KEY_Q: u16 = 16;
pub const KEY_P: u16 = 25;
pub const KEY_W: u16 = 17;
pub const KEY_E: u16 = 18;
pub const KEY_R: u16 = 19;
pub const KEY_T: u16 = 20;
pub const KEY_A: u16 = 30;
pub const KEY_S: u16 = 31;
pub const KEY_D: u16 = 32;
pub const KEY_F: u16 = 33;
pub const KEY_Z: u16 = 44;
pub const KEY_X: u16 = 45;
pub const KEY_C: u16 = 46;
pub const KEY_V: u16 = 47;
pub const KEY_SPACE: u16 = 57;
pub const KEY_ENTER: u16 = 28;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_TAB: u16 = 15;
pub const KEY_M: u16 = 50;
pub const KEY_MINUS: u16 = 12;
pub const KEY_EQUAL: u16 = 13;
pub const KEY_UP: u16 = 103;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;
// Teclado numérico
pub const KEY_KP8: u16 = 72;
pub const KEY_KP4: u16 = 75;
pub const KEY_KP6: u16 = 77;
pub const KEY_KP2: u16 = 80;
pub const KEY_KPMINUS: u16 = 74;
pub const KEY_KPPLUS: u16 = 78;

// Códigos de ratón
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;
/// Contacto de un dedo en touchpad/pantalla táctil.
pub const BTN_TOUCH: u16 = 0x14a;
/// Desde aquí los códigos EV_KEY son botones (ratón, joystick, herramientas
/// del touchpad), no teclas.
const BTN_MISC: u16 = 0x100;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;

pub const REL_X: u16 = 0x00;
pub const REL_Y: u16 = 0x01;
pub const REL_Z: u16 = 0x02;
pub const REL_WHEEL: u16 = 0x08;

// ──────────────────────────────────────────────────────────────────────────────
// Input: lee un dispositivo evdev y traduce a Evento
// ──────────────────────────────────────────────────────────────────────────────

/// Lectura de un dispositivo de entrada evdev.
/// Mantiene la posición acumulada del ratón (eventos REL son relativos).
pub struct Input {
    fd: i32,
    mouse_x: i32,
    mouse_y: i32,
    /// Límite exclusivo de la posición (pantalla). 0 = sin límite.
    lim_w: i32,
    lim_h: i32,
    /// Último valor absoluto del touchpad mientras hay contacto (None = sin
    /// referencia: el próximo valor solo fija la referencia, no mueve).
    abs_x: Option<i32>,
    abs_y: Option<i32>,
    /// Eventos traducidos del último lote leído, pendientes de entregar.
    pend: [Option<Evento>; 16],
    /// Cantidad de eventos en el lote actualmente cargado.
    pend_hi: usize,
    /// Índice de lectura del lote cargado.
    pend_lo: usize,
    /// El evento que no entró en el bus (estaba lleno): sale primero la vez siguiente.
    sin_publicar: Option<Evento>,
}

impl Input {
    /// ¿Es un teclado (tiene la tecla A)? Los botones de encendido, la tapa o las teclas de
    /// brillo no cuentan.
    pub fn es_teclado(&self) -> bool {
        // EVIOCGBIT(EV_KEY, 96): un bit por tecla (768 teclas).
        const EVIOCGBIT_KEY: usize = 0x8060_4521;
        const KEY_A: usize = 30;
        let mut bits = [0u8; 96];
        k::ioctl(self.fd, EVIOCGBIT_KEY, bits.as_mut_ptr() as usize).is_ok() && bits[KEY_A / 8] & (1 << (KEY_A % 8)) != 0
    }

    /// Toma el dispositivo en exclusiva (EVIOCGRAB): lo que se teclea no llega a la consola de
    /// atrás (si no, al salir la consola recibe todo lo tecleado como si fueran órdenes). El
    /// kernel lo suelta solo al cerrar el dispositivo, aunque el programa termine mal.
    pub fn tomar_exclusivo(&self) -> Result<(), k::Errno> {
        const EVIOCGRAB: usize = 0x4004_4590;
        k::ioctl(self.fd, EVIOCGRAB, 1).map(|_| ())
    }

    /// Abre un dispositivo evdev. `path` debe terminar en 0, ej. `b"/dev/input/event0\0"`.
    pub fn open(path: &[u8]) -> Result<Self, k::Errno> {
        let fd = k::open(path, k::O_RDONLY | k::O_NONBLOCK)?;
        Ok(Self {
            fd,
            mouse_x: 0,
            mouse_y: 0,
            lim_w: 0,
            lim_h: 0,
            abs_x: None,
            abs_y: None,
            pend: [None; 16],
            pend_hi: 0,
            pend_lo: 0,
            sin_publicar: None,
        })
    }

    /// fd crudo del dispositivo, para registrarlo en epoll.
    pub const fn fd(&self) -> i32 {
        self.fd
    }

    /// Lee el siguiente evento disponible y lo traduce a `Evento`.
    /// Devuelve `None` si no hay nada que leer (EAGAIN) o si hubo un error no fatal.
    pub fn leer_evento(&mut self) -> Option<Evento> {
        // 1. Entregar un evento pendiente del último lote, si hay.
        if self.pend_lo < self.pend_hi {
            let ev = self.pend[self.pend_lo];
            self.pend_lo += 1;
            if self.pend_lo >= self.pend_hi {
                self.pend_lo = 0;
                self.pend_hi = 0;
            }
            return ev;
        }

        // 2. Lote agotado: recargar del dispositivo (una lectura, hasta 4 eventos).
        self.pend_lo = 0;
        self.pend_hi = 0;
        let mut buf = [0u8; 96];
        let n = match k::read(self.fd, &mut buf) {
            Ok(n) if n >= 24 => n,
            Ok(_) => return None,
            Err(e) if e.0 == k::EAGAIN || e.0 == k::EINTR => return None,
            Err(_) => return None,
        };

        let mut offset = 0usize;
        while offset + 24 <= n {
            if let Some(ev) = Self::parse_event(&buf[offset..offset + 24]) {
                if let Some(convertido) = self.convertir(ev) {
                    if self.pend_hi < 16 {
                        self.pend[self.pend_hi] = Some(convertido);
                        self.pend_hi += 1;
                    }
                }
            }
            offset += 24;
        }

        if self.pend_hi == 0 {
            return None;
        }
        let ev = self.pend[0];
        self.pend_lo = 1;
        ev
    }

    /// Lee todos los eventos pendientes y los publica en el `bus`.
    /// Devuelve cuántos se publicaron. Si el bus se llena, el evento que no
    /// entró queda guardado aquí y se publica primero en la llamada siguiente.
    pub fn leer_y_publicar(&mut self, bus: &Bus) -> usize {
        let mut cont = 0;
        if let Some(ev) = self.sin_publicar.take() {
            if !bus.publicar(ev) {
                self.sin_publicar = Some(ev);
                return 0;
            }
            cont += 1;
        }
        while let Some(ev) = self.leer_evento() {
            if !bus.publicar(ev) {
                self.sin_publicar = Some(ev);
                break;
            }
            cont += 1;
        }
        cont
    }

    /// Acota la posición a `[0, w) × [0, h)` (la pantalla). Sin esto, empujar
    /// el ratón contra un borde acumula una "zona muerta" al volver.
    pub fn fijar_limites(&mut self, w: u32, h: u32) {
        self.lim_w = w.min(i32::MAX as u32) as i32;
        self.lim_h = h.min(i32::MAX as u32) as i32;
        let p = Point2D::new(self.mouse_x, self.mouse_y);
        self.fijar_posicion(p);
    }

    /// Fija la posición del cursor. Con varios dispositivos (ratón y touchpad),
    /// llamarlo antes de leer cada uno hace que todos muevan el MISMO cursor.
    pub fn fijar_posicion(&mut self, p: Point2D) {
        self.mouse_x = p.x;
        self.mouse_y = p.y;
        self.acotar();
    }

    fn acotar(&mut self) {
        if self.lim_w > 0 {
            self.mouse_x = self.mouse_x.clamp(0, self.lim_w - 1);
        }
        if self.lim_h > 0 {
            self.mouse_y = self.mouse_y.clamp(0, self.lim_h - 1);
        }
    }

    fn mover(&mut self, dx: i32, dy: i32) -> Evento {
        self.mouse_x = self.mouse_x.saturating_add(dx);
        self.mouse_y = self.mouse_y.saturating_add(dy);
        self.acotar();
        Evento::MouseMove(Point2D::new(self.mouse_x, self.mouse_y))
    }

    /// Posición actual acumulada del ratón.
    pub const fn posicion_mouse(&self) -> Point2D {
        Point2D::new(self.mouse_x, self.mouse_y)
    }

    // ─── Parseo interno ──────────────────────────────────────────────────────

    fn parse_event(buf: &[u8]) -> Option<InputEvent> {
        if buf.len() < 24 {
            return None;
        }
        let sec = i64::from_ne_bytes([
            buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
        ]);
        let usec = i64::from_ne_bytes([
            buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15],
        ]);
        let type_ = u16::from_ne_bytes([buf[16], buf[17]]);
        let code = u16::from_ne_bytes([buf[18], buf[19]]);
        let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);
        Some(InputEvent {
            sec,
            usec,
            type_,
            code,
            value,
        })
    }

    /// Convierte un evento crudo de evdev en un `Evento` del bus.
    fn convertir(&mut self, ev: InputEvent) -> Option<Evento> {
        match ev.type_ {
            EV_KEY => {
                let presionado = ev.value != 0;
                match ev.code {
                    BTN_LEFT | BTN_RIGHT | BTN_MIDDLE => {
                        let pos = Point2D::new(self.mouse_x, self.mouse_y);
                        if ev.code == BTN_LEFT {
                            if presionado {
                                Some(Evento::MouseClick(pos))
                            } else {
                                // Soltar el izquierdo: los widgets lo usan para "despresionar".
                                Some(Evento::MouseSuelto(pos))
                            }
                        } else if ev.code == BTN_MIDDLE {
                            // Central: rota o desplaza la vista mientras está apretado.
                            if presionado { Some(Evento::MouseMedio(pos)) } else { Some(Evento::MouseMedioSuelto(pos)) }
                        } else {
                            // Derecho: click auxiliar (no arrastra ni acciona).
                            if presionado { Some(Evento::MouseAuxClick(pos)) } else { None }
                        }
                    }
                    BTN_TOUCH => {
                        // Apoyar o levantar el dedo: la próxima posición absoluta
                        // es solo referencia (si no, el cursor saltaría).
                        self.abs_x = None;
                        self.abs_y = None;
                        None
                    }
                    // Otros botones (herramientas del touchpad, joystick): no son teclas.
                    c if c >= BTN_MISC => None,
                    // Teclas normales
                    _ => {
                        if presionado {
                            Some(Evento::TeclaPresionada(ev.code as u32))
                        } else {
                            Some(Evento::TeclaLiberada(ev.code as u32))
                        }
                    }
                }
            }
            EV_REL => match ev.code {
                REL_X => Some(self.mover(ev.value, 0)),
                REL_Y => Some(self.mover(0, ev.value)),
                REL_WHEEL => {
                    // Ruleta vertical: +1 arriba (zoom in), -1 abajo (zoom out).
                    Some(Evento::Rueda(if ev.value > 0 { 1 } else { -1 }))
                }
                _ => None,
            },
            EV_ABS => {
                // Touchpad: posición absoluta del pad → movimiento RELATIVO del
                // cursor (como hace cualquier escritorio), desde que apoya el dedo.
                let previo = match ev.code {
                    ABS_X => self.abs_x.replace(ev.value),
                    ABS_Y => self.abs_y.replace(ev.value),
                    _ => return None,
                };
                let d = previo.map_or(0, |p| ev.value - p);
                if d == 0 {
                    return None;
                }
                Some(if ev.code == ABS_X { self.mover(d, 0) } else { self.mover(0, d) })
            }
            EV_SYN => None,
            _ => None,
        }
    }
}

/// Dispositivos evdev que prueba `abrir_todos` (event0..event31).
pub const MAX_DISPOSITIVOS: usize = 32;

/// Abre todos los /dev/input/eventN que se dejen abrir, acotados a la
/// pantalla `w`×`h` y con el cursor en `cursor`. Teclados USB, ratones
/// inalámbricos y touchpads suelen estar más allá del event7.
///
/// Los teclados se toman en exclusiva ([`Input::tomar_exclusivo`]): las apps de RustGraph
/// corren desde una consola de texto, y sin eso la consola de atrás recibe todo lo tecleado.
pub fn abrir_todos(w: u32, h: u32, cursor: Point2D) -> [Option<Input>; MAX_DISPOSITIVOS] {
    let mut ins: [Option<Input>; MAX_DISPOSITIVOS] = [const { None }; MAX_DISPOSITIVOS];
    let mut ruta = *b"/dev/input/event00\0";
    for (i, slot) in ins.iter_mut().enumerate() {
        let n = if i < 10 {
            ruta[16] = b'0' + i as u8;
            ruta[17] = 0;
            18
        } else {
            ruta[16] = b'0' + (i / 10) as u8;
            ruta[17] = b'0' + (i % 10) as u8;
            ruta[18] = 0;
            19
        };
        if let Ok(mut inp) = Input::open(&ruta[..n]) {
            if inp.es_teclado() {
                let _ = inp.tomar_exclusivo();
            }
            inp.fijar_limites(w, h);
            inp.fijar_posicion(cursor);
            *slot = Some(inp);
        }
    }
    ins
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = k::close(self.fd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dispositivo() -> Input {
        // fd inválido: estos tests solo prueban la traducción, no leen nada.
        Input { fd: -1, mouse_x: 0, mouse_y: 0, lim_w: 0, lim_h: 0, abs_x: None, abs_y: None,
                pend: [None; 16], pend_hi: 0, pend_lo: 0, sin_publicar: None }
    }

    fn ev(type_: u16, code: u16, value: i32) -> InputEvent {
        InputEvent { sec: 0, usec: 0, type_, code, value }
    }

    #[test]
    fn el_borde_no_acumula_zona_muerta() {
        let mut d = dispositivo();
        d.fijar_limites(100, 50);
        d.fijar_posicion(Point2D::new(10, 10));
        // Empujar 500 px contra el borde izquierdo...
        assert_eq!(d.convertir(ev(EV_REL, REL_X, -500)), Some(Evento::MouseMove(Point2D::new(0, 10))));
        // ...y volver 5 px: se mueve enseguida.
        assert_eq!(d.convertir(ev(EV_REL, REL_X, 5)), Some(Evento::MouseMove(Point2D::new(5, 10))));
        assert_eq!(d.convertir(ev(EV_REL, REL_Y, 999)), Some(Evento::MouseMove(Point2D::new(5, 49))));
    }

    #[test]
    fn touchpad_mueve_relativo_desde_que_apoya_el_dedo() {
        let mut d = dispositivo();
        d.fijar_limites(1000, 1000);
        d.fijar_posicion(Point2D::new(500, 500));
        assert_eq!(d.convertir(ev(EV_KEY, BTN_TOUCH, 1)), None);
        // Primera posición absoluta (en unidades del pad): solo referencia.
        assert_eq!(d.convertir(ev(EV_ABS, ABS_X, 2400)), None);
        assert_eq!(d.convertir(ev(EV_ABS, ABS_X, 2410)), Some(Evento::MouseMove(Point2D::new(510, 500))));
        // Levantar y apoyar en otro lado del pad no hace saltar el cursor.
        d.convertir(ev(EV_KEY, BTN_TOUCH, 0));
        d.convertir(ev(EV_KEY, BTN_TOUCH, 1));
        assert_eq!(d.convertir(ev(EV_ABS, ABS_X, 100)), None);
        assert_eq!(d.posicion_mouse(), Point2D::new(510, 500));
    }

    #[test]
    fn botones_de_herramienta_no_son_teclas() {
        let mut d = dispositivo();
        assert_eq!(d.convertir(ev(EV_KEY, 0x145, 1)), None); // BTN_TOOL_FINGER
        assert_eq!(d.convertir(ev(EV_KEY, KEY_T, 1)), Some(Evento::TeclaPresionada(KEY_T as u32)));
        d.fijar_posicion(Point2D::new(7, 8));
        assert_eq!(d.convertir(ev(EV_KEY, BTN_LEFT, 1)), Some(Evento::MouseClick(Point2D::new(7, 8))));
        assert_eq!(d.convertir(ev(EV_KEY, BTN_LEFT, 0)), Some(Evento::MouseSuelto(Point2D::new(7, 8))));
    }
}
