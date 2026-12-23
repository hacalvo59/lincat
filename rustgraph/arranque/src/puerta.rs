//! La puerta sin el hardware: carga los widgets, recibe cada evento, le avisa a la app y dibuja.
//! Se prueba sin pantalla.
//!
//! ```text
//!  evento ─▶ puntero y teclado al día
//!         ─▶ vuelta del director (los widgets responden)
//!         ─▶ por cada widget tocado: al_tocar("su destino")
//!         ─▶ Esc sin dueño: salir
//! ```

use bus::Evento;
use motor::Point2D;
use rustgraph_aspecto::Paleta;
use rustgraph_interfaz::capas::dibujar_todos;
use rustgraph_interfaz::puntero::dibujar_puntero;
use rustgraph_logica::Aplicacion;
use rustgraph_logica::Director;
use rustgraph_logica::Entrada;
use rustgraph_logica::ErrorCarga;
use rustgraph_logica::Relaciones;
use rustgraph_logica::TensorWidget;
use rustgraph_render::Surface;
use rustgraph_teclado::codigo;
use rustgraph_teclado::Distribucion;
use rustgraph_teclado::Teclado;

use crate::q;

/// Lo que responde la app después de tocar un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Seguir {
    /// La app sigue.
    Si,
    /// La app termina.
    Salir,
}

/// La puerta: los widgets cargados, el puntero, el teclado y los colores.
pub struct Puerta<'a, const R: usize, const O: usize> {
    /// Quien maneja los widgets: los carga, les pasa cada evento y dice qué se tocó.
    director: Director<'a, &'a mut [TensorWidget], R, O>,
    /// Los nombres de los destinos; el número de cada uno es su lugar en la lista.
    funciones: &'a [&'static str],
    /// Los colores de todos los widgets.
    paleta: Paleta,
    /// Dónde está el puntero, en píxeles.
    puntero: Point2D,
    /// Las teclas Mayús, Ctrl, Alt y AltGr apretadas, para escribir en los campos.
    teclado: Teclado,
    /// Algo cambió desde el último dibujo.
    redibujar: bool,
}

impl<'a, const R: usize, const O: usize> Puerta<'a, R, O> {
    /// Carga los widgets en los `tensores` (uno por widget) para una pantalla de
    /// `ancho` × `alto` píxeles. Si falta algo (un destino que la app no tiene, por ejemplo),
    /// lo dice acá y no carga.
    pub fn nueva(
        relaciones: &'a Relaciones<R, O>,
        funciones: &'a [&'static str],
        (ancho, alto): (u32, u32),
        tensores: &'a mut [TensorWidget],
    ) -> Result<Self, ErrorCarga> {
        let app = Aplicacion {
            funciones,
            condiciones: &[],
            textos: &[],
            paneles: &[],
            pantalla: [q(ancho as i64), q(alto as i64)],
        };
        let director = Director::cargar(relaciones, &app, tensores)?;
        Ok(Puerta {
            director,
            funciones,
            paleta: Paleta::oscura(),
            puntero: Point2D::new((ancho / 2) as i32, (alto / 2) as i32),
            teclado: Teclado::nuevo(Distribucion::Us),
            redibujar: true,
        })
    }

    /// Cambia los colores (por ejemplo, `Paleta::clara()`).
    pub fn poner_paleta(&mut self, paleta: Paleta) {
        self.paleta = paleta;
        self.redibujar = true;
    }

    /// Dónde está el puntero.
    pub fn puntero(&self) -> Point2D {
        self.puntero
    }

    /// ¿Cambió algo desde el último dibujo?
    pub fn hay_que_dibujar(&self) -> bool {
        self.redibujar
    }

    /// Los widgets, para quien quiera mirarlos o cambiarlos (por ejemplo, darle el foco a uno).
    pub fn director(&mut self) -> &mut Director<'a, &'a mut [TensorWidget], R, O> {
        self.redibujar = true;
        &mut self.director
    }

    /// Un evento del ratón o del teclado. Los widgets responden y, por cada uno que se tocó,
    /// la app recibe el nombre de su destino en `al_tocar`. Esc termina si ningún widget lo
    /// tomó.
    pub fn evento(&mut self, evento: &Evento, al_tocar: &mut impl FnMut(&'static str) -> Seguir) -> Seguir {
        // El puntero y el teclado, al día.
        match *evento {
            Evento::MouseMove(p) => self.puntero = p,
            Evento::MouseClick(p) => self.puntero = p,
            Evento::MouseSuelto(p) => self.puntero = p,
            Evento::MouseAuxClick(p) => self.puntero = p,
            Evento::MouseMedio(p) => self.puntero = p,
            Evento::TeclaPresionada(k) => {
                self.teclado.registrar(k, true);
            }
            Evento::TeclaLiberada(k) => {
                self.teclado.registrar(k, false);
            }
            Evento::Nulo => return Seguir::Si,
            _ => {}
        }
        self.redibujar = true;

        // Los widgets responden.
        let entrada = Entrada::de_evento(evento, self.puntero).con_teclado(self.teclado);
        let respuesta = self.director.vuelta(&entrada, 0);

        // La app corre lo que se tocó, en orden.
        for &numero in respuesta.funciones() {
            let Some(&nombre) = self.funciones.get(numero as usize) else {
                continue;
            };
            if al_tocar(nombre) == Seguir::Salir {
                return Seguir::Salir;
            }
        }

        // Esc sin dueño: salir.
        let es_esc = *evento == Evento::TeclaPresionada(codigo::ESC);
        if es_esc && !respuesta.tomado {
            return Seguir::Salir;
        }
        Seguir::Si
    }

    /// Dibuja todo en `lienzo`: el fondo, los widgets y el puntero.
    pub fn dibujar(&mut self, lienzo: &Surface) {
        lienzo.clear(self.paleta.fondo);
        dibujar_todos(lienzo, &self.paleta, &self.director, &[]);
        dibujar_puntero(lienzo, self.puntero);
        self.redibujar = false;
    }
}
