//! La puerta sin el hardware: carga los widgets, recibe cada evento, le avisa a la app y dibuja.
//! Se prueba sin pantalla.
//!
//! ```text
//!  evento ─▶ puntero y teclado al día
//!         ─▶ vuelta del director (los widgets responden)
//!         ─▶ por cada widget tocado: app.al_tocar("su destino")
//!         ─▶ Esc sin dueño: salir
//!
//!  reloj  ─▶ app.al_pasar(ns)  ─▶ si cambió un texto: se vuelve a dibujar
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
use rustgraph_logica::TipoError;
use rustgraph_render::Surface;
use rustgraph_teclado::codigo;
use rustgraph_teclado::Distribucion;
use rustgraph_teclado::Teclado;

use crate::q;
use crate::Textos;

/// Lo que responde la app después de tocar un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Seguir {
    /// La app sigue.
    Si,
    /// La app termina.
    Salir,
}

/// Lo que una app le cuenta a RustGraph. Solo `funciones` y `al_tocar` son obligatorias.
pub trait App {
    /// Los nombres de las funciones de la app: los destinos de los widgets.
    fn funciones(&self) -> &'static [&'static str];

    /// Se tocó un widget: `funcion` es el nombre de su destino. La app puede cambiar sus
    /// textos y decide si sigue o termina.
    fn al_tocar(&mut self, funcion: &'static str, textos: &mut Textos) -> Seguir;

    /// Los nombres de los textos que cambian (los muestran las etiquetas con `titulo_de`).
    fn textos(&self) -> &'static [&'static str] {
        &[]
    }

    /// Los colores. Sin decir nada, el tema oscuro.
    fn paleta(&self) -> Paleta {
        Paleta::oscura()
    }

    /// Pasa el tiempo: se llama en cada vuelta con los nanosegundos desde que arrancó. Lo que
    /// cambia solo (una coordenada, una temperatura) se pone acá.
    fn al_pasar(&mut self, _ns: u64, _textos: &mut Textos) {}
}

/// La app más simple: una lista de funciones y qué hacer al tocar.
pub(crate) struct Simple<F> {
    pub funciones: &'static [&'static str],
    pub al_tocar: F,
}

impl<F: FnMut(&'static str) -> Seguir> App for Simple<F> {
    fn funciones(&self) -> &'static [&'static str] {
        self.funciones
    }

    fn al_tocar(&mut self, funcion: &'static str, _textos: &mut Textos) -> Seguir {
        (self.al_tocar)(funcion)
    }
}

/// La puerta: los widgets cargados, los textos, el puntero, el teclado y los colores.
pub struct Puerta<'a, const R: usize, const O: usize> {
    /// Quien maneja los widgets: los carga, les pasa cada evento y dice qué se tocó.
    director: Director<'a, &'a mut [TensorWidget], R, O>,
    /// Los nombres de los destinos; el número de cada uno es su lugar en la lista.
    funciones: &'static [&'static str],
    /// Los textos que cambian, con su valor de ahora.
    textos: Textos,
    /// Los colores de todos los widgets.
    paleta: Paleta,
    /// Dónde está el puntero, en píxeles.
    puntero: Point2D,
    /// Las teclas Mayús, Ctrl, Alt y AltGr apretadas, para escribir en los campos.
    teclado: Teclado,
    /// Algo cambió desde el último dibujo.
    redibujar: bool,
    /// Un texto nuevo que ya no entra en su caja (el director lo dice); la app lo puede leer.
    fallo: Option<ErrorCarga>,
}

impl<'a, const R: usize, const O: usize> Puerta<'a, R, O> {
    /// Carga los widgets de la `app` en los `tensores` (uno por widget) para una pantalla de
    /// `ancho` × `alto` píxeles. Si falta algo (un destino o un texto que la app no tiene),
    /// lo dice acá y no carga.
    pub fn nueva(
        relaciones: &'a Relaciones<R, O>,
        app: &impl App,
        (ancho, alto): (u32, u32),
        tensores: &'a mut [TensorWidget],
    ) -> Result<Self, ErrorCarga> {
        let Some(textos) = Textos::nuevos(app.textos()) else {
            return Err(demasiados_textos(app.textos().len()));
        };
        let datos = Aplicacion {
            funciones: app.funciones(),
            condiciones: &[],
            textos: app.textos(),
            paneles: &[],
            pantalla: [q(ancho as i64), q(alto as i64)],
        };
        let director = Director::cargar(relaciones, &datos, tensores)?;
        Ok(Puerta {
            director,
            funciones: app.funciones(),
            textos,
            paleta: app.paleta(),
            puntero: Point2D::new((ancho / 2) as i32, (alto / 2) as i32),
            teclado: Teclado::nuevo(Distribucion::Us),
            redibujar: true,
            fallo: None,
        })
    }

    /// Dónde está el puntero.
    pub fn puntero(&self) -> Point2D {
        self.puntero
    }

    /// ¿Cambió algo desde el último dibujo?
    pub fn hay_que_dibujar(&self) -> bool {
        self.redibujar
    }

    /// Los textos de ahora.
    pub fn textos(&self) -> &Textos {
        &self.textos
    }

    /// El último texto que no entró en su caja, si hubo uno. Lo pregunta y lo olvida.
    pub fn tomar_fallo(&mut self) -> Option<ErrorCarga> {
        self.fallo.take()
    }

    /// Los widgets, para quien quiera mirarlos o cambiarlos (por ejemplo, darle el foco a uno).
    pub fn director(&mut self) -> &mut Director<'a, &'a mut [TensorWidget], R, O> {
        self.redibujar = true;
        &mut self.director
    }

    /// Un evento del ratón o del teclado. Los widgets responden y, por cada uno que se tocó,
    /// la app recibe el nombre de su destino. Esc termina si ningún widget lo tomó.
    pub fn evento(&mut self, evento: &Evento, app: &mut impl App) -> Seguir {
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
        let mut seguir = Seguir::Si;
        for &numero in respuesta.funciones() {
            let Some(&nombre) = self.funciones.get(numero as usize) else {
                continue;
            };
            if app.al_tocar(nombre, &mut self.textos) == Seguir::Salir {
                seguir = Seguir::Salir;
                break;
            }
        }
        self.mostrar_textos();
        if seguir == Seguir::Salir {
            return Seguir::Salir;
        }

        // Esc sin dueño: salir.
        let es_esc = *evento == Evento::TeclaPresionada(codigo::ESC);
        if es_esc && !respuesta.tomado {
            return Seguir::Salir;
        }
        Seguir::Si
    }

    /// Pasa el tiempo: `ns` nanosegundos desde que arrancó. Si la app cambió un texto, se
    /// vuelve a dibujar.
    pub fn pasar(&mut self, ns: u64, app: &mut impl App) {
        app.al_pasar(ns, &mut self.textos);
        self.mostrar_textos();
    }

    /// Si cambió algún texto: se lo da al director (las cajas que dependen de su ancho se
    /// vuelven a colocar) y se pide un dibujo.
    fn mostrar_textos(&mut self) {
        if !self.textos.tomar_cambio() {
            return;
        }
        let valores = self.textos.todos();
        let n = self.textos.len();
        if let Err(e) = self.director.poner_textos(&valores[..n]) {
            self.fallo = Some(e);
        }
        self.redibujar = true;
    }

    /// Dibuja todo en `lienzo`: el fondo, los widgets, con los textos de ahora, y el puntero.
    pub fn dibujar(&mut self, lienzo: &Surface) {
        let valores = self.textos.todos();
        let n = self.textos.len();
        lienzo.clear(self.paleta.fondo);
        dibujar_todos(lienzo, &self.paleta, &self.director, &valores[..n]);
        dibujar_puntero(lienzo, self.puntero);
        self.redibujar = false;
    }
}

/// El error de una app que dio más textos de los que entran.
fn demasiados_textos(tiene: usize) -> ErrorCarga {
    ErrorCarga {
        tipo: TipoError::DemasiadosTextos,
        entidad: 0,
        nombre: "",
        sugerencia: None,
        tiene,
        entran: rustgraph_logica::director::MAX_TEXTOS,
    }
}
