//! Los diálogos del IDE: las preguntas, los mensajes y los que piden un nombre. Son widgets del
//! catálogo (`dialogo` y `pedir`), declarados en [`DIALOGOS`]: cada pregunta distinta es una fila
//! con su título y sus botones. El director los lleva en sus tensores; acá solo queda el texto
//! del que está abierto (lo da la app al abrirlo y vuelve al dibujar) y cuál es.
//!
//! Los botones van a las funciones «boton0», «boton1» y «boton2» (el primero, el segundo y el
//! tercero), y Escape o la «×» a «cancelar»: el IDE contesta lo pendiente con [`Respuesta`].

use bus::Evento;
use motor::q64::Q64;
use motor::{Point2D, Rect};
use rustgraph_aspecto::Paleta;
use rustgraph_catalogo::{aviso, widget};
use rustgraph_entrada_texto::Campo;
use rustgraph_interfaz::Respuesta;
use rustgraph_logica::{declarar, Aplicacion, Director, Entrada, Lugar, Opcion, Relaciones, Suceso, TensorWidget};
use rustgraph_render::Surface;
use rustgraph_teclado::Teclado;

/// Los cambios sin guardar de varios archivos (cerrar la carpeta, abrir otra).
pub const CAMBIOS: u8 = 0;
/// Mandar a la papelera lo elegido en el explorador.
pub const ELIMINAR: u8 = 1;
/// Los cambios sin guardar del archivo que se cierra.
pub const CAMBIOS_ARCHIVO: u8 = 2;
/// Salir con cambios sin guardar.
pub const SALIR: u8 = 3;
/// Reemplazar en todo el proyecto.
pub const REEMPLAZAR: u8 = 4;
/// Los atajos de teclado.
pub const ATAJOS: u8 = 5;
/// Acerca del IDE.
pub const ACERCA: u8 = 6;
/// El nombre de un archivo nuevo.
pub const NUEVO_ARCHIVO: u8 = 7;
/// El nombre de una carpeta nueva.
pub const NUEVA_CARPETA: u8 = 8;
/// El nombre nuevo de lo que se renombra.
pub const RENOMBRAR: u8 = 9;

const N: usize = 10;
const OPCIONES: usize = 21;
/// Donde se declaran: la pantalla de siempre; al abrir, cada uno pasa a la de verdad.
const PANTALLA: [Q64; 4] = [Q64(0), Q64(0), Q64(1280 << 64), Q64(800 << 64)];
/// El texto más largo que entra en un diálogo (lo dice el catálogo).
const MAX_TEXTO: usize = rustgraph_logica::dialogo::MAX_TEXTO;

/// La tabla de los diálogos del IDE.
pub static DIALOGOS: Relaciones<N, OPCIONES> = {
    let mut r = Relaciones::nueva();
    let preguntas: [(u8, &str, &[&str]); N] = [
        (widget::DIALOGO, "Cambios sin guardar", &["Guardar todo", "Descartar", "Cancelar"]),
        (widget::DIALOGO, "Eliminar", &["A la papelera", "Cancelar"]),
        (widget::DIALOGO, "Cambios sin guardar", &["Guardar", "No guardar", "Cancelar"]),
        (widget::DIALOGO, "Salir", &["Guardar todo", "Salir sin guardar", "Cancelar"]),
        (widget::DIALOGO, "Reemplazar en el proyecto", &["Reemplazar", "Cancelar"]),
        (widget::DIALOGO, "Atajos de teclado", &["Aceptar"]),
        (widget::DIALOGO, "IDE de RustGraph", &["Aceptar"]),
        (widget::PEDIR, "Nuevo archivo", &["Aceptar", "Cancelar"]),
        (widget::PEDIR, "Nueva carpeta", &["Aceptar", "Cancelar"]),
        (widget::PEDIR, "Renombrar", &["Aceptar", "Cancelar"]),
    ];
    let mut i = 0;
    while i < N {
        let (w, titulo, botones) = preguntas[i];
        declarar(r.agregar(w, titulo, Lugar::En(PANTALLA), ""));
        let mut b = 0;
        while b < botones.len() {
            declarar(r.opcion(Opcion::nueva(botones[b], FUNCIONES[b])));
            b += 1;
        }
        declarar(r.al(aviso::CERRAR, "cancelar"));
        i += 1;
    }
    r
};

const FUNCIONES: [&str; 4] = ["boton0", "boton1", "boton2", "cancelar"];
const CANCELAR: u16 = 3;

/// Los diálogos del IDE, con el texto del que está abierto.
pub struct Dialogos {
    d: Director<'static, [TensorWidget; N], N, OPCIONES>,
    texto: [u8; MAX_TEXTO],
    largo: usize,
    abierto: Option<u8>,
    /// La mitad del parpadeo en que se dibujó el cursor por última vez.
    fase: u64,
}

impl Dialogos {
    /// Carga la tabla. Si no carga es una falla del programa (la tabla es fija): lo dice y para.
    pub fn nuevo() -> Dialogos {
        let app = Aplicacion { funciones: &FUNCIONES, condiciones: &[], textos: &[], paneles: &[], pantalla: [PANTALLA[2], PANTALLA[3]] };
        let d = match Director::cargar(&DIALOGOS, &app, core::array::from_fn(|_| TensorWidget::nuevo())) {
            Ok(d) => d,
            // La tabla es fija y la prueban las pruebas: si falla acá es una falla del IDE.
            Err(e) => {
                let mut b = [0u8; rustgraph_logica::LARGO_MENSAJE];
                let (Ok(t) | Err(t)) = e.escribir(&mut b);
                panic!("los diálogos del IDE no se pudieron cargar: {t}")
            }
        };
        Dialogos { d, texto: [0; MAX_TEXTO], largo: 0, abierto: None, fase: u64::MAX }
    }

    /// Abre la pregunta o el mensaje `e` con este texto, en el medio de `pantalla`. `false` si
    /// no se pudo (el texto no entra, o `e` pide un texto): no abre nada.
    pub fn abrir(&mut self, e: u8, texto: &str, pantalla: Rect) -> bool {
        self.abrir_con(e, texto, None, pantalla)
    }

    /// Abre el diálogo `e` que pide un texto, con `inicial` escrito y elegido. `false` si no se
    /// pudo: no abre nada.
    pub fn pedir(&mut self, e: u8, texto: &str, inicial: &str, pantalla: Rect) -> bool {
        self.abrir_con(e, texto, Some(inicial), pantalla)
    }

    fn abrir_con(&mut self, e: u8, texto: &str, inicial: Option<&str>, pantalla: Rect) -> bool {
        if texto.len() > MAX_TEXTO || self.d.poner_lugar(e, lugar(pantalla)).is_err() {
            return false;
        }
        let abrio = match inicial {
            Some(i) => self.d.pedir_texto(e, texto, i),
            None if self.d.widget(e) == Some(widget::DIALOGO) => self.d.abrir_dialogo(e, texto),
            None => return false,
        };
        if abrio.is_err() {
            return false;
        }
        if let Some(a) = self.abierto.filter(|&a| a != e) {
            let _ = self.d.cerrar_dialogo(a);
        }
        self.texto[..texto.len()].copy_from_slice(texto.as_bytes());
        self.largo = texto.len();
        self.abierto = Some(e);
        true
    }

    /// ¿Hay uno abierto?
    pub fn abierto(&self) -> bool {
        self.abierto.is_some()
    }

    /// El que está abierto.
    pub fn cual(&self) -> Option<u8> {
        self.abierto
    }

    /// Lo cierra sin contestar.
    pub fn cerrar(&mut self) {
        if let Some(e) = self.abierto.take() {
            let _ = self.d.cerrar_dialogo(e);
        }
    }

    /// Lo escrito en el diálogo que pide un texto `e` (vacío si no lo pide).
    pub fn escrito(&self, e: u8) -> Campo {
        self.d.campo(e).unwrap_or_else(Campo::nuevo)
    }

    /// Le pasa el suceso al que está abierto (lo toma todo: lo de abajo no ve nada). Dice la
    /// respuesta si se contestó: el botón, o `Cancelar` con Escape o la «×».
    pub fn procesar(&mut self, ev: &Evento, puntero: Point2D, teclado: &Teclado) -> Option<Respuesta> {
        let e = self.abierto?;
        let s = self.d.vuelta(&Entrada::de_evento(ev, puntero).con_teclado(*teclado), 0);
        let mut r = None;
        for &f in s.funciones() {
            r = Some(if f == CANCELAR { Respuesta::Cancelar } else { Respuesta::Boton(f as usize) });
        }
        if !self.d.dialogo_abierto(e) {
            self.abierto = None;
        }
        r
    }

    /// El pulso de cada cuadro: con uno que pide un texto abierto, le da la hora (una vuelta sin
    /// suceso) para que el cursor parpadee. `true` si al cursor le toca cambiar: hay que dibujar.
    pub fn momento(&mut self, ahora_ns: u64) -> bool {
        let Some(e) = self.abierto.filter(|&e| self.d.widget(e) == Some(widget::PEDIR)) else { return false };
        let fase = ahora_ns / rustgraph_entrada_texto::PARPADEO_NS;
        if fase == self.fase {
            return false;
        }
        self.fase = fase;
        self.d.vuelta(&Entrada::en(0, 0, Suceso::Nada).en_momento(ahora_ns), 0);
        debug_assert!(self.d.dialogo_abierto(e), "una vuelta sin suceso no lo cierra");
        true
    }

    /// Dibuja el que está abierto, encima de todo.
    pub fn dibujar(&self, s: &Surface, p: &Paleta) {
        if let Some(e) = self.abierto {
            let texto = core::str::from_utf8(&self.texto[..self.largo]).unwrap_or("");
            rustgraph_interfaz::capas::dibujar_uno_con(s, p, &self.d, e, &[], &[texto].as_slice());
        }
    }

    /// El director (para leer los tensores en las pruebas).
    pub fn director(&self) -> &Director<'static, [TensorWidget; N], N, OPCIONES> {
        &self.d
    }
}

impl Default for Dialogos {
    fn default() -> Self {
        Self::nuevo()
    }
}

/// La pantalla como lugar del catálogo.
fn lugar(r: Rect) -> [Q64; 4] {
    [Q64::de_entero(r.x as i64), Q64::de_entero(r.y as i64), Q64::de_entero(r.w as i64), Q64::de_entero(r.h as i64)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgraph_interfaz::{Dialogo, TipoDialogo};
    use rustgraph_teclado::{codigo, Distribucion};
    extern crate std;

    const PANT: Rect = Rect::new(0, 0, 1280, 760);
    const P0: Point2D = Point2D::new(0, 0);

    fn tecla(d: &mut Dialogos, k: u32, t: &Teclado) -> Option<Respuesta> {
        d.procesar(&Evento::TeclaPresionada(k), P0, t)
    }

    #[test]
    fn cada_uno_abre_y_contesta() {
        let t = Teclado::nuevo(Distribucion::Us);
        let mut d = Dialogos::nuevo();
        for e in 0..N as u8 {
            let pide = e >= NUEVO_ARCHIVO;
            assert_eq!(d.abrir(e, "¿Seguro?", PANT), !pide, "abrir solo abre las preguntas y los mensajes");
            if pide {
                assert!(!d.abierto());
                assert!(d.pedir(e, "Nombre:", "x", PANT));
            }
            assert!(d.abierto() && d.cual() == Some(e) && d.director().dialogo_abierto(e));
            assert_eq!(tecla(&mut d, codigo::ENTER, &t), Some(Respuesta::Boton(0)), "Enter: el primer botón");
            assert!(!d.abierto() && !d.director().dialogo_abierto(e));
            // Tab pasa al segundo (si hay); Escape cancela.
            assert!(if pide { d.pedir(e, "Nombre:", "x", PANT) } else { d.abrir(e, "¿Seguro?", PANT) });
            if DIALOGOS.fila(e).is_some_and(|_| e != ATAJOS && e != ACERCA) {
                tecla(&mut d, codigo::TAB, &t);
                assert_eq!(tecla(&mut d, codigo::ENTER, &t), Some(Respuesta::Boton(1)));
                assert!(if pide { d.pedir(e, "Nombre:", "x", PANT) } else { d.abrir(e, "¿Seguro?", PANT) });
            }
            assert_eq!(tecla(&mut d, codigo::ESC, &t), Some(Respuesta::Cancelar));
            assert!(!d.abierto());
        }
        // Lo que no entra no abre; abrir otro cierra el de antes; cerrar no contesta.
        let largo = "a ".repeat(400);
        assert!(!d.abrir(CAMBIOS, &largo, PANT) && !d.abierto());
        assert!(d.abrir(CAMBIOS, "x", PANT) && d.abrir(SALIR, "y", PANT));
        assert!(!d.director().dialogo_abierto(CAMBIOS) && d.cual() == Some(SALIR));
        d.cerrar();
        assert!(!d.abierto() && !d.director().dialogo_abierto(SALIR));
        assert_eq!(tecla(&mut d, codigo::ENTER, &t), None, "cerrado no contesta");
    }

    #[test]
    fn pide_con_acentos() {
        let lat = Teclado::nuevo(Distribucion::Latinoamerica);
        let mut d = Dialogos::nuevo();
        assert!(d.pedir(RENOMBRAR, "Nombre nuevo:", "nuevo.rs", PANT));
        assert_eq!(d.escrito(RENOMBRAR).texto(), "nuevo.rs");
        // Lo elegido se reemplaza: tecla muerta + e, la eñe.
        for k in [26, 18, 39] {
            assert_eq!(tecla(&mut d, k, &lat), None);
        }
        assert_eq!(d.escrito(RENOMBRAR).texto(), "éñ");
        assert_eq!(tecla(&mut d, codigo::ENTER, &lat), Some(Respuesta::Boton(0)));
        assert_eq!(d.escrito(RENOMBRAR).texto(), "éñ", "cerrado, lo escrito se sigue leyendo");
        assert_eq!(d.escrito(CAMBIOS).texto(), "", "una pregunta no tiene nada escrito");
        // El cursor parpadea con el pulso: cada medio parpadeo hay que dibujar, y el tensor
        // guarda la hora.
        assert!(!d.momento(0), "cerrado no pide dibujar");
        assert!(d.pedir(RENOMBRAR, "Nombre nuevo:", "a", PANT));
        let medio = rustgraph_entrada_texto::PARPADEO_NS;
        assert!(d.momento(medio) && !d.momento(medio + 1) && d.momento(2 * medio));
        let t = d.director().tensor(RENOMBRAR).unwrap();
        assert_eq!(t.entero_cn(rustgraph_logica::tensor::cn::ULTIMO_NS), 2 * medio as i64);
        assert!(d.abierto());
        assert!(d.abrir(CAMBIOS, "x", PANT) && !d.momento(3 * medio), "una pregunta no tiene cursor");
    }

    #[test]
    fn se_ven_como_los_de_antes() {
        let p = rustgraph_aspecto::Paleta::oscura();
        let pintar = |f: &mut dyn FnMut(&Surface)| {
            let mut px = std::vec![0u32; (PANT.w * PANT.h) as usize];
            // SAFETY: el buffer mide ancho × alto y vive mientras se usa la vista.
            let s = unsafe { Surface::new(px.as_mut_ptr(), PANT.w, PANT.h, PANT.w, 16, 8, 0) };
            s.fill_rect(PANT, p.escritorio);
            s.fill_rect(Rect::new(40, 30, 200, 120), p.acento);
            f(&s);
            px
        };
        let casos: [(u8, &str, &[&'static str]); 3] = [
            (CAMBIOS, "Hay archivos con cambios sin guardar.", &["Guardar todo", "Descartar", "Cancelar"]),
            (ACERCA, "Hecho entero con RustGraph: sin escritorio gráfico, sin memoria dinámica y sin libc. Software libre (GPLv3).", &["Aceptar"]),
            (RENOMBRAR, "Nombre nuevo:", &["Aceptar", "Cancelar"]),
        ];
        for (e, texto, botones) in casos {
            let titulo = DIALOGOS.fila(e).unwrap().etiqueta;
            let mut viejo = Dialogo::nuevo();
            let mut nuevo = Dialogos::nuevo();
            if e == RENOMBRAR {
                assert!(viejo.entrada(titulo, texto, "piñón.rs"));
                assert!(nuevo.pedir(e, texto, "piñón.rs", PANT));
            } else {
                assert!(viejo.abrir(TipoDialogo::Pregunta, titulo, texto, botones));
                assert!(nuevo.abrir(e, texto, PANT));
            }
            let a = pintar(&mut |s| viejo.dibujar(s, &p, PANT, 0));
            let b = pintar(&mut |s| nuevo.dibujar(s, &p));
            assert!(a == b, "«{titulo}»: el diálogo del catálogo se ve como el de antes");
        }
    }
}
