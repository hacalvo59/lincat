//! La puerta sin el hardware: carga los widgets, recibe cada evento, le avisa a la app y dibuja.
//! Se prueba sin pantalla.
//!
//! ```text
//!  evento ─▶ puntero y teclado al día
//!         ─▶ vuelta del director (los widgets responden)
//!         ─▶ lo que la persona movió (un fader, una casilla con valor_de) sube a los números
//!         ─▶ por cada widget tocado: app.al_tocar("su destino")
//!         ─▶ Esc sin dueño: salir
//!
//!  reloj  ─▶ app.al_pasar(ns)  ─▶ si cambió un texto o un número: se vuelve a dibujar
//!         ─▶ las luces que corren por el borde avanzan ─▶ también se vuelve a dibujar
//!
//!  número ─▶ valores.poner("carga", v) ─▶ cada widget con valor_de("carga") lo muestra
//! ```

use bus::Evento;
use motor::q64::Q64;
use motor::Point2D;
use rustgraph_aspecto::Paleta;
use rustgraph_interfaz::capas::dibujar_todos_con;
use rustgraph_interfaz::capas::Renglones;
use rustgraph_interfaz::graficos::Anillo;
use rustgraph_interfaz::graficos::Serie;
use rustgraph_logica::tensor::MAX_PARTES;
use rustgraph_interfaz::puntero::dibujar_puntero;
use rustgraph_logica::Aplicacion;
use rustgraph_logica::Director;
use rustgraph_logica::Entrada;
use rustgraph_logica::ErrorCarga;
use rustgraph_logica::Relaciones;
use rustgraph_logica::TensorWidget;
use rustgraph_logica::TipoError;
use rustgraph_render::Rgb;
use rustgraph_render::Surface;
use rustgraph_catalogo::widget;
use rustgraph_catalogo::accion;
use rustgraph_catalogo::ACCIONES;
use rustgraph_teclado::codigo;
use rustgraph_teclado::Distribucion;
use rustgraph_teclado::Teclado;

use crate::q;
use crate::Luz;
use crate::Textos;
use crate::Valores;
use rustgraph_logica::director::buscar_nombre;
use rustgraph_logica::director::NINGUNO;

/// Cuántos valores de antes guarda cada gráfico que corre: los que reparte a lo ancho.
pub const PUNTOS_GRAFICO: usize = 240;
/// Cuántos gráficos que corren puede tener una app.
pub const MAX_GRAFICOS: usize = 8;
/// Ningún gráfico.
const SIN_GRAFICO: u8 = u8::MAX;
/// Cuántas funciones puede tener una app (las acciones de la librería van aparte).
pub const MAX_FUNCIONES: usize = 252;

/// Lo que responde la app después de tocar un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Seguir {
    /// La app sigue.
    Si,
    /// La app termina.
    Salir,
}

/// Lo que una app le cuenta a RustGraph. Solo `funciones` y `al_tocar` son obligatorias.
///
/// Las acciones del catálogo (`salir`, `cerrar`, `aceptar`, `cancelar`) no hace falta
/// nombrarlas: un widget que lleva a una de ellas la corre solo. Si la app tiene una función
/// con el mismo nombre, corre la de la app.
pub trait App {
    /// Los nombres de las funciones de la app: los destinos de los widgets (sin las acciones).
    fn funciones(&self) -> &'static [&'static str];

    /// Se tocó un widget: `funcion` es el nombre de su destino. La app puede cambiar sus
    /// textos y sus números, y decide si sigue o termina.
    fn al_tocar(&mut self, funcion: &'static str, textos: &mut Textos, valores: &mut Valores) -> Seguir;

    /// Los nombres de los textos que cambian (los muestran las etiquetas con `titulo_de`).
    fn textos(&self) -> &'static [&'static str] {
        &[]
    }

    /// Los nombres de los números que cambian (los muestran los medidores con `valor_de`).
    fn valores(&self) -> &'static [&'static str] {
        &[]
    }

    /// Los colores. Sin decir nada, el tema oscuro.
    fn paleta(&self) -> Paleta {
        Paleta::oscura()
    }

    /// La luz del fondo, si tiene. Sin decir nada, el fondo es parejo.
    fn luz(&self) -> Option<Luz> {
        None
    }

    /// Pasa el tiempo: se llama en cada vuelta con los nanosegundos desde que arrancó. Lo que
    /// cambia solo (una coordenada, una temperatura) se pone acá.
    fn al_pasar(&mut self, _ns: u64, _textos: &mut Textos, _valores: &mut Valores) {}
}

/// La app sin funciones propias: sus widgets solo llevan a las acciones del catálogo.
pub(crate) struct Sola;

impl App for Sola {
    fn funciones(&self) -> &'static [&'static str] {
        &[]
    }

    fn al_tocar(&mut self, _funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        Seguir::Si
    }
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

    fn al_tocar(&mut self, funcion: &'static str, _textos: &mut Textos, _valores: &mut Valores) -> Seguir {
        (self.al_tocar)(funcion)
    }
}

/// La puerta: los widgets cargados, los textos, el puntero, el teclado y los colores.
pub struct Puerta<'a, const R: usize, const O: usize> {
    /// Quien maneja los widgets: los carga, les pasa cada evento y dice qué se tocó.
    director: Director<'a, &'a mut [TensorWidget], R, O>,
    /// Los nombres de los destinos de la app; el número de cada uno es su lugar en la lista.
    /// Después de los de la app vienen las acciones del catálogo, en su orden.
    funciones: &'static [&'static str],
    /// Se terminó con la acción cancelar.
    cancelada: bool,
    /// Los textos que cambian, con su valor de ahora.
    textos: Textos,
    /// Los números que cambian, con su valor de ahora.
    valores: Valores,
    /// El número que muestra cada widget (su lugar en `valores`; [`NINGUNO`] si ninguno).
    valor_de: [u16; R],
    /// El número de cada porción de una dona (su lugar en `valores`; [`NINGUNO`] si ninguno).
    parte_de: [[u16; MAX_PARTES]; R],
    /// El gráfico que corre de cada widget (su lugar en `anillos`; `SIN_GRAFICO` si no es uno).
    grafico_de: [u8; R],
    /// Cuántos gráficos que corren hay.
    graficos: usize,
    /// Los valores de antes de cada gráfico, en la memoria que dio `dar_historias`.
    anillos: [Option<Anillo<'a>>; MAX_GRAFICOS],
    /// Ya se dijo que falta la memoria de los gráficos (se dice una vez).
    dicho_sin_memoria: bool,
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
    /// La luz del fondo, si la app tiene.
    luz: Option<Luz>,
    /// El tamaño de la pantalla.
    pantalla: (u32, u32),
    /// La memoria del fondo ya iluminado (ancho × alto píxeles), si la dieron; y si ya está
    /// pintado.
    fondo: Option<&'a mut [u32]>,
    fondo_listo: bool,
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
            return Err(demasiados(TipoError::DemasiadosTextos, app.textos().len(), rustgraph_logica::director::MAX_TEXTOS));
        };
        let Some(valores) = Valores::nuevos(app.valores()) else {
            return Err(demasiados(TipoError::DemasiadosValores, app.valores().len(), crate::MAX_VALORES));
        };
        // Cada widget con `valor_de`: el número de la app que muestra (si no lo tiene, lo dice).
        // Y cada gráfico que corre, su lugar para los valores de antes.
        let mut valor_de = [NINGUNO; R];
        let mut grafico_de = [SIN_GRAFICO; R];
        let mut parte_de = [[NINGUNO; MAX_PARTES]; R];
        let mut graficos = 0;
        for e in 0..R {
            let Some(fila) = relaciones.fila(e as u8) else { continue };
            valor_de[e] = buscar_nombre(fila.valor_de, app.valores(), TipoError::SinValor, e as u8)?;
            // Las porciones de una dona: el número de cada una.
            for (k, o) in relaciones.opciones_de(e as u8).enumerate().take(MAX_PARTES) {
                parte_de[e][k] = buscar_nombre(o.valor_de, app.valores(), TipoError::SinValor, e as u8)?;
            }
            if fila.widget == widget::GRAFICO {
                if graficos == MAX_GRAFICOS {
                    return Err(ErrorCarga { tipo: TipoError::DemasiadosGraficos, entidad: e as u8, nombre: "", sugerencia: None, tiene: graficos + 1, entran: MAX_GRAFICOS });
                }
                grafico_de[e] = graficos as u8;
                graficos += 1;
            }
        }
        // Los destinos: primero los de la app, después las acciones (así una función de la app
        // con el nombre de una acción la reemplaza).
        let propias = app.funciones();
        if propias.len() > MAX_FUNCIONES {
            return Err(demasiados(TipoError::DemasiadasFunciones, propias.len(), MAX_FUNCIONES));
        }
        let mut destinos = [""; MAX_FUNCIONES + ACCIONES.len()];
        destinos[..propias.len()].copy_from_slice(propias);
        for (k, a) in ACCIONES.iter().enumerate() {
            destinos[propias.len() + k] = a.nombre;
        }
        let datos = Aplicacion {
            funciones: &destinos[..propias.len() + ACCIONES.len()],
            condiciones: &[],
            textos: app.textos(),
            paneles: &[],
            pantalla: [q(ancho as i64), q(alto as i64)],
        };
        let director = Director::cargar(relaciones, &datos, tensores)?;
        Ok(Puerta {
            director,
            funciones: propias,
            cancelada: false,
            textos,
            valores,
            valor_de,
            parte_de,
            grafico_de,
            graficos,
            anillos: core::array::from_fn(|_| None),
            dicho_sin_memoria: false,
            paleta: app.paleta(),
            puntero: Point2D::new((ancho / 2) as i32, (alto / 2) as i32),
            teclado: Teclado::nuevo(Distribucion::Us),
            redibujar: true,
            fallo: None,
            luz: app.luz(),
            pantalla: (ancho, alto),
            fondo: None,
            fondo_listo: false,
        })
    }

    /// La memoria para el fondo iluminado: al menos ancho × alto píxeles (con una ventana que
    /// cambia de tamaño, lo más grande que pueda llegar a ser). Se pinta una sola vez, la
    /// primera que se dibuja, y después solo se copia; si la ventana crece más allá de la
    /// memoria, se pinta en cada dibujo. Devuelve `false` (y no la usa) si no alcanza para la
    /// pantalla de ahora.
    pub fn dar_fondo(&mut self, memoria: &'a mut [u32]) -> bool {
        let (ancho, alto) = self.pantalla;
        if memoria.len() < ancho as usize * alto as usize {
            return false;
        }
        self.fondo = Some(memoria);
        self.fondo_listo = false;
        self.redibujar = true;
        true
    }

    /// Cuántos valores pide para los gráficos que corren ([`PUNTOS_GRAFICO`] por cada uno): lo
    /// que hay que darle con [`Self::dar_historias`]. 0 si no tiene gráficos.
    pub fn puntos_que_pide(&self) -> usize {
        self.graficos * PUNTOS_GRAFICO
    }

    /// La memoria para los valores de antes de los gráficos que corren: justo
    /// [`Self::puntos_que_pide`] valores. Devuelve `false` (y no la usa) si no mide eso. Sin ella,
    /// los gráficos muestran solo el número de ahora y la puerta lo dice (`tomar_fallo`).
    pub fn dar_historias(&mut self, mut memoria: &'a mut [Q64]) -> bool {
        if memoria.len() != self.puntos_que_pide() {
            return false;
        }
        for k in 0..self.graficos {
            let (este, resto) = memoria.split_at_mut(PUNTOS_GRAFICO);
            self.anillos[k] = Some(Anillo::nuevo(este));
            memoria = resto;
        }
        true
    }

    /// Dónde está el puntero.
    pub fn puntero(&self) -> Point2D {
        self.puntero
    }

    /// ¿Cambió algo desde el último dibujo?
    pub fn hay_que_dibujar(&self) -> bool {
        self.redibujar
    }

    /// Los colores de la app.
    pub fn paleta(&self) -> &Paleta {
        &self.paleta
    }

    /// Los textos de ahora.
    pub fn textos(&self) -> &Textos {
        &self.textos
    }

    /// Los números de ahora.
    pub fn valores(&self) -> &Valores {
        &self.valores
    }

    /// La pantalla (o la ventana del escritorio) cambió de tamaño: si el primer widget es un
    /// panel que reparte, se reparte de nuevo en el tamaño nuevo, y el fondo se vuelve a pintar.
    /// Si lo de adentro no entra, lo dice y los widgets quedan donde estaban.
    pub fn poner_tamano(&mut self, (ancho, alto): (u32, u32)) -> Result<(), ErrorCarga> {
        self.pantalla = (ancho, alto);
        self.fondo_listo = false;
        self.redibujar = true;
        self.director.poner_pantalla([q(ancho as i64), q(alto as i64)]);
        if self.reparte() {
            self.director.poner_lugar(0, [q(0), q(0), q(ancho as i64), q(alto as i64)])?;
        }
        Ok(())
    }

    /// ¿El primer widget es un panel que reparte su espacio? Entonces la app se acomoda sola a
    /// cualquier tamaño de ventana.
    pub fn reparte(&self) -> bool {
        self.director.tensor(0).is_some_and(|t| rustgraph_logica::Reparto::de(t.bits(rustgraph_logica::tensor::c0::ACOMODO)).is_some())
    }

    /// Lo menos que puede medir la ventana para que entre todo, si la app se acomoda sola.
    pub fn minimo(&self) -> Option<(u32, u32)> {
        if !self.reparte() {
            return None;
        }
        self.director.minimo(0).map(|(w, h)| (w.max(0) as u32, h.max(0) as u32))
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
        self.subir_valores();

        // La app corre lo que se tocó, en orden.
        let mut seguir = Seguir::Si;
        for &numero in respuesta.funciones() {
            let Some(&nombre) = self.funciones.get(numero as usize) else {
                // Una acción del catálogo: todas terminan; cancelar, con su propio código.
                let Some(a) = ACCIONES.get(numero as usize - self.funciones.len()) else { continue };
                self.cancelada = a.numero == accion::CANCELAR;
                seguir = Seguir::Salir;
                break;
            };
            if app.al_tocar(nombre, &mut self.textos, &mut self.valores) == Seguir::Salir {
                seguir = Seguir::Salir;
                break;
            }
        }
        self.mostrar_textos();
        self.mostrar_valores();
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

    /// El código con que termina el programa después de [`Seguir::Salir`]: el de cancelado si
    /// se tocó un widget que lleva a la acción cancelar; si no, el de bien.
    pub fn codigo_de_salida(&self) -> i32 {
        if self.cancelada { crate::salida::CANCELADO } else { crate::salida::BIEN }
    }

    /// Pasa el tiempo: `ns` nanosegundos desde que arrancó. Si la app cambió un texto o un
    /// número, se vuelve a dibujar.
    ///
    /// Las luces que corren por el borde (`r.luz_que_corre`) se mueven acá: si alguna se movió,
    /// también se vuelve a dibujar.
    pub fn pasar(&mut self, ns: u64, app: &mut impl App) {
        app.al_pasar(ns, &mut self.textos, &mut self.valores);
        self.mostrar_textos();
        self.mostrar_valores();
        let ms = ns / 1_000_000;
        for e in 0..self.director.len() as u8 {
            if self.director.mover_luz(e, ms) {
                self.redibujar = true;
            }
        }
    }

    /// Si cambió algún número: se lo pone a cada widget que lo muestra. Si se pasa de su rango,
    /// queda en la punta (como la aguja de verdad, que no sigue de largo).
    ///
    /// Un gráfico que corre suma un punto por cada número que llega, aunque sea el mismo valor.
    /// Lo que la persona movió sube a los números de la app: un widget que se toca (un fader,
    /// una casilla) con `valor_de` pone su valor en el número, antes de `al_tocar`. Los que solo
    /// muestran no suben nada (un número fuera de su rango no se pisa con la punta).
    fn subir_valores(&mut self) {
        for (e, &n) in self.valor_de.iter().enumerate() {
            if n == NINGUNO {
                continue;
            }
            let se_toca = self.director.widget(e as u8).and_then(rustgraph_logica::widgets::def).is_some_and(|w| w.enfocable);
            if !se_toca {
                continue;
            }
            let Some(v) = self.director.tensor(e as u8).map(|t| t.valor()) else { continue };
            if v != self.valores.de(n as usize) {
                self.valores.poner_de(n as usize, v);
            }
        }
    }

    fn mostrar_valores(&mut self) {
        let (cambios, llegadas) = self.valores.tomar_cambios();
        if llegadas == 0 {
            return;
        }
        // Las porciones de las donas (no negativas) y los ángulos de los brazos: los que
        // cambiaron.
        for e in 0..R {
            for k in 0..MAX_PARTES {
                let n = self.parte_de[e][k];
                if n == NINGUNO || cambios & (1 << n) == 0 {
                    continue;
                }
                let crudo = self.valores.de(n as usize);
                let v = if self.director.widget(e as u8) == Some(widget::DONA) { Q64(crudo.0.max(0)) } else { crudo };
                let _ = self.director.poner_parte(e as u8, k, v);
                self.redibujar = true;
            }
        }
        for (e, &n) in self.valor_de.iter().enumerate() {
            if n == NINGUNO || llegadas & (1 << n) == 0 {
                continue;
            }
            let grafico = self.grafico_de[e];
            if grafico == SIN_GRAFICO && cambios & (1 << n) == 0 {
                continue;
            }
            let Some((min, max)) = self.director.tensor(e as u8).map(|t| t.rango()) else { continue };
            let v = Q64(self.valores.de(n as usize).0.clamp(min.0, max.0));
            // Ya revisado al cargar: lleva valor (`valor_de` solo va en esos) y queda en el rango.
            let _ = self.director.poner_valor(e as u8, v);
            self.redibujar = true;
            if grafico == SIN_GRAFICO {
                continue;
            }
            let guardado = self.anillos[grafico as usize].as_mut().is_some_and(|a| a.sumar(v));
            if !guardado && !self.dicho_sin_memoria {
                self.dicho_sin_memoria = true;
                self.fallo = Some(ErrorCarga { tipo: TipoError::SinMemoriaGrafico, entidad: e as u8, nombre: "", sugerencia: None, tiene: 0, entran: PUNTOS_GRAFICO });
            }
        }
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

    /// Dibuja todo en `lienzo`: el fondo (con su luz, si tiene), los widgets, con los textos
    /// de ahora, y el puntero.
    pub fn dibujar(&mut self, lienzo: &Surface) {
        self.pintar_fondo(lienzo);
        let valores = self.textos.todos();
        let n = self.textos.len();
        let historias = Historias { anillos: &self.anillos, grafico_de: &self.grafico_de };
        dibujar_todos_con(lienzo, &self.paleta, &self.director, &valores[..n], &historias);
        dibujar_puntero(lienzo, self.puntero);
        self.redibujar = false;
    }
}

impl<'a, const R: usize, const O: usize> Puerta<'a, R, O> {
    /// El fondo: parejo, o con la luz de la app. Con memoria propia, la luz se pinta una vez y
    /// después se copia.
    fn pintar_fondo(&mut self, lienzo: &Surface) {
        let Some(luz) = self.luz else {
            lienzo.clear(self.paleta.fondo);
            return;
        };
        let (ancho, alto) = self.pantalla;
        let Some(memoria) = self.fondo.as_deref_mut().filter(|m| m.len() >= ancho as usize * alto as usize) else {
            pintar_luz(lienzo, &luz, self.paleta.fondo, ancho, alto);
            return;
        };
        // SAFETY: `memoria` mide al menos ancho × alto (se acaba de mirar) y vive tanto como la
        // puerta; la vista se usa solo acá.
        let fondo = unsafe { lienzo.mismo_formato(memoria.as_mut_ptr(), ancho, alto, ancho) };
        if !self.fondo_listo {
            pintar_luz(&fondo, &luz, self.paleta.fondo, ancho, alto);
            self.fondo_listo = true;
        }
        lienzo.copiar_de(&fondo);
    }
}

/// Los valores de antes de cada gráfico, para el dibujo.
struct Historias<'b, 'a> {
    anillos: &'b [Option<Anillo<'a>>],
    grafico_de: &'b [u8],
}

impl Renglones for Historias<'_, '_> {
    fn texto(&self, _e: u8, _k: usize) -> &str {
        ""
    }

    fn serie(&self, e: u8) -> Option<Serie<'_>> {
        let k = *self.grafico_de.get(e as usize)?;
        self.anillos.get(k as usize)?.as_ref().map(|a| a.serie())
    }
}

/// El color parejo y, encima, la luz desde su esquina.
fn pintar_luz(s: &Surface, luz: &Luz, fondo: Rgb, ancho: u32, alto: u32) {
    s.clear(fondo);
    let (x, y) = luz.punto(0, 0, ancho, alto);
    let color = Rgb::new((luz.color >> 16) as u8, (luz.color >> 8) as u8, luz.color as u8);
    s.iluminar(x, y, color, luz.fuerza, luz.alcance);
}

/// El error de una app que dio más textos o números de los que entran.
fn demasiados(tipo: TipoError, tiene: usize, entran: usize) -> ErrorCarga {
    ErrorCarga { tipo, entidad: 0, nombre: "", sugerencia: None, tiene, entran }
}
