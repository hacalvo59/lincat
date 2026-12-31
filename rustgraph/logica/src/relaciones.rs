//! La tabla de Relaciones: lo único que escribe el programador. Una fila por widget usado: qué
//! widget es, qué etiqueta lleva, dónde va y adónde lleva (`→ guardar`, una clave foránea hacia
//! una función de la app). El número de la fila es la **entidad** del bus: dice *cuál* es («el
//! botón Guardar de esta ventana»), mientras la clave del catálogo dice *qué* es.
//!
//! Todo se declara de a uno. La excepción son las opciones de una caja: van debajo de ella,
//! porque se navegan juntas, y se guardan seguidas en su propia lista.
//!
//! Los textos son `&'static str`: las declaraciones se compilan con el programa. Se pueden
//! escribir como una constante ([`declarar`]): un error al declarar sale al compilar, no al
//! correr. Los destinos, las condiciones (`si hay_codigo`) y los textos de la app se buscan en la
//! app al cargar (lo hace el director); acá se revisan los topes, y todo error se dice en
//! castellano y con cómo arreglarlo.

use crate::acomodo::{Acomodo, Reparto};
use crate::widgets::{def, Contenedor, DefWidget, Valor};
use rustgraph_catalogo::widget;
use motor::q64::Q64;

/// Filas a lo sumo: la entidad tiene 7 bits en la cabecera del bus.
pub const MAX_ENTIDADES: usize = 128;

/// Dónde va un widget.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lugar {
    /// Un rectángulo en píxeles: x, y, ancho, alto.
    En([Q64; 4]),
    /// En el borde derecho del panel que se nombra (su lugar lo calcula el director con el
    /// panel y el ancho de las opciones).
    BordeDerecho(&'static str),
    /// Adentro de un panel o una ventana (la entidad `de`, declarada antes): debajo de lo que ya
    /// tiene, con su ancho y su alto (cero: el de siempre del widget).
    Dentro { de: u8, ancho: Q64, alto: Q64 },
    /// En una celda de una grilla (la entidad `de`, declarada antes): ocupa la celda entera.
    Celda { de: u8, fila: u8, columna: u8 },
    /// A un lado de un divisor (la entidad `de`, declarada antes): ocupa la zona entera, la
    /// primera (`lado` 0: la de la izquierda, o la de arriba si está acostado) o la segunda
    /// (`lado` 1). Cuando la raya se mueve, el director lo vuelve a colocar, con todo lo que
    /// lleva adentro.
    Lado { de: u8, lado: u8 },
}

/// Filas y columnas a lo sumo en una grilla.
pub const MAX_CELDAS: u8 = 16;

/// Una fila: un widget usado.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Relacion {
    /// Su número en el catálogo Widgets.
    pub widget: u8,
    pub etiqueta: &'static str,
    pub lugar: Lugar,
    /// La función de la app adonde lleva ("" si no lleva a ninguna: la caja lleva por cada
    /// opción).
    pub destino: &'static str,
    /// Sus opciones: desde `primera`, `opciones` seguidas en la lista de opciones.
    pub primera: u16,
    pub opciones: u16,
    /// Su variante (`rustgraph_catalogo::variante`): el mismo widget con otro aspecto.
    pub variante: u8,
    /// Su valor y su rango, si lleva valor (la casilla, el deslizador); si no, cero.
    pub valor: Q64,
    pub min: Q64,
    pub max: Q64,
    /// Si es una grilla: en cuántas filas y columnas se reparte (1 × 1 si no dice otra cosa).
    pub filas: u8,
    pub columnas: u8,
    /// Su ícono (`rustgraph_catalogo::icono`; 0 = ninguno).
    pub icono: u8,
    /// La condición de la app que lo habilita ("" = siempre): sin ella queda apagado.
    pub si: &'static str,
    /// La condición de la app que lo deja alternado ("" = nunca).
    pub activo_si: &'static str,
    /// Un clic alcanza para abrir (el árbol; `r.un_clic()`).
    pub un_clic: bool,
    /// Adónde lleva cada aviso que no es «tocado» ni «cambiado» (el índice es el aviso menos
    /// 2: cerrar, movido, menú…; "" si a ninguna). Desde la versión 7.
    pub al: [&'static str; AVISOS_AL],
    /// El menú contextual lleva arriba un título: el valor de este texto de la app ("" = sin
    /// título; `r.titulo_de("lo_elegido")`). Desde la versión 16.
    pub titulo_de: &'static str,
    /// El menú contextual deja a la izquierda de cada orden el lugar de su dibujo, que hace la
    /// app (`r.con_iconos()`). Desde la versión 16.
    pub iconos: bool,
    /// La ayuda que aparece con el puntero encima del botón con ícono ("" = su etiqueta;
    /// `r.ayuda("Línea (L)")`). Desde la versión 17.
    pub ayuda: &'static str,
    /// La ayuda del botón con ícono la da la app al dibujar (`Renglones::texto(e, 0)`): cambia
    /// con lo que muestra el botón (`r.ayuda_de_la_app()`). Desde la versión 21.
    pub ayuda_de_la_app: bool,
    /// La condición de la app sin la cual no se ve, con todo lo que lleva adentro ("" =
    /// siempre; `r.ver("pestana_sketch")`). Desde la versión 17.
    pub ver: &'static str,
    /// Su sombra propia, si la app la pidió (`r.sombra(Sombra { … })`); si no, la del tema.
    /// Desde la versión 23.
    pub sombra: Option<Sombra>,
    /// Su luz propia, si la app la pidió (`r.luz(Luz { … })`): el relleno del panel se aclara
    /// desde una esquina. Desde la versión 23.
    pub luz: Option<crate::Luz>,
    /// El número de la app que muestra, por su nombre ("" = ninguno; `r.valor_de("carga")`):
    /// la puerta de entrada se lo pone cada vez que la app lo cambia. Desde la versión 24.
    pub valor_de: &'static str,
    /// La luz que corre por su borde, si la app la pidió (`r.luz_que_corre(LuzQueCorre { … })`).
    /// Desde la versión 24.
    pub luz_que_corre: Option<crate::LuzQueCorre>,
    /// Con forma de píldora (`r.pildora()`): las puntas son medio círculo.
    pub pildora: bool,
    /// Su color propio, como 0xRRGGBB (`r.poner_color(c)`; desde la versión 28): el que pone
    /// la app a mano, sin importar lo que hace ni lo que dice. `None`: el del tema.
    pub color: Option<u32>,
    /// Con relieve (`r.poner_relieve()`; desde la versión 28): el botón con volumen.
    pub relieve: bool,
    /// Cómo se porta adentro de un contenedor que reparte (`r.acomodo(Acomodo { … })`): si se
    /// estira, cómo se alinea, su mínimo. Desde la versión 26.
    pub acomodo: Option<Acomodo>,
    /// Si es un panel o una ventana que reparte su espacio entre lo de adentro
    /// (`r.reparto(Reparto { … })`): fila o columna, pareja, separación, margen. Desde la
    /// versión 26.
    pub reparto: Option<Reparto>,
}

/// Una sombra elegida por la app: el color, cuánto se ve, cuánto se corre a lo ancho y a lo
/// alto, y en cuántos píxeles se difumina. Desde la versión 23.
///
/// ```text
///  luz ↘
///   ┌──────────┐
///   │  widget  │▓
///   │          │▓   ← dx: cuánto se corre a la derecha (negativo: a la izquierda)
///   └──────────┘▓
///     ▓▓▓▓▓▓▓▓▓▓▓   ← dy: cuánto baja (negativo: sube); blur: en cuántos píxeles se apaga
/// ```
///
/// Con la luz arriba a la izquierda, la sombra cae abajo a la derecha:
/// `declarar(r.sombra(Sombra { color: 0xE040FB, opacidad: 255, dx: 8, dy: 8, blur: 2 }))`.
/// Con `dx` y `dy` en cero y un `blur` grande, es un halo alrededor.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sombra {
    /// El color, como 0xRRGGBB: 0x000000 es negro, 0xFF00FF magenta.
    pub color: u32,
    /// Cuánto se ve: de 0 (nada) a 255 (entera).
    pub opacidad: u8,
    /// Cuántos píxeles se corre a la derecha; negativo, a la izquierda. De −[`MAX_DY_SOMBRA`]
    /// a [`MAX_DY_SOMBRA`].
    pub dx: i8,
    /// Cuántos píxeles baja; negativo, sube. De −[`MAX_DY_SOMBRA`] a [`MAX_DY_SOMBRA`].
    pub dy: i8,
    /// En cuántos píxeles se apaga, hasta [`MAX_BLUR_SOMBRA`].
    pub blur: u8,
}

/// Lo más lejos que llega la luz propia de un panel, en píxeles.
pub const MAX_ALCANCE_LUZ: u32 = 4096;

/// Lo más que puede correrse una sombra propia (a lo ancho o a lo alto), en píxeles.
pub const MAX_DY_SOMBRA: i8 = 32;
/// Lo más que puede difuminarse una sombra propia, en píxeles.
pub const MAX_BLUR_SOMBRA: u8 = 48;

/// Los avisos que pueden llevar a una función propia: del 2 (`cerrar`) en adelante.
pub const AVISOS_AL: usize = rustgraph_catalogo::aviso::N as usize - 2;

/// Una opción de una caja (un renglón). Se arma por partes:
/// `Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("puede_preguntar")`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Opcion {
    pub texto: &'static str,
    /// O, en lugar del texto, un texto de la app que cambia (el nombre de una máquina del
    /// taller): su nombre. `texto` queda como el que se ve si la app no dice nada. Desde la
    /// versión 27.
    pub texto_de: &'static str,
    /// El atajo, a la derecha y apagado ("" si no tiene).
    pub atajo: &'static str,
    /// O, en lugar del atajo, un texto de la app que cambia (el modelo elegido): su nombre.
    pub atajo_de: &'static str,
    /// La condición de la app que la habilita ("" = siempre).
    pub si: &'static str,
    pub destino: &'static str,
    /// Otra opción en su lugar, cuando se cumple su condición (en el mismo renglón: «Preguntar»
    /// o, mientras llega la respuesta, «Parar la respuesta»). Habilitada mientras se muestra.
    pub en_lugar: EnLugar,
    /// Lleva una raya arriba: separa un grupo de renglones del anterior.
    pub raya: bool,
    /// La condición de la app sin la cual no se ve ("" = siempre se ve). Solo en el menú
    /// contextual: los renglones que se ven se juntan; la raya de una escondida no se ve, y
    /// arriba de todo no va ninguna. Desde la versión 16.
    pub ver: &'static str,
    /// En la dona: el número de la app que dice cuánto vale esta porción ("" = ninguno; la
    /// app la pone con `Director::poner_parte`). Desde la versión 24.
    pub valor_de: &'static str,
}

/// La opción que va en lugar de otra ("" en `texto` = ninguna).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EnLugar {
    pub texto: &'static str,
    pub si: &'static str,
    pub destino: &'static str,
}

impl EnLugar {
    pub const NINGUNA: EnLugar = EnLugar { texto: "", si: "", destino: "" };
}

impl Opcion {
    /// Una opción con su texto y adónde lleva; lo demás, nada.
    pub const fn nueva(texto: &'static str, destino: &'static str) -> Opcion {
        Opcion { texto, texto_de: "", atajo: "", atajo_de: "", si: "", destino, en_lugar: EnLugar::NINGUNA, raya: false, ver: "", valor_de: "" }
    }

    /// Una porción de la dona: su nombre y el número de la app que dice cuánto vale:
    /// `r.opcion(Opcion::parte("Cortando", "cortando"))`. Desde la versión 24.
    pub const fn parte(texto: &'static str, valor_de: &'static str) -> Opcion {
        Opcion { valor_de, ..Opcion::nueva(texto, "") }
    }

    pub const fn atajo(mut self, atajo: &'static str) -> Opcion {
        self.atajo = atajo;
        self
    }

    pub const fn atajo_de(mut self, texto_de_la_app: &'static str) -> Opcion {
        self.atajo_de = texto_de_la_app;
        self
    }

    /// El texto del renglón lo da la app: `Opcion::nueva("Máquina 1", "maquina_1").texto_de("maquina_1")`.
    /// Desde la versión 27.
    pub const fn texto_de(mut self, texto_de_la_app: &'static str) -> Opcion {
        self.texto_de = texto_de_la_app;
        self
    }

    pub const fn si(mut self, condicion: &'static str) -> Opcion {
        self.si = condicion;
        self
    }

    /// Se ve solo mientras se cumpla esa condición (en el menú contextual): las órdenes que
    /// tienen sentido para lo elegido.
    pub const fn ver(mut self, condicion: &'static str) -> Opcion {
        self.ver = condicion;
        self
    }

    /// Una raya arriba de esta opción: empieza otro grupo («Seleccionar todo» separado de
    /// «Cortar, Copiar, Pegar»).
    pub const fn raya(mut self) -> Opcion {
        self.raya = true;
        self
    }

    /// `o "Parar la respuesta" si corriendo → parar`.
    pub const fn o(mut self, texto: &'static str, si: &'static str, destino: &'static str) -> Opcion {
        self.en_lugar = EnLugar { texto, si, destino };
        self
    }
}

/// Lo que puede salir mal al declarar.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ErrorRelacion {
    /// No existe ese widget en el catálogo.
    WidgetDesconocido(u8),
    /// Ya hay tantos widgets como entidades tiene el bus (o como filas dio la app).
    Llena,
    /// Una opción sin un widget arriba.
    OpcionSinCaja,
    /// Ese widget no lleva opciones.
    NoLlevaOpciones,
    /// La caja ya tiene todas las opciones que puede llevar.
    DemasiadasOpciones,
    /// La lista de opciones que dio la app está llena.
    SinLugarParaOpciones,
    /// Una opción en lugar de otra sin su condición.
    SinCondicionEnLugar,
    /// Una variante sin un widget arriba.
    VarianteSinWidget,
    /// No hay ninguna variante con ese número.
    VarianteDesconocida(u8),
    /// Un valor o un rango sin un widget arriba.
    ValorSinWidget,
    /// El widget de arriba no lleva valor.
    NoLlevaValor,
    /// El rango de ese widget es siempre el mismo (la casilla: 0 o 1).
    RangoFijo,
    /// El mínimo es más grande que el máximo.
    RangoAlReves,
    /// El valor queda fuera del rango.
    ValorFueraDeRango,
    /// Va adentro de una entidad que no existe todavía (hay que declararla antes).
    ContenedorDesconocido(u8),
    /// Va adentro de algo que no apila (solo el panel, la ventana y la barra).
    NoApila,
    /// Va en una celda, o se reparte en celdas, algo que no es una grilla.
    NoEsGrilla,
    /// Esa celda no existe en la grilla.
    CeldaFuera,
    /// Una grilla de 0 o de más de [`MAX_CELDAS`] filas o columnas.
    CeldasDeMas,
    /// Va a un lado de algo que no es un divisor.
    NoEsDivisor,
    /// Un divisor tiene dos lados: el 0 y el 1.
    LadoFuera,
    /// Un ícono, una condición o un alternado sin un widget arriba.
    SinWidgetArriba,
    /// No hay ningún ícono con ese número en el catálogo.
    IconoDesconocido(u8),
    /// Ese aviso no existe o no lleva función propia (los propios van del 2 en adelante).
    AvisoDesconocido(u8),
    /// El título, los dibujos o las órdenes que se esconden son del menú contextual.
    SoloContextual,
    /// La ayuda aparte es del botón con ícono.
    SoloHerramienta,
    /// Ese widget aparece y se esconde solo: no se esconde con una condición.
    NoSeEsconde,
    /// El widget de arriba no tiene capa de sombra (desde la versión 23).
    NoLlevaSombra,
    /// La sombra pide de más: un color, un corrimiento o un difuminado fuera de lo que entra.
    SombraFuera,
    /// Un color que no es 0xRRGGBB (pasa de 0xFFFFFF; desde la versión 28).
    ColorFuera,
    /// La luz propia es del panel y de la grilla (desde la versión 23).
    NoLlevaLuz,
    /// La luz que corre es del botón, del panel y de la etiqueta (desde la versión 24).
    NoCorreLuz,
    /// La forma de píldora es del botón.
    PildoraSinBoton,
    /// El relieve es del botón (desde la versión 28).
    RelieveSinBoton,
    /// La luz que corre pide de más: un color, una vuelta, un largo, un grosor o una fuerza
    /// fuera de lo que entra.
    LuzQueCorreFuera,
    /// La luz pide de más: un color o un alcance fuera de lo que entra.
    LuzFuera,
    /// Reparte su espacio algo que no es un panel ni una ventana (desde la versión 26).
    NoReparte,
}

impl ErrorRelacion {
    /// Qué pasó y cómo arreglarlo, en castellano.
    pub const fn mensaje(self) -> &'static str {
        match self {
            ErrorRelacion::WidgetDesconocido(_) => "no hay ningún widget con ese número en el catálogo; usá una palabra del catálogo Widgets",
            ErrorRelacion::Llena => "ya hay 128 widgets en esta ventana (o los que diste de lugar); repartilos en otra ventana o da más lugar",
            ErrorRelacion::OpcionSinCaja => "esta opción no tiene un widget arriba; escribí la caja, la desplegable o el menú primero y las opciones debajo",
            ErrorRelacion::NoLlevaOpciones => "el widget de arriba no lleva opciones; las opciones van debajo de una caja, una desplegable o un menú",
            ErrorRelacion::DemasiadasOpciones => "el widget de arriba ya tiene todas las opciones que lleva (una caja, 128; un diálogo, 3 botones); repartilas en dos",
            ErrorRelacion::SinLugarParaOpciones => "no queda lugar para más opciones en la lista que diste; da más lugar",
            ErrorRelacion::SinCondicionEnLugar => "la opción que va en lugar de otra necesita su condición (si …); sin ella no se sabe cuándo mostrarla",
            ErrorRelacion::VarianteSinWidget => "esta variante no tiene un widget arriba; escribí el widget primero y la variante después",
            ErrorRelacion::VarianteDesconocida(_) => "no hay ninguna variante con ese número; usá una de rustgraph_catalogo::variante",
            ErrorRelacion::ValorSinWidget => "este valor no tiene un widget arriba; escribí el widget primero y el valor después",
            ErrorRelacion::NoLlevaValor => "el widget de arriba no lleva valor; el valor va debajo de una casilla o un deslizador",
            ErrorRelacion::RangoFijo => "el rango de este widget no se elige (la casilla va de 0 a 1; la desplegable, de la primera opción a la última); sacá el rango",
            ErrorRelacion::RangoAlReves => "el mínimo es más grande que el máximo; dalos vuelta",
            ErrorRelacion::ContenedorDesconocido(_) => "va adentro de una fila que todavía no existe; declará el panel, la ventana o la grilla antes que lo que lleva adentro",
            ErrorRelacion::NoApila => "va adentro de algo que no apila; adentro se ponen cosas en un panel, una ventana o una barra (en una grilla, con Lugar::Celda)",
            ErrorRelacion::NoEsGrilla => "las celdas son de una grilla; para un panel o una ventana usá Lugar::Dentro",
            ErrorRelacion::CeldaFuera => "esa celda no existe en la grilla; mirá sus filas y columnas (se cuentan desde 0) o agrandala con celdas",
            ErrorRelacion::CeldasDeMas => "una grilla va de 1 a 16 filas y columnas; repartila en dos",
            ErrorRelacion::NoEsDivisor => "los lados son de un divisor; para un panel o una ventana usá Lugar::Dentro, para una grilla Lugar::Celda",
            ErrorRelacion::LadoFuera => "un divisor tiene dos lados: el 0 (izquierda o arriba) y el 1 (derecha o abajo)",
            ErrorRelacion::SinWidgetArriba => "el ícono, la condición (si) o el alternado no tienen un widget arriba; escribí el widget primero",
            ErrorRelacion::IconoDesconocido(_) => "no hay ningún ícono con ese número; usá uno de rustgraph_catalogo::icono",
            ErrorRelacion::AvisoDesconocido(_) => "ese aviso no lleva función propia; usá uno de rustgraph_catalogo::aviso del 2 en adelante (tocado y cambiado van al destino de la fila)",
            ErrorRelacion::SoloHerramienta => "la ayuda aparte (ayuda) es del botón con ícono (herramienta); en otro widget, el texto es su etiqueta",
            ErrorRelacion::NoSeEsconde => "este widget aparece y se esconde solo (un menú, un diálogo); no lleva ver: sacalo",
            ErrorRelacion::SoloContextual => "los dibujos (con_iconos) y las órdenes que se esconden (ver) son del menú contextual, y el título (titulo_de) del menú contextual, la etiqueta, el medidor, el vúmetro, el indicador, el gráfico o la dona; en otro widget, sacalos",
            ErrorRelacion::ColorFuera => "el color va como 0xRRGGBB: de 0x000000 a 0xFFFFFF",
            ErrorRelacion::NoLlevaSombra => "el widget de arriba no tiene capa de sombra (la tienen el panel, la ventana, el botón y los que tienen fondo); sacá la sombra o ponela en el panel que lo lleva",
            ErrorRelacion::SombraFuera => "la sombra pide de más: el color va de 0x000000 a 0xFFFFFF, dx y dy de -32 a 32 píxeles y blur hasta 48; achicá el número",
            ErrorRelacion::NoLlevaLuz => "la luz propia es del panel y de la grilla (los que tienen fondo); ponela en el panel que lo lleva",
            ErrorRelacion::LuzFuera => "la luz pide de más: el color va de 0x000000 a 0xFFFFFF y el alcance de 1 a 4096 píxeles",
            ErrorRelacion::NoReparte => "solo un panel o una ventana reparten su espacio entre lo que llevan adentro; poné el reparto debajo de uno de ellos",
            ErrorRelacion::RelieveSinBoton => "el relieve es del botón; ponelo después de agregar uno",
            ErrorRelacion::PildoraSinBoton => "la forma de píldora es del botón; ponela después de agregar uno",
            ErrorRelacion::NoCorreLuz => "la luz que corre por el borde es del botón, del panel y de la etiqueta; ponela en uno de ellos",
            ErrorRelacion::LuzQueCorreFuera => "la luz que corre pide de más: el color va de 0x000000 a 0xFFFFFF, la fuerza de 1 a 255, la vuelta de 200 a 60000 ms, el largo de 1 a 50 por ciento y el grosor de 1 a 8 píxeles",
            ErrorRelacion::ValorFueraDeRango => "el valor queda fuera del rango; da un valor entre el mínimo y el máximo (el rango primero; en la desplegable, después de sus opciones)",
        }
    }
}

/// Para declarar como constante: un error al declarar para la compilación con su mensaje.
/// `declarar(r.opcion(Opcion::nueva("Guardar", "guardar")));`
pub const fn declarar<T: Copy>(r: Result<T, ErrorRelacion>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{}", e.mensaje()),
    }
}

/// La tabla: `R` filas y `O` opciones en total (las elige la app, con sus topes).
#[derive(Clone, Debug)]
pub struct Relaciones<const R: usize, const O: usize> {
    filas: [Option<Relacion>; R],
    n: usize,
    opciones: [Option<Opcion>; O],
    n_opciones: usize,
    /// La versión de los catálogos con que se declararon (ver `rustgraph_catalogo::VERSION`).
    version: u16,
}

impl<const R: usize, const O: usize> Default for Relaciones<R, O> {
    fn default() -> Self {
        Self::nueva()
    }
}

impl<const R: usize, const O: usize> Relaciones<R, O> {
    /// Relaciones vacías, con la versión de los catálogos de este RustGraph.
    pub const fn nueva() -> Self {
        Relaciones { filas: [None; R], n: 0, opciones: [None; O], n_opciones: 0, version: rustgraph_catalogo::VERSION }
    }

    /// Las mismas relaciones, declaradas para otra versión de los catálogos (p. ej. las que se
    /// leen de un archivo guardado). El director la revisa al cargar.
    pub const fn con_version(mut self, version: u16) -> Self {
        self.version = version;
        self
    }

    /// La versión de los catálogos con que se declararon.
    pub const fn version(&self) -> u16 {
        self.version
    }

    /// Declara un widget. Devuelve su entidad.
    pub const fn agregar(&mut self, widget: u8, etiqueta: &'static str, lugar: Lugar, destino: &'static str) -> Result<u8, ErrorRelacion> {
        if def(widget).is_none() {
            return Err(ErrorRelacion::WidgetDesconocido(widget));
        }
        if self.n >= R || self.n >= MAX_ENTIDADES {
            return Err(ErrorRelacion::Llena);
        }
        // Lo que va adentro de otro: el de afuera ya declarado y del tipo que corresponde.
        match lugar {
            Lugar::Dentro { de, .. } | Lugar::Celda { de, .. } | Lugar::Lado { de, .. } => {
                let Some(afuera) = (if (de as usize) < self.n { self.filas[de as usize] } else { None }) else {
                    return Err(ErrorRelacion::ContenedorDesconocido(de));
                };
                let c = match def(afuera.widget) {
                    Some(w) => w.contenedor,
                    None => Contenedor::No,
                };
                match (lugar, c) {
                    (Lugar::Dentro { .. }, Contenedor::Pila { .. } | Contenedor::Fila { .. } | Contenedor::Columna { .. }) => {}
                    (Lugar::Dentro { .. }, _) => return Err(ErrorRelacion::NoApila),
                    (Lugar::Celda { fila, columna, .. }, Contenedor::Grilla) => {
                        if fila >= afuera.filas || columna >= afuera.columnas {
                            return Err(ErrorRelacion::CeldaFuera);
                        }
                    }
                    (Lugar::Lado { lado, .. }, Contenedor::Partido) => {
                        if lado > 1 {
                            return Err(ErrorRelacion::LadoFuera);
                        }
                    }
                    (Lugar::Lado { .. }, _) => return Err(ErrorRelacion::NoEsDivisor),
                    _ => return Err(ErrorRelacion::NoEsGrilla),
                }
            }
            _ => {}
        }
        let (min, max) = match def(widget) {
            Some(DefWidget { valor: Valor::Fijo { min, max } | Valor::Libre { min, max }, .. }) => (Q64::de_entero(min), Q64::de_entero(max)),
            _ => (Q64::CERO, Q64::CERO),
        };
        self.filas[self.n] = Some(Relacion { widget, etiqueta, lugar, destino, primera: self.n_opciones as u16, opciones: 0, variante: 0, valor: min, min, max, filas: 1, columnas: 1, icono: 0, si: "", activo_si: "", un_clic: false, al: [""; AVISOS_AL], titulo_de: "", iconos: false, ayuda: "", ayuda_de_la_app: false, ver: "", sombra: None, luz: None, valor_de: "", luz_que_corre: None, pildora: false, color: None, relieve: false, acomodo: None, reparto: None });
        self.n += 1;
        Ok((self.n - 1) as u8)
    }

    /// Declara una opción debajo del último widget (que tiene que llevar opciones).
    pub const fn opcion(&mut self, o: Opcion) -> Result<(), ErrorRelacion> {
        if self.n == 0 {
            return Err(ErrorRelacion::OpcionSinCaja);
        }
        let Some(mut fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::OpcionSinCaja);
        };
        let max = match def(fila.widget) {
            Some(w) => w.max_opciones,
            None => 0,
        };
        if max == 0 {
            return Err(ErrorRelacion::NoLlevaOpciones);
        }
        if fila.opciones as i64 >= max {
            return Err(ErrorRelacion::DemasiadasOpciones);
        }
        if self.n_opciones >= O {
            return Err(ErrorRelacion::SinLugarParaOpciones);
        }
        if !o.valor_de.is_empty() && fila.widget != widget::DONA && fila.widget != widget::BRAZO {
            return Err(ErrorRelacion::NoLlevaValor);
        }
        if !o.en_lugar.texto.is_empty() && o.en_lugar.si.is_empty() {
            return Err(ErrorRelacion::SinCondicionEnLugar);
        }
        if !o.ver.is_empty() && fila.widget != widget::CONTEXTUAL {
            return Err(ErrorRelacion::SoloContextual);
        }
        self.opciones[self.n_opciones] = Some(o);
        self.n_opciones += 1;
        fila.opciones += 1;
        if let Some(DefWidget { valor: Valor::Renglon, .. }) = def(fila.widget) {
            // Su valor va de la primera opción a la última.
            fila.max = Q64::de_entero(fila.opciones as i64 - 1);
        }
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da una variante al último widget declarado (`rustgraph_catalogo::variante`):
    /// `declarar(r.variante(variante::SUGERIDO))`.
    pub const fn variante(&mut self, v: u8) -> Result<(), ErrorRelacion> {
        if v >= rustgraph_catalogo::variante::N {
            return Err(ErrorRelacion::VarianteDesconocida(v));
        }
        if self.n == 0 {
            return Err(ErrorRelacion::VarianteSinWidget);
        }
        let Some(mut fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::VarianteSinWidget);
        };
        fila.variante = v;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Cambia la última fila declarada con `f`.
    const fn ultima(&self) -> Result<Relacion, ErrorRelacion> {
        if self.n == 0 {
            return Err(ErrorRelacion::SinWidgetArriba);
        }
        match self.filas[self.n - 1] {
            Some(f) => Ok(f),
            None => Err(ErrorRelacion::SinWidgetArriba),
        }
    }

    /// Le da una sombra propia al último widget declarado, en lugar de la del tema:
    /// `declarar(r.sombra(Sombra { color: 0xE040FB, opacidad: 255, dx: 8, dy: 8, blur: 2 }))`.
    /// El tema todavía puede apagarla (el de taller apaga la capa de sombra entera).
    pub const fn sombra(&mut self, s: Sombra) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        let lleva = match def(fila.widget) {
            Some(w) => w.activas & (1 << rustgraph_catalogo::capa::SOMBRA) != 0,
            None => false,
        };
        if !lleva {
            return Err(ErrorRelacion::NoLlevaSombra);
        }
        let dx_entra = s.dx >= -MAX_DY_SOMBRA && s.dx <= MAX_DY_SOMBRA;
        let dy_entra = s.dy >= -MAX_DY_SOMBRA && s.dy <= MAX_DY_SOMBRA;
        if s.color > 0xFF_FFFF || !dx_entra || !dy_entra || s.blur > MAX_BLUR_SOMBRA {
            return Err(ErrorRelacion::SombraFuera);
        }
        fila.sombra = Some(s);
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da una luz propia al último widget declarado (un panel o una grilla): su relleno se
    /// aclara desde una esquina. Al revés que la luz del fondo, el panel se despega y flota:
    /// `declarar(r.luz(Luz { color: 0xFFFFFF, fuerza: 18, alcance: 400, desde: Esquina::AbajoDerecha }))`.
    /// Va en la capa Brillo, que se enciende; el tema todavía la puede apagar.
    pub const fn luz(&mut self, l: crate::Luz) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if fila.widget != rustgraph_catalogo::widget::PANEL && fila.widget != rustgraph_catalogo::widget::GRILLA {
            return Err(ErrorRelacion::NoLlevaLuz);
        }
        if l.color > 0xFF_FFFF || l.alcance == 0 || l.alcance > MAX_ALCANCE_LUZ {
            return Err(ErrorRelacion::LuzFuera);
        }
        fila.luz = Some(l);
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Una luz que corre por el borde del último widget declarado (un botón, un panel o una
    /// etiqueta): `declarar(r.luz_que_corre(LuzQueCorre { color: 0xFFFFFF, fuerza: 220,
    /// vuelta_ms: 3000, largo: 18, grosor: 1 }))`. Lo que no corresponde lo dice. Desde la
    /// versión 24.
    pub const fn luz_que_corre(&mut self, l: crate::LuzQueCorre) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        let lleva = matches!(fila.widget, widget::BOTON | widget::PANEL | widget::ETIQUETA);
        if !lleva {
            return Err(ErrorRelacion::NoCorreLuz);
        }
        let fuera = l.color > 0xFF_FFFF
            || l.fuerza == 0
            || l.vuelta_ms < crate::VUELTA_MIN_MS
            || l.vuelta_ms > crate::VUELTA_MAX_MS
            || l.largo == 0
            || l.largo > 50
            || l.grosor == 0
            || l.grosor > crate::MAX_GROSOR_LUZ;
        if fuera {
            return Err(ErrorRelacion::LuzQueCorreFuera);
        }
        fila.luz_que_corre = Some(l);
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da un color propio al último widget declarado, como 0xRRGGBB, sin importar lo que
    /// hace ni lo que dice: `declarar(r.poner_color(0x2E7D32))`. Cada widget lo usa donde va
    /// su color principal (el botón y el panel, el relleno; la etiqueta, la letra). Se suma a
    /// la variante. Desde la versión 28.
    pub const fn poner_color(&mut self, color: u32) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if color > 0xFF_FFFF {
            return Err(ErrorRelacion::ColorFuera);
        }
        fila.color = Some(color);
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da relieve al último botón declarado: sombra abajo, más claro arriba que abajo y un
    /// filo de luz; hundido al apretarlo (`declarar(r.poner_relieve())`). Se suma a la variante
    /// y al color propio. Desde la versión 28.
    pub const fn poner_relieve(&mut self) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if fila.widget != widget::BOTON {
            return Err(ErrorRelacion::RelieveSinBoton);
        }
        fila.relieve = true;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da forma de píldora al último botón declarado: las puntas son medio círculo
    /// (`declarar(r.pildora())`). Se suma a su variante: un botón sugerido puede ser píldora.
    /// Desde la versión 25.
    pub const fn pildora(&mut self) -> Result<(), ErrorRelacion> {
        let mut fila = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if fila.widget != widget::BOTON {
            return Err(ErrorRelacion::PildoraSinBoton);
        }
        fila.pildora = true;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Cómo se porta el último widget declarado adentro de un panel o una ventana que reparte:
    /// `declarar(r.acomodo(Acomodo { estirar_ancho: true, ..Acomodo::QUIETO }))`. Sin acomodo,
    /// no se estira y llena su parte. Desde la versión 26.
    pub const fn acomodo(&mut self, a: Acomodo) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.acomodo = Some(a);
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último panel o ventana declarado reparte su espacio entre lo que lleva adentro
    /// (`Lugar::Dentro`), en fila o en columna, cada vez que cambia de tamaño:
    /// `declarar(r.reparto(Reparto { direccion: Direccion::Fila, pareja: true, separacion: 12,
    /// margen: 12 }))`. Desde la versión 26.
    pub const fn reparto(&mut self, p: Reparto) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if f.widget != widget::PANEL && f.widget != widget::VENTANA {
            return Err(ErrorRelacion::NoReparte);
        }
        f.reparto = Some(p);
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// Le da un ícono al último widget declarado: `declarar(r.icono(icono::GUARDAR))`.
    pub const fn icono(&mut self, n: u8) -> Result<(), ErrorRelacion> {
        if !rustgraph_catalogo::existe(rustgraph_catalogo::Clave::nueva(rustgraph_catalogo::cat::ICONOS, n)) {
            return Err(ErrorRelacion::IconoDesconocido(n));
        }
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.icono = n;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último widget declarado queda apagado mientras la app no cumpla esa condición:
    /// `declarar(r.si("hay_cambios"))`. (Para las opciones de una caja, `Opcion::si`.)
    pub const fn si(&mut self, condicion: &'static str) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.si = condicion;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El aviso `aviso` del último widget declarado lleva a la función `destino` de la app:
    /// `declarar(r.al(aviso::CERRAR, "cerrar_archivo"))`. «Tocado» y «cambiado» van al destino
    /// de la fila.
    pub const fn al(&mut self, aviso: u8, destino: &'static str) -> Result<(), ErrorRelacion> {
        if aviso < 2 || aviso >= rustgraph_catalogo::aviso::N {
            return Err(ErrorRelacion::AvisoDesconocido(aviso));
        }
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.al[(aviso - 2) as usize] = destino;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último widget declarado (un menú contextual) lleva arriba un título: el valor del
    /// texto de la app con ese nombre (lo que está elegido): `declarar(r.titulo_de("elegido"))`.
    /// En una etiqueta, lo que dice es ese texto de la app (el tiempo de la reproducción; desde
    /// la versión 18). En el medidor y el vúmetro, el número escrito como lo quiere la app
    /// («38,2 %»); en el indicador, lo que dice al lado de la luz (desde la versión 24).
    pub const fn titulo_de(&mut self, texto_de_la_app: &'static str) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        let lleva = matches!(f.widget, widget::CONTEXTUAL | widget::ETIQUETA | widget::MEDIDOR | widget::VUMETRO | widget::INDICADOR | widget::GRAFICO | widget::DONA);
        if !lleva {
            return Err(ErrorRelacion::SoloContextual);
        }
        f.titulo_de = texto_de_la_app;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último widget declarado (un menú contextual) deja a la izquierda de cada orden el
    /// lugar de su dibujo; lo hace la app al dibujar (`Renglones::dibujar_icono`).
    pub const fn con_iconos(&mut self) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if f.widget != widget::CONTEXTUAL {
            return Err(ErrorRelacion::SoloContextual);
        }
        f.iconos = true;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// La ayuda del último widget declarado (un botón con ícono), si no es su etiqueta: la cinta
    /// muestra «Línea» y ayuda «Línea (L)». `declarar(r.ayuda("Línea (L)"))`.
    pub const fn ayuda(&mut self, texto: &'static str) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if f.widget != widget::HERRAMIENTA {
            return Err(ErrorRelacion::SoloHerramienta);
        }
        f.ayuda = texto;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// La ayuda del último widget declarado (un botón con ícono) la da la app al dibujar, como
    /// sus renglones (`Renglones::texto(e, 0)`): para los botones que cambian con lo que se
    /// elige (las relaciones de un croquis). `declarar(r.ayuda_de_la_app())`.
    pub const fn ayuda_de_la_app(&mut self) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if f.widget != widget::HERRAMIENTA {
            return Err(ErrorRelacion::SoloHerramienta);
        }
        f.ayuda_de_la_app = true;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último widget declarado se ve solo mientras se cumpla esa condición, con todo lo que
    /// lleva adentro (las pestañas de la cinta: cada una muestra su franja):
    /// `declarar(r.ver("pestana_sketch"))`. Solo para los que están siempre a la vista (los que
    /// aparecen y se esconden solos, como los menús, ya lo hacen a su manera).
    pub const fn ver(&mut self, condicion: &'static str) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if !matches!(def(f.widget), Some(DefWidget { nace_vivo: true, .. })) {
            return Err(ErrorRelacion::NoSeEsconde);
        }
        f.ver = condicion;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// En el último widget declarado (el árbol o la lista), un clic alcanza para abrir, sin
    /// doble clic: en el árbol la carpeta se abre o se cierra y el archivo avisa «abrir» (como en
    /// los exploradores de proyectos); en la lista la fila avisa «abrir» (los resultados de una
    /// búsqueda): `declarar(r.un_clic())`.
    pub const fn un_clic(&mut self) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.un_clic = true;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// El último widget declarado queda alternado (marcado) mientras la app cumpla esa
    /// condición: `declarar(r.activo_si("simulando"))`.
    pub const fn activo_si(&mut self, condicion: &'static str) -> Result<(), ErrorRelacion> {
        let mut f = match self.ultima() {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        f.activo_si = condicion;
        self.filas[self.n - 1] = Some(f);
        Ok(())
    }

    /// La última fila, para ponerle su valor o su rango: tiene que llevar valor.
    const fn ultima_con_valor(&self) -> Result<(Relacion, Valor), ErrorRelacion> {
        if self.n == 0 {
            return Err(ErrorRelacion::ValorSinWidget);
        }
        let Some(fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::ValorSinWidget);
        };
        match def(fila.widget) {
            Some(DefWidget { valor: Valor::Sin, .. }) | None => Err(ErrorRelacion::NoLlevaValor),
            Some(w) => Ok((fila, w.valor)),
        }
    }

    /// Le da un rango al último widget declarado (el deslizador); su valor arranca en el
    /// mínimo: `declarar(r.rango(Q64::de_entero(0), Q64::de_entero(255)))`.
    pub const fn rango(&mut self, min: Q64, max: Q64) -> Result<(), ErrorRelacion> {
        let (mut fila, v) = match self.ultima_con_valor() {
            Ok(x) => x,
            Err(e) => return Err(e),
        };
        if let Valor::Fijo { .. } | Valor::Renglon = v {
            return Err(ErrorRelacion::RangoFijo);
        }
        if min.0 > max.0 {
            return Err(ErrorRelacion::RangoAlReves);
        }
        fila.min = min;
        fila.max = max;
        fila.valor = min;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// El último widget declarado muestra el número de la app con ese nombre (la carga, la
    /// temperatura): `declarar(r.valor_de("carga"))`. La puerta de entrada se lo pone cada vez
    /// que la app lo cambia; si se pasa del rango, queda en la punta (como la aguja de verdad).
    /// Solo en un widget que lleva valor. Desde la versión 24.
    pub const fn valor_de(&mut self, numero_de_la_app: &'static str) -> Result<(), ErrorRelacion> {
        let (mut fila, _) = match self.ultima_con_valor() {
            Ok(x) => x,
            Err(e) => return Err(e),
        };
        fila.valor_de = numero_de_la_app;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Le da su valor de arranque al último widget declarado (la casilla marcada:
    /// `Q64::UNO`). Tiene que quedar dentro de su rango.
    pub const fn valor(&mut self, v: Q64) -> Result<(), ErrorRelacion> {
        let (mut fila, _) = match self.ultima_con_valor() {
            Ok(x) => x,
            Err(e) => return Err(e),
        };
        if v.0 < fila.min.0 || v.0 > fila.max.0 {
            return Err(ErrorRelacion::ValorFueraDeRango);
        }
        fila.valor = v;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Reparte la última grilla declarada en `filas` × `columnas` celdas iguales (antes de
    /// poner lo que va en ellas): `declarar(r.celdas(2, 3))`.
    pub const fn celdas(&mut self, filas: u8, columnas: u8) -> Result<(), ErrorRelacion> {
        if self.n == 0 {
            return Err(ErrorRelacion::NoEsGrilla);
        }
        let Some(mut fila) = self.filas[self.n - 1] else {
            return Err(ErrorRelacion::NoEsGrilla);
        };
        if !matches!(def(fila.widget), Some(DefWidget { contenedor: Contenedor::Grilla, .. })) {
            return Err(ErrorRelacion::NoEsGrilla);
        }
        if filas == 0 || columnas == 0 || filas > MAX_CELDAS || columnas > MAX_CELDAS {
            return Err(ErrorRelacion::CeldasDeMas);
        }
        fila.filas = filas;
        fila.columnas = columnas;
        self.filas[self.n - 1] = Some(fila);
        Ok(())
    }

    /// Cuántos widgets hay.
    pub const fn len(&self) -> usize {
        self.n
    }

    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// La fila de una entidad.
    pub fn fila(&self, entidad: u8) -> Option<&Relacion> {
        self.filas.get(entidad as usize)?.as_ref()
    }

    /// Las opciones de una entidad, en orden.
    pub fn opciones_de(&self, entidad: u8) -> impl Iterator<Item = &Opcion> {
        let (desde, cuantas) = self.fila(entidad).map_or((0, 0), |f| (f.primera as usize, f.opciones as usize));
        self.opciones[desde..desde + cuantas].iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use rustgraph_catalogo::widget;

    /// El ensayo de la norma: la caja del panel IA.
    fn ia() -> Relaciones<8, 16> {
        let mut r = Relaciones::nueva();
        let e = r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), "").unwrap();
        assert_eq!(e, 0, "la primera fila es la entidad 0");
        r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter")).unwrap();
        r.opcion(Opcion::nueva("Explicar el código", "explicar")).unwrap();
        r.opcion(Opcion::nueva("Insertar el código", "insertar").si("hay_codigo")).unwrap();
        r
    }

    #[test]
    fn la_variante_va_en_el_ultimo_y_lo_que_no_existe_lo_dice() {
        use rustgraph_catalogo::variante;
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        assert_eq!(r.variante(variante::SUGERIDO), Err(ErrorRelacion::VarianteSinWidget));
        r.agregar(widget::BOTON, "Guardar", Lugar::En([Q64::CERO; 4]), "guardar").unwrap();
        assert_eq!(r.variante(variante::N), Err(ErrorRelacion::VarianteDesconocida(variante::N)));
        r.variante(variante::SUGERIDO).unwrap();
        assert_eq!(r.fila(0).unwrap().variante, variante::SUGERIDO);
        assert_eq!(r.opcion(Opcion::nueva("x", "x")), Err(ErrorRelacion::NoLlevaOpciones), "el botón no lleva opciones");
    }

    #[test]
    fn el_valor_y_el_rango_van_en_el_ultimo_y_lo_que_no_va_lo_dice() {
        let q = Q64::de_entero;
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        assert_eq!(r.valor(q(1)), Err(ErrorRelacion::ValorSinWidget));
        r.agregar(widget::BOTON, "Guardar", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!(r.valor(q(1)), Err(ErrorRelacion::NoLlevaValor));
        r.agregar(widget::CASILLA, "Rejilla", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!((r.fila(1).unwrap().min, r.fila(1).unwrap().max, r.fila(1).unwrap().valor), (q(0), q(1), q(0)));
        assert_eq!(r.rango(q(0), q(5)), Err(ErrorRelacion::RangoFijo));
        assert_eq!(r.valor(q(2)), Err(ErrorRelacion::ValorFueraDeRango));
        r.valor(Q64::UNO).unwrap();
        assert_eq!(r.fila(1).unwrap().valor, Q64::UNO);
        r.agregar(widget::DESLIZADOR, "Zoom", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!((r.fila(2).unwrap().min, r.fila(2).unwrap().max), (q(0), q(100)), "el rango de la carcasa");
        assert_eq!(r.rango(q(9), q(1)), Err(ErrorRelacion::RangoAlReves));
        let mut l: Relaciones<1, 4> = Relaciones::nueva();
        l.agregar(widget::DESPLEGABLE, "Material", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!(l.valor(q(1)), Err(ErrorRelacion::ValorFueraDeRango), "sin opciones todavía");
        l.opcion(Opcion::nueva("Pino", "")).unwrap();
        l.opcion(Opcion::nueva("Roble", "")).unwrap();
        assert_eq!(l.rango(q(0), q(5)), Err(ErrorRelacion::RangoFijo));
        assert_eq!(l.valor(q(2)), Err(ErrorRelacion::ValorFueraDeRango));
        l.valor(q(1)).unwrap();
        assert_eq!((l.fila(0).unwrap().max, l.fila(0).unwrap().valor), (q(1), q(1)));
        r.rango(q(10), q(400)).unwrap();
        assert_eq!(r.fila(2).unwrap().valor, q(10), "arranca en el mínimo");
        r.valor(q(100)).unwrap();
        for e in [ErrorRelacion::ValorSinWidget, ErrorRelacion::NoLlevaValor, ErrorRelacion::RangoFijo, ErrorRelacion::RangoAlReves, ErrorRelacion::ValorFueraDeRango] {
            assert!(e.mensaje().contains(';'), "{e:?}");
        }
    }

    #[test]
    fn lo_de_adentro_va_en_un_contenedor_declarado_antes() {
        let q = Q64::de_entero;
        let dentro = |de| Lugar::Dentro { de, ancho: Q64::CERO, alto: Q64::CERO };
        let mut r: Relaciones<8, 0> = Relaciones::nueva();
        assert_eq!(r.agregar(widget::BOTON, "x", dentro(0), ""), Err(ErrorRelacion::ContenedorDesconocido(0)));
        r.agregar(widget::VENTANA, "Ajustes", Lugar::En([q(0), q(0), q(300), q(200)]), "").unwrap();
        r.agregar(widget::BOTON, "Guardar", dentro(0), "").unwrap();
        assert_eq!(r.agregar(widget::BOTON, "x", dentro(1), ""), Err(ErrorRelacion::NoApila), "un botón no lleva nada adentro");
        assert_eq!(r.agregar(widget::BOTON, "x", Lugar::Celda { de: 0, fila: 0, columna: 0 }, ""), Err(ErrorRelacion::NoEsGrilla));
        assert_eq!(r.celdas(2, 2), Err(ErrorRelacion::NoEsGrilla));
        r.agregar(widget::GRILLA, "", dentro(0), "").unwrap();
        assert_eq!(r.celdas(0, 2), Err(ErrorRelacion::CeldasDeMas));
        assert_eq!(r.celdas(2, 17), Err(ErrorRelacion::CeldasDeMas));
        r.celdas(2, 3).unwrap();
        r.agregar(widget::CASILLA, "a", Lugar::Celda { de: 2, fila: 1, columna: 2 }, "").unwrap();
        assert_eq!(r.agregar(widget::CASILLA, "b", Lugar::Celda { de: 2, fila: 2, columna: 0 }, ""), Err(ErrorRelacion::CeldaFuera));
        assert_eq!(r.agregar(widget::CASILLA, "b", dentro(2), ""), Err(ErrorRelacion::NoApila));
        for e in [ErrorRelacion::ContenedorDesconocido(0), ErrorRelacion::NoApila, ErrorRelacion::NoEsGrilla, ErrorRelacion::CeldaFuera, ErrorRelacion::CeldasDeMas] {
            assert!(e.mensaje().contains(';'), "{e:?}");
        }
    }

    #[test]
    fn la_caja_del_ensayo_queda_declarada() {
        let r = ia();
        assert_eq!(r.len(), 1);
        let f = r.fila(0).unwrap();
        assert_eq!((f.widget, f.lugar, f.opciones), (widget::CAJA, Lugar::BordeDerecho("IA"), 3));
        let textos: std::vec::Vec<_> = r.opciones_de(0).map(|o| (o.texto, o.si, o.destino)).collect();
        assert_eq!(textos, [("Preguntar", "", "preguntar"), ("Explicar el código", "", "explicar"), ("Insertar el código", "hay_codigo", "insertar")]);
        assert_eq!(r.opciones_de(5).count(), 0, "una entidad que no existe no tiene opciones");
    }

    #[test]
    fn las_opciones_de_cada_caja_quedan_separadas() {
        let mut r = ia();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("Terminal"), "").unwrap();
        r.opcion(Opcion::nueva("Limpiar", "limpiar")).unwrap();
        assert_eq!(r.opciones_de(0).count(), 3);
        assert_eq!(r.opciones_de(1).map(|o| o.texto).collect::<std::vec::Vec<_>>(), ["Limpiar"]);
    }

    #[test]
    fn los_errores_se_dicen_al_declarar() {
        let mut r: Relaciones<2, 4> = Relaciones::nueva();
        assert_eq!(r.opcion(Opcion::nueva("Suelta", "x")), Err(ErrorRelacion::OpcionSinCaja));
        assert_eq!(r.agregar(99, "", Lugar::En([Q64::CERO; 4]), ""), Err(ErrorRelacion::WidgetDesconocido(99)));
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("B"), "").unwrap();
        assert_eq!(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("C"), ""), Err(ErrorRelacion::Llena));
        assert_eq!(r.opcion(Opcion::nueva("Preguntar", "x").o("Parar", "", "parar")), Err(ErrorRelacion::SinCondicionEnLugar));
        for _ in 0..4 {
            r.opcion(Opcion::nueva("o", "x")).unwrap();
        }
        assert_eq!(r.opcion(Opcion::nueva("o", "x")), Err(ErrorRelacion::SinLugarParaOpciones));
        for e in [ErrorRelacion::SinCondicionEnLugar, ErrorRelacion::Llena, ErrorRelacion::OpcionSinCaja, ErrorRelacion::NoLlevaOpciones, ErrorRelacion::DemasiadasOpciones, ErrorRelacion::SinLugarParaOpciones, ErrorRelacion::WidgetDesconocido(1)] {
            assert!(e.mensaje().contains(';'), "cada error dice qué pasó y cómo arreglarlo: {e:?}");
        }
    }

    /// Declarada como constante: si tuviera un error, no compilaría.
    const DECLARADA: Relaciones<1, 2> = {
        let mut r = Relaciones::nueva();
        declarar(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("IA"), ""));
        declarar(r.opcion(Opcion::nueva("Preguntar", "preguntar").atajo("Enter").si("puede").o("Parar", "corriendo", "parar")));
        declarar(r.opcion(Opcion::nueva("Modelo", "modelo").atajo_de("modelo")));
        r
    };

    #[test]
    fn se_declara_como_constante() {
        let o: std::vec::Vec<_> = DECLARADA.opciones_de(0).collect();
        assert_eq!(o.len(), 2);
        assert_eq!((o[0].en_lugar.texto, o[0].en_lugar.si, o[0].en_lugar.destino), ("Parar", "corriendo", "parar"));
        assert_eq!(o[1].atajo_de, "modelo");
    }

    #[test]
    fn una_caja_lleva_a_lo_sumo_128_opciones() {
        let mut r: Relaciones<1, 200> = Relaciones::nueva();
        r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        for _ in 0..128 {
            r.opcion(Opcion::nueva("o", "x")).unwrap();
        }
        assert_eq!(r.opcion(Opcion::nueva("o", "x")), Err(ErrorRelacion::DemasiadasOpciones));
    }

    #[test]
    fn a_lo_sumo_128_entidades_aunque_la_app_de_mas_lugar() {
        let mut r: Relaciones<130, 0> = Relaciones::nueva();
        for _ in 0..MAX_ENTIDADES {
            r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), "").unwrap();
        }
        assert_eq!(r.agregar(widget::CAJA, "", Lugar::BordeDerecho("A"), ""), Err(ErrorRelacion::Llena));
    }

    #[test]
    fn la_sombra_propia() {
        let magenta = Sombra { color: 0xE040FF, opacidad: 200, dx: 0, dy: 0, blur: 18 };
        let lugar = Lugar::En([Q64::CERO, Q64::CERO, Q64::de_entero(100), Q64::de_entero(50)]);
        let mut r: Relaciones<4, 0> = Relaciones::nueva();
        // Sin widget arriba, no.
        assert_eq!(r.sombra(magenta), Err(ErrorRelacion::SinWidgetArriba));
        // El panel tiene capa de sombra: la guarda.
        r.agregar(widget::PANEL, "", lugar, "").unwrap();
        assert_eq!(r.sombra(magenta), Ok(()));
        assert_eq!(r.fila(0).unwrap().sombra, Some(magenta));
        // La etiqueta no tiene capa de sombra: lo dice.
        r.agregar(widget::ETIQUETA, "X", lugar, "").unwrap();
        assert_eq!(r.sombra(magenta), Err(ErrorRelacion::NoLlevaSombra));
        assert_eq!(r.fila(1).unwrap().sombra, None);
        // Lo que no entra.
        r.agregar(widget::PANEL, "", lugar, "").unwrap();
        assert_eq!(r.sombra(Sombra { color: 0x100_0000, ..magenta }), Err(ErrorRelacion::SombraFuera));
        assert_eq!(r.sombra(Sombra { dx: MAX_DY_SOMBRA + 1, ..magenta }), Err(ErrorRelacion::SombraFuera));
        assert_eq!(r.sombra(Sombra { dx: -MAX_DY_SOMBRA - 1, ..magenta }), Err(ErrorRelacion::SombraFuera));
        assert_eq!(r.sombra(Sombra { dy: MAX_DY_SOMBRA + 1, ..magenta }), Err(ErrorRelacion::SombraFuera));
        assert_eq!(r.sombra(Sombra { dy: -MAX_DY_SOMBRA - 1, ..magenta }), Err(ErrorRelacion::SombraFuera));
        assert_eq!(r.sombra(Sombra { blur: MAX_BLUR_SOMBRA + 1, ..magenta }), Err(ErrorRelacion::SombraFuera));
        // En el borde, sí.
        assert_eq!(r.sombra(Sombra { dy: -MAX_DY_SOMBRA, blur: MAX_BLUR_SOMBRA, ..magenta }), Ok(()));
    }

    #[test]
    fn la_luz_propia_del_panel() {
        use crate::{Esquina, Luz};
        let luz = Luz { color: 0xFFFFFF, fuerza: 18, alcance: 400, desde: Esquina::AbajoDerecha };
        let lugar = Lugar::En([Q64::CERO, Q64::CERO, Q64::de_entero(100), Q64::de_entero(50)]);
        let mut r: Relaciones<3, 0> = Relaciones::nueva();
        assert_eq!(r.luz(luz), Err(ErrorRelacion::SinWidgetArriba));
        r.agregar(widget::PANEL, "", lugar, "").unwrap();
        assert_eq!(r.luz(luz), Ok(()));
        assert_eq!(r.fila(0).unwrap().luz, Some(luz));
        assert_eq!(r.luz(Luz { alcance: 0, ..luz }), Err(ErrorRelacion::LuzFuera));
        assert_eq!(r.luz(Luz { alcance: MAX_ALCANCE_LUZ + 1, ..luz }), Err(ErrorRelacion::LuzFuera));
        assert_eq!(r.luz(Luz { color: 0x100_0000, ..luz }), Err(ErrorRelacion::LuzFuera));
        // Un botón no lleva luz propia.
        r.agregar(widget::BOTON, "Sí", lugar, "").unwrap();
        assert_eq!(r.luz(luz), Err(ErrorRelacion::NoLlevaLuz));
    }

    #[test]
    fn la_pildora_es_del_boton() {
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        assert_eq!(r.pildora(), Err(ErrorRelacion::SinWidgetArriba));
        assert!(r.agregar(widget::BOTON, "Contacto", Lugar::En([Q64::CERO; 4]), "contacto").is_ok());
        assert_eq!(r.pildora(), Ok(()));
        assert!(r.agregar(widget::ETIQUETA, "Hola", Lugar::En([Q64::CERO; 4]), "").is_ok());
        assert_eq!(r.pildora(), Err(ErrorRelacion::PildoraSinBoton));
    }

    #[test]
    fn la_luz_que_corre_va_en_el_boton_y_dice_lo_que_no_entra() {
        use crate::LuzQueCorre;
        let l = LuzQueCorre { color: 0xFFFFFF, fuerza: 220, vuelta_ms: 3000, largo: 18, grosor: 2 };
        let mut r: Relaciones<2, 0> = Relaciones::nueva();
        r.agregar(widget::BOTON, "Marcha", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!(r.luz_que_corre(l), Ok(()));
        assert_eq!(r.luz_que_corre(LuzQueCorre { vuelta_ms: 100, ..l }), Err(ErrorRelacion::LuzQueCorreFuera));
        assert_eq!(r.luz_que_corre(LuzQueCorre { largo: 51, ..l }), Err(ErrorRelacion::LuzQueCorreFuera));
        assert_eq!(r.luz_que_corre(LuzQueCorre { grosor: 9, ..l }), Err(ErrorRelacion::LuzQueCorreFuera));
        assert_eq!(r.luz_que_corre(LuzQueCorre { fuerza: 0, ..l }), Err(ErrorRelacion::LuzQueCorreFuera));
        assert_eq!(r.luz_que_corre(LuzQueCorre { color: 0x100_0000, ..l }), Err(ErrorRelacion::LuzQueCorreFuera));
        r.agregar(widget::CASILLA, "x", Lugar::En([Q64::CERO; 4]), "").unwrap();
        assert_eq!(r.luz_que_corre(l), Err(ErrorRelacion::NoCorreLuz));
    }
}
